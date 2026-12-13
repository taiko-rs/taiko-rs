use std::time::Instant;

use super::clips::{self, FxAct};
use super::curves::SAct;
use super::keys::KAct;
use super::strip::STRIP;
use super::{
    BIG_R, Btn, Drag, FAKE_ROW, FAKE_SCALE, Keys, Modal, Mode, NOTE_R, RULER, TAIL_GRAB, View,
    fmt_time, inside, tools,
};
use crate::audio::Engine;
use crate::editor::chart::HitObject;
use crate::editor::state::Tool;
use crate::editor::timing;

impl View {
    // ---- the pointer ----

    /// The middle of the notes' lane.
    pub(super) fn lane_cy(&self) -> f32 {
        let [_, y, _, h] = self.layout.timeline;
        let top = y + RULER + STRIP;
        let bottom = self.fake_row().map_or(y + h, |r| r.0);
        top + (bottom - top) / 2.0
    }

    /// The fakes' row along the bottom of the lane (its top and bottom), in a `.tko` map with
    /// fakes.
    pub(super) fn fake_row(&self) -> Option<(f32, f32)> {
        // Only once the map has fakes (the first ones are made on Motion > Fakes), so a map
        // without any keeps the whole lane for its notes.
        if !self.ed.is_tko() || !self.ed.chart.objects.iter().any(|o| o.fake) {
            return None;
        }
        let [_, y, _, h] = self.layout.timeline;
        Some((y + h - 1.0 - FAKE_ROW, y + h - 1.0))
    }

    /// The middle of the fakes' row (of the lane, in a map without one).
    pub(super) fn fake_cy(&self) -> f32 {
        self.fake_row()
            .map_or_else(|| self.lane_cy(), |(a, b)| (a + b) / 2.0)
    }

    pub(super) fn in_fake_row(&self, y: f32) -> bool {
        self.fake_row().is_some_and(|(a, b)| y >= a && y <= b)
    }

    /// How big `o` is drawn.
    pub(super) fn radius_of(&self, o: &HitObject) -> f32 {
        let r = if o.big() { BIG_R } else { NOTE_R };
        if o.fake { r * FAKE_SCALE } else { r }
    }

    /// Which kinds a box over the lane from `y0` to `y1` takes: (notes, fakes), by the rows it
    /// covers.
    pub(super) fn box_kinds(&self, y0: f32, y1: f32) -> (bool, bool) {
        match self.fake_row() {
            None => (true, true),
            Some((top, _)) => (y0.min(y1) < top, y0.max(y1) >= top),
        }
    }

    /// The roll or swell whose tail (the right end of its body) is under the pointer: the end
    /// can be grabbed from a few pixels either side of it, selected or not. Where the head of
    /// another note is drawn, that note wins.
    pub(super) fn tail_at(&self, x: f32, y: f32) -> Option<u64> {
        let cy = self.lane_cy();
        let (t0, t1) = (self.t_at(x - BIG_R - 4.0), self.t_at(x + TAIL_GRAB));
        let first = self
            .ed
            .chart
            .objects
            .partition_point(|o| o.time < t0 - 60_000.0);
        let mut best: Option<(f32, u64)> = None;
        for o in &self.ed.chart.objects[first..] {
            if o.time > t1 {
                break;
            }
            if o.fake {
                continue;
            }
            let end = self.ed.end_of(o);
            let (ox, ex) = (self.note_x(o.time), self.note_x(end));
            let r = if o.big() { BIG_R } else { NOTE_R };
            let d = (x - ex).abs();
            // From a little inside the end to the right edge of the rounded cap drawn there.
            let reach = if x > ex { r * 0.8 + 2.0 } else { TAIL_GRAB };
            if ex > ox
                && d <= reach
                && (y - cy).abs() <= r + 2.0
                && x > ox + 2.0
                && best.is_none_or(|(bd, _)| d < bd)
            {
                best = Some((d, o.id));
            }
        }
        let id = best?;
        // A head drawn right over the tail (a note of its own) is what the pointer means.
        if let Some(h) = self.object_at_point(x, y)
            && h != id.1
            && self
                .ed
                .chart
                .object(h)
                .is_some_and(|o| (self.note_x(o.time) - x).abs() <= NOTE_R)
        {
            return None;
        }
        Some(id.1)
    }

