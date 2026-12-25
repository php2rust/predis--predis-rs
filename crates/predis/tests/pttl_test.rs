//! The connected test of `PTTL` whose reply is the time left.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/PTTL_Test.php

use php2rs_compatibility_tools::value::ops;

use crate::support::{redis_8, reply, vals};

#[test]
fn testReturnsTTL() {
    let Some((_lock, redis)) = redis_8() else {
        return;
    };
    reply(redis.call("set", vals!["foo", "bar"]));
    reply(redis.call("expire", vals!["foo", 10]));
    let left = ops::to_int(&reply(redis.call("pttl", vals!["foo"])));
    assert!(left <= 10_000, "{left}");
}
