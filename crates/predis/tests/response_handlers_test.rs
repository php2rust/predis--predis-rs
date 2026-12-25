//! Port of tests/Predis/Protocol/Text/Handler/*.php.
//!
//! Upstream: predis/predis tests/Predis/Protocol/Text/Handler/BulkResponseTest.php tests/Predis/Protocol/Text/Handler/ErrorResponseTest.php tests/Predis/Protocol/Text/Handler/IntegerResponseTest.php tests/Predis/Protocol/Text/Handler/MultiBulkResponseTest.php tests/Predis/Protocol/Text/Handler/StatusResponseTest.php tests/Predis/Protocol/Text/Handler/StreamableMultiBulkResponseTest.php

use php2rs_compatibility_tools::value::Value;
use php2rs_predis_predis::protocol::text::handler::{
    BulkResponse, ErrorResponse, IntegerResponse, MultiBulkResponse, ResponseHandler,
    StatusResponse, StreamableMultiBulkResponse,
};
use php2rs_predis_predis::{ExceptionClass, Response};
use rstest::rstest;

use crate::scripted_connection::ScriptedConnection;
use crate::support::{assert_same, assert_throws, list, reply, vals};

/// `BulkResponseTest::testZeroLengthBulk` and `::testBulk`.
#[rstest]
#[case::testZeroLengthBulk("0", "", "\r\n")]
#[case::testBulk("22", "This is a bulk string.", "This is a bulk string.\r\n")]
fn reads_a_bulk(#[case] payload: &str, #[case] expected: &str, #[case] buffer: &'static str) {
    let connection = ScriptedConnection::of(&[], &[buffer]);
    let bulk = BulkResponse.handle(&*connection, payload.as_bytes());
    assert_same(&expected.into(), &reply(bulk));
    let read = format!("readBuffer {}", expected.len() + 2);
    assert_eq!(vec![read], connection.calls());
}

/// `testNull` of `BulkResponseTest`, `IntegerResponseTest` and
/// `MultiBulkResponseTest`.
#[rstest]
#[case::bulk(&BulkResponse, "-1")]
#[case::integer(&IntegerResponse, "nil")]
#[case::multi_bulk(&MultiBulkResponse, "-1")]
fn testNull(#[case] handler: &dyn ResponseHandler, #[case] payload: &str) {
    let connection = ScriptedConnection::of_lines(&[]);
    let null = handler.handle(&*connection, payload.as_bytes());
    assert_same(&Value::Null, &reply(null));
    assert_eq!(Vec::<String>::new(), connection.calls());
}

/// `BulkResponseTest::testInvalidLengthString` and
/// `::testInvalidLengthInteger`, and `testInvalid` of the others.
#[rstest]
#[case::bulk_testInvalidLengthString(
    &BulkResponse,
    "invalid",
    "Cannot parse 'invalid' as a valid length for a bulk response"
)]
#[case::bulk_testInvalidLengthInteger(
    &BulkResponse,
    "-5",
    "Value '-5' is not a valid length for a bulk response"
)]
#[case::integer(
    &IntegerResponse,
    "invalid",
    "Cannot parse 'invalid' as a valid numeric response"
)]
#[case::multi_bulk(
    &MultiBulkResponse,
    "invalid",
    "Cannot parse 'invalid' as a valid length of a multi-bulk response"
)]
#[case::streamable_multi_bulk(
    &StreamableMultiBulkResponse,
    "invalid",
    "Cannot parse 'invalid' as a valid length for a multi-bulk response"
)]
fn testInvalid(
    #[case] handler: &dyn ResponseHandler,
    #[case] payload: &str,
    #[case] message: &str,
) {
    let connection = ScriptedConnection::of_lines(&[]);
    assert_throws(
        handler.handle(&*connection, payload.as_bytes()),
        ExceptionClass::Protocol,
        &format!("{message} [tcp://127.0.0.1:6379]"),
    );
    assert_eq!(0, connection.count("read"));
}

/// `ErrorResponseTest`.
#[test]
fn testOk() {
    let message = "ERR Operation against a key holding the wrong kind of value";
    let connection = ScriptedConnection::of_lines(&[]);
    let response = ErrorResponse.handle(&*connection, message.as_bytes());
    let Response::Error(error) = response.unwrap() else {
        panic!("not an error");
    };
    assert_eq!(message, error.message());
    assert_eq!(Vec::<String>::new(), connection.calls());
}

/// `IntegerResponseTest`.
#[test]
fn testInteger() {
    let connection = ScriptedConnection::of_lines(&[]);
    for (payload, expected) in [("0", 0), ("1", 1), ("10", 10), ("-10", -10)] {
        let integer = IntegerResponse.handle(&*connection, payload.as_bytes());
        assert_same(&Value::Int(expected), &reply(integer));
    }
    assert_eq!(Vec::<String>::new(), connection.calls());
}

/// `MultiBulkResponseTest`.
#[test]
fn testMultiBulk() {
    let connection = ScriptedConnection::of(&["$3", "$3"], &["foo\r\n", "bar\r\n"]);
    let replies = MultiBulkResponse.handle(&*connection, b"2");
    assert_same(&list(vals!["foo", "bar"]), &reply(replies));
    let one = ["readLine", "readBuffer 5"];
    let calls = [&["getProtocol"][..], &one[..], &one[..]].concat();
    assert_eq!(calls, connection.calls());
}

/// `StatusResponseTest`.
#[rstest]
#[case::testOk("OK")]
#[case::testQueued("QUEUED")]
#[case::testPlainString("Background saving started")]
fn reads_a_status(#[case] payload: &str) {
    let connection = ScriptedConnection::of_lines(&[]);
    let response = StatusResponse.handle(&*connection, payload.as_bytes());
    let Response::Status(status) = response.unwrap() else {
        panic!("not a status");
    };
    assert_eq!(payload, status.payload());
    assert_eq!(Vec::<String>::new(), connection.calls());
}

/// `StreamableMultiBulkResponseTest::testOk`.
#[test]
fn gives_an_iterator() {
    let connection = ScriptedConnection::of_lines(&[]);
    let iterator = reply(StreamableMultiBulkResponse.handle(&*connection, b"1"));
    let Value::Object(iterator) = iterator else {
        panic!("not an object");
    };
    assert_eq!("Predis\\Response\\Iterator\\MultiBulk", iterator.class());
    // The first element is read at once, through the connection's read().
    assert_eq!(vec!["read"], connection.calls());
}
