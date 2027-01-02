//! Port of Predis\Connection\Parameters: the parameters of one connection
//! (`scheme`, `host`, `port`, `path`, `database`, `password`, ...), from an
//! array or a URI.
//!
//! Upstream: predis/predis src/Connection/Parameters.php src/Connection/ParametersInterface.php

use std::fmt;

use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Value, net, url, vars};

use crate::exception::{Exception, ExceptionClass};
use crate::retry::{NoBackoff, Retry};

/// `Parameters::$defaults`.
fn defaults() -> PhpArray {
    let mut defaults = PhpArray::new();
    defaults.insert("scheme", Value::from("tcp"));
    defaults.insert("host", Value::from("127.0.0.1"));
    defaults.insert("port", Value::Int(6379));
    defaults.insert("protocol", Value::Int(2));
    // Without the parameter, a failed operation is not done again.
    defaults.insert("retry", Value::new_object(Retry::new(NoBackoff, 0)));
    defaults
}

/// `$a + $b`: the entries of `b` whose keys `a` does not have, after `a`'s.
pub(crate) fn union(a: &PhpArray, b: &PhpArray) -> PhpArray {
    let mut out = a.clone();
    for (k, v) in b.iter() {
        if out.get(k).is_none() {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

/// `Predis\Connection\Parameters`.
#[derive(Debug, Clone, PartialEq)]
pub struct Parameters {
    parameters: PhpArray,
    is_retry_disabled: bool,
}

impl Default for Parameters {
    fn default() -> Self {
        Self::new(&PhpArray::new())
    }
}

impl Parameters {
    /// `new Parameters($parameters)`: the defaults fill the missing
    /// entries, then `null` and `''` values are dropped.
    pub fn new(parameters: &PhpArray) -> Self {
        let mut filtered = PhpArray::new();
        for (k, v) in union(parameters, &defaults()).iter() {
            if !is_null_or_empty(v) {
                filtered.insert(k.clone(), v.clone());
            }
        }
        Self {
            parameters: filtered,
            is_retry_disabled: !parameters.contains_key(&Key::from("retry")),
        }
    }

    /// `Parameters::create($parameters)`: from a URI or an array.
    ///
    /// # Errors
    ///
    /// The `InvalidArgumentException` of [`Self::parse`].
    pub fn create(parameters: &Value) -> Result<Self, Exception> {
        match parameters {
            Value::String(uri) => Ok(Self::new(&Self::parse(uri.as_bytes())?)),
            Value::Array(array) => Ok(Self::new(array)),
            _ => Ok(Self::new(&PhpArray::new())),
        }
    }

    /// `Parameters::parse($uri)`: the parameters of a URI, with the query
    /// string's entries; for `redis` URIs, `user` and `pass` become
    /// `username` and `password` and a `/<n>` path the `database`.
    ///
    /// # Errors
    ///
    /// `InvalidArgumentException("Invalid parameters URI: $uri")` when
    /// `parse_url()` refuses it, with `***` for the credentials.
    pub fn parse(uri: &[u8]) -> Result<PhpArray, Exception> {
        let uri = if starts_with_ignore_case(uri, b"unix://") {
            replace_ignore_case(uri, b"unix://", b"unix:")
        } else {
            uri.to_vec()
        };
        let invalid = || {
            Exception::new(
                ExceptionClass::InvalidArgument,
                format!(
                    "Invalid parameters URI: {}",
                    String::from_utf8_lossy(&without_credentials(&uri))
                ),
            )
        };
        let mut parsed = url::parse_url(&uri).ok_or_else(invalid)?.to_array();
        if parsed.is_empty() {
            return Err(invalid());
        }

        if let Some(Value::String(host)) = parsed.get(&Key::from("host"))
            && host.as_bytes().contains(&b'[')
            && host.as_bytes().contains(&b']')
        {
            let host = host.as_bytes();
            let inner = host
                .get(1..host.len().saturating_sub(1))
                .unwrap_or_default();
            parsed.insert("host", Value::String(PhpString::from(inner.to_vec())));
        }

        // The credentials of the URI are before those of the query string,
        // and have percent signs.
        let is_redis = starts_with_ignore_case(&uri, b"redis");
        let mut user_info = PhpArray::new();
        for name in ["user", "pass"] {
            if is_redis && let Some(value) = parsed.remove(&Key::from(name)) {
                user_info.insert(name, value);
            }
        }

        if let Some(query) = parsed.remove(&Key::from("query")) {
            let query = vars::parse_str(query.to_php_string().unwrap_or_default().as_bytes());
            parsed = array_merge(&parsed, &query);
        }

        if is_redis {
            for (name, parameter) in [("user", "username"), ("pass", "password")] {
                let of_query = parsed.remove(&Key::from(name));
                match (user_info.get(&Key::from(name)), of_query) {
                    (Some(Value::String(value)), _) if !value.is_empty() => {
                        let value = url::rawurldecode(value.as_bytes());
                        parsed.insert(parameter, Value::String(PhpString::from(value)));
                    }
                    (_, Some(Value::String(value))) if !value.is_empty() => {
                        parsed.insert(parameter, Value::String(value));
                    }
                    _ => {}
                }
            }
            if let Some(Value::String(path)) = parsed.get(&Key::from("path")).cloned()
                && let Some((database, rest)) = database_path(path.as_bytes())
            {
                parsed.insert("database", Value::String(PhpString::from(database)));
                match rest {
                    Some(rest) => parsed.insert("path", Value::String(PhpString::from(rest))),
                    None => {
                        parsed.remove(&Key::from("path"));
                    }
                }
            }
        }
        Ok(parsed)
    }

    /// `toArray()`.
    pub const fn to_array(&self) -> &PhpArray {
        &self.parameters
    }

    /// `$parameters->$name`: `None` when not set.
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.parameters
            .get(&Key::from(name))
            .filter(|v| !matches!(v, Value::Null))
    }

    /// `$parameters->$name` as a string (`(string)` cast).
    pub fn string(&self, name: &str) -> Option<String> {
        self.get(name).map(string_of)
    }

    /// `$parameters->retry`.
    pub fn retry(&self) -> Option<&Retry> {
        self.get("retry")?.as_object()?.downcast_ref()
    }

    /// `$parameters->retry`, to call a method of it.
    pub(crate) fn required_retry(&self) -> Result<&Retry, Exception> {
        self.retry().ok_or_else(|| {
            let value = self
                .get("retry")
                .map_or_else(|| "null".to_owned(), Value::value_name);
            let message = format!("Call to a member function callWithRetry() on {value}");
            Exception::new(ExceptionClass::Error, message)
        })
    }

    /// `isDisabledRetry()`: whether the parameter `retry` was not given.
    pub const fn is_retry_disabled(&self) -> bool {
        self.is_retry_disabled
    }

    /// `$parameters->protocol === 2`.
    pub(crate) fn is_resp2(&self) -> bool {
        self.get("protocol") == Some(&Value::Int(2))
    }

    /// `$parameters->$name = $value`.
    pub fn set(&mut self, name: &str, value: Value) {
        self.parameters.insert(name, value);
    }
}

impl fmt::Display for Parameters {
    /// `__toString()`: `unix:<path>`, `<scheme>://[<ipv6>]:<port>` or
    /// `<scheme>://<host>:<port>`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let scheme = self.string("scheme").unwrap_or_default();
        if scheme == "unix" {
            return write!(f, "{scheme}:{}", self.string("path").unwrap_or_default());
        }
        let host = self.string("host").unwrap_or_default();
        let port = self.string("port").unwrap_or_default();
        if net::validate_ip(host.as_bytes(), false, true) {
            return write!(f, "{scheme}://[{host}]:{port}");
        }
        write!(f, "{scheme}://{host}:{port}")
    }
}

/// `(string) $value`.
pub(crate) fn string_of(value: &Value) -> String {
    value
        .to_php_string()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// The URI with `***` for all before the last `@`, after the scheme.
fn without_credentials(uri: &[u8]) -> Vec<u8> {
    let Some(at) = uri.iter().rposition(|&c| c == b'@') else {
        return uri.to_vec();
    };
    let (before, host) = uri.split_at(at);
    let scheme = before.windows(3).position(|part| part == b"://");
    let scheme = scheme
        .and_then(|end| before.get(..end + 3))
        .filter(|scheme| {
            let name = scheme.strip_suffix(b"://").unwrap_or_default();
            name.first().is_some_and(u8::is_ascii_alphabetic)
                && name
                    .iter()
                    .all(|c| c.is_ascii_alphanumeric() || b"+.-".contains(c))
        });
    [scheme.unwrap_or_default(), b"***", host].concat()
}

fn is_null_or_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(s) => s.is_empty(),
        _ => false,
    }
}

