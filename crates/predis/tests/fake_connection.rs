//! The mock connections of upstream's client, pipeline, transaction and
//! consumer tests (`getMockBuilder(NodeConnectionInterface::class)` and the
//! others): each method does what the test sets, or what PHPUnit's mock
//! does by default (nothing, `null`, `false`), and every call is kept for
//! the test's `expects()`.
//!
//! Upstream: none

use std::collections::VecDeque;
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, Weak};

use php2rs_compatibility_tools::value::Value;
use php2rs_predis_predis::cluster::RedisStrategy;
use php2rs_predis_predis::command::Command;
use php2rs_predis_predis::connection::cluster::RedisCluster;
use php2rs_predis_predis::connection::{
    AggregateConnection, ClusterConnection, Connection, NodeConnection, ReplicationConnection,
    Selection, SharedConnection, SharedNode, SharedStream,
};
use php2rs_predis_predis::parameters::Parameters;
use php2rs_predis_predis::{Exception, Response};

use crate::mock_connection::Shared;

/// What a command method does.
type CommandFn = Box<dyn FnMut(&Command) -> Result<Response, Exception> + Send>;
/// What `write()` does.
type SendFn = Box<dyn FnMut(&str) -> Result<(), Exception> + Send>;
/// What `writeRequest()` does.
type WriteFn = Box<dyn FnMut() -> Result<(), Exception> + Send>;
/// What `read()` does.
type ReadFn = Box<dyn FnMut() -> Result<Response, Exception> + Send>;

/// A call of a mock connection: its method and command.
#[derive(Debug, Clone)]
pub struct Call {
    pub method: &'static str,
    pub command: Option<Command>,
}

impl Call {
    /// `isRedisCommand($id, $arguments)`: the command's id and arguments.
    pub fn is_command(&self, id: &str, arguments: &[Value]) -> bool {
        self.command.as_ref().is_some_and(|command| {
            let actual: Vec<_> = command.arguments().values().cloned().collect();
            command.id() == id
                && actual.len() == arguments.len()
                && actual.iter().zip(arguments).all(|(a, b)| a.identical(b))
        })
    }
}

/// `getMockBuilder(NodeConnectionInterface::class)->getMock()`.
pub struct FakeNode {
    this: Weak<Self>,
    parameters: Parameters,
    calls: Mutex<Vec<Call>>,
    execute: Mutex<Option<CommandFn>>,
    read_response: Mutex<Option<CommandFn>>,
    read: Mutex<Option<ReadFn>>,
    connected: AtomicBool,
    tracks_connection: AtomicBool,
    send: Mutex<Option<SendFn>>,
    writes: Mutex<Vec<String>>,
    disconnect: Mutex<Option<Box<dyn FnMut() + Send>>>,
    peer_names: Mutex<VecDeque<Option<String>>>,
    write_request: Mutex<Option<WriteFn>>,
    is_silent: AtomicBool,
}

impl fmt::Debug for FakeNode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FakeNode")
            .field("calls", &self.calls)
            .finish_non_exhaustive()
    }
}

impl FakeNode {
    /// A node of `tcp://127.0.0.1:6379`.
    pub fn new() -> Shared<Self> {
        Self::with_parameters(Parameters::default())
    }

    /// A node with these parameters.
    pub fn with_parameters(parameters: Parameters) -> Shared<Self> {
        Shared::new_cyclic(|this| Self {
            this: Weak::clone(this),
            parameters,
            calls: Mutex::default(),
            execute: Mutex::default(),
            read_response: Mutex::default(),
            read: Mutex::default(),
            connected: AtomicBool::new(false),
            tracks_connection: AtomicBool::new(false),
            send: Mutex::default(),
            writes: Mutex::default(),
            disconnect: Mutex::default(),
            peer_names: Mutex::default(),
            write_request: Mutex::default(),
            is_silent: AtomicBool::new(false),
        })
    }

