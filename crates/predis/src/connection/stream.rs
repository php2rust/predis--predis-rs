//! Port of Predis\Connection\StreamConnection and its parent.
//!
//! A connection to one server over TCP, TLS or a Unix socket. It is opened
//! on first use, and sends its connect commands first (`AUTH`, `SELECT`). A
//! failure closes it; the next command opens it again.
//!
//! Differences from upstream: a length that is not a number, is negative
//! (but `-1`) or is above [`MAX_BULK`] or [`MAX_COUNT`], and arrays nested
//! deeper than [`MAX_DEPTH`], are a `ProtocolException`. PHP reads the
//! first as 0 and has no limits.
//!
//! [`MAX_BULK`]: crate::protocol::MAX_BULK
//! [`MAX_COUNT`]: crate::protocol::MAX_COUNT
//!
//! Upstream: predis/predis src/Connection/StreamConnection.php src/Connection/AbstractConnection.php

use std::fmt;
use std::sync::{self, Mutex};
use std::time::Duration;

use php2rs_compatibility_tools::value::filter::{
    FILTER_NULL_ON_FAILURE, FILTER_VALIDATE_BOOLEAN, filter_var,
};
use php2rs_compatibility_tools::value::{PhpArray, Value, net, ops};

use crate::command::Command;
use crate::connection::{Connection, NodeConnection, SharedNode};
use crate::exception::{Exception, ExceptionClass};
use crate::parameters::{Parameters, string_of};
use crate::php::{Turn, lock};
use crate::protocol::{self, MAX_DEPTH, text};
use crate::response::{Error, Response, Status};
use crate::socket::{ClientOptions, Mode, Refused, Resource, Socket, stream_socket_client};

pub(super) const NO_LINE: &str = "Error while reading line from the server.";
pub(super) const NO_BYTES: &str = "Error while reading bytes from the server.";

/// The state of a connection over a stream (`AbstractConnection`).
pub(super) struct Stream {
    /// The connection itself, for the exceptions that name it.
    this: sync::Weak<dyn NodeConnection>,
    parameters: Parameters,
    init_commands: Mutex<Vec<Command>>,
    resource: Mutex<Option<Resource>>,
    /// Held during an exchange, a pipeline or a transaction, so that two
    /// threads do not read each other's replies.
    turn: Turn,
}

impl fmt::Debug for Stream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.parameters, f)
    }
}

impl Stream {
    /// `new $class($parameters)`.
    pub(super) fn new(this: sync::Weak<dyn NodeConnection>, parameters: Parameters) -> Self {
        Self {
            this,
            parameters,
            init_commands: Mutex::default(),
            resource: Mutex::default(),
            turn: Turn::default(),
        }
    }

    /// `assertParameters($parameters)`: the scheme has to be one of a
    /// stream.
    pub(super) fn assert_parameters(parameters: &Parameters) -> Result<(), Exception> {
        let scheme = parameters.string("scheme").unwrap_or_default();
        if ["tcp", "redis", "unix", "tls", "rediss"].contains(&&*scheme) {
            return Ok(());
        }
        Err(Exception::new(
            ExceptionClass::InvalidArgument,
            format!("Invalid scheme: '{scheme}'."),
        ))
    }

    pub(super) fn shared(&self) -> Option<SharedNode> {
        self.this.upgrade()
    }

    pub(super) const fn parameters(&self) -> &Parameters {
        &self.parameters
    }

    pub(super) fn add_connect_command(&self, command: Command) {
        lock(&self.init_commands).push(command);
    }

    pub(super) fn init_commands(&self) -> Vec<Command> {
        lock(&self.init_commands).clone()
    }

    pub(super) fn is_connected(&self) -> bool {
        lock(&self.resource).is_some()
    }

    pub(super) fn disconnect(&self) {
        let resource = lock(&self.resource).take();
        if let Some(resource) = resource {
            resource.close();
        }
    }

    /// The turn of this thread, until the guard is dropped.
    pub(super) fn turn(&self) -> TurnGuard<'_> {
        self.turn.begin();
        TurnGuard(&self.turn)
    }

    pub(super) fn begin_turn(&self) {
        self.turn.begin();
    }

    pub(super) fn end_turn(&self) {
        self.turn.end();
    }
}

/// The turn of one exchange.
#[derive(Debug)]
pub(super) struct TurnGuard<'a>(&'a Turn);

impl Drop for TurnGuard<'_> {
    fn drop(&mut self) {
        self.0.end();
    }
}

