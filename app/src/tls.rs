//! TLS for Telnet over TLS (CONN-12), with rustls and ring.
//!
//! Most BBSes make their own certificate rather than buy one, so a
//! certificate that no authority vouches for isn't refused: the handshake
//! records it, and the connection asks the user to trust its fingerprint
//! the first time, as SSH does with host keys. A certificate from an
//! authority the system's list trusts, for the right name, connects
//! without asking. Either way the board must prove it holds the
//! certificate's key (the handshake signatures are always checked), and
//! nothing is sent to the board before the answer.

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rustls::client::WebPkiServerVerifier;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, WebPkiSupportedAlgorithms};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{
    ClientConfig, ClientConnection, DigitallySignedStruct, RootCertStore, SignatureScheme,
};

/// What the handshake learned about the board's certificate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    /// `SHA256:` and the base64 of the certificate's SHA-256, as stored
    /// in `Config::tls_certs`.
    pub fingerprint: String,
    /// An authority in the root list vouches for it, for this host name,
    /// and it's in date.
    pub authority: bool,
}

/// The fingerprint shown for a certificate and kept for it.
pub fn fingerprint(cert: &[u8]) -> String {
    use base64::Engine;
    let digest = ring::digest::digest(&ring::digest::SHA256, cert);
    format!(
        "SHA256:{}",
        base64::engine::general_purpose::STANDARD_NO_PAD.encode(digest.as_ref())
    )
}

/// Accepts any certificate the board proves it holds, noting whether an
/// authority vouches for it.
#[derive(Debug)]
struct Recorder {
    /// `None` with no authorities to check against.
    webpki: Option<Arc<WebPkiServerVerifier>>,
    algorithms: WebPkiSupportedAlgorithms,
    seen: Mutex<Option<Seen>>,
}

impl ServerCertVerifier for Recorder {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let authority = self.webpki.as_ref().is_some_and(|w| {
            w.verify_server_cert(end_entity, intermediates, server_name, ocsp, now)
                .is_ok()
        });
        if let Ok(mut seen) = self.seen.lock() {
            *seen = Some(Seen {
                fingerprint: fingerprint(end_entity),
                authority,
            });
        }
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

/// The authorities trusted without asking: the Mozilla list that ships
/// with webpki-roots (the same one the update checker uses).
pub fn system_roots() -> RootCertStore {
    RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    }
}

/// rustls's *ring* provider. rustls marks it deprecated only because it
/// has no post-quantum key exchange; the alternative (aws-lc-rs) needs a C
/// and CMake toolchain on every platform we build for, and the update
/// checker's ureq already uses *ring*.
#[allow(deprecated)]
pub fn provider() -> CryptoProvider {
    rustls::crypto::ring::default_provider()
}

/// A TLS stream over a connected socket, after a finished handshake.
pub type Stream = rustls::StreamOwned<ClientConnection, TcpStream>;

/// Shake hands with the board on `sock`, giving up after `timeout`.
/// Returns the stream and what was learned about the certificate.
pub fn handshake(
    sock: TcpStream,
    host: &str,
    roots: RootCertStore,
    timeout: Duration,
) -> Result<(Stream, Seen), String> {
    let provider = Arc::new(provider());
    let recorder = Arc::new(recorder(provider.clone(), roots)?);
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .dangerous()
        .with_custom_certificate_verifier(recorder.clone())
        .with_no_client_auth();
    let name = ServerName::try_from(host.to_string()).map_err(|_| "host name".to_string())?;
    let conn = ClientConnection::new(Arc::new(config), name).map_err(|e| e.to_string())?;
    let mut stream = rustls::StreamOwned::new(conn, sock);
    stream.sock.set_read_timeout(Some(timeout)).ok();
    stream.sock.set_write_timeout(Some(timeout)).ok();
    while stream.conn.is_handshaking() {
        stream
            .conn
            .complete_io(&mut stream.sock)
            .map_err(|e| match e.kind() {
                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => "timeout".to_string(),
                _ => short_error(&e),
            })?;
    }
    stream.sock.set_write_timeout(None).ok();
    let seen = recorder
        .seen
        .lock()
        .ok()
        .and_then(|s| s.clone())
        .ok_or("no certificate")?;
    Ok((stream, seen))
}

fn recorder(provider: Arc<CryptoProvider>, roots: RootCertStore) -> Result<Recorder, String> {
    let algorithms = provider.signature_verification_algorithms;
    let webpki = if roots.is_empty() {
        None
    } else {
        Some(
            WebPkiServerVerifier::builder_with_provider(Arc::new(roots), provider)
                .build()
                .map_err(|e| e.to_string())?,
        )
    };
    Ok(Recorder {
        webpki,
        algorithms,
        seen: Mutex::new(None),
    })
}

