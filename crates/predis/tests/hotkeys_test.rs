//! The connected tests of `HOTKEYS`, whose replies have the times that the
//! server measured.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/HOTKEYS_Test.php

use std::thread;
use std::time::Duration;

use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use php2rs_predis_predis::Client;
use rstest::rstest;

use crate::support::{assert_same, list, redis_8_with, reply, vals};

const METRICS: [&str; 2] = ["CPU", "NET"];

fn hotkeys(redis: &Client, method: &str, arguments: Vec<Value>) -> Value {
    reply(redis.container("hotkeys").unwrap().call(method, arguments))
}

fn start(redis: &Client, metrics: &[&str], rest: Vec<Value>) {
    let mut arguments = vec![list(
        metrics.iter().map(|metric| (*metric).into()).collect(),
    )];
    arguments.extend(rest);
    assert_same(&"OK".into(), &hotkeys(redis, "start", arguments));
}

/// The first element of `get()`.
fn tracked(redis: &Client) -> PhpArray {
    let all = hotkeys(redis, "get", Vec::new());
    let first = all.as_array().and_then(|all| all.get(&Key::Int(0)));
    first
        .and_then(Value::as_array)
        .expect("what was tracked")
        .clone()
}

fn stop(redis: &Client) -> PhpArray {
    assert_same(&"OK".into(), &hotkeys(redis, "stop", Vec::new()));
    tracked(redis)
}

fn part<'a>(tracked: &'a PhpArray, name: &str) -> &'a PhpArray {
    let part = tracked.get(&Key::from(name)).and_then(Value::as_array);
    part.unwrap_or_else(|| panic!("no {name}"))
}

#[track_caller]
fn has(tracked: &PhpArray, name: &str, key: &str) {
    let has_key = part(tracked, name)
        .values()
        .any(|value| *value == Value::from(key));
    assert!(has_key, "{key} in {name}: {tracked:?}");
}

fn set(redis: &Client, key: &str, value: &str) {
    reply(redis.call("set", vals![key, value]));
}

#[rstest]
#[case::testRetrieveHotKeys(2)]
#[case::testRetrieveHotKeysResp3(3)]
fn testRetrieveHotKeys(#[case] protocol: i64) {
    let Some((_lock, redis)) = redis_8_with(protocol) else {
        return;
    };
    start(&redis, &METRICS[..1], Vec::new());
    (0..100).for_each(|_| set(&redis, "key", "value"));
    has(&stop(&redis), "by-cpu-time-us", "key");

    start(&redis, &METRICS, Vec::new());
    for _ in 0..100 {
        set(&redis, "key", "value");
        set(&redis, "key1", "value1");
    }
    let keys = stop(&redis);
    for name in ["by-cpu-time-us", "by-net-bytes"] {
        has(&keys, name, "key");
        has(&keys, name, "key1");
    }

    start(&redis, &METRICS, vals![12]);
    (0..13).for_each(|i| set(&redis, &format!("key:{i}"), &format!("value:{i}")));
    let keys = stop(&redis);
    let count = part(&keys, "by-cpu-time-us").len();
    assert!((1..=24).contains(&count), "{count}");
    assert_eq!(0, count % 2);

    start(&redis, &METRICS, vals![Value::Null, 1, 10]);
    thread::sleep(Duration::from_millis(1_200));
    let keys = tracked(&redis);
    assert_eq!(Some(&0.into()), keys.get(&Key::from("tracking-active")));
    assert_eq!(Some(&10.into()), keys.get(&Key::from("sample-ratio")));
    assert_same(&"OK".into(), &hotkeys(&redis, "reset", Vec::new()));
    assert_same(&Value::Null, &hotkeys(&redis, "get", Vec::new()));
}
