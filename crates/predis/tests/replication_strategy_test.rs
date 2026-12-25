//! Port of tests/Predis/Replication/ReplicationStrategyTest.php.
//!
//! Upstream: predis/predis tests/Predis/Replication/ReplicationStrategyTest.php

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::argument::{ByRadius, FromLonLat};
use php2rs_predis_predis::command::Definition;
use php2rs_predis_predis::replication::{ReadOnly, ReplicationStrategy};
use php2rs_predis_predis::{Command, ExceptionClass};
use rstest::rstest;

use crate::support::{assert_throws, assoc, vals};

/// `getExpectedCommands()`: the kind of each command.
const COMMANDS: &[(&str, &str)] = &[
    ("AUTH", "read"),
    ("SELECT", "read"),
    ("ECHO", "read"),
    ("QUIT", "read"),
    ("OBJECT", "read"),
    ("TIME", "read"),
    ("SHUTDOWN", "disallowed"),
    ("INFO", "disallowed"),
    ("DBSIZE", "disallowed"),
    ("LASTSAVE", "disallowed"),
    ("CONFIG", "disallowed"),
    ("MONITOR", "disallowed"),
    ("SLAVEOF", "disallowed"),
    ("SAVE", "disallowed"),
    ("BGSAVE", "disallowed"),
    ("BGREWRITEAOF", "disallowed"),
    ("SLOWLOG", "disallowed"),
    ("EXISTS", "read"),
    ("DEL", "write"),
    ("TYPE", "read"),
    ("EXPIRE", "write"),
    ("EXPIREAT", "write"),
    ("PERSIST", "write"),
    ("PEXPIRE", "write"),
    ("PEXPIREAT", "write"),
    ("TTL", "read"),
    ("PTTL", "write"),
    ("SORT", "variable"),
    ("KEYS", "read"),
    ("SCAN", "read"),
    ("RANDOMKEY", "read"),
    ("APPEND", "write"),
    ("DECR", "write"),
    ("DECRBY", "write"),
    ("GET", "read"),
    ("GETBIT", "read"),
    ("BITCOUNT", "read"),
    ("BITPOS", "read"),
    ("BITOP", "write"),
    ("MGET", "read"),
    ("SET", "write"),
    ("GETRANGE", "read"),
    ("GETSET", "write"),
    ("INCR", "write"),
    ("INCRBY", "write"),
    ("INCRBYFLOAT", "write"),
    ("SETBIT", "write"),
    ("SETEX", "write"),
    ("MSET", "write"),
    ("MSETNX", "write"),
    ("SETNX", "write"),
    ("SETRANGE", "write"),
    ("STRLEN", "read"),
    ("SUBSTR", "read"),
    ("BITFIELD", "variable"),
    ("LINSERT", "write"),
    ("LINDEX", "read"),
    ("LLEN", "read"),
    ("LPOP", "write"),
    ("RPOP", "write"),
    ("BLPOP", "write"),
    ("BRPOP", "write"),
    ("LPUSH", "write"),
    ("LPUSHX", "write"),
    ("RPUSH", "write"),
    ("RPUSHX", "write"),
    ("LRANGE", "read"),
    ("LREM", "write"),
    ("LSET", "write"),
    ("LTRIM", "write"),
    ("SADD", "write"),
    ("SCARD", "read"),
    ("SISMEMBER", "read"),
    ("SMEMBERS", "read"),
    ("SSCAN", "read"),
    ("SRANDMEMBER", "read"),
    ("SPOP", "write"),
    ("SREM", "write"),
    ("SINTER", "read"),
    ("SUNION", "read"),
    ("SDIFF", "read"),
    ("ZADD", "write"),
    ("ZCARD", "read"),
    ("ZCOUNT", "read"),
    ("ZINCRBY", "write"),
    ("ZRANGE", "read"),
    ("ZRANGEBYSCORE", "read"),
    ("ZRANK", "read"),
    ("ZREM", "write"),
    ("ZREMRANGEBYRANK", "write"),
    ("ZREMRANGEBYSCORE", "write"),
    ("ZREVRANGE", "read"),
    ("ZREVRANGEBYSCORE", "read"),
    ("ZREVRANK", "read"),
    ("ZSCORE", "read"),
    ("ZSCAN", "read"),
    ("ZLEXCOUNT", "read"),
    ("ZRANGEBYLEX", "read"),
    ("ZREMRANGEBYLEX", "write"),
    ("ZREVRANGEBYLEX", "read"),
    ("HDEL", "write"),
    ("HEXISTS", "read"),
    ("HGET", "read"),
    ("HGETALL", "read"),
    ("HMGET", "read"),
    ("HINCRBY", "write"),
    ("HINCRBYFLOAT", "write"),
    ("HKEYS", "read"),
    ("HLEN", "read"),
    ("HSET", "write"),
    ("HSETNX", "write"),
    ("HVALS", "read"),
    ("HSCAN", "read"),
    ("HSTRLEN", "read"),
    ("PFADD", "write"),
    ("PFMERGE", "write"),
    ("PFCOUNT", "read"),
    ("EVAL", "write"),
    ("EVALSHA", "write"),
    ("GEOADD", "write"),
    ("GEOHASH", "read"),
    ("GEOPOS", "read"),
    ("GEODIST", "read"),
    ("GEORADIUS", "variable"),
    ("GEORADIUSBYMEMBER", "variable"),
];

