use super::cmd::Cmd;
use super::curves;
use super::look::{self, Look};
use super::strip::STRIP;
use super::{
    BIG_R, Btn, DON, Drag, FAKE_SCALE, GREEN_LINE, KAT, Layout, MARK_COL, Mode, NOTE_R,
    PREVIEW_COL, RED_LINE, ROLL, RULER, SWELL, View, fmt_time, inside, tools,
};
use crate::beatmap::OSU_TIMING_MS;
use crate::editor::chart::{HitObject, Taiko};
use crate::editor::state::Tool;
use crate::editor::timing;
use crate::hit::Canvas;
use crate::render::{accent, rgba};
use crate::video::FRAME_VW;

impl View {
    pub fn draw(&mut self, c: &mut Canvas, scroll_speed: f64, autoplay: crate::autoplay::Settings) {
        self.width = c.width;
        self.layout = Layout::new(c.width, self.mode, self.windowed());
        self.buttons.clear();
        self.tips.clear();
        self.svt.live = false;
        self.modal_from = 0;
        self.refresh_game();
        self.sync_game(autoplay);
        self.keep_to_followed();
        if self.windowed() {
            self.draw_palette(c);
            self.draw_timeline(c);
            self.draw_timing_window(c);
        } else if self.node_mode() {
            self.draw_preview(c, scroll_speed);
            self.draw_gimmicks(c);
            self.draw_node_strip(c);
            self.draw_node_canvas(c);
        } else {
            self.draw_preview(c, scroll_speed);
            self.draw_gizmo(c);
            self.draw_path_gizmo(c);
            match self.mode {
                Mode::Compose => self.draw_compose_panel(c),
                Mode::Timing => self.draw_timing_panel(c),
                Mode::Gimmicks | Mode::Effects => self.draw_gimmicks(c),
            }
            self.draw_palette(c);
            self.draw_timeline(c);
            self.draw_graph(c);
        }
        self.draw_overview(c);
        self.draw_status(c);
        self.draw_modebar(c);
        self.draw_menubar(c);
        self.draw_overlays(c);
    }

    pub(super) fn button(&mut self, c: &mut Canvas, r: [f32; 4], label: &str, b: Btn, on: bool) {
        self.styled(c, r, label, b, on, look::look_of(b));
    }

    pub(super) fn row(
        &mut self,
        c: &mut Canvas,
        mut x: f32,
        y: f32,
        items: &[(String, Btn, bool)],
    ) -> f32 {
        for (k, (label, b, on)) in items.iter().enumerate() {
            let l = look::look_of(*b);
            let w = look::width(l, label);
            self.styled(c, [x, y, w, 16.0], label, *b, *on, l);
            let next = items.get(k + 1).map_or(Look::Plain, |n| look::look_of(n.1));
            x += w + look::gap(l, next);
        }
        x
    }

    pub(super) fn wrap_row(
        &mut self,
        c: &mut Canvas,
        x0: f32,
        mut y: f32,
        w: f32,
        items: &[(String, Btn, bool)],
    ) -> f32 {
        let mut x = x0;
        for (k, (label, b, on)) in items.iter().enumerate() {
            let l = look::look_of(*b);
            let bw = look::width(l, label);
            if x > x0 && x + bw > x0 + w {
                x = x0;
                y += 19.0;
            }
            self.styled(c, [x, y, bw, 16.0], label, *b, *on, l);
            let next = items.get(k + 1).map_or(Look::Plain, |n| look::look_of(n.1));
            x += bw + look::gap(l, next);
        }
        y + 19.0
    }

