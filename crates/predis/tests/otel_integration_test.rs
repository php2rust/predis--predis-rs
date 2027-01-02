//! Port of tests/Predis/Observability/OTelIntegrationTest.php. Upstream
//! exports the metrics to an OpenTelemetry collector and reads the series
//! of its Prometheus page; the port has no exporter, so the series are
//! what the instruments of the test were given. A series is one set of
//! attributes; the buckets are the collector's and not checked.
//!
//! Upstream: predis/predis tests/Predis/Observability/OTelIntegrationTest.php

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::connection::StreamConnection;
use php2rs_predis_predis::consumer::pub_sub::Consumer;
use php2rs_predis_predis::observability::{MetricsConfig, OTelConfig, metric_group};
use php2rs_predis_predis::options::OptionValue;
use php2rs_predis_predis::retry::{NoBackoff, Retry};
use php2rs_predis_predis::{Client, ExceptionClass, Options, observability};

use crate::metrics::{Metrics, attribute, library, names};
use crate::mock_connection::Shared;
use crate::support::{
    another_client, assert_throws, assoc, client_with, node_parameters, reply, vals,
};

const DURATION: &str = "db.client.operation.duration";
const ERRORS: &str = "redis.client.errors";
const CREATE_TIME: &str = "db.client.connection.create_time";
const NAME: &str = "db.operation.name";
const ID: &str = "client.id";

/// How many series of the instrument have these attributes.
fn count(metrics: &Metrics, instrument: &str, expected: &[(&str, Value)]) -> usize {
    let mut series: Vec<PhpArray> = Vec::new();
    for attributes in metrics.recorded(instrument) {
        if !series.contains(&attributes) {
            series.push(attributes);
        }
    }
    let has_all = |attributes: &&PhpArray| {
        expected
            .iter()
            .all(|(name, value)| attribute(attributes, name) == *value)
    };
    series.iter().filter(has_all).count()
}

#[track_caller]
fn assert_series(metrics: &Metrics, instrument: &str, expected: &[(&str, Value)]) {
    assert_eq!(
        1,
        count(metrics, instrument, expected),
        "{expected:?}: {:?}",
        metrics.recorded(instrument)
    );
}

fn named(name: &str) -> (&'static str, Value) {
    (NAME, name.into())
}

#[test]
fn testExportsOperationDurationThroughCollector() {
    let Some((_lock, client)) = client_with(&[], &[]) else {
        return;
    };
    let metrics = Metrics::enable(&[metric_group::COMMAND, metric_group::RESILIENCY], &[]);
    reply(client.call("set", vals!["otel:string", "bar"]));
    reply(client.call("get", vals!["otel:string"]));
    assert_throws(
        client.call("lpush", vals!["otel:string", "x"]),
        ExceptionClass::Server,
        "WRONGTYPE",
    );
    let commands = vec![
        ("set", vals!["otel:counter", 1]),
        ("incr", vals!["otel:counter"]),
        ("get", vals!["otel:counter"]),
    ];
    client.pipeline(commands).unwrap();
    client
        .transaction_with(None, |transaction| {
            transaction.call("incr", vals!["otel:counter"]).map(drop)
        })
        .unwrap();
    assert!(observability::force_flush());

    let parameters = client.connection().connection_parameters().unwrap();
    let text = |name| Value::from(parameters.string(name).unwrap());
    let port = Value::Int(parameters.string("port").unwrap().parse().unwrap());
    let node = [
        ("db.system.name", "redis".into()),
        ("redis.client.library", library()),
        ("db.namespace", text("database")),
        ("server.address", text("host")),
        ("server.port", port.clone()),
        ("network.peer.address", text("host")),
        ("network.peer.port", port),
        ("redis.client.operation.retry_attempts", 0.into()),
    ];
    for name in ["SET", "GET", "PIPELINE", "MULTI"] {
        assert_series(
            &metrics,
            DURATION,
            &[vec![named(name)], node.to_vec()].concat(),
        );
    }
    let error = vec![
        named("LPUSH"),
        ("error.type", "ServerException".into()),
        ("db.response.status_code", "WRONGTYPE".into()),
        ("redis.client.errors.category", "server".into()),
    ];
    assert_series(&metrics, DURATION, &[error.clone(), node.to_vec()].concat());
    let internal = ("redis.client.errors.internal", false.into());
    let error = [&error[1..], &[internal, ("server.address", text("host"))]];
    assert_series(&metrics, ERRORS, &error.concat());
    assert_series(&metrics, ERRORS, &[]);
}

#[test]
fn testExportsRetryAttemptsThroughCollector() {
    let retry = Value::new_object(Retry::new(NoBackoff, 3));
    let Some((_lock, client)) = client_with(&[("retry", retry)], &[]) else {
        return;
    };
    let id = client.execute_raw(&vals!["CLIENT", "ID"]).unwrap().0;
    let arguments = vec!["CLIENT".into(), "KILL".into(), "ID".into(), id];
    another_client(&[], &[]).execute_raw(&arguments).unwrap();
    let metrics = Metrics::enable(&[metric_group::COMMAND, metric_group::RESILIENCY], &[]);
    assert_eq!(
        Value::Null,
        reply(client.call("get", vals!["otel:missing"]))
    );
    assert_series(
        &metrics,
        DURATION,
        &[
            named("GET"),
            ("redis.client.operation.retry_attempts", 1.into()),
            ("error.type", Value::Null),
        ],
    );
    assert_series(
        &metrics,
        ERRORS,
        &[
            ("redis.client.errors.category", "network".into()),
            ("redis.client.errors.internal", true.into()),
            ("redis.client.operation.retry_attempts", 0.into()),
        ],
    );
}

