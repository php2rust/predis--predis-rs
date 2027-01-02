//! Port of the argument builders of the `TimeSeries` commands (`TS.*`).
//!
//! Upstream: predis/predis src/Command/Argument/TimeSeries/AddArguments.php src/Command/Argument/TimeSeries/AlterArguments.php src/Command/Argument/TimeSeries/CommonArguments.php src/Command/Argument/TimeSeries/CreateArguments.php src/Command/Argument/TimeSeries/DecrByArguments.php src/Command/Argument/TimeSeries/GetArguments.php src/Command/Argument/TimeSeries/IncrByArguments.php src/Command/Argument/TimeSeries/InfoArguments.php src/Command/Argument/TimeSeries/MGetArguments.php src/Command/Argument/TimeSeries/MRangeArguments.php src/Command/Argument/TimeSeries/NRangeArguments.php src/Command/Argument/TimeSeries/RangeArguments.php src/Command/Argument/TimeSeries/ReadArguments.php

use php2rs_compatibility_tools::value::{PhpString, Value};

use super::builder::{Arguments, Kind, kinds};
use crate::command::traits::unexpected;
use crate::exception::{Exception, ExceptionClass};

/// `CommonArguments::POLICY_BLOCK`.
pub const POLICY_BLOCK: &str = "BLOCK";
/// `CommonArguments::POLICY_FIRST`.
pub const POLICY_FIRST: &str = "FIRST";
/// `CommonArguments::POLICY_LAST`.
pub const POLICY_LAST: &str = "LAST";
/// `CommonArguments::POLICY_MIN`.
pub const POLICY_MIN: &str = "MIN";
/// `CommonArguments::POLICY_MAX`.
pub const POLICY_MAX: &str = "MAX";
/// `CommonArguments::POLICY_SUM`.
pub const POLICY_SUM: &str = "SUM";
/// `CommonArguments::ENCODING_UNCOMPRESSED`.
pub const ENCODING_UNCOMPRESSED: &str = "UNCOMPRESSED";
/// `CommonArguments::ENCODING_COMPRESSED`.
pub const ENCODING_COMPRESSED: &str = "COMPRESSED";

/// `RangeArguments::AGG_SUM`.
pub const AGG_SUM: &str = "sum";
/// `RangeArguments::AGG_MIN`.
pub const AGG_MIN: &str = "min";
/// `RangeArguments::AGG_MAX`.
pub const AGG_MAX: &str = "max";
/// `RangeArguments::AGG_COUNT`.
pub const AGG_COUNT: &str = "count";
/// `RangeArguments::AGG_COUNT_NAN`.
pub const AGG_COUNT_NAN: &str = "countNan";
/// `RangeArguments::AGG_COUNT_ALL`.
pub const AGG_COUNT_ALL: &str = "countAll";

/// The kinds whose class is `CommonArguments` or extends it.
pub trait CommonKind: Kind {}

/// The kinds whose class is `IncrByArguments` or extends it.
pub trait IncrByKind: CommonKind {}

/// The kinds whose class is `RangeArguments` or extends it.
pub trait RangeKind: CommonKind {}

kinds! { "Predis\\Command\\Argument\\TimeSeries\\":
    /// The marker of [`AddArguments`].
    Add = "AddArguments" ["CommonArguments"]: CommonKind;
    /// The marker of [`AlterArguments`].
    Alter = "AlterArguments" ["CommonArguments"]: CommonKind;
    /// The marker of [`CommonArguments`].
    Common = "CommonArguments": CommonKind;
    /// The marker of [`CreateArguments`].
    Create = "CreateArguments" ["CommonArguments"]: CommonKind;
    /// The marker of [`DecrByArguments`].
    DecrBy = "DecrByArguments" ["IncrByArguments", "CommonArguments"]: CommonKind, IncrByKind;
    /// The marker of [`GetArguments`].
    Get = "GetArguments" ["CommonArguments"]: CommonKind;
    /// The marker of [`IncrByArguments`].
    IncrBy = "IncrByArguments" ["CommonArguments"]: CommonKind, IncrByKind;
    /// The marker of [`InfoArguments`].
    Info = "InfoArguments";
    /// The marker of [`MGetArguments`].
    MGet = "MGetArguments" ["CommonArguments"]: CommonKind;
    /// The marker of [`MRangeArguments`].
    MRange = "MRangeArguments" ["RangeArguments", "CommonArguments"]: CommonKind, RangeKind;
    /// The marker of [`NRangeArguments`].
    NRange = "NRangeArguments" ["RangeArguments", "CommonArguments"]: CommonKind, RangeKind;
    /// The marker of [`RangeArguments`].
    Range = "RangeArguments" ["CommonArguments"]: CommonKind, RangeKind;
    /// The marker of [`ReadArguments`].
    Read = "ReadArguments";
}

