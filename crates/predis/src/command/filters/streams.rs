//! Port of the `setArguments()` of the commands of streams (`X*`).
//!
//! Upstream: predis/predis src/Command/Redis/XACKDEL.php src/Command/Redis/XADD.php src/Command/Redis/XAUTOCLAIM.php src/Command/Redis/XCFGSET.php src/Command/Redis/XCLAIM.php src/Command/Redis/XDELEX.php src/Command/Redis/XGROUP.php src/Command/Redis/XINFO.php src/Command/Redis/XNACK.php src/Command/Redis/XPENDING.php src/Command/Redis/XRANGE.php src/Command/Redis/XREAD.php src/Command/Redis/XREADGROUP.php src/Command/Redis/XREADGROUP_CLAIM.php src/Command/Redis/XREAD_V4.php src/Command/Redis/XSETID.php src/Command/Redis/XTRIM.php

#![expect(clippy::doc_markdown, reason = "the upstream paths are not code")]
#![expect(
    clippy::needless_pass_by_value,
    clippy::unnecessary_wraps,
    reason = "the functions have the signature of the command table"
)]

use php2rs_compatibility_tools::value::functions::strtoupper;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};

use super::{options_at, push_pairs, push_value, truthy};
use crate::argument::to_array_if_arrayable;
use crate::command::traits::{Arguments, in_enum, unexpected};
use crate::exception::Exception;
use crate::php::{array_of, at, count, countable, exists, is, named, push, push_all};

/// `array_push($processed, 'IDS', strval(count($ids)), ...$ids)`.
fn push_ids(processed: &mut PhpArray, ids: &Value) -> Result<(), Exception> {
    let ids = countable(ids)?;
    push(processed, "IDS");
    push(processed, count(ids).to_string());
    push_all(processed, ids.values());
    Ok(())
}

pub(in crate::command) fn xackdel(arguments: PhpArray) -> Arguments {
    let mode = strtoupper(&at(&arguments, 2))?;
    let mut processed = php_array![at(&arguments, 0), at(&arguments, 1), mode];
    push_ids(&mut processed, &at(&arguments, 3))?;
    Ok(processed)
}

pub(in crate::command) fn xdelex(arguments: PhpArray) -> Arguments {
    let mut processed = php_array![at(&arguments, 0), strtoupper(&at(&arguments, 1))?];
    push_ids(&mut processed, &at(&arguments, 2))?;
    Ok(processed)
}

/// The `trimming` option of `XADD` and `XTRIM`.
fn push_trimming(arguments: &mut PhpArray, options: &PhpArray) -> Result<(), Exception> {
    let trimming = named(options, "trimming");
    if !trimming.is_null() {
        push(arguments, strtoupper(&trimming)?);
    }
    Ok(())
}

pub(in crate::command) fn xadd(arguments: PhpArray) -> Arguments {
    let mut args = php_array![at(&arguments, 0)];
    let options = options_at(&arguments, 3);
    if named(&options, "nomkstream").is_truthy() {
        push(&mut args, "NOMKSTREAM");
    }
    push_trimming(&mut args, &options)?;
    let automatic = named(&options, "idmpauto");
    if !automatic.is_null() {
        push_value(&mut args, "IDMPAUTO", automatic);
    } else if let Value::Array(idempotent) = named(&options, "idmp") {
        push(&mut args, "IDMP");
        push_all(&mut args, &[at(&idempotent, 0), at(&idempotent, 1)]);
    }
    if let Value::Array(trim) = named(&options, "trim") {
        push_all(&mut args, trim.values());
        push_value(&mut args, "LIMIT", named(&options, "limit"));
    }
    let id = at(&arguments, 2);
    push(&mut args, if id.is_null() { Value::from("*") } else { id });
    if let Value::Array(fields) = at(&arguments, 1) {
        push_pairs(&mut args, &fields);
    }
    Ok(args)
}

pub(in crate::command) fn xtrim(arguments: PhpArray) -> Arguments {
    let mut args = php_array![at(&arguments, 0)];
    match at(&arguments, 1) {
        Value::Array(strategy) => push_all(&mut args, strategy.values()),
        strategy => push(&mut args, strategy),
    }
    push(&mut args, at(&arguments, 2));
    let options = options_at(&arguments, 3);
    push_value(&mut args, "LIMIT", named(&options, "limit"));
    push_trimming(&mut args, &options)?;
    Ok(args)
}