fn starts_with_ignore_case(s: &[u8], prefix: &[u8]) -> bool {
    s.len() >= prefix.len() && s[..prefix.len()].eq_ignore_ascii_case(prefix)
}

/// `str_ireplace($search, $replace, $s)`.
fn replace_ignore_case(s: &[u8], search: &[u8], replace: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if starts_with_ignore_case(&s[i..], search) {
            out.extend_from_slice(replace);
            i += search.len();
        } else {
            out.push(s[i]);
            i += 1;
        }
    }
    out
}

/// `array_merge($a, $b)`: string keys of `b` replace `a`'s, integer keys
/// are renumbered.
fn array_merge(a: &PhpArray, b: &PhpArray) -> PhpArray {
    let mut out = PhpArray::new();
    for (k, v) in a.iter().chain(b.iter()) {
        match k {
            Key::Int(_) => {
                let _ = out.push(v.clone());
            }
            Key::Str(_) => {
                out.insert(k.clone(), v.clone());
            }
        }
    }
    out
}

/// `preg_match('/^\/(\d+)(\/.*)?/', $path, $m)`: the digits and the rest
/// when it starts with `/`.
fn database_path(path: &[u8]) -> Option<(Vec<u8>, Option<Vec<u8>>)> {
    let rest = path.strip_prefix(b"/")?;
    let digits = rest.iter().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 {
        return None;
    }
    let after = &rest[digits..];
    let tail = after.starts_with(b"/").then(|| after.to_vec());
    Some((rest[..digits].to_vec(), tail))
}
