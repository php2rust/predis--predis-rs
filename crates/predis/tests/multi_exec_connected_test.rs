//! Port of tests/Predis/Transaction/MultiExecTest.php: the tests with a
//! server or a redis-cluster, but for the oldest ones of `multi_exec_test`.
//!
//! Upstream: predis/predis tests/Predis/Transaction/MultiExecTest.php

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::command::Command;
use php2rs_predis_predis::connection::replication::SentinelReplication;
use php2rs_predis_predis::connection::{Factory, Node, NodeConnection as _};
use php2rs_predis_predis::replication::ReplicationStrategy;
use php2rs_predis_predis::retry::{NoBackoff, Retry};
use php2rs_predis_predis::transaction::MultiExec;
use php2rs_predis_predis::{Client, Exception, ExceptionClass, Options, Response};
use rstest::rstest;

use crate::fake_connection::FakeNode;
use crate::mock_connection::Shared;
use crate::support::{
    Server, another_client, assert_throws, assoc, client, client_with, cluster_client, list, reply,
    server_parameters, vals,
};

const LOST: &str = "The connection holding the transaction was lost.";
const DIFFERENT_SLOTS: &str = "To be able to execute a transaction against cluster, all commands should operate on the same hash slot";

type Transaction<'c> = MultiExec<'c, Client>;
type Replies = Option<Vec<Response>>;

fn call(client: &Client, id: &str, arguments: Vec<Value>) -> Value {
    reply(client.call(id, arguments))
}

/// `assertEquals(['OK', ...], $responses)`.
#[track_caller]
fn assert_ok(count: usize, responses: Result<Replies, Exception>) {
    let responses = responses.unwrap().unwrap().into_iter();
    let responses: Vec<_> = responses.map(|response| response.to_value()).collect();
    assert_eq!(vec![Value::from("OK"); count], responses);
}

fn set(tx: &mut Transaction<'_>, key: &str, value: &str) -> Result<(), Exception> {
    tx.call("set", vals![key, value]).map(|_| ())
}

/// A client of the node that has the slot of `key`.
fn node_client(client: &Client, key: &str) -> Client {
    let command = client.create_command("GET", vals![key]).unwrap();
    let cluster = client.connection().as_aggregate().unwrap();
    let node = cluster.connection_by_command(&command).unwrap();
    Server::One(node.id()).client(&PhpArray::new())
}

fn watching(key: &str) -> PhpArray {
    assoc(&[("cas", Value::Bool(true)), ("watch", key.into())])
}

#[rstest]
fn testClusterQueueErrorLeavesConnectionUsable(#[values(false, true)] is_persistent: bool) {
    let parameters = [("persistent", Value::Bool(is_persistent))];
    let Some((_lock, redis, server)) = cluster_client(&parameters) else {
        return;
    };
    let (key, missing) = ("{abort}value", "{abort}missing");
    call(&redis, "set", vals![key, "original"]);
    let result = redis.transaction_with(None, |tx| {
        set(tx, key, "queued")?;
        let command = Command::raw("NOSUCHCMD", vals![key]);
        tx.execute_command(command).map(|_| ())
    });
    assert_throws(result, ExceptionClass::AbortedMultiExec, "");
    assert_eq!(Value::from("original"), call(&redis, "get", vals![key]));
    assert_eq!(Value::Null, call(&redis, "get", vals![missing]));
    call(&redis, "set", vals![key, "after-abort"]);
    let next = server.client(&assoc(&parameters));
    assert_eq!(Value::from("after-abort"), call(&next, "get", vals![key]));
    assert_eq!(Value::Null, call(&next, "get", vals![missing]));
    redis.disconnect();
}

#[test]
fn testClusterServerErrorReachesTheCallerWithoutRetrying() {
    let Some((_lock, redis, _)) = cluster_client(&[]) else {
        return;
    };
    let key = "{p1}value";
    call(&redis, "set", vals![key, "original"]);
    let mut calls = 0;
    let options = assoc(&[("retry", 2.into())]);
    let result = redis.transaction_with(Some(&options), |tx| {
        calls += 1;
        set(tx, key, "queued")?;
        tx.call("mget", vals![key, "{p1-other}value"]).map(|_| ())
    });
    assert_throws(result, ExceptionClass::AbortedMultiExec, "CROSSSLOT");
    assert_eq!(1, calls);
    assert_eq!(Value::from("original"), call(&redis, "get", vals![key]));
    assert_ok(1, redis.transaction_with(None, |tx| set(tx, key, "after")));
    assert_eq!(Value::from("after"), call(&redis, "get", vals![key]));
}

