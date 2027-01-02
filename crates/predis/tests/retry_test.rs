//! Port of the tests of Predis\Retry.
//!
//! Upstream: predis/predis tests/Predis/Retry/RetryTest.php tests/Predis/Retry/Strategy/EqualBackoffTest.php tests/Predis/Retry/Strategy/ExponentialBackoffTest.php tests/Predis/Retry/Strategy/NoBackoffTest.php

use std::cell::Cell;
use std::time::{Duration, Instant};

use php2rs_predis_predis::retry::{
    DEFAULT_BASE, DEFAULT_CAP, EqualBackoff, ExponentialBackoff, NoBackoff, Retry,
    RetryStrategy as _,
};
use php2rs_predis_predis::{Exception, ExceptionClass};
use rstest::rstest;

#[test]
fn testUpdateCatchableExceptionsDoesNotAppendDuplicates() {
    let connection = ExceptionClass::Connection.name();
    let stream_init = ExceptionClass::StreamInit.name();
    let retry = Retry::with_catchable(NoBackoff, 0, &[connection]);
    retry.update_catchable_exceptions(&[stream_init]);
    retry.update_catchable_exceptions(&[stream_init]);
    retry.update_catchable_exceptions(&[stream_init, connection]);
    assert_eq!(vec![connection, stream_init], retry.catchable_exceptions());
}

/// The times in milliseconds: the shortest, and the one of upstream with
/// its delta, and more for a busy computer.
#[rstest]
#[case::no_backoff(Retry::new(NoBackoff, 3), 0, 2_000)]
#[case::equal_backoff(Retry::new(EqualBackoff::new(300_000), 3), 900, 2_900)]
#[case::exponential_backoff_no_jitter(Retry::new(ExponentialBackoff::default(), 3), 56, 2_000)]
#[case::exponential_backoff_with_jitter(
    Retry::new(ExponentialBackoff::new(DEFAULT_BASE, DEFAULT_CAP, true), 3),
    0,
    2_000
)]
fn testCallWithRetry(#[case] retry: Retry, #[case] shortest: u64, #[case] longest: u64) {
    let mut retries = 0;
    let start = Instant::now();
    let result = retry.call_with_retry(
        || {
            if retries >= 3 {
                return Ok(());
            }
            retries += 1;
            Err(Exception::new(ExceptionClass::StreamInit, ""))
        },
        |_| Ok(()),
    );
    let time = start.elapsed();
    result.unwrap();
    assert_eq!(3, retries);
    let expected = Duration::from_millis(shortest)..Duration::from_millis(longest);
    assert!(expected.contains(&time), "{time:?}");
    retry.update_retries_count(10);
    assert_eq!(10, retry.retries());
}

#[test]
fn testNoRetriesOnExcludedRetryableExceptions() {
    let retry = Retry::with_catchable(NoBackoff, 3, &[ExceptionClass::Connection.name()]);
    let (retries, calls) = (Cell::new(0), Cell::new(0));
    let run = || {
        let result: Result<(), Exception> = retry.call_with_retry(
            || {
                calls.set(calls.get() + 1);
                let class = match calls.get() {
                    ..=3 => ExceptionClass::Runtime,
                    4..=7 => ExceptionClass::Connection,
                    _ => ExceptionClass::StreamInit,
                };
                Err(Exception::new(class, ""))
            },
            |_| {
                retries.set(retries.get() + 1);
                Ok(())
            },
        );
        (result.unwrap_err().class, retries.get())
    };
    while calls.get() < 3 {
        assert_eq!((ExceptionClass::Runtime, 0), run());
    }
    assert_eq!((ExceptionClass::Connection, 3), run());
    retry.update_catchable_exceptions(&[ExceptionClass::StreamInit.name()]);
    assert_eq!((ExceptionClass::StreamInit, 6), run());
    assert_eq!(11, calls.get());
}

#[test]
fn computes_the_same_time() {
    assert_eq!(1, EqualBackoff::new(1).compute(1));
    assert_eq!(0, NoBackoff.compute(1));
}

#[test]
fn testCompute() {
    let all = DEFAULT_BASE..=DEFAULT_CAP;
    let backoff = ExponentialBackoff::default();
    assert!(backoff.compute(100) <= DEFAULT_CAP);
    assert!(backoff.compute(0) >= DEFAULT_BASE);
    assert!(all.contains(&backoff.compute(2)));

    let backoff = ExponentialBackoff::new(1_000_000, 10_000_000, false);
    assert!(backoff.compute(100) <= 10_000_000);
    assert!(backoff.compute(0) >= 1_000_000);

    let backoff = ExponentialBackoff::new(DEFAULT_BASE, -1, false);
    assert_eq!(DEFAULT_BASE * 2, backoff.compute(1));

    let backoff = ExponentialBackoff::new(DEFAULT_BASE, DEFAULT_CAP, true);
    assert!((0..=DEFAULT_BASE).contains(&backoff.compute(0)));
    assert!((0..=DEFAULT_CAP).contains(&backoff.compute(6)));
}
