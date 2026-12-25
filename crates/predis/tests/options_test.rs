//! Port of tests/Predis/Configuration/OptionsTest.php.
//!
//! Upstream: predis/predis tests/Predis/Configuration/OptionsTest.php

use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::command::factory::RawFactory;
use php2rs_predis_predis::connection::Factory;
use php2rs_predis_predis::options::OptionValue;
use php2rs_predis_predis::options::option::Aggregate;
use php2rs_predis_predis::{Options, SharedConnection};

use crate::mock_connection::Shared;
use crate::scripted_connection::MockAggregate;
use crate::support::{assoc, callable, is_same};

const AGGREGATES: [Aggregate; 3] = [
    Aggregate::Aggregate,
    Aggregate::Cluster,
    Aggregate::Replication,
];

#[track_caller]
fn assert_value(expected: &Value, actual: &OptionValue) {
    let OptionValue::Value(actual) = actual else {
        panic!("not a value: {actual:?}");
    };
    assert!(expected.identical(actual), "{actual:?}");
}

/// `['prefix' => 'prefix:', 'custom' => 'foobar', 'void' => null]`.
fn given() -> Options {
    Options::new(&assoc(&[
        ("prefix", "prefix:".into()),
        ("custom", "foobar".into()),
        ("void", Value::Null),
    ]))
}

#[test]
fn testConstructorWithoutArguments() {
    let options = Options::new(&PhpArray::new());
    assert_value(&true.into(), options.get("exceptions").unwrap());
    assert_value(&Value::Null, options.get("prefix").unwrap());
    assert_value(&Value::Null, options.get("aggregate").unwrap());
    for option in [Aggregate::Cluster, Aggregate::Replication] {
        assert!(options.aggregate(option).unwrap().is_some());
    }
    assert!(options.commands().is_ok());
    assert!(options.connections().is_ok());
}

#[test]
fn testConstructorWithArrayArgument() {
    let connection: SharedConnection = Shared::new(MockAggregate::default());
    let returned = SharedConnection::clone(&connection);
    let callable = OptionValue::AggregateCallable(Shared::new(move |_, _, _| {
        Ok(SharedConnection::clone(&returned))
    }));
    let options = Options::default()
        .with("exceptions", false)
        .with("prefix", "prefix:")
        .with("commands", OptionValue::Commands(Shared::new(RawFactory)))
        .with(
            "connections",
            OptionValue::Connections(Shared::new(Factory::new())),
        )
        .with("cluster", callable.clone())
        .with("replication", callable.clone())
        .with("aggregate", callable);
    assert_value(&false.into(), options.get("exceptions").unwrap());
    assert!(options.processor().unwrap().is_some());
    assert!(options.commands().is_ok());
    assert!(options.connections().is_ok());
    for option in AGGREGATES {
        let initializer = options.aggregate(option).unwrap().unwrap();
        let made = initializer.create(&options, Vec::new(), false).unwrap();
        assert!(is_same(&connection, &made));
    }
}

#[test]
fn testSupportsCustomOptions() {
    let options = Options::new(&assoc(&[("custom", "foobar".into())]));
    assert_value(&"foobar".into(), options.get("custom").unwrap());
}

#[test]
fn testUndefinedOptionsReturnNull() {
    let options = Options::default();
    assert!(!options.defined("unknown"));
    assert!(!options.isset("unknown").unwrap());
    assert_value(&Value::Null, options.get("unknown").unwrap());
}

#[test]
fn testCanCheckOptionsIfDefinedByUser() {
    let options = given();
    assert!(options.defined("prefix"));
    assert!(options.defined("custom"));
    assert!(options.defined("void"));
    assert!(!options.defined("commands"));
}

#[test]
fn testIsSetReplicatesPHPBehavior() {
    let options = given();
    assert!(options.isset("prefix").unwrap());
    assert!(options.isset("custom").unwrap());
    assert!(!options.isset("void").unwrap());
    assert!(!options.isset("commands").unwrap());
}

#[test]
fn testReturnsDefaultValueOfSpecifiedOption() {
    let commands = Options::default().default_of("commands").unwrap();
    assert!(matches!(commands, OptionValue::Commands(_)));
}

#[test]
fn testReturnsNullAsDefaultValueForUndefinedOption() {
    let default = Options::default().default_of("unknown").unwrap();
    assert_value(&Value::Null, &default);
}

#[test]
fn testLazilyInitializesOptionValueUsingObjectWithInvokeMagicMethod() {
    let commands = Shared::new(RawFactory);
    let given = Shared::<RawFactory>::clone(&commands);
    let (callable, calls) = callable(OptionValue::Commands(given));
    let options = Options::default().with("commands", callable);
    assert_eq!(0, calls.count());
    assert!(is_same(&commands, options.commands().unwrap()));
    assert!(is_same(&commands, options.commands().unwrap()));
    assert_eq!(1, calls.count());
}

#[test]
fn testLazilyInitializesCustomOptionValueUsingObjectWithInvokeMagicMethod() {
    let custom = Value::new_object(StdClass::default());
    let (callable, calls) = callable(custom.clone());
    let options = Options::default().with("custom", callable);
    assert_eq!(0, calls.count());
    assert_value(&custom, options.get("custom").unwrap());
    assert_value(&custom, options.get("custom").unwrap());
    assert_eq!(1, calls.count());
}
