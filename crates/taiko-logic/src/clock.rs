use std::time::{Duration, Instant};

const SNAP_THRESHOLD_MS: f64 = 40.0;
const CORRECTION_TIME_CONSTANT_MS: f64 = 150.0;
// Prevents stalling permanently at start/seek if audio output dies.
const AUDIO_WAIT_TIMEOUT_MS: f64 = 500.0;

pub struct GameClock {
    time: f64,
    at: Instant,
    synced: bool,
    wait_for_audio: bool,
    waited_ms: f64,
    // Holds an unconfirmed large offset so one bad driver timestamp doesn't jump the clock.
    jump: Option<f64>,
}

impl GameClock {
    pub fn new(start_ms: f64, wait_for_audio: bool) -> Self {
        GameClock {
            time: start_ms,
            at: Instant::now(),
            synced: false,
            wait_for_audio,
            waited_ms: 0.0,
            jump: None,
        }
    }

    /// Advances to `now` in ms, steering toward `audio_ms` when available.
    pub fn update(&mut self, now: Instant, audio_ms: Option<f64>) -> f64 {
        let dt = now.saturating_duration_since(self.at).as_secs_f64() * 1000.0;
        let predicted = self.time + dt;
        self.at = now;
        self.time = match audio_ms {
            Some(audio) => {
                let err = audio - predicted;
                let confirmed = self
                    .jump
                    .take()
                    .is_some_and(|e| (err - e).abs() <= SNAP_THRESHOLD_MS);
                if !self.synced {
                    self.synced = true;
                    // Never snap backwards by a small jitter on the first audio callback; let
                    // gentle steering absorb it over subsequent frames instead.
                    if audio < self.time && self.time - audio <= SNAP_THRESHOLD_MS {
                        self.time
                    } else {
                        audio
                    }
                } else if err.abs() > SNAP_THRESHOLD_MS && confirmed {
                    audio
                } else if err.abs() > SNAP_THRESHOLD_MS {
                    self.jump = Some(err);
                    predicted
                } else {
                    let k = 1.0 - (-dt / CORRECTION_TIME_CONSTANT_MS).exp();
                    // Never step backwards: a frame that shows notes moving the wrong way is worse
                    // than a few microseconds of extra drift.
                    (predicted + err * k).max(predicted - dt * 0.5)
                }
            }
            None if self.wait_for_audio && !self.synced => {
                self.waited_ms += dt;
                if self.waited_ms >= AUDIO_WAIT_TIMEOUT_MS {
                    self.wait_for_audio = false;
                    self.time + (self.waited_ms - AUDIO_WAIT_TIMEOUT_MS)
                } else {
                    self.time
                }
            }
            None => predicted,
        };
        self.time
    }

    /// Freezes the clock reference at `now` so pause time is excluded.
    pub fn hold(&mut self, now: Instant) {
        self.at = now;
    }

    /// Uncorrected clock reading (ms) at `instant`.
    pub fn at(&self, instant: Instant) -> f64 {
        let delta = if instant >= self.at {
            instant.duration_since(self.at).as_secs_f64()
        } else {
            -self.at.duration_since(instant).as_secs_f64()
        };
        self.time + delta * 1000.0
    }
}

/// Snaps swapchain acquisition timestamps to the inferred display refresh grid rather than
/// trusting window-system `refresh_hz` (which can report another monitor's rate or a placeholder).
pub struct VsyncPacer {
    period: f64,
    told_hz: f64,
    last: Option<(Instant, Instant)>,
    steps: std::collections::VecDeque<f64>,
}

impl Default for VsyncPacer {
    fn default() -> Self {
        VsyncPacer {
            period: 1000.0 / 60.0,
            told_hz: 0.0,
            last: None,
            steps: Default::default(),
        }
    }
}

const PACE_STEPS: usize = 24;
const PACE_STEPS_KEPT: usize = 120;

