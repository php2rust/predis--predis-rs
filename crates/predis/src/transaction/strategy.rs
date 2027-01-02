//! Port of Predis\Transaction\Strategy: how a transaction uses a
//! connection, by its kind.
//!
//! The state is an argument of the methods that read it, where upstream
//! shares one object.
//!
//! Upstream: predis/predis src/Transaction/Strategy/StrategyInterface.php src/Transaction/Strategy/StrategyResolverInterface.php src/Transaction/Strategy/ConnectionStrategyResolver.php src/Transaction/Response/BypassTransactionResponse.php src/Transaction/Exception/TransactionException.php

mod cluster;
mod non_cluster;

use std::fmt;

use php2rs_compatibility_tools::value::Value;

pub use self::cluster::ClusterConnectionStrategy;
pub use self::non_cluster::NonClusterConnectionStrategy;
use super::MultiExecState;
use crate::command::Command;
use crate::connection::SharedConnection;
use crate::exception::{Exception, ExceptionClass};
use crate::php;
use crate::response::Response;

/// What a strategy gives for a command.
#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    /// The reply of a server that should queue the command.
    Transaction(Response),
    /// `Predis\Transaction\Response\BypassTransactionResponse`: the reply
    /// of a command that is not in the transaction.
    Bypass(Response),
}

/// `Predis\Transaction\Strategy\StrategyInterface`.
pub trait ConnectionStrategy: fmt::Debug {
    /// `initializeTransaction()`.
    ///
    /// # Errors
    ///
    /// What the command throws.
    fn initialize_transaction(&mut self) -> Result<bool, Exception>;

    /// `executeCommand($command)`; the command may get its slot.
    ///
    /// # Errors
    ///
    /// What the command throws, or a `TransactionException` for a
    /// transaction that did not start.
    fn execute_command(
        &mut self,
        command: &mut Command,
        state: MultiExecState,
    ) -> Result<Reply, Exception>;

    /// `executeTransaction()`: the reply of `EXEC`, not parsed; `null` when
    /// the transaction can be tried again.
    ///
    /// # Errors
    ///
    /// A `ServerException` for a transaction that the server refuses, or
    /// what the connection throws.
    fn execute_transaction(&mut self) -> Result<Response, Exception>;

    /// `multi()`.
    ///
    /// # Errors
    ///
    /// What the command throws.
    fn multi(&mut self) -> Result<Response, Exception>;

    /// `watch($keys)`.
    ///
    /// # Errors
    ///
    /// What the command throws, or a `TransactionException` for keys of
    /// several slots.
    fn watch(&mut self, keys: Vec<Value>) -> Result<Response, Exception>;

    /// `unwatch()`.
    ///
    /// # Errors
    ///
    /// What the command throws.
    fn unwatch(&mut self) -> Result<Response, Exception>;

    /// `discard()`.
    ///
    /// # Errors
    ///
    /// What the command throws.
    fn discard(&mut self) -> Result<Response, Exception>;
}

/// `Predis\Transaction\Strategy\StrategyResolverInterface`.
pub trait StrategyResolver: fmt::Debug {
    /// `resolve($connection, $state)`.
    ///
    /// # Errors
    ///
    /// An `InvalidArgumentException` for a connection of another kind.
    fn resolve(
        &self,
        connection: &SharedConnection,
    ) -> Result<Box<dyn ConnectionStrategy>, Exception>;
}

/// `Predis\Transaction\Strategy\ConnectionStrategyResolver`.
#[derive(Debug, Clone, Copy, Default)]
pub struct ConnectionStrategyResolver;

impl StrategyResolver for ConnectionStrategyResolver {
    fn resolve(
        &self,
        connection: &SharedConnection,
    ) -> Result<Box<dyn ConnectionStrategy>, Exception> {
        let connection = SharedConnection::clone(connection);
        if connection.is_cluster() {
            return Ok(Box::new(ClusterConnectionStrategy::new(connection)));
        }
        if connection.as_node().is_some() || connection.is_replication() {
            return Ok(Box::new(NonClusterConnectionStrategy::new(connection)));
        }
        Err(Exception::new(
            ExceptionClass::InvalidArgument,
            "Cannot resolve strategy associated with this connection type",
        ))
    }
}

/// `$response == $text`, of a reply that may be an object.
fn is_text(response: &Response, text: &str) -> bool {
    match response {
        Response::Status(status) => status.payload() == text,
        Response::Error(error) => error.message() == text,
        Response::Value(value) => php::is(value, text),
    }
}

/// `new $class()`, such as `EXEC`: a command that no prefix or factory of
/// the client changes.
fn command(id: &str) -> Result<Command, Exception> {
    Command::instance(id)
}
