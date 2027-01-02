//! What the tests of the metrics share: upstream's mocks of the interfaces
//! of OpenTelemetry, which keep what they are given.
//!
//! The metrics are one for the process, so each of these tests holds a
//! lock, and keeps only what its own thread recorded: the tests that run at
//! the same time have operations too.
//!
//! Upstream: none

use std::iter;
use std::sync::{Mutex, MutexGuard};
use std::thread::{self, ThreadId};

use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value};
use php2rs_predis_predis::connection::cluster::RedisCluster;
use php2rs_predis_predis::connection::{
    AggregateConnection as _, FactoryInterface, Initializer, NodeConnection as _, SharedNode,
    StreamConnection,
};
use php2rs_predis_predis::observability::{
    self, CounterInterface, HistogramInterface, MeterInterface, MeterProviderInterface,
    MetricsConfig, OTelConfig, Recorded,
};
use php2rs_predis_predis::options::OptionValue;
use php2rs_predis_predis::{
    Client, Error, Exception, ExceptionClass, Options, Parameters, Response, SharedConnection,
    Status,
};

use crate::fake_connection::FakeNode;
use crate::mock_connection::Shared;
use crate::mock_stream::{MockStream, MockStreamFactory};
use crate::recording::member;
use crate::support::assoc;

/// An instrument that a meter made.
#[derive(Debug, Clone, PartialEq)]
pub struct Made {
    /// Its name.
    pub name: String,
    /// Its unit.
    pub unit: String,
    /// `['ExplicitBucketBoundaries' => ...]` of a histogram.
    pub advisory: Option<PhpArray>,
}

/// How the instruments of a test are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Instruments {
    /// They keep what they get.
    #[default]
    Recording,
    /// Their `isEnabled()` is `false`.
    Disabled,
    /// `record()` and `add()` throw.
    Failing,
}

#[derive(Debug, Default)]
struct Kept {
    made: Vec<Made>,
    recorded: Vec<(String, f64, PhpArray)>,
    flushes: usize,
}

/// `createMock(MeterInterface::class)`, and its provider.
#[derive(Debug, Clone)]
pub struct Meter {
    kept: Shared<Mutex<Kept>>,
    instruments: Instruments,
    thread: ThreadId,
}

impl Meter {
    /// A meter with these instruments.
    pub fn new(instruments: Instruments) -> Self {
        Self {
            kept: Shared::default(),
            instruments,
            thread: thread::current().id(),
        }
    }

    /// The instruments that the meter made.
    pub fn made(&self) -> Vec<Made> {
        self.kept.lock().unwrap().made.clone()
    }

    /// How many times `forceFlush()` was called.
    pub fn flushes(&self) -> usize {
        self.kept.lock().unwrap().flushes
    }

    /// What the instrument `name` recorded, with its amounts.
    pub fn amounts(&self, name: &str) -> Vec<(f64, PhpArray)> {
        let recorded = self.kept.lock().unwrap().recorded.clone();
        let of_name = recorded.iter().filter(|(of, ..)| of == name);
        of_name
            .map(|(_, amount, attributes)| (*amount, attributes.clone()))
            .collect()
    }

    fn instrument(&self, name: &str) -> Instrument {
        Instrument {
            name: name.to_owned(),
            meter: self.clone(),
        }
    }
}

#[derive(Debug)]
struct Instrument {
    name: String,
    meter: Meter,
}

impl Instrument {
    fn keep(&self, amount: f64, attributes: &PhpArray) -> Recorded {
        if thread::current().id() == self.meter.thread {
            let recorded = (self.name.clone(), amount, attributes.clone());
            self.meter.kept.lock().unwrap().recorded.push(recorded);
        }
        if self.meter.instruments == Instruments::Failing {
            return Err(Thrown::new("RuntimeException", "exporter failure", 0));
        }
        Ok(())
    }
}

impl HistogramInterface for Instrument {
    fn record(&self, amount: f64, attributes: &PhpArray) -> Recorded {
        self.keep(amount, attributes)
    }

    fn is_enabled(&self) -> bool {
        self.meter.instruments != Instruments::Disabled
    }
}

impl CounterInterface for Instrument {
    fn add(&self, amount: i64, attributes: &PhpArray) -> Recorded {
        assert_eq!(1, amount);
        self.keep(1.0, attributes)
    }

    fn is_enabled(&self) -> bool {
        self.meter.instruments != Instruments::Disabled
    }
}

impl MeterInterface for Meter {
    fn create_histogram(
        &self,
        name: &str,
        unit: &str,
        description: &str,
        advisory: &PhpArray,
    ) -> Box<dyn HistogramInterface> {
        assert_ne!(description, "");
        self.kept.lock().unwrap().made.push(Made {
            name: name.to_owned(),
            unit: unit.to_owned(),
            advisory: Some(advisory.clone()),
        });
        Box::new(self.instrument(name))
    }

