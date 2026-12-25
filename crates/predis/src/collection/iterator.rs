//! Port of Predis' iterators over collections: the keyspace (`SCAN`), a
//! set (`SSCAN`), a sorted set (`ZSCAN`), a hash (`HSCAN`) and a list
//! (`LRANGE`).
//!
//! Each is PHP's `Iterator` (`rewind()`, `valid()`, `current()`, `key()`,
//! `next()` as [`CursorBasedIterator::advance`]) and a Rust iterator of
//! `(key, value)` pairs. PHP's four `CursorBasedIterator` subclasses are
//! the kinds of [`Scan`].
//!
//! Upstream: predis/predis src/Collection/Iterator/CursorBasedIterator.php src/Collection/Iterator/Keyspace.php src/Collection/Iterator/SetKey.php src/Collection/Iterator/SortedSetKey.php src/Collection/Iterator/HashKey.php src/Collection/Iterator/ListKey.php

use std::fmt;

use php2rs_compatibility_tools::value::filter::{self, FILTER_VALIDATE_INT};
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, ops};

use crate::client::ClientInterface;
use crate::exception::{Exception, ExceptionClass};

/// What a [`CursorBasedIterator`] scans.
#[derive(Debug, Clone, PartialEq)]
pub enum Scan {
    /// `Keyspace`: the keys of the database.
    Keyspace,
    /// `SetKey`: the members of a set.
    Set(Value),
    /// `SortedSetKey`: the members of a sorted set, by their scores.
    SortedSet(Value),
    /// `HashKey`: the fields of a hash, by their values.
    Hash(Value),
}

impl Scan {
    const fn command_id(&self) -> &'static str {
        match self {
            Self::Keyspace => "SCAN",
            Self::Set(_) => "SSCAN",
            Self::SortedSet(_) => "ZSCAN",
            Self::Hash(_) => "HSCAN",
        }
    }

    /// Whether `key()` is the field (or member), and `current()` its value.
    const fn is_keyed(&self) -> bool {
        matches!(self, Self::SortedSet(_) | Self::Hash(_))
    }
}

/// `requiredCommand($client, $commandID)`.
fn required_command<C: ClientInterface + ?Sized>(
    client: &C,
    command_id: &str,
) -> Result<(), Exception> {
    if client.command_factory()?.supports(&[command_id]) {
        return Ok(());
    }
    Err(Exception::new(
        ExceptionClass::NotSupported,
        format!("'{command_id}' is not supported by the current command factory."),
    ))
}

/// `array_shift()` of the first value, or its key and value with `keyed`.
fn shift(elements: &mut PhpArray) -> Option<(Key, Value)> {
    let (key, value) = elements
        .first()
        .map(|(key, value)| (key.clone(), value.clone()))?;
    elements.remove(&key);
    Some((key, value))
}

/// `Predis\Collection\Iterator\CursorBasedIterator` and its subclasses.
#[expect(clippy::struct_excessive_bools, reason = "the fields of the PHP class")]
pub struct CursorBasedIterator<'c, C: ClientInterface + ?Sized> {
    client: &'c C,
    scan: Scan,
    pattern: Value,
    count: Value,
    valid: bool,
    fetchmore: bool,
    elements: PhpArray,
    cursor: Value,
    position: Key,
    current: Value,
    started: bool,
}

impl<C: ClientInterface + ?Sized> fmt::Debug for CursorBasedIterator<'_, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CursorBasedIterator")
            .field("scan", &self.scan)
            .field("cursor", &self.cursor)
            .field("position", &self.position)
            .finish_non_exhaustive()
    }
}

impl<'c, C: ClientInterface + ?Sized> CursorBasedIterator<'c, C> {
    /// `new Keyspace($client, $match, $count)`, `new SetKey($client, $key,
    /// $match, $count)` and the others: `$match` and `$count` are `null`
    /// for none.
    ///
    /// # Errors
    ///
    /// A `NotSupportedException` when the client's commands do not have
    /// the scan.
    pub fn new(client: &'c C, scan: Scan, pattern: Value, count: Value) -> Result<Self, Exception> {
        required_command(client, scan.command_id())?;
        let mut iterator = Self {
            client,
            scan,
            pattern,
            count,
            valid: true,
            fetchmore: true,
            elements: PhpArray::new(),
            cursor: Value::Int(0),
            position: Key::Int(-1),
            current: Value::Null,
            started: false,
        };
        iterator.reset();
        Ok(iterator)
    }

