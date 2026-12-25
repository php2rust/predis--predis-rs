//! Port of the traits that Predis' command classes share: each changes the
//! arguments of one option, at the position that the command gives
//! (`static::$...ArgumentPositionOffset`).
//!
//! Upstream: predis/predis src/Command/Traits/Aggregate.php src/Command/Traits/BitByte.php src/Command/Traits/BloomFilters/BucketSize.php src/Command/Traits/BloomFilters/Capacity.php src/Command/Traits/BloomFilters/Error.php src/Command/Traits/BloomFilters/Expansion.php src/Command/Traits/BloomFilters/Items.php src/Command/Traits/BloomFilters/MaxIterations.php src/Command/Traits/BloomFilters/NoCreate.php src/Command/Traits/By/ByArgument.php src/Command/Traits/By/ByLexByScore.php src/Command/Traits/By/GeoBy.php src/Command/Traits/Count.php src/Command/Traits/DB.php src/Command/Traits/Expire/ExpireOptions.php src/Command/Traits/From/GeoFrom.php src/Command/Traits/Get/Get.php src/Command/Traits/Json/Indent.php src/Command/Traits/Json/Newline.php src/Command/Traits/Json/NxXxArgument.php src/Command/Traits/Json/Space.php src/Command/Traits/Keys.php src/Command/Traits/LeftRight.php src/Command/Traits/Limit/Limit.php src/Command/Traits/Limit/LimitObject.php src/Command/Traits/MinMaxModifier.php src/Command/Traits/Replace.php src/Command/Traits/Rev.php src/Command/Traits/Sorting.php src/Command/Traits/Storedist.php src/Command/Traits/Timeout.php src/Command/Traits/To/ServerTo.php src/Command/Traits/Weights.php src/Command/Traits/With/WithCoord.php src/Command/Traits/With/WithDist.php src/Command/Traits/With/WithHash.php src/Command/Traits/With/WithScores.php src/Command/Traits/With/WithValues.php

use php2rs_compatibility_tools::value::functions::strtoupper;
use php2rs_compatibility_tools::value::{
    Key, PhpArray, PhpString, Value, numeric, object, ops, php_array,
};

use crate::argument;
use crate::exception::{Exception, ExceptionClass};
use crate::php::{at, count as len, countable, is, key, push};

/// What a trait's `setArguments()` gives, or throws.
pub type Arguments = Result<PhpArray, Exception>;

/// `new UnexpectedValueException($message)`.
pub(crate) fn unexpected(message: impl Into<String>) -> Exception {
    Exception::new(ExceptionClass::UnexpectedValue, message)
}

/// Whether the arguments end before the position `offset`.
fn missing(arguments: &PhpArray, offset: usize) -> bool {
    offset >= arguments.len()
}

/// The key of the position `offset`.
fn index(offset: usize) -> i64 {
    i64::try_from(offset).unwrap_or(i64::MAX)
}

/// The arguments with the one at `offset` replaced (`array_slice()` before
/// and after it, then `array_merge()`).
fn replace_at(arguments: &PhpArray, offset: usize, replacement: &PhpArray) -> PhpArray {
    PhpArray::merge(&[
        &arguments.slice(0, Some(index(offset)), false),
        replacement,
        &arguments.slice(index(offset + 1), None, false),
    ])
}

/// `['nx' => 'NX', ...][$value] ?? null`: the names are the upper-case
/// values, and only the lower-case spelling is a key.
fn enum_value(names: &[&str], value: &PhpString) -> Value {
    names
        .iter()
        .find(|name| name.to_ascii_lowercase().as_bytes() == value.as_bytes())
        .map_or(Value::Null, |name| Value::from(*name))
}

/// `in_array(strtoupper($value), ['NX', ...])`.
pub(crate) fn in_enum(names: &[&str], value: &Value) -> Result<bool, Exception> {
    let value = strtoupper(value)?;
    Ok(names.iter().any(|name| name.as_bytes() == value.as_bytes()))
}