/// `__destruct()`: a persistent stream stays open.
impl Drop for Stream {
    fn drop(&mut self) {
        let persistent = self.parameters.get("persistent");
        if !persistent.is_some_and(Value::is_truthy) {
            self.disconnect();
        }
    }
}

/// What the connections over a stream do in their own way.
pub(super) trait Exchange: NodeConnection + Sized {
    fn stream(&self) -> &Stream;

    /// `writeRequest($command)`.
    fn send(&self, command: &Command) -> Result<(), Exception>;

    /// `read()`.
    fn receive(&self) -> Result<Response, Exception>;
}

/// `onConnectionError($message, $code)` and `onProtocolError($message)`:
/// disconnects, and gives the exception to throw.
fn failure(
    connection: &impl Exchange,
    class: ExceptionClass,
    message: &str,
    code: i32,
) -> Exception {
    let message = format!("{message} [{}]", connection.parameters());
    Exception::communication(class, connection, message, code).handle()
}

pub(super) fn connection_error(connection: &impl Exchange, message: &str) -> Exception {
    failure(connection, ExceptionClass::Connection, message, 0)
}

/// `connect()`, then the connect commands on a new stream.
pub(super) fn connect(connection: &impl Exchange) -> Result<(), Exception> {
    let stream = connection.stream();
    if stream.is_connected() {
        return Ok(());
    }
    let resource = create_resource(connection)?;
    *lock(&stream.resource) = Some(resource);
    for command in stream.init_commands() {
        connection.send(&command)?;
        let response = connection.receive()?;
        // An old server does not know CLIENT SETINFO.
        if let Response::Error(error) = response
            && command.id() != "CLIENT"
        {
            let message = format!("`{}` failed: {}", command.id(), error.message());
            return Err(connection_error(connection, &message));
        }
    }
    Ok(())
}

/// `getResource()`.
pub(super) fn resource(connection: &impl Exchange) -> Result<Resource, Exception> {
    loop {
        let resource = lock(&connection.stream().resource).clone();
        if let Some(resource) = resource {
            return Ok(resource);
        }
        connect(connection)?;
    }
}

/// Uses the stream, after `connect()`; `None` when it is closed.
pub(super) fn with_socket<T>(
    connection: &impl Exchange,
    use_socket: impl FnOnce(&mut Socket) -> T,
) -> Result<Option<T>, Exception> {
    let resource = resource(connection)?;
    let mut socket = resource.lock();
    Ok(socket.as_mut().map(use_socket))
}

/// `write($buffer)`.
pub(super) fn write(connection: &impl Exchange, buffer: &[u8]) -> Result<(), Exception> {
    match with_socket(connection, |socket| socket.write(buffer))? {
        Some(Ok(())) => Ok(()),
        _ => Err(connection_error(
            connection,
            "Error while writing bytes to the server.",
        )),
    }
}

/// `executeCommand($command)`.
pub(super) fn execute(
    connection: &impl Exchange,
    command: &Command,
) -> Result<Response, Exception> {
    let turn = connection.stream().turn();
    connection.send(command)?;
    let response = connection.receive();
    drop(turn);
    response
}

/// `filter_var($persistent, FILTER_VALIDATE_BOOLEAN,
/// FILTER_NULL_ON_FAILURE)`: `None` for text that is not a boolean, the
/// name of a persistent stream.
fn validate_persistent(persistent: &Value) -> Option<bool> {
    let flags = Value::Int(FILTER_NULL_ON_FAILURE);
    match filter_var(persistent, FILTER_VALIDATE_BOOLEAN, &flags) {
        Ok(Value::Bool(is_persistent)) => Some(is_persistent),
        _ => None,
    }
}

/// `createResource()`.
fn create_resource(connection: &impl Exchange) -> Result<Resource, Exception> {
    let parameters = connection.parameters();
    match &*parameters.string("scheme").unwrap_or_default() {
        "unix" => unix_stream(connection),
        "tls" | "rediss" => tls_stream(connection),
        _ => tcp_stream(connection),
    }
}

/// `tcpStreamInitializer($parameters)`.
fn tcp_stream(connection: &impl Exchange) -> Result<Resource, Exception> {
    let parameters = connection.parameters();
    let host = parameters.string("host").unwrap_or_default();
    let port = parameters.string("port").unwrap_or_default();
    let mut address = if net::validate_ip(host.as_bytes(), false, true) {
        format!("tcp://[{host}]:{port}")
    } else {
        format!("tcp://{host}:{port}")
    };
    let mut mode = Mode::CONNECT;
    if parameters
        .get("async_connect")
        .is_some_and(Value::is_truthy)
    {
        mode = mode.with(Mode::ASYNC_CONNECT);
    }
    if let Some(persistent) = parameters.get("persistent") {
        let is_persistent = validate_persistent(persistent);
        if is_persistent != Some(false) {
            mode = mode.with(Mode::PERSISTENT);
        }
        if is_persistent.is_none() {
            address = format!("{address}/{}", string_of(persistent));
        }
    }
    stream_socket(connection, &address, mode)
}

