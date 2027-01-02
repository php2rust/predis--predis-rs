//! Port of tests/Predis/Observability/ClientAttributesTest.php.
//!
//! Upstream: predis/predis tests/Predis/Observability/ClientAttributesTest.php

#![expect(
    clippy::significant_drop_tightening,
    reason = "the metrics belong to one test until it ends"
)]

use std::time::{SystemTime, UNIX_EPOCH};

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::connection::SharedNode;
use php2rs_predis_predis::consumer::{pub_sub, push};
use php2rs_predis_predis::observability::{self, MetricsConfig, OTelConfig, metric_group};
use php2rs_predis_predis::options::OptionValue;
use php2rs_predis_predis::{Client, ExceptionClass, Options, Response, Status};

use crate::fake_connection::FakeNode;
use crate::metrics::{
    Metrics, attribute, boom, cluster_of, column, error, library, names, node, retrying_node,
    stream_connection, transactional_node, with_attributes,
};
use crate::mock_connection::Shared;
use crate::support::{assert_throws, assoc, list, vals};

const DURATION: &str = "db.client.operation.duration";
const ERRORS: &str = "redis.client.errors";
const INTERNAL: &str = "redis.client.errors.internal";
const CREATE_TIME: &str = "db.client.connection.create_time";
const MESSAGES: &str = "redis.client.pubsub.messages";
const DIRECTION: &str = "redis.client.pubsub.message.direction";
const NAME: &str = "db.operation.name";
const TENANT: &str = "tenant";
const URI: &str = "tcp://127.0.0.1:6379";

fn enable(custom_attributes: &[(&str, Value)]) -> Metrics {
    let attributes = Value::Array(assoc(custom_attributes));
    Metrics::enable(&metric_group::ALL, &[("custom_attributes", attributes)])
}

/// `$this->otelConfig(['tenant' => $tenant])`.
fn tenant(tenant: &str) -> Options {
    with_attributes(&[(TENANT, tenant.into())])
}

fn client_of(node: &FakeNode, options: Options) -> Client {
    Client::from_connection(node.connection(), options)
}

/// A client whose commands all get this reply.
fn client_returning(reply: impl Into<Value>, options: Options) -> Client {
    let node = node(URI);
    let reply = reply.into();
    node.on_execute(move |_| Ok(Response::Value(reply.clone())));
    client_of(&node, options)
}

fn get(client: &Client) {
    client.call("get", vals!["foo"]).unwrap();
}

/// A connection that opens another one with the first command.
fn opening(lazy: SharedNode, reply: Response) -> Shared<FakeNode> {
    let node = node(URI);
    node.on_execute(move |_| {
        lazy.connect()?;
        Ok(reply.clone())
    });
    node
}

/// The tenants of what the instrument `name` recorded.
fn tenants(metrics: &Metrics, name: &str) -> Vec<Value> {
    column(&metrics.recorded(name), TENANT)
}

#[test]
fn testReadsAttributesFromOptionsOfClient() {
    let attributes = Options::default().metric_attributes().unwrap();
    assert!(attributes.is_empty());
    let attributes = tenant("a").metric_attributes().unwrap();
    assert_eq!(assoc(&[(TENANT, "a".into())]), attributes);
}

#[test]
fn testAddsAttributesToMetricsOfClientOnly() {
    let metrics = enable(&[("environment", "test".into())]);
    get(&client_returning("bar", tenant("a")));
    get(&client_returning("bar", Options::default()));
    let durations = metrics.recorded(DURATION);
    assert_eq!(vec!["a".into(), Value::Null], column(&durations, TENANT));
    assert_eq!(vals!["test", "test"], column(&durations, "environment"));
}

#[test]
fn testAttributesOfClientWinOverTheOnesOfConfigurationAndBuiltInOnes() {
    let metrics = enable(&[
        ("region", "process".into()),
        ("db.system.name", "process".into()),
    ]);
    let options = with_attributes(&[("region", "client".into()), (NAME, "client".into())]);
    get(&client_returning("bar", options));
    let attributes = &metrics.recorded(DURATION)[0];
    assert_eq!(Value::from("client"), attribute(attributes, "region"));
    assert_eq!(Value::from("client"), attribute(attributes, NAME));
    assert_eq!(
        Value::from("process"),
        attribute(attributes, "db.system.name")
    );
    assert_eq!(library(), attribute(attributes, "redis.client.library"));
}

/// The options of a client with this configuration of the metrics.
fn configured(options: &[(&str, Value)]) -> Options {
    let metrics = MetricsConfig::new(&assoc(options)).unwrap();
    let config = Shared::new(OTelConfig::new(Some(metrics), None));
    Options::default().with("otel_config", OptionValue::OTelConfig(config))
}

