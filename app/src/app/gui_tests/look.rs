//! Look: nothing clipped or overlapping at the larger text sizes or in a
//! small window, and Reset appearance.

use std::collections::HashSet;

use eframe::egui::{self, Key, Modifiers};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

use super::support::{Scratch, app_sized, click, click_button, press};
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
    config.address_book = nightcarrier_book::default_book();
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
    h.state_mut().show_book = true;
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
    h.state_mut().show_book = false;
    h.state_mut().show_settings = true;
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

/// A small window (800 × 600): Settings scrolls instead of running off
/// the screen, and the address book still fits.
#[test]
fn a_small_window_still_fits() {
    let found = all_problems(100, egui::vec2(800.0, 600.0));
    assert!(found.is_empty(), "{}", found.join("\n"));
    // Settings' last control can be scrolled into view and used.
    let s = Scratch::new("small");
    let mut h = app_sized(&s.config_path(), egui::vec2(800.0, 600.0));
    h.state_mut().show_settings = true;
    h.run_steps(3);
    let reset = h.get_by_label("Reset appearance");
    let screen = screen_rect(&h);
    reset.scroll_to_me();
    h.run_steps(3);
    let rect = h.get_by_label("Reset appearance").rect();
    assert!(screen.contains_rect(rect), "{rect:?} not on screen");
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
    h.state_mut().show_settings = true;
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
