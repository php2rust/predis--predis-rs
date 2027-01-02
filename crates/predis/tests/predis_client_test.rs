//! Port of tests/Predis/ClientTest.php (`client_test.rs` is the test of the
//! `CLIENT` command). Upstream's `assertSame($client->getOptions(),
//! $nodeClient->getOptions())` is the same options here: a clone that has
//! the marker option of the first client.
//!
//! Upstream: predis/predis tests/Predis/ClientTest.php

use std::any::Any;
use std::sync::Mutex;

use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use php2rs_predis_predis::cluster::PredisStrategy;
use php2rs_predis_predis::command::factory::{Factory, RedisFactory};
use php2rs_predis_predis::command::{Command, Definition};
use php2rs_predis_predis::connection::cluster::PredisCluster;
use php2rs_predis_predis::connection::replication::MasterSlaveReplication;
use php2rs_predis_predis::connection::{
    AggregateConnection, FactoryInterface, Initializer, Node, Selection, SharedConnection,
    SharedNode,
};
use php2rs_predis_predis::options::OptionValue;
use php2rs_predis_predis::options::option::Aggregate;
use php2rs_predis_predis::parameters::Parameters;
use php2rs_predis_predis::pipeline::Kind as PipelineKind;
use php2rs_predis_predis::replication::ReplicationStrategy;
use php2rs_predis_predis::response::Error;
use php2rs_predis_predis::{
    Client, Exception, ExceptionClass, KeyPrefixProcessor, Options, Response, Status,
};

use crate::fake_connection::{FakeAggregate, FakeNode, Kind};
use crate::mock_connection::Shared;
use crate::pipeline_test::ResponseObject;
use crate::scripted_connection::MockAggregate;
use crate::support::{
    Counter, Server, another_client, assert_throws, assoc, client_with, is_same, list, reply,
    server, vals,
};

fn client_of(node: &FakeNode, options: &[(&str, Value)]) -> Client {
    Client::from_connection(node.connection(), Options::new(&assoc(options)))
}

fn host_and_port(client: &Client) -> (Value, Value) {
    let node = client.connection().as_node().expect("a node connection");
    let parameters = node.parameters();
    (
        parameters.get("host").cloned().unwrap_or_default(),
        parameters.get("port").cloned().unwrap_or_default(),
    )
}

#[track_caller]
fn assert_default_client(client: &Client) {
    assert!(client.connection().as_node().is_some());
    let (host, port) = host_and_port(client);
    assert_eq!(Value::from("127.0.0.1"), host);
    assert_eq!(Value::Int(6379), port);
    let commands = client.options().commands().unwrap();
    assert!(is_same(commands, client.command_factory().unwrap()));
    assert!(!client.is_connected());
}

#[test]
fn testConstructorWithoutArguments() {
    assert_default_client(&Client::new(&Value::Null, &Value::Null).unwrap());
}

#[test]
fn testConstructorWithNullArgument() {
    assert_default_client(&Client::new(&Value::Null, &Value::Null).unwrap());
}

#[test]
fn testConstructorWithNullAndNullArguments() {
    assert_default_client(&Client::new(&Value::Null, &Value::Null).unwrap());
}

#[test]
fn testConstructorWithArrayArgument() {
    let arg1 = assoc(&[
        ("host", Value::from("localhost")),
        ("port", Value::Int(7000)),
    ]);
    let client = Client::new(&Value::Array(arg1), &Value::Null).unwrap();
    assert_eq!(
        (Value::from("localhost"), Value::Int(7000)),
        host_and_port(&client)
    );
}

fn two_servers() -> Value {
    list(vec![
        Value::Array(assoc(&[
            ("host", Value::from("localhost")),
            ("port", Value::Int(7000)),
        ])),
        Value::Array(assoc(&[
            ("host", Value::from("localhost")),
            ("port", Value::Int(7001)),
        ])),
    ])
}

#[test]
fn testConstructorThrowsExceptionWithArrayOfParametersArgumentAndMissingOption() {
    assert_throws(
        Client::new(&two_servers(), &Value::Null),
        ExceptionClass::InvalidArgument,
        "Array of connection parameters requires `cluster`, `replication` or `aggregate` client option",
    );
}

/// `getAggregateInitializer($parameters)`: an initializer that expects
/// these nodes once and gives an aggregate connection; with how often it
/// was called.
fn aggregate_initializer(
    expected: &[Node],
    connection: SharedConnection,
) -> (OptionValue, Counter) {
    let calls = Counter::default();
    let counter = calls.clone();
    let expected = format!("{expected:?}");
    let callable = move |nodes: &mut Vec<Node>, _: &Options, _: Aggregate| {
        counter.add();
        assert_eq!(expected, format!("{nodes:?}"));
        Ok(SharedConnection::clone(&connection))
    };
    (OptionValue::AggregateCallable(Shared::new(callable)), calls)
}

fn mock_aggregate() -> SharedConnection {
    Shared::new(MockAggregate::default())
}