/// The enum value for the argument as spelled: `null` (PHP warns) for
/// another spelling than lower case.
pub(crate) fn as_spelled(names: &[&str], value: &Value) -> Value {
    value
        .to_php_string_or_stringable()
        .map_or(Value::Null, |value| enum_value(names, &value))
}

/// `implode(', ', array_keys($enum))`.
pub(crate) fn enum_keys(names: &[&str]) -> String {
    names.join(", ").to_ascii_lowercase()
}

/// The traits of an option with a number: -1 leaves it out (`false`),
/// another number below `minimum` is refused.
fn number_option(
    arguments: PhpArray,
    offset: usize,
    modifier: &str,
    minimum: i64,
    name: &str,
) -> Arguments {
    if missing(&arguments, offset) {
        return Ok(arguments);
    }
    let value = at(&arguments, index(offset));
    if matches!(value, Value::Int(-1)) {
        return Ok(replace_at(&arguments, offset, &php_array![false]));
    }
    if ops::less(&value, &Value::Int(minimum)) {
        return Err(unexpected(format!(
            "Wrong {name} argument value or position offset"
        )));
    }
    Ok(replace_at(&arguments, offset, &php_array![modifier, value]))
}

/// The traits of an option with a string: `''` leaves it out (`false`).
fn string_option(arguments: PhpArray, offset: usize, modifier: &str, name: &str) -> Arguments {
    if missing(&arguments, offset) {
        return Ok(arguments);
    }
    let value = at(&arguments, index(offset));
    if is(&value, "") {
        return Ok(replace_at(&arguments, offset, &php_array![false]));
    }
    if !matches!(value, Value::String(_)) {
        return Err(unexpected(format!(
            "{name} argument value should be a string"
        )));
    }
    Ok(replace_at(&arguments, offset, &php_array![modifier, value]))
}

/// The traits of a flag: `true` is the modifier, `false` stays.
fn flag(arguments: PhpArray, offset: usize, modifier: &str, name: &str) -> Arguments {
    match at(&arguments, index(offset)) {
        Value::Bool(false) => Ok(arguments),
        Value::Bool(true) => Ok(replace_at(&arguments, offset, &php_array![modifier])),
        _ => Err(unexpected(format!("Wrong {name} argument type"))),
    }
}

/// The traits of a flag that may be left out at the end.
fn optional_flag(arguments: PhpArray, offset: usize, modifier: &str) -> Arguments {
    if missing(&arguments, offset) {
        return Ok(arguments);
    }
    flag(arguments, offset, modifier, modifier)
}

/// The traits of a flag that is the last argument: `true` is the modifier,
/// `false` is dropped, another value stays.
fn last_flag(mut arguments: PhpArray, modifier: &str) -> PhpArray {
    match arguments.pop().unwrap_or_default() {
        Value::Bool(true) => push(&mut arguments, modifier),
        Value::Bool(false) => {}
        other => push(&mut arguments, other),
    }
    arguments
}

/// The traits that send `toArray()` of the first argument that is an
/// `interface`; `None` without one.
fn object_option(arguments: &PhpArray, interface: &str) -> Result<Option<PhpArray>, Exception> {
    let found = arguments.iter().find(|(_, value)| {
        value
            .as_object()
            .is_some_and(|o| object::is_instance(&**o, interface))
    });
    let Some((position, value)) = found else {
        return Ok(None);
    };
    let offset = position
        .as_int()
        .and_then(|i| usize::try_from(i).ok())
        .unwrap_or_default();
    let option = argument::to_array(value)?;
    Ok(Some(replace_at(arguments, offset, &option)))
}

/// An argument that must be one of `names`, given as a string.
fn enum_argument(
    arguments: &PhpArray,
    offset: usize,
    names: &[&str],
    message: impl FnOnce() -> String,
) -> Result<Value, Exception> {
    let value = at(arguments, index(offset));
    if matches!(value, Value::String(_)) && in_enum(names, &value)? {
        Ok(as_spelled(names, &value))
    } else {
        Err(unexpected(message()))
    }
}