    /// `new Keyspace($client, $match, $count)`.
    ///
    /// # Errors
    ///
    /// As [`Self::new`].
    pub fn keyspace(client: &'c C, pattern: Value, count: Value) -> Result<Self, Exception> {
        Self::new(client, Scan::Keyspace, pattern, count)
    }

    /// `reset()`.
    fn reset(&mut self) {
        self.valid = true;
        self.fetchmore = true;
        self.elements = PhpArray::new();
        self.cursor = Value::Int(0);
        self.position = Key::Int(-1);
        self.current = Value::Null;
    }

    /// `getScanOptions()`: `MATCH` and `COUNT` when they are given.
    fn scan_options(&self) -> PhpArray {
        let mut options = PhpArray::new();
        let pattern = ops::to_string(&self.pattern).unwrap_or_default();
        if !pattern.is_empty() {
            options.insert("MATCH", self.pattern.clone());
        }
        if ops::less(&Value::Int(0), &self.count) {
            options.insert("COUNT", self.count.clone());
        }
        options
    }

    /// `executeCommand()`: the cursor and the elements of the next scan.
    fn execute_command(&self) -> Result<Value, Exception> {
        let options = Value::Array(self.scan_options());
        let cursor = self.cursor.clone();
        let (id, arguments) = match &self.scan {
            Scan::Keyspace => ("scan", vec![cursor, options]),
            Scan::Set(key) => ("sscan", vec![key.clone(), cursor, options]),
            Scan::SortedSet(key) => ("zscan", vec![key.clone(), cursor, options]),
            Scan::Hash(key) => ("hscan", vec![key.clone(), cursor, options]),
        };
        Ok(self.client.call(id, arguments)?.to_value())
    }

    /// `fetch()`.
    fn fetch(&mut self) -> Result<(), Exception> {
        let reply = self.execute_command()?;
        let item = |index: i64| match &reply {
            Value::Array(reply) => reply.get(&Key::Int(index)).cloned().unwrap_or_default(),
            _ => Value::Null,
        };
        let cursor = item(0);
        if !cursor.is_truthy() {
            self.fetchmore = false;
        }
        self.cursor = cursor;
        self.elements = match item(1) {
            Value::Array(elements) => elements,
            _ => PhpArray::new(),
        };
        Ok(())
    }

    /// `extractNext()`.
    fn extract_next(&mut self) {
        let Some((key, value)) = shift(&mut self.elements) else {
            return;
        };
        self.position = if self.scan.is_keyed() {
            key
        } else {
            match &self.position {
                Key::Int(position) => Key::Int(position + 1),
                Key::Str(_) => Key::Int(1),
            }
        };
        self.current = value;
    }

    /// `rewind()`: from the start, with the first element.
    ///
    /// # Errors
    ///
    /// What the scan throws.
    pub fn rewind(&mut self) -> Result<(), Exception> {
        self.reset();
        self.advance()
    }

    /// `current()`.
    pub const fn current(&self) -> &Value {
        &self.current
    }

    /// `key()`: the position, or for a hash and a sorted set the field.
    pub const fn key(&self) -> &Key {
        &self.position
    }

    /// `next()`: the next element, fetched with the cursor when the last
    /// ones are used up.
    ///
    /// # Errors
    ///
    /// What the scan throws.
    pub fn advance(&mut self) -> Result<(), Exception> {
        loop {
            if self.elements.is_empty() && self.fetchmore {
                self.fetch()?;
            }
            if !self.elements.is_empty() {
                self.extract_next();
            } else if self.cursor.is_truthy() {
                continue;
            } else {
                self.valid = false;
            }
            return Ok(());
        }
    }

    /// `valid()`.
    pub const fn valid(&self) -> bool {
        self.valid
    }
}

/// `foreach ($iterator as $key => $value)`.
impl<C: ClientInterface + ?Sized> Iterator for CursorBasedIterator<'_, C> {
    type Item = Result<(Key, Value), Exception>;

    fn next(&mut self) -> Option<Self::Item> {
        let moved = if self.started {
            self.advance()
        } else {
            self.rewind()
        };
        self.started = true;
        if let Err(exception) = moved {
            self.valid = false;
            return Some(Err(exception));
        }
        self.valid
            .then(|| Ok((self.position.clone(), self.current.clone())))
    }
}

