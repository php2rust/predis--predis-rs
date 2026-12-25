//! Port of tests/Predis/Configuration/Option/AggregateTest.php,
//! ClusterTest.php and ReplicationTest.php, whose tests are the same for the
//! most part.
//!
//! Upstream's options are mock objects that expect which options are read;
//! here each of these options is a callable that notes when it is read.
//!
//! Upstream: predis/predis tests/Predis/Configuration/Option/AggregateTest.php tests/Predis/Configuration/Option/ClusterTest.php tests/Predis/Configuration/Option/ReplicationTest.php

use std::any::Any;
use std::sync::Mutex;

use php2rs_compatibility_tools::value::{PhpArray, PhpObject, Value};
use php2rs_predis_predis::cluster::Crc16;
use php2rs_predis_predis::connection::replication::MasterSlaveReplication;
use php2rs_predis_predis::connection::{FactoryInterface, Initializer, Node, SharedFactory};
use php2rs_predis_predis::options::OptionValue;
use php2rs_predis_predis::options::option::Aggregate::{self, Cluster, Replication};
use php2rs_predis_predis::{
    Exception, ExceptionClass, Options, Parameters, SharedConnection, SharedNode,
};
use rstest::rstest;

use crate::mock_connection::Shared;
use crate::scripted_connection::{MockAggregate, ScriptedConnection};
use crate::support::{Counter, assert_throws, is_same};

const SERVERS: [&str; 2] = ["127.0.0.1:6379", "127.0.0.1:6380"];

/// The mock object of a factory, with what it was asked for.
#[derive(Debug, Default)]
struct MockFactory {
    made: Mutex<Vec<(String, SharedNode)>>,
}

impl FactoryInterface for MockFactory {
    fn define(&mut self, _scheme: &str, _initializer: Initializer) {
        unreachable!("an aggregate defines no scheme")
    }

    fn undefine(&mut self, _scheme: &str) {
        unreachable!("an aggregate defines no scheme")
    }

    fn create(&self, parameters: &Value) -> Result<SharedNode, Exception> {
        let node: SharedNode = ScriptedConnection::of_lines(&[]);
        let made = (text(parameters), SharedNode::clone(&node));
        self.made.lock().unwrap().push(made);
        Ok(node)
    }

    fn create_with(&self, _parameters: Parameters) -> Result<SharedNode, Exception> {
        unreachable!("the servers are strings")
    }
}

fn text(value: &Value) -> String {
    let text = value.to_php_string().expect("a string");
    text.to_string_lossy().into_owned()
}

/// The options that were read, in their order.
type Reads = Shared<Mutex<Vec<&'static str>>>;

