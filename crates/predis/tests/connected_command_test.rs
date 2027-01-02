//! The upstream command tests that need a Redis server (`@group
//! connected`), replayed.
//!
//! `oracle/recorders/connected_tests.php` runs upstream's own test classes
//! in PHP against a server, each test with each of its data sets, and
//! records every call that a test makes on its clients, with the reply or
//! the exception. [`replays_upstreams_calls`] makes the same calls through
//! the Rust client against the same version of the server and compares each
//! outcome as `===` does. `tests/data/connected/` has the recordings, one
//! file for each server. A test whose replies differ from run to run (a
//! time to live, a random member) is not among them; it is ported in a
//! module of its own.
//!
//! The servers are empty ones of their own, because the tests flush and
//! configure them. README.md ("Checks") says how to start them. Without its
//! variable a recording is skipped.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/ACL_Test.php tests/Predis/Command/Redis/APPEND_Test.php tests/Predis/Command/Redis/ARCOUNT_Test.php tests/Predis/Command/Redis/ARDELRANGE_Test.php tests/Predis/Command/Redis/ARDEL_Test.php tests/Predis/Command/Redis/ARGETRANGE_Test.php tests/Predis/Command/Redis/ARGET_Test.php tests/Predis/Command/Redis/ARGREP_Test.php tests/Predis/Command/Redis/ARINFO_Test.php tests/Predis/Command/Redis/ARINSERT_Test.php tests/Predis/Command/Redis/ARLASTITEMS_Test.php tests/Predis/Command/Redis/ARLEN_Test.php tests/Predis/Command/Redis/ARMGET_Test.php tests/Predis/Command/Redis/ARMSET_Test.php tests/Predis/Command/Redis/ARNEXT_Test.php tests/Predis/Command/Redis/AROP_Test.php tests/Predis/Command/Redis/ARRING_Test.php tests/Predis/Command/Redis/ARSCAN_Test.php tests/Predis/Command/Redis/ARSEEK_Test.php tests/Predis/Command/Redis/ARSET_Test.php tests/Predis/Command/Redis/BITCOUNT_Test.php tests/Predis/Command/Redis/BITFIELD_RO_Test.php tests/Predis/Command/Redis/BITFIELD_Test.php tests/Predis/Command/Redis/BITOP_Test.php tests/Predis/Command/Redis/BITPOS_Test.php tests/Predis/Command/Redis/BITRANGEINTARRAY_Test.php tests/Predis/Command/Redis/BLESS_Test.php tests/Predis/Command/Redis/BLMOVEM_Test.php tests/Predis/Command/Redis/BLMOVE_Test.php tests/Predis/Command/Redis/BLMPOP_Test.php tests/Predis/Command/Redis/BZMOVE_Test.php tests/Predis/Command/Redis/BZMPOP_Test.php tests/Predis/Command/Redis/BZPOPMAX_Test.php tests/Predis/Command/Redis/BZPOPMIN_Test.php tests/Predis/Command/Redis/BloomFilter/BFADD_Test.php tests/Predis/Command/Redis/BloomFilter/BFEXISTS_Test.php tests/Predis/Command/Redis/BloomFilter/BFINFO_Test.php tests/Predis/Command/Redis/BloomFilter/BFINSERT_Test.php tests/Predis/Command/Redis/BloomFilter/BFLOADCHUNK_Test.php tests/Predis/Command/Redis/BloomFilter/BFMADD_Test.php tests/Predis/Command/Redis/BloomFilter/BFMEXISTS_Test.php tests/Predis/Command/Redis/BloomFilter/BFRESERVE_Test.php tests/Predis/Command/Redis/BloomFilter/BFSCANDUMP_Test.php tests/Predis/Command/Redis/CLIENT_Test.php tests/Predis/Command/Redis/COMMAND_Test.php tests/Predis/Command/Redis/CONFIG_Test.php tests/Predis/Command/Redis/COPY_Test.php tests/Predis/Command/Redis/CountMinSketch/CMSINCRBY_Test.php tests/Predis/Command/Redis/CountMinSketch/CMSINFO_Test.php tests/Predis/Command/Redis/CountMinSketch/CMSINITBYDIM_Test.php tests/Predis/Command/Redis/CountMinSketch/CMSINITBYPROB_Test.php tests/Predis/Command/Redis/CountMinSketch/CMSMERGE_Test.php tests/Predis/Command/Redis/CountMinSketch/CMSQUERY_Test.php tests/Predis/Command/Redis/CuckooFilter/CFADDNX_Test.php tests/Predis/Command/Redis/CuckooFilter/CFADD_Test.php tests/Predis/Command/Redis/CuckooFilter/CFCOUNT_Test.php tests/Predis/Command/Redis/CuckooFilter/CFDEL_Test.php tests/Predis/Command/Redis/CuckooFilter/CFEXISTS_Test.php tests/Predis/Command/Redis/CuckooFilter/CFINFO_Test.php tests/Predis/Command/Redis/CuckooFilter/CFINSERTNX_Test.php tests/Predis/Command/Redis/CuckooFilter/CFINSERT_Test.php tests/Predis/Command/Redis/CuckooFilter/CFLOADCHUNK_Test.php tests/Predis/Command/Redis/CuckooFilter/CFMEXISTS_Test.php tests/Predis/Command/Redis/CuckooFilter/CFRESERVE_Test.php tests/Predis/Command/Redis/CuckooFilter/CFSCANDUMP_Test.php tests/Predis/Command/Redis/DBSIZE_Test.php tests/Predis/Command/Redis/DECRBY_Test.php tests/Predis/Command/Redis/DECR_Test.php tests/Predis/Command/Redis/DELEX_Test.php tests/Predis/Command/Redis/DEL_Test.php tests/Predis/Command/Redis/DIGEST_Test.php tests/Predis/Command/Redis/DISCARD_Test.php tests/Predis/Command/Redis/ECHO_Test.php tests/Predis/Command/Redis/EVALSHA_RO_Test.php tests/Predis/Command/Redis/EVALSHA_Test.php tests/Predis/Command/Redis/EVAL_RO_Test.php tests/Predis/Command/Redis/EVAL_Test.php tests/Predis/Command/Redis/EXEC_Test.php tests/Predis/Command/Redis/EXISTS_Test.php tests/Predis/Command/Redis/EXPIREAT_Test.php tests/Predis/Command/Redis/EXPIRETIME_Test.php tests/Predis/Command/Redis/EXPIRE_Test.php tests/Predis/Command/Redis/FAILOVER_Test.php tests/Predis/Command/Redis/FCALL_RO_Test.php tests/Predis/Command/Redis/FCALL_Test.php tests/Predis/Command/Redis/FLUSHDB_Test.php tests/Predis/Command/Redis/FUNCTIONS_Test.php tests/Predis/Command/Redis/GEOADD_Test.php tests/Predis/Command/Redis/GEODIST_Test.php tests/Predis/Command/Redis/GEOHASH_Test.php tests/Predis/Command/Redis/GEOPOS_Test.php tests/Predis/Command/Redis/GEORADIUSBYMEMBER_Test.php tests/Predis/Command/Redis/GEORADIUS_Test.php tests/Predis/Command/Redis/GEOSEARCHSTORE_Test.php tests/Predis/Command/Redis/GEOSEARCH_Test.php tests/Predis/Command/Redis/GETBIT_Test.php tests/Predis/Command/Redis/GETDEL_Test.php tests/Predis/Command/Redis/GETEX_Test.php tests/Predis/Command/Redis/GETRANGE_Test.php tests/Predis/Command/Redis/GETSET_Test.php tests/Predis/Command/Redis/GET_Test.php tests/Predis/Command/Redis/HDEL_Test.php tests/Predis/Command/Redis/HEXISTS_Test.php tests/Predis/Command/Redis/HEXPIREAT_Test.php tests/Predis/Command/Redis/HEXPIRETIME_Test.php tests/Predis/Command/Redis/HEXPIRE_Test.php tests/Predis/Command/Redis/HGETALL_Test.php tests/Predis/Command/Redis/HGETDEL_Test.php tests/Predis/Command/Redis/HGETEX_Test.php tests/Predis/Command/Redis/HGET_Test.php tests/Predis/Command/Redis/HIMPORT_Test.php tests/Predis/Command/Redis/HINCRBYFLOAT_Test.php tests/Predis/Command/Redis/HINCRBY_Test.php tests/Predis/Command/Redis/HKEYS_Test.php tests/Predis/Command/Redis/HLEN_Test.php tests/Predis/Command/Redis/HMGET_Test.php tests/Predis/Command/Redis/HMSET_Test.php tests/Predis/Command/Redis/HOTKEYS_Test.php tests/Predis/Command/Redis/HPERSIST_Test.php tests/Predis/Command/Redis/HPEXPIREAT_Test.php tests/Predis/Command/Redis/HPEXPIRETIME_Test.php tests/Predis/Command/Redis/HPEXPIRE_Test.php tests/Predis/Command/Redis/HRANDFIELD_Test.php tests/Predis/Command/Redis/HSCAN_Test.php tests/Predis/Command/Redis/HSETEX_Test.php tests/Predis/Command/Redis/HSETNX_Test.php tests/Predis/Command/Redis/HSET_Test.php tests/Predis/Command/Redis/HSTRLEN_Test.php tests/Predis/Command/Redis/HTTL_Test.php tests/Predis/Command/Redis/HVALS_Test.php tests/Predis/Command/Redis/INCRBYFLOAT_Test.php tests/Predis/Command/Redis/INCRBY_Test.php tests/Predis/Command/Redis/INCREX_Test.php tests/Predis/Command/Redis/INCR_Test.php tests/Predis/Command/Redis/Json/JSONARRAPPEND_Test.php tests/Predis/Command/Redis/Json/JSONARRINDEX_Test.php tests/Predis/Command/Redis/Json/JSONARRINSERT_Test.php tests/Predis/Command/Redis/Json/JSONARRLEN_Test.php tests/Predis/Command/Redis/Json/JSONARRPOP_Test.php tests/Predis/Command/Redis/Json/JSONARRTRIM_Test.php tests/Predis/Command/Redis/Json/JSONCLEAR_Test.php tests/Predis/Command/Redis/Json/JSONDEBUG_Test.php tests/Predis/Command/Redis/Json/JSONDEL_Test.php tests/Predis/Command/Redis/Json/JSONFORGET_Test.php tests/Predis/Command/Redis/Json/JSONGET_Test.php tests/Predis/Command/Redis/Json/JSONMERGE_Test.php tests/Predis/Command/Redis/Json/JSONMGET_Test.php tests/Predis/Command/Redis/Json/JSONMSET_Test.php tests/Predis/Command/Redis/Json/JSONNUMINCRBY_Test.php tests/Predis/Command/Redis/Json/JSONOBJKEYS_Test.php tests/Predis/Command/Redis/Json/JSONOBJLEN_Test.php tests/Predis/Command/Redis/Json/JSONRESP_Test.php tests/Predis/Command/Redis/Json/JSONSET_Test.php tests/Predis/Command/Redis/Json/JSONSTRAPPEND_Test.php tests/Predis/Command/Redis/Json/JSONSTRLEN_Test.php tests/Predis/Command/Redis/Json/JSONTOGGLE_Test.php tests/Predis/Command/Redis/Json/JSONTYPE_Test.php tests/Predis/Command/Redis/KEYS_Test.php tests/Predis/Command/Redis/LASTSAVE_Test.php tests/Predis/Command/Redis/LCS_Test.php tests/Predis/Command/Redis/LINDEX_Test.php tests/Predis/Command/Redis/LINSERT_Test.php tests/Predis/Command/Redis/LLEN_Test.php tests/Predis/Command/Redis/LMOVEM_Test.php tests/Predis/Command/Redis/LMOVE_Test.php tests/Predis/Command/Redis/LMPOP_Test.php tests/Predis/Command/Redis/LPOP_Test.php tests/Predis/Command/Redis/LPUSHX_Test.php tests/Predis/Command/Redis/LPUSH_Test.php tests/Predis/Command/Redis/LRANGE_Test.php tests/Predis/Command/Redis/LREM_Test.php tests/Predis/Command/Redis/LSET_Test.php tests/Predis/Command/Redis/LTRIM_Test.php tests/Predis/Command/Redis/MGET_Test.php tests/Predis/Command/Redis/MIGRATE_Test.php tests/Predis/Command/Redis/MONITOR_Test.php tests/Predis/Command/Redis/MOVE_Test.php tests/Predis/Command/Redis/MSETEX_Test.php tests/Predis/Command/Redis/MSETNX_Test.php tests/Predis/Command/Redis/MSET_Test.php tests/Predis/Command/Redis/MULTI_Test.php tests/Predis/Command/Redis/OBJECT_Test.php tests/Predis/Command/Redis/PERSIST_Test.php tests/Predis/Command/Redis/PEXPIREAT_Test.php tests/Predis/Command/Redis/PEXPIRETIME_Test.php tests/Predis/Command/Redis/PEXPIRE_Test.php tests/Predis/Command/Redis/PFADD_Test.php tests/Predis/Command/Redis/PFCOUNT_Test.php tests/Predis/Command/Redis/PFMERGE_Test.php tests/Predis/Command/Redis/PING_Test.php tests/Predis/Command/Redis/PSETEX_Test.php tests/Predis/Command/Redis/PSUBSCRIBE_Test.php tests/Predis/Command/Redis/PTTL_Test.php tests/Predis/Command/Redis/PUBLISH_Test.php tests/Predis/Command/Redis/PUNSUBSCRIBE_Test.php tests/Predis/Command/Redis/QUIT_Test.php tests/Predis/Command/Redis/RANDOMKEY_Test.php tests/Predis/Command/Redis/RENAMENX_Test.php tests/Predis/Command/Redis/RENAME_Test.php tests/Predis/Command/Redis/RPOPLPUSH_Test.php tests/Predis/Command/Redis/RPOP_Test.php tests/Predis/Command/Redis/RPUSHX_Test.php tests/Predis/Command/Redis/RPUSH_Test.php tests/Predis/Command/Redis/SADDEX_Test.php tests/Predis/Command/Redis/SADD_Test.php tests/Predis/Command/Redis/SCAN_Test.php tests/Predis/Command/Redis/SCARD_Test.php tests/Predis/Command/Redis/SCRIPT_Test.php tests/Predis/Command/Redis/SDIFFCARD_Test.php tests/Predis/Command/Redis/SDIFFSTORE_Test.php tests/Predis/Command/Redis/SDIFF_Test.php tests/Predis/Command/Redis/SELECT_Test.php tests/Predis/Command/Redis/SETBIT_Test.php tests/Predis/Command/Redis/SETEX_Test.php tests/Predis/Command/Redis/SETNX_Test.php tests/Predis/Command/Redis/SETRANGE_Test.php tests/Predis/Command/Redis/SET_Test.php tests/Predis/Command/Redis/SEXPIREAT_Test.php tests/Predis/Command/Redis/SEXPIRETIME_Test.php tests/Predis/Command/Redis/SEXPIRE_Test.php tests/Predis/Command/Redis/SINTERCARD_Test.php tests/Predis/Command/Redis/SINTERSTORE_Test.php tests/Predis/Command/Redis/SINTER_Test.php tests/Predis/Command/Redis/SISMEMBER_Test.php tests/Predis/Command/Redis/SLOWLOG_Test.php tests/Predis/Command/Redis/SMEMBERS_Test.php tests/Predis/Command/Redis/SMISMEMBER_Test.php tests/Predis/Command/Redis/SMOVE_Test.php tests/Predis/Command/Redis/SORT_RO_Test.php tests/Predis/Command/Redis/SORT_Test.php tests/Predis/Command/Redis/SPERSIST_Test.php tests/Predis/Command/Redis/SPEXPIREAT_Test.php tests/Predis/Command/Redis/SPEXPIRETIME_Test.php tests/Predis/Command/Redis/SPEXPIRE_Test.php tests/Predis/Command/Redis/SPOP_Test.php tests/Predis/Command/Redis/SPTTL_Test.php tests/Predis/Command/Redis/SPUBLISH_Test.php tests/Predis/Command/Redis/SRANDMEMBER_Test.php tests/Predis/Command/Redis/SREM_Test.php tests/Predis/Command/Redis/SSCAN_Test.php tests/Predis/Command/Redis/SSUBSCRIBE_Test.php tests/Predis/Command/Redis/STRLEN_Test.php tests/Predis/Command/Redis/STTL_Test.php tests/Predis/Command/Redis/SUBSCRIBE_Test.php tests/Predis/Command/Redis/SUNIONCARD_Test.php tests/Predis/Command/Redis/SUNIONSTORE_Test.php tests/Predis/Command/Redis/SUNION_Test.php tests/Predis/Command/Redis/SUNSUBSCRIBE_Test.php tests/Predis/Command/Redis/Search/FTAGGREGATE_Test.php tests/Predis/Command/Redis/Search/FTALIASADD_Test.php tests/Predis/Command/Redis/Search/FTALIASDEL_Test.php tests/Predis/Command/Redis/Search/FTALIASLIST_Test.php tests/Predis/Command/Redis/Search/FTALIASUPDATE_Test.php tests/Predis/Command/Redis/Search/FTALTER_Test.php tests/Predis/Command/Redis/Search/FTCONFIG_Test.php tests/Predis/Command/Redis/Search/FTCREATE_Test.php tests/Predis/Command/Redis/Search/FTCURSOR_Test.php tests/Predis/Command/Redis/Search/FTDICTADD_Test.php tests/Predis/Command/Redis/Search/FTDICTDEL_Test.php tests/Predis/Command/Redis/Search/FTDICTDUMP_Test.php tests/Predis/Command/Redis/Search/FTDROPINDEX_Test.php tests/Predis/Command/Redis/Search/FTEXPLAIN_Test.php tests/Predis/Command/Redis/Search/FTHYBRID_Test.php tests/Predis/Command/Redis/Search/FTINFO_Test.php tests/Predis/Command/Redis/Search/FTPROFILE_Test.php tests/Predis/Command/Redis/Search/FTSEARCH_Test.php tests/Predis/Command/Redis/Search/FTSPELLCHECK_Test.php tests/Predis/Command/Redis/Search/FTSUGADD_Test.php tests/Predis/Command/Redis/Search/FTSUGDEL_Test.php tests/Predis/Command/Redis/Search/FTSUGGET_Test.php tests/Predis/Command/Redis/Search/FTSUGLEN_Test.php tests/Predis/Command/Redis/Search/FTSYNDUMP_Test.php tests/Predis/Command/Redis/Search/FTSYNUPDATE_Test.php tests/Predis/Command/Redis/Search/FTTAGVALS_Test.php tests/Predis/Command/Redis/Search/FT_LIST_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTADD_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTBYRANK_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTBYREVRANK_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTCDF_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTCREATE_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTINFO_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTMAX_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTMERGE_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTMIN_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTQUANTILE_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTRANK_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTRESET_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTREVRANK_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTTRIMMED_MEAN_Test.php tests/Predis/Command/Redis/TIME_Test.php tests/Predis/Command/Redis/TOUCH_Test.php tests/Predis/Command/Redis/TTL_Test.php tests/Predis/Command/Redis/TYPE_Test.php tests/Predis/Command/Redis/TimeSeries/TSADD_Test.php tests/Predis/Command/Redis/TimeSeries/TSALTER_Test.php tests/Predis/Command/Redis/TimeSeries/TSCREATERULE_Test.php tests/Predis/Command/Redis/TimeSeries/TSCREATE_Test.php tests/Predis/Command/Redis/TimeSeries/TSDECRBY_Test.php tests/Predis/Command/Redis/TimeSeries/TSDELETERULE_Test.php tests/Predis/Command/Redis/TimeSeries/TSDEL_Test.php tests/Predis/Command/Redis/TimeSeries/TSGET_Test.php tests/Predis/Command/Redis/TimeSeries/TSINCRBY_Test.php tests/Predis/Command/Redis/TimeSeries/TSINFO_Test.php tests/Predis/Command/Redis/TimeSeries/TSMADD_Test.php tests/Predis/Command/Redis/TimeSeries/TSMGET_Test.php tests/Predis/Command/Redis/TimeSeries/TSMRANGE_Test.php tests/Predis/Command/Redis/TimeSeries/TSMREVRANGE_Test.php tests/Predis/Command/Redis/TimeSeries/TSNRANGE_Test.php tests/Predis/Command/Redis/TimeSeries/TSNREVRANGE_Test.php tests/Predis/Command/Redis/TimeSeries/TSQUERYINDEX_Test.php tests/Predis/Command/Redis/TimeSeries/TSQUERYLABELS_Test.php tests/Predis/Command/Redis/TimeSeries/TSRANGE_Test.php tests/Predis/Command/Redis/TimeSeries/TSREAD_Test.php tests/Predis/Command/Redis/TimeSeries/TSREVRANGE_Test.php tests/Predis/Command/Redis/TopK/TOPKADD_Test.php tests/Predis/Command/Redis/TopK/TOPKINCRBY_Test.php tests/Predis/Command/Redis/TopK/TOPKINFO_Test.php tests/Predis/Command/Redis/TopK/TOPKLIST_Test.php tests/Predis/Command/Redis/TopK/TOPKQUERY_Test.php tests/Predis/Command/Redis/TopK/TOPKRESERVE_Test.php tests/Predis/Command/Redis/UNLINK_Test.php tests/Predis/Command/Redis/UNSUBSCRIBE_Test.php tests/Predis/Command/Redis/UNWATCH_Test.php tests/Predis/Command/Redis/VADD_Test.php tests/Predis/Command/Redis/VCARD_Test.php tests/Predis/Command/Redis/VDIM_Test.php tests/Predis/Command/Redis/VEMB_Test.php tests/Predis/Command/Redis/VGETATTR_Test.php tests/Predis/Command/Redis/VRANGE_Test.php tests/Predis/Command/Redis/VREM_Test.php tests/Predis/Command/Redis/VSETATTR_Test.php tests/Predis/Command/Redis/VSIM_Test.php tests/Predis/Command/Redis/WAITAOF_Test.php tests/Predis/Command/Redis/WATCH_Test.php tests/Predis/Command/Redis/XACKDEL_Test.php tests/Predis/Command/Redis/XACK_Test.php tests/Predis/Command/Redis/XADD_Test.php tests/Predis/Command/Redis/XAUTOCLAIM_Test.php tests/Predis/Command/Redis/XCFGSET_Test.php tests/Predis/Command/Redis/XCLAIM_Test.php tests/Predis/Command/Redis/XDELEX_Test.php tests/Predis/Command/Redis/XDEL_Test.php tests/Predis/Command/Redis/XGROUP_Test.php tests/Predis/Command/Redis/XINFO_Test.php tests/Predis/Command/Redis/XLEN_Test.php tests/Predis/Command/Redis/XNACK_Test.php tests/Predis/Command/Redis/XPENDING_Test.php tests/Predis/Command/Redis/XRANGE_Test.php tests/Predis/Command/Redis/XREADGROUP_CLAIM_Test.php tests/Predis/Command/Redis/XREADGROUP_Test.php tests/Predis/Command/Redis/XREAD_Test.php tests/Predis/Command/Redis/XREAD_V4_Test.php tests/Predis/Command/Redis/XREVRANGE_Test.php tests/Predis/Command/Redis/XSETID_Test.php tests/Predis/Command/Redis/XTRIM_Test.php tests/Predis/Command/Redis/ZADD_Test.php tests/Predis/Command/Redis/ZCARD_Test.php tests/Predis/Command/Redis/ZCOUNT_Test.php tests/Predis/Command/Redis/ZDIFFSTORE_Test.php tests/Predis/Command/Redis/ZDIFF_Test.php tests/Predis/Command/Redis/ZINCRBY_Test.php tests/Predis/Command/Redis/ZINTERCARD_Test.php tests/Predis/Command/Redis/ZINTERSTORE_Test.php tests/Predis/Command/Redis/ZINTER_Test.php tests/Predis/Command/Redis/ZLEXCOUNT_Test.php tests/Predis/Command/Redis/ZMOVEMEMBER_Test.php tests/Predis/Command/Redis/ZMOVE_Test.php tests/Predis/Command/Redis/ZMPOP_Test.php tests/Predis/Command/Redis/ZMSCORE_Test.php tests/Predis/Command/Redis/ZPOPMAX_Test.php tests/Predis/Command/Redis/ZPOPMIN_Test.php tests/Predis/Command/Redis/ZRANDMEMBER_Test.php tests/Predis/Command/Redis/ZRANGEBYLEX_Test.php tests/Predis/Command/Redis/ZRANGEBYSCORE_Test.php tests/Predis/Command/Redis/ZRANGESTORE_Test.php tests/Predis/Command/Redis/ZRANGE_Test.php tests/Predis/Command/Redis/ZRANK_Test.php tests/Predis/Command/Redis/ZREMRANGEBYLEX_Test.php tests/Predis/Command/Redis/ZREMRANGEBYRANK_Test.php tests/Predis/Command/Redis/ZREMRANGEBYSCORE_Test.php tests/Predis/Command/Redis/ZREM_Test.php tests/Predis/Command/Redis/ZREVRANGEBYLEX_Test.php tests/Predis/Command/Redis/ZREVRANGEBYSCORE_Test.php tests/Predis/Command/Redis/ZREVRANGE_Test.php tests/Predis/Command/Redis/ZREVRANK_Test.php tests/Predis/Command/Redis/ZSCAN_Test.php tests/Predis/Command/Redis/ZSCORE_Test.php tests/Predis/Command/Redis/ZUNIONSTORE_Test.php tests/Predis/Command/Redis/ZUNION_Test.php
//! Upstream: predis/predis tests/Predis/Command/Redis/BloomFilter/BFADD_Test.php tests/Predis/Command/Redis/BloomFilter/BFEXISTS_Test.php tests/Predis/Command/Redis/BloomFilter/BFINFO_Test.php tests/Predis/Command/Redis/BloomFilter/BFINSERT_Test.php tests/Predis/Command/Redis/BloomFilter/BFLOADCHUNK_Test.php tests/Predis/Command/Redis/BloomFilter/BFMADD_Test.php tests/Predis/Command/Redis/BloomFilter/BFMEXISTS_Test.php tests/Predis/Command/Redis/BloomFilter/BFRESERVE_Test.php tests/Predis/Command/Redis/BloomFilter/BFSCANDUMP_Test.php
//! Upstream: predis/predis tests/Predis/Command/Redis/CountMinSketch/CMSINCRBY_Test.php tests/Predis/Command/Redis/CountMinSketch/CMSINFO_Test.php tests/Predis/Command/Redis/CountMinSketch/CMSINITBYDIM_Test.php tests/Predis/Command/Redis/CountMinSketch/CMSINITBYPROB_Test.php tests/Predis/Command/Redis/CountMinSketch/CMSMERGE_Test.php tests/Predis/Command/Redis/CountMinSketch/CMSQUERY_Test.php
//! Upstream: predis/predis tests/Predis/Command/Redis/CuckooFilter/CFADDNX_Test.php tests/Predis/Command/Redis/CuckooFilter/CFADD_Test.php tests/Predis/Command/Redis/CuckooFilter/CFCOUNT_Test.php tests/Predis/Command/Redis/CuckooFilter/CFDEL_Test.php tests/Predis/Command/Redis/CuckooFilter/CFEXISTS_Test.php tests/Predis/Command/Redis/CuckooFilter/CFINFO_Test.php tests/Predis/Command/Redis/CuckooFilter/CFINSERTNX_Test.php tests/Predis/Command/Redis/CuckooFilter/CFINSERT_Test.php tests/Predis/Command/Redis/CuckooFilter/CFLOADCHUNK_Test.php tests/Predis/Command/Redis/CuckooFilter/CFMEXISTS_Test.php tests/Predis/Command/Redis/CuckooFilter/CFRESERVE_Test.php tests/Predis/Command/Redis/CuckooFilter/CFSCANDUMP_Test.php
//! Upstream: predis/predis tests/Predis/Command/Redis/Json/JSONARRAPPEND_Test.php tests/Predis/Command/Redis/Json/JSONARRINDEX_Test.php tests/Predis/Command/Redis/Json/JSONARRINSERT_Test.php tests/Predis/Command/Redis/Json/JSONARRLEN_Test.php tests/Predis/Command/Redis/Json/JSONARRPOP_Test.php tests/Predis/Command/Redis/Json/JSONARRTRIM_Test.php tests/Predis/Command/Redis/Json/JSONCLEAR_Test.php tests/Predis/Command/Redis/Json/JSONDEBUG_Test.php tests/Predis/Command/Redis/Json/JSONDEL_Test.php tests/Predis/Command/Redis/Json/JSONFORGET_Test.php tests/Predis/Command/Redis/Json/JSONGET_Test.php tests/Predis/Command/Redis/Json/JSONMERGE_Test.php tests/Predis/Command/Redis/Json/JSONMGET_Test.php tests/Predis/Command/Redis/Json/JSONMSET_Test.php tests/Predis/Command/Redis/Json/JSONNUMINCRBY_Test.php tests/Predis/Command/Redis/Json/JSONOBJKEYS_Test.php tests/Predis/Command/Redis/Json/JSONOBJLEN_Test.php tests/Predis/Command/Redis/Json/JSONRESP_Test.php tests/Predis/Command/Redis/Json/JSONSET_Test.php tests/Predis/Command/Redis/Json/JSONSTRAPPEND_Test.php tests/Predis/Command/Redis/Json/JSONSTRLEN_Test.php tests/Predis/Command/Redis/Json/JSONTOGGLE_Test.php tests/Predis/Command/Redis/Json/JSONTYPE_Test.php
//! Upstream: predis/predis tests/Predis/Command/Redis/Search/FTAGGREGATE_Test.php tests/Predis/Command/Redis/Search/FTALIASADD_Test.php tests/Predis/Command/Redis/Search/FTALIASDEL_Test.php tests/Predis/Command/Redis/Search/FTALIASUPDATE_Test.php tests/Predis/Command/Redis/Search/FTALTER_Test.php tests/Predis/Command/Redis/Search/FTCONFIG_Test.php tests/Predis/Command/Redis/Search/FTCREATE_Test.php tests/Predis/Command/Redis/Search/FTCURSOR_Test.php tests/Predis/Command/Redis/Search/FTDICTADD_Test.php tests/Predis/Command/Redis/Search/FTDICTDEL_Test.php tests/Predis/Command/Redis/Search/FTDICTDUMP_Test.php tests/Predis/Command/Redis/Search/FTDROPINDEX_Test.php tests/Predis/Command/Redis/Search/FTEXPLAIN_Test.php tests/Predis/Command/Redis/Search/FTINFO_Test.php tests/Predis/Command/Redis/Search/FTPROFILE_Test.php tests/Predis/Command/Redis/Search/FTSEARCH_Test.php tests/Predis/Command/Redis/Search/FTSPELLCHECK_Test.php tests/Predis/Command/Redis/Search/FTSUGADD_Test.php tests/Predis/Command/Redis/Search/FTSUGDEL_Test.php tests/Predis/Command/Redis/Search/FTSUGGET_Test.php tests/Predis/Command/Redis/Search/FTSUGLEN_Test.php tests/Predis/Command/Redis/Search/FTSYNDUMP_Test.php tests/Predis/Command/Redis/Search/FTSYNUPDATE_Test.php tests/Predis/Command/Redis/Search/FTTAGVALS_Test.php tests/Predis/Command/Redis/Search/FT_LIST_Test.php
//! Upstream: predis/predis tests/Predis/Command/Redis/TDigest/TDIGESTADD_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTBYRANK_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTBYREVRANK_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTCDF_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTCREATE_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTINFO_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTMAX_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTMERGE_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTMIN_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTQUANTILE_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTRANK_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTRESET_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTREVRANK_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTTRIMMED_MEAN_Test.php
//! Upstream: predis/predis tests/Predis/Command/Redis/TimeSeries/TSADD_Test.php tests/Predis/Command/Redis/TimeSeries/TSALTER_Test.php tests/Predis/Command/Redis/TimeSeries/TSCREATERULE_Test.php tests/Predis/Command/Redis/TimeSeries/TSCREATE_Test.php tests/Predis/Command/Redis/TimeSeries/TSDECRBY_Test.php tests/Predis/Command/Redis/TimeSeries/TSDELETERULE_Test.php tests/Predis/Command/Redis/TimeSeries/TSDEL_Test.php tests/Predis/Command/Redis/TimeSeries/TSGET_Test.php tests/Predis/Command/Redis/TimeSeries/TSINCRBY_Test.php tests/Predis/Command/Redis/TimeSeries/TSINFO_Test.php tests/Predis/Command/Redis/TimeSeries/TSMADD_Test.php tests/Predis/Command/Redis/TimeSeries/TSMGET_Test.php tests/Predis/Command/Redis/TimeSeries/TSMRANGE_Test.php tests/Predis/Command/Redis/TimeSeries/TSMREVRANGE_Test.php tests/Predis/Command/Redis/TimeSeries/TSQUERYINDEX_Test.php tests/Predis/Command/Redis/TimeSeries/TSRANGE_Test.php tests/Predis/Command/Redis/TimeSeries/TSREVRANGE_Test.php
//! Upstream: predis/predis tests/Predis/Command/Redis/TopK/TOPKADD_Test.php tests/Predis/Command/Redis/TopK/TOPKINCRBY_Test.php tests/Predis/Command/Redis/TopK/TOPKINFO_Test.php tests/Predis/Command/Redis/TopK/TOPKLIST_Test.php tests/Predis/Command/Redis/TopK/TOPKQUERY_Test.php tests/Predis/Command/Redis/TopK/TOPKRESERVE_Test.php