impl VsyncPacer {
    pub fn frame_time(&mut self, acquired: Instant, refresh_hz: f64) -> Instant {
        if refresh_hz != self.told_hz {
            self.told_hz = refresh_hz;
            self.period = 1000.0 / refresh_hz.clamp(24.0, 1000.0);
            self.last = None;
            self.steps.clear();
        }
        let ms = |a: Instant, b: Instant| {
            if a >= b {
                (a - b).as_secs_f64() * 1000.0
            } else {
                -((b - a).as_secs_f64() * 1000.0)
            }
        };
        let shift = |t: Instant, by: f64| {
            if by >= 0.0 {
                t + Duration::from_secs_f64(by / 1000.0)
            } else {
                t - Duration::from_secs_f64(-by / 1000.0)
            }
        };
        let Some((prev, prev_acquired)) = self.last else {
            self.last = Some((acquired, acquired));
            return acquired;
        };
        let step = ms(acquired, prev_acquired);
        if (0.5..250.0).contains(&step) {
            self.steps.push_back(step);
            if self.steps.len() > PACE_STEPS_KEPT {
                self.steps.pop_front();
            }
        }
        if let Some(seen) = self.seen_refresh() {
            if (seen - self.period).abs() > 0.15 * self.period {
                self.period = seen;
                self.last = Some((acquired, acquired));
                return acquired;
            }
            self.period += (seen - self.period) * 0.05;
        }
        let p = self.period;
        let mut t = shift(prev, p);
        let mut err = ms(acquired, t);
        if err > 0.5 * p {
            let n = (err / p).round();
            if n > 8.0 {
                self.last = Some((acquired, acquired));
                return acquired;
            }
            t = shift(t, n * p);
            err -= n * p;
        }
        if err.abs() < 0.5 * p {
            t = shift(t, 0.05 * err);
        } else if err < -2.0 * p {
            t = acquired;
        }
        self.last = Some((t, acquired));
        t
    }

    // Infer the display refresh interval from step multiples rather than mean/median, which break
    // when frame rate sits below refresh rate.
    fn seen_refresh(&self) -> Option<f64> {
        if self.steps.len() < PACE_STEPS {
            return None;
        }
        let mut sorted: Vec<f64> = self.steps.iter().copied().collect();
        sorted.sort_by(f64::total_cmp);
        let whole = |s: f64, p: f64| {
            let n = (s / p).round();
            (n >= 1.0 && (s - n * p).abs() < 0.3 * p).then_some(n)
        };
        let need = sorted.len() * 3 / 4;
        let base = sorted
            .iter()
            .rev()
            .copied()
            .find(|&p| sorted.iter().filter(|&&s| whole(s, p).is_some()).count() >= need)?;
        let time: f64 = sorted.iter().sum();
        let mut p = base;
        for _ in 0..4 {
            let refreshes: f64 = sorted.iter().map(|&s| (s / p).round()).sum();
            p = time / refreshes.max(1.0);
        }
        Some(p)
    }

    /// Learned display refresh interval (ms), if enough frames have been observed.
    pub fn refresh_ms(&self) -> Option<f64> {
        self.seen_refresh().map(|_| self.period)
    }

    /// Clears frame pacing state while retaining the learned refresh period.
    pub fn reset(&mut self) {
        self.last = None;
    }
}

const FAST_FPS: f64 = 2000.0;
const NOT_FAST_FPS: f64 = 1000.0;
const RATE_WINDOW: Duration = Duration::from_millis(500);
#[derive(Default)]
pub struct FrameRate {
    window: Option<(Instant, u32)>,
    fast: bool,
    trying: Option<bool>,
    // Per screen kind (`[menus, gameplay]`) so a failed trial doesn't rebuild the swapchain on every map entry.
    tried: [bool; 2],
    cap: u32,
}

impl FrameRate {
    pub fn on_surface_change(&mut self) {
        self.window = None;
        self.tried = [false; 2];
    }

