//! Port of tests/Predis/Command/ScriptCommandTest.php.
//!
//! Upstream: predis/predis tests/Predis/Command/ScriptCommandTest.php

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::Command;
use php2rs_predis_predis::command::Definition;

use crate::support::{assert_arguments, vals};

const LUA_SCRIPT: &str = "return { KEYS[1], KEYS[2], ARGV[1], ARGV[2] }";
const LUA_SCRIPT_SHA1: &str = "6e07f61f502e36d123fe28523076af588f5c315e";

/// A command class with the script, whose `getKeysCount()` is
/// `keys_count` (upstream's default is 0), with these arguments. The
/// tests' counts of the calls of `getScript()` and `getKeysCount()` have
/// no counterpart: both are constants of the class here.
fn command(keys_count: i64, arguments: Vec<Value>) -> Command {
    let class = Definition::script("Mock_ScriptCommand", LUA_SCRIPT, keys_count);
    let mut command = Command::new(class);
    command.set_arguments(PhpArray::list(arguments)).unwrap();
    command
}

fn arguments() -> Vec<Value> {
    vals!["key1", "key2", "value1", "value2"]
}

/// `array_merge([$script, $keysCount], $arguments)`.
fn with(script: &str, keys_count: i64) -> Vec<Value> {
    [vals![script, keys_count], arguments()].concat()
}

#[test]
fn testGetId() {
    let class = Definition::script("Mock_ScriptCommand", LUA_SCRIPT, 0);
    assert_eq!("EVALSHA", Command::new(class).id());
}

#[test]
fn testGetScriptHash() {
    let hash = command(2, arguments()).script_hash().unwrap();
    assert_eq!(LUA_SCRIPT_SHA1.as_bytes(), hash.as_bytes());
}

#[test]
fn testGetKeys() {
    let keys = command(2, arguments()).script_keys().unwrap();
    assert_arguments(&vals!["key1", "key2"], &keys);
}

#[test]
fn testGetKeysWithZeroKeysCount() {
    let command = command(0, vals!["value1", "value2", "value3"]);
    assert_arguments(&[], &command.script_keys().unwrap());
}

#[test]
fn testGetKeysWithNegativeKeysCount() {
    let keys = command(-2, arguments()).script_keys().unwrap();
    assert_arguments(&vals!["key1", "key2"], &keys);
}

#[test]
fn testGetArguments() {
    let command = command(2, arguments());
    assert_arguments(&with(LUA_SCRIPT_SHA1, 2), command.arguments());
}

#[test]
fn testGetArgumentsWithZeroKeysCount() {
    let command = command(0, arguments());
    assert_arguments(&with(LUA_SCRIPT_SHA1, 0), command.arguments());
}

#[test]
fn testGetArgumentsWithNegativeKeysCount() {
    let command = command(-2, arguments());
    assert_arguments(&with(LUA_SCRIPT_SHA1, 2), command.arguments());
}

#[test]
fn testGetEvalArguments() {
    let eval_arguments = command(2, arguments()).eval_arguments().unwrap();
    assert_arguments(&with(LUA_SCRIPT, 2), &eval_arguments);
}

#[test]
fn testGetEvalCommand() {
    let expected = Command::raw("EVAL", with(LUA_SCRIPT, 2));
    let eval_command = command(2, arguments()).eval_command().unwrap();
    assert_eq!(expected.id(), eval_command.id());
    assert_arguments(&with(LUA_SCRIPT, 2), eval_command.arguments());
}