use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, ops};
use php2rs_predis_predis::{Client, Command, Exception};
use rstest::rstest;

use crate::recording::{
    array, decoded, is_outcome, ledger_names, member, recording, replay_all, text,
};
use crate::support::{Server, reply, server};

/// The ledger's name of the replay.
const REPLAY: &str = "crates/predis/tests/connected_command_test.rs::replays_upstreams_calls";

const RECORDINGS: &[&str] = &[
    "connected/cluster",
    "connected/redis_6",
    "connected/redis_8",
];

/// The time since the epoch.
fn now() -> Duration {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap()
}

/// Waits for the start of a second, as the recorder does for the first
/// `time()` of a test: the second.
fn clock() -> i64 {
    let rest = 1_000 - u64::from(now().subsec_millis());
    thread::sleep(Duration::from_millis(rest));
    i64::try_from(now().as_secs()).unwrap()
}

/// What a recording leaves open, for a run of a test.
#[derive(Default)]
struct Run {
    clients: Vec<Client>,
    /// The test's clock: the start of a second.
    clock: i64,
    /// The ids that the server made.
    made: Vec<Value>,
}

impl Run {
    /// `recorded` with the times and the ids of this run: `{"clock": 2}`
    /// is two seconds after the clock (`then`: and the rest of an id),
    /// `clock_ms` the same in milliseconds, `{"made": 0}` the first id.
    fn resolved(&self, recorded: &Value) -> Value {
        let Value::Array(json) = recorded else {
            return recorded.clone();
        };
        if let Some(number) = member(json, "made") {
            let number = usize::try_from(ops::to_int(number)).unwrap();
            return self.made.get(number).cloned().unwrap_or_default();
        }
        for (name, unit) in [("clock", 1), ("clock_ms", 1_000)] {
            match member(json, name) {
                Some(Value::Float(distance)) => {
                    return Value::Float(ops::to_float(&Value::Int(self.clock * unit)) + distance);
                }
                Some(distance) => {
                    let time = self.clock * unit + ops::to_int(distance);
                    return member(json, "then").map_or(Value::Int(time), |_| {
                        Value::from(format!("{time}{}", text(json, "then")))
                    });
                }
                None => {}
            }
        }
        json.iter()
            .map(|(key, value)| (key.clone(), self.resolved(value)))
            .collect::<PhpArray>()
            .into()
    }

