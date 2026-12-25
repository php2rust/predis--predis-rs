//! Port of the fields of a search index's schema (`FT.CREATE` and
//! `FT.ALTER`).
//!
//! Upstream takes the options as positional arguments of the
//! constructor; here each is a method. The options are sent in upstream's
//! order, whatever the order of the calls.
//!
//! Upstream: predis/predis src/Command/Argument/Search/SchemaFields/AbstractField.php src/Command/Argument/Search/SchemaFields/FieldInterface.php src/Command/Argument/Search/SchemaFields/GeoField.php src/Command/Argument/Search/SchemaFields/GeoShapeField.php src/Command/Argument/Search/SchemaFields/NumericField.php src/Command/Argument/Search/SchemaFields/TagField.php src/Command/Argument/Search/SchemaFields/TextField.php src/Command/Argument/Search/SchemaFields/VectorField.php

use php2rs_compatibility_tools::value::{PhpArray, PhpObject, PhpString, Thrown, Value};

use super::ARRAYABLE;
use crate::php::{count, push, push_all};

/// `FieldInterface`.
pub(crate) const FIELD: &str = "Predis\\Command\\Argument\\Search\\SchemaFields\\FieldInterface";
const ABSTRACT: &str = "Predis\\Command\\Argument\\Search\\SchemaFields\\AbstractField";

/// `GeoShapeField::COORD_FLAT`.
pub const COORD_FLAT: &str = "FLAT";

/// Whether results can be sorted by a field (`AbstractField`'s constants).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sortable {
    /// `NOT_SORTABLE`.
    #[default]
    No,
    /// `SORTABLE`.
    Yes,
    /// `SORTABLE_UNF`: by the value as it is, not normalized.
    Unf,
}

/// The keyword of an option that has no value, if the option is set.
type Keyword = Option<&'static str>;

/// The options that the fields share.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Common {
    identifier: PhpString,
    alias: PhpString,
    sortable: Sortable,
    no_index: Keyword,
    index_missing: Keyword,
}

impl Common {
    fn new(identifier: impl Into<PhpString>) -> Self {
        Self {
            identifier: identifier.into(),
            alias: PhpString::default(),
            sortable: Sortable::No,
            no_index: None,
            index_missing: None,
        }
    }

    /// `setCommonOptions($fieldType, ...)`; `coordinates` are the
    /// coordinate system of a `GEOSHAPE`.
    fn arguments(&self, field_type: &str, coordinates: Option<&PhpString>) -> PhpArray {
        let mut arguments = PhpArray::list([Value::from(self.identifier.clone())]);
        if !self.alias.is_empty() {
            push(&mut arguments, "AS");
            push(&mut arguments, self.alias.clone());
        }
        push(&mut arguments, field_type);
        if let Some(coordinates) = coordinates {
            push(&mut arguments, coordinates.clone());
        }
        let keywords = [
            (self.sortable != Sortable::No).then_some("SORTABLE"),
            (self.sortable == Sortable::Unf).then_some("UNF"),
            self.no_index,
            self.index_missing,
        ];
        push_keywords(&mut arguments, &keywords);
        arguments
    }
}

/// The keywords of the options that are set.
fn push_keywords(arguments: &mut PhpArray, keywords: &[Keyword]) {
    for keyword in keywords.iter().flatten() {
        push(arguments, *keyword);
    }
}

/// The PHP class of a field.
macro_rules! php_class {
    ($type:ident) => {
        impl PhpObject for $type {
            fn class(&self) -> &str {
                concat!(
                    "Predis\\Command\\Argument\\Search\\SchemaFields\\",
                    stringify!($type)
                )
            }

            fn properties(&self) -> PhpArray {
                PhpArray::new()
            }

            fn instance_of(&self, class: &str) -> bool {
                [ABSTRACT, FIELD, ARRAYABLE]
                    .iter()
                    .any(|parent| class.eq_ignore_ascii_case(parent))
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

/// The methods of the options that a field shares with others.
macro_rules! common_options {
    () => {
        /// `$alias`.
        #[must_use]
        pub fn alias(mut self, alias: impl Into<PhpString>) -> Self {
            self.common.alias = alias.into();
            self
        }

        /// `$sortable`.
        #[must_use]
        pub const fn sortable(mut self, sortable: Sortable) -> Self {
            self.common.sortable = sortable;
            self
        }

        /// `$noIndex`: the field is not indexed.
        #[must_use]
        pub const fn no_index(mut self) -> Self {
            self.common.no_index = Some("NOINDEX");
            self
        }
    };
    (missing) => {
        common_options!();

        /// `$allowsMissing`: a search can find the documents without the
        /// field.
        #[must_use]
        pub const fn allows_missing(mut self) -> Self {
            self.common.index_missing = Some("INDEXMISSING");
            self
        }
    };
}

/// A `GEO` field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeoField {
    common: Common,
}

impl GeoField {
    /// `new GeoField($identifier)`.
    pub fn new(identifier: impl Into<PhpString>) -> Self {
        Self {
            common: Common::new(identifier),
        }
    }

    common_options!(missing);

    /// `toArray()`.
    pub fn to_array(&self) -> PhpArray {
        self.common.arguments("GEO", None)
    }
}

php_class!(GeoField);

/// A `GEOSHAPE` field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeoShapeField {
    common: Common,
    coordinates: Option<PhpString>,
}

impl GeoShapeField {
    /// `new GeoShapeField($identifier)`.
    pub fn new(identifier: impl Into<PhpString>) -> Self {
        Self {
            common: Common::new(identifier),
            coordinates: None,
        }
    }

    common_options!();

    /// `$coordSystem`, such as [`COORD_FLAT`].
    #[must_use]
    pub fn coord_system(mut self, coordinates: impl Into<PhpString>) -> Self {
        self.coordinates = Some(coordinates.into());
        self
    }

    /// `toArray()`.
    pub fn to_array(&self) -> PhpArray {
        self.common.arguments("GEOSHAPE", self.coordinates.as_ref())
    }
}

php_class!(GeoShapeField);

/// A `NUMERIC` field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumericField {
    common: Common,
}

impl NumericField {
    /// `new NumericField($identifier)`.
    pub fn new(identifier: impl Into<PhpString>) -> Self {
        Self {
            common: Common::new(identifier),
        }
    }

    common_options!(missing);

    /// `toArray()`.
    pub fn to_array(&self) -> PhpArray {
        self.common.arguments("NUMERIC", None)
    }
}

php_class!(NumericField);

/// A `TAG` field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagField {
    common: Common,
    separator: PhpString,
    case_sensitive: Keyword,
    index_empty: Keyword,
}

