use super::*;
use crate::hit::Canvas;
use crate::hud::{self, Part};
use crate::medals::{SPLIT_CYAN, SPLIT_RED, TEAR_CYAN, TEAR_RED};
use crate::net::ItemText;
use crate::render::{Font, Shape, Sprite, VIRTUAL_HEIGHT, rgba};

thread_local! {
    static DRAW_ORDER: std::cell::RefCell<Vec<usize>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub(super) struct DrawOrder(pub(super) Vec<usize>);

impl DrawOrder {
    pub(super) fn take() -> Self {
        DrawOrder(DRAW_ORDER.take())
    }
}

impl Drop for DrawOrder {
    fn drop(&mut self) {
        DRAW_ORDER.set(std::mem::take(&mut self.0));
    }
}

pub(super) fn back_to_front(
    visible: &[usize],
    notes: &[beatmap::Note],
    over: impl Fn(&beatmap::Note) -> bool,
    out: &mut Vec<usize>,
) {
    out.clear();
    out.extend_from_slice(visible);
    // Index breaks ties for a total order so unstable sort matches stable sort.
    out.sort_unstable_by(|&a, &b| {
        let (na, nb) = (&notes[a], &notes[b]);
        nb.time
            .total_cmp(&na.time)
            .then(over(na).cmp(&over(nb)))
            .then(b.cmp(&a))
    });
}

pub struct View {
    pub(super) min_velocity: f64,
    pub(super) note_blocks: Vec<NoteBlock>,
    pub(super) visible: Vec<usize>,
    pub show_hp: bool,
    pub event_hp_flash: f32,
    pub event_hit_delta: Option<(u8, f32)>,
    pub show_offset_hint: bool,
    pub offset_key: Option<String>,
    pub kiai_effects: bool,
    pub hidden: crate::hud::Parts,
    pub hud: crate::hud::Layout,
    pub hud_area: crate::layout::Area,
    pub(super) hud_sample: bool,
    pub(super) field_boxes: Option<hud::FieldBoxes>,
    pub(super) lane_path: Vec<(f32, f32)>,
    pub(super) lane_half: f32,
    pub(super) field_at: f64,
    pub(super) settled: std::cell::Cell<[Option<(f32, f64)>; Part::ALL.len()]>,
    /// Display latency lead in real ms; judging stays on the audio clock.
    pub visual_offset: f64,
    pub watched: bool,
    pub replaying: bool,
    pub banner: Option<String>,
    pub test_play: bool,
    pub marathon: bool,
    pub hardcore: bool,
    pub(super) sections: Vec<(f64, f64, f64)>,
    pub(super) decoys: Vec<beatmap::Note>,
    pub(super) decoy_flows: Vec<u8>,
    pub(super) lies: Vec<f64>,
    pub(super) focus_switches: Vec<FocusSwitch>,
    pub(super) universe_count: usize,
    pub(super) zone: Option<[f32; 4]>,
}

impl View {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        min_velocity: f64,
        note_blocks: Vec<NoteBlock>,
        sections: Vec<(f64, f64, f64)>,
        decoys: Vec<beatmap::Note>,
        decoy_flows: Vec<u8>,
        lies: Vec<f64>,
        focus_switches: Vec<FocusSwitch>,
        universe_count: usize,
    ) -> View {
        View {
            min_velocity,
            note_blocks,
            visible: Vec::new(),
            show_hp: true,
            event_hp_flash: 0.0,
            event_hit_delta: None,
            show_offset_hint: false,
            offset_key: None,
            kiai_effects: true,
            hidden: hud::Layout::default().off,
            hud: hud::Layout::default(),
            hud_area: crate::layout::Area::FULL,
            hud_sample: false,
            field_boxes: None,
            lane_path: Vec::new(),
            lane_half: 0.0,
            field_at: 0.0,
            settled: std::cell::Cell::new([None; Part::ALL.len()]),
            visual_offset: 0.0,
            watched: false,
            replaying: false,
            banner: None,
            test_play: false,
            marathon: false,
            hardcore: false,
            sections,
            decoys,
            decoy_flows,
            lies,
            focus_switches,
            universe_count,
            zone: None,
        }
    }
}

impl View {
    pub(super) fn for_play(g: &Game) -> View {
        let (map, pipeline) = (g.map(), g.pipeline());
        // Floored only against 0; slow gimmick SVs can keep notes on screen ~40s ahead.
        let min_velocity = map
            .notes
            .iter()
            .map(|n| n.velocity.abs())
            .chain(map.barlines.iter().map(|b| b.velocity.abs()))
            .fold(f64::INFINITY, f64::min)
            .max(1e-6);
        let sections = if pipeline.has_roulette() {
            roulette_sections(map)
                .into_iter()
                .zip(map.barlines.iter().step_by(4))
                .map(|((t, k), b)| (t, k, b.velocity))
                .collect()
        } else {
            Vec::new()
        };
        let decoys = if pipeline.has_decoy() {
            decoys(map)
        } else {
            Vec::new()
        };
        let decoy_flows = decoys
            .iter()
            .map(|d| {
                map.notes
                    .partition_point(|n| n.time < d.time)
                    .checked_sub(1)
                    .map_or(1, |i| g.flows()[i])
            })
            .collect();
        let lies = if pipeline.has_liar() {
            lies(map)
        } else {
            Vec::new()
        };
        let min_velocity = decoys
            .iter()
            .map(|n| n.velocity.abs())
            .fold(min_velocity, f64::min);
        let universe_count = g.universe_count().unwrap_or_else(multiverse::get_count);
        let focus_switches = if pipeline.has_multiverse() {
            focus_switches_for(map, universe_count)
        } else {
            Vec::new()
        };
        let note_blocks = NoteBlock::index(&map.notes);
        View::new(
            min_velocity,
            note_blocks,
            sections,
            decoys,
            decoy_flows,
            lies,
            focus_switches,
            universe_count,
        )
    }
}

pub struct Play {
    pub game: Game,
    pub view: View,
    pub(crate) replay_keep_pitch: Option<bool>,
}

impl Play {
    /// Last-frame playfield bounds `(x, y, w, h)` in canvas units; with Multiverse, the focused playfield.
    pub fn play_zone(&self) -> Option<[f32; 4]> {
        self.view.zone
    }

    pub fn new(game: Game) -> Play {
        let view = View::for_play(&game);
        Play {
            game,
            view,
            replay_keep_pitch: None,
        }
    }
}

impl std::ops::Deref for Play {
    type Target = Game;

    fn deref(&self) -> &Game {
        &self.game
    }
}

impl std::ops::DerefMut for Play {
    fn deref_mut(&mut self) -> &mut Game {
        &mut self.game
    }
}

pub(super) fn lane_rect(
    c: &mut Canvas,
    (x, y, a): (f32, f32, f32),
    len: f32,
    thick: f32,
    fill: [f32; 4],
) {
    c.rect(x - len / 2.0, y - thick / 2.0, len, thick, fill);
    if let Some(sh) = c.shapes.last_mut() {
        sh.angle = -a;
    }
}
pub(super) fn segment(c: &mut Canvas, p: (f32, f32), q: (f32, f32), r: f32, fill: [f32; 4]) {
    let len = (q.0 - p.0).hypot(q.1 - p.1);
    let (x, y) = ((p.0 + q.0) / 2.0, (p.1 + q.1) / 2.0);
    c.shapes.push(Shape {
        center: [x, y],
        half: [len / 2.0 + r, r],
        fill,
        border: fill,
        params: [r, 0.0, 0.0, 0.0],
        angle: (q.1 - p.1).atan2(q.0 - p.0),
    });
}
pub(super) fn tint(base: [f32; 4], over: u32, a: f32) -> [f32; 4] {
    let o = rgba(over, 1.0);
    [
        base[0] + (o[0] - base[0]) * a,
        base[1] + (o[1] - base[1]) * a,
        base[2] + (o[2] - base[2]) * a,
        base[3],
    ]
}
pub(super) fn overshoot(x: f32) -> f32 {
    const C: f32 = 1.70158;
    let y = x - 1.0;
    1.0 + (C + 1.0) * y * y * y + C * y * y
}
pub(super) fn fake_freeze(n: &beatmap::Note, vt: f64) -> f64 {
    let moving = n.fake_len / n.fake_length.max(1e-9) * FAKE_FREEZE_LENGTH;
    (vt - (n.time - n.fake_len) - moving).max(0.0)
}
// Matches osu!stable pop-up fake sliders (crossing the lane within one 60 Hz frame).
pub(super) fn popup(
    n: &beatmap::Note,
    vt: f64,
    lane_len: f32,
    speed: f64,
    main_beat: f64,
    sm: f64,
    sv: f64,
) -> Option<(f32, f32, f32)> {
    let fast = (lane_len as f64) < 16.0 * n.velocity * speed;
    let until = n.time - vt;
    (n.kind == Kind::Roll && n.fake_len > 0.0 && !n.fake_fades && fast && until > 0.0).then(|| {
        let per = POPUP_PER_LENGTH * lane_len;
        let len = n.fake_length as f32;
        let lead = n.fake_length / (100.0 * sm * sv) * main_beat;
        (
            (len - POPUP_FROM_LENGTH).max(0.0) * per,
            len * per,
            fade_from(lead, POPUP_FADE_MS, until),
        )
    })
}
pub(super) const POPUP_PER_LENGTH: f32 = 95.0 / 30.0 / 1560.0;
pub(super) const POPUP_FROM_LENGTH: f32 = 215.0;
pub(super) const POPUP_FADE_MS: f64 = 666.0;
pub(super) fn kiai_brighten(col: u32) -> u32 {
    let ch = |k: u32| (col >> k) & 0xff;
    let add = 300u32.saturating_sub(ch(16) + ch(8) + ch(0)).max(25);
    (ch(16) + add).min(255) << 16 | (ch(8) + add).min(255) << 8 | (ch(0) + add).min(255)
}
// Matches osu!.exe PreEmpt: computed once from the first timing point and capped at 5 s.
pub(super) fn stable_preempt(first_velocity: f64) -> f64 {
    if first_velocity <= 0.0 {
        return 5000.0;
    }
    (1000.0 / first_velocity).min(5000.0).floor()
}
pub(super) fn swell_fade(preempt: f64, until: f64) -> f32 {
    let end = (preempt * 0.6).floor();
    if preempt <= end {
        return 1.0;
    }
    ((preempt - until) / (preempt - end)).clamp(0.0, 1.0) as f32
}
pub(super) fn fade_from(lead: f64, fade: f64, until: f64) -> f32 {
    let p = ((lead - until) / fade).clamp(0.0, 1.0) as f32;
    p * p
}
pub(super) fn flip_flop(bars: &[beatmap::Barline], t: f64) -> f32 {
    let Some((i, ..)) = bar_at(bars, t, 1.0) else {
        return 1.0;
    };
    let section = i / 8;
    if section == 0 {
        return 1.0;
    }
    let side = if section % 2 == 1 { -1.0 } else { 1.0 };
    let turn = ((t - bars[section * 8].time) / 350.0).clamp(0.0, 1.0);
    (-side * (std::f64::consts::PI * turn).cos()) as f32
}
pub(super) fn hue(h: f64) -> u32 {
    let h = h.rem_euclid(1.0) * 6.0;
    let x = ((1.0 - (h % 2.0 - 1.0).abs()) * 255.0) as u32;
    let (r, g, b) = match h as u32 {
        0 => (255, x, 0),
        1 => (x, 255, 0),
        2 => (0, 255, x),
        3 => (0, x, 255),
        4 => (x, 0, 255),
        _ => (255, 0, x),
    };
    r << 16 | g << 8 | b
}
impl Play {
    pub fn draw_playfield(&mut self, c: &mut Canvas, scroll_speed: f64) {
        let vt = self.visual_time();
        if let Some(r) = self.game.tko_mut() {
            r.prepare(vt);
            crate::tko::screen::backdrop(c, &r.field_with(vt, crate::tko::calm()));
            for file in r.pictures_from(vt, crate::render::PICTURE_SLOTS as usize) {
                c.preload_picture(file);
            }
        }
        self.draw_layers(c, true);
        let pipeline = self.game.pipeline();
        if pipeline.has_multiverse() {
            self.draw_multiverse(c, scroll_speed);
        } else {
            let uni = Universe {
                colours: crate::game::note_colours(),
                ..Universe::CLASSIC
            };
            self.draw_field(c, scroll_speed, Focus::FULL, &uni, pipeline);
        }
        self.draw_layers(c, false);
    }

    pub(super) fn draw_layers(&self, c: &mut Canvas, behind: bool) {
        use crate::tko::clips::Show;
        let Some(r) = self.game.tko() else {
            return;
        };
        for (l, at) in r.layers(self.visual_time()) {
            let p = at.pose;
            if l.behind != behind || p.alpha < 0.002 {
                continue;
            }
            // `x` scales with canvas width from the 16:9 editor frame; `y` and sizes scale with height.
            let sideways = c.width / crate::video::FRAME_VW;
            let (x, y) = (c.width / 2.0 + p.x as f32 * sideways, p.y as f32);
            let h = (p.size * at.scale) as f32;
            let angle = (p.turn as f32).to_radians();
            let tint = rgba(l.colour, p.alpha as f32);
            match &l.show {
                Show::Picture { file } => {
                    c.picture_time(file, at.since);
                    c.picture(file, x, y, h, angle, tint);
                }
                Show::Text { text } => {
                    let start = c.shapes.len();
                    let w = Canvas::text_width(h, text);
                    c.text(x - w / 2.0, y - Canvas::text_height(h) / 2.0, h, tint, text);
                    if angle != 0.0 {
                        c.rotate_since(start, [x, y], angle, 1.0, [x, y]);
                    }
                }
            }
        }
    }

    pub(super) fn multiverse_at(&self, t: f64) -> [Focus; FIELD_COUNT] {
        let mut out = [Focus::default(); FIELD_COUNT];
        let bal = multiverse::balance(self.view.universe_count);
        let first = multiverse::first_focus(bal.count);
        let sw = &self.view.focus_switches;
        let i = sw.partition_point(|s| s.at <= t);
        let now = i.checked_sub(1).map_or(first, |i| sw[i].field);
        out[now].focus = 1.0;
        out[now].colour = 1.0;
        out[now].grow = 1.0;
        out[now].settle = 1.0;
        if let Some(s) = i
            .checked_sub(1)
            .map(|i| &sw[i])
            .filter(|s| t - s.at < FOCUS_BURST_MS)
        {
            out[s.field].burst = Some(((t - s.at) / FOCUS_BURST_MS) as f32);
        }
        if let Some(&FocusSwitch {
            at,
            field: next,
            beat,
            ..
        }) = sw.get(i)
        {
            let beat = beat.max(100.0);
            let fade = (0.75 * beat).clamp(150.0, 450.0);
            let x = ((t - (at - fade)) / fade).clamp(0.0, 1.0);
            let p = smooth(0.0, 1.0, x) as f32;
            out[now].focus = 1.0 - p;
            out[now].colour = 1.0 - p;
            out[now].grow = 1.0 - p;
            out[now].settle = 1.0 - p;
            out[next].focus = p;
            out[next].grow = overshoot(x as f32);
            let called = at - bal.call_beats * beat;
            out[next].settle = smooth(called, at - fade, t) as f32;
            let bloom_end = (called + beat).min(at - fade * 0.25);
            out[next].colour = smooth(called, bloom_end, t) as f32;
            out[next].aim = (smooth(called, called + 0.3 * beat, t)
                * (1.0 - smooth(at - 0.5 * fade, at, t))) as f32;
            out[next].grow = out[next].grow.max(0.3 * out[next].aim);
            if t >= called {
                out[next].call = (1.0 - ((t - called) / beat).fract() as f32).powi(2);
            }
        }
        out
    }

