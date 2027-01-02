//! Port of Predis\Connection\Replication\MasterSlaveReplication: a master
//! and replicas that the caller names, or that they name themselves (`INFO
//! REPLICATION`).
//!
//! The first command picks the server: a replica for one that only reads.
//! The connection stays there until a command that writes.
//!
//! Upstream: predis/predis src/Connection/Replication/MasterSlaveReplication.php

use std::sync::{Mutex, MutexGuard};

use php2rs_compatibility_tools::value::{PhpArray, Value};

use super::{address, is_same, take};
use crate::command::Command;
use crate::connection::pool::{Picker, Pool};
use crate::connection::{
    AggregateConnection, Connection, Method, NodeConnection, ReplicationConnection, Selection,
    SharedConnection, SharedFactory, SharedNode, aggregate, found, not_found,
};
use crate::exception::{Exception, ExceptionClass};
use crate::parameters::{Parameters, string_of, union};
use crate::php::lock;
use crate::replication::ReplicationStrategy;
use crate::response::Response;

/// `Predis\Connection\Replication\MasterSlaveReplication`.
#[derive(Debug, Default)]
pub struct MasterSlaveReplication {
    nodes: Mutex<Nodes>,
    strategy: Mutex<ReplicationStrategy>,
    discovery: Mutex<Discovery>,
    picker: Picker,
}

#[derive(Debug, Default)]
struct Nodes {
    master: Option<SharedNode>,
    slaves: Vec<SharedNode>,
    pool: Pool,
    aliases: Pool,
    current: Option<SharedNode>,
}

#[derive(Debug, Clone, Default)]
struct Discovery {
    factory: Option<SharedFactory>,
    is_automatic: bool,
}

fn client_exception(message: impl Into<String>) -> Exception {
    Exception::new(ExceptionClass::Client, message)
}

/// The replica of a line such as `slave0` of `INFO REPLICATION`:
/// `/ip=(?P<host>.*),port=(?P<port>\d+)/`.
fn slave_address(line: &str) -> Option<(&str, &str)> {
    let (_, line) = line.split_once("ip=")?;
    let mut ends = line.rmatch_indices(",port=");
    ends.find_map(|(end, separator)| {
        let port = &line[end + separator.len()..];
        let digits = port.len() - port.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        (digits > 0).then(|| (&line[..end], &port[..digits]))
    })
}

/// `handleInfoResponse($response)`.
#[derive(Debug)]
struct Info(Vec<(String, String)>);

impl Info {
    /// `INFO REPLICATION` of `connection`, whose role has to be `role`.
    fn of(connection: &SharedNode, role: &str) -> Result<Self, Exception> {
        let command = Command::raw("INFO", vec![Value::from("REPLICATION")]);
        let text = string_of(&connection.execute(&command)?.into_value());
        let lines = text.lines().filter_map(|line| line.split_once(':'));
        let info = Self(lines.map(|(k, v)| (k.to_owned(), v.to_owned())).collect());
        if info.get("role") != role {
            let other = if role == "master" { "slave" } else { "master" };
            let id = connection.id();
            return Err(client_exception(format!(
                "Role mismatch (expected {role}, got {other}) [{id}]"
            )));
        }
        Ok(info)
    }

    /// The last line with this name.
    fn get(&self, name: &str) -> &str {
        let mut lines = self.0.iter().rev();
        let line = lines.find(|(other, _)| other == name);
        line.map_or("", |(_, value)| value)
    }
}

impl MasterSlaveReplication {
    /// `new MasterSlaveReplication($strategy)`; upstream's default is a new
    /// [`ReplicationStrategy`].
    pub fn new(strategy: ReplicationStrategy) -> Self {
        Self {
            strategy: Mutex::new(strategy),
            ..Self::default()
        }
    }

    /// Takes the replicas with `picker` where upstream takes a random one.
    pub fn set_picker(&mut self, picker: Picker) {
        self.picker = picker;
    }