/// `Aggregate`: `min`, `max` or `sum`.
///
/// # Errors
///
/// An `UnexpectedValueException` for another value.
pub fn aggregate(arguments: PhpArray, offset: usize) -> Arguments {
    const VALUES: &[&str] = &["MIN", "MAX", "SUM"];
    if missing(&arguments, offset) {
        return Ok(arguments);
    }
    let value = enum_argument(&arguments, offset, VALUES, || {
        format!(
            "Aggregate argument accepts only: {} values",
            enum_keys(VALUES)
        )
    })?;
    Ok(replace_at(
        &arguments,
        offset,
        &php_array!["AGGREGATE", value],
    ))
}

/// `BitByte`: a last argument `bit` or `byte` in upper case.
pub fn bit_byte(mut arguments: PhpArray) -> Arguments {
    const VALUES: &[&str] = &["BIT", "BYTE"];
    let value = arguments.pop().unwrap_or_default();
    if value.is_null() {
        return Ok(arguments);
    }
    let value = if in_enum(VALUES, &value)? {
        as_spelled(VALUES, &value)
    } else {
        value
    };
    push(&mut arguments, value);
    Ok(arguments)
}

/// `Expire\ExpireOptions`: a last argument `nx`, `xx`, `gt` or `lt` in
/// upper case.
pub fn expire_options(mut arguments: PhpArray) -> Arguments {
    const VALUES: &[&str] = &["NX", "XX", "GT", "LT"];
    let value = arguments.pop().unwrap_or_default();
    if value.is_null() {
        return Ok(arguments);
    }
    let value = if in_enum(VALUES, &value)? {
        Value::String(strtoupper(&value)?)
    } else {
        value
    };
    push(&mut arguments, value);
    Ok(arguments)
}

/// `BloomFilters\BucketSize`.
pub fn bucket_size(arguments: PhpArray, offset: usize) -> Arguments {
    number_option(arguments, offset, "BUCKETSIZE", 1, "bucket size")
}

/// `BloomFilters\Capacity`.
pub fn capacity(arguments: PhpArray, offset: usize) -> Arguments {
    number_option(arguments, offset, "CAPACITY", 1, "capacity")
}

/// `BloomFilters\Error`.
pub fn error(arguments: PhpArray, offset: usize) -> Arguments {
    number_option(arguments, offset, "ERROR", 0, "error")
}

/// `BloomFilters\Expansion`.
pub fn expansion(arguments: PhpArray, offset: usize) -> Arguments {
    number_option(arguments, offset, "EXPANSION", 1, "expansion")
}

/// `BloomFilters\MaxIterations`.
pub fn max_iterations(arguments: PhpArray, offset: usize) -> Arguments {
    number_option(arguments, offset, "MAXITERATIONS", 1, "max iterations")
}

/// `BloomFilters\Items`.
pub fn items(arguments: PhpArray, offset: usize) -> PhpArray {
    if missing(&arguments, offset) {
        return arguments;
    }
    let value = at(&arguments, index(offset));
    replace_at(&arguments, offset, &php_array!["ITEMS", value])
}

/// `BloomFilters\NoCreate`.
pub fn no_create(arguments: PhpArray, offset: usize) -> Arguments {
    optional_flag(arguments, offset, "NOCREATE")
}

/// `By\ByArgument`: the pattern of `BY`, `null` to leave it out.
pub fn by_argument(arguments: PhpArray, offset: usize) -> PhpArray {
    let value = at(&arguments, index(offset));
    if missing(&arguments, offset) || value.is_null() {
        return arguments;
    }
    replace_at(&arguments, offset, &php_array!["BY", value])
}

/// `By\ByLexByScore`: `bylex` or `byscore`, `false` to leave it out.
///
/// # Errors
///
/// An `UnexpectedValueException` for another value.
pub fn by_lex_by_score(arguments: PhpArray, offset: usize) -> Arguments {
    if matches!(at(&arguments, index(offset)), Value::Bool(false)) {
        return Ok(arguments);
    }
    let value = enum_argument(&arguments, offset, &["BYLEX", "BYSCORE"], || {
        "By argument accepts only \"bylex\" and \"byscore\" values".to_owned()
    })?;
    Ok(replace_at(&arguments, offset, &php_array![value]))
}

