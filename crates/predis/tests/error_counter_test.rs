//! Port of tests/Predis/Observability/ErrorCounterTest.php.
//!
//! Upstream: predis/predis tests/Predis/Observability/ErrorCounterTest.php

#![expect(
    clippy::significant_drop_tightening,
    reason = "the metrics belong to one test until it ends"
)]

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::cluster::RedisStrategy;
use php2rs_predis_predis::command::Definition;
use php2rs_predis_predis::connection::cluster::RedisCluster;
use php2rs_predis_predis::connection::{AggregateConnection as _, NodeConnection as _};
use php2rs_predis_predis::observability::{self, metric_group};
use php2rs_predis_predis::{
    Client, Command, Exception, ExceptionClass, Options, Parameters, Response, Status,
};
use rstest::rstest;

use crate::fake_connection::{FakeAggregate, FakeNode, Kind, Slots};
use crate::metrics::{
    Instruments, Metrics, NoFactory, assert_attributes, attribute, boom, client_of,
    client_returning, cluster_of, column, counter, error, in_transaction, instruments_of, library,
    names, node, retrying_node, transactional_node, without_exceptions,
};
use crate::mock_connection::Shared;
use crate::support::{assert_throws, assoc, list, vals};

const ERRORS: &str = "redis.client.errors";
const INTERNAL: &str = "redis.client.errors.internal";
const CATEGORY: &str = "redis.client.errors.category";
const RETRIES: &str = "redis.client.operation.retry_attempts";
const TYPE: &str = "error.type";
const STATUS: &str = "db.response.status_code";
const PORT: &str = "server.port";
const NO_AUTH: &str = "NOAUTH Authentication required.";

fn enable() -> Metrics {
    Metrics::enable(&[metric_group::RESILIENCY], &[])
}

fn bar() -> Response {
    Response::Value("bar".into())
}

fn ok() -> Response {
    Response::Status(Status::new("OK"))
}

fn get(client: &Client) -> Result<Response, Exception> {
    client.call("get", vals!["foo"])
}

/// A node whose commands all get this reply.
fn node_replying(message: &str) -> Shared<FakeNode> {
    let node = node("tcp://127.0.0.1:6379");
    let reply = error(message);
    node.on_execute(move |_| Ok(reply.clone()));
    node
}

/// The one error that was counted.
#[track_caller]
fn only(metrics: &Metrics) -> PhpArray {
    let mut errors = metrics.recorded(ERRORS);
    assert_eq!(1, errors.len(), "{errors:?}");
    errors.remove(0)
}

#[track_caller]
fn assert_has(expected: &[(&str, Value)], attributes: &PhpArray) {
    for (name, value) in expected {
        assert_eq!(*value, attribute(attributes, name), "{name}");
    }
}

/// `$client->transaction(...)` of one command.
fn transaction(
    client: &Client,
    command: &str,
    arguments: &[Value],
) -> Result<Option<Vec<Response>>, Exception> {
    client.transaction_with(None, |transaction| {
        transaction.call(command, arguments.to_vec()).map(drop)
    })
}

#[test]
fn testCreatesCounterOnlyWhenResiliencyGroupIsEnabled() {
    let made = instruments_of(&[("enabled_metric_groups", names(&[metric_group::RESILIENCY]))]);
    assert_eq!(vec![counter(ERRORS, "{error}")], made);
    let made = instruments_of(&[("enabled_metric_groups", names(&[metric_group::COMMAND]))]);
    assert!(made.iter().all(|made| made.advisory.is_some()));
}

#[test]
fn testCountsServerErrorReturnedToApplication() {
    let metrics = enable();
    let node = node("tcp://redis.example:6380?database=5");
    node.on_execute_replies(vec![error("WRONGTYPE Operation against a key")]);
    assert_throws(get(&client_of(&node)), ExceptionClass::Server, "WRONGTYPE");
    assert_attributes(
        &[
            ("db.system.name", "redis".into()),
            ("redis.client.library", library()),
            ("server.address", "redis.example".into()),
            (PORT, 6380.into()),
            ("network.peer.address", "redis.example".into()),
            ("network.peer.port", 6380.into()),
            (TYPE, "ServerException".into()),
            (STATUS, "WRONGTYPE".into()),
            (CATEGORY, "server".into()),
            (INTERNAL, false.into()),
            (RETRIES, 0.into()),
        ],
        &only(&metrics),
    );
}

