//! Port of tests/Predis/Pipeline/AtomicTest.php.
//!
//! Upstream: predis/predis tests/Predis/Pipeline/AtomicTest.php

use php2rs_compatibility_tools::value::Value;
use php2rs_predis_predis::pipeline::Pipeline;
use php2rs_predis_predis::response::Error;
use php2rs_predis_predis::{Client, ExceptionClass, Options, Response, Status};

use crate::fake_connection::{FakeAggregate, FakeNode, Kind};
use crate::pipeline_test::client_of;
use crate::support::list;

fn status(payload: &str) -> Response {
    Response::Status(Status::new(payload))
}

fn queued() -> Response {
    status("QUEUED")
}

/// The calls of a node are `executeCommand(MULTI)` and `EXEC` (or the
/// given last one), and `writeRequest(PING)` for each.
#[track_caller]
fn assert_calls(node: &FakeNode, executed: &[&str], written: usize) {
    assert_eq!(executed, node.commands("executeCommand"));
    assert_eq!(vec!["PING"; written], node.commands("writeRequest"));
}

pub fn pings(pipeline: &mut Pipeline<'_, Client>, count: usize) {
    for _ in 0..count {
        pipeline.call("ping", Vec::new()).unwrap();
    }
}

#[test]
fn testPipelineWithSingleConnection() {
    let pong = Status::new("PONG");
    let node = FakeNode::new();
    let exec = list(vec![Value::new_object(pong.clone()); 3]);
    node.on_execute_replies(vec![status("OK"), Response::Value(exec)]);
    node.on_read_response_replies(vec![queued(), queued(), queued()]);
    let client = client_of(&node, &[]);
    let mut pipeline = Pipeline::atomic(&client).unwrap();
    pings(&mut pipeline, 3);
    let pong = Response::Status(pong);
    assert_eq!(
        vec![pong.clone(), pong.clone(), pong],
        pipeline.execute().unwrap()
    );
    assert_calls(&node, &["MULTI", "EXEC"], 3);
    assert_eq!(3, node.count("readResponse"));
}

#[test]
fn testThrowsExceptionOnAbortedTransaction() {
    let node = FakeNode::new();
    node.on_execute_replies(vec![status("OK"), Response::Value(Value::Null)]);
    node.on_read_response_replies(vec![queued(), queued(), queued()]);
    let client = client_of(&node, &[]);
    let mut pipeline = Pipeline::atomic(&client).unwrap();
    pings(&mut pipeline, 3);
    let error = pipeline.execute().unwrap_err();
    assert_eq!(ExceptionClass::Client, error.class);
    assert!(
        error
            .message
            .contains("The underlying transaction has been aborted by the server")
    );
    assert_calls(&node, &["MULTI", "EXEC"], 3);
    assert_eq!(3, node.count("readResponse"));
}

#[test]
fn testPipelineWithErrorInTransaction() {
    let node = FakeNode::new();
    node.on_execute_replies(vec![status("OK"), status("OK")]);
    let error = Response::Error(Error::new("ERR Test error"));
    node.on_read_response_replies(vec![queued(), queued(), error]);
    let client = client_of(&node, &[]);
    let mut pipeline = Pipeline::atomic(&client).unwrap();
    pings(&mut pipeline, 3);
    let error = pipeline.execute().unwrap_err();
    assert_eq!(ExceptionClass::Server, error.class);
    assert_eq!("ERR Test error", error.message);
    assert_calls(&node, &["MULTI", "DISCARD"], 3);
    assert_eq!(3, node.count("readResponse"));
}

#[test]
fn testThrowsServerExceptionOnResponseErrorByDefault() {
    let node = FakeNode::new();
    node.on_execute_replies(vec![status("OK"), status("OK")]);
    node.on_read_response_replies(vec![Response::Error(Error::new("ERR Test error"))]);
    let client = client_of(&node, &[]);
    let mut pipeline = Pipeline::atomic(&client).unwrap();
    pings(&mut pipeline, 2);
    let error = pipeline.execute().unwrap_err();
    assert_eq!(ExceptionClass::Server, error.class);
    assert_eq!("ERR Test error", error.message);
    assert_calls(&node, &["MULTI", "DISCARD"], 2);
    assert_eq!(1, node.count("readResponse"));
}

#[test]
fn testReturnsResponseErrorWithClientExceptionsSetToFalse() {
    let pong = Status::new("PONG");
    let error = Error::new("ERR Test error");
    let node = FakeNode::new();
    let exec = list(vec![
        Value::new_object(pong.clone()),
        Value::new_object(pong.clone()),
        Value::new_object(error.clone()),
    ]);
    node.on_execute_replies(vec![status("OK"), Response::Value(exec)]);
    node.on_read_response_replies(vec![queued(), queued(), queued()]);
    let client = client_of(&node, &[("exceptions", Value::Bool(false))]);
    let mut pipeline = Pipeline::atomic(&client).unwrap();
    pings(&mut pipeline, 3);
    let expected = vec![
        Response::Status(pong.clone()),
        Response::Status(pong),
        Response::Error(error),
    ];
    assert_eq!(expected, pipeline.execute().unwrap());
    assert_calls(&node, &["MULTI", "EXEC"], 3);
    assert_eq!(3, node.count("readResponse"));
}

#[test]
fn testExecutorWithAggregateConnection() {
    let aggregate = FakeAggregate::new(Kind::Aggregate);
    let client = Client::from_connection(aggregate.connection(), Options::default());
    let mut pipeline = Pipeline::atomic(&client).unwrap();
    pings(&mut pipeline, 1);
    let error = pipeline.execute().unwrap_err();
    assert_eq!(ExceptionClass::Client, error.class);
    assert!(
        error.message.contains(
            "The class 'Predis\\Pipeline\\Atomic' does not support aggregate connections"
        ),
        "{error:?}"
    );
}
