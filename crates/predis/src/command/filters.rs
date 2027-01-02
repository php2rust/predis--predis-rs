//! Port of the `setArguments()` of Predis' command classes. A class that
//! only inherits it is in [`super::table`].
//!
//! Upstream: predis/predis src/Command/Redis/BITFIELD_RO.php src/Command/Redis/BITOP.php src/Command/Redis/BLPOP.php src/Command/Redis/BRPOP.php src/Command/Redis/COPY.php src/Command/Redis/FAILOVER.php src/Command/Redis/FCALL_RO.php src/Command/Redis/GEOADD.php src/Command/Redis/GEOHASH.php src/Command/Redis/GEOPOS.php src/Command/Redis/GEORADIUS.php src/Command/Redis/GEOSEARCH.php src/Command/Redis/GEOSEARCHSTORE.php src/Command/Redis/GETEX.php src/Command/Redis/HEXPIRE.php src/Command/Redis/HEXPIRETIME.php src/Command/Redis/HGETDEL.php src/Command/Redis/HGETEX.php src/Command/Redis/HMSET.php src/Command/Redis/HPERSIST.php src/Command/Redis/HSCAN.php src/Command/Redis/HSETEX.php src/Command/Redis/HTTL.php src/Command/Redis/LCS.php src/Command/Redis/LMPOP.php src/Command/Redis/MIGRATE.php src/Command/Redis/MSET.php src/Command/Redis/SCAN.php src/Command/Redis/SET.php src/Command/Redis/SHUTDOWN.php src/Command/Redis/SINTERCARD.php src/Command/Redis/SLAVEOF.php src/Command/Redis/SORT.php src/Command/Redis/SORT_RO.php src/Command/Redis/SSCAN.php src/Command/Redis/WATCH.php src/Command/Redis/ZADD.php src/Command/Redis/ZDIFF.php src/Command/Redis/ZINTERCARD.php src/Command/Redis/ZMPOP.php src/Command/Redis/ZRANGE.php src/Command/Redis/ZRANGEBYLEX.php src/Command/Redis/ZRANGEBYSCORE.php src/Command/Redis/ZRANGESTORE.php src/Command/Redis/ZSCAN.php src/Command/Redis/ZUNIONSTORE.php
//! Upstream: predis/predis src/Command/Redis/BloomFilter/BFINFO.php src/Command/Redis/BloomFilter/BFINSERT.php src/Command/Redis/BloomFilter/BFRESERVE.php src/Command/Redis/CuckooFilter/CFINSERT.php src/Command/Redis/CuckooFilter/CFRESERVE.php src/Command/Redis/CountMinSketch/CMSMERGE.php src/Command/Redis/TopK/TOPKLIST.php src/Command/Redis/TopK/TOPKRESERVE.php src/Command/Redis/TDigest/TDIGESTCREATE.php src/Command/Redis/TDigest/TDIGESTMERGE.php src/Command/Redis/Json/JSONGET.php src/Command/Redis/Json/JSONMGET.php src/Command/Redis/Json/JSONSET.php
//! Upstream: predis/predis src/Command/Redis/Search/FTAGGREGATE.php src/Command/Redis/Search/FTALTER.php src/Command/Redis/Search/FTCREATE.php src/Command/Redis/Search/FTCURSOR.php src/Command/Redis/Search/FTDROPINDEX.php src/Command/Redis/Search/FTEXPLAIN.php src/Command/Redis/Search/FTPROFILE.php src/Command/Redis/Search/FTSEARCH.php src/Command/Redis/Search/FTSPELLCHECK.php src/Command/Redis/Search/FTSUGADD.php src/Command/Redis/Search/FTSUGGET.php src/Command/Redis/Search/FTSYNUPDATE.php src/Command/Redis/TimeSeries/TSADD.php src/Command/Redis/TimeSeries/TSALTER.php src/Command/Redis/TimeSeries/TSCREATE.php src/Command/Redis/TimeSeries/TSCREATERULE.php src/Command/Redis/TimeSeries/TSDECRBY.php src/Command/Redis/TimeSeries/TSGET.php src/Command/Redis/TimeSeries/TSINCRBY.php src/Command/Redis/TimeSeries/TSINFO.php src/Command/Redis/TimeSeries/TSMGET.php src/Command/Redis/TimeSeries/TSMRANGE.php src/Command/Redis/TimeSeries/TSMREVRANGE.php src/Command/Redis/TimeSeries/TSRANGE.php src/Command/Redis/TimeSeries/TSREVRANGE.php
//! Upstream: predis/predis src/Command/Redis/BITRANGEINTARRAY.php src/Command/Redis/BLMOVEM.php src/Command/Redis/BZMOVE.php src/Command/Redis/INCREX.php src/Command/Redis/LMOVEM.php src/Command/Redis/MSETEX.php src/Command/Redis/SADDEX.php src/Command/Redis/SDIFFCARD.php src/Command/Redis/SEXPIRE.php src/Command/Redis/STTL.php src/Command/Redis/SUNIONCARD.php src/Command/Redis/ZMOVE.php src/Command/Redis/ZMOVEMEMBER.php src/Command/Redis/CountMinSketch/CMSINITBYDIM.php src/Command/Redis/CountMinSketch/CMSINITBYPROB.php src/Command/Redis/Search/FTHYBRID.php src/Command/Redis/TimeSeries/TSNRANGE.php src/Command/Redis/TimeSeries/TSQUERYLABELS.php src/Command/Redis/TimeSeries/TSREAD.php

#![expect(clippy::doc_markdown, reason = "the upstream paths are not code")]
#![expect(
    clippy::needless_pass_by_value,
    clippy::unnecessary_wraps,
    reason = "the functions have the signature of the command table"
)]

mod arrays;
mod streams;
mod subcommands;
mod vector_sets;

use php2rs_compatibility_tools::value::compare::loose_equals;
use php2rs_compatibility_tools::value::functions::{array_change_key_case, strtoupper};
use php2rs_compatibility_tools::value::{
    KeyCase, PhpArray, Value, numeric, object, ops, php_array,
};

pub(super) use self::arrays::{ardelrange, argrep, arinfo, arlastitems, armset, arop, arscan, index_and_values};
pub(super) use self::streams::{xackdel, xadd, xautoclaim, xcfgset, xclaim, xdelex, xgroup, xinfo, xnack, xpending, xrange, xread, xread_v4, xreadgroup, xreadgroup_claim, xsetid, xtrim};
pub(super) use self::subcommands::{bless, client, function, himport, hotkeys};
pub(super) use self::vector_sets::{last_boolean, vadd, vemb, vemb_raw, vgetattr, vlinks, vrandmember, vsetattr, vsim, vsim_scores};
use super::Command;
use super::traits::{self, Arguments, enum_keys, in_enum, unexpected};
use crate::argument;
use crate::argument::schema_fields::FIELD;
use crate::exception::{Exception, ExceptionClass};
use crate::php::{array_of, at, count, countable, exists, is, named, push, push_all};

