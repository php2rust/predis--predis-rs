//! Port of tests/Predis/Connection/StreamConnectionTest.php and
//! CompositeStreamConnectionTest.php, and of the tests that both have from
//! tests/PHPUnit/PredisConnectionTestCase.php.
//!
//! Upstream: predis/predis tests/Predis/Connection/StreamConnectionTest.php tests/Predis/Connection/CompositeStreamConnectionTest.php

use std::net::TcpListener;
use std::sync::MutexGuard;
use std::thread;

use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use php2rs_predis_predis::command::factory::{Factory as _, RedisFactory};
use php2rs_predis_predis::command::{Command, Definition};
use php2rs_predis_predis::connection::{CompositeStreamConnection, Resource, StreamConnection};
use php2rs_predis_predis::protocol::text::ProtocolProcessor;
use php2rs_predis_predis::response::iterator::MultiBulk;
use php2rs_predis_predis::{Exception, ExceptionClass, Parameters, Response, SharedNode, VERSION};
use rstest::rstest;

use self::Class::{Composite, Stream};
use crate::mock_connection::Shared;
use crate::support::{
    assert_same, assert_throws, assoc, list, node_parameters, reply, server_parameters, vals,
};
use crate::test_server::{TestServer, Then};

/// `getConnectionClass()`.
#[derive(Debug, Clone, Copy)]
enum Class {
    Stream,
    Composite,
}

impl Class {
    fn create(self, parameters: Parameters) -> Result<SharedNode, Exception> {
        Ok(match self {
            Stream => StreamConnection::new(parameters)?,
            Composite => CompositeStreamConnection::new(parameters, None)?,
        })
    }

    /// `createConnectionWithParams($parameters)` for a test without a
    /// server.
    fn with(self, parameters: &[(&str, Value)]) -> Result<SharedNode, Exception> {
        self.create(Parameters::new(&assoc(parameters)))
    }

    /// The connection of a server of the tests.
    fn of(self, server: &TestServer) -> SharedNode {
        self.with(&[("port", i64::from(server.port).into())])
            .unwrap()
    }
}

fn command(id: &str, arguments: Vec<Value>) -> Command {
    RedisFactory::new().create(id, arguments).unwrap()
}

/// Makes the connection of a connected test a node and the lock of the
/// server, or ends the test without a server.
macro_rules! connect {
    ($class:expr, $additional:expr) => {{
        let mut additional = vec![("read_write_timeout", Value::from(2_i64))];
        additional.extend($additional);
        let Some((lock, parameters)) = node_parameters(&additional) else {
            return;
        };
        (lock, $class.create(parameters).unwrap())
    }};
    ($class:expr) => {
        connect!($class, Vec::new())
    };
}

/// `createConnection(true)`: it selects the database and empties it.
fn initialize(connection: &SharedNode) {
    let database = connection.parameters().get("database").unwrap().clone();
    connection.add_connect_command(command("select", vec![database]));
    connection.add_connect_command(command("flushdb", Vec::new()));
}

#[track_caller]
fn resource(connection: &SharedNode) -> Resource {
    let resource = connection.resource().unwrap().unwrap();
    assert!(resource.is_open());
    resource
}

/// `assertEquals('PONG', $response)`, with the reply as the server gives
/// it: a status.
#[track_caller]
fn assert_pong(response: Result<Response, Exception>) {
    let Response::Status(status) = response.unwrap() else {
        panic!("not a status");
    };
    assert_eq!("PONG", status.payload());
}

#[track_caller]
fn assert_status(connection: &SharedNode) {
    let response = connection.read().unwrap();
    assert!(matches!(response, Response::Status(_)), "{response:?}");
}

/// A command with the id of another one whose `parseResponse()` is never
/// called: upstream mocks it.
fn unparsed(id: &'static str, arguments: &[&str]) -> Command {
    fn never(_: &PhpArray, _: Value) -> Result<Value, Exception> {
        panic!("a connection does not parse the reply")
    }
    let mut command = Command::new(Definition::new("Mock_Command", id).parser(never));
    let arguments = arguments.iter().map(|argument| Value::from(*argument));
    command.set_arguments(PhpArray::list(arguments)).unwrap();
    command
}

