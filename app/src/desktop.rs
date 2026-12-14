//! What the desktop says about how it should look: dark or light
//! (TERM-24), and whether to keep motion down (TERM-25).
//!
//! On Windows and macOS the window toolkit reports the system theme and
//! egui follows it. On Linux it doesn't (under Wayland winit never asks),
//! so a background thread reads the desktop portal's settings over D-Bus
//! and listens for changes: `org.freedesktop.appearance` (`color-scheme`,
//! and `reduced-motion` on newer portals), GNOME's `enable-animations` and
//! KDE's animation speed. The Mac's Reduce motion is checked every few
//! seconds; Windows' "Show animations" can't be read without unsafe code,
//! so there only the Settings choice counts. Without an answer it's
//! "don't know", and the caller falls back: egui's own theme, then Dark;
//! full motion.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use eframe::egui;

/// Where the desktop's motion setting can come from; each says reduce,
/// full or nothing. Each platform uses only its own sources.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionSource {
    /// The portal's own `reduced-motion` (0 no preference, 1 reduce).
    Portal,
    /// GNOME's `enable-animations` (also given by other GTK desktops).
    Gnome,
    /// KDE's `AnimationDurationFactor` (0 means no animations).
    Kde,
    /// The Mac's own setting.
    System,
}

/// The desktop's settings, as far as they're known. Cheap to clone; the
/// watcher thread updates every clone.
#[derive(Clone, Default)]
pub struct Desktop {
    inner: Arc<Inner>,
}

#[derive(Default)]
struct Inner {
    /// 0 don't know, 1 dark, 2 light (the portal's own numbers).
    scheme: AtomicU8,
    /// Per [`MotionSource`]: 0 don't know, 1 full, 2 reduce.
    motion: [AtomicU8; 4],
}

impl Desktop {
    /// Start watching the desktop. Repaints `ctx` when a setting changes.
    pub fn watch(ctx: &egui::Context) -> Self {
        let desktop = Self::default();
        let d = desktop.clone();
        let ctx = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("desktop-settings".into())
            .spawn(move || {
                #[cfg(target_os = "linux")]
                portal::watch(&d, &ctx);
                #[cfg(target_os = "macos")]
                system::watch(&d, &ctx);
                #[cfg(not(any(target_os = "linux", target_os = "macos")))]
                let _ = (d, ctx);
            });
        desktop
    }

    /// The desktop's preferred theme, if it says.
    pub fn theme(&self) -> Option<egui::Theme> {
        match self.inner.scheme.load(Ordering::Relaxed) {
            1 => Some(egui::Theme::Dark),
            2 => Some(egui::Theme::Light),
            _ => None,
        }
    }

    /// Record the portal's `color-scheme` value (0 none, 1 dark, 2 light;
    /// anything else counts as none).
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn set_scheme(&self, value: u32) {
        let v = if value <= 2 { value as u8 } else { 0 };
        self.inner.scheme.store(v, Ordering::Relaxed);
    }

    /// Whether the desktop asks for less motion: yes when any source says
    /// reduce, no when one says full and none says reduce, else unknown.
    pub fn reduce_motion(&self) -> Option<bool> {
        let said: Vec<u8> = self
            .inner
            .motion
            .iter()
            .map(|m| m.load(Ordering::Relaxed))
            .collect();
        if said.contains(&2) {
            Some(true)
        } else if said.contains(&1) {
            Some(false)
        } else {
            None
        }
    }

    /// Record what one source says about motion (`None`: nothing).
    pub fn set_motion(&self, source: MotionSource, reduce: Option<bool>) {
        let v = match reduce {
            None => 0,
            Some(false) => 1,
            Some(true) => 2,
        };
        self.inner.motion[source as usize].store(v, Ordering::Relaxed);
    }
}

/// The theme to use for a saved `choice` ("dark", "light", or "system" and
/// anything else): the desktop's, then what egui heard from the window
/// toolkit, then Dark.
pub fn resolve(
    choice: &str,
    desktop: Option<egui::Theme>,
    toolkit: Option<egui::Theme>,
) -> egui::Theme {
    match choice {
        "dark" => egui::Theme::Dark,
        "light" => egui::Theme::Light,
        _ => desktop.or(toolkit).unwrap_or(egui::Theme::Dark),
    }
}