/// `Command::normalizeArguments()`.
pub(super) fn normalize_arguments(arguments: PhpArray) -> Arguments {
    Ok(Command::normalize_arguments(arguments))
}

/// `Command::normalizeVariadic()`.
pub(super) fn normalize_variadic(arguments: PhpArray) -> Arguments {
    Ok(Command::normalize_variadic(arguments))
}

/// `Command::filterArguments()`: without `false` and `null`; the other
/// arguments keep their keys.
fn filter_arguments(arguments: &PhpArray) -> PhpArray {
    arguments
        .iter()
        .filter(|(_, value)| !matches!(value, Value::Null | Value::Bool(false)))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect()
}

/// `foreach ($pairs as $key => $value) { $list[] = $key; $list[] = $value; }`.
fn push_pairs(list: &mut PhpArray, pairs: &PhpArray) {
    for (key, value) in pairs {
        push(list, key.to_value());
        push(list, value.clone());
    }
}

/// `empty($value)`.
fn empty(value: &Value) -> bool {
    !value.is_truthy()
}

/// `isset($value)`, and the value is equal to `true`.
fn truthy(arguments: &PhpArray, index: i64) -> bool {
    at(arguments, index).is_truthy()
}

pub(super) fn bitfield_ro(arguments: PhpArray) -> Arguments {
    let mut processed = php_array![at(&arguments, 0)];
    if let Value::Array(encodings) = at(&arguments, 1) {
        for (encoding, offset) in &encodings {
            push_all(
                &mut processed,
                &[Value::from("GET"), encoding.to_value(), offset.clone()],
            );
        }
    }
    Ok(processed)
}

pub(super) fn bitop(arguments: PhpArray) -> Arguments {
    const OPERATIONS: &[&str] = &["AND", "OR", "XOR", "NOT", "DIFF", "DIFF1", "ANDOR", "ONE"];
    let arguments = index_and_values(arguments)?;
    if !arguments.is_empty() && !in_enum(OPERATIONS, &at(&arguments, 0))? {
        return Err(Exception::new(
            ExceptionClass::InvalidArgument,
            format!(
                "BITOP operation must be one of: {}",
                OPERATIONS.join(", ")
            ),
        ));
    }
    Ok(arguments)
}

/// `[key, start, end, ?unit, ?limit, ?zeros]`.
pub(super) fn bitrangeintarray(arguments: PhpArray) -> Arguments {
    let mut processed = arguments.slice(0, Some(3), false);
    let unit = at(&arguments, 3);
    if !unit.is_null() {
        push(&mut processed, strtoupper(&unit)?);
    }
    push_value(&mut processed, "LIMIT", at(&arguments, 4));
    if truthy(&arguments, 5) {
        push(&mut processed, "ZEROS");
    }
    Ok(processed)
}

/// `BLPOP` and `BRPOP`.
pub(super) fn blpop(arguments: PhpArray) -> Arguments {
    if arguments.len() == 2
        && let Value::Array(mut keys) = at(&arguments, 0)
    {
        push(&mut keys, at(&arguments, 1));
        return Ok(keys);
    }
    Ok(arguments)
}

pub(super) fn bzpop(arguments: PhpArray) -> Arguments {
    traits::keys(&arguments, 0, false)
}

pub(super) fn copy(arguments: PhpArray) -> Arguments {
    Ok(traits::replace(traits::db(arguments, 2)?))
}

/// The commands with `Keys` at the position 1.
pub(super) fn keys_1(arguments: PhpArray) -> Arguments {
    traits::keys(&arguments, 1, true)
}

pub(super) fn failover(mut arguments: PhpArray) -> Arguments {
    if exists(&arguments, 1) && !matches!(at(&arguments, 1), Value::Bool(false)) {
        arguments.insert(1_i64, Value::from("ABORT"));
    }
    let arguments = traits::timeout(arguments, 2)?;
    Ok(filter_arguments(&traits::server_to(arguments, 0)?))
}

/// `[$arguments[0], count($arguments[1]), ...$arguments[1]]`.
fn counted_list(arguments: &PhpArray) -> Arguments {
    let list = at(arguments, 1);
    let list = countable(&list)?;
    Ok(PhpArray::merge(&[
        &php_array![at(arguments, 0), count(list)],
        list,
    ]))
}

pub(super) fn fcall_ro(arguments: PhpArray) -> Arguments {
    let mut processed = counted_list(&arguments)?;
    push_all(&mut processed, arguments.slice(2, None, false).values());
    Ok(processed)
}

pub(super) fn geoadd(mut arguments: PhpArray) -> Arguments {
    if arguments.len() == 2
        && let Value::Array(items) = at(&arguments, 1)
    {
        arguments.pop();
        for item in items.values() {
            arguments = PhpArray::merge(&[&arguments, array_of("array_merge", "#2", item)?]);
        }
    }
    Ok(arguments)
}

pub(super) fn georadius(mut arguments: PhpArray) -> Arguments {
    let Some((_, options @ Value::Array(_))) = arguments.last() else {
        return Ok(arguments);
    };
    let options = array_change_key_case(options, KeyCase::Upper)?;
    arguments.pop();
    for name in ["WITHCOORD", "WITHDIST", "WITHHASH"] {
        if named(&options, name).is_truthy() {
            push(&mut arguments, name);
        }
    }
    push_option(&mut arguments, &options, "COUNT");
    let sort = named(&options, "SORT");
    if !sort.is_null() {
        push(&mut arguments, strtoupper(&sort)?);
    }
    push_option(&mut arguments, &options, "STORE");
    push_option(&mut arguments, &options, "STOREDIST");
    Ok(arguments)
}

/// `NAME value` when the option `name` is set.
fn push_option(arguments: &mut PhpArray, options: &PhpArray, name: &str) {
    push_value(arguments, name, named(options, name));
}

/// `NAME value` when the value is not `null`.
fn push_value(arguments: &mut PhpArray, name: &str, value: Value) {
    if !value.is_null() {
        push(arguments, name);
        push(arguments, value);
    }
}

pub(super) fn geosearch(arguments: PhpArray) -> Arguments {
    let arguments = traits::sorting(arguments, 3)?;
    let arguments = traits::with_coord(arguments, 6)?;
    let arguments = traits::with_dist(arguments, 7)?;
    let arguments = traits::with_hash(arguments, 8)?;
    let any = truthy(&arguments, 5);
    let arguments = traits::count(arguments, 4, any)?;
    let arguments = traits::geo_from(&arguments)?;
    Ok(filter_arguments(&traits::geo_by(&arguments)?))
}

