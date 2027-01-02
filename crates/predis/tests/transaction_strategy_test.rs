//! Port of tests/Predis/Transaction/Strategy: the strategies of a
//! transaction on a cluster, a server and a replication.
//!
//! Where upstream mocks `RedisCluster` to see `applyMovedResponse()` and
//! the others, the tests here use a real one: each of them asks for the
//! slots, so the events have a `CLUSTER` in their place.
//!
//! Upstream: predis/predis tests/Predis/Transaction/Strategy/ClusterConnectionStrategyTest.php tests/Predis/Transaction/Strategy/NodeConnectionStrategyTest.php tests/Predis/Transaction/Strategy/ReplicationConnectionStrategyTest.php tests/Predis/Transaction/Strategy/ConnectionStrategyResolverTest.php

use std::sync::Mutex;

use php2rs_compatibility_tools::value::Value;
use php2rs_predis_predis::cluster::Strategy;
use php2rs_predis_predis::command::Command;
use php2rs_predis_predis::connection::cluster::RedisCluster;
use php2rs_predis_predis::connection::{
    AggregateConnection as _, Factory, NodeConnection as _, SharedConnection, SharedNode,
};
use php2rs_predis_predis::response::Error;
use php2rs_predis_predis::retry::ExponentialBackoff;
use php2rs_predis_predis::transaction::MultiExecState;
use php2rs_predis_predis::transaction::strategy::{
    ClusterConnectionStrategy, ConnectionStrategy, ConnectionStrategyResolver,
    NonClusterConnectionStrategy, Reply, StrategyResolver as _,
};
use php2rs_predis_predis::{Exception, ExceptionClass, Parameters, Response, Status};
use rstest::rstest;

use crate::atomic_test::{three_retries, timeouts, with_retry};
use crate::fake_connection::{FakeAggregate, FakeNode, Kind, Slots};
use crate::mock_connection::Shared;
use crate::support::{assert_throws, assoc, list, vals};

const LOST: &str = "The connection holding the transaction was lost.";
const NULL: Response = Response::Value(Value::Null);
const MOVED: &str = "MOVED 123 127.0.0.1:6380";

type Results = Vec<Result<Response, Exception>>;

fn text(value: &str) -> Response {
    Response::Value(Value::from(value))
}

fn status(payload: &'static str) -> Response {
    Response::Status(Status::new(payload))
}

fn error(message: impl Into<String>) -> Response {
    Response::Error(Error::new(message))
}

/// The reply of `EXEC` with one value.
fn values(value: &str) -> Response {
    Response::Value(list(vals![value]))
}

/// `new $class()`.
fn command(id: &str) -> Command {
    Command::instance(id).unwrap()
}

const fn cas() -> MultiExecState {
    let mut state = MultiExecState::new();
    state.flag(MultiExecState::CAS);
    state
}

/// A strategy whose commands have the state of a transaction that the test
/// does not change.
trait Queue {
    /// `executeCommand(new $id())`.
    fn queue(&mut self, id: &str) -> Result<Reply, Exception>;

    /// `executeCommand(new $id())` in check-and-set mode.
    fn read(&mut self, id: &str) -> Result<Reply, Exception>;
}

impl<S: ConnectionStrategy> Queue for S {
    fn queue(&mut self, id: &str) -> Result<Reply, Exception> {
        self.execute_command(&mut command(id), MultiExecState::new())
    }

    fn read(&mut self, id: &str) -> Result<Reply, Exception> {
        self.execute_command(&mut command(id), cas())
    }
}

/// A node that gives these replies.
fn replying(replies: Results) -> Shared<FakeNode> {
    let node = FakeNode::new();
    node.on_execute_results(replies);
    node
}

fn replies(replies: &[Response]) -> Shared<FakeNode> {
    replying(replies.iter().cloned().map(Ok).collect())
}

/// A strategy on a mock of `ClusterInterface` with this node.
fn on_cluster(
    node: &Shared<FakeNode>,
    slots: Slots,
) -> (ClusterConnectionStrategy, Shared<FakeAggregate>) {
    let cluster = FakeAggregate::holding(Kind::Cluster, node, slots);
    (
        ClusterConnectionStrategy::new(cluster.connection()),
        cluster,
    )
}

#[track_caller]
fn assert_sent(expected: &[&str], node: &FakeNode) {
    assert_eq!(expected, node.commands("executeCommand"));
}

#[track_caller]
fn assert_kept_open(node: &FakeNode) {
    assert_eq!(0, node.count("disconnect"));
}

fn lost(node: &FakeNode) -> Exception {
    Exception::communication(ExceptionClass::Connection, node, "Connection lost", 0)
}

#[test]
fn testExecuteCommandThrowsExceptionOnNonInitializedTransactionContext() {
    let (mut strategy, _) = on_cluster(&FakeNode::new(), Slots::unknown());
    assert_throws(
        strategy.queue("GET"),
        ExceptionClass::Transaction,
        "Transaction context should be initialized first",
    );
}

#[test]
fn testExecuteCommandAssignsHashSlotToSlotlessCommand() {
    let (mut strategy, _) = on_cluster(&FakeNode::new(), Slots::of_commands(&[Some(10), None]));
    strategy.initialize_transaction().unwrap();
    let queued = Ok(Reply::Transaction(status("QUEUED")));
    assert_eq!(queued, strategy.queue("GET").map_err(|e| e.message));
    let mut set = command("SET");
    let reply = strategy.execute_command(&mut set, MultiExecState::new());
    assert_eq!(queued, reply.map_err(|e| e.message));
    assert_eq!(Some(10), set.slot());
}

const DIFFERENT_SLOTS: &str = "To be able to execute a transaction against cluster, all commands should operate on the same hash slot";

#[test]
fn testExecuteCommandReturnsErrorOnMissMatchingSlots() {
    let slots = Slots::of_commands(&[Some(123), Some(124)]);
    let (mut strategy, _) = on_cluster(&FakeNode::new(), slots);
    strategy.initialize_transaction().unwrap();
    strategy.queue("GET").unwrap();
    let expected = Reply::Transaction(error(DIFFERENT_SLOTS));
    assert_eq!(expected, strategy.queue("GET").unwrap());
}

#[test]
fn testExecuteCommandQueueCommandsMappedToTheSameSlot() {
    let slots = Slots::of_commands(&[Some(123), Some(123)]);
    let (mut strategy, _) = on_cluster(&FakeNode::new(), slots);
    strategy.initialize_transaction().unwrap();
    let replies = [(); 2].map(|()| strategy.queue("GET").unwrap());
    assert_eq!(
        [(); 2].map(|()| Reply::Transaction(status("QUEUED"))),
        replies
    );
}

