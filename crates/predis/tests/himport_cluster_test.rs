//! The connected tests of `HIMPORT` that look at the nodes of a cluster.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/HIMPORT_Test.php

use std::collections::BTreeMap;

use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use php2rs_predis_predis::connection::SharedNode;
use php2rs_predis_predis::retry::{NoBackoff, Retry};
use php2rs_predis_predis::{Client, Command, ExceptionClass};

use crate::support::{assert_same, assert_throws, assoc, cluster_client, list, reply, vals};

const KEY: &str = "shared:{a}";

/// The node that owns `key`.
fn owner(redis: &Client, key: &str) -> SharedNode {
    let arguments = vals!["SET", key, "shared", "placeholder"];
    let command = Command::create("himport", arguments).unwrap();
    let cluster = redis.connection().as_cluster().expect("a cluster");
    cluster.connection_by_command(&command).unwrap()
}

/// `$node->executeCommand(RawCommand::create('HIMPORT', ...))`.
fn himport(node: &SharedNode, arguments: Vec<Value>) {
    let command = Command::raw("HIMPORT", arguments);
    node.execute(&command).unwrap();
}

/// The names of the session commands of each master.
fn session_commands(redis: &Client) -> Vec<Vec<String>> {
    let cluster = redis.connection().as_cluster().expect("a cluster");
    let names = |node: &SharedNode| {
        let commands = node.session_commands().into_iter();
        commands.map(|(name, _)| name).collect()
    };
    cluster.nodes().unwrap().iter().map(names).collect()
}

fn registered(redis: &Client) -> Vec<String> {
    let all = redis.options().himport().unwrap().registry().all();
    let name = |name: &Key| {
        name.to_value()
            .to_php_string()
            .unwrap()
            .to_string_lossy()
            .into_owned()
    };
    all.iter().map(|(key, _)| name(key)).collect()
}

#[track_caller]
fn assert_ok(response: &Value) {
    assert_eq!("OK", response.to_php_string().unwrap().to_string_lossy());
}

/// `$redis->himport->$method(...)`.
fn call(redis: &Client, method: &str, arguments: Vec<Value>) -> Value {
    let container = redis.container("himport").unwrap();
    reply(container.call(method, arguments))
}

fn prepare(redis: &Client, name: &str, fields: Vec<Value>) {
    assert_ok(&call(redis, "prepare", vec![name.into(), list(fields)]));
}

fn set(redis: &Client, key: &str, values: Vec<Value>) {
    let arguments = vec![key.into(), "shared".into(), list(values)];
    assert_ok(&call(redis, "set", arguments));
}

#[track_caller]
fn assert_name(redis: &Client, key: &str, name: &str) {
    assert_same(&name.into(), &reply(redis.call("hget", vals![key, "name"])));
}

#[test]
fn testClusterFansOutPrepareToEveryMasterAndPinsPerNode() {
    let Some((_lock, redis, _)) = cluster_client(&[]) else {
        return;
    };
    prepare(&redis, "shared", vals!["name", "email", "age"]);
    let masters = session_commands(&redis);
    assert!(masters.len() > 1);
    for commands in masters {
        assert!(commands.contains(&"himport:shared".to_owned()));
    }
}

#[test]
fn testClusterPerNodeStateWithoutAutoPrepareErrorsOnlyWhereMissing() {
    let Some((_lock, _, server)) = cluster_client(&[]) else {
        return;
    };
    let options = Value::Array(assoc(&[("auto_prepare", false.into())]));
    let options = assoc(&[("himport", options)]);
    let redis = server.client_with(&PhpArray::new(), &options);
    prepare(&redis, "shared", vals!["name"]);

    let mut by_node = BTreeMap::new();
    for tag in 'a'..='p' {
        let key = format!("shared:{{{tag}}}");
        let node = owner(&redis, &key);
        let parameters = node.connection_parameters().expect("an address");
        let port = parameters.string("port").expect("a port");
        by_node.entry(port).or_insert((node, key));
    }
    let mut nodes = by_node.into_values();
    let (victim, lost) = nodes.next().expect("a master");
    let (_, kept) = nodes.next().expect("another master");
    himport(&victim, vals!["DISCARD", "shared"]);

    let container = redis.container("himport").unwrap();
    let arguments = vec![lost.into(), "shared".into(), list(vals!["alice"])];
    assert_throws(
        container.call("set", arguments),
        ExceptionClass::Server,
        "no such fieldset",
    );
    set(&redis, &kept, vals!["bob"]);
    assert_name(&redis, &kept, "bob");
}

#[test]
fn testClusterAutoPrepareRecoversOnNodeMissingFieldset() {
    let retry = Value::new_object(Retry::new(NoBackoff, 1));
    let Some((_lock, redis, _)) = cluster_client(&[("retry", retry)]) else {
        return;
    };
    prepare(&redis, "shared", vals!["name"]);
    himport(&owner(&redis, KEY), vals!["DISCARD", "shared"]);
    set(&redis, KEY, vals!["carol"]);
    assert_name(&redis, KEY, "carol");
}

#[test]
fn testClusterMultiplePreparesAndDiscardManageStatePerNode() {
    let Some((_lock, redis, _)) = cluster_client(&[]) else {
        return;
    };
    prepare(&redis, "fs1", vals!["a"]);
    prepare(&redis, "fs2", vals!["b"]);
    assert_eq!(vec!["fs1", "fs2"], registered(&redis));
    for commands in session_commands(&redis) {
        assert_eq!(vec!["himport:fs1", "himport:fs2"], commands);
    }
    assert_same(&1.into(), &call(&redis, "discard", vals!["fs1"]));
    assert_eq!(vec!["fs2"], registered(&redis));
    for commands in session_commands(&redis) {
        assert_eq!(vec!["himport:fs2"], commands);
    }
    assert_same(&1.into(), &call(&redis, "discardAll", Vec::new()));
    assert_eq!(registered(&redis), [] as [std::string::String; 0]);
    assert!(session_commands(&redis).iter().all(Vec::is_empty));
}

#[test]
fn testClusterContainerSetUsesFieldsetPreloadedOnOwningNode() {
    let Some((_lock, redis, _)) = cluster_client(&[]) else {
        return;
    };
    let fields = vals!["PREPARE", "shared", "name", "age"];
    himport(&owner(&redis, KEY), fields);
    assert_eq!(registered(&redis), [] as [std::string::String; 0]);
    set(&redis, KEY, vals!["dave", "44"]);
    assert_name(&redis, KEY, "dave");
}
