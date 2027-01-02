//! The connected test of `CONFIG` whose reply is the state of the server.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/CONFIG_Test.php

use php2rs_compatibility_tools::value::Key;

use rstest::rstest;

use crate::support::{redis_8_with, reply, vals};

#[rstest]
#[case::testReturnsListOfConfigurationValues(2)]
#[case::testReturnsListOfConfigurationValuesResp3(3)]
fn testReturnsListOfConfigurationValues(#[case] protocol: i64) {
    let Some((_lock, redis)) = redis_8_with(protocol) else {
        return;
    };
    let configs = reply(redis.call("config", vals!["GET", "*"]));
    let configs = configs.as_array().expect("an array");
    assert!(configs.len() > 1);
    for key in ["loglevel", "appendonly", "dbfilename"] {
        assert!(configs.contains_key(&Key::from(key)), "{key}");
    }
}
