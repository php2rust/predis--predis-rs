//! Port of the `parseResponse()` of Predis' command classes. A reply that
//! is an error or a status is not parsed (`Client::onErrorResponse()`,
//! `Client::executeCommand()`).
//!
//! Upstream: predis/predis src/Command/Redis/ACL.php src/Command/Redis/BGREWRITEAOF.php src/Command/Redis/BGSAVE.php src/Command/Redis/CLIENT.php src/Command/Redis/CONFIG.php src/Command/Redis/GEOSEARCH.php src/Command/Redis/HGETALL.php src/Command/Redis/HRANDFIELD.php src/Command/Redis/HSCAN.php src/Command/Redis/INFO.php src/Command/Redis/LCS.php src/Command/Redis/LMPOP.php src/Command/Redis/PUBSUB.php src/Command/Redis/RANDOMKEY.php src/Command/Redis/SENTINEL.php src/Command/Redis/SLOWLOG.php src/Command/Redis/TYPE.php src/Command/Redis/XRANGE.php src/Command/Redis/XREAD.php src/Command/Redis/ZMPOP.php src/Command/Redis/ZPOPMAX.php src/Command/Redis/ZPOPMIN.php src/Command/Redis/ZRANGE.php src/Command/Redis/ZRANGEBYSCORE.php src/Command/Redis/ZSCAN.php src/Command/Redis/AbstractCommand/BZPOPBase.php
//! Upstream: predis/predis src/Command/Redis/BloomFilter/BFINFO.php src/Command/Redis/CuckooFilter/CFINFO.php src/Command/Redis/CountMinSketch/CMSINFO.php src/Command/Redis/TopK/TOPKINFO.php src/Command/Redis/TopK/TOPKLIST.php src/Command/Redis/TDigest/TDIGESTBYRANK.php src/Command/Redis/TDigest/TDIGESTBYREVRANK.php src/Command/Redis/TDigest/TDIGESTCDF.php src/Command/Redis/TDigest/TDIGESTINFO.php src/Command/Redis/TDigest/TDIGESTMAX.php src/Command/Redis/TDigest/TDIGESTMIN.php src/Command/Redis/TDigest/TDIGESTQUANTILE.php src/Command/Redis/TDigest/TDIGESTTRIMMED_MEAN.php
//! Upstream: predis/predis src/Command/Redis/ARINFO.php src/Command/Redis/COMMAND.php src/Command/Redis/FUNCTIONS.php src/Command/Redis/HOTKEYS.php src/Command/Redis/INCREX.php src/Command/Redis/VADD.php src/Command/Redis/VEMB.php src/Command/Redis/VGETATTR.php src/Command/Redis/VINFO.php src/Command/Redis/VLINKS.php src/Command/Redis/VREM.php src/Command/Redis/VSETATTR.php src/Command/Redis/VSIM.php src/Command/Redis/XCLAIM.php src/Command/Redis/XINFO.php src/Command/Redis/XPENDING.php src/Command/Redis/XREADGROUP.php src/Command/Redis/XREADGROUP_CLAIM.php src/Command/Redis/XREAD_V4.php src/Command/Redis/ZMOVE.php src/Command/Redis/Search/FTCONFIG.php src/Command/Redis/Search/FTHYBRID.php

#![expect(clippy::doc_markdown, reason = "the upstream paths are not code")]
#![expect(
    clippy::needless_pass_by_value,
    clippy::unnecessary_wraps,
    reason = "the functions have the signature of the command table"
)]

use php2rs_compatibility_tools::value::compare::loose_equals;
use php2rs_compatibility_tools::value::functions::{strtolower, strtoupper};
use php2rs_compatibility_tools::value::{
    Key, PhpArray, PhpString, Value, json, numeric, ops, php_array,
};

use super::traits;
use super::utility::{self, array_to_dictionary};
use crate::exception::Exception;
use crate::php::{array_of, at, count, countable, exists, is, item, key, named, push};

/// What `parseResponse()` gives, or throws.
pub(super) type Reply = Result<Value, Exception>;

/// `Command::parseResponse()`: the reply as it is.
pub(super) const fn as_is(_: &PhpArray, data: Value) -> Reply {
    Ok(data)
}

