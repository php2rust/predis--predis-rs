//! Port of tests/Predis/Protocol/Text/ResponseReaderTest.php.
//!
//! Upstream: predis/predis tests/Predis/Protocol/Text/ResponseReaderTest.php

use std::ptr;

use php2rs_compatibility_tools::value::Value;
use php2rs_predis_predis::connection::CompositeConnection;
use php2rs_predis_predis::protocol::ResponseReader as _;
use php2rs_predis_predis::protocol::text::ResponseReader;
use php2rs_predis_predis::protocol::text::handler::ResponseHandler;
use php2rs_predis_predis::{Exception, ExceptionClass, Response};
use rstest::rstest;

use crate::scripted_connection::ScriptedConnection;
use crate::support::{assert_same, assert_throws, reply};

#[rstest]
#[case::status(b'+', "StatusResponse")]
#[case::error(b'-', "ErrorResponse")]
#[case::integer(b':', "IntegerResponse")]
#[case::bulk(b'$', "BulkResponse")]
#[case::multi_bulk(b'*', "MultiBulkResponse")]
fn testDefaultHandlers(#[case] prefix: u8, #[case] class: &str) {
    let reader = ResponseReader::new();
    assert_eq!(class, format!("{:?}", reader.handler(prefix).unwrap()));
    assert!(reader.handler(b'!').is_none());
}

#[derive(Debug)]
struct MockHandler(&'static str);

impl ResponseHandler for MockHandler {
    fn handle(
        &self,
        _connection: &dyn CompositeConnection,
        _payload: &[u8],
    ) -> Result<Response, Exception> {
        Ok(Response::Value(self.0.into()))
    }
}

#[test]
fn testReplaceHandler() {
    let handler = Box::new(MockHandler("mine"));
    let expected = &raw const *handler;
    let mut reader = ResponseReader::new();
    reader.set_handler(b'+', handler);
    assert!(ptr::addr_eq(expected, reader.handler(b'+').unwrap()));
    let connection = ScriptedConnection::of_lines(&["+OK"]);
    assert_same(&"mine".into(), &reply(reader.read(&*connection)));
}

#[test]
fn testReadResponse() {
    let connection =
        ScriptedConnection::of_lines(&["+OK", "-ERR error message", ":2", "$-1", "*-1"]);
    let reader = ResponseReader::new();
    let read = || reader.read(&*connection);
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

/// Reads one reply of which PHP has this exception.
#[track_caller]
fn assert_refused(line: &'static str, message: &str) {
    let connection = ScriptedConnection::of_lines(&[line]);
    let read = ResponseReader::new().read(&*connection);
    assert_throws(read, ExceptionClass::Protocol, message);
    assert_eq!(1, connection.count("readLine"));
}

#[test]
fn testEmptyResponseHeader() {
    assert_refused(
        "",
        "Unexpected empty response header [tcp://127.0.0.1:6379]",
    );
}

#[test]
fn testUnknownResponsePrefix() {
    assert_refused("!", "Unknown response prefix: '!' [tcp://127.0.0.1:6379]");
}
