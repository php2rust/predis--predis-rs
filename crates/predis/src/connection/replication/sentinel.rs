//! Port of Predis\Connection\Replication\SentinelReplication: a master and
//! its replicas, which the servers of Redis Sentinel name.
//!
//! The Sentinels are asked one after the other until one answers. When a
//! server fails, all are forgotten and the Sentinels are asked again.
//!
//! Upstream: predis/predis src/Connection/Replication/SentinelReplication.php

use std::iter;
use std::sync::{Mutex, MutexGuard};

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, ops};

use super::{address, is_same, take};
use crate::command::Command;
use crate::connection::pool::{Picker, Pool};
use crate::connection::{
    AggregateConnection, Connection, Method, Node, NodeConnection, ReplicationConnection,
    Selection, SharedConnection, SharedFactory, SharedNode, aggregate, found, not_found,
};
use crate::exception::{Exception, ExceptionClass, same_node};
use crate::parameters::{Parameters, string_of, union};
use crate::php::{is, item, lock, named};
use crate::replication::ReplicationStrategy;
use crate::response::{Error, Response};
use crate::retry::{ExponentialBackoff, Retry};

/// `Predis\Connection\Replication\SentinelReplication`.
#[derive(Debug)]
pub struct SentinelReplication {
    service: String,
    factory: SharedFactory,
    strategy: Mutex<ReplicationStrategy>,
    nodes: Mutex<Nodes>,
    sentinels: Mutex<Sentinels>,
    settings: Mutex<Settings>,
    picker: Picker,
}

#[derive(Debug, Default)]
struct Nodes {
    master: Option<SharedNode>,
    slaves: Vec<SharedNode>,
    pool: Pool,
    current: Option<SharedNode>,
}

#[derive(Debug)]
struct Sentinels {
    all: Vec<Node>,
    /// The next one to ask.
    index: usize,
    connection: Option<SharedNode>,
}

#[derive(Debug, Clone, Copy)]
struct Settings {
    /// Seconds.
    timeout: f64,
    retry_limit: i64,
    /// Milliseconds.
    retry_wait: f64,
    updates_sentinels: bool,
}

/// `handleSentinelErrorResponse($sentinel, $error)`.
fn sentinel_error(sentinel: &SharedNode, error: &Error) -> Exception {
    let message = error.message();
    if error.error_type() == "IDONTKNOW" {
        return Exception::communication(ExceptionClass::Connection, &**sentinel, message, 0);
    }
    Exception::new(ExceptionClass::Server, message)
}

/// `$slave[$name]` of a map, or of a list of names and values.
fn field(slave: &Value, name: &str) -> Value {
    let Some(slave) = slave.as_array() else {
        return Value::Null;
    };
    if !matches!(slave.keys().next(), Some(Key::Int(_))) {
        return named(slave, name);
    }
    let mut values = slave.values();
    let mut found = Value::Null;
    while let (Some(key), Some(value)) = (values.next(), values.next()) {
        if is(key, name) {
            found = value.clone();
        }
    }
    found
}

/// `assertConnectionRole($connection, $role)`.
fn assert_role(connection: &SharedNode, role: &str) -> Result<(), Exception> {
    let retry = connection.parameters().required_retry()?;
    let command = Command::raw("ROLE", Vec::new());
    let response = retry.call_with_retry(|| connection.execute(&command), |_| Ok(()))?;
    let (class, message) = match response {
        Response::Error(error) => (ExceptionClass::Connection, error.message().to_owned()),
        response => {
            let actual = item(&response.into_value(), 0);
            if is(&actual, role) {
                return Ok(());
            }
            let (actual, id) = (string_of(&actual), connection.id());
            let message = format!("Expected {role} but got {actual} [{id}]");
            (ExceptionClass::Role, message)
        }
    };
    Err(Exception::communication(class, &**connection, message, 0))
}

impl SentinelReplication {
    /// `new SentinelReplication($service, $sentinels, $connectionFactory,
    /// $strategy)`; upstream's default is a new [`ReplicationStrategy`].
    pub fn new(
        service: impl Into<String>,
        sentinels: Vec<Node>,
        factory: SharedFactory,
        strategy: ReplicationStrategy,
    ) -> Self {
        Self {
            service: service.into(),
            factory,
            strategy: Mutex::new(strategy),
            nodes: Mutex::default(),
            sentinels: Mutex::new(Sentinels {
                all: sentinels,
                index: 0,
                connection: None,
            }),
            settings: Mutex::new(Settings {
                timeout: 0.1,
                retry_limit: 20,
                retry_wait: 1000.0,
                updates_sentinels: false,
            }),
            picker: Picker::default(),
        }
    }