fn bytes_of(value: &Value) -> PhpString {
    value.to_php_string_or_stringable().unwrap_or_default()
}

fn string(bytes: &[u8]) -> Value {
    Value::String(PhpString::from(bytes))
}

/// `$result[$data[$i]] = $data[++$i]` for a list of names and values; a
/// last name without a value is `null`.
fn pairs(data: &PhpArray) -> Result<PhpArray, Exception> {
    let mut result = PhpArray::new();
    for i in (0..count(data)).step_by(2) {
        result.insert(key(&at(data, i))?, at(data, i + 1));
    }
    Ok(result)
}

/// As [`pairs`], a last name without a value left out.
fn complete_pairs(data: &PhpArray) -> PhpArray {
    let mut result = PhpArray::new();
    for i in (0..count(data)).step_by(2) {
        if exists(data, i + 1) {
            result.insert(Key::from(bytes_of(&at(data, i))), at(data, i + 1));
        }
    }
    result
}

/// As [`pairs`]; Relay gives each pair as an array.
fn pairs_or_rows(data: &PhpArray) -> Result<PhpArray, Exception> {
    let mut result = PhpArray::new();
    let mut i = 0;
    while i < count(data) {
        if let Value::Array(row) = at(data, i) {
            result.insert(key(&at(&row, 0))?, at(&row, 1));
        } else {
            result.insert(key(&at(data, i))?, at(data, i + 1));
            i += 1;
        }
        i += 1;
    }
    Ok(result)
}

pub(super) fn acl(_: &PhpArray, data: Value) -> Reply {
    Ok(match data {
        Value::Array(array) if !array.is_list() => Value::Array(PhpArray::list(
            array
                .iter()
                .flat_map(|(key, value)| [key.to_value(), value.clone()]),
        )),
        other => other,
    })
}

pub(super) fn bgrewriteaof(_: &PhpArray, data: Value) -> Reply {
    let started = Value::from("Background append only file rewriting started");
    Ok(Value::Bool(loose_equals(&data, &started)))
}

pub(super) fn bgsave(_: &PhpArray, data: Value) -> Reply {
    if is(&data, "Background saving started") {
        return Ok(Value::Bool(true));
    }
    Ok(data)
}

/// `BZPOPMIN` and `BZPOPMAX`.
pub(super) fn bzpop(_: &PhpArray, data: Value) -> Reply {
    let data = array_of("array_shift", "#1 ($array)", &data)?;
    let set = at(data, 0);
    if set.is_null() {
        return Ok(php_array![Value::Null].into());
    }
    let mut member = PhpArray::new();
    member.insert(key(&at(data, 1))?, at(data, 2));
    let mut result = PhpArray::new();
    result.insert(key(&set)?, Value::Array(member));
    Ok(Value::Array(result))
}

pub(super) fn client(arguments: &PhpArray, data: Value) -> Reply {
    if strtoupper(&at(arguments, 0))?.as_bytes() != b"LIST" {
        return Ok(data);
    }
    let data = bytes_of(&data);
    let mut lines: Vec<&[u8]> = data.split(|&c| c == b'\n').collect();
    lines.pop();
    let clients = lines.into_iter().map(|line| {
        let mut client = PhpArray::new();
        for pair in line.split(|&c| c == b' ') {
            let mut parts = pair.splitn(2, |&c| c == b'=');
            let name = parts.next().unwrap_or_default();
            client.insert(
                Key::from_bytes(name),
                parts.next().map_or(Value::Null, string),
            );
        }
        Value::Array(client)
    });
    Ok(Value::Array(PhpArray::list(clients)))
}

pub(super) fn config(_: &PhpArray, data: Value) -> Reply {
    match &data {
        Value::Array(list) if list.is_list() => Ok(Value::Array(pairs(list)?)),
        _ => Ok(data),
    }
}

