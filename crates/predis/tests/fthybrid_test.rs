//! The tests of `FT.HYBRID` that are not recorded: without a server, with
//! results in an order of the server's choice, and one that gives a float to
//! a parameter `int`.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/Search/FTHYBRID_Test.php

use std::thread;
use std::time::Duration;

use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use php2rs_predis_predis::argument::hybrid_search::{
    Combine, HybridSearchQuery, KnnVectorSearchConfig, LinearCombineConfig,
    RangeVectorSearchConfig, RrfCombineConfig,
};
use php2rs_predis_predis::argument::schema_fields::{
    NumericField, TagField, TextField, VectorField,
};
use php2rs_predis_predis::argument::search::CreateArguments;
use php2rs_predis_predis::command::utility::to_blob;
use php2rs_predis_predis::{Client, Command};

use crate::support::{assert_same, assoc, list, redis_8, reply, vals};

const ITEMS: [([f64; 4], &str); 5] = [
    ([1.0, 2.0, 7.0, 8.0], "red shoes"),
    ([1.0, 4.0, 7.0, 8.0], "green shoes with red laces"),
    ([1.0, 2.0, 6.0, 5.0], "red dress"),
    ([2.0, 3.0, 6.0, 5.0], "orange dress"),
    ([5.0, 6.0, 7.0, 8.0], "black shoes"),
];

/// `createHybridSearchIndex()` and `generateData($redis, 10)`.
fn fill(redis: &Client) {
    let vectors = vals!["TYPE", "FLOAT32", "DIM", 4, "DISTANCE_METRIC", "L2"];
    let schema = vec![
        Value::new_object(TextField::new("description")),
        Value::new_object(NumericField::new("price")),
        Value::new_object(TagField::new("color")),
        Value::new_object(TagField::new("item_type")),
        Value::new_object(NumericField::new("size")),
        Value::new_object(VectorField::new("embedding", "FLAT", vectors.clone())),
        Value::new_object(VectorField::new("embedding-hnsw", "HNSW", vectors)),
    ];
    let arguments = Value::new_object(CreateArguments::new().prefix(["item:"]));
    reply(redis.call("ftcreate", vec!["idx".into(), list(schema), arguments]));
    thread::sleep(Duration::from_millis(100));
    redis
        .pipeline_with(None, |pipe| {
            for (i, (vector, description)) in (0_i64..50).zip(ITEMS.iter().cycle()) {
                let mut words = description.split(' ');
                let fields = assoc(&[
                    ("description", (*description).into()),
                    ("embedding", Value::string(to_blob(vector))),
                    ("embedding-hnsw", Value::string(to_blob(vector))),
                    ("price", (15 + i % 4).into()),
                    ("color", words.next().unwrap().into()),
                    ("item_type", words.next().unwrap().into()),
                    ("size", (10 + i % 3).into()),
                ]);
                pipe.call("hmset", vec![format!("item:{i}").into(), fields.into()])?;
            }
            Ok(())
        })
        .unwrap();
}

/// The `[__key, __score]` of each result.
fn search(
    redis: &Client,
    vectors: impl FnOnce(RangeVectorSearchConfig) -> RangeVectorSearchConfig,
) -> Vec<[Value; 2]> {
    let vector = Value::string(to_blob(&[1.0, 2.0, 7.0, 6.0]));
    let query = HybridSearchQuery::<RangeVectorSearchConfig>::with_methods()
        .build_search_config(|config| config.query("@color:{none}"))
        .build_vector_search_config(vectors)
        .limit(0, 3)
        .params(&assoc(&[("vector", vector)]));
    let response = reply(redis.call("fthybrid", vec!["idx".into(), Value::new_object(query)]));
    pairs(&response)
}

/// The same for the nearest vectors to `[1, 2, 2, 3]`.
fn nearest(
    redis: &Client,
    vectors: impl FnOnce(KnnVectorSearchConfig) -> KnnVectorSearchConfig,
) -> Vec<[Value; 2]> {
    let vector = Value::string(to_blob(&[1.0, 2.0, 2.0, 3.0]));
    let query = HybridSearchQuery::<KnnVectorSearchConfig>::with_methods()
        .build_search_config(|config| config.query("@color:{none}"))
        .build_vector_search_config(vectors)
        .params(&assoc(&[("vector", vector)]));
    let response = reply(redis.call("fthybrid", vec!["idx".into(), Value::new_object(query)]));
    pairs(&response)
}

/// The first three of the red items and the nearest vectors to
/// `[1, 2, 7, 6]`.
fn combined<C: Combine>(
    redis: &Client,
    query: HybridSearchQuery<KnnVectorSearchConfig, C>,
) -> Vec<[Value; 2]> {
    let vector = Value::string(to_blob(&[1.0, 2.0, 7.0, 6.0]));
    let query = query
        .build_search_config(|config| config.query("@color:{red}"))
        .build_vector_search_config(|config| config.vector("@embedding", "$vector"))
        .limit(0, 3)
        .params(&assoc(&[("vector", vector)]));
    let response = reply(redis.call("fthybrid", vec!["idx".into(), Value::new_object(query)]));
    pairs(&response)
}

fn pairs(response: &Value) -> Vec<[Value; 2]> {
    let results = response
        .as_array()
        .and_then(|all| all.get(&Key::from("results")));
    let results = results
        .and_then(Value::as_array)
        .expect("the results")
        .values();
    let pair = |result: &Value| {
        let result = result.as_array().expect("an array");
        ["__key", "__score"].map(|name| result.get(&Key::from(name)).unwrap().clone())
    };
    results.map(pair).collect()
}

