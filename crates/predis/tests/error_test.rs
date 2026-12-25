//! Port of tests/Predis/Response/ErrorTest.php.
//!
//! Upstream: predis/predis tests/Predis/Response/ErrorTest.php

use php2rs_predis_predis::{Error, Response};

const ERR_WRONG_KEY_TYPE: &str = "ERR Operation against a key holding the wrong kind of value";

#[test]
fn testResponseErrorClass() {
    // assertInstanceOf(ErrorInterface / ResponseInterface): an error is a
    // reply.
    let response = Response::Error(Error::new(ERR_WRONG_KEY_TYPE));
    assert!(matches!(response, Response::Error(_)));
}

#[test]
fn testErrorMessage() {
    assert_eq!(ERR_WRONG_KEY_TYPE, Error::new(ERR_WRONG_KEY_TYPE).message());
}

#[test]
fn testErrorType() {
    assert_eq!("ERR", Error::new(ERR_WRONG_KEY_TYPE).error_type());
}

#[test]
fn testToString() {
    assert_eq!(
        ERR_WRONG_KEY_TYPE,
        Error::new(ERR_WRONG_KEY_TYPE).to_string()
    );
}
