//! Port of Predis' hash generators: the hash of a key in a cluster.
//!
//! Upstream: predis/predis src/Cluster/Hash/HashGeneratorInterface.php src/Cluster/Hash/CRC16.php

use std::any::Any;
use std::{fmt, sync};

/// `Predis\Cluster\Hash\HashGeneratorInterface`.
pub trait HashGenerator: Any + fmt::Debug + Send + Sync {
    /// `hash($value)`.
    fn hash(&self, value: &[u8]) -> u32;
}

/// A hash generator that the options and a strategy share.
#[expect(
    clippy::disallowed_types,
    reason = "the option `crc16` gives its object to each cluster made from it, as PHP objects are shared"
)]
pub type SharedHashGenerator = sync::Arc<dyn HashGenerator>;

/// `Predis\Cluster\Hash\CRC16`: the hash of redis-cluster.
#[derive(Debug, Clone, Copy, Default)]
pub struct Crc16;

impl HashGenerator for Crc16 {
    fn hash(&self, value: &[u8]) -> u32 {
        crc16(value).into()
    }
}

/// `CRC16::hash($value)`: CRC-16/XMODEM, as Redis Cluster uses.
#[must_use]
pub fn crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0;
    for &byte in data {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 == 0 {
                crc << 1
            } else {
                (crc << 1) ^ 0x1021
            };
        }
    }
    crc
}
