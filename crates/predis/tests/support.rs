//! Helpers of the tests: values, PHPUnit's `assertSame()`, and the client
//! of the connected tests (`PredisTestCase::createClient()`).
//!
//! The connected tests (upstream's `@group connected`) need a Redis
//! server: set `REDIS_SERVER_HOST` (and `REDIS_SERVER_PORT`, default
//! 6379). They use the database `REDIS_SERVER_DBNUM` (default 15, not
//! upstream's 0, because each test flushes it). Without
//! `REDIS_SERVER_HOST` they are skipped; with `REDIS_REQUIRE_SERVERS=1`
//! they fail then.
//!
//! The others need the versions and the modules of [`server`], on servers
//! of their own.
//!
//! Upstream: none

use std::collections::BTreeSet;
use std::io::{self, Write as _};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::{env, fmt, thread};

use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use php2rs_predis_predis::options::OptionValue;
use php2rs_predis_predis::{Client, Exception, ExceptionClass, Options, Parameters, Response};

use crate::mock_connection::Shared;
use crate::recording::array;

/// A list of values: `vals!["a", 1_i64]` is `['a', 1]`.
macro_rules! vals {
    ($($value:expr),* $(,)?) => {
        Vec::<php2rs_compatibility_tools::value::Value>::from([$(php2rs_compatibility_tools::value::Value::from($value)),*])
    };
}
pub(crate) use vals;

/// `['a' => 1, ...]`.
pub fn assoc(entries: &[(&str, Value)]) -> PhpArray {
    let mut array = PhpArray::new();
    for (key, value) in entries {
        array.insert(*key, value.clone());
    }
    array
}

/// An array with these keys: `[1 => 'a', 'foo' => 'bar']`.
pub fn keyed(entries: Vec<(Key, Value)>) -> Value {
    Value::Array(entries.into_iter().collect())
}

/// A PHP list.
pub fn list(values: Vec<Value>) -> Value {
    Value::Array(PhpArray::list(values))
}

/// `assertSame($expected, $actual)`.
#[track_caller]
pub fn assert_same(expected: &Value, actual: &Value) {
    assert!(
        expected.identical(actual),
        "expected {expected:?}, got {actual:?}"
    );
}

/// `assertSame($expected, $command->getArguments())`.
#[track_caller]
pub fn assert_arguments(expected: &[Value], actual: &PhpArray) {
    assert_same(&list(expected.to_vec()), &Value::Array(actual.clone()));
}

/// `expectException($class); expectExceptionMessage($message)`: the
/// message is a part of the exception's message.
#[track_caller]
pub fn assert_throws<T: fmt::Debug>(
    result: Result<T, Exception>,
    class: ExceptionClass,
    message: &str,
) {
    let error = result.expect_err("an exception was expected");
    assert_eq!(class, error.class, "{error}");
    assert!(error.message.contains(message), "{error}");
}

/// `$a === $b` for objects.
pub fn is_same<A: ?Sized, B: ?Sized>(a: &Shared<A>, b: &Shared<B>) -> bool {
    Shared::as_ptr(a).cast::<()>() == Shared::as_ptr(b).cast()
}

/// How often something was called.
#[derive(Debug, Clone, Default)]
pub struct Counter(Shared<AtomicUsize>);

impl Counter {
    pub fn add(&self) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }

    pub fn count(&self) -> usize {
        self.0.load(Ordering::Relaxed)
    }
}

/// A callable that gives the value of an option, as upstream's mock objects
/// with `__invoke()` do.
pub fn callable(value: impl Into<OptionValue>) -> (OptionValue, Counter) {
    let (value, counter) = (value.into(), Counter::default());
    let calls = counter.clone();
    let callable = move |_: &Options| {
        calls.add();
        Ok(value.clone())
    };
    (OptionValue::Callable(Shared::new(callable)), counter)
}

/// The value of a reply (`$client->get(...)` and the others).
#[track_caller]
pub fn reply(response: Result<Response, Exception>) -> Value {
    response.expect("the command failed").to_value()
}

/// `@requiresRedisVersion >= $version`.
pub fn has_version(client: &Client, version: &[u32]) -> bool {
    let info = client.execute_raw(&vals!["INFO", "server"]).unwrap().0;
    let info = info.to_php_string().unwrap().to_string_lossy().into_owned();
    let found = info
        .lines()
        .find_map(|line| line.strip_prefix("redis_version:"))
        .expect("the version of the server");
    let found: Vec<u32> = found.split('.').map(|part| part.parse().unwrap()).collect();
    found.as_slice() >= version
}

