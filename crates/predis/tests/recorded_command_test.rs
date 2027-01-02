//! The upstream tests of the command classes, of their traits, argument
//! objects and strategies that need no server, replayed.
//!
//! `oracle/recorders/command_tests.php` runs upstream's own test classes
//! in PHP, each test with each of its data sets, and records every call
//! that a test makes on its command (or argument builder, or strategy):
//! the arguments, and what the call returned or threw. [`replays_upstreams_calls`] makes the same calls on
//! the Rust commands and compares each result as `===` does, so it covers
//! the whole of each test. `tests/data/command/` has the recordings, one
//! line for each test and data set.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/ACL_Test.php tests/Predis/Command/Redis/APPEND_Test.php tests/Predis/Command/Redis/AUTH_Test.php tests/Predis/Command/Redis/BGREWRITEAOF_Test.php tests/Predis/Command/Redis/BGSAVE_Test.php tests/Predis/Command/Redis/BITCOUNT_Test.php tests/Predis/Command/Redis/BITFIELD_RO_Test.php tests/Predis/Command/Redis/BITFIELD_Test.php tests/Predis/Command/Redis/BITOP_Test.php tests/Predis/Command/Redis/BITPOS_Test.php tests/Predis/Command/Redis/BLMOVE_Test.php tests/Predis/Command/Redis/BLMPOP_Test.php tests/Predis/Command/Redis/BLPOP_Test.php tests/Predis/Command/Redis/BRPOPLPUSH_Test.php tests/Predis/Command/Redis/BRPOP_Test.php tests/Predis/Command/Redis/BZMPOP_Test.php tests/Predis/Command/Redis/BZPOPMAX_Test.php tests/Predis/Command/Redis/BZPOPMIN_Test.php tests/Predis/Command/Redis/CLIENT_Test.php tests/Predis/Command/Redis/CLUSTER_Test.php tests/Predis/Command/Redis/COMMAND_Test.php tests/Predis/Command/Redis/CONFIG_Test.php tests/Predis/Command/Redis/COPY_Test.php tests/Predis/Command/Redis/DBSIZE_Test.php tests/Predis/Command/Redis/DECRBY_Test.php tests/Predis/Command/Redis/DECR_Test.php tests/Predis/Command/Redis/DEL_Test.php tests/Predis/Command/Redis/DISCARD_Test.php tests/Predis/Command/Redis/DUMP_Test.php tests/Predis/Command/Redis/ECHO_Test.php tests/Predis/Command/Redis/EVALSHA_RO_Test.php tests/Predis/Command/Redis/EVALSHA_Test.php tests/Predis/Command/Redis/EVAL_RO_Test.php tests/Predis/Command/Redis/EVAL_Test.php tests/Predis/Command/Redis/EXEC_Test.php tests/Predis/Command/Redis/EXISTS_Test.php tests/Predis/Command/Redis/EXPIREAT_Test.php tests/Predis/Command/Redis/EXPIRETIME_Test.php tests/Predis/Command/Redis/EXPIRE_Test.php tests/Predis/Command/Redis/FAILOVER_Test.php tests/Predis/Command/Redis/FCALL_RO_Test.php tests/Predis/Command/Redis/FCALL_Test.php tests/Predis/Command/Redis/FLUSHALL_Test.php tests/Predis/Command/Redis/FLUSHDB_Test.php tests/Predis/Command/Redis/FUNCTIONS_Test.php tests/Predis/Command/Redis/GEOADD_Test.php tests/Predis/Command/Redis/GEODIST_Test.php tests/Predis/Command/Redis/GEOHASH_Test.php tests/Predis/Command/Redis/GEOPOS_Test.php tests/Predis/Command/Redis/GEORADIUSBYMEMBER_Test.php tests/Predis/Command/Redis/GEORADIUS_Test.php tests/Predis/Command/Redis/GEOSEARCHSTORE_Test.php tests/Predis/Command/Redis/GEOSEARCH_Test.php tests/Predis/Command/Redis/GETBIT_Test.php tests/Predis/Command/Redis/GETDEL_Test.php tests/Predis/Command/Redis/GETEX_Test.php tests/Predis/Command/Redis/GETRANGE_Test.php tests/Predis/Command/Redis/GETSET_Test.php tests/Predis/Command/Redis/GET_Test.php tests/Predis/Command/Redis/HDEL_Test.php tests/Predis/Command/Redis/HEXISTS_Test.php tests/Predis/Command/Redis/HEXPIREAT_Test.php tests/Predis/Command/Redis/HEXPIRETIME_Test.php tests/Predis/Command/Redis/HEXPIRE_Test.php tests/Predis/Command/Redis/HGETALL_Test.php tests/Predis/Command/Redis/HGETDEL_Test.php tests/Predis/Command/Redis/HGETEX_Test.php tests/Predis/Command/Redis/HGET_Test.php tests/Predis/Command/Redis/HINCRBYFLOAT_Test.php tests/Predis/Command/Redis/HINCRBY_Test.php tests/Predis/Command/Redis/HKEYS_Test.php tests/Predis/Command/Redis/HLEN_Test.php tests/Predis/Command/Redis/HMGET_Test.php tests/Predis/Command/Redis/HMSET_Test.php tests/Predis/Command/Redis/HPERSIST_Test.php tests/Predis/Command/Redis/HPEXPIREAT_Test.php tests/Predis/Command/Redis/HPEXPIRETIME_Test.php tests/Predis/Command/Redis/HPEXPIRE_Test.php tests/Predis/Command/Redis/HPTTL_Test.php tests/Predis/Command/Redis/HRANDFIELD_Test.php tests/Predis/Command/Redis/HSCAN_Test.php tests/Predis/Command/Redis/HSETEX_Test.php tests/Predis/Command/Redis/HSETNX_Test.php tests/Predis/Command/Redis/HSET_Test.php tests/Predis/Command/Redis/HSTRLEN_Test.php tests/Predis/Command/Redis/HTTL_Test.php tests/Predis/Command/Redis/HVALS_Test.php tests/Predis/Command/Redis/INCRBYFLOAT_Test.php tests/Predis/Command/Redis/INCRBY_Test.php tests/Predis/Command/Redis/INCR_Test.php tests/Predis/Command/Redis/INFO_Test.php tests/Predis/Command/Redis/KEYS_Test.php tests/Predis/Command/Redis/LASTSAVE_Test.php tests/Predis/Command/Redis/LCS_Test.php tests/Predis/Command/Redis/LINDEX_Test.php tests/Predis/Command/Redis/LINSERT_Test.php tests/Predis/Command/Redis/LLEN_Test.php tests/Predis/Command/Redis/LMOVE_Test.php tests/Predis/Command/Redis/LMPOP_Test.php tests/Predis/Command/Redis/LPOP_Test.php tests/Predis/Command/Redis/LPUSHX_Test.php tests/Predis/Command/Redis/LPUSH_Test.php tests/Predis/Command/Redis/LRANGE_Test.php tests/Predis/Command/Redis/LREM_Test.php tests/Predis/Command/Redis/LSET_Test.php tests/Predis/Command/Redis/LTRIM_Test.php tests/Predis/Command/Redis/MGET_Test.php tests/Predis/Command/Redis/MIGRATE_Test.php tests/Predis/Command/Redis/MONITOR_Test.php tests/Predis/Command/Redis/MOVE_Test.php tests/Predis/Command/Redis/MSETNX_Test.php tests/Predis/Command/Redis/MSET_Test.php tests/Predis/Command/Redis/MULTI_Test.php tests/Predis/Command/Redis/OBJECT_Test.php tests/Predis/Command/Redis/PERSIST_Test.php tests/Predis/Command/Redis/PEXPIREAT_Test.php tests/Predis/Command/Redis/PEXPIRETIME_Test.php tests/Predis/Command/Redis/PEXPIRE_Test.php tests/Predis/Command/Redis/PFADD_Test.php tests/Predis/Command/Redis/PFCOUNT_Test.php tests/Predis/Command/Redis/PFMERGE_Test.php tests/Predis/Command/Redis/PING_Test.php tests/Predis/Command/Redis/PSETEX_Test.php tests/Predis/Command/Redis/PSUBSCRIBE_Test.php tests/Predis/Command/Redis/PTTL_Test.php tests/Predis/Command/Redis/PUBLISH_Test.php tests/Predis/Command/Redis/PUBSUB_Test.php tests/Predis/Command/Redis/PUNSUBSCRIBE_Test.php tests/Predis/Command/Redis/QUIT_Test.php tests/Predis/Command/Redis/RANDOMKEY_Test.php tests/Predis/Command/Redis/RENAMENX_Test.php tests/Predis/Command/Redis/RENAME_Test.php tests/Predis/Command/Redis/RESTORE_Test.php tests/Predis/Command/Redis/RPOPLPUSH_Test.php tests/Predis/Command/Redis/RPOP_Test.php tests/Predis/Command/Redis/RPUSHX_Test.php tests/Predis/Command/Redis/RPUSH_Test.php tests/Predis/Command/Redis/SADD_Test.php tests/Predis/Command/Redis/SAVE_Test.php tests/Predis/Command/Redis/SCAN_Test.php tests/Predis/Command/Redis/SCARD_Test.php tests/Predis/Command/Redis/SCRIPT_Test.php tests/Predis/Command/Redis/SDIFFSTORE_Test.php tests/Predis/Command/Redis/SDIFF_Test.php tests/Predis/Command/Redis/SELECT_Test.php tests/Predis/Command/Redis/SENTINEL_Test.php tests/Predis/Command/Redis/SETBIT_Test.php tests/Predis/Command/Redis/SETEX_Test.php tests/Predis/Command/Redis/SETNX_Test.php tests/Predis/Command/Redis/SETRANGE_Test.php tests/Predis/Command/Redis/SET_Test.php tests/Predis/Command/Redis/SHUTDOWN_Test.php tests/Predis/Command/Redis/SINTERCARD_Test.php tests/Predis/Command/Redis/SINTERSTORE_Test.php tests/Predis/Command/Redis/SINTER_Test.php tests/Predis/Command/Redis/SISMEMBER_Test.php tests/Predis/Command/Redis/SLAVEOF_Test.php tests/Predis/Command/Redis/SLOWLOG_Test.php tests/Predis/Command/Redis/SMEMBERS_Test.php tests/Predis/Command/Redis/SMISMEMBER_Test.php tests/Predis/Command/Redis/SMOVE_Test.php tests/Predis/Command/Redis/SORT_RO_Test.php tests/Predis/Command/Redis/SORT_Test.php tests/Predis/Command/Redis/SPOP_Test.php tests/Predis/Command/Redis/SRANDMEMBER_Test.php tests/Predis/Command/Redis/SREM_Test.php tests/Predis/Command/Redis/SSCAN_Test.php tests/Predis/Command/Redis/STRLEN_Test.php tests/Predis/Command/Redis/SUBSCRIBE_Test.php tests/Predis/Command/Redis/SUBSTR_Test.php tests/Predis/Command/Redis/SUNIONSTORE_Test.php tests/Predis/Command/Redis/SUNION_Test.php tests/Predis/Command/Redis/TIME_Test.php tests/Predis/Command/Redis/TOUCH_Test.php tests/Predis/Command/Redis/TTL_Test.php tests/Predis/Command/Redis/TYPE_Test.php tests/Predis/Command/Redis/UNSUBSCRIBE_Test.php tests/Predis/Command/Redis/UNWATCH_Test.php tests/Predis/Command/Redis/WATCH_Test.php tests/Predis/Command/Redis/XADD_Test.php tests/Predis/Command/Redis/XDEL_Test.php tests/Predis/Command/Redis/XLEN_Test.php tests/Predis/Command/Redis/XRANGE_Test.php tests/Predis/Command/Redis/XREAD_Test.php tests/Predis/Command/Redis/XREVRANGE_Test.php tests/Predis/Command/Redis/XTRIM_Test.php tests/Predis/Command/Redis/ZADD_Test.php tests/Predis/Command/Redis/ZCARD_Test.php tests/Predis/Command/Redis/ZCOUNT_Test.php tests/Predis/Command/Redis/ZDIFFSTORE_Test.php tests/Predis/Command/Redis/ZINCRBY_Test.php tests/Predis/Command/Redis/ZINTERCARD_Test.php tests/Predis/Command/Redis/ZINTERSTORE_Test.php tests/Predis/Command/Redis/ZINTER_Test.php tests/Predis/Command/Redis/ZLEXCOUNT_Test.php tests/Predis/Command/Redis/ZMPOP_Test.php tests/Predis/Command/Redis/ZMSCORE_Test.php tests/Predis/Command/Redis/ZPOPMAX_Test.php tests/Predis/Command/Redis/ZPOPMIN_Test.php tests/Predis/Command/Redis/ZRANGEBYLEX_Test.php tests/Predis/Command/Redis/ZRANGEBYSCORE_Test.php tests/Predis/Command/Redis/ZRANGESTORE_Test.php tests/Predis/Command/Redis/ZRANGE_Test.php tests/Predis/Command/Redis/ZRANK_Test.php tests/Predis/Command/Redis/ZREMRANGEBYLEX_Test.php tests/Predis/Command/Redis/ZREMRANGEBYRANK_Test.php tests/Predis/Command/Redis/ZREMRANGEBYSCORE_Test.php tests/Predis/Command/Redis/ZREM_Test.php tests/Predis/Command/Redis/ZREVRANGEBYLEX_Test.php tests/Predis/Command/Redis/ZREVRANGEBYSCORE_Test.php tests/Predis/Command/Redis/ZREVRANGE_Test.php tests/Predis/Command/Redis/ZREVRANK_Test.php tests/Predis/Command/Redis/ZSCAN_Test.php tests/Predis/Command/Redis/ZSCORE_Test.php tests/Predis/Command/Redis/ZUNIONSTORE_Test.php tests/Predis/Command/Redis/ZUNION_Test.php tests/Predis/Command/Argument/Search/CollectArgumentsTest.php tests/Predis/Command/Argument/TimeSeries/NRangeArgumentsTest.php tests/Predis/Command/Argument/TimeSeries/ReadArgumentsTest.php tests/Predis/Command/Redis/ARCOUNT_Test.php tests/Predis/Command/Redis/ARDELRANGE_Test.php tests/Predis/Command/Redis/ARDEL_Test.php tests/Predis/Command/Redis/ARGETRANGE_Test.php tests/Predis/Command/Redis/ARGET_Test.php tests/Predis/Command/Redis/ARGREP_Test.php tests/Predis/Command/Redis/ARINFO_Test.php tests/Predis/Command/Redis/ARINSERT_Test.php tests/Predis/Command/Redis/ARLASTITEMS_Test.php tests/Predis/Command/Redis/ARLEN_Test.php tests/Predis/Command/Redis/ARMGET_Test.php tests/Predis/Command/Redis/ARMSET_Test.php tests/Predis/Command/Redis/ARNEXT_Test.php tests/Predis/Command/Redis/AROP_Test.php tests/Predis/Command/Redis/ARRING_Test.php tests/Predis/Command/Redis/ARSCAN_Test.php tests/Predis/Command/Redis/ARSEEK_Test.php tests/Predis/Command/Redis/ARSET_Test.php tests/Predis/Command/Redis/BITRANGEINTARRAY_Test.php tests/Predis/Command/Redis/BLESS_Test.php tests/Predis/Command/Redis/BLMOVEM_Test.php tests/Predis/Command/Redis/BZMOVE_Test.php tests/Predis/Command/Redis/DELEX_Test.php tests/Predis/Command/Redis/DIGEST_Test.php tests/Predis/Command/Redis/HIMPORT_Test.php tests/Predis/Command/Redis/HOTKEYS_Test.php tests/Predis/Command/Redis/INCREX_Test.php tests/Predis/Command/Redis/LMOVEM_Test.php tests/Predis/Command/Redis/MSETEX_Test.php tests/Predis/Command/Redis/SADDEX_Test.php tests/Predis/Command/Redis/SDIFFCARD_Test.php tests/Predis/Command/Redis/SEXPIREAT_Test.php tests/Predis/Command/Redis/SEXPIRETIME_Test.php tests/Predis/Command/Redis/SEXPIRE_Test.php tests/Predis/Command/Redis/SPERSIST_Test.php tests/Predis/Command/Redis/SPEXPIREAT_Test.php tests/Predis/Command/Redis/SPEXPIRETIME_Test.php tests/Predis/Command/Redis/SPEXPIRE_Test.php tests/Predis/Command/Redis/SPTTL_Test.php tests/Predis/Command/Redis/SPUBLISH_Test.php tests/Predis/Command/Redis/SSUBSCRIBE_Test.php tests/Predis/Command/Redis/STTL_Test.php tests/Predis/Command/Redis/SUNIONCARD_Test.php tests/Predis/Command/Redis/SUNSUBSCRIBE_Test.php tests/Predis/Command/Redis/Search/FTALIASLIST_Test.php tests/Predis/Command/Redis/TimeSeries/TSNRANGE_Test.php tests/Predis/Command/Redis/TimeSeries/TSNREVRANGE_Test.php tests/Predis/Command/Redis/TimeSeries/TSQUERYLABELS_Test.php tests/Predis/Command/Redis/TimeSeries/TSREAD_Test.php tests/Predis/Command/Redis/UNLINK_Test.php tests/Predis/Command/Redis/VADD_Test.php tests/Predis/Command/Redis/VCARD_Test.php tests/Predis/Command/Redis/VDIM_Test.php tests/Predis/Command/Redis/VEMB_Test.php tests/Predis/Command/Redis/VGETATTR_Test.php tests/Predis/Command/Redis/VINFO_Test.php tests/Predis/Command/Redis/VLINKS_Test.php tests/Predis/Command/Redis/VRANDMEMBER_Test.php tests/Predis/Command/Redis/VRANGE_Test.php tests/Predis/Command/Redis/VREM_Test.php tests/Predis/Command/Redis/VSETATTR_Test.php tests/Predis/Command/Redis/VSIM_Test.php tests/Predis/Command/Redis/XACKDEL_Test.php tests/Predis/Command/Redis/XACK_Test.php tests/Predis/Command/Redis/XAUTOCLAIM_Test.php tests/Predis/Command/Redis/XCFGSET_Test.php tests/Predis/Command/Redis/XCLAIM_Test.php tests/Predis/Command/Redis/XDELEX_Test.php tests/Predis/Command/Redis/XGROUP_Test.php tests/Predis/Command/Redis/XINFO_Test.php tests/Predis/Command/Redis/XNACK_Test.php tests/Predis/Command/Redis/XPENDING_Test.php tests/Predis/Command/Redis/XREADGROUP_CLAIM_Test.php tests/Predis/Command/Redis/XREADGROUP_Test.php tests/Predis/Command/Redis/XREAD_V4_Test.php tests/Predis/Command/Redis/XSETID_Test.php tests/Predis/Command/Redis/ZDIFF_Test.php tests/Predis/Command/Redis/ZMOVEMEMBER_Test.php tests/Predis/Command/Redis/ZMOVE_Test.php tests/Predis/Command/Redis/ZRANDMEMBER_Test.php
//! Upstream: predis/predis tests/Predis/Command/Redis/AbstractCommand/BZPOPBaseTest.php
//! Upstream: predis/predis tests/Predis/Command/Redis/BloomFilter/BFADD_Test.php tests/Predis/Command/Redis/BloomFilter/BFEXISTS_Test.php tests/Predis/Command/Redis/BloomFilter/BFINFO_Test.php tests/Predis/Command/Redis/BloomFilter/BFINSERT_Test.php tests/Predis/Command/Redis/BloomFilter/BFLOADCHUNK_Test.php tests/Predis/Command/Redis/BloomFilter/BFMADD_Test.php tests/Predis/Command/Redis/BloomFilter/BFMEXISTS_Test.php tests/Predis/Command/Redis/BloomFilter/BFRESERVE_Test.php tests/Predis/Command/Redis/BloomFilter/BFSCANDUMP_Test.php
//! Upstream: predis/predis tests/Predis/Command/Redis/CountMinSketch/CMSINCRBY_Test.php tests/Predis/Command/Redis/CountMinSketch/CMSINFO_Test.php tests/Predis/Command/Redis/CountMinSketch/CMSINITBYDIM_Test.php tests/Predis/Command/Redis/CountMinSketch/CMSINITBYPROB_Test.php tests/Predis/Command/Redis/CountMinSketch/CMSMERGE_Test.php tests/Predis/Command/Redis/CountMinSketch/CMSQUERY_Test.php
//! Upstream: predis/predis tests/Predis/Command/Redis/CuckooFilter/CFADDNX_Test.php tests/Predis/Command/Redis/CuckooFilter/CFADD_Test.php tests/Predis/Command/Redis/CuckooFilter/CFCOUNT_Test.php tests/Predis/Command/Redis/CuckooFilter/CFDEL_Test.php tests/Predis/Command/Redis/CuckooFilter/CFEXISTS_Test.php tests/Predis/Command/Redis/CuckooFilter/CFINFO_Test.php tests/Predis/Command/Redis/CuckooFilter/CFINSERTNX_Test.php tests/Predis/Command/Redis/CuckooFilter/CFINSERT_Test.php tests/Predis/Command/Redis/CuckooFilter/CFLOADCHUNK_Test.php tests/Predis/Command/Redis/CuckooFilter/CFMEXISTS_Test.php tests/Predis/Command/Redis/CuckooFilter/CFRESERVE_Test.php tests/Predis/Command/Redis/CuckooFilter/CFSCANDUMP_Test.php
//! Upstream: predis/predis tests/Predis/Command/Redis/Json/JSONARRAPPEND_Test.php tests/Predis/Command/Redis/Json/JSONARRINDEX_Test.php tests/Predis/Command/Redis/Json/JSONARRINSERT_Test.php tests/Predis/Command/Redis/Json/JSONARRLEN_Test.php tests/Predis/Command/Redis/Json/JSONARRPOP_Test.php tests/Predis/Command/Redis/Json/JSONARRTRIM_Test.php tests/Predis/Command/Redis/Json/JSONCLEAR_Test.php tests/Predis/Command/Redis/Json/JSONDEBUG_Test.php tests/Predis/Command/Redis/Json/JSONDEL_Test.php tests/Predis/Command/Redis/Json/JSONFORGET_Test.php tests/Predis/Command/Redis/Json/JSONGET_Test.php tests/Predis/Command/Redis/Json/JSONMERGE_Test.php tests/Predis/Command/Redis/Json/JSONMGET_Test.php tests/Predis/Command/Redis/Json/JSONMSET_Test.php tests/Predis/Command/Redis/Json/JSONNUMINCRBY_Test.php tests/Predis/Command/Redis/Json/JSONOBJKEYS_Test.php tests/Predis/Command/Redis/Json/JSONOBJLEN_Test.php tests/Predis/Command/Redis/Json/JSONRESP_Test.php tests/Predis/Command/Redis/Json/JSONSET_Test.php tests/Predis/Command/Redis/Json/JSONSTRAPPEND_Test.php tests/Predis/Command/Redis/Json/JSONSTRLEN_Test.php tests/Predis/Command/Redis/Json/JSONTOGGLE_Test.php tests/Predis/Command/Redis/Json/JSONTYPE_Test.php
//! Upstream: predis/predis tests/Predis/Command/Redis/TDigest/TDIGESTADD_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTBYRANK_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTBYREVRANK_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTCDF_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTCREATE_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTINFO_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTMAX_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTMERGE_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTMIN_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTQUANTILE_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTRANK_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTRESET_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTREVRANK_Test.php tests/Predis/Command/Redis/TDigest/TDIGESTTRIMMED_MEAN_Test.php
//! Upstream: predis/predis tests/Predis/Command/Redis/TopK/TOPKADD_Test.php tests/Predis/Command/Redis/TopK/TOPKINCRBY_Test.php tests/Predis/Command/Redis/TopK/TOPKINFO_Test.php tests/Predis/Command/Redis/TopK/TOPKLIST_Test.php tests/Predis/Command/Redis/TopK/TOPKQUERY_Test.php tests/Predis/Command/Redis/TopK/TOPKRESERVE_Test.php
//! Upstream: predis/predis tests/Predis/Command/Traits/AggregateTest.php tests/Predis/Command/Traits/BitByteTest.php tests/Predis/Command/Traits/ByLexByScoreTest.php tests/Predis/Command/Traits/CountTest.php tests/Predis/Command/Traits/DbTest.php tests/Predis/Command/Traits/KeysTest.php tests/Predis/Command/Traits/LeftRightTest.php tests/Predis/Command/Traits/MinMaxModifierTest.php tests/Predis/Command/Traits/ReplaceTest.php tests/Predis/Command/Traits/RevTest.php tests/Predis/Command/Traits/StoredistTest.php tests/Predis/Command/Traits/TimeoutTest.php tests/Predis/Command/Traits/WeightsTest.php
//! Upstream: predis/predis tests/Predis/Command/Traits/BloomFilters/BucketSizeTest.php tests/Predis/Command/Traits/BloomFilters/CapacityTest.php tests/Predis/Command/Traits/BloomFilters/ErrorTest.php tests/Predis/Command/Traits/BloomFilters/ExpansionTest.php tests/Predis/Command/Traits/BloomFilters/ItemsTest.php tests/Predis/Command/Traits/BloomFilters/MaxIterationsTest.php tests/Predis/Command/Traits/BloomFilters/NoCreateTest.php
//! Upstream: predis/predis tests/Predis/Command/Traits/By/ByArgumentTest.php tests/Predis/Command/Traits/By/GeoByTest.php
//! Upstream: predis/predis tests/Predis/Command/Traits/From/GeoFromTest.php
//! Upstream: predis/predis tests/Predis/Command/Traits/Get/GetTest.php
//! Upstream: predis/predis tests/Predis/Command/Traits/Json/IndentTest.php tests/Predis/Command/Traits/Json/NewlineTest.php tests/Predis/Command/Traits/Json/NxXxArgumentTest.php tests/Predis/Command/Traits/Json/SpaceTest.php
//! Upstream: predis/predis tests/Predis/Command/Traits/Limit/LimitObjectTest.php tests/Predis/Command/Traits/Limit/LimitTest.php
//! Upstream: predis/predis tests/Predis/Command/Traits/To/ServerToTest.php
//! Upstream: predis/predis tests/Predis/Command/Traits/With/WithCoordTest.php tests/Predis/Command/Traits/With/WithDistTest.php tests/Predis/Command/Traits/With/WithHashTest.php tests/Predis/Command/Traits/With/WithScoresTest.php
//! Upstream: predis/predis tests/Predis/Command/Argument/Search/AggregateArgumentsTest.php tests/Predis/Command/Argument/Search/CommonArgumentsTest.php tests/Predis/Command/Argument/Search/CreateArgumentsTest.php tests/Predis/Command/Argument/Search/CursorArgumentsTest.php tests/Predis/Command/Argument/Search/DropArgumentsTest.php tests/Predis/Command/Argument/Search/ProfileArgumentsTest.php tests/Predis/Command/Argument/Search/SearchArgumentsTest.php tests/Predis/Command/Argument/Search/SpellcheckArgumentsTest.php tests/Predis/Command/Argument/Search/SugAddArgumentsTest.php tests/Predis/Command/Argument/Search/SugGetArgumentsTest.php
//! Upstream: predis/predis tests/Predis/Command/Argument/Search/SchemaFields/GeoFieldTest.php tests/Predis/Command/Argument/Search/SchemaFields/GeoShapeFieldTest.php tests/Predis/Command/Argument/Search/SchemaFields/NumericFieldTest.php tests/Predis/Command/Argument/Search/SchemaFields/TagFieldTest.php tests/Predis/Command/Argument/Search/SchemaFields/TextFieldTest.php tests/Predis/Command/Argument/Search/SchemaFields/VectorFieldTest.php
//! Upstream: predis/predis tests/Predis/Command/Argument/TimeSeries/AddArgumentsTest.php tests/Predis/Command/Argument/TimeSeries/CommonArgumentsTest.php tests/Predis/Command/Argument/TimeSeries/CreateArgumentsTest.php tests/Predis/Command/Argument/TimeSeries/IncrByArgumentsTest.php tests/Predis/Command/Argument/TimeSeries/InfoArgumentsTest.php tests/Predis/Command/Argument/TimeSeries/MRangeArgumentsTest.php tests/Predis/Command/Argument/TimeSeries/RangeArgumentsTest.php
//! Upstream: predis/predis tests/Predis/Command/Redis/Search/FTAGGREGATE_Test.php tests/Predis/Command/Redis/Search/FTALIASADD_Test.php tests/Predis/Command/Redis/Search/FTALIASDEL_Test.php tests/Predis/Command/Redis/Search/FTALIASUPDATE_Test.php tests/Predis/Command/Redis/Search/FTALTER_Test.php tests/Predis/Command/Redis/Search/FTCONFIG_Test.php tests/Predis/Command/Redis/Search/FTCREATE_Test.php tests/Predis/Command/Redis/Search/FTCURSOR_Test.php tests/Predis/Command/Redis/Search/FTDICTADD_Test.php tests/Predis/Command/Redis/Search/FTDICTDEL_Test.php tests/Predis/Command/Redis/Search/FTDICTDUMP_Test.php tests/Predis/Command/Redis/Search/FTDROPINDEX_Test.php tests/Predis/Command/Redis/Search/FTEXPLAIN_Test.php tests/Predis/Command/Redis/Search/FTINFO_Test.php tests/Predis/Command/Redis/Search/FTPROFILE_Test.php tests/Predis/Command/Redis/Search/FTSEARCH_Test.php tests/Predis/Command/Redis/Search/FTSPELLCHECK_Test.php tests/Predis/Command/Redis/Search/FTSUGADD_Test.php tests/Predis/Command/Redis/Search/FTSUGDEL_Test.php tests/Predis/Command/Redis/Search/FTSUGGET_Test.php tests/Predis/Command/Redis/Search/FTSUGLEN_Test.php tests/Predis/Command/Redis/Search/FTSYNDUMP_Test.php tests/Predis/Command/Redis/Search/FTSYNUPDATE_Test.php tests/Predis/Command/Redis/Search/FTTAGVALS_Test.php tests/Predis/Command/Redis/Search/FT_LIST_Test.php
//! Upstream: predis/predis tests/Predis/Command/Redis/TimeSeries/TSADD_Test.php tests/Predis/Command/Redis/TimeSeries/TSALTER_Test.php tests/Predis/Command/Redis/TimeSeries/TSCREATERULE_Test.php tests/Predis/Command/Redis/TimeSeries/TSCREATE_Test.php tests/Predis/Command/Redis/TimeSeries/TSDECRBY_Test.php tests/Predis/Command/Redis/TimeSeries/TSDELETERULE_Test.php tests/Predis/Command/Redis/TimeSeries/TSDEL_Test.php tests/Predis/Command/Redis/TimeSeries/TSGET_Test.php tests/Predis/Command/Redis/TimeSeries/TSINCRBY_Test.php tests/Predis/Command/Redis/TimeSeries/TSINFO_Test.php tests/Predis/Command/Redis/TimeSeries/TSMADD_Test.php tests/Predis/Command/Redis/TimeSeries/TSMGET_Test.php tests/Predis/Command/Redis/TimeSeries/TSMRANGE_Test.php tests/Predis/Command/Redis/TimeSeries/TSMREVRANGE_Test.php tests/Predis/Command/Redis/TimeSeries/TSQUERYINDEX_Test.php tests/Predis/Command/Redis/TimeSeries/TSRANGE_Test.php tests/Predis/Command/Redis/TimeSeries/TSREVRANGE_Test.php

