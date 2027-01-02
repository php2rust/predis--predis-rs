//! Port of Predis' command objects: the command factory
//! (`createCommand()`), and each command's `setArguments()` and
//! `parseResponse()`, which the module `table` lists.
//!
//! Upstream: predis/predis src/Command/Command.php src/Command/CommandInterface.php src/Command/RawCommand.php src/Command/ScriptCommand.php

pub mod container;
pub mod factory;
mod filters;
mod modules;
mod replies;
pub mod strategy;
mod table;
pub mod traits;

use std::fmt::Write as _;

use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Value, php_array};
use sha1::{Digest as _, Sha1};

pub use self::modules::MODULES;
pub use self::table::Definition;
use crate::exception::Exception;
use crate::php::{at, count};

/// A command: its id and arguments (`CommandInterface`).
#[derive(Debug, Clone)]
pub struct Command {
    id: String,
    arguments: PhpArray,
    slot: Option<i64>,
    /// The command class; `None` for a `RawCommand`.
    definition: Option<Definition>,
}

impl PartialEq for Command {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.arguments == other.arguments
            && self.slot == other.slot
            && self.class() == other.class()
    }
}

impl Command {
    /// `new` of a command class: the command without arguments, before
    /// `setArguments()`.
    pub fn new(class: Definition) -> Self {
        Self {
            id: class.id.to_owned(),
            arguments: PhpArray::new(),
            slot: None,
            definition: Some(class),
        }
    }

    /// `new` of the class that `RedisFactory` has for `$commandID`.
    ///
    /// # Errors
    ///
    /// `ClientException("Command `$commandID` is not a registered Redis
    /// command.")` for an id that the factory does not have.
    pub fn instance(command_id: &str) -> Result<Self, Exception> {
        let name = command_id.to_ascii_uppercase();
        Definition::find(&name)
            .map(Self::new)
            .ok_or_else(|| factory::not_registered(&name))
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
            slot: None,
            definition: None,
        }
    }

    /// `get_class($command)`.
    pub fn class(&self) -> String {
        self.definition.map_or_else(
            || "Predis\\Command\\RawCommand".to_owned(),
            |definition| definition.class(),
        )
    }

    /// `getId()`: the name of the command in capital letters, such as `GET`.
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
        let arguments = match self.definition {
            Some(definition) => (definition.filter)(arguments)?,
            None => arguments,
        };
        self.set_raw_arguments(self.with_script(arguments));
        Ok(())
    }

    /// `setRawArguments($arguments)`: the arguments as given, not
    /// filtered.
    pub fn set_raw_arguments(&mut self, arguments: PhpArray) {
        self.arguments = arguments;
        self.slot = None;
    }

    /// `getArguments()`. Some commands leave gaps in the keys where they
    /// drop an argument, as upstream does.
    pub const fn arguments(&self) -> &PhpArray {
        &self.arguments
    }

    /// The arguments, for a processor (`setRawArguments()`).
    pub const fn arguments_mut(&mut self) -> &mut PhpArray {
        self.slot = None;
        &mut self.arguments
    }

    /// `getArgument($index)`: from 0, as the command sends it.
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

    /// `getSlot()`: the slot of the command's keys in a cluster, if it was
    /// set since the arguments were.
    pub const fn slot(&self) -> Option<i64> {
        self.slot
    }

    /// `setSlot($slot)`.
    pub const fn set_slot(&mut self, slot: i64) {
        self.slot = Some(slot);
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

    /// `getScriptHash()`: the SHA-1 of the script of an `EVAL` or of a
    /// `ScriptCommand`, the first argument of an `EVALSHA`; `None` for
    /// another command.
    pub fn script_hash(&self) -> Option<PhpString> {
        let definition = self.definition?;
        if let Some((script, _)) = definition.script {
            return Some(sha1(script.as_bytes()));
        }
        let first = || {
            self.argument(0)
                .and_then(Value::to_php_string)
                .unwrap_or_default()
        };
        match definition.id {
            "EVAL" => Some(sha1(first().as_bytes())),
            "EVALSHA" => Some(first()),
            _ => None,
        }
    }

    /// `ScriptCommand::setArguments()`: the hash of the script and the
    /// number of its keys, then the arguments.
    fn with_script(&self, arguments: PhpArray) -> PhpArray {
        let Some((script, keys_count)) = self.definition.and_then(|d| d.script) else {
            return arguments;
        };
        let keys_count = if keys_count < 0 {
            count(&arguments) + keys_count
        } else {
            keys_count
        };
        PhpArray::merge(&[&php_array![sha1(script.as_bytes()), keys_count], &arguments])
    }

    /// `ScriptCommand::getKeys()`; `None` for another command.
    pub fn script_keys(&self) -> Option<PhpArray> {
        let (_, keys_count) = self.definition?.script?;
        let length = if keys_count < 0 {
            count(&self.arguments) - 2 + keys_count
        } else {
            keys_count
        };
        Some(self.arguments.slice(2, Some(length.max(0)), false))
    }

    /// `ScriptCommand::getEvalArguments()`: the arguments with the script
    /// for its hash; `None` for another command.
    pub fn eval_arguments(&self) -> Option<PhpArray> {
        let (script, _) = self.definition?.script?;
        let mut arguments = self.arguments.clone();
        arguments.insert(0_i64, Value::from(script));
        Some(arguments)
    }

    /// `ScriptCommand::getEvalCommand()`: the `EVAL` of the same script;
    /// `None` for another command.
    pub fn eval_command(&self) -> Option<Self> {
        let mut command = Self::raw("EVAL", Vec::new());
        command.set_raw_arguments(self.eval_arguments()?);
        Some(command)
    }

    /// `Command::normalizeArguments($arguments)`: a single array argument
    /// is the list of the arguments.
    pub fn normalize_arguments(arguments: PhpArray) -> PhpArray {
        match at(&arguments, 0) {
            Value::Array(list) if arguments.len() == 1 => list,
            _ => arguments,
        }
    }

    /// `Command::normalizeVariadic($arguments)`: a key, then an array of
    /// the other arguments.
    pub fn normalize_variadic(arguments: PhpArray) -> PhpArray {
        match at(&arguments, 1) {
            Value::Array(members) if arguments.len() == 2 => {
                PhpArray::merge(&[&php_array![at(&arguments, 0)], &members])
            }
            _ => arguments,
        }
    }
}

/// `sha1($text)`.
pub(crate) fn sha1(text: &[u8]) -> PhpString {
    let hash = Sha1::digest(text);
    let hex = hash.iter().fold(String::new(), |mut hex, byte| {
        // Writing to a string does not fail.
        let _ = write!(hex, "{byte:02x}");
        hex
    });
    PhpString::from(hex)
}