pub(super) fn geosearchstore(arguments: PhpArray) -> Arguments {
    let arguments = traits::store_dist(arguments, 7)?;
    let any = truthy(&arguments, 6);
    let arguments = traits::count(arguments, 5, any)?;
    let arguments = traits::sorting(arguments, 4)?;
    let arguments = traits::geo_from(&arguments)?;
    Ok(filter_arguments(&traits::geo_by(&arguments)?))
}

/// The modifiers of `GETEX` and `HGETEX`.
const GETEX_MODIFIERS: &[&str] = &["EX", "PX", "EXAT", "PXAT", "PERSIST"];

/// The exception for another value than the enum's.
fn modifier_error(names: &[&str]) -> Exception {
    unexpected(format!(
        "Modifier argument accepts only: {} values",
        enum_keys(names)
    ))
}

pub(super) fn getex(mut arguments: PhpArray) -> Arguments {
    let modifier = at(&arguments, 1);
    if !exists(&arguments, 1) || is(&modifier, "") {
        return Ok(php_array![at(&arguments, 0)]);
    }
    if !in_enum(GETEX_MODIFIERS, &modifier)? {
        return Err(modifier_error(GETEX_MODIFIERS));
    }
    let modifier = strtoupper(&modifier)?;
    if modifier.as_bytes() == b"PERSIST" {
        return Ok(php_array![at(&arguments, 0), "PERSIST"]);
    }
    if !exists(&arguments, 2) {
        return Err(unexpected("You should provide value for current modifier"));
    }
    arguments.insert(1_i64, Value::String(modifier));
    Ok(arguments)
}

/// `array_push($processed, 'FIELDS', $count)`, then the fields.
fn push_fields(processed: &mut PhpArray, number: i64, fields: &PhpArray) {
    push(processed, "FIELDS");
    push(processed, number);
    *processed = PhpArray::merge(&[&*processed, fields]);
}

/// `HEXPIRE`, `HEXPIREAT`, `HPEXPIRE` and `HPEXPIREAT`.
pub(super) fn hexpire(arguments: PhpArray) -> Arguments {
    let mut processed = php_array![at(&arguments, 0), at(&arguments, 1)];
    let flag = at(&arguments, 3);
    if !flag.is_null() {
        if !in_enum(&["NX", "XX", "GT", "LT"], &flag)? {
            return Err(unexpected("Unsupported flag value"));
        }
        push(&mut processed, strtoupper(&flag)?);
    }
    let fields = at(&arguments, 2);
    if !fields.is_null() {
        let fields = countable(&fields)?;
        push_fields(&mut processed, count(fields), fields);
    }
    Ok(processed)
}

/// The commands of a hash that send `FIELDS numfields field ...`.
pub(super) fn hash_fields(arguments: PhpArray) -> Arguments {
    let mut processed = php_array![at(&arguments, 0)];
    let fields = at(&arguments, 1);
    let fields = countable(&fields)?;
    push_fields(&mut processed, count(fields), fields);
    Ok(processed)
}

/// The time to live of `HGETEX` and `HSETEX`: `NAME value`, or `alone`.
fn ttl_modifier(
    processed: &mut PhpArray,
    names: &[&str],
    alone: &str,
    modifier: &Value,
    value: Value,
) -> Result<(), Exception> {
    if !in_enum(names, modifier)? {
        return Err(modifier_error(names));
    }
    let name = strtoupper(modifier)?;
    let is_alone = name.as_bytes() == alone.as_bytes();
    if !is_alone && !matches!(value, Value::Int(_)) {
        return Err(unexpected("Modifier value is missing or incorrect type"));
    }
    push(processed, name);
    if !is_alone {
        push(processed, value);
    }
    Ok(())
}

pub(super) fn hgetex(arguments: PhpArray) -> Arguments {
    let mut processed = php_array![at(&arguments, 0)];
    let modifier = at(&arguments, 2);
    if !loose_equals(&modifier, &Value::from("")) {
        ttl_modifier(
            &mut processed,
            GETEX_MODIFIERS,
            "PERSIST",
            &modifier,
            at(&arguments, 3),
        )?;
    }
    let fields = at(&arguments, 1);
    let fields = countable(&fields)?;
    push_fields(&mut processed, count(fields), fields);
    Ok(processed)
}

pub(super) fn hsetex(arguments: PhpArray) -> Arguments {
    const SET_MODIFIERS: &[&str] = &["FNX", "FXX"];
    const TTL_MODIFIERS: &[&str] = &["EX", "PX", "EXAT", "PXAT", "KEEPTTL"];
    let mut processed = php_array![at(&arguments, 0)];
    let pairs = at(&arguments, 1);
    let pairs = array_of("array_walk", "#1 ($array)", &pairs)?;
    let mut fields = PhpArray::new();
    push_pairs(&mut fields, pairs);
    if exists(&arguments, 2) {
        let modifier = at(&arguments, 2);
        if !is(&modifier, "") {
            if !in_enum(SET_MODIFIERS, &modifier)? {
                return Err(modifier_error(SET_MODIFIERS));
            }
            push(&mut processed, strtoupper(&modifier)?);
        }
        let ttl = at(&arguments, 3);
        if !loose_equals(&ttl, &Value::from("")) {
            let value = at(&arguments, 4);
            ttl_modifier(&mut processed, TTL_MODIFIERS, "KEEPTTL", &ttl, value)?;
        }
    }
    push_fields(&mut processed, count(pairs), &fields);
    Ok(processed)
}

pub(super) fn hmset(arguments: PhpArray) -> Arguments {
    if arguments.len() == 2
        && let Value::Array(pairs) = at(&arguments, 1)
    {
        let mut flattened = php_array![at(&arguments, 0)];
        push_pairs(&mut flattened, &pairs);
        return Ok(flattened);
    }
    Ok(arguments)
}

pub(super) fn hrandfield(arguments: PhpArray) -> Arguments {
    Ok(traits::with_values(arguments))
}

/// The options of the `SCAN` commands, when the argument `index` is the
/// last one and an array.
fn scan(mut arguments: PhpArray, index: i64, no_values: bool) -> Arguments {
    let options = at(&arguments, index);
    if count(&arguments) != index + 1 || options.as_array().is_none() {
        return Ok(arguments);
    }
    let options = array_change_key_case(&options, KeyCase::Upper)?;
    arguments.pop();
    let mut arguments = PhpArray::merge(&[&arguments]);
    for name in ["MATCH", "COUNT"] {
        if !empty(&named(&options, name)) {
            push_option(&mut arguments, &options, name);
        }
    }
    if no_values && matches!(named(&options, "NOVALUES"), Value::Bool(true)) {
        push(&mut arguments, "NOVALUES");
    }
    Ok(arguments)
}

