//! Shared pieces for the whole-app tests: a scratch settings folder, the
//! harness around the real [`App`], and fake boards on localhost.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui;
use egui_kittest::Harness;
use nightcarrier_book::{Config, Entry};
use nightcarrier_core::ExportFormat;

use crate::app::App;

/// A fresh folder under the system temp folder, removed when dropped.
pub struct Scratch {
    pub dir: PathBuf,
}

impl Scratch {
    pub fn new(name: &str) -> Scratch {
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "nc-gui-{name}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch { dir }
    }

    pub fn config_path(&self) -> PathBuf {
        self.dir.join("config.json")
    }

    /// Settings for a test: downloads and logs in the scratch folder.
    pub fn config(&self) -> Config {
        Config {
            download_dir: Some(self.dir.join("downloads")),
            ..Config::default()
        }
    }

    pub fn save(&self, config: &Config) {
        config.save(&self.config_path()).unwrap();
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The real app, with its settings at `config_path`, in a 1100 × 760
/// window (the size Hyprland gives it).
pub fn app(config_path: &Path) -> Harness<'static, App> {
    app_sized(config_path, egui::vec2(1100.0, 760.0))
}

pub fn app_sized(config_path: &Path, size: egui::Vec2) -> Harness<'static, App> {
    start(config_path, size, None)
}

/// The app started with `argument` on its command line.
pub fn app_given(config_path: &Path, argument: &str) -> Harness<'static, App> {
    start(
        config_path,
        egui::vec2(1100.0, 760.0),
        Some(argument.into()),
    )
}

fn start(config_path: &Path, size: egui::Vec2, argument: Option<PathBuf>) -> Harness<'static, App> {
    let path = config_path.to_path_buf();
    let mut h = Harness::builder()
        .with_size(size)
        .build_eframe(move |cc| App::with_config_path(cc, argument, Some(path)));
    h.run_steps(2);
    h
}

/// Step the app (with real time passing, for the network threads) until
/// `done` holds; panics with `what` after `secs` seconds.
pub fn wait_for(
    h: &mut Harness<'static, App>,
    secs: f32,
    what: &str,
    mut done: impl FnMut(&Harness<'static, App>) -> bool,
) {
    let end = Instant::now() + Duration::from_secs_f32(secs);
    loop {
        h.step();
        if done(h) {
            return;
        }
        assert!(
            Instant::now() < end,
            "timed out waiting for {what}; status: {}; rx {}; screen:\n{}",
            h.state().status,
            h.state().rx,
            screen_text(h.state()).trim_end()
        );
        thread::sleep(Duration::from_millis(10));
    }
}

/// Step for `secs` seconds of real time.
pub fn idle(h: &mut Harness<'static, App>, secs: f32) {
    let end = Instant::now() + Duration::from_secs_f32(secs);
    while Instant::now() < end {
        h.step();
        thread::sleep(Duration::from_millis(10));
    }
}

/// The terminal's visible text, rows joined by `\n`.
pub fn screen_text(app: &App) -> String {
    let rows = app.screen.viewport_rows();
    String::from_utf8_lossy(&app.machine.export(&rows, ExportFormat::Text)).into_owned()
}

/// Is a widget with exactly this label on screen?
pub fn shows(h: &Harness<'static, App>, label: &str) -> bool {
    use egui_kittest::kittest::Queryable;
    h.query_by_label(label).is_some()
}

/// Does any widget's label contain `text`?
pub fn shows_containing(h: &Harness<'static, App>, text: &str) -> bool {
    use egui_kittest::kittest::Queryable;
    h.query_all_by_label_contains(text).next().is_some()
}

/// Step until a widget stops moving (scrolling into view is animated, and
/// so is a section opening, which clips what's in it until it's done).
fn settle(h: &mut Harness<'static, App>, rect: impl Fn(&Harness<'static, App>) -> egui::Rect) {
    h.run_steps(12);
    let mut last = None;
    for _ in 0..60 {
        h.step();
        let now = rect(h);
        if last == Some(now) {
            return;
        }
        last = Some(now);
    }
}

/// Click the one widget labelled `label`, then let the app catch up (kittest
/// runs one frame per queued event, and a click's effect shows in the
/// frame after it).
pub fn click(h: &mut Harness<'static, App>, label: &str) {
    use egui_kittest::kittest::Queryable;
    // As a person would, scroll it into view first.
    h.get_by_label(label).scroll_to_me();
    settle(h, |h| h.get_by_label(label).rect());
    h.get_by_label(label).click();
    h.step();
    h.step();
}

