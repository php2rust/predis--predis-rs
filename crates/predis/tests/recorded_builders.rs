//! The argument builders and fields by their PHP names, for the recorded
//! tests: `new $class(...)` and `$builder->$method(...)`, with PHP's
//! default for an argument that a call leaves out.
//!
//! Upstream: none

use std::collections::VecDeque;

use php2rs_compatibility_tools::value::{PhpArray, PhpObject, PhpString, Value, ops};
use php2rs_predis_predis::Exception;
use php2rs_predis_predis::argument::builder::{Arguments, Kind};
use php2rs_predis_predis::argument::schema_fields::{
    GeoField, GeoShapeField, NumericField, Sortable, TagField, TextField, VectorField,
};
use php2rs_predis_predis::argument::{search, stream, time_series};

/// The arguments of a call.
pub struct Given<'a>(pub &'a [Value]);

impl Given<'_> {
    fn int(&self, index: usize, default: i64) -> i64 {
        self.0.get(index).map_or(default, ops::to_int)
    }

    fn float(&self, index: usize, default: f64) -> f64 {
        self.0.get(index).map_or(default, ops::to_float)
    }

    fn flag(&self, index: usize) -> bool {
        self.0.get(index).is_some_and(Value::is_truthy)
    }

    fn string(&self, index: usize, default: &str) -> PhpString {
        self.0.get(index).map_or_else(
            || PhpString::from(default),
            |value| value.to_php_string().unwrap(),
        )
    }

    fn text(&self, index: usize, default: &str) -> String {
        self.string(index, default).to_string_lossy().into_owned()
    }

    /// An array.
    fn list(&self, index: usize) -> Vec<Value> {
        self.0.get(index).map_or_else(Vec::new, |value| {
            value.as_array().unwrap().values().cloned().collect()
        })
    }

    /// `...$arguments`.
    fn rest(&self, index: usize) -> Vec<Value> {
        self.0[index..].to_vec()
    }
}

/// `$builder->$method(...$given)`.
trait Methods: Sized {
    fn apply(self, method: &str, given: &Given) -> Result<Self, Exception>;
}

/// A builder of any class.
pub trait Builder {
    /// `$builder->$method(...$given)`; a builder that throws is as it was.
    fn call(&mut self, method: &str, given: &Given) -> Result<(), Exception>;
    /// `toArray()`.
    fn to_array(&self) -> PhpArray;
    /// The PHP object.
    fn object(&self) -> Value;
}

impl<K: Kind> Builder for Arguments<K>
where
    Self: Methods,
{
    fn call(&mut self, method: &str, given: &Given) -> Result<(), Exception> {
        *self = self.clone().apply(method, given)?;
        Ok(())
    }

    fn to_array(&self) -> PhpArray {
        Self::to_array(self)
    }

    fn object(&self) -> Value {
        Value::new_object(self.clone())
    }
}

/// `new $class()`, the class without `Predis\Command\Argument\`; `None`
/// for a class that is no builder.
pub fn builder(class: &str) -> Option<Box<dyn Builder>> {
    Some(match class {
        "Search\\AggregateArguments" => Box::new(search::AggregateArguments::new()),
        "Search\\AlterArguments" => Box::new(search::AlterArguments::new()),
        "Search\\CollectArguments" => Box::new(search::CollectArguments::new()),
        "Search\\CommonArguments" => Box::new(search::CommonArguments::new()),
        "Search\\CreateArguments" => Box::new(search::CreateArguments::new()),
        "Search\\CursorArguments" => Box::new(search::CursorArguments::new()),
        "Search\\DropArguments" => Box::new(search::DropArguments::new()),
        "Search\\ExplainArguments" => Box::new(search::ExplainArguments::new()),
        "Search\\ProfileArguments" => Box::new(search::ProfileArguments::new()),
        "Search\\SearchArguments" => Box::new(search::SearchArguments::new()),
        "Search\\SpellcheckArguments" => Box::new(search::SpellcheckArguments::new()),
        "Search\\SugAddArguments" => Box::new(search::SugAddArguments::new()),
        "Search\\SugGetArguments" => Box::new(search::SugGetArguments::new()),
        "Search\\SynUpdateArguments" => Box::new(search::SynUpdateArguments::new()),
        "TimeSeries\\AddArguments" => Box::new(time_series::AddArguments::new()),
        "TimeSeries\\AlterArguments" => Box::new(time_series::AlterArguments::new()),
        "TimeSeries\\CommonArguments" => Box::new(time_series::CommonArguments::new()),
        "TimeSeries\\CreateArguments" => Box::new(time_series::CreateArguments::new()),
        "TimeSeries\\DecrByArguments" => Box::new(time_series::DecrByArguments::new()),
        "TimeSeries\\GetArguments" => Box::new(time_series::GetArguments::new()),
        "TimeSeries\\IncrByArguments" => Box::new(time_series::IncrByArguments::new()),
        "TimeSeries\\InfoArguments" => Box::new(time_series::InfoArguments::new()),
        "TimeSeries\\MGetArguments" => Box::new(time_series::MGetArguments::new()),
        "TimeSeries\\MRangeArguments" => Box::new(time_series::MRangeArguments::new()),
        "TimeSeries\\NRangeArguments" => Box::new(time_series::NRangeArguments::new()),
        "TimeSeries\\ReadArguments" => Box::new(time_series::ReadArguments::new()),
        "Stream\\XInfoStreamOptions" => Box::new(stream::XInfoStreamOptions::new()),
        "TimeSeries\\RangeArguments" => Box::new(time_series::RangeArguments::new()),
        _ => return None,
    })
}

