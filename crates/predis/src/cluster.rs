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
use std::collections::HashMap;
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
    /// `getKeyFromObjectCommand`: the key after the subcommand.
    ObjectCommand,
    /// `getKeyFromFirstTwoKeys`: the first two arguments, in one slot.
    FirstTwoKeys,
    /// `getKeyFromNumkeysCommands`: the `numkeys` keys after their number,
    /// which a blocking command has after the timeout.
    NumkeysCommands,
    /// `getKeyFromMsetexCommand`: the keys of the `numkeys` pairs.
    MsetexCommand,
    /// `getKeyFromTripletArguments`: each third argument, in one slot.
    TripletArguments,
    /// `getKeyFromJsonMgetCommand`: all but the path, in one slot.
    JsonMgetCommand,
    /// `getKeyFromBlessCommands`: the key of `GET`, `SET` and `CLEAR`.
    BlessCommands,
    /// `getKeyFromHimportCommands`: the key of `SET`.
    HimportCommands,
    /// `getKeyFromSUnsubscribeCommand`: every channel, in one slot; without
    /// a channel the command runs on any node.
    SUnsubscribeCommand,
    /// `getKeyFromStreamGroupCommands`: the key after the subcommand.
    StreamGroupCommands,
    /// `getKeyFromStreamReadCommands`: the keys after `STREAMS`.
    StreamReadCommands,
    /// `getFakeKey`: the command runs on any node.
    FakeKey,
    /// A handler of the user (`setCommandHandler()` with a callable): it
    /// gives the key, or `None`.
    Custom(fn(&Command) -> Option<Vec<u8>>),
}

