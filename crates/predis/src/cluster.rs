//! Port of Predis' cluster strategies: the slot of a command from its keys.
//!
//! [`RedisStrategy`] is redis-cluster's, [`PredisStrategy`] that of keys
//! which the client shards itself, over a [`Distributor`]. A command whose
//! keys are in more than one slot, or that has no keys, has no slot: the
//! cluster connection refuses it.
//!
//! Upstream: predis/predis src/Cluster/ClusterStrategy.php src/Cluster/RedisStrategy.php src/Cluster/PredisStrategy.php src/Cluster/StrategyInterface.php

pub mod distributor;
pub mod hash;
pub mod slot_map;

use std::any::Any;
use std::fmt;

use php2rs_compatibility_tools::value::{Value, ops};

use self::distributor::Node;
pub use self::distributor::{Distributor, HashRing, KetamaRing};
pub use self::hash::{Crc16, HashGenerator, SharedHashGenerator, crc16};
pub use self::slot_map::{SimpleSlotMap, SlotMap, SlotRange};
use crate::command::Command;
use crate::exception::{Exception, ExceptionClass};

/// The number of hash slots of a Redis cluster.
pub const SLOTS: u16 = 16384;

/// How a command's keys are found (the handlers of
/// `ClusterStrategy::getDefaultCommands()`).
#[derive(Debug, Clone, Copy)]
pub enum Handler {
    /// `getKeyFromFirstArgument`.
    FirstArgument,
    /// `getKeyFromAllArguments`: every argument, in one slot.
    AllArguments,
    /// `getKeyFromInterleavedArguments`: the even arguments, in one slot.
    InterleavedArguments,
    /// `getKeyFromSortCommand`: the key and the `STORE` destination.
    SortCommand,
    /// `getKeyFromBlockingListCommands`: all but the last argument.
    BlockingListCommands,
    /// `getKeyFromBitOp`: all but the first argument.
    BitOp,
    /// `getKeyFromGeoradiusCommands`: the key and the `STORE`/`STOREDIST`
    /// destinations.
    GeoradiusCommands,
    /// `getKeyFromZsetAggregationCommands`: the destination and the
    /// `numkeys` sources.
    ZsetAggregationCommands,
    /// `getKeyFromScriptingCommands`: the `numkeys` keys after the script.
    ScriptingCommands,
    /// `getFakeKey`: the command runs on any node.
    FakeKey,
    /// A handler of the user (`setCommandHandler()` with a callable): it
    /// gives the key, or `None`.
    Custom(fn(&Command) -> Option<Vec<u8>>),
}

