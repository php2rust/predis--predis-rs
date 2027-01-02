//! Port of Predis' command objects: the command factory
//! (`createCommand()`), and each command's `setArguments()` and
//! `parseResponse()`, which the module `table` lists.
//!
//! Upstream: predis/predis src/ClientConfiguration.php src/Command/Command.php src/Command/CommandInterface.php src/Command/RawCommand.php src/Command/ScriptCommand.php

pub mod container;
pub mod factory;
mod filters;
pub mod keys;
mod modules;
mod replies;
mod table;
pub mod traits;
pub mod utility;

use std::fmt::Write as _;
use std::iter;

use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Value, ops, php_array};
use sha1::{Digest as _, Sha1};

pub use self::modules::MODULES;
pub use self::table::Definition;
use self::traits::unexpected;
use crate::exception::{Exception, ExceptionClass};
use crate::php::{at, count};
use crate::response::Response;

/// A command: its id and arguments (`CommandInterface`).
#[derive(Debug, Clone)]
pub struct Command {
    id: String,
    arguments: PhpArray,
    slot: Option<i64>,
    /// The command class; `None` for a `RawCommand`.
    definition: Option<Definition>,
    /// What `setArguments()` kept for `parseResponse()`.
    flag: bool,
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
            flag: false,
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
            flag: false,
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
            Some(definition) => {
                let flag = definition.flag.and_then(|(flag, _)| flag(&arguments));
                let arguments = (definition.filter)(arguments)?;
                self.flag = flag.unwrap_or(self.flag);
                arguments
            }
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

    /// `prefixKeys($prefix)` of a `PrefixableCommandInterface`; `false`
    /// for another command, which keeps its arguments.
    pub fn prefix_keys(&mut self, prefix: &[u8]) -> bool {
        let Some(keys) = self.definition.and_then(|definition| definition.keys) else {
            return false;
        };
        keys(self.arguments_mut(), prefix);
        true
    }

    /// `parseResponse($data)`.
    ///
    /// # Errors
    ///
    /// The `TypeError` of a reply that the command cannot read.
    pub fn parse_response(&self, data: Value) -> Result<Value, Exception> {
        let Some(definition) = self.definition else {
            return Ok(data);
        };
        let parser = match definition.flag {
            Some((_, parser)) if self.flag => parser,
            _ => definition.parser,
        };
        parser(&self.arguments, data)
    }

    /// `parseResp3Response($data)`: as [`Self::parse_response`], for a
    /// connection with the protocol 3.
    ///
    /// # Errors
    ///
    /// The `TypeError` of a reply that the command cannot read.
    pub fn parse_resp3_response(&self, data: Value) -> Result<Value, Exception> {
        match self.definition {
            // VGETATTR, the only one of these with a parser for RESP3,
            // gives its JSON as it is.
            Some(definition) if !self.flag => (definition.resp3_parser)(&self.arguments, data),
            _ => Ok(data),
        }
    }

    /// The reply of a server for the one who sent the command: parsed, unless
    /// it is a response object.
    pub(crate) fn parse(&self, response: Response, is_resp2: bool) -> Result<Response, Exception> {
        match response {
            response if response.is_response() => Ok(response),
            Response::Value(value) if is_resp2 => self.parse_response(value).map(Response::Value),
            Response::Value(value) => self.parse_resp3_response(value).map(Response::Value),
            response => Ok(response),
        }
    }

    /// `serializeCommand()`: the command as the protocol sends it.
    pub fn serialize_command(&self) -> Vec<u8> {
        let mut buffer = format!("*{}\r\n", self.arguments.len() + 1).into_bytes();
        let arguments = self.argument_bytes();
        let id = self.id.as_bytes();
        for item in iter::once(id).chain(arguments.iter().map(Vec::as_slice)) {
            buffer.extend_from_slice(format!("${}\r\n", item.len()).as_bytes());
            buffer.extend_from_slice(item);
            buffer.extend_from_slice(b"\r\n");
        }
        buffer
    }

    /// `deserializeCommand($serializedCommand)`: the command of Predis
    /// with the id, its arguments through `setArguments()` again.
    ///
    /// # Errors
    ///
    /// An `UnexpectedValueException` for another text, and an `Error` for
    /// an id that no class has.
    pub fn deserialize_command(serialized: &[u8]) -> Result<Self, Exception> {
        let items =
            multibulk(serialized).ok_or_else(|| unexpected("Invalid serializing format"))?;
        let (id, arguments): (&[u8], &[&[u8]]) = match items.as_slice() {
            [id, arguments @ ..] => (id, arguments),
            [] => (&[], &[]),
        };
        let id = String::from_utf8_lossy(id);
        let class = match id.split_once('.') {
            Some((prefix, name)) => {
                let name = name.split('.').next().unwrap_or_default();
                let module = MODULES.iter().find(|(_, other)| *other == prefix);
                let module = module.map_or("", |(name, _)| name);
                format!("{module}\\{prefix}{name}").to_ascii_uppercase()
            }
            None => id.into_owned(),
        };
        let class = format!("Predis\\Command\\Redis\\{class}");
        let definition = Definition::by_class(&class).ok_or_else(|| {
            Exception::new(
                ExceptionClass::Error,
                format!("Class \"{class}\" not found"),
            )
        })?;
        let mut command = Self::new(definition);
        command.set_arguments(PhpArray::list(
            arguments
                .iter()
                .map(|&argument| Value::String(PhpString::from(argument))),
        ))?;
        Ok(command)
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

/// `parseMultibulk($buffer)`: the items of a serialized command; `None`
/// for another text.
fn multibulk(buffer: &[u8]) -> Option<Vec<&[u8]>> {
    /// The number of a line that starts with `mark`, and what is after it.
    fn line(buffer: &[u8], mark: u8) -> Option<(usize, &[u8])> {
        let rest = buffer.strip_prefix(&[mark])?;
        let end = rest.windows(2).position(|pair| pair == b"\r\n")?;
        let (number, rest) = rest.split_at_checked(end)?;
        let number = ops::to_int(&Value::String(PhpString::from(number)));
        Some((usize::try_from(number).unwrap_or(0), rest.get(2..)?))
    }

    let (count, mut rest) = line(buffer, b'*')?;
    let mut items = Vec::new();
    for _ in 0..count {
        let (length, data) = line(rest, b'$')?;
        // A value that ends too early is taken as far as it goes.
        let (item, after) = data.split_at_checked(length).unwrap_or((data, &[]));
        items.push(item);
        rest = after.get(2..).unwrap_or_default();
    }
    Some(items)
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
