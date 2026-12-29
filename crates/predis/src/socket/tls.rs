//! TLS over an open socket, with PHP's context options `ssl`, on rustls.
//!
//! rustls has TLS 1.2 and 1.3; PHP's OpenSSL may also offer older versions.
//! The options that it has no counterpart for ([`UNSUPPORTED`]) are refused.
//! The trusted roots are those of `cafile` or `capath`, or the system's.
//!
//! The warnings are PHP's. After its "SSL operation failed with code 1",
//! the failures that were recorded have OpenSSL's text; the others have
//! rustls's.
//!
//! Upstream: none

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::net::{IpAddr, Ipv4Addr, TcpStream};
use std::path::Path;
use std::{slice, sync};

use php2rs_compatibility_tools::hash::{Output, hash};
use php2rs_compatibility_tools::value::error_handler::{self, ErrorLevel};
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, ops};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::{Resumption, WebPkiServerVerifier};
use rustls::crypto::{self, CryptoProvider};
use rustls::pki_types::pem::PemObject as _;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::{
    CertificateError, ClientConfig, ClientConnection, DigitallySignedStruct, Error as TlsError,
    InvalidMessage, RootCertStore, SignatureScheme, StreamOwned, SupportedProtocolVersion, version,
};
use x509_parser::oid_registry::OID_X509_EXT_BASIC_CONSTRAINTS;
use x509_parser::prelude::{FromDer as _, GeneralName, ParsedExtension, X509Certificate};

use super::encrypted_key;
use super::subject_hash::subject_hash;

/// `STREAM_CRYPTO_METHOD_TLS_CLIENT`: TLS 1.0 to 1.3.
const METHOD_TLS_CLIENT: i64 = 121;
/// The bit of TLS 1.2 in `STREAM_CRYPTO_METHOD_*`.
const TLS_1_2: i64 = 32;
/// The bit of TLS 1.3.
const TLS_1_3: i64 = 64;

/// The options of PHP that this module refuses.
const UNSUPPORTED: [&str; 2] = ["ciphers", "security_level"];

/// A TLS connection.
pub type TlsStream = StreamOwned<ClientConnection, TcpStream>;

#[expect(
    clippy::disallowed_types,
    reason = "rustls shares its configuration and its verifiers between connections"
)]
type Shared<T> = sync::Arc<T>;

/// Why there is no TLS.
#[derive(Debug)]
pub enum Refused {
    /// The handshake, a certificate or an option, after PHP's warning.
    Failed,
    /// What an error handler threw for the warning.
    Thrown(Thrown),
    /// An option that rustls has no counterpart for.
    Unsupported(String),
}

impl From<Thrown> for Refused {
    fn from(thrown: Thrown) -> Self {
        Self::Thrown(thrown)
    }
}

fn warn(message: &str) -> Result<(), Thrown> {
    let message = format!("stream_socket_enable_crypto(): {message}");
    error_handler::trigger(ErrorLevel::Warning, message)?;
    Ok(())
}

/// Raises `message` and refuses.
fn refuse<T>(message: &str) -> Result<T, Refused> {
    warn(message)?;
    Err(Refused::Failed)
}

/// Raises a warning that PHP gives without the function, and refuses.
fn refuse_plainly<T>(message: String) -> Result<T, Refused> {
    error_handler::trigger(ErrorLevel::Warning, message)?;
    Err(Refused::Failed)
}

/// Refuses with what OpenSSL says, or rustls.
fn refuse_error<T>(error: &TlsError) -> Result<T, Refused> {
    let text = match error {
        TlsError::InvalidCertificate(_) => "error:0A000086:SSL routines::certificate verify failed",
        TlsError::InvalidMessage(InvalidMessage::InvalidContentType) => {
            "error:0A00010B:SSL routines::wrong version number"
        }
        other => &other.to_string(),
    };
    refuse(&format!(
        "SSL operation failed with code 1. OpenSSL Error messages:\n{text}"
    ))
}

/// The context options `ssl`.
#[derive(Clone, Copy)]
struct Options<'a>(&'a PhpArray);

