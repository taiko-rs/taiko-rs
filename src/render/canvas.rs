use super::atlas::{
    CARD_ASPECT, CARD_BASE, Font, Glyph, PICTURE_BASE, PerSprite, SkinLayout, path_picture_key,
};
use super::pass::intersect;
use super::shape::{
    GROUND_SHADE, SHADE_ACROSS, SHADE_EASED, SPRITE_BASE, Shape, Space, Sprite, VIRTUAL_HEIGHT,
    flip_x, rotate_shapes,
};
use super::text::TextSizes;
use super::theme::{
    ART_GRID, ART_ORIGIN, CLEAR, FRAME, TEXT_SIZES, rgba, snap_art_position, text_grid, themed,
};

#[derive(Clone, Copy, Debug)]
pub struct HitBox<H> {
    pub rect: [f32; 4],
    pub hit: H,
    pub(crate) shape: usize,
}

impl<H> HitBox<H> {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        let [rx, ry, rw, rh] = self.rect;
        x >= rx && x <= rx + rw && y >= ry && y <= ry + rh
    }
}

pub struct Canvas<H> {
    pub shapes: Vec<Shape>,
    pub(crate) input_editor: Option<(crate::text_input::Field, crate::text_input::TextInput)>,
    pub(crate) input_regions: Vec<crate::text_input::Region>,
    pub disc: Option<[f32; 4]>,
    pub glitch: Option<[f32; 2]>,
    pub width: f32,
    pub height: f32,
    pub left: f32,
    pub hits: Vec<HitBox<H>>,
    pub mouse: (f32, f32),
    pub dt_ms: f32,
    pub clips: Vec<(std::ops::Range<usize>, [f32; 4])>,
    pub sprites: PerSprite<Option<[f32; 2]>>,
    pub skin_layout: SkinLayout,
    pub audit: bool,
    pub texts: Vec<(std::ops::Range<usize>, String)>,
    pub boxes: Vec<usize>,
    pub opaque: Option<usize>,
    pub blur: Option<(std::ops::Range<usize>, f32)>,
    pub avatar_slots: std::sync::Arc<std::collections::HashMap<String, u32>>,
    pub avatars_wanted: Vec<String>,
    pub picture_slots: std::sync::Arc<std::collections::HashMap<String, (u32, f32)>>,
    pub pictures_wanted: Vec<String>,
    pub pictures_preload: Vec<String>,
    pub picture_paths: Vec<(String, std::path::PathBuf)>,
    pub picture_times: Vec<(String, f64)>,
    pub card_slots: std::sync::Arc<std::collections::HashMap<String, u32>>,
    pub card_colours: std::sync::Arc<std::collections::HashMap<String, [f32; 3]>>,
    pub cards_wanted: Vec<(String, std::path::PathBuf, bool)>,
    pub card_index: std::collections::HashMap<String, usize>,
}

// By hand: a derive would ask `H: Default` of the hit type.
impl<H> Default for Canvas<H> {
    fn default() -> Self {
        Canvas {
            shapes: Default::default(),
            input_editor: None,
            input_regions: Vec::new(),
            disc: Default::default(),
            glitch: Default::default(),
            width: Default::default(),
            height: VIRTUAL_HEIGHT,
            left: 0.0,
            hits: Default::default(),
            mouse: Default::default(),
            dt_ms: Default::default(),
            clips: Default::default(),
            sprites: Default::default(),
            skin_layout: Default::default(),
            audit: Default::default(),
            texts: Default::default(),
            boxes: Default::default(),
            opaque: Default::default(),
            blur: None,
            avatar_slots: Default::default(),
            avatars_wanted: Default::default(),
            picture_slots: Default::default(),
            pictures_wanted: Default::default(),
            pictures_preload: Default::default(),
            picture_paths: Default::default(),
            picture_times: Default::default(),
            card_slots: Default::default(),
            card_colours: Default::default(),
            cards_wanted: Default::default(),
            card_index: Default::default(),
        }
    }
}

fn label_of(label: &str, phone: bool) -> &str {
    if phone {
        label.split("  (").next().unwrap_or(label)
    } else {
        label
    }
}

impl<H> Canvas<H> {
    pub fn clear(&mut self, width: f32) {
        self.shapes.clear();
        self.input_editor = None;
        self.input_regions.clear();
        self.avatars_wanted.clear();
        self.pictures_wanted.clear();
        self.pictures_preload.clear();
        self.picture_paths.clear();
        self.picture_times.clear();
        self.cards_wanted.clear();
        self.card_index.clear();
        self.disc = None;
        self.glitch = None;
        self.hits.clear();
        self.clips.clear();
        self.texts.clear();
        self.boxes.clear();
        self.opaque = None;
        self.blur = None;
        self.width = width;
    }

