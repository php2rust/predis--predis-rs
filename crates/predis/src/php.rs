//! The PHP functions that the command classes are written with, for
//! [`PhpArray`] and [`Value`]. compatibility-tools has them only for its
//! generated-code runtime; this is a private stand-in until `php2rust-value`
//! offers them.
//!
//! A missing key reads as `null`, as in PHP, but without PHP's warning.
//!
//! Upstream: none

use php_value::{Key, PhpArray, PhpString, Value};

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

/// `array_pop($array)`: the next key is the popped one again, if that was
/// the highest.
pub fn pop(array: &mut PhpArray) -> Value {
    let Some((last, value)) = array.last().map(|(k, v)| (k.clone(), v.clone())) else {
        return Value::Null;
    };
    let next = array.next_index();
    array.remove(&last);
    if let Key::Int(last) = last
        && next == last.checked_add(1)
    {
        // `remove()` keeps the next key, so the array is built again; a
        // value for a moment before the next key sets that.
        *array = array.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        if let Some(before) = last.checked_sub(1).map(Key::Int)
            && !array.contains_key(&before)
        {
            array.insert(before.clone(), Value::Null);
            array.remove(&before);
        }
    }
    value
}

/// `array_merge(...$arrays)`: int keys are numbered again, a later string
/// key replaces an earlier one.
pub fn merge<'a>(arrays: impl IntoIterator<Item = &'a PhpArray>) -> PhpArray {
    let mut merged = PhpArray::new();
    for (key, value) in arrays.into_iter().flat_map(PhpArray::iter) {
        match key {
            Key::Int(_) => push(&mut merged, value.clone()),
            Key::Str(_) => merged.insert(key.clone(), value.clone()),
        }
    }
    merged
}

/// `array_slice($array, $offset, $length)`, the offset not negative.
pub fn slice(array: &PhpArray, offset: usize, length: Option<usize>) -> PhpArray {
    let part: PhpArray = array
        .iter()
        .skip(offset)
        .take(length.unwrap_or(usize::MAX))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    merge([&part])
}

/// `array_change_key_case($value, CASE_UPPER)`.
pub fn upper_keys(value: &Value) -> Result<PhpArray, Exception> {
    Ok(array_of("array_change_key_case", "#1 ($array)", value)?
        .iter()
        .map(|(key, value)| {
            let key = match key {
                Key::Int(_) => key.clone(),
                Key::Str(name) => Key::from(PhpString::from(name.to_ascii_uppercase())),
            };
            (key, value.clone())
        })
        .collect())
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

/// `strtoupper($value)`.
pub fn upper(value: &Value) -> Result<PhpString, Exception> {
    value
        .to_php_string_or_stringable()
        .map(|s| PhpString::from(s.to_ascii_uppercase()))
        .ok_or_else(|| type_error("strtoupper", "#1 ($string)", "string", value))
}

/// `strtolower($value)`.
pub fn lower(value: &Value) -> Result<PhpString, Exception> {
    value
        .to_php_string_or_stringable()
        .map(|s| PhpString::from(s.to_ascii_lowercase()))
        .ok_or_else(|| type_error("strtolower", "#1 ($string)", "string", value))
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

/// `round($value, $precision)`: a half away from zero. The number is
/// rounded up when it is not below the float next to the half, so that
/// 1.005 is 1.01, though its exact value is a little less than the half.
/// This also has PHP's results near the limit of a float's digits, which
/// are not always the nearest ones.
pub fn round(value: f64, precision: i32) -> f64 {
    // From here on a float has no digits to round.
    const LIMIT: f64 = 1e16;
    let Ok(power) = format!("1e{}", precision.unsigned_abs()).parse::<f64>() else {
        return value;
    };
    let unscaled = |scaled: f64| {
        if precision < 0 {
            scaled * power
        } else {
            scaled / power
        }
    };
    let number = value.abs();
    let scaled = if precision < 0 {
        number / power
    } else {
        number * power
    };
    let is_integer = precision == 0 && number.floor().to_bits() == number.to_bits();
    if is_integer || scaled.is_nan() || scaled >= LIMIT {
        return value;
    }
    let below = scaled.floor();
    let half = below + 0.5;
    let rounded = if number >= unscaled(half) {
        half.floor() + 1.0
    } else {
        below
    };
    unscaled(rounded).copysign(value)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code: a panic is a failure")]
mod tests {
    use php_value::json::decode_assoc;
    use php_value::ops;

    use super::*;

    /// A recorded call, with the function of this file.
    fn called(function: &str, with: &PhpArray) -> Result<Value, Exception> {
        let argument = |index| at(with, index);
        let array = |index| argument(index).as_array().cloned().unwrap();
        let size = |value: &Value| usize::try_from(ops::to_int(value)).unwrap();
        Ok(match function {
            "array_slice" => {
                let length = exists(with, 2).then(|| size(&argument(2)));
                slice(&array(0), size(&argument(1)), length).into()
            }
            "array_merge" => merge(with.values().map(|array| array.as_array().unwrap())).into(),
            "array_pop, []=" => {
                let mut array = array(0);
                let popped = pop(&mut array);
                let left = array.clone();
                push(&mut array, "next");
                PhpArray::list([popped, left.into(), array.into()]).into()
            }
            "array_change_key_case" => upper_keys(&argument(0))?.into(),
            "strtoupper" => upper(&argument(0))?.into(),
            "strtolower" => lower(&argument(0))?.into(),
            "round" => {
                let precision = i32::try_from(ops::to_int(&argument(1))).unwrap();
                round(ops::to_float(&argument(0)), precision).into()
            }
            other => panic!("an unknown function {other}"),
        })
    }

    /// The calls that `oracle/recorders/php_functions.php` made in PHP.
    #[test]
    fn does_as_php_does() {
        let json = include_bytes!("../tests/data/php_functions.json");
        let calls = decode_assoc(json, 512, false).unwrap();
        let calls = calls.as_array().unwrap();
        assert_ne!(0, calls.len(), "no recorded call");
        let mut failures = Vec::new();
        for call in calls.values().filter_map(Value::as_array) {
            let function = named(call, "call").to_php_string().unwrap();
            let with = named(call, "with");
            let actual = called(&function.to_string_lossy(), with.as_array().unwrap());
            let is_same = match &actual {
                // The bits too: `===` takes -0.0 for 0.0.
                Ok(Value::Float(actual)) => {
                    matches!(named(call, "returns"), Value::Float(returned)
                        if returned.to_bits() == actual.to_bits())
                }
                Ok(actual) => {
                    call.contains_key(&Key::from("returns"))
                        && named(call, "returns").identical(actual)
                }
                Err(thrown) => {
                    let thrown = [thrown.class.name(), thrown.message.as_str()];
                    let thrown = PhpArray::list(thrown.map(Value::from));
                    named(call, "throws").identical(&thrown.into())
                }
            };
            if !is_same {
                failures.push(format!("{call:?}\n    Rust: {actual:?}"));
            }
        }
        assert!(
            failures.is_empty(),
            "{} of {} calls differ from PHP:\n{}",
            failures.len(),
            calls.len(),
            failures.join("\n")
        );
    }
}
