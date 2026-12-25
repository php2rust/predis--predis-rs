//! Port of Predis\Connection\Factory: the connection of a set of
//! parameters, by its scheme.
//!
//! Upstream: predis/predis src/Connection/Factory.php src/Connection/FactoryInterface.php

use std::any::Any;
use std::collections::BTreeMap;
use std::{fmt, sync};

use php2rs_compatibility_tools::value::{PhpArray, Value};

use crate::VERSION;
use crate::command::Command;
use crate::connection::{CompositeStreamConnection, NodeConnection, SharedNode, StreamConnection};
use crate::exception::{Exception, ExceptionClass};
use crate::parameters::{Parameters, union};

/// `Predis\Connection\FactoryInterface`.
pub trait FactoryInterface: Any + fmt::Debug + Send + Sync {
    /// `define($scheme, $initializer)`.
    fn define(&mut self, scheme: &str, initializer: Initializer);

    /// `undefine($scheme)`.
    fn undefine(&mut self, scheme: &str);

    /// `create($parameters)`: from a URI, an array, or `null` for the
    /// defaults.
    ///
    /// # Errors
    ///
    /// An `InvalidArgumentException` for an unknown scheme or a URI that is
    /// not one, or what an initializer throws.
    fn create(&self, parameters: &Value) -> Result<SharedNode, Exception>;

    /// `create($parameters)` with a `ParametersInterface`, which gets no
    /// defaults.
    ///
    /// # Errors
    ///
    /// As [`Self::create`].
    fn create_with(&self, parameters: Parameters) -> Result<SharedNode, Exception>;
}

/// A factory that the options and the aggregate connections share.
#[expect(
    clippy::disallowed_types,
    reason = "the options and the aggregates made from them use one factory, as PHP objects are shared"
)]
pub type SharedFactory = sync::Arc<dyn FactoryInterface>;

#[expect(
    clippy::disallowed_types,
    reason = "a copy of a factory has the same callables, as PHP closures are shared"
)]
type Callable =
    sync::Arc<dyn Fn(Parameters, &Factory) -> Result<SharedNode, Exception> + Send + Sync>;

/// How a scheme's connections are made.
#[derive(Clone)]
pub enum Initializer {
    /// `new $class($parameters)`; the factory adds the connect commands
    /// that the parameters ask for.
    Class(fn(Parameters) -> Result<SharedNode, Exception>),
    /// A callable, which is given the factory too and adds its connect
    /// commands itself.
    Callable(Callable),
}

impl Initializer {
    /// The initializer that a value of the option `connections` names: the
    /// class of a connection.
    ///
    /// # Errors
    ///
    /// An `InvalidArgumentException` for a value that is not the name of a
    /// connection class of Predis, or a `NotSupportedException` for a class
    /// that needs an extension of PHP.
    pub fn from_value(value: &Value) -> Result<Self, Exception> {
        let name = match value {
            Value::String(name) => name.to_string_lossy(),
            _ => "".into(),
        };
        match name.trim_start_matches('\\') {
            "Predis\\Connection\\StreamConnection" => Ok(Self::Class(stream)),
            "Predis\\Connection\\CompositeStreamConnection" => Ok(Self::Class(composite_stream)),
            class @ ("Predis\\Connection\\PhpiredisStreamConnection"
            | "Predis\\Connection\\PhpiredisSocketConnection"
            | "Predis\\Connection\\RelayConnection"
            | "Predis\\Connection\\WebdisConnection") => Err(Exception::new(
                ExceptionClass::NotSupported,
                format!("The class {class} needs an extension of PHP"),
            )),
            _ => Err(Exception::new(
                ExceptionClass::InvalidArgument,
                "A connection initializer must be a valid connection class or a callable object.",
            )),
        }
    }
}

impl fmt::Debug for Initializer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Class(_) => "Class",
            Self::Callable(_) => "Callable",
        })
    }
}