    pub(super) fn draw_preview(&mut self, c: &mut Canvas, _scroll_speed: f64) {
        let [fx, fy, fw, fh] = self.layout.preview;
        c.rect(fx, fy, fw, fh, rgba(0x0c0c12, 0.7));
        if let Some(g) = &mut self.game {
            let start = c.shapes.len();
            let full = c.width;
            c.width = FRAME_VW;
            // Editor preview shows the chart's own SV without the player's scroll_speed setting.
            g.draw_playfield(c, 1.0);
            c.width = full;
            // Transform clip rects (such as glitch slices) along with the playfield shapes.
            c.transform_since(start, [0.0, 0.0], fw / FRAME_VW, fx, fy);
            c.clip_since(start, fx, fy, fw, fh);
        } else {
            let why = match &self.game_err {
                Some(e) => e.clone(),
                None => tr!("loading...").to_string(),
            };
            c.text_centered(
                fx + fw / 2.0,
                fy + fh / 2.0 - 4.0,
                8.0,
                rgba(0x9a9ab0, 1.0),
                &Canvas::fit(8.0, fw - 16.0, &why),
            );
        }
        c.round_rect(
            [fx, fy],
            [fw, fh],
            2.0,
            rgba(0, 0.0),
            rgba(0x3a3a4e, 1.0),
            1.0,
        );
    }

    pub(super) fn first_selected_time(&self) -> Option<f64> {
        self.selected_objects()
            .iter()
            .map(|o| o.time)
            .min_by(f64::total_cmp)
    }

    pub(super) fn selected_objects(&self) -> Vec<&HitObject> {
        self.ed
            .chart
            .objects
            .iter()
            .filter(|o| self.ed.selection.contains(&o.id))
            .collect()
    }

    pub(super) fn grid(&self) -> Vec<(f64, u8)> {
        timing::grid_lines(
            &self.ed.chart.timing,
            self.view_start,
            self.view_end(),
            self.ed.snap,
            self.ms_per_px,
        )
    }

    pub(super) fn draw_palette(&mut self, c: &mut Canvas) {
        let [x, y, w, h] = self.layout.palette;
        c.round_rect(
            [x, y],
            [w, h],
            3.0,
            rgba(0x15151d, 0.95),
            rgba(0x2c2c3c, 1.0),
            1.0,
        );
        let tools = tools();
        let bh = (h - 4.0) / tools.len() as f32;
        for (i, (key, name, tool)) in tools.iter().enumerate() {
            let r = [x + 2.0, y + 2.0 + i as f32 * bh, w - 4.0, bh - 2.0];
            let on = self.ed.tool == *tool;
            let hover = c.hovered(r[0], r[1], r[2], r[3]);
            c.round_rect(
                [r[0], r[1]],
                [r[2], r[3]],
                3.0,
                rgba(
                    if on {
                        0x4a221b
                    } else if hover {
                        0x34344a
                    } else {
                        0x1d1d28
                    },
                    1.0,
                ),
                rgba(if on { accent() } else { 0x3a3a4e }, 1.0),
                1.0,
            );
            let tall = r[3] >= 26.0;
            c.text_centered(
                r[0] + r[2] / 2.0,
                r[1] + if tall { 4.0 } else { (r[3] - 8.0) / 2.0 },
                8.0,
                rgba(0xffffff, 1.0),
                key,
            );
            if tall {
                c.text_centered(
                    r[0] + r[2] / 2.0,
                    r[1] + r[3] - 10.0,
                    5.0,
                    rgba(0xb0b0c4, 1.0),
                    name,
                );
            }
            self.buttons.push((r, Btn::C(Cmd::Tool(*tool))));
        }
    }

