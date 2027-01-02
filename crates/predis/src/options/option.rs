//! Port of Predis\Configuration\Option: what each option accepts, and its
//! default.
//!
//! Upstream: predis/predis src/Configuration/OptionInterface.php src/Configuration/Option/CRC16.php src/Configuration/Option/Commands.php src/Configuration/Option/Connections.php src/Configuration/Option/Exceptions.php src/Configuration/Option/Himport.php src/Configuration/Option/OTelConfig.php src/Configuration/Option/Prefix.php src/Configuration/Option/UpstreamDriver.php

mod aggregate;

use std::sync;

use php2rs_compatibility_tools::value::filter::{FILTER_VALIDATE_BOOLEAN, filter_var};
use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Value, ops};

pub use self::aggregate::{Aggregate, AggregateInitializer, SharedAggregateCallable};
use super::{OptionValue, Options};
use crate::cluster::Crc16;
use crate::command::Definition;
use crate::command::factory::{RawFactory, RedisFactory};
use crate::connection::{Factory, FactoryInterface as _, Initializer};
use crate::exception::{Exception, ExceptionClass};
use crate::himport::{FieldsetRegistry, HimportOptions};
use crate::parameters::string_of;
use crate::processor::KeyPrefixProcessor;

#[expect(
    clippy::disallowed_types,
    reason = "the objects of the options are shared with the clients, as PHP objects are"
)]
type Shared<T> = sync::Arc<T>;

/// `Options::$handlers`: the options that Predis knows.
pub(super) const NAMES: [&str; 11] = [
    "aggregate",
    "cluster",
    "replication",
    "connections",
    "commands",
    "exceptions",
    "prefix",
    "crc16",
    "upstream_driver",
    "himport",
    "otel_config",
];

fn invalid(message: impl Into<String>) -> Exception {
    Exception::new(ExceptionClass::InvalidArgument, message)
}

/// `$handler->filter($options, $value)`; an option that Predis does not
/// know keeps its value, or takes what its callable gives.
pub(super) fn filter(
    name: &str,
    options: &Options,
    value: OptionValue,
) -> Result<OptionValue, Exception> {
    if let Some(option) = Aggregate::named(name) {
        let initializer = option.filter(value)?;
        return Ok(OptionValue::AggregateInitializer(initializer));
    }
    if name == "exceptions" {
        return Ok(exceptions(&value).into());
    }
    let value = match value {
        OptionValue::Callable(callable) => callable(options)?,
        value => value,
    };
    match name {
        "connections" => connections(options, value),
        "commands" => commands(options, value),
        "prefix" => prefix(value),
        "crc16" => crc16(value),
        "upstream_driver" => upstream_driver(&value),
        "himport" => himport(value),
        "otel_config" => match value {
            OptionValue::OTelConfig(_) | OptionValue::Value(Value::Null) => Ok(value),
            _ => Err(invalid(
                "Invalid value for the otel_config option: expected a Predis\\Observability\\OTelConfig instance.",
            )),
        },
        _ => Ok(value),
    }
}

/// `$handler->getDefault($options)`.
pub(super) fn default_of(name: &str, options: &Options) -> Result<OptionValue, Exception> {
    Ok(match name {
        "cluster" | "replication" => Aggregate::named(name)
            .and_then(Aggregate::default_initializer)
            .map_or(super::NULL, OptionValue::AggregateInitializer),
        "connections" => OptionValue::Connections(Shared::new(default_connections(options)?)),
        "commands" => OptionValue::Commands(Shared::new(default_commands(options)?)),
        "exceptions" => true.into(),
        "crc16" => OptionValue::HashGenerator(Shared::new(Crc16)),
        "upstream_driver" => "".into(),
        "himport" => {
            let options = HimportOptions::new(FieldsetRegistry::new(), true);
            OptionValue::Himport(Shared::new(options))
        }
        _ => super::NULL,
    })
}

/// `Exceptions::filter()`.
fn exceptions(value: &OptionValue) -> bool {
    let OptionValue::Value(value) = value else {
        return false;
    };
    let is_on = filter_var(value, FILTER_VALIDATE_BOOLEAN, &Value::Int(0));
    matches!(is_on, Ok(Value::Bool(true)))
}

