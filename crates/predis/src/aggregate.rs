//! Port of Predis' aggregate connections.
//!
//! They are redis-cluster (`Predis\Connection\Cluster\RedisCluster`),
//! master/replica replication (`MasterSlaveReplication`) and replication
//! through Redis Sentinel (`SentinelReplication`). Each node is a [`Connection::Node`]; a node is picked under the
//! aggregate's lock, then the command runs with the lock released. Not
//! ported: client-side sharding (`PredisCluster`), the replication
//! `autodiscovery` option, read-only scripts, and Sentinel's
//! `updateSentinels` option. "A random node" of upstream is the next one
//! of a counter here.
//!
//! Upstream: predis/predis src/Connection/Cluster/RedisCluster.php src/Connection/Cluster/ClusterInterface.php src/Connection/AggregateConnectionInterface.php src/Connection/Replication/MasterSlaveReplication.php src/Connection/Replication/SentinelReplication.php src/Connection/Replication/ReplicationInterface.php src/Cluster/SlotMap.php

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use php_value::{Key, PhpArray, Value, ops};

use crate::cluster::{RedisStrategy, SLOTS};
use crate::command::Command;
use crate::connection::{self, Connection, SharedConnection, identifier};
use crate::exception::{Exception, ExceptionClass};
use crate::parameters::{Parameters, string_of};
use crate::replication::ReplicationStrategy;
use crate::response::{Error, Response};

/// The state's lock; a poisoned lock (a panic while it was held) is a
/// `ClientException`.
fn lock<T>(mutex: &Mutex<T>) -> Result<MutexGuard<'_, T>, Exception> {
    mutex.lock().map_err(|_| {
        Exception::new(
            ExceptionClass::Client,
            "The state of the aggregate connection was lost",
        )
    })
}

/// `array_rand()`: the next index of a counter shared by the aggregates.
fn pick(len: usize) -> usize {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed) % len.max(1)
}

/// `(string) $connection`: the node's `host:port`.
fn id_of(connection: &Connection) -> String {
    connection
        .node()
        .map_or_default(|node| identifier(node.parameters()))
}

/// A new node from parameters, with the client's default parameters
/// (`$options->connections->create($parameters)`).
fn create_node(parameters: &PhpArray, defaults: &PhpArray) -> Result<SharedConnection, Exception> {
    let node = connection::create(&Value::Array(parameters.clone()), defaults)?;
    Ok(SharedConnection::new(Connection::Node(node)))
}

/// An array of parameters (or a URI) as an array.
fn parameters_array(value: &Value) -> Result<PhpArray, Exception> {
    match value {
        Value::String(uri) => Parameters::parse(uri.as_bytes()),
        Value::Array(array) => Ok(array.clone()),
        _ => Err(Exception::new(
            ExceptionClass::InvalidArgument,
            "Invalid type for connection parameters",
        )),
    }
}

/// A parameter's string value.
fn parameter(connection: &Connection, name: &str) -> Option<String> {
    connection.node()?.parameters().string(name)
}

/// The `SlotMap` of a cluster: the node id of each slot.
#[derive(Debug)]
struct SlotMap {
    slots: Vec<Option<String>>,
}

impl SlotMap {
    fn new() -> Self {
        Self {
            slots: vec![None; usize::from(SLOTS)],
        }
    }

    fn reset(&mut self) {
        self.slots.iter_mut().for_each(|s| *s = None);
    }

    fn is_empty(&self) -> bool {
        self.slots.iter().all(Option::is_none)
    }

    fn set_slots(&mut self, first: usize, last: usize, node: &str) {
        let last = last.min(self.slots.len().saturating_sub(1));
        for slot in self.slots.iter_mut().take(last + 1).skip(first) {
            *slot = Some(node.to_owned());
        }
    }

    fn get(&self, slot: u16) -> Option<&String> {
        self.slots.get(usize::from(slot))?.as_ref()
    }

    /// `getNodes()`: each node once, in slot order.
    fn nodes(&self) -> Vec<String> {
        let mut nodes: Vec<String> = Vec::new();
        for node in self.slots.iter().flatten() {
            if !nodes.contains(node) {
                nodes.push(node.clone());
            }
        }
        nodes
    }
}

/// The nodes and slots of a cluster.
#[derive(Debug)]
struct ClusterState {
    /// `$pool`: the nodes by id, in insertion order.
    pool: Vec<(String, SharedConnection)>,
    /// `$slots`: the node found for each slot.
    slots: Vec<Option<SharedConnection>>,
    slotmap: SlotMap,
}

impl ClusterState {
    fn get(&self, id: &str) -> Option<SharedConnection> {
        self.pool
            .iter()
            .find(|(i, _)| i == id)
            .map(|(_, c)| SharedConnection::clone(c))
    }