pub(super) fn geosearch(_: &PhpArray, data: Value) -> Reply {
    let mut parsed = PhpArray::new();
    let mut member = Key::from("");
    let Value::Array(items) = data else {
        return Ok(Value::Array(parsed));
    };
    for item in items.values() {
        let Value::Array(row) = item else {
            push(&mut parsed, item.clone());
            continue;
        };
        for (column, value) in row {
            if *column == Key::Int(0) {
                member = key(value)?;
                continue;
            }
            let mut info = match parsed.get(&member) {
                Some(Value::Array(info)) => info.clone(),
                _ => PhpArray::new(),
            };
            let rounded = |value: &Value| Value::Float(numeric::round(ops::to_float(value), 5));
            match value {
                Value::String(_) => info.insert("dist", rounded(value)),
                Value::Int(_) => info.insert("hash", value.clone()),
                _ => {
                    info.insert("lng", rounded(&self::item(value, 0)));
                    info.insert("lat", rounded(&self::item(value, 1)));
                }
            }
            parsed.insert(member.clone(), Value::Array(info));
        }
    }
    Ok(Value::Array(parsed))
}

pub(super) fn hgetall(_: &PhpArray, data: Value) -> Reply {
    let list = array_of("array_values", "#1 ($array)", &data)?;
    if list.is_list() {
        return Ok(Value::Array(pairs(list)?));
    }
    Ok(data)
}

/// The leaves of nested arrays (`array_walk_recursive()`).
fn flatten(array: &PhpArray, leaves: &mut PhpArray) {
    for value in array.values() {
        match value {
            Value::Array(nested) => flatten(nested, leaves),
            leaf => push(leaves, leaf.clone()),
        }
    }
}

pub(super) fn hrandfield(_: &PhpArray, data: Value) -> Reply {
    let Value::Array(array) = &data else {
        return Ok(data);
    };
    let mut leaves = PhpArray::new();
    flatten(array, &mut leaves);
    Ok(Value::Array(leaves))
}

/// `HSCAN`: the cursor, and the fields with their values.
pub(super) fn hscan(arguments: &PhpArray, data: Value) -> Reply {
    let Value::Array(mut data) = data else {
        return Ok(data);
    };
    // After the key and the cursor, MATCH and COUNT each have one value.
    for i in (2..count(arguments)).step_by(2) {
        let option = bytes_of(&at(arguments, i));
        if option.as_bytes().eq_ignore_ascii_case(b"NOVALUES") {
            return Ok(Value::Array(data));
        }
    }
    let fields = pairs(countable(&at(&data, 1))?)?;
    data.insert(1_i64, Value::Array(fields));
    Ok(Value::Array(data))
}

pub(super) fn zscan(_: &PhpArray, data: Value) -> Reply {
    let Value::Array(mut data) = data else {
        return Ok(data);
    };
    let members = pairs(countable(&at(&data, 1))?)?
        .iter()
        .map(|(member, score)| (member.clone(), Value::Float(ops::to_float(score))))
        .collect();
    data.insert(1_i64, Value::Array(members));
    Ok(Value::Array(data))
}

pub(super) fn lcs(_: &PhpArray, data: Value) -> Reply {
    match &data {
        Value::Array(list) if list.is_list() => {
            let mut result = PhpArray::new();
            result.insert(key(&at(list, 0))?, at(list, 1));
            result.insert(key(&at(list, 2))?, at(list, 3));
            Ok(Value::Array(result))
        }
        _ => Ok(data),
    }
}

/// `LMPOP` and `BLMPOP`.
pub(super) fn lmpop(_: &PhpArray, data: Value) -> Reply {
    if data.is_null() {
        return Ok(data);
    }
    let mut result = PhpArray::new();
    result.insert(key(&item(&data, 0))?, item(&data, 1));
    Ok(Value::Array(result))
}

pub(super) fn pubsub(arguments: &PhpArray, data: Value) -> Reply {
    if strtolower(&at(arguments, 0))?.as_bytes() != b"numsub" {
        return Ok(data);
    }
    let channels = array_of(
        "Predis\\Command\\Redis\\PUBSUB::processNumsub",
        "#1 ($channels)",
        &data,
    )?;
    Ok(Value::Array(pairs(channels)?))
}

pub(super) fn randomkey(_: &PhpArray, data: Value) -> Reply {
    Ok(if is(&data, "") { Value::Null } else { data })
}

