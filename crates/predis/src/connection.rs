//! Port of Predis' connection factory and `StreamConnection`.
//!
//! A connection to one server, opened on first use, sends `AUTH` and
//! `SELECT` first when its parameters ask for them. The transport is the
//! `redis` crate's synchronous connection; replies are mapped to Predis'
//! (a status reply is a [`Status`], an error reply an [`Error`]).
//!
//! Upstream: predis/predis src/Connection/Factory.php src/Connection/FactoryInterface.php src/Connection/StreamConnection.php src/Connection/AbstractConnection.php src/Connection/ConnectionInterface.php src/Connection/NodeConnectionInterface.php

use std::path::PathBuf;
use std::sync::{self, Mutex, MutexGuard};
use std::time::Duration;
use std::{fmt, slice};

use php_value::{Key, PhpArray, PhpString, Value, ops};
use redis::{ConnectionAddr, IntoConnectionInfo, RedisConnectionInfo};

use crate::aggregate::{MasterSlaveReplication, RedisCluster, SentinelReplication};
use crate::command::Command;
use crate::exception::{Exception, ExceptionClass};
use crate::parameters::{Parameters, string_of, union};
use crate::response::{Error, Response, Status};

/// The schemes of `Factory::$schemes` this port supports (`http`, for
/// Webdis, is not ported).
const SCHEMES: &[&str] = &["tcp", "unix", "tls", "redis", "rediss"];

/// `$factory->create($parameters)` with the factory's default parameters
/// (the `parameters` client option).
///
/// # Errors
///
/// `InvalidArgumentException` for a URI `parse_url()` refuses or an
/// unknown scheme.
pub fn create(parameters: &Value, defaults: &PhpArray) -> Result<StreamConnection, Exception> {
    let parameters = match parameters {
        Value::String(uri) => Parameters::parse(uri.as_bytes())?,
        Value::Array(array) => array.clone(),
        _ => PhpArray::new(),
    };
    let parameters = Parameters::new(&union(&parameters, defaults));
    let scheme = parameters.string("scheme").unwrap_or_default();
    if !SCHEMES.contains(&scheme.as_str()) {
        return Err(Exception::new(
            ExceptionClass::InvalidArgument,
            format!("Unknown connection scheme: '{scheme}'."),
        ));
    }
    Ok(StreamConnection::new(parameters))
}

/// A connection shared by the clients made from one another (upstream
/// objects are shared by handle), and by an aggregate connection and the
/// clients of its nodes.
#[expect(
    clippy::disallowed_types,
    reason = "a client made from another one (symfony/cache's copy with exceptions off) shares its connection, as PHP objects are shared"
)]
pub type SharedConnection = sync::Arc<Connection>;

/// `Predis\Connection\ConnectionInterface`: one server, or an aggregate
/// of servers.
#[derive(Debug)]
pub enum Connection {
    /// `StreamConnection`: one server.
    Node(StreamConnection),
    /// `Cluster\RedisCluster`.
    Cluster(RedisCluster),
    /// `Replication\MasterSlaveReplication`.
    Replication(MasterSlaveReplication),
    /// `Replication\SentinelReplication`.
    Sentinel(SentinelReplication),
}

impl Connection {
    /// The server of a node connection.
    pub const fn node(&self) -> Option<&StreamConnection> {
        match self {
            Self::Node(node) => Some(node),
            _ => None,
        }
    }

    /// `instanceof ClusterInterface`.
    pub const fn is_cluster(&self) -> bool {
        matches!(self, Self::Cluster(_))
    }

    /// `instanceof ReplicationInterface`.
    pub const fn is_replication(&self) -> bool {
        matches!(self, Self::Replication(_) | Self::Sentinel(_))
    }

    /// `connect()`.
    ///
    /// # Errors
    ///
    /// The `ConnectionException` of a failed connection.
    pub fn connect(&self) -> Result<(), Exception> {
        match self {
            Self::Node(c) => c.connect(),
            Self::Cluster(c) => c.connect(),
            Self::Replication(c) => c.connect(),
            Self::Sentinel(c) => c.connect(),
        }
    }

    /// `disconnect()`.
    pub fn disconnect(&self) {
        match self {
            Self::Node(c) => c.disconnect(),
            Self::Cluster(c) => c.disconnect(),
            Self::Replication(c) => c.disconnect(),
            Self::Sentinel(c) => c.disconnect(),
        }
    }

