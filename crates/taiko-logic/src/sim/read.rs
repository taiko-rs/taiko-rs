use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Instant;

use super::{
    Crumb, DefenseRun, Game, Judge, NoteState, PlayPhase, Song, Sound, Stats, Tower, Windows,
};
use crate::beatmap::Beatmap;
use crate::difficulty::Graph;
use crate::mods::{HalfRule, ModPipeline, Mods};
use crate::multiverse::{self, Universe};
use crate::shapeshift;
use crate::tact;
use crate::tko::runtime::Runtime;

impl Game {
    #[inline]
    pub fn map(&self) -> &Beatmap {
        &self.map
    }

    #[inline]
    pub fn stats(&self) -> &Stats {
        &self.stats
    }

    /// Map time in ms with offset applied.
    #[inline]
    pub fn time(&self) -> f64 {
        self.time
    }

    /// Track time in ms before offset.
    #[inline]
    pub fn raw_time(&self) -> f64 {
        self.raw_time
    }

    #[inline]
    pub fn mods(&self) -> Mods {
        self.mods
    }

    #[inline]
    pub fn pipeline(&self) -> ModPipeline {
        self.pipeline
    }

    #[inline]
    pub fn windows(&self) -> Windows {
        self.windows
    }

    #[inline]
    pub fn rate(&self) -> f64 {
        self.rate
    }

    #[inline]
    pub fn offset(&self) -> f64 {
        self.offset
    }

    #[inline]
    pub fn state(&self) -> &[NoteState] {
        &self.state
    }

    #[inline]
    pub fn tko(&self) -> Option<&Runtime> {
        self.tko.as_ref()
    }

    #[inline]
    pub fn tko_mut(&mut self) -> Option<&mut Runtime> {
        self.tko.as_mut()
    }

    #[inline]
    pub fn defense(&self) -> Option<&DefenseRun> {
        self.defense.as_ref()
    }

    #[inline]
    pub fn recent_errors(&self) -> &VecDeque<(f64, f64, Judge)> {
        &self.recent_errors
    }

    #[inline]
    pub fn flows(&self) -> &[u8] {
        &self.flows
    }

    #[inline]
    pub fn kiai_starts(&self) -> &[(f64, f64)] {
        &self.kiai_starts
    }

    #[inline]
    pub fn phase(&self) -> PlayPhase {
        self.phase
    }

    #[inline]
    pub fn paused(&self) -> Option<usize> {
        match self.phase {
            PlayPhase::Paused { item, .. } => Some(item),
            _ => None,
        }
    }

    #[inline]
    pub fn paused_at(&self) -> Option<Instant> {
        match self.phase {
            PlayPhase::Paused { at, .. } => Some(at),
            _ => None,
        }
    }

    #[inline]
    pub fn resuming(&self) -> Option<(Instant, Instant)> {
        match self.phase {
            PlayPhase::Paused { resuming, .. } => resuming,
            _ => None,
        }
    }

    #[inline]
    pub fn last_judge(&self) -> Option<(Judge, f64)> {
        self.last_judge
    }

    #[inline]
    pub fn presses(&self) -> [f64; 4] {
        self.presses
    }

    #[inline]
    pub fn shapeshift(&self) -> shapeshift::Config {
        self.shapeshift
    }

    #[inline]
    pub fn live_pp_value(&self) -> Option<f64> {
        self.live_pp_value
    }

    #[inline]
    pub fn hp(&self) -> f64 {
        self.hp
    }

    #[inline]
    pub fn universes(&self) -> Option<[Universe; multiverse::COUNT]> {
        self.universes
    }

    #[inline]
    pub fn universe_count(&self) -> Option<usize> {
        self.universe_count
    }

    #[inline]
    pub fn first_note(&self) -> f64 {
        self.first_note
    }

    #[inline]
    pub fn crumbs(&self) -> &[Crumb] {
        &self.crumbs
    }

    #[inline]
    pub fn main_beat(&self) -> f64 {
        self.main_beat
    }

    #[inline]
    pub fn quake_at(&self) -> f64 {
        self.quake_at
    }

    #[inline]
    pub fn misses(&self) -> &VecDeque<f64> {
        &self.misses
    }

    #[inline]
    pub fn od_override(&self) -> f64 {
        self.od_override
    }

    #[inline]
    pub fn tact(&self) -> tact::Step {
        self.tact
    }

