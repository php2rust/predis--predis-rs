<a href="https://php2rust.io"><img src="https://raw.githubusercontent.com/php2rust/.github/main/php2rust.svg" alt="php2rust — PHP to Rust" width="360" height="88"></a>

[Website](https://php2rust.io) · [All projects](https://github.com/php2rust)

_php2rust is an independent project. It is not affiliated with, or endorsed by, the authors of the original PHP software._

# php2rs-predis-predis

An unofficial Rust port of [predis/predis](https://github.com/predis/predis)
2.4.1: the PHP client of Redis, with clusters, replication, pipelines,
transactions and PUB/SUB.

[Documentation](https://docs.rs/php2rs-predis-predis) ·
[Source](https://github.com/php2rust/predis--predis-rs/tree/main/crates/predis) ·
[Original PHP package](https://github.com/predis/predis)

```toml
[dependencies]
php2rs-predis-predis = "0.1.0"
php2rs-compatibility-tools = "0.1.0"
```

```rust
use php2rs_compatibility_tools::value::Value;
use php2rs_predis_predis::Client;

let client = Client::new(&Value::from("tcp://127.0.0.1:6379"), &Value::Null)?;
client.call("set", vec!["greeting".into(), "hello".into()])?;
let greeting = client.call("get", vec!["greeting".into()])?;
assert_eq!(greeting.to_value(), Value::from("hello"));
```

- [What is ported, with an example](docs/port.md)
- [The differences from PHP](docs/differences.md)

It is a component to move a PHP application to Rust, not a replacement for
the PHP package. Not affiliated with or endorsed by the Predis project.
See LICENSE and LICENSE-UPSTREAM for copyright and license notices.
