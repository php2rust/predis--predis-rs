//! Port of Predis\Observability\MetricsCollector.
//!
//! Upstream: predis/predis src/Observability/MetricsCollector.php

use std::collections::HashMap;
use std::sync::Mutex;
use std::thread::{self, ThreadId};
use std::time::Instant;
use std::{fmt, mem};

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, clock, ops, php_array};

use super::config::advisory;
use super::{CounterInterface, HistogramInterface, MeterInterface, MetricsConfig, metric_group};
use crate::VERSION;
use crate::command::Command;
use crate::connection::{NodeConnection, SharedConnection, SharedNode};
use crate::exception::{Exception, ExceptionClass};
use crate::parameters::string_of;
use crate::php::lock;
use crate::response::{Error, Response};

/// `MetricsCollector::METER_NAME`.
pub const METER_NAME: &str = "predis";

/// `MetricsCollector::AUTH_ERRORS`.
const AUTH_ERRORS: [&str; 4] = [
    "invalid password",
    "wrong number of arguments for 'auth' command",
    "auth <password> called without any password configured for the default user. are you sure your configuration is correct?",
    "client sent auth, but no password is set",
];
/// `MetricsCollector::NETWORK_ERRORS`.
const NETWORK_ERRORS: [&str; 2] = ["max number of clients reached", "problem with ldap service"];

/// What an operation failed with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cause {
    /// An error reply.
    Response(Error),
    /// An exception.
    Exception(Exception),
}

impl From<Error> for Cause {
    fn from(error: Error) -> Self {
        Self::Response(error)
    }
}

impl From<Exception> for Cause {
    fn from(exception: Exception) -> Self {
        Self::Exception(exception)
    }
}

/// `$exception instanceof ErrorInterface`: the message of the server.
fn message_of_server(exception: &Exception) -> Option<&str> {
    let is_reply = exception.class.is_a("Predis\\Response\\ErrorInterface");
    is_reply.then_some(&*exception.message)
}

impl Cause {
    /// The message of the server's reply: the error's own, or that of the
    /// reply which an exception was raised for.
    fn message_of_server(&self) -> Option<&str> {
        let exception = match self {
            Self::Response(error) => return Some(error.message()),
            Self::Exception(exception) => exception,
        };
        let previous = exception.previous.as_deref();
        previous
            .and_then(message_of_server)
            .or_else(|| message_of_server(exception))
    }

    /// `$error instanceof ErrorResponseInterface`.
    fn is_response(&self) -> bool {
        match self {
            Self::Response(_) => true,
            Self::Exception(exception) => message_of_server(exception).is_some(),
        }
    }

    /// `getConnection()` of a `CommunicationException`.
    fn connection(&self) -> Option<&SharedNode> {
        match self {
            Self::Exception(exception) if exception.is_communication() => {
                exception.connection.as_ref()
            }
            _ => None,
        }
    }
}

/// The operation in progress of one thread.
#[derive(Debug, Clone, Default)]
struct Operation {
    retry_attempts: i64,
    serving_node: Option<SharedNode>,
    command: Option<Command>,
    connection: Option<SharedConnection>,
}

/// What a thread has in the collector.
#[derive(Debug, Default)]
struct State {
    operation: Operation,
    retry_cause: Option<(Cause, Option<SharedNode>)>,
    client_attributes: PhpArray,
}

/// `Predis\Observability\MetricsCollector`.
pub struct MetricsCollector {
    config: MetricsConfig,
    operation_duration: Option<Box<dyn HistogramInterface>>,
    errors: Option<Box<dyn CounterInterface>>,
    connection_create_time: Option<Box<dyn HistogramInterface>>,
    pub_sub_messages: Option<Box<dyn CounterInterface>>,
    stream_lag: Option<Box<dyn HistogramInterface>>,
    states: Mutex<HashMap<ThreadId, State>>,
}

