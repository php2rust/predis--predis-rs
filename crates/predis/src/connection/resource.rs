//! Port of Predis\Connection\Resource: the stream of a connection, and the
//! factory that opens it.
//!
//! A [`Stream`] has a socket, or any stream of PHP.
//!
//! Upstream: predis/predis src/Connection/Resource/Stream.php src/Connection/Resource/StreamFactory.php src/Connection/Resource/StreamFactoryInterface.php src/Connection/Resource/Exception/StreamInitException.php

use std::sync::{self, Mutex};
use std::time::Duration;
use std::{fmt, mem};

use php2rs_compatibility_tools::value::error_handler::{self, ErrorLevel};
use php2rs_compatibility_tools::value::filter::{
    FILTER_NULL_ON_FAILURE, FILTER_VALIDATE_BOOLEAN, filter_var,
};
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, net, ops, stream};

use crate::exception::{Exception, ExceptionClass};
use crate::parameters::{Parameters, string_of};
use crate::php::lock;
use crate::socket::{ClientOptions, Mode, Refused, Resource, Socket, stream_socket_client};

/// The code of an exception for a stream that has ended.
pub(super) const ENDED: i32 = 1;
/// The code of an exception for a stream that did not answer in time.
pub(super) const TIMED_OUT: i32 = 2;

fn runtime(message: impl Into<String>, code: i32) -> Exception {
    Exception {
        code,
        ..Exception::new(ExceptionClass::Runtime, message)
    }
}

/// `Psr\Http\Message\StreamInterface`, with the methods that Predis' own
/// stream adds to it. Each method that fails throws a `RuntimeException`.
pub trait StreamInterface: fmt::Debug + Send + Sync {
    /// `close()`.
    fn close(&self);

    /// `detach()`: the stream of PHP or of the system, which this object
    /// has no more.
    fn detach(&self) -> Option<Handle>;

    /// `getSize()`.
    fn size(&self) -> Option<i64>;

    /// `tell()`.
    ///
    /// # Errors
    ///
    /// See [`StreamInterface`].
    fn tell(&self) -> Result<i64, Exception>;

    /// `eof()`.
    ///
    /// # Errors
    ///
    /// See [`StreamInterface`].
    fn is_at_end(&self) -> Result<bool, Exception>;

    /// `isSeekable()`.
    fn is_seekable(&self) -> bool;

    /// `seek($offset, $whence)`.
    ///
    /// # Errors
    ///
    /// See [`StreamInterface`].
    fn seek(&self, offset: i64, whence: i64) -> Result<(), Exception>;

    /// `rewind()`.
    ///
    /// # Errors
    ///
    /// See [`StreamInterface`].
    fn rewind(&self) -> Result<(), Exception> {
        self.seek(0, 0)
    }

    /// `isWritable()`.
    fn is_writable(&self) -> bool;

    /// `write($string)`: how many bytes were written.
    ///
    /// # Errors
    ///
    /// See [`StreamInterface`]; the code is 1 for a stream that has ended
    /// and 2 for one that did not answer in time.
    fn write(&self, data: &[u8]) -> Result<usize, Exception>;

    /// `isReadable()`.
    fn is_readable(&self) -> bool;

    /// `read($length)`: up to `length` bytes, or a line with its end for
    /// -1.
    ///
    /// # Errors
    ///
    /// As [`Self::write`].
    fn read(&self, length: i64) -> Result<Vec<u8>, Exception>;

    /// `getContents()`: the rest of the stream.
    ///
    /// # Errors
    ///
    /// See [`StreamInterface`].
    fn contents(&self) -> Result<Vec<u8>, Exception>;

    /// `getMetadata()`; `null` without a stream.
    fn metadata(&self) -> Option<PhpArray>;

    /// `getMetadata($key)`.
    fn metadata_value(&self, key: &str) -> Value {
        let metadata = self.metadata().unwrap_or_default();
        metadata.get(&Key::from(key)).cloned().unwrap_or_default()
    }

    /// `hasDataToRead()` of Predis' stream, or whether the stream is not at
    /// its end: whether a read does not wait.
    ///
    /// # Errors
    ///
    /// See [`StreamInterface`].
    fn has_data_to_read(&self) -> Result<bool, Exception> {
        self.is_at_end().map(|is_at_end| !is_at_end)
    }

    /// `getPeerName()` of Predis' stream: the address of the other side.
    fn peer_name(&self) -> Option<String> {
        None
    }
}

