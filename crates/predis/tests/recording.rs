//! The recordings of upstream's tests (`oracle/recorders/`): their cases,
//! the PHP values in them, and the comparison of a result with PHP's.
//!
//! Upstream: none

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use php2rs_compatibility_tools::value;
use php2rs_compatibility_tools::value::json::decode_assoc;
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, ops};
use php2rs_predis_predis::argument::{
    ByBox, ByRadius, FromLonLat, FromMember, LimitOffsetCount, To,
};
use php2rs_predis_predis::consumer::push::PushResponse;
use php2rs_predis_predis::response::Error;
use php2rs_predis_predis::retry::{NoBackoff, Retry};
use php2rs_predis_predis::{Exception, Status};

use crate::recorded_builders::{Given, builder, field};

/// The cases of `tests/data/$name.json`.
pub fn recording(name: &str) -> Vec<PhpArray> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name)
        .with_extension("json");
    let json = fs::read(path).unwrap();
    let cases = decode_assoc(&json, 512, false).expect("the recording is JSON");
    array(&cases)
        .values()
        .map(|case| array(case).clone())
        .collect()
}

#[track_caller]
pub const fn array(value: &Value) -> &PhpArray {
    value.as_array().expect("an array")
}

pub fn member<'a>(object: &'a PhpArray, name: &str) -> Option<&'a Value> {
    object.get(&Key::from(name))
}

#[track_caller]
pub fn text(object: &PhpArray, name: &str) -> String {
    let value = member(object, name).and_then(Value::as_string);
    value.expect(name).to_string_lossy().into_owned()
}

/// A recorded value. JSON arrays are PHP lists; a JSON object stands for
/// what JSON cannot say: `map` an array with keys, `new` an object (`then`:
/// the calls made on it), `hex` a string that is not UTF-8.
pub fn decoded(value: &Value) -> Value {
    let Value::Array(json) = value else {
        return value.clone();
    };
    if json.is_list() {
        return Value::Array(PhpArray::list(json.values().map(decoded)));
    }
    if let Some(entries) = member(json, "map") {
        return Value::Array(
            array(entries)
                .values()
                .map(|entry| {
                    let entry = array(entry);
                    let (_, key) = entry.first().unwrap();
                    let (_, value) = entry.last().unwrap();
                    (Key::from_value(key).unwrap(), decoded(value))
                })
                .collect(),
        );
    }
    if let Some(arguments) = member(json, "with") {
        let arguments: Vec<Value> = array(arguments).values().map(decoded).collect();
        let calls = member(json, "then").map(array);
        return object(&text(json, "new"), &arguments, calls);
    }
    if member(json, "float").is_some() {
        // "INF", "-INF" and "NAN" are names of Rust too.
        return Value::Float(text(json, "float").parse().unwrap());
    }
    if member(json, "varies").is_some() {
        return Value::from(format!("{VARIES}{}", text(json, "varies")));
    }
    if member(json, "hex").is_some() {
        let bytes: Vec<u8> = text(json, "hex")
            .as_bytes()
            .chunks(2)
            .map(|digits| u8::from_str_radix(str::from_utf8(digits).unwrap(), 16).unwrap())
            .collect();
        return Value::string(bytes);
    }
    panic!("an unknown value {json:?}")
}

