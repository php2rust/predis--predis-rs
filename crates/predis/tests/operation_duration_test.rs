//! Port of tests/Predis/Observability/OperationDurationTest.php.
//!
//! Upstream: predis/predis tests/Predis/Observability/OperationDurationTest.php

#![expect(
    clippy::significant_drop_tightening,
    reason = "the metrics belong to one test until it ends"
)]

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::command::Definition;
use php2rs_predis_predis::observability::{MetricsCollector, MetricsConfig, metric_group};
use php2rs_predis_predis::{Client, Command, Exception, ExceptionClass, Options, Response, Status};

use crate::metrics::{
    Instruments, Meter, Metrics, assert_attributes, attribute, boom, client_of, client_returning,
    cluster_of, error, histogram, in_transaction, instruments_of, library, names, node,
    retrying_node, without_exceptions,
};
use crate::support::{assert_throws, assoc, list, vals};

const DURATION: &str = "db.client.operation.duration";
const NAME: &str = "db.operation.name";
const RETRIES: &str = "redis.client.operation.retry_attempts";
const TYPE: &str = "error.type";
const CATEGORY: &str = "redis.client.errors.category";
const STATUS: &str = "db.response.status_code";
const PORT: &str = "server.port";
const WRONG_TYPE: &str = "WRONGTYPE Operation against a key";

fn enable(options: &[(&str, Value)]) -> Metrics {
    Metrics::enable(&[metric_group::COMMAND], options)
}

fn bar() -> Response {
    Response::Value("bar".into())
}

fn get(client: &Client) -> Result<Value, Exception> {
    client.call("get", vals!["foo"]).map(Response::into_value)
}

/// The attributes of the one record, or the last.
fn last(metrics: &Metrics, expected: usize) -> PhpArray {
    let mut records = metrics.recorded(DURATION);
    assert_eq!(expected, records.len());
    records.pop().unwrap()
}

#[track_caller]
fn assert_has(expected: &[(&str, Value)], attributes: &PhpArray) {
    for (name, value) in expected {
        assert_eq!(*value, attribute(attributes, name), "{name}");
    }
}

#[test]
fn testCreatesHistogramWithConfiguredBuckets() {
    let made = instruments_of(&[
        ("enabled_metric_groups", names(&[metric_group::COMMAND])),
        ("buckets_operation_duration", list(vals![0.1, 1])),
    ]);
    assert_eq!(vec![histogram(DURATION, vals![0.1, 1])], made);
}

#[test]
fn testDoesNotCreateHistogramWhenCommandGroupIsDisabled() {
    // the instruments of upstream's mock are not enabled
    let meter = Meter::new(Instruments::Disabled);
    let group = names(&[metric_group::RESILIENCY]);
    let config = MetricsConfig::new(&assoc(&[("enabled_metric_groups", group)])).unwrap();
    let collector = MetricsCollector::new(&meter, config);
    assert!(meter.made().iter().all(|made| made.advisory.is_none()));
    assert!(!collector.tracks_operation("GET"));
}

#[test]
fn testRecordsDurationOfSuccessfulCommand() {
    let metrics = enable(&[]);
    let node = node("tcp://redis.example:6380?database=5");
    node.on_execute_replies(vec![bar()]);
    assert_eq!(Value::from("bar"), get(&client_of(&node)).unwrap());
    let records = metrics.amounts(DURATION);
    assert_eq!(1, records.len());
    assert!(records[0].0 >= 0.0);
    assert_attributes(
        &[
            ("db.system.name", "redis".into()),
            ("redis.client.library", library()),
            (NAME, "GET".into()),
            ("db.namespace", "5".into()),
            ("server.address", "redis.example".into()),
            (PORT, 6380.into()),
            ("network.peer.address", "redis.example".into()),
            ("network.peer.port", 6380.into()),
            (RETRIES, 0.into()),
        ],
        &records[0].1,
    );
}

