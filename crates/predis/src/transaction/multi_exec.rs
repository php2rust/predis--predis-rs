//! Port of `Predis\Transaction\MultiExec`: a `MULTI`/`EXEC` transaction,
//! filled by calls (the fluent interface) or by a block, optionally with
//! check-and-set (`cas`), watched keys and retries.
//!
//! PHP's `__call()` gives the reply of a command in check-and-set mode and
//! the transaction itself otherwise; here [`MultiExec::call`] gives
//! `Some(reply)` or `None`. The Relay extension is not ported, so neither
//! are its exceptions.
//!
//! Upstream: predis/predis src/Transaction/MultiExec.php src/Transaction/AbortedMultiExecException.php

use std::collections::VecDeque;
use std::fmt;

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, ops};

use super::state::MultiExecState;
use crate::client::ClientInterface;
use crate::command::Command;
use crate::connection::Turns;
use crate::exception::{Exception, ExceptionClass};
use crate::response::Response;

/// The block of a transaction.
type Block<'b, T> = &'b mut dyn FnMut(&mut T) -> Result<(), Exception>;

/// `Predis\Transaction\MultiExec`: a transaction (`MULTI` and `EXEC`), also
/// with `WATCH` and check-and-set.
#[expect(clippy::struct_excessive_bools, reason = "the fields of the PHP class")]
pub struct MultiExec<'c, C: ClientInterface + ?Sized> {
    client: &'c C,
    state: MultiExecState,
    commands: VecDeque<Command>,
    exceptions: bool,
    attempts: i64,
    watch_keys: Option<Value>,
    mode_cas: bool,
    /// Keeps other threads away from the server until the transaction ends.
    turns: Option<Turns>,
}

impl<C: ClientInterface + ?Sized> fmt::Debug for MultiExec<'_, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MultiExec")
            .field("state", &self.state)
            .field("commands", &self.commands)
            .field("exceptions", &self.exceptions)
            .field("attempts", &self.attempts)
            .field("watch_keys", &self.watch_keys)
            .field("mode_cas", &self.mode_cas)
            .finish_non_exhaustive()
    }
}

impl<'c, C: ClientInterface + ?Sized> MultiExec<'c, C> {
    /// `new MultiExec($client, $options)`: the options are `exceptions`
    /// (the client's by default), `cas`, `watch` (a key or a list of keys)
    /// and `retry` (how many times an aborted transaction is tried again).
    ///
    /// # Errors
    ///
    /// A `NotSupportedException` over a cluster, or without `MULTI`,
    /// `EXEC` and `DISCARD`.
    pub fn new(client: &'c C, options: Option<&PhpArray>) -> Result<Self, Exception> {
        if client.connection().is_cluster() {
            return Err(Exception::new(
                ExceptionClass::NotSupported,
                "Cannot initialize a MULTI/EXEC transaction over cluster connections.",
            ));
        }
        if !client
            .command_factory()?
            .supports(&["MULTI", "EXEC", "DISCARD"])
        {
            return Err(Exception::new(
                ExceptionClass::NotSupported,
                "MULTI, EXEC and DISCARD are not supported by the current command factory.",
            ));
        }
        let option = |name: &str| {
            let value = options.and_then(|options| options.get(&Key::from(name)));
            value.filter(|value| !value.is_null())
        };
        let exceptions =
            option("exceptions").map_or_else(|| client.options().exceptions(), Value::is_truthy);
        Ok(Self {
            client,
            state: MultiExecState::new(),
            commands: VecDeque::new(),
            exceptions,
            attempts: option("retry").map_or(0, ops::to_int),
            watch_keys: option("watch").filter(|keys| keys.is_truthy()).cloned(),
            mode_cas: option("cas").is_some_and(Value::is_truthy),
            turns: None,
        })
    }

    /// The state of the transaction.
    pub const fn state(&self) -> MultiExecState {
        self.state
    }

    /// `reset()`.
    fn reset(&mut self) {
        self.state.reset();
        self.commands.clear();
    }

    /// Waits for the other threads that use the server.
    fn begin_turn(&mut self) {
        if self.turns.is_none() {
            self.turns = Some(Turns::of_transaction(&**self.client.connection()));
        }
    }

    /// `initialize()`: `WATCH` of the watched keys, and `MULTI` unless in
    /// check-and-set mode.
    fn initialize(&mut self) -> Result<(), Exception> {
        if self.state.is_initialized() {
            return Ok(());
        }
        self.begin_turn();
        if self.mode_cas {
            self.state.flag(MultiExecState::CAS);
        }
        if let Some(keys) = self.watch_keys.clone() {
            self.watch(keys)?;
        }
        let cas = self.state.is_cas();
        let discarded = self.state.is_discarded();
        if !cas || discarded {
            self.send("MULTI", Vec::new())?;
            if discarded {
                self.state.unflag(MultiExecState::CAS);
            }
        }
        self.state.unflag(MultiExecState::DISCARDED);
        self.state.flag(MultiExecState::INITIALIZED);
        Ok(())
    }

