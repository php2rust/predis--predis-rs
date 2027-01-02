//! Port of tests/Predis/Command/CommandChecklistTest.php and of the same
//! check of the key prefix: that each command is complete. The classes of
//! the commands are those of the ledger.
//!
//! Upstream: predis/predis tests/Predis/Command/CommandChecklistTest.php
//! Upstream: predis/predis tests/Predis/Command/Processor/KeyPrefixProcessorTest.php

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use php2rs_predis_predis::Command;
use php2rs_predis_predis::cluster::{Handler, RedisStrategy};
use php2rs_predis_predis::command::Definition;
use php2rs_predis_predis::replication::ReplicationStrategy;

use crate::support::redis_8;

/// `NOT_ROUTED_IN_CLUSTER`.
const NOT_ROUTED_IN_CLUSTER: &[&str] = &[
    "AUTH",
    "BGREWRITEAOF",
    "BGSAVE",
    "CLIENT",
    "COMMAND",
    "CONFIG",
    "DBSIZE",
    "DISCARD",
    "ECHO",
    "EXEC",
    "FAILOVER",
    "FLUSHALL",
    "FUNCTION",
    "HOTKEYS",
    "KEYS",
    "LASTSAVE",
    "MONITOR",
    "MULTI",
    "PING",
    "PSUBSCRIBE",
    "PUBLISH",
    "PUBSUB",
    "PUNSUBSCRIBE",
    "QUIT",
    "RANDOMKEY",
    "SAVE",
    "SCAN",
    "SCRIPT",
    "SELECT",
    "SENTINEL",
    "SHUTDOWN",
    "SLAVEOF",
    "SLOWLOG",
    "SUBSCRIBE",
    "TIME",
    "UNSUBSCRIBE",
    "UNWATCH",
    "WAITAOF",
    "FT._LIST",
    "FT.AGGREGATE",
    "FT.ALIASADD",
    "FT.ALIASDEL",
    "FT.ALIASLIST",
    "FT.ALIASUPDATE",
    "FT.ALTER",
    "FT.CONFIG",
    "FT.CREATE",
    "FT.CURSOR",
    "FT.DICTADD",
    "FT.DICTDEL",
    "FT.DICTDUMP",
    "FT.DROPINDEX",
    "FT.EXPLAIN",
    "FT.HYBRID",
    "FT.INFO",
    "FT.PROFILE",
    "FT.SEARCH",
    "FT.SPELLCHECK",
    "FT.SYNDUMP",
    "FT.SYNUPDATE",
    "FT.TAGVALS",
    "TS.MGET",
    "TS.MRANGE",
    "TS.MREVRANGE",
    "TS.QUERYINDEX",
    "TS.QUERYLABELS",
    "MIGRATE",
    "MOVE",
    "WATCH",
];

/// `KEYS_NOT_ROUTED_IN_CLUSTER`.
const KEYS_NOT_ROUTED_IN_CLUSTER: &[&str] = &["MIGRATE", "MOVE", "WATCH"];

/// `NOT_READ_FROM_REPLICAS`.
const NOT_READ_FROM_REPLICAS: &[&str] = &["TOUCH"];

/// `REPLICA_READS_TODO`.
const REPLICA_READS_TODO: &[&str] = &[
    "ARCOUNT",
    "ARGET",
    "ARGETRANGE",
    "ARGREP",
    "ARINFO",
    "ARLASTITEMS",
    "ARLEN",
    "ARMGET",
    "ARNEXT",
    "AROP",
    "ARSCAN",
    "BITFIELD_RO",
    "BITRANGEINTARRAY",
    "DIGEST",
    "DUMP",
    "EVALSHA_RO",
    "EVAL_RO",
    "EXPIRETIME",
    "FCALL_RO",
    "HEXPIRETIME",
    "HPEXPIRETIME",
    "HPTTL",
    "HRANDFIELD",
    "HTTL",
    "LCS",
    "PEXPIRETIME",
    "PTTL",
    "SDIFFCARD",
    "SEXPIRETIME",
    "SINTERCARD",
    "SMISMEMBER",
    "SORT_RO",
    "SPEXPIRETIME",
    "SPTTL",
    "STTL",
    "SUNIONCARD",
    "VCARD",
    "VDIM",
    "VEMB",
    "VGETATTR",
    "VINFO",
    "VLINKS",
    "VRANDMEMBER",
    "VRANGE",
    "VSIM",
    "XLEN",
    "XPENDING",
    "XRANGE",
    "XREAD",
    "XREVRANGE",
    "ZDIFF",
    "ZINTER",
    "ZINTERCARD",
    "ZMSCORE",
    "ZRANDMEMBER",
    "ZUNION",
    "BF.EXISTS",
    "BF.INFO",
    "BF.MEXISTS",
    "BF.SCANDUMP",
    "CMS.INFO",
    "CMS.QUERY",
    "CF.COUNT",
    "CF.EXISTS",
    "CF.INFO",
    "CF.MEXISTS",
    "CF.SCANDUMP",
    "JSON.ARRINDEX",
    "JSON.ARRLEN",
    "JSON.DEBUG",
    "JSON.GET",
    "JSON.MGET",
    "JSON.OBJKEYS",
    "JSON.OBJLEN",
    "JSON.RESP",
    "JSON.STRLEN",
    "JSON.TYPE",
    "FT.SUGGET",
    "FT.SUGLEN",
    "TDIGEST.BYRANK",
    "TDIGEST.BYREVRANK",
    "TDIGEST.CDF",
    "TDIGEST.INFO",
    "TDIGEST.MAX",
    "TDIGEST.MIN",
    "TDIGEST.QUANTILE",
    "TDIGEST.RANK",
    "TDIGEST.REVRANK",
    "TDIGEST.TRIMMED_MEAN",
    "TS.GET",
    "TS.INFO",
    "TS.NRANGE",
    "TS.NREVRANGE",
    "TS.RANGE",
    "TS.READ",
    "TS.REVRANGE",
    "TOPK.INFO",
    "TOPK.LIST",
    "TOPK.QUERY",
];