/// `$commands->create($commandID, $arguments)`.
fn command(id: &str, arguments: Vec<Value>) -> Command {
    Command::create(id, arguments).unwrap()
}

fn is_read(strategy: &ReplicationStrategy, command: &Command) -> bool {
    strategy.is_read_operation(command).unwrap()
}

#[test]
fn testLoadBalancing() {
    let mut strategy = ReplicationStrategy::new();
    let command = command("GET", vals!["key"]);
    assert!(is_read(&strategy, &command));
    strategy.disable_load_balancing();
    assert!(!is_read(&strategy, &command));
}

/// Asserts the kind of each command of `kind`.
fn assert_each(kind: &str, is_kind: impl Fn(&ReplicationStrategy, &Command) -> bool) {
    let strategy = ReplicationStrategy::new();
    let mut count = 0;
    for (id, _) in COMMANDS.iter().filter(|(_, k)| *k == kind) {
        // upstream creates them without arguments
        assert!(is_kind(&strategy, &Command::instance(id).unwrap()), "{id}");
        count += 1;
    }
    assert!(count > 0);
}

#[test]
fn testReadCommands() {
    assert_each("read", is_read);
}

#[test]
fn testWriteRequests() {
    assert_each("write", |strategy, command| !is_read(strategy, command));
}

#[test]
fn testDisallowedCommands() {
    assert_each("disallowed", ReplicationStrategy::is_disallowed_operation);
}

#[test]
fn testSortCommand() {
    let strategy = ReplicationStrategy::new();
    let sort = command("SORT", vals!["key:list"]);
    assert!(!is_read(&strategy, &sort));
    let store = assoc(&[("store", Value::from("key:stored"))]);
    let sort = command("SORT", vec!["key:list".into(), store.into()]);
    assert!(!is_read(&strategy, &sort));
}

#[rstest]
#[case::no_modifiers(vals!["key"], true)]
#[case::get(vals!["key", "GET", "u4", "0"], true)]
#[case::set(vals!["key", "SET", "u4", "0", 1], false)]
#[case::incrby(vals!["key", "INCRBY", "u4", "0", 1], false)]
#[case::get_and_incrby(vals!["key", "GET", "u4", "0", "INCRBY", "u4", "0", 1], false)]
#[case::get_and_set(vals!["key", "GET", "u4", "0", "SET", "u4", "0", 1], false)]
fn testBitFieldCommand(#[case] arguments: Vec<Value>, #[case] expected: bool) {
    let command = command("BITFIELD", arguments);
    assert_eq!(expected, is_read(&ReplicationStrategy::new(), &command));
}

/// `GEORADIUS` and `GEORADIUSBYMEMBER` with these arguments after the unit.
fn assert_georadius(id: &str) {
    let strategy = ReplicationStrategy::new();
    let with = |more: Vec<Value>| {
        let arguments = [vals!["key:geo", 15, 37, 200, "km"], more].concat();
        is_read(&strategy, &command(id, arguments))
    };
    assert!(with(Vec::new()));
    assert!(!with(vals!["store", "key:store"]));
    assert!(!with(vals!["storedist", "key:storedist"]));
}