    /// The note under the pointer: its head by the circle drawn, a roll or swell also along its
    /// body. Anywhere else in the lane is empty, which is what lets a box start between notes.
    pub(super) fn object_at_point(&self, x: f32, y: f32) -> Option<u64> {
        let (lane, fakes) = (self.lane_cy(), self.fake_cy());
        let (t0, t1) = (self.t_at(x - 20.0), self.t_at(x + 20.0));
        let first = self
            .ed
            .chart
            .objects
            .partition_point(|o| o.time < t0 - 60_000.0);
        let mut best: Option<(u8, f32, u64)> = None;
        for o in &self.ed.chart.objects[first..] {
            if o.time > t1 {
                break;
            }
            let end = self.ed.end_of(o);
            let r = self.radius_of(o) + 2.0;
            let cy = if o.fake { fakes } else { lane };
            let (ox, ex) = (self.note_x(o.time), self.note_x(end));
            let (dx, dy) = (x - ox, y - cy);
            let key = if dx * dx + dy * dy <= r * r {
                Some((0, dx * dx + dy * dy))
            } else if ex > ox && x >= ox && x <= ex && dy.abs() <= r * 0.8 {
                Some((1, dy * dy))
            } else {
                None
            };
            if let Some((kind, d)) = key
                && best.is_none_or(|(k, bd, _)| (kind, d) < (k, bd))
            {
                best = Some((kind, d, o.id));
            }
        }
        best.map(|b| b.2)
    }

    /// Keeps the view moving while a drag is held at the edge of the timeline (or past it), faster
    /// the further out the pointer is, and carries the drag along with it.
    pub(super) fn edge_scroll(&mut self, now: Instant) {
        let dt = self
            .last_tick
            .replace(now)
            .map_or(0.0, |p| now.duration_since(p).as_secs_f64().min(0.1));
        // The effect rows sit in the graph's place: a block dragged, resized, drawn or boxed
        // past their edge scrolls them too.
        let graph = matches!(
            self.drag,
            Drag::GBox { .. }
                | Drag::Lines { .. }
                | Drag::Brush { .. }
                | Drag::FxNew { .. }
                | Drag::FxMove { .. }
                | Drag::FxEdge { .. }
                | Drag::FxBox { .. }
        );
        if dt == 0.0
            || !(graph
                || matches!(
                    self.drag,
                    Drag::Box { .. }
                        | Drag::StripLines { .. }
                        | Drag::StripBox { .. }
                        | Drag::Move { .. }
                        | Drag::Resize { .. }
                        | Drag::Place { .. }
                        | Drag::Scrub
                ))
        {
            return;
        }
        let [l, _, w, _] = if graph {
            self.layout.graph
        } else {
            self.layout.timeline
        };
        let (mx, my) = self.mouse;
        let zone = 28.0;
        // A box selection speeds up the further past the edge the pointer goes (as in osu!'s
        // editor): slow at the border for fine control, many views a second well out, so a
        // long stretch is boxed in a second. Anything else keeps a steady pace.
        let boxing = matches!(
            self.drag,
            Drag::Box { .. } | Drag::StripBox { .. } | Drag::GBox { .. } | Drag::FxBox { .. }
        );
        let pace = |d: f32| {
            let d = d / zone;
            if !boxing {
                d.min(2.0)
            } else if d <= 1.0 {
                d
            } else {
                (d * d).min(16.0)
            }
        };
        let push = if mx < l + zone {
            -pace(l + zone - mx)
        } else if mx > l + w - zone {
            pace(mx - (l + w - zone))
        } else {
            return;
        };
        let span = self.timeline_w() as f64 * self.ms_per_px;
        let moved = (self.view_start + push as f64 * span * 0.75 * dt)
            .clamp(self.ed.clip_floor() - 1000.0, self.end_ms().max(1000.0));
        if moved == self.view_start {
            return;
        }
        self.view_start = moved;
        self.mouse_move(mx, my, self.held);
    }

    /// The modifier keys changed with the pointer still: a drag that reads them follows.
    pub fn keys_changed(&mut self, keys: Keys) {
        let shift = self.held.shift != keys.shift;
        self.held = keys;
        if shift {
            self.gizmo_keys_changed();
            if let Drag::PathPoint { .. } = self.drag {
                let (x, y) = self.mouse;
                self.path_drag(x, y, keys);
            }
        }
    }

