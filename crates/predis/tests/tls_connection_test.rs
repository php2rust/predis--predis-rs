//! TLS with a Redis server: `REDIS_TLS_SERVER` is its `host:port`, and
//! `REDIS_TLS_CA` the file of the authority that signed its certificate.
//! Both are made for the run, as `connection_errors_test` makes those of its
//! own servers.
//!
//! Upstream: none

use php2rs_compatibility_tools::value::{PhpArray, Value, error_handler};
use php2rs_predis_predis::{Client, ExceptionClass};
use rstest::rstest;

use crate::support::{address, assert_same, assert_throws, assoc, reply, vals};

/// A client with these TLS options; `None` without the server.
fn client(scheme: &str, ssl: impl Fn(&str) -> PhpArray) -> Option<Client> {
    let address = address("REDIS_TLS_SERVER")?;
    let authority = self::address("REDIS_TLS_CA")?;
    let (host, port) = address.rsplit_once(':').expect("host:port");
    let parameters = assoc(&[
        ("scheme", scheme.into()),
        ("host", host.into()),
        ("port", port.into()),
        ("ssl", ssl(&authority).into()),
    ]);
    Some(Client::new(&parameters.into(), &Value::Null).unwrap())
}

#[rstest]
fn talks_to_redis_over_tls(#[values("tls", "rediss")] scheme: &str) {
    let trusted = |authority: &str| assoc(&[("cafile", authority.into())]);
    let Some(client) = client(scheme, trusted) else {
        return;
    };
    let (connected, warnings) = error_handler::collect(|| client.connect());
    assert!(connected.is_ok(), "{connected:?} {warnings:?}");
    let key = format!("predis:{scheme}");
    let long = "x".repeat(100_000);
    reply(client.call("SET", vals![key.as_str(), long.as_str()]));
    let value = reply(client.call("GET", vals![key.as_str()]));
    assert_same(&long.into(), &value);
    assert_same(&1_i64.into(), &reply(client.call("DEL", vals![key])));
}

#[test]
fn refuses_an_unknown_authority() {
    let Some(client) = client("tls", |_| PhpArray::new()) else {
        return;
    };
    let message = "Error while switching to encrypted communication";
    assert_throws(client.connect(), ExceptionClass::Connection, message);
}
