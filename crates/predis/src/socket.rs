//! PHP's `stream_socket_client()` as Predis calls it: TCP, Unix sockets and
//! TLS.
//!
//! A [`Resource`] is the handle that PHP gives: its copies are the same
//! stream, and it is closed for all of them. The persistent ones stay open
//! for the process, by address, as PHP keeps them, and each has one user at
//! a time.
//!
//! The module is to move to `php2rs-compatibility-tools` with the sockets of
//! the HTTP stream port; it has nothing of Redis.
//!
//! Upstream: none

mod encrypted_key;
mod subject_hash;
mod tls;

use std::collections::HashMap;
use std::fmt;
use std::io::{self, ErrorKind, Read as _, Write as _};
use std::mem::MaybeUninit;
use std::net::{SocketAddr, ToSocketAddrs as _};
use std::sync::{self, LazyLock, Mutex, MutexGuard};
use std::thread::{self, ThreadId};
use std::time::{Duration, Instant};

use php2rs_compatibility_tools::value::PhpArray;
use socket2::{Domain, Protocol, SockAddr, SockRef, Socket as RawSocket, Type};

pub use self::tls::Refused;
use self::tls::TlsStream;
use crate::php::lock;

/// The bytes asked of the socket at once.
const CHUNK: usize = 8192;

/// The ini setting `default_socket_timeout`, which a stream has until
/// `stream_set_timeout()`.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_mins(1);

/// The shortest time that a socket can be told to wait.
const SHORTEST: Duration = Duration::from_micros(1);

/// `$errno` and `$errstr` of a connection that failed.
#[derive(Debug)]
pub struct ConnectError {
    pub code: i32,
    pub message: String,
}

impl ConnectError {
    fn new(code: i32, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl From<io::Error> for ConnectError {
    fn from(error: io::Error) -> Self {
        if error.kind() == ErrorKind::TimedOut && error.raw_os_error().is_none() {
            return Self::new(110, "Connection timed out");
        }
        Self::new(
            error.raw_os_error().unwrap_or_default(),
            system_text(&error),
        )
    }
}

/// The system's text for an error, without Rust's `(os error 111)`.
fn system_text(error: &io::Error) -> String {
    let text = error.to_string();
    match text.split_once(" (os error") {
        Some((text, _)) => text.to_owned(),
        None => text,
    }
}

/// How `stream_socket_client()` connects.
#[derive(Debug, Clone, Copy)]
pub struct ClientOptions {
    /// `$timeout`, in seconds; a negative one waits without limit.
    pub timeout: f64,
    /// `$flags`.
    pub mode: Mode,
    /// The context option `socket.tcp_nodelay`.
    pub nodelay: bool,
}

/// `$flags` of `stream_socket_client()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mode(u8);

impl Mode {
    /// `STREAM_CLIENT_PERSISTENT`.
    pub const PERSISTENT: Self = Self(1);
    /// `STREAM_CLIENT_ASYNC_CONNECT`.
    pub const ASYNC_CONNECT: Self = Self(2);
    /// `STREAM_CLIENT_CONNECT`.
    pub const CONNECT: Self = Self(4);

    /// `$this | $other`.
    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    const fn has(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

#[derive(Debug)]
enum Link {
    /// A TCP or a Unix socket.
    Plain(RawSocket),
    Tls(Box<TlsStream>),
}

impl Link {
    fn socket(&self) -> SockRef<'_> {
        match self {
            Self::Plain(socket) => SockRef::from(socket),
            Self::Tls(tls) => SockRef::from(&tls.sock),
        }
    }

    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Plain(socket) => socket.read(buffer),
            Self::Tls(tls) => tls.read(buffer),
        }
    }

    fn write_all(&mut self, data: &[u8]) -> io::Result<()> {
        match self {
            Self::Plain(socket) => socket.write_all(data),
            Self::Tls(tls) => {
                tls.write_all(data)?;
                tls.flush()
            }
        }
    }
}

/// An open stream, with what it has read and not given yet.
#[derive(Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "what stream_get_meta_data() tells"
)]
pub struct Socket {
    link: Link,
    buffer: Vec<u8>,
    /// Where the unread bytes of `buffer` start.
    start: usize,
    /// Whether a read has found the end, or an error.
    is_ended: bool,
    /// Whether the last read waited for too long (`timed_out` of
    /// `stream_get_meta_data()`).
    is_timed_out: bool,
}