    /// `->method('executeCommand')->willReturnCallback(...)`.
    pub fn on_execute(
        &self,
        f: impl FnMut(&Command) -> Result<Response, Exception> + Send + 'static,
    ) -> &Self {
        *self.execute.lock().unwrap() = Some(Box::new(f));
        self
    }

    /// `->method('executeCommand')->willReturnOnConsecutiveCalls(...)`.
    pub fn on_execute_replies(&self, replies: Vec<Response>) -> &Self {
        let mut replies = replies.into_iter();
        self.on_execute(move |command| {
            Ok(replies
                .next()
                .unwrap_or_else(|| panic!("one executeCommand({}) too many", command.id())))
        })
    }

    /// [`Self::on_execute_replies`] with exceptions among the replies.
    pub fn on_execute_results(&self, results: Vec<Result<Response, Exception>>) -> &Self {
        let mut results = results.into_iter();
        self.on_execute(move |command| {
            results
                .next()
                .unwrap_or_else(|| panic!("one executeCommand({}) too many", command.id()))
        })
    }

    /// `->method('write')->willReturnCallback(...)`.
    pub fn on_send(&self, f: impl FnMut(&str) -> Result<(), Exception> + Send + 'static) -> &Self {
        *self.send.lock().unwrap() = Some(Box::new(f));
        self
    }

    /// `->method('write')` throws these first.
    pub fn on_send_failures(&self, failures: Vec<Exception>) -> &Self {
        let mut failures = failures.into_iter();
        self.on_send(move |_| failures.next().map_or(Ok(()), Err))
    }

    /// `->method('disconnect')->willReturnCallback(...)`.
    pub fn on_disconnect(&self, f: impl FnMut() + Send + 'static) -> &Self {
        *self.disconnect.lock().unwrap() = Some(Box::new(f));
        self
    }

    /// `->method('writeRequest')->willReturnCallback(...)`.
    pub fn on_write_request(
        &self,
        f: impl FnMut() -> Result<(), Exception> + Send + 'static,
    ) -> &Self {
        *self.write_request.lock().unwrap() = Some(Box::new(f));
        self
    }

    /// `->method('getPeerName')->willReturnOnConsecutiveCalls(...)`.
    pub fn on_peer_names(&self, names: &[Option<&str>]) -> &Self {
        let names = names.iter().map(|name| name.map(str::to_owned));
        *self.peer_names.lock().unwrap() = names.collect();
        self
    }

    /// `->method('isConnected')->willReturn(true)`.
    pub fn set_connected(&self) {
        self.connected.store(true, Ordering::SeqCst);
    }

    /// `->method('hasDataToRead')->willReturn(false)`.
    pub fn set_silent(&self) {
        self.is_silent.store(true, Ordering::SeqCst);
    }

    /// Each command opens the connection, and `disconnect()` closes it.
    pub fn track_connection(&self) {
        self.tracks_connection.store(true, Ordering::SeqCst);
        self.set_connected();
    }

    fn track(&self, is_connected: bool) {
        if self.tracks_connection.load(Ordering::SeqCst) {
            self.connected.store(is_connected, Ordering::SeqCst);
        }
    }

    /// `->method('readResponse')->willReturnCallback(...)`.
    pub fn on_read_response(
        &self,
        f: impl FnMut(&Command) -> Result<Response, Exception> + Send + 'static,
    ) -> &Self {
        *self.read_response.lock().unwrap() = Some(Box::new(f));
        self
    }

    /// `->method('readResponse')->willReturnOnConsecutiveCalls(...)`.
    pub fn on_read_response_replies(&self, replies: Vec<Response>) -> &Self {
        let mut replies = replies.into_iter();
        self.on_read_response(move |command| {
            Ok(replies
                .next()
                .unwrap_or_else(|| panic!("one readResponse({}) too many", command.id())))
        })
    }

    /// `->method('read')->willReturnOnConsecutiveCalls(...)`.
    pub fn on_read_replies(&self, replies: Vec<Response>) -> &Self {
        let mut replies = replies.into_iter();
        *self.read.lock().unwrap() = Some(Box::new(move || {
            Ok(replies
                .next()
                .unwrap_or_else(|| panic!("one read() too many")))
        }));
        self
    }

