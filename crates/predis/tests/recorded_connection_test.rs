//! Replays upstream's tests of the aggregate connections, whose nodes are
//! mock objects: the calls that `oracle/recorders/connection_tests.php`
//! recorded, on the Rust connections. Each has to do the same with its
//! nodes, in the same order, and give the same result.
//!
//! Upstream: predis/predis tests/Predis/Connection/Cluster/PredisClusterTest.php tests/Predis/Connection/Cluster/RedisClusterTest.php tests/Predis/Connection/Replication/MasterSlaveReplicationTest.php tests/Predis/Connection/Replication/SentinelReplicationTest.php

use std::any::Any;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use php2rs_compatibility_tools::value::{PhpArray, Value, ops};
use php2rs_predis_predis::cluster::{self, RedisStrategy};
use php2rs_predis_predis::command::Command;
use php2rs_predis_predis::command::factory::{Factory as _, RedisFactory};
use php2rs_predis_predis::connection::cluster::{PredisCluster, RedisCluster, RingNode};
use php2rs_predis_predis::connection::replication::{MasterSlaveReplication, SentinelReplication};
use php2rs_predis_predis::connection::{
    AggregateConnection, Connection as _, Factory, FactoryInterface, Initializer, Node,
    NodeConnection as _, Picker, ReplicationConnection as _, SharedFactory, SharedNode,
};
use php2rs_predis_predis::parameters::Parameters;
use php2rs_predis_predis::replication::{ReadOnly, ReplicationStrategy};
use php2rs_predis_predis::retry::{ExponentialBackoff, Retry};
use php2rs_predis_predis::{Exception, ExceptionClass, Response};
use rstest::rstest;

use crate::fake_connection::FakeNode;
use crate::mock_connection::{
    MockFactory, Shared, SharedScript, describe_parameters, described, index, is_identical, json,
    next, nodes, plain,
};
use crate::recording::{array, decoded, ledger_names, member, recording, replay_all, text};
use crate::support::{assert_same, assoc, list, vals};

/// The ledger's name of the replay.
const REPLAY: &str = "crates/predis/tests/recorded_connection_test.rs::replays_upstreams_calls";

/// The connection under test.
enum Aggregate {
    Predis(PredisCluster),
    Redis(RedisCluster),
    MasterSlave(MasterSlaveReplication),
    Sentinel(SentinelReplication),
}

/// The arguments of a recorded call.
struct Arguments<'a> {
    values: Vec<&'a Value>,
    script: &'a SharedScript,
}

