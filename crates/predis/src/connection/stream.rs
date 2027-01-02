//! Port of Predis\Connection\StreamConnection and its parent.
//!
//! A connection to one server over TCP, TLS or a Unix socket. It is opened
//! on first use, and sends its connect commands first (`HELLO`, `SELECT`). A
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
//! Upstream: predis/predis src/Connection/StreamConnection.php src/Connection/AbstractConnection.php src/TimeoutException.php

use std::sync::{self, Mutex};
use std::{fmt, iter};

use php2rs_compatibility_tools::value::random::random_bytes;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, ops};

use crate::command::Command;
use crate::connection::resource::{self, ENDED, SharedStream, StreamFactory, TIMED_OUT};
use crate::connection::{Connection, NodeConnection, SharedNode, SharedStreamFactory};
use crate::consumer::push::{PushResponse, push_response};
use crate::exception::{Exception, ExceptionClass};
use crate::observability;
use crate::parameters::Parameters;
use crate::php::{Turn, lock};
use crate::protocol::parser::{
    Parsed, ParserStrategy, ParserStrategyResolver, ParserStrategyResolverInterface as _,
};
use crate::protocol::{self, MAX_DEPTH};
use crate::response::{Error, Response};

/// The most bytes of a string that are read at once.
const CHUNK: usize = 4096;

/// The state of a connection over a stream (`AbstractConnection`).
pub(super) struct Stream {
    /// The connection itself, for the exceptions that name it.
    this: sync::Weak<dyn NodeConnection>,
    parameters: Parameters,
    parser: Box<dyn ParserStrategy>,
    factory: SharedStreamFactory,
    init_commands: Mutex<Vec<Command>>,
    /// What each new stream gets after the connect commands, by key.
    session_commands: Mutex<Vec<(String, Command)>>,
    resource: Mutex<Option<SharedStream>>,
    client_id: Mutex<Option<i64>>,
    peer_name: Mutex<Option<String>>,
    /// Held during an exchange, a pipeline or a transaction, so that two
    /// threads do not read each other's replies.
    turn: Turn,
}

impl fmt::Debug for Stream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.parameters, f)
    }
}

#[expect(
    clippy::disallowed_types,
    reason = "the handle that an exception of the connection gives back"
)]
pub(super) type Handle<T> = sync::Arc<T>;

impl Stream {
    /// `new $class($parameters, $factory)`.
    pub(super) fn new(
        this: sync::Weak<dyn NodeConnection>,
        parameters: Parameters,
        parser: Box<dyn ParserStrategy>,
        factory: Option<SharedStreamFactory>,
    ) -> Self {
        Self {
            this,
            parameters,
            parser,
            factory: factory.unwrap_or_else(|| Handle::new(StreamFactory)),
            init_commands: Mutex::default(),
            session_commands: Mutex::default(),
            resource: Mutex::default(),
            client_id: Mutex::default(),
            peer_name: Mutex::default(),
            turn: Turn::default(),
        }
    }