impl fmt::Debug for MetricsCollector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MetricsCollector")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

/// `$array + $other`.
fn add(array: &mut PhpArray, other: &PhpArray) {
    for (key, value) in other.iter() {
        if !array.contains_key(key) {
            array.insert(key.clone(), value.clone());
        }
    }
}

/// A key as text.
pub(super) fn text_of(key: &Key) -> String {
    String::from_utf8_lossy(&key.bytes()).into_owned()
}

/// `is_string($value) ? $value : null`, for the text of a stream's entry.
fn as_text(value: Option<&Value>) -> Option<String> {
    value
        .filter(|value| matches!(value, Value::String(_)))
        .map(string_of)
}

impl MetricsCollector {
    /// `new MetricsCollector($meter, $config)`.
    pub fn new(meter: &dyn MeterInterface, config: MetricsConfig) -> Self {
        let has = |group| config.is_group_enabled(group);
        Self {
            operation_duration: has(metric_group::COMMAND).then(|| {
                meter.create_histogram(
                    "db.client.operation.duration",
                    "s",
                    "Duration of operations as seen by the application, retries included.",
                    &advisory(config.buckets_operation_duration()),
                )
            }),
            connection_create_time: has(metric_group::CONNECTION_BASIC).then(|| {
                meter.create_histogram(
                    "db.client.connection.create_time",
                    "s",
                    "Time it took to create a new connection, handshake included.",
                    &advisory(config.buckets_connection_create_time()),
                )
            }),
            errors: has(metric_group::RESILIENCY).then(|| {
                meter.create_counter(
                    "redis.client.errors",
                    "{error}",
                    "Errors returned to the application or handled by the client.",
                )
            }),
            pub_sub_messages: has(metric_group::PUBSUB).then(|| {
                meter.create_counter(
                    "redis.client.pubsub.messages",
                    "{message}",
                    "Pub/Sub messages published and received.",
                )
            }),
            stream_lag: has(metric_group::STREAMING).then(|| {
                meter.create_histogram(
                    "redis.client.stream.lag",
                    "s",
                    "Time between the creation of a stream entry and its delivery to the application.",
                    &advisory(config.buckets_stream_processing_duration()),
                )
            }),
            config,
            states: Mutex::default(),
        }
    }