    pub fn mouse_move(&mut self, x: f32, y: f32, keys: Keys) {
        if (x - self.mouse.0).abs() + (y - self.mouse.1).abs() > 0.5 {
            self.moved_at = Instant::now();
        }
        self.mouse = (x, y);
        self.held = keys;
        match self.drag {
            Drag::Scrub => {
                // The playhead stays on the timeline; held at an edge or past it, the view
                // scrolls on under it (`edge_scroll`), at a pace set by how far out the pointer is.
                let [l, _, w, _] = self.layout.timeline;
                let t = self.t_at(x.clamp(l, l + w));
                self.set_time(t);
            }
            Drag::Overview => {
                let t = self.overview_time(x);
                self.set_time(t);
            }
            Drag::TwScroll => self.tw_drag(y),
            Drag::Slide { from_x, start, .. } => {
                self.view_start = start - (x - from_x) as f64 * self.ms_per_px;
            }
            Drag::Box {
                from,
                down_x,
                moved,
                y0,
                ..
            } => {
                let to = self.t_at(x);
                self.drag = Drag::Box {
                    from,
                    to,
                    y0,
                    down_x,
                    moved: moved
                        || (x - down_x).abs() >= 3.0
                        || (to - from).abs() >= 3.0 * self.ms_per_px,
                    add: keys.shift,
                };
            }
            Drag::Move { anchor, grab, .. } => {
                let Some(now) = self.ed.chart.object(anchor).map(|o| o.time) else {
                    return;
                };
                let want = self.grid_or_free(self.t_at(x) - grab, keys);
                if self.ed.move_selected(want - now, true) {
                    self.mark_stale();
                }
            }
            Drag::Resize { id } => {
                let end = self.grid_or_free(self.t_at(x), keys);
                if self.ed.set_end(id, end, true) {
                    self.mark_stale();
                }
            }
            Drag::Place { .. } => {}
            Drag::StripLines { .. } => self.strip_drag(x, keys),
            Drag::StripBox {
                from,
                y0,
                down_x,
                moved,
                add,
                ..
            } => {
                let to = self.t_at(x);
                self.drag = Drag::StripBox {
                    from,
                    to,
                    y0,
                    down_x,
                    moved: moved || (x - down_x).abs() >= 3.0,
                    add,
                };
            }
            Drag::Lines { anchor } => self.line_drag(anchor, x, y, keys),
            Drag::GBox { from, .. } => self.drag = Drag::GBox { from, to: (x, y) },
            Drag::Brush { .. } => self.brush_move(x, y, keys),
            Drag::Handle { end } => self.handle_drag(end, y),
            Drag::Key { .. } | Drag::KBox { .. } => self.key_graph_drag(x, y),
            Drag::FxNew { .. } | Drag::FxMove { .. } | Drag::FxEdge { .. } | Drag::FxBox { .. } => {
                self.clip_rows_drag(x, y)
            }
            Drag::Node { .. } | Drag::Pan { .. } => self.node_drag(x, y),
            Drag::Gizmo { .. } => self.gizmo_drag(x, y),
            Drag::PathPoint { .. } => self.path_drag(x, y, keys),
            Drag::BeforeKey { .. } => self.before_drag(x, y),
            Drag::Wire { .. } | Drag::None => {}
        }
    }

    /// `t` on the grid, or just rounded to the millisecond while Shift is held.
    pub(super) fn grid_or_free(&self, t: f64, keys: Keys) -> f64 {
        if keys.shift {
            t.round()
        } else {
            self.ed.snapped(t)
        }
    }

    /// The time at `x` on the whole-song bar.
    pub(super) fn overview_time(&self, x: f32) -> f64 {
        let [ox, _, ow, _] = self.layout.overview;
        ((x - ox) / ow.max(1.0)).clamp(0.0, 1.0) as f64 * self.end_ms()
    }

    /// The pointer's shape: what a click here would do.
    pub fn cursor(&self) -> winit::window::CursorIcon {
        use winit::window::CursorIcon as I;
        let (x, y) = self.mouse;
        match self.drag {
            Drag::Move { .. }
            | Drag::StripLines { .. }
            | Drag::Slide { .. }
            | Drag::Node { .. }
            | Drag::Pan { .. } => {
                return I::Grabbing;
            }
            Drag::StripBox { .. } => return I::Crosshair,
            Drag::Resize { .. } | Drag::Scrub | Drag::Overview | Drag::FxEdge { .. } => {
                return I::EwResize;
            }
            Drag::FxMove { .. }
            | Drag::Gizmo { .. }
            | Drag::PathPoint { .. }
            | Drag::BeforeKey { .. } => {
                return I::Grabbing;
            }
            Drag::FxNew { .. } | Drag::FxBox { .. } | Drag::KBox { .. } => return I::Crosshair,
            Drag::Box { .. } | Drag::Place { .. } | Drag::Brush { .. } => return I::Crosshair,
            Drag::Handle { .. } => return I::NsResize,
            _ => {}
        }
        if self.modal.is_some() || self.tour.is_some() || self.sheet {
            return if self.buttons[self.modal_from.min(self.buttons.len())..]
                .iter()
                .any(|(r, _)| inside(*r, x, y))
            {
                I::Pointer
            } else {
                I::Default
            };
        }
        if self.buttons.iter().any(|(r, _)| inside(*r, x, y)) {
            return I::Pointer;
        }
        if self.node_mode() {
            return I::Default;
        }
        if let Some(icon) = self.clip_cursor(x, y) {
            return icon;
        }
        if inside(self.layout.overview, x, y) {
            return I::EwResize;
        }
        let tl = self.layout.timeline;
        if inside(tl, x, y) {
            if y < tl[1] + RULER {
                return I::EwResize;
            }
            if y < tl[1] + RULER + STRIP {
                return if self.strip_line_at(x, y).is_some() {
                    I::Grab
                } else {
                    I::Default
                };
            }
            if self.mode != Mode::Effects && self.tail_at(x, y).is_some() {
                return I::EwResize;
            }
            if self.object_at_point(x, y).is_some() {
                return I::Grab;
            }
            return match self.ed.tool {
                Tool::Select => I::Default,
                _ => I::Crosshair,
            };
        }
        I::Default
    }

