//! Port of Predis\Configuration: the options of a client.
//!
//! An option is read when it is needed first: its value is checked and made
//! into an object then (a [`KeyPrefixProcessor`] of a string `prefix`), and
//! a callable is called then. [`option`] has what each option accepts.
//!
//! Upstream: predis/predis src/Configuration/Options.php src/Configuration/OptionsInterface.php

pub mod option;

use std::any::Any;
use std::collections::BTreeMap;
use std::fmt;
use std::sync::{self, OnceLock};

use php2rs_compatibility_tools::value::{PhpArray, Value};

use self::option::{Aggregate, AggregateInitializer, SharedAggregateCallable};
use crate::cluster::SharedHashGenerator;
use crate::command::{Definition, factory as command};
use crate::connection::{Initializer, SharedFactory};
use crate::exception::{Exception, ExceptionClass};
use crate::himport::SharedHimportOptions;
use crate::observability::SharedOTelConfig;
use crate::processor::{KeyPrefixProcessor, SharedProcessor};

/// A callable option value: it is given the options, once, and its result
/// is the option's value.
#[expect(
    clippy::disallowed_types,
    reason = "a copy of the options has the same callables, as PHP closures are shared"
)]
pub type Callable = sync::Arc<dyn Fn(&Options) -> Result<OptionValue, Exception> + Send + Sync>;

/// A value of an option: what PHP has as a value, an object or a closure.
#[derive(Clone)]
pub enum OptionValue {
    /// A string, a number, an array, ...
    Value(Value),
    /// A callable that makes the value.
    Callable(Callable),
    /// A callable that makes an aggregate connection, for the options
    /// `aggregate`, `cluster` and `replication`.
    AggregateCallable(SharedAggregateCallable),
    /// What those options are made into.
    AggregateInitializer(AggregateInitializer),
    /// A factory, for `connections`.
    Connections(SharedFactory),
    /// The array of schemes and initializers for `connections`.
    Schemes(Vec<(String, Initializer)>),
    /// A factory, for `commands`.
    Commands(command::SharedFactory),
    /// The array of command ids and classes for `commands`; `None` takes a
    /// command away.
    Definitions(Vec<(String, Option<Definition>)>),
    /// A processor, for `prefix`.
    Processor(SharedProcessor),
    /// A hash generator, for `crc16`.
    HashGenerator(SharedHashGenerator),
    /// The fieldsets that `HIMPORT` prepares, for `himport`.
    Himport(SharedHimportOptions),
    /// The configuration of the metrics, for `otel_config`.
    OTelConfig(SharedOTelConfig),
}

impl From<Value> for OptionValue {
    fn from(value: Value) -> Self {
        Self::Value(value)
    }
}

impl From<bool> for OptionValue {
    fn from(value: bool) -> Self {
        Self::Value(value.into())
    }
}

impl From<&str> for OptionValue {
    fn from(value: &str) -> Self {
        Self::Value(value.into())
    }
}

impl From<PhpArray> for OptionValue {
    fn from(value: PhpArray) -> Self {
        Self::Value(value.into())
    }
}

impl fmt::Debug for OptionValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Value(value) => value.fmt(f),
            Self::Processor(processor) => processor.fmt(f),
            Self::Connections(factory) => factory.fmt(f),
            Self::Commands(factory) => factory.fmt(f),
            other => f.write_str(other.type_name()),
        }
    }
}

impl OptionValue {
    /// `get_class($value)` of an object, `gettype($value)` of another
    /// value.
    fn type_name(&self) -> &str {
        match self {
            Self::Value(value) => match value {
                Value::Null => "NULL",
                Value::Bool(_) => "boolean",
                Value::Int(_) => "integer",
                Value::Float(_) => "double",
                Value::String(_) => "string",
                Value::Array(_) => "array",
                Value::Object(object) => object.class(),
                Value::Resource(_) => "resource",
            },
            Self::Callable(_) | Self::AggregateCallable(_) | Self::AggregateInitializer(_) => {
                "Closure"
            }
            Self::Connections(_) => "Predis\\Connection\\FactoryInterface",
            Self::Commands(_) => "Predis\\Command\\FactoryInterface",
            Self::Schemes(_) | Self::Definitions(_) => "array",
            Self::Processor(_) => "Predis\\Command\\Processor\\ProcessorInterface",
            Self::HashGenerator(_) => "Predis\\Cluster\\Hash\\HashGeneratorInterface",
            Self::Himport(_) => "Predis\\Himport\\HimportOptions",
            Self::OTelConfig(_) => "Predis\\Observability\\OTelConfig",
        }
    }

