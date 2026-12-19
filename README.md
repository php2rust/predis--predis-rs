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

An unofficial Rust port of [predis/predis](https://github.com/predis/predis) v2.4.1, the PHP Redis client: its command classes with their argument builders, the command factories, processors and containers, and the client (over the [redis](https://crates.io/crates/redis) crate) of one server, of a redis-cluster, or of a master and its replicas (listed, or found through Redis Sentinel), its parameters and options, pipelines, the key prefix and replies. All of Predis is ported in steps; transactions, Pub/Sub, `MONITOR`, the iterators and the session handler are not ported yet. The upstream revision is pinned in `parity/packages.tsv`; `parity/classes/` lists every upstream file and whether it is ported yet.

## Status

| Package | Tests | Ported | n/a | Pending |
|---|---:|---:|---:|---:|
| predis/predis | 3,520 | 1,742 | 4 | 1,774 |
| **Total** | 3,520 | 1,742 | 4 | 1,774 |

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
functions that `crates/predis/src/php.rs` stands in for.

## Differences from Predis

- The methods of an argument builder take the builder and give it back, and
  the constructor arguments of a schema field are methods (`.alias()`,
  `.sortable()`), so PHP's defaults are left out instead of passed.
- `AggregateArguments::sort_by` has no call without arguments: upstream's
  `sortBy()` then sends `MAX` with `null`.
- The classes of commands are values (`command::Definition`) with functions
  for `setArguments()` and `parseResponse()`; the script and the number of
  keys of a script command are constants of its class.
- `Client` makes its commands from upstream's list only: it takes no factory
  yet (the `commands` option), and has no containers as properties
  (`command::container::Container::create` makes them).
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

The connected tests (upstream's `@group connected`) need a Redis server:
set `REDIS_SERVER_HOST` (and `REDIS_SERVER_PORT`, default 6379). They
flush database `REDIS_SERVER_DBNUM` (default 15). Without
`REDIS_SERVER_HOST` they return early.

Not affiliated with or endorsed by the Predis project. See LICENSE and LICENSE-UPSTREAM for copyright and license notices.