    pub(super) fn draw_multiverse(&mut self, c: &mut Canvas, scroll_speed: f64) {
        use std::f32::consts::{PI, TAU};
        let t = self.visual_time();
        let w = c.width;
        let inner = FIELD_W * w / FIELD_ZOOM.1;
        let looks = self.multiverse_at(t);
        let cp = beatmap::control_point_at(&self.game.map().control_points, t);
        let pulse = breath(cp.beat_phase(t), cp.beat_length);
        let bal = multiverse::balance(self.view.universe_count);
        let count = bal.count;
        let mut order: Vec<usize> = (0..count).collect();
        let rank = |f: usize| 2.0 * looks[f].focus + looks[f].aim;
        order.sort_by(|&a, &b| rank(a).total_cmp(&rank(b)));
        let drum_x = if self.game.pipeline().has_mirror() {
            inner - HIT_X
        } else {
            HIT_X
        };
        let mut drums = [(0.0f32, 0.0f32); FIELD_COUNT];
        let universes = self.game.universes().unwrap_or_else(multiverse::get);
        let base = self.game.mods();
        let mut zone = ([0.0f32; 4], 0.0f32);
        for i in order {
            let l = looks[i];
            let (left, mid, lean) = home_for(i, count);
            let start = c.shapes.len();
            // Render at focused width so lookahead matches across zoom levels.
            c.width = inner;
            self.draw_field(
                c,
                scroll_speed,
                l,
                &universes[i],
                base.plus(universes[i].mods).pipeline(),
            );
            c.width = w;
            let field_zone = self.view.zone.take();
            let loose = 1.0 - l.settle;
            let dir = if i % 2 == 0 { 1.0 } else { -1.0 };
            let period = (7000.0 + 1300.0 * i as f64) / bal.orbit_scale as f64;
            let turn = dir * TAU * (t / period).rem_euclid(1.0) as f32 + i as f32 * 1.7;
            let parked = (parked_for(i, count).0 * w, parked_for(i, count).1);
            let circling = (
                left * w + ORBIT.0 * bal.orbit_scale * turn.cos(),
                mid + ORBIT.1 * bal.orbit_scale * turn.sin(),
            );
            let (x, y) = (
                parked.0 + (circling.0 - parked.0) * loose,
                parked.1 + (circling.1 - parked.1) * loose,
            );
            let angle = loose * (lean + 0.08 * (1.5 * turn).sin());
            let size = FIELD_ZOOM.0 + (FIELD_ZOOM.1 - FIELD_ZOOM.0) * l.grow;
            let swell = 0.015 * pulse * l.focus;
            let zoom = size * (1.0 + swell);
            // Scale about its drum rather than the lane's left edge so notes keep steady pace.
            let k = size * swell * drum_x;
            let (x, y) = (x - k * angle.cos(), y - k * angle.sin());
            let lit = l.aim * (1.0 - l.focus);
            c.fade_since(
                start,
                0.45 + 0.55 * l.focus + 0.4 * lit,
                0.75 + 0.25 * l.focus + 0.2 * lit,
            );
            c.rotate_since(start, [0.0, LANE_Y], angle, zoom, [x, y]);
            drums[i] = (
                x + drum_x * zoom * angle.cos(),
                y + drum_x * zoom * angle.sin(),
            );
            if let Some(z) = field_zone.filter(|_| l.focus > 0.0) {
                let z = turned_box(z, [0.0, LANE_Y], angle, zoom, [x, y]);
                for (sum, v) in zone.0.iter_mut().zip(z) {
                    *sum += v * l.focus;
                }
                zone.1 += l.focus;
            }
        }
        self.view.zone = (zone.1 > 0.0).then(|| zone.0.map(|v| v / zone.1));
        self.view.lane_path.clear();
        let focus = self.view.zone.map(|z| {
            let (_, band_h) = lane_band();
            let k = z[3] / band_h;
            let mid = z[1] + z[3] / 2.0;
            let (lane_y, lane_h) = (mid - LANE_H * k / 2.0, LANE_H * k);
            hud::FieldBoxes {
                lane: [z[0], lane_y, z[2], lane_h],
                drum: [z[0], lane_y, PANEL_W * k, lane_h],
                hit: [
                    z[0] + (HIT_X - NOTE_R) * k,
                    mid - NOTE_R * k,
                    2.0 * NOTE_R * k,
                    2.0 * NOTE_R * k,
                ],
            }
        });
        if let Some(boxes) = focus {
            self.ease_field_boxes(boxes, self.game.time());
        }
        let to = (0..count).find(|&f| looks[f].aim > 0.0);
        let from = (0..count)
            .filter(|&f| looks[f].aim == 0.0)
            .max_by(|&a, &b| looks[a].focus.total_cmp(&looks[b].focus));
        if let (Some(from), Some(to)) = (from, to) {
            let (a, b) = (drums[from], drums[to]);
            let n = ((b.0 - a.0).hypot(b.1 - a.1) / 18.0).ceil().max(1.0) as usize;
            let run = (t / 350.0).rem_euclid(1.0) as f32;
            for k in 0..n {
                let s = (k as f32 + run) / n as f32;
                let (x, y) = (a.0 + (b.0 - a.0) * s, a.1 + (b.1 - a.1) * s);
                let alpha = looks[to].aim * (PI * s).sin() * (0.4 + 0.6 * s);
                c.glow(x, y, 2.5, 7.0, rgba(FOCUS_COL, 0.6 * alpha));
                c.circle(x, y, 2.0, rgba(WHITE, alpha), rgba(WHITE, 0.0), 0.0);
            }
        }
    }