/// `ClusterStrategy::getDefaultCommands()`.
const COMMANDS: &[(&str, Handler)] = {
    use Handler::{
        AllArguments as All, BitOp, BlockingListCommands as Blocking, FakeKey as Fake,
        FirstArgument as First, GeoradiusCommands as Geo, InterleavedArguments as Interleaved,
        ScriptingCommands as Script, SortCommand as Sort, ZsetAggregationCommands as Zset,
    };
    &[
        // commands operating on the key space
        ("EXISTS", All),
        ("DEL", All),
        ("TYPE", First),
        ("EXPIRE", First),
        ("EXPIREAT", First),
        ("PERSIST", First),
        ("PEXPIRE", First),
        ("PEXPIREAT", First),
        ("TTL", First),
        ("PTTL", First),
        ("SORT", Sort),
        ("DUMP", First),
        ("RESTORE", First),
        ("FLUSHDB", Fake),
        // commands operating on string values
        ("APPEND", First),
        ("DECR", First),
        ("DECRBY", First),
        ("GET", First),
        ("GETBIT", First),
        ("MGET", All),
        ("SET", First),
        ("GETRANGE", First),
        ("GETSET", First),
        ("INCR", First),
        ("INCRBY", First),
        ("INCRBYFLOAT", First),
        ("SETBIT", First),
        ("SETEX", First),
        ("MSET", Interleaved),
        ("MSETNX", Interleaved),
        ("SETNX", First),
        ("SETRANGE", First),
        ("STRLEN", First),
        ("SUBSTR", First),
        ("BITOP", BitOp),
        ("BITCOUNT", First),
        ("BITFIELD", First),
        // commands operating on lists
        ("LINSERT", First),
        ("LINDEX", First),
        ("LLEN", First),
        ("LPOP", First),
        ("RPOP", First),
        ("RPOPLPUSH", All),
        ("BLPOP", Blocking),
        ("BRPOP", Blocking),
        ("BRPOPLPUSH", Blocking),
        ("LPUSH", First),
        ("LPUSHX", First),
        ("RPUSH", First),
        ("RPUSHX", First),
        ("LRANGE", First),
        ("LREM", First),
        ("LSET", First),
        ("LTRIM", First),
        // commands operating on sets
        ("SADD", First),
        ("SCARD", First),
        ("SDIFF", All),
        ("SDIFFSTORE", All),
        ("SINTER", All),
        ("SINTERSTORE", All),
        ("SUNION", All),
        ("SUNIONSTORE", All),
        ("SISMEMBER", First),
        ("SMEMBERS", First),
        ("SSCAN", First),
        ("SPOP", First),
        ("SRANDMEMBER", First),
        ("SREM", First),
        // commands operating on sorted sets
        ("ZADD", First),
        ("ZCARD", First),
        ("ZCOUNT", First),
        ("ZINCRBY", First),
        ("ZINTERSTORE", Zset),
        ("ZRANGE", First),
        ("ZRANGEBYSCORE", First),
        ("ZRANK", First),
        ("ZREM", First),
        ("ZREMRANGEBYRANK", First),
        ("ZREMRANGEBYSCORE", First),
        ("ZREVRANGE", First),
        ("ZREVRANGEBYSCORE", First),
        ("ZREVRANK", First),
        ("ZSCORE", First),
        ("ZUNIONSTORE", Zset),
        ("ZSCAN", First),
        ("ZLEXCOUNT", First),
        ("ZRANGEBYLEX", First),
        ("ZREMRANGEBYLEX", First),
        ("ZREVRANGEBYLEX", First),
        // commands operating on hashes
        ("HDEL", First),
        ("HEXISTS", First),
        ("HGET", First),
        ("HGETALL", First),
        ("HMGET", First),
        ("HMSET", First),
        ("HINCRBY", First),
        ("HINCRBYFLOAT", First),
        ("HKEYS", First),
        ("HLEN", First),
        ("HSET", First),
        ("HSETNX", First),
        ("HVALS", First),
        ("HSCAN", First),
        ("HSTRLEN", First),
        // commands operating on HyperLogLog
        ("PFADD", First),
        ("PFCOUNT", All),
        ("PFMERGE", All),
        // scripting
        ("EVAL", Script),
        ("EVALSHA", Script),
        ("EVAL_RO", Script),
        ("EVALSHA_RO", Script),
        // server
        ("INFO", Fake),
        // commands performing geospatial operations
        ("GEOADD", First),
        ("GEOHASH", First),
        ("GEOPOS", First),
        ("GEODIST", First),
        ("GEORADIUS", Geo),
        ("GEORADIUSBYMEMBER", Geo),
        // cluster
        ("CLUSTER", Fake),
    ]
};

/// An argument as the bytes PHP's string cast gives.
fn bytes(value: &Value) -> Vec<u8> {
    value
        .to_php_string()
        .map_or_default(|s| s.as_bytes().to_vec())
}

/// The handlers of a strategy's commands (`ClusterStrategy::$commands`).
#[derive(Debug, Clone)]
struct Handlers(Vec<(String, Handler)>);

impl Handlers {
    fn new() -> Self {
        let commands = COMMANDS.iter();
        Self(commands.map(|&(id, h)| (id.to_owned(), h)).collect())
    }

    /// `getSupportedCommands()`.
    fn ids(&self) -> Vec<&str> {
        self.0.iter().map(|(id, _)| id.as_str()).collect()
    }

    /// `setCommandHandler($commandID, $callback)`.
    fn set(&mut self, command_id: &str, handler: Option<Handler>) {
        let id = command_id.to_ascii_uppercase();
        match handler {
            None => self.0.retain(|(c, _)| *c != id),
            Some(handler) => match self.0.iter_mut().find(|(c, _)| *c == id) {
                Some((_, h)) => *h = handler,
                None => self.0.push((id, handler)),
            },
        }
    }

    /// The key that the handler of a command gives.
    fn key(&self, command: &Command, same_slot: impl Fn(&[Vec<u8>]) -> bool) -> Option<Vec<u8>> {
        let (_, handler) = self.0.iter().find(|(id, _)| id == command.id())?;
        key_of(*handler, command, same_slot)
    }
}

