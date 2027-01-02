//! The connected test of `RANDOMKEY` whose reply is random.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/RANDOMKEY_Test.php

use php2rs_compatibility_tools::value::Value;

use rstest::rstest;

use crate::support::{assoc, redis_8_with, reply};

#[rstest]
#[case::testReturnsZeroOnNonExpiringKeys(2)]
#[case::testReturnsZeroOnNonExpiringKeysResp3(3)]
fn testReturnsZeroOnNonExpiringKeys(#[case] protocol: i64) {
    let Some((_lock, redis)) = redis_8_with(protocol) else {
        return;
    };
    let keys = [("key:1", 1), ("key:2", 2), ("key:3", 3)];
    let pairs = keys.map(|(key, value)| (key, Value::from(value)));
    reply(redis.call("mset", vec![Value::Array(assoc(&pairs))]));

    let key = reply(redis.call("randomkey", Vec::new()));
    assert!(
        keys.iter()
            .any(|(name, _)| key.identical(&Value::from(*name))),
        "{key:?}"
    );
}
