//! Port of the query of `FT.HYBRID`: a text search and a vector search,
//! with one list of results.
//!
//! Upstream gives each part of the query to a callback that changes it;
//! here the callback takes the part and gives it back. Upstream's
//! `toArray()` adds the parts to the same list again at each call; here it
//! always gives the arguments of one query.
//!
//! Upstream: predis/predis src/Command/Argument/Search/HybridSearch/HybridSearchQuery.php src/Command/Argument/Search/HybridSearch/Reducer.php src/Command/Argument/Search/HybridSearch/ScorerConfig.php src/Command/Argument/Search/HybridSearch/SearchConfig.php
//! Upstream: predis/predis src/Command/Argument/Search/HybridSearch/Combine/BaseCombine.php src/Command/Argument/Search/HybridSearch/Combine/LinearCombineConfig.php src/Command/Argument/Search/HybridSearch/Combine/RRFCombineConfig.php
//! Upstream: predis/predis src/Command/Argument/Search/HybridSearch/VectorSearch/BaseVectorSearchConfig.php src/Command/Argument/Search/HybridSearch/VectorSearch/KNNVectorSearchConfig.php src/Command/Argument/Search/HybridSearch/VectorSearch/RangeVectorSearchConfig.php

use std::fmt;

use php2rs_compatibility_tools::value::{
    PhpArray, PhpObject, PhpString, Thrown, Value, functions, php_array,
};

use super::ARRAYABLE;
use super::builder::{Arguments, kinds};
use crate::command::utility::dictionary_to_array;
use crate::exception::{Exception, ExceptionClass};
use crate::php::{count, push, push_all};

kinds! { "Predis\\Command\\Argument\\Search\\HybridSearch\\":
    /// The marker of [`Reducer`].
    Reduce = "Reducer";
    /// The marker of [`ScorerConfig`].
    Scorer = "ScorerConfig";
}

/// A function that reduces each group of results to a value.
pub type Reducer = Arguments<Reduce>;
/// How the text search computes the score of a result.
pub type ScorerConfig = Arguments<Scorer>;

impl Reducer {
    /// `Reducer::REDUCE_COUNT`.
    pub const REDUCE_COUNT: &str = "COUNT";
    /// `Reducer::REDUCE_COUNT_DISTINCT`.
    pub const REDUCE_COUNT_DISTINCT: &str = "COUNT_DISTINCT";
    /// `Reducer::REDUCE_COUNT_DISTINCTISH`.
    pub const REDUCE_COUNT_DISTINCTISH: &str = "COUNT_DISTINCTISH";
    /// `Reducer::REDUCE_SUM`.
    pub const REDUCE_SUM: &str = "SUM";
    /// `Reducer::REDUCE_MIN`.
    pub const REDUCE_MIN: &str = "MIN";
    /// `Reducer::REDUCE_MAX`.
    pub const REDUCE_MAX: &str = "MAX";
    /// `Reducer::REDUCE_AVG`.
    pub const REDUCE_AVG: &str = "AVG";
    /// `Reducer::REDUCE_STDDEV`.
    pub const REDUCE_STDDEV: &str = "STDDEV";
    /// `Reducer::REDUCE_QUANTILE`.
    pub const REDUCE_QUANTILE: &str = "QUANTILE";

    /// `new Reducer($function, $arguments, $alias)`; upstream's defaults
    /// are [`Self::REDUCE_COUNT`], no argument and no alias.
    pub fn reduce(
        function: impl Into<PhpString>,
        arguments: impl IntoIterator<Item: Into<Value>>,
        alias: Option<&str>,
    ) -> Self {
        let arguments = PhpArray::list(arguments.into_iter().map(Into::into));
        let reducer = Self::new()
            .with([function.into().into(), count(&arguments).into()])
            .with(arguments.values().cloned());
        match alias {
            Some(alias) if !alias.is_empty() && alias != "0" => reducer.with_option("AS", [alias]),
            _ => reducer,
        }
    }
}

impl ScorerConfig {
    /// `ScorerConfig::TYPE_BM25`, upstream's default.
    pub const TYPE_BM25: &str = "BM25";
    /// `ScorerConfig::TYPE_TFIDF`.
    pub const TYPE_TFIDF: &str = "TFIDF";
    /// `ScorerConfig::TYPE_DISMAX`.
    pub const TYPE_DISMAX: &str = "DISMAX";
    /// `ScorerConfig::TYPE_DOCSCORE`.
    pub const TYPE_DOCSCORE: &str = "DOCSCORE";

