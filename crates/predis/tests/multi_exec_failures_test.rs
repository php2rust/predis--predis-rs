//! Port of tests/Predis/Transaction/MultiExecTest.php: what a transaction
//! does after an error of the server or a lost connection.
//!
//! Upstream: predis/predis tests/Predis/Transaction/MultiExecTest.php

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::cluster::RedisStrategy;
use php2rs_predis_predis::command::Command;
use php2rs_predis_predis::connection::SharedConnection;
use php2rs_predis_predis::response::Error;
use php2rs_predis_predis::retry::ExponentialBackoff;
use php2rs_predis_predis::transaction::MultiExec;
use php2rs_predis_predis::{Client, Exception, ExceptionClass, Options, Response, Status};
use rstest::rstest;

use crate::atomic_test::{three_retries, timeouts, with_retry};
use crate::fake_connection::{FakeAggregate, FakeNode, Kind, Slots};
use crate::mock_connection::Shared;
use crate::multi_exec_cluster_test::mocked_cluster_client;
use crate::multi_exec_test::{error, execute_callback, ids, log, mocked_client, queued, strings};
use crate::support::{assert_throws, assoc, list, vals};

const ABORTED: &str = "The transaction has already been aborted";
const ARITY: &str = "ERR wrong number of arguments for 'set' command";
const BUSY: &str =
    "BUSY Redis is busy running a script. You can only call SCRIPT KILL or SHUTDOWN NOSAVE.";
const LOST: &str = "The connection holding the transaction was lost.";

type Transaction<'c> = MultiExec<'c, Client>;
type Replies = Option<Vec<Response>>;

fn status(payload: &'static str) -> Response {
    Response::Status(Status::new(payload))
}

fn client_of(connection: SharedConnection) -> Client {
    Client::from_connection(connection, Options::default())
}

/// `new RawCommand('SET', ['foo'])`.
fn wrong_set() -> Command {
    Command::raw("SET", vals!["foo"])
}

fn lost(node: &FakeNode) -> Exception {
    Exception::communication(ExceptionClass::Connection, node, "Connection lost", 0)
}

/// A server that queues `SET` and accepts the rest, but for the commands
/// that `respond` does, which gets the ids of all commands until then.
fn server(
    mut respond: impl FnMut(&Command, &[String], &FakeNode) -> Option<Result<Response, Exception>>
    + Send
    + 'static,
) -> Shared<FakeNode> {
    let node = FakeNode::new();
    node.track_connection();
    let this = Shared::clone(&node);
    let mut sent = Vec::new();
    node.on_execute(move |command| {
        sent.push(command.id().to_owned());
        respond(command, &sent, &this).unwrap_or_else(|| {
            Ok(match command.id() {
                "SET" => queued(),
                "EXEC" => Response::Value(list(vals!["OK"])),
                _ => status("OK"),
            })
        })
    });
    node
}

fn sent(node: &FakeNode) -> Vec<String> {
    node.commands("executeCommand")
}

/// `$tx->set('foo', 'bar')->execute()`.
fn set_and_execute(tx: &mut Transaction<'_>) -> Result<Replies, Exception> {
    tx.call("set", vals!["foo", "bar"])?;
    tx.execute()
}

/// The replies of `EXEC` for one `SET`.
#[expect(clippy::unnecessary_wraps, reason = "what a transaction gives")]
fn one_ok() -> Replies {
    Some(strings(&["OK"]))
}

#[test]
fn testUnwatchReleasesTheConnectionOfTheTransaction() {
    let node = FakeNode::with_parameters(with_retry(ExponentialBackoff::new(1, 10, false), 3));
    node.set_connected();
    let failure = lost(&node);
    let bar = || Ok(Response::Value("bar".into()));
    let ok = || Ok(status("OK"));
    node.on_execute_results(vec![ok(), bar(), ok(), Err(failure), bar()]);
    let client = client_of(node.connection());
    let options = assoc(&[("cas", Value::Bool(true))]);
    let mut tx = MultiExec::new(&client, Some(&options)).unwrap();
    tx.watch("foo".into()).unwrap();
    tx.call("get", vals!["foo"]).unwrap();
    tx.unwatch().unwrap();
    let response = tx.call("get", vals!["foo"]).unwrap();
    assert_eq!(Some(Response::Value("bar".into())), response);
    assert_eq!(["WATCH", "GET", "UNWATCH", "GET", "GET"], *sent(&node));
}

