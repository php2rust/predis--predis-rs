//! The mock objects of upstream's connection tests: nodes and a factory
//! that follow a script, the events that PHP recorded.
//!
//! Upstream: none

use std::collections::VecDeque;
use std::fmt;
use std::sync::{Arc, Mutex, Weak};

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, ops};
use php2rs_predis_predis::command::Command;
use php2rs_predis_predis::connection::{
    Connection, FactoryInterface, Initializer, NodeConnection, SharedNode, SharedStream,
};
use php2rs_predis_predis::parameters::Parameters;
use php2rs_predis_predis::response::Error;
use php2rs_predis_predis::retry::{EqualBackoff, ExponentialBackoff, NoBackoff, Retry};
use php2rs_predis_predis::{Exception, ExceptionClass, Response, Status};

use crate::recording::{array, decoded, member, text};

#[expect(
    clippy::disallowed_types,
    reason = "the nodes, the factory and the picker of a test read one script"
)]
pub type Shared<T> = Arc<T>;

/// What the aggregate is expected to do during a call.
#[derive(Debug, Default)]
pub struct Script {
    pub nodes: Vec<SharedNode>,
    pub events: VecDeque<PhpArray>,
    /// The first thing that it did otherwise.
    problem: Option<String>,
}

pub type SharedScript = Shared<Mutex<Script>>;

impl Script {
    /// Whether the aggregate did all of it, and nothing else.
    pub fn finish(&self) -> Result<(), String> {
        if let Some(problem) = &self.problem {
            return Err(problem.clone());
        }
        self.events.front().map_or(Ok(()), |event| {
            Err(format!("it does not do {}", json(event)))
        })
    }
}

/// Takes the next event, which has to be one that `is_expected` accepts.
pub fn next(
    script: &SharedScript,
    actual: impl fmt::Display,
    is_expected: impl FnOnce(&PhpArray) -> bool,
) -> Result<PhpArray, Exception> {
    let mut script = script.lock().unwrap();
    let event = script.events.pop_front();
    if let Some(event) = &event
        && is_expected(event)
    {
        return Ok(event.clone());
    }
    let expected = event.map_or_else(|| "nothing".to_owned(), |event| json(&event));
    let problem = format!("expected {expected}, got {actual}");
    script.problem.get_or_insert_with(|| problem.clone());
    drop(script);
    Err(Exception::new(ExceptionClass::Error, problem))
}

/// A recorded object, for a message.
pub fn json(value: &PhpArray) -> String {
    let entries = value.iter().map(|(key, value)| {
        let value = value.as_array().map_or_else(|| format!("{value:?}"), json);
        format!("{}: {value}", String::from_utf8_lossy(&key.bytes()))
    });
    format!("{{{}}}", entries.collect::<Vec<_>>().join(", "))
}

/// A number of a recorded object, such as that of a `node`.
pub fn index(value: &PhpArray, name: &str) -> Option<usize> {
    let index = member(value, name).map(ops::to_int)?;
    Some(usize::try_from(index).unwrap())
}

/// `{"$name": $value}`, as the recorder writes what is not a plain value.
pub fn described(name: &str, value: Value) -> Value {
    let mut array = PhpArray::new();
    array.insert(name, value);
    Value::Array(array)
}

/// A recorded value with its arrays as PHP has them; nodes and the like
/// stay as they are described.
pub fn plain(value: &Value) -> Value {
    let Value::Array(json) = value else {
        return value.clone();
    };
    if json.is_list() {
        return Value::Array(PhpArray::list(json.values().map(plain)));
    }
    if let Some(entries) = member(json, "map") {
        let entries = array(entries).values().map(|entry| {
            let (_, key) = array(entry).first().unwrap();
            let (_, value) = array(entry).last().unwrap();
            (Key::from_value(key).unwrap(), plain(value))
        });
        return Value::Array(entries.collect());
    }
    if let Some(runs) = member(json, "runs") {
        let entries = array(runs).values().flat_map(|run| {
            let part = |index| array(run).get(&Key::Int(index)).unwrap();
            let keys = ops::to_int(part(0))..=ops::to_int(part(1));
            keys.map(move |key| (Key::Int(key), part(2).clone()))
        });
        return Value::Array(entries.collect());
    }
    if let Some(parameters) = member(json, "parameters") {
        return described("parameters", plain(parameters));
    }
    if member(json, "retry").is_some() {
        return Value::new_object(retry(json));
    }
    value.clone()
}

