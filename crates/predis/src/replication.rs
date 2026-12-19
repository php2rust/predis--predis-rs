//! Port of Predis' replication strategy: which commands are read-only
//! (they may run on a replica) and which are refused in replication
//! mode.
//!
//! Upstream: predis/predis src/Replication/ReplicationStrategy.php src/Replication/MissingMasterException.php src/Replication/RoleException.php

use php_value::Value;

use crate::command::Command;
use crate::exception::{Exception, ExceptionClass};

/// `getReadOnlyOperations()` (the commands whose answer depends on their
/// arguments, `BITFIELD` and `GEORADIUS*`, are checked by
/// [`ReplicationStrategy::is_read_operation`]).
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

/// `Predis\Replication\ReplicationStrategy` with its default lists (no
/// read-only scripts).
#[derive(Debug, Clone, Default)]
pub struct ReplicationStrategy;

impl ReplicationStrategy {
    /// `isReadOperation($command)`.
    ///
    /// # Errors
    ///
    /// The `NotSupportedException` of a command that replication mode
    /// refuses.
    #[expect(clippy::unused_self, reason = "an instance method upstream")]
    pub fn is_read_operation(&self, command: &Command) -> Result<bool, Exception> {
        let id = command.id();
        if DISALLOWED.contains(&id) {
            return Err(Exception::new(
                ExceptionClass::NotSupported,
                format!("The command '{id}' is not allowed in replication mode."),
            ));
        }
        Ok(match id {
            // isBitfieldReadOnly(): no SET or INCRBY
            "BITFIELD" => !command
                .arguments()
                .values()
                .skip(1)
                .any(|a| matches!(upper(a).as_str(), "SET" | "INCRBY")),
            // isGeoradiusReadOnly(): no STORE or STOREDIST
            "GEORADIUS" | "GEORADIUSBYMEMBER" => {
                let start = if id == "GEORADIUS" { 5 } else { 4 };
                !command
                    .arguments()
                    .values()
                    .skip(start)
                    .any(|a| matches!(upper(a).as_str(), "STORE" | "STOREDIST"))
            }
            _ => READ_ONLY.contains(&id),
        })
    }
}
