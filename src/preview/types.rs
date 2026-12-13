use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use crate::audio::Track;
use crate::beatmap::{Beatmap, Kind};
use crate::difficulty::Graph;
use crate::game::Play;
use crate::services::jobs::Job;
use crate::services::workers::Ticket;

use super::panel::Split;

#[derive(Default)]
pub(super) struct Drawn {
    pub(super) shapes: Vec<crate::render::Shape>,
    pub(super) clips: Vec<(std::ops::Range<usize>, [f32; 4])>,
}

pub type Image = crate::render::BgImage;

#[derive(Clone, Copy, Debug)]
pub(crate) struct LoadedStats {
    pub bpm: f64,
    pub length_ms: f64,
    pub dons: u32,
    pub kats: u32,
    pub rolls: u32,
    pub swells: u32,
}

pub(super) struct Song {
    pub(super) path: PathBuf,
    pub(super) track: Arc<Track>,
    pub(super) base: i64,
    pub(super) full: bool,
    pub(super) start: f64,
    pub(super) rate: f64,
    pub(super) keep_pitch: bool,
}

impl Song {
    pub(super) fn end_ms(&self, rate: u32) -> f64 {
        (self.base + self.track.frames() as i64) as f64 / rate as f64 * 1000.0
    }
}

pub(super) type Decoded = (PathBuf, Option<(Arc<Track>, i64, bool)>);

#[derive(Clone, Copy)]
pub struct Details {
    pub bpm: (f64, f64),
    pub length_ms: f64,
    pub dons: usize,
    pub kats: usize,
    pub rolls: usize,
    pub swells: usize,
}

impl Details {
    pub(super) fn of(map: &Beatmap) -> Details {
        let count = |k: Kind| {
            (map.notes.iter())
                .filter(|n| n.kind == k && !n.extra())
                .count()
        };
        let first = map.notes.first().map(|n| n.time).unwrap_or(0.0);
        let last = map.notes.iter().map(|n| n.end_time).fold(0.0, f64::max);
        let bpms: Vec<f64> = map
            .control_points
            .iter()
            .filter(|p| p.time <= last)
            .map(|p| 60000.0 / p.beat_length)
            .collect();
        let bpm = bpms.iter().fold((f64::INFINITY, 0.0f64), |(lo, hi), &b| {
            (lo.min(b), hi.max(b))
        });
        Details {
            bpm: if bpms.is_empty() { (0.0, 0.0) } else { bpm },
            length_ms: last - first,
            dons: count(Kind::Don),
            kats: count(Kind::Kat),
            rolls: count(Kind::Roll),
            swells: count(Kind::Swell),
        }
    }
}

pub(super) type StrainCurve = (Vec<f64>, f64, f64);

pub(super) fn strain_curve(map: &rosu_pp::Beatmap, speed: f64, first: f64) -> Option<StrainCurve> {
    std::panic::catch_unwind(|| crate::stars::strain_curve_loaded(map, speed, first))
        .ok()
        .flatten()
}

pub(super) type LoadedMap = (
    usize,
    Result<Beatmap, String>,
    Option<Arc<rosu_pp::Beatmap>>,
    Option<StrainCurve>,
    [f32; 2],
    Vec<taiko_logic::tja::Unsupported>,
);