/// A stream as a connection and its caller share it.
#[expect(
    clippy::disallowed_types,
    reason = "getResource() gives the stream that the connection reads, as PHP objects are shared"
)]
pub type SharedStream = sync::Arc<dyn StreamInterface>;

/// What a [`Stream`] is over.
#[derive(Clone)]
pub enum Handle {
    /// A socket.
    Socket(Resource),
    /// A stream of PHP, such as a file.
    Php(stream::Resource),
}

impl fmt::Debug for Handle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Socket(resource) => resource.resource_type(),
            Self::Php(resource) => resource.resource_type(),
        })
    }
}

impl Handle {
    /// `stream_get_meta_data($stream)`.
    fn metadata(&self) -> PhpArray {
        let resource = match self {
            Self::Php(resource) => {
                return stream::stream_get_meta_data(resource).unwrap_or_default();
            }
            Self::Socket(resource) => resource,
        };
        let mut metadata = PhpArray::new();
        let mut guard = resource.lock();
        let Some(socket) = guard.as_mut() else {
            return metadata;
        };
        metadata.insert("timed_out", Value::Bool(socket.is_timed_out()));
        metadata.insert("blocked", Value::Bool(true));
        metadata.insert("eof", Value::Bool(socket.is_at_end()));
        let kind = if socket.is_unix() {
            "unix_socket"
        } else {
            "tcp_socket/ssl"
        };
        metadata.insert("stream_type", Value::from(kind));
        metadata.insert("mode", Value::from("r+"));
        let unread = i64::try_from(socket.unread_count()).unwrap_or(i64::MAX);
        metadata.insert("unread_bytes", Value::Int(unread));
        metadata.insert("seekable", Value::Bool(false));
        drop(guard);
        metadata
    }

    fn has_stream(&self) -> bool {
        match self {
            Self::Socket(resource) => resource.is_open(),
            Self::Php(resource) => resource.is_open(),
        }
    }
}

/// Runs a function of PHP as with `@`: its warnings are lost, and what it
/// throws is its failure.
fn silently<T>(function: impl FnOnce() -> Result<Option<T>, Thrown>) -> Option<T> {
    let (result, _) = error_handler::collect(function);
    result.ok().flatten()
}

/// The properties of a [`Stream`].
#[derive(Debug, Default)]
#[expect(clippy::struct_excessive_bools, reason = "the fields of the PHP class")]
struct State {
    handle: Option<Handle>,
    is_seekable: bool,
    is_readable: bool,
    is_writable: bool,
}

/// `Predis\Connection\Resource\Stream`. It does not close its stream when
/// it is dropped; a socket closes when nobody has it.
#[derive(Debug)]
pub struct Stream {
    state: Mutex<State>,
}

impl From<Resource> for Stream {
    fn from(socket: Resource) -> Self {
        let state = State {
            handle: Some(Handle::Socket(socket)),
            is_seekable: false,
            is_readable: true,
            is_writable: true,
        };
        Self {
            state: Mutex::new(state),
        }
    }
}

impl Stream {
    /// `new Stream($stream)`, with a stream of PHP.
    ///
    /// # Errors
    ///
    /// An `InvalidArgumentException` for a value that is not an open
    /// stream.
    pub fn new(resource: &Value) -> Result<Self, Exception> {
        let resource = match resource {
            Value::Resource(resource) if resource.is_open() => resource.clone(),
            _ => {
                return Err(Exception::new(
                    ExceptionClass::InvalidArgument,
                    "Given stream is not a valid resource",
                ));
            }
        };
        let handle = Handle::Php(resource);
        let metadata = handle.metadata();
        let mode = metadata.get(&Key::from("mode")).map(string_of);
        let mode = mode.unwrap_or_default();
        let has = |parts: &[&str]| parts.iter().any(|part| mode.contains(part));
        let is_seekable = metadata.get(&Key::from("seekable"));
        let state = State {
            is_seekable: is_seekable.is_some_and(Value::is_truthy),
            is_readable: has(&["r", "a+", "ab+", "w+", "wb+", "x+", "xb+", "c+", "cb+"]),
            is_writable: has(&["a", "w", "r+", "rb+", "x", "c"]),
            handle: Some(handle),
        };
        Ok(Self {
            state: Mutex::new(state),
        })
    }

