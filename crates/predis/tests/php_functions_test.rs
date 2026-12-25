//! The array, string and math functions of `php2rs-compatibility-tools` that the
//! command classes use, against the calls that
//! `oracle/recorders/php_functions.php` made in PHP.
//!
//! Upstream: none

use php2rs_compatibility_tools::value::functions::{
    array_change_key_case, array_merge, array_pop, array_slice, round, strtolower, strtoupper,
};
use php2rs_compatibility_tools::value::json::decode_assoc;
use php2rs_compatibility_tools::value::{Key, KeyCase, PhpArray, Thrown, Value, ops};

/// `$array[$key] ?? null`.
fn at(array: &PhpArray, key: impl Into<Key>) -> Value {
    array.get(&key.into()).cloned().unwrap_or_default()
}

/// A recorded call, with the function of php2rs-compatibility-tools.
fn called(function: &str, with: &PhpArray) -> Result<Value, Thrown> {
    let argument = |index: i64| at(with, index);
    let int = |index| ops::to_int(&argument(index));
    Ok(match function {
        "array_slice" => {
            let length = (with.len() > 2).then(|| int(2));
            array_slice(&argument(0), int(1), length, false)?.into()
        }
        "array_merge" => {
            let arrays: Vec<Value> = with.values().cloned().collect();
            array_merge(&arrays)?.into()
        }
        "array_pop, []=" => {
            let mut array = argument(0);
            let popped = array_pop(&mut array)?;
            let left = array.clone();
            if let Value::Array(array) = &mut array {
                // PHP refuses only after the key PHP_INT_MAX.
                let _ = array.push("next".into());
            }
            PhpArray::list([popped, left, array]).into()
        }
        "array_change_key_case" => array_change_key_case(&argument(0), KeyCase::Upper)?.into(),
        "strtoupper" => strtoupper(&argument(0))?.into(),
        "strtolower" => strtolower(&argument(0))?.into(),
        "round" => round(&argument(0), int(1))?.into(),
        other => panic!("an unknown function {other}"),
    })
}

/// Whether `actual` is what PHP recorded in `call`.
fn is_same(call: &PhpArray, actual: &Result<Value, Thrown>) -> bool {
    match actual {
        // The bits too: `===` takes -0.0 for 0.0.
        Ok(Value::Float(actual)) => {
            matches!(at(call, "returns"), Value::Float(returned)
                if returned.to_bits() == actual.to_bits())
        }
        Ok(actual) => {
            call.contains_key(&Key::from("returns")) && at(call, "returns").identical(actual)
        }
        Err(thrown) => {
            let thrown = [
                Value::from(thrown.class.as_str()),
                Value::from(thrown.message.clone()),
            ];
            at(call, "throws").identical(&PhpArray::list(thrown).into())
        }
    }
}

#[test]
fn php2rust_value_does_as_php_does() {
    let json = include_bytes!("data/php_functions.json");
    let calls = decode_assoc(json, 512, false).unwrap();
    let calls = calls.as_array().unwrap();
    assert_ne!(0, calls.len(), "no recorded call");
    let failures: Vec<String> = calls
        .values()
        .filter_map(Value::as_array)
        .filter_map(|call| {
            let function = at(call, "call").to_php_string().unwrap();
            let with = at(call, "with");
            let actual = called(&function.to_string_lossy(), with.as_array().unwrap());
            (!is_same(call, &actual)).then(|| format!("{call:?}\n    Rust: {actual:?}"))
        })
        .collect();
    assert!(
        failures.is_empty(),
        "{} of {} calls differ from PHP:\n{}",
        failures.len(),
        calls.len(),
        failures.join("\n")
    );
}
