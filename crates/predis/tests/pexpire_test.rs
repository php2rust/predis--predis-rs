//! The connected test of `PEXPIRE` with a reply that is the time left.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/PEXPIRE_Test.php

use std::thread;
use std::time::Duration;

use php2rs_compatibility_tools::value::{Value, ops};

use crate::support::{assert_same, redis_8, reply, vals};

#[test]
fn testConsistencyWithTTL() {
    let Some((_lock, redis)) = redis_8() else {
        return;
    };
    let ttl = 1_000;
    assert!(redis.call("set", vals!["foo", "bar"]).unwrap().is_ok());
    assert_same(
        &Value::Int(1),
        &reply(redis.call("pexpire", vals!["foo", ttl])),
    );

    thread::sleep(Duration::from_millis(500));
    let left = ops::to_int(&reply(redis.call("pttl", vals!["foo"])));
    assert!(left <= ttl && left > ttl - 800, "{left}");
}