/// `ClusterStrategy::getDefaultCommands()`.
const COMMANDS: &[(&str, Handler)] = {
    use Handler::{
        AllArguments as All, BitOp, BlessCommands as Bless, BlockingListCommands as Blocking,
        FakeKey as Fake, FirstArgument as First, FirstTwoKeys as Two, GeoradiusCommands as Geo,
        HimportCommands as Himport, InterleavedArguments as Interleaved,
        JsonMgetCommand as JsonMget, MsetexCommand as Msetex, NumkeysCommands as Numkeys,
        ObjectCommand as Object, SUnsubscribeCommand as SUnsubscribe, ScriptingCommands as Script,
        SortCommand as Sort, StreamGroupCommands as StreamGroup, StreamReadCommands as StreamRead,
        TripletArguments as Triplet, ZsetAggregationCommands as Zset,
    };
    &[
        // commands operating on the key space
        ("EXISTS", All),
        ("DEL", All),
        ("UNLINK", All),
        ("TYPE", First),
        ("EXPIRE", First),
        ("EXPIREAT", First),
        ("PERSIST", First),
        ("PEXPIRE", First),
        ("PEXPIREAT", First),
        ("TTL", First),
        ("PTTL", First),
        ("EXPIRETIME", First),
        ("PEXPIRETIME", First),
        ("TOUCH", All),
        ("COPY", Two),
        ("RENAME", Two),
        ("RENAMENX", Two),
        ("SORT", Sort),
        ("SORT_RO", First),
        ("DUMP", First),
        ("RESTORE", First),
        ("OBJECT", Object),
        ("FLUSHDB", Fake),
        // commands operating on string values
        ("APPEND", First),
        ("DECR", First),
        ("DECRBY", First),
        ("GET", First),
        ("GETDEL", First),
        ("GETEX", First),
        ("GETBIT", First),
        ("MGET", All),
        ("SET", First),
        ("GETRANGE", First),
        ("GETSET", First),
        ("INCR", First),
        ("INCRBY", First),
        ("INCRBYFLOAT", First),
        ("INCREX", First),
        ("SETBIT", First),
        ("SETEX", First),
        ("PSETEX", First),
        ("MSET", Interleaved),
        ("MSETNX", Interleaved),
        ("MSETEX", Msetex),
        ("SETNX", First),
        ("SETRANGE", First),
        ("STRLEN", First),
        ("LCS", Two),
        ("DELEX", First),
        ("DIGEST", First),
        ("SUBSTR", First),
        ("BITOP", BitOp),
        ("BITCOUNT", First),
        ("BITFIELD", First),
        ("BITFIELD_RO", First),
        ("BITPOS", First),
        ("BITRANGEINTARRAY", First),
        // commands operating on lists
        ("LINSERT", First),
        ("LINDEX", First),
        ("LLEN", First),
        ("LMOVE", Two),
        ("LMOVEM", Two),
        ("LMPOP", Numkeys),
        ("LPOP", First),
        ("RPOP", First),
        ("RPOPLPUSH", All),
        ("BLMOVE", Two),
        ("BLMOVEM", Two),
        ("BLMPOP", Numkeys),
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
        // commands operating on arrays
        ("ARCOUNT", First),
        ("ARDEL", First),
        ("ARDELRANGE", First),
        ("ARGET", First),
        ("ARGETRANGE", First),
        ("ARGREP", First),
        ("ARINFO", First),
        ("ARINSERT", First),
        ("ARLASTITEMS", First),
        ("ARLEN", First),
        ("ARMGET", First),
        ("ARMSET", First),
        ("ARNEXT", First),
        ("AROP", First),
        ("ARRING", First),
        ("ARSCAN", First),
        ("ARSEEK", First),
        ("ARSET", First),
        // commands operating on sets
        ("SADD", First),
        ("SCARD", First),
        ("SDIFF", All),
        ("SDIFFSTORE", All),
        ("SDIFFCARD", Numkeys),
        ("SINTER", All),
        ("SINTERSTORE", All),
        ("SINTERCARD", Numkeys),
        ("SUNION", All),
        ("SUNIONSTORE", All),
        ("SUNIONCARD", Numkeys),
        ("SISMEMBER", First),
        ("SMISMEMBER", First),
        ("SMEMBERS", First),
        ("SMOVE", Two),
        ("SSCAN", First),
        ("SPOP", First),
        ("SRANDMEMBER", First),
        ("SREM", First),
        ("SADDEX", First),
        ("SEXPIRE", First),
        ("SEXPIREAT", First),
        ("SPEXPIRE", First),
        ("SPEXPIREAT", First),
        ("STTL", First),
        ("SPTTL", First),
        ("SEXPIRETIME", First),
        ("SPEXPIRETIME", First),
        ("SPERSIST", First),
        // commands operating on sorted sets
        ("ZADD", First),
        ("ZCARD", First),
        ("ZCOUNT", First),
        ("ZDIFF", Numkeys),
        ("ZDIFFSTORE", Zset),
        ("ZINCRBY", First),
        ("ZINTER", Numkeys),
        ("ZINTERCARD", Numkeys),
        ("ZINTERSTORE", Zset),
        ("ZMPOP", Numkeys),
        ("BZMPOP", Numkeys),
        ("ZPOPMAX", First),
        ("ZPOPMIN", First),
        ("BZPOPMAX", Blocking),
        ("BZPOPMIN", Blocking),
        ("ZRANDMEMBER", First),
        ("ZRANGE", First),
        ("ZRANGESTORE", Two),
        ("ZRANGEBYSCORE", First),
        ("ZRANK", First),
        ("ZREM", First),
        ("ZREMRANGEBYRANK", First),
        ("ZREMRANGEBYSCORE", First),
        ("ZREVRANGE", First),
        ("ZREVRANGEBYSCORE", First),
        ("ZREVRANK", First),
        ("ZSCORE", First),
        ("ZMSCORE", First),
        ("ZMOVE", Two),
        ("BZMOVE", Two),
        ("ZMOVEMEMBER", Two),
        ("ZUNION", Numkeys),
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
        ("HRANDFIELD", First),
        ("HINCRBY", First),
        ("HINCRBYFLOAT", First),
        ("HKEYS", First),
        ("HLEN", First),
        ("HSET", First),
        ("HSETNX", First),
        ("HSETEX", First),
        ("HVALS", First),
        ("HSCAN", First),
        ("HSTRLEN", First),
        ("HIMPORT", Himport),
        ("HEXPIRE", First),
        ("HEXPIREAT", First),
        ("HPERSIST", First),
        ("HPEXPIRE", First),
        ("HPEXPIREAT", First),
        ("HTTL", First),
        ("HPTTL", First),
        ("HEXPIRETIME", First),
        ("HPEXPIRETIME", First),
        ("HGETEX", First),
        ("HGETDEL", First),
        // commands operating on streams
        ("XACK", First),
        ("XACKDEL", First),
        ("XADD", First),
        ("XAUTOCLAIM", First),
        ("XCFGSET", First),
        ("XCLAIM", First),
        ("XDEL", First),
        ("XDELEX", First),
        ("XGROUP", StreamGroup),
        ("XINFO", StreamGroup),
        ("XLEN", First),
        ("XNACK", First),
        ("XPENDING", First),
        ("XRANGE", First),
        ("XREAD", StreamRead),
        ("XREADGROUP", StreamRead),
        ("XREVRANGE", First),
        ("XSETID", First),
        ("XTRIM", First),
        // commands operating on blessings
        ("BLESS", Bless),
        // commands operating on vector sets
        ("VADD", First),
        ("VCARD", First),
        ("VDIM", First),
        ("VEMB", First),
        ("VGETATTR", First),
        ("VINFO", First),
        ("VLINKS", First),
        ("VRANDMEMBER", First),
        ("VRANGE", First),
        ("VREM", First),
        ("VSETATTR", First),
        ("VSIM", First),
        // commands operating on time series
        ("TS.ADD", First),
        ("TS.ALTER", First),
        ("TS.CREATE", First),
        ("TS.CREATERULE", Two),
        ("TS.DECRBY", First),
        ("TS.DEL", First),
        ("TS.DELETERULE", Two),
        ("TS.GET", First),
        ("TS.INCRBY", First),
        ("TS.INFO", First),
        ("TS.MADD", Triplet),
        ("TS.NRANGE", Numkeys),
        ("TS.NREVRANGE", Numkeys),
        ("TS.RANGE", First),
        ("TS.READ", First),
        ("TS.REVRANGE", First),
        // commands operating on JSON documents
        ("JSON.ARRAPPEND", First),
        ("JSON.ARRINDEX", First),
        ("JSON.ARRINSERT", First),
        ("JSON.ARRLEN", First),
        ("JSON.ARRPOP", First),
        ("JSON.ARRTRIM", First),
        ("JSON.CLEAR", First),
        ("JSON.DEBUG", Object),
        ("JSON.DEL", First),
        ("JSON.FORGET", First),
        ("JSON.GET", First),
        ("JSON.MERGE", First),
        ("JSON.MGET", JsonMget),
        ("JSON.MSET", Triplet),
        ("JSON.NUMINCRBY", First),
        ("JSON.OBJKEYS", First),
        ("JSON.OBJLEN", First),
        ("JSON.RESP", First),
        ("JSON.SET", First),
        ("JSON.STRAPPEND", First),
        ("JSON.STRLEN", First),
        ("JSON.TOGGLE", First),
        ("JSON.TYPE", First),
        // commands operating on Bloom filters
        ("BF.ADD", First),
        ("BF.EXISTS", First),
        ("BF.INFO", First),
        ("BF.INSERT", First),
        ("BF.LOADCHUNK", First),
        ("BF.MADD", First),
        ("BF.MEXISTS", First),
        ("BF.RESERVE", First),
        ("BF.SCANDUMP", First),
        // commands operating on Cuckoo filters
        ("CF.ADD", First),
        ("CF.ADDNX", First),
        ("CF.COUNT", First),
        ("CF.DEL", First),
        ("CF.EXISTS", First),
        ("CF.INFO", First),
        ("CF.INSERT", First),
        ("CF.INSERTNX", First),
        ("CF.LOADCHUNK", First),
        ("CF.MEXISTS", First),
        ("CF.RESERVE", First),
        ("CF.SCANDUMP", First),
        // commands operating on Count-Min sketches
        ("CMS.INCRBY", First),
        ("CMS.INFO", First),
        ("CMS.INITBYDIM", First),
        ("CMS.INITBYPROB", First),
        ("CMS.MERGE", Zset),
        ("CMS.QUERY", First),
        // commands operating on t-digest sketches
        ("TDIGEST.ADD", First),
        ("TDIGEST.BYRANK", First),
        ("TDIGEST.BYREVRANK", First),
        ("TDIGEST.CDF", First),
        ("TDIGEST.CREATE", First),
        ("TDIGEST.INFO", First),
        ("TDIGEST.MAX", First),
        ("TDIGEST.MERGE", Zset),
        ("TDIGEST.MIN", First),
        ("TDIGEST.QUANTILE", First),
        ("TDIGEST.RANK", First),
        ("TDIGEST.RESET", First),
        ("TDIGEST.REVRANK", First),
        ("TDIGEST.TRIMMED_MEAN", First),
        // commands operating on Top-K sketches
        ("TOPK.ADD", First),
        ("TOPK.INCRBY", First),
        ("TOPK.INFO", First),
        ("TOPK.LIST", First),
        ("TOPK.QUERY", First),
        ("TOPK.RESERVE", First),
        // commands operating on search suggestion dictionaries
        ("FT.SUGADD", First),
        ("FT.SUGDEL", First),
        ("FT.SUGGET", First),
        ("FT.SUGLEN", First),
        // commands operating on HyperLogLog
        ("PFADD", First),
        ("PFCOUNT", All),
        ("PFMERGE", All),
        // scripting
        ("EVAL", Script),
        ("EVALSHA", Script),
        ("EVAL_RO", Script),
        ("EVALSHA_RO", Script),
        ("FCALL", Script),
        ("FCALL_RO", Script),
        // server
        ("INFO", Fake),
        // commands performing geospatial operations
        ("GEOADD", First),
        ("GEOHASH", First),
        ("GEOPOS", First),
        ("GEODIST", First),
        ("GEOSEARCH", First),
        ("GEOSEARCHSTORE", Two),
        ("GEORADIUS", Geo),
        ("GEORADIUSBYMEMBER", Geo),
        // sharded pubsub
        ("SSUBSCRIBE", All),
        ("SUNSUBSCRIBE", SUnsubscribe),
        ("SPUBLISH", First),
        // cluster
        ("CLUSTER", Fake),
        // control
        ("ACL", Fake),
    ]
};

