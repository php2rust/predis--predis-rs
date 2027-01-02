//! TLS with a Redis server: `REDIS_TLS_SERVER` is its `host:port`, and
//! `REDIS_TLS_CA` the file of the authority that signed its certificate.
//! Both are made for the run, as `connection_errors_test` makes those of its
//! own servers. `REDIS_TLS_CLUSTER` and `REDIS_TLS_CLUSTER_CA` are the same
//! for a node of a cluster. `REDIS_TLS_CERTIFICATE` and `REDIS_TLS_KEY`, and
//! `REDIS_TLS_CLUSTER_CERTIFICATE` and `REDIS_TLS_CLUSTER_KEY`, are the
//! files of a certificate whose common name is the user `test_user`.
//!
//! Upstream: predis/predis tests/Predis/SSLTest.php

use php2rs_compatibility_tools::value::{PhpArray, Value, error_handler};
use php2rs_predis_predis::{Client, ExceptionClass};
use rstest::rstest;

use crate::support::{address, assert_same, assert_throws, assoc, list, reply, vals};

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
    assert_throws(client.connect(), ExceptionClass::StreamInit, message);
}

/// A server of upstream's tests.
#[derive(Debug, Clone, Copy)]
enum Server {
    Standalone,
    Cluster,
}

impl Server {
    /// The value of the environment variable of this server.
    fn variable(self, name: &str) -> Option<String> {
        let prefix = match self {
            Self::Standalone => "REDIS_TLS",
            Self::Cluster => "REDIS_TLS_CLUSTER",
        };
        address(&format!("{prefix}{name}"))
    }

    /// `new Client(...)` with these options for TLS.
    fn client(self, ssl: Option<PhpArray>) -> Option<Client> {
        let node = match self {
            Self::Standalone => self.variable("_SERVER")?,
            Self::Cluster => self.variable("")?,
        };
        let uri = Value::from(format!("tls://{node}"));
        let ssl = ssl.map(|ssl| ("ssl", ssl.into()));
        let parameters = assoc(ssl.as_slice());
        let mut options = assoc(&[("parameters", parameters.into())]);
        let nodes = match self {
            Self::Standalone => uri,
            Self::Cluster => {
                options.insert("cluster", "redis".into());
                list(vec![uri])
            }
        };
        Some(Client::new(&nodes, &options.into()).unwrap())
    }
}

/// The options that trust the authority of this file, and no other.
fn trusted(authority: &str) -> PhpArray {
    assoc(&[
        ("cafile", authority.into()),
        ("verify_peer", true.into()),
        ("verify_peer_name", false.into()),
    ])
}

#[rstest]
#[case::testExecuteCommandOverSSLConnection(Server::Standalone)]
#[case::testClusterExecuteCommandOverSSLConnection(Server::Cluster)]
fn executes_commands(#[case] server: Server) {
    let Some(authority) = server.variable("_CA") else {
        return;
    };
    let client = server.client(Some(trusted(&authority))).unwrap();
    reply(client.call("set", vals!["foo", "bar"]));
    assert_same(&"bar".into(), &reply(client.call("get", vals!["foo"])));
}

#[rstest]
#[case::testExecuteCommandOverSSLConnectionFailsOnIncorrectCertificate(Server::Standalone, true)]
#[case::testExecuteCommandOverSSLConnectionWithoutSSLConfig(Server::Standalone, false)]
#[case::testClusterExecuteCommandOverSSLConnectionFailsOnIncorrectCertificate(
    Server::Cluster,
    true
)]
#[case::testClusterExecuteCommandOverSSLConnectionWithoutSSLConfig(Server::Cluster, false)]
fn refuses_the_certificate(#[case] server: Server, #[case] has_options: bool) {
    let options = has_options.then(|| trusted("/tmp/invalid.crt"));
    let Some(client) = server.client(options) else {
        return;
    };
    let (answer, _) = error_handler::collect(|| client.call("set", vals!["foo", "bar"]));
    let message = "Error while switching to encrypted communication";
    assert_throws(answer, ExceptionClass::StreamInit, message);
}

#[rstest]
#[case::testAuthWithSSLCertificateWithCNSpecified(Server::Standalone)]
#[case::testClusterAuthWithSSLCertificateWithCNSpecified(Server::Cluster)]
fn the_certificate_names_the_user(#[case] server: Server) {
    let files = ["_CA", "_CERTIFICATE", "_KEY"].map(|name| server.variable(name));
    let [Some(authority), Some(certificate), Some(key)] = files else {
        return;
    };
    let acl = |client: &Client, method: &str, arguments: Vec<Value>| {
        reply(client.container("acl").unwrap().call(method, arguments))
    };
    let admin = server.client(Some(trusted(&authority))).unwrap();
    let rules = vals!["test_user", "on", ">clientpass", "allcommands", "allkeys"];
    acl(&admin, "setUser", rules);
    admin.disconnect();

    let mut options = trusted(&authority);
    options.insert("local_cert", certificate.into());
    options.insert("local_pk", key.into());
    let client = server.client(Some(options)).unwrap();
    let user = acl(&client, "whoami", Vec::new());
    assert_same(&"test_user".into(), &user);
    let deleted = acl(&client, "delUser", vals!["test_user"]);
    assert_same(&1.into(), &deleted);
}
