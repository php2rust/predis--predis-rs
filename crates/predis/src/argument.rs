//! Port of the argument objects: PHP objects whose `toArray()` gives the
//! arguments that a command sends. Those of the `GEOSEARCH`, `SORT_RO` and
//! `FAILOVER` commands are here; the modules have the others.
//!
//! Upstream: predis/predis src/Command/Argument/ArrayableArgument.php src/Command/Argument/Geospatial/AbstractBy.php src/Command/Argument/Geospatial/ByBox.php src/Command/Argument/Geospatial/ByInterface.php src/Command/Argument/Geospatial/ByRadius.php src/Command/Argument/Geospatial/FromInterface.php src/Command/Argument/Geospatial/FromLonLat.php src/Command/Argument/Geospatial/FromMember.php src/Command/Argument/Server/LimitInterface.php src/Command/Argument/Server/LimitOffsetCount.php src/Command/Argument/Server/To.php

pub mod builder;
pub mod hybrid_search;
pub mod schema_fields;
pub mod search;
pub mod stream;
pub mod time_series;

use php2rs_compatibility_tools::value::{PhpArray, PhpObject, PhpString, Thrown, Value, php_array};

use crate::exception::{Exception, ExceptionClass};

const ARRAYABLE: &str = "Predis\\Command\\Argument\\ArrayableArgument";
/// `ByInterface`.
pub(crate) const BY: &str = "Predis\\Command\\Argument\\Geospatial\\ByInterface";
/// `FromInterface`.
pub(crate) const FROM: &str = "Predis\\Command\\Argument\\Geospatial\\FromInterface";
/// `LimitInterface`.
pub(crate) const LIMIT: &str = "Predis\\Command\\Argument\\Server\\LimitInterface";

/// `$argument->toArray()` of an `ArrayableArgument`; `None` for another
/// value.
pub(crate) fn to_array_if_arrayable(argument: &Value) -> Result<Option<PhpArray>, Exception> {
    let object = argument.as_object();
    if object.is_some_and(|object| object.instance_of(ARRAYABLE)) {
        return to_array(argument).map(Some);
    }
    Ok(None)
}

/// `$argument->toArray()`.
pub(crate) fn to_array(argument: &Value) -> Result<PhpArray, Exception> {
    let undefined = |kind: &str| {
        Exception::new(
            ExceptionClass::Error,
            format!("Call to a member function toArray() on {kind}"),
        )
    };
    let Some(object) = argument.as_object() else {
        return Err(undefined(&argument.value_name()));
    };
    match object.call_method("toArray", &[]) {
        Some(Ok(Value::Array(array))) => Ok(array),
        Some(Ok(other)) => Err(Exception::new(
            ExceptionClass::TypeError,
            format!(
                "{}::toArray(): Return value must be of type array, {} returned",
                object.class(),
                other.value_name()
            ),
        )),
        Some(Err(thrown)) => Err(thrown.into()),
        None => Err(Exception::new(
            ExceptionClass::Error,
            format!("Call to undefined method {}::toArray()", object.class()),
        )),
    }
}

/// `AbstractBy::setUnit()`.
fn checked_unit(unit: &str) -> Result<String, Exception> {
    if ["m", "km", "ft", "mi"].contains(&unit) {
        Ok(unit.to_owned())
    } else {
        Err(Exception::new(
            ExceptionClass::UnexpectedValue,
            "Wrong value given for unit",
        ))
    }
}

/// The PHP class of an argument object: its name, its interface, and no
/// property that is visible from outside.
macro_rules! php_class {
    ($type:ident, $class:literal, $interface:expr) => {
        impl PhpObject for $type {
            fn class(&self) -> &str {
                concat!("Predis\\Command\\Argument\\", $class)
            }

            fn properties(&self) -> PhpArray {
                PhpArray::new()
            }

            fn instance_of(&self, class: &str) -> bool {
                class.eq_ignore_ascii_case(ARRAYABLE) || class.eq_ignore_ascii_case($interface)
            }

            fn methods(&self) -> Vec<String> {
                vec!["__construct".to_owned(), "toArray".to_owned()]
            }

            fn call_method(
                &self,
                name: &str,
                _arguments: &[Value],
            ) -> Option<Result<Value, Thrown>> {
                name.eq_ignore_ascii_case("toArray")
                    .then(|| Ok(Value::Array(self.to_array())))
            }
        }
    };
}