    pub(super) fn draw_field(
        &mut self,
        c: &mut Canvas,
        scroll_speed: f64,
        look: Focus,
        uni: &Universe,
        pipeline: ModPipeline,
    ) {
        use std::f32::consts::{PI, TAU};
        // Scrolling elements use visual time (`vt`); hit/press animations stay on audio time (`t`).
        let t = self.game.time();
        let vt = self.visual_time();
        let w = c.width;
        let start_shape = c.shapes.len();
        let party = pipeline.has_party();
        let crossfire = pipeline.has_crossfire();
        let side_of = |kind: Kind, s: f32| {
            if crossfire && kind == Kind::Kat {
                -s
            } else {
                s
            }
        };
        let boxed = pipeline.has_multiverse();
        let lane_top = LANE_Y - LANE_H / 2.0;
        let cp = beatmap::control_point_at(&self.game.map().control_points, vt);
        let beat_phase = cp.beat_phase(vt) as f32;
        let beats = ((vt - cp.beat_origin) / cp.beat_length) as f32;
        let pulse = (1.0 - beat_phase).powi(3);
        let kiai = cp.kiai && self.view.kiai_effects;
        let in_kiai = cp.kiai;
        let radar = pipeline.has_radar();
        let sweep = radar_sweep(beats, in_kiai);
        let sweep_ms = cp.beat_length
            * if in_kiai {
                RADAR_BEATS.1
            } else {
                RADAR_BEATS.0
            } as f64;

        let tact = if pipeline.has_tact() {
            self.tact_time(vt) - vt
        } else {
            0.0
        };
        let warp = beat_warp(pipeline, cp, vt) + self.extra_warp(vt, cp, pipeline) + tact;
        let tko_fx = self
            .tko_mut()
            .map(|r| {
                r.prepare(vt);
                r.field_with(vt, crate::tko::calm())
            })
            .unwrap_or_default();
        let lane = (tko_fx.lane_shape > 0 && tko_fx.lane_bend > 0.001)
            .then(|| (tko_fx.lane_shape as usize - 1, tko_fx.lane_bend));
        let (rail, lane_len, rail_drop, rail_zoom) = self.rail_at(vt, w, lane, pipeline);
        let (judge_x, judge_y) = match (&rail, self.game.tko()) {
            (None, Some(rt)) => rt.judge(vt),
            _ => (0.0, 0.0),
        };
        let drum = if rail.is_none() {
            tko_fx.drum.clamp(0.0, (lane_len - 2.0 * BIG_R).max(0.0)) + judge_x as f32
        } else {
            0.0
        };
        let drum_y = judge_y as f32;
        let (band_top, band_h) = lane_band();
        let local_zone = match &rail {
            Some(r) => r.pts.iter().fold(
                [0.0, band_top, HIT_X, band_top + band_h],
                |z, &(x, y, _)| {
                    [
                        z[0],
                        z[1].min(y - LANE_H / 2.0),
                        z[2].max(x + LANE_H / 2.0),
                        z[3].max(y + LANE_H / 2.0),
                    ]
                },
            ),
            None => [
                0.0,
                band_top,
                (HIT_X + lane_len).max(HIT_X + BIG_R),
                band_top + band_h,
            ],
        };
        let portal = self.portal_at(vt, lane_len, pipeline);
        let scroll = Scroll {
            t: vt,
            speed: osu_speed_scale(w)
                * scroll_speed
                * uni.speed()
                * pipeline.scroll_mult()
                * lane_stretch(rail.is_some(), lane_len, w),
            lane: lane_len as f64,
            mods: pipeline.mods(),
            warp,
            live: self.miss_factor(t, pipeline) * self.slow_factor(t) * tko_fx.scroll,
            shared: self
                .game
                .tko()
                .and_then(|rt| rt.shared_scroll())
                .map(|(table, shift)| {
                    let now = table.x(vt - shift);
                    (table, shift, now)
                }),
        };
        let s_of = |time: f64, vel: f64| scroll.x(time, vel) - HIT_X;
        let timed = |i: usize| self.game.tko().is_some_and(|rt| rt.note_timed(i));
        let note_s_at = |i: usize, time: f64, vel: f64| scroll.x_of(time, vel, timed(i)) - HIT_X;
        // Uncapped global bound for slow gimmick objects; regular blocks keep tighter local bounds.
        let far_notes_near =
            scroll.shared.is_some() || self.game.tko().is_some_and(|rt| rt.holds_notes());
        let left_edge = -HIT_X - drum;
        let reach_len = lane_len.max(-left_edge);
        let lookahead = if far_notes_near {
            SHARED_LOOKAHEAD_MS
        } else {
            (reach_len + BIG_R) as f64
                / (self.view.min_velocity * scroll.speed * scroll.min_factor())
                + warp.abs()
        };

        let start = self
            .map()
            .notes
            .partition_point(|n| n.time < vt.min(t) - lookahead.max(20_000.0));
        self.view.visible.clear();
        let first_block = self
            .view
            .note_blocks
            .partition_point(|b| b.range.end <= start);
        for block in &self.view.note_blocks[first_block..] {
            if self.game.map().notes[block.range.start].time - vt > lookahead {
                break;
            }
            if block.regular && !pipeline.has_liar() && !far_notes_near {
                let reach = (reach_len + BIG_R) as f64
                    / (block.min_velocity * scroll.speed * scroll.min_factor())
                    + warp.abs();
                if self.game.map().notes[block.range.start].time - vt.max(t) > reach
                    || block.last_end < vt.min(t) - 3000.0
                {
                    continue;
                }
            }
            for i in start.max(block.range.start)..block.range.end {
                let n = &self.game.map().notes[i];
                if n.time - vt > lookahead {
                    break;
                }
                if n.end_time + n.fake_len < vt.min(t) - 3000.0 && n.kind != Kind::Swell {
                    continue;
                }
                if !self.game.on_path(i) {
                    continue;
                }
                self.view.visible.push(i);
            }
        }
        let note_s = |i: usize| -> f32 {
            let n = &self.game.map().notes[i];
            if let Some(then) = self.game.tko().and_then(|rt| rt.note_waits(i, vt)) {
                return scroll.x_as_of(n.time, n.velocity, then, timed(i)) - HIT_X;
            }
            let s = note_s_at(i, n.time, n.velocity);
            match self.view.lies.get(i) {
                Some(&lie) if lie != n.time => {
                    let fake = note_s_at(i, lie, n.velocity);
                    s + (fake - s) * smooth(0.3, 0.55, (s / lane_len) as f64) as f32
                }
                _ => s,
            }
        };
        let mut shatter = self.shatter_at(vt, pipeline);
        if pipeline.has_shatter() {
            let mut on = [[0u32; 2]; 4];
            for &i in &self.view.visible {
                let s = note_s(i);
                if matches!(self.game.map().notes[i].kind, Kind::Don | Kind::Kat)
                    && s > 0.0
                    && s < lane_len
                {
                    let piece = &mut on[((s / lane_len * 4.0) as usize).min(3)];
                    piece[0] += 1;
                    piece[1] += (self.game.flows()[i] >= 3) as u32;
                }
            }
            for (d, [all, streams]) in shatter.iter_mut().zip(on) {
                *d *= 0.6 + 0.8 * streams as f32 / all.max(1) as f32;
            }
        }
        let geo = LaneGeo {
            rail,
            len: lane_len,
            shatter,
            cracks: self.game.cracks_at(t, lane_len),
        };
        let bent = geo.bent() || portal.is_some();
        let mut body_laid = vec![false; if bent { body_cells(lane_len) } else { 0 }];
        let place = |s: f32, side: f32| -> (f32, f32, f32, f32) {
            let (s, size) = portal.map_or((s, 1.0), |p| through_portal(s, p));
            let (x, y, a) = geo.at(s, side);
            (x, y, a, size)
        };
        let fade_in = |s: f32| -> f32 {
            if boxed {
                smooth(lane_len as f64, (lane_len - 60.0) as f64, s as f64) as f32
            } else {
                1.0
            }
        };
        let memory_over = pipeline.has_memory() && vt > self.game.first_note() + 15_000.0;
        let note_alpha = |s: f32| -> f32 {
            let u = s / lane_len;
            let mut a = fade_in(s);
            if pipeline.has_hidden() {
                a *= ((u - 0.625) / 0.375).clamp(0.0, 1.0);
            }
            if pipeline.has_sudden() {
                a *= ((0.45 - u) / 0.12).clamp(0.0, 1.0);
            }
            if pipeline.has_blink() && u > 0.15 && (0.5..0.95).contains(&beat_phase) {
                a = 0.0;
            }
            if memory_over {
                a = 0.0;
            }
            a
        };
        let radar_u = |time: f64, vel: f64| s_of(time + sweep_ms, vel) - s_of(time, vel);
        let radar_lit = |s: f32, time: f64, vel: f64| {
            if radar {
                radar_light(s, radar_u(time, vel), lane_len, sweep)
            } else {
                1.0
            }
        };
        let colorless = pipeline.colorless_notes();
        // Keep neutral grey on colorless flashes so color doesn't leak note type.
        let (flash_don, flash_kat) = if colorless { (GREY, GREY) } else { (DON, KAT) };
        let (don, kat) = if colorless {
            (GREY, GREY)
        } else {
            (
                mix(uni.idle(), uni.don(), look.colour),
                mix(uni.idle(), uni.kat(), look.colour),
            )
        };
        let true_notes = playfield_look().true_notes;
        let draw_hit = |c: &mut Canvas,
                        s: f32,
                        n: &beatmap::Note,
                        k: usize,
                        flow: u8,
                        col: u32,
                        a: f32,
                        fx: NoteFx| {
            let mut side = 0.0;
            if pipeline.has_snake() {
                let (amp, flip) = match flow {
                    1 => (0.0, 0.0),
                    2 => (0.45, 0.0),
                    0 => (0.6, 0.0),
                    d if d % 3 == 0 => (1.0, PI),
                    _ => (1.0, 0.0),
                };
                let u = (s / lane_len).max(0.0);
                let f = smooth(0.0, 0.3, u as f64) as f32;
                let jolt = beats.floor() + 1.0 - (1.0 - beat_phase).powi(3);
                side +=
                    32.0 * amp * f * (0.8 + 0.4 * pulse) * (TAU * 1.3 * u - PI * jolt + flip).sin();
            }
            let (x, y, _, mut size) = place(side_of(n.kind, s), side);
            let (hx, hy, _, _) = place(0.0, 0.0);
            let (x, y) = tko_moved(&fx, x, y, (hx, hy));
            let a = a * fx.opacity;
            size *= fx.scale;
            let lie = !true_notes && fx.lies();
            let truth = if lie { fx.truth } else { 1.0 };
            let col = match fx.lie_kat.filter(|_| lie) {
                Some(k) => mix(if k { kat } else { don }, col, truth),
                None => col,
            };
            let real_r = if n.big { BIG_R } else { NOTE_R };
            let (big, base_r) = match fx.lie_big.filter(|_| lie) {
                Some(b) => {
                    let shown = if b { BIG_R } else { NOTE_R };
                    (
                        if truth < 0.5 { b } else { n.big },
                        shown + (real_r - shown) * truth,
                    )
                }
                None => (n.big, real_r),
            };
            let col = if fx.tint >= 0.01 {
                let [r, g, b] = crate::tko::screen::hue_rgb(fx.tint_hue);
                let hue =
                    ((r * 255.0) as u32) << 16 | ((g * 255.0) as u32) << 8 | (b * 255.0) as u32;
                mix(col, hue, fx.tint.min(1.0))
            } else {
                col
            };
            let mut squish = 1.0;
            if party {
                let own = (1.0 - (beats * flow.clamp(1, 8) as f32).rem_euclid(1.0)).powi(3);
                size *= 1.0 + 0.22 * own;
                squish = 1.0 + 0.3 * own * if k.is_multiple_of(2) { 1.0 } else { -1.0 };
            }
            let r = base_r * size;
            let first = c.shapes.len();
            if uni.shape != NoteShape::Round || !skin_note(c, x, y, r, big, col, a) {
                shaped_note(c, uni.shape, x, y, r, col, a);
            }
            let (sx, sy) = (squish * fx.stretch_x, fx.stretch_y / squish);
            if sx != 1.0 || sy != 1.0 {
                c.stretch_since(first, [x, y], sx, sy);
            }
        };
        // Queued and drawn after Mirror/FlipFlop so text and upright skin sprites stay readable.
        let mut texts: Vec<(f32, f32, f32, [f32; 4], String)> = Vec::new();
        let mut upright: Vec<(f32, f32, f32, [f32; 4], Upright)> = Vec::new();

        let halo = (look.focus * (0.6 + 0.4 * pulse)).max(look.aim * (0.75 + 0.25 * look.call));
        if boxed && halo > 0.01 {
            for (k, a) in [0.3, 0.16, 0.08, 0.03].into_iter().enumerate() {
                let d = 3.0 + 6.0 * k as f32;
                c.round_rect(
                    [-d, lane_top - 3.0 - d],
                    [w + 2.0 * d, LANE_H + 6.0 + 2.0 * d],
                    4.0 + d,
                    rgba(0, 0.0),
                    rgba(FOCUS_COL, a * halo),
                    6.0,
                );
            }
        }

        let turns = pipeline.turns_playfield();
        let mut lane_col = if kiai {
            rgba(0x2b2433, 1.0)
        } else {
            rgba(0x20202b, 1.0)
        };
        let mut edge_col = rgba(0x3a3a4e, 1.0);
        let mut skin_lane_tint = rgba(WHITE, 1.0);
        let branch = self.game.branch().map(|b| {
            let fade = ((vt - b.since) / BRANCH_FADE_MS).clamp(0.0, 1.0) as f32;
            (b.at(vt), if vt >= b.since { fade } else { 1.0 })
        });
        if let Some((b, k)) = branch.filter(|&(b, _)| b != taiko_logic::branch::NORMAL) {
            lane_col = tint(lane_col, BRANCH_COLS[usize::from(b)], BRANCH_TINT * k);
        }
        if radar {
            lane_col = if in_kiai {
                rgba(0x17150d, 1.0)
            } else {
                rgba(0x0b110f, 1.0)
            };
        }
        if kiai {
            lane_col = tint(
                lane_col,
                0xff8a3d,
                (0.05 + 0.06 * pulse) * if radar { 0.35 } else { 1.0 },
            );
        }
        if party {
            let col = hue(hash01(beats.floor() as f64 * 2.7 + 0.3));
            lane_col = tint(
                lane_col,
                col,
                (0.07 + 0.16 * pulse) * if in_kiai { 1.6 } else { 1.0 },
            );
            edge_col = rgba(col, 0.9);
            skin_lane_tint = tint(skin_lane_tint, col, 0.15 + 0.25 * pulse);
        }
        let black = black_lane();
        if black {
            lane_col = rgba(0x000000, 1.0);
        }
        let own_lane = playfield_look().lane_colour;
        if let Some(col) = own_lane {
            lane_col = rgba(col, 1.0);
        }
        if geo.bent() {
            const PIECE: f32 = 8.0;
            let from = if turns { -w } else { -HIT_X };
            let to = lane_len
                + if boxed {
                    0.0
                } else if geo.rail.is_some() {
                    60.0
                } else {
                    HIT_X
                };
            let n = ((to - from) / PIECE).ceil() as usize;
            for (thick, col) in [(LANE_H + 6.0, edge_col), (LANE_H, lane_col)] {
                for k in 0..n {
                    let s = from + (k as f32 + 0.5) * PIECE;
                    // Extend by max neighbor delta * thick / 2 so tight outer corners don't tear.
                    let a = |s: f32| geo.at(s, 0.0).2;
                    let turn = (a(s + PIECE) - a(s)).abs().max((a(s) - a(s - PIECE)).abs());
                    lane_rect(
                        c,
                        geo.at(s, 0.0),
                        PIECE + 1.0 + turn * thick / 2.0,
                        thick,
                        col,
                    );
                }
            }
            for &(a, l, _, seam) in &geo.cracks {
                for s in [a, a + l] {
                    lane_rect(c, geo.at(s, 0.0), 3.0, LANE_H + 6.0, rgba(0x08080b, seam));
                }
            }
        } else {
            let (lane_x, lane_w) = if turns { (-w, 3.0 * w) } else { (0.0, w) };
            let glow = if kiai { 0.75 + 0.25 * pulse } else { 0.0 };
            if black
                || radar
                || own_lane.is_some()
                || !skin_lane(c, lane_x, lane_w, skin_lane_tint, glow)
            {
                draw_lane(c, lane_x, lane_w, lane_col, edge_col);
            }
        }
        for cr in self.game.crumbs() {
            let age = ((t - cr.at()) / 1000.0) as f32;
            if !(0.0..0.7).contains(&age) {
                continue;
            }
            for k in 0..1 + (4.0 * cr.size()).round() as usize {
                let h = |j: f64| hash01(cr.at() + k as f64 * 5.3 + j) as f32;
                let s = cr.start() * lane_len + cr.length() * h(0.1);
                let (x, y, a) = geo.at(s, cr.shift().signum() * (LANE_H / 2.0 + 3.0));
                let (vx, vy) = (
                    (h(0.2) * 2.0 - 1.0) * 70.0,
                    cr.shift().signum() * (30.0 + 60.0 * h(0.3)),
                );
                let p = (
                    x + vx * age,
                    y + vy * age + 700.0 * age * age,
                    a + (h(0.4) * 2.0 - 1.0) * 8.0 * age,
                );
                let side = 3.0 + 6.0 * cr.size() * h(0.5);
                let col = tint(edge_col, WHITE, 0.3);
                lane_rect(
                    c,
                    p,
                    side,
                    side,
                    [col[0], col[1], col[2], col[3] * (1.0 - age / 0.7)],
                );
            }
        }
        if let Some((entry, exit)) = portal {
            for (s, col) in [(entry, 0xff8a3d), (exit, 0x4fb4ff)] {
                let p = geo.at(s, 0.0);
                c.glow(p.0, p.1, 22.0, 20.0, rgba(col, 0.3 + 0.2 * pulse));
                lane_rect(c, p, 7.0, LANE_H * 0.9, rgba(col, 0.9));
            }
        }

        let lane_shapes = c.shapes.len();
        let first_bar = self
            .map()
            .barlines
            .partition_point(|b| b.time < vt - lookahead);
        let bars = &self.game.map().barlines[first_bar..];
        for b in bars {
            if b.time - vt > lookahead {
                break;
            }
            let timed = self.game.tko().is_some_and(|rt| rt.barline_timed(b.time));
            let s = scroll.x_of(b.time, b.velocity, timed) - HIT_X;
            let way = if crossfire {
                None
            } else {
                self.game.tko().and_then(|rt| rt.barline_dir(b.time))
            };
            if let Some([dx, dy]) = way {
                if s > -LANE_H && s < lane_len + 2.0 {
                    let (hx, hy, ..) = place(0.0, 0.0);
                    let (x, y) = (hx + s * dx as f32, hy + s * dy as f32);
                    let a = (-dy as f32).atan2(dx as f32);
                    lane_rect(c, (x, y, a), 1.6, LANE_H, rgba(WHITE, 0.28));
                }
                continue;
            }
            let shown = if crossfire {
                s > 0.0
            } else {
                s + drum > PANEL_W - HIT_X
            };
            if shown && s < lane_len + 2.0 {
                for s in if crossfire { vec![s, -s] } else { vec![s] } {
                    let (x, y, a, _) = place(s, 0.0);
                    if let Some([bw, bh]) = c.sprite_size(Sprite::Barline) {
                        c.sprite_box(
                            Sprite::Barline,
                            x,
                            y,
                            (bw * LANE_PX / 2.0).max(0.6),
                            bh * LANE_PX / 2.0,
                            rgba(WHITE, 1.0),
                        );
                        if let Some(sh) = c.shapes.last_mut() {
                            sh.angle = -a;
                        }
                    } else {
                        lane_rect(c, (x, y, a), 1.6, LANE_H, rgba(WHITE, 0.28));
                    }
                }
            }
        }
        let first_section = self.view.sections.partition_point(|s| s.0 < vt - 3000.0);
        for &(time, k, vel) in &self.view.sections[first_section..] {
            if time - vt > lookahead {
                break;
            }
            let s = s_of(time, vel);
            if s + drum > PANEL_W - HIT_X && s < lane_len + 30.0 {
                let col = if k > 1.0 {
                    0xff5a3d
                } else if k < 1.0 {
                    0x4fb4ff
                } else {
                    WHITE
                };
                let (x, y, a, _) = place(s, 0.0);
                lane_rect(c, (x, y, a), 4.0, LANE_H, rgba(col, 0.8));
                let (lx, ly, ..) = place(s + 18.0, -LANE_H / 2.0 + 10.0);
                texts.push((lx, ly - 4.0, 8.0, rgba(col, 1.0), format!("x{k}")));
            }
        }

        if radar {
            let b = sweep * lane_len;
            for d in if crossfire {
                vec![1.0, -1.0]
            } else {
                vec![1.0]
            } {
                for k in 0..14 {
                    let back = b - 6.0 * k as f32 - 3.0;
                    if back > 0.0 {
                        let (x, y, a, _) = place(d * back, 0.0);
                        lane_rect(
                            c,
                            (x, y, a),
                            6.5,
                            LANE_H,
                            rgba(RADAR_COL, 0.16 * (1.0 - k as f32 / 14.0).powi(2)),
                        );
                    }
                }
                let (x, y, a, _) = place(d * b, 0.0);
                lane_rect(c, (x, y, a), 9.0, LANE_H, rgba(RADAR_COL, 0.2));
                lane_rect(c, (x, y, a), 2.5, LANE_H, rgba(0xc8ffe0, 0.95));
            }
        }

        draw_hit_target(c);
        if kiai {
            c.glow(HIT_X, LANE_Y, NOTE_R, 30.0, rgba(0xffb347, 0.25 * pulse));
        }
        if let Some((j, at)) = self
            .last_judge()
            .filter(|_| !self.view.hidden.has(Part::Judgements))
        {
            let a = (1.0 - (t - at) / 220.0).clamp(0.0, 1.0) as f32;
            if a > 0.0 && j != Judge::Miss && splashes(j) && playfield_look().hit_flash {
                c.glow(HIT_X, LANE_Y, NOTE_R + 2.0, 26.0, rgba(j.color(), 0.55 * a));
            }
        }

        let first = self.view.decoys.partition_point(|n| n.time < vt);
        for (k, n) in self.view.decoys.iter().enumerate().skip(first) {
            if n.time - vt > lookahead {
                break;
            }
            let s = s_of(n.time, n.velocity);
            let a = DECOY_ALPHA
                * note_alpha(s)
                * radar_lit(s, n.time, n.velocity)
                * smooth(0.22, 0.38, (s / lane_len) as f64) as f32;
            if a > 0.01 && s < lane_len + BIG_R {
                draw_hit(
                    c,
                    s,
                    n,
                    k,
                    self.view.decoy_flows[k],
                    if n.kind == Kind::Don { don } else { kat },
                    a,
                    NoteFx::default(),
                );
            }
        }

        if let Some(d) = self.game.defense() {
            let bucket = (vt / 40.0).floor() as u32;
            for (k, tw) in d.towers.iter().enumerate() {
                let (x, y, _, size) = place(tw.s(), tw.side());
                let since = (vt - (tw.from() - TOWER_LEAD_MS)) as f32;
                let left = (1.0 - ((vt - tw.to()) / 1000.0) as f32).clamp(0.0, 1.0);
                if since < 0.0 || left <= 0.0 {
                    continue;
                }
                let col = team_colour(tw.who());
                let shoots = if tw.kat() { KAT } else { DON };
                let busy = vt < tw.to();
                let a = (since / 200.0).min(1.0) * if busy { 1.0 } else { 0.5 * left };
                let fire = tw
                    .notes()
                    .iter()
                    .map(|&i| note_s(i))
                    .filter(|&s| s <= tw.s() && s > tw.s() - 45.0)
                    .map(|s| 1.0 - (tw.s() - s) / 45.0)
                    .fold(0.0, f32::max);
                let h = |j: u32| glitch_hash(k as u32, bucket, j);
                let jit = if h(1) < 0.2 + 0.7 * fire {
                    (h(2) - 0.5) * (3.0 + 8.0 * fire) * size
                } else {
                    0.0
                };
                let (r, slip) = (
                    20.0 * size,
                    (2.0 + 7.0 * fire + if h(3) < 0.1 { 3.0 } else { 0.0 }) * size,
                );
                let (bx, by, bw) = (x - r + jit, y - r, 2.0 * r);
                c.rect(bx - slip, by, bw, bw, rgba(SPLIT_RED, 0.5 * a));
                c.rect(bx + slip, by, bw, bw, rgba(SPLIT_CYAN, 0.5 * a));
                c.rect(bx, by, bw, bw, rgba(0x0b0b10, 0.95 * a));
                for (ex, ey, ew, eh) in [
                    (bx, by, bw, 1.5),
                    (bx, by + bw - 1.5, bw, 1.5),
                    (bx, by, 1.5, bw),
                    (bx + bw - 1.5, by, 1.5, bw),
                ] {
                    c.rect(ex, ey, ew, eh, rgba(col, a));
                }
                let px = 8.0 * size;
                for j in 0..4u32 {
                    if h(10 + j) > 0.25 - 0.25 * fire {
                        let (ox, oy) = ((j % 2) as f32, (j / 2) as f32);
                        c.rect(
                            x - px + ox * px + jit,
                            y - px + oy * px,
                            px - 0.6,
                            px - 0.6,
                            rgba(shoots, a),
                        );
                    }
                }
                if fire > 0.0 {
                    for j in 0..3u32 {
                        let ty = by + h(20 + j) * bw;
                        let reach = (6.0 + 14.0 * h(24 + j)) * fire * size;
                        c.rect(
                            bx - reach,
                            ty,
                            bw + 2.0 * reach,
                            1.5 * size,
                            rgba(if j % 2 == 0 { TEAR_RED } else { TEAR_CYAN }, fire),
                        );
                    }
                }
            }
            if let Some(st) = d.state.filter(|st| st.shield > 0) {
                let (x, y, _, size) = place(0.0, 0.0);
                let ring = (BIG_R + 9.0) * size;
                let bright = (0.45 + 0.15 * st.shield as f32).min(1.0);
                for j in 0..16u32 {
                    if glitch_hash(j, bucket, 40) < 0.12 {
                        continue;
                    }
                    let ang = j as f32 * std::f32::consts::TAU / 16.0;
                    let off = if glitch_hash(j, bucket, 41) < 0.1 {
                        3.0 * size
                    } else {
                        0.0
                    };
                    let (sx, sy) = (x + ang.cos() * (ring + off), y + ang.sin() * (ring + off));
                    c.rect(
                        sx - 2.5 * size,
                        sy - 2.5 * size,
                        5.0 * size,
                        5.0 * size,
                        rgba(SPLIT_CYAN, bright),
                    );
                }
            }
        }

        let mut flying: Vec<(f32, bool, u32)> = Vec::new();
        let behind = |r: f32| if boxed { r - HIT_X } else { left_edge - r };
        let on_lane = |s: f32, r: f32| s > behind(r) && s < lane_len + r;
        let map_spinner = crate::skin::map_has_spinner_warning();
        let over =
            |n: &beatmap::Note| n.kind == Kind::Roll || (map_spinner && n.kind == Kind::Swell);
        let main_beat = self.game.main_beat();
        let sm = self.game.map().meta.slider_multiplier;
        let popup = |n: &beatmap::Note| {
            popup(
                n,
                vt,
                lane_len,
                scroll.speed,
                main_beat,
                sm,
                beatmap::control_point_at(&self.game.map().control_points, n.time).sv,
            )
        };
        if let Some(rt) = self.game.tko() {
            let (hx, hy, _, _) = place(0.0, 0.0);
            for (table, w) in rt.shown_paths(vt) {
                let mut d = 0.0;
                while d < table.len() {
                    let [px, py] = table.at(d);
                    c.circle(hx + px, hy + py, 1.6, rgba(WHITE, 0.22 * w), [0.0; 4], 0.0);
                    d += 9.0;
                }
            }
        }
        // Approach paths from behind the drum and negative-#SCROLL notes draw over the drum panel.
        let mut on_path: Vec<(f32, bool, usize, u8, u32, f32, NoteFx)> = Vec::new();
        let over_panel = |fx: &NoteFx| !crossfire && fx.path.is_some_and(|p| p[2] > 0.0);
        let from_left = |vel: f64, s: f32| !crossfire && vel < 0.0 && s < 0.0;
        let mut above_shapes: Vec<std::ops::Range<usize>> = Vec::new();
        let fakes_on: Vec<usize> = {
            let f = &self.game.map().fakes;
            let from = f.partition_point(|n| n.time <= vt);
            let to = f.partition_point(|n| n.time <= vt + lookahead);
            (from..to).collect()
        };
        for &k in fakes_on.iter().rev() {
            let n = &self.game.map().fakes[k];
            let r = if n.big { BIG_R } else { NOTE_R };
            let s = s_of(n.time, n.velocity);
            if !on_lane(s, r) {
                continue;
            }
            let a = note_alpha(s) * radar_lit(s, n.time, n.velocity);
            let mut nfx = self.tko().and_then(|rt| rt.fake(k, vt)).unwrap_or_default();
            nfx.path = self.tko().and_then(|rt| rt.fake_path(k, vt, s, lane_len));
            if a > 0.01 && !nfx.hidden {
                let col = if n.kind == Kind::Kat { kat } else { don };
                if over_panel(&nfx) || from_left(n.velocity, s) {
                    on_path.push((s, true, k, 1, col, a, nfx));
                } else {
                    let from = c.shapes.len();
                    draw_hit(c, s, n, k, 1, col, a, nfx);
                    if nfx.above {
                        above_shapes.push(from..c.shapes.len());
                    }
                }
            }
        }
        let mut order = DrawOrder::take();
        back_to_front(
            &self.view.visible,
            &self.game.map().notes,
            over,
            &mut order.0,
        );
        let fly_style = playfield_look().hit_fly_style;
        let fly_ms = hit_fly_duration_ms(fly_style);
        for &i in &order.0 {
            let n = &self.game.map().notes[i];
            let st = &self.game.state()[i];
            let r = if n.big { BIG_R } else { NOTE_R };
            match n.kind {
                Kind::Don | Kind::Kat => {
                    let col = match n.special {
                        beatmap::Special::Kadon => KADON,
                        beatmap::Special::Bomb => BOMB,
                        beatmap::Special::Adlib => ADLIB,
                        _ if n.kind == Kind::Don => don,
                        _ => kat,
                    };
                    if n.special == beatmap::Special::Adlib && st.judged().is_none() {
                        continue;
                    }
                    if n.special == beatmap::Special::Bomb && st.judged().is_some() {
                        burst(c, t - st.judged_at());
                        continue;
                    }
                    match st.judged() {
                        Some(Judge::Great | Judge::Ok)
                            if self.view.hidden.has(Part::HitAnimation) || fly_ms <= 0.0 => {}
                        Some(Judge::Great)
                            if self.game.defense().is_some_and(|d| d.shot[i].is_some()) => {}
                        Some(Judge::Great | Judge::Ok) => {
                            let p = ((t - st.judged_at()) / fly_ms).clamp(0.0, 1.0) as f32;
                            if p < 1.0 {
                                flying.push((p, n.big, col));
                            }
                        }
                        judged => {
                            let s = note_s(i);
                            let theirs = self
                                .defense()
                                .filter(|d| d.owner[i] as usize != d.me)
                                .map(|d| team_colour(d.owner[i] as usize));
                            if theirs.is_some() && s < 0.0 {
                                continue;
                            }
                            if let Some(d) = self.game.defense() {
                                let bucket = (vt / 40.0).floor() as u32;
                                if let Some(tw) = d.shot[i].and_then(|k| d.towers.get(k as usize))
                                    && s <= tw.s()
                                {
                                    let k = (tw.s() - s) / 45.0;
                                    if k < 1.0 {
                                        let (x, y, _, size) = place(s, 0.0);
                                        let (tx, ty, _, _) = place(tw.s(), tw.side());
                                        let fade = 1.0 - k;
                                        for j in 0..7u32 {
                                            let u = j as f32 / 6.0;
                                            let wob = (glitch_hash(i as u32, bucket, j) - 0.5)
                                                * 6.0
                                                * size;
                                            let pc = [SPLIT_RED, SPLIT_CYAN, team_colour(tw.who())]
                                                [j as usize % 3];
                                            c.rect(
                                                tx + (x - tx) * u - 1.5 * size,
                                                ty + (y - ty) * u - 1.5 * size + wob,
                                                3.0 * size,
                                                3.0 * size,
                                                rgba(pc, fade),
                                            );
                                        }
                                        for j in 0..10u32 {
                                            let ang = glitch_hash(i as u32, j, 50)
                                                * std::f32::consts::TAU;
                                            let dist = (r * 0.4
                                                + (8.0 + 26.0 * glitch_hash(i as u32, j, 51)) * k)
                                                * size;
                                            let pc =
                                                [col, SPLIT_RED, SPLIT_CYAN, WHITE][j as usize % 4];
                                            let px = (2.0 + 3.0 * glitch_hash(i as u32, j, 52))
                                                * fade
                                                * size;
                                            c.rect(
                                                x + ang.cos() * dist - px / 2.0,
                                                y + ang.sin() * dist - px / 2.0,
                                                px,
                                                px,
                                                rgba(pc, fade),
                                            );
                                        }
                                    }
                                    continue;
                                }
                            }
                            if on_lane(s, r) {
                                let a = if judged.is_some() {
                                    0.4
                                } else {
                                    note_alpha(s) * radar_lit(s, n.time, n.velocity)
                                };
                                let mut nfx =
                                    self.tko().and_then(|r| r.note(i, vt)).unwrap_or_default();
                                nfx.path = self.tko().and_then(|r| r.note_path(i, vt, s, lane_len));
                                if a > 0.01 && !nfx.hidden {
                                    let a = if theirs.is_some() { 0.3 * a } else { a };
                                    if over_panel(&nfx) || from_left(n.velocity, s) {
                                        on_path.push((
                                            s,
                                            false,
                                            i,
                                            self.game.flows()[i],
                                            col,
                                            a,
                                            nfx,
                                        ));
                                    } else {
                                        let from = c.shapes.len();
                                        draw_hit(c, s, n, i, self.game.flows()[i], col, a, nfx);
                                        if nfx.above {
                                            above_shapes.push(from..c.shapes.len());
                                        }
                                    }
                                    if let Some(ring) = theirs {
                                        let (x, y, _, size) = place(side_of(n.kind, s), 0.0);
                                        c.ring(x, y, (r + 2.0) * size, rgba(ring, 0.8 * a), 2.0);
                                    }
                                }
                                let ping =
                                    radar_age(s, radar_u(n.time, n.velocity), lane_len, sweep)
                                        .filter(|&age| {
                                            radar
                                                && judged.is_none()
                                                && s > RADAR_NEAR
                                                && age < 0.35
                                        });
                                if let Some(age) = ping {
                                    let (x, y, _, size) = place(side_of(n.kind, s), 0.0);
                                    let k = age / 0.35;
                                    let fade = note_alpha(s) * (1.0 - k);
                                    let sprite = if n.big {
                                        Sprite::BigCircle
                                    } else {
                                        Sprite::HitCircle
                                    };
                                    c.light(
                                        sprite,
                                        x,
                                        y,
                                        r * size,
                                        rgba(WHITE, 0.25 * fade * (1.0 - k)),
                                    );
                                    c.ring(
                                        x,
                                        y,
                                        (r + 3.0 + 16.0 * k) * size,
                                        rgba(RADAR_COL, 0.85 * fade),
                                        1.0 + 2.5 * (1.0 - k),
                                    );
                                }
                            }
                        }
                    }
                }
                Kind::Roll => {
                    if st.finished() && st.judged_at().is_infinite() {
                        continue;
                    }
                    let pop = popup(n);
                    let fake = n.fake_len > 0.0;
                    // Tiny positive fake rolls disappear at the drum in osu!stable rather than scrolling past.
                    if n.tiny && !fake && vt >= n.time {
                        continue;
                    }
                    let live = fake && pop.is_none();
                    let lands = n.time - n.fake_len;
                    let shift = if live { fake_freeze(n, vt) } else { 0.0 };
                    let at = |time: f64| note_s_at(i, time + shift, n.velocity);
                    let s0 = pop.map_or_else(|| at(n.time), |p| p.0);
                    let mut fake_a = pop.map_or(1.0, |p| p.2);
                    let landed = live && vt >= lands;
                    if landed {
                        let p = ((vt - lands) / FAKE_FADE_MS) as f32;
                        if p >= 1.0 {
                            continue;
                        }
                        fake_a = 1.0 - p;
                    }
                    if fake_a < 0.01 {
                        continue;
                    }
                    let (s_cap, s1) = match pop {
                        Some((s, d, _)) => (s - d, s + d),
                        None => (at(n.time - n.fake_len), at(n.end_time + n.fake_len)),
                    };
                    if s1 < left_edge - r || s0 > lane_len + r {
                        continue;
                    }
                    let (s0, s1) = if boxed {
                        (s0.max(behind(r)), s1.min(lane_len))
                    } else {
                        (s0, s1)
                    };
                    let a = if memory_over {
                        0.0
                    } else {
                        fade_in(s0) * fake_a
                    };
                    let body_r = r * 0.86;
                    let way_at = self
                        .game
                        .tko()
                        .and_then(|rt| rt.note_dir(i))
                        .map(|[dx, dy]| {
                            let (hx, hy, ..) = place(0.0, 0.0);
                            move |s: f32| (hx + s * dx as f32, hy + s * dy as f32)
                        });
                    if let Some(way_at) = &way_at {
                        for (rr, col) in [(body_r + 2.5, rgba(WHITE, a)), (body_r, rgba(ROLL, a))] {
                            segment(c, way_at(s0), way_at(s1), rr, col);
                        }
                    } else if bent {
                        // Deduplicate overlapping bent-lane roll segments so stacked gimmick rolls don't exceed GPU shape limits.
                        let (from, to) = (s0.max(-HIT_X - r), s1.min(lane_len + r));
                        let steps = ((to - from) / 6.0).ceil().max(1.0) as usize;
                        let along = |k: usize| from + (to - from) * k as f32 / steps as f32;
                        let at = |s: f32| {
                            let p = place(s, 0.0);
                            (p.0, p.1)
                        };
                        let cell = |s: f32| ((s + HIT_X + BIG_R) / BODY_CELL).max(0.0) as usize;
                        let pieces: Vec<_> = (0..steps)
                            .filter(|&k| {
                                let mid = (along(k) + along(k + 1)) / 2.0;
                                !body_laid.get(cell(mid)).is_some_and(|&laid| laid)
                            })
                            .map(|k| (at(along(k)), at(along(k + 1))))
                            .collect();
                        for (rr, col) in [(body_r + 2.5, rgba(WHITE, a)), (body_r, rgba(ROLL, a))] {
                            for (p0, p1) in &pieces {
                                if (p1.0 - p0.0).hypot(p1.1 - p0.1) < 20.0 {
                                    segment(c, *p0, *p1, rr, col);
                                }
                            }
                        }
                        if a >= 0.99 {
                            for k in 0..steps {
                                let mid = (along(k) + along(k + 1)) / 2.0;
                                if let Some(laid) = body_laid.get_mut(cell(mid)) {
                                    *laid = true;
                                }
                            }
                        }
                    } else if let Some([_, sy]) = c.sprite_size(Sprite::RollMiddle) {
                        let (x0, x1) = (HIT_X + s0, HIT_X + s1);
                        c.sprite_box(
                            Sprite::RollMiddle,
                            (x0 + x1) / 2.0,
                            LANE_Y,
                            (x1 - x0) / 2.0,
                            r * sy,
                            rgba(ROLL, a),
                        );
                        if let Some([ex, ey]) = c.sprite_size(Sprite::RollEnd) {
                            let xe = if fake { HIT_X + s_cap } else { x1 };
                            c.sprite_box(
                                Sprite::RollEnd,
                                xe + r * ex,
                                LANE_Y,
                                r * ex,
                                r * ey,
                                rgba(ROLL, a),
                            );
                        }
                    } else {
                        c.capsule(
                            [HIT_X + s0, HIT_X + s1],
                            LANE_Y,
                            body_r,
                            rgba(ROLL, a),
                            rgba(WHITE, a),
                            2.5,
                        );
                        if fake {
                            c.circle(
                                HIT_X + s_cap,
                                LANE_Y,
                                body_r,
                                rgba(ROLL, a),
                                rgba(WHITE, a),
                                2.5,
                            );
                        }
                    }
                    if landed {
                        continue;
                    }
                    // Merge ticks closer than TICK_GAP; gimmick rolls otherwise produce too many shapes per frame.
                    let mut drawn_at = None;
                    for (k, hit) in st.ticks().iter().enumerate() {
                        let ts = note_s_at(i, n.time + k as f64 * n.tick_spacing, n.velocity);
                        let apart = drawn_at.is_none_or(|at| ts - at >= TICK_GAP);
                        if !hit && ts > s0 && ts <= s1 && ts < lane_len && apart {
                            drawn_at = Some(ts);
                            let (x, y) = match &way_at {
                                Some(way_at) => way_at(ts),
                                None => {
                                    let (x, y, ..) = place(ts, 0.0);
                                    (x, y)
                                }
                            };
                            if !c.sprite(Sprite::RollTick, x, y, NOTE_R, rgba(WHITE, a)) {
                                c.circle(x, y, 4.0, rgba(WHITE, 0.85 * a), rgba(WHITE, 0.0), 0.0);
                            }
                        }
                    }
                    let (x, y, _, size) = place(s0, 0.0);
                    let (x, y) = way_at.as_ref().map_or((x, y), |way_at| way_at(s0));
                    if !skin_note(c, x, y, r * size, n.big, ROLL, a) {
                        c.circle(
                            x,
                            y,
                            r * size,
                            rgba(ROLL, a),
                            rgba(WHITE, a),
                            r * size * 0.1,
                        );
                    }
                }
                Kind::Swell => {
                    let fuse = n.special == beatmap::Special::Fuse;
                    if st.finished() {
                        if fuse && st.judged() == Some(Judge::Miss) {
                            burst(c, t - st.judged_at());
                        }
                        if st.judged() == Some(Judge::Great) {
                            let p = ((t - st.judged_at()) / 300.0).clamp(0.0, 1.0) as f32;
                            if p < 1.0 {
                                c.ring(
                                    HIT_X,
                                    LANE_Y,
                                    52.0 + 40.0 * p,
                                    rgba(SWELL, 1.0 - p),
                                    6.0 * (1.0 - p) + 1.0,
                                );
                            }
                        }
                        continue;
                    }
                    if vt < n.time {
                        let s = note_s_at(i, n.time, n.velocity);
                        let preempt =
                            stable_preempt(self.game.map().first_velocity * pipeline.scroll_mult());
                        let a = note_alpha(s)
                            * radar_lit(s, n.time, n.velocity)
                            * swell_fade(preempt, n.time - vt);
                        if s < lane_len + r && a > 0.01 {
                            let (x, y, _, size) = place(s, 0.0);
                            let (x, y) = match self.game.tko().and_then(|rt| rt.note_dir(i)) {
                                Some([dx, dy]) => {
                                    let (hx, hy, ..) = place(0.0, 0.0);
                                    (hx + s * dx as f32, hy + s * dy as f32)
                                }
                                None => (x, y),
                            };
                            let r = r * size;
                            let drawn =
                                if map_spinner && c.sprite_size(Sprite::SpinnerWarning).is_some() {
                                    c.sprite_box(
                                        Sprite::SpinnerWarning,
                                        x,
                                        y,
                                        NOTE_R * size,
                                        NOTE_R * size,
                                        rgba(WHITE, a),
                                    );
                                    true
                                } else {
                                    let tint = if fuse { FUSE } else { WHITE };
                                    c.sprite(Sprite::SpinnerWarning, x, y, r, rgba(tint, a))
                                };
                            if !drawn {
                                let fill = if fuse { BOMB } else { SWELL };
                                c.circle(x, y, r, rgba(fill, a), rgba(WHITE, a), r * 0.1);
                                c.ring(x, y, r * 0.55, rgba(WHITE, 0.8 * a), 3.0);
                            }
                        }
                    } else if c.sprite(
                        Sprite::SpinnerCircle,
                        HIT_X,
                        LANE_Y,
                        SPIN_R,
                        rgba(WHITE, 1.0),
                    ) {
                        let left = 1.0
                            - ((t - n.time) / (n.end_time - n.time).max(1.0)).clamp(0.0, 1.0)
                                as f32;
                        c.sprite(
                            Sprite::SpinnerApproach,
                            HIT_X,
                            LANE_Y,
                            SPIN_R * (1.0 + 1.5 * left),
                            rgba(WHITE, 1.0),
                        );
                        let left = n.required_hits.saturating_sub(st.hits());
                        texts.push((
                            HIT_X,
                            LANE_Y - 12.0,
                            24.0,
                            rgba(WHITE, 1.0),
                            left.to_string(),
                        ));
                    } else {
                        let progress = st.hits() as f32 / n.required_hits.max(1) as f32;
                        c.circle(
                            HIT_X,
                            LANE_Y,
                            SPIN_R,
                            rgba(SWELL, 0.95),
                            rgba(WHITE, 1.0),
                            4.0,
                        );
                        c.ring(
                            HIT_X,
                            LANE_Y,
                            SPIN_R + 4.0 + 14.0 * progress,
                            rgba(SWELL, 0.6),
                            3.0,
                        );
                        let left = n.required_hits.saturating_sub(st.hits());
                        texts.push((
                            HIT_X,
                            LANE_Y - 12.0,
                            24.0,
                            rgba(WHITE, 1.0),
                            left.to_string(),
                        ));
                    }
                }
            }
        }

        if self.view.kiai_effects {
            for &i in &self.view.visible {
                let n = &self.game.map().notes[i];
                let r = if n.big { BIG_R } else { NOTE_R };
                let sprite = if n.big {
                    Sprite::BigCircle
                } else {
                    Sprite::HitCircle
                };
                let mut fx = NoteFx::default();
                let (s, col, a) = match n.kind {
                    Kind::Don | Kind::Kat if self.game.state()[i].judged().is_none() => {
                        let s = note_s(i);
                        if let Some(rt) = self.game.tko() {
                            fx = rt.note(i, vt).unwrap_or_default();
                            fx.path = rt.note_path(i, vt, s, lane_len);
                        }
                        if fx.hidden {
                            continue;
                        }
                        (
                            s,
                            if n.kind == Kind::Kat {
                                flash_kat
                            } else {
                                flash_don
                            },
                            note_alpha(s) * radar_lit(s, n.time, n.velocity) * fx.opacity,
                        )
                    }
                    Kind::Roll if popup(n).is_some() => {
                        let (s, _, pa) = popup(n).unwrap();
                        (s, ROLL, if memory_over { 0.0 } else { pa })
                    }
                    Kind::Roll if !(n.fake_len > 0.0 && vt >= n.time - n.fake_len) => {
                        let s = note_s_at(i, n.time, n.velocity);
                        if let Some([dx, dy]) = self.game.tko().and_then(|rt| rt.note_dir(i)) {
                            fx.path = Some([s * dx as f32, s * dy as f32, 1.0]);
                        }
                        (s, ROLL, if memory_over { 0.0 } else { fade_in(s) })
                    }
                    _ => continue,
                };
                let flash = self.kiai_flash(vt, n.time, n.end_time) * KIAI_FLASH_ALPHA;
                let col = kiai_brighten(col);
                if flash > 0.0 && a > 0.01 && on_lane(s, r) {
                    let (x, y, _, size) = place(side_of(n.kind, s), 0.0);
                    let (hx, hy, _, _) = place(0.0, 0.0);
                    let (x, y) = tko_moved(&fx, x, y, (hx, hy));
                    c.light(sprite, x, y, r * size * fx.scale, rgba(col, flash * a));
                }
            }
            for &k in &fakes_on {
                let n = &self.game.map().fakes[k];
                let r = if n.big { BIG_R } else { NOTE_R };
                let s = s_of(n.time, n.velocity);
                let mut fx = NoteFx::default();
                if let Some(rt) = self.game.tko() {
                    fx = rt.fake(k, vt).unwrap_or_default();
                    fx.path = rt.fake_path(k, vt, s, lane_len);
                }
                if fx.hidden {
                    continue;
                }
                let a = note_alpha(s) * radar_lit(s, n.time, n.velocity) * fx.opacity;
                let flash = self.kiai_flash(vt, n.time, n.end_time) * KIAI_FLASH_ALPHA;
                let col = kiai_brighten(if n.kind == Kind::Kat {
                    flash_kat
                } else {
                    flash_don
                });
                if flash > 0.0 && a > 0.01 && on_lane(s, r) {
                    let sprite = if n.big {
                        Sprite::BigCircle
                    } else {
                        Sprite::HitCircle
                    };
                    let (x, y, _, size) = place(side_of(n.kind, s), 0.0);
                    let (hx, hy, _, _) = place(0.0, 0.0);
                    let (x, y) = tko_moved(&fx, x, y, (hx, hy));
                    c.light(sprite, x, y, r * size * fx.scale, rgba(col, flash * a));
                }
            }
        }

        if drum != 0.0 || drum_y != 0.0 {
            c.transform_since(lane_shapes, [0.0, 0.0], 1.0, drum, drum_y);
        }

        let fl_combo = match self.game.stats().combo {
            0..100 => 1.0,
            100..200 => 0.9,
            _ => 0.8,
        };
        if pipeline.has_flashlight() {
            darken_outside(c, HIT_X, LANE_Y, 190.0 * fl_combo, w);
        } else if pipeline.has_spotlight() {
            darken_outside(c, HIT_X, LANE_Y, 190.0 * fl_combo * (0.85 + 0.3 * pulse), w);
        }
        if pipeline.has_blackout() && in_kiai {
            darken_outside(c, HIT_X, LANE_Y, 70.0, w);
        }

        // Drawn after notes so passed notes slide underneath the drum panel.
        let flash = |at: f64| ((1.0 - (t - at) / 130.0).clamp(0.0, 1.0) * 0.95) as f32;
        let drum_x = if crossfire {
            for (k, f) in self.game.presses().map(flash).into_iter().enumerate() {
                if f > 0.0 {
                    let col = if k == 0 || k == 3 {
                        uni.kat()
                    } else {
                        uni.don()
                    };
                    c.glow(HIT_X, LANE_Y, NOTE_R, 18.0, rgba(col, 0.5 * f));
                }
            }
            HIT_X
        } else {
            draw_drum(c, self.game.presses().map(flash), uni.don(), uni.kat())
        };
        let over_lane = c.shapes.len();
        for (s, fake, k, flow, col, a, nfx) in on_path {
            let n = if fake {
                &self.game.map().fakes[k]
            } else {
                &self.game.map().notes[k]
            };
            let from = c.shapes.len();
            draw_hit(c, s, n, k, flow, col, a, nfx);
            if nfx.above {
                above_shapes.push(from..c.shapes.len());
            }
        }
        let combo_y = |h: f32| {
            if crossfire {
                lane_top + LANE_H + 8.0
            } else {
                LANE_Y - h / 2.0
            }
        };
        for (p, big, col) in flying {
            let Some((x, y, r, alpha)) = hit_fly_pose(fly_style, p, big, w) else {
                continue;
            };
            if uni.shape != NoteShape::Round {
                shaped_note(c, uni.shape, x, y, r, col, alpha);
            } else if !skin_note(c, x, y, r, big, col, alpha) {
                c.circle(x, y, r, rgba(col, alpha), rgba(WHITE, alpha), 3.0);
            }
        }
        if drum != 0.0 || drum_y != 0.0 {
            c.transform_since(over_lane, [0.0, 0.0], 1.0, drum, drum_y);
        }
        if self.game.stats().combo >= 2
            && !self.view.hidden.has(Part::Combo)
            && self.view.hud.place(Part::Combo).is_none()
        {
            let s = self.game.stats().combo.to_string();
            let skin_size = if s.len() > 3 { 17.0 } else { 22.0 };
            if c.number_width(Font::Combo, skin_size, &s).is_some() {
                upright.push((
                    drum_x,
                    combo_y(skin_size),
                    skin_size,
                    rgba(self.view.hud.colour(Part::Combo).unwrap_or(WHITE), 1.0),
                    Upright::Number(Font::Combo, s),
                ));
            } else {
                let size = if s.len() > 3 { 12.0 } else { 16.0 };
                let col = if crossfire { 0xe8e8f0 } else { 0x1d1d26 };
                let col = self.view.hud.colour(Part::Combo).unwrap_or(col);
                texts.push((drum_x, combo_y(size), size, rgba(col, 1.0), s));
            }
        }

        if let Some((j, at)) = self.game.last_judge().filter(|&(j, _)| {
            splashes(j)
                && !self.view.hidden.has(Part::Judgements)
                && self.view.hud.place(Part::Judgements).is_none()
        }) {
            let age = (t - at) as f32;
            if age < 450.0 {
                let a = (1.0 - age / 450.0).min(1.0);
                let sprite = match j {
                    Judge::Great => Sprite::JudgeGreat,
                    Judge::Ok => Sprite::JudgeOk,
                    Judge::Miss => Sprite::JudgeMiss,
                };
                // Lazer fits 128 px hitcircles into 95-unit notes but renders judgements 1:1.
                if let Some([_, sh]) = c.sprite_size(sprite) {
                    const JUDGE_SCALE: f32 = 128.0 / 95.0;
                    let h = 2.0
                        * NOTE_R
                        * sh
                        * JUDGE_SCALE
                        * (1.0 + 0.12 * (1.0 - age / 90.0).max(0.0));
                    upright.push((
                        HIT_X + drum,
                        LANE_Y + drum_y - h / 2.0 - age * 0.02,
                        h,
                        rgba(self.view.hud.colour(Part::Judgements).unwrap_or(WHITE), a),
                        Upright::Image(sprite),
                    ));
                } else {
                    texts.push((
                        HIT_X + drum,
                        lane_top + drum_y - 30.0 - age * 0.02,
                        15.0,
                        rgba(
                            self.view.hud.colour(Part::Judgements).unwrap_or(j.color()),
                            a,
                        ),
                        j.label().to_string(),
                    ));
                }
            }
        }

        if boxed && !geo.bent() {
            let frame = tint(rgba(0x3a3a4e, 1.0), FOCUS_COL, look.focus.max(look.aim));
            c.round_rect(
                [0.0, lane_top - 3.0],
                [w, LANE_H + 6.0],
                4.0,
                rgba(0, 0.0),
                frame,
                2.0,
            );
        }
        if boxed && look.aim > 0.0 {
            let k = 1.0 - look.call.sqrt();
            c.ring(
                HIT_X,
                LANE_Y,
                NOTE_R + 140.0 * k,
                rgba(FOCUS_COL, look.aim * (1.0 - k)),
                3.0 + 6.0 * (1.0 - k),
            );
        }
        if let Some(b) = look.burst.filter(|_| boxed) {
            c.rect(
                0.0,
                lane_top,
                w,
                LANE_H,
                rgba(WHITE, 0.22 * (1.0 - b).powi(4)),
            );
            c.ring(
                HIT_X,
                LANE_Y,
                NOTE_R + 130.0 * b.sqrt(),
                rgba(FOCUS_COL, 0.9 * (1.0 - b).powi(2)),
                2.0 + 8.0 * (1.0 - b),
            );
        }

        let mirror = pipeline.has_mirror();
        if mirror {
            c.mirror_since(start_shape, w);
        }
        let fx = if pipeline.has_flip_flop() {
            flip_flop(&self.game.map().barlines, vt)
        } else {
            1.0
        } * (std::f32::consts::PI * tko_fx.flip.clamp(0.0, 1.0)).cos();
        if fx != 1.0 {
            c.squash_x_since(start_shape, w / 2.0, fx);
        }
        let flip_x = |x: f32| w / 2.0 + ((if mirror { w - x } else { x }) - w / 2.0) * fx;
        let pivot = [flip_x(HIT_X), LANE_Y];
        let (mut angle, mut zoom, mut dx, mut dy) = (0.0f32, rail_zoom, 0.0f32, rail_drop);
        let beat_no = beats.floor() as f64;
        let mut glitch = false;
        if party {
            dy += 14.0 * (t / 650.0).sin() as f32 + 10.0 * pulse;
            dx += 6.0 * (t / 1100.0).cos() as f32;
            let age = (t - self.game.quake_at()) as f32;
            if (0.0..260.0).contains(&age) {
                let amp = 7.0 * (1.0 - age / 260.0);
                dx += amp * (age * 0.9).sin();
                dy += amp * (age * 1.3).cos();
            }
            zoom *= 1.0 + 0.05 * pulse;
            glitch = beat_phase < 0.18 && hash01(beat_no * 3.1 + 0.7) < 0.35;
            if glitch {
                dx += (hash01(beat_no * 5.3 + 0.1) as f32 - 0.5) * 44.0;
                dy += (hash01(beat_no * 6.1 + 0.2) as f32 - 0.5) * 12.0;
            }
        }
        if pipeline.has_tilt() {
            angle += 0.11 * (PI * beats).cos();
        }
        if pipeline.has_spin() {
            angle += TAU * (vt / 24_000.0).rem_euclid(1.0) as f32;
        }
        if pipeline.has_barrel_roll() {
            let i = self.game.kiai_starts().partition_point(|&(k, _)| k <= vt);
            if let Some(&(k, b)) = i
                .checked_sub(1)
                .and_then(|i| self.game.kiai_starts().get(i))
                && vt - k < 2.0 * b
            {
                angle += TAU * smooth(0.0, 2.0 * b, vt - k) as f32;
            }
        }
        angle += tko_fx.rotation.to_radians();
        zoom *= tko_fx.zoom;
        dx += tko_fx.x;
        dy += tko_fx.y;
        let mut dest = pivot;
        if crossfire {
            dest = [w / 2.0, LANE_Y];
        }
        if pipeline.has_spin() {
            dest = [w / 2.0, 240.0];
        }
        if pipeline.has_mania() {
            angle -= PI / 2.0;
            zoom *= 0.85;
            dest = [w / 2.0, 290.0];
        }
        // HUD attachments ignore sway/tilt/spin so attached elements don't jitter.
        let mania = pipeline.has_mania();
        let (boxes, path, half) = field_boxes(&FieldView {
            w,
            rail: geo.rail.as_ref(),
            lane_len,
            flip: &flip_x,
            pivot,
            turned: if mania { -PI / 2.0 } else { 0.0 },
            zoom: rail_zoom * if mania { 0.85 } else { 1.0 },
            dest: [dest[0], dest[1] + rail_drop],
            whole_width: crossfire,
            spinning: pipeline.has_spin(),
        });
        self.ease_field_boxes(boxes, t);
        let plain = geo.rail.is_none() && !mania && !crossfire;
        self.view.lane_path = if plain { Vec::new() } else { path };
        self.view.lane_half = half;
        let dest = [dest[0] + dx, dest[1] + dy];
        let lifted = lift_shapes(c, &above_shapes);
        let size = [fx, 1.0];
        crate::tko::screen::local(c, start_shape, &tko_fx, pivot, size);
        let size = [
            size[0] * tko_fx.stretch_x * zoom,
            size[1] * tko_fx.stretch_y * zoom,
        ];
        if angle != 0.0 || zoom != 1.0 || dest != pivot {
            c.rotate_since(start_shape, pivot, angle, zoom, dest);
        }
        let home = [dest[0] - tko_fx.x, dest[1] - tko_fx.y];
        let unmove = crate::tko::screen::Unmove {
            from: dest,
            angle: -tko_fx.rotation.to_radians(),
            zoom: if tko_fx.zoom.abs() > 1e-3 {
                1.0 / tko_fx.zoom
            } else {
                1.0
            },
            to: home,
        };
        crate::tko::screen::copies(c, start_shape, &tko_fx, [w / 2.0, home[1]], unmove, size);
        crate::tko::screen::screen(c, start_shape, &tko_fx, vt, size);
        if !lifted.is_empty() {
            let from = c.shapes.len();
            c.shapes.extend(lifted);
            if angle != 0.0 || zoom != 1.0 || dest != pivot {
                c.rotate_since(from, pivot, angle, zoom, dest);
            }
        }
        if let Some((b, k)) = branch {
            let y = band_top + band_h + LYRIC_GAP;
            let name = taiko_logic::branch::NAMES[usize::from(b)].to_uppercase();
            let col = mix(WHITE, BRANCH_COLS[usize::from(b)], 0.6);
            c.text(
                BRANCH_LABEL_X + 1.0,
                y + 1.0,
                LYRIC_SIZE,
                rgba(0, 0.8 * k),
                &name,
            );
            c.text(BRANCH_LABEL_X, y, LYRIC_SIZE, rgba(col, k), &name);
        }
        if let Some(line) = self.game.tko().and_then(|rt| rt.lyric(vt)) {
            let y = band_top + band_h + LYRIC_GAP;
            c.text_centered(w / 2.0 + 1.0, y + 1.0, LYRIC_SIZE, rgba(0, 0.8), line);
            c.text_centered(w / 2.0, y, LYRIC_SIZE, rgba(WHITE, 1.0), line);
        }
        let [x0, y0, x1, y1] = local_zone;
        let (x0, x1) = (flip_x(x0).min(flip_x(x1)), flip_x(x0).max(flip_x(x1)));
        self.view.zone = Some(turned_box(
            [x0, y0, x1 - x0, y1 - y0],
            pivot,
            angle,
            zoom,
            dest,
        ));
        let (sin, cos) = angle.sin_cos();
        let moved = |x: f32, y: f32, size: f32| {
            let (rx, ry) = (
                (flip_x(x) - pivot[0]) * zoom,
                (y + size / 2.0 - pivot[1]) * zoom,
            );
            (
                dest[0] + rx * cos - ry * sin,
                dest[1] + rx * sin + ry * cos - size * zoom / 2.0,
                size * zoom,
            )
        };
        for (x, y, size, color, what) in upright {
            let (x, y, size) = moved(x, y, size);
            match what {
                Upright::Number(font, s) => {
                    if let Some(nw) = c.number_width(font, size, &s) {
                        c.number(font, x - nw / 2.0, y, size, color, &s);
                    }
                }
                Upright::Image(sprite) => {
                    if let Some([sw, sh]) = c.sprite_size(sprite) {
                        c.sprite_box(
                            sprite,
                            x,
                            y + size / 2.0,
                            size / 2.0 * sw / sh,
                            size / 2.0,
                            color,
                        );
                    }
                }
            }
        }
        for (x, y, size, color, text) in texts {
            let (x, y, size) = moved(x, y, size);
            c.text_centered(x, y, size, color, &text);
        }
        if glitch {
            let end = c.shapes.len();
            for (tint, off) in [([1.0, 0.15, 0.3], -5.0), ([0.1, 0.9, 1.0], 5.0)] {
                for i in start_shape..end {
                    let mut sh = c.shapes[i];
                    if sh.half[0] > 150.0 {
                        continue;
                    }
                    sh.center[0] += off;
                    sh.fill = [tint[0], tint[1], tint[2], sh.fill[3] * 0.3];
                    sh.border = [tint[0], tint[1], tint[2], sh.border[3] * 0.3];
                    c.shapes.push(sh);
                }
            }
        }
        if pipeline.has_echo() {
            self.draw_echo(c, vt, w, uni);
        }
    }

