//! Port of tests/Predis/Response/ServerExceptionTest.php.
//!
//! Upstream: predis/predis tests/Predis/Response/ServerExceptionTest.php

use php2rs_predis_predis::{Exception, ExceptionClass};

use crate::support::assert_throws;

const ERR_WRONG_KEY_TYPE: &str = "ERR Operation against a key holding the wrong kind of value";

fn server_exception() -> Exception {
    Exception::new(ExceptionClass::Server, ERR_WRONG_KEY_TYPE)
}

#[test]
fn testExceptionMessage() {
    assert_throws::<()>(
        Err(server_exception()),
        ExceptionClass::Server,
        ERR_WRONG_KEY_TYPE,
    );
}

#[test]
fn testExceptionClass() {
    let class = server_exception().class;
    for parent in [
        "Predis\\Response\\ServerException",
        "Predis\\Response\\ErrorInterface",
        "Predis\\Response\\ResponseInterface",
        "Predis\\PredisException",
    ] {
        assert!(class.is_a(parent), "{parent}");
    }
}

#[test]
fn testErrorType() {
    assert_eq!("ERR", server_exception().error_type());
}

#[test]
fn testToErrorResponse() {
    let exception = server_exception();
    let error = exception.to_error_response();
    assert_eq!(exception.message, error.message());
    assert_eq!(exception.error_type(), error.error_type());
}
