use std::time::Instant;

use crate::game;
use crate::hit::{Canvas, Hit};
use crate::library::Entry;
use crate::render::{VIRTUAL_HEIGHT, accent, rgba};

use super::PREVIEW_SIZE;
use super::bare::{Bare, BareShown, LANE_FADE, bare_lane_end, bare_notes_end, preview_look};
use super::reach::lane_fit;
use super::timeline::{BARE_GRAPH_H, PLAY_FROM_ROOM, fmt_time};
use super::types::{Preview, StatCell, StatRow};

pub(super) fn draw_hit_windows(c: &mut Canvas, (x, y): (f32, f32), windows: crate::game::Windows) {
    let rows = [
        ("300", windows.great, 0xffd34d),
        ("100", windows.ok, 0x86e05a),
        ("miss", windows.miss, 0xff4b4b),
    ];
    let text = rows.map(|(_, ms, _)| format!("±{ms:.1} ms"));
    let label_w = Canvas::text_width(7.0, "miss") + 8.0;
    let value_w = text
        .iter()
        .map(|t| Canvas::text_width(7.0, t))
        .fold(0.0, f32::max);
    let (w, h, row_h) = (label_w + value_w + 16.0, 12.0 * 3.0 + 10.0, 12.0);
    let x = x.min(c.width - w - 4.0).max(4.0);
    c.round_rect(
        [x, y],
        [w, h],
        5.0,
        rgba(0x0c0c12, 0.97),
        rgba(0x2a2a38, 1.0),
        1.0,
    );
    for (i, ((label, _, colour), value)) in rows.iter().zip(&text).enumerate() {
        let ry = y + 6.0 + i as f32 * row_h;
        c.text(x + 8.0, ry, 7.0, rgba(*colour, 1.0), label);
        c.text(x + 8.0 + label_w, ry, 7.0, rgba(0xe8e8f4, 1.0), value);
    }
}

impl Preview {
    pub fn hide_panel(&mut self) {
        self.graph_rect = None;
        self.play_rect = None;
        self.end_rect = None;
    }

    pub(super) fn drawn_at(&self, x: f32, y: f32) -> (f32, f32) {
        let k = if self.drawn_scale > 0.0 {
            self.drawn_scale
        } else {
            1.0
        };
        (x / k - self.drawn_left, y / k)
    }

    pub(super) fn drawn_in(&mut self, c: &Canvas) {
        self.drawn_scale = VIRTUAL_HEIGHT / c.height.max(1.0);
        self.drawn_left = c.left;
    }

    pub fn play_button_at(&self, x: f32, y: f32) -> bool {
        let (x, y) = self.drawn_at(x, y);
        self.play_rect
            .is_some_and(|[bx, by, bw, bh]| x >= bx && x <= bx + bw && y >= by && y <= by + bh)
    }

    pub fn end_button_at(&self, x: f32, y: f32) -> bool {
        let (x, y) = self.drawn_at(x, y);
        self.end_rect
            .is_some_and(|[bx, by, bw, bh]| x >= bx && x <= bx + bw && y >= by && y <= by + bh)
    }

    pub fn box_at(&self, x: f32, y: f32) -> bool {
        let (x, y) = self.drawn_at(x, y);
        self.box_rect
            .is_some_and(|[bx, by, bw, bh]| x >= bx && x <= bx + bw && y >= by && y <= by + bh)
    }