/// rustls's message for a failed handshake, without the `io` wrapping.
pub fn short_error(e: &io::Error) -> String {
    match e.get_ref() {
        Some(inner) => inner.to_string(),
        None => e.to_string(),
    }
}

/// A connected line: plain TCP or TLS. A WebSocket runs over either.
pub enum Line {
    Plain(TcpStream),
    Tls(Box<Stream>),
}

impl Line {
    pub fn socket(&self) -> &TcpStream {
        match self {
            Line::Plain(s) => s,
            Line::Tls(t) => &t.sock,
        }
    }

    /// Say goodbye properly (TLS's close_notify) before hanging up.
    pub fn close(&mut self) {
        if let Line::Tls(t) = self {
            t.conn.send_close_notify();
            let _ = t.flush();
        }
    }
}

impl Read for Line {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Line::Plain(s) => s.read(buf),
            Line::Tls(t) => t.read(buf),
        }
    }
}

impl Write for Line {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Line::Plain(s) => s.write(buf),
            Line::Tls(t) => t.write(buf),
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        match self {
            Line::Plain(s) => s.flush(),
            Line::Tls(t) => t.flush(),
        }
    }
}

/// Whether an I/O error only means "nothing yet" (the poll timeout).
pub fn would_block(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted
    )
}