#[test]
fn testReadsOnlyCustomAttributesFromConfigurationOfClient() {
    let metrics = enable(&[]);
    let options = configured(&[
        ("enabled", false.into()),
        ("enabled_metric_groups", names(&[metric_group::STREAMING])),
        ("exclude_commands", names(&["GET"])),
        ("custom_attributes", assoc(&[(TENANT, "a".into())]).into()),
    ]);
    get(&client_returning("bar", options));
    assert_eq!(vals!["a"], tenants(&metrics, DURATION));
}

#[test]
fn testConfigurationOfClientDoesNotEnableMetrics() {
    let _metrics = Metrics::disabled();
    let options = configured(&[
        ("enabled", true.into()),
        ("custom_attributes", assoc(&[(TENANT, "a".into())]).into()),
    ]);
    get(&client_returning("bar", options));
    assert!(!observability::is_enabled());
}

#[test]
fn testErrorsReturnedAndRetriedCarryAttributesOfClient() {
    let metrics = enable(&[]);
    let node = retrying_node(1);
    node.on_execute_results(vec![
        Err(boom(&node)),
        Ok(error("WRONGTYPE Operation against a key")),
    ]);
    assert_throws(
        client_of(&node, tenant("a")).call("get", vals!["foo"]),
        ExceptionClass::Server,
        "WRONGTYPE",
    );
    let errors = metrics.recorded(ERRORS);
    assert_eq!(vals![true, false], column(&errors, INTERNAL));
    assert_eq!(vals!["a", "a"], column(&errors, TENANT));
}

#[test]
fn testClusterRedirectionCarriesAttributesOfClient() {
    let metrics = enable(&[]);
    let owner = node(URI);
    owner.on_execute_replies(vec![error("MOVED 1970 127.0.0.1:6380")]);
    let target = node("tcp://127.0.0.1:6380");
    target.on_execute_replies(vec![Response::Value("bar".into())]);
    let client = Client::from_connection(cluster_of(&[&owner, &target]), tenant("a"));
    let reply = client.call("get", vals!["node:1001"]).unwrap();
    assert_eq!(Value::from("bar"), reply.into_value());
    let errors = metrics.recorded(ERRORS);
    assert_eq!(vals!["MOVED"], column(&errors, "db.response.status_code"));
    assert_eq!(vals!["a"], column(&errors, TENANT));
}

#[test]
fn testConnectionOpenedByClientCarriesItsAttributes() {
    let metrics = enable(&[]);
    Client::from_connection(stream_connection(URI, 1), tenant("a"))
        .connect()
        .unwrap();
    let node = opening(stream_connection(URI, 1), Response::Value("bar".into()));
    get(&client_of(&node, tenant("b")));
    stream_connection(URI, 1).connect().unwrap();
    assert_eq!(
        vec!["a".into(), "b".into(), Value::Null],
        tenants(&metrics, CREATE_TIME)
    );
}

#[test]
fn testPipelineCarriesAttributesOfItsClient() {
    let metrics = enable(&[]);
    let node = node(URI);
    node.on_read_response_replies(vec![Response::Value("bar".into())]);
    client_of(&node, tenant("a"))
        .pipeline(vec![("get", vals!["foo"])])
        .unwrap();
    let durations = metrics.recorded(DURATION);
    assert_eq!(vals!["PIPELINE"], column(&durations, NAME));
    assert_eq!(vals!["a"], column(&durations, TENANT));
}

#[test]
fn testTransactionCarriesAttributesOfItsClient() {
    let metrics = enable(&[]);
    client_of(&transactional_node(), tenant("a"))
        .transaction_with(None, |transaction| {
            transaction.call("set", vals!["foo", "bar"]).map(drop)
        })
        .unwrap();
    let durations = metrics.recorded(DURATION);
    assert_eq!(vals!["MULTI"], column(&durations, NAME));
    assert_eq!(vals!["a"], column(&durations, TENANT));
}

#[test]
fn testErrorRaisedWhileBuildingFluentTransactionCarriesAttributesOfItsClient() {
    let metrics = enable(&[]);
    let node = node(URI);
    node.on_execute(|_| Ok(error("NOAUTH Authentication required.")));
    let client = client_of(&node, tenant("a"));
    let mut transaction = client.create_transaction(None).unwrap();
    transaction.call("set", vals!["foo", "bar"]).unwrap_err();
    assert_eq!(Value::from("a"), tenants(&metrics, ERRORS)[0]);
}

#[test]
fn testConnectionOpenedByWatchCarriesAttributesOfItsClient() {
    let metrics = enable(&[]);
    let ok = Response::Status(Status::new("OK"));
    let node = opening(stream_connection(URI, 1), ok);
    let client = client_of(&node, tenant("a"));
    let options = assoc(&[("cas", true.into())]);
    let mut transaction = client.create_transaction(Some(&options)).unwrap();
    transaction.watch("foo".into()).unwrap();
    assert_eq!(vals!["a"], tenants(&metrics, CREATE_TIME));
}

