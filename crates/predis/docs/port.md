# Predis

A port of `predis/predis` 3.9.0, the PHP client of Redis. MIT; source and
tests copyright Daniele Alessandri and Till Krüss. Unofficial, not affiliated
with or endorsed by the Predis project.

```rust,no_run
use php2rs_compatibility_tools::value::Value;
use php2rs_predis_predis::Client;

let client = Client::new(&Value::from("tcp://127.0.0.1:6379"), &Value::Null)?;
client.call("set", vec!["greeting".into(), "hello".into()])?;
let greeting = client.call("get", vec!["greeting".into()])?;
assert_eq!(Value::from("hello"), greeting.to_value());
# Ok::<(), php2rs_predis_predis::Exception>(())
```

| Contract | Source | Evidence |
|---|---|---|
| `Client`, `Options`, `Parameters` | `src/Client.php`, `src/Configuration/`, `src/Connection/Parameters.php` | `predis_client_test.rs`, the option tests, `parameters_test.rs` |
| the commands and their argument builders | `src/Command/` | `recorded_command_test.rs`, and `connected_command_test.rs` against Redis 6.2, Redis 8.12 and a cluster |
| the connections: TCP, Unix sockets and TLS | `src/Connection/` | `stream_connection_test.rs`, `tls_connection_test.rs`, `connection_errors_test.rs` |
| the clusters and replications, also with Sentinel | `src/Connection/Cluster/`, `src/Connection/Replication/`, `src/Cluster/`, `src/Replication/` | `recorded_connection_test.rs`, `slot_map_test.rs`, `hash_ring_test.rs`, the strategy tests |
| the pipelines | `src/Pipeline/` | `pipeline_test.rs`, `atomic_test.rs`, `fire_and_forget_test.rs`, `connection_error_proof_test.rs` |
| the transactions | `src/Transaction/` | `multi_exec_test.rs` |
| the PUB/SUB and MONITOR consumers, the iterators | `src/Consumer/`, `src/Monitor/`, `src/Collection/` | `pub_sub_consumer_test.rs`, `dispatcher_loop_test.rs`, `monitor_consumer_test.rs`, the key tests |
| the retries and the metrics | `src/Retry/`, `src/Observability/` | `custom_retry_test.rs`, `operation_duration_test.rs`, `error_counter_test.rs` |
| the session handler | `src/Session/Handler.php` | `session_handler_test.rs` |

Upstream has 5,467 tests. 5,373 are ported. The other 94 need a C extension
of PHP, or check something that the types of Rust enforce;
`parity/predis/predis.tsv` has the reason for each one.

The differences from PHP, with their reasons and tests, are in
[differences.md](differences.md).
