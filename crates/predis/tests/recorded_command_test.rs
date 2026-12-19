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
//! Upstream: predis/predis tests/Predis/Command/Redis/ACL_Test.php tests/Predis/Command/Redis/APPEND_Test.php tests/Predis/Command/Redis/AUTH_Test.php tests/Predis/Command/Redis/BGREWRITEAOF_Test.php tests/Predis/Command/Redis/BGSAVE_Test.php tests/Predis/Command/Redis/BITCOUNT_Test.php tests/Predis/Command/Redis/BITFIELD_RO_Test.php tests/Predis/Command/Redis/BITFIELD_Test.php tests/Predis/Command/Redis/BITOP_Test.php tests/Predis/Command/Redis/BITPOS_Test.php tests/Predis/Command/Redis/BLMOVE_Test.php tests/Predis/Command/Redis/BLMPOP_Test.php tests/Predis/Command/Redis/BLPOP_Test.php tests/Predis/Command/Redis/BRPOPLPUSH_Test.php tests/Predis/Command/Redis/BRPOP_Test.php tests/Predis/Command/Redis/BZMPOP_Test.php tests/Predis/Command/Redis/BZPOPMAX_Test.php tests/Predis/Command/Redis/BZPOPMIN_Test.php tests/Predis/Command/Redis/CLIENT_Test.php tests/Predis/Command/Redis/CLUSTER_Test.php tests/Predis/Command/Redis/COMMAND_Test.php tests/Predis/Command/Redis/CONFIG_Test.php tests/Predis/Command/Redis/COPY_Test.php tests/Predis/Command/Redis/DBSIZE_Test.php tests/Predis/Command/Redis/DECRBY_Test.php tests/Predis/Command/Redis/DECR_Test.php tests/Predis/Command/Redis/DEL_Test.php tests/Predis/Command/Redis/DISCARD_Test.php tests/Predis/Command/Redis/DUMP_Test.php tests/Predis/Command/Redis/ECHO_Test.php tests/Predis/Command/Redis/EVALSHA_RO_Test.php tests/Predis/Command/Redis/EVALSHA_Test.php tests/Predis/Command/Redis/EVAL_RO_Test.php tests/Predis/Command/Redis/EVAL_Test.php tests/Predis/Command/Redis/EXEC_Test.php tests/Predis/Command/Redis/EXISTS_Test.php tests/Predis/Command/Redis/EXPIREAT_Test.php tests/Predis/Command/Redis/EXPIRETIME_Test.php tests/Predis/Command/Redis/EXPIRE_Test.php tests/Predis/Command/Redis/FAILOVER_Test.php tests/Predis/Command/Redis/FCALL_RO_Test.php tests/Predis/Command/Redis/FCALL_Test.php tests/Predis/Command/Redis/FLUSHALL_Test.php tests/Predis/Command/Redis/FLUSHDB_Test.php tests/Predis/Command/Redis/FUNCTIONS_Test.php tests/Predis/Command/Redis/GEOADD_Test.php tests/Predis/Command/Redis/GEODIST_Test.php tests/Predis/Command/Redis/GEOHASH_Test.php tests/Predis/Command/Redis/GEOPOS_Test.php tests/Predis/Command/Redis/GEORADIUSBYMEMBER_Test.php tests/Predis/Command/Redis/GEORADIUS_Test.php tests/Predis/Command/Redis/GEOSEARCHSTORE_Test.php tests/Predis/Command/Redis/GEOSEARCH_Test.php tests/Predis/Command/Redis/GETBIT_Test.php tests/Predis/Command/Redis/GETDEL_Test.php tests/Predis/Command/Redis/GETEX_Test.php tests/Predis/Command/Redis/GETRANGE_Test.php tests/Predis/Command/Redis/GETSET_Test.php tests/Predis/Command/Redis/GET_Test.php tests/Predis/Command/Redis/HDEL_Test.php tests/Predis/Command/Redis/HEXISTS_Test.php tests/Predis/Command/Redis/HEXPIREAT_Test.php tests/Predis/Command/Redis/HEXPIRETIME_Test.php tests/Predis/Command/Redis/HEXPIRE_Test.php tests/Predis/Command/Redis/HGETALL_Test.php tests/Predis/Command/Redis/HGETDEL_Test.php tests/Predis/Command/Redis/HGETEX_Test.php tests/Predis/Command/Redis/HGET_Test.php tests/Predis/Command/Redis/HINCRBYFLOAT_Test.php tests/Predis/Command/Redis/HINCRBY_Test.php tests/Predis/Command/Redis/HKEYS_Test.php tests/Predis/Command/Redis/HLEN_Test.php tests/Predis/Command/Redis/HMGET_Test.php tests/Predis/Command/Redis/HMSET_Test.php tests/Predis/Command/Redis/HPERSIST_Test.php tests/Predis/Command/Redis/HPEXPIREAT_Test.php tests/Predis/Command/Redis/HPEXPIRETIME_Test.php tests/Predis/Command/Redis/HPEXPIRE_Test.php tests/Predis/Command/Redis/HPTTL_Test.php tests/Predis/Command/Redis/HRANDFIELD_Test.php tests/Predis/Command/Redis/HSCAN_Test.php tests/Predis/Command/Redis/HSETEX_Test.php tests/Predis/Command/Redis/HSETNX_Test.php tests/Predis/Command/Redis/HSET_Test.php tests/Predis/Command/Redis/HSTRLEN_Test.php tests/Predis/Command/Redis/HTTL_Test.php tests/Predis/Command/Redis/HVALS_Test.php tests/Predis/Command/Redis/INCRBYFLOAT_Test.php tests/Predis/Command/Redis/INCRBY_Test.php tests/Predis/Command/Redis/INCR_Test.php tests/Predis/Command/Redis/INFO_Test.php tests/Predis/Command/Redis/KEYS_Test.php tests/Predis/Command/Redis/LASTSAVE_Test.php tests/Predis/Command/Redis/LCS_Test.php tests/Predis/Command/Redis/LINDEX_Test.php tests/Predis/Command/Redis/LINSERT_Test.php tests/Predis/Command/Redis/LLEN_Test.php tests/Predis/Command/Redis/LMOVE_Test.php tests/Predis/Command/Redis/LMPOP_Test.php tests/Predis/Command/Redis/LPOP_Test.php tests/Predis/Command/Redis/LPUSHX_Test.php tests/Predis/Command/Redis/LPUSH_Test.php tests/Predis/Command/Redis/LRANGE_Test.php tests/Predis/Command/Redis/LREM_Test.php tests/Predis/Command/Redis/LSET_Test.php tests/Predis/Command/Redis/LTRIM_Test.php tests/Predis/Command/Redis/MGET_Test.php tests/Predis/Command/Redis/MIGRATE_Test.php tests/Predis/Command/Redis/MONITOR_Test.php tests/Predis/Command/Redis/MOVE_Test.php tests/Predis/Command/Redis/MSETNX_Test.php tests/Predis/Command/Redis/MSET_Test.php tests/Predis/Command/Redis/MULTI_Test.php tests/Predis/Command/Redis/OBJECT_Test.php tests/Predis/Command/Redis/PERSIST_Test.php tests/Predis/Command/Redis/PEXPIREAT_Test.php tests/Predis/Command/Redis/PEXPIRETIME_Test.php tests/Predis/Command/Redis/PEXPIRE_Test.php tests/Predis/Command/Redis/PFADD_Test.php tests/Predis/Command/Redis/PFCOUNT_Test.php tests/Predis/Command/Redis/PFMERGE_Test.php tests/Predis/Command/Redis/PING_Test.php tests/Predis/Command/Redis/PSETEX_Test.php tests/Predis/Command/Redis/PSUBSCRIBE_Test.php tests/Predis/Command/Redis/PTTL_Test.php tests/Predis/Command/Redis/PUBLISH_Test.php tests/Predis/Command/Redis/PUBSUB_Test.php tests/Predis/Command/Redis/PUNSUBSCRIBE_Test.php tests/Predis/Command/Redis/QUIT_Test.php tests/Predis/Command/Redis/RANDOMKEY_Test.php tests/Predis/Command/Redis/RENAMENX_Test.php tests/Predis/Command/Redis/RENAME_Test.php tests/Predis/Command/Redis/RESTORE_Test.php tests/Predis/Command/Redis/RPOPLPUSH_Test.php tests/Predis/Command/Redis/RPOP_Test.php tests/Predis/Command/Redis/RPUSHX_Test.php tests/Predis/Command/Redis/RPUSH_Test.php tests/Predis/Command/Redis/SADD_Test.php tests/Predis/Command/Redis/SAVE_Test.php tests/Predis/Command/Redis/SCAN_Test.php tests/Predis/Command/Redis/SCARD_Test.php tests/Predis/Command/Redis/SCRIPT_Test.php tests/Predis/Command/Redis/SDIFFSTORE_Test.php tests/Predis/Command/Redis/SDIFF_Test.php tests/Predis/Command/Redis/SELECT_Test.php tests/Predis/Command/Redis/SENTINEL_Test.php tests/Predis/Command/Redis/SETBIT_Test.php tests/Predis/Command/Redis/SETEX_Test.php tests/Predis/Command/Redis/SETNX_Test.php tests/Predis/Command/Redis/SETRANGE_Test.php tests/Predis/Command/Redis/SET_Test.php tests/Predis/Command/Redis/SHUTDOWN_Test.php tests/Predis/Command/Redis/SINTERCARD_Test.php tests/Predis/Command/Redis/SINTERSTORE_Test.php tests/Predis/Command/Redis/SINTER_Test.php tests/Predis/Command/Redis/SISMEMBER_Test.php tests/Predis/Command/Redis/SLAVEOF_Test.php tests/Predis/Command/Redis/SLOWLOG_Test.php tests/Predis/Command/Redis/SMEMBERS_Test.php tests/Predis/Command/Redis/SMISMEMBER_Test.php tests/Predis/Command/Redis/SMOVE_Test.php tests/Predis/Command/Redis/SORT_RO_Test.php tests/Predis/Command/Redis/SORT_Test.php tests/Predis/Command/Redis/SPOP_Test.php tests/Predis/Command/Redis/SRANDMEMBER_Test.php tests/Predis/Command/Redis/SREM_Test.php tests/Predis/Command/Redis/SSCAN_Test.php tests/Predis/Command/Redis/STRLEN_Test.php tests/Predis/Command/Redis/SUBSCRIBE_Test.php tests/Predis/Command/Redis/SUBSTR_Test.php tests/Predis/Command/Redis/SUNIONSTORE_Test.php tests/Predis/Command/Redis/SUNION_Test.php tests/Predis/Command/Redis/TIME_Test.php tests/Predis/Command/Redis/TOUCH_Test.php tests/Predis/Command/Redis/TTL_Test.php tests/Predis/Command/Redis/TYPE_Test.php tests/Predis/Command/Redis/UNSUBSCRIBE_Test.php tests/Predis/Command/Redis/UNWATCH_Test.php tests/Predis/Command/Redis/WATCH_Test.php tests/Predis/Command/Redis/XADD_Test.php tests/Predis/Command/Redis/XDEL_Test.php tests/Predis/Command/Redis/XLEN_Test.php tests/Predis/Command/Redis/XRANGE_Test.php tests/Predis/Command/Redis/XREAD_Test.php tests/Predis/Command/Redis/XREVRANGE_Test.php tests/Predis/Command/Redis/XTRIM_Test.php tests/Predis/Command/Redis/ZADD_Test.php tests/Predis/Command/Redis/ZCARD_Test.php tests/Predis/Command/Redis/ZCOUNT_Test.php tests/Predis/Command/Redis/ZDIFFSTORE_Test.php tests/Predis/Command/Redis/ZDIFF_test.php tests/Predis/Command/Redis/ZINCRBY_Test.php tests/Predis/Command/Redis/ZINTERCARD_Test.php tests/Predis/Command/Redis/ZINTERSTORE_Test.php tests/Predis/Command/Redis/ZINTER_Test.php tests/Predis/Command/Redis/ZLEXCOUNT_Test.php tests/Predis/Command/Redis/ZMPOP_Test.php tests/Predis/Command/Redis/ZMSCORE_Test.php tests/Predis/Command/Redis/ZPOPMAX_Test.php tests/Predis/Command/Redis/ZPOPMIN_Test.php tests/Predis/Command/Redis/ZRANDMEMBER_test.php tests/Predis/Command/Redis/ZRANGEBYLEX_Test.php tests/Predis/Command/Redis/ZRANGEBYSCORE_Test.php tests/Predis/Command/Redis/ZRANGESTORE_Test.php tests/Predis/Command/Redis/ZRANGE_Test.php tests/Predis/Command/Redis/ZRANK_Test.php tests/Predis/Command/Redis/ZREMRANGEBYLEX_Test.php tests/Predis/Command/Redis/ZREMRANGEBYRANK_Test.php tests/Predis/Command/Redis/ZREMRANGEBYSCORE_Test.php tests/Predis/Command/Redis/ZREM_Test.php tests/Predis/Command/Redis/ZREVRANGEBYLEX_Test.php tests/Predis/Command/Redis/ZREVRANGEBYSCORE_Test.php tests/Predis/Command/Redis/ZREVRANGE_Test.php tests/Predis/Command/Redis/ZREVRANK_Test.php tests/Predis/Command/Redis/ZSCAN_Test.php tests/Predis/Command/Redis/ZSCORE_Test.php tests/Predis/Command/Redis/ZUNIONSTORE_Test.php tests/Predis/Command/Redis/ZUNION_Test.php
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
//! Upstream: predis/predis tests/Predis/Command/Strategy/ContainerCommands/Functions/DeleteStrategyTest.php tests/Predis/Command/Strategy/ContainerCommands/Functions/DumpStrategyTest.php tests/Predis/Command/Strategy/ContainerCommands/Functions/FlushStrategyTest.php tests/Predis/Command/Strategy/ContainerCommands/Functions/KillStrategyTest.php tests/Predis/Command/Strategy/ContainerCommands/Functions/ListStrategyTest.php tests/Predis/Command/Strategy/ContainerCommands/Functions/LoadStrategyTest.php tests/Predis/Command/Strategy/ContainerCommands/Functions/RestoreStrategyTest.php tests/Predis/Command/Strategy/ContainerCommands/Functions/StatsStrategyTest.php

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use php_value::json::decode_assoc;
use php_value::{Key, PhpArray, Value, ops};
use predis::argument::{ByBox, ByRadius, FromLonLat, FromMember, LimitOffsetCount, To};
use predis::command::strategy::FunctionsStrategy;
use predis::command::traits::{self, Arguments};
use predis::{Command, Exception, Status};
use rstest::rstest;