/// The key a handler gives for a command, whose keys must be in one slot.
fn key_of(
    handler: Handler,
    command: &Command,
    same_slot: impl Fn(&[Vec<u8>]) -> bool,
) -> Option<Vec<u8>> {
    let args: Vec<Vec<u8>> = command.arguments().values().map(bytes).collect();
    let same =
        |keys: &[Vec<u8>], key: Option<&Vec<u8>>| same_slot(keys).then(|| key.cloned()).flatten();
    match handler {
        Handler::FirstArgument => args.first().cloned(),
        Handler::AllArguments => same(&args, args.first()),
        Handler::InterleavedArguments => {
            let keys: Vec<Vec<u8>> = args.iter().step_by(2).cloned().collect();
            same(&keys, args.first())
        }
        Handler::SortCommand => {
            let first = args.first()?;
            let mut keys = vec![first.clone()];
            let mut i = 1;
            while i < args.len() {
                if args[i].eq_ignore_ascii_case(b"STORE") {
                    i += 1;
                    keys.push(args.get(i).cloned().unwrap_or_default());
                }
                i += 1;
            }
            same(&keys, Some(first))
        }
        Handler::BlockingListCommands => {
            let keys = &args[..args.len().saturating_sub(1)];
            same(keys, args.first())
        }
        Handler::BitOp => same(args.get(1..).unwrap_or_default(), args.get(1)),
        Handler::GeoradiusCommands => {
            let first = args.first()?;
            let start = if command.id() == "GEORADIUS" { 5 } else { 4 };
            if args.len() > start {
                let mut keys = vec![first.clone()];
                let mut i = start;
                while i < args.len() {
                    if args[i].eq_ignore_ascii_case(b"STORE")
                        || args[i].eq_ignore_ascii_case(b"STOREDIST")
                    {
                        i += 1;
                        keys.push(args.get(i).cloned().unwrap_or_default());
                    }
                    i += 1;
                }
                if !same_slot(&keys) {
                    return None;
                }
            }
            Some(first.clone())
        }
        Handler::ZsetAggregationCommands => {
            let first = args.first()?;
            let n = command.argument(1).map_or(0, ops::to_int);
            let n = usize::try_from(n).unwrap_or(0);
            let mut keys = vec![first.clone()];
            keys.extend(args.iter().skip(2).take(n).cloned());
            same(&keys, Some(first))
        }
        Handler::ScriptingCommands => {
            let n = command.argument(1).map_or(0, ops::to_int);
            let n = usize::try_from(n).unwrap_or(0);
            let keys: Vec<Vec<u8>> = args.iter().skip(2).take(n).cloned().collect();
            same(&keys, keys.first())
        }
        Handler::FakeKey => Some(b"key".to_vec()),
        Handler::Custom(handler) => handler(command),
    }
}

/// `extractKeyTag($key)`: the part between the first `{` and the next `}`,
/// when it is not empty.
fn extract_key_tag(key: &[u8]) -> &[u8] {
    if let Some(start) = key.iter().position(|&c| c == b'{')
        && let Some(len) = key[start + 1..].iter().position(|&c| c == b'}')
        && len > 0
    {
        return &key[start + 1..start + 1 + len];
    }
    key
}

/// `Predis\Cluster\StrategyInterface`: the slot of a command's keys.
pub trait Strategy: Any + fmt::Debug + Send + Sync {
    /// `getSlot($command)`: `None` for a command without a slot.
    ///
    /// # Errors
    ///
    /// The `EmptyRingException` of a distributor without nodes.
    fn slot(&self, command: &Command) -> Result<Option<u32>, Exception>;

    /// `getSlotByKey($key)`.
    ///
    /// # Errors
    ///
    /// As [`Self::slot`].
    fn slot_by_key(&self, key: &[u8]) -> Result<u32, Exception>;
}

/// `Predis\Cluster\RedisStrategy`: the slots of redis-cluster.
#[derive(Debug, Clone)]
pub struct RedisStrategy {
    commands: Handlers,
    /// `None` for [`crc16`].
    hash_generator: Option<SharedHashGenerator>,
}

impl Default for RedisStrategy {
    fn default() -> Self {
        Self::new()
    }
}