    /// `type($type)`.
    #[must_use]
    pub fn of_type(self, scorer: impl Into<PhpString>) -> Self {
        self.with([scorer.into().into()])
    }

    /// `as($alias)`.
    #[must_use]
    pub fn alias(self, alias: impl Into<PhpString>) -> Self {
        self.with_option("YIELD_SCORE_AS", [alias.into()])
    }
}

/// Adds the values of `list`.
fn append(arguments: &mut PhpArray, list: &PhpArray) {
    push_all(arguments, list.values());
}

/// Adds a name and its value, if there is one.
fn push_option(arguments: &mut PhpArray, name: &str, value: Option<impl Into<Value>>) {
    if let Some(value) = value {
        push(arguments, name);
        push(arguments, value.into());
    }
}

/// Adds the number of `tokens` and the tokens, if there are any.
fn push_counted(arguments: &mut PhpArray, tokens: &PhpArray) {
    if !tokens.is_empty() {
        push(arguments, count(tokens));
        append(arguments, tokens);
    }
}

/// The text search of a [`HybridSearchQuery`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SearchConfig {
    arguments: PhpArray,
    scorer: ScorerConfig,
}

impl SearchConfig {
    /// `new SearchConfig()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `query($query)`.
    #[must_use]
    pub fn query(mut self, query: impl Into<PhpString>) -> Self {
        push(&mut self.arguments, query.into());
        self
    }

    /// `as($alias)`.
    #[must_use]
    pub fn alias(mut self, alias: impl Into<PhpString>) -> Self {
        push_option(&mut self.arguments, "YIELD_SCORE_AS", Some(alias.into()));
        self
    }

    /// `buildScorerConfig($callable)`.
    #[must_use]
    pub fn build_scorer_config(self, build: impl FnOnce(ScorerConfig) -> ScorerConfig) -> Self {
        Self {
            scorer: build(self.scorer),
            ..self
        }
    }

    /// `toArray()`.
    pub fn to_array(&self) -> PhpArray {
        let mut arguments = PhpArray::merge(&[&php_array!["SEARCH"], &self.arguments]);
        let scorer = self.scorer.to_array();
        if !scorer.is_empty() {
            push(&mut arguments, "SCORER");
            append(&mut arguments, &scorer);
        }
        arguments
    }
}

/// The vector search of a [`HybridSearchQuery`].
pub trait VectorSearch: fmt::Debug + Clone + Default + Send + Sync + 'static {
    /// `toArray()`.
    ///
    /// # Errors
    ///
    /// A `ValueError` without a vector.
    fn to_array(&self) -> Result<PhpArray, Exception>;
}

/// How the scores of both searches become one (`BaseCombine`).
pub trait Combine: fmt::Debug + Clone + Default + Send + Sync + 'static {
    /// `toArray()`.
    fn to_array(&self) -> PhpArray;
}

/// `BaseVectorSearchConfig::POLICY_ADHOC`.
pub const POLICY_ADHOC: &str = "ADHOC";
/// `BaseVectorSearchConfig::POLICY_BATCHES`.
pub const POLICY_BATCHES: &str = "BATCHES";
/// `BaseVectorSearchConfig::POLICY_ACORN`.
pub const POLICY_ACORN: &str = "ACORN";

/// What both vector searches have (`BaseVectorSearchConfig`).
#[derive(Debug, Clone, Default, PartialEq)]
struct Vector {
    tokens: PhpArray,
    filter: PhpArray,
    alias: PhpArray,
}

impl Vector {
    /// The arguments of a search by `method` with these options.
    fn to_array(
        &self,
        method: &str,
        has_method: bool,
        tokens: &PhpArray,
    ) -> Result<PhpArray, Exception> {
        if self.tokens.is_empty() {
            return Err(Exception::new(
                ExceptionClass::ValueError,
                "Vector configuration not specified.",
            ));
        }
        let mut arguments = PhpArray::merge(&[&php_array!["VSIM"], &self.tokens]);
        if has_method {
            push(&mut arguments, method);
        }
        push_counted(&mut arguments, tokens);
        append(&mut arguments, &self.filter);
        append(&mut arguments, &self.alias);
        Ok(arguments)
    }
}