    /// The state of this thread, which is kept while it has something.
    fn with_state<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        let this = thread::current().id();
        let mut states = lock(&self.states);
        let state = states.entry(this).or_default();
        let result = f(state);
        let is_idle = state.operation.connection.is_none()
            && state.retry_cause.is_none()
            && state.client_attributes.is_empty();
        if is_idle {
            states.remove(&this);
        }
        drop(states);
        result
    }

    /// `getConfig()`.
    pub const fn config(&self) -> &MetricsConfig {
        &self.config
    }

    /// `setClientAttributes($attributes)`: what every metric of this thread
    /// has, until it is set again; gives what was there before.
    pub fn set_client_attributes(&self, attributes: PhpArray) -> PhpArray {
        self.with_state(|state| mem::replace(&mut state.client_attributes, attributes))
    }

    /// `buildAttributes($attributes)`.
    pub fn build_attributes(&self, attributes: &PhpArray) -> PhpArray {
        let mut all = self.with_state(|state| state.client_attributes.clone());
        add(&mut all, self.config.custom_attributes());
        add(&mut all, attributes);
        let shared = php_array![
            "db.system.name" => "redis",
            "redis.client.library" => format!("predis:{VERSION}"),
        ];
        add(&mut all, &shared);
        all
    }

    /// `recordCommandResponse($command, $response)`: a message that was
    /// published, or the entries of a stream.
    pub fn record_command_response(&self, command: &Command, response: &Response) {
        if matches!(response, Response::Error(_)) {
            return;
        }
        let channel = command.argument(0).map(string_of).unwrap_or_default();
        match command.id() {
            "PUBLISH" => self.record_pub_sub_message("out", &channel, false, None),
            "SPUBLISH" => self.record_pub_sub_message("out", &channel, true, None),
            "XREAD" | "XREADGROUP" => {
                if let Response::Value(Value::Array(streams)) = response {
                    self.record_stream_lag(command, streams);
                }
            }
            _ => {}
        }
    }

    /// `recordPubSubMessage($direction, $channel, $sharded,
    /// $clientAttributes)`.
    pub fn record_pub_sub_message(
        &self,
        direction: &str,
        channel: &str,
        is_sharded: bool,
        client_attributes: Option<&PhpArray>,
    ) {
        let Some(messages) = &self.pub_sub_messages else {
            return;
        };
        let mut attributes = php_array![
            "redis.client.pubsub.message.direction" => direction,
            "redis.client.pubsub.sharded" => is_sharded,
        ];
        if !self.config.hides_pubsub_channel_names() {
            attributes.insert("redis.client.pubsub.channel", Value::from(channel));
        }
        let outer = client_attributes
            .map(|attributes| self.set_client_attributes(PhpArray::clone(attributes)));
        let attributes = self.build_attributes(&attributes);
        if let Some(outer) = outer {
            self.set_client_attributes(outer);
        }
        let _ = messages.add(1, &attributes);
    }

    /// `recordStreamLag($command, $response)`.
    fn record_stream_lag(&self, command: &Command, streams: &PhpArray) {
        let Some(lag) = &self.stream_lag else {
            return;
        };
        let mut shared = PhpArray::new();
        if as_text(command.argument(0)).as_deref() == Some("GROUP") {
            let group = command.argument(1).map(string_of).unwrap_or_default();
            shared.insert("redis.client.stream.consumer_group", Value::from(group));
        }
        let now = clock::microtime();
        for (key, value) in streams.iter() {
            // Streams come as [name, entries] pairs, or as name => entries.
            let at = |index: i64| value.as_array().and_then(|pair| pair.get(&Key::Int(index)));
            let pair = match key {
                Key::Int(_) => as_text(at(0)),
                _ => None,
            };
            let (name, entries) = match pair {
                Some(name) => (name, at(1)),
                None => (text_of(key), Some(value)),
            };
            let mut attributes = shared.clone();
            if !self.config.hides_stream_names() {
                attributes.insert("redis.client.stream.name", Value::from(name));
            }
            let attributes = self.build_attributes(&attributes);
            let entries = entries.and_then(Value::as_array).cloned();
            for (key, entry) in entries.unwrap_or_default().iter() {
                // Entries come as [id, fields], or as id => fields.
                let id = match key {
                    Key::Int(_) => {
                        let id = entry.as_array().and_then(|entry| entry.get(&Key::Int(0)));
                        as_text(id)
                    }
                    _ => Some(text_of(key)),
                };
                // An id is "<milliseconds>-<sequence>".
                let milliseconds = id.map_or(0, |id| ops::to_int(&Value::from(id)));
                if milliseconds > 0 {
                    #[expect(
                        clippy::cast_precision_loss,
                        reason = "PHP divides the number as a float"
                    )]
                    let age = now - milliseconds as f64 / 1000.0;
                    if lag.record(age.max(0.0), &attributes).is_err() {
                        return;
                    }
                }
            }
        }
    }

    /// `tracksOperation($operation)`.
    pub fn tracks_operation(&self, operation: &str) -> bool {
        self.tracks_errors() || self.duration_of(operation).is_some()
    }

    fn duration_of(&self, operation: &str) -> Option<&dyn HistogramInterface> {
        let duration = self.operation_duration.as_deref()?;
        let is_tracked = duration.is_enabled() && self.config.should_track_command(operation);
        is_tracked.then_some(duration)
    }

    fn tracks_errors(&self) -> bool {
        self.errors
            .as_ref()
            .is_some_and(|errors| errors.is_enabled())
    }

    /// `startConnectionTimer()`.
    pub fn start_connection_timer(&self) -> Option<Instant> {
        let time = self.connection_create_time.as_ref()?;
        time.is_enabled().then(Instant::now)
    }

    /// `recordConnectionCreateTime($connection, $start)`.
    pub fn record_connection_create_time(&self, connection: &dyn NodeConnection, start: Instant) {
        let duration = start.elapsed().as_secs_f64();
        let Some(time) = &self.connection_create_time else {
            return;
        };
        let mut attributes = node_attributes(connection);
        attributes.remove(&Key::from("network.peer.address"));
        attributes.remove(&Key::from("network.peer.port"));
        let _ = time.record(duration, &self.build_attributes(&attributes));
    }

    /// `recordRetry($error)`: an operation is done again.
    pub fn record_retry(&self, error: &Exception) {
        let cause = self.with_state(|state| state.retry_cause.take());
        let (cause, node) = cause.unwrap_or_else(|| (error.clone().into(), None));
        self.record_internal_error(&cause, node);
        // Outside of an operation nothing would reset the count.
        self.with_state(|state| {
            if state.operation.connection.is_some() {
                state.operation.retry_attempts += 1;
            }
        });
    }

    /// `setRetryCause($error, $node)`: the reply that the exception of the
    /// next retry stands for.
    pub fn set_retry_cause(&self, error: impl Into<Cause>, node: Option<SharedNode>) {
        let cause = (error.into(), node);
        self.with_state(|state| state.retry_cause = Some(cause));
    }

    /// `recordInternalError($error, $node)`: an error that the client
    /// handles itself.
    pub fn record_internal_error(&self, error: &Cause, node: Option<SharedNode>) {
        let node = node.or_else(|| error.connection().cloned()).or_else(|| {
            let operation = self.with_state(|state| state.operation.clone());
            let connection = operation.connection.as_ref()?;
            self.resolve_node(connection, operation.command.as_ref(), Some(error))
        });
        self.record_error(error, node.as_ref(), true);
    }

    /// `recordReturnedError($error, $connection)`: an error that the
    /// application gets.
    pub fn record_returned_error(&self, error: &Cause, connection: &SharedConnection) {
        let node = self.resolve_node(connection, None, Some(error));
        self.record_error(error, node.as_ref(), false);
    }

    /// Runs `operation` as the one in progress, then puts back the one that
    /// was there.
    fn during<T>(&self, operation: Operation, run: impl FnOnce() -> T) -> T {
        struct Outer<'a>(&'a MetricsCollector, Operation);
        impl Drop for Outer<'_> {
            fn drop(&mut self) {
                let outer = mem::take(&mut self.1);
                self.0.with_state(|state| {
                    state.operation = outer;
                    // A cause that no retry followed is not that of a later
                    // one.
                    state.retry_cause = None;
                });
            }
        }
        let outer = self.with_state(|state| mem::replace(&mut state.operation, operation));
        let _outer = Outer(self, outer);
        run()
    }

    /// `countErrors($connection, $callback)`: the result of `callback`,
    /// whose exception is counted.
    ///
    /// # Errors
    ///
    /// The exception of `callback`.
    pub fn count_errors<T>(
        &self,
        connection: &SharedConnection,
        callback: impl FnOnce() -> Result<T, Exception>,
    ) -> Result<T, Exception> {
        let operation = Operation {
            connection: Some(SharedConnection::clone(connection)),
            ..Operation::default()
        };
        self.during(operation, || {
            callback().inspect_err(|exception| {
                self.record_returned_error(&exception.clone().into(), connection);
            })
        })
    }

    /// `setServingNode($node)`: the node of the operation in progress.
    pub fn set_serving_node(&self, node: SharedNode) {
        self.with_state(|state| state.operation.serving_node = Some(node));
    }

    /// `measureOperation($operation, $connection, $callback, $command)`:
    /// the result of `callback`; `error_of` gives the error reply that a
    /// result is.
    ///
    /// # Errors
    ///
    /// The exception of `callback`.
    pub fn measure_operation<T>(
        &self,
        name: &str,
        connection: &SharedConnection,
        command: Option<&Command>,
        callback: impl FnOnce() -> Result<T, Exception>,
        error_of: impl FnOnce(&T) -> Option<Error>,
    ) -> Result<T, Exception> {
        // The error of the EVAL that is sent after NOSCRIPT reaches the
        // application through EVALSHA, which counts it.
        let is_in_script = self.with_state(|state| {
            let outer = state.operation.command.as_ref();
            outer.is_some_and(|outer| outer.script_hash().is_some())
        });
        let counts_error = !(is_in_script && name == "EVAL");
        let operation = Operation {
            retry_attempts: 0,
            serving_node: None,
            command: command.cloned(),
            connection: Some(SharedConnection::clone(connection)),
        };
        self.during(operation, || {
            let start = Instant::now();
            let result = callback();
            let error = match &result {
                Ok(response) => error_of(response).map(Cause::Response),
                Err(exception) => Some(Cause::Exception(exception.clone())),
            };
            self.record_operation(name, start, connection, command, error, counts_error);
            result
        })
    }

    /// `recordOperation(...)`.
    fn record_operation(
        &self,
        name: &str,
        start: Instant,
        connection: &SharedConnection,
        command: Option<&Command>,
        error: Option<Cause>,
        counts_error: bool,
    ) {
        let duration = self.duration_of(name);
        if error.is_none() && duration.is_none() {
            return;
        }
        let time = start.elapsed().as_secs_f64();
        let mut node = self.resolve_node(connection, command, error.as_ref());
        let mut error = error;
        // No retry was left for the reported cause: the operation failed
        // because of it, not of the exception that says so.
        if error.is_some()
            && let Some((cause, node_of_cause)) = self.with_state(|state| state.retry_cause.clone())
        {
            error = Some(cause);
            node = node_of_cause;
        }
        if let Some(error) = &error
            && counts_error
        {
            self.record_error(error, node.as_ref(), false);
        }
        let Some(duration) = duration else {
            return;
        };
        let retry_attempts = self.with_state(|state| state.operation.retry_attempts);
        let mut attributes = php_array![
            "db.operation.name" => name,
            "redis.client.operation.retry_attempts" => retry_attempts,
        ];
        if let Some(node) = &node {
            add(&mut attributes, &node_attributes(&**node));
        }
        if let Some(error) = &error {
            add(&mut attributes, &error_attributes(error));
        }
        let _ = duration.record(time, &self.build_attributes(&attributes));
    }

    /// `recordError($error, $node, $internal)`.
    fn record_error(&self, error: &Cause, node: Option<&SharedNode>, is_internal: bool) {
        let Some(errors) = self.errors.as_ref().filter(|errors| errors.is_enabled()) else {
            return;
        };
        let retry_attempts = self.with_state(|state| state.operation.retry_attempts);
        let mut attributes = node.map_or_default(|node| node_attributes(&**node));
        add(&mut attributes, &error_attributes(error));
        let of_retries = php_array![
            "redis.client.errors.internal" => is_internal,
            "redis.client.operation.retry_attempts" => retry_attempts,
        ];
        add(&mut attributes, &of_retries);
        attributes.remove(&Key::from("db.namespace"));
        let _ = errors.add(1, &self.build_attributes(&attributes));
    }

    /// `resolveNode($connection, $command, $error)`: the node that served
    /// an operation.
    fn resolve_node(
        &self,
        connection: &SharedConnection,
        command: Option<&Command>,
        error: Option<&Cause>,
    ) -> Option<SharedNode> {
        if let Some(Cause::Exception(exception)) = error
            && exception.is_communication()
        {
            return exception.connection.clone();
        }
        if let Some(node) = connection.as_node() {
            return node.shared();
        }
        if let Some(replication) = connection.as_replication() {
            return replication.current();
        }
        let cluster = connection.as_cluster()?;
        let serving_node = || self.with_state(|state| state.operation.serving_node.clone());
        // A transaction runs on one node, which it says. A pipeline has
        // several.
        let Some(command) = command else {
            return serving_node();
        };
        // After a command that got a reply, an error too, the slot map has
        // the node that sent it, if the cluster did not say another one.
        if error.is_none_or(Cause::is_response) {
            return serving_node().or_else(|| cluster.connection_by_command(command).ok());
        }
        None
    }
}