    /// `(string) $stream`: all of a stream that can seek, or its rest.
    ///
    /// # Errors
    ///
    /// As [`StreamInterface::contents`].
    pub fn to_php_string(&self) -> Result<Vec<u8>, Exception> {
        if self.is_seekable() {
            self.seek(0, 0)?;
        }
        self.contents()
    }

    fn handle(&self) -> Option<Handle> {
        lock(&self.state).handle.clone()
    }

    fn attached(&self) -> Result<Handle, Exception> {
        self.handle()
            .ok_or_else(|| runtime("Stream is detached", 0))
    }

    fn readable(&self) -> Result<Handle, Exception> {
        let handle = self.attached()?;
        if self.is_readable() {
            return Ok(handle);
        }
        Err(runtime("Cannot read from non-readable stream", 0))
    }

    /// Why a read or a write (`operation`) gave nothing.
    fn failure(&self, operation: &str) -> Exception {
        if self.is_at_end().unwrap_or(true) {
            let message = format!("Connection closed by peer during {operation}");
            return runtime(message, ENDED);
        }
        if !self.handle().is_some_and(|handle| handle.has_stream()) {
            return runtime("Stream resource is no longer valid", ENDED);
        }
        if self.metadata_value("timed_out").is_truthy() {
            return runtime("Stream has been timed out", TIMED_OUT);
        }
        let direction = if operation == "read" { "from" } else { "to" };
        runtime(format!("Unable to {operation} {direction} stream"), ENDED)
    }
}

/// `fgets($stream)` or `fread($stream, $length)` of a socket.
fn read_socket(resource: &Resource, length: i64) -> Option<Vec<u8>> {
    let mut guard = resource.lock();
    guard.as_mut().and_then(|socket| {
        let read = match usize::try_from(length) {
            Ok(length) => socket.some(length),
            Err(_) => socket.line(),
        };
        read.map(<[u8]>::to_vec)
    })
}

impl StreamInterface for Stream {
    fn close(&self) {
        match self.detach() {
            Some(Handle::Socket(resource)) => resource.close(),
            Some(Handle::Php(resource)) => {
                let _ = silently(|| stream::fclose(&resource).map(Some));
            }
            None => {}
        }
    }

    fn detach(&self) -> Option<Handle> {
        mem::take(&mut *lock(&self.state)).handle
    }

    fn size(&self) -> Option<i64> {
        match self.handle()? {
            Handle::Socket(_) => Some(0),
            Handle::Php(resource) => {
                let stat = silently(|| stream::fstat(&resource))?;
                stat.get(&Key::from("size")).map(ops::to_int)
            }
        }
    }

    fn tell(&self) -> Result<i64, Exception> {
        let position = match self.attached()? {
            Handle::Socket(_) => Some(0),
            Handle::Php(resource) => stream::ftell(&resource)?,
        };
        position.ok_or_else(|| runtime("Unable to determine stream position", 0))
    }

    fn is_at_end(&self) -> Result<bool, Exception> {
        Ok(match self.attached()? {
            Handle::Socket(resource) => resource.lock().as_mut().is_none_or(Socket::is_at_end),
            Handle::Php(resource) => stream::feof(&resource)?,
        })
    }

    fn is_seekable(&self) -> bool {
        lock(&self.state).is_seekable
    }

    fn seek(&self, offset: i64, whence: i64) -> Result<(), Exception> {
        let handle = self.attached()?;
        if !self.is_seekable() {
            return Err(runtime("Stream is not seekable", 0));
        }
        let moved = match handle {
            Handle::Socket(_) => -1,
            Handle::Php(resource) => stream::fseek(&resource, offset, whence)?,
        };
        if moved == -1 {
            return Err(runtime(
                format!("Unable to seek stream from offset {offset} to whence {whence}"),
                0,
            ));
        }
        Ok(())
    }

    fn is_writable(&self) -> bool {
        lock(&self.state).is_writable
    }

    fn write(&self, data: &[u8]) -> Result<usize, Exception> {
        let handle = self.attached()?;
        if !self.is_writable() {
            return Err(runtime("Cannot write to a non-writable stream", 0));
        }
        let written = match handle {
            Handle::Socket(resource) => {
                let mut guard = resource.lock();
                let written = guard.as_mut().map(|socket| socket.write(data));
                drop(guard);
                matches!(written, Some(Ok(()))).then_some(data.len())
            }
            Handle::Php(resource) => silently(|| stream::fwrite(&resource, data))
                .and_then(|written| usize::try_from(written).ok()),
        };
        written
            .filter(|written| *written > 0)
            .ok_or_else(|| self.failure("write"))
    }

