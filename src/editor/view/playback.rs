use std::sync::Arc;
use std::time::Instant;

use super::{Drag, METRONOME_BAKE_MS, View};
use crate::audio::{Engine, Sfx, Track};
use crate::beatmap::{self, OSU_TIMING_MS};
use crate::editor::chart::Taiko;
use crate::editor::tempo;
use crate::editor::timing;
use crate::game::{Game, Play};

impl View {
    // ---- time ----

    pub fn set_time(&mut self, t: f64) {
        self.seek_to = None;
        self.view_to = None;
        self.ed.time = t.max(0.0).round();
        if self.playing.is_some() {
            // Playing on from there: the clock at once, the music in `update`.
            self.playing = Some((Instant::now(), self.ed.time));
            self.last_played = self.ed.time;
            self.reseek = true;
        }
        self.follow(false);
    }

    /// Starts the music again where the playhead was moved to while playing: at once, or during
    /// a drag at most every so often, so that it doesn't stutter.
    pub(super) fn follow_seek(&mut self, audio: Option<&Engine>) {
        if !self.reseek || self.playing.is_none() {
            return;
        }
        let dragging = !matches!(self.drag, Drag::None);
        if dragging && self.sought.elapsed().as_millis() < 90 {
            return;
        }
        self.reseek = false;
        self.sought = Instant::now();
        if let (Some(track), Some(a)) = (self.track.clone(), audio) {
            self.play_music(a, track);
        }
    }

    /// The red lines as the metronome follows them.
    pub(super) fn click_sections(&self) -> Vec<tempo::Section> {
        self.ed
            .chart
            .timing
            .iter()
            .filter(|p| p.is_red() && p.beat_length > 0.0 && p.beat_length.is_finite())
            .map(|p| tempo::Section {
                time: p.time,
                beat: p.beat_length,
                per_bar: p.meter.max(1) as u32,
            })
            .collect()
    }

    /// Starts the music at the playhead. With the metronome on, a stretch of it is cut out with
    /// a click on every beat of the red lines mixed in (it is baked again before it runs out, and
    /// when the timing or the playhead changes).
    pub(super) fn play_music(&mut self, a: &Engine, track: Arc<Track>) {
        let speed = self.speed().max(0.01);
        let start_ms = (self.ed.time + OSU_TIMING_MS) / speed;
        self.met_until = None;
        if !self.metronome || track.samples.is_empty() {
            a.play(track, start_ms);
            return;
        }
        let rate = self.audio_rate;
        let frames = track.frames();
        let f0 = ((start_ms / 1000.0 * rate).round().max(0.0) as usize).min(frames);
        let f1 = (f0 + (METRONOME_BAKE_MS / 1000.0 * rate) as usize).min(frames);
        let mut samples = track.samples[2 * f0..2 * f1].to_vec();
        tempo::mix_section_clicks(
            &mut samples,
            rate,
            f0 as i64,
            &self.click_sections(),
            OSU_TIMING_MS,
            speed,
            tempo::MUSIC_UNDER_CLICKS,
        );
        if f1 < frames {
            self.met_until = Some(f1 as f64 / rate * 1000.0 * speed - OSU_TIMING_MS);
        }
        a.play_part(
            Arc::new(Track {
                samples,
                rate: track.rate,
                stream: None,
            }),
            f0 as i64,
            start_ms,
        );
    }

    pub(super) fn timeline_w(&self) -> f32 {
        self.layout.timeline[2]
    }

    /// Keeps the playhead on screen: while playing it sits a third in, off screen it is brought
    /// back to there.
    pub(super) fn follow(&mut self, force: bool) {
        // Scrubbing picks the time under the pointer: a view that moved under it would pick a
        // further time on the next move, and the next, and run away.
        if !force && matches!(self.drag, Drag::Scrub) {
            return;
        }
        let w = self.timeline_w() as f64 * self.ms_per_px;
        let t = self.ed.time;
        if force || self.playing.is_some() || t < self.view_start || t > self.view_start + w * 0.96
        {
            self.view_start = t - w * 0.3;
        }
    }

    /// A wheel seek to `t`: the playhead (and the view, if `t` is off it) glide there. Playing
    /// or in a drag it jumps, as before: the music and what is being dragged go by the playhead.
    pub(super) fn seek_smoothly(&mut self, t: f64) {
        let t = t.max(0.0).round();
        if self.playing.is_some() || !matches!(self.drag, Drag::None) {
            self.set_time(t);
            return;
        }
        let w = self.timeline_w() as f64 * self.ms_per_px;
        let view = self.view_to.unwrap_or(self.view_start);
        if t < view || t > view + w * 0.96 {
            self.view_to = Some(t - w * 0.3);
        }
        self.seek_to = Some(t);
    }

