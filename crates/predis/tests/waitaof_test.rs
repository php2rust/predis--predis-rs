//! The tests of `WAITAOF` that need a server only because the `setUp()` of
//! its class turns the append-only file on.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/WAITAOF_Test.php

use std::sync::MutexGuard;

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::{Client, Command};
use rstest::{fixture, rstest};

use crate::support::{assert_arguments, assert_same, redis_8, reply, vals};

/// `setUp()` and `tearDown()`, with the lock of the connected tests.
struct AppendOnly(
    Client,
    #[expect(dead_code, reason = "held")] MutexGuard<'static, ()>,
);

impl Drop for AppendOnly {
    fn drop(&mut self) {
        configure(&self.0, "no");
    }
}

/// `assertEquals('OK', $redis->config('set', 'appendonly', $value))`.
fn configure(redis: &Client, value: &str) {
    let response = redis.call("config", vals!["set", "appendonly", value]);
    assert_same(&Value::from("OK"), &reply(response));
}

/// `None` without the server.
#[fixture]
fn server() -> Option<AppendOnly> {
    let (guard, redis) = redis_8()?;
    configure(&redis, "yes");
    Some(AppendOnly(redis, guard))
}

#[fixture]
fn command() -> Command {
    Command::instance("WAITAOF").unwrap()
}

#[rstest]
fn testCommandId(server: Option<AppendOnly>, command: Command) {
    assert_eq!("WAITAOF", command.id());
    drop(server);
}

#[rstest]
fn testRawArguments(server: Option<AppendOnly>, mut command: Command) {
    let expected = vals!["1st", "2nd", "3rd", "4th"];
    command.set_raw_arguments(PhpArray::list(expected.clone()));
    assert_arguments(&expected, command.arguments());
    drop(server);
}

#[rstest]
fn testFilterArguments(server: Option<AppendOnly>, mut command: Command) {
    let arguments = vals![1, 2, 3];
    command
        .set_arguments(PhpArray::list(arguments.clone()))
        .unwrap();
    assert_arguments(&arguments, command.arguments());
    drop(server);
}

#[rstest]
fn testParseResponse(server: Option<AppendOnly>, command: Command) {
    let parsed = command.parse_response(Value::Int(1)).unwrap();
    assert_same(&Value::Int(1), &parsed);
    drop(server);
}
