//! Port of tests/Predis/Command/Redis/Container/CLUSTER_Test.php.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/Container/CLUSTER_Test.php

use php2rs_predis_predis::command::container::Container;

use crate::abstract_container_test::MockClient;

#[test]
fn testGetContainerCommandId() {
    let client = MockClient::default();
    let container = Container::create(&client, "cluster").unwrap();
    assert_eq!("CLUSTER", container.command_id());
}
