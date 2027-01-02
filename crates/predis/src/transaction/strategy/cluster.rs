//! Port of Predis\Transaction\Strategy\ClusterConnectionStrategy: a
//! transaction on the server of one slot. Its commands are kept until
//! `EXEC`.
//!
//! The server is kept for this thread from the first command that it gets
//! until the transaction ends. When the cluster says that another server
//! has the slot, that one is kept only after the reply to this command.
//!
//! Upstream: predis/predis src/Transaction/Strategy/ClusterConnectionStrategy.php

use std::collections::VecDeque;

use php2rs_compatibility_tools::value::{PhpArray, Value};

use super::{ConnectionStrategy, Reply, command, is_text};
use crate::command::Command;
use crate::connection::{ClusterConnection, SharedConnection, SharedNode, Turns};
use crate::exception::{Exception, ExceptionClass};
use crate::observability;
use crate::response::{Error, Response, Status};
use crate::transaction::MultiExecState;

/// What ends with the transaction.
#[derive(Debug, Default)]
#[expect(clippy::struct_excessive_bools, reason = "the fields of the PHP class")]
struct Transaction {
    slot: Option<i64>,
    queue: VecDeque<Command>,
    is_initialized: bool,
    is_aborted: bool,
    node: Option<SharedNode>,
    turns: Option<Turns>,
}

/// `Predis\Transaction\Strategy\ClusterConnectionStrategy`.
#[derive(Debug)]
pub struct ClusterConnectionStrategy {
    connection: SharedConnection,
    transaction: Transaction,
    lost_connection: Option<SharedNode>,
}

fn transaction_exception(message: &str) -> Exception {
    Exception::new(ExceptionClass::Transaction, message)
}

fn server_exception(message: &str) -> Exception {
    Exception::new(ExceptionClass::Server, message)
}

const NOT_INITIALIZED: &str = "Transaction context should be initialized first";
const NULL: Response = Response::Value(Value::Null);

impl ClusterConnectionStrategy {
    /// `new ClusterConnectionStrategy($connection, $state)`; a connection
    /// that is not a cluster gives an exception on use.
    pub fn new(connection: SharedConnection) -> Self {
        Self {
            connection,
            transaction: Transaction::default(),
            lost_connection: None,
        }
    }

    fn cluster(&self) -> Result<&dyn ClusterConnection, Exception> {
        self.connection.as_cluster().ok_or_else(|| {
            let message = "Cannot resolve strategy associated with this connection type";
            Exception::new(ExceptionClass::InvalidArgument, message)
        })
    }

    /// `reset()`.
    fn reset(&mut self) {
        self.transaction = Transaction::default();
    }

    /// `executeBeforeMulti($command)`.
    fn execute_before_multi(&mut self, command: &mut Command) -> Result<Response, Exception> {
        let is_held = self.transaction.node.is_some();
        let response = self.set_slot_and_execute(command)?;
        let Response::Error(error) = &response else {
            return Ok(response);
        };
        let message = error.message();
        if !is_held {
            self.abort("UNWATCH", &response)?;
        } else if let Some(details) = message.strip_prefix("MOVED ")
            && let Some(cluster) = self.connection.as_redis_cluster()
        {
            cluster.apply_moved_response(details)?;
        }
        Err(server_exception(message))
    }

    /// `abortTransaction($cleanup, $response)`: whether the transaction can
    /// be tried again.
    fn abort_transaction(&mut self, cleanup: &str, response: &Response) -> Result<bool, Exception> {
        let slot = self.transaction.slot;
        let node = self.transaction.node.clone();
        self.abort(cleanup, response)?;
        let Response::Error(error) = response else {
            return Ok(true);
        };
        let is_retryable = match error.error_type() {
            "MOVED" => {
                let moved = error.message().split(' ').nth(1);
                slot.is_some_and(|slot| moved == Some(&*slot.to_string()))
            }
            "TRYAGAIN" | "CLUSTERDOWN" | "READONLY" => true,
            _ => false,
        };
        if is_retryable && let Some(collector) = observability::collector() {
            collector.set_retry_cause(error.clone(), node);
        }
        Ok(is_retryable)
    }

