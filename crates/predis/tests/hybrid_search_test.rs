//! Port of the tests of the arguments of `FT.HYBRID`.
//!
//! Upstream: predis/predis tests/Predis/Command/Argument/Search/HybridSearch/Combine/LinearCombineConfigTest.php
//! Upstream: predis/predis tests/Predis/Command/Argument/Search/HybridSearch/Combine/RRFCombineConfigTest.php
//! Upstream: predis/predis tests/Predis/Command/Argument/Search/HybridSearch/HybridSearchQueryTest.php
//! Upstream: predis/predis tests/Predis/Command/Argument/Search/HybridSearch/ReducerTest.php
//! Upstream: predis/predis tests/Predis/Command/Argument/Search/HybridSearch/ScorerConfigTest.php
//! Upstream: predis/predis tests/Predis/Command/Argument/Search/HybridSearch/SearchConfigTest.php
//! Upstream: predis/predis tests/Predis/Command/Argument/Search/HybridSearch/VectorSearch/KNNVectorSearchConfigTest.php
//! Upstream: predis/predis tests/Predis/Command/Argument/Search/HybridSearch/VectorSearch/RangeVectorSearchConfigTest.php

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::ExceptionClass;
use php2rs_predis_predis::argument::hybrid_search::{
    Combine, HybridSearchQuery, KnnVectorSearchConfig, LinearCombineConfig,
    RangeVectorSearchConfig, Reducer, RrfCombineConfig, ScorerConfig, SearchConfig, VectorSearch,
};
use rstest::rstest;

use crate::support::{assert_arguments, assert_throws, assoc, vals};

#[rstest]
#[case::with_alpha(
    LinearCombineConfig::new().alpha(0.2),
    &vals!["COMBINE", "LINEAR", 2, "ALPHA", 0.2]
)]
#[case::with_beta(
    LinearCombineConfig::new().beta(0.2),
    &vals!["COMBINE", "LINEAR", 2, "BETA", 0.2]
)]
#[case::with_all_arguments(
    LinearCombineConfig::new().alpha(0.3).beta(0.2).alias("alias"),
    &vals!["COMBINE", "LINEAR", 6, "ALPHA", 0.3, "BETA", 0.2, "YIELD_SCORE_AS", "alias"]
)]
#[case::with_window(
    RrfCombineConfig::new().window(5),
    &vals!["COMBINE", "RRF", 2, "WINDOW", 5]
)]
#[case::with_constant(
    RrfCombineConfig::new().rrf_constant(5),
    &vals!["COMBINE", "RRF", 2, "CONSTANT", 5]
)]
#[case::with_all(
    RrfCombineConfig::new().window(10).rrf_constant(5).alias("alias"),
    &vals!["COMBINE", "RRF", 6, "WINDOW", 10, "CONSTANT", 5, "YIELD_SCORE_AS", "alias"]
)]
fn combines(#[case] config: impl Combine, #[case] expected: &[Value]) {
    assert_arguments(expected, &config.to_array());
}

#[rstest]
#[case::reducer(
    Reducer::reduce(Reducer::REDUCE_MAX, ["prop1", "prop2"], Some("alias")).to_array(),
    &vals!["MAX", 2, "prop1", "prop2", "AS", "alias"]
)]
#[case::with_type(ScorerConfig::new().of_type(ScorerConfig::TYPE_BM25).to_array(), &vals!["BM25"])]
#[case::with_yield_score_as(
    ScorerConfig::new().alias("alias").to_array(),
    &vals!["YIELD_SCORE_AS", "alias"]
)]
#[case::with_all(
    ScorerConfig::new().of_type(ScorerConfig::TYPE_DISMAX).alias("alias").to_array(),
    &vals!["DISMAX", "YIELD_SCORE_AS", "alias"]
)]
#[case::with_query(SearchConfig::new().query("*").to_array(), &vals!["SEARCH", "*"])]
#[case::with_as(
    SearchConfig::new().query("*").alias("alias").to_array(),
    &vals!["SEARCH", "*", "YIELD_SCORE_AS", "alias"]
)]
#[case::with_scorer(
    SearchConfig::new()
        .query("*")
        .build_scorer_config(|scorer| scorer.of_type(ScorerConfig::TYPE_DOCSCORE))
        .to_array(),
    &vals!["SEARCH", "*", "SCORER", "DOCSCORE"]
)]
fn testToArray(#[case] arguments: PhpArray, #[case] expected: &[Value]) {
    assert_arguments(expected, &arguments);
}

fn knn() -> KnnVectorSearchConfig {
    KnnVectorSearchConfig::new()
        .vector("vector", "$vector")
        .k(5)
}

fn range() -> RangeVectorSearchConfig {
    let config = RangeVectorSearchConfig::new();
    config.vector("vector", "$vector").radius(5)
}

