//! Port of Predis\Connection\AbstractAggregateConnection: what the clusters
//! and the replications do alike.
//!
//! Upstream: predis/predis src/Connection/AbstractAggregateConnection.php

use php2rs_compatibility_tools::value::{Key, PhpArray};

use crate::command::Command;
use crate::connection::AggregateConnection;
use crate::exception::{Exception, ExceptionClass};
use crate::parameters::Parameters;
use crate::php;

/// The next line of `buffer`, as the number after its first byte, and what
/// follows the line.
fn number(buffer: &[u8]) -> Option<(usize, &[u8])> {
    let end = buffer.windows(2).position(|pair| pair == b"\r\n")?;
    let (line, rest) = (buffer.get(1..end)?, buffer.get(end + 2..)?);
    let line = str::from_utf8(line).ok()?;
    Some((line.parse().ok()?, rest))
}

/// The length of the first serialized command.
fn first_length(buffer: &[u8]) -> Option<usize> {
    let (count, mut rest) = number(buffer)?;
    for _ in 0..count {
        let (length, data) = number(rest)?;
        rest = data.get(length.checked_add(2)?..)?;
    }
    Some(buffer.len() - rest.len())
}

/// `write($buffer)`: each command to the node for it.
///
/// A text that is not one of serialized commands is the
/// `UnexpectedValueException` of `Command::deserializeCommand()`.
pub(super) fn write(
    connection: &(impl AggregateConnection + ?Sized),
    buffer: &[u8],
) -> Result<(), Exception> {
    let mut rest = buffer;
    while !rest.is_empty() {
        let length = first_length(rest).unwrap_or(rest.len());
        let (serialized, others) = rest.split_at(length);
        let command = Command::deserialize_command(serialized)?;
        let node = connection.connection_by_command(&command)?;
        node.write(serialized)?;
        rest = others;
    }
    Ok(())
}

/// `getInheritedNodeParameters($parameters, $exclude)`: what a node that
/// the server names takes from the one that named it.
pub(super) fn inherited(parameters: &Parameters, exclude: &[&str]) -> PhpArray {
    let mut inherited = parameters.to_array().clone();
    let retry = parameters.is_retry_disabled().then_some("retry");
    let excluded = ["host", "port", "path", "alias"].into_iter();
    for name in excluded.chain(exclude.iter().copied()).chain(retry) {
        inherited.remove(&Key::from(name));
    }
    if php::is(&php::named(&inherited, "scheme"), "unix") {
        inherited.remove(&Key::from("scheme"));
    }
    inherited
}

/// `$this->getParameters()`, to call a method of them.
pub(crate) fn required(parameters: Option<Parameters>) -> Result<Parameters, Exception> {
    parameters.ok_or_else(|| {
        let message = "Call to a member function isDisabledRetry() on null";
        Exception::new(ExceptionClass::Error, message)
    })
}
