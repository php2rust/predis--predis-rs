//! Port of tests/Predis/Pipeline/AtomicTest.php.
//!
//! Upstream: predis/predis tests/Predis/Pipeline/AtomicTest.php

use std::sync::Mutex;

use php2rs_compatibility_tools::value::Value;
use php2rs_predis_predis::pipeline::Pipeline;
use php2rs_predis_predis::response::Error;
use php2rs_predis_predis::retry::{ExponentialBackoff, NoBackoff, Retry, RetryStrategy};
use php2rs_predis_predis::{
    Client, Exception, ExceptionClass, Options, Parameters, Response, Status,
};

use crate::fake_connection::{FakeAggregate, FakeNode, Kind};
use crate::mock_connection::Shared;
use crate::pipeline_test::client_of;
use crate::support::{assoc, list, node_parameters, vals};

fn status(payload: &str) -> Response {
    Response::Status(Status::new(payload))
}

fn queued() -> Response {
    status("QUEUED")
}

/// The calls of a node are `executeCommand(MULTI)` and `EXEC` (or the
/// given last one), and one `write()` with all pings.
#[track_caller]
fn assert_calls(node: &FakeNode, executed: &[&str], written: usize) {
    assert_eq!(executed, node.commands("executeCommand"));
    assert_eq!(vec![PING.repeat(written)], node.writes());
}

/// `(new PING())->serializeCommand()`.
pub const PING: &str = "*1\r\n$4\r\nPING\r\n";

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

/// `new Parameters(['retry' => new Retry($strategy, $retries)])`.
pub fn with_retry(strategy: impl RetryStrategy, retries: i64) -> Parameters {
    let retry = Value::new_object(Retry::new(strategy, retries));
    Parameters::new(&assoc(&[("retry", retry)]))
}

/// The parameters of the tests of an operation that fails three times.
pub fn three_retries() -> Parameters {
    with_retry(ExponentialBackoff::new(1000, 10_000, false), 3)
}

/// `new TimeoutException($connection)`, three times.
pub fn timeouts(node: &FakeNode) -> Vec<Exception> {
    let timeout = Exception::communication(ExceptionClass::Timeout, node, "", 0);
    vec![timeout; 3]
}

/// `$pipeline->execute()` of an atomic pipeline with `SET key value`.
fn execute_set(node: &FakeNode) -> Result<Vec<Response>, Exception> {
    let client = client_of(node, &[]);
    Pipeline::atomic(&client)
        .unwrap()
        .execute_with(|pipe| pipe.call("set", vals!["key", "value"]).map(|_| ()))
}

#[test]
fn testRetryStandalonePipelineOnRetryableErrors() {
    let node = FakeNode::with_parameters(three_retries());
    let pongs = Response::Value(list(vals!["PONG", "PONG", "PONG"]));
    node.on_execute_replies(vec![
        status("OK"),
        status("OK"),
        status("OK"),
        status("OK"),
        pongs,
    ]);
    node.on_send_failures(timeouts(&node));
    let queued = Response::Value("+QUEUED\r\n".into());
    node.on_read_response_replies(vec![queued.clone(), queued.clone(), queued]);
    let client = client_of(&node, &[]);
    let responses = Pipeline::atomic(&client).unwrap().execute_with(|pipe| {
        pings(pipe, 3);
        Ok(())
    });
    let pong = Response::Value("PONG".into());
    assert_eq!(vec![pong.clone(), pong.clone(), pong], responses.unwrap());
    let executed = ["MULTI", "MULTI", "MULTI", "MULTI", "EXEC"];
    assert_eq!(executed, *node.commands("executeCommand"));
    assert_eq!(4, node.writes().len());
    assert_eq!(3, node.count("readResponse"));
    assert!(node.count("disconnect") >= 3);
}

const SET: &str = "*3\r\n$3\r\nSET\r\n$3\r\nkey\r\n$5\r\nvalue\r\n";

#[test]
fn testRetryResendsMultiOnNewConnection() {
    let node = FakeNode::with_parameters(with_retry(NoBackoff, 1));
    node.on_execute(|command| {
        Ok(match command.id() {
            "EXEC" => Response::Value(list(vals!["OK"])),
            _ => status("OK"),
        })
    });
    let failure = Mutex::new(Some(connection_exception(&node, "Connection failed")));
    node.on_read_response(move |_| {
        failure
            .lock()
            .unwrap()
            .take()
            .map_or_else(|| Ok(queued()), Err)
    });
    assert_eq!(
        vec![Response::Value("OK".into())],
        execute_set(&node).unwrap()
    );
    let calls = node.calls().into_iter();
    let events = calls.filter_map(|call| match call.method {
        "executeCommand" => call.command.map(|command| command.id().to_owned()),
        "write" | "disconnect" => Some(call.method.to_owned()),
        _ => None,
    });
    let expected = ["MULTI", "write", "disconnect", "MULTI", "write", "EXEC"];
    assert_eq!(expected, *events.collect::<Vec<_>>());
    assert_eq!(vec![SET, SET], node.writes());
}

