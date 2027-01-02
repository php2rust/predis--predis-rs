//! Port of tests/Predis/Configuration/Option/PrefixTest.php.
//!
//! Upstream: predis/predis tests/Predis/Configuration/Option/PrefixTest.php

use php2rs_compatibility_tools::value::{PhpArray, PhpObject, PhpString, Value};
use php2rs_predis_predis::options::OptionValue;
use php2rs_predis_predis::processor::{Processor, SharedProcessor};
use php2rs_predis_predis::{Command, Options};

use crate::mock_connection::Shared;
use crate::support::{Counter, callable, is_same};

#[derive(Debug)]
struct MockProcessor;

impl Processor for MockProcessor {
    fn process(&self, _command: &mut Command) {
        unreachable!("the options make no command")
    }
}

/// An object with `__toString()`.
#[derive(Debug)]
struct Stringable(Counter);

impl PhpObject for Stringable {
    fn class(&self) -> &'static str {
        "Stringable_Mock"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn is_stringable(&self) -> bool {
        true
    }

    fn to_php_string(&self) -> Option<PhpString> {
        self.0.add();
        Some("pfx:".into())
    }
}

fn with(prefix: impl Into<OptionValue>) -> Options {
    Options::default().with("prefix", prefix)
}

#[track_caller]
fn assert_prefix(expected: &str, options: &Options) {
    let prefix = options.prefix().expect("a KeyPrefixProcessor");
    assert_eq!(expected.as_bytes(), prefix.prefix());
}

#[test]
fn testDefaultOptionValue() {
    let default = Options::default().default_of("prefix").unwrap();
    assert!(matches!(default, OptionValue::Value(Value::Null)));
}

#[test]
fn testAcceptsStringAndReturnsCommandProcessor() {
    assert_prefix("prefix:", &with("prefix:"));
}

#[test]
fn testAcceptsCommandProcessorInstance() {
    let processor: SharedProcessor = Shared::new(MockProcessor);
    let options = with(OptionValue::Processor(SharedProcessor::clone(&processor)));
    assert!(is_same(&processor, options.processor().unwrap().unwrap()));
}

#[test]
fn testAcceptsCallableReturningProcessorInterface() {
    let processor: SharedProcessor = Shared::new(MockProcessor);
    let given = OptionValue::Processor(SharedProcessor::clone(&processor));
    let (callable, calls) = callable(given);
    let options = with(callable);
    assert!(is_same(&processor, options.processor().unwrap().unwrap()));
    assert_eq!(1, calls.count());
}

#[test]
fn testAcceptsCallableReturningStringPrefix() {
    let (callable, calls) = callable("pfx:");
    assert_prefix("pfx:", &with(callable));
    assert_eq!(1, calls.count());
}

#[test]
fn testAcceptsObjectAsPrefixAndCastsToString() {
    let calls = Counter::default();
    assert_prefix("pfx:", &with(Value::new_object(Stringable(calls.clone()))));
    assert_eq!(1, calls.count());
}

#[test]
fn testDoesNotCallStringNamingFunction() {
    assert_prefix("time", &with("time"));
}