    /// Keeps the next id if `recorded` has one, from the same place of the
    /// reply `actual`.
    fn keep_made(&mut self, recorded: &Value, actual: &Value) {
        let Value::Array(json) = recorded else {
            return;
        };
        if let Some(number) = member(json, "made") {
            if ops::to_int(number) == i64::try_from(self.made.len()).unwrap() {
                self.made.push(actual.clone());
            }
        } else if let Some(actual) = actual.as_array().filter(|_| json.is_list()) {
            for (recorded, actual) in json.values().zip(actual.values()) {
                self.keep_made(recorded, actual);
            }
        }
    }
}

/// A recorded argument; `command` is a command, as its id and arguments.
fn command(argument: &Value) -> Option<Command> {
    let parts = array(member(argument.as_array()?, "command")?);
    let id = parts.get(&Key::Int(0)).and_then(Value::as_string)?;
    // FT.HYBRID is the method fthybrid()
    let id = id.to_string_lossy().replace('.', "");
    let mut command = Command::instance(&id).unwrap();
    command.set_raw_arguments(array(&decoded(parts.get(&Key::Int(1))?)).clone());
    Some(command)
}

/// The recorded call on `client`, or on the container or the connection
/// that it names.
fn call(client: &Client, event: &PhpArray, with: &PhpArray) -> Result<Value, Exception> {
    let method = text(event, "call");
    if let Some(command) = with.values().next().and_then(command) {
        assert_eq!("executeCommand", method);
        let reply = if member(event, "connection").is_some() {
            client.connection().execute(&command)
        } else {
            client.execute_command(&command)
        };
        return reply.map(php2rs_predis_predis::Response::into_value);
    }
    if method == "pipeline" || method == "transaction" {
        return block(client, &method, array(with.values().next().unwrap()));
    }
    let with: Vec<Value> = with.values().map(decoded).collect();
    if member(event, "connection").is_some() {
        let node = client.connection().as_node().expect("one server");
        return match &*method {
            "disconnect" => {
                node.disconnect();
                Ok(Value::Null)
            }
            "getSessionCommands" => {
                let commands = node.session_commands().into_iter();
                let commands =
                    commands.map(|(id, command)| (Key::from(id), command.class().into()));
                Ok(Value::Array(commands.collect()))
            }
            "removeSessionCommandsByPrefix" => {
                let prefix = ops::to_string(&with[0]).unwrap();
                node.remove_session_commands_by_prefix(&prefix.to_string_lossy());
                Ok(Value::Null)
            }
            other => panic!("the connection has no {other}()"),
        };
    }
    if method == "executeRaw" {
        let arguments: Vec<Value> = array(&with[0]).values().cloned().collect();
        return client.execute_raw(&arguments).map(|(reply, _)| reply);
    }
    let reply = if member(event, "container").is_some() {
        client
            .container(&text(event, "container"))?
            .call(&method, with)
    } else {
        client.call(&method, with)
    };
    reply.map(php2rs_predis_predis::Response::into_value)
}

