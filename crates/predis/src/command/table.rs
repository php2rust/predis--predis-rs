//! The table of Predis' command classes: the id, `setArguments()` and
//! `parseResponse()` of each (`RedisFactory`).
//!
//! Upstream: predis/predis src/Command/Redis/APPEND.php src/Command/Redis/AUTH.php src/Command/Redis/BITCOUNT.php src/Command/Redis/BITFIELD.php src/Command/Redis/BITPOS.php src/Command/Redis/BLMOVE.php src/Command/Redis/BLMPOP.php src/Command/Redis/BRPOPLPUSH.php src/Command/Redis/BZMPOP.php src/Command/Redis/BZPOPMAX.php src/Command/Redis/BZPOPMIN.php src/Command/Redis/CLUSTER.php src/Command/Redis/COMMAND.php src/Command/Redis/DBSIZE.php src/Command/Redis/DECR.php src/Command/Redis/DECRBY.php src/Command/Redis/DEL.php src/Command/Redis/DISCARD.php src/Command/Redis/DUMP.php src/Command/Redis/ECHO_.php src/Command/Redis/EVALSHA.php src/Command/Redis/EVALSHA_RO.php src/Command/Redis/EVAL_.php src/Command/Redis/EVAL_RO.php src/Command/Redis/EXEC.php src/Command/Redis/EXISTS.php src/Command/Redis/EXPIRE.php src/Command/Redis/EXPIREAT.php src/Command/Redis/EXPIRETIME.php src/Command/Redis/FCALL.php src/Command/Redis/FLUSHALL.php src/Command/Redis/FLUSHDB.php src/Command/Redis/GEODIST.php src/Command/Redis/GEORADIUSBYMEMBER.php src/Command/Redis/GET.php src/Command/Redis/GETBIT.php src/Command/Redis/GETDEL.php src/Command/Redis/GETRANGE.php src/Command/Redis/GETSET.php src/Command/Redis/HDEL.php src/Command/Redis/HEXISTS.php src/Command/Redis/HEXPIREAT.php src/Command/Redis/HGET.php src/Command/Redis/HINCRBY.php src/Command/Redis/HINCRBYFLOAT.php src/Command/Redis/HKEYS.php src/Command/Redis/HLEN.php src/Command/Redis/HMGET.php src/Command/Redis/HPEXPIRE.php src/Command/Redis/HPEXPIREAT.php src/Command/Redis/HPEXPIRETIME.php src/Command/Redis/HPTTL.php src/Command/Redis/HSET.php src/Command/Redis/HSETNX.php src/Command/Redis/HSTRLEN.php src/Command/Redis/HVALS.php src/Command/Redis/INCR.php src/Command/Redis/INCRBY.php src/Command/Redis/INCRBYFLOAT.php src/Command/Redis/KEYS.php src/Command/Redis/LASTSAVE.php src/Command/Redis/LINDEX.php src/Command/Redis/LINSERT.php src/Command/Redis/LLEN.php src/Command/Redis/LMOVE.php src/Command/Redis/LPOP.php src/Command/Redis/LPUSH.php src/Command/Redis/LPUSHX.php src/Command/Redis/LRANGE.php src/Command/Redis/LREM.php src/Command/Redis/LSET.php src/Command/Redis/LTRIM.php src/Command/Redis/MGET.php src/Command/Redis/MONITOR.php src/Command/Redis/MOVE.php src/Command/Redis/MSETNX.php src/Command/Redis/MULTI.php src/Command/Redis/OBJECT_.php src/Command/Redis/PERSIST.php src/Command/Redis/PEXPIRE.php src/Command/Redis/PEXPIREAT.php src/Command/Redis/PEXPIRETIME.php src/Command/Redis/PFADD.php src/Command/Redis/PFCOUNT.php src/Command/Redis/PFMERGE.php src/Command/Redis/PING.php src/Command/Redis/PSETEX.php src/Command/Redis/PSUBSCRIBE.php src/Command/Redis/PTTL.php src/Command/Redis/PUBLISH.php src/Command/Redis/PUNSUBSCRIBE.php src/Command/Redis/QUIT.php src/Command/Redis/RENAME.php src/Command/Redis/RENAMENX.php src/Command/Redis/RESTORE.php src/Command/Redis/RPOP.php src/Command/Redis/RPOPLPUSH.php src/Command/Redis/RPUSH.php src/Command/Redis/RPUSHX.php src/Command/Redis/SADD.php src/Command/Redis/SAVE.php src/Command/Redis/SCARD.php src/Command/Redis/SCRIPT.php src/Command/Redis/SDIFF.php src/Command/Redis/SDIFFSTORE.php src/Command/Redis/SELECT.php src/Command/Redis/SETBIT.php src/Command/Redis/SETEX.php src/Command/Redis/SETNX.php src/Command/Redis/SETRANGE.php src/Command/Redis/SINTER.php src/Command/Redis/SINTERSTORE.php src/Command/Redis/SISMEMBER.php src/Command/Redis/SMEMBERS.php src/Command/Redis/SMISMEMBER.php src/Command/Redis/SMOVE.php src/Command/Redis/SPOP.php src/Command/Redis/SRANDMEMBER.php src/Command/Redis/SREM.php src/Command/Redis/STRLEN.php src/Command/Redis/SUBSCRIBE.php src/Command/Redis/SUBSTR.php src/Command/Redis/SUNION.php src/Command/Redis/SUNIONSTORE.php src/Command/Redis/TIME.php src/Command/Redis/TOUCH.php src/Command/Redis/TTL.php src/Command/Redis/UNSUBSCRIBE.php src/Command/Redis/UNWATCH.php src/Command/Redis/WAITAOF.php src/Command/Redis/XDEL.php src/Command/Redis/XLEN.php src/Command/Redis/XREVRANGE.php src/Command/Redis/ZCARD.php src/Command/Redis/ZCOUNT.php src/Command/Redis/ZDIFFSTORE.php src/Command/Redis/ZINCRBY.php src/Command/Redis/ZINTER.php src/Command/Redis/ZINTERSTORE.php src/Command/Redis/ZLEXCOUNT.php src/Command/Redis/ZMSCORE.php src/Command/Redis/ZRANDMEMBER.php src/Command/Redis/ZRANK.php src/Command/Redis/ZREM.php src/Command/Redis/ZREMRANGEBYLEX.php src/Command/Redis/ZREMRANGEBYRANK.php src/Command/Redis/ZREMRANGEBYSCORE.php src/Command/Redis/ZREVRANGE.php src/Command/Redis/ZREVRANGEBYLEX.php src/Command/Redis/ZREVRANGEBYSCORE.php src/Command/Redis/ZREVRANK.php src/Command/Redis/ZSCORE.php src/Command/Redis/ZUNION.php
//! Upstream: predis/predis src/Command/Redis/BloomFilter/BFADD.php src/Command/Redis/BloomFilter/BFEXISTS.php src/Command/Redis/BloomFilter/BFLOADCHUNK.php src/Command/Redis/BloomFilter/BFMADD.php src/Command/Redis/BloomFilter/BFMEXISTS.php src/Command/Redis/BloomFilter/BFSCANDUMP.php src/Command/Redis/CountMinSketch/CMSINCRBY.php src/Command/Redis/CountMinSketch/CMSINITBYDIM.php src/Command/Redis/CountMinSketch/CMSINITBYPROB.php src/Command/Redis/CountMinSketch/CMSQUERY.php src/Command/Redis/CuckooFilter/CFADD.php src/Command/Redis/CuckooFilter/CFADDNX.php src/Command/Redis/CuckooFilter/CFCOUNT.php src/Command/Redis/CuckooFilter/CFDEL.php src/Command/Redis/CuckooFilter/CFEXISTS.php src/Command/Redis/CuckooFilter/CFINSERTNX.php src/Command/Redis/CuckooFilter/CFLOADCHUNK.php src/Command/Redis/CuckooFilter/CFMEXISTS.php src/Command/Redis/CuckooFilter/CFSCANDUMP.php src/Command/Redis/Json/JSONARRAPPEND.php src/Command/Redis/Json/JSONARRINDEX.php src/Command/Redis/Json/JSONARRINSERT.php src/Command/Redis/Json/JSONARRLEN.php src/Command/Redis/Json/JSONARRPOP.php src/Command/Redis/Json/JSONARRTRIM.php src/Command/Redis/Json/JSONCLEAR.php src/Command/Redis/Json/JSONDEBUG.php src/Command/Redis/Json/JSONDEL.php src/Command/Redis/Json/JSONFORGET.php src/Command/Redis/Json/JSONMERGE.php src/Command/Redis/Json/JSONMSET.php src/Command/Redis/Json/JSONNUMINCRBY.php src/Command/Redis/Json/JSONOBJKEYS.php src/Command/Redis/Json/JSONOBJLEN.php src/Command/Redis/Json/JSONRESP.php src/Command/Redis/Json/JSONSTRAPPEND.php src/Command/Redis/Json/JSONSTRLEN.php src/Command/Redis/Json/JSONTOGGLE.php src/Command/Redis/Json/JSONTYPE.php src/Command/Redis/TDigest/TDIGESTADD.php src/Command/Redis/TDigest/TDIGESTRANK.php src/Command/Redis/TDigest/TDIGESTRESET.php src/Command/Redis/TDigest/TDIGESTREVRANK.php src/Command/Redis/TopK/TOPKADD.php src/Command/Redis/TopK/TOPKINCRBY.php src/Command/Redis/TopK/TOPKQUERY.php
//! Upstream: predis/predis src/Command/Redis/Search/FTALIASADD.php src/Command/Redis/Search/FTALIASDEL.php src/Command/Redis/Search/FTALIASUPDATE.php src/Command/Redis/Search/FTCONFIG.php src/Command/Redis/Search/FTDICTADD.php src/Command/Redis/Search/FTDICTDEL.php src/Command/Redis/Search/FTDICTDUMP.php src/Command/Redis/Search/FTINFO.php src/Command/Redis/Search/FTSUGDEL.php src/Command/Redis/Search/FTSUGLEN.php src/Command/Redis/Search/FTSYNDUMP.php src/Command/Redis/Search/FTTAGVALS.php src/Command/Redis/Search/FT_LIST.php src/Command/Redis/TimeSeries/TSDEL.php src/Command/Redis/TimeSeries/TSDELETERULE.php src/Command/Redis/TimeSeries/TSMADD.php src/Command/Redis/TimeSeries/TSQUERYINDEX.php
//! Upstream: predis/predis src/Command/Redis/ARCOUNT.php src/Command/Redis/ARGET.php src/Command/Redis/ARGETRANGE.php src/Command/Redis/ARLEN.php src/Command/Redis/ARNEXT.php src/Command/Redis/ARSEEK.php src/Command/Redis/DELEX.php src/Command/Redis/DIGEST.php src/Command/Redis/SEXPIREAT.php src/Command/Redis/SEXPIRETIME.php src/Command/Redis/SPERSIST.php src/Command/Redis/SPEXPIRE.php src/Command/Redis/SPEXPIREAT.php src/Command/Redis/SPEXPIRETIME.php src/Command/Redis/SPTTL.php src/Command/Redis/SPUBLISH.php src/Command/Redis/SSUBSCRIBE.php src/Command/Redis/SUNSUBSCRIBE.php src/Command/Redis/Search/FTALIASLIST.php src/Command/Redis/TimeSeries/TSNREVRANGE.php src/Command/Redis/UNLINK.php src/Command/Redis/VCARD.php src/Command/Redis/VDIM.php src/Command/Redis/VRANGE.php src/Command/Redis/XACK.php