#[test]
fn testQueueErrorWithFluentInterfaceAbortsTransactionUntilDiscard() {
    let node = FakeNode::new();
    node.set_connected();
    let mut callback = execute_callback(Some(list(vals!["foo"])), &log());
    node.on_execute(move |command| {
        let response = callback(command)?;
        let is_wrong = command.id() == "SET" && command.arguments().len() == 1;
        Ok(if is_wrong { error(ARITY) } else { response })
    });
    let client = client_of(node.connection());
    let mut tx = MultiExec::new(&client, None).unwrap();
    tx.call("set", vals!["foo", "bar"]).unwrap();
    let result = tx.execute_command(wrong_set());
    assert_throws(result, ExceptionClass::AbortedMultiExec, ARITY);
    tx.unwatch().unwrap();
    let class = ExceptionClass::AbortedMultiExec;
    assert_throws(tx.call("set", vals!["foo", "baz"]), class, ABORTED);
    assert_throws(tx.watch("foo".into()), class, ABORTED);
    assert_throws(tx.execute(), class, ABORTED);
    assert_eq!(["MULTI", "SET", "SET", "DISCARD"], *sent(&node));
    tx.discard().unwrap().call("echo", vals!["foo"]).unwrap();
    assert_eq!(Some(strings(&["foo"])), tx.execute().unwrap());
    let expected = ["MULTI", "SET", "SET", "DISCARD", "MULTI", "ECHO", "EXEC"];
    assert_eq!(expected, *sent(&node));
}

/// `EXEC` with the error of a command.
fn failed_command() -> Response {
    let error = Error::new("ERR value is not an integer or out of range");
    Response::Value(list(vec![Value::new_object(error)]))
}

#[rstest]
#[case::exec_succeeded(Response::Value(list(vals!["OK"])), None)]
#[case::exec_reported_a_failed_command(
    failed_command(),
    Some("ERR value is not an integer or out of range")
)]
#[case::exec_aborted_by_a_watched_key(
    Response::Value(Value::Null),
    Some("The current transaction has been aborted by the server.")
)]
#[case::exec_rejected(
    error("EXECABORT Transaction discarded because of previous errors."),
    Some("EXECABORT Transaction discarded because of previous errors.")
)]
fn testExecEndsTheTransaction(
    #[case] exec: Response,
    #[case] expected: Option<&str>,
    #[values(true, false)] discards: bool,
) {
    let node = server(move |command, _, _| (command.id() == "EXEC").then(|| Ok(exec.clone())));
    let client = client_of(node.connection());
    let options = assoc(&[("watch", "foo".into())]);
    let mut tx = MultiExec::new(&client, Some(&options)).unwrap();
    let message = set_and_execute(&mut tx).err().map(|error| error.message);
    assert_eq!(expected, message.as_deref());
    if discards {
        assert_eq!(None, tx.discard().unwrap().execute().unwrap());
    }
    assert_eq!(["WATCH", "MULTI", "SET", "EXEC"], *sent(&node));
    tx.call("set", vals!["foo", "baz"]).unwrap();
    assert_eq!(["WATCH", "MULTI", "SET"], sent(&node)[4..]);
    assert_eq!(0, node.count("disconnect"));
}

#[test]
fn testExecOnALostConnectionFailsUntilDiscard() {
    let node = server(|_, sent, node| {
        let is_lost = *sent == ["MULTI", "SET", "EXEC"];
        is_lost.then(|| Err(lost(node)))
    });
    let client = client_of(node.connection());
    let mut tx = MultiExec::new(&client, None).unwrap();
    let result = set_and_execute(&mut tx);
    assert_throws(result, ExceptionClass::Connection, "Connection lost");
    let result = tx.call("set", vals!["foo", "baz"]);
    assert_throws(result, ExceptionClass::Connection, LOST);
    let responses = set_and_execute(tx.discard().unwrap()).unwrap();
    assert_eq!(one_ok(), responses);
    let expected = ["MULTI", "SET", "EXEC", "MULTI", "SET", "EXEC"];
    assert_eq!(expected, *sent(&node));
    assert_eq!(1, node.count("disconnect"));
}

/// What the server of a failure does.
type Respond = fn(&Command, &[String], &FakeNode) -> Option<Result<Response, Exception>>;

