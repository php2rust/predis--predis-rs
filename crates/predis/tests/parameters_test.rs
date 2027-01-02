//! Port of tests/Predis/Connection/ParametersTest.php.
//!
//! Upstream: predis/predis tests/Predis/Connection/ParametersTest.php

use std::fmt::Write as _;

use php2rs_compatibility_tools::value::{Key, Value};
use php2rs_predis_predis::{ExceptionClass, Parameters};
use rstest::rstest;

use crate::support::{assert_same, assert_throws, assoc, list, vals};

/// `getDefaultParametersArray()`.
fn defaults() -> [(&'static str, Value); 3] {
    [
        ("scheme", Value::from("tcp")),
        ("host", Value::from("127.0.0.1")),
        ("port", Value::from(6379_i64)),
    ]
}

/// `getParametersString($parameters)`: the URI of the default scheme,
/// host and port with the other parameters in the query string.
fn parameters_string(port: i64, rest: &[(&str, &str)]) -> String {
    let mut uri = format!("tcp://127.0.0.1:{port}/?");
    for (k, v) in rest {
        write!(uri, "{k}={v}&").unwrap();
    }
    uri
}

/// `sharedTestsWithArrayParameters($parameters)`.
fn shared_tests_with_array_parameters(parameters: &Parameters) {
    assert_same(&Value::from("tcp"), parameters.get("scheme").unwrap());
    assert!(parameters.get("port").is_some());
    assert_same(&Value::from(7000_i64), parameters.get("port").unwrap());
    assert_same(&Value::from("foobar"), parameters.get("custom").unwrap());
    assert!(parameters.get("setnull").is_none());
    assert!(parameters.get("setemptystring").is_none());
    assert!(parameters.get("notset").is_none());
}

fn array_parameters() -> Parameters {
    Parameters::new(&assoc(&[
        ("port", Value::from(7000_i64)),
        ("custom", Value::from("foobar")),
        ("setnull", Value::Null),
        ("setemptystring", Value::from("")),
    ]))
}

#[track_caller]
fn assert_parse(expected: &[(&str, Value)], uri: &str) {
    let parsed = Parameters::parse(uri.as_bytes()).unwrap();
    assert_same(&Value::Array(assoc(expected)), &Value::Array(parsed));
}

#[test]
fn testDefaultValues() {
    let parameters = Parameters::default();
    for (name, value) in defaults() {
        assert_same(&value, parameters.get(name).unwrap());
    }
}

#[test]
fn testIsSet() {
    let parameters = Parameters::default();
    assert!(parameters.get("scheme").is_some());
    assert!(parameters.get("notset").is_none());
}

#[test]
fn testConstructWithArrayParameters() {
    shared_tests_with_array_parameters(&array_parameters());
}

#[test]
fn testCreateWithArrayParameters() {
    let parameters = Parameters::create(&Value::Array(assoc(&[
        ("port", Value::from(7000_i64)),
        ("custom", Value::from("foobar")),
        ("setnull", Value::Null),
        ("setemptystring", Value::from("")),
    ])))
    .unwrap();
    shared_tests_with_array_parameters(&parameters);
}

#[test]
fn testCreateWithUriString() {
    let uri = parameters_string(
        7000,
        &[
            ("database", "5"),
            ("custom", "foobar"),
            ("setnull", ""),
            ("setemptystring", ""),
        ],
    );
    let parameters = Parameters::create(&Value::from(uri.as_str())).unwrap();
    shared_tests_with_array_parameters(&parameters);
    // assertEquals(5, $parameters->database)
    assert_eq!("5", parameters.string("database").unwrap());
}

#[test]
fn testToArray() {
    let parameters = Parameters::new(&assoc(&[
        ("port", Value::from(7000_i64)),
        ("custom", Value::from("foobar")),
    ]));
    // getParametersArray($additional): the defaults with the additional
    // parameters merged in; assertEquals ignores the order.
    let expected = assoc(&[
        ("scheme", Value::from("tcp")),
        ("host", Value::from("127.0.0.1")),
        ("port", Value::from(7000_i64)),
        ("protocol", Value::from(2_i64)),
        ("custom", Value::from("foobar")),
    ]);
    assert_eq!(expected.len() + 1, parameters.to_array().len());
    let retry = parameters
        .to_array()
        .get(&Key::from("retry"))
        .unwrap()
        .clone();
    assert_eq!("Predis\\Retry\\Retry", retry.as_object().unwrap().class());
    for (key, value) in expected.iter() {
        assert_same(value, parameters.to_array().get(key).unwrap());
    }
}

#[test]
fn testParsingURI() {
    assert_parse(
        &[
            ("scheme", Value::from("tcp")),
            ("host", Value::from("10.10.10.10")),
            ("port", Value::from(6400_i64)),
            ("timeout", Value::from("0.5")),
            ("persistent", Value::from("1")),
            ("database", Value::from("5")),
            ("password", Value::from("secret")),
        ],
        "tcp://10.10.10.10:6400?timeout=0.5&persistent=1&database=5&password=secret",
    );
}

#[test]
fn testParsingURIWithRedisScheme() {
    assert_parse(
        &[
            ("scheme", Value::from("redis")),
            ("host", Value::from("10.10.10.10")),
            ("port", Value::from(6400_i64)),
            ("timeout", Value::from("0.5")),
            ("persistent", Value::from("1")),
            ("username", Value::from("predis")),
            ("password", Value::from("secret")),
            ("database", Value::from("5")),
        ],
        "redis://predis:secret@10.10.10.10:6400/5?timeout=0.5&persistent=1",
    );
}

#[test]
fn testRedisSchemeOverridesUsernameAndPasswordInQueryString() {
    let parameters =
        Parameters::parse(b"redis://predis:secret@10.10.10.10/5?username=ignored&password=ignored")
            .unwrap();
    assert_same(
        &Value::from("predis"),
        parameters.get(&Key::from("username")).unwrap(),
    );
    assert_same(
        &Value::from("secret"),
        parameters.get(&Key::from("password")).unwrap(),
    );
}

#[test]
fn testRedisSchemeDoesNotOverridesUsernameAndPasswordInQueryStringOnEmptyAuthFragment() {
    let parameters =
        Parameters::parse(b"redis://:@10.10.10.10/5?username=predis&password=secret").unwrap();
    assert_same(
        &Value::from("predis"),
        parameters.get(&Key::from("username")).unwrap(),
    );
    assert_same(
        &Value::from("secret"),
        parameters.get(&Key::from("password")).unwrap(),
    );
}

#[test]
fn testRedisSchemeOverridesDatabaseInQueryString() {
    let parameters = Parameters::parse(b"redis://10.10.10.10/5?database=10").unwrap();
    assert_same(
        &Value::from("5"),
        parameters.get(&Key::from("database")).unwrap(),
    );
}

#[test]
fn testParsingURIWithRedisSchemeMustPreserveRemainderOfPath() {
    assert_parse(
        &[
            ("scheme", Value::from("redis")),
            ("host", Value::from("10.10.10.10")),
            ("path", Value::from("/rest/of/path")),
            ("database", Value::from("5")),
        ],
        "redis://10.10.10.10/5/rest/of/path",
    );
}

#[test]
fn testParsingURIWithUnixDomainSocket() {
    assert_parse(
        &[
            ("scheme", Value::from("unix")),
            ("path", Value::from("/tmp/redis.sock")),
            ("timeout", Value::from("0.5")),
            ("persistent", Value::from("1")),
        ],
        "unix:///tmp/redis.sock?timeout=0.5&persistent=1",
    );
}

#[test]
fn testParsingURIWithUnixDomainSocketOldWay() {
    assert_parse(
        &[
            ("scheme", Value::from("unix")),
            ("path", Value::from("/tmp/redis.sock")),
            ("timeout", Value::from("0.5")),
            ("persistent", Value::from("1")),
        ],
        "unix:/tmp/redis.sock?timeout=0.5&persistent=1",
    );
}

#[test]
fn testParsingURIWithIncompletePairInQueryString() {
    assert_parse(
        &[
            ("scheme", Value::from("tcp")),
            ("host", Value::from("10.10.10.10")),
            ("persistent", Value::from("1")),
            ("foo", Value::from("")),
            ("bar", Value::from("")),
        ],
        "tcp://10.10.10.10?persistent=1&foo=&bar",
    );
}

#[test]
fn testParsingURIWithMoreThanOneEqualSignInQueryStringPairValue() {
    assert_parse(
        &[
            ("scheme", Value::from("tcp")),
            ("host", Value::from("10.10.10.10")),
            ("foobar", Value::from("a=b=c")),
            ("persistent", Value::from("1")),
        ],
        "tcp://10.10.10.10?foobar=a=b=c&persistent=1",
    );
}

#[test]
fn testParsingURIWhenQueryStringHasBracketsInFieldnames() {
    assert_parse(
        &[
            ("scheme", Value::from("tcp")),
            ("host", Value::from("10.10.10.10")),
            ("persistent", Value::from("1")),
            ("metavars", list(vals!["foo", "hoge"])),
        ],
        "tcp://10.10.10.10?persistent=1&metavars[]=foo&metavars[]=hoge",
    );
}

#[test]
fn testParsingURIWithEmbeddedIPV6AddressShouldStripBracketsFromHost() {
    assert_parse(
        &[
            ("scheme", Value::from("tcp")),
            ("host", Value::from("::1")),
            ("port", Value::from(7000_i64)),
        ],
        "tcp://[::1]:7000",
    );
    assert_parse(
        &[
            ("scheme", Value::from("tcp")),
            ("host", Value::from("2001:db8:0:f101::1")),
            ("port", Value::from(7000_i64)),
        ],
        "tcp://[2001:db8:0:f101::1]:7000",
    );
}

#[test]
fn testParsingURIThrowOnInvalidURI() {
    assert_throws(
        Parameters::parse(b"tcp://invalid:uri"),
        ExceptionClass::InvalidArgument,
        "Invalid parameters URI: tcp://invalid:uri",
    );
}

#[test]
fn testToStringWithDefaultParameters() {
    assert_eq!("tcp://127.0.0.1:6379", Parameters::default().to_string());
}

#[test]
fn testToStringWithUnixScheme() {
    let uri = "unix:/path/to/redis.sock";
    let parameters = Parameters::create(&Value::from(format!("{uri}?foo=bar"))).unwrap();
    assert_eq!(uri, parameters.to_string());
}

#[test]
fn testToStringWithIPv4() {
    let uri = "tcp://127.0.0.1:6379";
    let parameters = Parameters::create(&Value::from(format!("{uri}?foo=bar"))).unwrap();
    assert_eq!(uri, parameters.to_string());
}

#[test]
fn testToStringWithIPv6() {
    let uri = "tcp://[::1]:6379";
    let parameters = Parameters::create(&Value::from(format!("{uri}?foo=bar"))).unwrap();
    assert_eq!(uri, parameters.to_string());
}

#[test]
fn testSettingRelayOptions() {
    assert_parse(
        &[
            ("scheme", Value::from("tcp")),
            ("host", Value::from("10.10.10.10")),
            ("serializer", Value::from("igbinary")),
            ("compression", Value::from("lz4")),
        ],
        "tcp://10.10.10.10?serializer=igbinary&compression=lz4",
    );
}

#[test]
fn testSetParameters() {
    let mut parameters = Parameters::default();
    parameters.set("property", Value::from("value"));
    assert_same(&Value::from("value"), parameters.get("property").unwrap());
}

#[test]
fn testParsingURIThrowOnInvalidURIWithoutCredentialsInMessage() {
    assert_throws(
        Parameters::parse(b"rediss://predis:s3cr/t@10.10.10.10:99999"),
        ExceptionClass::InvalidArgument,
        "Invalid parameters URI: rediss://***@10.10.10.10:99999",
    );
}

/// `username`, `password`, `user` and `pass` of a URI, as JSON.
#[rstest]
#[case::testRedisSchemeDecodesPercentEncodedUsernameAndPassword(
    "redis://us%40er:p%40ss%3Aw%2Ford%25@10.10.10.10/5",
    Some(["us@er", "p@ss:w/ord%"])
)]
#[case::testRedisSchemeDoesNotDecodeUserAndPassInQueryStringTwice(
    "redis://10.10.10.10/5?user=us%2540er&pass=p%2540ss",
    Some(["us%40er", "p%40ss"])
)]
#[case::testRedisSchemeIgnoresArrayUserAndPassInQueryString(
    "redis://10.10.10.10/5?user[]=predis&pass[]=secret",
    None
)]
#[case::ignores_arrays_next_to_the_user_info(
    "redis://predis:secret@10.10.10.10/5?user[]=ignored&pass[]=ignored",
    Some(["predis", "secret"])
)]
#[case::testRedisSchemeUserInfoTakesPrecedenceOverUserAndPassInQueryString(
    "redis://predis:secret@10.10.10.10/5?user=ignored&pass=ignored",
    Some(["predis", "secret"])
)]
fn reads_the_credentials(#[case] uri: &str, #[case] expected: Option<[&str; 2]>) {
    let parameters = Parameters::parse(uri.as_bytes()).unwrap();
    let get = |name: &str| parameters.get(&Key::from(name)).cloned();
    let credentials = expected.map(|credentials| credentials.map(Value::from));
    let [username, password] =
        credentials.map_or([None, None], |credentials| credentials.map(Some));
    assert_eq!(
        [username, password, None, None],
        ["username", "password", "user", "pass"].map(get)
    );
}
