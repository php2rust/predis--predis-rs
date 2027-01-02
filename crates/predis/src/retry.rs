//! Port of Predis\Retry: how often, and after what time, a failed
//! operation is done again.
//!
//! Upstream: predis/predis src/Retry/Retry.php src/Retry/Strategy/EqualBackoff.php src/Retry/Strategy/ExponentialBackoff.php src/Retry/Strategy/NoBackoff.php src/Retry/Strategy/RetryStrategyInterface.php

use std::sync::Mutex;
use std::time::Duration;
use std::{fmt, thread};

use php2rs_compatibility_tools::value::{PhpArray, PhpObject, random};

use crate::exception::{Exception, ExceptionClass};
use crate::observability;
use crate::php::lock;

/// `RetryStrategyInterface::DEFAULT_BASE`, in microseconds.
pub const DEFAULT_BASE: i64 = 8 * 1000;
/// `RetryStrategyInterface::DEFAULT_CAP`, in microseconds.
pub const DEFAULT_CAP: i64 = 512 * 1000;

/// `Predis\Retry\Strategy\RetryStrategyInterface`.
pub trait RetryStrategy: fmt::Debug + Send + Sync + 'static {
    /// `compute($failures)`: the time to wait in microseconds, after this
    /// number of failures.
    fn compute(&self, failures: u32) -> i64;
}

/// The same time after each failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EqualBackoff {
    backoff: i64,
}

impl EqualBackoff {
    /// `new EqualBackoff($backoff)`, in microseconds.
    pub const fn new(backoff: i64) -> Self {
        Self { backoff }
    }
}

impl RetryStrategy for EqualBackoff {
    fn compute(&self, _failures: u32) -> i64 {
        self.backoff
    }
}

/// No time between a failure and the next try.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoBackoff;

impl RetryStrategy for NoBackoff {
    fn compute(&self, _failures: u32) -> i64 {
        0
    }
}

/// Twice the time after each failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExponentialBackoff {
    base: i64,
    cap: i64,
    with_jitter: bool,
}

impl Default for ExponentialBackoff {
    fn default() -> Self {
        Self::new(DEFAULT_BASE, DEFAULT_CAP, false)
    }
}

impl ExponentialBackoff {
    /// `new ExponentialBackoff($base, $cap, $withJitter)`, in
    /// microseconds: the first and the longest time (-1 for no limit), and
    /// whether each time is a random part of the computed one.
    pub const fn new(base: i64, cap: i64, with_jitter: bool) -> Self {
        Self {
            base,
            cap,
            with_jitter,
        }
    }

    /// `getBase()`.
    pub const fn base(&self) -> i64 {
        self.base
    }

    /// `getCap()`.
    pub const fn cap(&self) -> i64 {
        self.cap
    }
}

impl RetryStrategy for ExponentialBackoff {
    fn compute(&self, failures: u32) -> i64 {
        let backoff = self.base.saturating_mul(2_i64.saturating_pow(failures));
        if self.with_jitter {
            let max = i64::from(i32::MAX);
            let random = random::mt_rand_range(0, max - 1).unwrap_or(0);
            let random = i128::from(random) * i128::from(backoff) / i128::from(max);
            return self.cap.min(i64::try_from(random).unwrap_or(i64::MAX));
        }
        if self.cap > 0 {
            return self.cap.min(backoff);
        }
        backoff
    }
}

/// What a [`Retry`] object changes.
#[derive(Debug, Clone)]
struct State {
    retries: i64,
    catchable: Vec<&'static str>,
}

/// `Predis\Retry\Retry`. It is a PHP object: the parameter `retry` of a
/// connection.
#[derive(Debug)]
pub struct Retry {
    strategy: Box<dyn RetryStrategy>,
    state: Mutex<State>,
}

impl Retry {
    /// `new Retry($backoffStrategy, $retries)`: a negative number of
    /// retries is for no limit. It catches a `TimeoutException`, a
    /// `ConnectionException` and a `StreamInitException`.
    pub fn new(strategy: impl RetryStrategy, retries: i64) -> Self {
        let catchable = [
            ExceptionClass::Timeout,
            ExceptionClass::Connection,
            ExceptionClass::StreamInit,
        ];
        Self::with_catchable(strategy, retries, &catchable.map(ExceptionClass::name))
    }

    /// `new Retry($backoffStrategy, $retries, $catchableExceptions)`: the
    /// names of the classes that it catches.
    pub fn with_catchable(
        strategy: impl RetryStrategy,
        retries: i64,
        catchable: &[&'static str],
    ) -> Self {
        Self {
            strategy: Box::new(strategy),
            state: Mutex::new(State {
                retries,
                catchable: catchable.to_vec(),
            }),
        }
    }

    /// `updateRetriesCount($retries)`.
    pub fn update_retries_count(&self, retries: i64) {
        lock(&self.state).retries = retries;
    }

    /// `updateCatchableExceptions($catchableExceptions)`: adds the names of
    /// classes.
    pub fn update_catchable_exceptions(&self, catchable: &[&'static str]) {
        let mut state = lock(&self.state);
        for class in catchable {
            if !state.catchable.contains(class) {
                state.catchable.push(class);
            }
        }
    }

    /// `$retry->catchableExceptions`.
    pub fn catchable_exceptions(&self) -> Vec<&'static str> {
        lock(&self.state).catchable.clone()
    }

    /// `getRetries()`.
    pub fn retries(&self) -> i64 {
        lock(&self.state).retries
    }

    /// `getStrategy()`.
    pub fn strategy(&self) -> &dyn RetryStrategy {
        &*self.strategy
    }

    /// `callWithRetry($do, $fail)`: the result of `operation`, which is
    /// called again after an exception that this object catches; `fail` is
    /// called before each new try.
    ///
    /// # Errors
    ///
    /// The last exception of `operation`, or the one of `fail`.
    pub fn call_with_retry<T>(
        &self,
        mut operation: impl FnMut() -> Result<T, Exception>,
        mut fail: impl FnMut(&Exception) -> Result<(), Exception>,
    ) -> Result<T, Exception> {
        let mut failures = 0_u32;
        loop {
            let exception = match operation() {
                Ok(result) => return Ok(result),
                Err(exception) => exception,
            };
            let State { retries, catchable } = lock(&self.state).clone();
            if !catchable.iter().any(|class| exception.class.is_a(class)) {
                return Err(exception);
            }
            let backoff = self.strategy.compute(failures);
            failures = failures.saturating_add(1);
            if retries >= 0 && i64::from(failures) > retries {
                return Err(exception);
            }
            if let Some(collector) = observability::collector() {
                collector.record_retry(&exception);
            }
            fail(&exception)?;
            if let Ok(backoff @ 1..) = u64::try_from(backoff) {
                thread::sleep(Duration::from_micros(backoff));
            }
        }
    }
}

impl PhpObject for Retry {
    fn class(&self) -> &'static str {
        "Predis\\Retry\\Retry"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }
}