/// `By\GeoBy`: the `ByInterface` object.
///
/// # Errors
///
/// An `InvalidArgumentException` without one.
pub fn geo_by(arguments: &PhpArray) -> Arguments {
    object_option(arguments, argument::BY)?.ok_or_else(|| {
        Exception::new(
            ExceptionClass::InvalidArgument,
            "Invalid BY argument value given",
        )
    })
}

/// `From\GeoFrom`: the `FromInterface` object.
///
/// # Errors
///
/// An `InvalidArgumentException` without one.
pub fn geo_from(arguments: &PhpArray) -> Arguments {
    object_option(arguments, argument::FROM)?.ok_or_else(|| {
        Exception::new(
            ExceptionClass::InvalidArgument,
            "Invalid FROM argument value given",
        )
    })
}

/// `Limit\LimitObject`: the `LimitInterface` object, if there is one.
pub fn limit_object(arguments: PhpArray) -> Arguments {
    Ok(object_option(&arguments, argument::LIMIT)?.unwrap_or(arguments))
}

/// `Count`: with `any`, the argument after the count is replaced by `ANY`.
pub fn count(arguments: PhpArray, offset: usize, any: bool) -> Arguments {
    if !any || missing(&arguments, offset) {
        return number_option(arguments, offset, "COUNT", 1, "count");
    }
    let counted = number_option(arguments.clone(), offset, "COUNT", 1, "count")?;
    if counted.len() == arguments.len() {
        // a count of -1
        return Ok(counted);
    }
    Ok(PhpArray::merge(&[
        &counted.slice(0, Some(index(offset + 2)), false),
        &php_array!["ANY"],
        &arguments.slice(index(offset + 2), None, false),
    ]))
}

/// `Timeout`.
pub fn timeout(arguments: PhpArray, offset: usize) -> Arguments {
    number_option(arguments, offset, "TIMEOUT", 1, "timeout")
}

/// `DB`: the number of a database, a negative one to leave it out.
///
/// # Errors
///
/// An `UnexpectedValueException` for a value that is not numeric.
pub fn db(arguments: PhpArray, offset: usize) -> Arguments {
    if missing(&arguments, offset) {
        return Ok(arguments);
    }
    let value = at(&arguments, index(offset));
    let numeric = match &value {
        Value::Int(_) | Value::Float(_) => true,
        Value::String(s) => numeric::is_numeric(s.as_bytes()),
        _ => false,
    };
    if !numeric {
        return Err(unexpected("DB argument should be a valid numeric value"));
    }
    let option = if ops::less(&value, &Value::Int(0)) {
        PhpArray::new()
    } else {
        php_array!["DB", value]
    };
    Ok(replace_at(&arguments, offset, &option))
}

/// `Get\Get`: the patterns, each after its `GET`.
///
/// # Errors
///
/// An `UnexpectedValueException` for a value that is not an array.
pub fn get(arguments: PhpArray, offset: usize) -> Arguments {
    if missing(&arguments, offset) {
        return Ok(arguments);
    }
    let Value::Array(patterns) = at(&arguments, index(offset)) else {
        return Err(unexpected("Wrong get argument type"));
    };
    let patterns = patterns
        .values()
        .flat_map(|pattern| [Value::from("GET"), pattern.clone()]);
    Ok(replace_at(&arguments, offset, &PhpArray::list(patterns)))
}

/// `Json\Indent`.
pub fn indent(arguments: PhpArray, offset: usize) -> Arguments {
    string_option(arguments, offset, "INDENT", "Indent")
}

/// `Json\Newline`.
pub fn newline(arguments: PhpArray, offset: usize) -> Arguments {
    string_option(arguments, offset, "NEWLINE", "Newline")
}

