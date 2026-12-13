use crate::font;

use super::canvas::Canvas;
use super::shape::{GLYPH_BASE, Shape};
use super::theme::{FRAME, TEXT_SIZES, animations, frame_now, snap_to_grid, text_grid};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextSizes {
    pub k: f32,
    pub b: f32,
}

impl TextSizes {
    pub const SAME: Self = Self { k: 1.0, b: 0.0 };
    pub const UI: Self = Self { k: 0.75, b: 4.5 };

    pub fn shown(self, size: f32) -> f32 {
        if size > 0.0 {
            self.k * size + self.b
        } else {
            size
        }
    }

    pub fn asked(self, shown: f32) -> f32 {
        if shown > 0.0 {
            ((shown - self.b) / self.k).max(0.0)
        } else {
            shown
        }
    }
}

pub fn shown_text_size(size: f32) -> f32 {
    TEXT_SIZES.with(std::cell::Cell::get).shown(size)
}

pub(super) fn asked_text_size(shown: f32) -> f32 {
    TEXT_SIZES.with(std::cell::Cell::get).asked(shown)
}

pub(super) fn text_units(s: &str, script: font::Script) -> usize {
    s.chars()
        .map(|ch| font::columns(font::index_for(ch, script)) + 1)
        .sum()
}

pub(super) fn font_script() -> font::Script {
    if crate::lang::current().code() == "zh-CN" {
        font::Script::SimplifiedChinese
    } else {
        font::Script::Default
    }
}

pub(super) fn font_px(size: f32) -> f32 {
    let size = shown_text_size(size);
    let (grid, bias) = FRAME.with(|f| (f.grid.get(), f.bias.get()));
    if grid > 0.0 {
        let least = if crate::mobile::active() { 2.0 } else { 1.0 };
        (size / 7.0 * grid * bias - 0.05).ceil().max(least) / grid
    } else {
        size / 7.0
    }
}

const CARET_W: f32 = 1.0;
const CARET_BLINK_MS: f32 = 500.0;
const CARET_BLINK_STOP_MS: f32 = 15_000.0;
const CARET_TRAIL_MS: (f32, f32) = (100.0, 400.0);
const CARET_TRAIL_ALPHA: f32 = 0.6;
const CARET_GONE_MS: f32 = 200.0;

struct CaretTrail {
    x: f32,
    top: f32,
    edges: [f32; 2],
    moved: std::time::Instant,
    drawn: std::time::Instant,
}

impl CaretTrail {
    fn new(x: f32, top: f32, now: std::time::Instant) -> CaretTrail {
        CaretTrail {
            x,
            top,
            edges: [x, x + CARET_W],
            moved: now,
            drawn: now,
        }
    }
}

#[derive(Default)]
struct Caret(Option<CaretTrail>);

impl Caret {
    fn step(
        &mut self,
        x: f32,
        top: f32,
        now: std::time::Instant,
    ) -> ([f32; 2], std::time::Instant) {
        let ms = |a: std::time::Instant, b: std::time::Instant| {
            a.saturating_duration_since(b).as_secs_f32() * 1000.0
        };
        let fresh = self
            .0
            .as_ref()
            .is_none_or(|t| (t.top - top).abs() > 0.5 || ms(now, t.drawn) > CARET_GONE_MS);
        if fresh {
            self.0 = Some(CaretTrail::new(x, top, now));
        }
        let t = self.0.as_mut().expect("just set");
        if (t.x - x).abs() > 0.01 {
            t.x = x;
            t.moved = now;
        }
        let dt = ms(now, t.drawn).min(100.0);
        t.drawn = now;
        let right = x > (t.edges[0] + t.edges[1]) / 2.0 - CARET_W / 2.0;
        let targets = [x, x + CARET_W];
        for (k, edge) in t.edges.iter_mut().enumerate() {
            let leading = (k == 1) == right;
            let ms = if leading {
                CARET_TRAIL_MS.0
            } else {
                CARET_TRAIL_MS.1
            };
            let step = 1.0 - (-dt * std::f32::consts::LN_10 * 2.0 / ms).exp();
            *edge += (targets[k] - *edge) * step;
            if (targets[k] - *edge).abs() < 0.05 {
                *edge = targets[k];
            }
        }
        (t.edges, t.moved)
    }
}