    const fn is_null(&self) -> bool {
        matches!(self, Self::Value(Value::Null))
    }
}

const NULL: OptionValue = OptionValue::Value(Value::Null);

/// One option.
#[derive(Debug, Clone, Default)]
struct Entry {
    /// What the caller gave.
    input: Option<OptionValue>,
    /// What it was made into, or the default.
    value: OnceLock<OptionValue>,
}

/// The options of a client and its clones.
#[expect(
    clippy::disallowed_types,
    reason = "the clones of a client have one options object, as in PHP"
)]
pub type SharedOptions = sync::Arc<Options>;

/// `Predis\Configuration\Options`. A clone has the objects that were made
/// already, and makes the others itself.
#[derive(Debug, Clone)]
pub struct Options {
    entries: BTreeMap<String, Entry>,
}

impl Default for Options {
    fn default() -> Self {
        let handled = option::NAMES.iter();
        Self {
            entries: handled
                .map(|name| ((*name).to_owned(), Entry::default()))
                .collect(),
        }
    }
}

impl Options {
    /// `new Options($options)`, with options that are PHP values; others
    /// are given with [`Self::with`].
    pub fn new(input: &PhpArray) -> Self {
        let options = input.iter().map(|(name, value)| {
            let name = String::from_utf8_lossy(&name.bytes()).into_owned();
            (name, value.clone())
        });
        options.fold(Self::default(), |options, (name, value)| {
            options.with(&name, value)
        })
    }

    /// These options with one more, or with another value for one.
    #[must_use]
    pub fn with(mut self, name: &str, value: impl Into<OptionValue>) -> Self {
        let entry = Entry {
            input: Some(value.into()),
            value: OnceLock::new(),
        };
        self.entries.insert(name.to_owned(), entry);
        self
    }

    /// `$options->$option = $value`: a value that is not checked.
    pub fn set(&mut self, name: &str, value: impl Into<OptionValue>) {
        let value = value.into();
        let entry = Entry {
            input: None,
            value: OnceLock::from(value),
        };
        self.entries.insert(name.to_owned(), entry);
    }

    /// A copy with `exceptions` set (what symfony/cache does by binding a
    /// closure to a clone of the options).
    #[must_use]
    pub fn with_exceptions(&self, exceptions: bool) -> Self {
        self.clone().with("exceptions", exceptions)
    }

    /// `defined($option)`: whether the option was given, or its default was
    /// read.
    pub fn defined(&self, name: &str) -> bool {
        self.entries
            .get(name)
            .is_some_and(|entry| entry.input.is_some() || entry.value.get().is_some())
    }

    /// `isset($options->$option)`.
    ///
    /// # Errors
    ///
    /// As [`Self::get`].
    pub fn isset(&self, name: &str) -> Result<bool, Exception> {
        Ok(self.defined(name) && !self.get(name)?.is_null())
    }

    /// `getDefault($option)`: `null` for an option that Predis does not
    /// know.
    ///
    /// # Errors
    ///
    /// Those of the options that the default needs, such as `parameters`.
    pub fn default_of(&self, name: &str) -> Result<OptionValue, Exception> {
        option::default_of(name, self)
    }

