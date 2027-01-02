<a href="https://php2rust.io"><img src="https://raw.githubusercontent.com/php2rust/.github/main/php2rust.svg" alt="php2rust — PHP to Rust" width="360" height="88"></a>

[Website](https://php2rust.io) · [All projects](https://github.com/php2rust)

_php2rust is an independent project. It is not affiliated with, or endorsed by, the authors of the original PHP software._

# predis--predis-rs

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

An unofficial Rust port of [predis/predis](https://github.com/predis/predis) v3.9.0, the PHP Redis client: its command classes with their argument builders, the command factories, processors and containers, and the client with its connections (TCP, Unix sockets, TLS with [rustls](https://crates.io/crates/rustls)) and text protocol, of one server, of a redis-cluster, or of a master and its replicas (listed, or found through Redis Sentinel), its parameters and options, pipelines (plain, atomic, fire-and-forget and error-proof), `MULTI`/`EXEC` transactions with check-and-set and retries, the Pub/Sub consumers (also sharded, and of a cluster) and their dispatcher loops, the consumer of push notifications, the `MONITOR` consumer, the metrics of OpenTelemetry, the iterators of `SCAN`, `SSCAN`, `ZSCAN`, `HSCAN` and `LRANGE`, the key prefix and replies, and the hash rings and slot maps of a sharded client. The session handler is ported too. The classes that need a C extension of PHP are not. The upstream revision is pinned in `parity/packages.tsv`; `parity/classes/` lists every upstream file and whether it is ported yet.

## Crate

The crate is `php2rs-predis-predis` ([README](crates/predis/README.md)).
The old name `predis` still works: `old-name/` forwards to it.
[port.md](crates/predis/docs/port.md) shows what is ported, with an example,
and [differences.md](crates/predis/docs/differences.md) lists every known
difference from PHP. Nothing is published on crates.io.

## Status

| Package | Tests | Ported | n/a | Pending |
|---|---:|---:|---:|---:|
| predis/predis | 5,467 | 5,373 | 94 | 0 |
| **Total** | 5,467 | 5,373 | 94 | 0 |

## Recorded tests

The upstream tests of the command classes and argument builders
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
`Argument/TimeSeries` `argument_time_series.json`, and each module's directory the
file of its name. `oracle/recorders/php_functions.php` records the PHP
functions that the command classes use, to compare `php2rs-compatibility-tools`'s with.

The command tests that need a Redis server are recorded too:
`oracle/recorders/connected_tests.php` runs them in PHP against a server and
writes every call on the client with its reply, and
`crates/predis/tests/connected_command_test.rs` makes the same calls against
the same server ("Checks" says how to start it).
`crates/predis/tests/data/connected/` has one file for each server; a test is
in the file of the first one that meets its requirements:

| File | Image | Arguments of the recorder |
|---|---|---|
| `redis_8.json` | `redislabs/client-libs-test:8.12.0` | `standalone` |
| `redis_6.json` | `redislabs/client-libs-test:rs-6.2.6-v19` | `standalone redis_8.json` |
| `cluster.json` | the first one, as a cluster | `cluster` |

The recorder reads `REDIS_SERVER_HOST` (and `REDIS_SERVER_PORT`), or
`REDIS_CLUSTER_ENDPOINTS` for the cluster. Each file is made of three
recordings, each against a new server and one of them with `PAUSE=3000`, by
`oracle/recorders/connected_merge.php`. Of a number or a text that differs
between them (a time, an address) only the type is compared. The tests whose
reply is a random member, the state of the server or differs in other ways
are named in `connected_tests.php` and have Rust tests of their own.

The tests of the aggregate connections (clusters and replications) use mock
objects for the servers. `oracle/recorders/connection_tests.php` writes each
call on the connection and what the connection then did with its servers to
`crates/predis/tests/data/connection.json`;
`crates/predis/tests/recorded_connection_test.rs` expects the same of the Rust
connections. `oracle/recorders/connection_errors.php` records what PHP says of
a server that is not there, does not answer, or has a TLS certificate that is
refused, for `crates/predis/tests/connection_errors_test.rs`. The certificates
are made for each run.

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
  -e REDIS_CLUSTER=no -e PORT=6379 redislabs/client-libs-test:8.12.0 \
  --enable-debug-command yes --enable-module-command yes --save
docker run -d --rm --name redis-6 --network predis-test \
  -e REDIS_CLUSTER=no -e PORT=6379 redislabs/client-libs-test:rs-6.2.6-v19 --save
docker run -d --rm --name redis-cluster --network predis-test \
  -e REDIS_CLUSTER=yes -e NODES=6 -e REPLICAS=1 -e PORT=16379 \
  --entrypoint bash redislabs/client-libs-test:8.12.0 -c \
  'exec /opt/redis/scripts/entrypoint.sh --cluster-announce-ip $(hostname -i) --cluster-bus-port-protected-mode no --save'
```

| Variable | Value in that network |
|---|---|
| `REDIS_8_SERVER` | `redis-8:6379` |
| `REDIS_6_SERVER` | `redis-6:6379` |
| `REDIS_CLUSTER_ENDPOINTS` | `redis-cluster:16379,redis-cluster:16380,redis-cluster:16381` |
| `REDIS_SERVER_HOST` (and `REDIS_SERVER_PORT`, default 6379) | `redis-8`, or any Redis server from 6.2 on: these tests flush database `REDIS_SERVER_DBNUM` (default 15) only |
| `REDIS_TLS_SERVER`, `REDIS_TLS_CA` | `host:port` of a Redis server with `tls-port` and `tls-auth-clients no`, and the file of the authority of its certificate |
| `REDIS_TLS_CERTIFICATE`, `REDIS_TLS_KEY` | the files of a certificate of that authority and its key, for a client that shows one |
| `REDIS_TLS_CLUSTER`, `REDIS_TLS_CLUSTER_CA`, `REDIS_TLS_CLUSTER_CERTIFICATE`, `REDIS_TLS_CLUSTER_KEY` | the same of a cluster with TLS |
| `REDIS_SENTINEL_ENDPOINTS` | `host:port` of the Sentinels of a master and its replica, whose service is `predis-test` |

Not affiliated with or endorsed by the Predis project. See LICENSE and LICENSE-UPSTREAM for copyright and license notices.