/// The options of `TS.ADD`.
pub type AddArguments = Arguments<Add>;
/// The options of `TS.ALTER`.
pub type AlterArguments = Arguments<Alter>;
/// The options that several commands share.
pub type CommonArguments = Arguments<Common>;
/// The options of `TS.CREATE`.
pub type CreateArguments = Arguments<Create>;
/// The options of `TS.DECRBY`.
pub type DecrByArguments = Arguments<DecrBy>;
/// The options of `TS.GET`.
pub type GetArguments = Arguments<Get>;
/// The options of `TS.INCRBY`.
pub type IncrByArguments = Arguments<IncrBy>;
/// The options of `TS.INFO`.
pub type InfoArguments = Arguments<Info>;
/// The options of `TS.MGET`.
pub type MGetArguments = Arguments<MGet>;
/// The options of `TS.MRANGE` and `TS.MREVRANGE`.
pub type MRangeArguments = Arguments<MRange>;
/// The options of `TS.NRANGE` and `TS.NREVRANGE`.
pub type NRangeArguments = Arguments<NRange>;
/// The options of `TS.RANGE` and `TS.REVRANGE`.
pub type RangeArguments = Arguments<Range>;
/// The options of `TS.READ`.
pub type ReadArguments = Arguments<Read>;

impl<K: CommonKind> Arguments<K> {
    /// `retentionMsecs($retentionPeriod)`.
    #[must_use]
    pub fn retention_msecs(self, retention_period: i64) -> Self {
        self.with_option("RETENTION", [retention_period])
    }

    /// `ignore($maxTimeDiff, $maxValDiff)`.
    ///
    /// # Errors
    ///
    /// An `UnexpectedValueException` for a negative value.
    pub fn ignore(self, max_time_diff: i64, max_val_diff: f64) -> Result<Self, Exception> {
        if max_time_diff < 0 || max_val_diff < 0.0 {
            return Err(Exception::new(
                ExceptionClass::UnexpectedValue,
                "Ignore does not accept negative values",
            ));
        }
        Ok(self.with_option(
            "IGNORE",
            [Value::from(max_time_diff), Value::from(max_val_diff)],
        ))
    }

    /// `chunkSize($size)`.
    #[must_use]
    pub fn chunk_size(self, size: i64) -> Self {
        self.with_option("CHUNK_SIZE", [size])
    }

    /// `duplicatePolicy($policy)`; upstream's default is
    /// [`POLICY_BLOCK`].
    #[must_use]
    pub fn duplicate_policy(self, policy: impl Into<PhpString>) -> Self {
        self.with_option("DUPLICATE_POLICY", [policy.into()])
    }

    /// `labels(...$labelValuePair)`: labels and values in turn.
    #[must_use]
    pub fn labels(self, labels_and_values: impl IntoIterator<Item: Into<Value>>) -> Self {
        self.with_option("LABELS", labels_and_values)
    }

    /// `encoding($encoding)`; upstream's default is
    /// [`ENCODING_COMPRESSED`].
    #[must_use]
    pub fn encoding(self, encoding: impl Into<PhpString>) -> Self {
        self.with_option("ENCODING", [encoding.into()])
    }

    /// `latest()`.
    #[must_use]
    pub fn latest(self) -> Self {
        self.with(["LATEST".into()])
    }

    /// `withLabels()`.
    #[must_use]
    pub fn with_labels(self) -> Self {
        self.with(["WITHLABELS".into()])
    }