#[test]
fn testFilterArguments() {
    let vector = Value::string(to_blob(&[0.1, 0.2, 0.3]));
    let query = HybridSearchQuery::<KnnVectorSearchConfig>::with_methods()
        .build_search_config(|config| {
            let config = config.build_scorer_config(|scorer| scorer.of_type("DISMAX"));
            config.query("*")
        })
        .build_vector_search_config(|config| config.vector("vector", "$vector").k(5).ef(10))
        .params(&assoc(&[("vector", vector.clone())]));
    let mut command = Command::instance("FTHYBRID").unwrap();
    let arguments = PhpArray::list(["idx".into(), Value::new_object(query)]);
    command.set_arguments(arguments).unwrap();
    let mut expected = vals!["idx", "SEARCH", "*", "SCORER", "DISMAX", "VSIM", "vector"];
    expected.extend(vals![
        "$vector",
        "KNN",
        4,
        "K",
        5,
        "EF_RUNTIME",
        10,
        "PARAMS",
        2
    ]);
    expected.extend(["vector".into(), vector]);
    assert_eq!(PhpArray::list(expected), *command.arguments());
}

#[test]
fn testRawArguments() {
    let expected = PhpArray::list(vals!["1st", "2nd", "3rd", "4th"]);
    let mut command = Command::instance("FTHYBRID").unwrap();
    command.set_raw_arguments(expected.clone());
    assert_eq!(expected, *command.arguments());
}

/// Upstream's command has the id of the server.
#[test]
fn testCommandId() {
    assert_eq!("FT.HYBRID", Command::instance("FTHYBRID").unwrap().id());
}

#[test]
fn testParseResponse() {
    let command = Command::instance("FTHYBRID").unwrap();
    let result = || list(vals!["key", "value"]);
    let results = list(vec![result(), result()]);
    let response = list(vals!["total_results", 5, "results", results]);
    let result = || Value::from(assoc(&[("key", "value".into())]));
    let results = list(vec![result(), result()]);
    let expected = assoc(&[("total_results", 5.into()), ("results", results)]);
    assert_same(&expected.into(), &command.parse_response(response).unwrap());
}

#[test]
fn testHybridSearchQueryWithCombine() {
    let Some((_lock, redis)) = redis_8() else {
        return;
    };
    fill(&redis);
    let linear = HybridSearchQuery::<KnnVectorSearchConfig, LinearCombineConfig>::with_methods()
        .build_combine_config(|config| config.alpha(0.5).beta(0.5));
    let expected = [2, 7, 12].map(|item| result(item, "0.166666666667"));
    assert_eq!(expected.as_slice(), combined(&redis, linear));

    // upstream gives 0.5, of which PHP takes 0 with a deprecation
    let rrf = HybridSearchQuery::<KnnVectorSearchConfig, RrfCombineConfig>::with_methods()
        .build_combine_config(|config| config.window(3).rrf_constant(0));
    let expected = [result(2, "1.5"), result(0, "1"), result(7, "0.5")];
    assert_eq!(expected.as_slice(), combined(&redis, rrf));
}

fn result(item: i64, score: &str) -> [Value; 2] {
    [format!("item:{item}").into(), score.into()]
}

/// Three other results with `scores`: an index of the kind HNSW chooses among
/// equal distances.
#[track_caller]
fn has_red_dresses(redis: &Client, scores: &[Value], results: &[[Value; 2]]) {
    let actual: Vec<Value> = results.iter().map(|[_, score]| score.clone()).collect();
    assert_eq!(*scores, actual);
    for (i, [key, _]) in results.iter().enumerate() {
        assert!(results[..i].iter().all(|[other, _]| other != key));
        let description = reply(redis.call("hget", vec![key.clone(), "description".into()]));
        assert_same(&"red dress".into(), &description);
    }
}

#[test]
fn testHybridSearchQueryWithVsimRange() {
    let Some((_lock, redis)) = redis_8() else {
        return;
    };
    fill(&redis);
    let scores = vals!["0.016393442623", "0.0161290322581", "0.015873015873"];
    let results = search(&redis, |config| config.vector("@embedding", "$vector"));
    let keys = vals!["item:2", "item:7", "item:12"].into_iter();
    let expected: Vec<[Value; 2]> = keys.zip(scores.clone()).map(Into::into).collect();
    assert_eq!(expected, results);

    let results = search(&redis, |config| {
        let config = config.vector("@embedding-hnsw", "$vector");
        config.radius(2).epsilon(0.5)
    });
    has_red_dresses(&redis, &scores, &results);
}

#[test]
fn testHybridSearchQueryWithVsimKNN() {
    let Some((_lock, redis)) = redis_8() else {
        return;
    };
    fill(&redis);
    let scores = vals!["0.016393442623", "0.0161290322581", "0.015873015873"];
    let keys = vals!["item:2", "item:7", "item:12"].into_iter();
    let expected: Vec<[Value; 2]> = keys.zip(scores.clone()).map(Into::into).collect();
    assert_eq!(
        expected,
        nearest(&redis, |config| config.vector("@embedding", "$vector").k(3))
    );

    let results = nearest(&redis, |config| {
        config.vector("@embedding-hnsw", "$vector").k(3).ef(1)
    });
    has_red_dresses(&redis, &scores, &results);
}