use crate::recorded_builders::{Builder, Given, builder, field};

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
    "strategy",
    "tdigest",
    "time_series",
    "top_k",
    "traits",
];

/// The cases of `tests/data/command/$name.json`.
fn recording(name: &str) -> Vec<PhpArray> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/command")
        .join(name)
        .with_extension("json");
    let json = fs::read(path).unwrap();
    let cases = decode_assoc(&json, 512, false).expect("the recording is JSON");
    array(&cases)
        .values()
        .map(|case| array(case).clone())
        .collect()
}

#[track_caller]
const fn array(value: &Value) -> &PhpArray {
    value.as_array().expect("an array")
}

fn member<'a>(object: &'a PhpArray, name: &str) -> Option<&'a Value> {
    object.get(&Key::from(name))
}

#[track_caller]
fn text(object: &PhpArray, name: &str) -> String {
    let value = member(object, name).and_then(Value::as_string);
    value.expect(name).to_string_lossy().into_owned()
}

/// A recorded value. JSON arrays are PHP lists; a JSON object stands for
/// what JSON cannot say: `map` an array with keys, `new` an object (`then`:
/// the calls made on it), `hex` a string that is not UTF-8.
fn decoded(value: &Value) -> Value {
    let Value::Array(json) = value else {
        return value.clone();
    };
    if json.is_list() {
        return Value::Array(PhpArray::list(json.values().map(decoded)));
    }
    if let Some(entries) = member(json, "map") {
        return Value::Array(
            array(entries)
                .values()
                .map(|entry| {
                    let entry = array(entry);
                    let (_, key) = entry.first().unwrap();
                    let (_, value) = entry.last().unwrap();
                    (Key::from_value(key).unwrap(), decoded(value))
                })
                .collect(),
        );
    }
    if let Some(arguments) = member(json, "with") {
        let arguments: Vec<Value> = array(arguments).values().map(decoded).collect();
        let calls = member(json, "then").map(array);
        return object(&text(json, "new"), &arguments, calls);
    }
    if member(json, "hex").is_some() {
        let bytes: Vec<u8> = text(json, "hex")
            .as_bytes()
            .chunks(2)
            .map(|digits| u8::from_str_radix(str::from_utf8(digits).unwrap(), 16).unwrap())
            .collect();
        return Value::string(bytes);
    }
    panic!("an unknown value {json:?}")
}

