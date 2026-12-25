//! Port of tests/Predis/Command/RedisFactoryTest.php.
//!
//! Upstream: predis/predis tests/Predis/Command/RedisFactoryTest.php

#![expect(
    clippy::disallowed_types,
    reason = "the tests compare processors by identity, as assertSame() does"
)]

use std::sync::{Arc, Mutex};

use php2rs_compatibility_tools::value::{PhpArray, PhpString, Value};
use php2rs_predis_predis::command::Definition;
use php2rs_predis_predis::command::factory::{Factory as _, RedisFactory};
use php2rs_predis_predis::processor::{Processor, ProcessorChain};
use php2rs_predis_predis::{Command, ExceptionClass};

use crate::support::{assert_arguments, assert_throws, vals};

/// `getExpectedCommands()`.
const EXPECTED_COMMANDS: &[&str] = &[
    "EXISTS",
    "DEL",
    "TYPE",
    "KEYS",
    "RANDOMKEY",
    "RENAME",
    "RENAMENX",
    "EXPIRE",
    "EXPIREAT",
    "TTL",
    "MOVE",
    "SORT",
    "DUMP",
    "RESTORE",
    "SET",
    "SETNX",
    "MSET",
    "MSETNX",
    "GET",
    "MGET",
    "GETSET",
    "INCR",
    "INCRBY",
    "DECR",
    "DECRBY",
    "RPUSH",
    "LPUSH",
    "LLEN",
    "LRANGE",
    "LTRIM",
    "LINDEX",
    "LSET",
    "LREM",
    "LPOP",
    "RPOP",
    "RPOPLPUSH",
    "SADD",
    "SREM",
    "SPOP",
    "SMOVE",
    "SCARD",
    "SISMEMBER",
    "SINTER",
    "SINTERSTORE",
    "SUNION",
    "SUNIONSTORE",
    "SDIFF",
    "SDIFFSTORE",
    "SMEMBERS",
    "SRANDMEMBER",
    "ZADD",
    "ZINCRBY",
    "ZREM",
    "ZRANGE",
    "ZREVRANGE",
    "ZRANGEBYSCORE",
    "ZCARD",
    "ZSCORE",
    "ZREMRANGEBYSCORE",
    "PING",
    "AUTH",
    "SELECT",
    "ECHO",
    "QUIT",
    "INFO",
    "SLAVEOF",
    "MONITOR",
    "DBSIZE",
    "FLUSHDB",
    "FLUSHALL",
    "SAVE",
    "BGSAVE",
    "LASTSAVE",
    "SHUTDOWN",
    "BGREWRITEAOF",
    "SETEX",
    "APPEND",
    "SUBSTR",
    "BLPOP",
    "BRPOP",
    "ZUNIONSTORE",
    "ZINTERSTORE",
    "ZCOUNT",
    "ZRANK",
    "ZREVRANK",
    "ZREMRANGEBYRANK",
    "HSET",
    "HSETNX",
    "HMSET",
    "HINCRBY",
    "HGET",
    "HMGET",
    "HDEL",
    "HEXISTS",
    "HLEN",
    "HKEYS",
    "HVALS",
    "HGETALL",
    "MULTI",
    "EXEC",
    "DISCARD",
    "SUBSCRIBE",
    "UNSUBSCRIBE",
    "PSUBSCRIBE",
    "PUNSUBSCRIBE",
    "PUBLISH",
    "CONFIG",
    "PERSIST",
    "STRLEN",
    "SETRANGE",
    "GETRANGE",
    "SETBIT",
    "GETBIT",
    "RPUSHX",
    "LPUSHX",
    "LINSERT",
    "BRPOPLPUSH",
    "ZREVRANGEBYSCORE",
    "WATCH",
    "UNWATCH",
    "OBJECT",
    "SLOWLOG",
    "CLIENT",
    "PTTL",
    "PEXPIRE",
    "PEXPIREAT",
    "MIGRATE",
    "PSETEX",
    "INCRBYFLOAT",
    "BITOP",
    "BITCOUNT",
    "HINCRBYFLOAT",
    "EVAL",
    "EVALSHA",
    "SCRIPT",
    "TIME",
    "SENTINEL",
    "SCAN",
    "BITPOS",
    "SSCAN",
    "ZSCAN",
    "ZLEXCOUNT",
    "ZRANGEBYLEX",
    "ZREMRANGEBYLEX",
    "ZREVRANGEBYLEX",
    "HSCAN",
    "PUBSUB",
    "PFADD",
    "PFCOUNT",
    "PFMERGE",
    "COMMAND",
    "HSTRLEN",
    "BITFIELD",
    "GEOADD",
    "GEOHASH",
    "GEOPOS",
    "GEODIST",
    "GEORADIUS",
    "GEORADIUSBYMEMBER",
    "JSONSET",
    "JSONGET",
    "JSONARRAPPEND",
    "JSONARRINDEX",
    "JSONARRINSERT",
    "JSONARRLEN",
    "JSONARRPOP",
    "JSONARRTRIM",
    "JSONCLEAR",
    "JSONDEBUG",
    "JSONDEL",
    "JSONFORGET",
    "JSONMGET",
    "JSONNUMINCRBY",
    "JSONOBJKEYS",
    "JSONOBJLEN",
    "JSONRESP",
    "JSONSTRAPPEND",
    "JSONSTRLEN",
    "JSONTOGGLE",
    "JSONTYPE",
    "BFADD",
    "BFEXISTS",
    "BFINFO",
    "BFINSERT",
    "BFLOADCHUNK",
    "BFMADD",
    "BFMEXISTS",
    "BFRESERVE",
    "BFSCANDUMP",
    "CMSINCRBY",
    "CMSINFO",
    "CMSINITBYDIM",
    "CMSINITBYPROB",
    "CMSMERGE",
    "CMSQUERY",
    "CFADD",
    "CFADDNX",
    "CFCOUNT",
    "CFDEL",
    "CFEXISTS",
    "CFINFO",
    "CFINSERT",
    "CFINSERTNX",
    "CFLOADCHUNK",
    "CFMEXISTS",
    "CFRESERVE",
    "CFSCANDUMP",
    "TDIGESTADD",
    "TDIGESTBYRANK",
    "TDIGESTBYREVRANK",
    "TDIGESTCDF",
    "TDIGESTCREATE",
    "TDIGESTINFO",
    "TDIGESTMAX",
    "TDIGESTMERGE",
    "TDIGESTMIN",
    "TDIGESTQUANTILE",
    "TDIGESTRANK",
    "TDIGESTRESET",
    "TDIGESTREVRANK",
    "TDIGESTTRIMMED_MEAN",
    "TOPKADD",
    "TOPKINCRBY",
    "TOPKINFO",
    "TOPKLIST",
    "TOPKQUERY",
    "TOPKRESERVE",
    "FTALIASADD",
    "FTALIASDEL",
    "FTALIASUPDATE",
    "FTALTER",
    "FTCONFIG",
    "FTCREATE",
    "FTDICTADD",
    "FTDICTDEL",
    "FTDICTDUMP",
    "FTDROPINDEX",
    "FTINFO",
    "FTPROFILE",
    "FTSEARCH",
    "FTSPELLCHECK",
    "FTSUGADD",
    "FTSUGDEL",
    "FTSUGGET",
    "FTSUGLEN",
    "FTSYNDUMP",
    "FTSYNUPDATE",
    "FTTAGVALS",
];