    /// Draws the shapes since `start` through a blur (`ROUTES_BLUR` soft), `strength` of the way
    /// from sharp (0, as drawn) to blurred (1), in their place among the others. One run of
    /// shapes a frame: a later call starting at or before the earlier run's end takes it in.
    pub fn blur_since(&mut self, start: usize, strength: f32) {
        let end = self.shapes.len();
        let start = match &self.blur {
            Some((r, _)) if start <= r.end && start >= r.start => r.start,
            _ => start,
        };
        self.blur = (strength > 0.0).then(|| (start..end.max(start), strength.min(1.0)));
    }

    /// Marks the shape just drawn (a `rect` with alpha 1) as hiding the background under it.
    pub fn mark_opaque(&mut self) {
        self.opaque = self.shapes.len().checked_sub(1);
    }

    /// Where the `opaque` rect ended up (virtual units, after transforms and clips), if it is
    /// still a plain, unrotated opaque rect.
    pub fn opaque_rect(
        &self,
        frame_clip: Option<(&std::ops::Range<usize>, [f32; 4])>,
    ) -> Option<[f32; 4]> {
        let i = self.opaque?;
        let sh = self.shapes.get(i)?;
        if sh.fill[3] < 1.0 || sh.params != [0.0; 4] || sh.border != sh.fill || sh.angle != 0.0 {
            return None;
        }
        let (mut x0, mut y0) = (sh.center[0] - sh.half[0], sh.center[1] - sh.half[1]);
        let (mut x1, mut y1) = (sh.center[0] + sh.half[0], sh.center[1] + sh.half[1]);
        for (range, [cx, cy, cw, ch]) in self.clips.iter().map(|(r, c)| (r, *c)).chain(frame_clip) {
            if range.contains(&i) {
                (x0, y0, x1, y1) = (x0.max(cx), y0.max(cy), x1.min(cx + cw), y1.min(cy + ch));
            }
        }
        (x1 > x0 && y1 > y0).then_some([x0, y0, x1 - x0, y1 - y0])
    }

    /// Stretches plain rects that reach the canvas's edges past them by `out` (left, top, right,
    /// bottom, in virtual units): dimming, bars and lanes go on to the screen's edges beyond the
    /// safe area.
    pub fn bleed(&mut self, out: [f32; 4]) {
        let (w, h) = (self.width, VIRTUAL_HEIGHT);
        for s in &mut self.shapes {
            if s.params != [0.0; 4] || s.angle != 0.0 {
                continue;
            }
            let [mut x0, mut y0] = [s.center[0] - s.half[0], s.center[1] - s.half[1]];
            let [mut x1, mut y1] = [s.center[0] + s.half[0], s.center[1] + s.half[1]];
            let (wide, tall) = (x1 - x0 > 12.0, y1 - y0 > 12.0);
            if x0 <= 0.01 && wide {
                x0 -= out[0];
            }
            if y0 <= 0.01 && tall {
                y0 -= out[1];
            }
            if x1 >= w - 0.01 && wide {
                x1 += out[2];
            }
            if y1 >= h - 0.01 && tall {
                y1 += out[3];
            }
            s.center = [(x0 + x1) / 2.0, (y0 + y1) / 2.0];
            s.half = [(x1 - x0) / 2.0, (y1 - y0) / 2.0];
        }
    }

    /// Clips everything drawn since shape `start` to a rect (virtual units). Shapes in there that
    /// already have a clip of their own keep it, cut down to this rect: the renderer takes one
    /// clip per shape, so an outer clip laid over inner ones (the editor's preview over a sliced
    /// playfield) must not hide them.
    pub fn clip_since(&mut self, start: usize, x: f32, y: f32, w: f32, h: f32) {
        let end = self.shapes.len();
        if end <= start {
            return;
        }
        let outer = [x, y, w, h];
        let mut inner: Vec<std::ops::Range<usize>> = Vec::new();
        for (range, rect) in &mut self.clips {
            if range.start >= start && range.end <= end && range.start < range.end {
                *rect = intersect(*rect, outer);
                inner.push(range.clone());
            }
        }
        if inner.is_empty() {
            self.clips.push((start..end, outer));
            return;
        }
        inner.sort_by_key(|r| r.start);
        let mut at = start;
        for r in inner {
            if r.start > at {
                self.clips.push((at..r.start, outer));
            }
            at = at.max(r.end);
        }
        if end > at {
            self.clips.push((at..end, outer));
        }
    }

    /// Makes a rect clickable. Call after drawing at least one of its shapes, so it belongs to
    /// the same transformed region.
    pub fn hit(&mut self, x: f32, y: f32, w: f32, h: f32, hit: H) {
        self.hits.push(HitBox {
            rect: [x, y, w, h],
            hit,
            shape: self.shapes.len(),
        });
    }

    pub fn hovered(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        let (mx, my) = self.mouse;
        mx >= x && mx <= x + w && my >= y && my <= y + h
    }