/// Options of which each of `values` notes that it is read.
fn options(values: Vec<(&'static str, OptionValue)>) -> (Options, Reads) {
    let reads = Reads::default();
    let mut options = Options::default();
    for (name, value) in values {
        let reads = Shared::clone(&reads);
        let callable = move |_: &Options| {
            reads.lock().unwrap().push(name);
            Ok(value.clone())
        };
        options = options.with(name, OptionValue::Callable(Shared::new(callable)));
    }
    (options, reads)
}

#[track_caller]
fn assert_reads(expected: &[&str], reads: &Reads) {
    assert_eq!(expected, &**reads.lock().unwrap());
}

fn connections() -> (&'static str, OptionValue) {
    let factory = Shared::new(MockFactory::default());
    ("connections", OptionValue::Connections(factory))
}

/// `filter($options, $callable)` with a callable that gives `connection`,
/// and its calls, which have to have `nodes`, the options and `option`.
fn with_callable(
    option: Aggregate,
    nodes: &[&'static str],
    options: Options,
    connection: SharedConnection,
) -> (Options, Counter) {
    let (calls, expected) = (Counter::default(), nodes.to_vec());
    let counter = calls.clone();
    let callable = move |nodes: &mut Vec<Node>, options: &Options, given: Aggregate| {
        counter.add();
        let nodes = nodes.iter().map(|node| match node {
            Node::Description(uri) => text(uri),
            other => panic!("not a string: {other:?}"),
        });
        assert_eq!(expected, nodes.collect::<Vec<_>>());
        assert!(options.defined("marker"));
        assert_eq!(option, given);
        Ok(SharedConnection::clone(&connection))
    };
    let options = options.with("marker", true).with(
        option.name(),
        OptionValue::AggregateCallable(Shared::new(callable)),
    );
    (options, calls)
}

/// `$initializer($parameters, $autoaggregate)`.
fn create(
    options: &Options,
    option: Aggregate,
    nodes: &[&'static str],
    is_automatic: bool,
) -> Result<SharedConnection, Exception> {
    let nodes = nodes.iter().map(|server| Node::from(*server)).collect();
    let initializer = options.aggregate(option)?.expect("an initializer");
    initializer.create(options, nodes, is_automatic)
}

/// `assertInstanceOf($class, $connection)`.
#[track_caller]
fn assert_class(expected: &str, connection: &SharedConnection) {
    assert_eq!(
        format!("Predis\\Connection\\{expected}"),
        connection.class()
    );
}

/// `AggregateTest::testDefaultOptionValue`.
#[test]
fn the_aggregate_has_no_default() {
    let default = Options::default().default_of("aggregate").unwrap();
    assert!(matches!(default, OptionValue::Value(Value::Null)));
}

/// `testDefaultOptionValue` of the other two, and
/// `testAcceptsShortNameStringPredis`.
#[rstest]
#[case::of_a_cluster(Cluster, "Cluster\\PredisCluster")]
#[case::of_a_replication(Replication, "Replication\\MasterSlaveReplication")]
fn makes_the_default(#[case] option: Aggregate, #[case] class: &str) {
    let (options, reads) = options(vec![connections()]);
    let default = options.default_of(option.name()).unwrap();
    let OptionValue::AggregateInitializer(initializer) = default else {
        panic!("not an initializer");
    };
    let connection = initializer.create(&options, Vec::new(), false).unwrap();
    assert_class(class, &connection);
    let options = options.with(option.name(), "predis");
    assert_class(class, &create(&options, option, &[], false).unwrap());
    assert_reads(&[], &reads);
}

/// Without the servers, for a callable of any of the options.
#[rstest]
#[case::testAcceptsCallableAsConnectionInitializer(&SERVERS, false)]
#[case::testReturnedCallableWrapperDoesNotTriggerAggregationWhenSecondArgumentIsFalse(
    &SERVERS,
    false
)]
#[case::testReturnedCallableWrapperDoesNotTriggerAggregationWhenFirstArgumentIsEmptyAndSecondArgumentIsTrue(
    &[],
    true
)]
fn does_not_add_the_servers(
    #[values(Aggregate::Aggregate, Cluster, Replication)] option: Aggregate,
    #[case] servers: &[&'static str],
    #[case] is_automatic: bool,
) {
    let (options, reads) = options(vec![connections()]);
    let aggregate = Shared::new(MockAggregate::default());
    let given = Shared::<MockAggregate>::clone(&aggregate);
    let (options, calls) = with_callable(option, servers, options, given);
    let connection = create(&options, option, servers, is_automatic).unwrap();
    assert!(is_same(&aggregate, &connection));
    assert_eq!(1, calls.count());
    assert!(aggregate.added().is_empty());
    assert_reads(&[], &reads);
}

/// `testReturnedCallableWrapperTriggersAggregationWhenSecondArgumentIsTrue`,
/// and `...ByDefault`, which has the same body.
#[rstest]
fn adds_the_servers(#[values(Aggregate::Aggregate, Cluster, Replication)] option: Aggregate) {
    let factory = Shared::new(MockFactory::default());
    let given: SharedFactory = Shared::<MockFactory>::clone(&factory);
    let (options, reads) = options(vec![("connections", OptionValue::Connections(given))]);
    let aggregate = Shared::new(MockAggregate::default());
    let given = Shared::<MockAggregate>::clone(&aggregate);
    let (options, calls) = with_callable(option, &SERVERS, options, given);
    let connection = create(&options, option, &SERVERS, true).unwrap();
    assert!(is_same(&aggregate, &connection));
    assert_eq!(1, calls.count());
    assert_reads(&["connections"], &reads);
    let made = factory.made.lock().unwrap().clone();
    let (asked, nodes): (Vec<_>, Vec<_>) = made.into_iter().unzip();
    assert_eq!(SERVERS, *asked);
    let added = aggregate.added();
    assert_eq!(nodes.len(), added.len());
    let mut pairs = nodes.iter().zip(&added);
    assert!(pairs.all(|(made, added)| is_same(made, added)));
}

#[rstest]
fn testThrowsExceptionOnInvalidReturnTypeOfConnectionInitializer(
    #[values(Aggregate::Aggregate, Cluster, Replication)] option: Aggregate,
) {
    let node = ScriptedConnection::of_lines(&[]);
    let (options, calls) = with_callable(option, &SERVERS, Options::default(), node);
    let created = create(&options, option, &SERVERS, false);
    let error = created.expect_err("an exception was expected");
    assert_eq!(ExceptionClass::InvalidArgument, error.class);
    let start = format!(
        "Predis\\Configuration\\Option\\{option:?} expects the supplied callable to return an instance of Predis\\Connection\\AggregateConnectionInterface, but "
    );
    assert!(error.message.starts_with(&start), "{error}");
    assert!(error.message.ends_with(" was returned"), "{error}");
    assert_eq!(1, calls.count());
}