/// `Prefix::filter()`.
fn prefix(value: OptionValue) -> Result<OptionValue, Exception> {
    let prefix = match value {
        OptionValue::Value(value) => ops::to_string(&value)?,
        _ => return Ok(value),
    };
    let processor = KeyPrefixProcessor::new(prefix.as_bytes().to_vec());
    Ok(OptionValue::Processor(Shared::new(processor)))
}

/// `CRC16::filter()`.
fn crc16(value: OptionValue) -> Result<OptionValue, Exception> {
    match value {
        OptionValue::HashGenerator(_) => Ok(value),
        OptionValue::Value(Value::String(name)) => match name.as_bytes() {
            b"predis" => Ok(OptionValue::HashGenerator(Shared::new(Crc16))),
            _ => Err(invalid(
                "String value for the crc16 option must be either `predis`",
            )),
        },
        _ => Err(invalid(
            "Predis\\Configuration\\Option\\CRC16 expects a valid hash generator",
        )),
    }
}

/// `UpstreamDriver::filter()`: the names of the drivers over this one.
fn upstream_driver(value: &OptionValue) -> Result<OptionValue, Exception> {
    let names = match value {
        OptionValue::Value(value @ Value::String(_)) => value.clone(),
        OptionValue::Value(Value::Array(names)) => {
            let names = names.values().map(ops::to_string);
            let names = names.collect::<Result<Vec<_>, _>>()?;
            let names: Vec<&[u8]> = names.iter().map(php2rs_compatibility_tools::value::PhpString::as_bytes).collect();
            Value::String(PhpString::from(names.join(&b';')))
        }
        _ => {
            return Err(invalid(
                "UpstreamDriver option expects a string or an array of strings",
            ));
        }
    };
    Ok(names.into())
}

/// `Himport::filter()`.
fn himport(value: OptionValue) -> Result<OptionValue, Exception> {
    let options = match value {
        OptionValue::Himport(_) => return Ok(value),
        OptionValue::Value(Value::Array(options)) => options,
        _ => {
            return Err(invalid(
                "Invalid value for the himport option: expected an array or a Predis\\Himport\\HimportOptions instance.",
            ));
        }
    };
    let registry = FieldsetRegistry::new();
    if let Some(fieldsets) = options.get(&Key::from("fieldsets")) {
        let Value::Array(fieldsets) = fieldsets else {
            return Err(invalid(
                "The \"fieldsets\" himport option must be a map of fieldset name => list of field names.",
            ));
        };
        for (name, fields) in fieldsets.iter() {
            let name = name.bytes();
            match fields {
                Value::Array(fields) if !fields.is_empty() => registry.set(&name, fields),
                _ => {
                    return Err(invalid(format!(
                        "Fieldset \"{}\" must be a non-empty list of field names.",
                        String::from_utf8_lossy(&name)
                    )));
                }
            }
        }
    }
    let auto_prepare = options.get(&Key::from("auto_prepare"));
    let is_auto_prepare_enabled = auto_prepare.is_none_or(Value::is_truthy);
    let options = HimportOptions::new(registry, is_auto_prepare_enabled);
    Ok(OptionValue::Himport(Shared::new(options)))
}

fn needs_extension(name: &str) -> Exception {
    Exception::new(
        ExceptionClass::NotSupported,
        format!("The {name} extension of PHP is not ported"),
    )
}

fn not_recognized(class: &str, value: &str) -> Exception {
    invalid(format!(
        "Predis\\Configuration\\Option\\{class} does not recognize `{value}` as a supported configuration string"
    ))
}

