//! The table of Predis' command classes: the id, `setArguments()` and
//! `parseResponse()` of each (`RedisFactory`).
//!
//! Upstream: predis/predis src/Command/Redis/APPEND.php src/Command/Redis/AUTH.php src/Command/Redis/BITCOUNT.php src/Command/Redis/BITFIELD.php src/Command/Redis/BITPOS.php src/Command/Redis/BLMOVE.php src/Command/Redis/BLMPOP.php src/Command/Redis/BRPOPLPUSH.php src/Command/Redis/BZMPOP.php src/Command/Redis/BZPOPMAX.php src/Command/Redis/BZPOPMIN.php src/Command/Redis/CLUSTER.php src/Command/Redis/COMMAND.php src/Command/Redis/DBSIZE.php src/Command/Redis/DECR.php src/Command/Redis/DECRBY.php src/Command/Redis/DEL.php src/Command/Redis/DISCARD.php src/Command/Redis/DUMP.php src/Command/Redis/ECHO_.php src/Command/Redis/EVALSHA.php src/Command/Redis/EVALSHA_RO.php src/Command/Redis/EVAL_.php src/Command/Redis/EVAL_RO.php src/Command/Redis/EXEC.php src/Command/Redis/EXISTS.php src/Command/Redis/EXPIRE.php src/Command/Redis/EXPIREAT.php src/Command/Redis/EXPIRETIME.php src/Command/Redis/FCALL.php src/Command/Redis/FLUSHALL.php src/Command/Redis/FLUSHDB.php src/Command/Redis/GEODIST.php src/Command/Redis/GEORADIUSBYMEMBER.php src/Command/Redis/GET.php src/Command/Redis/GETBIT.php src/Command/Redis/GETDEL.php src/Command/Redis/GETRANGE.php src/Command/Redis/GETSET.php src/Command/Redis/HDEL.php src/Command/Redis/HEXISTS.php src/Command/Redis/HEXPIREAT.php src/Command/Redis/HGET.php src/Command/Redis/HINCRBY.php src/Command/Redis/HINCRBYFLOAT.php src/Command/Redis/HKEYS.php src/Command/Redis/HLEN.php src/Command/Redis/HMGET.php src/Command/Redis/HPEXPIRE.php src/Command/Redis/HPEXPIREAT.php src/Command/Redis/HPEXPIRETIME.php src/Command/Redis/HPTTL.php src/Command/Redis/HSET.php src/Command/Redis/HSETNX.php src/Command/Redis/HSTRLEN.php src/Command/Redis/HVALS.php src/Command/Redis/INCR.php src/Command/Redis/INCRBY.php src/Command/Redis/INCRBYFLOAT.php src/Command/Redis/KEYS.php src/Command/Redis/LASTSAVE.php src/Command/Redis/LINDEX.php src/Command/Redis/LINSERT.php src/Command/Redis/LLEN.php src/Command/Redis/LMOVE.php src/Command/Redis/LPOP.php src/Command/Redis/LPUSH.php src/Command/Redis/LPUSHX.php src/Command/Redis/LRANGE.php src/Command/Redis/LREM.php src/Command/Redis/LSET.php src/Command/Redis/LTRIM.php src/Command/Redis/MGET.php src/Command/Redis/MONITOR.php src/Command/Redis/MOVE.php src/Command/Redis/MSETNX.php src/Command/Redis/MULTI.php src/Command/Redis/OBJECT_.php src/Command/Redis/PERSIST.php src/Command/Redis/PEXPIRE.php src/Command/Redis/PEXPIREAT.php src/Command/Redis/PEXPIRETIME.php src/Command/Redis/PFADD.php src/Command/Redis/PFCOUNT.php src/Command/Redis/PFMERGE.php src/Command/Redis/PING.php src/Command/Redis/PSETEX.php src/Command/Redis/PSUBSCRIBE.php src/Command/Redis/PTTL.php src/Command/Redis/PUBLISH.php src/Command/Redis/PUNSUBSCRIBE.php src/Command/Redis/QUIT.php src/Command/Redis/RENAME.php src/Command/Redis/RENAMENX.php src/Command/Redis/RESTORE.php src/Command/Redis/RPOP.php src/Command/Redis/RPOPLPUSH.php src/Command/Redis/RPUSH.php src/Command/Redis/RPUSHX.php src/Command/Redis/SADD.php src/Command/Redis/SAVE.php src/Command/Redis/SCARD.php src/Command/Redis/SCRIPT.php src/Command/Redis/SDIFF.php src/Command/Redis/SDIFFSTORE.php src/Command/Redis/SELECT.php src/Command/Redis/SETBIT.php src/Command/Redis/SETEX.php src/Command/Redis/SETNX.php src/Command/Redis/SETRANGE.php src/Command/Redis/SINTER.php src/Command/Redis/SINTERSTORE.php src/Command/Redis/SISMEMBER.php src/Command/Redis/SMEMBERS.php src/Command/Redis/SMISMEMBER.php src/Command/Redis/SMOVE.php src/Command/Redis/SPOP.php src/Command/Redis/SRANDMEMBER.php src/Command/Redis/SREM.php src/Command/Redis/STRLEN.php src/Command/Redis/SUBSCRIBE.php src/Command/Redis/SUBSTR.php src/Command/Redis/SUNION.php src/Command/Redis/SUNIONSTORE.php src/Command/Redis/TIME.php src/Command/Redis/TOUCH.php src/Command/Redis/TTL.php src/Command/Redis/UNSUBSCRIBE.php src/Command/Redis/UNWATCH.php src/Command/Redis/WAITAOF.php src/Command/Redis/XDEL.php src/Command/Redis/XLEN.php src/Command/Redis/XREVRANGE.php src/Command/Redis/ZCARD.php src/Command/Redis/ZCOUNT.php src/Command/Redis/ZDIFFSTORE.php src/Command/Redis/ZINCRBY.php src/Command/Redis/ZINTER.php src/Command/Redis/ZINTERSTORE.php src/Command/Redis/ZLEXCOUNT.php src/Command/Redis/ZMSCORE.php src/Command/Redis/ZRANDMEMBER.php src/Command/Redis/ZRANK.php src/Command/Redis/ZREM.php src/Command/Redis/ZREMRANGEBYLEX.php src/Command/Redis/ZREMRANGEBYRANK.php src/Command/Redis/ZREMRANGEBYSCORE.php src/Command/Redis/ZREVRANGE.php src/Command/Redis/ZREVRANGEBYLEX.php src/Command/Redis/ZREVRANGEBYSCORE.php src/Command/Redis/ZREVRANK.php src/Command/Redis/ZSCORE.php src/Command/Redis/ZUNION.php
//! Upstream: predis/predis src/Command/Redis/BloomFilter/BFADD.php src/Command/Redis/BloomFilter/BFEXISTS.php src/Command/Redis/BloomFilter/BFLOADCHUNK.php src/Command/Redis/BloomFilter/BFMADD.php src/Command/Redis/BloomFilter/BFMEXISTS.php src/Command/Redis/BloomFilter/BFSCANDUMP.php src/Command/Redis/CountMinSketch/CMSINCRBY.php src/Command/Redis/CountMinSketch/CMSINITBYDIM.php src/Command/Redis/CountMinSketch/CMSINITBYPROB.php src/Command/Redis/CountMinSketch/CMSQUERY.php src/Command/Redis/CuckooFilter/CFADD.php src/Command/Redis/CuckooFilter/CFADDNX.php src/Command/Redis/CuckooFilter/CFCOUNT.php src/Command/Redis/CuckooFilter/CFDEL.php src/Command/Redis/CuckooFilter/CFEXISTS.php src/Command/Redis/CuckooFilter/CFINSERTNX.php src/Command/Redis/CuckooFilter/CFLOADCHUNK.php src/Command/Redis/CuckooFilter/CFMEXISTS.php src/Command/Redis/CuckooFilter/CFSCANDUMP.php src/Command/Redis/Json/JSONARRAPPEND.php src/Command/Redis/Json/JSONARRINDEX.php src/Command/Redis/Json/JSONARRINSERT.php src/Command/Redis/Json/JSONARRLEN.php src/Command/Redis/Json/JSONARRPOP.php src/Command/Redis/Json/JSONARRTRIM.php src/Command/Redis/Json/JSONCLEAR.php src/Command/Redis/Json/JSONDEBUG.php src/Command/Redis/Json/JSONDEL.php src/Command/Redis/Json/JSONFORGET.php src/Command/Redis/Json/JSONMERGE.php src/Command/Redis/Json/JSONMSET.php src/Command/Redis/Json/JSONNUMINCRBY.php src/Command/Redis/Json/JSONOBJKEYS.php src/Command/Redis/Json/JSONOBJLEN.php src/Command/Redis/Json/JSONRESP.php src/Command/Redis/Json/JSONSTRAPPEND.php src/Command/Redis/Json/JSONSTRLEN.php src/Command/Redis/Json/JSONTOGGLE.php src/Command/Redis/Json/JSONTYPE.php src/Command/Redis/TDigest/TDIGESTADD.php src/Command/Redis/TDigest/TDIGESTRANK.php src/Command/Redis/TDigest/TDIGESTRESET.php src/Command/Redis/TDigest/TDIGESTREVRANK.php src/Command/Redis/TopK/TOPKADD.php src/Command/Redis/TopK/TOPKINCRBY.php src/Command/Redis/TopK/TOPKQUERY.php
//! Upstream: predis/predis src/Command/Redis/Search/FTALIASADD.php src/Command/Redis/Search/FTALIASDEL.php src/Command/Redis/Search/FTALIASUPDATE.php src/Command/Redis/Search/FTCONFIG.php src/Command/Redis/Search/FTDICTADD.php src/Command/Redis/Search/FTDICTDEL.php src/Command/Redis/Search/FTDICTDUMP.php src/Command/Redis/Search/FTINFO.php src/Command/Redis/Search/FTSUGDEL.php src/Command/Redis/Search/FTSUGLEN.php src/Command/Redis/Search/FTSYNDUMP.php src/Command/Redis/Search/FTTAGVALS.php src/Command/Redis/Search/FT_LIST.php src/Command/Redis/TimeSeries/TSDEL.php src/Command/Redis/TimeSeries/TSDELETERULE.php src/Command/Redis/TimeSeries/TSMADD.php src/Command/Redis/TimeSeries/TSQUERYINDEX.php

