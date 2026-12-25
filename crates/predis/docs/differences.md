# Differences from PHP

This is the complete list of the known differences between `php2rs-predis-predis` and
`predis/predis` 2.4.1. Each one has its reason, and the test that fixes the behaviour
of the port. "Types" in the last column means that the compiler enforces it.

Review: on 2026-12-26 the number of assertions of each ported test was compared with the
PHP test. Not yet approved by the owner.

| No. | In PHP | In this port | Reason | Test |
|---|---|---|---|---|
| 1 | A `Client` belongs to one request. | A `Client` may be used by several threads. A command, a pipeline and a transaction keep the other threads away from their server until they end. A PUB/SUB or MONITOR consumer does not: give it a client of its own. | PHP has no threads. | `turns_test.rs` |
| 2 | Predis can use the connections `PhpiredisStreamConnection`, `PhpiredisSocketConnection`, `RelayConnection` and `WebdisConnection`. | They are not there. Naming one gives a `NotSupportedException`, and the scheme `http` is unknown. The Relay pipeline, transaction and consumer, and `PhpiredisCRC16`, are not there. | They need the C extensions phpiredis or relay. Upstream has deprecated the phpiredis ones and Webdis. | `connections_option_test.rs` |
| 3 | A reply has no limits, and a length that is not a number reads as 0. | A `ProtocolException` for a string above 512 MiB, an array above 2^32 - 1 elements, more than 128 arrays in one another, and a length that is not a number. | A server that is not Redis cannot fill the memory. | `connection_errors_test.rs` |
| 4 | TLS has the versions that OpenSSL allows, also below 1.2. | TLS 1.2 and 1.3. Options that leave neither give a `NotSupportedException`. | rustls has no older version. | `limits_the_versions_of_tls` |
| 5 | The option `ssl` takes `capath`, `ciphers`, `security_level`, `verify_depth`, `capture_peer_cert` and `capture_peer_cert_chain`, and an encrypted private key with `passphrase`. | These give a `NotSupportedException`. | rustls has no equal for them ([issue 12](https://github.com/php2rust/predis--predis-rs/issues/12)). | `refuses_the_options_that_rustls_does_not_have` |
| 6 | OpenSSL accepts a certificate of X.509 version 1. | It is refused. | rustls does not read it. | `connection_errors_test.rs` |
| 7 | A persistent stream whose TLS fails stays open and cannot be used. | It is closed, so that the next connection can work. | The open stream has no use. | `connection_errors_test.rs` |
| 8 | The option `commands` takes the name of a class of the application. | It knows the names of Predis' classes. Your own command is `OptionValue::Definitions`. | Rust cannot find a type by its name at run time. | `commands_option_test.rs` |
| 9 | `$client->acl` gives a container, and `$client->get()` calls a command. | `client.container("acl")` and `client.call("get", ...)`. | Rust has no magic methods. | Types |
| 10 | `pipeline()`, `transaction()` and `pubSubLoop()` take options, a callable, or both. | Each form is a method: for example `create_pipeline()`, `pipeline_with()` and `pipeline()`. They borrow the client. | Rust has no optional or mixed parameters. | Types |
| 11 | `AbortedMultiExecException::getTransaction()` gives the transaction. | It is not there. | The exception cannot hold a transaction that borrows the client. | None |
| 12 | `Client::getIterator()` iterates over clients of the nodes. | `Client::clients()` gives a list of the id of each node and its client. | The same data. | `testGetIteratorWithTraversableConnections` |
| 13 | `ConnectionErrorProof` puts exceptions and replies in one array. After a read error it can give fewer elements than commands, or a `ValueError`. | It gives a `Result` for each command. Each command without a reply has the exception. | PHP counts its queue after it took commands from it, which is an upstream error. | `connection_error_proof_test.rs` |
| 14 | `Session\Handler` is registered with `session_set_save_handler()`. Its lifetime is `session.gc_maxlifetime`. | The application calls the handler. Its lifetime is the option `gc_maxlifetime`, or 1440 seconds. | Rust has no session module and no `php.ini`. | `session_handler_test.rs` |
| 15 | A class of a command extends `Command` and may implement `PrefixableCommandInterface`. | A command class is a value, `command::Definition`, with functions for `setArguments()` and `parseResponse()`. | Rust has no inheritance. | Types |
| 16 | An argument builder has constructor arguments and default values. | The arguments are methods, for example `.alias()` and `.sortable()`. A default is left out. | Rust has no default values. | Types |
| 17 | `AggregateArguments::sortBy()` without arguments sends `MAX` with `null`. | `sort_by` has no call without arguments. | The PHP call has no use. | Types |
| 18 | A distributor gives its hash generator with `getHashGenerator()`. Nodes are compared by identity. | The distributor gives the hash itself. Nodes are compared by value. | Rust values have no identity. | `hash_ring_test.rs` |
| 19 | A `ProcessorChain` may have gaps in its indexes. | An index after the end adds the processor at the end. | The chain is a list. | `processor_chain_test.rs` |
| 20 | A missing argument reads as `null` and gives the warning "Undefined array key". | It reads as `null` without the warning. | The result is the same. | `recorded_command_test.rs` |
| 21 | `HSCAN` looks for `NOVALUES` in the arguments given to `setArguments()`. | It looks in the arguments that the command has, so also in those of `setRawArguments()`. | The reply is then read correctly in both cases. | `recorded_command_test.rs` |
| 22 | An exception of a `toArray()` method of the application keeps its class. | It arrives as an `Error` with its message. | The port knows the classes of Predis only. | None |
| 23 | Connections, clusters and parameters can be serialized. | They cannot. Parameters can be cloned. | The port has no PHP `serialize()` for objects. | None |