    /// `selectedLabels(...$labels)`.
    #[must_use]
    pub fn selected_labels(self, labels: impl IntoIterator<Item: Into<Value>>) -> Self {
        self.with_option("SELECTED_LABELS", labels)
    }
}

impl AddArguments {
    /// `onDuplicate($policy)`; upstream's default is [`POLICY_BLOCK`].
    #[must_use]
    pub fn on_duplicate(self, policy: impl Into<PhpString>) -> Self {
        self.with_option("ON_DUPLICATE", [policy.into()])
    }
}

impl<K: IncrByKind> Arguments<K> {
    /// `timestamp($timeStamp)`.
    #[must_use]
    pub fn timestamp(self, timestamp: impl Into<Value>) -> Self {
        self.with_option("TIMESTAMP", [timestamp])
    }

    /// `uncompressed()`.
    #[must_use]
    pub fn uncompressed(self) -> Self {
        self.with(["UNCOMPRESSED".into()])
    }
}

impl InfoArguments {
    /// `debug()`.
    #[must_use]
    pub fn debug(self) -> Self {
        self.with(["DEBUG".into()])
    }
}

impl MRangeArguments {
    /// `filter(...$filterExpressions)`.
    #[must_use]
    pub fn filter(self, expressions: impl IntoIterator<Item: Into<Value>>) -> Self {
        self.with_option("FILTER", expressions)
    }

    /// `groupBy($label, $reducer)`.
    ///
    /// # Errors
    ///
    /// An `UnexpectedValueException` with several aggregators or after
    /// [`Self::exclude_empty`].
    pub fn group_by(
        self,
        label: impl Into<PhpString>,
        reducer: impl Into<PhpString>,
    ) -> Result<Self, Exception> {
        let arguments = self.to_array();
        let mut values = arguments.values();
        let is_aggregation = |value: &&Value| **value == Value::from("AGGREGATION");
        if let Some(Value::String(names)) = values.find(is_aggregation).and_then(|_| values.next())
            && names.as_bytes().contains(&b',')
        {
            return Err(unexpected(
                "GROUPBY cannot be combined with multiple aggregators.",
            ));
        }
        if self.has("EXCLUDEEMPTY") {
            return Err(unexpected("GROUPBY cannot be combined with EXCLUDEEMPTY."));
        }
        Ok(self
            .with_option("GROUPBY", [label.into()])
            .with_option("REDUCE", [reducer.into()]))
    }

    /// `aggregation($aggregator, $bucketDuration, $align,
    /// $bucketTimestamp, $empty)`, as [`RangeArguments`] has it.
    ///
    /// # Errors
    ///
    /// An `UnexpectedValueException` for several aggregators after
    /// [`Self::group_by`].
    pub fn aggregation(
        self,
        aggregator: impl Into<Aggregators>,
        bucket_duration: i64,
        align: i64,
        bucket_timestamp: i64,
        empty: bool,
    ) -> Result<Self, Exception> {
        let aggregators = aggregator.into();
        if aggregators.0.len() > 1 && self.has("GROUPBY") {
            return Err(unexpected(
                "Multiple aggregators cannot be combined with GROUPBY.",
            ));
        }
        let names = [aggregators.joined()];
        Ok(self.aggregated(names, bucket_duration, align, bucket_timestamp, empty))
    }

    /// `excludeEmpty()`: leaves out the series without a sample.
    ///
    /// # Errors
    ///
    /// An `UnexpectedValueException` after [`Self::group_by`].
    pub fn exclude_empty(self) -> Result<Self, Exception> {
        if self.has("GROUPBY") {
            return Err(unexpected("EXCLUDEEMPTY cannot be combined with GROUPBY."));
        }
        if self.has("EXCLUDEEMPTY") {
            return Ok(self);
        }
        Ok(self.with(["EXCLUDEEMPTY".into()]))
    }
}

impl<K: RangeKind> Arguments<K> {
    /// `filterByTs(...$ts)`.
    #[must_use]
    pub fn filter_by_ts(self, timestamps: impl IntoIterator<Item = i64>) -> Self {
        self.with_option("FILTER_BY_TS", timestamps)
    }

