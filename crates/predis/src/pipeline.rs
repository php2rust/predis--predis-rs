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

use php2rs_compatibility_tools::value::{Key, Value};

pub use self::connection_error_proof::ConnectionErrorProof;
use crate::client::ClientInterface;
use crate::command::Command;
use crate::connection::{SharedConnection, Turns};
use crate::exception::{Exception, ExceptionClass};
use crate::response::{Error, Response};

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
    /// # Errors
    ///
    /// What sending them throws; the commands whose replies were not read
    /// stay queued.
    pub fn flush_pipeline(&mut self, send: bool) -> Result<&mut Self, Exception> {
        if send && !self.queue.is_empty() {
            let connection = self.connection()?;
            let _turns = Turns::of_pipeline(&connection, &self.queue)?;
            let responses = self.execute_pipeline(&connection)?;
            self.responses.extend(responses);
        } else {
            self.queue.clear();
        }
        Ok(self)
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
        match self.kind {
            Kind::Pipeline => self.execute_plain(connection),
            Kind::Atomic => self.execute_atomic(connection),
            Kind::FireAndForget => {
                while let Some(command) = self.queue.pop_front() {
                    connection.write_request(&command)?;
                }
                connection.disconnect();
                Ok(Vec::new())
            }
        }
    }

    fn execute_plain(&mut self, connection: &SharedConnection) -> Result<Vec<Response>, Exception> {
        for command in &self.queue {
            connection.write_request(command)?;
        }
        let mut responses = Vec::new();
        let exceptions = self.client.options().exceptions();
        while let Some(command) = self.queue.pop_front() {
            let response = connection.read_response(&command)?;
            responses.push(on_response(connection, &command, response, exceptions)?);
        }
        Ok(responses)
    }

    fn execute_atomic(
        &mut self,
        connection: &SharedConnection,
    ) -> Result<Vec<Response>, Exception> {
        let factory = self.client.command_factory()?;
        connection.execute(&factory.create("multi", Vec::new())?)?;
        for command in &self.queue {
            connection.write_request(command)?;
        }
        for command in &self.queue {
            if let Response::Error(error) = connection.read_response(command)? {
                connection.execute(&factory.create("discard", Vec::new())?)?;
                return Err(Exception::new(ExceptionClass::Server, error.message()));
            }
        }
        let executed = connection.execute(&factory.create("exec", Vec::new())?)?;
        let executed = match executed {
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
            let key = Key::Int(i64::try_from(index).unwrap_or(i64::MAX));
            let response = Response::from_value(executed.get(&key).cloned().unwrap_or_default());
            responses.push(on_response(connection, &command, response, exceptions)?);
        }
        Ok(responses)
    }
}

/// A reply of the pipeline: parsed by its command unless it is a response
/// object; an error is thrown with the `exceptions` option, after the
/// connection is closed.
fn on_response(
    connection: &SharedConnection,
    command: &Command,
    response: Response,
    exceptions: bool,
) -> Result<Response, Exception> {
    match response {
        Response::Error(error) if exceptions => Err(exception(connection, &error)),
        response if response.is_response() => Ok(response),
        Response::Value(value) => Ok(Response::Value(command.parse_response(value)?)),
        response => Ok(response),
    }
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
