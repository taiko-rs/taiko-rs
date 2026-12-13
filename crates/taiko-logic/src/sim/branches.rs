use std::sync::Arc;

use super::{Game, Judge};
use crate::beatmap::Kind;
use crate::branch::{self, Branching, Measure};

// Grace window (map ms) after judge time so frame-delayed presses match replay playback.
const PICK_LAG_MS: f64 = 50.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Counted {
    Note(Judge),
    Roll,
    Balloon,
}

#[derive(Clone, Copy, Debug)]
struct Event {
    t: f64,
    what: Counted,
    big: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BranchNow {
    pub branch: u8,
    pub was: u8,
    /// Map ms when `branch` takes over.
    pub since: f64,
}

impl BranchNow {
    pub fn at(&self, t: f64) -> u8 {
        if t >= self.since {
            self.branch
        } else {
            self.was
        }
    }
}

pub(crate) struct BranchRun {
    info: Arc<Branching>,
    path: Vec<u8>,
    current: u8,
    was: u8,
    since: f64,
    next: usize,
    next_hold: usize,
    held: bool,
    log: Vec<Event>,
}

impl BranchRun {
    fn new(info: Arc<Branching>) -> BranchRun {
        BranchRun {
            path: vec![branch::NORMAL; info.points.len()],
            info,
            current: branch::NORMAL,
            was: branch::NORMAL,
            since: f64::NEG_INFINITY,
            next: 0,
            next_hold: 0,
            held: false,
            log: Vec::new(),
        }
    }

    fn value(&self, point: &branch::Point, score: u64) -> f64 {
        let c = &point.condition;
        let from = (self.info.resets.iter().copied())
            .filter(|&r| r <= point.judge)
            .fold(f64::NEG_INFINITY, f64::max);
        let counted = || {
            self.log
                .iter()
                .filter(|e| e.t >= from && e.t <= point.judge && (e.big || !c.big_only))
        };
        let notes = |j: Option<Judge>| {
            counted()
                .filter(|e| matches!(e.what, Counted::Note(k) if j.is_none_or(|j| j == k)))
                .count() as f64
        };
        let (all, greats, oks) = (
            notes(None),
            notes(Some(Judge::Great)),
            notes(Some(Judge::Ok)),
        );
        let share = |v: f64| if all == 0.0 { 0.0 } else { v / all * 100.0 };
        match c.measure {
            Measure::Keep => 0.0,
            Measure::Accuracy => share(greats + oks / 2.0),
            Measure::GreatShare => share(greats),
            Measure::Greats => greats,
            Measure::Oks => oks,
            Measure::Misses => notes(Some(Judge::Miss)),
            Measure::Rolls => counted()
                .filter(|e| matches!(e.what, Counted::Roll | Counted::Balloon))
                .count() as f64,
            Measure::BalloonHits => counted().filter(|e| e.what == Counted::Balloon).count() as f64,
            Measure::Score => score as f64,
        }
    }
}

impl Game {
    pub(crate) fn start_branches(&mut self) {
        self.branches = self.map.branching.clone().map(BranchRun::new);
        self.apply_path(0);
    }

    /// True if note `i` is on the active branch (always true for non-branching maps).
    #[inline]
    pub fn on_path(&self, i: usize) -> bool {
        self.branches
            .as_ref()
            .is_none_or(|b| b.info.plays(i, |p| b.path[p]))
    }

    /// Active branch state, or `None` on non-branching maps.
    pub fn branch(&self) -> Option<BranchNow> {
        self.branches.as_ref().map(|b| BranchNow {
            branch: b.current,
            was: b.was,
            since: b.since,
        })
    }

    pub(crate) fn count_for_branches(&mut self, t: f64, note: usize, judge: Option<Judge>) {
        let n = &self.map.notes[note];
        let Some(b) = &mut self.branches else { return };
        let what = match (judge, n.kind) {
            (Some(j), _) => Counted::Note(j),
            (None, Kind::Swell) => Counted::Balloon,
            (None, _) => Counted::Roll,
        };
        b.log.push(Event {
            t,
            what,
            big: n.big,
        });
    }

    fn apply_path(&mut self, from: usize) {
        let Some(b) = &self.branches else { return };
        let mut first_on = None;
        for (i, tag) in b.info.notes.iter().enumerate() {
            let Some((point, _)) = *tag else { continue };
            if usize::from(point) < from {
                continue;
            }
            let on = b.info.plays(i, |p| b.path[p]);
            let st = &mut self.state[i];
            if st.judged.is_some() || st.hits > 0 || st.ticks.iter().any(|&t| t) {
                continue;
            }
            let n = &mut self.map.notes[i];
            match n.kind {
                Kind::Don | Kind::Kat => n.unhittable = !on,
                Kind::Roll | Kind::Swell => st.finished = !on,
            }
            if on && first_on.is_none() {
                first_on = Some(i);
            }
        }
        if let Some(i) = first_on {
            self.cursor = self.cursor.min(i);
        }
        self.rescan_expiry();
        self.score_basis = None;
        self.auto_plan = None;
    }

    pub(crate) fn pick_branches(&mut self, upto: f64) {
        loop {
            let Some(b) = &self.branches else { return };
            let pick_at = b.info.points.get(b.next).map(|p| {
                let latest = p.start - self.windows.miss - 1.0;
                (p.judge + PICK_LAG_MS).min(latest).max(p.judge)
            });
            let hold_at = b.info.holds.get(b.next_hold).copied();
            let point_first = match (pick_at, hold_at) {
                (Some(p), Some(h)) => p <= h,
                (Some(_), None) => true,
                (None, Some(_)) => false,
                (None, None) => return,
            };
            let due = if point_first { pick_at } else { hold_at };
            if due.is_none_or(|t| t > upto) {
                return;
            }
            let score = self.stats.score;
            let b = self.branches.as_mut().expect("branches");
            if !point_first {
                b.held = true;
                b.next_hold += 1;
                continue;
            }
            let i = b.next;
            b.next += 1;
            let point = b.info.points[i];
            if b.held {
                continue;
            }
            let target = point.condition.target(b.value(&point, score), b.current);
            if point.hold[usize::from(target)] {
                b.held = true;
            }
            if target != b.current {
                b.was = b.current;
                b.current = target;
                b.since = point.start;
                b.path[i..].fill(target);
                self.apply_path(i);
            }
        }
    }
}

#[cfg(test)]
mod tests;