use php2rs_compatibility_tools::value::{PhpArray, Value, ops};
use php2rs_predis_predis::command::traits::{self, Arguments};
use php2rs_predis_predis::{Command, Exception};
use rstest::rstest;

use crate::recorded_builders::{Builder, Given, builder, field};
use crate::recording::{
    array, decoded, is_outcome, ledger_names, member, recording, replay_all, text,
};

/// The ledger's name of the replay.
const REPLAY: &str = "crates/predis/tests/recorded_command_test.rs::replays_upstreams_calls";

const RECORDINGS: &[&str] = &[
    "abstract_command",
    "argument_search",
    "argument_time_series",
    "bloom_filter",
    "count_min_sketch",
    "cuckoo_filter",
    "json",
    "redis",
    "search",
    "tdigest",
    "time_series",
    "top_k",
    "traits",
];

/// What the recorded calls are made on.
enum Subject {
    Command(Command),
    /// A command of a trait's test: the trait, and the arguments.
    Trait(String, PhpArray),
    /// An argument builder.
    Builder(Box<dyn Builder>),
    /// A field: the class, and `toArray()` when it is constructed.
    Field(String, PhpArray),
}

impl Subject {
    /// The command that `getCommand()`, or a trait's test, makes.
    fn new(class: &str) -> Self {
        if let Some(name) = class.strip_prefix("Traits\\") {
            return Self::Trait(name.to_owned(), PhpArray::new());
        }
        if let Some(name) = class.strip_prefix("Argument\\") {
            return builder(name).map_or_else(
                || Self::Field(name.to_owned(), PhpArray::new()),
                Self::Builder,
            );
        }
        let name = match class.rsplit('\\').next().unwrap() {
            // abstract: the mock has the methods of this class
            "BZPOPBase" => "BZPOPMIN",
            name => name,
        };
        Self::Command(Command::instance(name).unwrap())
    }

