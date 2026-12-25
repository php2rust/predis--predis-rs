//! Port of tests/Predis/Collection/Iterator/KeyspaceTest.php: the mock client's
//! `scan` gives the replies that the test expects.
//!
//! Upstream: predis/predis tests/Predis/Collection/Iterator/KeyspaceTest.php

use php2rs_compatibility_tools::value::{Key, Value};
use php2rs_predis_predis::collection::iterator::CursorBasedIterator;

use crate::scan_client::ScanClient;
use crate::support::{assert_same, keyed, list};

#[test]
fn testThrowsExceptionOnMissingCommand() {
    let client = ScanClient::without_commands();
    let error = CursorBasedIterator::keyspace(&client, Value::Null, Value::Null).unwrap_err();
    assert!(
        error.class.is_a("Predis\\NotSupportedException"),
        "{error:?}"
    );
    assert!(
        error
            .message
            .contains("'SCAN' is not supported by the current command factory."),
        "{error:?}"
    );
}

#[test]
fn testIterationWithNoResults() {
    let client = ScanClient::new(
        "scan",
        vec![(
            vec![Value::Int(0), list(vec![])],
            list(vec![Value::Int(0), list(vec![])]),
        )],
    );
    let mut iterator = CursorBasedIterator::keyspace(&client, Value::Null, Value::Null).unwrap();
    iterator.rewind().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationOnSingleFetch() {
    let client = ScanClient::new(
        "scan",
        vec![(
            vec![Value::Int(0), list(vec![])],
            list(vec![
                Value::Int(0),
                list(vec![
                    Value::from("key:1st"),
                    Value::from("key:2nd"),
                    Value::from("key:3rd"),
                ]),
            ]),
        )],
    );
    let mut iterator = CursorBasedIterator::keyspace(&client, Value::Null, Value::Null).unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("key:1st"), iterator.current());
    assert_eq!(&Key::Int(0), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("key:2nd"), iterator.current());
    assert_eq!(&Key::Int(1), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("key:3rd"), iterator.current());
    assert_eq!(&Key::Int(2), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationOnMultipleFetches() {
    let client = ScanClient::new(
        "scan",
        vec![
            (
                vec![Value::Int(0), list(vec![])],
                list(vec![
                    Value::Int(2),
                    list(vec![Value::from("key:1st"), Value::from("key:2nd")]),
                ]),
            ),
            (
                vec![Value::Int(2), list(vec![])],
                list(vec![Value::Int(0), list(vec![Value::from("key:3rd")])]),
            ),
        ],
    );
    let mut iterator = CursorBasedIterator::keyspace(&client, Value::Null, Value::Null).unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("key:1st"), iterator.current());
    assert_eq!(&Key::Int(0), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("key:2nd"), iterator.current());
    assert_eq!(&Key::Int(1), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("key:3rd"), iterator.current());
    assert_eq!(&Key::Int(2), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationOnMultipleFetchesAndHoleInFirstFetch() {
    let client = ScanClient::new(
        "scan",
        vec![
            (
                vec![Value::Int(0), list(vec![])],
                list(vec![Value::Int(4), list(vec![])]),
            ),
            (
                vec![Value::Int(4), list(vec![])],
                list(vec![
                    Value::Int(0),
                    list(vec![Value::from("key:1st"), Value::from("key:2nd")]),
                ]),
            ),
        ],
    );
    let mut iterator = CursorBasedIterator::keyspace(&client, Value::Null, Value::Null).unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("key:1st"), iterator.current());
    assert_eq!(&Key::Int(0), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("key:2nd"), iterator.current());
    assert_eq!(&Key::Int(1), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationOnMultipleFetchesAndHoleInMidFetch() {
    let client = ScanClient::new(
        "scan",
        vec![
            (
                vec![Value::Int(0), list(vec![])],
                list(vec![
                    Value::Int(2),
                    list(vec![Value::from("key:1st"), Value::from("key:2nd")]),
                ]),
            ),
            (
                vec![Value::Int(2), list(vec![])],
                list(vec![Value::Int(5), list(vec![])]),
            ),
            (
                vec![Value::Int(5), list(vec![])],
                list(vec![Value::Int(0), list(vec![Value::from("key:3rd")])]),
            ),
        ],
    );
    let mut iterator = CursorBasedIterator::keyspace(&client, Value::Null, Value::Null).unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("key:1st"), iterator.current());
    assert_eq!(&Key::Int(0), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("key:2nd"), iterator.current());
    assert_eq!(&Key::Int(1), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("key:3rd"), iterator.current());
    assert_eq!(&Key::Int(2), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationWithOptionMatch() {
    let client = ScanClient::new(
        "scan",
        vec![(
            vec![
                Value::Int(0),
                keyed(vec![(Key::from("MATCH"), Value::from("key:*"))]),
            ],
            list(vec![
                Value::Int(0),
                list(vec![Value::from("key:1st"), Value::from("key:2nd")]),
            ]),
        )],
    );
    let mut iterator =
        CursorBasedIterator::keyspace(&client, Value::from("key:*"), Value::Null).unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("key:1st"), iterator.current());
    assert_eq!(&Key::Int(0), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("key:2nd"), iterator.current());
    assert_eq!(&Key::Int(1), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationWithOptionMatchOnMultipleFetches() {
    let client = ScanClient::new(
        "scan",
        vec![
            (
                vec![
                    Value::Int(0),
                    keyed(vec![(Key::from("MATCH"), Value::from("key:*"))]),
                ],
                list(vec![Value::Int(1), list(vec![Value::from("key:1st")])]),
            ),
            (
                vec![
                    Value::Int(1),
                    keyed(vec![(Key::from("MATCH"), Value::from("key:*"))]),
                ],
                list(vec![Value::Int(0), list(vec![Value::from("key:2nd")])]),
            ),
        ],
    );
    let mut iterator =
        CursorBasedIterator::keyspace(&client, Value::from("key:*"), Value::Null).unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("key:1st"), iterator.current());
    assert_eq!(&Key::Int(0), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("key:2nd"), iterator.current());
    assert_eq!(&Key::Int(1), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationWithOptionCount() {
    let client = ScanClient::new(
        "scan",
        vec![(
            vec![
                Value::Int(0),
                keyed(vec![(Key::from("COUNT"), Value::Int(2))]),
            ],
            list(vec![
                Value::Int(0),
                list(vec![Value::from("key:1st"), Value::from("key:2nd")]),
            ]),
        )],
    );
    let mut iterator = CursorBasedIterator::keyspace(&client, Value::Null, Value::Int(2)).unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("key:1st"), iterator.current());
    assert_eq!(&Key::Int(0), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("key:2nd"), iterator.current());
    assert_eq!(&Key::Int(1), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationWithOptionCountOnMultipleFetches() {
    let client = ScanClient::new(
        "scan",
        vec![
            (
                vec![
                    Value::Int(0),
                    keyed(vec![(Key::from("COUNT"), Value::Int(1))]),
                ],
                list(vec![Value::Int(1), list(vec![Value::from("key:1st")])]),
            ),
            (
                vec![
                    Value::Int(1),
                    keyed(vec![(Key::from("COUNT"), Value::Int(1))]),
                ],
                list(vec![Value::Int(0), list(vec![Value::from("key:2nd")])]),
            ),
        ],
    );
    let mut iterator = CursorBasedIterator::keyspace(&client, Value::Null, Value::Int(1)).unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("key:1st"), iterator.current());
    assert_eq!(&Key::Int(0), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("key:2nd"), iterator.current());
    assert_eq!(&Key::Int(1), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationWithOptionsMatchAndCount() {
    let client = ScanClient::new(
        "scan",
        vec![(
            vec![
                Value::Int(0),
                keyed(vec![
                    (Key::from("MATCH"), Value::from("key:*")),
                    (Key::from("COUNT"), Value::Int(2)),
                ]),
            ],
            list(vec![
                Value::Int(0),
                list(vec![Value::from("key:1st"), Value::from("key:2nd")]),
            ]),
        )],
    );
    let mut iterator =
        CursorBasedIterator::keyspace(&client, Value::from("key:*"), Value::Int(2)).unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("key:1st"), iterator.current());
    assert_eq!(&Key::Int(0), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("key:2nd"), iterator.current());
    assert_eq!(&Key::Int(1), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationWithOptionsMatchAndCountOnMultipleFetches() {
    let client = ScanClient::new(
        "scan",
        vec![
            (
                vec![
                    Value::Int(0),
                    keyed(vec![
                        (Key::from("MATCH"), Value::from("key:*")),
                        (Key::from("COUNT"), Value::Int(1)),
                    ]),
                ],
                list(vec![Value::Int(1), list(vec![Value::from("key:1st")])]),
            ),
            (
                vec![
                    Value::Int(1),
                    keyed(vec![
                        (Key::from("MATCH"), Value::from("key:*")),
                        (Key::from("COUNT"), Value::Int(1)),
                    ]),
                ],
                list(vec![Value::Int(0), list(vec![Value::from("key:2nd")])]),
            ),
        ],
    );
    let mut iterator =
        CursorBasedIterator::keyspace(&client, Value::from("key:*"), Value::Int(1)).unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("key:1st"), iterator.current());
    assert_eq!(&Key::Int(0), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("key:2nd"), iterator.current());
    assert_eq!(&Key::Int(1), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationRewindable() {
    let client = ScanClient::new(
        "scan",
        vec![
            (
                vec![Value::Int(0), list(vec![])],
                list(vec![
                    Value::Int(0),
                    list(vec![Value::from("key:1st"), Value::from("key:2nd")]),
                ]),
            ),
            (
                vec![Value::Int(0), list(vec![])],
                list(vec![
                    Value::Int(0),
                    list(vec![Value::from("key:1st"), Value::from("key:2nd")]),
                ]),
            ),
        ],
    );
    let mut iterator = CursorBasedIterator::keyspace(&client, Value::Null, Value::Null).unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("key:1st"), iterator.current());
    assert_eq!(&Key::Int(0), iterator.key());
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("key:1st"), iterator.current());
    assert_eq!(&Key::Int(0), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_eq!(&Key::Int(1), iterator.key());
    assert_same(&Value::from("key:2nd"), iterator.current());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}
