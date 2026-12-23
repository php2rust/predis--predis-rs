//! Port of Predis\Client.
//!
//! Commands by id (`__call()`), raw commands, and pipelines; a list of
//! connection parameters makes the aggregate connection of the `cluster`,
//! `replication` or `aggregate` option.
//!
//! Upstream: predis/predis src/Client.php src/ClientInterface.php src/Pipeline/Pipeline.php

use php_value::{Key, Value};

use crate::command::Command;
use crate::command::container::Container;
use crate::connection::{Node, SharedConnection};
use crate::exception::{Exception, ExceptionClass};
use crate::options::Options;
use crate::options::option::Aggregate;
use crate::response::Response;

/// What the containers need of a client (`Predis\ClientInterface`).
pub trait ClientInterface {
    /// `createCommand($commandID, $arguments)`.
    ///
    /// # Errors
    ///
    /// The exception of a command that the client does not have, or of an
    /// argument that the command refuses.
    fn create_command(&self, command_id: &str, arguments: Vec<Value>)
    -> Result<Command, Exception>;

    /// `executeCommand($command)`.
    ///
    /// # Errors
    ///
    /// The exception of a failed connection, or of an error reply.
    fn execute_command(&self, command: &Command) -> Result<Response, Exception>;
}

impl ClientInterface for Client {
    fn create_command(
        &self,
        command_id: &str,
        arguments: Vec<Value>,
    ) -> Result<Command, Exception> {
        Self::create_command(self, command_id, arguments)
    }

    fn execute_command(&self, command: &Command) -> Result<Response, Exception> {
        Self::execute_command(self, command)
    }
}

/// `Predis\Client`.
#[derive(Debug, Clone)]
pub struct Client {
    options: Options,
    connection: SharedConnection,
}

impl Client {
    /// `new Client($parameters, $options)`: `$parameters` is a URI, an
    /// array of parameters, a list of those for several servers, or `null`
    /// for the defaults; `$options` an array or `null`.
    ///
    /// # Errors
    ///
    /// The `InvalidArgumentException` of invalid parameters or options.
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
        Self::with_options(parameters, options)
    }

    /// `new Client($parameters, $options)` with options that are not all
    /// PHP values, such as a connection factory.
    ///
    /// # Errors
    ///
    /// As [`Self::new`].
    pub fn with_options(parameters: &Value, options: Options) -> Result<Self, Exception> {
        match parameters {
            Value::Array(nodes) if nodes.get(&Key::Int(0)).is_some_and(|n| !n.is_null()) => {
                let nodes = nodes.values().cloned().map(Node::from).collect();
                Self::with_nodes(nodes, options)
            }
            Value::Null | Value::String(_) | Value::Array(_) => {
                let connection = options.connections()?.create(parameters)?;
                options.commands()?;
                Ok(Self::from_connection(connection, options))
            }
            _ => Err(Exception::new(
                ExceptionClass::InvalidArgument,
                "Invalid type for connection parameters",
            )),
        }
    }

    /// `new Client($parameters, $options)` with a list of servers: the
    /// option `cluster`, `replication` or `aggregate` makes the connection.
    ///
    /// # Errors
    ///
    /// As [`Self::new`], or an `InvalidArgumentException` without one of
    /// these options.
    pub fn with_nodes(nodes: Vec<Node>, options: Options) -> Result<Self, Exception> {
        for option in [
            Aggregate::Cluster,
            Aggregate::Replication,
            Aggregate::Aggregate,
        ] {
            if options.defined(option.name())
                && let Some(initializer) = options.aggregate(option)?
            {
                let is_automatic = option != Aggregate::Aggregate;
                let connection = initializer.create(&options, nodes, is_automatic)?;
                options.commands()?;
                return Ok(Self::from_connection(connection, options));
            }
        }
        Err(Exception::new(
            ExceptionClass::InvalidArgument,
            "Array of connection parameters requires `cluster`, `replication` or `aggregate` client option",
        ))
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

    /// `createCommand($commandID, $arguments)`: a command of the option
    /// `commands`, by default with its keys prefixed by the option
    /// `prefix`.
    ///
    /// # Errors
    ///
    /// The `ClientException` of an unregistered command.
    pub fn create_command(
        &self,
        command_id: &str,
        arguments: Vec<Value>,
    ) -> Result<Command, Exception> {
        self.options.commands()?.create(command_id, arguments)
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

    /// `$client->$name`: a container of commands, such as `acl`.
    ///
    /// # Errors
    ///
    /// An `UnexpectedValueException` for a command without a container.
    pub fn container(&self, name: &str) -> Result<Container<'_, Self>, Exception> {
        Container::create(self, name)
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
    /// option, a value is parsed by the command. An iterator over the reply
    /// is a `ResponseInterface` as a status is, and stays as it is.
    fn on_response(&self, command: &Command, response: Response) -> Result<Response, Exception> {
        Ok(match response {
            Response::Error(e) if self.options.exceptions() => {
                return Err(Exception::new(ExceptionClass::Server, e.message()));
            }
            Response::Value(Value::Object(object))
                if object.instance_of("Predis\\Response\\ResponseInterface") =>
            {
                Response::Value(Value::Object(object))
            }
            Response::Value(v) => Response::Value(command.parse_response(v)?),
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
        self.connection.switch_to_master()?;
        let responses = self.connection.execute_all(&commands)?;
        commands
            .iter()
            .zip(responses)
            .map(|(command, response)| self.on_response(command, response))
            .collect()
    }
}