impl<'a> Options<'a> {
    fn get(self, name: &str) -> Option<&'a Value> {
        self.0.get(&Key::from(name))
    }

    fn text(self, name: &str) -> Result<Option<String>, Thrown> {
        let text = self.get(name).map(ops::to_string).transpose()?;
        Ok(text.map(|text| text.to_string_lossy().into_owned()))
    }

    fn is_on(self, name: &str, default: bool) -> bool {
        self.get(name).map_or(default, Value::is_truthy)
    }
}

/// Encrypts `socket` and checks the other side, whose name is `host` without
/// the option `peer_name`.
pub fn connect(socket: TcpStream, options: &PhpArray, host: &str) -> Result<TlsStream, Refused> {
    let options = Options(options);
    if let Some(name) = UNSUPPORTED
        .iter()
        .find(|name| options.get(name).is_some_and(|value| !value.is_null()))
    {
        return Err(Refused::Unsupported(format!(
            "The SSL context option `{name}` is not supported"
        )));
    }
    let peer_name = options.text("peer_name")?;
    let peer_name = peer_name.unwrap_or_else(|| host.to_owned());
    // check_name() compares the name; here it is what the client asks for,
    // which rustls does for hosts only.
    let name = ServerName::try_from(peer_name.clone())
        .unwrap_or_else(|_| ServerName::IpAddress(Ipv4Addr::UNSPECIFIED.into()));
    let connection = match ClientConnection::new(Shared::new(config(options)?), name) {
        Ok(connection) => connection,
        Err(error) => return refuse_error(&error),
    };
    let mut stream = StreamOwned::new(connection, socket);
    while stream.conn.is_handshaking() {
        if let Err(error) = stream.conn.complete_io(&mut stream.sock) {
            return refuse_handshake(&error);
        }
    }
    let certificates = stream.conn.peer_certificates().unwrap_or_default();
    let Some(certificate) = certificates.first() else {
        return refuse("Could not get peer certificate");
    };
    if let Some(expected) = options.get("peer_fingerprint") {
        check_fingerprint(certificate, expected)?;
    }
    if options.is_on("verify_peer_name", true) {
        check_name(certificate, &peer_name)?;
    }
    Ok(stream)
}

fn refuse_handshake<T>(error: &io::Error) -> Result<T, Refused> {
    let refusal = error
        .get_ref()
        .and_then(|error| error.downcast_ref::<TlsError>());
    match (refusal, error.kind()) {
        (Some(error), _) => refuse_error(error),
        (None, ErrorKind::WouldBlock | ErrorKind::TimedOut) => refuse("SSL: Handshake timed out"),
        (None, _) => refuse("SSL: Connection reset by peer"),
    }
}

/// The bits of `STREAM_CRYPTO_METHOD_*` that `min_proto_version` and
/// `max_proto_version` (`STREAM_CRYPTO_PROTO_*`, the same bits) leave.
fn limited(method: i64, options: Options<'_>) -> i64 {
    const PROTOCOLS: [i64; 4] = [8, 16, TLS_1_2, TLS_1_3];
    let limit = |name| {
        let value = options.get(name).filter(|value| !value.is_null());
        value.map(ops::to_int)
    };
    let all = PROTOCOLS.iter().sum::<i64>();
    let min = limit("min_proto_version").filter(|min| PROTOCOLS.contains(min));
    let above = min.map_or(all, |min| all & !(min - 1));
    // PHP leaves nothing for a maximum that is not a protocol.
    let below = limit("max_proto_version").map_or(all, |max| {
        if PROTOCOLS.contains(&max) {
            all & (2 * max - 1)
        } else {
            0
        }
    });
    let limited = method & above & below;
    // As recorded: without any protocol left, PHP offers the newest one.
    if limited == 0 && method & all != 0 {
        TLS_1_3
    } else {
        limited
    }
}

/// The versions of `crypto_type`, `min_proto_version` and
/// `max_proto_version`.
fn versions(options: Options<'_>) -> Result<Vec<&'static SupportedProtocolVersion>, Refused> {
    let method = options
        .get("crypto_type")
        .map_or(METHOD_TLS_CLIENT, ops::to_int);
    let method = limited(method, options);
    let versions: Vec<_> = [(TLS_1_2, &version::TLS12), (TLS_1_3, &version::TLS13)]
        .into_iter()
        .filter(|(bit, _)| method & bit != 0)
        .map(|(_, version)| version)
        .collect();
    if versions.is_empty() {
        return Err(Refused::Unsupported(
            "The SSL context options `crypto_type`, `min_proto_version` and `max_proto_version` have to allow TLS 1.2 or 1.3".to_owned(),
        ));
    }
    Ok(versions)
}

#[expect(
    deprecated,
    reason = "ring's provider has no post-quantum key exchange; the other provider needs CMake to build"
)]
fn provider() -> CryptoProvider {
    crypto::ring::default_provider()
}

