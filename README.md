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

An unofficial Rust port of [predis/predis](https://github.com/predis/predis) v2.4.1, the PHP Redis client: its command classes (all but the Search, `FT.*`, and TimeSeries, `TS.*`, commands), and the parts of the client that symfony/cache uses: the client (over the [redis](https://crates.io/crates/redis) crate) of one server, of a redis-cluster, or of a master and its replicas (listed, or found through Redis Sentinel), its parameters and options, pipelines, the key prefix and replies. The upstream revision is pinned in `parity/packages.tsv`; `parity/classes/` lists every upstream file and whether it is ported yet.

## Status

| Package | Tests | Ported | n/a | Pending |
|---|---:|---:|---:|---:|
| predis/predis | 3,520 | 1,409 | 4 | 2,107 |
| **Total** | 3,520 | 1,409 | 4 | 2,107 |

## Recorded tests

The upstream tests of the command classes that need no server are recorded,
not written again. `oracle/recorders/command_tests.php` runs upstream's own
tests in PHP and writes the calls that each test makes on its command, with
their results, to `crates/predis/tests/data/command/`;
`crates/predis/tests/recorded_command_test.rs` replays them. To record them
again, with PHP 8.4 and the checkout of `scripts/fetch-upstream.sh`:

```sh
php oracle/recorders/command_tests.php Redis/Json > crates/predis/tests/data/command/json.json
```

`Redis/*` gives `redis.json`, `Redis/AbstractCommand` `abstract_command.json`,
`Traits` `traits.json`, and each module's directory the file of its name.

## Differences from Predis

- The Search and TimeSeries commands are refused as unknown commands.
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

The connected tests (upstream's `@group connected`) need a Redis server:
set `REDIS_SERVER_HOST` (and `REDIS_SERVER_PORT`, default 6379). They
flush database `REDIS_SERVER_DBNUM` (default 15). Without
`REDIS_SERVER_HOST` they return early.

Not affiliated with or endorsed by the Predis project. See LICENSE and LICENSE-UPSTREAM for copyright and license notices.
