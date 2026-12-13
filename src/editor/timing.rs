use super::chart::{DEFAULT_BEAT_LENGTH, TimingPoint};

pub const SNAP_DIVISORS: [u32; 22] = [
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 18, 27, 32, 36, 48, 64,
];

pub const OWN_DIVISORS: [u32; 8] = [1, 2, 3, 4, 6, 8, 12, 16];

pub const ON_GRID_MS: f64 = 1.0;

#[cfg(test)]
pub fn osu_round(v: f64) -> i64 {
    (v + 0.5).floor() as i64
}

/// Floors a beat position to a whole ms, matching osu!stable's int truncation.
pub fn osu_snap_ms(v: f64) -> i64 {
    v.floor() as i64
}

fn last_at_or_before(points: &[TimingPoint], t: f64) -> Option<usize> {
    points.partition_point(|p| p.time <= t).checked_sub(1)
}

fn playable_red(p: &TimingPoint) -> bool {
    p.is_red() && p.beat_length > 0.0 && p.beat_length.is_finite()
}

pub fn active_at(points: &[TimingPoint], t: f64) -> Option<&TimingPoint> {
    last_at_or_before(points, t).map(|i| &points[i])
}

pub fn active_red(points: &[TimingPoint], t: f64) -> Option<&TimingPoint> {
    if let Some(mut i) = last_at_or_before(points, t) {
        loop {
            if playable_red(&points[i]) {
                return Some(&points[i]);
            }
            if i == 0 {
                break;
            }
            i -= 1;
        }
    }
    points.iter().find(|p| playable_red(p))
}

pub fn beat_length_at(points: &[TimingPoint], t: f64) -> f64 {
    active_red(points, t).map_or(DEFAULT_BEAT_LENGTH, |p| p.beat_length)
}

pub fn sv_at(points: &[TimingPoint], t: f64) -> f64 {
    active_at(points, t).map_or(1.0, TimingPoint::sv)
}

/// Exact grid position nearest `t` at `1/divisor` beat (banker's rounding on ties).
pub fn snap_time(points: &[TimingPoint], t: f64, divisor: u32) -> f64 {
    let (origin, beat) = match active_red(points, t) {
        Some(p) => (p.time, p.beat_length),
        None => (0.0, DEFAULT_BEAT_LENGTH),
    };
    let step = beat / divisor.max(1) as f64;
    origin + ((t - origin) / step).round_ties_even() * step
}

/// Grid lines in `from..to` as `(time_ms, kind)` (0 = sub-beat, 1 = beat, 2 = bar).
pub fn grid_lines(
    points: &[TimingPoint],
    from: f64,
    to: f64,
    snap: u32,
    ms_per_px: f64,
) -> Vec<(f64, u8)> {
    let reds: Vec<&TimingPoint> = points.iter().filter(|p| playable_red(p)).collect();
    let snap = snap.max(1) as i64;
    let mut out = Vec::new();
    for (i, p) in reds.iter().enumerate() {
        let (lo, end) = (
            if i == 0 { p.time.min(0.0) } else { p.time },
            reds.get(i + 1).map_or(f64::INFINITY, |n| n.time),
        );
        if end < from || (i > 0 && p.time > to) || lo > to {
            continue;
        }
        let step = p.beat_length / snap as f64;
        if step / ms_per_px < 3.0 {
            continue;
        }
        let mut k = ((from.max(lo) - p.time) / step).ceil() as i64;
        while out.len() < 4000 {
            let t = p.time + k as f64 * step;
            if t >= to.min(end) {
                break;
            }
            let beat = k.rem_euclid(snap) == 0;
            let bar = beat && (k.div_euclid(snap)).rem_euclid(p.meter.max(1) as i64) == 0;
            out.push((t, if bar { 2 } else { beat as u8 }));
            k += 1;
        }
    }
    out
}

/// Exact tick within 1 ms of stored millisecond `t`, or `t` if none.
pub fn shown_time(points: &[TimingPoint], t: f64) -> f64 {
    [1, 2, 3, 4, 6, 8, 12, 16]
        .into_iter()
        .map(|d| snap_time(points, t, d))
        .find(|s| (s - t).abs() < 1.0)
        .unwrap_or(t)
}

pub fn stepped_bpm(bpm: f64, step: f64) -> f64 {
    let size = step.abs();
    if size <= 0.0 || !bpm.is_finite() {
        return bpm;
    }
    let k = bpm / size;
    let near = k.round();
    let marks = if (k - near).abs() < 1e-6 {
        near + step.signum()
    } else if step > 0.0 {
        k.ceil()
    } else {
        k.floor()
    };
    (marks * size * 1000.0).round() / 1000.0
}

