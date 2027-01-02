//! Port of the argument builders of the Search commands (`FT.*`).
//!
//! Upstream: predis/predis src/Command/Argument/Search/AggregateArguments.php src/Command/Argument/Search/AlterArguments.php src/Command/Argument/Search/CollectArguments.php src/Command/Argument/Search/CommonArguments.php src/Command/Argument/Search/CreateArguments.php src/Command/Argument/Search/CursorArguments.php src/Command/Argument/Search/DropArguments.php src/Command/Argument/Search/ExplainArguments.php src/Command/Argument/Search/ProfileArguments.php src/Command/Argument/Search/SearchArguments.php src/Command/Argument/Search/SpellcheckArguments.php src/Command/Argument/Search/SugAddArguments.php src/Command/Argument/Search/SugGetArguments.php src/Command/Argument/Search/SynUpdateArguments.php

use php2rs_compatibility_tools::value::{PhpArray, PhpString, Value};

use super::builder::{Arguments, Kind, kinds};
use crate::exception::{Exception, ExceptionClass};
use crate::php::count;

/// The kinds whose class is `CommonArguments` or extends it.
pub trait CommonKind: Kind {}

kinds! { "Predis\\Command\\Argument\\Search\\":
    /// The marker of [`AggregateArguments`].
    Aggregate = "AggregateArguments" ["CommonArguments"]: CommonKind;
    /// The marker of [`AlterArguments`].
    Alter = "AlterArguments" ["CommonArguments"]: CommonKind;
    /// The marker of [`CollectArguments`].
    Collect = "CollectArguments";
    /// The marker of [`CommonArguments`].
    Common = "CommonArguments": CommonKind;
    /// The marker of [`CreateArguments`].
    Create = "CreateArguments" ["CommonArguments"]: CommonKind;
    /// The marker of [`CursorArguments`].
    Cursor = "CursorArguments";
    /// The marker of [`DropArguments`].
    Drop = "DropArguments";
    /// The marker of [`ExplainArguments`].
    Explain = "ExplainArguments" ["CommonArguments"]: CommonKind;
    /// The marker of [`ProfileArguments`].
    Profile = "ProfileArguments";
    /// The marker of [`SearchArguments`].
    Search = "SearchArguments" ["CommonArguments"]: CommonKind;
    /// The marker of [`SpellcheckArguments`].
    Spellcheck = "SpellcheckArguments" ["CommonArguments"]: CommonKind;
    /// The marker of [`SugAddArguments`].
    SugAdd = "SugAddArguments" ["CommonArguments"]: CommonKind;
    /// The marker of [`SugGetArguments`].
    SugGet = "SugGetArguments" ["CommonArguments"]: CommonKind;
    /// The marker of [`SynUpdateArguments`].
    SynUpdate = "SynUpdateArguments" ["CommonArguments"]: CommonKind;
}

/// The options of `FT.AGGREGATE`.
pub type AggregateArguments = Arguments<Aggregate>;
/// The options of `FT.ALTER`.
pub type AlterArguments = Arguments<Alter>;
/// The options of the reducer `COLLECT`
/// ([`AggregateArguments::reduce_collect`]).
pub type CollectArguments = Arguments<Collect>;
/// The options that several commands share.
pub type CommonArguments = Arguments<Common>;
/// The options of `FT.CREATE`.
pub type CreateArguments = Arguments<Create>;
/// The options of `FT.CURSOR`.
pub type CursorArguments = Arguments<Cursor>;
/// The options of `FT.DROPINDEX`.
pub type DropArguments = Arguments<Drop>;
/// The options of `FT.EXPLAIN`.
pub type ExplainArguments = Arguments<Explain>;
/// The query of `FT.PROFILE`.
pub type ProfileArguments = Arguments<Profile>;
/// The options of `FT.SEARCH`.
pub type SearchArguments = Arguments<Search>;
/// The options of `FT.SPELLCHECK`.
pub type SpellcheckArguments = Arguments<Spellcheck>;
/// The options of `FT.SUGADD`.
pub type SugAddArguments = Arguments<SugAdd>;
/// The options of `FT.SUGGET`.
pub type SugGetArguments = Arguments<SugGet>;
/// The options of `FT.SYNUPDATE`.
pub type SynUpdateArguments = Arguments<SynUpdate>;