    /// `$transaction->$method(...$arguments)`: the command is queued, or
    /// in check-and-set mode executed (`Some` of its reply).
    ///
    /// # Errors
    ///
    /// As [`Self::execute_command`].
    pub fn call(
        &mut self,
        method: &str,
        arguments: Vec<Value>,
    ) -> Result<Option<Response>, Exception> {
        let command = self.client.create_command(method, arguments)?;
        self.execute_command(command)
    }

    /// `call($commandID, $arguments)`: a command executed by the client,
    /// whose error reply is thrown.
    fn send(&self, command_id: &str, arguments: Vec<Value>) -> Result<Response, Exception> {
        let command = self.client.create_command(command_id, arguments)?;
        match self.client.execute_command(&command)? {
            Response::Error(error) => Err(Exception::new(ExceptionClass::Server, error.message())),
            response => Ok(response),
        }
    }

    /// `executeCommand($command)`: the command is sent; a `+QUEUED` reply
    /// queues it, and in check-and-set mode its reply is given.
    ///
    /// # Errors
    ///
    /// An `AbortedMultiExecException` for an error reply, a
    /// `ProtocolException` for another reply, or what the connection
    /// throws.
    pub fn execute_command(&mut self, command: Command) -> Result<Option<Response>, Exception> {
        self.initialize()?;
        if self.state.is_cas() {
            return self.client.execute_command(&command).map(Some);
        }
        match self.client.connection().execute(&command)? {
            Response::Status(status) if status.payload() == "QUEUED" => {
                self.commands.push_back(command);
            }
            Response::Error(error) => {
                return Err(Exception::new(
                    ExceptionClass::AbortedMultiExec,
                    error.message(),
                ));
            }
            _ => {
                return Err(
                    self.protocol_error("The server did not return a +QUEUED status response.")
                );
            }
        }
        Ok(None)
    }

    /// `watch($keys)`: `WATCH` of a key or a list of keys.
    ///
    /// # Errors
    ///
    /// A `NotSupportedException` without `WATCH`, a `ClientException`
    /// after `MULTI`, or what the command throws.
    pub fn watch(&mut self, keys: Value) -> Result<Response, Exception> {
        if !self.client.command_factory()?.supports(&["WATCH"]) {
            return Err(Exception::new(
                ExceptionClass::NotSupported,
                "WATCH is not supported by the current command factory.",
            ));
        }
        if self.state.is_watch_allowed() {
            return Err(Exception::new(
                ExceptionClass::Client,
                "Sending WATCH after MULTI is not allowed.",
            ));
        }
        let keys = match keys {
            Value::Array(keys) => keys.values().cloned().collect(),
            key => vec![key],
        };
        self.begin_turn();
        let response = self.send("WATCH", keys)?;
        self.state.flag(MultiExecState::WATCH);
        Ok(response)
    }

    /// `multi()`: in check-and-set mode, `MULTI` ends the mode.
    ///
    /// # Errors
    ///
    /// What the command throws.
    pub fn multi(&mut self) -> Result<&mut Self, Exception> {
        if self
            .state
            .check(MultiExecState::INITIALIZED | MultiExecState::CAS)
        {
            self.state.unflag(MultiExecState::CAS);
            self.send("MULTI", Vec::new())?;
        } else {
            self.initialize()?;
        }
        Ok(self)
    }

    /// `unwatch()`.
    ///
    /// # Errors
    ///
    /// A `NotSupportedException` without `UNWATCH`, or what the command
    /// throws.
    pub fn unwatch(&mut self) -> Result<&mut Self, Exception> {
        if !self.client.command_factory()?.supports(&["UNWATCH"]) {
            return Err(Exception::new(
                ExceptionClass::NotSupported,
                "UNWATCH is not supported by the current command factory.",
            ));
        }
        self.state.unflag(MultiExecState::WATCH);
        self.call("UNWATCH", Vec::new())?;
        Ok(self)
    }

    /// `discard()`: `DISCARD`, or `UNWATCH` in check-and-set mode, of a
    /// transaction that was started.
    ///
    /// # Errors
    ///
    /// What the command throws.
    pub fn discard(&mut self) -> Result<&mut Self, Exception> {
        if self.state.is_initialized() {
            let command = if self.state.is_cas() {
                "UNWATCH"
            } else {
                "DISCARD"
            };
            self.send(command, Vec::new())?;
            self.reset();
            self.state.flag(MultiExecState::DISCARDED);
            self.turns = None;
        }
        Ok(self)
    }

    /// `exec()`: the same as [`Self::execute`].
    ///
    /// # Errors
    ///
    /// As [`Self::execute`].
    pub fn exec(&mut self) -> Result<Option<Vec<Response>>, Exception> {
        self.execute()
    }