pub fn whole_bpm_if_near(bpm: f64) -> f64 {
    let whole = bpm.round();
    if (bpm - whole).abs() <= 0.02 {
        whole
    } else {
        bpm
    }
}

pub fn moved_by_beats(p: &TimingPoint, by_beats: f64) -> f64 {
    (p.time + by_beats * p.beat_length).round()
}

pub fn snapped_ms(points: &[TimingPoint], t: f64, divisor: u32) -> i64 {
    osu_snap_ms(snap_time(points, t, divisor))
}

/// Coarsest divisor within `tolerance` ms of `t`; ignores grids finer than `2 * tolerance`.
pub fn own_divisor(points: &[TimingPoint], t: f64, tolerance: f64) -> Option<u32> {
    let beat = beat_length_at(points, t);
    for d in OWN_DIVISORS {
        if beat / d as f64 <= 2.0 * tolerance {
            break;
        }
        if (t - snap_time(points, t, d)).abs() < tolerance {
            return Some(d);
        }
    }
    None
}

pub fn resnap(points: &[TimingPoint], t: f64) -> Option<i64> {
    let d = own_divisor(points, t, 2.0 * ON_GRID_MS)?;
    Some(osu_snap_ms(snap_time(points, t, d)))
}

/// Steps one `1/divisor` beat division from `t`, clamping forward steps at the next red line.
pub fn step(points: &[TimingPoint], t: f64, forward: bool, divisor: u32) -> f64 {
    let Some(sec) = active_red(points, t) else {
        let beat = DEFAULT_BEAT_LENGTH / divisor.max(1) as f64;
        let s = (t / beat).round_ties_even() * beat;
        return osu_snap_ms((if forward { s + beat } else { s - beat }).max(0.0)) as f64;
    };
    let d = divisor.max(1) as f64;
    let size = sec.beat_length / d;
    let snapped = snap_time(points, t, divisor);
    let target = if forward {
        let mut target = snapped + size;
        let from = points.partition_point(|p| p.time <= t);
        if let Some(next) = points[from..].iter().find(|p| playable_red(p))
            && next.time < target
        {
            target = next.time;
        }
        target
    } else if snapped <= sec.time {
        match active_red(points, sec.time - 1e-6).filter(|p| p.id != sec.id) {
            Some(prev) => {
                let size = prev.beat_length / d;
                prev.time + (((sec.time - prev.time) / size - 1e-6).ceil() - 1.0) * size
            }
            None => snapped - size,
        }
    } else {
        snapped - size
    };
    osu_snap_ms(target.max(0.0)) as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pts(list: &[(f64, f64, bool)]) -> Vec<TimingPoint> {
        let mut v: Vec<TimingPoint> = list
            .iter()
            .map(|&(t, b, red)| TimingPoint::new(t, b, red))
            .collect();
        for (i, p) in v.iter_mut().enumerate() {
            p.id = i as u64 + 1;
        }
        v
    }

    #[test]
    fn stable_commits_a_beat_position_down_not_to_nearest() {
        assert_eq!(osu_snap_ms(631.578), 631);
        assert_eq!(osu_snap_ms(631.999), 631);
        assert_eq!(osu_snap_ms(632.0), 632);
        assert_eq!(osu_round(631.5), 632);
        assert_eq!(osu_round(631.49), 631);
    }

    #[test]
    fn snapping_goes_to_the_even_step_on_a_tie() {
        let p = pts(&[(0.0, 500.0, true)]);
        assert_eq!(snap_time(&p, 250.0, 1), 0.0);
        assert_eq!(snap_time(&p, 750.0, 1), 1000.0);
        assert_eq!(snap_time(&p, 260.0, 1), 500.0);
        assert_eq!(snap_time(&p, 1000.0, 4), 1000.0);
    }

    #[test]
    fn the_grid_follows_the_red_line_not_the_green_ones() {
        let p = pts(&[
            (100.0, 400.0, true),
            (1230.0, -50.0, false),
            (3000.0, 600.0, true),
        ]);
        assert_eq!(snap_time(&p, 1700.0, 1), 1700.0);
        assert_eq!(snap_time(&p, 3650.0, 1), 3600.0);
        assert_eq!(sv_at(&p, 2000.0), 2.0);
        assert_eq!(sv_at(&p, 3100.0), 1.0, "a red line resets SV");
        assert_eq!(
            beat_length_at(&p, 0.0),
            400.0,
            "before the first line, the first"
        );
    }

    #[test]
    fn a_wheel_step_stops_at_the_next_red_line_and_steps_back_into_the_last_section() {
        let p = pts(&[(0.0, 500.0, true), (1100.0, 400.0, true)]);
        assert_eq!(step(&p, 1000.0, true, 1), 1100.0);
        assert_eq!(step(&p, 1100.0, false, 1), 1000.0);
        assert_eq!(step(&p, 1500.0, false, 1), 1100.0);
        assert_eq!(step(&p, 1500.0, true, 1), 1900.0);
        assert_eq!(step(&p, 0.0, false, 1), 0.0, "never before the start");
    }

    #[test]
    fn a_one_ms_gimmick_beat_is_on_no_grid() {
        let p = pts(&[(0.0, 1.0, true)]);
        assert_eq!(own_divisor(&p, 777.0, 1.0), None);
        let p = pts(&[(0.0, 500.0, true)]);
        assert_eq!(own_divisor(&p, 1000.0, 1.0), Some(1));
        assert_eq!(own_divisor(&p, 1250.0, 1.0), Some(2));
        assert_eq!(own_divisor(&p, 1124.5, 1.0), Some(4));
        assert_eq!(resnap(&p, 1001.0), Some(1000));
        assert_eq!(resnap(&p, 1060.0), None, "put there on purpose");
    }

    #[test]
    fn the_grid_runs_backwards_from_the_first_red_line_to_the_song_start() {
        let p = pts(&[(1000.0, 500.0, true), (3000.0, 400.0, true)]);
        let g = grid_lines(&p, -500.0, 1600.0, 1, 1.0);
        let times: Vec<f64> = g.iter().map(|x| x.0).collect();
        assert_eq!(times, vec![0.0, 500.0, 1000.0, 1500.0]);
        assert_eq!(g.iter().map(|x| x.1).collect::<Vec<_>>(), vec![1, 1, 2, 1]);
        assert_eq!(snap_time(&p, 740.0, 1), 500.0);
        assert_eq!(snap_time(&p, 760.0, 1), 1000.0);
        assert_eq!(snap_time(&p, 100.0, 2), 0.0);
        let n = pts(&[(-300.0, 500.0, true)]);
        let g = grid_lines(&n, -1000.0, 800.0, 1, 1.0);
        assert_eq!(
            g.iter().map(|x| x.0).collect::<Vec<_>>(),
            vec![-300.0, 200.0, 700.0]
        );
        assert_eq!(g[0].1, 2);
        let g = grid_lines(&p, 3000.0, 3900.0, 1, 1.0);
        assert_eq!(g.iter().map(|x| x.1).collect::<Vec<_>>(), vec![2, 1, 1]);
    }

    #[test]
    fn a_line_moves_by_bars_and_beats_of_its_own_length() {
        let mut line = TimingPoint::new(1000.0, 333.333, true);
        line.meter = 3;
        assert_eq!(moved_by_beats(&line, 1.0), 1333.0);
        assert_eq!(moved_by_beats(&line, -3.0), 0.0);
        assert_eq!(moved_by_beats(&line, -6.0), -1000.0, "past zero is allowed");
    }

    #[test]
    fn bpm_steps_land_on_their_own_grid() {
        assert_eq!(stepped_bpm(173.998, 0.01), 174.0);
        assert_eq!(stepped_bpm(173.998, -0.01), 173.99);
        assert_eq!(stepped_bpm(173.998, 1.0), 174.0);
        assert_eq!(stepped_bpm(173.998, -1.0), 173.0);
        assert_eq!(stepped_bpm(174.0, 0.01), 174.01);
        assert_eq!(stepped_bpm(120.0, 1.0), 121.0);
        assert_eq!(stepped_bpm(121.0, -0.01), 120.99);
        assert_eq!(stepped_bpm(150.0, 0.001), 150.001);
        assert_eq!(whole_bpm_if_near(173.998), 174.0);
        assert_eq!(whole_bpm_if_near(174.5), 174.5);
        assert_eq!(whole_bpm_if_near(173.95), 173.95);
    }

    #[test]
    fn a_floored_note_is_drawn_on_the_tick_it_was_snapped_from() {
        let p = vec![TimingPoint::red(0.0, 174.0)];
        let step = 60_000.0 / 174.0 / 4.0;
        for k in 1..40 {
            let tick = k as f64 * step;
            let stored = snapped_ms(&p, tick, 4) as f64;
            assert!((shown_time(&p, stored) - tick).abs() < 1e-6, "tick {k}");
        }
        assert!((shown_time(&p, (3.0 * step).round()) - 3.0 * step).abs() < 1e-6);
        assert_eq!(shown_time(&p, 40.0), 40.0);
    }
}