fn queue_error(command: &Command) -> Option<Result<Response, Exception>> {
    let is_wrong = command.id() == "SET" && command.arguments().len() == 1;
    is_wrong.then(|| Ok(error(ARITY)))
}

fn rejects_discard(
    command: &Command,
    _: &[String],
    _: &FakeNode,
) -> Option<Result<Response, Exception>> {
    if command.id() == "DISCARD" {
        return Some(Ok(error("NOPERM simulated DISCARD failure")));
    }
    queue_error(command)
}

fn is_lost_on_discard(
    command: &Command,
    _: &[String],
    node: &FakeNode,
) -> Option<Result<Response, Exception>> {
    if command.id() == "DISCARD" {
        return Some(Err(lost(node)));
    }
    queue_error(command)
}

fn is_lost_after_watch(
    _: &Command,
    sent: &[String],
    node: &FakeNode,
) -> Option<Result<Response, Exception>> {
    (*sent == ["WATCH", "MULTI"]).then(|| Err(lost(node)))
}

#[rstest]
#[case::discard_rejected_after_a_queue_error(
    &[],
    rejects_discard,
    ARITY,
    &["MULTI", "SET", "DISCARD", "MULTI", "SET", "EXEC"]
)]
#[case::connection_lost_on_discard_after_a_queue_error(
    &[],
    is_lost_on_discard,
    ARITY,
    &["MULTI", "SET", "DISCARD", "MULTI", "SET", "EXEC"]
)]
#[case::connection_lost_between_watch_and_multi(
    &[("watch", Value::from("foo"))],
    is_lost_after_watch,
    "Connection lost",
    &["WATCH", "MULTI", "WATCH", "MULTI", "SET", "EXEC"]
)]
fn testDiscardAfterAFailureMakesTheTransactionUsableAgain(
    #[case] options: &[(&str, Value)],
    #[case] respond: Respond,
    #[case] message: &str,
    #[case] expected: &[&str],
) {
    let node = server(respond);
    let client = client_of(node.connection());
    let mut tx = MultiExec::new(&client, Some(&assoc(options))).unwrap();
    let error = tx.execute_command(wrong_set()).unwrap_err();
    assert_eq!(message, error.message);
    let responses = set_and_execute(tx.discard().unwrap()).unwrap();
    assert_eq!(one_ok(), responses);
    assert_eq!(expected, sent(&node));
    assert_eq!(1, node.count("disconnect"));
}

/// What the test calls after `MULTI` was rejected.
type Call = fn(&mut Transaction<'_>) -> Result<Replies, Exception>;

#[rstest]
#[case::discard(|tx: &mut Transaction<'_>| tx.discard()?.execute(), None, &["UNWATCH"])]
#[case::unwatch(|tx: &mut Transaction<'_>| tx.unwatch()?.execute(), None, &["UNWATCH"])]
#[case::execute(|tx: &mut Transaction<'_>| tx.execute(), None, &["UNWATCH"])]
#[case::a_command(
    |tx: &mut Transaction<'_>| {
        let response = tx.call("get", vals!["foo"])?;
        Ok(response.map(|response| vec![response]))
    },
    Some("DUMMY_RESPONSE"),
    &["GET"]
)]
#[case::multi_again(
    |tx: &mut Transaction<'_>| set_and_execute(tx.multi()?),
    Some("OK"),
    &["MULTI", "SET", "EXEC"]
)]
fn testRejectedMultiLeavesTheTransactionInCheckAndSetMode(
    #[case] call: Call,
    #[case] expected: Option<&str>,
    #[case] commands: &[&str],
) {
    let node = FakeNode::new();
    node.set_connected();
    let mut callback = execute_callback(Some(list(vals!["OK"])), &log());
    let mut multis = 0;
    node.on_execute(move |command| {
        if command.id() == "MULTI" {
            multis += 1;
            if multis == 1 {
                let message = "NOPERM User test has no permissions to run the 'multi' command";
                return Ok(error(message));
            }
        }
        callback(command)
    });
    let client = client_of(node.connection());
    let options = assoc(&[("cas", Value::Bool(true)), ("watch", "foo".into())]);
    let mut tx = MultiExec::new(&client, Some(&options)).unwrap();
    tx.call("get", vals!["foo"]).unwrap();
    assert_throws(tx.multi().map(|_| ()), ExceptionClass::Server, "NOPERM");
    let expected = expected.map(|value| strings(&[value]));
    assert_eq!(expected, call(&mut tx).unwrap());
    let all = [&["WATCH", "GET", "MULTI"], commands].concat();
    assert_eq!(all, sent(&node));
    assert_eq!(0, node.count("disconnect"));
}

