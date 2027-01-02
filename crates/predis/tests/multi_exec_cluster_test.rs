//! Port of tests/Predis/Transaction/MultiExecTest.php: transactions on a
//! redis-cluster whose nodes are mocks.
//!
//! Upstream: predis/predis tests/Predis/Transaction/MultiExecTest.php

use std::sync::Mutex;

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::cluster::RedisStrategy;
use php2rs_predis_predis::command::Command;
use php2rs_predis_predis::connection::cluster::RedisCluster;
use php2rs_predis_predis::connection::{
    AggregateConnection as _, Factory, FactoryInterface as _, Initializer, NodeConnection as _,
};
use php2rs_predis_predis::transaction::MultiExec;
use php2rs_predis_predis::{
    Client, Exception, ExceptionClass, Options, Parameters, Response, Status,
};
use rstest::rstest;

use crate::fake_connection::{FakeAggregate, FakeNode, Kind, Slots};
use crate::mock_connection::Shared;
use crate::multi_exec_failures_test::wrong_type_callback;
use crate::multi_exec_test::{error, execute_callback, ids, log, queued, strings};
use crate::support::{Counter, assert_throws, assoc, list, vals};

const PREVIOUS_ERRORS: &str = "EXECABORT Transaction discarded because of previous errors.";
const LOST: &str = "The connection holding the transaction was lost.";
const OOM: &str = "OOM command not allowed when used memory > 'maxmemory'.";

type Transaction<'c> = MultiExec<'c, Client>;

fn ok() -> Response {
    Response::Status(Status::new("OK"))
}

/// The client of `getMockedClusterTransaction($callback, ..., $clientOpts)`.
pub fn mocked_cluster_client(
    callback: impl FnMut(&Command) -> Result<Response, Exception> + Send + 'static,
    options: &[(&str, Value)],
) -> Client {
    let node = FakeNode::new();
    node.set_connected();
    node.on_execute(callback);
    let slots = Slots::Redis(RedisStrategy::new());
    let cluster = FakeAggregate::holding(Kind::Cluster, &node, slots);
    Client::from_connection(cluster.connection(), Options::new(&assoc(options)))
}

fn watching(key: Value) -> PhpArray {
    assoc(&[("cas", Value::Bool(true)), ("watch", key)])
}

/// `$tx->set($key, 'bar')`.
fn set(tx: &mut Transaction<'_>, key: &str) -> Result<(), Exception> {
    tx.call("set", vals![key, "bar"]).map(|_| ())
}

/// `$tx->get($key)`.
fn get(tx: &mut Transaction<'_>, key: &str) -> Result<(), Exception> {
    tx.call("get", vals![key]).map(|_| ())
}

#[track_caller]
fn assert_different_slots(result: Result<(), Exception>) {
    assert_throws(result, ExceptionClass::AbortedMultiExec, "same hash slot");
}

#[test]
fn testClusterWatchAppliesKeyPrefix() {
    let log = log();
    let callback = execute_callback(Some(list(vals!["bar"])), &log);
    let client = mocked_cluster_client(callback, &[("prefix", "prefix:".into())]);
    let options = assoc(&[("cas", Value::Bool(true))]);
    let result = client.transaction_with(Some(&options), |tx| {
        tx.watch("{a}foo".into())?;
        get(tx.multi()?, "{a}foo")
    });
    result.unwrap();
    let log = log.lock().unwrap();
    assert_eq!(vec!["WATCH"], ids(&log.cas));
    let expected = PhpArray::list(vals!["prefix:{a}foo"]);
    assert_eq!(&expected, log.cas[0].arguments());
    assert_eq!(&expected, log.commands[1].arguments());
}

#[test]
fn testClusterSlotErrorWithFluentInterfaceAbortsTransaction() {
    let log = log();
    let callback = execute_callback(Some(list(vals!["OK"])), &log);
    let client = mocked_cluster_client(callback, &[]);
    let mut tx = MultiExec::new(&client, None).unwrap();
    set(&mut tx, "{a}foo").unwrap();
    assert_different_slots(set(&mut tx, "{b}foo"));
    assert_throws(
        set(&mut tx, "{a}baz"),
        ExceptionClass::AbortedMultiExec,
        "The transaction has already been aborted",
    );
    set(tx.discard().unwrap(), "{a}baz").unwrap();
    assert_eq!(Some(strings(&["OK"])), tx.execute().unwrap());
    let log = log.lock().unwrap();
    assert_eq!(vec!["MULTI", "SET", "EXEC"], ids(&log.commands));
}

