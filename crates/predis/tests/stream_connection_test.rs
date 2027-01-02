//! Port of tests/Predis/Connection/StreamConnectionTest.php and
//! CompositeStreamConnectionTest.php, and of the tests that both have from
//! tests/PHPUnit/PredisConnectionTestCase.php.
//!
//! Upstream: predis/predis tests/Predis/Connection/StreamConnectionTest.php tests/Predis/Connection/CompositeStreamConnectionTest.php

use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpListener;
use std::sync::MutexGuard;
use std::thread;

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, ops};
use php2rs_predis_predis::command::factory::{Factory as _, RedisFactory};
use php2rs_predis_predis::command::{Command, Definition};
use php2rs_predis_predis::connection::{
    CompositeStreamConnection, Handle, SharedStream, SocketResource, StreamConnection,
};
use php2rs_predis_predis::consumer::push::push_response;
use php2rs_predis_predis::protocol::text::ProtocolProcessor;
use php2rs_predis_predis::response::iterator::MultiBulk;
use php2rs_predis_predis::{
    Client, Exception, ExceptionClass, Parameters, Response, SharedNode, VERSION,
};
use rstest::rstest;

use self::Class::{Composite, Stream};
use crate::mock_connection::Shared;
use crate::mock_stream::{MockStream, MockStreamFactory, runtime};
use crate::support::{
    another_client, assert_same, assert_throws, assoc, client_with, is_same, list, node_parameters,
    reply, server_parameters, vals,
};
use crate::test_server::{Silent, TestServer, Then};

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
fn resource(connection: &SharedNode) -> SharedStream {
    connection.resource().unwrap().unwrap()
}

/// `$connection->getResource()->detach()`.
#[track_caller]
fn detached(connection: &SharedNode) -> SocketResource {
    let Some(Handle::Socket(socket)) = resource(connection).detach() else {
        panic!("not a socket");
    };
    assert!(socket.is_open());
    socket
}

/// `new StreamConnection($parameters, $this->mockStreamFactory)`.
fn mocked(parameters: &[(&str, Value)], streams: &[&Shared<MockStream>]) -> SharedNode {
    let parameters = Parameters::new(&assoc(parameters));
    StreamConnection::with_factory(parameters, Some(MockStreamFactory::of(streams))).unwrap()
}

/// The connection with RESP3 of a stream that gives these reads.
fn resp3(stream: &Shared<MockStream>) -> SharedNode {
    mocked(&[("protocol", 3_i64.into())], &[stream])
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
    let connection = class.with(&[("scheme", "udp".into())]).unwrap();
    let message = "Invalid scheme: 'udp'";
    assert_throws(
        connection.connect(),
        ExceptionClass::InvalidArgument,
        message,
    );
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
    let error = connection.connect().unwrap_err();
    let message = format!("Failed: ERR invalid DB index [{}]", server.uri());
    assert_eq!(
        (ExceptionClass::Connection, &message),
        (error.class, &error.message)
    );
    let previous = error.previous.unwrap();
    assert_eq!(ExceptionClass::Server, previous.class);
    assert_eq!("ERR invalid DB index", previous.message);
    assert!(!connection.is_connected());
    let sent = "*2\r\n$6\r\nSELECT\r\n$4\r\n1000\r\n";
    assert_eq!(sent, server.received());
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
    assert_eq!(expected, detached(&connection).nodelay());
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
    assert_throws(connected, ExceptionClass::StreamInit, message);
}

#[rstest]
fn testThrowsExceptionOnUnixDomainSocketNotFound(#[values(Stream, Composite)] class: Class) {
    let path = "/tmp/nonexistent/redis.sock";
    let connection = class.with(&[("scheme", "unix".into()), ("path", path.into())]);
    let connected = connection.unwrap().connect();
    let message = " [unix:/tmp/nonexistent/redis.sock]";
    assert_throws(connected, ExceptionClass::StreamInit, message);
}

#[rstest]
fn testThrowsExceptionOnReadWriteTimeout(#[values(Stream, Composite)] class: Class) {
    let (_lock, connection) = connect!(class, [("read_write_timeout", 0.5.into())]);
    initialize(&connection);
    let pop = command("brpop", vals!["foo", 3_i64]);
    let message = "Operation has timed out";
    assert_throws(connection.execute(&pop), ExceptionClass::Timeout, message);
}