    /// `abort($cleanup, $response)`: releases the server, and tells the
    /// cluster what its error says.
    fn abort(&mut self, cleanup: &str, response: &Response) -> Result<(), Exception> {
        let node = self.transaction.node.clone();
        self.release_node(cleanup)?;
        let (Response::Error(error), Some(cluster)) =
            (response, self.connection.as_redis_cluster())
        else {
            return Ok(());
        };
        if let Some(details) = error.message().strip_prefix("MOVED ") {
            return cluster.apply_moved_response(details);
        }
        match node {
            Some(node) if error.error_type() == "READONLY" => {
                cluster.apply_read_only_response(&*node)
            }
            _ => Ok(()),
        }
    }

    /// `releaseNode($command)`.
    fn release_node(&mut self, cleanup: &str) -> Result<Response, Exception> {
        let result = self.clean_up(cleanup);
        self.reset();
        result
    }

    fn clean_up(&mut self, cleanup: &str) -> Result<Response, Exception> {
        let Some(node) = self.transaction.node.clone() else {
            return Ok(Response::Status(Status::get("OK")));
        };
        let response = self.set_slot_and_execute(&mut command(cleanup)?)?;
        if !is_text(&response, "OK") {
            node.disconnect();
        }
        Ok(response)
    }

    /// `assertConnectionNotLost()`.
    fn assert_not_lost(&self) -> Result<(), Exception> {
        self.lost_connection.as_ref().map_or(Ok(()), |connection| {
            let message = "The connection holding the transaction was lost.";
            let class = ExceptionClass::Connection;
            Err(Exception::communication(class, &**connection, message, 0))
        })
    }

    /// `setSlotAndExecute($command)`.
    fn set_slot_and_execute(&mut self, command: &mut Command) -> Result<Response, Exception> {
        self.assert_not_lost()?;
        let result = self.execute_on_node(command).inspect_err(|exception| {
            let node = self.transaction.node.take();
            self.reset();
            if let Some(node) = node {
                node.disconnect();
                self.report_failure(&node, exception);
                self.lost_connection = Some(node);
            }
        });
        if let Some(node) = &self.transaction.node
            && let Some(collector) = observability::collector()
        {
            collector.set_serving_node(SharedNode::clone(node));
        }
        result
    }

    /// `executeOnNode($command)`: the first command finds the server.
    fn execute_on_node(&mut self, command: &mut Command) -> Result<Response, Exception> {
        if let Some(slot) = self.transaction.slot {
            command.set_slot(slot);
        }
        if let Some(node) = &self.transaction.node {
            return node.execute(command);
        }
        let node = self.cluster()?.connection_by_command(command)?;
        let turns = Turns::of_nodes(vec![SharedNode::clone(&node)]);
        let response = match self.connection.as_redis_cluster() {
            Some(cluster) => cluster.execute_on_slot_owner(command)?,
            None => self.connection.execute(command)?,
        };
        let owner = self.cluster()?.connection_by_command(command)?;
        let turns = if SharedNode::ptr_eq(&node, &owner) {
            turns
        } else {
            drop(turns);
            Turns::of_nodes(vec![SharedNode::clone(&owner)])
        };
        self.transaction.turns = Some(turns);
        self.transaction.node = Some(owner);
        Ok(response)
    }

    /// `reportNodeFailure($node, $exception)`: the cluster does not use the
    /// server any more. What this throws does not replace the exception.
    fn report_failure(&self, node: &SharedNode, exception: &Exception) {
        let is_down = [ExceptionClass::Connection, ExceptionClass::StreamInit];
        if is_down.contains(&exception.class)
            && let Some(cluster) = self.connection.as_redis_cluster()
        {
            let _ = cluster.apply_node_failure(&**node);
        }
    }
}

