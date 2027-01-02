//! Port of Predis' pipelines: commands are queued, then sent together and
//! their replies read in one go.
//!
//! [`Kind::Atomic`] wraps them in `MULTI`/`EXEC` on one server,
//! [`Kind::FireAndForget`] sends them and reads no reply. PHP's subclasses
//! are kinds of the one [`Pipeline`], except [`ConnectionErrorProof`], whose
//! replies may be exceptions. The pipelines of the Relay extension are not
//! ported.
//!
//! A pipeline keeps the commands of other threads away from its servers
//! until it has read its replies.
//!
//! Upstream: predis/predis src/Pipeline/Pipeline.php src/Pipeline/Atomic.php src/Pipeline/FireAndForget.php

mod connection_error_proof;

use std::collections::VecDeque;
use std::fmt;

use php2rs_compatibility_tools::value::{Value, ops};

pub use self::connection_error_proof::ConnectionErrorProof;
use crate::client::ClientInterface;
use crate::command::Command;
use crate::connection::{SharedConnection, Turns, aggregate};
use crate::exception::{Exception, ExceptionClass};
use crate::response::{Error, Response};
use crate::retry::Retry;
use crate::{observability, php};

/// Which of Predis' pipeline classes a [`Pipeline`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `Predis\Pipeline\Pipeline`.
    Pipeline,
    /// `Predis\Pipeline\Atomic`: in a `MULTI`/`EXEC` transaction.
    Atomic,
    /// `Predis\Pipeline\FireAndForget`: no replies are read.
    FireAndForget,
}

impl Kind {
    /// The PHP class name.
    pub const fn class(self) -> &'static str {
        match self {
            Self::Pipeline => "Predis\\Pipeline\\Pipeline",
            Self::Atomic => "Predis\\Pipeline\\Atomic",
            Self::FireAndForget => "Predis\\Pipeline\\FireAndForget",
        }
    }
}

/// `Predis\Pipeline\Pipeline` and its subclasses.
pub struct Pipeline<'c, C: ClientInterface + ?Sized> {
    client: &'c C,
    kind: Kind,
    queue: VecDeque<Command>,
    responses: Vec<Response>,
    running: bool,
}

impl<C: ClientInterface + ?Sized> fmt::Debug for Pipeline<'_, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pipeline")
            .field("kind", &self.kind)
            .field("queue", &self.queue)
            .field("responses", &self.responses)
            .finish_non_exhaustive()
    }
}

impl<'c, C: ClientInterface + ?Sized> Pipeline<'c, C> {
    /// `new Pipeline($client)`: a pipeline that sends its commands together and
    /// reads their replies together.
    pub const fn new(client: &'c C) -> Self {
        Self::of_kind(client, Kind::Pipeline)
    }

    /// `new Atomic($client)`.
    ///
    /// # Errors
    ///
    /// A `ClientException` when the client's commands have no `MULTI`,
    /// `EXEC` or `DISCARD`.
    pub fn atomic(client: &'c C) -> Result<Self, Exception> {
        if !client
            .command_factory()?
            .supports(&["multi", "exec", "discard"])
        {
            return Err(Exception::new(
                ExceptionClass::Client,
                "'MULTI', 'EXEC' and 'DISCARD' are not supported by the current command factory.",
            ));
        }
        Ok(Self::of_kind(client, Kind::Atomic))
    }

    /// `new FireAndForget($client)`: a pipeline that does not read the replies.
    pub const fn fire_and_forget(client: &'c C) -> Self {
        Self::of_kind(client, Kind::FireAndForget)
    }

    const fn of_kind(client: &'c C, kind: Kind) -> Self {
        Self {
            client,
            kind,
            queue: VecDeque::new(),
            responses: Vec::new(),
            running: false,
        }
    }

    /// The class of the pipeline.
    pub const fn kind(&self) -> Kind {
        self.kind
    }

