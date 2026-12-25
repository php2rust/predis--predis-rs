//! Port of tests/Predis/Command/Redis/SETEX_Test.php.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/SETEX_Test.php

use std::thread;
use std::time::Duration;

use php2rs_compatibility_tools::value::Value;
use php2rs_predis_predis::ExceptionClass;

use crate::commands::{command_id, filtered, parsed, raw_arguments};
use crate::support::{assert_arguments, assert_same, assert_throws, client, reply, vals};

#[test]
fn testCommandId() {
    command_id("SETEX");
}

#[test]
fn testRawArguments() {
    raw_arguments("SETEX");
}

#[test]
fn testFilterArguments() {
    assert_arguments(
        &vals!["key", 10_i64, "hello"],
        &filtered("SETEX", vals!["key", 10_i64, "hello"]),
    );
}

#[test]
fn testParseResponse() {
    assert_same(&Value::from("OK"), &parsed("SETEX", Value::from("OK")));
}

#[test]
fn testCreatesNewKeyAndSetsTTL() {
    let Some((_lock, redis)) = client() else {
        return;
    };
    assert_same(
        &Value::from("OK"),
        &reply(redis.call("SETEX", vals!["foo", 10_i64, "bar"])),
    );
    assert_same(
        &Value::from(1_i64),
        &reply(redis.call("EXISTS", vals!["foo"])),
    );
    assert_same(
        &Value::from(10_i64),
        &reply(redis.call("TTL", vals!["foo"])),
    );
}

#[test]
fn testKeyExpiresAfterTTL() {
    let Some((_lock, redis)) = client() else {
        return;
    };
    assert_same(
        &Value::from("OK"),
        &reply(redis.call("SETEX", vals!["foo", 1_i64, "bar"])),
    );
    thread::sleep(Duration::from_secs(2));
    assert_same(
        &Value::from(0_i64),
        &reply(redis.call("EXISTS", vals!["foo"])),
    );
}

#[test]
fn testThrowsExceptionOnNonIntegerTTL() {
    let Some((_lock, redis)) = client() else {
        return;
    };
    assert_throws(
        redis.call("SETEX", vals!["foo", 2.5_f64, "bar"]),
        ExceptionClass::Server,
        "ERR value is not an integer or out of range",
    );
}

#[test]
fn testThrowsExceptionOnZeroTTL() {
    let Some((_lock, redis)) = client() else {
        return;
    };
    assert_throws(
        redis.call("SETEX", vals!["foo", 0_i64, "bar"]),
        ExceptionClass::Server,
        "ERR invalid expire time",
    );
}

#[test]
fn testThrowsExceptionOnNegativeTTL() {
    let Some((_lock, redis)) = client() else {
        return;
    };
    assert_throws(
        redis.call("SETEX", vals!["foo", -10_i64, "bar"]),
        ExceptionClass::Server,
        "ERR invalid expire time",
    );
}
