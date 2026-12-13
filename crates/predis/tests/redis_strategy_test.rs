//! Port of tests/Predis/Cluster/RedisStrategyTest.php.
//!
//! Upstream's commands come from the command factory; here they are raw
//! commands with the arguments the factory would give (the port
//! registers only the commands symfony/cache sends). `testKeysForScriptCommand`
//! needs `ScriptCommand`, which is not ported.
//!
//! Upstream: predis/predis tests/Predis/Cluster/RedisStrategyTest.php

use php_value::Value;
use predis::cluster::{Handler, RedisStrategy};
use predis::{Command, ExceptionClass};

/// `getExpectedCommands()`: each command and the kind of its keys.
const EXPECTED_COMMANDS: &[(&str, &str)] = &[
    // commands operating on the key space
    ("EXISTS", "keys-all"),
    ("DEL", "keys-all"),
    ("TYPE", "keys-first"),
    ("EXPIRE", "keys-first"),
    ("EXPIREAT", "keys-first"),
    ("PERSIST", "keys-first"),
    ("PEXPIRE", "keys-first"),
    ("PEXPIREAT", "keys-first"),
    ("TTL", "keys-first"),
    ("PTTL", "keys-first"),
    ("SORT", "keys-first"),
    ("DUMP", "keys-first"),
    ("RESTORE", "keys-first"),
    ("FLUSHDB", "keys-fake"),
    // commands operating on string values
    ("APPEND", "keys-first"),
    ("DECR", "keys-first"),
    ("DECRBY", "keys-first"),
    ("GET", "keys-first"),
    ("GETBIT", "keys-first"),
    ("MGET", "keys-all"),
    ("SET", "keys-first"),
    ("GETRANGE", "keys-first"),
    ("GETSET", "keys-first"),
    ("INCR", "keys-first"),
    ("INCRBY", "keys-first"),
    ("INCRBYFLOAT", "keys-first"),
    ("SETBIT", "keys-first"),
    ("SETEX", "keys-first"),
    ("MSET", "keys-interleaved"),
    ("MSETNX", "keys-interleaved"),
    ("SETNX", "keys-first"),
    ("SETRANGE", "keys-first"),
    ("STRLEN", "keys-first"),
    ("SUBSTR", "keys-first"),
    ("BITOP", "keys-bitop"),
    ("BITCOUNT", "keys-first"),
    ("BITFIELD", "keys-first"),
    // commands operating on lists
    ("LINSERT", "keys-first"),
    ("LINDEX", "keys-first"),
    ("LLEN", "keys-first"),
    ("LPOP", "keys-first"),
    ("RPOP", "keys-first"),
    ("RPOPLPUSH", "keys-all"),
    ("BLPOP", "keys-blockinglist"),
    ("BRPOP", "keys-blockinglist"),
    ("BRPOPLPUSH", "keys-blockinglist"),
    ("LPUSH", "keys-first"),
    ("LPUSHX", "keys-first"),
    ("RPUSH", "keys-first"),
    ("RPUSHX", "keys-first"),
    ("LRANGE", "keys-first"),
    ("LREM", "keys-first"),
    ("LSET", "keys-first"),
    ("LTRIM", "keys-first"),
    // commands operating on sets
    ("SADD", "keys-first"),
    ("SCARD", "keys-first"),
    ("SDIFF", "keys-all"),
    ("SDIFFSTORE", "keys-all"),
    ("SINTER", "keys-all"),
    ("SINTERSTORE", "keys-all"),
    ("SUNION", "keys-all"),
    ("SUNIONSTORE", "keys-all"),
    ("SISMEMBER", "keys-first"),
    ("SMEMBERS", "keys-first"),
    ("SSCAN", "keys-first"),
    ("SPOP", "keys-first"),
    ("SRANDMEMBER", "keys-first"),
    ("SREM", "keys-first"),
    // commands operating on sorted sets
    ("ZADD", "keys-first"),
    ("ZCARD", "keys-first"),
    ("ZCOUNT", "keys-first"),
    ("ZINCRBY", "keys-first"),
    ("ZINTERSTORE", "keys-zaggregated"),
    ("ZRANGE", "keys-first"),
    ("ZRANGEBYSCORE", "keys-first"),
    ("ZRANK", "keys-first"),
    ("ZREM", "keys-first"),
    ("ZREMRANGEBYRANK", "keys-first"),
    ("ZREMRANGEBYSCORE", "keys-first"),
    ("ZREVRANGE", "keys-first"),
    ("ZREVRANGEBYSCORE", "keys-first"),
    ("ZREVRANK", "keys-first"),
    ("ZSCORE", "keys-first"),
    ("ZUNIONSTORE", "keys-zaggregated"),
    ("ZSCAN", "keys-first"),
    ("ZLEXCOUNT", "keys-first"),
    ("ZRANGEBYLEX", "keys-first"),
    ("ZREMRANGEBYLEX", "keys-first"),
    ("ZREVRANGEBYLEX", "keys-first"),
    // commands operating on hashes
    ("HDEL", "keys-first"),
    ("HEXISTS", "keys-first"),
    ("HGET", "keys-first"),
    ("HGETALL", "keys-first"),
    ("HMGET", "keys-first"),
    ("HMSET", "keys-first"),
    ("HINCRBY", "keys-first"),
    ("HINCRBYFLOAT", "keys-first"),
    ("HKEYS", "keys-first"),
    ("HLEN", "keys-first"),
    ("HSET", "keys-first"),
    ("HSETNX", "keys-first"),
    ("HVALS", "keys-first"),
    ("HSCAN", "keys-first"),
    ("HSTRLEN", "keys-first"),
    // commands operating on HyperLogLog
    ("PFADD", "keys-first"),
    ("PFCOUNT", "keys-all"),
    ("PFMERGE", "keys-all"),
    // scripting
    ("EVAL", "keys-script"),
    ("EVALSHA", "keys-script"),
    ("EVAL_RO", "keys-script-ro"),
    ("EVALSHA_RO", "keys-script-ro"),
    // server
    ("INFO", "keys-fake"),
    // commands performing geospatial operations
    ("GEOADD", "keys-first"),
    ("GEOHASH", "keys-first"),
    ("GEOPOS", "keys-first"),
    ("GEODIST", "keys-first"),
    ("GEORADIUS", "keys-georadius"),
    ("GEORADIUSBYMEMBER", "keys-georadius"),
    // cluster
    ("CLUSTER", "keys-fake"),
];

