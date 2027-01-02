//! Port of tests/Predis/Observability/PubSubMetricsTest.php.
//!
//! Upstream: predis/predis tests/Predis/Observability/PubSubMetricsTest.php

#![expect(
    clippy::significant_drop_tightening,
    reason = "the metrics belong to one test until it ends"
)]

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::consumer::{pub_sub, push};
use php2rs_predis_predis::observability::{MetricsConfig, metric_group};
use php2rs_predis_predis::{Error, Response};

use crate::metrics::{
    Instruments, Metrics, assert_attributes, client_of, client_returning, column, counter,
    instruments_of, library, names, node, without_exceptions,
};
use crate::support::{assoc, list, vals};

const MESSAGES: &str = "redis.client.pubsub.messages";
const CHANNEL: &str = "redis.client.pubsub.channel";
const DIRECTION: &str = "redis.client.pubsub.message.direction";
const SHARDED: &str = "redis.client.pubsub.sharded";

fn enable(options: &[(&str, Value)]) -> Metrics {
    Metrics::enable(&[metric_group::PUBSUB], options)
}

#[test]
fn testCreatesCounterOnlyWhenPubSubGroupIsEnabled() {
    let made = instruments_of(&[("enabled_metric_groups", names(&[metric_group::PUBSUB]))]);
    assert_eq!(vec![counter(MESSAGES, "{message}")], made);
    let made = instruments_of(&[("enabled_metric_groups", names(&[metric_group::COMMAND]))]);
    assert!(made.iter().all(|made| made.advisory.is_some()));
    assert!(!MetricsConfig::default().is_group_enabled(metric_group::PUBSUB));
}

#[test]
fn testCountsPublishedMessages() {
    let metrics = enable(&[]);
    let client = client_returning(1);
    client
        .call("publish", vals!["channel:foo", "hello"])
        .unwrap();
    client
        .call("spublish", vals!["channel:bar", "hello"])
        .unwrap();
    client.call("get", vals!["channel:foo"]).unwrap();
    let messages = metrics.recorded(MESSAGES);
    assert_eq!(2, messages.len());
    for (message, (channel, is_sharded)) in messages
        .iter()
        .zip([("channel:foo", false), ("channel:bar", true)])
    {
        assert_attributes(
            &[
                ("db.system.name", "redis".into()),
                ("redis.client.library", library()),
                (DIRECTION, "out".into()),
                (CHANNEL, channel.into()),
                (SHARDED, is_sharded.into()),
            ],
            message,
        );
    }
}

#[test]
fn testIgnoresPublishThatFailed() {
    let metrics = enable(&[]);
    let node = node("tcp://127.0.0.1:6379");
    node.on_execute_replies(vec![Response::Error(Error::new("ERR failed"))]);
    let client = without_exceptions(&node);
    client
        .call("publish", vals!["channel:foo", "hello"])
        .unwrap();
    assert_eq!(metrics.recorded(MESSAGES), [] as [PhpArray; 0]);
}

#[test]
fn testCountsReceivedMessages() {
    let metrics = enable(&[]);
    let node = node("tcp://127.0.0.1:6379");
    let replies = [
        vals!["subscribe", "channel:foo", 1],
        vals!["message", "channel:foo", "hello"],
        vals!["pmessage", "channel:*", "channel:bar", "hello"],
        vals!["pong", ""],
    ];
    node.on_read_replies(replies.map(|reply| Response::Value(list(reply))).to_vec());
    let client = client_of(&node);
    let options = assoc(&[("subscribe", "channel:foo".into())]);
    let mut pubsub = pub_sub::Consumer::new(&client, Some(&options)).unwrap();
    for _ in 0..4 {
        pubsub.current().unwrap();
    }
    let messages = metrics.recorded(MESSAGES);
    assert_eq!(vals!["in", "in"], column(&messages, DIRECTION));
    assert_eq!(
        vals!["channel:foo", "channel:bar"],
        column(&messages, CHANNEL)
    );
    assert_eq!(vals![false, false], column(&messages, SHARDED));
}

#[test]
fn testCountsMessagesReceivedByPushConsumer() {
    let metrics = enable(&[]);
    let node = node("tcp://127.0.0.1:6379");
    let pushes = [
        vals!["subscribe", "channel:foo", 1],
        vals!["message", "channel:foo", "hello"],
        vals!["pmessage", "channel:*", "channel:bar", "hello"],
        vec!["invalidate".into(), list(vals!["key"])],
    ];
    let mut replies: Vec<Response> = pushes
        .into_iter()
        .map(|push| push::PushResponse::new(PhpArray::list(push)))
        .map(|push| Response::Value(Value::new_object(push)))
        .collect();
    replies.push(Response::Value("PONG".into()));
    node.on_read_replies(replies);
    let client = client_of(&node);
    let consumer = push::Consumer::new(&client, None).unwrap();
    for _ in 0..5 {
        consumer.current().unwrap();
    }
    let messages = metrics.recorded(MESSAGES);
    assert_eq!(vals!["in", "in"], column(&messages, DIRECTION));
    assert_eq!(
        vals!["channel:foo", "channel:bar"],
        column(&messages, CHANNEL)
    );
}

#[test]
fn testHidesChannelNames() {
    let metrics = enable(&[("hide_pubsub_channel_names", true.into())]);
    client_returning(1)
        .call("publish", vals!["channel:foo", "hello"])
        .unwrap();
    assert_eq!(
        vals![Value::Null],
        column(&metrics.recorded(MESSAGES), CHANNEL)
    );
}

#[test]
fn testIgnoresMessagesWhenGroupIsDisabled() {
    let metrics = Metrics::enable(&[metric_group::RESILIENCY], &[]);
    client_returning(1)
        .call("publish", vals!["channel:foo", "hello"])
        .unwrap();
    assert_eq!(metrics.recorded(MESSAGES), [] as [PhpArray; 0]);
}

#[test]
fn testRecordingFailureDoesNotBreakCommand() {
    let metrics = Metrics::enable_with(Instruments::Failing, &[metric_group::PUBSUB], &[]);
    let reply = client_returning(1).call("publish", vals!["channel:foo", "hello"]);
    assert_eq!(Value::Int(1), reply.unwrap().into_value());
    assert_eq!(1, metrics.recorded(MESSAGES).len());
}
