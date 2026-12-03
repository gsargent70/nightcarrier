# Hand testing

Things the automated tests, oracles and CI can't check, so they need a
person: real boards that need an account, real hardware or ROMs we don't
have, other operating systems, and how things look and feel.

Each feature's PR adds its items here. Tick an item when it's been tried,
with the date and what happened, and move it to **Done** in the next
change. Anything that turns out wrong becomes a bug in `docs/FEATURES.md`.

## To test

### CONN-09, BOOK-14, TERM-21: dial queue, notes, full screen (#30)

Checked through the test socket against local boards that refuse, say
"all nodes busy" and hang up, or answer; notes saved and reloaded; full
screen on Hyprland. These still need a look by hand:

- [ ] **Dial queue…** with two or three real boards: the status bar
      follows along, a busy board is skipped, and it stops on the one
      that answers. Leave NightCarrier in the background: a notification
      says which board answered.
- [ ] **Alt+H** stops the queue while it's calling and while it waits
      between rounds.
- [ ] **Keep trying** on the failed-call notice redials that board.
- [ ] A board whose "busy" message comes more than 10 seconds after
      answering (or one that answers slowly over SSH): does the queue
      stop on it as expected?
- [ ] **My notes**: type some in the editor, then open **Board notes…**
      during a call and add a line; quit and restart, and they're still
      there.
- [ ] **F11** on a C64 board and an ANSI board: the bars hide, typing
      still goes to the board, F11 brings them back. Try it on Windows
      and X11 too.

### SET-13: release review (#29)

The changes were checked by unit tests and with screenshots of the welcome
screen, address book and Settings on a large window. These still need a
look by hand:

- [ ] Call a board that doesn't exist (e.g. `nightcarrier nosuchhost.invalid:23`)
  and one on a closed port (`nightcarrier 127.0.0.1:9`): the notice reads
  well, **Try again** calls again, **Address Book…** opens the book.
- [ ] Alt+D opens the address book and Alt+H hangs up, on a C64 board and an
  ANSI board (check neither key reaches the board).
- [ ] Ctrl+Minus and Ctrl+Plus on a board: the window doesn't zoom.
- [ ] **Light** theme: the address book, Settings and the failure notice
  look right (teal main buttons, lilac selections).
- [ ] **Text size** Large and Larger: nothing clipped in the menus, the
  address book, Settings or the entry editor.
- [ ] A small window (e.g. 800 × 600): Settings scrolls with a visible
  bar; the address book still fits.
- [ ] **Reset appearance** puts the look back and leaves the download
  folder, macros and address book alone.
- [ ] **Help → Manual** opens the manual in the browser.

### CONN-06: SSH (#11, v1.0.3)

- [ ] Connect over SSH to a board where you have an account (Synchronet or
      Mystic). The **New SSH host key** window appears; **Trust and
      connect** logs in and the board's screen looks the same as over
      Telnet.
- [ ] Connect again: no host-key question this time.
- [ ] A wrong password shows "That user name or password was refused" and
      lets you try again; **Cancel** hangs up cleanly.
- [ ] A board that asks for the login itself (after an SSH user of its
      own, e.g. `bbs` or `guest`) works.
- [ ] Hang up and reconnect a few times; leave a session idle for 10
      minutes and check it's still alive.
- [ ] A ZMODEM download over SSH.
- [ ] The same on Windows.

### MACH-11: Apple II (#12, v1.0.3)

- [ ] Call a real Apple II board (GBBS Pro, Warp Six or ProLine) in 40 and
      80 columns: menus, inverse text and MouseText look right, and lines
      aren't double-spaced.
- [ ] The arrow keys, Backspace, Delete and Ctrl+letter keys do what the
      board expects (message editor, menus).
- [ ] If you have Apple II ROMs (e.g. a MAME set): choose the video ROM in
      Settings, or let it be found, and check letters, inverse and
      MouseText against a real IIe screen. Only made-up ROMs have been
      tested.
- [ ] Copy as Apple II text, then paste it to the board.

### BOOK-12: board status (#9, v1.0.3)

- [ ] **Check boards** on your real address book: the boards that are up
      show as answering, and the last-called times update after a call.

### BOOK-13: import public BBS lists (#10, v1.0.3)

- [ ] Download the current Telnet BBS Guide zip and import its
      `syncterm.lst`: the machine guesses look sensible and a few of the
      imported boards connect.

### BOOK-10 / BOOK-11: address-book files (#14, v1.0.3)

- [ ] Open **Export** in the address book: the menu shows **This entry…**,
      **All *machine* entries…** and **The whole address book…**, and the
      save dialog suggests `.ccgbbs` for a C64 entry and `.ncbook` for the
      rest.
- [ ] Export the whole address book, import it into NightCarrier on
      another computer (or on Windows), and check the screenshots,
      colours and SSH users came across.
- [ ] Import a `.ccgbbs` file made by another C64 terminal program.

### Everyday polish: TERM-11 to 13, EDIT-08, EDIT-09, XFER-12 (#16, v1.0.3)

- [ ] **Cursor blink:** the cursor blinks on every machine, stays on while
      a board is drawing or you're typing, and stops blinking when
      **Blinking** is unticked in Settings.
- [ ] **Bell:** on a board that rings the bell (many ANSI boards do at the
      login or for a sysop page), the screen flashes once; with
      NightCarrier in the background, the taskbar or dock shows an alert.
      **Off** in Settings stops both.
- [ ] **Window size (on Windows):** resize the window, quit, start again:
      it opens at the new size. Maximise, quit, start again: it opens
      maximised.
- [ ] **Find:** Alt+F, type a word from earlier in a long session: Enter
      walks back through the matches and the view scrolls to each; Esc
      closes the bar and typing goes back to the board.
