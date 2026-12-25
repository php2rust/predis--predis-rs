//! Port of tests/Predis/Command/Redis/DEL_Test.php.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/DEL_Test.php

use php2rs_compatibility_tools::value::Value;

use crate::commands::{command_id, filtered, parsed, raw_arguments};
use crate::support::{assert_arguments, assert_same, client, list, reply, vals};

#[test]
fn testCommandId() {
    command_id("DEL");
}

#[test]
fn testRawArguments() {
    raw_arguments("DEL");
}

#[test]
fn testFilterArguments() {
    assert_arguments(
        &vals!["key1", "key2", "key3"],
        &filtered("DEL", vals!["key1", "key2", "key3"]),
    );
}

#[test]
fn testFilterArgumentsAsSingleArray() {
    assert_arguments(
        &vals!["key1", "key2", "key3"],
        &filtered("DEL", vec![list(vals!["key1", "key2", "key3"])]),
    );
}

#[test]
fn testParseResponse() {
    assert_same(&Value::from(10_i64), &parsed("DEL", Value::from(10_i64)));
}

#[test]
fn testReturnsNumberOfDeletedKeys() {
    let Some((_lock, redis)) = client() else {
        return;
    };
    let del = |keys: Vec<Value>| reply(redis.call("DEL", keys));
    assert_same(&Value::from(0_i64), &del(vals!["foo"]));
    reply(redis.call("SET", vals!["foo", "bar"]));
    assert_same(&Value::from(1_i64), &del(vals!["foo"]));
    reply(redis.call("SET", vals!["foo", "bar"]));
    assert_same(&Value::from(1_i64), &del(vals!["foo", "hoge"]));
    reply(redis.call("SET", vals!["foo", "bar"]));
    reply(redis.call("SET", vals!["hoge", "piyo"]));
    assert_same(&Value::from(2_i64), &del(vals!["foo", "hoge"]));
}