impl ConnectionStrategy for ClusterConnectionStrategy {
    fn initialize_transaction(&mut self) -> Result<bool, Exception> {
        self.transaction.is_initialized = true;
        Ok(true)
    }

    fn execute_command(
        &mut self,
        command: &mut Command,
        state: MultiExecState,
    ) -> Result<Reply, Exception> {
        if !self.transaction.is_initialized && !state.is_cas() {
            return Err(transaction_exception(NOT_INITIALIZED));
        }
        let command_slot = self.cluster()?.command_slot(command)?.map(i64::from);
        let slot = self.transaction.slot.or(command_slot);
        self.transaction.slot = slot;
        if let (None, Some(slot)) = (command_slot, slot) {
            command.set_slot(slot);
        }
        if command_slot.is_some() && command_slot != slot {
            if !state.is_cas() {
                self.transaction.is_aborted = true;
            }
            return Ok(Reply::Transaction(Response::Error(Error::new(
                "To be able to execute a transaction against cluster, all commands should operate on the same hash slot",
            ))));
        }
        if state.is_cas() {
            return self.execute_before_multi(command).map(Reply::Bypass);
        }
        self.transaction.queue.push_back(command.clone());
        let queued = Response::Status(Status::get("QUEUED"));
        Ok(Reply::Transaction(queued))
    }

    fn execute_transaction(&mut self) -> Result<Response, Exception> {
        if !self.transaction.is_initialized {
            return Err(transaction_exception(NOT_INITIALIZED));
        }
        self.assert_not_lost()?;
        if self.transaction.is_aborted {
            self.release_node("UNWATCH")?;
            return Err(server_exception(
                "EXECABORT Transaction discarded because of previous errors.",
            ));
        }
        let response = self.set_slot_and_execute(&mut command("MULTI")?)?;
        if !is_text(&response, "OK") {
            return match (self.abort_transaction("UNWATCH", &response)?, response) {
                (false, Response::Error(error)) => Err(server_exception(error.message())),
                _ => Ok(NULL),
            };
        }
        while let Some(mut command) = self.transaction.queue.pop_front() {
            let response = self.set_slot_and_execute(&mut command)?;
            if !is_text(&response, "QUEUED") {
                let is_retryable = self.abort_transaction("DISCARD", &response)?;
                return Ok(if is_retryable { NULL } else { response });
            }
        }
        let response = self.set_slot_and_execute(&mut command("EXEC")?)?;
        if let Response::Error(error) = &response {
            return if self.abort_transaction("UNWATCH", &response)? {
                Ok(NULL)
            } else {
                Err(server_exception(error.message()))
            };
        }
        self.reset();
        Ok(response)
    }

    fn multi(&mut self) -> Result<Response, Exception> {
        self.transaction.is_initialized = true;
        Ok(Response::Status(Status::get("OK")))
    }

    fn watch(&mut self, keys: Vec<Value>) -> Result<Response, Exception> {
        let mut watch = command("WATCH")?;
        watch.set_arguments(PhpArray::list(keys))?;
        let names = watch.argument_bytes();
        let cluster = self.cluster()?;
        let (true, Some(first)) = (cluster.has_same_slot(&names), names.first()) else {
            return Err(transaction_exception(
                "WATCHed keys should point to the same hash slot",
            ));
        };
        let slot = cluster.key_slot(first)?;
        self.transaction.slot = Some(slot.into());
        let response = self.execute_before_multi(&mut watch)?;
        Ok(Response::Value(Value::Bool(is_text(&response, "OK"))))
    }

    fn unwatch(&mut self) -> Result<Response, Exception> {
        let result = self.release_node("UNWATCH");
        self.lost_connection = None;
        result
    }

    fn discard(&mut self) -> Result<Response, Exception> {
        self.unwatch()
    }
}
