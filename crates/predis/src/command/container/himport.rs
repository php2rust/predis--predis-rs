//! Port of the container of `HIMPORT`: it remembers the field names of the
//! fieldsets, and prepares them again for a connection that lost them.
//!
//! Upstream: predis/predis src/Command/Container/HIMPORT.php

use php2rs_compatibility_tools::value::{PhpArray, Value, ops};

use crate::client::ClientInterface;
use crate::command::Command;
use crate::connection::{NodeConnection, SharedNode};
use crate::exception::{Exception, ExceptionClass};
use crate::options::Options;
use crate::parameters::string_of;
use crate::response::{Error, Response, Status};

const NO_SUCH_FIELDSET: &str = "no such fieldset";
const SESSION_KEY_PREFIX: &str = "himport:";

/// `Predis\Command\Container\HIMPORT`.
#[derive(Debug)]
pub struct Himport<'a, C: ?Sized> {
    client: &'a C,
}

/// `sessionKey($fieldset)`.
fn session_key(fieldset: &str) -> String {
    format!("{SESSION_KEY_PREFIX}{fieldset}")
}

/// `firstError($results)`.
fn first_error(results: &[(SharedNode, Response)]) -> Option<Error> {
    results.iter().find_map(|(_, response)| match response {
        Response::Error(error) => Some(error.clone()),
        _ => None,
    })
}

/// The largest number of fieldsets that a server discarded.
fn removed(results: &[(SharedNode, Response)]) -> Response {
    let counts = results
        .iter()
        .map(|(_, response)| ops::to_int(&response.clone().into_value()));
    Response::Value(Value::Int(counts.fold(0, i64::max)))
}

impl<'a, C: ClientInterface + ?Sized> Himport<'a, C> {
    /// `new HIMPORT($client)`.
    pub const fn new(client: &'a C) -> Self {
        Self { client }
    }

    /// `$container->$method(...$arguments)`; PHP does not read the case of
    /// a method's name. Another name is a subcommand that is only sent.
    pub(super) fn call(
        &self,
        method: &str,
        arguments: &[Value],
    ) -> Option<Result<Response, Exception>> {
        let array = |position: usize| match arguments.get(position) {
            Some(Value::Array(array)) => Ok(array),
            other => Err(wrong_argument(method, position, "array", other)),
        };
        let string = |position: usize| match arguments.get(position) {
            None | Some(Value::Null | Value::Array(_)) => Err(wrong_argument(
                method,
                position,
                "string",
                arguments.get(position),
            )),
            Some(value) => Ok(string_of(value)),
        };
        Some(match &*method.to_ascii_lowercase() {
            "prepare" => string(0).and_then(|fieldset| self.prepare(&fieldset, array(1)?)),
            "set" => string(0).and_then(|key| self.set(&key, &string(1)?, array(2)?)),
            "discard" => string(0).and_then(|fieldset| self.discard(&fieldset)),
            "discardall" => self.discard_all(),
            _ => return None,
        })
    }

    fn create(&self, arguments: Vec<Value>) -> Result<Command, Exception> {
        self.client.create_command("HIMPORT", arguments)
    }

    /// `prepare($fieldset, $fields)`, on each master of a cluster.
    ///
    /// # Errors
    ///
    /// An `InvalidArgumentException` without fields, or what the command
    /// throws.
    pub fn prepare(&self, fieldset: &str, fields: &PhpArray) -> Result<Response, Exception> {
        if fields.is_empty() {
            return Err(Exception::new(
                ExceptionClass::InvalidArgument,
                "HIMPORT PREPARE requires a non-empty list of fields.",
            ));
        }
        let command = self.prepare_command(fieldset, fields)?;
        let registry = self.options().himport()?.registry();
        let key = session_key(fieldset);
        if self.client.connection().is_cluster() {
            let results = self.fan_out(&command)?;
            if let Some(error) = first_error(&results) {
                return self.surface_error(error);
            }
            registry.set(fieldset.as_bytes(), fields);
            for (node, _) in results {
                node.add_session_command(&key, command.clone());
            }
            return Ok(Response::Status(Status::get("OK")));
        }
        let response = self.client.execute_command(&command)?;
        if !matches!(response, Response::Error(_)) {
            registry.set(fieldset.as_bytes(), fields);
            self.with_node(&command, |node| {
                node.add_session_command(&key, command.clone());
                Ok(())
            })?;
        }
        Ok(response)
    }

