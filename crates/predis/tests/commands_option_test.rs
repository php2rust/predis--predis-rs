//! Port of tests/Predis/Configuration/Option/CommandsTest.php.
//!
//! Upstream: predis/predis tests/Predis/Configuration/Option/CommandsTest.php

use std::any::Any;

use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::command::factory::{Factory, RawFactory, RedisFactory, SharedFactory};
use php2rs_predis_predis::options::OptionValue;
use php2rs_predis_predis::{ExceptionClass, KeyPrefixProcessor, Options};
use rstest::rstest;

use crate::mock_connection::Shared;
use crate::support::{assert_throws, assoc, callable, is_same};

const INVALID: &str = "Predis\\Configuration\\Option\\Commands expects a valid command factory";
const RAW: &str = "Predis\\Command\\RawCommand";

fn downcast<T: Factory>(factory: &SharedFactory) -> Option<&T> {
    let factory: &dyn Any = &**factory;
    factory.downcast_ref()
}

#[track_caller]
fn redis(options: &Options) -> &RedisFactory {
    downcast(options.commands().unwrap()).expect("a RedisFactory")
}

fn with(commands: impl Into<OptionValue>) -> Options {
    Options::default().with("commands", commands)
}

fn dictionary() -> PhpArray {
    assoc(&[("FOO", RAW.into()), ("BAR", RAW.into())])
}

#[test]
fn testDefaultOptionValue() {
    let default = Options::default().default_of("commands").unwrap();
    let OptionValue::Commands(commands) = default else {
        panic!("not a factory");
    };
    let commands: &RedisFactory = downcast(&commands).unwrap();
    assert!(commands.processor().is_none());
}

#[test]
fn testAppliesPrefixOnDefaultOptionValue() {
    let prefix = Shared::new(KeyPrefixProcessor::new("prefix:"));
    let options = Options::default().with("prefix", OptionValue::Processor(prefix));
    let default = options.default_of("commands").unwrap();
    let OptionValue::Commands(commands) = default else {
        panic!("not a factory");
    };
    let commands: &RedisFactory = downcast(&commands).unwrap();
    let processor: &dyn Any = &**commands.processor().unwrap();
    let processor: &KeyPrefixProcessor = processor.downcast_ref().unwrap();
    assert_eq!(b"prefix:", processor.prefix());
}

#[test]
fn testAcceptsCommandFactoryInstanceAsValue() {
    let input: SharedFactory = Shared::new(RedisFactory::new());
    let options = with(OptionValue::Commands(SharedFactory::clone(&input)));
    assert!(is_same(&input, options.commands().unwrap()));
    assert!(redis(&options).processor().is_none());
}

#[test]
fn testAcceptsDictionaryOfCommandsAsValue() {
    let options = with(dictionary());
    for id in ["FOO", "BAR"] {
        assert_eq!(Some(RAW), redis(&options).command_class(id).as_deref());
    }
}

#[test]
fn testAcceptsDictionaryOfCommandsWithNullsToUndefineCommandsAsValue() {
    let ids = ["ECHO", "EVAL", "FOO"];
    let options = with(assoc(&ids.map(|id| (id, Value::Null))));
    for id in ids {
        assert_eq!(None, redis(&options).command_class(id));
    }
}

#[test]
fn testAcceptsCallableReturningCommandFactoryInstance() {
    let commands: SharedFactory = Shared::new(RawFactory);
    let (callable, calls) = callable(OptionValue::Commands(SharedFactory::clone(&commands)));
    let options = with(callable);
    assert!(is_same(&commands, options.commands().unwrap()));
    assert_eq!(1, calls.count());
}

#[test]
fn testAcceptsCallableReturningDictionaryOfCommandsAsValue() {
    let (callable, calls) = callable(dictionary());
    let options = with(callable);
    for id in ["FOO", "BAR"] {
        assert_eq!(Some(RAW), redis(&options).command_class(id).as_deref());
    }
    assert_eq!(1, calls.count());
}

#[rstest]
#[case::testAcceptsStringPredisAsValue("predis")]
#[case::testAcceptsStringDefaultAsValue("default")]
fn accepts_the_name_of_the_default(#[case] name: &str) {
    let options = with(name);
    let commands = redis(&options);
    assert!(commands.supports(&["GET"]));
    assert!(!commands.supports(&["UNKNOWN"]));
}

#[test]
fn testAcceptsStringRawAsValue() {
    let options = with("raw");
    let commands: Option<&RawFactory> = downcast(options.commands().unwrap());
    assert!(commands.is_some());
}

#[test]
fn testThrowsExceptionOnInvalidStringAsValue() {
    assert_throws(
        with("unknown").commands(),
        ExceptionClass::InvalidArgument,
        "Predis\\Configuration\\Option\\Commands does not recognize `unknown` as a supported configuration string",
    );
}

#[test]
fn testThrowsExceptionOnInvalidTypeReturnedByCallable() {
    let (callable, calls) = callable(Value::new_object(StdClass::default()));
    let options = with(callable);
    assert_throws(options.commands(), ExceptionClass::InvalidArgument, INVALID);
    assert_eq!(1, calls.count());
}

#[test]
fn testThrowsExceptionOnInvalidValue() {
    let options = with(Value::new_object(StdClass::default()));
    assert_throws(options.commands(), ExceptionClass::InvalidArgument, INVALID);
}

#[test]
fn testThrowsExceptionOnPrefixWithRawFactory() {
    let options = with("raw").with("prefix", "prefix:");
    assert_throws(
        options.commands(),
        ExceptionClass::InvalidArgument,
        "Predis\\Command\\RawFactory does not support key prefixing",
    );
}

/// A class of the user has no name in Rust; its definition is given.
#[test]
fn refuses_the_name_of_an_unknown_class() {
    let options = with(assoc(&[("FOO", "App\\FooCommand".into())]));
    assert_throws(
        options.commands(),
        ExceptionClass::NotSupported,
        "The command class App\\FooCommand is not one of Predis",
    );
}

#[test]
fn testDoesNotCallStringNamingFunction() {
    assert_throws(
        with("time").commands(),
        ExceptionClass::InvalidArgument,
        "Predis\\Configuration\\Option\\Commands does not recognize `time` as a supported configuration string",
    );
}