    /// `getClient()`.
    pub const fn client(&self) -> &'c C {
        self.client
    }

    /// `$pipeline->$method(...$arguments)`: the command is queued.
    ///
    /// # Errors
    ///
    /// The exception of a command that the client does not have.
    pub fn call(&mut self, method: &str, arguments: Vec<Value>) -> Result<&mut Self, Exception> {
        let command = self.client.create_command(method, arguments)?;
        Ok(self.execute_command(command))
    }

    /// `executeCommand($command)`: the command is queued.
    pub fn execute_command(&mut self, command: Command) -> &mut Self {
        self.queue.push_back(command);
        self
    }

    /// The commands that are queued.
    pub fn commands(&self) -> impl Iterator<Item = &Command> {
        self.queue.iter()
    }

    /// `flushPipeline($send)`: the queued commands are sent and their
    /// replies kept, or with `false` dropped.
    ///
    /// As upstream, a [`Kind::FireAndForget`] keeps its commands, and a
    /// pipeline that was sent again keeps those whose replies the first try
    /// did not read: a second flush of the same object sends them again.
    ///
    /// # Errors
    ///
    /// What sending them throws, after the connection is closed; the queue
    /// is empty then.
    pub fn flush_pipeline(&mut self, send: bool) -> Result<&mut Self, Exception> {
        let result = self.flush(send);
        if result.is_err() {
            self.queue.clear();
        }
        result.map(|()| self)
    }

    fn flush(&mut self, send: bool) -> Result<(), Exception> {
        if send && !self.queue.is_empty() {
            let connection = self.connection()?;
            let responses = self.measured(&connection);
            let responses = responses.inspect_err(|_| {
                if connection.is_connected() {
                    connection.disconnect();
                }
            })?;
            self.responses.extend(responses);
        } else {
            self.queue.clear();
        }
        Ok(())
    }

    /// Executes the pipeline, in the metrics if they have it.
    fn measured(&mut self, connection: &SharedConnection) -> Result<Vec<Response>, Exception> {
        observability::as_client(self.client.options(), |collector| match collector {
            Some(collector) if collector.tracks_operation("PIPELINE") => collector
                .measure_operation(
                    "PIPELINE",
                    connection,
                    None,
                    || self.execute_pipeline(connection),
                    |_| None,
                ),
            _ => self.execute_pipeline(connection),
        })
    }

    /// `execute()`: the queued commands are sent; the replies of all that
    /// were sent so far.
    ///
    /// # Errors
    ///
    /// A `ClientException` inside another `execute()`, or what sending
    /// the commands throws.
    pub fn execute(&mut self) -> Result<Vec<Response>, Exception> {
        self.execute_with(|_| Ok(()))
    }

    /// `execute($callable)`: the callable fills the pipeline, then the
    /// commands are sent.
    ///
    /// # Errors
    ///
    /// As [`Self::execute`], or what the callable gives.
    pub fn execute_with(
        &mut self,
        block: impl FnOnce(&mut Self) -> Result<(), Exception>,
    ) -> Result<Vec<Response>, Exception> {
        if self.running {
            return Err(Exception::new(
                ExceptionClass::Client,
                "The current pipeline context is already being executed.",
            ));
        }
        self.running = true;
        let result = block(self).and_then(|()| self.flush_pipeline(true).map(|_| ()));
        self.running = false;
        if result.is_err() {
            self.queue.clear();
        }
        result?;
        Ok(self.responses.clone())
    }

    /// `getConnection()`: a replication is switched to its master; an
    /// atomic pipeline takes only a single server.
    fn connection(&self) -> Result<SharedConnection, Exception> {
        let connection = SharedConnection::clone(self.client.connection());
        if self.kind == Kind::Atomic {
            if connection.as_node().is_none() {
                let class = self.kind.class();
                return Err(Exception::new(
                    ExceptionClass::Client,
                    format!("The class '{class}' does not support aggregate connections."),
                ));
            }
            return Ok(connection);
        }
        connection.switch_to_master()?;
        Ok(connection)
    }

    fn execute_pipeline(
        &mut self,
        connection: &SharedConnection,
    ) -> Result<Vec<Response>, Exception> {
        let parameters = aggregate::required(connection.connection_parameters())?;
        let retry = parameters.required_retry()?;
        let is_resp2 = parameters.get("protocol").map(ops::to_int) == Some(2);
        match self.kind {
            Kind::Pipeline => self.execute_plain(connection, retry, is_resp2),
            Kind::Atomic => self.execute_atomic(connection, retry, is_resp2),
            Kind::FireAndForget => {
                retry.call_with_retry(
                    || {
                        let _turns = Turns::of_pipeline(connection, &self.queue)?;
                        write(connection, &self.queue)
                    },
                    disconnect_failed,
                )?;
                connection.disconnect();
                Ok(Vec::new())
            }
        }
    }

    /// `executePipeline($connection, $commands)`.
    fn execute_plain(
        &mut self,
        connection: &SharedConnection,
        retry: &Retry,
        is_resp2: bool,
    ) -> Result<Vec<Response>, Exception> {
        if connection.is_replication() {
            retry.update_catchable_exceptions(&[ExceptionClass::Role.name()]);
        }
        let commands = self.queue.clone();
        let mut queue = Some(&mut self.queue);
        let exceptions = self.client.options().exceptions();
        retry.call_with_retry(
            || {
                let mut again = VecDeque::new();
                let queue = queue.take().unwrap_or_else(|| {
                    again.clone_from(&commands);
                    &mut again
                });
                execute_once(connection, queue, is_resp2, exceptions)
            },
            |exception| {
                if !exception.is_communication() && exception.class != ExceptionClass::StreamInit {
                    return Err(exception.clone());
                }
                if connection.as_aggregate().is_some() {
                    return on_aggregate_failure(connection, exception);
                }
                connection.disconnect();
                Ok(())
            },
        )
    }

    fn execute_atomic(
        &mut self,
        connection: &SharedConnection,
        retry: &Retry,
        is_resp2: bool,
    ) -> Result<Vec<Response>, Exception> {
        let factory = self.client.command_factory()?;
        let _turns = Turns::of_pipeline(connection, &self.queue)?;
        retry.call_with_retry(
            || {
                let multi = factory.create("multi", Vec::new())?;
                if let Response::Error(error) = connection.execute(&multi)? {
                    return Err(exception(connection, &error));
                }
                self.queue_commands(connection)
            },
            disconnect_failed,
        )?;
        let executed = connection.execute(&factory.create("exec", Vec::new())?)?;
        let executed = match executed {
            Response::Error(error) => return Err(exception(connection, &error)),
            Response::Value(Value::Null) => {
                return Err(Exception::new(
                    ExceptionClass::Client,
                    "The underlying transaction has been aborted by the server.",
                ));
            }
            Response::Value(Value::Array(executed)) => executed,
            other => return Err(not_countable(&other)),
        };
        let expected = self.queue.len();
        if executed.len() != expected {
            let received = executed.len();
            return Err(Exception::new(
                ExceptionClass::Client,
                format!("Invalid number of responses [expected {expected}, received {received}]."),
            ));
        }
        let mut responses = Vec::new();
        let exceptions = self.client.options().exceptions();
        for index in 0..expected {
            let Some(command) = self.queue.pop_front() else {
                break;
            };
            let response = php::at(&executed, i64::try_from(index).unwrap_or(i64::MAX));
            let response = match Response::from_value(response) {
                Response::Error(error) if exceptions => {
                    return Err(exception(connection, &error));
                }
                response => response,
            };
            responses.push(command.parse(response, is_resp2)?);
        }
        Ok(responses)
    }

    /// `queuePipeline($connection, $commands)`: an error ends the
    /// transaction.
    fn queue_commands(&self, connection: &SharedConnection) -> Result<(), Exception> {
        write(connection, &self.queue)?;
        for command in &self.queue {
            let Response::Error(error) = connection.read_response(command)? else {
                continue;
            };
            let factory = self.client.command_factory()?;
            let discard = factory.create("discard", Vec::new())?;
            if let Err(exception) = connection.execute(&discard) {
                if !exception.is_communication() {
                    return Err(exception);
                }
                disconnect_failed(&exception)?;
            }
            return Err(Exception::new(ExceptionClass::Server, error.message()));
        }
        Ok(())
    }
}