/// The variable with the address of a server that a connected test needs.
///
/// Without it the test is skipped with a line on the standard error, which
/// the test runner shows for a test that passes too. With
/// `REDIS_REQUIRE_SERVERS=1` the test fails instead.
pub fn address(variable: &str) -> Option<String> {
    let address = env::var(variable).ok().filter(|value| !value.is_empty());
    if address.is_none() {
        let thread = thread::current();
        let test = thread.name().unwrap_or("a test");
        let skipped = format!("skipped: {variable} is not set: {test}");
        let is_required = env::var("REDIS_REQUIRE_SERVERS").is_ok_and(|value| value == "1");
        assert!(!is_required, "{skipped}");
        let mut stderr = io::stderr();
        writeln!(stderr, "{skipped}").unwrap();
    }
    address
}

static SERVER: Mutex<()> = Mutex::new(());

/// The lock that keeps the connected tests from running together: they
/// flush the same databases.
fn lock() -> MutexGuard<'static, ()> {
    loop {
        if let Ok(guard) = SERVER.lock() {
            return guard;
        }
        // A test failed; the next one flushes the database.
        SERVER.clear_poison();
    }
}

/// `getParameters($additional)`: the server of `REDIS_SERVER_HOST`, and the
/// lock that keeps the connected tests from running together (they flush
/// the same database); `None` without `REDIS_SERVER_HOST`.
pub fn node_parameters(
    additional: &[(&str, Value)],
) -> Option<(MutexGuard<'static, ()>, Parameters)> {
    let parameters = server_parameters(additional)?;
    Some((lock(), parameters))
}

/// The parameters of the server of `REDIS_SERVER_HOST`, without the lock.
pub fn server_parameters(additional: &[(&str, Value)]) -> Option<Parameters> {
    let host = address("REDIS_SERVER_HOST")?;
    let port = env::var("REDIS_SERVER_PORT").unwrap_or_else(|_| "6379".to_owned());
    let database = env::var("REDIS_SERVER_DBNUM").unwrap_or_else(|_| "15".to_owned());
    let mut parameters = assoc(&[
        ("scheme", Value::from("tcp")),
        ("host", Value::from(host)),
        ("port", Value::from(port)),
        ("database", Value::from(database)),
    ]);
    parameters.extend(additional.iter().cloned());
    Some(Parameters::new(&parameters))
}

/// `createClient($parameters, $options)` of a connected test: a client of
/// the server of `REDIS_SERVER_HOST`, connected, with its database
/// flushed; `None` without `REDIS_SERVER_HOST`.
pub fn client_with(
    parameters: &[(&str, Value)],
    options: &[(&str, Value)],
) -> Option<(MutexGuard<'static, ()>, Client)> {
    let (guard, parameters) = node_parameters(parameters)?;
    let client = connected(&parameters, options);
    reply(client.call("FLUSHDB", Vec::new()));
    Some((guard, client))
}

/// Another `createClient($parameters, $options)` in a test that has the
/// lock of [`client_with`] already.
pub fn another_client(parameters: &[(&str, Value)], options: &[(&str, Value)]) -> Client {
    let parameters = server_parameters(parameters).expect("the first client has a server");
    connected(&parameters, options)
}

fn connected(parameters: &Parameters, options: &[(&str, Value)]) -> Client {
    let parameters = Value::Array(parameters.to_array().clone());
    let options = Value::Array(assoc(options));
    let client = Client::new(&parameters, &options).expect("valid parameters");
    client.connect().expect("the Redis server answers");
    client
}

/// The client of a connected test; `None` without `REDIS_SERVER_HOST`.
pub fn client() -> Option<(MutexGuard<'static, ()>, Client)> {
    let (guard, parameters) = node_parameters(&[])?;
    let parameters = Value::Array(parameters.to_array().clone());
    let client = Client::new(&parameters, &Value::Null).expect("valid parameters");
    client.connect().expect("the Redis server answers");
    reply(client.call("FLUSHDB", Vec::new()));
    Some((guard, client))
}

/// A server that the connected tests were recorded with.
pub enum Server {
    /// `host:port`.
    One(String),
    /// The `host:port` of nodes of a redis-cluster.
    Cluster(Vec<String>),
}

impl Server {
    /// A client for each master of the cluster; none for another server.
    pub fn masters(&self) -> Vec<Client> {
        self.nodes(1)
    }