/// `Predis\Connection\Factory`.
///
/// The scheme `http` (`WebdisConnection`, which needs PHP's extension
/// phpiredis) is not ported: it is unknown.
#[derive(Debug, Clone)]
pub struct Factory {
    defaults: PhpArray,
    schemes: BTreeMap<String, Initializer>,
}

impl Default for Factory {
    fn default() -> Self {
        Self::new()
    }
}

fn stream(parameters: Parameters) -> Result<SharedNode, Exception> {
    Ok(StreamConnection::new(parameters)?)
}

fn composite_stream(parameters: Parameters) -> Result<SharedNode, Exception> {
    Ok(CompositeStreamConnection::new(parameters, None)?)
}

impl Factory {
    /// `new Factory()`.
    #[must_use]
    pub fn new() -> Self {
        let schemes = ["tcp", "unix", "tls", "redis", "rediss"];
        Self {
            defaults: PhpArray::new(),
            schemes: schemes
                .map(|scheme| (scheme.to_owned(), Initializer::Class(stream)))
                .into(),
        }
    }

    /// `setDefaultParameters($parameters)`: parameters of the connections
    /// that are made from a URI or an array without them.
    pub fn set_default_parameters(&mut self, parameters: PhpArray) {
        self.defaults = parameters;
    }

    /// `getDefaultParameters()`.
    pub const fn default_parameters(&self) -> &PhpArray {
        &self.defaults
    }

    fn make(&self, parameters: Parameters) -> Result<SharedNode, Exception> {
        let scheme = parameters.string("scheme").unwrap_or_default();
        match self.schemes.get(&scheme) {
            None => Err(Exception::new(
                ExceptionClass::InvalidArgument,
                format!("Unknown connection scheme: '{scheme}'."),
            )),
            Some(Initializer::Callable(callable)) => callable(parameters, self),
            Some(Initializer::Class(class)) => {
                let connection = class(parameters)?;
                Self::prepare_connection(&*connection);
                Ok(connection)
            }
        }
    }

    /// `prepareConnection($connection)`: adds the connect commands that the
    /// parameters ask for: `AUTH` with the password (and the user), `CLIENT
    /// SETINFO`, and `SELECT` of the database.
    pub fn prepare_connection(connection: &dyn NodeConnection) {
        let parameters = connection.parameters();
        let given = |name| parameters.string(name).filter(|value| !value.is_empty());
        if let Some(password) = given("password") {
            let arguments = given("username").into_iter().chain([password]);
            let arguments = arguments.map(Value::from).collect();
            connection.add_connect_command(Command::raw("AUTH", arguments));
        }
        if parameters.get("client_info").is_some_and(Value::is_truthy) {
            for (name, value) in [("LIB-NAME", "predis"), ("LIB-VER", VERSION)] {
                let arguments = ["SETINFO", name, value].map(Value::from).to_vec();
                connection.add_connect_command(Command::raw("CLIENT", arguments));
            }
        }
        if given("database").is_some()
            && let Some(database) = parameters.get("database")
        {
            connection.add_connect_command(Command::raw("SELECT", vec![database.clone()]));
        }
    }
}

impl FactoryInterface for Factory {
    fn define(&mut self, scheme: &str, initializer: Initializer) {
        self.schemes.insert(scheme.to_owned(), initializer);
    }

    fn undefine(&mut self, scheme: &str) {
        self.schemes.remove(scheme);
    }

    fn create(&self, parameters: &Value) -> Result<SharedNode, Exception> {
        let parameters = match parameters {
            Value::String(uri) => Parameters::parse(uri.as_bytes())?,
            Value::Array(parameters) => parameters.clone(),
            _ => PhpArray::new(),
        };
        self.make(Parameters::new(&union(&parameters, &self.defaults)))
    }

    fn create_with(&self, parameters: Parameters) -> Result<SharedNode, Exception> {
        self.make(parameters)
    }
}