/// `Predis\Collection\Iterator\ListKey`: the elements of a list, `count`
/// at a time.
#[expect(clippy::struct_excessive_bools, reason = "the fields of the PHP class")]
pub struct ListKey<'c, C: ClientInterface + ?Sized> {
    client: &'c C,
    count: i64,
    key: Value,
    valid: bool,
    fetchmore: bool,
    elements: PhpArray,
    position: i64,
    current: Value,
    started: bool,
}

impl<C: ClientInterface + ?Sized> fmt::Debug for ListKey<'_, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ListKey")
            .field("key", &self.key)
            .field("count", &self.count)
            .field("position", &self.position)
            .finish_non_exhaustive()
    }
}

impl<'c, C: ClientInterface + ?Sized> ListKey<'c, C> {
    /// `new ListKey($client, $key, $count)`: `$count` is 10 in PHP by
    /// default.
    ///
    /// # Errors
    ///
    /// A `NotSupportedException` without `LRANGE`, or an
    /// `InvalidArgumentException` for a count that is not an integer of 0
    /// or more.
    pub fn new(client: &'c C, key: Value, count: &Value) -> Result<Self, Exception> {
        required_command(client, "LRANGE")?;
        let count = match filter::filter_var(count, FILTER_VALIDATE_INT, &Value::Null) {
            Ok(Value::Int(count)) if count >= 0 => count,
            _ => {
                return Err(Exception::new(
                    ExceptionClass::InvalidArgument,
                    "The $count argument must be a positive integer.",
                ));
            }
        };
        Ok(Self {
            client,
            count,
            key,
            valid: true,
            fetchmore: true,
            elements: PhpArray::new(),
            position: -1,
            current: Value::Null,
            started: false,
        })
    }

    /// `reset()`.
    fn reset(&mut self) {
        self.valid = true;
        self.fetchmore = true;
        self.elements = PhpArray::new();
        self.position = -1;
        self.current = Value::Null;
    }

    /// `fetch()`: the next `count` elements.
    fn fetch(&mut self) -> Result<(), Exception> {
        let start = Value::Int(self.position + 1);
        let stop = Value::Int(self.position + self.count);
        let arguments = vec![self.key.clone(), start, stop];
        let elements = match self.client.call("lrange", arguments)?.to_value() {
            Value::Array(elements) => elements,
            _ => PhpArray::new(),
        };
        if i64::try_from(elements.len()).unwrap_or(i64::MAX) < self.count {
            self.fetchmore = false;
        }
        self.elements = elements;
        Ok(())
    }

    /// `rewind()`.
    ///
    /// # Errors
    ///
    /// What `LRANGE` throws.
    pub fn rewind(&mut self) -> Result<(), Exception> {
        self.reset();
        self.advance()
    }

    /// `current()`.
    pub const fn current(&self) -> &Value {
        &self.current
    }

    /// `key()`.
    pub const fn key(&self) -> i64 {
        self.position
    }

    /// `next()`.
    ///
    /// # Errors
    ///
    /// What `LRANGE` throws.
    pub fn advance(&mut self) -> Result<(), Exception> {
        if self.elements.is_empty() && self.fetchmore {
            self.fetch()?;
        }
        if let Some((_, value)) = shift(&mut self.elements) {
            self.position += 1;
            self.current = value;
        } else {
            self.valid = false;
        }
        Ok(())
    }

    /// `valid()`.
    pub const fn valid(&self) -> bool {
        self.valid
    }
}

/// `foreach ($iterator as $key => $value)`.
impl<C: ClientInterface + ?Sized> Iterator for ListKey<'_, C> {
    type Item = Result<(i64, Value), Exception>;

    fn next(&mut self) -> Option<Self::Item> {
        let moved = if self.started {
            self.advance()
        } else {
            self.rewind()
        };
        self.started = true;
        if let Err(exception) = moved {
            self.valid = false;
            return Some(Err(exception));
        }
        self.valid
            .then(|| Ok((self.position, self.current.clone())))
    }
}
