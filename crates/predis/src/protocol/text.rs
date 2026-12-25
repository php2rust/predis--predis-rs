//! Port of Predis\Protocol\Text: Redis' text protocol, RESP 2.
//!
//! [`ProtocolProcessor`] reads a reply itself;
//! [`CompositeProtocolProcessor`] with a [`ResponseReader`], whose handlers
//! can be replaced.
//!
//! Upstream: predis/predis src/Protocol/Text/CompositeProtocolProcessor.php src/Protocol/Text/ProtocolProcessor.php src/Protocol/Text/RequestSerializer.php src/Protocol/Text/ResponseReader.php

pub mod handler;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};

use php2rs_compatibility_tools::value::{PhpArray, Value};

use self::handler::{
    BulkResponse, ErrorResponse, IntegerResponse, MultiBulkResponse, ResponseHandler,
    StatusResponse,
};
use crate::command::Command;
use crate::connection::CompositeConnection;
use crate::exception::Exception;
use crate::protocol::{self, Nesting, TOO_DEEP, integer, protocol_error};
use crate::response::{Error, Response, Status};

/// `serialize($command)` at the end of `buffer`.
pub(crate) fn serialize(command: &Command, buffer: &mut Vec<u8>) {
    let arguments = command.arguments();
    header(b'*', arguments.len() + 1, buffer);
    bulk(command.id().as_bytes(), buffer);
    for argument in arguments.values() {
        match argument {
            Value::String(text) => bulk(text.as_bytes(), buffer),
            Value::Array(_) => bulk(b"Array", buffer),
            other => {
                let text = other.to_php_string().unwrap_or_default();
                bulk(text.as_bytes(), buffer);
            }
        }
    }
}

fn header(prefix: u8, length: usize, buffer: &mut Vec<u8>) {
    buffer.push(prefix);
    buffer.extend_from_slice(length.to_string().as_bytes());
    buffer.extend_from_slice(b"\r\n");
}

fn bulk(data: &[u8], buffer: &mut Vec<u8>) {
    header(b'$', data.len(), buffer);
    buffer.extend_from_slice(data);
    buffer.extend_from_slice(b"\r\n");
}

/// `Predis\Protocol\Text\RequestSerializer`.
#[derive(Debug, Clone, Copy, Default)]
pub struct RequestSerializer;

impl protocol::RequestSerializer for RequestSerializer {
    fn serialize(&self, command: &Command) -> Vec<u8> {
        let mut buffer = Vec::new();
        serialize(command, &mut buffer);
        buffer
    }
}

/// `Predis\Protocol\Text\ResponseReader`.
#[derive(Debug)]
pub struct ResponseReader {
    handlers: BTreeMap<u8, Box<dyn ResponseHandler>>,
}

impl Default for ResponseReader {
    fn default() -> Self {
        Self::new()
    }
}

impl ResponseReader {
    /// `new ResponseReader()`, with the handlers of RESP 2.
    #[must_use]
    pub fn new() -> Self {
        let handlers: [(u8, Box<dyn ResponseHandler>); 5] = [
            (b'+', Box::new(StatusResponse)),
            (b'-', Box::new(ErrorResponse)),
            (b':', Box::new(IntegerResponse)),
            (b'$', Box::new(BulkResponse)),
            (b'*', Box::new(MultiBulkResponse)),
        ];
        Self {
            handlers: handlers.into(),
        }
    }

    /// `setHandler($prefix, $handler)`.
    pub fn set_handler(&mut self, prefix: u8, handler: Box<dyn ResponseHandler>) {
        self.handlers.insert(prefix, handler);
    }
}

impl protocol::ResponseReader for ResponseReader {
    fn read(&self, connection: &dyn CompositeConnection) -> Result<Response, Exception> {
        let header = connection.read_line()?;
        let Some((prefix, payload)) = header.split_first() else {
            let message = "Unexpected empty response header";
            return Err(protocol_error(connection, message));
        };
        let Some(handler) = self.handler(*prefix) else {
            let message = format!("Unknown response prefix: '{}'", char::from(*prefix));
            return Err(protocol_error(connection, &message));
        };
        handler.handle(connection, payload)
    }

    fn handler(&self, prefix: u8) -> Option<&dyn ResponseHandler> {
        self.handlers.get(&prefix).map(|handler| &**handler)
    }
}

/// `Predis\Protocol\Text\CompositeProtocolProcessor`.
#[derive(Debug)]
pub struct CompositeProtocolProcessor {
    serializer: Box<dyn protocol::RequestSerializer>,
    reader: Box<dyn protocol::ResponseReader>,
}