    /// `$command->$method(...$with)`.
    fn call(&mut self, method: &str, offset: usize, with: &[Value]) -> Result<Value, Exception> {
        let arguments = |i: usize| array(&with[i]).clone();
        match (self, method) {
            (Self::Command(command), "getId") => return Ok(Value::from(command.id())),
            (Self::Command(command), "getScriptHash") => {
                return Ok(Value::String(command.script_hash().unwrap()));
            }
            (Self::Command(command), "parseResponse") => {
                return command.parse_response(with[0].clone());
            }
            (Self::Command(command), "parseResp3Response") => {
                return command.parse_resp3_response(with[0].clone());
            }
            (Self::Command(command), "prefixKeys") => {
                let prefix = with[0].to_php_string().unwrap();
                assert!(command.prefix_keys(prefix.as_bytes()), "no prefixKeys()");
            }
            (Self::Command(command), "getArguments") => {
                return Ok(Value::Array(command.arguments().clone()));
            }
            (Self::Command(command), "setArguments") => command.set_arguments(arguments(0))?,
            (Self::Command(command), "setRawArguments") => command.set_raw_arguments(arguments(0)),
            (Self::Trait(_, own), "getArguments") | (Self::Field(_, own), "toArray") => {
                return Ok(Value::Array(own.clone()));
            }
            (Self::Trait(name, own), "setArguments") => {
                let option = with.get(1).is_some_and(Value::is_truthy);
                *own = filter(name, arguments(0), offset, option)?;
            }
            (Self::Trait(_, own), "parseResponse") => {
                return traits::parse_with_scores(own, with[0].clone());
            }
            (Self::Trait(..), "resolveModifier") => {
                let offset = usize::try_from(ops::to_int(&with[0])).unwrap();
                return traits::min_max_modifier(arguments(1), offset).map(Value::Array);
            }
            (Self::Builder(_), "__construct") => {}
            (Self::Builder(builder), "toArray") => return Ok(Value::Array(builder.to_array())),
            (Self::Builder(builder), _) => builder.call(method, &Given(with))?,
            (Self::Field(class, own), "__construct") => {
                (_, *own) = field(class, &Given(with)).expect("a field");
            }
            (_, other) => panic!("an unknown method {other}"),
        }
        Ok(Value::Null)
    }
}