    fn prepare_command(&self, fieldset: &str, fields: &PhpArray) -> Result<Command, Exception> {
        self.create(vec![
            Value::from("PREPARE"),
            Value::from(fieldset),
            Value::Array(fields.clone()),
        ])
    }

    /// `set($key, $fieldset, $values)`: a server that does not have the
    /// fieldset gets it again when the connection has the parameter
    /// `retry`.
    ///
    /// # Errors
    ///
    /// An `InvalidArgumentException` without values, a
    /// `FieldsetNotPreparedException`, or what the command throws.
    pub fn set(&self, key: &str, fieldset: &str, values: &PhpArray) -> Result<Response, Exception> {
        if values.is_empty() {
            return Err(Exception::new(
                ExceptionClass::InvalidArgument,
                "HIMPORT SET requires a non-empty list of values.",
            ));
        }
        let command = self.create(vec![
            Value::from("SET"),
            Value::from(key),
            Value::from(fieldset),
            Value::Array(values.clone()),
        ])?;
        let parameters = self.client.connection().connection_parameters();
        let retry = parameters
            .as_ref()
            .and_then(|parameters| parameters.retry());
        let result = match retry {
            None => self.execute_set(&command, fieldset),
            Some(retry) => {
                let class = ExceptionClass::FieldsetNotPrepared;
                retry.update_catchable_exceptions(&[class.name()]);
                retry.call_with_retry(
                    || self.execute_set(&command, fieldset),
                    |exception| {
                        if exception.class != class {
                            return Err(exception.clone());
                        }
                        self.reprepare(&command, fieldset)
                    },
                )
            }
        };
        match result {
            Err(exception)
                if exception.class == ExceptionClass::FieldsetNotPrepared
                    && !self.options().exceptions() =>
            {
                Ok(Response::Error(exception.to_error_response()))
            }
            result => result,
        }
    }

    /// `discard($fieldset)`.
    ///
    /// # Errors
    ///
    /// What the command throws.
    pub fn discard(&self, fieldset: &str) -> Result<Response, Exception> {
        let command = self.create(vec![Value::from("DISCARD"), Value::from(fieldset)])?;
        let key = session_key(fieldset);
        self.discard_with(
            &command,
            |options| {
                options
                    .himport()
                    .map(|options| options.registry().remove(fieldset.as_bytes()))
            },
            |node| node.remove_session_command(&key),
        )
    }

    /// `discardAll()`.
    ///
    /// # Errors
    ///
    /// What the command throws.
    pub fn discard_all(&self) -> Result<Response, Exception> {
        let command = self.create(vec![Value::from("DISCARDALL")])?;
        self.discard_with(
            &command,
            |options| options.himport().map(|options| options.registry().clear()),
            |node| node.remove_session_commands_by_prefix(SESSION_KEY_PREFIX),
        )
    }

    /// What `discard()` and `discardAll()` have in common.
    fn discard_with(
        &self,
        command: &Command,
        forget: impl Fn(&Options) -> Result<(), Exception>,
        unpin: impl Fn(&dyn NodeConnection),
    ) -> Result<Response, Exception> {
        if self.client.connection().is_cluster() {
            let results = self.fan_out(command)?;
            if let Some(error) = first_error(&results) {
                return self.surface_error(error);
            }
            forget(self.options())?;
            for (node, _) in &results {
                unpin(&**node);
            }
            return Ok(removed(&results));
        }
        let response = self.client.execute_command(command)?;
        if !matches!(response, Response::Error(_)) {
            forget(self.options())?;
            self.with_node(command, |node| {
                unpin(node);
                Ok(())
            })?;
        }
        Ok(response)
    }