impl Arguments<'_> {
    fn node(&self, at: usize) -> SharedNode {
        let index = index(array(self.values[at]), "node").unwrap();
        SharedNode::clone(&self.script.lock().unwrap().nodes[index])
    }

    fn command(&self) -> Command {
        let given = array(self.values[0]);
        if member(given, "command").unwrap().is_null() {
            return Command::raw("", Vec::new());
        }
        let arguments = decoded(member(given, "arguments").unwrap());
        let arguments = array(&arguments).values().cloned().collect();
        let id = text(given, "command");
        if member(given, "raw").is_some() {
            return Command::raw(&id, arguments);
        }
        RedisFactory::new().create(&id, arguments).unwrap()
    }

    fn string(&self, at: usize) -> String {
        let string = self.values[at].to_php_string().unwrap();
        string.to_string_lossy().into_owned()
    }

    fn int(&self, at: usize) -> i64 {
        ops::to_int(self.values[at])
    }

    fn is_true(&self, at: usize) -> bool {
        self.values[at].is_truthy()
    }

    /// The `ParametersInterface` of an argument.
    fn parameters(&self, at: usize) -> Parameters {
        let parameters = plain(self.values[at]);
        let parameters = member(array(&parameters), "parameters").unwrap().clone();
        Parameters::new(array(&parameters))
    }

    fn factory(&self) -> SharedFactory {
        Shared::new(MockFactory(Shared::clone(self.script)))
    }

    fn picker(&self) -> Picker {
        let script = Shared::clone(self.script);
        Picker::new(move |count| {
            let pick = next(&script, format!("a choice of {count}"), |event| {
                index(event, "of") == Some(count)
            });
            pick.map_or(0, |event| index(&event, "pick").unwrap())
        })
    }

    /// The second argument of `setCommandReadOnly()` and
    /// `setScriptReadOnly()`.
    fn read_only(&self) -> ReadOnly {
        match self.values.get(1) {
            None | Some(Value::Bool(true)) => ReadOnly::Always,
            Some(Value::Bool(false)) => ReadOnly::Never,
            // The closure of testAcceptsCallableToOverrideReadOnlyFlagForCommands.
            Some(_) => ReadOnly::When(|command| {
                let first = command.argument(0);
                first.is_some_and(|first| first.identical(&Value::from("foo")))
            }),
        }
    }

    /// The number of a node in the script.
    fn describe(&self, node: &SharedNode) -> Value {
        let script = self.script.lock().unwrap();
        let mut nodes = script.nodes.iter();
        let position = nodes.position(|other| SharedNode::ptr_eq(other, node));
        drop(script);
        let position = position.expect("a node of the test");
        described("node", Value::Int(i64::try_from(position).unwrap()))
    }

    fn describe_any(&self, node: Option<SharedNode>) -> Value {
        node.map_or(Value::Null, |node| self.describe(&node))
    }

    fn describe_all(&self, nodes: &[SharedNode]) -> Value {
        Value::Array(PhpArray::list(nodes.iter().map(|node| self.describe(node))))
    }
}

fn no_method(method: &str) -> ! {
    panic!("no method {method}")
}

fn describe_reply(reply: Response) -> Value {
    match reply {
        Response::Value(value) => value,
        Response::Status(status) => described("status", Value::from(status.payload())),
        Response::Error(error) => described("error", Value::from(error.message())),
    }
}

fn int(count: usize) -> Value {
    Value::Int(i64::try_from(count).unwrap())
}

/// `new SentinelReplication($service, $sentinels, $connectionFactory)`.
fn sentinel_replication(arguments: &Arguments<'_>) -> SentinelReplication {
    let sentinels = array(arguments.values[1]).values().map(|sentinel| {
        let given = plain(sentinel);
        let object = |name| given.as_array().and_then(|given| member(given, name));
        if let Some(node) = object("node") {
            let node = usize::try_from(ops::to_int(node)).unwrap();
            return Node::from(SharedNode::clone(
                &arguments.script.lock().unwrap().nodes[node],
            ));
        }
        object("parameters").map_or_else(
            || Node::from(given.clone()),
            |parameters| Node::from(Parameters::new(array(parameters))),
        )
    });
    let mut replication = SentinelReplication::new(
        arguments.string(0),
        sentinels.collect(),
        arguments.factory(),
        ReplicationStrategy::new(),
    );
    replication.set_picker(arguments.picker());
    replication
}

impl Aggregate {
    fn new(test: &str, arguments: &Arguments<'_>) -> Self {
        match test {
            "PredisClusterTest" => {
                let strategy = cluster::PredisStrategy::default();
                Self::Predis(PredisCluster::new(arguments.parameters(0), strategy))
            }
            "RedisClusterTest" => {
                let mut cluster =
                    RedisCluster::new(arguments.factory(), arguments.parameters(1), None, None);
                cluster.set_picker(arguments.picker());
                Self::Redis(cluster)
            }
            "MasterSlaveReplicationTest" => {
                let mut replication = MasterSlaveReplication::default();
                replication.set_picker(arguments.picker());
                Self::MasterSlave(replication)
            }
            "SentinelReplicationTest" => Self::Sentinel(sentinel_replication(arguments)),
            other => panic!("no aggregate for {other}"),
        }
    }

