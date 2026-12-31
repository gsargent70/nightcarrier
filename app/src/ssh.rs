//! SSH connections (CONN-06), on the connection's background thread.
//!
//! The session runs on a small tokio runtime inside that thread and talks to
//! the UI the same way a raw connection does ([`NetEvent`]s out, bytes in),
//! plus two questions the UI answers: whether to trust the board's host key,
//! and the login (user name and password). The password is only held long
//! enough to log in; it is never stored.
//!
//! Login tries, in order: no authentication (many BBSes let anyone in and
//! run their own login screen), the password, then keyboard-interactive
//! with the password as every hidden answer.

use std::borrow::Cow;
use std::sync::Arc;
use std::time::Duration;

use russh::MethodKind;
use russh::client::AuthResult;
use russh::client::{self, KeyboardInteractiveAuthResponse};
use russh::keys::PublicKeyOrCertificate;
use russh::keys::ssh_key::{Fingerprint, HashAlg, public::KeyData};
use russh::{ChannelMsg, Disconnect, Preferred, cipher, kex, mac};
use tokio::sync::{mpsc, oneshot};

use crate::line::{Piece, Socket};
use crate::net::{NetEvent, Question};

/// What the session asks the server for.
#[derive(Clone, Debug)]
pub struct SshParams {
    /// The user name; empty to ask.
    pub user: String,
    /// The terminal type (`TERM`) for the pseudo-terminal.
    pub term: String,
    pub cols: u32,
    pub rows: u32,
}

/// Sends an event to the UI; `false` once the UI has gone away.
pub type Send = Arc<dyn Fn(NetEvent) -> bool + std::marker::Send + Sync>;

/// How many times a refused login is offered again.
const LOGIN_TRIES: usize = 3;

/// Run a session to the end, sending its events. `out` carries what the
/// user types; closing it hangs up.
pub fn run(
    host: String,
    port: u16,
    params: SshParams,
    connect_timeout: Duration,
    send: Send,
    out: mpsc::UnboundedReceiver<Piece>,
    socket: Socket,
) {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(e) => {
            send(NetEvent::Failed(format!("Connection failed ({e})")));
            return;
        }
    };
    let result = runtime.block_on(session(
        host,
        port,
        params,
        connect_timeout,
        send.clone(),
        out,
        socket,
    ));
    match result {
        Ok(Some(why)) => {
            send(NetEvent::Closed(why));
        }
        Ok(None) => {} // the UI hung up
        Err(why) => {
            send(NetEvent::Failed(why));
        }
    }
}

/// The SSH host key as shown to the user and stored: its type and SHA-256
/// fingerprint.
pub fn describe_key(key: &PublicKeyOrCertificate) -> String {
    let data: KeyData = match key {
        PublicKeyOrCertificate::PublicKey { key, .. } => key.key_data().clone(),
        PublicKeyOrCertificate::Certificate(c) => c.public_key().clone(),
    };
    format!(
        "{} {}",
        data.algorithm().as_str(),
        Fingerprint::new(HashAlg::Sha256, &data)
    )
}

struct Client {
    send: Send,
    /// Set once the board has got as far as showing its host key: it has
    /// answered, so the connect timeout stops counting (CONN-11).
    answered: Arc<std::sync::atomic::AtomicBool>,
}

impl client::Handler for Client {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        self.answered
            .store(true, std::sync::atomic::Ordering::Relaxed);
        let (reply, answer) = oneshot::channel();
        let asked = (self.send)(NetEvent::Ask(Question::HostKey {
            key: describe_key(key),
            reply,
        }));
        Ok(asked && answer.await.unwrap_or(false))
    }
}

