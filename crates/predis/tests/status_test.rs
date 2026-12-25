//! Port of tests/Predis/Response/StatusTest.php.
//!
//! Upstream: predis/predis tests/Predis/Response/StatusTest.php

use php2rs_predis_predis::{Response, Status};

#[test]
fn testStatusResponse() {
    let status = Status::new("OK");
    // assertInstanceOf(ResponseInterface): a status is a reply.
    let response = Response::Status(status.clone());
    assert!(matches!(response, Response::Status(_)));
    assert_eq!("OK", status.payload());
}

#[test]
fn testStatusToString() {
    let queued = Status::new("OK");
    assert_eq!("OK", queued.to_string());
}

#[test]
fn testStaticGetMethod() {
    for payload in ["OK", "QUEUED", "PONG"] {
        assert_eq!(payload, Status::get(payload).to_string());
    }
}