    fn aggregate(&self) -> &dyn AggregateConnection {
        match self {
            Self::Predis(cluster) => cluster,
            Self::Redis(cluster) => cluster,
            Self::MasterSlave(replication) => replication,
            Self::Sentinel(replication) => replication,
        }
    }

    /// `$aggregate->$method(...$arguments)`.
    fn call(&self, method: &str, arguments: &Arguments<'_>) -> Result<Value, Exception> {
        let aggregate = self.aggregate();
        match method {
            "connect" => aggregate.connect()?,
            "disconnect" => aggregate.disconnect(),
            "write" => aggregate.write(arguments.values[0].as_string().unwrap().as_bytes())?,
            "read" => return aggregate.read().map(describe_reply),
            "getParameters" => {
                let parameters = aggregate.connection_parameters();
                return Ok(parameters.as_ref().map_or(Value::Null, describe_parameters));
            }
            "executeCommandOnEachNode" => {
                let cluster = aggregate.as_cluster().unwrap();
                let replies = cluster.execute_on_each_node(&arguments.command())?;
                let replies = replies.into_iter().map(describe_reply);
                return Ok(Value::Array(PhpArray::list(replies)));
            }
            "writeRequest" => aggregate.write_request(&arguments.command())?,
            "add" => aggregate.add(arguments.node(0)),
            "isConnected" => return Ok(aggregate.is_connected().into()),
            "readResponse" => {
                return aggregate
                    .read_response(&arguments.command())
                    .map(describe_reply);
            }
            "executeCommand" => {
                return aggregate.execute(&arguments.command()).map(describe_reply);
            }
            "remove" => return Ok(aggregate.remove(&*arguments.node(0)).into()),
            "getConnectionByCommand" => {
                let connection = aggregate.connection_by_command(&arguments.command())?;
                return Ok(arguments.describe(&connection));
            }
            "getConnectionById" => {
                let connection = aggregate.connection_by_id(&arguments.string(0));
                return Ok(arguments.describe_any(connection));
            }
            "getIterator" => {
                if let Self::Predis(cluster) = self {
                    let entries = cluster.iterator().into_iter();
                    let entries = entries.map(|(id, node)| (id, arguments.describe(&node)));
                    return Ok(Value::Array(entries.collect()));
                }
                let nodes = aggregate.as_cluster().unwrap().nodes()?;
                return Ok(arguments.describe_all(&nodes));
            }
            _ => {
                return match self {
                    Self::Predis(cluster) => predis_cluster(cluster, method, arguments),
                    Self::Redis(cluster) => redis_cluster(cluster, method, arguments),
                    Self::MasterSlave(replication) => master_slave(replication, method, arguments),
                    Self::Sentinel(replication) => sentinel(replication, method, arguments),
                };
            }
        }
        Ok(Value::Null)
    }

    /// A call on `getSlotMap()` or `getReplicationStrategy()`.
    fn call_part(&self, method: &str, arguments: &Arguments<'_>) -> Result<Value, Exception> {
        let mut strategy = match self {
            Self::Redis(cluster) => return slot_map(cluster, method, arguments),
            Self::MasterSlave(replication) => replication.strategy(),
            Self::Sentinel(replication) => replication.strategy(),
            Self::Predis(_) => no_method(method),
        };
        let name = arguments.string(0);
        match method {
            "setCommandReadOnly" => strategy.set_command_read_only(&name, arguments.read_only()),
            "setScriptReadOnly" => {
                strategy.set_script_read_only(name.as_bytes(), arguments.read_only());
            }
            _ => no_method(method),
        }
        drop(strategy);
        Ok(Value::Null)
    }
}

