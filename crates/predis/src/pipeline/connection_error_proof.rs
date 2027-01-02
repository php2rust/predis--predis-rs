//! Port of Predis\Pipeline\ConnectionErrorProof: a pipeline that gives the
//! exceptions of a failed connection among its replies.
//!
//! Upstream: predis/predis src/Pipeline/ConnectionErrorProof.php

use std::collections::VecDeque;
use std::{fmt, iter};

use php2rs_compatibility_tools::value::Value;

use crate::client::ClientInterface;
use crate::command::Command;
use crate::connection::{ClusterConnection, NodeConnection, SharedConnection, SharedNode, Turns};
use crate::exception::{Exception, ExceptionClass};
use crate::observability;
use crate::response::Response;

/// A reply as the server gave it, or the exception of its connection.
type Reply = Result<Response, Exception>;

/// `Predis\Pipeline\ConnectionErrorProof`.
///
/// The replies are not parsed by their commands, as in PHP.
pub struct ConnectionErrorProof<'c, C: ClientInterface + ?Sized> {
    client: &'c C,
    queue: VecDeque<Command>,
    responses: Vec<Reply>,
    running: bool,
}

impl<C: ClientInterface + ?Sized> fmt::Debug for ConnectionErrorProof<'_, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConnectionErrorProof")
            .field("queue", &self.queue)
            .field("responses", &self.responses)
            .finish_non_exhaustive()
    }
}

/// The exception as a reply; one that is not of the connection is thrown.
const fn caught(exception: Exception) -> Result<Exception, Exception> {
    if exception.is_communication() {
        Ok(exception)
    } else {
        Err(exception)
    }
}

/// The exception of a node that failed before.
fn failure_of(failed: &[(SharedNode, Exception)], node: &SharedNode) -> Option<Exception> {
    let failure = failed
        .iter()
        .find(|(failed, _)| SharedNode::ptr_eq(failed, node));
    failure.map(|(_, exception)| exception.clone())
}

impl<'c, C: ClientInterface + ?Sized> ConnectionErrorProof<'c, C> {
    /// `new ConnectionErrorProof($client)`.
    pub const fn new(client: &'c C) -> Self {
        Self {
            client,
            queue: VecDeque::new(),
            responses: Vec::new(),
            running: false,
        }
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
    /// replies kept, or with `false` dropped. As upstream, the commands that
    /// were written to a server that failed stay queued.
    ///
    /// # Errors
    ///
    /// A `NotSupportedException` for a replication, or an exception that is
    /// not one of a connection.
    pub fn flush_pipeline(&mut self, send: bool) -> Result<&mut Self, Exception> {
        let result = self.flush(send);
        if result.is_err() {
            self.queue.clear();
        }
        result.map(|()| self)
    }

    fn flush(&mut self, send: bool) -> Result<(), Exception> {
        if send && !self.queue.is_empty() {
            let connection = SharedConnection::clone(self.client.connection());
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
    fn measured(&mut self, connection: &SharedConnection) -> Result<Vec<Reply>, Exception> {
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

    /// `executePipeline($connection, $commands)`.
    fn execute_pipeline(&mut self, connection: &SharedConnection) -> Result<Vec<Reply>, Exception> {
        let _turns = Turns::of_pipeline(connection, &self.queue)?;
        if let Some(node) = connection.as_node() {
            return self.execute_single_node(node);
        }
        if let Some(cluster) = connection.as_cluster() {
            return self.execute_cluster(cluster);
        }
        let class = connection.class();
        Err(Exception::new(
            ExceptionClass::NotSupported,
            format!("The connection class '{class}' is not supported."),
        ))
    }

    /// `execute()`: the queued commands are sent; the replies of all that
    /// were sent so far.
    ///
    /// # Errors
    ///
    /// A `ClientException` inside another `execute()`, or as
    /// [`Self::flush_pipeline`].
    pub fn execute(&mut self) -> Result<Vec<Reply>, Exception> {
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
    ) -> Result<Vec<Reply>, Exception> {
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

    /// `executeSingleNode($connection, $commands)`.
    fn execute_single_node(&mut self, node: &dyn NodeConnection) -> Result<Vec<Reply>, Exception> {
        let size = self.queue.len();
        let buffer = self.queue.iter().flat_map(Command::serialize_command);
        if let Err(exception) = node.write(&buffer.collect::<Vec<u8>>()) {
            let exception = caught(exception)?;
            return Ok(iter::repeat_n(Err(exception), size).collect());
        }
        let mut responses = Vec::new();
        while let Some(command) = self.queue.pop_front() {
            match node.read_response(&command) {
                Ok(response) => responses.push(Ok(response)),
                Err(exception) => {
                    responses.resize(size, Err(caught(exception)?));
                    break;
                }
            }
        }
        Ok(responses)
    }

    /// `executeCluster($connection, $commands)`: a node that failed is not
    /// used again, and its exception is the reply of each of its commands.
    /// The exception of a command that cannot be written is thrown.
    fn execute_cluster(
        &mut self,
        cluster: &dyn ClusterConnection,
    ) -> Result<Vec<Reply>, Exception> {
        let mut failed = Vec::<(SharedNode, Exception)>::new();
        for command in &self.queue {
            let node = cluster.connection_by_command(command)?;
            node.write(&command.serialize_command())?;
        }
        let mut responses = Vec::new();
        while let Some(command) = self.queue.pop_front() {
            let node = cluster.connection_by_command(&command)?;
            if let Some(exception) = failure_of(&failed, &node) {
                responses.push(Err(exception));
                continue;
            }
            responses.push(match node.read_response(&command) {
                Ok(response) => Ok(response),
                Err(exception) => {
                    let exception = caught(exception)?;
                    failed.push((node, exception.clone()));
                    Err(exception)
                }
            });
        }
        Ok(responses)
    }
}
