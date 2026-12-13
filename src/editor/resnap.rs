use std::collections::HashMap;

use super::chart::{HitObject, Taiko, TimingPoint};
use super::history::Command;
use super::state::Editor;
use super::timing;

pub const DIVISORS: [u32; 11] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 12, 16];

pub const SHIFTS: [f64; 5] = [2.0, 5.0, 10.0, 20.0, f64::INFINITY];

pub const PATTERN_MS: f64 = 10.0;

const RED_PULL_MS: f64 = 10.0;

#[derive(Clone, Debug, PartialEq)]
pub struct SnapOpts {
    pub divisors: Vec<u32>,
    /// Maximum distance in ms from a tick; farther objects are left unchanged.
    pub max_shift: f64,
    pub only_selected: bool,
    pub ends: bool,
    pub greens: bool,
}

impl Default for SnapOpts {
    fn default() -> SnapOpts {
        SnapOpts {
            divisors: vec![1, 2, 3, 4, 6, 8, 12, 16],
            max_shift: 10.0,
            only_selected: true,
            ends: true,
            greens: true,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct SnapPlan {
    pub objects_before: Vec<HitObject>,
    pub objects_after: Vec<HitObject>,
    pub lines_before: Vec<TimingPoint>,
    pub lines_after: Vec<TimingPoint>,
    pub looked: usize,
    pub moved: usize,
    pub ends: usize,
    pub lines: usize,
    /// Largest start-time shift in ms.
    pub largest: f64,
    pub far: usize,
    pub clashes: usize,
    pub patterns: usize,
    pub selection: bool,
}

impl SnapPlan {
    pub fn is_empty(&self) -> bool {
        self.objects_after.is_empty() && self.lines_after.is_empty()
    }
}

/// Returns the nearest tick in `divisors` (pulled to next red line within 10 ms), or `None` without a red line.
pub fn nearest_tick(points: &[TimingPoint], t: f64, divisors: &[u32]) -> Option<f64> {
    let red = timing::active_red(points, t)?;
    let mut best: Option<(f64, f64)> = None;
    for &d in divisors {
        let tick = timing::snap_time(points, t, d);
        let dist = (t - tick).abs();
        if best.is_none_or(|(bd, _)| dist < bd - 1e-9) {
            best = Some((dist, tick));
        }
    }
    let (_, mut tick) = best?;
    let after = points.partition_point(|p| p.time <= t);
    if let Some(next) = points[after..]
        .iter()
        .find(|p| p.is_red() && p.beat_length > 0.0 && p.beat_length.is_finite())
        && tick > red.time + RED_PULL_MS
        && tick >= next.time - RED_PULL_MS
    {
        tick = next.time;
    }
    Some(tick)
}

fn snap_within(points: &[TimingPoint], t: f64, divisors: &[u32], reach: f64) -> Option<f64> {
    let tick = nearest_tick(points, t, divisors)?;
    ((t - tick).abs() <= reach).then(|| timing::osu_snap_ms(tick) as f64)
}

impl Editor {
    pub fn plan_resnap(&self, opts: &SnapOpts) -> SnapPlan {
        let mut divisors = opts.divisors.clone();
        divisors.sort_unstable();
        divisors.dedup();
        let mut plan = SnapPlan::default();
        if divisors.is_empty() {
            return plan;
        }
        let points = &self.chart.timing;
        let selection = opts.only_selected && !self.selection.is_empty();
        plan.selection = selection;
        let objs = &self.chart.objects;
        let in_scope = |o: &HitObject| !selection || self.selection.contains(&o.id);

        let mut target: Vec<f64> = objs.iter().map(|o| o.time).collect();
        let mut moving: Vec<bool> = vec![false; objs.len()];
        for (i, o) in objs.iter().enumerate() {
            if !in_scope(o) {
                continue;
            }
            plan.looked += 1;
            match snap_within(points, o.time, &divisors, opts.max_shift) {
                Some(to) if to >= 0.0 => {
                    if to != o.time {
                        target[i] = to;
                        moving[i] = true;
                    }
                }
                Some(_) => {}
                None => {
                    if timing::active_red(points, o.time).is_some() {
                        plan.far += 1;
                    }
                }
            }
        }
        loop {
            let mut at: HashMap<i64, Vec<usize>> = HashMap::new();
            for (i, _) in objs.iter().enumerate().filter(|(_, o)| !o.fake) {
                at.entry(target[i].round() as i64).or_default().push(i);
            }
            let mut reverted = false;
            for list in at.values().filter(|l| l.len() > 1) {
                let movers: Vec<usize> = list.iter().copied().filter(|&i| moving[i]).collect();
                if movers.is_empty() {
                    continue;
                }
                let keep = if movers.len() < list.len() {
                    None
                } else {
                    movers.iter().copied().min_by(|&a, &b| {
                        (target[a] - objs[a].time)
                            .abs()
                            .total_cmp(&(target[b] - objs[b].time).abs())
                            .then(a.cmp(&b))
                    })
                };
                for i in movers {
                    if Some(i) != keep {
                        target[i] = objs[i].time;
                        moving[i] = false;
                        plan.clashes += 1;
                        reverted = true;
                    }
                }
            }
            if !reverted {
                break;
            }
        }

        let mut carried: HashMap<i64, f64> = HashMap::new();
        for (i, o) in objs.iter().enumerate() {
            let key = o.time.round() as i64;
            if o.fake && carried.contains_key(&key) {
                continue;
            }
            if !o.fake || !objs.iter().any(|q| !q.fake && q.time == o.time) {
                carried.insert(key, target[i]);
            }
        }
        let (lo, hi) = if selection {
            objs.iter()
                .filter(|o| self.selection.contains(&o.id))
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), o| {
                    (lo.min(o.time), hi.max(self.end_of(o)))
                })
        } else {
            (f64::NEG_INFINITY, f64::INFINITY)
        };
        let mut line_to: Vec<f64> = points.iter().map(|p| p.time).collect();
        for (i, p) in points.iter().enumerate() {
            if p.is_red() || p.time < lo || p.time > hi {
                continue;
            }
            if let Some(&to) = carried.get(&(p.time.round() as i64)) {
                line_to[i] = to;
                continue;
            }
            if !opts.greens {
                continue;
            }
            let near = |q: &TimingPoint| q.id != p.id && (q.time - p.time).abs() <= PATTERN_MS;
            if points[i.saturating_sub(64)..(i + 64).min(points.len())]
                .iter()
                .any(near)
            {
                plan.patterns += 1;
                continue;
            }
            if let Some(to) = snap_within(points, p.time, &divisors, opts.max_shift)
                && to >= 0.0
                && !points.iter().any(|q| q.id != p.id && q.time == to)
            {
                line_to[i] = to;
            }
        }
        let mut new_points = points.clone();
        for (i, p) in points.iter().enumerate() {
            if line_to[i] != p.time {
                let mut n = p.clone();
                n.time = line_to[i];
                new_points[i] = n.clone();
                plan.lines_before.push(p.clone());
                plan.lines_after.push(n);
            }
        }
        plan.lines = plan.lines_after.len();
        new_points.sort_by(|a, b| a.time.total_cmp(&b.time));

        let next_note = |i: usize| -> Option<f64> {
            objs[i + 1..]
                .iter()
                .enumerate()
                .filter(|(_, q)| !q.fake)
                .map(|(k, _)| target[i + 1 + k])
                .reduce(f64::min)
        };
        let sm = self.sm();
        for (i, o) in objs.iter().enumerate() {
            let delta = target[i] - o.time;
            let mut n = o.shifted(delta);
            let mut end_snapped = false;
            if opts.ends && in_scope(o) {
                match o.taiko() {
                    Taiko::Roll => {
                        let end = self.end_of(o) + delta;
                        if let Some(to) = snap_within(points, end, &divisors, opts.max_shift)
                            && to > n.time
                            && next_note(i).is_none_or(|next| to <= next)
                        {
                            let length = HitObject::length_for(
                                to - n.time,
                                o.slides(),
                                sm,
                                timing::beat_length_at(&new_points, n.time),
                                timing::sv_at(&new_points, n.time),
                            );
                            if o.length().is_some_and(|l| (l - length).abs() > 1e-6) {
                                n.set_length(length);
                                end_snapped = true;
                            }
                        }
                    }
                    Taiko::Swell => {
                        if let Some(end) = n.spinner_end()
                            && let Some(to) = snap_within(points, end, &divisors, opts.max_shift)
                            && to > n.time
                            && to != end
                        {
                            n.set_spinner_end(to);
                            end_snapped = true;
                        }
                    }
                    Taiko::Don | Taiko::Kat => {}
                }
            }
            if moving[i] || end_snapped {
                if moving[i] {
                    plan.moved += 1;
                    plan.largest = plan.largest.max(delta.abs());
                }
                plan.ends += end_snapped as usize;
                plan.objects_before.push(o.clone());
                plan.objects_after.push(n);
            }
        }
        plan
    }

    pub fn resnap(&mut self, opts: &SnapOpts) -> SnapPlan {
        let plan = self.plan_resnap(opts);
        let mut steps = Vec::new();
        if !plan.lines_after.is_empty() {
            steps.push(Command::EditTiming {
                before: plan.lines_before.clone(),
                after: plan.lines_after.clone(),
            });
        }
        if !plan.objects_after.is_empty() {
            steps.push(Command::EditObjects {
                before: plan.objects_before.clone(),
                after: plan.objects_after.clone(),
            });
        }
        if !steps.is_empty() {
            self.history.run(&mut self.chart, Command::Composite(steps));
        }
        plan
    }
}

#[cfg(test)]
mod tests {
    use super::super::chart::Chart;
    use super::*;
    use std::path::PathBuf;

