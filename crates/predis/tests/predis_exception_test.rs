//! Port of tests/Predis/PredisExceptionTest.php.
//!
//! Upstream: predis/predis tests/Predis/PredisExceptionTest.php

use php2rs_predis_predis::{Exception, ExceptionClass};

#[test]
fn testExceptionMessage() {
    // upstream mocks a subclass of the abstract class; here it is a real one
    let message = "Predis exception message";
    let exception = Exception::new(ExceptionClass::Client, message);
    assert!(exception.class.is_a("Predis\\PredisException"));
    assert_eq!(message, exception.message);
}
