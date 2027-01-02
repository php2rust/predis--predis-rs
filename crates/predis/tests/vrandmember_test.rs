//! The connected tests of `VRANDMEMBER` whose reply is random.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/VRANDMEMBER_Test.php

use php2rs_compatibility_tools::value::Value;
use php2rs_predis_predis::command::utility::to_blob;
use rstest::rstest;

use crate::support::{assert_same, list, redis_8_with, reply, vals};

#[rstest]
#[case::testReturnsRandomMember(2)]
#[case::testReturnsRandomMemberResp3(3)]
fn testReturnsRandomMember(#[case] protocol: i64) {
    let Some((_lock, redis)) = redis_8_with(protocol) else {
        return;
    };
    let vector = [0.1, 0.2, 0.3, 0.4];
    let values = list(vector.map(Value::Float).to_vec());
    for arguments in [
        vec!["key".into(), Value::string(to_blob(&vector)), "elem1".into()],
        vec!["key".into(), values.clone(), "elem2".into()],
        vec!["key".into(), values, "elem3".into(), Value::Null, true.into()],
    ] {
        assert_same(&true.into(), &reply(redis.call("vadd", arguments)));
    }
    let names = vals!["elem1", "elem2", "elem3"];
    let member = reply(redis.call("vrandmember", vals!["key"]));
    assert!(names.contains(&member), "{member:?}");
    let members = reply(redis.call("vrandmember", vals!["key", 2]));
    for member in members.as_array().expect("an array").values() {
        assert!(names.contains(member), "{member:?}");
    }
    let missing = reply(redis.call("vrandmember", vals!["wrong"]));
    assert_same(&Value::Null, &missing);
    let missing = reply(redis.call("vrandmember", vals!["wrong", 2]));
    assert!(!missing.is_truthy(), "{missing:?}");
}
