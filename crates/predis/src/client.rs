//! Port of Predis\Client.
//!
//! Commands by id (`__call()`), raw commands, and the contexts that the
//! client makes: pipelines, transactions, PUB/SUB and MONITOR consumers. A
//! list of connection parameters makes the aggregate connection of the
//! `cluster`, `replication` or `aggregate` option.
//!
//! PHP's `pipeline()`, `transaction()` and `pubSubLoop()` take their
//! options, a callable, or both; here each form is a method of its own.
//!
//! Upstream: predis/predis src/Client.php src/ClientInterface.php src/ClientContextInterface.php

use php2rs_compatibility_tools::value::{Key, PhpArray, Value};

use crate::command::container::Container;
use crate::command::{self, Command};
use crate::connection::{Node, Selection, SharedConnection};
use crate::consumer::pub_sub::{Consumer as PubSubConsumer, Message};
use crate::consumer::push::{Consumer as PushConsumer, PreLoopCallback};
use crate::exception::{Exception, ExceptionClass};
use crate::monitor::Consumer as MonitorConsumer;
use crate::observability::{self, MetricsCollector};
use crate::options::{Options, SharedOptions};
use crate::options::option::Aggregate;
use crate::pipeline::Pipeline;
use crate::response::{Error as ErrorResponse, Response};
use crate::transaction::MultiExec;

/// `Predis\ClientInterface`: what the pipelines, transactions, consumers,
/// iterators and command containers need of a client.
pub trait ClientInterface {
    /// `createCommand($commandID, $arguments)`.
    ///
    /// # Errors
    ///
    /// The exception of a command that the client does not have, or of an
    /// argument that the command refuses.
    fn create_command(&self, command_id: &str, arguments: Vec<Value>)
    -> Result<Command, Exception>;

    /// `executeCommand($command)`.
    ///
    /// # Errors
    ///
    /// The exception of a failed connection, or of an error reply.
    fn execute_command(&self, command: &Command) -> Result<Response, Exception>;

    /// `getOptions()`.
    fn options(&self) -> &Options;

    /// `getConnection()`.
    fn connection(&self) -> &SharedConnection;

    /// `getCommandFactory()`.
    ///
    /// # Errors
    ///
    /// The exception of an invalid `commands` option.
    fn command_factory(&self) -> Result<&command::factory::SharedFactory, Exception> {
        self.options().commands()
    }

    /// `$client->$commandID(...$arguments)`.
    ///
    /// # Errors
    ///
    /// As [`Self::create_command`] and [`Self::execute_command`].
    fn call(&self, command_id: &str, arguments: Vec<Value>) -> Result<Response, Exception> {
        let command = self.create_command(command_id, arguments)?;
        self.execute_command(&command)
    }

    /// `disconnect()`.
    fn disconnect(&self) {
        self.connection().disconnect();
    }
}

impl ClientInterface for Client {
    fn create_command(
        &self,
        command_id: &str,
        arguments: Vec<Value>,
    ) -> Result<Command, Exception> {
        Self::create_command(self, command_id, arguments)
    }

    fn execute_command(&self, command: &Command) -> Result<Response, Exception> {
        Self::execute_command(self, command)
    }

    fn options(&self) -> &Options {
        &self.options
    }

    fn connection(&self) -> &SharedConnection {
        &self.connection
    }

    fn call(&self, command_id: &str, arguments: Vec<Value>) -> Result<Response, Exception> {
        Self::call(self, command_id, arguments)
    }

    fn disconnect(&self) {
        Self::disconnect(self);
    }
}

/// `Predis\Client`: sends commands to one server, a cluster or a replication.
/// It connects with the first command. A clone uses the same connection
/// and options.
#[derive(Debug, Clone)]
pub struct Client {
    options: SharedOptions,
    connection: SharedConnection,
}

impl Client {
    /// `new Client($parameters, $options)`: `$parameters` is a URI, an
    /// array of parameters, a list of those for several servers, or `null`
    /// for the defaults; `$options` an array or `null`.
    ///
    /// # Errors
    ///
    /// The `InvalidArgumentException` of invalid parameters or options.
    pub fn new(parameters: &Value, options: &Value) -> Result<Self, Exception> {
        Self::with_options(parameters, Self::create_options(options)?)
    }

