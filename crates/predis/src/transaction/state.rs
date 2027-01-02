//! Port of `Predis\Transaction\MultiExecState`.
//!
//! Upstream: predis/predis src/Transaction/MultiExecState.php

/// `Predis\Transaction\MultiExecState`: the flags of a transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MultiExecState {
    flags: u8,
}

impl MultiExecState {
    /// `INITIALIZED`.
    pub const INITIALIZED: u8 = 1;
    /// `INSIDEBLOCK`.
    pub const INSIDEBLOCK: u8 = 1 << 1;
    /// `DISCARDED`.
    pub const DISCARDED: u8 = 1 << 2;
    /// `CAS`.
    pub const CAS: u8 = 1 << 3;
    /// `WATCH`.
    pub const WATCH: u8 = 1 << 4;
    /// `ABORTED`.
    pub const ABORTED: u8 = 1 << 5;

    /// `new MultiExecState()`.
    #[must_use]
    pub const fn new() -> Self {
        Self { flags: 0 }
    }

    /// `set($flags)`: these flags only.
    pub const fn set(&mut self, flags: u8) {
        self.flags = flags;
    }

    /// `get()`.
    pub const fn get(self) -> u8 {
        self.flags
    }

    /// `flag($flags)`: these flags too.
    pub const fn flag(&mut self, flags: u8) {
        self.flags |= flags;
    }

    /// `unflag($flags)`.
    pub const fn unflag(&mut self, flags: u8) {
        self.flags &= !flags;
    }

    /// `check($flags)`: whether all of these flags are set.
    pub const fn check(self, flags: u8) -> bool {
        self.flags & flags == flags
    }

    /// `reset()`.
    pub const fn reset(&mut self) {
        self.flags = 0;
    }

    /// `isReset()`.
    pub const fn is_reset(self) -> bool {
        self.flags == 0
    }

    /// `isInitialized()`.
    pub const fn is_initialized(self) -> bool {
        self.check(Self::INITIALIZED)
    }

    /// `isExecuting()`.
    pub const fn is_executing(self) -> bool {
        self.check(Self::INSIDEBLOCK)
    }

    /// `isCAS()`.
    pub const fn is_cas(self) -> bool {
        self.check(Self::CAS)
    }

    /// `isWatchAllowed()`.
    pub const fn is_watch_allowed(self) -> bool {
        self.check(Self::INITIALIZED) && !self.check(Self::CAS)
    }

    /// `isWatching()`.
    pub const fn is_watching(self) -> bool {
        self.check(Self::WATCH)
    }

    /// `isDiscarded()`.
    pub const fn is_discarded(self) -> bool {
        self.check(Self::DISCARDED)
    }

    /// `isAborted()`.
    pub const fn is_aborted(self) -> bool {
        self.check(Self::ABORTED)
    }
}