pub(super) fn scan_database(arguments: PhpArray) -> Arguments {
    scan(arguments, 1, false)
}

/// `SSCAN` and `ZSCAN`.
pub(super) fn scan_key(arguments: PhpArray) -> Arguments {
    scan(arguments, 2, false)
}

pub(super) fn hscan(arguments: PhpArray) -> Arguments {
    scan(arguments, 2, true)
}

pub(super) fn lcs(mut arguments: PhpArray) -> Arguments {
    for (index, modifier) in [(2, "LEN"), (3, "IDX"), (5, "WITHMATCHLEN")] {
        if truthy(&arguments, index) {
            arguments.insert(index, Value::from(modifier));
        }
    }
    let minimum = at(&arguments, 4);
    if matches!(minimum, Value::Int(0)) {
        arguments.insert(4_i64, Value::Bool(false));
    } else if !minimum.is_null() {
        arguments = PhpArray::merge(&[
            &arguments.slice(0, Some(4), false),
            &php_array!["MINMATCHLEN", minimum],
            &arguments.slice(5, None, false),
        ]);
    }
    Ok(filter_arguments(&arguments))
}

fn list_pop(arguments: PhpArray, keys: usize) -> Arguments {
    let arguments = traits::count(arguments, keys + 2, false)?;
    let arguments = traits::left_right(arguments, keys + 1)?;
    Ok(filter_arguments(&traits::keys(&arguments, keys, true)?))
}

pub(super) fn lmpop(arguments: PhpArray) -> Arguments {
    list_pop(arguments, 0)
}

pub(super) fn blmpop(arguments: PhpArray) -> Arguments {
    list_pop(arguments, 1)
}

pub(super) fn migrate(mut arguments: PhpArray) -> Arguments {
    if let Some((_, Value::Array(modifiers))) = arguments.last() {
        let modifiers = modifiers.clone();
        arguments.pop();
        for (modifier, value) in &modifiers {
            let modifier = strtoupper(&modifier.to_value())?;
            if matches!(modifier.as_bytes(), b"COPY" | b"REPLACE") && value.is_truthy() {
                push(&mut arguments, modifier);
            }
        }
    }
    Ok(arguments)
}

/// `MSET` and `MSETNX`.
pub(super) fn mset(arguments: PhpArray) -> Arguments {
    if arguments.len() == 1
        && let Value::Array(pairs) = at(&arguments, 0)
    {
        let mut flattened = PhpArray::new();
        push_pairs(&mut flattened, &pairs);
        return Ok(flattened);
    }
    Ok(arguments)
}

/// `SET`: `false` and `null` after the value are dropped; the others keep
/// their keys.
pub(super) fn set(arguments: PhpArray) -> Arguments {
    Ok(arguments
        .iter()
        .filter(|(key, value)| {
            key.as_int().is_none_or(|i| i < 2) || !matches!(value, Value::Null | Value::Bool(false))
        })
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect())
}

pub(super) fn shutdown(arguments: PhpArray) -> Arguments {
    let mut processed = PhpArray::new();
    let save = at(&arguments, 0);
    if !save.is_null() {
        push(
            &mut processed,
            if save.is_truthy() { "SAVE" } else { "NOSAVE" },
        );
    }
    for (index, modifier) in [(1, "NOW"), (2, "FORCE"), (3, "ABORT")] {
        if exists(&arguments, index) && !matches!(at(&arguments, index), Value::Bool(false)) {
            push(&mut processed, modifier);
        }
    }
    Ok(processed)
}

/// `SDIFFCARD`, `SINTERCARD` and `ZINTERCARD`.
pub(super) fn sintercard(arguments: PhpArray) -> Arguments {
    traits::keys(&traits::limit(&arguments, 1)?, 0, true)
}

pub(super) fn slaveof(arguments: PhpArray) -> Arguments {
    if arguments.is_empty() || is(&at(&arguments, 0), "NO ONE") {
        return Ok(php_array!["NO", "ONE"]);
    }
    Ok(arguments)
}

pub(super) fn sort(arguments: PhpArray) -> Arguments {
    if arguments.len() == 1 {
        return Ok(arguments);
    }
    let mut query = php_array![at(&arguments, 0)];
    let options = array_change_key_case(&at(&arguments, 1), KeyCase::Upper)?;
    push_option(&mut query, &options, "BY");
    match named(&options, "GET") {
        Value::Array(patterns) => {
            for pattern in patterns.values() {
                push(&mut query, "GET");
                push(&mut query, pattern.clone());
            }
        }
        _ => push_option(&mut query, &options, "GET"),
    }
    if let Value::Array(limit) = named(&options, "LIMIT")
        && limit.len() == 2
    {
        push_all(
            &mut query,
            &[Value::from("LIMIT"), at(&limit, 0), at(&limit, 1)],
        );
    }
    let sort = named(&options, "SORT");
    if !sort.is_null() {
        push(&mut query, strtoupper(&sort)?);
    }
    if named(&options, "ALPHA").is_truthy() {
        push(&mut query, "ALPHA");
    }
    push_option(&mut query, &options, "STORE");
    Ok(query)
}

pub(super) fn sort_ro(mut arguments: PhpArray) -> Arguments {
    match arguments.pop().unwrap_or_default() {
        Value::Bool(true) => push(&mut arguments, "ALPHA"),
        Value::Bool(false) => {}
        other => push(&mut arguments, other),
    }
    let arguments = traits::sorting(arguments, 4)?;
    let arguments = traits::get(arguments, 3)?;
    let arguments = traits::limit_object(arguments)?;
    Ok(filter_arguments(&traits::by_argument(arguments, 1)))
}

pub(super) fn watch(arguments: PhpArray) -> Arguments {
    if let Value::Array(keys) = at(&arguments, 0) {
        return Ok(keys);
    }
    Ok(arguments)
}

/// `$arguments[$index] ?? []` as an array of options.
fn options_at(arguments: &PhpArray, index: i64) -> PhpArray {
    match at(arguments, index) {
        Value::Array(options) => options,
        _ => PhpArray::new(),
    }
}

pub(super) fn zadd(mut arguments: PhpArray) -> Arguments {
    if let Some((_, Value::Array(members))) = arguments.last() {
        let members = members.clone();
        arguments.pop();
        for (member, score) in &members {
            push(&mut arguments, score.clone());
            push(&mut arguments, member.to_value());
        }
    }
    Ok(arguments)
}

pub(super) fn zdiff(arguments: PhpArray) -> Arguments {
    Ok(traits::with_scores(traits::keys(&arguments, 0, true)?))
}

fn sorted_set_pop(arguments: PhpArray, keys: usize) -> Arguments {
    let arguments = traits::count(arguments, keys + 2, false)?;
    let arguments = traits::min_max_modifier(arguments, keys + 1)?;
    traits::keys(&arguments, keys, true)
}