fn config(options: Options<'_>) -> Result<ClientConfig, Refused> {
    let provider = Shared::new(provider());
    let builder = ClientConfig::builder_with_provider(Shared::clone(&provider))
        .with_protocol_versions(&versions(options)?);
    let builder = match builder {
        Ok(builder) => builder,
        Err(error) => return refuse_error(&error),
    };
    let trust = if options.is_on("verify_peer", true) {
        let authorities = authorities(options)?;
        Some(Trust {
            authorities,
            allows_self_signed: options.is_on("allow_self_signed", false),
            // PHP reads null as 0, and has no limit below 0.
            depth: options
                .get("verify_depth")
                .and_then(|depth| usize::try_from(ops::to_int(depth)).ok()),
        })
    } else {
        None
    };
    let verifier = Verifier { trust, provider };
    let builder = builder
        .dangerous()
        .with_custom_certificate_verifier(Shared::new(verifier));
    let mut config = match options.text("local_cert")? {
        None => builder.with_no_client_auth(),
        Some(file) => {
            let (certificates, key) = client_certificate(options, &file)?;
            match builder.with_client_auth_cert(certificates, key) {
                Ok(config) => config,
                Err(error) => return refuse_error(&error),
            }
        }
    };
    config.enable_sni = options.is_on("SNI_enabled", true);
    // Each connection has its own configuration.
    config.resumption = Resumption::disabled();
    Ok(config)
}

/// The certificates of a PEM file.
fn certificates(file: impl AsRef<Path>) -> Vec<CertificateDer<'static>> {
    let certificates = CertificateDer::pem_file_iter(file);
    let certificates = certificates.into_iter().flatten();
    certificates.filter_map(Result::ok).collect()
}

/// The authorities of a `capath`: OpenSSL takes only the files in it that
/// have the hash of their certificate's subject as their name, with a number
/// from 0 on for each certificate of the same hash.
fn authorities_in(directory: &str) -> Vec<CertificateDer<'static>> {
    let files = Path::new(directory).read_dir().into_iter().flatten();
    let hashes: BTreeSet<_> = files
        .filter_map(|file| {
            let name = file.ok()?.file_name().into_string().ok()?;
            name.strip_suffix(".0").map(str::to_owned)
        })
        .collect();
    let mut authorities = Vec::new();
    for hash in hashes {
        let files = (0..).map(|number| Path::new(directory).join(format!("{hash}.{number}")));
        for file in files.take_while(|file| file.exists()) {
            let certificates = certificates(&file);
            authorities.extend(certificates.into_iter().filter(|der| {
                let read = X509Certificate::from_der(der);
                read.is_ok_and(|(_, certificate)| {
                    let subject = subject_hash(certificate.subject());
                    subject.is_some_and(|subject| format!("{subject:08x}") == hash)
                })
            }));
        }
    }
    authorities
}

