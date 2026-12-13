use super::clips::pose_mut;
use super::{Drag, Keys, Mode, View, draw_preview_hint, inside};
use crate::editor::keyframes::Subject;
use crate::game::{HIT_X, LANE_Y};
use crate::hit::Canvas;
use crate::render::{accent, rgba};
use crate::tko::clips::{Pose, Show};
use crate::tko::gimmick::FieldProp;
use crate::tko::track::Key;
use crate::video::FRAME_VW;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Grip {
    Move,
    Turn,
    Zoom,
}

const MOTION: [FieldProp; 4] = [
    FieldProp::X,
    FieldProp::Y,
    FieldProp::Rotation,
    FieldProp::Zoom,
];

fn straight((dx, dy): (f32, f32), lock: bool) -> (f32, f32) {
    match lock {
        false => (dx, dy),
        true if dx.abs() >= dy.abs() => (dx, 0.0),
        true => (0.0, dy),
    }
}

const NEAR: f32 = 4.0;

impl View {
    pub(super) fn gizmo_on(&self) -> bool {
        self.mode == Mode::Effects
            && self.ed.is_tko()
            && !self.windowed()
            && self.g_page != super::motion::PAGE
    }

    fn preview_scale(&self) -> f32 {
        self.layout.preview[2] / FRAME_VW
    }

    fn motion_at(&self, p: FieldProp, t: f64) -> f64 {
        self.ed.value_of(Subject::Field(p), t)
    }

    fn picked_layer(&self) -> Option<(u32, Pose)> {
        let c = self.picked()?;
        let l = c.layer.as_deref()?;
        let p = match l.to {
            Some(to) if self.fx_end => to,
            _ => l.from,
        };
        Some((c.id, p))
    }

    pub(super) fn pivot_in_preview(&self) -> (f32, f32) {
        let [fx, fy, _, _] = self.layout.preview;
        let k = self.preview_scale();
        if let Some((_, p)) = self.picked_layer() {
            return (fx + (FRAME_VW / 2.0 + p.x as f32) * k, fy + p.y as f32 * k);
        }
        let t = self.ed.time;
        (
            fx + (HIT_X + self.motion_at(FieldProp::X, t) as f32) * k,
            fy + (LANE_Y + self.motion_at(FieldProp::Y, t) as f32) * k,
        )
    }

    pub(super) fn draw_gizmo(&mut self, c: &mut Canvas) {
        if !self.gizmo_on() || self.game.is_none() {
            return;
        }
        let [fx, fy, fw, fh] = self.layout.preview;
        self.draw_pose_frames(c);
        let (px, py) = self.pivot_in_preview();
        let live = matches!(self.drag, Drag::Gizmo { .. });
        let hover = c.hovered(fx, fy, fw, fh);
        if hover || live {
            let a = if live { 1.0 } else { 0.7 };
            c.ring(px, py, 9.0, rgba(accent(), a), 1.5);
            c.rect(px - 13.0, py - 0.5, 26.0, 1.0, rgba(accent(), a * 0.8));
            c.rect(px - 0.5, py - 13.0, 1.0, 26.0, rgba(accent(), a * 0.8));
            let hint: &[&str] = if self.picked_layer().is_some() {
                &[
                    tr!("drag: place it"),
                    tr!("Shift: straight"),
                    tr!("Alt: turn"),
                    tr!("Ctrl: size"),
                ]
            } else {
                &[
                    tr!("drag: move"),
                    tr!("Shift: straight"),
                    tr!("Alt: turn"),
                    tr!("Ctrl: zoom"),
                    tr!("(keys at the playhead)"),
                ]
            };
            draw_preview_hint(c, self.layout.preview, hint);
        }
    }

    fn draw_pose_frames(&mut self, c: &mut Canvas) {
        let Some(clip) = self.picked() else { return };
        let Some(l) = clip.layer.as_deref() else {
            return;
        };
        let Some(to) = l.to else { return };
        let (from, end, show) = (l.from, self.fx_end, l.show.clone());
        let [fx, fy, _, _] = self.layout.preview;
        let k = self.preview_scale();
        let at = |p: &Pose| (fx + (FRAME_VW / 2.0 + p.x as f32) * k, fy + p.y as f32 * k);
        let size = |p: &Pose| -> (f32, f32) {
            let h = p.size as f32;
            let w = match &show {
                Show::Text { text } => Canvas::text_width(h, text),
                Show::Picture { .. } => h,
            };
            ((w * k).max(6.0), (h * k).max(6.0))
        };
        let (a, b) = (at(&from), at(&to));
        let steps = ((b.0 - a.0).hypot(b.1 - a.1) / 5.0) as usize;
        for i in 1..steps {
            let f = i as f32 / steps as f32;
            let (x, y) = (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f);
            c.rect(x - 0.6, y - 0.6, 1.2, 1.2, rgba(0xffffff, 0.45));
        }
        for (p, label, lit) in [(&from, tr!("start"), !end), (&to, tr!("end"), end)] {
            let (x, y) = at(p);
            let (w, h) = size(p);
            let colour = if lit { accent() } else { 0xffffff };
            let alpha = if lit { 0.95 } else { 0.4 };
            c.round_rect(
                [x - w / 2.0 - 2.0, y - h / 2.0 - 2.0],
                [w + 4.0, h + 4.0],
                2.0,
                rgba(0, 0.0),
                rgba(colour, alpha),
                if lit { 1.5 } else { 1.0 },
            );
            c.text_centered(x, y - h / 2.0 - 9.0, 5.5, rgba(colour, alpha), label);
        }
    }

