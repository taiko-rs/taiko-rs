#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Bars(usize),
    OfBar(f64),
    OfBeat(f64),
}

pub const STEPS: [(&str, Step); 6] = [
    ("2bars", Step::Bars(2)),
    ("1bar", Step::Bars(1)),
    ("1/2bar", Step::OfBar(0.5)),
    ("1beat", Step::OfBeat(1.0)),
    ("1/2beat", Step::OfBeat(0.5)),
    ("1/4beat", Step::OfBeat(0.25)),
];

pub const DEFAULT: usize = 1;

pub fn parse(s: &str) -> usize {
    STEPS
        .iter()
        .position(|(key, _)| *key == s.trim())
        .unwrap_or(DEFAULT)
}

pub fn format(i: usize) -> &'static str {
    STEPS[i.min(STEPS.len() - 1)].0
}

pub fn step(i: usize) -> Step {
    STEPS[i.min(STEPS.len() - 1)].1
}

/// Start of the step containing map time `t` (never after `t`). `bar` is `(index, start_ms, len_ms)`
/// or `None` before the first barline; `beat` is `(origin_ms, beat_len_ms)`.
pub fn step_start(
    step: Step,
    t: f64,
    bar: Option<(usize, f64, f64)>,
    barline: impl Fn(usize) -> f64,
    beat: (f64, f64),
) -> f64 {
    let grid = |origin: f64, len: f64| {
        if len > 1.0 {
            origin + ((t - origin) / len).floor() * len
        } else {
            t
        }
    };
    let start = match (step, bar) {
        (Step::Bars(n), Some((i, _, _))) => barline(i - i % n.max(1)),
        (Step::OfBar(f), Some((_, start, len))) => grid(start, len * f),
        (Step::OfBeat(f), _) => grid(beat.0, beat.1 * f),
        (Step::Bars(n), None) => grid(beat.0, beat.1 * 4.0 * n as f64),
        (Step::OfBar(f), None) => grid(beat.0, beat.1 * 4.0 * f),
    };
    start.min(t)
}

const CRAWL: f64 = 0.25;
const RUSH: i32 = 8;

/// Eased map time (never after `t`) where `start(x)` returns the step start for map time `x`.
pub fn shown_time(t: f64, start: impl Fn(f64) -> f64) -> f64 {
    let now = start(t);
    let mut hi = now + 1.0;
    while start(hi) <= now {
        if hi - now > 120_000.0 {
            return now;
        }
        hi = now + (hi - now) * 2.0;
    }
    let mut lo = t.max(now);
    while hi - lo > 1e-3 {
        let mid = (lo + hi) / 2.0;
        if start(mid) <= now {
            lo = mid
        } else {
            hi = mid
        }
    }
    let len = hi - now;
    if len <= 0.0 {
        return t;
    }
    let p = ((t - now) / len).clamp(0.0, 1.0);
    let eased = CRAWL * p + (1.0 - CRAWL) * p.powi(RUSH);
    (now + len * eased).min(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(step: Step, t: f64) -> f64 {
        let bar = (t >= 1000.0).then(|| {
            let i = ((t - 1000.0) / 2000.0).floor() as usize;
            (i, 1000.0 + 2000.0 * i as f64, 2000.0)
        });
        step_start(
            step,
            t,
            bar,
            |i| 1000.0 + 2000.0 * i as f64,
            (1000.0, 500.0),
        )
    }

    #[test]
    fn notes_stand_at_the_start_of_each_step() {
        assert_eq!(at(Step::Bars(1), 1000.0), 1000.0);
        assert_eq!(at(Step::Bars(1), 2999.0), 1000.0);
        assert_eq!(at(Step::Bars(1), 3000.0), 3000.0);
        assert_eq!(
            at(Step::Bars(2), 4500.0),
            1000.0,
            "bars 0 and 1 are one step"
        );
        assert_eq!(at(Step::Bars(2), 5000.0), 5000.0);
        assert_eq!(at(Step::OfBar(0.5), 2400.0), 2000.0);
        assert_eq!(at(Step::OfBeat(1.0), 1740.0), 1500.0);
        assert_eq!(at(Step::OfBeat(0.25), 1740.0), 1625.0);
    }

    #[test]
    fn a_step_never_starts_after_the_time_and_never_goes_back() {
        for (_, step) in STEPS {
            let mut last = f64::NEG_INFINITY;
            let mut t = 0.0;
            while t < 12_000.0 {
                let s = at(step, t);
                assert!(s <= t && s >= last, "{step:?} at {t}: {s} after {last}");
                last = s;
                t += 7.0;
            }
        }
    }

    #[test]
    fn notes_crawl_through_a_step_then_rush_to_its_end_without_jumping() {
        let shown = |step: Step, t: f64| shown_time(t, |x| at(step, x));
        let bar = Step::Bars(1);
        assert_eq!(shown(bar, 3000.0), 3000.0);
        let half = shown(bar, 4000.0);
        assert!(half > 3000.0 && half < 3000.0 + 0.2 * 2000.0, "{half}");
        let late = shown(bar, 4980.0);
        assert!(late > 3000.0 + 0.9 * 2000.0 && late <= 4980.0, "{late}");
        for (_, step) in STEPS {
            let mut last = f64::NEG_INFINITY;
            let mut t = 1000.0;
            while t < 12_000.0 {
                let s = shown(step, t);
                assert!(s <= t + 1e-9, "{step:?} at {t}: {s}");
                assert!(s >= last - 1e-9, "{step:?} at {t}: {s} after {last}");
                assert!(
                    last == f64::NEG_INFINITY || s - last < 7.0,
                    "{step:?} jumps at {t}: {last} -> {s}"
                );
                last = s;
                t += 1.0;
            }
        }
    }

    #[test]
    fn the_config_names_round_trip() {
        for i in 0..STEPS.len() {
            assert_eq!(parse(format(i)), i);
        }
        assert_eq!(parse("nonsense"), DEFAULT);
    }
}