/// Algorithms to offer: russh's defaults, then older ones that BBS SSH
/// servers (often years behind OpenSSH) may still need.
pub fn preferred() -> Preferred {
    let d = Preferred::DEFAULT;
    let mut kex_names: Vec<kex::Name> = d
        .kex
        .iter()
        .copied()
        .filter(|k| !k.as_ref().starts_with("ext-info") && !k.as_ref().starts_with("kex-strict"))
        .collect();
    kex_names.extend([
        kex::ECDH_SHA2_NISTP256,
        kex::ECDH_SHA2_NISTP384,
        kex::ECDH_SHA2_NISTP521,
        kex::DH_GEX_SHA1,
        kex::DH_G14_SHA1,
        kex::DH_G1_SHA1,
    ]);
    // The extension markers go last, as in russh's own list.
    kex_names.extend(
        d.kex
            .iter()
            .copied()
            .filter(|k| k.as_ref().starts_with("ext-info") || k.as_ref().starts_with("kex-strict")),
    );
    let mut ciphers = d.cipher.to_vec();
    ciphers.extend([
        cipher::AES_128_GCM,
        cipher::AES_256_CBC,
        cipher::AES_192_CBC,
        cipher::AES_128_CBC,
    ]);
    let mut macs = d.mac.to_vec();
    macs.extend([mac::HMAC_SHA1_ETM, mac::HMAC_SHA1]);
    Preferred {
        kex: Cow::Owned(kex_names),
        cipher: Cow::Owned(ciphers),
        mac: Cow::Owned(macs),
        ..d
    }
}

/// `Ok(Some(why))` when the session ends, `Ok(None)` when the UI went away,
/// `Err(why)` if it never got going.
async fn session(
    host: String,
    port: u16,
    params: SshParams,
    connect_timeout: Duration,
    send: Send,
    mut out: mpsc::UnboundedReceiver<Piece>,
    socket: Socket,
) -> Result<Option<String>, String> {
    // The timeout covers the connection and the start of the SSH
    // handshake, up to the board showing its host key: a board that takes
    // the call but never speaks SSH gives up like one that doesn't answer.
    let deadline = tokio::time::Instant::now() + connect_timeout;
    let stream = match tokio::time::timeout_at(
        deadline,
        tokio::net::TcpStream::connect((host.as_str(), port)),
    )
    .await
    {
        Err(_) => return Err("Connection failed (timeout)".into()),
        Ok(Err(e)) => {
            let why = match e.kind() {
                std::io::ErrorKind::ConnectionRefused => "refused",
                _ => "host name",
            };
            return Err(format!("Connection failed ({why})"));
        }
        Ok(Ok(s)) => s,
    };
    stream.set_nodelay(true).ok();
    // By way of the plain kind, which can be shut from another thread.
    let stream = stream
        .into_std()
        .and_then(|s| {
            socket.set(&s);
            tokio::net::TcpStream::from_std(s)
        })
        .map_err(|e| format!("Connection failed ({e})"))?;
    let config = Arc::new(client::Config {
        preferred: preferred(),
        keepalive_interval: Some(Duration::from_secs(60)),
        ..Default::default()
    });
    let answered = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let handshake = client::connect_stream(
        config,
        stream,
        Client {
            send: send.clone(),
            answered: answered.clone(),
        },
    );
    tokio::pin!(handshake);
    let result = tokio::select! {
        r = &mut handshake => r,
        () = tokio::time::sleep_until(deadline) => {
            if !answered.load(std::sync::atomic::Ordering::Relaxed) {
                return Err("Connection failed (timeout)".into());
            }
            // The user is being asked about the host key: no hurry.
            handshake.await
        }
    };
    let mut handle = result.map_err(|e| match e {
        russh::Error::UnknownKey => "Connection refused: host key not trusted".to_string(),
        e => format!("SSH failed ({e})"),
    })?;

    if !login(&mut handle, params.user.clone(), &send).await? {
        return Ok(None);
    }

    let mut channel = handle
        .channel_open_session()
        .await
        .map_err(|e| format!("SSH failed ({e})"))?;
    channel
        .request_pty(false, &params.term, params.cols, params.rows, 0, 0, &[])
        .await
        .map_err(|e| format!("SSH failed ({e})"))?;
    channel
        .request_shell(false)
        .await
        .map_err(|e| format!("SSH failed ({e})"))?;
    if !send(NetEvent::Connected) {
        return Ok(None);
    }

    let why = loop {
        tokio::select! {
            msg = channel.wait() => match msg {
                Some(ChannelMsg::Data { data }) | Some(ChannelMsg::ExtendedData { data, .. }) => {
                    if !send(NetEvent::Data(data.to_vec())) {
                        break None;
                    }
                }
                Some(ChannelMsg::Eof) | Some(ChannelMsg::Close) | None => {
                    break Some("Disconnected (the board ended the session)".to_string());
                }
                Some(_) => {}
            },
            bytes = out.recv() => match bytes {
                Some(piece) => {
                    if let Err(e) = channel.data_bytes(piece.to_vec()).await {
                        break Some(format!("Disconnected ({e})"));
                    }
                }
                None => break None, // hung up
            },
        }
    };
    let _ = handle.disconnect(Disconnect::ByApplication, "", "en").await;
    Ok(why)
}

