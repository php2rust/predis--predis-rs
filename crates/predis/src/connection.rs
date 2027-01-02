//! Port of Predis' connection interfaces.
//!
//! A [`Connection`] is one server ([`NodeConnection`]) or several
//! ([`AggregateConnection`]): a cluster or a replication. Connections are
//! shared by handle, as PHP objects are, and take commands from any thread;
//! one `execute()` of a node (a command and its reply), one pipeline and one
//! transaction runs at a time. Who calls `write_request()`,
//! `read_response()` or `read()` keeps other threads away, with [`Turns`]
//! for example.
//!
//! Upstream: predis/predis src/Connection/ConnectionInterface.php src/Connection/NodeConnectionInterface.php src/Connection/AggregateConnectionInterface.php src/Connection/CompositeConnectionInterface.php src/Connection/Cluster/ClusterInterface.php src/Connection/Replication/ReplicationInterface.php

pub(crate) mod aggregate;
pub mod cluster;
mod composite;
mod factory;
mod pool;
pub mod replication;
mod resource;
mod stream;
mod turns;

use std::any::{self, Any};
use std::{fmt, sync};

use php2rs_compatibility_tools::value::{Value, ops};

use self::cluster::RedisCluster;
pub use self::composite::CompositeStreamConnection;
pub use self::factory::{Factory, FactoryInterface, Initializer, SharedFactory};
pub use self::pool::Picker;
use self::replication::SentinelReplication;
pub use self::resource::{
    Handle, SharedStream, SharedStreamFactory, Stream, StreamFactory, StreamFactoryInterface,
    StreamInterface,
};
pub use self::stream::StreamConnection;
pub use self::turns::Turns;
use crate::command::Command;
use crate::exception::{Exception, ExceptionClass};
use crate::parameters::{Parameters, string_of};
use crate::protocol::ProtocolProcessor;
use crate::response::Response;
#[doc(inline)]
pub use crate::socket::Resource as SocketResource;

/// A connection shared by the clients made from one another (upstream
/// objects are shared by handle), and by an aggregate connection and the
/// clients of its nodes.
#[expect(
    clippy::disallowed_types,
    reason = "a client made from another one (symfony/cache's copy with exceptions off) shares its connection, as PHP objects are shared"
)]
pub type SharedConnection = sync::Arc<dyn Connection>;

/// A connection to one server, shared by the aggregate it is in and the
/// exceptions that name it.
#[expect(
    clippy::disallowed_types,
    reason = "an aggregate, its clients and an exception have the same node, as PHP objects are shared"
)]
pub type SharedNode = sync::Arc<dyn NodeConnection>;

/// A node as the caller of an aggregate connection gives it.
#[derive(Debug, Clone)]
pub enum Node {
    /// A URI, an array of parameters, or `null` for the defaults.
    Description(Value),
    /// Parameters that are used as they are, without the client's
    /// defaults.
    Parameters(Parameters),
    /// A connection.
    Connection(SharedNode),
}

impl From<Value> for Node {
    fn from(value: Value) -> Self {
        Self::Description(value)
    }
}

impl From<&str> for Node {
    fn from(uri: &str) -> Self {
        Self::Description(Value::from(uri))
    }
}

impl From<Parameters> for Node {
    fn from(parameters: Parameters) -> Self {
        Self::Parameters(parameters)
    }
}

impl From<SharedNode> for Node {
    fn from(connection: SharedNode) -> Self {
        Self::Connection(connection)
    }
}

impl Node {
    /// The connection itself, or a new one of `factory`.
    ///
    /// # Errors
    ///
    /// As [`FactoryInterface::create`].
    pub fn connection(self, factory: &dyn FactoryInterface) -> Result<SharedNode, Exception> {
        match self {
            Self::Description(value) => factory.create(&value),
            Self::Parameters(parameters) => factory.create_with(parameters),
            Self::Connection(connection) => Ok(connection),
        }
    }
}

/// `Predis\Connection\ConnectionInterface`: a connection to one server, or an
/// aggregate of several.
pub trait Connection: Any + fmt::Debug + Send + Sync {
    /// `connect()`.
    ///
    /// # Errors
    ///
    /// The `ConnectionException` of a failed connection.
    fn connect(&self) -> Result<(), Exception>;

    /// `disconnect()`.
    fn disconnect(&self);

    /// `isConnected()`.
    fn is_connected(&self) -> bool;