    fn remove(&mut self, id: &str) {
        self.slotmap.reset();
        self.pool.retain(|(i, _)| i != id);
        for slot in &mut self.slots {
            if slot.as_ref().is_some_and(|c| id_of(c) == id) {
                *slot = None;
            }
        }
    }

    fn random(&self) -> Option<SharedConnection> {
        if self.pool.is_empty() {
            return None;
        }
        let (_, connection) = &self.pool[pick(self.pool.len())];
        Some(SharedConnection::clone(connection))
    }
}

/// `Predis\Connection\Cluster\RedisCluster`.
#[derive(Debug)]
pub struct RedisCluster {
    defaults: PhpArray,
    strategy: RedisStrategy,
    state: Mutex<ClusterState>,
    retry_limit: u32,
    retry_interval: u64,
}

impl RedisCluster {
    /// `new RedisCluster($factory)`: no nodes yet; `defaults` are the
    /// factory's default parameters.
    #[must_use]
    pub fn new(defaults: PhpArray) -> Self {
        Self {
            defaults,
            strategy: RedisStrategy::new(),
            state: Mutex::new(ClusterState {
                pool: Vec::new(),
                slots: vec![None; usize::from(SLOTS)],
                slotmap: SlotMap::new(),
            }),
            retry_limit: 5,
            retry_interval: 10,
        }
    }

    /// `add($connection)`.
    pub fn add(&self, connection: SharedConnection) -> Result<(), Exception> {
        let id = id_of(&connection);
        let mut state = lock(&self.state)?;
        state.pool.retain(|(i, _)| *i != id);
        state.pool.push((id, connection));
        state.slotmap.reset();
        drop(state);
        Ok(())
    }

    /// `getClusterStrategy()`.
    pub const fn strategy(&self) -> &RedisStrategy {
        &self.strategy
    }

    /// `count()`: the nodes in the pool.
    pub fn count(&self) -> usize {
        lock(&self.state).map_or(0, |state| state.pool.len())
    }

    /// `isConnected()`: whether a node is connected.
    pub fn is_connected(&self) -> bool {
        lock(&self.state).is_ok_and(|state| state.pool.iter().any(|(_, c)| c.is_connected()))
    }

    /// `connect()`: a random node.
    ///
    /// # Errors
    ///
    /// The node's `ConnectionException`.
    pub fn connect(&self) -> Result<(), Exception> {
        let connection = lock(&self.state)?.random();
        connection.map_or(Ok(()), |c| c.connect())
    }

    /// `disconnect()`: every node.
    pub fn disconnect(&self) {
        let pool: Vec<SharedConnection> = lock(&self.state).map_or_else(
            |_| Vec::new(),
            |state| {
                state
                    .pool
                    .iter()
                    .map(|(_, c)| SharedConnection::clone(c))
                    .collect()
            },
        );
        for connection in pool {
            connection.disconnect();
        }
    }

    /// `createConnection($connectionID)`: a node with the parameters of
    /// the first node (but its `alias` and `slots`).
    fn create_connection(&self, id: &str) -> Result<SharedConnection, Exception> {
        let (host, port) = id.rsplit_once(':').unwrap_or((id, ""));
        let mut parameters = lock(&self.state)?
            .pool
            .first()
            .and_then(|(_, c)| c.node().map(|n| n.parameters().to_array().clone()))
            .unwrap_or_default();
        parameters.remove(&Key::from("alias"));
        parameters.remove(&Key::from("slots"));
        parameters.insert("host", Value::from(host));
        parameters.insert("port", Value::from(port));
        create_node(&parameters, &self.defaults)
    }

    /// `askSlotMap($connection)`: the slots of `CLUSTER SLOTS`, asked of
    /// `connection` or of a random node.
    ///
    /// # Errors
    ///
    /// The last `ConnectionException` when no node answers, or a
    /// `ClientException` when the pool is empty.
    pub fn ask_slot_map(&self, connection: Option<SharedConnection>) -> Result<(), Exception> {
        let connection = match connection {
            Some(connection) => Some(connection),
            None => lock(&self.state)?.random(),
        };
        let Some(mut connection) = connection else {
            return Ok(());
        };
        lock(&self.state)?.slotmap.reset();
        let command = Command::raw("CLUSTER", vec![Value::from("SLOTS")]);
        let mut retries = 0;
        let mut retry_after = self.retry_interval;
        let response = loop {
            match connection.execute(&command) {
                Ok(response) => break response,
                Err(exception) => {
                    connection.disconnect();
                    lock(&self.state)?.remove(&id_of(&connection));
                    if retries == self.retry_limit {
                        return Err(exception);
                    }
                    let Some(next) = lock(&self.state)?.random() else {
                        return Err(Exception::new(
                            ExceptionClass::Client,
                            format!(
                                "No connections left in the pool for `CLUSTER SLOTS` ({})",
                                exception.message
                            ),
                        ));
                    };
                    connection = next;
                    thread::sleep(Duration::from_millis(retry_after));
                    retry_after *= 2;
                    retries += 1;
                }
            }
        };
        let Response::Value(Value::Array(ranges)) = response else {
            return Ok(());
        };
        let own = id_of(&connection);
        let mut state = lock(&self.state)?;
        for (_, range) in ranges.iter() {
            let Value::Array(range) = range else {
                continue;
            };
            let mut items = range.iter().map(|(_, v)| v);
            let (Some(start), Some(end), Some(Value::Array(master))) =
                (items.next(), items.next(), items.next())
            else {
                continue;
            };
            let host = master.get(&Key::Int(0)).map_or_default(string_of);
            let port = master.get(&Key::Int(1)).map_or_default(string_of);
            let node = if host.is_empty() {
                own.clone()
            } else {
                format!("{host}:{port}")
            };
            let start = usize::try_from(ops::to_int(start)).unwrap_or(0);
            let end = usize::try_from(ops::to_int(end)).unwrap_or(0);
            state.slotmap.set_slots(start, end, &node);
        }
        drop(state);
        Ok(())
    }