/// Log in. `Ok(false)` when the UI went away; `Err` when the user cancelled
/// or every try was refused.
async fn login(
    handle: &mut client::Handle<Client>,
    mut user: String,
    send: &Send,
) -> Result<bool, String> {
    // A board that hangs up on a refused login shows up as a send error.
    let fail = |e: russh::Error| match e {
        russh::Error::SendError | russh::Error::Disconnect | russh::Error::HUP => {
            "Login refused (the board closed the connection)".to_string()
        }
        e => format!("SSH failed ({e})"),
    };
    let mut password: Option<String> = None;
    if user.is_empty() {
        match ask_login(send, "", false).await {
            Some(Some((u, p))) => (user, password) = (u, Some(p)),
            Some(None) => return Err("Login cancelled".into()),
            None => return Ok(false),
        }
    }
    // Which methods the board takes; until it says, assume both.
    let mut methods = vec![MethodKind::Password, MethodKind::KeyboardInteractive];
    // Without a password first: many boards let anyone in.
    if password.is_none() {
        match handle.authenticate_none(&user).await.map_err(fail)? {
            AuthResult::Success => return Ok(true),
            AuthResult::Failure {
                remaining_methods, ..
            } => methods = remaining_methods.to_vec(),
        }
    }
    let password_ok = |m: &[MethodKind]| {
        m.contains(&MethodKind::Password) || m.contains(&MethodKind::KeyboardInteractive)
    };
    if !password_ok(&methods) {
        return Err("Login refused (the board only takes SSH keys)".into());
    }
    for attempt in 0..=LOGIN_TRIES {
        let pw = match password.take() {
            Some(pw) => pw,
            None => {
                if attempt == LOGIN_TRIES {
                    break;
                }
                match ask_login(send, &user, attempt > 0).await {
                    Some(Some((u, p))) => {
                        user = u;
                        p
                    }
                    Some(None) => return Err("Login cancelled".into()),
                    None => return Ok(false),
                }
            }
        };
        // The list from the board's first answer stands: some servers drop
        // a method from it once tried, though a retry is fine.
        if methods.contains(&MethodKind::Password)
            && matches!(
                handle
                    .authenticate_password(&user, &pw)
                    .await
                    .map_err(fail)?,
                AuthResult::Success
            )
        {
            return Ok(true);
        }
        if methods.contains(&MethodKind::KeyboardInteractive)
            && keyboard_interactive(handle, &user, &pw)
                .await
                .map_err(fail)?
        {
            return Ok(true);
        }
    }
    Err("Login refused".into())
}

/// Ask the UI for a user name and password. `None` if the UI went away,
/// `Some(None)` if the user cancelled.
async fn ask_login(send: &Send, user: &str, failed: bool) -> Option<Option<(String, String)>> {
    let (reply, answer) = oneshot::channel();
    if !send(NetEvent::Ask(Question::Login {
        user: user.to_string(),
        failed,
        reply,
    })) {
        return None;
    }
    answer.await.ok()
}

/// Keyboard-interactive login, giving `password` to every hidden prompt and
/// `user` to every visible one.
async fn keyboard_interactive(
    handle: &mut client::Handle<Client>,
    user: &str,
    password: &str,
) -> Result<bool, russh::Error> {
    let mut reply = handle
        .authenticate_keyboard_interactive_start(user, None)
        .await?;
    for _ in 0..8 {
        match reply {
            KeyboardInteractiveAuthResponse::Success => return Ok(true),
            KeyboardInteractiveAuthResponse::Failure { .. } => return Ok(false),
            KeyboardInteractiveAuthResponse::InfoRequest { prompts, .. } => {
                let answers = prompts
                    .iter()
                    .map(|p| if p.echo { user } else { password }.to_string())
                    .collect();
                reply = handle
                    .authenticate_keyboard_interactive_respond(answers)
                    .await?;
            }
        }
    }
    Ok(false)
}

/// A tiny SSH board for tests, here and in the whole-app tests.
#[cfg(test)]
pub(crate) mod test_board {
    use super::*;
    use russh::MethodKind;
    use russh::keys::PrivateKey;
    use russh::keys::ssh_key::private::Ed25519Keypair;
    use russh::server::{self, Auth, Msg, Server as _, Session};
    use russh::{Channel, ChannelId};
    use std::path::PathBuf;
    use std::sync::Mutex;
    use std::sync::mpsc as std_mpsc;

