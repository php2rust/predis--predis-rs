//! Port of tests/Predis/Configuration/Option/HimportTest.php.
//!
//! Upstream: predis/predis tests/Predis/Configuration/Option/HimportTest.php

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::himport::{FieldsetRegistry, HimportOptions, SharedHimportOptions};
use php2rs_predis_predis::options::OptionValue;
use php2rs_predis_predis::{ExceptionClass, Options};
use rstest::rstest;

use crate::mock_connection::Shared;
use crate::support::{assert_throws, assoc, is_same, list, vals};

fn with(himport: impl Into<OptionValue>) -> Options {
    Options::default().with("himport", himport)
}

fn with_array(himport: &[(&str, Value)]) -> Options {
    with(Value::Array(assoc(himport)))
}

#[track_caller]
fn filtered(options: &Options) -> &HimportOptions {
    options.himport().unwrap()
}

#[test]
fn testDefaultEnablesAutoPrepareWithEmptyRegistry() {
    let options = Options::default();
    let default = filtered(&options);
    assert!(default.is_auto_prepare_enabled());
    assert!(default.registry().all().is_empty());
}

#[test]
fn testFilterReturnsHimportOptionsInstanceAsIs() {
    let value = Shared::new(HimportOptions::new(FieldsetRegistry::new(), false));
    let options = with(OptionValue::Himport(SharedHimportOptions::clone(&value)));
    assert!(is_same(&value, options.himport().unwrap()));
}

#[rstest]
#[case::off(&[("auto_prepare", false.into())], false)]
#[case::on(&[("auto_prepare", true.into())], true)]
#[case::not_given(&[], true)]
fn testFilterReadsAutoPrepareFlag(
    #[case] given: &[(&str, Value)],
    #[case] expected: bool,
) {
    assert_eq!(
        expected,
        filtered(&with_array(given)).is_auto_prepare_enabled()
    );
}

#[test]
fn testFilterSeedsRegistryFromPreloadedFieldsets() {
    let users = vals!["name", "email", "age"];
    let orders = vals!["id", "total"];
    let fieldsets = assoc(&[
        ("users", list(users.clone())),
        ("orders", list(orders.clone())),
    ]);
    let options = with_array(&[("fieldsets", fieldsets.into())]);
    let registry = filtered(&options).registry();
    assert!(registry.has(b"users"));
    assert!(registry.has(b"orders"));
    assert_eq!(Some(PhpArray::list(users)), registry.get(b"users"));
    assert_eq!(Some(PhpArray::list(orders)), registry.get(b"orders"));
    assert!(filtered(&options).is_auto_prepare_enabled());
}

#[test]
fn testFilterAcceptsFieldsetsAndAutoPrepareTogether() {
    let fieldsets = assoc(&[("users", list(vals!["name"]))]);
    let options = with_array(&[
        ("fieldsets", fieldsets.into()),
        ("auto_prepare", false.into()),
    ]);
    assert!(filtered(&options).registry().has(b"users"));
    assert!(!filtered(&options).is_auto_prepare_enabled());
}

#[test]
fn testFilterPreservesFieldOrderVerbatim() {
    let fieldsets = assoc(&[("ordered", list(vals!["c", "a", "b"]))]);
    let options = with_array(&[("fieldsets", fieldsets.into())]);
    assert_eq!(
        Some(PhpArray::list(vals!["c", "a", "b"])),
        filtered(&options).registry().get(b"ordered")
    );
}

#[test]
fn testFilterThrowsOnNonArrayValue() {
    assert_throws(
        with("invalid").himport(),
        ExceptionClass::InvalidArgument,
        "",
    );
}

#[test]
fn testFilterThrowsWhenFieldsetsIsNotAMap() {
    assert_throws(
        with_array(&[("fieldsets", "invalid".into())]).himport(),
        ExceptionClass::InvalidArgument,
        "",
    );
}

#[test]
fn testFilterThrowsOnEmptyFieldList() {
    let fieldsets = assoc(&[("users", list(Vec::new()))]);
    assert_throws(
        with_array(&[("fieldsets", fieldsets.into())]).himport(),
        ExceptionClass::InvalidArgument,
        "Fieldset \"users\" must be a non-empty list of field names.",
    );
}