    /// `getReplicationStrategy()`, locked for this thread.
    pub fn strategy(&self) -> MutexGuard<'_, ReplicationStrategy> {
        lock(&self.strategy)
    }

    /// `setConnectionFactory($connectionFactory)`: makes the servers that
    /// [`Self::discover`] finds.
    pub fn set_connection_factory(&self, factory: SharedFactory) {
        lock(&self.discovery).factory = Some(factory);
    }

    /// `setAutoDiscovery($value)`: whether a server that fails is followed
    /// by [`Self::discover`].
    ///
    /// # Errors
    ///
    /// A `ClientException` without a connection factory.
    pub fn set_auto_discovery(&self, value: bool) -> Result<(), Exception> {
        let mut discovery = lock(&self.discovery);
        if discovery.factory.is_none() {
            return Err(client_exception(
                "Automatic discovery requires a connection factory",
            ));
        }
        discovery.is_automatic = value;
        drop(discovery);
        Ok(())
    }

    /// Whether a server that fails is followed by [`Self::discover`].
    pub fn auto_discovery(&self) -> bool {
        lock(&self.discovery).is_automatic
    }

    fn nodes(&self) -> MutexGuard<'_, Nodes> {
        lock(&self.nodes)
    }

    /// `getConnectionByAlias($alias)`.
    pub fn connection_by_alias(&self, alias: &str) -> Option<SharedNode> {
        self.nodes().aliases.get(alias)
    }

    /// `getConnectionByRole($role)`: the master, or a random replica.
    pub fn connection_by_role(&self, role: &str) -> Option<SharedNode> {
        match role {
            "master" => self.nodes().master.clone(),
            "slave" => self.pick_slave(),
            _ => None,
        }
    }

    /// `pickSlave()`.
    fn pick_slave(&self) -> Option<SharedNode> {
        let nodes = self.nodes();
        if nodes.slaves.is_empty() {
            return None;
        }
        let index = self.picker.pick(nodes.slaves.len());
        nodes.slaves.get(index).map(SharedNode::clone)
    }

    /// `getMasterOrDie()`.
    fn master_or_die(&self) -> Result<SharedNode, Exception> {
        let master = self.nodes().master.clone();
        master.ok_or_else(|| {
            Exception::new(
                ExceptionClass::MissingMaster,
                "No master server available for replication",
            )
        })
    }

    fn set_current(&self, connection: &SharedNode) {
        self.nodes().current = Some(SharedNode::clone(connection));
    }

    /// What a new server takes from the one that named it.
    fn with_inherited(parameters: &PhpArray, connection: &SharedNode) -> Value {
        let inherited = aggregate::inherited(connection.parameters(), &["role"]);
        Value::Array(union(parameters, &inherited))
    }

    /// `discover()`: asks the master for its replicas, or a replica for the
    /// master first. A server that fails is removed, and the next is asked.
    ///
    /// # Errors
    ///
    /// A `ClientException` without a connection factory or without servers,
    /// or when a server has another role.
    pub fn discover(&self) -> Result<(), Exception> {
        let factory = lock(&self.discovery).factory.clone();
        let factory =
            factory.ok_or_else(|| client_exception("Discovery requires a connection factory"))?;
        loop {
            let master = self.nodes().master.clone();
            let (connection, discovered) = if let Some(master) = master {
                let discovered = self.discover_from_master(&master, &factory);
                (master, discovered)
            } else if let Some(slave) = self.pick_slave() {
                let discovered = self.discover_from_slave(&slave, &factory);
                (slave, discovered)
            } else {
                return Err(client_exception("No connection available for discovery"));
            };
            match discovered {
                Err(exception) if exception.class == ExceptionClass::Connection => {
                    self.remove(&*connection);
                }
                discovered => return discovered,
            }
        }
    }

    fn discover_from_master(
        &self,
        connection: &SharedNode,
        factory: &SharedFactory,
    ) -> Result<(), Exception> {
        let info = Info::of(connection, "master")?;
        self.nodes().slaves.clear();
        for (name, value) in &info.0 {
            if name.starts_with("slave")
                && let Some((host, port)) = slave_address(value)
            {
                let parameters = address(Value::from(host), Value::from(port), "slave");
                self.add(factory.create(&Self::with_inherited(&parameters, connection))?);
            }
        }
        Ok(())
    }

    fn discover_from_slave(
        &self,
        connection: &SharedNode,
        factory: &SharedFactory,
    ) -> Result<(), Exception> {
        let info = Info::of(connection, "slave")?;
        let (host, port) = (info.get("master_host"), info.get("master_port"));
        let parameters = address(Value::from(host), Value::from(port), "master");
        let master = factory.create(&Self::with_inherited(&parameters, connection))?;
        self.add(SharedNode::clone(&master));
        self.discover_from_master(&master, factory)
    }

    /// Runs the command on the server for it; a server that is still
    /// loading its data counts as one that failed.
    fn run(&self, command: &Command, method: Method) -> Result<Response, Exception> {
        let connection = self.connection_by_command(command)?;
        let response = method.call(&*connection, command)?;
        if let Response::Error(error) = &response
            && error.error_type() == "LOADING"
        {
            let id = connection.id();
            let message = format!("Redis is loading the dataset in memory [{id}]");
            let class = ExceptionClass::Connection;
            return Err(Exception::communication(class, &*connection, message, 0));
        }
        Ok(response)
    }

    /// `onFailCallback($exception)`: what makes another try possible, or the
    /// exception again.
    fn on_failure(&self, exception: &Exception) -> Result<(), Exception> {
        let is_automatic = self.auto_discovery();
        match (exception.class, &exception.connection) {
            (ExceptionClass::Connection, Some(connection)) => {
                connection.disconnect();
                // A read does not go on to a replica when the master fails,
                // unless the servers are discovered.
                if is_same(self.nodes().master.as_ref(), &**connection) && !is_automatic {
                    return Err(exception.clone());
                }
                self.remove(&**connection);
                let nodes = self.nodes();
                let is_empty = nodes.slaves.is_empty() && nodes.master.is_none();
                drop(nodes);
                if is_empty {
                    return Err(exception.clone());
                }
            }
            (ExceptionClass::MissingMaster, _) if is_automatic => {}
            (ExceptionClass::Timeout, Some(connection)) => {
                connection.disconnect();
                return Ok(());
            }
            _ => return Err(exception.clone()),
        }
        if is_automatic {
            self.discover()?;
        }
        Ok(())
    }

    /// `retryCommandOnFailure($command, $method)`.
    fn retry(&self, command: &Command, method: Method) -> Result<Response, Exception> {
        let parameters = aggregate::required(self.connection_parameters())?;
        if !parameters.is_retry_disabled() {
            let retry = parameters.required_retry()?;
            retry.update_catchable_exceptions(&[ExceptionClass::MissingMaster.name()]);
            return retry.call_with_retry(
                || self.run(command, method),
                |exception| self.on_failure(exception),
            );
        }
        loop {
            match self.run(command, method) {
                Err(exception) if exception.class != ExceptionClass::Timeout => {
                    self.on_failure(&exception)?;
                }
                response => return response,
            }
        }
    }
}