/// A recorded `Retry` object.
fn retry(json: &PhpArray) -> Retry {
    let retries = ops::to_int(member(json, "retry").unwrap());
    let arguments: Vec<_> = array(member(json, "arguments").unwrap()).values().collect();
    match &*text(json, "strategy") {
        "NoBackoff" => Retry::new(NoBackoff, retries),
        "EqualBackoff" => Retry::new(EqualBackoff::new(ops::to_int(arguments[0])), retries),
        "ExponentialBackoff" => {
            let (base, cap) = (ops::to_int(arguments[0]), ops::to_int(arguments[1]));
            let strategy = ExponentialBackoff::new(base, cap, arguments[2].is_truthy());
            Retry::new(strategy, retries)
        }
        other => panic!("no strategy {other}"),
    }
}

/// `$a === $b`, where two `Retry` objects are the same when they do the
/// same.
pub fn is_identical(a: &Value, b: &Value) -> bool {
    if let (Value::Array(a), Value::Array(b)) = (a, b) {
        let mut pairs = a.iter().zip(b.iter());
        return a.len() == b.len()
            && pairs.all(|((key, a), (other, b))| key == other && is_identical(a, b));
    }
    let retry = |value: &Value| {
        let retry = value.as_object()?.downcast_ref::<Retry>()?;
        let strategy = retry.strategy();
        Some((
            retry.retries(),
            [0, 1, 5].map(|count| strategy.compute(count)),
        ))
    };
    match (retry(a), retry(b)) {
        (Some(a), Some(b)) => a == b,
        _ => a.identical(b),
    }
}

/// Parameters as the recorder writes them: a `retry` that was not given is
/// left out.
pub fn describe_parameters(parameters: &Parameters) -> Value {
    let mut all = parameters.to_array().clone();
    if parameters.is_retry_disabled() {
        all.remove(&Key::from("retry"));
    }
    described("parameters", Value::Array(all))
}

/// The outcome of an event.
fn outcome(script: &SharedScript, event: &PhpArray) -> Result<Value, Exception> {
    let Some(thrown) = member(event, "throws").map(array) else {
        return Ok(member(event, "returns").unwrap().clone());
    };
    let name = text(thrown, "class");
    let mut classes = [
        ExceptionClass::Connection,
        ExceptionClass::StreamInit,
        ExceptionClass::Runtime,
        ExceptionClass::Server,
        ExceptionClass::Client,
    ]
    .into_iter();
    let class = classes.find(|class| class.name() == name);
    let mut exception = Exception::new(class.unwrap(), text(thrown, "message"));
    let node = index(thrown, "node");
    exception.connection = node.map(|node| SharedNode::clone(&script.lock().unwrap().nodes[node]));
    Err(exception)
}

/// A recorded reply.
fn reply(value: &Value) -> Response {
    let object = |name| {
        let array = value.as_array();
        array.filter(|array| member(array, name).is_some())
    };
    if let Some(error) = object("error") {
        return Response::Error(Error::new(text(error, "error")));
    }
    if let Some(status) = object("status") {
        return Response::Status(Status::new(text(status, "status")));
    }
    Response::Value(decoded(value))
}

/// The mock object of a node.
#[derive(Debug)]
struct MockNode {
    index: usize,
    parameters: Parameters,
    script: SharedScript,
    this: Weak<Self>,
}

/// The nodes of a test, by their parameters.
pub fn nodes(
    script: &SharedScript,
    parameters: impl Iterator<Item = Parameters>,
) -> Vec<SharedNode> {
    let nodes = parameters.enumerate().map(|(index, parameters)| {
        let node = |this: &Weak<MockNode>| MockNode {
            index,
            parameters,
            script: Shared::clone(script),
            this: Weak::clone(this),
        };
        Shared::new_cyclic(node) as SharedNode
    });
    nodes.collect()
}

impl MockNode {
    fn called(&self, method: &str, command: Option<&Command>) -> Result<Value, Exception> {
        self.called_with(method, command, None)
    }

