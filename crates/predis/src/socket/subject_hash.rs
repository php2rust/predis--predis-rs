//! The hash of the subject of a certificate, the name of its file in a
//! `capath`: `X509_NAME_hash()` of OpenSSL, which `openssl rehash` uses.
//!
//! It is the start of the SHA-1 of the name in its canonical form: each text
//! is in UTF-8 and in lower case, without spaces at its ends, and with one
//! space in place of more.
//!
//! Upstream: none

use sha1::{Digest as _, Sha1};
use x509_parser::asn1_rs::{Any, Tag};
use x509_parser::prelude::X509Name;

const SEQUENCE: u8 = 0x30;
const SET: u8 = 0x31;
const OBJECT_IDENTIFIER: u8 = 0x06;
const UTF8_STRING: u8 = 0x0c;

/// The hash of `name`; `None` for a text that cannot be read.
pub fn subject_hash(name: &X509Name<'_>) -> Option<u32> {
    let mut canonical = Vec::new();
    for names in name.iter_rdn() {
        let parts = names.iter().map(|part| {
            let mut entry = element(OBJECT_IDENTIFIER, part.attr_type().as_bytes());
            entry.extend(canonical_value(part.attr_value())?);
            Some(element(SEQUENCE, &entry))
        });
        let mut parts = parts.collect::<Option<Vec<_>>>()?;
        parts.sort();
        canonical.extend(element(SET, &parts.concat()));
    }
    let digest = Sha1::digest(&canonical);
    let (start, _) = digest.split_first_chunk()?;
    Some(u32::from_le_bytes(*start))
}

/// An element in DER.
fn element(tag: u8, content: &[u8]) -> Vec<u8> {
    let length = content.len();
    let mut element = vec![tag];
    match u8::try_from(length) {
        Ok(length) if length < 0x80 => element.push(length),
        _ => {
            let bytes = length.to_be_bytes();
            let zeros = bytes.iter().take_while(|byte| **byte == 0).count();
            let bytes = &bytes[zeros..];
            // At most 8 bytes
            element.push(0x80 | u8::try_from(bytes.len()).unwrap_or(0x7f));
            element.extend(bytes);
        }
    }
    element.extend(content);
    element
}

/// The value of a part of a name: a text in its canonical form, and another
/// type as it is.
fn canonical_value(value: &Any<'_>) -> Option<Vec<u8>> {
    let text = match value.tag() {
        Tag::Utf8String => String::from_utf8(value.data.to_vec()).ok()?,
        Tag::PrintableString | Tag::T61String | Tag::Ia5String | Tag::VisibleString => {
            characters(value.data, 1)?
        }
        Tag::BmpString => characters(value.data, 2)?,
        Tag::UniversalString => characters(value.data, 4)?,
        tag => return Some(element(u8::try_from(tag.0).ok()?, value.data)),
    };
    // The whitespace and the letters of ASCII only
    let words = text.split(|c: char| c.is_ascii_whitespace() || c == '\x0b');
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    let text = words.join(" ").to_ascii_lowercase();
    Some(element(UTF8_STRING, text.as_bytes()))
}

/// The text of characters that have `size` bytes each.
fn characters(data: &[u8], size: usize) -> Option<String> {
    let units = data.chunks(size).map(|unit| {
        let unit = unit.iter();
        unit.fold(0, |sum, byte| (sum << 8) | u32::from(*byte))
    });
    units.map(char::from_u32).collect()
}

#[cfg(test)]
mod tests {
    use php2rs_compatibility_tools::value::base64;
    use x509_parser::prelude::{FromDer as _, X509Certificate};

    use super::subject_hash;

    /// `oracle/recorders/subject_hashes.php`.
    #[test]
    fn hashes_a_name_as_openssl() {
        for line in include_str!("../../tests/data/subject_hashes.tsv").lines() {
            let (hash, certificate) = line.split_once('\t').unwrap();
            let der = base64::decode(certificate.as_bytes());
            let (_, certificate) = X509Certificate::from_der(&der).unwrap();
            let actual = subject_hash(certificate.subject()).map(|hash| format!("{hash:08x}"));
            let subject = certificate.subject();
            assert_eq!(Some(hash.to_owned()), actual, "{subject}");
        }
    }
}
