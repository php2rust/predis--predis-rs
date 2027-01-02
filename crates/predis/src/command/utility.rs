//! Port of the helpers of the command classes.
//!
//! Upstream: predis/predis src/Command/Redis/Utils/CommandUtility.php src/Command/Redis/Utils/VectorUtility.php

use php2rs_compatibility_tools::hash::{self, Output};
use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Value, ops};

use super::traits::unexpected;
use crate::exception::{Exception, ExceptionClass};
use crate::php::{at, count, key, push};

/// What the callback of [`array_to_dictionary`] gives for a name and its
/// value.
pub type Pair = fn(Value, Value) -> (Value, Value);

/// `CommandUtility::arrayToDictionary($array, $callback, $recursive)`: a
/// list of names and values as a map. `callback` is not called for a value
/// that is an array.
///
/// # Errors
///
/// An `UnexpectedValueException` for an odd number of elements, and a
/// `TypeError` for a name that cannot be a key.
pub fn array_to_dictionary(
    array: &PhpArray,
    callback: Option<Pair>,
    recursive: bool,
) -> Result<PhpArray, Exception> {
    if !array.len().is_multiple_of(2) {
        return Err(unexpected("Array must have an even number of arguments"));
    }
    let mut dictionary = PhpArray::new();
    for i in (0..count(array)).step_by(2) {
        let (name, value) = (at(array, i), at(array, i + 1));
        let (name, value) = match (&value, callback) {
            (Value::Array(nested), _) if recursive => {
                let nested = array_to_dictionary(nested, callback, recursive)?;
                (name, Value::Array(nested))
            }
            (Value::Array(_), _) | (_, None) => (name, value),
            (_, Some(callback)) => callback(name, value),
        };
        dictionary.insert(key(&name)?, value);
    }
    Ok(dictionary)
}

/// `CommandUtility::dictionaryToArray($dict)`: the keys, each with its
/// value after it.
pub fn dictionary_to_array(dictionary: &PhpArray) -> PhpArray {
    PhpArray::list(
        dictionary
            .iter()
            .flat_map(|(key, value)| [key.to_value(), value.clone()]),
    )
}

/// `CommandUtility::xxh3Hash($value)`: the digest of a value as the
/// conditions of `DELEX` and `SET` compare it.
///
/// # Errors
///
/// None in practice: the algorithm is always there.
pub fn xxh3_hash(value: &[u8]) -> Result<PhpString, Exception> {
    hash::hash(b"xxh3", value, Output::Hex)
        .map_err(|thrown| Exception::new(ExceptionClass::Error, thrown.to_string()))
}

/// `VectorUtility::toBlob($vector)`: the components as 32-bit floats in
/// the byte order of the machine (`pack('f*', ...)`).
pub fn to_blob(vector: &[f64]) -> Vec<u8> {
    #[expect(clippy::cast_possible_truncation, reason = "pack('f') rounds too")]
    let components = vector.iter().map(|&component| component as f32);
    components.flat_map(f32::to_ne_bytes).collect()
}

/// `VectorUtility::toArray($vector)`: the components of a blob, from the
/// key 1 on (`unpack('f*', ...)`). Bytes after the last whole component
/// are left out.
pub fn to_array(vector: &[u8]) -> PhpArray {
    let (components, _) = vector.as_chunks::<4>();
    (1_i64..)
        .zip(components)
        .map(|(i, bytes)| {
            let component = f64::from(f32::from_ne_bytes(*bytes));
            (Key::Int(i), Value::Float(component))
        })
        .collect()
}

/// `[$name, (float) $value]`.
#[expect(
    clippy::needless_pass_by_value,
    reason = "a callback of array_to_dictionary()"
)]
pub(super) fn float_pair(name: Value, value: Value) -> (Value, Value) {
    (name, Value::Float(ops::to_float(&value)))
}

/// A map as the list of its `[$key, $value]` pairs, which RESP2 gives; any
/// other value stays.
pub(super) fn map_to_pairs(data: Value) -> Value {
    match data {
        Value::Array(map) if !map.is_list() => {
            let mut pairs = PhpArray::new();
            for (name, value) in &map {
                let pair = PhpArray::list([name.to_value(), value.clone()]);
                push(&mut pairs, pair);
            }
            Value::Array(pairs)
        }
        other => other,
    }
}
