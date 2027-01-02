//! The connected tests of `FT.SEARCH` that time out: how many documents
//! the server finds before that is never the same.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/Search/FTSEARCH_Test.php

use std::thread;
use std::time::Duration;

use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use php2rs_predis_predis::argument::schema_fields::{TextField, VectorField};
use php2rs_predis_predis::argument::search::{CreateArguments, SearchArguments};
use php2rs_predis_predis::command::utility::to_blob;
use php2rs_predis_predis::{Client, Exception, ExceptionClass, Response};

use crate::support::{assert_throws, assoc, list, redis_8_with, reply, vals};

const DIMENSION: usize = 8_192;
const DOCUMENTS: usize = 1_500;
const POLICY: &str = "search-on-timeout";

fn vector(value: f64) -> Value {
    Value::string(to_blob(&vec![value; DIMENSION]))
}

/// `createSearchTimeoutIndex()` and `addDataForSearchTimeout()`.
fn fill(redis: &Client) {
    let dimension = i64::try_from(DIMENSION).unwrap();
    let attributes = vals!["TYPE", "FLOAT32", "DIM", dimension, "DISTANCE_METRIC", "L2"];
    let schema = vec![
        Value::new_object(TextField::new("description")),
        Value::new_object(VectorField::new("embedding", "FLAT", attributes)),
    ];
    let arguments = CreateArguments::new().prefix(["search-timeout-item:"]);
    let arguments = vec![
        "idx".into(),
        list(schema),
        Value::new_object(arguments),
    ];
    reply(redis.call("ftcreate", arguments));
    thread::sleep(Duration::from_millis(100));
    let vectors = [0.1, 0.2, 0.3, 0.4, 0.5].map(vector);
    for start in (0..DOCUMENTS).step_by(250) {
        redis
            .pipeline_with(None, |pipe| {
                for i in start..start + 250 {
                    let fields = assoc(&[
                        ("description", "red shoes".into()),
                        ("embedding", vectors[i % vectors.len()].clone()),
                    ]);
                    let key = format!("search-timeout-item:{i}");
                    pipe.call("hmset", vec![key.into(), fields.into()])?;
                }
                Ok(())
            })
            .unwrap();
    }
}

fn search(redis: &Client) -> Result<Response, Exception> {
    let query = format!("*=>[KNN {DOCUMENTS} @embedding $vec]");
    let arguments = SearchArguments::new()
        .params(["vec".into(), vector(0.25)])
        .timeout(1);
    let arguments = vec!["idx".into(), query.into(), Value::new_object(arguments)];
    redis.call("ftsearch", arguments)
}

/// Searches with vectors that always time out.
fn search_with_mock_timeout(redis: &Client) -> Result<Response, Exception> {
    let mock = |state| {
        let command = vals!["_FT.DEBUG", "VECSIM_MOCK_TIMEOUT", state];
        redis.execute_raw(&command).unwrap();
    };
    mock("enable");
    let response = search(redis);
    mock("disable");
    response
}

/// `$run` with another `search-on-timeout`.
fn with_policy<T>(redis: &Client, policy: &str, run: impl FnOnce() -> T) -> T {
    let original = reply(redis.call("config", vals!["GET", POLICY]));
    let original = original.as_array().and_then(|all| all.get(&Key::from(POLICY)));
    let original = original.expect("the policy").clone();
    reply(redis.call("config", vals!["SET", POLICY, policy]));
    let result = run();
    reply(redis.call("config", vec!["SET".into(), POLICY.into(), original]));
    result
}

fn total(response: &PhpArray, key: impl Into<Key>) -> i64 {
    let Some(Value::Int(total)) = response.get(&key.into()) else {
        panic!("no number of results")
    };
    *total
}

#[test]
fn testSearchQueryWithTimeoutFailPolicyThrowsException() {
    let Some((_lock, redis)) = redis_8_with(2) else {
        return;
    };
    fill(&redis);
    let response = with_policy(&redis, "fail", || search_with_mock_timeout(&redis));
    assert_throws(
        response,
        ExceptionClass::Server,
        "Timeout limit was reached",
    );
}

#[test]
fn testSearchQueryWithTimeoutReturnPolicyReturnsPartialResults() {
    let Some((_lock, redis)) = redis_8_with(2) else {
        return;
    };
    fill(&redis);
    let response = reply(search(&redis));
    assert!(total(response.as_array().expect("an array"), 0) >= 0);
}

#[test]
fn testSearchQueryWithTimeoutReturnPolicyCarriesWarningResp3() {
    let Some((_lock, redis)) = redis_8_with(3) else {
        return;
    };
    fill(&redis);
    let response = reply(search_with_mock_timeout(&redis));
    let response = response.as_array().expect("an array");
    assert!(total(response, "total_results") >= 0);
    let warnings = response.get(&Key::from("warning"));
    let warnings = warnings.and_then(Value::as_array).expect("the warnings");
    let expected = Value::from("Timeout limit was reached");
    assert!(
        warnings.values().any(|warning| *warning == expected),
        "{warnings:?}"
    );
}

#[test]
fn testSearchQueryWithTimeoutReturnStrictPolicyReturnsPartialResults() {
    let Some((_lock, redis)) = redis_8_with(2) else {
        return;
    };
    fill(&redis);
    let response = with_policy(&redis, "return-strict", || reply(search(&redis)));
    let response = response.as_array().expect("an array");
    assert!(response.is_empty() || total(response, 0) >= 0);
}
