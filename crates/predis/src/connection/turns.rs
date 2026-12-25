//! Keeps other threads away from connections during several exchanges.
//!
//! Upstream: none

use std::marker::PhantomData;

use crate::command::Command;
use crate::connection::{
    Connection, NodeConnection, ReplicationConnection, SharedConnection, SharedNode,
};
use crate::exception::Exception;

/// The turn of this thread on one or more nodes, until it is dropped.
///
/// A thread that waits for more than one node takes them in the same order
/// as the others, so that two threads never wait for each other.
#[derive(Debug)]
pub struct Turns {
    nodes: Vec<SharedNode>,
    /// Another thread cannot end the turn.
    not_send: PhantomData<*const ()>,
}

impl Turns {
    /// Waits for the turn on each of `nodes`.
    pub fn of_nodes(mut nodes: Vec<SharedNode>) -> Self {
        let address = |node: &SharedNode| SharedNode::as_ptr(node).cast::<()>().addr();
        nodes.sort_by_key(address);
        nodes.dedup_by_key(|node| address(node));
        for node in &nodes {
            node.begin_turn();
        }
        Self {
            nodes,
            not_send: PhantomData,
        }
    }

    /// The turn for a transaction: on the server, or on the master of a
    /// replication.
    pub(crate) fn of_transaction(connection: &dyn Connection) -> Self {
        let node = connection.as_replication().map_or_else(
            || connection.as_node().and_then(NodeConnection::shared),
            // The command that follows gives the error of a master that is
            // not found.
            |replication| replication.master().ok().flatten(),
        );
        Self::of_nodes(node.into_iter().collect())
    }

    /// The turn for a pipeline of `commands`: on the server, on the one in
    /// use of a replication, or on each node of a cluster that gets a
    /// command.
    pub(crate) fn of_pipeline<'a>(
        connection: &SharedConnection,
        commands: impl IntoIterator<Item = &'a Command>,
    ) -> Result<Self, Exception> {
        let nodes = if let Some(cluster) = connection.as_cluster() {
            let nodes = commands.into_iter();
            let nodes = nodes.map(|command| cluster.connection_by_command(command));
            nodes.collect::<Result<_, _>>()?
        } else {
            let node = connection.as_replication().map_or_else(
                || connection.as_node().and_then(NodeConnection::shared),
                ReplicationConnection::current,
            );
            node.into_iter().collect()
        };
        Ok(Self::of_nodes(nodes))
    }
}

impl Drop for Turns {
    fn drop(&mut self) {
        for node in &self.nodes {
            node.end_turn();
        }
    }
}
