//! The connected test of `SRANDMEMBER` whose reply is random.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/SRANDMEMBER_Test.php

use php2rs_compatibility_tools::value::Value;

use rstest::rstest;

use crate::support::{assert_same, redis_8_with, reply, vals};

#[rstest]
#[case::testReturnsRandomMemberFromSet(2)]
#[case::testReturnsRandomMemberFromSetResp3(3)]
fn testReturnsRandomMemberFromSet(#[case] protocol: i64) {
    let Some((_lock, redis)) = redis_8_with(protocol) else {
        return;
    };
    reply(redis.call("sadd", vals!["letters", "a", "b"]));
    for _ in 0..2 {
        let letter = reply(redis.call("srandmember", vals!["letters"]));
        assert!(
            ["a", "b"]
                .iter()
                .any(|name| letter.identical(&Value::from(*name))),
            "{letter:?}"
        );
    }
    assert_same(
        &Value::Int(2),
        &reply(redis.call("scard", vals!["letters"])),
    );
}
