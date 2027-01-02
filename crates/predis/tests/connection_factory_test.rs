//! Port of tests/Predis/Connection/FactoryTest.php.
//!
//! Upstream: predis/predis tests/Predis/Connection/FactoryTest.php

use std::sync::atomic::{AtomicUsize, Ordering};

use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::connection::{Factory, FactoryInterface, Initializer};
use php2rs_predis_predis::protocol::text::ProtocolProcessor;
use php2rs_predis_predis::{Exception, ExceptionClass, Parameters, SharedNode, VERSION};
use rstest::rstest;

use crate::mock_connection::Shared;
use crate::scripted_connection::ScriptedConnection;
use crate::support::{assert_arguments, assert_same, assert_throws, assoc, vals};

fn parameters(entries: &[(&str, Value)]) -> Parameters {
    Parameters::new(&assoc(entries))
}

/// The mock object of a connection with these parameters.
fn mock(parameters: Parameters) -> Shared<ScriptedConnection> {
    ScriptedConnection::new(parameters, Shared::new(ProtocolProcessor::new()))
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "the type of an initializer, which may throw"
)]
fn mock_node(parameters: Parameters) -> Result<SharedNode, Exception> {
    Ok(mock(parameters))
}

/// `assertSame($expected, $connection->getParameters()->$name)`.
#[track_caller]
fn assert_parameter(connection: &SharedNode, name: &str, expected: &Value) {
    let actual = connection.parameters().get(name);
    assert_same(expected, actual.unwrap_or(&Value::Null));
}

fn defaults() -> PhpArray {
    assoc(&[
        ("port", 7000_i64.into()),
        ("password", "secret".into()),
        ("custom", "foobar".into()),
    ])
}

fn factory_with_defaults() -> Factory {
    let mut factory = Factory::new();
    factory.set_default_parameters(defaults());
    factory
}

#[test]
fn testImplementsCorrectInterface() {
    let factory: &dyn FactoryInterface = &Factory::new();
    assert!(factory.create(&Value::Null).is_ok());
}

#[test]
fn testSettingDefaultParameters() {
    let defaults = assoc(&[
        ("password", "secret".into()),
        ("database", 10_i64.into()),
        ("custom", "foobar".into()),
    ]);
    let mut factory = Factory::new();
    factory.set_default_parameters(defaults.clone());
    let actual = factory.default_parameters().clone();
    assert_same(&defaults.into(), &actual.into());
}

#[rstest]
#[case::testCreateTcpConnection(&["tcp", "redis"])]
#[case::testCreateSslConnection(&["tls", "rediss"])]
#[case::testCreateUnixConnection(&["unix"])]
fn creates_a_stream_connection(#[case] schemes: &[&str]) {
    for scheme in schemes {
        let mut given = vec![("scheme", Value::from(*scheme))];
        if *scheme == "unix" {
            given.push(("path", "/tmp/redis.sock".into()));
        }
        let parameters = parameters(&given);
        let connection = Factory::new().create_with(parameters.clone()).unwrap();
        assert_eq!("Predis\\Connection\\StreamConnection", connection.class());
        assert_eq!(&parameters, connection.parameters());
    }
}

#[test]
fn testCreateConnectionWithParametersInstanceAndDefaultsDoesNotAlterOriginalParameters() {
    let mut factory = Factory::new();
    let mut defaults = defaults();
    defaults.insert("database", 10_i64.into());
    factory.set_default_parameters(defaults);
    let given = parameters(&[("host", "localhost".into()), ("database", 5_i64.into())]);
    let connection = factory.create_with(given).unwrap();
    assert_parameter(&connection, "host", &"localhost".into());
    assert_parameter(&connection, "port", &6379_i64.into());
    assert_parameter(&connection, "database", &5_i64.into());
    assert_parameter(&connection, "password", &Value::Null);
    assert_parameter(&connection, "custom", &Value::Null);
}

#[test]
fn testCreateConnectionWithNullParameters() {
    let connection = Factory::new().create(&Value::Null).unwrap();
    assert_parameter(&connection, "scheme", &"tcp".into());
    assert_parameter(&connection, "custom", &Value::Null);
}