impl TagField {
    /// `new TagField($identifier)`.
    pub fn new(identifier: impl Into<PhpString>) -> Self {
        Self {
            common: Common::new(identifier),
            separator: PhpString::from(","),
            case_sensitive: None,
            index_empty: None,
        }
    }

    common_options!(missing);

    /// `$separator`; the default is a comma.
    #[must_use]
    pub fn separator(mut self, separator: impl Into<PhpString>) -> Self {
        self.separator = separator.into();
        self
    }

    /// `$caseSensitive`.
    #[must_use]
    pub const fn case_sensitive(mut self) -> Self {
        self.case_sensitive = Some("CASESENSITIVE");
        self
    }

    /// `$allowsEmpty`: a search can find empty values.
    #[must_use]
    pub const fn allows_empty(mut self) -> Self {
        self.index_empty = Some("INDEXEMPTY");
        self
    }

    /// `toArray()`.
    pub fn to_array(&self) -> PhpArray {
        let mut arguments = self.common.arguments("TAG", None);
        if self.separator.as_bytes() != b"," {
            push(&mut arguments, "SEPARATOR");
            push(&mut arguments, self.separator.clone());
        }
        let keywords = [self.case_sensitive, self.index_empty];
        push_keywords(&mut arguments, &keywords);
        arguments
    }
}

php_class!(TagField);

/// A `TEXT` field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextField {
    common: Common,
    no_stem: Keyword,
    phonetic: PhpString,
    weight: i64,
    suffix_trie: Keyword,
    index_empty: Keyword,
}

impl TextField {
    /// `new TextField($identifier)`.
    pub fn new(identifier: impl Into<PhpString>) -> Self {
        Self {
            common: Common::new(identifier),
            no_stem: None,
            phonetic: PhpString::default(),
            weight: 1,
            suffix_trie: None,
            index_empty: None,
        }
    }

    common_options!(missing);

    /// `$noStem`: the words are not reduced to their stem.
    #[must_use]
    pub const fn no_stem(mut self) -> Self {
        self.no_stem = Some("NOSTEM");
        self
    }

    /// `$phonetic`: the matcher, such as `dm:en`.
    #[must_use]
    pub fn phonetic(mut self, phonetic: impl Into<PhpString>) -> Self {
        self.phonetic = phonetic.into();
        self
    }

    /// `$weight`; the default is 1.
    #[must_use]
    pub const fn weight(mut self, weight: i64) -> Self {
        self.weight = weight;
        self
    }

    /// `$withSuffixTrie`.
    #[must_use]
    pub const fn with_suffix_trie(mut self) -> Self {
        self.suffix_trie = Some("WITHSUFFIXTRIE");
        self
    }

    /// `$allowsEmpty`: a search can find empty values.
    #[must_use]
    pub const fn allows_empty(mut self) -> Self {
        self.index_empty = Some("INDEXEMPTY");
        self
    }

    /// `toArray()`.
    pub fn to_array(&self) -> PhpArray {
        let mut arguments = self.common.arguments("TEXT", None);
        push_keywords(&mut arguments, &[self.no_stem]);
        if !self.phonetic.is_empty() {
            push(&mut arguments, "PHONETIC");
            push(&mut arguments, self.phonetic.clone());
        }
        if self.weight != 1 {
            push(&mut arguments, "WEIGHT");
            push(&mut arguments, self.weight);
        }
        let keywords = [self.suffix_trie, self.index_empty];
        push_keywords(&mut arguments, &keywords);
        arguments
    }
}

php_class!(TextField);

/// A `VECTOR` field.
#[derive(Debug, Clone, PartialEq)]
pub struct VectorField {
    common: Common,
    algorithm: PhpString,
    attributes: PhpArray,
}

impl VectorField {
    /// `new VectorField($fieldName, $algorithm,
    /// $attributeNameValueDictionary)`: the attributes are names and
    /// values in turn.
    pub fn new(
        name: impl Into<PhpString>,
        algorithm: impl Into<PhpString>,
        attributes: impl IntoIterator<Item: Into<Value>>,
    ) -> Self {
        Self {
            common: Common::new(name),
            algorithm: algorithm.into(),
            attributes: PhpArray::list(attributes.into_iter().map(Into::into)),
        }
    }

    /// `$alias`.
    #[must_use]
    pub fn alias(mut self, alias: impl Into<PhpString>) -> Self {
        self.common.alias = alias.into();
        self
    }

    /// `toArray()`.
    pub fn to_array(&self) -> PhpArray {
        let mut arguments = self.common.arguments("VECTOR", None);
        push(&mut arguments, self.algorithm.clone());
        push(&mut arguments, count(&self.attributes));
        push_all(&mut arguments, self.attributes.values());
        arguments
    }
}

php_class!(VectorField);