/// An argument as the bytes PHP's string cast gives.
fn bytes(value: &Value) -> Vec<u8> {
    value
        .to_php_string()
        .map_or_default(|s| s.as_bytes().to_vec())
}

/// The handlers of a strategy's commands (`ClusterStrategy::$commands`),
/// with the ids in their order.
#[derive(Debug, Clone)]
struct Handlers {
    ids: Vec<String>,
    handlers: HashMap<String, Handler>,
}

impl Handlers {
    fn new() -> Self {
        let commands = COMMANDS.iter();
        Self {
            ids: commands.clone().map(|&(id, _)| id.to_owned()).collect(),
            handlers: commands.map(|&(id, h)| (id.to_owned(), h)).collect(),
        }
    }

    /// `getSupportedCommands()`.
    fn ids(&self) -> Vec<&str> {
        self.ids.iter().map(String::as_str).collect()
    }

    /// `setCommandHandler($commandID, $callback)`.
    fn set(&mut self, command_id: &str, handler: Option<Handler>) {
        let id = command_id.to_ascii_uppercase();
        let Some(handler) = handler else {
            self.ids.retain(|known| *known != id);
            self.handlers.remove(&id);
            return;
        };
        if self.handlers.insert(id.clone(), handler).is_none() {
            self.ids.push(id);
        }
    }

