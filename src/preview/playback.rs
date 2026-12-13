use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::audio::{self, Engine, Track};
use crate::beatmap::{self, Beatmap};
use crate::difficulty;
use crate::game::{Game, Play};
use crate::library::Entry;
use crate::services::jobs::Job;
use crate::services::workers::Ticket;

use super::reach::{lane_reach, tko_reach};
use super::types::{
    Details, Image, LoadedStats, PpSim, Preview, Song, left_out_text, strain_curve,
};

/// While scrolling, wait this long after the selection settles before loading, so scrolling
/// stays cheap. A single change after a quiet moment loads at once.
pub(super) const DEBOUNCE: Duration = Duration::from_millis(60);
pub(super) const RATE_DEBOUNCE: Duration = Duration::from_millis(150);
const QUIET: Duration = Duration::from_millis(300);

/// The preview music starts from a quick decode of this much audio at the preview point; the
/// full song replaces it a moment later without a gap.
const SNIPPET_MS: f64 = 15_000.0;

/// How far map time `t` is past the red line the beats count from, and the beat's length. Green
/// lines are control points too, but they don't move the beat.
pub(super) fn beat_at(points: &[crate::beatmap::ControlPoint], t: f64) -> Option<(f64, f64)> {
    let line = points
        .iter()
        .rev()
        .find(|p| p.time <= t)
        .or(points.first())?;
    Some((t - line.beat_origin, line.beat_length))
}

/// How long the player waits at a song's end for the next to load before playing it again.
const NEXT_SONG_WAIT: Duration = Duration::from_millis(1500);

/// Whether a song put on at `since` has played long enough (a few seconds, or half of a short
/// one) for its position to be taken as reaching its end: just after another song was on, the
/// position still reported can be that one's.
pub(super) fn played_long_enough(since: Option<Instant>, now: Instant, end_ms: f64) -> bool {
    let wait = Duration::from_millis((end_ms / 2.0).clamp(0.0, 3000.0) as u64);
    since.is_none_or(|t| now.saturating_duration_since(t) >= wait)
}

/// How long a song is, in map ms: as decoded whole (`whole`), else as last known, else about what
/// its notes span.
pub(super) fn song_length(
    whole: Option<f64>,
    known: Option<&(PathBuf, f64)>,
    path: &Path,
    map_end: f64,
) -> f64 {
    whole
        .or(known.filter(|k| k.0 == path).map(|k| k.1))
        .unwrap_or(map_end)
}

pub fn audio_path(e: &Entry) -> PathBuf {
    e.path
        .parent()
        .unwrap_or(Path::new("."))
        .join(&e.meta.audio_file)
}

pub(crate) fn background_path(e: &Entry) -> Option<PathBuf> {
    e.meta
        .background
        .as_ref()
        .map(|b| e.path.parent().unwrap_or(Path::new(".")).join(b))
}