fn nodes_of(value: &Value) -> Vec<Node> {
    let Value::Array(array) = value else {
        panic!("a list")
    };
    array.values().cloned().map(Node::from).collect()
}

#[test]
fn testConstructorWithArrayOfArrayArgumentAndClusterOption() {
    let arg1 = two_servers();
    let (initializer, calls) = aggregate_initializer(&nodes_of(&arg1), mock_aggregate());
    let options = Options::default().with("aggregate", initializer);
    let client = Client::with_options(&arg1, options).unwrap();
    assert!(client.connection().as_aggregate().is_some());
    assert_eq!(1, calls.count());
}

#[test]
fn testConstructorWithStringArgument() {
    let client = Client::new(&Value::from("tcp://localhost:7000"), &Value::Null).unwrap();
    assert_eq!(
        (Value::from("localhost"), Value::Int(7000)),
        host_and_port(&client)
    );
}

#[test]
fn testConstructorWithArrayOfStringArgument() {
    let arg1 = list(vals!["tcp://localhost:7000", "tcp://localhost:7001"]);
    let (initializer, calls) = aggregate_initializer(&nodes_of(&arg1), mock_aggregate());
    let options = Options::default().with("aggregate", initializer);
    let client = Client::with_options(&arg1, options).unwrap();
    assert!(client.connection().as_aggregate().is_some());
    assert_eq!(1, calls.count());
}

#[test]
fn testConstructorWithArrayOfConnectionsArgument() {
    let node1: SharedNode = FakeNode::new();
    let node2: SharedNode = FakeNode::new();
    let arg1 = vec![
        Node::Connection(SharedNode::clone(&node1)),
        Node::Connection(SharedNode::clone(&node2)),
    ];
    let expected = vec![Node::Connection(node1), Node::Connection(node2)];
    let (initializer, calls) = aggregate_initializer(&expected, mock_aggregate());
    let options = Options::default().with("aggregate", initializer);
    let client = Client::with_nodes(arg1, options).unwrap();
    assert!(client.connection().as_aggregate().is_some());
    assert_eq!(1, calls.count());
}

#[test]
fn testConstructorWithConnectionArgument() {
    let options = Options::default();
    let factory = options.connections().unwrap();
    let connection = factory
        .create(&Value::from("tcp://localhost:7000"))
        .unwrap();
    let client = Client::from_connection(SharedNode::clone(&connection), Options::default());
    assert!(client.connection().as_node().is_some());
    assert!(is_same(&connection, client.connection()));
    assert_eq!(
        (Value::from("localhost"), Value::Int(7000)),
        host_and_port(&client)
    );
}

#[test]
fn testConstructorWithClusterArgument() {
    let cluster = Shared::new(PredisCluster::new(
        Parameters::default(),
        PredisStrategy::default(),
    ));
    let factory = Options::default().connections().unwrap().clone();
    cluster.add(
        factory
            .create(&Value::from("tcp://localhost:7000"))
            .unwrap(),
    );
    cluster.add(
        factory
            .create(&Value::from("tcp://localhost:7001"))
            .unwrap(),
    );
    let client = Client::from_connection(cluster.clone(), Options::default());
    assert!(client.connection().is_cluster());
    assert!(is_same(&cluster, client.connection()));
}

#[test]
fn testConstructorWithReplicationArgument() {
    let replication = Shared::new(MasterSlaveReplication::new(ReplicationStrategy::new()));
    let factory = Options::default().connections().unwrap().clone();
    replication.add(
        factory
            .create(&Value::from("tcp://host1?alias=master"))
            .unwrap(),
    );
    replication.add(
        factory
            .create(&Value::from("tcp://host2?alias=slave"))
            .unwrap(),
    );
    let client = Client::from_connection(replication.clone(), Options::default());
    assert!(client.connection().as_replication().is_some());
    assert!(is_same(&replication, client.connection()));
}

#[test]
fn testConstructorWithCallableArgument() {
    let connection = FakeNode::new().connection();
    let mut calls = 0;
    let client = Client::with_initializer(
        |_options| {
            calls += 1;
            Ok(SharedConnection::clone(&connection))
        },
        &Value::Null,
    )
    .unwrap();
    assert_eq!(1, calls);
    assert!(is_same(&connection, client.connection()));
}

/// A mock of `Predis\Connection\FactoryInterface` that makes nothing.
#[derive(Debug, Default)]
struct NoConnections {
    created: Mutex<usize>,
}

impl FactoryInterface for NoConnections {
    fn define(&mut self, _scheme: &str, _initializer: Initializer) {}

    fn undefine(&mut self, _scheme: &str) {}

    fn create(&self, _parameters: &Value) -> Result<SharedNode, Exception> {
        *self.created.lock().unwrap() += 1;
        Ok(FakeNode::new())
    }

    fn create_with(&self, _parameters: Parameters) -> Result<SharedNode, Exception> {
        *self.created.lock().unwrap() += 1;
        Ok(FakeNode::new())
    }
}