#[track_caller]
fn unknown(method: &str) -> ! {
    panic!("an unknown method {method}")
}

/// The `COLLECT` options whose `toArray()` gives `tokens`.
fn collected(tokens: &Value) -> search::CollectArguments {
    let tokens = tokens.as_array().unwrap();
    let mut tokens = tokens.values().cloned().collect::<VecDeque<_>>();
    let mut options = search::CollectArguments::new();
    while let Some(option) = tokens.pop_front() {
        let text = |value: Value| value.to_php_string().unwrap();
        let mut list = |count: &Value| -> Vec<Value> {
            let count = usize::try_from(ops::to_int(count)).unwrap();
            tokens.drain(..count).collect()
        };
        options = match text(option).to_string_lossy().as_ref() {
            "DISTINCT" => options.distinct(),
            "FIELDS" => {
                let count = list(&Value::from(1)).remove(0);
                if text(count.clone()).as_bytes() == b"*" {
                    options.all_fields()
                } else {
                    options.fields(list(&count).into_iter().map(text))
                }
            }
            "SORTBY" => {
                let count = list(&Value::from(1)).remove(0);
                let fields = list(&count);
                options.sort_by(
                    fields
                        .chunks(2)
                        .map(|pair| (text(pair[0].clone()), pair[1].clone())),
                )
            }
            "LIMIT" => {
                let limit = list(&Value::from(2));
                options.limit(ops::to_int(&limit[0]), ops::to_int(&limit[1]))
            }
            other => panic!("an unknown option {other}"),
        };
    }
    options
}

/// The methods of Search's `CommonArguments`.
fn search_common<K: search::CommonKind>(
    builder: Arguments<K>,
    method: &str,
    given: &Given,
) -> Arguments<K> {
    match method {
        "language" => builder.language(given.string(0, "english")),
        "dialect" => builder.dialect(given.string(0, "")),
        "skipInitialScan" => builder.skip_initial_scan(),
        "payload" => builder.payload(given.string(0, "")),
        "withScores" => builder.with_scores(),
        "withPayloads" => builder.with_payloads(),
        "verbatim" => builder.verbatim(),
        "timeout" => builder.timeout(given.int(0, 0)),
        "limit" => builder.limit(given.int(0, 0), given.int(1, 0)),
        "filter" => builder.filter(given.string(0, "")),
        "params" => builder.params(given.list(0)),
        _ => unknown(method),
    }
}

/// The builders without a method of their own.
macro_rules! common_only {
    ($common:ident: $($builder:ty),+ $(,)?) => {$(
        impl Methods for $builder {
            fn apply(self, method: &str, given: &Given) -> Result<Self, Exception> {
                common_only!(@$common self, method, given)
            }
        }
    )+};
    (@search $builder:expr, $method:expr, $given:expr) => {
        Ok(search_common($builder, $method, $given))
    };
    (@time_series $builder:expr, $method:expr, $given:expr) => {
        time_series_common($builder, $method, $given)
    };
}

common_only!(search: search::AlterArguments, search::CommonArguments, search::ExplainArguments, search::SynUpdateArguments);
common_only!(time_series: time_series::AlterArguments, time_series::CommonArguments, time_series::CreateArguments, time_series::GetArguments, time_series::MGetArguments);