    #[allow(clippy::too_many_arguments)]
    pub fn button(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        size: f32,
        hit: H,
        accent: bool,
    ) {
        let hover = self.hovered(x, y, w, h);
        let (bg, border) = match (accent, hover) {
            (true, false) => (themed(0x2b1a17, 0x15151d, 0.84), crate::render::accent()),
            (true, true) => (
                themed(0x4a221b, 0x15151d, 0.7),
                themed(0xFF6A50, 0xffffff, 0.2),
            ),
            (false, false) => (0x23232f, 0x3a3a4e),
            (false, true) => (0x34344a, 0x6a6a88),
        };
        let radius = (h * 0.3).min(6.0);
        self.round_rect(
            [x, y],
            [w, h],
            radius,
            rgba(bg, 1.0),
            rgba(border, 1.0),
            1.0,
        );
        let room = w - 8.0;
        let size = Self::fit_size(size, size * 0.8, room, label);
        self.text_centered(
            x + w / 2.0,
            y + (h - size) / 2.0,
            size,
            rgba(0xffffff, 1.0),
            &Self::fit(size, room, label),
        );
        self.hit(x, y, w, h, hit);
    }

    pub fn button_row(&mut self, y: f32, buttons: &[(&str, H, bool)])
    where
        H: Copy,
    {
        let phone = crate::mobile::active();
        let (size, height) = if phone { (12.0, 44.0) } else { (8.0, 20.0) };
        let y = if phone {
            y.min(VIRTUAL_HEIGHT - height)
        } else {
            y
        };
        const GAP: f32 = 8.0;
        let gaps = GAP * (buttons.len().saturating_sub(1)) as f32;
        let room = self.width - 32.0 - gaps;
        let text: Vec<f32> = buttons
            .iter()
            .map(|(l, _, _)| Self::text_width(size, label_of(l, phone)))
            .collect();
        let padded = |pad: f32| text.iter().map(|t| t + pad).collect::<Vec<f32>>();
        let mut widths = padded(28.0);
        if widths.iter().sum::<f32>() > room {
            widths = padded(14.0);
            let sum = widths.iter().sum::<f32>();
            if sum > room {
                widths.iter_mut().for_each(|w| *w *= room / sum);
            }
        }
        let total = widths.iter().sum::<f32>() + gaps;
        let mut x = (self.width - total) / 2.0;
        for ((label, hit, accent), w) in buttons.iter().zip(widths) {
            let label = label_of(label, phone);
            self.button(x, y, w, height, label, size, *hit, *accent);
            x += w + GAP;
        }
    }

    pub fn art_rect(&mut self, x: f32, y: f32, w: f32, h: f32, fill: [f32; 4]) {
        let [left, top] = snap_art_position([x, y]);
        let [right, bottom] = snap_art_position([x + w, y + h]);
        self.rect(left, top, right - left, bottom - top, fill);
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, fill: [f32; 4]) {
        self.shapes.push(Shape {
            center: [x + w / 2.0, y + h / 2.0],
            half: [w / 2.0, h / 2.0],
            fill,
            border: fill,
            params: [0.0; 4],
            angle: 0.0,
        });
    }

    pub fn round_rect(
        &mut self,
        [x, y]: [f32; 2],
        [w, h]: [f32; 2],
        radius: f32,
        fill: [f32; 4],
        border: [f32; 4],
        border_w: f32,
    ) {
        if self.audit {
            self.boxes.push(self.shapes.len());
        }
        self.shapes.push(Shape {
            center: [x + w / 2.0, y + h / 2.0],
            half: [w / 2.0, h / 2.0],
            fill,
            border,
            params: [radius, border_w, 0.0, 0.0],
            angle: 0.0,
        });
    }

    pub fn circle(
        &mut self,
        x: f32,
        y: f32,
        r: f32,
        fill: [f32; 4],
        border: [f32; 4],
        border_w: f32,
    ) {
        self.shapes.push(Shape {
            center: [x, y],
            half: [r, r],
            fill,
            border,
            params: [r, border_w, 0.0, 0.0],
            angle: 0.0,
        });
    }

    pub fn ring(&mut self, x: f32, y: f32, r: f32, color: [f32; 4], width: f32) {
        self.circle(x, y, r, CLEAR, color, width);
    }

    pub fn capsule(
        &mut self,
        [x0, x1]: [f32; 2],
        y: f32,
        r: f32,
        fill: [f32; 4],
        border: [f32; 4],
        border_w: f32,
    ) {
        let (a, b) = if x0 <= x1 { (x0, x1) } else { (x1, x0) };
        self.shapes.push(Shape {
            center: [(a + b) / 2.0, y],
            half: [(b - a) / 2.0 + r, r],
            fill,
            border,
            params: [r, border_w, 0.0, 0.0],
            angle: 0.0,
        });
    }