    /// The node as the connection of a client.
    pub fn connection(&self) -> SharedConnection {
        self.this.upgrade().unwrap() as SharedConnection
    }

    /// Every call, in order.
    pub fn calls(&self) -> Vec<Call> {
        self.calls.lock().unwrap().clone()
    }

    /// What each `write()` was given.
    pub fn writes(&self) -> Vec<String> {
        self.writes.lock().unwrap().clone()
    }

    /// The calls of a method.
    pub fn calls_of(&self, method: &str) -> Vec<Call> {
        self.calls()
            .into_iter()
            .filter(|call| call.method == method)
            .collect()
    }

    /// How many times a method was called.
    pub fn count(&self, method: &str) -> usize {
        self.calls_of(method).len()
    }

    /// The ids of the commands of a method's calls.
    pub fn commands(&self, method: &str) -> Vec<String> {
        let calls = self.calls_of(method).into_iter();
        calls
            .filter_map(|call| call.command.map(|command| command.id().to_owned()))
            .collect()
    }

    fn called(&self, method: &'static str, command: Option<&Command>) {
        let command = command.cloned();
        self.calls.lock().unwrap().push(Call { method, command });
    }
}

impl Connection for FakeNode {
    fn connect(&self) -> Result<(), Exception> {
        self.called("connect", None);
        Ok(())
    }

    fn disconnect(&self) {
        self.called("disconnect", None);
        self.track(false);
        if let Some(disconnect) = self.disconnect.lock().unwrap().as_mut() {
            disconnect();
        }
    }

    fn is_connected(&self) -> bool {
        self.called("isConnected", None);
        self.connected.load(Ordering::SeqCst)
    }

    fn write_request(&self, command: &Command) -> Result<(), Exception> {
        self.called("writeRequest", Some(command));
        let mut write = self.write_request.lock().unwrap();
        write.as_mut().map_or(Ok(()), |write| write())
    }

    fn read_response(&self, command: &Command) -> Result<Response, Exception> {
        self.called("readResponse", Some(command));
        let mut read = self.read_response.lock().unwrap();
        read.as_mut()
            .map_or(Ok(Response::Value(Value::Null)), |read| read(command))
    }

    fn execute(&self, command: &Command) -> Result<Response, Exception> {
        self.called("executeCommand", Some(command));
        self.track(true);
        let mut execute = self.execute.lock().unwrap();
        execute
            .as_mut()
            .map_or(Ok(Response::Value(Value::Null)), |execute| execute(command))
    }

    fn write(&self, buffer: &[u8]) -> Result<(), Exception> {
        self.called("write", None);
        let buffer = String::from_utf8_lossy(buffer).into_owned();
        self.writes.lock().unwrap().push(buffer.clone());
        let mut send = self.send.lock().unwrap();
        send.as_mut().map_or(Ok(()), |send| send(&buffer))
    }

    fn read(&self) -> Result<Response, Exception> {
        self.called("read", None);
        let mut read = self.read.lock().unwrap();
        read.as_mut()
            .map_or(Ok(Response::Value(Value::Null)), |read| read())
    }

    fn connection_parameters(&self) -> Option<Parameters> {
        Some(self.parameters.clone())
    }

    fn as_node(&self) -> Option<&dyn NodeConnection> {
        Some(self)
    }
}

impl NodeConnection for FakeNode {
    fn shared(&self) -> Option<SharedNode> {
        self.this.upgrade().map(|node| node as SharedNode)
    }

    fn parameters(&self) -> &Parameters {
        &self.parameters
    }

    fn add_connect_command(&self, command: Command) {
        self.called("addConnectCommand", Some(&command));
    }

    fn has_data_to_read(&self) -> bool {
        self.called("hasDataToRead", None);
        !self.is_silent.load(Ordering::SeqCst)
    }

