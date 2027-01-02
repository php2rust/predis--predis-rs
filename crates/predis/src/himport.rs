//! Port of Predis\Himport: the lists of field names that `HIMPORT` sends
//! one time for each connection, so that `HIMPORT SET` sends values only.
//!
//! Upstream: predis/predis src/Himport/FieldsetNotPreparedException.php src/Himport/FieldsetRegistry.php src/Himport/HimportOptions.php

use std::sync::{self, Mutex};

use php2rs_compatibility_tools::value::{Key, PhpArray, Value};

use crate::php::lock;

/// `Predis\Himport\FieldsetRegistry`: the field names by the name of the
/// fieldset.
#[derive(Debug, Default)]
pub struct FieldsetRegistry {
    fieldsets: Mutex<PhpArray>,
}

impl FieldsetRegistry {
    /// `new FieldsetRegistry()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `set($name, $fields)`.
    pub fn set(&self, name: &[u8], fields: &PhpArray) {
        let fields = PhpArray::list(fields.values().cloned());
        lock(&self.fieldsets).insert(Key::from_bytes(name), Value::Array(fields));
    }

    /// `get($name)`.
    pub fn get(&self, name: &[u8]) -> Option<PhpArray> {
        let fieldsets = lock(&self.fieldsets);
        fieldsets.get(&Key::from_bytes(name))?.as_array().cloned()
    }

    /// `has($name)`.
    pub fn has(&self, name: &[u8]) -> bool {
        lock(&self.fieldsets).contains_key(&Key::from_bytes(name))
    }

    /// `remove($name)`.
    pub fn remove(&self, name: &[u8]) {
        lock(&self.fieldsets).remove(&Key::from_bytes(name));
    }

    /// `clear()`.
    pub fn clear(&self) {
        *lock(&self.fieldsets) = PhpArray::new();
    }

    /// `all()`.
    pub fn all(&self) -> PhpArray {
        lock(&self.fieldsets).clone()
    }
}

/// `Predis\Himport\HimportOptions`: the option `himport` of a client.
#[derive(Debug, Default)]
pub struct HimportOptions {
    registry: FieldsetRegistry,
    is_auto_prepare_disabled: bool,
}

/// The options that clients share, with the fieldsets that they prepare.
#[expect(
    clippy::disallowed_types,
    reason = "the clients with the same options have one registry, as PHP objects are shared"
)]
pub type SharedHimportOptions = sync::Arc<HimportOptions>;

impl HimportOptions {
    /// `new HimportOptions($registry, $autoPrepare)`; upstream's default
    /// for the second is `true`.
    pub const fn new(registry: FieldsetRegistry, is_auto_prepare_enabled: bool) -> Self {
        Self {
            registry,
            is_auto_prepare_disabled: !is_auto_prepare_enabled,
        }
    }

    /// `getRegistry()`.
    pub const fn registry(&self) -> &FieldsetRegistry {
        &self.registry
    }

    /// `isAutoPrepareEnabled()`.
    pub const fn is_auto_prepare_enabled(&self) -> bool {
        !self.is_auto_prepare_disabled
    }
}