/// The methods of `BaseVectorSearchConfig`.
macro_rules! vector_methods {
    () => {
        /// The search without an option.
        pub fn new() -> Self {
            Self::default()
        }

        /// `vector($field, $value)`: the field, and the name of the
        /// parameter with the vector.
        #[must_use]
        pub fn vector(mut self, field: impl Into<PhpString>, value: impl Into<PhpString>) -> Self {
            push(&mut self.base.tokens, field.into());
            push(&mut self.base.tokens, value.into());
            self
        }

        /// `filter($expression)`.
        #[must_use]
        pub fn filter(mut self, expression: impl Into<PhpString>) -> Self {
            push_option(&mut self.base.filter, "FILTER", Some(expression.into()));
            self
        }

        /// `as($alias)`.
        #[must_use]
        pub fn alias(mut self, alias: impl Into<PhpString>) -> Self {
            push_option(&mut self.base.alias, "YIELD_SCORE_AS", Some(alias.into()));
            self
        }
    };
}

/// The nearest vectors (`KNNVectorSearchConfig`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KnnVectorSearchConfig {
    base: Vector,
    k: Option<i64>,
    ef: Option<i64>,
}

impl KnnVectorSearchConfig {
    vector_methods!();

    /// `k($k)`: how many vectors.
    #[must_use]
    pub fn k(self, k: i64) -> Self {
        Self { k: Some(k), ..self }
    }

    /// `ef($ef)`.
    #[must_use]
    pub fn ef(self, ef: i64) -> Self {
        Self {
            ef: Some(ef),
            ..self
        }
    }
}

impl VectorSearch for KnnVectorSearchConfig {
    fn to_array(&self) -> Result<PhpArray, Exception> {
        let mut tokens = PhpArray::new();
        push_option(&mut tokens, "K", self.k);
        push_option(&mut tokens, "EF_RUNTIME", self.ef);
        let has_method = [self.k, self.ef].iter().flatten().any(|&value| value != 0);
        self.base.to_array("KNN", has_method, &tokens)
    }
}

/// The vectors up to a distance (`RangeVectorSearchConfig`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RangeVectorSearchConfig {
    base: Vector,
    radius: Option<i64>,
    epsilon: Option<f64>,
}

impl RangeVectorSearchConfig {
    vector_methods!();

    /// `radius($radius)`.
    #[must_use]
    pub fn radius(self, radius: i64) -> Self {
        Self {
            radius: Some(radius),
            ..self
        }
    }

    /// `epsilon($epsilon)`.
    #[must_use]
    pub fn epsilon(self, epsilon: f64) -> Self {
        Self {
            epsilon: Some(epsilon),
            ..self
        }
    }
}

impl VectorSearch for RangeVectorSearchConfig {
    fn to_array(&self) -> Result<PhpArray, Exception> {
        let mut tokens = PhpArray::new();
        push_option(&mut tokens, "RADIUS", self.radius);
        push_option(&mut tokens, "EPSILON", self.epsilon);
        let has_method = self.radius.is_some_and(|radius| radius != 0)
            || self.epsilon.is_some_and(|epsilon| epsilon != 0.0);
        self.base.to_array("RANGE", has_method, &tokens)
    }
}

/// The arguments of `COMBINE` by `method`.
fn combined(method: &str, mut tokens: PhpArray, alias: &PhpArray) -> PhpArray {
    append(&mut tokens, alias);
    let mut arguments = php_array!["COMBINE", method];
    push_counted(&mut arguments, &tokens);
    arguments
}

/// Reciprocal rank fusion (`RRFCombineConfig`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RrfCombineConfig {
    alias: PhpArray,
    window: Option<i64>,
    constant: Option<i64>,
}

impl RrfCombineConfig {
    /// `new RRFCombineConfig()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `as($alias)`.
    #[must_use]
    pub fn alias(mut self, alias: impl Into<PhpString>) -> Self {
        push_option(&mut self.alias, "YIELD_SCORE_AS", Some(alias.into()));
        self
    }

    /// `window($window)`.
    #[must_use]
    pub fn window(self, window: i64) -> Self {
        Self {
            window: Some(window),
            ..self
        }
    }

    /// `rrfConstant($constant)`.
    #[must_use]
    pub fn rrf_constant(self, constant: i64) -> Self {
        Self {
            constant: Some(constant),
            ..self
        }
    }
}

impl Combine for RrfCombineConfig {
    fn to_array(&self) -> PhpArray {
        let mut tokens = PhpArray::new();
        push_option(&mut tokens, "WINDOW", self.window);
        push_option(&mut tokens, "CONSTANT", self.constant);
        combined("RRF", tokens, &self.alias)
    }
}

/// The sum of both scores with a weight each (`LinearCombineConfig`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LinearCombineConfig {
    alias: PhpArray,
    alpha: Option<f64>,
    beta: Option<f64>,
}