#[rstest]
fn testConstructorDoesNotOpenConnection(#[values(Stream, Composite)] class: Class) {
    assert!(!class.with(&[]).unwrap().is_connected());
}

/// `testSupportsSchemeTCP`, `...Redis`, `...Tls`, `...Rediss` and `...Unix`.
#[rstest]
fn testSupportsScheme(
    #[values(Stream, Composite)] class: Class,
    #[values("tcp", "redis", "tls", "rediss", "unix")] scheme: &str,
) {
    let connection = class.with(&[("scheme", scheme.into())]).unwrap();
    assert!(connection.as_node().is_some());
}

#[rstest]
fn testThrowsExceptionOnInvalidScheme(#[values(Stream, Composite)] class: Class) {
    let connection = class.with(&[("scheme", "udp".into())]);
    let message = "Invalid scheme: 'udp'";
    assert_throws(connection, ExceptionClass::InvalidArgument, message);
}

#[rstest]
fn testExposesParameters(#[values(Stream, Composite)] class: Class) {
    let parameters = Parameters::new(&assoc(&[("database", 5_i64.into())]));
    let connection = class.create(parameters.clone()).unwrap();
    assert_eq!(&parameters, connection.parameters());
}

/// Upstream mocks `executeCommand()`; here the server refuses the command.
#[rstest]
fn testThrowsExceptionOnInitializationCommandFailure(#[values(Stream, Composite)] class: Class) {
    let server = TestServer::new("-ERR invalid DB index\r\n", Then::Waits, None);
    let connection = class.of(&server);
    connection.add_connect_command(Command::raw("SELECT", vals!["1000"]));
    let message = format!("`SELECT` failed: ERR invalid DB index [{}]", server.uri());
    assert_throws(connection.connect(), ExceptionClass::Connection, &message);
    assert!(!connection.is_connected());
    let sent = "*2\r\n$6\r\nSELECT\r\n$4\r\n1000\r\n";
    assert_eq!(sent, server.received());
}

/// Upstream mocks `getResource()`, which gives `null`; here the resource is
/// closed behind the back of the connection.
#[rstest]
fn testDoesntThrowErrorOnInvalidResource(#[values(Stream, Composite)] class: Class) {
    let server = TestServer::new("", Then::Waits, None);
    let connection = class.of(&server);
    resource(&connection).close();
    let command = Command::raw("SELECT", vals!["1000"]);
    let message = "Error while writing bytes to the server.";
    let written = connection.write_request(&command);
    assert_throws(written, ExceptionClass::Connection, message);
}

#[rstest]
fn testAcceptsTcpNodelayParameter(
    #[values(Stream, Composite)] class: Class,
    #[values(false, true)] nodelay: bool,
) {
    let (_lock, connection) = connect!(class, [("tcp_nodelay", nodelay.into())]);
    connection.connect().unwrap();
    assert!(connection.is_connected());
}

/// The flag of the stream's context.
#[rstest]
#[case::testTcpNodelayParameterSetsContextFlagWhenTrue(Some(true), true)]
#[case::testTcpNodelayParameterDoesNotSetContextFlagWhenFalse(Some(false), false)]
#[case::testTcpDelayContextFlagIsNotSetByDefault(None, false)]
fn sets_the_context_flag(#[case] nodelay: Option<bool>, #[case] expected: bool) {
    let nodelay = nodelay.map(|nodelay| ("tcp_nodelay", nodelay.into()));
    let (_lock, connection) = connect!(Stream, nodelay);
    assert_eq!(expected, resource(&connection).nodelay());
}

#[rstest]
fn testConnectForcesConnection(#[values(Stream, Composite)] class: Class) {
    let (_lock, connection) = connect!(class);
    assert!(!connection.is_connected());
    connection.connect().unwrap();
    assert!(connection.is_connected());
}

