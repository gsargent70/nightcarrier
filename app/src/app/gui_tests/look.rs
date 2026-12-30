//! Look: nothing clipped or overlapping at the larger text sizes or in a
//! small window, and Reset appearance.

use std::collections::HashSet;

use eframe::egui::{self, Key, Modifiers};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

use super::support::{
    Behaviour, FakeBoard, Scratch, app, app_sized, click, click_button, press, shows_containing,
    wait_for,
};
use crate::app::App;

/// Roles of the widgets a person reads or clicks.
fn is_widget(role: Role) -> bool {
    matches!(
        role,
        Role::Button
            | Role::CheckBox
            | Role::RadioButton
            | Role::Label
            | Role::TextInput
            | Role::MultilineTextInput
            | Role::ComboBox
            | Role::SpinButton
            | Role::Slider
            | Role::Link
    )
}

#[derive(Debug, Clone)]
struct Widget {
    id: String,
    name: String,
    rect: egui::Rect,
}

/// The widgets under `node` (not the parts inside a widget).
fn widgets(node: &egui_kittest::Node<'_>, out: &mut Vec<Widget>) {
    for child in node.children() {
        let ak = child.accesskit_node();
        if is_widget(ak.role()) {
            let rect = child.rect();
            if rect.width() > 0.0 && rect.height() > 0.0 {
                let name = ak
                    .label()
                    .or_else(|| ak.value())
                    .unwrap_or_else(|| format!("{:?}", ak.role()));
                out.push(Widget {
                    id: format!("{:?}", ak.id()),
                    name,
                    rect,
                });
            }
        } else {
            widgets(&child, out);
        }
    }
}

/// What's wrong with these widgets' layout inside `area`: any that stick
/// out of it sideways (cut off), or that overlap another (drawn over).
/// Widgets above or below `area` are scrolled out of view, which is fine.
fn problems(ws: &[Widget], area: egui::Rect, what: &str) -> Vec<String> {
    let mut out = Vec::new();
    let shown: Vec<&Widget> = ws
        .iter()
        .filter(|w| w.rect.max.y > area.min.y + 1.0 && w.rect.min.y < area.max.y - 1.0)
        .collect();
    for w in &shown {
        if w.rect.min.x < area.min.x - 1.0 || w.rect.max.x > area.max.x + 1.0 {
            out.push(format!(
                "{what}: \"{}\" sticks out sideways ({:?} outside {:?})",
                w.name, w.rect, area
            ));
        }
    }
    for (i, a) in shown.iter().enumerate() {
        for b in &shown[i + 1..] {
            let overlap = a.rect.intersect(b.rect);
            if overlap.width() > 1.0 && overlap.height() > 1.0 {
                out.push(format!(
                    "{what}: \"{}\" and \"{}\" overlap ({:?} / {:?})",
                    a.name, b.name, a.rect, b.rect
                ));
            }
        }
    }
    out
}

fn screen_rect(h: &Harness<'static, App>) -> egui::Rect {
    h.ctx.content_rect()
}

/// The problems in the window titled `title`, which must fit on screen.
fn window_problems(h: &Harness<'static, App>, title: &str) -> Vec<String> {
    let win = h.get_by_role_and_label(Role::Window, title);
    let mut ws = Vec::new();
    widgets(&win, &mut ws);
    let rect = win.rect();
    let mut out = Vec::new();
    if !screen_rect(h).expand(1.0).contains_rect(rect) {
        out.push(format!(
            "{title}: the window doesn't fit on screen ({rect:?} in {:?})",
            screen_rect(h)
        ));
    }
    out.extend(problems(&ws, rect, title));
    out
}

/// The problems in a menu opened from the menu bar: the widgets that
/// appeared when it opened.
fn menu_problems(h: &mut Harness<'static, App>, menu: &str) -> Vec<String> {
    let mut before = Vec::new();
    widgets(&h.root(), &mut before);
    let seen: HashSet<String> = before.into_iter().map(|w| w.id).collect();
    click(h, menu);
    let mut after = Vec::new();
    widgets(&h.root(), &mut after);
    let items: Vec<Widget> = after
        .into_iter()
        .filter(|w| !seen.contains(&w.id))
        .collect();
    assert!(!items.is_empty(), "the {menu} menu opened");
    let out = problems(&items, screen_rect(h), &format!("{menu} menu"));
    press(h, Modifiers::NONE, Key::Escape);
    out
}