    pub(super) fn draw_timeline(&mut self, c: &mut Canvas) {
        let [x, y, w, h] = self.layout.timeline;
        c.round_rect(
            [x, y],
            [w, h],
            3.0,
            rgba(0x101016, 0.97),
            rgba(0x2c2c3c, 1.0),
            1.0,
        );
        let start = c.shapes.len();
        let (from, to) = (self.view_start, self.view_end());
        let lane_top = y + RULER + STRIP;
        let cy = self.lane_cy();
        let fcy = self.fake_cy();
        if let (Some(wave), true) = (&self.wave, self.wave_on) {
            wave.draw(
                c,
                [x + 1.0, lane_top + 2.0, w - 2.0, y + h - lane_top - 4.0],
                from + OSU_TIMING_MS,
                to + OSU_TIMING_MS,
                0.55,
            );
        }
        if let Some((ft, fb)) = self.fake_row() {
            c.rect(x + 1.0, ft, w - 2.0, fb - ft, rgba(0x1c1428, 0.55));
            c.rect(x + 1.0, ft, w - 2.0, 1.0, rgba(0x8a5cc4, 0.45));
            c.text(x + 4.0, ft + 2.0, 5.0, rgba(0xb48ae0, 0.75), tr!("FAKES"));
        }
        c.rect(x + 1.0, y + 1.0, w - 2.0, RULER - 1.0, rgba(0x1a1a26, 1.0));
        let pts = &self.ed.chart.timing;
        let first = pts.partition_point(|p| p.time <= from).saturating_sub(1);
        let mut kiai_from: Option<f64> = None;
        let mut spans: Vec<(f64, f64)> = Vec::new();
        for (i, p) in pts.iter().enumerate().skip(first) {
            if p.time > to && kiai_from.is_none() {
                break;
            }
            match (p.kiai(), kiai_from) {
                (true, None) => {
                    kiai_from = Some(p.time.max(if i == first { from } else { p.time }))
                }
                (false, Some(s)) => {
                    spans.push((s, p.time));
                    kiai_from = None;
                }
                _ => {}
            }
            if p.time > to {
                break;
            }
        }
        if let Some(s) = kiai_from {
            spans.push((s, to));
        }
        for (s, e) in spans {
            let (sx, ex) = (self.x_of(s).max(x), self.x_of(e).min(x + w));
            if ex > sx {
                c.rect(
                    sx,
                    y + RULER,
                    ex - sx,
                    h - RULER - 1.0,
                    rgba(0xFFAA00, 0.09),
                );
            }
        }
        for (t, kind) in self.grid() {
            let gx = self.x_of(t);
            let (alpha, top) = match kind {
                2 => (0.6, y + RULER - 8.0),
                1 => (0.32, y + RULER - 4.0),
                _ => (0.13, lane_top),
            };
            // Offset -0.5 to center 1px gridlines on the same x as notes.
            c.rect(gx - 0.5, top, 1.0, y + h - top - 1.0, rgba(0xffffff, alpha));
        }
        let label_every = {
            let mut e = 1000.0;
            while e / self.ms_per_px < 90.0 {
                e *= 2.0;
            }
            e
        };
        let mut lt = (from / label_every).ceil() * label_every;
        while lt < to {
            let lx = self.x_of(lt);
            c.rect(lx, y + 1.0, 1.0, 5.0, rgba(0xffffff, 0.5));
            c.text(lx + 3.0, y + 3.0, 5.5, rgba(0x9a9ab0, 1.0), &fmt_time(lt));
            lt += label_every;
        }
        self.draw_strip(c);
        for b in &self.ed.bookmarks {
            if *b < from || *b > to {
                continue;
            }
            let bx = self.x_of(*b);
            c.rect(
                bx - 0.5,
                lane_top,
                1.0,
                y + h - lane_top - 1.0,
                rgba(0x4f9dff, 0.5),
            );
            c.rect(bx - 0.5, y + 1.0, 6.0, 5.0, rgba(0x4f9dff, 1.0));
        }
        if let Some(p) = self.ed.preview_time().filter(|p| *p >= from && *p <= to) {
            let px = self.x_of(p);
            c.rect(
                px - 0.5,
                lane_top,
                1.0,
                y + h - lane_top - 1.0,
                rgba(PREVIEW_COL, 0.6),
            );
            c.rect(px - 0.5, y + 1.0, 8.0, 7.0, rgba(PREVIEW_COL, 1.0));
            c.text(px + 1.5, y + 2.0, 5.5, rgba(0x0b1a10, 1.0), "P");
        }
        let marks: Vec<f64> = self
            .ed
            .gimmick()
            .map_or_else(Vec::new, |g| g.marks.iter().map(|m| m.time).collect());
        for (i, m) in marks.iter().enumerate() {
            if *m < from || *m > to {
                continue;
            }
            let mx = self.x_of(*m);
            c.rect(
                mx - 0.5,
                lane_top,
                1.0,
                y + h - lane_top - 1.0,
                rgba(MARK_COL, 0.6),
            );
            c.rect(mx - 0.5, y + 1.0, 14.0, 7.0, rgba(MARK_COL, 1.0));
            c.text(
                mx + 2.0,
                y + 1.5,
                5.5,
                rgba(0xffffff, 1.0),
                &format!("{}", i + 1),
            );
        }
        let objs = &self.ed.chart.objects;
        let first = objs.partition_point(|o| o.time < from - 60_000.0);
        let hovered = if inside(self.layout.timeline, self.mouse.0, self.mouse.1)
            && self.mouse.1 > lane_top - 16.0
            && matches!(self.drag, Drag::None)
        {
            self.object_at_point(self.mouse.0, self.mouse.1)
        } else {
            None
        };
        let boxed = match self.drag {
            Drag::Box {
                from,
                to,
                moved: true,
                add,
                y0,
                ..
            } => {
                let (real, fake) = self.box_kinds(y0, self.mouse.1);
                Some((from.min(to), from.max(to), add, real, fake))
            }
            _ => None,
        };
        let tail_hot = match self.drag {
            Drag::Resize { id } => Some(id),
            Drag::None if self.mode != Mode::Effects && self.playing.is_none() => {
                self.tail_at(self.mouse.0, self.mouse.1)
            }
            _ => None,
        };
        let gimmick = self.ed.gimmick();
        let mut stacks: std::collections::HashMap<i64, Vec<u64>> = std::collections::HashMap::new();
        for o in objs[first..]
            .iter()
            .take_while(|o| o.time <= to + 40.0 * self.ms_per_px)
            .filter(|o| o.fake)
        {
            stacks.entry(o.time as i64).or_default().push(o.id);
        }
        let mut counted: std::collections::HashSet<i64> = std::collections::HashSet::new();
        for o in &objs[first..] {
            if o.time > to + 40.0 * self.ms_per_px {
                break;
            }
            let end = self.ed.end_of(o);
            if end < from - 20.0 * self.ms_per_px {
                continue;
            }
            let (ox, ex) = (self.note_x(o.time), self.note_x(end));
            let selected = match boxed {
                Some((a, b, add, real, fake)) => {
                    (o.time >= a && o.time <= b && if o.fake { fake } else { real })
                        || (add && self.ed.selection.contains(&o.id))
                }
                None => self.ed.selection.contains(&o.id),
            };
            let cy = if o.fake { fcy } else { cy };
            let r = self.radius_of(o);
            let outline = if selected {
                rgba(0xffffff, 1.0)
            } else if hovered == Some(o.id) {
                rgba(0xffe9a8, 1.0)
            } else {
                rgba(0x000000, 0.8)
            };
            let lw = if selected || hovered == Some(o.id) {
                2.0
            } else {
                1.0
            };
            match o.taiko() {
                Taiko::Roll | Taiko::Swell if ex > ox => {
                    let col = if o.taiko() == Taiko::Roll {
                        ROLL
                    } else {
                        SWELL
                    };
                    c.capsule([ox, ex], cy, r * 0.8, rgba(col, 0.9), outline, lw);
                    c.circle(ox, cy, r, rgba(col, 1.0), outline, lw);
                    let grabbed = tail_hot == Some(o.id);
                    let (w, a) = if grabbed {
                        (5.0, 1.0)
                    } else if selected {
                        (3.0, 0.9)
                    } else {
                        (2.0, 0.35)
                    };
                    let col = if grabbed { 0xffe9a8 } else { 0xffffff };
                    c.rect(ex - w / 2.0, cy - r * 0.8, w, r * 1.6, rgba(col, a));
                }
                _ if o.fake => {
                    let col = if o.taiko() == Taiko::Kat { KAT } else { DON };
                    c.circle(ox, cy, r, rgba(col, 0.25), outline, lw);
                    c.ring(ox, cy, r - 1.5, rgba(col, 1.0), 1.5);
                    c.text_centered(ox, cy - 2.5, 5.0, rgba(0xffffff, 0.9), "F");
                    let key = o.time as i64;
                    if let Some(list) = stacks.get(&key)
                        && list.len() > 1
                        && counted.insert(key)
                    {
                        let picked = list.iter().position(|id| self.ed.selection.contains(id));
                        let label = match picked {
                            Some(i) => format!("{}/{}", i + 1, list.len()),
                            None => format!("x{}", list.len()),
                        };
                        c.text(ox + r + 1.0, cy - r - 1.0, 5.0, rgba(0xe0c8ff, 1.0), &label);
                    }
                }
                _ => {
                    let col = if o.taiko() == Taiko::Kat { KAT } else { DON };
                    c.circle(ox, cy, r, rgba(col, 1.0), outline, lw);
                }
            }
            if gimmick.is_some_and(|g| g.is_above(o.time)) {
                c.circle(
                    ox,
                    cy - r - 4.0,
                    2.2,
                    rgba(0xffffff, 1.0),
                    rgba(0x000000, 0.8),
                    1.0,
                );
            }
        }
        let (mx, my) = self.mouse;
        let in_lane = inside(self.layout.timeline, mx, my) && my > y + RULER + STRIP;
        let fake_ghost = self.in_fake_row(my);
        if in_lane
            && self.playing.is_none()
            && tail_hot.is_none()
            && matches!(self.drag, Drag::None | Drag::Place { .. })
        {
            let at = self.ed.snapped(self.t_at(mx));
            let gx = self.note_x(at);
            match self.ed.tool {
                Tool::Note => {
                    let r = if self.ed.big { BIG_R } else { NOTE_R };
                    let (cy, r) = if fake_ghost {
                        (fcy, r * FAKE_SCALE)
                    } else {
                        (cy, r)
                    };
                    c.rect(
                        gx - 0.5,
                        lane_top,
                        1.0,
                        y + h - lane_top - 1.0,
                        rgba(0xffffff, 0.22),
                    );
                    c.circle(
                        gx,
                        cy,
                        r,
                        rgba(if self.ed.kat { KAT } else { DON }, 0.4),
                        rgba(0xffffff, 0.6),
                        1.0,
                    );
                    if fake_ghost {
                        c.text_centered(gx, cy - 2.5, 5.0, rgba(0xffffff, 0.8), "F");
                    }
                    c.text(
                        gx + r + 3.0,
                        cy - r - 8.0,
                        5.5,
                        rgba(0xffffff, 0.8),
                        &fmt_time(at),
                    );
                }
                Tool::Roll | Tool::Swell if !fake_ghost => {
                    c.rect(
                        gx - 0.5,
                        lane_top,
                        1.0,
                        y + h - lane_top - 1.0,
                        rgba(0xffffff, 0.4),
                    );
                    c.text(
                        gx + 4.0,
                        cy - NOTE_R - 8.0,
                        5.5,
                        rgba(0xffffff, 0.8),
                        &fmt_time(at),
                    );
                }
                Tool::Roll | Tool::Swell | Tool::Select => {}
            }
        }
        if let Drag::Box {
            from,
            to,
            moved: true,
            y0,
            ..
        } = self.drag
        {
            let (xa, xb) = (self.x_of(from), self.x_of(to));
            let (a, b) = (xa.min(xb).max(x), xa.max(xb).min(x + w));
            let (real, fake) = self.box_kinds(y0, self.mouse.1);
            let split = self.fake_row().map_or(y + h - 1.0, |r| r.0);
            let top = if real { lane_top } else { split };
            let bottom = if fake { y + h - 1.0 } else { split };
            c.rect(a, top, b - a, bottom - top, rgba(accent(), 0.18));
            c.round_rect(
                [a, top],
                [b - a, bottom - top],
                0.0,
                rgba(0, 0.0),
                rgba(accent(), 0.8),
                1.0,
            );
        }
        if let Some((start, swell)) = self.placing() {
            let to = self.ed.snapped(self.t_at(self.mouse.0)).max(start);
            let (a, b) = (self.x_of(start), self.x_of(to));
            let col = if swell { SWELL } else { ROLL };
            c.capsule([a, b], cy, 9.0, rgba(col, 0.55), rgba(0xffffff, 0.9), 1.0);
            c.circle(a, cy, NOTE_R, rgba(col, 0.9), rgba(0xffffff, 0.9), 1.0);
            let beats = (to - start) / timing::beat_length_at(&self.ed.chart.timing, start);
            c.text(
                b + 6.0,
                cy - NOTE_R - 8.0,
                5.5,
                rgba(0xffffff, 0.9),
                &tr!("{} ({beats:.2} beats)", fmt_time(to); beats),
            );
        }
        self.draw_group_on_timeline(c, x, y + h);
        self.draw_collab_timeline(c, [x, y, w, h], cy);
        let px = self.x_of(self.ed.time);
        c.rect(px - 0.75, y + 1.0, 1.5, h - 2.0, rgba(0xffffff, 1.0));
        self.draw_rights_card(c, [x, y, w, h]);
        c.clip_since(start, x, y, w, h);
        self.tips.push((
            [x, y, w, RULER],
            tr!(
                "The ruler\nClick or drag to move the playhead; drag past an edge to scroll on. Alt+wheel zooms, the middle button pans."
            )
            .to_string(),
        ));
    }

