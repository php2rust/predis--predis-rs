//! Port of tests/Predis/Monitor/ConsumerTest.php. Upstream's partial mocks
//! of `Predis\Client` (`createCommand`, `executeCommand`, `disconnect`)
//! are checked on the mock connection below the client.
//!
//! Upstream: predis/predis tests/Predis/Monitor/ConsumerTest.php

use php2rs_compatibility_tools::value::Value;
use php2rs_predis_predis::monitor::{Consumer, Event};
use php2rs_predis_predis::{Client, ExceptionClass, Options, Response};
use rstest::rstest;

use crate::fake_connection::{FakeAggregate, FakeNode, Kind};
use crate::multi_exec_test::client_with_factory;
use crate::support::{another_client, client_with, reply, vals};

fn client_of(node: &FakeNode) -> Client {
    Client::from_connection(node.connection(), Options::default())
}

#[test]
fn testMonitorConsumerRequireMonitorCommand() {
    let (client, factory) = client_with_factory(vec![(vec!["MONITOR"], false)]);
    let error = Consumer::new(&client).unwrap_err();
    assert_eq!(ExceptionClass::NotSupported, error.class);
    assert_eq!(
        "'MONITOR' is not supported by the current command factory.",
        error.message
    );
    assert!(factory.0.lock().unwrap().is_empty());
}

#[test]
fn testMonitorConsumerDoesNotWorkOnClusters() {
    let cluster = FakeAggregate::new(Kind::Cluster);
    let client = Client::from_connection(cluster.connection(), Options::default());
    let error = Consumer::new(&client).unwrap_err();
    assert_eq!(ExceptionClass::NotSupported, error.class);
    assert!(
        error
            .message
            .contains("Cannot initialize a monitor consumer over cluster connections"),
        "{error:?}"
    );
}

#[test]
fn testConstructorStartsConsumer() {
    let node = FakeNode::new();
    let client = client_of(&node);
    let monitor = Consumer::new(&client).unwrap();
    let executed = node.calls_of("executeCommand");
    assert_eq!(1, executed.len());
    assert!(executed[0].is_command("MONITOR", &[]));
    drop(monitor);
}

#[test]
fn testStoppingConsumerClosesConnection() {
    let node = FakeNode::new();
    let client = client_of(&node);
    let mut monitor = Consumer::new(&client).unwrap();
    monitor.stop();
    drop(monitor);
    assert_eq!(2, node.count("disconnect"));
}

#[test]
fn testGarbageCollectorRunStopsConsumer() {
    let node = FakeNode::new();
    let client = client_of(&node);
    let monitor = Consumer::new(&client).unwrap();
    drop(monitor);
    assert_eq!(1, node.count("disconnect"));
}

#[test]
fn testReadsMessageFromConnectionToRedis24() {
    let node = FakeNode::new();
    let message = "1323367530.939137 (db 15) \"MONITOR\"";
    node.on_read_replies(vec![Response::Value(Value::from(message))]);
    let client = client_of(&node);
    let monitor = Consumer::new(&client).unwrap();
    let payload = monitor.current().unwrap();
    #[expect(
        clippy::cast_possible_truncation,
        reason = "PHP's (int) cast of the timestamp"
    )]
    let timestamp = payload.timestamp as i64;
    assert_eq!(1_323_367_530, timestamp);
    assert_eq!(15, payload.database);
    assert_eq!(None, payload.client);
    assert_eq!("MONITOR", payload.command);
    assert_eq!(None, payload.arguments);
    drop(monitor);
    assert_eq!(1, node.count("read"));
}

#[test]
fn testReadsMessageFromConnectionToRedis26() {
    let node = FakeNode::new();
    let message = "1323367530.939137 [15 127.0.0.1:37265] \"MONITOR\"";
    node.on_read_replies(vec![Response::Value(Value::from(message))]);
    let client = client_of(&node);
    let monitor = Consumer::new(&client).unwrap();
    let payload = monitor.current().unwrap();
    #[expect(
        clippy::cast_possible_truncation,
        reason = "PHP's (int) cast of the timestamp"
    )]
    let timestamp = payload.timestamp as i64;
    assert_eq!(1_323_367_530, timestamp);
    assert_eq!(15, payload.database);
    assert_eq!(Some("127.0.0.1:37265"), payload.client.as_deref());
    assert_eq!("MONITOR", payload.command);
    assert_eq!(None, payload.arguments);
    drop(monitor);
    assert_eq!(1, node.count("read"));
}

