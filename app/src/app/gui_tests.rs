//! Whole-app tests: the real [`App`] runs in egui_kittest with no window,
//! found and clicked by its widgets' labels (through the accessibility
//! tree), with settings in a scratch folder. Each test here replaces a
//! check that was on `docs/HAND-TESTING.md`.

mod support;

mod boards;
mod cterm;
mod features;
mod keyring;
mod keys;
mod look;
mod mail;
mod motion;
mod palette;
mod rescue;
mod screens;
mod session_text;
mod speech;
mod ssh;
mod tls;
mod transfers;
mod updating;
mod websocket;