    /// A tiny SSH "BBS": greets, then echoes what it's sent in brackets.
    #[derive(Clone)]
    pub(crate) struct Board {
        /// `None`: anyone gets in without a password.
        pub password: Option<&'static str>,
        /// The terminal type the client asked for.
        pub term: Arc<Mutex<String>>,
        /// Offer only passwords, and hang up on anything else, as the
        /// cryptlib-based servers of Synchronet and Mystic do.
        pub strict: bool,
        /// Run this program as the board once the shell starts (e.g.
        /// lrzsz's `sz`), its output going to the caller and the caller's
        /// bytes to its input, instead of greeting and echoing.
        pub program: Option<(PathBuf, Vec<String>, PathBuf)>,
        /// The program's input, while it runs.
        pub stdin: Arc<Mutex<Option<std::process::ChildStdin>>>,
    }

    impl Board {
        pub fn new(password: Option<&'static str>) -> Board {
            Board {
                password,
                term: Arc::default(),
                strict: false,
                program: None,
                stdin: Arc::default(),
            }
        }
    }

    impl server::Server for Board {
        type Handler = Self;
        fn new_client(&mut self, _: Option<std::net::SocketAddr>) -> Self {
            self.clone()
        }
    }

    impl server::Handler for Board {
        type Error = russh::Error;

        async fn auth_none(&mut self, _user: &str) -> Result<Auth, Self::Error> {
            Ok(if self.password.is_none() {
                Auth::Accept
            } else {
                Auth::reject()
            })
        }

        async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
            Ok(if user == "sysop" && Some(password) == self.password {
                Auth::Accept
            } else {
                Auth::reject()
            })
        }

