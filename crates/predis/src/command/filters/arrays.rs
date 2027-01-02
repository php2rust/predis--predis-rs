//! Port of the `setArguments()` of the commands of arrays (`AR*`).
//!
//! Upstream: predis/predis src/Command/Redis/ARDEL.php src/Command/Redis/ARDELRANGE.php src/Command/Redis/ARGREP.php src/Command/Redis/ARINFO.php src/Command/Redis/ARINSERT.php src/Command/Redis/ARLASTITEMS.php src/Command/Redis/ARMGET.php src/Command/Redis/ARMSET.php src/Command/Redis/AROP.php src/Command/Redis/ARRING.php src/Command/Redis/ARSCAN.php src/Command/Redis/ARSET.php

#![expect(clippy::doc_markdown, reason = "the upstream paths are not code")]
#![expect(
    clippy::needless_pass_by_value,
    clippy::unnecessary_wraps,
    reason = "the functions have the signature of the command table"
)]

use php2rs_compatibility_tools::value::functions::strtoupper;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};

use super::{push_pairs, push_value, truthy};
use crate::command::traits::{Arguments, in_enum, unexpected};
use crate::php::{at, exists, push, push_all};

pub(in crate::command) fn ardelrange(arguments: PhpArray) -> Arguments {
    let Value::Array(ranges) = at(&arguments, 1) else {
        return Ok(arguments);
    };
    if arguments.len() != 2 {
        return Ok(arguments);
    }
    let mut flat = php_array![at(&arguments, 0)];
    for range in ranges.values() {
        match range {
            Value::Array(pair) => push_all(&mut flat, &[at(pair, 0), at(pair, 1)]),
            index => push(&mut flat, index.clone()),
        }
    }
    Ok(flat)
}

/// The upper-case name, which must be one of `names`.
fn one_of(names: &[&str], value: &Value, argument: &str) -> Result<Value, crate::Exception> {
    if in_enum(names, value)? {
        Ok(Value::String(strtoupper(value)?))
    } else {
        Err(unexpected(format!(
            "{argument} accepts only: {} values",
            names.join(", ")
        )))
    }
}

/// `[key, start, end, predicates, ?combinator, ?limit, ?withValues, ?noCase]`.
pub(in crate::command) fn argrep(arguments: PhpArray) -> Arguments {
    if arguments.len() < 4 {
        return Ok(arguments);
    }
    let mut processed = arguments.slice(0, Some(3), false);
    if let Value::Array(predicates) = at(&arguments, 3) {
        for predicate in predicates.values() {
            let Some(pair) = predicate.as_array().filter(|pair| pair.len() == 2) else {
                return Err(unexpected("Each predicate must be a [type, value] pair"));
            };
            let types = ["EXACT", "MATCH", "GLOB", "RE"];
            push(
                &mut processed,
                one_of(&types, &at(pair, 0), "Predicate type")?,
            );
            push(&mut processed, at(pair, 1));
        }
    }
    let combinator = at(&arguments, 4);
    if !combinator.is_null() {
        let combinators = ["AND", "OR"];
        push(
            &mut processed,
            one_of(&combinators, &combinator, "Combinator argument")?,
        );
    }
    push_value(&mut processed, "LIMIT", at(&arguments, 5));
    for (index, flag) in [(6, "WITHVALUES"), (7, "NOCASE")] {
        if truthy(&arguments, index) {
            push(&mut processed, flag);
        }
    }
    Ok(processed)
}

pub(in crate::command) fn arinfo(arguments: PhpArray) -> Arguments {
    let mut processed = php_array![at(&arguments, 0)];
    if truthy(&arguments, 1) {
        push(&mut processed, "FULL");
    }
    Ok(processed)
}

pub(in crate::command) fn arlastitems(arguments: PhpArray) -> Arguments {
    let mut processed = php_array![at(&arguments, 0), at(&arguments, 1)];
    if truthy(&arguments, 2) {
        push(&mut processed, "REV");
    }
    Ok(processed)
}

pub(in crate::command) fn armset(arguments: PhpArray) -> Arguments {
    if arguments.len() == 2
        && let Value::Array(pairs) = at(&arguments, 1)
    {
        let mut flat = php_array![at(&arguments, 0)];
        push_pairs(&mut flat, &pairs);
        return Ok(flat);
    }
    Ok(arguments)
}

/// `[key, start, end, operation, ?matchValue]`.
pub(in crate::command) fn arop(arguments: PhpArray) -> Arguments {
    const OPERATIONS: &[&str] = &["SUM", "MIN", "MAX", "AND", "OR", "XOR", "MATCH", "USED"];
    if arguments.len() < 4 {
        return Ok(arguments);
    }
    let operation = one_of(OPERATIONS, &at(&arguments, 3), "Operation argument")?;
    let is_match = crate::php::is(&operation, "MATCH");
    let mut processed = arguments.slice(0, Some(3), false);
    push(&mut processed, operation);
    if is_match {
        if !exists(&arguments, 4) {
            return Err(unexpected("MATCH operation requires a value argument"));
        }
        push(&mut processed, at(&arguments, 4));
    }
    Ok(processed)
}

/// `ARRING` and `ARSET`: a list of values after the second argument.
pub(in crate::command) fn index_and_values(arguments: PhpArray) -> Arguments {
    if arguments.len() == 3
        && let Value::Array(values) = at(&arguments, 2)
    {
        return Ok(PhpArray::merge(&[
            &php_array![at(&arguments, 0), at(&arguments, 1)],
            &values,
        ]));
    }
    Ok(arguments)
}

/// `[key, start, end, ?limit]`.
pub(in crate::command) fn arscan(arguments: PhpArray) -> Arguments {
    let mut processed = php_array![at(&arguments, 0), at(&arguments, 1), at(&arguments, 2)];
    push_value(&mut processed, "LIMIT", at(&arguments, 3));
    Ok(processed)
}