pub(super) fn zmpop(arguments: PhpArray) -> Arguments {
    sorted_set_pop(arguments, 0)
}

pub(super) fn bzmpop(arguments: PhpArray) -> Arguments {
    sorted_set_pop(arguments, 1)
}

pub(super) fn zrandmember(arguments: PhpArray) -> Arguments {
    Ok(traits::with_scores(arguments))
}

/// The options that a class of the `ZRANGE` family takes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RangeOptions {
    /// `ZRANGE::prepareOptions()`.
    Index,
    /// `ZRANGEBYLEX::prepareOptions()`.
    Lex,
    /// `ZRANGEBYSCORE::prepareOptions()`.
    Score,
}

/// `ZRANGE::setArguments()` with the `prepareOptions()` of each class.
fn range(mut arguments: PhpArray, options: RangeOptions) -> Arguments {
    if arguments.len() != 4 {
        return Ok(arguments);
    }
    let given = match at(&arguments, 3) {
        Value::String(text) if text.eq_ignore_ascii_case(b"WITHSCORES") => {
            php_array!["WITHSCORES" => true]
        }
        given @ Value::Array(_) => array_change_key_case(&given, KeyCase::Upper)?,
        _ => return Ok(arguments),
    };
    arguments.pop();
    let mut arguments = PhpArray::merge(&[&arguments]);
    if options != RangeOptions::Index
        && let limit @ Value::Array(_) = named(&given, "LIMIT")
    {
        let limit = array_change_key_case(&limit, KeyCase::Upper)?;
        push(&mut arguments, "LIMIT");
        for (index, name) in [(0, "OFFSET"), (1, "COUNT")] {
            let value = named(&limit, name);
            push(
                &mut arguments,
                if value.is_null() {
                    at(&limit, index)
                } else {
                    value
                },
            );
        }
    }
    if options != RangeOptions::Lex {
        range_by(&mut arguments, &given, options)?;
    }
    Ok(arguments)
}

/// `ZRANGE::prepareOptions()`. The limit is there already for the
/// commands by score.
fn range_by(
    arguments: &mut PhpArray,
    given: &PhpArray,
    options: RangeOptions,
) -> Result<(), Exception> {
    let is_on = |name| named(given, name).is_truthy();
    if is_on("BYSCORE") && is_on("BYLEX") {
        return Err(Exception::new(
            ExceptionClass::InvalidArgument,
            "BYSCORE and BYLEX are mutually exclusive",
        ));
    }
    for name in ["BYSCORE", "BYLEX", "REV"] {
        if is_on(name) {
            push(arguments, name);
        }
    }
    if options == RangeOptions::Index
        && let Value::Array(limit) = named(given, "LIMIT")
        && !limit.is_empty()
    {
        push(arguments, "LIMIT");
        push_all(arguments, limit.values());
    }
    if is_on("WITHSCORES") {
        push(arguments, "WITHSCORES");
    }
    Ok(())
}

/// `ZRANGE` and `ZREVRANGE`.
pub(super) fn zrange(arguments: PhpArray) -> Arguments {
    range(arguments, RangeOptions::Index)
}

/// `ZRANGEBYLEX` and `ZREVRANGEBYLEX`.
pub(super) fn zrangebylex(arguments: PhpArray) -> Arguments {
    range(arguments, RangeOptions::Lex)
}

/// `ZRANGEBYSCORE` and `ZREVRANGEBYSCORE`.
pub(super) fn zrangebyscore(arguments: PhpArray) -> Arguments {
    range(arguments, RangeOptions::Score)
}

pub(super) fn zrangestore(arguments: PhpArray) -> Arguments {
    let arguments = traits::by_lex_by_score(arguments, 4)?;
    let arguments = traits::rev(arguments, 5)?;
    Ok(filter_arguments(&traits::limit(&arguments, 6)?))
}

/// `ZUNIONSTORE::setArguments()` with the keys at the position `keys`.
fn aggregate_sets(mut arguments: PhpArray, keys: usize) -> Arguments {
    if at(&arguments, 3).is_null()
        && let Value::Array(options) = at(&arguments, 2)
    {
        let weights = named(&options, "weights");
        let aggregate = named(&options, "aggregate");
        if !weights.is_null() || !aggregate.is_null() {
            arguments.pop();
            push(
                &mut arguments,
                if weights.is_null() {
                    Value::Array(PhpArray::new())
                } else {
                    weights
                },
            );
            push(
                &mut arguments,
                if aggregate.is_null() {
                    Value::from("sum")
                } else {
                    aggregate
                },
            );
        }
    }
    let arguments = traits::aggregate(arguments, keys + 2)?;
    let arguments = traits::weights(arguments, keys + 1)?;
    traits::keys(&arguments, keys, true)
}

/// `ZUNIONSTORE` and `ZINTERSTORE`.
pub(super) fn zunionstore(arguments: PhpArray) -> Arguments {
    aggregate_sets(arguments, 1)
}

/// `ZUNION` and `ZINTER`.
pub(super) fn zunion(arguments: PhpArray) -> Arguments {
    aggregate_sets(traits::with_scores(arguments), 0)
}

pub(super) fn bf_info(mut arguments: PhpArray) -> Arguments {
    const VALUES: &[&str] = &["CAPACITY", "SIZE", "FILTERS", "ITEMS", "EXPANSION"];
    if at(&arguments, 1).is_null() {
        return Ok(arguments);
    }
    let modifier = arguments.pop().unwrap_or_default();
    if is(&modifier, "") {
        return Ok(arguments);
    }
    if !in_enum(VALUES, &modifier)? {
        return Err(unexpected(format!(
            "Argument accepts only: {} values",
            enum_keys(VALUES)
        )));
    }
    push(&mut arguments, strtoupper(&modifier)?);
    Ok(arguments)
}

pub(super) fn bf_insert(arguments: PhpArray) -> Arguments {
    let mut arguments = traits::no_create(arguments, 4)?;
    if truthy(&arguments, 5) {
        arguments.insert(5_i64, Value::from("NONSCALING"));
    }
    let arguments = traits::items(arguments, 6);
    let arguments = traits::expansion(arguments, 3)?;
    let arguments = traits::error(arguments, 2)?;
    Ok(filter_arguments(&traits::capacity(arguments, 1)?))
}

pub(super) fn bf_reserve(mut arguments: PhpArray) -> Arguments {
    if truthy(&arguments, 4) {
        arguments.insert(4_i64, Value::from("NONSCALING"));
    }
    Ok(filter_arguments(&traits::expansion(arguments, 3)?))
}

/// `CF.INSERT` and `CF.INSERTNX`.
pub(super) fn cf_insert(arguments: PhpArray) -> Arguments {
    let arguments = traits::items(traits::no_create(arguments, 2)?, 3);
    Ok(filter_arguments(&traits::capacity(arguments, 1)?))
}

