//! Port of tests/Predis/Collection/Iterator/HashKeyTest.php: the mock client's
//! `hscan` gives the replies that the test expects.
//!
//! Upstream: predis/predis tests/Predis/Collection/Iterator/HashKeyTest.php

use php2rs_compatibility_tools::value::{Key, Value};
use php2rs_predis_predis::collection::iterator::{CursorBasedIterator, Scan};

use crate::scan_client::ScanClient;
use crate::support::{assert_same, keyed, list};

#[test]
fn testThrowsExceptionOnMissingCommand() {
    let client = ScanClient::without_commands();
    let error = CursorBasedIterator::new(
        &client,
        Scan::Hash(Value::from("key:hash")),
        Value::Null,
        Value::Null,
    )
    .unwrap_err();
    assert!(
        error.class.is_a("Predis\\NotSupportedException"),
        "{error:?}"
    );
    assert!(
        error
            .message
            .contains("'HSCAN' is not supported by the current command factory."),
        "{error:?}"
    );
}

#[test]
fn testIterationWithNoResults() {
    let client = ScanClient::new(
        "hscan",
        vec![(
            vec![Value::from("key:hash"), Value::Int(0), list(vec![])],
            list(vec![Value::Int(0), list(vec![])]),
        )],
    );
    let mut iterator = CursorBasedIterator::new(
        &client,
        Scan::Hash(Value::from("key:hash")),
        Value::Null,
        Value::Null,
    )
    .unwrap();
    iterator.rewind().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationWithIntegerFields() {
    let client = ScanClient::new(
        "hscan",
        vec![(
            vec![Value::from("key:hash"), Value::Int(0), list(vec![])],
            list(vec![
                Value::Int(0),
                keyed(vec![
                    (Key::Int(1), Value::from("a")),
                    (Key::Int(2), Value::from("b")),
                    (Key::Int(3), Value::Int(100)),
                    (Key::from("foo"), Value::from("bar")),
                ]),
            ]),
        )],
    );
    let mut iterator = CursorBasedIterator::new(
        &client,
        Scan::Hash(Value::from("key:hash")),
        Value::Null,
        Value::Null,
    )
    .unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("a"), iterator.current());
    assert_eq!(&Key::Int(1), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("b"), iterator.current());
    assert_eq!(&Key::Int(2), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Int(100), iterator.current());
    assert_eq!(&Key::Int(3), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("bar"), iterator.current());
    assert_eq!(&Key::from("foo"), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationOnSingleFetch() {
    let client = ScanClient::new(
        "hscan",
        vec![(
            vec![Value::from("key:hash"), Value::Int(0), list(vec![])],
            list(vec![
                Value::Int(0),
                keyed(vec![
                    (Key::from("field:1st"), Value::from("value:1st")),
                    (Key::from("field:2nd"), Value::from("value:2nd")),
                    (Key::from("field:3rd"), Value::from("value:3rd")),
                ]),
            ]),
        )],
    );
    let mut iterator = CursorBasedIterator::new(
        &client,
        Scan::Hash(Value::from("key:hash")),
        Value::Null,
        Value::Null,
    )
    .unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("value:1st"), iterator.current());
    assert_eq!(&Key::from("field:1st"), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("value:2nd"), iterator.current());
    assert_eq!(&Key::from("field:2nd"), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("value:3rd"), iterator.current());
    assert_eq!(&Key::from("field:3rd"), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationOnMultipleFetches() {
    let client = ScanClient::new(
        "hscan",
        vec![
            (
                vec![Value::from("key:hash"), Value::Int(0), list(vec![])],
                list(vec![
                    Value::Int(2),
                    keyed(vec![
                        (Key::from("field:1st"), Value::from("value:1st")),
                        (Key::from("field:2nd"), Value::from("value:2nd")),
                    ]),
                ]),
            ),
            (
                vec![Value::from("key:hash"), Value::Int(2), list(vec![])],
                list(vec![
                    Value::Int(0),
                    keyed(vec![(Key::from("field:3rd"), Value::from("value:3rd"))]),
                ]),
            ),
        ],
    );
    let mut iterator = CursorBasedIterator::new(
        &client,
        Scan::Hash(Value::from("key:hash")),
        Value::Null,
        Value::Null,
    )
    .unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("value:1st"), iterator.current());
    assert_eq!(&Key::from("field:1st"), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("value:2nd"), iterator.current());
    assert_eq!(&Key::from("field:2nd"), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("value:3rd"), iterator.current());
    assert_eq!(&Key::from("field:3rd"), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationOnMultipleFetchesAndHoleInFirstFetch() {
    let client = ScanClient::new(
        "hscan",
        vec![
            (
                vec![Value::from("key:hash"), Value::Int(0), list(vec![])],
                list(vec![Value::Int(4), list(vec![])]),
            ),
            (
                vec![Value::from("key:hash"), Value::Int(4), list(vec![])],
                list(vec![
                    Value::Int(0),
                    keyed(vec![
                        (Key::from("field:1st"), Value::from("value:1st")),
                        (Key::from("field:2nd"), Value::from("value:2nd")),
                    ]),
                ]),
            ),
        ],
    );
    let mut iterator = CursorBasedIterator::new(
        &client,
        Scan::Hash(Value::from("key:hash")),
        Value::Null,
        Value::Null,
    )
    .unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("value:1st"), iterator.current());
    assert_eq!(&Key::from("field:1st"), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("value:2nd"), iterator.current());
    assert_eq!(&Key::from("field:2nd"), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationOnMultipleFetchesAndHoleInMidFetch() {
    let client = ScanClient::new(
        "hscan",
        vec![
            (
                vec![Value::from("key:hash"), Value::Int(0), list(vec![])],
                list(vec![
                    Value::Int(2),
                    keyed(vec![
                        (Key::from("field:1st"), Value::from("value:1st")),
                        (Key::from("field:2nd"), Value::from("value:2nd")),
                    ]),
                ]),
            ),
            (
                vec![Value::from("key:hash"), Value::Int(2), list(vec![])],
                list(vec![Value::Int(5), list(vec![])]),
            ),
            (
                vec![Value::from("key:hash"), Value::Int(5), list(vec![])],
                list(vec![
                    Value::Int(0),
                    keyed(vec![(Key::from("field:3rd"), Value::from("value:3rd"))]),
                ]),
            ),
        ],
    );
    let mut iterator = CursorBasedIterator::new(
        &client,
        Scan::Hash(Value::from("key:hash")),
        Value::Null,
        Value::Null,
    )
    .unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("value:1st"), iterator.current());
    assert_eq!(&Key::from("field:1st"), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("value:2nd"), iterator.current());
    assert_eq!(&Key::from("field:2nd"), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("value:3rd"), iterator.current());
    assert_eq!(&Key::from("field:3rd"), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationWithOptionMatch() {
    let client = ScanClient::new(
        "hscan",
        vec![
            (
                vec![
                    Value::from("key:hash"),
                    Value::Int(0),
                    keyed(vec![(Key::from("MATCH"), Value::from("field:*"))]),
                ],
                list(vec![
                    Value::Int(2),
                    keyed(vec![
                        (Key::from("field:1st"), Value::from("value:1st")),
                        (Key::from("field:2nd"), Value::from("value:2nd")),
                    ]),
                ]),
            ),
            (
                vec![
                    Value::from("key:hash"),
                    Value::Int(2),
                    keyed(vec![(Key::from("MATCH"), Value::from("field:*"))]),
                ],
                list(vec![Value::Int(0), list(vec![])]),
            ),
        ],
    );
    let mut iterator = CursorBasedIterator::new(
        &client,
        Scan::Hash(Value::from("key:hash")),
        Value::from("field:*"),
        Value::Null,
    )
    .unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("value:1st"), iterator.current());
    assert_eq!(&Key::from("field:1st"), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("value:2nd"), iterator.current());
    assert_eq!(&Key::from("field:2nd"), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationWithOptionMatchOnMultipleFetches() {
    let client = ScanClient::new(
        "hscan",
        vec![
            (
                vec![
                    Value::from("key:hash"),
                    Value::Int(0),
                    keyed(vec![(Key::from("MATCH"), Value::from("field:*"))]),
                ],
                list(vec![
                    Value::Int(1),
                    keyed(vec![(Key::from("field:1st"), Value::from("value:1st"))]),
                ]),
            ),
            (
                vec![
                    Value::from("key:hash"),
                    Value::Int(1),
                    keyed(vec![(Key::from("MATCH"), Value::from("field:*"))]),
                ],
                list(vec![
                    Value::Int(0),
                    keyed(vec![(Key::from("field:2nd"), Value::from("value:2nd"))]),
                ]),
            ),
        ],
    );
    let mut iterator = CursorBasedIterator::new(
        &client,
        Scan::Hash(Value::from("key:hash")),
        Value::from("field:*"),
        Value::Null,
    )
    .unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("value:1st"), iterator.current());
    assert_eq!(&Key::from("field:1st"), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("value:2nd"), iterator.current());
    assert_eq!(&Key::from("field:2nd"), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationWithOptionCount() {
    let client = ScanClient::new(
        "hscan",
        vec![(
            vec![
                Value::from("key:hash"),
                Value::Int(0),
                keyed(vec![(Key::from("COUNT"), Value::Int(2))]),
            ],
            list(vec![
                Value::Int(0),
                keyed(vec![
                    (Key::from("field:1st"), Value::from("value:1st")),
                    (Key::from("field:2nd"), Value::from("value:2nd")),
                ]),
            ]),
        )],
    );
    let mut iterator = CursorBasedIterator::new(
        &client,
        Scan::Hash(Value::from("key:hash")),
        Value::Null,
        Value::Int(2),
    )
    .unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("value:1st"), iterator.current());
    assert_eq!(&Key::from("field:1st"), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("value:2nd"), iterator.current());
    assert_eq!(&Key::from("field:2nd"), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationWithOptionCountOnMultipleFetches() {
    let client = ScanClient::new(
        "hscan",
        vec![
            (
                vec![
                    Value::from("key:hash"),
                    Value::Int(0),
                    keyed(vec![(Key::from("COUNT"), Value::Int(1))]),
                ],
                list(vec![
                    Value::Int(1),
                    keyed(vec![(Key::from("field:1st"), Value::from("value:1st"))]),
                ]),
            ),
            (
                vec![
                    Value::from("key:hash"),
                    Value::Int(1),
                    keyed(vec![(Key::from("COUNT"), Value::Int(1))]),
                ],
                list(vec![
                    Value::Int(0),
                    keyed(vec![(Key::from("field:2nd"), Value::from("value:2nd"))]),
                ]),
            ),
        ],
    );
    let mut iterator = CursorBasedIterator::new(
        &client,
        Scan::Hash(Value::from("key:hash")),
        Value::Null,
        Value::Int(1),
    )
    .unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("value:1st"), iterator.current());
    assert_eq!(&Key::from("field:1st"), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("value:2nd"), iterator.current());
    assert_eq!(&Key::from("field:2nd"), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationWithOptionsMatchAndCount() {
    let client = ScanClient::new(
        "hscan",
        vec![(
            vec![
                Value::from("key:hash"),
                Value::Int(0),
                keyed(vec![
                    (Key::from("MATCH"), Value::from("field:*")),
                    (Key::from("COUNT"), Value::Int(2)),
                ]),
            ],
            list(vec![
                Value::Int(0),
                keyed(vec![
                    (Key::from("field:1st"), Value::from("value:1st")),
                    (Key::from("field:2nd"), Value::from("value:2nd")),
                ]),
            ]),
        )],
    );
    let mut iterator = CursorBasedIterator::new(
        &client,
        Scan::Hash(Value::from("key:hash")),
        Value::from("field:*"),
        Value::Int(2),
    )
    .unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("value:1st"), iterator.current());
    assert_eq!(&Key::from("field:1st"), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("value:2nd"), iterator.current());
    assert_eq!(&Key::from("field:2nd"), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationWithOptionsMatchAndCountOnMultipleFetches() {
    let client = ScanClient::new(
        "hscan",
        vec![
            (
                vec![
                    Value::from("key:hash"),
                    Value::Int(0),
                    keyed(vec![
                        (Key::from("MATCH"), Value::from("field:*")),
                        (Key::from("COUNT"), Value::Int(1)),
                    ]),
                ],
                list(vec![
                    Value::Int(1),
                    keyed(vec![(Key::from("field:1st"), Value::from("value:1st"))]),
                ]),
            ),
            (
                vec![
                    Value::from("key:hash"),
                    Value::Int(1),
                    keyed(vec![
                        (Key::from("MATCH"), Value::from("field:*")),
                        (Key::from("COUNT"), Value::Int(1)),
                    ]),
                ],
                list(vec![
                    Value::Int(0),
                    keyed(vec![(Key::from("field:2nd"), Value::from("value:2nd"))]),
                ]),
            ),
        ],
    );
    let mut iterator = CursorBasedIterator::new(
        &client,
        Scan::Hash(Value::from("key:hash")),
        Value::from("field:*"),
        Value::Int(1),
    )
    .unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("value:1st"), iterator.current());
    assert_eq!(&Key::from("field:1st"), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("value:2nd"), iterator.current());
    assert_eq!(&Key::from("field:2nd"), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationRewindable() {
    let client = ScanClient::new(
        "hscan",
        vec![
            (
                vec![Value::from("key:hash"), Value::Int(0), list(vec![])],
                list(vec![
                    Value::Int(0),
                    keyed(vec![
                        (Key::from("field:1st"), Value::from("value:1st")),
                        (Key::from("field:2nd"), Value::from("value:2nd")),
                    ]),
                ]),
            ),
            (
                vec![Value::from("key:hash"), Value::Int(0), list(vec![])],
                list(vec![
                    Value::Int(0),
                    keyed(vec![
                        (Key::from("field:1st"), Value::from("value:1st")),
                        (Key::from("field:2nd"), Value::from("value:2nd")),
                    ]),
                ]),
            ),
        ],
    );
    let mut iterator = CursorBasedIterator::new(
        &client,
        Scan::Hash(Value::from("key:hash")),
        Value::Null,
        Value::Null,
    )
    .unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("value:1st"), iterator.current());
    assert_eq!(&Key::from("field:1st"), iterator.key());
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("value:1st"), iterator.current());
    assert_eq!(&Key::from("field:1st"), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::from("value:2nd"), iterator.current());
    assert_eq!(&Key::from("field:2nd"), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}