    /// `guessNode($slot)`.
    fn guess_node(&self, slot: u16) -> Result<String, Exception> {
        let state = lock(&self.state)?;
        if state.pool.is_empty() {
            return Err(Exception::new(
                ExceptionClass::Client,
                "No connections available in the pool",
            ));
        }
        if let Some(node) = state.slotmap.get(slot) {
            return Ok(node.clone());
        }
        let count = state.pool.len();
        let index = (usize::from(slot) / (usize::from(SLOTS) / count)).min(count - 1);
        Ok(state.pool[index].0.clone())
    }

    /// `getConnectionBySlot($slot)`.
    ///
    /// # Errors
    ///
    /// A `ClientException` when the pool is empty.
    pub fn connection_by_slot(&self, slot: u16) -> Result<SharedConnection, Exception> {
        if let Some(connection) = &lock(&self.state)?.slots[usize::from(slot)] {
            return Ok(SharedConnection::clone(connection));
        }
        let id = self.guess_node(slot)?;
        let existing = lock(&self.state)?.get(&id);
        let connection = if let Some(connection) = existing {
            connection
        } else {
            let connection = self.create_connection(&id)?;
            lock(&self.state)?
                .pool
                .push((id, SharedConnection::clone(&connection)));
            connection
        };
        lock(&self.state)?.slots[usize::from(slot)] = Some(SharedConnection::clone(&connection));
        Ok(connection)
    }

    /// `getConnectionByCommand($command)`.
    ///
    /// # Errors
    ///
    /// A `NotSupportedException` for a command without a slot.
    pub fn connection_by_command(&self, command: &Command) -> Result<SharedConnection, Exception> {
        let Some(slot) = self.strategy.slot(command) else {
            return Err(Exception::new(
                ExceptionClass::NotSupported,
                format!("Cannot use '{}' with redis-cluster.", command.id()),
            ));
        };
        self.connection_by_slot(slot)
    }

    /// `getConnectionById($id)`.
    pub fn connection_by_id(&self, id: &str) -> Result<Option<SharedConnection>, Exception> {
        Ok(lock(&self.state)?.get(id))
    }

    /// `move($connection, $slot)`.
    fn move_slot(&self, connection: &SharedConnection, slot: u16) -> Result<(), Exception> {
        let id = id_of(connection);
        let mut state = lock(&self.state)?;
        state.pool.retain(|(i, _)| *i != id);
        state
            .pool
            .push((id.clone(), SharedConnection::clone(connection)));
        state.slots[usize::from(slot)] = Some(SharedConnection::clone(connection));
        state
            .slotmap
            .set_slots(usize::from(slot), usize::from(slot), &id);
        drop(state);
        Ok(())
    }

    /// `retryCommandOnFailure($command)`.
    fn retry_command_on_failure(&self, command: &Command) -> Result<Response, Exception> {
        let mut retries = 0;
        let mut retry_after = self.retry_interval;
        loop {
            let attempt = self.connection_by_command(command).and_then(|connection| {
                let response = connection.execute(command)?;
                if let Response::Error(e) = &response
                    && e.message().contains("CLUSTERDOWN")
                {
                    return Err(Exception::new(ExceptionClass::Server, e.message()));
                }
                Ok(response)
            });
            match attempt {
                Ok(response) => return Ok(response),
                Err(exception) => {
                    thread::sleep(Duration::from_millis(retry_after));
                    retry_after *= 2;
                    if exception.class == ExceptionClass::Connection
                        && let Some(id) = &exception.connection
                    {
                        let connection = lock(&self.state)?.get(id);
                        if let Some(connection) = connection {
                            connection.disconnect();
                            lock(&self.state)?.remove(id);
                        }
                    }
                    if retries == self.retry_limit {
                        return Err(exception);
                    }
                    self.ask_slot_map(None)?;
                    retries += 1;
                }
            }
        }
    }