#[test]
fn testClusterSlotErrorCaughtInsideBlockAbortsExec() {
    let log = log();
    let callback = execute_callback(Some(list(vals!["OK"])), &log);
    let client = mocked_cluster_client(callback, &[]);
    let result = client.transaction_with(None, |tx| {
        set(tx, "{a}foo")?;
        assert_different_slots(set(tx, "{b}foo"));
        Ok(())
    });
    assert_throws(result, ExceptionClass::Server, PREVIOUS_ERRORS);
    assert_eq!(
        log.lock().unwrap().commands,
        [] as [php2rs_predis_predis::Command; 0]
    );
}

#[rstest]
#[case::testClusterSlotErrorCaughtBeforeMultiDoesNotAbortExec(true)]
#[case::testClusterSlotErrorBeforeMultiWithFluentInterfaceDoesNotAbortTransaction(false)]
fn a_slot_error_before_multi_does_not_abort(#[case] has_block: bool) {
    let log = log();
    let callback = execute_callback(Some(list(vals!["OK"])), &log);
    let client = mocked_cluster_client(callback, &[]);
    let options = watching("{a}foo".into());
    let mut tx = MultiExec::new(&client, Some(&options)).unwrap();
    let block = |tx: &mut Transaction<'_>| {
        get(tx, "{a}foo")?;
        assert_different_slots(get(tx, "{b}foo"));
        set(tx.multi()?, "{a}foo")
    };
    let responses = if has_block {
        tx.execute_with(block)
    } else {
        block(&mut tx).unwrap();
        tx.execute()
    };
    assert_eq!(Some(strings(&["OK"])), responses.unwrap());
    let log = log.lock().unwrap();
    assert_eq!(vec!["WATCH", "GET"], ids(&log.cas));
    assert_eq!(vec!["MULTI", "SET", "EXEC"], ids(&log.commands));
}

#[test]
fn testClusterExecReportsALostConnectionBeforeARejectedCommand() {
    let mut callback = execute_callback(Some(list(vals!["OK"])), &log());
    let node = FakeNode::new();
    let mut gets = 0;
    let callback = move |command: &Command| {
        gets += usize::from(command.id() == "GET");
        if command.id() == "GET" && gets == 2 {
            let class = ExceptionClass::Connection;
            return Err(Exception::communication(
                class,
                &*node,
                "Connection lost",
                0,
            ));
        }
        callback(command)
    };
    let client = mocked_cluster_client(callback, &[]);
    let options = watching("{a}foo".into());
    let mut tx = MultiExec::new(&client, Some(&options)).unwrap();
    let result = tx.execute_with(|tx| {
        get(tx, "{a}foo")?;
        let result = get(tx, "{a}foo");
        assert_throws(result, ExceptionClass::Connection, "Connection lost");
        set(tx.multi()?, "{a}foo")?;
        assert_different_slots(set(tx, "{b}foo"));
        Ok(())
    });
    assert_throws(result, ExceptionClass::Connection, LOST);
    let watched = tx.discard().unwrap().watch("{a}foo".into()).unwrap();
    assert_eq!(Response::Value(Value::Bool(true)), watched);
}

#[test]
fn testClusterServerErrorCaughtBeforeMultiKeepsTheWatch() {
    let log = log();
    let callback = execute_callback(Some(list(vals!["OK"])), &log);
    let client = mocked_cluster_client(wrong_type_callback(callback), &[]);
    let options = watching("{a}foo".into());
    let responses = client.transaction_with(Some(&options), |tx| {
        get(tx, "{a}foo")?;
        assert_throws(get(tx, "{a}hash"), ExceptionClass::Server, "WRONGTYPE");
        set(tx.multi()?, "{a}foo")
    });
    assert_eq!(Some(strings(&["OK"])), responses.unwrap());
    let log = log.lock().unwrap();
    assert_eq!(vec!["WATCH", "GET", "GET"], ids(&log.cas));
    assert_eq!(vec!["MULTI", "SET", "EXEC"], ids(&log.commands));
}

#[test]
fn testClusterCheckAndSetSendsMultiOnceAfterReads() {
    let log = log();
    let callback = execute_callback(Some(list(vals!["bar", "piyo"])), &log);
    let client = mocked_cluster_client(callback, &[]);
    let options = watching(list(vals!["{cas}foo", "{cas}hoge"]));
    let responses = client.transaction_with(Some(&options), |tx| {
        let response = tx.call("get", vals!["{cas}foo"])?;
        let expected = Some(Response::Value("DUMMY_RESPONSE".into()));
        assert_eq!(expected, response);
        tx.multi()?;
        get(tx, "{cas}foo")?;
        get(tx, "{cas}hoge")
    });
    assert_eq!(Some(strings(&["bar", "piyo"])), responses.unwrap());
    let log = log.lock().unwrap();
    assert_eq!(vec!["WATCH", "GET"], ids(&log.cas));
    assert_eq!(vec!["MULTI", "GET", "GET", "EXEC"], ids(&log.commands));
}