fn predis_cluster(
    cluster: &PredisCluster,
    method: &str,
    arguments: &Arguments<'_>,
) -> Result<Value, Exception> {
    let node = match method {
        "count" => return Ok(int(cluster.count())),
        "getConnectionByAlias" => cluster.connection_by_alias(&arguments.string(0)),
        "getConnectionBySlot" => {
            cluster.connection_by_slot(u32::try_from(arguments.int(0)).unwrap())?
        }
        "getConnectionByKey" => cluster.connection_by_key(arguments.string(0).as_bytes())?,
        _ => no_method(method),
    };
    Ok(arguments.describe_any(node))
}

fn redis_cluster(
    cluster: &RedisCluster,
    method: &str,
    arguments: &Arguments<'_>,
) -> Result<Value, Exception> {
    match method {
        "count" => return Ok(int(cluster.count())),
        "removeById" => return Ok(cluster.remove_by_id(&arguments.string(0)).into()),
        "getConnectionBySlot" => {
            let connection = cluster.connection_by_slot(arguments.int(0))?;
            return Ok(arguments.describe(&connection));
        }
        "getRetryInterval" => {
            return Ok(int(usize::try_from(cluster.retry_interval()).unwrap()));
        }
        "useClusterSlots" => cluster.use_cluster_slots(arguments.is_true(0)),
        "setRetryLimit" => cluster.set_retry_limit(arguments.int(0)),
        "setRetryInterval" => {
            cluster.set_retry_interval(u64::try_from(arguments.int(0)).unwrap());
        }
        "executeCommandOnSlotOwner" => {
            let reply = cluster.execute_on_slot_owner(&arguments.command())?;
            return Ok(describe_reply(reply));
        }
        "applyMovedResponse" => cluster.apply_moved_response(&arguments.string(0))?,
        "applyReadOnlyResponse" => cluster.apply_read_only_response(&*arguments.node(0))?,
        "applyNodeFailure" => cluster.apply_node_failure(&*arguments.node(0))?,
        "askSlotMap" => cluster.ask_slot_map(None)?,
        "buildSlotMap" => cluster.build_slot_map()?,
        _ => no_method(method),
    }
    Ok(Value::Null)
}

/// The calls on `getSlotMap()`.
fn slot_map(
    cluster: &RedisCluster,
    method: &str,
    arguments: &Arguments<'_>,
) -> Result<Value, Exception> {
    let mut slot_map = cluster.slot_map();
    Ok(match method {
        "setSlots" => {
            let (first, last) = (arguments.int(0), arguments.int(1));
            slot_map.set_slots(first, last, arguments.string(2))?;
            Value::Null
        }
        "toArray" => Value::Array(slot_map.to_array()),
        "count" => Value::Int(slot_map.count()),
        _ => no_method(method),
    })
}

fn master_slave(
    replication: &MasterSlaveReplication,
    method: &str,
    arguments: &Arguments<'_>,
) -> Result<Value, Exception> {
    match method {
        "setConnectionFactory" => replication.set_connection_factory(arguments.factory()),
        "setAutoDiscovery" => replication.set_auto_discovery(arguments.is_true(0))?,
        "discover" => replication.discover()?,
        "getConnectionByAlias" => {
            let connection = replication.connection_by_alias(&arguments.string(0));
            return Ok(arguments.describe_any(connection));
        }
        "getConnectionByRole" => {
            let connection = replication.connection_by_role(&arguments.string(0));
            return Ok(arguments.describe_any(connection));
        }
        _ => return replicas(replication, method, arguments),
    }
    Ok(Value::Null)
}