    /// `writeRequest($command)`.
    ///
    /// # Errors
    ///
    /// A `ConnectionException` when the connection fails, or what the
    /// aggregate throws.
    fn write_request(&self, command: &Command) -> Result<(), Exception>;

    /// `readResponse($command)`: the reply, not parsed.
    ///
    /// # Errors
    ///
    /// As [`Self::write_request`], or the `ProtocolException` of a reply
    /// that is not one.
    fn read_response(&self, command: &Command) -> Result<Response, Exception>;

    /// `executeCommand($command)`: the reply, not parsed.
    ///
    /// # Errors
    ///
    /// As [`Self::write_request`] and [`Self::read_response`].
    fn execute(&self, command: &Command) -> Result<Response, Exception>;

    /// `write($buffer)`: serialized commands; an aggregate gives each one to
    /// its node.
    ///
    /// # Errors
    ///
    /// As [`Self::write_request`].
    fn write(&self, buffer: &[u8]) -> Result<(), Exception>;

    /// `read()`: the next reply of the server that no command has read yet,
    /// such as the second one of an `UNSUBSCRIBE` from two channels.
    ///
    /// # Errors
    ///
    /// A `ConnectionException` when the connection fails, a
    /// `ProtocolException` for a reply that is not one, or an `Error` for an
    /// aggregate without this method.
    fn read(&self) -> Result<Response, Exception> {
        let class = self.class();
        Err(Exception::new(
            ExceptionClass::Error,
            format!("Call to undefined method {class}::read()"),
        ))
    }

    /// `getParameters()`: those of a node, or the ones that an aggregate
    /// takes for its own, if it has any.
    fn connection_parameters(&self) -> Option<Parameters>;

    /// `get_class($this)`: the class of Predis, or the name of the Rust
    /// type.
    fn class(&self) -> &'static str {
        any::type_name::<Self>()
    }

    /// `$this instanceof NodeConnectionInterface`.
    fn as_node(&self) -> Option<&dyn NodeConnection> {
        None
    }

    /// `$this instanceof AggregateConnectionInterface`.
    fn as_aggregate(&self) -> Option<&dyn AggregateConnection> {
        None
    }

    /// `$this instanceof ClusterInterface`.
    fn as_cluster(&self) -> Option<&dyn ClusterConnection> {
        None
    }

    /// `$this instanceof ReplicationInterface`.
    fn as_replication(&self) -> Option<&dyn ReplicationConnection> {
        None
    }

    /// `$this instanceof RedisCluster`.
    fn as_redis_cluster(&self) -> Option<&RedisCluster> {
        None
    }

    /// `$this instanceof SentinelReplication`.
    fn as_sentinel(&self) -> Option<&SentinelReplication> {
        None
    }

    /// `$this->getConnectionBy$selector($value)`, for the selectors of
    /// `Client::getClientBy()` (`id`, `key`, `slot`, `role`, `alias` and
    /// `command`, in lower case): `None` when the class has no such method.
    fn connection_by(
        &self,
        _selector: &str,
        _value: &Selection<'_>,
    ) -> Option<Result<Option<SharedConnection>, Exception>> {
        None
    }
}

/// The value that `Client::getClientBy()` selects a connection with: a
/// string or an integer, or a command.
#[derive(Debug, Clone)]
pub enum Selection<'a> {
    /// An id, a key, a slot, a role or an alias.
    Value(Value),
    /// A command.
    Command(&'a Command),
}

impl Selection<'_> {
    /// The value as a string, as PHP's methods take it.
    pub fn string(&self) -> String {
        match self {
            Self::Value(value) => string_of(value),
            Self::Command(command) => command.id().to_owned(),
        }
    }

    /// The value as an integer (a slot).
    pub fn int(&self) -> i64 {
        match self {
            Self::Value(value) => ops::to_int(value),
            Self::Command(_) => 0,
        }
    }
}

impl fmt::Display for Selection<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.string())
    }
}

impl From<Value> for Selection<'_> {
    fn from(value: Value) -> Self {
        Self::Value(value)
    }
}

impl From<&str> for Selection<'_> {
    fn from(value: &str) -> Self {
        Self::Value(Value::from(value))
    }
}

impl From<i64> for Selection<'_> {
    fn from(value: i64) -> Self {
        Self::Value(Value::Int(value))
    }
}

impl<'a> From<&'a Command> for Selection<'a> {
    fn from(command: &'a Command) -> Self {
        Self::Command(command)
    }
}