/// `getExpectedCommands($type)`.
fn expected_commands(kind: &str) -> Vec<&'static str> {
    EXPECTED_COMMANDS
        .iter()
        .filter(|(_, k)| *k == kind)
        .map(|(id, _)| *id)
        .collect()
}

/// `$commands->create($id, $arguments)`.
fn command(id: &str, arguments: &[Value]) -> Command {
    Command::raw(id, arguments.to_vec())
}

fn s(value: &str) -> Value {
    Value::from(value)
}

#[test]
fn testSupportsKeyTags() {
    let strategy = RedisStrategy::new();
    assert_eq!(12182, strategy.slot_by_key(b"{foo}"));
    assert_eq!(12182, strategy.slot_by_key(b"{foo}:bar"));
    assert_eq!(12182, strategy.slot_by_key(b"{foo}:baz"));
    assert_eq!(12182, strategy.slot_by_key(b"bar:{foo}:baz"));
    assert_eq!(12182, strategy.slot_by_key(b"bar:{foo}:{baz}"));
    assert_eq!(12182, strategy.slot_by_key(b"bar:{foo}:baz{}"));
    assert_eq!(9415, strategy.slot_by_key(b"{}bar:{foo}:baz"));
    assert_eq!(0, strategy.slot_by_key(b""));
    assert_eq!(15257, strategy.slot_by_key(b"{}"));
}

#[test]
fn testSupportedCommands() {
    let strategy = RedisStrategy::new();
    let expected: Vec<&str> = EXPECTED_COMMANDS.iter().map(|(id, _)| *id).collect();
    assert_eq!(expected, strategy.supported_commands());
}

#[test]
fn testReturnsNullOnUnsupportedCommand() {
    let strategy = RedisStrategy::new();
    assert_eq!(None, strategy.slot(&command("ping", &[])));
}

#[test]
fn testFirstKeyCommands() {
    let strategy = RedisStrategy::new();
    for id in expected_commands("keys-first") {
        assert!(strategy.slot(&command(id, &[s("key")])).is_some(), "{id}");
    }
}

#[test]
fn testAllKeysCommandsWithOneKey() {
    let strategy = RedisStrategy::new();
    for id in expected_commands("keys-all") {
        assert!(strategy.slot(&command(id, &[s("key")])).is_some(), "{id}");
    }
}

#[test]
fn testAllKeysCommandsWithMoreKeys() {
    let strategy = RedisStrategy::new();
    for id in expected_commands("keys-all") {
        let arguments = [s("key1"), s("key2")];
        assert!(strategy.slot(&command(id, &arguments)).is_none(), "{id}");
    }
}

#[test]
fn testInterleavedKeysCommandsWithOneKey() {
    let strategy = RedisStrategy::new();
    for id in expected_commands("keys-interleaved") {
        let arguments = [s("key:1"), s("value1")];
        assert!(strategy.slot(&command(id, &arguments)).is_some(), "{id}");
    }
}

#[test]
fn testInterleavedKeysCommandsWithMoreKeys() {
    let strategy = RedisStrategy::new();
    for id in expected_commands("keys-interleaved") {
        let arguments = [s("key:1"), s("value1"), s("key:2"), s("value2")];
        assert!(strategy.slot(&command(id, &arguments)).is_none(), "{id}");
    }
}