#[rstest]
fn testThrowsExceptionOnProtocolDesynchronizationErrors(#[values(Stream, Composite)] class: Class) {
    let (_lock, connection) = connect!(class);
    let stream = resource(&connection);
    connection
        .write_request(&command("ping", Vec::new()))
        .unwrap();
    assert_eq!(b"+", &*stream.read(1).unwrap());
    let message = "Unknown response prefix: 'P'";
    assert_throws(connection.read(), ExceptionClass::Protocol, message);
}

#[rstest]
fn testPersistentParameterWithFalseLikeValues(#[values(Stream, Composite)] class: Class) {
    for persistent in [0_i64.into(), false.into(), Value::from("0"), "false".into()] {
        let (_lock, connection) = connect!(class, [("persistent", persistent)]);
        assert_eq!("stream", detached(&connection).resource_type());
    }
}

#[rstest]
fn testPersistentParameterWithTrueLikeValues(#[values(Stream, Composite)] class: Class) {
    for persistent in [1_i64.into(), true.into(), Value::from("1"), "true".into()] {
        let (_lock, connection) = connect!(class, [("persistent", persistent)]);
        assert_eq!("persistent stream", detached(&connection).resource_type());
        connection.disconnect();
    }
}

/// The streams of two connections to the same server with these values of
/// `persistent`, and the lock of the server: the persistent streams of a
/// server are shared, and closed by the tests.
fn persistent(
    class: Class,
    [first, second]: [Value; 2],
) -> Option<(MutexGuard<'static, ()>, [SocketResource; 2])> {
    let (lock, first) = node_parameters(&[("persistent", first)])?;
    let second = server_parameters(&[("persistent", second)])?;
    let [first, second] = [first, second].map(|parameters| class.create(parameters).unwrap());
    let resources = [detached(&first), detached(&second)];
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

/// A server that knows `RESET` and `ECHO`, for each connection.
fn echo_server() -> i64 {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = i64::from(server.local_addr().unwrap().port());
    thread::spawn(move || {
        for client in server.incoming() {
            let client = client.unwrap();
            thread::spawn(move || {
                let mut writer = client.try_clone().unwrap();
                let mut lines = BufReader::new(client).lines().map_while(Result::ok);
                while let Some(line) = lines.next() {
                    let reply = match &*line {
                        "RESET" => "+RESET\r\n".to_owned(),
                        "ECHO" => {
                            let length = lines.next().unwrap();
                            format!("{length}\r\n{}\r\n", lines.next().unwrap())
                        }
                        _ => continue,
                    };
                    writer.write_all(reply.as_bytes()).unwrap();
                }
            });
        }
    });
    port
}

/// The connection itself goes before its persistent stream does.
#[test]
fn keeps_a_persistent_stream() {
    let parameters = [("port", echo_server().into()), ("persistent", true.into())];
    let open = || detached(&Stream.with(&parameters).unwrap());
    let first = open();
    assert!(first.is_open());
    assert_eq!(first, open());
}

/// Two requests at the same time (no upstream test: a PHP process has one):
/// one never reads the replies of the other, and the next one gets the
/// stream that is free again.
#[test]
fn a_persistent_stream_has_one_request_at_a_time() {
    let port = echo_server();
    let open = || {
        let parameters = [("port", port.into()), ("persistent", true.into())];
        detached(&Stream.with(&parameters).unwrap())
    };
    let in_another_request = || thread::scope(|scope| scope.spawn(open).join().unwrap());

    let first = open();
    let second = in_another_request();
    assert_ne!(first, second);
    let second_address = format!("{:p}", &raw const *second.lock());
    drop(second);
    // Only the registry has the second stream now: the third request does
    // not open another one.
    let third = in_another_request();
    assert_eq!(second_address, format!("{:p}", &raw const *third.lock()));
    assert!(first.is_open());
}

#[rstest]
#[case::known("OK")]
#[case::unknown("ERR unknown subcommand 'SETINFO'")]
fn testConnectDoNotThrowsExceptionOnClientCommandError(#[case] answer: &str) {
    let answer = match answer {
        "OK" => "+OK\r\n".repeat(2),
        // After an error for the first command the others are sent again.
        error => format!("-{error}\r\n").repeat(3),
    };
    let server = TestServer::new(answer, Then::Waits, None);
    let connection = Stream.of(&server);
    for (name, value) in [("LIB-NAME", "predis"), ("LIB-VER", VERSION)] {
        connection.add_connect_command(Command::raw("CLIENT", vals!["SETINFO", name, value]));
    }
    connection.connect().unwrap();
    assert!(connection.is_connected());
}

#[test]
fn testConnectWithNoConnectCommands() {
    let stream = Shared::new(MockStream::default());
    mocked(&[], &[&stream]).connect().unwrap();
    assert_eq!(stream.calls("write"), [] as [std::string::String; 0]);
    assert_eq!(stream.calls("read"), [] as [std::string::String; 0]);
}

/// The commands as they are sent together.
fn pipelined(commands: &[Command]) -> String {
    let commands = commands.iter().map(Command::serialize_command);
    String::from_utf8(commands.collect::<Vec<_>>().concat()).unwrap()
}

/// `testConnectWithConnectCommands` and
/// `testHandshakeCommandsArePipelinedInSingleNetworkRoundTrip`.
#[rstest]
#[case::testConnectWithConnectCommands(vec![
    Command::raw("AUTH", vals![12345_i64, 12345_i64]),
    Command::raw("SELECT", vals![10_i64]),
    Command::raw("CLIENT", vals!["SETNAME", "predis"]),
])]
#[case::testHandshakeCommandsArePipelinedInSingleNetworkRoundTrip(vec![
    Command::raw("AUTH", vals!["username", "password"]),
    Command::raw("SELECT", vals![5_i64]),
    Command::raw("CLIENT", vals!["SETNAME", "predis"]),
    Command::raw("CLIENT", vals!["SETINFO", "LIB-NAME", "predis"]),
])]
fn sends_the_connect_commands_together(#[case] commands: Vec<Command>) {
    let stream = Shared::new(MockStream::of(&vec!["+OK\r\n"; commands.len()]));
    let connection = mocked(&[], &[&stream]);
    for command in &commands {
        connection.add_connect_command(command.clone());
    }
    connection.connect().unwrap();
    assert!(connection.is_connected());
    assert_eq!(vec![pipelined(&commands)], stream.calls("write "));
    assert_eq!(vec!["-1"; commands.len()], stream.calls("read"));
}

