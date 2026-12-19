//! Port of predis/predis, the PHP Redis client: its command classes
//! ([`Command`]) and its client.
//! [`Client`] sends commands over the `redis` crate's
//! synchronous connection, with Predis' connection [`Parameters`], its
//! client [`Options`] (`prefix`, `exceptions`, default `parameters`), the
//! [`KeyPrefixProcessor`], its replies ([`Response`], [`Status`],
//! [`Error`]) and exceptions ([`Exception`]).
//!
//! Predis copyright (c) Daniele Alessandri and Till Krüss; distributed
//! under MIT.
//!
//! Upstream: none

pub mod aggregate;
pub mod argument;
pub mod client;
pub mod cluster;
pub mod command;
pub mod connection;
pub mod exception;
pub mod options;
pub mod parameters;
mod php;
pub mod processor;
pub mod replication;
pub mod response;
pub mod transaction;

pub use client::{Client, ClientInterface};
pub use command::Command;
pub use connection::{Connection, SharedConnection};
pub use exception::{Exception, ExceptionClass};
pub use options::Options;
pub use parameters::Parameters;
pub use processor::KeyPrefixProcessor;
pub use response::{Error, Response, Status};

/// `Client::VERSION`.
pub const VERSION: &str = "2.4.1";
