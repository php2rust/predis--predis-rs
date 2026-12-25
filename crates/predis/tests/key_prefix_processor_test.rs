//! Port of tests/Predis/Command/Processor/KeyPrefixProcessorTest.php.
//!
//! The cases of `commandArgumentsDataProvider()` are in
//! `data/key_prefix_provider.json`, recorded with upstream's processor by
//! `oracle/recorders/key_prefix_provider.php`.
//!
//! Upstream: predis/predis tests/Predis/Command/Processor/KeyPrefixProcessorTest.php

use std::str;

use php2rs_compatibility_tools::value::json::decode_assoc;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use php2rs_predis_predis::processor::{self, Strategy};
use php2rs_predis_predis::{Command, KeyPrefixProcessor};

use crate::support::{assert_arguments, bytes, vals};

const PROVIDER: &str = include_str!("data/key_prefix_provider.json");

/// `getMockForAbstractClass(Command)->setRawArguments($arguments)`.
fn command(arguments: Vec<Value>) -> Command {
    let mut command = Command::raw("", Vec::new());
    command.set_raw_arguments(PhpArray::list(arguments));
    command
}

/// `getCommandInstance($commandID, $arguments)`: a `RawCommand`.
fn command_instance(id: &str, arguments: Vec<Value>) -> Command {
    Command::raw(id, arguments)
}

#[track_caller]
fn assert_strategy(strategy: Strategy, arguments: Vec<Value>, expected: &[Value]) {
    let mut command = command(arguments);
    processor::apply(strategy, &mut command, b"prefix:");
    assert_arguments(expected, command.arguments());
}

#[track_caller]
fn assert_empty_stays_empty(strategy: Strategy) {
    let mut command = command(Vec::new());
    processor::apply(strategy, &mut command, b"prefix:");
    assert!(command.arguments().is_empty());
}

#[test]
fn testConstructorWithPrefix() {
    let processor = KeyPrefixProcessor::new("prefix:");
    assert_eq!(b"prefix:", processor.prefix());
}

#[test]
fn testChangePrefix() {
    let mut processor = KeyPrefixProcessor::new("prefix:");
    assert_eq!(b"prefix:", processor.prefix());
    processor.set_prefix("prefix:new:");
    assert_eq!(b"prefix:new:", processor.prefix());
}

#[test]
fn testSkipNotPrefixableCommands() {
    let mut command = command_instance("unknown", vals!["key"]);
    KeyPrefixProcessor::new("prefix").process(&mut command);
    assert_arguments(&vals!["key"], command.arguments());
}

#[test]
fn testInstanceCanBeCastedToString() {
    assert_eq!("prefix:", KeyPrefixProcessor::new("prefix:").to_string());
}

#[test]
fn testPrefixFirst() {
    assert_strategy(
        Strategy::First,
        vals!["1st", "2nd", "3rd", "4th"],
        &vals!["prefix:1st", "2nd", "3rd", "4th"],
    );
    assert_empty_stays_empty(Strategy::SkipLast);
}

#[test]
fn testPrefixFirstTwo() {
    assert_strategy(
        Strategy::FirstTwo,
        vals!["1st", "2nd", "3rd", "4th"],
        &vals!["prefix:1st", "prefix:2nd", "3rd", "4th"],
    );
    assert_strategy(Strategy::FirstTwo, vals!["1st"], &vals!["prefix:1st"]);
    assert_empty_stays_empty(Strategy::FirstTwo);
}

#[test]
fn testPrefixAll() {
    assert_strategy(
        Strategy::All,
        vals!["1st", "2nd", "3rd", "4th"],
        &vals!["prefix:1st", "prefix:2nd", "prefix:3rd", "prefix:4th"],
    );
    assert_empty_stays_empty(Strategy::SkipLast);
}

#[test]
fn testPrefixInterleaved() {
    assert_strategy(
        Strategy::Interleaved,
        vals!["1st", "2nd", "3rd", "4th"],
        &vals!["prefix:1st", "2nd", "prefix:3rd", "4th"],
    );
    assert_empty_stays_empty(Strategy::SkipLast);
}

#[test]
fn testPrefixSkipLast() {
    assert_strategy(
        Strategy::SkipLast,
        vals!["1st", "2nd", "3rd", "4th"],
        &vals!["prefix:1st", "prefix:2nd", "prefix:3rd", "4th"],
    );
    assert_empty_stays_empty(Strategy::SkipLast);
}

#[test]
fn testPrefixSort() {
    assert_strategy(
        Strategy::Sort,
        vals!["key", "BY", "by_key_*", "STORE", "destination_key"],
        &vals![
            "prefix:key",
            "BY",
            "prefix:by_key_*",
            "STORE",
            "prefix:destination_key"
        ],
    );
    assert_empty_stays_empty(Strategy::Sort);
}

