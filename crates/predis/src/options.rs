//! Port of Predis\Configuration\Options.
//!
//! The options this port reads: `prefix` (a [`KeyPrefixProcessor`]), `exceptions` (whether error
//! replies throw), `parameters` (default connection parameters), and
//! `cluster`, `replication`, `service` and `aggregate` as given.
//!
//! Upstream: predis/predis src/Configuration/Options.php src/Configuration/OptionsInterface.php src/Configuration/OptionInterface.php src/Configuration/Option/Prefix.php src/Configuration/Option/Exceptions.php src/Configuration/Option/Connections.php

use php_value::{Key, PhpArray, Value};

use crate::processor::KeyPrefixProcessor;

/// `Predis\Configuration\Options`.
#[derive(Debug, Clone)]
pub struct Options {
    input: PhpArray,
    prefix: Option<KeyPrefixProcessor>,
    exceptions: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self::new(&PhpArray::new())
    }
}

/// `filter_var($value, FILTER_VALIDATE_BOOLEAN)`.
fn validate_bool(value: &Value) -> bool {
    match value {
        Value::Bool(b) => *b,
        Value::Int(i) => *i == 1,
        _ => {
            let text = value
                .to_php_string()
                .unwrap_or_default()
                .to_string_lossy()
                .trim()
                .to_ascii_lowercase();
            matches!(text.as_str(), "1" | "true" | "on" | "yes")
        }
    }
}

impl Options {
    /// `new Options($options)`.
    pub fn new(input: &PhpArray) -> Self {
        let get = |name: &str| input.get(&Key::from(name));
        let prefix = get("prefix").map(|v| {
            KeyPrefixProcessor::new(v.to_php_string().unwrap_or_default().as_bytes().to_vec())
        });
        let exceptions = get("exceptions").is_none_or(validate_bool);
        Self {
            input: input.clone(),
            prefix,
            exceptions,
        }
    }

    /// `defined($option)`: whether the option was given.
    pub fn defined(&self, option: &str) -> bool {
        self.input.contains_key(&Key::from(option))
    }

    /// The value given for an option (`null` included).
    pub fn get(&self, option: &str) -> Option<&Value> {
        self.input.get(&Key::from(option))
    }

    /// `$options->prefix`.
    pub const fn prefix(&self) -> Option<&KeyPrefixProcessor> {
        self.prefix.as_ref()
    }

    /// `$options->exceptions`.
    pub const fn exceptions(&self) -> bool {
        self.exceptions
    }

    /// A copy with `exceptions` set (what symfony/cache does by binding a
    /// closure to a clone of the options).
    #[must_use]
    pub fn with_exceptions(&self, exceptions: bool) -> Self {
        let mut options = self.clone();
        options.exceptions = exceptions;
        options.input.insert("exceptions", Value::Bool(exceptions));
        options
    }

    /// `$options->parameters`: the default connection parameters.
    pub fn parameters(&self) -> PhpArray {
        match self.get("parameters") {
            Some(Value::Array(parameters)) => parameters.clone(),
            _ => PhpArray::new(),
        }
    }
}