impl Methods for search::AggregateArguments {
    fn apply(self, method: &str, given: &Given) -> Result<Self, Exception> {
        Ok(match method {
            "load" => self.load(given.rest(0)),
            "groupBy" => self.group_by(given.rest(0)),
            "reduce" => self.reduce(given.string(0, ""), given.rest(1)),
            "reduceCollect" => {
                let tokens = given.0[0].as_object().unwrap().call_method("toArray", &[]);
                let tokens = tokens.unwrap().unwrap();
                let alias = given.0.get(1).filter(|alias| !alias.is_null());
                let alias = alias.map(|alias| alias.to_php_string().unwrap());
                let alias = alias.as_ref().map(PhpString::to_string_lossy);
                self.reduce_collect(&collected(&tokens), alias.as_deref())
            }
            "sortBy" => self.sort_by(given.int(0, 0), given.rest(1)),
            "apply" => self.apply(given.string(0, ""), given.string(1, "")),
            "withCursor" => self.with_cursor(given.int(0, 0), given.int(1, 0)),
            _ => search_common(self, method, given),
        })
    }
}

impl Methods for search::CollectArguments {
    fn apply(self, method: &str, given: &Given) -> Result<Self, Exception> {
        Ok(match method {
            "allFields" => self.all_fields(),
            "fields" => self.fields(given.0.iter().map(|field| field.to_php_string().unwrap())),
            "distinct" => self.distinct(),
            "sortBy" => {
                let fields = given.0[0].as_array().unwrap();
                self.sort_by(fields.iter().map(|(field, direction)| {
                    (field.to_value().to_php_string().unwrap(), direction.clone())
                }))
            }
            "limit" => self.limit(given.int(0, 0), given.int(1, 0)),
            _ => unknown(method),
        })
    }
}

impl Methods for stream::XInfoStreamOptions {
    fn apply(self, method: &str, given: &Given) -> Result<Self, Exception> {
        Ok(match method {
            "full" => self.full(given.0.first().filter(|n| !n.is_null()).map(ops::to_int)),
            _ => unknown(method),
        })
    }
}

impl Methods for search::CreateArguments {
    fn apply(self, method: &str, given: &Given) -> Result<Self, Exception> {
        Ok(match method {
            "on" => self.on(&given.text(0, "HASH"))?,
            "prefix" => self.prefix(given.list(0)),
            "languageField" => self.language_field(given.string(0, "")),
            "score" => self.score(given.float(0, 1.0)),
            "scoreField" => self.score_field(given.string(0, "")),
            "maxTextFields" => self.max_text_fields(),
            "noOffsets" => self.no_offsets(),
            "temporary" => self.temporary(given.int(0, 0)),
            "noHl" => self.no_hl(),
            "noFields" => self.no_fields(),
            "noFreqs" => self.no_freqs(),
            "stopWords" => self.stop_words(given.list(0)),
            _ => search_common(self, method, given),
        })
    }
}

impl Methods for search::CursorArguments {
    fn apply(self, method: &str, given: &Given) -> Result<Self, Exception> {
        Ok(match method {
            "count" => self.count(given.int(0, 0)),
            _ => unknown(method),
        })
    }
}

impl Methods for search::DropArguments {
    fn apply(self, method: &str, _given: &Given) -> Result<Self, Exception> {
        Ok(match method {
            "dd" => self.dd(),
            _ => unknown(method),
        })
    }
}

impl Methods for search::ProfileArguments {
    fn apply(self, method: &str, given: &Given) -> Result<Self, Exception> {
        Ok(match method {
            "search" => self.search(),
            "aggregate" => self.aggregate(),
            "limited" => self.limited(),
            "query" => self.query(given.string(0, "")),
            _ => unknown(method),
        })
    }
}

impl Methods for search::SearchArguments {
    fn apply(self, method: &str, given: &Given) -> Result<Self, Exception> {
        let filters = || (0..given.0.len()).map(|index| given.list(index));
        Ok(match method {
            "noContent" => self.no_content(),
            "withSortKeys" => self.with_sort_keys(),
            "searchFilter" => self.search_filter(filters()),
            "geoFilter" => self.geo_filter(filters()),
            "inKeys" => self.in_keys(given.list(0)),
            "inFields" => self.in_fields(given.list(0)),
            "addReturn" => self.add_return(given.int(0, 0), given.rest(1)),
            "summarize" => self.summarize(
                given.list(0),
                given.int(1, 0),
                given.int(2, 0),
                given.string(3, ""),
            ),
            "highlight" => self.highlight(given.list(0), given.string(1, ""), given.string(2, "")),
            "slop" => self.slop(given.int(0, 0)),
            "inOrder" => self.in_order(),
            "expander" => self.expander(given.string(0, "")),
            "scorer" => self.scorer(given.string(0, "")),
            "explainScore" => self.explain_score(),
            "sortBy" => self.sort_by(given.string(0, ""), &given.text(1, "asc"))?,
            _ => search_common(self, method, given),
        })
    }
}

