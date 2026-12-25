//! Port of tests/Predis/ClientExceptionTest.php.
//!
//! Upstream: predis/predis tests/Predis/ClientExceptionTest.php

use php2rs_predis_predis::{Exception, ExceptionClass};

use crate::support::assert_throws;

#[test]
fn testExceptionMessage() {
    let message = "This is a client exception.";
    let thrown = Err::<(), _>(Exception::new(ExceptionClass::Client, message));
    assert_throws(thrown, ExceptionClass::Client, message);
}

#[test]
fn testExceptionClass() {
    let exception = Exception::new(ExceptionClass::Client, "");
    assert_eq!("Predis\\ClientException", exception.class.name());
    assert!(exception.class.is_a("Predis\\ClientException"));
    assert!(exception.class.is_a("Predis\\PredisException"));
}