    /// `filterByValue($min, $max)`.
    #[must_use]
    pub fn filter_by_value(self, min: i64, max: i64) -> Self {
        self.with_option("FILTER_BY_VALUE", [min, max])
    }

    /// `count($count)`.
    #[must_use]
    pub fn count(self, count: i64) -> Self {
        self.with_option("COUNT", [count])
    }
}

impl<K: Kind> Arguments<K> {
    /// The options of an aggregation, the names of its aggregators as
    /// `names`.
    fn aggregated(
        self,
        names: impl IntoIterator<Item = Value>,
        bucket_duration: i64,
        align: i64,
        bucket_timestamp: i64,
        empty: bool,
    ) -> Self {
        let mut range = self;
        if align > 0 {
            range = range.with_option("ALIGN", [align]);
        }
        range = range
            .with_option("AGGREGATION", names)
            .with([bucket_duration.into()]);
        if bucket_timestamp > 0 {
            range = range.with_option("BUCKETTIMESTAMP", [bucket_timestamp]);
        }
        if empty {
            range = range.with(["EMPTY".into()]);
        }
        range
    }

    /// Whether an option was added.
    fn has(&self, name: &str) -> bool {
        self.to_array()
            .values()
            .any(|value| *value == Value::from(name))
    }
}

/// The names of the aggregators of a range: a name, names with a comma
/// between them, or a list of names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aggregators(Vec<PhpString>);

impl Aggregators {
    fn joined(&self) -> Value {
        let names: Vec<&[u8]> = self.0.iter().map(PhpString::as_bytes).collect();
        Value::String(PhpString::from(names.join(&b',')))
    }
}

impl From<&[u8]> for Aggregators {
    fn from(names: &[u8]) -> Self {
        Self(names.split(|&c| c == b',').map(PhpString::from).collect())
    }
}

impl From<&str> for Aggregators {
    fn from(names: &str) -> Self {
        Self::from(names.as_bytes())
    }
}

impl From<PhpString> for Aggregators {
    fn from(names: PhpString) -> Self {
        Self::from(names.as_bytes())
    }
}

impl<T: Into<PhpString>> From<Vec<T>> for Aggregators {
    fn from(names: Vec<T>) -> Self {
        Self(names.into_iter().map(Into::into).collect())
    }
}

impl<T: Into<PhpString>, const N: usize> From<[T; N]> for Aggregators {
    fn from(names: [T; N]) -> Self {
        Self(names.into_iter().map(Into::into).collect())
    }
}

impl RangeArguments {
    /// `aggregation($aggregator, $bucketDuration, $align,
    /// $bucketTimestamp, $empty)`: 0, 0 and `false` are upstream's
    /// defaults.
    #[must_use]
    pub fn aggregation(
        self,
        aggregator: impl Into<Aggregators>,
        bucket_duration: i64,
        align: i64,
        bucket_timestamp: i64,
        empty: bool,
    ) -> Self {
        let names = [aggregator.into().joined()];
        self.aggregated(names, bucket_duration, align, bucket_timestamp, empty)
    }
}

impl NRangeArguments {
    /// `aggregation($aggregator, $bucketDuration, $align,
    /// $bucketTimestamp, $empty)`, each aggregator an argument of its
    /// own.
    #[must_use]
    pub fn aggregation(
        self,
        aggregator: impl Into<Aggregators>,
        bucket_duration: i64,
        align: i64,
        bucket_timestamp: i64,
        empty: bool,
    ) -> Self {
        let names = aggregator.into().0.into_iter().map(Value::String);
        self.aggregated(names, bucket_duration, align, bucket_timestamp, empty)
    }
}

impl ReadArguments {
    /// `block($milliseconds, $minCount)`.
    #[must_use]
    pub fn block(self, milliseconds: i64, min_count: i64) -> Self {
        self.with_option("BLOCK", [milliseconds, min_count])
    }

    /// `maxCount($maxCount)`.
    #[must_use]
    pub fn max_count(self, max_count: i64) -> Self {
        self.with_option("MAX_COUNT", [max_count])
    }
}