pub(super) fn sentinel(arguments: &PhpArray, data: Value) -> Reply {
    if !matches!(
        strtolower(&at(arguments, 0))?.as_bytes(),
        b"masters" | b"slaves"
    ) {
        return Ok(data);
    }
    let mut servers = array_of(
        "Predis\\Command\\Redis\\SENTINEL::processMastersOrSlaves",
        "#1 ($servers)",
        &data,
    )?
    .clone();
    let keys: Vec<Key> = servers.keys().cloned().collect();
    for server in keys {
        let node = servers.get(&server).cloned().unwrap_or_default();
        let node = pairs(countable(&node)?)?;
        servers.insert(server, Value::Array(node));
    }
    Ok(Value::Array(servers))
}

pub(super) fn slowlog(_: &PhpArray, data: Value) -> Reply {
    let Value::Array(entries) = data else {
        return Ok(data);
    };
    let log = entries
        .iter()
        .map(|(index, entry)| {
            let entry = php_array![
                "id" => item(entry, 0),
                "timestamp" => item(entry, 1),
                "duration" => item(entry, 2),
                "command" => item(entry, 3),
            ];
            (index.clone(), Value::Array(entry))
        })
        .collect();
    Ok(Value::Array(log))
}

/// `TYPE`: the name of the type that old servers give as a number.
pub(super) fn type_(_: &PhpArray, data: Value) -> Reply {
    if matches!(data, Value::String(_)) {
        return Ok(data);
    }
    let names = ["none", "string", "set", "list", "zset", "hash", "stream"];
    Ok((0..)
        .zip(names)
        .find(|(number, _)| loose_equals(&data, &Value::Int(*number)))
        .map_or(data, |(_, name)| Value::from(name)))
}

/// `XRANGE` and `XREVRANGE`.
pub(super) fn xrange(_: &PhpArray, data: Value) -> Reply {
    let mut result = PhpArray::new();
    if let Value::Array(entries) = data {
        for entry in entries.values() {
            let fields = pairs(countable(&item(entry, 1))?)?;
            result.insert(key(&item(entry, 0))?, Value::Array(fields));
        }
    }
    Ok(Value::Array(result))
}

pub(super) fn xread(_: &PhpArray, data: Value) -> Reply {
    let mut result = PhpArray::new();
    if let Value::Array(streams) = data {
        if !streams.is_list() {
            return Ok(Value::Array(streams));
        }
        for stream in streams.values() {
            result.insert(key(&item(stream, 0))?, item(stream, 1));
        }
    }
    Ok(Value::Array(result))
}

/// `ZMPOP` and `BZMPOP`. Upstream leaves out a member whose score is
/// falsy (`'0'`).
pub(super) fn zmpop(_: &PhpArray, data: Value) -> Reply {
    let data = array_of("array_shift", "#1 ($array)", &data)?;
    let set = at(data, 0);
    if set.is_null() {
        return Ok(php_array![Value::Null].into());
    }
    let mut members = PhpArray::new();
    let rows = at(&data.slice(1, None, false), 0);
    let rows = countable(&rows)?;
    for i in 0..count(rows) {
        let row = at(rows, i);
        let row = countable(&row)?;
        let mut j = 0;
        while j < count(row) {
            if at(row, j + 1).is_truthy() {
                members.insert(key(&at(row, j))?, at(row, j + 1));
                j += 1;
            }
            j += 1;
        }
    }
    let mut result = PhpArray::new();
    result.insert(key(&set)?, Value::Array(members));
    Ok(Value::Array(result))
}

/// `ZPOPMIN` and `ZPOPMAX`.
pub(super) fn zpop(_: &PhpArray, data: Value) -> Reply {
    Ok(Value::Array(pairs_or_rows(countable(&data)?)?))
}

/// `ZPOPMIN` and `ZPOPMAX` with RESP3: a pair, or a list of pairs.
pub(super) fn zpop_resp3(arguments: &PhpArray, data: Value) -> Reply {
    let rows = countable(&data)?;
    if rows.values().any(|row| row.as_array().is_none()) {
        return zpop(arguments, data);
    }
    each(arguments, rows, zpop)
}

/// The list of each element as `parser` gives it.
fn each(arguments: &PhpArray, data: &PhpArray, parser: fn(&PhpArray, Value) -> Reply) -> Reply {
    let elements = data
        .values()
        .map(|element| parser(arguments, element.clone()));
    Ok(Value::Array(PhpArray::list(
        elements.collect::<Result<Vec<_>, _>>()?,
    )))
}