const PING: &str = "Predis\\Command\\Redis\\PING";
const MOCK: Definition = Definition::new("Mock_CommandInterface", "MOCK");

/// A processor that makes the arguments upper case, and keeps those of
/// each command that it was given.
#[derive(Debug, Default)]
struct Upper(Mutex<Vec<PhpArray>>);

impl Processor for Upper {
    fn process(&self, command: &mut Command) {
        let upper = command.arguments().values().map(|argument| {
            let text = argument.to_php_string().unwrap();
            Value::from(PhpString::from(text.to_ascii_uppercase()))
        });
        command.set_raw_arguments(PhpArray::list(upper));
        self.0.lock().unwrap().push(command.arguments().clone());
    }
}

#[test]
fn testSupportedCommands() {
    let factory = RedisFactory::new();
    for command_id in EXPECTED_COMMANDS {
        assert!(
            factory.supports(&[command_id]),
            "Command factory does not support {command_id}"
        );
    }
}

#[test]
fn testSupportCommand() {
    let factory = RedisFactory::new();
    assert!(factory.supports(&["info"]));
    assert!(factory.supports(&["INFO"]));
    assert!(!factory.supports(&["unknown"]));
    assert!(!factory.supports(&["UNKNOWN"]));
}

#[test]
fn testSupportCommands() {
    let factory = RedisFactory::new();
    assert!(factory.supports(&["get", "set"]));
    assert!(factory.supports(&["GET", "SET"]));
    assert!(!factory.supports(&["get", "unknown"]));
    assert!(!factory.supports(&["unknown1", "unknown2"]));
}

