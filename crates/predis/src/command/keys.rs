//! Port of the `prefixKeys()` of Predis' command classes: each adds the
//! `prefix` client option to the arguments that are keys.
//!
//! Upstream adds an argument where a count of keys is larger than the
//! number of arguments; here only the arguments that are there get the
//! prefix.
//!
//! Upstream: predis/predis src/Command/PrefixableCommand.php src/Command/PrefixableCommandInterface.php

use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Value, ops};

use crate::php::{at, count, is};

/// `prefixKeys($prefix)`, on the arguments of a command.
pub type PrefixKeys = fn(&mut PhpArray, &[u8]);

/// `"$prefix{$arguments[$index]}"`, for an argument that is there.
fn prefix_at(arguments: &mut PhpArray, index: i64, prefix: &[u8]) {
    if let Some(value) = arguments.get_mut(&Key::Int(index)) {
        let key = value.to_php_string().unwrap_or_default();
        *value = Value::String(PhpString::from([prefix, key.as_bytes()].concat()));
    }
}

/// `strtoupper((string) $arguments[$index])`.
fn upper(arguments: &PhpArray, index: i64) -> Vec<u8> {
    let value = at(arguments, index).to_php_string().unwrap_or_default();
    value.as_bytes().to_ascii_uppercase()
}

/// `array_values($arguments)`.
fn reindex(arguments: &mut PhpArray) {
    if !arguments.is_list() {
        *arguments = PhpArray::list(arguments.values().cloned());
    }
}

/// `applyPrefixForAllArguments($prefix)`.
pub fn all(arguments: &mut PhpArray, prefix: &[u8]) {
    let keys: Vec<Key> = arguments.keys().cloned().collect();
    for index in keys.iter().filter_map(Key::as_int) {
        prefix_at(arguments, index, prefix);
    }
}

/// `applyPrefixForFirstArgument($prefix)`.
pub fn first(arguments: &mut PhpArray, prefix: &[u8]) {
    prefix_at(arguments, 0, prefix);
}

/// `applyPrefixForInterleavedArgument($prefix)`: the arguments 0, 2, 4...
pub fn interleaved(arguments: &mut PhpArray, prefix: &[u8]) {
    for i in (0..count(arguments)).step_by(2) {
        prefix_at(arguments, i, prefix);
    }
}

/// `applyPrefixSkippingLastArgument($prefix)`.
pub fn skipping_last(arguments: &mut PhpArray, prefix: &[u8]) {
    for i in 0..count(arguments) - 1 {
        prefix_at(arguments, i, prefix);
    }
}

/// `applyPrefixSkippingFirstArgument($prefix)`.
pub fn skipping_first(arguments: &mut PhpArray, prefix: &[u8]) {
    for i in 1..count(arguments) {
        prefix_at(arguments, i, prefix);
    }
}

/// `applyPrefixForFirstTwoArguments($prefix)`.
pub fn first_two(arguments: &mut PhpArray, prefix: &[u8]) {
    reindex(arguments);
    for i in 0..2 {
        prefix_at(arguments, i, prefix);
    }
}

/// `applyPrefixForNumkeysArguments($prefix, $numkeysOffset)`: as many
/// arguments as the one at `numkeys_offset` says, which are after it.
pub fn numkeys(arguments: &mut PhpArray, prefix: &[u8], numkeys_offset: i64) {
    reindex(arguments);
    let numkeys = ops::to_int(&at(arguments, numkeys_offset));
    let last = numkeys_offset
        .saturating_add(numkeys)
        .min(count(arguments) - 1);
    for i in numkeys_offset + 1..=last {
        prefix_at(arguments, i, prefix);
    }
}

/// The commands whose first argument is the number of their keys.
pub(super) fn numkeys_0(arguments: &mut PhpArray, prefix: &[u8]) {
    numkeys(arguments, prefix, 0);
}

/// The commands whose second argument is the number of their keys, such as
/// a script.
pub(super) fn numkeys_1(arguments: &mut PhpArray, prefix: &[u8]) {
    numkeys(arguments, prefix, 1);
}

/// A destination key, then the number of the source keys.
pub(super) fn store(arguments: &mut PhpArray, prefix: &[u8]) {
    first(arguments, prefix);
    numkeys_1(arguments, prefix);
}

/// `JSON.MSET` and `TS.MADD`: the first of each three arguments.
pub(super) fn triplets(arguments: &mut PhpArray, prefix: &[u8]) {
    for i in (0..count(arguments)).step_by(3) {
        prefix_at(arguments, i, prefix);
    }
}

/// `MSETEX`: the number of the keys, then each with its value.
pub(super) fn msetex(arguments: &mut PhpArray, prefix: &[u8]) {
    let keys = ops::to_int(&at(arguments, 0));
    let end = keys.saturating_mul(2).min(count(arguments));
    for i in (1..end.max(1)).step_by(2) {
        prefix_at(arguments, i, prefix);
    }
}

