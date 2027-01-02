//! Port of tests/Predis/Observability/ConnectionMetricsTest.php.
//!
//! Upstream: predis/predis tests/Predis/Observability/ConnectionMetricsTest.php tests/Predis/Connection/StreamConnectionTest.php

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::connection::{Connection as _, StreamConnection};
use php2rs_predis_predis::observability::{self, metric_group};
use php2rs_predis_predis::{Exception, ExceptionClass, Parameters};

use crate::metrics::{
    Instruments, Metrics, assert_attributes, histogram, instruments_of, library, names,
    stream_connection,
};
use crate::mock_stream::MockStreamFactory;
use crate::support::{assert_throws, client_with, list, vals};

const CREATE_TIME: &str = "db.client.connection.create_time";

fn enable() -> Metrics {
    Metrics::enable(&[metric_group::CONNECTION_BASIC], &[])
}

#[test]
fn testCreatesHistogramOnlyWhenConnectionBasicGroupIsEnabled() {
    let group = names(&[metric_group::CONNECTION_BASIC]);
    let made = instruments_of(&[
        ("enabled_metric_groups", group),
        ("buckets_connection_create_time", list(vals![0.1, 1])),
    ]);
    assert_eq!(vec![histogram(CREATE_TIME, vals![0.1, 1])], made);
    let _metrics = Metrics::enable(&[metric_group::RESILIENCY], &[]);
    let collector = observability::collector().unwrap();
    assert!(collector.start_connection_timer().is_none());
}

#[test]
fn testRecordsCreateTimeEachTimeConnectionIsOpened() {
    let metrics = enable();
    let connection = stream_connection("tcp://redis.example:6380?database=5", 2);
    connection.connect().unwrap();
    connection.connect().unwrap();
    let assert_times = |expected: usize| {
        let times = metrics.recorded(CREATE_TIME);
        assert_eq!(expected, times.len());
        for attributes in &times {
            assert_attributes(
                &[
                    ("db.system.name", "redis".into()),
                    ("redis.client.library", library()),
                    ("server.address", "redis.example".into()),
                    ("server.port", 6380.into()),
                    ("db.namespace", "5".into()),
                ],
                attributes,
            );
        }
    };
    assert_times(1);
    connection.disconnect();
    connection.connect().unwrap();
    assert_times(2);
}

#[test]
fn testIgnoresConnectionThatFailedToOpen() {
    let metrics = enable();
    let refused = Exception::new(ExceptionClass::StreamInit, "refused");
    let factory = MockStreamFactory::giving(vec![Err(refused)]);
    let connection = StreamConnection::with_factory(Parameters::default(), Some(factory));
    assert_throws(
        connection.unwrap().connect(),
        ExceptionClass::StreamInit,
        "refused",
    );
    assert_eq!(Vec::<PhpArray>::new(), metrics.recorded(CREATE_TIME));
}

#[test]
fn testIgnoresConnectionsWhenGroupIsDisabled() {
    let metrics = Metrics::enable(&[metric_group::RESILIENCY], &[]);
    let connection = stream_connection("tcp://127.0.0.1:6379", 1);
    connection.connect().unwrap();
    assert_eq!(metrics.recorded(CREATE_TIME), [] as [php2rs_compatibility_tools::value::PhpArray; 0]);
}

#[test]
fn testRecordingFailureDoesNotBreakConnection() {
    let groups = [metric_group::CONNECTION_BASIC];
    let metrics = Metrics::enable_with(Instruments::Failing, &groups, &[]);
    let connection = stream_connection("tcp://127.0.0.1:6379", 1);
    connection.connect().unwrap();
    assert!(connection.is_connected());
    assert_eq!(1, metrics.recorded(CREATE_TIME).len());
}

/// A test of tests/Predis/Connection/StreamConnectionTest.php, with a
/// server.
#[test]
fn testPeerNameIsReadOnConnectWhenMetricsAreEnabled() {
    let _metrics = enable();
    let Some((_lock, client)) = client_with(&[("timeout", Value::Float(5.0))], &[]) else {
        return;
    };
    client.disconnect();
    let connection = client.connection();
    let node = connection.as_node().unwrap();
    let port = node.parameters().string("port").unwrap();
    let peer = node.peer_name().unwrap();
    assert!(peer.ends_with(&format!(":{port}")), "{peer}");
}