#[test]
fn testInitializeTransactionContext() {
    let (mut strategy, _) = on_cluster(&FakeNode::new(), Slots::unknown());
    let results = [(); 2].map(|()| strategy.initialize_transaction().unwrap());
    assert_eq!([true; 2], results);
}

#[test]
fn testExecuteTransactionReturnsNullOnInitializeError() {
    let node = replies(&[text("ERR"), text("OK")]);
    let (mut strategy, _) = on_cluster(&node, Slots::unknown());
    strategy.initialize_transaction().unwrap();
    strategy.queue("SET").unwrap();
    assert_eq!(NULL, strategy.execute_transaction().unwrap());
    assert_sent(&["MULTI", "UNWATCH"], &node);
    assert_kept_open(&node);
}

#[test]
fn testRejectedNestedMultiDisconnectsTheNode() {
    let message = "ERR MULTI calls can not be nested";
    let node = replies(&[error(message), status("QUEUED")]);
    let (mut strategy, _) = on_cluster(&node, Slots::unknown());
    strategy.initialize_transaction().unwrap();
    strategy.queue("SET").unwrap();
    let result = strategy.execute_transaction();
    assert_throws(result, ExceptionClass::Server, message);
    assert_sent(&["MULTI", "UNWATCH"], &node);
    assert_eq!(1, node.count("disconnect"));
}

#[test]
fn testExecuteTransactionReturnsNullOnQueueingError() {
    let node = replies(&[text("OK"), text("QUEUED"), text("ERR"), text("OK")]);
    let (mut strategy, _) = on_cluster(&node, Slots::unknown());
    strategy.initialize_transaction().unwrap();
    for _ in 0..3 {
        strategy.queue("SET").unwrap();
    }
    assert_eq!(NULL, strategy.execute_transaction().unwrap());
    assert_sent(&["MULTI", "SET", "SET", "DISCARD"], &node);
}

#[test]
fn testExecuteTransactionReturnsResultOnSuccessfulTransaction() {
    let queued = text("QUEUED");
    let exec = Response::Value(list(vals!["OK", "OK", "OK"]));
    let node = replies(&[
        text("OK"),
        queued.clone(),
        queued.clone(),
        queued,
        exec.clone(),
    ]);
    let (mut strategy, _) = on_cluster(&node, Slots::unknown());
    strategy.initialize_transaction().unwrap();
    let keys = ["{foo}bar", "{foo}baz", "{foo}foo"];
    for key in keys {
        let mut set = Command::create("SET", vals![key, "value"]).unwrap();
        let reply = strategy.execute_command(&mut set, MultiExecState::new());
        reply.unwrap();
    }
    assert_eq!(exec, strategy.execute_transaction().unwrap());
    assert_sent(&["MULTI", "SET", "SET", "SET", "EXEC"], &node);
    let calls = node.calls_of("executeCommand");
    let sent = [1, 2, 3]
        .map(|index: usize| calls[index].is_command("SET", &vals![keys[index - 1], "value"]));
    assert_eq!([true; 3], sent);
}

#[test]
fn testMultiInitializesTransactionWithoutSendingMulti() {
    let node = replies(&[]);
    let (mut strategy, _) = on_cluster(&node, Slots::unknown());
    assert_eq!(status("OK"), strategy.multi().unwrap());
    let queued = Reply::Transaction(status("QUEUED"));
    assert_eq!(queued, strategy.queue("SET").unwrap());
}

#[test]
fn testWatchThrowsExceptionOnKeysPointingToDifferentSlots() {
    let (mut strategy, _) = on_cluster(&FakeNode::new(), Slots::different());
    assert_throws(
        strategy.watch(vals!["key1", "key2", "key3"]),
        ExceptionClass::Transaction,
        "WATCHed keys should point to the same hash slot",
    );
}

#[test]
fn testWatchReturnCorrectResponse() {
    let node = replies(&[status("OK")]);
    let (mut strategy, _) = on_cluster(&node, Slots::fixed(10));
    let reply = strategy.watch(vals!["key1", "key2", "key3"]).unwrap();
    assert_eq!(Response::Value(Value::Bool(true)), reply);
}

#[test]
fn testWatchAllowsImmediateReadsInCASTransaction() {
    let node = replies(&[status("OK"), text("value")]);
    let (mut strategy, _) = on_cluster(&node, Slots::fixed(10));
    strategy.watch(vals!["key1", "key2", "key3"]).unwrap();
    assert_eq!(Reply::Bypass(text("value")), strategy.read("GET").unwrap());
}

/// `discard()` or `unwatch()`.
type End = fn(&mut ClusterConnectionStrategy) -> Result<Response, Exception>;

const DISCARD: End = ClusterConnectionStrategy::discard;
const UNWATCH: End = ClusterConnectionStrategy::unwatch;

#[rstest]
#[case::testDiscard(DISCARD)]
#[case::testUnwatch(UNWATCH)]
fn sends_nothing_without_a_transaction(#[case] end: End) {
    let node = replies(&[]);
    let (mut strategy, _) = on_cluster(&node, Slots::unknown());
    assert_eq!(status("OK"), end(&mut strategy).unwrap());
}

#[rstest]
#[case("OOM command not allowed", false)]
#[case(MOVED, true)]
#[case("ASK 123 127.0.0.1:6380", false)]
#[case("READONLY You cannot write against a read only replica", true)]
fn testDiscardUsesTheNodeAndSlotThatReceivedMulti(
    #[case] message: &str,
    #[case] is_retryable: bool,
) {
    let node = replies(&[text("OK"), error(message), text("OK")]);
    let (mut strategy, cluster) = on_cluster(&node, Slots::fixed(123));
    strategy.initialize_transaction().unwrap();
    strategy.queue("SET").unwrap();
    let expected = if is_retryable { NULL } else { error(message) };
    assert_eq!(expected, strategy.execute_transaction().unwrap());
    assert_sent(&["MULTI", "SET", "DISCARD"], &node);
    let calls = node.calls_of("executeCommand").into_iter();
    let slots: Vec<_> = calls.map(|call| call.command.unwrap().slot()).collect();
    assert_eq!(vec![Some(123); 3], slots);
    // Before and after the first command.
    assert_eq!(2, cluster.routes());
}