/// What is there without waiting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ready {
    Data,
    Nothing,
    End,
}

impl Socket {
    fn new(socket: RawSocket) -> io::Result<Self> {
        socket.set_read_timeout(Some(DEFAULT_TIMEOUT))?;
        Ok(Self {
            link: Link::Plain(socket),
            buffer: Vec::new(),
            start: 0,
            is_ended: false,
            is_timed_out: false,
        })
    }

    /// `stream_set_timeout()`: how long a read waits; `None` for no limit.
    pub fn set_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        let timeout = timeout.map(|timeout| timeout.max(SHORTEST));
        self.link.socket().set_read_timeout(timeout)
    }

    /// The bytes that are read and not given yet.
    fn unread(&self) -> &[u8] {
        &self.buffer[self.start..]
    }

    /// The number of bytes that are read and not given yet
    /// (`unread_bytes` of `stream_get_meta_data()`).
    pub const fn unread_count(&self) -> usize {
        self.buffer.len() - self.start
    }

    /// Whether the last read waited for too long.
    pub const fn is_timed_out(&self) -> bool {
        self.is_timed_out
    }

    /// Whether the stream is encrypted.
    pub const fn is_encrypted(&self) -> bool {
        matches!(self.link, Link::Tls(_))
    }

    /// Whether the address is that of a Unix socket.
    pub fn is_unix(&self) -> bool {
        let address = self.link.socket().local_addr();
        address.is_ok_and(|address| address.is_unix())
    }

    /// `stream_socket_get_name($stream, true)`: the address of the other
    /// side.
    pub fn peer_name(&self) -> Option<String> {
        let address = self.link.socket().peer_addr().ok()?;
        if let Some(address) = address.as_socket() {
            return Some(address.to_string());
        }
        let path = address.as_pathname()?;
        Some(path.to_string_lossy().into_owned())
    }

    /// `feof($stream)`: whether a read found the end, or the other side has
    /// closed the connection already.
    pub fn is_at_end(&mut self) -> bool {
        if self.unread_count() > 0 {
            return false;
        }
        self.is_ended = self.is_ended || self.ready() == Ready::End;
        self.is_ended
    }

    /// `stream_select()` of this stream to read, without waiting: the end
    /// is something to read too.
    pub fn has_data(&mut self) -> bool {
        self.unread_count() > 0 || self.is_ended || self.ready() != Ready::Nothing
    }

    /// Reads what there is, up to [`CHUNK`] bytes; `false` at the end, after
    /// the timeout or on an error.
    fn fill(&mut self) -> bool {
        if self.start == self.buffer.len() {
            self.buffer.clear();
            self.start = 0;
        }
        let length = self.buffer.len();
        self.buffer.resize(length + CHUNK, 0);
        let result = loop {
            match self.link.read(&mut self.buffer[length..]) {
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                result => break result,
            }
        };
        self.is_timed_out = result.as_ref().is_err_and(|error| {
            // Which one it is depends on the system.
            matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
        });
        let count = result.unwrap_or(0);
        self.is_ended = count == 0 && !self.is_timed_out;
        self.buffer.truncate(length + count);
        count > 0
    }

    fn take(&mut self, count: usize) -> &[u8] {
        let start = self.start;
        self.start += count;
        &self.buffer[start..self.start]
    }

    /// `fgets($stream)`: a line with its end, or the rest of the stream;
    /// `None` without any byte.
    pub fn line(&mut self) -> Option<&[u8]> {
        let mut searched = 0;
        loop {
            let found = self.unread()[searched..].iter().position(|b| *b == b'\n');
            if let Some(at) = found {
                return Some(self.take(searched + at + 1));
            }
            searched = self.unread().len();
            if !self.fill() {
                let rest = self.unread().len();
                return (rest > 0).then(|| self.take(rest));
            }
        }
    }

    /// `fread($stream, $length)` until there are `length` bytes; `None` when
    /// the stream ends before. The memory grows with what arrives.
    pub fn exactly(&mut self, length: usize) -> Option<Vec<u8>> {
        let mut data = Vec::with_capacity(length.min(CHUNK));
        while data.len() < length {
            if self.unread().is_empty() && !self.fill() {
                return None;
            }
            let count = self.unread().len().min(length - data.len());
            data.extend_from_slice(self.take(count));
        }
        Some(data)
    }

    /// `fread($stream, $length)`: what there is, up to `length` bytes;
    /// `None` without any byte.
    pub fn some(&mut self, length: usize) -> Option<&[u8]> {
        if self.unread_count() == 0 && !self.fill() {
            return None;
        }
        let count = self.unread_count().min(length);
        Some(self.take(count))
    }

    /// `fwrite($stream, $data)` of all of `data`.
    pub fn write(&mut self, data: &[u8]) -> io::Result<()> {
        self.link.write_all(data)
    }

    /// What the system has for the stream, without waiting.
    fn ready(&mut self) -> Ready {
        if let Link::Tls(tls) = &mut self.link
            && let Ok(state) = tls.conn.process_new_packets()
            && state.plaintext_bytes_to_read() > 0
        {
            return Ready::Data;
        }
        match peek(&self.link.socket()) {
            Ok(0) => Ready::End,
            Ok(_) => Ready::Data,
            Err(error) if error.kind() == ErrorKind::WouldBlock => Ready::Nothing,
            Err(_) => Ready::End,
        }
    }
}

