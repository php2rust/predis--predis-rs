//! Port of Predis' slot maps of a redis-cluster: the node of each slot.
//!
//! [`SlotMap`] keeps ranges of slots, [`SimpleSlotMap`] each slot. Both
//! leave a slot that is assigned as it is in `set_slots()`; only `set()`
//! gives it another node.
//!
//! Upstream: predis/predis src/Cluster/SlotMap.php src/Cluster/SimpleSlotMap.php src/Cluster/SlotRange.php src/Cluster/NullSlotRange.php

use std::fmt;

use php2rs_compatibility_tools::value::{Key, PhpArray, Value};

use crate::exception::{Exception, ExceptionClass};

/// An `OutOfBoundsException`.
fn out_of_bounds(message: String) -> Exception {
    Exception::new(ExceptionClass::OutOfBounds, message)
}

/// `$array + $other`: the keys of `other` that `array` does not have.
fn add_missing(array: &mut PhpArray, other: impl Iterator<Item = (i64, Value)>) {
    for (key, value) in other {
        let key = Key::Int(key);
        if !array.contains_key(&key) {
            array.insert(key, value);
        }
    }
}

/// `Predis\Cluster\SlotRange`: the slots from `start` to `end`, with the
/// node that has them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotRange {
    start: i64,
    end: i64,
    connection: String,
}

impl SlotRange {
    /// `MAX_SLOTS`: the last slot.
    pub const MAX_SLOTS: i64 = 0x3fff;

    /// `new SlotRange($start, $end, $connection)`.
    ///
    /// # Errors
    ///
    /// An `OutOfBoundsException` for a range that is not valid.
    pub fn new(start: i64, end: i64, connection: impl Into<String>) -> Result<Self, Exception> {
        let connection = connection.into();
        if !Self::is_valid_range(start, end) {
            return Err(out_of_bounds(format!(
                "Invalid slot range {start}-{end} for `{connection}`"
            )));
        }
        Ok(Self {
            start,
            end,
            connection,
        })
    }

    /// `isValidRange($first, $last)`.
    pub const fn is_valid_range(first: i64, last: i64) -> bool {
        0 <= first && first <= last && last <= Self::MAX_SLOTS
    }

    /// `getStart()`.
    pub const fn start(&self) -> i64 {
        self.start
    }

    /// `getEnd()`.
    pub const fn end(&self) -> i64 {
        self.end
    }

    /// `getConnection()`.
    pub fn connection(&self) -> &str {
        &self.connection
    }

    /// `hasSlot($slot)`.
    pub const fn has_slot(&self, slot: i64) -> bool {
        self.start <= slot && slot <= self.end
    }

    /// Each slot with the node.
    fn slots(&self) -> impl Iterator<Item = (i64, Value)> {
        (self.start..=self.end).map(|slot| (slot, Value::from(self.connection.as_str())))
    }

    /// `toArray()`: the node of each slot.
    pub fn to_array(&self) -> PhpArray {
        let mut array = PhpArray::new();
        add_missing(&mut array, self.slots());
        array
    }

    /// `count()`.
    pub const fn count(&self) -> i64 {
        self.end - self.start + 1
    }

    /// `hasIntersectionWith($slotRange)`.
    pub const fn has_intersection_with(&self, other: &Self) -> bool {
        self.start <= other.end && self.end >= other.start
    }

    /// The slots that are in `first..=last` too.
    fn within(&self, first: i64, last: i64) -> Option<Self> {
        let (start, end) = (self.start.max(first), self.end.min(last));
        Self::new(start, end, self.connection()).ok()
    }
}

/// `Predis\Cluster\SlotMap`.
#[derive(Debug, Clone, Default)]
pub struct SlotMap {
    ranges: Vec<SlotRange>,
}

impl SlotMap {
    /// `new SlotMap()`.
    #[must_use]
    pub const fn new() -> Self {
        Self { ranges: Vec::new() }
    }

    /// `isValid($slot)`.
    pub const fn is_valid(slot: i64) -> bool {
        0 <= slot && slot <= SlotRange::MAX_SLOTS
    }

    /// `isValidRange($first, $last)`.
    pub const fn is_valid_range(first: i64, last: i64) -> bool {
        SlotRange::is_valid_range(first, last)
    }

