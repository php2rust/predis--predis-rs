//! Port of Predis\Connection\Cluster\RedisCluster: the servers of a
//! cluster, which send the client to the right one (`MOVED`, `ASK`).
//!
//! Upstream: predis/predis src/Connection/Cluster/RedisCluster.php

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, ops};

use crate::cluster::{RedisStrategy, SLOTS, SlotMap, Strategy};
use crate::command::Command;
use crate::connection::pool::{Picker, Pool};
use crate::connection::{
    AggregateConnection, ClusterConnection, Connection, Method, NO_REPLY, NodeConnection,
    Selection, SharedConnection, SharedFactory, SharedNode, found,
};
use crate::exception::{Exception, ExceptionClass};
use crate::parameters::string_of;
use crate::php::{item, lock};
use crate::response::{Error, Response};

/// `Predis\Connection\Cluster\RedisCluster`.
#[derive(Debug)]
pub struct RedisCluster {
    connections: SharedFactory,
    strategy: Box<dyn Strategy>,
    nodes: Mutex<Nodes>,
    slot_map: Mutex<SlotMap>,
    settings: Mutex<Settings>,
    picker: Picker,
}

#[derive(Debug, Default)]
struct Nodes {
    pool: Pool,
    /// The node that was found for a slot.
    slots: BTreeMap<i64, SharedNode>,
}

#[derive(Debug, Clone, Copy)]
struct Settings {
    uses_cluster_slots: bool,
    retry_limit: i64,
    /// Milliseconds.
    retry_interval: u64,
}

/// `usleep($milliseconds * 1000)`.
fn sleep(milliseconds: u64) {
    if milliseconds > 0 {
        thread::sleep(Duration::from_millis(milliseconds));
    }
}

impl RedisCluster {
    /// `new RedisCluster($connections, $strategy)`: `connections` makes the
    /// nodes that the cluster names; the strategy is by default a
    /// [`RedisStrategy`].
    pub fn new(connections: SharedFactory, strategy: Option<Box<dyn Strategy>>) -> Self {
        Self {
            connections,
            strategy: strategy.unwrap_or_else(|| Box::new(RedisStrategy::new())),
            nodes: Mutex::default(),
            slot_map: Mutex::new(SlotMap::new()),
            settings: Mutex::new(Settings {
                uses_cluster_slots: true,
                retry_limit: 5,
                retry_interval: 10,
            }),
            picker: Picker::default(),
        }
    }

    /// Takes the nodes with `picker` where upstream takes a random one.
    pub fn set_picker(&mut self, picker: Picker) {
        self.picker = picker;
    }

    /// `setRetryLimit($retry)`: how often a command that failed is sent
    /// again (5).
    pub fn set_retry_limit(&self, retry: i64) {
        lock(&self.settings).retry_limit = retry;
    }

    /// `setRetryInterval($retryInterval)`: the milliseconds before the
    /// first retry (10); they double with each.
    pub fn set_retry_interval(&self, milliseconds: u64) {
        lock(&self.settings).retry_interval = milliseconds;
    }

    /// `getRetryInterval()`.
    pub fn retry_interval(&self) -> u64 {
        lock(&self.settings).retry_interval
    }

    /// `useClusterSlots($value)`: whether the servers are asked for the
    /// slots (`CLUSTER SLOTS`), or the parameter `slots` of the nodes has
    /// them.
    pub fn use_cluster_slots(&self, value: bool) {
        lock(&self.settings).uses_cluster_slots = value;
    }

    fn settings(&self) -> Settings {
        *lock(&self.settings)
    }