        async fn auth_keyboard_interactive<'a>(
            &'a mut self,
            _user: &str,
            _submethods: &str,
            _response: Option<server::Response<'a>>,
        ) -> Result<Auth, Self::Error> {
            if self.strict {
                return Err(russh::Error::Disconnect);
            }
            Ok(Auth::reject())
        }

        async fn channel_open_session(
            &mut self,
            _channel: Channel<Msg>,
            reply: server::ChannelOpenHandle,
            _session: &mut Session,
        ) -> Result<(), Self::Error> {
            reply.accept().await;
            Ok(())
        }

        async fn pty_request(
            &mut self,
            _channel: ChannelId,
            term: &str,
            cols: u32,
            rows: u32,
            _pw: u32,
            _ph: u32,
            _modes: &[(russh::Pty, u32)],
            _session: &mut Session,
        ) -> Result<(), Self::Error> {
            *self.term.lock().unwrap() = format!("{term} {cols}x{rows}");
            Ok(())
        }

        async fn shell_request(
            &mut self,
            channel: ChannelId,
            session: &mut Session,
        ) -> Result<(), Self::Error> {
            if let Some((program, args, dir)) = &self.program {
                let mut child = std::process::Command::new(program)
                    .args(args)
                    .current_dir(dir)
                    .stdin(std::process::Stdio::piped())
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                    .expect("the board's program");
                *self.stdin.lock().unwrap() = child.stdin.take();
                let mut out = child.stdout.take().unwrap();
                let (tx, mut rx) = mpsc::unbounded_channel::<Vec<u8>>();
                std::thread::spawn(move || {
                    let mut buf = [0u8; 8192];
                    while let Ok(n) = std::io::Read::read(&mut out, &mut buf) {
                        if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                            break;
                        }
                    }
                    let _ = child.wait();
                });
                let handle = session.handle();
                tokio::spawn(async move {
                    while let Some(data) = rx.recv().await {
                        if handle.data(channel, data).await.is_err() {
                            break;
                        }
                    }
                    let _ = handle.close(channel).await;
                });
                return Ok(());
            }
            session.data(channel, b"WELCOME\r\n".to_vec())?;
            Ok(())
        }

        async fn data(
            &mut self,
            channel: ChannelId,
            data: &[u8],
            session: &mut Session,
        ) -> Result<(), Self::Error> {
            if let Some(stdin) = self.stdin.lock().unwrap().as_mut() {
                let _ = std::io::Write::write_all(stdin, data);
                return Ok(());
            }
            let mut reply = b"[".to_vec();
            reply.extend_from_slice(data);
            reply.push(b']');
            session.data(channel, reply)?;
            if data == b"bye" {
                session.close(channel)?;
            }
            Ok(())
        }
    }

    /// Start a board on a free local port; returns the port.
    pub(crate) fn start_board(board: Board) -> u16 {
        let (tx, rx) = std_mpsc::channel();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            rt.block_on(async move {
                let key = PrivateKey::from(Ed25519Keypair::from_seed(&[7; 32]));
                let methods: &[MethodKind] = if board.strict {
                    &[MethodKind::Password]
                } else {
                    &[MethodKind::Password, MethodKind::KeyboardInteractive]
                };
                let config = Arc::new(server::Config {
                    keys: vec![key],
                    methods: methods.into(),
                    auth_rejection_time: Duration::from_millis(10),
                    auth_rejection_time_initial: Some(Duration::ZERO),
                    ..Default::default()
                });
                let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                tx.send(socket.local_addr().unwrap().port()).unwrap();
                let mut board = board;
                let _ = board.run_on_socket(config, &socket).await;
            });
        });
        rx.recv().unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::test_board::{Board, start_board};
    use super::*;
    use russh::keys::PrivateKey;
    use russh::keys::ssh_key::private::Ed25519Keypair;
    use std::sync::Mutex;
    use std::sync::mpsc as std_mpsc;

    /// Connect to a local board, answering questions with `trust` and
    /// `logins` (in turn). Returns the events seen and the sender for typing.
    fn connect(
        port: u16,
        user: &str,
        trust: bool,
        logins: Vec<Option<(&'static str, &'static str)>>,
    ) -> (
        std_mpsc::Receiver<String>,
        std_mpsc::Receiver<Vec<u8>>,
        mpsc::UnboundedSender<Piece>,
    ) {
        let (log_tx, log_rx) = std_mpsc::channel::<String>();
        let (raw_tx, raw_rx) = std_mpsc::channel::<Vec<u8>>();
        let logins = Arc::new(Mutex::new(logins.into_iter()));
        let send: Send = Arc::new(move |ev| {
            let line = match ev {
                NetEvent::Connected => "connected".to_string(),
                NetEvent::Data(d) => {
                    let line = format!("data {}", String::from_utf8_lossy(&d));
                    let _ = raw_tx.send(d);
                    line
                }
                NetEvent::Closed(w) => format!("closed {w}"),
                NetEvent::Failed(w) => format!("failed {w}"),
                NetEvent::Ask(Question::HostKey { key, reply }) => {
                    let _ = reply.send(trust);
                    format!("hostkey {key}")
                }
                NetEvent::Ask(Question::Certificate { reply, .. }) => {
                    let _ = reply.send(false);
                    "certificate".to_string()
                }
                NetEvent::Ask(Question::Login {
                    user,
                    failed,
                    reply,
                }) => {
                    let answer = logins.lock().unwrap().next().flatten();
                    let _ = reply.send(answer.map(|(u, p)| (u.to_string(), p.to_string())));
                    format!("login {user} failed={failed}")
                }
            };
            log_tx.send(line).is_ok()
        });
        let (out_tx, out_rx) = mpsc::unbounded_channel();
        let params = SshParams {
            user: user.into(),
            term: "ansi-bbs".into(),
            cols: 80,
            rows: 25,
        };
        std::thread::spawn(move || {
            run(
                "127.0.0.1".into(),
                port,
                params,
                Duration::from_secs(5),
                send,
                out_rx,
                Socket::default(),
            )
        });
        (log_rx, raw_rx, out_tx)
    }

    /// Events until one starting with `until` (inclusive).
    fn read_until(log: &std_mpsc::Receiver<String>, until: &str) -> Vec<String> {
        let mut seen = Vec::new();
        while let Ok(line) = log.recv_timeout(Duration::from_secs(10)) {
            let done = line.starts_with(until);
            seen.push(line);
            if done {
                return seen;
            }
        }
        panic!("no {until:?} in {seen:?}");
    }

    #[test]
    fn open_board_needs_no_password() {
        let board = Board {
            password: None,
            term: Default::default(),
            strict: false,
            ..Board::new(None)
        };
        let term = board.term.clone();
        let port = start_board(board);
        let (log, raw, out) = connect(port, "guest", true, vec![]);
        let seen = read_until(&log, "data WELCOME");
        assert!(
            seen[0].starts_with("hostkey ssh-ed25519 SHA256:"),
            "{seen:?}"
        );
        assert!(seen.contains(&"connected".to_string()));
        assert!(!seen.iter().any(|l| l.starts_with("login")), "{seen:?}");
        assert_eq!(*term.lock().unwrap(), "ansi-bbs 80x25");
        out.send(b"hi".to_vec().into()).unwrap();
        read_until(&log, "data [hi]");
        // Every byte value arrives unchanged (transfers depend on it).
        let all: Vec<u8> = (0..=255).collect();
        while raw.try_recv().is_ok() {} // the replies read above
        out.send(all.clone().into()).unwrap();
        // The board answers each chunk it gets with "[chunk]".
        let mut got = Vec::new();
        while got.len() < all.len() {
            let line = log.recv_timeout(Duration::from_secs(10)).expect("echo");
            assert!(line.starts_with("data "), "{line}");
            let reply = raw.recv_timeout(Duration::from_secs(1)).expect("bytes");
            got.extend_from_slice(&reply[1..reply.len() - 1]);
        }
        assert_eq!(got, all);
        out.send(b"bye".to_vec().into()).unwrap();
        read_until(&log, "closed Disconnected (the board ended the session)");
    }

    #[test]
    fn password_is_asked_and_retried() {
        let port = start_board(Board {
            password: Some("secret"),
            term: Default::default(),
            strict: false,
            ..Board::new(None)
        });
        // No saved user: asked up front; the first password is wrong.
        let (log, _raw, _out) = connect(
            port,
            "",
            true,
            vec![Some(("sysop", "wrong")), Some(("sysop", "secret"))],
        );
        let seen = read_until(&log, "data WELCOME");
        let logins: Vec<_> = seen.iter().filter(|l| l.starts_with("login")).collect();
        assert_eq!(logins, ["login  failed=false", "login sysop failed=true"]);
    }

    #[test]
    fn password_only_boards_are_not_offered_other_methods() {
        // This board hangs up if asked for keyboard-interactive. (russh's
        // server won't take a second password, so retries are tested above.)
        let port = start_board(Board {
            password: Some("secret"),
            term: Default::default(),
            strict: true,
            ..Board::new(None)
        });
        let (log, _raw, _out) = connect(port, "sysop", true, vec![Some(("sysop", "secret"))]);
        let seen = read_until(&log, "data WELCOME");
        assert!(
            seen.contains(&"login sysop failed=false".to_string()),
            "{seen:?}"
        );
        let (log, _raw, _out) = connect(port, "sysop", true, vec![Some(("sysop", "wrong")), None]);
        read_until(&log, "login sysop failed=true");
    }

    #[test]
    fn cancelled_login_and_untrusted_key() {
        let port = start_board(Board {
            password: Some("secret"),
            term: Default::default(),
            strict: false,
            ..Board::new(None)
        });
        let (log, _raw, _out) = connect(port, "sysop", true, vec![None]);
        read_until(&log, "failed Login cancelled");
        let (log, _raw, _out) = connect(port, "sysop", false, vec![]);
        let seen = read_until(&log, "failed");
        assert_eq!(
            seen.last().unwrap(),
            "failed Connection refused: host key not trusted"
        );
    }

    #[test]
    fn host_key_text_is_stable() {
        let key = PrivateKey::from(Ed25519Keypair::from_seed(&[7; 32]));
        let shown = describe_key(&PublicKeyOrCertificate::from(key.public_key().clone()));
        assert!(shown.starts_with("ssh-ed25519 SHA256:"), "{shown}");
        let again = describe_key(&PublicKeyOrCertificate::from(key.public_key().clone()));
        assert_eq!(shown, again);
    }

    #[test]
    fn legacy_algorithms_are_offered_after_modern_ones() {
        let p = preferred();
        let names: Vec<&str> = p.kex.iter().map(|k| k.as_ref()).collect();
        let pos = |n: &str| names.iter().position(|k| *k == n).unwrap();
        assert!(pos("curve25519-sha256") < pos("diffie-hellman-group14-sha1"));
        assert!(pos("diffie-hellman-group1-sha1") < pos("ext-info-c"));
        assert!(p.mac.iter().any(|m| m.as_ref() == "hmac-sha1"));
        assert!(p.cipher.iter().any(|c| c.as_ref() == "aes128-cbc"));
    }
}