#[test]
fn testExportsConnectionMetricsThroughCollector() {
    let Some((_lock, parameters)) = node_parameters(&[]) else {
        return;
    };
    let metrics = Metrics::enable(&[metric_group::CONNECTION_BASIC], &[]);
    reply(another_client(&[], &[]).call("ping", Vec::new()));
    let text = |name| parameters.string(name).unwrap();
    assert_series(
        &metrics,
        CREATE_TIME,
        &[
            ("server.address", text("host").into()),
            ("server.port", Value::Int(text("port").parse().unwrap())),
            ("db.namespace", text("database").into()),
        ],
    );
}

#[test]
fn testExportsCustomAttributesOfClientThroughCollector() {
    let Some((_lock, parameters)) = node_parameters(&[]) else {
        return;
    };
    let groups = [
        metric_group::COMMAND,
        metric_group::RESILIENCY,
        metric_group::CONNECTION_BASIC,
    ];
    let metrics = Metrics::enable(&groups, &[]);
    let connect = |id: Option<&str>| {
        let mut options = Options::default();
        if let Some(id) = id {
            let attributes = assoc(&[(ID, id.into())]);
            let config = MetricsConfig::new(&assoc(&[("custom_attributes", attributes.into())]));
            let config = Shared::new(OTelConfig::new(Some(config.unwrap()), None));
            options = options.with("otel_config", OptionValue::OTelConfig(config));
        }
        let node = StreamConnection::new(parameters.clone());
        let client = Client::from_connection(node.unwrap(), options);
        reply(client.call("flushdb", Vec::new()));
        client
    };
    let (orders, billing, plain) = (
        connect(Some("orders")),
        connect(Some("billing")),
        connect(None),
    );
    reply(orders.call("set", vals!["otel:string", "bar"]));
    reply(billing.call("get", vals!["otel:string"]));
    reply(plain.call("echo", vals!["hello"]));
    orders
        .pipeline(vec![("incr", vals!["otel:counter"])])
        .unwrap();
    billing
        .transaction_with(None, |transaction| {
            transaction.call("incr", vals!["otel:counter"]).map(drop)
        })
        .unwrap();
    billing
        .call("lpush", vals!["otel:string", "x"])
        .unwrap_err();
    let of = |id: &str| (ID, Value::from(id));
    for (name, id) in [
        ("SET", "orders"),
        ("PIPELINE", "orders"),
        ("GET", "billing"),
        ("MULTI", "billing"),
        ("LPUSH", "billing"),
        ("FLUSHDB", "orders"),
        ("FLUSHDB", "billing"),
    ] {
        assert_series(&metrics, DURATION, &[named(name), of(id)]);
    }
    for (name, id) in [("SET", "billing"), ("GET", "orders")] {
        assert_eq!(0, count(&metrics, DURATION, &[named(name), of(id)]));
    }
    assert_series(&metrics, DURATION, &[named("ECHO")]);
    assert_series(&metrics, DURATION, &[named("ECHO"), (ID, Value::Null)]);
    let status = ("db.response.status_code", "WRONGTYPE".into());
    assert_series(&metrics, ERRORS, &[status, of("billing")]);
    assert_eq!(0, count(&metrics, ERRORS, &[of("orders")]));
    assert_series(&metrics, CREATE_TIME, &[of("orders")]);
    assert_series(&metrics, CREATE_TIME, &[of("billing")]);
    assert_eq!(3, count(&metrics, CREATE_TIME, &[]));
}

#[test]
fn testExportsPubSubAndStreamMetricsThroughCollector() {
    let Some((_lock, client)) = client_with(&[], &[]) else {
        return;
    };
    let metrics = Metrics::enable(&[metric_group::PUBSUB, metric_group::STREAMING], &[]);
    let subscriber = another_client(&[("read_write_timeout", 2.into())], &[]);
    let options = assoc(&[("subscribe", "otel:channel".into())]);
    let mut pubsub = Consumer::new(&subscriber, Some(&options)).unwrap();
    assert_eq!("subscribe", pubsub.current().unwrap().kind);
    reply(client.call("publish", vals!["otel:channel", "hello"]));
    assert_eq!("message", pubsub.current().unwrap().kind);
    pubsub.stop(true).unwrap();
    let fields = Value::from(assoc(&[("field", "value".into())]));
    reply(client.call("xadd", vec!["otel:stream".into(), fields]));
    let group = client.container("xgroup").unwrap();
    reply(group.call("create", vals!["otel:stream", "otel-group", "0"]));
    let read = vec![
        Value::Null,
        Value::Null,
        names(&["otel:stream"]),
        "0".into(),
    ];
    assert_eq!(
        1,
        reply(client.call("xread", read)).as_array().unwrap().len()
    );
    let read = vec![
        "otel-group".into(),
        "otel-consumer".into(),
        Value::Null,
        Value::Null,
        false.into(),
        "otel:stream".into(),
        ">".into(),
    ];
    let entries = reply(client.call("xreadgroup", read));
    assert_eq!(1, entries.as_array().unwrap().len());
    for direction in ["out", "in"] {
        assert_series(
            &metrics,
            "redis.client.pubsub.messages",
            &[
                ("redis.client.pubsub.channel", "otel:channel".into()),
                ("redis.client.pubsub.sharded", false.into()),
                ("redis.client.pubsub.message.direction", direction.into()),
            ],
        );
    }
    assert_series(
        &metrics,
        "redis.client.stream.lag",
        &[
            ("redis.client.stream.name", "otel:stream".into()),
            ("redis.client.stream.consumer_group", "otel-group".into()),
        ],
    );
}
