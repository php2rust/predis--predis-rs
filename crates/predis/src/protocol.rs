//! Port of Predis' protocol interfaces, and the limits of a reply.
//!
//! Upstream: predis/predis src/Protocol/ProtocolProcessorInterface.php src/Protocol/RequestSerializerInterface.php src/Protocol/ResponseReaderInterface.php

pub mod parser;
pub mod text;

use std::cell::Cell;
use std::{fmt, sync};

use php2rs_compatibility_tools::value::compare::loose_equals;
use php2rs_compatibility_tools::value::{PhpString, Value, ops};

use crate::command::Command;
use crate::connection::CompositeConnection;
use crate::exception::{Exception, ExceptionClass};
use crate::response::Response;

/// The longest bulk reply: 512 MB, what Redis allows a value to be
/// (`proto-max-bulk-len`).
pub const MAX_BULK: usize = 512 * 1024 * 1024;
/// The most elements of one array: `2^32 - 1`, as many as a Redis list has.
pub const MAX_COUNT: usize = 0xffff_ffff;
/// How deep arrays may be in one another.
pub const MAX_DEPTH: usize = 128;

pub(crate) const TOO_DEEP: &str = "Arrays are nested too deeply in the response";

/// A protocol, shared by its connection and whoever sets it up.
#[expect(
    clippy::disallowed_types,
    reason = "the owner of a connection sets its protocol up (useIterableMultibulk()), as PHP objects are shared"
)]
pub type SharedProtocol = sync::Arc<dyn ProtocolProcessor>;

/// `Predis\Protocol\ProtocolProcessorInterface`.
pub trait ProtocolProcessor: fmt::Debug + Send + Sync {
    /// `write($connection, $command)`.
    ///
    /// # Errors
    ///
    /// A `ConnectionException` when the connection fails.
    fn write(
        &self,
        connection: &dyn CompositeConnection,
        command: &Command,
    ) -> Result<(), Exception>;

    /// `read($connection)`.
    ///
    /// # Errors
    ///
    /// A `ConnectionException` when the connection fails, or the
    /// `ProtocolException` of a reply that is not one.
    fn read(&self, connection: &dyn CompositeConnection) -> Result<Response, Exception>;

    /// `getResponseReader()`, of a protocol that has one.
    fn response_reader(&self) -> Option<&dyn ResponseReader> {
        None
    }
}

/// `Predis\Protocol\RequestSerializerInterface`.
pub trait RequestSerializer: fmt::Debug + Send + Sync {
    /// `serialize($command)`.
    fn serialize(&self, command: &Command) -> Vec<u8>;
}

/// `Predis\Protocol\ResponseReaderInterface`.
pub trait ResponseReader: fmt::Debug + Send + Sync {
    /// `read($connection)`.
    ///
    /// # Errors
    ///
    /// As [`ProtocolProcessor::read`].
    fn read(&self, connection: &dyn CompositeConnection) -> Result<Response, Exception>;

    /// `getHandler($prefix)`, of a reader that has handlers.
    fn handler(&self, prefix: u8) -> Option<&dyn text::handler::ResponseHandler> {
        let _ = prefix;
        None
    }
}

/// `CommunicationException::handle(new ProtocolException($connection,
/// "$message [{$connection->getParameters()}]"))`.
pub(crate) fn protocol_error(connection: &dyn CompositeConnection, message: &str) -> Exception {
    let message = format!("{message} [{}]", connection.parameters());
    Exception::communication(ExceptionClass::Protocol, connection, message, 0).handle()
}

/// `(int) $payload` when `"$length" === $payload`.
fn length(payload: &[u8]) -> Option<i64> {
    let text = str::from_utf8(payload).ok()?;
    let length: i64 = text.parse().ok()?;
    let digits = text.strip_prefix('-').unwrap_or(text);
    // Not `+1`, `01` or `-0`, which parse() reads too.
    let is_canonical = if length == 0 {
        text == "0"
    } else {
        digits.starts_with(|first: char| ('1'..='9').contains(&first))
    };
    is_canonical.then_some(length)
}

/// The length of a bulk reply, `None` for a null one, or the message of the
/// `ProtocolException`.
pub(crate) fn bulk_length(payload: &[u8]) -> Result<Option<usize>, String> {
    let text = String::from_utf8_lossy(payload);
    match length(payload) {
        None => Err(format!(
            "Cannot parse '{text}' as a valid length for a bulk response"
        )),
        Some(-1) => Ok(None),
        Some(length) => match usize::try_from(length) {
            Ok(length) if length <= MAX_BULK => Ok(Some(length)),
            _ => Err(format!(
                "Value '{text}' is not a valid length for a bulk response"
            )),
        },
    }
}

/// The number of elements of an array, `None` for a null one, or the
/// message of the `ProtocolException`.
pub(crate) fn multi_bulk_length(payload: &[u8]) -> Result<Option<usize>, String> {
    let text = String::from_utf8_lossy(payload);
    match length(payload) {
        None => Err(format!(
            "Cannot parse '{text}' as a valid length of a multi-bulk response"
        )),
        Some(-1) => Ok(None),
        Some(length) => match usize::try_from(length) {
            Ok(length) if length <= MAX_COUNT => Ok(Some(length)),
            _ => Err(format!(
                "Value '{text}' is not a valid length of a multi-bulk response"
            )),
        },
    }
}

/// `$integer == $payload ? $integer : $payload`: a number that PHP's
/// integers do not hold stays text.
pub(crate) fn integer(payload: &[u8]) -> Value {
    if let Some(integer) = length(payload) {
        return Value::Int(integer);
    }
    let payload = Value::String(PhpString::from(payload.to_vec()));
    let integer = Value::Int(ops::to_int(&payload));
    if loose_equals(&integer, &payload) {
        integer
    } else {
        payload
    }
}

thread_local! {
    static DEPTH: Cell<usize> = const { Cell::new(0) };
}

/// One array that is being read; the arrays in it are read meanwhile.
pub(crate) struct Nesting(());

impl Nesting {
    /// `None` when the arrays are [`MAX_DEPTH`] deep already.
    pub(crate) fn enter() -> Option<Self> {
        let depth = DEPTH.get();
        (depth < MAX_DEPTH).then(|| {
            DEPTH.set(depth + 1);
            Self(())
        })
    }
}

impl Drop for Nesting {
    fn drop(&mut self) {
        DEPTH.set(DEPTH.get().saturating_sub(1));
    }
}