#[rstest]
#[case::php_error(ExceptionClass::TypeError, "Invalid callback argument")]
#[case::server_error(ExceptionClass::Server, "ERR simulated failure")]
#[case::connection_error(ExceptionClass::Connection, "Connection lost")]
fn testClusterCheckAndSetNeverLeavesMultiOpenWhenBlockThrows(
    #[case] class: ExceptionClass,
    #[case] message: &str,
) {
    let log = log();
    let callback = execute_callback(Some(list(Vec::new())), &log);
    let client = mocked_cluster_client(callback, &[]);
    let options = watching("{cas}foo".into());
    let result = client.transaction_with(Some(&options), |tx| {
        get(tx, "{cas}foo")?;
        set(tx.multi()?, "{cas}foo")?;
        Err(Exception::new(class, message))
    });
    assert_throws(result, class, message);
    let log = log.lock().unwrap();
    assert_eq!(["WATCH", "GET"], ids(&log.cas)[..2]);
    assert_eq!(log.commands, [] as [php2rs_predis_predis::Command; 0]);
}

#[test]
fn testClusterAutomaticRetryOnServerSideTransactionAbort() {
    let log = log();
    let callback = execute_callback(Some(list(vals!["bar"])), &log);
    let client = mocked_cluster_client(callback, &[]);
    let options = assoc(&[
        ("watch", list(vals!["{cas}foo", "{cas}bar"])),
        ("retry", 3.into()),
    ]);
    let mut attempts = 2;
    let responses = client.transaction_with(Some(&options), |tx| {
        get(tx, "{cas}foo")?;
        if attempts > 0 {
            attempts -= 1;
            tx.call("echo", vals!["!!ABORT!!"])?;
        }
        Ok(())
    });
    assert_eq!(Some(strings(&["bar"])), responses.unwrap());
    assert_eq!(0, attempts);
    let log = log.lock().unwrap();
    assert_eq!(vec!["WATCH"], ids(&log.cas));
    assert_eq!(vec!["MULTI", "GET", "EXEC"], ids(&log.commands));
}

/// The commands that a node was sent.
type Sent = Shared<Mutex<Vec<String>>>;

fn sent(commands: &Sent) -> Vec<String> {
    commands.lock().unwrap().clone()
}

const QUEUE_REFUSED: &[&str] = &["MULTI", "GET", "DISCARD"];
const EXEC_REFUSED: &[&str] = &["MULTI", "GET", "EXEC", "UNWATCH"];

#[rstest]
#[case::queued_command_wrong_arity(
    "GET",
    "ERR wrong number of arguments for 'get' command",
    ExceptionClass::AbortedMultiExec,
    QUEUE_REFUSED
)]
#[case::queued_command_cross_slot(
    "GET",
    "CROSSSLOT Keys in request don't hash to the same slot",
    ExceptionClass::AbortedMultiExec,
    QUEUE_REFUSED
)]
#[case::queued_command_out_of_memory("GET", OOM, ExceptionClass::AbortedMultiExec, QUEUE_REFUSED)]
#[case::queued_command_busy_script(
    "GET",
    "BUSY Redis is busy running a script. You can only call SCRIPT KILL or SHUTDOWN NOSAVE.",
    ExceptionClass::AbortedMultiExec,
    QUEUE_REFUSED
)]
#[case::exec_aborted_by_oom(
    "EXEC",
    "EXECABORT Transaction discarded because of: OOM command not allowed when used memory > 'maxmemory'.",
    ExceptionClass::Server,
    EXEC_REFUSED
)]
#[case::exec_cross_slot(
    "EXEC",
    "CROSSSLOT Keys in request don't hash to the same slot",
    ExceptionClass::Server,
    EXEC_REFUSED
)]
#[case::multi_denied(
    "MULTI",
    "NOPERM User default has no permissions to run the 'multi' command",
    ExceptionClass::Server,
    &["MULTI", "UNWATCH"]
)]
fn testClusterServerErrorIsReportedWithItsMessageWithoutRetrying(
    #[case] stage: &'static str,
    #[case] message: &'static str,
    #[case] class: ExceptionClass,
    #[case] expected: &[&str],
) {
    let commands = Sent::default();
    let noted = Shared::clone(&commands);
    let mut is_refusing = true;
    let callback = move |command: &Command| {
        noted.lock().unwrap().push(command.id().to_owned());
        Ok(match command.id() {
            id if id == stage && is_refusing => {
                is_refusing = false;
                error(message)
            }
            "MULTI" | "DISCARD" | "UNWATCH" => ok(),
            "EXEC" => Response::Value(list(vals!["bar"])),
            _ => queued(),
        })
    };
    let client = mocked_cluster_client(callback, &[]);
    let options = assoc(&[("retry", 2.into())]);
    let mut tx = MultiExec::new(&client, Some(&options)).unwrap();
    let calls = Counter::default();
    let block = |tx: &mut Transaction<'_>| {
        calls.add();
        get(tx, "{a}foo")
    };
    let error = tx.execute_with(block).unwrap_err();
    assert_eq!((class, message), (error.class, &*error.message));
    assert_eq!(1, calls.count());
    assert_eq!(expected, sent(&commands));
    commands.lock().unwrap().clear();
    let bar = Some(strings(&["bar"]));
    assert_eq!(bar, tx.execute_with(block).unwrap());
    assert_eq!(bar, tx.discard().unwrap().execute_with(block).unwrap());
    let expected = ["MULTI", "GET", "EXEC", "MULTI", "GET", "EXEC"];
    assert_eq!(expected, *sent(&commands));
}

