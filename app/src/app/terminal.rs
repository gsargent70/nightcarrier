//! The terminal view and the keyboard: drawing the screen (scrollback,
//! selection, the cursor and the CRT look), keys sent to the board and the
//! app's own shortcuts, and full screen.

use super::*;

impl App {
    pub(super) fn handle_keys(&mut self, ctx: &egui::Context) {
        let (events, mods) = ctx.input(|i| (i.events.clone(), i.modifiers));
        // egui reports no key events for modifiers alone; synthesise the
        // SHIFT+C= chord when Shift and Ctrl become held together.
        let both = |m: egui::Modifiers| m.shift && m.ctrl;
        if both(mods) && !both(self.prev_mods) {
            let ev = KeyEvent::down(
                Key::ShiftLeft,
                Mods {
                    shift: true,
                    ctrl: true,
                    alt: false,
                },
            );
            self.machine.key(&ev, &mut self.screen);
        }
        // On a Mac, Cmd is the app's own key, never the board's; it may be
        // let go in the same frame as the letter.
        let cmd = mods.mac_cmd || self.prev_mods.mac_cmd;
        self.prev_mods = mods;

        for ev in events {
            if cmd {
                match &ev {
                    egui::Event::Paste(text) => {
                        self.paste_requested = None;
                        self.start_paste(text);
                        continue;
                    }
                    egui::Event::Copy => {
                        self.selection_action(ctx, SelAction::CopyText);
                        continue;
                    }
                    egui::Event::Cut => continue,
                    egui::Event::Key { modifiers, .. } if modifiers.mac_cmd => continue,
                    _ => {}
                }
            }
            // egui turns Ctrl+V/C/X into clipboard events and drops the key
            // press. Ctrl is the C= key, so give those back to the machine
            // (unless the paste is the one we asked for).
            let clipboard_key = match &ev {
                egui::Event::Paste(text) => {
                    if self.paste_requested.take().is_some() {
                        self.start_paste(text);
                        continue;
                    }
                    Some(b'V')
                }
                egui::Event::Copy => Some(b'C'),
                egui::Event::Cut => Some(b'X'),
                _ => None,
            };
            if let Some(letter) = clipboard_key {
                if self.transfer.is_none() && self.paste.is_none() && !mods.alt {
                    let kev = KeyEvent::down(
                        Key::Letter(letter),
                        Mods {
                            shift: mods.shift,
                            ctrl: true,
                            alt: false,
                        },
                    );
                    if let Some(bytes) = self.machine.key(&kev, &mut self.screen) {
                        self.send(&bytes);
                    }
                }
                continue;
            }
            if let egui::Event::Text(text) = &ev {
                if self.transfer.is_some() || self.paste.is_some() || mods.alt {
                    continue;
                }
                for ch in text.chars() {
                    if let Some(bytes) = self.machine.text_input(ch, &mut self.screen) {
                        self.send(&bytes);
                    }
                }
                continue;
            }
            if let egui::Event::Key {
                key,
                physical_key,
                pressed,
                repeat,
                modifiers,
            } = ev
            {
                if modifiers.alt {
                    if pressed && !repeat {
                        self.shortcut(ctx, key);
                    }
                    continue;
                }
                if self.transfer.is_some() {
                    // The line belongs to the transfer; Esc (RUN/STOP) cancels.
                    if pressed && key == egui::Key::Escape {
                        self.cancel_transfer();
                    }
                    continue;
                }
                if self.paste.is_some() {
                    // Typing would interleave with the paste; Esc stops it.
                    if pressed && key == egui::Key::Escape {
                        self.stop_paste();
                    }
                    continue;
                }
                let kev = KeyEvent {
                    key: keys::map(physical_key.unwrap_or(key)),
                    logical: keys::map(key),
                    pressed,
                    repeat,
                    mods: Mods {
                        shift: modifiers.shift,
                        ctrl: modifiers.ctrl,
                        alt: false,
                    },
                };
                if let Some(bytes) = self.machine.key(&kev, &mut self.screen) {
                    self.send(&bytes);
                }
            }
        }
    }

