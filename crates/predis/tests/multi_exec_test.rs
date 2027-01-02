//! Port of tests/Predis/Transaction/MultiExecTest.php. The mock
//! connection's `executeCommand()` is upstream's `getExecuteCallback()`: a
//! server's `MULTI`/`EXEC` state, which notes the commands sent inside a
//! transaction and those sent outside one (check-and-set).
//!
//! Upstream: predis/predis tests/Predis/Transaction/MultiExecTest.php

use std::collections::VecDeque;
use std::process;
use std::sync::Mutex;

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_predis_predis::command::Command;
use php2rs_predis_predis::command::factory::{Factory, SharedFactory};
use php2rs_predis_predis::options::OptionValue;
use php2rs_predis_predis::response::Error;
use php2rs_predis_predis::transaction::MultiExec;
use php2rs_predis_predis::{
    Client, Exception, ExceptionClass, Options, Parameters, Response, Status,
};

use crate::fake_connection::FakeNode;
use crate::mock_connection::Shared;
use crate::support::{
    another_client, assert_throws, assoc, client, client_with, list, reply, vals,
};

/// The commands that the mock connection was sent: inside a transaction
/// (`$commands`) and outside one (`$cas`).
#[derive(Debug, Default)]
pub struct Log {
    pub commands: Vec<Command>,
    pub cas: Vec<Command>,
}

pub type SharedLog = Shared<Mutex<Log>>;

pub fn ids(commands: &[Command]) -> Vec<String> {
    commands
        .iter()
        .map(|command| command.id().to_owned())
        .collect()
}

pub fn queued() -> Response {
    Response::Status(Status::new("QUEUED"))
}

pub fn error(message: impl Into<String>) -> Response {
    Response::Error(Error::new(message))
}

fn ok() -> Response {
    Response::Status(Status::new("OK"))
}

/// `getExecuteCallback($expected, $commands, $cas)`: `None` for a `null`
/// reply of `EXEC`. Upstream's gives `true` where a server gives `+OK`,
/// which are equal (`==`) only in PHP.
pub fn execute_callback(
    expected: Option<Value>,
    log: &SharedLog,
) -> impl FnMut(&Command) -> Result<Response, Exception> + Send + 'static {
    let log = Shared::clone(log);
    let mut multi = false;
    let mut abort = false;
    move |command| {
        let id = command.id().to_owned();
        let mut entries = log.lock().unwrap();
        if multi || id == "MULTI" {
            entries.commands.push(command.clone());
        } else {
            entries.cas.push(command.clone());
        }
        drop(entries);
        Ok(match &*id {
            "WATCH" if multi => error(format!("ERR {id} inside MULTI is not allowed")),
            "WATCH" => ok(),
            "MULTI" if multi => error("ERR MULTI calls can not be nested"),
            "MULTI" => {
                multi = true;
                ok()
            }
            "EXEC" | "DISCARD" if !multi => error(format!("ERR {id} without MULTI")),
            "EXEC" => {
                multi = false;
                if abort {
                    let mut entries = log.lock().unwrap();
                    entries.commands.clear();
                    entries.cas.clear();
                    drop(entries);
                    abort = false;
                    return Ok(Response::Value(Value::Null));
                }
                Response::Value(expected.clone().unwrap_or_default())
            }
            "DISCARD" => {
                multi = false;
                ok()
            }
            "ECHO" => {
                let trigger = command
                    .argument(0)
                    .and_then(Value::to_php_string)
                    .map_or_default(|text| text.to_string_lossy().into_owned());
                if trigger.starts_with("ERR ") {
                    return Err(Exception::new(ExceptionClass::Server, trigger));
                }
                if trigger == "!!ABORT!!" && multi {
                    abort = true;
                }
                queued()
            }
            _ if multi => queued(),
            _ => Response::Value(Value::from("DUMMY_RESPONSE")),
        })
    }
}

/// `getMockedTransaction($callback, $txOpts, $clientOpts)`: a client over a
/// mock connection whose replies the callback gives.
pub fn mocked_client(
    callback: impl FnMut(&Command) -> Result<Response, Exception> + Send + 'static,
    options: &[(&str, Value)],
) -> Client {
    let node = FakeNode::new();
    node.set_connected();
    node.on_execute(callback);
    Client::from_connection(node.connection(), Options::new(&assoc(options)))
}

pub fn log() -> SharedLog {
    Shared::default()
}