    /// `executeSet($command, $fieldset)`.
    fn execute_set(&self, command: &Command, fieldset: &str) -> Result<Response, Exception> {
        let result = self.client.execute_command(command);
        let message = match &result {
            Err(exception) if exception.class.is_a(ExceptionClass::Server.name()) => {
                exception.message.as_str()
            }
            Ok(Response::Error(error)) => error.message(),
            _ => return result,
        };
        if self.can_recover(message, fieldset)? {
            let class = ExceptionClass::FieldsetNotPrepared;
            return Err(Exception::new(class, message));
        }
        result
    }

    /// `reprepare($setCommand, $fieldset)`.
    fn reprepare(&self, set_command: &Command, fieldset: &str) -> Result<(), Exception> {
        let fields = self
            .options()
            .himport()?
            .registry()
            .get(fieldset.as_bytes());
        let prepare = self.prepare_command(fieldset, &fields.unwrap_or_default())?;
        self.with_node(set_command, |node| {
            if let Response::Error(error) = node.execute(&prepare)? {
                let class = ExceptionClass::FieldsetNotPrepared;
                return Err(Exception::new(class, error.message()));
            }
            node.add_session_command(&session_key(fieldset), prepare.clone());
            Ok(())
        })
    }

    /// `canRecover($message, $fieldset)`.
    fn can_recover(&self, message: &str, fieldset: &str) -> Result<bool, Exception> {
        if !message.to_ascii_lowercase().contains(NO_SUCH_FIELDSET) {
            return Ok(false);
        }
        let options = self.options().himport()?;
        let is_known = options.registry().has(fieldset.as_bytes());
        Ok(options.is_auto_prepare_enabled() && is_known)
    }

    /// `fanOut($cluster, $command)`: the reply of each master.
    fn fan_out(&self, command: &Command) -> Result<Vec<(SharedNode, Response)>, Exception> {
        let connection = self.client.connection();
        let nodes = match connection.as_cluster() {
            Some(cluster) => cluster.nodes()?,
            None => Vec::new(),
        };
        if nodes.is_empty() {
            return Err(Exception::new(
                ExceptionClass::NotSupported,
                "HIMPORT could not fan out: the cluster connection reported no master shards.",
            ));
        }
        let execute = |node: SharedNode| {
            let response = node.execute(command)?;
            Ok((node, response))
        };
        nodes.into_iter().map(execute).collect()
    }

    /// `surfaceError($error)`.
    fn surface_error(&self, error: Error) -> Result<Response, Exception> {
        if self.options().exceptions() {
            return Err(Exception::new(ExceptionClass::Server, error.message()));
        }
        Ok(Response::Error(error))
    }

    /// `resolveNode($command)`: gives `operation` the server of the
    /// command.
    fn with_node(
        &self,
        command: &Command,
        operation: impl FnOnce(&dyn NodeConnection) -> Result<(), Exception>,
    ) -> Result<(), Exception> {
        let connection = self.client.connection();
        if let Some(aggregate) = connection.as_aggregate() {
            return operation(&*aggregate.connection_by_command(command)?);
        }
        connection.as_node().map_or(Ok(()), operation)
    }

    fn options(&self) -> &'a Options {
        self.client.options()
    }
}

/// The error of PHP for an argument that is missing or of another type.
fn wrong_argument(
    method: &str,
    position: usize,
    expected: &str,
    given: Option<&Value>,
) -> Exception {
    let number = position + 1;
    let class = "Predis\\Command\\Container\\HIMPORT";
    let name = method.to_ascii_lowercase();
    let message = given.map_or_else(
        || format!("Too few arguments to function {class}::{name}(), {position} passed"),
        |given| {
            let given = given.value_name();
            format!(
                "{class}::{name}(): Argument #{number} must be of type {expected}, {given} given"
            )
        },
    );
    Exception::new(ExceptionClass::TypeError, message)
}