/// The command of a fieldset.
fn prepare(arguments: &[&str]) -> Command {
    let arguments = ["PREPARE"].iter().chain(arguments);
    Command::raw(
        "HIMPORT",
        arguments.map(|argument| Value::from(*argument)).collect(),
    )
}

/// The keys and the commands, as they are sent, of a connection.
fn session_commands(connection: &SharedNode) -> Vec<(String, String)> {
    let commands = connection.session_commands().into_iter();
    commands
        .map(|(key, command)| (key, pipelined(&[command])))
        .collect()
}

#[test]
fn testSessionCommandsAreRegisteredReplacedAndRemovable() {
    let connection = Stream.with(&[]).unwrap();
    let command = |key: &str, arguments: &[&str]| {
        (format!("himport:{key}"), pipelined(&[prepare(arguments)]))
    };
    connection.add_session_command("himport:fs1", prepare(&["fs1", "a"]));
    connection.add_session_command("himport:fs2", prepare(&["fs2", "c"]));
    let second = command("fs2", &["fs2", "c"]);
    let both = vec![command("fs1", &["fs1", "a"]), second.clone()];
    assert_eq!(both, session_commands(&connection));
    connection.add_session_command("himport:fs1", prepare(&["fs1", "a", "b"]));
    let replaced = vec![command("fs1", &["fs1", "a", "b"]), second.clone()];
    assert_eq!(replaced, session_commands(&connection));
    connection.remove_session_command("himport:fs1");
    assert_eq!(vec![second], session_commands(&connection));
}

#[test]
fn testRemoveSessionCommandsByPrefix() {
    let connection = Stream.with(&[]).unwrap();
    connection.add_session_command("himport:fs1", prepare(&["fs1", "a"]));
    connection.add_session_command("himport:fs2", prepare(&["fs2", "b"]));
    connection.add_session_command("other:key", Command::raw("PING", Vec::new()));
    connection.remove_session_commands_by_prefix("himport:");
    let commands = connection.session_commands();
    assert_eq!(
        vec!["other:key"],
        commands.iter().map(|(key, _)| key).collect::<Vec<_>>()
    );
}