    fn editor(objects: &str, lines: &str) -> Editor {
        let text = format!(
            "osu file format v14\n\n[Difficulty]\nSliderMultiplier:1.4\n\n[TimingPoints]\n1000,500,4,1,0,100,1,0\n{lines}5003,500,4,1,0,100,1,0\n\n[HitObjects]\n{objects}"
        );
        Editor::new(Chart::parse(&text), PathBuf::from("map.osu"))
    }

    fn note(t: i32) -> String {
        format!("256,192,{t},1,0,0:0:0:0:\n")
    }

    fn times(e: &Editor) -> Vec<f64> {
        e.chart.objects.iter().map(|o| o.time).collect()
    }

    #[test]
    fn a_note_a_hair_off_goes_on_the_grid_and_one_far_off_stays() {
        let mut e = editor(&(note(1126) + &note(1145) + &note(2000)), "");
        let opts = SnapOpts::default();
        let plan = e.plan_resnap(&opts);
        assert_eq!((plan.moved, plan.far, plan.largest), (1, 1, 1.0));
        e.resnap(&opts);
        assert_eq!(times(&e), vec![1125.0, 1145.0, 2000.0]);
        e.resnap(&SnapOpts {
            max_shift: 20.0,
            ..SnapOpts::default()
        });
        assert_eq!(times(&e), vec![1125.0, 1156.0, 2000.0]);
        assert!(e.undo());
        assert_eq!(times(&e), vec![1125.0, 1145.0, 2000.0]);
    }

