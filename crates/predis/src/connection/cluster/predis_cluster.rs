//! Port of Predis\Connection\Cluster\PredisCluster: servers that do not
//! know of each other; the client gives each key its server.
//!
//! Upstream: predis/predis src/Connection/Cluster/PredisCluster.php

use std::fmt;
use std::sync::{Mutex, MutexGuard};

use php2rs_compatibility_tools::value::{Value, ops};

use crate::cluster::{Distributor, HashRing, PredisStrategy, Strategy};
use crate::command::Command;
use crate::connection::pool::Pool;
use crate::connection::{
    AggregateConnection, ClusterConnection, Connection, NodeConnection, Selection,
    SharedConnection, SharedNode, aggregate, found,
};
use crate::exception::{Exception, ExceptionClass, same_node};
use crate::parameters::{Parameters, string_of};
use crate::php::lock;
use crate::response::Response;

/// A node of the ring of a [`PredisCluster`], equal only to itself.
#[derive(Debug, Clone)]
pub struct RingNode(SharedNode);

impl PartialEq for RingNode {
    fn eq(&self, other: &Self) -> bool {
        same_node(&*self.0, &*other.0)
    }
}

impl fmt::Display for RingNode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.id())
    }
}

/// `Predis\Connection\Cluster\PredisCluster`.
#[derive(Debug)]
pub struct PredisCluster<D = HashRing<RingNode>> {
    nodes: Mutex<Nodes>,
    strategy: Mutex<PredisStrategy<D>>,
    parameters: Parameters,
}

#[derive(Debug, Default)]
struct Nodes {
    pool: Pool,
    aliases: Pool,
}

impl<D: Distributor<Node = RingNode>> PredisCluster<D> {
    /// `new PredisCluster($parameters, $strategy)`; upstream's default is a
    /// new [`PredisStrategy`] over a [`HashRing`].
    pub fn new(parameters: Parameters, strategy: PredisStrategy<D>) -> Self {
        Self {
            nodes: Mutex::default(),
            strategy: Mutex::new(strategy),
            parameters,
        }
    }

    /// `getClusterStrategy()`, locked for this thread.
    pub fn strategy(&self) -> MutexGuard<'_, PredisStrategy<D>> {
        lock(&self.strategy)
    }

    /// `getConnectionByAlias($alias)`.
    pub fn connection_by_alias(&self, alias: &str) -> Option<SharedNode> {
        lock(&self.nodes).aliases.get(alias)
    }

    /// `getConnectionBySlot($slot)`: `None` for a number that is not one
    /// of the ring.
    ///
    /// # Errors
    ///
    /// The `EmptyRingException` of a cluster without nodes.
    pub fn connection_by_slot(&self, slot: u32) -> Result<Option<SharedNode>, Exception> {
        let strategy = self.strategy();
        let node = strategy.distributor().get_by_slot(slot)?;
        let node = node.map(|node| SharedNode::clone(&node.0));
        drop(strategy);
        Ok(node)
    }

    /// `getConnectionByKey($key)`.
    ///
    /// # Errors
    ///
    /// As [`Self::connection_by_slot`].
    pub fn connection_by_key(&self, key: &[u8]) -> Result<Option<SharedNode>, Exception> {
        let slot = self.strategy().slot_by_key(key)?;
        self.connection_by_slot(slot)
    }

    /// `count()`.
    pub fn count(&self) -> usize {
        lock(&self.nodes).pool.len()
    }

    /// `getIterator()`: the connections by their names, the alias or
    /// `host:port`, in the order in which they were added.
    pub fn iterator(&self) -> Vec<(String, SharedNode)> {
        let nodes = lock(&self.nodes);
        let entries = nodes.pool.entries();
        let entries = entries.map(|(id, node)| (id.to_owned(), SharedNode::clone(node)));
        let entries = entries.collect();
        drop(nodes);
        entries
    }

    fn all(&self) -> Vec<SharedNode> {
        lock(&self.nodes).pool.nodes()
    }
}

impl<D: Distributor<Node = RingNode>> Connection for PredisCluster<D> {
    fn connect(&self) -> Result<(), Exception> {
        self.all().iter().try_for_each(|node| node.connect())
    }

    fn disconnect(&self) {
        for node in self.all() {
            node.disconnect();
        }
    }

    fn is_connected(&self) -> bool {
        self.all().iter().any(|node| node.is_connected())
    }

    fn write_request(&self, command: &Command) -> Result<(), Exception> {
        self.connection_by_command(command)?.write_request(command)
    }

