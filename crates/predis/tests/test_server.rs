//! A server for one connection, with a scripted answer, and the
//! certificates that its TLS has.
//!
//! Upstream: none

use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::thread::{self, JoinHandle};
use std::time::Duration;
use std::{env, fs, process};

use pkcs8::{LineEnding, PrivateKeyInfoRef, SecretDocument};
use rcgen::{CertificateParams, DnType, IsCa, Issuer, KeyPair};
use rustls::pki_types::pem::PemObject as _;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned, crypto};

use crate::mock_connection::Shared;

/// The name in each certificate.
pub const NAME: &str = "redis.test";

/// A certificate with its key, in a file that is made for the run.
#[derive(Debug)]
pub struct Certificate {
    file: PathBuf,
    /// The certificate and, after it, the authorities below the root.
    chain: Vec<CertificateDer<'static>>,
}

/// What a certificate for [`NAME`] has: alternative names, or only the
/// common name.
fn params(alternative_names: &[&str], is_ca: IsCa) -> CertificateParams {
    let names = alternative_names.iter().map(|name| (*name).to_owned());
    let mut params = CertificateParams::new(names.collect::<Vec<_>>()).unwrap();
    params.distinguished_name.push(DnType::CommonName, NAME);
    params.is_ca = is_ca;
    params
}

impl Certificate {
    /// The certificate `name` for [`NAME`], signed by itself.
    pub fn new(name: &str, alternative_names: &[&str], is_ca: IsCa) -> Self {
        let key = KeyPair::generate().unwrap();
        let certificate = params(alternative_names, is_ca).self_signed(&key).unwrap();
        Self::write(name, &certificate, &key, &[])
    }

    /// A certificate for [`NAME`] and the authorities that signed it: the
    /// first one itself, and each the next one.
    pub fn signed(name: &str, authorities: Vec<CertificateParams>) -> (Self, Vec<Self>) {
        let leaf = params(&[NAME], IsCa::ExplicitNoCa);
        let mut made: Vec<Self> = Vec::new();
        let mut issuer: Option<Issuer<'_, KeyPair>> = None;
        for (index, mut params) in authorities.into_iter().chain([leaf]).enumerate() {
            let name = format!("{name}-{index}");
            if params.distinguished_name.get(&DnType::CommonName).is_none() {
                params.distinguished_name.push(DnType::CommonName, &name);
            }
            let key = KeyPair::generate().unwrap();
            let certificate = issuer.as_ref().map_or_else(
                || params.self_signed(&key),
                |issuer| params.signed_by(&key, issuer),
            );
            // All but the first one, the nearest first.
            let above = made
                .iter()
                .skip(1)
                .rev()
                .map(|above| above.chain[0].clone());
            let above: Vec<_> = above.collect();
            made.push(Self::write(&name, &certificate.unwrap(), &key, &above));
            issuer = Some(Issuer::new(params, key));
        }
        (made.pop().unwrap(), made)
    }

