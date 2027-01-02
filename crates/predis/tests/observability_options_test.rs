//! Port of the tests of the options `otel_config` and `upstream_driver`.
//!
//! Upstream: predis/predis tests/Predis/Configuration/Option/OTelConfigTest.php tests/Predis/Configuration/Option/UpstreamDriverTest.php

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::observability::{MetricsConfig, OTelConfig, SharedOTelConfig};
use php2rs_predis_predis::options::OptionValue;
use php2rs_predis_predis::{Exception, ExceptionClass, Options};
use rstest::rstest;

use crate::mock_connection::Shared;
use crate::support::{assert_throws, assoc, list, vals};

const NULL: OptionValue = OptionValue::Value(Value::Null);

fn with(name: &str, value: impl Into<OptionValue>) -> Result<OptionValue, Exception> {
    Options::default().with(name, value).get(name).cloned()
}

#[track_caller]
fn assert_string(expected: &str, actual: Result<OptionValue, Exception>) {
    let OptionValue::Value(Value::String(actual)) = actual.unwrap() else {
        panic!("not a string");
    };
    assert_eq!(expected.as_bytes(), actual.as_bytes());
}

#[rstest]
#[case::otel_config("otel_config", NULL)]
#[case::upstream_driver("upstream_driver", "".into())]
fn testDefaultOptionValue(#[case] name: &str, #[case] expected: OptionValue) {
    let default = Options::default().default_of(name).unwrap();
    let (OptionValue::Value(expected), OptionValue::Value(default)) = (expected, default) else {
        panic!("not a value");
    };
    assert!(expected.identical(&default));
}

#[test]
fn testAcceptsConfigurationInstance() {
    let attributes = assoc(&[("tenant", "a".into())]);
    let metrics = MetricsConfig::new(&assoc(&[("custom_attributes", attributes.into())]));
    let config: SharedOTelConfig = Shared::new(OTelConfig::new(Some(metrics.unwrap()), None));
    let given = OptionValue::OTelConfig(SharedOTelConfig::clone(&config));
    let filtered = with("otel_config", given).unwrap();
    assert!(matches!(filtered, OptionValue::OTelConfig(found) if Shared::ptr_eq(&config, &found)));
    let filtered = with("otel_config", NULL).unwrap();
    assert!(matches!(filtered, OptionValue::Value(Value::Null)));
}

#[test]
fn testIsExposedByOptionsContainer() {
    let none = Options::new(&PhpArray::new());
    let none = none.get("otel_config").unwrap();
    assert!(matches!(none, OptionValue::Value(Value::Null)));
    let config: SharedOTelConfig = Shared::new(OTelConfig::default());
    let options = Options::default().with(
        "otel_config",
        OptionValue::OTelConfig(SharedOTelConfig::clone(&config)),
    );
    let found = options.get("otel_config").unwrap();
    assert!(matches!(found, OptionValue::OTelConfig(found) if Shared::ptr_eq(&config, found)));
}

#[rstest]
#[case::otel_config(
    "otel_config",
    assoc(&[("custom_attributes", assoc(&[("tenant", "a".into())]).into())]).into(),
    "Invalid value for the otel_config option"
)]
#[case::upstream_driver(
    "upstream_driver",
    123.into(),
    "UpstreamDriver option expects a string or an array of strings"
)]
fn testThrowsExceptionOnInvalidValue(
    #[case] name: &str,
    #[case] value: Value,
    #[case] message: &str,
) {
    assert_throws(with(name, value), ExceptionClass::InvalidArgument, message);
}

#[test]
fn testAcceptsString() {
    assert_string(
        "laravel_v11.0.0",
        with("upstream_driver", "laravel_v11.0.0"),
    );
}

#[test]
fn testAcceptsArrayAndNormalizesToString() {
    let names = list(vals!["laravel_v11.0.0", "my-app_v1.0.0"]);
    assert_string(
        "laravel_v11.0.0;my-app_v1.0.0",
        with("upstream_driver", names),
    );
}

#[test]
fn testAcceptsEmptyArray() {
    assert_string("", with("upstream_driver", list(Vec::new())));
}
