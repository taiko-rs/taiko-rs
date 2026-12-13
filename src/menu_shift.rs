use crate::hit::Canvas;
use crate::menu::{self, Item};
use crate::render::{self, rgba};
use crate::style;

pub const MS: f32 = crate::style::motion::SCENE_MS;
pub const BACK: f32 = 0.7;

const CAM_FROM: f32 = 0.02;
const CAM_TO: f32 = 0.55;
const MORPH_FROM: f32 = 0.12;
const MORPH_TO: f32 = 0.6;
const DROP_FROM: f32 = 0.38;
const FLIGHT_FROM: f32 = 0.05;
const FLIGHT_LEN: f32 = 0.42;
const FLY_CAM_MAX: f32 = 0.5;
const STAGGER: f32 = 0.3;
const WAVE: f32 = 10.0;
const LANE_PAST: f32 = 340.0;
const POINTS: usize = 72;

pub struct Shift {
    pub into_songs: bool,
    t: f32,
    pub menu: Option<Box<menu::Menu>>,
    pub flying: Option<Item>,
    flight_from: f32,
}

impl Shift {
    pub fn into_songs(left: Option<menu::Menu>, item: Item, from: Option<&Shift>) -> Shift {
        let t = from.map_or(0.0, |s| s.t).max(0.0);
        Shift {
            into_songs: true,
            t,
            menu: left.map(Box::new),
            flying: (phases(t).cam < FLY_CAM_MAX).then_some(item),
            flight_from: t,
        }
    }

    pub fn back(from: Option<&Shift>) -> Shift {
        Shift {
            into_songs: false,
            t: from.map_or(MORPH_TO, |s| s.t.min(MORPH_TO)),
            menu: None,
            flying: None,
            flight_from: 0.0,
        }
    }

    pub fn step(&mut self, dt_ms: f32) -> bool {
        if self.into_songs {
            self.t += dt_ms / MS;
            self.t < 1.0
        } else {
            self.t -= dt_ms / (MS * BACK);
            self.t > 0.0
        }
    }

    pub fn t(&self) -> f32 {
        self.t.clamp(0.0, 1.0)
    }

    /// How far the hit note has flown, 0 to 1 (0 with none flying), timed from where it set
    /// off as the way from the menu's start would be.
    pub fn flight(&self) -> f32 {
        if self.flying.is_none() {
            return 0.0;
        }
        in_out_cubic(clamp01(
            (self.t - self.flight_from - FLIGHT_FROM) / FLIGHT_LEN,
        ))
    }
}

fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

