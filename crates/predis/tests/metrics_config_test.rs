//! Port of the tests of the configuration of the metrics, and of what
//! starts them.
//!
//! Upstream: predis/predis tests/Predis/Observability/MetricsConfigTest.php tests/Predis/Observability/MetricsCollectorTest.php tests/Predis/Observability/ObservabilityInstanceTest.php

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::ExceptionClass;
use php2rs_predis_predis::observability::{
    self, DEFAULT_BUCKETS, DEFAULT_BUCKETS_OPERATION_DURATION, MetricsCollector, MetricsConfig,
    OTelConfig, metric_group,
};
use rstest::rstest;

use crate::metrics::{Instruments, Meter, Metrics, assert_attributes, attribute, library, names};
use crate::mock_connection::Shared;
use crate::support::{assert_same, assert_throws, assoc, list, vals};

fn config(options: &[(&str, Value)]) -> MetricsConfig {
    MetricsConfig::new(&assoc(options)).unwrap()
}

fn assert_buckets(expected: &[f64], actual: &PhpArray) {
    let actual: Vec<f64> = actual
        .values()
        .map(php2rs_compatibility_tools::value::ops::to_float)
        .collect();
    assert_eq!(expected, actual);
}

#[test]
fn testDefaults() {
    let config = MetricsConfig::default();
    assert!(!config.is_enabled());
    assert!(config.is_group_enabled(metric_group::CONNECTION_BASIC));
    assert!(config.is_group_enabled(metric_group::RESILIENCY));
    assert!(!config.is_group_enabled(metric_group::COMMAND));
    assert!(!config.hides_pubsub_channel_names());
    assert!(!config.hides_stream_names());
    assert_buckets(
        &DEFAULT_BUCKETS_OPERATION_DURATION,
        config.buckets_operation_duration(),
    );
    assert_buckets(
        &DEFAULT_BUCKETS,
        config.buckets_stream_processing_duration(),
    );
    assert_buckets(&DEFAULT_BUCKETS, config.buckets_connection_create_time());
    assert!(config.custom_attributes().is_empty());
    assert!(config.should_track_command("GET"));
}

#[test]
fn testOverridesDefaults() {
    let attributes = assoc(&[("env", "test".into())]);
    let config = config(&[
        ("enabled", true.into()),
        ("enabled_metric_groups", names(&[metric_group::COMMAND])),
        ("hide_pubsub_channel_names", true.into()),
        ("hide_stream_names", true.into()),
        ("buckets_operation_duration", list(vals![0.1, 1])),
        ("custom_attributes", attributes.clone().into()),
    ]);
    assert!(config.is_enabled());
    assert!(config.is_group_enabled(metric_group::COMMAND));
    assert!(!config.is_group_enabled(metric_group::RESILIENCY));
    assert!(config.hides_pubsub_channel_names());
    assert!(config.hides_stream_names());
    assert_same(
        &list(vals![0.1, 1]),
        &config.buckets_operation_duration().clone().into(),
    );
    assert_eq!(&attributes, config.custom_attributes());
}

#[test]
fn testIncludeCommandsIsCaseInsensitiveAndWinsOverExclude() {
    let config = config(&[
        ("include_commands", names(&["get"])),
        ("exclude_commands", names(&["GET", "SET"])),
    ]);
    assert!(config.should_track_command("GET"));
    assert!(config.should_track_command("get"));
    assert!(!config.should_track_command("SET"));
    assert!(!config.should_track_command("DEL"));
}

#[test]
fn testExcludeCommands() {
    let config = config(&[("exclude_commands", names(&["debug"]))]);
    assert!(!config.should_track_command("DEBUG"));
    assert!(config.should_track_command("GET"));
}

