//! Helpers of the tests: values, PHPUnit's `assertSame()`, and the client
//! of the connected tests (`PredisTestCase::createClient()`).
//!
//! The connected tests (upstream's `@group connected`) need a Redis
//! server: set `REDIS_SERVER_HOST` (and `REDIS_SERVER_PORT`, default
//! 6379). They use the database `REDIS_SERVER_DBNUM` (default 15, not
//! upstream's 0, because each test flushes it). Without
//! `REDIS_SERVER_HOST` they are skipped, as the symfony/cache tests skip
//! without `REDIS_HOST`.
//!
//! Upstream: none

use std::sync::{Mutex, MutexGuard};
use std::{env, fmt};

use php_value::{PhpArray, PhpString, Value};
use predis::{Client, Exception, ExceptionClass, Response};

/// A list of values: `vals!["a", 1_i64]` is `['a', 1]`.
macro_rules! vals {
    ($($value:expr),* $(,)?) => {
        Vec::<php_value::Value>::from([$(php_value::Value::from($value)),*])
    };
}
pub(crate) use vals;

/// `['a' => 1, ...]`.
pub fn assoc(entries: &[(&str, Value)]) -> PhpArray {
    let mut array = PhpArray::new();
    for (key, value) in entries {
        array.insert(*key, value.clone());
    }
    array
}

/// A PHP list.
pub fn list(values: Vec<Value>) -> Value {
    Value::Array(PhpArray::list(values))
}

/// A binary string.
pub fn bytes(value: &[u8]) -> Value {
    Value::String(PhpString::from(value.to_vec()))
}

/// `assertSame($expected, $actual)`.
#[track_caller]
pub fn assert_same(expected: &Value, actual: &Value) {
    assert!(
        expected.identical(actual),
        "expected {expected:?}, got {actual:?}"
    );
}

/// `assertSame($expected, $command->getArguments())`.
#[track_caller]
pub fn assert_arguments(expected: &[Value], actual: &PhpArray) {
    assert_same(&list(expected.to_vec()), &Value::Array(actual.clone()));
}

/// `expectException($class); expectExceptionMessage($message)`: the
/// message is a part of the exception's message.
#[track_caller]
pub fn assert_throws<T: fmt::Debug>(
    result: Result<T, Exception>,
    class: ExceptionClass,
    message: &str,
) {
    let error = result.expect_err("an exception was expected");
    assert_eq!(class, error.class, "{error}");
    assert!(error.message.contains(message), "{error}");
}

/// The value of a reply (`$client->get(...)` and the others).
#[track_caller]
pub fn reply(response: Result<Response, Exception>) -> Value {
    response.expect("the command failed").to_value()
}

static SERVER: Mutex<()> = Mutex::new(());

/// The client of a connected test, and the lock that keeps the connected
/// tests from running together (they flush the same database); `None`
/// without `REDIS_SERVER_HOST`.
pub fn client() -> Option<(MutexGuard<'static, ()>, Client)> {
    let host = env::var("REDIS_SERVER_HOST").ok()?;
    let port = env::var("REDIS_SERVER_PORT").unwrap_or_else(|_| "6379".to_owned());
    let database = env::var("REDIS_SERVER_DBNUM").unwrap_or_else(|_| "15".to_owned());
    SERVER.clear_poison();
    let guard = SERVER.lock().expect("the lock is not poisoned");
    let parameters = assoc(&[
        ("host", Value::from(host)),
        ("port", Value::from(port)),
        ("database", Value::from(database)),
    ]);
    let client = Client::new(&Value::Array(parameters), &Value::Null).expect("valid parameters");
    client.connect().expect("the Redis server answers");
    reply(client.call("FLUSHDB", Vec::new()));
    Some((guard, client))
}
