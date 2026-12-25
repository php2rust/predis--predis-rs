//! The connected test of `CONFIG` whose reply is the state of the server.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/CONFIG_Test.php

use php2rs_compatibility_tools::value::Key;

use crate::support::{redis_8, reply, vals};

#[test]
fn testReturnsListOfConfigurationValues() {
    let Some((_lock, redis)) = redis_8() else {
        return;
    };
    let configs = reply(redis.call("config", vals!["GET", "*"]));
    let configs = configs.as_array().expect("an array");
    assert!(configs.len() > 1);
    for key in ["loglevel", "appendonly", "dbfilename"] {
        assert!(configs.contains_key(&Key::from(key)), "{key}");
    }
}