    pub(crate) fn draw_embedded_preview(
        &mut self,
        c: &mut Canvas,
        e: &Entry,
        lane_rect: [f32; 4],
        graph_rect: [f32; 4],
        scroll_speed: f64,
        lane_colour: Option<u32>,
    ) -> bool {
        let [lx, ly, lw, lh] = lane_rect;
        let r = crate::style::radius::SMALL;
        crate::style::tile(c, lane_rect, r, crate::style::Surface::Raised);
        let ready = self.map.is_some();
        if ready {
            self.draw_timeline_styled(c, e, graph_rect, None, false, false);
            self.drawn_in(c);
        } else {
            self.graph_rect = None;
        }
        let Some(game) = self.game.as_mut().filter(|_| ready) else {
            return false;
        };
        let (band_top, band_h) = game::lane_only();
        let k = ((lh * SPLIT_LANE_FILL) / band_h.max(1.0)).clamp(0.25, 0.72);
        let corr_h = band_h * k;
        let corr_y = crate::render::snap_to_grid(ly + (lh - corr_h) / 2.0);
        let fill = crate::style::surface_fill(crate::style::Surface::Lifted);
        c.rect(lx, corr_y, lw, corr_h, fill);
        let edge = rgba(crate::style::tone::EDGE, 1.0);
        let line = crate::style::tone::LINE;
        c.rect(lx, corr_y, lw, line, edge);
        c.rect(lx, corr_y + corr_h - line, lw, line, edge);

        let full_w = c.width;
        let start = c.shapes.len();
        let drum_w = crate::game::PANEL_W * k;
        let bx = lx - if self.hide_drum { drum_w } else { 0.0 };
        let notes_end = lx + lw;
        c.width = ((notes_end - bx) / k).max(200.0);
        game.view.kiai_effects = self.kiai_effects;
        let look = crate::game::Look {
            lane_colour,
            ..preview_look(crate::game::playfield_look())
        };
        crate::game::with_look(look, || game.draw_playfield(c, scroll_speed));
        let centre = (lh - corr_h) / 2.0;
        let oy = ly - band_top * k + centre;
        c.transform_since(start, [0.0, 0.0], k, bx, oy);
        c.width = full_w;
        bare_lane_end(&mut c.shapes, start, bx, lx, notes_end, corr_h);
        c.clip_since(start, lx + 1.0, ly + 1.0, lw - 2.0, lh - 2.0);
        true
    }

    #[cfg(test)]
    pub fn box_rect(&self) -> Option<[f32; 4]> {
        self.box_rect
    }

    #[cfg(test)]
    pub fn play_button_virtual(&self) -> Option<(f32, f32)> {
        let [bx, by, bw, bh] = self.play_rect?;
        let k = if self.drawn_scale > 0.0 {
            self.drawn_scale
        } else {
            1.0
        };
        Some(((bx + bw / 2.0 + self.drawn_left) * k, (by + bh / 2.0) * k))
    }

    #[cfg(test)]
    pub fn end_button_virtual(&self) -> Option<(f32, f32)> {
        let [bx, by, bw, bh] = self.end_rect?;
        let k = if self.drawn_scale > 0.0 {
            self.drawn_scale
        } else {
            1.0
        };
        Some(((bx + bw / 2.0 + self.drawn_left) * k, (by + bh / 2.0) * k))
    }

    #[cfg(test)]
    pub fn graph_rect_virtual(&self) -> Option<[f32; 4]> {
        let [gx, gy, gw, gh] = self.graph_rect?;
        let k = if self.drawn_scale > 0.0 {
            self.drawn_scale
        } else {
            1.0
        };
        Some([(gx + self.drawn_left) * k, gy * k, gw * k, gh * k])
    }

    #[cfg(test)]
    pub fn corridor(&self) -> Option<[f32; 4]> {
        self.corridor
    }

