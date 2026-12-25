//! Port of tests/Predis/CommunicationExceptionTest.php, and of the two
//! tests that run it for a subclass.
//!
//! Upstream: predis/predis tests/Predis/CommunicationExceptionTest.php tests/Predis/Connection/ConnectionExceptionTest.php tests/Predis/Protocol/ProtocolExceptionTest.php

use php2rs_predis_predis::ExceptionClass::{Connection, Protocol, Role};
use php2rs_predis_predis::{Exception, ExceptionClass, SharedNode};
use rstest::rstest;

use crate::mock_connection::Shared;
use crate::scripted_connection::ScriptedConnection;
use crate::support::assert_throws;

// Upstream mocks a subclass of the abstract class; here they are the real
// ones.

#[rstest]
fn testExceptionReturnsInnerConnection(
    #[values(Role, Connection, Protocol)] class: ExceptionClass,
) {
    let connection: SharedNode = ScriptedConnection::of_lines(&[]);
    let exception = Exception::communication(class, &*connection, "Communication error message", 0);
    let inner = exception.connection.unwrap();
    assert!(Shared::ptr_eq(&connection, &inner));
}

#[rstest]
fn testExceptionMessage(#[values(Role, Connection, Protocol)] class: ExceptionClass) {
    let connection = ScriptedConnection::of_lines(&[]);
    let message = "Connection error message";
    let exception = Exception::communication(class, &*connection, message, 0);
    assert!(exception.class.is_a("Predis\\CommunicationException"));
    assert_throws(Err::<(), _>(exception), class, message);
}

#[rstest]
fn testShouldResetConnectionIsTrue(#[values(Role, Connection, Protocol)] class: ExceptionClass) {
    let connection = ScriptedConnection::of_lines(&[]);
    let exception = Exception::communication(class, &*connection, "Communication error message", 0);
    assert!(exception.should_reset_connection());
}

#[rstest]
fn testCommunicationExceptionHandling(#[values(Role, Connection, Protocol)] class: ExceptionClass) {
    let connection = ScriptedConnection::of_lines(&[]);
    let message = "Communication error message";
    let exception = Exception::communication(class, &*connection, message, 0).handle();
    assert!(exception.class.is_a("Predis\\CommunicationException"));
    assert_eq!(message, exception.message);
    assert_eq!(vec!["isConnected", "disconnect"], connection.calls());
}