#[test]
fn testFailedDiscardDisconnectsTheNode() {
    let node = replies(&[text("OK"), error("OOM"), error("NOPERM")]);
    let (mut strategy, cluster) = on_cluster(&node, Slots::unknown());
    strategy.initialize_transaction().unwrap();
    strategy.queue("SET").unwrap();
    assert_eq!(error("OOM"), strategy.execute_transaction().unwrap());
    assert_sent(&["MULTI", "SET", "DISCARD"], &node);
    assert_eq!(1, node.count("disconnect"));
    assert_eq!(0, cluster.removals());
}

#[rstest]
#[case("SET")]
#[case("EXEC")]
#[case("DISCARD")]
fn testExceptionDisconnectsTheNodeWithoutReplayingCommands(#[case] stage: &'static str) {
    let node = FakeNode::new();
    node.on_execute(move |command| match command.id() {
        id if id == stage => Err(Exception::new(ExceptionClass::Runtime, "Connection failed")),
        "MULTI" => Ok(text("OK")),
        _ if stage == "DISCARD" => Ok(error("OOM")),
        _ => Ok(text("QUEUED")),
    });
    let (mut strategy, cluster) = on_cluster(&node, Slots::unknown());
    strategy.initialize_transaction().unwrap();
    strategy.queue("SET").unwrap();
    let result = strategy.execute_transaction();
    assert_throws(result, ExceptionClass::Runtime, "Connection failed");
    assert_eq!(["MULTI"], *cluster.executed());
    assert_eq!(1, node.count("disconnect"));
    assert_eq!(0, cluster.removals());
}

/// A server that does all commands: `GET` gives `value`.
fn working_node() -> Shared<FakeNode> {
    let node = FakeNode::new();
    node.on_execute(|command| {
        Ok(match command.id() {
            "GET" => text("value"),
            "SET" => text("QUEUED"),
            "EXEC" => values("OK"),
            _ => text("OK"),
        })
    });
    node
}

#[test]
fn testFirstCommandIsLeftToTheClusterAndLaterOnesStayOnTheNode() {
    let (mut strategy, cluster) = on_cluster(&working_node(), Slots::unknown());
    strategy.watch(vals!["key1"]).unwrap();
    strategy.read("GET").unwrap();
    strategy.multi().unwrap();
    strategy.queue("SET").unwrap();
    assert_eq!(values("OK"), strategy.execute_transaction().unwrap());
    assert_eq!(["WATCH"], *cluster.executed());
    strategy.initialize_transaction().unwrap();
    strategy.queue("SET").unwrap();
    assert_eq!(values("OK"), strategy.execute_transaction().unwrap());
    assert_eq!(["WATCH", "MULTI"], *cluster.executed());
}

/// The slot of every key and command is 123.
#[derive(Debug)]
struct Slot123;

impl Strategy for Slot123 {
    fn slot(&self, _command: &Command) -> Result<Option<u32>, Exception> {
        Ok(Some(123))
    }

    fn slot_by_key(&self, _key: &[u8]) -> Result<u32, Exception> {
        Ok(123)
    }

    fn has_same_slot(&self, _keys: &[Vec<u8>]) -> bool {
        true
    }
}

/// A `RedisCluster` whose slots are at `source`; `other` is its second node
/// and has the slots when the cluster is asked for them.
struct TwoNodes {
    cluster: Shared<RedisCluster>,
    source: Shared<FakeNode>,
    other: Shared<FakeNode>,
    events: Shared<Mutex<Vec<String>>>,
}

fn two_nodes(
    mut on_source: impl FnMut(&Command, &Shared<FakeNode>) -> Result<Response, Exception>
    + Send
    + 'static,
    on_slots: impl Fn() -> Result<Response, Exception> + Send + Sync + 'static,
) -> TwoNodes {
    let parameters = |entries: &[(&str, Value)]| {
        let mut all = assoc(entries);
        all.insert("host", Value::from("127.0.0.1"));
        FakeNode::with_parameters(Parameters::new(&all))
    };
    let source = parameters(&[("port", 6379.into()), ("slots", "0-16383".into())]);
    let other = parameters(&[("port", 6380.into())]);
    let events = Shared::new(Mutex::new(Vec::new()));
    let on_slots = Shared::new(on_slots);

    let node = Shared::clone(&source);
    let log = Shared::clone(&events);
    let slots = Shared::clone(&on_slots);
    source.on_execute(move |command| {
        log.lock().unwrap().push(command.id().to_owned());
        if command.id() == "CLUSTER" {
            return slots();
        }
        on_source(command, &node)
    });
    let log = Shared::clone(&events);
    other.on_execute(move |command| {
        log.lock().unwrap().push(command.id().to_owned());
        assert_eq!("CLUSTER", command.id(), "a command for the other node");
        on_slots()
    });
    let factory = Shared::new(Factory::new());
    let strategy = Some(Box::new(Slot123) as Box<dyn Strategy>);
    let cluster = RedisCluster::new(factory, Parameters::default(), strategy, None);
    cluster.add(source.shared().unwrap());
    cluster.add(other.shared().unwrap());
    TwoNodes {
        cluster: Shared::new(cluster),
        source,
        other,
        events,
    }
}

/// The reply of `CLUSTER SLOTS` that gives all slots to the second node.
#[expect(clippy::unnecessary_wraps, reason = "what a node gives")]
fn slots_of_other() -> Result<Response, Exception> {
    let node = list(vec!["127.0.0.1".into(), 6380.into()]);
    let range = list(vec![0.into(), 16383.into(), node]);
    Ok(Response::Value(list(vec![range])))
}

impl TwoNodes {
    fn strategy(&self) -> ClusterConnectionStrategy {
        ClusterConnectionStrategy::new(Shared::clone(&self.cluster) as _)
    }

    fn events(&self) -> Vec<String> {
        self.events.lock().unwrap().clone()
    }

    /// Whether the second node has the slot 123 now.
    fn has_moved(&self) -> bool {
        let owner = self.cluster.connection_by_slot(123).unwrap();
        SharedNode::ptr_eq(&owner, &self.other.shared().unwrap())
    }
}

#[test]
fn testFailureOfTheFirstCommandIsRethrownWithoutTouchingAnyNode() {
    let refused = "Connection refused";
    let nodes = two_nodes(
        move |_, node| {
            let class = ExceptionClass::Connection;
            Err(Exception::communication(class, &**node, refused, 0))
        },
        slots_of_other,
    );
    nodes.cluster.set_retry_limit(0);
    let mut strategy = nodes.strategy();
    strategy.initialize_transaction().unwrap();
    strategy.queue("SET").unwrap();
    let result = strategy.execute_transaction();
    assert_throws(result, ExceptionClass::Connection, refused);
    assert_eq!(["MULTI"], *nodes.events());
    // Not the exception of a connection that had the transaction.
    let result = strategy.execute_transaction();
    assert_throws(result, ExceptionClass::Transaction, "");
}