    /// As [`Self::masters`], with the replicas.
    pub fn masters_and_replicas(&self) -> Vec<Client> {
        self.nodes(usize::MAX)
    }

    /// A client for the first nodes, `count` at most, of each slot range.
    fn nodes(&self, count: usize) -> Vec<Client> {
        let Self::Cluster(nodes) = self else {
            return Vec::new();
        };
        let client = |address: String| Self::One(address).client(&PhpArray::new());
        let slots = client(nodes[0].clone()).execute_raw(&["CLUSTER".into(), "SLOTS".into()]);
        let (slots, _) = slots.expect("the command failed");
        // [first slot, last slot, [host, port, ...] of the master, ...]
        let ranges = array(&slots).values().map(array);
        let nodes = ranges.flat_map(|range| range.values().skip(2).take(count));
        let addresses: BTreeSet<String> = nodes
            .map(|node| {
                let part = |index| {
                    let part = array(node).get(&Key::Int(index));
                    let part = part.and_then(Value::to_php_string);
                    part.expect("host and port").to_string_lossy().into_owned()
                };
                format!("{}:{}", part(0), part(1))
            })
            .collect();
        addresses.into_iter().map(client).collect()
    }

    /// `createClient($parameters)` without its `FLUSHDB`: a connected
    /// client of the server, with these parameters besides its address.
    pub fn client(&self, parameters: &PhpArray) -> Client {
        self.client_with(parameters, &PhpArray::new())
    }

    /// `createClient($parameters, $options)`.
    pub fn client_with(&self, parameters: &PhpArray, options: &PhpArray) -> Client {
        let mut options = options.clone();
        let client = match self {
            Self::One(address) => {
                let (host, port) = address.rsplit_once(':').expect("host:port");
                let mut all = assoc(&[
                    ("host", Value::from(host)),
                    ("port", Value::from(port)),
                    ("database", Value::from(0)),
                ]);
                for (key, value) in parameters {
                    all.insert(key.clone(), value.clone());
                }
                Client::new(&Value::Array(all), &Value::Array(options))
            }
            Self::Cluster(nodes) => {
                let nodes = nodes
                    .iter()
                    .map(|address| Value::from(format!("tcp://{address}")));
                options.insert("cluster", "redis".into());
                options.insert("parameters", Value::Array(parameters.clone()));
                Client::new(&list(nodes.collect()), &Value::Array(options))
            }
        };
        let client = client.expect("valid parameters");
        client.connect().expect("the Redis server answers");
        client
    }
}

/// The server `name` of `tests/data/connected/`, and the lock of the
/// connected tests; `None` without its address: `REDIS_8_SERVER` and
/// `REDIS_6_SERVER` are `host:port`, `REDIS_CLUSTER_ENDPOINTS` the
/// addresses of some nodes with commas between them.
pub fn server(name: &str) -> Option<(MutexGuard<'static, ()>, Server)> {
    let server = match name {
        "redis_8" => Server::One(address("REDIS_8_SERVER")?),
        "redis_6" => Server::One(address("REDIS_6_SERVER")?),
        "cluster" => {
            let nodes = address("REDIS_CLUSTER_ENDPOINTS")?;
            Server::Cluster(nodes.split(',').map(str::to_owned).collect())
        }
        other => panic!("no server {other}"),
    };
    Some((lock(), server))
}

/// `getClient()` of a connected test on a redis-cluster, with its masters
/// flushed, and the cluster itself for other clients.
pub fn cluster_client(
    parameters: &[(&str, Value)],
) -> Option<(MutexGuard<'static, ()>, Client, Server)> {
    let (guard, server) = server("cluster")?;
    for master in server.masters() {
        reply(master.call("FLUSHDB", Vec::new()));
    }
    let client = server.client(&assoc(parameters));
    Some((guard, client, server))
}

/// `getClient()` of a connected test on the server `redis_8`.
pub fn redis_8() -> Option<(MutexGuard<'static, ()>, Client)> {
    redis_8_with(2)
}

/// As [`redis_8`]; with protocol 3 it is `getResp3Client()`.
pub fn redis_8_with(protocol: i64) -> Option<(MutexGuard<'static, ()>, Client)> {
    let (guard, server) = server("redis_8")?;
    let client = server.client(&assoc(&[("protocol", protocol.into())]));
    reply(client.call("FLUSHDB", Vec::new()));
    Some((guard, client))
}