    pub(super) fn placing(&self) -> Option<(f64, bool)> {
        match self.drag {
            Drag::Place { start, swell, .. } => Some((start, swell)),
            _ => self.roll_start.map(|s| (s, self.ed.tool == Tool::Swell)),
        }
    }

    pub(super) fn graph_range(&self) -> (f64, f64) {
        if let Some(r) = self.g_frozen {
            return r;
        }
        let pts = &self.ed.chart.timing;
        let first = pts
            .partition_point(|p| p.time < self.view_start)
            .saturating_sub(1);
        let (mut lo, mut hi) = (0.5f64, 2.0f64);
        for p in pts[first..]
            .iter()
            .take_while(|p| p.time <= self.view_end())
        {
            let v = p.sv();
            if v.is_finite() && v > 0.0 {
                lo = lo.min(v);
                hi = hi.max(v);
            }
        }
        (lo / 1.15, hi * 1.15)
    }

    pub(in crate::editor) fn plot(&self) -> (f32, f32) {
        let [_, y, _, h] = self.layout.graph;
        (y + h - 4.0, h - 22.0)
    }

    pub(super) fn sv_y(&self, sv: f64, range: (f64, f64)) -> f32 {
        let (bottom, span) = self.plot();
        let f = (sv.max(1e-3).ln() - range.0.ln()) / (range.1.ln() - range.0.ln());
        bottom - (f.clamp(0.0, 1.0) as f32) * span
    }