    fn create_counter(
        &self,
        name: &str,
        unit: &str,
        description: &str,
    ) -> Box<dyn CounterInterface> {
        assert_ne!(description, "");
        self.kept.lock().unwrap().made.push(Made {
            name: name.to_owned(),
            unit: unit.to_owned(),
            advisory: None,
        });
        Box::new(self.instrument(name))
    }
}

impl MeterProviderInterface for Meter {
    fn meter(&self, name: &str, version: &str) -> Box<dyn MeterInterface> {
        assert_eq!("predis", name);
        assert_eq!(php2rs_predis_predis::VERSION, version);
        Box::new(self.clone())
    }

    fn force_flush(&self) -> Option<bool> {
        self.kept.lock().unwrap().flushes += 1;
        Some(true)
    }
}

static LOCK: Mutex<()> = Mutex::new(());

/// The metrics of a test, which end with it, as in `tearDown()`.
#[derive(Debug)]
pub struct Metrics {
    meter: Meter,
    _guard: MutexGuard<'static, ()>,
}

impl Metrics {
    /// The lock of these tests, without metrics.
    pub fn disabled() -> Self {
        // a test that failed has ended its metrics
        let guard = loop {
            if let Ok(guard) = LOCK.lock() {
                break guard;
            }
            LOCK.clear_poison();
        };
        Self {
            meter: Meter::new(Instruments::Recording),
            _guard: guard,
        }
    }

    /// The metrics of these groups, and the other options of
    /// [`MetricsConfig`].
    pub fn enable(groups: &[&str], options: &[(&str, Value)]) -> Self {
        Self::enable_with(Instruments::Recording, groups, options)
    }

    /// [`Self::enable`] with other instruments.
    pub fn enable_with(
        instruments: Instruments,
        groups: &[&str],
        options: &[(&str, Value)],
    ) -> Self {
        let mut metrics = Self::disabled();
        metrics.meter = Meter::new(instruments);
        let mut all = assoc(&[
            ("enabled", true.into()),
            ("enabled_metric_groups", names(groups)),
        ]);
        for (name, value) in options {
            all.insert(*name, value.clone());
        }
        let config = MetricsConfig::new(&all).unwrap();
        let provider = Shared::new(metrics.meter.clone());
        observability::init(&OTelConfig::new(Some(config), Some(provider)));
        metrics
    }

    /// The attributes of what the instrument `name` recorded.
    pub fn recorded(&self, name: &str) -> Vec<PhpArray> {
        let amounts = self.meter.amounts(name).into_iter();
        amounts.map(|(_, attributes)| attributes).collect()
    }

    /// As [`Self::recorded`], with the amounts.
    pub fn amounts(&self, name: &str) -> Vec<(f64, PhpArray)> {
        self.meter.amounts(name)
    }
}

impl Drop for Metrics {
    fn drop(&mut self) {
        observability::init(&OTelConfig::default());
    }
}

/// A list of texts.
pub fn names(names: &[&str]) -> Value {
    Value::Array(PhpArray::list(names.iter().map(|name| Value::from(*name))))
}

/// `$attributes[$name] ?? null`.
pub fn attribute(attributes: &PhpArray, name: &str) -> Value {
    member(attributes, name).cloned().unwrap_or_default()
}

/// `array_column($recorded, $name)`.
pub fn column(recorded: &[PhpArray], name: &str) -> Vec<Value> {
    recorded
        .iter()
        .map(|attributes| attribute(attributes, name))
        .collect()
}

/// `assertEquals($expected, $attributes)` for arrays with texts as keys.
#[track_caller]
pub fn assert_attributes(expected: &[(&str, Value)], attributes: &PhpArray) {
    for (name, value) in expected {
        assert_eq!(
            *value,
            attribute(attributes, name),
            "{name}: {attributes:?}"
        );
    }
    assert_eq!(expected.len(), attributes.len(), "{attributes:?}");
}

/// `'predis:' . Client::VERSION`.
pub fn library() -> Value {
    format!("predis:{}", php2rs_predis_predis::VERSION).into()
}

/// `$this->getMockConnection($parameters)`, for a URI or an array.
pub fn node(parameters: impl Into<Value>) -> Shared<FakeNode> {
    FakeNode::with_parameters(Parameters::create(&parameters.into()).unwrap())
}

/// A connection with the parameter `retry`, without a time between two.
pub fn retrying_node(retries: i64) -> Shared<FakeNode> {
    use php2rs_predis_predis::retry::{NoBackoff, Retry};
    let retry = Value::new_object(Retry::new(NoBackoff, retries));
    node(assoc(&[("retry", retry)]))
}

/// A client of the connection, without options.
pub fn client_of(node: &FakeNode) -> Client {
    Client::from_connection(node.connection(), Options::default())
}

