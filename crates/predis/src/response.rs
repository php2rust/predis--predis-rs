//! Port of Predis' replies: a value, a status reply ([`Status`]) or an
//! error reply ([`Error`]).
//!
//! Upstream: predis/predis src/Response/Status.php src/Response/Error.php src/Response/ErrorInterface.php src/Response/ResponseInterface.php

pub mod iterator;

use std::fmt;

use php2rs_compatibility_tools::value::{PhpArray, PhpObject, PhpString, Thrown, Value};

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

/// `Status` as an object inside a value, such as a reply that
/// `Command::parseResponse()` is given.
impl PhpObject for Status {
    fn class(&self) -> &'static str {
        "Predis\\Response\\Status"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn to_php_string(&self) -> Option<PhpString> {
        Some(PhpString::from(self.payload()))
    }

    fn instance_of(&self, class: &str) -> bool {
        class.eq_ignore_ascii_case("Predis\\Response\\ResponseInterface")
            || class.eq_ignore_ascii_case("Stringable")
    }

    fn methods(&self) -> Vec<String> {
        ["__construct", "__toString", "getPayload", "get"]
            .map(str::to_owned)
            .to_vec()
    }

    fn call_method(&self, name: &str, _arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        ["getPayload", "__toString"]
            .iter()
            .any(|method| name.eq_ignore_ascii_case(method))
            .then(|| Ok(Value::from(self.payload())))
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

/// `Error` as an object inside a value, such as the reply of a command that
/// failed in a transaction.
impl PhpObject for Error {
    fn class(&self) -> &'static str {
        "Predis\\Response\\Error"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn to_php_string(&self) -> Option<PhpString> {
        Some(PhpString::from(self.message()))
    }

    fn instance_of(&self, class: &str) -> bool {
        [
            "Predis\\Response\\ErrorInterface",
            "Predis\\Response\\ResponseInterface",
            "Stringable",
        ]
        .iter()
        .any(|parent| class.eq_ignore_ascii_case(parent))
    }

    fn methods(&self) -> Vec<String> {
        ["__construct", "getMessage", "getErrorType", "__toString"]
            .map(str::to_owned)
            .to_vec()
    }

    fn call_method(&self, name: &str, _arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        if name.eq_ignore_ascii_case("getErrorType") {
            return Some(Ok(Value::from(self.error_type())));
        }
        ["getMessage", "__toString"]
            .iter()
            .any(|method| name.eq_ignore_ascii_case(method))
            .then(|| Ok(Value::from(self.message())))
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

    /// The reply as PHP has it: a status or an error is its object.
    pub fn into_value(self) -> Value {
        match self {
            Self::Value(v) => v,
            Self::Status(s) => Value::new_object(s),
            Self::Error(e) => Value::new_object(e),
        }
    }

    /// A value as a reply: a status or an error object is that reply.
    pub fn from_value(value: Value) -> Self {
        if let Value::Object(object) = &value {
            if let Some(status) = object.downcast_ref::<Status>() {
                return Self::Status(status.clone());
            }
            if let Some(error) = object.downcast_ref::<Error>() {
                return Self::Error(error.clone());
            }
        }
        Self::Value(value)
    }

    /// `$reply instanceof ResponseInterface`: a status, an error, or an
    /// object such as an iterator over a reply, which Predis gives as it
    /// is, without `parseResponse()`.
    pub fn is_response(&self) -> bool {
        match self {
            Self::Value(Value::Object(object)) => {
                object.instance_of("Predis\\Response\\ResponseInterface")
            }
            Self::Value(_) => false,
            Self::Status(_) | Self::Error(_) => true,
        }
    }

    /// Whether this is the status `OK` (`Status::get('OK') === $reply`).
    pub fn is_ok(&self) -> bool {
        matches!(self, Self::Status(s) if s.payload() == "OK")
    }
}
