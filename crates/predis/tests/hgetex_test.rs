//! The connected test of `HGETEX` whose reply is a time.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/HGETEX_Test.php

use php2rs_compatibility_tools::value::{Key, Value, ops};
use php2rs_predis_predis::Client;

use crate::support::{assoc, list, redis_8, reply, vals};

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
fn testRemovesAssociatedTTLFromHash() {
    let Some((_lock, redis)) = redis_8() else {
        return;
    };
    let dictionary = Value::Array(assoc(&[("field1", Value::from("value1"))]));
    // HSETEX::SET_NULL and TTL_EX, HGETEX::PERSIST
    let mut arguments = vec!["hash_key".into(), dictionary];
    arguments.extend(vals!["", "ex", 100]);
    reply(redis.call("hsetex", arguments));
    assert!(expire_time(&redis) > 0);

    let fields = list(vals!["field1"]);
    reply(redis.call("hgetex", vec!["hash_key".into(), fields, "persist".into()]));
    assert_eq!(-1, expire_time(&redis));
}
