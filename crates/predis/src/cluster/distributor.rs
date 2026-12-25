//! Port of Predis' distributors: the node of a key when the client shards
//! its keys itself.
//!
//! [`HashRing`] distributes as memcache does, [`KetamaRing`] as libketama.
//! A node is any value that is compared and written as a string, such as an
//! address.
//!
//! Upstream: predis/predis src/Cluster/Distributor/DistributorInterface.php src/Cluster/Distributor/HashRing.php src/Cluster/Distributor/KetamaRing.php src/Cluster/Distributor/EmptyRingException.php

use std::collections::BTreeMap;
use std::fmt;
use std::marker::PhantomData;
use std::sync::OnceLock;

use md5::{Digest as _, Md5};
use php2rs_compatibility_tools::value::numeric;

use crate::cluster::hash::HashGenerator;
use crate::exception::{Exception, ExceptionClass};

/// `Predis\Cluster\Distributor\DistributorInterface`, with the hash that
/// its `getHashGenerator()` gives.
pub trait Distributor: HashGenerator {
    /// The nodes.
    type Node;

    /// `add($node, $weight)`.
    fn add(&mut self, node: Self::Node, weight: Option<i64>);

    /// `remove($node)`: the first node that is this one.
    fn remove(&mut self, node: &Self::Node);

    /// `getSlot($hash)`: the slot of a key's hash.
    ///
    /// # Errors
    ///
    /// An `EmptyRingException` without nodes.
    fn slot(&self, hash: u32) -> Result<u32, Exception>;

    /// `getBySlot($slot)`.
    ///
    /// # Errors
    ///
    /// As [`Self::slot`].
    fn get_by_slot(&self, slot: u32) -> Result<Option<&Self::Node>, Exception>;

    /// `getByHash($hash)`.
    ///
    /// # Errors
    ///
    /// As [`Self::slot`].
    fn get_by_hash(&self, hash: u32) -> Result<&Self::Node, Exception>;

    /// `get($value)`: the node of a key.
    ///
    /// # Errors
    ///
    /// As [`Self::slot`].
    fn get(&self, value: &[u8]) -> Result<&Self::Node, Exception> {
        self.get_by_hash(self.hash(value))
    }
}

/// What a node of a ring can be.
pub trait Node: fmt::Debug + fmt::Display + PartialEq + Send + Sync + 'static {}

impl<N: fmt::Debug + fmt::Display + PartialEq + Send + Sync + 'static> Node for N {}

/// The hashes of a ring, and the place that its search ends at.
pub trait Algorithm: 'static {
    /// `DEFAULT_REPLICAS`.
    const DEFAULT_REPLICAS: i64;

    /// `hash($value)`.
    fn hash(value: &[u8]) -> u32;

    /// `addNodeToRing()`: the hashes of a node that has this share of the
    /// `replicas` of each node.
    fn node_hashes(node_hash: &[u8], share: f64, replicas: i64) -> Vec<u32>;

    /// The slot of a hash, among the sorted ones of a ring.
    fn slot<T>(ring: &BTreeMap<u32, T>, hash: u32) -> Option<u32>;
}

/// The algorithm of memcache.
#[derive(Debug, Clone, Copy)]
pub struct Memcache;

/// The algorithm of libketama.
#[derive(Debug, Clone, Copy)]
pub struct Ketama;

/// `(int) $number`, for the number of hashes of a node.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a whole number after round() or floor()"
)]
const fn whole(number: f64) -> i64 {
    number as i64
}

/// `"$node$separator$i"` for each replica.
fn replica_names(
    node_hash: &[u8],
    separator: char,
    replicas: i64,
) -> impl Iterator<Item = Vec<u8>> {
    (0..replicas).map(move |i| [node_hash, format!("{separator}{i}").as_bytes()].concat())
}

impl Algorithm for Memcache {
    const DEFAULT_REPLICAS: i64 = 128;

    fn hash(value: &[u8]) -> u32 {
        crc32fast::hash(value)
    }

    #[expect(clippy::cast_precision_loss, reason = "as PHP's float * int")]
    fn node_hashes(node_hash: &[u8], share: f64, replicas: i64) -> Vec<u32> {
        let replicas = whole(numeric::round(share * replicas as f64, 0));
        replica_names(node_hash, ':', replicas)
            .map(|name| Self::hash(&name))
            .collect()
    }

    /// The last one that is not greater, else the last one of all.
    fn slot<T>(ring: &BTreeMap<u32, T>, hash: u32) -> Option<u32> {
        let before = ring.range(..=hash).next_back();
        before.or_else(|| ring.last_key_value()).map(|(k, _)| *k)
    }
}

/// `unpack('V4', md5($value, true))`.
fn md5_parts(value: &[u8]) -> [u32; 4] {
    let digest: [u8; 16] = Md5::digest(value).into();
    let (parts, _) = digest.as_chunks::<4>();
    let mut numbers = [0; 4];
    for (number, part) in numbers.iter_mut().zip(parts) {
        *number = u32::from_le_bytes(*part);
    }
    numbers
}

impl Algorithm for Ketama {
    const DEFAULT_REPLICAS: i64 = 160;

    fn hash(value: &[u8]) -> u32 {
        md5_parts(value)[0]
    }

    #[expect(clippy::cast_precision_loss, reason = "as PHP's int / int")]
    fn node_hashes(node_hash: &[u8], share: f64, replicas: i64) -> Vec<u32> {
        let replicas = whole((share * (replicas as f64 / 4.0)).floor());
        replica_names(node_hash, '-', replicas)
            .flat_map(|name| md5_parts(&name))
            .collect()
    }

