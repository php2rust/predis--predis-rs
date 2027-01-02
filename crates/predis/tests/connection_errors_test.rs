//! Replays what PHP recorded of a server that does not answer, or not as
//! Redis does, and of TLS (`oracle/recorders/connection_errors.php`), and
//! the limits of a reply, which PHP does not have.
//!
//! Upstream: none

use std::time::{Duration, Instant};

use php2rs_compatibility_tools::hash::{Output, hash};
use php2rs_compatibility_tools::value::{PhpArray, Value, error_handler};
use php2rs_predis_predis::command::Command;
use php2rs_predis_predis::connection::{
    CompositeStreamConnection, Connection as _, Factory, FactoryInterface as _, StreamConnection,
};
use php2rs_predis_predis::protocol::{MAX_BULK, MAX_DEPTH};
use php2rs_predis_predis::{Exception, ExceptionClass, Parameters, Response, SharedNode};
use rcgen::{
    BasicConstraints, CertificateParams, DistinguishedName, ExtendedKeyUsagePurpose, IsCa,
    KeyUsagePurpose, date_time_ymd,
};
use rstest::rstest;

use crate::mock_connection::json;
use crate::recording::{array, member, recording, text};
use crate::support::{assert_throws, assoc};
use crate::test_server::{Certificate, Directory, NAME, Silent, TestServer, Then};

fn ping() -> Command {
    Command::raw("PING", Vec::new())
}

/// The value with each of `words` in its strings replaced.
fn replaced(value: &Value, words: &[(String, String)]) -> Value {
    match value {
        Value::String(text) => {
            let mut text = text.to_string_lossy().into_owned();
            for (word, replacement) in words {
                text = text.replace(word, replacement);
            }
            text.into()
        }
        Value::Array(array) => {
            let entries = array.iter();
            let entries = entries.map(|(key, value)| (key.clone(), replaced(value, words)));
            Value::Array(entries.collect())
        }
        value => value.clone(),
    }
}

/// What PHP recorded: the reply or the exception, whether there is a
/// connection after it, and the warnings.
fn outcome(
    connection: Result<SharedNode, Exception>,
    warnings: Vec<Value>,
    reply: Result<Response, Exception>,
) -> PhpArray {
    let is_connected = connection.is_ok_and(|connection| connection.is_connected());
    let outcome: (&str, Value) = match reply {
        Ok(Response::Error(error)) => ("returns", error.message().into()),
        Ok(reply) => ("returns", reply.to_value()),
        Err(e) => (
            "throws",
            Value::Array(assoc(&[
                ("class", e.class.name().into()),
                ("message", e.message.into()),
                ("code", i64::from(e.code).into()),
            ])),
        ),
    };
    assoc(&[
        outcome,
        ("is_connected", is_connected.into()),
        ("warnings", Value::Array(PhpArray::list(warnings))),
    ])
}

/// The certificates of the recording, and its words for them.
struct Certificates {
    certificate: Certificate,
    common: Certificate,
    /// The certificate that the last of a chain of authorities signed.
    leaf: Certificate,
    /// The other certificates, whose files the words name.
    _others: Vec<Certificate>,
    _directories: Vec<Directory>,
    words: Vec<(String, String)>,
}

impl Certificates {
    fn new() -> Self {
        let certificate = Certificate::new("certificate", &[NAME], IsCa::ExplicitNoCa);
        let common = Certificate::new("common", &[], IsCa::ExplicitNoCa);
        let encrypted = certificate.encrypted("secret");
        let authorities = (0..3).map(|_| authority(|_| ())).collect();
        let (leaf, authorities) = Certificate::signed("depth", authorities);
        let files = [
            ("certificate", &certificate),
            ("common", &common),
            ("encrypted", &encrypted),
            ("root", &authorities[0]),
            ("leaf", &leaf),
        ];
        let files = files.map(|(name, file)| (format!("{{{name}}}"), file.path().to_owned()));
        let mut words = files.to_vec();
        let mut others = authorities;
        others.push(encrypted);
        // The names have the hash of the subject `CN=redis.test`
        let directories = [
            ("directory", Some("33580a1e.0")),
            ("second", Some("33580a1e.1")),
            ("unhashed", Some("authority.pem")),
            ("empty", None),
        ];
        let mut made = Vec::new();
        for (name, file) in directories {
            let directory = certificate.directory(name, file);
            words.push((format!("{{{name}}}"), directory.path().to_owned()));
            made.push(directory);
        }
        for algorithm in ["md5", "sha1", "sha256"] {
            let digest = hash(algorithm.as_bytes(), certificate.der(), Output::Hex).unwrap();
            let digest = digest.to_string_lossy().into_owned();
            words.push((format!("{{{algorithm}}}"), digest));
        }
        Self {
            certificate,
            common,
            leaf,
            _others: others,
            _directories: made,
            words,
        }
    }