#[test]
fn testRecordsServerErrorThrownAsException() {
    let metrics = enable(&[]);
    let node = node("tcp://127.0.0.1:6379");
    node.on_execute_replies(vec![error(WRONG_TYPE)]);
    assert_throws(get(&client_of(&node)), ExceptionClass::Server, WRONG_TYPE);
    assert_has(
        &[
            (TYPE, "ServerException".into()),
            (STATUS, "WRONGTYPE".into()),
            (CATEGORY, "server".into()),
        ],
        &last(&metrics, 1),
    );
}

#[test]
fn testRecordsServerErrorReturnedAsResponse() {
    let metrics = enable(&[]);
    let node = node("tcp://127.0.0.1:6379");
    node.on_execute_replies(vec![error("NOAUTH Authentication required.")]);
    let response = without_exceptions(&node).call("get", vals!["foo"]);
    assert!(matches!(response, Ok(Response::Error(_))));
    assert_has(
        &[(STATUS, "NOAUTH".into()), (CATEGORY, "auth".into())],
        &last(&metrics, 1),
    );
}

#[test]
fn testRecordsRetryAttemptsOfCommandThatEventuallySucceeds() {
    let metrics = enable(&[]);
    let node = retrying_node(3);
    node.on_execute_results(vec![Err(boom(&node)), Err(boom(&node)), Ok(bar())]);
    assert_eq!(Value::from("bar"), get(&client_of(&node)).unwrap());
    assert_eq!(3, node.count("executeCommand"));
    let record = last(&metrics, 1);
    assert_has(&[(RETRIES, 2.into()), (TYPE, Value::Null)], &record);
}

#[test]
fn testRecordsNetworkErrorAndResetsRetryAttemptsBetweenOperations() {
    let metrics = enable(&[]);
    let node = retrying_node(1);
    node.on_execute_results(vec![Err(boom(&node)), Err(boom(&node)), Ok(bar())]);
    let client = client_of(&node);
    assert_throws(get(&client), ExceptionClass::Connection, "boom");
    assert_has(
        &[
            (TYPE, "ConnectionException".into()),
            (CATEGORY, "network".into()),
            (RETRIES, 1.into()),
            (STATUS, Value::Null),
        ],
        &last(&metrics, 1),
    );
    get(&client).unwrap();
    assert_has(&[(RETRIES, 0.into())], &last(&metrics, 2));
}

#[test]
fn testRecordsServerErrorThatRefusedConnection() {
    let metrics = enable(&[]);
    let node = node("tcp://127.0.0.1:6379");
    let refused = "WRONGPASS invalid username-password pair";
    let message = format!("Failed: {refused} [tcp://127.0.0.1:6379]");
    let exception = Exception::communication(ExceptionClass::Connection, &*node, message, 0)
        .with_previous(Exception::new(ExceptionClass::Server, refused));
    node.on_execute_results(vec![Err(exception)]);
    assert_throws(get(&client_of(&node)), ExceptionClass::Connection, refused);
    assert_has(
        &[
            (TYPE, "ServerException".into()),
            (STATUS, "WRONGPASS".into()),
            (CATEGORY, "auth".into()),
            (PORT, 6379.into()),
        ],
        &last(&metrics, 1),
    );
}

#[test]
fn testKeepsRetryAttemptsOfScriptCommandThatFallsBackToEval() {
    let metrics = enable(&[]);
    let command = Command::new(Definition::script("Mock_ScriptCommand", "return 1", 0));
    let node = retrying_node(3);
    node.on_execute_results(vec![
        Err(boom(&node)),
        Ok(error("NOSCRIPT No matching script.")),
        Ok(Response::Value(1.into())),
    ]);
    let reply = client_of(&node).execute_command(&command).unwrap();
    assert_eq!(Value::Int(1), reply.into_value());
    assert_eq!(3, node.count("executeCommand"));
    let records = metrics.recorded(DURATION);
    assert_eq!(2, records.len());
    assert_has(&[(NAME, "EVAL".into()), (RETRIES, 0.into())], &records[0]);
    assert_has(
        &[(NAME, "EVALSHA".into()), (RETRIES, 1.into())],
        &records[1],
    );
}