    fn write(
        name: &str,
        certificate: &rcgen::Certificate,
        key: &KeyPair,
        above: &[CertificateDer<'static>],
    ) -> Self {
        let file = env::temp_dir().join(format!("predis-{}-{name}.pem", process::id()));
        fs::write(&file, certificate.pem() + &key.serialize_pem()).unwrap();
        let mut chain = vec![certificate.der().clone()];
        chain.extend_from_slice(above);
        Self { file, chain }
    }

    pub fn path(&self) -> &str {
        self.file.to_str().unwrap()
    }

    /// The certificate with its key encrypted, in a file of its own.
    pub fn encrypted(&self, passphrase: &str) -> Self {
        let pem = fs::read_to_string(&self.file).unwrap();
        let (certificate, key) = pem.split_at(pem.find("-----BEGIN PRIVATE KEY").unwrap());
        let (_, key) = SecretDocument::from_pem(key).unwrap();
        let key = PrivateKeyInfoRef::try_from(key.as_bytes()).unwrap();
        let key = key.encrypt(passphrase).unwrap();
        let key = key.to_pem("ENCRYPTED PRIVATE KEY", LineEnding::LF).unwrap();
        let file = self.file.with_extension("encrypted.pem");
        fs::write(&file, certificate.to_owned() + &key).unwrap();
        Self {
            file,
            chain: self.chain.clone(),
        }
    }

    /// A new directory `name` with the certificate in `file`.
    pub fn directory(&self, name: &str, file: Option<&str>) -> Directory {
        let directory = self.file.with_extension(name);
        fs::create_dir(&directory).unwrap();
        if let Some(file) = file {
            fs::copy(&self.file, directory.join(file)).unwrap();
        }
        Directory(directory)
    }

    pub fn der(&self) -> &[u8] {
        &self.chain[0]
    }

    fn server(&self) -> ServerConfig {
        let key = PrivateKeyDer::from_pem_file(&self.file).unwrap();
        #[expect(deprecated, reason = "the provider of the crate itself")]
        let provider = crypto::ring::default_provider();
        ServerConfig::builder_with_provider(Shared::new(provider))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(self.chain.clone(), key)
            .unwrap()
    }
}

impl Drop for Certificate {
    fn drop(&mut self) {
        // The file may be gone.
        let _ = fs::remove_file(&self.file);
    }
}

/// A directory that is made for the run.
pub struct Directory(PathBuf);

impl Directory {
    pub fn path(&self) -> &str {
        self.0.to_str().unwrap()
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// What the server does after its answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Then {
    /// Closes the connection.
    Closes,
    /// Waits for the client to close it.
    Waits,
}

#[derive(Debug)]
pub struct TestServer {
    pub port: u16,
    thread: JoinHandle<Vec<u8>>,
}

impl TestServer {
    /// Answers the first bytes of the client with `answer`.
    pub fn new(answer: impl Into<Vec<u8>>, then: Then, tls: Option<&Certificate>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (answer, tls) = (answer.into(), tls.map(Certificate::server));
        let thread = thread::spawn(move || {
            let (socket, _) = listener.accept().unwrap();
            let received = match tls {
                None => serve(socket, &answer, then),
                Some(config) => {
                    let connection = ServerConnection::new(Shared::new(config)).unwrap();
                    serve(StreamOwned::new(connection, socket), &answer, then)
                }
            };
            // A client that refuses the certificate ends the connection.
            received.unwrap_or_default()
        });
        Self { port, thread }
    }

    /// What the client has sent, after the end of the connection.
    pub fn received(self) -> String {
        String::from_utf8_lossy(&self.thread.join().unwrap()).into_owned()
    }

    /// The URI of the server.
    pub fn uri(&self) -> String {
        format!("tcp://127.0.0.1:{}", self.port)
    }
}

fn serve(mut client: impl Read + Write, answer: &[u8], then: Then) -> io::Result<Vec<u8>> {
    let mut received = vec![0; 4096];
    let count = client.read(&mut received)?;
    received.truncate(count);
    client.write_all(answer)?;
    client.flush()?;
    if then == Then::Waits {
        // With TLS the end may come without its closing message.
        let _ = client.read_to_end(&mut received);
    } else {
        // Until the client waits for more, as in the recorder: it looks at
        // the end of the connection before each line.
        thread::sleep(Duration::from_millis(200));
    }
    Ok(received)
}

/// A server that takes connections and gives no answer, for as long as the
/// value is there.
#[derive(Debug)]
pub struct Silent(TcpListener);

impl Silent {
    pub fn new() -> Self {
        Self(TcpListener::bind("127.0.0.1:0").unwrap())
    }

    pub fn port(&self) -> u16 {
        self.0.local_addr().unwrap().port()
    }

    /// The next connection.
    pub fn accept(&self) -> TcpStream {
        self.0.accept().unwrap().0
    }
}
