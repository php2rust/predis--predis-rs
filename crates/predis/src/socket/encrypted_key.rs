//! A private key with a passphrase, as `openssl_pkey_export()` and the
//! program `openssl` write it (PKCS #8).
//!
//! Upstream: none

use pkcs8::{EncryptedPrivateKeyInfoRef, SecretDocument};
use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};

const BEGIN: &str = "-----BEGIN ENCRYPTED PRIVATE KEY-----";
const END: &str = "-----END ENCRYPTED PRIVATE KEY-----";

/// The first encrypted key of `pem`, which can have certificates too.
pub fn find(pem: &str) -> Option<&str> {
    let start = pem.find(BEGIN)?;
    let end = start + pem[start..].find(END)? + END.len();
    Some(&pem[start..end])
}

/// The key that [`find`] gave; `None` with another passphrase.
pub fn decrypt(key: &str, passphrase: &[u8]) -> Option<PrivateKeyDer<'static>> {
    let (_, document) = SecretDocument::from_pem(key).ok()?;
    let key = EncryptedPrivateKeyInfoRef::try_from(document.as_bytes()).ok()?;
    let key = key.decrypt(passphrase).ok()?;
    let key = PrivatePkcs8KeyDer::from(key.as_bytes().to_vec());
    Some(key.into())
}

#[cfg(test)]
mod tests {
    use php2rs_compatibility_tools::hash::{Output, hash};

    use super::{decrypt, find};

    /// `openssl_pkey_export($key, $output, 'secret')` of a key that was made
    /// for this test, and the SHA-256 of the key without a passphrase.
    const KEY: &str = "\
-----BEGIN ENCRYPTED PRIVATE KEY-----
MIHjME4GCSqGSIb3DQEFDTBBMCkGCSqGSIb3DQEFDDAcBAifXcNU3VsgBwICCAAw
DAYIKoZIhvcNAgkFADAUBggqhkiG9w0DBwQIup7OgTFir8MEgZADEaJPWxHeg/CA
raK0CoTtq/riEwuJg5Cj8Q6KnNTAOYYTY2myfG9nD14WGzWrkLIORflR4ontZbRB
u4KyYEOKuJlb53m6q4TWjWKImzAWmZnEazdjGIndbTf7786EaVtb+0F7fGUb6nMk
WsVeU/TyoFd762DseRpIpUpi/ljM4ArKOr2gHYGW6Ah6nE04Ebw=
-----END ENCRYPTED PRIVATE KEY-----
";
    const SHA_256: &str = "4e5e9fedeeffd66f89166db331b4adc9d39608823eae9229144951db2f486853";

    #[test]
    fn decrypts_a_key_of_php() {
        let file = format!("-----BEGIN CERTIFICATE-----\n-----END CERTIFICATE-----\n{KEY}\n");
        let key = find(&file).unwrap();
        assert_eq!(KEY.trim_end(), key);
        let decrypted = decrypt(key, b"secret").unwrap();
        let digest = hash(b"sha256", decrypted.secret_der(), Output::Hex).unwrap();
        assert_eq!(SHA_256.as_bytes(), digest.as_bytes());
        assert!(decrypt(key, b"other").is_none());
    }
}
