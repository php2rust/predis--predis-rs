//! Port of tests/Predis/Cluster/PredisStrategyTest.php.
//!
//! Upstream: predis/predis tests/Predis/Cluster/PredisStrategyTest.php

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::Command;
use php2rs_predis_predis::cluster::{Distributor as _, Handler, HashRing, PredisStrategy};
use php2rs_predis_predis::command::Definition;

use crate::cluster_commands::{EXPECTED_COMMANDS, expected_commands};
use crate::support::{assoc, list, vals};

type Strategy = PredisStrategy<HashRing<String>>;

/// `getClusterStrategy()`: its one node is a mocked connection, which is
/// an empty string.
fn strategy() -> Strategy {
    let mut strategy = Strategy::default();
    strategy.distributor_mut().add(String::new(), None);
    strategy
}

/// Whether the command that the factory makes has a slot.
fn has_slot(strategy: &Strategy, id: &str, arguments: &[Value]) -> bool {
    let command = Command::create(id, arguments.to_vec()).unwrap();
    strategy.slot(&command).unwrap().is_some()
}

/// Asserts that each command of `kind` has a slot with these arguments.
fn assert_have_slot(kind: &str, arguments: &[Value]) {
    let strategy = strategy();
    let commands = expected_commands(kind);
    assert_ne!(0, commands.len());
    for id in commands {
        assert!(has_slot(&strategy, id, arguments), "{id}");
    }
}

#[test]
fn testSupportsKeyTags() {
    let strategy = strategy();
    for key in [
        "{foo}",
        "{foo}:bar",
        "{foo}:baz",
        "bar:{foo}:baz",
        "bar:{foo}:{baz}",
        "bar:{foo}:baz{}",
    ] {
        let slot = strategy.slot_by_key(key.as_bytes()).unwrap();
        assert_eq!(2_340_940_564, slot, "{key}");
    }
    for (key, expected) in [
        ("{}bar:{foo}:baz", 2_939_215_856),
        ("", 4_276_094_018),
        ("{}", 2_720_915_258),
    ] {
        let slot = strategy.slot_by_key(key.as_bytes()).unwrap();
        assert_eq!(expected, slot, "{key}");
    }
}

#[test]
fn testSupportedCommands() {
    let expected: Vec<&str> = EXPECTED_COMMANDS.iter().map(|(id, _)| *id).collect();
    assert_eq!(expected, strategy().supported_commands());
}

#[test]
fn testReturnsNullOnUnsupportedCommand() {
    assert!(!has_slot(&strategy(), "ping", &[]));
}

#[test]
fn testFirstKeyCommands() {
    // upstream's list has SORT as "variable" here
    let strategy = strategy();
    for id in expected_commands("keys-first") {
        if id != "SORT" {
            let command = Command::raw(id, vals!["key"]);
            assert!(strategy.slot(&command).unwrap().is_some(), "{id}");
        }
    }
}

#[test]
fn testAllKeysCommands() {
    assert_have_slot(
        "keys-all",
        &vals!["{key}:1", "{key}:2", "{key}:3", "{key}:4"],
    );
}

#[test]
fn testInterleavedKeysCommands() {
    assert_have_slot(
        "keys-interleaved",
        &vals!["{key}:1", "value1", "{key}:2", "value2"],
    );
}

#[test]
fn testFakeKeyCommandsWithOneKey() {
    assert_have_slot("keys-fake", &[]);
}

#[test]
fn testKeysForSortCommand() {
    let strategy = strategy();
    assert!(has_slot(&strategy, "SORT", &vals!["{key}:1"]));
    let store = assoc(&[("STORE", Value::from("{key}:2"))]);
    assert!(has_slot(
        &strategy,
        "SORT",
        &["{key}:1".into(), store.into()]
    ));
}

#[test]
fn testKeysForBlockingListCommands() {
    assert_have_slot("keys-blockinglist", &vals!["{key}:1", "{key}:2", 10]);
}

#[test]
fn testKeysForZsetAggregationCommands() {
    let arguments = [
        "{key}:destination".into(),
        list(vals!["{key}:1", "{key}:1"]),
        list(Vec::new()),
        "sum".into(),
    ];
    assert_have_slot("keys-zaggregated", &arguments);
}

#[test]
fn testKeysForBitOpCommand() {
    assert_have_slot(
        "keys-bitop",
        &vals!["AND", "{key}:destination", "{key}:src:1", "{key}:src:2"],
    );
}

/// The two `GEORADIUS` commands: without and with destinations.
fn assert_georadius(id: &str, arguments: &[Value]) {
    let strategy = strategy();
    assert!(has_slot(&strategy, id, arguments));
    let stores = vals!["store", "{key}:2", "storedist", "{key}:3"];
    assert!(has_slot(&strategy, id, &[arguments, &stores].concat()));
}

#[test]
fn testKeysForGeoradiusCommand() {
    assert_georadius("GEORADIUS", &vals!["{key}:1", 10, 10, 1, "km"]);
}

#[test]
fn testKeysForGeoradiusByMemberCommand() {
    assert_georadius("GEORADIUSBYMEMBER", &vals!["{key}:1", "member", 1, "km"]);
}

#[test]
fn testKeysForEvalCommand() {
    assert_have_slot(
        "keys-script",
        &vals!["%SCRIPT%", 2, "{key}:1", "{key}:2", "value1", "value2"],
    );
}

#[test]
fn testKeysForEvalReadOnlyCommand() {
    let arguments = [
        "%SCRIPT%".into(),
        list(vals!["{key}:1", "{key}:2"]),
        "value1".into(),
        "value2".into(),
    ];
    assert_have_slot("keys-script-ro", &arguments);
}

#[test]
fn testKeysForScriptCommand() {
    // getScript() is called once and getKeysCount() twice: both are
    // constants of the class here
    let class = Definition::script("Mock_ScriptCommand", "return true", 2);
    let mut command = Command::new(class);
    let arguments = vals!["{key}:1", "{key}:2", "value1", "value2"];
    command.set_arguments(PhpArray::list(arguments)).unwrap();
    assert!(strategy().slot(&command).unwrap().is_some());
}

#[test]
fn testUnsettingCommandHandler() {
    let mut strategy = strategy();
    strategy.set_command_handler("set", None);
    strategy.set_command_handler("get", None);
    assert!(!has_slot(&strategy, "set", &vals!["key", "value"]));
    assert!(!has_slot(&strategy, "get", &vals!["key"]));
}

#[test]
fn testSettingCustomCommandHandler() {
    let mut strategy = strategy();
    let handler = Handler::Custom(|command| {
        assert_eq!("GET", command.id());
        Some(b"key".to_vec())
    });
    strategy.set_command_handler("get", Some(handler));
    assert!(has_slot(&strategy, "get", &vals!["key"]));
}
