//! Port of the options of the stream commands.
//!
//! Upstream: predis/predis src/Command/Argument/Stream/XInfoStreamOptions.php

use super::builder::{Arguments, kinds};

kinds! { "Predis\\Command\\Argument\\Stream\\":
    /// The marker of [`XInfoStreamOptions`].
    XInfoStream = "XInfoStreamOptions";
}

/// The options of `XINFO STREAM`.
pub type XInfoStreamOptions = Arguments<XInfoStream>;

impl XInfoStreamOptions {
    /// `full($count)`: the whole state of the stream, with up to `count`
    /// entries (`None`: the server's default).
    #[must_use]
    pub fn full(self, count: Option<i64>) -> Self {
        let full = self.with(["FULL".into()]);
        match count {
            Some(count) => full.with_option("COUNT", [count]),
            None => full,
        }
    }
}
