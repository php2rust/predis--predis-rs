//! Port of tests/Predis/Configuration/Option/ConnectionsTest.php.
//!
//! Upstream: predis/predis tests/Predis/Configuration/Option/ConnectionsTest.php

use std::any::Any;

use php2rs_compatibility_tools::value::Value;
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_predis_predis::connection::{Connection as _, Factory, Initializer, SharedFactory};
use php2rs_predis_predis::options::OptionValue;
use php2rs_predis_predis::protocol::text::ProtocolProcessor;
use php2rs_predis_predis::{Exception, ExceptionClass, Options, Parameters, SharedNode};

use crate::mock_connection::Shared;
use crate::scripted_connection::ScriptedConnection;
use crate::support::{assert_same, assert_throws, assoc, callable, is_same};

const STREAM: &str = "Predis\\Connection\\StreamConnection";

#[track_caller]
fn default_factory(factory: &SharedFactory) -> &Factory {
    let factory: &dyn Any = &**factory;
    factory.downcast_ref().expect("a Factory")
}

fn with(connections: impl Into<OptionValue>) -> Options {
    Options::default().with("connections", connections)
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "the type of an initializer, which may throw"
)]
fn mock(parameters: Parameters) -> Result<SharedNode, Exception> {
    let protocol = Shared::new(ProtocolProcessor::new());
    Ok(ScriptedConnection::new(parameters, protocol))
}

/// The class of the connection that the factory makes for `scheme`.
fn class_of(options: &Options, scheme: &str) -> &'static str {
    let parameters = assoc(&[("scheme", scheme.into()), ("path", "/redis.sock".into())]);
    let connections = options.connections().unwrap();
    let connection = connections.create(&parameters.into()).unwrap();
    connection.class()
}

#[test]
fn testDefaultOptionValue() {
    let default = Options::default().default_of("connections").unwrap();
    let OptionValue::Connections(factory) = default else {
        panic!("not a factory");
    };
    default_factory(&factory);
}

/// The default factory with these initializers.
#[test]
fn testAcceptsNamedArrayWithSchemeToConnectionClassMappings() {
    let schemes = ["tcp", "redis"];
    let schemes = schemes.map(|scheme| (scheme.to_owned(), Initializer::Class(mock)));
    let parameters = assoc(&[("custom", "foobar".into())]);
    let options = with(OptionValue::Schemes(schemes.into())).with("parameters", parameters.clone());
    let mock = ScriptedConnection::of_lines(&[]).class();
    assert_eq!(mock, class_of(&options, "tcp"));
    assert_eq!(mock, class_of(&options, "redis"));
    assert_eq!(STREAM, class_of(&options, "unix"));
    let factory = default_factory(options.connections().unwrap());
    let defaults = factory.default_parameters().clone();
    assert_same(&parameters.into(), &defaults.into());
}

#[test]
fn accepts_the_names_of_classes() {
    let composite = "Predis\\Connection\\CompositeStreamConnection";
    let options = with(assoc(&[("tcp", composite.into())]));
    assert_eq!(composite, class_of(&options, "tcp"));
    assert_eq!(STREAM, class_of(&options, "redis"));
}

#[test]
fn testAcceptsStringDefaultToReturnConnectionFactoryWithDefaultConfiguration() {
    let options = with("default");
    default_factory(options.connections().unwrap());
    for scheme in ["tcp", "redis", "tls", "rediss", "unix"] {
        assert_eq!(STREAM, class_of(&options, scheme));
    }
}

#[test]
fn testThrowsExceptionOnNotSupportedStringValue() {
    assert_throws(
        with("unsupported").connections(),
        ExceptionClass::InvalidArgument,
        "Predis\\Configuration\\Option\\Connections does not recognize `unsupported` as a supported configuration string",
    );
}

#[test]
fn testUsesParametersOptionToSetDefaultParameters() {
    let parameters = assoc(&[
        ("database", 5_i64.into()),
        ("password", "mypassword".into()),
    ]);
    let options = Options::default().with("parameters", parameters.clone());
    let default = options.default_of("connections").unwrap();
    let OptionValue::Connections(factory) = default else {
        panic!("not a factory");
    };
    let actual = default_factory(&factory).default_parameters().clone();
    assert_same(&parameters.into(), &actual.into());
}

#[test]
fn testAcceptsConnectionFactoryInstance() {
    let factory: SharedFactory = Shared::new(Factory::new());
    let options = with(OptionValue::Connections(SharedFactory::clone(&factory)));
    assert!(is_same(&factory, options.connections().unwrap()));
}

#[test]
fn testAcceptsCallableReturningConnectionFactoryInstance() {
    let factory: SharedFactory = Shared::new(Factory::new());
    let (callable, calls) = callable(OptionValue::Connections(SharedFactory::clone(&factory)));
    let options = with(callable);
    assert!(is_same(&factory, options.connections().unwrap()));
    assert_eq!(1, calls.count());
}

#[test]
fn testThrowsExceptionOnInvalidArguments() {
    assert_throws(
        with(Value::new_object(StdClass::default())).connections(),
        ExceptionClass::InvalidArgument,
        "Predis\\Configuration\\Option\\Connections expects a valid connection factory",
    );
}

#[test]
fn testDoesNotCallStringNamingFunction() {
    assert_throws(
        with("time").connections(),
        ExceptionClass::InvalidArgument,
        "Predis\\Configuration\\Option\\Connections does not recognize `time` as a supported configuration string",
    );
}