pub(in crate::command) fn xautoclaim(arguments: PhpArray) -> Arguments {
    let mut processed = arguments.slice(0, Some(5), false);
    push_value(&mut processed, "COUNT", at(&arguments, 5));
    if matches!(at(&arguments, 6), Value::Bool(true)) {
        push(&mut processed, "JUSTID");
    }
    Ok(processed)
}

pub(in crate::command) fn xcfgset(arguments: PhpArray) -> Arguments {
    let mut processed = php_array![at(&arguments, 0)];
    push_value(&mut processed, "IDMP-DURATION", at(&arguments, 1));
    push_value(&mut processed, "IDMP-MAXSIZE", at(&arguments, 2));
    Ok(processed)
}

/// Whether the argument is given, `null` too, and is not `false`.
fn is_given(arguments: &PhpArray, index: i64) -> bool {
    exists(arguments, index) && !matches!(at(arguments, index), Value::Bool(false))
}

/// `XCLAIM`: upstream ignores a call with less than five arguments.
pub(in crate::command) fn xclaim(arguments: PhpArray) -> Arguments {
    if arguments.len() < 5 {
        return Ok(PhpArray::new());
    }
    let mut processed = arguments.slice(0, Some(4), false);
    match at(&arguments, 4) {
        Value::Array(ids) => push_all(&mut processed, ids.values()),
        id => push(&mut processed, id),
    }
    for (index, name) in [(5, "IDLE"), (6, "TIME"), (7, "RETRYCOUNT")] {
        push_value(&mut processed, name, at(&arguments, index));
    }
    for (index, flag) in [(8, "FORCE"), (9, "JUSTID"), (10, "LASTID")] {
        if is_given(&arguments, index) {
            push(&mut processed, flag);
        }
    }
    if is_given(&arguments, 10) {
        push(&mut processed, at(&arguments, 10));
    }
    Ok(processed)
}

pub(in crate::command) fn xgroup(arguments: PhpArray) -> Arguments {
    let subcommand = at(&arguments, 0);
    let is_create = is(&subcommand, "CREATE");
    if !is_create && !is(&subcommand, "SETID") {
        return Ok(arguments);
    }
    let mut processed: PhpArray = PhpArray::list((0..4).map(|i| at(&arguments, i)));
    let entries_read = if is_create {
        if matches!(at(&arguments, 4), Value::Bool(true)) {
            push(&mut processed, "MKSTREAM");
        }
        5
    } else {
        4
    };
    if exists(&arguments, entries_read) {
        push(&mut processed, "ENTRIESREAD");
        push(&mut processed, at(&arguments, entries_read));
    }
    Ok(processed)
}

pub(in crate::command) fn xinfo(arguments: PhpArray) -> Arguments {
    if !is(&at(&arguments, 0), "STREAM") {
        return Ok(arguments);
    }
    let processed = php_array![at(&arguments, 0), at(&arguments, 1)];
    match to_array_if_arrayable(&at(&arguments, 2))? {
        Some(options) => Ok(PhpArray::merge(&[&processed, &options])),
        None => Ok(processed),
    }
}

/// `[key, group, mode, ids, retryCount?, force?]`.
pub(in crate::command) fn xnack(arguments: PhpArray) -> Arguments {
    let mode = at(&arguments, 2);
    if !in_enum(&["SILENT", "FAIL", "FATAL"], &mode)? {
        return Err(unexpected(
            "Mode argument accepts only: silent, fail, fatal values",
        ));
    }
    let mut processed = php_array![at(&arguments, 0), at(&arguments, 1), strtoupper(&mode)?];
    push_ids(&mut processed, &at(&arguments, 3))?;
    push_value(&mut processed, "RETRYCOUNT", at(&arguments, 4));
    if truthy(&arguments, 5) {
        push(&mut processed, "FORCE");
    }
    Ok(processed)
}

