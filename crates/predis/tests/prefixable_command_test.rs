//! Port of tests/Predis/Command/PrefixableCommandTest.php.
//!
//! Upstream: predis/predis tests/Predis/Command/PrefixableCommandTest.php

use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use php2rs_predis_predis::command::keys;
use rstest::rstest;

use crate::support::{assert_same, list, vals};

/// Arguments with a gap in their indexes: those that `unset()` leaves.
fn with_gap(arguments: Vec<Value>, last: i64, value: &str) -> PhpArray {
    let mut arguments = PhpArray::list(arguments);
    arguments.insert(Key::Int(last), Value::from(value));
    arguments
}

#[track_caller]
fn assert_prefixed(
    prefix_keys: impl FnOnce(&mut PhpArray, &[u8]),
    mut arguments: PhpArray,
    expected: Vec<Value>,
) {
    prefix_keys(&mut arguments, b"prefix:");
    assert_same(&list(expected), &Value::Array(arguments));
}

#[test]
fn testApplyPrefixForAllArguments() {
    let expected = vals!["prefix:arg1", "prefix:arg2", "prefix:arg3"];
    let arguments = PhpArray::list(vals!["arg1", "arg2", "arg3"]);
    assert_prefixed(keys::all, arguments, expected);
}

#[rstest]
#[case::with_empty_arguments(vals![], vals![])]
#[case::with_non_empty_arguments(
    vals!["arg1", "arg2", "arg3"],
    vals!["prefix:arg1", "arg2", "arg3"]
)]
fn testApplyPrefixForFirstArgument(#[case] arguments: Vec<Value>, #[case] expected: Vec<Value>) {
    assert_prefixed(keys::first, PhpArray::list(arguments), expected);
}

#[rstest]
#[case::with_empty_arguments(vals![], vals![])]
#[case::with_non_empty_arguments(
    vals!["arg1", "arg2", "arg3", "arg4"],
    vals!["prefix:arg1", "arg2", "prefix:arg3", "arg4"]
)]
fn testApplyPrefixForInterleavedArgument(
    #[case] arguments: Vec<Value>,
    #[case] expected: Vec<Value>,
) {
    assert_prefixed(keys::interleaved, PhpArray::list(arguments), expected);
}

#[rstest]
#[case::with_empty_arguments(vals![], vals![])]
#[case::with_non_empty_arguments(
    vals!["arg1", "arg2", "arg3", "arg4"],
    vals!["prefix:arg1", "prefix:arg2", "prefix:arg3", "arg4"]
)]
fn testApplyPrefixSkippingLastArgument(
    #[case] arguments: Vec<Value>,
    #[case] expected: Vec<Value>,
) {
    assert_prefixed(keys::skipping_last, PhpArray::list(arguments), expected);
}

#[rstest]
#[case::with_empty_arguments(vals![], vals![])]
#[case::with_non_empty_arguments(
    vals!["arg1", "arg2", "arg3", "arg4"],
    vals!["arg1", "prefix:arg2", "prefix:arg3", "prefix:arg4"]
)]
fn testApplyPrefixSkippingFirstArgument(
    #[case] arguments: Vec<Value>,
    #[case] expected: Vec<Value>,
) {
    assert_prefixed(keys::skipping_first, PhpArray::list(arguments), expected);
}

#[rstest]
#[case::with_empty_arguments(PhpArray::new(), vals![])]
#[case::with_one_argument(PhpArray::list(vals!["arg1"]), vals!["prefix:arg1"])]
#[case::with_trailing_arguments(
    PhpArray::list(vals!["arg1", "arg2", "arg3"]),
    vals!["prefix:arg1", "prefix:arg2", "arg3"]
)]
#[case::with_gaps_in_indexes(
    with_gap(vals!["arg1", "arg2"], 3, "arg3"),
    vals!["prefix:arg1", "prefix:arg2", "arg3"]
)]
fn testApplyPrefixForFirstTwoArguments(#[case] arguments: PhpArray, #[case] expected: Vec<Value>) {
    assert_prefixed(keys::first_two, arguments, expected);
}

#[rstest]
#[case::with_empty_arguments(PhpArray::new(), 0, vals![])]
#[case::with_numkeys_first(
    PhpArray::list(vals![2_i64, "key1", "key2", "LIMIT", 10_i64]),
    0,
    vals![2_i64, "prefix:key1", "prefix:key2", "LIMIT", 10_i64]
)]
#[case::with_numkeys_after_another_argument(
    PhpArray::list(vals!["script", 1_i64, "key1", "arg1"]),
    1,
    vals!["script", 1_i64, "prefix:key1", "arg1"]
)]
#[case::with_numkeys_exceeding_arguments(
    PhpArray::list(vals![3_i64, "key1", "key2"]),
    0,
    vals![3_i64, "prefix:key1", "prefix:key2"]
)]
#[case::with_gaps_in_indexes(
    with_gap(vals![2_i64, "key1", "key2"], 4, "APPROX"),
    0,
    vals![2_i64, "prefix:key1", "prefix:key2", "APPROX"]
)]
fn testApplyPrefixForNumkeysArguments(
    #[case] arguments: PhpArray,
    #[case] numkeys_offset: i64,
    #[case] expected: Vec<Value>,
) {
    let numkeys = |arguments: &mut PhpArray, prefix: &[u8]| {
        keys::numkeys(arguments, prefix, numkeys_offset);
    };
    assert_prefixed(numkeys, arguments, expected);
}
