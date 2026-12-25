//! What the argument builders of the Search and `TimeSeries` commands
//! share.
//!
//! Upstream has a class for each command, most of them without a
//! method of their own; here they are one type, [`Arguments`], with a
//! marker for the class ([`Kind`]), and the methods of a parent class are
//! for each marker that is a child of it.
//!
//! Upstream: none

use std::fmt;
use std::marker::PhantomData;

use php2rs_compatibility_tools::value::{PhpArray, PhpObject, Thrown, Value};

use crate::argument::ARRAYABLE;
use crate::php::{count, push};

/// The class of a builder.
pub trait Kind: fmt::Debug + Clone + Send + Sync + 'static {
    /// The PHP class name.
    const CLASS: &'static str;
    /// The PHP class names of its parents.
    const PARENTS: &'static [&'static str];
}

/// An argument builder: each method adds an option and gives the builder
/// back. It is a PHP object whose `toArray()` gives the arguments.
#[derive(Debug, Clone)]
pub struct Arguments<K> {
    arguments: PhpArray,
    kind: PhantomData<K>,
}

impl<K: Kind> Default for Arguments<K> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: Kind> PartialEq for Arguments<K> {
    fn eq(&self, other: &Self) -> bool {
        self.arguments == other.arguments
    }
}

impl<K: Kind> Arguments<K> {
    /// A builder without options.
    pub fn new() -> Self {
        Self {
            arguments: PhpArray::new(),
            kind: PhantomData,
        }
    }

    /// `toArray()`.
    pub fn to_array(&self) -> PhpArray {
        self.arguments.clone()
    }

    /// The builder with `values` after its arguments.
    pub(super) fn with(mut self, values: impl IntoIterator<Item = Value>) -> Self {
        for value in values {
            push(&mut self.arguments, value);
        }
        self
    }

    /// The builder with `NAME value ...`.
    pub(super) fn with_option(
        self,
        name: &str,
        values: impl IntoIterator<Item: Into<Value>>,
    ) -> Self {
        self.with([name.into()])
            .with(values.into_iter().map(Into::into))
    }

    /// The builder with `NAME count value ...`.
    pub(super) fn with_list(
        self,
        name: &str,
        values: impl IntoIterator<Item: Into<Value>>,
    ) -> Self {
        let values = PhpArray::list(values.into_iter().map(Into::into));
        self.with([name.into(), count(&values).into()])
            .with(values.values().cloned())
    }
}

impl<K: Kind> PhpObject for Arguments<K> {
    fn class(&self) -> &str {
        K::CLASS
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn instance_of(&self, class: &str) -> bool {
        K::PARENTS
            .iter()
            .chain([&ARRAYABLE])
            .any(|parent| class.eq_ignore_ascii_case(parent))
    }

    fn methods(&self) -> Vec<String> {
        vec!["toArray".to_owned()]
    }

    fn call_method(&self, name: &str, _arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        name.eq_ignore_ascii_case("toArray")
            .then(|| Ok(Value::Array(self.to_array())))
    }
}

/// The markers of the classes in `$namespace`: each with its parents, and
/// the traits that give it the methods of a class.
macro_rules! kinds {
    ($namespace:literal: $(
        $(#[$doc:meta])*
        $kind:ident = $class:literal $([$($parent:literal),*])? $(: $($methods:ident),+)?;
    )*) => {$(
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub struct $kind;

        impl $crate::argument::builder::Kind for $kind {
            const CLASS: &'static str = concat!($namespace, $class);
            const PARENTS: &'static [&'static str] =
                &[$($(concat!($namespace, $parent)),*)?];
        }

        $($(impl $methods for $kind {})+)?
    )*};
}
pub(super) use kinds;