thread_local! {
    static CARET: std::cell::RefCell<Caret> = std::cell::RefCell::new(Caret::default());
}

impl<H> Canvas<H> {
    pub fn caret(&mut self, x: f32, y: f32, size: f32, color: [f32; 4]) {
        let (top, h) = (y - 1.0, Self::text_height(size) + 2.0);
        if !animations() {
            self.rect(x, top, CARET_W, h, color);
            return;
        }
        let now = frame_now();
        let (edges, moved) = CARET.with(|c| c.borrow_mut().step(x, top, now));
        let [left, right] = edges;
        if right - left > CARET_W + 0.5 {
            let [r, g, b, a] = color;
            let fade = [r, g, b, 0.0];
            let near = [r, g, b, a * CARET_TRAIL_ALPHA];
            let (from, to) = if x > (left + right) / 2.0 - CARET_W / 2.0 {
                (fade, near)
            } else {
                (near, fade)
            };
            self.shade_across([left, top], [right - left, h], 0.0, from, to);
        }
        let rest = now.saturating_duration_since(moved).as_secs_f32() * 1000.0;
        let on = rest >= CARET_BLINK_STOP_MS || rest % (2.0 * CARET_BLINK_MS) < CARET_BLINK_MS;
        if on {
            self.rect(x, top, CARET_W, h, color);
        }
    }

    /// Draws text with the built-in fonts; `size` is the glyph height. Returns the advance width.
    /// On a text grid (`set_text_grid`) the glyphs may come out bigger: they stay centred on the
    /// line `size` would have taken.
    pub fn text(&mut self, x: f32, y: f32, size: f32, color: [f32; 4], s: &str) -> f32 {
        use crate::system_font as custom;
        if !custom::active() {
            return self.pixel_text(x, y, size, color, s);
        }
        let first = self.shapes.len();
        let texts = self.texts.len();
        let mut cx = x;
        let shown = shown_text_size(size);
        let y = y + (size - shown) / 2.0;
        let scale = custom::scale(shown);
        for ch in s.chars() {
            if let Some(glyph) = custom::glyph_at(ch, shown) {
                let m = glyph.metrics;
                let raster_scale = scale * glyph.design_scale;
                let gx = custom::snap(cx + m.xmin as f32 * raster_scale);
                let gy = custom::snap(
                    y + custom::cap() * scale - (m.ymin as f32 + m.height as f32) * raster_scale,
                );
                if m.width > 0 && m.height > 0 {
                    if self.audit {
                        for row in 0..m.height {
                            for col in 0..m.width {
                                let alpha = glyph.pixels[row * m.width + col];
                                if alpha > 0 {
                                    let mut ink = color;
                                    ink[3] *= alpha as f32 / 255.0;
                                    self.rect(
                                        gx + col as f32 * raster_scale,
                                        gy + row as f32 * raster_scale,
                                        raster_scale,
                                        raster_scale,
                                        ink,
                                    );
                                }
                            }
                        }
                    } else {
                        let half = [
                            m.width as f32 * raster_scale / 2.0,
                            m.height as f32 * raster_scale / 2.0,
                        ];
                        self.shapes.push(Shape {
                            center: [gx + half[0], gy + half[1]],
                            half,
                            fill: color,
                            border: color,
                            params: [
                                m.width as f32,
                                m.height as f32,
                                0.0,
                                custom::BASE + glyph.slot as f32,
                            ],
                            angle: 0.0,
                        });
                    }
                }
                cx += Self::custom_advance(size, ch);
            } else {
                self.pixel_text(cx, y, size, color, &ch.to_string());
                cx += Self::custom_advance(size, ch);
            }
        }
        if self.audit {
            self.texts.truncate(texts);
            self.texts.push((first..self.shapes.len(), s.to_string()));
        }
        cx - x
    }

