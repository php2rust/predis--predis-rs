//! Commands that are sent again after an error of their stream, over each
//! kind of connection.
//!
//! Upstream: predis/predis tests/Predis/ClientTest.php
//! Upstream: predis/predis tests/Predis/Connection/Cluster/RedisClusterTest.php
//! Upstream: predis/predis tests/Predis/Connection/Replication/MasterSlaveReplicationTest.php
//! Upstream: predis/predis tests/Predis/Connection/Replication/SentinelReplicationTest.php

use php2rs_compatibility_tools::value::Value;
use php2rs_predis_predis::connection::cluster::RedisCluster;
use php2rs_predis_predis::connection::replication::{MasterSlaveReplication, SentinelReplication};
use php2rs_predis_predis::connection::{
    AggregateConnection as _, Connection, Node, NodeConnection as _, SharedNode, StreamConnection,
};
use php2rs_predis_predis::replication::ReplicationStrategy;
use php2rs_predis_predis::retry::{ExponentialBackoff, Retry};
use php2rs_predis_predis::{Client, Command, Options, Parameters, Response};

use crate::fake_connection::FakeNode;
use crate::metrics::NoFactory;
use crate::mock_connection::Shared;
use crate::mock_stream::{MockStream, MockStreamFactory, runtime};
use crate::support::{assoc, list, vals};

/// The reply to `ROLE`; upstream's mock gives a length of 5.
const ROLE: [&str; 3] = ["*1\r\n", "$6\r\n", "master\r\n"];

fn parameters(more: &[(&str, Value)]) -> Parameters {
    let retry = Retry::new(ExponentialBackoff::new(1_000, 10_000, false), 3);
    let mut parameters = assoc(more);
    parameters.insert("retry", Value::new_object(retry));
    Parameters::new(&parameters)
}

/// A connection whose stream is opened four times; three writes after the
/// first `good` ones fail.
fn failing(
    more: &[(&str, Value)],
    good: usize,
    reads: &[&str],
) -> (SharedNode, Shared<MockStream>) {
    let stream = Shared::new(MockStream::of(reads));
    let failures = (0..3).map(|_| Err(runtime("", 2)));
    let writes = (0..good).map(|_| Ok(1_000)).chain(failures);
    stream.script_writes(writes.chain([Ok(1_000), Ok(1_000)]).collect());
    let factory = MockStreamFactory::of(&[&stream; 4]);
    let connection = StreamConnection::with_factory(parameters(more), Some(factory));
    (connection.unwrap(), stream)
}

fn set() -> Command {
    Command::raw("SET", vals![1001])
}

#[track_caller]
fn assert_sent(expected: &str, writes: usize, stream: &MockStream, response: &Response) {
    let response = response.to_value().to_php_string().unwrap();
    assert_eq!(expected, response.to_string_lossy());
    assert_eq!(writes, stream.calls("write").len());
    assert!(stream.is_read());
}

#[test]
fn testExecuteCommandRetryCommandOnRetryableException() {
    let (connection, stream) = failing(&[], 0, &["+PONG\r\n"]);
    let client = Client::from_connection(connection, Options::default());
    assert_sent(
        "PONG",
        4,
        &stream,
        &client.call("ping", Vec::new()).unwrap(),
    );
    assert!(stream.calls("close").len() >= 3);
}

mod cluster {
    use super::*;

    #[test]
    fn testRetryCommandFailureOnCustomRetryConfiguration() {
        let (connection, stream) = failing(&[], 0, &["+OK\r\n"]);
        let factory = Shared::new(NoFactory::default());
        let cluster = RedisCluster::new(factory, parameters(&[]), None, None);
        cluster.use_cluster_slots(false);
        cluster.add(connection);
        assert_sent("OK", 4, &stream, &cluster.execute(&set()).unwrap());
    }
}

mod master_slave {
    use super::*;

    #[test]
    fn testRetryCommandFailureOnCustomRetryConfiguration() {
        let (connection, stream) = failing(&[("role", "master".into())], 0, &["+OK\r\n"]);
        let replication = MasterSlaveReplication::new(ReplicationStrategy::new());
        replication.add(connection);
        assert_sent("OK", 4, &stream, &replication.execute(&set()).unwrap());
    }
}

mod sentinel {
    use super::*;

    #[test]
    fn testRetryCommandFailureOnCustomRetryConfiguration() {
        let reads = [&ROLE[..], &ROLE[..], &["+OK\r\n"]].concat();
        let (connection, stream) = failing(&[("role", "master".into())], 1, &reads);
        let sentinel = FakeNode::new();
        sentinel.on_execute(|_| Ok(Response::Value(list(vals!["127.0.0.1", "6381"]))));
        let replication = SentinelReplication::new(
            "src",
            vec![Node::from(sentinel.shared().unwrap())],
            Shared::new(NoFactory::making(&connection)),
            ReplicationStrategy::new(),
        );
        replication.add(connection);
        assert_sent("OK", 6, &stream, &replication.execute(&set()).unwrap());
    }
}
