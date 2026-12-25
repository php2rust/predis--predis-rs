//! Port of tests/Predis/Response/Iterator/MultiBulkTupleTest.php.
//!
//! Upstream: predis/predis tests/Predis/Response/Iterator/MultiBulkTupleTest.php

use php2rs_compatibility_tools::value::Value;
use php2rs_predis_predis::response::iterator::{MultiBulk, MultiBulkTuple};
use php2rs_predis_predis::{Client, ExceptionClass};

use crate::multi_bulk_test::{assert_pong, client};
use crate::scripted_connection::ScriptedConnection;
use crate::support::{assert_same, assert_throws, list, reply, vals};

#[test]
fn testInitiatedMultiBulkIteratorsAreNotValid() {
    let connection = ScriptedConnection::of_lines(&[]);
    let iterator = MultiBulk::new(connection, 2).unwrap();
    iterator.advance().unwrap();
    assert_throws(
        MultiBulkTuple::new(iterator),
        ExceptionClass::InvalidArgument,
        "Cannot initialize a tuple iterator using an already initiated iterator",
    );
}

#[test]
fn testMultiBulkWithOddSizesAreInvalid() {
    let connection = ScriptedConnection::of_lines(&[]);
    let iterator = MultiBulk::new(connection, 3).unwrap();
    assert_throws(
        MultiBulkTuple::new(iterator),
        ExceptionClass::UnexpectedValue,
        "Invalid response size for a tuple iterator",
    );
}

/// `new MultiBulkTuple($client->zrange('metavars', '0', '-1', 'withscores'))`.
fn scores(client: &Client) -> MultiBulkTuple {
    let members = vals!["metavars", 1_i64, "foo", 2_i64, "hoge", 3_i64, "lol"];
    reply(client.call("zadd", members));
    let members = reply(client.call("zrange", vals!["metavars", "0", "-1", "withscores"]));
    MultiBulkTuple::new(MultiBulk::from_value(&members).unwrap()).unwrap()
}

#[test]
fn testIterableMultibulk() {
    let Some((_lock, client)) = client() else {
        return;
    };
    let iterator = scores(&client);
    assert_eq!(6, iterator.inner().count());
    assert_eq!(3, iterator.count());
    for (position, (member, score)) in [("foo", "1"), ("hoge", "2"), ("lol", "3")]
        .into_iter()
        .enumerate()
    {
        assert!(iterator.is_valid());
        assert_eq!(position, iterator.position());
        assert_same(&list(vals![member, score]), &iterator.current());
        iterator.advance().unwrap();
    }
    assert!(!iterator.is_valid());
    assert_pong(&client);
}

#[test]
fn testGarbageCollectorDropsUnderlyingConnection() {
    let Some((_lock, client)) = client() else {
        return;
    };
    drop(scores(&client));
    assert!(!client.is_connected());
    assert_pong(&client);
}

/// The client's value keeps the inner iterator alive, not the tuple.
#[test]
fn drops_the_connection_before_the_reply_goes() {
    let connection = ScriptedConnection::of_lines(&[]);
    let iterator = MultiBulk::new(connection.clone(), 4).unwrap();
    let tuple = MultiBulkTuple::new(iterator.clone()).unwrap();
    assert_same(&list(vec![Value::Null; 2]), &tuple.current());
    assert_eq!(0, connection.count("disconnect"));
    drop(tuple);
    assert_eq!(1, connection.count("disconnect"));
    assert!(!iterator.is_valid());
}
