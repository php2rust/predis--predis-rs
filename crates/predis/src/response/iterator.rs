//! Port of Predis\Response\Iterator: an array reply whose elements are read
//! from the server when they are asked for.
//!
//! Upstream: predis/predis src/Response/Iterator/MultiBulk.php src/Response/Iterator/MultiBulkIterator.php src/Response/Iterator/MultiBulkTuple.php

use std::sync::{self, Mutex};

use php2rs_compatibility_tools::value::iteration::PhpIterator;
use php2rs_compatibility_tools::value::{PhpArray, PhpObject, Thrown, Value};

use crate::connection::SharedNode;
use crate::exception::{Exception, ExceptionClass};
use crate::php::lock;

/// Where an iterator is.
#[derive(Debug)]
struct State {
    current: Value,
    position: usize,
}

impl State {
    const fn at_start(current: Value) -> Mutex<Self> {
        Mutex::new(Self {
            current,
            position: 0,
        })
    }
}

/// The reply that the handles of a [`MultiBulk`] read.
#[derive(Debug)]
struct Reply {
    connection: SharedNode,
    size: usize,
    state: Mutex<State>,
}

/// `Predis\Response\Iterator\MultiBulk`; its clones are the same iterator.
///
/// Dropped before its end, it disconnects: the replies that it has not read
/// would be taken for those of the next command.
#[expect(
    clippy::disallowed_types,
    reason = "the client gives a PHP value, whose copies are one iterator, and MultiBulkTuple reads the same one"
)]
#[derive(Debug, Clone)]
pub struct MultiBulk(sync::Arc<Reply>);

impl MultiBulk {
    /// `new MultiBulk($connection, $size)`: reads the first element.
    ///
    /// # Errors
    ///
    /// As [`NodeConnection::read`](crate::connection::NodeConnection::read).
    pub fn new(connection: SharedNode, size: usize) -> Result<Self, Exception> {
        let current = if size > 0 {
            connection.read()?.into_value()
        } else {
            Value::Null
        };
        let reply = Reply {
            connection,
            size,
            state: State::at_start(current),
        };
        Ok(Self(reply.into()))
    }

    /// The iterator that a value is, such as the reply of a client.
    pub fn from_value(value: &Value) -> Option<Self> {
        let Value::Object(object) = value else {
            return None;
        };
        object.downcast_ref::<Self>().cloned()
    }

    /// `current()`.
    pub fn current(&self) -> Value {
        lock(&self.0.state).current.clone()
    }

    /// `key()`, and `getPosition()`.
    pub fn position(&self) -> usize {
        lock(&self.0.state).position
    }

    /// `next()`: reads the next element.
    ///
    /// # Errors
    ///
    /// As [`Self::new`].
    pub fn advance(&self) -> Result<(), Exception> {
        let mut state = lock(&self.0.state);
        state.position += 1;
        if state.position < self.0.size {
            state.current = self.0.connection.read()?.into_value();
        }
        drop(state);
        Ok(())
    }

    /// `valid()`.
    pub fn is_valid(&self) -> bool {
        self.position() < self.0.size
    }

    /// `count()`.
    pub fn count(&self) -> usize {
        self.0.size
    }

    /// `drop()`: reads the elements that are left.
    ///
    /// # Errors
    ///
    /// As [`Self::new`].
    pub fn discard(&self) -> Result<(), Exception> {
        while self.is_valid() {
            self.advance()?;
        }
        Ok(())
    }

    /// `drop(true)`: disconnects unless every element was read.
    pub fn abort(&self) {
        self.0.abort();
    }

    /// `iterator_to_array($iterator)`.
    ///
    /// # Errors
    ///
    /// As [`Self::new`].
    pub fn to_array(&self) -> Result<PhpArray, Exception> {
        let mut values = Vec::new();
        while self.is_valid() {
            values.push(self.current());
            self.advance()?;
        }
        Ok(PhpArray::list(values))
    }
}

impl Reply {
    fn abort(&self) {
        let mut state = lock(&self.state);
        let is_valid = state.position < self.size;
        state.position = self.size;
        drop(state);
        if is_valid {
            self.connection.disconnect();
        }
    }
}

