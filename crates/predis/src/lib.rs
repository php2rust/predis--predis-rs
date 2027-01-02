//! An unofficial Rust port of [predis/predis](https://github.com/predis/predis)
//! 3.9.0: the PHP client of Redis, with clusters, replication, pipelines,
//! transactions and PUB/SUB.
//!
//! ```no_run
//! use php2rs_compatibility_tools::value::Value;
//! use php2rs_predis_predis::Client;
//!
//! let client = Client::new(&Value::from("tcp://127.0.0.1:6379"), &Value::Null)?;
//! client.call("set", vec!["greeting".into(), "hello".into()])?;
//! let greeting = client.call("get", vec!["greeting".into()])?;
//! assert_eq!(greeting.to_value(), Value::from("hello"));
//! # Ok::<(), php2rs_predis_predis::Exception>(())
//! ```
//!
//! The [list of differences from PHP][differences] is in the repository.
//!
//! [differences]: https://github.com/php2rust/predis--predis-rs/blob/main/crates/predis/docs/differences.md
//!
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
pub mod consumer;
pub mod exception;
pub mod himport;
pub mod monitor;
pub mod observability;
pub mod options;
pub mod parameters;
mod php;
pub mod pipeline;
pub mod processor;
pub mod protocol;
pub mod replication;
pub mod response;
pub mod retry;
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
pub const VERSION: &str = "3.9.0";