    /// Draws the preview panel in virtual units; returns `(shape_range, clip_area)` for the autoplay lane.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_panel(
        &mut self,
        c: &mut Canvas,
        library: &[Entry],
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        scroll_speed: f64,
        stars: Option<f32>,
        button: Option<(&str, &str)>,
        status: Option<(&str, u32)>,
        liked: Option<bool>,
    ) -> Option<(std::ops::Range<usize>, crate::layout::Area)> {
        self.draw_leaving(c);
        let start = c.shapes.len();
        let clip = self.draw_details(
            c,
            library,
            x,
            y,
            w,
            h,
            scroll_speed,
            stars,
            button,
            status,
            liked,
        );
        if self.bare && crate::render::animations() {
            self.keep_drawn(c, start, clip.as_ref().map(|(r, _)| r.clone()));
        }
        clip
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_details(
        &mut self,
        c: &mut Canvas,
        library: &[Entry],
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        scroll_speed: f64,
        stars: Option<f32>,
        button: Option<(&str, &str)>,
        status: Option<(&str, u32)>,
        liked: Option<bool>,
    ) -> Option<(std::ops::Range<usize>, crate::layout::Area)> {
        let (band_top, band_h) = game::lane_only();
        let graph_h = if self.bare { BARE_GRAPH_H } else { 40.0 };
        let after_box = 8.0 + graph_h + 44.0;
        let (k_full, lane_w) = lane_fit(
            w,
            crate::ui::Select::panel_width(c.width, crate::ui::LIST_SHARE.2),
        );
        let unit = band_h * k_full;
        self.size_unit = unit;
        let wanted = if self.size > 0.0 {
            self.size.clamp(PREVIEW_SIZE.0, PREVIEW_SIZE.1)
        } else {
            PREVIEW_SIZE.1
        };
        let fitted = |head: f32| {
            ((h - head - after_box - 12.0) / unit).clamp(PREVIEW_SIZE.0, PREVIEW_SIZE.1)
        };
        self.graph_rect = None;
        self.play_rect = None;
        self.end_rect = None;
        self.box_rect = None;
        self.corridor = None;
        let Some(i) = self.seen.filter(|&i| i < library.len()) else {
            (self.size_cap, self.size_shown) = (fitted(110.0), wanted.min(fitted(110.0)));
            let below = unit * self.size_shown + 12.0 + after_box;
            self.panel_bottom = y + h.min(110.0 + below);
            if !self.bare {
                c.round_rect(
                    [x, y],
                    [w, h.min(110.0 + below)],
                    8.0,
                    rgba(0x15151d, 0.82),
                    rgba(0x2a2a38, 1.0),
                    1.0,
                );
            }
            return None;
        };
        let e = &library[i];
        let ready = self.map.as_ref().is_some_and(|(mi, ..)| *mi == i);
        let playing = self.ready(library, i) || (self.ready_for == Some(i) && ready);
        if playing {
            self.ready_for = Some(i);
        }
        if ready && self.shown_for != Some(i) {
            self.shown_for = Some(i);
            self.ready_at = Some(Instant::now());
        }
        let fade = self
            .ready_at
            .filter(|_| ready)
            .map(|t| {
                use crate::style::motion;
                if self.bare {
                    motion::entrance(t, motion::CONTENT_MS, motion::out_quint)
                } else {
                    crate::render::progress(t, 180.0)
                }
            })
            .unwrap_or(0.0);
        let loaded = self.map.as_ref().filter(|(mi, _, _, _)| *mi == i && ready);

        let (lx, iw) = (x + 14.0, w - 28.0);
        let (th_title, th_body, th_small) = (
            Canvas::text_height(12.0),
            Canvas::text_height(9.0),
            Canvas::text_height(8.0),
        );
        let title = wrap(12.0, iw - self.title_room, e.title(), 2);
        let artist = wrap(9.0, iw, e.artist(), 2);
        let pill_w = Canvas::text_width(9.0, "0.00") + 9.0 * 1.6 + 6.0;
        let version = wrap(9.0, iw - pill_w - 8.0, &format!("[{}]", e.meta.version), 2);
        let display_rate = self.display_rate();
        let mut stats: [Vec<StatCell>; 4] = [
            vec![
                (
                    "OD",
                    format!(
                        "{:.1}",
                        crate::beatmap::od_at_rate(
                            self.mods.od_with(e.meta.od, crate::od_override::get()),
                            display_rate,
                        )
                    ),
                    1.0,
                ),
                ("HP", format!("{:.1}", self.mods.hp(e.meta.hp)), 1.0),
            ],
            Vec::new(),
            Vec::new(),
            Vec::new(),
        ];
        if let Some(pp) = self.potential {
            for (label, pp) in ["SS", "99%", "98%"].into_iter().zip(pp) {
                stats[2].push((label, format!("{:.0}pp", pp), 1.0));
            }
        }
        if let Some((_, _, d, _)) = loaded {
            let speed = display_rate.max(0.01);
            let bpm = if (d.bpm.1 - d.bpm.0).abs() < 0.5 {
                format!("{:.0}", d.bpm.0 * speed)
            } else {
                format!("{:.0}-{:.0}", d.bpm.0 * speed, d.bpm.1 * speed)
            };
            stats[0].push(("BPM", bpm, fade));
            stats[0].push(("Length", fmt_time(d.length_ms / speed), fade));
            if self.map_offset != 0.0 {
                stats[0].push(("Offset", format!("{:+.0} ms", self.map_offset), fade));
            }
            stats[1].push(("Notes", (d.dons + d.kats).to_string(), fade));
            stats[1].push(("Don", d.dons.to_string(), fade));
            stats[1].push(("Kat", d.kats.to_string(), fade));
            if d.rolls > 0 {
                stats[1].push(("Rolls", d.rolls.to_string(), fade));
            }
            if d.swells > 0 {
                stats[1].push(("Swells", d.swells.to_string(), fade));
            }
            if let Some((_, what)) = self.left_out.as_ref().filter(|(li, _)| *li == i) {
                let label = left_out_label();
                let room = iw - Canvas::text_width(8.0, &format!("{label} "));
                stats[3].push((label, Canvas::fit(8.0, room, what), fade));
            }
        }
        let cell_w =
            |(label, value, _): &StatCell| Canvas::text_width(8.0, &format!("{label} {value}"));
        let rows: Vec<Vec<StatRow<'_>>> = stats
            .iter()
            .take(if stats[3].is_empty() { 3 } else { 4 })
            .map(|group| {
                let mut rows: Vec<StatRow<'_>> = vec![Vec::new()];
                let mut used = 0.0;
                for cell in group {
                    let cw = cell_w(cell);
                    if used > 0.0 && used + STAT_GAP + cw > iw {
                        rows.push(Vec::new());
                        used = 0.0;
                    }
                    used += if used > 0.0 { STAT_GAP } else { 0.0 } + cw;
                    rows.last_mut().unwrap().push(cell);
                }
                rows
            })
            .collect();
        let stat_rows = rows.iter().map(Vec::len).sum::<usize>().max(3);
        let (title_step, body_step, row_h) = (th_title + 4.0, th_body + 3.0, th_small + 4.0);
        let head = 12.0
            + title.len() as f32 * title_step
            + 3.0
            + artist.len() as f32 * body_step
            + 4.0
            + 13.0
            + 6.0
            + (version.len() as f32 * body_step).max(15.0)
            + 6.0
            + stat_rows as f32 * row_h
            + 6.0;
        let left_out_text = stats[3].first().map(|cell| cell.1.clone());
        let split = self.split.filter(|_| self.bare);
        let bare_layout = self.bare.then(|| {
            let sim = self.sim.is_some();
            Bare::new(e, iw, left_out_text.is_some(), sim, split.is_some())
        });
        let head = bare_layout.as_ref().map_or(head, |l| l.head);
        (self.size_cap, self.size_shown) = (fitted(head), wanted.min(fitted(head)));
        let [top, bottom] = self.shown_reach();
        let split_lane = split
            .and_then(|s| s.area)
            .map(|area| SplitLane::new(area, band_h, bottom - top, k_full * wanted));
        let graph_h = split_lane.map_or(graph_h, |l| l.graph_h);
        let after_box = 8.0 + graph_h + 44.0;
        let (k, fit) = match (split, split_lane) {
            (Some(_), Some(l)) => (l.k, l.fit),
            (Some(_), None) => (k_full * wanted, 1.0),
            (None, _) => {
                let k = k_full * wanted;
                let extra = (bottom - top - band_h) * k;
                let room = (h - head - band_h * k - after_box).max(0.0);
                (k, if extra > room { room / extra } else { 1.0 })
            }
        };
        let lane_alone = bottom - top <= band_h + 0.5;
        let band_top = band_top - (band_top - top) * fit;
        let band_h = band_h + (bottom - top - band_h) * fit;
        let preview_h = band_h * k;
        let h = head + preview_h + after_box;
        let tail = if self.bare && self.marker(e).is_none() && self.end_marker(e).is_none() {
            PLAY_FROM_ROOM
        } else {
            0.0
        };
        self.panel_bottom = match (split, split_lane) {
            (Some(_), Some(l)) => l.lane[0] + l.lane[1] + after_box - tail,
            (Some(s), None) => y + s.head,
            (None, _) => y + h - tail,
        };
        if !self.bare {
            c.round_rect(
                [x, y],
                [w, h],
                8.0,
                rgba(0x15151d, 0.82),
                rgba(0x2a2a38, 1.0),
                1.0,
            );
        }

        let mut od_hovered = None;
        let mut cy = y + 12.0;
        let is_loaded = loaded.is_some();
        if let Some(l) = &bare_layout {
            let shown = BareShown {
                stars,
                status,
                liked,
                details: loaded.map(|(_, _, d, _)| *d),
                left_out: left_out_text.as_deref(),
                fade,
            };
            od_hovered = self.draw_bare_details(c, e, l, [x, y, w], &shown);
            cy = y + head;
        } else {
            for line in &title {
                c.text(
                    lx,
                    cy,
                    crate::style::text::HEADING,
                    rgba(0xffffff, 1.0),
                    line,
                );
                cy += title_step;
            }
            cy += 3.0;
            let bare = self.bare;
            let ink = |bare_ink: u32, boxed: u32| if bare { bare_ink } else { boxed };
            for line in &artist {
                let col = ink(crate::style::ink::SECONDARY, 0xc8c8d8);
                c.text(lx, cy, 9.0, rgba(col, 1.0), line);
                cy += body_step;
            }
            cy += 4.0;
            self.epic_at = None;
            let epic_w = if self.epic {
                let pw = crate::epic::pill_width();
                let ex = x + w - 14.0 - pw;
                crate::epic::pill(c, ex, cy, 1.0, crate::style::pulse());
                self.epic_at = Some([ex, cy]);
                pw + 8.0
            } else {
                0.0
            };
            let status_w = epic_w
                + match status.filter(|s| !s.0.is_empty() && !self.epic) {
                    Some((label, col)) => {
                        let lw = Canvas::text_width(7.0, label) + 12.0;
                        let sx = x + w - 14.0 - epic_w - lw;
                        let (fill, edge) = if bare {
                            (rgba(col, 0.22), 0.0)
                        } else {
                            (rgba(col, 0.15), 1.0)
                        };
                        c.round_rect([sx, cy], [lw, 13.0], 6.5, fill, rgba(col, 0.9), edge);
                        c.text_centered(sx + lw / 2.0, cy + 3.0, 7.0, rgba(col, 1.0), label);
                        lw + 8.0
                    }
                    None => 0.0,
                };
            let heart_w = match liked {
                Some(liked) => {
                    const HEART_W: f32 = 16.0;
                    let hx = x + w - 14.0 - status_w - HEART_W;
                    let hover = c.hovered(hx, cy, HEART_W, 13.0);
                    let colour = match (liked, hover) {
                        (true, _) => 0xff5fa2,
                        (false, true) => 0xc8c8d8,
                        (false, false) => 0x5a5a70,
                    };
                    crate::player::draw_heart(c, hx + 3.5, cy + 2.5, 1.0, colour);
                    c.hit(hx, cy, HEART_W, 13.0, Hit::SelectLike);
                    HEART_W + 6.0
                }
                None => 0.0,
            };
            let mapper = if e.meta.creator.trim().is_empty() {
                String::new()
            } else {
                Canvas::fit(
                    8.0,
                    iw - status_w - heart_w,
                    &format!("mapped by {}", e.meta.creator),
                )
            };
            c.text(
                lx,
                cy + (13.0 - th_small) / 2.0,
                8.0,
                rgba(ink(crate::style::ink::CAPTION, 0x8a8aa0), 1.0),
                &mapper,
            );
            cy += 13.0 + 6.0;
            crate::style::map_pill(c, x + w - 14.0, cy + 3.0, 9.0, e.meta.level, stars);
            let version_ink = if bare {
                crate::style::role::rating_ink(e.meta.level, stars)
            } else {
                accent()
            };
            for line in &version {
                c.text(lx, cy + 3.0, 9.0, rgba(version_ink, 1.0), line);
                cy += body_step;
            }
            cy += (15.0 - version.len() as f32 * body_step).max(0.0) + 6.0;
            for group in &rows {
                for row in group {
                    let mut sx = lx;
                    for cell @ (label, value, alpha) in row.iter().copied() {
                        if *label == "OD" && c.hovered(sx, cy - 2.0, cell_w(cell), row_h) {
                            od_hovered = Some((sx, cy + row_h));
                        }
                        let (label_ink, value_ink) = if bare {
                            (crate::style::ink::CAPTION, crate::style::ink::PRIMARY)
                        } else {
                            (0x8a8aa0, 0xe8e8f4)
                        };
                        let size = crate::style::text::BODY;
                        sx += c.text(sx, cy, size, rgba(label_ink, *alpha), &format!("{label} "));
                        sx += c.text(sx, cy, size, rgba(value_ink, *alpha), value) + STAT_GAP;
                    }
                    cy += row_h;
                }
            }
            cy = cy.max(y + 12.0)
                + (stat_rows.saturating_sub(rows.iter().map(Vec::len).sum()) as f32) * row_h
                + 6.0;
        }

        if split.is_some() && split_lane.is_none() {
            self.graph_rect = None;
            self.play_rect = None;
            self.end_rect = None;
            if let Some(at) = od_hovered {
                let windows = crate::game::Windows::for_map(
                    &e.meta,
                    self.mods,
                    crate::od_override::get(),
                    crate::game::WindowRule::Osu,
                );
                draw_hit_windows(c, at, windows.at_rate(display_rate));
            }
            return None;
        }
        let bw = lane_w * k;
        let drum_w = crate::game::PANEL_W * k;
        let bx = if self.bare {
            x + 14.0 - if self.hide_drum { drum_w } else { 0.0 }
        } else {
            x + 10.0 + (w - 20.0 - bw) / 2.0
        };
        let (by, bh) = match split_lane {
            Some(l) => (l.lane[0], l.lane[1]),
            None => (cy, preview_h),
        };
        let lane_end = if self.bare {
            x + w - 14.0 - LANE_FADE[0]
        } else {
            bx + bw
        };
        let lane_x = if self.bare { x + 14.0 } else { bx };
        let strip = [lane_x, by, lane_end - lane_x + LANE_FADE[0], bh];
        if self.bare {
            let r = crate::style::radius::SMALL;
            crate::style::tile(c, strip, r, crate::style::Surface::Raised);
            if split.is_some() && lane_alone {
                let lh = band_h * k;
                let ly = crate::render::snap_to_grid(by + (bh - lh) / 2.0);
                let [sx, _, sw, _] = strip;
                let fill = crate::style::surface_fill(crate::style::Surface::Lifted);
                c.rect(sx, ly, sw, lh, fill);
                let edge = rgba(crate::style::tone::EDGE, 1.0);
                let line = crate::style::tone::LINE;
                c.rect(sx, ly, sw, line, edge);
                c.rect(sx, ly + lh - line, sw, line, edge);
                self.corridor = Some([sx, ly, sw, lh]);
            }
        } else {
            c.round_rect(
                [bx, by],
                [bw, bh],
                6.0,
                rgba(0x0c0c12, 1.0),
                rgba(0x2a2a38, 1.0),
                1.0,
            );
        }
        self.box_rect = Some([bx, by, bw, bh]);
        self.drawn_in(c);
        c.hit(lane_x, by, lane_end.min(c.width) - lane_x, bh, Hit::Preview);
        let (gx, gw) = if self.bare {
            (strip[0], strip[2])
        } else {
            (bx, bw)
        };
        let loaded = is_loaded;
        if loaded {
            let graph_start = c.shapes.len();
            self.draw_timeline(c, e, [gx, by + bh + 8.0, gw, graph_h], button);
            if !playing {
                self.graph_rect = None;
                self.play_rect = None;
                self.end_rect = None;
            }
            if self.bare {
                c.fade_since(graph_start, fade, 1.0);
            } else if fade < 1.0 {
                c.rect(
                    bx - 1.0,
                    by + bh + 4.0,
                    bw + 2.0,
                    graph_h + 40.0,
                    rgba(0x15151d, 1.0 - fade),
                );
            }
        } else {
            self.graph_rect = None;
            self.play_rect = None;
            self.end_rect = None;
        }
        let tip = od_hovered.map(|at| {
            let windows = crate::game::Windows::for_map(
                &e.meta,
                self.mods,
                crate::od_override::get(),
                crate::game::WindowRule::Osu,
            );
            (at, windows.at_rate(display_rate))
        });
        let Some(game) = self.game.as_mut().filter(|_| loaded && playing) else {
            if let Some((at, windows)) = tip {
                draw_hit_windows(c, at, windows);
            }
            return None;
        };
        let notes_end = if self.bare {
            bare_notes_end(lane_end)
        } else {
            lane_end
        };
        let full_w = c.width;
        let start = c.shapes.len();
        c.width = (notes_end - bx) / k;
        game.view.kiai_effects = self.kiai_effects;
        crate::game::with_look(preview_look(crate::game::playfield_look()), || {
            game.draw_playfield(c, scroll_speed)
        });
        let centre = if split.is_some() {
            (bh - band_h * k) / 2.0
        } else {
            0.0
        };
        let oy = by - band_top * k + centre;
        c.transform_since(start, [0.0, 0.0], k, bx, oy);
        c.width = full_w;
        if self.bare {
            bare_lane_end(&mut c.shapes, start, bx, lane_x, notes_end, bh);
        }
        if button.is_some() {
            let right = if self.bare {
                lane_end - LANE_FADE[1] - 4.0
            } else {
                bx + bw - 6.0
            };
            let room = right - (bx + drum_w) - 6.0;
            let size = crate::style::text::CAPTION;
            let hint = if crate::mobile::active() {
                &["tap: fullscreen"][..]
            } else {
                &["click: fullscreen (Ctrl+Enter)", "click: fullscreen"][..]
            }
            .iter()
            .find(|s| Canvas::text_width(size, s) <= room);
            if let Some(hint) = hint {
                let hy = if split.is_some() {
                    Canvas::text_y_at(by + bh - 3.0 - Canvas::text_height(size), size)
                } else {
                    by + bh - 10.0
                };
                c.text_right(right, hy, size, rgba(0x6f6f86, 1.0), hint);
            }
        }
        if fade < 1.0 {
            if self.bare {
                c.fade_since(start, fade, 1.0);
            } else {
                c.round_rect(
                    [bx, by],
                    [bw, bh],
                    6.0,
                    rgba(0x0c0c12, 1.0 - fade),
                    rgba(0, 0.0),
                    0.0,
                );
            }
        }
        let clip_x = if self.bare { lane_x } else { bx };
        let clip = crate::layout::Area {
            x: (clip_x + c.left) / (full_w + 2.0 * c.left),
            y: by / c.height,
            w: (notes_end - clip_x) / (full_w + 2.0 * c.left),
            h: bh / c.height,
        };
        c.clip_since(start, clip_x, by, notes_end - clip_x, bh);
        let end = c.shapes.len();
        if let Some((at, windows)) = tip {
            draw_hit_windows(c, at, windows);
        }
        Some((start..end, clip))
    }
}

