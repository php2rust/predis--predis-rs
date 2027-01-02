//! Port of Predis\Connection\Cluster\RedisCluster: the servers of a
//! cluster, which send the client to the right one (`MOVED`, `ASK`).
//!
//! Upstream: predis/predis src/Connection/Cluster/RedisCluster.php

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use php2rs_compatibility_tools::value::{Value, ops, php_array};

use crate::cluster::{RedisStrategy, SLOTS, SlotMap, Strategy};
use crate::command::Command;
use crate::connection::pool::{Picker, Pool};
use crate::connection::{
    AggregateConnection, ClusterConnection, Connection, Method, NodeConnection, Selection,
    SharedConnection, SharedFactory, SharedNode, aggregate, found,
};
use crate::exception::{Exception, ExceptionClass};
use crate::observability;
use crate::parameters::{Parameters, string_of, union};
use crate::php::{item, lock};
use crate::response::Response;
use crate::retry::{ExponentialBackoff, Retry};
use crate::socket::DEFAULT_TIMEOUT;

/// `Predis\Connection\Cluster\RedisCluster`.
#[derive(Debug)]
pub struct RedisCluster {
    connections: SharedFactory,
    strategy: Box<dyn Strategy>,
    nodes: Mutex<Nodes>,
    slot_map: Mutex<SlotMap>,
    settings: Mutex<Settings>,
    parameters: Parameters,
    /// The time between two looks for a message.
    read_timeout: Duration,
    picker: Picker,
}

#[derive(Debug)]
struct Nodes {
    pool: Pool,
    /// The node that was found for a slot.
    slots: BTreeMap<i64, SharedNode>,
    /// The database of the nodes that the cluster names.
    database: Value,
}

#[derive(Debug, Clone, Copy)]
struct Settings {
    uses_cluster_slots: bool,
    retry_limit: i64,
    /// Milliseconds.
    retry_interval: u64,
}

/// The exception of a cluster without nodes.
fn no_connections() -> Exception {
    let message = "No connections available in the pool";
    Exception::new(ExceptionClass::Client, message)
}