/// `unixStreamInitializer($parameters)`.
fn unix_stream(connection: &impl Exchange) -> Result<Resource, Exception> {
    let parameters = connection.parameters();
    let invalid = |message| Err(Exception::new(ExceptionClass::InvalidArgument, message));
    let Some(path) = parameters.string("path") else {
        return invalid("Missing UNIX domain socket path.");
    };
    let mut mode = Mode::CONNECT;
    match parameters.get("persistent").map(validate_persistent) {
        None | Some(Some(false)) => {}
        Some(Some(true)) => mode = mode.with(Mode::PERSISTENT),
        Some(None) => {
            return invalid(
                "Persistent connection IDs are not supported when using UNIX domain sockets.",
            );
        }
    }
    stream_socket(connection, &format!("unix://{path}"), mode)
}

/// `tlsStreamInitializer($parameters)`.
fn tls_stream(connection: &impl Exchange) -> Result<Resource, Exception> {
    let parameters = connection.parameters();
    let resource = tcp_stream(connection)?;
    let options = match parameters.get("ssl") {
        Some(Value::Array(options)) => options.clone(),
        _ => PhpArray::new(),
    };
    let host = parameters.string("host").unwrap_or_default();
    let encrypted = resource.enable_crypto(&options, &host);
    if matches!(encrypted, Ok(true)) {
        return Ok(resource);
    }
    // PHP leaves a persistent stream of a failed handshake in its list,
    // where no later handshake can succeed.
    resource.close();
    Err(match encrypted {
        Err(Refused::Thrown(thrown)) => thrown.into(),
        Err(Refused::Unsupported(message)) => Exception::new(ExceptionClass::NotSupported, message),
        _ => connection_error(
            connection,
            "Error while switching to encrypted communication",
        ),
    })
}

/// `createStreamSocket($parameters, $address, $flags)`.
fn stream_socket(
    connection: &impl Exchange,
    address: &str,
    mode: Mode,
) -> Result<Resource, Exception> {
    let parameters = connection.parameters();
    let is_on = |name| parameters.get(name).is_some_and(Value::is_truthy);
    let mut address = address.to_owned();
    if is_on("persistent")
        && is_on("conn_uid")
        && let Some(id) = parameters.string("conn_uid")
    {
        address = format!("{address}/{id}");
    }
    let options = ClientOptions {
        timeout: parameters.get("timeout").map_or(5.0, ops::to_float),
        mode,
        nodelay: is_on("tcp_nodelay"),
    };
    let resource = stream_socket_client(&address, options).map_err(|error| {
        let message = error.message.trim();
        failure(connection, ExceptionClass::Connection, message, error.code)
    })?;
    if let Some(timeout) = parameters.get("read_write_timeout").map(ops::to_float) {
        // 0 and less are no limit.
        let timeout = (timeout > 0.0)
            .then(|| Duration::try_from_secs_f64(timeout).ok())
            .flatten();
        if let Some(socket) = &*resource.lock() {
            // As PHP, which does not look at what stream_set_timeout() says.
            let _ = socket.set_timeout(timeout);
        }
    }
    Ok(resource)
}