/// `nodeAttributes($node)`.
fn node_attributes(node: &dyn NodeConnection) -> PhpArray {
    let parameters = node.parameters();
    let text = |name| parameters.get(name).cloned().unwrap_or_default();
    // The database that was selected when connecting.
    let database = parameters.get("database").map(string_of);
    let mut attributes = php_array!["db.namespace" => database.unwrap_or_else(|| "0".to_owned())];
    let mut address = text("host");
    let mut port = Some(ops::to_int(&text("port")));
    if parameters.string("scheme").as_deref() == Some("unix") {
        address = text("path");
        port = None;
    }
    attributes.insert("server.address", address.clone());
    if let Some(port) = port {
        attributes.insert("server.port", Value::Int(port));
    }
    // A connection that never opened has no other side: the address of the
    // parameters is the closest that is known.
    if let Some(peer) = node.peer_name() {
        let (host, peer_port) = match peer.rsplit_once(':') {
            Some((host, port)) => (
                host.trim_matches(['[', ']']),
                Some(ops::to_int(&Value::from(port))),
            ),
            None => (&*peer, None),
        };
        address = Value::from(host);
        port = peer_port;
    }
    attributes.insert("network.peer.address", address);
    if let Some(port) = port {
        attributes.insert("network.peer.port", Value::Int(port));
    }
    attributes
}

