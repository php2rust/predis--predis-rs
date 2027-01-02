//! Port of the `setArguments()` of the commands with subcommands.
//!
//! Upstream: predis/predis src/Command/Redis/BLESS.php src/Command/Redis/CLIENT.php src/Command/Redis/FUNCTIONS.php src/Command/Redis/HIMPORT.php src/Command/Redis/HOTKEYS.php

#![expect(clippy::doc_markdown, reason = "the upstream paths are not code")]
#![expect(
    clippy::needless_pass_by_value,
    clippy::unnecessary_wraps,
    reason = "the functions have the signature of the command table"
)]

use php2rs_compatibility_tools::value::functions::{array_change_key_case, strtoupper};
use php2rs_compatibility_tools::value::{KeyCase, PhpArray, Value, ops, php_array};

use super::{empty, filter_arguments, push_value};
use crate::command::traits::Arguments;
use crate::exception::{Exception, ExceptionClass};
use crate::php::{at, count, countable, exists, is, named, push, push_all};

pub(in crate::command) fn bless(mut arguments: PhpArray) -> Arguments {
    if arguments.len() == 4 && strtoupper(&at(&arguments, 0))?.as_bytes() == b"SCAN" {
        // An argument that is no array is left out.
        let options = arguments.pop().unwrap_or_default();
        if options.as_array().is_some() {
            let options = array_change_key_case(&options, KeyCase::Upper)?;
            let number = named(&options, "COUNT");
            if !empty(&number) {
                push_value(&mut arguments, "COUNT", number);
            }
        }
    }
    Ok(arguments)
}

/// `CLIENT LIST`: `[type, ids...]` after the subcommand.
fn client_list(arguments: &PhpArray) -> Arguments {
    let mut processed = php_array![at(arguments, 0)];
    let kind = at(arguments, 1);
    if !kind.is_null() {
        push_value(
            &mut processed,
            "TYPE",
            Value::String(strtoupper(&kind)?),
        );
    }
    if exists(arguments, 2) {
        push(&mut processed, "ID");
        push_all(&mut processed, arguments.slice(2, None, false).values());
    }
    Ok(processed)
}

pub(in crate::command) fn client(arguments: PhpArray) -> Arguments {
    let subcommand = at(&arguments, 0).to_php_string().unwrap_or_default();
    let switch = |name: &str| {
        let mut processed = php_array![name];
        let modifier = at(&arguments, 1);
        if !modifier.is_null() {
            push(
                &mut processed,
                if modifier.is_truthy() { "ON" } else { "OFF" },
            );
        }
        processed
    };
    match subcommand.as_bytes() {
        b"LIST" => client_list(&arguments),
        b"NOEVICT" => Ok(switch("NO-EVICT")),
        b"NOTOUCH" => Ok(switch("NO-TOUCH")),
        b"SETINFO" => {
            let mut processed = php_array!["SETINFO"];
            let (name, value) = (at(&arguments, 1), at(&arguments, 2));
            if !name.is_null() && !value.is_null() {
                push(&mut processed, strtoupper(&name)?);
                push(&mut processed, value);
            }
            Ok(processed)
        }
        _ => Ok(arguments),
    }
}

/// `setLoadArguments()`: the last of more than two arguments is whether to
/// replace the library.
fn function_load(mut arguments: PhpArray) -> PhpArray {
    if arguments.len() <= 2 {
        return arguments;
    }
    let mut processed = php_array![at(&arguments, 0)];
    match arguments.pop().unwrap_or_default() {
        Value::Bool(true) => push(&mut processed, "REPLACE"),
        Value::Bool(false) => {}
        modifier => push(&mut processed, modifier),
    }
    push(&mut processed, at(&arguments, 1));
    processed
}

pub(in crate::command) fn function(arguments: PhpArray) -> Arguments {
    let subcommand = at(&arguments, 0);
    let upper_at = |index| {
        let value = at(&arguments, index);
        Ok::<_, Exception>(if value.is_null() {
            value
        } else {
            Value::String(strtoupper(&value)?)
        })
    };
    let processed = if is(&subcommand, "FLUSH") {
        php_array![subcommand, upper_at(1)?]
    } else if is(&subcommand, "RESTORE") {
        php_array![subcommand, at(&arguments, 1), upper_at(2)?]
    } else if is(&subcommand, "LIST") {
        let mut processed = php_array![subcommand];
        push_value(&mut processed, "LIBRARYNAME", at(&arguments, 1));
        if matches!(at(&arguments, 2), Value::Bool(true)) {
            push(&mut processed, "WITHCODE");
        }
        processed
    } else if is(&subcommand, "LOAD") {
        function_load(arguments)
    } else {
        arguments
    };
    Ok(filter_arguments(&processed))
}

/// `HIMPORT`: the fields or values may be an array; their order stays.
pub(in crate::command) fn himport(arguments: PhpArray) -> Arguments {
    let mut flattened = PhpArray::new();
    for argument in arguments.values() {
        match argument {
            Value::Array(values) => push_all(&mut flattened, values.values()),
            value => push(&mut flattened, value.clone()),
        }
    }
    Ok(flattened)
}

/// `NAME count value ...`.
fn push_counted(processed: &mut PhpArray, name: &str, list: &Value) -> Result<(), Exception> {
    let list = countable(list)?;
    push(processed, name);
    push(processed, count(list));
    push_all(processed, list.values());
    Ok(())
}

/// `HOTKEYS START`: `[metrics, ?count, ?duration, ?sample, ?slots]`.
pub(in crate::command) fn hotkeys(arguments: PhpArray) -> Arguments {
    let value_error = |message: &str| Exception::new(ExceptionClass::ValueError, message);
    if !is(&at(&arguments, 0), "START") {
        return Ok(arguments);
    }
    let mut processed = php_array!["START"];
    push_counted(&mut processed, "METRICS", &at(&arguments, 1))?;
    let number = at(&arguments, 2);
    if !number.is_null()
        && !(ops::less(&Value::Int(9), &number) && ops::less(&number, &Value::Int(65)))
    {
        return Err(value_error("Count value should be between 10 and 64"));
    }
    push_value(&mut processed, "COUNT", number);
    push_value(&mut processed, "DURATION", at(&arguments, 3));
    let sample = at(&arguments, 4);
    if !sample.is_null() && !ops::less(&Value::Int(0), &sample) {
        return Err(value_error("Sample value should be greater than 0"));
    }
    push_value(&mut processed, "SAMPLE", sample);
    let slots = at(&arguments, 5);
    if !slots.is_null() {
        push_counted(&mut processed, "SLOTS", &slots)?;
    }
    Ok(processed)
}