#[test]
fn testReplaysSessionCommandsOnConnect() {
    let stream = Shared::new(MockStream::of(&["+OK\r\n"]));
    let connection = mocked(&[], &[&stream]);
    let command = prepare(&["fs1", "a", "b"]);
    connection.add_session_command("himport:fs1", command.clone());
    connection.connect().unwrap();
    assert!(stream.is_read());
    assert_eq!(vec![pipelined(&[command])], stream.calls("write "));
    assert_eq!("himport:fs1", connection.session_commands()[0].0);
}

#[test]
fn testDropsSessionCommandOnErrorReplyWithoutTearingDownConnection() {
    let stream = Shared::new(MockStream::of(&["-ERR no such fieldset\r\n"]));
    let connection = mocked(&[], &[&stream]);
    connection.add_session_command("himport:fs1", prepare(&["fs1", "a"]));
    connection.connect().unwrap();
    assert!(connection.is_connected());
    assert_eq!(connection.session_commands(), [] as [(std::string::String, php2rs_predis_predis::Command); 0]);
}

#[test]
fn testDisconnectDoNothingOnAlreadyDisconnectedConnection() {
    mocked(&[], &[]).disconnect();
}

#[test]
fn testDisconnectOnAlreadyConnectedConnection() {
    let stream = Shared::new(MockStream::default());
    let connection = mocked(&[], &[&stream]);
    connection.connect().unwrap();
    connection.disconnect();
    assert_eq!(1, stream.calls("close").len());
}

const PING: &str = "*1\r\n$4\r\nPING\r\n";

#[test]
fn testWriteWholeBufferAtOnce() {
    let stream = Shared::new(MockStream::default());
    mocked(&[], &[&stream]).write(PING.as_bytes()).unwrap();
    assert_eq!(vec![PING], stream.calls("write "));
}

#[test]
fn testWriteBufferByChunks() {
    let (first, second) = PING.split_at(PING.len() / 2);
    let writes = vec![Ok(first.len()), Ok(second.len())];
    let stream = Shared::new(MockStream::default().writing(writes));
    mocked(&[], &[&stream]).write(PING.as_bytes()).unwrap();
    assert_eq!(vec![PING, second.trim_start()], stream.calls("write "));
}

#[test]
fn testWriteThrowsExceptionOnNonSuccessfulStreamWrite() {
    let failure = runtime("Error from stream during write", 1);
    let stream = Shared::new(MockStream::default().writing(vec![Err(failure)]));
    let written = mocked(&[], &[&stream]).write(PING.as_bytes());
    let message = "Error while writing bytes to the server. [tcp://127.0.0.1:6379]";
    assert_throws(written, ExceptionClass::Connection, message);
}

/// A reply that PHP compares with `assertEquals()`.
#[derive(Debug)]
enum Reply {
    Is(Value),
    Error(&'static str),
    Push(Vec<Value>),
}

#[track_caller]
fn assert_reply(expected: Reply, actual: Response) {
    match (expected, actual) {
        (Reply::Error(message), Response::Error(error)) => assert_eq!(message, error.message()),
        (Reply::Is(expected), Response::Status(status)) => {
            assert_same(&expected, &status.payload().into());
        }
        (Reply::Is(expected), Response::Value(actual)) => assert_same(&expected, &actual),
        (Reply::Push(expected), actual) => {
            let actual = push_response(&actual).unwrap();
            for (at, expected) in (0..).zip(expected) {
                assert_same(&expected, &actual.offset_get(at));
            }
        }
        (expected, actual) => panic!("expected {expected:?}, got {actual:?}"),
    }
}

#[rstest]
#[case::simple_string("+OK\r\n", Reply::Is("OK".into()))]
#[case::error("-Error message\r\n", Reply::Error("Error message"))]
#[case::integer(":1000\r\n", Reply::Is(1000_i64.into()))]
#[case::null("_\r\n", Reply::Is(Value::Null))]
#[case::double(",1.23\r\n", Reply::Is(1.23.into()))]
#[case::boolean("#f\r\n", Reply::Is(false.into()))]
#[case::big_number(
    "(3492890328409238509324850943850943825024385\r\n",
    Reply::Is(3_492_890_328_409_238_509_324_850_943_850_943_825_024_385.0.into())
)]
fn testReadSimpleDataTypes(#[case] payload: &str, #[case] expected: Reply) {
    let stream = Shared::new(MockStream::of(&[payload]));
    assert_reply(expected, resp3(&stream).read().unwrap());
    assert_eq!(vec!["-1"], stream.calls("read"));
}

