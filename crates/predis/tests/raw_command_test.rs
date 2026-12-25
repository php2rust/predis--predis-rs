//! Port of tests/Predis/Command/RawCommandTest.php.
//!
//! Upstream: predis/predis tests/Predis/Command/RawCommandTest.php

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::Command;

use crate::support::{assert_arguments, vals};

#[test]
fn testConstructorWithCommandID() {
    let command = Command::raw("PING", Vec::new());
    assert_eq!("PING", command.id());
    assert!(command.arguments().is_empty());
}

#[test]
fn testConstructorWithCommandIDAndArguments() {
    let arguments = vals!["foo", "bar"];
    let command = Command::raw("SET", arguments.clone());
    assert_eq!("SET", command.id());
    assert_arguments(&arguments, command.arguments());
}

#[test]
fn testStaticCreate() {
    let command = Command::raw("SET", Vec::new());
    assert_eq!("SET", command.id());
    assert!(command.arguments().is_empty());

    let command = Command::raw("SET", vals!["foo", "bar"]);
    assert_eq!("SET", command.id());
    assert_arguments(&vals!["foo", "bar"], command.arguments());
}

#[test]
fn testSetArguments() {
    let mut command = Command::raw("SET", Vec::new());
    for arguments in [vals!["foo", "bar"], vals!["hoge", "piyo"]] {
        command
            .set_arguments(PhpArray::list(arguments.clone()))
            .unwrap();
        assert_arguments(&arguments, command.arguments());
    }
}

#[test]
fn testSetRawArguments() {
    let mut command = Command::raw("SET", Vec::new());
    for arguments in [vals!["foo", "bar"], vals!["hoge", "piyo"]] {
        command.set_raw_arguments(PhpArray::list(arguments.clone()));
        assert_arguments(&arguments, command.arguments());
    }
}

#[test]
fn testGetArgumentAtIndex() {
    let command = Command::raw("GET", vals!["key"]);
    assert_eq!(Some(&Value::from("key")), command.argument(0));
    assert_eq!(None, command.argument(1));
}

#[test]
fn testSetAndGetHash() {
    let slot = 1024;
    let mut command = Command::raw("SET", vals!["key", "value"]);
    assert_eq!(None, command.slot());

    command.set_slot(slot);
    assert_eq!(Some(slot), command.slot());

    command
        .set_arguments(PhpArray::list(vals!["hoge", "piyo"]))
        .unwrap();
    assert_eq!(None, command.slot());
}

#[test]
fn testNormalizesCommandIdentifiersToUppercase() {
    let command = Command::raw("set", vals!["key", "value"]);
    assert_eq!("SET", command.id());
}