/// `__destruct()`.
impl Drop for Reply {
    fn drop(&mut self) {
        self.abort();
    }
}

impl PhpObject for MultiBulk {
    fn class(&self) -> &'static str {
        "Predis\\Response\\Iterator\\MultiBulk"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn instance_of(&self, class: &str) -> bool {
        [
            "Predis\\Response\\Iterator\\MultiBulkIterator",
            "Predis\\Response\\ResponseInterface",
            "Iterator",
            "Traversable",
            "Countable",
        ]
        .iter()
        .any(|parent| class.eq_ignore_ascii_case(parent))
    }

    fn php_count(&self) -> Option<Result<i64, Thrown>> {
        Some(Ok(i64::try_from(self.count()).unwrap_or(i64::MAX)))
    }

    fn iterator(&self) -> Option<Result<Box<dyn PhpIterator>, Thrown>> {
        Some(Ok(Box::new(self.clone())))
    }
}

impl PhpIterator for MultiBulk {
    /// Nothing: what was read is gone.
    fn rewind(&mut self) -> Result<(), Thrown> {
        Ok(())
    }

    fn valid(&mut self) -> Result<bool, Thrown> {
        Ok(self.is_valid())
    }

    fn current(&mut self) -> Result<Value, Thrown> {
        Ok(Self::current(self))
    }

    fn key(&mut self) -> Result<Value, Thrown> {
        let position = i64::try_from(self.position()).unwrap_or(i64::MAX);
        Ok(Value::Int(position))
    }

    fn next(&mut self) -> Result<(), Thrown> {
        self.advance().map_err(Thrown::from)
    }
}

/// `Predis\Response\Iterator\MultiBulkTuple`: the elements of a
/// [`MultiBulk`] in pairs.
#[derive(Debug)]
pub struct MultiBulkTuple {
    iterator: MultiBulk,
    size: usize,
    state: Mutex<State>,
}

impl MultiBulkTuple {
    /// `new MultiBulkTuple($iterator)`.
    ///
    /// # Errors
    ///
    /// An `InvalidArgumentException` for an iterator that has moved, an
    /// `UnexpectedValueException` for one with an odd size, or what reading
    /// the first pair throws.
    pub fn new(iterator: MultiBulk) -> Result<Self, Exception> {
        if iterator.position() != 0 {
            return Err(Exception::new(
                ExceptionClass::InvalidArgument,
                "Cannot initialize a tuple iterator using an already initiated iterator.",
            ));
        }
        if !iterator.count().is_multiple_of(2) {
            return Err(Exception::new(
                ExceptionClass::UnexpectedValue,
                "Invalid response size for a tuple iterator.",
            ));
        }
        let size = iterator.count() / 2;
        let current = if size > 0 {
            pair(&iterator)?
        } else {
            Value::Null
        };
        Ok(Self {
            iterator,
            size,
            state: State::at_start(current),
        })
    }

    /// `getInnerIterator()`.
    pub const fn inner(&self) -> &MultiBulk {
        &self.iterator
    }

    /// `current()`: `[$key, $value]`.
    pub fn current(&self) -> Value {
        lock(&self.state).current.clone()
    }

    /// `key()`.
    pub fn position(&self) -> usize {
        lock(&self.state).position
    }

    /// `next()`.
    ///
    /// # Errors
    ///
    /// As [`MultiBulk::advance`].
    pub fn advance(&self) -> Result<(), Exception> {
        let mut state = lock(&self.state);
        state.position += 1;
        if state.position < self.size {
            state.current = pair(&self.iterator)?;
        }
        drop(state);
        Ok(())
    }

    /// `valid()`.
    pub fn is_valid(&self) -> bool {
        self.position() < self.size
    }

    /// `count()`: the pairs.
    pub const fn count(&self) -> usize {
        self.size
    }
}

/// `getValue()`: the next two elements.
fn pair(iterator: &MultiBulk) -> Result<Value, Exception> {
    let key = iterator.current();
    iterator.advance()?;
    let value = iterator.current();
    iterator.advance()?;
    Ok(Value::Array(PhpArray::list([key, value])))
}

/// `__destruct()`.
impl Drop for MultiBulkTuple {
    fn drop(&mut self) {
        self.iterator.abort();
    }
}
