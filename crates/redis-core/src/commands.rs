use crate::models::CommandCatalogItem;
use std::collections::HashSet;
use std::sync::LazyLock;

fn item(name: &str, signatures: &[&str], category: &str) -> CommandCatalogItem {
    CommandCatalogItem {
        name: name.to_string(),
        signatures: signatures.iter().map(|s| (*s).to_string()).collect(),
        category: category.to_string(),
    }
}

static CATALOG: LazyLock<Vec<CommandCatalogItem>> = LazyLock::new(|| {
    vec![
        // --- Generic / Keys ---
        item("DEL", &["DEL key [key ...]"], "write"),
        item("UNLINK", &["UNLINK key [key ...]"], "write"),
        item("DUMP", &["DUMP key"], "read"),
        item("EXISTS", &["EXISTS key [key ...]"], "read"),
        item("EXPIRE", &["EXPIRE key seconds [NX | XX | GT | LT]"], "write"),
        item("EXPIREAT", &["EXPIREAT key unix-time-seconds [NX | XX | GT | LT]"], "write"),
        item("EXPIRETIME", &["EXPIRETIME key"], "read"),
        item("PEXPIRE", &["PEXPIRE key milliseconds [NX | XX | GT | LT]"], "write"),
        item("PEXPIREAT", &["PEXPIREAT key unix-time-milliseconds [NX | XX | GT | LT]"], "write"),
        item("PEXPIRETIME", &["PEXPIRETIME key"], "read"),
        item("PERSIST", &["PERSIST key"], "write"),
        item("TTL", &["TTL key"], "read"),
        item("PTTL", &["PTTL key"], "read"),
        item("KEYS", &["KEYS pattern"], "read"),
        item("SCAN", &["SCAN cursor [MATCH pattern] [COUNT count] [TYPE type]"], "read"),
        item("RANDOMKEY", &["RANDOMKEY"], "read"),
        item("RENAME", &["RENAME key newkey"], "write"),
        item("RENAMENX", &["RENAMENX key newkey"], "write"),
        item("COPY", &["COPY source destination [DB destination-db] [REPLACE]"], "write"),
        item("MOVE", &["MOVE key db"], "write"),
        item("MIGRATE", &["MIGRATE host port key|\"\" destination-db timeout [COPY] [REPLACE] [AUTH password] [KEYS key ...]"], "admin"),
        item("RESTORE", &["RESTORE key ttl serialized-value [REPLACE] [ABSTTL] [IDLETIME seconds] [FREQ frequency]"], "write"),
        item("SORT", &["SORT key [BY pattern] [LIMIT offset count] [GET pattern ...] [ASC | DESC] [ALPHA] [STORE destination]"], "write"),
        item("SORT_RO", &["SORT_RO key [BY pattern] [LIMIT offset count] [GET pattern ...] [ASC | DESC] [ALPHA]"], "read"),
        item("TOUCH", &["TOUCH key [key ...]"], "read"),
        item("TYPE", &["TYPE key"], "read"),
        item("WAIT", &["WAIT numreplicas timeout"], "read"),
        item("WAITAOF", &["WAITAOF numlocal numreplicas timeout"], "read"),
        item(
            "OBJECT",
            &[
                "OBJECT ENCODING key",
                "OBJECT FREQ key",
                "OBJECT IDLETIME key",
                "OBJECT REFCOUNT key",
                "OBJECT HELP",
            ],
            "read",
        ),
        // --- Strings ---
        item("GET", &["GET key"], "read"),
        item("MGET", &["MGET key [key ...]"], "read"),
        item("GETDEL", &["GETDEL key"], "write"),
        item("GETEX", &["GETEX key [EX seconds | PX milliseconds | EXAT unix-time-seconds | PXAT unix-time-milliseconds | PERSIST]"], "write"),
        item("GETRANGE", &["GETRANGE key start end"], "read"),
        item("GETSET", &["GETSET key value"], "write"),
        item("SET", &["SET key value [NX | XX] [GET] [EX seconds | PX milliseconds | EXAT unix-time-seconds | PXAT unix-time-milliseconds | KEEPTTL]"], "write"),
        item("MSET", &["MSET key value [key value ...]"], "write"),
        item("MSETNX", &["MSETNX key value [key value ...]"], "write"),
        item("SETEX", &["SETEX key seconds value"], "write"),
        item("PSETEX", &["PSETEX key milliseconds value"], "write"),
        item("SETNX", &["SETNX key value"], "write"),
        item("SETRANGE", &["SETRANGE key offset value"], "write"),
        item("APPEND", &["APPEND key value"], "write"),
        item("STRLEN", &["STRLEN key"], "read"),
        item("SUBSTR", &["SUBSTR key start end"], "read"),
        item("INCR", &["INCR key"], "write"),
        item("INCRBY", &["INCRBY key increment"], "write"),
        item("INCRBYFLOAT", &["INCRBYFLOAT key increment"], "write"),
        item("DECR", &["DECR key"], "write"),
        item("DECRBY", &["DECRBY key decrement"], "write"),
        item("LCS", &["LCS key1 key2 [LEN] [IDX] [MINMATCHLEN min-match-len] [WITHMATCHLEN]"], "read"),
        item("GETBIT", &["GETBIT key offset"], "read"),
        item("SETBIT", &["SETBIT key offset value"], "write"),
        item("BITCOUNT", &["BITCOUNT key [start end [BYTE | BIT]]"], "read"),
        item("BITPOS", &["BITPOS key bit [start [end [BYTE | BIT]]]"], "read"),
        item("BITOP", &["BITOP <AND | OR | XOR | NOT> destkey key [key ...]"], "write"),
        item("BITFIELD", &["BITFIELD key [GET encoding offset | SET encoding offset value | INCRBY encoding offset increment | OVERFLOW <WRAP | SAT | FAIL>]"], "write"),
        item("BITFIELD_RO", &["BITFIELD_RO key [GET encoding offset ...]"], "read"),
        // --- Hashes ---
        item("HGET", &["HGET key field"], "read"),
        item("HMGET", &["HMGET key field [field ...]"], "read"),
        item("HGETALL", &["HGETALL key"], "read"),
        item("HKEYS", &["HKEYS key"], "read"),
        item("HVALS", &["HVALS key"], "read"),
        item("HLEN", &["HLEN key"], "read"),
        item("HEXISTS", &["HEXISTS key field"], "read"),
        item("HSTRLEN", &["HSTRLEN key field"], "read"),
        item("HRANDFIELD", &["HRANDFIELD key [count [WITHVALUES]]"], "read"),
        item("HSCAN", &["HSCAN key cursor [MATCH pattern] [COUNT count]"], "read"),
        item("HSET", &["HSET key field value [field value ...]"], "write"),
        item("HSETNX", &["HSETNX key field value"], "write"),
        item("HMSET", &["HMSET key field value [field value ...]"], "write"),
        item("HDEL", &["HDEL key field [field ...]"], "write"),
        item("HINCRBY", &["HINCRBY key field increment"], "write"),
        item("HINCRBYFLOAT", &["HINCRBYFLOAT key field increment"], "write"),
        item("HEXPIRE", &["HEXPIRE key seconds [NX | XX | GT | LT] FIELDS numfields field [field ...]"], "write"),
        item("HEXPIREAT", &["HEXPIREAT key unix-time-seconds [NX | XX | GT | LT] FIELDS numfields field [field ...]"], "write"),
        item("HEXPIRETIME", &["HEXPIRETIME key FIELDS numfields field [field ...]"], "read"),
        item("HPEXPIRE", &["HPEXPIRE key milliseconds [NX | XX | GT | LT] FIELDS numfields field [field ...]"], "write"),
        item("HPEXPIREAT", &["HPEXPIREAT key unix-time-milliseconds [NX | XX | GT | LT] FIELDS numfields field [field ...]"], "write"),
        item("HPEXPIRETIME", &["HPEXPIRETIME key FIELDS numfields field [field ...]"], "read"),
        item("HPERSIST", &["HPERSIST key FIELDS numfields field [field ...]"], "write"),
        item("HTTL", &["HTTL key FIELDS numfields field [field ...]"], "read"),
        item("HPTTL", &["HPTTL key FIELDS numfields field [field ...]"], "read"),
        // --- Lists ---
        item("LINDEX", &["LINDEX key index"], "read"),
        item("LLEN", &["LLEN key"], "read"),
        item("LRANGE", &["LRANGE key start stop"], "read"),
        item("LPOS", &["LPOS key element [RANK rank] [COUNT num-matches] [MAXLEN len]"], "read"),
        item("LPUSH", &["LPUSH key element [element ...]"], "write"),
        item("LPUSHX", &["LPUSHX key element [element ...]"], "write"),
        item("RPUSH", &["RPUSH key element [element ...]"], "write"),
        item("RPUSHX", &["RPUSHX key element [element ...]"], "write"),
        item("LPOP", &["LPOP key [count]"], "write"),
        item("RPOP", &["RPOP key [count]"], "write"),
        item("BLPOP", &["BLPOP key [key ...] timeout"], "write"),
        item("BRPOP", &["BRPOP key [key ...] timeout"], "write"),
        item("RPOPLPUSH", &["RPOPLPUSH source destination"], "write"),
        item("BRPOPLPUSH", &["BRPOPLPUSH source destination timeout"], "write"),
        item("LMOVE", &["LMOVE source destination <LEFT | RIGHT> <LEFT | RIGHT>"], "write"),
        item("BLMOVE", &["BLMOVE source destination <LEFT | RIGHT> <LEFT | RIGHT> timeout"], "write"),
        item("LMPOP", &["LMPOP numkeys key [key ...] <LEFT | RIGHT> [COUNT count]"], "write"),
        item("BLMPOP", &["BLMPOP timeout numkeys key [key ...] <LEFT | RIGHT> [COUNT count]"], "write"),
        item("LINSERT", &["LINSERT key <BEFORE | AFTER> pivot element"], "write"),
        item("LSET", &["LSET key index element"], "write"),
        item("LREM", &["LREM key count element"], "write"),
        item("LTRIM", &["LTRIM key start stop"], "write"),
        // --- Sets ---
        item("SADD", &["SADD key member [member ...]"], "write"),
        item("SREM", &["SREM key member [member ...]"], "write"),
        item("SPOP", &["SPOP key [count]"], "write"),
        item("SMOVE", &["SMOVE source destination member"], "write"),
        item("SCARD", &["SCARD key"], "read"),
        item("SISMEMBER", &["SISMEMBER key member"], "read"),
        item("SMISMEMBER", &["SMISMEMBER key member [member ...]"], "read"),
        item("SMEMBERS", &["SMEMBERS key"], "read"),
        item("SRANDMEMBER", &["SRANDMEMBER key [count]"], "read"),
        item("SSCAN", &["SSCAN key cursor [MATCH pattern] [COUNT count]"], "read"),
        item("SDIFF", &["SDIFF key [key ...]"], "read"),
        item("SDIFFSTORE", &["SDIFFSTORE destination key [key ...]"], "write"),
        item("SINTER", &["SINTER key [key ...]"], "read"),
        item("SINTERCARD", &["SINTERCARD numkeys key [key ...] [LIMIT limit]"], "read"),
        item("SINTERSTORE", &["SINTERSTORE destination key [key ...]"], "write"),
        item("SUNION", &["SUNION key [key ...]"], "read"),
        item("SUNIONSTORE", &["SUNIONSTORE destination key [key ...]"], "write"),
        // --- Sorted Sets ---
        item("ZADD", &["ZADD key [NX | XX] [GT | LT] [CH] [INCR] score member [score member ...]"], "write"),
        item("ZREM", &["ZREM key member [member ...]"], "write"),
        item("ZINCRBY", &["ZINCRBY key increment member"], "write"),
        item("ZPOPMAX", &["ZPOPMAX key [count]"], "write"),
        item("ZPOPMIN", &["ZPOPMIN key [count]"], "write"),
        item("BZPOPMAX", &["BZPOPMAX key [key ...] timeout"], "write"),
        item("BZPOPMIN", &["BZPOPMIN key [key ...] timeout"], "write"),
        item("ZMPOP", &["ZMPOP numkeys key [key ...] <MIN | MAX> [COUNT count]"], "write"),
        item("BZMPOP", &["BZMPOP timeout numkeys key [key ...] <MIN | MAX> [COUNT count]"], "write"),
        item("ZCARD", &["ZCARD key"], "read"),
        item("ZCOUNT", &["ZCOUNT key min max"], "read"),
        item("ZLEXCOUNT", &["ZLEXCOUNT key min max"], "read"),
        item("ZSCORE", &["ZSCORE key member"], "read"),
        item("ZMSCORE", &["ZMSCORE key member [member ...]"], "read"),
        item("ZRANK", &["ZRANK key member [WITHSCORE]"], "read"),
        item("ZREVRANK", &["ZREVRANK key member [WITHSCORE]"], "read"),
        item("ZRANGE", &["ZRANGE key start stop [BYSCORE | BYLEX] [REV] [LIMIT offset count] [WITHSCORES]"], "read"),
        item("ZRANGESTORE", &["ZRANGESTORE dst src min max [BYSCORE | BYLEX] [REV] [LIMIT offset count]"], "write"),
        item("ZRANGEBYLEX", &["ZRANGEBYLEX key min max [LIMIT offset count]"], "read"),
        item("ZRANGEBYSCORE", &["ZRANGEBYSCORE key min max [WITHSCORES] [LIMIT offset count]"], "read"),
        item("ZREVRANGE", &["ZREVRANGE key start stop [WITHSCORES]"], "read"),
        item("ZREVRANGEBYLEX", &["ZREVRANGEBYLEX key max min [LIMIT offset count]"], "read"),
        item("ZREVRANGEBYSCORE", &["ZREVRANGEBYSCORE key max min [WITHSCORES] [LIMIT offset count]"], "read"),
        item("ZREMRANGEBYLEX", &["ZREMRANGEBYLEX key min max"], "write"),
        item("ZREMRANGEBYRANK", &["ZREMRANGEBYRANK key start stop"], "write"),
        item("ZREMRANGEBYSCORE", &["ZREMRANGEBYSCORE key min max"], "write"),
        item("ZRANDMEMBER", &["ZRANDMEMBER key [count [WITHSCORES]]"], "read"),
        item("ZSCAN", &["ZSCAN key cursor [MATCH pattern] [COUNT count]"], "read"),
        item("ZDIFF", &["ZDIFF numkeys key [key ...] [WITHSCORES]"], "read"),
        item("ZDIFFSTORE", &["ZDIFFSTORE destination numkeys key [key ...]"], "write"),
        item("ZINTER", &["ZINTER numkeys key [key ...] [WEIGHTS weight ...] [AGGREGATE <SUM | MIN | MAX>] [WITHSCORES]"], "read"),
        item("ZINTERCARD", &["ZINTERCARD numkeys key [key ...] [LIMIT limit]"], "read"),
        item("ZINTERSTORE", &["ZINTERSTORE destination numkeys key [key ...] [WEIGHTS weight ...] [AGGREGATE <SUM | MIN | MAX>]"], "write"),
        item("ZUNION", &["ZUNION numkeys key [key ...] [WEIGHTS weight ...] [AGGREGATE <SUM | MIN | MAX>] [WITHSCORES]"], "read"),
        item("ZUNIONSTORE", &["ZUNIONSTORE destination numkeys key [key ...] [WEIGHTS weight ...] [AGGREGATE <SUM | MIN | MAX>]"], "write"),
        // --- HyperLogLog ---
        item("PFADD", &["PFADD key [element ...]"], "write"),
        item("PFCOUNT", &["PFCOUNT key [key ...]"], "read"),
        item("PFMERGE", &["PFMERGE destkey [sourcekey ...]"], "write"),
        // --- Geo ---
        item("GEOADD", &["GEOADD key [NX | XX] [CH] longitude latitude member [longitude latitude member ...]"], "write"),
        item("GEODIST", &["GEODIST key member1 member2 [M | KM | FT | MI]"], "read"),
        item("GEOHASH", &["GEOHASH key [member ...]"], "read"),
        item("GEOPOS", &["GEOPOS key [member ...]"], "read"),
        item("GEORADIUS", &["GEORADIUS key longitude latitude radius <M | KM | FT | MI> [WITHCOORD] [WITHDIST] [WITHHASH] [COUNT count [ANY]] [ASC | DESC] [STORE key] [STOREDIST key]"], "write"),
        item("GEORADIUSBYMEMBER", &["GEORADIUSBYMEMBER key member radius <M | KM | FT | MI> [WITHCOORD] [WITHDIST] [WITHHASH] [COUNT count [ANY]] [ASC | DESC] [STORE key] [STOREDIST key]"], "write"),
        item("GEOSEARCH", &["GEOSEARCH key <FROMMEMBER member | FROMLONLAT longitude latitude> <BYRADIUS radius <M | KM | FT | MI> | BYBOX width height <M | KM | FT | MI>> [ASC | DESC] [COUNT count [ANY]] [WITHCOORD] [WITHDIST] [WITHHASH]"], "read"),
        item("GEOSEARCHSTORE", &["GEOSEARCHSTORE destination source <FROMMEMBER member | FROMLONLAT longitude latitude> <BYRADIUS radius <M | KM | FT | MI> | BYBOX width height <M | KM | FT | MI>> [ASC | DESC] [COUNT count [ANY]] [STOREDIST]"], "write"),
        // --- Streams ---
        item("XADD", &["XADD key [NOMKSTREAM] [<MAXLEN | MINID> [= | ~] threshold [LIMIT count]] <* | id> field value [field value ...]"], "write"),
        item("XDEL", &["XDEL key id [id ...]"], "write"),
        item("XLEN", &["XLEN key"], "read"),
        item("XRANGE", &["XRANGE key start end [COUNT count]"], "read"),
        item("XREVRANGE", &["XREVRANGE key end start [COUNT count]"], "read"),
        item("XREAD", &["XREAD [COUNT count] [BLOCK milliseconds] STREAMS key [key ...] id [id ...]"], "read"),
        item("XREADGROUP", &["XREADGROUP GROUP group consumer [COUNT count] [BLOCK milliseconds] [NOACK] STREAMS key [key ...] id [id ...]"], "write"),
        item("XACK", &["XACK key group id [id ...]"], "write"),
        item("XCLAIM", &["XCLAIM key group consumer min-idle-time id [id ...] [IDLE ms] [TIME unix-time-ms] [RETRYCOUNT count] [FORCE] [JUSTID] [LASTID lastid]"], "write"),
        item("XAUTOCLAIM", &["XAUTOCLAIM key group consumer min-idle-time start [COUNT count] [JUSTID]"], "write"),
        item("XPENDING", &["XPENDING key group [[IDLE min-idle-time] start end count [consumer]]"], "read"),
        item("XTRIM", &["XTRIM key <MAXLEN | MINID> [= | ~] threshold [LIMIT count]"], "write"),
        item(
            "XGROUP",
            &[
                "XGROUP CREATE key group <id | $> [MKSTREAM] [ENTRIESREAD entries-read]",
                "XGROUP CREATECONSUMER key group consumer",
                "XGROUP DELCONSUMER key group consumer",
                "XGROUP DESTROY key group",
                "XGROUP SETID key group <id | $> [ENTRIESREAD entries-read]",
            ],
            "write",
        ),
        item(
            "XINFO",
            &[
                "XINFO CONSUMERS key group",
                "XINFO GROUPS key",
                "XINFO STREAM key [FULL [COUNT count]]",
            ],
            "read",
        ),
        // --- Pub/Sub ---
        item("PUBLISH", &["PUBLISH channel message"], "write"),
        item("SPUBLISH", &["SPUBLISH shardchannel message"], "write"),
        item("SUBSCRIBE", &["SUBSCRIBE channel [channel ...]"], "read"),
        item("UNSUBSCRIBE", &["UNSUBSCRIBE [channel ...]"], "read"),
        item("PSUBSCRIBE", &["PSUBSCRIBE pattern [pattern ...]"], "read"),
        item("PUNSUBSCRIBE", &["PUNSUBSCRIBE [pattern ...]"], "read"),
        item("SSUBSCRIBE", &["SSUBSCRIBE shardchannel [shardchannel ...]"], "read"),
        item("SUNSUBSCRIBE", &["SUNSUBSCRIBE [shardchannel ...]"], "read"),
        item(
            "PUBSUB",
            &[
                "PUBSUB CHANNELS [pattern]",
                "PUBSUB NUMPAT",
                "PUBSUB NUMSUB [channel ...]",
                "PUBSUB SHARDCHANNELS [pattern]",
                "PUBSUB SHARDNUMSUB [shardchannel ...]",
            ],
            "read",
        ),
        // --- Transactions ---
        item("MULTI", &["MULTI"], "write"),
        item("EXEC", &["EXEC"], "write"),
        item("DISCARD", &["DISCARD"], "write"),
        item("WATCH", &["WATCH key [key ...]"], "read"),
        item("UNWATCH", &["UNWATCH"], "read"),
        // --- Scripting / Functions ---
        item("EVAL", &["EVAL script numkeys [key ...] [arg ...]"], "write"),
        item("EVALSHA", &["EVALSHA sha1 numkeys [key ...] [arg ...]"], "write"),
        item("EVAL_RO", &["EVAL_RO script numkeys [key ...] [arg ...]"], "read"),
        item("EVALSHA_RO", &["EVALSHA_RO sha1 numkeys [key ...] [arg ...]"], "read"),
        item("FCALL", &["FCALL function numkeys [key ...] [arg ...]"], "write"),
        item("FCALL_RO", &["FCALL_RO function numkeys [key ...] [arg ...]"], "read"),
        item(
            "FUNCTION",
            &[
                "FUNCTION DELETE library-name",
                "FUNCTION DUMP",
                "FUNCTION FLUSH [ASYNC | SYNC]",
                "FUNCTION KILL",
                "FUNCTION LIST [LIBRARYNAME library-name-pattern] [WITHCODE]",
                "FUNCTION LOAD [REPLACE] function-code",
                "FUNCTION RESTORE serialized-value [FLUSH | APPEND | REPLACE]",
                "FUNCTION STATS",
            ],
            "admin",
        ),
        item(
            "SCRIPT",
            &[
                "SCRIPT DEBUG <YES | SYNC | NO>",
                "SCRIPT EXISTS sha1 [sha1 ...]",
                "SCRIPT FLUSH [ASYNC | SYNC]",
                "SCRIPT KILL",
                "SCRIPT LOAD script",
            ],
            "admin",
        ),
        // --- Connection / Auth ---
        item("AUTH", &["AUTH [username] password"], "read"),
        item("PING", &["PING [message]"], "read"),
        item("ECHO", &["ECHO message"], "read"),
        item("HELLO", &["HELLO [protover [AUTH username password] [SETNAME clientname]]"], "read"),
        item("SELECT", &["SELECT index"], "read"),
        item("QUIT", &["QUIT"], "read"),
        item("RESET", &["RESET"], "read"),
        item(
            "CLIENT",
            &[
                "CLIENT GETNAME",
                "CLIENT ID",
                "CLIENT INFO",
                "CLIENT KILL [ip:port] [ID client-id] [TYPE <NORMAL | MASTER | REPLICA | PUBSUB>] [USER username] [ADDR ip:port] [LADDR ip:port] [SKIPME <YES | NO>]",
                "CLIENT LIST [TYPE <NORMAL | MASTER | REPLICA | PUBSUB>] [ID client-id ...]",
                "CLIENT NO-EVICT <ON | OFF>",
                "CLIENT NO-TOUCH <ON | OFF>",
                "CLIENT PAUSE timeout [WRITE | ALL]",
                "CLIENT REPLY <ON | OFF | SKIP>",
                "CLIENT SETNAME connection-name",
                "CLIENT TRACKING <ON | OFF> [REDIRECT client-id] [PREFIX prefix ...] [BCAST] [OPTIN] [OPTOUT] [NOLOOP]",
                "CLIENT UNPAUSE",
            ],
            "admin",
        ),
        // --- Server / Admin / ACL / SlowLog / Memory ---
        item(
            "ACL",
            &[
                "ACL CAT [categoryname]",
                "ACL DELUSER username [username ...]",
                "ACL DRYRUN username command [arg ...]",
                "ACL GENPASS [bits]",
                "ACL GETUSER username",
                "ACL LIST",
                "ACL LOAD",
                "ACL LOG [count | RESET]",
                "ACL SAVE",
                "ACL SETUSER username [rule [rule ...]]",
                "ACL USERS",
                "ACL WHOAMI",
            ],
            "admin",
        ),
        item("BGREWRITEAOF", &["BGREWRITEAOF"], "admin"),
        item("BGSAVE", &["BGSAVE [SCHEDULE]"], "admin"),
        item(
            "COMMAND",
            &[
                "COMMAND",
                "COMMAND COUNT",
                "COMMAND DOCS [command-name ...]",
                "COMMAND GETKEYS command [arg ...]",
                "COMMAND INFO [command-name ...]",
                "COMMAND LIST [FILTERBY <MODULE module-name | ACLCAT category | PATTERN pattern>]",
            ],
            "admin",
        ),
        item(
            "CONFIG",
            &[
                "CONFIG GET parameter [parameter ...]",
                "CONFIG RESETSTAT",
                "CONFIG REWRITE",
                "CONFIG SET parameter value [parameter value ...]",
            ],
            "admin",
        ),
        item("DBSIZE", &["DBSIZE"], "read"),
        item("DEBUG", &["DEBUG OBJECT key", "DEBUG SEGFAULT", "DEBUG SLEEP seconds"], "admin"),
        item("FAILOVER", &["FAILOVER [TO host port [FORCE]] [ABORT] [TIMEOUT milliseconds]"], "admin"),
        item("FLUSHALL", &["FLUSHALL [ASYNC | SYNC]"], "admin"),
        item("FLUSHDB", &["FLUSHDB [ASYNC | SYNC]"], "admin"),
        item("INFO", &["INFO [section [section ...]]"], "read"),
        item("LASTSAVE", &["LASTSAVE"], "read"),
        item(
            "LATENCY",
            &[
                "LATENCY DOCTOR",
                "LATENCY GRAPH event",
                "LATENCY HISTOGRAM [command ...]",
                "LATENCY HISTORY event",
                "LATENCY LATEST",
                "LATENCY RESET [event ...]",
            ],
            "admin",
        ),
        item(
            "MEMORY",
            &[
                "MEMORY DOCTOR",
                "MEMORY MALLOC-STATS",
                "MEMORY PURGE",
                "MEMORY STATS",
                "MEMORY USAGE key [SAMPLES count]",
            ],
            "admin",
        ),
        item(
            "MODULE",
            &[
                "MODULE LIST",
                "MODULE LOAD path [arg ...]",
                "MODULE LOADEX path [CONFIG name value ...] [ARGS arg ...]",
                "MODULE UNLOAD name",
            ],
            "admin",
        ),
        item("MONITOR", &["MONITOR"], "admin"),
        item("REPLICAOF", &["REPLICAOF <host port | NO ONE>"], "admin"),
        item("ROLE", &["ROLE"], "read"),
        item("SAVE", &["SAVE"], "admin"),
        item("SHUTDOWN", &["SHUTDOWN [NOSAVE | SAVE] [NOW] [FORCE] [ABORT]"], "admin"),
        item("SLAVEOF", &["SLAVEOF <host port | NO ONE>"], "admin"),
        item(
            "SLOWLOG",
            &[
                "SLOWLOG GET [count]",
                "SLOWLOG LEN",
                "SLOWLOG RESET",
            ],
            "admin",
        ),
        item("SWAPDB", &["SWAPDB index1 index2"], "admin"),
        item("TIME", &["TIME"], "read"),
        // --- Cluster ---
        item("ASKING", &["ASKING"], "read"),
        item("READONLY", &["READONLY"], "read"),
        item("READWRITE", &["READWRITE"], "read"),
        item(
            "CLUSTER",
            &[
                "CLUSTER ADDSLOTS slot [slot ...]",
                "CLUSTER ADDSLOTSRANGE start-slot end-slot [start-slot end-slot ...]",
                "CLUSTER BUMPEPOCH",
                "CLUSTER COUNT-FAILURE-REPORTS node-id",
                "CLUSTER COUNTKEYSINSLOT slot",
                "CLUSTER DELSLOTS slot [slot ...]",
                "CLUSTER DELSLOTSRANGE start-slot end-slot [start-slot end-slot ...]",
                "CLUSTER FAILOVER [FORCE | TAKEOVER]",
                "CLUSTER FLUSHSLOTS",
                "CLUSTER FORGET node-id",
                "CLUSTER GETKEYSINSLOT slot count",
                "CLUSTER INFO",
                "CLUSTER KEYSLOT key",
                "CLUSTER MEET ip port [cluster-bus-port]",
                "CLUSTER MYID",
                "CLUSTER MYSHARDID",
                "CLUSTER NODES",
                "CLUSTER REPLICAS node-id",
                "CLUSTER REPLICATE node-id",
                "CLUSTER RESET [HARD | SOFT]",
                "CLUSTER SAVECONFIG",
                "CLUSTER SET-CONFIG-EPOCH config-epoch",
                "CLUSTER SETSLOT slot <IMPORTING node-id | MIGRATING node-id | NODE node-id | STABLE>",
                "CLUSTER SHARDS",
                "CLUSTER SLOTS",
            ],
            "admin",
        ),
        // --- Sentinel ---
        item(
            "SENTINEL",
            &[
                "SENTINEL MASTER master-name",
                "SENTINEL MASTERS",
                "SENTINEL REPLICAS master-name",
                "SENTINEL SENTINELS master-name",
                "SENTINEL GET-MASTER-ADDR-BY-NAME master-name",
                "SENTINEL FAILOVER master-name",
            ],
            "admin",
        ),
        // --- ReJSON (JSON.*) ---
        item("JSON.GET", &["JSON.GET key [INDENT indent] [NEWLINE newline] [SPACE space] [path ...]"], "read"),
        item("JSON.MGET", &["JSON.MGET key [key ...] path"], "read"),
        item("JSON.SET", &["JSON.SET key path value [NX | XX]"], "write"),
        item("JSON.MSET", &["JSON.MSET key path value [key path value ...]"], "write"),
        item("JSON.MERGE", &["JSON.MERGE key path value"], "write"),
        item("JSON.DEL", &["JSON.DEL key [path]"], "write"),
        item("JSON.FORGET", &["JSON.FORGET key [path]"], "write"),
        item("JSON.TYPE", &["JSON.TYPE key [path]"], "read"),
        item("JSON.NUMINCRBY", &["JSON.NUMINCRBY key path value"], "write"),
        item("JSON.NUMMULTBY", &["JSON.NUMMULTBY key path value"], "write"),
        item("JSON.STRAPPEND", &["JSON.STRAPPEND key [path] value"], "write"),
        item("JSON.STRLEN", &["JSON.STRLEN key [path]"], "read"),
        item("JSON.ARRAPPEND", &["JSON.ARRAPPEND key path value [value ...]"], "write"),
        item("JSON.ARRINDEX", &["JSON.ARRINDEX key path value [start [stop]]"], "read"),
        item("JSON.ARRINSERT", &["JSON.ARRINSERT key path index value [value ...]"], "write"),
        item("JSON.ARRLEN", &["JSON.ARRLEN key [path]"], "read"),
        item("JSON.ARRPOP", &["JSON.ARRPOP key [path [index]]"], "write"),
        item("JSON.ARRTRIM", &["JSON.ARRTRIM key path start stop"], "write"),
        item("JSON.OBJKEYS", &["JSON.OBJKEYS key [path]"], "read"),
        item("JSON.OBJLEN", &["JSON.OBJLEN key [path]"], "read"),
        item("JSON.TOGGLE", &["JSON.TOGGLE key path"], "write"),
        item("JSON.CLEAR", &["JSON.CLEAR key [path]"], "write"),
        item("JSON.RESP", &["JSON.RESP key [path]"], "read"),
        item("JSON.DEBUG", &["JSON.DEBUG MEMORY key [path]", "JSON.DEBUG HELP"], "read"),
        // --- TimeSeries (TS.*) ---
        item("TS.CREATE", &["TS.CREATE key [RETENTION retentionPeriod] [ENCODING <COMPRESSED | UNCOMPRESSED>] [CHUNK_SIZE size] [DUPLICATE_POLICY policy] [LABELS label value ...]"], "write"),
        item("TS.ALTER", &["TS.ALTER key [RETENTION retentionPeriod] [CHUNK_SIZE size] [DUPLICATE_POLICY policy] [LABELS label value ...]"], "write"),
        item("TS.ADD", &["TS.ADD key timestamp value [RETENTION retentionPeriod] [ENCODING <COMPRESSED | UNCOMPRESSED>] [CHUNK_SIZE size] [ON_DUPLICATE policy] [LABELS label value ...]"], "write"),
        item("TS.MADD", &["TS.MADD key timestamp value [key timestamp value ...]"], "write"),
        item("TS.INCRBY", &["TS.INCRBY key addend [TIMESTAMP timestamp] [RETENTION retentionPeriod] [UNCOMPRESSED] [CHUNK_SIZE size] [LABELS label value ...]"], "write"),
        item("TS.DECRBY", &["TS.DECRBY key subtrahend [TIMESTAMP timestamp] [RETENTION retentionPeriod] [UNCOMPRESSED] [CHUNK_SIZE size] [LABELS label value ...]"], "write"),
        item("TS.DEL", &["TS.DEL key fromTimestamp toTimestamp"], "write"),
        item("TS.CREATERULE", &["TS.CREATERULE sourceKey destKey AGGREGATION aggregator bucketDuration [alignTimestamp]"], "write"),
        item("TS.DELETERULE", &["TS.DELETERULE sourceKey destKey"], "write"),
        item("TS.RANGE", &["TS.RANGE key fromTimestamp toTimestamp [LATEST] [FILTER_BY_TS ts ...] [FILTER_BY_VALUE min max] [COUNT count] [ALIGN align] [AGGREGATION aggregator bucketDuration [BUCKETTIMESTAMP bt] [EMPTY]]"], "read"),
        item("TS.REVRANGE", &["TS.REVRANGE key fromTimestamp toTimestamp [LATEST] [FILTER_BY_TS ts ...] [FILTER_BY_VALUE min max] [COUNT count] [ALIGN align] [AGGREGATION aggregator bucketDuration [BUCKETTIMESTAMP bt] [EMPTY]]"], "read"),
        item("TS.MRANGE", &["TS.MRANGE fromTimestamp toTimestamp [LATEST] [FILTER_BY_TS ts ...] [FILTER_BY_VALUE min max] [WITHLABELS | SELECTED_LABELS label ...] [COUNT count] [ALIGN align] [AGGREGATION aggregator bucketDuration [BUCKETTIMESTAMP bt] [EMPTY]] FILTER filter... [GROUPBY label REDUCE reducer]"], "read"),
        item("TS.MREVRANGE", &["TS.MREVRANGE fromTimestamp toTimestamp [LATEST] [FILTER_BY_TS ts ...] [FILTER_BY_VALUE min max] [WITHLABELS | SELECTED_LABELS label ...] [COUNT count] [ALIGN align] [AGGREGATION aggregator bucketDuration [BUCKETTIMESTAMP bt] [EMPTY]] FILTER filter... [GROUPBY label REDUCE reducer]"], "read"),
        item("TS.GET", &["TS.GET key [LATEST]"], "read"),
        item("TS.MGET", &["TS.MGET [LATEST] [WITHLABELS | SELECTED_LABELS label ...] FILTER filter..."], "read"),
        item("TS.INFO", &["TS.INFO key [DEBUG]"], "read"),
        item("TS.QUERYINDEX", &["TS.QUERYINDEX filter..."], "read"),
        // --- Vector Sets (V*) ---
        item("VADD", &["VADD key [REDUCE dim] <FP32 | VALUES num> vector... element [CAS] [NOQUANT | Q8 | BIN] [EF build-exploration-factor] [SETATTR attributes] [M numlinks]"], "write"),
        item("VREM", &["VREM key element"], "write"),
        item("VSIM", &["VSIM key <ELE | FP32 | VALUES num> query... [WITHSCORES] [COUNT num] [EF ef] [FILTER expr] [FILTER-EF max-effort] [TRUTH] [NOTHREAD]"], "read"),
        item("VINFO", &["VINFO key"], "read"),
        item("VCARD", &["VCARD key"], "read"),
        item("VDIM", &["VDIM key"], "read"),
        item("VEMB", &["VEMB key element [RAW]"], "read"),
        item("VGETATTR", &["VGETATTR key element"], "read"),
        item("VSETATTR", &["VSETATTR key element attributes"], "write"),
        item("VISMEMBER", &["VISMEMBER key element"], "read"),
        item("VLINKS", &["VLINKS key element [WITHSCORES]"], "read"),
        item("VRANDMEMBER", &["VRANDMEMBER key [count]"], "read"),
        // --- Array (AR*) ---
        item("ARCREATE", &["ARCREATE key type size [value ...]"], "write"),
        item("ARDEL", &["ARDEL key"], "write"),
        item("ARGET", &["ARGET key index"], "read"),
        item("ARINFO", &["ARINFO key"], "read"),
        item("ARLEN", &["ARLEN key"], "read"),
        item("ARPOP", &["ARPOP key [count]"], "write"),
        item("ARPUSH", &["ARPUSH key value [value ...]"], "write"),
        item("ARRANGE", &["ARRANGE key start stop"], "read"),
        item("ARSET", &["ARSET key index value"], "write"),
        item("ARTRIM", &["ARTRIM key start stop"], "write"),
    ]
});

