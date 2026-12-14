//! Reduced motion (TERM-25): flashing text, the cursor and the bell stay
//! still when the desktop asks, or Settings says Reduce.

use std::time::{Duration, Instant};

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::features::board_with;
use super::keys::call;
use super::support::{app, click, set_focused, set_fullscreen, wait_for};
use crate::app::App;
use crate::desktop::MotionSource;

/// Over at least `secs` of real time and 25 frames (a slow CI machine
/// draws fewer frames a second): how many frames showed the blinking
/// text, the cursor, both off.
fn watch(h: &mut Harness<'static, App>, secs: f32) -> (usize, usize, usize) {
    let (mut text_off, mut cursor_off, mut frames) = (0, 0, 0);
    let end = Instant::now() + Duration::from_secs_f32(secs);
    while Instant::now() < end || frames < 25 {
        h.step();
        frames += 1;
        text_off += usize::from(!h.state().blink_shown);
        cursor_off += usize::from(!h.state().cursor_drawn);
        std::thread::sleep(Duration::from_millis(20));
    }
    (text_off, cursor_off, frames)
}

/// Ring the bell from the board and wait until it's heard.
fn ring(h: &mut Harness<'static, App>, board: &super::support::FakeBoard, n: u64) {
    board.send(b"\x07");
    wait_for(h, 3.0, "the bell", |h| h.state().bells == n);
    h.run_steps(2);
}

#[test]
fn reduced_motion_keeps_things_still() {
    let (s, board, mut config) = board_with("ansi", b"Ready. \x1b[5mFLASH\x1b[0m");
    config.cursor_blink = true;
    s.save(&config);
    let mut h = app(&s.config_path());
    call(&mut h, "Test board", "FLASH");
    set_focused(&mut h, true);

    // The desktop asks for reduced motion (Settings: Follow desktop).
    assert_eq!(h.state().config.motion, "system");
    h.state()
        .desktop
        .set_motion(MotionSource::Gnome, Some(true));
    h.state_mut().cursor_activity = Instant::now();
    let (text_off, cursor_off, frames) = watch(&mut h, 1.3);
    assert!(frames > 20, "{frames} frames");
    assert_eq!(text_off, 0, "flashing text went off");
    assert_eq!(cursor_off, 0, "the cursor blinked");
    assert_eq!(h.ctx.style().animation_time, 0.0, "egui still animates");
    ring(&mut h, &board, 1);
    assert!(h.state().bell_flash_until.is_none(), "the screen flashed");
    assert!(h.state().bell_symbol_shown());
    h.get_by_label("🔔 Bell");
    // It goes after a while.
    wait_for(&mut h, 4.0, "the bell symbol to go", |h| {
        !h.state().bell_symbol_shown()
    });
    // Its time is up; the next frames draw the status bar without it.
    h.run_steps(2);
    assert!(h.query_by_label("🔔 Bell").is_none());

    // The desktop says full motion again: everything moves as before.
    h.state()
        .desktop
        .set_motion(MotionSource::Gnome, Some(false));
    h.state_mut().cursor_activity = Instant::now();
    let (text_off, cursor_off, _) = watch(&mut h, 1.3);
    assert!(text_off > 0, "flashing text never flashed");
    assert!(cursor_off > 0, "the cursor never blinked");
    assert!(h.ctx.style().animation_time > 0.0);
    ring(&mut h, &board, 2);
    assert!(!h.state().bell_symbol_shown());
    assert!(h.state().bell_flash_until.is_some(), "no flash");

    // Settings → Reduce wins over the desktop's full motion, and is saved.
    h.state_mut().windows.show_settings = true;
    h.run_steps(3);
    h.get_by_label("Reduce").scroll_to_me();
    h.run_steps(2);
    click(&mut h, "Reduce");
    h.state_mut().windows.show_settings = false;
    h.state_mut().bell_flash_until = None;
    h.run_steps(2);
    let (text_off, cursor_off, _) = watch(&mut h, 1.0);
    assert_eq!((text_off, cursor_off), (0, 0));
    ring(&mut h, &board, 3);
    assert!(h.state().bell_symbol_shown());
    assert!(h.state().bell_flash_until.is_none());
    assert_eq!(
        nightcarrier_book::Config::load(&s.config_path())
            .unwrap()
            .motion,
        "reduce"
    );
}

/// In full screen the status bar is hidden, so with reduced motion it
/// comes back while the bell shows.
#[test]
fn the_bell_shows_in_full_screen_too() {
    let (s, board, mut config) = board_with("ansi", b"Ready.");
    config.motion = "reduce".into();
    s.save(&config);
    let mut h = app(&s.config_path());
    call(&mut h, "Test board", "Ready.");
    set_fullscreen(&mut h, true);
    h.run_steps(3);
    assert!(
        h.query_by_label_contains("Rx:").is_none(),
        "status bar hidden"
    );
    ring(&mut h, &board, 1);
    h.get_by_label("🔔 Bell");
    wait_for(&mut h, 4.0, "the bar to hide again", |h| {
        h.query_by_label_contains("Rx:").is_none()
    });
}