impl Connection for MasterSlaveReplication {
    /// A random replica, or the master without one.
    fn connect(&self) -> Result<(), Exception> {
        let current = self.current().or_else(|| self.pick_slave());
        let current = current.or_else(|| self.nodes().master.clone());
        let current =
            current.ok_or_else(|| client_exception("No available connection for replication"))?;
        self.set_current(&current);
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

    /// Those of the master, or of a replica without one.
    fn connection_parameters(&self) -> Option<Parameters> {
        let master = self.nodes().master.clone();
        let node = master.or_else(|| self.pick_slave())?;
        Some(node.parameters().clone())
    }

    fn class(&self) -> &'static str {
        "Predis\\Connection\\Replication\\MasterSlaveReplication"
    }

    fn as_aggregate(&self) -> Option<&dyn AggregateConnection> {
        Some(self)
    }

    fn as_replication(&self) -> Option<&dyn ReplicationConnection> {
        Some(self)
    }
    fn connection_by(
        &self,
        selector: &str,
        value: &Selection<'_>,
    ) -> Option<Result<Option<SharedConnection>, Exception>> {
        let node = match (selector, value) {
            ("id", _) => self.connection_by_id(&value.string()),
            ("alias", _) => self.connection_by_alias(&value.string()),
            ("role", _) => self.connection_by_role(&value.string()),
            ("command", Selection::Command(command)) => {
                let node = self.connection_by_command(command);
                return Some(node.map(|node| Some(node as SharedConnection)));
            }
            _ => return None,
        };
        found(node)
    }
}