/// A node as a connection, for [`Connection::connection_by`].
#[expect(
    clippy::unnecessary_wraps,
    reason = "the value of `Connection::connection_by`"
)]
pub fn found(node: Option<SharedNode>) -> Option<Result<Option<SharedConnection>, Exception>> {
    Some(Ok(node.map(|node| node as SharedConnection)))
}

impl dyn Connection {
    /// `instanceof ClusterInterface`.
    pub fn is_cluster(&self) -> bool {
        self.as_cluster().is_some()
    }

    /// `instanceof ReplicationInterface`.
    pub fn is_replication(&self) -> bool {
        self.as_replication().is_some()
    }

    /// `switchToMaster()` of a replication; nothing for the others.
    ///
    /// # Errors
    ///
    /// As the replication's `switchToMaster()`.
    pub fn switch_to_master(&self) -> Result<(), Exception> {
        self.as_replication()
            .map_or(Ok(()), ReplicationConnection::switch_to_master)
    }

    /// `getIterator()` of a cluster: its nodes; a connection that is not
    /// a cluster is its own only node.
    ///
    /// # Errors
    ///
    /// As [`ClusterConnection::nodes`].
    pub fn nodes(self: &SharedConnection) -> Result<Vec<SharedConnection>, Exception> {
        let Some(cluster) = self.as_cluster() else {
            return Ok(vec![SharedConnection::clone(self)]);
        };
        let nodes = cluster.nodes()?.into_iter();
        Ok(nodes.map(|node| node as SharedConnection).collect())
    }
}

/// `Predis\Connection\NodeConnectionInterface`: one server.
pub trait NodeConnection: Connection {
    /// The handle of this connection, for an exception or an iterator over
    /// its replies; `None` while the last handle is dropped.
    fn shared(&self) -> Option<SharedNode>;

    /// Waits until no other thread uses the connection, and keeps the others
    /// away until [`Self::end_turn`]. The thread may do so again meanwhile.
    /// [`Turns`] calls both; PHP has no threads, and no such method.
    fn begin_turn(&self) {}

    /// Ends the last [`Self::begin_turn`] of this thread.
    fn end_turn(&self) {}

    /// `getParameters()`.
    fn parameters(&self) -> &Parameters;

    /// `getClientId()`: the id that the server gave to the connection.
    fn client_id(&self) -> Option<i64> {
        None
    }

    /// `addConnectCommand($command)`: a command that is sent first on each
    /// new connection.
    fn add_connect_command(&self, command: Command);

    /// `getInitCommands()`.
    fn init_commands(&self) -> Vec<Command> {
        Vec::new()
    }

    /// `addSessionCommand($key, $command)`: a command that is sent again on
    /// each new connection, until it is removed.
    fn add_session_command(&self, _key: &str, _command: Command) {}

    /// `removeSessionCommand($key)`.
    fn remove_session_command(&self, _key: &str) {}

    /// `removeSessionCommandsByPrefix($prefix)`.
    fn remove_session_commands_by_prefix(&self, _prefix: &str) {}

    /// `getSessionCommands()`: with their keys.
    fn session_commands(&self) -> Vec<(String, Command)> {
        Vec::new()
    }

    /// `hasDataToRead()`: whether a read would not wait.
    fn has_data_to_read(&self) -> bool {
        true
    }

    /// `getPeerName()`: the address of the server.
    fn peer_name(&self) -> Option<String> {
        None
    }

    /// `getResource()`: the stream, after `connect()`; `None` for a
    /// connection without one.
    ///
    /// # Errors
    ///
    /// As [`Connection::connect`].
    fn resource(&self) -> Result<Option<SharedStream>, Exception>;

    /// `(string) $connection`: `host:port`, or the path of a Unix socket.
    fn id(&self) -> String {
        identifier(self.parameters())
    }
}

/// `Predis\Connection\CompositeConnectionInterface`: a connection whose
/// protocol is an object of its own, which reads and writes through these.
pub trait CompositeConnection: NodeConnection {
    /// `getProtocol()`.
    fn protocol(&self) -> &dyn ProtocolProcessor;

    /// `writeBuffer($buffer)`.
    ///
    /// # Errors
    ///
    /// A `ConnectionException` when the connection fails.
    fn write_buffer(&self, buffer: &[u8]) -> Result<(), Exception>;

    /// `readBuffer($length)`: `length` bytes.
    ///
    /// # Errors
    ///
    /// A `ConnectionException` when the connection ends before, or an
    /// `InvalidArgumentException` for a length that is not more than 0.
    fn read_buffer(&self, length: i64) -> Result<Vec<u8>, Exception>;

