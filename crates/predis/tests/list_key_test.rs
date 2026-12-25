//! Port of tests/Predis/Collection/Iterator/ListKeyTest.php: the mock client's
//! `lrange` gives the replies that the test expects.
//!
//! Upstream: predis/predis tests/Predis/Collection/Iterator/ListKeyTest.php

use php2rs_compatibility_tools::value::Value;
use php2rs_predis_predis::collection::iterator::ListKey;

use crate::scan_client::ScanClient;
use crate::support::{assert_same, list};

#[test]
fn testThrowsExceptionOnMissingCommand() {
    let client = ScanClient::without_commands();
    let error = ListKey::new(&client, Value::from("key:list"), &Value::Int(10)).unwrap_err();
    assert!(
        error.class.is_a("Predis\\NotSupportedException"),
        "{error:?}"
    );
    assert!(
        error
            .message
            .contains("'LRANGE' is not supported by the current command factory."),
        "{error:?}"
    );
}

#[test]
fn testIterationWithNoResults() {
    let client = ScanClient::new(
        "lrange",
        vec![(
            vec![Value::from("key:list"), Value::Int(0), Value::Int(9)],
            list(vec![]),
        )],
    );
    let mut iterator = ListKey::new(&client, Value::from("key:list"), &Value::Int(10)).unwrap();
    iterator.rewind().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationOnSingleFetch() {
    let client = ScanClient::new(
        "lrange",
        vec![(
            vec![Value::from("key:list"), Value::Int(0), Value::Int(9)],
            list(vec![
                Value::from("item:1"),
                Value::from("item:2"),
                Value::from("item:3"),
            ]),
        )],
    );
    let mut iterator = ListKey::new(&client, Value::from("key:list"), &Value::Int(10)).unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("item:1"), iterator.current());
    assert_eq!(0, iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("item:2"), iterator.current());
    assert_eq!(1, iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("item:3"), iterator.current());
    assert_eq!(2, iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationOnMultipleFetches() {
    let client = ScanClient::new(
        "lrange",
        vec![
            (
                vec![Value::from("key:list"), Value::Int(0), Value::Int(9)],
                list(vec![
                    Value::from("item:1"),
                    Value::from("item:2"),
                    Value::from("item:3"),
                    Value::from("item:4"),
                    Value::from("item:5"),
                    Value::from("item:6"),
                    Value::from("item:7"),
                    Value::from("item:8"),
                    Value::from("item:9"),
                    Value::from("item:10"),
                ]),
            ),
            (
                vec![Value::from("key:list"), Value::Int(10), Value::Int(19)],
                list(vec![Value::from("item:11"), Value::from("item:12")]),
            ),
        ],
    );
    let mut iterator = ListKey::new(&client, Value::from("key:list"), &Value::Int(10)).unwrap();
    iterator.rewind().unwrap();
    for i in 1..=12_i64 {
        assert!(iterator.valid());
        assert_same(&Value::from(format!("item:{i}")), iterator.current());
        assert_eq!(i - 1, iterator.key());
        iterator.advance().unwrap();
    }
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testThrowsExceptionOnConstructorWithNonIntegerCountParameter() {
    let client = ScanClient::new("lrange", Vec::new());
    let error = ListKey::new(&client, Value::from("key:list"), &Value::from("wrong")).unwrap_err();
    assert!(error.class.is_a("InvalidArgumentException"), "{error:?}");
    assert!(
        error
            .message
            .contains("The $count argument must be a positive integer"),
        "{error:?}"
    );
}

#[test]
fn testThrowsExceptionOnConstructorWithNegativeCountParameter() {
    let client = ScanClient::new("lrange", Vec::new());
    let error = ListKey::new(&client, Value::from("key:list"), &Value::from("wrong")).unwrap_err();
    assert!(error.class.is_a("InvalidArgumentException"), "{error:?}");
    assert!(
        error
            .message
            .contains("The $count argument must be a positive integer"),
        "{error:?}"
    );
}

#[test]
fn testIterationWithCountParameter() {
    let client = ScanClient::new(
        "lrange",
        vec![(
            vec![Value::from("key:list"), Value::Int(0), Value::Int(4)],
            list(vec![Value::from("item:1"), Value::from("item:2")]),
        )],
    );
    let mut iterator = ListKey::new(&client, Value::from("key:list"), &Value::Int(5)).unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("item:1"), iterator.current());
    assert_eq!(0, iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("item:2"), iterator.current());
    assert_eq!(1, iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationWithCountParameterOnMultipleFetches() {
    let client = ScanClient::new(
        "lrange",
        vec![
            (
                vec![Value::from("key:list"), Value::Int(0), Value::Int(1)],
                list(vec![Value::from("item:1"), Value::from("item:2")]),
            ),
            (
                vec![Value::from("key:list"), Value::Int(2), Value::Int(3)],
                list(vec![Value::from("item:3")]),
            ),
        ],
    );
    let mut iterator = ListKey::new(&client, Value::from("key:list"), &Value::Int(2)).unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("item:1"), iterator.current());
    assert_eq!(0, iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("item:2"), iterator.current());
    assert_eq!(1, iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("item:3"), iterator.current());
    assert_eq!(2, iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationRewindable() {
    let client = ScanClient::new(
        "lrange",
        vec![
            (
                vec![Value::from("key:list"), Value::Int(0), Value::Int(9)],
                list(vec![Value::from("item:1"), Value::from("item:2")]),
            ),
            (
                vec![Value::from("key:list"), Value::Int(0), Value::Int(9)],
                list(vec![Value::from("item:1"), Value::from("item:2")]),
            ),
        ],
    );
    let mut iterator = ListKey::new(&client, Value::from("key:list"), &Value::Int(10)).unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("item:1"), iterator.current());
    assert_eq!(0, iterator.key());
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("item:1"), iterator.current());
    assert_eq!(0, iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_eq!(1, iterator.key());
    assert_same(&Value::from("item:2"), iterator.current());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}
