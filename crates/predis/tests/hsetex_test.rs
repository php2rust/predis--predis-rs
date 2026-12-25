//! The connected test of `HSETEX` whose reply is a time.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/HSETEX_Test.php

use php2rs_compatibility_tools::value::{Key, Value, ops};
use php2rs_predis_predis::Client;

use crate::support::{assert_same, assoc, list, redis_8, reply, vals};

/// `$redis->hexpiretime('hash_key', ['field1'])[0]`.
fn expire_time(redis: &Client) -> i64 {
    let fields = list(vals!["field1"]);
    let times = reply(redis.call("hexpiretime", vec!["hash_key".into(), fields]));
    ops::to_int(
        times
            .as_array()
            .expect("an array")
            .get(&Key::Int(0))
            .unwrap(),
    )
}

#[test]
fn testSetHashFieldRetainingTTLValue() {
    let Some((_lock, redis)) = redis_8() else {
        return;
    };
    let dictionary = Value::Array(assoc(&[
        ("field1", Value::from("value1")),
        ("field2", Value::from("value2")),
    ]));
    // HSETEX::SET_FNX and TTL_EX
    let mut arguments = vec!["hash_key".into(), dictionary];
    arguments.extend(vals!["fnx", "ex", 100]);
    assert_same(&Value::Int(1), &reply(redis.call("hsetex", arguments)));
    assert!(expire_time(&redis) > 0);

    let dictionary = Value::Array(assoc(&[("field1", Value::from("value1"))]));
    // HSETEX::SET_FXX and TTL_KEEP_TTL
    let mut arguments = vec!["hash_key".into(), dictionary];
    arguments.extend(vals!["fxx", "keepttl"]);
    assert_same(&Value::Int(1), &reply(redis.call("hsetex", arguments)));
    assert!(expire_time(&redis) > 0);
}
