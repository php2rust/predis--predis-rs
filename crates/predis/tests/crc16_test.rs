//! Port of tests/Predis/Cluster/Hash/CRC16Test.php.
//!
//! Upstream: predis/predis tests/Predis/Cluster/Hash/CRC16Test.php

use php2rs_compatibility_tools::value::Value;
use php2rs_predis_predis::cluster::{Crc16, HashGenerator as _};

#[test]
fn testHashGeneration() {
    let expected = [
        58359, 62422, 50101, 54164, 41843, 45906, 33585, 37648, 25343, 29406,
    ];
    for (i, hash) in expected.into_iter().enumerate() {
        let key = format!("key:00{i}");
        assert_eq!(hash, Crc16.hash(key.as_bytes()), "{key}");
    }
}

#[test]
fn testHashGenerationWithIntegerValues() {
    // `(string) $value`
    let hash = |value: i64| Crc16.hash(Value::Int(value).to_php_string().unwrap().as_bytes());
    assert_eq!(13907, hash(0));
    assert_eq!(55177, hash(1234));
}