#[rstest]
#[case::connection_lost_while_queueing(
    "SET",
    ExceptionClass::Connection,
    &["MULTI", "SET", "CLUSTER"]
)]
#[case::connection_lost_on_exec(
    "EXEC",
    ExceptionClass::Connection,
    &["MULTI", "SET", "EXEC", "CLUSTER"]
)]
#[case::connection_refused_while_queueing(
    "SET",
    ExceptionClass::StreamInit,
    &["MULTI", "SET", "CLUSTER"]
)]
fn testUnreachableNodeIsReportedToTheClusterWithoutReplayingCommands(
    #[case] stage: &'static str,
    #[case] class: ExceptionClass,
    #[case] events: &[&str],
) {
    let nodes = two_nodes(
        move |command, _| match command.id() {
            id if id == stage => Err(Exception::new(class, "Connection lost")),
            "MULTI" => Ok(text("OK")),
            _ => Ok(text("QUEUED")),
        },
        slots_of_other,
    );
    let mut strategy = nodes.strategy();
    strategy.initialize_transaction().unwrap();
    strategy.queue("SET").unwrap();
    let result = strategy.execute_transaction();
    assert_throws(result, class, "Connection lost");
    assert_eq!(events, nodes.events());
    assert_eq!(1, nodes.cluster.count());
    assert!(nodes.source.count("disconnect") > 0);
}

#[rstest]
#[case::timeout(ExceptionClass::Timeout)]
#[case::php_error(ExceptionClass::Runtime)]
fn testOtherFailuresLeaveTheTopologyUntouched(#[case] class: ExceptionClass) {
    let nodes = two_nodes(
        move |command, _| match command.id() {
            "SET" => Err(Exception::new(class, "Unexpected failure")),
            _ => Ok(text("OK")),
        },
        slots_of_other,
    );
    let mut strategy = nodes.strategy();
    strategy.initialize_transaction().unwrap();
    strategy.queue("SET").unwrap();
    let result = strategy.execute_transaction();
    assert_throws(result, class, "Unexpected failure");
    assert_eq!(["MULTI", "SET"], *nodes.events());
    assert_eq!(2, nodes.cluster.count());
    assert_eq!(1, nodes.source.count("disconnect"));
}

#[test]
fn testFailureToRefreshTheTopologyDoesNotHideTheOriginalException() {
    let nodes = two_nodes(
        |command, node| match command.id() {
            "SET" => Err(lost(node)),
            _ => Ok(text("OK")),
        },
        || {
            let message = "No connections left in the pool for `CLUSTER SLOTS`";
            Err(Exception::new(ExceptionClass::Client, message))
        },
    );
    let mut strategy = nodes.strategy();
    strategy.initialize_transaction().unwrap();
    strategy.queue("SET").unwrap();
    let result = strategy.execute_transaction();
    assert_throws(result, ExceptionClass::Connection, "Connection lost");
    assert_eq!(["MULTI", "SET", "CLUSTER"], *nodes.events());
}

#[test]
fn testAbortClearsPendingCommandsBeforeReinitializing() {
    let node = replies(&[
        text("OK"),
        error("OOM"),
        text("OK"),
        text("OK"),
        text("QUEUED"),
        values("value"),
    ]);
    let (mut strategy, _) = on_cluster(&node, Slots::unknown());
    strategy.initialize_transaction().unwrap();
    strategy.queue("SET").unwrap();
    strategy.queue("SET").unwrap();
    assert_eq!(error("OOM"), strategy.execute_transaction().unwrap());
    strategy.initialize_transaction().unwrap();
    strategy.queue("GET").unwrap();
    assert_eq!(values("value"), strategy.execute_transaction().unwrap());
    assert_sent(&["MULTI", "SET", "DISCARD", "MULTI", "GET", "EXEC"], &node);
}

#[test]
fn testCasWithoutWatchReadsImmediatelyAndSendsMultiOnlyOnce() {
    let node = replies(&[text("7"), text("OK"), text("QUEUED"), values("OK")]);
    let (mut strategy, _) = on_cluster(&node, Slots::unknown());
    assert_eq!(Reply::Bypass(text("7")), strategy.read("GET").unwrap());
    assert_eq!(status("OK"), strategy.multi().unwrap());
    strategy.queue("SET").unwrap();
    assert_eq!(values("OK"), strategy.execute_transaction().unwrap());
    assert_sent(&["GET", "MULTI", "SET", "EXEC"], &node);
}

#[test]
fn testExecuteTransactionThrowsExceptionOnNonInitializedTransactionContext() {
    let (mut strategy, _) = on_cluster(&FakeNode::new(), Slots::unknown());
    assert_throws(
        strategy.execute_transaction(),
        ExceptionClass::Transaction,
        "Transaction context should be initialized first",
    );
}

const PREVIOUS_ERRORS: &str = "EXECABORT Transaction discarded because of previous errors.";

#[test]
fn testExecuteTransactionThrowsServerErrorFromExec() {
    let node = replies(&[
        text("OK"),
        text("QUEUED"),
        error(PREVIOUS_ERRORS),
        text("OK"),
    ]);
    let (mut strategy, _) = on_cluster(&node, Slots::unknown());
    strategy.initialize_transaction().unwrap();
    strategy.queue("SET").unwrap();
    let result = strategy.execute_transaction();
    assert_throws(result, ExceptionClass::Server, PREVIOUS_ERRORS);
    assert_sent(&["MULTI", "SET", "EXEC", "UNWATCH"], &node);
    assert_kept_open(&node);
}

#[test]
fn testWatchErrorUnwatchesTheNodeAndThrows() {
    let message = "NOPERM this user has no permissions";
    let node = replies(&[error(message), text("OK")]);
    let (mut strategy, _) = on_cluster(&node, Slots::unknown());
    let result = strategy.watch(vals!["key1", "key2"]);
    assert_throws(result, ExceptionClass::Server, message);
    assert_sent(&["WATCH", "UNWATCH"], &node);
    let watch = &node.calls_of("executeCommand")[0];
    assert!(watch.is_command("WATCH", &vals!["key1", "key2"]));
    assert_kept_open(&node);
}