#![expect(clippy::doc_markdown, reason = "the upstream paths are not code")]

use php2rs_compatibility_tools::value::{PhpArray, Value};

use super::keys::{self, PrefixKeys};
use super::traits::{self, Arguments};
use super::{filters, modules, replies};
use crate::exception::Exception;

/// `parseResponse()`: it is given the arguments of the command too.
type Parser = fn(&PhpArray, Value) -> Result<Value, Exception>;

/// What `setArguments()` keeps in a property of the command.
type Flag = fn(&PhpArray) -> Option<bool>;

/// A command class: its name and what makes it differ from
/// `Predis\Command\Command`. A factory can be given another one
/// (`RedisFactory::define()`).
#[derive(Debug, Clone, Copy)]
pub struct Definition {
    /// The class name, if it is not upstream's for the id.
    class: Option<&'static str>,
    /// `getId()`.
    pub(super) id: &'static str,
    /// `setArguments()`.
    pub(super) filter: fn(PhpArray) -> Arguments,
    /// `parseResponse()`, of a command with these arguments.
    pub(super) parser: Parser,
    /// `parseResp3Response()`.
    pub(super) resp3_parser: Parser,
    /// What `setArguments()` reads from the arguments given to it, and the
    /// `parseResponse()` when it is true. `None`: the flag stays.
    pub(super) flag: Option<(Flag, Parser)>,
    /// `prefixKeys()` of a `PrefixableCommand`.
    pub(super) keys: Option<PrefixKeys>,
    /// `getScript()` and `getKeysCount()` of a `ScriptCommand`.
    pub(super) script: Option<(&'static str, i64)>,
}

/// A command of upstream that sends its arguments and gives its reply as
/// they are.
const fn command(id: &'static str) -> Definition {
    Definition {
        class: None,
        id,
        filter: filters::as_given,
        parser: replies::as_is,
        resp3_parser: replies::as_is,
        flag: None,
        keys: None,
        script: None,
    }
}

const RAW_COMMAND: &str = "Predis\\Command\\RawCommand";

impl Definition {
    /// `class $class extends Command`, with the id `$id`: it sends its
    /// arguments and gives its reply as they are.
    pub const fn new(class: &'static str, id: &'static str) -> Self {
        Self {
            class: Some(class),
            ..command(id)
        }
    }

