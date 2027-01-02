//! Port of the tests of the push consumer. The tests of the two abstract
//! classes of upstream, which the port does not have, are here for the
//! push consumer and its loop.
//!
//! Upstream: predis/predis tests/Predis/Consumer/AbstractConsumerTest.php tests/Predis/Consumer/AbstractDispatcherLoopTest.php tests/Predis/Consumer/Push/ConsumerTest.php

use std::cell::RefCell;
use std::ptr;

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::consumer::push::{Consumer, DispatcherLoop, PushResponse};
use php2rs_predis_predis::{Client, Options, Response};
use rstest::{fixture, rstest};

use crate::fake_connection::FakeNode;
use crate::mock_connection::Shared;
use crate::support::vals;

/// A connection, whose `disconnect()` is counted, and its client.
#[fixture]
fn server() -> (Shared<FakeNode>, Client) {
    let node = FakeNode::new();
    let client = Client::from_connection(node.connection(), Options::default());
    (node, client)
}

/// A notification with these parts.
fn push(parts: Vec<Value>) -> Response {
    Response::Value(Value::new_object(PushResponse::new(PhpArray::list(parts))))
}

#[rstest]
fn testStopWithConnectionDrop(server: (Shared<FakeNode>, Client)) {
    let (node, client) = server;
    assert!(Consumer::new(&client, None).unwrap().stop(true));
    assert_eq!(1, node.count("disconnect"));
}

#[rstest]
fn testStopWithoutConnectionDrop(server: (Shared<FakeNode>, Client)) {
    let (node, client) = server;
    assert!(Consumer::new(&client, None).unwrap().stop(false));
    assert_eq!(0, node.count("disconnect"));
}

#[rstest]
fn testGetClient(server: (Shared<FakeNode>, Client)) {
    let (_, client) = server;
    let consumer = Consumer::new(&client, None).unwrap();
    assert!(ptr::eq(&raw const client, consumer.client()));
}

#[rstest]
fn testCurrentReturnsCurrentPayload(server: (Shared<FakeNode>, Client)) {
    let (node, client) = server;
    node.on_read_replies(vec![push(vals!["type", "payload"])]);
    let consumer = Consumer::new(&client, None).unwrap();
    let current = consumer.current().unwrap().unwrap();
    assert_eq!(PhpArray::list(vals!["payload"]), current.payload());
}

#[rstest]
fn testValidReturnConsumerState(server: (Shared<FakeNode>, Client)) {
    let (_, client) = server;
    let mut consumer = Consumer::new(&client, None).unwrap();
    assert!(consumer.valid());
    consumer.stop(false);
    assert!(!consumer.valid());
}

#[rstest]
fn testKeyReturnsCurrentPosition(server: (Shared<FakeNode>, Client)) {
    let (_, client) = server;
    let mut consumer = Consumer::new(&client, None).unwrap();
    assert_eq!(0, consumer.key());
    consumer.advance();
    assert_eq!(1, consumer.key());
}

#[rstest]
fn testNextIncrementPositionOnValidState(server: (Shared<FakeNode>, Client)) {
    let (_, client) = server;
    let mut consumer = Consumer::new(&client, None).unwrap();
    assert_eq!(0, consumer.key());
    consumer.advance();
    assert_eq!(1, consumer.key());
    consumer.stop(false);
    consumer.advance();
    assert_eq!(1, consumer.key());
}

#[rstest]
#[case::with_push_response(push(vals!["messageType", "payload"]), true)]
#[case::with_another_response(Response::Value("string".into()), false)]
fn testCurrentReturnsResponseFromServer(
    server: (Shared<FakeNode>, Client),
    #[case] reply: Response,
    #[case] is_push: bool,
) {
    let (node, client) = server;
    node.on_read_replies(vec![reply]);
    let current = Consumer::new(&client, None).unwrap().current().unwrap();
    let kind = current.map(|response| response.data_type().unwrap());
    assert_eq!(is_push.then(|| "messageType".to_owned()), kind);
    assert_eq!(1, node.count("read"));
}

#[rstest]
fn testConstructCallsGivenCallbackOnObjectInstantiation(server: (Shared<FakeNode>, Client)) {
    let (node, client) = server;
    let mut callback = |client: &Client| {
        client.disconnect();
        Ok(())
    };
    Consumer::new(&client, Some(&mut callback)).unwrap();
    assert_eq!(1, node.count("disconnect"));
}

#[rstest]
fn testGetConsumer(server: (Shared<FakeNode>, Client)) {
    let (_, client) = server;
    let mut dispatcher = DispatcherLoop::new(Consumer::new(&client, None).unwrap());
    assert!(ptr::eq(&raw const client, dispatcher.consumer().client()));
}

/// Runs the loop over two notifications with the callbacks that `attach`
/// gives it: what they were called with. Each callback writes its name.
fn run(
    (node, client): &(Shared<FakeNode>, Client),
    attach: impl for<'a> FnOnce(&mut DispatcherLoop<'a, Client>, &'a RefCell<Vec<Value>>),
) -> Vec<Value> {
    node.on_read_replies(vec![
        push(vals!["type", "one"]),
        push(vals!["other", "two"]),
        push(vals!["stop", ""]),
    ]);
    let called = RefCell::new(Vec::new());
    let mut dispatcher = DispatcherLoop::new(Consumer::new(client, None).unwrap());
    attach(&mut dispatcher, &called);
    dispatcher.attach_callback(
        "stop",
        Box::new(|_, dispatcher| {
            dispatcher.stop();
            Ok(())
        }),
    );
    dispatcher.run().unwrap();
    assert!(!dispatcher.consumer().valid());
    drop(dispatcher);
    called.into_inner()
}

#[rstest]
fn testSetDefaultCallback(server: (Shared<FakeNode>, Client)) {
    let called = run(&server, |dispatcher, called| {
        dispatcher.set_default_callback(Some(Box::new(|payload, _| {
            called.borrow_mut().extend(payload.values().cloned());
            Ok(())
        })));
    });
    assert_eq!(vals!["one", "two"], called);
}

#[rstest]
fn testAttachCallback(server: (Shared<FakeNode>, Client)) {
    let called = run(&server, |dispatcher, called| {
        dispatcher.attach_callback(
            "type",
            Box::new(|payload, _| {
                called.borrow_mut().extend(payload.values().cloned());
                Ok(())
            }),
        );
    });
    assert_eq!(vals!["one"], called);
}

#[rstest]
fn testDetachCallback(server: (Shared<FakeNode>, Client)) {
    let called = run(&server, |dispatcher, called| {
        dispatcher.attach_callback(
            "type",
            Box::new(|payload, _| {
                called.borrow_mut().extend(payload.values().cloned());
                Ok(())
            }),
        );
        dispatcher.detach_callback("type");
    });
    assert_eq!(Vec::<Value>::new(), called);
}

#[rstest]
fn testStop(server: (Shared<FakeNode>, Client)) {
    let (_, client) = server;
    let mut dispatcher = DispatcherLoop::new(Consumer::new(&client, None).unwrap());
    dispatcher.stop();
    assert!(!dispatcher.consumer().valid());
}