    pub(super) fn echo_bars(&self, t: f64) -> Option<[(f64, f64); 2]> {
        let bars = &self.game.map().barlines;
        let fallback =
            4.0 * beatmap::control_point_at(&self.game.map().control_points, t).beat_length;
        let len_of = |i: usize| {
            bars.get(i + 1)
                .map_or(fallback, |b| b.time - bars[i].time)
                .max(1.0)
        };
        match bar_at(bars, t, fallback) {
            Some((i, start, len)) => Some([
                (start, len),
                (
                    start + len,
                    if i + 1 < bars.len() {
                        len_of(i + 1)
                    } else {
                        fallback
                    },
                ),
            ]),
            None => {
                let first = bars.first()?.time;
                let len = len_of(0);
                Some([(first - len, len), (first, len)])
            }
        }
    }

    pub(super) fn draw_echo(&self, c: &mut Canvas, vt: f64, w: f32, uni: &Universe) {
        let Some([(start, len), (next, next_len)]) = self.echo_bars(vt) else {
            return;
        };
        let p = ((vt - start) / len).clamp(0.0, 1.0);
        let fade = (smooth(0.0, 0.05, p) * (1.0 - smooth(0.94, 1.0, p))) as f32;
        let p = p as f32;
        let (x0, x1) = (HIT_X, w - 120.0);
        let x_at = |f: f32| x0 + (x1 - x0) * f;
        let line = rgba(0x4a4a60, fade);
        c.rect(x0, ECHO_Y - 0.75, x1 - x0, 1.5, line);
        for x in [x0, x1] {
            c.rect(x - 0.75, ECHO_Y - 5.0, 1.5, 10.0, line);
        }
        let notes = &self.game.map().notes;
        let from = notes.partition_point(|n| n.time < next - 1.0);
        for n in notes[from..]
            .iter()
            .take_while(|n| n.time < next + next_len - 1.0)
        {
            let col = match n.kind {
                _ if n.extra() => continue,
                Kind::Don => uni.don(),
                Kind::Kat => uni.kat(),
                _ => continue,
            };
            let f = ((n.time - next) / next_len) as f32;
            let (x, r) = (x_at(f), if n.big { 8.5 } else { 5.5 });
            let age = (p - f) * len as f32;
            if age >= 0.0 {
                c.circle(x, ECHO_Y, r + 0.5, rgba(col, fade), rgba(WHITE, fade), 1.5);
                if age < ECHO_RING_MS {
                    let k = age / ECHO_RING_MS;
                    c.ring(
                        x,
                        ECHO_Y,
                        r + 3.0 + 10.0 * k,
                        rgba(col, 0.8 * (1.0 - k) * fade),
                        1.0 + 2.0 * (1.0 - k),
                    );
                }
            } else {
                c.circle(x, ECHO_Y, r, rgba(col, 0.6 * fade), rgba(col, 0.0), 0.0);
            }
        }
        c.rect(
            x_at(p) - 1.0,
            ECHO_Y - 11.0,
            2.0,
            22.0,
            rgba(WHITE, 0.85 * fade),
        );
    }

