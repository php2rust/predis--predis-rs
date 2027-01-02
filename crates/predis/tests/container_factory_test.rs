//! Port of tests/Predis/Command/Redis/Container/ContainerFactoryTest.php.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/Container/ContainerFactoryTest.php

use php2rs_predis_predis::ExceptionClass;
use php2rs_predis_predis::command::container::Container;
use rstest::rstest;

use crate::abstract_container_test::MockClient;
use crate::support::assert_throws;

#[rstest]
#[case::core_command("function", "FUNCTIONS")]
#[case::module_command("ftconfig", "Search\\FTCONFIG")]
fn testCreatesReturnsExistingCommandContainerClass(
    #[case] command_id: &str,
    #[case] expected_class: &str,
) {
    let client = MockClient::default();
    let container = Container::create(&client, command_id).unwrap();
    assert_eq!(
        format!("Predis\\Command\\Container\\{expected_class}"),
        container.class()
    );
}

#[rstest]
#[case::not_supported_module_container_command(
    "ftfoobar",
    "Given module container command 'FTFOOBAR' is not supported."
)]
#[case::not_supported_core_container_command(
    "foobar",
    "Given container command 'FOOBAR' is not supported."
)]
fn testThrowsExceptionOnNonExistingCommand(#[case] command_id: &str, #[case] message: &str) {
    let client = MockClient::default();
    assert_throws(
        Container::create(&client, command_id),
        ExceptionClass::UnexpectedValue,
        message,
    );
}