impl Default for CompositeProtocolProcessor {
    fn default() -> Self {
        Self::new(None, None)
    }
}

impl CompositeProtocolProcessor {
    /// `new CompositeProtocolProcessor($serializer, $reader)`; by default
    /// those of this module.
    #[must_use]
    pub fn new(
        serializer: Option<Box<dyn protocol::RequestSerializer>>,
        reader: Option<Box<dyn protocol::ResponseReader>>,
    ) -> Self {
        Self {
            serializer: serializer.unwrap_or_else(|| Box::new(RequestSerializer)),
            reader: reader.unwrap_or_else(|| Box::new(ResponseReader::new())),
        }
    }

    /// `setRequestSerializer($serializer)`.
    pub fn set_request_serializer(&mut self, serializer: Box<dyn protocol::RequestSerializer>) {
        self.serializer = serializer;
    }

    /// `getRequestSerializer()`.
    pub fn request_serializer(&self) -> &dyn protocol::RequestSerializer {
        &*self.serializer
    }

    /// `setResponseReader($reader)`.
    pub fn set_response_reader(&mut self, reader: Box<dyn protocol::ResponseReader>) {
        self.reader = reader;
    }
}

impl protocol::ProtocolProcessor for CompositeProtocolProcessor {
    fn write(
        &self,
        connection: &dyn CompositeConnection,
        command: &Command,
    ) -> Result<(), Exception> {
        connection.write_buffer(&self.serializer.serialize(command))
    }

    fn read(&self, connection: &dyn CompositeConnection) -> Result<Response, Exception> {
        self.reader.read(connection)
    }

    fn response_reader(&self) -> Option<&dyn protocol::ResponseReader> {
        Some(&*self.reader)
    }
}

/// `Predis\Protocol\Text\ProtocolProcessor`.
#[derive(Debug, Default)]
pub struct ProtocolProcessor {
    is_iterable: AtomicBool,
}

impl ProtocolProcessor {
    /// `new ProtocolProcessor()`.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            is_iterable: AtomicBool::new(false),
        }
    }

    /// `useIterableMultibulk($value)`: whether an array is a
    /// [`MultiBulk`](crate::response::iterator::MultiBulk), whose elements
    /// are read when they are asked for.
    pub fn use_iterable_multibulk(&self, value: bool) {
        self.is_iterable.store(value, Ordering::Relaxed);
    }

    fn read_array(
        &self,
        connection: &dyn CompositeConnection,
        payload: &[u8],
    ) -> Result<Response, Exception> {
        let count = protocol::multi_bulk_length(payload)
            .map_err(|message| protocol_error(connection, &message))?;
        let Some(count) = count else {
            return Ok(Response::Value(Value::Null));
        };
        if self.is_iterable.load(Ordering::Relaxed) {
            return handler::iterator(connection, count);
        }
        let Some(nesting) = Nesting::enter() else {
            return Err(protocol_error(connection, TOO_DEEP));
        };
        let mut replies = Vec::new();
        for _ in 0..count {
            let reply = protocol::ProtocolProcessor::read(self, connection)?;
            replies.push(reply.into_value());
        }
        drop(nesting);
        Ok(Response::Value(Value::Array(PhpArray::list(replies))))
    }
}

impl protocol::ProtocolProcessor for ProtocolProcessor {
    fn write(
        &self,
        connection: &dyn CompositeConnection,
        command: &Command,
    ) -> Result<(), Exception> {
        let mut buffer = Vec::new();
        serialize(command, &mut buffer);
        connection.write_buffer(&buffer)
    }

    fn read(&self, connection: &dyn CompositeConnection) -> Result<Response, Exception> {
        let header = connection.read_line()?;
        let (prefix, payload) = header.split_at(header.len().min(1));
        match prefix {
            b"+" => Ok(Response::Status(Status::new(String::from_utf8_lossy(
                payload,
            )))),
            b"-" => Ok(Response::Error(Error::new(String::from_utf8_lossy(
                payload,
            )))),
            b":" => Ok(Response::Value(integer(payload))),
            b"$" => BulkResponse.handle(connection, payload),
            b"*" => self.read_array(connection, payload),
            _ => {
                let prefix: String = prefix.iter().copied().map(char::from).collect();
                let message = format!("Unknown response prefix: '{prefix}'");
                Err(protocol_error(connection, &message))
            }
        }
    }
}
