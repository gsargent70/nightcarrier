//! Sound on Linux: a PulseAudio client for PipeWire and PulseAudio, spoken
//! straight over the server's socket. One connection plays until the mixer
//! runs dry.

use std::ffi::CString;
use std::io::{BufReader, Read};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use pulseaudio::protocol::{self as pa, Command};

use super::{LINGER, Shared, lock};

const RATE: u32 = 48_000;
/// Bytes in one sample (16 bits, one channel).
const SAMPLE: usize = 2;
/// A server that says nothing for this long is given up on. While
/// playing it asks for more several times a second.
const PATIENCE: Duration = Duration::from_secs(5);
/// The most sent at once, whatever the server asks for.
const MAX_CHUNK: usize = RATE as usize * SAMPLE;

/// The server's next message. The whole of it is taken off the line, so
/// one this program doesn't know, or doesn't read to its end, can't shift
/// the ones after it.
fn message(
    sock: &mut BufReader<UnixStream>,
    version: u16,
) -> Result<(u32, Command), pa::ProtocolError> {
    const MAX_MESSAGE: u32 = 1 << 20;
    loop {
        let head = pa::read_descriptor(sock)?;
        if head.length > MAX_MESSAGE {
            return Err(std::io::Error::other("sent an oversized message").into());
        }
        let mut body = vec![0; head.length as usize];
        sock.read_exact(&mut body)?;
        match Command::read_tag_prefixed(&mut body.as_slice(), version) {
            Err(pa::ProtocolError::Unimplemented(..)) => {}
            known => return known,
        }
    }
}

const fn bytes(ms: u32) -> u32 {
    RATE / 1000 * ms * SAMPLE as u32
}

pub fn play(shared: &Arc<Shared>) -> Result<(), String> {
    let path = socket(|name| std::env::var(name).ok())
        .ok_or("no sound server found (PipeWire or PulseAudio)")?;
    let file = pulseaudio::cookie_path_from_env().and_then(|p| std::fs::read(p).ok());
    play_to(&path, cookie(file), shared)
}

/// The length of the cookie that signs a program in.
const COOKIE: usize = 256;

/// What to sign in with: the cookie file's bytes, or zeros without one (a
/// Flatpak can't see it, and PipeWire alone never makes it). Servers on
/// this computer let their own user in whatever the cookie says, but
/// refuse one of another length.
fn cookie(file: Option<Vec<u8>>) -> Vec<u8> {
    file.filter(|c| c.len() == COOKIE)
        .unwrap_or_else(|| vec![0; COOKIE])
}

/// Where the sound server listens.
fn socket(env: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let named = env("PULSE_SERVER").and_then(|s| Some(PathBuf::from(s.strip_prefix("unix:")?)));
    let runtime = env("PULSE_RUNTIME_PATH").map(|d| Path::new(&d).join("native"));
    let usual = env("XDG_RUNTIME_DIR").map(|d| Path::new(&d).join("pulse/native"));
    [named, runtime, usual]
        .into_iter()
        .flatten()
        .find(|p| p.exists())
}

fn play_to(socket: &Path, cookie: Vec<u8>, shared: &Shared) -> Result<(), String> {
    talk(socket, cookie, shared).map_err(|e| format!("the sound server: {e}"))
}

