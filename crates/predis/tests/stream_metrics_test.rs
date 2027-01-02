//! Port of tests/Predis/Observability/StreamMetricsTest.php.
//!
//! Upstream: predis/predis tests/Predis/Observability/StreamMetricsTest.php

#![expect(
    clippy::significant_drop_tightening,
    reason = "the metrics belong to one test until it ends"
)]

use std::time::{SystemTime, UNIX_EPOCH};

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::observability::{MetricsConfig, metric_group};
use php2rs_predis_predis::{Client, Response};

use crate::metrics::{
    Instruments, Metrics, assert_attributes, attribute, client_returning, column, histogram,
    instruments_of, library, names,
};
use crate::support::{assert_same, assoc, list, vals};

const LAG: &str = "redis.client.stream.lag";
const STREAM: &str = "redis.client.stream.name";

fn enable(options: &[(&str, Value)]) -> Metrics {
    Metrics::enable(&[metric_group::STREAMING], options)
}

/// `$this->entryId($secondsAgo)`.
fn entry_id(seconds_ago: i64) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let now = i64::try_from(now.as_millis()).unwrap();
    format!("{}-0", now - seconds_ago * 1000)
}

/// `[$id, ['field', 'value']]`.
fn entry(id: impl Into<Value>) -> Value {
    list(vec![id.into(), list(vals!["field", "value"])])
}

/// `[$name, $entries]`.
fn stream(name: &str, entries: Vec<Value>) -> Value {
    list(vec![name.into(), list(entries)])
}

fn xread(client: &Client, streams: &[&str], ids: &[&str]) -> Response {
    let mut arguments = vec![Value::Null, Value::Null, names(streams)];
    arguments.extend(ids.iter().map(|id| Value::from(*id)));
    client.call("xread", arguments).unwrap()
}

fn xreadgroup(client: &Client, streams: &[&str]) {
    let mut arguments = vec![
        "workers".into(),
        "worker-1".into(),
        Value::Null,
        Value::Null,
        false.into(),
    ];
    arguments.extend(streams.iter().map(|argument| Value::from(*argument)));
    client.call("xreadgroup", arguments).unwrap();
}

#[test]
fn testCreatesHistogramOnlyWhenStreamingGroupIsEnabled() {
    let made = instruments_of(&[
        ("enabled_metric_groups", names(&[metric_group::STREAMING])),
        ("buckets_stream_processing_duration", list(vals![1, 60])),
    ]);
    assert_eq!(vec![histogram(LAG, vals![1, 60])], made);
    let made = instruments_of(&[("enabled_metric_groups", names(&[metric_group::RESILIENCY]))]);
    assert!(made.iter().all(|made| made.advisory.is_none()));
    assert!(!MetricsConfig::default().is_group_enabled(metric_group::STREAMING));
}

#[test]
fn testRecordsLagOfEachEntryReadFromStreams() {
    let metrics = enable(&[]);
    let response = list(vec![
        stream("stream:foo", vec![entry(entry_id(5)), entry(entry_id(2))]),
        stream("stream:bar", vec![entry(entry_id(0))]),
    ]);
    xread(
        &client_returning(response),
        &["stream:foo", "stream:bar"],
        &["0", "0"],
    );
    let lags = metrics.amounts(LAG);
    assert_eq!(3, lags.len());
    for ((lag, _), expected) in lags.iter().zip([5.0, 2.0, 0.0]) {
        assert!((lag - expected).abs() <= 1.0, "{lag} {expected}");
    }
    assert_attributes(
        &[
            ("db.system.name", "redis".into()),
            ("redis.client.library", library()),
            (STREAM, "stream:foo".into()),
        ],
        &lags[0].1,
    );
    assert_eq!(Value::from("stream:bar"), attribute(&lags[2].1, STREAM));
}