/// `new $class(...$arguments)`, and the calls `[$method, $arguments]` on a
/// builder.
fn object(class: &str, arguments: &[Value], calls: Option<&PhpArray>) -> Value {
    if let Some(class) = class.strip_prefix("Predis\\Command\\Argument\\") {
        if let Some(mut builder) = builder(class) {
            for call in calls.into_iter().flat_map(PhpArray::values) {
                let (_, method) = array(call).first().unwrap();
                let (_, given) = array(call).last().unwrap();
                let given: Vec<Value> = array(given).values().map(decoded).collect();
                let method = method.to_php_string().unwrap();
                builder
                    .call(&method.to_string_lossy(), &Given(&given))
                    .unwrap();
            }
            return builder.object();
        }
        if let Some((field, _)) = field(class, &Given(arguments)) {
            return field;
        }
    }
    assert!(calls.is_none(), "calls on {class}");
    let name = |i: usize| arguments[i].to_php_string().unwrap();
    let unit = |i: usize| name(i).to_string_lossy().into_owned();
    let int = |i: usize| ops::to_int(&arguments[i]);
    let float = |i: usize| ops::to_float(&arguments[i]);
    let class = class.strip_prefix("Predis\\").unwrap();
    match class {
        "Command\\Argument\\Geospatial\\ByBox" => {
            Value::new_object(ByBox::new(int(0), int(1), &unit(2)).unwrap())
        }
        "Command\\Argument\\Geospatial\\ByRadius" => {
            Value::new_object(ByRadius::new(int(0), &unit(1)).unwrap())
        }
        "Command\\Argument\\Geospatial\\FromLonLat" => {
            Value::new_object(FromLonLat::new(float(0), float(1)))
        }
        "Command\\Argument\\Geospatial\\FromMember" => Value::new_object(FromMember::new(name(0))),
        "Command\\Argument\\Server\\LimitOffsetCount" => {
            Value::new_object(LimitOffsetCount::new(int(0), int(1)))
        }
        "Command\\Argument\\Server\\To" => {
            let is_force = arguments.get(2).is_some_and(Value::is_truthy);
            Value::new_object(To::new(name(0), int(1), is_force))
        }
        "Response\\Status" => Value::new_object(Status::new(unit(0))),
        other => panic!("no Rust class for {other}"),
    }
}