#[test]
fn testConstructorWithNullAndArrayArgument() {
    let connections = Shared::new(NoConnections::default());
    let options = Options::default()
        .with("prefix", "prefix:")
        .with("connections", OptionValue::Connections(connections));
    let client = Client::with_options(&Value::Null, options).unwrap();
    let commands: &dyn Any = &**client.command_factory().unwrap();
    let commands: &RedisFactory = commands.downcast_ref().expect("a command factory");
    let processor: &dyn Any = &**commands.processor().expect("a processor");
    let processor: &KeyPrefixProcessor = processor.downcast_ref().expect("a KeyPrefixProcessor");
    assert_eq!(b"prefix:", processor.prefix());
}

#[test]
fn testConstructorWithArrayAndOptionReplication() {
    let arg1 = list(vals![
        "tcp://127.0.0.1:6379?role=master",
        "tcp://127.0.0.1:6380?role=slave"
    ]);
    let arg2 = Value::Array(assoc(&[("replication", Value::from("predis"))]));
    let client = Client::new(&arg1, &arg2).unwrap();
    let connection = client.connection();
    assert!(connection.as_replication().is_some());
    let by_role = |role: &str| {
        let found = connection.connection_by("role", &Selection::from(role));
        let found = found.expect("a replication").unwrap().expect("a node");
        found.as_node().expect("a node").id()
    };
    assert_eq!("127.0.0.1:6379", by_role("master"));
    assert_eq!("127.0.0.1:6380", by_role("slave"));
}

fn initializers(names: &[&str], arg1: &Value) -> (Options, Vec<Counter>, SharedConnection) {
    let connection = mock_aggregate();
    let mut options = Options::default();
    let mut counters = Vec::new();
    for name in names {
        let (initializer, calls) =
            aggregate_initializer(&nodes_of(arg1), SharedConnection::clone(&connection));
        options = options.with(name, initializer);
        counters.push(calls);
    }
    (options, counters, connection)
}

#[test]
fn testClusterOptionHasPrecedenceOverReplicationOptionAndAggregateOption() {
    let arg1 = list(vals!["tcp://host1", "tcp://host2"]);
    let (options, calls, connection) =
        initializers(&["cluster", "replication", "aggregate"], &arg1);
    let client = Client::with_options(&arg1, options).unwrap();
    assert!(is_same(&connection, client.connection()));
    let counts: Vec<_> = calls.iter().map(Counter::count).collect();
    assert_eq!(vec![1, 0, 0], counts);
}

#[test]
fn testReplicationOptionHasPrecedenceOverAggregateOption() {
    let arg1 = list(vals!["tcp://host1", "tcp://host2"]);
    let (options, calls, _) = initializers(&["replication", "aggregate"], &arg1);
    Client::with_options(&arg1, options).unwrap();
    let counts: Vec<_> = calls.iter().map(Counter::count).collect();
    assert_eq!(vec![1, 0], counts);
}

#[test]
fn testAggregateOptionDoesNotTriggerAggregationInClient() {
    let arg1 = list(vals!["tcp://host1", "tcp://host2"]);
    let connections = Shared::new(NoConnections::default());
    let aggregate = Shared::new(MockAggregate::default());
    let (initializer, calls) = aggregate_initializer(&nodes_of(&arg1), aggregate.clone());
    let options = Options::default()
        .with("aggregate", initializer)
        .with("connections", OptionValue::Connections(connections.clone()));
    let client = Client::with_options(&arg1, options).unwrap();
    assert!(is_same(&aggregate, client.connection()));
    assert_eq!(1, calls.count());
    assert_eq!(0, *connections.created.lock().unwrap());
    assert!(aggregate.added().is_empty());
}

#[test]
fn testConstructorWithInvalidArgumentType() {
    assert_throws(
        Client::new(&Value::new_object(ResponseObject), &Value::Null),
        ExceptionClass::InvalidArgument,
        "Invalid type for connection parameters",
    );
}

#[test]
fn testConstructorWithInvalidOptionType() {
    assert_throws(
        Client::new(
            &Value::from("tcp://host1"),
            &Value::new_object(ResponseObject),
        ),
        ExceptionClass::InvalidArgument,
        "Invalid type for client options",
    );
}

#[test]
fn testConnectAndDisconnect() {
    let node = FakeNode::new();
    let client = client_of(&node, &[]);
    client.connect().unwrap();
    client.disconnect();
    assert_eq!(1, node.count("connect"));
    assert_eq!(1, node.count("disconnect"));
}

#[test]
fn testIsConnectedChecksConnectionState() {
    let node = FakeNode::new();
    let client = client_of(&node, &[]);
    client.is_connected();
    assert_eq!(1, node.count("isConnected"));
}

#[test]
fn testQuitIsAliasForDisconnect() {
    let node = FakeNode::new();
    let client = client_of(&node, &[]);
    client.quit();
    assert_eq!(1, node.count("disconnect"));
}

/// A mock of `Predis\Command\FactoryInterface` whose `create()` gives the
/// command of the real factory, and notes what it was asked for.
#[derive(Debug, Default)]
struct RecordingFactory {
    created: Mutex<Vec<(String, Vec<Value>)>>,
}

