//! Port of Predis\Client.
//!
//! Commands by id (`__call()`), raw commands, and pipelines; a list of
//! connection parameters makes the aggregate connection of the `cluster`
//! (`redis`) or `replication` (`predis`, `sentinel`) option.
//!
//! Upstream: predis/predis src/Client.php src/ClientInterface.php src/Pipeline/Pipeline.php

use php_value::{Key, PhpArray, Value};

use crate::aggregate::{MasterSlaveReplication, RedisCluster, SentinelReplication};
use crate::command::Command;
use crate::command::container::Container;
use crate::connection::{self, Connection, SharedConnection};
use crate::exception::{Exception, ExceptionClass};
use crate::options::Options;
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
        let node = |c| SharedConnection::new(Connection::Node(c));
        let connection = match parameters {
            Value::Null => node(connection::create(
                &Value::Array(PhpArray::new()),
                &options.parameters(),
            )?),
            Value::String(_) => node(connection::create(parameters, &options.parameters())?),
            Value::Array(array) if array.get(&Key::Int(0)).is_none() => {
                node(connection::create(parameters, &options.parameters())?)
            }
            Value::Array(array) => aggregate(&options, array)?,
            _ => {
                return Err(Exception::new(
                    ExceptionClass::InvalidArgument,
                    "Invalid type for connection parameters",
                ));
            }
        };
        Ok(Self {
            options,
            connection,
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
    /// option, a value is parsed by the command.
    fn on_response(&self, command: &Command, response: Response) -> Result<Response, Exception> {
        Ok(match response {
            Response::Error(e) if self.options.exceptions() => {
                return Err(Exception::new(ExceptionClass::Server, e.message()));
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
        let responses = self.connection.execute_all(&commands)?;
        commands
            .iter()
            .zip(responses)
            .map(|(command, response)| self.on_response(command, response))
            .collect()
    }
}

/// The option's value as PHP's `gettype()` names it.
const fn type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "NULL",
        Value::Bool(_) => "boolean",
        Value::Int(_) => "integer",
        Value::Float(_) => "double",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        _ => "object",
    }
}

/// The `cluster` or `replication` option as a string.
fn option_string(options: &Options, name: &str, class: &str) -> Result<String, Exception> {
    match options.get(name) {
        Some(Value::String(s)) => Ok(s.to_string_lossy().into_owned()),
        Some(other) => Err(Exception::new(
            ExceptionClass::InvalidArgument,
            format!(
                "Predis\\Configuration\\Option\\{class} expects either a string or a callable value, {} given",
                type_name(other)
            ),
        )),
        None => Ok(String::new()),
    }
}

/// `createConnection()` with a list of parameters: the initializer of
/// the `cluster` option, else of `replication`, with each node added
/// (`Aggregate::aggregate()`; a Sentinel replication takes the list as
/// its Sentinels).
fn aggregate(options: &Options, nodes: &PhpArray) -> Result<SharedConnection, Exception> {
    let defaults = options.parameters();
    let nodes: Vec<Value> = nodes.iter().map(|(_, v)| v.clone()).collect();
    let create = |node: &Value| -> Result<SharedConnection, Exception> {
        Ok(SharedConnection::new(Connection::Node(connection::create(
            node, &defaults,
        )?)))
    };
    if options.defined("cluster") {
        let cluster = option_string(options, "cluster", "Cluster")?;
        return match cluster.as_str() {
            "redis" | "redis-cluster" => {
                let connection = RedisCluster::new(defaults.clone());
                for node in &nodes {
                    connection.add(create(node)?)?;
                }
                Ok(SharedConnection::new(Connection::Cluster(connection)))
            }
            "predis" => Err(Exception::new(
                ExceptionClass::NotSupported,
                "Client-side sharding (PredisCluster) is not ported",
            )),
            other => Err(Exception::new(
                ExceptionClass::InvalidArgument,
                format!(
                    "Predis\\Configuration\\Option\\Cluster expects either `predis`, `redis` or `redis-cluster` as valid string values, `{other}` given"
                ),
            )),
        };
    }
    if options.defined("replication") {
        let replication = option_string(options, "replication", "Replication")?;
        return match replication.as_str() {
            "sentinel" | "redis-sentinel" => {
                let service = options
                    .get("service")
                    .and_then(Value::to_php_string)
                    .map_or_default(|s| s.to_string_lossy().into_owned());
                Ok(SharedConnection::new(Connection::Sentinel(
                    SentinelReplication::new(&service, &nodes, defaults.clone())?,
                )))
            }
            "predis" => {
                let connection = MasterSlaveReplication::new();
                for node in &nodes {
                    connection.add(create(node)?)?;
                }
                Ok(SharedConnection::new(Connection::Replication(connection)))
            }
            other => Err(Exception::new(
                ExceptionClass::InvalidArgument,
                format!(
                    "Predis\\Configuration\\Option\\Replication expects either `predis`, `sentinel` or `redis-sentinel` as valid string values, `{other}` given"
                ),
            )),
        };
    }
    if options.defined("aggregate") {
        return Err(Exception::new(
            ExceptionClass::NotSupported,
            "The aggregate option (a callable) is not ported",
        ));
    }
    Err(Exception::new(
        ExceptionClass::InvalidArgument,
        "Array of connection parameters requires `cluster`, `replication` or `aggregate` client option",
    ))
}