impl RedisCluster {
    /// `new RedisCluster($connections, $parameters, $strategy,
    /// $readTimeout)`: `connections` makes the nodes that the cluster names;
    /// the strategy is by default a [`RedisStrategy`], and the microseconds
    /// between two looks for a message are 1000.
    pub fn new(
        connections: SharedFactory,
        parameters: Parameters,
        strategy: Option<Box<dyn Strategy>>,
        read_timeout: Option<u64>,
    ) -> Self {
        let database = parameters.get("database").cloned().unwrap_or_default();
        Self {
            connections,
            strategy: strategy.unwrap_or_else(|| Box::new(RedisStrategy::new())),
            nodes: Mutex::new(Nodes {
                pool: Pool::default(),
                slots: BTreeMap::new(),
                database,
            }),
            parameters,
            read_timeout: Duration::from_micros(read_timeout.unwrap_or(1000)),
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

    /// `$useClusterSlots`.
    pub fn uses_cluster_slots(&self) -> bool {
        self.settings().uses_cluster_slots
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

    /// The retries of a cluster whose parameters have none.
    fn own_retry(&self) -> Retry {
        let settings = self.settings();
        let base = i64::try_from(settings.retry_interval).unwrap_or(i64::MAX);
        let strategy = ExponentialBackoff::new(base.saturating_mul(1000), -1, false);
        Retry::new(strategy, settings.retry_limit)
    }

    /// `queryClusterNodeForSlotMap($connection)`: the reply of `CLUSTER
    /// SLOTS`, of another node when one fails.
    fn query_slot_map(&self, connection: &SharedNode) -> Result<Response, Exception> {
        let command = Command::raw("CLUSTER", vec![Value::from("SLOTS")]);
        let connection = RefCell::new(SharedNode::clone(connection));
        let node = || SharedNode::clone(&connection.borrow());
        self.own_retry().call_with_retry(
            || node().execute(&command),
            |exception| {
                let failed = exception.connection.as_ref();
                let failed = failed.filter(|_| exception.class == ExceptionClass::Connection);
                let failed = failed.map_or_else(node, SharedNode::clone);
                failed.disconnect();
                self.remove(&*failed);
                let other = self.random_connection();
                *connection.borrow_mut() = other.ok_or_else(|| exception.clone())?;
                Ok(())
            },
        )
    }

    /// `askSlotMap($connection)`: the slots that the cluster names, asked
    /// of `connection` or of a random node. Nothing happens without nodes.
    ///
    /// # Errors
    ///
    /// The last exception when no node answers.
    pub fn ask_slot_map(&self, connection: Option<&SharedNode>) -> Result<(), Exception> {
        let connection = connection.map(SharedNode::clone);
        let Some(connection) = connection.or_else(|| self.random_connection()) else {
            return Ok(());
        };
        self.slot_map().reset();
        lock(&self.nodes).slots.clear();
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
            return Err(no_connections());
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
    /// first one, but those that are its own.
    fn create_connection(&self, id: &str) -> Result<SharedNode, Exception> {
        let separator = id.rfind(':').unwrap_or_default();
        let nodes = lock(&self.nodes);
        let (first, database) = (nodes.pool.node_at(0), nodes.database.clone());
        drop(nodes);
        let port = id.get(separator + 1..).unwrap_or_default();
        let mut parameters = php_array![
            "host" => &id[..separator],
            "port" => port,
            "database" => database,
        ];
        if let Some(first) = first {
            let inherited = aggregate::inherited(first.parameters(), &["slots", "retry"]);
            parameters = union(&parameters, &inherited);
        }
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

    /// `applyReadOnlyResponse($connection)`: the node is not a master any
    /// more.
    ///
    /// # Errors
    ///
    /// As [`Self::ask_slot_map`].
    pub fn apply_read_only_response(
        &self,
        connection: &dyn NodeConnection,
    ) -> Result<(), Exception> {
        if self.settings().uses_cluster_slots {
            connection.disconnect();
            self.ask_slot_map(None)?;
        }
        Ok(())
    }

    /// `applyNodeFailure($connection)`: takes the node out of the pool.
    ///
    /// # Errors
    ///
    /// As [`Self::ask_slot_map`].
    pub fn apply_node_failure(&self, connection: &dyn NodeConnection) -> Result<(), Exception> {
        connection.disconnect();
        self.remove(connection);
        if self.settings().uses_cluster_slots {
            self.ask_slot_map(None)?;
        }
        Ok(())
    }

    /// `applyMovedResponse($details)`: `<slot> <host>:<port>`, which may have
    /// more after it.
    ///
    /// # Errors
    ///
    /// What making the node or asking for the slots throws.
    pub fn apply_moved_response(&self, details: &str) -> Result<(), Exception> {
        let mut details = details.split(' ');
        let (slot, id) = (details.next(), details.next());
        let connection = self.connection_for(id.unwrap_or_default())?;
        if self.settings().uses_cluster_slots {
            self.ask_slot_map(Some(&connection))?;
        }
        let slot = ops::to_int(&Value::from(slot.unwrap_or_default()));
        self.move_slot(&connection, slot)
    }

    /// `onAskResponse($command, $details)`.
    fn on_ask(&self, command: &Command, details: &str) -> Result<Response, Exception> {
        let id = details.split_once(' ').map_or("", |(_, id)| id);
        let connection = self.connection_for(id)?;
        connection.execute(&Command::raw("ASKING", Vec::new()))?;
        let response = connection.execute(command)?;
        if let Some(collector) = observability::collector() {
            collector.set_serving_node(connection);
        }
        Ok(response)
    }

    /// `onFailCallback($exception)`.
    fn on_failure(&self, exception: &Exception) -> Result<(), Exception> {
        let connection = exception.connection.as_ref();
        match exception.class {
            ExceptionClass::Connection => {
                if let Some(connection) = connection {
                    connection.disconnect();
                    self.remove(&**connection);
                }
            }
            ExceptionClass::StreamInit => {}
            _ => {
                if exception.class == ExceptionClass::Timeout
                    && let Some(connection) = connection
                {
                    connection.disconnect();
                }
                return Ok(());
            }
        }
        if self.settings().uses_cluster_slots {
            self.ask_slot_map(None)?;
        }
        Ok(())
    }

    /// The reply of the node for the command, or the exception to try again
    /// after, and whether it stands for a redirection.
    fn attempt(
        &self,
        command: &Command,
        method: Method,
        is_redirection: &Cell<bool>,
    ) -> Result<Response, Exception> {
        is_redirection.set(false);
        let connection = self.connection_by_command(command)?;
        let response = method.call(&*connection, command)?;
        let Response::Error(error) = &response else {
            return Ok(response);
        };
        let exception = || Exception::new(ExceptionClass::Server, error.message());
        if error.message().contains("CLUSTERDOWN") {
            return Err(exception());
        }
        let is_moved = match error.error_type() {
            "MOVED" => true,
            "READONLY" => self.settings().uses_cluster_slots,
            _ => false,
        };
        if is_moved && method == Method::ExecuteCommand {
            if let Some(collector) = observability::collector() {
                collector.set_retry_cause(error.clone(), Some(connection));
            }
            is_redirection.set(true);
            return Err(exception());
        }
        Ok(response)
    }

    /// `retryCommandOnFailure($command, $method)`.
    fn retry(&self, command: &Command, method: Method) -> Result<Response, Exception> {
        let own;
        let retry = if self.parameters.is_retry_disabled() {
            own = self.own_retry();
            &own
        } else {
            self.parameters.required_retry()?
        };
        retry.update_catchable_exceptions(&[ExceptionClass::Server.name()]);
        let is_redirection = Cell::new(false);
        retry.call_with_retry(
            || self.attempt(command, method, &is_redirection),
            |exception| {
                if !is_redirection.get() {
                    return self.on_failure(exception);
                }
                if let Some(details) = exception.message.strip_prefix("MOVED ") {
                    return self.apply_moved_response(details);
                }
                self.apply_read_only_response(&*self.connection_by_command(command)?)
            },
        )
    }

    /// `executeCommandOnSlotOwner($command)`: an `ASK` redirection is the
    /// reply.
    ///
    /// # Errors
    ///
    /// As [`Connection::execute`].
    pub fn execute_on_slot_owner(&self, command: &Command) -> Result<Response, Exception> {
        self.retry(command, Method::ExecuteCommand)
    }

    /// `getParameters()`.
    pub const fn parameters(&self) -> &Parameters {
        &self.parameters
    }
}

impl Connection for RedisCluster {
    fn connect(&self) -> Result<(), Exception> {
        let nodes = lock(&self.nodes).pool.nodes();
        nodes.iter().try_for_each(|node| node.connect())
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
        let response = self.execute_on_slot_owner(command)?;
        // `onErrorResponse($command, $error)`.
        if let Response::Error(error) = &response
            && let Some(details) = error.message().strip_prefix("ASK ")
        {
            if let Some(collector) = observability::collector() {
                let node = self.connection_by_command(command)?;
                collector.record_internal_error(&error.clone().into(), Some(node));
            }
            return self.on_ask(command, details);
        }
        Ok(response)
    }

    fn write(&self, buffer: &[u8]) -> Result<(), Exception> {
        aggregate::write(self, buffer)
    }

    /// The next message of any node, which is waited for as long as the
    /// first one's `read_write_timeout` says.
    fn read(&self) -> Result<Response, Exception> {
        let first = lock(&self.nodes).pool.node_at(0);
        let first = first.ok_or_else(no_connections)?;
        let timeout = first
            .parameters()
            .get("read_write_timeout")
            .map(ops::to_float);
        let timeout = match timeout {
            Some(seconds) if seconds > 0.0 => Duration::try_from_secs_f64(seconds).ok(),
            Some(_) => None,
            None => Some(DEFAULT_TIMEOUT),
        };
        let start = Instant::now();
        loop {
            let nodes = lock(&self.nodes).pool.nodes();
            if let Some(node) = nodes.iter().find(|node| node.has_data_to_read()) {
                return node.read();
            }
            if timeout.is_some_and(|timeout| start.elapsed() >= timeout) {
                let message = "Operation has timed out";
                let class = ExceptionClass::Timeout;
                return Err(Exception::communication(class, &*first, message, 0));
            }
            thread::sleep(self.read_timeout);
        }
    }

    fn connection_parameters(&self) -> Option<Parameters> {
        Some(self.parameters.clone())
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

    fn as_redis_cluster(&self) -> Option<&Self> {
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
        let mut nodes = lock(&self.nodes);
        if nodes.pool.is_empty() {
            let database = connection.parameters().get("database");
            nodes.database = database.cloned().unwrap_or_default();
        }
        nodes.pool.insert(connection.id(), connection);
        drop(nodes);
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
    fn execute_on_each_node(&self, command: &Command) -> Result<Vec<Response>, Exception> {
        let nodes = lock(&self.nodes).pool.nodes().into_iter();
        nodes.map(|node| node.execute(command)).collect()
    }

    fn command_slot(&self, command: &Command) -> Result<Option<u32>, Exception> {
        self.strategy.slot(command)
    }

    fn key_slot(&self, key: &[u8]) -> Result<u32, Exception> {
        self.strategy.slot_by_key(key)
    }

    fn has_same_slot(&self, keys: &[Vec<u8>]) -> bool {
        self.strategy.has_same_slot(keys)
    }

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