    /// Returns `Some(use_queue)` when the swapchain queue setting changes (`cap == 0` means uncapped).
    pub fn frame(
        &mut self,
        now: Instant,
        uncapped: bool,
        in_play: bool,
        cap: u32,
        held: bool,
    ) -> Option<bool> {
        if !uncapped {
            self.window = None;
            if let Some(slot) = self.trying.take() {
                // Left uncapped mode before the trial finished: drop the unproven queue and allow
                // a fresh try next time.
                self.fast = false;
                self.tried[usize::from(slot)] = false;
                return Some(false);
            }
            // In Fifo the swapchain already uses its own queue (`swapchain_frame_latency` ignores
            // `fast_frames`), so keeping a proven `fast` avoids rebuilding the swapchain 500 ms
            // into the next uncapped map.
            return None;
        }
        if held {
            // A temporary cap (pause menu or unfocused window) shouldn't tear down the frame
            // queue or re-arm a swapchain rebuild when gameplay resumes.
            self.window = None;
            return None;
        }
        if cap != self.cap {
            self.cap = cap;
            self.window = None;
            self.tried = [false; 2];
        }
        if cap > 0 && (cap as f64) < FAST_FPS {
            self.window = None;
            self.trying = None;
            return std::mem::take(&mut self.fast).then_some(false);
        }
        let (start, frames) = self.window.get_or_insert((now, 0));
        *frames += 1;
        let span = now.saturating_duration_since(*start);
        if span < RATE_WINDOW {
            return None;
        }
        let fps = *frames as f64 / span.as_secs_f64();
        self.window = None;
        let limit = if self.trying.take().is_some() {
            FAST_FPS
        } else {
            NOT_FAST_FPS
        };
        if self.fast {
            if fps < limit {
                self.fast = false;
                return Some(false);
            }
            return None;
        }
        let slot = usize::from(in_play);
        if fps >= NOT_FAST_FPS && !self.tried[slot] {
            self.tried[slot] = true;
            self.fast = true;
            self.trying = Some(in_play);
            return Some(true);
        }
        None
    }
}