    /// `getSlotMap()`, locked for this thread.
    pub fn slot_map(&self) -> MutexGuard<'_, SlotMap> {
        lock(&self.slot_map)
    }

    /// `getClusterStrategy()`.
    pub fn strategy(&self) -> &dyn Strategy {
        &*self.strategy
    }

    /// `getConnectionFactory()`.
    pub const fn factory(&self) -> &SharedFactory {
        &self.connections
    }

    /// `count()`: the nodes in the pool.
    pub fn count(&self) -> usize {
        lock(&self.nodes).pool.len()
    }

    /// `removeById($connectionID)`: whether the cluster had it.
    pub fn remove_by_id(&self, id: &str) -> bool {
        let mut nodes = lock(&self.nodes);
        let removed = nodes.pool.remove(id);
        self.forget(nodes, removed.as_ref())
    }

    /// Forgets the slots of a node that left the pool, and all of the slot
    /// map.
    fn forget(&self, mut nodes: MutexGuard<'_, Nodes>, removed: Option<&SharedNode>) -> bool {
        let Some(id) = removed.map(|node| node.id()) else {
            return false;
        };
        nodes.slots.retain(|_, node| node.id() != id);
        drop(nodes);
        self.slot_map().reset();
        true
    }

    /// `getRandomConnection()`.
    fn random_connection(&self) -> Option<SharedNode> {
        let nodes = lock(&self.nodes);
        if nodes.pool.is_empty() {
            return None;
        }
        nodes.pool.node_at(self.picker.pick(nodes.pool.len()))
    }

    /// `buildSlotMap()`: from the parameter `slots` of the nodes, such as
    /// `0-5460,11000`.
    ///
    /// # Errors
    ///
    /// The `OutOfBoundsException` of slots that are not valid.
    pub fn build_slot_map(&self) -> Result<(), Exception> {
        let mut slot_map = self.slot_map();
        slot_map.reset();
        let slot = |text: &str| ops::to_int(&Value::from(text));
        for (id, node) in lock(&self.nodes).pool.entries() {
            let slots = node.parameters().string("slots");
            for range in slots.iter().flat_map(|slots| slots.split(',')) {
                let (first, last) = range.split_once('-').unwrap_or((range, range));
                slot_map.set_slots(slot(first), slot(last), id)?;
            }
        }
        drop(slot_map);
        Ok(())
    }

    /// `queryClusterNodeForSlotMap($connection)`: the reply of `CLUSTER
    /// SLOTS`, of another node when one fails.
    fn query_slot_map(&self, connection: &SharedNode) -> Result<Response, Exception> {
        let settings = self.settings();
        let command = Command::raw("CLUSTER", vec![Value::from("SLOTS")]);
        let mut connection = SharedNode::clone(connection);
        let mut retry_after = settings.retry_interval;
        for retries in 0..=settings.retry_limit {
            let exception = match connection.execute(&command) {
                Err(exception) if exception.class == ExceptionClass::Connection => exception,
                response => return response,
            };
            let failed = exception.connection.as_ref().unwrap_or(&connection);
            failed.disconnect();
            self.remove(&**failed);
            if retries == settings.retry_limit {
                return Err(exception);
            }
            connection = self.random_connection().ok_or_else(|| {
                Exception::new(
                    ExceptionClass::Client,
                    format!(
                        "No connections left in the pool for `CLUSTER SLOTS` ({})",
                        exception.message
                    ),
                )
            })?;
            sleep(retry_after);
            retry_after = retry_after.saturating_mul(2);
        }
        Ok(NO_REPLY)
    }

    /// `askSlotMap($connection)`: the slots that the cluster names, asked
    /// of `connection` or of a random node. Nothing happens without nodes.
    ///
    /// # Errors
    ///
    /// The last `ConnectionException` when no node answers, or a
    /// `ClientException` when none is left.
    pub fn ask_slot_map(&self, connection: Option<&SharedNode>) -> Result<(), Exception> {
        let connection = connection.map(SharedNode::clone);
        let Some(connection) = connection.or_else(|| self.random_connection()) else {
            return Ok(());
        };
        self.slot_map().reset();
        let Response::Value(Value::Array(ranges)) = self.query_slot_map(&connection)? else {
            return Ok(());
        };
        for range in ranges.values() {
            // Only the master, the first of the servers of a range.
            let master = item(range, 2);
            let host = string_of(&item(&master, 0));
            let id = if host.is_empty() {
                // A server that does not know its own address.
                connection.id()
            } else {
                format!("{host}:{}", string_of(&item(&master, 1)))
            };
            let (first, last) = (ops::to_int(&item(range, 0)), ops::to_int(&item(range, 1)));
            self.slot_map().set_slots(first, last, id)?;
        }
        Ok(())
    }

    /// `guessNode($slot)`: the id of the node that should have the slot.
    fn guess_node(&self, slot: i64) -> Result<String, Exception> {
        let count = self.count();
        if count == 0 {
            return Err(Exception::new(
                ExceptionClass::Client,
                "No connections available in the pool",
            ));
        }
        let is_empty = self.slot_map().is_empty();
        if is_empty {
            self.build_slot_map()?;
        }
        if let Some(id) = self.slot_map().get(slot) {
            return Ok(id.to_owned());
        }
        let share = usize::from(SLOTS) / count;
        let index = usize::try_from(slot).unwrap_or_default() / share.max(1);
        let nodes = lock(&self.nodes);
        let id = nodes.pool.name_at(index.min(count - 1));
        let id = id.unwrap_or_default().to_owned();
        drop(nodes);
        Ok(id)
    }

    /// `createConnection($connectionID)`: a node with the parameters of the
    /// first one, but its `alias` and `slots`.
    fn create_connection(&self, id: &str) -> Result<SharedNode, Exception> {
        let separator = id.rfind(':').unwrap_or_default();
        let first = lock(&self.nodes).pool.node_at(0);
        let mut parameters =
            first.map_or_else(PhpArray::new, |node| node.parameters().to_array().clone());
        parameters.remove(&Key::from("alias"));
        parameters.remove(&Key::from("slots"));
        parameters.insert("host", Value::from(&id[..separator]));
        let port = id.get(separator + 1..).unwrap_or_default();
        parameters.insert("port", Value::from(port));
        self.connections.create(&Value::Array(parameters))
    }

    /// The node with this id, or a new one, which is not in the pool.
    fn connection_for(&self, id: &str) -> Result<SharedNode, Exception> {
        self.connection_by_id(id)
            .map_or_else(|| self.create_connection(id), Ok)
    }

    /// `getConnectionBySlot($slot)`.
    ///
    /// # Errors
    ///
    /// An `OutOfBoundsException` for a slot that is not valid, a
    /// `ClientException` without nodes, or what making a node throws.
    pub fn connection_by_slot(&self, slot: i64) -> Result<SharedNode, Exception> {
        if !SlotMap::is_valid(slot) {
            return Err(Exception::new(
                ExceptionClass::OutOfBounds,
                format!("Invalid slot [{slot}]."),
            ));
        }
        let known = lock(&self.nodes).slots.get(&slot).map(SharedNode::clone);
        if let Some(connection) = known {
            return Ok(connection);
        }
        let id = self.guess_node(slot)?;
        let connection = self.connection_for(&id)?;
        let mut nodes = lock(&self.nodes);
        nodes.pool.insert(id, SharedNode::clone(&connection));
        nodes.slots.insert(slot, SharedNode::clone(&connection));
        drop(nodes);
        Ok(connection)
    }

    /// `move($connection, $slot)`.
    fn move_slot(&self, connection: &SharedNode, slot: i64) -> Result<(), Exception> {
        let id = connection.id();
        let mut nodes = lock(&self.nodes);
        let node = || SharedNode::clone(connection);
        nodes.pool.insert(id.clone(), node());
        nodes.slots.insert(slot, node());
        drop(nodes);
        self.slot_map().set(slot, id)
    }

    /// `onErrorResponse($command, $error)`.
    fn on_error(&self, command: &Command, error: Error) -> Result<Response, Exception> {
        let (kind, details) = error.message().split_once(' ').unwrap_or_default();
        let (slot, id) = details.split_once(' ').unwrap_or((details, ""));
        match kind {
            "MOVED" => {
                // The address may have details after it.
                let id = id.split(' ').next().unwrap_or_default();
                let connection = self.connection_for(id)?;
                if self.settings().uses_cluster_slots {
                    self.ask_slot_map(Some(&connection))?;
                }
                self.move_slot(&connection, ops::to_int(&Value::from(slot)))?;
                self.execute(command)
            }
            "ASK" => {
                let connection = self.connection_for(id)?;
                connection.execute(&Command::raw("ASKING", Vec::new()))?;
                connection.execute(command)
            }
            _ => Ok(Response::Error(error)),
        }
    }

    /// `retryCommandOnFailure($command, $method)`. As upstream, it also
    /// tries again what cannot succeed, such as a command without a slot.
    fn retry(&self, command: &Command, method: Method) -> Result<Response, Exception> {
        let settings = self.settings();
        let mut retry_after = settings.retry_interval;
        for retries in 0..=settings.retry_limit {
            let connection = self.connection_by_command(command);
            let response = connection.and_then(|connection| method.call(&*connection, command));
            let exception = match response {
                Ok(Response::Error(error)) if error.message().contains("CLUSTERDOWN") => {
                    Exception::new(ExceptionClass::Server, error.message())
                }
                Ok(response) => return Ok(response),
                Err(exception) => exception,
            };
            sleep(retry_after);
            retry_after = retry_after.saturating_mul(2);
            if exception.class == ExceptionClass::Connection
                && let Some(connection) = &exception.connection
            {
                connection.disconnect();
                self.remove(&**connection);
            }
            if retries == settings.retry_limit {
                return Err(exception);
            }
            if settings.uses_cluster_slots {
                self.ask_slot_map(None)?;
            }
        }
        Ok(NO_REPLY)
    }
}

