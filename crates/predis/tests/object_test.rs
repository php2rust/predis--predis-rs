//! The connected test of `OBJECT` whose reply is a time.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/OBJECT_Test.php

use php2rs_compatibility_tools::value::Value;

use crate::support::{redis_8, reply, vals};

#[test]
fn testObjectIdletime() {
    let Some((_lock, redis)) = redis_8() else {
        return;
    };
    reply(redis.call("set", vals!["foo", "bar"]));
    let time = reply(redis.call("object", vals!["IDLETIME", "foo"]));
    assert!(matches!(time, Value::Int(_)), "{time:?}");
}