/// Everything the text-size check looks at, at this size and window size.
fn all_problems(text_size: u16, size: egui::Vec2) -> Vec<String> {
    let s = Scratch::new("look");
    let mut config = s.config();
    config.text_size = text_size;
    // Without two of the C64 boards, so the list needn't scroll:
    // rows scrolled out of sight would count as drawn over its buttons.
    config.address_book = nightcarrier_book::default_book().split_off(2);
    // A download folder deep in a long path, like macOS's temporary
    // folders (/var/folders/…/T/…), which once made Settings too wide.
    config.download_dir = Some(
        s.dir
            .join("a long folder name somebody chose for their BBS downloads")
            .join("Commodore 64 and Amiga")
            .join("2026"),
    );
    s.save(&config);
    let mut h = app_sized(&s.config_path(), size);
    h.run_steps(3);
    let mut out = Vec::new();
    for menu in ["Terminal", "Edit", "View", "Transfer", "Buffer", "Help"] {
        out.extend(menu_problems(&mut h, menu));
    }
    h.state_mut().windows.show_book = true;
    h.run_steps(3);
    out.extend(window_problems(&h, "Address Book"));
    click_button(&mut h, "New");
    h.run_steps(2);
    // The entry editor shows in the address book's window.
    out.extend(
        window_problems(&h, "Address Book")
            .into_iter()
            .map(|p| format!("entry editor: {p}")),
    );
    h.state_mut().edit = None;
    h.state_mut().windows.show_book = false;
    h.state_mut().windows.show_settings = true;
    h.run_steps(3);
    out.extend(window_problems(&h, "Settings"));
    out
}