impl Methods for search::SpellcheckArguments {
    fn apply(self, method: &str, given: &Given) -> Result<Self, Exception> {
        Ok(match method {
            "distance" => self.distance(given.int(0, 0)),
            "terms" => {
                let terms = given.0.get(2..).unwrap_or_default().to_vec();
                self.terms(given.string(0, ""), &given.text(1, "INCLUDE"), terms)?
            }
            _ => search_common(self, method, given),
        })
    }
}

impl Methods for search::SugAddArguments {
    fn apply(self, method: &str, given: &Given) -> Result<Self, Exception> {
        Ok(match method {
            "incr" => self.incr(),
            _ => search_common(self, method, given),
        })
    }
}

impl Methods for search::SugGetArguments {
    fn apply(self, method: &str, given: &Given) -> Result<Self, Exception> {
        Ok(match method {
            "fuzzy" => self.fuzzy(),
            "max" => self.max(given.int(0, 0)),
            _ => search_common(self, method, given),
        })
    }
}

/// The methods of the time series' `CommonArguments`.
fn time_series_common<K: time_series::CommonKind>(
    builder: Arguments<K>,
    method: &str,
    given: &Given,
) -> Result<Arguments<K>, Exception> {
    Ok(match method {
        "retentionMsecs" => builder.retention_msecs(given.int(0, 0)),
        "ignore" => builder.ignore(given.int(0, 0), given.float(1, 0.0))?,
        "chunkSize" => builder.chunk_size(given.int(0, 0)),
        "duplicatePolicy" => builder.duplicate_policy(given.string(0, time_series::POLICY_BLOCK)),
        "labels" => builder.labels(given.rest(0)),
        "encoding" => builder.encoding(given.string(0, time_series::ENCODING_COMPRESSED)),
        "latest" => builder.latest(),
        "withLabels" => builder.with_labels(),
        "selectedLabels" => builder.selected_labels(given.rest(0)),
        _ => unknown(method),
    })
}

/// The methods of `IncrByArguments`.
fn incr_by<K: time_series::IncrByKind>(
    builder: Arguments<K>,
    method: &str,
    given: &Given,
) -> Result<Arguments<K>, Exception> {
    match method {
        "timestamp" => Ok(builder.timestamp(given.0[0].clone())),
        "uncompressed" => Ok(builder.uncompressed()),
        _ => time_series_common(builder, method, given),
    }
}

/// The methods of `RangeArguments`.
fn range<K: time_series::RangeKind>(
    builder: Arguments<K>,
    method: &str,
    given: &Given,
) -> Result<Arguments<K>, Exception> {
    Ok(match method {
        "filterByTs" => builder.filter_by_ts(given.0.iter().map(ops::to_int)),
        "filterByValue" => builder.filter_by_value(given.int(0, 0), given.int(1, 0)),
        "count" => builder.count(given.int(0, 0)),
        _ => return time_series_common(builder, method, given),
    })
}

/// `aggregation()`, whose result is not the same for each class.
macro_rules! aggregation {
    ($builder:expr, $given:expr) => {
        $builder.aggregation(
            match &$given.0[0] {
                Value::Array(names) => time_series::Aggregators::from(
                    names
                        .values()
                        .map(|name| name.to_php_string().unwrap())
                        .collect::<Vec<_>>(),
                ),
                names => time_series::Aggregators::from(names.to_php_string().unwrap()),
            },
            $given.int(1, 0),
            $given.int(2, 0),
            $given.int(3, 0),
            $given.flag(4),
        )
    };
}

impl Methods for time_series::AddArguments {
    fn apply(self, method: &str, given: &Given) -> Result<Self, Exception> {
        match method {
            "onDuplicate" => Ok(self.on_duplicate(given.string(0, time_series::POLICY_BLOCK))),
            _ => time_series_common(self, method, given),
        }
    }
}

impl Methods for time_series::DecrByArguments {
    fn apply(self, method: &str, given: &Given) -> Result<Self, Exception> {
        incr_by(self, method, given)
    }
}

impl Methods for time_series::IncrByArguments {
    fn apply(self, method: &str, given: &Given) -> Result<Self, Exception> {
        incr_by(self, method, given)
    }
}

impl Methods for time_series::InfoArguments {
    fn apply(self, method: &str, _given: &Given) -> Result<Self, Exception> {
        Ok(match method {
            "debug" => self.debug(),
            _ => unknown(method),
        })
    }
}