    // Matches osu!stable UpdateKiai: uses first red line's beat grid map-wide within KIAI_FLASH_REACH beats.
    pub(super) fn kiai_flash(&self, t: f64, start: f64, end: f64) -> f32 {
        let Some(first) = self.game.map().control_points.first() else {
            return 0.0;
        };
        let beat = first.beat_origin
            + ((t - first.beat_origin) / first.beat_length).floor() * first.beat_length;
        if !beatmap::control_point_at(&self.game.map().control_points, beat).kiai
            || start - beat > KIAI_FLASH_REACH * first.beat_length
        {
            return 0.0;
        }
        let len = (first.beat_length * 0.75).floor().min(end - beat);
        if len <= 0.0 || t - beat >= len {
            return 0.0;
        }
        1.0 - ((t - beat) / len) as f32
    }

    /// Ignored while paused so vsync lead jitter does not shake the frozen lane.
    pub fn set_visual_offset(&mut self, ms: f64) {
        if self.game.paused().is_none() {
            self.view.visual_offset = ms;
        }
    }

    pub(super) fn visual_time(&self) -> f64 {
        if self.view.visual_offset == 0.0 {
            self.game.time()
        } else {
            self.game
                .speed()
                .map(self.game.raw_time() - self.game.offset() + self.view.visual_offset)
        }
    }