/// The event of one line of the server.
fn event(message: &str) -> Event {
    let node = FakeNode::new();
    node.on_read_replies(vec![Response::Value(Value::from(message))]);
    let client = client_of(&node);
    Consumer::new(&client).unwrap().current().unwrap()
}

#[rstest]
#[case::redis_2_4("(db 15) ", 15, None)]
#[case::ipv4("[15 127.0.0.1:37265] ", 15, Some("127.0.0.1:37265"))]
#[case::ipv6("[15 [::1]:37265] ", 15, Some("[::1]:37265"))]
#[case::unix_socket("[15 unix:/tmp/redis.sock] ", 15, Some("unix:/tmp/redis.sock"))]
#[case::lua_script("[15 lua] ", 15, Some("lua"))]
#[case::missing_metadata("", 0, None)]
fn testDoesNotReadMetadataFromArguments(
    #[case] metadata: &str,
    #[case] database: i64,
    #[case] address: Option<&str>,
) {
    let arguments = "\"key\" \"x [5 spoof] (db 5) y\"";
    let event = event(&format!("1323367530.939137 {metadata}\"SET\" {arguments}"));
    assert_eq!(database, event.database);
    assert_eq!(address, event.client.as_deref());
    assert_eq!("SET", event.command);
    assert_eq!(Some(arguments), event.arguments.as_deref());
}

#[rstest]
#[case::redis_2_4("(db 15) ", 15, None)]
#[case::ipv4("[15 127.0.0.1:37265] ", 15, Some("127.0.0.1:37265"))]
#[case::ipv6("[15 [::1]:37265] ", 15, Some("[::1]:37265"))]
#[case::unix_socket("[15 unix:/tmp/redis.sock] ", 15, Some("unix:/tmp/redis.sock"))]
#[case::lua_script("[15 lua] ", 15, Some("lua"))]
#[case::missing_metadata("", 0, None)]
fn testDoesNotScanArgumentsForMetadata(
    #[case] metadata: &str,
    #[case] database: i64,
    #[case] address: Option<&str>,
) {
    let arguments = format!("\"{}\"", "[1 ".repeat(22_000));
    let event = event(&format!("1323367530.939137 {metadata}\"ECHO\" {arguments}"));
    assert_eq!(
        1_323_367_530.939_137_f64.to_bits(),
        event.timestamp.to_bits()
    );
    assert_eq!(database, event.database);
    assert_eq!(address, event.client.as_deref());
    assert_eq!("ECHO", event.command);
    assert_eq!(Some(arguments), event.arguments);
}

#[test]
fn testMalformedMonitorLineDoesNotSearchForMetadata() {
    let event = event(&"[1 ".repeat(22_000));
    assert_eq!(0.0_f64.to_bits(), event.timestamp.to_bits());
    assert_eq!(0, event.database);
    assert_eq!(None, event.client);
}

#[test]
fn testMonitorAgainstRedisServer() {
    let parameters = [("read_write_timeout", Value::Int(2))];
    let Some((_lock, producer)) = client_with(&parameters, &[]) else {
        return;
    };
    let consumer = another_client(&parameters, &[]);
    let mut echoed = Vec::new();
    let mut monitor = Consumer::new(&consumer).unwrap();
    for message in ["message1", "message2", "QUIT"] {
        reply(producer.call("echo", vals![message]));
    }
    while let Some(message) = monitor.next() {
        let message = message.unwrap();
        if message.command == "ECHO" {
            let arguments = message.arguments.unwrap_or_default();
            let arguments = arguments.trim_matches('"').to_owned();
            let quit = arguments == "QUIT";
            echoed.push(arguments);
            if quit {
                monitor.stop();
            }
        }
    }
    assert_eq!(vec!["message1", "message2", "QUIT"], echoed);
    assert!(!monitor.valid());
    drop(monitor);
    assert_eq!(
        Value::from("PONG"),
        reply(consumer.call("ping", Vec::new()))
    );
}
