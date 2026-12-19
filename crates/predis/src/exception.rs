//! Port of the Predis exceptions that the ported classes throw.
//!
//! Upstream: predis/predis src/PredisException.php src/ClientException.php src/NotSupportedException.php src/CommunicationException.php src/Connection/ConnectionException.php src/Response/ServerException.php

use std::{error, fmt};

use php_value::Thrown;

use crate::response::Error;

/// The class of an [`Exception`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExceptionClass {
    /// `Predis\ClientException`.
    Client,
    /// `Predis\NotSupportedException`.
    NotSupported,
    /// `Predis\Connection\ConnectionException`.
    Connection,
    /// `Predis\Response\ServerException`.
    Server,
    /// `\InvalidArgumentException`.
    InvalidArgument,
    /// `\OutOfBoundsException`.
    OutOfBounds,
    /// `Predis\Cluster\Distributor\EmptyRingException`.
    EmptyRing,
    /// `\UnexpectedValueException`.
    UnexpectedValue,
    /// `\TypeError`.
    TypeError,
    /// `\Error`.
    Error,
}

impl ExceptionClass {
    /// The PHP class name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Client => "Predis\\ClientException",
            Self::NotSupported => "Predis\\NotSupportedException",
            Self::Connection => "Predis\\Connection\\ConnectionException",
            Self::Server => "Predis\\Response\\ServerException",
            Self::InvalidArgument => "InvalidArgumentException",
            Self::OutOfBounds => "OutOfBoundsException",
            Self::EmptyRing => "Predis\\Cluster\\Distributor\\EmptyRingException",
            Self::UnexpectedValue => "UnexpectedValueException",
            Self::TypeError => "TypeError",
            Self::Error => "Error",
        }
    }

    /// `$exception instanceof $class`, for the class names of Predis'
    /// hierarchy.
    pub fn is_a(self, class: &str) -> bool {
        let parents: &[&str] = match self {
            Self::Client | Self::NotSupported => &["Predis\\PredisException"],
            Self::Connection => &["Predis\\CommunicationException", "Predis\\PredisException"],
            Self::Server => &[
                "Predis\\PredisException",
                "Predis\\Response\\ErrorInterface",
                "Predis\\Response\\ResponseInterface",
            ],
            Self::InvalidArgument => &["LogicException"],
            Self::OutOfBounds | Self::UnexpectedValue => &["RuntimeException"],
            Self::TypeError => &["Error"],
            Self::EmptyRing | Self::Error => &[],
        };
        let is_error = matches!(self, Self::TypeError | Self::Error);
        class == self.name()
            || class == "Throwable"
            || (class == "Exception" && !is_error)
            || parents.contains(&class)
    }
}

/// A thrown Predis exception: its class and `getMessage()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exception {
    /// The class.
    pub class: ExceptionClass,
    /// `getMessage()`.
    pub message: String,
    /// `CommunicationException::getConnection()`: the `host:port` of the
    /// connection that failed.
    pub connection: Option<String>,
}

impl Exception {
    /// A new exception of `class`.
    pub fn new(class: ExceptionClass, message: impl Into<String>) -> Self {
        Self {
            class,
            message: message.into(),
            connection: None,
        }
    }

    /// A `ConnectionException` of the connection `connection`
    /// (`host:port`).
    pub fn connection(message: impl Into<String>, connection: impl Into<String>) -> Self {
        Self {
            class: ExceptionClass::Connection,
            message: message.into(),
            connection: Some(connection.into()),
        }
    }

    /// `ServerException::getErrorType()`: the first word of the message.
    pub fn error_type(&self) -> &str {
        self.message.split(' ').next().unwrap_or_default()
    }

    /// `ServerException::toErrorResponse()`: the error reply with this
    /// message.
    pub fn to_error_response(&self) -> Error {
        Error::new(self.message.clone())
    }
}

/// What a PHP function threw, such as the `TypeError` of `strtoupper([])`.
/// A class that is not an [`ExceptionClass`] arrives as an `Error` with the
/// class in its message.
impl From<Thrown> for Exception {
    fn from(thrown: Thrown) -> Self {
        let class = [
            ExceptionClass::TypeError,
            ExceptionClass::InvalidArgument,
            ExceptionClass::UnexpectedValue,
        ]
        .into_iter()
        .find(|class| class.name() == thrown.class);
        class.map_or_else(
            || Self::new(ExceptionClass::Error, thrown.to_string()),
            |class| Self::new(class, thrown.message.to_string_lossy()),
        )
    }
}

impl fmt::Display for Exception {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl error::Error for Exception {}
