//! Port of tests/Predis/Configuration/Option/ExceptionsTest.php.
//!
//! Upstream: predis/predis tests/Predis/Configuration/Option/ExceptionsTest.php

use php_value::Value;
use php_value::object::StdClass;
use predis::Options;
use predis::options::OptionValue;
use rstest::rstest;

#[test]
fn testDefaultOptionValue() {
    let default = Options::default().default_of("exceptions").unwrap();
    assert!(matches!(default, OptionValue::Value(Value::Bool(true))));
}

#[rstest]
#[case::testAcceptsDifferentValuesAndFiltersThemAsBooleans(&[
    (Value::Null, false),
    (true.into(), true),
    (false.into(), false),
    (1_i64.into(), true),
    (0_i64.into(), false),
    ("true".into(), true),
    ("false".into(), false),
    ("on".into(), true),
    ("off".into(), false),
])]
#[case::testReturnsFalesOnValuesNotParsableAsBooleans(&[
    (Value::new_object(StdClass::default()), false),
    ("invalid".into(), false),
])]
fn is_a_boolean(#[case] values: &[(Value, bool)]) {
    for (value, expected) in values {
        let options = Options::default().with("exceptions", value.clone());
        let actual = options.get("exceptions").unwrap();
        assert!(
            matches!(actual, OptionValue::Value(Value::Bool(actual)) if actual == expected),
            "{value:?}: {actual:?}"
        );
        assert_eq!(*expected, options.exceptions());
    }
}
