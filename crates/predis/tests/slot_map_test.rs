//! Port of tests/Predis/Cluster/SlotMapTest.php and SimpleSlotMapTest.php,
//! which have the same tests for the two classes.
//!
//! Upstream: predis/predis tests/Predis/Cluster/SlotMapTest.php tests/Predis/Cluster/SimpleSlotMapTest.php

#![allow(
    clippy::needless_pass_by_value,
    reason = "a case of rstest gives its value away"
)]

use std::cell::Cell;
use std::fmt;

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, ops};
use php2rs_predis_predis::cluster::{SimpleSlotMap, SlotMap};
use php2rs_predis_predis::{Exception, ExceptionClass};
use rstest::rstest;

use crate::recording::{array, member, recording, text};
use crate::support::{assert_same, assert_throws};

/// What the two classes have in common.
trait Map {
    fn is_valid(&self, slot: i64) -> bool;
    fn is_valid_range(&self, first: i64, last: i64) -> bool;
    fn reset(&mut self);
    fn is_empty(&self) -> bool;
    fn to_array(&self) -> PhpArray;
    fn nodes(&self) -> PhpArray;
    fn set_slots(
        &mut self,
        first: i64,
        last: i64,
        node: &dyn fmt::Display,
    ) -> Result<(), Exception>;
    fn slots(&self, first: i64, last: i64) -> Result<PhpArray, Exception>;
    fn contains(&self, slot: i64) -> bool;
    /// `$slotmap[$slot]`.
    fn at(&self, slot: i64) -> Value;
    fn set(&mut self, slot: i64, node: &dyn fmt::Display) -> Result<(), Exception>;
    fn unset(&mut self, slot: i64) -> Result<(), Exception>;
    fn count(&self) -> i64;
}

macro_rules! map {
    ($class:ident, | $map:ident, $slot:ident | $unset:expr, | $counted:ident | $count:expr) => {
        impl Map for $class {
            fn is_valid(&self, slot: i64) -> bool {
                Self::is_valid(slot)
            }
            fn is_valid_range(&self, first: i64, last: i64) -> bool {
                Self::is_valid_range(first, last)
            }
            fn reset(&mut self) {
                Self::reset(self);
            }
            fn is_empty(&self) -> bool {
                Self::is_empty(self)
            }
            fn to_array(&self) -> PhpArray {
                Self::to_array(self)
            }
            fn nodes(&self) -> PhpArray {
                Self::nodes(self)
            }
            fn set_slots(
                &mut self,
                first: i64,
                last: i64,
                node: &dyn fmt::Display,
            ) -> Result<(), Exception> {
                Self::set_slots(self, first, last, node)
            }
            fn slots(&self, first: i64, last: i64) -> Result<PhpArray, Exception> {
                Self::slots(self, first, last)
            }
            fn contains(&self, slot: i64) -> bool {
                Self::contains(self, slot)
            }
            fn at(&self, slot: i64) -> Value {
                self.get(slot)
                    .map_or(Value::Null, |node| node.to_owned().into())
            }
            fn set(&mut self, slot: i64, node: &dyn fmt::Display) -> Result<(), Exception> {
                Self::set(self, slot, node)
            }
            fn unset(&mut self, slot: i64) -> Result<(), Exception> {
                let ($map, $slot) = (self, slot);
                $unset
            }
            fn count(&self) -> i64 {
                let $counted = self;
                $count
            }
        }
    };
}
map!(SlotMap, |map, slot| Self::unset(map, slot), |map| {
    Self::count(map)
});
map!(
    SimpleSlotMap,
    |map, slot| {
        Self::unset(map, slot);
        Ok(())
    },
    |map| i64::try_from(Self::count(map)).unwrap()
);

const NODES: [&str; 3] = ["127.0.0.1:6379", "127.0.0.1:6380", "127.0.0.1:6381"];

type AMap = Box<dyn Map>;

fn slot_map() -> AMap {
    Box::new(SlotMap::new())
}