/// `ZRANGE` and `ZREVRANGE`.
pub(super) fn zrange(arguments: &PhpArray, data: Value) -> Reply {
    if arguments.len() >= 4 && arguments.values().any(|a| is(a, "WITHSCORES")) {
        return zpop(arguments, data);
    }
    Ok(data)
}

/// `ZRANGE` and `ZREVRANGE` with RESP3: a list of pairs.
pub(super) fn zrange_resp3(arguments: &PhpArray, data: Value) -> Reply {
    match &data {
        Value::Array(rows) => each(arguments, rows, zrange),
        _ => Ok(data),
    }
}

/// `ZRANGEBYSCORE` and `ZREVRANGEBYSCORE` with RESP3.
pub(super) fn zrangebyscore_resp3(arguments: &PhpArray, data: Value) -> Reply {
    match &data {
        Value::Array(rows) => each(arguments, rows, zrangebyscore),
        _ => Ok(data),
    }
}

/// `ZDIFF` with RESP3.
pub(super) fn with_scores_resp3(arguments: &PhpArray, data: Value) -> Reply {
    let empty = PhpArray::new();
    each(arguments, data.as_array().unwrap_or(&empty), with_scores)
}

/// `ZRANGEBYSCORE` and `ZREVRANGEBYSCORE`.
pub(super) fn zrangebyscore(arguments: &PhpArray, data: Value) -> Reply {
    let mut i = 3;
    while i < count(arguments) {
        match strtoupper(&at(arguments, i))?.as_bytes() {
            b"WITHSCORES" => return zpop(arguments, data),
            b"LIMIT" => i += 2,
            _ => {}
        }
        i += 1;
    }
    Ok(data)
}

pub(super) fn with_scores(arguments: &PhpArray, data: Value) -> Reply {
    traits::parse_with_scores(arguments, data)
}

/// `BF.INFO`, `CF.INFO` and `CMS.INFO`: a list of one value stays.
pub(super) fn filter_info(_: &PhpArray, data: Value) -> Reply {
    let list = countable(&data)?;
    if list.len() > 1 {
        return Ok(Value::Array(complete_pairs(list)));
    }
    Ok(data)
}

/// `TOPK.INFO` and `TDIGEST.INFO`.
pub(super) fn sketch_info(_: &PhpArray, data: Value) -> Reply {
    Ok(Value::Array(complete_pairs(countable(&data)?)))
}

pub(super) fn topk_list(arguments: &PhpArray, data: Value) -> Reply {
    match at(arguments, count(arguments) - 1) {
        Value::String(last) if last.eq_ignore_ascii_case(b"WITHCOUNT") => {
            sketch_info(arguments, data)
        }
        _ => Ok(data),
    }
}

/// `nan`, `inf` and `-inf` as strings, as RESP2 gives them.
pub(super) fn tdigest_number(_: &PhpArray, data: Value) -> Reply {
    Ok(match data {
        Value::Float(f) if f.is_nan() => Value::from("nan"),
        Value::Float(f) if f.is_infinite() => Value::from(if f > 0.0 { "inf" } else { "-inf" }),
        other => other,
    })
}

pub(super) fn tdigest_numbers(arguments: &PhpArray, data: Value) -> Reply {
    let Value::Array(numbers) = data else {
        return Ok(data);
    };
    let numbers = numbers
        .iter()
        .map(|(key, number)| Ok((key.clone(), tdigest_number(arguments, number.clone())?)))
        .collect::<Result<PhpArray, Exception>>()?;
    Ok(Value::Array(numbers))
}

/// `COMMAND` and `FUNCTION`: a map as the flat list that RESP2 gives.
#[expect(
    clippy::only_used_in_recursion,
    reason = "the function has the signature of the command table"
)]
pub(super) fn flat_lists(arguments: &PhpArray, data: Value) -> Reply {
    let Value::Array(array) = data else {
        return Ok(data);
    };
    let is_list = array.is_list();
    let mut result = PhpArray::new();
    for (key, value) in &array {
        if !is_list {
            push(&mut result, key.to_value());
        }
        push(&mut result, flat_lists(arguments, value.clone())?);
    }
    Ok(Value::Array(result))
}

