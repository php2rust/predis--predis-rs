//! Tests of `ConnectionErrorProof`, which upstream has no tests for.
//!
//! Upstream: none

use php2rs_compatibility_tools::value::Value;
use php2rs_predis_predis::command::Command;
use php2rs_predis_predis::pipeline::ConnectionErrorProof;
use php2rs_predis_predis::{Client, Exception, ExceptionClass, Options, Response};

use crate::fake_connection::{FakeAggregate, FakeNode, Kind};
use crate::mock_connection::Shared;
use crate::pipeline_test::{client_of, read_echo};
use crate::support::{assert_throws, vals};

const MESSAGE: &str = "Connection lost";

fn failure(node: &FakeNode, class: ExceptionClass) -> Exception {
    if class == ExceptionClass::Connection {
        Exception::communication(class, node, MESSAGE, 0)
    } else {
        Exception::new(class, MESSAGE)
    }
}

/// Reads two replies, then fails.
fn failing_node(class: ExceptionClass) -> Shared<FakeNode> {
    let node = FakeNode::new();
    let exception = failure(&node, class);
    let mut count = 0;
    node.on_read_response(move |command: &Command| {
        count += 1;
        if count > 2 {
            return Err(exception.clone());
        }
        read_echo(command)
    });
    node
}

fn messages(replies: Vec<Result<Response, Exception>>) -> Vec<Value> {
    replies
        .into_iter()
        .map(|reply| reply.map_or_else(|error| error.message.into(), |reply| reply.to_value()))
        .collect()
}

#[test]
fn gives_the_replies() {
    let node = FakeNode::new();
    node.on_read_response(read_echo);
    let client = client_of(&node, &[]);
    let mut pipeline = ConnectionErrorProof::new(&client);
    pipeline.call("echo", vals!["one"]).unwrap();
    let replies = pipeline.execute_with(|pipeline| pipeline.call("echo", vals!["two"]).map(|_| ()));
    assert_eq!(vals!["one", "two"], messages(replies.unwrap()));
    assert_eq!(0, pipeline.commands().count());
}

#[test]
fn gives_the_exception_for_each_command_when_writing_fails() {
    let node = FakeNode::new();
    let exception = failure(&node, ExceptionClass::Connection);
    node.on_write(move |_| Err(exception.clone()));
    let client = client_of(&node, &[]);
    let mut pipeline = ConnectionErrorProof::new(&client);
    for text in ["one", "two", "three"] {
        pipeline.call("echo", vals![text]).unwrap();
    }
    let replies = pipeline.execute().unwrap();
    assert_eq!(vals![MESSAGE, MESSAGE, MESSAGE], messages(replies));
    assert_eq!(1, node.count("writeRequest"));
    assert_eq!(0, node.count("readResponse"));
}

#[test]
fn gives_the_exception_for_the_replies_that_are_missing() {
    let node = failing_node(ExceptionClass::Connection);
    let client = client_of(&node, &[]);
    let mut pipeline = ConnectionErrorProof::new(&client);
    for text in ["one", "two", "three", "four"] {
        pipeline.call("echo", vals![text]).unwrap();
    }
    let replies = pipeline.execute().unwrap();
    assert_eq!(vals!["one", "two", MESSAGE, MESSAGE], messages(replies));
    assert_eq!(3, node.count("readResponse"));
}

#[test]
fn throws_other_exceptions() {
    let node = failing_node(ExceptionClass::Client);
    let client = client_of(&node, &[]);
    let mut pipeline = ConnectionErrorProof::new(&client);
    for text in ["one", "two", "three"] {
        pipeline.call("echo", vals![text]).unwrap();
    }
    assert_throws(pipeline.execute(), ExceptionClass::Client, MESSAGE);
}

#[test]
fn refuses_a_replication() {
    let aggregate = FakeAggregate::new(Kind::Replication);
    let client = Client::from_connection(aggregate.connection(), Options::default());
    let mut pipeline = ConnectionErrorProof::new(&client);
    pipeline.call("echo", vals!["one"]).unwrap();
    assert_throws(
        pipeline.execute(),
        ExceptionClass::NotSupported,
        "The connection class '",
    );
}