#[test]
fn testPrefixZSetStore() {
    assert_strategy(
        Strategy::ZsetStore,
        vals![
            "key:destination",
            2_i64,
            "key1",
            "key2",
            "WEIGHTS",
            10_i64,
            100_i64,
            "AGGREGATE",
            "sum"
        ],
        &vals![
            "prefix:key:destination",
            2_i64,
            "prefix:key1",
            "prefix:key2",
            "WEIGHTS",
            10_i64,
            100_i64,
            "AGGREGATE",
            "sum"
        ],
    );
    assert_empty_stays_empty(Strategy::ZsetStore);
}

#[test]
fn testPrefixEval() {
    assert_strategy(
        Strategy::EvalKeys,
        vals![
            "return {KEYS[1],KEYS[2],ARGV[1],ARGV[2]}",
            2_i64,
            "foo",
            "hoge",
            "bar",
            "piyo"
        ],
        &vals![
            "return {KEYS[1],KEYS[2],ARGV[1],ARGV[2]}",
            2_i64,
            "prefix:foo",
            "prefix:hoge",
            "bar",
            "piyo"
        ],
    );
    assert_empty_stays_empty(Strategy::EvalKeys);
}

#[test]
fn testPrefixMigrate() {
    assert_strategy(
        Strategy::Migrate,
        vals!["127.0.0.1", "6379", "key", "0", "10", "COPY", "REPLACE"],
        &vals![
            "127.0.0.1",
            "6379",
            "prefix:key",
            "0",
            "10",
            "COPY",
            "REPLACE"
        ],
    );
    assert_empty_stays_empty(Strategy::Sort);
}

/// A recorded value: a string that is not UTF-8 is `{"hex": "..."}`.
fn recorded(value: &Value) -> Value {
    match value {
        Value::Array(array) => {
            if let Some(Value::String(hex)) = array.get(&Key::from("hex")) {
                let hex = hex.as_bytes();
                let decoded: Vec<u8> = hex
                    .chunks(2)
                    .map(|pair| u8::from_str_radix(str::from_utf8(pair).unwrap(), 16).unwrap())
                    .collect();
                return bytes(&decoded);
            }
            Value::Array(PhpArray::list(array.values().map(recorded)))
        }
        other => other.clone(),
    }
}

fn values_of(value: &Value) -> Vec<Value> {
    match recorded(value) {
        Value::Array(array) => array.values().cloned().collect(),
        _ => panic!("a list was expected"),
    }
}

#[test]
fn testApplyPrefixToCommand() {
    let Value::Array(cases) = decode_assoc(PROVIDER.as_bytes(), 512, false).unwrap() else {
        panic!("the provider is a list");
    };
    assert_eq!(150, cases.len());
    let processor = KeyPrefixProcessor::new("prefix:");
    for case in cases.values() {
        let case = values_of(case);
        let id = case[0]
            .to_php_string()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let mut command = command_instance(&id, values_of(&case[1]));
        processor.process(&mut command);
        // The recorded `expected` is the provider's; upstream's processor
        // gave the same (case[3]).
        assert_arguments(&values_of(&case[2]), command.arguments());
    }
}

/// The callable of `testCanDefineNewCommandHandlers` and
/// `testCanOverrideExistingCommandHandlers`.
fn handler(command: &mut Command, prefix: &[u8]) {
    assert_eq!(b"prefix:", prefix);
    command.set_raw_arguments(PhpArray::list(vals!["prefix:key", "value"]));
}

#[test]
fn testCanDefineNewCommandHandlers() {
    let mut command = command_instance("NEWCMD", vals!["key", "value"]);
    let mut processor = KeyPrefixProcessor::new("prefix:");
    processor.set_command_handler("NEWCMD", Some(Strategy::Custom(handler)));
    processor.process(&mut command);
    assert_arguments(&vals!["prefix:key", "value"], command.arguments());
}

#[test]
fn testCanOverrideExistingCommandHandlers() {
    let mut command = command_instance("SET", vals!["key", "value"]);
    let mut processor = KeyPrefixProcessor::new("prefix:");
    processor.set_command_handler("SET", Some(Strategy::Custom(handler)));
    processor.process(&mut command);
    assert_arguments(&vals!["prefix:key", "value"], command.arguments());
}

#[test]
fn testCanUndefineCommandHandlers() {
    let mut command = command_instance("SET", vals!["key", "value"]);
    let mut processor = KeyPrefixProcessor::new("prefix:");
    processor.set_command_handler("SET", None);
    processor.process(&mut command);
    assert_arguments(&vals!["key", "value"], command.arguments());
}
