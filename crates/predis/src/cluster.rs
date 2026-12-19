//! Port of Predis' cluster strategy for redis-cluster: the slot of a
//! command from its keys (`ClusterStrategy`, `RedisStrategy`) and the
//! CRC16 of the keys (`Predis\Cluster\Hash\CRC16`).
//!
//! A command whose keys are in more than one slot, or that has no keys,
//! has no slot: the cluster connection refuses it.
//!
//! Upstream: predis/predis src/Cluster/ClusterStrategy.php src/Cluster/RedisStrategy.php src/Cluster/StrategyInterface.php src/Cluster/Hash/CRC16.php src/Cluster/Hash/HashGeneratorInterface.php

use php_value::{Value, ops};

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

/// `CRC16::hash($value)`: CRC-16/XMODEM, as Redis Cluster uses.
#[must_use]
pub fn crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0;
    for &byte in data {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 == 0 {
                crc << 1
            } else {
                (crc << 1) ^ 0x1021
            };
        }
    }
    crc
}

/// An argument as the bytes PHP's string cast gives.
fn bytes(value: &Value) -> Vec<u8> {
    value
        .to_php_string()
        .map_or_default(|s| s.as_bytes().to_vec())
}

/// `Predis\Cluster\RedisStrategy`: the command handlers, which can be
/// changed.
#[derive(Debug, Clone)]
pub struct RedisStrategy {
    commands: Vec<(String, Handler)>,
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
            commands: COMMANDS
                .iter()
                .map(|&(id, handler)| (id.to_owned(), handler))
                .collect(),
        }
    }

    /// `getSupportedCommands()`: the ids, in upstream's order.
    #[must_use]
    pub fn supported_commands(&self) -> Vec<&str> {
        self.commands.iter().map(|(id, _)| id.as_str()).collect()
    }

    /// `setCommandHandler($commandID, $callback)`: `None` removes the
    /// command's handler.
    pub fn set_command_handler(&mut self, command_id: &str, handler: Option<Handler>) {
        let id = command_id.to_ascii_uppercase();
        match handler {
            None => self.commands.retain(|(c, _)| *c != id),
            Some(handler) => match self.commands.iter_mut().find(|(c, _)| *c == id) {
                Some((_, h)) => *h = handler,
                None => self.commands.push((id, handler)),
            },
        }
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

    /// `extractKeyTag($key)`: the part between the first `{` and the
    /// next `}`, when it is not empty.
    fn extract_key_tag(key: &[u8]) -> &[u8] {
        if let Some(start) = key.iter().position(|&c| c == b'{')
            && let Some(len) = key[start + 1..].iter().position(|&c| c == b'}')
            && len > 0
        {
            return &key[start + 1..start + 1 + len];
        }
        key
    }

    /// `getSlotByKey($key)`.
    #[must_use]
    #[expect(clippy::unused_self, reason = "an instance method upstream")]
    pub fn slot_by_key(&self, key: &[u8]) -> u16 {
        crc16(Self::extract_key_tag(key)) & 0x3fff
    }

    /// `checkSameSlotForKeys($keys)`.
    fn same_slot(&self, keys: &[Vec<u8>]) -> bool {
        let Some((first, rest)) = keys.split_first() else {
            return false;
        };
        let slot = self.slot_by_key(first);
        rest.iter().all(|key| self.slot_by_key(key) == slot)
    }

    /// The key a handler gives for a command.
    fn key(&self, handler: Handler, command: &Command) -> Option<Vec<u8>> {
        let args: Vec<Vec<u8>> = command.arguments().values().map(bytes).collect();
        let same = |keys: &[Vec<u8>], key: Option<&Vec<u8>>| {
            self.same_slot(keys).then(|| key.cloned()).flatten()
        };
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
                    if !self.same_slot(&keys) {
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

    /// `getSlot($command)`: the slot of the command's keys, `None` for a
    /// command it has no handler for or whose keys are in several slots.
    #[must_use]
    pub fn slot(&self, command: &Command) -> Option<u16> {
        let (_, handler) = self.commands.iter().find(|(id, _)| id == command.id())?;
        let key = self.key(*handler, command)?;
        Some(self.slot_by_key(&key))
    }
}