#[test]
fn testCreateConnectionWithNullParametersAndDefaults() {
    let connection = factory_with_defaults().create(&Value::Null).unwrap();
    assert_parameter(&connection, "host", &"127.0.0.1".into());
    assert_parameter(&connection, "port", &7000_i64.into());
    assert_parameter(&connection, "password", &"secret".into());
    assert_parameter(&connection, "custom", &"foobar".into());
    assert_parameter(&connection, "path", &Value::Null);
}

#[test]
fn testCreateConnectionWithArrayParameters() {
    let given = assoc(&[("scheme", "tcp".into()), ("custom", "foobar".into())]);
    let connection = Factory::new().create(&given.into()).unwrap();
    assert_parameter(&connection, "scheme", &"tcp".into());
    assert_parameter(&connection, "custom", &"foobar".into());
}

#[test]
fn testCreateConnectionWithArrayParametersAndDefaults() {
    let given = assoc(&[
        ("host", "localhost".into()),
        ("port", 8000_i64.into()),
        ("persistent", true.into()),
    ]);
    let connection = factory_with_defaults().create(&given.into()).unwrap();
    assert_parameter(&connection, "host", &"localhost".into());
    assert_parameter(&connection, "port", &8000_i64.into());
    assert_parameter(&connection, "password", &"secret".into());
    assert_parameter(&connection, "custom", &"foobar".into());
    assert_parameter(&connection, "persistent", &true.into());
    assert_parameter(&connection, "path", &Value::Null);
}

#[test]
fn testCreateConnectionWithStringURI() {
    let uri = "tcp://127.0.0.1?custom=foobar";
    let connection = Factory::new().create(&uri.into()).unwrap();
    assert_parameter(&connection, "scheme", &"tcp".into());
    assert_parameter(&connection, "custom", &"foobar".into());
}

#[test]
fn testCreateConnectionWithStrinURIAndDefaults() {
    let uri = "tcp://localhost:8000?persistent=1";
    let connection = factory_with_defaults().create(&uri.into()).unwrap();
    assert_parameter(&connection, "host", &"localhost".into());
    assert_parameter(&connection, "port", &8000_i64.into());
    assert_parameter(&connection, "password", &"secret".into());
    assert_parameter(&connection, "custom", &"foobar".into());
    assert_parameter(&connection, "persistent", &"1".into());
    assert_parameter(&connection, "path", &Value::Null);
}

#[test]
fn testCreateConnectionWithoutInitializationCommands() {
    let given = parameters(&[("scheme", "test".into()), ("password", "secret".into())]);
    let connection = mock(given.clone());
    let node: SharedNode = Shared::clone(&connection) as SharedNode;
    let mut factory = Factory::new();
    let (made, expected) = (Shared::clone(&node), given.clone());
    factory.define(
        "test",
        Initializer::Callable(Shared::new(
            move |parameters: Parameters, factory: &Factory| {
                assert_eq!(expected, parameters);
                // The factory itself: it has the scheme `test`.
                assert!(format!("{factory:?}").contains("\"test\": Callable"));
                Ok(Shared::clone(&made))
            },
        )),
    );
    assert!(Shared::ptr_eq(&node, &factory.create_with(given).unwrap()));
    assert_eq!(0, connection.count("addConnectCommand"));
}

/// `prepareConnection()`, which upstream's tests call by reflection.
#[rstest]
#[case::testCreateConnectionWithInitializationCommands(
    &[("database", "0"), ("password", "foobar")],
    &["AUTH foobar", "SELECT 0"]
)]
#[case::testCreateConnectionWithPasswordAndNoUsernameAddsInitializationCommandAuthWithOneArgument(
    &[("password", "foobar")],
    &["AUTH foobar"]
)]
#[case::testCreateConnectionWithPasswordAndUsernameAddsInitializationCommandAuthWithTwoArguments(
    &[("username", "myusername"), ("password", "foobar")],
    &["AUTH myusername foobar"]
)]
#[case::testCreateConnectionWithUsernameAndNoPasswordDoesNotAddInitializationCommands(
    &[("username", "myusername")],
    &[]
)]
fn adds_the_connect_commands(#[case] given: &[(&str, &str)], #[case] expected: &[&str]) {
    let given = given
        .iter()
        .map(|(name, value)| (*name, Value::from(*value)));
    let connection = mock(parameters(&given.collect::<Vec<_>>()));
    Factory::new().prepare_connection(&*connection);
    let expected = expected
        .iter()
        .map(|call| format!("addConnectCommand {call}"));
    assert_eq!(expected.collect::<Vec<_>>(), connection.calls());
}