    /// Left (`side` 1) or right (`side` 2) half of a circle.
    pub fn half_circle(
        &mut self,
        [x, y]: [f32; 2],
        r: f32,
        side: u8,
        fill: [f32; 4],
        border: [f32; 4],
        border_w: f32,
    ) {
        self.shapes.push(Shape {
            center: [x, y],
            half: [r, r],
            fill,
            border,
            params: [r, border_w, 0.0, side as f32],
            angle: 0.0,
        });
    }

    /// A skin image centred on (`x`, `y`) for something of radius `r`, tinted by `tint`. False
    /// (nothing drawn) when the skin doesn't have it.
    pub fn sprite(&mut self, sprite: Sprite, x: f32, y: f32, r: f32, tint: [f32; 4]) -> bool {
        let Some([sx, sy]) = self.sprites[sprite as usize] else {
            return false;
        };
        self.sprite_box(sprite, x, y, r * sx, r * sy, tint);
        true
    }

    pub fn sprite_within(
        &mut self,
        sprite: Sprite,
        x: f32,
        y: f32,
        r: f32,
        tint: [f32; 4],
    ) -> bool {
        let Some([sx, sy]) = self.sprites[sprite as usize] else {
            return false;
        };
        let shrink = sx.max(sy).max(1.0);
        self.sprite_box(sprite, x, y, r * sx / shrink, r * sy / shrink, tint);
        true
    }

    pub fn sprite_size(&self, sprite: Sprite) -> Option<[f32; 2]> {
        self.sprites[sprite as usize]
    }

    fn glyphs(&self, font: Font, h: f32, s: &str) -> Option<(Vec<Glyph>, f32, f32)> {
        let (glyph, zero, overlap): (fn(char) -> Option<Sprite>, Sprite, f32) = match font {
            Font::Score => (
                Sprite::score_glyph,
                Sprite::Score0,
                self.skin_layout.score_overlap,
            ),
            Font::Combo => (
                Sprite::combo_glyph,
                Sprite::Combo0,
                self.skin_layout.combo_overlap,
            ),
        };
        let k = h / self.sprites[zero as usize]?[1];
        let glyphs = s
            .chars()
            .map(|ch| glyph(ch).and_then(|g| Some((g, self.sprites[g as usize]?))))
            .collect::<Option<Vec<_>>>()?;
        Some((glyphs, overlap / 128.0 * k, k))
    }

    /// How wide `s` is in the skin's `font` with a `0` `h` tall. None when the skin has no such
    /// font (or not every glyph `s` needs).
    pub fn number_width(&self, font: Font, h: f32, s: &str) -> Option<f32> {
        let (glyphs, overlap, k) = self.glyphs(font, h, s)?;
        Some(
            glyphs.iter().map(|(_, [w, _])| w * k).sum::<f32>()
                - overlap * glyphs.len().saturating_sub(1) as f32,
        )
    }

    /// `s` in the skin's `font`, its left edge at `x` and a `0`'s top at `y`, `h` tall; glyphs
    /// sit on the same baseline. False (nothing drawn) when the skin can't draw it.
    pub fn number(&mut self, font: Font, x: f32, y: f32, h: f32, tint: [f32; 4], s: &str) -> bool {
        let Some((glyphs, overlap, k)) = self.glyphs(font, h, s) else {
            return false;
        };
        let mut x = x;
        for (g, [w, gh]) in glyphs {
            let (w, gh) = (w * k, gh * k);
            self.sprite_box(g, x + w / 2.0, y + h - gh / 2.0, w / 2.0, gh / 2.0, tint);
            x += w - overlap;
        }
        true
    }

    pub fn light(&mut self, sprite: Sprite, x: f32, y: f32, r: f32, color: [f32; 4]) {
        let start = self.shapes.len();
        if !self.sprite(sprite, x, y, r, color) {
            self.circle(x, y, r, color, CLEAR, 0.0);
        }
        // Negative where a glow's softness goes; big, so scaling the playfield keeps it below -0.5.
        self.shapes[start].params[2] = -1.0e6;
    }

    /// A map's picture `file`, `h` tall (as wide as its own shape makes it) centred on (`x`, `y`),
    /// turned by `angle` (radians, clockwise) and tinted by `tint`. Asks for it to be loaded and
    /// draws nothing until it is; false then.
    pub fn picture(
        &mut self,
        file: &str,
        x: f32,
        y: f32,
        h: f32,
        angle: f32,
        tint: [f32; 4],
    ) -> bool {
        let key = file.to_ascii_lowercase();
        let slot = self.picture_slots.get(&key).copied();
        if !self.pictures_wanted.contains(&key) {
            self.pictures_wanted.push(key);
        }
        let Some((slot, aspect)) = slot else {
            return false;
        };
        self.shapes.push(Shape {
            center: [x, y],
            half: [h * aspect / 2.0, h / 2.0],
            fill: tint,
            border: CLEAR,
            params: [0.0, 0.0, 0.0, -PICTURE_BASE - slot as f32],
            angle,
        });
        true
    }