    /// The first one that is not less, else the first one of all.
    fn slot<T>(ring: &BTreeMap<u32, T>, hash: u32) -> Option<u32> {
        let after = ring.range(hash..).next();
        after.or_else(|| ring.first_key_value()).map(|(k, _)| *k)
    }
}

/// `Predis\Cluster\Distributor\HashRing`.
pub type HashRing<N> = Ring<N, Memcache>;

/// `Predis\Cluster\Distributor\KetamaRing`.
pub type KetamaRing<N> = Ring<N, Ketama>;

/// `$nodeHashCallback`: the string that the hashes of a node are made of.
pub type NodeHash<N> = Box<dyn Fn(&N) -> Vec<u8> + Send + Sync>;

/// A ring of the hashes of nodes: each node has several, and a key belongs
/// to the node of the hash next to its own.
pub struct Ring<N, A> {
    nodes: Vec<(N, i64)>,
    replicas: i64,
    node_hash: Option<NodeHash<N>>,
    /// The index of the node of each hash; made when it is needed first.
    points: OnceLock<BTreeMap<u32, usize>>,
    algorithm: PhantomData<fn() -> A>,
}

impl<N: fmt::Debug, A> fmt::Debug for Ring<N, A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ring")
            .field("nodes", &self.nodes)
            .field("replicas", &self.replicas)
            .finish_non_exhaustive()
    }
}

impl<N, A: Algorithm> Default for Ring<N, A> {
    fn default() -> Self {
        Self::build(A::DEFAULT_REPLICAS, None)
    }
}

impl<N, A: Algorithm> Ring<N, A> {
    /// `DEFAULT_REPLICAS`.
    pub const DEFAULT_REPLICAS: i64 = A::DEFAULT_REPLICAS;
    /// `DEFAULT_WEIGHT`.
    pub const DEFAULT_WEIGHT: i64 = 100;

    /// `new HashRing()`, `new KetamaRing()`.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    const fn build(replicas: i64, node_hash: Option<NodeHash<N>>) -> Self {
        Self {
            nodes: Vec::new(),
            replicas,
            node_hash,
            points: OnceLock::new(),
            algorithm: PhantomData,
        }
    }
}

impl<N> HashRing<N> {
    /// `new HashRing($replicas, $nodeHashCallback)`.
    #[must_use]
    pub const fn with(replicas: i64, node_hash: Option<NodeHash<N>>) -> Self {
        Self::build(replicas, node_hash)
    }
}

impl<N> KetamaRing<N> {
    /// `new KetamaRing($nodeHashCallback)`.
    #[must_use]
    pub const fn with(node_hash: NodeHash<N>) -> Self {
        Self::build(Self::DEFAULT_REPLICAS, Some(node_hash))
    }
}

impl<N: fmt::Display, A: Algorithm> Ring<N, A> {
    /// `initialize()`.
    fn ring(&self) -> Result<&BTreeMap<u32, usize>, Exception> {
        if self.nodes.is_empty() {
            return Err(Exception::new(
                ExceptionClass::EmptyRing,
                "Cannot initialize an empty hashring.",
            ));
        }
        Ok(self.points.get_or_init(|| self.hashes()))
    }

    /// The hashes of all nodes. The node added last wins a hash that two
    /// nodes have.
    #[expect(clippy::cast_precision_loss, reason = "as PHP's int / int")]
    fn hashes(&self) -> BTreeMap<u32, usize> {
        let total: i64 = self.nodes.iter().map(|(_, weight)| weight).sum();
        let mut ring = BTreeMap::new();
        for (index, (node, weight)) in self.nodes.iter().enumerate() {
            let name = self
                .node_hash
                .as_ref()
                .map_or_else(|| node.to_string().into_bytes(), |hash| hash(node));
            let share = *weight as f64 / total as f64 * self.nodes.len() as f64;
            for hash in A::node_hashes(&name, share, self.replicas) {
                ring.insert(hash, index);
            }
        }
        ring
    }
}

impl<N: Node, A: Algorithm> HashGenerator for Ring<N, A> {
    fn hash(&self, value: &[u8]) -> u32 {
        A::hash(value)
    }
}

impl<N: Node, A: Algorithm> Distributor for Ring<N, A> {
    type Node = N;

    fn add(&mut self, node: N, weight: Option<i64>) {
        let weight = weight.filter(|weight| *weight != 0);
        self.nodes
            .push((node, weight.unwrap_or(Self::DEFAULT_WEIGHT)));
        self.points = OnceLock::new();
    }

    fn remove(&mut self, node: &N) {
        if let Some(index) = self.nodes.iter().position(|(other, _)| other == node) {
            self.nodes.remove(index);
            self.points = OnceLock::new();
        }
    }

    fn slot(&self, hash: u32) -> Result<u32, Exception> {
        // a ring has no hash when its nodes have no replicas
        Ok(A::slot(self.ring()?, hash).unwrap_or_default())
    }

    fn get_by_slot(&self, slot: u32) -> Result<Option<&N>, Exception> {
        let index = self.ring()?.get(&slot);
        Ok(index.map(|index| &self.nodes[*index].0))
    }

    fn get_by_hash(&self, hash: u32) -> Result<&N, Exception> {
        self.get_by_slot(self.slot(hash)?)?.ok_or_else(|| {
            Exception::new(
                ExceptionClass::EmptyRing,
                "The nodes of the hashring have no replicas.",
            )
        })
    }
}
