//! Port of tests/Predis/Collection/Iterator/SortedSetKeyTest.php: the mock client's
//! `zscan` gives the replies that the test expects.
//!
//! Upstream: predis/predis tests/Predis/Collection/Iterator/SortedSetKeyTest.php

use php2rs_compatibility_tools::value::{Key, Value};
use php2rs_predis_predis::collection::iterator::{CursorBasedIterator, Scan};

use crate::scan_client::ScanClient;
use crate::support::{assert_same, keyed, list};

#[test]
fn testThrowsExceptionOnMissingCommand() {
    let client = ScanClient::without_commands();
    let error = CursorBasedIterator::new(
        &client,
        Scan::SortedSet(Value::from("key:zset")),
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
            .contains("'ZSCAN' is not supported by the current command factory."),
        "{error:?}"
    );
}

#[test]
fn testIterationWithNoResults() {
    let client = ScanClient::new(
        "zscan",
        vec![(
            vec![Value::from("key:zset"), Value::Int(0), list(vec![])],
            list(vec![Value::Int(0), list(vec![])]),
        )],
    );
    let mut iterator = CursorBasedIterator::new(
        &client,
        Scan::SortedSet(Value::from("key:zset")),
        Value::Null,
        Value::Null,
    )
    .unwrap();
    iterator.rewind().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationWithIntegerMembers() {
    let client = ScanClient::new(
        "zscan",
        vec![(
            vec![Value::from("key:zset"), Value::Int(0), list(vec![])],
            list(vec![
                Value::Int(0),
                keyed(vec![
                    (Key::Int(0), Value::Int(0)),
                    (Key::Int(101), Value::Int(1)),
                    (Key::Int(102), Value::Int(2)),
                ]),
            ]),
        )],
    );
    let mut iterator = CursorBasedIterator::new(
        &client,
        Scan::SortedSet(Value::from("key:zset")),
        Value::Null,
        Value::Null,
    )
    .unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Int(0), iterator.current());
    assert_eq!(&Key::Int(0), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Int(1), iterator.current());
    assert_eq!(&Key::Int(101), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Int(2), iterator.current());
    assert_eq!(&Key::Int(102), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationOnSingleFetch() {
    let client = ScanClient::new(
        "zscan",
        vec![(
            vec![Value::from("key:zset"), Value::Int(0), list(vec![])],
            list(vec![
                Value::Int(0),
                keyed(vec![
                    (Key::from("member:1st"), Value::Float(1.0)),
                    (Key::from("member:2nd"), Value::Float(2.0)),
                    (Key::from("member:3rd"), Value::Float(3.0)),
                ]),
            ]),
        )],
    );
    let mut iterator = CursorBasedIterator::new(
        &client,
        Scan::SortedSet(Value::from("key:zset")),
        Value::Null,
        Value::Null,
    )
    .unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Float(1.0), iterator.current());
    assert_eq!(&Key::from("member:1st"), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Float(2.0), iterator.current());
    assert_eq!(&Key::from("member:2nd"), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Float(3.0), iterator.current());
    assert_eq!(&Key::from("member:3rd"), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationOnMultipleFetches() {
    let client = ScanClient::new(
        "zscan",
        vec![
            (
                vec![Value::from("key:zset"), Value::Int(0), list(vec![])],
                list(vec![
                    Value::Int(2),
                    keyed(vec![
                        (Key::from("member:1st"), Value::Float(1.0)),
                        (Key::from("member:2nd"), Value::Float(2.0)),
                    ]),
                ]),
            ),
            (
                vec![Value::from("key:zset"), Value::Int(2), list(vec![])],
                list(vec![
                    Value::Int(0),
                    keyed(vec![(Key::from("member:3rd"), Value::Float(3.0))]),
                ]),
            ),
        ],
    );
    let mut iterator = CursorBasedIterator::new(
        &client,
        Scan::SortedSet(Value::from("key:zset")),
        Value::Null,
        Value::Null,
    )
    .unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Float(1.0), iterator.current());
    assert_eq!(&Key::from("member:1st"), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Float(2.0), iterator.current());
    assert_eq!(&Key::from("member:2nd"), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Float(3.0), iterator.current());
    assert_eq!(&Key::from("member:3rd"), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationOnMultipleFetchesAndHoleInFirstFetch() {
    let client = ScanClient::new(
        "zscan",
        vec![
            (
                vec![Value::from("key:zset"), Value::Int(0), list(vec![])],
                list(vec![Value::Int(4), list(vec![])]),
            ),
            (
                vec![Value::from("key:zset"), Value::Int(4), list(vec![])],
                list(vec![
                    Value::Int(0),
                    keyed(vec![
                        (Key::from("member:1st"), Value::Float(1.0)),
                        (Key::from("member:2nd"), Value::Float(2.0)),
                    ]),
                ]),
            ),
        ],
    );
    let mut iterator = CursorBasedIterator::new(
        &client,
        Scan::SortedSet(Value::from("key:zset")),
        Value::Null,
        Value::Null,
    )
    .unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Float(1.0), iterator.current());
    assert_eq!(&Key::from("member:1st"), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Float(2.0), iterator.current());
    assert_eq!(&Key::from("member:2nd"), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationOnMultipleFetchesAndHoleInMidFetch() {
    let client = ScanClient::new(
        "zscan",
        vec![
            (
                vec![Value::from("key:zset"), Value::Int(0), list(vec![])],
                list(vec![
                    Value::Int(2),
                    keyed(vec![
                        (Key::from("member:1st"), Value::Float(1.0)),
                        (Key::from("member:2nd"), Value::Float(2.0)),
                    ]),
                ]),
            ),
            (
                vec![Value::from("key:zset"), Value::Int(2), list(vec![])],
                list(vec![Value::Int(5), list(vec![])]),
            ),
            (
                vec![Value::from("key:zset"), Value::Int(5), list(vec![])],
                list(vec![
                    Value::Int(0),
                    keyed(vec![(Key::from("member:3rd"), Value::Float(3.0))]),
                ]),
            ),
        ],
    );
    let mut iterator = CursorBasedIterator::new(
        &client,
        Scan::SortedSet(Value::from("key:zset")),
        Value::Null,
        Value::Null,
    )
    .unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Float(1.0), iterator.current());
    assert_eq!(&Key::from("member:1st"), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Float(2.0), iterator.current());
    assert_eq!(&Key::from("member:2nd"), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Float(3.0), iterator.current());
    assert_eq!(&Key::from("member:3rd"), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationWithOptionMatch() {
    let client = ScanClient::new(
        "zscan",
        vec![
            (
                vec![
                    Value::from("key:zset"),
                    Value::Int(0),
                    keyed(vec![(Key::from("MATCH"), Value::from("member:*"))]),
                ],
                list(vec![
                    Value::Int(2),
                    keyed(vec![
                        (Key::from("member:1st"), Value::Float(1.0)),
                        (Key::from("member:2nd"), Value::Float(2.0)),
                    ]),
                ]),
            ),
            (
                vec![
                    Value::from("key:zset"),
                    Value::Int(2),
                    keyed(vec![(Key::from("MATCH"), Value::from("member:*"))]),
                ],
                list(vec![Value::Int(0), list(vec![])]),
            ),
        ],
    );
    let mut iterator = CursorBasedIterator::new(
        &client,
        Scan::SortedSet(Value::from("key:zset")),
        Value::from("member:*"),
        Value::Null,
    )
    .unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Float(1.0), iterator.current());
    assert_eq!(&Key::from("member:1st"), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Float(2.0), iterator.current());
    assert_eq!(&Key::from("member:2nd"), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationWithOptionMatchOnMultipleFetches() {
    let client = ScanClient::new(
        "zscan",
        vec![
            (
                vec![
                    Value::from("key:zset"),
                    Value::Int(0),
                    keyed(vec![(Key::from("MATCH"), Value::from("member:*"))]),
                ],
                list(vec![
                    Value::Int(1),
                    keyed(vec![(Key::from("member:1st"), Value::Float(1.0))]),
                ]),
            ),
            (
                vec![
                    Value::from("key:zset"),
                    Value::Int(1),
                    keyed(vec![(Key::from("MATCH"), Value::from("member:*"))]),
                ],
                list(vec![
                    Value::Int(0),
                    keyed(vec![(Key::from("member:2nd"), Value::Float(2.0))]),
                ]),
            ),
        ],
    );
    let mut iterator = CursorBasedIterator::new(
        &client,
        Scan::SortedSet(Value::from("key:zset")),
        Value::from("member:*"),
        Value::Null,
    )
    .unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Float(1.0), iterator.current());
    assert_eq!(&Key::from("member:1st"), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Float(2.0), iterator.current());
    assert_eq!(&Key::from("member:2nd"), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationWithOptionCount() {
    let client = ScanClient::new(
        "zscan",
        vec![(
            vec![
                Value::from("key:zset"),
                Value::Int(0),
                keyed(vec![(Key::from("COUNT"), Value::Int(2))]),
            ],
            list(vec![
                Value::Int(0),
                keyed(vec![
                    (Key::from("member:1st"), Value::Float(1.0)),
                    (Key::from("member:2nd"), Value::Float(2.0)),
                ]),
            ]),
        )],
    );
    let mut iterator = CursorBasedIterator::new(
        &client,
        Scan::SortedSet(Value::from("key:zset")),
        Value::Null,
        Value::Int(2),
    )
    .unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Float(1.0), iterator.current());
    assert_eq!(&Key::from("member:1st"), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Float(2.0), iterator.current());
    assert_eq!(&Key::from("member:2nd"), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationWithOptionCountOnMultipleFetches() {
    let client = ScanClient::new(
        "zscan",
        vec![
            (
                vec![
                    Value::from("key:zset"),
                    Value::Int(0),
                    keyed(vec![(Key::from("COUNT"), Value::Int(1))]),
                ],
                list(vec![
                    Value::Int(1),
                    keyed(vec![(Key::from("member:1st"), Value::Float(1.0))]),
                ]),
            ),
            (
                vec![
                    Value::from("key:zset"),
                    Value::Int(1),
                    keyed(vec![(Key::from("COUNT"), Value::Int(1))]),
                ],
                list(vec![
                    Value::Int(0),
                    keyed(vec![(Key::from("member:2nd"), Value::Float(2.0))]),
                ]),
            ),
        ],
    );
    let mut iterator = CursorBasedIterator::new(
        &client,
        Scan::SortedSet(Value::from("key:zset")),
        Value::Null,
        Value::Int(1),
    )
    .unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Float(1.0), iterator.current());
    assert_eq!(&Key::from("member:1st"), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Float(2.0), iterator.current());
    assert_eq!(&Key::from("member:2nd"), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationWithOptionsMatchAndCount() {
    let client = ScanClient::new(
        "zscan",
        vec![(
            vec![
                Value::from("key:zset"),
                Value::Int(0),
                keyed(vec![
                    (Key::from("MATCH"), Value::from("member:*")),
                    (Key::from("COUNT"), Value::Int(2)),
                ]),
            ],
            list(vec![
                Value::Int(0),
                keyed(vec![
                    (Key::from("member:1st"), Value::Float(1.0)),
                    (Key::from("member:2nd"), Value::Float(2.0)),
                ]),
            ]),
        )],
    );
    let mut iterator = CursorBasedIterator::new(
        &client,
        Scan::SortedSet(Value::from("key:zset")),
        Value::from("member:*"),
        Value::Int(2),
    )
    .unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Float(1.0), iterator.current());
    assert_eq!(&Key::from("member:1st"), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Float(2.0), iterator.current());
    assert_eq!(&Key::from("member:2nd"), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationWithOptionsMatchAndCountOnMultipleFetches() {
    let client = ScanClient::new(
        "zscan",
        vec![
            (
                vec![
                    Value::from("key:zset"),
                    Value::Int(0),
                    keyed(vec![
                        (Key::from("MATCH"), Value::from("member:*")),
                        (Key::from("COUNT"), Value::Int(1)),
                    ]),
                ],
                list(vec![
                    Value::Int(1),
                    keyed(vec![(Key::from("member:1st"), Value::Float(1.0))]),
                ]),
            ),
            (
                vec![
                    Value::from("key:zset"),
                    Value::Int(1),
                    keyed(vec![
                        (Key::from("MATCH"), Value::from("member:*")),
                        (Key::from("COUNT"), Value::Int(1)),
                    ]),
                ],
                list(vec![
                    Value::Int(0),
                    keyed(vec![(Key::from("member:2nd"), Value::Float(2.0))]),
                ]),
            ),
        ],
    );
    let mut iterator = CursorBasedIterator::new(
        &client,
        Scan::SortedSet(Value::from("key:zset")),
        Value::from("member:*"),
        Value::Int(1),
    )
    .unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Float(1.0), iterator.current());
    assert_eq!(&Key::from("member:1st"), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Float(2.0), iterator.current());
    assert_eq!(&Key::from("member:2nd"), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}

#[test]
fn testIterationRewindable() {
    let client = ScanClient::new(
        "zscan",
        vec![
            (
                vec![Value::from("key:zset"), Value::Int(0), list(vec![])],
                list(vec![
                    Value::Int(0),
                    keyed(vec![
                        (Key::from("member:1st"), Value::Float(1.0)),
                        (Key::from("member:2nd"), Value::Float(2.0)),
                    ]),
                ]),
            ),
            (
                vec![Value::from("key:zset"), Value::Int(0), list(vec![])],
                list(vec![
                    Value::Int(0),
                    keyed(vec![
                        (Key::from("member:1st"), Value::Float(1.0)),
                        (Key::from("member:2nd"), Value::Float(2.0)),
                    ]),
                ]),
            ),
        ],
    );
    let mut iterator = CursorBasedIterator::new(
        &client,
        Scan::SortedSet(Value::from("key:zset")),
        Value::Null,
        Value::Null,
    )
    .unwrap();
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Float(1.0), iterator.current());
    assert_eq!(&Key::from("member:1st"), iterator.key());
    iterator.rewind().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Float(1.0), iterator.current());
    assert_eq!(&Key::from("member:1st"), iterator.key());
    iterator.advance().unwrap();
    assert!(iterator.valid());
    assert_same(&Value::Float(2.0), iterator.current());
    assert_eq!(&Key::from("member:2nd"), iterator.key());
    iterator.advance().unwrap();
    assert!(!iterator.valid());
    client.verify();
}