    /// Lands a glide where it was going, at once.
    pub fn land_seek(&mut self) {
        if let Some(t) = self.seek_to.take() {
            self.ed.time = t;
        }
        if let Some(v) = self.view_to.take() {
            self.view_start = v;
        }
        self.glide_tick = None;
    }

    /// One frame of a wheel seek: most of the way in about a tenth of a second.
    pub(super) fn glide(&mut self, now: Instant) {
        if self.seek_to.is_none() && self.view_to.is_none() {
            self.glide_tick = None;
            return;
        }
        let dt = self.glide_tick.replace(now).map_or(1.0 / 120.0, |p| {
            now.duration_since(p).as_secs_f64().min(0.05)
        });
        let k = 1.0 - (-dt / 0.03).exp();
        if let Some(to) = self.seek_to {
            let t = self.ed.time + (to - self.ed.time) * k;
            if (to - t).abs() < 0.5 {
                self.ed.time = to;
                self.seek_to = None;
            } else {
                self.ed.time = t;
            }
        }
        if let Some(to) = self.view_to {
            let v = self.view_start + (to - self.view_start) * k;
            if (to - v).abs() < 0.5 * self.ms_per_px {
                self.view_start = to;
                self.view_to = None;
            } else {
                self.view_start = v;
            }
        }
    }

    pub(super) fn x_of(&self, t: f64) -> f32 {
        self.layout.timeline[0] + ((t - self.view_start) / self.ms_per_px) as f32
    }

    /// Where a note at `t` is drawn: on its grid line, not the floored millisecond the file keeps.
    pub(super) fn note_x(&self, t: f64) -> f32 {
        self.x_of(timing::shown_time(&self.ed.chart.timing, t))
    }

    pub(super) fn t_at(&self, x: f32) -> f64 {
        self.view_start + (x - self.layout.timeline[0]) as f64 * self.ms_per_px
    }

    pub(super) fn view_end(&self) -> f64 {
        self.view_start + self.timeline_w() as f64 * self.ms_per_px
    }

    pub(super) fn zoom(&mut self, factor: f64, around_x: f32) {
        let t = self.t_at(around_x);
        self.ms_per_px = (self.ms_per_px * factor).clamp(0.25, 80.0);
        self.view_start = t - (around_x - self.layout.timeline[0]) as f64 * self.ms_per_px;
    }

    /// The track's length in map ms, or a little past the last object.
    pub fn end_ms(&self) -> f64 {
        match &self.track {
            Some(t) if t.frames() > 0 => t.frames() as f64 / self.audio_rate * 1000.0 * t.rate,
            _ => {
                let last = self
                    .ed
                    .chart
                    .objects
                    .iter()
                    .map(|o| self.ed.end_of(o))
                    .fold(0.0, f64::max);
                last + 10_000.0
            }
        }
    }

    // ---- loading and playing ----

    pub fn update(&mut self, now: Instant, audio: Option<&Engine>) {
        self.pump_session(now);
        self.glide(now);
        self.edge_scroll(now);
        self.follow_seek(audio);
        self.poll_upload();
        if let Some(Ok(wave)) = self.wave_rx.as_ref().map(|rx| rx.try_recv()) {
            self.wave = Some(Arc::new(wave));
            self.wave_rx = None;
        }
        self.poll_export();
        self.poll_background_pick();
        if let Some(rx) = &self.track_rx
            && let Ok(result) = rx.try_recv()
        {
            self.track_rx = None;
            match result {
                Ok(t) => {
                    let play = std::mem::take(&mut self.play_when_loaded);
                    if !t.samples.is_empty() {
                        let (track, rate) = (t.clone(), self.audio_rate);
                        let (tx, rx) = std::sync::mpsc::channel();
                        std::thread::spawn(move || {
                            let _ = tx.send(crate::editor::wave::Wave::build(
                                &track.samples,
                                rate,
                                track.rate,
                            ));
                        });
                        self.wave_rx = Some(rx);
                    }
                    self.track = Some(t);
                    self.stale = Some(now);
                    if play {
                        self.start(audio);
                    }
                }
                Err(e) => {
                    self.play_when_loaded = false;
                    self.status = tr!("no music: {e}"; e);
                }
            }
        }
        if let Some((started, from)) = self.playing {
            let t = (from + started.elapsed().as_secs_f64() * 1000.0 * self.speed()).round();
            if t >= self.end_ms() {
                self.stop(audio);
            } else {
                if let Some(a) = audio {
                    for (sfx, volume) in self.hits_between(self.last_played, t) {
                        a.sfx_at(sfx, volume);
                    }
                }
                self.last_played = t;
                self.ed.time = t;
                if self.met_until.is_some_and(|until| t > until - 2000.0) {
                    self.reseek = true;
                }
                self.follow(false);
            }
        }
    }