#[test]
fn testClusterWatchConflictIsStillRetried() {
    let Some((_lock, redis, server)) = cluster_client(&[]) else {
        return;
    };
    let other = server.client(&PhpArray::new());
    let key = "{p1}watched";
    call(&redis, "set", vals![key, "original"]);
    let mut calls = 0;
    let mut options = watching(key);
    options.insert("retry", Value::Int(1));
    let responses = redis.transaction_with(Some(&options), |tx| {
        tx.call("get", vals![key])?;
        calls += 1;
        if calls == 1 {
            call(&other, "set", vals![key, "changed"]);
        }
        set(tx.multi()?, key, "committed")
    });
    assert_ok(1, responses);
    assert_eq!(2, calls);
    assert_eq!(Value::from("committed"), call(&redis, "get", vals![key]));
}

#[test]
fn testClusterSlotErrorCaughtInsideBlockCommitsNothing() {
    let Some((_lock, redis, _)) = cluster_client(&[]) else {
        return;
    };
    let result = redis.transaction_with(None, |tx| {
        set(tx, "{a}foo", "bar")?;
        let result = set(tx, "{b}foo", "bar");
        assert_throws(result, ExceptionClass::AbortedMultiExec, DIFFERENT_SLOTS);
        Ok(())
    });
    assert_throws(result, ExceptionClass::Server, "EXECABORT");
    assert_eq!(Value::Null, call(&redis, "get", vals!["{a}foo"]));
}

/// The id of the client's connection: `CLIENT ID`.
fn client_id(client: &Client) -> Value {
    call(client, "client", vals!["ID"])
}

#[test]
fn testClusterLostConnectionAfterWatchFailsUntilDiscard() {
    let Some((_lock, redis, _)) = cluster_client(&[]) else {
        return;
    };
    let key = "{cas}foo";
    call(&redis, "set", vals![key, "original"]);
    let command = redis.create_command("GET", vals![key]).unwrap();
    let cluster = redis.connection().as_aggregate().unwrap();
    let node = cluster.connection_by_command(&command).unwrap();
    let admin = node_client(&redis, key);
    let id = reply(node.execute(&Command::raw("CLIENT", vals!["ID"])));
    let options = watching(key);
    let mut tx = MultiExec::new(&redis, Some(&options)).unwrap();
    tx.call("get", vals![key]).unwrap();
    call(&admin, "set", vals![key, "changed"]);
    call(&admin, "client", vals!["KILL", "ID", id]);
    assert!(tx.call("get", vals![key]).unwrap_err().is_communication());
    tx.multi().unwrap();
    set(&mut tx, key, "original, then the transaction").unwrap();
    assert_throws(tx.execute(), ExceptionClass::Connection, LOST);
    assert_eq!(Value::from("changed"), call(&admin, "get", vals![key]));
    let tx = tx.discard().unwrap();
    tx.call("incr", vals!["{cas}counter"]).unwrap();
    let expected = Some(vec![Response::Value(Value::Int(1))]);
    assert_eq!(expected, tx.execute().unwrap());
}

#[test]
fn testClusterIntegrationServerErrorCaughtBeforeMultiKeepsTheWatch() {
    let Some((_lock, redis, _)) = cluster_client(&[]) else {
        return;
    };
    let (key, hash) = ("{cas}foo", "{cas}hash");
    call(&redis, "set", vals![key, "original"]);
    call(&redis, "hset", vals![hash, "field", "value"]);
    let other = node_client(&redis, key);
    let result = redis.transaction_with(Some(&watching(key)), |tx| {
        let result = tx.call("get", vals![hash]);
        assert_throws(result, ExceptionClass::Server, "WRONGTYPE");
        call(&other, "set", vals![key, "changed"]);
        set(tx.multi()?, key, "overwritten")
    });
    let message = "The current transaction has been aborted by the server.";
    assert_throws(result, ExceptionClass::AbortedMultiExec, message);
    assert_eq!(Value::from("changed"), call(&redis, "get", vals![key]));
}

#[test]
fn testClusterIntegrationServerErrorEscapingTheBlockUnwatchesTheKeys() {
    let Some((_lock, redis, _)) = cluster_client(&[]) else {
        return;
    };
    let (key, hash) = ("{cas}foo", "{cas}hash");
    call(&redis, "hset", vals![hash, "field", "value"]);
    let other = node_client(&redis, key);
    let result = redis.transaction_with(Some(&watching(key)), |tx| {
        tx.call("get", vals![hash]).map(|_| ())
    });
    assert_throws(result, ExceptionClass::Server, "WRONGTYPE");
    call(&other, "set", vals![key, "changed"]);
    assert_ok(
        1,
        redis.transaction_with(None, |tx| set(tx, "{cas}bar", "baz")),
    );
}