/// `['exceptions' => false]`.
pub fn without_exceptions(node: &FakeNode) -> Client {
    let options = Options::default().with("exceptions", false);
    Client::from_connection(node.connection(), options)
}

/// A client whose commands all get this reply.
pub fn client_returning(reply: impl Into<Value>) -> Client {
    let node = node("tcp://127.0.0.1:6379");
    let reply = reply.into();
    node.on_execute(move |_| Ok(Response::Value(reply.clone())));
    client_of(&node)
}

/// The options of a client with these attributes.
pub fn with_attributes(attributes: &[(&str, Value)]) -> Options {
    let metrics = assoc(&[("custom_attributes", assoc(attributes).into())]);
    let metrics = MetricsConfig::new(&metrics).unwrap();
    let config = OTelConfig::new(Some(metrics), None);
    Options::default().with("otel_config", OptionValue::OTelConfig(Shared::new(config)))
}

/// A command's reply in a transaction whose `EXEC` gives `exec`.
pub fn in_transaction(id: &str, exec: Vec<Value>) -> Response {
    match id {
        "MULTI" => Response::Status(Status::new("OK")),
        "EXEC" => Response::Value(Value::Array(PhpArray::list(exec))),
        _ => Response::Status(Status::new("QUEUED")),
    }
}

/// A connection that transactions of one `SET` run on.
pub fn transactional_node() -> Shared<FakeNode> {
    let node = node("tcp://127.0.0.1:6379");
    node.set_connected();
    node.on_execute(|command| Ok(in_transaction(command.id(), vec!["OK".into()])));
    node
}

/// `new ConnectionException($connection, 'boom')`.
pub fn boom(node: &FakeNode) -> Exception {
    Exception::communication(ExceptionClass::Connection, node, "boom", 0)
}

/// The instruments of a [`MetricsConfig`] with these options.
pub fn instruments_of(options: &[(&str, Value)]) -> Vec<Made> {
    let meter = Meter::new(Instruments::Recording);
    let config = MetricsConfig::new(&assoc(options)).unwrap();
    observability::MetricsCollector::new(&meter, config);
    meter.made()
}

/// A histogram in seconds with these limits.
pub fn histogram(name: &str, limits: Vec<Value>) -> Made {
    let limits = Value::Array(PhpArray::list(limits));
    Made {
        name: name.to_owned(),
        unit: "s".to_owned(),
        advisory: Some(assoc(&[("ExplicitBucketBoundaries", limits)])),
    }
}

/// A counter.
pub fn counter(name: &str, unit: &str) -> Made {
    Made {
        name: name.to_owned(),
        unit: unit.to_owned(),
        advisory: None,
    }
}

/// `new RedisCluster(...)` of these nodes, without `CLUSTER SLOTS`.
pub fn cluster_of(nodes: &[&FakeNode]) -> SharedConnection {
    let factory = Shared::new(NoFactory::default());
    let cluster = RedisCluster::new(factory, Parameters::default(), None, None);
    cluster.use_cluster_slots(false);
    for node in nodes {
        cluster.add(node.shared().unwrap());
    }
    Shared::new(cluster)
}

/// `createMock(FactoryInterface::class)`.
#[derive(Debug, Default)]
pub struct NoFactory(Option<SharedNode>);

impl NoFactory {
    /// A factory that gives this node each time.
    pub fn giving(node: &FakeNode) -> Self {
        Self(node.shared())
    }

    /// As [`Self::giving`], for any connection.
    pub fn making(node: &SharedNode) -> Self {
        Self(Some(SharedNode::clone(node)))
    }

    fn made(&self) -> SharedNode {
        self.0.clone().expect("the cluster has its nodes")
    }
}

impl FactoryInterface for NoFactory {
    fn define(&mut self, _scheme: &str, _initializer: Initializer) {
        unreachable!("the tests define no scheme")
    }

    fn undefine(&mut self, _scheme: &str) {
        unreachable!("the tests define no scheme")
    }

    fn create(&self, _parameters: &Value) -> Result<SharedNode, Exception> {
        Ok(self.made())
    }

    fn create_with(&self, _parameters: Parameters) -> Result<SharedNode, Exception> {
        Ok(self.made())
    }
}

/// An error that the server sends.
pub fn error(message: &str) -> Response {
    Response::Error(Error::new(message))
}

/// `new StreamConnection($parameters, $factory)`, whose streams are mocks.
pub fn stream_connection(uri: &str, streams: usize) -> SharedNode {
    let streams: Vec<_> = iter::repeat_with(|| Shared::new(MockStream::default()))
        .take(streams)
        .collect();
    let streams: Vec<_> = streams.iter().collect();
    let parameters = Parameters::create(&uri.into()).unwrap();
    StreamConnection::with_factory(parameters, Some(MockStreamFactory::of(&streams))).unwrap()
}
