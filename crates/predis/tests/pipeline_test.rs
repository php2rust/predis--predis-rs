//! Port of tests/Predis/Pipeline/PipelineTest.php.
//!
//! Upstream: predis/predis tests/Predis/Pipeline/PipelineTest.php

use std::ptr;

use php2rs_compatibility_tools::value::{PhpArray, PhpObject, Value};
use php2rs_predis_predis::connection::cluster::RedisCluster;
use php2rs_predis_predis::connection::replication::MasterSlaveReplication;
use php2rs_predis_predis::connection::{
    AggregateConnection as _, Factory, NodeConnection as _, StreamConnection,
};
use php2rs_predis_predis::pipeline::Pipeline;
use php2rs_predis_predis::replication::ReplicationStrategy;
use php2rs_predis_predis::response::Error;
use php2rs_predis_predis::retry::{ExponentialBackoff, NoBackoff, Retry};
use php2rs_predis_predis::{
    Client, Command, Connection as _, Exception, ExceptionClass, Options, Parameters, Response,
    SharedNode, Status,
};
use rstest::rstest;

use crate::atomic_test::{PING, pings, three_retries, with_retry};
use crate::fake_connection::{FakeAggregate, FakeNode, Kind};
use crate::mock_connection::Shared;
use crate::mock_stream::{MockStream, MockStreamFactory, runtime};
use crate::support::{assoc, client, client_with, cluster_client, reply, vals};

/// `getMockBuilder(ResponseInterface::class)->getMock()`.
#[derive(Debug)]
pub struct ResponseObject;

impl PhpObject for ResponseObject {
    fn class(&self) -> &'static str {
        "Mock_ResponseInterface"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn instance_of(&self, class: &str) -> bool {
        class.eq_ignore_ascii_case("Predis\\Response\\ResponseInterface")
    }
}

/// `new Client($connection, $options)`.
pub fn client_of(node: &FakeNode, options: &[(&str, Value)]) -> Client {
    Client::from_connection(node.connection(), Options::new(&assoc(options)))
}

/// `getReadCallback()`: the reply of an `ECHO` is its argument.
pub fn read_echo(command: &Command) -> Result<Response, Exception> {
    if command.id() != "ECHO" {
        return Err(Exception::new(
            ExceptionClass::InvalidArgument,
            format!("Expected ECHO, got {}", command.id()),
        ));
    }
    Ok(Response::Value(
        command.argument(0).cloned().unwrap_or_default(),
    ))
}

/// The `ECHO` of each of these, as they are sent.
fn echoes(arguments: &[&str]) -> String {
    let echoes = arguments.iter().map(|argument| {
        let length = argument.len();
        format!("*2\r\n$4\r\nECHO\r\n${length}\r\n{argument}\r\n")
    });
    echoes.collect()
}

fn strings(values: &[&str]) -> Vec<Response> {
    values
        .iter()
        .map(|value| Response::Value(Value::from(*value)))
        .collect()
}

#[test]
fn testConstructor() {
    let client = Client::new(&Value::Null, &Value::Null).unwrap();
    let pipeline = Pipeline::new(&client);
    assert!(ptr::eq(&raw const client, pipeline.client()));
}

#[test]
fn testCallDoesNotSendCommandsWithoutExecute() {
    let node = FakeNode::new();
    let client = client_of(&node, &[]);
    let mut pipeline = Pipeline::new(&client);
    pipeline.call("echo", vals!["one"]).unwrap();
    pipeline.call("echo", vals!["two"]).unwrap();
    pipeline.call("echo", vals!["three"]).unwrap();
    assert_eq!(0, node.count("write"));
    assert_eq!(0, node.count("readResponse"));
}