    /// `createOptions($options)`: an array, or `null` for the defaults.
    fn create_options(options: &Value) -> Result<Options, Exception> {
        match options {
            Value::Null => Ok(Options::default()),
            Value::Array(array) => Ok(Options::new(array)),
            _ => Err(Exception::new(
                ExceptionClass::InvalidArgument,
                "Invalid type for client options",
            )),
        }
    }

    /// `new Client($parameters, $options)` with options that are not all
    /// PHP values, such as a connection factory.
    ///
    /// # Errors
    ///
    /// As [`Self::new`].
    pub fn with_options(parameters: &Value, options: Options) -> Result<Self, Exception> {
        match parameters {
            Value::Array(nodes) if nodes.get(&Key::Int(0)).is_some_and(|n| !n.is_null()) => {
                let nodes = nodes.values().cloned().map(Node::from).collect();
                Self::with_nodes(nodes, options)
            }
            Value::Null | Value::String(_) | Value::Array(_) => {
                let connection = options.connections()?.create(parameters)?;
                options.commands()?;
                Ok(Self::from_connection(connection, options))
            }
            _ => Err(Exception::new(
                ExceptionClass::InvalidArgument,
                "Invalid type for connection parameters",
            )),
        }
    }

    /// `new Client($parameters, $options)` with a list of servers: the
    /// option `cluster`, `replication` or `aggregate` makes the connection.
    ///
    /// # Errors
    ///
    /// As [`Self::new`], or an `InvalidArgumentException` without one of
    /// these options.
    pub fn with_nodes(nodes: Vec<Node>, options: Options) -> Result<Self, Exception> {
        for option in [
            Aggregate::Cluster,
            Aggregate::Replication,
            Aggregate::Aggregate,
        ] {
            if options.defined(option.name())
                && let Some(initializer) = options.aggregate(option)?
            {
                let is_automatic = option != Aggregate::Aggregate;
                let connection = initializer.create(&options, nodes, is_automatic)?;
                options.commands()?;
                return Ok(Self::from_connection(connection, options));
            }
        }
        Err(Exception::new(
            ExceptionClass::InvalidArgument,
            "Array of connection parameters requires `cluster`, `replication` or `aggregate` client option",
        ))
    }

    /// `new Client($callable, $options)`: the callable makes the connection
    /// from the options.
    ///
    /// # Errors
    ///
    /// As [`Self::new`], or what the callable gives.
    pub fn with_initializer(
        initializer: impl FnOnce(&Options) -> Result<SharedConnection, Exception>,
        options: &Value,
    ) -> Result<Self, Exception> {
        let options = Self::create_options(options)?;
        let connection = initializer(&options)?;
        options.commands()?;
        Ok(Self::from_connection(connection, options))
    }

    /// `new Client($connection, $options)`: a client over an existing
    /// connection.
    pub fn from_connection(connection: SharedConnection, options: impl Into<SharedOptions>) -> Self {
        Self {
            options: options.into(),
            connection,
        }
    }

    /// `getOptions()`.
    pub fn options(&self) -> &Options {
        &self.options
    }

    /// `getCommandFactory()`.
    ///
    /// # Errors
    ///
    /// The exception of an invalid `commands` option.
    pub fn command_factory(&self) -> Result<&command::factory::SharedFactory, Exception> {
        self.options.commands()
    }

    /// `getConnection()`.
    pub const fn connection(&self) -> &SharedConnection {
        &self.connection
    }