impl Factory for RecordingFactory {
    fn supports(&self, _command_ids: &[&str]) -> bool {
        true
    }

    fn create(&self, command_id: &str, arguments: Vec<Value>) -> Result<Command, Exception> {
        let entry = (command_id.to_owned(), arguments.clone());
        self.created.lock().unwrap().push(entry);
        RedisFactory::new().create(command_id, arguments)
    }
}

#[test]
fn testCreatesNewCommandUsingSpecifiedCommandFactory() {
    let commands = Shared::new(RecordingFactory::default());
    let options = Options::default().with("commands", OptionValue::Commands(commands.clone()));
    let client = Client::with_options(&Value::Null, options).unwrap();
    let ping = client.create_command("ping", Vec::new()).unwrap();
    assert_eq!("PING", ping.id());
    let created = commands.created.lock().unwrap();
    assert_eq!(vec![("ping".to_owned(), Vec::new())], *created);
}

#[test]
fn testExecuteCommandReturnsParsedResponses() {
    let commands = RedisFactory::new();
    let ping = commands.create("ping", Vec::new()).unwrap();
    let hgetall = commands
        .create("hgetall", vals!["metavars", "foo", "hoge"])
        .unwrap();
    let node = FakeNode::new();
    node.on_execute_replies(vec![
        Response::Status(Status::new("PONG")),
        Response::Value(list(vals!["foo", "bar", "hoge", "piyo"])),
    ]);
    let client = client_of(&node, &[]);
    assert_eq!(
        Value::from("PONG"),
        client.execute_command(&ping).unwrap().to_value()
    );
    let expected = assoc(&[("foo", Value::from("bar")), ("hoge", Value::from("piyo"))]);
    assert_eq!(
        Response::Value(Value::Array(expected)),
        client.execute_command(&hgetall).unwrap()
    );
    assert_eq!(vec!["PING", "HGETALL"], node.commands("executeCommand"));
}

#[test]
fn testExecuteCommandReturnsResp3ParsedResponses() {
    let node = FakeNode::with_parameters(Parameters::new(&assoc(&[("protocol", 3.into())])));
    node.on_execute_replies(vec![
        Response::Status(Status::new("PONG")),
        Response::Value(list(Vec::new())),
    ]);
    let client = client_of(&node, &[]);
    let execute = |id: &str| {
        let command = RedisFactory::new().create(id, Vec::new()).unwrap();
        client.execute_command(&command).unwrap().to_value()
    };
    assert_eq!(Value::from("PONG"), execute("ping"));
    assert_eq!(list(Vec::new()), execute("get"));
    assert_eq!(2, node.count("executeCommand"));
}

const WRONG_KIND: &str = "ERR Operation against a key holding the wrong kind of value";

fn failing(options: &[(&str, Value)]) -> (Shared<FakeNode>, Client) {
    let node = FakeNode::new();
    node.on_execute_replies(vec![Response::Error(Error::new(WRONG_KIND))]);
    let client = client_of(&node, options);
    (node, client)
}

#[test]
fn testExecuteCommandThrowsExceptionOnRedisError() {
    let ping = RedisFactory::new().create("ping", Vec::new()).unwrap();
    let (node, client) = failing(&[]);
    let error = client.execute_command(&ping).unwrap_err();
    assert_eq!(ExceptionClass::Server, error.class);
    assert!(
        error
            .message
            .contains("Operation against a key holding the wrong kind of value")
    );
    assert_eq!(1, node.count("executeCommand"));
}

#[test]
fn testExecuteCommandReturnsErrorResponseOnRedisError() {
    let ping = RedisFactory::new().create("ping", Vec::new()).unwrap();
    let (node, client) = failing(&[("exceptions", Value::Bool(false))]);
    let response = client.execute_command(&ping).unwrap();
    assert_eq!(Response::Error(Error::new(WRONG_KIND)), response);
    assert_eq!(1, node.count("executeCommand"));
}

#[test]
fn testCallingRedisCommandExecutesInstanceOfCommand() {
    let node = FakeNode::new();
    node.on_execute_replies(vec![Response::Value(Value::from("PONG"))]);
    let commands = Shared::new(RecordingFactory::default());
    let options = Options::default().with("commands", OptionValue::Commands(commands.clone()));
    let client = Client::from_connection(node.connection(), options);
    assert_eq!(Value::from("PONG"), reply(client.call("ping", Vec::new())));
    assert_eq!(
        vec![("ping".to_owned(), Vec::new())],
        *commands.created.lock().unwrap()
    );
    let executed = node.calls_of("executeCommand");
    assert_eq!(1, executed.len());
    let command = executed[0].command.as_ref().unwrap();
    assert_eq!("Predis\\Command\\Redis\\PING", command.class());
}