#[rstest]
fn testDoesNotThrowExceptionOnConnectWhenAlreadyConnected(
    #[values(Stream, Composite)] class: Class,
) {
    let (_lock, connection) = connect!(class);
    connection.connect().unwrap();
    assert!(connection.is_connected());
    connection.connect().unwrap();
    assert!(connection.is_connected());
}

#[rstest]
fn testDisconnectForcesDisconnection(#[values(Stream, Composite)] class: Class) {
    let (_lock, connection) = connect!(class);
    connection.connect().unwrap();
    assert!(connection.is_connected());
    connection.disconnect();
    assert!(!connection.is_connected());
}

#[rstest]
fn testDoesNotThrowExceptionOnDisconnectWhenAlreadyDisconnected(
    #[values(Stream, Composite)] class: Class,
) {
    let connection = class.with(&[]).unwrap();
    assert!(!connection.is_connected());
    connection.disconnect();
    assert!(!connection.is_connected());
}

#[rstest]
fn testGetResourceForcesConnection(#[values(Stream, Composite)] class: Class) {
    let (_lock, connection) = connect!(class);
    assert!(!connection.is_connected());
    resource(&connection);
    assert!(connection.is_connected());
}

#[rstest]
fn testSendingCommandForcesConnection(#[values(Stream, Composite)] class: Class) {
    let (_lock, connection) = connect!(class);
    assert_pong(connection.execute(&command("ping", Vec::new())));
    assert!(connection.is_connected());
}

#[rstest]
fn testExecutesCommandOnServer(#[values(Stream, Composite)] class: Class) {
    let (_lock, connection) = connect!(class);
    assert_pong(connection.execute(&unparsed("PING", &[])));
}

#[rstest]
fn testExecutesCommandWithHolesInArguments(#[values(Stream, Composite)] class: Class) {
    let (_lock, connection) = connect!(class);
    let mut mget = command("mget", vals!["key:0"]);
    let arguments = [(0, "key:0"), (2, "key:2")];
    let arguments = arguments.map(|(key, value)| (Key::Int(key), value.into()));
    mget.set_raw_arguments(arguments.into_iter().collect());
    let nulls = list(vec![Value::Null, Value::Null]);
    assert_same(&nulls, &reply(connection.execute(&mget)));
}

#[rstest]
fn testExecutesMultipleCommandsOnServer(#[values(Stream, Composite)] class: Class) {
    let (_lock, connection) = connect!(class);
    initialize(&connection);
    let execute = |id, arguments| connection.execute(&command(id, arguments));
    assert_pong(execute("ping", Vec::new()));
    assert_same(&"echoed".into(), &reply(execute("echo", vals!["echoed"])));
    assert_same(&Value::Null, &reply(execute("get", vals!["foobar"])));
    let pushed = execute("rpush", vals!["metavars", "foo", "hoge", "lol"]);
    assert_same(&Value::Int(3), &reply(pushed));
    let range = execute("lrange", vals!["metavars", 0_i64, -1_i64]);
    assert_same(&list(vals!["foo", "hoge", "lol"]), &reply(range));
}

#[rstest]
fn testWritesCommandToServer(#[values(Stream, Composite)] class: Class) {
    let (_lock, connection) = connect!(class);
    connection
        .write_request(&unparsed("ECHO", &["ECHOED"]))
        .unwrap();
    connection.disconnect();
}

#[rstest]
fn testReadsCommandFromServer(#[values(Stream, Composite)] class: Class) {
    let (_lock, connection) = connect!(class);
    let echo = unparsed("ECHO", &["ECHOED"]);
    connection.write_request(&echo).unwrap();
    assert_same(&"ECHOED".into(), &reply(connection.read_response(&echo)));
}