    fn pixel_text(&mut self, x: f32, y: f32, size: f32, color: [f32; 4], s: &str) -> f32 {
        let px = font_px(size);
        let script = font_script();
        let x = snap_to_grid(x);
        let y = snap_to_grid(y + (size - px * 7.0) / 2.0);
        let mut cx = x;
        let first = self.shapes.len();
        if !self.audit {
            for ch in s.chars() {
                let i = font::index_for(ch, script);
                let cols = font::columns(i) as f32;
                if i != 0 {
                    let half = [px * cols / 2.0, px * 3.5];
                    self.shapes.push(Shape {
                        center: [cx + half[0], y + half[1]],
                        half,
                        fill: color,
                        border: color,
                        params: [0.0, 0.0, 0.0, GLYPH_BASE + i as f32],
                        angle: 0.0,
                    });
                }
                cx += px * (cols + 1.0);
            }
            return cx - x;
        }
        for ch in s.chars() {
            let i = font::index_for(ch, script);
            if let Some(bitmap) = font::chinese_pixels(i) {
                self.audit_chinese_glyph(bitmap, cx, y, px * 7.0, color);
                cx += px * 8.0;
                continue;
            }
            let cols = font::by_index(i);
            for (c, bits) in cols.iter().enumerate() {
                let mut row = 0;
                while row < 7 {
                    if bits & (1 << row) != 0 {
                        // Merge vertical runs into one rect to keep instance counts low.
                        let start = row;
                        while row < 7 && bits & (1 << row) != 0 {
                            row += 1;
                        }
                        let len = (row - start) as f32;
                        self.shapes.push(Shape {
                            center: [
                                cx + (c as f32 + 0.5) * px,
                                y + (start as f32 + len / 2.0) * px,
                            ],
                            half: [px * 0.5, px * len * 0.5],
                            fill: color,
                            border: color,
                            params: [0.0; 4],
                            angle: 0.0,
                        });
                    } else {
                        row += 1;
                    }
                }
            }
            cx += px * (cols.len() + 1) as f32;
        }
        if self.audit {
            self.texts.push((first..self.shapes.len(), s.to_string()));
        }
        cx - x
    }

    fn audit_chinese_glyph(&mut self, bitmap: &[u8], x: f32, y: f32, size: f32, color: [f32; 4]) {
        let px = size / font::CHINESE_SIDE as f32;
        let (rows, _) = bitmap.as_chunks::<{ font::CHINESE_SIDE }>();
        for (row, samples) in rows.iter().enumerate() {
            let mut col = 0;
            while col < samples.len() {
                let start = col;
                let alpha = samples[col];
                col += 1;
                while col < samples.len() && samples[col] == alpha {
                    col += 1;
                }
                if alpha != 0 {
                    let mut ink = color;
                    ink[3] *= f32::from(alpha) / 255.0;
                    self.rect(
                        x + start as f32 * px,
                        y + row as f32 * px,
                        (col - start) as f32 * px,
                        px,
                        ink,
                    );
                }
            }
        }
    }

    pub fn text_width(size: f32, s: &str) -> f32 {
        if crate::system_font::active() {
            return s.chars().map(|ch| Self::custom_advance(size, ch)).sum();
        }
        text_units(s, font_script()) as f32 * font_px(size)
    }

    fn custom_advance(size: f32, ch: char) -> f32 {
        crate::system_font::advance(ch).map_or_else(
            || (font::columns(font::index_for(ch, font_script())) + 1) as f32 * font_px(size),
            |advance| advance * crate::system_font::scale(shown_text_size(size)),
        )
    }

    /// The advance of one Latin character of text `size` tall (Japanese takes 4/3 of it).
    pub fn char_width(size: f32) -> f32 {
        if crate::system_font::active() {
            return Self::custom_advance(size, 'M');
        }
        font_px(size) * 6.0
    }

    /// The longest start of `s` (in bytes) that is at most `max_w` wide at `size`.
    pub fn fitting_prefix(size: f32, max_w: f32, s: &str) -> usize {
        if crate::system_font::active() {
            let mut width = 0.0;
            for (at, ch) in s.char_indices() {
                width += Self::custom_advance(size, ch);
                if width > max_w + 1e-3 {
                    return at;
                }
            }
            return s.len();
        }
        let room = (max_w / font_px(size) + 1e-3).floor() as usize;
        let mut w = 0;
        let script = font_script();
        for (at, ch) in s.char_indices() {
            w += font::columns(font::index_for(ch, script)) + 1;
            if w > room {
                return at;
            }
        }
        s.len()
    }

    pub(crate) fn wrap_words(size: f32, width: f32, text: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut line = String::new();
        for mut word in text.split_whitespace() {
            let next = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if Self::text_width(size, &next) <= width {
                line = next;
                continue;
            }
            if !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            while let Some(first) = word.chars().next() {
                let end = Self::fitting_prefix(size, width, word).max(first.len_utf8());
                if end == word.len() {
                    break;
                }
                out.push(word[..end].to_string());
                word = &word[end..];
            }
            line.push_str(word);
        }
        if !line.is_empty() {
            out.push(line);
        }
        out
    }

