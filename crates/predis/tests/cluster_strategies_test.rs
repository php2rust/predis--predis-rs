//! The tests that `RedisStrategyTest` and `PredisStrategyTest` have in
//! common: the slots of the commands with other keys than the first one.
//!
//! Upstream: predis/predis tests/Predis/Cluster/RedisStrategyTest.php
//! Upstream: predis/predis tests/Predis/Cluster/PredisStrategyTest.php

use php2rs_compatibility_tools::value::json::decode_assoc;
use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::Command;
use php2rs_predis_predis::argument::{ByRadius, FromMember};
use php2rs_predis_predis::cluster::{Distributor as _, HashRing, PredisStrategy, RedisStrategy};
use rstest::rstest;

use crate::cluster_commands::expected_commands;
use crate::recording::{array, member};
use crate::support::vals;

/// `getClusterStrategy()`.
#[derive(Debug, Clone, Copy)]
enum Strategy {
    Redis,
    Predis,
}

use Strategy::{Predis, Redis};

impl Strategy {
    /// The one of Predis has one node, a mocked connection, which is an
    /// empty string.
    fn with_ring() -> PredisStrategy<HashRing<String>> {
        let mut strategy = PredisStrategy::<HashRing<String>>::default();
        strategy.distributor_mut().add(String::new(), None);
        strategy
    }

    fn slot(self, command: &Command) -> Option<i64> {
        match self {
            Redis => RedisStrategy::new().slot(command).map(i64::from),
            Predis => Self::with_ring().slot(command).unwrap().map(i64::from),
        }
    }

    fn slot_by_key(self, key: &str) -> i64 {
        match self {
            Redis => RedisStrategy::new().slot_by_key(key.as_bytes()).into(),
            Predis => Self::with_ring()
                .slot_by_key(key.as_bytes())
                .unwrap()
                .into(),
        }
    }

    /// The slot of the command that the factory makes, whose name has no
    /// points there.
    fn slot_of(self, id: &str, arguments: Vec<Value>) -> Option<i64> {
        let command = Command::create(&id.replace('.', ""), arguments).unwrap();
        assert_eq!(id, command.id());
        self.slot(&command)
    }

    /// Asserts that each command of `kind` has this slot with its
    /// arguments.
    #[track_caller]
    fn assert_slots(
        self,
        kind: &str,
        arguments: impl Fn(&str) -> Vec<Value>,
        expected: Option<&str>,
    ) {
        let commands = expected_commands(kind);
        assert_ne!(0, commands.len());
        let expected = expected.map(|key| self.slot_by_key(key));
        for id in commands {
            assert_eq!(expected, self.slot_of(id, arguments(id)), "{id}");
        }
    }
}

/// The arguments of a command in a table of JSON.
fn arguments_in(table: &str) -> impl Fn(&str) -> Vec<Value> + use<> {
    let table = decode_assoc(table.as_bytes(), 512, false).unwrap();
    move |id| {
        let arguments = member(array(&table), id);
        let arguments = arguments.unwrap_or_else(|| panic!("no arguments for {id}"));
        array(arguments).values().cloned().collect()
    }
}

/// `new FromMember('member'), new ByRadius(10, 'km')`.
fn radius() -> [Value; 2] {
    [
        Value::new_object(FromMember::new("member")),
        Value::new_object(ByRadius::new(10, "km").unwrap()),
    ]
}

#[rstest]
fn testKeysForStreamCommands(#[values(Redis, Predis)] strategy: Strategy) {
    let arguments = arguments_in(
        r#"{
            "XACKDEL": ["key", "group", "KEEPREF", ["1-1"]],
            "XCLAIM": ["key", "group", "consumer", 0, ["1-1"]],
            "XDELEX": ["key", "KEEPREF", ["1-1"]],
            "XNACK": ["key", "group", "silent", ["1-1"]],
            "XPENDING": ["key", "group"]
        }"#,
    );
    strategy.assert_slots("keys-stream", arguments, Some("key"));
}

