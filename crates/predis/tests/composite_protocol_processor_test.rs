//! Port of tests/Predis/Protocol/Text/CompositeProtocolProcessorTest.php.
//!
//! Upstream: predis/predis tests/Predis/Protocol/Text/CompositeProtocolProcessorTest.php

use std::ptr;

use php2rs_predis_predis::command::Command;
use php2rs_predis_predis::connection::CompositeConnection;
use php2rs_predis_predis::protocol::text::CompositeProtocolProcessor;
use php2rs_predis_predis::protocol::{ProtocolProcessor as _, RequestSerializer, ResponseReader};
use php2rs_predis_predis::{Exception, Response};

use crate::scripted_connection::ScriptedConnection;
use crate::support::{assert_same, reply};

/// A serializer that gives its text. Its text also keeps two of them apart:
/// values without a size have no address of their own.
#[derive(Debug)]
struct MockSerializer(&'static str);

impl RequestSerializer for MockSerializer {
    fn serialize(&self, command: &Command) -> Vec<u8> {
        assert_eq!("PING", command.id());
        self.0.as_bytes().to_vec()
    }
}

#[derive(Debug)]
struct MockReader(&'static str);

impl ResponseReader for MockReader {
    fn read(&self, connection: &dyn CompositeConnection) -> Result<Response, Exception> {
        assert_eq!("127.0.0.1:6379", connection.id());
        Ok(Response::Value(self.0.into()))
    }
}

/// `assertSame($serializer, $protocol->getRequestSerializer())`.
#[track_caller]
fn assert_serializer(expected: *const MockSerializer, protocol: &CompositeProtocolProcessor) {
    assert!(ptr::addr_eq(expected, protocol.request_serializer()));
}

/// `assertSame($reader, $protocol->getResponseReader())`.
#[track_caller]
fn assert_reader(expected: *const MockReader, protocol: &CompositeProtocolProcessor) {
    assert!(ptr::addr_eq(expected, protocol.response_reader().unwrap()));
}

#[test]
fn testConstructor() {
    let protocol = CompositeProtocolProcessor::default();
    let serializer = format!("{:?}", protocol.request_serializer());
    assert_eq!("RequestSerializer", serializer);
    let reader = format!("{:?}", protocol.response_reader().unwrap());
    assert!(reader.starts_with("ResponseReader"), "{reader}");
}

#[test]
fn testConstructorWithArguments() {
    let serializer = Box::new(MockSerializer(""));
    let reader = Box::new(MockReader(""));
    let (first, second) = (&raw const *serializer, &raw const *reader);
    let protocol = CompositeProtocolProcessor::new(Some(serializer), Some(reader));
    assert_serializer(first, &protocol);
    assert_reader(second, &protocol);
}

#[test]
fn testCustomRequestSerializer() {
    let serializer = Box::new(MockSerializer(""));
    let expected = &raw const *serializer;
    let mut protocol = CompositeProtocolProcessor::default();
    protocol.set_request_serializer(serializer);
    assert_serializer(expected, &protocol);
}

#[test]
fn testCustomResponseReader() {
    let reader = Box::new(MockReader(""));
    let expected = &raw const *reader;
    let mut protocol = CompositeProtocolProcessor::default();
    protocol.set_response_reader(reader);
    assert_reader(expected, &protocol);
}

#[test]
fn testConnectionWrite() {
    let request = "*1\r\n$4\r\nPING\r\n";
    let connection = ScriptedConnection::of_lines(&[]);
    let serializer = Box::new(MockSerializer(request));
    let protocol = CompositeProtocolProcessor::new(Some(serializer), None);
    let command = Command::raw("PING", Vec::new());
    protocol.write(&*connection, &command).unwrap();
    assert_eq!(vec![format!("writeBuffer {request}")], connection.calls());
}

#[test]
fn testConnectionRead() {
    let connection = ScriptedConnection::of_lines(&[]);
    let protocol = CompositeProtocolProcessor::new(None, Some(Box::new(MockReader("bulk"))));
    assert_same(&"bulk".into(), &reply(protocol.read(&*connection)));
}