/// `$expected === $actual`, objects by their class and what they hold.
fn same(expected: &Value, actual: &Value) -> bool {
    match (expected, actual) {
        (Value::Array(expected), Value::Array(actual)) => {
            expected.len() == actual.len()
                && expected
                    .iter()
                    .zip(actual)
                    .all(|((k, v), (key, value))| k == key && same(v, value))
        }
        (Value::Object(expected), Value::Object(actual)) => {
            let array = |object: &php_value::Object| {
                object
                    .call_method("toArray", &[])
                    .map(|array| array.unwrap())
            };
            let is_same_array = match (array(expected), array(actual)) {
                (Some(expected), Some(actual)) => same(&expected, &actual),
                (None, None) => true,
                _ => false,
            };
            expected.class() == actual.class()
                && expected.to_php_string() == actual.to_php_string()
                && is_same_array
        }
        _ => expected.identical(actual),
    }
}

/// What the recorded calls are made on.
enum Subject {
    Command(Command),
    /// A command of a trait's test: the trait, and the arguments.
    Trait(String, PhpArray),
    /// An argument builder.
    Builder(Box<dyn Builder>),
    /// A field: the class, and `toArray()` when it is constructed.
    Field(String, PhpArray),
    /// A strategy of `FUNCTION`.
    Strategy(FunctionsStrategy),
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
        if let Some(name) = class.strip_prefix("Strategy\\ContainerCommands\\") {
            return Self::Strategy(strategy(name));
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
            (Self::Builder(_) | Self::Strategy(_), "__construct") => {}
            (Self::Builder(builder), "toArray") => return Ok(Value::Array(builder.to_array())),
            (Self::Builder(builder), _) => builder.call(method, &Given(with))?,
            (Self::Field(class, own), "__construct") => {
                (_, *own) = field(class, &Given(with)).expect("a field");
            }
            (Self::Strategy(strategy), "processArguments") => {
                return strategy.process_arguments(arguments(0)).map(Value::Array);
            }
            (_, other) => panic!("an unknown method {other}"),
        }
        Ok(Value::Null)
    }
}