    /// `reset()`.
    pub fn reset(&mut self) {
        self.ranges.clear();
    }

    /// `isEmpty()`.
    pub const fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    /// `toArray()`, and the iterator: the node of each slot.
    pub fn to_array(&self) -> PhpArray {
        let mut array = PhpArray::new();
        for range in &self.ranges {
            add_missing(&mut array, range.slots());
        }
        array
    }

    /// `getNodes()`: each node once. As upstream's `array_unique()`, it
    /// keeps the numbers that the ranges have.
    pub fn nodes(&self) -> PhpArray {
        let mut nodes: Vec<&str> = Vec::new();
        let mut array = PhpArray::new();
        for (index, range) in (0..).zip(&self.ranges) {
            if !nodes.contains(&range.connection()) {
                nodes.push(range.connection());
                array.insert(Key::Int(index), Value::from(range.connection()));
            }
        }
        array
    }

    /// `getSlotRanges()`.
    pub fn slot_ranges(&self) -> &[SlotRange] {
        &self.ranges
    }

    /// `setSlots($first, $last, $connection)`: gives the node the slots of
    /// the range that have none.
    ///
    /// # Errors
    ///
    /// An `OutOfBoundsException` for a range that is not valid.
    pub fn set_slots(
        &mut self,
        first: i64,
        last: i64,
        connection: impl fmt::Display,
    ) -> Result<(), Exception> {
        let target = SlotRange::new(first, last, connection.to_string())?;
        let added: Vec<SlotRange> = self
            .gaps()
            .into_iter()
            .filter_map(|(first, last)| target.within(first, last))
            .collect();
        self.ranges.extend(added);
        self.ranges.sort_by_key(SlotRange::start);
        self.compact();
        Ok(())
    }

    /// `getSlots($first, $last)`: the node of each slot of the range that
    /// has one.
    ///
    /// # Errors
    ///
    /// As [`Self::set_slots`].
    pub fn slots(&self, first: i64, last: i64) -> Result<PhpArray, Exception> {
        if !Self::is_valid_range(first, last) {
            return Err(out_of_bounds(format!("Invalid slot range {first}-{last}")));
        }
        let mut array = PhpArray::new();
        for range in self.ranges.iter().filter_map(|r| r.within(first, last)) {
            add_missing(&mut array, range.slots());
        }
        Ok(array)
    }

    /// `offsetExists($slot)`.
    pub fn contains(&self, slot: i64) -> bool {
        self.get(slot).is_some()
    }

    /// `offsetGet($slot)`.
    pub fn get(&self, slot: i64) -> Option<&str> {
        let range = self.ranges.iter().find(|range| range.has_slot(slot));
        range.map(SlotRange::connection)
    }

    /// `offsetSet($slot, $connection)`.
    ///
    /// # Errors
    ///
    /// An `OutOfBoundsException` for a slot that is not valid.
    pub fn set(&mut self, slot: i64, connection: impl fmt::Display) -> Result<(), Exception> {
        let connection = connection.to_string();
        if !Self::is_valid(slot) {
            return Err(out_of_bounds(format!(
                "Invalid slot {slot} for `{connection}`"
            )));
        }
        self.unset(slot)?;
        self.set_slots(slot, slot, connection)
    }

    /// `offsetUnset($slot)`.
    ///
    /// As upstream, a range that does not have the slot gets a second one
    /// beside it, up to the slot: it may give a node slots that nobody
    /// assigned.
    ///
    /// # Errors
    ///
    /// As [`Self::set`].
    pub fn unset(&mut self, slot: i64) -> Result<(), Exception> {
        if !Self::is_valid(slot) {
            return Err(out_of_bounds(format!("Invalid slot {slot}")));
        }
        let mut ranges = Vec::new();
        for range in &self.ranges {
            if !range.has_slot(slot) {
                ranges.push(range.clone());
            }
            let before = SlotRange::new(range.start, slot - 1, range.connection());
            let after = SlotRange::new(slot + 1, range.end, range.connection());
            ranges.extend([before, after].into_iter().flatten());
        }
        self.ranges = ranges;
        Ok(())
    }

    /// `count()`: the slots of all ranges.
    pub fn count(&self) -> i64 {
        self.ranges.iter().map(SlotRange::count).sum()
    }

