//! The connected test of `INFO` whose reply is the state of the server.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/INFO_Test.php

use php2rs_compatibility_tools::value::{Key, Value};
use php2rs_predis_predis::Command;

use crate::support::redis_8;

#[test]
fn testReturnsAnArrayOfInfo() {
    let Some((_lock, redis)) = redis_8() else {
        return;
    };
    let command = Command::instance("INFO").unwrap();
    let info = redis.execute_command(&command).unwrap().to_value();
    let info = info.as_array().expect("an array");
    let server = info.get(&Key::from("Server")).and_then(Value::as_array);
    assert!(
        server
            .unwrap_or(info)
            .contains_key(&Key::from("redis_version"))
    );
}
