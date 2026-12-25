//! The connected test of `HPTTL` whose reply is the time left.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/HPTTL_Test.php

use php2rs_compatibility_tools::value::ops;

use crate::support::{assert_same, list, redis_8, reply, vals};

#[test]
fn testReturnsRemainingTTL() {
    let Some((_lock, redis)) = redis_8() else {
        return;
    };
    let fields = || list(vals!["field1", "field2"]);
    let pairs = vals!["hashkey", "field1", "value1", "field2", "value2"];
    reply(redis.call("hset", pairs));
    let expired = redis.call("hexpire", vec!["hashkey".into(), 10.into(), fields()]);
    assert_same(&list(vals![1, 1]), &reply(expired));

    let left = reply(redis.call("hpttl", vec!["hashkey".into(), fields()]));
    let left = left.as_array().expect("an array");
    assert_eq!(2, left.len());
    for left in left.values() {
        // assertEqualsWithDelta([10000, 10000], ..., 10)
        let distance = 10_000 - ops::to_int(left);
        assert!(distance.abs() <= 10, "{distance}");
    }

    let wrong = redis.call("hpttl", vec!["wrongkey".into(), list(vals!["field1"])]);
    assert_same(&list(vals![-2]), &reply(wrong));
}