    /// `isConnected()`.
    pub fn is_connected(&self) -> bool {
        match self {
            Self::Node(c) => c.is_connected(),
            Self::Cluster(c) => c.is_connected(),
            Self::Replication(c) => c.is_connected(),
            Self::Sentinel(c) => c.is_connected(),
        }
    }

    /// `switchToMaster()` of a replication; nothing for the others.
    ///
    /// # Errors
    ///
    /// As the replication's `switchToMaster()`.
    pub fn switch_to_master(&self) -> Result<(), Exception> {
        match self {
            Self::Replication(c) => c.switch_to_master(),
            Self::Sentinel(c) => c.switch_to_master(),
            _ => Ok(()),
        }
    }

    /// `executeCommand($command)`: the reply, not parsed.
    ///
    /// # Errors
    ///
    /// A `ConnectionException` when the connection fails, or what the
    /// aggregate throws.
    pub fn execute(&self, command: &Command) -> Result<Response, Exception> {
        match self {
            Self::Node(c) => c.execute(command),
            Self::Cluster(c) => c.execute(command),
            Self::Replication(c) => c.execute(command),
            Self::Sentinel(c) => c.execute(command),
        }
    }

    /// The commands of a pipeline: written together on one server; on a
    /// replication, on the master (`Pipeline::getConnection()` switches
    /// to it); on a cluster, one after the other.
    ///
    /// # Errors
    ///
    /// As [`Self::execute`].
    pub fn execute_all(&self, commands: &[Command]) -> Result<Vec<Response>, Exception> {
        match self {
            Self::Node(c) => c.execute_all(commands),
            Self::Cluster(c) => commands.iter().map(|command| c.execute(command)).collect(),
            Self::Replication(c) => {
                c.switch_to_master()?;
                commands.iter().map(|command| c.execute(command)).collect()
            }
            Self::Sentinel(c) => {
                c.switch_to_master()?;
                commands.iter().map(|command| c.execute(command)).collect()
            }
        }
    }

    /// `getIterator()` of a cluster: its nodes; a connection that is not
    /// a cluster is its own only node.
    ///
    /// # Errors
    ///
    /// As the cluster's `askSlotMap()`.
    pub fn nodes(self: &SharedConnection) -> Result<Vec<SharedConnection>, Exception> {
        match &**self {
            Self::Cluster(c) => c.nodes(),
            _ => Ok(vec![SharedConnection::clone(self)]),
        }
    }
}

/// `Predis\Connection\StreamConnection`.
pub struct StreamConnection {
    parameters: Parameters,
    init_commands: Vec<Command>,
    resource: Mutex<Option<redis::Connection>>,
}

impl fmt::Debug for StreamConnection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StreamConnection")
            .field("parameters", &self.parameters)
            .finish_non_exhaustive()
    }
}

/// A system error's text without Rust's ` (os error N)`.
fn error_text(e: &redis::RedisError) -> String {
    let text = e.to_string();
    match text.find(" (os error ") {
        Some(at) if text.ends_with(')') => text[..at].to_owned(),
        _ => text,
    }
}

/// An error reply's text: `ERR ...`.
fn server_error_text(e: &redis::ServerError) -> String {
    e.details().map_or_else(
        || e.code().to_owned(),
        |details| format!("{} {details}", e.code()),
    )
}

/// A reply as Predis' protocol reader gives it.
fn response(value: redis::Value) -> Response {
    match value {
        redis::Value::Okay => Response::Status(Status::get("OK")),
        redis::Value::SimpleString(s) => Response::Status(Status::get(s)),
        redis::Value::ServerError(e) => Response::Error(Error::new(server_error_text(&e))),
        other => Response::Value(php_value(other)),
    }
}

/// A reply inside an array: a status or an error is an object there too
/// (`EXEC` gives the replies of its commands).
fn php_value(value: redis::Value) -> Value {
    match value {
        redis::Value::Nil => Value::Null,
        redis::Value::Int(i) => Value::Int(i),
        redis::Value::BulkString(bytes) => Value::String(PhpString::from(bytes)),
        redis::Value::Array(items) | redis::Value::Set(items) => {
            Value::Array(PhpArray::list(items.into_iter().map(php_value)))
        }
        redis::Value::Map(pairs) => {
            let mut array = PhpArray::new();
            for (k, v) in pairs {
                let key = php_value(k).to_php_string().unwrap_or_default();
                array.insert(Key::from(key), php_value(v));
            }
            Value::Array(array)
        }
        redis::Value::SimpleString(s) => Value::new_object(Status::get(s)),
        redis::Value::Okay => Value::new_object(Status::get("OK")),
        redis::Value::Double(f) => Value::Float(f),
        redis::Value::Boolean(b) => Value::Bool(b),
        redis::Value::VerbatimString { text, .. } => Value::from(text.as_str()),
        redis::Value::Attribute { data, .. } => php_value(*data),
        redis::Value::ServerError(e) => Value::new_object(Error::new(server_error_text(&e))),
        other => Value::from(format!("{other:?}").as_str()),
    }
}