impl AggregateConnection for MasterSlaveReplication {
    /// The role is the parameter `role`: `master`, or a replica with
    /// anything else.
    fn add(&self, connection: SharedNode) {
        let parameters = connection.parameters();
        let is_master = parameters.string("role").as_deref() == Some("master");
        let alias = parameters.string("alias");
        let node = || SharedNode::clone(&connection);
        let mut nodes = self.nodes();
        if is_master {
            nodes.master = Some(node());
        } else {
            nodes.slaves.push(node());
        }
        if let Some(alias) = alias {
            nodes.aliases.insert(alias, node());
        }
        nodes.pool.insert(connection.id(), node());
        nodes.current = None;
    }

    fn remove(&self, connection: &dyn NodeConnection) -> bool {
        let mut nodes = self.nodes();
        if is_same(nodes.master.as_ref(), connection) {
            nodes.master = None;
        } else if !take(&mut nodes.slaves, connection) {
            return false;
        }
        nodes.pool.remove(&connection.id());
        let alias = connection.parameters().get("alias");
        if let Some(alias) = alias.filter(|alias| Value::is_truthy(alias)) {
            nodes.aliases.remove(&string_of(alias));
        }
        nodes.current = None;
        true
    }

    fn connection_by_command(&self, command: &Command) -> Result<SharedNode, Exception> {
        let Some(current) = self.current() else {
            let slave = if self.strategy().is_read_operation(command)? {
                self.pick_slave()
            } else {
                None
            };
            let current = slave.map_or_else(|| self.master_or_die(), Ok)?;
            self.set_current(&current);
            return Ok(current);
        };
        let master = self.master_or_die()?;
        if is_same(Some(&current), &*master) {
            return Ok(master);
        }
        if !self.strategy().is_read_operation(command)? || self.nodes().slaves.is_empty() {
            self.set_current(&master);
            return Ok(master);
        }
        Ok(current)
    }

    fn connection_by_id(&self, id: &str) -> Option<SharedNode> {
        self.nodes().pool.get(id)
    }
}

impl ReplicationConnection for MasterSlaveReplication {
    fn switch_to(&self, connection: &SharedNode) -> Result<(), Exception> {
        let mut nodes = self.nodes();
        let known = nodes.slaves.iter().chain(&nodes.master);
        let known = known.chain(&nodes.current);
        if !known
            .into_iter()
            .any(|node| is_same(Some(node), &**connection))
        {
            return Err(not_found());
        }
        nodes.current = Some(SharedNode::clone(connection));
        drop(nodes);
        Ok(())
    }

    fn switch_to_master(&self) -> Result<(), Exception> {
        let connection = self.connection_by_role("master");
        self.switch_to(&connection.ok_or_else(not_found)?)
    }

    fn switch_to_slave(&self) -> Result<(), Exception> {
        let connection = self.connection_by_role("slave");
        self.switch_to(&connection.ok_or_else(not_found)?)
    }

    fn current(&self) -> Option<SharedNode> {
        self.nodes().current.clone()
    }

    fn master(&self) -> Result<Option<SharedNode>, Exception> {
        Ok(self.nodes().master.clone())
    }

    fn slaves(&self) -> Result<Vec<SharedNode>, Exception> {
        Ok(self.nodes().slaves.clone())
    }
}
