//! Port of the command factories: what makes the commands of a client.
//!
//! Upstream: predis/predis src/Command/Factory.php src/Command/FactoryInterface.php src/Command/RawFactory.php src/Command/RedisFactory.php

use std::any::Any;
use std::collections::HashMap;
use std::{fmt, sync};

use php2rs_compatibility_tools::value::{PhpArray, Value};

use super::{Command, Definition};
use crate::exception::{Exception, ExceptionClass};
use crate::processor::SharedProcessor;

/// `ClientException` of a command that a factory does not have.
pub(super) fn not_registered(name: &str) -> Exception {
    Exception::new(
        ExceptionClass::Client,
        format!("Command `{name}` is not a registered Redis command."),
    )
}

/// `Predis\Command\FactoryInterface`.
pub trait Factory: Any + fmt::Debug + Send + Sync {
    /// `supports(...$commandIDs)`: whether the factory has each command.
    fn supports(&self, command_ids: &[&str]) -> bool;

    /// `create($commandID, $arguments)`.
    ///
    /// # Errors
    ///
    /// The exception of a command that the factory does not have, or of an
    /// argument that the command refuses.
    fn create(&self, command_id: &str, arguments: Vec<Value>) -> Result<Command, Exception>;
}

/// A factory that the options share with each client made with them.
#[expect(
    clippy::disallowed_types,
    reason = "clients made from one another use one factory, as PHP objects are shared"
)]
pub type SharedFactory = sync::Arc<dyn Factory>;

/// `Predis\Command\RawFactory`: each command is a `RawCommand`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RawFactory;

impl Factory for RawFactory {
    fn supports(&self, _command_ids: &[&str]) -> bool {
        true
    }

    fn create(&self, command_id: &str, arguments: Vec<Value>) -> Result<Command, Exception> {
        Ok(Command::raw(command_id, arguments))
    }
}

/// `Predis\Command\RedisFactory`: the command classes of Predis, and those
/// that are defined.
#[derive(Debug, Clone, Default)]
pub struct RedisFactory {
    /// By id, in upper case; `None` for a command that was undefined.
    commands: HashMap<String, Option<Definition>>,
    processor: Option<SharedProcessor>,
}

impl RedisFactory {
    /// `new RedisFactory()`.
    pub fn new() -> Self {
        Self::default()
    }

    fn definition(&self, command_id: &str) -> Option<Definition> {
        let name = command_id.to_ascii_uppercase();
        self.commands
            .get(&name)
            .map_or_else(|| Definition::find(&name), |defined| *defined)
    }

    /// `getCommandClass($commandID)`: the class name.
    pub fn command_class(&self, command_id: &str) -> Option<String> {
        self.definition(command_id).map(|class| class.class())
    }

    /// `define($commandID, $commandClass)`.
    pub fn define(&mut self, command_id: &str, class: Definition) {
        self.commands
            .insert(command_id.to_ascii_uppercase(), Some(class));
    }

    /// `undefine($commandID)`.
    pub fn undefine(&mut self, command_id: &str) {
        self.commands.insert(command_id.to_ascii_uppercase(), None);
    }

    /// `setProcessor($processor)`: what changes each command that is
    /// created.
    pub fn set_processor(&mut self, processor: Option<SharedProcessor>) {
        self.processor = processor;
    }

    /// `getProcessor()`.
    pub const fn processor(&self) -> Option<&SharedProcessor> {
        self.processor.as_ref()
    }
}

impl Factory for RedisFactory {
    fn supports(&self, command_ids: &[&str]) -> bool {
        command_ids
            .iter()
            .all(|command_id| self.definition(command_id).is_some())
    }

    fn create(&self, command_id: &str, arguments: Vec<Value>) -> Result<Command, Exception> {
        let class = self
            .definition(command_id)
            .ok_or_else(|| not_registered(&command_id.to_ascii_uppercase()))?;
        let mut command = Command::new(class);
        command.set_arguments(PhpArray::list(arguments))?;
        if let Some(processor) = &self.processor {
            processor.process(&mut command);
        }
        Ok(command)
    }
}