#[test]
fn testCallReturnsPipelineForFluentInterface() {
    let node = FakeNode::new();
    let client = client_of(&node, &[]);
    let mut pipeline = Pipeline::new(&client);
    let address: *const Pipeline<'_, Client> = &raw const pipeline;
    assert!(ptr::eq(
        address,
        pipeline.call("echo", vals!["one"]).unwrap()
    ));
    let fluent = pipeline.call("echo", vals!["one"]).unwrap();
    let fluent = fluent.call("echo", vals!["two"]).unwrap();
    assert!(ptr::eq(
        address,
        fluent.call("echo", vals!["three"]).unwrap()
    ));
    assert_eq!(0, node.count("write"));
    assert_eq!(0, node.count("readResponse"));
}

#[test]
fn testDoesNotParseComplexResponseObjects() {
    let node = FakeNode::new();
    node.on_read_response(|_| Ok(Response::Value(Value::new_object(ResponseObject))));
    let client = client_of(&node, &[]);
    let mut pipeline = Pipeline::new(&client);
    pipeline.call("ping", Vec::new()).unwrap();
    let responses = pipeline.execute().unwrap();
    assert_eq!(1, responses.len());
    let Response::Value(Value::Object(object)) = &responses[0] else {
        panic!("{responses:?}");
    };
    assert!(object.downcast_ref::<ResponseObject>().is_some());
    assert_eq!(1, node.count("readResponse"));
}

#[test]
fn testThrowsServerExceptionOnResponseErrorByDefault() {
    let node = FakeNode::new();
    node.on_read_response(|_| Ok(Response::Error(Error::new("ERR Test error"))));
    let client = client_of(&node, &[]);
    let mut pipeline = Pipeline::new(&client);
    pipeline.call("ping", Vec::new()).unwrap();
    pipeline.call("ping", Vec::new()).unwrap();
    let error = pipeline.execute().unwrap_err();
    assert_eq!(ExceptionClass::Server, error.class);
    assert_eq!("ERR Test error", error.message);
    assert_eq!(1, node.count("readResponse"));
}

#[test]
fn testReturnsResponseErrorWithClientExceptionsSetToFalse() {
    let node = FakeNode::new();
    let error = Response::Error(Error::new("ERR Test error"));
    let replies = error.clone();
    node.on_read_response(move |_| Ok(replies.clone()));
    let client = client_of(&node, &[("exceptions", Value::Bool(false))]);
    let mut pipeline = Pipeline::new(&client);
    pipeline.call("ping", Vec::new()).unwrap();
    pipeline.call("ping", Vec::new()).unwrap();
    assert_eq!(vec![error.clone(), error], pipeline.execute().unwrap());
    assert_eq!(2, node.count("readResponse"));
}

#[test]
fn testExecuteReturnsPipelineForFluentInterface() {
    let node = FakeNode::new();
    let client = client_of(&node, &[]);
    let command = client.create_command("echo", vals!["one"]).unwrap();
    let mut pipeline = Pipeline::new(&client);
    let address: *const Pipeline<'_, Client> = &raw const pipeline;
    assert!(ptr::eq(address, pipeline.execute_command(command)));
}

#[test]
fn testExecuteCommandDoesNotSendCommandsWithoutExecute() {
    let node = FakeNode::new();
    let client = client_of(&node, &[]);
    let mut pipeline = Pipeline::new(&client);
    for argument in ["one", "two", "three"] {
        let command = client.create_command("echo", vals![argument]).unwrap();
        pipeline.execute_command(command);
    }
    assert_eq!(0, node.count("write"));
    assert_eq!(0, node.count("readResponse"));
}

#[test]
fn testExecuteWithEmptyBuffer() {
    let node = FakeNode::new();
    let client = client_of(&node, &[]);
    let mut pipeline = Pipeline::new(&client);
    assert_eq!(Vec::<Response>::new(), pipeline.execute().unwrap());
    assert_eq!(0, node.count("write"));
    assert_eq!(0, node.count("readResponse"));
}

