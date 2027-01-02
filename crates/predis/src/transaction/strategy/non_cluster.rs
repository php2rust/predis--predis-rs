//! Port of the strategies for a single server and for a replication.
//!
//! Upstream: predis/predis src/Transaction/Strategy/NonClusterConnectionStrategy.php src/Transaction/Strategy/NodeConnectionStrategy.php src/Transaction/Strategy/ReplicationConnectionStrategy.php

use php2rs_compatibility_tools::value::{PhpArray, Value};

use super::{ConnectionStrategy, Reply, command, is_text};
use crate::command::Command;
use crate::connection::{SharedConnection, aggregate};
use crate::exception::{Exception, ExceptionClass};
use crate::response::{Response, Status};
use crate::transaction::MultiExecState;

/// `NodeConnectionStrategy` and `ReplicationConnectionStrategy`, which have
/// no code of their own: from `WATCH` or `MULTI` on, the commands go to one
/// server, and are not sent again when it fails.
#[derive(Debug)]
pub struct NonClusterConnectionStrategy {
    connection: SharedConnection,
    /// The server that has the transaction.
    node: Option<SharedConnection>,
}

impl NonClusterConnectionStrategy {
    /// `new $class($connection, $state)`.
    pub const fn new(connection: SharedConnection) -> Self {
        Self {
            connection,
            node: None,
        }
    }

    /// The server that has the transaction, or the connection.
    fn current(&self) -> SharedConnection {
        let current = self.node.as_ref().unwrap_or(&self.connection);
        SharedConnection::clone(current)
    }

    /// `executeBypassingTransaction($command)`: the reply, not an error.
    fn send_outside(&self, command: &Command) -> Result<Response, Exception> {
        match self.send(command)? {
            Response::Error(error) => Err(Exception::new(ExceptionClass::Server, error.message())),
            response => Ok(response),
        }
    }

    /// `send($command)`.
    fn send(&self, command: &Command) -> Result<Response, Exception> {
        if let Some(connection) = &self.node {
            if !connection.is_connected() {
                let message = "The connection holding the transaction was lost.";
                let class = ExceptionClass::Connection;
                return Err(connection.as_node().map_or_else(
                    || Exception::new(class, message),
                    |node| Exception::communication(class, node, message, 0),
                ));
            }
            return connection.execute(command).inspect_err(|exception| {
                if exception.is_communication() {
                    connection.disconnect();
                }
            });
        }
        let parameters = aggregate::required(self.connection.connection_parameters())?;
        parameters.required_retry()?.call_with_retry(
            || self.connection.execute(command),
            |exception| {
                if let Some(connection) = &exception.connection {
                    connection.disconnect();
                }
                Ok(())
            },
        )
    }

    /// `holdConnection()`.
    fn hold(&mut self) {
        if self.node.is_none() {
            self.node = match self.connection.as_replication() {
                Some(replication) => replication.current().map(|node| node as SharedConnection),
                None => Some(SharedConnection::clone(&self.connection)),
            };
        }
    }

    /// `isConnectionLost()`.
    fn is_lost(&self) -> bool {
        let node = self.node.as_ref();
        node.is_some_and(|node| !node.is_connected())
    }
}

impl ConnectionStrategy for NonClusterConnectionStrategy {
    fn initialize_transaction(&mut self) -> Result<bool, Exception> {
        self.multi().map(|response| is_text(&response, "OK"))
    }

    fn execute_command(
        &mut self,
        command: &mut Command,
        state: MultiExecState,
    ) -> Result<Reply, Exception> {
        if state.is_cas() {
            return self.send_outside(command).map(Reply::Bypass);
        }
        self.send(command).map(Reply::Transaction)
    }

    fn execute_transaction(&mut self) -> Result<Response, Exception> {
        let connection = self.current();
        let result = self.send_outside(&command("EXEC")?);
        if let Err(exception) = &result
            && exception.class == ExceptionClass::Server
            && !exception.message.starts_with("EXECABORT")
        {
            connection.disconnect();
            self.node = None;
        }
        if !self.is_lost() {
            self.node = None;
        }
        result
    }

    fn multi(&mut self) -> Result<Response, Exception> {
        let response = self.send_outside(&command("MULTI")?)?;
        self.hold();
        Ok(response)
    }

    fn watch(&mut self, keys: Vec<Value>) -> Result<Response, Exception> {
        let mut watch = command("WATCH")?;
        watch.set_arguments(PhpArray::list(keys))?;
        let response = self.send_outside(&watch)?;
        self.hold();
        Ok(response)
    }

    fn unwatch(&mut self) -> Result<Response, Exception> {
        let is_lost = self.is_lost();
        self.node = None;
        if is_lost {
            return Ok(Response::Status(Status::get("OK")));
        }
        self.send(&command("UNWATCH")?)
    }

    fn discard(&mut self) -> Result<Response, Exception> {
        if self.is_lost() {
            self.node = None;
            return Ok(Response::Status(Status::get("OK")));
        }
        let connection = self.current();
        let result = self.send_outside(&command("DISCARD")?);
        if let Err(exception) = &result
            && exception.class == ExceptionClass::Server
        {
            connection.disconnect();
        }
        self.node = None;
        result
    }
}
