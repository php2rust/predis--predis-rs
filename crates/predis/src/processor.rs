//! Port of Predis\Command\Processor\KeyPrefixProcessor: adds the
//! `prefix` client option to the keys of each command, by the command's
//! strategy.
//!
//! Upstream: predis/predis src/Command/Processor/KeyPrefixProcessor.php src/Command/Processor/ProcessorInterface.php

mod chain;

use std::any::Any;
use std::{fmt, sync};

use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Value, ops};

pub use self::chain::ProcessorChain;
use crate::command::Command;
use crate::php::{at, count};

/// `Predis\Command\Processor\ProcessorInterface`: what changes a command
/// before it is sent.
pub trait Processor: Any + fmt::Debug + Send + Sync {
    /// `process($command)`.
    fn process(&self, command: &mut Command);
}

/// A processor that factories and chains share.
#[expect(
    clippy::disallowed_types,
    reason = "upstream's setProcessor() and add() share the caller's object, and remove() finds it by identity"
)]
pub type SharedProcessor = sync::Arc<dyn Processor>;

/// How a command's keys are found (the static methods upstream names).
#[derive(Debug, Clone, Copy)]
pub enum Strategy {
    /// `first`: the first argument.
    First,
    /// `firstTwo`: the first two arguments.
    FirstTwo,
    /// `all`: every argument.
    All,
    /// `interleaved`: the even arguments.
    Interleaved,
    /// `skipFirst`: all but the first argument.
    SkipFirst,
    /// `skipLast`: all but the last argument.
    SkipLast,
    /// `sort`: the key, and the `BY`, `STORE` and `GET` patterns.
    Sort,
    /// `evalKeys`: the `numkeys` arguments after the script.
    EvalKeys,
    /// `zsetStore`: the destination and the `numkeys` source keys.
    ZsetStore,
    /// `migrate`: the third argument.
    Migrate,
    /// `georadius`: the key and the `STORE`/`STOREDIST` keys.
    Georadius,
    /// A handler of the user (`setCommandHandler()` with a callable): it
    /// is given the command and the prefix.
    Custom(fn(&mut Command, &[u8])),
}

/// `Predis\Command\Processor\KeyPrefixProcessor`.
#[derive(Debug, Clone)]
pub struct KeyPrefixProcessor {
    prefix: Vec<u8>,
    overrides: Vec<(String, Option<Strategy>)>,
}

impl KeyPrefixProcessor {
    /// `new KeyPrefixProcessor($prefix)`.
    pub fn new(prefix: impl Into<Vec<u8>>) -> Self {
        Self {
            prefix: prefix.into(),
            overrides: Vec::new(),
        }
    }

    /// `setPrefix($prefix)`.
    pub fn set_prefix(&mut self, prefix: impl Into<Vec<u8>>) {
        self.prefix = prefix.into();
    }

    /// `getPrefix()` (and `__toString()`).
    pub fn prefix(&self) -> &[u8] {
        &self.prefix
    }

    /// `setCommandHandler($commandID, $callback)` with one of the built-in
    /// strategies; `None` removes the command's handler.
    pub fn set_command_handler(&mut self, command_id: &str, strategy: Option<Strategy>) {
        self.overrides
            .push((command_id.to_ascii_uppercase(), strategy));
    }

    /// The strategy of a command (upper-case id), if it has one.
    pub fn strategy(&self, command_id: &str) -> Option<Strategy> {
        if let Some((_, strategy)) = self.overrides.iter().rev().find(|(id, _)| id == command_id) {
            return *strategy;
        }
        COMMANDS
            .iter()
            .rev()
            .find(|(id, _)| *id == command_id)
            .map(|&(_, strategy)| strategy)
    }

    /// `process($command)`.
    pub fn process(&self, command: &mut Command) {
        if let Some(strategy) = self.strategy(&command.id().to_ascii_uppercase()) {
            apply(strategy, command, &self.prefix);
        }
    }
}

impl Processor for KeyPrefixProcessor {
    fn process(&self, command: &mut Command) {
        Self::process(self, command);
    }
}

impl fmt::Display for KeyPrefixProcessor {
    /// `__toString()`: the prefix.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&String::from_utf8_lossy(&self.prefix))
    }
}

/// `"$prefix$value"`.
fn prefixed(prefix: &[u8], value: &Value) -> Value {
    let mut out = prefix.to_vec();
    out.extend_from_slice(value.to_php_string().unwrap_or_default().as_bytes());
    Value::String(PhpString::from(out))
}

/// `strtoupper($value)`.
fn upper(value: &Value) -> String {
    value
        .to_php_string()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_uppercase()
}

/// `(int) $value`.
fn int(value: &Value) -> i64 {
    ops::to_int(value)
}