#[test]
fn testExecuteWithFilledBuffer() {
    let node = FakeNode::new();
    node.on_read_response(read_echo);
    let client = client_of(&node, &[]);
    let mut pipeline = Pipeline::new(&client);
    pipeline.call("echo", vals!["one"]).unwrap();
    pipeline.call("echo", vals!["two"]).unwrap();
    pipeline.call("echo", vals!["three"]).unwrap();
    pipeline.flush_pipeline(true).unwrap();
    assert_eq!(
        strings(&["one", "two", "three"]),
        pipeline.execute().unwrap()
    );
    assert_eq!(vec![echoes(&["one", "two", "three"])], node.writes());
    assert_eq!(3, node.count("readResponse"));
}

#[test]
fn testFlushWithFalseArgumentDiscardsBuffer() {
    let client = Client::new(&Value::Null, &Value::Null).unwrap();
    let mut pipeline = Pipeline::new(&client);
    pipeline.call("echo", vals!["one"]).unwrap();
    pipeline.call("echo", vals!["two"]).unwrap();
    pipeline.call("echo", vals!["three"]).unwrap();
    pipeline.flush_pipeline(false).unwrap();
    assert_eq!(Vec::<Response>::new(), pipeline.execute().unwrap());
}

#[test]
fn testFlushHandlesPartialBuffers() {
    let node = FakeNode::new();
    node.on_read_response(read_echo);
    let client = client_of(&node, &[]);
    let mut pipeline = Pipeline::new(&client);
    pipeline.call("echo", vals!["one"]).unwrap();
    pipeline.call("echo", vals!["two"]).unwrap();
    pipeline.flush_pipeline(true).unwrap();
    pipeline.call("echo", vals!["three"]).unwrap();
    pipeline.call("echo", vals!["four"]).unwrap();
    assert_eq!(
        strings(&["one", "two", "three", "four"]),
        pipeline.execute().unwrap()
    );
    let expected = vec![echoes(&["one", "two"]), echoes(&["three", "four"])];
    assert_eq!(expected, node.writes());
    assert_eq!(4, node.count("readResponse"));
}

#[test]
fn testSwitchesToMasterWithReplicationConnection() {
    let replication = FakeAggregate::new(Kind::Replication);
    let pong = Response::Status(Status::new("PONG"));
    let replies = pong.clone();
    replication
        .node()
        .on_read_response(move |_| Ok(replies.clone()));
    let client = Client::from_connection(replication.connection(), Options::default());
    let mut pipeline = Pipeline::new(&client);
    for _ in 0..3 {
        pipeline.call("ping", Vec::new()).unwrap();
    }
    assert_eq!(
        vec![pong.clone(), pong.clone(), pong],
        pipeline.execute().unwrap()
    );
    assert_eq!(1, replication.switches());
    assert_eq!(vec![PING; 3], replication.node().writes());
    assert_eq!(6, replication.routes());
    assert_eq!(3, replication.node().count("readResponse"));
}

#[test]
fn testExecuteAcceptsCallableArgument() {
    let client = Client::new(&Value::Null, &Value::Null).unwrap();
    let mut pipeline = Pipeline::new(&client);
    let address: *const Pipeline<'_, Client> = &raw const pipeline;
    pipeline
        .execute_with(|pipe| {
            assert!(ptr::eq(address, pipe));
            pipe.flush_pipeline(false)?;
            Ok(())
        })
        .unwrap();
}

#[test]
fn testExecuteInsideCallableArgumentThrowsException() {
    let client = Client::new(&Value::Null, &Value::Null).unwrap();
    let mut pipeline = Pipeline::new(&client);
    let error = pipeline
        .execute_with(|pipe| pipe.execute().map(|_| ()))
        .unwrap_err();
    assert_eq!(ExceptionClass::Client, error.class);
}

