use std::collections::{BTreeSet, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::beatmap::{self, Beatmap, Kind, Special};
use crate::calibrate;
use crate::clock::GameClock;
use crate::defense::{Defense, DefenseAct, DefenseItem, TOWER_BARS, TeamState};
use crate::mods::{Mod, Mods, Speed};
use crate::multiverse::{self, Universe};
use crate::scores::{CLOCK_SAMPLE_MS, Timeline};
use crate::shapeshift;

pub trait Song: Send + Sync {
    /// Length in frames at the output sample rate.
    fn frames(&self) -> usize;
    /// Playback speed rate (`1.0` = map speed).
    fn rate(&self) -> f64;
    fn into_any(self: Arc<Self>) -> Arc<dyn std::any::Any + Send + Sync>;
}

pub struct Silence;

impl Song for Silence {
    fn frames(&self) -> usize {
        0
    }

    fn rate(&self) -> f64 {
        1.0
    }

    fn into_any(self: Arc<Self>) -> Arc<dyn std::any::Any + Send + Sync> {
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    Don,
    Kat,
    BigDon,
    BigKat,
    /// Broken combo of 20 or more.
    ComboBreak,
    Scream,
}

pub trait Audio {
    /// Output sample rate in Hz.
    fn rate(&self) -> u32;
    fn play(&self, track: Arc<dyn Song>, start_ms: f64);
    fn seek(&self, ms: f64);
    fn set_paused(&self, paused: bool);
    fn sfx_at(&self, s: Sound, volume: f32);
    fn sfx_at_song(&self, s: Sound, volume: f32, song_ms: f64);
    /// `(effective_ms, reported_ms)` output latency.
    fn latencies_ms(&self) -> (f64, f64);
    /// Song position in ms at `now`, or `None` if unavailable.
    fn position_ms(&self, now: Instant) -> Option<f64>;
}

mod branches;
mod control;
pub use branches::BranchNow;
mod rails;
mod read;
mod setup;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
#[cfg(test)]
mod tests;

pub use self::{rails::*, setup::*};
/// Hit target x in osu!'s 480-tall coordinate space.
pub const HIT_X: f32 = 160.0;
pub const LANE_Y: f32 = 196.0;
pub const LANE_H: f32 = 118.0;
pub const NOTE_R: f32 = 31.0;
pub const BIG_R: f32 = 46.0;
/// Maximum ms between the two presses of a big note.
pub const STRONG_WINDOW: f64 = 30.0;
pub(crate) const COMBO_BREAK_GAIN: f32 = 1.2;

pub const DON: u32 = 0xEB452C;
pub const KAT: u32 = 0x438EAD;

pub const PAUSE_ITEMS: usize = 5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Judge {
    Great,
    Ok,
    Miss,
}

impl Judge {
    #[inline]
    pub fn color(self) -> u32 {
        match self {
            Judge::Great => 0xFFD34D,
            Judge::Ok => 0x86E05A,
            Judge::Miss => 0xFF4B4B,
        }
    }
    #[inline]
    pub fn label(self) -> &'static str {
        match self {
            Judge::Great => "GREAT",
            Judge::Ok => "OK",
            Judge::Miss => "MISS",
        }
    }
}

#[derive(Default, Clone)]
pub struct NoteState {
    judged: Option<Judge>,
    judged_at: f64,
    hits: u32,
    finished: bool,
    last_was_kat: Option<bool>,
    ticks: Vec<bool>,
}

#[derive(Clone, Default)]
pub struct Stats {
    pub great: u32,
    pub ok: u32,
    pub miss: u32,
    pub combo: u32,
    pub max_combo: u32,
    pub score: u64,
    pub roll_ticks: u32,
    pub swells: u32,
    pub strong: u32,
    pub adlib: u32,
    pub bombs: u32,
    pub errors: Vec<f64>,
    /// Audio offset in ms active when each entry in `errors` was measured.
    pub error_offsets: Vec<f64>,
    /// Press counts for `[LK, LD, RD, RK]` (keys `0..=3`).
    pub key_presses: [u32; 4],
    pub alternations: u32,
    /// Hand of the previous press (`Some(true)` = left, `Some(false)` = right).
    pub last_press_left: Option<bool>,
}

impl Stats {
    #[inline]
    pub fn record_press(&mut self, key: usize) {
        if key >= 4 {
            return;
        }
        self.key_presses[key] += 1;
        let left = key < 2;
        if let Some(prev_left) = self.last_press_left
            && prev_left != left
        {
            self.alternations += 1;
        }
        self.last_press_left = Some(left);
    }

    #[inline]
    pub fn total_presses(&self) -> u32 {
        self.key_presses.iter().sum()
    }

    /// Percentage (`0.0..=100.0`) of consecutive drum presses that alternated hand (left <-> right).
    /// `None` when fewer than 2 presses were recorded.
    #[inline]
    pub fn alternation_rate(&self) -> Option<f64> {
        let total = self.total_presses();
        if total < 2 {
            return None;
        }
        Some((self.alternations as f64 / (total - 1) as f64 * 100.0).clamp(0.0, 100.0))
    }

    #[inline]
    pub fn accuracy(&self) -> f64 {
        let n = self.great + self.ok + self.miss;
        if n == 0 {
            1.0
        } else {
            (self.great as f64 + 0.5 * self.ok as f64) / n as f64
        }
    }
    pub fn mean_error(&self) -> f64 {
        if self.errors.is_empty() {
            0.0
        } else {
            self.errors.iter().sum::<f64>() / self.errors.len() as f64
        }
    }
    /// `10 * stddev` of hit errors.
    #[inline]
    pub fn unstable_rate(&self) -> f64 {
        if self.errors.len() < 2 {
            return 0.0;
        }
        let mean = self.mean_error();
        let var =
            self.errors.iter().map(|e| (e - mean).powi(2)).sum::<f64>() / self.errors.len() as f64;
        var.sqrt() * 10.0
    }
}

impl Drop for Game {
    fn drop(&mut self) {
        let s = &self.stats;
        let Some(log) = self.log else {
            return;
        };
        if self.replay.is_some() || s.errors.len() < 30 {
            return;
        }
        let wanted: Vec<f64> = s
            .errors
            .iter()
            .zip(&s.error_offsets)
            .map(|(e, o)| e + o)
            .collect();
        let robust = |part: &[f64]| calibrate::estimate(part, 0.0).map_or(f64::NAN, |e| e.error_ms);
        let third = |k: usize| robust(&wanted[k * wanted.len() / 3..(k + 1) * wanted.len() / 3]);
        let (sum, frames, most) = self.clock_vs_audio;
        log(&format!(
            "end {} - {} [{}] hits={} mean_error={:.1} wanted={:.1} thirds={:.1}/{:.1}/{:.1} ur={:.0} played_s={:.0} clock_vs_audio={:.3}/{:.1}",
            self.map.meta.artist,
            self.map.meta.title,
            self.map.meta.version,
            wanted.len(),
            s.mean_error(),
            robust(&wanted),
            third(0),
            third(1),
            third(2),
            s.unstable_rate(),
            self.played_ms / 1000.0,
            sum / frames.max(1) as f64,
            most,
        ));
    }
}

#[derive(Clone, Copy)]
pub struct Windows {
    pub great: f64,
    pub ok: f64,
    pub miss: f64,
}

const ARCADE_NARROW: [f64; 3] = [25.0, 75.0, 108.0];
const ARCADE_WIDE: [f64; 3] = [42.0, 108.0, 125.0];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WindowRule {
    /// osu! rounded windows (`floor - 0.5`).
    #[default]
    Osu,
    /// Unrounded OD windows for legacy replays (version 4 and below).
    Exact,
}

impl Windows {
    #[inline]
    pub fn new(od: f64) -> Windows {
        Windows::with_rule(od, WindowRule::Osu)
    }

    pub fn with_rule(od: f64, rule: WindowRule) -> Windows {
        let width = match rule {
            WindowRule::Osu => beatmap::judged_window_ms,
            WindowRule::Exact => beatmap::window_ms,
        };
        Windows {
            great: width(od, 50.0, 35.0, 20.0),
            ok: width(od, 120.0, 80.0, 50.0),
            miss: width(od, 135.0, 95.0, 70.0),
        }
    }

    pub fn for_map(
        meta: &beatmap::Meta,
        mods: Mods,
        od_override: f64,
        rule: WindowRule,
    ) -> Windows {
        match meta.windows {
            beatmap::WindowSource::Od => {
                Windows::with_rule(mods.od_with(meta.od, od_override), rule)
            }
            beatmap::WindowSource::Arcade { narrow } => {
                Windows::arcade(narrow, mods.od_with(5.0, od_override))
            }
        }
    }

    /// OpenTaiko arcade hit windows scaled from `od` (with +0.5 ms inclusive bound to match `<=`).
    pub fn arcade(narrow: bool, od: f64) -> Windows {
        let [great, ok, miss] = if narrow { ARCADE_NARROW } else { ARCADE_WIDE };
        let scale = beatmap::great_ms(od) / beatmap::great_ms(5.0);
        let width = |w: f64| w * scale + 0.5;
        Windows {
            great: width(great),
            ok: width(ok),
            miss: width(miss),
        }
    }

    /// Windows scaled into real time at playback `rate`.
    pub fn at_rate(self, rate: f64) -> Windows {
        let rate = rate.max(0.01);
        Windows {
            great: self.great / rate,
            ok: self.ok / rate,
            miss: self.miss / rate,
        }
    }
}

pub struct OffsetHint {
    pub estimate: calibrate::Estimate,
    /// Minimum hits required for target confidence at the current UR.
    pub needed: usize,
    pub significant: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mash {
    Nearest,
    Ignore,
    Strict,
}

impl Mash {
    /// Maps a version 1 replay's `anti_mash` flag to `Strict` or `Ignore`.
    pub fn legacy(anti_mash: bool) -> Mash {
        if anti_mash {
            Mash::Strict
        } else {
            Mash::Ignore
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scoring {
    Classic,
    Standard,
    Lazer,
    /// Legacy version 6 `Lazer` where OK/Miss still added 300 * weight to combo points; kept for replay compatibility.
    LazerV6,
}

impl Scoring {
    pub fn lazer(self) -> bool {
        matches!(self, Scoring::Lazer | Scoring::LazerV6)
    }
}

pub(crate) fn combo_weight(combo: u32) -> f64 {
    (combo as f64 + 1.0).sqrt()
}

// Clamped to [0.5, log4(400)] matching osu!lazer even at combo 0.
pub(crate) fn lazer_combo_weight(combo_after: u32) -> f64 {
    let log = if combo_after == 0 {
        f64::NEG_INFINITY
    } else {
        (combo_after as f64).ln() / 4f64.ln()
    };
    log.max(0.5).min(400f64.ln() / 4f64.ln())
}

pub(crate) const LAZER_ROLL_TICK: f64 = 10.0;
pub(crate) const LAZER_BIG_ROLL_TICK: f64 = 10.0 + 50.0 * 3.0;
pub(crate) const LAZER_STRONG: f64 = 50.0 * 7.0;
pub(crate) const LAZER_SWELL: f64 = 50.0;
const LAZER_SWELL_MISS_HP: f64 = 0.65;

pub(crate) struct StrongPending {
    pub(crate) note: usize,
    pub(crate) kat: bool,
    pub(crate) key: usize,
    pub(crate) at: f64,
}

pub struct NoteBlock {
    pub range: std::ops::Range<usize>,
    pub min_velocity: f64,
    pub last_end: f64,
    pub regular: bool,
}

impl NoteBlock {
    pub fn index(notes: &[beatmap::Note]) -> Vec<Self> {
        notes
            .chunks(128)
            .enumerate()
            .map(|(i, notes)| Self {
                range: i * 128..i * 128 + notes.len(),
                min_velocity: notes
                    .iter()
                    .map(|n| n.velocity.abs())
                    .fold(f64::INFINITY, f64::min)
                    .max(1e-6),
                last_end: notes
                    .iter()
                    .map(|n| n.end_time)
                    .fold(f64::NEG_INFINITY, f64::max),
                regular: notes.iter().all(|n| {
                    matches!(n.kind, Kind::Don | Kind::Kat)
                        && n.fake_len == 0.0
                        && n.velocity.is_finite()
                        && n.velocity > 0.0
                        && n.end_time.is_finite()
                }),
            })
            .collect()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub shapeshift: shapeshift::Config,
    pub tact: crate::tact::Step,
    pub od_override: f64,
    /// Diagnostic line logger called on drop; `None` disables logging.
    pub log: Option<fn(&str)>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            shapeshift: shapeshift::Config::default(),
            tact: crate::tact::step(crate::tact::DEFAULT),
            od_override: crate::od_override::DEFAULT,
            log: None,
        }
    }
}

fn to_micros(ms: f64) -> f64 {
    (ms * 1e3).round() / 1e3
}

struct TimelineLog {
    origin: Instant,
    sampled: Option<Instant>,
    paused: Option<f64>,
    timeline: Timeline,
}

impl TimelineLog {
    fn new() -> TimelineLog {
        TimelineLog {
            origin: Instant::now(),
            sampled: None,
            paused: None,
            timeline: Timeline::default(),
        }
    }

    fn ms(&self, at: Instant) -> f64 {
        to_micros(at.saturating_duration_since(self.origin).as_secs_f64() * 1e3)
    }

    fn sample(&mut self, at: Instant, map_time: f64) {
        let ms = self.ms(at);
        self.timeline.clock.push((ms, to_micros(map_time)));
        self.sampled = Some(at);
    }
}

#[derive(Clone, Copy)]
pub struct EventHealthRules {
    pub respawn_hp: f64,
    pub regen_scale: f64,
    pub miss_scale: f64,
    pub combo_step: u32,
    /// Real ms of grace after losing a life.
    pub grace_ms: f64,
}

#[derive(Clone, Copy)]
pub struct EventHealth {
    rules: EventHealthRules,
    pub lives: u8,
    pub losses: u8,
    pub streak_hits: u32,
    /// Accumulated damage as a fraction of full HP.
    pub miss_damage: f64,
    grace_until: f64,
}

impl EventHealth {
    pub fn combo_step(self) -> u32 {
        self.rules.combo_step
    }
}

pub struct Game {
    seed: u64,
    half: crate::mods::HalfRule,
    map: Beatmap,
    clock: GameClock,
    state: Vec<NoteState>,
    cursor: usize,
    expire_scan: usize,
    expire_open: Vec<usize>,
    stats: Stats,
    windows: Windows,
    time: f64,
    start: f64,
    end_time: f64,
    track_ms: f64,
    track: Arc<dyn Song>,
    outro_skipped: bool,
    first_note: f64,
    presses: [f64; 4],
    last_judge: Option<(Judge, f64)>,
    recent_errors: VecDeque<(f64, f64, Judge)>,
    strong: Option<StrongPending>,
    main_beat: f64,
    tko: Option<crate::tko::runtime::Runtime>,
    last_audio_ms: Option<f64>,
    clock_vs_audio: (f64, u64, f64),
    raw_time: f64,
    autoplay_style: crate::autoplay::Settings,
    auto_plan: Option<(crate::autoplay::Settings, Vec<Vec<usize>>)>,
    auto_sched: BTreeSet<(usize, usize)>,
    paused: Option<usize>,
    paused_at: Instant,
    resuming: Option<(Instant, Instant)>,
    played_ms: f64,
    played_at: Option<Instant>,
    last_frame_time: f64,
    scroll_speed: f64,
    mute_hits: bool,
    mash: Mash,
    scoring: Scoring,
    score_basis: Option<(f64, u32)>,
    combo_points: f64,
    bonus_points: f64,
    extra_taps: u32,
    record: bool,
    log_inputs: bool,
    held: bool,
    inputs: Vec<(f64, u8)>,
    timeline: Option<TimelineLog>,
    replay: Option<(Vec<(f64, u8)>, usize)>,
    replay_of: Option<String>,
    live_pp: Option<crate::pp::Live>,
    live_pp_value: Option<f64>,
    sfx_log: Option<Vec<(f64, Sound, f32)>>,
    combo_break: Option<f64>,
    ur_scaled_hint: bool,
    offset: f64,
    shown_offset: f64,
    latency: f64,
    // Map time = speed.map(track_ms - offset), keeping offset in real ms.
    rate: f64,
    speed: Speed,
    defense: Option<DefenseRun>,
    mods: Mods,
    score_mult: f64,
    hp: f64,
    hp_hit: f64,
    hp_miss: f64,
    active_hp_great: f64,
    active_hp_miss: f64,
    event_health: Option<EventHealth>,
    hp_exempt: bool,
    hp_objects: bool,
    failed: Option<(f64, Instant)>,
    fail_linger: f64,
    last_hand: Option<(bool, f64)>,
    quake_at: f64,
    cracks: Vec<(f64, u32)>,
    crumbs: Vec<Crumb>,
    misses: VecDeque<f64>,
    replay_timeline: Option<(crate::difficulty::Graph, Vec<f64>)>,
    kiai_starts: Vec<(f64, f64)>,
    flows: Vec<u8>,
    scares: Vec<f64>,
    next_scare: usize,
    shapeshift: shapeshift::Config,
    tact: crate::tact::Step,
    od_override: f64,
    log: Option<fn(&str)>,
    shape_order: Vec<u8>,
    universes: Option<[Universe; multiverse::COUNT]>,
    universe_count: Option<usize>,
    branches: Option<branches::BranchRun>,
}

/// Overtime scare duration in ms.
pub const SCARE_MS: f64 = 900.0;

pub const FIELD_COUNT: usize = 8;
/// Anchor `(left_frac, mid_y, lean_rad)` for each Multiverse playfield.
pub const HOMES: [(f32, f32, f32); FIELD_COUNT] = [
    (0.02, 70.0, -0.04),
    (0.46, 105.0, 0.05),
    (0.18, 150.0, 0.03),
    (0.5, 205.0, -0.05),
    (0.05, 235.0, -0.03),
    (0.34, 285.0, 0.04),
    (0.12, 330.0, 0.035),
    (0.48, 365.0, -0.04),
];
pub const FIELD_W: f32 = 0.78;
pub const FIRST_FOCUS: usize = 4;

#[derive(Clone, Copy, Default)]
pub struct Focus {
    pub focus: f32,
    pub colour: f32,
    pub grow: f32,
    pub call: f32,
    /// `0..=1` burst spread after taking focus, or `None` when inactive.
    pub burst: Option<f32>,
    pub settle: f32,
    pub aim: f32,
}

impl Focus {
    pub const FULL: Focus = Focus {
        focus: 1.0,
        colour: 1.0,
        grow: 1.0,
        call: 0.0,
        burst: None,
        settle: 1.0,
        aim: 0.0,
    };
}

pub struct Scroll {
    pub t: f64,
    /// Virtual units per `(osu!px/ms * ms)`.
    pub speed: f64,
    /// Visible lane length ahead of the hit target in virtual units.
    pub lane: f64,
    pub mods: Mods,
    /// Time warp shift in ms applied to distant notes.
    pub warp: f64,
    pub live: f64,
    /// `.tko` shared scroll `(table, clock_shift_ms, current_scroll_pos)`.
    pub shared: Option<(std::sync::Arc<crate::tko::scroll::ScrollTable>, f64, f64)>,
}

impl Scroll {
    pub(crate) fn factor(&self, time: f64) -> f64 {
        let mut k = self.live;
        if self.mods.has(Mod::Wave) {
            k *= 1.0 + 0.35 * (std::f64::consts::TAU * time / 4000.0).sin();
        }
        if self.mods.has(Mod::SvChaos) {
            k *= 0.7 + 0.6 * hash01(time);
        }
        k
    }

    #[inline]
    pub fn min_factor(&self) -> f64 {
        let mut k = self.live.min(1.0);
        if self.mods.has(Mod::Wave) {
            k *= 0.65;
        }
        if self.mods.has(Mod::SvChaos) {
            k *= 0.7;
        }
        k
    }

    #[inline]
    pub fn x(&self, time: f64, velocity: f64) -> f32 {
        let ahead = match &self.shared {
            Some((table, shift, now)) => table.x(time - shift) - now,
            None => time - self.t,
        };
        self.x_ahead(time, velocity, ahead)
    }

    #[inline]
    pub fn x_of(&self, time: f64, velocity: f64, timed: bool) -> f32 {
        if timed {
            self.x_ahead(time, velocity, time - self.t)
        } else {
            self.x(time, velocity)
        }
    }

    /// Screen x as positioned at game time `then` (holding motion until released).
    #[inline]
    pub fn x_as_of(&self, time: f64, velocity: f64, then: f64, timed: bool) -> f32 {
        let ahead = match &self.shared {
            Some((table, shift, _)) if !timed => table.x(time - shift) - table.x(then - shift),
            _ => time - then,
        };
        self.x_ahead(time, velocity, ahead)
    }

    #[inline]
    fn x_ahead(&self, time: f64, velocity: f64, ahead: f64) -> f32 {
        let v = velocity * self.speed * self.factor(time);
        // Fade warp out near the drum so notes still arrive on time.
        let near = (ahead * v / self.lane).clamp(0.0, 1.0);
        let u = (ahead - self.warp * near) * v / self.lane;
        let u = if !(0.0..=1.0).contains(&u) {
            u
        } else if self.mods.has(Mod::Accel) {
            1.6 * u - 0.6 * u * u
        } else if self.mods.has(Mod::Brake) {
            0.4 * u + 0.6 * u * u
        } else {
            u
        };
        HIT_X + (u * self.lane) as f32
    }
}

pub const SPEED_MODS: [Mod; 14] = [
    Mod::ConstantSpeed,
    Mod::AntiSv,
    Mod::HyperSv,
    Mod::Crescendo,
    Mod::Drop,
    Mod::Gearbox,
    Mod::Roulette,
    Mod::Swing,
    Mod::SnapSpeed,
    Mod::Split,
    Mod::Leapfrog,
    Mod::Even,
    Mod::Wave,
    Mod::SvChaos,
];

/// Returns `(map_ms, speed_multiplier)` for each don/kat under `mods`.
pub fn note_speed_factors(map: &Beatmap, mods: Mods) -> Vec<(f64, f64)> {
    let mut baked = map.clone();
    setup::bake_speeds(&mut baked, mods);
    let scroll = Scroll {
        t: 0.0,
        speed: 1.0,
        lane: 1.0,
        mods,
        warp: 0.0,
        live: 1.0,
        shared: None,
    };
    map.notes
        .iter()
        .zip(&baked.notes)
        .filter(|(n, _)| matches!(n.kind, Kind::Don | Kind::Kat))
        .map(|(n, b)| {
            (
                n.time,
                b.velocity / n.velocity.max(1e-9) * scroll.factor(n.time),
            )
        })
        .collect()
}

/// Smoothstep in `0..=1` across `e0..e1`.
#[inline]
pub fn smooth(e0: f64, e1: f64, x: f64) -> f64 {
    let x = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// `(bar_index, start_ms, len_ms)` containing `t` (using `fallback` for the last bar), or `None` before the first barline.
#[inline]
pub fn bar_at(bars: &[beatmap::Barline], t: f64, fallback: f64) -> Option<(usize, f64, f64)> {
    let i = bars.partition_point(|b| b.time <= t + 1.0).checked_sub(1)?;
    let start = bars[i].time;
    let len = bars
        .get(i + 1)
        .map_or(fallback, |b| b.time - start)
        .max(1.0);
    Some((i, start, len))
}
/// Extra lead time in ms ahead of output latency for scheduling autoplay sounds.
pub const AUTO_SOUND_LEAD_MS: f64 = 80.0;

pub struct DefenseRun {
    /// `(player_id, name)` in turn order.
    pub team: Vec<(u32, String)>,
    pub me: usize,
    pub lives: u32,
    pub(crate) bars: u32,
    pub rules: Defense,
    /// Owner index into `team` per note.
    pub owner: Vec<u8>,
    pub map_unhittable: Vec<bool>,
    /// Team state from the room, or `None` before the first update.
    pub state: Option<TeamState>,
    pub(crate) tags: Vec<(usize, usize, usize)>,
    pub towers: Vec<Tower>,
    /// Tower index per note, or `None`.
    pub shot: Vec<Option<u8>>,
    /// Map ms at which slows were bought.
    pub slows: Vec<f64>,
    /// Recent team actions `(map_ms, team_idx, action)`.
    pub feed: Vec<(f64, usize, Done)>,
    /// Map ms when the team last lost a life.
    pub lost_at: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Done {
    Bought(DefenseItem),
    TaggedIn,
}

pub struct Tower {
    s: f32,
    side: f32,
    who: usize,
    kat: bool,
    from: f64,
    to: f64,
    notes: Vec<usize>,
}

pub(crate) const DON_TOWER_S: f32 = 250.0;
pub(crate) const KAT_TOWER_S: f32 = 470.0;
pub(crate) const TOWER_SIDE: f32 = LANE_H / 2.0 + 24.0;
/// Lead time in ms before a purchased tower starts firing on the next barline.
pub const TOWER_LEAD_MS: f64 = 1500.0;
pub(crate) const TAG_LEAD_MS: f64 = 1000.0;

pub(crate) const MAX_ROLL_TICKS: usize = 360_000;

#[derive(Clone, Copy, Debug)]
pub struct Crumb {
    at: f64,
    life: f64,
    size: f32,
    start: f32,
    len: f32,
    shift: f32,
}

pub(crate) const CRUMBLE_SPAN: (f32, f32) = (0.25, 0.92);
pub(crate) const CRUMBLE_MAX_SHIFT: f32 = 55.0;
pub(crate) fn crumble_power(combo: u32) -> f32 {
    let c = combo as f32;
    0.25 + 0.75 * (c / 200.0).min(1.0) + 0.4 * ((c - 200.0) / 200.0).clamp(0.0, 1.0)
}

pub(crate) const CRUMBLE_MEND_MS: f64 = 250.0;

pub struct LaneGeo {
    pub rail: Option<Rail>,
    pub len: f32,
    /// Lateral shift per lane quarter (first quarter stays 0).
    pub shatter: [f32; 4],
    /// `(start_px, len_px, shift_px, seam_alpha)` for knocked-out segments.
    pub cracks: Vec<(f32, f32, f32, f32)>,
}

impl LaneGeo {
    #[inline]
    pub fn bent(&self) -> bool {
        self.rail.is_some() || self.shatter.iter().any(|&d| d != 0.0) || !self.cracks.is_empty()
    }

    pub(crate) fn shift(&self, s: f32) -> f32 {
        let mut d = 0.0;
        if s > 0.0 {
            d += self.shatter[((s / self.len * 4.0) as usize).min(3)];
        }
        let mut cracks = 0.0;
        for &(a, l, o, _) in &self.cracks {
            if (a..a + l).contains(&s) {
                cracks += o;
            }
        }
        d + cracks.clamp(-CRUMBLE_MAX_SHIFT, CRUMBLE_MAX_SHIFT)
    }

    /// Returns `(x, y, heading_rad)` at distance `s` and lateral offset `side`.
    #[inline]
    pub fn at(&self, s: f32, side: f32) -> (f32, f32, f32) {
        let side = side + self.shift(s);
        let (x, y, a) = match &self.rail {
            Some(r) => r.at(s),
            None => (HIT_X + s, LANE_Y, 0.0),
        };
        (x + a.sin() * side, y + a.cos() * side, a)
    }
}

/// Linear RGB interpolation between `a` and `b` at `t` in `0..=1`.
#[inline]
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |hex: u32, s: u32| ((hex >> s) & 0xff) as f32;
    [16, 8, 0].into_iter().fold(0, |out, s| {
        out | (((ch(a, s) + (ch(b, s) - ch(a, s)) * t).round() as u32) << s)
    })
}

/// Focused `(left_frac, mid_y)` playfield position.
#[inline]
pub fn parked(f: usize) -> (f32, f32) {
    (
        HOMES[f].0.min(0.97 - FIELD_W),
        HOMES[f].1.clamp(140.0, 350.0),
    )
}

/// Home orbit `(left_frac, mid_y, lean_rad)` for playfield `f` with `count` (`2..=8`) fields.
pub fn home_for(f: usize, count: usize) -> (f32, f32, f32) {
    let count = multiverse::clamp_count(count);
    if count == FIELD_COUNT {
        return HOMES[f];
    }
    let slot = (f * (FIELD_COUNT - 1) + (count - 1) / 2) / (count - 1);
    let y = 140.0 + (350.0 - 140.0) * (f as f32 / (count - 1) as f32);
    (HOMES[slot].0, y, HOMES[slot].2)
}

/// Focused `(left_frac, mid_y)` for playfield `f` with `count` (`2..=8`) fields.
pub fn parked_for(f: usize, count: usize) -> (f32, f32) {
    let count = multiverse::clamp_count(count);
    if count == FIELD_COUNT {
        return parked(f);
    }
    let (left, mid, _) = home_for(f, count);
    (left.min(0.97 - FIELD_W), mid.clamp(140.0, 350.0))
}

pub(crate) fn random_don(time: f64, seed: u64) -> bool {
    let salt = if seed == 0 {
        0.0
    } else {
        ((seed % 1_000_003) as f64 + 1.0) * 1.618
    };
    hash01(time + 0.5 + salt) < 0.5
}

fn audio_start_raw(target: f64, audio: Option<&dyn Audio>) -> f64 {
    target - audio.map_or(0.0, |a| a.latencies_ms().0.max(0.0))
}

impl Game {
    #[inline]
    pub fn new(map: Beatmap, track: Arc<dyn Song>, audio: Option<&dyn Audio>) -> Game {
        Game::with_mods(map, track, audio, Mods::NONE)
    }

    /// `track` must already be prepared at its playback speed.
    #[inline]
    pub fn with_mods(
        map: Beatmap,
        track: Arc<dyn Song>,
        audio: Option<&dyn Audio>,
        mods: Mods,
    ) -> Game {
        Game::with_seed(map, track, audio, mods, 0)
    }

    pub fn with_seed(
        map: Beatmap,
        track: Arc<dyn Song>,
        audio: Option<&dyn Audio>,
        mods: Mods,
        seed: u64,
    ) -> Game {
        Game::with_half(map, track, audio, mods, seed, Default::default())
    }

    pub fn with_half(
        mut map: Beatmap,
        track: Arc<dyn Song>,
        audio: Option<&dyn Audio>,
        mods: Mods,
        seed: u64,
        half: crate::mods::HalfRule,
    ) -> Game {
        // Map-clock gimmicks use chart timestamps rather than OSU_TIMING_MS-shifted audio time.
        let shift = match &map.gimmick {
            Some(g) if g.motion.map_clock => 0.0,
            _ => beatmap::OSU_TIMING_MS,
        };
        if let Some(g) = map.gimmick.clone() {
            g.motion.apply(&mut map, shift);
        }
        apply_to_map(&mut map, mods, seed, half);
        let tko = map.gimmick.clone().map(|g| {
            let beats: Vec<crate::tko::runtime::BeatSection> = map
                .control_points
                .iter()
                .map(|c| crate::tko::runtime::BeatSection {
                    start: c.time,
                    origin: c.beat_origin,
                    length: c.beat_length,
                    kiai: c.kiai,
                })
                .collect();
            crate::tko::runtime::Runtime::with_beats(
                g,
                map.notes.iter().map(|n| crate::tko::runtime::NoteInfo {
                    time: n.time,
                    class: match n.kind {
                        Kind::Don => crate::tko::runtime::NoteClass::Don,
                        Kind::Kat => crate::tko::runtime::NoteClass::Kat,
                        _ => crate::tko::runtime::NoteClass::Long,
                    },
                    big: n.big,
                }),
                shift,
                &beats,
            )
        });
        let first_note = map.notes.first().map(|n| n.time).unwrap_or(0.0);
        let end_time = map.notes.iter().map(|n| n.end_time).fold(0.0, f64::max);
        let start = beatmap::play_start(first_note, map.meta.audio_lead_in);
        let rate = track.rate().clamp(0.25, 4.0);
        let speed = Speed::for_play(mods, rate, first_note, end_time);
        let track_ms = audio
            .map(|a| track.frames() as f64 / a.rate() as f64 * 1000.0)
            .unwrap_or(f64::INFINITY);
        let track_start = speed.track(start);
        if let Some(a) = audio {
            a.play(track.clone(), track_start);
        }
        let clock_start = audio_start_raw(track_start, audio);
        let initial_time = if clock_start == track_start {
            start
        } else {
            speed.map(clock_start)
        };
        let state = map
            .notes
            .iter()
            .map(|n| NoteState {
                ticks: if n.kind == Kind::Roll && n.tick_spacing > 0.0 && !n.tiny {
                    // Cap ticks to prevent OOM on near-zero beat lengths.
                    vec![
                        false;
                        (((n.end_time - n.time) / n.tick_spacing + 0.5).floor() as usize)
                            .min(MAX_ROLL_TICKS)
                            + 1
                    ]
                } else {
                    Vec::new()
                },
                ..Default::default()
            })
            .collect();
        let main_beat = {
            let cps = &map.control_points;
            let mut spans: Vec<(f64, f64)> = Vec::new();
            for (i, cp) in cps.iter().enumerate() {
                let ms = (cps.get(i + 1).map_or(end_time, |n| n.time) - cp.time).max(0.0);
                match spans
                    .iter_mut()
                    .find(|s| (s.0 - cp.beat_length).abs() < 0.01)
                {
                    Some(s) => s.1 += ms,
                    None => spans.push((cp.beat_length, ms)),
                }
            }
            spans
                .into_iter()
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .map_or(500.0, |s| s.0)
        };
        // Normal branch (0) plays the fewest notes in branching charts.
        let hit_count = (map.notes.iter().enumerate())
            .filter(|&(i, n)| {
                n.judged() && map.branching.as_ref().is_none_or(|b| b.plays(i, |_| 0))
            })
            .count();
        let hits = hit_count.max(1) as f64;
        let hp_drain = mods.hp(map.meta.hp);
        let hp_hit = 1.0 / (3.0 * hits * beatmap::difficulty_range(hp_drain, 0.5, 0.75, 0.98));
        let hp_miss = beatmap::difficulty_range(hp_drain, 0.0018, 0.0075, 0.0120);
        let active_hp_great = beatmap::difficulty_range(hp_drain, 0.025, 0.015, 0.008);
        let active_hp_miss = beatmap::difficulty_range(hp_drain, 0.04, 0.08, 0.13);
        let mut kiai_starts = Vec::new();
        let mut was_kiai = false;
        for cp in &map.control_points {
            if cp.kiai && !was_kiai {
                kiai_starts.push((cp.time, cp.beat_length));
            }
            was_kiai = cp.kiai;
        }
        let flows = flows(&map);
        let scares = if mods.has(Mod::Overtime) {
            let span = (end_time - first_note - 12_000.0).max(0.0);
            let n = (1 + (span / 75_000.0) as usize).min(4);
            let mut at: Vec<f64> = (0..n)
                .map(|k| first_note + 8000.0 + span * hash01(first_note + k as f64 * 13.7 + 0.9))
                .collect();
            at.sort_by(f64::total_cmp);
            at
        } else {
            Vec::new()
        };
        let shapeshift = shapeshift::Config::default();
        let shape_order = shape_order(&map, mods, shapeshift);
        let mut game = Game {
            seed,
            half,
            windows: Windows::for_map(
                &map.meta,
                mods,
                crate::od_override::DEFAULT,
                WindowRule::Osu,
            ),
            map,
            clock: GameClock::new(clock_start, audio.is_some()),
            state,
            cursor: 0,
            expire_scan: 0,
            expire_open: Vec::new(),
            stats: Stats::default(),
            time: initial_time,
            start,
            end_time,
            track_ms,
            track,
            outro_skipped: false,
            first_note,
            presses: [f64::NEG_INFINITY; 4],
            last_judge: None,
            recent_errors: VecDeque::new(),
            strong: None,
            main_beat,
            tko,
            last_audio_ms: None,
            clock_vs_audio: (0.0, 0, 0.0),
            raw_time: clock_start,
            autoplay_style: crate::autoplay::Settings::default(),
            auto_plan: None,
            auto_sched: BTreeSet::new(),
            paused: None,
            paused_at: Instant::now(),
            resuming: None,
            played_ms: 0.0,
            played_at: None,
            last_frame_time: f64::NEG_INFINITY,
            scroll_speed: 1.0,
            mute_hits: false,
            mash: Mash::Nearest,
            scoring: Scoring::Lazer,
            score_basis: None,
            combo_points: 0.0,
            bonus_points: 0.0,
            extra_taps: 0,
            record: false,
            log_inputs: false,
            held: false,
            inputs: Vec::new(),
            timeline: None,
            replay: None,
            replay_of: None,
            live_pp: None,
            live_pp_value: None,
            sfx_log: None,
            combo_break: None,
            ur_scaled_hint: true,
            offset: 0.0,
            shown_offset: 0.0,
            latency: 0.0,
            rate,
            speed,
            mods,
            score_mult: mods.multiplier(),
            hp: if mods.has(Mod::ActiveHealth) {
                1.0
            } else {
                0.0
            },
            hp_hit,
            hp_miss,
            active_hp_great,
            active_hp_miss,
            event_health: None,
            hp_exempt: false,
            hp_objects: hit_count > 0,
            failed: None,
            fail_linger: 1.6,
            last_hand: None,
            quake_at: f64::NEG_INFINITY,
            cracks: Vec::new(),
            crumbs: Vec::new(),
            misses: VecDeque::new(),
            replay_timeline: None,
            kiai_starts,
            flows,
            scares,
            next_scare: 0,
            shapeshift,
            tact: crate::tact::step(crate::tact::DEFAULT),
            od_override: crate::od_override::DEFAULT,
            log: None,
            shape_order,
            universes: None,
            universe_count: None,
            defense: None,
            branches: None,
        };
        game.start_branches();
        game
    }

    pub fn with_settings(mut self, s: &Settings) -> Game {
        self.shapeshift = s.shapeshift;
        self.shape_order = shape_order(&self.map, self.mods, s.shapeshift);
        self.tact = s.tact;
        self.od_override = s.od_override;
        self.log = s.log;
        self.windows = Windows::for_map(&self.map.meta, self.mods, s.od_override, WindowRule::Osu);
        self
    }

    pub fn use_mod_settings(
        &mut self,
        universes: Option<[Universe; multiverse::COUNT]>,
        shapeshift: Option<shapeshift::Config>,
    ) {
        if universes.is_some() {
            self.universes = universes;
        }
        if let Some(s) = shapeshift {
            self.shapeshift = s;
            self.shape_order = shape_order(&self.map, self.mods, s);
        }
    }

    pub fn set_universe_count(&mut self, count: Option<usize>) {
        self.universe_count = count.map(multiverse::clamp_count);
    }

    /// Configures Defense co-op mode (`team` in turn order, local index `me`) and marks play `hp_exempt`.
    pub fn set_defense(&mut self, team: Vec<(u32, String)>, me: usize, rules: Defense) {
        let (lives, bars) = (rules.lives, rules.bars);
        let n = self.map.notes.len();
        let map_unhittable = self.map.notes.iter().map(|n| n.unhittable).collect();
        self.hp_exempt = true;
        self.defense = Some(DefenseRun {
            team,
            me,
            lives,
            bars,
            rules,
            owner: vec![0; n],
            map_unhittable,
            state: None,
            tags: Vec::new(),
            towers: Vec::new(),
            shot: vec![None; n],
            slows: Vec::new(),
            feed: Vec::new(),
            lost_at: f64::NEG_INFINITY,
        });
        self.refresh_defense();
    }

    #[inline]
    pub fn turn_of_bar(&self, bar: usize) -> usize {
        let Some(d) = &self.defense else { return 0 };
        let bars = d.bars.max(1) as usize;
        let turn = bar / bars;
        d.tags
            .iter()
            .find(|&&(t, from, _)| t == turn && bar >= from)
            .map_or(turn % d.team.len().max(1), |t| t.2)
    }

    /// Bar index containing map ms `t` (`0` before the first barline; +1 ms tolerance for notes on barlines).
    #[inline]
    pub fn bar_at(&self, t: f64) -> usize {
        self.map
            .barlines
            .partition_point(|b| b.time <= t + 1.0)
            .saturating_sub(1)
    }

    pub(crate) fn refresh_defense(&mut self) {
        let owners: Vec<u8> = self
            .map
            .notes
            .iter()
            .map(|n| self.turn_of_bar(self.bar_at(n.time)) as u8)
            .collect();
        let Some(d) = &mut self.defense else { return };
        d.owner = owners;
        for (i, n) in self.map.notes.iter_mut().enumerate() {
            if matches!(n.kind, Kind::Don | Kind::Kat) {
                n.unhittable =
                    d.map_unhittable[i] || d.owner[i] as usize != d.me || d.shot[i].is_some();
            }
        }
        self.score_basis = None;
    }

    #[inline]
    pub(crate) fn mine(&self, i: usize) -> bool {
        self.defense
            .as_ref()
            .is_none_or(|d| d.owner[i] as usize == d.me)
    }

    pub(crate) fn tower_takes(&self, i: usize) -> bool {
        self.defense
            .as_ref()
            .is_some_and(|d| d.shot[i].is_some() && d.owner[i] as usize == d.me)
            && self.state[i].judged.is_none()
    }

    pub fn set_team(&mut self, state: TeamState) {
        let Some(d) = &mut self.defense else { return };
        if d.state.is_some_and(|old| state.lives < old.lives) {
            d.lost_at = self.time;
        }
        d.state = Some(state);
        if state.lives == 0 {
            self.fail(self.time);
        }
    }

    #[inline]
    pub fn lives_left(&self) -> Option<u32> {
        self.defense
            .as_ref()
            .map(|d| d.state.map_or(d.lives, |s| s.lives))
    }

    /// Returns `(active_turn_idx, bars_until_mine)` at map ms `t`, or `None` outside Defense.
    #[inline]
    pub fn defense_turn_at(&self, t: f64) -> Option<(usize, usize)> {
        let d = self.defense.as_ref()?;
        let bar = self.bar_at(t);
        let turn = self.turn_of_bar(bar);
        let reach = 2 * d.bars.max(1) as usize * d.team.len().max(1);
        let wait = (0..reach)
            .find(|&k| self.turn_of_bar(bar + k) == d.me)
            .unwrap_or(reach);
        Some((turn, wait))
    }

    #[inline]
    pub fn can_tag_in(&self, t: f64) -> bool {
        let Some(d) = &self.defense else { return false };
        let bars = d.bars.max(1) as usize;
        let (bar, from) = (self.bar_at(t), self.bar_at(t + TAG_LEAD_MS) + 1);
        self.turn_of_bar(bar) != d.me
            && from / bars == bar / bars
            && from < self.map.barlines.len()
            && !d.tags.iter().any(|g| g.0 == bar / bars)
            && self.tag_ins_left() > 0
    }

    #[inline]
    pub fn tag_ins_left(&self) -> u32 {
        self.defense.as_ref().map_or(0, |d| {
            let used = d.tags.iter().filter(|g| g.2 == d.me).count() as u32;
            d.rules.tag_ins.saturating_sub(used)
        })
    }

    /// Map ms when a tower bought at `at` stops firing (`f64::INFINITY` if past map end).
    pub fn tower_until(&self, at: f64) -> f64 {
        let bars = &self.map.barlines;
        let first = bars.partition_point(|b| b.time < at + TOWER_LEAD_MS);
        bars.get(first + TOWER_BARS)
            .map_or(f64::INFINITY, |b| b.time)
    }

    #[inline]
    pub fn tower_active(&self, t: f64) -> bool {
        self.defense
            .as_ref()
            .is_some_and(|d| d.towers.iter().any(|tw| t < tw.to))
    }

    /// Applies a Defense action from player `from` in room order.
    pub fn defense_act(&mut self, from: u32, act: DefenseAct) {
        let Some(who) = self
            .defense
            .as_ref()
            .and_then(|d| d.team.iter().position(|p| p.0 == from))
        else {
            return;
        };
        let bars = self.defense.as_ref().map_or(1, |d| d.bars.max(1) as usize);
        let (at, done) = match act {
            DefenseAct::Buy { item, at, .. } => {
                match item {
                    DefenseItem::Slow => {
                        if let Some(d) = &mut self.defense {
                            d.slows.push(at);
                        }
                    }
                    DefenseItem::DonTower | DefenseItem::KatTower => {
                        let kat = item == DefenseItem::KatTower;
                        let bars = &self.map.barlines;
                        let first = bars.partition_point(|b| b.time < at + TOWER_LEAD_MS);
                        let from = bars.get(first).map_or(f64::INFINITY, |b| b.time);
                        let to = self.tower_until(at);
                        let notes = &self.map.notes;
                        let Some(d) = &mut self.defense else { return };
                        let k = d.towers.len() as u8;
                        let mut taken = Vec::new();
                        for (i, n) in notes.iter().enumerate() {
                            let colour = if kat { Kind::Kat } else { Kind::Don };
                            if n.kind == colour
                                && (from..to).contains(&n.time)
                                && !d.map_unhittable[i]
                                && d.shot[i].is_none()
                            {
                                d.shot[i] = Some(k);
                                taken.push(i);
                            }
                        }
                        let side = if kat { TOWER_SIDE } else { -TOWER_SIDE };
                        d.towers.push(Tower {
                            s: if kat { KAT_TOWER_S } else { DON_TOWER_S },
                            side,
                            who,
                            kat,
                            from,
                            to,
                            notes: taken,
                        });
                        self.refresh_defense();
                    }
                    DefenseItem::Shield | DefenseItem::Heal => {}
                }
                (at, Done::Bought(item))
            }
            DefenseAct::TagIn { at } => {
                let (bar, from_bar) = (self.bar_at(at), self.bar_at(at + TAG_LEAD_MS) + 1);
                let Some(d) = &mut self.defense else { return };
                let turn = bar / bars;
                let used = d.tags.iter().filter(|g| g.2 == who).count();
                if from_bar / bars != turn
                    || d.tags.iter().any(|g| g.0 == turn)
                    || used >= d.rules.tag_ins as usize
                {
                    return;
                }
                d.tags.push((turn, from_bar, who));
                self.refresh_defense();
                (at, Done::TaggedIn)
            }
        };
        if let Some(d) = &mut self.defense {
            d.feed.push((at, who, done));
            if d.feed.len() > 4 {
                d.feed.remove(0);
            }
        }
    }

    pub fn team_state(&self) -> Option<TeamState> {
        self.defense.as_ref().map(|d| {
            d.state.unwrap_or(TeamState {
                lives: d.lives,
                max: d.lives,
                ..TeamState::default()
            })
        })
    }

    /// Track time in ms (before audio offset) for map time `m`.
    pub fn track_at(&self, m: f64) -> f64 {
        self.speed.track(m)
    }

    #[inline]
    pub fn speed(&self) -> Speed {
        self.speed
    }

    pub fn failed(&self) -> bool {
        self.failed.is_some()
            || (!self.mods.has(Mod::NoFail)
                && !self.mods.has(Mod::Autoplay)
                && !self.mods.has(Mod::ActiveHealth)
                && !self.hp_exempt
                && !(self.scoring.lazer() && !self.hp_objects)
                && self.hp < 0.5)
    }

    pub fn failed_early(&self) -> bool {
        self.failed.is_some()
    }

    pub(crate) fn add_score(&mut self, base: f64) {
        if self.scoring == Scoring::Classic {
            self.stats.score += (base * self.score_mult) as u64;
        }
    }

    fn score_basis(&mut self) -> (f64, u32) {
        let scoring = self.scoring;
        *self.score_basis.get_or_insert_with(|| {
            let n = self
                .map
                .notes
                .iter()
                .zip(&self.state)
                .filter(|(n, st)| n.judged() && st.judged_at != f64::NEG_INFINITY)
                .count() as u32;
            let max = if scoring.lazer() {
                300.0 * (1..=n).map(lazer_combo_weight).sum::<f64>()
            } else {
                300.0 * (0..n).map(combo_weight).sum::<f64>()
            };
            (max, n)
        })
    }

    fn rescore_lazer(&mut self, judge: Judge) {
        let base = match (self.scoring, judge) {
            (Scoring::LazerV6, _) | (_, Judge::Great) => 300.0,
            (_, Judge::Ok) => 150.0,
            (_, Judge::Miss) => 0.0,
        };
        self.combo_points += base * lazer_combo_weight(self.stats.combo);
        self.lazer_total();
    }

    pub(crate) fn add_bonus(&mut self, points: f64) {
        if self.scoring.lazer() && self.failed.is_none() {
            self.bonus_points += points;
            self.lazer_total();
        }
    }

    fn lazer_total(&mut self) {
        let (max_points, notes) = self.score_basis();
        let s = &self.stats;
        let judged = (s.great + s.ok + s.miss).min(notes);
        let combo_progress = if max_points > 0.0 {
            (self.combo_points / max_points).min(1.0)
        } else {
            1.0
        };
        let accuracy_progress = if notes > 0 {
            judged as f64 / notes as f64
        } else {
            1.0
        };
        let total = 250_000.0 * combo_progress
            + 750_000.0 * s.accuracy().powf(3.6) * accuracy_progress
            + self.bonus_points;
        self.stats.score = (total.round() * self.score_mult).round() as u64;
    }

    pub(crate) fn rescore(&mut self, judge: Judge, combo: u32) {
        let (max_points, notes) = self.score_basis();
        self.combo_points += match judge {
            Judge::Great => 300.0 * combo_weight(combo),
            Judge::Ok => 150.0 * combo_weight(combo),
            Judge::Miss => 0.0,
        };
        let s = &self.stats;
        let judged = (s.great + s.ok + s.miss).min(notes);
        if max_points > 0.0 && notes > 0 {
            let combo_part = 700_000.0 * (self.combo_points / max_points).min(1.0);
            let accuracy_part = 300_000.0 * s.accuracy().powi(10) * judged as f64 / notes as f64;
            self.stats.score = ((combo_part + accuracy_part) * self.score_mult).round() as u64;
        }
    }

    pub fn set_event_health(&mut self, hp: f64, lives: u8, rules: EventHealthRules) {
        self.hp = hp.clamp(0.0, 1.0);
        self.event_health = Some(EventHealth {
            rules,
            lives,
            losses: 0,
            streak_hits: 0,
            miss_damage: 0.0,
            grace_until: f64::NEG_INFINITY,
        });
    }

    /// Remaining post-life-loss grace in real ms (`0` when inactive).
    pub fn event_grace_left_ms(&self) -> f64 {
        self.event_health.map_or(0.0, |event| {
            ((event.grace_until - self.time) / self.speed.rate_at(self.time)).max(0.0)
        })
    }

    pub fn event_health(&self) -> Option<EventHealth> {
        self.event_health
    }

    pub fn take_event_hit(&mut self, hp: f64) {
        if self.event_health.is_some() && self.failed.is_none() {
            self.change_active_health(-hp.clamp(0.0, 1.0), self.time);
        }
    }

    fn change_active_health(&mut self, delta: f64, time: f64) {
        if delta < 0.0
            && self
                .event_health
                .is_some_and(|event| time < event.grace_until)
        {
            return;
        }
        self.hp = (self.hp + delta).clamp(0.0, 1.0);
        if delta >= 0.0 || self.hp > 0.0 {
            return;
        }
        if let Some(event) = &mut self.event_health {
            event.lives = event.lives.saturating_sub(1);
            event.losses += 1;
            if event.lives > 0 {
                self.hp = event.rules.respawn_hp;
                event.grace_until = time + event.rules.grace_ms * self.speed.rate_at(time);
                return;
            }
            self.fail(time);
        } else if !self.hp_exempt && !self.mods.has(Mod::Autoplay) {
            self.fail(time);
        }
    }

    fn active_drain(&self) -> f64 {
        self.active_hp_miss
            * self
                .event_health
                .map_or(1.0, |event| event.rules.miss_scale)
    }

    pub(crate) fn fail(&mut self, t: f64) {
        if self.failed.is_none() {
            self.failed = Some((t, Instant::now()));
        }
    }

    /// Advances clock and judging; returns `true` once the play has finished.
    pub fn update(&mut self, now: Instant, audio: Option<&dyn Audio>, offset: f64) -> bool {
        self.offset = offset;
        let playing = self.paused.is_none() && self.resuming.is_none() && self.failed.is_none();
        if let Some(at) = self.played_at.filter(|_| playing) {
            // Cap stalled frame deltas (e.g. window drag or sleep) at 1 s.
            self.played_ms += now.saturating_duration_since(at).as_secs_f64().min(1.0) * 1000.0;
        }
        self.played_at = playing.then_some(now);
        if let Some(live) = &mut self.live_pp {
            let st = &self.stats;
            self.live_pp_value = live.update(st.great, st.ok, st.miss, st.max_combo);
        }
        if self.resuming.is_some_and(|(_, end)| now >= end) {
            self.resume(audio);
        }
        if self.paused.is_some() || self.held {
            self.clock.hold(now);
            self.time = self.speed.map(self.raw_time - offset);
            return false;
        }
        let audio_ms = audio.and_then(|a| a.position_ms(now));
        let raw = self.clock.update(now, audio_ms);
        self.last_audio_ms = audio_ms;
        if let Some(a) = audio_ms {
            let off = raw - a;
            self.clock_vs_audio = (
                self.clock_vs_audio.0 + off,
                self.clock_vs_audio.1 + 1,
                self.clock_vs_audio.2.max(off.abs()),
            );
        }
        self.raw_time = raw;
        self.time = self.speed.map(raw - offset);
        if let Some((_, at)) = self.failed {
            return now.duration_since(at).as_secs_f64() > self.fail_linger;
        }
        if let Some(log) = &mut self.timeline
            && log.sampled.is_none_or(|at| {
                now.saturating_duration_since(at) >= Duration::from_millis(CLOCK_SAMPLE_MS)
            })
        {
            log.sample(now, self.time);
        }
        self.feed_replay(audio);
        // Only expire up to previous frame's time so concurrently stamped presses still find their note.
        let upto = self.last_frame_time.min(self.time);
        self.last_frame_time = self.time;
        self.expire(upto);
        self.pick_branches(upto);
        self.play_combo_break(audio);
        self.play_scares(audio);
        self.outro_skipped
            || self.time > self.end_time + 1500.0
            || (raw > self.track_ms + 500.0
                && self.time >= self.end_time
                && self.cursor >= self.map.notes.len())
    }

    pub fn can_skip_outro(&self) -> bool {
        self.cursor >= self.map.notes.len()
            && !self.map.notes.is_empty()
            && self.replay.is_none()
            && self.failed.is_none()
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn run_out_of_notes(&mut self) {
        self.expire(self.end_time + 1000.0);
    }

    /// Marks the outro to finish on the next `update` if `can_skip_outro`; returns whether it skipped.
    pub fn skip_outro(&mut self) -> bool {
        let skipped = self.can_skip_outro();
        self.outro_skipped |= skipped;
        skipped
    }

    pub(crate) fn auto_keys(&mut self) -> &[Vec<usize>] {
        let style = self.autoplay_style;
        if self.auto_plan.as_ref().is_none_or(|(s, _)| *s != style) {
            let hits: Vec<usize> = (0..self.map.notes.len())
                .filter(|&i| self.map.notes[i].judged())
                .collect();
            let notes: Vec<(f64, bool, bool)> = hits
                .iter()
                .map(|&i| {
                    (
                        self.map.notes[i].time,
                        self.map.notes[i].kind == Kind::Kat,
                        self.map.notes[i].big,
                    )
                })
                .collect();
            let mut plan = vec![Vec::new(); self.map.notes.len()];
            // Measure rests against main_beat so gimmick BPM spikes don't distort alternation.
            for (&i, mut keys) in
                hits.iter()
                    .zip(crate::autoplay::note_keys(&notes, self.main_beat, style))
            {
                if self.map.notes[i].special == Special::Kadon && keys.len() == 2 {
                    if keys[0] < 2 {
                        keys[0] = 0;
                        keys[1] = 2;
                    } else {
                        keys[0] = 3;
                        keys[1] = 1;
                    }
                }
                plan[i] = keys;
            }
            self.auto_plan = Some((style, plan));
        }
        &self.auto_plan.as_ref().unwrap().1
    }

    pub fn autoplay(&mut self, audio: Option<&dyn Audio>) {
        let t = self.time;
        let running =
            self.paused.is_none() && self.resuming.is_none() && !self.held && self.failed.is_none();
        if !running {
            self.auto_sched.clear();
            return;
        }
        if let Some(a) = audio.filter(|_| !self.mute_hits) {
            let lead = a.latencies_ms().0 + AUTO_SOUND_LEAD_MS;
            for (song_ms, sfx, volume) in self.plan_auto_sounds(lead) {
                a.sfx_at_song(sfx, volume, song_ms);
            }
        }
        for i in self.cursor..self.map.notes.len() {
            let n = &self.map.notes[i];
            if n.time > t {
                break;
            }
            let (time, kind) = (n.time, n.kind);
            let st = &self.state[i];
            match kind {
                Kind::Don | Kind::Kat if st.judged.is_none() && n.judged() => {
                    for (j, key) in self.auto_keys()[i].clone().into_iter().enumerate() {
                        self.auto_hit(key, time, audio, (i, j));
                    }
                }
                // Skip rolls over notes and sub-0.1 fake sliders so ticks don't misjudge notes.
                Kind::Roll if !st.finished && !n.tiny && !self.roll_over_notes(i) => {
                    let spacing = self.map.notes[i].tick_spacing;
                    let k = ((t - time) / spacing).floor().max(0.0) as usize;
                    if self.state[i].ticks.get(k).is_some_and(|hit| !hit) {
                        let key = crate::autoplay::roll_key(k, self.autoplay_style.left_handed);
                        self.auto_hit(key, time + k as f64 * spacing, audio, (i, k));
                    }
                }
                // Rate-limit swell hits to >40 ms and yield to overlapping notes.
                Kind::Swell if !st.finished => {
                    let next_kat = st.last_was_kat != Some(true);
                    if t - self
                        .presses
                        .iter()
                        .cloned()
                        .fold(f64::NEG_INFINITY, f64::max)
                        > 40.0
                        && self.note_under_swell(t, Some(next_kat)).is_none()
                    {
                        self.auto_hit(if next_kat { 0 } else { 1 }, t, audio, (i, usize::MAX));
                    }
                }
                _ => {}
            }
        }
    }

    /// Schedules upcoming autoplay sounds within `lead` ms of song time, returning `(song_ms, sound, volume)`.
    pub fn plan_auto_sounds(&mut self, lead: f64) -> Vec<(f64, Sound, f32)> {
        let mut out = Vec::new();
        let horizon = self.speed.track(self.time) + lead;
        self.auto_sched.retain(|&(i, _)| i >= self.cursor);
        for i in self.cursor..self.map.notes.len() {
            let n = &self.map.notes[i];
            if self.speed.track(n.time) > horizon {
                break;
            }
            let (time, kind, big) = (n.time, n.kind, n.big);
            let st = &self.state[i];
            match kind {
                Kind::Don | Kind::Kat if st.judged.is_none() && n.judged() => {
                    let keys = self.auto_keys()[i].clone();
                    for (j, &key) in keys.iter().enumerate() {
                        if !self.auto_sched.insert((i, j)) {
                            continue;
                        }
                        let finisher = big && j > 0 && (keys[j - 1] < 2) != (key < 2);
                        let sfx = match (kind == Kind::Kat, finisher) {
                            (false, false) => Sound::Don,
                            (false, true) => Sound::BigDon,
                            (true, false) => Sound::Kat,
                            (true, true) => Sound::BigKat,
                        };
                        out.push((
                            self.speed.track(time) + self.offset + self.latency,
                            sfx,
                            self.volume_at(time),
                        ));
                    }
                }
                Kind::Roll if !st.finished && !n.tiny && !self.roll_over_notes(i) => {
                    let spacing = self.map.notes[i].tick_spacing;
                    // Sub-10 ms ticks are too dense to pre-schedule.
                    if spacing < 10.0 {
                        continue;
                    }
                    let first = ((self.time - time) / spacing).floor().max(0.0) as usize;
                    for k in first..first + 16 {
                        let at = time + k as f64 * spacing;
                        if self.speed.track(at) > horizon
                            || self.state[i].ticks.get(k).is_none_or(|&hit| hit)
                        {
                            break;
                        }
                        if self.auto_sched.insert((i, k)) {
                            let key = crate::autoplay::roll_key(k, self.autoplay_style.left_handed);
                            let sfx = if key == 0 || key == 3 {
                                Sound::Kat
                            } else {
                                Sound::Don
                            };
                            let song_ms = self.speed.track(at) + self.offset + self.latency;
                            out.push((song_ms, sfx, self.volume_at(at)));
                        }
                    }
                }
                _ => {}
            }
        }
        out
    }

    pub(crate) fn drop_scheduled(&mut self) {
        self.auto_sched.clear();
    }

    pub(crate) fn roll_over_notes(&self, i: usize) -> bool {
        let notes = &self.map.notes;
        let n = &notes[i];
        notes[notes.partition_point(|m| m.time < n.time)..]
            .iter()
            .take_while(|m| m.time <= n.end_time)
            .any(|m| m.judged())
    }

    pub(crate) fn auto_hit(
        &mut self,
        key: usize,
        t: f64,
        audio: Option<&dyn Audio>,
        id: (usize, usize),
    ) {
        if self.record || self.log_inputs {
            self.inputs.push((t, key as u8));
        }
        self.presses[key] = t;
        let sfx = self.judge_press(key, key == 0 || key == 3, t);
        let planned = self.auto_sched.remove(&id);
        if let Some(a) = audio.filter(|_| !planned && !self.mute_hits) {
            a.sfx_at(sfx, self.volume_at(t));
        }
    }

    pub(crate) fn volume_at(&self, t: f64) -> f32 {
        beatmap::control_point_at(&self.map.control_points, t).volume
    }

    pub(crate) fn play_combo_break(&mut self, audio: Option<&dyn Audio>) {
        let Some(t) = self.combo_break.take() else {
            return;
        };
        if let Some(log) = &mut self.sfx_log {
            log.push((t, Sound::ComboBreak, COMBO_BREAK_GAIN));
        }
        if let Some(a) = audio.filter(|_| !self.mute_hits) {
            a.sfx_at(Sound::ComboBreak, COMBO_BREAK_GAIN);
        }
    }

    pub(crate) fn play_scares(&mut self, audio: Option<&dyn Audio>) {
        while let Some(&at) = self
            .scares
            .get(self.next_scare)
            .filter(|&&at| at <= self.time)
        {
            self.next_scare += 1;
            // Skip scares jumped past by seeking.
            if self.time - at > SCARE_MS {
                continue;
            }
            if let Some(log) = &mut self.sfx_log {
                log.push((at, Sound::Scream, 1.0));
            }
            if let Some(a) = audio.filter(|_| !self.mute_hits) {
                a.sfx_at(Sound::Scream, 1.0);
            }
        }
    }

    pub fn toggle_held(&mut self, audio: Option<&dyn Audio>) {
        self.held = !self.held;
        self.drop_scheduled();
        if let Some(a) = audio {
            a.set_paused(self.held);
        }
    }

    pub fn has_constant_speed(&self) -> bool {
        self.speed.is_constant()
    }

    pub fn change_speed(
        &mut self,
        track: Arc<dyn Song>,
        rate: f64,
        audio: Option<&dyn Audio>,
        offset: f64,
    ) {
        self.speed = Speed::constant(rate);
        let target = self.speed.track(self.time) + offset;
        if let Some(a) = audio {
            self.track_ms = track.frames() as f64 / a.rate() as f64 * 1000.0;
            a.play(track.clone(), target);
            a.set_paused(self.held || self.paused.is_some());
        }
        let clock_start = audio_start_raw(target, audio);
        self.drop_scheduled();
        self.track = track;
        self.clock = GameClock::new(clock_start, audio.is_some());
        self.raw_time = clock_start;
    }

    pub fn pause(&mut self, audio: Option<&dyn Audio>) {
        self.drop_scheduled();
        self.cancel_resume();
        self.held = false;
        if self.paused.is_none() {
            self.paused = Some(0);
            self.paused_at = Instant::now();
            if let Some(a) = audio {
                a.set_paused(true);
            }
            if let Some(log) = &mut self.timeline {
                log.sample(self.paused_at, self.time);
                log.paused = Some(log.ms(self.paused_at));
            }
        }
    }

    pub fn resume(&mut self, audio: Option<&dyn Audio>) {
        self.drop_scheduled();
        self.resuming = None;
        if self.paused.take().is_none() {
            return;
        }
        if let Some(a) = audio {
            a.set_paused(false);
        }
        if let Some(log) = &mut self.timeline {
            if let Some(from) = log.paused.take() {
                let to = log.ms(Instant::now());
                log.timeline.pauses.push((from, to));
            }
            log.sampled = None;
        }
    }

    pub fn resume_after(&mut self, delay: std::time::Duration, audio: Option<&dyn Audio>) {
        if delay.is_zero() {
            self.resume(audio);
        } else if self.paused.is_some() {
            let now = Instant::now();
            self.resuming = Some((now, now + delay));
        }
    }

    pub fn cancel_resume(&mut self) {
        if self.resuming.take().is_some() {
            self.paused_at = Instant::now();
        }
    }

    /// Suggests an offset adjustment relative to `current_offset` (returns `None` with `< 10` hits).
    pub fn offset_suggestion(&self, current_offset: f64) -> Option<OffsetHint> {
        const MIN_HITS: usize = 10;
        const MAX_HITS: usize = 200;
        const TARGET_MARGIN_MS: f64 = 3.0;
        const PRIOR_MS: f64 = 10.0;

        let s = &self.stats;
        if s.errors.len() < MIN_HITS {
            return None;
        }
        let from = s.errors.len().saturating_sub(MAX_HITS);
        let corrected: Vec<f64> = s.errors[from..]
            .iter()
            .zip(&s.error_offsets[from..])
            .map(|(e, o)| e - (current_offset - o))
            .collect();
        let n = corrected.len();
        if !self.ur_scaled_hint {
            let estimate = calibrate::estimate(&corrected[n.saturating_sub(40)..], current_offset)?;
            let significant = estimate.error_ms.abs() >= 3.0;
            return Some(OffsetHint {
                estimate,
                needed: MIN_HITS,
                significant,
            });
        }
        let probe = calibrate::estimate(&corrected[n.saturating_sub(40)..], current_offset)?;
        let sigma = probe.ur / 10.0;
        let needed = ((1.96 * sigma / TARGET_MARGIN_MS).powi(2).ceil() as usize)
            .clamp(MIN_HITS * 2, MAX_HITS);
        let mut estimate =
            calibrate::estimate(&corrected[n.saturating_sub(needed)..], current_offset)?;
        let se = estimate.margin_ms / 1.96;
        let shrink = PRIOR_MS.powi(2) / (PRIOR_MS.powi(2) + se.powi(2));
        estimate.suggested_offset = (current_offset + estimate.error_ms * shrink).round();
        let significant = estimate.error_ms.abs() > estimate.margin_ms.max(2.0);
        Some(OffsetHint {
            estimate,
            needed,
            significant,
        })
    }

    /// Converts a clock-space `suggested` offset into the player's shown-offset sign convention.
    #[inline]
    pub fn suggested_shown_offset(&self, suggested: f64) -> f64 {
        (self.shown_offset - (suggested - self.offset)).round()
    }

    /// Marks everything ending before `t` as played without score or animations.
    pub fn skip_to(&mut self, t: f64) {
        for (n, st) in self.map.notes.iter().zip(self.state.iter_mut()) {
            if n.end_time < t {
                st.judged = Some(Judge::Great);
                st.judged_at = f64::NEG_INFINITY;
                st.finished = true;
            }
        }
        while self.cursor < self.map.notes.len() && self.state[self.cursor].finished {
            self.cursor += 1;
        }
        self.score_basis = None;
        self.next_scare = self.scares.partition_point(|&at| at < t);
    }

    /// Starts practice play 2 s before `t`, skipping earlier notes and setting `hp_exempt`.
    pub fn start_from(&mut self, t: f64, audio: Option<&dyn Audio>, offset: f64) {
        let start = self.speed.map(self.speed.track(t) - 2000.0).max(self.time);
        let target = self.speed.track(start) + offset;
        self.hp_exempt = true;
        self.drop_scheduled();
        if let Some(a) = audio {
            a.seek(target);
        }
        let clock_start = audio_start_raw(target, audio);
        self.clock = GameClock::new(clock_start, audio.is_some());
        self.raw_time = clock_start;
        self.time = if clock_start == target {
            start
        } else {
            self.speed.map(clock_start - offset)
        };
        self.skip_to(t);
    }

    /// Ends practice play at `t`, skipping later notes and setting `hp_exempt`.
    pub fn stop_at(&mut self, t: f64) {
        self.hp_exempt = true;
        for (n, st) in self.map.notes.iter().zip(self.state.iter_mut()) {
            if n.time > t {
                st.judged = Some(Judge::Great);
                st.judged_at = f64::NEG_INFINITY;
                st.finished = true;
            }
        }
        while self.cursor < self.map.notes.len() && self.state[self.cursor].finished {
            self.cursor += 1;
        }
        self.end_time = self.end_time.min(t);
        self.scares.retain(|&at| at <= t);
        self.score_basis = None;
    }

    /// Jumps replay or autoplay to map ms `t`, re-simulating from start if seeking backwards.
    pub fn seek(&mut self, t: f64, audio: Option<&dyn Audio>, offset: f64) {
        if self.replay.is_none() && self.mods.has(Mod::Autoplay) {
            self.seek_autoplay(t, audio, offset);
            return;
        }
        let t = t.clamp(self.start, self.end_time);
        if t < self.time {
            self.rewind();
        }
        self.offset = offset;
        self.set_time(t);
        self.last_frame_time = t;
        let target = self.speed.track(t) + offset;
        self.drop_scheduled();
        if let Some(a) = audio {
            a.seek(target);
        }
        let clock_start = audio_start_raw(target, audio);
        self.clock = GameClock::new(clock_start, audio.is_some());
        self.raw_time = clock_start;
    }

    pub fn seek_autoplay(&mut self, t: f64, audio: Option<&dyn Audio>, offset: f64) {
        let t = t.clamp(self.start, self.end_time);
        if t < self.time {
            self.rewind();
        }
        self.offset = offset;
        self.set_time_autoplay(t);
        let target = self.speed.track(t) + offset;
        self.drop_scheduled();
        if let Some(a) = audio {
            a.seek(target);
        }
        let clock_start = audio_start_raw(target, audio);
        self.clock = GameClock::new(clock_start, audio.is_some());
        self.raw_time = clock_start;
    }

    pub(crate) fn rewind(&mut self) {
        for st in &mut self.state {
            *st = NoteState {
                ticks: vec![false; st.ticks.len()],
                ..Default::default()
            };
        }
        self.cursor = 0;
        self.rescan_expiry();
        self.stats = Stats::default();
        self.score_basis = None;
        self.combo_points = 0.0;
        self.bonus_points = 0.0;
        self.presses = [f64::NEG_INFINITY; 4];
        self.last_judge = None;
        self.recent_errors.clear();
        self.strong = None;
        self.combo_break = None;
        self.hp = if self.mods.has(Mod::ActiveHealth) {
            1.0
        } else {
            0.0
        };
        self.failed = None;
        self.misses.clear();
        self.cracks.clear();
        self.crumbs.clear();
        self.next_scare = 0;
        if let Some(tko) = &mut self.tko {
            tko.reset();
        }
        if let Some((_, next)) = &mut self.replay {
            *next = 0;
        }
        self.time = self.start;
        self.start_branches();
    }

    /// Returns map ms of every miss in the loaded replay, preserving the current playback position.
    pub fn replay_misses(&mut self) -> Vec<f64> {
        if self.replay.is_none() {
            return Vec::new();
        }
        let now = self.time;
        self.rewind();
        self.set_time(self.end_time);
        let misses = (self.map.notes.iter().zip(&self.state))
            .filter(|(_, st)| st.judged == Some(Judge::Miss))
            .map(|(n, _)| n.time)
            .collect();
        self.rewind();
        self.set_time(now);
        misses
    }

    /// `(start_ms, end_ms)` of the play.
    pub fn span(&self) -> (f64, f64) {
        (self.start, self.end_time)
    }

    #[inline]
    pub fn can_skip(&self) -> bool {
        self.first_note - self.time > 3000.0
    }

    #[inline]
    pub fn skip(&mut self, audio: Option<&dyn Audio>, offset: f64) -> bool {
        let skipped = self.can_skip();
        if skipped {
            if let Some(log) = &mut self.timeline {
                log.sample(Instant::now(), self.time);
                log.sampled = None;
            }
            let target = self.speed.track(self.skip_target()) + offset;
            self.drop_scheduled();
            if let Some(a) = audio {
                a.seek(target);
            }
            let clock_start = audio_start_raw(target, audio);
            self.clock = GameClock::new(clock_start, audio.is_some());
            self.raw_time = clock_start;
        }
        skipped
    }

    pub fn skip_target(&self) -> f64 {
        self.first_note - 2000.0
    }

    #[inline]
    pub fn progress(&self) -> f64 {
        ((self.time - self.first_note) / (self.end_time - self.first_note).max(1.0)).clamp(0.0, 1.0)
    }

    /// Ms since `.tko` trigger `id` last fired, or `None`.
    pub fn tko_fired_ago(&self, id: u32) -> Option<f64> {
        self.tko.as_ref()?.fired_ago(id, self.time)
    }

    pub fn expire(&mut self, t: f64) {
        // Track only open notes in expire_open so a long roll holding cursor doesn't rescan under it.
        let mut open = std::mem::take(&mut self.expire_open);
        open.retain(|&i| {
            self.expire_note(i, t);
            !self.expired(i, t)
        });
        let mut i = self.expire_scan.max(self.cursor);
        while i < self.map.notes.len() && self.map.notes[i].time <= t {
            self.expire_note(i, t);
            if !self.expired(i, t) {
                open.push(i);
            }
            i += 1;
        }
        self.expire_scan = i;
        self.expire_open = open;
        if self
            .strong
            .as_ref()
            .is_some_and(|s| t - s.at > STRONG_WINDOW)
        {
            self.strong = None;
        }
        while self.cursor < self.map.notes.len() && self.expired(self.cursor, t) {
            self.cursor += 1;
        }
    }

    pub(crate) fn rescan_expiry(&mut self) {
        self.expire_scan = self.cursor;
        self.expire_open.clear();
    }

    fn expired(&self, i: usize, t: f64) -> bool {
        let (n, st) = (&self.map.notes[i], &self.state[i]);
        match n.kind {
            Kind::Don | Kind::Kat => {
                st.judged.is_some()
                    || st.finished
                    || ((n.unhittable || n.extra()) && t - n.time > self.windows.ok)
            }
            Kind::Roll | Kind::Swell => st.finished,
        }
    }

    fn expire_note(&mut self, i: usize, t: f64) {
        let n = &self.map.notes[i];
        if self.tower_takes(i) {
            let at = n.time;
            self.apply(i, Judge::Great, at, None);
            return;
        }
        let st = &mut self.state[i];
        match n.kind {
            Kind::Don | Kind::Kat if n.extra() => {
                if t - n.time > self.windows.ok {
                    st.finished = true;
                }
            }
            Kind::Don | Kind::Kat => {
                if st.judged.is_none() && !n.unhittable && t - n.time > self.windows.ok {
                    self.apply(i, Judge::Miss, t, None);
                }
            }
            Kind::Roll => {
                if t > n.end_time + n.tick_spacing / 2.0 {
                    st.finished = true;
                }
            }
            Kind::Swell => {
                if !st.finished && t > n.end_time {
                    st.finished = true;
                    let (fuse, end) = (n.special == Special::Fuse && !n.unhittable, n.end_time);
                    if fuse {
                        st.judged = Some(Judge::Miss);
                        st.judged_at = end;
                        self.explode(end);
                    } else if self.scoring.lazer() && self.failed.is_none() {
                        if self.mods.has(Mod::ActiveHealth) {
                            self.change_active_health(
                                -LAZER_SWELL_MISS_HP * self.active_drain(),
                                end,
                            );
                        } else {
                            self.hp = (self.hp - LAZER_SWELL_MISS_HP * self.hp_miss).max(0.0);
                        }
                    }
                }
            }
        }
    }

    pub(crate) fn apply(&mut self, i: usize, judge: Judge, t: f64, error: Option<f64>) {
        let judge = if judge == Judge::Ok && self.mods.has(Mod::GreatOrNothing) {
            Judge::Miss
        } else {
            judge
        };
        self.extra_taps = 0;
        let st = &mut self.state[i];
        st.judged = Some(judge);
        st.judged_at = t;
        if self.failed.is_some() {
            return;
        }
        // Stamp passive misses at window close so branch evaluation stays frame-rate independent.
        let counted_at = match error {
            None if judge == Judge::Miss => t.min(self.map.notes[i].time + self.windows.ok),
            _ => t,
        };
        self.count_for_branches(counted_at, i, Some(judge));
        let combo_mult = 1.0 + self.stats.combo.min(100) as f64 / 100.0;
        let combo_before = self.stats.combo;
        match judge {
            Judge::Great => self.add_score(300.0 * combo_mult),
            Judge::Ok => self.add_score(150.0 * combo_mult),
            Judge::Miss => {}
        }
        if self.failed.is_none() {
            if self.mods.has(Mod::ActiveHealth) {
                let great = self.active_hp_great
                    * self
                        .event_health
                        .map_or(1.0, |event| event.rules.regen_scale);
                let delta = match judge {
                    Judge::Great => great,
                    Judge::Ok => great * 0.4,
                    Judge::Miss => -self.active_drain(),
                };
                if let Some(event) = &mut self.event_health
                    && delta < 0.0
                    && t >= event.grace_until
                {
                    event.miss_damage -= delta;
                }
                self.change_active_health(delta, t);
            } else {
                self.hp = (self.hp
                    + if judge == Judge::Miss {
                        -self.hp_miss
                    } else {
                        self.hp_hit * if judge == Judge::Great { 3.0 } else { 1.1 }
                    })
                .clamp(0.0, 1.0);
            }
        }
        if (judge == Judge::Miss && self.mods.has(Mod::SuddenDeath))
            || (judge != Judge::Great && self.mods.has(Mod::Perfect))
        {
            self.fail(t);
        }
        if judge != Judge::Miss && self.map.notes[i].big {
            self.quake_at = t;
        }
        if self.mods.has(Mod::Crumble) {
            self.crumble(i, judge, t);
        }
        let s = &mut self.stats;
        match judge {
            Judge::Great => {
                s.great += 1;
                s.combo += 1;
            }
            Judge::Ok => {
                s.ok += 1;
                s.combo += 1;
            }
            Judge::Miss => {
                s.miss += 1;
                self.misses.push_back(t);
                if self.misses.len() > 32 {
                    self.misses.pop_front();
                }
                if self.mods.has(Mod::Cracked) {
                    self.cracks.push((t, s.great + s.ok));
                    if self.cracks.len() > 8 {
                        self.cracks.remove(0);
                    }
                }
                if s.combo >= 20 {
                    self.combo_break = Some(t);
                }
                s.combo = 0;
            }
        }
        if s.combo > 0
            && let Some(event) = &mut self.event_health
            && s.combo.is_multiple_of(event.rules.combo_step)
        {
            event.streak_hits += 1;
        }
        s.max_combo = s.max_combo.max(s.combo);
        if let Some(e) = error.filter(|_| judge != Judge::Miss) {
            // Keep errors in real ms so UR and offset advice are rate-independent.
            s.errors.push(e / self.speed.rate_at(t));
            s.error_offsets.push(self.offset);
            self.recent_errors.push_back((e, t, judge));
            if self.recent_errors.len() > 64 {
                self.recent_errors.pop_front();
            }
        }
        self.last_judge = Some((judge, t));
        if let Some(r) = self.tko.as_mut() {
            use crate::tko::runtime::Verdict;
            r.event(
                t,
                i,
                match judge {
                    Judge::Great => Verdict::Great,
                    Judge::Ok => Verdict::Ok,
                    Judge::Miss => Verdict::Miss,
                },
                self.stats.combo,
                self.stats.accuracy(),
            );
        }
        match self.scoring {
            Scoring::Standard => self.rescore(judge, combo_before),
            Scoring::Lazer | Scoring::LazerV6 => self.rescore_lazer(judge),
            Scoring::Classic => {}
        }
    }

    pub fn input_time(&self, at: Instant, offset: f64) -> f64 {
        self.speed.map(self.clock.at(at) - offset)
    }

    /// Keeps the running audio clock when replacing a calibration chart over the same loop.
    pub fn continue_clock(&mut self, previous: &mut Self) {
        std::mem::swap(&mut self.clock, &mut previous.clock);
        self.raw_time = previous.raw_time;
    }

    pub fn clear_hit_errors(&mut self) {
        self.stats.errors.clear();
        self.stats.error_offsets.clear();
        self.recent_errors.clear();
    }

    pub fn keep_hit_errors(&mut self, previous: &mut Self) {
        std::mem::swap(&mut self.stats.errors, &mut previous.stats.errors);
        std::mem::swap(
            &mut self.stats.error_offsets,
            &mut previous.stats.error_offsets,
        );
        std::mem::swap(&mut self.recent_errors, &mut previous.recent_errors);
    }

    /// Handles drum key press (`0` = LK, `1` = LD, `2` = RD, `3` = RK) at `at`.
    pub fn press(&mut self, key: usize, at: Instant, audio: Option<&dyn Audio>, offset: f64) {
        let t = self.input_time(at, offset);
        self.offset = offset;
        self.press_time(key, t, audio);
    }

    pub fn release(&mut self, key: usize, at: Instant, offset: f64) {
        if self.paused.is_some() || self.failed.is_some() || self.replay.is_some() {
            return;
        }
        let t = self.speed.map(self.clock.at(at) - offset);
        if let Some(log) = &mut self.timeline {
            log.timeline.releases.push((to_micros(t), key as u8));
        }
    }

    pub(crate) fn press_time(&mut self, key: usize, t: f64, audio: Option<&dyn Audio>) {
        if self.failed.is_some() {
            return;
        }
        // Alternate disallows same-hand consecutive hits within 2 s except during rolls/swells.
        let alternate = self.mods.has(Mod::Alternate);
        let left = key < 2;
        let free_run = alternate
            && (self.find_active(t, Kind::Roll).is_some()
                || self.find_active(t, Kind::Swell).is_some());
        if alternate
            && !free_run
            && self
                .last_hand
                .is_some_and(|(hand, at)| hand == left && t - at < 2000.0)
        {
            return;
        }
        if self.record || self.log_inputs {
            self.inputs.push((t, key as u8));
        }
        let hits = self.stats.great + self.stats.ok;
        let sfx = self.press_at(key, t, audio);
        if alternate {
            let hit = self.stats.great + self.stats.ok > hits;
            let finisher = hit && matches!(sfx, Sound::BigDon | Sound::BigKat);
            // Finishers, rolls, and swells reset Alternate's hand lock until the next note hit.
            self.last_hand = if free_run || finisher || (self.last_hand.is_none() && !hit) {
                None
            } else {
                Some((left, t))
            };
        }
    }

    /// Judges a press at map ms `t` and returns its sound.
    pub fn press_at(&mut self, key: usize, t: f64, audio: Option<&dyn Audio>) -> Sound {
        let kat = if self.mods.has(Mod::Relax) {
            self.relax_colour(t, key == 0 || key == 3)
        } else {
            key == 0 || key == 3
        };
        self.presses[key] = t;
        let sfx = self.judge_press(key, kat, t);
        let volume = self.volume_at(t);
        if let Some(log) = &mut self.sfx_log {
            log.push((t, sfx, volume));
        }
        if let Some(a) = audio.filter(|_| !self.mute_hits) {
            a.sfx_at(sfx, volume);
        }
        self.play_combo_break(audio);
        sfx
    }

    pub fn set_window_rule(&mut self, rule: WindowRule) {
        self.windows = Windows::for_map(&self.map.meta, self.mods, self.od_override, rule);
    }

    /// Advances replay simulation silently to map ms `t` (forward only).
    pub fn set_time(&mut self, t: f64) {
        self.time = t;
        self.raw_time = self.speed.track(t) + self.offset;
        if self.failed.is_some() {
            return;
        }
        self.feed_replay(None);
        self.expire(t);
        self.pick_branches(t);
        self.play_combo_break(None);
        self.play_scares(None);
    }

    /// Advances autoplay simulation silently to map ms `t` (forward only).
    pub fn set_time_autoplay(&mut self, t: f64) {
        self.time = t;
        self.raw_time = self.speed.track(t) + self.offset;
        if self.failed.is_some() {
            return;
        }
        self.feed_autoplay(t);
        self.expire(t);
        self.pick_branches(t);
        self.play_combo_break(None);
        self.play_scares(None);
        self.last_frame_time = t;
    }

    fn feed_autoplay(&mut self, upto: f64) {
        let len = self.map.notes.len();
        for i in self.cursor..len {
            let time = self.map.notes[i].time;
            if time > upto {
                break;
            }
            self.pick_branches(time);
            let kind = self.map.notes[i].kind;
            let judged = self.map.notes[i].judged();
            let tiny = self.map.notes[i].tiny;
            let end_time = self.map.notes[i].end_time;
            let spacing = self.map.notes[i].tick_spacing;
            match kind {
                Kind::Don | Kind::Kat if self.state[i].judged.is_none() && judged => {
                    for (j, key) in self.auto_keys()[i].clone().into_iter().enumerate() {
                        self.auto_hit(key, time, None, (i, j));
                    }
                }
                Kind::Roll if !self.state[i].finished && !tiny && !self.roll_over_notes(i) => {
                    let limit = upto.min(end_time);
                    let ticks = self.state[i].ticks.len();
                    for k in 0..ticks {
                        let tick_t = time + k as f64 * spacing;
                        if tick_t > limit {
                            break;
                        }
                        if !self.state[i].ticks[k] {
                            let key = crate::autoplay::roll_key(k, self.autoplay_style.left_handed);
                            self.auto_hit(key, tick_t, None, (i, k));
                        }
                    }
                }
                Kind::Swell if !self.state[i].finished => {
                    let limit = self
                        .map
                        .notes
                        .get(i + 1)
                        .map_or(upto.min(end_time), |next| {
                            upto.min(end_time).min(next.time - 1.0)
                        });
                    let mut press_t = time.max(
                        self.presses
                            .iter()
                            .copied()
                            .fold(f64::NEG_INFINITY, f64::max)
                            + 41.0,
                    );
                    while !self.state[i].finished && press_t <= limit {
                        let next_kat = self.state[i].last_was_kat != Some(true);
                        if self.note_under_swell(press_t, Some(next_kat)).is_none() {
                            self.auto_hit(
                                if next_kat { 0 } else { 1 },
                                press_t,
                                None,
                                (i, usize::MAX),
                            );
                        }
                        press_t += 41.0;
                    }
                }
                _ => {}
            }
        }
    }

    /// Map ms of the last note end.
    pub fn end_time(&self) -> f64 {
        self.end_time
    }

    pub(crate) fn feed_replay(&mut self, audio: Option<&dyn Audio>) {
        let Some((inputs, mut next)) = self.replay.take() else {
            return;
        };
        while let Some(&(t, key)) = inputs.get(next) {
            if t > self.time {
                break;
            }
            self.press_at((key as usize).min(3), t, audio);
            next += 1;
        }
        self.replay = Some((inputs, next));
    }

    pub(crate) fn relax_colour(&mut self, t: f64, pressed: bool) -> bool {
        self.expire(t);
        if let Some(s) = self
            .strong
            .as_ref()
            .filter(|s| (t - s.at).abs() <= STRONG_WINDOW)
        {
            return s.kat;
        }
        if let Some(i) = self.find_active(t, Kind::Swell) {
            if let Some(j) = self.note_under_swell(t, None) {
                return self.map.notes[j].kind == Kind::Kat;
            }
            return self.state[i].last_was_kat != Some(true);
        }
        match self.next_hittable(t) {
            Some(i) => self.map.notes[i].kind == Kind::Kat,
            None => pressed,
        }
    }

    pub(crate) fn judge_press(&mut self, key: usize, kat: bool, t: f64) -> Sound {
        self.stats.record_press(key);
        let normal = if kat { Sound::Kat } else { Sound::Don };
        let big = if kat { Sound::BigKat } else { Sound::BigDon };
        self.expire(t);
        // Evaluate branch points before judging so live and replay paths match.
        self.pick_branches(t);

        if let Some(s) = &self.strong {
            let other_hand = (s.key < 2) != (key < 2);
            // Kadon requires the opposite color on either hand rather than same color on opposite hand.
            let second = if self.map.notes[s.note].special == Special::Kadon {
                s.kat != kat
            } else {
                s.kat == kat && other_hand
            };
            if second && (t - s.at).abs() <= STRONG_WINDOW && self.state[s.note].judged.is_some() {
                self.strong = None;
                self.stats.strong += 1;
                self.add_score(300.0);
                self.add_bonus(LAZER_STRONG);
                self.quake_at = t;
                return big;
            }
        }

        // Active swells consume alternating hits unless an overlapping note takes the hit (counting for both).
        if let Some(i) = self.find_active(t, Kind::Swell) {
            let to_note = self.note_under_swell(t, Some(kat)).is_some();
            let required = self.map.notes[i].required_hits;
            let st = &mut self.state[i];
            if st.last_was_kat != Some(kat) {
                st.last_was_kat = Some(kat);
                st.hits += 1;
                let done = st.hits >= required;
                if done {
                    st.finished = true;
                    st.judged = Some(Judge::Great);
                    st.judged_at = t;
                    self.stats.swells += 1;
                }
                self.add_score(if done { 1100.0 } else { 100.0 });
                if done {
                    self.add_bonus(LAZER_SWELL);
                }
                self.count_for_branches(t, i, None);
            }
            if !to_note {
                return normal;
            }
        }

        if let Some(e) = self.extra_near(t) {
            let at = self.map.notes[e].time;
            let nearer = self
                .next_hittable(t)
                .is_none_or(|i| (t - at).abs() < (t - self.map.notes[i].time).abs());
            if nearer {
                self.hit_extra(e, t);
                return normal;
            }
        }

        if let Some(i) = self.next_hittable(t) {
            let hit = match self.mash {
                Mash::Nearest => self.judge_nearest(i, kat, t),
                legacy => {
                    let n = &self.map.notes[i];
                    let wrong = !n.takes(kat);
                    let judge = if wrong {
                        Judge::Miss
                    } else {
                        self.timing(t - n.time)
                    };
                    (judge != Judge::Miss || legacy == Mash::Strict).then_some((i, judge))
                }
            };
            if let Some((i, judge)) = hit {
                let n = &self.map.notes[i];
                let is_big = n.big;
                self.apply(i, judge, t, Some(t - n.time));
                if judge != Judge::Miss && is_big {
                    self.strong = Some(StrongPending {
                        note: i,
                        kat,
                        key,
                        at: t,
                    });
                    return big;
                }
                return normal;
            }
        }

        if let Some(i) = self.find_active(t, Kind::Roll) {
            let n = &self.map.notes[i];
            let k = ((t - n.time) / n.tick_spacing).round().max(0.0) as usize;
            if let Some(tick) = self.state[i].ticks.get_mut(k)
                && !*tick
            {
                *tick = true;
                self.stats.roll_ticks += 1;
                let points = if n.big { 200.0 } else { 100.0 };
                let bonus = if n.big {
                    LAZER_BIG_ROLL_TICK
                } else {
                    LAZER_ROLL_TICK
                };
                self.add_score(points);
                self.add_bonus(bonus);
            }
            // Branch roll conditions count every hit, not just ticks.
            self.count_for_branches(t, i, None);
        }
        normal
    }

    pub(crate) fn timing(&self, err: f64) -> Judge {
        if err.abs() <= self.windows.great {
            Judge::Great
        } else if err.abs() <= self.windows.ok {
            Judge::Ok
        } else {
            Judge::Miss
        }
    }

    // Assign presses to the nearest note so one slip in a stream costs at most one note.
    pub(crate) fn judge_nearest(&mut self, i: usize, kat: bool, t: f64) -> Option<(usize, Judge)> {
        let notes = &self.map.notes;
        let colour = |k: usize| notes[k].takes(kat);
        let err = |k: usize| t - notes[k].time;
        let ok = self.windows.ok;
        if colour(i) && err(i).abs() <= ok {
            return Some((i, self.timing(err(i))));
        }
        let skipped_to = self
            .next_unjudged(i, t)
            .filter(|&j| colour(j) && err(j).abs() <= ok && err(j).abs() < err(i).abs());
        let extra = self
            .prev_judged(i, t)
            .is_some_and(|p| err(p).abs() < err(i).abs());
        let aimed = colour(i) || err(i).abs() <= ok;
        if let Some(j) = skipped_to {
            let judge = self.timing(err(j));
            self.apply(i, Judge::Miss, t, None);
            return Some((j, judge));
        }
        if extra && self.extra_taps == 0 {
            self.extra_taps += 1;
            return None;
        }
        aimed.then_some((i, Judge::Miss))
    }

    pub(crate) fn extra_near(&self, t: f64) -> Option<usize> {
        let ok = self.windows.ok;
        let mut best: Option<usize> = None;
        for i in self.cursor..self.map.notes.len() {
            let n = &self.map.notes[i];
            if n.time - t > ok {
                break;
            }
            let st = &self.state[i];
            if n.extra()
                && !n.unhittable
                && !st.finished
                && st.judged.is_none()
                && (t - n.time).abs() <= ok
                && best.is_none_or(|b| (t - n.time).abs() < (t - self.map.notes[b].time).abs())
            {
                best = Some(i);
            }
        }
        best
    }

    pub(crate) fn hit_extra(&mut self, i: usize, t: f64) {
        let bomb = self.map.notes[i].special == Special::Bomb;
        let st = &mut self.state[i];
        st.finished = true;
        st.judged = Some(if bomb { Judge::Miss } else { Judge::Great });
        st.judged_at = t;
        if self.failed.is_some() {
            return;
        }
        if bomb {
            self.explode(t);
        } else {
            self.stats.adlib += 1;
            self.add_score(300.0);
            self.add_bonus(LAZER_STRONG);
        }
    }

    pub(crate) fn explode(&mut self, t: f64) {
        if self.failed.is_some() {
            return;
        }
        self.stats.bombs += 1;
        self.stats.combo = 0;
        self.combo_break = Some(t);
        if self.mods.has(Mod::ActiveHealth) {
            self.change_active_health(-self.active_drain(), t);
        } else {
            self.hp = (self.hp - self.hp_miss).clamp(0.0, 1.0);
        }
        if self.mods.has(Mod::SuddenDeath) || self.mods.has(Mod::Perfect) {
            self.fail(t);
        }
    }

    pub(crate) fn next_unjudged(&self, i: usize, t: f64) -> Option<usize> {
        for k in i + 1..self.map.notes.len() {
            let n = &self.map.notes[k];
            if n.time - t > self.windows.miss {
                return None;
            }
            if n.judged() && self.state[k].judged.is_none() {
                return Some(k);
            }
        }
        None
    }

    pub(crate) fn prev_judged(&self, i: usize, t: f64) -> Option<usize> {
        for k in (0..i).rev() {
            let n = &self.map.notes[k];
            if t - n.time > 2.0 * self.windows.miss {
                return None;
            }
            if n.judged() && self.state[k].judged.is_some() {
                return Some(k);
            }
        }
        None
    }

    pub(crate) fn next_hittable(&self, t: f64) -> Option<usize> {
        for i in self.cursor..self.map.notes.len() {
            let n = &self.map.notes[i];
            if n.time - t > self.windows.miss {
                return None;
            }
            // Unhittable notes pass through; extra notes (ADLib/bomb) are handled by extra_near.
            if n.judged() && self.state[i].judged.is_none() {
                return Some(i);
            }
        }
        None
    }

    pub(crate) fn note_under_swell(&self, t: f64, kat: Option<bool>) -> Option<usize> {
        self.next_hittable(t).filter(|&i| {
            let n = &self.map.notes[i];
            kat.is_none_or(|k| n.takes(k)) && self.timing(t - n.time) != Judge::Miss
        })
    }

    pub(crate) fn find_active(&self, t: f64, kind: Kind) -> Option<usize> {
        for i in self.cursor..self.map.notes.len() {
            let n = &self.map.notes[i];
            let slack = if kind == Kind::Roll {
                n.tick_spacing / 2.0
            } else {
                0.0
            };
            if n.time - slack > t {
                return None;
            }
            if n.kind == kind && !self.state[i].finished && t <= n.end_time + slack && self.mine(i)
            {
                return Some(i);
            }
        }
        None
    }

    pub(crate) fn crumble(&mut self, i: usize, judge: Judge, t: f64) {
        if judge == Judge::Miss {
            return;
        }
        let n = &self.map.notes[i];
        let rhythm = (self.flows[i].max(1) as f32).powf(-0.75) * if n.big { 1.25 } else { 1.0 };
        let size = rhythm * crumble_power(self.stats.combo);
        self.crumbs.retain(|c| c.at <= t && t < c.at + c.life);
        if self.crumbs.len() >= 24 {
            self.crumbs.remove(0);
        }
        let len = 20.0 + 110.0 * size;
        let part = len / 900.0;
        let (lo, hi) = CRUMBLE_SPAN;
        let overlap = |a: f32| -> f32 {
            self.crumbs
                .iter()
                .map(|c| ((a + part).min(c.start + c.len / 900.0) - a.max(c.start)).max(0.0))
                .sum()
        };
        let start = (0..5)
            .map(|k| lo + (hi - lo - part).max(0.0) * hash01(n.time + k as f64 * 3.7 + 0.19) as f32)
            .min_by(|&a, &b| overlap(a).total_cmp(&overlap(b)))
            .unwrap_or(lo);
        let side = if hash01(n.time + 0.71) < 0.5 {
            -1.0
        } else {
            1.0
        };
        let shift = side * (4.0 + 30.0 * size) * (0.8 + 0.2 * hash01(n.time + 0.53) as f32);
        self.crumbs.push(Crumb {
            at: t,
            life: 350.0 + 1850.0 * size as f64,
            size,
            start,
            len,
            shift,
        });
    }

    pub(crate) fn crumbs_at(
        &self,
        t: f64,
        len: f32,
    ) -> impl Iterator<Item = (f32, f32, f32, f32)> + '_ {
        let miss = self.misses.iter().rev().copied().find(|&m| m <= t);
        self.crumbs
            .iter()
            .filter(move |c| c.at <= t && t < c.at + c.life)
            .map(move |c| {
                let x = (t - c.at) / c.life;
                let mend = miss
                    .filter(|&m| m > c.at)
                    .map_or(1.0, |m| 1.0 - smooth(m, m + CRUMBLE_MEND_MS, t));
                let m =
                    (smooth(0.0, 70.0 / c.life, x) * (1.0 - smooth(0.35, 1.0, x)) * mend) as f32;
                (c.start * len, c.len, c.shift * m, 0.9 * m)
            })
    }

    /// Returns `(start_px, len_px, shift_px, seam_alpha)` for active Cracked and Crumble segments.
    #[inline]
    pub fn cracks_at(&self, t: f64, len: f32) -> Vec<(f32, f32, f32, f32)> {
        let hit = self.stats.great + self.stats.ok;
        self.cracks
            .iter()
            .filter(|&&(at, _)| at <= t)
            .filter_map(|&(at, hits_then)| {
                let mend = 1.0 - hit.saturating_sub(hits_then) as f32 / 50.0;
                if mend <= 0.0 {
                    return None;
                }
                let snap = ((t - at) / 120.0).min(1.0) as f32;
                let side = if hash01(at + 0.37) < 0.5 { -1.0 } else { 1.0 };
                let shift = side * (18.0 + 22.0 * hash01(at + 0.41) as f32) * mend * snap;
                Some((
                    len * (0.3 + 0.55 * hash01(at + 0.11) as f32),
                    50.0 + 80.0 * hash01(at + 0.23) as f32,
                    shift,
                    0.9,
                ))
            })
            .chain(self.crumbs_at(t, len))
            .collect()
    }
}