    pub(super) fn draw_defense(&self, c: &mut Canvas, t: f64, w: f32) {
        let (Some(d), Some(left), Some((turn, wait))) = (
            self.game.defense(),
            self.game.lives_left(),
            self.game.defense_turn_at(t),
        ) else {
            return;
        };
        let st = d.state.unwrap_or_default();
        let bucket = (t / 40.0).floor() as u32;
        let slow = (1.0 - self.slow_factor(t)) as f32 * 2.0;
        if slow > 0.0 {
            let roll = (bucket % 4) as f32;
            let mut ly = roll;
            while ly < VIRTUAL_HEIGHT {
                c.rect(0.0, ly, w, 1.0, rgba(SPLIT_CYAN, 0.07 * slow));
                ly += 4.0;
            }
        }
        if let Some(&(at, who, _)) = d
            .feed
            .last()
            .filter(|e| (0.0..GLITCH_MS).contains(&(t - e.0)))
        {
            let k = 1.0 - ((t - at) / GLITCH_MS) as f32;
            for j in 0..5u32 {
                let ty = glitch_hash(j, bucket, 70) * VIRTUAL_HEIGHT;
                let th = 1.0 + 5.0 * glitch_hash(j, bucket, 71);
                let tx = (glitch_hash(j, bucket, 72) - 0.5) * 60.0;
                let col = [TEAR_RED, TEAR_CYAN, team_colour(who)][j as usize % 3];
                c.rect(tx, ty, w, th, rgba(col, 0.55 * k));
            }
        }
        let hurt = (1.0 - ((t - d.lost_at) / GLITCH_MS) as f32).clamp(0.0, 1.0);
        let shake = if hurt > 0.0 {
            (glitch_hash(1, bucket, 80) - 0.5) * 10.0 * hurt
        } else {
            0.0
        };
        let (pw, ph, x0, y0) = (260.0, 46.0, w / 2.0 - 130.0 + shake, 8.0);
        if hurt > 0.0 {
            let slip = 3.0 + 4.0 * hurt;
            c.round_rect(
                [x0 - slip, y0],
                [pw, ph],
                8.0,
                rgba(SPLIT_RED, 0.45 * hurt),
                rgba(0, 0.0),
                0.0,
            );
            c.round_rect(
                [x0 + slip, y0],
                [pw, ph],
                8.0,
                rgba(SPLIT_CYAN, 0.45 * hurt),
                rgba(0, 0.0),
                0.0,
            );
        }
        c.round_rect(
            [x0, y0],
            [pw, ph],
            8.0,
            rgba(0x14141c, 0.85),
            rgba(team_colour(d.me), 0.9),
            1.0,
        );
        let k = left as f32 / d.lives.max(1) as f32;
        let fill = if k > 0.5 {
            0x86E05A
        } else if k > 0.2 {
            0xFFD34D
        } else {
            0xEB452C
        };
        c.round_rect(
            [x0 + 10.0, y0 + 7.0],
            [pw - 20.0, 6.0],
            3.0,
            rgba(0x2a2a38, 1.0),
            rgba(0, 0.0),
            0.0,
        );
        if left > 0 {
            c.round_rect(
                [x0 + 10.0, y0 + 7.0],
                [(pw - 20.0) * k.min(1.0), 6.0],
                3.0,
                rgba(fill, 1.0),
                rgba(0, 0.0),
                0.0,
            );
        }
        let lives = d.lives;
        c.text(
            x0 + 10.0,
            y0 + 18.0,
            7.0,
            rgba(fill, 1.0),
            &tr!("LIVES {left}/{lives}", "ライフ {left}/{lives}", "ЖИЗНИ {left}/{lives}"; [] [left, lives]),
        );
        if st.shield > 0 {
            let shield = st.shield;
            c.text_right(
                x0 + pw - 10.0,
                y0 + 18.0,
                7.0,
                rgba(SPLIT_CYAN, 1.0),
                &tr!("+{shield} shield", "+{shield}シールド", "+{shield} щит"; [] [shield]),
            );
        }
        let (turn_text, col) = if wait == 0 {
            (
                tr!("YOUR TURN", "あなたの番", "ТВОЙ ХОД").to_string(),
                team_colour(d.me),
            )
        } else {
            let name = d.team.get(turn).map_or("?", |p| p.1.as_str());
            let name = Canvas::fit(7.0, 110.0, name);
            (
                tr!("{name}  (you in {wait})", "{name}  (あと{wait}小節)", "{name}  (ты через {wait})"; [] [name, wait]),
                team_colour(turn),
            )
        };
        c.text_centered(
            x0 + pw / 2.0,
            y0 + 31.0,
            7.0,
            rgba(col, 1.0),
            &Canvas::fit(7.0, pw - 20.0, &turn_text),
        );

        let callout = d
            .feed
            .last()
            .filter(|e| (0.0..CALLOUT_MS).contains(&(t - e.0)))
            .map(|&(at, who, done)| {
                let name = d.team.get(who).map_or("?", |p| p.1.as_str());
                let (what, about) = said(done);
                (at, format!("{name}: {what} - {about}"), team_colour(who))
            });
        if let Some((at, text, col)) = callout {
            let k = (1.0 - ((t - at) / CALLOUT_MS) as f32 * 0.6)
                .clamp(0.0, 1.0)
                .min(((t - at) / 80.0) as f32);
            let text = Canvas::fit(7.5, w - 60.0, &text);
            let tw = Canvas::text_width(7.5, &text) + 24.0;
            let jit = if glitch_hash(2, bucket, 90) < 0.15 {
                (glitch_hash(3, bucket, 91) - 0.5) * 6.0
            } else {
                0.0
            };
            let (bx, by) = (w / 2.0 - tw / 2.0 + jit, 60.0);
            c.rect(bx - 2.0, by, tw, 18.0, rgba(SPLIT_RED, 0.35 * k));
            c.rect(bx + 2.0, by, tw, 18.0, rgba(SPLIT_CYAN, 0.35 * k));
            c.rect(bx, by, tw, 18.0, rgba(0x0b0b10, 0.92 * k));
            c.rect(bx, by + 16.5, tw, 1.5, rgba(col, k));
            c.text_centered(w / 2.0 + jit, by + 5.0, 7.5, rgba(WHITE, k), &text);
        }

        let (x, mut y) = (w - 198.0, 296.0);
        c.round_rect(
            [x - 4.0, y - 4.0],
            [192.0, 96.0],
            6.0,
            rgba(0x14141c, 0.8),
            rgba(0, 0.0),
            0.0,
        );
        let gold = st.gold;
        c.text(
            x,
            y,
            7.0,
            rgba(0xFFD34D, 1.0),
            &tr!("GOLD {gold}", "ゴールド {gold}", "ЗОЛОТО {gold}"; [] [gold]),
        );
        c.text_right(
            x + 184.0,
            y,
            6.5,
            rgba(0x9a9ab0, 1.0),
            tr!("a GREAT = 1 gold", "GREAT = 1ゴールド", "GREAT = 1 золото"),
        );
        y += 12.0;
        if !d.rules.shop {
            c.text(
                x,
                y,
                6.5,
                rgba(0x55556a, 1.0),
                tr!(
                    "the host turned the shop off",
                    "ホストがショップをオフにした",
                    "хост выключил магазин"
                ),
            );
        }
        for (k, item) in DefenseItem::ALL
            .into_iter()
            .enumerate()
            .filter(|_| d.rules.shop)
        {
            let (cx, cy) = (x + (k % 2) as f32 * 94.0, y + (k / 2) as f32 * 11.0);
            let price = item.price(&st);
            let tower = matches!(item, DefenseItem::DonTower | DefenseItem::KatTower);
            let can = st.gold >= price && !(tower && self.game.tower_active(t));
            c.text(
                cx,
                cy,
                6.5,
                rgba(if can { WHITE } else { 0x55556a }, 1.0),
                &Canvas::fit(6.5, 90.0, &format!("{} {} {price}", k + 1, item.name())),
            );
        }
        y += 34.0;
        let tag = if self.game.can_tag_in(t) {
            WHITE
        } else {
            0x55556a
        };
        let left = self.game.tag_ins_left();
        c.text(
            x,
            y,
            6.5,
            rgba(tag, 1.0),
            &tr!("T tag in ({left} left)", "T 交代 (残り{left})", "T перехват (осталось {left})"; [] [left]),
        );
        y += 12.0;
        for &(at, who, done) in d.feed.iter().rev().filter(|e| t - e.0 < 5000.0).take(2) {
            let name = d.team.get(who).map_or("?", |p| p.1.as_str());
            let what = said(done).0;
            let fade = (1.0 - ((t - at) / 5000.0) as f32).clamp(0.0, 1.0);
            c.text(
                x,
                y,
                6.5,
                rgba(team_colour(who), fade),
                &Canvas::fit(6.5, 184.0, &format!("{name}: {what}")),
            );
            y += 10.0;
        }
    }
}
pub(super) fn said(done: Done) -> (&'static str, &'static str) {
    match done {
        Done::Bought(item) => (item.name(), item.about()),
        Done::TaggedIn => (
            tr!("tagged in", "交代", "перехватил ход"),
            tr!(
                "took over the rest of this turn",
                "このターンの残りを引き継いだ",
                "забрал остаток этого хода"
            ),
        ),
    }
}