    pub(super) fn graph_dot_near(&self, x: f32, y: f32) -> Option<u64> {
        let range = self.graph_range();
        self.ed
            .chart
            .timing
            .iter()
            .filter(|p| !p.is_red() || self.svt.volume_view)
            .filter(|p| {
                let (px, py) = (self.x_of(p.time), self.val_y(self.graph_val(p), range));
                (px - x).abs() <= 7.0 && (py - y).abs() <= 7.0
            })
            .min_by(|a, b| a.time.total_cmp(&b.time))
            .map(|p| p.id)
    }

    /// The button under (`x`, `y`) that can take a click now: while an overlay is up, only its own.
    pub(super) fn button_at(&self, x: f32, y: f32) -> Option<Btn> {
        let from = self.modal_from.min(self.buttons.len());
        self.buttons[from..]
            .iter()
            .rev()
            .find(|(r, _)| inside(*r, x, y))
            .map(|(_, b)| *b)
    }

    pub fn mouse_down(&mut self, x: f32, y: f32, keys: Keys, audio: Option<&Engine>) {
        self.land_seek();
        if (x - self.mouse.0).abs() + (y - self.mouse.1).abs() > 0.5 {
            self.moved_at = Instant::now();
        }
        self.mouse = (x, y);
        self.held = keys;
        // A number being typed counts once the click goes elsewhere, as if Enter was pressed.
        self.commit_typing();
        self.revert_armed = false;
        // A dropdown closes on any press; one that lists switches stays open for the next.
        let was = self.svt.drop.take();
        let fx_was = self.fx_drop.take();
        // The snap popover stays for its own buttons and for clicks on itself.
        let snap_hit = matches!(self.button_at(x, y), Some(Btn::Snap(_)));
        if !snap_hit && self.snap_pop.as_ref().is_some_and(|p| inside(p.rect, x, y)) {
            return;
        }
        let snap_was = if snap_hit {
            false
        } else {
            self.snap_pop.take().is_some()
        };
        // The session window closes on a press outside it (its button toggles it itself);
        // a press on it goes no further than it.
        let on_window = self.picking_mode && inside(self.session_win, x, y);
        let hit = self.button_at(x, y);
        if self.picking_mode && !on_window && !matches!(hit, Some(Btn::Collab(_))) {
            self.picking_mode = false;
        }
        if on_window && !matches!(hit, Some(Btn::Collab(_))) {
            return;
        }
        if let Some(b) = hit {
            self.press(b, keys, audio);
            match b {
                Btn::S(SAct::Hits | SAct::Snaps | SAct::Lines) => self.svt.drop = was,
                Btn::S(SAct::Drop(k)) if was.is_some_and(|d| d.0 == k) => self.svt.drop = None,
                Btn::Fx(FxAct::Menu(k)) if fx_was.is_some_and(|d| d.0 == k) => self.fx_drop = None,
                Btn::K(KAct::Ease) if fx_was.is_some_and(|d| d.0 == clips::KEY_EASE_DROP) => {
                    self.fx_drop = None
                }
                _ => {}
            }
            return;
        }
        // A click that hits nothing closes what's open (a menu, a dropdown) and goes no further.
        if self.menu.take().is_some()
            || self.n_pick.take().is_some()
            || snap_was
            || was.is_some()
            || fx_was.is_some()
        {
            return;
        }
        if self.modal_from > 0 {
            let [ox, oy, ow, oh] = self.overlay_rect;
            if self.sheet
                && self.modal.is_none()
                && self.tour.is_none()
                && !inside([ox, oy, ow, oh], x, y)
            {
                self.sheet = false;
            }
            return;
        }
        if inside(self.layout.overview, x, y) {
            self.drag = Drag::Overview;
            let t = self.overview_time(x);
            self.set_time(t);
            return;
        }
        if self.node_mode() {
            if inside(self.layout.strip, x, y) {
                self.drag = Drag::Scrub;
                let t = self.t_at(x);
                self.set_time(t);
            } else if inside(self.layout.nodes, x, y) {
                self.node_down(x, y);
            }
            return;
        }
        if self.path_down(x, y) || self.before_down(x, y, keys) || self.gizmo_down(x, y, keys) {
            return;
        }
        let tl = self.layout.timeline;
        if inside(tl, x, y) {
            self.timeline_down(x, y, keys);
        } else if inside(self.layout.graph, x, y) {
            self.graph_down(x, y, keys);
        }
    }

