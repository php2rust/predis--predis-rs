//! The connected tests of `BLESS`, whose cursors differ with each server.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/BLESS_Test.php

use std::collections::BTreeSet;

use php2rs_compatibility_tools::value::{Key, Value};
use php2rs_predis_predis::Client;
use php2rs_predis_predis::command::container::Container;
use rstest::rstest;

use crate::support::{assert_same, assoc, list, redis_8_with, reply, vals};

const FLAG: &str = "NO-EVICT";

/// The cursor and the keys of `$redis->bless->scan(...)`.
fn scan(bless: &Container<'_, Client>, arguments: Vec<Value>) -> (Value, Vec<String>) {
    let scanned = reply(bless.call("scan", arguments));
    let scanned = scanned.as_array().expect("an array");
    let keys = scanned.get(&Key::Int(1)).and_then(Value::as_array);
    let text = |key: &Value| key.to_php_string().unwrap().to_string_lossy().into_owned();
    let keys = keys.expect("the keys").values().map(text).collect();
    (scanned.get(&Key::Int(0)).expect("the cursor").clone(), keys)
}

#[rstest]
#[case::testSetGetScanAndClearFlags(2)]
#[case::testSetGetScanAndClearFlagsResp3(3)]
fn testSetGetScanAndClearFlags(#[case] protocol: i64) {
    let Some((_lock, redis)) = redis_8_with(protocol) else {
        return;
    };
    for (key, value) in [("foo", "bar"), ("baz", "qux"), ("plain", "value")] {
        reply(redis.call("set", vals![key, value]));
    }
    let bless = redis.container("bless").unwrap();
    let call = |method: &str, arguments| reply(bless.call(method, arguments));
    let none = list(Vec::new());
    let one = Value::from(1);
    let zero = Value::from(0);

    assert_same(&none, &call("get", vals!["foo"]));
    assert_same(&one, &call("set", vals!["foo", FLAG]));
    assert_same(&zero, &call("set", vals!["foo", FLAG]));
    assert_same(&one, &call("set", vals!["baz", FLAG]));
    assert_same(&list(vals![FLAG]), &call("get", vals!["foo"]));
    assert_same(&none, &call("get", vals!["plain"]));

    let (cursor, mut keys) = scan(&bless, vals![0, FLAG]);
    assert_same(&"0".into(), &cursor);
    keys.sort();
    assert_eq!(vec!["baz", "foo"], keys);

    let mut cursor = zero.clone();
    let mut seen = BTreeSet::new();
    loop {
        let count = Value::from(assoc(&[("COUNT", 1.into())]));
        let (next, keys) = scan(&bless, vec![cursor, FLAG.into(), count]);
        seen.extend(keys);
        if next == "0".into() {
            break;
        }
        cursor = next;
    }
    assert_eq!(BTreeSet::from(["baz", "foo"].map(str::to_owned)), seen);

    assert_same(&one, &call("clear", vals!["foo", FLAG]));
    assert_same(&zero, &call("clear", vals!["foo", FLAG]));
    assert_same(&none, &call("get", vals!["foo"]));
    let (cursor, keys) = scan(&bless, vals![0, FLAG]);
    assert_same(&"0".into(), &cursor);
    assert_eq!(vec!["baz"], keys);
}