    /// `executeCommand($command)`: the reply, after following a `MOVED`
    /// or `ASK` redirection.
    ///
    /// # Errors
    ///
    /// As `retryCommandOnFailure()`.
    pub fn execute(&self, command: &Command) -> Result<Response, Exception> {
        let response = self.retry_command_on_failure(command)?;
        let Response::Error(error) = &response else {
            return Ok(response);
        };
        let message = error.message().to_owned();
        let mut details = message.splitn(2, ' ');
        match (details.next(), details.next()) {
            (Some("MOVED"), Some(details)) => self.on_moved_response(command, details),
            (Some("ASK"), Some(details)) => self.on_ask_response(command, details),
            _ => Ok(response),
        }
    }

    /// The node of a redirection's `host:port`.
    fn node_for(&self, id: &str) -> Result<SharedConnection, Exception> {
        self.connection_by_id(id)?
            .map_or_else(|| self.create_connection(id), Ok)
    }

    /// `onMovedResponse($command, $details)`.
    fn on_moved_response(&self, command: &Command, details: &str) -> Result<Response, Exception> {
        let mut parts = details.splitn(2, ' ');
        let slot = parts
            .next()
            .and_then(|s| s.parse::<u16>().ok())
            .unwrap_or(0);
        let id = parts.next().unwrap_or_default();
        let id = id.split(' ').next().unwrap_or_default();
        let connection = self.node_for(id)?;
        self.ask_slot_map(Some(SharedConnection::clone(&connection)))?;
        self.move_slot(&connection, slot)?;
        self.execute(command)
    }

    /// `onAskResponse($command, $details)`.
    fn on_ask_response(&self, command: &Command, details: &str) -> Result<Response, Exception> {
        let id = details.split(' ').nth(1).unwrap_or_default();
        let connection = self.node_for(id)?;
        connection.execute(&Command::raw("ASKING", Vec::new()))?;
        connection.execute(command)
    }

    /// `getIterator()`: the master of each slot range, asking the slot
    /// map first when it is empty.
    ///
    /// # Errors
    ///
    /// As [`Self::ask_slot_map`].
    pub fn nodes(&self) -> Result<Vec<SharedConnection>, Exception> {
        if lock(&self.state)?.slotmap.is_empty() {
            self.ask_slot_map(None)?;
        }
        let ids = lock(&self.state)?.slotmap.nodes();
        let mut connections = Vec::new();
        for id in ids {
            let connection = if let Some(connection) = self.connection_by_id(&id)? {
                connection
            } else {
                let connection = self.create_connection(&id)?;
                self.add(SharedConnection::clone(&connection))?;
                connection
            };
            connections.push(connection);
        }
        Ok(connections)
    }
}

/// The nodes of a replication and the one in use.
#[derive(Debug, Default)]
struct ReplicationState {
    master: Option<SharedConnection>,
    slaves: Vec<SharedConnection>,
    current: Option<SharedConnection>,
    aliases: Vec<(String, SharedConnection)>,
}

impl ReplicationState {
    fn pick_slave(&self) -> Option<SharedConnection> {
        if self.slaves.is_empty() {
            return None;
        }
        Some(SharedConnection::clone(
            &self.slaves[pick(self.slaves.len())],
        ))
    }

    fn master_or_die(&self) -> Result<SharedConnection, Exception> {
        self.master.clone().ok_or_else(|| {
            Exception::new(
                ExceptionClass::Client,
                "No master server available for replication",
            )
        })
    }
}

/// Whether two handles are the same connection.
fn same(a: Option<&SharedConnection>, b: &SharedConnection) -> bool {
    a.is_some_and(|a| SharedConnection::ptr_eq(a, b))
}

/// `Predis\Connection\Replication\MasterSlaveReplication`.
#[derive(Debug, Default)]
pub struct MasterSlaveReplication {
    strategy: ReplicationStrategy,
    state: Mutex<ReplicationState>,
}

impl MasterSlaveReplication {
    /// `new MasterSlaveReplication()`.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// `add($connection)`: the master when its `role` parameter is
    /// `master`, else a replica.
    pub fn add(&self, connection: SharedConnection) -> Result<(), Exception> {
        let mut state = lock(&self.state)?;
        if parameter(&connection, "role").as_deref() == Some("master") {
            state.master = Some(SharedConnection::clone(&connection));
        } else {
            state.slaves.push(SharedConnection::clone(&connection));
        }
        if let Some(alias) = parameter(&connection, "alias").filter(|a| !a.is_empty()) {
            state.aliases.retain(|(a, _)| *a != alias);
            state.aliases.push((alias, connection));
        }
        state.current = None;
        drop(state);
        Ok(())
    }

