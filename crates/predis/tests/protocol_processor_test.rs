//! Port of tests/Predis/Protocol/Text/ProtocolProcessorTest.php.
//!
//! Upstream: predis/predis tests/Predis/Protocol/Text/ProtocolProcessorTest.php

use php_value::Value;
use predis::command::Command;
use predis::protocol::ProtocolProcessor as _;
use predis::protocol::text::ProtocolProcessor;
use predis::{ExceptionClass, Response};

use crate::scripted_connection::ScriptedConnection;
use crate::support::{assert_same, assert_throws, reply};

#[test]
fn testConnectionWrite() {
    let serialized = "*1\r\n$4\r\nPING\r\n";
    let connection = ScriptedConnection::of_lines(&[]);
    let command = Command::raw("PING", Vec::new());
    ProtocolProcessor::new()
        .write(&*connection, &command)
        .unwrap();
    assert_eq!(
        vec![format!("writeBuffer {serialized}")],
        connection.calls()
    );
}

#[test]
fn testConnectionRead() {
    let connection =
        ScriptedConnection::of_lines(&["+OK", "-ERR error message", ":2", "$-1", "*-1"]);
    let protocol = ProtocolProcessor::new();
    let read = || protocol.read(&*connection);
    assert!(read().unwrap().is_ok());
    let Response::Error(error) = read().unwrap() else {
        panic!("not an error");
    };
    assert_eq!("ERR error message", error.message());
    assert_same(&2_i64.into(), &reply(read()));
    assert_same(&Value::Null, &reply(read()));
    assert_same(&Value::Null, &reply(read()));
    assert_eq!(vec!["readLine"; 5], connection.calls());
}

#[test]
fn testIterableMultibulkSupport() {
    let connection = ScriptedConnection::of_lines(&["*1"]);
    let protocol = ProtocolProcessor::new();
    protocol.use_iterable_multibulk(true);
    let Value::Object(iterator) = reply(protocol.read(&*connection)) else {
        panic!("not an object");
    };
    assert_eq!("Predis\\Response\\Iterator\\MultiBulk", iterator.class());
    assert_eq!(1, connection.count("readLine"));
}

#[test]
fn testUnknownResponsePrefix() {
    let connection = ScriptedConnection::of_lines(&["!"]);
    assert_throws(
        ProtocolProcessor::new().read(&*connection),
        ExceptionClass::Protocol,
        "Unknown response prefix: '!' [tcp://127.0.0.1:6379]",
    );
    assert_eq!(1, connection.count("readLine"));
}