/// Advances a fixed-grid frame deadline by one `period` (1 / cap) after finishing a frame at
/// `now`. If the frame already ran past the next slot (`next < now`), resyncs to `now` instead of
/// skipping ahead by an extra period (which turned a slight overrun into a 2x frame stall).
pub fn next_frame_deadline(last: Instant, now: Instant, period: Duration) -> Instant {
    let next = last + period;
    if next < now { now } else { next }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn paced(acquired: &[f64]) -> Vec<f64> {
        let start = Instant::now();
        let mut p = VsyncPacer::default();
        acquired
            .iter()
            .map(|&a| {
                (p.frame_time(start + Duration::from_secs_f64(a / 1000.0), 60.0) - start)
                    .as_secs_f64()
                    * 1000.0
            })
            .collect()
    }

    #[test]
    fn frames_land_on_the_refresh_grid_however_unevenly_images_come() {
        let r = 1000.0 / 60.0;
        let jitter = [0.0, 2.1, -1.4, 2.9, -2.6, 0.7, -0.3, 1.8, -2.9, 2.2];
        let acquired: Vec<f64> = (0..200)
            .map(|k| k as f64 * r + jitter[k % jitter.len()])
            .collect();
        let t = paced(&acquired);
        for w in t.windows(2).skip(1) {
            assert!((w[1] - w[0] - r).abs() < 0.25, "step {}", w[1] - w[0]);
        }
        assert!((t[199] - acquired[199]).abs() < 3.0);
    }

    #[test]
    fn a_slow_frame_costs_one_refresh_and_the_quick_one_after_it_none() {
        let r = 1000.0 / 60.0;
        let mut acquired: Vec<f64> = (0..40).map(|k| k as f64 * r).collect();
        acquired[10] += 1.5 * r;
        for a in &mut acquired[11..] {
            *a += r;
        }
        acquired[11] = acquired[10] + 1.0;
        let t = paced(&acquired);
        let steps: Vec<f64> = t
            .windows(2)
            .map(|w| ((w[1] - w[0]) / r * 100.0).round() / 100.0)
            .collect();
        assert_eq!(
            steps.iter().filter(|&&s| (s - 2.0).abs() < 0.05).count(),
            1,
            "{steps:?}"
        );
        assert!(
            steps
                .iter()
                .all(|&s| (s - 1.0).abs() < 0.05 || (s - 2.0).abs() < 0.05),
            "{steps:?}"
        );
    }

    fn paced_told(acquired: &[f64], told_hz: f64) -> (Vec<f64>, VsyncPacer) {
        let start = Instant::now();
        let mut p = VsyncPacer::default();
        let t = acquired
            .iter()
            .map(|&a| {
                (p.frame_time(start + Duration::from_secs_f64(a / 1000.0), told_hz) - start)
                    .as_secs_f64()
                    * 1000.0
            })
            .collect();
        (t, p)
    }

    #[test]
    fn a_screen_other_than_the_one_told_still_steps_evenly() {
        for (real, told) in [(180.0, 60.0), (60.0, 180.0), (144.0, 60.0), (240.0, 144.0)] {
            let r = 1000.0 / real;
            let jitter = [0.0, 0.4, -0.3, 0.6, -0.5, 0.2];
            let acquired: Vec<f64> = (0..600)
                .map(|k| k as f64 * r + jitter[k % jitter.len()])
                .collect();
            let (t, p) = paced_told(&acquired, told);
            for (k, w) in t.windows(2).enumerate().skip(40) {
                assert!(
                    (w[1] - w[0] - r).abs() < 0.2,
                    "{real} Hz told {told}: step {k} is {}",
                    w[1] - w[0]
                );
            }
            assert!(
                (t[599] - acquired[599]).abs() < 2.0,
                "{real} Hz told {told}: drifted off"
            );
            assert!(
                (p.refresh_ms().unwrap() - r).abs() < 0.05,
                "{real} Hz told {told}"
            );
        }
    }

    #[test]
    fn a_game_drawing_every_other_refresh_still_steps_evenly() {
        let r = 2.0 * 1000.0 / 240.0;
        let acquired: Vec<f64> = (0..400)
            .map(|k| k as f64 * r + if k % 2 == 0 { 0.3 } else { -0.3 })
            .collect();
        let (t, _) = paced_told(&acquired, 240.0);
        for w in t.windows(2).skip(40) {
            assert!((w[1] - w[0] - r).abs() < 0.2, "step {}", w[1] - w[0]);
        }
    }

    #[test]
    fn the_refresh_it_saw_outlasts_a_spell_out_of_vsync() {
        let r = 1000.0 / 180.0;
        let start = Instant::now();
        let at = |ms: f64| start + Duration::from_secs_f64(ms / 1000.0);
        let mut p = VsyncPacer::default();
        for k in 0..60 {
            p.frame_time(at(k as f64 * r), 60.0);
        }
        p.reset();
        let t0 = 10_000.0;
        let t: Vec<f64> = (0..10)
            .map(|k| (p.frame_time(at(t0 + k as f64 * r), 60.0) - start).as_secs_f64() * 1000.0)
            .collect();
        assert!(t.windows(2).all(|w| (w[1] - w[0] - r).abs() < 0.2), "{t:?}");
    }

    #[test]
    fn a_game_slower_than_the_screen_never_steps_back_or_runs_ahead() {
        for (hz, fps) in [(60.0, 40.0), (60.0, 50.0), (144.0, 100.0), (60.0, 45.0)] {
            let r = 1000.0 / hz;
            let jitter = [0.0, 0.6, -0.4, 0.9, -0.7, 0.3, -0.2];
            let mut acquired = Vec::new();
            let mut last: f64 = -r;
            for k in 0..900 {
                let ready = k as f64 * 1000.0 / fps;
                let shown = ((ready / r).ceil() * r).max(last + r);
                last = shown;
                acquired.push(shown + jitter[k % jitter.len()]);
            }
            let (t, p) = paced_told(&acquired, hz);
            for (k, w) in t.windows(2).enumerate().skip(40) {
                let step = (w[1] - w[0]) / r;
                assert!(
                    step > 0.9 && (step - step.round()).abs() < 0.1,
                    "{fps} fps on {hz} Hz: step {k} is {step:.2} refreshes"
                );
            }
            for (k, (a, b)) in t.iter().zip(&acquired).enumerate().skip(40) {
                assert!(
                    (a - b).abs() < 0.6 * r,
                    "{fps} fps on {hz} Hz: frame {k} {:.1} ms off",
                    a - b
                );
            }
            assert!(
                (p.refresh_ms().unwrap() - r).abs() < 0.05,
                "{fps} fps on {hz} Hz"
            );
        }
    }

    #[test]
    fn it_learns_a_refresh_a_little_off_the_nominal_one() {
        let r = 1000.0 / 59.94;
        let acquired: Vec<f64> = (0..3000).map(|k| k as f64 * r).collect();
        let t = paced(&acquired);
        assert!((t[2999] - t[2998] - r).abs() < 0.01);
        assert!((t[2999] - acquired[2999]).abs() < 1.0);
    }

    #[test]
    fn a_lone_bad_reading_is_ignored_but_a_real_jump_is_taken() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut c = GameClock::new(0.0, true);
        c.at = start;
        assert_eq!(c.update(at(10), Some(10.0)), 10.0);
        assert!((c.update(at(20), Some(60_000.0)) - 20.0).abs() < 1.0);
        assert!((c.update(at(30), Some(30.0)) - 30.0).abs() < 1.0);
        assert!((c.update(at(40), Some(5_040.0)) - 40.0).abs() < 1.0);
        assert_eq!(c.update(at(50), Some(5_050.0)), 5_050.0);
    }

    #[test]
    fn clock_falls_back_to_monotonic_time_when_audio_never_arrives_and_resyncs_later() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut c = GameClock::new(1_000.0, true);
        c.at = start;
        assert_eq!(c.update(at(100), None), 1_000.0);
        assert_eq!(c.update(at(400), None), 1_000.0);
        assert!((c.update(at(550), None) - 1_050.0).abs() < 0.1);
        assert!((c.update(at(650), None) - 1_150.0).abs() < 0.1);
        assert_eq!(c.update(at(700), Some(1_220.0)), 1_220.0);
        assert!((c.update(at(750), Some(1_270.0)) - 1_270.0).abs() < 0.1);
    }

    #[test]
    fn first_audio_sync_does_not_step_backwards_on_small_jitter() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut c = GameClock::new(-1_532.0, true);
        c.at = start;
        assert_eq!(c.update(at(5), None), -1_532.0);
        let mut prev = c.update(at(10), Some(-1_534.0));
        assert!(prev >= -1_532.0, "stepped backwards to {prev}");
        for step in 1..=20 {
            let t = c.update(at(10 + step * 5), Some(-1_534.0 + (step * 5) as f64));
            assert!(t >= prev, "stepped backwards: {prev} -> {t}");
            prev = t;
        }
        assert!((prev - (-1_534.0 + 100.0)).abs() < 1.5, "converged: {prev}");
    }

    fn run(r: &mut FrameRate, t: &mut Instant, fps: f64, secs: f64, uncapped: bool) -> Vec<bool> {
        on_screen(r, t, fps, secs, uncapped, true)
    }

    fn on_screen(
        r: &mut FrameRate,
        t: &mut Instant,
        fps: f64,
        secs: f64,
        uncapped: bool,
        in_play: bool,
    ) -> Vec<bool> {
        let step = Duration::from_secs_f64(1.0 / fps);
        (0..(fps * secs) as u32)
            .filter_map(|_| {
                *t += step;
                r.frame(*t, uncapped, in_play, 0, false)
            })
            .collect()
    }

    #[test]
    fn a_slow_rate_never_tries_the_queue() {
        let (mut r, mut t) = (FrameRate::default(), Instant::now());
        assert!(run(&mut r, &mut t, 500.0, 2.0, true).is_empty());
    }

    #[test]
    fn a_rate_held_back_without_the_queue_keeps_it_once_it_pays() {
        let (mut r, mut t) = (FrameRate::default(), Instant::now());
        assert_eq!(run(&mut r, &mut t, 1900.0, 0.6, true), [true]);
        assert!(run(&mut r, &mut t, 4700.0, 2.0, true).is_empty());
    }

    #[test]
    fn a_failed_try_in_play_does_not_retry_on_next_map_until_surface_changes() {
        let (mut r, mut t) = (FrameRate::default(), Instant::now());
        assert_eq!(
            on_screen(&mut r, &mut t, 1900.0, 1.2, true, true),
            [true, false]
        );
        assert!(on_screen(&mut r, &mut t, 1900.0, 30.0, true, true).is_empty());
        assert_eq!(
            on_screen(&mut r, &mut t, 1900.0, 1.2, true, false),
            [true, false]
        );
        assert!(on_screen(&mut r, &mut t, 1900.0, 5.0, true, false).is_empty());
        assert!(on_screen(&mut r, &mut t, 1900.0, 5.0, true, true).is_empty());
        r.on_surface_change();
        assert_eq!(
            on_screen(&mut r, &mut t, 1900.0, 1.2, true, true),
            [true, false]
        );
    }

    #[test]
    fn a_cap_for_a_while_gives_the_queue_a_new_try() {
        let (mut r, mut t) = (FrameRate::default(), Instant::now());
        assert_eq!(on_screen(&mut r, &mut t, 5400.0, 1.2, true, true), [true]);
        let step = Duration::from_secs_f64(1.0 / 30.0);
        let unfocused: Vec<bool> = (0..60)
            .filter_map(|_| {
                t += step;
                r.frame(t, true, true, 30, false)
            })
            .collect();
        assert_eq!(unfocused, [false]);
        assert_eq!(on_screen(&mut r, &mut t, 4000.0, 1.2, true, true), [true]);
    }

    #[test]
    fn temporary_cap_pause_keeps_queue_without_rebuilding_on_resume() {
        let (mut r, mut t) = (FrameRate::default(), Instant::now());
        assert_eq!(on_screen(&mut r, &mut t, 5400.0, 1.2, true, true), [true]);
        let step = Duration::from_secs_f64(1.0 / 144.0);
        let paused: Vec<bool> = (0..288)
            .filter_map(|_| {
                t += step;
                r.frame(t, true, true, 144, true)
            })
            .collect();
        assert!(paused.is_empty());
        assert!(on_screen(&mut r, &mut t, 4000.0, 2.0, true, true).is_empty());
    }

    #[test]
    fn temporary_cap_after_failed_try_does_not_retry_on_resume() {
        let (mut r, mut t) = (FrameRate::default(), Instant::now());
        assert_eq!(
            on_screen(&mut r, &mut t, 1500.0, 1.2, true, true),
            [true, false]
        );
        let step = Duration::from_secs_f64(1.0 / 144.0);
        let paused: Vec<bool> = (0..288)
            .filter_map(|_| {
                t += step;
                r.frame(t, true, true, 144, true)
            })
            .collect();
        assert!(paused.is_empty());
        assert!(on_screen(&mut r, &mut t, 1500.0, 5.0, true, true).is_empty());
    }

    #[test]
    fn configured_cap_below_fast_fps_never_tries_queue() {
        let (mut r, mut t) = (FrameRate::default(), Instant::now());
        let step = Duration::from_secs_f64(1.0 / 1200.0);
        let changes: Vec<bool> = (0..3600)
            .filter_map(|_| {
                t += step;
                r.frame(t, true, true, 1200, false)
            })
            .collect();
        assert!(changes.is_empty());
    }

    #[test]
    fn a_rate_between_the_two_limits_keeps_the_queue() {
        let (mut r, mut t) = (FrameRate::default(), Instant::now());
        assert_eq!(run(&mut r, &mut t, 8000.0, 2.0, true), [true]);
        assert!(run(&mut r, &mut t, 1500.0, 2.0, true).is_empty());
        assert_eq!(run(&mut r, &mut t, 500.0, 2.0, true), [false]);
    }

    #[test]
    fn vsync_keeps_proven_queue_across_menu_and_next_map() {
        let (mut r, mut t) = (FrameRate::default(), Instant::now());
        assert_eq!(on_screen(&mut r, &mut t, 8000.0, 2.0, true, true), [true]);
        assert!(on_screen(&mut r, &mut t, 165.0, 1.0, false, false).is_empty());
        assert!(on_screen(&mut r, &mut t, 4000.0, 2.0, true, true).is_empty());
    }

    #[test]
    fn vsync_during_unproven_trial_drops_queue_and_rearms_try() {
        let (mut r, mut t) = (FrameRate::default(), Instant::now());
        assert_eq!(on_screen(&mut r, &mut t, 1900.0, 0.6, true, true), [true]);
        assert_eq!(on_screen(&mut r, &mut t, 165.0, 0.2, false, false), [false]);
        assert_eq!(on_screen(&mut r, &mut t, 4000.0, 1.2, true, true), [true]);
    }

    #[test]
    fn frame_cap_keeps_grid_when_on_time() {
        let last = Instant::now();
        let period = Duration::from_secs_f64(1.0 / 340.0);
        let now = last + period / 2;
        assert_eq!(next_frame_deadline(last, now, period), last + period);
    }

    #[test]
    fn frame_cap_resyncs_without_extra_stall_when_late() {
        let last = Instant::now();
        let period = Duration::from_secs_f64(1.0 / 340.0);
        let now = last + period + Duration::from_micros(100);
        assert_eq!(next_frame_deadline(last, now, period), now);
    }
}