/// A first command before `MULTI`.
type First = fn(&mut ClusterConnectionStrategy) -> Result<(), Exception>;

#[rstest]
#[case::watch(|strategy: &mut ClusterConnectionStrategy| strategy.watch(vals!["key1"]).map(|_| ()), "WATCH")]
#[case::cas_read(|strategy: &mut ClusterConnectionStrategy| strategy.read("GET").map(|_| ()), "GET")]
fn testAskResponseToTheFirstCommandIsNotFollowedToTheImportingNode(
    #[case] send: First,
    #[case] id: &str,
) {
    let ask = "ASK 123 127.0.0.1:6380";
    let nodes = two_nodes(
        move |command, _| {
            Ok(match command.id() {
                "UNWATCH" => status("OK"),
                _ => error(ask),
            })
        },
        slots_of_other,
    );
    let result = send(&mut nodes.strategy());
    assert_throws(result, ExceptionClass::Server, ask);
    assert_eq!([id, "UNWATCH"], *nodes.events());
    assert_kept_open(&nodes.source);
}

#[test]
fn testCasReadErrorUnwatchesTheNodeAndThrows() {
    let message = "WRONGTYPE Operation against a key";
    let node = replies(&[error(message), text("OK")]);
    let (mut strategy, _) = on_cluster(&node, Slots::unknown());
    let result = strategy.read("GET");
    assert_throws(result, ExceptionClass::Server, message);
    assert_sent(&["GET", "UNWATCH"], &node);
    assert_kept_open(&node);
}

#[rstest]
#[case("WRONGTYPE Operation against a key holding the wrong kind of value")]
#[case("NOSCRIPT No matching script. Please use EVAL.")]
#[case("READONLY You cannot write against a read only replica")]
#[case("ASK 123 127.0.0.1:6380")]
fn testCasErrorKeepsTheWatchOnTheNodeHoldingIt(#[case] message: &'static str) {
    let nodes = two_nodes(
        move |command, _| {
            Ok(match command.id() {
                "GET" => error(message),
                "SET" => text("QUEUED"),
                "EXEC" => NULL,
                _ => text("OK"),
            })
        },
        slots_of_other,
    );
    let mut strategy = nodes.strategy();
    strategy.watch(vals!["key1"]).unwrap();
    assert_throws(strategy.read("GET"), ExceptionClass::Server, message);
    strategy.multi().unwrap();
    strategy.queue("SET").unwrap();
    assert_eq!(NULL, strategy.execute_transaction().unwrap());
    assert_eq!(["WATCH", "GET", "MULTI", "SET", "EXEC"], *nodes.events());
    assert_kept_open(&nodes.source);
}

#[test]
fn testFailedWatchKeepsTheKeysWatchedBefore() {
    let message = "NOPERM No permissions to access a key";
    let node = FakeNode::new();
    node.on_execute(move |command| {
        let key = command.argument(0);
        let is_denied = key.is_some_and(|key| key.identical(&"key2".into()));
        Ok(if is_denied {
            error(message)
        } else {
            text("OK")
        })
    });
    let (mut strategy, cluster) = on_cluster(&node, Slots::fixed(123));
    strategy.watch(vals!["key1"]).unwrap();
    let result = strategy.watch(vals!["key2"]);
    assert_throws(result, ExceptionClass::Server, message);
    assert_sent(&["WATCH", "WATCH"], &node);
    assert_eq!(text("OK"), strategy.discard().unwrap());
    assert_sent(&["WATCH", "WATCH", "UNWATCH"], &node);
    let calls = node.calls_of("executeCommand").into_iter();
    let slots: Vec<_> = calls.map(|call| call.command.unwrap().slot()).collect();
    assert_eq!(vec![Some(123); 3], slots);
    assert_eq!(["WATCH"], *cluster.executed());
    assert_kept_open(&node);
}

#[rstest]
#[case::discard(DISCARD)]
#[case::unwatch(UNWATCH)]
fn testCleanupUnwatchesTheNodeThatReceivedWatch(#[case] end: End) {
    let node = replies(&[text("OK"), text("OK")]);
    let (mut strategy, _) = on_cluster(&node, Slots::fixed(123));
    strategy.watch(vals!["key1"]).unwrap();
    assert_eq!(text("OK"), end(&mut strategy).unwrap());
    assert_eq!(status("OK"), end(&mut strategy).unwrap());
    assert_sent(&["WATCH", "UNWATCH"], &node);
    let unwatch = node.calls_of("executeCommand").remove(1);
    assert_eq!(Some(123), unwatch.command.unwrap().slot());
    assert_kept_open(&node);
}

#[rstest]
#[case::discard(DISCARD)]
#[case::unwatch(UNWATCH)]
fn testCleanupReleasesTheTransactionWhenItsConnectionIsLost(#[case] end: End) {
    let node = FakeNode::new();
    let failure = lost(&node);
    node.on_execute_results(vec![Ok(text("OK")), Err(failure), Ok(text("OK"))]);
    let (mut strategy, _) = on_cluster(&node, Slots::unknown());
    strategy.watch(vals!["key1"]).unwrap();
    let result = end(&mut strategy);
    assert_throws(result, ExceptionClass::Connection, "Connection lost");
    let watched = strategy.watch(vals!["key1"]).unwrap();
    assert_eq!(Response::Value(Value::Bool(true)), watched);
    assert_sent(&["WATCH", "UNWATCH", "WATCH"], &node);
    assert_eq!(1, node.count("disconnect"));
}

#[test]
fn testCommandsFailUntilUnwatchOnceTheConnectionHoldingTheWatchIsLost() {
    let node = FakeNode::new();
    let failure = lost(&node);
    node.on_execute_results(vec![Ok(text("OK")), Err(failure), Ok(text("OK"))]);
    let (mut strategy, _) = on_cluster(&node, Slots::unknown());
    strategy.watch(vals!["key1"]).unwrap();
    let result = strategy.read("GET");
    assert_throws(result, ExceptionClass::Connection, "Connection lost");
    assert_throws(strategy.read("GET"), ExceptionClass::Connection, LOST);
    strategy.multi().unwrap();
    strategy.queue("SET").unwrap();
    let result = strategy.execute_transaction();
    assert_throws(result, ExceptionClass::Connection, LOST);
    assert_eq!(status("OK"), strategy.unwatch().unwrap());
    let watched = strategy.watch(vals!["key1"]).unwrap();
    assert_eq!(Response::Value(Value::Bool(true)), watched);
    assert_sent(&["WATCH", "GET", "WATCH"], &node);
    assert_eq!(1, node.count("disconnect"));
}

