//! The mock client of upstream's iterator tests: a client whose scan
//! command (`scan`, `sscan`, `zscan`, `hscan` or `lrange`) gives the
//! replies that a test expects, for the arguments that it expects, and a
//! client whose commands support nothing.
//!
//! Upstream: none

use std::collections::VecDeque;
use std::sync::Mutex;

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::command::factory::{Factory, SharedFactory};
use php2rs_predis_predis::{
    Client, ClientInterface, Command, Exception, ExceptionClass, Options, Response,
    SharedConnection,
};

use crate::mock_connection::Shared;

/// A command factory without any command (`supports()` gives `false`).
#[derive(Debug)]
pub struct NoCommands;

impl Factory for NoCommands {
    fn supports(&self, _command_ids: &[&str]) -> bool {
        false
    }

    fn create(&self, command_id: &str, _arguments: Vec<Value>) -> Result<Command, Exception> {
        Err(Exception::new(
            ExceptionClass::Client,
            format!("Command `{command_id}` is not a registered Redis command."),
        ))
    }
}

/// The client of a test.
#[derive(Debug)]
pub struct ScanClient {
    client: Client,
    factory: Option<SharedFactory>,
    method: &'static str,
    expected: Mutex<VecDeque<(Vec<Value>, Value)>>,
}

impl ScanClient {
    /// A client that expects these calls of `method`, in this order, and
    /// gives their replies.
    pub fn new(method: &'static str, calls: Vec<(Vec<Value>, Value)>) -> Self {
        Self {
            client: Client::new(&Value::Null, &Value::Null).unwrap(),
            factory: None,
            method,
            expected: Mutex::new(calls.into()),
        }
    }

    /// A client whose command factory supports nothing.
    pub fn without_commands() -> Self {
        Self {
            factory: Some(Shared::new(NoCommands) as SharedFactory),
            ..Self::new("none", Vec::new())
        }
    }

    /// PHPUnit's check of `expects($this->exactly(...))` at the end of a
    /// test: each expected call was made.
    #[track_caller]
    pub fn verify(&self) {
        let left = self.expected.lock().unwrap().len();
        assert_eq!(
            0, left,
            "{left} expected calls of {} were not made",
            self.method
        );
    }
}

impl ClientInterface for ScanClient {
    fn create_command(
        &self,
        command_id: &str,
        arguments: Vec<Value>,
    ) -> Result<Command, Exception> {
        self.client.create_command(command_id, arguments)
    }

    fn execute_command(&self, command: &Command) -> Result<Response, Exception> {
        self.client.execute_command(command)
    }

    fn options(&self) -> &Options {
        self.client.options()
    }

    fn connection(&self) -> &SharedConnection {
        self.client.connection()
    }

    fn command_factory(&self) -> Result<&SharedFactory, Exception> {
        self.factory
            .as_ref()
            .map_or_else(|| self.client.command_factory(), Ok)
    }

    fn call(&self, command_id: &str, arguments: Vec<Value>) -> Result<Response, Exception> {
        assert_eq!(self.method, command_id, "an unexpected command");
        let next = self.expected.lock().unwrap().pop_front();
        let (expected, reply) = next.unwrap_or_else(|| panic!("one call of {command_id} too many"));
        let expected = Value::Array(PhpArray::list(expected));
        let actual = Value::Array(PhpArray::list(arguments));
        assert!(
            expected.identical(&actual),
            "{command_id} with {actual:?}, expected {expected:?}"
        );
        Ok(Response::Value(reply))
    }
}
