//! The connected test of `HRANDFIELD` whose reply is random.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/HRANDFIELD_Test.php

use rstest::rstest;

use crate::support::{redis_8, reply, vals};

#[rstest]
#[case::one_field_without_values(1, false, &["key1", "key2", "key3"])]
#[case::one_field_with_values(1, true, &["key1", "value1", "key2", "value2", "key3", "value3"])]
#[case::multiple_fields_without_values(2, false, &["key1", "key2", "key3"])]
#[case::multiple_fields_with_values(2, true, &["key1", "value1", "key2", "value2", "key3", "value3"])]
#[case::multiple_fields_allows_same_fields(-2, false, &["key1", "key2", "key3"])]
fn testReturnsRandomFieldsFromHash(
    #[case] count: i64,
    #[case] with_values: bool,
    #[case] expected: &[&str],
) {
    let Some((_lock, redis)) = redis_8() else {
        return;
    };
    let pairs = vals!["key", "key1", "value1", "key2", "value2", "key3", "value3"];
    reply(redis.call("hset", pairs));
    let fields = reply(redis.call("hrandfield", vals!["key", count, with_values]));
    let fields = fields.as_array().expect("an array");
    assert!(!fields.is_empty());
    // OneOfConstraint asks for one of them only.
    for field in fields.values() {
        let field = field
            .to_php_string()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert!(expected.contains(&field.as_str()), "{field}");
    }
}

/// Upstream uses `getClient()` in this test too.
#[test]
fn testReturnsRandomFieldsFromHashResp3() {
    let Some((_lock, redis)) = redis_8() else {
        return;
    };
    let pairs = vals!["key", "key1", "value1", "key2", "value2", "key3", "value3"];
    reply(redis.call("hset", pairs));
    let field = reply(redis.call("hrandfield", vals!["key"]));
    assert!(vals!["key1", "key2", "key3"].contains(&field), "{field:?}");
}
