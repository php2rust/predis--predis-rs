//! Port of Predis\Command\Processor\KeyPrefixProcessor: adds the
//! `prefix` client option to the keys of each command.
//!
//! Upstream: predis/predis src/Command/Processor/KeyPrefixProcessor.php src/Command/Processor/ProcessorInterface.php

mod chain;

use std::any::Any;
use std::collections::HashMap;
use std::{fmt, sync};

pub use self::chain::ProcessorChain;
use crate::command::Command;

/// `Predis\Command\Processor\ProcessorInterface`: what changes a command
/// before it is sent.
pub trait Processor: Any + fmt::Debug + Send + Sync {
    /// `process($command)`.
    fn process(&self, command: &mut Command);
}

/// A processor that factories and chains share.
#[expect(
    clippy::disallowed_types,
    reason = "upstream's setProcessor() and add() share the caller's object, and remove() finds it by identity"
)]
pub type SharedProcessor = sync::Arc<dyn Processor>;

/// A handler of `setCommandHandler()`: it is given the command and the
/// prefix.
pub type Handler = fn(&mut Command, &[u8]);

/// `Predis\Command\Processor\KeyPrefixProcessor`.
#[derive(Debug, Clone)]
pub struct KeyPrefixProcessor {
    prefix: Vec<u8>,
    commands: HashMap<String, Handler>,
}

impl KeyPrefixProcessor {
    /// `new KeyPrefixProcessor($prefix)`.
    pub fn new(prefix: impl Into<Vec<u8>>) -> Self {
        Self {
            prefix: prefix.into(),
            commands: HashMap::new(),
        }
    }

    /// `setPrefix($prefix)`.
    pub fn set_prefix(&mut self, prefix: impl Into<Vec<u8>>) {
        self.prefix = prefix.into();
    }

    /// `getPrefix()` (and `__toString()`).
    pub fn prefix(&self) -> &[u8] {
        &self.prefix
    }

    /// `setCommandHandler($commandID, $callback)`: the handler of a
    /// command that cannot prefix its keys itself; `None` removes it.
    pub fn set_command_handler(&mut self, command_id: &str, handler: Option<Handler>) {
        let command_id = command_id.to_ascii_uppercase();
        match handler {
            Some(handler) => self.commands.insert(command_id, handler),
            None => self.commands.remove(&command_id),
        };
    }

    /// `process($command)`.
    pub fn process(&self, command: &mut Command) {
        if command.prefix_keys(&self.prefix) {
            return;
        }
        if let Some(handler) = self.commands.get(&command.id().to_ascii_uppercase()) {
            handler(command, &self.prefix);
        }
    }
}

impl Processor for KeyPrefixProcessor {
    fn process(&self, command: &mut Command) {
        Self::process(self, command);
    }
}

impl fmt::Display for KeyPrefixProcessor {
    /// `__toString()`: the prefix.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&String::from_utf8_lossy(&self.prefix))
    }
}
