//! Port of Predis' command objects: the command factory
//! (`createCommand()`), and each command's `setArguments()` and
//! `parseResponse()`, which [`table`] lists.
//!
//! The Search (`FT.*`) and `TimeSeries` (`TS.*`) commands are not ported
//! yet: they are refused as upstream refuses a command that it does not
//! know.
//!
//! Upstream: predis/predis src/Command/Command.php src/Command/CommandInterface.php src/Command/RawCommand.php src/Command/Factory.php src/Command/RedisFactory.php

mod filters;
mod replies;
mod table;
pub mod traits;

use std::fmt::Write as _;

use php_value::{Key, PhpArray, PhpString, Value};
use sha1::{Digest as _, Sha1};

use self::table::Definition;
use crate::exception::{Exception, ExceptionClass};

/// A command: its id and arguments (`CommandInterface`).
#[derive(Debug, Clone)]
pub struct Command {
    id: String,
    arguments: PhpArray,
    /// The command class; `None` for a `RawCommand`.
    definition: Option<&'static Definition>,
}

impl PartialEq for Command {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.arguments == other.arguments
            && self.definition.is_some() == other.definition.is_some()
    }
}

impl Command {
    /// The command without arguments, before `setArguments()`: `new` of
    /// the class that the factory has for `$commandID`.
    ///
    /// # Errors
    ///
    /// `ClientException("Command `$commandID` is not a registered Redis
    /// command.")` for an id that the factory does not have.
    pub fn instance(command_id: &str) -> Result<Self, Exception> {
        let name = command_id.to_ascii_uppercase();
        let definition = Definition::find(&name).ok_or_else(|| {
            Exception::new(
                ExceptionClass::Client,
                format!("Command `{name}` is not a registered Redis command."),
            )
        })?;
        Ok(Self {
            id: definition.id.to_owned(),
            arguments: PhpArray::new(),
            definition: Some(definition),
        })
    }

    /// `$factory->create($commandID, $arguments)`: the registered
    /// command, its arguments through the command's `setArguments()`.
    ///
    /// # Errors
    ///
    /// As [`Self::instance`] and [`Self::set_arguments`].
    pub fn create(command_id: &str, arguments: Vec<Value>) -> Result<Self, Exception> {
        let mut command = Self::instance(command_id)?;
        command.set_arguments(PhpArray::list(arguments))?;
        Ok(command)
    }

    /// `new RawCommand($commandID, $arguments)`: any id, the arguments as
    /// given, the reply not parsed.
    pub fn raw(command_id: &str, arguments: Vec<Value>) -> Self {
        Self {
            id: command_id.to_ascii_uppercase(),
            arguments: PhpArray::list(arguments),
            definition: None,
        }
    }

    /// `getId()`.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// `setArguments($arguments)`: the arguments as the command sends
    /// them.
    ///
    /// # Errors
    ///
    /// The exception of an argument that the command refuses, such as an
    /// `UnexpectedValueException`; the arguments stay as they were.
    pub fn set_arguments(&mut self, arguments: PhpArray) -> Result<(), Exception> {
        self.arguments = match self.definition {
            Some(definition) => (definition.filter)(arguments)?,
            None => arguments,
        };
        Ok(())
    }

    /// `setRawArguments($arguments)`: the arguments as given, not
    /// filtered.
    pub fn set_raw_arguments(&mut self, arguments: PhpArray) {
        self.arguments = arguments;
    }

    /// `getArguments()`. Some commands leave gaps in the keys where they
    /// drop an argument, as upstream does.
    pub const fn arguments(&self) -> &PhpArray {
        &self.arguments
    }

    /// The arguments, for a processor (`setRawArguments()`).
    pub const fn arguments_mut(&mut self) -> &mut PhpArray {
        &mut self.arguments
    }

    /// `getArgument($index)`.
    pub fn argument(&self, index: usize) -> Option<&Value> {
        self.arguments.get(&Key::Int(i64::try_from(index).ok()?))
    }

    /// The bytes of each argument, as the protocol sends them.
    pub fn argument_bytes(&self) -> Vec<Vec<u8>> {
        self.arguments
            .values()
            .map(|v| v.to_php_string().unwrap_or_default().as_bytes().to_vec())
            .collect()
    }

    /// `parseResponse($data)`.
    ///
    /// # Errors
    ///
    /// The `TypeError` of a reply that the command cannot read.
    pub fn parse_response(&self, data: Value) -> Result<Value, Exception> {
        match self.definition {
            Some(definition) => (definition.parser)(&self.arguments, data),
            None => Ok(data),
        }
    }

    /// `getScriptHash()` of `EVAL` (the SHA-1 of its script) and `EVALSHA`
    /// (its first argument); `None` for another command.
    pub fn script_hash(&self) -> Option<PhpString> {
        let first = || {
            self.argument(0)
                .and_then(Value::to_php_string)
                .unwrap_or_default()
        };
        match self.definition?.id {
            "EVAL" => {
                let hash = Sha1::digest(first().as_bytes());
                let hex = hash.iter().fold(String::new(), |mut hex, byte| {
                    // Writing to a string does not fail.
                    let _ = write!(hex, "{byte:02x}");
                    hex
                });
                Some(PhpString::from(hex))
            }
            "EVALSHA" => Some(first()),
            _ => None,
        }
    }
}
