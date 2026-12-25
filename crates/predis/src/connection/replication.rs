//! Port of Predis' replication connections: a master for the writes and
//! replicas for the reads, given by the caller
//! ([`MasterSlaveReplication`]) or named by Redis Sentinel
//! ([`SentinelReplication`]).
//!
//! Upstream: none

mod master_slave;
mod sentinel;

use php2rs_compatibility_tools::value::{PhpArray, Value};

pub use self::master_slave::MasterSlaveReplication;
pub use self::sentinel::SentinelReplication;
use crate::connection::{NodeConnection, SharedNode};
use crate::exception::same_node;

/// The `host:port` that a server names for another one.
fn address(host: Value, port: Value, role: &str) -> PhpArray {
    let mut parameters = PhpArray::new();
    parameters.insert("host", host);
    parameters.insert("port", port);
    parameters.insert("role", Value::from(role));
    parameters
}

/// `$connection === $other`.
fn is_same(connection: Option<&SharedNode>, other: &dyn NodeConnection) -> bool {
    connection.is_some_and(|connection| same_node(&**connection, other))
}

/// `array_search($connection, $connections, true)`, and its removal.
fn take(connections: &mut Vec<SharedNode>, connection: &dyn NodeConnection) -> bool {
    let mut nodes = connections.iter();
    let index = nodes.position(|node| same_node(&**node, connection));
    index.map(|index| connections.remove(index)).is_some()
}