    /// The picture in the file at `path` (anywhere, not only in the followed map's folder) over
    /// all of `[x, y, w, h]`, cut to it, tinted by `tint`. False while it's loading (nothing
    /// drawn).
    pub fn picture_cover(
        &mut self,
        path: &std::path::Path,
        rect: [f32; 4],
        tint: [f32; 4],
    ) -> bool {
        self.picture_cover_clipped(path, rect, rect, tint)
    }

    /// Asks for the map picture `file` (lowercased) to be decoded and uploaded ahead of its clip,
    /// preserving the order it was requested in.
    pub fn preload_picture(&mut self, file: String) {
        if !self.pictures_preload.contains(&file) {
            self.pictures_preload.push(file);
        }
    }

    pub fn want_picture_path(&mut self, path: &std::path::Path) {
        let key = path_picture_key(path);
        if !self.picture_paths.iter().any(|(k, _)| *k == key) {
            self.picture_paths.push((key.clone(), path.to_path_buf()));
        }
        if !self.pictures_wanted.contains(&key) {
            self.pictures_wanted.push(key);
        }
    }

    pub fn picture_cover_clipped(
        &mut self,
        path: &std::path::Path,
        [x, y, w, h]: [f32; 4],
        clip: [f32; 4],
        tint: [f32; 4],
    ) -> bool {
        let key = path_picture_key(path);
        if !self.picture_paths.iter().any(|(k, _)| *k == key) {
            self.picture_paths.push((key.clone(), path.to_path_buf()));
        }
        let aspect = self
            .picture_slots
            .get(&key)
            .map_or(1.0, |&(_, a)| a.max(0.01));
        let start = self.shapes.len();
        let drawn = self.picture(&key, x + w / 2.0, y + h / 2.0, h.max(w / aspect), 0.0, tint);
        self.clip_since(start, clip[0], clip[1], clip[2], clip[3]);
        drawn
    }

    pub fn picture_cover_round_top(
        &mut self,
        path: &std::path::Path,
        rect: [f32; 4],
        clip: [f32; 4],
        tint: [f32; 4],
        radius: f32,
        fade_from: Option<f32>,
    ) -> bool {
        let start = self.shapes.len();
        let drawn = self.picture_cover_clipped(path, rect, clip, tint);
        if let Some(sh) = self.shapes.get_mut(start).filter(|_| drawn) {
            sh.params[0] = radius;
            sh.params[1] = rect[2] / 2.0;
            sh.params[2] = rect[3] / 2.0;
            if let Some(from) = fade_from {
                sh.border = [from.clamp(0.0, 1.0), 1.0, 0.0, 0.0];
            }
        }
        drawn
    }