fn sentinel(
    replication: &SentinelReplication,
    method: &str,
    arguments: &Arguments<'_>,
) -> Result<Value, Exception> {
    match method {
        "setRetryLimit" => replication.set_retry_limit(arguments.int(0)),
        "setRetryWait" => replication.set_retry_wait(ops::to_float(arguments.values[0])),
        "updateSentinels" => replication.update_sentinels()?,
        "querySentinel" => replication.query_sentinel()?,
        "getConnectionByRole" => {
            let connection = replication.connection_by_role(&arguments.string(0))?;
            return Ok(arguments.describe_any(connection));
        }
        "getSentinelConnection" => {
            return Ok(arguments.describe(&replication.sentinel_connection()?));
        }
        "sentinels" => {
            let sentinels = replication.sentinels().into_iter();
            let sentinels = sentinels.map(|sentinel| match sentinel {
                Node::Description(value) => value,
                Node::Parameters(parameters) => describe_parameters(&parameters),
                Node::Connection(connection) => arguments.describe(&connection),
            });
            return Ok(Value::Array(PhpArray::list(sentinels)));
        }
        _ => return replicas(replication, method, arguments),
    }
    Ok(Value::Null)
}

/// The methods of `ReplicationInterface`.
fn replicas(
    aggregate: &dyn AggregateConnection,
    method: &str,
    arguments: &Arguments<'_>,
) -> Result<Value, Exception> {
    let replication = aggregate.as_replication().unwrap();
    let node = match method {
        "switchTo" => {
            replication.switch_to(&arguments.node(0))?;
            None
        }
        "switchToMaster" => {
            replication.switch_to_master()?;
            None
        }
        "switchToSlave" => {
            replication.switch_to_slave()?;
            None
        }
        "getCurrent" => replication.current(),
        "getMaster" => replication.master()?,
        "getSlaves" => return Ok(arguments.describe_all(&replication.slaves()?)),
        _ => no_method(method),
    };
    Ok(arguments.describe_any(node))
}

/// Whether the call had PHP's outcome.
fn is_outcome(
    script: &SharedScript,
    call: &PhpArray,
    actual: &Result<Value, Exception>,
) -> Result<(), String> {
    let is_same = match (actual, member(call, "throws").map(array)) {
        (Ok(actual), None) => {
            let expected = member(call, "returns").unwrap();
            is_identical(&plain(expected), actual)
        }
        (Err(e), Some(thrown)) => {
            let nodes = script.lock().unwrap().nodes.clone();
            let is_same_node = match (index(thrown, "node"), &e.connection) {
                (None, None) => true,
                (Some(index), Some(node)) => SharedNode::ptr_eq(&nodes[index], node),
                _ => false,
            };
            text(thrown, "class") == e.class.name()
                && text(thrown, "message") == e.message
                && is_same_node
        }
        _ => false,
    };
    if is_same {
        return Ok(());
    }
    Err(format!("PHP: {}\n    Rust: {actual:?}", json(call)))
}

/// Makes a recorded call on the last aggregate or the one that it names.
fn replay_call(
    test: &str,
    call: &PhpArray,
    script: &SharedScript,
    aggregates: &mut Vec<Aggregate>,
) -> Result<(), String> {
    let method = text(call, "call");
    if method == "__construct" && member(call, "part").is_some() {
        // The strategy of the next aggregate: it is a new one.
        return Ok(());
    }
    let returns = member(call, "returns").and_then(Value::as_array);
    if returns.is_some_and(|value| member(value, "object").is_some()) {
        // getSlotMap() and getReplicationStrategy(): the next calls are on
        // the object.
        return Ok(());
    }
    let events = member(call, "events").map(array).into_iter();
    let events = events.flat_map(PhpArray::values);
    script.lock().unwrap().events = events.map(|event| array(event).clone()).collect();
    let arguments = Arguments {
        values: array(member(call, "with").unwrap()).values().collect(),
        script,
    };
    let start = Instant::now();
    let actual = if method == "__construct" {
        aggregates.push(Aggregate::new(test, &arguments));
        Ok(Value::Null)
    } else {
        let aggregate = &aggregates[index(call, "on").unwrap()];
        if member(call, "part").is_some() {
            aggregate.call_part(&method, &arguments)
        } else {
            aggregate.call(&method, &arguments)
        }
    };
    if let Some(seconds) = member(call, "seconds") {
        let difference = start.elapsed().as_secs_f64() - ops::to_float(seconds);
        if difference.abs() > 1.0 {
            return Err(format!("{difference} seconds more than PHP"));
        }
    }
    script.lock().unwrap().finish()?;
    is_outcome(script, call, &actual)
}

