use super::clips::Clip;
use super::effects::{self, Combine, FieldParam, NoteParam, Param, Stage, Unit};
use super::graph::Graph;
use super::path::NotePath;
use super::track::{Key, Track};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MAX_GROUPS: usize = 256;
pub const MAX_SLICES: usize = 12;
pub const MAX_GROUPED_NOTES: usize = 200_000;
pub const MAX_NAME: usize = 64;
pub const MAX_MARKS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldProp {
    /// Virtual units right.
    X,
    /// Virtual units down.
    Y,
    /// Degrees clockwise around the hit target.
    Rotation,
    Zoom,
    Scroll,
    StretchX,
    StretchY,
    /// `0` normal, `1` mirrored left-to-right.
    Flip,
    Flash,
    Vignette,
    Wash,
    /// Hue in degrees.
    WashHue,
    Glitch,
    /// Chromatic aberration offset in virtual units.
    Chroma,
    Fade,
    LaneFade,
    Blackout,
    Backdrop,
    Echo,
    EchoX,
    EchoY,
    EchoRot,
    EchoZoom,
    /// Opacity retained per echo step (`0..=1`).
    EchoFade,
    Kaleido,
    /// Vertical slice count (`< 2` keeps playfield whole).
    Slices,
    /// Alternating vertical slice offset in virtual units.
    SliceY,
    /// Horizontal slice spread in virtual units.
    SliceX,
    /// Hit target offset along the lane in virtual units.
    Drum,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropGroup {
    Move,
    Look,
    Clones,
}

impl PropGroup {
    pub const ALL: [PropGroup; 3] = [PropGroup::Move, PropGroup::Look, PropGroup::Clones];

    #[inline]
    pub fn label(self) -> &'static str {
        match self {
            PropGroup::Move => "Move",
            PropGroup::Look => "Look",
            PropGroup::Clones => "Clones",
        }
    }
}

impl FieldProp {
    pub const ALL: [FieldProp; 29] = [
        FieldProp::X,
        FieldProp::Y,
        FieldProp::Rotation,
        FieldProp::Zoom,
        FieldProp::Scroll,
        FieldProp::StretchX,
        FieldProp::StretchY,
        FieldProp::Flip,
        FieldProp::Flash,
        FieldProp::Vignette,
        FieldProp::Wash,
        FieldProp::WashHue,
        FieldProp::Glitch,
        FieldProp::Chroma,
        FieldProp::Fade,
        FieldProp::LaneFade,
        FieldProp::Blackout,
        FieldProp::Backdrop,
        FieldProp::Echo,
        FieldProp::EchoX,
        FieldProp::EchoY,
        FieldProp::EchoRot,
        FieldProp::EchoZoom,
        FieldProp::EchoFade,
        FieldProp::Kaleido,
        FieldProp::Slices,
        FieldProp::SliceY,
        FieldProp::SliceX,
        FieldProp::Drum,
    ];