#[test]
fn testGeoradiusCommand() {
    assert_georadius("GEORADIUS");
}

#[test]
fn testGeoradiusByMemberCommand() {
    assert_georadius("GEORADIUSBYMEMBER");
}

#[test]
fn testGeosearchCommand() {
    let arguments = vec![
        "key".into(),
        Value::new_object(FromLonLat::new(1.1, 2.2)),
        Value::new_object(ByRadius::new(1, "km").unwrap()),
    ];
    let command = command("GEOSEARCH", arguments);
    assert!(is_read(&ReplicationStrategy::new(), &command));
}

#[test]
fn testUsingDisallowedCommandThrowsException() {
    assert_throws(
        ReplicationStrategy::new().is_read_operation(&command("INFO", Vec::new())),
        ExceptionClass::NotSupported,
        "The command 'INFO' is not allowed in replication mode",
    );
}

/// The mocked command, whose id is `CMDTEST`.
fn unknown() -> Command {
    Command::raw("CMDTEST", Vec::new())
}

#[test]
fn testDefaultIsWriteOperation() {
    assert!(!is_read(&ReplicationStrategy::new(), &unknown()));
}

#[test]
fn testCanSetCommandAsReadOperation() {
    let mut strategy = ReplicationStrategy::new();
    strategy.set_command_read_only("CMDTEST", ReadOnly::Always);
    assert!(is_read(&strategy, &unknown()));
}

#[test]
fn testCanSetCommandAsWriteOperation() {
    let mut strategy = ReplicationStrategy::new();
    strategy.set_command_read_only("CMDTEST", ReadOnly::Never);
    assert!(!is_read(&strategy, &unknown()));
    strategy.set_command_read_only("GET", ReadOnly::Never);
    assert!(!is_read(&strategy, &unknown()));
}

/// `$command->getArgument($index) === true`.
fn is_true(command: &Command, index: usize) -> bool {
    matches!(command.argument(index), Some(Value::Bool(true)))
}

#[test]
fn testCanUseCallableToCheckCommand() {
    let mut strategy = ReplicationStrategy::new();
    let check = ReadOnly::When(|command| is_true(command, 1));
    strategy.set_command_read_only("SET", check);
    assert!(!is_read(
        &strategy,
        &command("SET", vals!["trigger", false])
    ));
    assert!(is_read(&strategy, &command("SET", vals!["trigger", true])));
}

#[test]
fn testSetLuaScriptAsReadOperation() {
    let mut strategy = ReplicationStrategy::new();
    strategy.set_script_read_only(b"return true", ReadOnly::Always);

    // sha1('redis.call("set", "foo", "bar")'), sha1('return true')
    let write = (
        r#"redis.call("set", "foo", "bar")"#,
        "83c9972ae3053e6768b9001ecd75031eaf417f3b",
    );
    let read = ("return true", "b36f6a251a4827a53c13e202f3feb7d9f4350dee");
    for ((script, hash), expected) in [(write, false), (read, true)] {
        let eval = Command::raw("EVAL", vals![script]);
        let evalsha = Command::raw("EVALSHA", vals![hash]);
        assert_eq!(expected, is_read(&strategy, &eval));
        assert_eq!(expected, is_read(&strategy, &evalsha));
    }
}

/// The mocked `ScriptCommand`, with the script `return true`.
fn script_command(arguments: Vec<Value>) -> Command {
    let class = Definition::script("Mock_ScriptCommand", "return true", 0);
    let mut command = Command::new(class);
    command.set_arguments(PhpArray::list(arguments)).unwrap();
    command
}

#[test]
fn testSetLuaScriptAsReadOperationWorksWithScriptCommand() {
    let mut strategy = ReplicationStrategy::new();
    let check = ReadOnly::When(|command| is_true(command, 2));
    strategy.set_script_read_only(b"return true", check);
    assert!(!is_read(&strategy, &script_command(vals![false])));
    assert!(is_read(&strategy, &script_command(vals![true])));
}

#[test]
fn testSetLuaScriptAsReadOperationWorksWithScriptCommandAndCallableCheck() {
    let mut strategy = ReplicationStrategy::new();
    strategy.set_script_read_only(b"return true", ReadOnly::Always);
    let command = script_command(vals!["trigger", false]);
    assert!(is_read(&strategy, &command));
}
