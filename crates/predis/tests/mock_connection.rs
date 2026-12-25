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
    Connection, FactoryInterface, Initializer, NodeConnection, Resource, SharedNode,
};
use php2rs_predis_predis::parameters::Parameters;
use php2rs_predis_predis::response::Error;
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
    value.clone()
}

/// The outcome of an event.
fn outcome(script: &SharedScript, event: &PhpArray) -> Result<Value, Exception> {
    let Some(thrown) = member(event, "throws").map(array) else {
        return Ok(member(event, "returns").unwrap().clone());
    };
    let name = text(thrown, "class");
    let mut classes = [
        ExceptionClass::Connection,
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
        let actual = format!("{method}({command:?}) on node {}", self.index);
        let event = next(&self.script, actual, |event| {
            let with = array(member(event, "with").unwrap());
            let is_same_command = match (with.first(), command) {
                (None, None) => true,
                (Some((_, expected)), Some(command)) => {
                    let expected = array(expected);
                    let arguments = decoded(member(expected, "arguments").unwrap());
                    text(expected, "command") == command.id()
                        && arguments.identical(&Value::Array(command.arguments().clone()))
                }
                _ => false,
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

    fn read(&self) -> Result<Response, Exception> {
        unreachable!("an aggregate does not read from its nodes")
    }

    fn resource(&self) -> Result<Option<Resource>, Exception> {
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
            member(event, "factory").is_some() && plain(expected).identical(with)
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
        let parameters = Value::Array(parameters.to_array().clone());
        self.made(&described("parameters", parameters))
    }
}