#[test]
fn testClusterCasReadsValueBeforeMulti() {
    let Some((_lock, redis, _)) = cluster_client(&[]) else {
        return;
    };
    let key = "{cas}counter";
    call(&redis, "set", vals![key, "7"]);
    let responses = redis.transaction_with(Some(&watching(key)), |tx| {
        let current = tx.call("get", vals![key])?;
        assert_eq!(Some(Response::Value("7".into())), current);
        set(tx.multi()?, key, "8")
    });
    assert_ok(1, responses);
    assert_eq!(Value::from("8"), call(&redis, "get", vals![key]));
    assert_eq!(Value::Null, call(&redis, "get", vals!["{cas}missing"]));
}

#[rstest]
#[case::php_error(ExceptionClass::TypeError, "Invalid callback argument")]
#[case::server_error(ExceptionClass::Server, "ERR simulated failure")]
#[case::connection_error(ExceptionClass::Connection, "Connection lost")]
fn testClusterCasBlockExceptionLeavesConnectionUsable(
    #[case] class: ExceptionClass,
    #[case] message: &str,
) {
    let Some((_lock, redis, _)) = cluster_client(&[]) else {
        return;
    };
    let key = "{cas}counter";
    call(&redis, "set", vals![key, "7"]);
    let result = redis.transaction_with(Some(&watching(key)), |tx| {
        set(tx.multi()?, key, "queued")?;
        Err(Exception::new(class, message))
    });
    assert_throws(result, class, message);
    assert_eq!(Value::from("7"), call(&redis, "get", vals![key]));
    assert_eq!(Value::Null, call(&redis, "get", vals!["{cas}missing"]));
    call(&redis, "set", vals![key, "after-error"]);
    assert_eq!(Value::from("after-error"), call(&redis, "get", vals![key]));
}

#[rstest]
fn testIntegrationQueueErrorWithFluentInterfaceLeavesConnectionUsable(
    #[values(false, true)] is_persistent: bool,
) {
    let parameters = [("persistent", Value::Bool(is_persistent))];
    let Some((_lock, client)) = client_with(&parameters, &[]) else {
        return;
    };
    call(&client, "set", vals!["foo", "original"]);
    let mut tx = MultiExec::new(&client, None).unwrap();
    set(&mut tx, "foo", "queued").unwrap();
    let result = tx.execute_command(Command::raw("SET", vals!["foo"]));
    let message = "ERR wrong number of arguments";
    assert_throws(result, ExceptionClass::AbortedMultiExec, message);
    assert_eq!(Value::from("original"), call(&client, "get", vals!["foo"]));
    call(&client, "set", vals!["foo", "after-abort"]);
    let next = another_client(&parameters, &[]);
    assert_eq!(Value::from("after-abort"), call(&next, "get", vals!["foo"]));
    client.disconnect();
}

#[test]
fn testIntegrationDiscardAfterExecLeavesConnectionUsable() {
    let Some((_lock, client)) = client() else {
        return;
    };
    call(&client, "set", vals!["foo", "bar"]);
    let mut tx = MultiExec::new(&client, None).unwrap();
    set(&mut tx, "baz", "qux").unwrap();
    tx.call("incr", vals!["foo"]).unwrap();
    let message = "ERR value is not an integer";
    assert_throws(tx.execute(), ExceptionClass::Server, message);
    assert_eq!(None, tx.discard().unwrap().execute().unwrap());
    assert!(client.is_connected());
    assert_eq!(Value::from("qux"), call(&client, "get", vals!["baz"]));
    set(&mut tx, "baz", "quux").unwrap();
    assert_ok(1, tx.execute());
    assert_eq!(Value::from("quux"), call(&client, "get", vals!["baz"]));
}

fn acl(admin: &Client, arguments: Vec<Value>) {
    let command = Command::raw("ACL", arguments);
    reply(admin.execute_command(&command));
}