    /// `getClientBy($selector, $value)`: a client over the connection of
    /// the aggregate that the selector finds (`id`, `key`, `slot`, `role`,
    /// `alias` or `command`), with the same options.
    ///
    /// # Errors
    ///
    /// An `InvalidArgumentException` for an unknown selector, one that the
    /// connection does not have, or no connection; or what the connection
    /// throws.
    pub fn client_by<'a>(
        &self,
        selector: &str,
        value: impl Into<Selection<'a>>,
    ) -> Result<Self, Exception> {
        let selector = selector.to_lowercase();
        if !["id", "key", "slot", "role", "alias", "command"].contains(&&*selector) {
            return Err(Exception::new(
                ExceptionClass::InvalidArgument,
                format!("Invalid selector type: `{selector}`"),
            ));
        }
        let value = value.into();
        let Some(connection) = self.connection.connection_by(&selector, &value) else {
            let class = self.connection.class();
            return Err(Exception::new(
                ExceptionClass::InvalidArgument,
                format!("Selecting connection by {selector} is not supported by {class}"),
            ));
        };
        let Some(connection) = connection? else {
            return Err(Exception::new(
                ExceptionClass::InvalidArgument,
                format!("Cannot find a connection by {selector} matching `{value}`"),
            ));
        };
        Ok(Self::from_connection(connection, self.options.clone()))
    }

    /// `connect()`.
    ///
    /// # Errors
    ///
    /// The `ConnectionException` of a failed connection.
    pub fn connect(&self) -> Result<(), Exception> {
        observability::as_client(&self.options, |_| self.connection.connect())
    }

    /// `disconnect()`.
    pub fn disconnect(&self) {
        self.connection.disconnect();
    }

    /// `quit()`: the same as `disconnect()`.
    pub fn quit(&self) {
        self.disconnect();
    }

    /// `isConnected()`.
    pub fn is_connected(&self) -> bool {
        self.connection.is_connected()
    }

    /// `pack($value)`: the value as it is, as only a Relay connection
    /// (not ported) packs values.
    #[expect(clippy::unused_self, reason = "a method of the client in PHP")]
    pub const fn pack(&self, value: Value) -> Value {
        value
    }

    /// `unpack($value)`: the value as it is, as [`Self::pack`].
    #[expect(clippy::unused_self, reason = "a method of the client in PHP")]
    pub const fn unpack(&self, value: Value) -> Value {
        value
    }

    /// `createCommand($commandID, $arguments)`: a command of the option
    /// `commands`, by default with its keys prefixed by the option
    /// `prefix`.
    ///
    /// # Errors
    ///
    /// The `ClientException` of an unregistered command.
    pub fn create_command(
        &self,
        command_id: &str,
        arguments: Vec<Value>,
    ) -> Result<Command, Exception> {
        self.options.commands()?.create(command_id, arguments)
    }

    /// `$client->$commandID(...$arguments)`.
    ///
    /// # Errors
    ///
    /// A `ClientException` for an unregistered command, a
    /// `ConnectionException`, or with the `exceptions` option a
    /// `ServerException` for an error reply.
    pub fn call(&self, command_id: &str, arguments: Vec<Value>) -> Result<Response, Exception> {
        let command = self.create_command(command_id, arguments)?;
        self.execute_command(&command)
    }

    /// `$client->$name`: a container of commands, such as `acl`.
    ///
    /// # Errors
    ///
    /// An `UnexpectedValueException` for a command without a container.
    pub fn container(&self, name: &str) -> Result<Container<'_, Self>, Exception> {
        Container::create(self, name)
    }

    /// `executeCommand($command)`: a reply that is not a status, an error
    /// or another response object is parsed by the command.
    ///
    /// # Errors
    ///
    /// As [`Self::call`].
    pub fn execute_command(&self, command: &Command) -> Result<Response, Exception> {
        observability::as_client(&self.options, |collector| {
            let Some(collector) = collector else {
                return self.send_command(command);
            };
            let response = self.measured(collector, command, || self.send_command(command))?;
            collector.record_command_response(command, &response);
            Ok(response)
        })
    }

    /// Runs the operation, in the metrics if they have it.
    fn measured(
        &self,
        collector: &MetricsCollector,
        command: &Command,
        operation: impl FnOnce() -> Result<Response, Exception>,
    ) -> Result<Response, Exception> {
        let id = command.id();
        if !collector.tracks_operation(id) {
            return operation();
        }
        let error_of = |response: &Response| match response {
            Response::Error(error) => Some(error.clone()),
            _ => None,
        };
        collector.measure_operation(id, &self.connection, Some(command), operation, error_of)
    }

    /// `sendCommand($command)`: a command that a server could not answer is
    /// sent again as often as the parameter `retry` says; an aggregate
    /// connection does so itself.
    fn send_command(&self, command: &Command) -> Result<Response, Exception> {
        let connection = &self.connection;
        let parameters = connection.connection_parameters().unwrap_or_default();
        let response = if connection.as_aggregate().is_some() {
            connection.execute(command)?
        } else {
            parameters.required_retry()?.call_with_retry(
                || connection.execute(command),
                |_| {
                    connection.disconnect();
                    Ok(())
                },
            )?
        };
        match response {
            Response::Error(error) => self.on_error_response(command, error),
            // A `protocol` that came as a string is not the number 2.
            response => command.parse(response, parameters.is_resp2()),
        }
    }

    /// `onErrorResponse($command, $response)`: a script that the server
    /// does not have (`NOSCRIPT`) is sent again as `EVAL`; another error
    /// is thrown with the `exceptions` option.
    fn on_error_response(
        &self,
        command: &Command,
        error: ErrorResponse,
    ) -> Result<Response, Exception> {
        if error.error_type() == "NOSCRIPT"
            && let Some(eval) = command.eval_command()
        {
            return match self.execute_command(&eval)? {
                response if response.is_response() => Ok(response),
                Response::Value(value) => Ok(Response::Value(command.parse_response(value)?)),
                response => Ok(response),
            };
        }
        if self.options.exceptions() {
            return Err(Exception::new(ExceptionClass::Server, error.message()));
        }
        Ok(Response::Error(error))
    }

    /// `executeRaw($arguments, &$error)`: the command as given, its reply
    /// as a string for a status or an error (with `$error` set).
    ///
    /// # Errors
    ///
    /// A `ConnectionException`.
    pub fn execute_raw(&self, arguments: &[Value]) -> Result<(Value, bool), Exception> {
        let Some((id, rest)) = arguments.split_first() else {
            return Ok((Value::Null, false));
        };
        let id = id
            .to_php_string()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let command = Command::raw(&id, rest.to_vec());
        let response = observability::as_client(&self.options, |collector| {
            let operation = || self.connection.execute(&command);
            match collector {
                Some(collector) => self.measured(collector, &command, operation),
                None => operation(),
            }
        })?;
        Ok(match response {
            Response::Value(v) => (v, false),
            Response::Status(s) => (Value::from(s.payload()), false),
            Response::Error(e) => (Value::from(e.message()), true),
        })
    }

    /// `$client->pipeline(function ($pipe) { ... })` with each command
    /// of the list: the commands sent together, then each reply. With the
    /// `exceptions` option an error reply throws a `ServerException`.
    ///
    /// # Errors
    ///
    /// A `ClientException` for an unregistered command (before anything
    /// is sent), a `ConnectionException`, or a `ServerException`.
    pub fn pipeline(&self, commands: Vec<(&str, Vec<Value>)>) -> Result<Vec<Response>, Exception> {
        self.pipeline_with(None, |pipe| {
            for (id, arguments) in commands {
                pipe.call(id, arguments)?;
            }
            Ok(())
        })
    }

    /// `$client->pipeline($options)`: a pipeline; the options `atomic`
    /// (in a transaction) and `fire-and-forget` (no replies) choose its
    /// kind.
    ///
    /// # Errors
    ///
    /// The `ClientException` of an atomic pipeline without `MULTI`,
    /// `EXEC` and `DISCARD`.
    pub fn create_pipeline(
        &self,
        options: Option<&PhpArray>,
    ) -> Result<Pipeline<'_, Self>, Exception> {
        let option = |name: &str| options.and_then(|options| options.get(&Key::from(name)));
        let is_set = |name: &str| option(name).is_some_and(Value::is_truthy);
        if is_set("atomic") {
            Pipeline::atomic(self)
        } else if is_set("fire-and-forget") {
            Ok(Pipeline::fire_and_forget(self))
        } else {
            Ok(Pipeline::new(self))
        }
    }

    /// `$client->pipeline($options, $callable)`: the callable fills the
    /// pipeline, then it is executed.
    ///
    /// # Errors
    ///
    /// As [`Self::create_pipeline`] and [`Pipeline::execute_with`].
    pub fn pipeline_with(
        &self,
        options: Option<&PhpArray>,
        block: impl FnOnce(&mut Pipeline<'_, Self>) -> Result<(), Exception>,
    ) -> Result<Vec<Response>, Exception> {
        self.create_pipeline(options)?.execute_with(block)
    }

    /// `$client->transaction($options)`: a `MULTI`/`EXEC` transaction.
    ///
    /// # Errors
    ///
    /// As [`MultiExec::new`].
    pub fn create_transaction(
        &self,
        options: Option<&PhpArray>,
    ) -> Result<MultiExec<'_, Self>, Exception> {
        MultiExec::new(self, options)
    }

    /// `$client->transaction($options, $callable)`: the callable fills the
    /// transaction, then it is executed; `None` for an empty one.
    ///
    /// # Errors
    ///
    /// As [`MultiExec::new`] and [`MultiExec::execute_with`].
    pub fn transaction_with(
        &self,
        options: Option<&PhpArray>,
        block: impl FnMut(&mut MultiExec<'_, Self>) -> Result<(), Exception>,
    ) -> Result<Option<Vec<Response>>, Exception> {
        self.create_transaction(options)?.execute_with(block)
    }

    /// `$client->pubSubLoop($options)`: a PUB/SUB consumer, subscribed to
    /// the channels of the options `subscribe` and `psubscribe`.
    ///
    /// # Errors
    ///
    /// As [`PubSubConsumer::new`].
    pub fn pub_sub(
        &self,
        options: Option<&PhpArray>,
    ) -> Result<PubSubConsumer<'_, Self>, Exception> {
        PubSubConsumer::new(self, options)
    }

    /// `$client->pubSubLoop($options, $callable)`: the callable gets each
    /// message until the consumer stops; when it gives `false` the
    /// consumer is stopped.
    ///
    /// # Errors
    ///
    /// As [`PubSubConsumer::new`], what reading a message throws, or what
    /// the callable gives.
    pub fn pub_sub_loop(
        &self,
        options: Option<&PhpArray>,
        mut callable: impl FnMut(&mut PubSubConsumer<'_, Self>, Message) -> Result<bool, Exception>,
    ) -> Result<(), Exception> {
        let mut consumer = self.pub_sub(options)?;
        consumer.rewind();
        while consumer.valid() {
            let message = consumer.current()?;
            if !callable(&mut consumer, message)? {
                consumer.stop(false)?;
            }
            consumer.advance();
        }
        Ok(())
    }

    /// `push($preLoopCallback)`: a consumer of the notifications that a
    /// server sends with the protocol 3; the callback is called first.
    ///
    /// # Errors
    ///
    /// What the callback throws.
    pub fn push(
        &self,
        pre_loop_callback: Option<PreLoopCallback<'_, Self>>,
    ) -> Result<PushConsumer<'_, Self>, Exception> {
        PushConsumer::new(self, pre_loop_callback)
    }

    /// `monitor()`: a consumer of what the server is sent.
    ///
    /// # Errors
    ///
    /// As [`MonitorConsumer::new`].
    pub fn monitor(&self) -> Result<MonitorConsumer<'_, Self>, Exception> {
        MonitorConsumer::new(self)
    }

    /// `getIterator()`: a client for each node of a cluster, or for the
    /// connection itself, by the node's `host:port`.
    ///
    /// # Errors
    ///
    /// What a cluster throws when it lists its nodes.
    pub fn clients(&self) -> Result<Vec<(String, Self)>, Exception> {
        let nodes = self.connection.nodes()?.into_iter();
        let clients = nodes.map(|node| {
            #[expect(
                clippy::redundant_closure_for_method_calls,
                reason = "a method of a trait object"
            )]
            let name = node
                .as_node()
                .map_or_else(|| node.class().to_owned(), |node| node.id());
            (name, Self::from_connection(node, self.options.clone()))
        });
        Ok(clients.collect())
    }
}