#[test]
fn testExecuteWithCallableArgumentRunsPipelineInCallable() {
    let node = FakeNode::new();
    node.on_read_response(read_echo);
    let client = client_of(&node, &[]);
    let mut pipeline = Pipeline::new(&client);
    let responses = pipeline
        .execute_with(|pipe| {
            for argument in ["one", "two", "three", "four"] {
                pipe.call("echo", vals![argument])?;
            }
            Ok(())
        })
        .unwrap();
    assert_eq!(strings(&["one", "two", "three", "four"]), responses);
    assert_eq!(
        vec![echoes(&["one", "two", "three", "four"])],
        node.writes()
    );
    assert_eq!(4, node.count("readResponse"));
}

#[test]
fn testExecuteWithCallableArgumentHandlesExceptions() {
    let node = FakeNode::new();
    let client = client_of(&node, &[]);
    let mut pipeline = Pipeline::new(&client);
    let result = pipeline.execute_with(|pipe| {
        pipe.call("echo", vals!["one"])?;
        pipe.call("echo", vals!["two"])?;
        Err(Exception::new(ExceptionClass::Client, "TEST"))
    });
    let error = result.unwrap_err();
    assert_eq!(ExceptionClass::Client, error.class);
    assert_eq!("TEST", error.message);
    assert_eq!(0, node.count("write"));
    assert_eq!(0, node.count("readResponse"));
}

#[test]
fn testIntegrationWithFluentInterface() {
    let Some((_lock, client)) = client() else {
        return;
    };
    let mut pipeline = client.create_pipeline(None).unwrap();
    let results = pipeline
        .call("echo", vals!["one"])
        .unwrap()
        .call("echo", vals!["two"])
        .unwrap()
        .call("echo", vals!["three"])
        .unwrap()
        .execute()
        .unwrap();
    assert_eq!(strings(&["one", "two", "three"]), results);
}

#[test]
fn testIntegrationWithCallableBlock() {
    let Some((_lock, client)) = client() else {
        return;
    };
    let results = client
        .pipeline_with(None, |pipe| {
            pipe.call("set", vals!["foo", "bar"])?;
            pipe.call("get", vals!["foo"])?;
            Ok(())
        })
        .unwrap();
    let results: Vec<_> = results.iter().map(Response::to_value).collect();
    assert_eq!(vals!["OK", "bar"], results);
    assert_eq!(Value::Int(1), reply(client.call("exists", vals!["foo"])));
}

#[test]
fn testOutOfBandMessagesInsidePipeline() {
    let Some((_lock, client)) = client() else {
        return;
    };
    let mut oob = None;
    let results = client
        .pipeline_with(None, |pipe| {
            pipe.call("set", vals!["foo", "bar"])?;
            oob = Some(pipe.client().call("echo", vals!["oob message"])?);
            pipe.call("get", vals!["foo"])?;
            Ok(())
        })
        .unwrap();
    let results: Vec<_> = results.iter().map(Response::to_value).collect();
    assert_eq!(vals!["OK", "bar"], results);
    assert_eq!(Some(Response::Value(Value::from("oob message"))), oob);
    assert_eq!(Value::Int(1), reply(client.call("exists", vals!["foo"])));
}

#[test]
fn testIntegrationWithClientExceptionInCallableBlock() {
    let Some((_lock, client)) = client() else {
        return;
    };
    let error = client
        .pipeline_with(None, |pipe| {
            pipe.call("set", vals!["foo", "bar"])?;
            Err(Exception::new(ExceptionClass::Client, "TEST"))
        })
        .unwrap_err();
    assert_eq!(ExceptionClass::Client, error.class);
    assert_eq!("TEST", error.message);
    assert_eq!(Value::Int(0), reply(client.call("exists", vals!["foo"])));
}

#[test]
fn testIntegrationWithServerExceptionInCallableBlock() {
    let Some((_lock, client)) = client() else {
        return;
    };
    let error = client
        .pipeline_with(None, |pipe| {
            pipe.call("set", vals!["foo", "bar"])?;
            // LPUSH on a string key fails, but won't stop the pipeline to
            // send the commands.
            pipe.call("lpush", vals!["foo", "bar"])?;
            pipe.call("set", vals!["hoge", "piyo"])?;
            Ok(())
        })
        .unwrap_err();
    assert_eq!(ExceptionClass::Server, error.class);
    assert_eq!(Value::Int(1), reply(client.call("exists", vals!["foo"])));
    assert_eq!(Value::Int(1), reply(client.call("exists", vals!["hoge"])));
}