/// `setArguments()` of the trait `name`; `option` is its second argument.
fn filter(name: &str, arguments: PhpArray, offset: usize, option: bool) -> Arguments {
    match name {
        "Aggregate" => traits::aggregate(arguments, offset),
        "BitByte" => traits::bit_byte(arguments),
        "BloomFilters\\BucketSize" => traits::bucket_size(arguments, offset),
        "BloomFilters\\Capacity" => traits::capacity(arguments, offset),
        "BloomFilters\\Error" => traits::error(arguments, offset),
        "BloomFilters\\Expansion" => traits::expansion(arguments, offset),
        "BloomFilters\\Items" => Ok(traits::items(arguments, offset)),
        "BloomFilters\\MaxIterations" => traits::max_iterations(arguments, offset),
        "BloomFilters\\NoCreate" => traits::no_create(arguments, offset),
        "By\\ByArgument" => Ok(traits::by_argument(arguments, offset)),
        "By\\ByLexByScore" => traits::by_lex_by_score(arguments, offset),
        "By\\GeoBy" => traits::geo_by(&arguments),
        "Count" => traits::count(arguments, offset, option),
        "DB" => traits::db(arguments, offset),
        "From\\GeoFrom" => traits::geo_from(&arguments),
        "Get\\Get" => traits::get(arguments, offset),
        "Json\\Indent" => traits::indent(arguments, offset),
        "Json\\Newline" => traits::newline(arguments, offset),
        "Json\\NxXxArgument" => traits::nx_xx(arguments, offset),
        "Json\\Space" => traits::space(arguments, offset),
        "Keys" => traits::keys(&arguments, offset, option),
        "LeftRight" => traits::left_right(arguments, offset),
        "Limit\\Limit" => traits::limit(&arguments, offset),
        "Limit\\LimitObject" => traits::limit_object(arguments),
        "Replace" => Ok(traits::replace(arguments)),
        "Rev" => traits::rev(arguments, offset),
        "Storedist" => traits::store_dist(arguments, offset),
        "Timeout" => traits::timeout(arguments, offset),
        "To\\ServerTo" => traits::server_to(arguments, offset),
        "Weights" => traits::weights(arguments, offset),
        "With\\WithCoord" => traits::with_coord(arguments, offset),
        "With\\WithDist" => traits::with_dist(arguments, offset),
        "With\\WithHash" => traits::with_hash(arguments, offset),
        "With\\WithScores" => Ok(traits::with_scores(arguments)),
        other => panic!("an unknown trait {other}"),
    }
}

