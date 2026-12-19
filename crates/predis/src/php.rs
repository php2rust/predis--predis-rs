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

/// `array_pop($array)`.
pub fn pop(array: &mut PhpArray) -> Value {
    let Some((last, value)) = array.last().map(|(k, v)| (k.clone(), v.clone())) else {
        return Value::Null;
    };
    // Built again, not `remove()`: the next key is lowered too.
    *array = array
        .iter()
        .filter(|(k, _)| **k != last)
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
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

/// `round($value, 5)`: PHP rounds the shortest decimal text of the number,
/// a half away from zero, not its exact binary value.
pub fn round5(value: f64) -> f64 {
    let text = value.abs().to_string();
    let Some((kept, rest)) = text
        .split_once('.')
        .and_then(|(_, fraction)| fraction.split_at_checked(5))
    else {
        return value;
    };
    let whole = text.split('.').next().unwrap_or_default();
    let up = u128::from(rest.as_bytes().first().is_some_and(|&digit| digit >= b'5'));
    format!("{whole}{kept}")
        .parse::<u128>()
        .ok()
        .and_then(|scaled| format!("{}e-5", scaled + up).parse::<f64>().ok())
        .map_or(value, |rounded| rounded.copysign(value))
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    /// Recorded with `round($value, 5)` in PHP 8.4.27.
    #[rstest]
    #[case(2_281.859_995, 2_281.86)]
    #[case(77.052_005, 77.052_01)]
    #[case(9_659.072_975, 9_659.072_98)]
    #[case(-1.000_005, -1.000_01)]
    #[case(13.361_389_338_970_184, 13.361_39)]
    #[case(166.274_2, 166.274_2)]
    #[case(0.000_004, 0.0)]
    #[case(1e22, 1e22)]
    fn rounds_as_php(#[case] value: f64, #[case] expected: f64) {
        assert_eq!(expected.to_bits(), round5(value).to_bits());
    }
}
