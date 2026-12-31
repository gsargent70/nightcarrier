# NightCarrier — notes for Claude

Multi-machine retro BBS terminal (Rust/egui). The C64 (PETSCII) is the
first machine profile. Private notes that must stay out of the repo are in
`CLAUDE.local.md` (git-ignored).

## Build / run / test

- Rust is **1.90** via mise (not activated globally). Use `./run.sh` to run,
  or for cargo:
  `C=$(mise where rust@1.90.0); env -u CARGO_HOME -u RUSTUP_HOME PATH="$C:$PATH" CARGO_TARGET_DIR=target cargo <cmd>`
  (keep `$PATH` so `gh` stays reachable).
- Before every PR, run all of:
  - `cargo fmt --all --check`
  - `cargo clippy --workspace --all-targets`
  - `cargo clippy -p nightcarrier --features test-control --all-targets`
  - `cargo test --workspace`
- GitHub Actions (`.github/workflows/ci.yml`) runs the same checks, with
  clippy warnings as errors, on every PR and on `main` (there with a Mac
  test run too, TEST-11). Check it's green
  before asking for a merge (`gh pr checks N`).
- MSRV is 1.90, so newer crates are held back: **eframe 0.33**, **rfd 0.17**.
  `cargo add` warns when it skips a version; keep `rust-version` as is unless
  the user wants to move to a newer Rust.
- `Cargo.lock` is committed and the installer builds with `--locked`. Commit
  lock-file changes together with the dependency change that caused them.
