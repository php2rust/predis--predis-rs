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

An unofficial Rust port of [predis/predis](https://github.com/predis/predis) v2.4.1, the PHP Redis client: the parts that symfony/cache uses: the client (over the [redis](https://crates.io/crates/redis) crate) of one server, of a redis-cluster, or of a master and its replicas (listed, or found through Redis Sentinel), its parameters and options, pipelines, the key prefix, replies, and the commands the cache sends. The upstream revision is pinned in `parity/packages.tsv`; `parity/classes/` lists every upstream file and whether it is ported yet.

## Status

| Package | Tests | Ported | n/a | Pending |
|---|---:|---:|---:|---:|
| predis/predis | 3,520 | 125 | 4 | 3,391 |
| **Total** | 3,520 | 125 | 4 | 3,391 |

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
