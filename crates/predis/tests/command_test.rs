//! Port of tests/Predis/Command/CommandTest.php.
//!
//! Upstream: predis/predis tests/Predis/Command/CommandTest.php

use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::Command;
use php2rs_predis_predis::command::Definition;

use crate::support::{assert_arguments, list, vals};

/// `getMockForAbstractClass('Predis\Command\Command')`.
fn mock() -> Command {
    Command::new(Definition::new("Mock_Command", "MOCK"))
}

fn arguments(values: &[Value]) -> PhpArray {
    PhpArray::list(values.to_vec())
}

#[test]
fn testGetEmptyArguments() {
    assert!(mock().arguments().is_empty());
}

#[test]
fn testSetRawArguments() {
    let expected = vals!["1st", "2nd", "3rd"];
    let mut command = mock();
    command.set_raw_arguments(arguments(&expected));
    assert_arguments(&expected, command.arguments());
}

#[test]
fn testSetArguments() {
    let expected = vals!["1st", "2nd", "3rd"];
    let mut command = mock();
    command.set_arguments(arguments(&expected)).unwrap();
    assert_arguments(&expected, command.arguments());
}

#[test]
fn testGetArgumentAtIndex() {
    let expected = vals!["1st", "2nd", "3rd"];
    let mut command = mock();
    command.set_arguments(arguments(&expected)).unwrap();
    assert_eq!(Some(&expected[0]), command.argument(0));
    assert_eq!(Some(&expected[2]), command.argument(2));
    assert_eq!(None, command.argument(10));
}

#[test]
fn testParseResponse() {
    let response = Value::from("response-buffer");
    assert_eq!(response, mock().parse_response(response.clone()).unwrap());
}

#[test]
fn testSetAndGetSlot() {
    let slot = 1024;
    let key = arguments(&vals!["key"]);
    let mut command = mock();
    command.set_raw_arguments(key.clone());
    assert_eq!(None, command.slot());

    command.set_slot(slot);
    assert_eq!(Some(slot), command.slot());

    command.set_arguments(key.clone()).unwrap();
    assert_eq!(None, command.slot());

    command.set_slot(slot);
    command.set_raw_arguments(key);
    assert_eq!(None, command.slot());
}

#[test]
fn testNormalizeArguments() {
    let expected = vals!["arg1", "arg2", "arg3", "arg4"];
    let normalized = |values: &[Value]| Command::normalize_arguments(arguments(values));
    assert_arguments(&expected, &normalized(&expected));
    assert_arguments(&expected, &normalized(&[list(expected.clone())]));

    let expected = [list(Vec::new()), list(Vec::new())];
    assert_arguments(&expected, &normalized(&expected));

    let expected = [Value::new_object(StdClass::default())];
    assert_arguments(&expected, &normalized(&expected));
}

#[test]
fn testNormalizeVariadic() {
    let expected = vals!["key", "value1", "value2", "value3"];
    let normalized = |values: &[Value]| Command::normalize_variadic(arguments(values));
    assert_arguments(&expected, &normalized(&expected));
    let members = list(vals!["value1", "value2", "value3"]);
    assert_arguments(&expected, &normalized(&[Value::from("key"), members]));

    let expected = [Value::new_object(StdClass::default())];
    assert_arguments(&expected, &normalized(&expected));
}