pub(super) fn cf_reserve(arguments: PhpArray) -> Arguments {
    let arguments = traits::expansion(arguments, 4)?;
    let arguments = traits::max_iterations(arguments, 3)?;
    Ok(filter_arguments(&traits::bucket_size(arguments, 2)?))
}

pub(super) fn cms_merge(arguments: PhpArray) -> Arguments {
    let processed = counted_list(&arguments)?;
    let weights = at(&arguments, 2);
    if empty(&weights) {
        return Ok(processed);
    }
    Ok(PhpArray::merge(&[
        &processed,
        &php_array!["WEIGHTS"],
        array_of("array_merge", "#2", &weights)?,
    ]))
}

pub(super) fn topk_list(mut arguments: PhpArray) -> Arguments {
    if truthy(&arguments, 1) {
        arguments.insert(1_i64, Value::from("WITHCOUNT"));
    }
    Ok(filter_arguments(&arguments))
}

pub(super) fn topk_reserve(mut arguments: PhpArray) -> Arguments {
    // the default depth and decay
    if arguments.len() == 3 {
        push(&mut arguments, 7_i64);
    }
    if arguments.len() == 4 {
        push(&mut arguments, 0.9);
    }
    Ok(arguments)
}

pub(super) fn tdigest_create(mut arguments: PhpArray) -> Arguments {
    let compression = at(&arguments, 1);
    if !empty(&compression) {
        arguments.insert(2_i64, compression);
        arguments.insert(1_i64, Value::from("COMPRESSION"));
    } else if exists(&arguments, 1) && ops::less(&compression, &Value::Int(1)) {
        arguments.pop();
    }
    Ok(arguments)
}

pub(super) fn tdigest_merge(arguments: PhpArray) -> Arguments {
    let mut processed = counted_list(&arguments)?;
    for i in 2..count(&arguments) {
        match at(&arguments, i) {
            Value::Int(compression) if compression != 0 => {
                push(&mut processed, "COMPRESSION");
                push(&mut processed, compression);
            }
            Value::Bool(true) => push(&mut processed, "OVERRIDE"),
            _ => {}
        }
    }
    Ok(processed)
}

pub(super) fn json_get(arguments: PhpArray) -> Arguments {
    let arguments = traits::space(arguments, 3)?;
    let arguments = traits::newline(arguments, 2)?;
    Ok(filter_arguments(&traits::indent(arguments, 1)?))
}

pub(super) fn json_mget(arguments: PhpArray) -> Arguments {
    let mut unpacked = PhpArray::new();
    push_all(&mut unpacked, options_at(&arguments, 0).values());
    push(&mut unpacked, at(&arguments, 1));
    Ok(unpacked)
}

/// `[key, path, value, ?nxXx, ?fpha]`.
pub(super) fn json_set(arguments: PhpArray) -> Arguments {
    const PRECISIONS: &[&str] = &["BF16", "FP16", "FP32", "FP64"];
    let precision = at(&arguments, 4);
    if precision.is_null() {
        return Ok(filter_arguments(&traits::nx_xx(arguments, 3)?));
    }
    if !in_enum(PRECISIONS, &precision)? {
        return Err(unexpected(format!(
            "FPHA argument accepts only: {} values",
            enum_keys(PRECISIONS)
        )));
    }
    let arguments = PhpArray::merge(&[
        &arguments.slice(0, Some(4), false),
        &arguments.slice(5, None, false),
    ]);
    let mut processed = filter_arguments(&traits::nx_xx(arguments, 3)?);
    push(&mut processed, "FPHA");
    push(&mut processed, strtoupper(&precision)?);
    Ok(processed)
}

/// The first `number` arguments, then `toArray()` of the options after
/// them, which may be left out.
fn with_options(arguments: &PhpArray, number: i64) -> Arguments {
    let mut processed = PhpArray::new();
    for i in 0..number {
        push(&mut processed, at(arguments, i));
    }
    let options = at(arguments, number);
    if empty(&options) {
        return Ok(processed);
    }
    Ok(PhpArray::merge(&[
        &processed,
        &argument::to_array(&options)?,
    ]))
}

/// The commands of one argument and options.
pub(super) fn options_1(arguments: PhpArray) -> Arguments {
    with_options(&arguments, 1)
}

/// The commands of two arguments and options.
pub(super) fn options_2(arguments: PhpArray) -> Arguments {
    with_options(&arguments, 2)
}

/// The commands of three arguments and options.
pub(super) fn options_3(arguments: PhpArray) -> Arguments {
    with_options(&arguments, 3)
}

/// The fields of a schema, after the options of the command.
fn schema(arguments: &PhpArray, keywords: &PhpArray) -> Arguments {
    let options = at(arguments, 2);
    let mut processed = php_array![at(arguments, 0)];
    if !empty(&options) {
        processed = PhpArray::merge(&[&processed, &argument::to_array(&options)?]);
    }
    processed = PhpArray::merge(&[&processed, keywords]);
    let fields = at(arguments, 1);
    for field in array_of("array_reduce", "#1 ($array)", &fields)?.values() {
        if !field
            .as_object()
            .is_some_and(|field| object::is_instance(&**field, FIELD))
        {
            return Err(Exception::new(
                ExceptionClass::TypeError,
                format!(
                    "Argument #2 ($field) must be of type {FIELD}, {} given",
                    field.value_name()
                ),
            ));
        }
        processed = PhpArray::merge(&[&processed, &argument::to_array(field)?]);
    }
    Ok(processed)
}

pub(super) fn ft_alter(arguments: PhpArray) -> Arguments {
    schema(&arguments, &php_array!["SCHEMA", "ADD"])
}

pub(super) fn ft_create(arguments: PhpArray) -> Arguments {
    schema(&arguments, &php_array!["SCHEMA"])
}

pub(super) fn ft_profile(arguments: PhpArray) -> Arguments {
    Ok(PhpArray::merge(&[
        &php_array![at(&arguments, 0)],
        &argument::to_array(&at(&arguments, 1))?,
    ]))
}

pub(super) fn ft_synupdate(arguments: PhpArray) -> Arguments {
    Ok(PhpArray::merge(&[
        &with_options(&arguments, 2)?,
        &arguments.slice(3, None, false),
    ]))
}

pub(super) fn ts_createrule(arguments: PhpArray) -> Arguments {
    let mut processed = php_array![
        at(&arguments, 0),
        at(&arguments, 1),
        "AGGREGATION",
        at(&arguments, 2),
        at(&arguments, 3),
    ];
    if arguments.len() == 5 {
        push(&mut processed, at(&arguments, 4));
    }
    Ok(processed)
}

