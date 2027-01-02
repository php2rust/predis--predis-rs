//! The connected tests of tests/Predis/ClientTest.php, and those of the
//! pipelines and transactions that need the server's own answer.
//! `REDIS_SENTINEL_ENDPOINTS` are the `host:port` of the Sentinels of the
//! service `predis-test`, with commas between them.
//!
//! Upstream: predis/predis tests/Predis/ClientTest.php
//! Upstream: predis/predis tests/Predis/Pipeline/FireAndForgetTest.php
//! Upstream: predis/predis tests/Predis/Pipeline/PipelineTest.php
//! Upstream: predis/predis tests/Predis/Transaction/MultiExecTest.php

use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use php2rs_predis_predis::command::utility::array_to_dictionary;
use php2rs_predis_predis::connection::{ReplicationConnection as _, SharedNode};
use php2rs_predis_predis::consumer::pub_sub::Consumer;
use php2rs_predis_predis::observability::metric_group;
use php2rs_predis_predis::retry::{ExponentialBackoff, Retry};
use php2rs_predis_predis::{Client, Command, ExceptionClass};
use rstest::rstest;

use crate::metrics::Metrics;
use crate::support::{
    address, another_client, assert_same, assert_throws, assoc, client, client_with,
    cluster_client, list, reply, server_parameters, vals,
};

const SERVICE: &str = "predis-test";

/// The text of a status.
#[track_caller]
fn assert_text(expected: &str, actual: &Value) {
    assert_eq!(expected, actual.to_php_string().unwrap().to_string_lossy());
}

#[test]
fn testClientAuthenticationAgainstUnprotectedServer() {
    let Some((_lock, client)) = client() else {
        return;
    };
    let writes_and_reads = |client: &Client| {
        assert_text("OK", &reply(client.call("set", vals!["key", "value"])));
        assert_same(&"value".into(), &reply(client.call("get", vals!["key"])));
    };
    writes_and_reads(&client);
    writes_and_reads(&another_client(&[("password", "".into())], &[]));

    let acl = client.container("acl").unwrap();
    let rules = vals!["test_user", "on", ">foobar", "allcommands", "allkeys"];
    assert_text("OK", &reply(acl.call("setUser", rules)));
    let login = [
        ("username", "test_user".into()),
        ("password", "foobar".into()),
    ];
    let user = another_client(&login, &[]);
    let acl = user.container("acl").unwrap();
    assert_text("test_user", &reply(acl.call("whoami", Vec::new())));
    writes_and_reads(&user);
    assert_same(&1.into(), &reply(acl.call("delUser", vals!["test_user"])));
}

/// A push message that comes before the reply to a command is not its
/// reply.
#[test]
fn testPushFrameBeforeReplyIsNotTakenAsTheReplyResp3() {
    let Some((_lock, client)) = client_with(&[("protocol", 3.into())], &[]) else {
        return;
    };
    let other = another_client(&[("protocol", 3.into())], &[]);
    reply(client.call("set", vals!["key:1", "a"]));
    reply(client.call("set", vals!["key:2", "b"]));
    client
        .execute_raw(&vals!["CLIENT", "TRACKING", "ON"])
        .unwrap();
    reply(client.call("get", vals!["key:1"]));
    reply(other.call("set", vals!["key:1", "c"]));
    for (key, value) in [("key:2", "b"), ("key:1", "c"), ("key:2", "b")] {
        assert_same(&value.into(), &reply(client.call("get", vals![key])));
    }
}

/// The parameters of a client that waits 0.1 s and tries again 3 times.
fn impatient() -> Vec<(&'static str, Value)> {
    let retry = Retry::new(ExponentialBackoff::new(100, 1_000, false), 3);
    vec![
        ("retry", Value::new_object(retry)),
        ("read_write_timeout", 0.1.into()),
    ]
}

/// The metrics count the tries, where upstream mocks the connection or the
/// `Retry`.
#[track_caller]
fn assert_retried_timeout(client: &Client, command: &str, arguments: Vec<Value>) {
    let metrics = Metrics::enable(&[metric_group::RESILIENCY], &[]);
    assert_throws(
        client.call(command, arguments),
        ExceptionClass::Timeout,
        "Operation has timed out",
    );
    assert_eq!(4, metrics.recorded("redis.client.errors").len());
}