impl RedisStrategy {
    /// `new RedisStrategy()`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            commands: Handlers::new(),
            hash_generator: None,
        }
    }

    /// `new RedisStrategy($hashGenerator)`.
    #[must_use]
    pub fn with_hash_generator(hash_generator: SharedHashGenerator) -> Self {
        Self {
            hash_generator: Some(hash_generator),
            ..Self::new()
        }
    }

    /// `getSupportedCommands()`: the ids, in upstream's order.
    #[must_use]
    pub fn supported_commands(&self) -> Vec<&str> {
        self.commands.ids()
    }

    /// `setCommandHandler($commandID, $callback)`: `None` removes the
    /// command's handler.
    pub fn set_command_handler(&mut self, command_id: &str, handler: Option<Handler>) {
        self.commands.set(command_id, handler);
    }

    /// `getDistributor()`, which redis-cluster does not have.
    ///
    /// # Errors
    ///
    /// Always the `NotSupportedException` of upstream.
    #[expect(clippy::unused_self, reason = "an instance method upstream")]
    pub fn distributor(&self) -> Result<(), Exception> {
        Err(Exception::new(
            ExceptionClass::NotSupported,
            "Predis\\Cluster\\RedisStrategy does not provide an external distributor",
        ))
    }

    /// `getSlotByKey($key)`.
    #[must_use]
    pub fn slot_by_key(&self, key: &[u8]) -> u16 {
        let key = extract_key_tag(key);
        self.hash_generator.as_ref().map_or_else(
            || crc16(key) & 0x3fff,
            // Below 2^14, so it fits.
            |generator| (generator.hash(key) & 0x3fff) as u16,
        )
    }

    /// `checkSameSlotForKeys($keys)`.
    fn same_slot(&self, keys: &[Vec<u8>]) -> bool {
        let Some((first, rest)) = keys.split_first() else {
            return false;
        };
        let slot = self.slot_by_key(first);
        rest.iter().all(|key| self.slot_by_key(key) == slot)
    }

    /// `getSlot($command)`: the slot of the command's keys, `None` for a
    /// command it has no handler for or whose keys are in several slots.
    #[must_use]
    pub fn slot(&self, command: &Command) -> Option<u16> {
        let key = self.commands.key(command, |keys| self.same_slot(keys))?;
        Some(self.slot_by_key(&key))
    }
}

impl Strategy for RedisStrategy {
    fn slot(&self, command: &Command) -> Result<Option<u32>, Exception> {
        Ok(Self::slot(self, command).map(u32::from))
    }

    fn slot_by_key(&self, key: &[u8]) -> Result<u32, Exception> {
        Ok(Self::slot_by_key(self, key).into())
    }
}

/// `Predis\Cluster\PredisStrategy`: the slots of a distributor, for keys
/// that the client shards itself.
#[derive(Debug)]
pub struct PredisStrategy<D> {
    commands: Handlers,
    distributor: D,
}

impl<N: Node> Default for PredisStrategy<HashRing<N>> {
    fn default() -> Self {
        Self::new(HashRing::new())
    }
}

impl<D: Distributor> PredisStrategy<D> {
    /// `new PredisStrategy($distributor)`; upstream's default is a new
    /// [`HashRing`].
    #[must_use]
    pub fn new(distributor: D) -> Self {
        Self {
            commands: Handlers::new(),
            distributor,
        }
    }

    /// `getSupportedCommands()`: the ids, in upstream's order.
    #[must_use]
    pub fn supported_commands(&self) -> Vec<&str> {
        self.commands.ids()
    }

    /// `setCommandHandler($commandID, $callback)`: `None` removes the
    /// command's handler.
    pub fn set_command_handler(&mut self, command_id: &str, handler: Option<Handler>) {
        self.commands.set(command_id, handler);
    }

    /// `getDistributor()`.
    pub const fn distributor(&self) -> &D {
        &self.distributor
    }

    /// `getDistributor()`, to change it.
    pub const fn distributor_mut(&mut self) -> &mut D {
        &mut self.distributor
    }

    /// `getSlotByKey($key)`.
    ///
    /// # Errors
    ///
    /// The `EmptyRingException` of a distributor without nodes.
    pub fn slot_by_key(&self, key: &[u8]) -> Result<u32, Exception> {
        let hash = self.distributor.hash(extract_key_tag(key));
        self.distributor.slot(hash)
    }

    /// `getSlot($command)`: the slot of the command's keys, `None` for a
    /// command it has no handler for or whose keys have several tags.
    ///
    /// # Errors
    ///
    /// As [`Self::slot_by_key`].
    pub fn slot(&self, command: &Command) -> Result<Option<u32>, Exception> {
        let key = self.commands.key(command, same_tag);
        key.map(|key| self.slot_by_key(&key)).transpose()
    }
}

impl<D: Distributor> Strategy for PredisStrategy<D> {
    fn slot(&self, command: &Command) -> Result<Option<u32>, Exception> {
        Self::slot(self, command)
    }

    fn slot_by_key(&self, key: &[u8]) -> Result<u32, Exception> {
        Self::slot_by_key(self, key)
    }
}

/// `PredisStrategy::checkSameSlotForKeys($keys)`.
fn same_tag(keys: &[Vec<u8>]) -> bool {
    let Some((first, rest)) = keys.split_first() else {
        return false;
    };
    let tag = extract_key_tag(first);
    rest.iter().all(|key| extract_key_tag(key) == tag)
}
