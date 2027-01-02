//! Port of Predis\Observability: metrics for OpenTelemetry.
//!
//! The interfaces of the package `open-telemetry/api` that it uses are
//! traits here ([`MeterProviderInterface`], [`MeterInterface`], ...), which
//! an application implements over the exporter that it has. There is no
//! global provider as `OpenTelemetry\API\Globals` has: without a provider
//! in the [`OTelConfig`], nothing is exported.
//!
//! The instance is one for the process, and each thread has its own
//! operation in progress, as each request of PHP has.
//!
//! Upstream: predis/predis src/Observability/MetricGroup.php src/Observability/OTelConfig.php src/Observability/ObservabilityInstance.php

mod collector;
mod config;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{self, RwLock};
use std::{fmt, result};

use php2rs_compatibility_tools::value::{PhpArray, Thrown};

pub use self::collector::{Cause, METER_NAME, MetricsCollector};
pub use self::config::{DEFAULT_BUCKETS, DEFAULT_BUCKETS_OPERATION_DURATION, MetricsConfig};
use crate::VERSION;
use crate::exception::Exception;
use crate::options::Options;

/// `Predis\Observability\MetricGroup`.
pub mod metric_group {
    /// `RESILIENCY`: the errors.
    pub const RESILIENCY: &str = "resiliency";
    /// `CONNECTION_BASIC`: the time to connect.
    pub const CONNECTION_BASIC: &str = "connection-basic";
    /// `COMMAND`: the time of operations.
    pub const COMMAND: &str = "command";
    /// `STREAMING`: the age of the entries of streams.
    pub const STREAMING: &str = "streaming";
    /// `PUBSUB`: the messages of channels.
    pub const PUBSUB: &str = "pubsub";
    /// `ALL`.
    pub const ALL: [&str; 5] = [RESILIENCY, CONNECTION_BASIC, COMMAND, STREAMING, PUBSUB];
}

/// What an instrument gives: an error of it never stops the operation that
/// it observes.
pub type Recorded = result::Result<(), Thrown>;

/// `OpenTelemetry\API\Metrics\HistogramInterface`.
pub trait HistogramInterface: fmt::Debug + Send + Sync {
    /// `record($amount, $attributes)`.
    ///
    /// # Errors
    ///
    /// Whatever the instrument fails with; it is ignored.
    fn record(&self, amount: f64, attributes: &PhpArray) -> Recorded;

    /// `isEnabled()`.
    fn is_enabled(&self) -> bool {
        true
    }
}

/// `OpenTelemetry\API\Metrics\CounterInterface`.
pub trait CounterInterface: fmt::Debug + Send + Sync {
    /// `add($amount, $attributes)`.
    ///
    /// # Errors
    ///
    /// Whatever the instrument fails with; it is ignored.
    fn add(&self, amount: i64, attributes: &PhpArray) -> Recorded;

    /// `isEnabled()`.
    fn is_enabled(&self) -> bool {
        true
    }
}

/// `OpenTelemetry\API\Metrics\MeterInterface`.
pub trait MeterInterface: fmt::Debug + Send + Sync {
    /// `createHistogram($name, $unit, $description, $advisory)`.
    fn create_histogram(
        &self,
        name: &str,
        unit: &str,
        description: &str,
        advisory: &PhpArray,
    ) -> Box<dyn HistogramInterface>;

    /// `createCounter($name, $unit, $description)`.
    fn create_counter(
        &self,
        name: &str,
        unit: &str,
        description: &str,
    ) -> Box<dyn CounterInterface>;
}

/// `OpenTelemetry\API\Metrics\MeterProviderInterface`.
pub trait MeterProviderInterface: fmt::Debug + Send + Sync {
    /// `getMeter($name, $version)`.
    fn meter(&self, name: &str, version: &str) -> Box<dyn MeterInterface>;

    /// `forceFlush()`, which only the providers of the SDK have; `None` for
    /// the others.
    fn force_flush(&self) -> Option<bool> {
        None
    }
}

#[expect(
    clippy::disallowed_types,
    reason = "the instance and the configuration have the same objects, as PHP objects are shared"
)]
type Shared<T> = sync::Arc<T>;

/// A provider, shared by the configuration and the instance.
pub type SharedMeterProvider = Shared<dyn MeterProviderInterface>;

/// A configuration, shared by the options that have it.
pub type SharedOTelConfig = Shared<OTelConfig>;

/// `Predis\Observability\OTelConfig`.
#[derive(Debug, Clone, Default)]
pub struct OTelConfig {
    metrics: MetricsConfig,
    meter_provider: Option<SharedMeterProvider>,
}