/// Applies a strategy to the arguments of a command.
pub fn apply(strategy: Strategy, command: &mut Command, prefix: &[u8]) {
    if let Strategy::Custom(handler) = strategy {
        handler(command, prefix);
        return;
    }
    let id = command.id().to_owned();
    let args = command.arguments_mut();
    if args.is_empty() {
        return;
    }
    let n = count(args);
    let prefix_at = |args: &mut PhpArray, i: i64| {
        if let Some(value) = args.get_mut(&Key::Int(i)) {
            *value = prefixed(prefix, value);
        }
    };
    match strategy {
        Strategy::First => prefix_at(args, 0),
        Strategy::FirstTwo => {
            for i in 0..n.min(2) {
                prefix_at(args, i);
            }
        }
        Strategy::All => {
            for i in 0..n {
                prefix_at(args, i);
            }
        }
        Strategy::Interleaved => {
            for i in (0..n).step_by(2) {
                prefix_at(args, i);
            }
        }
        Strategy::SkipFirst => {
            for i in 1..n {
                prefix_at(args, i);
            }
        }
        Strategy::SkipLast => {
            for i in 0..n - 1 {
                prefix_at(args, i);
            }
        }
        Strategy::Sort => {
            prefix_at(args, 0);
            let mut i = 1;
            while i < n {
                match upper(&at(args, i)).as_str() {
                    "BY" | "STORE" => {
                        i += 1;
                        prefix_at(args, i);
                    }
                    "GET" => {
                        i += 1;
                        if upper(&at(args, i)) != "#" {
                            prefix_at(args, i);
                        }
                    }
                    "LIMIT" => i += 2,
                    _ => {}
                }
                i += 1;
            }
        }
        Strategy::EvalKeys => {
            // No argument after the last one is prefixed.
            for i in 2..int(&at(args, 1)).saturating_add(2).min(n) {
                prefix_at(args, i);
            }
        }
        Strategy::ZsetStore => {
            prefix_at(args, 0);
            // No argument after the last one is prefixed.
            for i in 2..int(&at(args, 1)).saturating_add(2).min(n) {
                prefix_at(args, i);
            }
        }
        Strategy::Migrate => prefix_at(args, 2),
        Strategy::Georadius => {
            prefix_at(args, 0);
            let start = if id == "GEORADIUS" { 5 } else { 4 };
            let mut i = start;
            while i < n {
                if matches!(upper(&at(args, i)).as_str(), "STORE" | "STOREDIST") {
                    i += 1;
                    prefix_at(args, i);
                }
                i += 1;
            }
        }
        // Called above, before the check for arguments.
        Strategy::Custom(_) => {}
    }
}

