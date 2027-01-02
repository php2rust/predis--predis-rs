//! Port of the options that make an aggregate connection of a list of
//! servers.
//!
//! Upstream: predis/predis src/Configuration/Option/Aggregate.php src/Configuration/Option/Cluster.php src/Configuration/Option/Replication.php

use std::{fmt, sync};

use php2rs_compatibility_tools::value::{PhpArray, Value, ops};

use super::{Shared, invalid};
use crate::cluster::{PredisStrategy, RedisStrategy};
use crate::connection::cluster::{PredisCluster, RedisCluster};
use crate::connection::replication::{MasterSlaveReplication, SentinelReplication};
use crate::connection::{AggregateConnection, Node, SharedConnection};
use crate::exception::Exception;
use crate::options::{OptionValue, Options};
use crate::parameters::{Parameters, string_of};
use crate::replication::ReplicationStrategy;

/// `new Parameters($options->parameters ?? [])`.
fn default_parameters(options: &Options) -> Result<Parameters, Exception> {
    let parameters = match options.get("parameters")? {
        OptionValue::Value(Value::Array(parameters)) => parameters.clone(),
        _ => PhpArray::new(),
    };
    Ok(Parameters::new(&parameters))
}

/// `$options->readTimeout`.
fn read_timeout(options: &Options) -> Result<Option<u64>, Exception> {
    Ok(match options.get("readTimeout")? {
        OptionValue::Value(value) if !value.is_null() => {
            Some(u64::try_from(ops::to_int(value)).unwrap_or(0))
        }
        _ => None,
    })
}

/// The option that makes the connection.
#[expect(
    clippy::enum_variant_names,
    reason = "named as Predis' classes Aggregate, Cluster and Replication"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aggregate {
    /// `Predis\Configuration\Option\Aggregate`: a callable of the user.
    Aggregate,
    /// `Predis\Configuration\Option\Cluster`: `predis`, `redis`,
    /// `redis-cluster` or a callable.
    Cluster,
    /// `Predis\Configuration\Option\Replication`: `predis`, `sentinel`,
    /// `redis-sentinel` or a callable.
    Replication,
}

/// A callable that makes an aggregate connection: it is given the servers,
/// which it may change, the options and the option that it is the value of.
#[expect(
    clippy::disallowed_types,
    reason = "a copy of the options has the same callables, as PHP closures are shared"
)]
pub type SharedAggregateCallable = sync::Arc<
    dyn Fn(&mut Vec<Node>, &Options, Aggregate) -> Result<SharedConnection, Exception>
        + Send
        + Sync,
>;

/// `getConnectionInitializer($options, $callable)`: the callable, whose
/// result is checked and gets the servers.
#[derive(Clone)]
pub struct AggregateInitializer {
    option: Aggregate,
    callable: SharedAggregateCallable,
}

impl fmt::Debug for AggregateInitializer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.option.fmt(f)
    }
}

impl Aggregate {
    pub(super) fn named(name: &str) -> Option<Self> {
        let all = [Self::Aggregate, Self::Cluster, Self::Replication];
        all.into_iter().find(|option| option.name() == name)
    }

