//! Port of Predis\Protocol\Text\Handler: one kind of reply each.
//!
//! Upstream: predis/predis src/Protocol/Text/Handler/BulkResponse.php src/Protocol/Text/Handler/ErrorResponse.php src/Protocol/Text/Handler/IntegerResponse.php src/Protocol/Text/Handler/MultiBulkResponse.php src/Protocol/Text/Handler/ResponseHandlerInterface.php src/Protocol/Text/Handler/StatusResponse.php src/Protocol/Text/Handler/StreamableMultiBulkResponse.php

use std::fmt;

use php2rs_compatibility_tools::value::{PhpArray, Value, numeric};

use crate::connection::CompositeConnection;
use crate::exception::{Exception, ExceptionClass};
use crate::protocol::{Nesting, TOO_DEEP, bulk_length, integer, multi_bulk_length, protocol_error};
use crate::response::iterator::MultiBulk;
use crate::response::{Error, Response, Status};

/// `Predis\Protocol\Text\Handler\ResponseHandlerInterface`.
pub trait ResponseHandler: fmt::Debug + Send + Sync {
    /// `handle($connection, $payload)`: the reply whose first line is
    /// `payload` after the prefix.
    ///
    /// # Errors
    ///
    /// A `ConnectionException` when the connection fails, or the
    /// `ProtocolException` of a reply that is not one.
    fn handle(
        &self,
        connection: &dyn CompositeConnection,
        payload: &[u8],
    ) -> Result<Response, Exception>;
}

const NULL: Response = Response::Value(Value::Null);

/// `BulkResponse`: a string.
#[derive(Debug, Clone, Copy)]
pub struct BulkResponse;

impl ResponseHandler for BulkResponse {
    fn handle(
        &self,
        connection: &dyn CompositeConnection,
        payload: &[u8],
    ) -> Result<Response, Exception> {
        let length =
            bulk_length(payload).map_err(|message| protocol_error(connection, &message))?;
        let Some(length) = length else {
            return Ok(NULL);
        };
        let size = i64::try_from(length + 2).unwrap_or(i64::MAX);
        let mut data = connection.read_buffer(size)?;
        data.truncate(data.len().saturating_sub(2));
        Ok(Response::Value(Value::String(data.into())))
    }
}

/// `ErrorResponse`.
#[derive(Debug, Clone, Copy)]
pub struct ErrorResponse;

impl ResponseHandler for ErrorResponse {
    fn handle(
        &self,
        _connection: &dyn CompositeConnection,
        payload: &[u8],
    ) -> Result<Response, Exception> {
        let message = String::from_utf8_lossy(payload);
        Ok(Response::Error(Error::new(message)))
    }
}

/// `IntegerResponse`.
#[derive(Debug, Clone, Copy)]
pub struct IntegerResponse;

impl ResponseHandler for IntegerResponse {
    fn handle(
        &self,
        connection: &dyn CompositeConnection,
        payload: &[u8],
    ) -> Result<Response, Exception> {
        if numeric::is_numeric(payload) {
            return Ok(Response::Value(integer(payload)));
        }
        if payload == b"nil" {
            return Ok(NULL);
        }
        let text = String::from_utf8_lossy(payload);
        let message = format!("Cannot parse '{text}' as a valid numeric response");
        Err(protocol_error(connection, &message))
    }
}

/// `MultiBulkResponse`: an array.
#[derive(Debug, Clone, Copy)]
pub struct MultiBulkResponse;

impl ResponseHandler for MultiBulkResponse {
    fn handle(
        &self,
        connection: &dyn CompositeConnection,
        payload: &[u8],
    ) -> Result<Response, Exception> {
        let count =
            multi_bulk_length(payload).map_err(|message| protocol_error(connection, &message))?;
        let Some(count) = count else {
            return Ok(NULL);
        };
        let mut replies = Vec::new();
        if count > 0 {
            let Some(reader) = connection.protocol().response_reader() else {
                return Err(Exception::new(
                    ExceptionClass::Error,
                    "The protocol of the connection has no response reader",
                ));
            };
            let Some(nesting) = Nesting::enter() else {
                return Err(protocol_error(connection, TOO_DEEP));
            };
            for _ in 0..count {
                let header = connection.read_line()?;
                let (prefix, payload) = header.split_at(header.len().min(1));
                let handler = prefix.first().and_then(|prefix| reader.handler(*prefix));
                let Some(handler) = handler else {
                    let prefix = String::from_utf8_lossy(prefix);
                    let message = format!("Unknown response prefix: '{prefix}'");
                    return Err(protocol_error(connection, &message));
                };
                replies.push(handler.handle(connection, payload)?.into_value());
            }
            drop(nesting);
        }
        Ok(Response::Value(Value::Array(PhpArray::list(replies))))
    }
}

/// `StatusResponse`.
#[derive(Debug, Clone, Copy)]
pub struct StatusResponse;

impl ResponseHandler for StatusResponse {
    fn handle(
        &self,
        _connection: &dyn CompositeConnection,
        payload: &[u8],
    ) -> Result<Response, Exception> {
        let payload = String::from_utf8_lossy(payload);
        Ok(Response::Status(Status::get(payload)))
    }
}

/// `StreamableMultiBulkResponse`: an array as a [`MultiBulk`].
#[derive(Debug, Clone, Copy)]
pub struct StreamableMultiBulkResponse;

impl ResponseHandler for StreamableMultiBulkResponse {
    fn handle(
        &self,
        connection: &dyn CompositeConnection,
        payload: &[u8],
    ) -> Result<Response, Exception> {
        let count = multi_bulk_length(payload).map_err(|_| {
            let text = String::from_utf8_lossy(payload);
            let message =
                format!("Cannot parse '{text}' as a valid length for a multi-bulk response");
            protocol_error(connection, &message)
        })?;
        iterator(connection, count.unwrap_or_default())
    }
}

/// `new MultiBulk($connection, $count)` as a reply.
pub(super) fn iterator(
    connection: &dyn CompositeConnection,
    count: usize,
) -> Result<Response, Exception> {
    let Some(node) = connection.shared() else {
        return Err(Exception::new(
            ExceptionClass::Error,
            "The connection of the response is gone",
        ));
    };
    Ok(Response::Value(Value::new_object(MultiBulk::new(
        node, count,
    )?)))
}