    fn is_readable(&self) -> bool {
        lock(&self.state).is_readable
    }

    fn read(&self, length: i64) -> Result<Vec<u8>, Exception> {
        let handle = self.readable()?;
        if length < -1 {
            return Err(runtime("Length parameter cannot be negative", 0));
        }
        if length == 0 {
            return Ok(Vec::new());
        }
        let read = match &handle {
            Handle::Socket(resource) => read_socket(resource, length),
            Handle::Php(resource) => silently(|| {
                if length == -1 {
                    stream::fgets(resource, None)
                } else {
                    stream::fread(resource, length)
                }
            })
            .map(|read| read.as_bytes().to_vec()),
        };
        match read {
            Some(read) if !read.is_empty() => Ok(read),
            Some(read) if !self.is_at_end()? => Ok(read),
            _ => Err(self.failure("read")),
        }
    }

    fn contents(&self) -> Result<Vec<u8>, Exception> {
        Ok(match self.readable()? {
            Handle::Socket(resource) => {
                let mut contents = Vec::new();
                while let Some(read) = read_socket(&resource, 8192) {
                    contents.extend(read);
                }
                contents
            }
            Handle::Php(resource) => {
                let contents = stream::stream_get_contents(&resource, None, -1)?;
                contents.unwrap_or_default().as_bytes().to_vec()
            }
        })
    }

    fn metadata(&self) -> Option<PhpArray> {
        self.handle().map(|handle| handle.metadata())
    }

    fn has_data_to_read(&self) -> Result<bool, Exception> {
        Ok(match self.attached()? {
            Handle::Socket(resource) => resource.lock().as_mut().is_none_or(Socket::has_data),
            // A file is always ready.
            Handle::Php(_) => true,
        })
    }

    fn peer_name(&self) -> Option<String> {
        match self.handle()? {
            Handle::Socket(resource) => resource.lock().as_ref().and_then(Socket::peer_name),
            Handle::Php(_) => None,
        }
    }
}

/// `Predis\Connection\Resource\StreamFactoryInterface`.
pub trait StreamFactoryInterface: fmt::Debug + Send + Sync {
    /// `createStream($parameters)`.
    ///
    /// # Errors
    ///
    /// A `StreamInitException` when the stream cannot be opened, or an
    /// `InvalidArgumentException` for parameters that have none.
    fn create_stream(&self, parameters: &Parameters) -> Result<SharedStream, Exception>;
}

/// A factory of streams, which several connections may have.
#[expect(
    clippy::disallowed_types,
    reason = "connections share their stream factory, as PHP objects are shared"
)]
pub type SharedStreamFactory = sync::Arc<dyn StreamFactoryInterface>;

/// `Predis\Connection\Resource\StreamFactory`.
#[derive(Debug, Clone, Copy, Default)]
pub struct StreamFactory;

#[expect(
    clippy::disallowed_types,
    reason = "getResource() gives the stream that the connection reads, as PHP objects are shared"
)]
type Shared<T> = sync::Arc<T>;

impl StreamFactoryInterface for StreamFactory {
    fn create_stream(&self, parameters: &Parameters) -> Result<SharedStream, Exception> {
        let socket = match &*parameters.string("scheme").unwrap_or_default() {
            "tcp" | "redis" => tcp_stream(parameters)?,
            "unix" => unix_stream(parameters)?,
            "tls" | "rediss" => tls_stream(parameters)?,
            scheme => return Err(invalid(format!("Invalid scheme: '{scheme}'."))),
        };
        Ok(Shared::new(Stream::from(socket)))
    }
}

fn invalid(message: impl Into<String>) -> Exception {
    Exception::new(ExceptionClass::InvalidArgument, message)
}

/// The exception of `onInitializationError($stream, $parameters, $message,
/// $code)`.
fn initialization_error(parameters: &Parameters, message: &str, code: i32) -> Exception {
    Exception {
        code,
        ..Exception::new(
            ExceptionClass::StreamInit,
            format!("{message} [{parameters}]"),
        )
    }
}

