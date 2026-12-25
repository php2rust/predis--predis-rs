//! Port of tests/Predis/Command/Redis/EXISTS_Test.php.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/EXISTS_Test.php

use php2rs_compatibility_tools::value::Value;

use crate::commands::{command_id, filtered, parsed, raw_arguments};
use crate::support::{assert_arguments, assert_same, client, reply, vals};

#[test]
fn testCommandId() {
    command_id("EXISTS");
}

#[test]
fn testRawArguments() {
    raw_arguments("EXISTS");
}

#[test]
fn testFilterArguments() {
    assert_arguments(&vals!["key"], &filtered("EXISTS", vals!["key"]));
}

#[test]
fn testFilterArgumentsMultipleKeys() {
    assert_arguments(
        &vals!["key:1", "key:2", "key:3"],
        &filtered("EXISTS", vals!["key:1", "key:2", "key:3"]),
    );
}

#[test]
fn testParseResponse() {
    for n in 0..=2_i64 {
        assert_same(&Value::from(n), &parsed("EXISTS", Value::from(n)));
    }
}

#[test]
fn testReturnValueWhenKeyExists() {
    let Some((_lock, redis)) = client() else {
        return;
    };
    reply(redis.call("SET", vals!["foo", "bar"]));
    assert_same(
        &Value::from(1_i64),
        &reply(redis.call("EXISTS", vals!["foo"])),
    );
}

#[test]
fn testReturnValueWhenKeyDoesNotExist() {
    let Some((_lock, redis)) = client() else {
        return;
    };
    assert_same(
        &Value::from(0_i64),
        &reply(redis.call("EXISTS", vals!["foo"])),
    );
}

#[test]
fn testReturnValueWhenKeysExist() {
    let Some((_lock, redis)) = client() else {
        return;
    };
    reply(redis.call("MSET", vals!["foo", "bar", "hoge", "piyo"]));
    assert_same(
        &Value::from(2_i64),
        &reply(redis.call("EXISTS", vals!["foo", "hoge"])),
    );
}

#[test]
fn testReturnValueWhenKeyDoNotExist() {
    let Some((_lock, redis)) = client() else {
        return;
    };
    assert_same(
        &Value::from(0_i64),
        &reply(redis.call("EXISTS", vals!["foo", "bar"])),
    );
}
