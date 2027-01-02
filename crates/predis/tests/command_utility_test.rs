//! Port of the tests of the helpers of the command classes.
//!
//! Upstream: predis/predis tests/Predis/Command/Utils/CommandUtilityTest.php tests/Predis/Command/Utils/VectorUtilityTest.php

use php2rs_compatibility_tools::value::json::decode_assoc;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, ops};
use php2rs_predis_predis::ExceptionClass;
use php2rs_predis_predis::command::utility::{
    Pair, array_to_dictionary, dictionary_to_array, to_array, to_blob, xxh3_hash,
};
use rstest::rstest;

use crate::recording::array;
use crate::support::{assert_same, assert_throws, assoc, vals};

/// The callback of the provider: `[$key, (float) $value]`.
#[expect(clippy::needless_pass_by_value, reason = "the type of the callback")]
fn float(key: Value, value: Value) -> (Value, Value) {
    (key, Value::Float(ops::to_float(&value)))
}

#[rstest]
#[case::without_nesting_arrays(
    r#"["key1", "value1", "key2", "value2", "key3", "value3"]"#,
    r#"{"key1": "value1", "key2": "value2", "key3": "value3"}"#,
    None,
    true
)]
#[case::with_nesting_arrays(
    r#"["key1", ["key2", ["key3", "value3"]]]"#,
    r#"{"key1": {"key2": {"key3": "value3"}}}"#,
    None,
    true
)]
#[case::with_callback_applied(
    r#"["key1", ["key2", ["key3", "0.1"]]]"#,
    r#"{"key1": {"key2": {"key3": 0.1}}}"#,
    Some(float as Pair),
    true
)]
#[case::with_non_recursive_approach(
    r#"["key1", ["key2", ["key3", "0.1"]]]"#,
    r#"{"key1": ["key2", ["key3", "0.1"]]}"#,
    Some(float as Pair),
    false
)]
fn testArrayToDictionary(
    #[case] actual: &str,
    #[case] expected: &str,
    #[case] callback: Option<Pair>,
    #[case] recursive: bool,
) {
    let [actual, expected] =
        [actual, expected].map(|json| decode_assoc(json.as_bytes(), 512, false).unwrap());
    let dictionary = array_to_dictionary(array(&actual), callback, recursive);
    assert_same(&expected, &dictionary.unwrap().into());
}

#[test]
fn testArrayToDictionaryThrowsExceptionOnOddNumberOfElements() {
    let array = PhpArray::list(vals!["key1", "value1", "key1"]);
    assert_throws(
        array_to_dictionary(&array, None, true),
        ExceptionClass::UnexpectedValue,
        "Array must have an even number of arguments",
    );
}

#[test]
fn testXXH3Hash() {
    let hash = xxh3_hash(b"value").unwrap();
    assert_eq!("87d57e269b9df0f0", hash.to_string_lossy());
}

#[test]
fn testDictionaryToArray() {
    let dictionary = assoc(&[
        ("key1", "value1".into()),
        ("key2", "value2".into()),
        ("key3", "value3".into()),
    ]);
    let expected = PhpArray::list(vals!["key1", "value1", "key2", "value2", "key3", "value3"]);
    assert_same(&expected.into(), &dictionary_to_array(&dictionary).into());
}

const VECTOR: [f64; 3] = [0.1, 0.2, 0.3];

/// The components as `pack('f*', 0.1, 0.2, 0.3)` rounds them.
const ROUNDED: [f32; 3] = [0.1, 0.2, 0.3];

#[test]
fn testToBlob() {
    let expected: Vec<u8> = ROUNDED.into_iter().flat_map(f32::to_ne_bytes).collect();
    assert_eq!(expected, to_blob(&VECTOR));
}

#[test]
fn testToArray() {
    let expected = (1_i64..).zip(ROUNDED);
    let expected = expected.map(|(key, part)| (Key::Int(key), Value::Float(part.into())));
    let expected: PhpArray = expected.collect();
    assert_same(&expected.into(), &to_array(&to_blob(&VECTOR)).into());
}