fn connection_exception(node: &FakeNode, message: &str) -> Exception {
    Exception::communication(ExceptionClass::Connection, node, message, 0)
}

/// A node whose `executeCommand()` gives `OK`, then `second`, and whose
/// `readResponse()` gives `reply`.
fn failing_after_multi(
    parameters: Parameters,
    reply: Response,
    second: impl FnOnce(&FakeNode) -> Result<Response, Exception>,
) -> Shared<FakeNode> {
    let node = FakeNode::with_parameters(parameters);
    let mut replies = vec![Ok(status("OK")), second(&node)].into_iter();
    node.on_execute(move |_| replies.next().expect("two commands"));
    node.on_read_response_replies(vec![reply]);
    node
}

#[test]
fn testDoesNotRetryExecOnConnectionError() {
    let node = failing_after_multi(with_retry(NoBackoff, 2), queued(), |node| {
        Err(connection_exception(node, "Connection lost on EXEC"))
    });
    let error = execute_set(&node).unwrap_err();
    assert_eq!(ExceptionClass::Connection, error.class);
    assert_eq!("Connection lost on EXEC", error.message);
    assert_eq!(vec!["MULTI", "EXEC"], node.commands("executeCommand"));
    assert_eq!(1, node.writes().len());
}

#[test]
fn testThrowsServerExceptionOnExecErrorResponse() {
    let message = "EXECABORT Transaction discarded because of previous errors.";
    let node = failing_after_multi(Parameters::default(), queued(), |_| {
        Ok(Response::Error(Error::new(message)))
    });
    let error = execute_set(&node).unwrap_err();
    assert_eq!(
        (ExceptionClass::Server, message),
        (error.class, &*error.message)
    );
    assert_eq!(vec!["MULTI", "EXEC"], node.commands("executeCommand"));
    assert_eq!(1, node.writes().len());
    assert!(node.count("disconnect") >= 1);
}

#[test]
fn testThrowsServerExceptionOnMultiErrorResponse() {
    let message = "READONLY You can't write against a read only replica.";
    let node = FakeNode::with_parameters(with_retry(NoBackoff, 2));
    node.on_execute_replies(vec![Response::Error(Error::new(message))]);
    let error = execute_set(&node).unwrap_err();
    assert_eq!(
        (ExceptionClass::Server, message),
        (error.class, &*error.message)
    );
    assert_eq!(vec!["MULTI"], node.commands("executeCommand"));
    assert_eq!(node.writes(), [] as [std::string::String; 0]);
    assert!(node.count("disconnect") >= 1);
}

#[test]
fn testDiscardFailureDuringQueueErrorDoesNotRetryPipeline() {
    let syntax_error = Response::Error(Error::new("ERR syntax error"));
    let node = failing_after_multi(with_retry(NoBackoff, 2), syntax_error, |node| {
        Err(connection_exception(node, "Connection lost on DISCARD"))
    });
    let error = execute_set(&node).unwrap_err();
    assert_eq!(
        (ExceptionClass::Server, "ERR syntax error"),
        (error.class, &*error.message)
    );
    assert_eq!(vec!["MULTI", "DISCARD"], node.commands("executeCommand"));
    assert_eq!(1, node.writes().len());
    assert!(node.count("disconnect") >= 1);
}

/// `testReplicationExecutesPipelineWithCRLFValues`: the same in the tests
/// of the three pipelines.
#[test]
fn testReplicationExecutesPipelineWithCRLFValues() {
    let Some((_lock, parameters)) = node_parameters(&[("role", "master".into())]) else {
        return;
    };
    let servers = list(vec![Value::Array(parameters.to_array().clone())]);
    let options = Value::Array(assoc(&[("replication", "predis".into())]));
    let client = Client::new(&servers, &options).unwrap();
    let results = client.pipeline_with(None, |pipe| {
        pipe.call("set", vals!["foo", "bar\r\nbaz"])?;
        pipe.call("get", vals!["foo"]).map(|_| ())
    });
    let expected = vec![status("OK"), Response::Value("bar\r\nbaz".into())];
    assert_eq!(expected, results.unwrap());
}