#[test]
fn testIntegrationDiscardAfterRejectedMultiLeavesConnectionUsable() {
    let Some((_lock, admin)) = client() else {
        return;
    };
    let user = "predis-multi-denied";
    acl(
        &admin,
        vals![
            "SETUSER", user, "reset", "on", ">secret", "~*", "+@all", "-multi"
        ],
    );
    let parameters = [("username", user.into()), ("password", "secret".into())];
    let client = another_client(&parameters, &[]);
    call(&client, "set", vals!["foo", "bar"]);
    let id = client_id(&client);
    let options = watching("foo");
    let mut tx = MultiExec::new(&client, Some(&options)).unwrap();
    tx.call("get", vals!["foo"]).unwrap();
    assert_throws(tx.multi().map(|_| ()), ExceptionClass::Server, "NOPERM");
    tx.discard().unwrap();
    call(&admin, "set", vals!["foo", "baz"]);
    acl(&admin, vals!["SETUSER", user, "+multi"]);
    assert_counts(&client);
    assert_eq!(id, client_id(&client));
    acl(&admin, vals!["DELUSER", user]);
}

/// `assertSame([1], $client->transaction()->incr('counter')->execute())`.
#[track_caller]
fn assert_counts(client: &Client) {
    let responses =
        client.transaction_with(None, |tx| tx.call("incr", vals!["counter"]).map(|_| ()));
    let expected = Some(vec![Response::Value(Value::Int(1))]);
    assert_eq!(expected, responses.unwrap());
}

/// The server of `REDIS_SERVER_HOST` as the master that a sentinel names.
fn sentinel_client() -> Client {
    let parameters = server_parameters(&[]).unwrap();
    let part = |name| parameters.get(name).cloned().unwrap();
    let master = list(vec![part("host"), part("port")]);
    let mut factory = Factory::new();
    factory.set_default_parameters(assoc(&[("database", part("database"))]));
    let sentinel = FakeNode::with_parameters(parameters.clone());
    sentinel.on_execute(move |command| {
        let subcommand = command.argument(0).and_then(Value::as_string);
        let is_master = subcommand.unwrap().as_bytes() == b"get-master-addr-by-name";
        let none = || list(Vec::new());
        Ok(Response::Value(if is_master {
            master.clone()
        } else {
            none()
        }))
    });
    let replication = SentinelReplication::new(
        "svc",
        vec![Node::from(sentinel.shared().unwrap())],
        Shared::new(factory),
        ReplicationStrategy::new(),
    );
    Client::from_connection(Shared::new(replication), Options::default())
}

#[rstest]
#[case::testIntegrationLostConnectionInsideBlockIsNotRetried(false)]
#[case::testSentinelLostConnectionInsideBlockIsNotRetried(true)]
fn a_connection_lost_inside_the_block_is_not_retried(#[case] is_sentinel: bool) {
    let Some((_lock, admin)) = client() else {
        return;
    };
    let client = if is_sentinel {
        sentinel_client()
    } else {
        another_client(&[("retry", retries())], &[])
    };
    let id = client_id(&client);
    let result = client.transaction_with(None, |tx| {
        set(tx, "foo", "bar")?;
        call(&admin, "client", vals!["KILL", "ID", id.clone()]);
        tx.call("incr", vals!["counter"]).map(|_| ())
    });
    assert!(result.unwrap_err().is_communication());
    assert_eq!(Value::Null, call(&admin, "get", vals!["foo"]));
    assert_eq!(Value::Null, call(&admin, "get", vals!["counter"]));
    assert_counts(&client);
}

/// `new Retry(new NoBackoff(), 3)`.
fn retries() -> Value {
    Value::new_object(Retry::new(NoBackoff, 3))
}

#[rstest]
#[case::testIntegrationLostConnectionAfterWatchFailsUntilDiscard(false)]
#[case::testSentinelLostConnectionAfterWatchFailsUntilDiscard(true)]
fn a_connection_lost_after_watch_fails_until_discard(#[case] is_sentinel: bool) {
    let Some((_lock, admin)) = client() else {
        return;
    };
    let client = if is_sentinel {
        sentinel_client()
    } else {
        another_client(&[("retry", retries())], &[])
    };
    call(&client, "set", vals!["foo", "original"]);
    let id = client_id(&client);
    let options = watching("foo");
    let mut tx = MultiExec::new(&client, Some(&options)).unwrap();
    tx.call("get", vals!["foo"]).unwrap();
    call(&admin, "set", vals!["foo", "changed"]);
    call(&admin, "client", vals!["KILL", "ID", id]);
    assert!(tx.multi().unwrap_err().is_communication());
    let result = set(&mut tx, "foo", "original, then the transaction");
    assert_throws(result, ExceptionClass::Connection, LOST);
    assert_eq!(Value::from("changed"), call(&admin, "get", vals!["foo"]));
    let tx = tx.discard().unwrap();
    tx.call("incr", vals!["counter"]).unwrap();
    let expected = Some(vec![Response::Value(Value::Int(1))]);
    assert_eq!(expected, tx.execute().unwrap());
}

