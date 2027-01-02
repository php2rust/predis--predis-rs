//! Short names for what the command classes do with PHP arrays, next to
//! `php2rs_compatibility_tools::value::functions`.
//!
//! A missing key reads as `null`, as in PHP, but without PHP's warning.
//!
//! Upstream: none

use std::sync::{Condvar, Mutex, MutexGuard};
use std::thread::{self, ThreadId};

use php2rs_compatibility_tools::value::url::bin2hex;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value};

use crate::exception::{Exception, ExceptionClass};

/// `new TypeError()` for an argument of the wrong type.
fn type_error(function: &str, argument: &str, expected: &str, given: &Value) -> Exception {
    Exception::new(
        ExceptionClass::TypeError,
        format!(
            "{function}(): Argument {argument} must be of type {expected}, {} given",
            given.value_name()
        ),
    )
}

/// `$array[$index] ?? null`.
pub fn at(array: &PhpArray, index: i64) -> Value {
    array.get(&Key::Int(index)).cloned().unwrap_or_default()
}

/// `$value[$index] ?? null` for a value that may not be an array.
pub fn item(value: &Value, index: i64) -> Value {
    value.as_array().map_or(Value::Null, |a| at(a, index))
}

/// `$array[$name] ?? null`.
pub fn named(array: &PhpArray, name: &str) -> Value {
    array.get(&Key::from(name)).cloned().unwrap_or_default()
}

/// `array_key_exists($index, $array)`.
pub fn exists(array: &PhpArray, index: i64) -> bool {
    array.contains_key(&Key::Int(index))
}

/// `$array[] = $value`.
pub fn push(array: &mut PhpArray, value: impl Into<Value>) {
    // PHP refuses only after the key PHP_INT_MAX.
    let _ = array.push(value.into());
}

/// `array_push($array, ...$values)`.
pub fn push_all<'a>(array: &mut PhpArray, values: impl IntoIterator<Item = &'a Value>) {
    for value in values {
        push(array, value.clone());
    }
}

/// The array that the function `function` needs as its argument
/// `argument`.
pub fn array_of<'a>(
    function: &str,
    argument: &str,
    value: &'a Value,
) -> Result<&'a PhpArray, Exception> {
    value
        .as_array()
        .ok_or_else(|| type_error(function, argument, "array", value))
}

/// The array of `count($value)`.
pub fn countable(value: &Value) -> Result<&PhpArray, Exception> {
    value
        .as_array()
        .ok_or_else(|| type_error("count", "#1 ($value)", "Countable|array", value))
}

/// `count($array)`.
pub fn count(array: &PhpArray) -> i64 {
    i64::try_from(array.len()).unwrap_or(i64::MAX)
}

/// The key that PHP uses for `$array[$value]`.
pub fn key(value: &Value) -> Result<Key, Exception> {
    Key::from_value(value).ok_or_else(|| {
        Exception::new(
            ExceptionClass::TypeError,
            format!(
                "Cannot access offset of type {} on array",
                value.value_name()
            ),
        )
    })
}

/// `$value === $text`.
pub fn is(value: &Value, text: &str) -> bool {
    matches!(value, Value::String(s) if s.as_bytes() == text.as_bytes())
}

/// `bin2hex()`.
pub fn hexadecimal(bytes: &[u8]) -> String {
    String::from_utf8_lossy(&bin2hex(bytes)).into_owned()
}

/// Locks, also after a panic of another thread while it had the lock: the
/// values here are whole between any two statements.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    loop {
        if let Ok(guard) = mutex.lock() {
            return guard;
        }
        mutex.clear_poison();
    }
}

/// A lock that one thread has at a time, and may take again while it has
/// it: a transaction has the turn of its connection, and so do its
/// commands.
#[derive(Debug, Default)]
pub struct Turn {
    owner: Mutex<Option<(ThreadId, usize)>>,
    free: Condvar,
}

impl Turn {
    /// Waits until no other thread has the turn, then takes it.
    pub fn begin(&self) {
        let this = thread::current().id();
        let mut owner = lock(&self.owner);
        loop {
            match &mut *owner {
                None => {
                    *owner = Some((this, 1));
                    return;
                }
                Some((thread, count)) if *thread == this => {
                    *count += 1;
                    return;
                }
                Some(_) => {}
            }
            let owner_again = self.free.wait(owner);
            owner = owner_again.unwrap_or_else(|_| lock(&self.owner));
        }
    }

    /// Gives back what one [`Self::begin`] took.
    pub fn end(&self) {
        let mut owner = lock(&self.owner);
        *owner = owner.and_then(|(thread, count)| (count > 1).then(|| (thread, count - 1)));
        if owner.is_none() {
            self.free.notify_one();
        }
    }
}