#[rstest]
#[case::testThrowsOnUnknownOption("enable", true.into(), "Unknown metrics options: enable")]
#[case::testThrowsOnUnknownMetricGroup(
    "enabled_metric_groups",
    names(&[metric_group::COMMAND, "client-side-caching"]),
    "Unknown metric groups: client-side-caching"
)]
fn refuses_what_it_does_not_know(
    #[case] option: &str,
    #[case] value: Value,
    #[case] message: &str,
) {
    assert_throws(
        MetricsConfig::new(&assoc(&[(option, value)])),
        ExceptionClass::InvalidArgument,
        message,
    );
}

#[test]
fn testBuildAttributesAddsBaseAttributes() {
    let meter = Meter::new(Instruments::Recording);
    let collector = MetricsCollector::new(&meter, MetricsConfig::default());
    let attributes = collector.build_attributes(&assoc(&[("db.namespace", "0".into())]));
    assert_attributes(
        &[
            ("db.namespace", "0".into()),
            ("db.system.name", "redis".into()),
            ("redis.client.library", library()),
        ],
        &attributes,
    );
}

#[test]
fn testCustomAttributesWinOverBuiltInOnes() {
    let custom = assoc(&[("env", "test".into()), ("db.system.name", "other".into())]);
    let config = config(&[("custom_attributes", custom.into())]);
    let collector = MetricsCollector::new(&Meter::new(Instruments::Recording), config);
    let attributes = collector.build_attributes(&assoc(&[("db.namespace", "0".into())]));
    assert_attributes(
        &[
            ("env", "test".into()),
            ("db.system.name", "other".into()),
            ("db.namespace", "0".into()),
            ("redis.client.library", library()),
        ],
        &attributes,
    );
    assert_eq!(Value::from("test"), attribute(&attributes, "env"));
}

#[test]
fn testIsSingletonAndDisabledByDefault() {
    let _metrics = Metrics::disabled();
    assert!(!observability::is_enabled());
    assert!(observability::collector().is_none());
    assert!(!observability::force_flush());
}

#[test]
fn testInitWithDisabledMetricsKeepsObservabilityDisabled() {
    let _metrics = Metrics::disabled();
    observability::init(&OTelConfig::default());
    assert!(!observability::is_enabled());
}

/// The mock of the provider checks the name and the version of the meter.
#[test]
fn testInitCreatesCollectorFromGivenMeterProvider() {
    let _metrics = Metrics::disabled();
    let metrics = config(&[("enabled", true.into())]);
    let provider = Shared::new(Meter::new(Instruments::Recording));
    observability::init(&OTelConfig::new(Some(metrics.clone()), Some(provider)));
    assert!(observability::is_enabled());
    assert_eq!(&metrics, observability::collector().unwrap().config());
}

/// There is no global provider: nothing is exported without one.
#[test]
fn testInitFallsBackToGlobalMeterProvider() {
    let _metrics = Metrics::disabled();
    let metrics = config(&[("enabled", true.into())]);
    observability::init(&OTelConfig::new(Some(metrics), None));
    assert!(observability::is_enabled());
    assert!(!observability::force_flush());
}

#[test]
fn testInitReplacesPreviousConfiguration() {
    let _metrics = Metrics::disabled();
    let enabled = OTelConfig::new(Some(config(&[("enabled", true.into())])), None);
    observability::init(&enabled);
    let first = observability::collector().unwrap();
    observability::init(&enabled);
    let second = observability::collector().unwrap();
    assert!(!Shared::ptr_eq(&first, &second));
    observability::init(&OTelConfig::default());
    assert!(!observability::is_enabled());
}

#[test]
fn testShutdownFlushesProviderAndDisablesObservability() {
    let _metrics = Metrics::disabled();
    let meter = Meter::new(Instruments::Recording);
    observability::init(&OTelConfig::new(
        Some(config(&[("enabled", true.into())])),
        Some(Shared::new(meter.clone())),
    ));
    assert!(observability::force_flush());
    assert!(observability::shutdown());
    assert!(!observability::is_enabled());
    assert!(!observability::shutdown());
    assert_eq!(2, meter.flushes());
}