    /// The middle button pans the timeline.
    pub fn middle(&mut self, pressed: bool, x: f32, y: f32) {
        self.land_seek();
        self.mouse = (x, y);
        if pressed {
            if inside(self.layout.timeline, x, y) || inside(self.layout.graph, x, y) {
                self.drag = Drag::Slide {
                    from_x: x,
                    start: self.view_start,
                    left: false,
                };
            }
        } else if matches!(self.drag, Drag::Slide { .. }) {
            self.drag = Drag::None;
        }
    }

    /// Selects the note under a press and starts dragging it; a second press on it soon after
    /// puts the playhead there instead.
    pub(super) fn grab_object(&mut self, id: u64, t: f64, keys: Keys) {
        // In a stack of fakes with one of them picked, the press is on that one (the pointer
        // can't tell them apart): a click goes on to the next, a drag takes the picked one.
        let stack = self.fake_stack(id);
        let picked_in_stack = match self.ed.selection.iter().collect::<Vec<_>>()[..] {
            [only] if stack.contains(only) => Some(*only),
            _ => None,
        };
        let id = picked_in_stack.unwrap_or(id);
        let Some(o) = self.ed.chart.object(id).cloned() else {
            return;
        };
        let now = Instant::now();
        // A second click on a stack goes to the next fake, never seeks.
        let cycle = stack.len() > 1 && !keys.shift && picked_in_stack.is_some();
        if stack.len() < 2
            && let Some((at, last)) = self.last_click
            && last == id
            && now.duration_since(at).as_millis() < 400
        {
            self.last_click = None;
            self.stop(None);
            self.set_time(o.time);
            return;
        }
        self.last_click = Some((now, id));
        if keys.shift {
            self.ed.toggle(id);
        } else if !self.ed.selection.contains(&id) {
            self.ed.selection = [id].into();
        }
        self.select_line(None);
        self.drag = Drag::Move {
            anchor: id,
            grab: t - o.time,
            cycle,
            down_t: t,
        };
    }

    /// The fakes stacked on `id`'s millisecond, in the chart's order, when `id` is a fake (else
    /// none).
    pub(super) fn fake_stack(&self, id: u64) -> Vec<u64> {
        let Some(o) = self.ed.chart.object(id).filter(|o| o.fake) else {
            return Vec::new();
        };
        let objs = &self.ed.chart.objects;
        let from = objs.partition_point(|q| q.time < o.time);
        objs[from..]
            .iter()
            .take_while(|q| q.time == o.time)
            .filter(|q| q.fake)
            .map(|q| q.id)
            .collect()
    }

    /// Picks the fake after `id` in its stack (round), saying which it is.
    pub(super) fn pick_next_in_stack(&mut self, id: u64) {
        let stack = self.fake_stack(id);
        let Some(i) = stack.iter().position(|x| *x == id) else {
            return;
        };
        let next = stack[(i + 1) % stack.len()];
        self.ed.selection = [next].into();
        let at = self.ed.chart.object(next).map_or(0.0, |o| o.time);
        self.status = tr!(
            "fake {} of {} at {}: click again for the next",
            (i + 1) % stack.len() + 1,
            stack.len(),
            fmt_time(at)
        );
    }