pub(super) fn draw_scare(c: &mut Canvas, p: f32, t: f64) {
    let w = c.width;
    let start = c.shapes.len();
    let k = 0.55 + 0.75 * (p / 0.12).min(1.0).powf(0.5);
    let shake = 14.0 * (1.0 - p * 0.5);
    let (sx, sy) = (
        shake * (t as f32 * 0.37).sin(),
        shake * (t as f32 * 0.53).cos(),
    );
    let flicker = if p > 0.85 && ((t / 40.0) as i64) % 2 == 0 {
        0.4
    } else {
        1.0
    };
    c.rect(0.0, 0.0, w, VIRTUAL_HEIGHT, rgba(0x050000, 0.92 * flicker));
    let layout = c.skin_layout;
    if layout.overtime_frames > 0 {
        let frame = if layout.overtime_frame_ms > 0.0 {
            (p * SCARE_MS as f32 / layout.overtime_frame_ms) as usize % layout.overtime_frames
        } else {
            0
        };
        let sprite = Sprite::ALL[Sprite::Overtime0 as usize + frame];
        if let Some([aw, ah]) = c.sprite_size(sprite) {
            let hh = VIRTUAL_HEIGHT / 2.0 * k / 1.3;
            let hw = hh * aw / ah.max(1e-3);
            c.sprite_box(
                sprite,
                w / 2.0 + sx,
                VIRTUAL_HEIGHT / 2.0 + sy,
                hw,
                hh,
                rgba(WHITE, flicker),
            );
        }
        return;
    }
    let (fur, dark, snout) = (0x5a3418, 0x3a2010, 0xb98552);
    for side in [-1.0, 1.0] {
        c.circle(
            side * 125.0,
            -130.0,
            52.0,
            rgba(fur, 1.0),
            rgba(dark, 1.0),
            6.0,
        );
        c.circle(
            side * 125.0,
            -130.0,
            26.0,
            rgba(dark, 1.0),
            rgba(dark, 1.0),
            0.0,
        );
    }
    c.circle(0.0, 0.0, 165.0, rgba(fur, 1.0), rgba(dark, 1.0), 8.0);
    c.rect(-95.0, -200.0, 190.0, 16.0, rgba(0x0b0b0b, 1.0));
    c.rect(-60.0, -268.0, 120.0, 72.0, rgba(0x0b0b0b, 1.0));
    for side in [-1.0, 1.0] {
        c.circle(
            side * 62.0,
            -52.0,
            40.0,
            rgba(0x000000, 1.0),
            rgba(dark, 1.0),
            4.0,
        );
        c.glow(side * 62.0, -50.0, 5.0, 10.0, rgba(0xffffff, 0.9));
        c.circle(
            side * 62.0,
            -50.0,
            5.0,
            rgba(0xffffff, 1.0),
            rgba(0xffffff, 1.0),
            0.0,
        );
    }
    c.round_rect(
        [-95.0, -5.0],
        [190.0, 95.0],
        45.0,
        rgba(snout, 1.0),
        rgba(dark, 1.0),
        4.0,
    );
    c.round_rect(
        [-26.0, -8.0],
        [52.0, 30.0],
        12.0,
        rgba(0x0b0b0b, 1.0),
        rgba(0x0b0b0b, 1.0),
        0.0,
    );
    c.round_rect(
        [-85.0, 55.0],
        [170.0, 110.0],
        30.0,
        rgba(0x1a0404, 1.0),
        rgba(dark, 1.0),
        5.0,
    );
    for i in 0..7 {
        let x = -72.0 + i as f32 * 21.0;
        c.rect(x, 58.0, 15.0, 22.0, rgba(0xe8e0c8, 1.0));
        c.rect(x, 140.0, 15.0, 22.0, rgba(0xe8e0c8, 1.0));
    }
    for side in [-1.0, 1.0] {
        c.round_rect(
            [side * 34.0 - 30.0, 168.0],
            [60.0, 34.0],
            8.0,
            rgba(0x0b0b0b, 1.0),
            rgba(0x0b0b0b, 1.0),
            0.0,
        );
    }
    c.circle(
        0.0,
        185.0,
        12.0,
        rgba(0x0b0b0b, 1.0),
        rgba(0x0b0b0b, 1.0),
        0.0,
    );
    c.transform_since(start + 1, [0.0, 0.0], k, w / 2.0 + sx, 230.0 + sy);
    for sh in &mut c.shapes[start..] {
        sh.fill[3] *= flicker;
        sh.border[3] *= flicker;
    }
}
pub(super) fn darken_outside(c: &mut Canvas, x: f32, y: f32, r: f32, w: f32) {
    let far = w + 480.0;
    c.ring(x, y, far, rgba(0x08080b, 0.97), far - (r + 18.0));
    for k in 0..6 {
        let inner = r + k as f32 * 3.0;
        c.ring(
            x,
            y,
            inner + 3.0,
            rgba(0x08080b, 0.97 * (k as f32 + 0.5) / 6.0),
            3.0,
        );
    }
}
// Clear lifted shapes in place instead of removing them so clip/transform indices stay valid.
pub(super) fn lift_shapes(
    c: &mut Canvas,
    ranges: &[std::ops::Range<usize>],
) -> Vec<crate::render::Shape> {
    let mut out = Vec::new();
    for r in ranges {
        let Some(shapes) = c.shapes.get_mut(r.clone()) else {
            continue;
        };
        out.extend_from_slice(shapes);
        for sh in shapes {
            sh.fill = [0.0; 4];
            sh.border = [0.0; 4];
        }
    }
    out
}
pub(super) fn turned_box(
    rect: [f32; 4],
    pivot: [f32; 2],
    angle: f32,
    scale: f32,
    dest: [f32; 2],
) -> [f32; 4] {
    let (sin, cos) = angle.sin_cos();
    let [x, y, w, h] = rect;
    let corners = [(x, y), (x + w, y), (x, y + h), (x + w, y + h)].map(|(px, py)| {
        let (dx, dy) = ((px - pivot[0]) * scale, (py - pivot[1]) * scale);
        (dest[0] + dx * cos - dy * sin, dest[1] + dx * sin + dy * cos)
    });
    let (x0, x1) = corners
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.0), b.max(p.0)));
    let (y0, y1) = corners
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
    [x0, y0, x1 - x0, y1 - y0]
}
pub(super) struct FieldView<'a> {
    pub(super) w: f32,
    pub(super) rail: Option<&'a Rail>,
    pub(super) lane_len: f32,
    pub(super) flip: &'a dyn Fn(f32) -> f32,
    pub(super) pivot: [f32; 2],
    pub(super) turned: f32,
    pub(super) zoom: f32,
    pub(super) dest: [f32; 2],
    pub(super) whole_width: bool,
    pub(super) spinning: bool,
}
pub(super) fn field_boxes(v: &FieldView) -> (hud::FieldBoxes, Vec<(f32, f32)>, f32) {
    let (sin, cos) = v.turned.sin_cos();
    let place = |x: f32, y: f32| {
        let (dx, dy) = (
            ((v.flip)(x) - v.pivot[0]) * v.zoom,
            (y - v.pivot[1]) * v.zoom,
        );
        (
            v.dest[0] + dx * cos - dy * sin,
            v.dest[1] + dx * sin + dy * cos,
        )
    };
    let half = LANE_H / 2.0 * v.zoom;
    let (w, h) = (v.w, VIRTUAL_HEIGHT);
    let mut lane = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    let mut path = Vec::new();
    let mut take = |(x, y): (f32, f32)| {
        if x > -half && x < w + half && y > -half && y < h + half {
            path.push((x, y));
            lane = [
                lane[0].min(x - half),
                lane[1].min(y - half),
                lane[2].max(x + half),
                lane[3].max(y + half),
            ];
        }
    };
    take(place(0.0, LANE_Y));
    take(place(HIT_X, LANE_Y));
    match v.rail {
        Some(r) => r
            .pts
            .iter()
            .step_by(4)
            .for_each(|&(x, y, _)| take(place(x, y))),
        None => {
            let steps = (v.lane_len / 16.0).ceil() as usize;
            for i in 0..=steps {
                take(place(HIT_X + (i as f32 * 16.0).min(v.lane_len), LANE_Y));
            }
        }
    }
    if v.whole_width {
        (lane[0], lane[2]) = (0.0, w);
    }
    if v.spinning {
        let r = v.lane_len * v.zoom;
        lane = [v.dest[0] - r, v.dest[1] - r, v.dest[0] + r, v.dest[1] + r];
    }
    let [x0, y0, x1, y1] = lane;
    let (x0, y0, x1, y1) = (x0.max(0.0), y0.max(0.0), x1.min(w), y1.min(h));
    let boxed = |x: f32, y: f32, hw: f32, hh: f32| {
        let (a, b) = (place(x - hw, y - hh), place(x + hw, y + hh));
        [
            a.0.min(b.0),
            a.1.min(b.1),
            (a.0 - b.0).abs(),
            (a.1 - b.1).abs(),
        ]
    };
    let boxes = hud::FieldBoxes {
        lane: [x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0)],
        drum: boxed(PANEL_W / 2.0, LANE_Y, PANEL_W / 2.0, LANE_H / 2.0),
        hit: boxed(HIT_X, LANE_Y, NOTE_R, NOTE_R),
    };
    (boxes, if v.spinning { Vec::new() } else { path }, half)
}
/// Returns `(top, height)` of the lane in virtual units.
pub fn lane_only() -> (f32, f32) {
    (LANE_Y - LANE_H / 2.0, LANE_H)
}
/// Returns `(top, height)` of the lane band including judgement headroom, in virtual units.
pub fn lane_band() -> (f32, f32) {
    (LANE_Y - LANE_H / 2.0 - 34.0, LANE_H + 42.0)
}
/// Returns `false` when the active skin has no hitcircle sprite.
pub fn skin_note(c: &mut Canvas, x: f32, y: f32, r: f32, big: bool, col: u32, alpha: f32) -> bool {
    let (circle, overlay) = if big {
        (Sprite::BigCircle, Sprite::BigCircleOverlay)
    } else {
        (Sprite::HitCircle, Sprite::HitCircleOverlay)
    };
    if !c.sprite(circle, x, y, r, rgba(col, alpha)) {
        return false;
    }
    c.sprite(overlay, x, y, r, rgba(WHITE, alpha));
    true
}
pub(super) const LANE_PX: f32 = LANE_H / 200.0 * 128.0;
pub(super) enum Upright {
    Number(Font, String),
    Image(Sprite),
}
pub(super) fn skin_lane(c: &mut Canvas, x: f32, w: f32, tint: [f32; 4], glow: f32) -> bool {
    if c.sprite_size(Sprite::LaneBar).is_none() {
        return false;
    }
    c.sprite_box(
        Sprite::LaneBar,
        x + w / 2.0,
        LANE_Y,
        w / 2.0,
        LANE_H / 2.0,
        tint,
    );
    if glow > 0.0 && c.sprite_size(Sprite::LaneKiai).is_some() {
        c.sprite_box(
            Sprite::LaneKiai,
            x + w / 2.0,
            LANE_Y,
            w / 2.0,
            LANE_H / 2.0,
            rgba(WHITE, glow),
        );
    }
    true
}
pub(super) fn draw_hit_target(c: &mut Canvas) {
    let big = c.sprite_within(
        Sprite::HitTargetBig,
        HIT_X,
        LANE_Y,
        BIG_R,
        rgba(WHITE, 0.22),
    );
    let ring = c.sprite_within(Sprite::HitTarget, HIT_X, LANE_Y, NOTE_R, rgba(WHITE, 0.47));
    if !big && !ring {
        c.circle(
            HIT_X,
            LANE_Y,
            BIG_R,
            rgba(WHITE, 0.03),
            rgba(WHITE, 0.12),
            2.0,
        );
        c.circle(
            HIT_X,
            LANE_Y,
            NOTE_R + 1.0,
            rgba(WHITE, 0.06),
            rgba(WHITE, 0.4),
            2.5,
        );
    }
}
pub(super) fn draw_drum(c: &mut Canvas, flash: [f32; 4], don: u32, kat: u32) -> f32 {
    let lane_top = LANE_Y - LANE_H / 2.0;
    let k = LANE_PX / 128.0;
    let panel = c.sprite_size(Sprite::DrumPanel);
    let panel = panel.filter(|_| !black_lane());
    let skinned_panel = panel.is_some();
    if let Some([pw, _]) = panel {
        let hw = pw * LANE_PX / 2.0;
        c.sprite_box(
            Sprite::DrumPanel,
            hw,
            LANE_Y,
            hw,
            LANE_H / 2.0,
            rgba(WHITE, 1.0),
        );
    } else {
        let fill = if black_lane() { 0x000000 } else { 0x191921 };
        c.rect(0.0, lane_top, PANEL_W, LANE_H, rgba(fill, 1.0));
    }
    if c.sprite_size(Sprite::DrumInner).is_some() || c.sprite_size(Sprite::DrumOuter).is_some() {
        let legacy = c.skin_layout.legacy_drum;
        let (centre, place) = if legacy {
            (
                85.5,
                [
                    (Sprite::DrumOuterFlipped, 13.0, 37.0),
                    (Sprite::DrumInner, 29.0, 50.0),
                    (Sprite::DrumInnerFlipped, 86.0, 50.0),
                    (Sprite::DrumOuter, 85.0, 37.0),
                ],
            )
        } else {
            (
                90.0,
                [
                    (Sprite::DrumOuterFlipped, 0.0, 0.0),
                    (Sprite::DrumInner, 0.0, 0.0),
                    (Sprite::DrumInnerFlipped, 90.0, 0.0),
                    (Sprite::DrumOuter, 90.0, 0.0),
                ],
            )
        };
        for ((sprite, x, y), a) in place.into_iter().zip(flash) {
            if let Some([sw, sh]) = c.sprite_size(sprite).filter(|_| a > 0.0) {
                let (hw, hh) = (sw * LANE_PX / 2.0, sh * LANE_PX / 2.0);
                c.sprite_box(
                    sprite,
                    x * k + hw,
                    lane_top + y * k + hh,
                    hw,
                    hh,
                    rgba(WHITE, a),
                );
            }
        }
        return centre * k;
    }
    let drum_x = PANEL_W / 2.0;
    if skinned_panel {
        for (side, r, col, a) in [
            (1, 46.0, kat, flash[0]),
            (2, 46.0, kat, flash[3]),
            (1, 32.0, don, flash[1]),
            (2, 32.0, don, flash[2]),
        ] {
            c.half_circle(
                [drum_x, LANE_Y],
                r,
                side,
                rgba(col, a * 0.7),
                rgba(col, 0.0),
                0.0,
            );
        }
        return drum_x;
    }
    c.circle(
        drum_x,
        LANE_Y,
        46.0,
        rgba(0x2f2f3e, 1.0),
        rgba(0x4a4a60, 1.0),
        2.0,
    );
    c.half_circle(
        [drum_x, LANE_Y],
        46.0,
        1,
        rgba(kat, flash[0]),
        rgba(kat, 0.0),
        0.0,
    );
    c.half_circle(
        [drum_x, LANE_Y],
        46.0,
        2,
        rgba(kat, flash[3]),
        rgba(kat, 0.0),
        0.0,
    );
    c.circle(
        drum_x,
        LANE_Y,
        32.0,
        rgba(0xe9dcc3, 1.0),
        rgba(0x8a7b63, 1.0),
        2.0,
    );
    c.half_circle(
        [drum_x, LANE_Y],
        32.0,
        1,
        rgba(don, flash[1]),
        rgba(don, 0.0),
        0.0,
    );
    c.half_circle(
        [drum_x, LANE_Y],
        32.0,
        2,
        rgba(don, flash[2]),
        rgba(don, 0.0),
        0.0,
    );
    drum_x
}
pub(super) fn draw_lane(c: &mut Canvas, x: f32, w: f32, color: [f32; 4], border: [f32; 4]) {
    let lane_top = LANE_Y - LANE_H / 2.0;
    c.rect(x, lane_top - 3.0, w, 4.0, border);
    c.rect(x, lane_top + LANE_H - 1.0, w, 4.0, border);
    c.rect(x, lane_top, w, LANE_H, color);
    c.mark_opaque();
}
pub fn draw_preview(c: &mut Canvas) {
    let w = c.width;
    if !skin_lane(c, 0.0, w, rgba(WHITE, 1.0), 0.0) {
        draw_lane(c, 0.0, w, rgba(0x20202b, 1.0), rgba(0x3a3a4e, 1.0));
    }
    draw_hit_target(c);
    c.capsule(
        [HIT_X + 560.0, HIT_X + 760.0],
        LANE_Y,
        NOTE_R * 0.86,
        rgba(ROLL, 1.0),
        rgba(WHITE, 1.0),
        2.5,
    );
    c.circle(
        HIT_X + 560.0,
        LANE_Y,
        NOTE_R,
        rgba(ROLL, 1.0),
        rgba(WHITE, 1.0),
        NOTE_R * 0.1,
    );
    let colours = crate::game::note_colours();
    for (dx, col, big) in [
        (400.0, colours.don(), true),
        (260.0, colours.kat(), false),
        (150.0, colours.don(), false),
    ] {
        let r = if big { BIG_R } else { NOTE_R };
        if !skin_note(c, HIT_X + dx, LANE_Y, r, big, col, 1.0) {
            c.circle(
                HIT_X + dx,
                LANE_Y,
                r,
                rgba(col, 1.0),
                rgba(WHITE, 1.0),
                r * 0.1,
            );
        }
    }
    draw_drum(c, [0.0; 4], colours.don(), colours.kat());
    c.text_centered(
        w / 2.0,
        300.0,
        14.0,
        rgba(WHITE, 0.85),
        tr!(
            "drag to move, edges to resize",
            "ドラッグで移動、端でサイズ変更",
            "тяните — двигать, края — размер"
        ),
    );
}
pub(super) fn tko_moved(fx: &NoteFx, x: f32, y: f32, (hx, hy): (f32, f32)) -> (f32, f32) {
    let (x, y) = match fx.path {
        Some([px, py, w]) => (x + (hx + px - x) * w, y + (hy + py - y) * w),
        None => (x, y),
    };
    let (mut x, mut y) = (x + fx.dx, y + fx.dy);
    if fx.swirl != 0.0 {
        let (s, co) = fx.swirl.to_radians().sin_cos();
        let (ox, oy) = (x - HIT_X, y - LANE_Y);
        (x, y) = (HIT_X + ox * co - oy * s, LANE_Y + ox * s + oy * co);
    }
    (x, y)
}

pub(super) fn splashes(j: Judge) -> bool {
    !(j == Judge::Great && playfield_look().hide_great)
}

pub const PANEL_W: f32 = 112.5;

pub(super) const SPIN_R: f32 = 50.0;

pub(super) fn hit_fly_duration_ms(style: crate::config::HitFlyStyle) -> f64 {
    match style {
        crate::config::HitFlyStyle::Arc => 160.0,
        crate::config::HitFlyStyle::RightArc => 460.0,
        crate::config::HitFlyStyle::Linear => 360.0,
        crate::config::HitFlyStyle::Drop => 600.0,
        crate::config::HitFlyStyle::Pop => 180.0,
        crate::config::HitFlyStyle::Off => 0.0,
    }
}

pub(super) fn hit_fly_pose(
    style: crate::config::HitFlyStyle,
    p: f32,
    big: bool,
    w: f32,
) -> Option<(f32, f32, f32, f32)> {
    let p = p.clamp(0.0, 1.0);
    let base_r = if big { BIG_R } else { NOTE_R };
    let alpha = 1.0 - p;
    match style {
        crate::config::HitFlyStyle::Arc => Some((
            HIT_X,
            LANE_Y - 80.0 * p * (2.0 - p),
            base_r * (1.0 + 0.15 * p),
            alpha,
        )),
        crate::config::HitFlyStyle::RightArc => {
            let end_x = (w - 36.0).max(HIT_X + 120.0);
            let end_y = 92.0;
            let x = HIT_X + (end_x - HIT_X) * p;
            let y = LANE_Y + (end_y - LANE_Y) * p - (p * std::f32::consts::PI).sin() * 115.0;
            let alpha = if p < 0.82 {
                1.0
            } else {
                (1.0 - (p - 0.82) / 0.18).max(0.0)
            };
            Some((x, y, base_r * (1.0 - 0.15 * p), alpha))
        }
        crate::config::HitFlyStyle::Linear => {
            Some((HIT_X * (1.0 - p), LANE_Y * (1.0 - p), base_r, alpha))
        }
        crate::config::HitFlyStyle::Drop => {
            let x = HIT_X - 110.0 * p;
            let y = if p < 1.0 / 3.0 {
                let u = p * 3.0;
                LANE_Y - 85.0 * u * (2.0 - u)
            } else {
                let u = (p - 1.0 / 3.0) * 1.5;
                LANE_Y - 85.0 + 200.0 * u * u
            };
            Some((x, y, base_r * (1.0 - 0.2 * p), alpha))
        }
        crate::config::HitFlyStyle::Pop => {
            Some((HIT_X, LANE_Y, base_r * (1.0 + 0.55 * p), (1.0 - p).powi(2)))
        }
        crate::config::HitFlyStyle::Off => None,
    }
}