    /// `setParserStrategy()`.
    pub(super) fn parser(parameters: &Parameters) -> Result<Box<dyn ParserStrategy>, Exception> {
        ParserStrategyResolver.resolve(parameters.get("protocol").map_or(0, ops::to_int))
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

    pub(super) fn add_session_command(&self, key: &str, command: Command) {
        let mut commands = lock(&self.session_commands);
        match commands.iter_mut().find(|(known, _)| known == key) {
            Some((_, known)) => *known = command,
            None => commands.push((key.to_owned(), command)),
        }
    }

    pub(super) fn remove_session_command(&self, key: &str) {
        lock(&self.session_commands).retain(|(known, _)| known != key);
    }

    pub(super) fn remove_session_commands_by_prefix(&self, prefix: &str) {
        lock(&self.session_commands).retain(|(key, _)| !key.starts_with(prefix));
    }

    pub(super) fn session_commands(&self) -> Vec<(String, Command)> {
        lock(&self.session_commands).clone()
    }

    pub(super) fn client_id(&self) -> Option<i64> {
        *lock(&self.client_id)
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

    pub(super) fn has_data_to_read(&self) -> bool {
        let resource = lock(&self.resource).clone();
        // A stream that fails has an error to read.
        resource.is_some_and(|resource| resource.has_data_to_read().unwrap_or(true))
    }

    /// `getPeerName()`.
    pub(super) fn peer_name(&self) -> Option<String> {
        let mut peer_name = lock(&self.peer_name);
        if peer_name.is_none() {
            let resource = lock(&self.resource).clone();
            *peer_name = resource.and_then(|resource| resource.peer_name());
        }
        peer_name.clone()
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

    /// `isPersistent()`.
    fn is_persistent(&self) -> bool {
        resource::persistent(&self.parameters) != Some(false)
    }

    /// Opens the stream.
    fn open(&self) -> Result<(), Exception> {
        let stream = self.factory.create_stream(&self.parameters)?;
        *lock(&self.resource) = Some(stream);
        *lock(&self.peer_name) = None;
        if observability::is_enabled() {
            // The address of a stream that fails is not known any more.
            self.peer_name();
        }
        Ok(())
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
        if !self.is_persistent() {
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

/// `onConnectionError($message, 0, $previous)`: disconnects, and gives the
/// exception to throw.
pub(super) fn connection_error(connection: &impl Exchange, message: &str) -> Exception {
    let message = format!("{message} [{}]", connection.stream().parameters());
    Exception::communication(ExceptionClass::Connection, connection, message, 0).handle()
}

/// `onProtocolError($message)`.
fn protocol_error(connection: &impl Exchange, message: &str) -> Exception {
    let message = format!("{message} [{}]", connection.stream().parameters());
    Exception::communication(ExceptionClass::Protocol, connection, message, 0).handle()
}

/// `onStreamError($exception, $message)`.
pub(super) fn stream_error(
    connection: &impl Exchange,
    exception: Exception,
    message: &str,
) -> Exception {
    match exception.code {
        ENDED => connection_error(connection, message),
        TIMED_OUT => {
            let message = "Operation has timed out";
            Exception::communication(ExceptionClass::Timeout, connection, message, 0).handle()
        }
        _ => exception,
    }
}

/// `Failed: $message`, with the server's error as the one before.
fn refused(connection: &impl Exchange, message: &str) -> Exception {
    let previous = Exception::new(ExceptionClass::Server, message);
    connection_error(connection, &format!("Failed: {message}")).with_previous(previous)
}

/// `sendPipeline($commands)`: the commands written together, then the reply
/// of each.
fn send_pipeline(
    connection: &impl Exchange,
    commands: &[Command],
) -> Result<Vec<Response>, Exception> {
    if commands.is_empty() {
        return Ok(Vec::new());
    }
    let buffer = commands.iter().flat_map(Command::serialize_command);
    write(connection, &buffer.collect::<Vec<u8>>())?;
    let replies = commands.iter();
    replies
        .map(|command| read_response(connection, command))
        .collect()
}

/// `connect()`, then the connect commands on a new stream.
pub(super) fn connect(connection: &impl Exchange) -> Result<(), Exception> {
    let stream = connection.stream();
    if stream.is_connected() {
        return Ok(());
    }
    let collector = observability::collector();
    let start = collector
        .as_ref()
        .and_then(|collector| collector.start_connection_timer());
    stream.open()?;
    let commands = stream.init_commands();
    let mut commands = commands.as_slice();
    let mut replies = if stream.is_persistent() {
        initialize_persistent_stream(connection, commands)?
    } else {
        send_pipeline(connection, commands)?
    };
    // An old server does not know HELLO: what came after it is sent again,
    // as the client was not authenticated.
    if let (Some(Response::Error(error)), Some((first, rest))) =
        (replies.first(), commands.split_first())
    {
        on_connect_error(connection, error, first)?;
        commands = rest;
        replies = send_pipeline(connection, commands)?;
    }
    for (reply, command) in iter::zip(&replies, commands) {
        on_connect_response(connection, reply, command)?;
    }
    replay_session_commands(connection)?;
    if let (Some(collector), Some(start)) = (collector, start) {
        collector.record_connection_create_time(connection, start);
    }
    Ok(())
}

/// `initializePersistentStream()`: a stream that was open already is reset,
/// or given up when it does not answer as it has to.
fn initialize_persistent_stream(
    connection: &impl Exchange,
    commands: &[Command],
) -> Result<Vec<Response>, Exception> {
    let stream = connection.stream();
    let resource = resource(connection)?;
    if !resource.is_at_end()? && !resource.metadata_value("unread_bytes").is_truthy() {
        let nonce = random_bytes(16)?;
        let nonce: String = nonce.iter().map(|byte| format!("{byte:02x}")).collect();
        let mut all = vec![Command::raw("RESET", Vec::new())];
        all.extend_from_slice(commands);
        all.push(Command::raw("ECHO", vec![Value::from(&*nonce)]));
        if let Ok(mut replies) = send_pipeline(connection, &all)
            && replies.pop() == Some(Response::Value(Value::from(nonce)))
        {
            replies.remove(0);
            return Ok(replies);
        }
    }
    stream.disconnect();
    stream.open()?;
    send_pipeline(connection, commands)
}

/// `handleOnConnectResponse($response, $command)`.
fn on_connect_response(
    connection: &impl Exchange,
    response: &Response,
    command: &Command,
) -> Result<(), Exception> {
    if let Response::Error(error) = response {
        return on_connect_error(connection, error, command);
    }
    if command.id() == "HELLO"
        && let Response::Value(Value::Array(server)) = response
    {
        let protocol = connection.stream().parameters().get("protocol");
        let id = if protocol.map(ops::to_int) == Some(3) {
            server.get(&Key::from("id"))
        } else {
            let mut values = server.values();
            values.find(|value| crate::php::is(value, "id"));
            values.next()
        };
        *lock(&connection.stream().client_id) = id.map(ops::to_int);
    }
    Ok(())
}

/// `handleError($error, $failedCommand)`.
fn on_connect_error(
    connection: &impl Exchange,
    error: &Error,
    command: &Command,
) -> Result<(), Exception> {
    match command.id() {
        "CLIENT" => Ok(()),
        "HELLO" => {
            let mut arguments = command.arguments().values();
            if arguments.any(|argument| crate::php::is(argument, "AUTH")) {
                let password = connection.stream().parameters().get("password");
                let auth = Command::raw("AUTH", vec![password.cloned().unwrap_or_default()]);
                if let Response::Error(error) = exchange(connection, &auth)? {
                    return Err(refused(connection, error.message()));
                }
            }
            // A server without HELLO may not know the command either.
            let name = ["SETNAME", "predis"].map(Value::from).to_vec();
            exchange(connection, &Command::raw("CLIENT", name)).map(drop)
        }
        _ => Err(refused(connection, error.message())),
    }
}

/// `replaySessionCommands()`: a command that the server refuses is
/// forgotten.
fn replay_session_commands(connection: &impl Exchange) -> Result<(), Exception> {
    let stream = connection.stream();
    let (keys, commands): (Vec<_>, Vec<_>) = stream.session_commands().into_iter().unzip();
    let replies = send_pipeline(connection, &commands)?;
    for (key, reply) in iter::zip(keys, replies) {
        if matches!(reply, Response::Error(_)) {
            stream.remove_session_command(&key);
        }
    }
    Ok(())
}

/// `getResource()`.
pub(super) fn resource(connection: &impl Exchange) -> Result<SharedStream, Exception> {
    loop {
        let resource = lock(&connection.stream().resource).clone();
        if let Some(resource) = resource {
            return Ok(resource);
        }
        connect(connection)?;
    }
}

/// `write($buffer)`.
pub(super) fn write(connection: &impl Exchange, buffer: &[u8]) -> Result<(), Exception> {
    let stream = resource(connection)?;
    let mut rest = buffer;
    while !rest.is_empty() {
        let written = stream.write(rest).map_err(|exception| {
            let message = "Error while writing bytes to the server.";
            stream_error(connection, exception, message)
        })?;
        rest = rest.get(written..).unwrap_or_default();
    }
    Ok(())
}

/// `readResponse($command)`: what the server sent to others meanwhile is
/// lost.
pub(super) fn read_response(
    connection: &impl Exchange,
    command: &Command,
) -> Result<Response, Exception> {
    loop {
        let response = connection.receive()?;
        match push_response(&response) {
            Some(push) if !push.data_type()?.eq_ignore_ascii_case(command.id()) => {}
            _ => return Ok(response),
        }
    }
}

fn exchange(connection: &impl Exchange, command: &Command) -> Result<Response, Exception> {
    connection.send(command)?;
    read_response(connection, command)
}

/// `executeCommand($command)`.
pub(super) fn execute(
    connection: &impl Exchange,
    command: &Command,
) -> Result<Response, Exception> {
    let _turn = connection.stream().turn();
    exchange(connection, command)
}

/// What [`read_reply`] needs for each reply.
struct Reader<'a, E> {
    connection: &'a E,
    resource: SharedStream,
}

impl<E: Exchange> Reader<'_, E> {
    /// The first line of a reply.
    fn line(&self) -> Result<Vec<u8>, Exception> {
        let connection = self.connection;
        if self.resource.is_at_end()? {
            return Err(connection_error(connection, "Stream is already at the end"));
        }
        self.resource.read(-1).map_err(|exception| {
            let message = "Error while reading line from the server.";
            stream_error(connection, exception, message)
        })
    }

    /// `readByChunks($stream, $length)`: a string without the end of its
    /// line.
    fn bulk(&self, length: usize) -> Result<Vec<u8>, Exception> {
        let mut data = Vec::new();
        while data.len() < length + 2 {
            let left = (length + 2 - data.len()).min(CHUNK);
            let left = i64::try_from(left).unwrap_or(i64::MAX);
            let chunk = self.resource.read(left).map_err(|exception| {
                let message = "Error while reading bytes from the server.";
                stream_error(self.connection, exception, message)
            })?;
            data.extend(chunk);
        }
        data.truncate(length);
        Ok(data)
    }

    /// The `count` replies of an array.
    fn elements(&self, count: usize, depth: usize) -> Result<PhpArray, Exception> {
        let depth = self.nested(depth)?;
        let mut replies = Vec::new();
        for _ in 0..count {
            replies.push(self.reply(depth)?.into_value());
        }
        Ok(PhpArray::list(replies))
    }

    fn nested(&self, depth: usize) -> Result<usize, Exception> {
        if depth == MAX_DEPTH {
            return Err(protocol_error(self.connection, protocol::TOO_DEEP));
        }
        Ok(depth + 1)
    }

    /// The `count` pairs of a map.
    fn map(&self, count: usize, depth: usize) -> Result<PhpArray, Exception> {
        let depth = self.nested(depth)?;
        let mut map = PhpArray::new();
        for _ in 0..count {
            let key = self.reply(depth)?.into_value();
            let value = self.reply(depth)?.into_value();
            let Some(key) = Key::from_value(&key) else {
                let name = key.value_name();
                return Err(Exception::new(
                    ExceptionClass::TypeError,
                    format!("Cannot access offset of type {name} on array"),
                ));
            };
            map.insert(key, value);
        }
        Ok(map)
    }

    /// `read()`.
    fn reply(&self, depth: usize) -> Result<Response, Exception> {
        let connection = self.connection;
        let line = self.line()?;
        let parsed = connection.stream().parser.parse_data(&line);
        let parsed = parsed.map_err(|unexpected| {
            let kind = char::from(unexpected.kind);
            protocol_error(connection, &format!("Unknown response prefix: '{kind}'."))
        })?;
        let payload = line.get(1..line.len().saturating_sub(2));
        let payload = payload.unwrap_or_default();
        let number = match parsed {
            Parsed::Response(response) => return Ok(response),
            Parsed::BulkString(_) | Parsed::BlobError(_) | Parsed::VerbatimString { .. } => {
                protocol::bulk_length(payload)
            }
            Parsed::Array(_) | Parsed::Map(_) | Parsed::Set(_) | Parsed::Push(_) => {
                protocol::multi_bulk_length(payload)
            }
        };
        let number = number.map_err(|message| protocol_error(connection, &message))?;
        let Some(number) = number else {
            return Ok(Response::Value(Value::Null));
        };
        Ok(Response::Value(match parsed {
            Parsed::Response(response) => return Ok(response),
            Parsed::BulkString(_) => Value::String(self.bulk(number)?.into()),
            Parsed::VerbatimString { offset, .. } => {
                let text = self.bulk(number)?;
                let text = text.get(offset..).unwrap_or_default();
                Value::String(text.to_vec().into())
            }
            Parsed::BlobError(_) => {
                let message = self.bulk(number)?;
                let message = String::from_utf8_lossy(&message);
                return Ok(Response::Error(Error::new(message)));
            }
            Parsed::Array(_) | Parsed::Set(_) => Value::Array(self.elements(number, depth)?),
            Parsed::Map(_) => Value::Array(self.map(number, depth)?),
            Parsed::Push(_) => Value::new_object(PushResponse::new(self.elements(number, depth)?)),
        }))
    }
}

/// `Predis\Connection\StreamConnection`.
#[derive(Debug)]
pub struct StreamConnection {
    stream: Stream,
}

impl StreamConnection {
    /// `new StreamConnection($parameters)`, without connecting.
    ///
    /// # Errors
    ///
    /// An `InvalidArgumentException` for a protocol that is not 2 or 3.
    pub fn new(parameters: Parameters) -> Result<Handle<Self>, Exception> {
        Self::with_factory(parameters, None)
    }

    /// `new StreamConnection($parameters, $factory)`.
    ///
    /// # Errors
    ///
    /// As [`Self::new`].
    pub fn with_factory(
        parameters: Parameters,
        factory: Option<SharedStreamFactory>,
    ) -> Result<Handle<Self>, Exception> {
        let parser = Stream::parser(&parameters)?;
        Ok(Handle::new_cyclic(|this: &sync::Weak<Self>| Self {
            stream: Stream::new(this.clone(), parameters, parser, factory),
        }))
    }
}

impl Exchange for StreamConnection {
    fn stream(&self) -> &Stream {
        &self.stream
    }

    fn send(&self, command: &Command) -> Result<(), Exception> {
        write(self, &command.serialize_command())
    }

    fn receive(&self) -> Result<Response, Exception> {
        let resource = resource(self)?;
        let connection = self;
        Reader {
            connection,
            resource,
        }
        .reply(0)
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

    fn read_response(&self, command: &Command) -> Result<Response, Exception> {
        read_response(self, command)
    }

    fn write(&self, buffer: &[u8]) -> Result<(), Exception> {
        write(self, buffer)
    }

    fn execute(&self, command: &Command) -> Result<Response, Exception> {
        execute(self, command)
    }

    fn read(&self) -> Result<Response, Exception> {
        self.receive()
    }

    fn connection_parameters(&self) -> Option<Parameters> {
        Some(self.stream.parameters().clone())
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

    fn client_id(&self) -> Option<i64> {
        self.stream.client_id()
    }

    fn add_connect_command(&self, command: Command) {
        self.stream.add_connect_command(command);
    }

    fn init_commands(&self) -> Vec<Command> {
        self.stream.init_commands()
    }

    fn add_session_command(&self, key: &str, command: Command) {
        self.stream.add_session_command(key, command);
    }

    fn remove_session_command(&self, key: &str) {
        self.stream.remove_session_command(key);
    }

    fn remove_session_commands_by_prefix(&self, prefix: &str) {
        self.stream.remove_session_commands_by_prefix(prefix);
    }

    fn session_commands(&self) -> Vec<(String, Command)> {
        self.stream.session_commands()
    }

    fn has_data_to_read(&self) -> bool {
        self.stream.has_data_to_read()
    }

    fn peer_name(&self) -> Option<String> {
        self.stream.peer_name()
    }

    fn resource(&self) -> Result<Option<SharedStream>, Exception> {
        let _turn = self.stream.turn();
        resource(self).map(Some)
    }
}