    pub(super) fn gizmo_down(&mut self, x: f32, y: f32, keys: Keys) -> bool {
        if !self.gizmo_on() || !inside(self.layout.preview, x, y) {
            return false;
        }
        let grip = if keys.alt {
            Grip::Turn
        } else if keys.ctrl {
            Grip::Zoom
        } else {
            Grip::Move
        };
        if let Some((id, p)) = self.picked_layer() {
            self.drag = Drag::Gizmo {
                grip,
                from: (x, y),
                at: (p.x, p.y, p.turn, p.size),
                t: self.ed.time,
                layer: Some(id),
            };
            return true;
        }
        let t = self.ed.snapped(self.ed.time);
        let at = MOTION.map(|p| self.motion_at(p, t));
        self.drag = Drag::Gizmo {
            grip,
            from: (x, y),
            at: (at[0], at[1], at[2], at[3]),
            t,
            layer: None,
        };
        true
    }

    pub(super) fn gizmo_drag(&mut self, x: f32, y: f32) {
        let Drag::Gizmo {
            grip,
            from,
            at: (bx, by, rot, zoom),
            t,
            layer,
        } = self.drag
        else {
            return;
        };
        let k = self.preview_scale().max(1e-3);
        let round = |v: f64, to: f64| (v / to).round() * to;
        let keys: Vec<(FieldProp, f64)> = match grip {
            Grip::Move => {
                let (dx, dy) = straight((x - from.0, y - from.1), self.held.shift);
                vec![
                    (FieldProp::X, round(bx + (dx / k) as f64, 1.0)),
                    (FieldProp::Y, round(by + (dy / k) as f64, 1.0)),
                ]
            }
            Grip::Turn => {
                let (px, py) = self.pivot_in_preview();
                let angle = |(ax, ay): (f32, f32)| (ay - py).atan2(ax - px).to_degrees() as f64;
                let mut d = angle((x, y)) - angle(from);
                d = (d + 180.0).rem_euclid(360.0) - 180.0;
                vec![(FieldProp::Rotation, round(rot + d, 1.0))]
            }
            Grip::Zoom => {
                let f = 2f64.powf(((from.1 - y) / 60.0) as f64);
                vec![(FieldProp::Zoom, round(zoom * f, 0.01))]
            }
        };
        if let Some(id) = layer {
            let end = self.fx_end;
            let changed = self.ed.set_clip(id, true, |c| {
                if let Some(l) = c.layer.as_deref_mut() {
                    let pose = pose_mut(l, end);
                    for (p, v) in &keys {
                        match p {
                            FieldProp::X => pose.x = *v,
                            FieldProp::Y => pose.y = *v,
                            FieldProp::Rotation => pose.turn = *v,
                            // For text/picture layers, the zoom grip controls font/picture size in virtual units.
                            _ => pose.size = v.round().max(1.0),
                        }
                    }
                }
            });
            if changed {
                self.mark_stale();
            }
            return;
        }
        let ease = self.k_ease;
        let mut changed = false;
        for (p, v) in keys {
            changed |= self.ed.key(Subject::Field(p), Key { t, v, ease }, true);
        }
        if changed {
            self.mark_stale();
        }
    }

    pub(super) fn gizmo_keys_changed(&mut self) {
        if let Drag::Gizmo {
            grip: Grip::Move, ..
        } = self.drag
        {
            let (x, y) = self.mouse;
            self.gizmo_drag(x, y);
        }
    }

    pub(super) fn motion_keys(&self) -> Vec<f64> {
        let mut out: Vec<f64> = MOTION
            .iter()
            .filter_map(|p| self.ed.track_of(Subject::Field(*p)))
            .flat_map(|tr| tr.keys.iter().map(|k| k.t))
            .collect();
        out.sort_by(f64::total_cmp);
        out.dedup();
        out
    }

    pub(super) fn draw_motion_strip(&mut self, c: &mut Canvas, y: f32, h: f32) {
        let [x, _, w, _] = self.layout.graph;
        c.rect(x + 1.0, y, w - 2.0, h, rgba(0x000000, 0.25));
        c.text(
            x + 4.0,
            y + (h - 5.5) / 2.0,
            5.5,
            rgba(0x6a6a80, 1.0),
            tr!("MOTION"),
        );
        let cy = y + h / 2.0;
        for t in self.motion_keys() {
            let kx = self.x_of(t);
            if kx < x + 30.0 || kx > x + w {
                continue;
            }
            let on = (t - self.ed.time).abs() < 0.5;
            c.round_rect(
                [kx - 3.0, cy - 3.0],
                [6.0, 6.0],
                1.0,
                rgba(if on { 0xffffff } else { 0xFCB806 }, 1.0),
                rgba(0x000000, 0.8),
                1.0,
            );
        }
    }

    fn motion_key_near(&self, x: f32) -> Option<f64> {
        self.motion_keys()
            .into_iter()
            .filter(|&t| (self.x_of(t) - x).abs() <= NEAR)
            .min_by(|a, b| {
                (self.x_of(*a) - x)
                    .abs()
                    .total_cmp(&(self.x_of(*b) - x).abs())
            })
    }

    pub(super) fn motion_strip_down(&mut self, x: f32) -> bool {
        match self.motion_key_near(x) {
            Some(t) => {
                self.set_time(t);
                true
            }
            None => false,
        }
    }

    pub(super) fn motion_strip_right(&mut self, x: f32) -> bool {
        let Some(t) = self.motion_key_near(x) else {
            return false;
        };
        let changed = self.ed.edit_gimmick(false, |g| {
            for p in MOTION {
                let track = g.field_track_mut(p);
                if let Some(i) = track.near(t, 0.5) {
                    track.remove(i);
                }
            }
        });
        if changed {
            self.mark_stale();
        }
        true
    }
}
