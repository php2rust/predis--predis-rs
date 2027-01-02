//! Port of tests/Predis/Command/Processor/KeyPrefixProcessorTest.php.
//!
//! The cases of `commandArgumentsDataProvider()` are in
//! `data/key_prefix_provider.json`, recorded with upstream's processor by
//! `oracle/recorders/key_prefix_provider.php`.
//!
//! Upstream: predis/predis tests/Predis/Command/Processor/KeyPrefixProcessorTest.php

use php2rs_compatibility_tools::value::json::decode_assoc;
use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::command::factory::{Factory as _, RedisFactory};
use php2rs_predis_predis::{Command, KeyPrefixProcessor};

use crate::recording::{array, decoded};
use crate::support::{assert_arguments, vals};

const PROVIDER: &str = include_str!("data/key_prefix_provider.json");

/// `$this->commandsFactory->create($commandID, $arguments)`.
fn command(id: &str, arguments: Vec<Value>) -> Command {
    RedisFactory::new().create(id, arguments).unwrap()
}

/// `getCommandInstance($commandID, $arguments)`: a `RawCommand`.
fn command_instance(id: &str, arguments: Vec<Value>) -> Command {
    Command::raw(id, arguments)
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
fn testProcessPrefixableCommandInterface() {
    let mut command = command("GET", vals!["key"]);
    KeyPrefixProcessor::new("prefix:").process(&mut command);
    assert_arguments(&vals!["prefix:key"], command.arguments());
}

#[test]
fn testApplyPrefixToCommand() {
    let cases = decode_assoc(PROVIDER.as_bytes(), 512, false).unwrap();
    assert_eq!(213, array(&cases).len());
    let processor = KeyPrefixProcessor::new("prefix:");
    for case in array(&cases).values() {
        let case: Vec<&Value> = array(case).values().collect();
        let list = |at: usize| {
            array(&decoded(case[at]))
                .values()
                .cloned()
                .collect::<Vec<_>>()
        };
        let id = case[0].as_string().unwrap().to_string_lossy();
        let mut command = command(&id, list(1));
        processor.process(&mut command);
        assert_arguments(&list(2), command.arguments());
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
    processor.set_command_handler("NEWCMD", Some(handler));
    processor.process(&mut command);
    assert_arguments(&vals!["prefix:key", "value"], command.arguments());
}

#[test]
fn testCanOverrideExistingCommandHandlers() {
    let mut command = command_instance("SET", vals!["key", "value"]);
    let mut processor = KeyPrefixProcessor::new("prefix:");
    processor.set_command_handler("SET", Some(handler));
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