fn replay(case: &PhpArray) -> Result<(), String> {
    let script = SharedScript::default();
    let parameters = array(member(case, "nodes").unwrap()).values();
    let parameters = parameters.map(|parameters| Parameters::new(array(&plain(parameters))));
    let nodes = nodes(&script, parameters);
    script.lock().unwrap().nodes = nodes;
    let file = text(case, "file");
    let test = file.rsplit('/').next().unwrap().trim_end_matches(".php");
    let mut aggregates = Vec::new();
    for (number, call) in array(member(case, "calls").unwrap()).values().enumerate() {
        let call = array(call);
        replay_call(test, call, &script, &mut aggregates)
            .map_err(|problem| format!("call {number}, {}(): {problem}", text(call, "call")))?;
    }
    // The nodes and the script have one another.
    script.lock().unwrap().nodes.clear();
    Ok(())
}

#[test]
fn replays_upstreams_calls() {
    replay_all(&recording("connection"), replay);
}

#[test]
fn the_ledger_names_the_recorded_tests() {
    ledger_names(&["connection"], REPLAY);
}

fn factory() -> SharedFactory {
    Shared::new(Factory::new())
}

/// `PredisClusterTest`.
#[test]
fn testExposesCommandHashStrategy() {
    let strategy = cluster::PredisStrategy::default();
    let cluster = PredisCluster::new(Parameters::default(), strategy);
    let strategy = cluster.strategy();
    let is_hash_strategy = {
        let strategy: &dyn Any = &*strategy;
        strategy.is::<cluster::PredisStrategy<cluster::HashRing<RingNode>>>()
    };
    drop(strategy);
    assert!(is_hash_strategy);
}

/// `RedisClusterTest`.
#[test]
fn testAcceptsCustomConnectionFactory() {
    let factory = factory();
    let cluster = RedisCluster::new(
        SharedFactory::clone(&factory),
        Parameters::default(),
        None,
        None,
    );
    assert!(SharedFactory::ptr_eq(&factory, cluster.factory()));
}

#[test]
fn testUsesRedisClusterStrategyByDefault() {
    let cluster = RedisCluster::new(factory(), Parameters::default(), None, None);
    let strategy: &dyn Any = cluster.strategy();
    assert!(strategy.is::<RedisStrategy>());
}

#[derive(Debug)]
struct OneSlot;

impl cluster::Strategy for OneSlot {
    fn slot(&self, _command: &Command) -> Result<Option<u32>, Exception> {
        Ok(Some(1))
    }

    fn slot_by_key(&self, _key: &[u8]) -> Result<u32, Exception> {
        Ok(1)
    }

    fn has_same_slot(&self, _keys: &[Vec<u8>]) -> bool {
        true
    }
}

#[test]
fn testAcceptsCustomClusterStrategy() {
    let cluster = RedisCluster::new(
        factory(),
        Parameters::default(),
        Some(Box::new(OneSlot)),
        None,
    );
    let strategy: &dyn Any = cluster.strategy();
    assert!(strategy.is::<OneSlot>());
}

#[test]
fn testReadThrowsTimeoutExceptionWhenNoConnectionHasDataToRead() {
    let cluster = RedisCluster::new(factory(), Parameters::default(), None, None);
    let servers = [6379, 6380].map(|port| {
        let parameters = [("port", port.into()), ("read_write_timeout", "0.01".into())];
        let node = FakeNode::with_parameters(Parameters::new(&assoc(&parameters)));
        node.set_silent();
        cluster.add(node.shared().unwrap());
        node
    });
    let exception = cluster.read().unwrap_err();
    assert_eq!(ExceptionClass::Timeout, exception.class);
    for node in servers {
        assert_ne!(0, node.count("hasDataToRead"));
        assert_eq!(0, node.count("read"));
    }
}

