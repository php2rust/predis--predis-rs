//! Port of tests/Predis/Response/Iterator/MultiBulkTest.php.
//!
//! Upstream: predis/predis tests/Predis/Response/Iterator/MultiBulkTest.php

use std::sync::MutexGuard;

use php2rs_compatibility_tools::value::Value;
use php2rs_compatibility_tools::value::iteration::{Foreach, Keys};
use php2rs_predis_predis::connection::CompositeStreamConnection;
use php2rs_predis_predis::protocol::text::ProtocolProcessor;
use php2rs_predis_predis::response::iterator::MultiBulk;
use php2rs_predis_predis::{Client, Options};

use crate::mock_connection::Shared;
use crate::support::{assert_same, node_parameters, reply, vals};

/// `getClient()`: its arrays are iterators.
pub fn client() -> Option<(MutexGuard<'static, ()>, Client)> {
    let (guard, parameters) = node_parameters(&[("read_write_timeout", 2_i64.into())])?;
    let protocol = ProtocolProcessor::new();
    protocol.use_iterable_multibulk(true);
    let connection = CompositeStreamConnection::new(parameters, Some(Shared::new(protocol)));
    let client = Client::from_connection(connection.unwrap(), Options::default());
    client.connect().unwrap();
    reply(client.call("flushdb", Vec::new()));
    Some((guard, client))
}

/// `assertEquals('PONG', $client->ping())`.
#[track_caller]
pub fn assert_pong(client: &Client) {
    assert_same(&"PONG".into(), &reply(client.call("ping", Vec::new())));
}

fn values(client: &Client) -> Value {
    reply(client.call("rpush", vals!["metavars", "foo", "hoge", "lol"]));
    reply(client.call("lrange", vals!["metavars", 0_i64, -1_i64]))
}

#[test]
fn testIterableMultibulk() {
    let Some((_lock, client)) = client() else {
        return;
    };
    let value = values(&client);
    let Value::Object(object) = &value else {
        panic!("not an object");
    };
    assert_eq!("Predis\\Response\\Iterator\\MultiBulk", object.class());
    assert!(object.instance_of("Iterator"));
    let iterator = MultiBulk::from_value(&value).unwrap();
    assert!(iterator.is_valid());
    assert_eq!(3, iterator.count());
    assert_same(&"foo".into(), &iterator.current());
    iterator.advance().unwrap();
    assert!(iterator.is_valid());
    assert_same(&"hoge".into(), &iterator.current());
    iterator.advance().unwrap();
    assert!(iterator.is_valid());
    assert_same(&"lol".into(), &iterator.current());
    iterator.advance().unwrap();
    assert!(!iterator.is_valid());
    assert_pong(&client);
}

#[test]
fn testDropWithFalseConsumesResponseFromUnderlyingConnection() {
    let Some((_lock, client)) = client() else {
        return;
    };
    let iterator = MultiBulk::from_value(&values(&client)).unwrap();
    iterator.discard().unwrap();
    assert!(client.is_connected());
    assert_pong(&client);
}

#[test]
fn testDropWithTrueDropsUnderlyingConnection() {
    let Some((_lock, client)) = client() else {
        return;
    };
    let iterator = MultiBulk::from_value(&values(&client)).unwrap();
    iterator.abort();
    assert!(!client.is_connected());
    assert_pong(&client);
}

#[test]
fn testGarbageCollectorDropsUnderlyingConnection() {
    let Some((_lock, client)) = client() else {
        return;
    };
    let iterator = values(&client);
    let copy = iterator.clone();
    drop(iterator);
    assert!(client.is_connected());
    drop(copy);
    assert!(!client.is_connected());
    assert_pong(&client);
}

/// `foreach ($client->lrange(...) as $key => $value)`.
#[test]
fn is_traversable() {
    let Some((_lock, client)) = client() else {
        return;
    };
    let Value::Object(object) = values(&client) else {
        panic!("not an object");
    };
    assert_eq!(Some(Ok(3)), object.php_count());
    let iterator = object.iterator().unwrap().unwrap();
    for (entry, (key, value)) in
        Foreach::new(iterator, Keys::With).zip([(0, "foo"), (1, "hoge"), (2, "lol")])
    {
        let (actual_key, actual) = entry.unwrap();
        assert_same(&Value::Int(key), &actual_key);
        assert_same(&value.into(), &actual);
    }
}