#[test]
fn testClusterFluentTransactionReportsRejectedCommandAndCanBeReused() {
    let callback = |command: &Command| {
        Ok(match command.id() {
            "MULTI" | "DISCARD" => ok(),
            "EXEC" => Response::Value(list(vals!["bar"])),
            "SET" => error(OOM),
            _ => queued(),
        })
    };
    let client = mocked_cluster_client(callback, &[]);
    let mut tx = MultiExec::new(&client, None).unwrap();
    get(&mut tx, "{a}foo").unwrap();
    set(&mut tx, "{a}foo").unwrap();
    assert_throws(tx.execute(), ExceptionClass::AbortedMultiExec, OOM);
    get(&mut tx, "{a}foo").unwrap();
    assert_eq!(Some(strings(&["bar"])), tx.execute().unwrap());
    get(tx.discard().unwrap(), "{a}foo").unwrap();
    assert_eq!(Some(strings(&["bar"])), tx.execute().unwrap());
}

/// `getMockConnection('tcp://127.0.0.1:$port')`, and its commands.
fn node(
    port: i64,
    has_slots: bool,
    mut reply: impl FnMut(&str, &FakeNode) -> Result<Response, Exception> + Send + 'static,
) -> (Shared<FakeNode>, Sent) {
    let mut parameters = assoc(&[("host", "127.0.0.1".into()), ("port", port.into())]);
    if has_slots {
        parameters.insert("slots", Value::from("0-16383"));
    }
    let node = FakeNode::with_parameters(Parameters::new(&parameters));
    node.set_connected();
    let commands = Sent::default();
    let noted = Shared::clone(&commands);
    let this = Shared::clone(&node);
    node.on_execute(move |command| {
        noted.lock().unwrap().push(command.id().to_owned());
        reply(command.id(), &this)
    });
    (node, commands)
}

/// `getClusterNodeCallback($commands)`.
fn second_node() -> (Shared<FakeNode>, Sent) {
    node(6380, false, |id, _| {
        let all_slots = || {
            let node = list(vec!["127.0.0.1".into(), 6380.into()]);
            list(vec![list(vec![0.into(), 16383.into(), node])])
        };
        Ok(match id {
            "CLUSTER" => Response::Value(all_slots()),
            "WATCH" | "MULTI" => ok(),
            "EXEC" => Response::Value(list(vals!["bar"])),
            _ => queued(),
        })
    })
}

/// A cluster with these nodes, whose factory gives `made` one time.
fn cluster_of(nodes: &[&Shared<FakeNode>], made: Option<&Shared<FakeNode>>) -> (Client, Counter) {
    let counter = Counter::default();
    let mut factory = Factory::new();
    let (creations, made) = (counter.clone(), made.map(Shared::clone));
    let create = move |parameters: Parameters, _: &Factory| {
        creations.add();
        let port = parameters.get("port").and_then(Value::to_php_string);
        assert_eq!("6380", port.unwrap().to_string_lossy());
        let node = made.as_ref().expect("no node is made");
        Ok(node.shared().unwrap())
    };
    factory.define("tcp", Initializer::Callable(Shared::new(create)));
    let cluster = RedisCluster::new(Shared::new(factory), Parameters::default(), None, None);
    for node in nodes {
        cluster.add(node.shared().unwrap());
    }
    let client = Client::from_connection(Shared::new(cluster), Options::default());
    (client, counter)
}