#[test]
fn testCallingRedisCommandThrowsExceptionOnServerError() {
    let (node, client) = failing(&[]);
    let error = client.call("ping", Vec::new()).unwrap_err();
    assert_eq!(ExceptionClass::Server, error.class);
    assert!(
        error
            .message
            .contains("Operation against a key holding the wrong kind of value")
    );
    assert!(node.calls_of("executeCommand")[0].is_command("PING", &[]));
}

#[test]
fn testCallingRedisCommandReturnsErrorResponseOnRedisError() {
    let (node, client) = failing(&[("exceptions", Value::Bool(false))]);
    let response = client.call("ping", Vec::new()).unwrap();
    assert_eq!(Response::Error(Error::new(WRONG_KIND)), response);
    assert!(node.calls_of("executeCommand")[0].is_command("PING", &[]));
}

#[test]
fn testRawCommand() {
    let node = FakeNode::new();
    node.on_execute_replies(vec![
        Response::Status(Status::new("OK")),
        Response::Value(Value::from("bar")),
        Response::Value(Value::from("PONG")),
    ]);
    let client = client_of(&node, &[]);
    assert_eq!(
        (Value::from("OK"), false),
        client.execute_raw(&vals!["SET", "foo", "bar"]).unwrap()
    );
    assert_eq!(
        (Value::from("bar"), false),
        client.execute_raw(&vals!["GET", "foo"]).unwrap()
    );
    assert_eq!(
        (Value::from("PONG"), false),
        client.execute_raw(&vals!["PING"]).unwrap()
    );
    let executed = node.calls_of("executeCommand");
    assert!(executed[0].is_command("SET", &vals!["foo", "bar"]));
    assert!(executed[1].is_command("GET", &vals!["foo"]));
    assert!(executed[2].is_command("PING", &[]));
}

#[test]
fn testRawCommandNeverAppliesPrefix() {
    let node = FakeNode::new();
    node.on_execute_replies(vec![
        Response::Status(Status::new("OK")),
        Response::Value(Value::from("bar")),
    ]);
    let client = client_of(&node, &[("prefix", Value::from("predis:"))]);
    assert_eq!(
        (Value::from("OK"), false),
        client.execute_raw(&vals!["SET", "foo", "bar"]).unwrap()
    );
    assert_eq!(
        (Value::from("bar"), false),
        client.execute_raw(&vals!["GET", "foo"]).unwrap()
    );
    let executed = node.calls_of("executeCommand");
    assert!(executed[0].is_command("SET", &vals!["foo", "bar"]));
    assert!(executed[1].is_command("GET", &vals!["foo"]));
}

#[test]
fn testRawCommandNeverThrowsExceptions() {
    let message = "ERR Mock error response";
    let node = FakeNode::new();
    node.on_execute_replies(vec![Response::Error(Error::new(message))]);
    let client = client_of(&node, &[("exceptions", Value::Bool(true))]);
    assert_eq!(
        (Value::from(message), true),
        client.execute_raw(&vals!["PING"]).unwrap()
    );
    assert!(node.calls_of("executeCommand")[0].is_command("PING", &[]));
}

#[test]
fn testThrowsExceptionOnNonRegisteredRedisCommand() {
    let client = Client::new(&Value::Null, &Value::Null).unwrap();
    let error = client.call("invalidCommand", Vec::new()).unwrap_err();
    assert_eq!(ExceptionClass::Client, error.class);
    assert!(
        error
            .message
            .contains("Command `INVALIDCOMMAND` is not a registered Redis command"),
        "{error:?}"
    );
}

/// A client over an aggregate whose `getConnectionBy$selector()` gives a
/// connection, and that connection.
fn selecting(selector: &'static str) -> (Shared<FakeAggregate>, Client, SharedConnection) {
    let connection = FakeNode::new().connection();
    let found = SharedConnection::clone(&connection);
    let extra: &[&'static str] = if ["id", "command"].contains(&selector) {
        &[]
    } else {
        &[selector]
    };
    let aggregate = FakeAggregate::selecting(extra, move |given, _| {
        (given == selector).then(|| SharedConnection::clone(&found))
    });
    let options = Options::default().with("marker", true);
    let client = Client::from_connection(aggregate.connection(), options);
    (aggregate, client, connection)
}

#[track_caller]
fn assert_selected(
    selection: (Shared<FakeAggregate>, Client, SharedConnection),
    selector: &str,
    value: impl Into<Selection<'static>>,
    expected: &str,
) {
    let (aggregate, client, connection) = selection;
    let node_client = client.client_by(selector, value).unwrap();
    assert!(is_same(&connection, node_client.connection()));
    assert!(node_client.options().defined("marker"));
    assert_eq!(
        vec![(selector.to_owned(), expected.to_owned())],
        aggregate.selections()
    );
}

#[test]
fn testGetClientByMethodSupportsSelectingConnectionById() {
    assert_selected(selecting("id"), "id", "127.0.0.1:6379", "127.0.0.1:6379");
}