static WRITE_COMMANDS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    let mut set = HashSet::new();
    for item in CATALOG.iter() {
        if item.category == "write" {
            set.insert(item.name.as_str());
        }
    }
    // Always-mutating admin commands
    for admin_mut in [
        "FLUSHALL",
        "FLUSHDB",
        "SWAPDB",
        "SHUTDOWN",
        "SAVE",
        "BGSAVE",
        "BGREWRITEAOF",
        "SLAVEOF",
        "REPLICAOF",
        "FAILOVER",
        "MIGRATE",
        "DEBUG",
    ] {
        set.insert(admin_mut);
    }
    set
});

pub fn command_catalog() -> Vec<CommandCatalogItem> {
    CATALOG.clone()
}

/// Tokenizes a Redis CLI command line respecting single quotes, double quotes,
/// backslash escapes, and empty quoted strings (`""` / `''`).
pub fn parse_command_line(input: &str) -> anyhow::Result<Vec<String>> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut in_single = false;
    let mut in_double = false;
    let mut chars = input.chars().peekable();

    while let Some(c) = chars.next() {
        if in_single {
            if c == '\'' {
                in_single = false;
            } else {
                current.push(c);
            }
            continue;
        }

        if in_double {
            match c {
                '"' => {
                    in_double = false;
                }
                '\\' => {
                    if let Some(next) = chars.next() {
                        match next {
                            'n' => current.push('\n'),
                            'r' => current.push('\r'),
                            't' => current.push('\t'),
                            '\\' => current.push('\\'),
                            '"' => current.push('"'),
                            'x' => {
                                let h1 = chars.next();
                                let h2 = chars.next();
                                match (h1, h2) {
                                    (Some(a), Some(b)) => {
                                        let hex = format!("{a}{b}");
                                        if let Ok(byte) = u8::from_str_radix(&hex, 16) {
                                            current.push(byte as char);
                                        } else {
                                            current.push_str("\\x");
                                            current.push(a);
                                            current.push(b);
                                        }
                                    }
                                    _ => {
                                        current.push_str("\\x");
                                        if let Some(a) = h1 {
                                            current.push(a);
                                        }
                                    }
                                }
                            }
                            other => {
                                current.push('\\');
                                current.push(other);
                            }
                        }
                    } else {
                        anyhow::bail!("Trailing backslash in double-quoted string");
                    }
                }
                other => current.push(other),
            }
            continue;
        }

        // Unquoted state
        match c {
            '\'' => {
                in_single = true;
                in_token = true;
            }
            '"' => {
                in_double = true;
                in_token = true;
            }
            '\\' => {
                in_token = true;
                if let Some(next) = chars.next() {
                    current.push(next);
                } else {
                    anyhow::bail!("Trailing backslash in command");
                }
            }
            ch if ch.is_whitespace() => {
                if in_token {
                    args.push(std::mem::take(&mut current));
                    in_token = false;
                }
            }
            other => {
                in_token = true;
                current.push(other);
            }
        }
    }

    if in_single || in_double {
        anyhow::bail!("Unclosed quote in command line");
    }

    if in_token {
        args.push(current);
    }

    Ok(args)
}