#[test]
fn testGetCommandClass() {
    let factory = RedisFactory::new();
    assert_eq!(Some(PING), factory.command_class("ping").as_deref());
    assert_eq!(Some(PING), factory.command_class("PING").as_deref());
    assert_eq!(None, factory.command_class("unknown"));
    assert_eq!(None, factory.command_class("UNKNOWN"));
}

#[test]
fn testDefineCommand() {
    let mut factory = RedisFactory::new();
    factory.define("mock", MOCK);
    assert!(factory.supports(&["mock"]));
    assert!(factory.supports(&["MOCK"]));
    assert_eq!(
        Some(Command::new(MOCK).class()),
        factory.command_class("mock")
    );
}

#[test]
fn testUndefineCommandInClassAutoload() {
    let mut factory = RedisFactory::new();
    assert!(factory.supports(&["PING"]));
    assert_eq!(Some(PING), factory.command_class("PING").as_deref());

    factory.undefine("PING");
    assert!(!factory.supports(&["PING"]));
    assert_eq!(None, factory.command_class("PING"));
}

#[test]
fn testUndefineCommandInClassMap() {
    let mut factory = RedisFactory::new();
    factory.define("MOCK", MOCK);
    assert!(factory.supports(&["MOCK"]));
    assert_eq!(Some(MOCK.class()), factory.command_class("MOCK"));

    factory.undefine("MOCK");
    assert!(!factory.supports(&["MOCK"]));
    assert_eq!(None, factory.command_class("MOCK"));
}

#[test]
fn testCreateCommandWithoutArguments() {
    let command = RedisFactory::new().create("info", Vec::new()).unwrap();
    assert_eq!("INFO", command.id());
    assert!(command.arguments().is_empty());
}

#[test]
fn testCreateCommandWithArguments() {
    let arguments = vals!["foo", "bar"];
    let command = RedisFactory::new()
        .create("set", arguments.clone())
        .unwrap();
    assert_eq!("SET", command.id());
    assert_arguments(&arguments, command.arguments());
}

#[test]
fn testCreateUndefinedCommand() {
    assert_throws(
        RedisFactory::new().create("unknown", Vec::new()),
        ExceptionClass::Client,
        "Command `UNKNOWN` is not a registered Redis command.",
    );
}

#[test]
fn testGetDefaultProcessor() {
    assert!(RedisFactory::new().processor().is_none());
}

#[test]
fn testSetProcessor() {
    let processor: Arc<dyn Processor> = Arc::new(Upper::default());
    let mut factory = RedisFactory::new();
    factory.set_processor(Some(Arc::clone(&processor)));
    assert!(Arc::ptr_eq(&processor, factory.processor().unwrap()));
}

#[test]
fn testSetAndUnsetProcessor() {
    let processor: Arc<dyn Processor> = Arc::new(Upper::default());
    let mut factory = RedisFactory::new();
    factory.set_processor(Some(Arc::clone(&processor)));
    assert!(Arc::ptr_eq(&processor, factory.processor().unwrap()));

    factory.set_processor(None);
    assert!(factory.processor().is_none());
}

#[test]
fn testSingleProcessor() {
    let processor = Arc::new(Upper::default());
    let mut factory = RedisFactory::new();
    factory.set_processor(Some(Arc::<Upper>::clone(&processor)));
    let command = factory.create("set", vals!["foo", "bar"]).unwrap();

    let processed = processor.0.lock().unwrap().clone();
    assert_eq!(1, processed.len());
    assert_arguments(&vals!["FOO", "BAR"], &processed[0]);
    assert_arguments(&vals!["FOO", "BAR"], command.arguments());
}

#[test]
fn testChainOfProcessors() {
    let processor = Arc::new(Upper::default());
    let mut chain = ProcessorChain::default();
    chain.add(Arc::<Upper>::clone(&processor));
    chain.add(Arc::<Upper>::clone(&processor));

    let mut factory = RedisFactory::new();
    factory.set_processor(Some(Arc::new(chain)));
    factory.create("info", Vec::new()).unwrap();
    assert_eq!(2, processor.0.lock().unwrap().len());
}