impl Connection for RedisCluster {
    /// A random node.
    fn connect(&self) -> Result<(), Exception> {
        self.random_connection()
            .map_or(Ok(()), |connection| connection.connect())
    }

    fn disconnect(&self) {
        let nodes = lock(&self.nodes).pool.nodes();
        for node in nodes {
            node.disconnect();
        }
    }

    fn is_connected(&self) -> bool {
        let nodes = lock(&self.nodes).pool.nodes();
        nodes.iter().any(|node| node.is_connected())
    }

    fn write_request(&self, command: &Command) -> Result<(), Exception> {
        self.retry(command, Method::WriteRequest).map(|_| ())
    }

    fn read_response(&self, command: &Command) -> Result<Response, Exception> {
        self.retry(command, Method::ReadResponse)
    }

    fn execute(&self, command: &Command) -> Result<Response, Exception> {
        match self.retry(command, Method::ExecuteCommand)? {
            Response::Error(error) => self.on_error(command, error),
            response => Ok(response),
        }
    }

    fn class(&self) -> &'static str {
        "Predis\\Connection\\Cluster\\RedisCluster"
    }

    fn as_aggregate(&self) -> Option<&dyn AggregateConnection> {
        Some(self)
    }

    fn as_cluster(&self) -> Option<&dyn ClusterConnection> {
        Some(self)
    }

    fn connection_by(
        &self,
        selector: &str,
        value: &Selection<'_>,
    ) -> Option<Result<Option<SharedConnection>, Exception>> {
        let node = match (selector, value) {
            ("id", _) => return found(self.connection_by_id(&value.string())),
            ("slot", _) => self.connection_by_slot(value.int()),
            ("command", Selection::Command(command)) => self.connection_by_command(command),
            _ => return None,
        };
        Some(node.map(|node| Some(node as SharedConnection)))
    }
}