    fn serve(&self, server: &PhpArray) -> TestServer {
        let is_on = |name| member(server, name).is_some_and(Value::is_truthy);
        let then = if is_on("holds") {
            Then::Waits
        } else {
            Then::Closes
        };
        let certificate = match &*text(server, "certificate") {
            "{common}" => &self.common,
            "{leaf}" => &self.leaf,
            _ => &self.certificate,
        };
        let tls = is_on("tls").then_some(certificate);
        TestServer::new(text(server, "reply"), then, tls)
    }
}

fn replay(case: &PhpArray, certificates: &Certificates) -> Result<(), String> {
    let mut words = certificates.words.clone();
    let parameters = replaced(member(case, "parameters").unwrap(), &words);
    let mut parameters = array(&parameters).clone();
    let server = member(case, "server").and_then(Value::as_array);
    let server = server.map(|server| certificates.serve(server));
    if let Some(server) = &server {
        parameters.insert("host", "127.0.0.1".into());
        parameters.insert("port", i64::from(server.port).into());
        words.push((":{port}".to_owned(), format!(":{}", server.port)));
    }
    let ((connection, reply), warnings) = error_handler::collect(|| {
        let connection = StreamConnection::new(Parameters::new(&parameters));
        let connection = connection.map(|connection| connection as SharedNode);
        let reply = connection.as_ref().map_err(Clone::clone);
        let reply = reply.and_then(|connection| connection.execute(&ping()));
        (connection, reply)
    });
    let warnings = warnings.into_iter().map(|warning| warning.message.into());
    let actual = outcome(connection, warnings.collect(), reply);
    // The client is gone.
    drop(server.map(TestServer::received));
    for (name, value) in &actual {
        let name = String::from_utf8_lossy(&name.bytes()).into_owned();
        let expected = member(case, &name).map(|expected| replaced(expected, &words));
        if !expected.is_some_and(|expected| expected.identical(value)) {
            let (php, rust) = (json(case), json(&actual));
            return Err(format!("{name}\n    PHP:  {php}\n    Rust: {rust}"));
        }
    }
    Ok(())
}

#[test]
fn replays_what_php_does_on_errors() {
    let certificates = Certificates::new();
    let cases = recording("connection_errors");
    let failures: Vec<String> = cases
        .iter()
        .filter_map(|case| {
            let failure = replay(case, &certificates).err()?;
            Some(format!("{}: {failure}", text(case, "name")))
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(63, cases.len());
}

/// The answers to what the factory sends first: `HELLO` and two times
/// `CLIENT SETINFO`; and the one to `PING`.
const ANSWERS: &str = "+OK\r\n+OK\r\n+OK\r\n+PONG\r\n";

fn tls(server: &TestServer, ssl: &[(&str, Value)]) -> SharedNode {
    let parameters = assoc(&[
        ("scheme", "tls".into()),
        ("port", i64::from(server.port).into()),
        ("ssl", Value::Array(assoc(ssl))),
    ]);
    Factory::new().create(&Value::Array(parameters)).unwrap()
}

/// The certificate that `openssl req -x509` makes may sign others; OpenSSL
/// takes it for a server's all the same.
#[rstest]
#[case::of_the_file("cafile")]
#[case::signed_by_itself("allow_self_signed")]
fn takes_a_certificate_that_may_sign_others(#[case] option: &str) {
    let is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let certificate = Certificate::new(option, &[NAME], is_ca);
    let server = TestServer::new(ANSWERS, Then::Waits, Some(&certificate));
    let connection = tls(
        &server,
        &[
            ("peer_name", NAME.into()),
            (option, certificate.path().into()),
        ],
    );
    assert_eq!("PONG", pong(&connection));
    drop(connection);
    let received = server.received();
    assert!(received.ends_with("*1\r\n$4\r\nPING\r\n"), "{received}");
}

/// An authority that may sign certificates.
fn authority(change: impl FnOnce(&mut CertificateParams)) -> CertificateParams {
    let mut params = CertificateParams::default();
    params.distinguished_name = DistinguishedName::new();
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    change(&mut params);
    params
}

/// Whether a connection trusts a server whose certificate `authorities` have
/// signed, with the authority `trusted` of them as its `cafile`.
fn is_trusted(name: &str, authorities: Vec<CertificateParams>, trusted: usize) -> bool {
    let (certificate, authorities) = Certificate::signed(name, authorities);
    let server = TestServer::new(ANSWERS, Then::Waits, Some(&certificate));
    let file = authorities[trusted].path().into();
    let connection = tls(&server, &[("peer_name", NAME.into()), ("cafile", file)]);
    let (connected, warnings) = error_handler::collect(|| connection.connect());
    // It is in the message of the exception.
    assert!(warnings.is_empty(), "{warnings:?}");
    let Err(e) = connected else {
        return true;
    };
    assert_eq!(ExceptionClass::StreamInit, e.class);
    assert!(e.message.contains("certificate verify failed"), "{e:?}");
    false
}

/// OpenSSL asks more of an authority than rustls does.
#[rstest]
#[case::valid("valid", authority(|_| ()), true)]
#[case::expired("expired", authority(|ca| ca.not_after = date_time_ymd(2020, 1, 1)), false)]
#[case::not_valid_yet("future", authority(|ca| ca.not_before = date_time_ymd(2090, 1, 1)), false)]
#[case::of_no_authority("no-ca", authority(|ca| ca.is_ca = IsCa::ExplicitNoCa), false)]
#[case::without_constraints("nothing", authority(|ca| ca.is_ca = IsCa::NoCa), false)]
#[case::that_may_not_sign(
    "no-sign",
    authority(|ca| ca.key_usages = vec![KeyUsagePurpose::CrlSign]),
    false
)]
#[case::for_clients(
    "clients",
    authority(|ca| ca.extended_key_usages = vec![ExtendedKeyUsagePurpose::ClientAuth]),
    false
)]
fn checks_the_authority(
    #[case] name: &str,
    #[case] authority: CertificateParams,
    #[case] expected: bool,
) {
    assert_eq!(expected, is_trusted(name, vec![authority], 0));
}