/// A strategy that differs from the default one.
fn strategy() -> ReplicationStrategy {
    let mut strategy = ReplicationStrategy::new();
    strategy.set_command_read_only("SET", ReadOnly::Always);
    strategy
}

/// Whether the strategy is the one of [`strategy`].
fn is_given(strategy: &ReplicationStrategy) -> bool {
    let command = Command::raw("SET", Vec::new());
    strategy.is_read_operation(&command).unwrap()
}

/// `MasterSlaveReplicationTest`.
#[test]
fn testExposesReplicationStrategy() {
    let replication = MasterSlaveReplication::default();
    assert!(!is_given(&replication.strategy()));
    let replication = MasterSlaveReplication::new(strategy());
    assert!(is_given(&replication.strategy()));
}

/// `SentinelReplicationTest`.
#[test]
fn testMethodGetReplicationStrategyReturnsInstance() {
    let sentinels = vec![Node::from("tcp://127.0.0.1:5381?role=sentinel")];
    let replication = SentinelReplication::new("svc", sentinels, factory(), strategy());
    assert!(is_given(&replication.strategy()));
}

/// A factory whose connections all fail, and what it was given.
#[derive(Debug, Default)]
struct Failing(Mutex<Vec<Value>>);

impl FactoryInterface for Failing {
    fn define(&mut self, _scheme: &str, _initializer: Initializer) {}

    fn undefine(&mut self, _scheme: &str) {}

    fn create(&self, parameters: &Value) -> Result<SharedNode, Exception> {
        self.0.lock().unwrap().push(parameters.clone());
        let node = FakeNode::new();
        node.on_execute(|_| Err(Exception::new(ExceptionClass::StreamInit, "refused")));
        Ok(node)
    }

    fn create_with(&self, _parameters: Parameters) -> Result<SharedNode, Exception> {
        unreachable!("the Sentinels are arrays")
    }
}

/// The answer to `SENTINEL sentinels` with one more Sentinel.
fn one_peer() -> Response {
    let peer = vals![
        "name",
        "127.0.0.1:5382",
        "ip",
        "127.0.0.1",
        "port",
        "5382",
        "runid",
        "a113aa7a0d4870a85bb22b4b605fd26eb93ed40e",
        "flags",
        "sentinel",
    ];
    Response::Value(list(vec![list(peer)]))
}

fn retry() -> Value {
    let strategy = ExponentialBackoff::new(1000, 10_000, false);
    Value::new_object(Retry::new(strategy, 2))
}

/// The node of `getMockSentinelConnection($parameters)` with these answers.
fn mock_sentinel(parameters: &PhpArray, answers: Vec<Result<Response, Exception>>) -> Node {
    let node = FakeNode::with_parameters(Parameters::new(parameters));
    node.on_execute_results(answers);
    Node::from(node as SharedNode)
}