    /// `readLine()`: a line without its end.
    ///
    /// # Errors
    ///
    /// A `ConnectionException` when the connection fails.
    fn read_line(&self) -> Result<Vec<u8>, Exception>;
}

/// `Predis\Connection\AggregateConnectionInterface`: several servers.
pub trait AggregateConnection: Connection {
    /// `add($connection)`.
    fn add(&self, connection: SharedNode);

    /// `remove($connection)`: whether the aggregate had it.
    fn remove(&self, connection: &dyn NodeConnection) -> bool;

    /// `getConnectionByCommand($command)`.
    ///
    /// # Errors
    ///
    /// A `NotSupportedException` for a command that the aggregate refuses,
    /// or the exception of an aggregate without nodes.
    fn connection_by_command(&self, command: &Command) -> Result<SharedNode, Exception>;

    /// `getConnectionById($connectionID)`.
    fn connection_by_id(&self, id: &str) -> Option<SharedNode>;
}

/// `Predis\Connection\Cluster\ClusterInterface`. The methods of its
/// `getClusterStrategy()` are methods of the cluster.
pub trait ClusterConnection: AggregateConnection {
    /// `executeCommandOnEachNode($command)`: the reply of each node, of the
    /// replicas too.
    ///
    /// # Errors
    ///
    /// What a node throws.
    fn execute_on_each_node(&self, command: &Command) -> Result<Vec<Response>, Exception>;

    /// `getClusterStrategy()->getSlot($command)`.
    ///
    /// # Errors
    ///
    /// The `EmptyRingException` of a cluster without nodes.
    fn command_slot(&self, command: &Command) -> Result<Option<u32>, Exception>;

    /// `getClusterStrategy()->getSlotByKey($key)`.
    ///
    /// # Errors
    ///
    /// As [`Self::command_slot`].
    fn key_slot(&self, key: &[u8]) -> Result<u32, Exception>;

    /// `getClusterStrategy()->checkSameSlotForKeys($keys)`.
    fn has_same_slot(&self, keys: &[Vec<u8>]) -> bool;

    /// `getIterator()`: the nodes.
    ///
    /// # Errors
    ///
    /// Those of asking the nodes for the slot map.
    fn nodes(&self) -> Result<Vec<SharedNode>, Exception>;
}

/// `Predis\Connection\Replication\ReplicationInterface`.
pub trait ReplicationConnection: AggregateConnection {
    /// `switchTo($connection)`.
    ///
    /// # Errors
    ///
    /// An `InvalidArgumentException` for a connection that is not in the
    /// replication.
    fn switch_to(&self, connection: &SharedNode) -> Result<(), Exception>;

    /// `switchToMaster()`.
    ///
    /// # Errors
    ///
    /// The exception of a replication without a master.
    fn switch_to_master(&self) -> Result<(), Exception>;

    /// `switchToSlave()`.
    ///
    /// # Errors
    ///
    /// The exception of a replication without a replica.
    fn switch_to_slave(&self) -> Result<(), Exception>;

    /// `getCurrent()`: the connection in use.
    fn current(&self) -> Option<SharedNode>;

    /// `getMaster()`.
    ///
    /// # Errors
    ///
    /// Those of asking the Sentinels for it.
    fn master(&self) -> Result<Option<SharedNode>, Exception>;

    /// `getSlaves()`.
    ///
    /// # Errors
    ///
    /// Those of asking the Sentinels for them.
    fn slaves(&self) -> Result<Vec<SharedNode>, Exception>;
}

/// What a request that is only written gives.
const NO_REPLY: Response = Response::Value(Value::Null);

/// The way that a command goes to a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Method {
    WriteRequest,
    ReadResponse,
    ExecuteCommand,
}

impl Method {
    /// `$connection->$method($command)`.
    fn call(
        self,
        connection: &dyn NodeConnection,
        command: &Command,
    ) -> Result<Response, Exception> {
        match self {
            Self::WriteRequest => connection.write_request(command).map(|()| NO_REPLY),
            Self::ReadResponse => connection.read_response(command),
            Self::ExecuteCommand => connection.execute(command),
        }
    }
}

/// The `InvalidArgumentException` of a replication for a connection that it
/// does not have.
fn not_found() -> Exception {
    Exception::new(
        ExceptionClass::InvalidArgument,
        "Invalid connection or connection not found.",
    )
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