#[rstest]
fn testKeysForStreamSubcommands(#[values(Redis, Predis)] strategy: Strategy) {
    let arguments = arguments_in(
        r#"{
            "XGROUP": ["CREATE", "key", "group", "$"],
            "XINFO": ["GROUPS", "key"],
            "BLESS": ["GET", "key"]
        }"#,
    );
    strategy.assert_slots("keys-stream-subcommand", arguments, Some("key"));
}

#[rstest]
fn testReturnsNullOnStreamSubcommandsWithoutKey(#[values(Redis, Predis)] strategy: Strategy) {
    strategy.assert_slots("keys-stream-subcommand", |_| vals!["HELP"], None);
}

fn stream_read(first: &str, second: &str) -> impl Fn(&str) -> Vec<Value> + use<> {
    arguments_in(&format!(
        r#"{{
            "XREAD": [null, null, ["{first}", "{second}"], "0", "0"],
            "XREADGROUP": ["group", "consumer", null, null, false, "{first}", "{second}", "0", "0"]
        }}"#,
    ))
}

#[rstest]
fn testKeysForStreamReadCommands(#[values(Redis, Predis)] strategy: Strategy) {
    let arguments = stream_read("{key}:1", "{key}:2");
    strategy.assert_slots("keys-stream-read", arguments, Some("{key}"));
}

#[rstest]
fn testReturnsNullOnStreamReadCommandsWithDifferentSlots(
    #[values(Redis, Predis)] strategy: Strategy,
) {
    strategy.assert_slots("keys-stream-read", stream_read("key:1", "key:2"), None);
}

#[rstest]
fn testKeysForStreamReadCommandsWithReservedNames(#[values(Redis, Predis)] strategy: Strategy) {
    let arguments = arguments_in(
        r#"{"XREADGROUP": ["streams", "streams", null, null, false, "key", "0"]}"#,
    )("XREADGROUP");
    let expected = Some(strategy.slot_by_key("key"));
    assert_eq!(expected, strategy.slot_of("XREADGROUP", arguments));
}

#[rstest]
fn testKeysForFirstTwoKeysCommands(#[values(Redis, Predis)] strategy: Strategy) {
    let arguments = |_: &str| vals!["{key}:source", "{key}:destination", "LEFT", "RIGHT"];
    strategy.assert_slots("keys-first-two", arguments, Some("{key}"));
}

#[rstest]
fn testReturnsNullOnFirstTwoKeysCommandsWithDifferentSlots(
    #[values(Redis, Predis)] strategy: Strategy,
) {
    let arguments = |_: &str| vals!["key:source", "key:destination", "LEFT", "RIGHT"];
    strategy.assert_slots("keys-first-two", arguments, None);
}

#[rstest]
fn testKeysForVectorSetCommands(#[values(Redis, Predis)] strategy: Strategy) {
    let arguments =
        arguments_in(r#"{"VADD": ["key", [1.0, 2.0], "element"], "VSIM": ["key", [1.0, 2.0]]}"#);
    strategy.assert_slots("keys-vector", arguments, Some("key"));
}

#[rstest]
fn testKeysForHimportCommand(#[values(Redis, Predis)] strategy: Strategy) {
    let set = vals!["SET", "{key}:1", "fieldset", "v1", "v2"];
    assert!(strategy.slot_of("HIMPORT", set).is_some());
    for arguments in [
        vals!["PREPARE", "fieldset", "f1", "f2"],
        vals!["DISCARD", "fieldset"],
        vals!["DISCARDALL"],
    ] {
        assert_eq!(None, strategy.slot_of("HIMPORT", arguments));
    }
}

/// `getMultipleKeysArguments()`.
fn multiple_keys(first: &str, second: &str) -> impl Fn(&str) -> Vec<Value> + use<> {
    let keys = format!(r#"["{first}", "{second}"]"#);
    let table = arguments_in(&format!(
        r#"{{
            "COPY": ["{first}", "{second}", -1, true],
            "LCS": ["{first}", "{second}", true],
            "MSETEX": [{{"{first}": "value1", "{second}": "value2"}}, "NX", "EX", 10],
            "LMPOP": [{keys}, "left", 2],
            "BLMPOP": [1, {keys}, "left", 2],
            "SDIFFCARD": [{keys}, 1],
            "SINTERCARD": [{keys}, 1],
            "SUNIONCARD": [{keys}],
            "ZDIFF": [{keys}, true],
            "ZDIFFSTORE": ["{first}", {keys}],
            "ZINTER": [{keys}, [1, 2], "sum", true],
            "ZINTERCARD": [{keys}, 1],
            "ZMPOP": [{keys}, "min", 2],
            "BZMPOP": [1, {keys}, "min", 2],
            "BZPOPMAX": [{keys}, 1],
            "BZPOPMIN": [{keys}, 1],
            "ZRANGESTORE": ["{first}", "{second}", 0, -1],
            "ZUNION": [{keys}, [1, 2], "sum", true],
            "FCALL": ["function", {keys}, "argument"],
            "FCALL_RO": ["function", {keys}, "argument"],
            "GEOSEARCHSTORE": ["{first}", "{second}"]
        }}"#,
    ));
    move |id| {
        let mut arguments = table(id);
        if id == "GEOSEARCHSTORE" {
            arguments.extend(radius());
        }
        arguments
    }
}

