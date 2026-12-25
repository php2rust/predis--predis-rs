//! Port of Predis' replication strategy: which commands are read-only
//! (they may run on a replica) and which are refused in replication
//! mode.
//!
//! Upstream: predis/predis src/Replication/ReplicationStrategy.php src/Replication/MissingMasterException.php src/Replication/RoleException.php

use std::collections::BTreeMap;

use php2rs_compatibility_tools::value::Value;

use crate::command::{Command, sha1};
use crate::exception::{Exception, ExceptionClass};
use crate::parameters::string_of;

/// `getReadOnlyOperations()`, without the commands whose answer depends on
/// their arguments (`BITFIELD` and `GEORADIUS*`).
const READ_ONLY: &[&str] = &[
    "EXISTS",
    "TYPE",
    "KEYS",
    "SCAN",
    "RANDOMKEY",
    "TTL",
    "GET",
    "MGET",
    "SUBSTR",
    "STRLEN",
    "GETRANGE",
    "GETBIT",
    "LLEN",
    "LRANGE",
    "LINDEX",
    "SCARD",
    "SISMEMBER",
    "SINTER",
    "SUNION",
    "SDIFF",
    "SMEMBERS",
    "SSCAN",
    "SRANDMEMBER",
    "ZRANGE",
    "ZREVRANGE",
    "ZRANGEBYSCORE",
    "ZREVRANGEBYSCORE",
    "ZCARD",
    "ZSCORE",
    "ZCOUNT",
    "ZRANK",
    "ZREVRANK",
    "ZSCAN",
    "ZLEXCOUNT",
    "ZRANGEBYLEX",
    "ZREVRANGEBYLEX",
    "HGET",
    "HMGET",
    "HEXISTS",
    "HLEN",
    "HKEYS",
    "HVALS",
    "HGETALL",
    "HSCAN",
    "HSTRLEN",
    "PING",
    "AUTH",
    "SELECT",
    "ECHO",
    "QUIT",
    "OBJECT",
    "BITCOUNT",
    "BITPOS",
    "TIME",
    "PFCOUNT",
    "GEOHASH",
    "GEOPOS",
    "GEODIST",
    "GEOSEARCH",
];

/// `getDisallowedOperations()`.
const DISALLOWED: &[&str] = &[
    "SHUTDOWN",
    "INFO",
    "DBSIZE",
    "LASTSAVE",
    "CONFIG",
    "MONITOR",
    "SLAVEOF",
    "SAVE",
    "BGSAVE",
    "BGREWRITEAOF",
    "SLOWLOG",
];

/// An argument in upper case.
fn upper(value: &Value) -> String {
    value
        .to_php_string()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_uppercase()
}

/// Whether a command only reads.
#[derive(Debug, Clone, Copy)]
pub enum ReadOnly {
    /// `true`.
    Always,
    /// `false`.
    Never,
    /// A callable that looks at the command.
    When(fn(&Command) -> bool),
}

impl ReadOnly {
    fn check(self, command: &Command) -> bool {
        match self {
            Self::Always => true,
            Self::Never => false,
            Self::When(check) => check(command),
        }
    }
}

/// `isBitfieldReadOnly()`: no `SET` or `INCRBY`.
fn is_bitfield_read_only(command: &Command) -> bool {
    let mut arguments = command.arguments().values().skip(1);
    !arguments.any(|a| matches!(upper(a).as_str(), "SET" | "INCRBY"))
}

/// `isGeoradiusReadOnly()`: no `STORE` or `STOREDIST`.
fn is_georadius_read_only(command: &Command) -> bool {
    let start = if command.id() == "GEORADIUS" { 5 } else { 4 };
    let mut arguments = command.arguments().values().skip(start);
    !arguments.any(|a| matches!(upper(a).as_str(), "STORE" | "STOREDIST"))
}

/// `Predis\Replication\ReplicationStrategy`.
#[derive(Debug, Clone)]
pub struct ReplicationStrategy {
    read_only: BTreeMap<String, ReadOnly>,
    /// By the SHA1 of the script.
    read_only_scripts: BTreeMap<String, ReadOnly>,
    load_balancing: bool,
}

impl Default for ReplicationStrategy {
    fn default() -> Self {
        Self::new()
    }
}

impl ReplicationStrategy {
    /// `new ReplicationStrategy()`.
    #[must_use]
    pub fn new() -> Self {
        let always = READ_ONLY.iter().map(|id| (*id, ReadOnly::Always));
        let checked = [
            ("BITFIELD", ReadOnly::When(is_bitfield_read_only)),
            ("GEORADIUS", ReadOnly::When(is_georadius_read_only)),
            ("GEORADIUSBYMEMBER", ReadOnly::When(is_georadius_read_only)),
        ];
        let read_only = always.chain(checked);
        Self {
            read_only: read_only.map(|(id, r)| (id.to_owned(), r)).collect(),
            read_only_scripts: BTreeMap::new(),
            load_balancing: true,
        }
    }

    /// `isReadOperation($command)`.
    ///
    /// # Errors
    ///
    /// The `NotSupportedException` of a command that replication mode
    /// refuses.
    pub fn is_read_operation(&self, command: &Command) -> Result<bool, Exception> {
        if !self.load_balancing {
            return Ok(false);
        }
        let id = command.id();
        if self.is_disallowed_operation(command) {
            return Err(Exception::new(
                ExceptionClass::NotSupported,
                format!("The command '{id}' is not allowed in replication mode."),
            ));
        }
        if let Some(read_only) = self.read_only.get(id) {
            return Ok(read_only.check(command));
        }
        let first = command.argument(0).and_then(Value::to_php_string);
        let first = first.unwrap_or_default();
        let hash = match id {
            "EVAL" => string_of(&sha1(first.as_bytes()).into()),
            "EVALSHA" => first.to_string_lossy().into_owned(),
            _ => return Ok(false),
        };
        let read_only = self.read_only_scripts.get(&hash);
        Ok(read_only.is_some_and(|read_only| read_only.check(command)))
    }

    /// `isDisallowedOperation($command)`.
    #[expect(clippy::unused_self, reason = "an instance method upstream")]
    pub fn is_disallowed_operation(&self, command: &Command) -> bool {
        DISALLOWED.contains(&command.id())
    }

    /// `setCommandReadOnly($commandID, $readonly)`.
    pub fn set_command_read_only(&mut self, command_id: &str, read_only: ReadOnly) {
        self.read_only
            .insert(command_id.to_ascii_uppercase(), read_only);
    }

    /// `setScriptReadOnly($script, $readonly)`: for `EVAL` and `EVALSHA` of
    /// the script.
    pub fn set_script_read_only(&mut self, script: &[u8], read_only: ReadOnly) {
        let hash = string_of(&sha1(script).into());
        self.read_only_scripts.insert(hash, read_only);
    }

    /// `disableLoadBalancing()`: no command is a read operation any more,
    /// so that all run on the master.
    pub const fn disable_load_balancing(&mut self) -> &mut Self {
        self.load_balancing = false;
        self
    }
}