/// Looks for a byte without waiting or taking it.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn peek(socket: &SockRef<'_>) -> io::Result<usize> {
    const MSG_PEEK: i32 = 0x02;
    const MSG_DONTWAIT: i32 = 0x40;
    socket.recv_with_flags(&mut [MaybeUninit::uninit()], MSG_PEEK | MSG_DONTWAIT)
}

/// Looks for a byte without waiting or taking it.
#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn peek(socket: &SockRef<'_>) -> io::Result<usize> {
    socket.set_nonblocking(true)?;
    let found = socket.peek(&mut [MaybeUninit::uninit()]);
    socket.set_nonblocking(false)?;
    found
}

/// A stream as the copies of a PHP resource share it.
#[derive(Debug)]
struct Stream {
    /// `None` once it is closed.
    socket: Mutex<Option<Socket>>,
    /// The name of a persistent stream.
    name: Option<String>,
    nodelay: bool,
}

#[expect(
    clippy::disallowed_types,
    reason = "a PHP resource is a handle: every copy of the value refers to the same stream"
)]
type Shared<T> = sync::Arc<T>;

/// A stream resource; its clones are the same stream.
#[derive(Clone)]
pub struct Resource(Shared<Stream>);

impl fmt::Debug for Resource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.resource_type())
    }
}

/// Resources are equal when they are the same one.
impl PartialEq for Resource {
    fn eq(&self, other: &Self) -> bool {
        Shared::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Resource {}

/// A persistent stream, and the thread that got it last.
struct Persistent {
    owner: ThreadId,
    stream: Resource,
}

/// The persistent streams by name. A PHP process serves one request at a
/// time, so a persistent stream has one user. A Rust server runs requests
/// at the same time, each on a thread: a stream goes to another thread only
/// when nothing else uses it, or one request would read the replies of
/// another one.
static PERSISTENT: LazyLock<Mutex<HashMap<String, Vec<Persistent>>>> =
    LazyLock::new(Mutex::default);

/// The persistent stream of this name that this thread has, or else one
/// that nobody uses.
fn known_stream(name: &str) -> Option<Resource> {
    lock(&PERSISTENT).get_mut(name).and_then(|streams| {
        let this = thread::current().id();
        let is_free = |known: &Persistent| Shared::strong_count(&known.stream.0) == 1;
        let index = streams
            .iter()
            .position(|known| known.owner == this)
            .or_else(|| streams.iter().position(is_free))?;
        streams[index].owner = this;
        Some(streams[index].stream.clone())
    })
}

impl Resource {
    fn new(socket: Socket, name: Option<String>, nodelay: bool) -> Self {
        Self(Shared::new(Stream {
            socket: Mutex::new(Some(socket)),
            name,
            nodelay,
        }))
    }

    /// The stream, locked for this thread; `None` inside when it is closed.
    pub fn lock(&self) -> MutexGuard<'_, Option<Socket>> {
        lock(&self.0.socket)
    }

    /// `is_resource($stream)`.
    pub fn is_open(&self) -> bool {
        self.lock().is_some()
    }

    /// `get_resource_type($stream)`.
    pub fn resource_type(&self) -> &'static str {
        match (self.is_open(), &self.0.name) {
            (false, _) => "Unknown",
            (true, Some(_)) => "persistent stream",
            (true, None) => "stream",
        }
    }

