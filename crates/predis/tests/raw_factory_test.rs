//! Port of tests/Predis/Command/RawFactoryTest.php.
//!
//! Upstream: predis/predis tests/Predis/Command/RawFactoryTest.php

use php2rs_predis_predis::command::factory::{Factory as _, RawFactory};
use rstest::rstest;

use crate::support::{assert_arguments, vals};

const RAW_COMMAND: &str = "Predis\\Command\\RawCommand";

#[rstest]
fn testSupportForAnyCommand(#[values("info", "INFO", "unknown", "UNKNOWN")] command_id: &str) {
    assert!(RawFactory.supports(&[command_id]));
}

#[rstest]
#[case(["get", "set"])]
#[case(["GET", "SET"])]
#[case(["get", "unknown"])]
#[case(["unknown1", "unknown2"])]
fn testSupportForAnyCommands(#[case] command_ids: [&str; 2]) {
    assert!(RawFactory.supports(&command_ids));
}

#[rstest]
fn testCreateInstanceOfRawCommand(#[values("info", "unknown")] command_id: &str) {
    let command = RawFactory.create(command_id, Vec::new()).unwrap();
    assert_eq!(RAW_COMMAND, command.class());
}

#[test]
fn testCreateCommandWithoutArguments() {
    let command = RawFactory.create("info", Vec::new()).unwrap();
    assert_eq!(RAW_COMMAND, command.class());
    assert_eq!("INFO", command.id());
    assert!(command.arguments().is_empty());
}

#[test]
fn testCreateCommandWithArguments() {
    let arguments = vals!["foo", "bar"];
    let command = RawFactory.create("set", arguments.clone()).unwrap();
    assert_eq!(RAW_COMMAND, command.class());
    assert_eq!("SET", command.id());
    assert_arguments(&arguments, command.arguments());
}
