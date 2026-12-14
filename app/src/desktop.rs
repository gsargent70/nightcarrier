//! What the desktop says about how it should look: dark or light
//! (TERM-24).
//!
//! On Windows and macOS the window toolkit reports the system theme and
//! egui follows it. On Linux it doesn't (under Wayland winit never asks),
//! so a background thread reads the desktop portal's
//! `org.freedesktop.appearance` settings over D-Bus and listens for
//! changes. Without a portal, or when it has no preference, the answer is
//! "don't know" and the caller falls back to egui's own idea, then Dark.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use eframe::egui;

/// The desktop's settings, as far as they're known. Cheap to clone; the
/// watcher thread updates every clone.
#[derive(Clone, Default)]
pub struct Desktop {
    /// 0 don't know, 1 dark, 2 light (the portal's own numbers).
    scheme: Arc<AtomicU8>,
}

impl Desktop {
    /// Start watching the desktop. Repaints `ctx` when a setting changes.
    pub fn watch(ctx: &egui::Context) -> Self {
        let desktop = Self::default();
        #[cfg(target_os = "linux")]
        {
            let d = desktop.clone();
            let ctx = ctx.clone();
            let _ = std::thread::Builder::new()
                .name("desktop-settings".into())
                .spawn(move || portal::watch(&d, &ctx));
        }
        #[cfg(not(target_os = "linux"))]
        let _ = ctx;
        desktop
    }

    /// The desktop's preferred theme, if it says.
    pub fn theme(&self) -> Option<egui::Theme> {
        match self.scheme.load(Ordering::Relaxed) {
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
        self.scheme.store(v, Ordering::Relaxed);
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

#[cfg(target_os = "linux")]
mod portal {
    use eframe::egui;
    use zbus::blocking::{Connection, Proxy};
    use zbus::zvariant::{OwnedValue, Value};

    use super::Desktop;

    const APPEARANCE: &str = "org.freedesktop.appearance";

    /// Read the settings once, then follow changes until the bus goes
    /// away. Any failure just leaves "don't know".
    pub fn watch(desktop: &Desktop, ctx: &egui::Context) {
        let _ = run(desktop, ctx);
    }

    fn run(desktop: &Desktop, ctx: &egui::Context) -> zbus::Result<()> {
        run_on(&Connection::session()?, desktop, ctx)
    }

    /// [`run`] on a given bus (the tests' private one).
    fn run_on(conn: &Connection, desktop: &Desktop, ctx: &egui::Context) -> zbus::Result<()> {
        let proxy = Proxy::new(
            conn,
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Settings",
        )?;
        // Subscribe first, so a change between the read and the
        // subscription isn't missed.
        let changes = proxy.receive_signal("SettingChanged")?;
        if let Some(v) = read(&proxy, APPEARANCE, "color-scheme") {
            desktop.set_scheme(v);
            ctx.request_repaint();
        }
        for msg in changes {
            let Ok((ns, key, value)) = msg.body().deserialize::<(String, String, OwnedValue)>()
            else {
                continue;
            };
            if ns == APPEARANCE
                && key == "color-scheme"
                && let Some(v) = as_u32(&value)
            {
                desktop.set_scheme(v);
                ctx.request_repaint();
            }
        }
        Ok(())
    }

    /// One setting: `ReadOne` (portal version 2), else the older `Read`,
    /// which wraps the value in one more variant.
    fn read(proxy: &Proxy<'_>, ns: &str, key: &str) -> Option<u32> {
        let value: OwnedValue = proxy
            .call("ReadOne", &(ns, key))
            .or_else(|_| proxy.call("Read", &(ns, key)))
            .ok()?;
        as_u32(&value)
    }

    /// A number, looking through any variants wrapped around it.
    fn as_u32(value: &Value<'_>) -> Option<u32> {
        match value {
            Value::U32(n) => Some(*n),
            Value::Value(inner) => as_u32(inner),
            _ => None,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::io::{BufRead, BufReader};
        use std::process::{Command, Stdio};
        use std::time::{Duration, Instant};
        use zbus::blocking::connection::Builder;
        use zbus::object_server::SignalEmitter;

        /// A desktop portal's Settings, answering only `color-scheme`.
        struct FakeSettings {
            scheme: u32,
        }

        #[zbus::interface(name = "org.freedesktop.portal.Settings")]
        impl FakeSettings {
            fn read_one(&self, ns: &str, key: &str) -> zbus::fdo::Result<OwnedValue> {
                if ns == APPEARANCE && key == "color-scheme" {
                    Ok(OwnedValue::from(self.scheme))
                } else {
                    Err(zbus::fdo::Error::Failed("no such setting".into()))
                }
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

        fn wait_for(desktop: &Desktop, want: Option<egui::Theme>) {
            let start = Instant::now();
            while desktop.theme() != want {
                assert!(
                    start.elapsed() < Duration::from_secs(5),
                    "still {:?}",
                    desktop.theme()
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        }

        /// Against a fake portal on a private bus (never the user's): the
        /// first answer, then a change while running. Skips without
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
            let server = Builder::address(address.as_str())
                .unwrap()
                .name("org.freedesktop.portal.Desktop")
                .unwrap()
                .serve_at(path, FakeSettings { scheme: 2 })
                .unwrap()
                .build()
                .unwrap();
            let desktop = Desktop::default();
            let d = desktop.clone();
            let client = Builder::address(address.as_str()).unwrap().build().unwrap();
            std::thread::spawn(move || run_on(&client, &d, &egui::Context::default()));
            wait_for(&desktop, Some(egui::Theme::Light));
            let iface = server
                .object_server()
                .interface::<_, FakeSettings>(path)
                .unwrap();
            for (value, want) in [(1, Some(egui::Theme::Dark)), (0, None)] {
                zbus::block_on(FakeSettings::setting_changed(
                    iface.signal_emitter(),
                    APPEARANCE,
                    "color-scheme",
                    Value::U32(value),
                ))
                .unwrap();
                wait_for(&desktop, want);
            }
            // Another setting changing leaves the theme alone.
            zbus::block_on(FakeSettings::setting_changed(
                iface.signal_emitter(),
                APPEARANCE,
                "accent-color",
                Value::U32(1),
            ))
            .unwrap();
            std::thread::sleep(Duration::from_millis(100));
            assert_eq!(desktop.theme(), None);
        }

        #[test]
        fn numbers_inside_variants() {
            assert_eq!(as_u32(&Value::U32(1)), Some(1));
            let wrapped = Value::Value(Box::new(Value::Value(Box::new(Value::U32(2)))));
            assert_eq!(as_u32(&wrapped), Some(2));
            assert_eq!(as_u32(&Value::Bool(true)), None);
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
    }
}