- **Whole-app tests** (`app/src/app/gui_tests/`, a child of `app` so they
  reach `App`'s private fields) drive the real `App` with egui_kittest
  against fake TCP boards (`support::FakeBoard`) and the in-process SSH
  board (`ssh::test_board`), with no window. Find widgets by label or role,
  never by position; `support::click` scrolls a widget into view and waits
  for it to stop moving first. Test-only hooks: `notify::SHOWN` (captured
  notifications), `dialogs::script` (answers file dialogs and records what
  they'd show), `App::calls_made` and `App::cursor_drawn`. The YMODEM and
  ZMODEM tests need lrzsz and one Kermit test needs `gkermit` (they skip
  without them); CI installs both. Every new
  test must fail when its feature is broken on purpose, and pass five runs
  in a row.
- Checks outside `cargo test`, each a script that cleans up after itself:
  `tools/keyring-test/run.sh` (auto-login in a private Secret Service, in CI,
  never the user's keyring), `tools/desktop-test/run.sh` (Open with
  NightCarrier, in CI), `tools/png-test/run.sh` (the PNG matches the
  screen; needs a test-control build and the offscreen desktop),
  `tools/portable-test/run.sh` (portable mode with a copied test-control
  build in a release-shaped folder: settings and ROMs in its `data`,
  none in the throwaway XDG folders),
  `tools/a11y-test/run.sh` (what a screen reader hears, over real AT-SPI
  on the offscreen desktop's own accessibility bus via `offscreen.sh
  --a11y`; needs a test-control build, at-spi2-core, python-gobject and
  dbus-python),
  `tools/flatpak-test/run.sh BUNDLE` (a release bundle in a throwaway
  Flatpak folder under `~/.cache/nightcarrier-test`), and the on-demand
  `public_bbs_list_imports_and_calls` (`NIGHTCARRIER_TEST_BBS_LIST`).
- `cargo clippy` and `cargo test` don't rebuild the binary you launch. Run
  `cargo build -p nightcarrier [--features test-control]` before GUI tests.

## Packaging

- **Releases:** `packaging/build-linux.sh` makes
  `dist/nightcarrier-<ver>-x86_64-linux.tar.gz`. `.github/workflows/release.yml`
  builds it on Ubuntu 22.04 (glibc 2.35), starts it on clean Ubuntu, Debian,
  Fedora and Arch containers (`packaging/check-linux.sh`, Xvfb + Mesa,
  screenshots as artifacts), and on a `vX.Y.Z` tag publishes it with
  `SHA256SUMS`. `packaging/build-appimage.sh` packs the same folder into
  `dist/nightcarrier-<ver>-x86_64.AppImage` (checked the same way, with
  `APPIMAGE_EXTRACT_AND_RUN=1`); it runs a downloaded appimagetool, so
  build it in CI, not on the user's machine. To release: a PR bumping `version` in `Cargo.toml` (and the
  changelog), merge, then tag `main` with `vX.Y.Z` and push the tag. The tag
  must match the version.

- **Signed releases (SET-16):** the publish job runs
  `packaging/sign-release.sh`, giving every package and `SHA256SUMS` a
  `.minisig` with the trusted comment `nightcarrier <tag> <file>`, checked
  against `packaging/minisign.pub`. The key is in the repository secrets
  `MINISIGN_SECRET_KEY` (the key file's text) and `MINISIGN_PASSWORD`;
  the user made it and keeps the only other copy. Never change
  `minisign.pub` without the user: the app has it built in, and a new key
  means older copies refuse updates. PR builds try the script with a
  throwaway key (job `sign-check`). After a release, check
  `minisign -V -p packaging/minisign.pub -m SHA256SUMS`.
- **itch.io:** after each release is published on GitHub, run
  `sh packaging/itch-publish.sh` (butler, logged in on this machine). It
  pushes the release's tarball, Windows zip and AppImage to
  `gsargent/night-carrier` channels `linux`, `windows` and `linux-appimage`.
  The page text lives in `packaging/itch/PAGE.md`, with the theme and its pictures.
- **Flatpak:** `packaging/flatpak/` (manifest and AppStream metadata) and
  `packaging/build-flatpak.sh` package the tarball's binary; release.yml's
  `flatpak` job builds it with Flathub's `org.flatpak.Builder` and checks it
  (`packaging/check-flatpak.sh`). CI only: it downloads the runtime. Update
  the `<release>` in the metainfo when releasing.
- **macOS:** `packaging/build-macos.sh` (on a Mac) makes
  `dist/nightcarrier-<ver>-universal-macos.zip`: a universal, ad-hoc-signed
  `NightCarrier.app` with `app/assets/nightcarrier.icns` (from
  `python3 -I tools/assets/make_icns.py`). release.yml's `macos` job tests
  and builds it; `macos-check` starts it on Apple Silicon and Intel
  (`packaging/check-macos.sh`). CI only. Settings live in
  `~/Library/Application Support/NightCarrier` (`paths::Platform::Mac`).
- **Windows:** `packaging/build-windows.sh` (Git Bash on Windows) makes
  `dist/nightcarrier-<ver>-x86_64-windows.zip`; `packaging/check-windows.ps1`
  starts it on a clean Windows. Both run only in CI (`release.yml`'s
  `windows` job; `ci.yml` also runs clippy and the tests on Windows). On
  Windows the app draws with wgpu (Direct3D 12) and `app/build.rs` embeds
  `app/assets/nightcarrier.ico`. File locations go through
  `nightcarrier_core::paths` (XDG on Linux, `%APPDATA%` on Windows): never
  read `HOME` or `XDG_*` directly; they also give portable mode (SET-19:
  a `portable` file beside the program puts both in its `data` folder).
  The `test-control` feature is Linux-only.
- **AUR:** `packaging/aur/` holds the `nightcarrier-bin` and `nightcarrier`
  PKGBUILDs. After each release, `sh packaging/aur/update.sh X.Y.Z` and
  push both to the AUR (`packaging/aur/README.md`). AUR commits use the
  noreply address too.
- `packaging/install.sh` / `uninstall.sh`: per-user install to `~/.local`.
  Test with `PREFIX` and `XDG_DATA_HOME` pointing at a scratch directory,
  never the user's real `~/.local`.
- `assets/icons/` and `assets/logo/` hold the user's official artwork:
  never edit, rename or regenerate those files. `python3 -I
  tools/assets/make_assets.py` makes the rest from them: `assets/favicons/`,
  `assets/banners/` and the window icon `app/assets/icon-256.png`. The
  packaging scripts install the app-menu icons from `assets/icons/*NxN.png`.
- The window's Wayland app id `nightcarrier` must match the `.desktop` file
  name and `StartupWMClass`.

## Layout

- `crates/core`: `Screen` (scrollback model), `Machine` trait, `KeyEvent`. No deps.
  `palette.rs` (KEY-04) finds a machine's characters and their keys by
  asking fresh copies of it; `app/palette.rs` is its window, cached per
  machine, character set and keymap.
- `crates/c64`: PETSCII interpreter, keymaps, export, chargen loading; one
  `Model` per Commodore machine (C64, VIC-20, Plus/4, PET 40 / 80 columns,
  C128 80 columns).
- `crates/transfer`: sans-IO XMODEM, YMODEM (`ymodem.rs`; `examples/ymodem_lrzsz.rs` checks it
  against lrzsz's `sb`/`rb`, which need `--ymodem` when named `lrzsz-*`), Punter, Multi-Punter
  (`multi.rs`), ZMODEM and Kermit (`kermit.rs`; `tools/kermit-test/run.sh`
  checks it against C-Kermit and G-Kermit through `examples/kermit_peer.rs`:
  run it after any change there, with both), plus the `Transfer` session
  (time injected); `examples/transfer_peer.rs` is the local test BBS;
  `examples/zmodem_lrzsz.rs` checks ZMODEM against lrzsz (`docs/zmodem.md`).
- `crates/qwk` (MAIL-01): QWK offline mail, no disk and no clock:
  `Packet::read` (its own small ZIP reader over flate2), `rep` writes the
  reply packet (`docs/qwk.md`). `tools/qwk-test/run.sh` checks both
  against a separate Python program: run it after any change there.
  `testing.rs` makes packets for tests, the fuzzer and the app.
- `crates/telnet`: sans-IO Telnet client codec. It's opt-in per entry; raw is
  the default because PETSCII uses `$FF`.
- `crates/ansi`: ANSI / PC and, as a flavour of the same interpreter,
  Amiga ANSI (`src/amiga.rs`: Latin-1, Topaz from a Kickstart ROM).
  ANSI / PC offers bigger screens per entry (`SIZES`, TERM-22) through
  `Machine::screen_sizes` / `set_screen_size`; `App::use_screen_size`
  picks the entry's on each call and the machine's own for art.
  `src/cterm.rs` is SyncTERM's CTerm extensions (TERM-23): each cell
  keeps its font bank in bits 16–23 of its code, the machine draws from
  one combined font (`Machine::font_generation` changes when it's
  rebuilt, and the app's texture key carries it), and
  `machines::font_source` hands it the other profiles' fonts in byte
  order.
- `crates/sound` (TERM-28): sounds as lists of steps and the mixer that
  turns them into samples; no device and no deps. `app/src/audio.rs` plays
  them on a thread that opens the device at the first sound: on Linux
  `audio/pulse.rs` speaks the PulseAudio protocol itself (PipeWire too).
  **Never link a sound library on Linux** (cpal there needs libasound, and
  the program wouldn't start without it); cpal is for Windows and macOS.
  `music.rs` reads ANSI music's notes (MACH-21); `crates/ansi` finds the
  tunes in the text, and holds back text that may be one after `CSI M`
  (`Machine::held`, `show_held`).
  `modem.rs` is a call's tones (CONN-14); `app/modem.rs` follows the call.
  Tests and test-control runs make no sound: `Audio::played` lists what
  would have played. `cargo test -p nightcarrier the_real_device --
  --ignored` tries the real device, silently.
- `crates/apple2`: Apple II, 40 and 80 columns (`docs/apple2-spec.md`): the
  IIe / IIc firmware's `COUT` codes, inverse and MouseText.
- `crates/vt52`: VT52, CP/M (ADM-3A / Kaypro), Atari ST and MSX profiles:
  one interpreter with flavours (`docs/vt52-spec.md`). VT52 and CP/M share
  the ANSI / PC font setting (`font_owner`); the ST reads a TOS ROM's font,
  the MSX its BIOS's.
- `crates/viewdata`: Viewdata / Videotex (teletext pages, mosaics, double
  height); the SAA5050 font is built in from Bedstead (CC0) via
  `tools/viewdata-font/extract_bedstead.py` (`docs/viewdata-spec.md`).
- `crates/minitel`: Minitel (`docs/minitel-spec.md`). `page.rs` keeps what
  was written and works zones (background, underline, conceal) out at every
  draw; `protocol.rs` answers the service's commands; the font reuses
  Viewdata's letters and mosaics. Its WebSocket calls carry no Telnet
  (`App::connect`), and `.vdt` files are told from Viewdata's by
  `looks_like`.
- `crates/coco`: Tandy Color Computer, 32×16 (`docs/coco-spec.md`); plain
  text and block graphics, checked against Color BASIC in MAME. The font
  puts the Apple II crate's Unscii letters in 8×12 cells.
- `crates/book`: `.ccgbbs`-compatible address book and config (serde);
  `lists.rs` reads `syncterm.lst`, `guide.rs` the Telnet BBS Guide's
  `full_*.txt` (machine guesses from each board's software, BOOK-16;
  `cargo run -p nightcarrier-book --example guide_machines -- DIR` shows
  them for a real download).
- `crates/fuzz`: stable-Rust fuzzer for everything that reads BBS data or
  user files (`docs/fuzzing.md`); a short run is part of `cargo test`.
- `app`: egui GUI. `machines.rs` is the profile registry; `control.rs` is
  the test-control socket (feature `test-control`), and `app/control.rs`
  answers its commands. `app.rs` holds the session and the frame loop; `app/terminal.rs` draws the
  screen and handles the keyboard and full screen;
  `app/transfer.rs` the file transfers, `app/open_with.rs` the offer to
  open one in an emulator (XFER-13; `open_with.rs` has the kinds of file
  and starts the program, only ever on a click), `app/files.rs` the file dialogs,
  `app/menus.rs` the menu and status bars, `app/book.rs` and
  `app/settings.rs` their windows, `app/failure.rs` the failed-call notice,
  `app/rescue.rs` the notice about a settings file with a mistake in it
  (`crates/book/src/rescue.rs` reads one),
  `app/unsaved.rs` the received files that couldn't be saved (XFER-15),
  `app/dial.rs` the dial queue (a pure state machine plus its window) and
  `app/notes.rs` the board-notes window, `app/preview_offer.rs` the offer of the last screen as a board's preview. `net.rs` runs raw TCP
  (CONN-16: the window never writes to a socket or waits for one. Bytes go
  out through `Connection::send` as counted `line::Piece`s, events come in
  through a bounded channel, both in 4 KB pieces, and `machines::feed`
  gives a machine nothing bigger: it drops old history only between
  pieces. A transfer that streams is polled only while the line has room),
  Telnet over TLS via `tls.rs` (CONN-12: rustls with *ring*, a
  certificate no authority vouches for is asked about like an SSH host
  key and kept in `Config::tls_certs`; `tls::test_board::front` puts a TLS
  front with the throwaway certificates in `app/testdata/tls` before any
  `FakeBoard`), WebSocket addresses via `websocket.rs` (CONN-13:
  tungstenite over our own TCP or TLS `tls::Line`, Telnet inside;
  `websocket::test_board::front`, chainable after a TLS front) and, via `ssh.rs` (russh with the `ring` backend, on a tokio runtime in
  the connection thread), SSH; `app/ssh_prompt.rs` asks about host keys, TLS certificates and
  logins. SSH tests run against an in-process russh server.
  `desktop.rs` follows the desktop's light or dark setting (TERM-24) and
  reduced motion (TERM-25): on Linux the portal's settings over zbus
  (`color-scheme`, `reduced-motion`, GNOME's `enable-animations`, KDE's
  `AnimationDurationFactor`), on the Mac `defaults read`, on Windows
  nothing (the app forbids `unsafe`); in a thread started only by
  `App::new` (tests set it by hand). Its test serves a fake portal on a
  private `dbus-daemon`. `App::motion_reduced` is the per-frame answer.
  `mail.rs` keeps offline mail on disk (MAIL-02: a folder per board in
  `mail` in the data folder, or beside a settings file that isn't the
  usual one, so tests and throwaway runs never touch real mail) and
  `app/mail.rs` is its window, a second viewport like Session Text;
  clicks there are collected as `Act`s and applied after drawing.
  Replies (MAIL-03) are saved to the board's `state.json` the moment
  they're kept; `App::rep_upload` names the board whose reply packet is
  being uploaded and what went into it (cleared by every other transfer
  start), and `finish_transfer` marks those sent only on a complete
  upload the board didn't skip. A `state.json` that can't be read is
  never written over (`read_state`). Two copies of the program may have
  one board's mail open (MAIL-05), so `Board::change` and `save` edit the
  file as it is now; never write back what was loaded earlier. A message
  being written is `draft` there (MAIL-06, `Mail::note_draft`).
  The settings follow the same rule (SET-23): `App::save_config` hands a
  copy to `saver.rs`, whose thread merges what changed since the last save
  into the file (`crates/book/src/shared.rs`) and flushes it. Tests wait
  for each save. A new setting that's a list needs a thought there: a list
  is taken whole unless it's in `SETS`.
  `calls` there says which addresses the board is called at (MAIL-04,
  `Line`, keyed by `board_key`), and `Library::waiting_for` decides whose
  replies a call offers.
  `App::rep_offer_window` offers them when a board asks for a ZMODEM
  upload.
  `app/session_text.rs` is View → Session Text (TERM-09): the scrollback
  as text, each history row exported once, in an immediate egui viewport
  (a real second window; kittest embeds it as an `egui::Window`), drawn
  with `ScrollArea::show_rows` because a text box of 100,000 rows took
  140 ms a frame.
  `app/speech.rs` is the screen reader (TERM-26): each frame after the
  terminal is drawn it gives AccessKit the Terminal node (label, the
  screen as its value and as text runs) and a polite live Status node
  whose label is what to say; it does nothing while AccessKit is off.
  Name every new input or combo with `theme::named` (the test
  `every_control_has_a_name` walks the windows and fails on a nameless
  one).
  `watch.rs` matches board output (auto-login prompts, notification
  words); `app/login.rs` runs auto-login and macros; `secrets.rs` keeps
  passwords in the desktop keyring (never write to the user's real keyring
  in tests); `notify.rs` sends desktop notifications (suppressed under
  `NIGHTCARRIER_CONTROL`). `update.rs` is the update checker's logic
  (cadence, versions, GitHub's and itch.io's answers, how this copy was
  installed; ureq with rustls) and `app/updates.rs` its windows and
  background check: it's the only HTTP. Tests and `NIGHTCARRIER_CONTROL`
  runs never ask the first-run question or check by themselves; the
  whole-app tests start it by hand against `update::tests::fake_release`.
  `NIGHTCARRIER_UPDATE_URL` / `NIGHTCARRIER_ITCH_URL` point a real run at
  a fake server for a look. `update/install.rs` is Download and Install
  (SET-16): it checks the minisign signature against
  `packaging/minisign.pub` (built in), unpacks beside the copy, and
  `main()` swaps the files in after `run_native` returns
  (`install::ON_QUIT`, never set in tests), with rollback; a Mac app is
  replaced whole (SET-17). A real-run
  check needs a build with a throwaway key in `minisign.pub` (never
  commit one). On Linux, vsync is off: NVIDIA's Wayland driver
  otherwise blocks every frame while the window is covered. When testing
  against public boards, go no further than their login: never guess
  passwords or sign up.

## Rules

- **Scope:** NightCarrier calls boards and makes the most of them. It
  doesn't run or serve one: no sysop tools, no hosting features, in code
  or in the feature list.
- **Never bundle copyrighted assets.** The C64 char ROM loads at runtime
  (VICE's copy); no other program's art, logos or default screenshots. Public
  domain (CC0) data such as Bedstead's or Unscii's glyphs may be built in
  (never `unscii-16-full`, which is GPL). Don't trace ROM glyphs.
- The built-in fonts (`unscii.rs` in `crates/c64`, `crates/atari`,
  `crates/apple2` and `crates/ansi`, and `st_font.rs` / `msx_font.rs` in
  `crates/vt52`) are
  generated: change `tools/unscii-fonts/extract_unscii.py`, not the tables.
- `.ccgbbs` output must stay byte-compatible with the format. NightCarrier-only
  fields (`machine`, `telnet`, `charset`) are written only when they differ
  from the default.
- **Public-repo hygiene:** the docs, code and commit messages never name the
  terminal program whose behaviour the C64 profile was originally modelled on
  (see `CLAUDE.local.md`), and its spec isn't published. Commits use the
  GitHub noreply address (set in this clone's git config), never a personal
  email.
- **GUI testing:** follow the `desktop-gui-testing` skill. The user often
  has their own NightCarrier running: stop test copies by saved PID, never
  `pkill nightcarrier`. Drive the app via
  `NIGHTCARRIER_CONTROL` + `tools/vice-test/ncctl.py`, never synthetic
  keystrokes. Use a throwaway `XDG_CONFIG_HOME`.
- **Real-C64 checks:** use the `c64-emulator-testing` skill;
  `docs/testing-with-vice.md` has the NightCarrier specifics.
- **Atari checks:** `tools/atari-test/e_oracle.py` compares the ATASCII
  interpreter with the real Atari screen editor in atari800
  (`docs/testing-with-atari800.md`). ROMs live in git-excluded
  `local/atari-roms`. Never run atari800 with an empty config: it downloads
  ROMs from the internet. Run all cases after any interpreter change.
- **Commodore variant checks:** `tools/commodore-test/kernal_oracle.py
  --model vic20|plus4|pet|pet80|c128` compares the PETSCII interpreter with
  the real KERNAL in `xvic` / `xplus4` / `xpet` / `x128`
  (`docs/commodore-variants.md`). Run all five models, with cargo on PATH,
  after interpreter or model changes.
- **ANSI checks:** `tools/ansi-test/tmux_oracle.py` compares the ANSI
  interpreter with tmux (VT100 rules) on a private tmux server (`-L`), never
  the user's. Run it after interpreter changes.
- **Fuzzing:** after changing an interpreter, protocol or file parser, run
  `cargo run --release -p nightcarrier-fuzz -- TARGET 300` for the targets it
  touches. Every crash it finds gets a unit test in the crate it was in.

## Workflow

- One branch and one PR per change. The user approves with "merge", then
  merge it **locally**, never with GitHub's merge (squash and rebase merges
  record the account's personal email as committer, and `--author-email`
  with the noreply address is refused). Squash the branch into one commit
  on it (`git reset --soft $(git merge-base HEAD origin/main)` and commit),
  push the branch, wait for green CI, then `git switch main && git merge
  --ff-only BRANCH && git push origin main`; GitHub marks the PR merged.
  Delete the branch (`git push origin --delete BRANCH`). Check with
  `git log --format='%ae %ce' -3` that only the noreply address appears. Stacked PRs merge in order. **Before**
  merging the lower PR, retarget the upper one to `main`
  (`gh pr edit N --base main`). Deleting the lower branch on merge otherwise
  auto-closes the upper PR, and it can't be reopened after a force-push.
  Then rebase the upper branch onto the new `main`.
- Commit messages end with the Co-Authored-By line from the system prompt.
  PR bodies end with the Claude Code line.
- At the end of each task, show the open items from `docs/FEATURES.md` (the
  README has no to-do list; it links there). User-facing how-to lives in
  `docs/manual.md`; notable changes go in `CHANGELOG.md`.
- `docs/FEATURES.md` is the feature list (the `feature-list` skill): add
  ideas the moment they come up, mark a row `Doing` when its branch starts
  and `Done (unreleased, #PR)` in the PR that ships it.
- `docs/HAND-TESTING.md` is the user's hand-testing list: whatever the
  automated tests, oracles and CI can't check (real boards needing an
  account, real hardware or ROMs, Windows, look and feel). The PR that
  ships a feature adds its items there, in the group whose setup they
  need, with the next free number (numbers are never reused); show the open items with the
  `docs/FEATURES.md` ones at the end of each task.