/// `Json\Space`.
pub fn space(arguments: PhpArray, offset: usize) -> Arguments {
    string_option(arguments, offset, "SPACE", "Space")
}

/// `Json\NxXxArgument`: `nx` or `xx`, `null` to leave it out (`false`).
///
/// # Errors
///
/// An `UnexpectedValueException` for another value.
pub fn nx_xx(arguments: PhpArray, offset: usize) -> Arguments {
    const VALUES: &[&str] = &["NX", "XX"];
    if missing(&arguments, offset) {
        return Ok(arguments);
    }
    let value = at(&arguments, index(offset));
    if value.is_null() {
        return Ok(replace_at(&arguments, offset, &php_array![false]));
    }
    if !in_enum(VALUES, &value)? {
        return Err(unexpected(format!(
            "Argument accepts only: {} values",
            enum_keys(VALUES)
        )));
    }
    Ok(replace_at(
        &arguments,
        offset,
        &php_array![strtoupper(&value)?],
    ))
}

/// `Keys`: the keys of the array argument, after their number with
/// `with_numkeys`.
///
/// # Errors
///
/// An `UnexpectedValueException` for an argument that is not an array.
pub fn keys(arguments: &PhpArray, offset: usize, with_numkeys: bool) -> Arguments {
    let Value::Array(keys) = at(arguments, index(offset)) else {
        return Err(unexpected("Wrong keys argument type or position offset"));
    };
    let keys = if with_numkeys {
        PhpArray::merge(&[&php_array![len(&keys)], &keys])
    } else {
        keys
    };
    Ok(replace_at(arguments, offset, &keys))
}

/// `LeftRight`: `left` (the default) or `right`.
///
/// # Errors
///
/// An `UnexpectedValueException` for another value.
pub fn left_right(mut arguments: PhpArray, offset: usize) -> Arguments {
    const VALUES: &[&str] = &["LEFT", "RIGHT"];
    if missing(&arguments, offset) {
        push(&mut arguments, "LEFT");
        return Ok(arguments);
    }
    let value = enum_argument(&arguments, offset, VALUES, || {
        format!(
            "Left/Right argument accepts only: {} values",
            enum_keys(VALUES)
        )
    })?;
    Ok(replace_at(&arguments, offset, &php_array![value]))
}

/// `Limit\Limit`: an integer, or `true` for `LIMIT` alone; `false` drops
/// the arguments from there on.
///
/// # Errors
///
/// An `UnexpectedValueException` for another value.
pub fn limit(arguments: &PhpArray, offset: usize) -> Arguments {
    if missing(arguments, offset) {
        return Ok(arguments.slice(0, Some(index(offset)), false));
    }
    match at(arguments, index(offset)) {
        Value::Bool(false) => Ok(arguments.slice(0, Some(index(offset)), false)),
        Value::Bool(true) => Ok(replace_at(arguments, offset, &php_array!["LIMIT"])),
        Value::Int(limit) => Ok(replace_at(arguments, offset, &php_array!["LIMIT", limit])),
        _ => Err(unexpected("Wrong limit argument type")),
    }
}

/// `MinMaxModifier::resolveModifier()`: `min` (the default) or `max`.
///
/// # Errors
///
/// An `UnexpectedValueException` for another value.
pub fn min_max_modifier(mut arguments: PhpArray, offset: usize) -> Arguments {
    let modifier = if missing(&arguments, offset) {
        Value::from("MIN")
    } else {
        match at(&arguments, index(offset)) {
            Value::String(value) => enum_value(&["MIN", "MAX"], &value),
            _ => Value::Null,
        }
    };
    if modifier.is_null() {
        return Err(unexpected("Wrong type of modifier given"));
    }
    arguments.insert(index(offset), modifier);
    Ok(arguments)
}

/// `Replace`.
pub fn replace(arguments: PhpArray) -> PhpArray {
    last_flag(arguments, "REPLACE")
}

/// `Rev`.
pub fn rev(arguments: PhpArray, offset: usize) -> Arguments {
    flag(arguments, offset, "REV", "rev")
}