fn simple_slot_map() -> AMap {
    Box::new(SimpleSlotMap::new())
}

/// Assigns the slots of three nodes to the map.
fn assign_all(map: &mut AMap) {
    map.set_slots(0, 5460, &NODES[0]).unwrap();
    map.set_slots(5461, 10922, &NODES[1]).unwrap();
    map.set_slots(10923, 16383, &NODES[2]).unwrap();
}

/// The node of each slot: `(first, last, node)`.
fn filled(ranges: &[(i64, i64, &str)]) -> Value {
    let slots = ranges.iter().flat_map(|(first, last, node)| {
        (*first..=*last).map(move |slot| (Key::Int(slot), Value::from(*node)))
    });
    Value::Array(slots.collect())
}

/// What `assign_all()` gives.
fn all() -> Value {
    filled(&[
        (0, 5460, NODES[0]),
        (5461, 10922, NODES[1]),
        (10923, 16383, NODES[2]),
    ])
}

/// A connection whose `__toString()` may be called once.
#[derive(Default)]
struct Connection {
    calls: Cell<u32>,
}

impl fmt::Display for Connection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.calls.set(self.calls.get() + 1);
        f.write_str(NODES[0])
    }
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testIsValidReturnsTrueOnValidSlot(#[case] map: AMap) {
    assert!(map.is_valid(0));
    assert!(map.is_valid(16383));
    assert!(map.is_valid(5000));
    assert!(map.is_valid(ops::to_int(&Value::from("5000"))));
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testIsValidReturnsFalseOnInvalidSlot(#[case] map: AMap) {
    assert!(!map.is_valid(-1));
    assert!(!map.is_valid(16384));
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testIsValidRangeReturnsTrueOnValidSlotRange(#[case] map: AMap) {
    assert!(map.is_valid_range(0, 16383));
    assert!(map.is_valid_range(2000, 2999));
    assert!(map.is_valid_range(3000, 3000));
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testIsValidRangeReturnsFalseOnInvalidSlotRange(#[case] map: AMap) {
    assert!(!map.is_valid_range(0, 16384));
    assert!(!map.is_valid_range(-1, 16383));
    assert!(!map.is_valid_range(-1, 16384));
    assert!(!map.is_valid_range(2999, 2000));
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testToArrayReturnsEmptyArrayOnEmptySlotMap(#[case] map: AMap) {
    assert!(map.to_array().is_empty());
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testSetSlotsAssignsSpecifiedNodeToSlotRange(#[case] mut map: AMap) {
    assign_all(&mut map);
    assert_same(&all(), &map.to_array().into());
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testSetSlotsOverwritesSlotRange(#[case] mut map: AMap) {
    map.set_slots(0, 5460, &NODES[0]).unwrap();
    map.set_slots(1000, 2000, &NODES[1]).unwrap();
    // array_fill(0, 5461) + array_fill(1000, 2000): the first array's
    assert_same(&filled(&[(0, 5460, NODES[0])]), &map.to_array().into());
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testSetSlotsAssignsSingleSlotWhenFirstAndLastSlotMatch(#[case] mut map: AMap) {
    map.set_slots(10, 10, &NODES[0]).unwrap();
    assert_same(&filled(&[(10, 10, NODES[0])]), &map.to_array().into());
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testSetSlotsCastsValueToString(#[case] mut map: AMap) {
    let connection = Connection::default();
    map.set_slots(10, 10, &connection).unwrap();
    assert_eq!(1, connection.calls.get());
    assert_same(&filled(&[(10, 10, NODES[0])]), &map.to_array().into());
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testSetSlotsThrowsExceptionOnInvalidSlotRange(#[case] mut map: AMap) {
    assert_throws(
        map.set_slots(0, 16384, &NODES[0]),
        ExceptionClass::OutOfBounds,
        "Invalid slot range 0-16384 for `127.0.0.1:6379`",
    );
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testGetSlotsReturnsEmptyArrayOnEmptySlotMap(#[case] map: AMap) {
    assert!(map.slots(3, 11).unwrap().is_empty());
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testGetSlotsReturnsDictionaryOfSlotsWithAssignedNodes(#[case] mut map: AMap) {
    map.set_slots(0, 5, &NODES[0]).unwrap();
    map.set_slots(10, 13, &NODES[1]).unwrap();
    let expected = filled(&[(3, 5, NODES[0]), (10, 11, NODES[1])]);
    assert_same(&expected, &map.slots(3, 11).unwrap().into());
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testGetSlotsReturnsEmptyArrayOnEmptySlotRange(#[case] mut map: AMap) {
    map.set_slots(0, 5, &NODES[0]).unwrap();
    map.set_slots(10, 13, &NODES[1]).unwrap();
    assert!(map.slots(100, 200).unwrap().is_empty());
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testGetSlotsThrowsExceptionOnInvalidSlotRange(#[case] map: AMap) {
    assert_throws(
        map.slots(0, 16384),
        ExceptionClass::OutOfBounds,
        "Invalid slot range 0-16384",
    );
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testIsEmptyReturnsTrueOnEmptySlotMap(#[case] map: AMap) {
    assert!(map.is_empty());
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testIsEmptyReturnsFalseOnNonEmptySlotMap(#[case] mut map: AMap) {
    map.set_slots(0, 5460, &NODES[0]).unwrap();
    assert!(!map.is_empty());
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testCountReturnsZeroOnEmptySlotMap(#[case] map: AMap) {
    assert_eq!(0, map.count());
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testCountReturnsAssignedSlotsInSlotMap(#[case] mut map: AMap) {
    map.set_slots(0, 5460, &NODES[0]).unwrap();
    assert_eq!(5461, map.count());
    map.set_slots(5461, 10922, &NODES[1]).unwrap();
    assert_eq!(10923, map.count());
    map.set_slots(10923, 16383, &NODES[2]).unwrap();
    assert_eq!(16384, map.count());
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testResetEmptiesSlotMap(#[case] mut map: AMap) {
    assign_all(&mut map);
    assert!(!map.is_empty());
    map.reset();
    assert!(map.is_empty());
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testGetNodesReturnsEmptyArrayOnEmptySlotMap(#[case] map: AMap) {
    assert!(map.nodes().is_empty());
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testGetNodesReturnsArrayOfNodesInSlotMap(#[case] mut map: AMap) {
    assign_all(&mut map);
    let expected = PhpArray::list(NODES.map(Value::from));
    assert_same(&expected.into(), &map.nodes().into());
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testOffsetExistsReturnsTrueOnAssignedSlot(#[case] mut map: AMap) {
    map.set_slots(0, 5460, &NODES[0]).unwrap();
    assert!(map.contains(0));
    assert!(map.contains(2000));
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testOffsetExistsReturnsFalseOnAssignedSlot(#[case] mut map: AMap) {
    map.set_slots(0, 5460, &NODES[0]).unwrap();
    assert!(!map.contains(6000));
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testOffsetExistsReturnsFalseOnInvalidSlot(#[case] mut map: AMap) {
    map.set_slots(0, 5460, &NODES[0]).unwrap();
    assert!(!map.contains(-100));
    assert!(!map.contains(16384));
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testOffsetGetReturnsNodeOfAssignedSlot(#[case] mut map: AMap) {
    assign_all(&mut map);
    for (slot, node) in [(0, NODES[0]), (5461, NODES[1]), (10923, NODES[2])] {
        assert_same(&node.into(), &map.at(slot));
    }
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testOffsetGetReturnsNullOnUnassignedSlot(#[case] mut map: AMap) {
    map.set_slots(0, 5460, &NODES[0]).unwrap();
    assert_same(&Value::Null, &map.at(5461));
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testOffsetGetReturnsNullOnInvalidSlot(#[case] mut map: AMap) {
    map.set_slots(0, 5460, &NODES[0]).unwrap();
    assert_same(&Value::Null, &map.at(-100));
    assert_same(&Value::Null, &map.at(16384));
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testOffsetUnsetRemovesSlotAssignment(#[case] mut map: AMap) {
    map.set_slots(0, 5460, &NODES[0]).unwrap();
    assert!(map.contains(100));
    map.unset(100).unwrap();
    assert!(!map.contains(100));
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testOffsetUnsetDoesNotDoAnythingOnUnassignedSlot(#[case] mut map: AMap) {
    map.set_slots(0, 5460, &NODES[0]).unwrap();
    assert!(!map.contains(5461));
    map.unset(5461).unwrap();
    assert!(!map.contains(5461));
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testOffsetSetAssignsNodeToSlot(#[case] mut map: AMap) {
    map.set_slots(0, 5460, &NODES[0]).unwrap();
    map.set(100, &NODES[1]).unwrap();
    assert_same(&NODES[1].into(), &map.at(100));

    assert_same(&Value::Null, &map.at(5461));
    map.set(5461, &NODES[1]).unwrap();
    assert_same(&NODES[1].into(), &map.at(5461));
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testOffsetSetCastsValueToString(#[case] mut map: AMap) {
    let connection = Connection::default();
    map.set(0, &connection).unwrap();
    assert_eq!(1, connection.calls.get());
    assert_same(&NODES[0].into(), &map.at(0));
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testOffsetSetThrowsExceptionOnInvalidSlot(#[case] mut map: AMap) {
    assert_throws(
        map.set(16384, &NODES[0]),
        ExceptionClass::OutOfBounds,
        "Invalid slot 16384 for `127.0.0.1:6379`",
    );
}

#[rstest]
#[case::slot_map(slot_map())]
#[case::simple_slot_map(simple_slot_map())]
fn testGetIteratorReturnsIteratorOverSlotMap(#[case] mut map: AMap) {
    assign_all(&mut map);
    // iterator_to_array()
    let iterated: PhpArray = map
        .to_array()
        .iter()
        .map(|(slot, node)| (slot.clone(), node.clone()))
        .collect();
    assert_same(&all(), &iterated.into());
}

/// The calls that `oracle/recorders/slot_maps.php` made in PHP, with the
/// map after each: upstream has no test of `unset()` beside a range.
#[rstest]
#[case::slot_map("SlotMap", slot_map)]
#[case::simple_slot_map("SimpleSlotMap", simple_slot_map)]
fn makes_the_calls_of_php(#[case] class: &str, #[case] new: fn() -> AMap) {
    let cases = recording("slot_maps");
    let cases: Vec<_> = cases
        .iter()
        .filter(|case| text(case, "class") == class)
        .collect();
    assert_eq!(40, cases.len());
    for case in cases {
        let mut map = new();
        for call in array(member(case, "calls").unwrap()).values() {
            let call = array(call);
            let int = |name| member(call, name).map_or(0, ops::to_int);
            let (first, last) = (int("first"), int("last"));
            match text(call, "call").as_str() {
                "setSlots" => map.set_slots(first, last, &text(call, "node")),
                "offsetSet" => map.set(first, &text(call, "node")),
                "offsetUnset" => map.unset(first),
                other => panic!("{other}"),
            }
            .unwrap();
            let slots: Vec<Value> = (0..12).map(|slot| map.at(slot)).collect();
            assert_same(
                member(call, "slots").unwrap(),
                &PhpArray::list(slots).into(),
            );
            assert_eq!(int("count"), map.count(), "{call:?}");
        }
    }
}

#[test]
fn testOffsetUnsetDoesNotPolluteSlotMapOnGapSlot() {
    let mut map = slot_map();
    map.set_slots(0, 100, &"127.0.0.1:6379").unwrap();
    map.set_slots(200, 300, &"127.0.0.1:6380").unwrap();
    assert!(!map.contains(150));
    assert_same(&Value::Null, &map.at(150));
    map.unset(150).unwrap();
    assert!(!map.contains(150));
    assert_same(&Value::Null, &map.at(150));
}
