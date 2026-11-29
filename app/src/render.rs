//! Drawing a `Screen` with a machine's bitmap font (or a text fallback).

use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, TextureHandle, Vec2, pos2, vec2,
};
use nightcarrier_core::{
    Attrs, BitmapFont, Cell, CursorColour, CursorShape, DEFAULT_BG, Machine, Row, Screen,
};

/// Glyphs per atlas row.
const ATLAS_COLS: usize = 32;

/// Build a white-on-transparent glyph atlas; drawing tints it per cell.
pub fn font_texture(ctx: &egui::Context, name: &str, font: &BitmapFont) -> TextureHandle {
    let (gw, gh) = (font.width as usize, font.height as usize);
    let count = font.glyph_count();
    let rows = count.div_ceil(ATLAS_COLS);
    let (w, h) = (ATLAS_COLS * gw, rows * gh);
    let mut rgba = vec![0u8; w * h * 4];
    for g in 0..count {
        let (ox, oy) = ((g % ATLAS_COLS) * gw, (g / ATLAS_COLS) * gh);
        for y in 0..gh {
            for x in 0..gw {
                if font.pixel(g as u16, x as u8, y as u8) {
                    let i = ((oy + y) * w + ox + x) * 4;
                    rgba[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
                }
            }
        }
    }
    let img = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
    ctx.load_texture(name, img, egui::TextureOptions::NEAREST)
}

pub struct Renderer<'a> {
    pub machine: &'a dyn Machine,
    pub texture: Option<&'a TextureHandle>,
    /// Cell size in points.
    pub cell: Vec2,
    /// Columns (for full-width separators).
    pub cols: usize,
    /// Blinking text is visible in this half of the blink cycle.
    pub blink_on: bool,
}

/// Cell size in machine pixels: the font's, or the machine's when no font
/// is loaded.
pub fn glyph_size(machine: &dyn Machine) -> (f32, f32) {
    match machine.font() {
        Some(f) => (f.width as f32, f.height as f32),
        None => {
            let (w, h) = machine.cell_size();
            (w as f32, h as f32)
        }
    }
}