/// Text size Large and Larger: nothing clipped or drawn over in the
/// menus, the address book, its entry editor or Settings.
#[test]
fn larger_text_sizes_clip_nothing() {
    let mut found = Vec::new();
    for (size, _) in crate::theme::TEXT_SIZES {
        found.extend(
            all_problems(size, egui::vec2(1100.0, 760.0))
                .into_iter()
                .map(|p| format!("text size {size}: {p}")),
        );
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// The notice about a settings file with many things wrong in it (SET-21)
/// fits a small window at every text size, its buttons on the screen.
#[test]
fn the_settings_file_notice_fits() {
    for (size, _) in crate::theme::TEXT_SIZES {
        let s = Scratch::new("rescue-look");
        let mut v = serde_json::to_value(s.config()).unwrap();
        v["textSize"] = size.into();
        for e in v["addressBook"].as_array_mut().unwrap() {
            e["port"] = (-1).into();
            e["name"] = "A board with quite a long name, as some of them have".into();
        }
        std::fs::write(s.config_path(), v.to_string()).unwrap();
        let h = app_sized(&s.config_path(), egui::vec2(800.0, 600.0));
        assert!(h.query_by_label("… and 4 more").is_some());
        let found = window_problems(&h, "Settings file");
        assert!(found.is_empty(), "text size {size}: {}", found.join("\n"));
        for label in ["Close", "Open Folder"] {
            let rect = h.get_by_label(label).rect();
            assert!(
                screen_rect(&h).contains_rect(rect),
                "{size}: {label} {rect:?}"
            );
        }
    }
}

/// A small window (800 × 600): Settings scrolls instead of running off
/// the screen, and the address book still fits.
#[test]
fn a_small_window_still_fits() {
    let found = all_problems(100, egui::vec2(800.0, 600.0));
    assert!(found.is_empty(), "{}", found.join("\n"));
    // Settings' last control can be scrolled into view and used.
    let s = Scratch::new("small");
    let mut h = app_sized(&s.config_path(), egui::vec2(800.0, 600.0));
    h.state_mut().windows.show_settings = true;
    h.run_steps(3);
    let reset = h.get_by_label("Reset appearance");
    let screen = screen_rect(&h);
    reset.scroll_to_me();
    h.run_steps(3);
    let rect = h.get_by_label("Reset appearance").rect();
    assert!(screen.contains_rect(rect), "{rect:?} not on screen");
}

/// BOOK-18: during a call, at 800 pixels wide and every text size, the
/// status bar's items (the online timer among them) neither overlap nor
/// run off the window; nor does the preview offer after hanging up
/// (BOOK-19).
#[test]
fn status_bar_fits_during_a_call() {
    let board = FakeBoard::start(Behaviour::Answer(b"HI".to_vec()));
    let mut found = Vec::new();
    for (size, _) in crate::theme::TEXT_SIZES {
        let s = Scratch::new("statusbar");
        let mut config = s.config();
        config.text_size = size;
        let mut entry = board.entry("A board with a long name", "c64");
        entry.telnet = true;
        config.address_book = vec![entry.clone()];
        s.save(&config);
        let mut h = app_sized(&s.config_path(), egui::vec2(800.0, 600.0));
        let ctx = h.ctx.clone();
        h.state_mut().connect(&ctx, entry);
        wait_for(&mut h, 5.0, "the call", |h| h.state().is_connected());
        h.state_mut().session.as_mut().unwrap().ahead = std::time::Duration::from_secs(3 * 3600);
        h.run_steps(3);
        let timer = h.get_by_label_contains("Online 3:00:0").rect();
        let screen = screen_rect(&h);
        let bar = egui::Rect::from_x_y_ranges(screen.x_range(), timer.y_range());
        let mut ws = Vec::new();
        widgets(&h.root(), &mut ws);
        let items: Vec<Widget> = ws
            .into_iter()
            .filter(|w| w.rect.center().y > bar.min.y && w.rect.center().y < bar.max.y)
            .collect();
        assert!(items.len() > 4, "{items:?}");
        found.extend(
            problems(&items, screen, "status bar")
                .into_iter()
                .map(|p| format!("text size {size}: {p}")),
        );
        // BOOK-19: hanging up offers the screen as the board's preview.
        press(&mut h, Modifiers::ALT, Key::H);
        h.run_steps(3);
        found.extend(
            window_problems(&h, "Board preview")
                .into_iter()
                .map(|p| format!("text size {size}: {p}")),
        );
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// Reset appearance puts the look back and leaves the download folder,
/// macros and address book alone.
#[test]
fn reset_appearance_keeps_everything_else() {
    let s = Scratch::new("reset");
    let mut config = s.config();
    config.theme = "light".into();
    config.text_size = 130;
    config.scale = 3;
    config.crt_scanlines = true;
    config.bell = "off".into();
    config.macros = vec!["hello\n".into()];
    config.address_book = nightcarrier_book::default_book();
    let download_dir = config.download_dir.clone();
    let book_len = config.address_book.len();
    s.save(&config);
    let mut h = app_sized(&s.config_path(), egui::vec2(1100.0, 760.0));
    h.state_mut().windows.show_settings = true;
    h.run_steps(3);
    h.get_by_label("Reset appearance").scroll_to_me();
    h.run_steps(2);
    click(&mut h, "Reset appearance");
    let d = nightcarrier_book::Config::default();
    let after = nightcarrier_book::Config::load(&s.config_path()).unwrap();
    for c in [&h.state().config, &after] {
        assert_eq!(c.theme, d.theme);
        assert_eq!(c.text_size, d.text_size);
        assert_eq!(c.scale, d.scale);
        assert_eq!(c.crt_scanlines, d.crt_scanlines);
        assert_eq!(c.bell, d.bell);
        assert_eq!(c.download_dir, download_dir);
        assert_eq!(c.macros.first().map(String::as_str), Some("hello\n"));
        assert_eq!(c.address_book.len(), book_len);
    }
    // And the window follows at once.
    h.run_steps(2);
    assert_eq!(h.ctx.theme(), egui::Theme::Dark);
}

/// The System theme follows the desktop as it changes, and a chosen
/// Dark or Light ignores it (TERM-24).
#[test]
fn system_theme_follows_the_desktop() {
    let s = Scratch::new("system-theme");
    let config = s.config();
    assert_eq!(config.theme, "system", "new settings start on System");
    s.save(&config);
    let mut h = app(&s.config_path());
    h.run_steps(2);
    assert_eq!(h.ctx.theme(), egui::Theme::Dark, "the desktop hasn't said");
    h.state().desktop.set_scheme(2);
    h.run_steps(2);
    assert_eq!(h.ctx.theme(), egui::Theme::Light, "desktop went light");
    h.state().desktop.set_scheme(1);
    h.run_steps(2);
    assert_eq!(h.ctx.theme(), egui::Theme::Dark, "desktop went dark");
    // Choosing Light in Settings wins over the dark desktop.
    h.state_mut().windows.show_settings = true;
    h.run_steps(3);
    h.get_by_label("Light").scroll_to_me();
    h.run_steps(2);
    click(&mut h, "Light");
    h.run_steps(2);
    assert_eq!(h.ctx.theme(), egui::Theme::Light);
    // And System follows the desktop again.
    h.get_by_label("System").scroll_to_me();
    h.run_steps(2);
    click(&mut h, "System");
    h.run_steps(2);
    assert_eq!(h.ctx.theme(), egui::Theme::Dark);
    assert_eq!(
        nightcarrier_book::Config::load(&s.config_path())
            .unwrap()
            .theme,
        "system"
    );
}

/// Settings changed in the Settings window apply at once and are still
/// there after a restart.
#[test]
fn settings_changes_survive_a_restart() {
    let s = Scratch::new("persist");
    s.save(&s.config());
    let mut h = app(&s.config_path());
    h.state_mut().windows.show_settings = true;
    h.run_steps(3);
    for label in [
        "Light",
        "Larger",
        "Scanlines",
        "Ask where to save after a download",
    ] {
        h.get_by_label(label).scroll_to_me();
        h.run_steps(2);
        click(&mut h, label);
    }
    h.run_steps(2);
    assert_eq!(h.ctx.theme(), egui::Theme::Light, "applies at once");
    drop(h);
    let mut h = app(&s.config_path());
    h.run_steps(3);
    let c = &h.state().config;
    assert_eq!(c.theme, "light");
    assert!(c.text_size > 100, "text size {}", c.text_size);
    assert!(c.crt_scanlines);
    assert!(c.prompt_after_receive);
    assert_eq!(h.ctx.theme(), egui::Theme::Light);
}

/// Every character the interface's own text uses exists in egui's fonts
/// (a missing one draws as a box, as "→" did in five hints). Scans the
/// string literals in `app/src`, leaving out tests and comments.
#[test]
fn interface_text_has_every_glyph() {
    let s = Scratch::new("glyphs");
    let h = app(&s.config_path());
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![root.clone()];
    let mut missing = std::collections::BTreeMap::<char, String>::new();
    let mut checked = 0;
    while let Some(p) = files.pop() {
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n == "gui_tests") {
                continue;
            }
            files.extend(std::fs::read_dir(&p).unwrap().map(|e| e.unwrap().path()));
            continue;
        }
        if p.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let text = std::fs::read_to_string(&p).unwrap();
        // The code before any test module.
        let code = text.split("#[cfg(test)]\nmod tests").next().unwrap();
        for (c, line) in string_chars(code) {
            checked += 1;
            let font = egui::FontId::proportional(14.0);
            if !h.ctx.fonts_mut(|f| f.has_glyph(&font, c)) {
                missing
                    .entry(c)
                    .or_insert_with(|| format!("{}:{line}", p.display()));
            }
        }
    }
    assert!(checked > 20, "found only {checked} characters to check");
    assert!(missing.is_empty(), "no glyph for: {missing:#?}");
}

/// The non-ASCII characters inside the string literals of Rust `code`,
/// with their line numbers; comments and `'"'` char literals are skipped.
fn string_chars(code: &str) -> Vec<(char, usize)> {
    let mut out = Vec::new();
    let mut line = 1;
    let mut in_string = false;
    let mut chars = code.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\n' {
            line += 1;
        }
        if in_string {
            match c {
                '\\' => {
                    // An escape: `\"` doesn't end the string.
                    if chars.next() == Some('\n') {
                        line += 1;
                    }
                }
                '"' => in_string = false,
                c if !c.is_ascii() => out.push((c, line)),
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_string = true,
            '/' if chars.peek() == Some(&'/') => {
                // A comment, to the end of the line.
                for c in chars.by_ref() {
                    if c == '\n' {
                        line += 1;
                        break;
                    }
                }
            }
            '\'' => {
                // '"' and '\'' are chars, not strings.
                let mut ahead = chars.clone();
                if let (Some(a), Some(b)) = (ahead.next(), ahead.next())
                    && (b == '\'' || (a == '\\' && ahead.next() == Some('\'')))
                {
                    chars = ahead;
                }
            }
            _ => {}
        }
    }
    out
}

#[test]
fn string_chars_reads_whole_strings() {
    let code = "let a = '\"'; // “x”\nlet b = \"é \\\" ü\n  → end\";\nlet c = 'ö';";
    assert_eq!(string_chars(code), vec![('é', 2), ('ü', 2), ('→', 3)]);
}

/// A portable copy (SET-19) says in About where it keeps its settings;
/// an installed one says nothing about it.
#[test]
fn about_names_a_portable_copys_folder() {
    let s = Scratch::new("portable");
    s.save(&s.config());
    let mut h = app(&s.config_path());
    h.state_mut().windows.show_about = true;
    h.run_steps(3);
    assert!(!shows_containing(&h, "Portable copy"));
    h.state_mut().portable = Some(s.dir.join("data"));
    h.run_steps(3);
    assert!(shows_containing(
        &h,
        "Portable copy: settings and data are kept in"
    ));
    assert!(shows_containing(
        &h,
        &s.dir.join("data").display().to_string()
    ));
}
