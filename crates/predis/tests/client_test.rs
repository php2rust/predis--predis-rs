//! The connected test of `CLIENT` whose reply is the state of the server.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/CLIENT_Test.php

use php2rs_compatibility_tools::value::{Key, Value};

use rstest::rstest;

use crate::support::{redis_8_with, reply, vals};

#[rstest]
#[case::testReturnsListOfConnectedClients(2)]
#[case::testReturnsListOfConnectedClientsResp3(3)]
fn testReturnsListOfConnectedClients(#[case] protocol: i64) {
    let Some((_lock, redis)) = redis_8_with(protocol) else {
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

#[test]
fn testSetInfoToCurrentClientConnection() {
    let Some((_lock, redis)) = redis_8_with(2) else {
        return;
    };
    let client = redis.container("client").unwrap();
    for (attribute, value) in [("LIB-NAME", "lib"), ("LIB-VER", "1.0.0")] {
        let answer = reply(client.call("setInfo", vals![attribute, value]));
        assert_eq!("OK", answer.to_php_string().unwrap().to_string_lossy());
    }
    let id = reply(redis.call("client", vals!["ID"]));
    let clients = reply(client.call("list", vec![Value::Null, id]));
    let (_, current) = clients.as_array().and_then(|list| list.first()).unwrap();
    let current = current.as_array().expect("an array");
    for (name, value) in [("lib-name", "lib"), ("lib-ver", "1.0.0")] {
        assert_eq!(Some(&Value::from(value)), current.get(&Key::from(name)));
    }
}
