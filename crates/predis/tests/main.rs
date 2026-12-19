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

mod commands;
mod del_test;
mod error_test;
mod exists_test;
mod get_test;
mod key_prefix_processor_test;
mod mget_test;
mod parameters_test;
mod recorded_command_test;
mod redis_strategy_test;
mod server_exception_test;
mod set_test;
mod setex_test;
mod status_test;
mod support;