#[rstest]
fn testIsAbleToWriteMultipleCommandsAndReadThemBackForPipelining(
    #[values(Stream, Composite)] class: Class,
) {
    let (_lock, connection) = connect!(class);
    let (ping, echo) = (unparsed("PING", &[]), unparsed("ECHO", &["ECHOED"]));
    connection.write_request(&ping).unwrap();
    connection.write_request(&echo).unwrap();
    assert_pong(connection.read_response(&ping));
    assert_same(&"ECHOED".into(), &reply(connection.read_response(&echo)));
}

/// Upstream counts the calls of `getArguments()`; here the server has what
/// was sent: each command once, in their order.
#[rstest]
fn testSendsInitializationCommandsOnConnection(#[values(Stream, Composite)] class: Class) {
    let answer = "+PONG\r\n$6\r\nECHOED\r\n";
    let server = TestServer::new(answer, Then::Waits, None);
    let connection = class.of(&server);
    connection.add_connect_command(command("ping", Vec::new()));
    connection.add_connect_command(command("echo", vals!["ECHOED"]));
    connection.connect().unwrap();
    assert!(connection.is_connected());
    connection.disconnect();
    let sent = "*1\r\n$4\r\nPING\r\n*2\r\n$4\r\nECHO\r\n$6\r\nECHOED\r\n";
    assert_eq!(sent, server.received());
}

#[rstest]
fn testReadsStatusResponses(#[values(Stream, Composite)] class: Class) {
    let (_lock, connection) = connect!(class);
    initialize(&connection);
    let write = |id, arguments| connection.write_request(&command(id, arguments)).unwrap();
    write("set", vals!["foo", "bar"]);
    assert_status(&connection);
    write("ping", Vec::new());
    assert_status(&connection);
    write("multi", Vec::new());
    write("ping", Vec::new());
    assert_status(&connection);
    assert_status(&connection);
}

#[rstest]
fn testReadsBulkResponses(#[values(Stream, Composite)] class: Class) {
    let (_lock, connection) = connect!(class);
    initialize(&connection);
    reply(connection.execute(&command("set", vals!["foo", "bar"])));
    connection
        .write_request(&command("get", vals!["foo"]))
        .unwrap();
    assert_same(&"bar".into(), &reply(connection.read()));
    connection
        .write_request(&command("get", vals!["hoge"]))
        .unwrap();
    assert_same(&Value::Null, &reply(connection.read()));
}

#[rstest]
fn testReadsIntegerResponses(#[values(Stream, Composite)] class: Class) {
    let (_lock, connection) = connect!(class);
    initialize(&connection);
    let push = command("rpush", vals!["metavars", "foo", "hoge", "lol"]);
    reply(connection.execute(&push));
    connection
        .write_request(&command("llen", vals!["metavars"]))
        .unwrap();
    assert_same(&Value::Int(3), &reply(connection.read()));
}

#[rstest]
fn testReadsErrorResponsesAsResponseErrorObjects(#[values(Stream, Composite)] class: Class) {
    let (_lock, connection) = connect!(class);
    initialize(&connection);
    reply(connection.execute(&command("set", vals!["foo", "bar"])));
    connection
        .write_request(&command("rpush", vals!["foo", "baz"]))
        .unwrap();
    let Response::Error(error) = connection.read().unwrap() else {
        panic!("not an error");
    };
    let expected = "Operation against a key holding the wrong kind of value";
    assert!(error.message().contains(expected), "{}", error.message());
}

#[rstest]
fn testReadsMultibulkResponsesAsArrays(#[values(Stream, Composite)] class: Class) {
    let (_lock, connection) = connect!(class);
    initialize(&connection);
    let push = command("rpush", vals!["metavars", "foo", "hoge", "lol"]);
    reply(connection.execute(&push));
    let range = command("lrange", vals!["metavars", 0_i64, -1_i64]);
    connection.write_request(&range).unwrap();
    assert_same(
        &list(vals!["foo", "hoge", "lol"]),
        &reply(connection.read()),
    );
}