#[rstest]
fn testKeysForMultipleKeysCommands(#[values(Redis, Predis)] strategy: Strategy) {
    let arguments = multiple_keys("{key}:1", "{key}:2");
    strategy.assert_slots("keys-multiple", arguments, Some("{key}"));
}

#[rstest]
fn testReturnsNullOnMultipleKeysCommandsWithDifferentSlots(
    #[values(Redis, Predis)] strategy: Strategy,
) {
    strategy.assert_slots("keys-multiple", multiple_keys("key:1", "key:2"), None);
}

#[rstest]
fn testKeysForHashFieldCommands(#[values(Redis, Predis)] strategy: Strategy) {
    let arguments = arguments_in(
        r#"{
            "HEXPIRE": ["key", 60, ["field"]],
            "HEXPIREAT": ["key", 1893456000, ["field"]],
            "HPERSIST": ["key", ["field"]],
            "HPEXPIRE": ["key", 60000, ["field"]],
            "HPEXPIREAT": ["key", 1893456000000, ["field"]],
            "HTTL": ["key", ["field"]],
            "HPTTL": ["key", ["field"]],
            "HEXPIRETIME": ["key", ["field"]],
            "HPEXPIRETIME": ["key", ["field"]],
            "HGETEX": ["key", ["field"]],
            "HGETDEL": ["key", ["field"]]
        }"#,
    );
    strategy.assert_slots("keys-hash-field", arguments, Some("key"));
}

#[rstest]
fn testKeysForSetMemberCommands(#[values(Redis, Predis)] strategy: Strategy) {
    let arguments = arguments_in(
        r#"{
            "SADDEX": ["key", ["member"]],
            "SEXPIRE": ["key", 60, ["member"]],
            "SEXPIREAT": ["key", 1893456000, ["member"]],
            "SPEXPIRE": ["key", 60000, ["member"]],
            "SPEXPIREAT": ["key", 1893456000000, ["member"]],
            "STTL": ["key", ["member"]],
            "SPTTL": ["key", ["member"]],
            "SEXPIRETIME": ["key", ["member"]],
            "SPEXPIRETIME": ["key", ["member"]],
            "SPERSIST": ["key", ["member"]]
        }"#,
    );
    strategy.assert_slots("keys-set-member", arguments, Some("key"));
}

#[rstest]
fn testKeysForObjectSubcommand(#[values(Redis, Predis)] strategy: Strategy) {
    let slot = strategy.slot_of("OBJECT", vals!["ENCODING", "key"]);
    assert_eq!(Some(strategy.slot_by_key("key")), slot);
}

#[rstest]
fn testReturnsNullOnObjectSubcommandWithoutKey(#[values(Redis, Predis)] strategy: Strategy) {
    assert_eq!(None, strategy.slot_of("OBJECT", vals!["HELP"]));
}

