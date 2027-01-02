//! The mock connections of upstream's client, pipeline, transaction and
//! consumer tests (`getMockBuilder(NodeConnectionInterface::class)` and the
//! others): each method does what the test sets, or what PHPUnit's mock
//! does by default (nothing, `null`, `false`), and every call is kept for
//! the test's `expects()`.
//!
//! Upstream: none

use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, Weak};

use php2rs_compatibility_tools::value::Value;
use php2rs_predis_predis::command::Command;
use php2rs_predis_predis::connection::{
    AggregateConnection, ClusterConnection, Connection, NodeConnection, ReplicationConnection,
    Selection, SharedConnection, SharedNode, SharedStream,
};
use php2rs_predis_predis::parameters::Parameters;
use php2rs_predis_predis::{Exception, Response};

use crate::mock_connection::Shared;

/// What a command method does.
type CommandFn = Box<dyn FnMut(&Command) -> Result<Response, Exception> + Send>;
/// What `writeRequest()` does.
type WriteFn = Box<dyn FnMut(&Command) -> Result<(), Exception> + Send>;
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
    write: Mutex<Option<WriteFn>>,
    read_response: Mutex<Option<CommandFn>>,
    read: Mutex<Option<ReadFn>>,
    connected: AtomicBool,
    written: Mutex<Vec<u8>>,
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
            write: Mutex::default(),
            read_response: Mutex::default(),
            read: Mutex::default(),
            connected: AtomicBool::new(false),
            written: Mutex::default(),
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

    /// `->method('writeRequest')->willReturnCallback(...)`.
    pub fn on_write(
        &self,
        f: impl FnMut(&Command) -> Result<(), Exception> + Send + 'static,
    ) -> &Self {
        *self.write.lock().unwrap() = Some(Box::new(f));
        self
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

    /// What `write()` was given.
    pub fn written(&self) -> String {
        String::from_utf8_lossy(&self.written.lock().unwrap()).into_owned()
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
    }

    fn is_connected(&self) -> bool {
        self.called("isConnected", None);
        self.connected.load(Ordering::SeqCst)
    }

    fn write_request(&self, command: &Command) -> Result<(), Exception> {
        self.called("writeRequest", Some(command));
        self.write
            .lock()
            .unwrap()
            .as_mut()
            .map_or(Ok(()), |write| write(command))
    }

    fn read_response(&self, command: &Command) -> Result<Response, Exception> {
        self.called("readResponse", Some(command));
        let mut read = self.read_response.lock().unwrap();
        read.as_mut()
            .map_or(Ok(Response::Value(Value::Null)), |read| read(command))
    }

    fn execute(&self, command: &Command) -> Result<Response, Exception> {
        self.called("executeCommand", Some(command));
        let mut execute = self.execute.lock().unwrap();
        execute
            .as_mut()
            .map_or(Ok(Response::Value(Value::Null)), |execute| execute(command))
    }

    fn write(&self, buffer: &[u8]) -> Result<(), Exception> {
        self.called("write", None);
        self.written.lock().unwrap().extend_from_slice(buffer);
        Ok(())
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
        Shared::new(Self {
            kind,
            node: FakeNode::new(),
            selectors: vec!["id", "command"],
            by: None,
            selections: Mutex::default(),
            switches: AtomicUsize::new(0),
        })
    }

    /// An aggregate with these `getConnectionBy*()` methods (`addMethods`),
    /// which give what `by` gives.
    pub fn selecting(
        selectors: &[&'static str],
        by: impl Fn(&str, &Selection<'_>) -> Option<SharedConnection> + Send + Sync + 'static,
    ) -> Shared<Self> {
        let mut aggregate = Self {
            kind: Kind::Aggregate,
            node: FakeNode::new(),
            selectors: vec!["id", "command"],
            by: Some(Box::new(by)),
            selections: Mutex::default(),
            switches: AtomicUsize::new(0),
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
        self.node.execute(command)
    }

    fn write(&self, buffer: &[u8]) -> Result<(), Exception> {
        self.node.write(buffer)
    }

    fn connection_parameters(&self) -> Option<Parameters> {
        self.node.connection_parameters()
    }

    fn as_aggregate(&self) -> Option<&dyn AggregateConnection> {
        Some(self)
    }

    fn as_cluster(&self) -> Option<&dyn ClusterConnection> {
        (self.kind == Kind::Cluster).then_some(self)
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
        false
    }

    fn connection_by_command(&self, _command: &Command) -> Result<SharedNode, Exception> {
        Ok(self.node.shared().unwrap())
    }

    fn connection_by_id(&self, _id: &str) -> Option<SharedNode> {
        None
    }
}

impl ClusterConnection for FakeAggregate {
    fn nodes(&self) -> Result<Vec<SharedNode>, Exception> {
        Ok(Vec::new())
    }

    fn execute_on_each_node(&self, command: &Command) -> Result<Vec<Response>, Exception> {
        self.node.execute(command).map(|response| vec![response])
    }

    fn command_slot(&self, _command: &Command) -> Result<Option<u32>, Exception> {
        Ok(None)
    }

    fn key_slot(&self, _key: &[u8]) -> Result<u32, Exception> {
        Ok(0)
    }

    fn has_same_slot(&self, _keys: &[Vec<u8>]) -> bool {
        false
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
        None
    }

    fn master(&self) -> Result<Option<SharedNode>, Exception> {
        Ok(None)
    }

    fn slaves(&self) -> Result<Vec<SharedNode>, Exception> {
        Ok(Vec::new())
    }
}
