//! Port of `Predis\Monitor\Consumer`: the commands that the server is
//! sent, read after `MONITOR`.
//!
//! The consumer is PHP's `Iterator` (`current()` reads the next event) and
//! a Rust iterator. Dropping it closes the connection, as PHP's
//! `__destruct()` does.
//!
//! Upstream: predis/predis src/Monitor/Consumer.php

use std::fmt;

use php2rs_compatibility_tools::value::{Value, ops};

use crate::client::ClientInterface;
use crate::exception::{Exception, ExceptionClass};
use crate::parameters::string_of;
use crate::response::Response;

/// An event of the consumer: PHP's object with these properties.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    /// `timestamp`.
    pub timestamp: f64,
    /// `database`.
    pub database: i64,
    /// `client`: the address of the client that sent the command, from
    /// Redis 2.6; `None` before.
    pub client: Option<String>,
    /// `command`, without its quotes.
    pub command: String,
    /// `arguments`, as the server wrote them; `None` without any.
    pub arguments: Option<String>,
}

/// `Predis\Monitor\Consumer`.
#[expect(clippy::struct_excessive_bools, reason = "the fields of the PHP class")]
pub struct Consumer<'c, C: ClientInterface + ?Sized> {
    client: &'c C,
    valid: bool,
    position: Option<i64>,
    started: bool,
}

impl<C: ClientInterface + ?Sized> fmt::Debug for Consumer<'_, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Consumer")
            .field("valid", &self.valid)
            .field("position", &self.position)
            .finish_non_exhaustive()
    }
}

impl<'c, C: ClientInterface + ?Sized> Consumer<'c, C> {
    /// `new Consumer($client)`: sends `MONITOR`.
    ///
    /// # Errors
    ///
    /// A `NotSupportedException` over a cluster or without `MONITOR`, or
    /// what the command throws.
    pub fn new(client: &'c C) -> Result<Self, Exception> {
        if client.connection().is_cluster() {
            return Err(Exception::new(
                ExceptionClass::NotSupported,
                "Cannot initialize a monitor consumer over cluster connections.",
            ));
        }
        if !client.command_factory()?.supports(&["MONITOR"]) {
            return Err(Exception::new(
                ExceptionClass::NotSupported,
                "'MONITOR' is not supported by the current command factory.",
            ));
        }
        let mut consumer = Self {
            client,
            valid: false,
            position: None,
            started: false,
        };
        consumer.start()?;
        Ok(consumer)
    }

    fn start(&mut self) -> Result<(), Exception> {
        let command = self.client.create_command("MONITOR", Vec::new())?;
        self.client.execute_command(&command)?;
        self.valid = true;
        Ok(())
    }

    /// `stop()`: closes the connection.
    pub fn stop(&mut self) {
        self.client.disconnect();
        self.valid = false;
    }

    /// `rewind()`: nothing.
    #[expect(clippy::unused_self, reason = "a method of the iterator in PHP")]
    pub const fn rewind(&self) {}

    /// `current()`: the next event, read from the connection.
    ///
    /// # Errors
    ///
    /// What reading throws.
    pub fn current(&self) -> Result<Event, Exception> {
        let connection = self.client.connection();
        let Some(node) = connection.as_node() else {
            let class = connection.class();
            return Err(Exception::new(
                ExceptionClass::Error,
                format!("Call to undefined method {class}::read()"),
            ));
        };
        let event = match node.read()? {
            Response::Status(status) => status.payload().to_owned(),
            Response::Error(error) => error.message().to_owned(),
            Response::Value(value) => string_of(&value),
        };
        Ok(parse(&event))
    }

    /// `key()`: `None` (PHP's `null`) before the first `next()`.
    pub const fn key(&self) -> Option<i64> {
        self.position
    }

    /// `next()`.
    pub fn advance(&mut self) {
        self.position = Some(self.position.map_or(1, |position| position + 1));
    }

    /// `valid()`: until the consumer is stopped.
    pub const fn valid(&self) -> bool {
        self.valid
    }
}

/// `foreach ($consumer as $event)`.
impl<C: ClientInterface + ?Sized> Iterator for Consumer<'_, C> {
    type Item = Result<Event, Exception>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.started {
            self.advance();
        }
        self.started = true;
        if !self.valid() {
            return None;
        }
        Some(self.current())
    }
}

/// `__destruct()`: the connection is closed.
impl<C: ClientInterface + ?Sized> Drop for Consumer<'_, C> {
    fn drop(&mut self) {
        self.stop();
    }
}

/// `getValue()` of a line: the database and the client, from
/// ` (db N) ` (Redis 2.4) or ` [N address] ` (Redis 2.6), are replaced by
/// a space; the rest is the timestamp, the command and its arguments.
pub fn parse(event: &str) -> Event {
    let mut database = 0;
    let mut client = None;
    let mut event = event.to_owned();
    if let Some(found) = find_database(&event) {
        database = found.database;
        client = found.client;
        event.replace_range(found.start..found.end, " ");
    }
    let mut parts = event.splitn(3, ' ');
    let timestamp = parts.next().unwrap_or_default();
    let command = parts.next().unwrap_or_default();
    let arguments = parts.next().map(str::to_owned);
    Event {
        timestamp: ops::to_float(&Value::from(timestamp)),
        database,
        client,
        command: substr_quoted(command),
        arguments,
    }
}

/// `substr($command, 1, -1)`.
fn substr_quoted(command: &str) -> String {
    let bytes = command.as_bytes();
    if bytes.len() < 2 {
        return String::new();
    }
    String::from_utf8_lossy(&bytes[1..bytes.len() - 1]).into_owned()
}

/// The first match of `/ \(db (\d+)\) | \[(\d+) (.*?)\] /`.
struct Found {
    start: usize,
    end: usize,
    database: i64,
    client: Option<String>,
}

fn find_database(event: &str) -> Option<Found> {
    let digits = |text: &str| text.bytes().take_while(u8::is_ascii_digit).count();
    let number = |text: &str| ops::to_int(&Value::from(text));
    for (start, _) in event.match_indices(' ') {
        let rest = &event[start..];
        if let Some(after) = rest.strip_prefix(" (db ") {
            let count = digits(after);
            if count > 0 && after[count..].starts_with(") ") {
                return Some(Found {
                    start,
                    end: start + " (db ".len() + count + ") ".len(),
                    database: number(&after[..count]),
                    client: None,
                });
            }
        }
        if let Some(after) = rest.strip_prefix(" [") {
            let count = digits(after);
            if count > 0 && after[count..].starts_with(' ') {
                let tail = &after[count + 1..];
                if let Some(end) = tail.find("] ")
                    && !tail[..end].contains('\n')
                {
                    return Some(Found {
                        start,
                        end: start + " [".len() + count + 1 + end + "] ".len(),
                        database: number(&after[..count]),
                        client: Some(tail[..end].to_owned()),
                    });
                }
            }
        }
    }
    None
}