    /// Alt+key application shortcuts.
    pub(super) fn shortcut(&mut self, ctx: &egui::Context, key: egui::Key) {
        match key {
            egui::Key::R => self.start_receive(Kind::XmodemReceive),
            egui::Key::S => self.choose_send_file(ctx, Kind::XmodemSend),
            egui::Key::K => self.choose_send_file(ctx, Kind::Xmodem1kSend),
            egui::Key::P => self.start_receive(Kind::PunterReceive),
            egui::Key::U => self.choose_send_file(ctx, Kind::PunterSend),
            egui::Key::M => self.start_receive(Kind::MultiPunterReceive),
            egui::Key::B => self.start_receive(Kind::YmodemReceive),
            egui::Key::T => self.choose_send_file(ctx, Kind::YmodemSend),
            egui::Key::N => self.choose_send_file(ctx, Kind::MultiPunterSend),
            egui::Key::Z => self.start_receive(Kind::ZmodemReceive),
            egui::Key::Y => self.choose_send_file(ctx, Kind::ZmodemSend),
            egui::Key::X => self.cancel_transfer(),
            egui::Key::W => self.choose_save_received(ctx),
            egui::Key::C => self.selection_action(ctx, SelAction::CopyText),
            egui::Key::A => self.selection_action(ctx, SelAction::SelectScreen),
            egui::Key::V => self.request_paste(ctx),
            egui::Key::F => self.open_find(),
            // The dialing-directory and hang-up keys of DOS terminals.
            egui::Key::D => {
                self.windows.failure = None;
                self.windows.show_book = true;
            }
            egui::Key::H => self.hang_up(),
            egui::Key::L => self.read_screen_aloud(),
            egui::Key::G => self.toggle_palette(),
            egui::Key::E => self.toggle_session_text(),
            egui::Key::O => self.toggle_mail(),
            k => {
                if let Some(n) = login::macro_for_key(k) {
                    self.run_macro(n);
                }
            }
        }
    }

    /// Was a full screen key pressed: F11 (no machine uses it), or
    /// Alt+Enter on Windows (TERM-27)? Takes the key's events, so neither
    /// the board nor a focused button sees it; a held key counts once.
    pub(super) fn fullscreen_key(&self, ctx: &egui::Context) -> bool {
        let mut toggles = false;
        ctx.input_mut(|i| {
            i.events.retain(|e| {
                let egui::Event::Key {
                    key,
                    pressed: true,
                    repeat,
                    modifiers,
                    ..
                } = e
                else {
                    return true;
                };
                let ours = match key {
                    egui::Key::F11 => modifiers.is_none(),
                    egui::Key::Enter => {
                        self.alt_enter && modifiers.matches_exact(egui::Modifiers::ALT)
                    }
                    _ => false,
                };
                toggles |= ours && !repeat;
                !ours
            });
        });
        toggles
    }

