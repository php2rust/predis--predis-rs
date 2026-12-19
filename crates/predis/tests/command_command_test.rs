//! The connected test of `COMMAND` whose reply is in any order.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/COMMAND_Test.php

use crate::support::{redis_8, reply};

#[test]
fn testReturnsListOfCommandInfoWithNoArguments() {
    let Some((_lock, redis)) = redis_8() else {
        return;
    };
    let commands = reply(redis.call("command", Vec::new()));
    assert!(commands.as_array().expect("an array").len() > 100);
}
