use super::*;

#[derive(Clone, Copy, Debug)]
pub struct FocusSwitch {
    /// Map ms of the barline.
    pub at: f64,
    pub field: usize,
    /// Beat length at the switch in ms.
    pub beat: f64,
}

/// Returns `(map_ms, speed_multiplier)` for each 4-bar Roulette section (starts at `1.0`, no consecutive repeats).
#[inline]
pub fn roulette_sections(map: &Beatmap) -> Vec<(f64, f64)> {
    const SPEEDS: [f64; 5] = [0.5, 0.75, 1.0, 1.5, 2.0];
    let mut out: Vec<(f64, f64)> = Vec::new();
    for b in map.barlines.iter().step_by(4) {
        let mut k = (hash01(b.time + 0.4) * SPEEDS.len() as f64) as usize % SPEEDS.len();
        let prev = out.last().map_or(1.0, |s| s.1);
        if out.is_empty() {
            k = 2;
        } else if SPEEDS[k] == prev {
            k = (k + 1) % SPEEDS.len();
        }
        out.push((b.time, SPEEDS[k]));
    }
    out
}
#[inline]
pub fn focus_switches(map: &Beatmap) -> Vec<FocusSwitch> {
    focus_switches_for(map, FIELD_COUNT)
}

/// Computes Multiverse focus switches balanced for `count` (`2..=8`) playfields.
pub fn focus_switches_for(map: &Beatmap, count: usize) -> Vec<FocusSwitch> {
    let bal = crate::multiverse::balance(count);
    let first = map.notes.first().map_or(0.0, |n| n.time);
    let last = map
        .notes
        .iter()
        .map(|n| n.end_time)
        .fold(f64::NEG_INFINITY, f64::max);
    let mut focus = crate::multiverse::first_focus(bal.count);
    let mut out = Vec::new();
    let pick_next = |current: usize, at: f64| -> usize {
        let away: Vec<usize> = (0..bal.count)
            .filter(|&f| {
                f != current
                    && (parked_for(f, bal.count).1 - parked_for(current, bal.count).1).abs() >= 80.0
            })
            .collect();
        let pool: Vec<usize> = if away.is_empty() {
            (0..bal.count).filter(|&f| f != current).collect()
        } else {
            away
        };
        pool[(hash01(at + 0.83) * pool.len() as f64) as usize % pool.len()]
    };
    for (i, b) in map.barlines.iter().enumerate().skip(1) {
        let cp = beatmap::control_point_at(&map.control_points, b.time);
        let step = if cp.kiai { 1 } else { bal.switch_bars };
        if i % step != 0 || b.time <= first + 1000.0 || b.time >= last {
            continue;
        }
        focus = pick_next(focus, b.time);
        out.push(FocusSwitch {
            at: b.time,
            field: focus,
            beat: cp.beat_length,
        });
        if bal.kiai_half_bar
            && cp.kiai
            && let Some(next_bar) = map.barlines.get(i + 1)
        {
            let span = next_bar.time - b.time;
            let mid = b.time + span * 0.5;
            if span >= 3.0 * cp.beat_length.max(100.0) && mid < last {
                focus = pick_next(focus, mid);
                out.push(FocusSwitch {
                    at: mid,
                    field: focus,
                    beat: cp.beat_length,
                });
            }
        }
    }
    out
}
pub(crate) fn main_velocity(map: &Beatmap) -> f64 {
    let mut counts: std::collections::HashMap<i64, (usize, f64)> = std::collections::HashMap::new();
    // Use speed magnitude so reversed-direction notes still group by speed.
    for n in &map.notes {
        counts
            .entry((n.velocity.abs() * 10_000.0).round() as i64)
            .or_insert((0, n.velocity.abs()))
            .0 += 1;
    }
    counts
        .into_iter()
        .max_by_key(|&(v, (c, _))| (c, v))
        .map(|(_, (_, v))| v)
        .unwrap_or(1.0)
        .max(0.01)
}
pub(crate) fn bake_speeds(map: &mut Beatmap, pipeline: &ModPipeline) {
    let bake = pipeline.speed_bake();
    if bake == 0 {
        return;
    }
    if bake & crate::mods::SpeedBake::POINT_MASK != 0 {
        let main = main_velocity(map);
        let first = map.notes.first().map(|n| n.time).unwrap_or(0.0);
        let end = map.notes.iter().map(|n| n.end_time).fold(0.0, f64::max);
        let sections = if bake & crate::mods::SpeedBake::ROULETTE != 0 {
            roulette_sections(map)
        } else {
            Vec::new()
        };
        let bars = if bake & crate::mods::SpeedBake::GEARBOX != 0 {
            map.barlines.clone()
        } else {
            Vec::new()
        };
        let cps = map.control_points.clone();
        let at = |v: f64, t: f64| -> f64 {
            let side = if v < 0.0 { -1.0 } else { 1.0 };
            let mut v = if bake & crate::mods::SpeedBake::CONSTANT_SPEED != 0 {
                main
            } else {
                v.abs()
            };
            if bake & crate::mods::SpeedBake::ANTI_SV != 0 {
                v = (main * main / v).clamp(main / 10.0, main * 10.0);
            }
            if bake & crate::mods::SpeedBake::HYPER_SV != 0 {
                v = (v * v / main).clamp(main / 10.0, main * 10.0);
            }
            let cp = beatmap::control_point_at(&cps, t);
            if bake & crate::mods::SpeedBake::CRESCENDO != 0 {
                v *= 0.8 + 0.8 * ((t - first) / (end - first).max(1.0)).clamp(0.0, 1.0);
            }
            if bake & crate::mods::SpeedBake::DROP != 0 && cp.kiai {
                v *= 1.4;
            }
            if bake & crate::mods::SpeedBake::GEARBOX != 0
                && let Some((_, start, _)) = bar_at(&bars, t, 1.0)
            {
                v *= 1.0
                    + 0.15
                        * ((t - start) / cp.beat_length + 0.01)
                            .floor()
                            .clamp(0.0, 7.0);
            }
            if bake & crate::mods::SpeedBake::ROULETTE != 0 {
                let i = sections.partition_point(|s| s.0 <= t + 1.0);
                v *= i.checked_sub(1).map_or(1.0, |i| sections[i].1);
            }
            if bake & crate::mods::SpeedBake::SWING != 0 {
                v *= 1.0 + 0.15 * (std::f64::consts::TAU * cp.beat_phase(t)).cos();
            }
            side * v
        };
        for b in &mut map.barlines {
            b.velocity = at(b.velocity, b.time);
        }
        for n in map.notes.iter_mut().chain(&mut map.fakes) {
            n.velocity = at(n.velocity, n.time);
        }
    }
    if bake & crate::mods::SpeedBake::HIT_MASK == 0 {
        return;
    }
    let hits: Vec<usize> = (0..map.notes.len())
        .filter(|&i| matches!(map.notes[i].kind, Kind::Don | Kind::Kat))
        .collect();
    let (gaps, typical) = if bake & crate::mods::SpeedBake::EVEN != 0 {
        let gaps: Vec<f64> = (0..hits.len())
            .map(|k| {
                let prev = k
                    .checked_sub(1)
                    .map(|j| map.notes[hits[k]].time - map.notes[hits[j]].time);
                let next = hits
                    .get(k + 1)
                    .map(|&j| map.notes[j].time - map.notes[hits[k]].time);
                match (prev, next) {
                    (Some(a), Some(b)) => a.min(b),
                    (a, b) => a.or(b).unwrap_or(250.0),
                }
                .clamp(15.0, 4000.0)
            })
            .collect();
        let typical = {
            let mut g = gaps.clone();
            g.sort_by(f64::total_cmp);
            g.get(g.len() / 2).copied().unwrap_or(250.0)
        };
        (gaps, typical)
    } else {
        (Vec::new(), 250.0)
    };
    let flow = if bake & crate::mods::SpeedBake::SNAP_SPEED != 0 {
        flows(map)
    } else {
        Vec::new()
    };
    for (k, &i) in hits.iter().enumerate() {
        let n = &mut map.notes[i];
        if bake & crate::mods::SpeedBake::SNAP_SPEED != 0 {
            n.velocity *= match flow[i] {
                3 => 0.8,
                6 | 12 => 1.25,
                8 | 16 => 1.1,
                _ => 1.0,
            };
        }
        if bake & crate::mods::SpeedBake::SPLIT != 0 {
            n.velocity *= if n.kind == Kind::Don { 1.2 } else { 0.85 };
        }
        if bake & crate::mods::SpeedBake::LEAPFROG != 0 {
            n.velocity *= if k % 2 == 0 { 1.25 } else { 0.8 };
        }
        if bake & crate::mods::SpeedBake::EVEN != 0 {
            n.velocity *= (typical / gaps[k]).clamp(0.4, 2.5);
        }
    }
}
pub fn decoys(map: &Beatmap) -> Vec<beatmap::Note> {
    let hits: Vec<&beatmap::Note> = map
        .notes
        .iter()
        .filter(|n| matches!(n.kind, Kind::Don | Kind::Kat))
        .collect();
    let mut out = Vec::new();
    let mut last_in_stream = false;
    for p in hits.windows(2) {
        let gap = p[1].time - p[0].time;
        let stream = gap < 120.0;
        let chance = if !stream {
            0.5
        } else if gap >= 40.0 && !last_in_stream {
            0.12
        } else {
            0.0
        };
        if hash01(p[0].time + 0.25) >= chance {
            last_in_stream = false;
            continue;
        }
        last_in_stream = stream;
        let mut n = p[0].clone();
        n.time = (p[0].time + p[1].time) / 2.0;
        n.end_time = n.time;
        n.kind = if hash01(n.time + 0.75) < 0.5 {
            Kind::Don
        } else {
            Kind::Kat
        };
        n.big = !stream && hash01(n.time + 0.6) < 0.12;
        n.velocity *= 0.9 + 0.2 * hash01(n.time + 0.1);
        out.push(n);
    }
    out
}
/// Smallest beat divisor in `[1, 2, 3, 4, 6, 8, 12, 16]` within 3 ms of `t`, or `0` if unsnapped.
pub fn snap_of(cps: &[beatmap::ControlPoint], t: f64) -> u8 {
    let cp = beatmap::control_point_at(cps, t);
    let beats = (t - cp.beat_origin) / cp.beat_length;
    [1u8, 2, 3, 4, 6, 8, 12, 16]
        .into_iter()
        .find(|&d| {
            let x = beats * d as f64;
            (x - x.round()).abs() * cp.beat_length / d as f64 <= 3.0
        })
        .unwrap_or(0)
}
pub(crate) fn flows(map: &Beatmap) -> Vec<u8> {
    let hits: Vec<usize> = (0..map.notes.len())
        .filter(|&i| matches!(map.notes[i].kind, Kind::Don | Kind::Kat))
        .collect();
    let mut out = vec![0u8; map.notes.len()];
    for (k, &i) in hits.iter().enumerate() {
        let t = map.notes[i].time;
        let prev = k.checked_sub(1).map(|j| t - map.notes[hits[j]].time);
        let next = hits.get(k + 1).map(|&j| map.notes[j].time - t);
        let Some(gap) = [prev, next].into_iter().flatten().reduce(f64::min) else {
            continue;
        };
        let beats = gap / beatmap::control_point_at(&map.control_points, t).beat_length;
        out[i] = [1u8, 2, 3, 4, 6, 8, 12, 16]
            .into_iter()
            .min_by(|&a, &b| {
                (beats * a as f64 - 1.0)
                    .abs()
                    .total_cmp(&(beats * b as f64 - 1.0).abs())
            })
            .unwrap_or(1);
    }
    out
}
/// Map ms timestamps for Liar, shifting unoccupied triplet notes onto the 1/4 grid.
#[inline]
pub fn lies(map: &Beatmap) -> Vec<f64> {
    let hit_at = |t: f64| {
        let i = map.notes.partition_point(|n| n.time < t - 5.0);
        map.notes[i..]
            .iter()
            .take_while(|n| n.time < t + 5.0)
            .any(|n| matches!(n.kind, Kind::Don | Kind::Kat))
    };
    map.notes
        .iter()
        .map(|n| {
            let d = snap_of(&map.control_points, n.time);
            if !matches!(n.kind, Kind::Don | Kind::Kat) || d == 0 || !d.is_multiple_of(3) {
                return n.time;
            }
            let cp = beatmap::control_point_at(&map.control_points, n.time);
            let grid = (d / 3 * 4) as f64;
            let beats = (n.time - cp.beat_origin) / cp.beat_length;
            let lie = cp.beat_origin + (beats * grid).round() / grid * cp.beat_length;
            if hit_at(lie) { n.time } else { lie }
        })
        .collect()
}
/// Deterministic pseudo-random value in `0..1` for map time `t`.
#[inline]
pub fn hash01(t: f64) -> f64 {
    let mut x = (t * 16.0).round() as i64 as u64 ^ 0x9e37_79b9_7f4a_7c15;
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^= x >> 31;
    (x >> 11) as f64 / (1u64 << 53) as f64
}
pub(crate) fn shape_order(
    map: &Beatmap,
    pipeline: &ModPipeline,
    setup: shapeshift::Config,
) -> Vec<u8> {
    if !pipeline.has_shapeshift() {
        return Vec::new();
    }
    let m = &map.meta;
    let seed = crate::beatmap::map_hash(
        format!("{}\n{}\n{}\n{}", m.artist, m.title, m.creator, m.version).as_bytes(),
    );
    setup.sequence(map.barlines.len() / setup.bars() + 1, seed)
}
/// Effective speed profile for `map` with `mods` and `rate` (clamped to `0.25..=4.0`).
pub fn speed_for(map: &Beatmap, mods: Mods, rate: f64) -> Speed {
    let pipeline = ModPipeline::build(mods);
    if pipeline.wind_factor().is_none() {
        return Speed::constant(rate);
    }
    let mut map = map.clone();
    apply_to_map(&mut map, &pipeline, 0, Default::default());
    let first = map.notes.first().map(|n| n.time).unwrap_or(0.0);
    let end = map.notes.iter().map(|n| n.end_time).fold(0.0, f64::max);
    Speed::for_play(mods, rate.clamp(0.25, 4.0), first, end)
}
pub(crate) fn apply_to_map(
    map: &mut Beatmap,
    pipeline: &ModPipeline,
    seed: u64,
    half: crate::mods::HalfRule,
) {
    let hit = |n: &beatmap::Note| matches!(n.kind, Kind::Don | Kind::Kat);
    if pipeline.has_half() {
        let points = &map.control_points;
        let beat_at = |t: f64| {
            let k = points.partition_point(|p| p.time <= t).saturating_sub(1);
            points
                .get(k)
                .map_or((0.0, 500.0), |p| (p.beat_origin, p.beat_length))
        };
        let times: Vec<f64> = map
            .notes
            .iter()
            .filter(|n| hit(n))
            .map(|n| n.time)
            .collect();
        let keep = crate::mods::half_keeps(&times, half, &beat_at);
        let mut k = 0;
        let kept: Vec<bool> = (map.notes.iter())
            .map(|n| {
                if !hit(n) {
                    return true;
                }
                k += 1;
                keep[k - 1]
            })
            .collect();
        let mut kept_iter = kept.iter();
        map.notes
            .retain(|_| *kept_iter.next().expect("one per note"));
        if let Some(b) = &mut map.branching {
            let b = std::sync::Arc::make_mut(b);
            let mut kept_iter = kept.iter();
            b.notes.retain(|_| *kept_iter.next().unwrap_or(&true));
        }
    }
    if pipeline.has_note_transforms() {
        for n in map.notes.iter_mut().filter(|n| hit(n)) {
            pipeline.transform_hit_note(&mut n.kind, &mut n.big, n.time, seed);
        }
    }
    bake_speeds(map, pipeline);
}
