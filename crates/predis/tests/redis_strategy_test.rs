//! Port of tests/Predis/Cluster/RedisStrategyTest.php.
//!
//! Upstream's commands come from the command factory; here they are raw
//! commands with the arguments that the factory would give.
//!
//! Upstream: predis/predis tests/Predis/Cluster/RedisStrategyTest.php

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::cluster::{Handler, RedisStrategy};
use php2rs_predis_predis::command::Definition;
use php2rs_predis_predis::{Command, ExceptionClass};

use crate::cluster_commands::{EXPECTED_COMMANDS, expected_commands};
use crate::support::vals;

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
fn testKeysForScriptCommand() {
    // getScript() is called once and getKeysCount() twice: both are
    // constants of the class here
    let class = Definition::script("Mock_ScriptCommand", "return true", 1);
    let mut command = Command::new(class);
    command
        .set_arguments(PhpArray::list(vals!["key:1", "value1"]))
        .unwrap();
    assert!(RedisStrategy::new().slot(&command).is_some());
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