    /// Takes the replicas with `picker` where upstream takes a random one.
    pub fn set_picker(&mut self, picker: Picker) {
        self.picker = picker;
    }

    /// `setSentinelTimeout($timeout)`: the seconds to connect to a Sentinel
    /// whose parameters have no `timeout` (0.1).
    pub fn set_sentinel_timeout(&self, timeout: f64) {
        lock(&self.settings).timeout = timeout;
    }

    /// `setRetryLimit($retry)`: how often a command that failed is sent
    /// again (20).
    pub fn set_retry_limit(&self, retry: i64) {
        lock(&self.settings).retry_limit = retry;
    }

    /// `setRetryWait($milliseconds)`: the time before the first retry (1000);
    /// it doubles with each.
    pub fn set_retry_wait(&self, milliseconds: f64) {
        lock(&self.settings).retry_wait = milliseconds;
    }

    /// `setUpdateSentinels($update)`: whether a Sentinel is asked for the
    /// other Sentinels before it is asked for the servers.
    pub fn set_update_sentinels(&self, update: bool) {
        lock(&self.settings).updates_sentinels = update;
    }

    /// `getReplicationStrategy()`, locked for this thread.
    pub fn strategy(&self) -> MutexGuard<'_, ReplicationStrategy> {
        lock(&self.strategy)
    }

    /// `$sentinels`: the Sentinels that are known.
    pub fn sentinels(&self) -> Vec<Node> {
        lock(&self.sentinels).all.clone()
    }

    fn settings(&self) -> Settings {
        *lock(&self.settings)
    }

    fn nodes(&self) -> MutexGuard<'_, Nodes> {
        lock(&self.nodes)
    }

    /// `wipeServerList()`.
    fn wipe(&self) {
        *self.nodes() = Nodes::default();
    }

    /// `createSentinelConnection($parameters)`. A Sentinel has no database,
    /// so it does not get the one of the default parameters, nor their
    /// password.
    fn create_sentinel(&self, sentinel: Node) -> Result<SharedNode, Exception> {
        let mut parameters = match sentinel {
            Node::Description(Value::String(uri)) => Parameters::parse(uri.as_bytes())?,
            Node::Description(Value::Array(parameters)) => parameters,
            sentinel => return sentinel.connection(&*self.factory),
        };
        parameters.insert("database", Value::Null);
        let is_set = |name| {
            let value = parameters.get(&Key::from(name));
            value.is_some_and(|value| !value.is_null())
        };
        let (has_password, has_timeout) = (is_set("password"), is_set("timeout"));
        if !has_password {
            parameters.insert("password", Value::Null);
        }
        if !has_timeout {
            parameters.insert("timeout", Value::Float(self.settings().timeout));
        }
        self.factory.create(&Value::Array(parameters))
    }

    /// `getSentinelConnection()`: the Sentinel in use, or the next one.
    ///
    /// # Errors
    ///
    /// A `ClientException` when all were tried, or what making the
    /// connection throws.
    pub fn sentinel_connection(&self) -> Result<SharedNode, Exception> {
        let mut sentinels = lock(&self.sentinels);
        if let Some(connection) = &sentinels.connection {
            return Ok(SharedNode::clone(connection));
        }
        let Some(sentinel) = sentinels.all.get(sentinels.index).cloned() else {
            sentinels.index = 0;
            return Err(Exception::new(
                ExceptionClass::Client,
                "No sentinel server available for autodiscovery.",
            ));
        };
        sentinels.index += 1;
        let connection = self.create_sentinel(sentinel)?;
        sentinels.connection = Some(SharedNode::clone(&connection));
        drop(sentinels);
        Ok(connection)
    }

    /// Asks a Sentinel, then the next one when the connection fails
    /// (`SENTINEL_QUERY:`).
    fn query<T>(&self, ask: impl Fn(&SharedNode) -> Result<T, Exception>) -> Result<T, Exception> {
        loop {
            let sentinel = self.sentinel_connection()?;
            match ask(&sentinel) {
                Err(Exception {
                    class: ExceptionClass::Connection | ExceptionClass::StreamInit,
                    ..
                }) => {
                    lock(&self.sentinels).connection = None;
                }
                answer => return answer,
            }
        }
    }

    /// `SENTINEL $subcommand $service`.
    fn ask(&self, sentinel: &SharedNode, subcommand: &str) -> Result<Response, Exception> {
        let arguments = [subcommand, &self.service].map(Value::from).to_vec();
        sentinel.execute(&Command::raw("SENTINEL", arguments))
    }

    /// `updateSentinels()`: asks a Sentinel for the others.
    ///
    /// # Errors
    ///
    /// The `ClientException` when no Sentinel answers.
    pub fn update_sentinels(&self) -> Result<(), Exception> {
        self.query(|sentinel| {
            let payload = self.ask(sentinel, "sentinels")?.into_value();
            // A Sentinel does not name itself.
            let own = sentinel.parameters().to_array().clone();
            let inherited = aggregate::inherited(sentinel.parameters(), &["role"]);
            let others = payload.as_array().into_iter().flat_map(PhpArray::values);
            let others = others.map(|other| {
                let other = address(item(other, 3), item(other, 5), "sentinel");
                union(&other, &inherited)
            });
            let all = iter::once(own).chain(others).map(Value::Array);
            let all = all.map(Node::Description).collect();
            let mut sentinels = lock(&self.sentinels);
            sentinels.all = all;
            sentinels.index = 0;
            drop(sentinels);
            Ok(())
        })
    }

    /// `querySentinel()`: asks for the Sentinels, the master and the
    /// replicas again.
    ///
    /// # Errors
    ///
    /// As [`ReplicationConnection::master`].
    pub fn query_sentinel(&self) -> Result<(), Exception> {
        self.wipe();
        self.update_sentinels()?;
        self.master()?;
        self.slaves()?;
        Ok(())
    }

    /// `querySentinelForMaster($sentinel, $service)`.
    fn query_master(&self, sentinel: &SharedNode) -> Result<PhpArray, Exception> {
        let payload = match self.ask(sentinel, "get-master-addr-by-name")? {
            Response::Error(error) => return Err(sentinel_error(sentinel, &error)),
            payload => payload.into_value(),
        };
        if payload.is_null() {
            let message = "ERR No such master with that name";
            return Err(Exception::new(ExceptionClass::Server, message));
        }
        Ok(address(item(&payload, 0), item(&payload, 1), "master"))
    }

    /// `querySentinelForSlaves($sentinel, $service)`: the replicas that are
    /// up.
    fn query_slaves(&self, sentinel: &SharedNode) -> Result<Vec<PhpArray>, Exception> {
        let mut payload = self.ask(sentinel, "replicas")?;
        if let Response::Error(error) = &payload {
            let message = error.message().to_ascii_lowercase();
            if message.contains("unknown sentinel subcommand") {
                payload = self.ask(sentinel, "slaves")?;
            }
        }
        let payload = match payload {
            Response::Error(error) => return Err(sentinel_error(sentinel, &error)),
            payload => payload.into_value(),
        };
        let is_up = |slave: &&Value| {
            let flags = string_of(&field(slave, "flags"));
            let mut flags = flags.split(',');
            !flags.any(|flag| ["s_down", "o_down", "disconnected"].contains(&flag))
                && !is(&field(slave, "master-link-status"), "err")
        };
        let slaves = payload.as_array().into_iter().flat_map(PhpArray::values);
        let slaves = slaves.filter(is_up);
        Ok(slaves
            .map(|slave| address(field(slave, "ip"), field(slave, "port"), "slave"))
            .collect())
    }

    /// The master, asked of a Sentinel when it is not known.
    fn find_master(&self) -> Result<SharedNode, Exception> {
        let known = self.nodes().master.clone();
        if let Some(master) = known {
            return Ok(master);
        }
        if self.settings().updates_sentinels {
            self.update_sentinels()?;
        }
        self.query(|sentinel| {
            let parameters = Value::Array(self.query_master(sentinel)?);
            let master = self.factory.create(&parameters)?;
            self.add(SharedNode::clone(&master));
            Ok(master)
        })
    }

    /// `pickSlave()`.
    fn pick_slave(&self) -> Result<Option<SharedNode>, Exception> {
        let mut slaves = self.slaves()?;
        if slaves.is_empty() {
            return Ok(None);
        }
        Ok(Some(slaves.swap_remove(self.picker.pick(slaves.len()))))
    }

    /// `getConnectionByRole($role)`: the master, a random replica or the
    /// Sentinel in use; `None` for another role.
    ///
    /// # Errors
    ///
    /// As [`ReplicationConnection::master`].
    pub fn connection_by_role(&self, role: &str) -> Result<Option<SharedNode>, Exception> {
        match role {
            "master" => self.find_master().map(Some),
            "slave" => self.pick_slave(),
            "sentinel" => self.sentinel_connection().map(Some),
            _ => Ok(None),
        }
    }

    fn set_current(&self, connection: &SharedNode) {
        self.nodes().current = Some(SharedNode::clone(connection));
    }

    /// `getConnectionInternal($command)`.
    fn choose(&self, command: &Command) -> Result<SharedNode, Exception> {
        let connection = if let Some(current) = self.current() {
            if is_same(self.nodes().master.as_ref(), &*current)
                || self.strategy().is_read_operation(command)?
            {
                return Ok(current);
            }
            self.find_master()?
        } else {
            let slave = if self.strategy().is_read_operation(command)? {
                self.pick_slave()?
            } else {
                None
            };
            slave.map_or_else(|| self.find_master(), Ok)?
        };
        self.set_current(&connection);
        Ok(connection)
    }

    /// `retryCommandOnFailure($command, $method)`.
    fn retry(&self, command: &Command, method: Method) -> Result<Response, Exception> {
        let parameters = aggregate::required(self.connection_parameters())?;
        let own;
        let retry = if parameters.is_retry_disabled() {
            let settings = self.settings();
            let base = ops::to_int(&Value::Float(settings.retry_wait * 1000.0));
            own = Retry::new(
                ExponentialBackoff::new(base, -1, false),
                settings.retry_limit,
            );
            &own
        } else {
            parameters.required_retry()?
        };
        retry.update_catchable_exceptions(&["Predis\\CommunicationException"]);
        retry.call_with_retry(
            || {
                let connection = self.connection_by_command(command)?;
                let response = method.call(&*connection, command)?;
                match &response {
                    Response::Error(error) if error.error_type() == "LOADING" => {
                        let class = ExceptionClass::Connection;
                        let message = error.message();
                        Err(Exception::communication(class, &*connection, message, 0))
                    }
                    _ => Ok(response),
                }
            },
            |exception| {
                self.wipe();
                if let Some(connection) = &exception.connection {
                    connection.disconnect();
                }
                Ok(())
            },
        )
    }
}