#[test]
fn testRecordsNodeThatServedCommandAfterAskRedirect() {
    let metrics = enable(&[]);
    let owner = node("tcp://127.0.0.1:6379");
    owner.on_execute_replies(vec![error("ASK 1970 127.0.0.1:6380"), bar()]);
    let importing = node("tcp://127.0.0.1:6380");
    importing.on_execute_replies(vec![Response::Status(Status::new("OK")), bar()]);
    let client = Client::from_connection(cluster_of(&[&owner, &importing]), Options::default());
    for port in [6380, 6379] {
        let reply = client.call("get", vals!["node:1001"]).unwrap();
        assert_eq!(Value::from("bar"), reply.into_value());
        let records = metrics.recorded(DURATION);
        assert_has(&[(PORT, port.into())], records.last().unwrap());
    }
    assert_eq!(2, importing.count("executeCommand"));
}

#[test]
fn testRecordsOtherErrors() {
    let metrics = enable(&[]);
    let node = node("tcp://127.0.0.1:6379");
    node.on_execute_results(vec![Err(Exception::new(ExceptionClass::Runtime, "boom"))]);
    assert_throws(get(&client_of(&node)), ExceptionClass::Runtime, "boom");
    assert_has(
        &[
            (TYPE, "RuntimeException".into()),
            (CATEGORY, "other".into()),
        ],
        &last(&metrics, 1),
    );
}

#[test]
fn testHonorsCommandFilters() {
    let metrics = enable(&[("exclude_commands", names(&["get"]))]);
    let client = client_returning("bar");
    get(&client).unwrap();
    client.call("echo", vals!["foo"]).unwrap();
    assert_has(&[(NAME, "ECHO".into())], &last(&metrics, 1));
}

#[test]
fn testDoesNotRecordWhenInstrumentIsDisabled() {
    let metrics = Metrics::enable_with(Instruments::Disabled, &[metric_group::COMMAND], &[]);
    assert_eq!(Value::from("bar"), get(&client_returning("bar")).unwrap());
    assert_eq!(metrics.recorded(DURATION), [] as [PhpArray; 0]);
}

#[test]
fn testRecordingFailureDoesNotBreakCommand() {
    let metrics = Metrics::enable_with(Instruments::Failing, &[metric_group::COMMAND], &[]);
    assert_eq!(Value::from("bar"), get(&client_returning("bar")).unwrap());
    last(&metrics, 1);
}

#[test]
fn testRecordsRawCommand() {
    let metrics = enable(&[]);
    let node = node("tcp://127.0.0.1:6379");
    node.on_execute_replies(vec![error("ERR unknown command")]);
    let (reply, is_error) = client_of(&node).execute_raw(&vals!["foo", "bar"]).unwrap();
    assert!(is_error);
    assert_eq!(Value::from("ERR unknown command"), reply);
    assert_has(
        &[(NAME, "FOO".into()), (STATUS, "ERR".into())],
        &last(&metrics, 1),
    );
}

#[test]
fn testRecordsUnixSocketAndPeerAddress() {
    let metrics = enable(&[]);
    let node = node(assoc(&[
        ("scheme", "unix".into()),
        ("path", "/tmp/redis.sock".into()),
    ]));
    node.on_peer_names(&[Some("[::1]:6379")]);
    node.on_execute_replies(vec![bar()]);
    get(&client_of(&node)).unwrap();
    assert_has(
        &[
            ("server.address", "/tmp/redis.sock".into()),
            (PORT, Value::Null),
            ("network.peer.address", "::1".into()),
            ("network.peer.port", 6379.into()),
        ],
        &last(&metrics, 1),
    );
}

#[test]
fn testRecordsConfiguredAddressAsPeerUntilPeerNameIsKnown() {
    let metrics = enable(&[]);
    let node = node("tcp://redis.local:6380");
    let known = Some("10.0.0.5:6379");
    node.on_peer_names(&[None, known, known]);
    node.on_execute_replies(vec![bar(), bar(), bar()]);
    let client = client_of(&node);
    for _ in 0..3 {
        get(&client).unwrap();
    }
    let records = metrics.recorded(DURATION);
    for (record, (host, port)) in records.iter().zip([
        ("redis.local", 6380),
        ("10.0.0.5", 6379),
        ("10.0.0.5", 6379),
    ]) {
        assert_has(
            &[
                ("network.peer.address", host.into()),
                ("network.peer.port", port.into()),
            ],
            record,
        );
    }
    assert_eq!(records[1], records[2]);
}