    /// `remove($connection)`.
    pub fn remove(&self, connection: &SharedConnection) -> Result<bool, Exception> {
        let mut state = lock(&self.state)?;
        if same(state.master.as_ref(), connection) {
            state.master = None;
        } else if let Some(at) = state
            .slaves
            .iter()
            .position(|s| SharedConnection::ptr_eq(s, connection))
        {
            state.slaves.remove(at);
        } else {
            return Ok(false);
        }
        state
            .aliases
            .retain(|(_, c)| !SharedConnection::ptr_eq(c, connection));
        state.current = None;
        drop(state);
        Ok(true)
    }

    /// `getConnectionByCommand($command)`: a replica for a read when
    /// none is in use yet, the master once a write ran.
    ///
    /// # Errors
    ///
    /// The `NotSupportedException` of a refused command, or the
    /// `MissingMasterException` without a master.
    pub fn connection_by_command(&self, command: &Command) -> Result<SharedConnection, Exception> {
        let mut state = lock(&self.state)?;
        let connection = match state.current.clone() {
            None => {
                let slave = if self.strategy.is_read_operation(command)? {
                    state.pick_slave()
                } else {
                    None
                };
                match slave {
                    Some(slave) => slave,
                    None => state.master_or_die()?,
                }
            }
            Some(current) => {
                let master = state.master_or_die()?;
                if SharedConnection::ptr_eq(&current, &master)
                    || !self.strategy.is_read_operation(command)?
                    || state.slaves.is_empty()
                {
                    master
                } else {
                    current
                }
            }
        };
        state.current = Some(SharedConnection::clone(&connection));
        drop(state);
        Ok(connection)
    }

    /// `getConnectionByAlias($alias)`.
    pub fn connection_by_alias(&self, alias: &str) -> Result<Option<SharedConnection>, Exception> {
        Ok(lock(&self.state)?
            .aliases
            .iter()
            .find(|(a, _)| a == alias)
            .map(|(_, c)| SharedConnection::clone(c)))
    }

    /// `getConnectionByRole($role)`.
    pub fn connection_by_role(&self, role: &str) -> Result<Option<SharedConnection>, Exception> {
        let state = lock(&self.state)?;
        Ok(match role {
            "master" => state.master.clone(),
            "slave" => state.pick_slave(),
            _ => None,
        })
    }

    /// `switchToMaster()`.
    ///
    /// # Errors
    ///
    /// An `InvalidArgumentException` without a master.
    pub fn switch_to_master(&self) -> Result<(), Exception> {
        let mut state = lock(&self.state)?;
        let Some(master) = state.master.clone() else {
            return Err(Exception::new(
                ExceptionClass::InvalidArgument,
                "Invalid connection or connection not found.",
            ));
        };
        state.current = Some(master);
        drop(state);
        Ok(())
    }

    /// `getCurrent()`.
    pub fn current(&self) -> Option<SharedConnection> {
        lock(&self.state).ok()?.current.clone()
    }

    /// `getMaster()`.
    pub fn master(&self) -> Option<SharedConnection> {
        lock(&self.state).ok()?.master.clone()
    }

    /// `getSlaves()`.
    pub fn slaves(&self) -> Vec<SharedConnection> {
        lock(&self.state).map_or_else(|_| Vec::new(), |state| state.slaves.clone())
    }

    /// `isConnected()`: whether the connection in use is.
    pub fn is_connected(&self) -> bool {
        self.current().is_some_and(|c| c.is_connected())
    }

    /// `connect()`: a replica, or the master.
    ///
    /// # Errors
    ///
    /// A `ClientException` without nodes, or the node's
    /// `ConnectionException`.
    pub fn connect(&self) -> Result<(), Exception> {
        let current = {
            let mut state = lock(&self.state)?;
            if state.current.is_none() {
                state.current = state.pick_slave().or_else(|| state.master.clone());
            }
            state.current.clone()
        };
        let Some(current) = current else {
            return Err(Exception::new(
                ExceptionClass::Client,
                "No available connection for replication",
            ));
        };
        current.connect()
    }

    /// `disconnect()`: every node.
    pub fn disconnect(&self) {
        let nodes = self.master().into_iter().chain(self.slaves());
        for connection in nodes {
            connection.disconnect();
        }
    }

    /// `executeCommand($command)`, with `retryCommandOnFailure()`: a
    /// failing replica is removed and the command runs again; a failing
    /// master throws.
    ///
    /// # Errors
    ///
    /// The master's `ConnectionException`, or the last one when no node
    /// is left.
    pub fn execute(&self, command: &Command) -> Result<Response, Exception> {
        loop {
            let connection = self.connection_by_command(command)?;
            let result = connection
                .execute(command)
                .and_then(|response| match response {
                    Response::Error(e) if e.error_type() == "LOADING" => {
                        Err(Exception::connection(
                            format!(
                                "Redis is loading the dataset in memory [{}]",
                                id_of(&connection)
                            ),
                            id_of(&connection),
                        ))
                    }
                    other => Ok(other),
                });
            match result {
                Ok(response) => return Ok(response),
                Err(exception) if exception.class == ExceptionClass::Connection => {
                    connection.disconnect();
                    if same(self.master().as_ref(), &connection) {
                        return Err(exception);
                    }
                    self.remove(&connection)?;
                    let state = lock(&self.state)?;
                    if state.slaves.is_empty() && state.master.is_none() {
                        return Err(exception);
                    }
                }
                Err(exception) => return Err(exception),
            }
        }
    }
}

