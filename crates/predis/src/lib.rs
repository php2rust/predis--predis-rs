//! Port of predis/predis, the PHP Redis client: its command classes
//! ([`Command`]) and its client.
//! [`Client`] sends commands over a [`Connection`] to one server, a cluster
//! or a replication, with Predis' connection [`Parameters`], its client
//! [`Options`], the [`KeyPrefixProcessor`], its replies ([`Response`], [`Status`],
//! [`Error`]) and exceptions ([`Exception`]); and the contexts of a client:
//! pipelines, transactions, PUB/SUB and MONITOR consumers, and iterators
//! over collections.
//!
//! Predis copyright (c) Daniele Alessandri and Till Krüss; distributed
//! under MIT.
//!
//! Upstream: none

pub mod argument;
pub mod client;
pub mod cluster;
pub mod collection;
pub mod command;
pub mod connection;
pub mod exception;
pub mod monitor;
pub mod options;
pub mod parameters;
mod php;
pub mod pipeline;
pub mod processor;
pub mod protocol;
pub mod pub_sub;
pub mod replication;
pub mod response;
pub mod session;
mod socket;
pub mod transaction;

pub use client::{Client, ClientInterface};
pub use command::Command;
pub use connection::{Connection, SharedConnection, SharedNode};
pub use exception::{Exception, ExceptionClass};
pub use options::Options;
pub use parameters::Parameters;
pub use processor::KeyPrefixProcessor;
pub use response::{Error, Response, Status};

/// `Client::VERSION`.
pub const VERSION: &str = "2.4.1";