#[test]
fn testRejectedCommandMakesExecFailUntilTheTransactionIsReset() {
    let node = replies(&[
        text("OK"),
        text("OK"),
        text("OK"),
        text("QUEUED"),
        values("OK"),
    ]);
    let slots = Slots::of_commands(&[Some(1), Some(2), Some(1)]);
    let (mut strategy, _) = on_cluster(&node, slots);
    strategy.watch(vals!["key1"]).unwrap();
    strategy.initialize_transaction().unwrap();
    strategy.queue("SET").unwrap();
    let rejected = Reply::Transaction(error(DIFFERENT_SLOTS));
    assert_eq!(rejected, strategy.queue("SET").unwrap());
    let result = strategy.execute_transaction();
    assert_throws(result, ExceptionClass::Server, PREVIOUS_ERRORS);
    strategy.initialize_transaction().unwrap();
    strategy.queue("SET").unwrap();
    assert_eq!(values("OK"), strategy.execute_transaction().unwrap());
    assert_sent(&["WATCH", "UNWATCH", "MULTI", "SET", "EXEC"], &node);
}

#[test]
fn testFailedUnwatchDisconnectsTheNode() {
    let node = replies(&[text("OK"), error("NOPERM")]);
    let (mut strategy, _) = on_cluster(&node, Slots::unknown());
    strategy.watch(vals!["key1"]).unwrap();
    assert_eq!(error("NOPERM"), strategy.discard().unwrap());
    assert_sent(&["WATCH", "UNWATCH"], &node);
    assert_eq!(1, node.count("disconnect"));
}

#[test]
fn testDiscardClearsQueuedCommandsWithoutContactingTheNode() {
    let node = replies(&[text("OK"), text("QUEUED"), values("value")]);
    let (mut strategy, _) = on_cluster(&node, Slots::unknown());
    strategy.initialize_transaction().unwrap();
    strategy.queue("SET").unwrap();
    assert_eq!(status("OK"), strategy.discard().unwrap());
    strategy.initialize_transaction().unwrap();
    strategy.queue("GET").unwrap();
    assert_eq!(values("value"), strategy.execute_transaction().unwrap());
    assert_sent(&["MULTI", "GET", "EXEC"], &node);
}

/// The replies of a cluster node that refuses the command `stage`.
fn refusing(
    stage: &'static str,
    message: &'static str,
) -> impl FnMut(&Command, &Shared<FakeNode>) -> Result<Response, Exception> + Send + 'static {
    move |command, _| {
        Ok(match command.id() {
            id if id == stage => error(message),
            "SET" => text("QUEUED"),
            _ => text("OK"),
        })
    }
}

#[rstest]
#[case::queueing("SET", &["MULTI", "SET", "DISCARD", "CLUSTER"])]
#[case::execution("EXEC", &["MULTI", "SET", "EXEC", "UNWATCH", "CLUSTER"])]
fn testMovedResponseUpdatesSlotMapAfterReleasingTheNode(
    #[case] stage: &'static str,
    #[case] events: &[&str],
) {
    let nodes = two_nodes(refusing(stage, MOVED), slots_of_other);
    let mut strategy = nodes.strategy();
    strategy.initialize_transaction().unwrap();
    strategy.queue("SET").unwrap();
    assert_eq!(NULL, strategy.execute_transaction().unwrap());
    assert_eq!(events, nodes.events());
    assert!(nodes.has_moved());
}

#[test]
fn testMovedResponseToCasReadUpdatesSlotMapAndKeepsTheWatch() {
    let nodes = two_nodes(
        |command, _| {
            Ok(match command.id() {
                "GET" | "SET" => error(MOVED),
                _ => text("OK"),
            })
        },
        slots_of_other,
    );
    let mut strategy = nodes.strategy();
    strategy.watch(vals!["key1"]).unwrap();
    assert_throws(strategy.read("GET"), ExceptionClass::Server, MOVED);
    strategy.multi().unwrap();
    strategy.queue("SET").unwrap();
    assert_eq!(NULL, strategy.execute_transaction().unwrap());
    let events = [
        "WATCH", "GET", "CLUSTER", "MULTI", "SET", "DISCARD", "CLUSTER",
    ];
    assert_eq!(events, *nodes.events());
    assert!(nodes.has_moved());
    assert_kept_open(&nodes.source);
}

#[test]
fn testReadOnlyResponseRefreshesTheTopologyAfterReleasingTheNode() {
    let message = "READONLY You cannot write against a read only replica";
    let nodes = two_nodes(refusing("SET", message), slots_of_other);
    let mut strategy = nodes.strategy();
    strategy.initialize_transaction().unwrap();
    strategy.queue("SET").unwrap();
    assert_eq!(NULL, strategy.execute_transaction().unwrap());
    assert_eq!(["MULTI", "SET", "DISCARD", "CLUSTER"], *nodes.events());
}

#[rstest]
#[case("OOM command not allowed")]
#[case("ASK 123 127.0.0.1:6380")]
#[case("MOVED")]
fn testOtherErrorsLeaveTheSlotMapUntouched(#[case] message: &'static str) {
    let nodes = two_nodes(refusing("SET", message), slots_of_other);
    let mut strategy = nodes.strategy();
    strategy.initialize_transaction().unwrap();
    strategy.queue("SET").unwrap();
    assert_eq!(error(message), strategy.execute_transaction().unwrap());
    assert_eq!(["MULTI", "SET", "DISCARD"], *nodes.events());
    assert!(!nodes.has_moved());
}

