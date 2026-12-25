//! Port of tests/Predis/Cluster/SlotRangeTest.php.
//!
//! Upstream: predis/predis tests/Predis/Cluster/SlotRangeTest.php

use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use php2rs_predis_predis::ExceptionClass;
use php2rs_predis_predis::cluster::SlotRange;

use crate::support::{assert_same, assert_throws};

fn range(start: i64, end: i64) -> SlotRange {
    SlotRange::new(start, end, "c1").unwrap()
}

#[test]
fn testMaxSlotsEquals16383() {
    assert_eq!(16383, SlotRange::MAX_SLOTS);
}

#[test]
fn testConstructorThrowExceptionOnInvalidSlotRange() {
    assert_throws(
        SlotRange::new(600, 300, "c1"),
        ExceptionClass::OutOfBounds,
        "Invalid slot range 600-300 for `c1`",
    );
}

#[test]
fn testIsValidRangeReturnsTrueOnValidSlotRange() {
    assert!(SlotRange::is_valid_range(0, SlotRange::MAX_SLOTS));
    assert!(SlotRange::is_valid_range(2000, 2999));
    assert!(SlotRange::is_valid_range(3000, 3000));
}

#[test]
fn testIsValidRangeReturnsFalseOnInvalidSlotRange() {
    assert!(!SlotRange::is_valid_range(0, 16384));
    assert!(!SlotRange::is_valid_range(-1, 16383));
    assert!(!SlotRange::is_valid_range(-1, 16384));
    assert!(!SlotRange::is_valid_range(2999, 2000));
}

#[test]
fn testPropertySetters() {
    let range = range(2000, 5000);
    assert_eq!(2000, range.start());
    assert_eq!(5000, range.end());
    assert_eq!("c1", range.connection());
}

#[test]
fn testHasSlot() {
    let range = range(2000, 4000);
    for slot in [2000, 4000, 3000] {
        assert!(range.has_slot(slot), "{slot}");
    }
    for slot in [1000, 5000] {
        assert!(!range.has_slot(slot), "{slot}");
    }
}

#[test]
fn testToArray() {
    let expected: PhpArray = (2000..=2005)
        .map(|slot| (Key::Int(slot), Value::from("c1")))
        .collect();
    assert_same(&expected.into(), &range(2000, 2005).to_array().into());
}

#[test]
fn testCount() {
    assert_eq!(1001, range(2000, 3000).count());
}

#[test]
fn testHasIntersectionWith() {
    let original = range(2000, 3000);
    for (start, end) in [(1000, 1500), (3001, 5000), (1999, 1999), (3001, 3001)] {
        let other = range(start, end);
        assert!(!original.has_intersection_with(&other), "{other:?}");
    }
    for (start, end) in [
        (1500, 6000),
        (2500, 2999),
        (2000, 2999),
        (2500, 3000),
        (1500, 2000),
        (3000, 3500),
        (2000, 2000),
        (3000, 3000),
    ] {
        let other = range(start, end);
        assert!(original.has_intersection_with(&other), "{other:?}");
    }
}