/// `filter_var($parameters->persistent, FILTER_VALIDATE_BOOLEAN,
/// FILTER_NULL_ON_FAILURE)`: `None` for text that is not a boolean, the
/// name of a persistent stream.
pub(super) fn persistent(parameters: &Parameters) -> Option<bool> {
    let Some(persistent) = parameters.get("persistent") else {
        return Some(false);
    };
    let flags = Value::Int(FILTER_NULL_ON_FAILURE);
    match filter_var(persistent, FILTER_VALIDATE_BOOLEAN, &flags) {
        Ok(Value::Bool(is_persistent)) => Some(is_persistent),
        _ => None,
    }
}

fn is_on(parameters: &Parameters, name: &str) -> bool {
    parameters.get(name).is_some_and(Value::is_truthy)
}

/// `tcpStreamInitializer($parameters)`.
fn tcp_stream(parameters: &Parameters) -> Result<Resource, Exception> {
    let host = parameters.string("host").unwrap_or_default();
    let port = parameters.string("port").unwrap_or_default();
    let mut address = if net::validate_ip(host.as_bytes(), false, true) {
        format!("tcp://[{host}]:{port}")
    } else {
        format!("tcp://{host}:{port}")
    };
    let mut mode = Mode::CONNECT;
    if is_on(parameters, "async_connect") {
        mode = mode.with(Mode::ASYNC_CONNECT);
    }
    let is_persistent = persistent(parameters);
    if is_persistent != Some(false) {
        mode = mode.with(Mode::PERSISTENT);
    }
    if is_persistent.is_none() {
        let id = parameters.string("persistent").unwrap_or_default();
        address = format!("{address}/{id}");
    }
    stream_socket(parameters, &address, mode)
}

/// `unixStreamInitializer($parameters)`.
fn unix_stream(parameters: &Parameters) -> Result<Resource, Exception> {
    let Some(path) = parameters.string("path") else {
        return Err(invalid("Missing UNIX domain socket path."));
    };
    let mode = match persistent(parameters) {
        Some(false) => Mode::CONNECT,
        Some(true) => Mode::CONNECT.with(Mode::PERSISTENT),
        None => {
            return Err(invalid(
                "Persistent connection IDs are not supported when using UNIX domain sockets.",
            ));
        }
    };
    stream_socket(parameters, &format!("unix://{path}"), mode)
}

/// PHP's warning without the name of its function, on one line.
fn cleaned(warning: &str) -> String {
    let mut text = warning.trim();
    if let Some((function, rest)) = text.split_once("(): ") {
        let is_name = |name: &str| {
            !name.is_empty() && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        };
        if is_name(function) {
            text = rest;
        }
    }
    text.split_ascii_whitespace().collect::<Vec<_>>().join(" ")
}

/// `tlsStreamInitializer($parameters)`.
fn tls_stream(parameters: &Parameters) -> Result<Resource, Exception> {
    let resource = tcp_stream(parameters)?;
    let options = match parameters.get("ssl") {
        Some(Value::Array(options)) => options.clone(),
        _ => PhpArray::new(),
    };
    let host = parameters.string("host").unwrap_or_default();
    // A persistent stream may be encrypted already.
    let (encrypted, errors) = error_handler::collect(|| resource.enable_crypto(&options, &host));
    if matches!(encrypted, Ok(true)) {
        return Ok(resource);
    }
    resource.close();
    Err(match encrypted {
        Err(Refused::Thrown(thrown)) => thrown.into(),
        Err(Refused::Unsupported(message)) => Exception::new(ExceptionClass::NotSupported, message),
        _ => {
            let warning = errors
                .iter()
                .find(|error| error.level == ErrorLevel::Warning);
            let mut message = "Error while switching to encrypted communication".to_owned();
            if let Some(warning) = warning {
                message = format!("{message}: {}", cleaned(&warning.message.to_string_lossy()));
            }
            initialization_error(parameters, &message, 0)
        }
    })
}

/// `createStreamSocket($parameters, $address, $flags)`.
fn stream_socket(
    parameters: &Parameters,
    address: &str,
    mode: Mode,
) -> Result<Resource, Exception> {
    let mut address = address.to_owned();
    if is_on(parameters, "persistent")
        && is_on(parameters, "conn_uid")
        && let Some(id) = parameters.string("conn_uid")
    {
        address = format!("{address}/{id}");
    }
    let options = ClientOptions {
        timeout: parameters.get("timeout").map_or(5.0, ops::to_float),
        mode,
        nodelay: is_on(parameters, "tcp_nodelay"),
    };
    let resource = stream_socket_client(&address, options)
        .map_err(|error| initialization_error(parameters, error.message.trim(), error.code))?;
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
