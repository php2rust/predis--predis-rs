//! The connected test of `SLOWLOG` whose reply has times.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/SLOWLOG_Test.php

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, ops};
use rstest::rstest;

use crate::support::{redis_8_with, reply, vals};

#[rstest]
#[case::testReturnsAnArrayOfLoggedCommands(2)]
#[case::testReturnsAnArrayOfLoggedCommandsResp3(3)]
fn testReturnsAnArrayOfLoggedCommands(#[case] protocol: i64) {
    let Some((_lock, redis)) = redis_8_with(protocol) else {
        return;
    };
    let setting = "slowlog-log-slower-than";
    let config = reply(redis.call("config", vals!["get", setting]));
    let (_, threshold) = config.as_array().and_then(PhpArray::last).expect("a value");

    reply(redis.call("config", vals!["set", setting, 0]));
    reply(redis.call("set", vals!["foo", "bar"]));

    let slowlog = reply(redis.call("slowlog", vals!["GET"]));
    let entry = slowlog.as_array().expect("an array").get(&Key::Int(0));
    let entry = entry.and_then(Value::as_array).expect("an array");
    let member = |name: &str| entry.get(&Key::from(name)).expect(name);
    assert!(ops::to_int(member("id")) > 0);
    assert!(ops::to_int(member("timestamp")) > 0);
    assert!(ops::to_int(member("duration")) >= 0);
    assert!(member("command").as_array().is_some());

    let restore = vec!["set".into(), setting.into(), threshold.clone()];
    reply(redis.call("config", restore));
}