#[test]
fn testIntegrationServerErrorEscapingTheBlockUnwatchesTheKeys() {
    let Some((_lock, redis)) = client() else {
        return;
    };
    let other = another_client(&[], &[]);
    call(&redis, "hset", vals!["hash", "field", "value"]);
    let result = redis.transaction_with(Some(&watching("foo")), |tx| {
        tx.call("get", vals!["hash"]).map(|_| ())
    });
    assert_throws(result, ExceptionClass::Server, "WRONGTYPE");
    call(&other, "set", vals!["foo", "changed"]);
    assert_ok(1, redis.transaction_with(None, |tx| set(tx, "bar", "baz")));
}

#[test]
fn testIntegrationRetriesTransactionAbortedByWatch() {
    let Some((_lock, client1)) = client() else {
        return;
    };
    let client2 = another_client(&[], &[]);
    let mut attempts = 0;
    let mut options = watching("sentinel");
    options.insert("retry", Value::Int(1));
    let responses = client1.transaction_with(Some(&options), |tx| {
        tx.call("get", vals!["sentinel"])?;
        attempts += 1;
        if attempts == 1 {
            call(&client2, "set", vals!["sentinel", "client2"]);
        }
        set(tx.multi()?, "sentinel", "client1")
    });
    assert_eq!(2, attempts);
    assert_ok(1, responses);
    let value = call(&client2, "get", vals!["sentinel"]);
    assert_eq!(Value::from("client1"), value);
}

fn set_all(tx: &mut Transaction<'_>, keys: [&str; 3]) -> Result<(), Exception> {
    keys.iter().try_for_each(|key| set(tx, key, "value"))
}

const SAME_SLOT: [&str; 3] = ["{foo}foo", "{foo}bar", "{foo}baz"];

fn watching_all(keys: [&str; 3]) -> PhpArray {
    let keys = keys.map(Value::from).to_vec();
    assoc(&[("cas", Value::Bool(true)), ("watch", list(keys))])
}

#[test]
fn testExecutesTransactionAgainstCluster() {
    let Some((_lock, redis, _)) = cluster_client(&[]) else {
        return;
    };
    assert_ok(3, redis.transaction_with(None, |tx| set_all(tx, SAME_SLOT)));
}

#[test]
fn testThrowsExceptionOnDifferentHashSlots() {
    let Some((_lock, redis, _)) = cluster_client(&[]) else {
        return;
    };
    let keys = ["foo_bar_baz", "{foo}bar", "{foo}baz"];
    let result = redis.transaction_with(None, |tx| set_all(tx, keys));
    assert_throws(result, ExceptionClass::AbortedMultiExec, DIFFERENT_SLOTS);
}

#[test]
fn testExecutesCASTransactionAgainstCluster() {
    let Some((_lock, redis, _)) = cluster_client(&[]) else {
        return;
    };
    let options = watching_all(SAME_SLOT);
    let block = |tx: &mut Transaction<'_>| set_all(tx.multi()?, SAME_SLOT);
    assert_ok(3, redis.transaction_with(Some(&options), block));
}

#[test]
fn testUNWATCHCurrentlyWATCHedKeys() {
    let Some((_lock, redis, _)) = cluster_client(&[]) else {
        return;
    };
    let options = watching_all(SAME_SLOT);
    let responses = redis.transaction_with(Some(&options), |tx| {
        set_all(tx.multi()?, SAME_SLOT)?;
        tx.unwatch().map(|_| ())
    });
    assert_ok(4, responses);
}

#[test]
fn testThrowsExceptionOnWATCHedKeysPointsToDifferentSlots() {
    let Some((_lock, redis, _)) = cluster_client(&[]) else {
        return;
    };
    let options = watching_all(["foo_bar_baz", "{foo}bar", "{foo}baz"]);
    let block = |tx: &mut Transaction<'_>| set_all(tx.multi()?, SAME_SLOT);
    let result = redis.transaction_with(Some(&options), block);
    let message = "WATCHed keys should point to the same hash slot";
    assert_throws(result, ExceptionClass::Transaction, message);
}

#[test]
fn testThrowsExceptionOnTransactionContextPointsToDifferentSlots() {
    let Some((_lock, redis, _)) = cluster_client(&[]) else {
        return;
    };
    let options = watching_all(SAME_SLOT);
    let keys = ["{foo}foo", "{foo}bar", "foo_bar_baz"];
    let block = |tx: &mut Transaction<'_>| set_all(tx.multi()?, keys);
    let result = redis.transaction_with(Some(&options), block);
    assert_throws(result, ExceptionClass::AbortedMultiExec, DIFFERENT_SLOTS);
}
