//! The connected test of `LASTSAVE`, whose reply is a time.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/LASTSAVE_Test.php

use php2rs_compatibility_tools::value::Value;

use crate::support::{redis_8, reply};

#[test]
fn testReturnsIntegerValue() {
    let Some((_lock, redis)) = redis_8() else {
        return;
    };
    let time = reply(redis.call("lastsave", Vec::new()));
    assert!(matches!(time, Value::Int(_)), "{time:?}");
}