/// The strategy of a class below `Strategy\ContainerCommands`.
fn strategy(class: &str) -> FunctionsStrategy {
    match class {
        "Functions\\DeleteStrategy" => FunctionsStrategy::Delete,
        "Functions\\DumpStrategy" => FunctionsStrategy::Dump,
        "Functions\\FlushStrategy" => FunctionsStrategy::Flush,
        "Functions\\KillStrategy" => FunctionsStrategy::Kill,
        "Functions\\ListStrategy" => FunctionsStrategy::List,
        "Functions\\LoadStrategy" => FunctionsStrategy::Load,
        "Functions\\RestoreStrategy" => FunctionsStrategy::Restore,
        "Functions\\StatsStrategy" => FunctionsStrategy::Stats,
        other => panic!("an unknown strategy {other}"),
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
        let thrown = member(call, "throws");
        let returns = member(call, "returns");
        assert_ne!(thrown.is_some(), returns.is_some(), "one outcome a call");
        let expected = returns.map_or(Value::Null, decoded);
        let is_same = match (&actual, thrown) {
            (Err(e), Some(thrown)) => {
                let exception = [e.class.name(), e.message.as_str()].map(Value::from);
                PhpArray::list(exception) == *array(thrown)
            }
            (Ok(actual), None) => same(&expected, actual),
            _ => false,
        };
        if !is_same {
            return Err(format!(
                "{method}({with:?})\n    PHP:  {:?}\n    Rust: {actual:?}",
                thrown.map_or(Ok(&expected), Err)
            ));
        }
    }
    Ok(())
}