impl OTelConfig {
    /// `new OTelConfig($metrics, $meterProvider)`.
    pub fn new(
        metrics: Option<MetricsConfig>,
        meter_provider: Option<SharedMeterProvider>,
    ) -> Self {
        Self {
            metrics: metrics.unwrap_or_default(),
            meter_provider,
        }
    }

    /// `getMetrics()`.
    pub const fn metrics(&self) -> &MetricsConfig {
        &self.metrics
    }

    /// `getMeterProvider()`.
    pub const fn meter_provider(&self) -> Option<&SharedMeterProvider> {
        self.meter_provider.as_ref()
    }
}

/// What [`init`] made.
struct Active {
    meter_provider: Option<SharedMeterProvider>,
    collector: Shared<MetricsCollector>,
}

static ACTIVE: RwLock<Option<Active>> = RwLock::new(None);
/// Whether there is an [`Active`], so that an operation without metrics has
/// no lock to take.
static IS_ENABLED: AtomicBool = AtomicBool::new(false);

fn replace(active: Option<Active>) -> Option<Active> {
    IS_ENABLED.store(active.is_some(), Ordering::Release);
    loop {
        if let Ok(mut place) = ACTIVE.write() {
            return std::mem::replace(&mut *place, active);
        }
        ACTIVE.clear_poison();
    }
}

fn with_active<T>(f: impl FnOnce(&Active) -> T) -> Option<T> {
    if !IS_ENABLED.load(Ordering::Acquire) {
        return None;
    }
    ACTIVE.read().ok()?.as_ref().map(f)
}

/// `ObservabilityInstance::getInstance()->init($config)`: starts the
/// metrics for all clients, or ends them when they are not enabled in the
/// configuration.
pub fn init(config: &OTelConfig) {
    let metrics = config.metrics();
    let active = metrics.is_enabled().then(|| {
        let meter_provider = config.meter_provider().cloned();
        let meter = meter_provider.as_ref().map_or_else(
            || Box::new(Nothing) as Box<dyn MeterInterface>,
            |provider| provider.meter(METER_NAME, VERSION),
        );
        Active {
            meter_provider,
            collector: Shared::new(MetricsCollector::new(&*meter, metrics.clone())),
        }
    });
    drop(replace(active));
}

/// `ObservabilityInstance::getInstance()->isEnabled()`.
pub fn is_enabled() -> bool {
    IS_ENABLED.load(Ordering::Acquire)
}

/// `ObservabilityInstance::getInstance()->getCollector()`.
pub fn collector() -> Option<Shared<MetricsCollector>> {
    with_active(|active| Shared::clone(&active.collector))
}

fn flush(provider: Option<&SharedMeterProvider>) -> bool {
    let flushed = provider.and_then(|provider| provider.force_flush());
    flushed.unwrap_or(false)
}

/// Runs `operation` with the attributes of a client with these options in
/// its metrics, and with the collector, if there is one.
pub(crate) fn as_client<T>(
    options: &Options,
    operation: impl FnOnce(Option<&MetricsCollector>) -> Result<T, Exception>,
) -> Result<T, Exception> {
    let Some(collector) = collector() else {
        return operation(None);
    };
    let outer = collector.set_client_attributes(options.metric_attributes()?);
    let result = operation(Some(&collector));
    collector.set_client_attributes(outer);
    result
}

/// `ObservabilityInstance::getInstance()->forceFlush()`.
pub fn force_flush() -> bool {
    let provider = with_active(|active| active.meter_provider.clone());
    flush(provider.flatten().as_ref())
}

/// `ObservabilityInstance::getInstance()->shutdown()`: ends the metrics;
/// whether the provider has sent what it had.
pub fn shutdown() -> bool {
    let active = replace(None);
    flush(active.and_then(|active| active.meter_provider).as_ref())
}

/// The instruments without a provider.
#[derive(Debug, Clone, Copy)]
struct Nothing;

impl MeterInterface for Nothing {
    fn create_histogram(
        &self,
        _name: &str,
        _unit: &str,
        _description: &str,
        _advisory: &PhpArray,
    ) -> Box<dyn HistogramInterface> {
        Box::new(Self)
    }

    fn create_counter(
        &self,
        _name: &str,
        _unit: &str,
        _description: &str,
    ) -> Box<dyn CounterInterface> {
        Box::new(Self)
    }
}

impl HistogramInterface for Nothing {
    fn record(&self, _amount: f64, _attributes: &PhpArray) -> Recorded {
        Ok(())
    }

    fn is_enabled(&self) -> bool {
        false
    }
}

impl CounterInterface for Nothing {
    fn add(&self, _amount: i64, _attributes: &PhpArray) -> Recorded {
        Ok(())
    }

    fn is_enabled(&self) -> bool {
        false
    }
}
