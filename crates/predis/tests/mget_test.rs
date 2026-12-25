//! Port of tests/Predis/Command/Redis/MGET_Test.php.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/MGET_Test.php

use php2rs_compatibility_tools::value::Value;

use crate::commands::{command_id, filtered, parsed, raw_arguments};
use crate::support::{assert_arguments, assert_same, client, list, reply, vals};

#[test]
fn testCommandId() {
    command_id("MGET");
}

#[test]
fn testRawArguments() {
    raw_arguments("MGET");
}

#[test]
fn testFilterArguments() {
    assert_arguments(
        &vals!["key1", "key2", "key3"],
        &filtered("MGET", vals!["key1", "key2", "key3"]),
    );
}

#[test]
fn testFilterArgumentsAsSingleArray() {
    assert_arguments(
        &vals!["key1", "key2", "key3"],
        &filtered("MGET", vec![list(vals!["key1", "key2", "key3"])]),
    );
}

#[test]
fn testParseResponse() {
    let raw = list(vals!["value1", "value2", "value3"]);
    assert_same(&raw, &parsed("MGET", raw.clone()));
}

#[test]
fn testReturnsArrayOfValues() {
    let Some((_lock, redis)) = client() else {
        return;
    };
    reply(redis.call("SET", vals!["foo", "bar"]));
    reply(redis.call("SET", vals!["hoge", "piyo"]));
    assert_same(
        &list(vals!["bar", "piyo"]),
        &reply(redis.call("MGET", vals!["foo", "hoge"])),
    );
}

#[test]
fn testReturnsArrayWithNullValuesOnNonExistingKeys() {
    let Some((_lock, redis)) = client() else {
        return;
    };
    assert_same(
        &list(vec![Value::Null, Value::Null]),
        &reply(redis.call("MGET", vals!["foo", "hoge"])),
    );
}

#[test]
fn testDoesNotThrowExceptionOnWrongType() {
    let Some((_lock, redis)) = client() else {
        return;
    };
    reply(redis.call("LPUSH", vals!["metavars", "foo"]));
    assert_same(
        &list(vec![Value::Null]),
        &reply(redis.call("MGET", vals!["metavars"])),
    );
}