#[rstest]
#[case::without_a_limit("root", BasicConstraints::Unconstrained, 0, true)]
#[case::within_the_limit("limit", BasicConstraints::Constrained(1), 0, true)]
#[case::above_the_limit("above", BasicConstraints::Constrained(0), 0, false)]
#[case::that_is_not_the_root("between", BasicConstraints::Unconstrained, 1, false)]
fn checks_the_chain(
    #[case] name: &str,
    #[case] limit: BasicConstraints,
    #[case] trusted: usize,
    #[case] expected: bool,
) {
    let root = authority(|ca| ca.is_ca = IsCa::Ca(limit));
    let authorities = vec![root, authority(|_| ())];
    assert_eq!(expected, is_trusted(name, authorities, trusted));
}

fn pong(connection: &SharedNode) -> String {
    let Response::Status(status) = connection.execute(&ping()).unwrap() else {
        panic!("not a status");
    };
    status.payload().to_owned()
}

/// What rustls cannot do as OpenSSL does is not left out silently.
#[rstest]
fn refuses_the_options_that_rustls_does_not_have(
    #[values("ciphers", "security_level")] option: &str,
) {
    let server = TestServer::new("", Then::Closes, None);
    let connection = tls(&server, &[(option, "1".into())]);
    assert_throws(
        connection.connect(),
        ExceptionClass::NotSupported,
        &format!("The SSL context option `{option}` is not supported"),
    );
    assert!(!connection.is_connected());
}

/// As recorded with PHP 8.3 against servers that have one version only.
#[rstest]
#[case::min_1_3(&[("min_proto_version", 64)], true)]
#[case::max_1_2(&[("max_proto_version", 32)], true)]
#[case::min_1_2(&[("min_proto_version", 32)], true)]
#[case::min_above_max(&[("min_proto_version", 64), ("max_proto_version", 32)], true)]
#[case::max_1_1(&[("max_proto_version", 16)], false)]
fn limits_the_versions_of_tls(#[case] limits: &[(&str, i64)], #[case] expected: bool) {
    let certificate = Certificate::new(&format!("limits-{limits:?}"), &[NAME], IsCa::NoCa);
    let server = TestServer::new(ANSWERS, Then::Waits, Some(&certificate));
    let mut ssl = vec![
        ("verify_peer", false.into()),
        ("verify_peer_name", false.into()),
    ];
    ssl.extend(
        limits
            .iter()
            .map(|(name, limit)| (*name, Value::Int(*limit))),
    );
    let connection = tls(&server, &ssl);
    if expected {
        assert_eq!("PONG", pong(&connection));
        return;
    }
    assert_throws(
        connection.connect(),
        ExceptionClass::NotSupported,
        "have to allow TLS 1.2 or 1.3",
    );
}

