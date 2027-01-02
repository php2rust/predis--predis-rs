//! Port of the `setArguments()` of the commands of vector sets (`V*`).
//!
//! Upstream: predis/predis src/Command/Redis/VADD.php src/Command/Redis/VEMB.php src/Command/Redis/VGETATTR.php src/Command/Redis/VLINKS.php src/Command/Redis/VRANDMEMBER.php src/Command/Redis/VSETATTR.php src/Command/Redis/VSIM.php

#![expect(clippy::doc_markdown, reason = "the upstream paths are not code")]
#![expect(
    clippy::needless_pass_by_value,
    clippy::unnecessary_wraps,
    reason = "the functions have the signature of the command table"
)]

use php2rs_compatibility_tools::value::{PhpArray, Value, json, php_array};

use super::push_value;
use crate::command::traits::{Arguments, unexpected};
use crate::php::{at, count, countable, push, push_all};

/// `json_encode($value)`.
fn json_encode(value: &Value) -> Value {
    json::encode(value, 0, 512)
        .ok()
        .and_then(|encoded| encoded.json)
        .map_or(Value::Bool(false), Value::from)
}

/// `isset($arguments[$index]) && false !== $arguments[$index]`.
fn is_on(arguments: &PhpArray, index: i64) -> bool {
    !matches!(at(arguments, index), Value::Null | Value::Bool(false))
}

/// `VALUES count value ...`.
fn push_values(processed: &mut PhpArray, vector: &PhpArray) {
    push(processed, "VALUES");
    push(processed, count(vector));
    push_all(processed, vector.values());
}

pub(in crate::command) fn vadd(arguments: PhpArray) -> Arguments {
    let mut processed = php_array![at(&arguments, 0)];
    push_value(&mut processed, "REDUCE", at(&arguments, 3));
    match at(&arguments, 1) {
        blob @ Value::String(_) => push_value(&mut processed, "FP32", blob),
        Value::Array(vector) => push_values(&mut processed, &vector),
        _ => {
            return Err(unexpected(
                "Vector should be rather 32 bit floating blob or array of floatings",
            ));
        }
    }
    push(&mut processed, at(&arguments, 2));
    if is_on(&arguments, 4) {
        push(&mut processed, "CAS");
    }
    let quantisation = at(&arguments, 5);
    if !quantisation.is_null() {
        push(&mut processed, quantisation);
    }
    push_value(&mut processed, "EF", at(&arguments, 6));
    match at(&arguments, 7) {
        Value::Null => {}
        text @ Value::String(_) => push_value(&mut processed, "SETATTR", text),
        attributes @ Value::Array(_) => {
            push_value(&mut processed, "SETATTR", json_encode(&attributes));
        }
        _ => {
            return Err(unexpected(
                "Attributes arguments should be a JSON string or associative array",
            ));
        }
    }
    push_value(&mut processed, "M", at(&arguments, 8));
    Ok(processed)
}

pub(in crate::command) fn vemb(arguments: PhpArray) -> Arguments {
    let mut processed = php_array![at(&arguments, 0), at(&arguments, 1)];
    if !at(&arguments, 2).is_null() {
        push(&mut processed, "RAW");
    }
    Ok(processed)
}

/// Whether `VEMB` asks for the raw reply.
pub(in crate::command) fn vemb_raw(arguments: &PhpArray) -> Option<bool> {
    (!at(arguments, 2).is_null()).then_some(true)
}

pub(in crate::command) fn vgetattr(mut arguments: PhpArray) -> Arguments {
    if matches!(arguments.last(), Some((_, Value::Bool(_)))) {
        arguments.pop();
    }
    Ok(arguments)
}

/// `VLINKS`: a boolean after the element, `false` too, asks for the scores.
pub(in crate::command) fn vlinks(mut arguments: PhpArray) -> Arguments {
    if matches!(arguments.last(), Some((_, Value::Bool(_)))) {
        arguments.pop();
        push(&mut arguments, "WITHSCORES");
    }
    Ok(arguments)
}

/// The last argument of `VGETATTR` and `VLINKS`, if it is a boolean.
pub(in crate::command) fn last_boolean(arguments: &PhpArray) -> Option<bool> {
    match arguments.last() {
        Some((_, Value::Bool(flag))) => Some(*flag),
        _ => None,
    }
}

pub(in crate::command) fn vrandmember(mut arguments: PhpArray) -> Arguments {
    if matches!(arguments.last(), Some((_, Value::Null))) {
        arguments.pop();
    }
    Ok(arguments)
}

pub(in crate::command) fn vsetattr(mut arguments: PhpArray) -> Arguments {
    let attributes = arguments.pop().unwrap_or_default();
    push(
        &mut arguments,
        if attributes.as_array().is_some() {
            json_encode(&attributes)
        } else {
            attributes
        },
    );
    Ok(arguments)
}

pub(in crate::command) fn vsim(arguments: PhpArray) -> Arguments {
    let mut processed = php_array![at(&arguments, 0)];
    match at(&arguments, 1) {
        query @ (Value::Null | Value::Array(_)) => push_values(&mut processed, countable(&query)?),
        element if is_on(&arguments, 2) => push_value(&mut processed, "ELE", element),
        blob => push_value(&mut processed, "FP32", blob),
    }
    if is_on(&arguments, 3) {
        push(&mut processed, "WITHSCORES");
    }
    for (index, name) in [
        (4, "COUNT"),
        (5, "EPSILON"),
        (6, "EF"),
        (7, "FILTER"),
        (8, "FILTER-EF"),
    ] {
        push_value(&mut processed, name, at(&arguments, index));
    }
    for (index, flag) in [(9, "TRUTH"), (10, "NOTHREAD")] {
        if is_on(&arguments, index) {
            push(&mut processed, flag);
        }
    }
    Ok(processed)
}

/// Whether `VSIM` asks for the scores.
pub(in crate::command) fn vsim_scores(arguments: &PhpArray) -> Option<bool> {
    is_on(arguments, 3).then_some(true)
}