/// Upstream's mocks give the whole reply as the first line, of which PHP
/// reads the length with a cast; here each line ends where it does.
#[rstest]
#[case::bulk_string(&["-1", "8"], &["$6\r\n", "foobar\r\n"], Reply::Is("foobar".into()))]
#[case::array(
    &["-1", "-1", "5", "-1", "5"],
    &["*2\r\n", "$3\r\n", "foo\r\n", "$3\r\n", "bar\r\n"],
    Reply::Is(list(vals!["foo", "bar"]))
)]
#[case::verbatim_string(
    &["-1", "17"],
    &["=15\r\n", "txt:Some string\r\n"],
    Reply::Is("Some string".into())
)]
#[case::blob_error(
    &["-1", "23"],
    &["!21\r\n", "SYNTAX invalid syntax\r\n"],
    Reply::Error("SYNTAX invalid syntax")
)]
#[case::map(
    &["-1", "-1", "-1", "-1", "-1"],
    &["%2\r\n", "+first\r\n", ":1\r\n", "+second\r\n", ":2\r\n"],
    Reply::Is(Value::Array(assoc(&[("first", 1_i64.into()), ("second", 2_i64.into())])))
)]
#[case::set(
    &["-1", "-1", "-1", "-1", "-1", "-1"],
    &[
        "~5\r\n",
        "+orange\r\n",
        "+apple\r\n",
        "#t\r\n",
        ":100\r\n",
        ":999\r\n",
    ],
    Reply::Is(list(vals!["orange", "apple", true, 100_i64, 999_i64]))
)]
#[case::set_with_duplicates(
    &["-1", "-1", "-1"],
    &["~2\r\n", "+orange\r\n", "+orange\r\n"],
    Reply::Is(list(vals!["orange", "orange"]))
)]
#[case::push(
    &["-1", "-1", "-1", "-1"],
    &[
        ">3\r\n",
        "+message\r\n",
        "+somechannel\r\n",
        "+this is the message\r\n",
    ],
    Reply::Push(vals!["message", "somechannel", "this is the message"])
)]
fn testReadAggregateDataTypes(
    #[case] lengths: &[&str],
    #[case] lines: &[&str],
    #[case] expected: Reply,
) {
    let stream = Shared::new(MockStream::of(lines));
    let response = resp3(&stream).read().unwrap();
    // The statuses in an array are strings.
    let response = match response {
        Response::Value(Value::Array(array))
            if array
                .iter()
                .any(|(_, value)| matches!(value, Value::Object(_))) =>
        {
            let plain = array.iter().map(|(key, value)| {
                let value = match value {
                    Value::Object(_) => Value::String(ops::to_string(value).unwrap()),
                    _ => value.clone(),
                };
                (key.clone(), value)
            });
            Response::Value(Value::Array(plain.collect()))
        }
        response => response,
    };
    assert_reply(expected, response);
    assert_eq!(lengths, stream.calls("read"));
}

#[test]
fn testReadAggregateDataTypesThrowsExceptionOnBrokenChunk() {
    let stream = MockStream::of(&["$6\r\n"]).failing(runtime("Error while reading", 1));
    let stream = Shared::new(stream);
    let message = "Error while reading bytes from the server. [tcp://127.0.0.1:6379]";
    assert_throws(resp3(&stream).read(), ExceptionClass::Connection, message);
    assert_eq!(vec!["-1", "8"], stream.calls("read"));
}

#[test]
fn testReadThrowsExceptionOnUnknownDataType() {
    let stream = Shared::new(MockStream::of(&["@wrongtype\r\n"]));
    let message = "Unknown response prefix: '@'. [tcp://127.0.0.1:6379]";
    assert_throws(resp3(&stream).read(), ExceptionClass::Protocol, message);
}

#[rstest]
#[case::testReadThrowsExceptionOnInvalidBrokenStreamTransport(
    runtime("Error on read", 1),
    ExceptionClass::Connection,
    "Error while reading line from the server. [tcp://127.0.0.1:6379]"
)]
#[case::testReadThrowsExceptionOnNonReadableStream(
    runtime("Cannot read from non-readable stream", 0),
    ExceptionClass::Runtime,
    "Cannot read from non-readable stream"
)]
fn throws_on_a_failed_read(
    #[case] failure: Exception,
    #[case] class: ExceptionClass,
    #[case] message: &str,
) {
    let stream = Shared::new(MockStream::default().failing(failure));
    assert_throws(resp3(&stream).read(), class, message);
}