    pub(super) fn timeline_down(&mut self, x: f32, y: f32, keys: Keys) {
        let tl = self.layout.timeline;
        let t = self.t_at(x);
        let strip = y < tl[1] + RULER + STRIP;
        if y < tl[1] + RULER {
            self.drag = Drag::Scrub;
            self.set_time(t);
            return;
        }
        if strip {
            return self.strip_down(x, y, keys);
        }
        // The tail of a roll or swell stretches it, whatever the tool and selection are.
        if !keys.ctrl
            && self.mode != Mode::Effects
            && let Some(id) = self.tail_at(x, y)
        {
            if !self.ed.selection.contains(&id) {
                self.ed.selection = [id].into();
            }
            self.select_line(None);
            self.drag = Drag::Resize { id };
            return;
        }
        // Ctrl drags a box whatever the tool is, and even starting on a note.
        if keys.ctrl {
            self.select_line(None);
            self.drag = Drag::Box {
                from: t,
                to: t,
                down_x: x,
                moved: false,
                add: keys.shift,
                y0: y,
            };
            return;
        }
        // On the Effects pages the timeline picks notes for groups, paths and clips; notes are
        // placed in Compose.
        let tool = if self.mode == Mode::Effects {
            Tool::Select
        } else {
            self.ed.tool
        };
        match tool {
            // In the fakes' row every click of the Note tool places one more, on a stack too: as
            // many fakes to a millisecond as wanted (the Select tool picks and drags them).
            Tool::Note if self.in_fake_row(y) => {
                let at = self.grid_or_free(t, keys);
                if self.ed.place_note(at, self.ed.kat, true).is_some() {
                    self.select_line(None);
                    self.mark_stale();
                    let n = self
                        .ed
                        .chart
                        .objects
                        .iter()
                        .filter(|o| o.fake && o.time == at)
                        .count();
                    if n > 1 {
                        self.status = tr!("{n} fakes at {}", fmt_time(at); n);
                    }
                } else {
                    self.status = tr!("fakes can't go before 0:00.000").into();
                }
            }
            Tool::Select | Tool::Note => {
                if let Some(id) = self.object_at_point(x, y) {
                    // The Note tool paints a placed note with the colour of the one in hand.
                    if tool == Tool::Note && !keys.shift && self.ed.recolour(id) {
                        self.ed.selection = [id].into();
                        self.select_line(None);
                        self.mark_stale();
                        self.status = tr!("note recoloured").into();
                        return;
                    }
                    self.grab_object(id, t, keys);
                } else if tool == Tool::Select && self.left_pan && !keys.shift {
                    self.select_line(None);
                    self.drag = Drag::Slide {
                        from_x: x,
                        start: self.view_start,
                        left: true,
                    };
                } else if tool == Tool::Select {
                    self.select_line(None);
                    self.drag = Drag::Box {
                        from: t,
                        to: t,
                        down_x: x,
                        moved: false,
                        add: keys.shift,
                        y0: y,
                    };
                } else {
                    let at = self.grid_or_free(t, keys);
                    if self.ed.place_hit(at, self.ed.kat).is_some() {
                        self.select_line(None);
                        self.mark_stale();
                    } else if at < 0.0 {
                        self.status = tr!("notes can't go before 0:00.000").into();
                    } else {
                        self.status = tr!("there is already a note at {}", fmt_time(at));
                    }
                }
            }
            Tool::Roll | Tool::Swell if self.in_fake_row(y) => {
                self.status = tr!(
                    "only dons and kats can be fakes: place them in this row with the Note tool"
                )
                .into();
            }
            Tool::Roll | Tool::Swell => {
                let at = self.grid_or_free(t, keys);
                let swell = tool == Tool::Swell;
                if let Some(start) = self.roll_start.take() {
                    self.finish_roll(start, at, swell);
                } else {
                    self.drag = Drag::Place {
                        start: at,
                        swell,
                        from_x: x,
                    };
                }
            }
        }
    }

    /// Makes the drumroll or denden from `start` to `end`, saying why if it can't be.
    pub(super) fn finish_roll(&mut self, start: f64, end: f64, swell: bool) {
        if end <= start {
            self.status = tr!("a drumroll needs to end after it starts").into();
            return;
        }
        let made = if swell {
            self.ed.place_swell(start, end)
        } else {
            self.ed.place_roll(start, end)
        };
        if made.is_some() {
            self.mark_stale();
        } else {
            self.status = tr!("there is already a note at {}", fmt_time(start));
        }
    }

    pub(super) fn graph_down(&mut self, x: f32, y: f32, keys: Keys) {
        if self.keyframe_mode() {
            return self.key_graph_down(x, y, keys);
        }
        if self.clip_mode() {
            return self.clip_rows_down(x, y, keys);
        }
        if self.mode != Mode::Timing {
            self.status = tr!("slider velocity is edited in Timing mode (F3)").into();
            return;
        }
        self.line_graph_down(x, y, keys);
    }

