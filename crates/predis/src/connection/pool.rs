//! The nodes of an aggregate connection, by a name (upstream's arrays
//! `$pool` and `$aliases`), and the choice of a random one.
//!
//! Upstream: none

use std::fmt;
use std::hash::{BuildHasher as _, RandomState};

use crate::connection::{NodeConnection, SharedNode};
use crate::exception::same_node;

/// Nodes by name, in the order in which the names came.
#[derive(Debug, Default)]
pub(super) struct Pool(Vec<(String, SharedNode)>);

impl Pool {
    pub(super) fn get(&self, name: &str) -> Option<SharedNode> {
        let mut nodes = self.0.iter();
        let found = nodes.find(|(other, _)| other == name);
        found.map(|(_, node)| SharedNode::clone(node))
    }

    /// `$pool[$name] = $node`: a name that is known keeps its place.
    pub(super) fn insert(&mut self, name: String, node: SharedNode) {
        match self.0.iter_mut().find(|(other, _)| *other == name) {
            Some((_, place)) => *place = node,
            None => self.0.push((name, node)),
        }
    }

    pub(super) fn remove(&mut self, name: &str) -> Option<SharedNode> {
        let index = self.0.iter().position(|(other, _)| other == name)?;
        Some(self.0.remove(index).1)
    }

    /// Removes this very connection, under whatever name.
    pub(super) fn take(&mut self, connection: &dyn NodeConnection) -> Option<SharedNode> {
        let mut nodes = self.0.iter();
        let index = nodes.position(|(_, node)| same_node(&**node, connection))?;
        Some(self.0.remove(index).1)
    }

    pub(super) fn name_at(&self, index: usize) -> Option<&str> {
        self.0.get(index).map(|(name, _)| &**name)
    }

    pub(super) fn node_at(&self, index: usize) -> Option<SharedNode> {
        self.0.get(index).map(|(_, node)| SharedNode::clone(node))
    }

    pub(super) const fn len(&self) -> usize {
        self.0.len()
    }

    pub(super) const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn nodes(&self) -> Vec<SharedNode> {
        let nodes = self.0.iter();
        nodes.map(|(_, node)| SharedNode::clone(node)).collect()
    }

    pub(super) fn entries(&self) -> impl Iterator<Item = (&str, &SharedNode)> {
        self.0.iter().map(|(name, node)| (&**name, node))
    }
}

/// Which of the nodes `0..count` is taken where PHP takes a random one
/// (`array_rand()`, `rand()`).
pub struct Picker(Box<dyn Fn(usize) -> usize + Send + Sync>);

impl Picker {
    /// A choice of the caller, such as one by load; `count` is at least 1,
    /// and a number past the end is the last node.
    pub fn new(pick: impl Fn(usize) -> usize + Send + Sync + 'static) -> Self {
        Self(Box::new(pick))
    }

    pub(super) fn pick(&self, count: usize) -> usize {
        (self.0)(count).min(count.saturating_sub(1))
    }
}

/// At random.
impl Default for Picker {
    fn default() -> Self {
        Self::new(|count| {
            // Each state has other keys, so the hash of 0 is random.
            let random = RandomState::new().hash_one(0_u8);
            let count = u64::try_from(count.max(1)).unwrap_or(1);
            usize::try_from(random % count).unwrap_or_default()
        })
    }
}

impl fmt::Debug for Picker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Picker")
    }
}