/// Whether the first word of an error is a code, as
/// `/^[A-Z][A-Z0-9_]{0,63}$/` says.
fn is_status_code(status: &str) -> bool {
    let is_part = |c: u8| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_';
    status.starts_with(|first: char| first.is_ascii_uppercase())
        && status.len() <= 64
        && status.bytes().all(is_part)
}

/// `errorAttributes($error)`.
fn error_attributes(error: &Cause) -> PhpArray {
    if let Some(message) = error.message_of_server() {
        let (status, rest) = message.split_once(' ').unwrap_or((message, ""));
        // The text of a generic error says more than its code.
        let text = (status == "ERR").then(|| rest.to_ascii_lowercase());
        let is_one_of = |errors: &[&str]| text.as_deref().is_some_and(|t| errors.contains(&t));
        let is_auth = ["NOAUTH", "WRONGPASS", "NOPERM"].contains(&status);
        let category = if is_auth || is_one_of(&AUTH_ERRORS) {
            "auth"
        } else if status == "LOADING" || is_one_of(&NETWORK_ERRORS) {
            "network"
        } else {
            "server"
        };
        let mut attributes = php_array![
            "error.type" => "ServerException",
            "redis.client.errors.category" => category,
        ];
        if is_status_code(status) {
            attributes.insert("db.response.status_code", Value::from(status));
        }
        return attributes;
    }
    let (Cause::Exception(Exception { class, .. }),) = (error,) else {
        return PhpArray::new();
    };
    let category =
        if class.is_a("Predis\\CommunicationException") || *class == ExceptionClass::StreamInit {
            "network"
        } else if class.is_a("Predis\\PredisException") {
            "server"
        } else {
            "other"
        };
    let name = class.name();
    php_array![
        "error.type" => name.rsplit('\\').next().unwrap_or(name),
        "redis.client.errors.category" => category,
    ]
}