#[test]
fn testGetClientByMethodThrowsExceptionSelectingConnectionByUnknownId() {
    let aggregate = FakeAggregate::new(Kind::Aggregate);
    let client = Client::from_connection(aggregate.connection(), Options::default());
    assert_throws(
        client.client_by("id", "127.0.0.1:7000"),
        ExceptionClass::InvalidArgument,
        "Cannot find a connection by id matching `127.0.0.1:7000`",
    );
    let expected = vec![("id".to_owned(), "127.0.0.1:7000".to_owned())];
    assert_eq!(expected, aggregate.selections());
}

#[test]
fn testGetClientByMethodSupportsSelectingConnectionByAlias() {
    assert_selected(selecting("alias"), "alias", "myalias", "myalias");
}

#[test]
fn testGetClientByMethodSupportsSelectingConnectionByKey() {
    assert_selected(selecting("key"), "key", "key:1", "key:1");
}

#[test]
fn testGetClientByMethodSupportsSelectingConnectionBySlot() {
    assert_selected(selecting("slot"), "slot", 5460, "5460");
}

#[test]
fn testGetClientByMethodSupportsSelectingConnectionByRole() {
    assert_selected(selecting("role"), "role", "master", "master");
}

#[test]
fn testGetClientByMethodSupportsSelectingConnectionByCommand() {
    let command = Command::raw("GET", vals!["key"]);
    let (aggregate, client, connection) = selecting("command");
    let node_client = client.client_by("command", &command).unwrap();
    assert!(is_same(&connection, node_client.connection()));
    assert!(node_client.options().defined("marker"));
    assert_eq!(
        vec![("command".to_owned(), "GET".to_owned())],
        aggregate.selections()
    );
}

#[test]
fn testGetClientByMethodThrowsExceptionWhenSelectingConnectionByUnknownType() {
    let client = Client::new(&Value::from("tcp://127.0.0.1?alias=node01"), &Value::Null).unwrap();
    assert_throws(
        client.client_by("unknown", "test"),
        ExceptionClass::InvalidArgument,
        "Invalid selector type: `unknown`",
    );
}

#[test]
fn testGetClientByMethodThrowsExceptionWhenConnectionDoesNotSupportSelectorType() {
    let client = Client::new(&Value::from("tcp://127.0.0.1?alias=node01"), &Value::Null).unwrap();
    assert_throws(
        client.client_by("id", "node01"),
        ExceptionClass::InvalidArgument,
        "Selecting connection by id is not supported by Predis\\Connection\\StreamConnection",
    );
}

#[test]
fn testPipelineWithoutArgumentsReturnsPipeline() {
    let client = Client::new(&Value::Null, &Value::Null).unwrap();
    assert_eq!(
        PipelineKind::Pipeline,
        client.create_pipeline(None).unwrap().kind()
    );
}

#[test]
fn testPipelineWithArrayReturnsPipeline() {
    let client = Client::new(&Value::Null, &Value::Null).unwrap();
    let kind = |options: &[(&str, Value)]| {
        let options = assoc(options);
        client.create_pipeline(Some(&options)).unwrap().kind()
    };
    assert_eq!(PipelineKind::Pipeline, kind(&[]));
    assert_eq!(PipelineKind::Atomic, kind(&[("atomic", Value::Bool(true))]));
    assert_eq!(
        PipelineKind::FireAndForget,
        kind(&[("fire-and-forget", Value::Bool(true))])
    );
}

#[test]
fn testPipelineWithCallableExecutesPipeline() {
    let client = Client::new(&Value::Null, &Value::Null).unwrap();
    let mut calls = 0;
    client
        .pipeline_with(None, |pipeline| {
            calls += 1;
            assert_eq!(PipelineKind::Pipeline, pipeline.kind());
            Ok(())
        })
        .unwrap();
    assert_eq!(1, calls);
}

#[test]
fn testPubSubLoopWithoutArgumentsReturnsPubSubConsumer() {
    let client = Client::new(&Value::Null, &Value::Null).unwrap();
    let pubsub = client.pub_sub(None).unwrap();
    assert!(!pubsub.valid());
}

#[test]
fn testPubSubLoopWithArrayReturnsPubSubConsumerWithOptions() {
    // Upstream reads the consumer's private `$options`; here what the
    // consumer did with them: it subscribed to the channel.
    let node = FakeNode::new();
    let client = client_of(&node, &[]);
    let options = assoc(&[("subscribe", Value::from("channel"))]);
    let pubsub = client.pub_sub(Some(&options)).unwrap();
    assert!(pubsub.valid());
    assert!(node.calls_of("writeRequest")[0].is_command("SUBSCRIBE", &vals!["channel"]));
}

#[test]
fn testPubSubLoopWithArrayAndCallableExecutesPubSub() {
    let node = FakeNode::new();
    let message = vec![
        Value::from("subscribe"),
        Value::from("channel"),
        Value::Int(0),
    ];
    node.on_read_replies(vec![Response::Value(list(message))]);
    let client = client_of(&node, &[]);
    let options = assoc(&[("subscribe", Value::from("channel"))]);
    let mut calls = 0;
    client
        .pub_sub_loop(Some(&options), |_, _| {
            calls += 1;
            Ok(true)
        })
        .unwrap();
    assert_eq!(1, calls);
    assert_eq!(1, node.count("read"));
}