pub(super) fn ts_mget(arguments: PhpArray) -> Arguments {
    Ok(PhpArray::merge(&[
        &argument::to_array(&at(&arguments, 0))?,
        &php_array!["FILTER"],
        &arguments.slice(1, None, false),
    ]))
}

/// `TS.MRANGE` and `TS.MREVRANGE`: the options must be given.
pub(super) fn ts_mrange(arguments: PhpArray) -> Arguments {
    Ok(PhpArray::merge(&[
        &php_array![at(&arguments, 0), at(&arguments, 1)],
        &argument::to_array(&at(&arguments, 2))?,
    ]))
}

/// `CMS.INITBYDIM` and `CMS.INITBYPROB`: a fourth argument is the cell
/// size, `null` to leave it out.
pub(super) fn cms_init(arguments: PhpArray) -> Arguments {
    let mut processed = arguments.slice(0, Some(3), false);
    push_value(&mut processed, "CELL_SIZE", at(&arguments, 3));
    Ok(processed)
}

/// `SUNIONCARD`: `[keys, ?approx, ?limit]`.
pub(super) fn sunioncard(arguments: PhpArray) -> Arguments {
    let arguments = traits::approx(arguments, 1)?;
    let arguments = traits::limit(&arguments, 2)?;
    Ok(filter_arguments(&traits::keys(&arguments, 0, true)?))
}

/// `MEMBERS count member ...` for a list that is not empty.
fn push_members(processed: &mut PhpArray, members: &Value) -> Result<(), Exception> {
    if !empty(members) {
        let members = countable(members)?;
        push(processed, "MEMBERS");
        push(processed, count(members));
        push_all(processed, members.values());
    }
    Ok(())
}

/// `[key, members, ?condition, ?ttlModifier, ?ttl]`.
pub(super) fn saddex(arguments: PhpArray) -> Arguments {
    const CONDITIONS: &[&str] = &["MNX", "MXX"];
    const MODIFIERS: &[&str] = &["EX", "PX", "EXAT", "PXAT", "KEEPTTL"];
    let mut processed = php_array![at(&arguments, 0)];
    let condition = strtoupper(&at(&arguments, 2))?;
    if !condition.as_bytes().is_empty() {
        let condition = Value::String(condition);
        if !in_enum(CONDITIONS, &condition)? {
            return Err(unexpected(format!(
                "Condition argument accepts only: {} values",
                enum_keys(CONDITIONS)
            )));
        }
        push(&mut processed, condition);
    }
    let modifier = strtoupper(&at(&arguments, 3))?;
    if !modifier.as_bytes().is_empty() {
        let modifier = Value::String(modifier);
        let value = at(&arguments, 4);
        ttl_modifier(&mut processed, MODIFIERS, "KEEPTTL", &modifier, value)?;
    }
    push_members(&mut processed, &at(&arguments, 1))?;
    Ok(processed)
}

/// `SEXPIRE`, `SEXPIREAT`, `SPEXPIRE` and `SPEXPIREAT`: `[key, time,
/// ?members, ?flag]`.
pub(super) fn sexpire(arguments: PhpArray) -> Arguments {
    let mut processed = php_array![at(&arguments, 0), at(&arguments, 1)];
    let flag = at(&arguments, 3);
    if !flag.is_null() {
        if !in_enum(&["NX", "XX", "GT", "LT"], &flag)? {
            return Err(unexpected("Unsupported flag value"));
        }
        push(&mut processed, strtoupper(&flag)?);
    }
    push_members(&mut processed, &at(&arguments, 2))?;
    Ok(processed)
}

/// `STTL` and the other commands of a set that send only members.
pub(super) fn set_members(arguments: PhpArray) -> Arguments {
    let mut processed = php_array![at(&arguments, 0)];
    push_members(&mut processed, &at(&arguments, 1))?;
    Ok(processed)
}

/// `LMOVEM`: `quantifier count ordering` from the argument `offset` on.
fn move_many(arguments: PhpArray, offset: i64) -> Arguments {
    if count(&arguments) <= offset {
        return Ok(arguments);
    }
    let mut processed = arguments.slice(0, Some(offset), false);
    let quantifier = at(&arguments, offset);
    if !in_enum(&["COUNT", "EXACTLY"], &quantifier)? {
        return Err(unexpected(
            "Quantifier argument accepts only: COUNT, EXACTLY values",
        ));
    }
    let quantifier = strtoupper(&quantifier)?;
    let (number, ordering) = (at(&arguments, offset + 1), at(&arguments, offset + 2));
    for (argument, what) in [(&number, "a count"), (&ordering, "an ordering")] {
        if argument.is_null() {
            return Err(unexpected(format!(
                "{} quantifier requires {what} argument",
                quantifier.to_string_lossy()
            )));
        }
    }
    if !in_enum(&["OBO", "BULK"], &ordering)? {
        return Err(unexpected(
            "Ordering argument accepts only: OBO, BULK values",
        ));
    }
    push(&mut processed, quantifier);
    push(&mut processed, number);
    push(&mut processed, strtoupper(&ordering)?);
    Ok(processed)
}

pub(super) fn lmovem(arguments: PhpArray) -> Arguments {
    move_many(arguments, 4)
}

pub(super) fn blmovem(arguments: PhpArray) -> Arguments {
    move_many(arguments, 5)
}

/// `[source, destination, ?selection, ?count]`.
pub(super) fn zmove(arguments: PhpArray) -> Arguments {
    let mut processed = arguments.slice(0, Some(2), false);
    match at(&arguments, 2) {
        Value::Null => {}
        Value::Array(range) => {
            push(&mut processed, "BYSCORE");
            push_all(&mut processed, range.values());
        }
        selection => push(&mut processed, strtoupper(&selection)?),
    }
    push_value(&mut processed, "COUNT", at(&arguments, 3));
    Ok(processed)
}

/// `[source, destination, selection, timeout, ?count]`.
pub(super) fn bzmove(arguments: PhpArray) -> Arguments {
    let mut processed = arguments.slice(0, Some(4), false);
    let selection = at(&processed, 2);
    if !selection.is_null() {
        processed.insert(2_i64, Value::String(strtoupper(&selection)?));
    }
    push_value(&mut processed, "COUNT", at(&arguments, 4));
    Ok(processed)
}

/// `[source, destination, members, ?condition]`.
pub(super) fn zmovemember(arguments: PhpArray) -> Arguments {
    let mut processed = arguments.slice(0, Some(2), false);
    let condition = at(&arguments, 3);
    if !condition.is_null() {
        push(&mut processed, strtoupper(&condition)?);
    }
    let members = match at(&arguments, 2) {
        Value::Null => return Ok(processed),
        Value::Array(members) => members,
        member => php_array![member],
    };
    push(&mut processed, "MEMBERS");
    push(&mut processed, count(&members));
    push_all(&mut processed, members.values());
    Ok(processed)
}