fn in_out_cubic(t: f32) -> f32 {
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

fn out_back(t: f32) -> f32 {
    const C1: f32 = 1.70158;
    const C3: f32 = C1 + 1.0;
    1.0 + C3 * (t - 1.0).powi(3) + C1 * (t - 1.0).powi(2)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Phases {
    /// The camera: 0 on the menu, 1 on song select.
    pub cam: f32,
    /// The lane folding up into the search row (0 to 1).
    pub fold: f32,
    /// The search row's own things coming on over the folded lane (0 to 1).
    pub landed: f32,
    /// How far the list has dropped out of the search row (past 1 as it bounces): the way back
    /// draws it as one window.
    pub drop: f32,
    /// The same, straight (0 to 1): the way in drops the list's cards one by one along it
    /// (`card_drop`).
    pub cascade: f32,
    /// The hit note on its way to its button (0 to 1).
    pub flight: f32,
}

pub fn phases(t: f32) -> Phases {
    let t = clamp01(t);
    let fold = clamp01((t - MORPH_FROM) / (MORPH_TO - MORPH_FROM));
    let last = in_out_cubic(clamp01((fold - STAGGER) / (1.0 - STAGGER)));
    let drop = clamp01((t - DROP_FROM) / (1.0 - DROP_FROM));
    Phases {
        cam: in_out_cubic(clamp01((t - CAM_FROM) / (CAM_TO - CAM_FROM))),
        fold,
        landed: clamp01((last - 0.8) / 0.2),
        drop: if drop > 0.0 { out_back(drop) } else { 0.0 },
        cascade: drop,
        flight: in_out_cubic(clamp01((t - FLIGHT_FROM) / FLIGHT_LEN)),
    }
}

const CASCADE_MS: f32 = (1.0 - DROP_FROM) * MS;
const CARD_DROP_MS: f32 = 240.0;
const CARD_STAGGER_MS: f32 = 30.0;
const CARD_STAGGER_MAX: usize = 10;
const CARD_FALL: f32 = 16.0;
const CARD_FADE: f32 = 0.35;

pub fn card_drop(cascade: f32, k: usize) -> (f32, f32) {
    let ms = clamp01(cascade) * CASCADE_MS - k.min(CARD_STAGGER_MAX) as f32 * CARD_STAGGER_MS;
    let f = clamp01(ms / CARD_DROP_MS);
    if f <= 0.0 {
        return (-CARD_FALL, 0.0);
    }
    ((out_back(f) - 1.0) * CARD_FALL, clamp01(f / CARD_FADE))
}

pub fn lane_alpha(landed: f32) -> f32 {
    let l = clamp01(landed);
    let row = style::SURFACE_1_ALPHA;
    ((1.0 - l) / (1.0 - row * l)).clamp(0.0, 1.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LanePoint {
    pub x: f32,
    pub y: f32,
    pub h: f32,
    pub p: f32,
}

/// The menu's lane at `t` on a screen `width` wide, as it folds up into the search row `row`
/// (`[x, y, w, h]`, on song select's screen): the camera has moved `cam` of a screen right along
/// it. The part that was on the menu's screen goes off to the left with the camera, the notes
/// still on it, and gathers at the row's left end last; what comes into view folds up into the
/// row, its right end first.
pub fn lane(t: f32, width: f32, row: [f32; 4]) -> Vec<LanePoint> {
    let ph = phases(t);
    let (x0, mid, h0) = (menu::panel_x(), menu::lane_mid(), menu::lane_h());
    let len = 2.0 * width + LANE_PAST;
    let on_menu = (width - x0) / len;
    (0..=POINTS)
        .map(|i| {
            let u = i as f32 / POINTS as f32;
            let v = clamp01((u - on_menu) / (1.0 - on_menu));
            let p = in_out_cubic(clamp01((ph.fold - STAGGER * (1.0 - v)) / (1.0 - STAGGER)));
            let (ax, bx) = (x0 + u * len - ph.cam * width, row[0] + v * row[2]);
            let sway = (std::f32::consts::PI * p).sin()
                * WAVE
                * (std::f32::consts::TAU * (1.3 * v - 0.7 * ph.fold)).sin();
            LanePoint {
                x: ax + (bx - ax) * p,
                y: mid + (row[1] + row[3] / 2.0 - mid) * p + sway,
                h: h0 + (row[3] - h0) * p,
                p,
            }
        })
        .collect()
}

const KIAI_GOLD: u32 = 0xFFD34D;

fn lane_colours(p: f32, alpha: f32) -> ([f32; 4], [f32; 4]) {
    let p = clamp01(p);
    let (from, to) = (rgba(style::PANEL, 1.0), rgba(style::SURFACE_1, 1.0));
    let mut fill = [0.0; 4];
    for (i, v) in fill.iter_mut().enumerate() {
        *v = from[i] + (to[i] - from[i]) * p;
    }
    fill[3] = alpha;
    (fill, rgba(style::PANEL_EDGE, alpha * (1.0 - p)))
}

pub fn draw_lane(c: &mut Canvas, points: &[LanePoint], alpha: f32, kiai: (f32, f32)) {
    if alpha <= 0.0 || points.len() < 2 {
        return;
    }
    band(c, points, &|p| lane_colours(p, alpha), false);
    let (edge, fill) = (kiai.0 * alpha, kiai.1 * alpha);
    if edge > 0.003 || fill > 0.003 {
        let gold = (rgba(KIAI_GOLD, fill), rgba(KIAI_GOLD, edge));
        band(c, points, &|_| gold, true);
    }
}

const RIBBON_STEP: f32 = 1.0;

type Colours<'a> = &'a dyn Fn(f32) -> ([f32; 4], [f32; 4]);

fn band(c: &mut Canvas, points: &[LanePoint], colours: Colours, over: bool) {
    let n = points.len();
    let along: Vec<f32> = (0..n)
        .map(|i| {
            let (a, b) = (points[i.saturating_sub(1)], points[(i + 1).min(n - 1)]);
            (b.y - a.y).atan2(b.x - a.x)
        })
        .collect();
    let line = |c: &mut Canvas, a: [f32; 2], b: [f32; 2], w: f32, colour: [f32; 4]| {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = dx.hypot(dy);
        if len < 0.01 {
            return;
        }
        let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        let start = c.shapes.len();
        c.rect(mid[0] - len / 2.0, mid[1] - w / 2.0, len, w, colour);
        c.rotate_since(start, mid, dy.atan2(dx), 1.0, mid);
    };
    let folded = |i: usize, f: f32| points[i].p + (points[i + 1].p - points[i].p) * f;
    let at = |i: usize, f: f32| {
        let (a, b) = (points[i], points[i + 1]);
        (
            [a.x + (b.x - a.x) * f, a.y + (b.y - a.y) * f],
            (a.h + (b.h - a.h) * f) / 2.0,
            along[i] + wrap(along[i + 1] - along[i]) * f,
        )
    };
    let side = |(m, h, ang): ([f32; 2], f32, f32), off: f32| {
        let (o, d) = (h - off, [-ang.sin(), ang.cos()]);
        (
            [m[0] - d[0] * o, m[1] - d[1] * o],
            [m[0] + d[0] * o, m[1] + d[1] * o],
        )
    };
    let pieces: Vec<(usize, f32, f32, f32)> = (0..n - 1)
        .flat_map(|i| {
            let (a, b) = (points[i], points[i + 1]);
            let turn = wrap(along[i + 1] - along[i]).abs();
            let count = ((turn * a.h.max(b.h) / 2.0 / RIBBON_STEP).ceil() as usize).clamp(1, 64);
            (0..count).map(move |k| {
                let f = |k: usize| k as f32 / count as f32;
                (i, f(k), f(k + 1), turn)
            })
        })
        .collect();
    for &(i, f0, f1, turn) in &pieces {
        let (p0, p1) = (at(i, f0), at(i, f1));
        let (mid, h, ang) = at(i, (f0 + f1) / 2.0);
        let fill = colours(folded(i, (f0 + f1) / 2.0)).0;
        let clear = over || fill[3] < 0.999;
        let run = (p1.0[0] - p0.0[0]).hypot(p1.0[1] - p0.0[1]);
        let spread = h * wrap(p1.2 - p0.2).abs();
        let w = run
            + if clear && turn < 0.02 {
                0.0
            } else {
                spread + 1.5
            };
        let start = c.shapes.len();
        c.rect(mid[0] - w / 2.0, mid[1] - h, w, 2.0 * h, fill);
        c.rotate_since(start, mid, ang, 1.0, mid);
    }
    for &(i, f0, f1, _) in &pieces {
        let (p0, p1) = (at(i, f0), at(i, f1));
        let ang = at(i, (f0 + f1) / 2.0).2;
        let edge = colours(folded(i, (f0 + f1) / 2.0)).1;
        if edge[3] <= 0.003 {
            continue;
        }
        let faint = [edge[0], edge[1], edge[2], edge[3] * 0.25];
        let forwards =
            |a: [f32; 2], b: [f32; 2]| (b[0] - a[0]) * ang.cos() + (b[1] - a[1]) * ang.sin() >= 0.0;
        for (off, w, colour) in [(0.75, 1.5, edge), (5.0, 1.0, faint)] {
            let ((t0, b0), (t1, b1)) = (side(p0, off), side(p1, off));
            for (a, b) in [(t0, t1), (b0, b1)] {
                if forwards(a, b) {
                    line(c, a, b, w, colour);
                }
            }
        }
    }
    let end = |c: &mut Canvas, i: usize, f: f32, a: f32| {
        let edge = colours(folded(i, f)).1;
        if edge[3] * a > 0.003 {
            let (t, b) = side(at(i, f), 0.0);
            line(c, t, b, 1.5, [edge[0], edge[1], edge[2], edge[3] * a]);
        }
    };
    end(c, 0, 0.0, 1.0);
    let last = points[n - 1];
    if last.p > 0.0 {
        end(c, n - 2, 1.0, last.p);
    }
}

fn wrap(a: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (a + PI).rem_euclid(TAU) - PI
}

pub fn draw_flight(
    c: &mut Canvas,
    item: Item,
    (from, r0): ([f32; 2], f32),
    (to, r1): ([f32; 2], f32),
    f: f32,
) {
    if f <= 0.0 || f >= 1.0 {
        return;
    }
    let ctrl = [(from[0] + to[0]) / 2.0, from[1].min(to[1]) - 30.0];
    let bez = |a: f32, b: f32, k: f32| (1.0 - f).powi(2) * a + 2.0 * (1.0 - f) * f * k + f * f * b;
    let (x, y) = (bez(from[0], to[0], ctrl[0]), bez(from[1], to[1], ctrl[1]));
    let r = r0 + (r1 - r0) * f;
    menu::note(c, item, x, y, r);
    let icon = item.icon_art();
    let is = 16.0 * r / menu::NOTE_ART_R;
    let air = (std::f32::consts::PI * f).sin();
    for (col, side) in [(0x9f2137, -1.0), (0x2a9fb5, 1.0)] {
        style::icon(c, icon, [x + side * 3.0 * air, y], is, col, 0.5 * air);
    }
}

/// Whether the way between the menu and song select is animated at all (else it's a cut, as
/// on a phone, whose screens are laid out otherwise).
pub fn animated() -> bool {
    render::animations() && !crate::mobile::active()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hit_note_flies_whole_and_lands_as_big_as_the_note_it_lands_into() {
        let across = |f: f32| {
            let mut c = Canvas::default();
            draw_flight(
                &mut c,
                Item::Play,
                ([100.0, 200.0], 40.0),
                ([760.0, 433.0], 17.0),
                f,
            );
            let white = rgba(0xffffff, 1.0);
            let xs = c.shapes.iter().filter(|s| s.fill == white);
            let lo = xs
                .clone()
                .map(|s| s.center[0] - s.half[0])
                .fold(f32::MAX, f32::min);
            let hi = xs.map(|s| s.center[0] + s.half[0]).fold(f32::MIN, f32::max);
            hi - lo
        };
        assert!(
            (across(0.5) - 0.9 * 57.0).abs() < 3.0,
            "whole on the way: {}",
            across(0.5)
        );
        assert!(
            (across(0.999) - 0.9 * 34.0).abs() < 3.0,
            "landing: {}",
            across(0.999)
        );
    }

    #[test]
    fn everything_starts_at_once_and_is_done_at_the_end() {
        let start = phases(0.0);
        assert_eq!(
            (
                start.cam,
                start.fold,
                start.landed,
                start.drop,
                start.flight
            ),
            (0.0, 0.0, 0.0, 0.0, 0.0)
        );
        let early = phases(0.1);
        assert!(
            early.cam > 0.0 && early.flight > 0.0,
            "the camera and the note set off together"
        );
        let end = phases(1.0);
        for v in [
            end.cam,
            end.fold,
            end.landed,
            end.flight,
            end.drop,
            end.cascade,
        ] {
            assert!((v - 1.0).abs() < 1e-4, "{end:?}");
        }
        assert!((0..100).any(|i| phases(i as f32 / 100.0).drop > 1.0));
    }

    #[test]
    fn the_lane_starts_as_the_menus_panel_and_ends_as_the_search_row() {
        let (w, row) = (853.3, [20.0, 14.0, 452.0, 34.0]);
        let first = lane(0.0, w, row);
        assert!(first.iter().all(|p| p.p == 0.0));
        assert!((first[0].x - menu::panel_x()).abs() < 0.01);
        assert!(first.iter().all(|p| (p.y - menu::lane_mid()).abs() < 0.01));
        assert!(
            first.last().unwrap().x > w,
            "it runs on past the screen's edge"
        );
        let last = lane(1.0, w, row);
        for p in &last {
            assert!((p.y - 31.0).abs() < 0.01 && (p.h - 34.0).abs() < 0.01);
            assert!(p.x >= 20.0 - 0.01 && p.x <= 472.0 + 0.01);
        }
        assert!((last.last().unwrap().x - 472.0).abs() < 0.01);
        for t in 0..=20 {
            let pts = lane(t as f32 / 20.0, w, row);
            for p in pts.windows(2) {
                let gap = (p[1].x - p[0].x).hypot(p[1].y - p[0].y);
                assert!(gap < 80.0, "at {t}: {gap}");
            }
        }
    }

    #[test]
    fn the_lane_carries_a_kiai_s_gold_along_with_it_and_none_without_one() {
        let pts = lane(0.3, 853.3, [20.0, 14.0, 452.0, 34.0]);
        let gold = |c: &Canvas| {
            c.shapes
                .iter()
                .filter(|s| {
                    let [r, g, b, a] = s.fill.map(|v| v.max(0.0));
                    a > 0.0 && r > 0.0 && g / r > 0.7 && b / r < 0.5
                })
                .count()
        };
        let mut plain = Canvas::default();
        draw_lane(&mut plain, &pts, 1.0, (0.0, 0.0));
        assert_eq!(gold(&plain), 0);
        let mut lit = Canvas::default();
        draw_lane(&mut lit, &pts, 1.0, (0.8, 0.12));
        assert!(gold(&lit) >= pts.len() - 1, "every piece of it");
        assert!(
            lit.shapes.len() > plain.shapes.len(),
            "over the lane, not instead"
        );
    }

    #[test]
    fn the_lane_folds_up_as_one_ribbon_its_edges_unbroken_round_the_fold() {
        let pts = lane(0.35, 853.3, [20.0, 14.0, 452.0, 34.0]);
        let along = |a: LanePoint, b: LanePoint| (b.y - a.y).atan2(b.x - a.x);
        let heading: Vec<f32> = pts.windows(2).map(|w| along(w[0], w[1])).collect();
        let steepest = heading.iter().fold(0.0f32, |m, a| m.max(a.abs()));
        assert!(
            steepest > std::f32::consts::FRAC_PI_3,
            "it bends steeply up here: {steepest}"
        );
        let mut c = Canvas::default();
        draw_lane(&mut c, &pts, 1.0, (0.0, 0.0));
        let edge = rgba(style::PANEL_EDGE, 1.0);
        let ends: Vec<[f32; 2]> = c
            .shapes
            .iter()
            .filter(|s| {
                s.fill[..3] == edge[..3] && s.fill[3] > 0.0 && (s.half[1] - 0.75).abs() < 1e-3
            })
            .flat_map(|s| {
                let (cos, sin) = (s.angle.cos() * s.half[0], s.angle.sin() * s.half[0]);
                [
                    [s.center[0] - cos, s.center[1] - sin],
                    [s.center[0] + cos, s.center[1] + sin],
                ]
            })
            .collect();
        let side = |i: usize, s: f32| {
            let (p, a) = (
                pts[i],
                along(pts[i.saturating_sub(1)], pts[(i + 1).min(pts.len() - 1)]),
            );
            let o = p.h / 2.0 - 0.75;
            ([p.x - a.sin() * o * s, p.y + a.cos() * o * s], a)
        };
        let mut checked = 0;
        for i in 1..pts.len() - 1 {
            for s in [-1.0, 1.0] {
                let ((at, a), (before, _), (after, _)) =
                    (side(i, s), side(i - 1, s), side(i + 1, s));
                let on = (after[0] - before[0]) * a.cos() + (after[1] - before[1]) * a.sin();
                if on <= 0.0 {
                    continue;
                }
                checked += 1;
                assert!(
                    ends.iter()
                        .any(|e| (e[0] - at[0]).hypot(e[1] - at[1]) < 1.0),
                    "no edge at point {i} on side {s}: {at:?}"
                );
            }
        }
        assert!(checked > 2 * (pts.len() - 2) * 9 / 10, "{checked}");
        assert!(c.shapes.iter().all(|s| s.params[0] == 0.0));
    }

    #[test]
    fn the_lane_lands_in_the_search_row_s_tone_with_no_edges_left() {
        let row = [20.0, 14.0, 452.0, 34.0];
        let landed = lane(1.0, 853.3, row);
        let mut c = Canvas::default();
        draw_lane(&mut c, &landed, 1.0, (0.0, 0.0));
        let tone = rgba(style::SURFACE_1, 1.0);
        assert!(!c.shapes.is_empty());
        for s in &c.shapes {
            let visible = s.fill[3] > 0.003;
            assert!(
                !visible || s.fill[..3] == tone[..3],
                "only the row's tone, no edge: {:?}",
                s.fill
            );
        }
        let mut folding = Canvas::default();
        draw_lane(&mut folding, &lane(0.2, 853.3, row), 1.0, (0.0, 0.0));
        let edge = rgba(style::PANEL_EDGE, 1.0);
        assert!(
            folding
                .shapes
                .iter()
                .any(|s| s.fill[..3] == edge[..3] && s.fill[3] > 0.5)
        );
    }

    #[test]
    fn the_lane_gives_way_to_the_search_row_with_no_step_in_the_tone() {
        let row = style::SURFACE_1_ALPHA;
        let both = |l: f32| 1.0 - (1.0 - lane_alpha(l)) * (1.0 - row * l);
        assert!((lane_alpha(0.0) - 1.0).abs() < 1e-6 && lane_alpha(1.0).abs() < 1e-6);
        let steps: Vec<f32> = (0..=20).map(|k| both(k as f32 / 20.0)).collect();
        assert!((steps[0] - 1.0).abs() < 1e-5 && (steps[20] - row).abs() < 1e-5);
        for w in steps.windows(2) {
            assert!(w[1] <= w[0] + 1e-6 && w[0] - w[1] < 0.02, "{steps:?}");
        }
    }

    #[test]
    fn the_list_s_cards_drop_in_one_after_another_and_are_all_in_by_the_end() {
        assert_eq!(card_drop(0.0, 0), (-CARD_FALL, 0.0));
        let early = 0.15;
        assert!(card_drop(early, 0).1 > 0.5);
        assert_eq!(card_drop(early, 4).1, 0.0);
        for f in [0.2, 0.4, 0.6] {
            for k in 0..CARD_STAGGER_MAX {
                assert!(card_drop(f, k + 1).1 <= card_drop(f, k).1, "{f} {k}");
            }
        }
        let ys: Vec<f32> = (0..=100)
            .map(|i| card_drop(i as f32 / 100.0, 0).0)
            .collect();
        assert!(ys.iter().any(|&y| y > 0.0));
        for k in 0..40 {
            assert_eq!(card_drop(1.0, k), (0.0, 1.0), "card {k} in place");
        }
    }

    #[test]
    fn a_way_back_halfway_turns_round_where_it_is() {
        let mut into = Shift::into_songs(None, Item::Play, None);
        assert!(into.step(MS / 2.0));
        let back = Shift::back(Some(&into));
        assert!((back.t() - 0.5).abs() < 1e-4);
        assert!(back.flying.is_none());
        let mut back = back;
        assert!(back.step(MS * BACK * 0.1));
        let again = Shift::into_songs(None, Item::Play, Some(&back));
        assert!(again.flying.is_none(), "a note doesn't fly out halfway");
    }

    #[test]
    fn play_on_a_menu_nearly_back_throws_its_note_whole() {
        let mut into = Shift::into_songs(None, Item::Play, None);
        assert!(into.step(MS * 0.7));
        let mut back = Shift::back(Some(&into));
        while phases(back.t()).cam > 0.15 {
            assert!(back.step(16.0));
        }
        let mut again = Shift::into_songs(None, Item::Play, Some(&back));
        assert_eq!(again.flying, Some(Item::Play), "the note flies");
        assert_eq!(again.flight(), 0.0, "from its start");
        let mut seen = Vec::new();
        while again.step(16.0) {
            seen.push(again.flight());
        }
        assert!(
            seen.iter().any(|f| *f > 0.0 && *f < 0.2),
            "set off: {seen:?}"
        );
        assert!(
            seen.iter().any(|f| *f > 0.8 && *f < 1.0),
            "came down: {seen:?}"
        );
        assert!(seen.windows(2).all(|w| w[1] >= w[0]), "one way: {seen:?}");
    }
}
