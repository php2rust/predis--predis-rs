//! Port of tests/Predis/Command/Redis/SET_Test.php. The other tests of the
//! `cluster` group are replayed (`connected_command_test`).
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/SET_Test.php

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{PhpArray, Value};

use crate::commands::{command_id, filtered, parsed, raw_arguments};
use crate::support::{assert_arguments, assert_same, client, reply, server, vals};

fn ok() -> Value {
    Value::from("OK")
}

#[test]
fn testCommandId() {
    command_id("SET");
}

#[test]
fn testRawArguments() {
    raw_arguments("SET");
}

#[test]
fn testFilterArguments() {
    assert_arguments(&vals!["foo", "bar"], &filtered("SET", vals!["foo", "bar"]));
}

#[test]
fn testFilterArgumentsRedisWithModifiers() {
    assert_arguments(
        &vals!["foo", "bar", "EX", "10", "NX"],
        &filtered("SET", vals!["foo", "bar", "EX", "10", "NX"]),
    );
}

#[test]
fn testParseResponse() {
    assert_same(&ok(), &parsed("SET", ok()));
}

#[test]
fn testSetStringValue() {
    let Some((_lock, redis)) = client() else {
        return;
    };
    assert_same(&ok(), &reply(redis.call("SET", vals!["foo", "bar"])));
    assert_same(
        &Value::from(1_i64),
        &reply(redis.call("EXISTS", vals!["foo"])),
    );
    assert_same(&Value::from("bar"), &reply(redis.call("GET", vals!["foo"])));
}

#[test]
fn testSetStringValueWithModifierEX() {
    let Some((_lock, redis)) = client() else {
        return;
    };
    assert_same(
        &ok(),
        &reply(redis.call("SET", vals!["foo", "bar", "ex", 1_i64])),
    );
    assert_same(&Value::from(1_i64), &reply(redis.call("TTL", vals!["foo"])));
}

#[test]
fn testSetStringValueWithModifierPX() {
    let Some((_lock, redis)) = client() else {
        return;
    };
    assert_same(
        &ok(),
        &reply(redis.call("SET", vals!["foo", "bar", "px", 1000_i64])),
    );
    let pttl = to_int(&reply(redis.call("PTTL", vals!["foo"])));
    assert!(pttl > 0, "{pttl}");
    assert!(pttl <= 1000, "{pttl}");
}

#[test]
fn testSetStringValueWithModifierPXUsingCluster() {
    let Some((_lock, server)) = server("cluster") else {
        return;
    };
    let redis = server.client(&PhpArray::new());
    reply(redis.call("FLUSHDB", Vec::new()));
    assert_same(
        &ok(),
        &reply(redis.call("SET", vals!["foo", "bar", "px", 1000_i64])),
    );
    let pttl = to_int(&reply(redis.call("PTTL", vals!["foo"])));
    assert!(pttl > 0, "{pttl}");
    assert!(pttl <= 1000, "{pttl}");
}

#[test]
fn testSetStringValueWithModifierNX() {
    let Some((_lock, redis)) = client() else {
        return;
    };
    assert_same(&ok(), &reply(redis.call("SET", vals!["foo", "bar", "NX"])));
    assert_same(
        &Value::Null,
        &reply(redis.call("SET", vals!["foo", "bar", "NX"])),
    );
}

#[test]
fn testSetStringValueWithModifierXX() {
    let Some((_lock, redis)) = client() else {
        return;
    };
    assert_same(&ok(), &reply(redis.call("SET", vals!["foo", "bar"])));
    assert_same(
        &ok(),
        &reply(redis.call("SET", vals!["foo", "barbar", "XX"])),
    );
    assert_same(
        &Value::Null,
        &reply(redis.call("SET", vals!["foofoo", "barbar", "XX"])),
    );
}

#[test]
fn testSetStringDoesNotFailWithExplicitlySetNullArguments() {
    let Some((_lock, redis)) = client() else {
        return;
    };
    let arguments = vec![
        Value::from("foo"),
        Value::from("barbar"),
        Value::Null,
        Value::Null,
        Value::Null,
    ];
    assert_same(&ok(), &reply(redis.call("SET", arguments)));
}

#[test]
fn testSetNull() {
    let Some((_lock, redis)) = client() else {
        return;
    };
    assert_same(
        &ok(),
        &reply(redis.call("SET", vec![Value::from("foo"), Value::Null])),
    );
}

#[test]
fn testSetFalse() {
    let Some((_lock, redis)) = client() else {
        return;
    };
    assert_same(&ok(), &reply(redis.call("SET", vals!["foo", false])));
}