impl AggregateConnection for RedisCluster {
    fn add(&self, connection: SharedNode) {
        lock(&self.nodes).pool.insert(connection.id(), connection);
        self.slot_map().reset();
    }

    fn remove(&self, connection: &dyn NodeConnection) -> bool {
        let mut nodes = lock(&self.nodes);
        let removed = nodes.pool.take(connection);
        self.forget(nodes, removed.as_ref())
    }

    fn connection_by_command(&self, command: &Command) -> Result<SharedNode, Exception> {
        let slot = self.strategy.slot(command)?.ok_or_else(|| {
            Exception::new(
                ExceptionClass::NotSupported,
                format!("Cannot use '{}' with redis-cluster.", command.id()),
            )
        })?;
        self.connection_by_slot(slot.into())
    }

    fn connection_by_id(&self, id: &str) -> Option<SharedNode> {
        lock(&self.nodes).pool.get(id)
    }
}

impl ClusterConnection for RedisCluster {
    fn nodes(&self) -> Result<Vec<SharedNode>, Exception> {
        let is_empty = self.slot_map().is_empty();
        if is_empty {
            if self.settings().uses_cluster_slots {
                self.ask_slot_map(None)?;
            } else {
                self.build_slot_map()?;
            }
        }
        let ids = self.slot_map().nodes();
        let ids = ids.values().map(string_of);
        ids.map(|id| {
            if let Some(connection) = self.connection_by_id(&id) {
                return Ok(connection);
            }
            let connection = self.create_connection(&id)?;
            self.add(SharedNode::clone(&connection));
            Ok(connection)
        })
        .collect()
    }
}