#[test]
fn testReadThrowsExceptionOnEOF() {
    let stream = Shared::new(MockStream::default().with_state(true, 0));
    let error = resp3(&stream).read().unwrap_err();
    assert!(error.is_communication());
    assert!(
        error.message.contains("Stream is already at the end"),
        "{error}"
    );
}

#[test]
fn testWriteRequest() {
    let stream = Shared::new(MockStream::default());
    let connection = mocked(&[], &[&stream]);
    connection
        .write_request(&Command::raw("PING", Vec::new()))
        .unwrap();
    assert_eq!(vec![PING], stream.calls("write "));
}

#[rstest]
#[case::invalidations_before_a_reply(
    Command::raw("GET", vals!["key"]),
    &[
        ">2\r\n", "+invalidate\r\n", "*1\r\n", "+key\r\n", ">2\r\n", "+invalidate\r\n",
        "*1\r\n", "+other\r\n", "+value\r\n",
    ],
    Reply::Is("value".into())
)]
#[case::message_before_a_subscribe_confirmation(
    Command::raw("SUBSCRIBE", vals!["channel"]),
    &[
        ">3\r\n", "+message\r\n", "+channel\r\n", "+payload\r\n", ">3\r\n", "+subscribe\r\n",
        "+channel\r\n", ":1\r\n",
    ],
    Reply::Push(vals!["subscribe", "channel", 1_i64])
)]
fn testReadResponseSkipsPushFramesThatAreNotTheReply(
    #[case] command: Command,
    #[case] lines: &[&str],
    #[case] expected: Reply,
) {
    let stream = Shared::new(MockStream::of(lines));
    assert_reply(expected, resp3(&stream).read_response(&command).unwrap());
    assert!(stream.is_read());
}

/// Upstream's stream is one of a pair; here a server has the other side.
#[test]
fn testHasDataToRead() {
    let server = Silent::new();
    let connection = Stream
        .with(&[("port", i64::from(server.port()).into())])
        .unwrap();
    assert!(!connection.has_data_to_read());
    assert!(!connection.is_connected());
    connection.connect().unwrap();
    assert!(!connection.has_data_to_read());
    let mut remote = server.accept();
    remote.write_all(b"+OK\r\n").unwrap();
    while !connection.has_data_to_read() {}
}

#[test]
fn testHasDataToReadChecksEofOfOtherStreams() {
    let stream = Shared::new(MockStream::default());
    let connection = mocked(&[], &[&stream]);
    connection.connect().unwrap();
    assert!(connection.has_data_to_read());
    assert_eq!(1, stream.calls("eof").len());
}

#[test]
fn testGetPeerNameReturnsAddressOfLastConnectedServer() {
    let server = Silent::new();
    let connection = Stream
        .with(&[("port", i64::from(server.port()).into())])
        .unwrap();
    assert_eq!(None, connection.peer_name());
    connection.connect().unwrap();
    let peer_name = connection.peer_name();
    assert_eq!(Some(format!("127.0.0.1:{}", server.port())), peer_name);
    connection.disconnect();
    assert_eq!(peer_name, connection.peer_name());
}

#[rstest]
#[case::testSetClientIdOnResp2Connection(2)]
#[case::testSetClientIdOnResp3Connection(3)]
fn sets_the_client_id(#[case] protocol: i64) {
    let (_lock, connection) = connect!(Stream, [("protocol", protocol.into())]);
    connection.add_connect_command(Command::raw("HELLO", vals![protocol]));
    connection.connect().unwrap();
    assert!(connection.client_id().is_some());
}

#[test]
fn testConnectionDoesNotThrowsExceptionOnClientCommandFail() {
    let (_lock, connection) = connect!(Stream);
    connection.add_connect_command(Command::raw("CLIENT", vals!["FOOBAR"]));
    connection.connect().unwrap();
}

#[test]
fn testConnectionRetriesOnFailingHelloCommand() {
    let (_lock, connection) = connect!(Stream);
    connection.add_connect_command(Command::raw("HELLO", vals!["FOOBAR"]));
    connection.connect().unwrap();
    let name = connection.execute(&Command::raw("CLIENT", vals!["GETNAME"]));
    assert_same(&"predis".into(), &reply(name));
}