/// `(float) $value`.
fn float(value: &Value) -> f64 {
    ops::to_float(value)
}

impl StreamConnection {
    /// `new StreamConnection($parameters)` with the connect commands of
    /// `Factory::prepareConnection()`: `AUTH` with the password (and the
    /// user), then `SELECT` of the database.
    pub fn new(parameters: Parameters) -> Self {
        let mut init_commands = Vec::new();
        if let Some(password) = parameters.string("password")
            && !password.is_empty()
        {
            let mut args = Vec::new();
            if let Some(user) = parameters.string("username")
                && !user.is_empty()
            {
                args.push(Value::from(user.as_str()));
            }
            args.push(Value::from(password.as_str()));
            init_commands.push(Command::raw("AUTH", args));
        }
        if let Some(database) = parameters.string("database")
            && !database.is_empty()
        {
            init_commands.push(Command::raw("SELECT", vec![Value::from(database.as_str())]));
        }
        Self {
            parameters,
            init_commands,
            resource: Mutex::new(None),
        }
    }

    /// `getParameters()`.
    pub const fn parameters(&self) -> &Parameters {
        &self.parameters
    }

    /// `getInitCommands()`.
    pub fn init_commands(&self) -> &[Command] {
        &self.init_commands
    }

    /// The socket's lock; a poisoned lock (a panic while it was held) is
    /// a lost connection.
    fn lock(&self) -> Result<MutexGuard<'_, Option<redis::Connection>>, Exception> {
        self.resource
            .lock()
            .map_err(|_| self.connection_error("Error while reading line from the server."))
    }

    /// `isConnected()`.
    pub fn is_connected(&self) -> bool {
        self.lock().is_ok_and(|resource| resource.is_some())
    }

    /// `disconnect()`.
    pub fn disconnect(&self) {
        if let Ok(mut resource) = self.lock() {
            *resource = None;
        }
    }

    /// `onConnectionError($message)`: a `ConnectionException` whose
    /// message ends with the parameters.
    fn connection_error(&self, message: &str) -> Exception {
        Exception::connection(
            format!("{message} [{}]", self.parameters),
            identifier(&self.parameters),
        )
    }

    /// `createResource()`: the socket, with the connect and read/write
    /// timeouts.
    fn create_resource(&self) -> Result<redis::Connection, Exception> {
        let p = &self.parameters;
        let scheme = p.string("scheme").unwrap_or_default();
        let host = p.string("host").unwrap_or_default();
        let port = p
            .get("port")
            .map_or(6379, |v| u16::try_from(ops::to_int(v)).unwrap_or(0));
        let addr = match scheme.as_str() {
            "unix" => unix_addr(&p.string("path").unwrap_or_default())
                .ok_or_else(|| self.connection_error("Unix sockets are not supported"))?,
            "tls" | "rediss" => ConnectionAddr::TcpTls {
                host,
                port,
                insecure: false,
                tls_params: None,
            },
            _ => ConnectionAddr::Tcp(host, port),
        };
        let info = addr
            .into_connection_info()
            .map_err(|e| self.connection_error(&error_text(&e)))?
            .set_redis_settings(RedisConnectionInfo::default().set_skip_set_lib_name());
        let client =
            redis::Client::open(info).map_err(|e| self.connection_error(&error_text(&e)))?;
        let timeout = p.get("timeout").map_or(5.0, float);
        let connection = if timeout > 0.0 {
            client.get_connection_with_timeout(Duration::from_secs_f64(timeout))
        } else {
            client.get_connection()
        }
        .map_err(|e| self.connection_error(&error_text(&e)))?;
        if let Some(rw) = p.get("read_write_timeout") {
            let rw = float(rw);
            let rw = (rw > 0.0).then(|| Duration::from_secs_f64(rw));
            connection
                .set_read_timeout(rw)
                .and_then(|()| connection.set_write_timeout(rw))
                .map_err(|e| self.connection_error(&error_text(&e)))?;
        }
        Ok(connection)
    }

    /// A new socket, after its connect commands.
    fn open(&self) -> Result<redis::Connection, Exception> {
        let mut connection = self.create_resource()?;
        for command in &self.init_commands {
            let reply = send(&mut connection, slice::from_ref(command))
                .map_err(|e| self.connection_error(&e))?;
            if let Some(Response::Error(e)) = reply.first() {
                return Err(self.connection_error(&format!(
                    "`{}` failed: {}",
                    command.id(),
                    e.message()
                )));
            }
        }
        Ok(connection)
    }

    /// The open socket, after `connect()`.
    fn resource(&self) -> Result<MutexGuard<'_, Option<redis::Connection>>, Exception> {
        let mut resource = self.lock()?;
        if resource.is_none() {
            *resource = Some(self.open()?);
        }
        Ok(resource)
    }

    /// `connect()`.
    ///
    /// # Errors
    ///
    /// The `ConnectionException` of a failed connection or connect command.
    pub fn connect(&self) -> Result<(), Exception> {
        drop(self.resource()?);
        Ok(())
    }

    /// `executeCommand($command)`: the reply, not parsed.
    ///
    /// # Errors
    ///
    /// A `ConnectionException` when the connection fails.
    pub fn execute(&self, command: &Command) -> Result<Response, Exception> {
        Ok(self
            .execute_all(slice::from_ref(command))?
            .pop()
            .unwrap_or(Response::Value(Value::Null)))
    }

    /// `read()`: the next reply of the server that no command has read yet,
    /// such as the second one of an `UNSUBSCRIBE` from two channels.
    ///
    /// # Errors
    ///
    /// A `ConnectionException` when the connection fails.
    pub fn read(&self) -> Result<Response, Exception> {
        let mut resource = self.resource()?;
        let reply = resource
            .as_mut()
            .and_then(|connection| connection.recv_response().ok());
        if reply.is_none() {
            *resource = None;
        }
        drop(resource);
        reply
            .map(response)
            .ok_or_else(|| self.connection_error("Error while reading line from the server."))
    }

    /// The commands written together, then their replies read in order
    /// (what a pipeline does).
    ///
    /// # Errors
    ///
    /// A `ConnectionException` when the connection fails.
    pub fn execute_all(&self, commands: &[Command]) -> Result<Vec<Response>, Exception> {
        let mut resource = self.resource()?;
        let Some(connection) = resource.as_mut() else {
            return Err(self.connection_error("Error while reading line from the server."));
        };
        let result = send(connection, commands);
        if result.is_err() {
            *resource = None;
        }
        drop(resource);
        result.map_err(|_| self.connection_error("Error while reading line from the server."))
    }
}

