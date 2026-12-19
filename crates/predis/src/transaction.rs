//! Port of Predis' transactions (`MULTI`/`EXEC`): the state of one. The
//! transaction itself is not ported yet.
//!
//! Upstream: none

pub mod state;

pub use state::MultiExecState;