impl Methods for time_series::MRangeArguments {
    fn apply(self, method: &str, given: &Given) -> Result<Self, Exception> {
        match method {
            "filter" => Ok(self.filter(given.rest(0))),
            "groupBy" => self.group_by(given.string(0, ""), given.string(1, "")),
            "excludeEmpty" => self.exclude_empty(),
            "aggregation" => aggregation!(self, given),
            _ => range(self, method, given),
        }
    }
}

impl Methods for time_series::RangeArguments {
    fn apply(self, method: &str, given: &Given) -> Result<Self, Exception> {
        match method {
            "aggregation" => Ok(aggregation!(self, given)),
            _ => range(self, method, given),
        }
    }
}

impl Methods for time_series::NRangeArguments {
    fn apply(self, method: &str, given: &Given) -> Result<Self, Exception> {
        match method {
            "aggregation" => Ok(aggregation!(self, given)),
            _ => range(self, method, given),
        }
    }
}

impl Methods for time_series::ReadArguments {
    fn apply(self, method: &str, given: &Given) -> Result<Self, Exception> {
        Ok(match method {
            "block" => self.block(given.int(0, 0), given.int(1, 0)),
            "maxCount" => self.max_count(given.int(0, 0)),
            _ => unknown(method),
        })
    }
}

/// `$sortable`: `false`, `true` or `'UNF'`.
fn sortable(given: &Given, index: usize) -> Sortable {
    match given.0.get(index) {
        None | Some(Value::Bool(false)) => Sortable::No,
        Some(Value::Bool(true)) => Sortable::Yes,
        Some(value) if value.identical(&Value::from("UNF")) => Sortable::Unf,
        Some(value) => panic!("an unknown $sortable {value:?}"),
    }
}

/// The field with each option whose argument is true.
macro_rules! with_flags {
    ($field:expr, $given:expr, $($index:literal => $method:ident),+) => {{
        let mut field = $field;
        $(if $given.flag($index) {
            field = field.$method();
        })+
        field
    }};
}

/// `new $class(...$given)` of a field and its `toArray()`; `None` for a
/// class that is no field.
pub fn field(class: &str, given: &Given) -> Option<(Value, PhpArray)> {
    fn built<T: PhpObject + 'static>(field: T, array: PhpArray) -> (Value, PhpArray) {
        (Value::new_object(field), array)
    }
    let name = class.strip_prefix("Search\\SchemaFields\\")?;
    let identifier = given.string(0, "");
    if name == "VectorField" {
        let field = VectorField::new(identifier, given.string(1, ""), given.list(2))
            .alias(given.string(3, ""));
        let array = field.to_array();
        return Some(built(field, array));
    }
    let alias = given.string(1, "");
    let sortable = sortable(given, 2);
    Some(match name {
        "GeoField" => {
            let field = GeoField::new(identifier).alias(alias).sortable(sortable);
            let field = with_flags!(field, given, 3 => no_index, 4 => allows_missing);
            let array = field.to_array();
            built(field, array)
        }
        "GeoShapeField" => {
            let field = GeoShapeField::new(identifier)
                .alias(alias)
                .sortable(sortable);
            let mut field = with_flags!(field, given, 3 => no_index);
            if given.0.get(4).is_some_and(|value| !value.is_null()) {
                field = field.coord_system(given.string(4, ""));
            }
            let array = field.to_array();
            built(field, array)
        }
        "NumericField" => {
            let field = NumericField::new(identifier)
                .alias(alias)
                .sortable(sortable);
            let field = with_flags!(field, given, 3 => no_index, 4 => allows_missing);
            let array = field.to_array();
            built(field, array)
        }
        "TagField" => {
            let field = TagField::new(identifier)
                .alias(alias)
                .sortable(sortable)
                .separator(given.string(4, ","));
            let field = with_flags!(
                field, given,
                3 => no_index, 5 => case_sensitive, 6 => allows_empty, 7 => allows_missing
            );
            let array = field.to_array();
            built(field, array)
        }
        "TextField" => {
            let field = TextField::new(identifier)
                .alias(alias)
                .sortable(sortable)
                .phonetic(given.string(5, ""))
                .weight(given.int(6, 1));
            let field = with_flags!(
                field, given,
                3 => no_index, 4 => no_stem, 7 => with_suffix_trie, 8 => allows_empty,
                9 => allows_missing
            );
            let array = field.to_array();
            built(field, array)
        }
        other => panic!("no Rust class for {other}"),
    })
}
