//! The connected test of `FT.HYBRID` whose results come in an order of the
//! server's choice.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/Search/FTHYBRID_Test.php

use std::thread;
use std::time::Duration;

use php2rs_compatibility_tools::value::{Key, Value};
use php2rs_predis_predis::Client;
use php2rs_predis_predis::argument::hybrid_search::{HybridSearchQuery, RangeVectorSearchConfig};
use php2rs_predis_predis::argument::schema_fields::{NumericField, TagField, TextField, VectorField};
use php2rs_predis_predis::argument::search::CreateArguments;
use php2rs_predis_predis::command::utility::to_blob;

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
    let results = response.as_array().and_then(|all| all.get(&Key::from("results")));
    let results = results.and_then(Value::as_array).expect("the results").values();
    let pair = |result: &Value| {
        let result = result.as_array().expect("an array");
        ["__key", "__score"].map(|name| result.get(&Key::from(name)).unwrap().clone())
    };
    results.map(pair).collect()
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
    let actual: Vec<Value> = results.iter().map(|[_, score]| score.clone()).collect();
    assert_eq!(scores, actual);
    for (i, [key, _]) in results.iter().enumerate() {
        assert!(results[..i].iter().all(|[other, _]| other != key));
        let description = reply(redis.call("hget", vec![key.clone(), "description".into()]));
        assert_same(&"red dress".into(), &description);
    }
}