#[test]
fn testIntegrationWithServerErrorInCallableBlock() {
    let Some((_lock, client)) = client_with(&[], &[("exceptions", Value::Bool(false))]) else {
        return;
    };
    let results = client
        .pipeline_with(None, |pipe| {
            pipe.call("set", vals!["foo", "bar"])?;
            // LPUSH on a string key fails.
            pipe.call("lpush", vals!["foo", "bar"])?;
            pipe.call("get", vals!["foo"])?;
            Ok(())
        })
        .unwrap();
    assert_eq!(Value::from("OK"), results[0].to_value());
    assert!(matches!(results[1], Response::Error(_)), "{results:?}");
    assert_eq!(Response::Value(Value::from("bar")), results[2]);
}

#[test]
fn testIntegrationWithFluentInterfaceResp3() {
    let Some((_lock, client)) = client_with(&[("protocol", 3_i64.into())], &[]) else {
        return;
    };
    let mut pipeline = client.create_pipeline(None).unwrap();
    for argument in ["one", "two", "three"] {
        pipeline.call("echo", vals![argument]).unwrap();
    }
    assert_eq!(
        strings(&["one", "two", "three"]),
        pipeline.execute().unwrap()
    );
}

fn status(payload: &str) -> Response {
    Response::Status(Status::new(payload))
}

/// Three times `SET key value`.
fn three_sets(pipeline: &mut Pipeline<'_, Client>) -> Result<(), Exception> {
    for _ in 0..3 {
        pipeline.call("set", vals!["key", "value"])?;
    }
    Ok(())
}

/// A stream whose first three `write()` throw `exception`, and that
/// answers three times `reply`.
fn failing_stream(exception: &Exception, writes: usize, reply: &str) -> Shared<MockStream> {
    let failures = vec![Err(exception.clone()); 3].into_iter();
    let results = failures.chain(vec![Ok(1000); writes]).collect();
    Shared::new(MockStream::of(&[reply; 3]).writing(results))
}

/// The connection of a stream that is opened four times.
fn reopened(parameters: Parameters, stream: &Shared<MockStream>) -> SharedNode {
    let factory = MockStreamFactory::of(&[stream; 4]);
    StreamConnection::with_factory(parameters, Some(factory)).unwrap()
}

#[test]
fn testRetryStandalonePipelineOnRetryableErrors() {
    let stream = failing_stream(&runtime("", 2), 1, "+PONG\r\n");
    let connection = reopened(three_retries(), &stream);
    let client = Client::from_connection(connection, Options::default());
    let responses = Pipeline::new(&client).execute_with(|pipe| {
        pings(pipe, 3);
        Ok(())
    });
    assert_eq!(vec![status("PONG"); 3], responses.unwrap());
    assert_eq!(4, stream.calls("write").len());
    assert!(stream.calls("close").len() >= 3);
    assert!(stream.is_read());
}

fn redis_cluster(parameters: Parameters) -> Shared<RedisCluster> {
    let factory = Shared::new(Factory::new());
    Shared::new(RedisCluster::new(factory, parameters, None, None))
}

#[test]
fn testRetryClusterPipelineOnRetryableErrors() {
    let stream = failing_stream(&runtime("", 2), 3, "+OK\r\n");
    let cluster = redis_cluster(three_retries());
    cluster.add(reopened(three_retries(), &stream));
    let client = Client::from_connection(cluster, Options::default());
    let responses = Pipeline::new(&client).execute_with(three_sets);
    assert_eq!(vec![status("OK"); 3], responses.unwrap());
    assert_eq!(6, stream.calls("write").len());
    assert!(stream.calls("close").len() >= 3);
    assert!(stream.is_read());
}