    fn called_with(
        &self,
        method: &str,
        command: Option<&Command>,
        buffer: Option<&[u8]>,
    ) -> Result<Value, Exception> {
        let text_of_buffer = buffer.map(String::from_utf8_lossy);
        let actual = format!(
            "{method}({command:?}{text_of_buffer:?}) on node {}",
            self.index
        );
        let event = next(&self.script, actual, |event| {
            let with = array(member(event, "with").unwrap());
            let is_same_command = match (with.first(), command) {
                (None, None) => buffer.is_none(),
                (Some((_, expected)), None) => {
                    let expected = expected.as_string();
                    expected.is_some_and(|expected| Some(expected.as_bytes()) == buffer)
                }
                (Some((_, expected)), Some(command)) => {
                    let expected = array(expected);
                    if member(expected, "command").unwrap().is_null() {
                        // A mock object of CommandInterface.
                        command.id().is_empty()
                    } else {
                        let arguments = decoded(member(expected, "arguments").unwrap());
                        text(expected, "command") == command.id()
                            && arguments.identical(&Value::Array(command.arguments().clone()))
                    }
                }
                (None, Some(_)) => false,
            };
            index(event, "node") == Some(self.index)
                && text(event, "call") == method
                && is_same_command
        })?;
        outcome(&self.script, &event)
    }
}

impl Connection for MockNode {
    fn connect(&self) -> Result<(), Exception> {
        self.called("connect", None).map(|_| ())
    }

    fn disconnect(&self) {
        // The script keeps what went wrong.
        let _ = self.called("disconnect", None);
    }

    fn is_connected(&self) -> bool {
        let is_connected = self.called("isConnected", None);
        is_connected.is_ok_and(|value| value.is_truthy())
    }

    fn write_request(&self, command: &Command) -> Result<(), Exception> {
        self.called("writeRequest", Some(command)).map(|_| ())
    }

    fn read_response(&self, command: &Command) -> Result<Response, Exception> {
        let value = self.called("readResponse", Some(command))?;
        Ok(reply(&value))
    }

    fn execute(&self, command: &Command) -> Result<Response, Exception> {
        let value = self.called("executeCommand", Some(command))?;
        Ok(reply(&value))
    }

    fn write(&self, buffer: &[u8]) -> Result<(), Exception> {
        self.called_with("write", None, Some(buffer)).map(|_| ())
    }

    fn read(&self) -> Result<Response, Exception> {
        self.called("read", None).map(|value| reply(&value))
    }

    fn connection_parameters(&self) -> Option<Parameters> {
        Some(self.parameters.clone())
    }

    fn as_node(&self) -> Option<&dyn NodeConnection> {
        Some(self)
    }
}

impl NodeConnection for MockNode {
    fn shared(&self) -> Option<SharedNode> {
        self.this.upgrade().map(|node| node as SharedNode)
    }

    fn parameters(&self) -> &Parameters {
        &self.parameters
    }

    fn add_connect_command(&self, _command: Command) {
        unreachable!("only a factory adds connect commands")
    }

    fn has_data_to_read(&self) -> bool {
        let has_data = self.called("hasDataToRead", None);
        has_data.is_ok_and(|value| value.is_truthy())
    }

    fn resource(&self) -> Result<Option<SharedStream>, Exception> {
        Ok(None)
    }
}

/// The factory of a test, which gives the nodes that PHP's gave.
#[derive(Debug)]
pub struct MockFactory(pub SharedScript);

impl MockFactory {
    fn made(&self, with: &Value) -> Result<SharedNode, Exception> {
        let event = next(&self.0, format!("create({with:?})"), |event| {
            let (_, expected) = array(member(event, "with").unwrap()).first().unwrap();
            member(event, "factory").is_some() && is_identical(&plain(expected), with)
        })?;
        let node = outcome(&self.0, &event)?;
        let node = index(array(&node), "node").unwrap();
        Ok(SharedNode::clone(&self.0.lock().unwrap().nodes[node]))
    }
}

impl FactoryInterface for MockFactory {
    fn define(&mut self, _scheme: &str, _initializer: Initializer) {
        unreachable!("an aggregate defines no scheme")
    }

    fn undefine(&mut self, _scheme: &str) {
        unreachable!("an aggregate defines no scheme")
    }

    fn create(&self, parameters: &Value) -> Result<SharedNode, Exception> {
        self.made(parameters)
    }

    fn create_with(&self, parameters: Parameters) -> Result<SharedNode, Exception> {
        self.made(&describe_parameters(&parameters))
    }
}
