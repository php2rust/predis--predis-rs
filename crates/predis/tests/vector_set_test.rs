//! The connected tests of vector sets whose reply is random.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/VINFO_Test.php tests/Predis/Command/Redis/VLINKS_Test.php tests/Predis/Command/Redis/VRANDMEMBER_Test.php

use php2rs_compatibility_tools::value::{Key, Value};
use php2rs_predis_predis::Client;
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
        vec![
            "key".into(),
            Value::string(to_blob(&vector)),
            "elem1".into(),
        ],
        vec!["key".into(), values.clone(), "elem2".into()],
        vec![
            "key".into(),
            values,
            "elem3".into(),
            Value::Null,
            true.into(),
        ],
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

/// The links between elements depend on their random levels.
#[rstest]
#[case::testReturnsLinksOfGivenVectorSetElement(2)]
#[case::testReturnsLinksOfGivenVectorSetElementResp3(3)]
fn testReturnsLinksOfGivenVectorSetElement(#[case] protocol: i64) {
    let Some((_lock, redis)) = redis_8_with(protocol) else {
        return;
    };
    for (first, name) in [(1, "elem1"), (2, "elem2"), (3, "elem3")] {
        add(&redis, first, name);
    }
    for arguments in [vals!["key", "elem2"], vals!["key", "elem2", true]] {
        let links = reply(redis.call("vlinks", arguments));
        assert!(links.as_array().is_some(), "{links:?}");
    }
    let missing = reply(redis.call("vlinks", vals!["wrong", "elem2"]));
    assert_same(&Value::Null, &missing);
}

#[rstest]
#[case::testReturnsInfoAboutVectorSet(2)]
#[case::testReturnsInfoAboutVectorSetResp3(3)]
fn testReturnsInfoAboutVectorSet(#[case] protocol: i64) {
    let Some((_lock, redis)) = redis_8_with(protocol) else {
        return;
    };
    add(&redis, 1, "elem1");
    let info = reply(redis.call("vinfo", vals!["key"]));
    let info = info.as_array().expect("an array");
    for name in ["quant-type", "vector-dim", "size"] {
        assert!(info.contains_key(&Key::from(name)), "{name}");
    }
    let missing = reply(redis.call("vinfo", vals!["wrong"]));
    assert_same(&Value::Null, &missing);
}

/// `vadd` of `[0.1 * $first, 0.1 * ($first + 1), ...]`.
#[track_caller]
fn add(redis: &Client, first: i32, name: &str) {
    let vector = [0, 1, 2, 3].map(|i| f64::from(first + i) / 10.0);
    let vector = Value::string(to_blob(&vector));
    let arguments = vec!["key".into(), vector, name.into()];
    assert_same(&true.into(), &reply(redis.call("vadd", arguments)));
}
