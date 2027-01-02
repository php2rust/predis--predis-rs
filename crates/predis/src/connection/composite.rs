//! Port of Predis\Connection\CompositeStreamConnection: a stream connection
//! whose protocol is an object of its own.
//!
//! Upstream: predis/predis src/Connection/CompositeStreamConnection.php

use std::sync;

use crate::command::Command;
use crate::connection::stream::{self, Exchange, Handle, Stream, stream_error};
use crate::connection::{
    CompositeConnection, Connection, NodeConnection, SharedNode, SharedStream,
};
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

impl CompositeStreamConnection {
    /// `new CompositeStreamConnection($parameters, $protocol)`, without
    /// connecting; the protocol is by default [`text::ProtocolProcessor`].
    ///
    /// # Errors
    ///
    /// An `InvalidArgumentException` for a protocol that is not 2 or 3.
    pub fn new(
        parameters: Parameters,
        protocol: Option<SharedProtocol>,
    ) -> Result<Handle<Self>, Exception> {
        let parser = Stream::parser(&parameters)?;
        let protocol = protocol.unwrap_or_else(|| Handle::new(text::ProtocolProcessor::new()));
        Ok(Handle::new_cyclic(|this: &sync::Weak<Self>| Self {
            stream: Stream::new(this.clone(), parameters, parser, None),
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

    fn read_response(&self, command: &Command) -> Result<Response, Exception> {
        stream::read_response(self, command)
    }

    fn write(&self, buffer: &[u8]) -> Result<(), Exception> {
        stream::write(self, buffer)
    }

    fn execute(&self, command: &Command) -> Result<Response, Exception> {
        stream::execute(self, command)
    }

    fn read(&self) -> Result<Response, Exception> {
        self.receive()
    }

    fn connection_parameters(&self) -> Option<Parameters> {
        Some(self.stream.parameters().clone())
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

    fn client_id(&self) -> Option<i64> {
        self.stream.client_id()
    }

    fn add_connect_command(&self, command: Command) {
        self.stream.add_connect_command(command);
    }

    fn init_commands(&self) -> Vec<Command> {
        self.stream.init_commands()
    }

    fn add_session_command(&self, key: &str, command: Command) {
        self.stream.add_session_command(key, command);
    }

    fn remove_session_command(&self, key: &str) {
        self.stream.remove_session_command(key);
    }

    fn remove_session_commands_by_prefix(&self, prefix: &str) {
        self.stream.remove_session_commands_by_prefix(prefix);
    }

    fn session_commands(&self) -> Vec<(String, Command)> {
        self.stream.session_commands()
    }

    fn has_data_to_read(&self) -> bool {
        self.stream.has_data_to_read()
    }

    fn peer_name(&self) -> Option<String> {
        self.stream.peer_name()
    }

    fn resource(&self) -> Result<Option<SharedStream>, Exception> {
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
        let stream = stream::resource(self)?;
        if stream.is_at_end()? {
            return Err(at_end());
        }
        let mut data = Vec::new();
        while data.len() < length {
            let left = i64::try_from(length - data.len()).unwrap_or(i64::MAX);
            let chunk = stream.read(left);
            data.extend(chunk.map_err(|exception| stream_error(self, exception, NO_BYTES))?);
        }
        Ok(data)
    }

    /// A line that the server has not ended is read on, across the `\n`s in
    /// it.
    fn read_line(&self) -> Result<Vec<u8>, Exception> {
        let stream = stream::resource(self)?;
        if stream.is_at_end()? {
            return Err(at_end());
        }
        let mut line = Vec::new();
        while !line.ends_with(b"\r\n") {
            let chunk = stream.read(-1);
            line.extend(chunk.map_err(|exception| stream_error(self, exception, NO_BYTES))?);
        }
        line.truncate(line.len() - 2);
        Ok(line)
    }
}

const NO_BYTES: &str = "Error while reading bytes from the server.";

/// The exception of a stream that has ended before the read.
fn at_end() -> Exception {
    Exception::new(ExceptionClass::Runtime, "Stream is already at the end")
}