    fn read_response(&self, command: &Command) -> Result<Response, Exception> {
        self.connection_by_command(command)?.read_response(command)
    }

    fn execute(&self, command: &Command) -> Result<Response, Exception> {
        self.connection_by_command(command)?.execute(command)
    }

    fn write(&self, buffer: &[u8]) -> Result<(), Exception> {
        aggregate::write(self, buffer)
    }

    fn connection_parameters(&self) -> Option<Parameters> {
        Some(self.parameters.clone())
    }

    fn class(&self) -> &'static str {
        "Predis\\Connection\\Cluster\\PredisCluster"
    }

    fn as_aggregate(&self) -> Option<&dyn AggregateConnection> {
        Some(self)
    }

    fn as_cluster(&self) -> Option<&dyn ClusterConnection> {
        Some(self)
    }

    fn connection_by(
        &self,
        selector: &str,
        value: &Selection<'_>,
    ) -> Option<Result<Option<SharedConnection>, Exception>> {
        let node = match selector {
            "id" => self.connection_by_id(&value.string()),
            "alias" => self.connection_by_alias(&value.string()),
            "slot" => match u32::try_from(value.int()) {
                Ok(slot) => {
                    return Some(
                        self.connection_by_slot(slot)
                            .map(|node| node.map(|node| node as SharedConnection)),
                    );
                }
                Err(_) => None,
            },
            "key" => {
                let key = self.connection_by_key(value.string().as_bytes());
                return Some(key.map(|node| node.map(|node| node as SharedConnection)));
            }
            "command" => match value {
                Selection::Command(command) => {
                    return Some(
                        self.connection_by_command(command)
                            .map(|node| Some(node as _)),
                    );
                }
                Selection::Value(_) => return None,
            },
            _ => return None,
        };
        found(node)
    }
}

impl<D: Distributor<Node = RingNode>> AggregateConnection for PredisCluster<D> {
    fn add(&self, connection: SharedNode) {
        let parameters = connection.parameters();
        let alias = parameters.string("alias");
        let weight = parameters.get("weight").map(ops::to_int);
        let mut nodes = lock(&self.nodes);
        let id = connection.id();
        nodes.pool.insert(id, SharedNode::clone(&connection));
        if let Some(alias) = alias {
            nodes.aliases.insert(alias, SharedNode::clone(&connection));
        }
        drop(nodes);
        let mut strategy = self.strategy();
        strategy.distributor_mut().add(RingNode(connection), weight);
    }

    fn remove(&self, connection: &dyn NodeConnection) -> bool {
        let mut nodes = lock(&self.nodes);
        let Some(node) = nodes.pool.take(connection) else {
            return false;
        };
        let alias = connection.parameters().get("alias");
        if let Some(alias) = alias.filter(|alias| Value::is_truthy(alias)) {
            nodes.aliases.remove(&string_of(alias));
        }
        drop(nodes);
        self.strategy().distributor_mut().remove(&RingNode(node));
        true
    }

    fn connection_by_command(&self, command: &Command) -> Result<SharedNode, Exception> {
        let slot = self.strategy().slot(command)?;
        let Some(slot) = slot else {
            return Err(Exception::new(
                ExceptionClass::NotSupported,
                format!(
                    "Cannot use '{}' over clusters of connections.",
                    command.id()
                ),
            ));
        };
        self.connection_by_slot(slot)?.ok_or_else(|| {
            Exception::new(
                ExceptionClass::Error,
                format!("The distributor has no node for its slot {slot}"),
            )
        })
    }

    fn connection_by_id(&self, id: &str) -> Option<SharedNode> {
        lock(&self.nodes).pool.get(id)
    }
}

impl<D: Distributor<Node = RingNode>> ClusterConnection for PredisCluster<D> {
    fn nodes(&self) -> Result<Vec<SharedNode>, Exception> {
        Ok(self.all())
    }

    fn execute_on_each_node(&self, command: &Command) -> Result<Vec<Response>, Exception> {
        let nodes = self.all().into_iter();
        nodes.map(|node| node.execute(command)).collect()
    }

    fn command_slot(&self, command: &Command) -> Result<Option<u32>, Exception> {
        self.strategy().slot(command)
    }

    fn key_slot(&self, key: &[u8]) -> Result<u32, Exception> {
        self.strategy().slot_by_key(key)
    }

    fn has_same_slot(&self, keys: &[Vec<u8>]) -> bool {
        Strategy::has_same_slot(&*self.strategy(), keys)
    }
}
