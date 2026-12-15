use std::sync::Arc;
use std::time::Instant;

use super::{Game, Judge, Mash, PlayPhase, Scoring, Song, Sound, TimelineLog};
use crate::autoplay;
use crate::beatmap;
use crate::difficulty::Graph;
use crate::mods::{ModPipeline, Mods};
use crate::pp;
use crate::scores::Timeline;

impl Game {
    pub fn sample(track: Arc<dyn Song>) -> Game {
        let map = beatmap::calibration_map(500.0, 0, 64);
        let mut g = Game::with_mods(map, track, None, Mods::parse("HD"));
        g.stats.score = 1_234_560;
        (g.stats.great, g.stats.ok, g.stats.miss) = (812, 37, 4);
        g.stats.combo = 321;
        g.stats.errors = (0..20).map(|i| (i % 7) as f64 * 5.0 - 15.0).collect();
        g.live_pp_value = Some(312.0);
        g.hp = 0.8;
        g.recent_errors = g
            .stats
            .errors
            .iter()
            .map(|&e| (e, g.time, Judge::Great))
            .collect();
        g
    }

    pub fn set_mute_hits(&mut self, mute: bool) {
        self.mute_hits = mute;
    }

    pub fn set_autoplay_style(&mut self, style: autoplay::Settings) {
        self.autoplay_style = style;
    }

    /// Sets `(inputs, next_index)` replay playback, or `None` for live player input.
    pub fn set_replay(&mut self, replay: Option<(Vec<(f64, u8)>, usize)>) {
        self.replay = replay;
    }

    pub fn replay_mut(&mut self) -> &mut Option<(Vec<(f64, u8)>, usize)> {
        &mut self.replay
    }

    pub fn set_replay_of(&mut self, player: Option<String>) {
        self.replay_of = player;
    }

    pub fn set_replay_timeline(&mut self, timeline: Option<(Graph, Vec<f64>)>) {
        self.replay_timeline = timeline;
    }

    pub fn set_mash(&mut self, mash: Mash) {
        self.mash = mash;
    }

    pub fn set_scoring(&mut self, scoring: Scoring) {
        self.scoring = scoring;
    }

    pub fn set_mods(&mut self, mods: Mods) {
        self.mods = mods;
        self.pipeline = ModPipeline::build(mods);
    }

    pub fn set_sfx_log(&mut self, log: Option<Vec<(f64, Sound, f32)>>) {
        self.sfx_log = log;
    }

    /// Takes collected SFX log entries and disables further SFX logging.
    pub fn take_sfx_log(&mut self) -> Option<Vec<(f64, Sound, f32)>> {
        self.sfx_log.take()
    }

    pub fn set_shown_offset(&mut self, offset: f64) {
        self.shown_offset = offset;
    }

    pub fn set_latency(&mut self, latency: f64) {
        self.latency = latency;
    }

    pub fn set_scroll_speed(&mut self, speed: f64) {
        self.scroll_speed = speed;
    }

    pub fn set_record(&mut self, record: bool) {
        self.record = record;
        self.timeline = record.then(TimelineLog::new);
    }

    pub fn set_log_inputs(&mut self, log: bool) {
        self.log_inputs = log;
    }

    pub fn set_live_pp(&mut self, live: Option<pp::Live>) {
        self.live_pp = live;
    }

    /// Duration in ms a failed play lingers before ending.
    pub fn set_fail_linger(&mut self, ms: f64) {
        self.fail_linger = ms;
    }

    pub fn set_ur_scaled_hint(&mut self, scaled: bool) {
        self.ur_scaled_hint = scaled;
    }

    pub fn set_pause_cursor(&mut self, item: usize) {
        if let PlayPhase::Paused { item: cur, .. } = &mut self.phase {
            *cur = item;
        } else {
            self.phase = PlayPhase::Paused {
                item,
                at: Instant::now(),
                resuming: None,
            };
        }
    }

    /// Drains and returns recorded `(map_ms, key)` inputs.
    pub fn take_inputs(&mut self) -> Vec<(f64, u8)> {
        std::mem::take(&mut self.inputs)
    }

    /// Takes the recorded timeline, returning `None` if recording is disabled.
    pub fn take_timeline(&mut self) -> Option<Timeline> {
        self.timeline.take().map(|log| log.timeline)
    }

    pub fn note_device(&mut self, device: &str) {
        if let Some(log) = &mut self.timeline
            && !log.timeline.devices.iter().any(|known| known == device)
        {
            log.timeline.devices.push(device.to_string());
        }
    }
}
