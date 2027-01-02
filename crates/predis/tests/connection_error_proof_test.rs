//! Port of tests/Predis/Pipeline/ConnectionErrorProofTest.php, and tests of
//! this port.
//!
//! Upstream: predis/predis tests/Predis/Pipeline/ConnectionErrorProofTest.php

use php2rs_compatibility_tools::value::Value;
use php2rs_predis_predis::command::Command;
use php2rs_predis_predis::connection::NodeConnection as _;
use php2rs_predis_predis::pipeline::ConnectionErrorProof;
use php2rs_predis_predis::{Client, Exception, ExceptionClass, Options, Parameters, Response};
use rstest::rstest;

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

/// Reads `replies` replies, then fails.
fn failing_node(class: ExceptionClass, replies: usize) -> Shared<FakeNode> {
    let node = FakeNode::new();
    let exception = failure(&node, class);
    let mut count = 0;
    node.on_read_response(move |command: &Command| {
        count += 1;
        if count > replies {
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
fn testReturnsExceptionForEachCommandOnWriteFailureWithSingleConnection() {
    let node = FakeNode::new();
    let exception = failure(&node, ExceptionClass::Connection);
    node.on_send(move |_| Err(exception.clone()));
    let client = client_of(&node, &[]);
    let mut pipeline = ConnectionErrorProof::new(&client);
    for text in ["one", "two", "three"] {
        pipeline.call("echo", vals![text]).unwrap();
    }
    let replies = pipeline.execute().unwrap();
    assert_eq!(vals![MESSAGE, MESSAGE, MESSAGE], messages(replies));
    assert_eq!(1, node.count("write"));
    assert_eq!(0, node.count("readResponse"));
}

#[rstest]
#[case::single_command(1, 0)]
#[case::first_of_three(3, 0)]
#[case::second_of_three(3, 1)]
#[case::last_of_three(3, 2)]
#[case::fourth_of_five(5, 3)]
fn testReturnsExceptionForFailedAndRemainingCommandsOnReadFailureWithSingleConnection(
    #[case] size: usize,
    #[case] failing: usize,
) {
    let node = failing_node(ExceptionClass::Connection, failing);
    let client = client_of(&node, &[]);
    let mut pipeline = ConnectionErrorProof::new(&client);
    let values: Vec<_> = (0..size).map(|index| format!("value{index}")).collect();
    for value in &values {
        pipeline.call("echo", vec![value.as_str().into()]).unwrap();
    }
    let expected = values.iter().enumerate().map(|(index, value)| {
        let reply = if index < failing { value } else { MESSAGE };
        Value::from(reply)
    });
    assert_eq!(
        expected.collect::<Vec<_>>(),
        messages(pipeline.execute().unwrap())
    );
    assert_eq!(1, node.count("write"));
    assert_eq!(failing + 1, node.count("readResponse"));
}

/// The replies of `GET foo`, `GET bar`, `GET foo` and `GET bar` in a
/// cluster where the key `foo` is on the first node.
fn from_cluster(nodes: [&FakeNode; 2]) -> Vec<Value> {
    let servers = nodes.map(|node| node.shared().unwrap());
    let parameters = Parameters::default();
    let cluster = FakeAggregate::routing(Kind::Cluster, parameters, move |command| {
        let is_first = command.argument(0).unwrap().identical(&"foo".into());
        Ok(Shared::clone(&servers[usize::from(!is_first)]))
    });
    let client = Client::from_connection(cluster.connection(), Options::default());
    let mut pipeline = ConnectionErrorProof::new(&client);
    for key in ["foo", "bar", "foo", "bar"] {
        pipeline.call("get", vals![key]).unwrap();
    }
    let replies = messages(pipeline.execute().unwrap());
    assert_eq!([2, 2], nodes.map(|node| node.count("write")));
    replies
}

/// A node of a cluster whose first reply is a `ConnectionException`.
fn failing_cluster_node(message: &str) -> Shared<FakeNode> {
    let node = FakeNode::new();
    let exception = Exception::communication(ExceptionClass::Connection, &*node, message, 0);
    node.on_read_response(move |_| Err(exception.clone()));
    node
}

#[test]
fn testReturnsExceptionOfEachFailedConnectionWithClusterConnection() {
    let messages = ["Connection to node 1 failed", "Connection to node 2 failed"];
    let [first, second] = messages.map(failing_cluster_node);
    let [one, two] = messages;
    assert_eq!(vals![one, two, one, two], from_cluster([&first, &second]));
    let reads = [&first, &second].map(|node| node.count("readResponse"));
    assert_eq!([1, 1], reads);
}

#[test]
fn testReadsResponsesFromHealthyConnectionsWhenOneFailsWithClusterConnection() {
    let message = "Connection to node 1 failed";
    let first = failing_cluster_node(message);
    let second = FakeNode::new();
    let replies = vals!["value1", "value2"].into_iter().map(Response::Value);
    second.on_read_response_replies(replies.collect());
    let replies = from_cluster([&first, &second]);
    assert_eq!(vals![message, "value1", message, "value2"], replies);
    let reads = [&first, &second].map(|node| node.count("readResponse"));
    assert_eq!([1, 2], reads);
}

#[test]
fn throws_other_exceptions() {
    let node = failing_node(ExceptionClass::Client, 2);
    let client = client_of(&node, &[]);
    let mut pipeline = ConnectionErrorProof::new(&client);
    for text in ["one", "two", "three"] {
        pipeline.call("echo", vals![text]).unwrap();
    }
    assert_throws(pipeline.execute(), ExceptionClass::Client, MESSAGE);
}

#[test]
fn testThrowsExceptionOnUnsupportedConnection() {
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
