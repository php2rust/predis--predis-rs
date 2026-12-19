//! Port of the list of the Redis modules that Predis has commands of.
//!
//! Upstream: predis/predis src/ClientConfiguration.php

/// `ClientConfiguration::getModules()`: the name of each module (the
/// directory of its command classes), and the prefix of its commands.
pub const MODULES: &[(&str, &str)] = &[
    ("Json", "JSON"),
    ("BloomFilter", "BF"),
    ("CuckooFilter", "CF"),
    ("CountMinSketch", "CMS"),
    ("TDigest", "TDIGEST"),
    ("TopK", "TOPK"),
    ("Search", "FT"),
    ("TimeSeries", "TS"),
];

/// `resolveCommandModuleByPrefix($commandID)`.
pub(super) fn of(command_id: &str) -> Option<&'static str> {
    MODULES
        .iter()
        .find(|(_, prefix)| command_id.starts_with(prefix))
        .map(|(name, _)| *name)
}