#[test]
fn testRetryReplicationPipelineOnRetryableErrors() {
    let stream = failing_stream(&runtime("", 2), 3, "+OK\r\n");
    let retry = Retry::new(ExponentialBackoff::new(1000, 10_000, false), 3);
    let parameters = assoc(&[
        ("retry", Value::new_object(retry)),
        ("role", "master".into()),
    ]);
    let replication = MasterSlaveReplication::new(ReplicationStrategy::new());
    replication.add(reopened(Parameters::new(&parameters), &stream));
    let client = Client::from_connection(Shared::new(replication), Options::default());
    let responses = Pipeline::new(&client).execute_with(three_sets);
    assert_eq!(vec![status("OK"); 3], responses.unwrap());
    assert_eq!(6, stream.calls("write").len());
    assert!(stream.calls("close").len() >= 3);
    assert!(stream.is_read());
}

/// The server that `askSlotMap()` asks.
fn slots_server() -> (Shared<RedisCluster>, Shared<FakeNode>) {
    let node = FakeNode::new();
    let cluster = redis_cluster(Parameters::default());
    cluster.add(node.shared().unwrap());
    (cluster, node)
}

#[rstest]
#[case::testExecutePipelineInvokesOnAggregateConnectionFailCallbackOnConnectionException(
    ExceptionClass::Connection,
    3
)]
#[case::testExecutePipelineInvokesOnAggregateConnectionFailCallbackOnTimeoutException(
    ExceptionClass::Timeout,
    0
)]
fn handles_the_failure_of_an_aggregate(#[case] class: ExceptionClass, #[case] removals: usize) {
    let stream = Shared::new(MockStream::of(&["+OK\r\n"; 3]));
    let connection = reopened(three_retries(), &stream);
    let exception = Exception::communication(class, &*connection, "Connection failed", 0);
    let failures = vec![Err(exception); 3].into_iter();
    stream.script_writes(failures.chain(vec![Ok(1000); 3]).collect());
    let (slots, slots_node) = slots_server();
    slots.use_cluster_slots(false);
    let node = Shared::clone(&connection);
    let cluster =
        FakeAggregate::redis_cluster(three_retries(), slots, move |_| Ok(Shared::clone(&node)));
    // `disconnect()` of a cluster is the one of its nodes.
    let node = Shared::clone(&connection);
    cluster.node().on_disconnect(move || node.disconnect());
    let client = Client::from_connection(cluster.connection(), Options::default());
    let responses = Pipeline::new(&client).execute_with(three_sets);
    assert_eq!(vec![status("OK"); 3], responses.unwrap());
    assert_eq!(removals, cluster.removals());
    assert_eq!(0, slots_node.count("executeCommand"));
    assert_eq!(6, stream.calls("write").len());
    assert!(stream.calls("close").len() >= 3);
    assert!(stream.is_read());
}