/// Read and write a stream from one thread: typed bytes arrive on
/// `outgoing`, and `incoming` gets what the board sends. The socket must
/// have a short read timeout, which is how writes get their turn. Returns
/// why the line ended: `Ok` when `outgoing` closed (the user hung up),
/// else the reason the board's side ended.
pub fn pump<S: Read + Write>(
    stream: &mut S,
    outgoing: &std::sync::mpsc::Receiver<crate::line::Piece>,
    mut incoming: impl FnMut(Vec<u8>) -> bool,
) -> Result<(), String> {
    use std::sync::mpsc::TryRecvError;
    let mut buf = [0u8; 4096];
    loop {
        loop {
            match outgoing.try_recv() {
                Ok(bytes) => {
                    stream.write_all(&bytes).map_err(|e| e.to_string())?;
                    stream.flush().map_err(|e| e.to_string())?;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Ok(()),
            }
        }
        match stream.read(&mut buf) {
            Ok(0) => return Err("connection dropped".into()),
            Ok(n) => {
                if !incoming(buf[..n].to_vec()) {
                    return Ok(());
                }
            }
            Err(e) if would_block(&e) => {}
            // A board that closes without TLS's goodbye has still hung up.
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => {
                return Err("connection dropped".into());
            }
            Err(e) => return Err(short_error(&e)),
        }
    }
}

/// How long `pump` waits for the board before checking for typed bytes.
pub const POLL: Duration = Duration::from_millis(10);

#[cfg(test)]
pub mod test_board {
    //! A TLS front for a plain test board: it takes TLS calls and passes
    //! the bytes both ways to a board on 127.0.0.1, so every `FakeBoard`
    //! behaviour also works over TLS.

    use super::*;
    use rustls::pki_types::PrivateKeyDer;
    use rustls::{ServerConfig, ServerConnection};
    use std::net::TcpListener;
    use std::thread;

    /// A certificate and key in `app/testdata/tls` (throwaway, test-only).
    pub struct Identity {
        pub cert: &'static [u8],
        pub key: &'static [u8],
    }

    /// Made by its board: no authority vouches for it.
    pub const SELF_MADE: Identity = Identity {
        cert: include_bytes!("../testdata/tls/self.crt.der"),
        key: include_bytes!("../testdata/tls/self.key.der"),
    };
    /// Another self-made one, for a board whose certificate has changed.
    pub const OTHER: Identity = Identity {
        cert: include_bytes!("../testdata/tls/other.crt.der"),
        key: include_bytes!("../testdata/tls/other.key.der"),
    };
    /// Signed by [`AUTHORITY`], for `localhost` and `127.0.0.1`.
    pub const SIGNED: Identity = Identity {
        cert: include_bytes!("../testdata/tls/signed.crt.der"),
        key: include_bytes!("../testdata/tls/signed.key.der"),
    };
    /// The test authority's own certificate.
    pub const AUTHORITY: &[u8] = include_bytes!("../testdata/tls/ca.crt.der");

    pub fn roots_with_authority() -> RootCertStore {
        let mut roots = RootCertStore::empty();
        roots.add(CertificateDer::from(AUTHORITY)).unwrap();
        roots
    }

    /// Listen for TLS on a free port, passing each call to `inner_port`.
    /// Returns the TLS port.
    pub fn front(identity: &Identity, inner_port: u16) -> u16 {
        let provider = Arc::new(provider());
        let key = PrivateKeyDer::try_from(identity.key.to_vec()).unwrap();
        let config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![CertificateDer::from(identity.cert.to_vec())], key)
            .unwrap();
        let config = Arc::new(config);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            for sock in listener.incoming().flatten() {
                let config = config.clone();
                thread::spawn(move || serve(sock, config, inner_port));
            }
        });
        port
    }

    fn serve(sock: TcpStream, config: Arc<ServerConfig>, inner_port: u16) {
        let Ok(conn) = ServerConnection::new(config) else {
            return;
        };
        let mut tls = rustls::StreamOwned::new(conn, sock);
        tls.sock.set_read_timeout(Some(POLL)).ok();
        let Ok(mut inner) = TcpStream::connect(("127.0.0.1", inner_port)) else {
            return;
        };
        inner.set_read_timeout(Some(POLL)).ok();
        let mut buf = [0u8; 4096];
        loop {
            match tls.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if inner.write_all(&buf[..n]).is_err() {
                        break;
                    }
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) => {}
                Err(_) => break,
            }
            match inner.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if tls.write_all(&buf[..n]).and_then(|_| tls.flush()).is_err() {
                        break;
                    }
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) => {}
                Err(_) => break,
            }
        }
        tls.conn.send_close_notify();
        let _ = tls.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::test_board::*;
    use super::*;
    use std::net::TcpListener;

    /// A plain board that sends `text` and echoes what it gets.
    fn echo_board(text: &'static [u8]) -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for mut s in l.incoming().flatten() {
                std::thread::spawn(move || {
                    s.write_all(text).unwrap();
                    let mut buf = [0u8; 256];
                    while let Ok(n) = s.read(&mut buf) {
                        if n == 0 || s.write_all(&buf[..n]).is_err() {
                            break;
                        }
                    }
                });
            }
        });
        port
    }

    fn call(port: u16, host: &str, roots: RootCertStore) -> Result<(Stream, Seen), String> {
        let sock = TcpStream::connect(("127.0.0.1", port)).unwrap();
        handshake(sock, host, roots, Duration::from_secs(5))
    }

    fn read_some(s: &mut Stream) -> Vec<u8> {
        let mut buf = [0u8; 256];
        loop {
            match s.read(&mut buf) {
                Ok(n) => return buf[..n].to_vec(),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(e) => panic!("{e}"),
            }
        }
    }

    #[test]
    fn self_made_certificate_is_recorded_not_refused() {
        let port = front(&SELF_MADE, echo_board(b"HELLO"));
        let (mut s, seen) = call(port, "localhost", roots_with_authority()).unwrap();
        assert_eq!(seen.fingerprint, fingerprint(SELF_MADE.cert));
        assert!(!seen.authority, "no authority signed it");
        assert_eq!(read_some(&mut s), b"HELLO");
        s.write_all(b"hi").unwrap();
        assert_eq!(read_some(&mut s), b"hi", "the line works both ways");
    }

    #[test]
    fn a_certificate_from_an_authority_is_vouched_for() {
        let port = front(&SIGNED, echo_board(b"HELLO"));
        let (_, seen) = call(port, "localhost", roots_with_authority()).unwrap();
        assert!(seen.authority);
        // The same certificate, by an address it wasn't issued for.
        let (_, seen) = call(port, "elsewhere.example", roots_with_authority()).unwrap();
        assert!(!seen.authority, "wrong name");
        // And without the authority in the list.
        let (_, seen) = call(port, "localhost", RootCertStore::empty()).unwrap();
        assert!(!seen.authority, "unknown authority");
    }

    #[test]
    fn fingerprints_differ_per_certificate() {
        let a = fingerprint(SELF_MADE.cert);
        assert!(a.starts_with("SHA256:") && a.len() == 7 + 43, "{a}");
        assert_ne!(a, fingerprint(OTHER.cert));
    }

    #[test]
    fn a_board_that_doesnt_speak_tls_fails_cleanly() {
        // A plain board answers the TLS hello with text.
        let port = echo_board(b"Welcome to a plain board\r\n");
        let Err(err) = call(port, "localhost", system_roots()) else {
            panic!("a plain board was taken for TLS");
        };
        assert!(!err.is_empty());
    }

    #[test]
    fn pump_passes_bytes_and_ends_when_the_user_hangs_up() {
        let port = front(&SELF_MADE, echo_board(b">"));
        let (mut s, _) = call(port, "localhost", RootCertStore::empty()).unwrap();
        s.sock.set_read_timeout(Some(POLL)).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(b"abc".to_vec().into()).unwrap();
        let mut got = Vec::new();
        let end = pump(&mut s, &rx, |b| {
            got.extend(b);
            got.len() < 4 // ">abc"
        });
        assert_eq!(end, Ok(()));
        assert_eq!(got, b">abc");
        drop(tx);
        assert_eq!(pump(&mut s, &rx, |_| true), Ok(()), "outgoing closed");
    }
}