/// `CompositeStreamConnectionTest`.
#[test]
fn testReadsMultibulkResponsesAsIterators() {
    let Some((_lock, parameters)) = node_parameters(&[]) else {
        return;
    };
    let protocol = Shared::new(ProtocolProcessor::new());
    let given = Shared::clone(&protocol);
    let connection = CompositeStreamConnection::new(parameters, Some(given)).unwrap();
    let connection: SharedNode = connection;
    initialize(&connection);
    protocol.use_iterable_multibulk(true);
    let push = command("rpush", vals!["metavars", "foo", "hoge", "lol"]);
    reply(connection.execute(&push));
    let range = command("lrange", vals!["metavars", 0_i64, -1_i64]);
    connection.write_request(&range).unwrap();
    let value = reply(connection.read());
    let Value::Object(object) = &value else {
        panic!("not an object");
    };
    assert!(object.instance_of("Predis\\Response\\Iterator\\MultiBulkIterator"));
    let values = MultiBulk::from_value(&value).unwrap().to_array().unwrap();
    assert_same(&list(vals!["foo", "hoge", "lol"]), &Value::Array(values));
}

/// Nothing answers at this address; a network without a way to it refuses
/// it at once. The message of the first is checked, as upstream does, for
/// its end only.
#[rstest]
#[case::testThrowsExceptionOnConnectionTimeout("169.254.10.10", " [tcp://169.254.10.10:6379]")]
#[case::testThrowsExceptionOnConnectionTimeoutIPv6(
    "0:0:0:0:0:ffff:a9fe:a0a",
    " [tcp://[0:0:0:0:0:ffff:a9fe:a0a]:6379]"
)]
fn throws_on_a_connection_timeout(
    #[values(Stream, Composite)] class: Class,
    #[case] host: &str,
    #[case] message: &str,
) {
    let connection = class.with(&[("host", host.into()), ("timeout", 0.1.into())]);
    let connected = connection.unwrap().connect();
    assert_throws(connected, ExceptionClass::Connection, message);
}

#[rstest]
fn testThrowsExceptionOnUnixDomainSocketNotFound(#[values(Stream, Composite)] class: Class) {
    let path = "/tmp/nonexistent/redis.sock";
    let connection = class.with(&[("scheme", "unix".into()), ("path", path.into())]);
    let connected = connection.unwrap().connect();
    let message = " [unix:/tmp/nonexistent/redis.sock]";
    assert_throws(connected, ExceptionClass::Connection, message);
}

#[rstest]
fn testThrowsExceptionOnReadWriteTimeout(#[values(Stream, Composite)] class: Class) {
    let (_lock, connection) = connect!(class, [("read_write_timeout", 0.5.into())]);
    initialize(&connection);
    let pop = command("brpop", vals!["foo", 3_i64]);
    let message = "Error while reading line from the server.";
    assert_throws(
        connection.execute(&pop),
        ExceptionClass::Connection,
        message,
    );
}

#[rstest]
fn testThrowsExceptionOnProtocolDesynchronizationErrors(#[values(Stream, Composite)] class: Class) {
    let (_lock, connection) = connect!(class);
    let stream = resource(&connection);
    connection
        .write_request(&command("ping", Vec::new()))
        .unwrap();
    assert_eq!(b"+", stream.read(1).as_slice());
    let message = "Unknown response prefix: 'P'";
    assert_throws(connection.read(), ExceptionClass::Protocol, message);
}

#[rstest]
fn testPersistentParameterWithFalseLikeValues(#[values(Stream, Composite)] class: Class) {
    for persistent in [0_i64.into(), false.into(), Value::from("0"), "false".into()] {
        let (_lock, connection) = connect!(class, [("persistent", persistent)]);
        assert_eq!("stream", resource(&connection).resource_type());
    }
}

#[rstest]
fn testPersistentParameterWithTrueLikeValues(#[values(Stream, Composite)] class: Class) {
    for persistent in [1_i64.into(), true.into(), Value::from("1"), "true".into()] {
        let (_lock, connection) = connect!(class, [("persistent", persistent)]);
        assert_eq!("persistent stream", resource(&connection).resource_type());
        connection.disconnect();
    }
}