    fn peer_name(&self) -> Option<String> {
        self.peer_names.lock().unwrap().pop_front().flatten()
    }

    fn resource(&self) -> Result<Option<SharedStream>, Exception> {
        Ok(None)
    }
}

/// The kind of a [`FakeAggregate`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `AggregateConnectionInterface`.
    Aggregate,
    /// `ClusterInterface`.
    Cluster,
    /// `ReplicationInterface`.
    Replication,
}

/// The `getClusterStrategy()` of a [`FakeAggregate`].
#[derive(Debug)]
pub enum Slots {
    /// `new RedisStrategy()`.
    Redis(RedisStrategy),
    /// A mock of `StrategyInterface`.
    Mock {
        /// What `getSlot()` gives one time each, and then again and again.
        commands: Mutex<(VecDeque<Option<u32>>, Option<u32>)>,
        /// `getSlotByKey()`.
        key: u32,
        /// `checkSameSlotForKeys()`.
        is_same: bool,
    },
}

impl Slots {
    /// A mock whose methods give this slot.
    pub const fn fixed(slot: u32) -> Self {
        Self::Mock {
            commands: Mutex::new((VecDeque::new(), Some(slot))),
            key: slot,
            is_same: true,
        }
    }

    /// A mock that knows no slot of a command.
    pub const fn unknown() -> Self {
        Self::Mock {
            commands: Mutex::new((VecDeque::new(), None)),
            key: 0,
            is_same: true,
        }
    }

    /// A mock whose `getSlot()` gives these.
    pub fn of_commands(slots: &[Option<u32>]) -> Self {
        Self::Mock {
            commands: Mutex::new((slots.iter().copied().collect(), None)),
            key: 1,
            is_same: true,
        }
    }

    /// A mock of a strategy that finds keys of several slots.
    pub const fn different() -> Self {
        Self::Mock {
            commands: Mutex::new((VecDeque::new(), None)),
            key: 0,
            is_same: false,
        }
    }
}

