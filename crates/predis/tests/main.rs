//! The ported upstream tests (tests/Predis/**/*Test.php), built as one
//! binary: one module per test class.
//!
//! Upstream: none

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    non_snake_case,
    reason = "test code: PHPUnit's test names, and a panic is a test failure"
)]
#![expect(
    clippy::doc_markdown,
    reason = "the module docs name upstream's command tests (GET_Test.php) as they are spelled"
)]

mod abstract_container_test;
mod cluster_container_test;
mod command_test;
mod commands;
mod container_factory_test;
mod del_test;
mod error_test;
mod exists_test;
mod get_test;
mod key_prefix_processor_test;
mod mget_test;
mod parameters_test;
mod processor_chain_test;
mod raw_command_test;
mod raw_factory_test;
mod recorded_builders;
mod recorded_command_test;
mod redis_factory_test;
mod redis_strategy_test;
mod script_command_test;
mod server_exception_test;
mod set_test;
mod setex_test;
mod status_test;
mod subcommand_strategy_resolver_test;
mod support;