#[test]
fn testCountsErrorReturnedAsResponseAndIgnoresCommandFilters() {
    let filter = [("exclude_commands", names(&["GET"]))];
    let metrics = Metrics::enable(&[metric_group::RESILIENCY], &filter);
    get(&without_exceptions(&node_replying(NO_AUTH))).unwrap();
    assert_has(
        &[(CATEGORY, "auth".into()), (INTERNAL, false.into())],
        &only(&metrics),
    );
}

#[rstest]
fn testCountsFailureOfScriptCommandThatFallsBackToEvalOnce(
    #[values(true, false)] exceptions: bool,
) {
    let metrics = enable();
    let command = Command::new(Definition::script("Mock_ScriptCommand", "return 1", 0));
    let node = node("tcp://127.0.0.1:6379");
    node.on_execute_replies(vec![
        error("NOSCRIPT No matching script."),
        error("ERR Error running script"),
    ]);
    let client = if exceptions {
        client_of(&node)
    } else {
        without_exceptions(&node)
    };
    assert_eq!(exceptions, client.execute_command(&command).is_err());
    assert_has(
        &[(STATUS, "ERR".into()), (INTERNAL, false.into())],
        &only(&metrics),
    );
}

#[test]
fn testCountsErrorRaisedWhileBuildingFluentTransaction() {
    let metrics = enable();
    let client = client_of(&node_replying(NO_AUTH));
    let mut transaction = client.create_transaction(None).unwrap();
    transaction.call("set", vals!["foo", "bar"]).unwrap_err();
    assert_has(
        &[(INTERNAL, false.into()), (PORT, 6379.into())],
        &only(&metrics),
    );
}

#[test]
fn testCountsErrorRaisedInTransactionCallbackOnce() {
    let metrics = enable();
    let client = client_of(&node_replying(NO_AUTH));
    transaction(&client, "set", &vals!["foo", "bar"]).unwrap_err();
    only(&metrics);
}

#[test]
fn testClassifiesCommandRejectedWhileQueuedInTransactionByItsReply() {
    let metrics = enable();
    let node = node("tcp://127.0.0.1:6379");
    node.set_connected();
    node.on_execute(|command| {
        Ok(if command.id() == "SET" {
            error("NOPERM this user has no permissions to run the set command")
        } else {
            ok()
        })
    });
    let result = transaction(&client_of(&node), "set", &vals!["foo", "bar"]);
    let exception = result.unwrap_err();
    assert_eq!(ExceptionClass::AbortedMultiExec, exception.class);
    assert_eq!(
        ExceptionClass::Server,
        exception.previous.as_ref().unwrap().class
    );
    assert_has(
        &[
            (TYPE, "ServerException".into()),
            (STATUS, "NOPERM".into()),
            (CATEGORY, "auth".into()),
        ],
        &only(&metrics),
    );
}

#[test]
fn testCountsRedirectionThatMakesClusterTransactionRetry() {
    let metrics = enable();
    let slot = RedisStrategy::new().slot_by_key(b"foo");
    let seed = node("tcp://127.0.0.1:6379");
    seed.on_execute(move |command| {
        Ok(if command.id() == "GET" {
            error(&format!("MOVED {slot} 127.0.0.1:6380"))
        } else {
            ok()
        })
    });
    let target = node("tcp://127.0.0.1:6380");
    target.on_execute(|command| {
        Ok(if command.id() == "CLUSTER" {
            let node = list(vals!["127.0.0.1", 6380]);
            let slots = list(vec![0.into(), 16_383.into(), node]);
            Response::Value(list(vec![slots]))
        } else {
            in_transaction(command.id(), vals!["bar"])
        })
    });
    let parameters = Parameters::new(&assoc(&[("protocol", 2.into())]));
    let factory = Shared::new(NoFactory::giving(&target));
    let cluster = RedisCluster::new(factory, parameters, None, None);
    cluster.add(seed.shared().unwrap());
    let client = Client::from_connection(Shared::new(cluster), Options::default());
    let options = assoc(&[("retry", 1.into())]);
    let responses = client
        .transaction_with(Some(&options), |transaction| {
            transaction.call("get", vals!["foo"]).map(drop)
        })
        .unwrap();
    let responses = responses.unwrap().into_iter().map(Response::into_value);
    assert_eq!(vals!["bar"], responses.collect::<Vec<_>>());
    assert_has(
        &[
            (TYPE, "ServerException".into()),
            (STATUS, "MOVED".into()),
            (PORT, 6379.into()),
            (INTERNAL, true.into()),
        ],
        &only(&metrics),
    );
}