pub(super) const FAKE_FADE_MS: f64 = 500.0;

pub(super) const FAKE_FREEZE_LENGTH: f64 = 200.0;

pub(super) const KIAI_FLASH_ALPHA: f32 = 0.3;

pub(super) const KIAI_FLASH_REACH: f64 = 2.625;

pub(super) const ROLL: u32 = 0xFCB806;

pub(super) const SWELL: u32 = 0xF39A2B;
pub(super) const KADON: u32 = 0xA24BD8;
pub(super) const BOMB: u32 = 0x34343E;
pub(super) const FUSE: u32 = 0xE0503C;
pub(super) const ADLIB: u32 = 0xE8E8F0;
const BURST_MS: f64 = 350.0;

fn burst(c: &mut Canvas, ago: f64) {
    let p = (ago / BURST_MS) as f32;
    if !(0.0..1.0).contains(&p) {
        return;
    }
    c.ring(
        HIT_X,
        LANE_Y,
        30.0 + 60.0 * p,
        rgba(FUSE, 1.0 - p),
        8.0 * (1.0 - p) + 1.0,
    );
    c.ring(
        HIT_X,
        LANE_Y,
        20.0 + 30.0 * p,
        rgba(SWELL, 0.8 * (1.0 - p)),
        4.0 * (1.0 - p) + 1.0,
    );
}

pub(super) const WHITE: u32 = 0xFFFFFF;

pub(super) const GREY: u32 = 0x8c8ca6;

pub(super) const DECOY_ALPHA: f32 = 0.6;

pub(super) const ORBIT: (f32, f32) = (46.0, 28.0);

pub(super) const FIELD_ZOOM: (f32, f32) = (0.36, 0.6);

pub(super) const FOCUS_COL: u32 = 0xbfe9ff;

pub(super) const FOCUS_BURST_MS: f64 = 600.0;

// Clamps aspect ratio to 5:4..16:9 to match osu!lazer scroll duration.
pub(crate) fn osu_speed_scale(w: f32) -> f64 {
    let aspect = (w / VIRTUAL_HEIGHT).clamp(5.0 / 4.0, 16.0 / 9.0) as f64;
    (w - HIT_X).max(1.0) as f64 / (aspect * VIRTUAL_HEIGHT as f64 - 160.0)
}

// Rails keep 1.0 stretch so curved lanes show more ahead without speeding notes up.
pub(super) fn lane_stretch(rail: bool, len: f32, w: f32) -> f64 {
    if rail {
        1.0
    } else {
        (len / (w - HIT_X)) as f64
    }
}

pub(super) const SHARED_LOOKAHEAD_MS: f64 = 30_000.0;
const BRANCH_COLS: [u32; 3] = [0x20202b, 0x3b7fd0, 0xb04ad8];
const BRANCH_TINT: f32 = 0.35;
const BRANCH_FADE_MS: f64 = 250.0;
const BRANCH_LABEL_X: f32 = 10.0;

const LYRIC_SIZE: f32 = 13.0;
const LYRIC_GAP: f32 = 6.0;

pub(super) fn beat_warp(pipeline: ModPipeline, cp: &beatmap::ControlPoint, t: f64) -> f64 {
    let p = cp.beat_phase(t);
    if pipeline.has_pulse() {
        cp.beat_length * ((1.0 - (1.0 - p).powi(3)) - p)
    } else if pipeline.has_stutter() {
        let x = ((p - 0.5) / 0.5).clamp(0.0, 1.0);
        cp.beat_length * (x * x * (3.0 - 2.0 * x) - p)
    } else {
        0.0
    }
}

pub(super) fn breath(phase: f64, beat_ms: f64) -> f32 {
    let rise = (90.0 / beat_ms.max(1.0)).min(0.4);
    if phase < rise {
        smooth(0.0, rise, phase) as f32
    } else {
        (1.0 - smooth(rise, 1.0, phase)) as f32
    }
}

pub(super) const RADAR_COL: u32 = 0x5ef0a0;

pub(super) fn radar_sweep(beats: f32, kiai: bool) -> f32 {
    (beats / if kiai { RADAR_BEATS.1 } else { RADAR_BEATS.0 }).rem_euclid(1.0)
}

pub(super) fn radar_light(s: f32, u: f32, len: f32, sweep: f32) -> f32 {
    let near = smooth((RADAR_NEAR + 50.0) as f64, RADAR_NEAR as f64, s as f64) as f32;
    let lit = radar_age(s, u, len, sweep).map_or(0.0, |a| (1.0 - a).max(0.0).powf(1.5));
    lit.max(near)
}

pub(super) const ECHO_Y: f32 = LANE_Y + LANE_H / 2.0 + 50.0;

pub(super) const ECHO_RING_MS: f32 = 300.0;

pub(super) fn glitch_hash(a: u32, b: u32, k: u32) -> f32 {
    let mut h =
        a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA77) ^ k.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xFFFF) as f32 / 65535.0
}

pub(super) const GLITCH_MS: f64 = 260.0;

pub(super) const CALLOUT_MS: f64 = 3200.0;

pub fn team_colour(k: usize) -> u32 {
    TEAM_COLOURS[k % TEAM_COLOURS.len()]
}

pub(super) fn body_cells(lane_len: f32) -> usize {
    ((lane_len + HIT_X + 2.0 * BIG_R) / BODY_CELL).max(0.0) as usize + 2
}

pub(super) const TICK_GAP: f32 = 2.0;

pub(super) fn through_portal(s: f32, (entry, exit): (f32, f32)) -> (f32, f32) {
    if s <= 0.0 {
        (s, 1.0)
    } else if s >= entry {
        (s, ((s - entry) / 25.0).clamp(0.15, 1.0))
    } else {
        let s = s * exit / entry;
        (s, ((exit - s) / 25.0).clamp(0.15, 1.0))
    }
}

pub(super) const MANIA_LANE: f32 = 340.0;

pub(super) const SPIN_LANE: f32 = 300.0;

pub(super) const RADAR_NEAR: f32 = 100.0;

pub(super) const RADAR_BEATS: (f32, f32) = (2.0, 1.0);

pub(super) fn radar_age(s: f32, u: f32, len: f32, sweep: f32) -> Option<f32> {
    let b = sweep * len;
    let back = if s <= b { b - s } else { b + len - s };
    let u = u.max(0.0);
    (s + u * back / (len + u) <= len).then_some(back / len)
}

pub(super) const FOCUS_ZOOM: f32 = 0.9;

pub(super) const FOCUS_DROP: f32 = 50.0;

pub(super) const SLOW_MS: f64 = 6000.0;

pub(super) const SLOW_FADE_MS: f64 = 400.0;

pub const TEAM_COLOURS: [u32; 8] = [
    0x4fb4ff, 0xFFD34D, 0xc77dff, 0x86E05A, 0xff5fa2, 0xFF8A3D, 0x5ee6c8, 0xEB452C,
];

pub(super) const BODY_CELL: f32 = 6.0;

impl Play {
    pub(super) fn slow_factor(&self, t: f64) -> f64 {
        let Some(d) = self.game.defense() else {
            return 1.0;
        };
        let k = d
            .slows
            .iter()
            .map(|&at| ((t - at).min(at + SLOW_MS - t) / SLOW_FADE_MS).clamp(0.0, 1.0))
            .fold(0.0, f64::max);
        1.0 - 0.5 * k
    }

    pub(super) fn miss_factor(&self, t: f64, pipeline: ModPipeline) -> f64 {
        let weight = |span: f64| -> f64 {
            self.game
                .misses()
                .iter()
                .map(|&at| t - at)
                .filter(|age| (0.0..span).contains(age))
                .map(|age| (age / 250.0).min(1.0) * (1.0 - age / span))
                .sum()
        };
        if pipeline.has_panic() {
            (1.0 + 0.15 * weight(4000.0)).min(2.0)
        } else if pipeline.has_mercy() {
            1.0 / (1.0 + 0.25 * weight(3000.0)).min(2.0)
        } else {
            1.0
        }
    }

    pub(super) fn tact_time(&self, t: f64) -> f64 {
        let bars = &self.game.map().barlines;
        crate::tact::shown_time(t, |x| {
            let cp = beatmap::control_point_at(&self.game.map().control_points, x);
            let bar = bar_at(bars, x, cp.beat_length * 4.0);
            crate::tact::step_start(
                self.game.tact(),
                x,
                bar,
                |i| bars.get(i).map_or(x, |b| b.time),
                (cp.beat_origin, cp.beat_length),
            )
        })
    }

    pub(super) fn extra_warp(
        &self,
        t: f64,
        cp: &beatmap::ControlPoint,
        pipeline: ModPipeline,
    ) -> f64 {
        let mut warp = 0.0;
        if pipeline.has_drop() {
            let i = self.game.kiai_starts().partition_point(|&(k, _)| k <= t);
            if let Some(&(k, b)) = self.game.kiai_starts().get(i) {
                let s = t - (k - 2.0 * b);
                if s >= 0.0 {
                    warp += if s < 1.5 * b {
                        s
                    } else {
                        1.5 * b * (1.0 - smooth(0.0, 1.0, (s - 1.5 * b) / (0.5 * b)))
                    };
                }
            }
        }
        if pipeline.has_lag_spike() {
            let slot = (t / 1500.0).floor();
            if hash01(slot * 1.37 + 0.31) < 0.4 {
                let at = slot * 1500.0 + 200.0 + 900.0 * hash01(slot * 2.11 + 0.17);
                let len = 150.0 + 220.0 * hash01(slot * 3.7 + 0.53);
                if (at..at + len).contains(&t) {
                    warp += t - at;
                }
            }
        }
        if pipeline.has_moonwalk()
            && let Some((_, start, len)) =
                bar_at(&self.game.map().barlines, t, cp.beat_length * 4.0)
        {
            let back = 0.125 * len;
            let s = t - start;
            warp -= if s < back {
                2.0 * s
            } else {
                2.0 * back * (1.0 - (s - back) / (len - back)).max(0.0)
            };
        }
        warp
    }

    pub(super) fn rail_at(
        &self,
        t: f64,
        w: f32,
        lane: Option<(usize, f32)>,
        pipeline: ModPipeline,
    ) -> (Option<Rail>, f32, f32, f32) {
        if let Some((k, u)) = lane {
            let shape = LANE_SHAPES_OF_CLIPS[k % LANE_SHAPES_OF_CLIPS.len()];
            return morph_rail(RailShape::Straight, shape, u.clamp(0.0, 1.0), w);
        }
        if let Some(shape) = pipeline.rail_shape() {
            let (mut drop, mut zoom) = (shape.drop(), shape.zoom(w));
            let f = self.defense_focus(t);
            if f > 0.0 {
                drop += (FOCUS_DROP - drop) * f;
                zoom += (FOCUS_ZOOM.max(zoom) - zoom) * f;
            }
            return (
                Some(Rail::build(|s| shape.bend(s), shape.length(w))),
                shape.length(w),
                drop,
                zoom,
            );
        }
        if !pipeline.has_shapeshift() {
            let len = if pipeline.has_mania() {
                MANIA_LANE
            } else if pipeline.has_crossfire() {
                w / 2.0
            } else if pipeline.has_spin() {
                SPIN_LANE
            } else {
                w - HIT_X
            };
            return (None, len, 0.0, 1.0);
        }
        let bars = &self.game.map().barlines;
        let (every, morph) = (
            self.game.shapeshift().bars(),
            self.game.shapeshift().morph_bars(),
        );
        let shape = |section: usize| {
            self.game
                .shape_order()
                .get(section)
                .map_or(RailShape::Straight, |&k| {
                    SHAPESHIFT[k as usize % SHAPESHIFT.len()]
                })
        };
        let (from, to, u) = match bar_at(bars, t, 2000.0) {
            None => (RailShape::Straight, RailShape::Straight, 1.0),
            Some((i, ..)) => {
                let section = i / every;
                let prev = if section == 0 {
                    RailShape::Straight
                } else {
                    shape(section - 1)
                };
                let first = section * every;
                let start = bars[first].time;
                let whole = morph.floor() as usize;
                let at = |k: usize| bars.get(first + k).map(|b| b.time);
                let base = at(whole).unwrap_or(start + 2000.0 * whole as f64);
                let bar_len = at(whole + 1).map_or(2000.0, |next| next - base);
                let end = base + (morph - whole as f64) * bar_len;
                (
                    prev,
                    shape(section),
                    ((t - start) / (end - start).max(1.0)).clamp(0.0, 1.0) as f32,
                )
            }
        };
        morph_rail(from, to, u, w)
    }

    pub(super) fn shatter_at(&self, t: f64, pipeline: ModPipeline) -> [f32; 4] {
        let mut out = [0.0; 4];
        if !pipeline.has_shatter() {
            return out;
        }
        let Some((i, start, len)) = bar_at(&self.game.map().barlines, t, 2000.0) else {
            return out;
        };
        let target = |bar: usize, k: usize| -> f32 {
            if bar % 2 == 1 {
                return 0.0;
            }
            let h = hash01(bar as f64 * 7.1 + k as f64 * 1.7) as f32 * 2.0 - 1.0;
            h.signum() * (20.0 + 30.0 * h.abs())
        };
        let m = smooth(0.0, 0.25, (t - start) / len) as f32;
        for (k, d) in out.iter_mut().enumerate().skip(1) {
            let prev = if i == 0 { 0.0 } else { target(i - 1, k) };
            *d = prev + (target(i, k) - prev) * m;
        }
        out
    }

    pub(super) fn portal_at(&self, t: f64, len: f32, pipeline: ModPipeline) -> Option<(f32, f32)> {
        if !pipeline.has_portal() {
            return None;
        }
        let section =
            bar_at(&self.game.map().barlines, t, 2000.0).map_or(0, |(i, ..)| i / 8) as f64;
        let entry = len * (0.5 + 0.3 * hash01(section * 1.3 + 0.2) as f32);
        let mut exit = len * (0.15 + 0.5 * hash01(section * 2.9 + 0.6) as f32);
        if (entry - exit).abs() < 0.15 * len {
            exit = entry * 0.45;
        }
        Some((entry, exit))
    }

    pub(super) fn defense_focus(&self, t: f64) -> f32 {
        let Some(d) = self.game.defense() else {
            return 0.0;
        };
        let bar = self.game.bar_at(t);
        let mine = |b: usize| self.game.turn_of_bar(b) == d.me;
        if mine(bar) {
            return 1.0;
        }
        let bars = &self.game.map().barlines;
        let (Some(start), Some(next)) = (bars.get(bar), bars.get(bar + 1)) else {
            return 0.0;
        };
        let u = ((t - start.time) / (next.time - start.time).max(1.0)).clamp(0.0, 1.0);
        let out = if bar > 0 && mine(bar - 1) {
            1.0 - smooth(0.0, 0.5, u)
        } else {
            0.0
        };
        let into = if mine(bar + 1) {
            smooth(0.5, 1.0, u)
        } else {
            0.0
        };
        out.max(into) as f32
    }
}

pub fn shaped_note(c: &mut Canvas, shape: NoteShape, x: f32, y: f32, r: f32, col: u32, a: f32) {
    let (fill, white) = (rgba(col, a), rgba(0xffffff, a));
    match shape {
        NoteShape::Round => {
            c.circle(
                x,
                y,
                r + 2.0,
                rgba(0x000000, 0.35 * a),
                rgba(0x000000, 0.0),
                0.0,
            );
            c.circle(x, y, r, fill, white, r * 0.1);
        }
        NoteShape::Square => {
            let h = r * 0.9;
            c.round_rect(
                [x - h, y - h],
                [2.0 * h, 2.0 * h],
                r * 0.28,
                fill,
                white,
                r * 0.1,
            );
        }
        NoteShape::Diamond => {
            let first = c.shapes.len();
            let h = r * 0.82;
            c.round_rect(
                [x - h, y - h],
                [2.0 * h, 2.0 * h],
                r * 0.18,
                fill,
                white,
                r * 0.1,
            );
            c.rotate_since(first, [x, y], std::f32::consts::FRAC_PI_4, 1.0, [x, y]);
        }
        NoteShape::Ring => {
            c.circle(x, y, r, rgba(col, 0.22 * a), fill, r * 0.32);
            c.ring(x, y, r * 0.62, rgba(0xffffff, 0.8 * a), r * 0.07);
        }
        NoteShape::Pill => {
            c.capsule(
                [x - r * 0.45, x + r * 0.45],
                y,
                r * 0.78,
                fill,
                white,
                r * 0.1,
            );
        }
    }
}
