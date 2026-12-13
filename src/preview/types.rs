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

/// What the bare details drew in a frame (their shapes, and the clips among them from shape
/// 0), to go out as drawn when the song changes.
#[derive(Default)]
pub(super) struct Drawn {
    pub(super) shapes: Vec<crate::render::Shape>,
    pub(super) clips: Vec<(std::ops::Range<usize>, [f32; 4])>,
}

pub type Image = crate::render::BgImage;

/// Summary stats of the map currently loaded in `Preview`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LoadedStats {
    pub bpm: f64,
    pub length_ms: f64,
    pub dons: u32,
    pub kats: u32,
    pub rolls: u32,
    pub swells: u32,
}

/// Decoded music for the selected set: all of it, or (until the full decode arrives) the part
/// from the preview point, which belongs at song frame `base`.
pub(super) struct Song {
    pub(super) path: PathBuf,
    pub(super) track: Arc<Track>,
    pub(super) base: i64,
    pub(super) full: bool,
    /// Where the preview starts (track ms).
    pub(super) start: f64,
    /// Speed it was prepared for (the track plays `rate` map ms per ms) and how.
    pub(super) rate: f64,
    pub(super) keep_pitch: bool,
}

impl Song {
    /// End of the decoded audio, in song ms.
    pub(super) fn end_ms(&self, rate: u32) -> f64 {
        (self.base + self.track.frames() as i64) as f64 / rate as f64 * 1000.0
    }
}

/// A decode result: (track, base frame, whether it is the whole song), or None if it failed.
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
        // ADLibs and bombs aren't notes to hit.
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

/// What a TJA course leaves out, as its details list it: most used first, with how many times
/// when it's more than once (`#NOTESPAWN x839, #BGAON`).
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

/// The pp simulator's pick: the accuracy (0 to 1) and the misses of a play.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PpSim {
    pub accuracy: f64,
    pub misses: u32,
}

/// How far a step of the simulator moves its accuracy.
const SIM_ACC_STEP: f64 = 0.005;

impl PpSim {
    /// A step of field `field` (0: accuracy, 1: misses) `dir` (-1 or 1) on.
    pub fn step(&mut self, field: u8, dir: i32) {
        if field == 0 {
            self.accuracy = (self.accuracy + SIM_ACC_STEP * f64::from(dir)).clamp(0.5, 1.0);
        } else {
            self.misses = self.misses.saturating_add_signed(dir).min(9999);
        }
    }