    /// `$options->$option`: `null` for an option that was not given and has
    /// no default.
    ///
    /// # Errors
    ///
    /// The `InvalidArgumentException` of a value that the option does not
    /// accept, or what a callable throws.
    pub fn get(&self, name: &str) -> Result<&OptionValue, Exception> {
        let Some(entry) = self.entries.get(name) else {
            return Ok(&NULL);
        };
        if let Some(value) = entry.value.get() {
            return Ok(value);
        }
        let value = match &entry.input {
            Some(input) => option::filter(name, self, input.clone())?,
            None => self.default_of(name)?,
        };
        Ok(entry.value.get_or_init(|| value))
    }

    /// `$options->prefix`: what adds the prefix to the keys of a command.
    ///
    /// # Errors
    ///
    /// As [`Self::get`].
    pub fn processor(&self) -> Result<Option<&SharedProcessor>, Exception> {
        Ok(match self.get("prefix")? {
            OptionValue::Processor(processor) => Some(processor),
            _ => None,
        })
    }

    /// `$options->prefix` when it is a [`KeyPrefixProcessor`], as a string
    /// makes one.
    pub fn prefix(&self) -> Option<&KeyPrefixProcessor> {
        let processor = self.processor().ok().flatten()?;
        let processor: &dyn Any = &**processor;
        processor.downcast_ref()
    }

    /// `$options->exceptions`: whether an error reply is thrown.
    pub fn exceptions(&self) -> bool {
        matches!(
            self.get("exceptions"),
            Ok(OptionValue::Value(Value::Bool(true)))
        )
    }

    /// `$options->parameters`: the default connection parameters.
    pub fn parameters(&self) -> PhpArray {
        match self.get("parameters") {
            Ok(OptionValue::Value(Value::Array(parameters))) => parameters.clone(),
            _ => PhpArray::new(),
        }
    }

    /// `$options->connections`.
    ///
    /// # Errors
    ///
    /// As [`Self::get`].
    pub fn connections(&self) -> Result<&SharedFactory, Exception> {
        match self.get("connections")? {
            OptionValue::Connections(factory) => Ok(factory),
            other => Err(unexpected("connections", other)),
        }
    }

    /// `$options->commands`.
    ///
    /// # Errors
    ///
    /// As [`Self::get`].
    pub fn commands(&self) -> Result<&command::SharedFactory, Exception> {
        match self.get("commands")? {
            OptionValue::Commands(factory) => Ok(factory),
            other => Err(unexpected("commands", other)),
        }
    }

    /// `$options->crc16`.
    ///
    /// # Errors
    ///
    /// As [`Self::get`].
    pub fn crc16(&self) -> Result<&SharedHashGenerator, Exception> {
        match self.get("crc16")? {
            OptionValue::HashGenerator(generator) => Ok(generator),
            other => Err(unexpected("crc16", other)),
        }
    }

    /// `$options->himport`.
    ///
    /// # Errors
    ///
    /// As [`Self::get`].
    pub fn himport(&self) -> Result<&SharedHimportOptions, Exception> {
        match self.get("himport")? {
            OptionValue::Himport(options) => Ok(options),
            other => Err(unexpected("himport", other)),
        }
    }

    /// `OTelConfig::clientAttributes($options)`: what the metrics of a
    /// client with these options have too.
    ///
    /// # Errors
    ///
    /// As [`Self::get`].
    pub fn metric_attributes(&self) -> Result<PhpArray, Exception> {
        Ok(match self.get("otel_config")? {
            OptionValue::OTelConfig(config) => config.metrics().custom_attributes().clone(),
            _ => PhpArray::new(),
        })
    }

    /// `$options->aggregate`, `$options->cluster`, `$options->replication`:
    /// what makes the connection; `None` for an `aggregate` that was not
    /// given.
    ///
    /// # Errors
    ///
    /// As [`Self::get`].
    pub fn aggregate(&self, option: Aggregate) -> Result<Option<&AggregateInitializer>, Exception> {
        Ok(match self.get(option.name())? {
            OptionValue::AggregateInitializer(initializer) => Some(initializer),
            _ => None,
        })
    }
}

/// An option whose handler gives the object of another one.
fn unexpected(name: &str, value: &OptionValue) -> Exception {
    Exception::new(
        ExceptionClass::Error,
        format!("The option {name} is a {}", value.type_name()),
    )
}