#[rstest]
#[case::wrong_arity("ERR wrong number of arguments for 'set' command")]
#[case::cross_slot("CROSSSLOT Keys in request don't hash to the same slot")]
#[case::out_of_memory("OOM command not allowed when used memory > 'maxmemory'.")]
#[case::busy_script(
    "BUSY Redis is busy running a script. You can only call SCRIPT KILL or SHUTDOWN NOSAVE."
)]
#[case::loading("LOADING Redis is loading the dataset in memory")]
#[case::moved_to_another_slot("MOVED 3300 127.0.0.1:6380")]
#[case::asked_for_another_slot("ASK 3300 127.0.0.1:6380")]
#[case::asked_for_the_transaction_slot("ASK 123 127.0.0.1:6380")]
#[case::moved_without_a_slot("MOVED")]
#[case::relay_cross_slot(
    "CROSSSLOT Keys in request don't hash to the same slot (RELAY_ERR_REDIS; commands.c:16109)"
)]
fn testRejectedQueuedCommandIsReturnedRatherThanReportedAsWatchConflict(#[case] message: &str) {
    let node = replies(&[
        text("OK"),
        error(message),
        text("OK"),
        text("OK"),
        text("QUEUED"),
        values("value"),
    ]);
    let (mut strategy, _) = on_cluster(&node, Slots::fixed(123));
    strategy.initialize_transaction().unwrap();
    strategy.queue("SET").unwrap();
    assert_eq!(error(message), strategy.execute_transaction().unwrap());
    strategy.initialize_transaction().unwrap();
    strategy.queue("GET").unwrap();
    assert_eq!(values("value"), strategy.execute_transaction().unwrap());
    assert_sent(&["MULTI", "SET", "DISCARD", "MULTI", "GET", "EXEC"], &node);
    assert_kept_open(&node);
}

const REFUSED_MULTI: &[&str] = &["MULTI", "UNWATCH"];
const REFUSED_EXEC: &[&str] = &["MULTI", "SET", "EXEC", "UNWATCH"];

#[rstest]
#[case::multi_denied(
    "MULTI",
    "NOPERM User default has no permissions to run the 'multi' command",
    REFUSED_MULTI
)]
#[case::exec_aborted_by_oom(
    "EXEC",
    "EXECABORT Transaction discarded because of: OOM command not allowed when used memory > 'maxmemory'.",
    REFUSED_EXEC
)]
#[case::exec_aborted_by_a_busy_script(
    "EXEC",
    "EXECABORT Transaction discarded because of: BUSY Redis is busy running a script. You can only call SCRIPT KILL or SHUTDOWN NOSAVE.",
    REFUSED_EXEC
)]
#[case::exec_cross_slot(
    "EXEC",
    "CROSSSLOT Keys in request don't hash to the same slot",
    REFUSED_EXEC
)]
#[case::exec_moved_to_another_slot("EXEC", "MOVED 3300 127.0.0.1:6380", REFUSED_EXEC)]
#[case::multi_asked_for_the_transaction_slot("MULTI", "ASK 123 127.0.0.1:6380", REFUSED_MULTI)]
#[case::exec_asked_for_the_transaction_slot("EXEC", "ASK 123 127.0.0.1:6380", REFUSED_EXEC)]
fn testServerErrorFromMultiOrExecIsThrown(
    #[case] stage: &'static str,
    #[case] message: &'static str,
    #[case] sent: &[&str],
) {
    let node = FakeNode::new();
    let mut is_refusing = true;
    node.on_execute(move |command| {
        Ok(match command.id() {
            id if id == stage && is_refusing => {
                is_refusing = false;
                error(message)
            }
            "SET" | "GET" => text("QUEUED"),
            "EXEC" => values("value"),
            _ => text("OK"),
        })
    });
    let (mut strategy, _) = on_cluster(&node, Slots::fixed(123));
    strategy.initialize_transaction().unwrap();
    strategy.queue("SET").unwrap();
    let result = strategy.execute_transaction();
    assert_throws(result, ExceptionClass::Server, message);
    assert_sent(sent, &node);
    strategy.initialize_transaction().unwrap();
    strategy.queue("GET").unwrap();
    assert_eq!(values("value"), strategy.execute_transaction().unwrap());
    assert_sent(&[sent, &["MULTI", "GET", "EXEC"]].concat(), &node);
    assert_kept_open(&node);
}

#[rstest]
fn testTopologyErrorsOfTheTransactionSlotStayRetryable(
    #[values("SET", "EXEC")] stage: &'static str,
    #[values(
        MOVED,
        "MOVED 123 127.0.0.1:6380 (RELAY_ERR_REDIS; commands.c:16109)",
        "TRYAGAIN Multiple keys request during rehashing of slot",
        "TRYAGAIN Slot is being trimmed",
        "CLUSTERDOWN The cluster is down",
        "CLUSTERDOWN Hash slot not served",
        "READONLY You can't write against a read only replica."
    )]
    message: &'static str,
) {
    let node = FakeNode::new();
    let mut refusing = refusing(stage, message);
    let this = Shared::clone(&node);
    node.on_execute(move |command| refusing(command, &this));
    let (mut strategy, _) = on_cluster(&node, Slots::fixed(123));
    strategy.initialize_transaction().unwrap();
    strategy.queue("SET").unwrap();
    assert_eq!(NULL, strategy.execute_transaction().unwrap());
}

// NodeConnectionStrategyTest

/// A node with these parameters whose connection ends with `disconnect()`.
fn single(parameters: Parameters) -> (Shared<FakeNode>, NonClusterConnectionStrategy) {
    let node = FakeNode::with_parameters(parameters);
    node.track_connection();
    let strategy = NonClusterConnectionStrategy::new(node.connection());
    (node, strategy)
}

fn short_retries() -> Parameters {
    with_retry(ExponentialBackoff::new(1, 10, false), 3)
}

#[rstest]
#[case::node(Kind::Aggregate)]
#[case::replication(Kind::Replication)]
fn testExecuteCommand(#[case] kind: Kind) {
    let (node, mut strategy) = single(Parameters::default());
    node.on_execute_replies(vec![text("OK")]);
    if kind == Kind::Replication {
        let replication = FakeAggregate::holding(kind, &node, Slots::unknown());
        strategy = NonClusterConnectionStrategy::new(replication.connection());
    }
    let expected = Reply::Transaction(text("OK"));
    assert_eq!(expected, strategy.queue("GET").unwrap());
}

/// `NodeConnectionStrategyTest::testUnwatch`.
#[test]
fn unwatches_a_server() {
    let (node, mut strategy) = single(Parameters::default());
    node.on_execute_replies(vec![text("OK")]);
    assert_eq!(text("OK"), strategy.unwatch().unwrap());
    assert_sent(&["UNWATCH"], &node);
}

#[test]
fn testUnwatchWithRetries() {
    let (node, mut strategy) = single(three_retries());
    let failures = timeouts(&node).into_iter().map(Err);
    node.on_execute_results(failures.chain([Ok(text("OK"))]).collect());
    assert_eq!(text("OK"), strategy.unwatch().unwrap());
    assert_sent(&["UNWATCH"; 4], &node);
    assert_eq!(3, node.count("disconnect"));
}

