# Hand testing

Things the automated tests, the oracles (VICE, atari800, tmux, lrzsz) and
CI can't check, so they need a person:

- real boards where you have an account
- how real boards for each machine look
- ROMs and files we don't have
- Windows, a Mac and other desktops
- how things look and feel

Most checks that used to be here are automated now (see **Done**).

The checks are grouped by what you need in front of you, so each setup is
done once, and numbered, so a reply can be as short as "1 pass, 2 pass,
3 fail: text cut off". Numbers stay with their check: a new one takes the
next free number, whatever its group, and numbers aren't used again.

Each feature's PR adds its items here, in the group whose setup they need,
ending with the feature's ID, PR and release. Tick an item when it's been
tried, with the date and what happened, and move it to **Done** in the
next change. Anything that turns out wrong becomes a bug in
`docs/FEATURES.md`.

## To test

### At this PC: look and feel

You need: NightCarrier and a board or two (no account needed).

- [ ] **1.** **Light** theme: the address book, Settings and the failure
      notice look right (teal main buttons, lilac selections). (SET-13,
      #29, v1.4.0)
- [ ] **2.** View → 5× and 8× on your biggest monitor. (TERM-10, #23,
      v1.0.3)
- [ ] **3.** Settings → Display → CRT look: try Scanlines (at 2× or more),
      Glow and Darker edges on a C64 and an ANSI board: they look good and
      the text stays readable. (TERM-18, #25, v1.0.3)
- [ ] **4.** Covered window (NVIDIA + Wayland): start a large download and
      cover NightCarrier with another window: the download keeps going.
      (TERM-20, #18, v1.0.3)
- [ ] **27.** Transfer → Open Download Folder, and **Open** beside the
      download and log folders in Settings: your file manager opens on
      that folder (also on Windows and the Mac when you're there). Tests
      can't open a real file manager. (SET-18, #37, v1.4.0)

- [ ] **30.** An ANSI board (Synchronet, Mystic) with **Screen size**
      132 × 37, then 80 × 50, logged in: the board's menus use the whole
      screen, and it's comfortable to read at the scale you'd pick.
      Vertrauen's login screen already reports `TERM: 132x37` (checked
      2026-12-13); the menus behind the login need your account.
      (TERM-22, #45, v1.4.0)
- [ ] **31.** A Synchronet board that switches fonts (one with
      PETSCII, Atari or Topaz screens for ANSI callers): the switched
      text looks right in its font and lines up with the PC text around
      it. The tests check each byte draws the right glyph; how a whole
      screen of it reads needs your eye. (TERM-23, #46, v1.4.0)
- [ ] **32.** Settings → Display → Theme **System**, then switch your
      desktop between a light and a dark theme: NightCarrier follows
      within a moment. Tested against a fake desktop portal; your real
      desktop's switch is the part only you can do. Try it on Windows and
      the Mac too when you're there (their own system setting). (TERM-24,
      #47, v1.4.0)
- [ ] **33.** Turn your desktop's animations off (or its reduced-motion
      setting on) while NightCarrier shows a board with flashing text:
      the text stops flashing and the bell shows **🔔 Bell** in the
      status bar. Turn them back on and it flashes again. Tested against
      a fake desktop portal; your desktop's own switch, and whether the
      steady look is comfortable, need you. On the Mac, try
      Accessibility → Display → Reduce motion (that check has never run
      on a real Mac). (TERM-25, #48, v1.4.0)
- [ ] **34.** With Orca on (Super+Alt+S in GNOME, or `orca` from a
      terminal), call a board: Orca reads its greeting, then only the
      new lines as you go through its menus; Alt+L reads the whole
      screen; tabbing through the address book and Settings names each
      field. Try NVDA on Windows and VoiceOver on the Mac when you're
      there. The tests listen to what NightCarrier hands a screen reader
      (over real AT-SPI here); how it sounds, and whether it's pleasant
      to use, needs you and a real screen reader. (TERM-26, #49,
      v1.4.0)
- [ ] **35.** On a board you can type into, open **View → Character
      Palette** (Alt+G) and click a few graphics characters, then type
      one with the key the palette names: both show the same on the
      board. Do it on a C64 and an ANSI board. The tests check each key
      and byte against the machines' own keyboards; whether the window
      is easy to find your way around needs you. (KEY-04, #50,
      v1.4.0)
- [ ] **36.** Call a board, then **View → Session Text** (Alt+E): a
      second window opens beside NightCarrier's with the whole session
      as text, and follows the board as you move around. Drag across
      a few lines and press Ctrl+C, then paste into a text editor; try
      **Save as text…**. Then try it with Orca reading the window. The
      tests check the text, copying and saving, and the window on a test
      desktop; where your desktop puts the second window, and selecting
      with the mouse, need you. Try it on Windows and the Mac too when
      you're there. (TERM-09, #51, v1.4.0)

### At this PC: calling real boards for each machine

You need: NightCarrier and the boards named (no account needed to look
around).

- [ ] **5.** A real Apple II board (GBBS Pro, Warp Six or ProLine) in 40
      and 80 columns: menus, inverse text and MouseText look right, and
      lines aren't double-spaced. (MACH-11, #12, v1.0.3)
- [ ] **6.** A CP/M board (CP/M Den, Kaypro-BBS, RC-Box, Z80, Imzadi Box)
      with **CP/M (ADM-3A / Kaypro)**, and with **VT52** if it offers VT52:
      menus and the message reader draw in the right places, and the arrow
      keys work in its editor. (MACH-12, MACH-14, #20, v1.0.3)
- [ ] **7.** An Atari ST board's VT52 mode with the **VT52** profile.
      (MACH-12, #20, v1.0.3)
- [ ] **8.** An Atari ST board (DarkForce! BBS, The Cellar, Guardian of
      Forever, Hawaii BBS's "Atari ST Graphic" mode) with **Atari ST**:
      menus, colours and reverse bars look right. (MACH-13, #21, v1.0.3)
- [ ] **9.** An MSX board (Sotano MSX BBS) with **MSX (40 columns)** or
      **(80 columns)**, whichever it uses: boxes, accents and colours look
      right, and the arrow keys work. (MACH-15, #22, v1.0.3)

- [ ] **28.** Telnet over TLS on a board you know offers it (Synchronet
      boards can, on port 992; none of the public boards tried on
      2026-12-13 did): the certificate question comes up the first time
      and not the second, and the board's screens and a download work as
      over plain Telnet. Tests use an in-process TLS board. (CONN-12,
      #43, v1.4.0)

- [ ] **29.** A board's WebSocket port (the one its "telnet in your
      browser" page uses; Synchronet boards often have `wss://` on 11235):
      the board's screens and a download work as over Telnet. Tests use
      in-process WebSocket and TLS fronts. (CONN-13, #44, v1.4.0)

- [ ] **48.** Call **MiniPAVI** with the **Minitel** machine (a new address
      book has it; otherwise `go.minipavi.fr`, port 516, raw), press F1
      for the list of services and use two or three: pages look right,
      Suite, Retour, Sommaire and Correction do what the page says, and
      your typing appears once. By hand because Claude goes no further
      than a board's greeting; the tests cover the codes and the keys, and
      the greetings of four services were looked at. (MACH-24, #80, v1.7)

- [ ] **49.** Call **COCONet** with the **Tandy Color Computer** machine (a
      new address book has it; otherwise `coconet.ddns.net`, port 6809,
      Telnet), choose screen size 5, log in or join, and read a few
      menus and messages: lines fit the 32 columns, Backspace rubs out, and
      you can tell which lower case you prefer. By hand because Claude goes
      no further than a board's login; the screen up to there was looked
      at, and the characters and keys match a CoCo's ROMs. (MACH-18, #81, v1.7)

### At this PC: boards where you have an account

You need: your logins for an SSH board and a C64 board with Multi-Punter.

- [ ] **10.** Log in over SSH to a board where you have an account
      (Synchronet or Mystic): the board's screen looks the same as over
      Telnet. (The host-key question, retries, Cancel, reconnecting, a
      10-minute idle and a ZMODEM download are tested against a local SSH
      board.) (CONN-06, #11, v1.0.3)
- [ ] **11.** On a C64 board that offers Multi-Punter downloads (C*Base,
      Image BBS, Color 64 and CCGMS-based boards), tag two or three files
      and start a batch download: NightCarrier starts by itself, and every
      file lands in Downloads with the right name and type. (XFER-10, #17,
      v1.0.3)
- [ ] **12.** Upload two files with **Multi-Punter Send…** to a board that
      accepts Multi-Punter uploads. (XFER-10, #17, v1.0.3)
- [ ] **45.** On a board that offers Kermit (many CP/M and Unix boards),
      download a file, choosing binary if it asks: NightCarrier starts by
      itself and the file opens. Then upload one with **Transfer → Kermit
      Send…**. By hand because the tests use C-Kermit and G-Kermit on this
      PC, not a board's own older Kermit. (XFER-14, #69, v1.6.0)

- [ ] **46.** On a board where you have an account and that offers QWK
      mail (Synchronet, Mystic or WWIV; choose ZIP), download a packet,
      click **Read Mail in …** in the status bar and read a few messages:
      names, subjects, dates and text match what the board shows on line.
      By hand because the tests read packets made on this PC, not by a
      board's own mail door, and that needs an account. The mail window's
      **In the address book** shows the entry you called, and the row looks
      right. (MAIL-02, #73, v1.6.0; MAIL-04, #82)

- [ ] **47.** On the same board, reply to a message and write a new one
      in Offline Mail, then call the board, start its reply-packet (REP)
      upload and click **Send … replies to …**: the board takes the
      packet, and both messages appear on line in the right conference,
      to the right person, with your name. Try a subject of more than 25
      characters if the board is Synchronet. By hand because only a real
      mail door shows whether it accepts the packet; the tests check the
      file against the published layout and upload it to lrzsz. (MAIL-03, #74,
      v1.6.0)

### At this PC: ROMs and files of your own

You need: the ROM or file named, if you have it.

- [ ] **13.** Apple II ROMs (e.g. a MAME set): choose the video ROM in
      Settings, or let it be found, and check letters, inverse and
      MouseText against a real IIe screen. Only made-up ROMs have been
      tested. (MACH-11, #12, v1.0.3)
- [ ] **14.** An MSX BIOS ROM: choose it in Settings: the text switches to
      the MSX's own 6-pixel font. (MACH-15, #22, v1.0.3)
- [ ] **15.** Import a `.ccgbbs` file made by another C64 terminal
      program. (BOOK-10, #14, v1.0.3)

### At this PC: the backup drive

You need: the Work backup drive mounted (it holds CCGMS 2017). Then ask
Claude to run the check.

- [ ] **16.** Claude repeats Multi-Punter in both directions against CCGMS
      2017 in VICE; until then Multi-Punter is only tested against
      NightCarrier's own test board. (XFER-10, #17, v1.0.3)

### At this PC: sound

You need: your speakers or headphones.

- [ ] **38.** Settings > Sound > **Test**: the beep is pleasant and the
      volume you'd want; move the slider and try again. Then call a board
      that rings the bell. Only your ears can judge the sound; that it
      reaches the sound system, and one beep per burst, are tested.
      (TERM-28, #59, v1.5.0)
- [ ] **41.** ANSI music: call a PC board that plays a tune (often the
      logon screen, or a door such as LORD) and listen: the tune is
      recognisable, at a comfortable speed and volume, and **♪ Stop
      music** ends it. The notes' pitch and timing are measured in the
      tests; whether it sounds right needs ears. (MACH-21, #60,
      v1.5.0)
- [ ] **42.** Settings > Sound > **Sound like a modem**, then call a
      board, and one that's down: the dialling, handshake and busy signal
      sound right to someone who remembers them, and aren't too loud.
      (CONN-14, #61, v1.5.0)

### At this PC: the Flatpak

You need: the `.flatpak` from the next release.

- [ ] **17.** Install it and choose a ROM in Settings: the file chooser
      (the desktop's portal) gives NightCarrier the file, and it still
      works after a restart. Settings > Sound > **Test** beeps (TERM-28,
      #59). (Installing, the app-menu entry and icon,
      calling a board and a download into Downloads are tested with the
      v1.0.3 bundle.) (SET-10, #26, v1.0.3)

### On a Windows PC

You need: a Windows PC and the Windows zip from the next release.

- [ ] **18.** Unzip it and use it for a session: connect, type, copy and
      paste, Settings, choosing a ROM, a download. CI only checks that it
      starts. (SET-09, v1.0.2)
- [ ] **39.** Settings > Sound > **Test** beeps (volume up). It reaches
      the sound system in Wine; real Windows sound devices need you.
      (TERM-28, #59, v1.5.0)
- [ ] **43.** With VICE unpacked anywhere: Settings > Transfers > C64
      programs and disks > **Choose…** its `x64sc.exe`, download a `.prg`
      or `.d64`, and click **Open … in VICE** in the status bar: VICE
      starts with it. No emulator runs on CI's Windows. (XFER-13, #68,
      v1.6.0)
- [ ] **20.** SSH: log in to a board, reconnect, a ZMODEM download.
      (CONN-06, #11, v1.0.3)
- [ ] **22.** Drag to upload: start an Xmodem upload on a board, drop a
      file on the window, pick Xmodem: it uploads. On a ZMODEM board
      waiting for an upload, the dropped file goes without asking.
      (XFER-12, #16, v1.0.3)
- [ ] **23.** Auto-login with the Credential Manager: set a password for
      an entry, connect and log in; rename the user and delete the entry,
      checking the Credential Manager each time. Also try the CRT look
      (check 3) here. (CONN-08, #18, v1.0.3)
- [ ] **25.** Download and Install, once there's a signed release after
      the first one: unzip the older Windows zip into a folder of your own,
      Help > Check for Updates… > Download and Install, then Restart Now.
      The new version starts (Help > About), and after one more start no
      `.nightcarrier-update-old` folder is left beside it. Needs Windows:
      only Windows holds on to a running program's file. (SET-16, #35,
      v1.4.0)
- [ ] **37.** Unpack the Windows zip onto a USB stick, make an empty
      file named `portable` beside `nightcarrier.exe`, start it, add a
      board with a saved password and change a setting: the stick's
      `data` folder holds them, Help → About names it, and
      `%APPDATA%\NightCarrier` gains nothing. On a second PC, the board
      and setting are there and the password is asked for again. Tested
      on Linux with a copied build, and on Windows 11 from a folder on its
      disk (settings only, 2026-12-29); a real stick, a saved password and
      a second PC need you. (SET-19, #52, v1.4.0)

### On a Mac

You need: a Mac (Apple Silicon if you can) and the macOS zip from the next
release.

- [ ] **24.** Open the app (Open Anyway in Privacy & Security), call a
      board, try Option+C / Option+V and a download. All the tests pass on
      macOS 14 (Intel), Option+A/C/V included, but nobody has used the
      app's window on a Mac yet, nor tried Apple Silicon. (SET-12, #27,
      v1.0.3)
- [ ] **26.** Download and Install, once there's a signed release after
      the first one: with the older app in Applications (renamed, if you
      like), Help > Check for Updates… > Download and Install, then
      Restart Now. The new version starts without asking Open Anyway again
      (Help > About), still under its name. Needs a Mac's Gatekeeper.
      (SET-17, #36, v1.4.0)
- [ ] **40.** Settings > Sound > **Test** beeps (volume up). CI's Macs
      have no speakers. (TERM-28, #59, v1.5.0)
- [ ] **44.** The same as 43 with VICE's `x64sc.app`: the file chooser
      lets you pick an application, and it starts with the file. Needs a
      Mac's own file chooser. (XFER-13, #68, v1.6.0)

## Done

### Tried on Windows 11, 2026-12-29 (#77)

On a new Windows 11 with nothing installed. NightCarrier didn't start
there (SET-22); these used the fixed build.

- [x] **19.** **F11**: the bars hide, typing still goes to the board, F11
      brings them back; then the same with **Alt+Enter** (Windows only).
      Try F11 on an X11 desktop too if you have one. Both pass in Wine,
      whose window handling isn't Windows' own. (TERM-21, #30, v1.4.0;
      TERM-27, #58, v1.5.0)
      ✓ 2026-12-29: both keys fill the screen and come back to the old
      window. Typing to a board in full screen is tested on Linux.
- [x] **21.** Window size: resize the window, quit, start again: it opens
      at the new size. Maximise, quit, start again: it opens maximised.
      (TERM-13, #16, v1.0.3)
      ✓ 2026-12-29: the size came back; maximised didn't (TERM-29, fixed
      in the same PR, then checked again).

### Automated on 2026-12-13 (TEST-10)

These were hand checks; tests now do them. The whole-app tests are in
`app/src/app/gui_tests/` and run in CI on every PR; the rest are scripts
in `tools/`.

- [x] Dial queue: follows along, skips a busy board, stops on the one that
      answers and notifies when in the background
      (`dial_queue_skips_busy_boards_and_stops_on_the_answer`); Alt+H stops
      it while calling and while waiting (`alt_h_stops_the_dial_queue`); a
      late "busy" counts as an answer (`a_late_busy_message_counts_as_an_answer`).
- [x] Keep trying redials; the failure notice for a missing host and a
      closed port, Try again and Address Book… (`keep_trying_redials_until_the_board_answers`,
      `failed_calls_explain_and_offer_the_way_on`).
- [x] My notes survive a restart (`board_notes_survive_a_restart`); F11 on a
      C64 and an ANSI board (`f11_hides_the_bars_and_keeps_typing`).
- [x] Alt+D and Alt+H stay out of the board; Ctrl+Minus and Plus don't zoom;
      Help → Manual opens the manual; Mac Option+A/C/V don't type their
      symbols (`gui_tests::keys`).
- [x] Large and Larger text clip nothing in the menus, address book,
      entry editor or Settings; an 800 × 600 window still fits (found and
      fixed BOOK-15); Reset appearance keeps everything else (`gui_tests::look`).
- [x] SSH: the host key is asked once, a wrong password can be retried,
      Cancel and not trusting the key hang up quietly (found and fixed
      CONN-10), a board that logs in itself, five reconnects, a 10-minute
      idle, and a ZMODEM download from lrzsz over SSH (`gui_tests::ssh`).
- [x] Apple II keys send the Apple codes; Copy as Apple II text, then paste
      (`apple2_keys_send_apple_codes`, `apple2_copy_then_paste_to_the_board`).
- [x] Check boards and last-called times (`check_boards_and_last_called`).
- [x] The Telnet BBS Guide's December 2026 list imports (1,169 boards) and
      four of its boards answered (`public_bbs_list_imports_and_calls`, on
      demand). Every board came in as ANSI: the list has no screen modes
      (IDEA-59).
- [x] Export menu, suggested file types, and a whole-book round trip with
      screenshots, colours and SSH users (`address_book_files_round_trip`).
- [x] The cursor blinks on every machine and stops when turned off; the
      bell flashes and asks for attention until turned off; Find walks back
      and Esc closes it (found and fixed EDIT-12); a session log replays
      (`gui_tests::features`).
- [x] Auto-login with the keyring, the password moving on a rename and
      going on delete, in a private keyring (`tools/keyring-test/run.sh`).
- [x] Alt+1 types macro one; notifications for a finished download and a
      watched word (captured, not the desktop's pop-up).
- [x] YMODEM and YMODEM-G downloads and a YMODEM upload of two files,
      against lrzsz (`gui_tests::transfers`).
- [x] The Atari ST font from your TOS 1.00, 1.02 and EmuTOS ROMs
      (`atari_st_font_from_a_tos_rom`).
- [x] Save screen as PNG matches the screen pixel for pixel, C64 and ANSI
      at 1×, 2× and 3× (`tools/png-test/run.sh`); modem speed paces text
      but not downloads (`modem_speed_paces_text_but_not_downloads`).
- [x] Art files open on the right machine with their SAUCE details
      (`art_files_open_on_the_right_machine`); Open with NightCarrier from
      the file manager (`tools/desktop-test/run.sh`, found and fixed
      EDIT-13).
- [x] The Flatpak installs with its app-menu entry and icon, calls a board
      and downloads into Downloads (`tools/flatpak-test/run.sh`).
- [x] All the tests on macOS 14 (Intel), where they found SET-14 (Settings
      too wide with a deep download folder), now fixed.