#[test]
fn testClientUsedInsideTransactionOfAnotherOneKeepsItsOwnAttributes() {
    let metrics = enable(&[]);
    let tagged = client_returning("bar", tenant("b"));
    let plain = client_returning("bar", Options::default());
    client_of(&transactional_node(), tenant("a"))
        .transaction_with(None, |transaction| {
            get(&tagged);
            get(&plain);
            transaction.call("set", vals!["foo", "bar"]).map(drop)
        })
        .unwrap();
    let durations = metrics.recorded(DURATION);
    assert_eq!(
        vec!["b".into(), Value::Null, "a".into()],
        column(&durations, TENANT)
    );
    assert_eq!(Value::from("MULTI"), attribute(&durations[2], NAME));
}

#[test]
fn testPublishedAndReceivedMessagesCarryAttributesOfClient() {
    let metrics = enable(&[]);
    client_returning(1, tenant("a"))
        .call("publish", vals!["channel:foo", "hello"])
        .unwrap();
    let node = node(URI);
    let message = list(vals!["message", "channel:foo", "hello"]);
    node.on_read_replies(vec![Response::Value(message)]);
    let client = client_of(&node, tenant("b"));
    let mut pubsub = pub_sub::Consumer::new(&client, None).unwrap();
    pubsub.current().unwrap();
    let messages = metrics.recorded(MESSAGES);
    assert_eq!(vals!["out", "in"], column(&messages, DIRECTION));
    assert_eq!(vals!["a", "b"], column(&messages, TENANT));
}

/// Upstream counts the calls of `getOptions()`; a client has the same
/// options for its whole life here.
#[test]
fn testConsumerReadsAttributesOfClientOnce() {
    let metrics = enable(&[]);
    let node = node(URI);
    let message = || Response::Value(list(vals!["message", "channel:foo", "hello"]));
    node.on_read_replies(vec![message(), message()]);
    let client = client_of(&node, tenant("b"));
    let mut pubsub = pub_sub::Consumer::new(&client, None).unwrap();
    pubsub.current().unwrap();
    pubsub.advance();
    pubsub.current().unwrap();
    assert_eq!(vals!["b", "b"], tenants(&metrics, MESSAGES));
}

#[test]
fn testMessageReceivedByPushConsumerCarriesAttributesOfClient() {
    let metrics = enable(&[]);
    let node = node(URI);
    let message = PhpArray::list(vals!["message", "channel:foo", "hello"]);
    let message = Value::new_object(push::PushResponse::new(message));
    node.on_read_replies(vec![Response::Value(message)]);
    let client = client_of(&node, tenant("b"));
    let consumer = push::Consumer::new(&client, None).unwrap();
    consumer.current().unwrap();
    client_returning(1, Options::default())
        .call("publish", vals!["channel:foo", "hello"])
        .unwrap();
    let messages = metrics.recorded(MESSAGES);
    assert_eq!(vals!["in", "out"], column(&messages, DIRECTION));
    assert_eq!(vec!["b".into(), Value::Null], column(&messages, TENANT));
}

#[test]
fn testConnectionOpenedBySubscriptionCarriesAttributesOfClient() {
    let metrics = enable(&[]);
    let lazy = stream_connection(URI, 1);
    let node = node(URI);
    node.on_write_request(move || lazy.connect());
    let client = client_of(&node, tenant("a"));
    let mut pubsub = pub_sub::Consumer::new(&client, None).unwrap();
    pubsub.subscribe(vals!["channel:foo"]).unwrap();
    assert_eq!(vals!["a"], tenants(&metrics, CREATE_TIME));
}

#[test]
fn testStreamLagCarriesAttributesOfClient() {
    let metrics = enable(&[]);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let entry = vec![
        format!("{}-0", now.as_millis()).into(),
        list(vals!["field", "value"]),
    ];
    let stream = vec!["stream:foo".into(), list(vec![list(entry)])];
    let arguments = vec![Value::Null, Value::Null, names(&["stream:foo"]), "0".into()];
    client_returning(list(vec![list(stream)]), tenant("a"))
        .call("xread", arguments)
        .unwrap();
    assert_eq!(vals!["a"], tenants(&metrics, "redis.client.stream.lag"));
}

#[test]
fn testClientDerivedFromAnotherOneSharesItsAttributes() {
    let metrics = enable(&[]);
    let clients = client_returning("bar", tenant("a")).clients().unwrap();
    for (_, client) in &clients {
        get(client);
    }
    assert_eq!(vals!["a"], tenants(&metrics, DURATION));
}

#[test]
fn testAttributesOfClientAreDroppedOnceItIsDone() {
    let metrics = enable(&[]);
    let node = node(URI);
    node.on_execute_results(vec![Err(boom(&node))]);
    assert_throws(
        client_of(&node, tenant("a")).call("get", vals!["foo"]),
        ExceptionClass::Connection,
        "boom",
    );
    assert_eq!(vals!["a"], tenants(&metrics, DURATION));
    let collector = observability::collector().unwrap();
    let attributes = collector.build_attributes(&PhpArray::new());
    assert_eq!(Value::Null, attribute(&attributes, TENANT));
}