    #[test]
    fn a_triplet_stays_a_triplet_and_only_ticked_divisions_count() {
        let mut e = editor(&note(1168), "");
        e.resnap(&SnapOpts::default());
        assert_eq!(times(&e), vec![1166.0]);
        let mut e = editor(&note(1168), "");
        let plan = e.resnap(&SnapOpts {
            divisors: vec![1, 2, 4, 8, 16],
            ..SnapOpts::default()
        });
        assert_eq!((plan.moved, plan.far), (0, 1));
    }

    #[test]
    fn a_note_just_before_a_red_line_goes_onto_it() {
        let mut e = editor(&note(4999), "");
        e.resnap(&SnapOpts::default());
        assert_eq!(times(&e), vec![5003.0]);
    }

    #[test]
    fn two_notes_never_snap_onto_one_millisecond_but_a_fake_may_join_a_note() {
        let mut e = editor(&(note(1124) + &note(1126)), "");
        let plan = e.resnap(&SnapOpts::default());
        assert_eq!((plan.moved, plan.clashes), (1, 1));
        assert_eq!(times(&e), vec![1125.0, 1126.0]);
        let mut e = editor(&(note(1125) + &note(1126)), "");
        let plan = e.resnap(&SnapOpts::default());
        assert_eq!((plan.moved, plan.clashes), (0, 1));
        let mut e = editor(&(note(1125) + &note(1126)), "");
        e.chart.gimmick = Some(Default::default());
        e.chart.objects[1].fake = true;
        let plan = e.resnap(&SnapOpts::default());
        assert_eq!((plan.moved, plan.clashes), (1, 0));
        assert_eq!(times(&e), vec![1125.0, 1125.0]);
    }

    #[test]
    fn a_green_line_on_a_note_goes_with_it_and_a_pattern_stays() {
        let lines = "1126,-50,4,1,0,100,0,0\n2002,-80,4,1,0,100,0,0\n3001,-10,4,1,0,100,0,0\n3003,-100,4,1,0,100,0,0\n";
        let mut e = editor(&(note(1126) + &note(4000)), lines);
        let plan = e.resnap(&SnapOpts::default());
        assert_eq!((plan.lines, plan.patterns), (2, 2));
        let greens: Vec<f64> = e
            .chart
            .timing
            .iter()
            .filter(|p| !p.is_red())
            .map(|p| p.time)
            .collect();
        assert_eq!(greens, vec![1125.0, 2000.0, 3001.0, 3003.0]);
        let mut e = editor(&note(1126), lines);
        e.resnap(&SnapOpts {
            greens: false,
            ..SnapOpts::default()
        });
        let greens: Vec<f64> = e
            .chart
            .timing
            .iter()
            .filter(|p| !p.is_red())
            .map(|p| p.time)
            .collect();
        assert_eq!(greens, vec![1125.0, 2002.0, 3001.0, 3003.0]);
    }

    #[test]
    fn roll_and_denden_ends_snap_and_a_roll_never_runs_into_the_next_note() {
        let roll = "256,192,1000,2,0,L|396:192,1,140.56\n";
        let swell = "256,192,2000,12,0,2252,0:0:0:0:\n";
        let mut e = editor(&(roll.to_string() + swell + &note(3000)), "");
        let plan = e.resnap(&SnapOpts::default());
        assert_eq!(plan.ends, 2);
        let roll = &e.chart.objects[0];
        assert!((e.end_of(roll) - 1500.0).abs() < 0.01);
        assert_eq!(e.chart.objects[1].spinner_end(), Some(2250.0));
    }

    #[test]
    fn only_the_selection_is_snapped_when_asked() {
        let mut e = editor(&(note(1126) + &note(2001)), "");
        e.selection = [e.chart.objects[1].id].into();
        e.resnap(&SnapOpts::default());
        assert_eq!(times(&e), vec![1126.0, 2000.0]);
    }
}
