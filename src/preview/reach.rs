use std::sync::Arc;

use crate::audio::Track;
use crate::beatmap::Beatmap;
use crate::game::{self, Game};
use crate::render::VIRTUAL_HEIGHT;

use super::types::Preview;

pub(super) const FOUR_THREE: f32 = 640.0;
pub(super) const SIXTEEN_NINE: f32 = 480.0 * 16.0 / 9.0;

pub(super) fn lane_fit(w: f32, base_w: f32) -> (f32, f32) {
    let k = (w - 20.0) / FOUR_THREE;
    let base = (base_w - 20.0) / FOUR_THREE;
    if k <= base || base <= 0.0 {
        return (k, FOUR_THREE);
    }
    let lane_w = ((w - 20.0) / base).min(SIXTEEN_NINE);
    ((w - 20.0) / lane_w, lane_w)
}

impl Preview {
    pub(super) fn shown_reach(&self) -> [f32; 2] {
        let (from, to, at) = self.reach;
        let Some(at) = at else {
            return lane_reach();
        };
        let p = crate::render::progress(at, 400.0);
        [
            from[0] + (to[0] - from[0]) * p,
            from[1] + (to[1] - from[1]) * p,
        ]
    }
}

pub(crate) fn lane_reach() -> [f32; 2] {
    let (top, h) = game::lane_only();
    [top, top + h]
}

pub(crate) fn tko_reach(map: &Beatmap) -> [f32; 2] {
    use crate::game::{BIG_R, HIT_X, LANE_Y};
    let mut reach = lane_reach();
    if map.gimmick.is_none() || map.notes.is_empty() {
        return reach;
    }
    let mut g = Game::new(
        map.clone(),
        Arc::new(Track {
            samples: Vec::new(),
            rate: 1.0,
            stream: None,
        }),
        None,
    );
    let Some(rt) = g.tko_mut() else {
        return reach;
    };
    let calm = crate::tko::calm();
    let full = [0.0, VIRTUAL_HEIGHT];
    let notes = &map.notes;
    let end = notes.iter().map(|n| n.end_time).fold(0.0, f64::max) + 1000.0;
    let lane_w = SIXTEEN_NINE;
    let mut t = notes[0].time - 3000.0;
    while t < end && reach != full {
        rt.prepare(t);
        let fx = rt.field_with(t, calm);
        let mut local = lane_reach();
        let first = notes.partition_point(|n| n.time < t);
        for (i, n) in notes.iter().enumerate().skip(first) {
            if n.time - t > 2500.0 {
                break;
            }
            let Some(nfx) = rt.note(i, t).filter(|f| !f.hidden && f.opacity > 0.01) else {
                continue;
            };
            // Approximates scroll distance from time rather than SV.
            let s = ((n.time - t) * 0.5) as f32;
            let mut y = LANE_Y + nfx.dy + s * nfx.swirl.to_radians().sin();
            if let Some(p) = rt.note_path(i, t, s, lane_w) {
                y += p[1] * p[2];
            }
            let r = BIG_R * nfx.scale * nfx.stretch_y.abs();
            local = [local[0].min(y - r), local[1].max(y + r)];
        }
        let pivot = [HIT_X, LANE_Y];
        let mut place = |turn: f32, zoom: f32, sy: f32, dy: f32| {
            let (sin, cos) = turn.to_radians().sin_cos();
            for x in [0.0, lane_w] {
                for y in local {
                    let (px, py) = (x - pivot[0], (y - pivot[1]) * sy);
                    let y = pivot[1] + (px * sin + py * cos) * zoom + dy;
                    reach = [reach[0].min(y), reach[1].max(y)];
                }
            }
        };
        place(fx.rotation, fx.zoom, fx.stretch_y, fx.y);
        for k in 1..=(fx.echo.clamp(0.0, 8.0).ceil() as i32) {
            let k = k as f32;
            place(
                fx.rotation + fx.echo_rot * k,
                fx.zoom * fx.echo_zoom.clamp(0.5, 1.5).powf(k),
                fx.stretch_y,
                fx.y + fx.echo_y * k,
            );
        }
        for c in fx.copies.iter().filter(|c| c.show > 0.01) {
            place(c.turn, c.zoom, 1.0, c.y);
        }
        if fx.slices >= 2.0 {
            reach = [reach[0] - fx.slice_y.abs(), reach[1] + fx.slice_y.abs()];
        }
        if fx.kaleido >= 1.5 || (fx.lane_shape > 0 && fx.lane_bend > 0.001) {
            reach = full;
        }
        for (_, at) in rt.layers(t) {
            let p = at.pose;
            if p.alpha >= 0.01 {
                let half = (p.size * at.scale / 2.0) as f32;
                let y = p.y as f32;
                reach = [reach[0].min(y - half), reach[1].max(y + half)];
            }
        }
        reach = [reach[0].max(0.0), reach[1].min(VIRTUAL_HEIGHT)];
        t += 100.0;
    }
    reach
}