/// The upstream `Class::method#data set` of a case.
fn name(case: &PhpArray) -> String {
    let file = text(case, "file");
    let class = file.trim_start_matches("tests/").trim_end_matches(".php");
    let set = match member(case, "set") {
        None | Some(Value::Null) => String::new(),
        Some(set) => format!("#{}", set.to_php_string().unwrap()),
    };
    format!("{}::{}{set}", class.replace('/', "\\"), text(case, "test"))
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
#[case::strategy("strategy")]
#[case::tdigest("tdigest")]
#[case::time_series("time_series")]
#[case::top_k("top_k")]
#[case::traits("traits")]
fn replays_upstreams_calls(#[case] file: &str) {
    let cases = recording(file);
    assert_ne!(0, cases.len(), "no recorded case");
    let failures: Vec<String> = cases
        .iter()
        .filter_map(|case| {
            let failure = replay(case).err()?;
            Some(format!("{}\n    {failure}", name(case)))
        })
        .collect();
    assert!(
        failures.is_empty(),
        "{} of {} cases differ from PHP:\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
}

/// The ledger points a test to the replay if, and only if, the test is
/// recorded; a recorded test that a Rust test of its own ports may point
/// to that one.
#[test]
fn the_ledger_names_the_recorded_tests() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../parity/predis/predis.tsv");
    let ledger = fs::read_to_string(path).unwrap();
    let mut claimed = BTreeSet::new();
    let mut ported = BTreeSet::new();
    for row in ledger.lines().filter(|line| !line.starts_with('#')) {
        let columns: Vec<&str> = row.split('\t').collect();
        let (_, method) = columns[1].split_once("::").unwrap();
        let test = (columns[0].to_owned(), method.to_owned());
        if columns[2] == "ported" {
            ported.insert(test.clone());
            if columns[3] == REPLAY {
                claimed.insert(test);
            }
        }
    }
    let recorded: BTreeSet<(String, String)> = RECORDINGS
        .iter()
        .flat_map(|file| recording(file))
        .map(|case| (text(&case, "file"), text(&case, "test")))
        .collect();
    let not_recorded: Vec<_> = claimed.difference(&recorded).collect();
    assert!(not_recorded.is_empty(), "not recorded: {not_recorded:?}");
    let not_ported: Vec<_> = recorded.difference(&ported).collect();
    assert!(not_ported.is_empty(), "not in the ledger: {not_ported:?}");
}
