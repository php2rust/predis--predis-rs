//! Port of tests/Predis/Pipeline/PipelineTest.php.
//!
//! Upstream: predis/predis tests/Predis/Pipeline/PipelineTest.php

use std::ptr;

use php2rs_compatibility_tools::value::{PhpArray, PhpObject, Value};
use php2rs_predis_predis::pipeline::Pipeline;
use php2rs_predis_predis::response::Error;
use php2rs_predis_predis::{Client, Command, Exception, ExceptionClass, Options, Response, Status};

use crate::fake_connection::{FakeAggregate, FakeNode, Kind};
use crate::support::{assoc, client, client_with, reply, vals};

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
    assert_eq!(0, node.count("writeRequest"));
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
    assert_eq!(0, node.count("writeRequest"));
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
    assert_eq!(0, node.count("writeRequest"));
    assert_eq!(0, node.count("readResponse"));
}

#[test]
fn testExecuteWithEmptyBuffer() {
    let node = FakeNode::new();
    let client = client_of(&node, &[]);
    let mut pipeline = Pipeline::new(&client);
    assert_eq!(Vec::<Response>::new(), pipeline.execute().unwrap());
    assert_eq!(0, node.count("writeRequest"));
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
    assert_eq!(3, node.count("writeRequest"));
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
    assert_eq!(4, node.count("writeRequest"));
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
    assert_eq!(3, replication.node().count("writeRequest"));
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
    assert_eq!(4, node.count("writeRequest"));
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
    assert_eq!(0, node.count("writeRequest"));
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