#[test]
fn testRecordsConsumerGroup() {
    let metrics = enable(&[]);
    let response = list(vec![stream("stream:foo", vec![entry(entry_id(1))])]);
    xreadgroup(&client_returning(response), &["stream:foo", ">"]);
    let lags = metrics.recorded(LAG);
    assert_eq!(1, lags.len());
    assert_eq!(
        Value::from("workers"),
        attribute(&lags[0], "redis.client.stream.consumer_group")
    );
    assert_eq!(Value::from("stream:foo"), attribute(&lags[0], STREAM));
}

#[test]
fn testReadsStreamsReturnedAsMap() {
    let metrics = enable(&[]);
    let fields = Value::from(assoc(&[("field", "value".into())]));
    let response = assoc(&[
        ("stream:foo", list(vec![entry(entry_id(1))])),
        ("stream:bar", assoc(&[(&entry_id(1), fields)]).into()),
    ]);
    xreadgroup(
        &client_returning(response),
        &["stream:foo", "stream:bar", ">", ">"],
    );
    assert_eq!(
        vals!["stream:foo", "stream:bar"],
        column(&metrics.recorded(LAG), STREAM)
    );
}

#[test]
fn testReadsIdOfEntryReturnedAsMapFromItsKey() {
    let metrics = enable(&[]);
    let entries = assoc(&[
        (&entry_id(1), list(vals![entry_id(3600)])),
        (&entry_id(2), list(vals!["value"])),
    ]);
    let response = assoc(&[("stream:foo", entries.into())]);
    xread(&client_returning(response), &["stream:foo"], &["0"]);
    let lags = metrics.amounts(LAG);
    assert_eq!(2, lags.len());
    assert!(lags.iter().all(|(lag, _)| *lag < 60.0), "{lags:?}");
}

#[test]
fn testIgnoresEntryWithoutTimeInItsId() {
    let metrics = enable(&[]);
    let entries = vec![entry("not-an-id"), entry(entry_id(1))];
    let response = list(vec![stream("stream:foo", entries)]);
    xread(&client_returning(response), &["stream:foo"], &["0"]);
    let lags = metrics.amounts(LAG);
    assert_eq!(1, lags.len());
    assert!(lags[0].0 < 60.0);
}

#[test]
fn testNeverRecordsNegativeLag() {
    let metrics = enable(&[]);
    let response = list(vec![stream("stream:foo", vec![entry(entry_id(-60))])]);
    xread(&client_returning(response), &["stream:foo"], &["0"]);
    assert_eq!(0.0_f64.to_bits(), metrics.amounts(LAG)[0].0.to_bits());
}

#[test]
fn testIgnoresReadThatReturnedNothing() {
    let metrics = enable(&[]);
    xread(&client_returning(Value::Null), &["stream:foo"], &["$"]);
    xreadgroup(&client_returning(Value::Null), &["stream:foo", ">"]);
    assert_eq!(metrics.recorded(LAG), [] as [PhpArray; 0]);
}

#[test]
fn testHidesStreamNames() {
    let metrics = enable(&[("hide_stream_names", true.into())]);
    let response = list(vec![stream("stream:foo", vec![entry(entry_id(1))])]);
    xread(&client_returning(response), &["stream:foo"], &["0"]);
    assert_eq!(vals![Value::Null], column(&metrics.recorded(LAG), STREAM));
}

#[test]
fn testIgnoresStreamsWhenGroupIsDisabled() {
    let metrics = Metrics::enable(&[metric_group::RESILIENCY], &[]);
    let response = list(vec![stream("stream:foo", vec![entry(entry_id(1))])]);
    xread(&client_returning(response), &["stream:foo"], &["0"]);
    assert_eq!(metrics.recorded(LAG), [] as [PhpArray; 0]);
}

#[test]
fn testRecordingFailureDoesNotBreakCommand() {
    let metrics = Metrics::enable_with(Instruments::Failing, &[metric_group::STREAMING], &[]);
    let entries = vec![entry(entry_id(1))];
    let response = list(vec![stream("stream:foo", entries.clone())]);
    let response = xread(&client_returning(response), &["stream:foo"], &["0"]);
    let expected: PhpArray = assoc(&[("stream:foo", list(entries))]);
    assert_same(&expected.into(), &response.into_value());
    assert_eq!(1, metrics.recorded(LAG).len());
}