    /// The sounds of the notes the playhead passes going from `from` to `to` (each rings once, as
    /// a hit would), at the volume of the timing line in force there, as the game plays them.
    pub(super) fn hits_between(&self, from: f64, to: f64) -> Vec<(Sfx, f32)> {
        let objects = &self.ed.chart.objects;
        let first = objects.partition_point(|o| o.time <= from);
        objects[first..]
            .iter()
            .take_while(|o| o.time <= to)
            .filter(|o| !o.fake)
            .take(6)
            .map(|o| {
                let sfx = match (o.taiko(), o.big()) {
                    (Taiko::Kat, false) => Sfx::Kat,
                    (Taiko::Kat, true) => Sfx::BigKat,
                    (_, true) => Sfx::BigDon,
                    _ => Sfx::Don,
                };
                // The game reads the volume the same way: 0..100, no lower than osu!'s 5%.
                let volume = timing::active_at(&self.ed.chart.timing, o.time)
                    .map_or(1.0, |p| (p.volume as f32 / 100.0).clamp(0.05, 1.0));
                (sfx, volume)
            })
            .collect()
    }

    /// The music is being (re)loaded, after a change of speed: the track there now plays at the
    /// old speed, so playing it would start in the wrong place and drift off the map.
    pub(super) fn track_loading(&self) -> bool {
        self.want_rate.is_some() || self.track_rx.is_some()
    }

    pub(super) fn start(&mut self, audio: Option<&Engine>) {
        self.reseek = false;
        if self.track_loading() {
            self.play_when_loaded = true;
            self.status = tr!(
                "getting the music ready at {}%: it plays once it's ready",
                self.rate
            );
            return;
        }
        let (Some(track), Some(a)) = (&self.track, audio) else {
            self.status = tr!("the music isn't loaded").into();
            return;
        };
        let track = track.clone();
        self.play_music(a, track);
        self.playing = Some((Instant::now(), self.ed.time));
        self.last_played = self.ed.time;
    }

    pub(super) fn stop(&mut self, audio: Option<&Engine>) {
        self.play_when_loaded = false;
        if self.playing.take().is_some()
            && let Some(a) = audio
        {
            a.stop();
        }
    }

    pub(super) fn toggle_play(&mut self, audio: Option<&Engine>) {
        if self.playing.is_some() || self.play_when_loaded {
            self.stop(audio);
        } else {
            self.start(audio);
        }
    }

    // ---- the preview ----

    pub(super) fn mark_stale(&mut self) {
        self.stale_remote = false;
        self.went_stale();
    }

    /// The chart changed by others in a mapping session: the preview shows it too.
    pub(in crate::editor) fn mark_stale_remote(&mut self) {
        if self.stale.is_none() {
            self.stale_remote = true;
        }
        self.went_stale();
    }

    pub(super) fn went_stale(&mut self) {
        // The clicks are baked into the music from the timing as it was: bake them again.
        if self.metronome && self.playing.is_some() {
            self.reseek = true;
        }
        self.stale.get_or_insert_with(Instant::now);
    }

    /// Rebuilds the preview from the chart as it is now (at most every so often during a drag,
    /// since converting a big map takes a moment).
    pub(super) fn refresh_game(&mut self) {
        let Some(since) = self.stale else {
            return;
        };
        let dragging = !matches!(self.drag, Drag::None);
        if (dragging || self.stale_remote) && since.elapsed().as_millis() < 150 {
            return;
        }
        self.stale = None;
        self.stale_remote = false;
        match self
            .ed
            .chart
            .to_text()
            .and_then(|text| beatmap::from_text(&text))
        {
            Ok(map) => {
                let track = self.track.clone().unwrap_or_else(|| {
                    Arc::new(Track {
                        samples: Vec::new(),
                        rate: 1.0,
                        stream: None,
                    })
                });
                let mut g = Game::new(map, track, None).with_settings(&crate::game::settings());
                g.set_mute_hits(true);
                self.game = Some(Box::new(Play::new(g)));
                self.game_err = None;
                self.shown = f64::NAN;
            }
            Err(e) => {
                self.game = None;
                self.game_err = Some(e);
            }
        }
    }

    pub(super) fn sync_game(&mut self, autoplay: crate::autoplay::Settings) {
        let t = self.ed.time + OSU_TIMING_MS;
        if self.shown == t {
            return;
        }
        let backwards = self.shown.is_nan() || t < self.shown;
        if let Some(g) = &mut self.game {
            if backwards && !self.shown.is_nan() {
                // Notes already played stay played going forwards only: a seek back starts over.
                let map = g.map().clone();
                let track = g.track().clone();
                **g =
                    Play::new(Game::new(map, track, None).with_settings(&crate::game::settings()));
                g.set_mute_hits(true);
            }
            g.skip_to(t - 50.0);
            g.set_time(t);
            g.set_autoplay_style(autoplay);
            g.autoplay(None);
        }
        self.shown = t;
    }
}
