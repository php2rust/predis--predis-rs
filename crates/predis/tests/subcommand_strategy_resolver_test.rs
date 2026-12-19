//! Port of tests/Predis/Command/Strategy/SubcommandStrategyResolverTest.php.
//!
//! Upstream: predis/predis tests/Predis/Command/Strategy/SubcommandStrategyResolverTest.php

use predis::ExceptionClass;
use predis::command::strategy::{FunctionsStrategy, SubcommandStrategyResolver};

use crate::support::assert_throws;

#[test]
fn testResolveCorrectStrategy() {
    let resolver = SubcommandStrategyResolver::default();
    let strategy = resolver.resolve("functions", "load").unwrap();
    assert_eq!(FunctionsStrategy::Load, strategy);
}

#[test]
fn testResolveCorrectlyResolvesStrategyWithGivenWordSeparator() {
    let resolver = SubcommandStrategyResolver::new(Some("_"));
    let strategy = resolver.resolve("functions_", "load_").unwrap();
    assert_eq!(FunctionsStrategy::Load, strategy);
}

#[test]
fn testResolveThrowsExceptionOnNonExistingStrategy() {
    assert_throws(
        SubcommandStrategyResolver::default().resolve("foo", "bar"),
        ExceptionClass::InvalidArgument,
        "Non-existing container command given",
    );
}