    /// The key that the handler of a command gives.
    fn key(&self, command: &Command, same_slot: impl Fn(&[Vec<u8>]) -> bool) -> Option<Vec<u8>> {
        key_of(*self.handlers.get(command.id())?, command, same_slot)
    }
}

/// The argument that says how many keys there are.
fn number(command: &Command, index: usize) -> usize {
    let number = command.argument(index).map_or(0, ops::to_int);
    usize::try_from(number).unwrap_or(0)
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
        Handler::ObjectCommand | Handler::StreamGroupCommands => {
            command.argument(1).filter(|key| !key.is_null()).map(bytes)
        }
        Handler::FirstTwoKeys => match args.get(..2) {
            Some(keys) => same(keys, args.first()),
            None => args.first().cloned(),
        },
        Handler::NumkeysCommands => {
            let is_after_timeout = ["BLMPOP", "BZMPOP"].contains(&command.id());
            let position = usize::from(is_after_timeout);
            let keys = args.get(position + 1..).unwrap_or_default();
            let keys = &keys[..number(command, position).min(keys.len())];
            same(keys, keys.first())
        }
        Handler::MsetexCommand => {
            let count = number(command, 0);
            let pairs = args.iter().skip(1).step_by(2);
            let keys: Vec<Vec<u8>> = pairs.take(count).cloned().collect();
            same(&keys, keys.first())
        }
        Handler::TripletArguments => {
            let keys: Vec<Vec<u8>> = args.iter().step_by(3).cloned().collect();
            same(&keys, keys.first())
        }
        Handler::BlessCommands | Handler::HimportCommands => {
            let with_key: &[&[u8]] = match handler {
                Handler::BlessCommands => &[b"GET", b"SET", b"CLEAR"],
                _ => &[b"SET"],
            };
            let subcommand = args.first()?;
            with_key
                .iter()
                .any(|name| subcommand.eq_ignore_ascii_case(name))
                .then(|| args.get(1).cloned())?
        }
        Handler::SUnsubscribeCommand if args.is_empty() => Some(b"fake".to_vec()),
        Handler::SUnsubscribeCommand => same(&args, args.first()),
        Handler::StreamReadCommands => {
            let start = if command.id() == "XREADGROUP" { 3 } else { 0 };
            let after = args.get(start..)?;
            let position = after
                .iter()
                .position(|argument| argument.eq_ignore_ascii_case(b"STREAMS"))?;
            let keys_and_ids = &after[position + 1..];
            if keys_and_ids.len() % 2 != 0 {
                return None;
            }
            let keys = &keys_and_ids[..keys_and_ids.len() / 2];
            same(keys, keys.first())
        }
        Handler::BlockingListCommands | Handler::JsonMgetCommand => {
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
            let n = number(command, 1);
            let mut keys = vec![first.clone()];
            keys.extend(args.iter().skip(2).take(n).cloned());
            same(&keys, Some(first))
        }
        Handler::ScriptingCommands => {
            let n = number(command, 1);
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

    /// `checkSameSlotForKeys($keys)`: whether the keys, one at least, are in
    /// one slot.
    fn has_same_slot(&self, keys: &[Vec<u8>]) -> bool;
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

    /// How the keys of the command are found; `None` for a command that
    /// redis-cluster does not route. Upstream's `$commands` is protected.
    #[must_use]
    pub fn command_handler(&self, command_id: &str) -> Option<Handler> {
        let id = command_id.to_ascii_uppercase();
        self.commands.handlers.get(&id).copied()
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
    #[must_use]
    pub fn has_same_slot(&self, keys: &[Vec<u8>]) -> bool {
        let Some((first, rest)) = keys.split_first() else {
            return false;
        };
        let slot = self.slot_by_key(first);
        rest.iter().all(|key| self.slot_by_key(key) == slot)
    }

    /// `getSlot($command)`: the slot that the command was given, or that of
    /// its keys; `None` for a command it has no handler for or whose keys
    /// are in several slots.
    #[must_use]
    pub fn slot(&self, command: &Command) -> Option<u16> {
        if let Some(slot) = command.slot() {
            // The largest number is not a slot either.
            return Some(u16::try_from(slot).unwrap_or(u16::MAX));
        }
        let key = self
            .commands
            .key(command, |keys| self.has_same_slot(keys))?;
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

    fn has_same_slot(&self, keys: &[Vec<u8>]) -> bool {
        Self::has_same_slot(self, keys)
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

    /// `getSlot($command)`: the slot that the command was given, or that of
    /// its keys; `None` for a command it has no handler for or whose keys
    /// have several tags.
    ///
    /// # Errors
    ///
    /// As [`Self::slot_by_key`].
    pub fn slot(&self, command: &Command) -> Result<Option<u32>, Exception> {
        if let Some(slot) = command.slot() {
            // The largest number is not a slot either.
            return Ok(Some(u32::try_from(slot).unwrap_or(u32::MAX)));
        }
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

    fn has_same_slot(&self, keys: &[Vec<u8>]) -> bool {
        same_tag(keys)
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