/// `INCREX::resolveByType()`: a string with a decimal point or an exponent
/// is a float.
fn increment_type(value: &Value) -> Result<&'static str, Exception> {
    match value {
        Value::Int(_) => Ok("BYINT"),
        Value::Float(_) => Ok("BYFLOAT"),
        Value::String(text) if numeric::is_numeric(text.as_bytes()) => {
            let is_float = text.as_bytes().iter().any(|c| b".eE".contains(c));
            Ok(if is_float { "BYFLOAT" } else { "BYINT" })
        }
        _ => Err(unexpected(
            "Increment value must be an int, float, or numeric string",
        )),
    }
}

/// `[key, ?value, ?lowerBound, ?upperBound, ?saturate, ?expireType,
/// ?expireValue, ?enx]`.
pub(super) fn increx(arguments: PhpArray) -> Arguments {
    const MODIFIERS: &[&str] = &["EX", "PX", "EXAT", "PXAT", "PERSIST"];
    let mut processed = php_array![at(&arguments, 0)];
    if exists(&arguments, 1) {
        let value = at(&arguments, 1);
        push(&mut processed, increment_type(&value)?);
        push(&mut processed, value);
    }
    push_value(&mut processed, "LBOUND", at(&arguments, 2));
    push_value(&mut processed, "UBOUND", at(&arguments, 3));
    if truthy(&arguments, 4) {
        push(&mut processed, "SATURATE");
    }
    let modifier = at(&arguments, 5);
    if !modifier.is_null() && !is(&modifier, "") {
        if !in_enum(MODIFIERS, &modifier)? {
            return Err(unexpected(format!(
                "Expire modifier accepts only: {} values",
                MODIFIERS.join(", ")
            )));
        }
        let modifier = strtoupper(&modifier)?;
        let value = at(&arguments, 6);
        let is_persist = modifier.as_bytes() == b"PERSIST";
        if value.is_null() && !is_persist {
            return Err(unexpected(format!(
                "{} requires a value",
                modifier.to_string_lossy()
            )));
        }
        push(&mut processed, modifier);
        if !is_persist {
            push(&mut processed, value);
        }
    }
    if truthy(&arguments, 7) {
        push(&mut processed, "ENX");
    }
    Ok(processed)
}

/// `[pairs, ?existModifier, ?expireModifier, ?ttl]`.
pub(super) fn msetex(arguments: PhpArray) -> Arguments {
    let value_error = |message: &str| Err(Exception::new(ExceptionClass::ValueError, message));
    let pairs = at(&arguments, 0);
    let pairs = array_of("array_keys", "#1 ($array)", &pairs)?;
    let mut processed = php_array![count(pairs)];
    push_pairs(&mut processed, pairs);
    let exist = at(&arguments, 1);
    if !exist.is_null() {
        if !in_enum(&["NX", "XX"], &exist)? {
            return value_error("Incorrect exist modifier. Should be one of: NX, XX.");
        }
        push(&mut processed, strtoupper(&exist)?);
    }
    let expire = at(&arguments, 2);
    if !expire.is_null() {
        let expire = strtoupper(&expire)?;
        let ttl = at(&arguments, 3);
        let keeps = expire.as_bytes() == b"KEEPTTL";
        if ttl.is_null() && !keeps {
            return value_error("TTL should be specified along with expire resolution parameter");
        }
        let expire = Value::String(expire);
        if !in_enum(&["EX", "PX", "EXAT", "PXAT", "KEEPTTL"], &expire)? {
            return value_error(
                "Incorrect expire modifier. Should be one of: EX, PX, EXAT, PXAT, KEEPTTL",
            );
        }
        push(&mut processed, expire);
        if !keeps {
            push(&mut processed, ttl);
        }
    }
    Ok(processed)
}

/// The query commands of the Search module: the dialect is 2 if the
/// options do not have one. The arguments of a command that was read back
/// (`deserializeCommand()`) have it already.
pub(super) fn ft_query(arguments: PhpArray) -> Arguments {
    let dialect = Value::from("DIALECT");
    let has_dialect = |list: &PhpArray| list.values().any(|value| loose_equals(value, &dialect));
    if has_dialect(&arguments) {
        return Ok(arguments);
    }
    let mut processed = with_options(&arguments, 2)?;
    if !has_dialect(&processed.slice(2, None, false)) {
        let given = !empty(&at(&arguments, 2));
        push(&mut processed, dialect);
        // `dialect()` of the options takes a string.
        push(
            &mut processed,
            if given {
                Value::from("2")
            } else {
                Value::Int(2)
            },
        );
    }
    Ok(processed)
}

/// `[index, query]`.
pub(super) fn ft_hybrid(arguments: PhpArray) -> Arguments {
    ft_profile(arguments)
}

/// `TS.NRANGE` and `TS.NREVRANGE`: `[keys, from, to, ?options]`.
pub(super) fn ts_nrange(arguments: PhpArray) -> Arguments {
    let keys = at(&arguments, 0);
    let keys = countable(&keys)?;
    let rest = arguments.slice(1, None, false);
    Ok(PhpArray::merge(&[
        &php_array![count(keys)],
        keys,
        &with_options(&rest, 2)?,
    ]))
}

/// `[?label, ...filters]`.
pub(super) fn ts_querylabels(arguments: PhpArray) -> Arguments {
    let mut processed = match at(&arguments, 0) {
        Value::Null => php_array!["LABELS"],
        label => php_array!["VALUES", label],
    };
    let filters = arguments.slice(1, None, false);
    if !filters.is_empty() {
        push(&mut processed, "FILTER");
        push_all(&mut processed, filters.values());
    }
    Ok(processed)
}

/// `[key, from, ?options]`.
pub(super) fn ts_read(arguments: PhpArray) -> Arguments {
    let processed = arguments.slice(0, Some(2), false);
    match argument::to_array_if_arrayable(&at(&arguments, 2))? {
        Some(options) => Ok(PhpArray::merge(&[&processed, &options])),
        None => Ok(processed),
    }
}

/// `Command::setArguments()`: the arguments as given.
pub(super) const fn as_given(arguments: PhpArray) -> Arguments {
    Ok(arguments)
}

#[cfg(test)]
mod tests {
    use php2rs_compatibility_tools::value::Key;

    use super::*;

    #[test]
    fn filtered_arguments_keep_their_keys() {
        let filtered = filter_arguments(&php_array!["a", false, Value::Null, 0_i64]);
        let expected: PhpArray = [
            (Key::Int(0), Value::from("a")),
            (Key::Int(3), Value::Int(0)),
        ]
        .into_iter()
        .collect();
        assert_eq!(expected, filtered);
    }
}