/// Why a reply cannot be read.
enum Failure {
    /// The connection ended.
    Connection(&'static str),
    /// The reply is not one.
    Protocol(String),
}

/// `read()` of one reply.
fn read_reply(socket: &mut Socket, depth: usize) -> Result<Response, Failure> {
    let line = socket.line().ok_or(Failure::Connection(NO_LINE))?;
    let payload = line
        .get(1..line.len().saturating_sub(2))
        .unwrap_or_default();
    Ok(match line[0] {
        b'+' => Response::Status(Status::get(String::from_utf8_lossy(payload))),
        b'-' => Response::Error(Error::new(String::from_utf8_lossy(payload))),
        b':' => Response::Value(protocol::integer(payload)),
        b'$' => {
            let length = protocol::bulk_length(payload).map_err(Failure::Protocol)?;
            let Some(length) = length else {
                return Ok(Response::Value(Value::Null));
            };
            let data = socket.exactly(length + 2);
            let mut data = data.ok_or(Failure::Connection(NO_BYTES))?;
            data.truncate(length);
            Response::Value(Value::String(data.into()))
        }
        b'*' => {
            let count = protocol::multi_bulk_length(payload).map_err(Failure::Protocol)?;
            let Some(count) = count else {
                return Ok(Response::Value(Value::Null));
            };
            if depth == MAX_DEPTH {
                return Err(Failure::Protocol(protocol::TOO_DEEP.to_owned()));
            }
            let mut replies = Vec::new();
            for _ in 0..count {
                replies.push(read_reply(socket, depth + 1)?.into_value());
            }
            Response::Value(Value::Array(PhpArray::list(replies)))
        }
        prefix => {
            let prefix = char::from(prefix);
            let message = format!("Unknown response prefix: '{prefix}'.");
            return Err(Failure::Protocol(message));
        }
    })
}

/// `Predis\Connection\StreamConnection`.
#[derive(Debug)]
pub struct StreamConnection {
    stream: Stream,
}

#[expect(
    clippy::disallowed_types,
    reason = "the handle that an exception of the connection gives back"
)]
type Handle<T> = sync::Arc<T>;

impl StreamConnection {
    /// `new StreamConnection($parameters)`, without connecting.
    ///
    /// # Errors
    ///
    /// An `InvalidArgumentException` for a scheme that is not one of a
    /// stream.
    pub fn new(parameters: Parameters) -> Result<Handle<Self>, Exception> {
        Stream::assert_parameters(&parameters)?;
        Ok(Handle::new_cyclic(|this: &sync::Weak<Self>| Self {
            stream: Stream::new(this.clone(), parameters),
        }))
    }
}

impl Exchange for StreamConnection {
    fn stream(&self) -> &Stream {
        &self.stream
    }

    fn send(&self, command: &Command) -> Result<(), Exception> {
        let mut buffer = Vec::new();
        text::serialize(command, &mut buffer);
        write(self, &buffer)
    }

    fn receive(&self) -> Result<Response, Exception> {
        let reply = with_socket(self, |socket| read_reply(socket, 0))?;
        match reply.unwrap_or(Err(Failure::Connection(NO_LINE))) {
            Ok(reply) => Ok(reply),
            Err(Failure::Connection(message)) => Err(connection_error(self, message)),
            Err(Failure::Protocol(message)) => {
                Err(failure(self, ExceptionClass::Protocol, &message, 0))
            }
        }
    }
}

impl Connection for StreamConnection {
    fn connect(&self) -> Result<(), Exception> {
        let _turn = self.stream.turn();
        connect(self)
    }

    fn disconnect(&self) {
        self.stream.disconnect();
    }

    fn is_connected(&self) -> bool {
        self.stream.is_connected()
    }

    fn write_request(&self, command: &Command) -> Result<(), Exception> {
        self.send(command)
    }

    fn read_response(&self, _command: &Command) -> Result<Response, Exception> {
        self.receive()
    }

    fn execute(&self, command: &Command) -> Result<Response, Exception> {
        execute(self, command)
    }

    /// The commands written together, then their replies read in order.
    fn execute_all(&self, commands: &[Command]) -> Result<Vec<Response>, Exception> {
        let turn = self.stream.turn();
        let mut buffer = Vec::new();
        for command in commands {
            text::serialize(command, &mut buffer);
        }
        write(self, &buffer)?;
        let replies = commands.iter().map(|_| self.receive()).collect();
        drop(turn);
        replies
    }

    fn class(&self) -> &'static str {
        "Predis\\Connection\\StreamConnection"
    }

    fn as_node(&self) -> Option<&dyn NodeConnection> {
        Some(self)
    }
}

impl NodeConnection for StreamConnection {
    fn shared(&self) -> Option<SharedNode> {
        self.stream.shared()
    }

    fn begin_turn(&self) {
        self.stream.begin_turn();
    }

    fn end_turn(&self) {
        self.stream.end_turn();
    }

    fn parameters(&self) -> &Parameters {
        self.stream.parameters()
    }

    fn add_connect_command(&self, command: Command) {
        self.stream.add_connect_command(command);
    }

    fn init_commands(&self) -> Vec<Command> {
        self.stream.init_commands()
    }

    fn read(&self) -> Result<Response, Exception> {
        self.receive()
    }

    fn resource(&self) -> Result<Option<Resource>, Exception> {
        let _turn = self.stream.turn();
        resource(self).map(Some)
    }
}