/// `Sorting`: `asc` or `desc`, `null` to leave it out (`false`).
///
/// # Errors
///
/// An `UnexpectedValueException` for another value.
pub fn sorting(arguments: PhpArray, offset: usize) -> Arguments {
    const VALUES: &[&str] = &["ASC", "DESC"];
    if missing(&arguments, offset) {
        return Ok(arguments);
    }
    let value = at(&arguments, index(offset));
    if value.is_null() {
        return Ok(replace_at(&arguments, offset, &php_array![false]));
    }
    if !in_enum(VALUES, &value)? {
        return Err(unexpected(format!(
            "Sorting argument accepts only: {} values",
            enum_keys(VALUES)
        )));
    }
    Ok(replace_at(
        &arguments,
        offset,
        &php_array![as_spelled(VALUES, &value)],
    ))
}

/// `Storedist`.
pub fn store_dist(arguments: PhpArray, offset: usize) -> Arguments {
    optional_flag(arguments, offset, "STOREDIST")
}

/// `To\ServerTo`: the `To` object, `null` to leave it out (`false`).
pub fn server_to(arguments: PhpArray, offset: usize) -> Arguments {
    if missing(&arguments, offset) {
        return Ok(arguments);
    }
    let to = match at(&arguments, index(offset)) {
        Value::Null => php_array![false],
        to => argument::to_array(&to)?,
    };
    Ok(replace_at(&arguments, offset, &to))
}

/// `Weights`: an empty array leaves them out.
///
/// # Errors
///
/// An `UnexpectedValueException` for a value that is not an array.
pub fn weights(mut arguments: PhpArray, offset: usize) -> Arguments {
    if missing(&arguments, offset) {
        return Ok(arguments);
    }
    let Value::Array(weights) = at(&arguments, index(offset)) else {
        return Err(unexpected("Wrong weights argument type"));
    };
    if weights.is_empty() {
        arguments.remove(&Key::Int(index(offset)));
        return Ok(arguments);
    }
    Ok(replace_at(
        &arguments,
        offset,
        &PhpArray::merge(&[&php_array!["WEIGHTS"], &weights]),
    ))
}

/// `With\WithCoord`.
pub fn with_coord(arguments: PhpArray, offset: usize) -> Arguments {
    optional_flag(arguments, offset, "WITHCOORD")
}

/// `With\WithDist`.
pub fn with_dist(arguments: PhpArray, offset: usize) -> Arguments {
    optional_flag(arguments, offset, "WITHDIST")
}

/// `With\WithHash`.
pub fn with_hash(arguments: PhpArray, offset: usize) -> Arguments {
    optional_flag(arguments, offset, "WITHHASH")
}

/// `With\WithScores`.
pub fn with_scores(arguments: PhpArray) -> PhpArray {
    last_flag(arguments, "WITHSCORES")
}

/// `WithScores::parseResponse()`: the members and their scores as pairs,
/// when the last argument is `WITHSCORES`.
pub fn parse_with_scores(arguments: &PhpArray, data: Value) -> Result<Value, Exception> {
    let with_scores = match at(arguments, len(arguments) - 1) {
        Value::String(last) => last.eq_ignore_ascii_case(b"WITHSCORES"),
        _ => false,
    };
    if !with_scores {
        return Ok(data);
    }
    let data = countable(&data)?;
    let mut result = PhpArray::new();
    let mut i = 0;
    while i < len(data) {
        match at(data, i) {
            // Relay
            Value::Array(row) => result.insert(key(&at(&row, 0))?, at(&row, 1)),
            member if data.contains_key(&Key::Int(i + 1)) => {
                i += 1;
                result.insert(key(&member)?, at(data, i));
            }
            _ => {}
        }
        i += 1;
    }
    Ok(Value::Array(result))
}

/// `With\WithValues`.
pub fn with_values(arguments: PhpArray) -> PhpArray {
    last_flag(arguments, "WITHVALUES")
}