fn talk(socket: &Path, cookie: Vec<u8>, shared: &Shared) -> Result<(), pa::ProtocolError> {
    let stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    let mut sock = BufReader::new(stream);

    let auth = pa::AuthParams {
        version: pa::MAX_VERSION,
        supports_shm: false,
        supports_memfd: false,
        cookie,
    };
    pa::write_command_message(sock.get_mut(), 0, &Command::Auth(auth), pa::MAX_VERSION)?;
    let (_, reply) = pa::read_reply_message::<pa::AuthReply>(&mut sock, pa::MAX_VERSION)?;
    let version = reply.version.min(pa::MAX_VERSION);

    let name = |s: &str| CString::new(s).unwrap_or_default();
    let mut props = pa::Props::new();
    props.set(pa::Prop::ApplicationName, name("NightCarrier"));
    props.set(pa::Prop::ApplicationIconName, name("nightcarrier"));
    let hello = Command::SetClientName(props);
    pa::write_command_message(sock.get_mut(), 1, &hello, version)?;
    let _ = pa::read_reply_message::<pa::SetClientNameReply>(&mut sock, version)?;

    let mut props = pa::Props::new();
    props.set(pa::Prop::MediaName, name("Board sounds"));
    let wanted = Command::CreatePlaybackStream(pa::PlaybackStreamParams {
        sample_spec: pa::SampleSpec {
            format: pa::SampleFormat::S16Le,
            channels: 1,
            sample_rate: RATE,
        },
        channel_map: pa::ChannelMap::mono(),
        sink_name: Some(pa::DEFAULT_SINK.to_owned()),
        // About a tenth of a second ahead: soon enough for a bell, and for
        // a tune to stop when asked.
        buffer_attr: pa::stream::BufferAttr {
            max_length: u32::MAX,
            target_length: bytes(100),
            pre_buffering: bytes(50),
            minimum_request_length: bytes(25),
            ..Default::default()
        },
        flags: pa::stream::StreamFlags {
            adjust_latency: true,
            ..Default::default()
        },
        props,
        ..Default::default()
    });
    pa::write_command_message(sock.get_mut(), 2, &wanted, version)?;
    let (_, stream) = pa::read_reply_message::<pa::CreatePlaybackStreamReply>(&mut sock, version)?;

    const DRAIN: u32 = 3;
    let mut draining = false;
    let mut feed = |sock: &mut BufReader<UnixStream>, asked: u32| {
        if draining {
            return Ok(());
        }
        let samples = (asked as usize).min(MAX_CHUNK) / SAMPLE;
        let done = {
            let mut pcm = vec![0.0; samples];
            let mut mixer = lock(&shared.mixer);
            mixer.fill(&mut pcm, RATE);
            let done = mixer.quiet_for(LINGER, RATE);
            drop(mixer);
            let pcm: Vec<u8> = pcm
                .iter()
                .flat_map(|s| ((s * f32::from(i16::MAX)) as i16).to_le_bytes())
                .collect();
            if !pcm.is_empty() {
                pa::write_memblock(sock.get_mut(), stream.channel, &pcm, 0)?;
            }
            done
        };
        if done {
            let drain = Command::DrainPlaybackStream(stream.channel);
            pa::write_command_message(sock.get_mut(), DRAIN, &drain, version)?;
            draining = true;
        }
        Ok::<(), pa::ProtocolError>(())
    };
    feed(&mut sock, stream.requested_bytes)?;
    loop {
        match message(&mut sock, version)? {
            (_, Command::Request(r)) if r.channel == stream.channel => {
                feed(&mut sock, r.length)?;
            }
            (DRAIN, Command::Reply) => return Ok(()),
            (_, Command::Error(e)) => return Err(pa::ProtocolError::ServerError(e)),
            // The output it played on went away and there's no other.
            (_, Command::PlaybackStreamKilled(_)) => {
                return Err(std::io::Error::other("stopped the sound").into());
            }
            // Started, moved, suspended, ran short…
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::os::unix::net::UnixListener;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread::{self, JoinHandle};

    use nightcarrier_sound::{Channel, Mixer, Step, Voice, length};

    use super::*;

    /// How the fake server behaves.
    #[derive(Clone, Copy, PartialEq)]
    enum Server {
        Plays,
        /// Refuses the client, as a wrong cookie does.
        Refuses,
        /// Says its output has gone, part of the way through.
        Unplugged,
        /// Hangs up part of the way through.
        Dies,
    }

    struct Fake {
        path: PathBuf,
        /// Every sample it was sent, when the client is done.
        heard: JoinHandle<Vec<i16>>,
    }

    /// A sound server for one client on a socket of its own.
    fn serve(how: Server) -> Fake {
        static N: AtomicUsize = AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("nc-pa-{}-{n}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        let heard = thread::spawn(move || {
            let (s, _) = listener.accept().unwrap();
            let mut s = BufReader::new(s);
            let v = pa::MAX_VERSION;
            let mut pcm: Vec<u8> = Vec::new();
            loop {
                let Ok(head) = pa::read_descriptor(&mut s) else {
                    break;
                };
                let mut body = vec![0; head.length as usize];
                s.read_exact(&mut body).unwrap();
                let w = s.get_mut();
                if head.channel != u32::MAX {
                    pcm.extend(&body);
                    if pcm.len() > 20_000 && how == Server::Dies {
                        break;
                    }
                    if pcm.len() > 20_000 && how == Server::Unplugged {
                        let gone = Command::PlaybackStreamKilled(7);
                        pa::write_command_message(w, u32::MAX, &gone, v).unwrap();
                        break;
                    }
                    // A message this client has no use for, then more wanted.
                    pa::write_command_message(
                        w,
                        u32::MAX,
                        &Command::Underflow(pa::Underflow {
                            channel: 7,
                            offset: 0,
                        }),
                        v,
                    )
                    .unwrap();
                    let more = Command::Request(pa::Request {
                        channel: 7,
                        length: 4800,
                    });
                    pa::write_command_message(w, u32::MAX, &more, v).unwrap();
                    continue;
                }
                let (seq, cmd) = Command::read_tag_prefixed(&mut body.as_slice(), v).unwrap();
                match cmd {
                    Command::Auth(_) if how == Server::Refuses => {
                        pa::write_error(w, seq, &pa::PulseError::AccessDenied).unwrap();
                    }
                    Command::Auth(a) => {
                        // As PipeWire does, whatever is in the cookie.
                        if a.cookie.len() != COOKIE {
                            pa::write_error(w, seq, &pa::PulseError::Invalid).unwrap();
                            continue;
                        }
                        let reply = pa::AuthReply {
                            version: v,
                            ..Default::default()
                        };
                        pa::write_reply_message(w, seq, &reply, v).unwrap();
                    }
                    Command::SetClientName(_) => {
                        let reply = pa::SetClientNameReply { client_id: 1 };
                        pa::write_reply_message(w, seq, &reply, v).unwrap();
                    }
                    Command::CreatePlaybackStream(p) => {
                        assert_eq!(
                            (p.sample_spec.channels, p.sample_spec.sample_rate),
                            (1, RATE)
                        );
                        let reply = pa::CreatePlaybackStreamReply {
                            channel: 7,
                            requested_bytes: 9600,
                            sample_spec: p.sample_spec,
                            channel_map: p.channel_map,
                            ..Default::default()
                        };
                        pa::write_reply_message(w, seq, &reply, v).unwrap();
                    }
                    Command::DrainPlaybackStream(7) => {
                        pa::write_ack_message(w, seq).unwrap();
                        let _ = w.flush();
                    }
                    other => panic!("unexpected {other:?}"),
                }
            }
            pcm.chunks_exact(2)
                .map(|b| i16::from_le_bytes([b[0], b[1]]))
                .collect()
        });
        Fake { path, heard }
    }

    fn tune() -> Vec<Step> {
        vec![
            Step::new(Voice::Speaker(440.0), 0.25),
            Step::new(Voice::Silence, 0.1),
            Step::new(Voice::Speaker(880.0), 0.25),
        ]
    }

    fn shared() -> Shared {
        let shared = Shared::default();
        lock(&shared.mixer).play(Channel::Bell, tune());
        shared
    }

    fn run(how: Server) -> (Result<(), String>, Vec<i16>) {
        let fake = serve(how);
        let result = play_to(&fake.path, cookie(None), &shared());
        let _ = std::fs::remove_file(&fake.path);
        (result, fake.heard.join().unwrap())
    }

    /// The server gets exactly the mixer's samples, then a short silence,
    /// and the connection ends by itself.
    #[test]
    fn the_server_hears_the_whole_tune() {
        let (result, heard) = run(Server::Plays);
        assert_eq!(result, Ok(()));
        let mut want = vec![0.0; (length(&tune()) * RATE as f32) as usize];
        let mut mixer = Mixer::default();
        mixer.play(Channel::Bell, tune());
        mixer.fill(&mut want, RATE);
        let want: Vec<i16> = want.iter().map(|s| (s * 32767.0) as i16).collect();
        assert!(want.iter().any(|s| *s != 0));
        assert_eq!(heard[..want.len()], want[..]);
        let after = &heard[want.len()..];
        assert!(after.iter().all(|s| *s == 0));
        let lingered = after.len() as f32 / RATE as f32;
        assert!((LINGER..LINGER + 0.2).contains(&lingered), "{lingered}");
    }

    /// Without a cookie file (in a Flatpak, or where nothing has made one)
    /// the real server still lets us in. On demand, as CI has none.
    #[test]
    #[ignore = "needs a sound server"]
    fn the_real_server_needs_no_cookie_file() {
        let path = socket(|name| std::env::var(name).ok()).expect("a sound server");
        let shared = shared();
        lock(&shared.mixer).set_volume(0);
        assert_eq!(play_to(&path, cookie(None), &shared), Ok(()));
    }

    #[test]
    fn a_cookie_is_always_the_right_length() {
        assert_eq!(cookie(Some(vec![7; COOKIE])), vec![7; COOKIE]);
        for odd in [None, Some(Vec::new()), Some(vec![7; 3]), Some(vec![7; 999])] {
            assert_eq!(cookie(odd), vec![0; COOKIE]);
        }
    }

    #[test]
    fn failures_are_explained() {
        let (result, heard) = run(Server::Refuses);
        let why = result.unwrap_err();
        assert!(
            why.contains("sound server") && why.contains("AccessDenied"),
            "{why}"
        );
        assert!(heard.is_empty());
        for how in [Server::Unplugged, Server::Dies] {
            let (result, heard) = run(how);
            assert!(result.is_err());
            assert!(!heard.is_empty());
        }
        let nowhere = Path::new("/nonexistent/pulse/native");
        assert!(play_to(nowhere, Vec::new(), &shared()).is_err());
    }

    #[test]
    fn the_first_socket_that_exists_is_used() {
        let dir = std::env::temp_dir().join(format!("nc-pa-dir-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("run/pulse")).unwrap();
        let usual = dir.join("run/pulse/native");
        std::fs::write(&usual, "").unwrap();
        let at = |server: &str, own: &str| {
            socket(|name| {
                Some(match name {
                    "PULSE_SERVER" => server.to_string(),
                    "PULSE_RUNTIME_PATH" => dir.join(own).display().to_string(),
                    _ => dir.join("run").display().to_string(),
                })
            })
        };
        // One on another computer, and folders without a socket, are passed
        // over.
        assert_eq!(at("tcp:elsewhere", "none"), Some(usual.clone()));
        assert_eq!(at("unix:/nonexistent", "none"), Some(usual.clone()));
        let own = dir.join("own/native");
        std::fs::create_dir_all(dir.join("own")).unwrap();
        std::fs::write(&own, "").unwrap();
        assert_eq!(at("", "own"), Some(own.clone()));
        assert_eq!(at(&format!("unix:{}", own.display()), "none"), Some(own));
        assert_eq!(socket(|_| None), None);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
