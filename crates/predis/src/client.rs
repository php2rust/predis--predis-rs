//! Port of Predis\Client for one server: commands by id (`__call()`),
//! raw commands, and pipelines. A list of connection parameters (for the
//! `cluster`, `replication` and `aggregate` options) is not ported yet.
//!
//! Upstream: predis/predis src/Client.php src/ClientInterface.php src/Pipeline/Pipeline.php

use php_value::{Key, PhpArray, Value};

use crate::command::Command;
use crate::connection::{self, SharedConnection};
use crate::exception::{Exception, ExceptionClass};
use crate::options::Options;
use crate::response::Response;

/// `Predis\Client`.
#[derive(Debug, Clone)]
pub struct Client {
    options: Options,
    connection: SharedConnection,
}

impl Client {
    /// `new Client($parameters, $options)`: `$parameters` is a URI, an
    /// array of parameters, or `null` for the defaults; `$options` an
    /// array or `null`.
    ///
    /// # Errors
    ///
    /// Upstream's `InvalidArgumentException` for invalid parameters or
    /// options; `NotSupportedException` for a list of parameters (not
    /// ported).
    pub fn new(parameters: &Value, options: &Value) -> Result<Self, Exception> {
        let options = match options {
            Value::Null => Options::default(),
            Value::Array(array) => Options::new(array),
            _ => {
                return Err(Exception::new(
                    ExceptionClass::InvalidArgument,
                    "Invalid type for client options",
                ));
            }
        };
        let connection = match parameters {
            Value::Null => {
                connection::create(&Value::Array(PhpArray::new()), &options.parameters())?
            }
            Value::String(_) => connection::create(parameters, &options.parameters())?,
            Value::Array(array) if array.get(&Key::Int(0)).is_none() => {
                connection::create(parameters, &options.parameters())?
            }
            Value::Array(_) => {
                if ["cluster", "replication", "aggregate"]
                    .iter()
                    .any(|o| options.get(o).is_some_and(Value::is_truthy))
                {
                    return Err(Exception::new(
                        ExceptionClass::NotSupported,
                        "Aggregate connections are not ported yet",
                    ));
                }
                return Err(Exception::new(
                    ExceptionClass::InvalidArgument,
                    "Array of connection parameters requires `cluster`, `replication` or `aggregate` client option",
                ));
            }
            _ => {
                return Err(Exception::new(
                    ExceptionClass::InvalidArgument,
                    "Invalid type for connection parameters",
                ));
            }
        };
        Ok(Self {
            options,
            connection: SharedConnection::new(connection),
        })
    }

    /// `new Client($connection, $options)`: a client over an existing
    /// connection.
    pub const fn from_connection(connection: SharedConnection, options: Options) -> Self {
        Self {
            options,
            connection,
        }
    }

    /// `getOptions()`.
    pub const fn options(&self) -> &Options {
        &self.options
    }

    /// `getConnection()`.
    pub const fn connection(&self) -> &SharedConnection {
        &self.connection
    }

    /// `connect()`.
    ///
    /// # Errors
    ///
    /// The `ConnectionException` of a failed connection.
    pub fn connect(&self) -> Result<(), Exception> {
        self.connection.connect()
    }

    /// `disconnect()`.
    pub fn disconnect(&self) {
        self.connection.disconnect();
    }

    /// `isConnected()`.
    pub fn is_connected(&self) -> bool {
        self.connection.is_connected()
    }

    /// `createCommand($commandID, $arguments)`: the command, its keys
    /// prefixed by the `prefix` option.
    ///
    /// # Errors
    ///
    /// The `ClientException` of an unregistered command.
    pub fn create_command(
        &self,
        command_id: &str,
        arguments: Vec<Value>,
    ) -> Result<Command, Exception> {
        let mut command = Command::create(command_id, arguments)?;
        if let Some(prefix) = self.options.prefix() {
            prefix.process(&mut command);
        }
        Ok(command)
    }

    /// `$client->$commandID(...$arguments)`.
    ///
    /// # Errors
    ///
    /// A `ClientException` for an unregistered command, a
    /// `ConnectionException`, or with the `exceptions` option a
    /// `ServerException` for an error reply.
    pub fn call(&self, command_id: &str, arguments: Vec<Value>) -> Result<Response, Exception> {
        let command = self.create_command(command_id, arguments)?;
        self.execute_command(&command)
    }

    /// `executeCommand($command)`.
    ///
    /// # Errors
    ///
    /// As [`Self::call`].
    pub fn execute_command(&self, command: &Command) -> Result<Response, Exception> {
        let response = self.connection.execute(command)?;
        self.on_response(command, response)
    }

    /// The reply of a command: an error reply throws with the `exceptions`
    /// option, a value is parsed by the command.
    fn on_response(&self, command: &Command, response: Response) -> Result<Response, Exception> {
        Ok(match response {
            Response::Error(e) if self.options.exceptions() => {
                return Err(Exception::new(ExceptionClass::Server, e.message()));
            }
            Response::Value(v) => Response::Value(command.parse_response(v)),
            other => other,
        })
    }

    /// `executeRaw($arguments, &$error)`: the command as given, its reply
    /// as a string for a status or an error (with `$error` set).
    ///
    /// # Errors
    ///
    /// A `ConnectionException`.
    pub fn execute_raw(&self, arguments: &[Value]) -> Result<(Value, bool), Exception> {
        let Some((id, rest)) = arguments.split_first() else {
            return Ok((Value::Null, false));
        };
        let id = id
            .to_php_string()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let command = Command::raw(&id, rest.to_vec());
        Ok(match self.connection.execute(&command)? {
            Response::Value(v) => (v, false),
            Response::Status(s) => (Value::from(s.payload()), false),
            Response::Error(e) => (Value::from(e.message()), true),
        })
    }

    /// `$client->pipeline(function ($pipe) { ... })`: the commands sent
    /// together, then each reply. With the `exceptions` option the first
    /// error reply throws a `ServerException`.
    ///
    /// # Errors
    ///
    /// A `ClientException` for an unregistered command (before anything
    /// is sent), a `ConnectionException`, or a `ServerException`.
    pub fn pipeline(&self, commands: Vec<(&str, Vec<Value>)>) -> Result<Vec<Response>, Exception> {
        let commands = commands
            .into_iter()
            .map(|(id, args)| self.create_command(id, args))
            .collect::<Result<Vec<_>, _>>()?;
        if commands.is_empty() {
            return Ok(Vec::new());
        }
        let responses = self.connection.execute_all(&commands)?;
        commands
            .iter()
            .zip(responses)
            .map(|(command, response)| self.on_response(command, response))
            .collect()
    }
}
