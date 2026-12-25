//! Tests of the session handler, which upstream has no tests for.
//!
//! Upstream: none

use php2rs_compatibility_tools::value::{PhpArray, PhpString, Value};
use php2rs_predis_predis::session::Handler;
use php2rs_predis_predis::{Error, ExceptionClass, Response, Status};

use crate::fake_connection::FakeNode;
use crate::pipeline_test::client_of;
use crate::support::{assert_throws, assoc, vals};

#[test]
fn reads_writes_and_destroys_a_session() {
    let node = FakeNode::new();
    let value = |value: &str| Response::Value(Value::from(value));
    node.on_execute_replies(vec![
        Response::Status(Status::new("OK")),
        value("a|i:1;"),
        Response::Value(Value::Null),
        value("0"),
        Response::Value(Value::Int(1)),
    ]);
    let handler = Handler::new(client_of(&node, &[]), &PhpArray::new());
    assert!(handler.open("/tmp", "id"));
    assert!(handler.write("id", "a|i:1;").unwrap());
    assert_eq!(PhpString::from("a|i:1;"), handler.read("id").unwrap());
    // Without data, and PHP's false string.
    assert_eq!(PhpString::default(), handler.read("id").unwrap());
    assert_eq!(PhpString::default(), handler.read("id").unwrap());
    assert!(handler.destroy("id").unwrap());
    assert!(handler.gc(5));
    assert!(handler.close());
    let calls = node.calls_of("executeCommand");
    assert!(calls[0].is_command("SETEX", &vals!["id", 1440, "a|i:1;"]));
    assert!(calls[1].is_command("GET", &vals!["id"]));
    assert!(calls[4].is_command("DEL", &vals!["id"]));
}

#[test]
fn takes_the_lifetime_of_the_options() {
    let node = FakeNode::new();
    let options = assoc(&[("gc_maxlifetime", "60".into())]);
    let handler = Handler::new(client_of(&node, &[]), &options);
    assert_eq!(60, handler.max_life_time());
    handler.write("id", "data").unwrap();
    let calls = node.calls_of("executeCommand");
    assert!(calls[0].is_command("SETEX", &vals!["id", 60, "data"]));
    assert!(handler.client().connection().as_node().is_some());
}

#[test]
fn throws_what_the_client_throws() {
    let node = FakeNode::new();
    node.on_execute_replies(vec![Response::Error(Error::new("ERR no"))]);
    let handler = Handler::new(client_of(&node, &[]), &PhpArray::new());
    assert_throws(handler.read("id"), ExceptionClass::Server, "ERR no");
}