#[test]
fn testCountsReplyThatAbortsClusterTransactionWithoutRetriesLeft() {
    let metrics = enable();
    let node = node("tcp://127.0.0.1:6379");
    node.on_execute(|command| {
        Ok(if command.id() == "GET" {
            error("CLUSTERDOWN The cluster is down")
        } else {
            ok()
        })
    });
    let client = Client::from_connection(cluster_of(&[&node]), Options::default());
    let result = transaction(&client, "get", &vals!["foo"]);
    assert_throws(result, ExceptionClass::AbortedMultiExec, "");
    assert_has(
        &[
            (TYPE, "ServerException".into()),
            (STATUS, "CLUSTERDOWN".into()),
            (PORT, 6379.into()),
            (INTERNAL, false.into()),
        ],
        &only(&metrics),
    );
}

#[test]
fn testCountsErrorOfCommandExecutedWhileAnotherOperationIsMeasured() {
    let metrics = enable();
    let failing = node_replying("WRONGTYPE Operation against a key");
    let other = without_exceptions(&failing);
    let node = transactional_node();
    client_of(&node)
        .transaction_with(None, |transaction| {
            get(&other)?;
            transaction.call("set", vals!["foo", "bar"]).map(drop)
        })
        .unwrap();
    assert_has(&[(STATUS, "WRONGTYPE".into())], &only(&metrics));
}

#[test]
fn testDoesNotCountSuccessfulOperations() {
    let metrics = enable();
    let client = client_returning("bar");
    assert_eq!(Value::from("bar"), get(&client).unwrap().into_value());
    assert_eq!(metrics.recorded(ERRORS), [] as [PhpArray; 0]);
}

#[test]
fn testCountsRetriedFailuresAsInternalErrors() {
    let metrics = enable();
    let node = retrying_node(3);
    node.on_execute_results(vec![Err(boom(&node)), Err(boom(&node)), Ok(bar())]);
    get(&client_of(&node)).unwrap();
    let errors = metrics.recorded(ERRORS);
    assert_eq!(2, errors.len());
    for (attempt, attributes) in (0_i64..).zip(&errors) {
        assert_has(
            &[
                (TYPE, "ConnectionException".into()),
                (CATEGORY, "network".into()),
                (INTERNAL, true.into()),
                (RETRIES, attempt.into()),
                ("server.address", "127.0.0.1".into()),
            ],
            attributes,
        );
    }
}

#[test]
fn testCountsRetriedFailureThatIsNotCommunicationErrorWithItsNode() {
    let metrics = enable();
    let node = retrying_node(3);
    let refused = Exception::new(ExceptionClass::StreamInit, "Connection refused");
    node.on_execute_results(vec![Err(refused), Ok(bar())]);
    get(&client_of(&node)).unwrap();
    assert_has(
        &[
            (INTERNAL, true.into()),
            ("server.address", "127.0.0.1".into()),
            (PORT, 6379.into()),
        ],
        &only(&metrics),
    );
}

/// A node with one retry, whose commands all fail.
fn failing_node() -> Shared<FakeNode> {
    let node = retrying_node(1);
    let exception = Exception::new(ExceptionClass::Connection, "boom");
    let this = Shared::downgrade(&node);
    node.on_execute(move |_| {
        let connection = this.upgrade().and_then(|node| node.shared());
        Err(Exception {
            connection,
            ..exception.clone()
        })
    });
    node
}

#[test]
fn testCountsRetriesOfEachFluentTransactionCommandFromZero() {
    let metrics = enable();
    let node = failing_node();
    let client = client_of(&node);
    for _ in 0..2 {
        let mut transaction = client.create_transaction(None).unwrap();
        let result = transaction.call("set", vals!["foo", "bar"]);
        assert_throws(result, ExceptionClass::Connection, "boom");
    }
    let errors = metrics.recorded(ERRORS);
    assert_eq!(vals![true, false, true, false], column(&errors, INTERNAL));
    assert_eq!(vals![0, 1, 0, 1], column(&errors, RETRIES));
}

#[test]
fn testDoesNotCountRetriesMadeOutsideOfOperation() {
    let metrics = enable();
    let node = node("tcp://127.0.0.1:6379");
    let collector = observability::collector().unwrap();
    collector.record_retry(&boom(&node));
    collector.record_retry(&boom(&node));
    let errors = metrics.recorded(ERRORS);
    assert_eq!(vals![true, true], column(&errors, INTERNAL));
    assert_eq!(vals![0, 0], column(&errors, RETRIES));
}