/// The slot of `foo`.
fn slot() -> u16 {
    RedisStrategy::new().slot_by_key(b"foo")
}

fn get_foo(tx: &mut Transaction<'_>) -> Result<(), Exception> {
    get(tx, "foo")
}

#[test]
fn testClusterRetryReachesTheNodeTheSlotWasMovedTo() {
    let moved = format!("MOVED {} 127.0.0.1:6380", slot());
    let (seed, seed_commands) = node(6379, false, move |id, _| {
        Ok(if id == "GET" { error(&*moved) } else { ok() })
    });
    let (target, target_commands) = second_node();
    let (client, creations) = cluster_of(&[&seed], Some(&target));
    let options = assoc(&[("retry", 1.into())]);
    let responses = client.transaction_with(Some(&options), get_foo);
    assert_eq!(Some(strings(&["bar"])), responses.unwrap());
    assert_eq!(["MULTI", "GET", "DISCARD"], *sent(&seed_commands));
    let expected = ["CLUSTER", "MULTI", "GET", "EXEC"];
    assert_eq!(expected, *sent(&target_commands));
    assert_eq!(1, creations.count());
}

#[test]
fn testClusterFollowsRedirectionOfTheFirstCommand() {
    let moved = format!("MOVED {} 127.0.0.1:6380", slot());
    let (seed, seed_commands) = node(6379, false, move |_, _| Ok(error(&*moved)));
    let (target, target_commands) = second_node();
    let (client, creations) = cluster_of(&[&seed], Some(&target));
    let options = assoc(&[("watch", "foo".into())]);
    let responses = client.transaction_with(Some(&options), get_foo);
    assert_eq!(Some(strings(&["bar"])), responses.unwrap());
    assert_eq!(["WATCH"], *sent(&seed_commands));
    let expected = ["CLUSTER", "WATCH", "MULTI", "GET", "EXEC"];
    assert_eq!(expected, *sent(&target_commands));
    assert_eq!(1, creations.count());
}

#[test]
fn testClusterDoesNotFollowAskRedirectionOfTheFirstCommand() {
    let ask = format!("ASK {} 127.0.0.1:6380", slot());
    let message = ask.clone();
    let (source, source_commands) = node(6379, true, move |id, _| {
        Ok(if id == "WATCH" { error(&*ask) } else { ok() })
    });
    let (target, target_commands) = second_node();
    let (client, _) = cluster_of(&[&source, &target], None);
    let options = assoc(&[("watch", "foo".into())]);
    let result = client.transaction_with(Some(&options), |tx| set(tx, "foo"));
    assert_throws(result, ExceptionClass::Server, &message);
    assert_eq!(["WATCH", "UNWATCH"], *sent(&source_commands));
    assert_eq!(sent(&target_commands), [] as [String; 0]);
}

/// A node whose connection is lost at the command `stage`.
fn dying_node(stage: &'static str) -> (Shared<FakeNode>, Sent) {
    node(6379, true, move |id, node| {
        if id == stage {
            let class = ExceptionClass::Connection;
            return Err(Exception::communication(class, node, "Connection lost", 0));
        }
        Ok(ok())
    })
}

#[test]
fn testClusterRetriesTheFirstCommandOnConnectionFailure() {
    let (dead, dead_commands) = dying_node("MULTI");
    let (alive, alive_commands) = second_node();
    let (client, _) = cluster_of(&[&dead, &alive], None);
    let responses = client.transaction_with(None, get_foo);
    assert_eq!(Some(strings(&["bar"])), responses.unwrap());
    assert_eq!(["MULTI"], *sent(&dead_commands));
    let expected = ["CLUSTER", "MULTI", "GET", "EXEC"];
    assert_eq!(expected, *sent(&alive_commands));
}

#[test]
fn testClusterTransactionReachesAnotherNodeAfterTheFirstOneDied() {
    let (dead, dead_commands) = dying_node("GET");
    let (alive, alive_commands) = second_node();
    let (client, _) = cluster_of(&[&dead, &alive], None);
    let result = client.transaction_with(None, get_foo);
    assert_throws(result, ExceptionClass::Connection, "Connection lost");
    assert_eq!(["MULTI", "GET"], *sent(&dead_commands));
    assert_eq!(["CLUSTER"], *sent(&alive_commands));
    let responses = client.transaction_with(None, get_foo);
    assert_eq!(Some(strings(&["bar"])), responses.unwrap());
    assert_eq!(["MULTI", "GET"], *sent(&dead_commands));
    let expected = ["CLUSTER", "MULTI", "GET", "EXEC"];
    assert_eq!(expected, *sent(&alive_commands));
}
