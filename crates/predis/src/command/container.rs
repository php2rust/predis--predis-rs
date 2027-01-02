//! Port of the containers: objects with a method for each subcommand of a
//! command (`$client->acl->whoami()`).
//!
//! Upstream: predis/predis src/Command/Container/AbstractContainer.php src/Command/Container/ACL.php src/Command/Container/CLUSTER.php src/Command/Container/ContainerFactory.php src/Command/Container/ContainerInterface.php src/Command/Container/FUNCTIONS.php src/Command/Container/Json/JSONDEBUG.php src/Command/Container/Search/FTCONFIG.php src/Command/Container/Search/FTCURSOR.php

mod himport;

use php2rs_compatibility_tools::value::Value;

use super::modules;
use crate::client::ClientInterface;
use crate::exception::{Exception, ExceptionClass};
use crate::response::Response;

pub use himport::Himport;

/// The container classes, below `Predis\Command\Container`: the name that
/// the factory has for each, the class and `getContainerCommandId()`.
const CONTAINERS: &[(&str, &str, &str)] = &[
    ("ACL", "ACL", "acl"),
    ("BLESS", "BLESS", "BLESS"),
    ("CLIENT", "CLIENT", "CLIENT"),
    ("CLUSTER", "CLUSTER", "CLUSTER"),
    ("FUNCTION", "FUNCTIONS", "FUNCTIONS"),
    ("FUNCTIONS", "FUNCTIONS", "FUNCTIONS"),
    ("HIMPORT", "HIMPORT", "HIMPORT"),
    ("HOTKEYS", "HOTKEYS", "HOTKEYS"),
    ("XGROUP", "XGROUP", "xgroup"),
    ("XINFO", "XINFO", "XINFO"),
    ("JSONDEBUG", "Json\\JSONDEBUG", "JSONDEBUG"),
    ("FTCONFIG", "Search\\FTCONFIG", "FTCONFIG"),
    ("FTCURSOR", "Search\\FTCURSOR", "FTCURSOR"),
];

/// A container of a client (`AbstractContainer`).
#[derive(Debug)]
pub struct Container<'a, C: ?Sized> {
    client: &'a C,
    class: String,
    command_id: String,
}

impl<'a, C: ClientInterface + ?Sized> Container<'a, C> {
    /// `new $class($client)` of a class whose `getContainerCommandId()` is
    /// `command_id`.
    pub fn new(client: &'a C, class: impl Into<String>, command_id: impl Into<String>) -> Self {
        Self {
            client,
            class: class.into(),
            command_id: command_id.into(),
        }
    }

    /// `ContainerFactory::create($client, $containerCommandID)`.
    ///
    /// # Errors
    ///
    /// An `UnexpectedValueException` for a command without a container.
    pub fn create(client: &'a C, command_id: &str) -> Result<Self, Exception> {
        let name = command_id.to_ascii_uppercase();
        CONTAINERS
            .iter()
            .find(|(container, ..)| *container == name)
            .map(|(_, class, id)| {
                let class = format!("Predis\\Command\\Container\\{class}");
                Self::new(client, class, *id)
            })
            .ok_or_else(|| {
                let kind = modules::of(&name).map_or("", |_| "module ");
                Exception::new(
                    ExceptionClass::UnexpectedValue,
                    format!("Given {kind}container command '{name}' is not supported."),
                )
            })
    }

    /// `get_class($container)`.
    pub fn class(&self) -> &str {
        &self.class
    }

    /// `getContainerCommandId()`.
    pub fn command_id(&self) -> &str {
        &self.command_id
    }

    /// `$container->$subcommandID(...$arguments)`.
    ///
    /// # Errors
    ///
    /// As the client's `executeCommand()`.
    pub fn call(&self, subcommand_id: &str, arguments: Vec<Value>) -> Result<Response, Exception> {
        if self.class.ends_with("\\HIMPORT")
            && let Some(response) = Himport::new(self.client).call(subcommand_id, &arguments)
        {
            return response;
        }
        let mut all = vec![Value::from(subcommand_id.to_ascii_uppercase())];
        all.extend(arguments);
        let command = self.client.create_command(&self.command_id, all)?;
        self.client.execute_command(&command)
    }
}