/// Whether to keep motion down for a saved `choice` ("reduce", "full", or
/// "system" and anything else, which follows the desktop and is full
/// motion when it doesn't say).
pub fn reduce_motion(choice: &str, desktop: Option<bool>) -> bool {
    match choice {
        "reduce" => true,
        "full" => false,
        _ => desktop.unwrap_or(false),
    }
}

#[cfg(target_os = "linux")]
mod portal {
    use eframe::egui;
    use zbus::blocking::{Connection, Proxy};
    use zbus::zvariant::{OwnedValue, Value};

    use super::{Desktop, MotionSource};

    pub(super) const APPEARANCE: &str = "org.freedesktop.appearance";
    pub(super) const GNOME: &str = "org.gnome.desktop.interface";
    pub(super) const KDE: &str = "org.kde.kdeglobals.KDE";

    /// Every setting followed, as (namespace, key).
    const WATCHED: [(&str, &str); 4] = [
        (APPEARANCE, "color-scheme"),
        (APPEARANCE, "reduced-motion"),
        (GNOME, "enable-animations"),
        (KDE, "AnimationDurationFactor"),
    ];

    /// Read the settings once, then follow changes until the bus goes
    /// away. Any failure just leaves "don't know".
    pub fn watch(desktop: &Desktop, ctx: &egui::Context) {
        let _ = run(desktop, ctx);
    }

    fn run(desktop: &Desktop, ctx: &egui::Context) -> zbus::Result<()> {
        run_on(&Connection::session()?, desktop, ctx)
    }

    /// [`run`] on a given bus (the tests' private one).
    pub(super) fn run_on(
        conn: &Connection,
        desktop: &Desktop,
        ctx: &egui::Context,
    ) -> zbus::Result<()> {
        let proxy = Proxy::new(
            conn,
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Settings",
        )?;
        // Subscribe first, so a change between the read and the
        // subscription isn't missed.
        let changes = proxy.receive_signal("SettingChanged")?;
        for (ns, key) in WATCHED {
            if let Some(value) = read(&proxy, ns, key) {
                apply(desktop, ns, key, &value);
            }
        }
        ctx.request_repaint();
        for msg in changes {
            let Ok((ns, key, value)) = msg.body().deserialize::<(String, String, OwnedValue)>()
            else {
                continue;
            };
            if apply(desktop, &ns, &key, &value) {
                ctx.request_repaint();
            }
        }
        Ok(())
    }

    /// Note one setting's value; false if it isn't one we follow.
    pub(super) fn apply(desktop: &Desktop, ns: &str, key: &str, value: &Value<'_>) -> bool {
        let value = unwrap(value);
        match (ns, key, value) {
            (APPEARANCE, "color-scheme", Value::U32(n)) => desktop.set_scheme(*n),
            (APPEARANCE, "reduced-motion", Value::U32(n)) => {
                // 0 is "no preference": leave it to the other sources.
                desktop.set_motion(MotionSource::Portal, (*n == 1).then_some(true));
            }
            (GNOME, "enable-animations", Value::Bool(on)) => {
                desktop.set_motion(MotionSource::Gnome, Some(!on));
            }
            (KDE, "AnimationDurationFactor", Value::F64(f)) => {
                desktop.set_motion(MotionSource::Kde, Some(*f <= 0.0));
            }
            _ => return false,
        }
        true
    }

    /// One setting: `ReadOne` (portal version 2), else the older `Read`,
    /// which wraps the value in one more variant.
    fn read(proxy: &Proxy<'_>, ns: &str, key: &str) -> Option<OwnedValue> {
        proxy
            .call("ReadOne", &(ns, key))
            .or_else(|_| proxy.call("Read", &(ns, key)))
            .ok()
    }