    /// The `y` to draw text of `size` at for its ink to start at `top`: text that comes out
    /// taller than asked (`TextSizes`, a text grid) is centred on the line `size` takes, so it
    /// starts higher than `y` by half of what it grew.
    pub fn text_y_at(top: f32, size: f32) -> f32 {
        top - (size - Self::text_height(size)) / 2.0
    }

    /// The `y` to draw text of `size` at for it to be centred on `mid`: `text` centres what
    /// comes out on the line `size` takes, so that line's middle goes there.
    pub fn text_y_mid(mid: f32, size: f32) -> f32 {
        mid - size / 2.0
    }

    /// How tall text `size` comes out (`size`, or more on a text grid).
    pub fn text_height(size: f32) -> f32 {
        if crate::system_font::active() {
            shown_text_size(size)
        } else {
            font_px(size) * 7.0
        }
    }

    /// The size to draw text at so it comes out at most `max_h` tall: `size`, or on a text grid
    /// (where it may grow) the biggest whole-pixel size that fits. For secondary lines that
    /// would crowd the line above when everything grows.
    pub fn fit_height(size: f32, max_h: f32) -> f32 {
        if Self::text_height(size) <= max_h {
            return size;
        }
        let grid = text_grid();
        let shown = if grid > 0.0 {
            (max_h / 7.0 * grid).floor().max(1.0) / grid * 7.0
        } else {
            max_h
        };
        asked_text_size(shown)
    }

    pub fn text_centered(&mut self, cx: f32, y: f32, size: f32, color: [f32; 4], s: &str) {
        let w = Self::text_width(size, s);
        self.text(cx - w / 2.0, y, size, color, s);
    }

    pub fn text_right(&mut self, right: f32, y: f32, size: f32, color: [f32; 4], s: &str) {
        let w = Self::text_width(size, s);
        self.text(right - w, y, size, color, s);
    }

    pub fn fit(size: f32, max_w: f32, s: &str) -> String {
        if Self::text_width(size, s) <= max_w {
            return s.to_string();
        }
        let dots = Self::text_width(size, "...");
        if max_w < dots + Self::char_width(size) {
            return String::new();
        }
        format!(
            "{}...",
            s[..Self::fitting_prefix(size, max_w - dots, s)].trim_end()
        )
    }

    pub fn fit_end(size: f32, max_w: f32, s: &str) -> String {
        if Self::text_width(size, s) <= max_w {
            return s.to_string();
        }
        let dots = Self::text_width(size, "...");
        if max_w < dots + Self::char_width(size) {
            return String::new();
        }
        let room = max_w - dots;
        let start = s
            .char_indices()
            .map(|(at, _)| at)
            .find(|&at| Self::text_width(size, &s[at..]) <= room)
            .unwrap_or(s.len());
        format!("...{}", &s[start..])
    }

    pub fn fit_hints(size: f32, max_w: f32, s: &str) -> String {
        if crate::mobile::active() {
            return String::new();
        }
        if Self::text_width(size, s) <= max_w {
            return s.to_string();
        }
        let gap = s
            .find("  ")
            .map(|i| s[i..].len() - s[i..].trim_start().len())
            .unwrap_or(2);
        let mut out = String::new();
        for item in s.split("  ").map(str::trim).filter(|i| !i.is_empty()) {
            let next = if out.is_empty() {
                item.to_string()
            } else {
                format!("{out}{}{item}", " ".repeat(gap))
            };
            if Self::text_width(size, &next) > max_w {
                break;
            }
            out = next;
        }
        out
    }

    pub fn fit_size(size: f32, min: f32, max_w: f32, s: &str) -> f32 {
        let w = Self::text_width(size, s);
        if w <= max_w {
            return size;
        }
        let grid = text_grid();
        if grid > 0.0 && !crate::system_font::active() {
            let per_px = max_w / text_units(s, font_script()).max(1) as f32;
            return asked_text_size((per_px * grid).floor().max(1.0) / grid * 7.0).max(min);
        }
        (size * max_w / w).max(min)
    }
}
