//! Port of tests/Predis/Consumer/PubSub/ConsumerTest.php. Upstream's partial mocks
//! of `Predis\Client` (`createCommand`, `executeCommand`, `disconnect`)
//! are checked on the mock connection below the client: the client sends
//! each of those calls to it.
//!
//! Upstream: predis/predis tests/Predis/Consumer/PubSub/ConsumerTest.php

use std::time::Duration;
use std::{ptr, thread};

use php2rs_compatibility_tools::value::{Value, ops};
use php2rs_predis_predis::command::factory::SharedFactory;
use php2rs_predis_predis::consumer::pub_sub::{Consumer, SubscriptionContext};
use php2rs_predis_predis::options::OptionValue;
use php2rs_predis_predis::{Client, ExceptionClass, Options, Response, SharedConnection};
use rstest::rstest;

use crate::fake_connection::{FakeAggregate, FakeNode, Kind};
use crate::mock_connection::Shared;
use crate::recording::{array, member};
use crate::scan_client::NoCommands;
use crate::support::{another_client, assoc, client_with, has_version, list, reply, vals};

fn client_of(node: &FakeNode) -> Client {
    Client::from_connection(node.connection(), Options::default())
}

/// A consumer subscribed to `channel:foo` over a connection whose `read()`
/// gives this message.
fn message_of(
    raw: Vec<Value>,
    option: &str,
    channel: &str,
    check: impl FnOnce(&mut Consumer<'_, Client>),
) {
    let node = FakeNode::new();
    node.on_read_replies(vec![Response::Value(list(raw))]);
    let client = client_of(&node);
    let options = assoc(&[(option, Value::from(channel))]);
    let mut pubsub = Consumer::new(&client, Some(&options)).unwrap();
    check(&mut pubsub);
    drop(pubsub);
    assert_eq!(1, node.count("read"));
}

#[test]
fn testPubSubConsumerRequirePubSubRelatedCommand() {
    let commands = OptionValue::Commands(Shared::new(NoCommands) as SharedFactory);
    let options = Options::default().with("commands", commands);
    let client = Client::from_connection(FakeNode::new().connection(), options);
    let error = Consumer::new(&client, None).unwrap_err();
    assert_eq!(ExceptionClass::NotSupported, error.class);
    assert!(
        error
            .message
            .contains("PUB/SUB commands are not supported by the current command factory."),
        "{error:?}"
    );
}

#[test]
fn testConstructorWithoutSubscriptionsDoesNotStartConsumer() {
    let node = FakeNode::new();
    let client = client_of(&node);
    drop(Consumer::new(&client, None).unwrap());
    assert_eq!(0, node.count("executeCommand"));
    assert_eq!(0, node.count("writeRequest"));
}

#[test]
fn testConstructorWithSubscriptionsStartsConsumer() {
    let node = FakeNode::new();
    let client = client_of(&node);
    let options = assoc(&[
        ("subscribe", Value::from("channel:foo")),
        ("psubscribe", Value::from("channels:*")),
    ]);
    let pubsub = Consumer::new(&client, Some(&options)).unwrap();
    assert_eq!(
        vec!["SUBSCRIBE", "PSUBSCRIBE"],
        node.commands("writeRequest")
    );
    let written = node.calls_of("writeRequest");
    assert!(written[0].is_command("SUBSCRIBE", &vals!["channel:foo"]));
    assert!(written[1].is_command("PSUBSCRIBE", &vals!["channels:*"]));
    drop(pubsub);
}

#[test]
fn testStoppingConsumerWithTrueClosesConnection() {
    let node = FakeNode::new();
    let client = client_of(&node);
    let options = assoc(&[("subscribe", Value::from("channel:foo"))]);
    let mut pubsub = Consumer::new(&client, Some(&options)).unwrap();
    let written = node.count("writeRequest");
    pubsub.stop(true).unwrap();
    drop(pubsub);
    assert_eq!(1, node.count("disconnect"));
    assert_eq!(written, node.count("writeRequest"));
}

#[test]
fn testStoppingConsumerWithFalseSendsUnsubscriptions() {
    let node = FakeNode::new();
    let client = client_of(&node);
    let options = assoc(&[
        ("subscribe", Value::from("channel:foo")),
        ("psubscribe", Value::from("channels:*")),
    ]);
    let mut pubsub = Consumer::new(&client, Some(&options)).unwrap();
    pubsub.stop(false).unwrap();
    let commands = node.commands("writeRequest");
    assert_eq!(vec!["UNSUBSCRIBE", "PUNSUBSCRIBE"], commands[2..]);
    // The consumer is still valid: dropping it closes the connection.
    drop(pubsub);
    assert_eq!(4, node.count("writeRequest"));
}

#[test]
fn testIsNotValidWhenNotSubscribed() {
    let node = FakeNode::new();
    let client = client_of(&node);
    let mut pubsub = Consumer::new(&client, None).unwrap();
    assert!(!pubsub.valid());
    pubsub.advance();
    assert!(!pubsub.valid());
}

#[test]
fn testHandlesPongMessages() {
    message_of(vals!["pong", ""], "subscribe", "channel:foo", |pubsub| {
        let message = pubsub.current().unwrap();
        assert_eq!("pong", message.kind);
        assert_eq!(Value::from(""), message.payload);
    });
}

#[test]
fn testHandlesPongMessagesWithPayload() {
    message_of(
        vals!["pong", "foobar"],
        "subscribe",
        "channel:foo",
        |pubsub| {
            let message = pubsub.current().unwrap();
            assert_eq!("pong", message.kind);
            assert_eq!(Value::from("foobar"), message.payload);
        },
    );
}

#[test]
fn testReadsMessageFromConnection() {
    let raw = vals!["message", "channel:foo", "message from channel"];
    message_of(raw, "subscribe", "channel:foo", |pubsub| {
        let message = pubsub.current().unwrap();
        assert_eq!("message", message.kind);
        assert_eq!(Some(Value::from("channel:foo")), message.channel);
        assert_eq!(Value::from("message from channel"), message.payload);
    });
}

#[test]
fn testReadsPmessageFromConnection() {
    let raw = vals![
        "pmessage",
        "channel:*",
        "channel:foo",
        "message from channel"
    ];
    message_of(raw, "psubscribe", "channel:*", |pubsub| {
        let message = pubsub.current().unwrap();
        assert_eq!("pmessage", message.kind);
        assert_eq!(Some(Value::from("channel:*")), message.pattern);
        assert_eq!(Some(Value::from("channel:foo")), message.channel);
        assert_eq!(Value::from("message from channel"), message.payload);
    });
}

#[test]
fn testReadsSubscriptionMessageFromConnection() {
    let raw = vec![
        Value::from("subscribe"),
        Value::from("channel:foo"),
        Value::Int(1),
    ];
    message_of(raw, "subscribe", "channel:foo", |pubsub| {
        let message = pubsub.current().unwrap();
        assert_eq!("subscribe", message.kind);
        assert_eq!(Some(Value::from("channel:foo")), message.channel);
        assert_eq!(Value::Int(1), message.payload);
    });
}

#[test]
fn testReadsUnsubscriptionMessageFromConnection() {
    let raw = vec![
        Value::from("unsubscribe"),
        Value::from("channel:foo"),
        Value::Int(1),
    ];
    message_of(raw, "subscribe", "channel:foo", |pubsub| {
        let message = pubsub.current().unwrap();
        assert_eq!("unsubscribe", message.kind);
        assert_eq!(Some(Value::from("channel:foo")), message.channel);
        assert_eq!(Value::Int(1), message.payload);
    });
}

#[rstest]
#[case::testReadsSSubscriptionMessageFromConnection("ssubscribe", 1.into())]
#[case::testReadsSUnsubscriptionMessageFromConnection("sunsubscribe", 1.into())]
#[case::testReadsShardedMessageFromConnection("smessage", "hello".into())]
fn reads_sharded_messages(#[case] kind: &str, #[case] payload: Value) {
    let raw = vec![kind.into(), "channel:foo".into(), payload.clone()];
    message_of(raw, "ssubscribe", "channel:foo", |pubsub| {
        let message = pubsub.current().unwrap();
        assert_eq!(kind, message.kind);
        assert_eq!(Some(Value::from("channel:foo")), message.channel);
        assert_eq!(payload, message.payload);
    });
}

#[test]
fn testUnsubscriptionMessageWithZeroChannelCountInvalidatesConsumer() {
    let raw = vec![
        Value::from("unsubscribe"),
        Value::from("channel:foo"),
        Value::Int(0),
    ];
    message_of(raw, "subscribe", "channel:foo", |pubsub| {
        assert!(pubsub.valid());
        let message = pubsub.current().unwrap();
        assert_eq!("unsubscribe", message.kind);
        assert_eq!(Some(Value::from("channel:foo")), message.channel);
        assert_eq!(Value::Int(0), message.payload);
        assert!(!pubsub.valid());
    });
}

#[test]
fn testGetUnderlyingClientInstance() {
    let node = FakeNode::new();
    let client = client_of(&node);
    let pubsub = Consumer::new(&client, None).unwrap();
    assert!(ptr::eq(&raw const client, pubsub.client()));
}

#[test]
fn testPubSubConsumerAllowsClusterConnectionOnShardedContext() {
    let cluster = FakeAggregate::new(Kind::Cluster);
    let client = Client::from_connection(cluster.connection(), Options::default());
    Consumer::new(&client, None).unwrap();
}

#[rstest]
#[case::non_sharded(FakeNode::new().connection(), SubscriptionContext::NonSharded)]
#[case::sharded(FakeAggregate::new(Kind::Cluster).connection(), SubscriptionContext::Sharded)]
fn testGetSubscriptionContext(
    #[case] connection: SharedConnection,
    #[case] expected: SubscriptionContext,
) {
    let client = Client::from_connection(connection, Options::default());
    let pubsub = Consumer::new(&client, None).unwrap();
    assert_eq!(expected, pubsub.subscription_context());
}

#[test]
fn testPubSubSupportsSubkeyNotificationSubscription() {
    let parameters = [
        ("read_write_timeout", Value::Int(2)),
        ("database", Value::Int(0)),
    ];
    let Some((_lock, producer)) = client_with(&parameters, &[]) else {
        return;
    };
    if !has_version(&producer, &[8, 7, 2]) {
        return;
    }
    let consumer = another_client(&parameters, &[]);
    let previous = reply(producer.call("config", vals!["GET", "notify-keyspace-events"]));
    let previous = member(array(&previous), "notify-keyspace-events").cloned();
    let set = |value: Value| {
        let arguments = vec!["SET".into(), "notify-keyspace-events".into(), value];
        reply(producer.call("config", arguments));
    };
    set("KEASTIV".into());
    let mut pubsub = Consumer::new(&consumer, None).unwrap();
    let channels = vals![
        "__subkeyspace@0__:test:hash",
        "__subkeyevent@0__:hset",
        "__subkeyspaceitem@0__:test:hash\nfield",
        "__subkeyspaceevent@0__:hset|test:hash"
    ];
    pubsub.subscribe(channels).unwrap();
    for _ in 0..4 {
        assert_eq!("subscribe", pubsub.current().unwrap().kind);
    }
    reply(producer.call("hset", vals!["test:hash", "field", "value"]));
    let mut messages = Vec::new();
    while let Some(message) = pubsub.next() {
        let message = message.unwrap();
        if message.kind != "message" {
            continue;
        }
        messages.push(
            ops::to_string(&message.payload)
                .unwrap()
                .to_string_lossy()
                .into_owned(),
        );
        // Redis sends the four in the same order each time.
        if messages.len() == 4 {
            pubsub.stop(false).unwrap();
        }
    }
    set(previous.unwrap_or_else(|| "".into()));
    messages.sort();
    assert_eq!(
        vec!["5:field", "9:test:hash|5:field", "hset", "hset|5:field"],
        messages
    );
}

#[test]
fn testPubSubAgainstRedisServer() {
    let parameters = [("read_write_timeout", Value::Int(2))];
    let Some((_lock, producer)) = client_with(&parameters, &[]) else {
        return;
    };
    let consumer = another_client(&parameters, &[]);
    let mut messages = Vec::new();
    let mut pubsub = Consumer::new(&consumer, None).unwrap();
    pubsub.subscribe(vals!["channel:foo"]).unwrap();
    for payload in ["message1", "message2", "QUIT"] {
        reply(producer.call("publish", vals!["channel:foo", payload]));
    }
    while let Some(message) = pubsub.next() {
        let message = message.unwrap();
        if message.kind != "message" {
            continue;
        }
        let quit = message.payload == Value::from("QUIT");
        messages.push(message.payload);
        if quit {
            pubsub.stop(false).unwrap();
        }
    }
    assert_eq!(vals!["message1", "message2", "QUIT"], messages);
    assert!(!pubsub.valid());
    assert_eq!(
        Value::from("ECHO"),
        reply(consumer.call("echo", vals!["ECHO"]))
    );
}

#[test]
fn testPubSubAgainstRedisServerBlocking() {
    let parameters = [("read_write_timeout", Value::Int(-1))];
    let Some((_lock, producer)) = client_with(&parameters, &[]) else {
        return;
    };
    let consumer = another_client(&parameters, &[]);
    let mut messages = Vec::new();
    let mut pubsub = Consumer::new(&consumer, None).unwrap();
    pubsub.subscribe(vals!["channel:foo"]).unwrap();
    // Upstream forks; the producer publishes while the consumer waits.
    let producing = thread::spawn(move || {
        thread::sleep(Duration::from_millis(100));
        for payload in ["message1", "message2", "QUIT"] {
            reply(producer.call("publish", vals!["channel:foo", payload]));
        }
    });
    while let Some(message) = pubsub.next() {
        let message = message.unwrap();
        if message.kind != "message" {
            continue;
        }
        let quit = message.payload == Value::from("QUIT");
        messages.push(message.payload);
        if quit {
            pubsub.stop(false).unwrap();
        }
    }
    assert_eq!(vals!["message1", "message2", "QUIT"], messages);
    assert!(!pubsub.valid());
    assert_eq!(
        Value::from("ECHO"),
        reply(consumer.call("echo", vals!["ECHO"]))
    );
    producing.join().unwrap();
}