/// Click the widget whose label starts with `label` (menu items carry their
/// shortcut in the label too).
pub fn click_item(h: &mut Harness<'static, App>, label: &str) {
    use egui_kittest::kittest::Queryable;
    h.get_by_label_contains(label).click();
    h.step();
    h.step();
}

/// Click the button labelled `label` (when a menu or text shares it).
pub fn click_button(h: &mut Harness<'static, App>, label: &str) {
    use egui_kittest::kittest::Queryable;
    h.get_by_role_and_label(egui::accesskit::Role::Button, label)
        .scroll_to_me();
    settle(h, |h| {
        h.get_by_role_and_label(egui::accesskit::Role::Button, label)
            .rect()
    });
    h.get_by_role_and_label(egui::accesskit::Role::Button, label)
        .click();
    h.step();
    h.step();
}

/// The text field whose hint text contains `hint`.
pub fn field<'h>(h: &'h Harness<'static, App>, hint: &str) -> egui_kittest::Node<'h> {
    use egui_kittest::kittest::{Queryable, by};
    let hint = hint.to_string();
    h.get(by().predicate(move |n| n.placeholder().is_some_and(|p| p.contains(&hint))))
}

/// Focus a text field, replace its text with `text`, and let the app see
/// it. `find` picks the field.
pub fn fill(
    h: &mut Harness<'static, App>,
    find: impl for<'h> Fn(&'h Harness<'static, App>) -> egui_kittest::Node<'h>,
    text: &str,
) {
    find(h).focus();
    h.step();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.step();
    find(h).type_text(text);
    h.step();
    h.step();
}

/// Press a key with modifiers, then let the app see it. Like the desktop
/// does, the press, the text it makes (a letter with Alt still makes one)
/// and the release arrive in the same frame.
pub fn press(h: &mut Harness<'static, App>, mods: egui::Modifiers, key: egui::Key) {
    let name = key.name();
    let input = h.input_mut();
    input.modifiers = mods;
    let ev = |pressed| egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed,
        repeat: false,
        modifiers: mods,
    };
    input.events.push(ev(true));
    if mods.alt && !mods.ctrl && name.len() == 1 {
        input.events.push(egui::Event::Text(name.to_lowercase()));
    }
    input.events.push(ev(false));
    h.step();
    h.input_mut().modifiers = egui::Modifiers::NONE;
    h.step();
}

/// Put the window in the background (or back in front), as the desktop
/// reports it.
pub fn set_focused(h: &mut Harness<'static, App>, focused: bool) {
    h.input_mut()
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .focused = Some(focused);
}

/// Tell the app the window is (or isn't) full screen, as the desktop does
/// after a full-screen request.
pub fn set_fullscreen(h: &mut Harness<'static, App>, on: bool) {
    h.input_mut()
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .fullscreen = Some(on);
}

/// The viewport commands the last frame sent (full screen, attention…).
pub fn viewport_commands(h: &Harness<'static, App>) -> Vec<egui::ViewportCommand> {
    h.output()
        .viewport_output
        .values()
        .flat_map(|v| v.commands.clone())
        .collect()
}

/// The desktop notifications the app has shown on this thread.
pub fn notifications() -> Vec<(String, String)> {
    crate::notify::SHOWN.with(|s| s.borrow().clone())
}