/// Replays a case: the first call with another result than PHP's.
fn replay(case: &PhpArray) -> Result<(), String> {
    let class = text(case, "class");
    let mut subjects: Vec<Subject> = Vec::new();
    for call in array(member(case, "calls").unwrap()).values() {
        let call = array(call);
        let index = |name| {
            member(call, name).map_or(0, |value| usize::try_from(ops::to_int(value)).unwrap())
        };
        // `on`: which of the test's commands.
        let on = index("on");
        while subjects.len() <= on {
            subjects.push(Subject::new(&class));
        }
        let method = text(call, "call");
        let with: Vec<Value> = array(member(call, "with").unwrap())
            .values()
            .map(decoded)
            .collect();
        let actual = subjects[on].call(&method, index("offset"), &with);
        is_outcome(call, &actual)
            .map_err(|difference| format!("{method}({with:?}){difference}"))?;
    }
    Ok(())
}

#[rstest]
#[case::abstract_command("abstract_command")]
#[case::argument_search("argument_search")]
#[case::argument_time_series("argument_time_series")]
#[case::bloom_filter("bloom_filter")]
#[case::count_min_sketch("count_min_sketch")]
#[case::cuckoo_filter("cuckoo_filter")]
#[case::json("json")]
#[case::redis("redis")]
#[case::search("search")]
#[case::tdigest("tdigest")]
#[case::time_series("time_series")]
#[case::top_k("top_k")]
#[case::traits("traits")]
fn replays_upstreams_calls(#[case] file: &str) {
    replay_all(&recording(&format!("command/{file}")), replay);
}

/// The ledger points a test to the replay if, and only if, the test is
/// recorded; a recorded test that a Rust test of its own ports may point
/// to that one.
#[test]
fn the_ledger_names_the_recorded_tests() {
    let recordings: Vec<String> = RECORDINGS
        .iter()
        .map(|file| format!("command/{file}"))
        .collect();
    let recordings: Vec<&str> = recordings.iter().map(String::as_str).collect();
    ledger_names(&recordings, REPLAY);
}