/// Disconnects the connection that a `CommunicationException` names.
#[expect(
    clippy::unnecessary_wraps,
    reason = "what a retry calls after a failure"
)]
fn disconnect_failed(exception: &Exception) -> Result<(), Exception> {
    if let Some(connection) = &exception.connection {
        connection.disconnect();
    }
    Ok(())
}

/// `writeToSingleNode()` and `writeToMultiNode()`: a server gets the
/// commands together, an aggregate gives each one to its server.
fn write(connection: &SharedConnection, commands: &VecDeque<Command>) -> Result<(), Exception> {
    let Some(aggregate) = connection.as_aggregate() else {
        let buffer = commands.iter().flat_map(Command::serialize_command);
        return connection.write(&buffer.collect::<Vec<u8>>());
    };
    commands.iter().try_for_each(|command| {
        let node = aggregate.connection_by_command(command)?;
        node.write(&command.serialize_command())
    })
}

/// `executePipelineInternal($connection, $commands)`.
#[expect(
    clippy::fn_params_excessive_bools,
    reason = "two properties of the PHP pipeline"
)]
fn execute_once(
    connection: &SharedConnection,
    commands: &mut VecDeque<Command>,
    is_resp2: bool,
    exceptions: bool,
) -> Result<Vec<Response>, Exception> {
    let _turns = Turns::of_pipeline(connection, &*commands)?;
    write(connection, commands)?;
    let mut responses = Vec::new();
    while let Some(command) = commands.pop_front() {
        let response = match connection.as_aggregate() {
            Some(aggregate) => {
                let node = aggregate.connection_by_command(&command)?;
                node.read_response(&command)?
            }
            None => connection.read_response(&command)?,
        };
        match response {
            Response::Error(error) if exceptions => return Err(exception(connection, &error)),
            response => responses.push(command.parse(response, is_resp2)?),
        }
    }
    let is_readonly = |response: &Response| matches!(response, Response::Error(error) if error.error_type() == "READONLY");
    if connection.is_replication() && responses.iter().any(is_readonly) {
        connection.disconnect();
    }
    Ok(responses)
}