    #[inline]
    pub fn shape_order(&self) -> &[u8] {
        &self.shape_order
    }

    #[inline]
    pub fn scares(&self) -> &[f64] {
        &self.scares
    }

    #[inline]
    pub fn mute_hits(&self) -> bool {
        self.mute_hits
    }

    /// `(map_ms, instant)` when play failed, or `None`.
    #[inline]
    pub fn failed_at(&self) -> Option<(f64, Instant)> {
        match self.phase {
            PlayPhase::Failed { map_ms, at } => Some((map_ms, at)),
            _ => None,
        }
    }

    #[inline]
    pub fn accepts_live_hitsound(&self) -> bool {
        self.paused.is_none()
            && self.failed.is_none()
            && !self.pipeline.relax()
            && !self.pipeline.alternate()
            && !self.mute_hits
    }

    /// `(inputs, next_index)` replay state, or `None` during live play.
    #[inline]
    pub fn replay(&self) -> &Option<(Vec<(f64, u8)>, usize)> {
        &self.replay
    }

    #[inline]
    pub fn replay_of(&self) -> &Option<String> {
        &self.replay_of
    }

    #[inline]
    pub fn replay_timeline(&self) -> &Option<(Graph, Vec<f64>)> {
        &self.replay_timeline
    }

    /// Recorded `(map_ms, key)` presses.
    #[inline]
    pub fn inputs(&self) -> &[(f64, u8)] {
        &self.inputs
    }

    #[inline]
    pub fn scroll_speed(&self) -> f64 {
        self.scroll_speed
    }

    #[inline]
    pub fn seed(&self) -> u64 {
        self.seed
    }

    #[inline]
    pub fn record(&self) -> bool {
        self.record
    }

    #[inline]
    pub fn track(&self) -> &Arc<dyn Song> {
        &self.track
    }

    #[inline]
    pub fn sfx_log(&self) -> &Option<Vec<(f64, Sound, f32)>> {
        &self.sfx_log
    }

    /// Active play time in ms excluding pauses.
    #[inline]
    pub fn played_ms(&self) -> f64 {
        self.played_ms
    }

    #[inline]
    pub fn held(&self) -> bool {
        self.held
    }

    #[inline]
    pub fn last_audio_ms(&self) -> Option<f64> {
        self.last_audio_ms
    }

    /// Duration in ms a failed play lingers before ending.
    #[inline]
    pub fn fail_linger(&self) -> f64 {
        self.fail_linger
    }

    #[inline]
    pub fn half(&self) -> HalfRule {
        self.half
    }
}

impl NoteState {
    #[inline]
    pub fn judged(&self) -> Option<Judge> {
        self.judged
    }

    /// Map time of the judgement in ms.
    #[inline]
    pub fn judged_at(&self) -> f64 {
        self.judged_at
    }

    #[inline]
    pub fn hits(&self) -> u32 {
        self.hits
    }

    #[inline]
    pub fn finished(&self) -> bool {
        self.finished
    }

    #[inline]
    pub fn ticks(&self) -> &[bool] {
        &self.ticks
    }
}

impl Tower {
    #[inline]
    pub fn s(&self) -> f32 {
        self.s
    }

    #[inline]
    pub fn side(&self) -> f32 {
        self.side
    }

    #[inline]
    pub fn who(&self) -> usize {
        self.who
    }

    #[inline]
    pub fn kat(&self) -> bool {
        self.kat
    }

    #[inline]
    pub fn from(&self) -> f64 {
        self.from
    }

    #[inline]
    pub fn to(&self) -> f64 {
        self.to
    }

    #[inline]
    pub fn notes(&self) -> &[usize] {
        &self.notes
    }
}

impl Crumb {
    /// Map time of the hit in ms.
    #[inline]
    pub fn at(&self) -> f64 {
        self.at
    }

    /// Normalized scale in `0..=1` (1 for a 1/1 note at 200+ combo).
    #[inline]
    pub fn size(&self) -> f32 {
        self.size
    }

    /// Start offset as a fraction of the lane length.
    #[inline]
    pub fn start(&self) -> f32 {
        self.start
    }

    /// Length in px.
    #[inline]
    pub fn length(&self) -> f32 {
        self.len
    }

    /// Maximum lateral shift in px.
    #[inline]
    pub fn shift(&self) -> f32 {
        self.shift
    }
}
