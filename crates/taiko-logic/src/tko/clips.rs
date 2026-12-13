use serde::{Deserialize, Serialize};

use super::gimmick::{FieldProp, NoteProp};
use super::track::Ease;

pub const MAX_CLIPS: usize = 4096;
pub const LANES: u8 = 64;
const MAX_BEATS: f64 = 256.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum When {
    #[default]
    Span,
    Beats {
        #[serde(default = "one")]
        every: f64,
    },
    Notes {
        #[serde(default)]
        notes: Notes,
    },
    Hits {
        #[serde(default)]
        notes: Notes,
    },
    Misses,
}

fn one() -> f64 {
    1.0
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Notes {
    #[default]
    All,
    Dons,
    Kats,
    Big,
}

impl Notes {
    pub const ALL: [Notes; 4] = [Notes::All, Notes::Dons, Notes::Kats, Notes::Big];

    #[inline]
    pub fn label(self) -> &'static str {
        match self {
            Notes::All => "all notes",
            Notes::Dons => "dons",
            Notes::Kats => "kats",
            Notes::Big => "big notes",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Motion {
    #[default]
    Kick,
    Swing,
    Step,
}

impl Motion {
    pub const ALL: [Motion; 3] = [Motion::Kick, Motion::Swing, Motion::Step];

    #[inline]
    pub fn label(self) -> &'static str {
        match self {
            Motion::Kick => "kick",
            Motion::Swing => "swing",
            Motion::Step => "step",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Field(FieldProp),
    /// Whole-playfield shake; `amount` is in virtual units.
    Shake,
    /// Note group index, or `None` for all notes.
    Notes(Option<usize>, NoteProp),
    /// Index into `LANE_SHAPES`; `amount` blends from `0` (straight) to `1`.
    Lane(usize),
    /// Layer clip (`Clip::layer`); repeating clips pulse scale by `amount` percent.
    Layer,
    /// Playfield copy `0..MAX_COPIES` drawn behind the main playfield.
    Copy(usize, CopyProp),
}

pub const MAX_COPIES: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyProp {
    /// Opacity in `0..=1`.
    Show,
    /// Virtual units right and down from the playfield.
    X,
    Y,
    /// Degrees clockwise around screen center.
    Turn,
    /// Scale multiplier where `1` matches the playfield.
    Zoom,
    /// Lane opacity reduction (`0` solid, `1` notes only).
    LaneFade,
}

impl CopyProp {
    pub const ALL: [CopyProp; 6] = [
        CopyProp::Show,
        CopyProp::X,
        CopyProp::Y,
        CopyProp::Turn,
        CopyProp::Zoom,
        CopyProp::LaneFade,
    ];

    #[inline]
    pub fn name(self) -> &'static str {
        match self {
            CopyProp::Show => "show",
            CopyProp::X => "x",
            CopyProp::Y => "y",
            CopyProp::Turn => "turn",
            CopyProp::Zoom => "zoom",
            CopyProp::LaneFade => "lane_fade",
        }
    }

    pub fn default_value(self) -> f64 {
        match self {
            CopyProp::Zoom => 1.0,
            _ => 0.0,
        }
    }

    pub fn range(self) -> (f64, f64) {
        match self {
            CopyProp::Show | CopyProp::LaneFade => (0.0, 1.0),
            CopyProp::X | CopyProp::Y => (-2000.0, 2000.0),
            CopyProp::Turn => (-3600.0, 3600.0),
            CopyProp::Zoom => (0.05, 8.0),
        }
    }

    #[inline]
    pub fn about(self) -> &'static str {
        match self {
            CopyProp::Show => {
                "Shows a copy of the playfield behind it: 0 none, 1 solid. Only the real one is played; the copy just shows the same notes."
            }
            CopyProp::X => {
                "Slides the copy right of the playfield (left below 0), in virtual units."
            }
            CopyProp::Y => {
                "Slides the copy below the playfield (above it below 0), in virtual units."
            }
            CopyProp::Turn => {
                "Turns the copy about the middle of the screen, in degrees: 180 is upside down with the drum on the right."
            }
            CopyProp::Zoom => {
                "How big the copy is: the amount adds to 1, so -0.5 is half the size."
            }
            CopyProp::LaneFade => "How see-through the copy's lane is: 1 leaves only its notes.",
        }
    }
}

pub const MAX_TEXT: usize = 120;
/// Maximum spin speed in degrees per beat.
pub const MAX_SPIN: f64 = 3600.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Show {
    Text { text: String },
    Picture { file: String },
}

/// Position and appearance in 480p screen-height units.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pose {
    /// Horizontal offset from screen center (right positive).
    pub x: f64,
    /// Vertical offset from top of screen (down positive).
    pub y: f64,
    pub size: f64,
    /// Degrees clockwise.
    pub turn: f64,
    /// Opacity in `0..=1`.
    pub alpha: f64,
}

impl Default for Pose {
    fn default() -> Self {
        Pose {
            x: 0.0,
            y: 110.0,
            size: 36.0,
            turn: 0.0,
            alpha: 1.0,
        }
    }
}

impl Pose {
    fn sanitize(&mut self) {
        let num =
            |v: f64, lo: f64, hi: f64, or: f64| if v.is_finite() { v.clamp(lo, hi) } else { or };
        self.x = num(self.x, -4000.0, 4000.0, 0.0);
        self.y = num(self.y, -4000.0, 4000.0, 110.0);
        self.size = num(self.size, 1.0, 4000.0, 36.0);
        self.turn = num(self.turn, -36000.0, 36000.0, 0.0);
        self.alpha = num(self.alpha, 0.0, 1.0, 1.0);
    }

    pub fn lerp(&self, b: &Pose, k: f64) -> Pose {
        let m = |a: f64, b: f64| a + (b - a) * k;
        Pose {
            x: m(self.x, b.x),
            y: m(self.y, b.y),
            size: m(self.size, b.size),
            turn: m(self.turn, b.turn),
            alpha: m(self.alpha, b.alpha),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub show: Show,
    #[serde(default)]
    pub from: Pose,
    /// End pose interpolated via clip easing, or `None` to hold `from`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<Pose>,
    /// RGB tint (`0xRRGGBB`).
    #[serde(default = "white")]
    pub colour: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub behind: bool,
    /// Degrees per beat added to pose turn (`0` disables spin).
    #[serde(default, skip_serializing_if = "no_spin")]
    pub spin: f64,
}

fn no_spin(v: &f64) -> bool {
    *v == 0.0
}

fn white() -> u32 {
    0xffffff
}

impl Default for Layer {
    fn default() -> Self {
        Layer {
            show: Show::Text {
                text: "Text".into(),
            },
            from: Pose::default(),
            to: None,
            colour: white(),
            behind: false,
            spin: 0.0,
        }
    }
}

impl Layer {
    fn sanitize(&mut self) -> bool {
        match &mut self.show {
            Show::Text { text } => {
                let clean: String = text
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(MAX_TEXT)
                    .collect();
                *text = clean;
            }
            Show::Picture { file } => {
                if !safe_name(file) {
                    return false;
                }
            }
        }
        self.from.sanitize();
        if let Some(to) = &mut self.to {
            to.sanitize();
        }
        self.colour &= 0xffffff;
        self.spin = if self.spin.is_finite() {
            self.spin.clamp(-MAX_SPIN, MAX_SPIN)
        } else {
            0.0
        };
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerAt {
    pub pose: Pose,
    /// Size multiplier (`1.0` unscaled).
    pub scale: f64,
    /// Ms elapsed since clip start.
    pub since: f64,
}

/// Lane shape names in `Shapeshift` order.
pub const LANE_SHAPES: [&str; 6] = ["zigzag", "uturn", "spiral", "loop", "elbow", "meadow"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    #[serde(default)]
    pub id: u32,
    #[serde(default)]
    pub lane: u8,
    pub what: String,
    /// `0` for all notes, or 1-based group/copy index (`index + 1`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub group: u16,
    /// Start time in chart ms.
    pub start: f64,
    /// End time in chart ms.
    pub end: f64,
    #[serde(default)]
    pub amount: f64,
    #[serde(default)]
    pub when: When,
    #[serde(default)]
    pub motion: Motion,
    /// Duration in beats for `Kick`, `Swing`, or `Step`.
    #[serde(default = "one")]
    pub length: f64,
    /// Fade-in duration in beats for `When::Span`.
    #[serde(default)]
    pub fade_in: f64,
    /// Fade-out duration in beats for `When::Span`.
    #[serde(default)]
    pub fade_out: f64,
    #[serde(default)]
    pub ease: Ease,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<Box<Layer>>,
}

fn is_zero(v: &u16) -> bool {
    *v == 0
}

impl Clip {
    pub fn new(what: Target, start: f64, end: f64) -> Clip {
        let (what, group) = match what {
            Target::Field(p) => (p.name().to_string(), 0),
            Target::Shake => ("shake".to_string(), 0),
            Target::Lane(k) => (
                format!("lane.{}", LANE_SHAPES[k.min(LANE_SHAPES.len() - 1)]),
                0,
            ),
            Target::Notes(g, p) => (format!("notes.{}", p.name()), g.map_or(0, |g| g as u16 + 1)),
            Target::Layer => ("layer".to_string(), 0),
            Target::Copy(k, p) => (
                format!("copy.{}", p.name()),
                k.min(MAX_COPIES - 1) as u16 + 1,
            ),
        };
        let layer = (what == "layer").then(Box::default);
        Clip {
            id: 0,
            lane: 0,
            what,
            group,
            start,
            end,
            amount: 0.0,
            when: When::Span,
            motion: Motion::Kick,
            length: 1.0,
            fade_in: 0.0,
            fade_out: 0.0,
            ease: Ease::QuadOut,
            keep: false,
            layer,
        }
    }

    #[inline]
    pub fn target(&self) -> Option<Target> {
        if self.what == "layer" {
            return self.layer.is_some().then_some(Target::Layer);
        }
        if self.what == "shake" {
            return Some(Target::Shake);
        }
        if let Some(shape) = self.what.strip_prefix("lane.") {
            return LANE_SHAPES
                .iter()
                .position(|s| *s == shape)
                .map(Target::Lane);
        }
        if let Some(p) = self.what.strip_prefix("copy.") {
            let p = CopyProp::ALL.into_iter().find(|q| q.name() == p)?;
            let k = (self.group as usize).saturating_sub(1).min(MAX_COPIES - 1);
            return Some(Target::Copy(k, p));
        }
        if let Some(p) = self.what.strip_prefix("notes.") {
            let p = NoteProp::ALL.into_iter().find(|q| q.name() == p)?;
            let g = (self.group > 0).then(|| self.group as usize - 1);
            return Some(Target::Notes(g, p));
        }
        FieldProp::ALL
            .into_iter()
            .find(|p| p.name() == self.what)
            .map(Target::Field)
    }

    pub fn is_dynamic(&self) -> bool {
        matches!(self.when, When::Hits { .. } | When::Misses)
    }

    /// Layer state at chart time `t` (ms), or `None` outside the clip or for non-layer clips.
    pub fn layer_at(&self, t: f64, moments: &[f64], beat: impl Fn(f64) -> f64) -> Option<LayerAt> {
        let l = self.layer.as_deref()?;
        if t < self.start || (t > self.end && !self.keep) {
            return None;
        }
        // Keep animation clock advancing past `end` when `keep` is set.
        let since = t - self.start;
        let t = t.min(self.end);
        let b = beat(self.start).max(1.0);
        let (fin, fout) = (self.fade_in * b, self.fade_out * b);
        let mut seen = 1.0f64;
        if fin > 0.0 {
            seen = seen.min((t - self.start) / fin);
        }
        if fout > 0.0 && !self.keep {
            seen = seen.min((self.end - t) / fout);
        }
        let k = self
            .ease
            .apply((t - self.start) / (self.end - self.start).max(1.0));
        let mut pose = match &l.to {
            Some(to) => l.from.lerp(to, k),
            None => l.from,
        };
        if l.spin != 0.0 {
            pose.turn += l.spin * (t - self.start) / b;
        }
        pose.alpha *= seen.clamp(0.0, 1.0);
        let scale = if self.when == When::Span {
            1.0
        } else {
            (1.0 + self.value(t, moments, beat) / 100.0).max(0.0)
        };
        Some(LayerAt { pose, scale, since })
    }

    /// Contribution at chart time `t` (ms) given sorted `moments` and `beat(t)` in ms.
    pub fn value(&self, t: f64, moments: &[f64], beat: impl Fn(f64) -> f64) -> f64 {
        if t < self.start {
            return 0.0;
        }
        let a = self.amount;
        if self.when == When::Span {
            let b = beat(self.start).max(1.0);
            let (fin, fout) = (self.fade_in * b, self.fade_out * b);
            let into = if fin > 0.0 {
                self.ease.apply((t - self.start) / fin)
            } else {
                1.0
            };
            if self.keep && t >= self.end {
                let reached = if fin > 0.0 {
                    self.ease.apply((self.end - self.start) / fin)
                } else {
                    1.0
                };
                return a * reached;
            }
            if t >= self.end {
                return 0.0;
            }
            let out = if fout > 0.0 && !self.keep {
                self.ease.apply((self.end - t) / fout)
            } else {
                1.0
            };
            return a * into.min(out);
        }
        let at = moments.partition_point(|&m| m <= t);
        let Some(k) = at.checked_sub(1) else {
            return 0.0;
        };
        let m = moments[k];
        let len = (self.length * beat(m)).max(1.0);
        let x = (t - m) / len;
        match self.motion {
            Motion::Kick => {
                if x < 1.0 {
                    a * (1.0 - self.ease.apply(x))
                } else {
                    0.0
                }
            }
            Motion::Swing => {
                let side = |k: usize| if k.is_multiple_of(2) { a } else { -a };
                let from = if k == 0 { 0.0 } else { side(k - 1) };
                if t >= self.end {
                    let last = moments.last().copied().unwrap_or(m);
                    let back = ((t - self.end.max(last)) / len).min(1.0);
                    let here =
                        from + (side(k) - from) * self.ease.apply(((self.end - m) / len).min(1.0));
                    return if self.keep {
                        here
                    } else {
                        here * (1.0 - self.ease.apply(back))
                    };
                }
                from + (side(k) - from) * self.ease.apply(x)
            }
            Motion::Step => {
                if t >= self.end && !self.keep {
                    return 0.0;
                }
                a * (k as f64 + self.ease.apply(x.min(1.0)))
            }
        }
    }

    fn sanitize(&mut self) -> bool {
        if !self.start.is_finite() || !self.end.is_finite() || self.target().is_none() {
            return false;
        }
        if self.end < self.start {
            std::mem::swap(&mut self.start, &mut self.end);
        }
        if self.end - self.start < 1.0 {
            return false;
        }
        self.lane = self.lane.min(LANES - 1);
        if let Some(l) = &mut self.layer
            && !l.sanitize()
        {
            return false;
        }
        let num =
            |v: f64, lo: f64, hi: f64, or: f64| if v.is_finite() { v.clamp(lo, hi) } else { or };
        self.length = num(self.length, 1.0 / 64.0, MAX_BEATS, 1.0);
        self.fade_in = num(self.fade_in, 0.0, MAX_BEATS, 0.0);
        self.fade_out = num(self.fade_out, 0.0, MAX_BEATS, 0.0);
        if let When::Beats { every } = &mut self.when {
            *every = num(*every, 1.0 / 16.0, MAX_BEATS, 1.0);
        }
        let span = match self.target() {
            Some(Target::Field(p)) => {
                let (lo, hi) = p.range();
                hi - lo
            }
            Some(Target::Notes(_, p)) => {
                let (lo, hi) = p.range();
                hi - lo
            }
            Some(Target::Lane(_)) => 1.0,
            _ => 400.0,
        };
        let span = if self.motion == Motion::Step {
            span * 64.0
        } else {
            span
        };
        self.amount = num(self.amount, -span, span, 0.0);
        true
    }
}

pub fn sanitize(clips: &mut Vec<Clip>) {
    clips.retain_mut(Clip::sanitize);
    clips.truncate(MAX_CLIPS);
    clips.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.lane.cmp(&b.lane)));
    let mut seen = std::collections::HashSet::new();
    let mut next = clips.iter().map(|c| c.id).max().unwrap_or(0);
    for c in clips.iter_mut() {
        if c.id == 0 || !seen.insert(c.id) {
            next += 1;
            c.id = next;
            seen.insert(next);
        }
    }
}

/// Generates up to `cap` timestamps spaced by `every` beats (`beat(t)` ms) in `start..end`.
pub fn beat_moments(
    start: f64,
    end: f64,
    every: f64,
    beat: impl Fn(f64) -> f64,
    cap: usize,
) -> Vec<f64> {
    let mut out = Vec::new();
    let mut t = start;
    while t < end && out.len() < cap {
        out.push(t);
        t += (every * beat(t)).max(1.0);
    }
    out
}

/// True for non-empty relative filenames with only normal path components.
pub fn safe_name(name: &str) -> bool {
    let p = std::path::Path::new(name);
    !name.is_empty()
        && !p.is_absolute()
        && p.components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BEAT: f64 = 500.0;

    fn beat(_: f64) -> f64 {
        BEAT
    }

    fn clip(when: When, motion: Motion) -> Clip {
        Clip {
            amount: 1.0,
            when,
            motion,
            length: 1.0,
            ease: Ease::Linear,
            ..Clip::new(Target::Field(FieldProp::Zoom), 1000.0, 5000.0)
        }
    }

    fn text_layer(start: f64, end: f64) -> Clip {
        let mut c = Clip {
            ease: Ease::Linear,
            fade_in: 2.0,
            fade_out: 2.0,
            ..Clip::new(Target::Layer, start, end)
        };
        let l = c.layer.as_deref_mut().unwrap();
        l.to = Some(Pose { x: 100.0, ..l.from });
        c
    }

    #[test]
    fn a_layer_fades_in_moves_to_its_end_pose_and_goes() {
        let c = text_layer(1000.0, 5000.0);
        assert_eq!(c.target(), Some(Target::Layer));
        let at = |t| c.layer_at(t, &[], beat);
        assert!(at(999.0).is_none());
        assert!(at(5001.0).is_none(), "gone after its end");
        let a = at(1500.0).unwrap();
        assert!((a.pose.alpha - 0.5).abs() < 1e-9, "half way in");
        let mid = at(3000.0).unwrap();
        assert_eq!(mid.pose.alpha, 1.0);
        assert!((mid.pose.x - 50.0).abs() < 1e-9, "half way to its end pose");
        assert_eq!(mid.scale, 1.0, "a layer that stays doesn't pulse");
        let kept = Clip {
            keep: true,
            ..c.clone()
        };
        let after = kept.layer_at(9000.0, &[], beat).unwrap();
        assert_eq!((after.pose.x, after.pose.alpha), (100.0, 1.0));
        let pulse = Clip {
            amount: 20.0,
            when: When::Beats { every: 1.0 },
            motion: Motion::Kick,
            fade_in: 0.0,
            ..c
        };
        let moments = [1000.0, 1500.0];
        let p = pulse.layer_at(1000.0, &moments, beat).unwrap();
        assert!((p.scale - 1.2).abs() < 1e-9);
        assert!(
            clip(When::Span, Motion::Kick)
                .layer_at(3000.0, &[], beat)
                .is_none()
        );
    }

    #[test]
    fn a_spinning_layer_keeps_turning_by_its_spin_each_beat() {
        let mut c = text_layer(1000.0, 9000.0);
        let l = c.layer.as_deref_mut().unwrap();
        l.to = None;
        l.from.turn = 10.0;
        l.spin = 90.0;
        let turn = |t| c.layer_at(t, &[], beat).unwrap().pose.turn;
        assert_eq!(turn(1000.0), 10.0);
        assert!((turn(1000.0 + BEAT) - 100.0).abs() < 1e-9);
        assert!(
            (turn(1000.0 + 4.0 * BEAT) - 370.0).abs() < 1e-9,
            "past a whole turn"
        );
        let json = serde_json::to_string(&c).unwrap();
        assert!(json.contains("\"spin\":90"));
        c.layer.as_deref_mut().unwrap().spin = 0.0;
        assert!(!serde_json::to_string(&c).unwrap().contains("spin"));
        c.layer.as_deref_mut().unwrap().spin = f64::INFINITY;
        let mut list = vec![c];
        sanitize(&mut list);
        assert_eq!(list[0].layer.as_deref().unwrap().spin, 0.0);
    }

    #[test]
    fn layers_are_saved_and_what_a_file_says_is_made_safe() {
        let mut c = text_layer(0.0, 2000.0);
        let json = serde_json::to_string(&c).unwrap();
        assert!(json.contains("\"what\":\"layer\""));
        assert!(json.contains("\"kind\":\"text\""));
        let back: Clip = serde_json::from_str(&json).unwrap();
        assert_eq!(back, c);
        let l = c.layer.as_deref_mut().unwrap();
        l.show = Show::Text {
            text: format!("a\nb{}", "x".repeat(500)),
        };
        l.from.alpha = 7.0;
        l.from.size = f64::NAN;
        l.colour = 0xff123456;
        let mut list = vec![c.clone()];
        sanitize(&mut list);
        let l = list[0].layer.as_deref().unwrap();
        match &l.show {
            Show::Text { text } => {
                assert!(text.starts_with("ab"));
                assert_eq!(text.chars().count(), MAX_TEXT);
            }
            Show::Picture { .. } => panic!(),
        }
        assert_eq!((l.from.alpha, l.from.size, l.colour), (1.0, 36.0, 0x123456));
        let mut bad = c.clone();
        bad.layer.as_deref_mut().unwrap().show = Show::Picture {
            file: "../../secret.png".into(),
        };
        let mut bare = c;
        bare.layer = None;
        let mut list = vec![bad, bare];
        sanitize(&mut list);
        assert!(list.is_empty());
    }

    #[test]
    fn a_span_fades_in_holds_and_fades_out() {
        let c = Clip {
            fade_in: 2.0,
            fade_out: 2.0,
            ..clip(When::Span, Motion::Kick)
        };
        let v = |t| c.value(t, &[], beat);
        assert_eq!(v(500.0), 0.0);
        assert!((v(1500.0) - 0.5).abs() < 1e-9, "half way in");
        assert_eq!(v(3000.0), 1.0);
        assert!((v(4500.0) - 0.5).abs() < 1e-9, "half way out");
        assert_eq!(v(5000.0), 0.0);
        let kept = Clip {
            keep: true,
            ..c.clone()
        };
        assert_eq!(kept.value(9000.0, &[], beat), 1.0, "kept after its end");
    }

    #[test]
    fn every_second_beat_kicks_and_settles() {
        let c = clip(When::Beats { every: 2.0 }, Motion::Kick);
        let m = beat_moments(c.start, c.end, 2.0, beat, 100);
        assert_eq!(m, [1000.0, 2000.0, 3000.0, 4000.0]);
        assert_eq!(c.value(1000.0, &m, beat), 1.0);
        assert!((c.value(1250.0, &m, beat) - 0.5).abs() < 1e-9);
        assert_eq!(c.value(1600.0, &m, beat), 0.0, "settled before the next");
        assert_eq!(c.value(2000.0, &m, beat), 1.0);
        assert_eq!(c.value(900.0, &m, beat), 0.0, "not before it starts");
    }

    #[test]
    fn a_swing_goes_from_side_to_side_and_a_step_keeps_going() {
        let s = clip(When::Beats { every: 1.0 }, Motion::Swing);
        let m = beat_moments(s.start, s.end, 1.0, beat, 100);
        assert!((s.value(1250.0, &m, beat) - 0.5).abs() < 1e-9);
        assert_eq!(s.value(1500.0, &m, beat), 1.0, "out to one side");
        assert!(s.value(1750.0, &m, beat).abs() < 1e-9, "through the middle");
        assert_eq!(s.value(2000.0, &m, beat), -1.0, "then the other");
        assert_eq!(s.value(2500.0, &m, beat), 1.0);
        assert!(
            s.value(9000.0, &m, beat).abs() < 1e-9,
            "and back to it after"
        );
        let st = Clip {
            amount: 90.0,
            what: "rotation".into(),
            ..clip(When::Beats { every: 4.0 }, Motion::Step)
        };
        let m = beat_moments(st.start, st.end, 4.0, beat, 100);
        assert_eq!(m, [1000.0, 3000.0]);
        assert_eq!(st.value(2000.0, &m, beat), 90.0);
        assert_eq!(st.value(3250.0, &m, beat), 135.0);
        assert_eq!(st.value(4000.0, &m, beat), 180.0);
        assert_eq!(st.value(6000.0, &m, beat), 0.0, "gone after the clip");
    }

    #[test]
    fn targets_are_read_and_unknown_ones_dropped() {
        assert_eq!(
            Clip::new(Target::Notes(Some(2), NoteProp::Dy), 0.0, 1.0).target(),
            Some(Target::Notes(Some(2), NoteProp::Dy))
        );
        assert_eq!(
            Clip::new(Target::Notes(None, NoteProp::Hidden), 0.0, 1.0).target(),
            Some(Target::Notes(None, NoteProp::Hidden))
        );
        let mut clips = vec![
            Clip::new(Target::Shake, 2000.0, 1000.0),
            Clip {
                what: "evil".into(),
                ..Clip::new(Target::Shake, 0.0, 1000.0)
            },
            Clip {
                amount: f64::NAN,
                length: 1e9,
                lane: 200,
                ..Clip::new(Target::Field(FieldProp::Zoom), 0.0, 500.0)
            },
            Clip::new(Target::Field(FieldProp::Zoom), 300.0, 300.5),
        ];
        sanitize(&mut clips);
        assert_eq!(
            clips.len(),
            2,
            "the unknown and the zero-length are dropped"
        );
        assert_eq!((clips[0].start, clips[0].amount), (0.0, 0.0));
        assert_eq!(clips[0].length, MAX_BEATS);
        assert_eq!(clips[0].lane, LANES - 1);
        assert_eq!(
            (clips[1].start, clips[1].end),
            (1000.0, 2000.0),
            "turned the right way"
        );
        assert_ne!(clips[0].id, clips[1].id);
        assert!(clips.iter().all(|c| c.id > 0));
    }

    #[test]
    fn clips_round_trip_through_json() {
        let c = Clip {
            id: 4,
            lane: 2,
            when: When::Hits { notes: Notes::Kats },
            motion: Motion::Swing,
            keep: true,
            ..clip(When::Span, Motion::Kick)
        };
        let text = serde_json::to_string(&c).unwrap();
        assert_eq!(serde_json::from_str::<Clip>(&text).unwrap(), c);
        let short: Clip =
            serde_json::from_str(r#"{"what":"zoom","start":0,"end":1000,"when":{"kind":"beats"}}"#)
                .unwrap();
        assert_eq!(short.when, When::Beats { every: 1.0 });
        assert_eq!(short.length, 1.0);
    }
}
