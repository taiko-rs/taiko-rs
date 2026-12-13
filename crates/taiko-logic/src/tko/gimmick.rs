use super::clips::Clip;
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
    /// Multiplier applied to deviation from default when Reduce Effects is enabled.
    pub fn calm(self) -> f64 {
        match self {
            FieldProp::Flash | FieldProp::Glitch | FieldProp::Chroma => 0.25,
            FieldProp::X
            | FieldProp::Y
            | FieldProp::Rotation
            | FieldProp::Zoom
            | FieldProp::StretchX
            | FieldProp::StretchY
            | FieldProp::Blackout
            | FieldProp::EchoRot
            | FieldProp::SliceY
            | FieldProp::SliceX => 0.5,
            _ => 1.0,
        }
    }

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

    pub fn name(self) -> &'static str {
        match self {
            FieldProp::X => "x",
            FieldProp::Y => "y",
            FieldProp::Rotation => "rotation",
            FieldProp::Zoom => "zoom",
            FieldProp::Scroll => "scroll",
            FieldProp::StretchX => "stretch_x",
            FieldProp::StretchY => "stretch_y",
            FieldProp::Flip => "flip",
            FieldProp::Flash => "flash",
            FieldProp::Vignette => "vignette",
            FieldProp::Wash => "wash",
            FieldProp::WashHue => "wash_hue",
            FieldProp::Glitch => "glitch",
            FieldProp::Chroma => "chroma",
            FieldProp::Fade => "fade",
            FieldProp::LaneFade => "lane_fade",
            FieldProp::Blackout => "blackout",
            FieldProp::Backdrop => "backdrop",
            FieldProp::Echo => "echo",
            FieldProp::EchoX => "echo_x",
            FieldProp::EchoY => "echo_y",
            FieldProp::EchoRot => "echo_rot",
            FieldProp::EchoZoom => "echo_zoom",
            FieldProp::EchoFade => "echo_fade",
            FieldProp::Kaleido => "kaleido",
            FieldProp::Slices => "slices",
            FieldProp::SliceY => "slice_y",
            FieldProp::SliceX => "slice_x",
            FieldProp::Drum => "drum",
        }
    }

    pub fn group(self) -> PropGroup {
        match self {
            FieldProp::X
            | FieldProp::Y
            | FieldProp::Rotation
            | FieldProp::Zoom
            | FieldProp::Scroll
            | FieldProp::StretchX
            | FieldProp::StretchY
            | FieldProp::Flip
            | FieldProp::Drum => PropGroup::Move,
            FieldProp::Flash
            | FieldProp::Vignette
            | FieldProp::Wash
            | FieldProp::WashHue
            | FieldProp::Glitch
            | FieldProp::Chroma
            | FieldProp::Fade
            | FieldProp::LaneFade
            | FieldProp::Blackout
            | FieldProp::Backdrop => PropGroup::Look,
            _ => PropGroup::Clones,
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            FieldProp::X => "Slides the whole playfield right (left below 0), in virtual units.",
            FieldProp::Y => "Slides the whole playfield down (up below 0), in virtual units.",
            FieldProp::Rotation => {
                "Turns the playfield clockwise about the hit target, in degrees."
            }
            FieldProp::Zoom => "Scales the playfield about the hit target. 1 is normal.",
            FieldProp::Scroll => {
                "How fast notes scroll, as a multiple of the map's. Draws only: hit times never move."
            }
            FieldProp::StretchX => "Makes the playfield wider (above 1) or thinner (below 1).",
            FieldProp::StretchY => "Makes the playfield taller (above 1) or flatter (below 1).",
            FieldProp::Flip => {
                "Turns the playfield over like a page: 0 as it is, 0.5 edge on, 1 mirrored with the drum on the right."
            }
            FieldProp::Flash => "A white flash added over everything. 0 none, 1 white-out.",
            FieldProp::Vignette => "Darkens the edges of the screen. 0 none, 1 nearly black.",
            FieldProp::Wash => "How strongly a colour is laid over the playfield.",
            FieldProp::WashHue => {
                "The wash's colour as a hue in degrees (0 red, 120 green, 240 blue)."
            }
            FieldProp::Glitch => {
                "Tears the playfield into shifted slices that flicker. 0 none, 1 wrecked."
            }
            FieldProp::Chroma => {
                "Pushes a red and a blue copy apart from the picture, in virtual units."
            }
            FieldProp::Fade => {
                "How see-through the whole playfield is: 0 solid, 1 gone. The notes are still there to hit."
            }
            FieldProp::LaneFade => {
                "How see-through the lane is, the notes and drum kept: 0 solid, 1 gone."
            }
            FieldProp::Blackout => {
                "Black over the whole screen, the playfield too: 0 none, 1 black. Text over the lane and flashes still show."
            }
            FieldProp::Backdrop => {
                "Black behind the playfield, over the background: 0 none, 1 only the playfield on black."
            }
            FieldProp::Echo => "How many fading copies trail behind the playfield (up to 8).",
            FieldProp::EchoX => "How far each step back in the trail moves sideways.",
            FieldProp::EchoY => "How far each step back in the trail moves down.",
            FieldProp::EchoRot => "How many degrees each step back in the trail turns.",
            FieldProp::EchoZoom => {
                "How much each step back in the trail scales (1 keeps the size)."
            }
            FieldProp::EchoFade => {
                "How much of its opacity each step back keeps (0.6: each is 60% of the last)."
            }
            FieldProp::Kaleido => {
                "Rotated copies about the middle of the screen: how many in all (2 to 8)."
            }
            FieldProp::Slices => {
                "Cuts the picture into this many upright pieces across the screen (2 to 12; below 2 it stays whole)."
            }
            FieldProp::SliceY => {
                "How far the pieces are pushed up and down, every other one the other way, in virtual units."
            }
            FieldProp::SliceX => {
                "How far the pieces spread out from the middle (together below 0), in virtual units."
            }
            FieldProp::Drum => {
                "Slides the hit target along the lane, in virtual units. Notes still meet it on time."
            }
        }
    }

    pub fn default_value(self) -> f64 {
        match self {
            FieldProp::X
            | FieldProp::Y
            | FieldProp::Rotation
            | FieldProp::Flash
            | FieldProp::Vignette
            | FieldProp::Wash
            | FieldProp::WashHue
            | FieldProp::Glitch
            | FieldProp::Chroma
            | FieldProp::Fade
            | FieldProp::LaneFade
            | FieldProp::Blackout
            | FieldProp::Backdrop
            | FieldProp::Echo
            | FieldProp::EchoY
            | FieldProp::EchoRot
            | FieldProp::Flip
            | FieldProp::Kaleido
            | FieldProp::Slices
            | FieldProp::SliceY
            | FieldProp::SliceX
            | FieldProp::Drum => 0.0,
            FieldProp::Zoom
            | FieldProp::Scroll
            | FieldProp::StretchX
            | FieldProp::StretchY
            | FieldProp::EchoZoom => 1.0,
            FieldProp::EchoX => -30.0,
            FieldProp::EchoFade => 0.6,
        }
    }

    pub fn range(self) -> (f64, f64) {
        match self {
            FieldProp::X | FieldProp::Y => (-2000.0, 2000.0),
            FieldProp::Rotation | FieldProp::WashHue => (-3600.0, 3600.0),
            FieldProp::Zoom => (0.05, 8.0),
            FieldProp::Scroll => (0.1, 8.0),
            FieldProp::StretchX | FieldProp::StretchY => (0.1, 4.0),
            FieldProp::Flash
            | FieldProp::Vignette
            | FieldProp::Wash
            | FieldProp::Glitch
            | FieldProp::Flip
            | FieldProp::Fade
            | FieldProp::LaneFade
            | FieldProp::Blackout
            | FieldProp::Backdrop
            | FieldProp::EchoFade => (0.0, 1.0),
            FieldProp::Chroma => (0.0, 80.0),
            FieldProp::Echo | FieldProp::Kaleido => (0.0, 8.0),
            FieldProp::EchoX | FieldProp::EchoY | FieldProp::SliceY | FieldProp::SliceX => {
                (-400.0, 400.0)
            }
            FieldProp::Slices => (0.0, MAX_SLICES as f64),
            FieldProp::EchoRot => (-90.0, 90.0),
            FieldProp::EchoZoom => (0.5, 1.5),
            FieldProp::Drum => (0.0, 600.0),
        }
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

    #[inline]
    pub fn name(self) -> &'static str {
        match self {
            NoteProp::Dx => "dx",
            NoteProp::Dy => "dy",
            NoteProp::Scale => "scale",
            NoteProp::Opacity => "opacity",
            NoteProp::Hidden => "hidden",
            NoteProp::Swirl => "swirl",
            NoteProp::StretchX => "stretch_x",
            NoteProp::StretchY => "stretch_y",
            NoteProp::Tint => "tint",
            NoteProp::TintHue => "tint_hue",
        }
    }

    #[inline]
    pub fn about(self) -> &'static str {
        match self {
            NoteProp::Dx => "Slides the notes of the group sideways on screen.",
            NoteProp::Dy => "Slides the notes of the group up or down on screen.",
            NoteProp::Scale => "Makes the notes bigger (above 1) or smaller.",
            NoteProp::Opacity => "How see-through the notes are. 0 is invisible, 1 solid.",
            NoteProp::Hidden => "1 hides the notes completely. They are still there to hit.",
            NoteProp::Swirl => {
                "Turns each note about the drum, in degrees: the further out, the wider the swing."
            }
            NoteProp::StretchX => "Makes each note wider (above 1) or thinner (below 1).",
            NoteProp::StretchY => "Makes each note taller (above 1) or flatter (below 1).",
            NoteProp::Tint => {
                "How far the notes turn to the tint colour: 0 their own colour, 1 all of it."
            }
            NoteProp::TintHue => {
                "The tint colour as a hue in degrees (0 red, 60 yellow, 120 green, 240 blue)."
            }
        }
    }

    pub fn default_value(self) -> f64 {
        match self {
            NoteProp::Dx
            | NoteProp::Dy
            | NoteProp::Hidden
            | NoteProp::Swirl
            | NoteProp::Tint
            | NoteProp::TintHue => 0.0,
            NoteProp::Scale | NoteProp::Opacity | NoteProp::StretchX | NoteProp::StretchY => 1.0,
        }
    }

    /// Combines song-time `song` value with beat-relative `near` value and clamps to range.
    pub fn before(self, song: f64, near: f64) -> f64 {
        let v = match self {
            NoteProp::Dx | NoteProp::Dy | NoteProp::Swirl | NoteProp::Tint => song + near,
            NoteProp::Scale | NoteProp::Opacity | NoteProp::StretchX | NoteProp::StretchY => {
                song * near
            }
            NoteProp::Hidden => song.max(near),
            NoteProp::TintHue => near,
        };
        let (lo, hi) = self.range();
        v.clamp(lo, hi)
    }

    pub fn range(self) -> (f64, f64) {
        match self {
            NoteProp::Dx | NoteProp::Dy => (-1000.0, 1000.0),
            NoteProp::Scale => (0.05, 6.0),
            NoteProp::Opacity | NoteProp::Hidden | NoteProp::Tint => (0.0, 1.0),
            NoteProp::Swirl => (-720.0, 720.0),
            NoteProp::StretchX | NoteProp::StretchY => (0.1, 4.0),
            NoteProp::TintHue => (-3600.0, 3600.0),
        }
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
            g.tracks
                .retain(|k, _| NoteProp::ALL.iter().any(|p| p.name() == k));
            for (name, t) in g.tracks.iter_mut() {
                t.sanitize();
                if let Some(p) = NoteProp::ALL.iter().find(|p| p.name() == name) {
                    let (lo, hi) = p.range();
                    t.keys.iter_mut().for_each(|k| k.v = k.v.clamp(lo, hi));
                }
            }
            g.tracks.retain(|_, t| !t.is_empty());
            g.before
                .retain(|k, _| NoteProp::ALL.iter().any(|p| p.name() == k));
            for (name, t) in g.before.iter_mut() {
                t.sanitize();
                let (far, after) = BEFORE_BEATS;
                t.keys.retain(|k| (-after..=far).contains(&k.t));
                if let Some(p) = NoteProp::ALL.iter().find(|p| p.name() == name) {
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
        self.field
            .retain(|k, _| FieldProp::ALL.iter().any(|p| p.name() == k));
        for (name, t) in self.field.iter_mut() {
            t.sanitize();
            if let Some(p) = FieldProp::ALL.iter().find(|p| p.name() == name) {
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