    /// `execute()`: `EXEC` of the queued commands, and their replies;
    /// `None` when nothing was queued.
    ///
    /// # Errors
    ///
    /// A `ClientException` inside a block or with retries, an
    /// `AbortedMultiExecException` when the server aborted the
    /// transaction, a `ServerException` for an error reply with the
    /// `exceptions` option, or what the connection throws.
    pub fn execute(&mut self) -> Result<Option<Vec<Response>>, Exception> {
        self.run(None)
    }

    /// `execute($callable)`: the block fills the transaction (again on
    /// each retry), then it is executed.
    ///
    /// # Errors
    ///
    /// As [`Self::execute`], or what the block gives.
    pub fn execute_with(
        &mut self,
        mut block: impl FnMut(&mut Self) -> Result<(), Exception>,
    ) -> Result<Option<Vec<Response>>, Exception> {
        self.run(Some(&mut block))
    }

    fn check_before_execution(&mut self, has_block: bool) -> Result<(), Exception> {
        if self.state.is_executing() {
            return Err(Exception::new(
                ExceptionClass::Client,
                "Cannot invoke \"execute\" or \"exec\" inside an active transaction context.",
            ));
        }
        if has_block {
            if !self.commands.is_empty() {
                self.discard()?;
                return Err(Exception::new(
                    ExceptionClass::Client,
                    "Cannot execute a transaction block after using fluent interface.",
                ));
            }
        } else if self.attempts != 0 {
            self.discard()?;
            return Err(Exception::new(
                ExceptionClass::Client,
                "Automatic retries are supported only when a callable block is provided.",
            ));
        }
        Ok(())
    }

    /// `execute($callable)`; other threads have their turn after it.
    fn run(&mut self, block: Option<Block<'_, Self>>) -> Result<Option<Vec<Response>>, Exception> {
        let responses = self.run_in_turn(block);
        self.turns = None;
        responses
    }

    fn run_in_turn(
        &mut self,
        mut block: Option<Block<'_, Self>>,
    ) -> Result<Option<Vec<Response>>, Exception> {
        self.check_before_execution(block.is_some())?;
        let mut attempts = self.attempts;
        let executed = loop {
            if let Some(block) = block.as_mut() {
                self.execute_transaction_block(&mut **block)?;
            }
            if self.commands.is_empty() {
                if self.state.is_watching() {
                    self.discard()?;
                }
                return Ok(None);
            }
            let executed = self.send("EXEC", Vec::new())?.into_value();
            if matches!(executed, Value::Null | Value::Bool(false)) {
                if attempts == 0 {
                    return Err(Exception::new(
                        ExceptionClass::AbortedMultiExec,
                        "The current transaction has been aborted by the server.",
                    ));
                }
                self.reset();
                let again = attempts > 0;
                attempts -= 1;
                if again {
                    continue;
                }
            }
            break executed;
        };
        let Value::Array(executed) = executed else {
            return Err(Exception::new(
                ExceptionClass::TypeError,
                format!(
                    "count(): Argument #1 ($value) must be of type Countable|array, {} given",
                    executed.debug_type()
                ),
            ));
        };
        if executed.len() != self.commands.len() {
            return Err(
                self.protocol_error("EXEC returned an unexpected number of response items.")
            );
        }
        let mut responses = Vec::new();
        for response in executed.values() {
            let response = Response::from_value(response.clone());
            if let Response::Error(error) = &response
                && self.exceptions
            {
                return Err(Exception::new(ExceptionClass::Server, error.message()));
            }
            let Some(command) = self.commands.pop_front() else {
                break;
            };
            responses.push(match response {
                response if response.is_response() => response,
                Response::Value(value) => Response::Value(command.parse_response(value)?),
                response => response,
            });
        }
        Ok(Some(responses))
    }

    /// `executeTransactionBlock($callable)`: an exception that is not a
    /// communication or a server one discards the transaction. PHP's
    /// errors (`Error`, `TypeError`) pass as they are.
    fn execute_transaction_block(&mut self, block: Block<'_, Self>) -> Result<(), Exception> {
        self.state.flag(MultiExecState::INSIDEBLOCK);
        let result = block(self);
        if let Err(exception) = &result {
            match exception.class {
                ExceptionClass::TypeError | ExceptionClass::Error => return result,
                ExceptionClass::Server => {}
                _ if exception.is_communication() => {}
                _ => {
                    self.discard()?;
                }
            }
        }
        self.state.unflag(MultiExecState::INSIDEBLOCK);
        result
    }

    /// `onProtocolError($message)`: a `ProtocolException` of the client's
    /// connection, which is closed.
    fn protocol_error(&self, message: &str) -> Exception {
        let connection = self.client.connection();
        if let Some(node) = connection.as_node() {
            return Exception::communication(ExceptionClass::Protocol, node, message, 0).handle();
        }
        if connection.is_connected() {
            connection.disconnect();
        }
        Exception::new(ExceptionClass::Protocol, message)
    }
}