/// Type one key on the board, as the keyboard does: the key press with its
/// physical key, then the character it makes.
pub fn type_key(h: &mut Harness<'static, App>, key: egui::Key, text: &str) {
    for pressed in [true, false] {
        h.event(egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        if pressed {
            h.event(egui::Event::Text(text.into()));
        }
    }
    h.step();
    h.step();
}

/// What a fake board does with each caller.
#[derive(Clone)]
pub enum Behaviour {
    /// Send this, then keep the line open, recording what the caller types.
    Answer(Vec<u8>),
    /// Send this after the delay, then hang up (a "busy" board).
    BusyAfter(Duration, Vec<u8>),
    /// Run a program (e.g. lrzsz's `sz`) in a folder as the board: its
    /// output goes to the caller, the caller's bytes to its input.
    Program(PathBuf, Vec<String>, PathBuf),
}

/// A board on 127.0.0.1 that records every byte its callers send.
pub struct FakeBoard {
    pub port: u16,
    pub calls: Arc<AtomicUsize>,
    pub received: Arc<Mutex<Vec<u8>>>,
    /// Extra bytes to send to the current caller.
    outbox: Arc<Mutex<Vec<u8>>>,
}

impl FakeBoard {
    pub fn start(behaviour: Behaviour) -> FakeBoard {
        FakeBoard::start_on(0, behaviour)
    }

    /// A board on a chosen port (0: any free one).
    pub fn start_on(port: u16, behaviour: Behaviour) -> FakeBoard {
        let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let calls = Arc::new(AtomicUsize::new(0));
        let received = Arc::new(Mutex::new(Vec::new()));
        let outbox = Arc::new(Mutex::new(Vec::new()));
        let (c, r, o) = (calls.clone(), received.clone(), outbox.clone());
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                c.fetch_add(1, Ordering::SeqCst);
                let (b, r, o) = (behaviour.clone(), r.clone(), o.clone());
                thread::spawn(move || serve(stream, b, r, o));
            }
        });
        FakeBoard {
            port,
            calls,
            received,
            outbox,
        }
    }

    /// A port where nothing listens (connection refused).
    pub fn closed_port() -> u16 {
        // Not one that was free a moment ago: another test's board may be
        // given it. The system never hands out one this low.
        1
    }

    /// A port where nothing listens yet, for a board that comes up later
    /// ([`FakeBoard::start_on`]): below the ones the system hands out.
    pub fn later_port() -> u16 {
        let first = 20_000 + (std::process::id() % 10_000) as u16;
        (first..first + 100)
            .find(|&p| TcpListener::bind(("127.0.0.1", p)).is_ok())
            .expect("a free port")
    }

    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    pub fn received(&self) -> Vec<u8> {
        self.received.lock().unwrap().clone()
    }

    pub fn clear(&self) {
        self.received.lock().unwrap().clear();
    }

    pub fn send(&self, bytes: &[u8]) {
        self.outbox.lock().unwrap().extend_from_slice(bytes);
    }

    pub fn entry(&self, name: &str, machine: &str) -> Entry {
        let mut e = Entry::new(name, "127.0.0.1", self.port);
        e.machine = machine.into();
        e
    }
}

fn serve(
    mut stream: TcpStream,
    behaviour: Behaviour,
    received: Arc<Mutex<Vec<u8>>>,
    outbox: Arc<Mutex<Vec<u8>>>,
) {
    match behaviour {
        Behaviour::Program(program, args, dir) => {
            let mut child = std::process::Command::new(program)
                .args(args)
                .current_dir(dir)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .spawn()
                .expect("the board's program");
            let mut to_child = child.stdin.take().unwrap();
            let mut from_child = child.stdout.take().unwrap();
            let mut back = stream.try_clone().unwrap();
            let out = thread::spawn(move || {
                let _ = std::io::copy(&mut from_child, &mut back);
                let _ = back.shutdown(std::net::Shutdown::Both);
            });
            let mut buf = [0u8; 8192];
            loop {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        received.lock().unwrap().extend_from_slice(&buf[..n]);
                        if to_child.write_all(&buf[..n]).is_err() {
                            break;
                        }
                    }
                }
            }
            drop(to_child);
            let _ = out.join();
            let _ = child.wait();
        }
        Behaviour::BusyAfter(delay, text) => {
            thread::sleep(delay);
            let _ = stream.write_all(&text);
            thread::sleep(Duration::from_millis(100));
        }
        Behaviour::Answer(text) => {
            let _ = stream.write_all(&text);
            stream
                .set_read_timeout(Some(Duration::from_millis(20)))
                .unwrap();
            let mut buf = [0u8; 4096];
            loop {
                match stream.read(&mut buf) {
                    Ok(0) => return,
                    Ok(n) => received.lock().unwrap().extend_from_slice(&buf[..n]),
                    Err(e)
                        if matches!(
                            e.kind(),
                            std::io::ErrorKind::WouldBlock
                                | std::io::ErrorKind::TimedOut
                                | std::io::ErrorKind::Interrupted
                        ) => {}
                    Err(_) => return,
                }
                let out = std::mem::take(&mut *outbox.lock().unwrap());
                if !out.is_empty() && stream.write_all(&out).is_err() {
                    return;
                }
            }
        }
    }
}