/// `FT.CONFIG` and `XREADGROUP`.
pub(super) fn map_to_pairs(_: &PhpArray, data: Value) -> Reply {
    Ok(utility::map_to_pairs(data))
}

/// `(bool) $data`.
pub(super) fn boolean(_: &PhpArray, data: Value) -> Reply {
    Ok(Value::Bool(data.is_truthy()))
}

/// `ARINFO` and `VINFO`: a list of names and values as a map.
pub(super) fn dictionary(_: &PhpArray, data: Value) -> Reply {
    match &data {
        Value::Array(list) if list.is_list() => {
            Ok(Value::Array(array_to_dictionary(list, None, true)?))
        }
        _ => Ok(data),
    }
}

/// The values of a list that `parse` changes; the keys stay.
fn mapped(
    list: &PhpArray,
    parse: impl Fn(&Value) -> Result<Value, Exception>,
) -> Result<PhpArray, Exception> {
    list.iter()
        .map(|(key, value)| Ok((key.clone(), parse(value)?)))
        .collect()
}

/// A list of names and values as a map, the nested lists as they are; a
/// map stays.
fn shallow(value: &Value) -> Result<Value, Exception> {
    let list = countable(value)?;
    if list.is_list() {
        return Ok(Value::Array(array_to_dictionary(list, None, false)?));
    }
    Ok(value.clone())
}

pub(super) fn hotkeys(_: &PhpArray, data: Value) -> Reply {
    let Value::Array(nodes) = &data else {
        return Ok(data);
    };
    let nodes = mapped(nodes, |node| {
        let node = countable(node)?;
        Ok(Value::Array(array_to_dictionary(node, None, false)?))
    })?;
    Ok(Value::Array(nodes))
}

/// `INCREX`: the numbers that RESP2 gives as strings.
pub(super) fn increx(_: &PhpArray, data: Value) -> Reply {
    let Value::Array(numbers) = &data else {
        return Ok(data);
    };
    let numbers = mapped(numbers, |value| {
        Ok(match value {
            Value::String(text) if numeric::is_numeric(text.as_bytes()) => {
                if text.as_bytes().iter().any(|c| b".eE".contains(c)) {
                    Value::Float(ops::to_float(value))
                } else {
                    Value::Int(ops::to_int(value))
                }
            }
            other => other.clone(),
        })
    })?;
    Ok(Value::Array(numbers))
}

pub(super) fn ft_hybrid(_: &PhpArray, data: Value) -> Reply {
    let mut response = array_to_dictionary(countable(&data)?, None, false)?;
    if let Value::Array(results) = named(&response, "results") {
        let results = mapped(&results, |result| {
            let result = countable(result)?;
            Ok(Value::Array(array_to_dictionary(result, None, true)?))
        })?;
        response.insert("results", Value::Array(results));
    }
    Ok(Value::Array(response))
}

/// `VEMB`: the components as floats.
pub(super) fn vemb(_: &PhpArray, data: Value) -> Reply {
    let vector = array_of("array_map", "#2 ($array)", &data)?;
    let vector = mapped(vector, |value| Ok(Value::Float(ops::to_float(value))))?;
    Ok(Value::Array(vector))
}

/// `VEMB ... RAW`: the kind and the blob, then numbers.
pub(super) fn vemb_raw(_: &PhpArray, data: Value) -> Reply {
    let data = countable(&data)?;
    let parsed = (0..count(data)).map(|i| match at(data, i) {
        value if i > 1 => Value::Float(ops::to_float(&value)),
        value => value,
    });
    Ok(Value::Array(PhpArray::list(parsed)))
}

/// `VGETATTR`: the attributes, decoded from their JSON.
pub(super) fn vgetattr(_: &PhpArray, data: Value) -> Reply {
    if data.is_null() {
        return Ok(data);
    }
    Ok(json::decode_assoc(bytes_of(&data).as_bytes(), 512, false).unwrap_or_default())
}

/// `VSIM ... WITHSCORES`, and each layer of `VLINKS ... WITHSCORES`.
fn scores(value: &Value) -> Result<Value, Exception> {
    let list = array_of("array_values", "#1 ($array)", value)?;
    if list.is_list() {
        let pairs = array_to_dictionary(list, Some(utility::float_pair), true)?;
        return Ok(Value::Array(pairs));
    }
    Ok(value.clone())
}