/// `new $class(...$arguments)`, and the calls `[$method, $arguments]` on a
/// builder.
fn object(class: &str, arguments: &[Value], calls: Option<&PhpArray>) -> Value {
    if class == "stdClass" {
        return Value::new_object(StdClass::from_array(PhpArray::new()));
    }
    if let Some(class) = class.strip_prefix("Predis\\Command\\Argument\\") {
        if let Some(mut builder) = builder(class) {
            for call in calls.into_iter().flat_map(PhpArray::values) {
                let (_, method) = array(call).first().unwrap();
                let (_, given) = array(call).last().unwrap();
                let given: Vec<Value> = array(given).values().map(decoded).collect();
                let method = method.to_php_string().unwrap();
                builder
                    .call(&method.to_string_lossy(), &Given(&given))
                    .unwrap();
            }
            return builder.object();
        }
        if let Some((field, _)) = field(class, &Given(arguments)) {
            return field;
        }
    }
    assert!(calls.is_none(), "calls on {class}");
    let name = |i: usize| arguments[i].to_php_string().unwrap();
    let unit = |i: usize| name(i).to_string_lossy().into_owned();
    let int = |i: usize| ops::to_int(&arguments[i]);
    let float = |i: usize| ops::to_float(&arguments[i]);
    let class = class.strip_prefix("Predis\\").unwrap();
    match class {
        "Command\\Argument\\Geospatial\\ByBox" => {
            Value::new_object(ByBox::new(int(0), int(1), &unit(2)).unwrap())
        }
        "Command\\Argument\\Geospatial\\ByRadius" => {
            Value::new_object(ByRadius::new(int(0), &unit(1)).unwrap())
        }
        "Command\\Argument\\Geospatial\\FromLonLat" => {
            Value::new_object(FromLonLat::new(float(0), float(1)))
        }
        "Command\\Argument\\Geospatial\\FromMember" => Value::new_object(FromMember::new(name(0))),
        "Command\\Argument\\Server\\LimitOffsetCount" => {
            Value::new_object(LimitOffsetCount::new(int(0), int(1)))
        }
        "Command\\Argument\\Server\\To" => {
            let is_force = arguments.get(2).is_some_and(Value::is_truthy);
            Value::new_object(To::new(name(0), int(1), is_force))
        }
        "Consumer\\Push\\PushResponse" => {
            Value::new_object(PushResponse::new(array(&arguments[0]).clone()))
        }
        // The tests have retries without a time between them only.
        "Retry\\Retry" => Value::new_object(Retry::new(NoBackoff, int(1))),
        "Retry\\Strategy\\NoBackoff" => Value::Null,
        // A session command: its class is compared only.
        "Command\\Redis\\HIMPORT" => Value::from("Predis\\Command\\Redis\\HIMPORT"),
        "Response\\Status" => Value::new_object(Status::new(unit(0))),
        "Response\\Error" => Value::new_object(Error::new(unit(0))),
        other => panic!("no Rust class for {other}"),
    }
}

/// What starts the value of a reply that was another one in each
/// recording; the name of its type follows.
const VARIES: &str = "\0varies:";

/// The type of a value that varies.
fn varying_type(value: &Value) -> Option<String> {
    let text = value.as_string()?.to_string_lossy().into_owned();
    text.strip_prefix(VARIES).map(str::to_owned)
}

/// `$expected === $actual`, objects by their class and what they hold.
fn same(expected: &Value, actual: &Value) -> bool {
    if let Some(kind) = varying_type(expected) {
        return match actual {
            Value::Int(_) => kind == "integer",
            Value::Float(_) => kind == "double",
            Value::String(_) => kind == "string",
            _ => false,
        };
    }
    match (expected, actual) {
        (Value::Array(expected), Value::Array(actual)) => {
            expected.len() == actual.len()
                && expected
                    .iter()
                    .zip(actual)
                    .all(|((k, v), (key, value))| k == key && same(v, value))
        }
        (Value::Object(expected), Value::Object(actual)) => {
            let array = |object: &value::Object| {
                object
                    .call_method("toArray", &[])
                    .map(|array| array.unwrap())
            };
            let is_same_array = match (array(expected), array(actual)) {
                (Some(expected), Some(actual)) => same(&expected, &actual),
                (None, None) => true,
                _ => false,
            };
            let push = |object: &value::Object| {
                let response = object.downcast_ref::<PushResponse>()?;
                Some((response.data_type().unwrap(), response.payload()))
            };
            let is_same_push = match (push(expected), push(actual)) {
                (Some((kind, payload)), Some((actual, actual_payload))) => {
                    kind == actual && same(&payload.into(), &actual_payload.into())
                }
                (None, None) => true,
                _ => false,
            };
            is_same_push
                && expected.class() == actual.class()
                && expected.to_php_string() == actual.to_php_string()
                && is_same_array
        }
        _ => expected.identical(actual),
    }
}

