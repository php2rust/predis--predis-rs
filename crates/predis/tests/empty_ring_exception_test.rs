//! Port of tests/Predis/Cluster/Distributor/EmptyRingExceptionTest.php.
//!
//! Upstream: predis/predis tests/Predis/Cluster/Distributor/EmptyRingExceptionTest.php

use php2rs_predis_predis::{Exception, ExceptionClass};

use crate::support::assert_throws;

#[test]
fn testExceptionMessage() {
    let thrown = Err::<(), _>(Exception::new(ExceptionClass::EmptyRing, "Empty Ring"));
    assert_throws(thrown, ExceptionClass::EmptyRing, "Empty Ring");
    assert_eq!(
        "Predis\\Cluster\\Distributor\\EmptyRingException",
        ExceptionClass::EmptyRing.name()
    );
}
