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

/// The hit windows as they are in real time, in a box at `(x, y)`.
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
    // Inside the screen, however far right the stat is.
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
    /// The panel isn't on screen: nothing of it is there to press.
    pub fn hide_panel(&mut self) {
        self.graph_rect = None;
        self.play_rect = None;
        self.end_rect = None;
    }

    /// A point of the screen (virtual units) in the units the panel was drawn in.
    pub(super) fn drawn_at(&self, x: f32, y: f32) -> (f32, f32) {
        let k = if self.drawn_scale > 0.0 {
            self.drawn_scale
        } else {
            1.0
        };
        (x / k - self.drawn_left, y / k)
    }

    /// Notes the units of the canvas the panel's rects are drawn in.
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

    /// Draws an embedded live autoplay lane inside `lane_rect` and its density timeline inside
    /// `graph_rect` (used by the Journey screen). Returns `true` when the autoplay is active.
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
        // Modern style.rs tile matching song select's split preview.
        let r = crate::style::radius::SMALL;
        crate::style::tile(c, lane_rect, r, crate::style::Surface::Raised);
        let ready = self.map.is_some();
        if ready {
            // Always use the modern bare pixel timeline with no overflow hint below the card,
            // regardless of what `self.bare` was left at from another screen.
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
        // Corridor across the tile so the notes run along a framed track rather than empty room.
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

    /// Where the autoplay's lane box was last drawn (virtual units), if it was.
    #[cfg(test)]
    pub fn box_rect(&self) -> Option<[f32; 4]> {
        self.box_rect
    }

    /// Centre of the preview's Play button in the standard virtual units `mouse_virtual` returns.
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

    /// Centre of the preview's End / clear-end button in standard virtual units.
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

    /// Difficulty timeline bounds in standard virtual units (for tests).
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

    /// Split, where the lane's corridor was last drawn, if it was.
    #[cfg(test)]
    pub fn corridor(&self) -> Option<[f32; 4]> {
        self.corridor
    }

    /// Details and the autoplay preview in the right-hand panel (virtual units). Returns the
    /// shape range to clip and the clip area. `button`: the action under the timeline as (verb,
    /// key hint), e.g. ("Play from", "Shift+Enter"). `status`: the map's on osu! (label, colour),
    /// shown by the mapper's name. Bare, the details of the song before a change go out under the
    /// new ones.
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

    /// `draw_panel`'s details themselves.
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
        // The preview shows ~640 units of lane (several notes ahead), so its height follows the
        // panel width; the panel shrinks to fit instead of leaving empty space.
        // The lane alone fills the box, laid out as on a 4:3 screen (640 units wide): bigger notes,
        // fewer of them, whatever the panel's shape.
        let (band_top, band_h) = game::lane_only();
        // Bare, the timeline's bars are lower: quieter, and room under them.
        let graph_h = if self.bare { BARE_GRAPH_H } else { 40.0 };
        // Under the preview box: the timeline and its button, and bare, the board's strip.
        let after_box = 8.0 + graph_h + 44.0;
        // The preview's height per unit of its size. Smaller, it shows more of the lane ahead in
        // a shorter box: as small as dragged, and smaller still where the panel would otherwise
        // be taller than `h` (the details above it being `head` tall).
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
        // Map details and the timeline appear with the map; the autoplay runs on the map's music,
        // so it joins them when that plays.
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
                // Bare: content's entrance from the design tokens; boxed as it was.
                use crate::style::motion;
                if self.bare {
                    motion::entrance(t, motion::CONTENT_MS, motion::out_quint)
                } else {
                    crate::render::progress(t, 180.0)
                }
            })
            .unwrap_or(0.0);
        let loaded = self.map.as_ref().filter(|(mi, _, _, _)| *mi == i && ready);

        // Text sits on a 14 unit inset; long names wrap onto a second line before they are cut.
        let (lx, iw) = (x + 14.0, w - 28.0);
        let (th_title, th_body, th_small) = (
            Canvas::text_height(12.0),
            Canvas::text_height(9.0),
            Canvas::text_height(8.0),
        );
        let title = wrap(12.0, iw - self.title_room, e.title(), 2);
        let artist = wrap(9.0, iw, e.artist(), 2);
        // The star pill is about this wide; the difficulty name wraps beside it.
        let pill_w = Canvas::text_width(9.0, "0.00") + 9.0 * 1.6 + 6.0;
        let version = wrap(9.0, iw - pill_w - 8.0, &format!("[{}]", e.meta.version), 2);
        // Stats as label + value, flowed left to right; the first group is the map's, the second its notes.
        let display_rate = self.display_rate();
        let mut stats: [Vec<StatCell>; 4] = [
            // As it plays: EZ / HR / Precise, and the speed, which shrinks or grows the windows.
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
        // What a full combo would give: SS, 99%, 98%.
        if let Some(pp) = self.potential {
            for (label, pp) in ["SS", "99%", "98%"].into_iter().zip(pp) {
                stats[2].push((label, format!("{:.0}pp", pp), 1.0));
            }
        }
        if let Some((_, _, d, _)) = loaded {
            // At the speed played (DT, HT, the rate): as fast and as long as it'll be.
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
            // What a TJA course uses that isn't supported yet: a row of its own.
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
            // The first three always hold a row; what a TJA course leaves out only when it has some.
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
        // Three rows are always kept (the pp one too), so the panel doesn't jump when the details
        // arrive.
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
        // Bare: the banner layout, of its own height.
        let left_out_text = stats[3].first().map(|cell| cell.1.clone());
        let split = self.split.filter(|_| self.bare);
        let bare_layout = self.bare.then(|| {
            let sim = self.sim.is_some();
            Bare::new(e, iw, left_out_text.is_some(), sim, split.is_some())
        });
        let head = bare_layout.as_ref().map_or(head, |l| l.head);
        (self.size_cap, self.size_shown) = (fitted(head), wanted.min(fitted(head)));
        // The lane fills the panel's width (at the size chosen), however little room the details
        // leave: the panel grows down, into the leaderboard's room, rather than the lane shrink.
        // A .tko map that moves things off the lane gets a taller box, as far as the room left
        // under the panel goes (both ends drawn in alike when it doesn't all fit). Split, the
        // box is as tall as its section leaves it, and all the lane's reach fits it.
        let [top, bottom] = self.shown_reach();
        // Split, the preview's section laid out for the lane's band and its reach.
        let split_lane = split
            .and_then(|s| s.area)
            .map(|area| SplitLane::new(area, band_h, bottom - top, k_full * wanted));
        let graph_h = split_lane.map_or(graph_h, |l| l.graph_h);
        let after_box = 8.0 + graph_h + 44.0;
        let (k, fit) = match (split, split_lane) {
            (Some(_), Some(l)) => (l.k, l.fit),
            // The leaderboard has the section: no lane.
            (Some(_), None) => (k_full * wanted, 1.0),
            (None, _) => {
                let k = k_full * wanted;
                let extra = (bottom - top - band_h) * k;
                let room = (h - head - band_h * k - after_box).max(0.0);
                (k, if extra > room { room / extra } else { 1.0 })
            }
        };
        // A plain map's lane alone (no .tko reach past it): its corridor drawn, as in a play.
        let lane_alone = bottom - top <= band_h + 0.5;
        let band_top = band_top - (band_top - top) * fit;
        let band_h = band_h + (bottom - top - band_h) * fit;
        let preview_h = band_h * k;
        let h = head + preview_h + after_box;
        // Bare, the panel ends under what's on it: the room for "Play from" under the timeline
        // only once a start or end point is picked (it grows into it).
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
        // Bare, it's on a panel of its own that song select draws under the whole page.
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

        // The OD under the pointer: where its hit windows go, once all else is drawn.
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
            // Outside the bare look the panel keeps its own greys.
            let bare = self.bare;
            let ink = |bare_ink: u32, boxed: u32| if bare { bare_ink } else { boxed };
            for line in &artist {
                let col = ink(crate::style::ink::SECONDARY, 0xc8c8d8);
                c.text(lx, cy, 9.0, rgba(col, 1.0), line);
                cy += body_step;
            }
            cy += 4.0;
            // The EPIC mark at the very right of the mapper's line, bumping on the beat. It stands in
            // the status's place, as on the website: the map's osu! status isn't shown with it.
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
            // Otherwise the status on osu!.
            let status_w = epic_w
                + match status.filter(|s| !s.0.is_empty() && !self.epic) {
                    Some((label, col)) => {
                        let lw = Canvas::text_width(7.0, label) + 12.0;
                        let sx = x + w - 14.0 - epic_w - lw;
                        // Bare, the chip is its colour's tone alone, no edge.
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
            // The heart, left of the status: whether the song's liked, and a click changes it.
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
            // No mapper given (a TJA chart without MAKER): no empty "mapped by".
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
            // The difficulty's name: bare, in its rating's colour (the accent is Play's and the
            // selection's), else the accent.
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
            // Muted labels, bright values.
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

        // Split with the leaderboard in the preview's section: the details alone.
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
        // Autoplay preview: just the lane band of the playfield, fitted to the box.
        // As wide as the lane at that scale (all of the panel at full size), centred.
        let bw = lane_w * k;
        // Bare, the lane's tile starts at the details' left edge: the drum at its start, or (the
        // drum off in the settings) off it to the left, cut off.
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
        // Bare, the autoplay is a lane like the menu's, its drum at the left, running on to the
        // tiles' right edge; the notes come in from its end.
        let lane_end = if self.bare {
            x + w - 14.0 - LANE_FADE[0]
        } else {
            bx + bw
        };
        // Bare, the tile's left edge: the drum's, or where the lane starts without it.
        let lane_x = if self.bare { x + 14.0 } else { bx };
        // Bare: no lines round it, its corners as round as the tiles', the tile out past the
        // lane's end (the lane is cut square to its box, so a tile ending with it would lose its
        // right corners).
        let strip = [lane_x, by, lane_end - lane_x + LANE_FADE[0], bh];
        // A tile as the stats' are, not a dark box: on a bright picture that read as black.
        // No line round it: a tone a step lighter than the panel's sets it apart.
        if self.bare {
            let r = crate::style::radius::SMALL;
            crate::style::tile(c, strip, r, crate::style::Surface::Raised);
            if split.is_some() && lane_alone {
                // The lane's corridor across the tile, as tall as the notes and the drum, a
                // step lighter than the tile with a thin line along its top and bottom: the
                // notes run along a track, not through empty room.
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
        // Bare, the timeline is as wide as the lane's tile, edge to edge.
        let (gx, gw) = if self.bare {
            (strip[0], strip[2])
        } else {
            (bx, bw)
        };
        let loaded = is_loaded;
        if loaded {
            let graph_start = c.shapes.len();
            self.draw_timeline(c, e, [gx, by + bh + 8.0, gw, graph_h], button);
            // Seeking goes by the music: until this map's plays, a click would move the last one.
            if !playing {
                self.graph_rect = None;
                self.play_rect = None;
                self.end_rect = None;
            }
            if self.bare {
                // Nothing behind it to cover it with: it fades in itself.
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
        // What's over the panel goes last, on the way out with a lane or without.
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
        // Bare, the notes run on under the tile's rounded end and come in out of its edge, not
        // out of the middle of it where the lane would be cut square.
        let notes_end = if self.bare {
            bare_notes_end(lane_end)
        } else {
            lane_end
        };
        let full_w = c.width;
        let start = c.shapes.len();
        c.width = (notes_end - bx) / k;
        game.view.kiai_effects = self.kiai_effects;
        // Never the black playfield here (a black box on the map's picture); plays keep it.
        crate::game::with_look(preview_look(crate::game::playfield_look()), || {
            game.draw_playfield(c, scroll_speed)
        });
        // Split, in the middle of its box (the band takes a share of its height).
        let centre = if split.is_some() {
            (bh - band_h * k) / 2.0
        } else {
            0.0
        };
        let oy = by - band_top * k + centre;
        c.transform_since(start, [0.0, 0.0], k, bx, oy);
        c.width = full_w;
        // Bare, the lane fits its round tile; its notes slide in from under the tile's edge (the
        // lane is clipped to it: faded in short of it, they seemed to appear in plain view).
        if self.bare {
            bare_lane_end(&mut c.shapes, start, bx, lane_x, notes_end, bh);
        }
        if button.is_some() {
            // Song select only (download previews have no fullscreen view). Only where it fits
            // the lane (narrow, it ran out past its left edge), shorter first.
            let right = if self.bare {
                lane_end - LANE_FADE[1] - 4.0
            } else {
                bx + bw - 6.0
            };
            // Right of the drum (the hit target's where it starts).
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
                // Split, in the room under the notes, clear of them.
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
                // Nothing dark to cover them with: the notes fade in themselves.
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
        // Bare, from the tile's left edge: the drum and its panel left of it are cut off.
        let clip_x = if self.bare { lane_x } else { bx };
        let clip = crate::layout::Area {
            x: (clip_x + c.left) / (full_w + 2.0 * c.left),
            y: by / c.height,
            w: (notes_end - clip_x) / (full_w + 2.0 * c.left),
            h: bh / c.height,
        };
        // Only the lane is clipped to the box, hard: notes with a clip of their own (a TJA
        // chart's #NOTESPAWN brings them in from above or below the lane) are cut to it too.
        c.clip_since(start, clip_x, by, notes_end - clip_x, bh);
        let end = c.shapes.len();
        if let Some((at, windows)) = tip {
            draw_hit_windows(c, at, windows);
        }
        Some((start..end, clip))
    }
}

/// Space between the stats in the details.
pub(super) const STAT_GAP: f32 = 10.0;

/// Split (song select's sections), how much of its box's height the lane's band takes at most,
/// in the middle of it: room above and under the big notes and the drum, and for the hint under
/// them.
pub(super) const SPLIT_LANE_FILL: f32 = 0.62;
/// Split, the density graph under the lane: its share of the section's room, between the bare
/// timeline's height and this much (tall enough to read its dense runs and peaks at a glance).
const SPLIT_GRAPH_SHARE: f32 = 0.28;
const SPLIT_GRAPH_MAX: f32 = 84.0;
/// Split, a .tko map whose playfield reaches past the lane: it is fitted whole into the box, its
/// notes never drawn smaller than this share of a plain map's (what's still out of reach then is
/// cut evenly at both ends).
pub(super) const SPLIT_REACH_MIN: f32 = 0.5;

/// The biggest size, from a tile's value size down to the body's, that `value` fits `room` at.
pub(super) fn fitting_size(value: &str, room: f32) -> f32 {
    use crate::style::text;
    [text::HEADING, 10.0, 9.0, text::BODY]
        .into_iter()
        .find(|&s| Canvas::text_width(s, value) <= room)
        .unwrap_or(text::BODY)
}

/// The biggest size from the body's down to the caption's that `value` fits `room` at (the
/// caption's when nothing does: a number is never cut).
pub(super) fn fit_size(value: &str, room: f32) -> f32 {
    use crate::style::text;
    [text::BODY, 7.0, text::CAPTION]
        .into_iter()
        .find(|&s| Canvas::text_width(s, value) <= room)
        .unwrap_or(text::CAPTION)
}

/// The details split into sections of their own (song select's right column in the main menu's
/// look): the details `head` tall at the top, the autoplay's lane in a box of its own lower down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Split {
    pub head: f32,
    /// The section the preview has: its top and height (the lane's box, the density graph and
    /// "Play from" under it). None: the section is the leaderboard's, and no lane is drawn.
    pub area: Option<[f32; 2]>,
}

/// Split, the preview's section laid out (`SplitLane::new`): the lane's box (its top and
/// height), the density graph's height under it, the lane's scale and how much of its reach
/// past the lane's band shows (`fit`, 1: all of it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SplitLane {
    pub lane: [f32; 2],
    pub graph_h: f32,
    pub k: f32,
    pub fit: f32,
}

impl SplitLane {
    /// The section `[top, h]` for a lane whose band is `band_h` tall and whose playfield reaches
    /// `reach_h` (a .tko map's moves; the band's own height on a plain map), drawn at most at
    /// `k_max` (the lane's scale at full size outside the sections). The graph takes its share,
    /// the box the rest: the band at most `SPLIT_LANE_FILL` of it, and a .tko map's whole reach
    /// in it, at no less than `SPLIT_REACH_MIN` of a plain map's scale. The scale is worked out
    /// once, from the box, so nothing is made smaller twice.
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

/// Split: the room over the lane in its section, and under the timeline for its times.
const SPLIT_PAD: f32 = 10.0;
const TIMELINE_UNDER: f32 = 12.0;

/// The label of the row of what a TJA course leaves out, said plainly as the other details are.
pub(super) fn left_out_label() -> &'static str {
    tr!("Not supported yet:", "未対応:", "Пока не поддерживается:")
}

/// `s` as up to `lines` lines of text `size` tall within `max_w`, broken at spaces (or mid-word
/// when a word alone is too long); what still doesn't fit ends the last line with "...".
pub(super) fn wrap(size: f32, max_w: f32, s: &str, lines: usize) -> Vec<String> {
    let max_w = max_w.max(Canvas::char_width(size) * 4.0);
    let mut out: Vec<String> = Vec::new();
    let mut rest = s;
    while !rest.is_empty() && out.len() < lines {
        // At least one character a line, however narrow.
        let fits = Canvas::fitting_prefix(size, max_w, rest)
            .max(rest.chars().next().map_or(0, char::len_utf8));
        if fits == rest.len() {
            out.push(rest.to_string());
            rest = "";
            break;
        }
        // Break after the last space that keeps the line within the width, else at the width.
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