#[test]
fn testPubSubLoopWithCallableReturningFalseStopsPubSubConsumer() {
    let node = FakeNode::new();
    node.on_read_replies(vec![
        Response::Value(list(vec![
            Value::from("subscribe"),
            Value::from("channel"),
            Value::Int(1),
        ])),
        Response::Value(list(vec![
            Value::from("unsubscribe"),
            Value::from("channel"),
            Value::Int(0),
        ])),
    ]);
    let client = client_of(&node, &[]);
    let options = assoc(&[("subscribe", Value::from("channel"))]);
    let mut messages = Vec::new();
    client
        .pub_sub_loop(Some(&options), |_, message| {
            let first = messages.is_empty();
            messages.push((message.kind, message.channel, message.payload));
            // The second value is ignored: it is the callback of UNSUBSCRIBE.
            Ok(!first)
        })
        .unwrap();
    let channel = Some(Value::from("channel"));
    let expected = vec![
        ("subscribe".to_owned(), channel.clone(), Value::Int(1)),
        ("unsubscribe".to_owned(), channel, Value::Int(0)),
    ];
    assert_eq!(expected, messages);
    assert_eq!(2, node.count("read"));
    assert_eq!(
        vec!["SUBSCRIBE", "UNSUBSCRIBE"],
        node.commands("writeRequest")
    );
}

#[test]
fn testTransactionWithoutArgumentsReturnsMultiExec() {
    let client = Client::new(&Value::Null, &Value::Null).unwrap();
    assert!(client.create_transaction(None).is_ok());
}

#[test]
fn testTransactionWithArrayReturnsMultiExecTransactionWithOptions() {
    let options = assoc(&[("cas", Value::Bool(true)), ("retry", Value::Int(3))]);
    let client = Client::new(&Value::Null, &Value::Null).unwrap();
    let tx = client.create_transaction(Some(&options)).unwrap();
    // Upstream reads the protected properties by reflection.
    let properties = format!("{tx:?}");
    assert!(properties.contains("mode_cas: true"), "{properties}");
    assert!(properties.contains("attempts: 3"), "{properties}");
}

#[test]
fn testTransactionWithArrayAndCallableExecutesMultiExec() {
    // CAS: the commands of the block are sent at once.
    let options = assoc(&[("cas", Value::Bool(true)), ("retry", Value::Int(3))]);
    let node = FakeNode::new();
    node.on_execute_replies(vec![Response::Status(Status::new("QUEUED"))]);
    let client = client_of(&node, &[]);
    let mut calls = 0;
    client
        .transaction_with(Some(&options), |tx| {
            calls += 1;
            tx.call("ping", Vec::new())?;
            Ok(())
        })
        .unwrap();
    assert_eq!(1, calls);
    assert_eq!(1, node.count("executeCommand"));
}

#[test]
fn testMonitorReturnsMonitorConsumer() {
    let node = FakeNode::new();
    let client = client_of(&node, &[]);
    let monitor = client.monitor().unwrap();
    assert!(monitor.valid());
}

const LUA_SCRIPT_BODY: &str = "return redis.call('exists', KEYS[1])";

/// `parseResponse('OK')` of upstream's mock: `true`.
#[expect(
    clippy::needless_pass_by_value,
    clippy::unnecessary_wraps,
    reason = "the type of `Definition::parser`"
)]
fn parse_ok(_arguments: &PhpArray, data: Value) -> Result<Value, Exception> {
    assert_eq!(Value::from("OK"), data);
    Ok(Value::Bool(true))
}

#[test]
fn testClientResendScriptCommandUsingEvalOnNoScriptErrors() {
    let definition = Definition::script("Mock_ScriptCommand", LUA_SCRIPT_BODY, 0).parser(parse_ok);
    let command = Command::new(definition);
    let node = FakeNode::new();
    node.on_execute_replies(vec![
        Response::Error(Error::new("NOSCRIPT")),
        Response::Value(Value::from("OK")),
    ]);
    let client = client_of(&node, &[]);
    assert_eq!(
        Response::Value(Value::Bool(true)),
        client.execute_command(&command).unwrap()
    );
    let executed = node.calls_of("executeCommand");
    assert_eq!(2, executed.len());
    assert_eq!("EVALSHA", executed[0].command.as_ref().unwrap().id());
    assert!(executed[1].is_command("EVAL", &vals![LUA_SCRIPT_BODY]));
}

fn mock_connection(uri: &str) -> Shared<FakeNode> {
    let parameters = Parameters::create(&Value::from(uri)).unwrap();
    FakeNode::with_parameters(parameters)
}