#[rstest]
fn testKeysForFirstKeyCommandsWithArguments(#[values(Redis, Predis)] strategy: Strategy) {
    let table = arguments_in(
        r#"{"GETEX": ["key", "ex", 10], "HSETEX": ["key", {"field": "value"}], "GEOSEARCH": ["key"]}"#,
    );
    let arguments = |id: &str| {
        let mut arguments = table(id);
        if id == "GEOSEARCH" {
            arguments.extend(radius());
        }
        arguments
    };
    strategy.assert_slots("keys-first-with-arguments", arguments, Some("key"));
}

/// Without channels it is for the first node.
#[rstest]
fn testKeysForSUnsubscribeCommand(#[values(Redis, Predis)] strategy: Strategy) {
    for id in expected_commands("keys-sunsubscribe") {
        assert!(strategy.slot_of(id, Vec::new()).is_some(), "{id}");
    }
}

#[rstest]
fn testKeysForModuleCommands(#[values(Redis, Predis)] strategy: Strategy) {
    let table = decode_assoc(
        br#"{
            "TS.ADD": ["key", "*", 1.0],
            "TS.DECRBY": ["key", 1.0],
            "TS.INCRBY": ["key", 1.0],
            "TS.RANGE": ["key", "-", "+"],
            "TS.REVRANGE": ["key", "-", "+"],
            "FT.SUGADD": ["key", "string", 1.0],
            "FT.SUGGET": ["key", "prefix"]
        }"#,
        512,
        false,
    )
    .unwrap();
    let arguments = |id: &str| {
        let arguments = member(array(&table), id).map(array);
        arguments.map_or_else(
            || vals!["key"],
            |given: &PhpArray| given.values().cloned().collect(),
        )
    };
    strategy.assert_slots("keys-module", arguments, Some("key"));
}

/// `getModuleMultipleKeysArguments()`.
fn module_keys(first: &str, second: &str) -> impl Fn(&str) -> Vec<Value> + use<> {
    let keys = format!(r#"["{first}", "{second}"]"#);
    arguments_in(&format!(
        r#"{{
            "TS.CREATERULE": ["{first}", "{second}", "avg", 1000],
            "TS.DELETERULE": ["{first}", "{second}"],
            "TS.MADD": ["{first}", "*", 1.0, "{second}", "*", 2.0],
            "TS.NRANGE": [{keys}, "-", "+"],
            "TS.NREVRANGE": [{keys}, "-", "+"],
            "JSON.MGET": [{keys}, "$"],
            "JSON.MSET": ["{first}", "$", "1", "{second}", "$", "2"],
            "CMS.MERGE": ["{first}", ["{second}"]],
            "TDIGEST.MERGE": ["{first}", ["{second}"]]
        }}"#,
    ))
}

#[rstest]
fn testKeysForModuleMultipleKeysCommands(#[values(Redis, Predis)] strategy: Strategy) {
    let arguments = module_keys("{key}:1", "{key}:2");
    strategy.assert_slots("keys-module-multiple", arguments, Some("{key}"));
}

#[rstest]
fn testReturnsNullOnModuleMultipleKeysCommandsWithDifferentSlots(
    #[values(Redis, Predis)] strategy: Strategy,
) {
    strategy.assert_slots("keys-module-multiple", module_keys("key:1", "key:2"), None);
}

#[rstest]
fn testKeysForJsonDebugCommand(#[values(Redis, Predis)] strategy: Strategy) {
    let slot = strategy.slot_of("JSON.DEBUG", vals!["MEMORY", "key", "$"]);
    assert_eq!(Some(strategy.slot_by_key("key")), slot);
    assert_eq!(None, strategy.slot_of("JSON.DEBUG", vals!["HELP"]));
}

#[rstest]
fn testReturnsNullOnTimeSeriesCommandsQueryingAllKeys(
    #[values(Redis, Predis)] strategy: Strategy,
    #[values(
        "TS.MGET",
        "TS.MRANGE",
        "TS.MREVRANGE",
        "TS.QUERYINDEX",
        "TS.QUERYLABELS"
    )]
    id: &str,
) {
    let command = Command::raw(id, vals!["FILTER", "label=value"]);
    assert_eq!(None, strategy.slot(&command));
}