- [ ] **Drag to upload (on Windows):** start an Xmodem upload on a board,
      drop a file on the window, pick Xmodem: it uploads. On a ZMODEM board
      waiting for an upload, the dropped file goes without asking.
- [ ] **Session logs:** turn on logging, call a board, hang up: the status
      bar names the log. Load it with Buffer → Load… and Replay: the
      session plays back.

### XFER-10: Multi-Punter (#17, v1.0.3)

- [ ] On a C64 board that offers Multi-Punter downloads (C*Base, Image BBS,
      Color 64 and CCGMS-based boards), tag two or three files and start a
      batch download: NightCarrier starts by itself, and every file lands
      in the Downloads folder with the right name and type.
- [ ] Upload two files with **Multi-Punter Send…** to a board that accepts
      Multi-Punter uploads.
- [ ] With the backup drive mounted (CCGMS 2017 for the VICE tests),
      Claude can repeat both directions against CCGMS in VICE; until then
      Multi-Punter is only tested against NightCarrier's own test board.

### CONN-05, CONN-08, TERM-20: auto-login, keyring, macros, notifications (#18, v1.0.3)

- [ ] **Auto-login with the keyring:** edit an entry for a board where you
      have an account, open **Auto-login**, click **Name and password**,
      fill in User and Password, tick **Keep it in the desktop keyring**,
      Save. The keyring may ask to be unlocked. Connect: you're logged in.
      (Not tested by Claude, so as not to write into your real keyring.)
- [ ] Change the entry's user name and Save: auto-login still works (the
      password moved). Delete the entry: the password is gone from the
      keyring (check in Passwords and Keys / Seahorse).
- [ ] **Auto-login on Windows:** the same, with the Credential Manager.
- [ ] **Macros:** set one in Settings → Macros, press Alt+1 on a board.
- [ ] **Notifications:** with NightCarrier in the background, finish a
      download and have a board send one of your words (a chat or page):
      a desktop notification appears for each.
- [ ] **Covered window (NVIDIA + Wayland):** start a large download, cover
      NightCarrier with another window: the download keeps going.

### XFER-11: YMODEM (#19, v1.0.3)

- [ ] On a PC board with YMODEM (Synchronet, Mystic), tag two files and
      download them with **Ymodem Receive**, then with **Ymodem-G
      Receive** over Telnet: both files land in Downloads, byte for byte.
- [ ] Upload two files with **Ymodem Send…**.

### MACH-12, MACH-14: VT52 and CP/M (#20, v1.0.3)

- [ ] Call a CP/M board (CP/M Den, Kaypro-BBS, RC-Box, Z80, Imzadi Box)
      with **CP/M (ADM-3A / Kaypro)**, and with **VT52** if it offers VT52:
      menus and the message reader draw in the right places, and the
      arrow keys work in its editor.
- [ ] An Atari ST board's VT52 mode with the **VT52** profile (until the
      Atari ST profile exists).

### MACH-13: Atari ST (#21, v1.0.3)

- [ ] Call an Atari ST board (DarkForce! BBS, The Cellar, Guardian of
      Forever, Hawaii BBS's "Atari ST Graphic" mode) with **Atari ST**:
      menus, colours and reverse bars look right.
- [ ] If you have a TOS ROM (or Hatari's EmuTOS `tos.img`), choose it in
      Settings: the text switches to the ST's own font.

### MACH-15: MSX (#22, v1.0.3)

- [ ] Call an MSX board (Sotano MSX BBS) with **MSX (40 columns)** or
      **(80 columns)**, whichever it uses: boxes, accents and colours look
      right, and the arrow keys work.
- [ ] If you have an MSX BIOS ROM, choose it in Settings: the text
      switches to the MSX's own 6-pixel font.

### EDIT-10, TERM-10, TERM-17: PNG, scales, modem speed (#23, v1.0.3)

- [ ] **Edit → Save screen as PNG…** on a colourful board (C64 and ANSI
      art): the picture matches the screen.
- [ ] View → 5× and 8× on a big monitor.
- [ ] Settings → Modem speed 2400 on an ANSI art board: the art draws in
      like it used to; a download still runs at full speed.

### EDIT-11: art viewer (#24, v1.0.3)

- [ ] Open a few art packs' files (16colo.rs `.ans` with SAUCE, a C64
      `.seq`, a Viewdata `.vdt`) with **Terminal → Open art file…**: each
      shows on the right machine, and the Art window has the SAUCE details.
- [ ] After reinstalling, right-click an `.ans` file in the file manager
      → **Open with NightCarrier**: it opens the art.

### TERM-18: CRT look (#25, v1.0.3)

- [ ] Settings → Display → CRT look: try Scanlines (at 2× or more), Glow
      and Darker edges on a C64 and an ANSI board; they look good and the
      text stays readable. Check on Windows too.

### SET-10: Flatpak (#26, v1.0.3)

- [ ] From the next release (or the `flatpak` artifact of the release
      workflow), `flatpak install --user nightcarrier-*.flatpak`, start it
      from the app menu: it shows its icon, connects to a board, downloads
      into Downloads, and a ROM chosen in Settings works.

### SET-12: macOS (#27, v1.0.3)

- [ ] If you have a Mac (or can borrow one): download the macOS zip from the
      next release, open the app (Open Anyway in Privacy & Security), call
      a board, try Option+C / Option+V and a download. Nobody has used it
      by hand yet.

### SET-09: Windows (v1.0.2)

- [ ] Unzip the release on a real Windows PC and use it for a session:
      connect, type, copy and paste, Settings, choosing a ROM, a download.
      CI only checks that it starts.

## Done

Nothing yet.