    /// `stream_context_get_options($stream)['socket']['tcp_nodelay']`.
    pub fn nodelay(&self) -> bool {
        self.0.nodelay
    }

    /// `fclose($stream)`, for every copy; a persistent stream is not given
    /// again.
    pub fn close(&self) {
        if let Some(name) = &self.0.name
            && let Some(streams) = lock(&PERSISTENT).get_mut(name)
        {
            streams.retain(|known| known.stream != *self);
        }
        *self.lock() = None;
    }

    /// `stream_socket_enable_crypto($stream, true, $type)` with the context
    /// options `ssl`; `host` is the peer's name without `peer_name`.
    /// `false`, after PHP's warning, when the handshake fails or the
    /// certificate is refused.
    ///
    /// # Errors
    ///
    /// What an error handler throws for the warning, or the option that
    /// rustls has no counterpart for.
    pub fn enable_crypto(&self, options: &PhpArray, host: &str) -> Result<bool, Refused> {
        let socket = match self.lock().as_ref().map(|socket| &socket.link) {
            None => return Ok(false),
            Some(Link::Tls(_)) => return Ok(true),
            Some(Link::Plain(socket)) => socket.try_clone(),
        };
        let Ok(socket) = socket else {
            return Ok(false);
        };
        // The stream is not locked here: an error handler may use it.
        let tls = match tls::connect(socket.into(), options, host) {
            Ok(tls) => tls,
            Err(Refused::Failed) => return Ok(false),
            Err(refused) => return Err(refused),
        };
        let mut stream = self.lock();
        let Some(socket) = stream.as_mut() else {
            return Ok(false);
        };
        socket.link = Link::Tls(Box::new(tls));
        drop(stream);
        Ok(true)
    }
}

/// `stream_socket_client($address, $errno, $errstr, $timeout, $flags,
/// $context)`.
pub fn stream_socket_client(
    address: &str,
    options: ClientOptions,
) -> Result<Resource, ConnectError> {
    let is_persistent = options.mode.has(Mode::PERSISTENT);
    if !is_persistent {
        let socket = open(address, options)?;
        return Ok(Resource::new(socket, None, options.nodelay));
    }
    if let Some(stream) = known_stream(address) {
        let is_at_end = stream.lock().as_mut().is_none_or(Socket::is_at_end);
        if !is_at_end {
            return Ok(stream);
        }
        stream.close();
    }
    let socket = open(address, options)?;
    let stream = Resource::new(socket, Some(address.to_owned()), options.nodelay);
    lock(&PERSISTENT)
        .entry(address.to_owned())
        .or_default()
        .push(Persistent {
            owner: thread::current().id(),
            stream: stream.clone(),
        });
    Ok(stream)
}

fn open(address: &str, options: ClientOptions) -> Result<Socket, ConnectError> {
    let socket = match address.split_once("://") {
        Some(("unix", path)) => open_unix(path)?,
        Some((_, address)) => open_tcp(address, options)?,
        None => open_tcp(address, options)?,
    };
    Ok(Socket::new(socket)?)
}