impl Connection for SentinelReplication {
    /// A random replica, or the master without one.
    fn connect(&self) -> Result<(), Exception> {
        let current = if let Some(current) = self.current() {
            current
        } else {
            let slave = self.pick_slave()?;
            let current = slave.map_or_else(|| self.find_master(), Ok)?;
            self.set_current(&current);
            current
        };
        current.connect()
    }

    fn disconnect(&self) {
        let nodes = self.nodes().pool.nodes();
        for node in nodes {
            node.disconnect();
        }
    }

    fn is_connected(&self) -> bool {
        self.current().is_some_and(|current| current.is_connected())
    }

    fn write_request(&self, command: &Command) -> Result<(), Exception> {
        self.retry(command, Method::WriteRequest).map(|_| ())
    }

    fn read_response(&self, command: &Command) -> Result<Response, Exception> {
        self.retry(command, Method::ReadResponse)
    }

    fn execute(&self, command: &Command) -> Result<Response, Exception> {
        self.retry(command, Method::ExecuteCommand)
    }

    fn write(&self, buffer: &[u8]) -> Result<(), Exception> {
        aggregate::write(self, buffer)
    }

    /// Those of the master, of a replica without one, or of a Sentinel.
    fn connection_parameters(&self) -> Option<Parameters> {
        let nodes = self.nodes();
        let server = nodes.master.as_ref().or_else(|| nodes.slaves.first());
        let parameters = server.map(|server| server.parameters().clone());
        drop(nodes);
        parameters.or_else(|| match lock(&self.sentinels).all.first()? {
            // A URI that is not one fails when the Sentinel is asked.
            Node::Description(value) => Parameters::create(value).ok(),
            Node::Parameters(parameters) => Some(parameters.clone()),
            Node::Connection(connection) => Some(connection.parameters().clone()),
        })
    }