#[rstest]
#[case::vector_and_k(knn(), &vals!["KNN", 2, "K", 5])]
#[case::vector_k_and_ef_runtime(knn().ef(5), &vals!["KNN", 4, "K", 5, "EF_RUNTIME", 5])]
#[case::vector_k_and_filter(knn().filter("*"), &vals!["KNN", 2, "K", 5, "FILTER", "*"])]
#[case::knn_with_all(
    knn().ef(5).filter("*").alias("alias"),
    &vals!["KNN", 4, "K", 5, "EF_RUNTIME", 5, "FILTER", "*", "YIELD_SCORE_AS", "alias"]
)]
#[case::vector_and_radius(range(), &vals!["RANGE", 2, "RADIUS", 5])]
#[case::vector_radius_and_epsilon(
    range().epsilon(0.2),
    &vals!["RANGE", 4, "RADIUS", 5, "EPSILON", 0.2]
)]
#[case::vector_radius_and_filter(
    range().filter("*"),
    &vals!["RANGE", 2, "RADIUS", 5, "FILTER", "*"]
)]
#[case::testAs(
    range().epsilon(0.2).alias("alias").filter("*"),
    &vals!["RANGE", 4, "RADIUS", 5, "EPSILON", 0.2, "FILTER", "*", "YIELD_SCORE_AS", "alias"]
)]
fn searches_vectors(#[case] config: impl VectorSearch, #[case] expected: &[Value]) {
    let expected = [&vals!["VSIM", "vector", "$vector"], expected].concat();
    assert_arguments(&expected, &config.to_array().unwrap());
}

#[rstest]
#[case::knn(KnnVectorSearchConfig::new().filter("filter").alias("alias"))]
#[case::range(RangeVectorSearchConfig::new().filter("filter").alias("alias"))]
fn testToArrayThrowsExceptionOnMissingProperty(#[case] config: impl VectorSearch) {
    assert_throws(
        config.to_array(),
        ExceptionClass::ValueError,
        "Vector configuration not specified.",
    );
}

/// The query of each case, with the search that they all have.
fn query<V: VectorSearch, C: Combine>(vectors: V) -> HybridSearchQuery<V, C> {
    HybridSearchQuery::with_methods()
        .build_search_config(|config| {
            config
                .build_scorer_config(|scorer| scorer.of_type(ScorerConfig::TYPE_DISMAX))
                .query("*")
        })
        .build_vector_search_config(|_| vectors)
}

fn knn_query<C: Combine>() -> HybridSearchQuery<KnnVectorSearchConfig, C> {
    query(knn().ef(10))
}

fn default_query() -> HybridSearchQuery {
    knn_query()
}

#[track_caller]
fn assert_query<V: VectorSearch, C: Combine>(
    vectors: &[Value],
    expected: &[Value],
    query: &HybridSearchQuery<V, C>,
) {
    let start = vals![
        "SEARCH", "*", "SCORER", "DISMAX", "VSIM", "vector", "$vector"
    ];
    let expected = [&start, vectors, expected].concat();
    assert_arguments(&expected, &query.to_array().unwrap());
}

#[test]
fn queries_with_range_vector_search() {
    let query: HybridSearchQuery<_> = query(range().epsilon(0.2));
    assert_query(&vals!["RANGE", 4, "RADIUS", 5, "EPSILON", 0.2], &[], &query);
}

#[rstest]
#[case::with_rrf(
    knn_query::<RrfCombineConfig>()
        .build_combine_config(|config| config.window(5).rrf_constant(10)),
    &vals!["COMBINE", "RRF", 4, "WINDOW", 5, "CONSTANT", 10]
)]
#[case::with_linear(
    knn_query::<LinearCombineConfig>()
        .build_combine_config(|config| config.alpha(0.2).beta(0.3)),
    &vals!["COMBINE", "LINEAR", 4, "ALPHA", 0.2, "BETA", 0.3]
)]
#[case::with_default_configs(default_query(), &[])]
#[case::with_load(
    default_query().load(["field1", "field2"]),
    &vals!["LOAD", 2, "field1", "field2"]
)]
#[case::with_group_by(
    default_query().group_by(
        ["field1", "field2"],
        [
            Reducer::reduce(Reducer::REDUCE_COUNT, ["prop1", "prop2"], Some("alias")),
            Reducer::reduce(Reducer::REDUCE_MAX, ["prop1", "prop2"], None),
        ],
    ),
    &vals![
        "GROUPBY", 2, "field1", "field2", "REDUCE", "COUNT", 2, "prop1", "prop2", "AS", "alias",
        "REDUCE", "MAX", 2, "prop1", "prop2"
    ]
)]
#[case::with_apply(
    default_query().apply(&assoc(&[("field", "expr".into())])),
    &vals!["APPLY", "expr", "AS", "field"]
)]
#[case::with_sort_by(
    default_query().sort_by(&assoc(&[("field", "DESC".into())])).unwrap(),
    &vals!["SORTBY", 2, "field", "DESC"]
)]
#[case::with_filter(default_query().filter("expr"), &vals!["FILTER", "expr"])]
#[case::with_limit(default_query().limit(0, 10), &vals!["LIMIT", 0, 10])]
#[case::with_params(
    default_query().params(&assoc(&[("param1", "value1".into()), ("param2", "value2".into())])),
    &vals!["PARAMS", 4, "param1", "value1", "param2", "value2"]
)]
#[case::with_explain_score(default_query().explain_score(), &vals!["EXPLAINSCORE"])]
#[case::with_timeout(default_query().timeout(), &vals!["TIMEOUT"])]
#[case::with_cursor(
    default_query().with_cursor(Some(10), Some(10)),
    &vals!["WITHCURSOR", "COUNT", 10, "MAXIDLE", 10]
)]
fn queries<C: Combine>(
    #[case] query: HybridSearchQuery<KnnVectorSearchConfig, C>,
    #[case] expected: &[Value],
) {
    let vectors = vals!["KNN", 4, "K", 5, "EF_RUNTIME", 10];
    assert_query(&vectors, expected, &query);
}