    pub fn card_picture(
        &mut self,
        path: &std::path::Path,
        rect: [f32; 4],
        tint: [f32; 4],
        radius: f32,
        greys: [f32; 2],
        come: Option<[f32; 2]>,
    ) -> bool {
        let key = path_picture_key(path);
        self.card_picture_keyed(&key, path, rect, tint, radius, greys, come)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn card_picture_keyed(
        &mut self,
        key: &str,
        path: &std::path::Path,
        [x, y, w, h]: [f32; 4],
        tint: [f32; 4],
        radius: f32,
        greys: [f32; 2],
        come: Option<[f32; 2]>,
    ) -> bool {
        let slot = self.card_slots.get(key).copied();
        self.ask_card(key, path, true);
        let Some(slot) = slot else {
            return false;
        };
        let (sw, sh) = if w > h * CARD_ASPECT {
            (w, w / CARD_ASPECT)
        } else {
            (h * CARD_ASPECT, h)
        };
        let k = if w > h * CARD_ASPECT {
            -(h / sh)
        } else {
            w / sw
        };
        self.shapes.push(Shape {
            center: [x + w / 2.0, y + h / 2.0],
            half: [w / 2.0, h / 2.0],
            fill: tint,
            border: match come {
                Some([from, to]) => [greys[0], greys[1], from, to.max(from + 1e-3)],
                None => [greys[0], greys[1], 0.0, 0.0],
            },
            params: [radius, 1.0, k, -CARD_BASE - slot as f32],
            angle: 0.0,
        });
        true
    }

    pub fn shade_across(
        &mut self,
        [x, y]: [f32; 2],
        [w, h]: [f32; 2],
        radius: f32,
        left: [f32; 4],
        right: [f32; 4],
    ) {
        self.shapes.push(Shape {
            center: [x + w / 2.0, y + h / 2.0],
            half: [w / 2.0, h / 2.0],
            fill: left,
            border: right,
            params: [radius, 0.0, 0.0, SHADE_ACROSS],
            angle: 0.0,
        });
    }

    pub fn shade_eased(
        &mut self,
        [x, y]: [f32; 2],
        [w, h]: [f32; 2],
        radius: f32,
        left: [f32; 4],
        right: [f32; 4],
    ) {
        self.shapes.push(Shape {
            center: [x + w / 2.0, y + h / 2.0],
            half: [w / 2.0, h / 2.0],
            fill: left,
            border: right,
            params: [radius, 0.0, 0.0, SHADE_EASED],
            angle: 0.0,
        });
    }

    pub fn ground_shade(&mut self, [x, y]: [f32; 2], [w, h]: [f32; 2], fill: [f32; 4], edge: f32) {
        let mut border = fill;
        border[3] = edge;
        self.shapes.push(Shape {
            center: [x + w / 2.0, y + h / 2.0],
            half: [w / 2.0, h / 2.0],
            fill,
            border,
            params: [0.0, 0.0, 0.0, GROUND_SHADE],
            angle: 0.0,
        });
    }

    pub fn shade_eased_fade_down(
        &mut self,
        [x, y]: [f32; 2],
        [w, h]: [f32; 2],
        radius: f32,
        left: [f32; 4],
        right: [f32; 4],
        whole: f32,
    ) {
        self.shapes.push(Shape {
            center: [x + w / 2.0, y + h / 2.0],
            half: [w / 2.0, h / 2.0],
            fill: left,
            border: right,
            params: [radius, (1.0 - whole).clamp(0.0, 1.0) * h, 0.0, SHADE_EASED],
            angle: 0.0,
        });
    }

    pub fn want_card(&mut self, path: &std::path::Path) {
        self.ask_card(&path_picture_key(path), path, false);
    }

    pub fn want_card_keyed(&mut self, key: &str, path: &std::path::Path) {
        self.ask_card(key, path, false);
    }

    fn ask_card(&mut self, key: &str, path: &std::path::Path, drawn: bool) {
        match self.card_index.get(key) {
            Some(&i) => self.cards_wanted[i].2 |= drawn,
            None => {
                self.card_index
                    .insert(key.to_string(), self.cards_wanted.len());
                self.cards_wanted
                    .push((key.to_string(), path.to_path_buf(), drawn));
            }
        }
    }

    pub fn card_colour(&self, path: &std::path::Path) -> Option<[f32; 3]> {
        self.card_colour_keyed(&path_picture_key(path))
    }

    pub fn card_colour_keyed(&self, key: &str) -> Option<[f32; 3]> {
        self.card_colours.get(key).copied()
    }

    pub fn picture_time(&mut self, file: &str, since: f64) {
        let key = file.to_ascii_lowercase();
        if !self.picture_times.iter().any(|(k, _)| *k == key) {
            self.picture_times.push((key, since));
        }
    }

    pub fn avatar(&mut self, name: &str, x: f32, y: f32, r: f32, colour: u32, a: f32) {
        let key = name.to_ascii_lowercase();
        let slot = self.avatar_slots.get(&key).copied();
        if !self.avatars_wanted.contains(&key) {
            self.avatars_wanted.push(key);
        }
        match slot {
            Some(slot) => self.shapes.push(Shape {
                center: [x, y],
                half: [r, r],
                fill: [1.0, 1.0, 1.0, a],
                border: CLEAR,
                params: [r, 0.0, 0.0, -1.0 - slot as f32],
                angle: 0.0,
            }),
            None => {
                self.circle(x, y, r, rgba(colour, 0.9 * a), CLEAR, 0.0);
                let initial: String = name
                    .chars()
                    .find(|c| c.is_alphanumeric())
                    .map(|c| c.to_uppercase().collect())
                    .unwrap_or_else(|| "?".into());
                let size = (r * 1.15).max(4.0);
                self.text_centered(
                    x + size / 14.0,
                    y - size / 2.0,
                    size,
                    rgba(0x0d0d15, a),
                    &initial,
                );
            }
        }
    }

    pub fn sprite_box(&mut self, sprite: Sprite, x: f32, y: f32, hw: f32, hh: f32, tint: [f32; 4]) {
        self.shapes.push(Shape {
            center: [x, y],
            half: [hw, hh],
            fill: tint,
            border: tint,
            params: [0.0, 0.0, 0.0, SPRITE_BASE + sprite as usize as f32],
            angle: 0.0,
        });
    }

    /// Lays out what's drawn next in a space `h` units tall (the width from the screen's aspect),
    /// until `end_space` maps it onto the screen. The pointer is in its units meanwhile, and text
    /// snaps to whole screen pixels of them: `h` 480 is the screen itself.
    pub fn begin_space(&mut self, h: f32) -> Space {
        self.begin_space_sized(h, TextSizes::SAME)
    }

    pub fn begin_space_sized(&mut self, h: f32, text: TextSizes) -> Space {
        self.begin_space_in(h, text, f32::INFINITY)
    }

    /// `begin_space_sized`, at most `max_w` of its units wide: narrower than the screen, it
    /// sits in the screen's middle (`left` in from its left edge).
    pub fn begin_space_in(&mut self, h: f32, text: TextSizes, max_w: f32) -> Space {
        let scale = self.height / h.max(1.0);
        let full = self.width / scale;
        let left = ((full - max_w) / 2.0).max(0.0);
        let grid = text_grid();
        let font_scale = crate::system_font::pixel_scale();
        let art_grid = ART_GRID.with(std::cell::Cell::get);
        let art_origin = ART_ORIGIN.with(std::cell::Cell::get);
        let space = Space {
            scale,
            left,
            start: self.shapes.len(),
            hits: self.hits.len(),
            regions: self.input_regions.len(),
            width: self.width,
            height: self.height,
            left_before: self.left,
            mouse: self.mouse,
            grid,
            art_grid,
            art_origin,
            font_scale,
            text: TEXT_SIZES.with(std::cell::Cell::get),
            disc: self.disc,
        };
        TEXT_SIZES.with(|t| t.set(text));
        self.width = full - 2.0 * left;
        self.height = h.max(1.0);
        self.left = left;
        self.mouse = (self.mouse.0 / scale - left, self.mouse.1 / scale);
        if grid > 0.0 {
            FRAME.with(|f| f.grid.set(grid * scale));
        }
        if art_grid > 0.0 {
            ART_GRID.with(|g| g.set(art_grid * scale));
            ART_ORIGIN.with(|o| o.set([art_origin[0] + left * art_grid * scale, art_origin[1]]));
        }
        crate::system_font::set_pixel_scale(font_scale * scale);
        space
    }

    /// Maps what was drawn since `begin_space` onto the screen (shapes, clicks, clips, the text
    /// fields' places) and puts the canvas back as it was.
    pub fn end_space(&mut self, space: Space) {
        let k = space.scale;
        let dx = space.left * k;
        self.rescale_since(space.start, space.hits, space.regions, k, dx);
        if self.disc != space.disc
            && let Some(d) = self.disc.as_mut()
        {
            d[0] = d[0] * k + dx;
            d[1] *= k;
            d[2] *= k;
        }
        self.width = space.width;
        self.height = space.height;
        self.left = space.left_before;
        self.mouse = space.mouse;
        FRAME.with(|f| f.grid.set(space.grid));
        ART_GRID.with(|g| g.set(space.art_grid));
        ART_ORIGIN.with(|o| o.set(space.art_origin));
        crate::system_font::set_pixel_scale(space.font_scale);
        TEXT_SIZES.with(|t| t.set(space.text));
    }

    pub(crate) fn rescale_since(
        &mut self,
        start: usize,
        hits: usize,
        regions: usize,
        k: f32,
        dx: f32,
    ) {
        if k == 1.0 && dx == 0.0 {
            return;
        }
        self.transform_since(start, [0.0, 0.0], k, dx, 0.0);
        let map = |[x, y, w, h]: [f32; 4]| [x * k + dx, y * k, w * k, h * k];
        // A click made before the first of those shapes isn't moved with the shapes.
        for h in self.hits[hits..].iter_mut().filter(|h| h.shape <= start) {
            h.rect = map(h.rect);
        }
        for r in &mut self.input_regions[regions..] {
            r.rect = map(r.rect);
            for (_, x) in &mut r.stops {
                *x = *x * k + dx;
            }
        }
    }

    /// Scales every shape drawn since `start` about `anchor`, then moves it by (`dx`, `dy`). Radii,
    /// borders and glows scale with it, so the result stays crisp (used for the playfield area).
    pub fn transform_since(
        &mut self,
        start: usize,
        anchor: [f32; 2],
        scale: f32,
        dx: f32,
        dy: f32,
    ) {
        for sh in &mut self.shapes[start..] {
            sh.center = [
                anchor[0] + (sh.center[0] - anchor[0]) * scale + dx,
                anchor[1] + (sh.center[1] - anchor[1]) * scale + dy,
            ];
            sh.half = [sh.half[0] * scale, sh.half[1] * scale];
            if sh.params[3] < crate::system_font::BASE {
                sh.params[0] *= scale;
                sh.params[1] *= scale;
            }
            sh.params[2] *= scale;
        }
        for h in self.hits.iter_mut().filter(|h| h.shape > start) {
            let [x, y, w, hh] = h.rect;
            h.rect = [
                anchor[0] + (x - anchor[0]) * scale + dx,
                anchor[1] + (y - anchor[1]) * scale + dy,
                w * scale,
                hh * scale,
            ];
        }
        // Clips of what moved go with it: a .tko map's slices cut the playfield into strips, and
        // a play area smaller than the screen (`layout::end`) would otherwise show each strip's
        // copy through a strip that stayed where it was, cutting off the drum and the target.
        for (range, rect) in self.clips.iter_mut().filter(|(r, _)| r.start >= start) {
            if range.start >= range.end {
                continue;
            }
            let [x, y, w, hh] = *rect;
            *rect = [
                anchor[0] + (x - anchor[0]) * scale + dx,
                anchor[1] + (y - anchor[1]) * scale + dy,
                w * scale,
                hh * scale,
            ];
        }
    }

    /// Turns every shape drawn since `start` by `angle` (radians, clockwise on screen) and scales
    /// it by `scale` about `pivot`, which lands on `dest`. Hit areas aren't moved.
    pub fn rotate_since(
        &mut self,
        start: usize,
        pivot: [f32; 2],
        angle: f32,
        scale: f32,
        dest: [f32; 2],
    ) {
        rotate_shapes(&mut self.shapes[start..], pivot, angle, scale, dest);
    }

    /// Turns everything drawn since `start` by `angle` about `pivot`: its shapes, and the hit
    /// areas and clips with them, which keep their size and move with their centres (exact for
    /// a half turn, close enough for a small one).
    pub fn turn_since(&mut self, start: usize, pivot: [f32; 2], angle: f32) {
        rotate_shapes(&mut self.shapes[start..], pivot, angle, 1.0, pivot);
        let (sin, cos) = angle.sin_cos();
        let turn = |[x, y, w, h]: [f32; 4]| {
            let (cx, cy) = (x + w / 2.0 - pivot[0], y + h / 2.0 - pivot[1]);
            [
                pivot[0] + cx * cos - cy * sin - w / 2.0,
                pivot[1] + cx * sin + cy * cos - h / 2.0,
                w,
                h,
            ]
        };
        for h in self.hits.iter_mut().filter(|h| h.shape >= start) {
            h.rect = turn(h.rect);
        }
        for (range, rect) in self.clips.iter_mut().filter(|(r, _)| r.start >= start) {
            if range.start < range.end {
                *rect = turn(*rect);
            }
        }
    }

    /// Squeezes every shape drawn since `start` horizontally towards x = `cx` by `fx`; a negative
    /// `fx` flips them over (half circles swap sides).
    pub fn squash_x_since(&mut self, start: usize, cx: f32, fx: f32) {
        for sh in &mut self.shapes[start..] {
            sh.center[0] = cx + (sh.center[0] - cx) * fx;
            sh.half[0] *= fx.abs();
            if fx < 0.0 {
                flip_x(sh);
            }
        }
    }

    /// Stretches every shape drawn since `start` by (`sx`, `sy`) about `at`: circles become
    /// stadiums (used for squishy notes).
    pub fn stretch_since(&mut self, start: usize, at: [f32; 2], sx: f32, sy: f32) {
        for sh in &mut self.shapes[start..] {
            sh.center = [
                at[0] + (sh.center[0] - at[0]) * sx,
                at[1] + (sh.center[1] - at[1]) * sy,
            ];
            sh.half = [sh.half[0] * sx, sh.half[1] * sy];
        }
    }

    /// Flips every shape drawn since `start` left to right across a canvas `w` wide (Mirror
    /// mod; text drawn this way would read backwards, so it is drawn afterwards).
    pub fn mirror_since(&mut self, start: usize, w: f32) {
        for sh in &mut self.shapes[start..] {
            sh.center[0] = w - sh.center[0];
            flip_x(sh);
        }
    }

    /// Fades every shape drawn since `start` to `alpha` of its opacity and darkens it to `dim`
    /// of its brightness (the Multiverse playfields out of focus).
    pub fn fade_since(&mut self, start: usize, alpha: f32, dim: f32) {
        let end = self.shapes.len();
        self.fade_between(start, end, alpha, dim);
    }

    pub fn fade_between(&mut self, start: usize, end: usize, alpha: f32, dim: f32) {
        let end = end.min(self.shapes.len());
        for sh in &mut self.shapes[start.min(end)..end] {
            let border_is_params = sh.params[3] < -PICTURE_BASE + 0.5;
            let cols: &mut [&mut [f32; 4]] = if border_is_params {
                &mut [&mut sh.fill]
            } else {
                &mut [&mut sh.fill, &mut sh.border]
            };
            for col in cols.iter_mut() {
                col[0] *= dim;
                col[1] *= dim;
                col[2] *= dim;
                col[3] *= alpha;
            }
        }
    }

    pub fn glow(&mut self, x: f32, y: f32, r: f32, softness: f32, color: [f32; 4]) {
        self.shapes.push(Shape {
            center: [x, y],
            half: [r, r],
            fill: color,
            border: color,
            params: [r, 0.0, softness, 0.0],
            angle: 0.0,
        });
    }
}