/// Two connections to the same server with these values of `persistent`,
/// and the lock of the server: the persistent streams of a server are
/// shared, and closed by the tests.
fn persistent(
    class: Class,
    [first, second]: [Value; 2],
) -> Option<(MutexGuard<'static, ()>, [Resource; 2])> {
    let (lock, first) = node_parameters(&[("persistent", first)])?;
    let second = server_parameters(&[("persistent", second)])?;
    let [first, second] = [first, second].map(|parameters| class.create(parameters).unwrap());
    let resources = [resource(&first), resource(&second)];
    for resource in &resources {
        assert_eq!("persistent stream", resource.resource_type());
    }
    Some((lock, resources))
}

#[rstest]
fn testPersistentConnectionsToSameNodeShareResource(#[values(Stream, Composite)] class: Class) {
    let Some((_lock, [first, second])) = persistent(class, [true.into(), true.into()]) else {
        return;
    };
    assert_eq!(first, second);
    first.close();
    assert!(!second.is_open());
}

#[rstest]
fn testPersistentConnectionsToSameNodeDoNotShareResourceUsingDifferentPersistentID(
    #[values(Stream, Composite)] class: Class,
) {
    let Some((_lock, [first, second])) = persistent(class, ["conn1".into(), "conn2".into()]) else {
        return;
    };
    assert_ne!(first, second);
    first.close();
    assert!(second.is_open());
    second.close();
}

/// The connection itself goes before its persistent stream does, and the
/// stream is opened again when the server has closed it.
#[test]
fn keeps_a_persistent_stream() {
    let server = TestServer::new("+PONG\r\n", Then::Closes, None);
    let parameters = [
        ("port", i64::from(server.port).into()),
        ("persistent", true.into()),
    ];
    let connection = Stream.with(&parameters).unwrap();
    let first = resource(&connection);
    drop(connection);
    assert!(first.is_open());
    let connection = Stream.with(&parameters).unwrap();
    assert_eq!(first, resource(&connection));
    assert_pong(connection.execute(&command("ping", Vec::new())));
    server.received();
    let connection = Stream.with(&parameters).unwrap();
    let refused = connection.connect();
    assert_throws(refused, ExceptionClass::Connection, "Connection refused");
    assert!(!first.is_open());
}

/// Two requests at the same time (no upstream test: a PHP process has one):
/// one never reads the replies of the other, and the next one gets the
/// stream that is free again.
#[test]
fn a_persistent_stream_has_one_request_at_a_time() {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = i64::from(server.local_addr().unwrap().port());
    let open = || {
        let parameters = [("port", port.into()), ("persistent", true.into())];
        resource(&Stream.with(&parameters).unwrap())
    };
    let in_another_request = || thread::scope(|scope| scope.spawn(open).join().unwrap());

    let first = open();
    let second = in_another_request();
    assert_ne!(first, second);
    drop(second);
    // Only the registry has the second stream now: the third request does
    // not open another one.
    server.set_nonblocking(true).unwrap();
    let accept = || server.incoming().map_while(Result::ok).collect::<Vec<_>>();
    let accepted = accept();
    drop(in_another_request());
    assert_eq!((2, 0), (accepted.len(), accept().len()));
    assert!(first.is_open());
}

#[rstest]
#[case::known("OK")]
#[case::unknown("ERR unknown subcommand 'SETINFO'")]
fn testConnectDoNotThrowsExceptionOnClientCommandError(#[case] answer: &str) {
    let answer = match answer {
        "OK" => "+OK\r\n".repeat(2),
        error => format!("-{error}\r\n").repeat(2),
    };
    let server = TestServer::new(answer, Then::Waits, None);
    let connection = Stream.of(&server);
    for (name, value) in [("LIB-NAME", "predis"), ("LIB-VER", VERSION)] {
        connection.add_connect_command(Command::raw("CLIENT", vals!["SETINFO", name, value]));
    }
    connection.connect().unwrap();
    assert!(connection.is_connected());
}
