//! Port of Predis\Connection\CompositeStreamConnection: a stream connection
//! whose protocol is an object of its own.
//!
//! Upstream: predis/predis src/Connection/CompositeStreamConnection.php

use std::sync;

use crate::command::Command;
use crate::connection::stream::{
    self, Exchange, NO_BYTES, NO_LINE, Stream, connection_error, with_socket,
};
use crate::connection::{CompositeConnection, Connection, NodeConnection, Resource, SharedNode};
use crate::exception::{Exception, ExceptionClass};
use crate::parameters::Parameters;
use crate::protocol::{ProtocolProcessor, SharedProtocol, text};
use crate::response::Response;

/// `Predis\Connection\CompositeStreamConnection`.
#[derive(Debug)]
pub struct CompositeStreamConnection {
    stream: Stream,
    protocol: SharedProtocol,
}

#[expect(
    clippy::disallowed_types,
    reason = "the handle that an exception of the connection gives back"
)]
type Handle<T> = sync::Arc<T>;

impl CompositeStreamConnection {
    /// `new CompositeStreamConnection($parameters, $protocol)`, without
    /// connecting; the protocol is by default [`text::ProtocolProcessor`].
    ///
    /// # Errors
    ///
    /// An `InvalidArgumentException` for a scheme that is not one of a
    /// stream.
    pub fn new(
        parameters: Parameters,
        protocol: Option<SharedProtocol>,
    ) -> Result<Handle<Self>, Exception> {
        Stream::assert_parameters(&parameters)?;
        let protocol = protocol.unwrap_or_else(|| Handle::new(text::ProtocolProcessor::new()));
        Ok(Handle::new_cyclic(|this: &sync::Weak<Self>| Self {
            stream: Stream::new(this.clone(), parameters),
            protocol,
        }))
    }
}

impl Exchange for CompositeStreamConnection {
    fn stream(&self) -> &Stream {
        &self.stream
    }

    fn send(&self, command: &Command) -> Result<(), Exception> {
        self.protocol.write(self, command)
    }

    fn receive(&self) -> Result<Response, Exception> {
        self.protocol.read(self)
    }
}

impl Connection for CompositeStreamConnection {
    fn connect(&self) -> Result<(), Exception> {
        let _turn = self.stream.turn();
        stream::connect(self)
    }

    fn disconnect(&self) {
        self.stream.disconnect();
    }

    fn is_connected(&self) -> bool {
        self.stream.is_connected()
    }

    fn write_request(&self, command: &Command) -> Result<(), Exception> {
        self.send(command)
    }

    fn read_response(&self, _command: &Command) -> Result<Response, Exception> {
        self.receive()
    }

    fn execute(&self, command: &Command) -> Result<Response, Exception> {
        stream::execute(self, command)
    }

    fn class(&self) -> &'static str {
        "Predis\\Connection\\CompositeStreamConnection"
    }

    fn as_node(&self) -> Option<&dyn NodeConnection> {
        Some(self)
    }
}

impl NodeConnection for CompositeStreamConnection {
    fn shared(&self) -> Option<SharedNode> {
        self.stream.shared()
    }

    fn begin_turn(&self) {
        self.stream.begin_turn();
    }

    fn end_turn(&self) {
        self.stream.end_turn();
    }

    fn parameters(&self) -> &Parameters {
        self.stream.parameters()
    }

    fn add_connect_command(&self, command: Command) {
        self.stream.add_connect_command(command);
    }

    fn init_commands(&self) -> Vec<Command> {
        self.stream.init_commands()
    }

    fn read(&self) -> Result<Response, Exception> {
        self.receive()
    }

    fn resource(&self) -> Result<Option<Resource>, Exception> {
        let _turn = self.stream.turn();
        stream::resource(self).map(Some)
    }
}

impl CompositeConnection for CompositeStreamConnection {
    fn protocol(&self) -> &dyn ProtocolProcessor {
        &*self.protocol
    }

    fn write_buffer(&self, buffer: &[u8]) -> Result<(), Exception> {
        stream::write(self, buffer)
    }

    fn read_buffer(&self, length: i64) -> Result<Vec<u8>, Exception> {
        let length = usize::try_from(length).ok().filter(|length| *length > 0);
        let Some(length) = length else {
            return Err(Exception::new(
                ExceptionClass::InvalidArgument,
                "Length parameter must be greater than 0.",
            ));
        };
        let data = with_socket(self, |socket| socket.exactly(length))?;
        data.flatten()
            .ok_or_else(|| connection_error(self, NO_BYTES))
    }

    /// A line that the server has not ended is read on, across the `\n`s in
    /// it.
    fn read_line(&self) -> Result<Vec<u8>, Exception> {
        let line = with_socket(self, |socket| {
            let mut line = Vec::new();
            while !line.ends_with(b"\r\n") {
                line.extend_from_slice(socket.line()?);
            }
            line.truncate(line.len() - 2);
            Some(line)
        })?;
        line.flatten()
            .ok_or_else(|| connection_error(self, NO_LINE))
    }
}