#[rstest]
#[case::connection_exception(ExceptionClass::Connection, true)]
#[case::timeout_exception(ExceptionClass::Timeout, false)]
#[case::stream_init_exception(ExceptionClass::StreamInit, true)]
fn testRetryDisconnectsClusterNodesBeforeRetrying(
    #[case] class: ExceptionClass,
    #[case] asks_slots: bool,
) {
    let node_with = |port: i64, factory| {
        let parameters = Parameters::new(&assoc(&[("port", port.into())]));
        StreamConnection::with_factory(parameters, Some(factory)).unwrap()
    };
    let first = Shared::new(MockStream::default());
    let fresh = Shared::new(MockStream::of(&["+OK1\r\n"]));
    let node1 = node_with(7001, MockStreamFactory::of(&[&first, &fresh]));
    let stream2 = Shared::new(MockStream::of(&["+OK2\r\n"]));
    let node2 = if class == ExceptionClass::StreamInit {
        let refused = Exception::new(class, "Connection refused");
        node_with(
            7002,
            MockStreamFactory::giving(vec![Err(refused), Ok(&stream2)]),
        )
    } else {
        let node2 = node_with(7002, MockStreamFactory::of(&[&stream2, &stream2]));
        let failure = Exception::communication(class, &*node2, "Connection failed", 0);
        stream2.script_writes(vec![Err(failure)]);
        node2
    };

    // `disconnect()` of a cluster is the one of its nodes.
    let nodes = [
        Shared::clone(&node1) as SharedNode,
        Shared::clone(&node2) as SharedNode,
    ];
    let (slots, slots_node) = slots_server();
    let cluster = FakeAggregate::redis_cluster(with_retry(NoBackoff, 1), slots, move |command| {
        let is_first = command.argument(0).unwrap().identical(&"key1".into());
        Ok(Shared::clone(&nodes[usize::from(!is_first)]))
    });
    cluster.node().on_disconnect(move || {
        node1.disconnect();
        node2.disconnect();
    });
    let client = Client::from_connection(cluster.connection(), Options::default());
    let responses = Pipeline::new(&client).execute_with(|pipe| {
        pipe.call("set", vals!["key1", "v1"])?;
        pipe.call("set", vals!["key2", "v2"]).map(|_| ())
    });
    assert_eq!(strings(&["OK1", "OK2"]), responses.unwrap());
    assert_eq!(1, first.calls("write").len());
    assert_eq!(1, first.calls("close").len());
    assert_eq!(1, fresh.calls("write").len());
    assert!(fresh.is_read());
    assert!(stream2.is_read());
    let writes = if class == ExceptionClass::StreamInit {
        1
    } else {
        2
    };
    assert_eq!(writes, stream2.calls("write").len());
    assert_eq!(usize::from(asks_slots), slots_node.count("executeCommand"));
}

/// Upstream's `disconnect()` of the replication is a mock: the connection
/// stays open.
#[test]
fn testRetryDisconnectsReplicationConnectionBeforeRetrying() {
    let node = FakeNode::new();
    let timeout = Exception::communication(ExceptionClass::Timeout, &*node, "", 0);
    node.on_send_failures(vec![timeout]);
    node.on_read_response(|_| Ok(status("OK")));
    let server = node.shared().unwrap();
    let parameters = with_retry(NoBackoff, 1);
    let replication = FakeAggregate::routing(Kind::Replication, parameters, move |_| {
        Ok(Shared::clone(&server))
    });
    let written = Shared::clone(&node);
    replication
        .node()
        .on_disconnect(move || assert_eq!(1, written.writes().len()));
    let client = Client::from_connection(replication.connection(), Options::default());
    let responses = Pipeline::new(&client).execute_with(|pipe| {
        pipe.call("set", vals!["key", "value"])?;
        pipe.call("set", vals!["key", "value"]).map(|_| ())
    });
    assert_eq!(vec![status("OK"); 2], responses.unwrap());
    assert_eq!(1, replication.node().count("disconnect"));
    assert_eq!(3, node.writes().len());
}

#[test]
fn testRetrySingleNodePipelineOnStreamInitException() {
    let stream = Shared::new(MockStream::of(&["+OK\r\n"]));
    let refused = Exception::new(ExceptionClass::StreamInit, "Connection refused");
    let factory = MockStreamFactory::giving(vec![Err(refused), Ok(&stream)]);
    let parameters = with_retry(NoBackoff, 1);
    let connection = StreamConnection::with_factory(parameters, Some(factory)).unwrap();
    let client = Client::from_connection(connection, Options::default());
    let responses = Pipeline::new(&client)
        .execute_with(|pipe| pipe.call("set", vals!["key", "value"]).map(|_| ()));
    assert_eq!(vec![status("OK")], responses.unwrap());
    assert_eq!(1, stream.calls("write").len());
    assert!(stream.is_read());
}

