//! Port of Predis\Protocol\Parser: what the first line of a reply says, in
//! RESP 2 and RESP 3.
//!
//! Upstream: predis/predis src/Protocol/Parser/ParserStrategyResolver.php src/Protocol/Parser/ParserStrategyResolverInterface.php src/Protocol/Parser/UnexpectedTypeException.php src/Protocol/Parser/Strategy/ParserStrategyInterface.php src/Protocol/Parser/Strategy/Resp2Strategy.php src/Protocol/Parser/Strategy/Resp3Strategy.php

use std::fmt;

use php2rs_compatibility_tools::value::filter::{FILTER_VALIDATE_INT, filter_var};
use php2rs_compatibility_tools::value::{PhpString, Value, ops};

use crate::exception::{Exception, ExceptionClass};
use crate::response::{Error, Response, Status};

/// The first line of a reply: the reply itself, or what comes after the
/// line.
#[derive(Debug, Clone, PartialEq)]
pub enum Parsed {
    /// A reply of one line.
    Response(Response),
    /// `TYPE_ARRAY`: so many replies.
    Array(i64),
    /// `TYPE_BULK_STRING`: a string of this length.
    BulkString(i64),
    /// `TYPE_BLOB_ERROR`: an error whose message has this length.
    BlobError(i64),
    /// `TYPE_VERBATIM_STRING`: a string with its format before it.
    VerbatimString {
        /// The length with the format.
        length: i64,
        /// Where the string starts after the format.
        offset: usize,
    },
    /// `TYPE_MAP`: so many pairs of replies.
    Map(i64),
    /// `TYPE_SET`: so many replies.
    Set(i64),
    /// `TYPE_PUSH`: so many replies, which no command asked for.
    Push(i64),
}

/// `Predis\Protocol\Parser\UnexpectedTypeException`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnexpectedType {
    /// `getType()`.
    pub kind: u8,
    /// `getMessage()`.
    pub message: &'static str,
}

impl From<UnexpectedType> for Exception {
    fn from(unexpected: UnexpectedType) -> Self {
        Self::new(ExceptionClass::UnexpectedType, unexpected.message)
    }
}

/// `Predis\Protocol\Parser\Strategy\ParserStrategyInterface`.
pub trait ParserStrategy: fmt::Debug + Send + Sync {
    /// `parseData($data)`: a line with its end.
    ///
    /// # Errors
    ///
    /// The `UnexpectedTypeException` of a line that is not one of the
    /// protocol.
    fn parse_data(&self, data: &[u8]) -> Result<Parsed, UnexpectedType>;
}

/// The offset of the string in a verbatim string, after `txt:`
/// (`Resp3Strategy::VERBATIM_STRING_EXTENSION_OFFSET`).
pub const VERBATIM_STRING_EXTENSION_OFFSET: usize = 4;

/// The simple strings that are a [`Status`]
/// (`Resp2Strategy::$statusResponse`).
const STATUS_RESPONSES: [&str; 4] = ["OK", "QUEUED", "NOKEY", "PONG"];

const NULL: Parsed = Parsed::Response(Response::Value(Value::Null));

fn text(payload: &[u8]) -> Value {
    Value::String(PhpString::from(payload.to_vec()))
}

/// `(int) $payload`.
fn int(payload: &[u8]) -> i64 {
    let digits = payload.strip_prefix(b"-").unwrap_or(payload);
    if (1..=18).contains(&digits.len()) && digits.iter().all(u8::is_ascii_digit) {
        let number = digits
            .iter()
            .fold(0, |number, digit| number * 10 + i64::from(digit - b'0'));
        return if digits.len() == payload.len() {
            number
        } else {
            -number
        };
    }
    ops::to_int(&text(payload))
}

/// The type of a line, and what is between it and the end of the line.
fn split(data: &[u8]) -> (u8, &[u8]) {
    let payload = data.get(1..data.len().saturating_sub(2));
    (
        data.first().copied().unwrap_or_default(),
        payload.unwrap_or_default(),
    )
}