pub(crate) fn left_out_text(left_out: &[taiko_logic::tja::Unsupported]) -> String {
    left_out
        .iter()
        .map(|u| match u.times {
            1 => u.what.clone(),
            n => format!("{} x{n}", u.what),
        })
        .collect::<Vec<_>>()
        .join(", ")
}
pub(super) type StatCell = (&'static str, String, f32);
pub(super) type StatRow<'a> = Vec<&'a StatCell>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PpSim {
    /// Accuracy in `0.0..=1.0`.
    pub accuracy: f64,
    pub misses: u32,
}

const SIM_ACC_STEP: f64 = 0.005;

impl PpSim {
    /// Steps `field` (0 = accuracy, 1 = misses) by `dir` (-1 or 1).
    pub fn step(&mut self, field: u8, dir: i32) {
        if field == 0 {
            self.accuracy = (self.accuracy + SIM_ACC_STEP * f64::from(dir)).clamp(0.5, 1.0);
        } else {
            self.misses = self.misses.saturating_add_signed(dir).min(9999);
        }
    }

    pub fn counts(&self, notes: u32) -> (u32, u32, u32) {
        let miss = self.misses.min(notes);
        let hits = notes - miss;
        let ok = (2.0 * (f64::from(hits) - self.accuracy * f64::from(notes)))
            .round()
            .clamp(0.0, f64::from(hits)) as u32;
        (hits - ok, ok, miss)
    }
}

#[derive(Default)]
pub struct Preview {
    pub(super) seen: Option<usize>,
    pub(super) changed_at: Option<Instant>,
    pub(super) last_change: Option<Instant>,
    pub(super) requested: Option<usize>,
    pub(super) map_rx: Job<LoadedMap>,
    pub(super) map_ticket: Ticket,
    pub(super) bg_ticket: Ticket,
    pub(super) seen_rate: (f64, bool),
    pub(super) rate_changed_at: Option<Instant>,
    pub(super) requested_rate: (f64, bool),
    pub held: bool,
    pub(super) bg_rx: Job<(PathBuf, Option<Image>)>,
    pub(super) audio_rx: Job<Decoded>,
    pub(super) audio_rate_change: bool,
    pub(super) map: Option<(usize, Beatmap, Details, Graph)>,
    pub(super) strain_map: Option<Arc<rosu_pp::Beatmap>>,
    pub(super) curve_rx: Job<Option<StrainCurve>>,
    pub(super) left_out: Option<(usize, String)>,
    pub(super) pending_seek: Option<f64>,
    pub(super) graph_rect: Option<[f32; 4]>,
    pub(super) timeline: (f64, f64),
    pub(super) marker: Option<(PathBuf, f64)>,
    pub(super) end_marker: Option<(PathBuf, f64)>,
    pub(super) play_rect: Option<[f32; 4]>,
    pub(super) end_rect: Option<[f32; 4]>,
    pub(super) box_rect: Option<[f32; 4]>,
    pub(super) corridor: Option<[f32; 4]>,
    pub(super) drawn_scale: f32,
    pub(super) drawn_left: f32,
    pub(super) ready_at: Option<Instant>,
    pub(super) shown_for: Option<usize>,
    pub(super) ready_for: Option<usize>,
    pub(super) game: Option<Play>,
    pub(super) reach: ([f32; 2], [f32; 2], Option<Instant>),
    pub(super) last_time: f64,
    pub(super) bg_path: Option<PathBuf>,
    /// `Some(None)` clears the background.
    pub bg_upload: Option<Option<Image>>,
    pub has_background: bool,
    /// Suppresses selection background updates while a screen shows its own background.
    pub own_background: bool,
    pub(super) owned_background: bool,
    pub player: bool,
    pub menu: bool,
    pub from_top: bool,
    pub(super) known_length: Option<(PathBuf, f64)>,
    pub(super) finished: bool,
    pub(super) ended_at: Option<Instant>,
    pub(super) song_since: Option<Instant>,
    pub kiai_effects: bool,
    pub hide_drum: bool,
    pub hide_end: bool,
    pub autoplay: crate::autoplay::Settings,
    pub map_offset: f64,
    /// Full-combo pp at `pp::POTENTIAL` accuracies (SS, 99%, 98%).
    pub potential: Option<[f64; 3]>,
    pub mods: crate::mods::Mods,
    /// Bottom edge of the last drawn panel in virtual units.
    pub panel_bottom: f32,
    /// Right-side clearance reserved on the title line in virtual units.
    pub title_room: f32,
    pub bare: bool,
    /// Set before each draw in bare split mode.
    pub split: Option<Split>,
    /// Horizontal slide offset in virtual units; set before `draw_panel`.
    pub slid: f32,
    /// Set before `draw_panel`.
    pub epic: bool,
    /// `[left, top]` of the drawn EPIC pill in virtual units.
    pub epic_at: Option<[f32; 2]>,
    pub(super) banner_seen: Option<(PathBuf, Instant)>,
    pub(super) entered: Option<(usize, Instant)>,
    pub(super) drawn: Drawn,
    pub(super) leaving: Option<(Drawn, Instant)>,
    pub(super) stars_shown: Option<f32>,
    pub(super) pp_shown: Option<[f64; 3]>,
    pub sim: Option<PpSim>,
    pub sim_pp: Option<f64>,
    pub autoplay_hidden: bool,
    pub(super) autoplay_behind: bool,
    /// Autoplay preview size (`PREVIEW_SIZE`; 0 = full).
    pub size: f32,
    pub size_unit: f32,
    pub size_shown: f32,
    pub size_cap: f32,
    pub(super) audio: Option<Song>,
    pub(super) music_job: Option<Arc<AtomicBool>>,
    pub(super) audio_active: bool,
}