/// The commands without keys of `testCommandsWithKeysArePrefixable()`.
const KEYLESS: &[&str] = &[
    "ACL",
    "AUTH",
    "BGREWRITEAOF",
    "BGSAVE",
    "CLIENT",
    "COMMAND",
    "CONFIG",
    "DBSIZE",
    "DISCARD",
    "ECHO",
    "EXEC",
    "FAILOVER",
    "FLUSHALL",
    "FLUSHDB",
    "FUNCTION",
    "HOTKEYS",
    "INFO",
    "LASTSAVE",
    "MONITOR",
    "MULTI",
    "PING",
    "QUIT",
    "RANDOMKEY",
    "SAVE",
    "SCAN",
    "SCRIPT",
    "SELECT",
    "SENTINEL",
    "SHUTDOWN",
    "SLAVEOF",
    "SLOWLOG",
    "TIME",
    "UNWATCH",
    "WAITAOF",
    "FT.CONFIG",
    "FT._LIST",
    "TS.MGET",
    "TS.MRANGE",
    "TS.MREVRANGE",
    "TS.QUERYINDEX",
    "TS.QUERYLABELS",
];

/// The command of each class of `src/Command/Redis`, and the class's name.
fn commands() -> Vec<(String, Command)> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../parity/classes/predis/predis.tsv"
    );
    let ledger = fs::read_to_string(path).unwrap();
    let files = ledger.lines().filter_map(|line| {
        let file = line.split('\t').next()?;
        let file = file.strip_prefix("src/Command/Redis/")?;
        file.strip_suffix(".php")
    });
    let is_command = |file: &&str| {
        !["AbstractCommand/", "Utils/"]
            .iter()
            .any(|d| file.starts_with(d))
    };
    let commands = files.filter(is_command).filter_map(|file| {
        let class = format!("Predis\\Command\\Redis\\{}", file.replace('/', "\\"));
        let definition = Definition::by_class(&class)?;
        Some((class, Command::new(definition)))
    });
    let commands: Vec<_> = commands.collect();
    assert!(commands.len() > 300, "{}", commands.len());
    commands
}

fn ids() -> BTreeSet<String> {
    let ids = commands()
        .into_iter()
        .map(|(_, command)| command.id().to_owned());
    ids.collect()
}

fn set(ids: &[&str]) -> BTreeSet<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

/// The commands that redis-cluster sends somewhere, with how it finds
/// their keys.
fn handlers() -> BTreeMap<String, Handler> {
    let strategy = RedisStrategy::new();
    let ids = strategy.supported_commands().into_iter();
    let handler = |id: &str| (id.to_owned(), strategy.command_handler(id).unwrap());
    ids.map(handler).collect()
}

fn is_routed_by_key(handler: Option<&Handler>) -> bool {
    handler.is_some_and(|handler| !matches!(handler, Handler::FakeKey))
}

/// `$class->implementsInterface(PrefixableCommandInterface::class)`.
fn is_prefixable(command: &Command) -> bool {
    command.clone().prefix_keys(b"prefix:")
}

#[test]
fn testEveryCommandIsRoutedInClustersOrExempted() {
    let routed: BTreeSet<String> = handlers().into_keys().collect();
    let (ids, exempted) = (ids(), set(NOT_ROUTED_IN_CLUSTER));
    let known: BTreeSet<String> = &routed | &exempted;
    assert_eq!(BTreeSet::new(), &ids - &known);
    assert_eq!(BTreeSet::new(), &routed & &exempted);
    assert_eq!(BTreeSet::new(), &exempted - &ids);
}

#[test]
fn testCommandsRoutedByKeyArePrefixable() {
    let handlers = handlers();
    let missing = commands().into_iter().filter(|(_, command)| {
        is_routed_by_key(handlers.get(command.id())) && !is_prefixable(command)
    });
    let missing: Vec<String> = missing.map(|(class, _)| class).collect();
    assert_eq!(Vec::<String>::new(), missing);
}

#[test]
fn testCommandsWithKeysArePrefixable() {
    let missing = commands()
        .into_iter()
        .filter(|(_, command)| !is_prefixable(command) && !KEYLESS.contains(&command.id()));
    let missing: Vec<String> = missing.map(|(class, _)| class).collect();
    assert_eq!(Vec::<String>::new(), missing);
}