/// `XPENDING`: `[key, group, ?minIdleTime, ?start, ?end, ?count,
/// ?consumer]`; upstream ignores a call with less than two arguments.
pub(in crate::command) fn xpending(arguments: PhpArray) -> Arguments {
    if arguments.len() < 2 {
        return Ok(PhpArray::new());
    }
    let mut processed = arguments.slice(0, Some(2), false);
    let range = [3, 4, 5].map(|i| at(&arguments, i));
    if range.iter().all(|argument| !argument.is_null()) {
        push_value(&mut processed, "IDLE", at(&arguments, 2));
        push_all(&mut processed, &range);
        let consumer = at(&arguments, 6);
        if !consumer.is_null() {
            push(&mut processed, consumer);
        }
    }
    Ok(processed)
}

/// `XRANGE` and `XREVRANGE`.
pub(in crate::command) fn xrange(mut arguments: PhpArray) -> Arguments {
    if arguments.len() == 4 {
        let count = at(&arguments, 3);
        push(&mut arguments, count);
        arguments.insert(3_i64, Value::from("COUNT"));
    }
    Ok(arguments)
}

pub(in crate::command) fn xread(arguments: PhpArray) -> Arguments {
    let mut processed = PhpArray::new();
    push_value(&mut processed, "COUNT", at(&arguments, 0));
    push_value(&mut processed, "BLOCK", at(&arguments, 1));
    let streams = at(&arguments, 2);
    if !streams.is_null() {
        push(&mut processed, "STREAMS");
        processed = PhpArray::merge(&[&processed, array_of("array_merge", "#2", &streams)?]);
    }
    Ok(PhpArray::merge(&[
        &processed,
        &arguments.slice(3, None, false),
    ]))
}

/// `[group, consumer, ?count, ?blockMs, ?noAck, ...keysAndIds]`.
pub(in crate::command) fn xreadgroup(arguments: PhpArray) -> Arguments {
    let mut processed = php_array!["GROUP", at(&arguments, 0), at(&arguments, 1)];
    push_value(&mut processed, "COUNT", at(&arguments, 2));
    push_value(&mut processed, "BLOCK", at(&arguments, 3));
    if is_given(&arguments, 4) {
        push(&mut processed, "NOACK");
    }
    push(&mut processed, "STREAMS");
    push_all(&mut processed, arguments.slice(5, None, false).values());
    Ok(processed)
}

/// `'STREAMS', ...array_keys($streams), ...array_values($streams)`.
fn push_streams(processed: &mut PhpArray, streams: &Value) -> Result<(), Exception> {
    let streams = array_of("array_keys", "#1 ($array)", streams)?;
    push(processed, "STREAMS");
    for key in streams.keys().map(Key::to_value) {
        push(processed, key);
    }
    push_all(processed, streams.values());
    Ok(())
}

/// `[group, consumer, streams, ?count, ?blockMs, ?noAck, ?claim,
/// ?maxCount, ?maxSize]`.
pub(in crate::command) fn xreadgroup_claim(arguments: PhpArray) -> Arguments {
    let mut processed = php_array!["GROUP", at(&arguments, 0), at(&arguments, 1)];
    for (index, name) in [(3, "COUNT"), (7, "MAXCOUNT"), (8, "MAXSIZE"), (4, "BLOCK")] {
        push_value(&mut processed, name, at(&arguments, index));
    }
    if is_given(&arguments, 5) {
        push(&mut processed, "NOACK");
    }
    if is_given(&arguments, 6) {
        push_value(&mut processed, "CLAIM", at(&arguments, 6));
    }
    push_streams(&mut processed, &at(&arguments, 2))?;
    Ok(processed)
}

/// `[streams, ?count, ?block, ?maxCount, ?maxSize]`.
pub(in crate::command) fn xread_v4(arguments: PhpArray) -> Arguments {
    let mut processed = PhpArray::new();
    for (index, name) in [(1, "COUNT"), (3, "MAXCOUNT"), (4, "MAXSIZE"), (2, "BLOCK")] {
        push_value(&mut processed, name, at(&arguments, index));
    }
    push_streams(&mut processed, &at(&arguments, 0))?;
    Ok(processed)
}

pub(in crate::command) fn xsetid(arguments: PhpArray) -> Arguments {
    let mut processed = arguments.slice(0, Some(2), false);
    push_value(&mut processed, "ENTRIESADDED", at(&arguments, 2));
    push_value(&mut processed, "MAXDELETEDID", at(&arguments, 3));
    Ok(processed)
}
