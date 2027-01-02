//! A connection that gives scripted lines and bytes, and notes each call:
//! the mock object of upstream's protocol, exception and factory tests.
//!
//! Upstream: none

use std::collections::VecDeque;
use std::sync::{Mutex, Weak};

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::command::Command;
use php2rs_predis_predis::connection::{
    AggregateConnection, CompositeConnection, Connection, NodeConnection, SharedNode, SharedStream,
};
use php2rs_predis_predis::parameters::Parameters;
use php2rs_predis_predis::protocol::{ProtocolProcessor, SharedProtocol, text};
use php2rs_predis_predis::{Exception, Response};

use crate::mock_connection::Shared;

#[derive(Debug)]
pub struct ScriptedConnection {
    parameters: Parameters,
    protocol: SharedProtocol,
    lines: Mutex<VecDeque<&'static str>>,
    buffers: Mutex<VecDeque<&'static str>>,
    calls: Mutex<Vec<String>>,
    this: Weak<Self>,
}

impl ScriptedConnection {
    pub fn new(parameters: Parameters, protocol: SharedProtocol) -> Shared<Self> {
        Shared::new_cyclic(|this| Self {
            parameters,
            protocol,
            lines: Mutex::default(),
            buffers: Mutex::default(),
            calls: Mutex::default(),
            this: Weak::clone(this),
        })
    }

    /// The connection of `tcp://127.0.0.1:6379`, which gives these lines.
    pub fn of_lines(lines: &[&'static str]) -> Shared<Self> {
        Self::of(lines, &[])
    }

    /// The connection that gives these lines and buffers.
    pub fn of(lines: &[&'static str], buffers: &[&'static str]) -> Shared<Self> {
        let protocol = Shared::new(text::CompositeProtocolProcessor::default());
        let connection = Self::new(Parameters::new(&PhpArray::new()), protocol);
        connection.lines.lock().unwrap().extend(lines);
        connection.buffers.lock().unwrap().extend(buffers);
        connection
    }

    fn note(&self, call: impl Into<String>) {
        self.calls.lock().unwrap().push(call.into());
    }

    /// The calls until now.
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    /// How often `method` was called.
    pub fn count(&self, method: &str) -> usize {
        let calls = self.calls();
        calls.iter().filter(|call| call.starts_with(method)).count()
    }
}

fn next(script: &Mutex<VecDeque<&'static str>>) -> Vec<u8> {
    let next = script.lock().unwrap().pop_front();
    next.expect("the script has ended").as_bytes().to_vec()
}

impl Connection for ScriptedConnection {
    fn connect(&self) -> Result<(), Exception> {
        self.note("connect");
        Ok(())
    }

    fn disconnect(&self) {
        self.note("disconnect");
    }

    fn is_connected(&self) -> bool {
        self.note("isConnected");
        true
    }

    fn write_request(&self, command: &Command) -> Result<(), Exception> {
        self.note(format!("writeRequest {}", command.id()));
        Ok(())
    }

    fn read_response(&self, _command: &Command) -> Result<Response, Exception> {
        Connection::read(self)
    }

    fn execute(&self, _command: &Command) -> Result<Response, Exception> {
        Connection::read(self)
    }

    fn write(&self, buffer: &[u8]) -> Result<(), Exception> {
        self.note(format!("write {}", String::from_utf8_lossy(buffer)));
        Ok(())
    }

    fn read(&self) -> Result<Response, Exception> {
        self.note("read");
        Ok(Response::Value(Value::Null))
    }

    fn connection_parameters(&self) -> Option<Parameters> {
        Some(self.parameters.clone())
    }

    fn as_node(&self) -> Option<&dyn NodeConnection> {
        Some(self)
    }
}

impl NodeConnection for ScriptedConnection {
    fn shared(&self) -> Option<SharedNode> {
        self.this.upgrade().map(|this| this as SharedNode)
    }

    fn parameters(&self) -> &Parameters {
        &self.parameters
    }

    fn add_connect_command(&self, command: Command) {
        let arguments = command.arguments().values().map(|argument| {
            let argument = argument.to_php_string().unwrap();
            argument.to_string_lossy().into_owned()
        });
        let arguments: Vec<_> = arguments.collect();
        self.note(format!(
            "addConnectCommand {} {}",
            command.id(),
            arguments.join(" ")
        ));
    }

    fn resource(&self) -> Result<Option<SharedStream>, Exception> {
        Ok(None)
    }
}

impl CompositeConnection for ScriptedConnection {
    fn protocol(&self) -> &dyn ProtocolProcessor {
        self.note("getProtocol");
        &*self.protocol
    }

    fn write_buffer(&self, buffer: &[u8]) -> Result<(), Exception> {
        self.note(format!("writeBuffer {}", String::from_utf8_lossy(buffer)));
        Ok(())
    }

    fn read_buffer(&self, length: i64) -> Result<Vec<u8>, Exception> {
        self.note(format!("readBuffer {length}"));
        Ok(next(&self.buffers))
    }

    fn read_line(&self) -> Result<Vec<u8>, Exception> {
        self.note("readLine");
        Ok(next(&self.lines))
    }
}

/// The mock object of an aggregate connection, with the nodes that it was
/// given.
#[derive(Debug, Default)]
pub struct MockAggregate {
    added: Mutex<Vec<SharedNode>>,
}

impl MockAggregate {
    pub fn added(&self) -> Vec<SharedNode> {
        self.added.lock().unwrap().clone()
    }
}

impl Connection for MockAggregate {
    fn connect(&self) -> Result<(), Exception> {
        unreachable!("the options do not connect")
    }

    fn disconnect(&self) {}

    fn is_connected(&self) -> bool {
        false
    }

    fn write_request(&self, _command: &Command) -> Result<(), Exception> {
        unreachable!("the options send no command")
    }

    fn read_response(&self, _command: &Command) -> Result<Response, Exception> {
        unreachable!("the options send no command")
    }

    fn execute(&self, _command: &Command) -> Result<Response, Exception> {
        unreachable!("the options send no command")
    }

    fn write(&self, _buffer: &[u8]) -> Result<(), Exception> {
        unreachable!("the options send no command")
    }

    fn connection_parameters(&self) -> Option<Parameters> {
        None
    }

    fn as_aggregate(&self) -> Option<&dyn AggregateConnection> {
        Some(self)
    }
}

impl AggregateConnection for MockAggregate {
    fn add(&self, connection: SharedNode) {
        self.added.lock().unwrap().push(connection);
    }

    fn remove(&self, _connection: &dyn NodeConnection) -> bool {
        false
    }

    fn connection_by_command(&self, _command: &Command) -> Result<SharedNode, Exception> {
        unreachable!("the options send no command")
    }

    fn connection_by_id(&self, _id: &str) -> Option<SharedNode> {
        None
    }
}
