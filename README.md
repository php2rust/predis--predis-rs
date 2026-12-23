# predis--predis-rs

<a href="https://www.php2rust.io/"><img src="php2rust.svg" alt="php2rust — PHP to Rust" width="360" height="88"></a>

[Website](https://www.php2rust.io/) · [All projects](https://github.com/php2rust)

## Purpose

The main purpose of php2rust is to support the migration of applications
built on PHP's Symfony framework to Rust. The long-term goal is to replace
all non-Rust code in those applications while preserving application behavior.

Dependencies are ported as separate projects to keep the code modular,
reduce complexity, and make each component easier to develop and maintain.

**These ports are migration components, not drop-in replacements for PHP
packages.** They provide building blocks for converting applications to Rust;
they are not intended to be installed in an existing PHP application as
package substitutes. Supported behavior is limited to each project's
documented scope.

An unofficial Rust port of [predis/predis](https://github.com/predis/predis) v2.4.1, the PHP Redis client: its command classes with their argument builders, the command factories, processors and containers, and the client with its connections (TCP, Unix sockets, TLS with [rustls](https://crates.io/crates/rustls)) and text protocol, of one server, of a redis-cluster, or of a master and its replicas (listed, or found through Redis Sentinel), its parameters and options, pipelines (plain, atomic and fire-and-forget), `MULTI`/`EXEC` transactions with check-and-set and retries, the Pub/Sub consumer and its dispatcher loop, the `MONITOR` consumer, the iterators of `SCAN`, `SSCAN`, `ZSCAN`, `HSCAN` and `LRANGE`, the key prefix and replies, and the hash rings and slot maps of a sharded client. All of Predis is ported in steps; the session handler is not ported yet. The upstream revision is pinned in `parity/packages.tsv`; `parity/classes/` lists every upstream file and whether it is ported yet.

## Status

| Package | Tests | Ported | n/a | Pending |
|---|---:|---:|---:|---:|
| predis/predis | 3,520 | 3,351 | 94 | 75 |
| **Total** | 3,520 | 3,351 | 94 | 75 |

## Recorded tests

The upstream tests of the command classes, argument builders and strategies
that need no server are recorded, not written again. `oracle/recorders/command_tests.php` runs upstream's own
tests in PHP and writes the calls that each test makes on its command, with
their results, to `crates/predis/tests/data/command/`;
`crates/predis/tests/recorded_command_test.rs` replays them. To record them
again, with PHP 8.4 and the checkout of `scripts/fetch-upstream.sh`:

```sh
php oracle/recorders/command_tests.php Redis/Json > crates/predis/tests/data/command/json.json
```

`Redis/*` gives `redis.json`, `Redis/AbstractCommand` `abstract_command.json`,
`Traits` `traits.json`, `Argument/Search` `argument_search.json`,
`Argument/TimeSeries` `argument_time_series.json`,
`Strategy/ContainerCommands` `strategy.json`, and each module's directory the
file of its name. `oracle/recorders/php_functions.php` records the PHP
functions that the command classes use, to compare `php2rust-value`'s with.

The command tests that need a Redis server are recorded too:
`oracle/recorders/connected_tests.php` runs them in PHP against a server and
writes every call on the client with its reply, and
`crates/predis/tests/connected_command_test.rs` makes the same calls against
the same server ("Checks" says how to start it).
`crates/predis/tests/data/connected/` has one file for each server; a test is
in the file of the first one that meets its requirements:

| File | Image | Arguments of the recorder |
|---|---|---|
| `redis_8.json` | `redislabs/client-libs-test:8.0-RC2-pre` | `standalone` |
| `redis_6.json` | `redislabs/client-libs-test:rs-6.2.6-v19` | `standalone redis_8.json` |
| `cluster.json` | the first one, as a cluster | `cluster` |

The recorder reads `REDIS_SERVER_HOST` (and `REDIS_SERVER_PORT`), or
`REDIS_CLUSTER_ENDPOINTS` for the cluster. Each file is made of three
recordings, each against a new server, by
`oracle/recorders/connected_merge.php`. It refuses a test whose replies
differ between them, except for the order of a set's members: the few tests
whose reply is a time, a random member or the state of the server are named in
`connected_tests.php` and have Rust tests of their own.

The tests of the aggregate connections (clusters and replications) use mock
objects for the servers. `oracle/recorders/connection_tests.php` writes each
call on the connection and what the connection then did with its servers to
`crates/predis/tests/data/connection.json`;
`crates/predis/tests/recorded_connection_test.rs` expects the same of the Rust
connections. `oracle/recorders/connection_errors.php` records what PHP says of
a server that is not there, does not answer, or has a TLS certificate that is
refused, for `crates/predis/tests/connection_errors_test.rs`. The certificates
are made for each run.

## Differences from Predis

- The connections that need an extension of PHP (phpiredis, Relay, Webdis) are
  not ported: naming one gives a `NotSupportedException`, and the scheme
  `http` is unknown.
- A reply has limits, after which there is a `ProtocolException`: 512 MiB for
  a string, 2^32 - 1 elements for an array, and 128 arrays in one another. PHP
  has none, and reads a length that is not a number as 0.
- TLS is version 1.2 or 1.3. The options of `ssl` that are not ported
  (`capath`, `ciphers`, `security_level`, `verify_depth`,
  `min_proto_version`, `max_proto_version`, the capture of certificates) are
  refused with a `NotSupportedException`. A persistent stream whose TLS fails
  is closed; PHP keeps it. A certificate of X.509 version 1 (one made without
  extensions) is refused, as php2rust-http-stream refuses it; PHP with OpenSSL
  accepts it. The TLS code moves to the crate that
  php2rust-compatibility-tools shares, once that has it.
- The option `commands` knows the names of Predis' command classes only; a
  class of your own is given as `OptionValue::Definitions`.
- `Pipeline\ConnectionErrorProof` and the Relay pipeline and transaction are
  not ported. A pipeline, a transaction and a consumer borrow their client,
  and a transaction or a pipeline is filled by a closure given to
  `execute_with()` (`$tx->execute($callable)`).
- `AbortedMultiExecException::getTransaction()` is not ported: the
  exception does not hold the transaction that borrowed the client.
- `Client::getIterator()` is `Client::clients()`, a list of the node id and
  its client.

- The methods of an argument builder take the builder and give it back, and
  the constructor arguments of a schema field are methods (`.alias()`,
  `.sortable()`), so PHP's defaults are left out instead of passed.
- `AggregateArguments::sort_by` has no call without arguments: upstream's
  `sortBy()` then sends `MAX` with `null`.
- The classes of commands are values (`command::Definition`) with functions
  for `setArguments()` and `parseResponse()`; the script and the number of
  keys of a script command are constants of its class.
- The containers of `Client` are a method, `client.container("acl")` for
  `$client->acl`.
- A distributor gives its hash itself (`HashGenerator`), not through
  `getHashGenerator()`, and its nodes are compared by value.
- A `SlotMap` is iterated as its `to_array()`.
- A `ProcessorChain` has no gaps: an index after its end adds at the end.
- A missing argument reads as `null` as in PHP, but without PHP's
  "Undefined array key" warning.
- `Command::set_arguments` and `Command::parse_response` return the
  exception that PHP throws, a `TypeError` too.
- `HSCAN` looks for `NOVALUES` in the arguments that the command has, not
  in a copy of those given to `setArguments()`, so it also finds one given
  to `setRawArguments()`.
- The exception of a `toArray()` method that the caller writes for an
  argument object of their own arrives as an `Error` with its message.

## Checks

There is no hosted CI. Run every gate locally, from any directory:

```sh
python scripts/port_check.py
```

It runs `cargo +nightly fmt --check` (rustfmt.toml has nightly-only options),
clippy with `-D warnings` with and without `--all-features`,
`cargo test --workspace --all-features`, the script tests and the sources,
parity and classes checks. It reuses `dev_check.py full`. Every check runs
even after a failure; the failures are listed at the end.

The connected tests (upstream's `@group connected`) need Redis servers. Without
one they pass, with a line `skipped: REDIS_8_SERVER is not set: <test>` on the
standard error; with `REDIS_REQUIRE_SERVERS=1` they fail instead. Most need
the servers that they were recorded with ("Recorded tests"); these must be
empty ones of their own, because the tests flush and configure them:

```sh
docker network create predis-test
docker run -d --rm --name redis-8 --network predis-test \
  -e REDIS_CLUSTER=no -e PORT=6379 redislabs/client-libs-test:8.0-RC2-pre \
  --enable-debug-command yes --enable-module-command yes --save
docker run -d --rm --name redis-6 --network predis-test \
  -e REDIS_CLUSTER=no -e PORT=6379 redislabs/client-libs-test:rs-6.2.6-v19 --save
docker run -d --rm --name redis-cluster --network predis-test \
  -e REDIS_CLUSTER=yes -e NODES=6 -e REPLICAS=1 -e PORT=16379 \
  --entrypoint bash redislabs/client-libs-test:8.0-RC2-pre -c \
  'exec /opt/redis/scripts/entrypoint.sh --cluster-announce-ip $(hostname -i) --save'
```

| Variable | Value in that network |
|---|---|
| `REDIS_8_SERVER` | `redis-8:6379` |
| `REDIS_6_SERVER` | `redis-6:6379` |
| `REDIS_CLUSTER_ENDPOINTS` | `redis-cluster:16379,redis-cluster:16380,redis-cluster:16381` |
| `REDIS_SERVER_HOST` (and `REDIS_SERVER_PORT`, default 6379) | `redis-8`, or any Redis server from 6.2 on: these tests flush database `REDIS_SERVER_DBNUM` (default 15) only |
| `REDIS_TLS_SERVER`, `REDIS_TLS_CA` | `host:port` of a Redis server with `tls-port` and `tls-auth-clients no`, and the file of the authority of its certificate |

Not affiliated with or endorsed by the Predis project. See LICENSE and LICENSE-UPSTREAM for copyright and license notices.
