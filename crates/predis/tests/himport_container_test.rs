//! Port of tests/Predis/Command/Container/HIMPORT_Test.php. Upstream mocks
//! the client; here it is a client over mock connections, so that the
//! commands of the client and of the connection are counted together.
//!
//! Upstream: predis/predis tests/Predis/Command/Container/HIMPORT_Test.php

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::command::container::{Container, Himport};
use php2rs_predis_predis::himport::FieldsetRegistry;
use php2rs_predis_predis::retry::{NoBackoff, Retry};
use php2rs_predis_predis::{
    Client, Error, ExceptionClass, Options, Parameters, Response, Status,
};
use rstest::rstest;

use crate::fake_connection::{FakeAggregate, FakeNode, Kind};
use crate::mock_connection::Shared;
use crate::support::{assert_same, assert_throws, assoc, vals};

const LOST: &str = "ERR no such fieldset";
const DUPLICATE: &str = "ERR duplicate field name in fieldset";

fn ok() -> Response {
    Response::Status(Status::new("OK"))
}

fn error(message: &str) -> Response {
    Response::Error(Error::new(message))
}

fn number(number: i64) -> Response {
    Response::Value(number.into())
}

fn fields(fields: Vec<Value>) -> PhpArray {
    PhpArray::list(fields)
}

/// `nodeWithRetries($retries)`, which gives these replies.
fn node_with(retries: Option<i64>, replies: Vec<Response>) -> Shared<FakeNode> {
    let parameters = retries.map_or_else(Parameters::default, |retries| {
        let retry = Value::new_object(Retry::new(NoBackoff, retries));
        Parameters::new(&assoc(&[("retry", retry)]))
    });
    let node = FakeNode::with_parameters(parameters);
    node.on_execute_replies(replies);
    node
}

fn client_of(node: &FakeNode) -> Client {
    Client::from_connection(node.connection(), Options::default())
}

fn registry(client: &Client) -> &FieldsetRegistry {
    client.options().himport().unwrap().registry()
}

/// The container over two masters that give these replies.
fn cluster_of(first: Response, second: Response) -> ([Shared<FakeNode>; 2], Client) {
    let nodes = [first, second].map(|reply| node_with(None, vec![reply]));
    let cluster = FakeAggregate::of_nodes(&nodes);
    let client = Client::from_connection(cluster.connection(), Options::default());
    (nodes, client)
}

#[track_caller]
fn assert_ok(response: &Response) {
    assert!(
        matches!(response, Response::Status(status) if status.payload() == "OK"),
        "{response:?}"
    );
}

#[test]
fn testGetContainerCommandId() {
    let client = client_of(&FakeNode::new());
    let container = Container::create(&client, "himport").unwrap();
    assert_eq!("HIMPORT", container.command_id());
}

#[test]
fn testPrepareExecutesAndRecordsRegistry() {
    let node = node_with(None, vec![ok()]);
    let client = client_of(&node);
    let names = fields(vals!["name", "email"]);
    assert_ok(&Himport::new(&client).prepare("shared", &names).unwrap());
    assert_eq!(Some(names), registry(&client).get(b"shared"));
    assert_eq!(1, node.count("executeCommand"));
}

#[test]
fn testPrepareRejectsEmptyFields() {
    let client = client_of(&FakeNode::new());
    assert_throws(
        Himport::new(&client).prepare("shared", &PhpArray::new()),
        ExceptionClass::InvalidArgument,
        "HIMPORT PREPARE requires a non-empty list of fields.",
    );
}

#[test]
fn testSetRejectsEmptyValues() {
    let client = client_of(&FakeNode::new());
    assert_throws(
        Himport::new(&client).set("key", "shared", &PhpArray::new()),
        ExceptionClass::InvalidArgument,
        "HIMPORT SET requires a non-empty list of values.",
    );
}

#[test]
fn testSetRecoversFromNoSuchFieldsetAndRetriesOnce() {
    let node = node_with(Some(1), vec![error(LOST), ok(), ok()]);
    let client = client_of(&node);
    registry(&client).set(b"shared", &fields(vals!["name", "email"]));
    let values = fields(vals!["alice", "alice@example.com"]);
    let response = Himport::new(&client).set("shared:1", "shared", &values);
    assert_ok(&response.unwrap());
    // the client's two SET, and the PREPARE of the connection between them
    assert_eq!(3, node.count("executeCommand"));
}

/// The number of commands that the connection gets, the client's `SET` and
/// the `PREPARE` after it.
#[rstest]
#[case::testSetDoesNotRetryWhenRetriesAreDisabled(Some(0), true, vec![error(LOST)], LOST)]
#[case::testSetRecoveryIsBoundedByTheConfiguredRetryCount(
    Some(1),
    true,
    vec![error(LOST), ok(), error(LOST)],
    LOST
)]
#[case::testSetDoesNotRecoverWithoutRegistryEntry(None, false, vec![error(LOST)], LOST)]
#[case::testSetThrowsWhenReprepareFailsAndExceptionsEnabled(
    Some(1),
    true,
    vec![error(LOST), error(DUPLICATE)],
    DUPLICATE
)]
fn throws_the_error_of_set(
    #[case] retries: Option<i64>,
    #[case] is_known: bool,
    #[case] replies: Vec<Response>,
    #[case] message: &str,
) {
    let expected = replies.len();
    let node = node_with(retries, replies);
    let client = client_of(&node);
    if is_known {
        registry(&client).set(b"shared", &fields(vals!["name"]));
    }
    let result = Himport::new(&client).set("shared:1", "shared", &fields(vals!["alice"]));
    let exception = result.unwrap_err();
    assert!(exception.class.is_a(ExceptionClass::Server.name()));
    assert!(exception.message.contains(message), "{exception}");
    assert_eq!(expected, node.count("executeCommand"));
}