/// `onAggregateConnectionFailCallback($connection, $e)`.
fn on_aggregate_failure(
    connection: &SharedConnection,
    exception: &Exception,
) -> Result<(), Exception> {
    connection.disconnect();
    if exception.class == ExceptionClass::Connection
        && let Some(node) = &exception.connection
    {
        node.disconnect();
        if let Some(aggregate) = connection.as_aggregate() {
            aggregate.remove(&**node);
        }
    }
    if exception.class == ExceptionClass::Role {
        connection.switch_to_master()?;
    }
    let is_down = [ExceptionClass::Connection, ExceptionClass::StreamInit];
    if is_down.contains(&exception.class)
        && let Some(cluster) = connection.as_redis_cluster()
        && cluster.uses_cluster_slots()
    {
        cluster.ask_slot_map(None)?;
    }
    Ok(())
}

/// `exception($connection, $response)`: the connection is closed, and the
/// error is thrown as a `ServerException`.
fn exception(connection: &SharedConnection, error: &Error) -> Exception {
    connection.disconnect();
    Exception::new(ExceptionClass::Server, error.message())
}

/// The `TypeError` of PHP's `count()` of a reply that is not an array.
fn not_countable(response: &Response) -> Exception {
    let given = match response {
        Response::Status(_) => "Predis\\Response\\Status".to_owned(),
        Response::Error(_) => "Predis\\Response\\Error".to_owned(),
        Response::Value(value) => value.debug_type(),
    };
    Exception::new(
        ExceptionClass::TypeError,
        format!("count(): Argument #1 ($value) must be of type Countable|array, {given} given"),
    )
}
