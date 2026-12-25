//! The connected test of `TIME`, whose reply is a time.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/TIME_Test.php

use php2rs_compatibility_tools::value::{Key, Value};

use crate::support::{redis_8, reply};

#[test]
fn testReturnsServerTime() {
    let Some((_lock, redis)) = redis_8() else {
        return;
    };
    let time = reply(redis.call("time", Vec::new()));
    let time = time.as_array().expect("an array");
    for index in 0..2 {
        let part = time.get(&Key::Int(index));
        assert!(matches!(part, Some(Value::String(_))), "{part:?}");
    }
}