#[test]
fn testGetIteratorWithTraversableConnections() {
    let nodes = [
        mock_connection("tcp://127.0.0.1:6381"),
        mock_connection("tcp://127.0.0.1:6382"),
        mock_connection("tcp://127.0.0.1:6383"),
    ];
    let aggregate = Shared::new(PredisCluster::new(
        Parameters::default(),
        PredisStrategy::default(),
    ));
    for node in &nodes {
        aggregate.add(node.clone());
    }
    let client = Client::from_connection(aggregate, Options::default());
    let clients = client.clients().unwrap();
    assert_eq!(3, clients.len());
    for ((id, node_client), (node, expected)) in
        clients.iter().zip(
            nodes
                .iter()
                .zip(["127.0.0.1:6381", "127.0.0.1:6382", "127.0.0.1:6383"]),
        )
    {
        assert!(is_same(node, node_client.connection()));
        assert_eq!(expected, id);
    }
}

#[test]
fn testGetIteratorWithNonTraversableConnectionNoException() {
    let node = mock_connection("tcp://127.0.0.1:6381");
    let client = Client::from_connection(node.connection(), Options::default());
    let clients = client.clients().unwrap();
    assert_eq!(1, clients.len());
    assert!(is_same(&node, clients[0].1.connection()));
    assert_eq!("127.0.0.1:6381", clients[0].0);
}

/// `$client->client('LIST')[0][$field]`, of the entry of the client's own
/// connection: the persistent connections of other tests stay open, and
/// are listed first.
fn client_list_field(client: &Client, field: &str) -> Value {
    let text = |value: &Value| {
        value
            .to_php_string()
            .map(|text| text.to_string_lossy().into_owned())
    };
    let id = text(&reply(client.call("client", vals!["ID"])));
    let list = reply(client.call("client", vals!["LIST"]));
    let Value::Array(list) = list else {
        panic!("CLIENT LIST gives a list: {list:?}")
    };
    let own = list.values().find_map(|entry| match entry {
        Value::Array(entry) if entry.get(&Key::from("id")).and_then(text) == id => Some(entry),
        _ => None,
    });
    let own = own.expect("the client's own connection");
    own.get(&Key::from(field)).cloned().unwrap_or_default()
}

#[test]
fn testSetClientInfoOnConnection() {
    let Some((_lock, client)) = client_with(&[], &[]) else {
        return;
    };
    assert_eq!(
        Value::from("predis"),
        client_list_field(&client, "lib-name")
    );
    assert_eq!(
        Value::from(php2rs_predis_predis::VERSION),
        client_list_field(&client, "lib-ver")
    );
}

#[test]
fn testClientsCreateDifferentPersistentConnections() {
    let parameters = |database: i64, uid: i64| {
        [
            ("database", Value::Int(database)),
            ("persistent", Value::Bool(true)),
            ("conn_uid", Value::Int(uid)),
        ]
    };
    let Some((_lock, client1)) = client_with(&parameters(14, 1), &[]) else {
        return;
    };
    let client2 = another_client(&parameters(15, 2), &[]);
    reply(client1.call("set", vals!["foo", "bar"]));
    reply(client2.call("set", vals!["foo", "baz"]));
    assert_eq!(Value::from("bar"), reply(client1.call("get", vals!["foo"])));
    assert_eq!(Value::from("baz"), reply(client2.call("get", vals!["foo"])));
    let id1 = reply(client1.call("client", vals!["ID"]));
    let id2 = reply(client2.call("client", vals!["ID"]));
    assert_ne!(id1, id2);
}

#[test]
fn testClientsCreateSamePersistentConnections() {
    let parameters = [("persistent", Value::Bool(true))];
    let Some((_lock, client1)) = client_with(&parameters, &[]) else {
        return;
    };
    let client2 = another_client(&parameters, &[]);
    reply(client1.call("set", vals!["foo", "bar"]));
    reply(client2.call("set", vals!["foo", "baz"]));
    assert_eq!(Value::from("baz"), reply(client2.call("get", vals!["foo"])));
    let id1 = reply(client1.call("client", vals!["ID"]));
    let id2 = reply(client2.call("client", vals!["ID"]));
    assert_eq!(id1, id2);
}

#[test]
fn testClusterClientsCreateDifferentPersistentConnections() {
    let Some((_lock, Server::Cluster(nodes))) = server("cluster") else {
        return;
    };
    let nodes: Vec<_> = nodes
        .iter()
        .map(|address| Value::from(format!("tcp://{address}")))
        .collect();
    let client = |uid: i64| {
        let parameters = assoc(&[
            ("persistent", Value::Bool(true)),
            ("conn_uid", Value::Int(uid)),
        ]);
        let options = assoc(&[
            ("cluster", Value::from("redis")),
            ("parameters", Value::Array(parameters)),
        ]);
        Client::new(&list(nodes.clone()), &Value::Array(options)).unwrap()
    };
    let (client1, client2) = (client(1), client(2));
    reply(client1.call("set", vals!["{shard1}foo", "bar"]));
    reply(client2.call("set", vals!["{shard2}foo", "baz"]));
    assert_eq!(
        Value::from("bar"),
        reply(client1.call("get", vals!["{shard1}foo"]))
    );
    assert_eq!(
        Value::from("baz"),
        reply(client2.call("get", vals!["{shard2}foo"]))
    );
}
