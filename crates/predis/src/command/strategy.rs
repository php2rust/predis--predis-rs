//! Port of the strategies of the container commands: how each subcommand of
//! `FUNCTION` changes its arguments.
//!
//! Upstream: predis/predis src/Command/Strategy/StrategyResolverInterface.php src/Command/Strategy/SubcommandStrategyInterface.php src/Command/Strategy/SubcommandStrategyResolver.php src/Command/Strategy/ContainerCommands/Functions/DeleteStrategy.php src/Command/Strategy/ContainerCommands/Functions/DumpStrategy.php src/Command/Strategy/ContainerCommands/Functions/FlushStrategy.php src/Command/Strategy/ContainerCommands/Functions/KillStrategy.php src/Command/Strategy/ContainerCommands/Functions/ListStrategy.php src/Command/Strategy/ContainerCommands/Functions/LoadStrategy.php src/Command/Strategy/ContainerCommands/Functions/RestoreStrategy.php src/Command/Strategy/ContainerCommands/Functions/StatsStrategy.php

use php2rs_compatibility_tools::value::functions::strtoupper;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};

use super::traits::Arguments;
use crate::exception::{Exception, ExceptionClass};
use crate::php::{at, push};

/// A strategy of `ContainerCommands\Functions` (`SubcommandStrategyInterface`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FunctionsStrategy {
    /// `DeleteStrategy`.
    Delete,
    /// `DumpStrategy`.
    Dump,
    /// `FlushStrategy`.
    Flush,
    /// `KillStrategy`.
    Kill,
    /// `ListStrategy`.
    List,
    /// `LoadStrategy`.
    Load,
    /// `RestoreStrategy`.
    Restore,
    /// `StatsStrategy`.
    Stats,
}

impl FunctionsStrategy {
    /// `processArguments($arguments)`.
    ///
    /// # Errors
    ///
    /// The `TypeError` of `strtoupper()` for a mode that is no string.
    pub fn process_arguments(self, arguments: PhpArray) -> Arguments {
        match self {
            Self::Delete | Self::Dump | Self::Kill | Self::Stats => Ok(arguments),
            Self::Flush => with_mode(&arguments, 1),
            Self::Restore => with_mode(&arguments, 2),
            Self::List => {
                let mut processed = php_array![at(&arguments, 0)];
                let library = at(&arguments, 1);
                if !library.is_null() {
                    push(&mut processed, "LIBRARYNAME");
                    push(&mut processed, library);
                }
                if matches!(at(&arguments, 2), Value::Bool(true)) {
                    push(&mut processed, "WITHCODE");
                }
                Ok(processed)
            }
            Self::Load if arguments.len() <= 2 => Ok(arguments),
            Self::Load => {
                let mut processed = php_array![at(&arguments, 0)];
                let mut rest = arguments.clone();
                match rest.pop().unwrap_or_default() {
                    Value::Bool(true) => push(&mut processed, "REPLACE"),
                    Value::Bool(false) => {}
                    other => push(&mut processed, other),
                }
                push(&mut processed, at(&arguments, 1));
                Ok(processed)
            }
        }
    }
}

/// The arguments before `index`, then the one there in upper case.
fn with_mode(arguments: &PhpArray, index: i64) -> Arguments {
    let mut processed = PhpArray::new();
    for i in 0..index {
        push(&mut processed, at(arguments, i));
    }
    let mode = at(arguments, index);
    if !mode.is_null() {
        push(&mut processed, strtoupper(&mode)?);
    }
    Ok(processed)
}

/// `Predis\Command\Strategy\SubcommandStrategyResolver`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SubcommandStrategyResolver {
    separator: Option<String>,
}

impl SubcommandStrategyResolver {
    /// `new SubcommandStrategyResolver($separator)`: the separator of the
    /// words in an id, which a class name does not have.
    pub fn new(separator: Option<&str>) -> Self {
        Self {
            separator: separator.map(str::to_owned),
        }
    }

    /// The part of a class name for an id: `Load` for `load`.
    fn class_name(&self, id: &str) -> String {
        let mut name = id.to_owned();
        if let Some(first) = name.get_mut(..1) {
            first.make_ascii_uppercase();
        }
        match &self.separator {
            Some(separator) => name.replace(separator, ""),
            None => name,
        }
    }

    /// `resolve($commandId, $subcommandId)`.
    ///
    /// # Errors
    ///
    /// An `InvalidArgumentException` without a strategy for the
    /// subcommand.
    pub fn resolve(
        &self,
        command_id: &str,
        subcommand_id: &str,
    ) -> Result<FunctionsStrategy, Exception> {
        let strategy = match (
            self.class_name(command_id).as_str(),
            self.class_name(subcommand_id).as_str(),
        ) {
            ("Functions", "Delete") => Some(FunctionsStrategy::Delete),
            ("Functions", "Dump") => Some(FunctionsStrategy::Dump),
            ("Functions", "Flush") => Some(FunctionsStrategy::Flush),
            ("Functions", "Kill") => Some(FunctionsStrategy::Kill),
            ("Functions", "List") => Some(FunctionsStrategy::List),
            ("Functions", "Load") => Some(FunctionsStrategy::Load),
            ("Functions", "Restore") => Some(FunctionsStrategy::Restore),
            ("Functions", "Stats") => Some(FunctionsStrategy::Stats),
            _ => None,
        };
        strategy.ok_or_else(|| {
            Exception::new(
                ExceptionClass::InvalidArgument,
                "Non-existing container command given",
            )
        })
    }
}