/// The upper-case name of `value`, which must be one of `names`.
fn one_of(names: [&'static str; 2], value: &str, what: &str) -> Result<Value, Exception> {
    names
        .iter()
        .find(|name| name.eq_ignore_ascii_case(value))
        .map(|name| Value::from(*name))
        .ok_or_else(|| {
            Exception::new(
                ExceptionClass::InvalidArgument,
                format!(
                    "Wrong {what} value given. Currently supports: {}",
                    names.join(", ")
                ),
            )
        })
}

impl<K: CommonKind> Arguments<K> {
    /// `language($defaultLanguage)`; upstream's default is `english`.
    #[must_use]
    pub fn language(self, default_language: impl Into<PhpString>) -> Self {
        self.with_option("LANGUAGE", [default_language.into()])
    }

    /// `dialect($dialect)`.
    #[must_use]
    pub fn dialect(self, dialect: impl Into<PhpString>) -> Self {
        self.with_option("DIALECT", [dialect.into()])
    }

    /// `skipInitialScan()`.
    #[must_use]
    pub fn skip_initial_scan(self) -> Self {
        self.with(["SKIPINITIALSCAN".into()])
    }

    /// `payload($payload)`.
    #[must_use]
    pub fn payload(self, payload: impl Into<PhpString>) -> Self {
        self.with_option("PAYLOAD", [payload.into()])
    }

    /// `withScores()`.
    #[must_use]
    pub fn with_scores(self) -> Self {
        self.with(["WITHSCORES".into()])
    }

    /// `withPayloads()`.
    #[must_use]
    pub fn with_payloads(self) -> Self {
        self.with(["WITHPAYLOADS".into()])
    }

    /// `verbatim()`.
    #[must_use]
    pub fn verbatim(self) -> Self {
        self.with(["VERBATIM".into()])
    }

    /// `timeout($timeout)`, in milliseconds.
    #[must_use]
    pub fn timeout(self, timeout: i64) -> Self {
        self.with_option("TIMEOUT", [timeout])
    }

    /// `limit($offset, $num)`.
    #[must_use]
    pub fn limit(self, offset: i64, num: i64) -> Self {
        self.with_option("LIMIT", [offset, num])
    }

    /// `filter($filter)`.
    #[must_use]
    pub fn filter(self, filter: impl Into<PhpString>) -> Self {
        self.with_option("FILTER", [filter.into()])
    }

    /// `params($nameValuesDictionary)`: names and values in turn.
    #[must_use]
    pub fn params(self, names_and_values: impl IntoIterator<Item: Into<Value>>) -> Self {
        self.with_list("PARAMS", names_and_values)
    }
}

impl AggregateArguments {
    /// `load(...$fields)`: `*` for all fields.
    #[must_use]
    pub fn load(self, fields: impl IntoIterator<Item: Into<Value>>) -> Self {
        let fields = PhpArray::list(fields.into_iter().map(Into::into));
        if fields.first().is_some_and(|(_, f)| *f == Value::from("*")) {
            return self.with_option("LOAD", ["*"]);
        }
        self.with_list("LOAD", fields.values().cloned())
    }

    /// `groupBy(...$properties)`.
    #[must_use]
    pub fn group_by(self, properties: impl IntoIterator<Item: Into<Value>>) -> Self {
        self.with_list("GROUPBY", properties)
    }

    /// `reduce($function, ...$argument)`: after an argument, `true` and
    /// a name give it that name (`AS`).
    #[must_use]
    pub fn reduce(
        self,
        function: impl Into<PhpString>,
        arguments: impl IntoIterator<Item: Into<Value>>,
    ) -> Self {
        let mut arguments: Vec<Value> = arguments.into_iter().map(Into::into).collect();
        let mut counter = 0_i64;
        let mut is_name = false;
        for argument in &mut arguments {
            if is_name {
                is_name = false;
            } else if matches!(argument, Value::Bool(true)) {
                *argument = Value::from("AS");
                is_name = true;
            } else {
                counter += 1;
            }
        }
        self.with_option("REDUCE", [function.into()])
            .with([counter.into()])
            .with(arguments)
    }

    /// `reduceCollect($arguments, $alias)`.
    #[must_use]
    pub fn reduce_collect(self, arguments: &CollectArguments, alias: Option<&str>) -> Self {
        let tokens = arguments.to_array();
        let reduced = self
            .with_option("REDUCE", ["COLLECT"])
            .with([Value::from(count(&tokens))])
            .with(tokens.values().cloned());
        match alias {
            Some(alias) => reduced.with_option("AS", [alias]),
            None => reduced,
        }
    }

    /// `sortBy($max, ...$properties)`: 0 for no maximum; a property may
    /// have `ASC` or `DESC` after it.
    #[must_use]
    pub fn sort_by(self, max: i64, properties: impl IntoIterator<Item: Into<Value>>) -> Self {
        let sorted = self.with_list("SORTBY", properties);
        if max == 0 {
            sorted
        } else {
            sorted.with_option("MAX", [max])
        }
    }

    /// `apply($expression, $as)`: `''` for no name.
    #[must_use]
    pub fn apply(self, expression: impl Into<PhpString>, name: impl Into<PhpString>) -> Self {
        let name = name.into();
        let applied = self.with_option("APPLY", [expression.into()]);
        if name.is_empty() {
            applied
        } else {
            applied.with_option("AS", [name])
        }
    }

    /// `withCursor($readSize, $idleTime)`: 0 for the server's default.
    #[must_use]
    pub fn with_cursor(self, read_size: i64, idle_time: i64) -> Self {
        let mut cursor = self.with(["WITHCURSOR".into()]);
        for (name, value) in [("COUNT", read_size), ("MAXIDLE", idle_time)] {
            if value != 0 {
                cursor = cursor.with_option(name, [value]);
            }
        }
        cursor
    }
}

/// The name of a field, with one `@` in front.
fn at_prefixed(name: &PhpString) -> Value {
    if name.as_bytes().starts_with(b"@") {
        return Value::String(name.clone());
    }
    Value::String(PhpString::from([b"@", name.as_bytes()].concat()))
}

impl CollectArguments {
    /// `CollectArguments::SORT_ASC`.
    pub const SORT_ASC: &str = "ASC";
    /// `CollectArguments::SORT_DESC`.
    pub const SORT_DESC: &str = "DESC";

    /// `allFields()`.
    #[must_use]
    pub fn all_fields(self) -> Self {
        self.with_option("FIELDS", ["*"])
    }

    /// `fields(...$fields)`.
    #[must_use]
    pub fn fields(self, fields: impl IntoIterator<Item: Into<PhpString>>) -> Self {
        let fields = fields.into_iter().map(|field| at_prefixed(&field.into()));
        self.with_list("FIELDS", fields)
    }

    /// `distinct()`.
    #[must_use]
    pub fn distinct(self) -> Self {
        self.with(["DISTINCT".into()])
    }

    /// `sortBy($sortByFields)`: each field with its direction.
    #[must_use]
    pub fn sort_by<F: Into<PhpString>, D: Into<Value>>(
        self,
        fields: impl IntoIterator<Item = (F, D)>,
    ) -> Self {
        let tokens = fields
            .into_iter()
            .flat_map(|(field, direction)| [at_prefixed(&field.into()), direction.into()]);
        self.with_list("SORTBY", tokens)
    }

    /// `limit($offset, $count)`.
    #[must_use]
    pub fn limit(self, offset: i64, count: i64) -> Self {
        self.with_option("LIMIT", [offset, count])
    }
}

impl CreateArguments {
    /// `on($modifier)`: `HASH` (upstream's default) or `JSON`.
    ///
    /// # Errors
    ///
    /// An `InvalidArgumentException` for another data type.
    pub fn on(self, modifier: &str) -> Result<Self, Exception> {
        let modifier = one_of(["HASH", "JSON"], modifier, "modifier")?;
        Ok(self.with_option("ON", [modifier]))
    }

    /// `prefix($prefixes)`.
    #[must_use]
    pub fn prefix(self, prefixes: impl IntoIterator<Item: Into<Value>>) -> Self {
        self.with_list("PREFIX", prefixes)
    }

    /// `languageField($languageAttribute)`.
    #[must_use]
    pub fn language_field(self, attribute: impl Into<PhpString>) -> Self {
        self.with_option("LANGUAGE_FIELD", [attribute.into()])
    }

    /// `score($defaultScore)`; upstream's default is 1.0.
    #[must_use]
    pub fn score(self, default_score: f64) -> Self {
        self.with_option("SCORE", [default_score])
    }

    /// `scoreField($scoreAttribute)`.
    #[must_use]
    pub fn score_field(self, attribute: impl Into<PhpString>) -> Self {
        self.with_option("SCORE_FIELD", [attribute.into()])
    }

    /// `maxTextFields()`.
    #[must_use]
    pub fn max_text_fields(self) -> Self {
        self.with(["MAXTEXTFIELDS".into()])
    }

    /// `noOffsets()`.
    #[must_use]
    pub fn no_offsets(self) -> Self {
        self.with(["NOOFFSETS".into()])
    }

    /// `temporary($seconds)`.
    #[must_use]
    pub fn temporary(self, seconds: i64) -> Self {
        self.with_option("TEMPORARY", [seconds])
    }

    /// `noHl()`.
    #[must_use]
    pub fn no_hl(self) -> Self {
        self.with(["NOHL".into()])
    }

    /// `noFields()`.
    #[must_use]
    pub fn no_fields(self) -> Self {
        self.with(["NOFIELDS".into()])
    }

    /// `noFreqs()`.
    #[must_use]
    pub fn no_freqs(self) -> Self {
        self.with(["NOFREQS".into()])
    }

    /// `stopWords($stopWords)`.
    #[must_use]
    pub fn stop_words(self, stop_words: impl IntoIterator<Item: Into<Value>>) -> Self {
        self.with_list("STOPWORDS", stop_words)
    }
}

impl CursorArguments {
    /// `count($readSize)`.
    #[must_use]
    pub fn count(self, read_size: i64) -> Self {
        self.with_option("COUNT", [read_size])
    }
}

impl DropArguments {
    /// `dd()`: deletes the documents too.
    #[must_use]
    pub fn dd(self) -> Self {
        self.with(["DD".into()])
    }
}

impl ProfileArguments {
    /// `search()`.
    #[must_use]
    pub fn search(self) -> Self {
        self.with(["SEARCH".into()])
    }

    /// `aggregate()`.
    #[must_use]
    pub fn aggregate(self) -> Self {
        self.with(["AGGREGATE".into()])
    }

    /// `limited()`.
    #[must_use]
    pub fn limited(self) -> Self {
        self.with(["LIMITED".into()])
    }

    /// `query($query)`.
    #[must_use]
    pub fn query(self, query: impl Into<PhpString>) -> Self {
        self.with_option("QUERY", [query.into()])
    }
}

impl SearchArguments {
    /// `noContent()`.
    #[must_use]
    pub fn no_content(self) -> Self {
        self.with(["NOCONTENT".into()])
    }

    /// `withSortKeys()`.
    #[must_use]
    pub fn with_sort_keys(self) -> Self {
        self.with(["WITHSORTKEYS".into()])
    }

    /// `searchFilter(...$filter)`: for each, a field, its minimum and its
    /// maximum.
    #[must_use]
    pub fn search_filter(
        self,
        filters: impl IntoIterator<Item: IntoIterator<Item: Into<Value>>>,
    ) -> Self {
        filters.into_iter().fold(self, |arguments, filter| {
            arguments.with_option("FILTER", filter)
        })
    }

    /// `geoFilter(...$filter)`: for each, a field, a longitude, a
    /// latitude, a radius and its unit.
    #[must_use]
    pub fn geo_filter(
        self,
        filters: impl IntoIterator<Item: IntoIterator<Item: Into<Value>>>,
    ) -> Self {
        filters.into_iter().fold(self, |arguments, filter| {
            arguments.with_option("GEOFILTER", filter)
        })
    }

    /// `inKeys($keys)`.
    #[must_use]
    pub fn in_keys(self, keys: impl IntoIterator<Item: Into<Value>>) -> Self {
        self.with_list("INKEYS", keys)
    }

    /// `inFields($fields)`.
    #[must_use]
    pub fn in_fields(self, fields: impl IntoIterator<Item: Into<Value>>) -> Self {
        self.with_list("INFIELDS", fields)
    }

    /// `addReturn($count, ...$identifier)`: after an identifier, `true`
    /// and a name give it that name (`AS`).
    #[must_use]
    pub fn add_return(self, count: i64, identifiers: impl IntoIterator<Item: Into<Value>>) -> Self {
        let identifiers = identifiers.into_iter().map(|identifier| {
            let identifier = identifier.into();
            if matches!(identifier, Value::Bool(true)) {
                Value::from("AS")
            } else {
                identifier
            }
        });
        self.with_option("RETURN", [count]).with(identifiers)
    }

    /// `FIELDS count field ...`, when there are fields.
    fn with_fields(self, fields: impl IntoIterator<Item: Into<Value>>) -> Self {
        let fields: Vec<Value> = fields.into_iter().map(Into::into).collect();
        if fields.is_empty() {
            self
        } else {
            self.with_list("FIELDS", fields)
        }
    }

    /// `summarize($fields, $frags, $len, $separator)`: no fields, 0 and
    /// `''` for the server's defaults.
    #[must_use]
    pub fn summarize(
        self,
        fields: impl IntoIterator<Item: Into<Value>>,
        frags: i64,
        len: i64,
        separator: impl Into<PhpString>,
    ) -> Self {
        let separator = separator.into();
        let mut summary = self.with(["SUMMARIZE".into()]).with_fields(fields);
        for (name, value) in [("FRAGS", frags), ("LEN", len)] {
            if value != 0 {
                summary = summary.with_option(name, [value]);
            }
        }
        if separator.is_empty() {
            summary
        } else {
            summary.with_option("SEPARATOR", [separator])
        }
    }

    /// `highlight($fields, $openTag, $closeTag)`: the tags are sent when
    /// both are given.
    #[must_use]
    pub fn highlight(
        self,
        fields: impl IntoIterator<Item: Into<Value>>,
        open_tag: impl Into<PhpString>,
        close_tag: impl Into<PhpString>,
    ) -> Self {
        let tags = [open_tag.into(), close_tag.into()];
        let highlight = self.with(["HIGHLIGHT".into()]).with_fields(fields);
        if tags.iter().any(PhpString::is_empty) {
            highlight
        } else {
            highlight.with_option("TAGS", tags)
        }
    }

    /// `slop($slop)`.
    #[must_use]
    pub fn slop(self, slop: i64) -> Self {
        self.with_option("SLOP", [slop])
    }

    /// `inOrder()`.
    #[must_use]
    pub fn in_order(self) -> Self {
        self.with(["INORDER".into()])
    }

    /// `expander($expander)`.
    #[must_use]
    pub fn expander(self, expander: impl Into<PhpString>) -> Self {
        self.with_option("EXPANDER", [expander.into()])
    }

    /// `scorer($scorer)`.
    #[must_use]
    pub fn scorer(self, scorer: impl Into<PhpString>) -> Self {
        self.with_option("SCORER", [scorer.into()])
    }

    /// `explainScore()`.
    #[must_use]
    pub fn explain_score(self) -> Self {
        self.with(["EXPLAINSCORE".into()])
    }

    /// `sortBy($sortAttribute, $orderBy)`: `asc` (upstream's default) or
    /// `desc`.
    ///
    /// # Errors
    ///
    /// An `InvalidArgumentException` for another order.
    pub fn sort_by(
        self,
        attribute: impl Into<PhpString>,
        order_by: &str,
    ) -> Result<Self, Exception> {
        let order_by = one_of(["ASC", "DESC"], order_by, "order direction")?;
        Ok(self
            .with_option("SORTBY", [attribute.into()])
            .with([order_by]))
    }
}

impl SpellcheckArguments {
    /// `distance($distance)`.
    #[must_use]
    pub fn distance(self, distance: i64) -> Self {
        self.with_option("DISTANCE", [distance])
    }

    /// `terms($dictionary, $modifier, ...$terms)`: `INCLUDE` (upstream's
    /// default) or `EXCLUDE`.
    ///
    /// # Errors
    ///
    /// An `InvalidArgumentException` for another modifier.
    pub fn terms(
        self,
        dictionary: impl Into<PhpString>,
        modifier: &str,
        terms: impl IntoIterator<Item: Into<Value>>,
    ) -> Result<Self, Exception> {
        let modifier = one_of(["INCLUDE", "EXCLUDE"], modifier, "modifier")?;
        Ok(self
            .with_option("TERMS", [modifier, dictionary.into().into()])
            .with(terms.into_iter().map(Into::into)))
    }
}

impl SugAddArguments {
    /// `incr()`.
    #[must_use]
    pub fn incr(self) -> Self {
        self.with(["INCR".into()])
    }
}

impl SugGetArguments {
    /// `fuzzy()`.
    #[must_use]
    pub fn fuzzy(self) -> Self {
        self.with(["FUZZY".into()])
    }

    /// `max($num)`.
    #[must_use]
    pub fn max(self, num: i64) -> Self {
        self.with_option("MAX", [num])
    }
}