pub(super) const STAT_GAP: f32 = 10.0;

pub(super) const SPLIT_LANE_FILL: f32 = 0.62;
const SPLIT_GRAPH_SHARE: f32 = 0.28;
const SPLIT_GRAPH_MAX: f32 = 84.0;
pub(super) const SPLIT_REACH_MIN: f32 = 0.5;

pub(super) fn fitting_size(value: &str, room: f32) -> f32 {
    use crate::style::text;
    [text::HEADING, 10.0, 9.0, text::BODY]
        .into_iter()
        .find(|&s| Canvas::text_width(s, value) <= room)
        .unwrap_or(text::BODY)
}

pub(super) fn fit_size(value: &str, room: f32) -> f32 {
    use crate::style::text;
    [text::BODY, 7.0, text::CAPTION]
        .into_iter()
        .find(|&s| Canvas::text_width(s, value) <= room)
        .unwrap_or(text::CAPTION)
}

/// Details height `head` and optional `[top, height]` lane area (`None` hides the lane for the leaderboard).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Split {
    pub head: f32,
    pub area: Option<[f32; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SplitLane {
    pub lane: [f32; 2],
    pub graph_h: f32,
    pub k: f32,
    pub fit: f32,
}

impl SplitLane {
    pub fn new([top, h]: [f32; 2], band_h: f32, reach_h: f32, k_max: f32) -> SplitLane {
        let under = 8.0 + TIMELINE_UNDER + PLAY_FROM_ROOM;
        let room = (h - SPLIT_PAD - under).max(24.0 + BARE_GRAPH_H);
        let graph_h = (room * SPLIT_GRAPH_SHARE).clamp(BARE_GRAPH_H, SPLIT_GRAPH_MAX);
        let box_h = (room - graph_h).max(24.0);
        let band_h = band_h.max(1.0);
        let reach_h = reach_h.max(band_h);
        let plain = (box_h * SPLIT_LANE_FILL / band_h).min(k_max.max(0.01));
        let k = (box_h / reach_h).min(plain).max(plain * SPLIT_REACH_MIN);
        let fit = if reach_h > band_h + 0.5 {
            ((box_h / k - band_h) / (reach_h - band_h)).clamp(0.0, 1.0)
        } else {
            1.0
        };
        SplitLane {
            lane: [top + SPLIT_PAD, box_h],
            graph_h,
            k,
            fit,
        }
    }
}

const SPLIT_PAD: f32 = 10.0;
const TIMELINE_UNDER: f32 = 12.0;

pub(super) fn left_out_label() -> &'static str {
    tr!("Not supported yet:", "未対応:", "Пока не поддерживается:")
}

pub(super) fn wrap(size: f32, max_w: f32, s: &str, lines: usize) -> Vec<String> {
    let max_w = max_w.max(Canvas::char_width(size) * 4.0);
    let mut out: Vec<String> = Vec::new();
    let mut rest = s;
    while !rest.is_empty() && out.len() < lines {
        let fits = Canvas::fitting_prefix(size, max_w, rest)
            .max(rest.chars().next().map_or(0, char::len_utf8));
        if fits == rest.len() {
            out.push(rest.to_string());
            rest = "";
            break;
        }
        let next = fits + rest[fits..].chars().next().map_or(0, char::len_utf8);
        let at = rest[..next].rfind(' ').filter(|&p| p > 0).unwrap_or(fits);
        out.push(rest[..at].trim_end().to_string());
        rest = rest[at..].trim_start_matches(' ');
    }
    if !rest.is_empty()
        && let Some(last) = out.last_mut()
    {
        *last = Canvas::fit(size, max_w, &format!("{last} {rest}"));
    }
    out
}
