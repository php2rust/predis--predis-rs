//! The connected test of `LASTSAVE`, whose reply is a time.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/LASTSAVE_Test.php

use php2rs_compatibility_tools::value::Value;
use rstest::rstest;

use crate::support::{redis_8_with, reply};

#[rstest]
#[case::testReturnsIntegerValue(2)]
#[case::testReturnsIntegerValueResp3(3)]
fn testReturnsIntegerValue(#[case] protocol: i64) {
    let Some((_lock, redis)) = redis_8_with(protocol) else {
        return;
    };
    let time = reply(redis.call("lastsave", Vec::new()));
    assert!(matches!(time, Value::Int(_)), "{time:?}");
}
