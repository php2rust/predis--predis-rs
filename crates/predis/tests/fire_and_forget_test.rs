//! Port of tests/Predis/Pipeline/FireAndForgetTest.php.
//!
//! Upstream: predis/predis tests/Predis/Pipeline/FireAndForgetTest.php

use php2rs_predis_predis::pipeline::Pipeline;
use php2rs_predis_predis::{Client, Options, Response};

use crate::atomic_test::pings;
use crate::fake_connection::{FakeAggregate, FakeNode, Kind};
use crate::pipeline_test::client_of;

#[test]
fn testPipelineWithSingleConnection() {
    let node = FakeNode::new();
    let client = client_of(&node, &[]);
    let mut pipeline = Pipeline::fire_and_forget(&client);
    pings(&mut pipeline, 3);
    assert_eq!(Vec::<Response>::new(), pipeline.execute().unwrap());
    assert_eq!(3, node.count("writeRequest"));
    assert_eq!(0, node.count("readResponse"));
}

#[test]
fn testSwitchesToMasterWithReplicationConnection() {
    let replication = FakeAggregate::new(Kind::Replication);
    let client = Client::from_connection(replication.connection(), Options::default());
    let mut pipeline = Pipeline::fire_and_forget(&client);
    pings(&mut pipeline, 3);
    assert_eq!(Vec::<Response>::new(), pipeline.execute().unwrap());
    assert_eq!(1, replication.switches());
    assert_eq!(3, replication.node().count("writeRequest"));
    assert_eq!(0, replication.node().count("readResponse"));
}