#[test]
fn testCheckAndSetMultiOnALostConnectionFailsUntilUnwatch() {
    let node = server(|command, sent, node| {
        if command.id() == "GET" {
            return Some(Ok(Response::Value("bar".into())));
        }
        let is_lost = *sent == ["WATCH", "GET", "MULTI"];
        is_lost.then(|| Err(lost(node)))
    });
    let client = client_of(node.connection());
    let options = assoc(&[("cas", Value::Bool(true)), ("watch", "foo".into())]);
    let mut tx = MultiExec::new(&client, Some(&options)).unwrap();
    tx.call("get", vals!["foo"]).unwrap();
    let result = tx.multi().map(|_| ());
    assert_throws(result, ExceptionClass::Connection, "Connection lost");
    let result = tx.call("get", vals!["foo"]);
    assert_throws(result, ExceptionClass::Connection, LOST);
    let tx = tx.unwatch().unwrap().multi().unwrap();
    assert_eq!(one_ok(), set_and_execute(tx).unwrap());
    let expected = ["WATCH", "GET", "MULTI", "MULTI", "SET", "EXEC"];
    assert_eq!(expected, *sent(&node));
    assert_eq!(1, node.count("disconnect"));
}

const NOT_QUEUED: &str = "The server did not return a +QUEUED status response.";
const EXEC_COUNT: &str = "EXEC returned an unexpected number of response items.";

#[rstest]
#[case::unexpected_reply_on_a_node(None, "OK", NOT_QUEUED)]
#[case::unexpected_reply_on_replication(Some(Kind::Replication), "OK", NOT_QUEUED)]
#[case::exec_reply_count_on_a_node(None, "QUEUED", EXEC_COUNT)]
#[case::exec_reply_count_on_replication(Some(Kind::Replication), "QUEUED", EXEC_COUNT)]
#[case::exec_reply_count_on_cluster(Some(Kind::Cluster), "QUEUED", EXEC_COUNT)]
fn testProtocolErrorIsReportedOnTheConnectionHoldingTheTransaction(
    #[case] kind: Option<Kind>,
    #[case] reply: &'static str,
    #[case] message: &str,
) {
    let node = server(move |command, _, _| match command.id() {
        "MULTI" => None,
        "EXEC" => Some(Ok(Response::Value(Value::Array(PhpArray::new())))),
        _ => Some(Ok(status(reply))),
    });
    let connection = kind.map_or_else(
        || node.connection(),
        |kind| FakeAggregate::holding(kind, &node, Slots::Redis(RedisStrategy::new())).connection(),
    );
    let client = client_of(connection);
    let mut tx = MultiExec::new(&client, None).unwrap();
    let error = set_and_execute(&mut tx).unwrap_err();
    assert_eq!(ExceptionClass::Protocol, error.class);
    assert_eq!(message, error.message);
    let connection = error.connection.unwrap();
    assert!(Shared::ptr_eq(
        &(connection as SharedConnection),
        &node.connection()
    ));
    assert_eq!(1, node.count("disconnect"));
}

#[test]
fn testDiscardInCasModeSucceedsWhileTheServerIsDownAfterALostConnection() {
    let mut is_down = false;
    let node = server(move |command, _, node| {
        if command.id() == "GET" || is_down {
            is_down = true;
            return Some(Err(lost(node)));
        }
        None
    });
    let client = client_of(node.connection());
    let options = assoc(&[("watch", "foo".into()), ("cas", Value::Bool(true))]);
    let mut tx = MultiExec::new(&client, Some(&options)).unwrap();
    let result = tx.call("get", vals!["foo"]);
    assert_throws(result, ExceptionClass::Connection, "Connection lost");
    tx.discard().unwrap();
    assert_eq!(["WATCH", "GET"], *sent(&node));
}