/// The upstream `Class::method#data set` of a case.
fn name(case: &PhpArray) -> String {
    let file = text(case, "file");
    let class = file.trim_start_matches("tests/").trim_end_matches(".php");
    let set = match member(case, "set") {
        None | Some(Value::Null) => String::new(),
        Some(set) => format!("#{}", set.to_php_string().unwrap()),
    };
    format!("{}::{}{set}", class.replace('/', "\\"), text(case, "test"))
}

/// As [`same`], for lists that have their elements in any order, also
/// inside of one another (a reply with the members of a set) or of an array
/// with names.
fn same_in_any_order(expected: &Value, actual: &Value) -> bool {
    let (Some(expected), Some(actual)) = (expected.as_array(), actual.as_array()) else {
        return same(expected, actual);
    };
    if !expected.is_list() {
        let has_same = |(key, value)| {
            let other = actual.get(key);
            other.is_some_and(|other| same_in_any_order(value, other))
        };
        return expected.len() == actual.len() && expected.iter().all(has_same);
    }
    let mut left: Vec<&Value> = actual.values().collect();
    actual.is_list()
        && expected.len() == actual.len()
        && expected.values().all(|value| {
            let found = left
                .iter()
                .position(|other| same_in_any_order(value, other));
            found.map(|at| left.swap_remove(at)).is_some()
        })
}

/// Whether a call, or a command, had the outcome that PHP recorded in
/// `call`: `returns` or `throws`. The error shows both.
pub fn is_outcome(call: &PhpArray, actual: &Result<Value, Exception>) -> Result<(), String> {
    let thrown = member(call, "throws");
    let returns = member(call, "returns");
    assert_ne!(thrown.is_some(), returns.is_some(), "one outcome a call");
    let expected = returns.map_or(Value::Null, decoded);
    let is_same = match (actual, thrown) {
        (Err(e), Some(thrown)) => {
            let exception = [e.class.name(), e.message.as_str()].map(Value::from);
            PhpArray::list(exception) == *array(thrown)
        }
        (Ok(actual), None) if member(call, "in_any_order").is_some() => {
            same_in_any_order(&expected, actual)
        }
        (Ok(actual), None) => same(&expected, actual),
        _ => false,
    };
    if is_same {
        return Ok(());
    }
    Err(format!(
        "\n    PHP:  {:?}\n    Rust: {actual:?}",
        thrown.map_or(Ok(&expected), Err)
    ))
}

/// Replays the cases with `replay`, and fails with the name of each case
/// that differs from PHP.
#[track_caller]
pub fn replay_all(cases: &[PhpArray], mut replay: impl FnMut(&PhpArray) -> Result<(), String>) {
    assert_ne!(0, cases.len(), "no recorded case");
    let failures: Vec<String> = cases
        .iter()
        .filter_map(|case| {
            let failure = replay(case).err()?;
            Some(format!("{}\n    {failure}", name(case)))
        })
        .collect();
    assert!(
        failures.is_empty(),
        "{} of {} cases differ from PHP:\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
}

/// The ledger points a test to the replay if, and only if, the test is
/// recorded; a recorded test that a Rust test of its own ports may point
/// to that one.
#[track_caller]
pub fn ledger_names(recordings: &[&str], replay: &str) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../parity/predis/predis.tsv");
    let ledger = fs::read_to_string(path).unwrap();
    let mut claimed = BTreeSet::new();
    let mut ported = BTreeSet::new();
    for row in ledger.lines().filter(|line| !line.starts_with('#')) {
        let columns: Vec<&str> = row.split('\t').collect();
        let (_, method) = columns[1].split_once("::").unwrap();
        let test = (columns[0].to_owned(), method.to_owned());
        if columns[2] == "ported" {
            ported.insert(test.clone());
            if columns[3] == replay {
                claimed.insert(test);
            }
        }
    }
    let recorded: BTreeSet<(String, String)> = recordings
        .iter()
        .flat_map(|file| recording(file))
        .map(|case| (text(&case, "file"), text(&case, "test")))
        .collect();
    let not_recorded: Vec<_> = claimed.difference(&recorded).collect();
    assert!(not_recorded.is_empty(), "not recorded: {not_recorded:?}");
    let not_ported: Vec<_> = recorded.difference(&ported).collect();
    assert!(not_ported.is_empty(), "not in the ledger: {not_ported:?}");
}