/// Decodes a background, shrunk to at most 1920x1200 (GPU texture limits, memory); given up
/// (None) as soon as it isn't `wanted` any more: before the file is read, and between decoding
/// it and making the GPU's copy of it.
fn load_image_while(path: &Path, wanted: impl Fn() -> bool) -> Option<Image> {
    if !wanted() {
        return None;
    }
    let img = image::open(path).ok()?;
    if !wanted() {
        return None;
    }
    let img = if img.width() > 1920 || img.height() > 1200 {
        img.resize(1920, 1200, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let rgba = img.to_rgba8();
    Some(Image::from_rgba(rgba.width(), rgba.height(), &rgba))
}

impl Preview {
    /// The entry list changes meaning (song select <-> download previews): forget what was shown.
    pub fn forget(&mut self) {
        self.seen = None;
        self.requested = None;
        self.map = None;
        self.strain_map = None;
        self.curve_rx.cancel();
        self.left_out = None;
        self.shown_for = None;
        self.ready_for = None;
        self.entered = None;
        self.game = None;
        self.map_rx.cancel();
        self.map_ticket.cancel();
        self.pending_seek = None;
        self.marker = None;
        self.end_marker = None;
    }

    /// The entry asked to be shown (tests).
    #[cfg(test)]
    pub fn requested(&self) -> Option<usize> {
        self.requested
    }

    /// The title of the map shown (tests).
    #[cfg(test)]
    pub fn shown_title(&self) -> Option<String> {
        self.map.as_ref().map(|m| m.1.meta.title.clone())
    }

    /// Whether no thread works for it: the map, background and music asked for are in (or
    /// failed).
    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.map_rx.is_idle()
            && self.curve_rx.is_idle()
            && self.bg_rx.is_idle()
            && self.audio_rx.is_idle()
    }

    pub(super) fn display_rate(&self) -> f64 {
        if self.seen_rate.0 != 0.0 {
            self.seen_rate.0
        } else {
            self.requested_rate.0
        }
    }

    /// Whether frames still need to advance before a selection or rate change can start.
    #[cfg(test)]
    pub fn is_due(&self) -> bool {
        self.seen != self.requested
            || (self.seen.is_some() && self.seen_rate != self.requested_rate)
    }

    /// Something else (gameplay, calibration) took over the audio engine.
    pub fn invalidate_audio(&mut self) {
        self.audio_active = false;
    }

    /// Stops preparing the music of a song that isn't wanted any more.
    fn call_off_music(&mut self) {
        if let Some(job) = self.music_job.take() {
            job.store(true, Ordering::Relaxed);
        }
    }

    /// Lets go of the preview's music if it's long, for a play that needs its own copy of the song:
    /// that's gigabytes each. It's prepared again when the preview next comes up. True if it did.
    pub fn release_long_music(&mut self) -> bool {
        const LONG_FRAMES: usize = 48_000 * 60 * 10;
        let long = self
            .audio
            .as_ref()
            .is_some_and(|s| s.track.frames() > LONG_FRAMES);
        if long {
            self.call_off_music();
            self.audio_rx.cancel();
            self.audio = None;
            self.requested = None;
        }
        long
    }

    /// The decoded song, for reuse when that map is played at the same speed.
    pub fn cached_track(&self, e: &Entry, rate: f64, keep_pitch: bool) -> Option<Arc<Track>> {
        let same = |s: &&Song| {
            s.full
                && s.path == audio_path(e)
                && (s.rate - rate).abs() < 1e-6
                && (s.keep_pitch == keep_pitch || (rate - 1.0).abs() < 1e-6)
        };
        self.audio.as_ref().filter(same).map(|s| s.track.clone())
    }

    /// Whether the selection is still settling on library entry `i` (`DEBOUNCE`): the preview
    /// waits to read it, and other work for the map can wait with it.
    pub fn settling_on(&self, i: usize) -> bool {
        self.seen == Some(i) && self.requested != Some(i)
    }

    /// Puts `image` up in place of the background, until `forget_background`.
    pub fn show_image(&mut self, image: Image) {
        self.bg_upload = Some(Some(image));
    }

    /// The next background asked for is read again, whatever was up.
    pub fn forget_background(&mut self) {
        self.bg_path = None;
    }

    /// Makes sure the background shown is `e`'s (e.g. a multiplayer map picked by the host). A TJA
    /// chart without a picture, or whose picture can't be read, gets one drawn (`backdrop`).
    pub fn show_background_for(&mut self, e: &Entry) {
        let file = background_path(e);
        let drawn = crate::tja_maps::is_course(&e.path).then(|| e.meta.clone());
        let path = file
            .clone()
            .or_else(|| drawn.as_ref().map(crate::backdrop::key));
        if path == self.bg_path {
            return;
        }
        self.bg_path = path.clone();
        match path {
            Some(p) => {
                self.bg_ticket.cancel();
                let ticket = Ticket::default();
                self.bg_ticket = ticket.clone();
                self.bg_rx = Job::spawn(move || {
                    let wanted = || ticket.wanted();
                    let img = file
                        .as_deref()
                        .and_then(|f| load_image_while(f, wanted))
                        .or_else(|| {
                            wanted()
                                .then(|| drawn.as_ref().map(crate::backdrop::image))
                                .flatten()
                        });
                    (p, img)
                });
            }
            None => {
                self.bg_upload = Some(None);
                self.has_background = false;
            }
        }
    }

    /// Call every frame. `in_menu`: menus where preview music keeps playing; `in_select`: the
    /// autoplay preview is visible and runs. `rate`: speed the music and the autoplay play at
    /// (and whether it keeps the pitch).
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        now: Instant,
        library: &[Entry],
        selected: Option<usize>,
        engine: Option<&Engine>,
        in_menu: bool,
        in_select: bool,
        offset: f64,
        rate: (f64, bool),
    ) {
        let rate = if (rate.0 - 1.0).abs() < 1e-6 {
            (1.0, false)
        } else {
            rate
        };
        if rate != self.seen_rate {
            self.seen_rate = rate;
            self.rate_changed_at = Some(now);
        }
        // Back from a screen with its own background: the selection's again.
        if self.owned_background
            && !self.own_background
            && let Some(e) = self.requested.and_then(|i| library.get(i))
        {
            self.show_background_for(e);
        }
        self.owned_background = self.own_background;
        if selected != self.seen {
            // The start/end points picked ("Play from") are that map's: another one starts afresh,
            // even on the same song (another difficulty of the set), and so does going back to it.
            self.marker = None;
            self.end_marker = None;
            // The first song shown (song select opening) comes with the screen, not on its own.
            let was = self.seen;
            self.seen = selected;
            let quiet = self.last_change.is_none_or(|t| now - t >= QUIET);
            // A song picked on its own comes in; one in a quick run of them (a key held, Random
            // spammed) swaps in at once, so nothing queues up or flickers.
            self.entered = selected
                .filter(|_| quiet && was.is_some())
                .map(|i| (i, now));
            self.last_change = Some(now);
            self.changed_at = Some(if quiet {
                now.checked_sub(DEBOUNCE).unwrap_or(now)
            } else {
                now
            });
        }
        let selection_changed = self.seen != self.requested;
        let selection_due =
            selection_changed && self.changed_at.is_some_and(|t| now - t >= DEBOUNCE);
        let rate_due = in_menu
            && !selection_changed
            && self.requested.is_some()
            && rate != self.requested_rate
            && self
                .rate_changed_at
                .is_some_and(|t| now - t >= RATE_DEBOUNCE);
        if selection_due || rate_due {
            let previous_rate = self.requested_rate;
            self.requested = self.seen;
            self.requested_rate = rate;
            let (speed, keep_pitch) = rate;
            let speed_changed = (speed - previous_rate.0).abs() > 1e-6;
            if selection_due || speed_changed {
                self.curve_rx.cancel();
            }
            if selection_due {
                self.game = None;
                self.strain_map = None;
            }

            if let Some(i) = self.seen.filter(|&i| i < library.len()) {
                let e = &library[i];
                if rate_due && let Some((_, map, _, _)) = self.map.as_ref().filter(|m| m.0 == i) {
                    if speed_changed && let Some(strain_map) = self.strain_map.clone() {
                        let first = map.notes.first().map_or(0.0, |n| n.time);
                        self.curve_rx = Job::spawn(move || strain_curve(&strain_map, speed, first));
                    }
                } else {
                    let path = e.path.clone();
                    self.map_ticket.cancel();
                    let ticket = Ticket::default();
                    self.map_ticket = ticket.clone();
                    self.map_rx = Job::spawn(move || {
                        let off = || {
                            (
                                i,
                                Err("called off".to_string()),
                                None,
                                None,
                                lane_reach(),
                                Vec::new(),
                            )
                        };
                        if !ticket.wanted() {
                            return off();
                        }
                        let (map, left_out) = if crate::tja_maps::is_course(&path) {
                            match crate::tja_maps::course(&path) {
                                Ok(c) => (Ok(c.map), c.unsupported),
                                Err(e) => (Err(e), Vec::new()),
                            }
                        } else {
                            (beatmap::load(&path), Vec::new())
                        };
                        if !ticket.wanted() {
                            return off();
                        }
                        let first = map
                            .as_ref()
                            .ok()
                            .and_then(|m| m.notes.first())
                            .map_or(0.0, |n| n.time);
                        let strain_map = std::panic::catch_unwind(|| {
                            crate::stars::read(&path).and_then(|bytes| crate::stars::load(&bytes))
                        })
                        .ok()
                        .flatten()
                        .map(Arc::new);
                        let curve = strain_map
                            .as_ref()
                            .and_then(|map| strain_curve(map, speed, first));
                        let reach = map.as_ref().map(tko_reach).unwrap_or_else(|_| lane_reach());
                        (i, map, strain_map, curve, reach, left_out)
                    });
                    if !self.own_background {
                        self.show_background_for(e);
                    }
                }
                let song = audio_path(e);
                let is_clip = song.file_name().is_some_and(|n| {
                    n.to_string_lossy()
                        .starts_with(crate::download::CLIP_PREFIX)
                });
                let loaded = self.audio.as_ref().is_some_and(|s| {
                    s.path == song
                        && (s.rate, s.keep_pitch) == rate
                        && (s.full || is_clip || rate == previous_rate)
                });
                if loaded && rate != previous_rate {
                    self.call_off_music();
                    self.audio_rx.cancel();
                }
                if !loaded && let Some(sr) = engine.map(|a| a.rate) {
                    let (tx, rx) = mpsc::channel();
                    let clip_at = e.meta.preview_time.max(0.0);
                    // A full track can keep playing until its replacement is ready; a quick part
                    // already playing at the target rate goes straight to decoding the full track
                    // so it can swap in seamlessly without re-decoding another snippet.
                    let skip_part = self.audio.as_ref().is_some_and(|s| {
                        s.path == song
                            && ((rate_due && in_menu && self.audio_active && s.full)
                                || (!s.full && (s.rate, s.keep_pitch) == rate))
                    });
                    let part_from = self
                        .resume_position(&song, engine, now, in_menu && rate_due)
                        .or((self.player || self.from_top).then_some(0.0))
                        .unwrap_or(e.meta.preview_time);
                    self.call_off_music();
                    let called_off = Arc::new(AtomicBool::new(false));
                    self.music_job = Some(called_off.clone());
                    let wanted_now = called_off.clone();
                    std::thread::spawn(move || {
                        audio::while_wanted(called_off);
                        if is_clip {
                            // A download preview: ~10 s of music from the preview point, placed there.
                            let clip = audio::decode(&song, sr).ok().map(|t| {
                                let base = (clip_at / 1000.0 * sr as f64 / speed).round() as i64;
                                (
                                    Arc::new(audio::change_rate(t, sr, speed, keep_pitch)),
                                    base,
                                    false,
                                )
                            });
                            let failed = clip.is_none();
                            let _ = tx.send((song.clone(), clip));
                            if !failed {
                                let _ = tx.send((song, None));
                            }
                            return;
                        }
                        if !skip_part && part_from >= 0.0 {
                            // SNIPPET_MS of playback covers that much more map time when sped up.
                            if let Ok((part, base)) =
                                audio::decode_part(&song, sr, Some((part_from, SNIPPET_MS * speed)))
                            {
                                let part = audio::change_rate(part, sr, speed, keep_pitch);
                                let base = (base as f64 / speed).round() as i64;
                                if tx
                                    .send((song.clone(), Some((Arc::new(part), base, false))))
                                    .is_err()
                                {
                                    return; // the selection moved on
                                }
                            }
                        }
                        // The whole song can take gigabytes: one at a time, and not for a song
                        // the selection has moved on from.
                        let Some(_alone) = audio::prepare_alone() else {
                            return;
                        };
                        // A long song plays as it's decoded.
                        let constant = crate::mods::Speed::constant(speed);
                        if let Ok(Some(track)) =
                            crate::stream::open(&song, sr, constant, keep_pitch)
                        {
                            if !wanted_now.load(Ordering::Relaxed) {
                                let _ = tx.send((song, Some((track, 0, true))));
                            }
                            return;
                        }
                        let track = audio::decode_shared(&song, sr)
                            .ok()
                            .map(|t| (audio::with_rate(t, sr, speed, keep_pitch), 0, true));
                        if wanted_now.load(Ordering::Relaxed) {
                            return;
                        }
                        let _ = tx.send((song, track));
                    });
                    self.audio_rx = Job::from_receiver(rx);
                    self.audio_rate_change = rate_due;
                }
            }
        }

        if let Some((i, result, strain_map, curve, reach, left_out)) = self.map_rx.poll()
            && Some(i) == self.requested
            && let Ok(map) = result
        {
            self.left_out = (!left_out.is_empty()).then(|| (i, left_out_text(&left_out)));
            // Held, the notes stay where they stood (the same map read again at a new speed).
            let held = self
                .held_time()
                .filter(|_| self.map.as_ref().is_some_and(|(mi, ..)| *mi == i));
            let details = Details::of(&map);
            let mut graph = difficulty::analyze(&map);
            if let Some(curve) = curve {
                graph.use_curve(curve);
            }
            // The details and the music, but no playfield for a map gone wild.
            self.game =
                (!map.too_wild_to_preview()).then(|| new_preview_game(&map, self.requested_rate.0));
            self.last_time = f64::NEG_INFINITY;
            self.map = Some((i, map, details, graph));
            self.strain_map = strain_map;
            if held.is_some() {
                self.pending_seek = held;
            }
            if reach != self.reach.1 {
                self.reach = (self.shown_reach(), reach, Some(Instant::now()));
            }
        }
        if let Some(Some(curve)) = self.curve_rx.poll()
            && let Some((_, _, _, graph)) = &mut self.map
        {
            graph.use_curve(curve);
        }
        if let Some((path, img)) = self.bg_rx.poll()
            && Some(&path) == self.bg_path.as_ref()
        {
            self.has_background = img.is_some();
            self.bg_upload = Some(img);
        }
        let decoded = if self.curve_rx.is_idle() {
            self.audio_rx.poll_all()
        } else {
            Vec::new()
        };
        let mut resume_at = None;
        for (path, result) in decoded {
            if !matches!(result, Some((_, _, false))) {
                self.audio_rx.cancel(); // the full song (or a failure) is the last message
            }
            let wanted = self.requested.and_then(|i| library.get(i));
            let (Some((track, base, full)), Some(engine), Some(e)) =
                (result, engine, wanted.filter(|e| audio_path(e) == path))
            else {
                continue;
            };
            let (speed, keep_pitch) = self.requested_rate;
            let is_clip = path.file_name().is_some_and(|n| {
                n.to_string_lossy()
                    .starts_with(crate::download::CLIP_PREFIX)
            });
            if self.audio_rate_change
                && self.requested == self.seen
                && self
                    .audio
                    .as_ref()
                    .is_some_and(|s| (s.rate, s.keep_pitch) != self.requested_rate)
                && let Some(at) = self.resume_position(&path, Some(engine), now, in_menu)
            {
                let frame = (at / speed / 1000.0 * f64::from(engine.rate)).round() as i64;
                if !full && !(base..base + track.frames() as i64).contains(&frame) {
                    if is_clip {
                        resume_at = None;
                    } else {
                        continue; // The old track has moved outside this part.
                    }
                } else {
                    resume_at = Some(at);
                }
            }
            // In map ms (the track plays `speed` map ms per ms).
            let len_ms = track.frames() as f64 / engine.rate as f64 * 1000.0 * speed;
            let preview_time = e.meta.preview_time;
            let start = if self.player || self.from_top {
                0.0
            } else {
                (if preview_time >= 0.0 && (!full || preview_time < len_ms) {
                    preview_time
                } else {
                    len_ms * 0.4
                }) / speed
            };
            // The full song takes over from the part that's already playing without a gap.
            let playing_part = self.audio.as_ref().is_some_and(|s| {
                s.path == path && !s.full && (s.rate, s.keep_pitch) == (speed, keep_pitch)
            });
            if full && playing_part && self.audio_active && in_menu {
                engine.swap(track.clone(), base);
            } else {
                self.audio_active = false;
                self.song_since = Some(now);
            }
            if full {
                self.known_length = Some((path.clone(), len_ms));
            }
            self.ended_at = None;
            // The quick part comes first; the whole song is the last of it.
            self.from_top &= !full;
            self.audio = Some(Song {
                path,
                track,
                base,
                full,
                start,
                rate: speed,
                keep_pitch,
            });
        }

        // Music: start at the preview point, loop back to it at the end.
        let (Some(engine), true) = (engine, in_menu) else {
            return;
        };
        if let Some(song) = &self.audio {
            let end_ms = song.end_ms(engine.rate);
            // A seek past the quick part waits, silent, for the full song; it's not the end.
            let replacing_rate = self.audio_rate_change
                && self.requested == self.seen
                && song.full
                && (song.rate, song.keep_pitch) != self.requested_rate;
            let ended = (replacing_rate || self.audio_rx.is_idle())
                && played_long_enough(self.song_since, now, end_ms)
                && engine.position_ms(now).is_some_and(|p| p > end_ms - 30.0);
            // There the next song takes over; if none does, this one goes round again.
            let next_coming = ended && (self.player || self.menu) && {
                let at = *self.ended_at.get_or_insert_with(|| {
                    self.finished = true;
                    now
                });
                now.duration_since(at) < NEXT_SONG_WAIT
            };
            if (!self.audio_active || ended) && !next_coming {
                let from_top = ended && (self.player || self.from_top);
                let at = resume_at.map(|t| t / song.rate).unwrap_or(if from_top {
                    0.0
                } else {
                    song.start
                });
                engine.play_part(song.track.clone(), song.base, at);
                self.song_since = Some(now);
                self.audio_active = true;
                self.ended_at = None;
                self.pending_seek = self.held.then_some(at * song.rate);
                if self
                    .game
                    .as_ref()
                    .is_some_and(|game| game.rate() != song.rate)
                    && let Some((i, map, _, _)) = &self.map
                    && Some(*i) == self.requested
                    && library.get(*i).is_some_and(|e| audio_path(e) == song.path)
                {
                    let mut fresh = new_preview_game(map, song.rate);
                    let map_time = (at - if self.held { 0.0 } else { offset }) * song.rate;
                    fresh.skip_to(map_time - 50.0);
                    fresh.seek(map_time, None, offset);
                    self.last_time = fresh.time();
                    self.game = Some(fresh);
                    self.pending_seek = None;
                }
                if self.held {
                    engine.set_paused(true);
                }
            }
        }

        if !in_select || !self.requested.is_some_and(|i| self.ready(library, i)) {
            return;
        }
        let speed = self.audio.as_ref().unwrap().rate;
        if let Some(target) = self.pending_seek {
            // The engine applies seeks on its next callback; rebuild once the music is there so
            // the notes in between aren't lost.
            // Held, the music has no position to arrive at.
            let arrived = self.held
                || engine
                    .position_ms(now)
                    .is_some_and(|p| (p * speed - target).abs() < 150.0 * speed);
            if arrived {
                if let Some((_, map, _, _)) = &self.map
                    && !map.too_wild_to_preview()
                {
                    let mut fresh = new_preview_game(map, speed);
                    fresh.skip_to(target - 50.0);
                    // Held, there's no music to go by: it's put there by hand.
                    if self.held {
                        fresh.seek(target, None, offset);
                    } else {
                        fresh.update(now, Some(engine), offset);
                    }
                    self.last_time = fresh.time();
                    self.game = Some(fresh);
                }
                self.pending_seek = None;
            }
            return;
        }
        if self.held {
            return;
        }
        let Some(game) = &mut self.game else { return };
        let music = engine.position_ms(now).map(|p| (p - offset) * speed);
        if self.autoplay_hidden {
            // Nobody sees the autoplay (song select's Local and Online tabs): it isn't played,
            // only its clock is kept for the beat and kiai the rest of the screen goes by.
            if let Some(t) = music {
                self.last_time = t;
                self.autoplay_behind = true;
            }
            return;
        }
        // Where the music is, in map time, before the game expires anything: notes skipped over
        // are marked played first, so jumping in never shows misses.
        if let Some(t) = music {
            if std::mem::take(&mut self.autoplay_behind) {
                // Shown again: it starts over where the music is, as on a jump.
                if let Some((_, map, _, _)) = &self.map {
                    *game = new_preview_game(map, speed);
                    game.skip_to(t - 50.0);
                }
            } else if t < self.last_time - 1000.0 {
                // The music looped: start the preview over from the preview point.
                if let Some((_, map, _, _)) = &self.map {
                    *game = new_preview_game(map, speed);
                    game.skip_to(t - 50.0);
                }
            } else if t > self.last_time + 2000.0 {
                // Jumped in (first frame, or the song changed): don't replay the skipped part.
                game.skip_to(t - 50.0);
            }
        }
        game.update(now, Some(engine), offset);
        self.last_time = game.time();
        game.set_autoplay_style(self.autoplay);
        game.autoplay(None);
    }

    fn resume_position(
        &self,
        path: &Path,
        engine: Option<&Engine>,
        now: Instant,
        in_menu: bool,
    ) -> Option<f64> {
        let song = self
            .audio
            .as_ref()
            .filter(|s| in_menu && self.audio_active && s.path == path)?;
        self.pending_seek
            .or_else(|| self.held_time())
            .or_else(|| engine?.position_ms(now).map(|p| p * song.rate))
    }

    /// Held (the fullscreen preview paused), the map time it stands at.
    pub(super) fn held_time(&self) -> Option<f64> {
        let shown = self.game.as_ref().map(|g| g.time());
        self.held
            .then(|| self.pending_seek.or(shown))
            .flatten()
            .filter(|t| t.is_finite())
    }

    /// Jumps the preview music (and the autoplay) to map time `t`, and remembers it as the
    /// start point (the blue flag): wherever you last scrolled to is where "Play from" starts.
    pub fn seek(&mut self, t: f64, engine: Option<&Engine>) {
        if let Some(t) = self.seek_music(t, engine) {
            self.marker = self.audio.as_ref().map(|s| (s.path.clone(), t));
            if self.end_marker.as_ref().is_some_and(|(_, end)| *end <= t) {
                self.end_marker = None;
            }
        }
    }

    /// Jumps the preview music (and the autoplay) to map time `t`; returns where it landed.
    pub fn seek_music(&mut self, t: f64, engine: Option<&Engine>) -> Option<f64> {
        let (Some(engine), Some(song)) = (engine, &self.audio) else {
            return None;
        };
        if !self.audio_active {
            return None;
        }
        // Until the full decode replaces the quick part, the song's length isn't known; seeking
        // outside the part is silent for that moment instead of being refused.
        let last = if song.full {
            ((song.end_ms(engine.rate) - 1000.0) * song.rate).max(0.0)
        } else {
            f64::INFINITY
        };
        let t = t.clamp(0.0, last);
        engine.seek(t / song.rate);
        self.pending_seek = Some(t);
        self.ended_at = None;
        Some(t)
    }

    #[cfg(test)]
    pub fn song_ended(&mut self) {
        self.finished = true;
    }

    /// The song played to its end in the player or the main menu (once per end).
    pub fn take_finished(&mut self) -> bool {
        std::mem::take(&mut self.finished)
    }

    /// Where the music is and how long it is, in map ms. While only a part of the song is
    /// decoded its length is the map's.
    pub fn music_times(&self, engine: Option<&Engine>, now: Instant) -> Option<(f64, f64)> {
        let (engine, song) = (engine?, self.audio.as_ref().filter(|_| self.audio_active)?);
        let at = engine.position_ms(now)? * song.rate;
        let map_end = self.map.as_ref().map_or(0.0, |(_, _, d, _)| d.length_ms);
        let whole = song.full.then(|| song.end_ms(engine.rate) * song.rate);
        Some((
            at,
            song_length(whole, self.known_length.as_ref(), &song.path, map_end),
        ))
    }

    /// Fills `out` with the last mono samples played; false if nothing is.
    pub fn sounding(&self, engine: Option<&Engine>, now: Instant, out: &mut [f32]) -> bool {
        let (Some(engine), Some(song)) =
            (engine, self.audio.as_ref().filter(|_| self.audio_active))
        else {
            return false;
        };
        let Some(at) = engine.position_ms(now) else {
            return false;
        };
        let last = (at / 1000.0 * engine.rate as f64) as i64 - song.base;
        let first = last - out.len() as i64;
        for (i, s) in out.iter_mut().enumerate() {
            let frame = first + i as i64;
            *s = usize::try_from(frame)
                .ok()
                .and_then(|f| song.track.samples.get(f * 2..f * 2 + 2))
                .map_or(0.0, |lr| (lr[0] + lr[1]) / 2.0);
        }
        true
    }

    /// How far (ms) the song is into the current beat and how long that beat is, for things
    /// that pulse with the music.
    pub fn beat(&self) -> Option<(f64, f64)> {
        let (_, map, _, _) = self.map.as_ref().filter(|_| self.audio_active)?;
        // Only a beat that is one: NaN timing points (osu!team's FM Synthesis Experiment), or
        // no preview clock yet, made every selector and the menu's notes draw as black boxes.
        beat_at(&map.control_points, self.last_time)
            .filter(|&(into, len)| into.is_finite() && len.is_finite() && len > 0.0)
    }

    /// Whether the music playing is `e`'s (a new song's starts a moment after it's picked).
    #[cfg(target_os = "android")]
    pub fn plays(&self, e: &Entry) -> bool {
        self.audio_active && self.audio.as_ref().is_some_and(|s| s.path == audio_path(e))
    }

    /// The shown map's notes, once it's read.
    pub fn notes(&self) -> Option<u32> {
        self.map
            .as_ref()
            .filter(|(mi, ..)| Some(*mi) == self.seen)
            .map(|(_, _, d, _)| (d.dons + d.kats) as u32)
    }

    /// Opens the pp simulator (at 98%, no misses) or closes it.
    pub fn toggle_sim(&mut self) {
        self.sim = match self.sim {
            Some(_) => None,
            None => Some(PpSim {
                accuracy: 0.98,
                misses: 0,
            }),
        };
    }

    /// The map whose music plays, and where it is (map ms).
    pub fn playing_time(&self) -> Option<(usize, f64)> {
        let (i, ..) = self.map.as_ref().filter(|_| self.audio_active)?;
        self.last_time.is_finite().then_some((*i, self.last_time))
    }

    /// Whether the music is in a kiai now.
    pub fn kiai(&self) -> bool {
        let Some((_, map, _, _)) = self.map.as_ref().filter(|_| self.audio_active) else {
            return false;
        };
        map.control_points
            .iter()
            .rev()
            .find(|p| p.time <= self.last_time)
            .is_some_and(|p| p.kiai)
    }

    pub fn seek_by(&mut self, delta_ms: f64, engine: Option<&Engine>) {
        let now = self
            .pending_seek
            .or_else(|| self.game.as_ref().map(|g| g.time()));
        if let Some(t) = now {
            self.seek(t + delta_ms, engine);
        }
    }

    /// The start point picked for `e`'s song, if any.
    pub fn marker(&self, e: &Entry) -> Option<f64> {
        self.marker
            .as_ref()
            .filter(|(p, _)| *p == audio_path(e))
            .map(|(_, t)| *t)
    }

    /// The practice end point picked for `e`'s song, if any (always strictly after `marker`).
    pub fn end_marker(&self, e: &Entry) -> Option<f64> {
        let end = self
            .end_marker
            .as_ref()
            .filter(|(p, _)| *p == audio_path(e))
            .map(|(_, t)| *t)?;
        if self.marker(e).is_some_and(|start| end <= start) {
            return None;
        }
        Some(end)
    }

    /// Sets the practice end marker for `e` at map time `t` (clamped to the timeline).
    /// Clears it instead if `t` is at or before the start marker (or `<= 0` when no start marker
    /// is set).
    pub fn set_end_marker(&mut self, e: &Entry, t: f64) -> Option<f64> {
        let clamped = if self.timeline.1 > self.timeline.0 {
            t.clamp(self.timeline.0.max(0.0), self.timeline.1)
        } else {
            t.max(0.0)
        };
        let min = self.marker(e).unwrap_or(0.0);
        if !clamped.is_finite() || clamped <= min {
            self.end_marker = None;
            return None;
        }
        self.end_marker = Some((audio_path(e), clamped));
        Some(clamped)
    }

    /// Sets the practice end marker for `e` to the current preview playhead time (if past start).
    pub fn set_end_marker_at_playhead(&mut self, e: &Entry) -> Option<f64> {
        let now = self
            .pending_seek
            .or_else(|| self.game.as_ref().map(|g| g.time()))?;
        self.set_end_marker(e, now)
    }

    /// Clears any active practice end marker.
    pub fn clear_end_marker(&mut self) {
        self.end_marker = None;
    }

    /// Whether entry `i`'s preview can be shown: its map is loaded and its own music is playing
    /// (until then the autoplay would run on the previous song's clock).
    pub(super) fn ready(&self, library: &[Entry], i: usize) -> bool {
        let Some(e) = library.get(i) else {
            return false;
        };
        self.map.as_ref().is_some_and(|(mi, ..)| *mi == i)
            && self.seen == Some(i)
            && self.audio_active
            && self
                .audio
                .as_ref()
                .zip(self.game.as_ref())
                .is_some_and(|(song, game)| song.path == audio_path(e) && song.rate == game.rate())
    }

    /// The autoplay preview of library entry `i`, once it is ready.
    pub fn game_for(&mut self, library: &[Entry], i: usize) -> Option<&mut Play> {
        let ready = self.ready(library, i);
        self.game.as_mut().filter(|_| ready)
    }

    /// Summary stats for the currently loaded map.
    pub(crate) fn loaded_stats(&self) -> Option<LoadedStats> {
        let (_, _, d, _) = self.map.as_ref()?;
        Some(LoadedStats {
            bpm: (d.bpm.0 + d.bpm.1) * 0.5,
            length_ms: d.length_ms,
            dons: d.dons as u32,
            kats: d.kats as u32,
            rolls: d.rolls as u32,
            swells: d.swells as u32,
        })
    }

    pub(crate) fn loaded_stats_for(&self, entry: usize) -> Option<LoadedStats> {
        self.map.as_ref().filter(|(index, ..)| *index == entry)?;
        self.loaded_stats()
    }

    /// Loads `library[i]` synchronously with a start marker at `at` ms so headless tests
    /// without an audio device can draw and click the preview's Play button.
    #[cfg(test)]
    pub fn prime_with_marker(&mut self, library: &[Entry], i: usize, at: f64) {
        self.prime_with_markers(library, i, Some(at), None);
    }

    /// Loads `library[i]` synchronously with optional start and end markers for headless tests.
    #[cfg(test)]
    pub fn prime_with_markers(
        &mut self,
        library: &[Entry],
        i: usize,
        from: Option<f64>,
        to: Option<f64>,
    ) {
        let map = crate::beatmap::load(&library[i].path).expect("load preview map");
        self.seen = Some(i);
        self.requested = Some(i);
        self.ready_for = Some(i);
        self.game = Some(new_preview_game(&map, 1.0));
        self.map = Some((
            i,
            map.clone(),
            Details::of(&map),
            crate::difficulty::analyze(&map),
        ));
        let audio = audio_path(&library[i]);
        self.marker = from.map(|t| (audio.clone(), t));
        self.end_marker = to
            .filter(|&e| from.is_none_or(|s| e > s))
            .map(|t| (audio, t));
    }
}

pub(super) fn new_preview_game(map: &Beatmap, rate: f64) -> Play {
    // No samples: the preview only borrows the music's clock; `rate` maps it to map time.
    let mut g = Game::new(
        map.clone(),
        Arc::new(Track {
            samples: Vec::new(),
            rate,
            stream: None,
        }),
        None,
    )
    .with_settings(&crate::game::settings());
    g.set_mute_hits(true);
    Play::new(g)
}