#![expect(clippy::doc_markdown, reason = "the upstream paths are not code")]

use php2rs_compatibility_tools::value::{PhpArray, Value};

use super::traits::{self, Arguments};
use super::{filters, modules, replies};
use crate::exception::Exception;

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
    pub(super) parser: fn(&PhpArray, Value) -> Result<Value, Exception>,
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
            name => name,
        };
        COMMANDS
            .iter()
            .find(|command| command.id.bytes().filter(|&c| c != b'.').eq(name.bytes()))
            .copied()
    }
}

/// The commands, by id.
pub(super) const COMMANDS: &[Definition] = &[
    command("ACL").parser(replies::acl),
    command("APPEND"),
    command("AUTH"),
    command("BGREWRITEAOF").parser(replies::bgrewriteaof),
    command("BGSAVE").parser(replies::bgsave),
    command("BITCOUNT").filter(traits::bit_byte),
    command("BITFIELD"),
    command("BITFIELD_RO").filter(filters::bitfield_ro),
    command("BITOP").filter(filters::bitop),
    command("BITPOS").filter(traits::bit_byte),
    command("BLMOVE"),
    command("BLMPOP")
        .filter(filters::blmpop)
        .parser(replies::lmpop),
    command("BLPOP").filter(filters::blpop),
    command("BRPOP").filter(filters::blpop),
    command("BRPOPLPUSH"),
    command("BZMPOP")
        .filter(filters::bzmpop)
        .parser(replies::zmpop),
    command("BZPOPMAX")
        .filter(filters::bzpop)
        .parser(replies::bzpop),
    command("BZPOPMIN")
        .filter(filters::bzpop)
        .parser(replies::bzpop),
    command("CLIENT").parser(replies::client),
    command("CLUSTER"),
    command("COMMAND"),
    command("CONFIG").parser(replies::config),
    command("COPY").filter(filters::copy),
    command("DBSIZE"),
    command("DECR"),
    command("DECRBY"),
    command("DEL").filter(filters::normalize_arguments),
    command("DISCARD"),
    command("DUMP"),
    command("ECHO"),
    command("EVAL"),
    command("EVALSHA"),
    command("EVALSHA_RO").filter(filters::keys_1),
    command("EVAL_RO").filter(filters::keys_1),
    command("EXEC"),
    command("EXISTS"),
    command("EXPIRE").filter(traits::expire_options),
    command("EXPIREAT").filter(traits::expire_options),
    command("EXPIRETIME"),
    command("FAILOVER").filter(filters::failover),
    command("FCALL").filter(filters::keys_1),
    command("FCALL_RO").filter(filters::fcall_ro),
    command("FLUSHALL"),
    command("FLUSHDB"),
    command("FUNCTION").filter(filters::function),
    command("GEOADD").filter(filters::geoadd),
    command("GEODIST"),
    command("GEOHASH").filter(filters::normalize_variadic),
    command("GEOPOS").filter(filters::normalize_variadic),
    command("GEORADIUS").filter(filters::georadius),
    command("GEORADIUSBYMEMBER").filter(filters::georadius),
    command("GEOSEARCH")
        .filter(filters::geosearch)
        .parser(replies::geosearch),
    command("GEOSEARCHSTORE").filter(filters::geosearchstore),
    command("GET"),
    command("GETBIT"),
    command("GETDEL"),
    command("GETEX").filter(filters::getex),
    command("GETRANGE"),
    command("GETSET"),
    command("HDEL").filter(filters::normalize_variadic),
    command("HEXISTS"),
    command("HEXPIRE").filter(filters::hexpire),
    command("HEXPIREAT").filter(filters::hexpire),
    command("HEXPIRETIME").filter(filters::hash_fields),
    command("HGET"),
    command("HGETALL").parser(replies::hgetall),
    command("HGETDEL").filter(filters::hash_fields),
    command("HGETEX").filter(filters::hgetex),
    command("HINCRBY"),
    command("HINCRBYFLOAT"),
    command("HKEYS"),
    command("HLEN"),
    command("HMGET").filter(filters::normalize_variadic),
    command("HMSET").filter(filters::hmset),
    command("HPERSIST").filter(filters::hash_fields),
    command("HPEXPIRE").filter(filters::hexpire),
    command("HPEXPIREAT").filter(filters::hexpire),
    command("HPEXPIRETIME").filter(filters::hash_fields),
    command("HPTTL").filter(filters::hash_fields),
    command("HRANDFIELD")
        .filter(filters::hrandfield)
        .parser(replies::hrandfield),
    command("HSCAN")
        .filter(filters::hscan)
        .parser(replies::hscan),
    command("HSET"),
    command("HSETEX").filter(filters::hsetex),
    command("HSETNX"),
    command("HSTRLEN"),
    command("HTTL").filter(filters::hash_fields),
    command("HVALS"),
    command("INCR"),
    command("INCRBY"),
    command("INCRBYFLOAT"),
    command("INFO").parser(replies::info),
    command("KEYS"),
    command("LASTSAVE"),
    command("LCS").filter(filters::lcs).parser(replies::lcs),
    command("LINDEX"),
    command("LINSERT"),
    command("LLEN"),
    command("LMOVE"),
    command("LMPOP")
        .filter(filters::lmpop)
        .parser(replies::lmpop),
    command("LPOP"),
    command("LPUSH").filter(filters::normalize_variadic),
    command("LPUSHX"),
    command("LRANGE"),
    command("LREM"),
    command("LSET"),
    command("LTRIM"),
    command("MGET").filter(filters::normalize_arguments),
    command("MIGRATE").filter(filters::migrate),
    command("MONITOR"),
    command("MOVE"),
    command("MSET").filter(filters::mset),
    command("MSETNX").filter(filters::mset),
    command("MULTI"),
    command("OBJECT"),
    command("PERSIST"),
    command("PEXPIRE"),
    command("PEXPIREAT"),
    command("PEXPIRETIME"),
    command("PFADD").filter(filters::normalize_variadic),
    command("PFCOUNT").filter(filters::normalize_arguments),
    command("PFMERGE").filter(filters::normalize_arguments),
    command("PING"),
    command("PSETEX"),
    command("PSUBSCRIBE").filter(filters::normalize_arguments),
    command("PTTL"),
    command("PUBLISH"),
    command("PUBSUB").parser(replies::pubsub),
    command("PUNSUBSCRIBE").filter(filters::normalize_arguments),
    command("QUIT"),
    command("RANDOMKEY").parser(replies::randomkey),
    command("RENAME"),
    command("RENAMENX"),
    command("RESTORE"),
    command("RPOP"),
    command("RPOPLPUSH"),
    command("RPUSH").filter(filters::normalize_variadic),
    command("RPUSHX"),
    command("SADD").filter(filters::normalize_variadic),
    command("SAVE"),
    command("SCAN").filter(filters::scan_database),
    command("SCARD"),
    command("SCRIPT"),
    command("SDIFF").filter(filters::normalize_arguments),
    command("SDIFFSTORE").filter(filters::normalize_variadic),
    command("SELECT"),
    command("SENTINEL").parser(replies::sentinel),
    command("SET").filter(filters::set),
    command("SETBIT"),
    command("SETEX"),
    command("SETNX"),
    command("SETRANGE"),
    command("SHUTDOWN").filter(filters::shutdown),
    command("SINTER").filter(filters::normalize_arguments),
    command("SINTERCARD").filter(filters::sintercard),
    command("SINTERSTORE").filter(filters::normalize_variadic),
    command("SISMEMBER"),
    command("SLAVEOF").filter(filters::slaveof),
    command("SLOWLOG").parser(replies::slowlog),
    command("SMEMBERS"),
    command("SMISMEMBER"),
    command("SMOVE"),
    command("SORT").filter(filters::sort),
    command("SORT_RO").filter(filters::sort_ro),
    command("SPOP"),
    command("SRANDMEMBER"),
    command("SREM").filter(filters::normalize_variadic),
    command("SSCAN").filter(filters::scan_key),
    command("STRLEN"),
    command("SUBSCRIBE").filter(filters::normalize_arguments),
    command("SUBSTR"),
    command("SUNION").filter(filters::normalize_arguments),
    command("SUNIONSTORE").filter(filters::normalize_variadic),
    command("TIME"),
    command("TOUCH").filter(filters::normalize_arguments),
    command("TTL"),
    command("TYPE").parser(replies::type_),
    command("UNSUBSCRIBE").filter(filters::normalize_arguments),
    command("UNWATCH"),
    command("WAITAOF"),
    command("WATCH").filter(filters::watch),
    command("XADD").filter(filters::xadd),
    command("XDEL").filter(filters::normalize_variadic),
    command("XLEN"),
    command("XRANGE")
        .filter(filters::xrange)
        .parser(replies::xrange),
    command("XREAD")
        .filter(filters::xread)
        .parser(replies::xread),
    command("XREVRANGE")
        .filter(filters::xrange)
        .parser(replies::xrange),
    command("XTRIM").filter(filters::xtrim),
    command("ZADD").filter(filters::zadd),
    command("ZCARD"),
    command("ZCOUNT"),
    command("ZDIFF")
        .filter(filters::zdiff)
        .parser(replies::with_scores),
    command("ZDIFFSTORE").filter(filters::keys_1),
    command("ZINCRBY"),
    command("ZINTER")
        .filter(filters::zunion)
        .parser(replies::with_scores),
    command("ZINTERCARD").filter(filters::sintercard),
    command("ZINTERSTORE").filter(filters::zunionstore),
    command("ZLEXCOUNT"),
    command("ZMPOP")
        .filter(filters::zmpop)
        .parser(replies::zmpop),
    command("ZMSCORE"),
    command("ZPOPMAX").parser(replies::zpop),
    command("ZPOPMIN").parser(replies::zpop),
    command("ZRANDMEMBER")
        .filter(filters::zrandmember)
        .parser(replies::with_scores),
    command("ZRANGE")
        .filter(filters::zrange)
        .parser(replies::zrange),
    command("ZRANGEBYLEX").filter(filters::zrangebylex),
    command("ZRANGEBYSCORE")
        .filter(filters::zrangebyscore)
        .parser(replies::zrangebyscore),
    command("ZRANGESTORE").filter(filters::zrangestore),
    command("ZRANK"),
    command("ZREM").filter(filters::normalize_variadic),
    command("ZREMRANGEBYLEX"),
    command("ZREMRANGEBYRANK"),
    command("ZREMRANGEBYSCORE"),
    command("ZREVRANGE")
        .filter(filters::zrange)
        .parser(replies::zrange),
    command("ZREVRANGEBYLEX").filter(filters::zrangebylex),
    command("ZREVRANGEBYSCORE")
        .filter(filters::zrangebyscore)
        .parser(replies::zrangebyscore),
    command("ZREVRANK"),
    command("ZSCAN")
        .filter(filters::scan_key)
        .parser(replies::zscan),
    command("ZSCORE"),
    command("ZUNION")
        .filter(filters::zunion)
        .parser(replies::with_scores),
    command("ZUNIONSTORE").filter(filters::zunionstore),
    // the modules
    command("BF.ADD"),
    command("BF.EXISTS"),
    command("BF.INFO")
        .filter(filters::bf_info)
        .parser(replies::filter_info),
    command("BF.INSERT").filter(filters::bf_insert),
    command("BF.LOADCHUNK"),
    command("BF.MADD"),
    command("BF.MEXISTS"),
    command("BF.RESERVE").filter(filters::bf_reserve),
    command("BF.SCANDUMP"),
    command("CF.ADD"),
    command("CF.ADDNX"),
    command("CF.COUNT"),
    command("CF.DEL"),
    command("CF.EXISTS"),
    command("CF.INFO").parser(replies::filter_info),
    command("CF.INSERT").filter(filters::cf_insert),
    command("CF.INSERTNX").filter(filters::cf_insert),
    command("CF.LOADCHUNK"),
    command("CF.MEXISTS"),
    command("CF.RESERVE").filter(filters::cf_reserve),
    command("CF.SCANDUMP"),
    command("CMS.INCRBY"),
    command("CMS.INFO").parser(replies::filter_info),
    command("CMS.INITBYDIM"),
    command("CMS.INITBYPROB"),
    command("CMS.MERGE").filter(filters::cms_merge),
    command("CMS.QUERY"),
    command("JSON.ARRAPPEND"),
    command("JSON.ARRINDEX"),
    command("JSON.ARRINSERT"),
    command("JSON.ARRLEN"),
    command("JSON.ARRPOP"),
    command("JSON.ARRTRIM"),
    command("JSON.CLEAR"),
    command("JSON.DEBUG"),
    command("JSON.DEL"),
    command("JSON.FORGET"),
    command("JSON.GET").filter(filters::json_get),
    command("JSON.MERGE"),
    command("JSON.MGET").filter(filters::json_mget),
    command("JSON.MSET"),
    command("JSON.NUMINCRBY"),
    command("JSON.OBJKEYS"),
    command("JSON.OBJLEN"),
    command("JSON.RESP"),
    command("JSON.SET").filter(filters::json_set),
    command("JSON.STRAPPEND"),
    command("JSON.STRLEN"),
    command("JSON.TOGGLE"),
    command("JSON.TYPE"),
    command("TDIGEST.ADD"),
    command("TDIGEST.BYRANK").parser(replies::tdigest_numbers),
    command("TDIGEST.BYREVRANK").parser(replies::tdigest_numbers),
    command("TDIGEST.CDF").parser(replies::tdigest_numbers),
    command("TDIGEST.CREATE").filter(filters::tdigest_create),
    command("TDIGEST.INFO").parser(replies::sketch_info),
    command("TDIGEST.MAX").parser(replies::tdigest_number),
    command("TDIGEST.MERGE").filter(filters::tdigest_merge),
    command("TDIGEST.MIN").parser(replies::tdigest_number),
    command("TDIGEST.QUANTILE").parser(replies::tdigest_numbers),
    command("TDIGEST.RANK"),
    command("TDIGEST.RESET"),
    command("TDIGEST.REVRANK"),
    command("TDIGEST.TRIMMED_MEAN").parser(replies::tdigest_number),
    command("TOPK.ADD"),
    command("TOPK.INCRBY"),
    command("TOPK.INFO").parser(replies::sketch_info),
    command("TOPK.LIST")
        .filter(filters::topk_list)
        .parser(replies::topk_list),
    command("TOPK.QUERY"),
    command("TOPK.RESERVE").filter(filters::topk_reserve),
    command("FT.AGGREGATE").filter(filters::options_2),
    command("FT.ALIASADD"),
    command("FT.ALIASDEL"),
    command("FT.ALIASUPDATE"),
    command("FT.ALTER").filter(filters::ft_alter),
    command("FT.CONFIG"),
    command("FT.CREATE").filter(filters::ft_create),
    command("FT.CURSOR").filter(filters::options_3),
    command("FT.DICTADD"),
    command("FT.DICTDEL"),
    command("FT.DICTDUMP"),
    command("FT.DROPINDEX").filter(filters::options_1),
    command("FT.EXPLAIN").filter(filters::options_2),
    command("FT.INFO"),
    command("FT.PROFILE").filter(filters::ft_profile),
    command("FT.SEARCH").filter(filters::options_2),
    command("FT.SPELLCHECK").filter(filters::options_2),
    command("FT.SUGADD").filter(filters::options_3),
    command("FT.SUGDEL"),
    command("FT.SUGGET").filter(filters::options_2),
    command("FT.SUGLEN"),
    command("FT.SYNDUMP"),
    command("FT.SYNUPDATE").filter(filters::ft_synupdate),
    command("FT.TAGVALS"),
    command("FT._LIST"),
    command("TS.ADD").filter(filters::options_3),
    command("TS.ALTER").filter(filters::options_1),
    command("TS.CREATE").filter(filters::options_1),
    command("TS.CREATERULE").filter(filters::ts_createrule),
    command("TS.DECRBY").filter(filters::options_2),
    command("TS.DEL"),
    command("TS.DELETERULE"),
    command("TS.GET").filter(filters::options_1),
    command("TS.INCRBY").filter(filters::options_2),
    command("TS.INFO").filter(filters::options_1),
    command("TS.MADD"),
    command("TS.MGET").filter(filters::ts_mget),
    command("TS.MRANGE").filter(filters::ts_mrange),
    command("TS.MREVRANGE").filter(filters::ts_mrange),
    command("TS.QUERYINDEX"),
    command("TS.RANGE").filter(filters::options_3),
    command("TS.REVRANGE").filter(filters::options_3),
];