    /// Full screen on or off. The menu and status bars hide while
    /// it's on.
    pub(super) fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        let full = is_fullscreen(ctx);
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!full));
        self.fullscreen_hint = (!full).then(|| Instant::now() + FULLSCREEN_HINT);
    }

    /// A reminder of how to leave full screen, for a moment after entering.
    pub(super) fn fullscreen_hint(&mut self, ctx: &egui::Context) {
        let Some(until) = self.fullscreen_hint else {
            return;
        };
        let now = Instant::now();
        // The window manager takes a moment to report full screen.
        let shown_for = FULLSCREEN_HINT.saturating_sub(until.saturating_duration_since(now));
        let left = !is_fullscreen(ctx) && shown_for > Duration::from_secs(1);
        if now >= until || left {
            self.fullscreen_hint = None;
            return;
        }
        egui::Area::new(egui::Id::new("fullscreen-hint"))
            .anchor(egui::Align2::CENTER_TOP, vec2(0.0, 16.0))
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.label("Full screen: F11 leaves it. Alt+D opens the address book.");
                });
            });
        ctx.request_repaint_after(until - now);
    }

    /// Does any cell in the viewport blink?
    pub(super) fn screen_has_blink(&self) -> bool {
        self.screen.viewport().any(|r| {
            self.screen.row(r).is_some_and(|row| {
                row.cells
                    .iter()
                    .any(|c| c.attrs.contains(nightcarrier_core::Attrs::BLINK))
            })
        })
    }

    pub(super) fn terminal(&mut self, ctx: &egui::Context, texture: Option<&TextureHandle>) {
        let scale = self.config.scale_for(&self.machine_id) as f32;
        let (gw, gh) = render::glyph_size(self.machine.as_ref());
        let cell = vec2(gw * scale, gh * scale);
        // Blink at about 1.5 Hz while anything on screen blinks; with
        // reduced motion (TERM-25), flashing text stays on.
        let still = self.motion_reduced;
        let blink_on = still || ctx.input(|i| ((i.time * 3.0) as u64).is_multiple_of(2));
        if !still && self.screen_has_blink() {
            ctx.request_repaint_after(Duration::from_millis(150));
        }
        // The cursor blinks from the last typing or output, starting on.
        let cursor_on = still || !self.config.cursor_blink || {
            let since = self.cursor_activity.elapsed();
            let phase = since.as_millis() / CURSOR_BLINK.as_millis();
            let left = CURSOR_BLINK.as_millis() - since.as_millis() % CURSOR_BLINK.as_millis();
            ctx.request_repaint_after(Duration::from_millis(left as u64));
            phase.is_multiple_of(2)
        };
        let flash = self.bell_flash_until.is_some_and(|t| Instant::now() < t);
        let scroll_to = self.scroll_to_row.take();
        let drop_note = self.drag_hover.then(|| match &self.session {
            Some(s) if self.is_connected() => format!("Drop the file to upload it to {}", s.name),
            _ => "Connect to a board to upload a file".to_string(),
        });
        let renderer = Renderer {
            machine: self.machine.as_ref(),
            texture,
            cell,
            cols: self.screen.cols(),
            blink_on,
            glow: self.config.crt_glow,
        };
        let crt = (self.config.crt_scanlines, self.config.crt_vignette);
        let pixel = scale;
        let bg = renderer.colour(self.screen.background());
        let screen = &self.screen;
        let selection = &mut self.selection;
        let dialog_free = self.dialog.is_none();
        let native = self.machine.native_format();
        let mut action = None;
        let mut cursor_drawn = false;
        let mut origin = None;
        let top_row = self.screen.viewport().start;
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(bg))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let total = screen.total_rows();
                let cols = screen.cols();
                // Both ways: 80 columns can be wider than the window.
                let mut area = egui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .stick_to_bottom(true);
                if let Some(row) = scroll_to {
                    // Put the row a third of the way down the view.
                    let y = row as f32 * cell.y - ui.available_height() / 3.0;
                    area = area.vertical_scroll_offset(y.max(0.0));
                }
                // A screen narrower than the window sits in the middle.
                let mut pad = 0.0;
                area.show_rows(ui, cell.y, total, |ui, range| {
                    let size = vec2(cell.x * cols as f32, cell.y * range.len() as f32);
                    pad = ((ui.available_width() - size.x) / 2.0).floor().max(0.0);
                    let (rect, resp) = ui
                        .horizontal(|ui| {
                            ui.add_space(pad);
                            ui.allocate_exact_size(size, Sense::click_and_drag())
                        })
                        .inner;
                    // Where the screen's top row is, for the screen reader.
                    origin =
                        Some(rect.min + vec2(0.0, (top_row as f32 - range.start as f32) * cell.y));
                    let painter = ui.painter_at(rect);
                    let to_point = |p: egui::Pos2| {
                        Point::from_pixels(
                            p.x - rect.min.x,
                            p.y - rect.min.y,
                            range.start,
                            cell.x,
                            cell.y,
                            cols,
                        )
                    };
                    // Mouse: drag selects, double-click selects a word,
                    // a plain click clears.
                    if resp.drag_started_by(egui::PointerButton::Primary)
                        && let Some(origin) = ui.input(|i| i.pointer.press_origin())
                    {
                        let p = to_point(origin);
                        *selection = Some(Selection::new(p, p));
                    } else if resp.dragged_by(egui::PointerButton::Primary)
                        && let (Some(sel), Some(pos)) =
                            (selection.as_mut(), resp.interact_pointer_pos())
                    {
                        sel.head = to_point(pos);
                    }
                    if resp.double_clicked()
                        && let Some(pos) = resp.interact_pointer_pos()
                    {
                        let p = to_point(pos);
                        let col = ((pos.x - rect.min.x) / cell.x).floor().max(0.0) as usize;
                        *selection = Selection::word_at(screen, p.row, col, |c| {
                            machines::is_blank(renderer.machine, c)
                        });
                    } else if resp.clicked() {
                        *selection = None;
                    }
                    let (crow, ccol) = screen.cursor();
                    let highlight = Color32::from_rgba_unmultiplied(0xBB, 0x99, 0xFF, 110);
                    for (i, r) in range.clone().enumerate() {
                        let origin = rect.min + vec2(0.0, i as f32 * cell.y);
                        if let Some(row) = screen.row(r) {
                            renderer.draw_row(&painter, origin, row, bg);
                        }
                        if r == crow && cursor_on {
                            cursor_drawn = true;
                            let under = screen.row(r).and_then(|row| row.cells.get(ccol));
                            renderer.draw_cursor(
                                &painter,
                                origin + vec2(ccol as f32 * cell.x, 0.0),
                                under,
                                bg,
                            );
                        }
                        if let Some((a, b)) = selection.and_then(|s| s.span(r, cols)) {
                            let sel_rect = egui::Rect::from_min_size(
                                origin + vec2(a as f32 * cell.x, 0.0),
                                vec2((b - a) as f32 * cell.x, cell.y),
                            );
                            painter.rect_filled(sel_rect, 0.0, highlight);
                        }
                    }
                    let has = selection.is_some_and(|s| !s.is_empty());
                    resp.context_menu(|ui| {
                        if let Some(a) = select::menu_items(ui, has, dialog_free, native) {
                            action = Some(a);
                        }
                    });
                });
                let whole = ui.max_rect();
                // The CRT effects cover the machine's screen, not the window.
                let tube = egui::Rect::from_min_size(
                    whole.min + vec2(pad, 0.0),
                    vec2(
                        cell.x * screen.cols() as f32,
                        cell.y * screen.height() as f32,
                    ),
                )
                .intersect(whole);
                if crt.0 {
                    render::draw_scanlines(ui.painter(), tube, pixel);
                }
                if crt.1 {
                    render::draw_vignette(ui.painter(), tube);
                }
                if flash {
                    ui.painter()
                        .rect_filled(whole, 0.0, Color32::from_white_alpha(70));
                }
                if let Some(note) = &drop_note {
                    ui.painter()
                        .rect_filled(whole, 0.0, Color32::from_black_alpha(170));
                    ui.painter().text(
                        whole.center(),
                        egui::Align2::CENTER_CENTER,
                        note,
                        egui::FontId::proportional(20.0),
                        Color32::WHITE,
                    );
                }
            });
        if let Some(o) = origin {
            self.terminal_origin = o;
        }
        self.terminal_cell = cell;
        #[cfg(test)]
        {
            self.cursor_drawn = cursor_drawn;
            self.blink_shown = blink_on;
        }
        #[cfg(not(test))]
        let _ = cursor_drawn;
        if let Some(a) = action {
            self.selection_action(ctx, a);
        }
    }
}