    /// `class $class extends ScriptCommand`: `script` is the Lua script
    /// (`getScript()`), and `keys_count` how many of the arguments are
    /// keys (`getKeysCount()`): a negative number is for all but the last
    /// ones.
    pub const fn script(class: &'static str, script: &'static str, keys_count: i64) -> Self {
        Self {
            script: Some((script, keys_count)),
            ..Self::new(class, "EVALSHA")
        }
    }

    /// The class with this `setArguments()`.
    #[must_use]
    pub const fn filter(self, filter: fn(PhpArray) -> Arguments) -> Self {
        Self { filter, ..self }
    }

    /// The class with this `parseResponse()`; it is given the command's
    /// arguments too.
    #[must_use]
    pub const fn parser(self, parser: fn(&PhpArray, Value) -> Result<Value, Exception>) -> Self {
        Self { parser, ..self }
    }

    /// The class with this `parseResp3Response()`, for a connection with
    /// the protocol 3.
    #[must_use]
    pub const fn resp3_parser(
        self,
        resp3_parser: fn(&PhpArray, Value) -> Result<Value, Exception>,
    ) -> Self {
        Self {
            resp3_parser,
            ..self
        }
    }

    /// The class whose `parseResp3Response()` calls `parseResponse()`.
    const fn both_parsers(self, parser: Parser) -> Self {
        self.parser(parser).resp3_parser(parser)
    }

    /// The class with another `parseResponse()` when `flag` is true for
    /// the arguments given to `setArguments()`.
    const fn when(self, flag: Flag, parser: Parser) -> Self {
        Self {
            flag: Some((flag, parser)),
            ..self
        }
    }

    /// `class $class extends PrefixableCommand`, with this
    /// `prefixKeys()`, such as [`keys::first`].
    #[must_use]
    pub const fn keys(self, keys: PrefixKeys) -> Self {
        Self {
            keys: Some(keys),
            ..self
        }
    }

    /// The name of the class.
    pub fn class(&self) -> String {
        if let Some(class) = self.class {
            return class.to_owned();
        }
        let name = match self.id {
            "ECHO" => "ECHO_",
            "EVAL" => "EVAL_",
            "FUNCTION" => "FUNCTIONS",
            "OBJECT" => "OBJECT_",
            id => &id.replace('.', ""),
        };
        let module = self
            .id
            .contains('.')
            .then(|| modules::of(name))
            .flatten()
            .map_or_default(|module| format!("{module}\\"));
        format!("Predis\\Command\\Redis\\{module}{name}")
    }

    /// The class of Predis with this name, such as
    /// `Predis\Command\Redis\GET`; `None` for another one.
    pub fn by_class(name: &str) -> Option<Self> {
        let name = name.trim_start_matches('\\');
        if name.eq_ignore_ascii_case(RAW_COMMAND) {
            return Some(Self::new(RAW_COMMAND, ""));
        }
        let mut commands = COMMANDS.iter();
        commands
            .find(|command| command.class().eq_ignore_ascii_case(name))
            .copied()
    }