    /// `getGaps()`: the slots between the ranges.
    fn gaps(&self) -> Vec<(i64, i64)> {
        let mut gaps = Vec::new();
        let mut next = 0;
        for range in &self.ranges {
            gaps.push((next, range.start - 1));
            next = range.end + 1;
        }
        gaps.push((next, SlotRange::MAX_SLOTS));
        gaps.retain(|(first, last)| Self::is_valid_range(*first, *last));
        gaps
    }

    /// `compactSlotRanges()`: one range for adjacent ones of a node.
    fn compact(&mut self) {
        self.ranges.dedup_by(|next, range| {
            let is_one = range.end + 1 == next.start && range.connection == next.connection;
            if is_one {
                range.end = next.end;
            }
            is_one
        });
    }
}

/// `Predis\Cluster\SimpleSlotMap`.
#[derive(Debug, Clone, Default)]
pub struct SimpleSlotMap {
    slots: PhpArray,
}

impl SimpleSlotMap {
    /// `new SimpleSlotMap()`.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// `isValid($slot)`.
    pub const fn is_valid(slot: i64) -> bool {
        SlotMap::is_valid(slot)
    }

    /// `isValidRange($first, $last)`.
    pub const fn is_valid_range(first: i64, last: i64) -> bool {
        SlotRange::is_valid_range(first, last)
    }

    /// `reset()`.
    pub fn reset(&mut self) {
        self.slots = PhpArray::new();
    }

    /// `isEmpty()`.
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// `toArray()`, and the iterator: the node of each slot.
    pub fn to_array(&self) -> PhpArray {
        self.slots.clone()
    }

    /// `getNodes()`: each node once.
    pub fn nodes(&self) -> PhpArray {
        let mut nodes = PhpArray::new();
        for node in self.slots.values().filter_map(Value::as_string) {
            // array_flip(): a node is a key
            nodes.insert(Key::from(node.clone()), Value::Null);
        }
        PhpArray::list(nodes.iter().map(|(node, _)| node.to_value()))
    }

    /// `setSlots($first, $last, $connection)`: gives the node the slots of
    /// the range that have none.
    ///
    /// # Errors
    ///
    /// An `OutOfBoundsException` for a range that is not valid.
    pub fn set_slots(
        &mut self,
        first: i64,
        last: i64,
        connection: impl fmt::Display,
    ) -> Result<(), Exception> {
        let range = SlotRange::new(first, last, connection.to_string())?;
        add_missing(&mut self.slots, range.slots());
        Ok(())
    }

    /// `getSlots($first, $last)`: the node of each slot of the range that
    /// has one.
    ///
    /// # Errors
    ///
    /// As [`Self::set_slots`].
    pub fn slots(&self, first: i64, last: i64) -> Result<PhpArray, Exception> {
        if !Self::is_valid_range(first, last) {
            return Err(out_of_bounds(format!("Invalid slot range {first}-{last}")));
        }
        let is_within = |key: &Key| matches!(key, Key::Int(slot) if (first..=last).contains(slot));
        Ok(self
            .slots
            .iter()
            .filter(|(key, _)| is_within(key))
            .map(|(key, node)| (key.clone(), node.clone()))
            .collect())
    }

    /// `offsetExists($slot)`.
    pub fn contains(&self, slot: i64) -> bool {
        self.slots.contains_key(&Key::Int(slot))
    }

    /// `offsetGet($slot)`.
    pub fn get(&self, slot: i64) -> Option<&Value> {
        self.slots.get(&Key::Int(slot))
    }

    /// `offsetSet($slot, $connection)`.
    ///
    /// # Errors
    ///
    /// An `OutOfBoundsException` for a slot that is not valid.
    pub fn set(&mut self, slot: i64, connection: impl fmt::Display) -> Result<(), Exception> {
        let connection = connection.to_string();
        if !Self::is_valid(slot) {
            return Err(out_of_bounds(format!(
                "Invalid slot {slot} for `{connection}`"
            )));
        }
        self.slots.insert(Key::Int(slot), Value::from(connection));
        Ok(())
    }

    /// `offsetUnset($slot)`.
    pub fn unset(&mut self, slot: i64) {
        self.slots.remove(&Key::Int(slot));
    }

    /// `count()`: the slots that have a node.
    pub fn count(&self) -> usize {
        self.slots.len()
    }
}
