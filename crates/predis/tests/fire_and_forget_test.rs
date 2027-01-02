//! Port of tests/Predis/Pipeline/FireAndForgetTest.php.
//!
//! Upstream: predis/predis tests/Predis/Pipeline/FireAndForgetTest.php

use php2rs_compatibility_tools::value::PhpArray;
use php2rs_predis_predis::connection::{NodeConnection as _, SharedNode};
use php2rs_predis_predis::pipeline::Pipeline;
use php2rs_predis_predis::{Client, Options, Response};
use rstest::rstest;

use crate::atomic_test::{PING, pings, three_retries, timeouts};
use crate::fake_connection::{FakeAggregate, FakeNode, Kind};
use crate::pipeline_test::client_of;
use crate::support::{server, vals};

#[test]
fn testPipelineWithSingleConnection() {
    let node = FakeNode::new();
    let client = client_of(&node, &[]);
    let mut pipeline = Pipeline::fire_and_forget(&client);
    pings(&mut pipeline, 3);
    assert_eq!(Vec::<Response>::new(), pipeline.execute().unwrap());
    assert_eq!(vec![PING.repeat(3)], node.writes());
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
    assert_eq!(vec![PING; 3], replication.node().writes());
    assert_eq!(0, replication.node().count("readResponse"));
}

#[test]
fn testRetryStandalonePipelineOnRetryableErrors() {
    let node = FakeNode::with_parameters(three_retries());
    node.on_send_failures(timeouts(&node));
    let client = client_of(&node, &[]);
    let mut pipeline = Pipeline::fire_and_forget(&client);
    pings(&mut pipeline, 3);
    pipeline.execute().unwrap();
    assert_eq!(vec![PING.repeat(3); 4], node.writes());
    assert!(node.count("disconnect") >= 3);
}

#[rstest]
#[case::testRetryClusterPipelineOnRetryableErrors(Kind::Cluster)]
#[case::testRetryReplicationPipelineOnRetryableErrors(Kind::Replication)]
fn retries_on_an_aggregate(#[case] kind: Kind) {
    let node = FakeNode::new();
    node.on_send_failures(timeouts(&node));
    let server = node.shared().unwrap();
    let aggregate = FakeAggregate::routing(kind, three_retries(), move |_| {
        Ok(SharedNode::clone(&server))
    });
    let client = Client::from_connection(aggregate.connection(), Options::default());
    let mut pipeline = Pipeline::fire_and_forget(&client);
    pings(&mut pipeline, 3);
    pipeline.execute().unwrap();
    assert_eq!(vec![PING; 6], node.writes());
    assert!(node.count("disconnect") >= 3);
}

#[test]
fn testClusterExecutePipeline() {
    let Some((_lock, server)) = server("cluster") else {
        return;
    };
    let client = server.client(&PhpArray::new());
    let mut pipeline = Pipeline::fire_and_forget(&client);
    for (key, value) in [("foo", "bar"), ("bar", "foo"), ("baz", "baz")] {
        pipeline.call("set", vals![key, value]).unwrap();
        pipeline.call("get", vals![key]).unwrap();
    }
    assert_eq!(Vec::<Response>::new(), pipeline.execute().unwrap());
}