    pub const COUNT: usize = Self::ALL.len();

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    #[inline]
    pub const fn spec(self) -> &'static FieldParam {
        &effects::FIELD_PARAMS[self as usize]
    }

    #[inline]
    pub const fn param(self) -> &'static Param {
        &self.spec().param
    }

    #[inline]
    pub fn from_name(name: &str) -> Option<FieldProp> {
        effects::field_prop_by_name(name)
    }

    #[inline]
    pub const fn calm(self) -> f64 {
        self.spec().calm
    }

    #[inline]
    pub const fn name(self) -> &'static str {
        self.spec().param.name
    }

    #[inline]
    pub const fn group(self) -> PropGroup {
        self.spec().group
    }

    #[inline]
    pub const fn stage(self) -> Stage {
        self.spec().stage
    }

    #[inline]
    pub const fn unit(self) -> Unit {
        self.spec().param.unit
    }

    #[inline]
    pub const fn about(self) -> &'static str {
        self.spec().about
    }

    #[inline]
    pub const fn default_value(self) -> f64 {
        self.spec().param.default
    }

    #[inline]
    pub const fn range(self) -> (f64, f64) {
        self.spec().param.range()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteProp {
    Dx,
    Dy,
    Scale,
    Opacity,
    /// Values `>= 0.5` hide the note visually.
    Hidden,
    /// Degrees rotated around the drum.
    Swirl,
    StretchX,
    StretchY,
    /// Blend in `0..=1` toward `TintHue` (degrees).
    Tint,
    TintHue,
}

impl NoteProp {
    pub const ALL: [NoteProp; 10] = [
        NoteProp::Dx,
        NoteProp::Dy,
        NoteProp::Scale,
        NoteProp::Opacity,
        NoteProp::Hidden,
        NoteProp::Swirl,
        NoteProp::StretchX,
        NoteProp::StretchY,
        NoteProp::Tint,
        NoteProp::TintHue,
    ];

    pub const COUNT: usize = Self::ALL.len();

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    #[inline]
    pub const fn spec(self) -> &'static NoteParam {
        &effects::NOTE_PARAMS[self as usize]
    }

    #[inline]
    pub const fn param(self) -> &'static Param {
        &self.spec().param
    }

    #[inline]
    pub fn from_name(name: &str) -> Option<NoteProp> {
        effects::note_prop_by_name(name)
    }

    #[inline]
    pub const fn name(self) -> &'static str {
        self.spec().param.name
    }

    #[inline]
    pub const fn unit(self) -> Unit {
        self.spec().param.unit
    }

    #[inline]
    pub const fn about(self) -> &'static str {
        self.spec().about
    }

    #[inline]
    pub const fn default_value(self) -> f64 {
        self.spec().param.default
    }

    pub fn before(self, song: f64, near: f64) -> f64 {
        let v = match self.spec().combine {
            Combine::Add => song + near,
            Combine::Mul => song * near,
            Combine::Max => song.max(near),
            Combine::Replace => near,
        };
        self.param().clamp(v)
    }

    #[inline]
    pub const fn range(self) -> (f64, f64) {
        self.spec().param.range()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Group {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub notes: Vec<f64>,
    #[serde(default)]
    pub tracks: BTreeMap<String, Track>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<NotePath>,
    /// Tracks keyed by beats before each note's hit (`0` = hit, negative = after).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub before: BTreeMap<String, Track>,
    #[serde(default, skip_serializing_if = "ShowAs::is_true")]
    pub show: ShowAs,
}

/// Visual-only note color/size mask that reveals over [`REVEAL_BEATS`] (ignored on rolls/swells).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ShowAs {
    #[serde(default, skip_serializing_if = "ShowColour::is_same")]
    pub colour: ShowColour,
    #[serde(default, skip_serializing_if = "ShowSize::is_same")]
    pub size: ShowSize,
    /// Beats before hit when reveal completes (`0` = at hit).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub reveal: f64,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// Reveal transition duration in beats.
pub const REVEAL_BEATS: f64 = 0.25;

impl ShowAs {
    pub fn is_true(&self) -> bool {
        self.colour.is_same() && self.size.is_same()
    }

    /// Returns `(colour_kat, size_big)` overrides, each `Some` only when it differs from the note.
    pub fn lie(&self, kat: bool, big: bool) -> (Option<bool>, Option<bool>) {
        let colour = match self.colour {
            ShowColour::Same | ShowColour::Unknown => None,
            ShowColour::Don => Some(false),
            ShowColour::Kat => Some(true),
            ShowColour::Swap => Some(!kat),
        };
        let size = match self.size {
            ShowSize::Same | ShowSize::Unknown => None,
            ShowSize::Small => Some(false),
            ShowSize::Big => Some(true),
            ShowSize::Swap => Some(!big),
        };
        (colour.filter(|&c| c != kat), size.filter(|&b| b != big))
    }

    /// Reveal progress in `0..=1` at `near` beats before hit (`0` = lie, `1` = truth).
    pub fn truth(&self, near: f64) -> f32 {
        ((self.reveal + REVEAL_BEATS - near) / REVEAL_BEATS).clamp(0.0, 1.0) as f32
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShowColour {
    #[default]
    Same,
    Don,
    Kat,
    Swap,
    /// Unrecognized value from newer files; normalized to `Same` by `sanitize`.
    #[serde(other)]
    Unknown,
}

impl ShowColour {
    pub const ALL: [ShowColour; 4] = [Self::Same, Self::Don, Self::Kat, Self::Swap];

    fn is_same(&self) -> bool {
        matches!(self, Self::Same | Self::Unknown)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShowSize {
    #[default]
    Same,
    Small,
    Big,
    Swap,
    /// Unrecognized value from newer files; normalized to `Same` by `sanitize`.
    #[serde(other)]
    Unknown,
}

impl ShowSize {
    pub const ALL: [ShowSize; 4] = [Self::Same, Self::Small, Self::Big, Self::Swap];

    fn is_same(&self) -> bool {
        matches!(self, Self::Same | Self::Unknown)
    }
}

impl Group {
    pub fn track(&self, p: NoteProp) -> Option<&Track> {
        self.tracks.get(p.name())
    }

    pub fn track_mut(&mut self, p: NoteProp) -> &mut Track {
        self.tracks.entry(p.name().to_string()).or_default()
    }

    pub fn before_track(&self, p: NoteProp) -> Option<&Track> {
        self.before.get(p.name())
    }
}

/// Allowed `(before, after)` beat range for `Group::before` keys.
pub const BEFORE_BEATS: (f64, f64) = (32.0, 4.0);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    #[serde(default)]
    pub name: String,
    /// Chart time in ms.
    pub time: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Gimmick {
    #[serde(default)]
    pub field: BTreeMap<String, Track>,
    #[serde(default)]
    pub groups: Vec<Group>,
    /// Ascending by `time`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<Mark>,
    #[serde(default, skip_serializing_if = "Graph::is_empty")]
    pub graph: Graph,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clips: Vec<Clip>,
    /// Global scroll multiplier track in chart ms; empty uses chart timing.
    #[serde(default, skip_serializing_if = "Track::is_empty")]
    pub scroll: Track,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fakes: Vec<FakeNote>,
    /// Chart timestamps (ms, ascending) drawn over effects and exempt from all-notes clips.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub above: Vec<f64>,
    /// Non-serialized motion data built by foreign chart readers (e.g. TJA).
    #[serde(skip)]
    pub motion: Motion,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Motion {
    /// When true, timestamps use the map clock rather than `OSU_TIMING_MS`-shifted chart times.
    pub map_clock: bool,
    /// Ascending by `t`.
    pub notes: Vec<NoteMotion>,
    /// `(time, velocity)` pairs ascending by time; negative velocity enters from the left.
    pub barlines: Vec<(f64, f64)>,
    /// `(time, unit_dir)` pairs ascending by time for off-lane barline directions.
    pub barline_dirs: Vec<(f64, [f64; 2])>,
    /// Ascending barline timestamps using `NoteMotion::timed` semantics.
    pub timed_barlines: Vec<f64>,
    /// Hit-target offset in virtual units right/down (e.g. TJA `#JPOSSCROLL`).
    pub judge_x: Track,
    pub judge_y: Track,
    /// `(time, text)` pairs ascending; an empty string clears the active lyric.
    pub lyrics: Vec<(f64, String)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteMotion {
    pub t: f64,
    /// Visual velocity in osu!px/ms; negative enters from the left.
    pub velocity: f64,
    /// Ms before hit when note becomes visible (`INFINITY` = always).
    pub show: f64,
    /// Ms before hit when note begins moving (`INFINITY` = always). Rolls and balloons always move.
    pub wait: f64,
    pub hide_long: bool,
    /// Unit vector `[dx, dy]` from drum for off-lane approach; `velocity` scales speed along it.
    pub dir: Option<[f64; 2]>,
    /// Scroll by own time, ignoring shared `Gimmick::scroll` (preserves `#NMSCROLL`/`#BMSCROLL` per note).
    pub timed: bool,
}

impl NoteMotion {
    pub fn moving(t: f64, velocity: f64) -> NoteMotion {
        NoteMotion {
            t,
            velocity,
            show: f64::INFINITY,
            wait: f64::INFINITY,
            hide_long: false,
            dir: None,
            timed: false,
        }
    }
}

const SAME_MS: f64 = 0.5;

fn at_time<T>(list: &[T], t: f64, time_of: impl Fn(&T) -> f64) -> Option<&T> {
    let i = list.partition_point(|x| time_of(x) < t - SAME_MS);
    list.get(i).filter(|x| (time_of(x) - t).abs() <= SAME_MS)
}

impl Motion {
    pub fn is_empty(&self) -> bool {
        self.notes.is_empty()
            && self.barlines.is_empty()
            && self.barline_dirs.is_empty()
            && self.timed_barlines.is_empty()
            && self.judge_x.is_empty()
            && self.judge_y.is_empty()
            && self.lyrics.is_empty()
    }

    pub fn barline_dir(&self, t: f64) -> Option<[f64; 2]> {
        at_time(&self.barline_dirs, t, |b| b.0).map(|b| b.1)
    }

    pub fn barline_timed(&self, t: f64) -> bool {
        at_time(&self.timed_barlines, t, |&b| b).is_some()
    }

    pub fn judge_at(&self, t: f64) -> (f64, f64) {
        (self.judge_x.value(t, 0.0), self.judge_y.value(t, 0.0))
    }

    pub fn lyric_at(&self, t: f64) -> Option<&str> {
        let i = self.lyrics.partition_point(|l| l.0 <= t);
        let line = self.lyrics.get(i.checked_sub(1)?)?.1.as_str();
        (!line.is_empty()).then_some(line)
    }

    pub fn note_at(&self, t: f64) -> Option<&NoteMotion> {
        at_time(&self.notes, t, |n| n.t)
    }

    /// Applies motion velocities to `map`, where `shift` is map time minus gimmick time.
    pub fn apply(&self, map: &mut crate::beatmap::Beatmap, shift: f64) {
        if self.is_empty() {
            return;
        }
        for n in &mut map.notes {
            if let Some(m) = self.note_at(n.time - shift) {
                n.velocity = m.velocity;
            }
        }
        for b in &mut map.barlines {
            if let Some(&(_, v)) = at_time(&self.barlines, b.time - shift, |b| b.0) {
                b.velocity = v;
            }
        }
    }
}

pub const MAX_FAKES: usize = 20_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FakeNote {
    /// Chart time in ms.
    pub t: f64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub kat: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub big: bool,
    /// Explicit 1-based group (`Some(0)` = ungrouped, `None` = match by timestamp).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<u16>,
}

impl Gimmick {
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.field.values().all(Track::is_empty)
            && self.groups.iter().all(|g| {
                g.tracks.values().all(Track::is_empty)
                    && g.before.values().all(Track::is_empty)
                    && g.path.is_none()
                    && g.show.is_true()
            })
            && self.graph.is_empty()
            && self.marks.is_empty()
            && self.clips.is_empty()
            && self.scroll.is_empty()
            && self.fakes.is_empty()
            && self.above.is_empty()
            && self.motion.is_empty()
    }

    pub fn is_above(&self, t: f64) -> bool {
        let at = self.above.partition_point(|&n| n < t - 0.5);
        self.above.get(at).is_some_and(|&n| (n - t).abs() <= 0.5)
    }

    pub fn field_track(&self, p: FieldProp) -> Option<&Track> {
        self.field.get(p.name())
    }

    pub fn field_track_mut(&mut self, p: FieldProp) -> &mut Track {
        self.field.entry(p.name().to_string()).or_default()
    }

    pub fn key_field(&mut self, p: FieldProp, key: Key) {
        let (lo, hi) = p.range();
        let key = Key {
            v: key.v.clamp(lo, hi),
            ..key
        };
        self.field_track_mut(p).set(key);
    }

    pub fn key_note(&mut self, group: usize, p: NoteProp, key: Key) {
        let (lo, hi) = p.range();
        let key = Key {
            v: key.v.clamp(lo, hi),
            ..key
        };
        if let Some(g) = self.groups.get_mut(group) {
            g.track_mut(p).set(key);
        }
    }

    pub fn sanitize(&mut self) {
        self.groups.truncate(MAX_GROUPS);
        let mut budget = MAX_GROUPED_NOTES;
        for g in &mut self.groups {
            g.name.truncate(
                g.name
                    .char_indices()
                    .nth(MAX_NAME)
                    .map_or(g.name.len(), |(i, _)| i),
            );
            g.notes.retain(|t| t.is_finite());
            g.notes.sort_by(f64::total_cmp);
            g.notes.dedup();
            g.notes.truncate(budget);
            budget -= g.notes.len();
            g.tracks.retain(|k, _| NoteProp::from_name(k).is_some());
            for (name, t) in g.tracks.iter_mut() {
                t.sanitize();
                if let Some(p) = NoteProp::from_name(name) {
                    let (lo, hi) = p.range();
                    t.keys.iter_mut().for_each(|k| k.v = k.v.clamp(lo, hi));
                }
            }
            g.tracks.retain(|_, t| !t.is_empty());
            g.before.retain(|k, _| NoteProp::from_name(k).is_some());
            for (name, t) in g.before.iter_mut() {
                t.sanitize();
                let (far, after) = BEFORE_BEATS;
                t.keys.retain(|k| (-after..=far).contains(&k.t));
                if let Some(p) = NoteProp::from_name(name) {
                    let (lo, hi) = p.range();
                    t.keys.iter_mut().for_each(|k| k.v = k.v.clamp(lo, hi));
                }
            }
            g.before.retain(|_, t| !t.is_empty());
            if let Some(p) = &mut g.path {
                p.sanitize();
            }
            if g.show.colour == ShowColour::Unknown {
                g.show.colour = ShowColour::Same;
            }
            if g.show.size == ShowSize::Unknown {
                g.show.size = ShowSize::Same;
            }
            g.show.reveal = if g.show.reveal.is_finite() {
                g.show.reveal.clamp(0.0, BEFORE_BEATS.0)
            } else {
                0.0
            };
        }
        self.field.retain(|k, _| FieldProp::from_name(k).is_some());
        for (name, t) in self.field.iter_mut() {
            t.sanitize();
            if let Some(p) = FieldProp::from_name(name) {
                let (lo, hi) = p.range();
                t.keys.iter_mut().for_each(|k| k.v = k.v.clamp(lo, hi));
            }
        }
        self.field.retain(|_, t| !t.is_empty());
        self.above.retain(|t| t.is_finite());
        self.above.sort_by(f64::total_cmp);
        self.above.dedup();
        self.above.truncate(MAX_GROUPED_NOTES);
        self.marks.retain(|m| m.time.is_finite());
        self.marks.sort_by(|a, b| a.time.total_cmp(&b.time));
        self.marks.truncate(MAX_MARKS);
        for m in &mut self.marks {
            m.name.truncate(
                m.name
                    .char_indices()
                    .nth(MAX_NAME)
                    .map_or(m.name.len(), |(i, _)| i),
            );
        }
        let groups = self.groups.len();
        self.graph.sanitize(groups);
        super::clips::sanitize(&mut self.clips);
        super::scroll::sanitize(&mut self.scroll);
        self.fakes.retain(|f| f.t.is_finite());
        // Do not dedup: multiple fakes may intentionally share the same ms.
        self.fakes
            .sort_by(|a, b| a.t.total_cmp(&b.t).then(a.kat.cmp(&b.kat)));
        self.fakes.truncate(MAX_FAKES);
        // Copy clips store copy index in `group`, not note group index.
        self.clips
            .retain(|c| c.what.starts_with("copy.") || (c.group as usize) <= groups);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lie_is_only_told_where_it_changes_something() {
        let swap = ShowAs {
            colour: ShowColour::Swap,
            size: ShowSize::Big,
            reveal: 1.0,
        };
        assert_eq!(swap.lie(false, false), (Some(true), Some(true)));
        assert_eq!(swap.lie(true, true), (Some(false), None));
        let dons = ShowAs {
            colour: ShowColour::Don,
            ..ShowAs::default()
        };
        assert_eq!(dons.lie(false, true), (None, None));
        assert!(ShowAs::default().is_true());
        assert_eq!(swap.truth(2.0), 0.0);
        assert_eq!(swap.truth(1.25), 0.0);
        assert!((swap.truth(1.125) - 0.5).abs() < 1e-6);
        assert_eq!(swap.truth(1.0), 1.0);
        assert_eq!(swap.truth(-1.0), 1.0);
    }

    #[test]
    fn an_unknown_lie_reads_as_none_and_a_wild_reveal_is_held() {
        let json =
            r#"{"groups":[{"notes":[1],"show":{"colour":"rainbow","size":"small","reveal":1e9}}]}"#;
        let mut g: Gimmick = serde_json::from_str(json).unwrap();
        g.sanitize();
        let show = g.groups[0].show;
        assert_eq!(show.colour, ShowColour::Same);
        assert_eq!(show.size, ShowSize::Small);
        assert_eq!(show.reveal, BEFORE_BEATS.0);
        let back = serde_json::to_string(&g.groups[0]).unwrap();
        assert!(
            back.contains(r#""show":{"size":"small","reveal":32.0}"#),
            "{back}"
        );
        g.groups[0].show = ShowAs::default();
        assert!(
            !serde_json::to_string(&g.groups[0])
                .unwrap()
                .contains("show")
        );
    }
    use crate::tko::track::Ease;

    fn key(t: f64, v: f64) -> Key {
        Key {
            t,
            v,
            ease: Ease::Linear,
        }
    }

    #[test]
    fn keys_are_held_inside_what_a_property_allows() {
        let mut g = Gimmick::default();
        g.key_field(FieldProp::Zoom, key(0.0, 100.0));
        g.key_field(FieldProp::Zoom, key(1000.0, -3.0));
        let z = g.field_track(FieldProp::Zoom).unwrap();
        assert_eq!((z.keys[0].v, z.keys[1].v), (8.0, 0.05));
        assert!(!g.is_empty());
    }

    #[test]
    fn sanitizing_drops_what_a_file_should_not_carry() {
        let mut g = Gimmick::default();
        g.groups.push(Group {
            name: "x".repeat(500),
            notes: vec![300.0, f64::NAN, 100.0, 100.0],
            tracks: BTreeMap::from([
                (
                    "dx".to_string(),
                    Track {
                        keys: vec![key(0.0, 99999.0)],
                    },
                ),
                (
                    "evil".to_string(),
                    Track {
                        keys: vec![key(0.0, 1.0)],
                    },
                ),
                ("dy".to_string(), Track::default()),
            ]),
            ..Group::default()
        });
        g.field.insert(
            "unknown".into(),
            Track {
                keys: vec![key(0.0, 1.0)],
            },
        );
        g.sanitize();
        assert_eq!(g.groups[0].name.chars().count(), MAX_NAME);
        assert_eq!(g.groups[0].notes, [100.0, 300.0]);
        assert_eq!(g.groups[0].tracks.len(), 1);
        assert_eq!(g.groups[0].track(NoteProp::Dx).unwrap().keys[0].v, 1000.0);
        assert!(g.field.is_empty());
    }

    #[test]
    fn the_caps_hold() {
        let mut g = Gimmick::default();
        for _ in 0..MAX_GROUPS + 10 {
            g.groups.push(Group::default());
        }
        g.sanitize();
        assert_eq!(g.groups.len(), MAX_GROUPS);
    }

    #[test]
    fn a_gimmick_round_trips_through_json_and_tolerates_missing_parts() {
        let mut g = Gimmick::default();
        g.key_field(FieldProp::Rotation, key(1000.0, 90.0));
        g.groups.push(Group {
            name: "a".into(),
            notes: vec![1000.0, 2000.0],
            ..Group::default()
        });
        g.key_note(0, NoteProp::Opacity, key(0.0, 0.5));
        let text = serde_json::to_string(&g).unwrap();
        assert_eq!(serde_json::from_str::<Gimmick>(&text).unwrap(), g);
        assert_eq!(
            serde_json::from_str::<Gimmick>("{}").unwrap(),
            Gimmick::default()
        );
    }
}