/// The commands with a key after one of these subcommands.
fn subcommand(arguments: &mut PhpArray, prefix: &[u8], subcommands: &[&[u8]]) {
    if !at(arguments, 1).is_null() && subcommands.contains(&&*upper(arguments, 0)) {
        prefix_at(arguments, 1, prefix);
    }
}

pub(super) fn bless(arguments: &mut PhpArray, prefix: &[u8]) {
    subcommand(arguments, prefix, &[b"GET", b"SET", b"CLEAR"]);
}

pub(super) fn cluster(arguments: &mut PhpArray, prefix: &[u8]) {
    subcommand(arguments, prefix, &[b"KEYSLOT"]);
}

pub(super) fn himport(arguments: &mut PhpArray, prefix: &[u8]) {
    subcommand(arguments, prefix, &[b"SET"]);
}

pub(super) fn json_debug(arguments: &mut PhpArray, prefix: &[u8]) {
    subcommand(arguments, prefix, &[b"MEMORY"]);
}

pub(super) fn object(arguments: &mut PhpArray, prefix: &[u8]) {
    let subcommands: &[&[u8]] = &[b"ENCODING", b"FREQ", b"IDLETIME", b"REFCOUNT"];
    subcommand(arguments, prefix, subcommands);
}

pub(super) fn xinfo(arguments: &mut PhpArray, prefix: &[u8]) {
    subcommand(arguments, prefix, &[b"STREAM", b"GROUPS", b"CONSUMERS"]);
}

/// `XGROUP`: every subcommand has a key.
pub(super) fn second(arguments: &mut PhpArray, prefix: &[u8]) {
    prefix_at(arguments, 1, prefix);
}

pub(super) fn pubsub(arguments: &mut PhpArray, prefix: &[u8]) {
    match &*upper(arguments, 0) {
        b"CHANNELS" | b"SHARDCHANNELS" => prefix_at(arguments, 1, prefix),
        b"NUMSUB" | b"SHARDNUMSUB" => skipping_first(arguments, prefix),
        _ => {}
    }
}

/// `GEORADIUS`: the key, and those of `STORE` and `STOREDIST` from the
/// argument `options` on.
fn radius(arguments: &mut PhpArray, prefix: &[u8], options: i64) {
    prefix_at(arguments, 0, prefix);
    let mut i = options;
    while i < count(arguments) {
        if matches!(&*upper(arguments, i), b"STORE" | b"STOREDIST") {
            i += 1;
            prefix_at(arguments, i, prefix);
        }
        i += 1;
    }
}

pub(super) fn georadius(arguments: &mut PhpArray, prefix: &[u8]) {
    radius(arguments, prefix, 5);
}

pub(super) fn georadius_by_member(arguments: &mut PhpArray, prefix: &[u8]) {
    radius(arguments, prefix, 4);
}

/// `MIGRATE`: the key, or those after `KEYS`.
pub(super) fn migrate(arguments: &mut PhpArray, prefix: &[u8]) {
    let length = count(arguments);
    if length < 3 {
        return;
    }
    // The options start after host, port, key, destination-db and timeout.
    let mut i = 5;
    while i < length {
        match &*upper(arguments, i) {
            b"AUTH" => i += 1,
            b"AUTH2" => i += 2,
            b"KEYS" => {
                for key in i + 1..length {
                    prefix_at(arguments, key, prefix);
                }
                return;
            }
            _ => {}
        }
        i += 1;
    }
    prefix_at(arguments, 2, prefix);
}

/// The key, and the patterns and keys of the options of `SORT`.
fn sort_options(arguments: &mut PhpArray, prefix: &[u8], stores: bool) {
    prefix_at(arguments, 0, prefix);
    let mut i = 1;
    while i < count(arguments) {
        match &*upper(arguments, i) {
            b"STORE" if !stores => {}
            b"BY" | b"STORE" => {
                i += 1;
                prefix_at(arguments, i, prefix);
            }
            b"GET" => {
                i += 1;
                // `GET #` gives the element itself.
                if !is(&at(arguments, i), "#") {
                    prefix_at(arguments, i, prefix);
                }
            }
            b"LIMIT" => i += 2,
            _ => {}
        }
        i += 1;
    }
}

pub(super) fn sort(arguments: &mut PhpArray, prefix: &[u8]) {
    sort_options(arguments, prefix, true);
}

pub(super) fn sort_ro(arguments: &mut PhpArray, prefix: &[u8]) {
    reindex(arguments);
    sort_options(arguments, prefix, false);
}

/// `XREAD` and `XREADGROUP`: `STREAMS key [key ...] id [id ...]`.
pub(super) fn streams(arguments: &mut PhpArray, prefix: &[u8]) {
    let length = count(arguments);
    let Some(streams) = (0..length).find(|&i| is(&at(arguments, i), "STREAMS")) else {
        return;
    };
    let keys = (length - streams - 1) / 2;
    for i in streams + 1..=streams + keys {
        prefix_at(arguments, i, prefix);
    }
}