#[rstest]
fn testCreateConnectionWithEmptyParametersDoesNotAddInitializationCommands(
    #[values("username", "password", "database")] parameter: &str,
    #[values(Value::from(""), Value::Null)] value: Value,
) {
    let connection = mock(parameters(&[(parameter, value)]));
    Factory::new().prepare_connection(&*connection);
    assert_eq!(Vec::<String>::new(), connection.calls());
}

#[test]
fn testCreateUndefinedConnection() {
    let created = Factory::new().create_with(parameters(&[("scheme", "unknown".into())]));
    let message = "Unknown connection scheme: 'unknown'";
    assert_throws(created, ExceptionClass::InvalidArgument, message);
}

#[test]
fn testDefineConnectionWithFQN() {
    let mut factory = Factory::new();
    factory.define("foobar", Initializer::Class(mock_node));
    let given = parameters(&[("scheme", "foobar".into())]);
    let connection = factory.create_with(given).unwrap();
    assert!(connection.class().ends_with("ScriptedConnection"));
}

#[test]
fn testDefineConnectionWithCallable() {
    let given = parameters(&[("scheme", "foobar".into())]);
    let calls = Shared::new(AtomicUsize::new(0));
    let (counter, expected) = (Shared::clone(&calls), given.clone());
    let initializer = move |parameters: Parameters, _: &Factory| {
        counter.fetch_add(1, Ordering::Relaxed);
        assert_eq!(expected, parameters);
        mock_node(parameters)
    };
    let mut factory = Factory::new();
    factory.define("foobar", Initializer::Callable(Shared::new(initializer)));
    let first = factory.create_with(given.clone()).unwrap();
    let second = factory.create_with(given).unwrap();
    assert!(first.class().ends_with("ScriptedConnection"));
    assert!(second.class().ends_with("ScriptedConnection"));
    assert!(!Shared::ptr_eq(&first, &second));
    assert_eq!(2, calls.load(Ordering::Relaxed));
}

#[test]
fn testDefineConnectionWithInvalidArgument() {
    let initializer = Initializer::from_value(&Value::new_object(StdClass::default()));
    let message = "A connection initializer must be a valid connection class or a callable object.";
    assert_throws(initializer, ExceptionClass::InvalidArgument, message);
}

#[test]
fn testUndefineDefinedConnection() {
    let mut factory = Factory::new();
    factory.undefine("tcp");
    let created = factory.create(&"tcp://127.0.0.1".into());
    let message = "Unknown connection scheme: 'tcp'";
    assert_throws(created, ExceptionClass::InvalidArgument, message);
}

#[test]
fn testUndefineUndefinedConnection() {
    let mut factory = Factory::new();
    factory.undefine("unknown");
    assert!(factory.create(&"tcp://127.0.0.1".into()).is_ok());
}

#[test]
fn testDefineAndUndefineConnection() {
    let mut factory = Factory::new();
    factory.define("test", Initializer::Class(mock_node));
    let connection = factory.create(&"test://127.0.0.1".into()).unwrap();
    assert!(connection.class().ends_with("ScriptedConnection"));
    factory.undefine("test");
    let created = factory.create(&"test://127.0.0.1".into());
    let message = "Unknown connection scheme: 'test'";
    assert_throws(created, ExceptionClass::InvalidArgument, message);
}

#[test]
fn testSetClientNameAndVersionOnConnection() {
    let given = assoc(&[("client_info", true.into())]);
    let connection = Factory::new().create(&given.into()).unwrap();
    let commands = connection.init_commands();
    for (command, (name, value)) in commands
        .iter()
        .zip([("LIB-NAME", "predis"), ("LIB-VER", VERSION)])
    {
        assert_eq!("Predis\\Command\\RawCommand", command.class());
        assert_eq!("CLIENT", command.id());
        assert_arguments(&vals!["SETINFO", name, value], command.arguments());
    }
    assert_eq!(2, commands.len());
}
