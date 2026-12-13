//! Port of Predis' replies: a value, a status reply ([`Status`]) or an
//! error reply ([`Error`]).
//!
//! Upstream: predis/predis src/Response/Status.php src/Response/Error.php src/Response/ErrorInterface.php src/Response/ResponseInterface.php

use std::fmt;

use php_value::Value;

/// `Predis\Response\Status`: a status reply such as `OK`. Upstream keeps
/// one object for `OK` and one for `QUEUED` (`Status::get()`), so `===`
/// compares their payloads; here equality is the payload's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    payload: String,
}

impl Status {
    /// `new Status($payload)`.
    pub fn new(payload: impl Into<String>) -> Self {
        Self {
            payload: payload.into(),
        }
    }

    /// `Status::get($payload)`.
    pub fn get(payload: impl Into<String>) -> Self {
        Self {
            payload: payload.into(),
        }
    }

    /// `getPayload()`.
    pub fn payload(&self) -> &str {
        &self.payload
    }
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.payload)
    }
}

/// `Predis\Response\Error`: an error reply, kept as a value when the
/// client's `exceptions` option is off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    message: String,
}

impl Error {
    /// `new Error($message)`.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    /// `getMessage()`.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// `getErrorType()`: the first word of the message.
    pub fn error_type(&self) -> &str {
        self.message.split(' ').next().unwrap_or_default()
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

/// A reply as Predis gives it: a PHP value (string, integer, `null`, an
/// array, or what a command's `parseResponse()` made of it), a
/// [`Status`] object or an [`Error`] object.
#[derive(Debug, Clone, PartialEq)]
pub enum Response {
    /// A plain value.
    Value(Value),
    /// A status reply.
    Status(Status),
    /// An error reply.
    Error(Error),
}

impl Response {
    /// The reply as a PHP value; a status is its payload and an error
    /// `null`.
    pub fn to_value(&self) -> Value {
        match self {
            Self::Value(v) => v.clone(),
            Self::Status(s) => Value::from(s.payload()),
            Self::Error(_) => Value::Null,
        }
    }

    /// Whether this is the status `OK` (`Status::get('OK') === $reply`).
    pub fn is_ok(&self) -> bool {
        matches!(self, Self::Status(s) if s.payload() == "OK")
    }
}