/// What the server knows about a command.
#[expect(clippy::struct_excessive_bools, reason = "the answers are independent")]
struct Info {
    has_keys: bool,
    is_read_only: bool,
    is_write: bool,
    has_subcommands: bool,
    is_prefixable: bool,
}

fn item(info: &PhpArray, index: i64) -> Option<&Value> {
    info.get(&Key::Int(index))
}

fn has_keys(info: &PhpArray) -> bool {
    matches!(item(info, 3), Some(Value::Int(first)) if *first > 0)
        || item(info, 8).is_some_and(Value::is_truthy)
}

/// `getServerCommandInfo()`; `None` without the server.
fn server_commands() -> Option<BTreeMap<String, Info>> {
    let (_lock, redis) = redis_8()?;
    let mut prefixable: BTreeMap<String, bool> = BTreeMap::new();
    for (_, command) in commands() {
        *prefixable.entry(command.id().to_owned()).or_insert(true) &= is_prefixable(&command);
    }
    let mut arguments: Vec<Value> = vec!["COMMAND".into(), "INFO".into()];
    arguments.extend(prefixable.keys().map(|id| Value::from(id.as_str())));
    let (replies, _) = redis.execute_raw(&arguments).unwrap();
    let replies = replies.as_array().expect("an array");
    let commands = prefixable.into_iter().zip(replies.values());
    let commands = commands.filter_map(|((id, is_prefixable), info)| {
        // null: not supported by this server.
        let info = info.as_array()?;
        let subcommands = item(info, 9).and_then(Value::as_array);
        let subcommands: Vec<&PhpArray> = subcommands
            .into_iter()
            .flat_map(PhpArray::values)
            .filter_map(Value::as_array)
            .collect();
        let flags = item(info, 2).and_then(Value::as_array).expect("the flags");
        let has_flag = |name: &str| {
            let mut flags = flags.values().filter_map(Value::to_php_string);
            flags.any(|flag| flag.as_bytes() == name.as_bytes())
        };
        let info = Info {
            has_keys: if subcommands.is_empty() {
                has_keys(info)
            } else {
                subcommands.iter().any(|info| has_keys(info))
            },
            is_read_only: has_flag("readonly"),
            is_write: has_flag("write"),
            has_subcommands: !subcommands.is_empty(),
            is_prefixable,
        };
        Some((id, info))
    });
    Some(commands.collect())
}

/// The ids of the commands for which `is_wrong`.
fn wrong(commands: &BTreeMap<String, Info>, is_wrong: impl Fn(&str, &Info) -> bool) -> Vec<&str> {
    let wrong = commands.iter().filter(|(id, info)| is_wrong(id, info));
    wrong.map(|(id, _)| id.as_str()).collect()
}

#[test]
fn testCommandsWithKeysAreRoutedByKeyAndPrefixable() {
    let Some(commands) = server_commands() else {
        return;
    };
    let handlers = handlers();
    let none = Vec::<&str>::new();
    let not_routed = wrong(&commands, |id, info| {
        info.has_keys
            && !is_routed_by_key(handlers.get(id))
            && !KEYS_NOT_ROUTED_IN_CLUSTER.contains(&id)
    });
    assert_eq!(none, not_routed);
    let routed_without_keys = wrong(&commands, |id, info| {
        !info.has_keys && is_routed_by_key(handlers.get(id))
    });
    assert_eq!(none, routed_without_keys);
    let not_prefixable = wrong(&commands, |_, info| info.has_keys && !info.is_prefixable);
    assert_eq!(none, not_prefixable);
}

#[test]
fn testReadOnlyCommandsAreReadFromReplicas() {
    let Some(commands) = server_commands() else {
        return;
    };
    let strategy = ReplicationStrategy::new();
    // These depend on the arguments.
    let checked = ["BITFIELD", "GEORADIUS", "GEORADIUSBYMEMBER"];
    let is_read = |id: &str| {
        let command = Command::raw(id, Vec::new());
        !checked.contains(&id) && strategy.is_read_operation(&command).unwrap_or(false)
    };
    let is_gap = |id: &str, info: &Info| {
        info.is_read_only && info.has_keys && !is_read(id) && !checked.contains(&id)
    };
    let is_checked =
        |id: &str, info: &Info| !info.has_subcommands && !NOT_READ_FROM_REPLICAS.contains(&id);
    let none = Vec::<&str>::new();
    let not_read = wrong(&commands, |id, info| {
        is_checked(id, info) && is_gap(id, info) && !REPLICA_READS_TODO.contains(&id)
    });
    assert_eq!(none, not_read);
    let still_listed = wrong(&commands, |id, info| {
        is_checked(id, info) && !is_gap(id, info) && REPLICA_READS_TODO.contains(&id)
    });
    assert_eq!(none, still_listed);
    let writes = wrong(&commands, |id, info| {
        is_checked(id, info) && info.is_write && is_read(id)
    });
    assert_eq!(none, writes);
}