    pub fn mouse_up(&mut self, x: f32, y: f32, keys: Keys) {
        self.mouse = (x, y);
        let drag = std::mem::replace(&mut self.drag, Drag::None);
        match drag {
            Drag::Box {
                from, moved, y0, ..
            } => {
                if !moved {
                    // Only Ctrl starts a box on a note: Ctrl+click toggles that note.
                    if let Some(id) = self.object_at_point(self.x_of(from), y0) {
                        self.ed.toggle(id);
                    } else {
                        self.ed.select_none();
                        let t = self.ed.snapped(from);
                        self.set_time(t);
                    }
                } else {
                    let (real, fake) = self.box_kinds(y0, y);
                    self.ed
                        .select_range_of(from, self.t_at(x), keys.shift, real, fake);
                }
            }
            Drag::Place {
                start,
                swell,
                from_x,
                ..
            } => {
                let end = self.grid_or_free(self.t_at(x), keys);
                if (x - from_x).abs() < 4.0 {
                    // A click, not a drag: the end is the next click.
                    self.roll_start = Some(start);
                } else {
                    self.finish_roll(start, end, swell);
                }
            }
            Drag::Lines { .. } => {
                self.g_frozen = None;
                self.line_origin.clear();
                self.ed.end_drag();
                self.mark_stale();
                // A click on a dot of a curve (not a drag, no Shift) picks the whole curve.
                let (dx, dy) = (x - self.g_down.0, y - self.g_down.1);
                if dx.abs() < 3.0
                    && dy.abs() < 3.0
                    && !keys.shift
                    && let Some(i) = self.curve_near(x, y)
                {
                    self.press_svt(SAct::Pick(i));
                }
            }
            Drag::GBox { from, .. } => self.line_box_up(from, x, y, keys),
            Drag::StripLines { moved, .. } => self.strip_lines_up(moved),
            Drag::StripBox {
                from,
                to,
                y0,
                moved,
                add,
                ..
            } => self.strip_box_up(from, to, y0, y, moved, add),
            Drag::Brush { t0, v0, t1, v1 } => self.brush_up(t0, v0, t1, v1),
            Drag::Handle { .. } => self.handle_up(),
            Drag::Move {
                anchor,
                cycle: true,
                down_t,
                ..
            } if (self.x_of(down_t) - x).abs() < 3.0 => {
                self.ed.end_drag();
                self.pick_next_in_stack(anchor);
            }
            Drag::Key { .. } | Drag::KBox { .. } => self.key_graph_up(drag),
            Drag::Move { .. } | Drag::Resize { .. } => {
                self.k_frozen = None;
                self.ed.end_drag();
                self.mark_stale();
            }
            Drag::Node { .. } => self.ed.end_drag(),
            Drag::Gizmo { .. } | Drag::PathPoint { .. } | Drag::BeforeKey { .. } => {
                self.ed.end_drag();
                self.mark_stale();
            }
            Drag::FxNew { .. } | Drag::FxMove { .. } | Drag::FxEdge { .. } | Drag::FxBox { .. } => {
                self.clip_rows_up(drag, x, keys)
            }
            Drag::Wire { from } => self.wire_dropped(from, x, y),
            // A left click that didn't pan: as a click on empty space, the playhead goes there.
            Drag::Slide {
                from_x,
                start,
                left: true,
            } if (x - from_x).abs() < 4.0 => {
                self.view_start = start;
                self.ed.select_none();
                let t = self.ed.snapped(self.t_at(from_x));
                self.set_time(t);
            }
            Drag::Scrub
            | Drag::Overview
            | Drag::TwScroll
            | Drag::Slide { .. }
            | Drag::Pan { .. }
            | Drag::None => {}
        }
    }

    /// Right click: cancels a roll being drawn, else deletes what's under the pointer: on a
    /// selected note, the whole selection, as Backspace does.
    pub fn right_click(&mut self, x: f32, y: f32) {
        self.land_seek();
        if self.menu.take().is_some() || self.modal_from > 0 {
            return;
        }
        if self.node_mode() {
            if inside(self.layout.nodes, x, y) {
                self.node_right(x, y);
            }
            return;
        }
        if self.path_right(x, y) || self.before_right(x, y) {
            return;
        }
        if self.roll_start.take().is_some() || matches!(self.drag, Drag::Place { .. }) {
            self.drag = Drag::None;
            return;
        }
        if inside(self.layout.timeline, x, y) {
            if let Some(id) = self.object_at_point(x, y) {
                if !self.ed.selection.contains(&id) {
                    self.ed.selection = [id].into();
                }
                let n = self.ed.delete_selected();
                if n > 1 {
                    self.status = tr!("deleted {n}"; n);
                }
                self.mark_stale();
            }
        } else if self.keyframe_mode() {
            self.key_graph_right(x, y);
        } else if self.clip_mode() {
            self.clip_rows_right(x, y);
        } else if self.mode == Mode::Timing
            && inside(self.layout.graph, x, y)
            && let Some(id) = self.graph_dot_near(x, y)
        {
            self.delete_line(id);
        }
    }

