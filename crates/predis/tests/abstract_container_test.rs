//! Port of tests/Predis/Command/Redis/Container/AbstractContainerTest.php.
//!
//! Upstream: predis/predis tests/Predis/Command/Redis/Container/AbstractContainerTest.php

use std::cell::RefCell;

use php2rs_compatibility_tools::value::Value;
use php2rs_predis_predis::command::container::Container;
use php2rs_predis_predis::{
    Client, ClientInterface, Command, Exception, Options, Response, SharedConnection,
};

use crate::support::{assert_same, list, vals};

/// A mock of `ClientInterface` that keeps what it was asked.
#[derive(Debug)]
pub struct MockClient {
    created: RefCell<Vec<(String, Vec<Value>)>>,
    executed: RefCell<Vec<Command>>,
    client: Client,
}

impl Default for MockClient {
    fn default() -> Self {
        Self {
            created: RefCell::default(),
            executed: RefCell::default(),
            client: Client::new(&Value::Null, &Value::Null).unwrap(),
        }
    }
}

impl ClientInterface for MockClient {
    fn create_command(
        &self,
        command_id: &str,
        arguments: Vec<Value>,
    ) -> Result<Command, Exception> {
        self.created
            .borrow_mut()
            .push((command_id.to_owned(), arguments));
        Ok(Command::raw("mock", Vec::new()))
    }

    fn execute_command(&self, command: &Command) -> Result<Response, Exception> {
        self.executed.borrow_mut().push(command.clone());
        Ok(Response::Value(list(vals!["value"])))
    }

    fn options(&self) -> &Options {
        self.client.options()
    }

    fn connection(&self) -> &SharedConnection {
        self.client.connection()
    }
}

fn container(client: &MockClient) -> Container<'_, MockClient> {
    Container::new(client, "AbstractContainer@anonymous", "test")
}

#[test]
fn testGetContainerId() {
    let client = MockClient::default();
    assert_eq!("test", container(&client).command_id());
}

#[test]
fn testCallReturnsValidCommandResponse() {
    let client = MockClient::default();
    let arguments = list(vals!["arg1", "arg2"]);
    let response = container(&client)
        .call("test", vec![arguments.clone()])
        .unwrap();
    assert_same(&list(vals!["value"]), &response.to_value());

    let created = client.created.borrow();
    let [(command_id, given)] = created.as_slice() else {
        panic!("one command is created: {created:?}");
    };
    assert_eq!("test", command_id);
    assert_same(
        &list(vec![Value::from("TEST"), arguments]),
        &list(given.clone()),
    );
    assert_eq!(
        [Command::raw("mock", Vec::new())],
        client.executed.borrow().as_slice()
    );
}
