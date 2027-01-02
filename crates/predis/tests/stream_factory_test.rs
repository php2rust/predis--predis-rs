//! Port of tests/Predis/Connection/Resource/StreamFactoryTest.php.
//! Upstream's error handler throws for each warning; here the factory gives
//! none.
//!
//! Upstream: predis/predis tests/Predis/Connection/Resource/StreamFactoryTest.php

use std::net::TcpListener;

use php2rs_compatibility_tools::value::{Value, error_handler};
use php2rs_predis_predis::connection::{SharedStream, StreamFactory, StreamFactoryInterface as _};
use php2rs_predis_predis::{Exception, ExceptionClass, Parameters};

use crate::support::assoc;
use crate::test_server::{TestServer, Then};

/// `(new StreamFactory())->createStream(...)` without a warning.
#[track_caller]
fn create(port: u16, more: &[(&str, Value)]) -> Result<SharedStream, Exception> {
    let mut parameters = assoc(more);
    parameters.insert("port", i64::from(port).into());
    let parameters = Parameters::new(&parameters);
    let (stream, warnings) = error_handler::collect(|| StreamFactory.create_stream(&parameters));
    assert!(warnings.is_empty(), "{warnings:?}");
    stream
}

#[test]
fn testThrowsStreamInitExceptionInsteadOfWarningOnRefusedConnection() {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    drop(server);
    let error = create(port, &[]).unwrap_err();
    assert_eq!(ExceptionClass::StreamInit, error.class);
    let message = format!("Connection refused [tcp://127.0.0.1:{port}]");
    assert_eq!(message, error.message);
}

#[test]
fn testSetsFractionalReadWriteTimeoutWithoutErrors() {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    let stream = create(port, &[("read_write_timeout", 1.1.into())]).unwrap();
    stream.close();
}

#[test]
fn testThrowsStreamInitExceptionInsteadOfWarningOnFailedTlsHandshake() {
    let server = TestServer::new("-ERR not a TLS server\r\n", Then::Waits, None);
    let error = create(server.port, &[("scheme", "tls".into())]).unwrap_err();
    assert_eq!(ExceptionClass::StreamInit, error.class);
    let start = "Error while switching to encrypted communication: SSL operation failed with \
                 code 1. OpenSSL Error messages: error:";
    let end = format!(" [tls://127.0.0.1:{}]", server.port);
    let message = error.message;
    assert!(
        message.starts_with(start) && message.ends_with(&end),
        "{message}"
    );
    assert!(!message.contains(['\n', '<', '>', '&']), "{message}");
}