/// What `getConnectionByCommand()` gives.
type RouteFn = Box<dyn FnMut(&Command) -> Result<SharedNode, Exception> + Send>;
/// What `getConnectionBy$selector()` gives.
type ByFn = Box<dyn Fn(&str, &Selection<'_>) -> Option<SharedConnection> + Send + Sync>;

/// `getMockBuilder(AggregateConnectionInterface::class)` (or a cluster, or
/// a replication): its requests go to a [`FakeNode`], and
/// `switchToMaster()` is counted.
pub struct FakeAggregate {
    kind: Kind,
    node: Shared<FakeNode>,
    selectors: Vec<&'static str>,
    by: Option<ByFn>,
    selections: Mutex<Vec<(String, String)>>,
    switches: AtomicUsize,
    parameters: Parameters,
    route: Mutex<Option<RouteFn>>,
    routes: AtomicUsize,
    removals: AtomicUsize,
    redis_cluster: Option<Shared<RedisCluster>>,
    slots: Slots,
    /// `getCurrent()` of a replication.
    current: Option<SharedNode>,
    executed: Mutex<Vec<String>>,
    /// `getIterator()` of a cluster.
    nodes: Vec<SharedNode>,
}

impl fmt::Debug for FakeAggregate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FakeAggregate")
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

impl FakeAggregate {
    /// An aggregate of this kind.
    pub fn new(kind: Kind) -> Shared<Self> {
        Shared::new(Self::build(kind, Parameters::default()))
    }

    /// An aggregate with these `getParameters()`, whose
    /// `getConnectionByCommand()` gives what `route` gives.
    pub fn routing(
        kind: Kind,
        parameters: Parameters,
        route: impl FnMut(&Command) -> Result<SharedNode, Exception> + Send + 'static,
    ) -> Shared<Self> {
        Shared::new(Self {
            route: Mutex::new(Some(Box::new(route))),
            ..Self::build(kind, parameters)
        })
    }

    /// [`Self::routing`] of a `RedisCluster`; its slots are asked of `slots`.
    pub fn redis_cluster(
        parameters: Parameters,
        slots: Shared<RedisCluster>,
        route: impl FnMut(&Command) -> Result<SharedNode, Exception> + Send + 'static,
    ) -> Shared<Self> {
        Shared::new(Self {
            route: Mutex::new(Some(Box::new(route))),
            redis_cluster: Some(slots),
            ..Self::build(Kind::Cluster, parameters)
        })
    }

    /// An aggregate with the parameters of `node`, which is the node of all
    /// commands and has the slots of `slots`.
    pub fn holding(kind: Kind, node: &Shared<FakeNode>, slots: Slots) -> Shared<Self> {
        Shared::new(Self {
            node: Shared::clone(node),
            current: node.shared(),
            slots,
            ..Self::build(kind, node.parameters.clone())
        })
    }

    /// A cluster whose `getIterator()` gives these nodes.
    pub fn of_nodes(nodes: &[Shared<FakeNode>]) -> Shared<Self> {
        Shared::new(Self {
            nodes: nodes.iter().filter_map(|node| node.shared()).collect(),
            ..Self::build(Kind::Cluster, Parameters::default())
        })
    }

    fn build(kind: Kind, parameters: Parameters) -> Self {
        Self {
            kind,
            node: FakeNode::with_parameters(parameters.clone()),
            selectors: vec!["id", "command"],
            by: None,
            selections: Mutex::default(),
            switches: AtomicUsize::new(0),
            parameters,
            route: Mutex::default(),
            routes: AtomicUsize::new(0),
            removals: AtomicUsize::new(0),
            redis_cluster: None,
            slots: Slots::unknown(),
            current: None,
            executed: Mutex::default(),
            nodes: Vec::new(),
        }
    }

    /// An aggregate with these `getConnectionBy*()` methods (`addMethods`),
    /// which give what `by` gives.
    pub fn selecting(
        selectors: &[&'static str],
        by: impl Fn(&str, &Selection<'_>) -> Option<SharedConnection> + Send + Sync + 'static,
    ) -> Shared<Self> {
        let mut aggregate = Self {
            by: Some(Box::new(by)),
            ..Self::build(Kind::Aggregate, Parameters::default())
        };
        aggregate.selectors.extend(selectors);
        Shared::new(aggregate)
    }

    /// The aggregate as the connection of a client.
    pub fn connection(self: &Shared<Self>) -> SharedConnection {
        Shared::clone(self) as SharedConnection
    }

    /// The node that takes the requests.
    pub fn node(&self) -> &FakeNode {
        &self.node
    }

    /// How many times `switchToMaster()` was called.
    pub fn switches(&self) -> usize {
        self.switches.load(Ordering::SeqCst)
    }

    /// How many times `getConnectionByCommand()` was called.
    pub fn routes(&self) -> usize {
        self.routes.load(Ordering::SeqCst)
    }

    /// The ids of the commands that `executeCommand()` was given.
    pub fn executed(&self) -> Vec<String> {
        self.executed.lock().unwrap().clone()
    }

    /// How many times `remove()` was called.
    pub fn removals(&self) -> usize {
        self.removals.load(Ordering::SeqCst)
    }

    /// The selections, as `(selector, value)`.
    pub fn selections(&self) -> Vec<(String, String)> {
        self.selections.lock().unwrap().clone()
    }
}

impl Connection for FakeAggregate {
    fn connect(&self) -> Result<(), Exception> {
        self.node.connect()
    }

    fn disconnect(&self) {
        self.node.disconnect();
    }

    fn is_connected(&self) -> bool {
        self.node.is_connected()
    }

    fn write_request(&self, command: &Command) -> Result<(), Exception> {
        self.node.write_request(command)
    }

    fn read_response(&self, command: &Command) -> Result<Response, Exception> {
        self.node.read_response(command)
    }

    fn execute(&self, command: &Command) -> Result<Response, Exception> {
        self.executed.lock().unwrap().push(command.id().to_owned());
        self.node.execute(command)
    }

    fn write(&self, buffer: &[u8]) -> Result<(), Exception> {
        self.node.write(buffer)
    }

    fn read(&self) -> Result<Response, Exception> {
        self.node.read()
    }

    fn connection_parameters(&self) -> Option<Parameters> {
        Some(self.parameters.clone())
    }

    fn as_aggregate(&self) -> Option<&dyn AggregateConnection> {
        Some(self)
    }

    fn as_cluster(&self) -> Option<&dyn ClusterConnection> {
        (self.kind == Kind::Cluster).then_some(self)
    }

    fn as_redis_cluster(&self) -> Option<&RedisCluster> {
        self.redis_cluster.as_deref()
    }

    fn as_replication(&self) -> Option<&dyn ReplicationConnection> {
        (self.kind == Kind::Replication).then_some(self)
    }

    fn connection_by(
        &self,
        selector: &str,
        value: &Selection<'_>,
    ) -> Option<Result<Option<SharedConnection>, Exception>> {
        if !self.selectors.contains(&selector) {
            return None;
        }
        let value_text = value.string();
        self.selections
            .lock()
            .unwrap()
            .push((selector.to_owned(), value_text));
        Some(Ok(self.by.as_ref().and_then(|by| by(selector, value))))
    }
}

impl AggregateConnection for FakeAggregate {
    fn add(&self, _connection: SharedNode) {}

    fn remove(&self, _connection: &dyn NodeConnection) -> bool {
        self.removals.fetch_add(1, Ordering::SeqCst);
        false
    }

    fn connection_by_command(&self, command: &Command) -> Result<SharedNode, Exception> {
        self.routes.fetch_add(1, Ordering::SeqCst);
        let mut route = self.route.lock().unwrap();
        route
            .as_mut()
            .map_or_else(|| Ok(self.node.shared().unwrap()), |route| route(command))
    }

    fn connection_by_id(&self, _id: &str) -> Option<SharedNode> {
        None
    }
}

impl ClusterConnection for FakeAggregate {
    fn nodes(&self) -> Result<Vec<SharedNode>, Exception> {
        Ok(self.nodes.clone())
    }

    fn execute_on_each_node(&self, command: &Command) -> Result<Vec<Response>, Exception> {
        self.node.execute(command).map(|response| vec![response])
    }

    fn command_slot(&self, command: &Command) -> Result<Option<u32>, Exception> {
        match &self.slots {
            Slots::Redis(strategy) => Ok(strategy.slot(command).map(u32::from)),
            Slots::Mock { commands, .. } => {
                let mut commands = commands.lock().unwrap();
                let next = commands.0.pop_front();
                Ok(next.unwrap_or(commands.1))
            }
        }
    }

    fn key_slot(&self, key: &[u8]) -> Result<u32, Exception> {
        match &self.slots {
            Slots::Redis(strategy) => Ok(strategy.slot_by_key(key).into()),
            Slots::Mock { key, .. } => Ok(*key),
        }
    }

    fn has_same_slot(&self, keys: &[Vec<u8>]) -> bool {
        match &self.slots {
            Slots::Redis(strategy) => strategy.has_same_slot(keys),
            Slots::Mock { is_same, .. } => *is_same,
        }
    }
}

impl ReplicationConnection for FakeAggregate {
    fn switch_to(&self, _connection: &SharedNode) -> Result<(), Exception> {
        Ok(())
    }

    fn switch_to_master(&self) -> Result<(), Exception> {
        self.switches.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    fn switch_to_slave(&self) -> Result<(), Exception> {
        Ok(())
    }

    fn current(&self) -> Option<SharedNode> {
        self.current.clone()
    }

    fn master(&self) -> Result<Option<SharedNode>, Exception> {
        Ok(None)
    }

    fn slaves(&self) -> Result<Vec<SharedNode>, Exception> {
        Ok(Vec::new())
    }
}