    pub(super) fn y_sv(&self, py: f32, range: (f64, f64)) -> f64 {
        let (bottom, span) = self.plot();
        let f = ((bottom - py) / span).clamp(0.0, 1.0) as f64;
        (range.0.ln() + f * (range.1.ln() - range.0.ln())).exp()
    }

    pub(super) fn draw_graph(&mut self, c: &mut Canvas) {
        if self.keyframe_mode() {
            return self.draw_key_graph(c);
        }
        if self.clip_mode() {
            return self.draw_clip_rows(c);
        }
        let [x, y, w, h] = self.layout.graph;
        c.round_rect(
            [x, y],
            [w, h],
            3.0,
            rgba(0x101016, 0.95),
            rgba(0x2a2a38, 1.0),
            1.0,
        );
        let start = c.shapes.len();
        let range = self.graph_range();
        let volume = self.svt.volume_view;
        let line_col = if volume {
            curves::VOLUME_COL
        } else {
            GREEN_LINE
        };
        let marks: &[f64] = if volume {
            &[25.0, 50.0, 75.0]
        } else {
            &[0.5, 1.0, 2.0, 4.0]
        };
        for &v in marks {
            if volume || (v > range.0 && v < range.1) {
                let ly = self.val_y(v, range);
                c.rect(
                    x + 1.0,
                    ly,
                    w - 2.0,
                    1.0,
                    rgba(0xffffff, if v == 1.0 { 0.22 } else { 0.08 }),
                );
                let label = if volume {
                    format!("{v}")
                } else {
                    format!("x{v}")
                };
                c.text(x + 3.0, ly - 8.0, 6.0, rgba(0x6a6a80, 1.0), &label);
            }
        }
        let (from, to) = (self.view_start, self.view_end());
        let pts = &self.ed.chart.timing;
        let first = pts.partition_point(|p| p.time <= from).saturating_sub(1);
        let mut prev_x = x;
        let mut prev_sv = self.val_at(from);
        for p in pts[first..].iter().filter(|p| p.time > from) {
            if p.time > to {
                break;
            }
            let px = self.x_of(p.time);
            let (ya, yb) = (
                self.val_y(prev_sv, range),
                self.val_y(self.graph_val(p), range),
            );
            c.rect(
                prev_x,
                ya - 0.5,
                (px - prev_x).max(1.0),
                1.5,
                rgba(line_col, 0.9),
            );
            c.rect(
                px - 0.5,
                ya.min(yb),
                1.5,
                (ya - yb).abs().max(1.0),
                rgba(line_col, 0.5),
            );
            prev_x = px;
            prev_sv = self.graph_val(p);
        }
        let ya = self.val_y(prev_sv, range);
        c.rect(
            prev_x,
            ya - 0.5,
            (x + w - prev_x).max(1.0),
            1.5,
            rgba(line_col, 0.9),
        );
        let picked: std::collections::HashSet<u64> = self.selected_lines().into_iter().collect();
        for p in pts[first..].iter().take_while(|p| p.time <= to) {
            if p.time < from {
                continue;
            }
            let px = self.x_of(p.time);
            if p.is_red() {
                c.rect(px - 0.5, y + 1.0, 1.0, h - 2.0, rgba(RED_LINE, 0.55));
            }
            if !p.is_red() || volume {
                let on = picked.contains(&p.id);
                let base = if p.is_red() { RED_LINE } else { line_col };
                c.circle(
                    px,
                    self.val_y(self.graph_val(p), range),
                    if on { 4.5 } else { 3.5 },
                    rgba(if on { 0xffffff } else { base }, 1.0),
                    rgba(0x000000, 0.8),
                    1.0,
                );
            }
        }
        self.draw_curve_layer(c, range);
        self.draw_svt_ghost(c, range);
        let px = self.x_of(self.ed.time);
        c.rect(px - 0.75, y + 1.0, 1.5, h - 2.0, rgba(0xffffff, 0.8));
        c.clip_since(start, x, y, w, h);
        self.draw_line_selection(c);
        let hint = if self.mode == Mode::Timing && self.svt.brush {
            tr!("Brush: drag from where the curve starts to where it ends   Shift: free time")
        } else if self.mode == Mode::Timing && volume {
            tr!(
                "Volume   double click: add a line   drag a dot: change it   drag a box: select several   right click: delete"
            )
        } else if self.mode == Mode::Timing {
            tr!(
                "Slider velocity   double click: add a line   drag a dot: change it (Alt: add)   drag a box: select   click a curve: edit it"
            )
        } else {
            tr!("Slider velocity (read only here: edit it in Timing mode, F3)")
        };
        let reserve = if self.mode == Mode::Timing {
            140.0
        } else {
            0.0
        };
        c.text(
            x + w - 6.0 - reserve - Canvas::text_width(6.0, hint),
            y + 3.0,
            6.0,
            rgba(0x6a6a80, 1.0),
            hint,
        );
        self.draw_graph_corner(c);
    }
}