/// Returns `true` if the command (either a bare command name like `"SET"` or a
/// full command line like `"CONFIG SET maxmemory 0"`) mutates Redis state or
/// server configuration and must be blocked when `conn.read_only == true`.
pub fn is_write_or_mutating_command(cmd: &str) -> bool {
    let tokens = match parse_command_line(cmd) {
        Ok(t) if !t.is_empty() => t,
        _ => {
            let split: Vec<String> = cmd.split_whitespace().map(|s| s.to_string()).collect();
            if split.is_empty() {
                return false;
            }
            split
        }
    };

    let primary = tokens[0].to_ascii_uppercase();
    if WRITE_COMMANDS.contains(primary.as_str()) {
        return true;
    }

    let sub = tokens.get(1).map(|s| s.to_ascii_uppercase());
    let sub2 = tokens.get(2).map(|s| s.to_ascii_uppercase());

    match primary.as_str() {
        "CONFIG" => matches!(
            sub.as_deref(),
            Some("SET" | "RESETSTAT" | "REWRITE")
        ),
        "ACL" => matches!(
            sub.as_deref(),
            Some("SETUSER" | "DELUSER" | "LOAD" | "SAVE")
        ) || (sub.as_deref() == Some("LOG") && sub2.as_deref() == Some("RESET")),
        "CLIENT" => matches!(
            sub.as_deref(),
            Some("KILL" | "PAUSE" | "UNPAUSE" | "REPLY" | "SETNAME" | "TRACKING" | "NO-EVICT" | "NO-TOUCH")
        ),
        "CLUSTER" => matches!(
            sub.as_deref(),
            Some(
                "ADDSLOTS"
                    | "ADDSLOTSRANGE"
                    | "BUMPEPOCH"
                    | "DELSLOTS"
                    | "DELSLOTSRANGE"
                    | "FAILOVER"
                    | "FLUSHSLOTS"
                    | "FORGET"
                    | "MEET"
                    | "REPLICATE"
                    | "RESET"
                    | "SAVECONFIG"
                    | "SET-CONFIG-EPOCH"
                    | "SETSLOT"
            )
        ),
        "SLOWLOG" => sub.as_deref() == Some("RESET"),
        "LATENCY" => sub.as_deref() == Some("RESET"),
        "MEMORY" => sub.as_deref() == Some("PURGE"),
        "SCRIPT" => matches!(sub.as_deref(), Some("FLUSH" | "KILL" | "LOAD")),
        "FUNCTION" => matches!(sub.as_deref(), Some("LOAD" | "DELETE" | "FLUSH" | "RESTORE" | "KILL")),
        "MODULE" => matches!(sub.as_deref(), Some("LOAD" | "LOADEX" | "UNLOAD")),
        "SENTINEL" => matches!(
            sub.as_deref(),
            Some("FAILOVER" | "MONITOR" | "REMOVE" | "SET" | "RESET" | "FLUSHCONFIG")
        ),
        _ => false,
    }
}