    /// The value inside any variants wrapped around it.
    fn unwrap<'a>(value: &'a Value<'a>) -> &'a Value<'a> {
        match value {
            Value::Value(inner) => unwrap(inner),
            v => v,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::collections::HashMap;
        use std::io::{BufRead, BufReader};
        use std::process::{Command, Stdio};
        use std::time::{Duration, Instant};
        use zbus::blocking::connection::Builder;
        use zbus::object_server::SignalEmitter;

        /// A desktop portal's Settings, answering the settings it's given.
        struct FakeSettings {
            values: HashMap<(String, String), OwnedValue>,
        }

        #[zbus::interface(name = "org.freedesktop.portal.Settings")]
        impl FakeSettings {
            fn read_one(&self, ns: &str, key: &str) -> zbus::fdo::Result<OwnedValue> {
                self.values
                    .get(&(ns.to_string(), key.to_string()))
                    .map(|v| v.try_clone().unwrap())
                    .ok_or_else(|| zbus::fdo::Error::Failed("no such setting".into()))
            }

            #[zbus(signal)]
            async fn setting_changed(
                emitter: &SignalEmitter<'_>,
                ns: &str,
                key: &str,
                value: Value<'_>,
            ) -> zbus::Result<()>;
        }

        /// The private bus, stopped when the test ends, pass or fail (a
        /// leftover one keeps the test's output open).
        struct Bus(std::process::Child);

        impl Drop for Bus {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }

        fn wait_until(what: &str, done: impl Fn() -> bool) {
            let start = Instant::now();
            while !done() {
                assert!(start.elapsed() < Duration::from_secs(5), "never: {what}");
                std::thread::sleep(Duration::from_millis(10));
            }
        }

        /// Against a fake portal on a private bus (never the user's): the
        /// first answers, then changes while running. Skips without
        /// `dbus-daemon`.
        #[test]
        fn follows_a_portal() {
            let Ok(child) = Command::new("dbus-daemon")
                .args(["--session", "--nofork", "--nopidfile", "--print-address=1"])
                .stdout(Stdio::piped())
                .spawn()
            else {
                eprintln!("skipped: no dbus-daemon");
                return;
            };
            let mut bus = Bus(child);
            let mut address = String::new();
            BufReader::new(bus.0.stdout.take().unwrap())
                .read_line(&mut address)
                .unwrap();
            let address = address.trim().to_string();
            let path = "/org/freedesktop/portal/desktop";
            let mut values = HashMap::new();
            values.insert(
                (APPEARANCE.into(), "color-scheme".into()),
                OwnedValue::from(2u32),
            );
            // A GNOME desktop with animations turned off.
            values.insert(
                (GNOME.into(), "enable-animations".into()),
                OwnedValue::from(false),
            );
            let server = Builder::address(address.as_str())
                .unwrap()
                .name("org.freedesktop.portal.Desktop")
                .unwrap()
                .serve_at(path, FakeSettings { values })
                .unwrap()
                .build()
                .unwrap();
            let desktop = Desktop::default();
            let d = desktop.clone();
            let client = Builder::address(address.as_str()).unwrap().build().unwrap();
            std::thread::spawn(move || run_on(&client, &d, &egui::Context::default()));
            wait_until("light", || desktop.theme() == Some(egui::Theme::Light));
            wait_until("reduced", || desktop.reduce_motion() == Some(true));
            let iface = server
                .object_server()
                .interface::<_, FakeSettings>(path)
                .unwrap();
            let change = |ns: &str, key: &str, value: Value<'_>| {
                zbus::block_on(FakeSettings::setting_changed(
                    iface.signal_emitter(),
                    ns,
                    key,
                    value,
                ))
                .unwrap();
            };
            change(APPEARANCE, "color-scheme", Value::U32(1));
            wait_until("dark", || desktop.theme() == Some(egui::Theme::Dark));
            change(APPEARANCE, "color-scheme", Value::U32(0));
            wait_until("no theme", || desktop.theme().is_none());
            change(GNOME, "enable-animations", Value::Bool(true));
            wait_until("full motion", || desktop.reduce_motion() == Some(false));
            change(APPEARANCE, "reduced-motion", Value::U32(1));
            wait_until("portal reduce", || desktop.reduce_motion() == Some(true));
            // Another setting changing leaves both alone.
            change(APPEARANCE, "accent-color", Value::U32(1));
            change(GNOME, "cursor-blink", Value::Bool(false));
            std::thread::sleep(Duration::from_millis(100));
            assert_eq!(desktop.theme(), None);
            assert_eq!(desktop.reduce_motion(), Some(true));
        }

        #[test]
        fn values_inside_variants() {
            let d = Desktop::default();
            let wrapped = Value::Value(Box::new(Value::Value(Box::new(Value::U32(2)))));
            assert!(apply(&d, APPEARANCE, "color-scheme", &wrapped));
            assert_eq!(d.theme(), Some(egui::Theme::Light));
            // The wrong type is ignored.
            assert!(!apply(&d, APPEARANCE, "color-scheme", &Value::Bool(true)));
            assert!(!apply(&d, GNOME, "enable-animations", &Value::U32(0)));
        }