    /// The wheel. False when it isn't the editor's: Alt+wheel away from the timeline and the
    /// graph is the game's volume, as in osu!, where Alt+wheel only zooms over the timeline.
    pub fn wheel(&mut self, notches: i32, keys: Keys) -> bool {
        let (mx, my) = self.mouse;
        if self.modal == Some(Modal::Manual) {
            self.manual_scroll(-notches * 3);
            return true;
        }
        if self.sheet || self.modal.is_some() || self.tour.is_some() {
            return !keys.alt;
        }
        // Over the session's panel the wheel scrolls its list, and nothing under it.
        if self.over_session_panel() {
            self.scroll_session_panel(notches);
            return true;
        }
        if self.windowed() && inside(self.layout.window, mx, my) {
            let n = notches.unsigned_abs() as usize * 3;
            self.tw_scroll = if notches > 0 {
                self.tw_scroll.saturating_sub(n)
            } else {
                self.tw_scroll + n
            };
            return true;
        }
        if self.node_mode() && inside(self.layout.nodes, mx, my) {
            self.node_zoom(notches);
            return true;
        }
        if self.wheel_clip_rows(notches, keys)
            || self.wheel_clips_page(notches)
            || self.wheel_motion_page(notches)
        {
            return true;
        }
        let over_time = inside(self.layout.timeline, mx, my) || inside(self.layout.graph, mx, my);
        if keys.alt && !keys.ctrl && !over_time {
            return false;
        }
        if keys.alt || keys.ctrl {
            self.land_seek();
        }
        if keys.ctrl && keys.alt {
            let tools = tools();
            let at = tools
                .iter()
                .position(|(_, _, t)| *t == self.ed.tool)
                .unwrap_or(0) as i32;
            let next = (at - notches.signum()).rem_euclid(tools.len() as i32) as usize;
            self.ed.tool = tools[next].2;
            self.roll_start = None;
        } else if keys.alt {
            self.zoom(if notches > 0 { 0.8 } else { 1.25 }, mx);
        } else if keys.ctrl {
            self.step_snap(notches.signum());
        } else {
            let per = if keys.shift { 4 } else { 1 };
            // Notches in quick succession go on from where the last one is gliding to.
            let mut t = self.seek_to.unwrap_or(self.ed.time);
            if self.playing.is_some()
                && notches > 0
                && let Some((target, at)) = self.wheel_chain
                && let Some(base) = wheel_base(
                    target,
                    at.elapsed().as_secs_f64() * 1000.0,
                    self.speed(),
                    self.ed.time,
                )
            {
                t = base;
            }
            let view = self.view_to.unwrap_or(self.view_start);
            let w = self.timeline_w() as f64 * self.ms_per_px;
            if t < view || t > view + w * 0.96 {
                // The view was panned away from the playhead: go on from what's on screen.
                // Stepping from the playhead would throw the view back to it, and a block
                // being drawn would stretch all the way there.
                t = self.ed.snapped(view + w * 0.3);
            }
            for _ in 0..(notches.unsigned_abs().min(20) * per) {
                t = timing::step(&self.ed.chart.timing, t, notches < 0, self.ed.snap);
            }
            self.seek_smoothly(t);
            self.wheel_chain = self
                .playing
                .is_some()
                .then(|| (t.max(0.0).round(), Instant::now()));
        }
        true
    }

    pub(super) fn step_snap(&mut self, dir: i32) {
        self.ed.snap = crate::editor::snaps::step(&self.snap_list(), self.ed.snap, dir);
    }
}

/// How long a wheel notch while playing still counts as part of the same scroll.
const WHEEL_CHAIN_MS: f64 = 600.0;

/// Where a wheel notch while playing steps from. Playback keeps moving between notches, so
/// stepping from the playhead would give back what the music has carried it forward by (one
/// snap back, a notch or two later it is level again: you'd have to fight it). A notch soon after
/// the last one goes on from the place that one sent the playhead to (`target`), as long as the
/// playhead is still where playback from there would have it (`now`): not clicked or dragged
/// elsewhere meanwhile. `age_ms` is the time since that notch, `speed` the playback rate.
pub(super) fn wheel_base(target: f64, age_ms: f64, speed: f64, now: f64) -> Option<f64> {
    let expected = target + age_ms * speed;
    (age_ms <= WHEEL_CHAIN_MS && (now - expected).abs() <= 50.0).then_some(target)
}
