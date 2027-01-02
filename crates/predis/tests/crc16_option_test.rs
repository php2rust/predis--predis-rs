//! Port of tests/Predis/Configuration/Option/CRC16Test.php.
//!
//! Upstream: predis/predis tests/Predis/Configuration/Option/CRC16Test.php

use std::any::Any;

use php2rs_compatibility_tools::value::Value;
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_predis_predis::cluster::{Crc16, HashGenerator, SharedHashGenerator};
use php2rs_predis_predis::options::OptionValue;
use php2rs_predis_predis::{ExceptionClass, Options};

use crate::mock_connection::Shared;
use crate::support::{assert_throws, callable, is_same};

#[derive(Debug)]
struct MockGenerator;

impl HashGenerator for MockGenerator {
    fn hash(&self, _value: &[u8]) -> u32 {
        unreachable!("the options hash nothing")
    }
}

fn is_crc16(generator: &SharedHashGenerator) -> bool {
    let generator: &dyn Any = &**generator;
    generator.is::<Crc16>()
}

#[test]
fn testDefaultOptionValue() {
    let default = Options::default().default_of("crc16").unwrap();
    assert!(matches!(&default, OptionValue::HashGenerator(crc16) if is_crc16(crc16)));
}

#[test]
fn testAcceptsHashGeneratorInstance() {
    let generator: SharedHashGenerator = Shared::new(MockGenerator);
    let given = OptionValue::HashGenerator(SharedHashGenerator::clone(&generator));
    let options = Options::default().with("crc16", given);
    assert!(is_same(&generator, options.crc16().unwrap()));
}

#[test]
fn testAcceptsCallableAsHashGeneratorInitializer() {
    let generator: SharedHashGenerator = Shared::new(MockGenerator);
    let given = OptionValue::HashGenerator(SharedHashGenerator::clone(&generator));
    let (callable, calls) = callable(given);
    let options = Options::default().with("crc16", callable);
    assert!(is_same(&generator, options.crc16().unwrap()));
    assert_eq!(1, calls.count());
}

#[test]
fn testThrowsExceptionOnInvalidReturnTypeOfHashGeneratorInitializer() {
    let (callable, calls) = callable(Value::new_object(StdClass::default()));
    let options = Options::default().with("crc16", callable);
    assert_throws(
        options.crc16(),
        ExceptionClass::InvalidArgument,
        "Predis\\Configuration\\Option\\CRC16 expects a valid hash generator",
    );
    assert_eq!(1, calls.count());
}

#[test]
fn testAcceptsShortNameStringPredis() {
    let options = Options::default().with("crc16", "predis");
    assert!(is_crc16(options.crc16().unwrap()));
}

#[test]
fn testThrowsExceptionOnInvalidShortNameString() {
    let options = Options::default().with("crc16", "unknown");
    assert_throws(
        options.crc16(),
        ExceptionClass::InvalidArgument,
        "String value for the crc16 option must be either `predis`",
    );
}

#[test]
fn testDoesNotCallStringNamingFunction() {
    assert_throws(
        Options::default().with("crc16", "time").crc16(),
        ExceptionClass::InvalidArgument,
        "String value for the crc16 option must be either `predis`",
    );
}