/// The strategy of each command `KeyPrefixProcessor::__construct()` lists, in its order.
pub(crate) const COMMANDS: &[(&str, Strategy)] = &[
    ("EXISTS", Strategy::All),
    ("DEL", Strategy::All),
    ("TYPE", Strategy::First),
    ("KEYS", Strategy::First),
    ("RENAME", Strategy::All),
    ("RENAMENX", Strategy::All),
    ("EXPIRE", Strategy::First),
    ("EXPIREAT", Strategy::First),
    ("TTL", Strategy::First),
    ("MOVE", Strategy::First),
    ("SORT", Strategy::Sort),
    ("DUMP", Strategy::First),
    ("RESTORE", Strategy::First),
    ("SET", Strategy::First),
    ("SETNX", Strategy::First),
    ("MSET", Strategy::Interleaved),
    ("MSETNX", Strategy::Interleaved),
    ("GET", Strategy::First),
    ("MGET", Strategy::All),
    ("GETSET", Strategy::First),
    ("INCR", Strategy::First),
    ("INCRBY", Strategy::First),
    ("DECR", Strategy::First),
    ("DECRBY", Strategy::First),
    ("RPUSH", Strategy::First),
    ("LPUSH", Strategy::First),
    ("LLEN", Strategy::First),
    ("LRANGE", Strategy::First),
    ("LTRIM", Strategy::First),
    ("LINDEX", Strategy::First),
    ("LSET", Strategy::First),
    ("LREM", Strategy::First),
    ("LPOP", Strategy::First),
    ("RPOP", Strategy::First),
    ("RPOPLPUSH", Strategy::All),
    ("SADD", Strategy::First),
    ("SREM", Strategy::First),
    ("SPOP", Strategy::First),
    ("SMOVE", Strategy::SkipLast),
    ("SCARD", Strategy::First),
    ("SISMEMBER", Strategy::First),
    ("SINTER", Strategy::All),
    ("SINTERSTORE", Strategy::All),
    ("SUNION", Strategy::All),
    ("SUNIONSTORE", Strategy::All),
    ("SDIFF", Strategy::All),
    ("SDIFFSTORE", Strategy::All),
    ("SMEMBERS", Strategy::First),
    ("SMISMEMBER", Strategy::First),
    ("SRANDMEMBER", Strategy::First),
    ("ZADD", Strategy::First),
    ("ZINCRBY", Strategy::First),
    ("ZREM", Strategy::First),
    ("ZRANGE", Strategy::First),
    ("ZREVRANGE", Strategy::First),
    ("ZRANGEBYSCORE", Strategy::First),
    ("ZCARD", Strategy::First),
    ("ZSCORE", Strategy::First),
    ("ZREMRANGEBYSCORE", Strategy::First),
    ("SETEX", Strategy::First),
    ("APPEND", Strategy::First),
    ("SUBSTR", Strategy::First),
    ("BLPOP", Strategy::SkipLast),
    ("BRPOP", Strategy::SkipLast),
    ("ZUNIONSTORE", Strategy::ZsetStore),
    ("ZINTERSTORE", Strategy::ZsetStore),
    ("ZCOUNT", Strategy::First),
    ("ZRANK", Strategy::First),
    ("ZREVRANK", Strategy::First),
    ("ZREMRANGEBYRANK", Strategy::First),
    ("HSET", Strategy::First),
    ("HSETNX", Strategy::First),
    ("HMSET", Strategy::First),
    ("HINCRBY", Strategy::First),
    ("HGET", Strategy::First),
    ("HMGET", Strategy::First),
    ("HDEL", Strategy::First),
    ("HEXISTS", Strategy::First),
    ("HLEN", Strategy::First),
    ("HKEYS", Strategy::First),
    ("HVALS", Strategy::First),
    ("HGETALL", Strategy::First),
    ("SUBSCRIBE", Strategy::All),
    ("UNSUBSCRIBE", Strategy::All),
    ("PSUBSCRIBE", Strategy::All),
    ("PUNSUBSCRIBE", Strategy::All),
    ("PUBLISH", Strategy::First),
    ("PERSIST", Strategy::First),
    ("STRLEN", Strategy::First),
    ("SETRANGE", Strategy::First),
    ("GETRANGE", Strategy::First),
    ("SETBIT", Strategy::First),
    ("GETBIT", Strategy::First),
    ("RPUSHX", Strategy::First),
    ("LPUSHX", Strategy::First),
    ("LINSERT", Strategy::First),
    ("BRPOPLPUSH", Strategy::SkipLast),
    ("ZREVRANGEBYSCORE", Strategy::First),
    ("WATCH", Strategy::All),
    ("PTTL", Strategy::First),
    ("PEXPIRE", Strategy::First),
    ("PEXPIREAT", Strategy::First),
    ("PSETEX", Strategy::First),
    ("INCRBYFLOAT", Strategy::First),
    ("BITOP", Strategy::SkipFirst),
    ("BITCOUNT", Strategy::First),
    ("HINCRBYFLOAT", Strategy::First),
    ("EVAL", Strategy::EvalKeys),
    ("EVALSHA", Strategy::EvalKeys),
    ("MIGRATE", Strategy::Migrate),
    ("SSCAN", Strategy::First),
    ("ZSCAN", Strategy::First),
    ("HSCAN", Strategy::First),
    ("PFADD", Strategy::First),
    ("PFCOUNT", Strategy::All),
    ("PFMERGE", Strategy::All),
    ("ZLEXCOUNT", Strategy::First),
    ("ZRANGEBYLEX", Strategy::First),
    ("ZREMRANGEBYLEX", Strategy::First),
    ("ZREVRANGEBYLEX", Strategy::First),
    ("BITPOS", Strategy::First),
    ("HSTRLEN", Strategy::First),
    ("BITFIELD", Strategy::First),
    ("GEOADD", Strategy::First),
    ("GEOHASH", Strategy::First),
    ("GEOPOS", Strategy::First),
    ("GEODIST", Strategy::First),
    ("GEORADIUS", Strategy::Georadius),
    ("GEORADIUSBYMEMBER", Strategy::Georadius),
    ("XADD", Strategy::First),
    ("XRANGE", Strategy::First),
    ("XREVRANGE", Strategy::First),
    ("XDEL", Strategy::First),
    ("XLEN", Strategy::First),
    ("XACK", Strategy::First),
    ("XTRIM", Strategy::First),
    ("ZPOPMIN", Strategy::First),
    ("ZPOPMAX", Strategy::First),
    ("GETDEL", Strategy::First),
    ("ZMSCORE", Strategy::First),
    ("LMOVE", Strategy::FirstTwo),
    ("BLMOVE", Strategy::FirstTwo),
    ("GEOSEARCH", Strategy::First),
    ("EXPIRETIME", Strategy::First),
    ("JSON.ARRAPPEND", Strategy::First),
    ("JSON.ARRINDEX", Strategy::First),
    ("JSON.ARRINSERT", Strategy::First),
    ("JSON.ARRLEN", Strategy::First),
    ("JSON.ARRPOP", Strategy::First),
    ("JSON.ARRTRIM", Strategy::First),
    ("JSON.CLEAR", Strategy::First),
    ("JSON.DEL", Strategy::First),
    ("JSON.FORGET", Strategy::First),
    ("JSON.GET", Strategy::First),
    ("JSON.MGET", Strategy::All),
    ("JSON.NUMINCRBY", Strategy::First),
    ("JSON.OBJKEYS", Strategy::First),
    ("JSON.OBJLEN", Strategy::First),
    ("JSON.RESP", Strategy::First),
    ("JSON.SET", Strategy::First),
    ("JSON.STRAPPEND", Strategy::First),
    ("JSON.STRLEN", Strategy::First),
    ("JSON.TOGGLE", Strategy::First),
    ("JSON.TYPE", Strategy::First),
    ("BF.ADD", Strategy::First),
    ("BF.EXISTS", Strategy::First),
    ("BF.INFO", Strategy::First),
    ("BF.INSERT", Strategy::First),
    ("BF.LOADCHUNK", Strategy::First),
    ("BF.MADD", Strategy::First),
    ("BF.MEXISTS", Strategy::First),
    ("BF.RESERVE", Strategy::First),
    ("BF.SCANDUMP", Strategy::First),
    ("CF.ADD", Strategy::First),
    ("CF.ADDNX", Strategy::First),
    ("CF.COUNT", Strategy::First),
    ("CF.DEL", Strategy::First),
    ("CF.EXISTS", Strategy::First),
    ("CF.INFO", Strategy::First),
    ("CF.INSERT", Strategy::First),
    ("CF.INSERTNX", Strategy::First),
    ("CF.LOADCHUNK", Strategy::First),
    ("CF.MEXISTS", Strategy::First),
    ("CF.RESERVE", Strategy::First),
    ("CF.SCANDUMP", Strategy::First),
    ("CMS.INCRBY", Strategy::First),
    ("CMS.INFO", Strategy::First),
    ("CMS.INITBYDIM", Strategy::First),
    ("CMS.INITBYPROB", Strategy::First),
    ("CMS.QUERY", Strategy::First),
    ("TDIGEST.ADD", Strategy::First),
    ("TDIGEST.BYRANK", Strategy::First),
    ("TDIGEST.BYREVRANK", Strategy::First),
    ("TDIGEST.CDF", Strategy::First),
    ("TDIGEST.CREATE", Strategy::First),
    ("TDIGEST.INFO", Strategy::First),
    ("TDIGEST.MAX", Strategy::First),
    ("TDIGEST.MIN", Strategy::First),
    ("TDIGEST.QUANTILE", Strategy::First),
    ("TDIGEST.RANK", Strategy::First),
    ("TDIGEST.RESET", Strategy::First),
    ("TDIGEST.REVRANK", Strategy::First),
    ("TDIGEST.TRIMMED_MEAN", Strategy::First),
    ("TOPK.ADD", Strategy::First),
    ("TOPK.INCRBY", Strategy::First),
    ("TOPK.INFO", Strategy::First),
    ("TOPK.LIST", Strategy::First),
    ("TOPK.QUERY", Strategy::First),
    ("TOPK.RESERVE", Strategy::First),
    ("FT.AGGREGATE", Strategy::First),
    ("FT.ALTER", Strategy::First),
    ("FT.CREATE", Strategy::First),
    ("FT.DROPINDEX", Strategy::First),
    ("FT.EXPLAIN", Strategy::First),
    ("FT.INFO", Strategy::First),
    ("FT.PROFILE", Strategy::First),
    ("FT.SEARCH", Strategy::First),
    ("FT.SPELLCHECK", Strategy::First),
    ("FT.SYNDUMP", Strategy::First),
    ("FT.SYNUPDATE", Strategy::First),
    ("FT.TAGVALS", Strategy::First),
    ("TS.ADD", Strategy::First),
    ("TS.ALTER", Strategy::First),
    ("TS.CREATE", Strategy::First),
    ("TS.DECRBY", Strategy::First),
    ("TS.DEL", Strategy::First),
    ("TS.GET", Strategy::First),
    ("TS.INCRBY", Strategy::First),
    ("TS.INFO", Strategy::First),
    ("TS.MGET", Strategy::First),
    ("TS.MRANGE", Strategy::First),
    ("TS.MREVRANGE", Strategy::First),
    ("TS.QUERYINDEX", Strategy::First),
    ("TS.RANGE", Strategy::First),
    ("TS.REVRANGE", Strategy::First),
];