#[test]
fn testRecordsNodeOfClusterCommandThatGotErrorReply() {
    let metrics = enable(&[]);
    let node = node("tcp://127.0.0.1:6379");
    node.on_execute_replies(vec![error(WRONG_TYPE)]);
    let client = Client::from_connection(cluster_of(&[&node]), Options::default());
    assert_throws(
        client.call("lpush", vals!["node:1001", "x"]),
        ExceptionClass::Server,
        WRONG_TYPE,
    );
    assert_has(
        &[
            (STATUS, "WRONGTYPE".into()),
            ("server.address", "127.0.0.1".into()),
            (PORT, 6379.into()),
        ],
        &last(&metrics, 1),
    );
}

#[test]
fn testRecordsNodeOfClusterTransaction() {
    let metrics = enable(&[]);
    let node = node("tcp://127.0.0.1:6379");
    node.on_execute(|command| Ok(in_transaction(command.id(), vals!["OK"])));
    let client = Client::from_connection(cluster_of(&[&node]), Options::default());
    client
        .transaction_with(None, |transaction| {
            transaction.call("set", vals!["node:1001", "x"]).map(drop)
        })
        .unwrap();
    assert_has(
        &[
            (NAME, "MULTI".into()),
            ("server.address", "127.0.0.1".into()),
            (PORT, 6379.into()),
        ],
        &last(&metrics, 1),
    );
}

#[test]
fn testRecordsPipelineAsSingleOperation() {
    let metrics = enable(&[]);
    let node = node("tcp://127.0.0.1:6379");
    node.on_read_response_replies(vec![Response::Status(Status::new("OK")), bar()]);
    let commands = vec![("set", vals!["foo", "bar"]), ("get", vals!["foo"])];
    let responses = client_of(&node).pipeline(commands).unwrap();
    assert_eq!(2, responses.len());
    assert_has(
        &[
            (NAME, "PIPELINE".into()),
            ("db.operation.batch.size", Value::Null),
            ("server.address", "127.0.0.1".into()),
        ],
        &last(&metrics, 1),
    );
}

#[test]
fn testRecordsTransactionAsSingleOperation() {
    let metrics = enable(&[("include_commands", names(&["MULTI"]))]);
    let node = node("tcp://127.0.0.1:6379");
    node.set_connected();
    node.on_execute(|command| Ok(in_transaction(command.id(), vals!["OK", "bar"])));
    let responses = client_of(&node)
        .transaction_with(None, |transaction| {
            transaction.call("set", vals!["foo", "bar"])?;
            transaction.call("get", vals!["foo"]).map(drop)
        })
        .unwrap();
    assert_eq!(2, responses.unwrap().len());
    assert_has(&[(NAME, "MULTI".into())], &last(&metrics, 1));
}

#[test]
fn testRecordsRetryAttemptsOfTransactionAbortedByServer() {
    let metrics = enable(&[("include_commands", names(&["MULTI"]))]);
    let node = node("tcp://127.0.0.1:6379");
    node.set_connected();
    let mut is_aborted = true;
    node.on_execute(move |command| {
        if command.id() == "EXEC" && is_aborted {
            is_aborted = false;
            return Ok(Response::Value(Value::Null));
        }
        Ok(in_transaction(command.id(), vals!["OK"]))
    });
    let options = assoc(&[("retry", 2.into())]);
    let responses = client_of(&node)
        .transaction_with(Some(&options), |transaction| {
            transaction.call("set", vals!["foo", "bar"]).map(drop)
        })
        .unwrap();
    assert_eq!(1, responses.unwrap().len());
    assert_has(&[(RETRIES, 1.into())], &last(&metrics, 1));
}