#[test]
fn testDoesNotResolveNodeOfSuccessfulOperationWhenDurationIsNotTracked() {
    let metrics = enable();
    let node = node("tcp://127.0.0.1:6379");
    node.on_execute_replies(vec![bar()]);
    let replication = FakeAggregate::holding(Kind::Replication, &node, Slots::unknown());
    let client = Client::from_connection(replication.connection(), Options::default());
    assert_eq!(Value::from("bar"), get(&client).unwrap().into_value());
    assert_eq!(metrics.recorded(ERRORS), [] as [PhpArray; 0]);
}

#[test]
fn testCountsFinalErrorAfterRetriesAreExhausted() {
    let metrics = enable();
    let node = failing_node();
    assert_throws(get(&client_of(&node)), ExceptionClass::Connection, "boom");
    let errors = metrics.recorded(ERRORS);
    assert_eq!(vals![true, false], column(&errors, INTERNAL));
    assert_eq!(vals![0, 1], column(&errors, RETRIES));
}

#[rstest]
#[case::noauth("NOAUTH Authentication required.", "auth", Some("NOAUTH"))]
#[case::wrongpass("WRONGPASS invalid username-password pair", "auth", Some("WRONGPASS"))]
#[case::noperm("NOPERM this user has no permissions", "auth", Some("NOPERM"))]
#[case::invalid_password("ERR invalid password", "auth", Some("ERR"))]
#[case::auth_arguments(
    "ERR wrong number of arguments for 'AUTH' command",
    "auth",
    Some("ERR")
)]
#[case::no_password_set("ERR Client sent AUTH, but no password is set", "auth", Some("ERR"))]
#[case::no_password_configured(
    "ERR AUTH <password> called without any password configured for the default user. Are you sure your configuration is correct?",
    "auth",
    Some("ERR")
)]
#[case::loading(
    "LOADING Redis is loading the dataset in memory",
    "network",
    Some("LOADING")
)]
#[case::max_clients("ERR max number of clients reached", "network", Some("ERR"))]
#[case::ldap("ERR problem with LDAP service", "network", Some("ERR"))]
#[case::generic_err("ERR unknown command", "server", Some("ERR"))]
#[case::clusterdown("CLUSTERDOWN The cluster is down", "server", Some("CLUSTERDOWN"))]
#[case::module_code("SEARCH_SYNTAX bad query", "server", Some("SEARCH_SYNTAX"))]
#[case::no_error_code("Syntax error at offset 3", "server", None)]
fn testClassifiesErrorsLikeRedisPy(
    #[case] message: &str,
    #[case] category: &str,
    #[case] status: Option<&str>,
) {
    let metrics = enable();
    get(&client_of(&node_replying(message))).unwrap_err();
    assert_has(
        &[
            (TYPE, "ServerException".into()),
            (CATEGORY, category.into()),
            (STATUS, status.map_or(Value::Null, Value::from)),
        ],
        &only(&metrics),
    );
}

#[rstest]
#[case::client_error(ExceptionClass::Client, "ClientException", "server")]
#[case::foreign_error(ExceptionClass::Runtime, "RuntimeException", "other")]
fn classifies_exceptions(
    #[case] class: ExceptionClass,
    #[case] kind: &str,
    #[case] category: &str,
) {
    let metrics = enable();
    let node = node("tcp://127.0.0.1:6379");
    node.on_execute_results(vec![Err(Exception::new(class, "boom"))]);
    assert_throws(get(&client_of(&node)), class, "boom");
    assert_has(
        &[
            (TYPE, kind.into()),
            (CATEGORY, category.into()),
            (STATUS, Value::Null),
        ],
        &only(&metrics),
    );
}

#[test]
fn testCountsClusterRedirectionAsInternalError() {
    let metrics = enable();
    let command = Command::create("get", vals!["node:1001"]).unwrap();
    let owner = node_replying("MOVED 1970 127.0.0.1:6380");
    let target = node("tcp://127.0.0.1:6380");
    target.on_execute_replies(vec![bar()]);
    let reply = cluster_of(&[&owner, &target]).execute(&command).unwrap();
    assert_eq!(Value::from("bar"), reply.into_value());
    assert_has(
        &[
            (TYPE, "ServerException".into()),
            (STATUS, "MOVED".into()),
            (INTERNAL, true.into()),
            (PORT, 6379.into()),
        ],
        &only(&metrics),
    );
}

#[test]
fn testRecordingFailureDoesNotBreakCommand() {
    let metrics = Metrics::enable_with(Instruments::Failing, &[metric_group::RESILIENCY], &[]);
    let client = client_of(&node_replying("ERR failure"));
    assert_throws(get(&client), ExceptionClass::Server, "ERR failure");
    only(&metrics);
}