        #[test]
        fn each_motion_source() {
            let d = Desktop::default();
            apply(&d, KDE, "AnimationDurationFactor", &Value::F64(0.0));
            assert_eq!(d.reduce_motion(), Some(true));
            apply(&d, KDE, "AnimationDurationFactor", &Value::F64(0.5));
            assert_eq!(d.reduce_motion(), Some(false));
            // The portal's "no preference" doesn't override GNOME's or KDE's.
            apply(&d, APPEARANCE, "reduced-motion", &Value::U32(0));
            assert_eq!(d.reduce_motion(), Some(false));
            apply(&d, GNOME, "enable-animations", &Value::Bool(false));
            assert_eq!(d.reduce_motion(), Some(true), "any source asking wins");
        }
    }
}

/// The Mac: its own Reduce motion setting, checked every few seconds
/// (there's no portal to say when it changes). Windows has no way to
/// read "Show animations" without unsafe code, which the app forbids, so
/// there only the Settings choice counts. Plain std, so it's built and
/// tested everywhere, and only run on the Mac.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod system {
    use std::time::Duration;

    use eframe::egui;

    use super::{Desktop, MotionSource};

    pub fn watch(desktop: &Desktop, ctx: &egui::Context) {
        loop {
            let now = reduce();
            if desktop.reduce_motion() != now {
                desktop.set_motion(MotionSource::System, now);
                ctx.request_repaint();
            }
            std::thread::sleep(Duration::from_secs(5));
        }
    }

    /// Accessibility → Display → Reduce motion.
    fn reduce() -> Option<bool> {
        let out = std::process::Command::new("defaults")
            .args(["read", "com.apple.universalaccess", "reduceMotion"])
            .output()
            .ok()?;
        parse(&out.stdout, out.status.success())
    }

    /// What `defaults read` printed: 1 reduce, 0 not. It fails when the
    /// setting was never changed, which means off.
    fn parse(stdout: &[u8], ok: bool) -> Option<bool> {
        if !ok {
            return Some(false);
        }
        match String::from_utf8_lossy(stdout).trim() {
            "1" => Some(true),
            "0" => Some(false),
            _ => None,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::parse;

        #[test]
        fn defaults_output() {
            assert_eq!(parse(b"1\n", true), Some(true));
            assert_eq!(parse(b"0\n", true), Some(false));
            assert_eq!(parse(b"", false), Some(false), "never set");
            assert_eq!(parse(b"maybe", true), None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Theme::{Dark, Light};

    #[test]
    fn saved_choice_wins_then_desktop_then_toolkit() {
        assert_eq!(resolve("dark", Some(Light), Some(Light)), Dark);
        assert_eq!(resolve("light", Some(Dark), None), Light);
        assert_eq!(resolve("system", Some(Light), Some(Dark)), Light);
        assert_eq!(resolve("system", None, Some(Light)), Light);
        assert_eq!(resolve("system", None, None), Dark);
        // An unknown value (a newer version's) behaves as System.
        assert_eq!(resolve("sepia", Some(Light), None), Light);
    }

    #[test]
    fn motion_choice_then_desktop() {
        assert!(reduce_motion("reduce", Some(false)));
        assert!(!reduce_motion("full", Some(true)));
        assert!(reduce_motion("system", Some(true)));
        assert!(!reduce_motion("system", Some(false)));
        assert!(!reduce_motion("system", None));
        assert!(reduce_motion("later", Some(true)));
    }

    #[test]
    fn portal_numbers() {
        let d = Desktop::default();
        assert_eq!(d.theme(), None);
        d.set_scheme(1);
        assert_eq!(d.theme(), Some(Dark));
        let clone = d.clone();
        clone.set_scheme(2);
        assert_eq!(d.theme(), Some(Light), "clones share the setting");
        d.set_scheme(7);
        assert_eq!(d.theme(), None);
        assert_eq!(d.reduce_motion(), None);
        clone.set_motion(MotionSource::System, Some(true));
        assert_eq!(d.reduce_motion(), Some(true));
    }
}