/// The lines of RESP 2.
fn parse_resp2(kind: u8, payload: &[u8]) -> Option<Parsed> {
    Some(match kind {
        b'+' => {
            let known = STATUS_RESPONSES
                .iter()
                .find(|status| status.as_bytes() == payload);
            Parsed::Response(known.map_or_else(
                || Response::Value(text(payload)),
                |status| Response::Status(Status::get(*status)),
            ))
        }
        b'-' => {
            let message = String::from_utf8_lossy(payload);
            Parsed::Response(Response::Error(Error::new(message)))
        }
        b':' => Parsed::Response(Response::Value(Value::Int(int(payload)))),
        b'*' => match int(payload) {
            -1 => NULL,
            count => Parsed::Array(count),
        },
        b'$' => match int(payload) {
            -1 => NULL,
            length => Parsed::BulkString(length),
        },
        _ => return None,
    })
}

const fn unexpected(kind: u8) -> UnexpectedType {
    UnexpectedType {
        kind,
        message: "Unexpected data type given.",
    }
}

/// `Predis\Protocol\Parser\Strategy\Resp2Strategy`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Resp2Strategy;

impl ParserStrategy for Resp2Strategy {
    fn parse_data(&self, data: &[u8]) -> Result<Parsed, UnexpectedType> {
        let (kind, payload) = split(data);
        parse_resp2(kind, payload).ok_or_else(|| unexpected(kind))
    }
}

/// `Predis\Protocol\Parser\Strategy\Resp3Strategy`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Resp3Strategy;

impl ParserStrategy for Resp3Strategy {
    fn parse_data(&self, data: &[u8]) -> Result<Parsed, UnexpectedType> {
        let (kind, payload) = split(data);
        if let Some(parsed) = parse_resp2(kind, payload) {
            return Ok(parsed);
        }
        let value = |value: Value| Parsed::Response(Response::Value(value));
        Ok(match kind {
            b'_' => NULL,
            b',' => value(Value::Float(match payload {
                b"inf" => f64::INFINITY,
                b"-inf" => f64::NEG_INFINITY,
                _ => ops::to_float(&text(payload)),
            })),
            b'#' => value(Value::Bool(payload == b"t")),
            b'!' => Parsed::BlobError(int(payload)),
            b'=' => Parsed::VerbatimString {
                length: int(payload),
                offset: VERBATIM_STRING_EXTENSION_OFFSET,
            },
            b'(' => {
                let number = text(payload);
                let integer = filter_var(&number, FILTER_VALIDATE_INT, &Value::Int(0));
                value(match integer {
                    Ok(integer @ Value::Int(_)) => integer,
                    _ => Value::Float(ops::to_float(&number)),
                })
            }
            b'%' => Parsed::Map(int(payload)),
            b'~' => Parsed::Set(int(payload)),
            b'>' => Parsed::Push(int(payload)),
            _ => return Err(unexpected(kind)),
        })
    }
}

/// `Predis\Protocol\Parser\ParserStrategyResolverInterface`.
pub trait ParserStrategyResolverInterface: fmt::Debug + Send + Sync {
    /// `resolve($protocolVersion)`.
    ///
    /// # Errors
    ///
    /// An `InvalidArgumentException` for a version without a strategy.
    fn resolve(&self, protocol_version: i64) -> Result<Box<dyn ParserStrategy>, Exception>;
}

/// `Predis\Protocol\Parser\ParserStrategyResolver`.
#[derive(Debug, Clone, Copy, Default)]
pub struct ParserStrategyResolver;

impl ParserStrategyResolverInterface for ParserStrategyResolver {
    fn resolve(&self, protocol_version: i64) -> Result<Box<dyn ParserStrategy>, Exception> {
        match protocol_version {
            2 => Ok(Box::new(Resp2Strategy)),
            3 => Ok(Box::new(Resp3Strategy)),
            _ => Err(Exception::new(
                ExceptionClass::InvalidArgument,
                "Invalid protocol version given.",
            )),
        }
    }
}
