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
use std::{fmt, mem};

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, ops};

use super::state::MultiExecState;
use super::strategy::{ConnectionStrategy, ConnectionStrategyResolver, Reply, StrategyResolver};
use crate::client::ClientInterface;
use crate::command::Command;
use crate::connection::Turns;
use crate::exception::{Exception, ExceptionClass};
use crate::observability;
use crate::response::{Error, Response};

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
    strategy: Box<dyn ConnectionStrategy>,
    /// Whether the metrics have the transaction as one operation.
    is_measured: bool,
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
            .field("strategy", &self.strategy)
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
    /// A `NotSupportedException` without `MULTI`, `EXEC` and `DISCARD`, or
    /// an `InvalidArgumentException` for a connection of an unknown kind.
    pub fn new(client: &'c C, options: Option<&PhpArray>) -> Result<Self, Exception> {
        Self::with_resolver(client, options, &ConnectionStrategyResolver)
    }

    /// `new MultiExec($client, $options, $strategyResolver)`.
    ///
    /// # Errors
    ///
    /// As [`Self::new`], or what the resolver throws.
    pub fn with_resolver(
        client: &'c C,
        options: Option<&PhpArray>,
        resolver: &dyn StrategyResolver,
    ) -> Result<Self, Exception> {
        if !client
            .command_factory()?
            .supports(&["MULTI", "EXEC", "DISCARD"])
        {
            return Err(Exception::new(
                ExceptionClass::NotSupported,
                "MULTI, EXEC and DISCARD are not supported by the current command factory.",
            ));
        }
        let strategy = resolver.resolve(client.connection())?;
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
            strategy,
            is_measured: false,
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
        self.assert_not_aborted()?;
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
            self.strategy.initialize_transaction()?;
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

    /// Runs `operation` with the attributes of the client in its metrics
    /// (`asClient($callback)`).
    fn as_client<T>(
        &mut self,
        operation: impl FnOnce(&mut Self) -> Result<T, Exception>,
    ) -> Result<T, Exception> {
        observability::as_client(self.client.options(), |_| operation(self))
    }

    /// `executeCommand($command)`: the command is sent, or kept for a
    /// cluster; a `+QUEUED` reply queues it, and in check-and-set mode its
    /// reply is given, not parsed.
    ///
    /// # Errors
    ///
    /// An `AbortedMultiExecException` for an error reply, which also ends
    /// the transaction outside of a block, a `ProtocolException` for
    /// another reply, or what the connection throws.
    pub fn execute_command(&mut self, command: Command) -> Result<Option<Response>, Exception> {
        if self.is_measured {
            return self.queue_command(command);
        }
        let client = self.client;
        observability::as_client(client.options(), |collector| match collector {
            Some(collector) => {
                collector.count_errors(client.connection(), || self.queue_command(command))
            }
            None => self.queue_command(command),
        })
    }

    /// `queueCommand($command)`.
    fn queue_command(&mut self, mut command: Command) -> Result<Option<Response>, Exception> {
        self.initialize()?;
        let response = match self.strategy.execute_command(&mut command, self.state)? {
            Reply::Bypass(response) => return Ok(Some(response)),
            Reply::Transaction(response) => response,
        };
        match response {
            Response::Status(status) if status.payload() == "QUEUED" => {
                self.commands.push_back(command);
                Ok(None)
            }
            Response::Error(error) => {
                if !self.state.is_executing() && !self.state.is_cas() {
                    self.abort_queued();
                    self.state.flag(MultiExecState::ABORTED);
                }
                Err(aborted(&error))
            }
            _ => {
                let message = "The server did not return a +QUEUED status response.";
                Err(self.protocol_error(message, &command))
            }
        }
    }

    /// `assertNotAborted()`.
    fn assert_not_aborted(&self) -> Result<(), Exception> {
        if self.state.is_aborted() {
            return Err(Exception::new(
                ExceptionClass::AbortedMultiExec,
                "The transaction has already been aborted, call discard() to start a new one.",
            ));
        }
        Ok(())
    }

    /// `abortQueuedTransaction()`: what it throws does not replace the
    /// failure that led to it.
    fn abort_queued(&mut self) {
        let _ = self.discard();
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
        self.assert_not_aborted()?;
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
        // The factory gives the keys their prefix.
        let command = self.client.create_command("WATCH", keys)?;
        let keys = command.arguments().values().cloned().collect();
        self.begin_turn();
        let response = self.as_client(|this| this.strategy.watch(keys))?;
        self.state.flag(MultiExecState::WATCH);
        Ok(response)
    }

    /// `multi()`: in check-and-set mode, `MULTI` ends the mode.
    ///
    /// # Errors
    ///
    /// What the command throws.
    pub fn multi(&mut self) -> Result<&mut Self, Exception> {
        self.as_client(|this| {
            this.initialize()?;
            if this.state.is_cas() {
                this.strategy.multi()?;
                this.state.unflag(MultiExecState::CAS);
            }
            Ok(())
        })?;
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
        if self.state.is_aborted() {
            return Ok(self);
        }
        self.state.unflag(MultiExecState::WATCH);
        if self.state.is_initialized() && !self.state.is_cas() {
            self.call("UNWATCH", Vec::new())?;
        } else {
            self.as_client(|this| this.strategy.unwatch())?;
        }
        Ok(self)
    }

    /// `discard()`: `DISCARD`, or `UNWATCH` in check-and-set mode or of a
    /// transaction that only watches keys.
    ///
    /// # Errors
    ///
    /// What the command throws; the transaction has ended then too.
    pub fn discard(&mut self) -> Result<&mut Self, Exception> {
        self.state.unflag(MultiExecState::ABORTED);
        let is_initialized = self.state.is_initialized();
        if !is_initialized && !self.state.is_watching() {
            return Ok(self);
        }
        let result = self.as_client(|this| {
            if !is_initialized || this.state.is_cas() {
                this.strategy.unwatch()
            } else {
                this.strategy.discard()
            }
        });
        self.reset();
        if is_initialized {
            self.state.flag(MultiExecState::DISCARDED);
        }
        self.turns = None;
        result?;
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
                self.abort_queued();
                return Err(Exception::new(
                    ExceptionClass::Client,
                    "Cannot execute a transaction block after using fluent interface.",
                ));
            }
        } else if self.attempts != 0 {
            self.abort_queued();
            return Err(Exception::new(
                ExceptionClass::Client,
                "Automatic retries are supported only when a callable block is provided.",
            ));
        }
        Ok(())
    }

    /// `execute($callable)`; other threads have their turn after it.
    fn run(&mut self, block: Option<Block<'_, Self>>) -> Result<Option<Vec<Response>>, Exception> {
        let client = self.client;
        let responses = observability::as_client(client.options(), |collector| match collector {
            Some(collector) if collector.tracks_operation("MULTI") => {
                self.is_measured = true;
                let operation = || self.run_in_turn(block);
                collector.measure_operation("MULTI", client.connection(), None, operation, |_| None)
            }
            _ => self.run_in_turn(block),
        });
        self.is_measured = false;
        self.turns = None;
        responses
    }

    fn run_in_turn(
        &mut self,
        mut block: Option<Block<'_, Self>>,
    ) -> Result<Option<Vec<Response>>, Exception> {
        self.assert_not_aborted()?;
        self.check_before_execution(block.is_some())?;
        let mut attempts = self.attempts;
        let (executed, mut commands) = loop {
            if let Some(block) = block.as_mut() {
                self.execute_transaction_block(&mut **block)?;
            }
            if self.commands.is_empty() {
                let is_open = self.state.is_initialized() && !self.state.is_cas();
                if self.state.is_watching() || is_open {
                    self.abort_queued();
                }
                return Ok(None);
            }
            let executed = self.strategy.execute_transaction();
            if matches!(&executed, Err(exception) if exception.class == ExceptionClass::Server) {
                self.reset();
            }
            let executed = executed?;
            let commands = mem::take(&mut self.commands);
            self.reset();
            if let Response::Error(error) = &executed {
                return Err(aborted(error));
            }
            let executed = executed.into_value();
            if matches!(executed, Value::Null | Value::Bool(false)) {
                let exception = Exception::new(
                    ExceptionClass::AbortedMultiExec,
                    "The current transaction has been aborted by the server.",
                );
                if attempts == 0 {
                    return Err(exception);
                }
                if let Some(collector) = observability::collector() {
                    collector.record_retry(&exception);
                }
                let again = attempts > 0;
                attempts -= 1;
                if again {
                    continue;
                }
            }
            break (executed, commands);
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
        let parameters = self.client.connection().connection_parameters();
        let is_resp2 = parameters.is_some_and(|parameters| parameters.is_resp2());
        if executed.len() != commands.len()
            && let Some(command) = commands.front()
        {
            let message = "EXEC returned an unexpected number of response items.";
            return Err(self.protocol_error(message, command));
        }
        let mut responses = Vec::new();
        for response in executed.values() {
            let response = Response::from_value(response.clone());
            if let Response::Error(error) = &response
                && self.exceptions
            {
                return Err(Exception::new(ExceptionClass::Server, error.message()));
            }
            let Some(command) = commands.pop_front() else {
                break;
            };
            responses.push(command.parse(response, is_resp2)?);
        }
        Ok(Some(responses))
    }

    /// `executeTransactionBlock($callable)`: an exception that is not one of
    /// the connection discards the transaction.
    fn execute_transaction_block(&mut self, block: Block<'_, Self>) -> Result<(), Exception> {
        self.state.flag(MultiExecState::INSIDEBLOCK);
        let result = block(self);
        if matches!(&result, Err(exception) if !exception.is_communication()) {
            self.abort_queued();
        }
        self.state.unflag(MultiExecState::INSIDEBLOCK);
        result
    }

    /// `onProtocolError($message, $command)`: a `ProtocolException` of the
    /// server for the command, which is disconnected.
    fn protocol_error(&self, message: &str, command: &Command) -> Exception {
        let class = ExceptionClass::Protocol;
        let connection = self.client.connection();
        if let Some(aggregate) = connection.as_aggregate() {
            return match aggregate.connection_by_command(command) {
                Ok(node) => Exception::communication(class, &*node, message, 0).handle(),
                Err(exception) => exception,
            };
        }
        if let Some(node) = connection.as_node() {
            return Exception::communication(class, node, message, 0).handle();
        }
        Exception::new(class, message)
    }
}

/// The `AbortedMultiExecException` for an error reply.
fn aborted(error: &Error) -> Exception {
    let previous = Exception::new(ExceptionClass::Server, error.message());
    Exception::new(ExceptionClass::AbortedMultiExec, error.message()).with_previous(previous)
}