    /// The name of the option.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Aggregate => "aggregate",
            Self::Cluster => "cluster",
            Self::Replication => "replication",
        }
    }

    const fn class(self) -> &'static str {
        match self {
            Self::Aggregate => "Predis\\Configuration\\Option\\Aggregate",
            Self::Cluster => "Predis\\Configuration\\Option\\Cluster",
            Self::Replication => "Predis\\Configuration\\Option\\Replication",
        }
    }

    fn initializer(
        self,
        callable: impl Fn(&mut Vec<Node>, &Options, Self) -> Result<SharedConnection, Exception>
        + Send
        + Sync
        + 'static,
    ) -> AggregateInitializer {
        AggregateInitializer {
            option: self,
            callable: Shared::new(callable),
        }
    }

    /// `getDefault($options)`.
    pub(super) fn default_initializer(self) -> Option<AggregateInitializer> {
        match self {
            Self::Aggregate => None,
            Self::Cluster => Some(self.initializer(|_, options, _| {
                let strategy = PredisStrategy::default();
                let cluster = PredisCluster::new(default_parameters(options)?, strategy);
                Ok(Shared::new(cluster))
            })),
            Self::Replication => Some(self.initializer(|_, options, _| {
                let connection = MasterSlaveReplication::default();
                let OptionValue::Value(autodiscovery) = options.get("autodiscovery")? else {
                    return Ok(Shared::new(connection));
                };
                if autodiscovery.is_truthy() {
                    connection.set_connection_factory(options.connections()?.clone());
                    connection.set_auto_discovery(true)?;
                }
                Ok(Shared::new(connection))
            })),
        }
    }

    /// `getConnectionInitializerByString($options, $description)`.
    fn initializer_by_name(self, name: &str) -> Result<AggregateInitializer, Exception> {
        let expected = match (self, name) {
            (Self::Cluster | Self::Replication, "predis") => {
                return self
                    .default_initializer()
                    .ok_or_else(|| self.not_callable());
            }
            (Self::Cluster, "redis" | "redis-cluster") => {
                return Ok(self.initializer(|_, options, _| {
                    let connections = options.connections()?.clone();
                    let strategy = RedisStrategy::with_hash_generator(options.crc16()?.clone());
                    let cluster = RedisCluster::new(
                        connections,
                        default_parameters(options)?,
                        Some(Box::new(strategy)),
                        read_timeout(options)?,
                    );
                    Ok(Shared::new(cluster))
                }));
            }
            (Self::Replication, "sentinel" | "redis-sentinel") => {
                return Ok(self.initializer(|nodes, options, _| {
                    let service = match options.get("service")? {
                        OptionValue::Value(service) => string_of(service),
                        _ => String::new(),
                    };
                    let connections = options.connections()?.clone();
                    Ok(Shared::new(SentinelReplication::new(
                        service,
                        nodes.clone(),
                        connections,
                        ReplicationStrategy::new(),
                    )))
                }));
            }
            (Self::Cluster, _) => "`predis`, `redis` or `redis-cluster`",
            (Self::Replication, _) => "`predis`, `sentinel` or `redis-sentinel`",
            (Self::Aggregate, _) => return Err(self.not_callable()),
        };
        Err(invalid(format!(
            "{} expects either {expected} as valid string values, `{name}` given",
            self.class()
        )))
    }

    /// The exception of a value of `aggregate` that is not a callable.
    fn not_callable(self) -> Exception {
        invalid(format!(
            "{} expects a callable object acting as an aggregate connection initializer",
            self.class()
        ))
    }

    /// `filter($options, $value)`.
    pub(super) fn filter(self, value: OptionValue) -> Result<AggregateInitializer, Exception> {
        match value {
            OptionValue::AggregateCallable(callable) => Ok(AggregateInitializer {
                option: self,
                callable,
            }),
            OptionValue::AggregateInitializer(initializer) => Ok(initializer),
            OptionValue::Value(Value::String(name)) => {
                self.initializer_by_name(&name.to_string_lossy())
            }
            _ if self == Self::Aggregate => Err(self.not_callable()),
            value => Err(invalid(format!(
                "{} expects either a string or a callable value, {} given",
                self.class(),
                value.type_name()
            ))),
        }
    }

    /// `aggregate($options, $connection, $nodes)`: adds the servers. A
    /// replication through Sentinel has them as its Sentinels already.
    ///
    /// # Errors
    ///
    /// As [`FactoryInterface::create`](crate::connection::FactoryInterface::create).
    pub fn aggregate(
        self,
        options: &Options,
        connection: &dyn AggregateConnection,
        nodes: Vec<Node>,
    ) -> Result<(), Exception> {
        if self == Self::Replication && connection.as_sentinel().is_some() {
            return Ok(());
        }
        let connections = options.connections()?;
        for node in nodes {
            connection.add(node.connection(&**connections)?);
        }
        Ok(())
    }
}

impl AggregateInitializer {
    /// `$initializer($parameters, $autoaggregate)`: the connection, with
    /// the servers when `is_automatic` is set.
    ///
    /// # Errors
    ///
    /// What the callable throws, an `InvalidArgumentException` when its
    /// connection is not an aggregate, or as [`Aggregate::aggregate`].
    pub fn create(
        &self,
        options: &Options,
        mut nodes: Vec<Node>,
        is_automatic: bool,
    ) -> Result<SharedConnection, Exception> {
        let connection = (self.callable)(&mut nodes, options, self.option)?;
        let Some(aggregate) = connection.as_aggregate() else {
            return Err(invalid(format!(
                "{} expects the supplied callable to return an instance of Predis\\Connection\\AggregateConnectionInterface, but {} was returned",
                self.option.class(),
                connection.class()
            )));
        };
        if !nodes.is_empty() && is_automatic {
            self.option.aggregate(options, aggregate, nodes)?;
        }
        Ok(connection)
    }
}