/// PHP reads the first as 0 and asks for the memory of the others.
#[rstest]
#[case::text("$abc\r\n", "Cannot parse 'abc' as a valid length for a bulk response")]
#[case::negative("$-2\r\n", "Value '-2' is not a valid length for a bulk response")]
#[case::huge_bulk(
    "$9223372036854775807\r\n",
    "Value '9223372036854775807' is not a valid length for a bulk response"
)]
#[case::above_every_integer(
    "$99999999999999999999\r\n",
    "Cannot parse '99999999999999999999' as a valid length for a bulk response"
)]
#[case::huge_array(
    "*9223372036854775807\r\n",
    "Value '9223372036854775807' is not a valid length of a multi-bulk response"
)]
#[case::deep(
    &"*1\r\n".repeat(MAX_DEPTH + 1),
    "Arrays are nested too deeply in the response"
)]
fn refuses_a_malformed_reply(
    #[case] reply: &str,
    #[case] message: &str,
    #[values(false, true)] is_composite: bool,
) {
    let server = TestServer::new(reply, Then::Waits, None);
    let connection = connection(&server, is_composite);
    let message = format!("{message} [{}]", server.uri());
    let executed = connection.execute(&ping());
    assert_throws(executed, ExceptionClass::Protocol, &message);
    assert!(!connection.is_connected());
}

fn connection(server: &TestServer, is_composite: bool) -> SharedNode {
    let parameters = Parameters::create(&server.uri().into()).unwrap();
    if is_composite {
        return CompositeStreamConnection::new(parameters, None).unwrap();
    }
    StreamConnection::new(parameters).unwrap()
}

/// A length that the server does not fill takes no memory: this one would
/// be 512 MB for each of the connections.
#[rstest]
fn reads_a_long_reply_as_it_comes(
    #[values(format!("${MAX_BULK}\r\nhalf"), "*4294967295\r\n:1\r\n".to_owned())] reply: String,
    #[values(false, true)] is_composite: bool,
) {
    let server = TestServer::new(reply, Then::Closes, None);
    let connection = connection(&server, is_composite);
    let executed = connection.execute(&ping());
    assert_throws(executed, ExceptionClass::Connection, "Error while reading");
}

#[rstest]
fn reads_arrays_in_one_another(#[values(false, true)] is_composite: bool) {
    let reply = "*1\r\n".repeat(MAX_DEPTH) + ":1\r\n";
    let server = TestServer::new(reply, Then::Waits, None);
    let connection = connection(&server, is_composite);
    let mut value = connection.execute(&ping()).unwrap().to_value();
    for _ in 0..MAX_DEPTH {
        let (_, first) = array(&value).first().unwrap();
        value = first.clone();
    }
    assert!(value.identical(&Value::Int(1)));
}

/// The reply comes in parts, in the middle of a line and of a string.
#[rstest]
fn reads_a_reply_in_parts(#[values(false, true)] is_composite: bool) {
    let long = "x".repeat(20_000);
    let reply = format!("*3\r\n$20000\r\n{long}\r\n$4\r\na\r\nb\r\n-ERR in an array\r\n");
    let server = TestServer::new(reply, Then::Waits, None);
    let reply = connection(&server, is_composite).execute(&ping());
    let Value::Array(replies) = reply.unwrap().into_value() else {
        panic!("not an array");
    };
    let replies: Vec<&Value> = replies.values().collect();
    assert!(replies[0].identical(&long.into()));
    assert!(replies[1].identical(&"a\r\nb".into()));
    let Value::Object(error) = replies[2] else {
        panic!("not an object");
    };
    assert_eq!("Predis\\Response\\Error", error.class());
}

/// `read_write_timeout` is how long a read waits; a connection that has
/// failed opens again.
#[test]
fn connects_again_after_a_timeout() {
    let server = Silent::new();
    let parameters = assoc(&[
        ("port", i64::from(server.port()).into()),
        ("read_write_timeout", 0.3.into()),
    ]);
    let connection = StreamConnection::new(Parameters::new(&parameters)).unwrap();
    for _ in 0..2 {
        let start = Instant::now();
        let executed = connection.execute(&ping());
        let message = "Operation has timed out";
        assert_throws(executed, ExceptionClass::Timeout, message);
        let waited = start.elapsed();
        let expected = Duration::from_millis(290)..Duration::from_secs(5);
        assert!(expected.contains(&waited), "{waited:?}");
        assert!(!connection.is_connected());
        drop(server.accept());
    }
}
