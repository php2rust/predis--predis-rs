//! Port of tests/Predis/Command/Redis/GET_Test.php (not the `cluster`
//! group: aggregate connections are not ported).
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/GET_Test.php

use php2rs_compatibility_tools::value::Value;
use php2rs_predis_predis::ExceptionClass;

use crate::commands::{command_id, filtered, parsed, raw_arguments};
use crate::support::{assert_arguments, assert_same, assert_throws, client, reply, vals};

#[test]
fn testCommandId() {
    command_id("GET");
}

#[test]
fn testRawArguments() {
    raw_arguments("GET");
}

#[test]
fn testFilterArguments() {
    assert_arguments(&vals!["foo"], &filtered("GET", vals!["foo"]));
}

#[test]
fn testParseResponse() {
    assert_same(&Value::from("bar"), &parsed("GET", Value::from("bar")));
}

#[test]
fn testReturnsStringValue() {
    let Some((_lock, redis)) = client() else {
        return;
    };
    assert_same(
        &Value::from("OK"),
        &reply(redis.call("SET", vals!["foo", "bar"])),
    );
    assert_same(&Value::from("bar"), &reply(redis.call("GET", vals!["foo"])));
}

#[test]
fn testReturnsEmptyStringOnEmptyStrings() {
    let Some((_lock, redis)) = client() else {
        return;
    };
    reply(redis.call("SET", vals!["foo", ""]));
    assert_same(
        &Value::from(1_i64),
        &reply(redis.call("EXISTS", vals!["foo"])),
    );
    assert_same(&Value::from(""), &reply(redis.call("GET", vals!["foo"])));
}

#[test]
fn testReturnsNullOnNonExistingKeys() {
    let Some((_lock, redis)) = client() else {
        return;
    };
    assert_same(
        &Value::from(0_i64),
        &reply(redis.call("EXISTS", vals!["foo"])),
    );
    assert_same(&Value::Null, &reply(redis.call("GET", vals!["foo"])));
}

#[test]
fn testThrowsExceptionOnWrongType() {
    let Some((_lock, redis)) = client() else {
        return;
    };
    reply(redis.call("RPUSH", vals!["metavars", "foo"]));
    assert_throws(
        redis.call("GET", vals!["metavars"]),
        ExceptionClass::Server,
        "Operation against a key holding the wrong kind of value",
    );
}