#[test]
fn testRejectedExecOnReplicationClosesTheNodeHoldingTheTransaction() {
    let node = server(|command, _, _| (command.id() == "EXEC").then(|| Ok(error(BUSY))));
    let replication = FakeAggregate::holding(Kind::Replication, &node, Slots::unknown());
    let client = client_of(replication.connection());
    let mut tx = MultiExec::new(&client, None).unwrap();
    assert_throws(set_and_execute(&mut tx), ExceptionClass::Server, "BUSY ");
    // The one of the node: `disconnect()` of the replication would be a
    // second call.
    assert_eq!(1, node.count("disconnect"));
}

#[rstest]
#[case::exception_in_block(
    |client: &Client| client.transaction_with(None, |tx| {
        tx.call("set", vals!["foo", "bar"])?;
        Err(Exception::new(ExceptionClass::Runtime, "block failed"))
    }),
    ExceptionClass::Runtime,
    "block failed"
)]
#[case::block_after_fluent_interface(
    |client: &Client| {
        let mut tx = MultiExec::new(client, None)?;
        tx.call("set", vals!["foo", "bar"])?;
        tx.execute_with(|_| Ok(()))
    },
    ExceptionClass::Client,
    "Cannot execute a transaction block after using fluent interface."
)]
#[case::retry_without_block(
    |client: &Client| {
        let mut tx = MultiExec::new(client, Some(&assoc(&[("retry", 1.into())])))?;
        set_and_execute(&mut tx)
    },
    ExceptionClass::Client,
    "Automatic retries are supported only when a callable block is provided."
)]
fn testFailedDiscardClosesConnectionAndKeepsTheOriginalError(
    #[case] run: fn(&Client) -> Result<Replies, Exception>,
    #[case] class: ExceptionClass,
    #[case] message: &str,
) {
    let node = server(rejects_discard);
    assert_throws(run(&client_of(node.connection())), class, message);
    assert_eq!(1, node.count("disconnect"));
}

#[test]
fn testRetryReplicationPipelineOnRetryableErrors() {
    let node = FakeNode::with_parameters(three_retries());
    node.set_connected();
    let replies = [
        status("OK"),
        queued(),
        queued(),
        queued(),
        Response::Value(list(vals!["OK", "OK", "OK"])),
    ];
    let failures = timeouts(&node).into_iter().map(Err);
    node.on_execute_results(failures.chain(replies.map(Ok)).collect());
    let client = client_of(node.connection());
    let responses = MultiExec::new(&client, None).unwrap().execute_with(|tx| {
        for _ in 0..3 {
            tx.call("set", vals!["key", "value"])?;
        }
        Ok(())
    });
    assert_eq!(Some(strings(&["OK", "OK", "OK"])), responses.unwrap());
    assert!(node.count("disconnect") >= 3);
}

const WRONG_TYPE: &str = "WRONGTYPE Operation against a key holding the wrong kind of value";

/// `getWrongTypeCallback($callback)`.
pub fn wrong_type_callback(
    mut callback: impl FnMut(&Command) -> Result<Response, Exception> + Send + 'static,
) -> impl FnMut(&Command) -> Result<Response, Exception> + Send + 'static {
    move |command| {
        let response = callback(command)?;
        let is_hash = command.id() == "GET" && command.argument_bytes()[0].ends_with(b"hash");
        Ok(if is_hash { error(WRONG_TYPE) } else { response })
    }
}

#[rstest]
#[case::single_node(false)]
#[case::cluster(true)]
fn testServerErrorEscapingTheBlockUnwatchesTheKeys(#[case] is_cluster: bool) {
    let log = log();
    let callback = wrong_type_callback(execute_callback(Some(list(Vec::new())), &log));
    let client = if is_cluster {
        mocked_cluster_client(callback, &[])
    } else {
        mocked_client(callback, &[])
    };
    let options = assoc(&[("cas", Value::Bool(true)), ("watch", "{a}foo".into())]);
    let result = client.transaction_with(Some(&options), |tx| {
        tx.call("get", vals!["{a}foo"])?;
        tx.call("get", vals!["{a}hash"]).map(|_| ())
    });
    assert_throws(result, ExceptionClass::Server, "WRONGTYPE");
    let log = log.lock().unwrap();
    let cas = ids(&log.cas);
    assert_eq!(["WATCH", "GET", "GET", "UNWATCH"], *cas);
    assert_eq!(log.commands, [] as [php2rs_predis_predis::Command; 0]);
}