/// `cafile`, or `capath` without it, or the system's authorities.
fn authorities(options: Options<'_>) -> Result<Vec<CertificateDer<'static>>, Refused> {
    let Some(file) = options.text("cafile")? else {
        return Ok(options.text("capath")?.map_or_else(
            || rustls_native_certs::load_native_certs().certs,
            |directory| authorities_in(&directory),
        ));
    };
    if File::open(&file).is_err() {
        return refuse_plainly(format!("failed loading cafile stream: `{file}'"));
    }
    let authorities = certificates(&file);
    if authorities.is_empty() {
        return refuse_plainly(format!("no valid certs found cafile stream: `{file}'"));
    }
    Ok(authorities)
}

/// `local_cert`, with its key from `local_pk` or the same file.
fn client_certificate(
    options: Options<'_>,
    file: &str,
) -> Result<(Vec<CertificateDer<'static>>, PrivateKeyDer<'static>), Refused> {
    let certificates = certificates(file);
    if certificates.is_empty() {
        return refuse(&format!(
            "Unable to set local cert chain file `{file}'; Check that your cafile/capath settings include details of your certificate and its issuer"
        ));
    }
    let key_file = options.text("local_pk")?;
    let key_file = key_file.as_deref().unwrap_or(file);
    if let Ok(key) = PrivateKeyDer::from_pem_file(key_file) {
        return Ok((certificates, key));
    }
    let pem = fs::read_to_string(key_file).unwrap_or_default();
    let passphrase = options.text("passphrase")?;
    if let Some(passphrase) = passphrase.filter(|passphrase| !passphrase.is_empty()) {
        if let Some(key) = encrypted_key::find(&pem) {
            if let Some(key) = encrypted_key::decrypt(key, passphrase.as_bytes()) {
                return Ok((certificates, key));
            }
        } else if pem.contains("Proc-Type: 4,ENCRYPTED") {
            return Err(Refused::Unsupported(
                "The private key has the old encryption of OpenSSL: `openssl pkcs8 -topk8` writes it in the new one"
                    .to_owned(),
            ));
        }
    }
    refuse(&format!("Unable to set private key file `{key_file}'"))
}

/// The digests that a fingerprint may have.
const DIGESTS: [&str; 5] = ["md5", "sha1", "sha256", "sha384", "sha512"];

/// Whether the digest of `certificate` is `expected`, in hexadecimal.
fn has_fingerprint(certificate: &[u8], algorithm: &str, expected: &Value) -> bool {
    let digest = hash(algorithm.as_bytes(), certificate, Output::Hex);
    let expected = expected.to_php_string().unwrap_or_default();
    digest.is_ok_and(|digest| digest.as_bytes().eq_ignore_ascii_case(expected.as_bytes()))
}

/// The fingerprints of a list by algorithm, all of which have to match.
fn has_fingerprints(certificate: &[u8], expected: &PhpArray) -> Result<bool, Refused> {
    const INVALID: &str = "Invalid peer_fingerprint array; [algo => fingerprint] form required";
    if expected.is_empty() {
        warn(INVALID)?;
        return Ok(false);
    }
    for (algorithm, expected) in expected {
        let (Key::Str(algorithm), Value::String(_)) = (algorithm, expected) else {
            warn(INVALID)?;
            return Ok(false);
        };
        let algorithm = algorithm.to_string_lossy().to_ascii_lowercase();
        if !DIGESTS.contains(&&*algorithm) {
            warn("Unknown digest algorithm")?;
            return Ok(false);
        }
        if !has_fingerprint(certificate, &algorithm, expected) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// `peer_fingerprint`: an MD5 or SHA-1 as a string, or a list.
fn check_fingerprint(certificate: &[u8], expected: &Value) -> Result<(), Refused> {
    let is_match = match expected {
        Value::String(text) => match text.len() {
            32 => has_fingerprint(certificate, "md5", expected),
            40 => has_fingerprint(certificate, "sha1", expected),
            _ => false,
        },
        Value::Array(list) => has_fingerprints(certificate, list)?,
        _ => return refuse("Expected peer fingerprint must be a string or an array"),
    };
    if is_match {
        return Ok(());
    }
    refuse("peer_fingerprint match failure")
}

/// `verify_peer_name`: the hosts and addresses among the alternative names
/// when there are any, else the common name, the only one that the
/// certificates of Redis' own `gen-test-certs.sh` have.
fn check_name(certificate: &[u8], expected: &str) -> Result<(), Refused> {
    let Ok((_, certificate)) = X509Certificate::from_der(certificate) else {
        return refuse("Could not get peer certificate");
    };
    let names = match certificate.subject_alternative_name() {
        Ok(None) => &[][..],
        Ok(Some(extension)) => &extension.value.general_names,
        Err(_) => return refuse_name(expected),
    };
    let address = expected.parse().ok().map(|address| match address {
        IpAddr::V4(address) => address.octets().to_vec(),
        IpAddr::V6(address) => address.octets().to_vec(),
    });
    let mut is_named = false;
    for name in names {
        let is_expected = match name {
            GeneralName::DNSName(name) => is_name(expected.as_bytes(), name.as_bytes()),
            GeneralName::IPAddress(name) => address.as_deref() == Some(*name),
            GeneralName::Invalid(..) => false,
            _ => continue,
        };
        if is_expected {
            return Ok(());
        }
        is_named = true;
    }
    if is_named {
        return refuse_name(expected);
    }
    let Some(name) = certificate.subject().iter_common_name().next() else {
        return refuse("Unable to locate peer certificate CN");
    };
    if is_name(expected.as_bytes(), name.as_slice()) {
        return Ok(());
    }
    let name = String::from_utf8_lossy(name.as_slice());
    refuse(&format!(
        "Peer certificate CN=`{name}' did not match expected CN=`{expected}'"
    ))
}

fn refuse_name(expected: &str) -> Result<(), Refused> {
    refuse(&format!(
        "Peer certificate subjectAltName did not match expected name `{expected}'"
    ))
}

/// Whether a certificate's `pattern` names `name`: the same, or with `*` in
/// its first label for a part of one label.
fn is_name(name: &[u8], pattern: &[u8]) -> bool {
    if name.eq_ignore_ascii_case(pattern) {
        return true;
    }
    let Some(star) = pattern.iter().position(|&byte| byte == b'*') else {
        return false;
    };
    let (before, after) = (&pattern[..star], &pattern[star + 1..]);
    let is_wildcard = !before.contains(&b'.') && after.contains(&b'.');
    if !is_wildcard || name.len() < before.len() + after.len() {
        return false;
    }
    let (start, rest) = name.split_at(before.len());
    let (label, end) = rest.split_at(rest.len() - after.len());
    start.eq_ignore_ascii_case(before) && end.eq_ignore_ascii_case(after) && !label.contains(&b'.')
}

/// Whom `verify_peer` trusts.
#[derive(Debug)]
struct Trust {
    authorities: Vec<CertificateDer<'static>>,
    /// `allow_self_signed`.
    allows_self_signed: bool,
    /// `verify_depth`: how many authorities a chain may have, the root
    /// included.
    depth: Option<usize>,
}

/// Whether the certificate is its own issuer.
fn is_self_issued(certificate: &X509Certificate<'_>) -> bool {
    certificate.subject().as_raw() == certificate.issuer().as_raw()
}

/// Whether the certificate is for servers, or for anything.
fn is_for_servers(certificate: &X509Certificate<'_>) -> bool {
    certificate
        .extended_key_usage()
        .is_ok_and(|usage| usage.is_none_or(|usage| usage.value.any || usage.value.server_auth))
}

/// Whether the certificate may sign others now, with at most `below`
/// authorities between it and the server's. What cannot be read counts
/// against it.
fn is_authority(certificate: &X509Certificate<'_>, below: usize) -> bool {
    let constraints = certificate.get_extension_unique(&OID_X509_EXT_BASIC_CONSTRAINTS);
    let Ok(Some(constraints)) = constraints else {
        return false;
    };
    let ParsedExtension::BasicConstraints(constraints) = constraints.parsed_extension() else {
        return false;
    };
    let limit = constraints.path_len_constraint;
    let may_sign = certificate
        .key_usage()
        .is_ok_and(|usage| usage.is_none_or(|usage| usage.value.key_cert_sign()));
    constraints.ca
        && limit.is_none_or(|limit| usize::try_from(limit).is_ok_and(|limit| below <= limit))
        && may_sign
        && is_for_servers(certificate)
        && certificate.validity().is_valid()
}

/// The certificates that can be read.
fn parsed<'a>(ders: &'a [CertificateDer<'_>]) -> Vec<X509Certificate<'a>> {
    let read = ders.iter().map(|der| X509Certificate::from_der(der));
    read.filter_map(|read| Some(read.ok()?.1)).collect()
}

/// Whether `issuer` has signed `certificate`.
fn is_issuer(issuer: &X509Certificate<'_>, certificate: &X509Certificate<'_>) -> bool {
    issuer.subject().as_raw() == certificate.issuer().as_raw()
        && certificate
            .verify_signature(Some(issuer.public_key()))
            .is_ok()
}

impl Trust {
    /// Whether a chain from `certificate` over `others` to a root is within
    /// `verify_depth`.
    fn is_within_depth(
        &self,
        certificate: &CertificateDer<'_>,
        others: &[CertificateDer<'_>],
    ) -> bool {
        let Some(depth) = self.depth else {
            return true;
        };
        let roots = parsed(&self.authorities);
        let mut others = parsed(others);
        let mut level = parsed(slice::from_ref(certificate));
        for _ in 0..depth {
            let is_signed_by = |issuer: &X509Certificate<'_>| {
                level
                    .iter()
                    .any(|certificate| is_issuer(issuer, certificate))
            };
            if roots
                .iter()
                .any(|root| is_self_issued(root) && is_signed_by(root))
            {
                return true;
            }
            let (above, rest) = others.into_iter().partition(is_signed_by);
            (level, others) = (above, rest);
        }
        false
    }

    /// What rustls does not ask of an authority but OpenSSL does: that it is
    /// its own issuer, has the right to sign, and is valid today. One that
    /// another has signed is added to `others`, as no end of a chain.
    ///
    /// The authorities below one are counted as all that there are, so that
    /// one with a limit may be refused where OpenSSL takes it.
    fn roots<'a>(&'a self, others: &mut Vec<CertificateDer<'a>>) -> RootCertStore {
        let read = self.authorities.iter().filter_map(|der| {
            let (_, certificate) = X509Certificate::from_der(der).ok()?;
            Some((der, certificate))
        });
        let (roots, signed): (Vec<_>, Vec<_>) =
            read.partition(|(_, certificate)| is_self_issued(certificate));
        others.extend(signed.into_iter().map(|(der, _)| der.clone()));
        let roots = roots.into_iter();
        let roots = roots.filter(|(_, certificate)| is_authority(certificate, others.len()));
        let mut store = RootCertStore::empty();
        store.add_parsable_certificates(roots.map(|(der, _)| der.clone()));
        store
    }

    /// Whether the certificate is its own issuer and is trusted itself: it
    /// is one of the authorities, or with `allow_self_signed` signed with
    /// its own key. rustls refuses it when it may sign others too, as
    /// `openssl req -x509` makes it.
    fn takes_self_signed(&self, der: &CertificateDer<'_>) -> bool {
        let Ok((_, certificate)) = X509Certificate::from_der(der) else {
            return false;
        };
        let is_trusted = self.authorities.contains(der)
            || (self.allows_self_signed && certificate.verify_signature(None).is_ok());
        is_self_issued(&certificate)
            && is_trusted
            && is_for_servers(&certificate)
            && certificate.validity().is_valid()
    }
}

/// Checks who signed the certificate; [`check_name`] checks whose it is.
#[derive(Debug)]
struct Verifier {
    /// `None` with `verify_peer` off.
    trust: Option<Trust>,
    provider: Shared<CryptoProvider>,
}

const fn is_name_error(error: &TlsError) -> bool {
    matches!(
        error,
        TlsError::InvalidCertificate(
            CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. }
        )
    )
}

impl ServerCertVerifier for Verifier {
    fn verify_server_cert(
        &self,
        certificate: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, TlsError> {
        let Some(trust) = &self.trust else {
            return Ok(ServerCertVerified::assertion());
        };
        if trust.takes_self_signed(certificate) {
            return Ok(ServerCertVerified::assertion());
        }
        let mut others = intermediates.to_vec();
        let roots = Shared::new(trust.roots(&mut others));
        let provider = Shared::clone(&self.provider);
        // Without any authority there is no verifier.
        let verifier = WebPkiServerVerifier::builder_with_provider(roots, provider)
            .build()
            .map_err(|_| CertificateError::UnknownIssuer)?;
        if !trust.is_within_depth(certificate, &others) {
            return Err(CertificateError::UnknownIssuer.into());
        }
        match verifier.verify_server_cert(certificate, &others, name, ocsp_response, now) {
            // The name is what rustls checks last.
            Err(error) if is_name_error(&error) => Ok(ServerCertVerified::assertion()),
            result => result,
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        let algorithms = &self.provider.signature_verification_algorithms;
        crypto::verify_tls12_signature(message, certificate, signature, algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        let algorithms = &self.provider.signature_verification_algorithms;
        crypto::verify_tls13_signature(message, certificate, signature, algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}