/// `Connections::getDefault()`.
fn default_connections(options: &Options) -> Result<Factory, Exception> {
    let mut factory = Factory::new();
    if options.defined("parameters") {
        match options.get("parameters")? {
            OptionValue::Value(Value::Array(parameters)) => {
                factory.set_default_parameters(parameters.clone());
            }
            other => {
                let given = match other {
                    OptionValue::Value(value) => value.value_name(),
                    other => other.type_name().into(),
                };
                return Err(Exception::new(
                    ExceptionClass::TypeError,
                    format!(
                        "Predis\\Connection\\Factory::setDefaultParameters(): Argument #1 ($parameters) must be of type array, {given} given"
                    ),
                ));
            }
        }
    }
    if options.defined("upstream_driver")
        && let OptionValue::Value(driver) = options.get("upstream_driver")?
    {
        factory.set_upstream_driver(string_of(driver));
    }
    Ok(factory)
}

/// The name that a key of an option's array has.
fn entries(array: &PhpArray) -> impl Iterator<Item = (String, &Value)> {
    let name = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    array
        .iter()
        .map(move |(key, value)| (name(&key.bytes()), value))
}

/// `Connections::filter()`.
fn connections(options: &Options, value: OptionValue) -> Result<OptionValue, Exception> {
    let schemes = match value {
        OptionValue::Connections(_) => return Ok(value),
        OptionValue::Schemes(schemes) => schemes,
        OptionValue::Value(Value::Array(schemes)) => entries(&schemes)
            .map(|(scheme, class)| Ok((scheme, Initializer::from_value(class)?)))
            .collect::<Result<_, Exception>>()?,
        OptionValue::Value(Value::String(name)) => {
            let name = name.to_string_lossy();
            match &*name.to_ascii_lowercase() {
                "default" => Vec::new(),
                "relay" => return Err(needs_extension("relay")),
                _ => return Err(not_recognized("Connections", &name)),
            }
        }
        _ => {
            return Err(invalid(
                "Predis\\Configuration\\Option\\Connections expects a valid connection factory",
            ));
        }
    };
    let mut factory = default_connections(options)?;
    for (scheme, initializer) in schemes {
        factory.define(&scheme, initializer);
    }
    Ok(OptionValue::Connections(Shared::new(factory)))
}

/// `Commands::getDefault()`.
fn default_commands(options: &Options) -> Result<RedisFactory, Exception> {
    let mut commands = RedisFactory::new();
    if options.isset("prefix")? {
        commands.set_processor(options.processor()?.cloned());
    }
    Ok(commands)
}

/// The class that a value of the option `commands` names.
fn definition(class: &Value) -> Result<Option<Definition>, Exception> {
    if class.is_null() {
        return Ok(None);
    }
    let name = class.to_php_string().unwrap_or_default();
    let name = name.to_string_lossy();
    Definition::by_class(&name).map(Some).ok_or_else(|| {
        Exception::new(
            ExceptionClass::NotSupported,
            format!("The command class {name} is not one of Predis; define it with OptionValue::Definitions"),
        )
    })
}

/// `Commands::filter()`.
fn commands(options: &Options, value: OptionValue) -> Result<OptionValue, Exception> {
    let definitions = match value {
        OptionValue::Commands(_) => return Ok(value),
        OptionValue::Definitions(definitions) => definitions,
        OptionValue::Value(Value::Array(classes)) => entries(&classes)
            .map(|(id, class)| Ok((id, definition(class)?)))
            .collect::<Result<_, Exception>>()?,
        OptionValue::Value(Value::String(name)) => {
            let name = name.to_string_lossy();
            match &*name.to_ascii_lowercase() {
                "default" | "predis" => Vec::new(),
                "raw" if options.isset("prefix")? => {
                    return Err(invalid(
                        "Predis\\Command\\RawFactory does not support key prefixing",
                    ));
                }
                "raw" => return Ok(OptionValue::Commands(Shared::new(RawFactory))),
                _ => return Err(not_recognized("Commands", &name)),
            }
        }
        _ => {
            return Err(invalid(
                "Predis\\Configuration\\Option\\Commands expects a valid command factory",
            ));
        }
    };
    let mut commands = default_commands(options)?;
    for (id, definition) in definitions {
        match definition {
            Some(definition) => commands.define(&id, definition),
            None => commands.undefine(&id),
        }
    }
    Ok(OptionValue::Commands(Shared::new(commands)))
}