/// The nodes of a Sentinel replication.
#[derive(Debug, Default)]
struct SentinelState {
    replication: ReplicationState,
    sentinels: Vec<PhpArray>,
    sentinel_index: usize,
    sentinel_connection: Option<SharedConnection>,
    sentinel_timeout: f64,
}

/// `Predis\Connection\Replication\SentinelReplication`.
#[derive(Debug)]
pub struct SentinelReplication {
    service: String,
    defaults: PhpArray,
    strategy: ReplicationStrategy,
    state: Mutex<SentinelState>,
    retry_limit: u32,
    retry_wait: u64,
}

impl SentinelReplication {
    /// `new SentinelReplication($service, $sentinels, $factory)`.
    ///
    /// # Errors
    ///
    /// An `InvalidArgumentException` for parameters that are not a URI
    /// or an array.
    pub fn new(service: &str, sentinels: &[Value], defaults: PhpArray) -> Result<Self, Exception> {
        let sentinels = sentinels
            .iter()
            .map(parameters_array)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            service: service.to_owned(),
            defaults,
            strategy: ReplicationStrategy::new(),
            state: Mutex::new(SentinelState {
                sentinels,
                sentinel_timeout: 0.100,
                ..SentinelState::default()
            }),
            retry_limit: 20,
            retry_wait: 1000,
        })
    }

    /// The parameters of the Sentinels, as given.
    pub fn sentinels(&self) -> Vec<PhpArray> {
        lock(&self.state).map_or_else(|_| Vec::new(), |state| state.sentinels.clone())
    }

    /// `setSentinelTimeout($timeout)`.
    pub fn set_sentinel_timeout(&self, timeout: f64) -> Result<(), Exception> {
        lock(&self.state)?.sentinel_timeout = timeout;
        Ok(())
    }

    /// `setRetryLimit($retry)`.
    pub const fn set_retry_limit(&mut self, retry: u32) {
        self.retry_limit = retry;
    }

    /// `setRetryWait($milliseconds)`.
    pub const fn set_retry_wait(&mut self, milliseconds: u64) {
        self.retry_wait = milliseconds;
    }

    /// `getSentinelConnection()`: the Sentinel in use, else the next one
    /// (without a database or user; with the Sentinel timeout unless its
    /// parameters set one).
    ///
    /// # Errors
    ///
    /// A `ClientException` once every Sentinel was tried.
    pub fn sentinel_connection(&self) -> Result<SharedConnection, Exception> {
        let mut state = lock(&self.state)?;
        if let Some(connection) = &state.sentinel_connection {
            return Ok(SharedConnection::clone(connection));
        }
        if state.sentinel_index >= state.sentinels.len() {
            state.sentinel_index = 0;
            return Err(Exception::new(
                ExceptionClass::Client,
                "No sentinel server available for autodiscovery.",
            ));
        }
        let mut parameters = state.sentinels[state.sentinel_index].clone();
        state.sentinel_index += 1;
        parameters.insert("database", Value::Null);
        parameters.insert("username", Value::Null);
        if parameters.get(&Key::from("password")).is_none() {
            parameters.insert("password", Value::Null);
        }
        if parameters
            .get(&Key::from("timeout"))
            .is_none_or(|v| matches!(v, Value::Null))
        {
            parameters.insert("timeout", Value::Float(state.sentinel_timeout));
        }
        let connection = create_node(&parameters, &self.defaults)?;
        state.sentinel_connection = Some(SharedConnection::clone(&connection));
        drop(state);
        Ok(connection)
    }

    /// `handleSentinelErrorResponse()`.
    fn sentinel_error(sentinel: &SharedConnection, error: &Error) -> Exception {
        if error.error_type() == "IDONTKNOW" {
            Exception::connection(error.message(), id_of(sentinel))
        } else {
            Exception::new(ExceptionClass::Server, error.message())
        }
    }

    /// Runs a Sentinel query on the Sentinels in turn while they fail
    /// to connect (`goto SENTINEL_QUERY`).
    fn query<T>(
        &self,
        query: impl Fn(&SharedConnection) -> Result<T, Exception>,
    ) -> Result<T, Exception> {
        loop {
            let sentinel = self.sentinel_connection()?;
            match query(&sentinel) {
                Err(e) if e.class == ExceptionClass::Connection => {
                    lock(&self.state)?.sentinel_connection = None;
                }
                other => return other,
            }
        }
    }

    /// `querySentinelForMaster($sentinel, $service)`.
    fn query_master(&self, sentinel: &SharedConnection) -> Result<PhpArray, Exception> {
        let payload = sentinel.execute(&Command::raw(
            "SENTINEL",
            vec![
                Value::from("get-master-addr-by-name"),
                Value::from(self.service.as_str()),
            ],
        ))?;
        let address = match payload {
            Response::Error(e) => return Err(Self::sentinel_error(sentinel, &e)),
            Response::Value(Value::Array(address)) => address,
            _ => {
                return Err(Exception::new(
                    ExceptionClass::Server,
                    "ERR No such master with that name",
                ));
            }
        };
        let mut parameters = PhpArray::new();
        parameters.insert(
            "host",
            address.get(&Key::Int(0)).cloned().unwrap_or(Value::Null),
        );
        parameters.insert(
            "port",
            address.get(&Key::Int(1)).cloned().unwrap_or(Value::Null),
        );
        parameters.insert("role", Value::from("master"));
        Ok(parameters)
    }

    /// `querySentinelForSlaves($sentinel, $service)`: the replicas that
    /// are up.
    fn query_slaves(&self, sentinel: &SharedConnection) -> Result<Vec<PhpArray>, Exception> {
        let payload = sentinel.execute(&Command::raw(
            "SENTINEL",
            vec![Value::from("slaves"), Value::from(self.service.as_str())],
        ))?;
        let slaves = match payload {
            Response::Error(e) => return Err(Self::sentinel_error(sentinel, &e)),
            Response::Value(Value::Array(slaves)) => slaves,
            _ => return Ok(Vec::new()),
        };
        let mut out = Vec::new();
        for (_, slave) in slaves.iter() {
            let Value::Array(slave) = slave else {
                continue;
            };
            let at = |i: i64| slave.get(&Key::Int(i)).map_or_default(string_of);
            let flags = at(9);
            if flags
                .split(',')
                .any(|f| matches!(f, "s_down" | "o_down" | "disconnected"))
            {
                continue;
            }
            if at(31) == "err" {
                continue;
            }
            let mut parameters = PhpArray::new();
            parameters.insert("host", Value::from(at(3)));
            parameters.insert("port", Value::from(at(5)));
            parameters.insert("role", Value::from("slave"));
            out.push(parameters);
        }
        Ok(out)
    }

    /// `getMaster()`: the master the Sentinels name.
    ///
    /// # Errors
    ///
    /// The `ServerException` of an unknown service, or a
    /// `ClientException` once every Sentinel failed.
    pub fn master(&self) -> Result<SharedConnection, Exception> {
        if let Some(master) = &lock(&self.state)?.replication.master {
            return Ok(SharedConnection::clone(master));
        }
        let parameters = self.query(|sentinel| self.query_master(sentinel))?;
        let master = create_node(&parameters, &self.defaults)?;
        let mut state = lock(&self.state)?;
        state.replication.master = Some(SharedConnection::clone(&master));
        state.replication.current = None;
        drop(state);
        Ok(master)
    }

    /// `getSlaves()`.
    ///
    /// # Errors
    ///
    /// As [`Self::master`].
    pub fn slaves(&self) -> Result<Vec<SharedConnection>, Exception> {
        {
            let state = lock(&self.state)?;
            if !state.replication.slaves.is_empty() {
                return Ok(state.replication.slaves.clone());
            }
        }
        let parameters = self.query(|sentinel| self.query_slaves(sentinel))?;
        let mut slaves = Vec::new();
        for parameters in parameters {
            slaves.push(create_node(&parameters, &self.defaults)?);
        }
        let mut state = lock(&self.state)?;
        if !slaves.is_empty() {
            state.replication.current = None;
        }
        state.replication.slaves.extend(slaves);
        Ok(state.replication.slaves.clone())
    }

    /// `pickSlave()`.
    fn pick_slave(&self) -> Result<Option<SharedConnection>, Exception> {
        let slaves = self.slaves()?;
        Ok((!slaves.is_empty()).then(|| SharedConnection::clone(&slaves[pick(slaves.len())])))
    }

    /// `getConnectionInternal($command)`.
    fn connection_internal(&self, command: &Command) -> Result<SharedConnection, Exception> {
        let (current, master) = {
            let state = lock(&self.state)?;
            (
                state.replication.current.clone(),
                state.replication.master.clone(),
            )
        };
        let Some(current) = current else {
            let slave = if self.strategy.is_read_operation(command)? {
                self.pick_slave()?
            } else {
                None
            };
            let current = match slave {
                Some(slave) => slave,
                None => self.master()?,
            };
            lock(&self.state)?.replication.current = Some(SharedConnection::clone(&current));
            return Ok(current);
        };
        if same(master.as_ref(), &current) {
            return Ok(current);
        }
        if !self.strategy.is_read_operation(command)? {
            let master = self.master()?;
            lock(&self.state)?.replication.current = Some(SharedConnection::clone(&master));
            return Ok(master);
        }
        Ok(current)
    }

    /// `assertConnectionRole($connection, $role)`: `ROLE` must answer
    /// the role.
    fn assert_connection_role(connection: &SharedConnection, role: &str) -> Result<(), Exception> {
        let actual = connection.execute(&Command::raw("ROLE", Vec::new()))?;
        let actual = match actual {
            Response::Error(e) => {
                return Err(Exception::connection(e.message(), id_of(connection)));
            }
            Response::Value(Value::Array(reply)) => {
                reply.get(&Key::Int(0)).map_or_default(string_of)
            }
            _ => String::new(),
        };
        if actual != role {
            return Err(Exception::connection(
                format!("Expected {role} but got {actual} [{}]", id_of(connection)),
                id_of(connection),
            ));
        }
        Ok(())
    }

    /// `getConnectionByCommand($command)`: the node, whose role is
    /// checked when it is not connected yet.
    ///
    /// # Errors
    ///
    /// As [`Self::master`], or a `RoleException` (here a
    /// `ConnectionException`) for a node of the wrong role.
    pub fn connection_by_command(&self, command: &Command) -> Result<SharedConnection, Exception> {
        let connection = self.connection_internal(command)?;
        if !connection.is_connected() {
            let has_slaves = !lock(&self.state)?.replication.slaves.is_empty();
            let role = if self.strategy.is_read_operation(command)? && has_slaves {
                "slave"
            } else {
                "master"
            };
            Self::assert_connection_role(&connection, role)?;
        }
        Ok(connection)
    }

    /// `switchToMaster()`.
    ///
    /// # Errors
    ///
    /// As [`Self::master`], or the master's `ConnectionException`.
    pub fn switch_to_master(&self) -> Result<(), Exception> {
        let master = self.master()?;
        let current = lock(&self.state)?.replication.current.clone();
        if same(current.as_ref(), &master) {
            return Ok(());
        }
        master.connect()?;
        if let Some(current) = current {
            current.disconnect();
        }
        lock(&self.state)?.replication.current = Some(master);
        Ok(())
    }

    /// `getCurrent()`.
    pub fn current(&self) -> Option<SharedConnection> {
        lock(&self.state).ok()?.replication.current.clone()
    }

    /// `isConnected()`.
    pub fn is_connected(&self) -> bool {
        self.current().is_some_and(|c| c.is_connected())
    }

    /// `connect()`: a replica, or the master.
    ///
    /// # Errors
    ///
    /// As [`Self::master`].
    pub fn connect(&self) -> Result<(), Exception> {
        let current = lock(&self.state)?.replication.current.clone();
        let current = if let Some(current) = current {
            current
        } else {
            let current = match self.pick_slave()? {
                Some(slave) => slave,
                None => self.master()?,
            };
            lock(&self.state)?.replication.current = Some(SharedConnection::clone(&current));
            current
        };
        current.connect()
    }

    /// `disconnect()`: the master and the replicas.
    pub fn disconnect(&self) {
        let nodes: Vec<SharedConnection> = lock(&self.state).map_or_else(
            |_| Vec::new(),
            |state| {
                let r = &state.replication;
                r.master.iter().chain(&r.slaves).cloned().collect()
            },
        );
        for connection in nodes {
            connection.disconnect();
        }
    }

    /// `wipeServerList()`.
    fn wipe_server_list(&self) -> Result<(), Exception> {
        lock(&self.state)?.replication = ReplicationState::default();
        Ok(())
    }

    /// `executeCommand($command)`, with `retryCommandOnFailure()`: after
    /// a communication error the nodes are asked of the Sentinels again.
    ///
    /// # Errors
    ///
    /// The last `ConnectionException` after the retries, or any other
    /// exception at once.
    pub fn execute(&self, command: &Command) -> Result<Response, Exception> {
        let mut retries = 0;
        loop {
            let result = self
                .connection_by_command(command)
                .and_then(|connection| connection.execute(command));
            match result {
                Err(exception) if exception.class == ExceptionClass::Connection => {
                    let failed = {
                        let state = lock(&self.state)?;
                        let r = &state.replication;
                        r.master
                            .iter()
                            .chain(&r.slaves)
                            .chain(&state.sentinel_connection)
                            .find(|c| exception.connection.as_deref() == Some(&id_of(c)))
                            .cloned()
                    };
                    self.wipe_server_list()?;
                    if let Some(failed) = failed {
                        failed.disconnect();
                    }
                    if retries == self.retry_limit {
                        return Err(exception);
                    }
                    thread::sleep(Duration::from_millis(self.retry_wait));
                    retries += 1;
                }
                other => return other,
            }
        }
    }
}
