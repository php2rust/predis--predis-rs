//! The connected test of `CLIENT` whose reply is the state of the server.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/CLIENT_Test.php

use php2rs_compatibility_tools::value::{Key, Value};

use crate::support::{redis_8, reply, vals};

#[test]
fn testReturnsListOfConnectedClients() {
    let Some((_lock, redis)) = redis_8() else {
        return;
    };
    let clients = reply(redis.call("client", vals!["LIST"]));
    let clients = clients.as_array().expect("an array");
    assert!(!clients.is_empty());
    let first = clients.get(&Key::Int(0)).and_then(Value::as_array);
    let first = first.expect("an array");
    for key in ["addr", "fd", "idle", "flags", "db", "sub", "psub"] {
        assert!(first.contains_key(&Key::from(key)), "{key}");
    }
}
