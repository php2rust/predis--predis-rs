//! The connected test of `MIGRATE` whose error depends on the network.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/MIGRATE_Test.php

use php2rs_predis_predis::ExceptionClass;

use crate::support::{assert_throws, redis_8, reply, vals};

#[test]
fn testReturnsErrorOnUnreacheableDestination() {
    let Some((_lock, redis)) = redis_8() else {
        return;
    };
    reply(redis.call("set", vals!["foo", "bar"]));
    let destination = vals!["169.254.10.10", 16379, "foo", 15, 1];
    assert_throws(
        redis.call("migrate", destination),
        ExceptionClass::Server,
        "IOERR",
    );
}