pub(super) fn vsim_scores(_: &PhpArray, data: Value) -> Reply {
    scores(&data)
}

pub(super) fn vlinks_scores(_: &PhpArray, data: Value) -> Reply {
    match &data {
        Value::Array(layers) => Ok(Value::Array(mapped(layers, scores)?)),
        _ => Ok(data),
    }
}

/// `XCLAIM`: the entries by id, or the ids with `JUSTID`.
pub(super) fn xclaim(_: &PhpArray, data: Value) -> Reply {
    let Value::Array(entries) = &data else {
        return Ok(Value::Array(PhpArray::new()));
    };
    if !matches!(at(entries, 0), Value::Null | Value::Array(_)) {
        return Ok(data);
    }
    let mut result = PhpArray::new();
    for entry in entries.values() {
        let fields = item(entry, 1);
        let fields = array_to_dictionary(countable(&fields)?, None, true)?;
        result.insert(key(&item(entry, 0))?, Value::Array(fields));
    }
    Ok(Value::Array(result))
}

/// `XPENDING`: the summary with the number of entries by consumer, or the
/// list of a range as it is.
pub(super) fn xpending(arguments: &PhpArray, data: Value) -> Reply {
    if !at(arguments, 2).is_null() {
        return Ok(data);
    }
    let consumers = match item(&data, 3) {
        Value::Array(rows) => {
            let mut consumers = PhpArray::new();
            for row in rows.values() {
                let number = Value::Int(ops::to_int(&item(row, 1)));
                consumers.insert(key(&item(row, 0))?, number);
            }
            Value::Array(consumers)
        }
        other => other,
    };
    let [pending, first, last] = [0, 1, 2].map(|i| item(&data, i));
    Ok(php_array![pending, first, last, consumers].into())
}

/// `XINFO::parseDict()`: the nested lists of names and values as maps.
fn nested_dictionaries(data: &PhpArray) -> Result<PhpArray, Exception> {
    if !data.is_list() {
        return Ok(data.clone());
    }
    let mut result = PhpArray::new();
    let mut i = 0;
    while i < count(data) {
        let name = at(data, i);
        if let Value::Array(nested) = &name {
            result.insert(i, Value::Array(nested_dictionaries(nested)?));
        } else if exists(data, i + 1) {
            i += 1;
            let value = match at(data, i) {
                Value::Array(nested) => Value::Array(nested_dictionaries(&nested)?),
                value => value,
            };
            result.insert(key(&name)?, value);
        }
        i += 1;
    }
    Ok(result)
}

/// The `entries` of an `XINFO STREAM ... FULL`.
fn stream_entries(stream: &mut PhpArray) -> Result<(), Exception> {
    if let Value::Array(entries) = named(stream, "entries") {
        stream.insert("entries", Value::Array(nested_dictionaries(&entries)?));
    }
    Ok(())
}

pub(super) fn xinfo(arguments: &PhpArray, data: Value) -> Reply {
    let list = countable(&data)?;
    if !is(&at(arguments, 0), "STREAM") {
        return Ok(Value::Array(nested_dictionaries(list)?));
    }
    let mut stream = match shallow(&data)? {
        Value::Array(stream) => stream,
        other => return Ok(other),
    };
    stream_entries(&mut stream)?;
    if let Value::Array(groups) = named(&stream, "groups") {
        let groups = mapped(&groups, |group| {
            let Value::Array(mut group) = shallow(group)? else {
                return Ok(group.clone());
            };
            if let Value::Array(consumers) = named(&group, "consumers") {
                group.insert("consumers", Value::Array(mapped(&consumers, shallow)?));
            }
            Ok(Value::Array(group))
        })?;
        stream.insert("groups", Value::Array(groups));
    }
    Ok(Value::Array(stream))
}

pub(super) fn xinfo_resp3(_: &PhpArray, data: Value) -> Reply {
    let Value::Array(mut stream) = data else {
        return Ok(data);
    };
    stream_entries(&mut stream)?;
    Ok(Value::Array(stream))
}