pub fn strings(values: &[&str]) -> Vec<Response> {
    values
        .iter()
        .map(|value| Response::Value(Value::from(*value)))
        .collect()
}

/// A mock of `FactoryInterface` whose `supports()` gives these answers, in
/// order, for these commands.
#[derive(Debug)]
pub struct ScriptedFactory(pub Mutex<VecDeque<(Vec<&'static str>, bool)>>);

impl Factory for ScriptedFactory {
    fn supports(&self, command_ids: &[&str]) -> bool {
        let (expected, answer) = self
            .0
            .lock()
            .unwrap()
            .pop_front()
            .expect("one supports() too many");
        assert_eq!(expected, command_ids);
        answer
    }

    fn create(&self, command_id: &str, _arguments: Vec<Value>) -> Result<Command, Exception> {
        panic!("no command is made: {command_id}")
    }
}

pub fn client_with_factory(
    answers: Vec<(Vec<&'static str>, bool)>,
) -> (Client, Shared<ScriptedFactory>) {
    let factory = Shared::new(ScriptedFactory(Mutex::new(answers.into())));
    let commands = OptionValue::Commands(Shared::clone(&factory) as SharedFactory);
    let options = Options::default().with("commands", commands);
    (
        Client::from_connection(FakeNode::new().connection(), options),
        factory,
    )
}

#[test]
fn testThrowsExceptionOnUnsupportedMultiExecInCommandFactory() {
    let (client, factory) = client_with_factory(vec![(vec!["MULTI", "EXEC", "DISCARD"], false)]);
    let error = MultiExec::new(&client, None).unwrap_err();
    assert_eq!(ExceptionClass::NotSupported, error.class);
    assert_eq!(
        "MULTI, EXEC and DISCARD are not supported by the current command factory.",
        error.message
    );
    assert!(factory.0.lock().unwrap().is_empty());
}

#[test]
fn testThrowsExceptionOnUnsupportedWatchInCommandFactory() {
    let (client, factory) = client_with_factory(vec![
        (vec!["MULTI", "EXEC", "DISCARD"], true),
        (vec!["WATCH"], false),
    ]);
    let options = assoc(&[("options", Value::from("cas"))]);
    let mut tx = MultiExec::new(&client, Some(&options)).unwrap();
    let error = tx.watch(Value::from("foo")).unwrap_err();
    assert_eq!(ExceptionClass::NotSupported, error.class);
    assert_eq!(
        "WATCH is not supported by the current command factory.",
        error.message
    );
    assert!(factory.0.lock().unwrap().is_empty());
}

#[test]
fn testThrowsExceptionOnUnsupportedUnwatchInCommandFactory() {
    let (client, factory) = client_with_factory(vec![
        (vec!["MULTI", "EXEC", "DISCARD"], true),
        (vec!["UNWATCH"], false),
    ]);
    let options = assoc(&[("options", Value::from("cas"))]);
    let mut tx = MultiExec::new(&client, Some(&options)).unwrap();
    let error = tx.unwatch().unwrap_err();
    assert_eq!(ExceptionClass::NotSupported, error.class);
    assert_eq!(
        "UNWATCH is not supported by the current command factory.",
        error.message
    );
    assert!(factory.0.lock().unwrap().is_empty());
}

#[test]
fn testExecutionWithFluentInterface() {
    let log = log();
    let expected = list(vals!["one", "two", "three"]);
    let client = mocked_client(execute_callback(Some(expected), &log), &[]);
    let mut tx = MultiExec::new(&client, None).unwrap();
    tx.call("echo", vals!["one"]).unwrap();
    tx.call("echo", vals!["two"]).unwrap();
    tx.call("echo", vals!["three"]).unwrap();
    assert_eq!(
        Some(strings(&["one", "two", "three"])),
        tx.execute().unwrap()
    );
    let log = log.lock().unwrap();
    assert_eq!(
        vec!["MULTI", "ECHO", "ECHO", "ECHO", "EXEC"],
        ids(&log.commands)
    );
}

#[test]
fn testExecutionWithCallable() {
    let log = log();
    let expected = list(vals!["one", "two", "three"]);
    let client = mocked_client(execute_callback(Some(expected), &log), &[]);
    let mut tx = MultiExec::new(&client, None).unwrap();
    let responses = tx
        .execute_with(|tx| {
            tx.call("echo", vals!["one"])?;
            tx.call("echo", vals!["two"])?;
            tx.call("echo", vals!["three"])?;
            Ok(())
        })
        .unwrap();
    assert_eq!(Some(strings(&["one", "two", "three"])), responses);
    let log = log.lock().unwrap();
    assert_eq!(
        vec!["MULTI", "ECHO", "ECHO", "ECHO", "EXEC"],
        ids(&log.commands)
    );
}

#[test]
fn testCannotMixExecutionWithFluentInterfaceAndCallable() {
    let log = log();
    let client = mocked_client(execute_callback(None, &log), &[]);
    let mut tx = MultiExec::new(&client, None).unwrap();
    tx.call("echo", vals!["foo"]).unwrap();
    let error = tx
        .execute_with(|tx| tx.call("echo", vals!["bar"]).map(|_| ()))
        .unwrap_err();
    assert_eq!(ExceptionClass::Client, error.class);
    let log = log.lock().unwrap();
    assert_eq!(vec!["MULTI", "ECHO", "DISCARD"], ids(&log.commands));
}

#[test]
fn testEmptyTransactionDoesNotSendMultiExecCommands() {
    let log = log();
    let client = mocked_client(execute_callback(None, &log), &[]);
    let mut tx = MultiExec::new(&client, None).unwrap();
    assert_eq!(None, tx.execute_with(|_| Ok(())).unwrap());
    assert_eq!(Vec::<String>::new(), ids(&log.lock().unwrap().commands));
}

#[test]
fn testThrowsExceptionOnExecInsideTransactionBlock() {
    let log = log();
    let client = mocked_client(execute_callback(None, &log), &[]);
    let mut tx = MultiExec::new(&client, None).unwrap();
    let error = tx.execute_with(|tx| tx.exec().map(|_| ())).unwrap_err();
    assert_eq!(ExceptionClass::Client, error.class);
    assert!(
        error
            .message
            .contains("Cannot invoke \"execute\" or \"exec\" inside an active transaction context"),
        "{error:?}"
    );
}

#[test]
fn testEmptyTransactionIgnoresDiscard() {
    let log = log();
    let client = mocked_client(execute_callback(None, &log), &[]);
    let mut tx = MultiExec::new(&client, None).unwrap();
    let responses = tx.execute_with(|tx| tx.discard().map(|_| ())).unwrap();
    assert_eq!(None, responses);
    assert_eq!(Vec::<String>::new(), ids(&log.lock().unwrap().commands));
}

#[test]
fn testTransactionWithCommandsSendsDiscard() {
    let log = log();
    let client = mocked_client(execute_callback(None, &log), &[]);
    let mut tx = MultiExec::new(&client, None).unwrap();
    let responses = tx
        .execute_with(|tx| {
            tx.call("set", vals!["foo", "bar"])?;
            tx.call("get", vals!["foo"])?;
            tx.discard()?;
            Ok(())
        })
        .unwrap();
    assert_eq!(None, responses);
    let log = log.lock().unwrap();
    assert_eq!(vec!["MULTI", "SET", "GET", "DISCARD"], ids(&log.commands));
}

#[test]
fn testSendMultiOnCommandsFollowingDiscard() {
    let log = log();
    let expected = list(vals!["after DISCARD"]);
    let client = mocked_client(execute_callback(Some(expected), &log), &[]);
    let mut tx = MultiExec::new(&client, None).unwrap();
    let responses = tx
        .execute_with(|tx| {
            tx.call("echo", vals!["before DISCARD"])?;
            tx.discard()?;
            tx.call("echo", vals!["after DISCARD"])?;
            Ok(())
        })
        .unwrap();
    assert_eq!(Some(strings(&["after DISCARD"])), responses);
    let log = log.lock().unwrap();
    let expected = vec!["MULTI", "ECHO", "DISCARD", "MULTI", "ECHO", "EXEC"];
    assert_eq!(expected, ids(&log.commands));
}

#[test]
fn testThrowsExceptionOnWatchInsideMulti() {
    let log = log();
    let client = mocked_client(execute_callback(Some(list(Vec::new())), &log), &[]);
    let mut tx = MultiExec::new(&client, None).unwrap();
    tx.call("echo", vals!["foobar"]).unwrap();
    let error = tx.watch(Value::from("foo")).unwrap_err();
    assert_eq!(ExceptionClass::Client, error.class);
}

#[test]
fn testUnwatchInsideMulti() {
    let log = log();
    let expected = list(vec![Value::from("foobar"), Value::Bool(true)]);
    let client = mocked_client(execute_callback(Some(expected), &log), &[]);
    let mut tx = MultiExec::new(&client, None).unwrap();
    tx.call("echo", vals!["foobar"]).unwrap();
    tx.unwatch().unwrap();
    let expected = vec![
        Response::Value(Value::from("foobar")),
        Response::Value(Value::Bool(true)),
    ];
    assert_eq!(Some(expected), tx.execute().unwrap());
    let log = log.lock().unwrap();
    assert_eq!(vec!["MULTI", "ECHO", "UNWATCH", "EXEC"], ids(&log.commands));
}

fn watch_options(cas: bool) -> PhpArray {
    let mut options = assoc(&[("watch", list(vals!["foo", "hoge"]))]);
    if cas {
        options.insert("cas", Value::Bool(true));
    }
    options
}

#[test]
fn testAutomaticWatchInOptions() {
    let log = log();
    let expected = list(vals!["bar", "piyo"]);
    let client = mocked_client(execute_callback(Some(expected), &log), &[]);
    let options = watch_options(false);
    let mut tx = MultiExec::new(&client, Some(&options)).unwrap();
    let responses = tx
        .execute_with(|tx| {
            tx.call("get", vals!["foo"])?;
            tx.call("get", vals!["hoge"])?;
            Ok(())
        })
        .unwrap();
    assert_eq!(Some(strings(&["bar", "piyo"])), responses);
    let log = log.lock().unwrap();
    assert_eq!(vec!["WATCH"], ids(&log.cas));
    assert_eq!(
        &PhpArray::list(vals!["foo", "hoge"]),
        log.cas[0].arguments()
    );
    assert_eq!(vec!["MULTI", "GET", "GET", "EXEC"], ids(&log.commands));
}

#[test]
fn testCheckAndSetWithFluentInterface() {
    let log = log();
    let expected = list(vals!["bar", "piyo"]);
    let client = mocked_client(execute_callback(Some(expected), &log), &[]);
    let options = watch_options(true);
    let mut tx = MultiExec::new(&client, Some(&options)).unwrap();
    tx.watch(Value::from("foobar")).unwrap();
    let dummy = Some(Response::Value(Value::from("DUMMY_RESPONSE")));
    assert_eq!(dummy, tx.call("get", vals!["foo"]).unwrap());
    assert_eq!(dummy, tx.call("get", vals!["hoge"]).unwrap());
    tx.multi().unwrap();
    tx.call("get", vals!["foo"]).unwrap();
    tx.call("get", vals!["hoge"]).unwrap();
    assert_eq!(Some(strings(&["bar", "piyo"])), tx.execute().unwrap());
    let log = log.lock().unwrap();
    assert_eq!(vec!["WATCH", "WATCH", "GET", "GET"], ids(&log.cas));
    assert_eq!(vec!["MULTI", "GET", "GET", "EXEC"], ids(&log.commands));
}

#[test]
fn testCheckAndSetWithBlock() {
    let log = log();
    let expected = list(vals!["bar", "piyo"]);
    let client = mocked_client(execute_callback(Some(expected), &log), &[]);
    let options = watch_options(true);
    let mut tx = MultiExec::new(&client, Some(&options)).unwrap();
    let responses = tx
        .execute_with(|tx| {
            tx.watch(Value::from("foobar"))?;
            let response1 = tx.call("get", vals!["foo"])?;
            let response2 = tx.call("get", vals!["hoge"])?;
            let dummy = Some(Response::Value(Value::from("DUMMY_RESPONSE")));
            assert_eq!(dummy, response1);
            assert_eq!(dummy, response2);
            tx.multi()?;
            tx.call("get", vals!["foo"])?;
            tx.call("get", vals!["hoge"])?;
            Ok(())
        })
        .unwrap();
    assert_eq!(Some(strings(&["bar", "piyo"])), responses);
    let log = log.lock().unwrap();
    assert_eq!(vec!["WATCH", "WATCH", "GET", "GET"], ids(&log.cas));
    assert_eq!(vec!["MULTI", "GET", "GET", "EXEC"], ids(&log.commands));
}

#[test]
fn testCheckAndSetWithEmptyBlock() {
    let log = log();
    let client = mocked_client(execute_callback(Some(list(Vec::new())), &log), &[]);
    let options = assoc(&[("cas", Value::Bool(true))]);
    let mut tx = MultiExec::new(&client, Some(&options)).unwrap();
    tx.execute_with(|tx| tx.multi().map(|_| ())).unwrap();
    let log = log.lock().unwrap();
    assert_eq!(Vec::<String>::new(), ids(&log.cas));
    assert_eq!(vec!["MULTI", "DISCARD"], ids(&log.commands));
}

#[test]
fn testCheckAndSetWithoutExec() {
    let log = log();
    let client = mocked_client(execute_callback(Some(list(Vec::new())), &log), &[]);
    let options = assoc(&[("cas", Value::Bool(true))]);
    let mut tx = MultiExec::new(&client, Some(&options)).unwrap();
    tx.execute_with(|tx| {
        tx.call("get", vals!["foo"])?;
        tx.call("set", vals!["hoge", "piyo"])?;
        Ok(())
    })
    .unwrap();
    let log = log.lock().unwrap();
    assert_eq!(vec!["GET", "SET"], ids(&log.cas));
    assert_eq!(Vec::<String>::new(), ids(&log.commands));
}

#[test]
fn testWatchAppliesKeyPrefix() {
    let log = log();
    let callback = execute_callback(Some(list(vals!["bar"])), &log);
    let client = mocked_client(callback, &[("prefix", "prefix:".into())]);
    let options = assoc(&[("cas", Value::Bool(true))]);
    let mut tx = MultiExec::new(&client, Some(&options)).unwrap();
    let result = tx.execute_with(|tx| {
        tx.watch(list(vals!["foo", "hoge"]))?;
        tx.multi()?;
        tx.call("get", vals!["foo"]).map(|_| ())
    });
    result.unwrap();
    let log = log.lock().unwrap();
    assert_eq!(vec!["WATCH"], ids(&log.cas));
    let expected = PhpArray::list(vals!["prefix:foo", "prefix:hoge"]);
    assert_eq!(&expected, log.cas[0].arguments());
    let expected = PhpArray::list(vals!["prefix:foo"]);
    assert_eq!(&expected, log.commands[1].arguments());
}

#[test]
fn testWatchOptionAppliesKeyPrefix() {
    let log = log();
    let callback = execute_callback(Some(list(vals!["bar"])), &log);
    let client = mocked_client(callback, &[("prefix", "prefix:".into())]);
    let options = assoc(&[("watch", "foo".into())]);
    let mut tx = MultiExec::new(&client, Some(&options)).unwrap();
    let result = tx.execute_with(|tx| tx.call("get", vals!["foo"]).map(|_| ()));
    result.unwrap();
    let expected = PhpArray::list(vals!["prefix:foo"]);
    assert_eq!(&expected, log.lock().unwrap().cas[0].arguments());
}

#[test]
fn testCheckAndSetTransactionSendsUnwatchOnDiscard() {
    let log = log();
    let client = mocked_client(execute_callback(None, &log), &[]);
    let options = assoc(&[("cas", Value::Bool(true)), ("watch", "foo".into())]);
    let mut tx = MultiExec::new(&client, Some(&options)).unwrap();
    let responses = tx.execute_with(|tx| {
        tx.call("get", vals!["foo"])?;
        tx.discard().map(|_| ())
    });
    assert_eq!(None, responses.unwrap());
    let log = log.lock().unwrap();
    assert_eq!(Vec::<String>::new(), ids(&log.commands));
    assert_eq!(vec!["WATCH", "GET", "UNWATCH"], ids(&log.cas));
}

#[test]
fn testEmptyExplicitTransactionIsDiscarded() {
    let log = log();
    let client = mocked_client(execute_callback(Some(list(Vec::new())), &log), &[]);
    let mut tx = MultiExec::new(&client, None).unwrap();
    tx.execute_with(|tx| tx.multi().map(|_| ())).unwrap();
    assert_eq!(vec!["MULTI", "DISCARD"], ids(&log.lock().unwrap().commands));
}

#[test]
fn testCallbackPhpErrorDiscardsTransaction() {
    let log = log();
    let client = mocked_client(execute_callback(Some(list(Vec::new())), &log), &[]);
    let mut tx = MultiExec::new(&client, None).unwrap();
    let message = "Invalid callback argument";
    let result = tx.execute_with(|tx| {
        tx.call("set", vals!["foo", "bar"])?;
        Err(Exception::new(ExceptionClass::TypeError, message))
    });
    assert_throws(result, ExceptionClass::TypeError, message);
    let log = log.lock().unwrap();
    assert_eq!(vec!["MULTI", "SET", "DISCARD"], ids(&log.commands));
}

#[test]
fn testParsesExecRepliesWithResp3() {
    let parameters = Parameters::new(&assoc(&[("protocol", 3.into())]));
    let node = FakeNode::with_parameters(parameters);
    let member = list(vec!["member".into(), 1.0.into()]);
    let replies = list(vec![list(vec![member])]);
    node.on_execute(execute_callback(Some(replies), &log()));
    node.set_connected();
    let client = Client::from_connection(node.connection(), Options::default());
    let mut tx = MultiExec::new(&client, None).unwrap();
    tx.call("zpopmin", vals!["key"]).unwrap();
    let expected = list(vec![Value::Array(assoc(&[("member", 1.0.into())]))]);
    let responses = tx.execute().unwrap();
    assert_eq!(Some(vec![Response::Value(expected)]), responses);
}

#[test]
fn testThrowsExceptionOnAutomaticRetriesWithFluentInterface() {
    let log = log();
    let client = mocked_client(execute_callback(Some(list(Vec::new())), &log), &[]);
    let options = assoc(&[("retry", Value::Int(1))]);
    let mut tx = MultiExec::new(&client, Some(&options)).unwrap();
    tx.call("echo", vals!["message"]).unwrap();
    let error = tx.execute().unwrap_err();
    assert_eq!(ExceptionClass::Client, error.class);
    assert!(
        error
            .message
            .contains("Automatic retries are supported only when a callable block is provided"),
        "{error:?}"
    );
}

#[test]
fn testAutomaticRetryOnServerSideTransactionAbort() {
    let log = log();
    let expected = list(vals!["bar"]);
    let client = mocked_client(execute_callback(Some(expected), &log), &[]);
    let mut attempts = 2;
    let options = assoc(&[
        ("watch", list(vals!["foo", "bar"])),
        ("retry", Value::Int(attempts + 1)),
    ]);
    let mut signals = 0;
    let mut tx = MultiExec::new(&client, Some(&options)).unwrap();
    let responses = tx
        .execute_with(|tx| {
            tx.call("get", vals!["foo"])?;
            if attempts > 0 {
                attempts -= 1;
                signals += 1;
                tx.call("echo", vals!["!!ABORT!!"])?;
            }
            Ok(())
        })
        .unwrap();
    assert_eq!(2, signals);
    assert_eq!(Some(strings(&["bar"])), responses);
    let log = log.lock().unwrap();
    assert_eq!(vec!["WATCH"], ids(&log.cas));
    assert_eq!(&PhpArray::list(vals!["foo", "bar"]), log.cas[0].arguments());
    assert_eq!(vec!["MULTI", "GET", "EXEC"], ids(&log.commands));
}

#[test]
fn testThrowsExceptionOnServerSideTransactionAbort() {
    let log = log();
    let client = mocked_client(execute_callback(Some(list(Vec::new())), &log), &[]);
    let mut tx = MultiExec::new(&client, None).unwrap();
    let error = tx
        .execute_with(|tx| tx.call("echo", vals!["!!ABORT!!"]).map(|_| ()))
        .unwrap_err();
    assert_eq!(ExceptionClass::AbortedMultiExec, error.class);
}

#[test]
fn testHandlesStandardExceptionsInBlock() {
    let log = log();
    let expected = list(vec![Value::from("foobar"), Value::Bool(true)]);
    let client = mocked_client(execute_callback(Some(expected), &log), &[]);
    let mut tx = MultiExec::new(&client, None).unwrap();
    // PHP's RuntimeException: an exception that is not Predis' own.
    let result = tx.execute_with(|tx| {
        tx.call("set", vals!["foo", "bar"])?;
        tx.call("get", vals!["foo"])?;
        Err(Exception::new(ExceptionClass::UnexpectedValue, "TEST"))
    });
    assert!(result.is_err());
    let log = log.lock().unwrap();
    assert_eq!(vec!["MULTI", "SET", "GET", "DISCARD"], ids(&log.commands));
}

#[test]
fn testHandlesServerExceptionsInBlock() {
    let log = log();
    let expected = list(vec![Value::from("foobar"), Value::Bool(true)]);
    let client = mocked_client(execute_callback(Some(expected), &log), &[]);
    let mut tx = MultiExec::new(&client, None).unwrap();
    let result = tx.execute_with(|tx| {
        tx.call("set", vals!["foo", "bar"])?;
        tx.call("echo", vals!["ERR Invalid operation"])?;
        tx.call("get", vals!["foo"])?;
        Ok(())
    });
    let error = result.unwrap_err();
    assert_eq!(ExceptionClass::Server, error.class);
    tx.discard().unwrap();
    let log = log.lock().unwrap();
    assert_eq!(vec!["MULTI", "SET", "ECHO", "DISCARD"], ids(&log.commands));
}

/// `getMockedConnection()` with upstream's callback of the tests below.
fn control_callback(
    exec: Response,
    echo: Option<Response>,
) -> impl FnMut(&Command) -> Result<Response, Exception> + Send + 'static {
    move |command| {
        Ok(match command.id() {
            "MULTI" => ok(),
            "EXEC" => exec.clone(),
            "ECHO" if echo.is_some() => echo.clone().unwrap_or_else(queued),
            _ => queued(),
        })
    }
}

#[test]
fn testProperlyDiscardsTransactionAfterServerExceptionInBlock() {
    let exec = error("EXECABORT Transaction discarded because of previous errors.");
    let echo = error("ERR simulated failure on ECHO");
    let client = mocked_client(control_callback(exec, Some(echo)), &[]);
    for _ in 0..2 {
        let mut tx = MultiExec::new(&client, None).unwrap();
        tx.multi().unwrap();
        tx.call("set", vals!["foo", "bar"]).unwrap();
        let error = tx.call("echo", vals!["simulated failure"]).unwrap_err();
        assert_eq!(ExceptionClass::AbortedMultiExec, error.class);
        assert_eq!("ERR simulated failure on ECHO", error.message);
    }
}

fn exec_with_error() -> (Response, Vec<Response>) {
    let simulated = Error::new("ERR simulated error");
    let exec = list(vec![
        Value::from("before"),
        Value::new_object(simulated.clone()),
        Value::from("after"),
    ]);
    let expected = vec![
        Response::Value(Value::from("before")),
        Response::Error(simulated),
        Response::Value(Value::from("after")),
    ];
    (Response::Value(exec), expected)
}

fn echoes(tx: &mut MultiExec<'_, Client>) -> Result<Option<Vec<Response>>, Exception> {
    tx.multi()?;
    tx.call("echo", vals!["before"])?;
    tx.call("echo", vals!["ERROR PLEASE!"])?;
    tx.call("echo", vals!["after"])?;
    tx.exec()
}

#[test]
fn testExceptionsOptionTakesPrecedenceOverClientOptionsWhenFalse() {
    let (exec, expected) = exec_with_error();
    let client = mocked_client(
        control_callback(exec, None),
        &[("exceptions", Value::Bool(true))],
    );
    let options = assoc(&[("exceptions", Value::Bool(false))]);
    let mut tx = MultiExec::new(&client, Some(&options)).unwrap();
    assert_eq!(Some(expected), echoes(&mut tx).unwrap());
}

#[test]
fn testExceptionsOptionTakesPrecedenceOverClientOptionsWhenTrue() {
    let (exec, _) = exec_with_error();
    let client = mocked_client(
        control_callback(exec, None),
        &[("exceptions", Value::Bool(false))],
    );
    let options = assoc(&[("exceptions", Value::Bool(true))]);
    let mut tx = MultiExec::new(&client, Some(&options)).unwrap();
    let error = echoes(&mut tx).unwrap_err();
    assert_eq!(ExceptionClass::Server, error.class);
    assert_eq!("ERR simulated error", error.message);
}

#[test]
fn testExceptionsOptionDoesNotAffectTransactionControlCommands() {
    let exec = error("ERR simulated failure on EXEC");
    let client = mocked_client(
        control_callback(exec, None),
        &[("exceptions", Value::Bool(false))],
    );
    let mut tx = MultiExec::new(&client, None).unwrap();
    tx.multi().unwrap();
    tx.call("echo", vals!["test"]).unwrap();
    let error = tx.exec().unwrap_err();
    assert_eq!(ExceptionClass::Server, error.class);
    assert_eq!("ERR simulated failure on EXEC", error.message);
}

#[test]
fn testIntegrationHandlesStandardExceptionsInBlock() {
    let Some((_lock, client)) = client() else {
        return;
    };
    // PHP's RuntimeException.
    let error = client
        .transaction_with(None, |tx| {
            tx.call("set", vals!["foo", "bar"])?;
            Err(Exception::new(ExceptionClass::UnexpectedValue, "TEST"))
        })
        .unwrap_err();
    assert!(error.class.is_a("RuntimeException"));
    assert_eq!(Value::Int(0), reply(client.call("exists", vals!["foo"])));
}

#[test]
fn testIntegrationThrowsExceptionOnRedisErrorInBlock() {
    let Some((_lock, client)) = client() else {
        return;
    };
    let value = format!("{}", process::id());
    let error = client
        .transaction_with(None, |tx| {
            tx.call("set", vals!["foo", "bar"])?;
            tx.call("lpush", vals!["foo", "bar"])?;
            tx.call("set", vals!["foo", value.as_str()])?;
            Ok(())
        })
        .unwrap_err();
    assert!(error.class.is_a("Predis\\Response\\ErrorInterface"));
    assert_eq!(Value::from(value), reply(client.call("get", vals!["foo"])));
}

#[test]
fn testIntegrationReturnsErrorObjectOnRedisErrorInBlock() {
    let Some((_lock, client)) = client_with(&[], &[("exceptions", Value::Bool(false))]) else {
        return;
    };
    let responses = client
        .transaction_with(None, |tx| {
            tx.call("set", vals!["foo", "bar"])?;
            tx.call("lpush", vals!["foo", "bar"])?;
            tx.call("echo", vals!["foobar"])?;
            Ok(())
        })
        .unwrap()
        .unwrap();
    assert!(matches!(responses[0], Response::Status(_)), "{responses:?}");
    assert!(matches!(responses[1], Response::Error(_)), "{responses:?}");
    assert_eq!(Response::Value(Value::from("foobar")), responses[2]);
}

#[test]
fn testIntegrationSendMultiOnCommandsAfterDiscard() {
    let Some((_lock, client)) = client() else {
        return;
    };
    let responses = client
        .transaction_with(None, |tx| {
            tx.call("set", vals!["foo", "bar"])?;
            tx.discard()?;
            tx.call("set", vals!["hoge", "piyo"])?;
            Ok(())
        })
        .unwrap()
        .unwrap();
    assert_eq!(1, responses.len());
    assert_eq!(Value::Int(0), reply(client.call("exists", vals!["foo"])));
    assert_eq!(Value::Int(1), reply(client.call("exists", vals!["hoge"])));
}

#[test]
fn testIntegrationWritesOnWatchedKeysAbortTransaction() {
    let Some((_lock, client1)) = client() else {
        return;
    };
    let client2 = another_client(&[], &[]);
    let options = assoc(&[("watch", Value::from("sentinel"))]);
    let error = client1
        .transaction_with(Some(&options), |tx| {
            tx.call("set", vals!["sentinel", "client1"])?;
            tx.call("get", vals!["sentinel"])?;
            client2.call("set", vals!["sentinel", "client2"])?;
            Ok(())
        })
        .unwrap_err();
    assert_eq!(ExceptionClass::AbortedMultiExec, error.class);
    assert_eq!(
        Value::from("client2"),
        reply(client1.call("get", vals!["sentinel"]))
    );
}

#[test]
fn testIntegrationCheckAndSetWithDiscardAndRetry() {
    let Some((_lock, client)) = client() else {
        return;
    };
    reply(client.call("set", vals!["foo", "bar"]));
    let options = assoc(&[("watch", Value::from("foo")), ("cas", Value::Bool(true))]);
    let responses = client
        .transaction_with(Some(&options), |tx| {
            tx.watch(Value::from("foobar"))?;
            let foo = tx
                .call("get", vals!["foo"])?
                .map_or_default(Response::into_value);
            tx.multi()?;
            tx.call("set", vec![Value::from("foobar"), foo])?;
            tx.discard()?;
            tx.call("mget", vals!["foo", "foobar"])?;
            Ok(())
        })
        .unwrap();
    let expected = vec![Response::Value(list(vec![Value::from("bar"), Value::Null]))];
    assert_eq!(Some(expected), responses);

    let mut hijack = true;
    let client2 = another_client(&[], &[]);
    reply(client.call("set", vals!["foo", "bar"]));
    let mut options = options;
    options.insert("retry", Value::Int(1));
    let responses = client
        .transaction_with(Some(&options), |tx| {
            let foo = tx
                .call("get", vals!["foo"])?
                .map_or_default(Response::into_value);
            tx.multi()?;
            tx.call("set", vec![Value::from("foobar"), foo])?;
            tx.discard()?;
            if hijack {
                hijack = false;
                client2.call("set", vals!["foo", "hijacked!"])?;
            }
            tx.call("mget", vals!["foo", "foobar"])?;
            Ok(())
        })
        .unwrap();
    let expected = vec![Response::Value(list(vec![
        Value::from("hijacked!"),
        Value::Null,
    ]))];
    assert_eq!(Some(expected), responses);
}