/// Gives the recorded commands to a pipeline or a transaction.
fn block(client: &Client, method: &str, commands: &PhpArray) -> Result<Value, Exception> {
    let commands: Vec<(String, Vec<Value>)> = commands
        .values()
        .map(|command| {
            let Value::Array(command) = decoded(command) else {
                panic!("a command of a {method}");
            };
            let mut parts = command.values();
            let (id, arguments) = (parts.next().unwrap(), parts.next().unwrap());
            (
                ops::to_string(id).unwrap().to_string_lossy().into_owned(),
                array(arguments).values().cloned().collect(),
            )
        })
        .collect();
    let replies = if method == "pipeline" {
        let commands = commands
            .iter()
            .map(|(id, arguments)| (id.as_str(), arguments.clone()));
        client.pipeline(commands.collect())?
    } else {
        let replies = client.transaction_with(None, |transaction| {
            for (id, arguments) in &commands {
                transaction.call(id, arguments.clone())?;
            }
            Ok(())
        })?;
        replies.expect("an executed transaction")
    };
    let replies = replies
        .into_iter()
        .map(php2rs_predis_predis::Response::into_value);
    Ok(Value::Array(PhpArray::list(replies)))
}

/// Replays a test: the first call with another outcome than PHP's.
fn replay(server: &Server, case: &PhpArray) -> Result<(), String> {
    let mut run = Run::default();
    // as the recorder does: FLUSHDB clears one node of a cluster only
    for master in server.masters() {
        reply(master.call("flushall", Vec::new()));
    }
    for event in array(member(case, "events").unwrap()).values() {
        let recorded = array(event);
        if member(recorded, "clock").is_some() {
            run.clock = clock();
        } else if let Some(seconds) = member(recorded, "sleep") {
            thread::sleep(Duration::from_secs_f64(ops::to_float(seconds)));
        } else if let Some(parameters) = member(recorded, "client") {
            let options = member(recorded, "options").map(decoded);
            let options = options
                .as_ref()
                .map_or_else(PhpArray::new, |given| array(given).clone());
            run.clients
                .push(server.client_with(array(&decoded(parameters)), &options));
        } else {
            let on = member(recorded, "on").map_or(0, ops::to_int);
            let client = run.clients[usize::try_from(on).unwrap()].clone();
            let with = run.resolved(member(recorded, "with").unwrap());
            let actual = call(&client, recorded, array(&with));
            if let (Some(returns), Ok(actual)) = (member(recorded, "returns"), &actual) {
                run.keep_made(returns, actual);
            }
            let event = run.resolved(event);
            is_outcome(array(&event), &actual).map_err(|difference| {
                format!("{}({with:?}){difference}", text(recorded, "call"))
            })?;
        }
    }
    Ok(())
}

#[rstest]
#[case::cluster("cluster")]
#[case::redis_6("redis_6")]
#[case::redis_8("redis_8")]
fn replays_upstreams_calls(#[case] name: &str) {
    let Some((_guard, server)) = server(name) else {
        return;
    };
    replay_all(&recording(&format!("connected/{name}")), |case| {
        replay(&server, case)
    });
}

#[test]
fn the_ledger_names_the_recorded_tests() {
    ledger_names(RECORDINGS, REPLAY);
}
