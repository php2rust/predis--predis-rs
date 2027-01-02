//! Port of tests/Predis/Command/RawCommandTest.php.
//!
//! Upstream: predis/predis tests/Predis/Command/RawCommandTest.php

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::{Command, ExceptionClass};
use php2rs_predis_predis::command::Definition;

use rstest::rstest;

use crate::support::{assert_arguments, assert_throws, vals};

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

#[test]
fn testSerializeCommand() {
    let command = Command::raw("Test", vals!["foo", "bar"]);
    assert_eq!(
        b"*3\r\n$4\r\nTEST\r\n$3\r\nfoo\r\n$3\r\nbar\r\n".as_slice(),
        command.serialize_command()
    );
}

#[rstest]
#[case::get("GET", vals!["arg1"])]
#[case::mget("MGET", vals!["arg1", "arg2", "arg3"])]
#[case::zadd("ZADD", vals!["key", "value", "key1", "value1"])]
#[case::jsonset("Json\\JSONSET", vals!["key", "$", "{\"key\":\"value\"}"])]
#[case::bfadd("BloomFilter\\BFADD", vals!["key", "value"])]
#[case::cfadd("CuckooFilter\\CFADD", vals!["key", "value"])]
#[case::cmsinfo("CountMinSketch\\CMSINFO", vals!["key", "value"])]
#[case::ftsearch("Search\\FTSEARCH", vals!["key", "value"])]
#[case::tdigestadd("TDigest\\TDIGESTADD", vals!["key", "value"])]
#[case::tsget("TimeSeries\\TSGET", vals!["key"])]
#[case::topkquery("TopK\\TOPKQUERY", vals!["key"])]
#[case::get_with_crlf_embedded_in_the_value("GET", vals!["value\r\n*1\r\n$4\r\nEVIL"])]
#[case::zadd_with_crlf_embedded_in_the_key(
    "ZADD",
    vals!["key\r\n*1\r\n$4\r\nEVIL", "value", "key1", "value1"]
)]
fn testDeserializeCommand(#[case] class: &str, #[case] arguments: Vec<Value>) {
    let class = format!("Predis\\Command\\Redis\\{class}");
    let definition = Definition::by_class(&class).unwrap();
    let mut command = Command::new(definition);
    command.set_arguments(PhpArray::list(arguments)).unwrap();
    let deserialized = Command::deserialize_command(&command.serialize_command()).unwrap();
    assert_eq!(command.id(), deserialized.id());
    // PHP compares them loosely: the dialect is a number before.
    assert_eq!(command.argument_bytes(), deserialized.argument_bytes());
}

#[test]
fn testDeserializeCommandThrowsException() {
    assert_throws(
        Command::deserialize_command(b"foobar"),
        ExceptionClass::UnexpectedValue,
        "Invalid serializing format",
    );
}