/// Upstream changes the private properties so that the second Sentinel is
/// next; here the first one fails.
#[rstest]
#[case::tls_credentials_timeout_and_explicit_retry(
    &[
        ("scheme", "tls".into()),
        ("host", "127.0.0.1".into()),
        ("port", 5381_i64.into()),
        ("role", "sentinel".into()),
        ("alias", "sentinel1".into()),
        ("username", "sentinel-user".into()),
        ("password", "sentinel-secret".into()),
        ("timeout", 0.5.into()),
        ("ssl", assoc(&[("verify_peer", false.into())]).into()),
        ("retry", retry()),
    ],
    &[
        ("scheme", "tls".into()),
        ("protocol", 2_i64.into()),
        ("username", "sentinel-user".into()),
        ("password", "sentinel-secret".into()),
        ("timeout", 0.5.into()),
        ("ssl", assoc(&[("verify_peer", false.into())]).into()),
    ]
)]
#[case::unix_socket_strips_scheme_path_alias_and_default_retry(
    &[
        ("scheme", "unix".into()),
        ("path", "/tmp/sentinel.sock".into()),
        ("role", "sentinel".into()),
        ("alias", "sentinel1".into()),
    ],
    &[
        ("protocol", 2_i64.into()),
        ("password", Value::Null),
        ("timeout", 0.1.into()),
    ]
)]
fn testUpdateSentinelsInheritsParametersFromQueriedSentinel(
    #[case] source: &[(&str, Value)],
    #[case] inherited: &[(&str, Value)],
) {
    let failure = Exception::new(ExceptionClass::StreamInit, "refused");
    let sentinel = mock_sentinel(&assoc(source), vec![Ok(one_peer()), Err(failure)]);
    let factory = Shared::new(Failing::default());
    let replication = SentinelReplication::new(
        "svc",
        vec![sentinel],
        Shared::clone(&factory) as SharedFactory,
        ReplicationStrategy::new(),
    );
    replication.update_sentinels().unwrap();
    replication.update_sentinels().unwrap_err();
    let mut made = factory.0.lock().unwrap().clone();
    assert_eq!(2, made.len());
    let Some(Value::Array(mut actual)) = made.pop() else {
        panic!("not an array");
    };
    let retry = actual.remove(&"retry".into());
    let has_retry = source.iter().any(|(name, _)| *name == "retry");
    assert_eq!(has_retry, retry.is_some());
    let mut expected = assoc(&[
        ("host", "127.0.0.1".into()),
        ("port", "5382".into()),
        ("role", "sentinel".into()),
        ("database", Value::Null),
    ]);
    for (name, value) in inherited {
        expected.insert(*name, value.clone());
    }
    assert_eq!(expected.len(), actual.len(), "{actual:?}");
    for (name, value) in &expected {
        assert_same(value, actual.get(name).unwrap());
    }
}

#[test]
fn testGetParametersReturnsParametersFromArrayAfterQuerySentinel() {
    let parameters = assoc(&[("port", 5381_i64.into()), ("role", "sentinel".into())]);
    let master = Response::Value(list(vals!["127.0.0.1", "6381"]));
    let replicas = Response::Value(list(Vec::new()));
    let sentinel = mock_sentinel(&parameters, vec![Ok(one_peer()), Ok(master), Ok(replicas)]);
    let replication =
        SentinelReplication::new("srv", vec![sentinel], factory(), ReplicationStrategy::new());
    replication.query_sentinel().unwrap();
    // Upstream sets the private property to null.
    let master = replication.master().unwrap().unwrap();
    assert!(replication.remove(&*master));
    let parameters = replication.connection_parameters().unwrap();
    assert_eq!("127.0.0.1", parameters.string("host").unwrap());
    assert_eq!("5381", parameters.string("port").unwrap());
}

#[test]
fn testGetParametersReturnsNullWhenNoConnectionsAvailable() {
    let replication =
        SentinelReplication::new("srv", Vec::new(), factory(), ReplicationStrategy::new());
    assert!(replication.connection_parameters().is_none());
}

/// The time of `setRetryInterval()` is in milliseconds, and doubles.
#[test]
fn waits_longer_before_each_retry() {
    let cluster = RedisCluster::new(factory(), Parameters::default(), None, None);
    // No server has this port.
    let node = Factory::new().create(&"tcp://127.0.0.1:1".into());
    cluster.add(node.unwrap());
    cluster.use_cluster_slots(false);
    cluster.set_retry_interval(20);
    cluster.set_retry_limit(2);
    let start = Instant::now();
    let failed = cluster.execute(&Command::raw("GET", vec!["key".into()]));
    assert_eq!(ExceptionClass::StreamInit, failed.unwrap_err().class);
    assert!(start.elapsed() >= Duration::from_millis(20 + 40));
}
