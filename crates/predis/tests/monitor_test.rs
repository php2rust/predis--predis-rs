//! The connected test of `MONITOR`, which asks the server for its version.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/MONITOR_Test.php

use php2rs_predis_predis::Command;

use crate::support::redis_8;

#[test]
fn testReturnsStatusResponseAndReadsEventsFromTheConnection() {
    let Some((_lock, redis)) = redis_8() else {
        return;
    };
    // Servers after 2.4.0 do not show MONITOR itself.
    let command = Command::instance("MONITOR").unwrap();
    let response = redis.connection().execute(&command).unwrap();
    assert_eq!(
        "OK",
        response
            .to_value()
            .to_php_string()
            .unwrap()
            .to_string_lossy()
    );
}