impl Renderer<'_> {
    pub fn colour(&self, index: u8) -> Color32 {
        let p = self.machine.palette();
        let [r, g, b] = p.get(index as usize).copied().unwrap_or([0, 0, 0]);
        Color32::from_rgb(r, g, b)
    }

    fn glyph_uv(&self, glyph: u16) -> Option<Rect> {
        let tex = self.texture?;
        let font = self.machine.font()?;
        let [tw, th] = tex.size();
        let (gw, gh) = (
            font.width as f32 / tw as f32,
            font.height as f32 / th as f32,
        );
        let g = glyph as usize;
        let min = pos2((g % ATLAS_COLS) as f32 * gw, (g / ATLAS_COLS) as f32 * gh);
        Some(Rect::from_min_size(min, vec2(gw, gh)))
    }

    /// Draw one row with its top-left at `origin`.
    pub fn draw_row(&self, painter: &Painter, origin: Pos2, row: &Row, background: Color32) {
        if row.separator {
            self.draw_separator(painter, origin);
            return;
        }
        for (c, cell) in row.cells.iter().enumerate() {
            if cell.is_empty() {
                continue;
            }
            let rect = Rect::from_min_size(origin + vec2(c as f32 * self.cell.x, 0.0), self.cell);
            if cell.bg != DEFAULT_BG {
                painter.rect_filled(rect, 0.0, self.colour(cell.bg));
            }
            if cell.attrs.contains(Attrs::BLINK) && !self.blink_on {
                continue;
            }
            let fg = self.colour(cell.fg);
            match self
                .machine
                .glyph(cell)
                .and_then(|g| self.glyph_uv(g).map(|uv| (g, uv)))
            {
                Some((_, uv)) => {
                    painter.image(self.texture.unwrap().id(), rect, uv, fg);
                }
                None => {
                    let reverse = cell.attrs.contains(Attrs::REVERSE);
                    let (ink, paper) = if reverse {
                        (background, Some(fg))
                    } else {
                        (fg, None)
                    };
                    if let Some(p) = paper {
                        painter.rect_filled(rect, 0.0, p);
                    }
                    let ch = self.machine.fallback_char(cell);
                    if ch != ' ' {
                        painter.text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            ch,
                            self.fallback_font(),
                            ink,
                        );
                    }
                }
            }
        }
    }

    /// Draw a whole screen's viewport into `rect` (used for previews).
    pub fn draw_viewport(&self, painter: &Painter, rect: Rect, screen: &Screen) {
        let bg = self.colour(screen.background());
        painter.rect_filled(rect, 0.0, bg);
        for (i, r) in screen.viewport().enumerate() {
            if let Some(row) = screen.row(r) {
                self.draw_row(
                    painter,
                    rect.min + vec2(0.0, i as f32 * self.cell.y),
                    row,
                    bg,
                );
            }
        }
    }

    /// Monospace font for the no-bitmap fallback, sized to fit the cell
    /// (monospace glyphs are about 0.6 em wide).
    fn fallback_font(&self) -> FontId {
        FontId::monospace((self.cell.y * 0.95).min(self.cell.x * 1.6))
    }

    /// The clear-screen separator: a green line one
    /// screen pixel thick across the middle of the row, dotted one machine
    /// pixel on, one off.
    fn draw_separator(&self, painter: &Painter, origin: Pos2) {
        let ppp = painter.ctx().pixels_per_point();
        let thickness = 1.0 / ppp;
        let y = ((origin.y + self.cell.y / 2.0) * ppp).floor() / ppp;
        let dot = self.cell.x / 8.0;
        let width = self.cell.x * self.cols as f32;
        let green = Color32::from_rgb(0, 255, 0);
        let mut x = 0.0;
        while x < width {
            let r = Rect::from_min_size(pos2(origin.x + x, y), vec2(dot.min(width - x), thickness));
            painter.rect_filled(r, 0.0, green);
            x += dot * 2.0;
        }
    }

    /// Draw the cursor over `cell` (the cell it sits on, if any).
    pub fn draw_cursor(
        &self,
        painter: &Painter,
        cell_origin: Pos2,
        cell: Option<&Cell>,
        background: Color32,
    ) {
        let cursor = self.machine.cursor();
        let ink = match cursor.colour {
            CursorColour::Palette(i) => self.colour(i),
            CursorColour::Rgb([r, g, b]) => Color32::from_rgb(r, g, b),
        };
        let rect = Rect::from_min_size(cell_origin, self.cell);
        match cursor.shape {
            CursorShape::Hidden => {}
            CursorShape::Underline => {
                let h = (self.cell.y / 4.0).round().max(1.0);
                let bar = Rect::from_min_size(
                    cell_origin + vec2(0.0, self.cell.y - h),
                    vec2(self.cell.x, h),
                );
                painter.rect_filled(bar, 0.0, ink);
            }
            CursorShape::Block => {
                // The cell in inverse video: swap ink and paper.
                let Some(cell) = cell.filter(|c| !c.is_empty()) else {
                    painter.rect_filled(rect, 0.0, ink);
                    return;
                };
                let mut flipped = *cell;
                flipped
                    .attrs
                    .set(Attrs::REVERSE, !cell.attrs.contains(Attrs::REVERSE));
                painter.rect_filled(rect, 0.0, background);
                let glyph = self.machine.glyph(&flipped).and_then(|g| self.glyph_uv(g));
                match (glyph, self.texture) {
                    (Some(uv), Some(tex)) => {
                        painter.image(tex.id(), rect, uv, ink);
                    }
                    _ => {
                        // Fallback font: paper in the ink colour, text in
                        // the background colour (or the reverse).
                        let reversed = flipped.attrs.contains(Attrs::REVERSE);
                        let (fill, text) = if reversed {
                            (ink, background)
                        } else {
                            (background, ink)
                        };
                        painter.rect_filled(rect, 0.0, fill);
                        let ch = self.machine.fallback_char(cell);
                        painter.text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            ch,
                            self.fallback_font(),
                            text,
                        );
                    }
                }
            }
        }
    }
}
