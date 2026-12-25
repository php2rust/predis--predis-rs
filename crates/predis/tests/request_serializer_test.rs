//! Port of tests/Predis/Protocol/Text/RequestSerializerTest.php.
//!
//! Upstream: predis/predis tests/Predis/Protocol/Text/RequestSerializerTest.php

use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use php2rs_predis_predis::command::Command;
use php2rs_predis_predis::protocol::RequestSerializer as _;
use php2rs_predis_predis::protocol::text::RequestSerializer;

use crate::support::vals;

fn serialized(command: &Command) -> String {
    String::from_utf8(RequestSerializer.serialize(command)).unwrap()
}

#[test]
fn testSerializerIdWithNoArguments() {
    let command = Command::raw("PING", Vec::new());
    assert_eq!("*1\r\n$4\r\nPING\r\n", serialized(&command));
}

#[test]
fn testSerializerIdWithArguments() {
    let command = Command::raw("SET", vals!["key", "value"]);
    let expected = "*3\r\n$3\r\nSET\r\n$3\r\nkey\r\n$5\r\nvalue\r\n";
    assert_eq!(expected, serialized(&command));
}

#[test]
fn testSerializerDoesNotBreakOnArgumentsWithHoles() {
    let mut command = Command::raw("DEL", Vec::new());
    let arguments: PhpArray = [(0, "key:1"), (2, "key:2")]
        .map(|(key, value)| (Key::Int(key), Value::from(value)))
        .into_iter()
        .collect();
    command.set_raw_arguments(arguments);
    let expected = "*3\r\n$3\r\nDEL\r\n$5\r\nkey:1\r\n$5\r\nkey:2\r\n";
    assert_eq!(expected, serialized(&command));
}