#[rstest]
#[case::testStandaloneNodeRetryCommandExecutionOnTimeoutException("random_key")]
#[case::testStandaloneNodeRetryCommandExecutionOnTimeoutExceptionIntegration(
    "random_key_that_does_not_exist"
)]
fn a_node_tries_again_after_a_timeout(#[case] key: &str) {
    let Some((_lock, client)) = client_with(&impatient(), &[]) else {
        return;
    };
    let arguments = vec![3.into(), list(vals![key])];
    assert_retried_timeout(&client, "blmpop", arguments);
}

#[test]
fn testClusterRetryCommandExecutionOnTimeoutException() {
    let Some((_lock, client, _)) = cluster_client(&impatient()) else {
        return;
    };
    let arguments = vec![list(vals!["random_key"]), 3.into()];
    assert_retried_timeout(&client, "blpop", arguments);
}

#[rstest]
#[case::slot_3300("chan:{b}")]
#[case::slot_7365("chan:{c}")]
#[case::slot_15495("chan:{a}")]
fn testShardedPubSubLoopReadsFromTheNodeWithData(#[case] channel: &str) {
    let timeout = ("read_write_timeout", 2.into());
    let Some((_lock, publisher, server)) = cluster_client(std::slice::from_ref(&timeout)) else {
        return;
    };
    let client = server.client(&assoc(&[timeout]));
    let cluster = client.connection().as_cluster().expect("a cluster");
    for node in cluster.nodes().unwrap() {
        node.connect().unwrap();
    }
    let options = assoc(&[("ssubscribe", channel.into())]);
    let mut pubsub = Consumer::new(&client, Some(&options)).unwrap();
    assert_eq!("ssubscribe", pubsub.current().unwrap().kind);
    reply(publisher.call("spublish", vals![channel, "hello"]));
    pubsub.advance();
    let message = pubsub.current().unwrap();
    assert_eq!("smessage", message.kind);
    assert_eq!(Value::from("hello"), message.payload);
}

/// `$client->pipeline(...)` of a master without replicas.
#[rstest]
#[case::pipeline(&[])]
#[case::fire_and_forget(&["fire-and-forget"])]
fn testReplicationExecutesPipelineWithCRLFValues(#[case] kind: &[&str]) {
    let Some((_lock, admin)) = client() else {
        return;
    };
    let mut master = server_parameters(&[]).unwrap().to_array().clone();
    master.insert("role", "master".into());
    let options = assoc(&[("replication", "predis".into())]);
    let client = Client::new(&list(vec![master.into()]), &options.into()).unwrap();
    let options: PhpArray = kind
        .iter()
        .map(|kind| (Key::from(*kind), true.into()))
        .collect();
    let results = client
        .pipeline_with(Some(&options), |pipe| {
            pipe.call("set", vals!["foo", "bar\r\nbaz"])?;
            pipe.call("get", vals!["foo"]).map(drop)
        })
        .unwrap();
    if kind.is_empty() {
        let [status, value] = <[_; 2]>::try_from(results).unwrap();
        assert_text("OK", &status.to_value());
        assert_same(&"bar\r\nbaz".into(), &value.to_value());
    } else {
        assert_eq!(results, [] as [php2rs_predis_predis::Response; 0]);
        reply(client.call("ping", Vec::new()));
    }
    assert_same(
        &"bar\r\nbaz".into(),
        &reply(admin.call("get", vals!["foo"])),
    );
}