    /// `RedisFactory::resolve($commandID)`: the class for `name` (upper
    /// case). The name of a class is its id without the dot (`JSONGET` for
    /// `JSON.GET`).
    pub(super) fn find(name: &str) -> Option<Self> {
        let name = match name {
            // names that are PHP keywords: the classes have others
            "ECHO_" => "ECHO",
            "EVAL_" => "EVAL",
            "FUNCTIONS" => "FUNCTION",
            "OBJECT_" => "OBJECT",
            // the only id with a dot that the factory knows
            "TS.READ" => "TSREAD",
            name => name,
        };
        COMMANDS
            .iter()
            .find(|command| {
                let mut id = command.id.bytes().filter(|&byte| byte != b'.');
                command.class.map_or_else(
                    || id.by_ref().eq(name.bytes()),
                    |class| class.ends_with(&format!("\\{name}")),
                )
            })
            .copied()
    }
}

/// The commands, by id.
pub(super) const COMMANDS: &[Definition] = &[
    command("ACL").parser(replies::acl),
    command("APPEND").keys(keys::first),
    command("ARCOUNT").keys(keys::first),
    command("ARDEL")
        .keys(keys::first)
        .filter(filters::normalize_variadic),
    command("ARDELRANGE")
        .keys(keys::first)
        .filter(filters::ardelrange),
    command("ARGET").keys(keys::first),
    command("ARGETRANGE").keys(keys::first),
    command("ARGREP").keys(keys::first).filter(filters::argrep),
    command("ARINFO")
        .keys(keys::first)
        .filter(filters::arinfo)
        .parser(replies::dictionary),
    command("ARINSERT")
        .keys(keys::first)
        .filter(filters::normalize_variadic),
    command("ARLASTITEMS")
        .keys(keys::first)
        .filter(filters::arlastitems),
    command("ARLEN").keys(keys::first),
    command("ARMGET")
        .keys(keys::first)
        .filter(filters::normalize_variadic),
    command("ARMSET").keys(keys::first).filter(filters::armset),
    command("ARNEXT").keys(keys::first),
    command("AROP").keys(keys::first).filter(filters::arop),
    command("ARRING")
        .keys(keys::first)
        .filter(filters::index_and_values),
    command("ARSCAN").keys(keys::first).filter(filters::arscan),
    command("ARSEEK").keys(keys::first),
    command("ARSET")
        .keys(keys::first)
        .filter(filters::index_and_values),
    command("AUTH"),
    command("BGREWRITEAOF").parser(replies::bgrewriteaof),
    command("BGSAVE").parser(replies::bgsave),
    command("BITCOUNT")
        .keys(keys::first)
        .filter(traits::bit_byte),
    command("BITFIELD").keys(keys::first),
    command("BITFIELD_RO")
        .keys(keys::first)
        .filter(filters::bitfield_ro),
    command("BITOP")
        .keys(keys::skipping_first)
        .filter(filters::bitop),
    command("BITPOS").keys(keys::first).filter(traits::bit_byte),
    command("BITRANGEINTARRAY")
        .keys(keys::first)
        .filter(filters::bitrangeintarray),
    command("BLESS").keys(keys::bless).filter(filters::bless),
    command("BLMOVE").keys(keys::first_two),
    command("BLMOVEM")
        .keys(keys::first_two)
        .filter(filters::blmovem),
    command("BLMPOP")
        .keys(keys::numkeys_1)
        .filter(filters::blmpop)
        .both_parsers(replies::lmpop),
    command("BLPOP")
        .keys(keys::skipping_last)
        .filter(filters::blpop),
    command("BRPOP")
        .keys(keys::skipping_last)
        .filter(filters::blpop),
    command("BRPOPLPUSH").keys(keys::skipping_last),
    command("BZMOVE")
        .keys(keys::first_two)
        .filter(filters::bzmove)
        .both_parsers(replies::zmove),
    command("BZMPOP")
        .keys(keys::numkeys_1)
        .filter(filters::bzmpop)
        .both_parsers(replies::zmpop),
    command("BZPOPMAX")
        .keys(keys::skipping_last)
        .filter(filters::bzpop)
        .both_parsers(replies::bzpop),
    command("BZPOPMIN")
        .keys(keys::skipping_last)
        .filter(filters::bzpop)
        .both_parsers(replies::bzpop),
    command("CLIENT")
        .filter(filters::client)
        .both_parsers(replies::client),
    command("CLUSTER").keys(keys::cluster),
    command("COMMAND").parser(replies::flat_lists),
    command("CONFIG").parser(replies::config),
    command("COPY").keys(keys::first_two).filter(filters::copy),
    command("DBSIZE"),
    command("DECR").keys(keys::first),
    command("DECRBY").keys(keys::first),
    command("DEL")
        .keys(keys::all)
        .filter(filters::normalize_arguments),
    command("DELEX").keys(keys::first),
    command("DIGEST").keys(keys::first),
    command("DISCARD"),
    command("DUMP").keys(keys::first),
    command("ECHO"),
    command("EVALSHA").keys(keys::numkeys_1),
    command("EVALSHA_RO")
        .keys(keys::numkeys_1)
        .filter(filters::keys_1),
    command("EVAL").keys(keys::numkeys_1),
    command("EVAL_RO")
        .keys(keys::numkeys_1)
        .filter(filters::keys_1),
    command("EXEC"),
    command("EXISTS").keys(keys::all),
    command("EXPIRE")
        .keys(keys::first)
        .filter(traits::expire_options),
    command("EXPIREAT")
        .keys(keys::first)
        .filter(traits::expire_options),
    command("EXPIRETIME").keys(keys::first),
    command("FAILOVER").filter(filters::failover),
    command("FCALL")
        .keys(keys::numkeys_1)
        .filter(filters::keys_1),
    command("FCALL_RO")
        .keys(keys::numkeys_1)
        .filter(filters::fcall_ro),
    command("FLUSHALL"),
    command("FLUSHDB"),
    command("FUNCTION")
        .filter(filters::function)
        .parser(replies::flat_lists),
    command("GEOADD").keys(keys::first).filter(filters::geoadd),
    command("GEODIST").keys(keys::first),
    command("GEOHASH")
        .keys(keys::first)
        .filter(filters::normalize_variadic),
    command("GEOPOS")
        .keys(keys::first)
        .filter(filters::normalize_variadic),
    command("GEORADIUS")
        .keys(keys::georadius)
        .filter(filters::georadius),
    command("GEORADIUSBYMEMBER")
        .keys(keys::georadius_by_member)
        .filter(filters::georadius),
    command("GEOSEARCH")
        .keys(keys::first)
        .filter(filters::geosearch)
        .parser(replies::geosearch),
    command("GEOSEARCHSTORE")
        .keys(keys::first_two)
        .filter(filters::geosearchstore),
    command("GET").keys(keys::first),
    command("GETBIT").keys(keys::first),
    command("GETDEL").keys(keys::first),
    command("GETEX").keys(keys::first).filter(filters::getex),
    command("GETRANGE").keys(keys::first),
    command("GETSET").keys(keys::first),
    command("HDEL")
        .keys(keys::first)
        .filter(filters::normalize_variadic),
    command("HEXISTS").keys(keys::first),
    command("HEXPIRE")
        .keys(keys::first)
        .filter(filters::hexpire),
    command("HEXPIREAT")
        .keys(keys::first)
        .filter(filters::hexpire),
    command("HEXPIRETIME")
        .keys(keys::first)
        .filter(filters::hash_fields),
    command("HGET").keys(keys::first),
    command("HGETALL")
        .keys(keys::first)
        .parser(replies::hgetall),
    command("HGETDEL")
        .keys(keys::first)
        .filter(filters::hash_fields),
    command("HGETEX").keys(keys::first).filter(filters::hgetex),
    command("HIMPORT")
        .keys(keys::himport)
        .filter(filters::himport),
    command("HINCRBY").keys(keys::first),
    command("HINCRBYFLOAT").keys(keys::first),
    command("HKEYS").keys(keys::first),
    command("HLEN").keys(keys::first),
    command("HMGET")
        .keys(keys::first)
        .filter(filters::normalize_variadic),
    command("HMSET").keys(keys::first).filter(filters::hmset),
    command("HOTKEYS")
        .filter(filters::hotkeys)
        .parser(replies::hotkeys),
    command("HPERSIST")
        .keys(keys::first)
        .filter(filters::hash_fields),
    command("HPEXPIRE")
        .keys(keys::first)
        .filter(filters::hexpire),
    command("HPEXPIREAT")
        .keys(keys::first)
        .filter(filters::hexpire),
    command("HPEXPIRETIME")
        .keys(keys::first)
        .filter(filters::hash_fields),
    command("HPTTL")
        .keys(keys::first)
        .filter(filters::hash_fields),
    command("HRANDFIELD")
        .keys(keys::first)
        .filter(filters::hrandfield)
        .parser(replies::hrandfield),
    command("HSCAN")
        .keys(keys::first)
        .filter(filters::hscan)
        .both_parsers(replies::hscan),
    command("HSET").keys(keys::first),
    command("HSETEX").keys(keys::first).filter(filters::hsetex),
    command("HSETNX").keys(keys::first),
    command("HSTRLEN").keys(keys::first),
    command("HTTL")
        .keys(keys::first)
        .filter(filters::hash_fields),
    command("HVALS").keys(keys::first),
    command("INCR").keys(keys::first),
    command("INCRBY").keys(keys::first),
    command("INCRBYFLOAT").keys(keys::first),
    command("INCREX")
        .keys(keys::first)
        .filter(filters::increx)
        .parser(replies::increx),
    command("INFO").both_parsers(replies::info),
    command("KEYS").keys(keys::first),
    command("LASTSAVE"),
    command("LCS")
        .keys(keys::first_two)
        .filter(filters::lcs)
        .parser(replies::lcs),
    command("LINDEX").keys(keys::first),
    command("LINSERT").keys(keys::first),
    command("LLEN").keys(keys::first),
    command("LMOVE").keys(keys::first_two),
    command("LMOVEM")
        .keys(keys::first_two)
        .filter(filters::lmovem),
    command("LMPOP")
        .keys(keys::numkeys_0)
        .filter(filters::lmpop)
        .both_parsers(replies::lmpop),
    command("LPOP").keys(keys::first),
    command("LPUSH")
        .keys(keys::first)
        .filter(filters::normalize_variadic),
    command("LPUSHX")
        .keys(keys::first)
        .filter(filters::normalize_variadic),
    command("LRANGE").keys(keys::first),
    command("LREM").keys(keys::first),
    command("LSET").keys(keys::first),
    command("LTRIM").keys(keys::first),
    command("MGET")
        .keys(keys::all)
        .filter(filters::normalize_arguments),
    command("MIGRATE")
        .keys(keys::migrate)
        .filter(filters::migrate),
    command("MONITOR"),
    command("MOVE").keys(keys::first),
    command("MSET")
        .keys(keys::interleaved)
        .filter(filters::mset),
    command("MSETEX").keys(keys::msetex).filter(filters::msetex),
    command("MSETNX")
        .keys(keys::interleaved)
        .filter(filters::mset),
    command("MULTI"),
    command("OBJECT").keys(keys::object),
    command("PERSIST").keys(keys::first),
    command("PEXPIRE").keys(keys::first),
    command("PEXPIREAT").keys(keys::first),
    command("PEXPIRETIME").keys(keys::first),
    command("PFADD")
        .keys(keys::first)
        .filter(filters::normalize_variadic),
    command("PFCOUNT")
        .keys(keys::all)
        .filter(filters::normalize_arguments),
    command("PFMERGE")
        .keys(keys::all)
        .filter(filters::normalize_arguments),
    command("PING"),
    command("PSETEX").keys(keys::first),
    command("PSUBSCRIBE")
        .keys(keys::all)
        .filter(filters::normalize_arguments),
    command("PTTL").keys(keys::first),
    command("PUBLISH").keys(keys::first),
    command("PUBSUB").keys(keys::pubsub).parser(replies::pubsub),
    command("PUNSUBSCRIBE")
        .keys(keys::all)
        .filter(filters::normalize_arguments),
    command("QUIT"),
    command("RANDOMKEY").parser(replies::randomkey),
    command("RENAME").keys(keys::all),
    command("RENAMENX").keys(keys::all),
    command("RESTORE").keys(keys::first),
    command("RPOP").keys(keys::first),
    command("RPOPLPUSH").keys(keys::all),
    command("RPUSH")
        .keys(keys::first)
        .filter(filters::normalize_variadic),
    command("RPUSHX")
        .keys(keys::first)
        .filter(filters::normalize_variadic),
    command("SADD")
        .keys(keys::first)
        .filter(filters::normalize_variadic),
    command("SADDEX").keys(keys::first).filter(filters::saddex),
    command("SAVE"),
    command("SCAN").filter(filters::scan_database),
    command("SCARD").keys(keys::first),
    command("SCRIPT"),
    command("SDIFF")
        .keys(keys::all)
        .filter(filters::normalize_arguments),
    command("SDIFFCARD")
        .keys(keys::numkeys_0)
        .filter(filters::sintercard),
    command("SDIFFSTORE")
        .keys(keys::all)
        .filter(filters::normalize_variadic),
    command("SELECT"),
    command("SENTINEL").parser(replies::sentinel),
    command("SET").keys(keys::first).filter(filters::set),
    command("SETBIT").keys(keys::first),
    command("SETEX").keys(keys::first),
    command("SETNX").keys(keys::first),
    command("SETRANGE").keys(keys::first),
    command("SEXPIRE")
        .keys(keys::first)
        .filter(filters::sexpire),
    command("SEXPIREAT")
        .keys(keys::first)
        .filter(filters::sexpire),
    command("SEXPIRETIME")
        .keys(keys::first)
        .filter(filters::set_members),
    command("SHUTDOWN").filter(filters::shutdown),
    command("SINTER")
        .keys(keys::all)
        .filter(filters::normalize_arguments),
    command("SINTERCARD")
        .keys(keys::numkeys_0)
        .filter(filters::sintercard),
    command("SINTERSTORE")
        .keys(keys::all)
        .filter(filters::normalize_variadic),
    command("SISMEMBER").keys(keys::first),
    command("SLAVEOF").filter(filters::slaveof),
    command("SLOWLOG").both_parsers(replies::slowlog),
    command("SMEMBERS").keys(keys::first),
    command("SMISMEMBER").keys(keys::first),
    command("SMOVE").keys(keys::skipping_last),
    command("SORT").keys(keys::sort).filter(filters::sort),
    command("SORT_RO")
        .keys(keys::sort_ro)
        .filter(filters::sort_ro),
    command("SPERSIST")
        .keys(keys::first)
        .filter(filters::set_members),
    command("SPEXPIRE")
        .keys(keys::first)
        .filter(filters::sexpire),
    command("SPEXPIREAT")
        .keys(keys::first)
        .filter(filters::sexpire),
    command("SPEXPIRETIME")
        .keys(keys::first)
        .filter(filters::set_members),
    command("SPOP").keys(keys::first),
    command("SPTTL")
        .keys(keys::first)
        .filter(filters::set_members),
    command("SPUBLISH").keys(keys::first),
    command("SRANDMEMBER").keys(keys::first),
    command("SREM")
        .keys(keys::first)
        .filter(filters::normalize_variadic),
    command("SSCAN").keys(keys::first).filter(filters::scan_key),
    command("SSUBSCRIBE").keys(keys::all),
    command("STRLEN").keys(keys::first),
    command("STTL")
        .keys(keys::first)
        .filter(filters::set_members),
    command("SUBSCRIBE")
        .keys(keys::all)
        .filter(filters::normalize_arguments),
    command("SUBSTR").keys(keys::first),
    command("SUNION")
        .keys(keys::all)
        .filter(filters::normalize_arguments),
    command("SUNIONCARD")
        .keys(keys::numkeys_0)
        .filter(filters::sunioncard),
    command("SUNIONSTORE")
        .keys(keys::all)
        .filter(filters::normalize_variadic),
    command("SUNSUBSCRIBE").keys(keys::all),
    command("TIME"),
    command("TOUCH")
        .keys(keys::all)
        .filter(filters::normalize_arguments),
    command("TTL").keys(keys::first),
    command("TYPE").keys(keys::first).parser(replies::type_),
    command("UNLINK")
        .keys(keys::all)
        .filter(filters::normalize_arguments),
    command("UNSUBSCRIBE")
        .keys(keys::all)
        .filter(filters::normalize_arguments),
    command("UNWATCH"),
    command("VADD")
        .keys(keys::first)
        .filter(filters::vadd)
        .parser(replies::boolean),
    command("VCARD").keys(keys::first),
    command("VDIM").keys(keys::first),
    command("VEMB")
        .keys(keys::first)
        .filter(filters::vemb)
        .parser(replies::vemb)
        .when(filters::vemb_raw, replies::vemb_raw),
    command("VGETATTR")
        .keys(keys::first)
        .filter(filters::vgetattr)
        .both_parsers(replies::vgetattr)
        .when(filters::last_boolean, replies::as_is),
    command("VINFO")
        .keys(keys::first)
        .parser(replies::dictionary),
    command("VLINKS")
        .keys(keys::first)
        .filter(filters::vlinks)
        .when(filters::last_boolean, replies::vlinks_scores),
    command("VRANDMEMBER")
        .keys(keys::first)
        .filter(filters::vrandmember),
    command("VRANGE").keys(keys::first),
    command("VREM").keys(keys::first).parser(replies::boolean),
    command("VSETATTR")
        .keys(keys::first)
        .filter(filters::vsetattr)
        .parser(replies::boolean),
    command("VSIM")
        .keys(keys::first)
        .filter(filters::vsim)
        .when(filters::vsim_scores, replies::vsim_scores),
    command("WAITAOF"),
    command("WATCH").keys(keys::all).filter(filters::watch),
    command("XACK").keys(keys::first),
    command("XACKDEL")
        .keys(keys::first)
        .filter(filters::xackdel),
    command("XADD").keys(keys::first).filter(filters::xadd),
    command("XAUTOCLAIM")
        .keys(keys::first)
        .filter(filters::xautoclaim),
    command("XCFGSET")
        .keys(keys::first)
        .filter(filters::xcfgset),
    command("XCLAIM")
        .keys(keys::first)
        .filter(filters::xclaim)
        .both_parsers(replies::xclaim),
    command("XDEL")
        .keys(keys::first)
        .filter(filters::normalize_variadic),
    command("XDELEX").keys(keys::first).filter(filters::xdelex),
    command("XGROUP").keys(keys::second).filter(filters::xgroup),
    command("XINFO")
        .keys(keys::xinfo)
        .filter(filters::xinfo)
        .parser(replies::xinfo)
        .resp3_parser(replies::xinfo_resp3),
    command("XLEN").keys(keys::first),
    command("XNACK").keys(keys::first).filter(filters::xnack),
    command("XPENDING")
        .keys(keys::first)
        .filter(filters::xpending)
        .both_parsers(replies::xpending),
    command("XRANGE")
        .keys(keys::first)
        .filter(filters::xrange)
        .both_parsers(replies::xrange),
    command("XREAD")
        .keys(keys::streams)
        .filter(filters::xread)
        .parser(replies::xread),
    command("XREADGROUP")
        .keys(keys::streams)
        .filter(filters::xreadgroup)
        .parser(replies::map_to_pairs),
    Definition::new("Predis\\Command\\Redis\\XREADGROUP_CLAIM", "XREADGROUP")
        .keys(keys::streams)
        .filter(filters::xreadgroup_claim)
        .parser(replies::map_to_pairs),
    Definition::new("Predis\\Command\\Redis\\XREAD_V4", "XREAD")
        .keys(keys::streams)
        .filter(filters::xread_v4)
        .parser(replies::xread),
    command("XREVRANGE")
        .keys(keys::first)
        .filter(filters::xrange)
        .both_parsers(replies::xrange),
    command("XSETID").keys(keys::first).filter(filters::xsetid),
    command("XTRIM").keys(keys::first).filter(filters::xtrim),
    command("ZADD").keys(keys::first).filter(filters::zadd),
    command("ZCARD").keys(keys::first),
    command("ZCOUNT").keys(keys::first),
    command("ZDIFF")
        .keys(keys::numkeys_0)
        .filter(filters::zdiff)
        .parser(replies::with_scores)
        .resp3_parser(replies::with_scores_resp3),
    command("ZDIFFSTORE")
        .keys(keys::store)
        .filter(filters::keys_1),
    command("ZINCRBY").keys(keys::first),
    command("ZINTER")
        .keys(keys::numkeys_0)
        .filter(filters::zunion)
        .parser(replies::with_scores),
    command("ZINTERCARD")
        .keys(keys::numkeys_0)
        .filter(filters::sintercard),
    command("ZINTERSTORE")
        .keys(keys::store)
        .filter(filters::zunionstore),
    command("ZLEXCOUNT").keys(keys::first),
    command("ZMOVE")
        .keys(keys::first_two)
        .filter(filters::zmove)
        .both_parsers(replies::zmove),
    command("ZMOVEMEMBER")
        .keys(keys::first_two)
        .filter(filters::zmovemember)
        .both_parsers(replies::zmove),
    command("ZMPOP")
        .keys(keys::numkeys_0)
        .filter(filters::zmpop)
        .both_parsers(replies::zmpop),
    command("ZMSCORE").keys(keys::first),
    command("ZPOPMAX")
        .keys(keys::first)
        .parser(replies::zpop)
        .resp3_parser(replies::zpop_resp3),
    command("ZPOPMIN")
        .keys(keys::first)
        .parser(replies::zpop)
        .resp3_parser(replies::zpop_resp3),
    command("ZRANDMEMBER")
        .keys(keys::first)
        .filter(filters::zrandmember)
        .parser(replies::with_scores),
    command("ZRANGE")
        .keys(keys::first)
        .filter(filters::zrange)
        .parser(replies::zrange)
        .resp3_parser(replies::zrange_resp3),
    command("ZRANGEBYLEX")
        .keys(keys::first)
        .filter(filters::zrangebylex),
    command("ZRANGEBYSCORE")
        .keys(keys::first)
        .filter(filters::zrangebyscore)
        .parser(replies::zrangebyscore)
        .resp3_parser(replies::zrangebyscore_resp3),
    command("ZRANGESTORE")
        .keys(keys::first_two)
        .filter(filters::zrangestore),
    command("ZRANK").keys(keys::first),
    command("ZREM")
        .keys(keys::first)
        .filter(filters::normalize_variadic),
    command("ZREMRANGEBYLEX").keys(keys::first),
    command("ZREMRANGEBYRANK").keys(keys::first),
    command("ZREMRANGEBYSCORE").keys(keys::first),
    command("ZREVRANGE")
        .keys(keys::first)
        .filter(filters::zrange)
        .parser(replies::zrange)
        .resp3_parser(replies::zrange_resp3),
    command("ZREVRANGEBYLEX")
        .keys(keys::first)
        .filter(filters::zrangebylex),
    command("ZREVRANGEBYSCORE")
        .keys(keys::first)
        .filter(filters::zrangebyscore)
        .parser(replies::zrangebyscore)
        .resp3_parser(replies::zrangebyscore_resp3),
    command("ZREVRANK").keys(keys::first),
    command("ZSCAN")
        .keys(keys::first)
        .filter(filters::scan_key)
        .both_parsers(replies::zscan),
    command("ZSCORE").keys(keys::first),
    command("ZUNION")
        .keys(keys::numkeys_0)
        .filter(filters::zunion)
        .parser(replies::with_scores),
    command("ZUNIONSTORE")
        .keys(keys::store)
        .filter(filters::zunionstore),
    // the modules
    command("BF.ADD").keys(keys::first),
    command("BF.EXISTS").keys(keys::first),
    command("BF.INFO")
        .keys(keys::first)
        .filter(filters::bf_info)
        .parser(replies::filter_info),
    command("BF.INSERT")
        .keys(keys::first)
        .filter(filters::bf_insert),
    command("BF.LOADCHUNK").keys(keys::first),
    command("BF.MADD").keys(keys::first),
    command("BF.MEXISTS").keys(keys::first),
    command("BF.RESERVE")
        .keys(keys::first)
        .filter(filters::bf_reserve),
    command("BF.SCANDUMP").keys(keys::first),
    command("CMS.INCRBY").keys(keys::first),
    command("CMS.INFO")
        .keys(keys::first)
        .parser(replies::filter_info),
    command("CMS.INITBYDIM")
        .keys(keys::first)
        .filter(filters::cms_init),
    command("CMS.INITBYPROB")
        .keys(keys::first)
        .filter(filters::cms_init),
    command("CMS.MERGE")
        .keys(keys::store)
        .filter(filters::cms_merge),
    command("CMS.QUERY").keys(keys::first),
    command("CF.ADD").keys(keys::first),
    command("CF.ADDNX").keys(keys::first),
    command("CF.COUNT").keys(keys::first),
    command("CF.DEL").keys(keys::first),
    command("CF.EXISTS").keys(keys::first),
    command("CF.INFO")
        .keys(keys::first)
        .parser(replies::filter_info),
    command("CF.INSERT")
        .keys(keys::first)
        .filter(filters::cf_insert),
    command("CF.INSERTNX")
        .keys(keys::first)
        .filter(filters::cf_insert),
    command("CF.LOADCHUNK").keys(keys::first),
    command("CF.MEXISTS").keys(keys::first),
    command("CF.RESERVE")
        .keys(keys::first)
        .filter(filters::cf_reserve),
    command("CF.SCANDUMP").keys(keys::first),
    command("JSON.ARRAPPEND").keys(keys::first),
    command("JSON.ARRINDEX").keys(keys::first),
    command("JSON.ARRINSERT").keys(keys::first),
    command("JSON.ARRLEN").keys(keys::first),
    command("JSON.ARRPOP").keys(keys::first),
    command("JSON.ARRTRIM").keys(keys::first),
    command("JSON.CLEAR").keys(keys::first),
    command("JSON.DEBUG").keys(keys::json_debug),
    command("JSON.DEL").keys(keys::first),
    command("JSON.FORGET").keys(keys::first),
    command("JSON.GET")
        .keys(keys::first)
        .filter(filters::json_get),
    command("JSON.MERGE").keys(keys::first),
    command("JSON.MGET")
        .keys(keys::skipping_last)
        .filter(filters::json_mget),
    command("JSON.MSET").keys(keys::triplets),
    command("JSON.NUMINCRBY").keys(keys::first),
    command("JSON.OBJKEYS").keys(keys::first),
    command("JSON.OBJLEN").keys(keys::first),
    command("JSON.RESP").keys(keys::first),
    command("JSON.SET")
        .keys(keys::first)
        .filter(filters::json_set),
    command("JSON.STRAPPEND").keys(keys::first),
    command("JSON.STRLEN").keys(keys::first),
    command("JSON.TOGGLE").keys(keys::first),
    command("JSON.TYPE").keys(keys::first),
    command("FT.AGGREGATE")
        .keys(keys::first)
        .filter(filters::ft_query),
    command("FT.ALIASADD").keys(keys::all),
    command("FT.ALIASDEL").keys(keys::first),
    command("FT.ALIASLIST").keys(keys::first),
    command("FT.ALIASUPDATE").keys(keys::all),
    command("FT.ALTER")
        .keys(keys::first)
        .filter(filters::ft_alter),
    command("FT.CONFIG").parser(replies::map_to_pairs),
    command("FT.CREATE")
        .keys(keys::first)
        .filter(filters::ft_create),
    command("FT.CURSOR")
        .keys(keys::first)
        .filter(filters::options_3),
    command("FT.DICTADD").keys(keys::first),
    command("FT.DICTDEL").keys(keys::first),
    command("FT.DICTDUMP").keys(keys::first),
    command("FT.DROPINDEX")
        .keys(keys::first)
        .filter(filters::options_1),
    command("FT.EXPLAIN")
        .keys(keys::first)
        .filter(filters::ft_query),
    command("FT.HYBRID")
        .keys(keys::first)
        .filter(filters::ft_hybrid)
        .parser(replies::ft_hybrid),
    command("FT.INFO").keys(keys::first),
    command("FT.PROFILE")
        .keys(keys::first)
        .filter(filters::ft_profile),
    command("FT.SEARCH")
        .keys(keys::first)
        .filter(filters::ft_query),
    command("FT.SPELLCHECK")
        .keys(keys::first)
        .filter(filters::ft_query),
    command("FT.SUGADD")
        .keys(keys::first)
        .filter(filters::options_3),
    command("FT.SUGDEL").keys(keys::first),
    command("FT.SUGGET")
        .keys(keys::first)
        .filter(filters::options_2),
    command("FT.SUGLEN").keys(keys::first),
    command("FT.SYNDUMP").keys(keys::first),
    command("FT.SYNUPDATE")
        .keys(keys::first)
        .filter(filters::ft_synupdate),
    command("FT.TAGVALS").keys(keys::first),
    command("FT._LIST"),
    command("TDIGEST.ADD").keys(keys::first),
    command("TDIGEST.BYRANK")
        .keys(keys::first)
        .parser(replies::tdigest_numbers),
    command("TDIGEST.BYREVRANK")
        .keys(keys::first)
        .parser(replies::tdigest_numbers),
    command("TDIGEST.CDF")
        .keys(keys::first)
        .parser(replies::tdigest_numbers),
    command("TDIGEST.CREATE")
        .keys(keys::first)
        .filter(filters::tdigest_create),
    command("TDIGEST.INFO")
        .keys(keys::first)
        .parser(replies::sketch_info),
    command("TDIGEST.MAX")
        .keys(keys::first)
        .parser(replies::tdigest_number),
    command("TDIGEST.MERGE")
        .keys(keys::store)
        .filter(filters::tdigest_merge),
    command("TDIGEST.MIN")
        .keys(keys::first)
        .parser(replies::tdigest_number),
    command("TDIGEST.QUANTILE")
        .keys(keys::first)
        .parser(replies::tdigest_numbers),
    command("TDIGEST.RANK").keys(keys::first),
    command("TDIGEST.RESET").keys(keys::first),
    command("TDIGEST.REVRANK").keys(keys::first),
    command("TDIGEST.TRIMMED_MEAN")
        .keys(keys::first)
        .parser(replies::tdigest_number),
    command("TS.ADD")
        .keys(keys::first)
        .filter(filters::options_3),
    command("TS.ALTER")
        .keys(keys::first)
        .filter(filters::options_1),
    command("TS.CREATE")
        .keys(keys::first)
        .filter(filters::options_1),
    command("TS.CREATERULE")
        .keys(keys::first_two)
        .filter(filters::ts_createrule),
    command("TS.DECRBY")
        .keys(keys::first)
        .filter(filters::options_2),
    command("TS.DEL").keys(keys::first),
    command("TS.DELETERULE").keys(keys::first),
    command("TS.GET")
        .keys(keys::first)
        .filter(filters::options_1),
    command("TS.INCRBY")
        .keys(keys::first)
        .filter(filters::options_2),
    command("TS.INFO")
        .keys(keys::first)
        .filter(filters::options_1),
    command("TS.MADD").keys(keys::triplets),
    command("TS.MGET").filter(filters::ts_mget),
    command("TS.MRANGE").filter(filters::ts_mrange),
    command("TS.MREVRANGE").filter(filters::ts_mrange),
    command("TS.NRANGE")
        .keys(keys::numkeys_0)
        .filter(filters::ts_nrange),
    command("TS.NREVRANGE")
        .keys(keys::numkeys_0)
        .filter(filters::ts_nrange),
    command("TS.QUERYINDEX"),
    command("TS.QUERYLABELS").filter(filters::ts_querylabels),
    command("TS.RANGE")
        .keys(keys::first)
        .filter(filters::options_3),
    command("TS.READ")
        .keys(keys::first)
        .filter(filters::ts_read),
    command("TS.REVRANGE")
        .keys(keys::first)
        .filter(filters::options_3),
    command("TOPK.ADD").keys(keys::first),
    command("TOPK.INCRBY").keys(keys::first),
    command("TOPK.INFO")
        .keys(keys::first)
        .parser(replies::sketch_info),
    command("TOPK.LIST")
        .keys(keys::first)
        .filter(filters::topk_list)
        .both_parsers(replies::topk_list),
    command("TOPK.QUERY").keys(keys::first),
    command("TOPK.RESERVE")
        .keys(keys::first)
        .filter(filters::topk_reserve),
];