#[test]
fn testSetDoesNotRecoverWhenAutoPrepareDisabled() {
    let node = node_with(Some(1), vec![error(LOST)]);
    let himport = Value::Array(assoc(&[("auto_prepare", false.into())]));
    let options = Options::default().with("himport", himport);
    let client = Client::from_connection(node.connection(), options);
    registry(&client).set(b"shared", &fields(vals!["name"]));
    assert_throws(
        Himport::new(&client).set("shared:1", "shared", &fields(vals!["alice"])),
        ExceptionClass::Server,
        LOST,
    );
    assert_eq!(1, node.count("executeCommand"));
}

#[test]
fn testSetRecoversFromErrorResponseWhenExceptionsDisabled() {
    let node = node_with(Some(1), vec![error(LOST), ok(), ok()]);
    let options = Options::default().with("exceptions", false);
    let client = Client::from_connection(node.connection(), options);
    registry(&client).set(b"shared", &fields(vals!["name"]));
    let response = Himport::new(&client).set("shared:1", "shared", &fields(vals!["alice"]));
    assert_ok(&response.unwrap());
    assert_eq!(3, node.count("executeCommand"));
}

#[test]
fn testSetReturnsErrorWhenReprepareFailsAndExceptionsDisabled() {
    let node = node_with(Some(1), vec![error(LOST), error(DUPLICATE)]);
    let options = Options::default().with("exceptions", false);
    let client = Client::from_connection(node.connection(), options);
    registry(&client).set(b"shared", &fields(vals!["name"]));
    let response = Himport::new(&client).set("shared:1", "shared", &fields(vals!["alice"]));
    let Response::Error(error) = response.unwrap() else {
        panic!("not an error");
    };
    assert!(error.message().contains("duplicate field name"));
    assert_eq!(2, node.count("executeCommand"));
}

#[test]
fn testPrepareFansOutToAllMasters() {
    let (nodes, client) = cluster_of(ok(), ok());
    let response = Himport::new(&client).prepare("shared", &fields(vals!["name"]));
    assert_ok(&response.unwrap());
    assert!(registry(&client).has(b"shared"));
    assert_eq!([1, 1], nodes.map(|node| node.count("executeCommand")));
}

#[test]
fn testPrepareFanOutSurfacesFirstErrorAndDoesNotRecord() {
    let (_nodes, client) = cluster_of(ok(), error(DUPLICATE));
    assert_throws(
        Himport::new(&client).prepare("shared", &fields(vals!["name", "name"])),
        ExceptionClass::Server,
        "duplicate field name",
    );
    assert!(!registry(&client).has(b"shared"));
}

#[test]
fn testPrepareDoesNotRecordWhenStandaloneServerRejectsIt() {
    let node = node_with(None, vec![error(DUPLICATE)]);
    let client = client_of(&node);
    assert_throws(
        Himport::new(&client).prepare("shared", &fields(vals!["name", "name"])),
        ExceptionClass::Server,
        "duplicate field name",
    );
    assert!(!registry(&client).has(b"shared"));
}

#[test]
fn testDiscardKeepsRegistryWhenServerRejectsIt() {
    let node = node_with(None, vec![error("ERR something went wrong")]);
    let client = client_of(&node);
    registry(&client).set(b"shared", &fields(vals!["name"]));
    assert_throws(
        Himport::new(&client).discard("shared"),
        ExceptionClass::Server,
        "ERR something went wrong",
    );
    assert!(registry(&client).has(b"shared"));
}

/// Each cluster of the port has its nodes, so the error of a cluster that
/// is not iterable in PHP is the one of a cluster without masters.
#[test]
fn testPrepareFailsFastWhenClusterHasNoMasters() {
    let cluster = FakeAggregate::new(Kind::Cluster);
    let client = Client::from_connection(cluster.connection(), Options::default());
    assert_throws(
        Himport::new(&client).prepare("shared", &fields(vals!["name"])),
        ExceptionClass::NotSupported,
        "HIMPORT could not fan out",
    );
    assert!(!registry(&client).has(b"shared"));
}

#[test]
fn testDiscardFanOutReturnsMaxAndClearsRegistry() {
    let (_nodes, client) = cluster_of(number(1), number(0));
    registry(&client).set(b"shared", &fields(vals!["name"]));
    let removed = Himport::new(&client).discard("shared").unwrap();
    assert_same(&1_i64.into(), &removed.into_value());
    assert!(!registry(&client).has(b"shared"));
}

#[test]
fn testDiscardAllFanOutReturnsMaxAndClearsRegistry() {
    let (_nodes, client) = cluster_of(number(2), number(2));
    registry(&client).set(b"fs1", &fields(vals!["a"]));
    registry(&client).set(b"fs2", &fields(vals!["b"]));
    let removed = Himport::new(&client).discard_all().unwrap();
    assert_same(&2_i64.into(), &removed.into_value());
    assert!(registry(&client).all().is_empty());
}