/// Upstream's connection refuses `DISCARD` itself; here the user may not
/// send it.
#[rstest]
fn testClusterFailedDiscardClosesThePhysicalSocket(#[values(false, true)] persistent: bool) {
    let Some((_lock, _, server)) = cluster_client(&[]) else {
        return;
    };
    let nodes = server.masters_and_replicas();
    let rules = vals![
        "no_discard",
        "reset",
        "on",
        ">foobar",
        "allcommands",
        "allkeys",
        "allchannels",
        "-discard"
    ];
    for node in &nodes {
        let acl = node.container("acl").unwrap();
        assert_text("OK", &reply(acl.call("setUser", rules.clone())));
    }
    let redis = server.client(&assoc(&[
        ("username", "no_discard".into()),
        ("password", "foobar".into()),
        ("persistent", persistent.into()),
    ]));
    let key = "{failed-discard}value";
    let get = |key: &str| reply(redis.call("get", vals![key]));
    reply(redis.call("set", vals![key, "original"]));
    let node = || -> SharedNode {
        let command = Command::create("GET", vals![key]).unwrap();
        let cluster = redis.connection().as_cluster().expect("a cluster");
        cluster.connection_by_command(&command).unwrap()
    };
    let client_id = || {
        let command = Command::raw("CLIENT", vals!["ID"]);
        reply(node().execute(&command))
    };
    let original = client_id();
    let result = redis.transaction_with(None, |tx| {
        tx.call("set", vals![key, "queued"])?;
        tx.execute_command(Command::raw("SET", vals![key]))
            .map(drop)
    });
    assert_throws(result, ExceptionClass::AbortedMultiExec, "");
    assert!(!node().is_connected());

    assert_same(&"original".into(), &get(key));
    assert_ne!(original, client_id());
    assert_same(&Value::Null, &get("{failed-discard}missing"));
    assert_text("OK", &reply(redis.call("set", vals![key, "after-abort"])));
    assert_same(&"after-abort".into(), &get(key));
    redis.disconnect();
    for node in &nodes {
        let acl = node.container("acl").unwrap();
        reply(acl.call("delUser", vals!["no_discard"]));
    }
}

/// The client of a connected test with Sentinels; `None` without them.
fn sentinel_client(parameters: &[(&str, Value)]) -> Option<Client> {
    let endpoints = address("REDIS_SENTINEL_ENDPOINTS")?;
    let sentinels = endpoints.split(',').map(|e| format!("tcp://{e}").into());
    let options = assoc(&[
        ("replication", "sentinel".into()),
        ("service", SERVICE.into()),
        ("parameters", assoc(parameters).into()),
    ]);
    Some(Client::new(&list(sentinels.collect()), &options.into()).unwrap())
}

#[track_caller]
fn sets_and_gets(client: &Client, key: &str, value: &str) {
    reply(client.call("set", vals![key, value]));
    assert_same(&value.into(), &reply(client.call("get", vals![key])));
}

#[test]
fn testSentinelReplicationConnection() {
    let Some(client) = sentinel_client(&[]) else {
        return;
    };
    reply(client.call("flushdb", Vec::new()));
    let sentinel = client.connection().as_sentinel().expect("Sentinels");
    assert!(sentinel.master().unwrap().expect("a master").is_connected());
}

#[test]
fn testSentinelReplicationDiscoversReplicasReportedBySentinel() {
    let Some(client) = sentinel_client(&[]) else {
        return;
    };
    let sentinel = client.connection().as_sentinel().expect("Sentinels");
    let command = Command::raw("SENTINEL", vals!["slaves", SERVICE]);
    let reported = sentinel.sentinel_connection().unwrap().execute(&command);
    let reported = reply(reported);
    let part = |replica: &PhpArray, name: &str| {
        let part = replica.get(&Key::from(name)).and_then(Value::to_php_string);
        part.expect("ip and port").to_string_lossy().into_owned()
    };
    let reported = reported
        .as_array()
        .expect("an array")
        .values()
        .map(|replica| {
            let replica = replica.as_array().expect("an array");
            let replica = array_to_dictionary(replica, None, false).unwrap();
            format!("{}:{}", part(&replica, "ip"), part(&replica, "port"))
        });
    let mut reported: Vec<String> = reported.collect();
    let replicas = sentinel.slaves().unwrap();
    let mut discovered: Vec<String> = replicas.iter().map(|node| node.id()).collect();
    reported.sort();
    discovered.sort();
    assert_ne!(reported, [] as [std::string::String; 0]);
    assert_eq!(reported, discovered);
}

#[test]
fn testSentinelReplicationConnectionWithResp3() {
    let Some(client) = sentinel_client(&[("protocol", 3.into())]) else {
        return;
    };
    let sentinel = client.connection().as_sentinel().expect("Sentinels");
    assert!(!sentinel.slaves().unwrap().is_empty());
    sets_and_gets(
        &client,
        "sentinel_resp3_test_key",
        "sentinel_resp3_test_value",
    );
}

#[test]
fn testConnectToSentinelAndExecuteCommands() {
    let Some(client) = sentinel_client(&[]) else {
        return;
    };
    assert_text("PONG", &reply(client.call("ping", Vec::new())));
    sets_and_gets(&client, "sentinel_test_key", "sentinel_test_value");
}