#[test]
fn testMultiIsRetriedUntilTheTransactionReachesTheConnection() {
    let (node, mut strategy) = single(short_retries());
    let this = Shared::clone(&node);
    let mut multis = 0;
    node.on_execute(move |command| {
        if command.id() == "MULTI" {
            multis += 1;
            if multis % 2 == 1 {
                return Err(timeouts(&this).remove(0));
            }
        }
        Ok(match command.id() {
            "EXEC" => Response::Value(list(Vec::new())),
            _ => text("OK"),
        })
    });
    assert!(strategy.initialize_transaction().unwrap());
    let empty = Response::Value(list(Vec::new()));
    assert_eq!(empty, strategy.execute_transaction().unwrap());
    assert!(strategy.initialize_transaction().unwrap());
    assert_sent(&["MULTI", "MULTI", "EXEC", "MULTI", "MULTI"], &node);
}

#[test]
fn testMultiIsRetriedAfterAFailedConnect() {
    let (node, mut strategy) = single(short_retries());
    let refused = Exception::new(ExceptionClass::StreamInit, "Connection refused");
    node.on_execute_results(vec![Err(refused), Ok(text("OK"))]);
    assert!(strategy.initialize_transaction().unwrap());
    assert_sent(&["MULTI", "MULTI"], &node);
}

/// `discard()` or `unwatch()` of a server.
type EndOnNode = fn(&mut NonClusterConnectionStrategy) -> Result<Response, Exception>;

#[rstest]
#[case::discard(NonClusterConnectionStrategy::discard)]
#[case::unwatch(NonClusterConnectionStrategy::unwatch)]
fn testMultiIsRetriedAgainOnceTheTransactionEnds(#[case] end: EndOnNode) {
    let (node, mut strategy) = single(short_retries());
    let timeout = timeouts(&node).remove(0);
    let ok = || Ok(text("OK"));
    node.on_execute_results(vec![ok(), ok(), Err(timeout), ok()]);
    strategy.initialize_transaction().unwrap();
    end(&mut strategy).unwrap();
    assert!(strategy.initialize_transaction().unwrap());
    assert_eq!(4, node.count("executeCommand"));
}

#[test]
fn testCommandsAfterWatchFailUntilUnwatchOnceTheConnectionIsLost() {
    let (node, mut strategy) = single(short_retries());
    let timeout = timeouts(&node).remove(0);
    node.on_execute_results(vec![Ok(text("OK")), Err(timeout), Ok(text("OK"))]);
    strategy.watch(vals!["foo"]).unwrap();
    assert_throws(strategy.read("GET"), ExceptionClass::Timeout, "");
    assert_throws(strategy.read("GET"), ExceptionClass::Connection, LOST);
    assert_sent(&["WATCH", "GET"], &node);
    assert_eq!(status("OK"), strategy.unwatch().unwrap());
    assert_eq!(Reply::Bypass(text("OK")), strategy.read("GET").unwrap());
    assert_sent(&["WATCH", "GET", "GET"], &node);
    assert_eq!(1, node.count("disconnect"));
}

#[test]
fn testDiscardEndsATransactionWhoseConnectionWasLost() {
    let (node, mut strategy) = single(short_retries());
    let failure = lost(&node);
    node.on_execute_results(vec![Ok(text("OK")), Err(failure), Ok(text("OK"))]);
    strategy.initialize_transaction().unwrap();
    let result = strategy.queue("SET");
    assert_throws(result, ExceptionClass::Connection, "Connection lost");
    let result = strategy.execute_transaction();
    assert_throws(result, ExceptionClass::Connection, LOST);
    assert_eq!(status("OK"), strategy.discard().unwrap());
    assert_sent(&["MULTI", "SET"], &node);
    assert!(strategy.initialize_transaction().unwrap());
    assert_sent(&["MULTI", "SET", "MULTI"], &node);
    assert_eq!(1, node.count("disconnect"));
}

#[rstest]
#[case::transaction_discarded(PREVIOUS_ERRORS, 0)]
#[case::exec_rejected_while_multi_stays_open(
    "BUSY Redis is busy running a script. You can only call SCRIPT KILL or SHUTDOWN NOSAVE.",
    1
)]
fn testRejectedExecClosesTheConnectionUnlessTheTransactionWasDiscarded(
    #[case] message: &str,
    #[case] disconnects: usize,
) {
    let (node, mut strategy) = single(Parameters::default());
    node.on_execute_replies(vec![text("OK"), error(message), text("OK")]);
    strategy.initialize_transaction().unwrap();
    let result = strategy.execute_transaction();
    assert_throws(result, ExceptionClass::Server, message);
    assert!(strategy.initialize_transaction().unwrap());
    assert_eq!(disconnects, node.count("disconnect"));
}

// ReplicationConnectionStrategyTest

#[test]
fn testCommandsAfterMultiGoOnlyToTheConnectionHoldingTheTransaction() {
    let (master, _) = single(Parameters::default());
    master.on_execute_replies(vec![text("OK"), text("QUEUED"), values("OK")]);
    let replication = FakeAggregate::holding(Kind::Replication, &master, Slots::unknown());
    let mut strategy = NonClusterConnectionStrategy::new(replication.connection());
    assert!(strategy.initialize_transaction().unwrap());
    let queued = Reply::Transaction(text("QUEUED"));
    assert_eq!(queued, strategy.queue("SET").unwrap());
    assert_eq!(values("OK"), strategy.execute_transaction().unwrap());
    assert_eq!(["MULTI"], *replication.executed());
}

// ConnectionStrategyResolverTest

#[rstest]
#[case::with_cluster_connection(
    FakeAggregate::new(Kind::Cluster).connection(),
    "ClusterConnectionStrategy"
)]
#[case::with_node_connection(FakeNode::new().connection(), "NonClusterConnectionStrategy")]
#[case::with_replication_connection(
    FakeAggregate::new(Kind::Replication).connection(),
    "NonClusterConnectionStrategy"
)]
fn testResolve(#[case] connection: SharedConnection, #[case] expected: &str) {
    let strategy = ConnectionStrategyResolver.resolve(&connection).unwrap();
    let strategy = format!("{strategy:?}");
    assert!(strategy.starts_with(expected), "{strategy}");
}

#[test]
fn testResolveThrowsExceptionOnNonExistingCOnnection() {
    let connection = FakeAggregate::new(Kind::Aggregate).connection();
    assert_throws(
        ConnectionStrategyResolver.resolve(&connection),
        ExceptionClass::InvalidArgument,
        "Cannot resolve strategy associated with this connection type",
    );
}