    fn class(&self) -> &'static str {
        "Predis\\Connection\\Replication\\SentinelReplication"
    }

    fn as_aggregate(&self) -> Option<&dyn AggregateConnection> {
        Some(self)
    }

    fn as_replication(&self) -> Option<&dyn ReplicationConnection> {
        Some(self)
    }

    fn as_sentinel(&self) -> Option<&Self> {
        Some(self)
    }
    fn connection_by(
        &self,
        selector: &str,
        value: &Selection<'_>,
    ) -> Option<Result<Option<SharedConnection>, Exception>> {
        let node = match (selector, value) {
            ("id", _) => self.connection_by_id(&value.string()),
            ("role", _) => {
                let node = self.connection_by_role(&value.string());
                return Some(node.map(|node| node.map(|node| node as SharedConnection)));
            }
            ("command", Selection::Command(command)) => {
                let node = self.connection_by_command(command);
                return Some(node.map(|node| Some(node as SharedConnection)));
            }
            _ => return None,
        };
        found(node)
    }
}

impl AggregateConnection for SentinelReplication {
    /// The role is the parameter `role`: `master`, `sentinel`, or a replica
    /// with anything else.
    fn add(&self, connection: SharedNode) {
        let role = connection.parameters().string("role");
        if role.as_deref() == Some("sentinel") {
            lock(&self.sentinels).all.push(Node::Connection(connection));
            return;
        }
        let node = || SharedNode::clone(&connection);
        let mut nodes = self.nodes();
        if role.as_deref() == Some("master") {
            nodes.master = Some(node());
        } else {
            nodes.slaves.push(node());
        }
        nodes.pool.insert(connection.id(), node());
        nodes.current = None;
    }