#[test]
fn testFakeKeyCommandsWithOneKey() {
    let strategy = RedisStrategy::new();
    for id in expected_commands("keys-fake") {
        assert!(strategy.slot(&command(id, &[])).is_some(), "{id}");
    }
}

#[test]
fn testKeysForSortCommand() {
    let strategy = RedisStrategy::new();
    assert!(strategy.slot(&command("SORT", &[s("{key}:1")])).is_some());
    // the factory gives ['STORE' => '{key}:2'] as STORE {key}:2
    let arguments = [s("{key}:1"), s("STORE"), s("{key}:2")];
    assert!(strategy.slot(&command("SORT", &arguments)).is_some());
}

#[test]
fn testKeysForBlockingListCommandsWithOneKey() {
    let strategy = RedisStrategy::new();
    for id in expected_commands("keys-blockinglist") {
        let arguments = [s("key:1"), Value::Int(10)];
        assert!(strategy.slot(&command(id, &arguments)).is_some(), "{id}");
    }
}

#[test]
fn testKeysForBlockingListCommandsWithMoreKeys() {
    let strategy = RedisStrategy::new();
    for id in expected_commands("keys-blockinglist") {
        let arguments = [s("key:1"), s("key:2"), Value::Int(10)];
        assert!(strategy.slot(&command(id, &arguments)).is_none(), "{id}");
    }
}

#[test]
fn testKeysForGeoradiusCommand() {
    let strategy = RedisStrategy::new();
    let arguments = [
        s("{key}:1"),
        Value::Int(10),
        Value::Int(10),
        Value::Int(1),
        s("km"),
    ];
    assert!(strategy.slot(&command("GEORADIUS", &arguments)).is_some());
    let arguments = [
        s("{key}:1"),
        Value::Int(10),
        Value::Int(10),
        Value::Int(1),
        s("km"),
        s("store"),
        s("{key}:2"),
        s("storedist"),
        s("{key}:3"),
    ];
    assert!(strategy.slot(&command("GEORADIUS", &arguments)).is_some());
}

#[test]
fn testKeysForGeoradiusByMemberCommand() {
    let strategy = RedisStrategy::new();
    let arguments = [s("{key}:1"), s("member"), Value::Int(1), s("km")];
    assert!(
        strategy
            .slot(&command("GEORADIUSBYMEMBER", &arguments))
            .is_some()
    );
    let arguments = [
        s("{key}:1"),
        s("member"),
        Value::Int(1),
        s("km"),
        s("store"),
        s("{key}:2"),
        s("storedist"),
        s("{key}:3"),
    ];
    assert!(
        strategy
            .slot(&command("GEORADIUSBYMEMBER", &arguments))
            .is_some()
    );
}

#[test]
fn testKeysForEvalCommand() {
    let strategy = RedisStrategy::new();
    for id in expected_commands("keys-script") {
        let arguments = [s("%SCRIPT%"), Value::Int(1), s("key:1"), s("value1")];
        assert!(strategy.slot(&command(id, &arguments)).is_some(), "{id}");
    }
}

#[test]
fn testKeysForEvalReadOnlyCommand() {
    let strategy = RedisStrategy::new();
    for id in expected_commands("keys-script-ro") {
        // the factory gives ['%SCRIPT%', ['key:1'], 'value1'] as the
        // script, the number of keys, the keys and the arguments
        let arguments = [s("%SCRIPT%"), Value::Int(1), s("key:1"), s("value1")];
        assert!(strategy.slot(&command(id, &arguments)).is_some(), "{id}");
    }
}

#[test]
fn testUnsettingCommandHandler() {
    let mut strategy = RedisStrategy::new();
    strategy.set_command_handler("set", None);
    strategy.set_command_handler("get", None);
    let arguments = [s("key"), s("value")];
    assert_eq!(None, strategy.slot(&command("set", &arguments)));
    assert_eq!(None, strategy.slot(&command("get", &[s("key")])));
}

#[test]
fn testSettingCustomCommandHandler() {
    /// The callable: it is given the command and gives 'key'.
    #[expect(
        clippy::unnecessary_wraps,
        reason = "the handler type returns an Option"
    )]
    fn handler(command: &Command) -> Option<Vec<u8>> {
        assert_eq!("GET", command.id());
        Some(b"key".to_vec())
    }
    let mut strategy = RedisStrategy::new();
    strategy.set_command_handler("get", Some(Handler::Custom(handler)));
    assert!(strategy.slot(&command("get", &[s("key")])).is_some());
}

#[test]
fn testThrowsExceptionOnGetDistributorMethod() {
    let strategy = RedisStrategy::new();
    let error = strategy.distributor().unwrap_err();
    assert_eq!(ExceptionClass::NotSupported, error.class);
    assert_eq!(
        "Predis\\Cluster\\RedisStrategy does not provide an external distributor",
        error.message
    );
}