/// Sends commands in one pipeline and keeps every reply.
fn send(connection: &mut redis::Connection, commands: &[Command]) -> Result<Vec<Response>, String> {
    let mut pipe = redis::pipe();
    pipe.ignore_errors();
    for command in commands {
        let mut cmd = redis::cmd(command.id());
        for arg in command.argument_bytes() {
            cmd.arg(arg);
        }
        pipe.add_command(cmd);
    }
    let reply: redis::Value = pipe.query(connection).map_err(|e| error_text(&e))?;
    match reply {
        redis::Value::Array(replies) => Ok(replies.into_iter().map(response).collect()),
        other => Ok(vec![response(other)]),
    }
}

#[cfg(unix)]
#[expect(
    clippy::unnecessary_wraps,
    reason = "the Windows version has no Unix sockets"
)]
fn unix_addr(path: &str) -> Option<ConnectionAddr> {
    Some(ConnectionAddr::Unix(PathBuf::from(path)))
}

#[cfg(not(unix))]
fn unix_addr(_path: &str) -> Option<ConnectionAddr> {
    None
}

/// The parameters' `"host:port"` (`getIdentifier()`), or the socket path.
pub fn identifier(parameters: &Parameters) -> String {
    if parameters.string("scheme").as_deref() == Some("unix") {
        return parameters.string("path").unwrap_or_default();
    }
    format!(
        "{}:{}",
        parameters.string("host").unwrap_or_default(),
        parameters.get("port").map_or_else(String::new, string_of)
    )
}