#[test]
fn testConnectionRetriesOnFailingHelloCommandButFailsOnAuth() {
    let (_lock, connection) = connect!(Stream, [("password", "".into())]);
    let hello = Command::raw("HELLO", vals!["FOOBAR", "AUTH", "foobar"]);
    connection.add_connect_command(hello);
    assert_throws(connection.connect(), ExceptionClass::Connection, "");
}

#[test]
fn testGetInitCommandsReturnsGivenInitCommands() {
    let connection = Stream.with(&[]).unwrap();
    connection.add_connect_command(Command::raw("HELLO", vals![3_i64]));
    assert_eq!("HELLO", connection.init_commands()[0].id());
}

#[rstest]
#[case::closed_by_the_server(true, 0, &[])]
#[case::buffered_bytes(false, 42, &[])]
#[case::unread_reply(false, 0, &["+stale\r\n", "+RESET\r\n", "+OK\r\n"])]
#[case::rest_of_a_partially_read_reply(false, 0, &["garbage\r\n"])]
#[case::reply_that_is_not_a_valid_PHP_array(false, 0, &["%1\r\n", "*0\r\n", "+value\r\n"])]
fn testReplacesDirtyPersistentStream(
    #[case] is_at_end: bool,
    #[case] unread_bytes: i64,
    #[case] replies: &[&str],
) {
    let dirty = Shared::new(MockStream::of(replies).with_state(is_at_end, unread_bytes));
    let fresh = Shared::new(MockStream::of(&["+OK\r\n"]));
    let parameters = [("persistent", true.into()), ("protocol", 3_i64.into())];
    let connection = mocked(&parameters, &[&dirty, &fresh]);
    let select = Command::raw("SELECT", vals![2_i64]);
    connection.add_connect_command(select.clone());
    connection.connect().unwrap();
    assert!(dirty.is_read());
    assert_eq!(usize::from(!replies.is_empty()), dirty.calls("write").len());
    assert_eq!(1, dirty.calls("close").len());
    assert!(is_same(
        &(Shared::clone(&fresh) as SharedStream),
        &resource(&connection)
    ));
    assert!(fresh.is_read());
    assert_eq!(vec![pipelined(&[select])], fresh.calls("write "));
    assert_eq!(fresh.calls("close"), [] as [std::string::String; 0]);
}

#[test]
fn testPersistentFalseStringIsNotPersistent() {
    let stream = Shared::new(MockStream::default());
    let connection = mocked(&[("persistent", "false".into())], &[&stream]);
    connection.connect().unwrap();
    drop(connection);
    assert_eq!(stream.calls("write"), [] as [std::string::String; 0]);
    assert_eq!(1, stream.calls("close").len());
}

#[rstest]
#[case::clean(&[], true)]
#[case::unread_reply(&["ECHO", "stale"], false)]
#[case::open_MULTI(&["MULTI"], true)]
#[case::pub_sub(&["SUBSCRIBE", "channel"], true)]
fn testPersistentConnectionStartsClean(
    #[values(2, 3)] protocol: i64,
    #[case] leftover: &[&str],
    #[case] is_reused: bool,
) {
    let name = format!("clean {protocol} {leftover:?}");
    let parameters = [
        ("persistent", true.into()),
        ("protocol", protocol.into()),
        ("conn_uid", name.into()),
    ];
    let Some((_lock, interrupted)) = client_with(&parameters, &[]) else {
        return;
    };
    let id = |client: &Client| reply(client.call("client", vals!["ID"]));
    let first = id(&interrupted);
    if let Some((command, arguments)) = leftover.split_first() {
        let arguments = arguments.iter().map(|argument| Value::from(*argument));
        let command = Command::raw(command, arguments.collect());
        interrupted.connection().write_request(&command).unwrap();
        if command.id() != "ECHO" {
            interrupted.connection().read().unwrap();
        }
    }
    let client = another_client(&parameters, &[]);
    assert_eq!(is_reused, first.identical(&id(&client)));
    let publisher = another_client(&[], &[]);
    let published = reply(publisher.call("publish", vals!["channel", "message"]));
    assert_same(&Value::Int(0), &published);
    assert_same(
        &"expected".into(),
        &reply(client.call("echo", vals!["expected"])),
    );
    client.disconnect();
}