impl LinearCombineConfig {
    /// `new LinearCombineConfig()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `as($alias)`.
    #[must_use]
    pub fn alias(mut self, alias: impl Into<PhpString>) -> Self {
        push_option(&mut self.alias, "YIELD_SCORE_AS", Some(alias.into()));
        self
    }

    /// `alpha($alpha)`.
    #[must_use]
    pub fn alpha(self, alpha: f64) -> Self {
        Self {
            alpha: Some(alpha),
            ..self
        }
    }

    /// `beta($beta)`.
    #[must_use]
    pub fn beta(self, beta: f64) -> Self {
        Self {
            beta: Some(beta),
            ..self
        }
    }
}

impl Combine for LinearCombineConfig {
    fn to_array(&self) -> PhpArray {
        let mut tokens = PhpArray::new();
        push_option(&mut tokens, "ALPHA", self.alpha);
        push_option(&mut tokens, "BETA", self.beta);
        combined("LINEAR", tokens, &self.alias)
    }
}

/// The query of `FT.HYBRID`. The types `V` and `C` are upstream's
/// `$vectorSearchMethod` and `$combineMethod`.
#[derive(Debug, Clone, PartialEq)]
#[expect(clippy::struct_excessive_bools, reason = "the fields of the PHP class")]
pub struct HybridSearchQuery<V = KnnVectorSearchConfig, C = RrfCombineConfig> {
    search: SearchConfig,
    vector: V,
    combine: C,
    load: PhpArray,
    group_by: PhpArray,
    apply: PhpArray,
    sort_by: PhpArray,
    filter: Option<PhpString>,
    limit: PhpArray,
    params: PhpArray,
    explain_score: bool,
    timeout: bool,
    cursor: PhpArray,
}

impl HybridSearchQuery {
    /// `HybridSearchQuery::SORT_ASC`.
    pub const SORT_ASC: &str = "ASC";
    /// `HybridSearchQuery::SORT_DESC`.
    pub const SORT_DESC: &str = "DESC";

    /// `new HybridSearchQuery()`.
    pub fn new() -> Self {
        Self::with_methods()
    }
}

impl<V: VectorSearch, C: Combine> Default for HybridSearchQuery<V, C> {
    fn default() -> Self {
        Self::with_methods()
    }
}

impl<V: VectorSearch, C: Combine> HybridSearchQuery<V, C> {
    /// `new HybridSearchQuery($vectorSearchMethod, $combineMethod)`.
    pub fn with_methods() -> Self {
        Self {
            search: SearchConfig::new(),
            vector: V::default(),
            combine: C::default(),
            load: PhpArray::new(),
            group_by: PhpArray::new(),
            apply: PhpArray::new(),
            sort_by: PhpArray::new(),
            filter: None,
            limit: PhpArray::new(),
            params: PhpArray::new(),
            explain_score: false,
            timeout: false,
            cursor: PhpArray::new(),
        }
    }

    /// `buildSearchConfig($callable)`.
    #[must_use]
    pub fn build_search_config(self, build: impl FnOnce(SearchConfig) -> SearchConfig) -> Self {
        Self {
            search: build(self.search),
            ..self
        }
    }

    /// `buildVectorSearchConfig($callable)`.
    #[must_use]
    pub fn build_vector_search_config(self, build: impl FnOnce(V) -> V) -> Self {
        Self {
            vector: build(self.vector),
            ..self
        }
    }

    /// `buildCombineConfig($callable)`.
    #[must_use]
    pub fn build_combine_config(self, build: impl FnOnce(C) -> C) -> Self {
        Self {
            combine: build(self.combine),
            ..self
        }
    }

    /// `load($fields)`.
    #[must_use]
    pub fn load(mut self, fields: impl IntoIterator<Item: Into<Value>>) -> Self {
        push(&mut self.load, "LOAD");
        let fields = PhpArray::list(fields.into_iter().map(Into::into));
        push(&mut self.load, count(&fields));
        append(&mut self.load, &fields);
        self
    }

    /// `groupBy($fields, $reducers)`.
    #[must_use]
    pub fn group_by(
        mut self,
        fields: impl IntoIterator<Item: Into<Value>>,
        reducers: impl IntoIterator<Item = Reducer>,
    ) -> Self {
        push(&mut self.group_by, "GROUPBY");
        let fields = PhpArray::list(fields.into_iter().map(Into::into));
        push(&mut self.group_by, count(&fields));
        append(&mut self.group_by, &fields);
        for reducer in reducers {
            push(&mut self.group_by, "REDUCE");
            append(&mut self.group_by, &reducer.to_array());
        }
        self
    }

