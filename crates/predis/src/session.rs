//! Port of Predis\Session\Handler: the data of sessions in Redis.
//!
//! PHP calls the handler itself after `session_set_save_handler()`; here the
//! application calls it, so there is no `register()`. The return value of a
//! method is an error where PHP throws.
//!
//! Upstream: predis/predis src/Session/Handler.php

use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Value, ops};

use crate::client::ClientInterface;
use crate::exception::Exception;
use crate::response::Response;

/// PHP's default of the setting `session.gc_maxlifetime`, in seconds.
const GC_MAXLIFETIME: i64 = 1440;

/// `Predis\Session\Handler`.
#[derive(Debug, Clone)]
pub struct Handler<C> {
    client: C,
    ttl: i64,
}

#[expect(clippy::unused_self, reason = "the methods of the PHP interface")]
impl<C: ClientInterface> Handler<C> {
    /// `new Handler($client, $options)`: the option `gc_maxlifetime` is how
    /// many seconds a session lives after it was written, 1440 without it.
    pub fn new(client: C, options: &PhpArray) -> Self {
        let ttl = options.get(&Key::from("gc_maxlifetime"));
        let ttl = ttl.filter(|ttl| !ttl.is_null());
        Self {
            client,
            ttl: ttl.map_or(GC_MAXLIFETIME, ops::to_int),
        }
    }

    /// `open($save_path, $session_id)`: does nothing.
    pub const fn open(&self, _save_path: &str, _session_id: &str) -> bool {
        true
    }

    /// `close()`: does nothing.
    pub const fn close(&self) -> bool {
        true
    }

    /// `gc($maxlifetime)`: does nothing, because Redis removes the sessions.
    pub const fn gc(&self, _maxlifetime: i64) -> bool {
        true
    }

    /// `read($session_id)`: the data, empty when there is none. As in PHP,
    /// the data `"0"` reads as empty.
    ///
    /// # Errors
    ///
    /// What the client throws.
    pub fn read(&self, session_id: &str) -> Result<PhpString, Exception> {
        let data = self.client.call("get", vec![Value::from(session_id)])?;
        Ok(match data {
            Response::Value(Value::String(data)) if data.as_bytes() != b"0" => data,
            _ => PhpString::default(),
        })
    }

    /// `write($session_id, $session_data)`.
    ///
    /// # Errors
    ///
    /// What the client throws.
    pub fn write(
        &self,
        session_id: &str,
        session_data: impl Into<PhpString>,
    ) -> Result<bool, Exception> {
        let data = Value::String(session_data.into());
        let arguments = vec![Value::from(session_id), Value::Int(self.ttl), data];
        self.client.call("setex", arguments)?;
        Ok(true)
    }

    /// `destroy($session_id)`.
    ///
    /// # Errors
    ///
    /// What the client throws.
    pub fn destroy(&self, session_id: &str) -> Result<bool, Exception> {
        self.client.call("del", vec![Value::from(session_id)])?;
        Ok(true)
    }

    /// `getClient()`.
    pub const fn client(&self) -> &C {
        &self.client
    }

    /// `getMaxLifeTime()`.
    pub const fn max_life_time(&self) -> i64 {
        self.ttl
    }
}
