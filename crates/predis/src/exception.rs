//! Port of the Predis exceptions that the ported classes throw.
//!
//! Upstream: predis/predis src/PredisException.php src/ClientException.php src/NotSupportedException.php src/CommunicationException.php src/Connection/ConnectionException.php src/Protocol/ProtocolException.php src/Replication/MissingMasterException.php src/Replication/RoleException.php src/Response/ServerException.php

use std::{error, fmt, ptr};

use php2rs_compatibility_tools::value::Thrown;

use crate::connection::{NodeConnection, SharedNode};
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
    /// `Predis\Protocol\ProtocolException`.
    Protocol,
    /// `Predis\Replication\RoleException`.
    Role,
    /// `Predis\Replication\MissingMasterException`.
    MissingMaster,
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
    /// `Predis\Transaction\AbortedMultiExecException`.
    AbortedMultiExec,
}

impl ExceptionClass {
    /// The PHP class name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Client => "Predis\\ClientException",
            Self::NotSupported => "Predis\\NotSupportedException",
            Self::Connection => "Predis\\Connection\\ConnectionException",
            Self::Protocol => "Predis\\Protocol\\ProtocolException",
            Self::Role => "Predis\\Replication\\RoleException",
            Self::MissingMaster => "Predis\\Replication\\MissingMasterException",
            Self::Server => "Predis\\Response\\ServerException",
            Self::InvalidArgument => "InvalidArgumentException",
            Self::OutOfBounds => "OutOfBoundsException",
            Self::EmptyRing => "Predis\\Cluster\\Distributor\\EmptyRingException",
            Self::UnexpectedValue => "UnexpectedValueException",
            Self::TypeError => "TypeError",
            Self::Error => "Error",
            Self::AbortedMultiExec => "Predis\\Transaction\\AbortedMultiExecException",
        }
    }

    /// `$exception instanceof $class`, for the class names of Predis'
    /// hierarchy.
    pub fn is_a(self, class: &str) -> bool {
        let parents: &[&str] = match self {
            Self::Client | Self::NotSupported | Self::AbortedMultiExec => {
                &["Predis\\PredisException"]
            }
            Self::MissingMaster => &["Predis\\ClientException", "Predis\\PredisException"],
            Self::Connection | Self::Protocol | Self::Role => {
                &["Predis\\CommunicationException", "Predis\\PredisException"]
            }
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

/// A thrown Predis exception.
#[derive(Debug, Clone)]
pub struct Exception {
    /// The class.
    pub class: ExceptionClass,
    /// `getMessage()`.
    pub message: String,
    /// `getCode()`: the system's error number of a failed connection.
    pub code: i32,
    /// `CommunicationException::getConnection()`: the connection that
    /// failed.
    pub connection: Option<SharedNode>,
}

/// Whether two handles are the same connection, as `===` compares objects.
pub(crate) fn same_node(a: &dyn NodeConnection, b: &dyn NodeConnection) -> bool {
    ptr::addr_eq(ptr::from_ref(a), ptr::from_ref(b))
}

/// Two exceptions are equal with the same class, message and code, and the
/// same connection.
impl PartialEq for Exception {
    fn eq(&self, other: &Self) -> bool {
        let is_same_connection = match (&self.connection, &other.connection) {
            (None, None) => true,
            (Some(a), Some(b)) => same_node(&**a, &**b),
            _ => false,
        };
        is_same_connection
            && self.class == other.class
            && self.message == other.message
            && self.code == other.code
    }
}

impl Eq for Exception {}

impl Exception {
    /// A new exception of `class`.
    pub fn new(class: ExceptionClass, message: impl Into<String>) -> Self {
        Self {
            class,
            message: message.into(),
            code: 0,
            connection: None,
        }
    }

    /// `new $class($connection, $message, $code)` for a
    /// `CommunicationException`.
    pub fn communication(
        class: ExceptionClass,
        connection: &dyn NodeConnection,
        message: impl Into<String>,
        code: i32,
    ) -> Self {
        Self {
            class,
            message: message.into(),
            code,
            connection: connection.shared(),
        }
    }

    /// `$exception instanceof CommunicationException`.
    pub const fn is_communication(&self) -> bool {
        matches!(
            self.class,
            ExceptionClass::Connection | ExceptionClass::Protocol | ExceptionClass::Role
        )
    }

    /// `shouldResetConnection()`: every communication error ends its
    /// connection.
    pub const fn should_reset_connection(&self) -> bool {
        self.is_communication()
    }

    /// `CommunicationException::handle($exception)`: disconnects the
    /// connection that failed, and gives the exception to throw.
    #[must_use]
    pub fn handle(self) -> Self {
        if self.should_reset_connection()
            && let Some(connection) = &self.connection
            && connection.is_connected()
        {
            connection.disconnect();
        }
        self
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

/// The exception as PHP's functions throw it, such as out of a `foreach`
/// over a [`MultiBulk`](crate::response::iterator::MultiBulk).
impl From<Exception> for Thrown {
    fn from(exception: Exception) -> Self {
        let code = i64::from(exception.code);
        Self::new(exception.class.name(), exception.message, code)
    }
}

impl fmt::Display for Exception {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl error::Error for Exception {}