#[test]
fn testRetrySwitchesReplicationToMasterAfterRoleMismatch() {
    let node = FakeNode::new();
    node.on_read_response(|_| Ok(status("PONG")));
    let message = "Expected master but got slave";
    let role = Exception::communication(ExceptionClass::Role, &*node, message, 0);
    let server = node.shared().unwrap();
    let mut failures = vec![role].into_iter();
    let parameters = with_retry(NoBackoff, 1);
    let replication = FakeAggregate::routing(Kind::Replication, parameters, move |_| {
        failures
            .next()
            .map_or_else(|| Ok(Shared::clone(&server)), Err)
    });
    let client = Client::from_connection(replication.connection(), Options::default());
    let responses = Pipeline::new(&client).execute_with(|pipe| {
        pings(pipe, 1);
        Ok(())
    });
    assert_eq!(vec![status("PONG")], responses.unwrap());
    assert_eq!(2, replication.switches());
    assert_eq!(3, replication.routes());
}

#[test]
fn testDisconnectsReplicationAfterReadOnlyResponse() {
    let error = Error::new("READONLY You can't write against a read only replica.");
    let read_only = Response::Error(error);
    let replication = FakeAggregate::new(Kind::Replication);
    let replies = vec![read_only.clone()];
    replication.node().on_read_response_replies(replies);
    let options = Options::new(&assoc(&[("exceptions", false.into())]));
    let client = Client::from_connection(replication.connection(), options);
    let responses = Pipeline::new(&client)
        .execute_with(|pipe| pipe.call("set", vals!["key", "value"]).map(|_| ()));
    assert_eq!(vec![read_only], responses.unwrap());
    assert_eq!(1, replication.node().count("disconnect"));
}

#[test]
fn testClusterExecutePipeline() {
    let Some((_lock, client, _)) = cluster_client(&[]) else {
        return;
    };
    let results = client.pipeline_with(None, |pipe| {
        for (key, value) in [("foo", "bar"), ("bar", "foo"), ("baz", "baz")] {
            pipe.call("set", vals![key, value])?;
        }
        for key in ["foo", "bar", "baz"] {
            pipe.call("get", vals![key])?;
        }
        Ok(())
    });
    let mut expected = vec![status("OK"); 3];
    expected.extend(strings(&["bar", "foo", "baz"]));
    assert_eq!(expected, results.unwrap());
}

/// Each try increments the key, and waits for the list.
#[test]
fn testStandaloneRetryPipelineOnTimeoutException() {
    let retry = Retry::new(ExponentialBackoff::new(100, 1000, false), 3);
    let parameters = [
        ("retry", Value::new_object(retry)),
        ("read_write_timeout", 0.1.into()),
    ];
    let Some((_lock, client)) = client_with(&parameters, &[]) else {
        return;
    };
    let result = client.pipeline_with(None, |pipe| {
        pipe.call("incr", vals!["test_key"])?;
        pipe.call("blpop", vals!["foo", 3_i64]).map(|_| ())
    });
    assert_eq!(ExceptionClass::Timeout, result.unwrap_err().class);
    assert_eq!(
        Value::from("4"),
        reply(client.call("get", vals!["test_key"]))
    );
}

#[test]
fn testClusterRetryPipelineOnTimeoutException() {
    let retry = Retry::new(ExponentialBackoff::new(100, 1000, false), 3);
    let parameters = [
        ("retry", Value::new_object(retry)),
        ("read_write_timeout", 0.1.into()),
    ];
    let Some((_lock, client, _)) = cluster_client(&parameters) else {
        return;
    };
    let mut blocks = 0;
    let result = client.pipeline_with(None, |pipe| {
        blocks += 1;
        pipe.call("blpop", vals!["foo", 3_i64]).map(|_| ())
    });
    let error = result.unwrap_err();
    assert_eq!(ExceptionClass::Timeout, error.class, "{error}");
    assert_eq!(1, blocks);
}