fn open_unix(path: &str) -> io::Result<RawSocket> {
    let socket = RawSocket::new(Domain::UNIX, Type::STREAM, None)?;
    socket.connect(&SockAddr::unix(path)?)?;
    Ok(socket)
}

/// The host and the port of `host:port/name`; an IPv6 address is in
/// brackets.
fn host_and_port(address: &str) -> Option<(&str, u16)> {
    let (host, port) = if let Some(rest) = address.strip_prefix('[') {
        let (host, rest) = rest.split_once(']')?;
        (host, rest.strip_prefix(':')?)
    } else {
        let address = address.split('/').next()?;
        address.rsplit_once(':')?
    };
    let digits = port.bytes().take_while(u8::is_ascii_digit).count();
    Some((host, port[..digits].parse().ok()?))
}

fn open_tcp(address: &str, options: ClientOptions) -> Result<RawSocket, ConnectError> {
    let Some((host, port)) = host_and_port(address) else {
        return Err(ConnectError::new(
            0,
            format!("Failed to parse address \"{address}\""),
        ));
    };
    let addresses = (host, port).to_socket_addrs().map_err(|error| {
        let text = system_text(&error);
        // std puts its own words before those of getaddrinfo().
        let text = text.split_once(": ").map_or(&*text, |(_, text)| text);
        ConnectError::new(
            0,
            format!("php_network_getaddresses: getaddrinfo for {host} failed: {text}"),
        )
    })?;
    let timeout = Duration::try_from_secs_f64(options.timeout).ok();
    let deadline = timeout.and_then(|timeout| Instant::now().checked_add(timeout));
    let mut failed = ConnectError::new(0, "");
    for address in addresses {
        let left = deadline.map(|end| end.saturating_duration_since(Instant::now()));
        match connect(address, left, options) {
            Ok(socket) => return Ok(socket),
            Err(error) => failed = error.into(),
        }
    }
    Err(failed)
}

fn connect(
    address: SocketAddr,
    left: Option<Duration>,
    options: ClientOptions,
) -> io::Result<RawSocket> {
    let socket = RawSocket::new(
        Domain::for_address(address),
        Type::STREAM,
        Some(Protocol::TCP),
    )?;
    if options.nodelay {
        socket.set_tcp_nodelay(true)?;
    }
    let address = address.into();
    if options.mode.has(Mode::ASYNC_CONNECT) {
        // The first write waits for the connection, and has its error.
        socket.set_nonblocking(true)?;
        match socket.connect(&address) {
            Err(error) if !is_in_progress(&error) => return Err(error),
            _ => {}
        }
        socket.set_nonblocking(false)?;
        return Ok(socket);
    }
    match left {
        None => socket.connect(&address)?,
        Some(left) => {
            socket.connect_timeout(&address, left.max(Duration::from_millis(1)))?;
        }
    }
    Ok(socket)
}

/// The `errno` of a connection that is not made yet; Windows says
/// `WSAEWOULDBLOCK`, which is [`ErrorKind::WouldBlock`].
#[cfg(any(target_os = "linux", target_os = "android"))]
const EINPROGRESS: Option<i32> = Some(115);
#[cfg(any(
    target_vendor = "apple",
    target_os = "freebsd",
    target_os = "openbsd",
    target_os = "netbsd"
))]
const EINPROGRESS: Option<i32> = Some(36);
#[cfg(not(any(
    target_os = "linux",
    target_os = "android",
    target_vendor = "apple",
    target_os = "freebsd",
    target_os = "openbsd",
    target_os = "netbsd"
)))]
const EINPROGRESS: Option<i32> = None;

fn is_in_progress(error: &io::Error) -> bool {
    // ErrorKind::InProgress is unstable.
    EINPROGRESS.is_some_and(|code| error.raw_os_error() == Some(code))
        || error.kind() == ErrorKind::WouldBlock
}

/// Ends TLS with its closing message, as `fclose()` does; it may not arrive
/// any more.
impl Drop for Socket {
    fn drop(&mut self) {
        if let Link::Tls(tls) = &mut self.link {
            tls.conn.send_close_notify();
            let _ = tls.flush();
        }
    }
}