    /// `apply($expressionFieldDict)`: the name of each field, and its
    /// expression.
    #[must_use]
    pub fn apply(mut self, expressions: &PhpArray) -> Self {
        for (field, function) in expressions {
            push(&mut self.apply, "APPLY");
            push(&mut self.apply, function.clone());
            push(&mut self.apply, "AS");
            push(&mut self.apply, field.to_value());
        }
        self
    }

    /// `sortBy($fields)`: the name of each field, and its direction.
    ///
    /// # Errors
    ///
    /// A `ValueError` for another direction than `ASC` and `DESC`.
    pub fn sort_by(mut self, fields: &PhpArray) -> Result<Self, Exception> {
        let mut tokens = PhpArray::new();
        for (field, direction) in fields {
            if !matches!(
                functions::strtoupper(direction)?.as_bytes(),
                b"ASC" | b"DESC"
            ) {
                return Err(Exception::new(
                    ExceptionClass::ValueError,
                    "Sort direction must be one of \"ASC\" or \"DESC\".",
                ));
            }
            push(&mut tokens, field.to_value());
            push(&mut tokens, direction.clone());
        }
        push(&mut self.sort_by, "SORTBY");
        push(&mut self.sort_by, count(&tokens));
        append(&mut self.sort_by, &tokens);
        Ok(self)
    }

    /// `filter($expression)`.
    #[must_use]
    pub fn filter(self, expression: impl Into<PhpString>) -> Self {
        Self {
            filter: Some(expression.into()),
            ..self
        }
    }

    /// `limit($offset, $num)`.
    #[must_use]
    pub fn limit(mut self, offset: i64, num: i64) -> Self {
        append(&mut self.limit, &php_array!["LIMIT", offset, num]);
        self
    }

    /// `params($params)`: the name of each parameter, and its value.
    #[must_use]
    pub fn params(mut self, params: &PhpArray) -> Self {
        let params = dictionary_to_array(params);
        push(&mut self.params, "PARAMS");
        push(&mut self.params, count(&params));
        append(&mut self.params, &params);
        self
    }

    /// `explainScore()`.
    #[must_use]
    pub fn explain_score(self) -> Self {
        Self {
            explain_score: true,
            ..self
        }
    }

    /// `timeout()`.
    #[must_use]
    pub fn timeout(self) -> Self {
        Self {
            timeout: true,
            ..self
        }
    }

    /// `withCursor($readSize, $idleTime)`.
    #[must_use]
    pub fn with_cursor(mut self, read_size: Option<i64>, idle_time: Option<i64>) -> Self {
        push(&mut self.cursor, "WITHCURSOR");
        for (name, value) in [("COUNT", read_size), ("MAXIDLE", idle_time)] {
            push_option(&mut self.cursor, name, value.filter(|&value| value != 0));
        }
        self
    }

    /// `toArray()`.
    ///
    /// # Errors
    ///
    /// The `ValueError` of a query without a vector.
    pub fn to_array(&self) -> Result<PhpArray, Exception> {
        let mut arguments = PhpArray::merge(&[&self.search.to_array(), &self.vector.to_array()?]);
        // Only a configuration with an option is sent.
        let combine = self.combine.to_array();
        if combine.len() > 2 {
            append(&mut arguments, &combine);
        }
        for part in [&self.load, &self.group_by, &self.apply, &self.sort_by] {
            append(&mut arguments, part);
        }
        let filter = self.filter.clone().map(Value::String);
        push_option(&mut arguments, "FILTER", filter.filter(Value::is_truthy));
        append(&mut arguments, &self.limit);
        append(&mut arguments, &self.params);
        if self.explain_score {
            push(&mut arguments, "EXPLAINSCORE");
        }
        if self.timeout {
            push(&mut arguments, "TIMEOUT");
        }
        append(&mut arguments, &self.cursor);
        Ok(arguments)
    }
}

impl<V: VectorSearch, C: Combine> PhpObject for HybridSearchQuery<V, C> {
    fn class(&self) -> &'static str {
        "Predis\\Command\\Argument\\Search\\HybridSearch\\HybridSearchQuery"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn instance_of(&self, class: &str) -> bool {
        class.eq_ignore_ascii_case(ARRAYABLE)
    }

    fn methods(&self) -> Vec<String> {
        vec!["toArray".to_owned()]
    }

    fn call_method(&self, name: &str, _arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        name.eq_ignore_ascii_case("toArray")
            .then(|| self.to_array().map(Value::Array).map_err(Into::into))
    }
}