/// `ZMOVE`: the members that moved, with their scores.
pub(super) fn zmove(_: &PhpArray, data: Value) -> Reply {
    let Value::Array(rows) = &data else {
        return Ok(data);
    };
    let mut result = PhpArray::new();
    for row in rows.values() {
        let score = match item(row, 1) {
            // `inf` and `-inf`
            Value::String(text) if !numeric::is_numeric(text.as_bytes()) => {
                if text.as_bytes().starts_with(b"-") {
                    f64::NEG_INFINITY
                } else {
                    f64::INFINITY
                }
            }
            score => ops::to_float(&score),
        };
        result.insert(key(&item(row, 0))?, Value::Float(score));
    }
    Ok(Value::Array(result))
}

/// `INFO::parseResponse()`: the sections of the new format (`# Server`)
/// as nested arrays, or the flat old format.
pub(super) fn info(_: &PhpArray, data: Value) -> Reply {
    if !data.is_truthy() {
        return Ok(Value::Array(PhpArray::new()));
    }
    let data = bytes_of(&data);
    let lines: Vec<&[u8]> = data
        .split(|&c| c == b'\n')
        .map(|l| l.strip_suffix(b"\r").unwrap_or(l))
        .collect();
    let mut info = PhpArray::new();
    if lines.first().is_some_and(|l| l.starts_with(b"#")) {
        let mut current: Option<Key> = None;
        for row in lines {
            if row.is_empty() {
                continue;
            }
            if let Some(name) = row.strip_prefix(b"# ")
                && !name.is_empty()
            {
                let key = Key::from_bytes(name);
                info.insert(key.clone(), Value::Array(PhpArray::new()));
                current = Some(key);
                continue;
            }
            if !row.contains(&b':') {
                continue;
            }
            let (k, v) = parse_row(row);
            // `$current[$k] = $v` before any section makes an array that
            // the result does not hold
            if let Some(section) = &current
                && let Some(Value::Array(section)) = info.get_mut(section)
            {
                section.insert(k, v);
            }
        }
    } else {
        for row in lines {
            if !row.contains(&b':') {
                continue;
            }
            let (k, v) = parse_row(row);
            info.insert(k, v);
        }
    }
    Ok(Value::Array(info))
}

/// `INFO::parseRow()`.
fn parse_row(row: &[u8]) -> (Key, Value) {
    if row.starts_with(b"module:name") {
        return parse_module_row(row);
    }
    let (k, v) = row
        .iter()
        .position(|&c| c == b':')
        .map_or((row, &b""[..]), |at| (&row[..at], &row[at + 1..]));
    let key = Key::from(PhpString::from(k.to_vec()));
    let is_db = k
        .strip_prefix(b"db")
        .is_some_and(|n| !n.is_empty() && n.iter().all(u8::is_ascii_digit));
    if is_db {
        let mut db = PhpArray::new();
        for var in v.split(|&c| c == b',') {
            let (vk, vv) = var
                .iter()
                .position(|&c| c == b'=')
                .map_or((var, &b""[..]), |at| (&var[..at], &var[at + 1..]));
            db.insert(
                Key::from(PhpString::from(vk.trim_ascii().to_vec())),
                string(vv),
            );
        }
        return (key, Value::Array(db));
    }
    (key, string(v))
}

/// `INFO::parseModuleRow()`: `[name, [key => value, ...]]`.
fn parse_module_row(row: &[u8]) -> (Key, Value) {
    let mut parts = row.split(|&c| c == b':');
    let keyword = parts.next().unwrap_or_default();
    let data = parts.next().unwrap_or_default();
    let mut parsed = PhpArray::new();
    let mut rest = PhpArray::new();
    for item in data.split(|&c| c == b',') {
        let (k, v) = item
            .iter()
            .position(|&c| c == b'=')
            .map_or((item, &b""[..]), |at| (&item[..at], &item[at + 1..]));
        if k == b"name" {
            parsed.insert(Key::Int(0), string(v));
            continue;
        }
        rest.insert(Key::from(PhpString::from(k.to_vec())), string(v));
    }
    if !rest.is_empty() {
        parsed.insert(Key::Int(1), Value::Array(rest));
    }
    (
        Key::from(PhpString::from(keyword.to_vec())),
        Value::Array(parsed),
    )
}