    /// The play it stands for on a map of `notes` notes: its greats, oks and misses, the
    /// accuracy as close as those can come.
    pub fn counts(&self, notes: u32) -> (u32, u32, u32) {
        let miss = self.misses.min(notes);
        let hits = notes - miss;
        // accuracy = (great + ok / 2) / notes, great + ok = hits.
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
    /// Calls off the map and background being read for a selection since moved on from: their
    /// threads stop before the slow part instead of working for nothing (a run of selections a
    /// little apart left every one of them parsing and decoding beside the game).
    pub(super) map_ticket: Ticket,
    pub(super) bg_ticket: Ticket,
    pub(super) seen_rate: (f64, bool),
    pub(super) rate_changed_at: Option<Instant>,
    /// Speed and pitch of the latest load request.
    pub(super) requested_rate: (f64, bool),
    /// The fullscreen preview is paused: the music holds, and the notes with it.
    pub held: bool,
    pub(super) bg_rx: Job<(PathBuf, Option<Image>)>,
    pub(super) audio_rx: Job<Decoded>,
    pub(super) audio_rate_change: bool,
    pub(super) map: Option<(usize, Beatmap, Details, Graph)>,
    pub(super) strain_map: Option<Arc<rosu_pp::Beatmap>>,
    pub(super) curve_rx: Job<Option<StrainCurve>>,
    /// For a TJA course (by library index), what it uses that isn't played as OpenTaiko does
    /// (`left_out_text`): listed with its details.
    pub(super) left_out: Option<(usize, String)>,
    /// Waiting for the music to reach a seek target before rebuilding the autoplay preview.
    pub(super) pending_seek: Option<f64>,
    /// Where the difficulty timeline was drawn (virtual units) and the time range it spans.
    pub(super) graph_rect: Option<[f32; 4]>,
    pub(super) timeline: (f64, f64),
    /// Start point: where the timeline was last scrolled to (song file, map time). Kept while
    /// browsing the difficulties of that song.
    pub(super) marker: Option<(PathBuf, f64)>,
    /// Optional practice end point (song file, map time), strictly after `marker` when both are
    /// set. Cleared on map change or if start moves at/past it.
    pub(super) end_marker: Option<(PathBuf, f64)>,
    /// Where the "Play from" button was drawn.
    pub(super) play_rect: Option<[f32; 4]>,
    /// Where the "End" / clear-end button beside "Play from" was drawn.
    pub(super) end_rect: Option<[f32; 4]>,
    /// Where the autoplay box was drawn (clicking it opens the fullscreen preview).
    pub(super) box_rect: Option<[f32; 4]>,
    /// Split, where the lane's corridor was last drawn (a plain map's), if it was.
    pub(super) corridor: Option<[f32; 4]>,
    /// Screen units to one of those the rects above were drawn in: song select draws the
    /// panel in a space of its own (`render::Canvas::begin_space`). 0 (none yet) is 1.
    pub(super) drawn_scale: f32,
    /// And how far in from the screen's left edge that space started (its units).
    pub(super) drawn_left: f32,
    /// When the shown map's details could first be shown (they fade in), and for which entry.
    pub(super) ready_at: Option<Instant>,
    pub(super) shown_for: Option<usize>,
    /// The entry whose autoplay has been ready: its music played.
    pub(super) ready_for: Option<usize>,
    pub(super) game: Option<Play>,
    /// How far up and down (virtual units) the autoplay box shows: easing from the first band
    /// to the second (the lane, or all a .tko map moves out of it) since the instant.
    pub(super) reach: ([f32; 2], [f32; 2], Option<Instant>),
    pub(super) last_time: f64,
    pub(super) bg_path: Option<PathBuf>,
    /// New background for the renderer: `Some(None)` clears it.
    pub bg_upload: Option<Option<Image>>,
    pub has_background: bool,
    /// The screen shows its own map's background (the editor, a play): the selection's waits
    /// until it's left, so a slow preview load can't swap it for another map's.
    pub own_background: bool,
    pub(super) owned_background: bool,
    /// The music player is open: songs play whole, and don't loop.
    pub player: bool,
    /// The main menu is showing: a song that ends gives way to the next too.
    pub menu: bool,
    /// The next song came on by itself: it plays from its start, not its preview point.
    pub from_top: bool,
    /// The last song decoded whole and its length in map ms, which no speed changes: while its
    /// quick part stands in after a new speed, that's still how long it is.
    pub(super) known_length: Option<(PathBuf, f64)>,
    /// In the player or the main menu, the song has played to its end.
    pub(super) finished: bool,
    pub(super) ended_at: Option<Instant>,
    /// When the song now on was put on (a new one, or a replay): it can't be over just after, so
    /// a stale position from the song before never counts as this one's end.
    pub(super) song_since: Option<Instant>,
    /// Passed on to the autoplay preview (the kiai effects setting, how autoplay hits).
    pub kiai_effects: bool,
    /// Bare, the lane without its drum (`Config::preview_drum` off).
    pub hide_drum: bool,
    /// Hide the practice end-marker button (when picking a multiplayer lobby map).
    pub hide_end: bool,
    pub autoplay: crate::autoplay::Settings,
    /// The selected map's own offset, shown with its details.
    pub map_offset: f64,
    /// The pp a full combo of the selected map gives with the mods picked, at `pp::POTENTIAL`'s
    /// accuracies (SS, 99%, 98%), shown with its details once worked out.
    pub potential: Option<[f64; 3]>,
    /// The mods picked, for the OD shown (EZ, HR and Precise change it).
    pub mods: crate::mods::Mods,
    /// Bottom of the song select panel as last drawn (virtual units).
    pub panel_bottom: f32,
    /// Room kept free at the right of the title line, for a button over the panel's corner
    /// (song select's way to the leaderboard); 0 elsewhere.
    pub title_room: f32,
    /// Drawn bare, in the main menu's look (song select outside the Legacy layout): no panel or
    /// boxes, the details straight over the background, the autoplay a lane of its own running
    /// off the screen's right edge and the timeline's bars on their own. Set by the caller
    /// before `draw_panel`.
    pub bare: bool,
    /// Bare: the details and the lane in sections of their own (`Split`), set before each draw.
    pub split: Option<Split>,
    /// How far left of its place the panel is drawn (song select sliding to its leaderboard):
    /// the bare lane's end, at the screen's right edge, goes along with it, so nothing in the
    /// panel stretches on the way. Set by the caller before `draw_panel`.
    pub slid: f32,
    /// The map shown is marked EPIC on taiko.rs (set by the caller before `draw_panel`): its pill
    /// stands in the status's place, EPIC being a status of its own.
    pub epic: bool,
    /// Where `draw_panel` put the EPIC pill (left, top), for the effects round it.
    pub epic_at: Option<[f32; 2]>,
    /// The picture the bare details' banner shows and when it was first drawn (it fades in).
    pub(super) banner_seen: Option<(PathBuf, Instant)>,
    /// The song the bare details are coming in for, and when it was picked: they come in one
    /// after another (`enter`). None for a song picked in a quick run of them: those swap at once.
    pub(super) entered: Option<(usize, Instant)>,
    /// The bare details as last drawn, and what of them is going out since a change (with
    /// when the change was).
    pub(super) drawn: Drawn,
    pub(super) leaving: Option<(Drawn, Instant)>,
    /// The star rating and full-combo pp the bare details show: they follow the map's, counting
    /// from the last song's to the new one's.
    pub(super) stars_shown: Option<f32>,
    pub(super) pp_shown: Option<[f64; 3]>,
    /// The pp simulator in place of the full-combo chips (bare): what's picked, and the pp it
    /// would give, which song select works out.
    pub sim: Option<PpSim>,
    pub sim_pp: Option<f64>,
    /// The autoplay isn't shown (song select's Local and Online tabs): it isn't played on, its
    /// notes and drum aren't worked out every frame for nothing. The music plays on.
    pub autoplay_hidden: bool,
    /// It wasn't played on while hidden: it starts over where the music is when shown again.
    pub(super) autoplay_behind: bool,
    /// How big the autoplay preview is drawn (`PREVIEW_SIZE`; 0 = full), and how much its height
    /// changes per unit of that (for dragging the panel's bottom edge).
    pub size: f32,
    pub size_unit: f32,
    /// The size it was drawn at, and the most that fits the panel's height.
    pub size_shown: f32,
    pub size_cap: f32,
    pub(super) audio: Option<Song>,
    /// Calls off the music being prepared.
    pub(super) music_job: Option<Arc<AtomicBool>>,
    pub(super) audio_active: bool,
}