/// `Predis\Command\Argument\Geospatial\ByBox`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ByBox {
    width: i64,
    height: i64,
    unit: String,
}

impl ByBox {
    /// `new ByBox($width, $height, $unit)`.
    ///
    /// # Errors
    ///
    /// An `UnexpectedValueException` for a unit other than `m`, `km`, `ft`
    /// and `mi`.
    pub fn new(width: i64, height: i64, unit: &str) -> Result<Self, Exception> {
        Ok(Self {
            width,
            height,
            unit: checked_unit(unit)?,
        })
    }

    /// `toArray()`.
    pub fn to_array(&self) -> PhpArray {
        php_array!["BYBOX", self.width, self.height, self.unit.as_str()]
    }
}

php_class!(ByBox, "Geospatial\\ByBox", BY);

/// `Predis\Command\Argument\Geospatial\ByRadius`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ByRadius {
    radius: i64,
    unit: String,
}

impl ByRadius {
    /// `new ByRadius($radius, $unit)`.
    ///
    /// # Errors
    ///
    /// As [`ByBox::new`].
    pub fn new(radius: i64, unit: &str) -> Result<Self, Exception> {
        Ok(Self {
            radius,
            unit: checked_unit(unit)?,
        })
    }

    /// `toArray()`.
    pub fn to_array(&self) -> PhpArray {
        php_array!["BYRADIUS", self.radius, self.unit.as_str()]
    }
}

php_class!(ByRadius, "Geospatial\\ByRadius", BY);

/// `Predis\Command\Argument\Geospatial\FromLonLat`.
#[derive(Debug, Clone, PartialEq)]
pub struct FromLonLat {
    longitude: f64,
    latitude: f64,
}

impl FromLonLat {
    /// `new FromLonLat($longitude, $latitude)`.
    pub const fn new(longitude: f64, latitude: f64) -> Self {
        Self {
            longitude,
            latitude,
        }
    }

    /// `toArray()`.
    pub fn to_array(&self) -> PhpArray {
        php_array!["FROMLONLAT", self.longitude, self.latitude]
    }
}

php_class!(FromLonLat, "Geospatial\\FromLonLat", FROM);

/// `Predis\Command\Argument\Geospatial\FromMember`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FromMember {
    member: PhpString,
}

impl FromMember {
    /// `new FromMember($member)`.
    pub fn new(member: impl Into<PhpString>) -> Self {
        Self {
            member: member.into(),
        }
    }

    /// `toArray()`.
    pub fn to_array(&self) -> PhpArray {
        php_array!["FROMMEMBER", self.member.clone()]
    }
}

php_class!(FromMember, "Geospatial\\FromMember", FROM);

/// `Predis\Command\Argument\Server\LimitOffsetCount`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitOffsetCount {
    offset: i64,
    count: i64,
}

impl LimitOffsetCount {
    /// `new LimitOffsetCount($offset, $count)`.
    pub const fn new(offset: i64, count: i64) -> Self {
        Self { offset, count }
    }

    /// `toArray()`.
    pub fn to_array(&self) -> PhpArray {
        php_array!["LIMIT", self.offset, self.count]
    }
}

php_class!(LimitOffsetCount, "Server\\LimitOffsetCount", LIMIT);

/// `Predis\Command\Argument\Server\To`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct To {
    host: PhpString,
    port: i64,
    is_force: bool,
}

impl To {
    /// `new To($host, $port, $isForce)`.
    pub fn new(host: impl Into<PhpString>, port: i64, is_force: bool) -> Self {
        Self {
            host: host.into(),
            port,
            is_force,
        }
    }

    /// `toArray()`.
    pub fn to_array(&self) -> PhpArray {
        if self.is_force {
            php_array!["TO", self.host.clone(), self.port, "FORCE"]
        } else {
            php_array!["TO", self.host.clone(), self.port]
        }
    }
}

php_class!(To, "Server\\To", ARRAYABLE);