    fn remove(&self, connection: &dyn NodeConnection) -> bool {
        let mut nodes = self.nodes();
        if is_same(nodes.master.as_ref(), connection) {
            nodes.master = None;
        } else if !take(&mut nodes.slaves, connection) {
            drop(nodes);
            let sentinels = &mut lock(&self.sentinels).all;
            let count = sentinels.len();
            sentinels.retain(
                |node| !matches!(node, Node::Connection(node) if same_node(&**node, connection)),
            );
            return sentinels.len() < count;
        }
        nodes.pool.remove(&connection.id());
        nodes.current = None;
        true
    }

    /// Asks a server that is not connected yet for its role.
    fn connection_by_command(&self, command: &Command) -> Result<SharedNode, Exception> {
        let connection = self.choose(command)?;
        if !connection.is_connected() {
            // Without replicas, the master reads too.
            let is_read = self.strategy().is_read_operation(command)?;
            let is_slave = is_read && !self.nodes().slaves.is_empty();
            let role = if is_slave { "slave" } else { "master" };
            assert_role(&connection, role).inspect_err(|exception| {
                if exception.class == ExceptionClass::Role {
                    connection.disconnect();
                    self.wipe();
                }
            })?;
        }
        Ok(connection)
    }

    fn connection_by_id(&self, id: &str) -> Option<SharedNode> {
        self.nodes().pool.get(id)
    }
}

impl ReplicationConnection for SentinelReplication {
    /// Connects to the server and disconnects from the one in use.
    fn switch_to(&self, connection: &SharedNode) -> Result<(), Exception> {
        let current = self.current();
        if is_same(current.as_ref(), &**connection) {
            return Ok(());
        }
        let nodes = self.nodes();
        let mut known = nodes.slaves.iter().chain(&nodes.master);
        let is_known = known.any(|node| is_same(Some(node), &**connection));
        drop(nodes);
        if !is_known {
            return Err(not_found());
        }
        connection.connect()?;
        if let Some(current) = current {
            current.disconnect();
        }
        self.set_current(connection);
        Ok(())
    }

    fn switch_to_master(&self) -> Result<(), Exception> {
        self.switch_to(&self.find_master()?)
    }

    fn switch_to_slave(&self) -> Result<(), Exception> {
        let slave = self.pick_slave()?.ok_or_else(|| {
            Exception::new(
                ExceptionClass::TypeError,
                "Predis\\Connection\\Replication\\SentinelReplication::switchTo(): Argument #1 ($connection) must be of type Predis\\Connection\\NodeConnectionInterface, null given",
            )
        })?;
        self.switch_to(&slave)
    }

    fn current(&self) -> Option<SharedNode> {
        self.nodes().current.clone()
    }

    fn master(&self) -> Result<Option<SharedNode>, Exception> {
        self.find_master().map(Some)
    }

    fn slaves(&self) -> Result<Vec<SharedNode>, Exception> {
        let known = self.nodes().slaves.clone();
        if !known.is_empty() {
            return Ok(known);
        }
        if self.settings().updates_sentinels {
            self.update_sentinels()?;
        }
        self.query(|sentinel| {
            for parameters in self.query_slaves(sentinel)? {
                self.add(self.factory.create(&Value::Array(parameters))?);
            }
            Ok(())
        })?;
        Ok(self.nodes().slaves.clone())
    }
}