/// The mock object of an aggregate connection, which is not a callable.
#[derive(Debug)]
struct MockConnection;

impl PhpObject for MockConnection {
    fn class(&self) -> &'static str {
        "Mock_Connection"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }
}

/// `testThrowsExceptionOnInstanceOfAggregateConnectionInterface`,
/// `...ClusterInterface` and `...ReplicationInterface`, and
/// `testThrowsExceptionOnBooleanValue`.
#[rstest]
#[case::of_an_aggregate(
    Aggregate::Aggregate,
    Value::new_object(MockConnection),
    "Aggregate expects a callable object acting as an aggregate connection initializer"
)]
#[case::of_a_cluster(
    Cluster,
    Value::new_object(MockConnection),
    "Cluster expects either a string or a callable value, Mock_Connection given"
)]
#[case::of_a_replication(
    Replication,
    Value::new_object(MockConnection),
    "Replication expects either a string or a callable value, Mock_Connection given"
)]
#[case::testThrowsExceptionOnBooleanValue(
    Replication,
    true.into(),
    "Replication expects either a string or a callable value, boolean given"
)]
fn refuses_other_values(#[case] option: Aggregate, #[case] value: Value, #[case] message: &str) {
    let options = Options::default().with(option.name(), value);
    let message = format!("Predis\\Configuration\\Option\\{message}");
    let initializer = options.aggregate(option);
    assert_throws(initializer, ExceptionClass::InvalidArgument, &message);
}

#[rstest]
#[case::of_a_cluster(
    Cluster,
    "Cluster expects either `predis`, `redis` or `redis-cluster` as valid string values, `unknown` given"
)]
#[case::of_a_replication(
    Replication,
    "Replication expects either `predis`, `sentinel` or `redis-sentinel` as valid string values, `unknown` given"
)]
fn testThrowsExceptionOnInvalidShortNameString(#[case] option: Aggregate, #[case] message: &str) {
    let options = Options::default().with(option.name(), "unknown");
    let message = format!("Predis\\Configuration\\Option\\{message}");
    let initializer = options.aggregate(option);
    assert_throws(initializer, ExceptionClass::InvalidArgument, &message);
}

#[rstest]
#[case::testAcceptsShortNameStringRedis("redis")]
#[case::testAcceptsShortNameStringRedisCluster("redis-cluster")]
fn makes_a_redis_cluster(#[case] name: &str) {
    let crc16 = OptionValue::HashGenerator(Shared::new(Crc16));
    let (options, reads) = options(vec![connections(), ("crc16", crc16)]);
    let options = options.with("cluster", name);
    let connection = create(&options, Cluster, &[], false).unwrap();
    assert_class("Cluster\\RedisCluster", &connection);
    assert_reads(&["connections", "crc16"], &reads);
}

#[test]
fn testConfiguresAutomaticDiscoveryWhenAutodiscoveryOptionIsPresent() {
    let (options, reads) = options(vec![("autodiscovery", true.into()), connections()]);
    let connection = create(&options, Replication, &[], false).unwrap();
    assert_class("Replication\\MasterSlaveReplication", &connection);
    let connection: &dyn Any = &*connection;
    let replication: &MasterSlaveReplication = connection.downcast_ref().unwrap();
    assert!(replication.auto_discovery());
    assert_reads(&["autodiscovery", "connections"], &reads);
}

/// The Sentinels are not added as servers.
#[rstest]
fn testAcceptsShortNameStringSentinel(#[values("sentinel", "redis-sentinel")] name: &str) {
    let (options, reads) = options(vec![("service", "mymaster".into()), connections()]);
    let options = options.with("replication", name);
    let sentinel: SharedNode = ScriptedConnection::of_lines(&[]);
    let nodes = vec![Node::from(SharedNode::clone(&sentinel))];
    let initializer = options.aggregate(Replication).unwrap().unwrap();
    let connection = initializer.create(&options, nodes, true).unwrap();
    assert_class("Replication\\SentinelReplication", &connection);
    let replication = connection.as_sentinel().unwrap();
    let actual = replication.sentinel_connection().unwrap();
    assert!(is_same(&sentinel, &actual));
    assert_reads(&["service", "connections"], &reads);
}
