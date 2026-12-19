//! The connected test of `JSON.GET` whose reply has its paths in any order.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/Json/JSONGET_Test.php

use crate::support::{redis_8, reply, vals};

#[test]
fn testReturnsJsonValuesArrayOnMultiplePathsProvided() {
    let Some((_lock, redis)) = redis_8() else {
        return;
    };
    let json = r#"{"key1":"value1","key2":{"key3":"value3"}}"#;
    reply(redis.call("jsonset", vals!["key", "$", json]));
    let paths = vals!["key", "", "", "", "$.key1", "$..key3"];
    let json = reply(redis.call("jsonget", paths)).to_php_string().unwrap();
    let json = json.to_string_lossy();
    assert!(json.contains(r#""$.key1":["value1"]"#), "{json}");
    assert!(json.contains(r#""$..key3":["value3"]"#), "{json}");
}
