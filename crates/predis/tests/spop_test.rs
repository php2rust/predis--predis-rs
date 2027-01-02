//! The connected test of `SPOP` whose reply is random.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/SPOP_Test.php

use php2rs_compatibility_tools::value::Value;

use rstest::rstest;

use crate::support::{assert_same, redis_8_with, reply, vals};

#[rstest]
#[case::testPopsRandomMemberFromSet(2)]
#[case::testPopsRandomMemberFromSetResp3(3)]
fn testPopsRandomMemberFromSet(#[case] protocol: i64) {
    let Some((_lock, redis)) = redis_8_with(protocol) else {
        return;
    };
    reply(redis.call("sadd", vals!["letters", "a", "b"]));
    for _ in 0..2 {
        let letter = reply(redis.call("spop", vals!["letters"]));
        assert!(
            ["a", "b"]
                .iter()
                .any(|name| letter.identical(&Value::from(*name))),
            "{letter:?}"
        );
    }
    assert_same(&Value::Null, &reply(redis.call("spop", vals!["letters"])));
}
