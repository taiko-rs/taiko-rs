use super::clips::CopyProp;
use super::gimmick::{FieldProp, MAX_SLICES, NoteProp, PropGroup};
use super::runtime::FieldFx;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    VirtualPx,
    Degrees,
    Multiplier,
    Factor,
    Count,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Transform,
    Backdrop,
    Local,
    Screen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Combine {
    Add,
    Mul,
    Max,
    Replace,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Param {
    pub name: &'static str,
    pub min: f64,
    pub max: f64,
    pub default: f64,
    pub unit: Unit,
}

impl Param {
    #[inline]
    pub const fn range(&self) -> (f64, f64) {
        (self.min, self.max)
    }

    #[inline]
    pub fn clamp(&self, v: f64) -> f64 {
        v.clamp(self.min, self.max)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FieldParam {
    pub prop: FieldProp,
    pub param: Param,
    pub group: PropGroup,
    pub stage: Stage,
    pub calm: f64,
    pub about: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteParam {
    pub prop: NoteProp,
    pub param: Param,
    pub combine: Combine,
    pub about: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CopyParam {
    pub prop: CopyProp,
    pub param: Param,
    pub about: &'static str,
}

pub const MAX_EFFECT_PARAMS: usize = 6;

#[derive(Clone, Copy)]
pub struct EffectSpec {
    pub id: &'static str,
    pub stage: Stage,
    pub params: &'static [FieldProp],
    active: fn(&FieldFx) -> bool,
}

impl EffectSpec {
    #[inline]
    pub fn is_active(&self, fx: &FieldFx) -> bool {
        (self.active)(fx)
    }

    pub fn param_specs(&self) -> impl Iterator<Item = &'static Param> {
        self.params.iter().map(|p| &FIELD_PARAMS[p.index()].param)
    }
}

const fn param(name: &'static str, range: (f64, f64), default: f64, unit: Unit) -> Param {
    Param {
        name,
        min: range.0,
        max: range.1,
        default,
        unit,
    }
}

const fn fp(
    prop: FieldProp,
    param: Param,
    group: PropGroup,
    stage: Stage,
    calm: f64,
    about: &'static str,
) -> FieldParam {
    FieldParam {
        prop,
        param,
        group,
        stage,
        calm,
        about,
    }
}

const fn np(prop: NoteProp, param: Param, combine: Combine, about: &'static str) -> NoteParam {
    NoteParam {
        prop,
        param,
        combine,
        about,
    }
}

const fn cp(prop: CopyProp, param: Param, about: &'static str) -> CopyParam {
    CopyParam { prop, param, about }
}

pub const FIELD_PARAMS: [FieldParam; 29] = [
    fp(
        FieldProp::X,
        param("x", (-2000.0, 2000.0), 0.0, Unit::VirtualPx),
        PropGroup::Move,
        Stage::Transform,
        0.5,
        "Slides the whole playfield right (left below 0), in virtual units.",
    ),
    fp(
        FieldProp::Y,
        param("y", (-2000.0, 2000.0), 0.0, Unit::VirtualPx),
        PropGroup::Move,
        Stage::Transform,
        0.5,
        "Slides the whole playfield down (up below 0), in virtual units.",
    ),
    fp(
        FieldProp::Rotation,
        param("rotation", (-3600.0, 3600.0), 0.0, Unit::Degrees),
        PropGroup::Move,
        Stage::Transform,
        0.5,
        "Turns the playfield clockwise about the hit target, in degrees.",
    ),
    fp(
        FieldProp::Zoom,
        param("zoom", (0.05, 8.0), 1.0, Unit::Multiplier),
        PropGroup::Move,
        Stage::Transform,
        0.5,
        "Scales the playfield about the hit target. 1 is normal.",
    ),
    fp(
        FieldProp::Scroll,
        param("scroll", (0.1, 8.0), 1.0, Unit::Multiplier),
        PropGroup::Move,
        Stage::Transform,
        1.0,
        "How fast notes scroll, as a multiple of the map's. Draws only: hit times never move.",
    ),
    fp(
        FieldProp::StretchX,
        param("stretch_x", (0.1, 4.0), 1.0, Unit::Multiplier),
        PropGroup::Move,
        Stage::Local,
        0.5,
        "Makes the playfield wider (above 1) or thinner (below 1).",
    ),
    fp(
        FieldProp::StretchY,
        param("stretch_y", (0.1, 4.0), 1.0, Unit::Multiplier),
        PropGroup::Move,
        Stage::Local,
        0.5,
        "Makes the playfield taller (above 1) or flatter (below 1).",
    ),
    fp(
        FieldProp::Flip,
        param("flip", (0.0, 1.0), 0.0, Unit::Factor),
        PropGroup::Move,
        Stage::Transform,
        1.0,
        "Turns the playfield over like a page: 0 as it is, 0.5 edge on, 1 mirrored with the drum on the right.",
    ),
    fp(
        FieldProp::Flash,
        param("flash", (0.0, 1.0), 0.0, Unit::Factor),
        PropGroup::Look,
        Stage::Screen,
        0.25,
        "A white flash added over everything. 0 none, 1 white-out.",
    ),
    fp(
        FieldProp::Vignette,
        param("vignette", (0.0, 1.0), 0.0, Unit::Factor),
        PropGroup::Look,
        Stage::Screen,
        1.0,
        "Darkens the edges of the screen. 0 none, 1 nearly black.",
    ),
    fp(
        FieldProp::Wash,
        param("wash", (0.0, 1.0), 0.0, Unit::Factor),
        PropGroup::Look,
        Stage::Screen,
        1.0,
        "How strongly a colour is laid over the playfield.",
    ),
    fp(
        FieldProp::WashHue,
        param("wash_hue", (-3600.0, 3600.0), 0.0, Unit::Degrees),
        PropGroup::Look,
        Stage::Screen,
        1.0,
        "The wash's colour as a hue in degrees (0 red, 120 green, 240 blue).",
    ),
    fp(
        FieldProp::Glitch,
        param("glitch", (0.0, 1.0), 0.0, Unit::Factor),
        PropGroup::Look,
        Stage::Screen,
        0.25,
        "Tears the playfield into shifted slices that flicker. 0 none, 1 wrecked.",
    ),
    fp(
        FieldProp::Chroma,
        param("chroma", (0.0, 80.0), 0.0, Unit::VirtualPx),
        PropGroup::Look,
        Stage::Local,
        0.25,
        "Pushes a red and a blue copy apart from the picture, in virtual units.",
    ),
    fp(
        FieldProp::Fade,
        param("fade", (0.0, 1.0), 0.0, Unit::Factor),
        PropGroup::Look,
        Stage::Screen,
        1.0,
        "How see-through the whole playfield is: 0 solid, 1 gone. The notes are still there to hit.",
    ),
    fp(
        FieldProp::LaneFade,
        param("lane_fade", (0.0, 1.0), 0.0, Unit::Factor),
        PropGroup::Look,
        Stage::Screen,
        1.0,
        "How see-through the lane is, the notes and drum kept: 0 solid, 1 gone.",
    ),
    fp(
        FieldProp::Blackout,
        param("blackout", (0.0, 1.0), 0.0, Unit::Factor),
        PropGroup::Look,
        Stage::Screen,
        0.5,
        "Black over the whole screen, the playfield too: 0 none, 1 black. Text over the lane and flashes still show.",
    ),
    fp(
        FieldProp::Backdrop,
        param("backdrop", (0.0, 1.0), 0.0, Unit::Factor),
        PropGroup::Look,
        Stage::Backdrop,
        1.0,
        "Black behind the playfield, over the background: 0 none, 1 only the playfield on black.",
    ),
    fp(
        FieldProp::Echo,
        param("echo", (0.0, 8.0), 0.0, Unit::Count),
        PropGroup::Clones,
        Stage::Local,
        1.0,
        "How many fading copies trail behind the playfield (up to 8).",
    ),
    fp(
        FieldProp::EchoX,
        param("echo_x", (-400.0, 400.0), -30.0, Unit::VirtualPx),
        PropGroup::Clones,
        Stage::Local,
        1.0,
        "How far each step back in the trail moves sideways.",
    ),
    fp(
        FieldProp::EchoY,
        param("echo_y", (-400.0, 400.0), 0.0, Unit::VirtualPx),
        PropGroup::Clones,
        Stage::Local,
        1.0,
        "How far each step back in the trail moves down.",
    ),
    fp(
        FieldProp::EchoRot,
        param("echo_rot", (-90.0, 90.0), 0.0, Unit::Degrees),
        PropGroup::Clones,
        Stage::Local,
        0.5,
        "How many degrees each step back in the trail turns.",
    ),
    fp(
        FieldProp::EchoZoom,
        param("echo_zoom", (0.5, 1.5), 1.0, Unit::Multiplier),
        PropGroup::Clones,
        Stage::Local,
        1.0,
        "How much each step back in the trail scales (1 keeps the size).",
    ),
    fp(
        FieldProp::EchoFade,
        param("echo_fade", (0.0, 1.0), 0.6, Unit::Factor),
        PropGroup::Clones,
        Stage::Local,
        1.0,
        "How much of its opacity each step back keeps (0.6: each is 60% of the last).",
    ),
    fp(
        FieldProp::Kaleido,
        param("kaleido", (0.0, 8.0), 0.0, Unit::Count),
        PropGroup::Clones,
        Stage::Local,
        1.0,
        "Rotated copies about the middle of the screen: how many in all (2 to 8).",
    ),
    fp(
        FieldProp::Slices,
        param("slices", (0.0, MAX_SLICES as f64), 0.0, Unit::Count),
        PropGroup::Clones,
        Stage::Screen,
        1.0,
        "Cuts the picture into this many upright pieces across the screen (2 to 12; below 2 it stays whole).",
    ),
    fp(
        FieldProp::SliceY,
        param("slice_y", (-400.0, 400.0), 0.0, Unit::VirtualPx),
        PropGroup::Clones,
        Stage::Screen,
        0.5,
        "How far the pieces are pushed up and down, every other one the other way, in virtual units.",
    ),
    fp(
        FieldProp::SliceX,
        param("slice_x", (-400.0, 400.0), 0.0, Unit::VirtualPx),
        PropGroup::Clones,
        Stage::Screen,
        0.5,
        "How far the pieces spread out from the middle (together below 0), in virtual units.",
    ),
    fp(
        FieldProp::Drum,
        param("drum", (0.0, 600.0), 0.0, Unit::VirtualPx),
        PropGroup::Move,
        Stage::Transform,
        1.0,
        "Slides the hit target along the lane, in virtual units. Notes still meet it on time.",
    ),
];

pub const NOTE_PARAMS: [NoteParam; 10] = [
    np(
        NoteProp::Dx,
        param("dx", (-1000.0, 1000.0), 0.0, Unit::VirtualPx),
        Combine::Add,
        "Slides the notes of the group sideways on screen.",
    ),
    np(
        NoteProp::Dy,
        param("dy", (-1000.0, 1000.0), 0.0, Unit::VirtualPx),
        Combine::Add,
        "Slides the notes of the group up or down on screen.",
    ),
    np(
        NoteProp::Scale,
        param("scale", (0.05, 6.0), 1.0, Unit::Multiplier),
        Combine::Mul,
        "Makes the notes bigger (above 1) or smaller.",
    ),
    np(
        NoteProp::Opacity,
        param("opacity", (0.0, 1.0), 1.0, Unit::Factor),
        Combine::Mul,
        "How see-through the notes are. 0 is invisible, 1 solid.",
    ),
    np(
        NoteProp::Hidden,
        param("hidden", (0.0, 1.0), 0.0, Unit::Factor),
        Combine::Max,
        "1 hides the notes completely. They are still there to hit.",
    ),
    np(
        NoteProp::Swirl,
        param("swirl", (-720.0, 720.0), 0.0, Unit::Degrees),
        Combine::Add,
        "Turns each note about the drum, in degrees: the further out, the wider the swing.",
    ),
    np(
        NoteProp::StretchX,
        param("stretch_x", (0.1, 4.0), 1.0, Unit::Multiplier),
        Combine::Mul,
        "Makes each note wider (above 1) or thinner (below 1).",
    ),
    np(
        NoteProp::StretchY,
        param("stretch_y", (0.1, 4.0), 1.0, Unit::Multiplier),
        Combine::Mul,
        "Makes each note taller (above 1) or flatter (below 1).",
    ),
    np(
        NoteProp::Tint,
        param("tint", (0.0, 1.0), 0.0, Unit::Factor),
        Combine::Add,
        "How far the notes turn to the tint colour: 0 their own colour, 1 all of it.",
    ),
    np(
        NoteProp::TintHue,
        param("tint_hue", (-3600.0, 3600.0), 0.0, Unit::Degrees),
        Combine::Replace,
        "The tint colour as a hue in degrees (0 red, 60 yellow, 120 green, 240 blue).",
    ),
];

pub const COPY_PARAMS: [CopyParam; 6] = [
    cp(
        CopyProp::Show,
        param("show", (0.0, 1.0), 0.0, Unit::Factor),
        "Shows a copy of the playfield behind it: 0 none, 1 solid. Only the real one is played; the copy just shows the same notes.",
    ),
    cp(
        CopyProp::X,
        param("x", (-2000.0, 2000.0), 0.0, Unit::VirtualPx),
        "Slides the copy right of the playfield (left below 0), in virtual units.",
    ),
    cp(
        CopyProp::Y,
        param("y", (-2000.0, 2000.0), 0.0, Unit::VirtualPx),
        "Slides the copy below the playfield (above it below 0), in virtual units.",
    ),
    cp(
        CopyProp::Turn,
        param("turn", (-3600.0, 3600.0), 0.0, Unit::Degrees),
        "Turns the copy about the middle of the screen, in degrees: 180 is upside down with the drum on the right.",
    ),
    cp(
        CopyProp::Zoom,
        param("zoom", (0.05, 8.0), 1.0, Unit::Multiplier),
        "How big the copy is: the amount adds to 1, so -0.5 is half the size.",
    ),
    cp(
        CopyProp::LaneFade,
        param("lane_fade", (0.0, 1.0), 0.0, Unit::Factor),
        "How see-through the copy's lane is: 1 leaves only its notes.",
    ),
];

fn backdrop_active(fx: &FieldFx) -> bool {
    fx.backdrop >= 0.01
}

fn stretch_active(fx: &FieldFx) -> bool {
    fx.stretch_x != 1.0 || fx.stretch_y != 1.0
}

fn echo_active(fx: &FieldFx) -> bool {
    fx.echo >= 0.05
}

fn kaleido_active(fx: &FieldFx) -> bool {
    fx.kaleido >= 1.5
}

fn chroma_active(fx: &FieldFx) -> bool {
    fx.chroma >= 0.5
}

fn fade_active(fx: &FieldFx) -> bool {
    fx.fade >= 0.01 || fx.lane_fade >= 0.01
}

fn slices_active(fx: &FieldFx) -> bool {
    fx.slices.is_finite()
        && (fx.slice_x != 0.0 || fx.slice_y != 0.0)
        && (fx.slices.round().max(0.0) as usize).min(MAX_SLICES) >= 2
}

fn glitch_active(fx: &FieldFx) -> bool {
    fx.glitch >= 0.01
}

fn wash_active(fx: &FieldFx) -> bool {
    fx.wash >= 0.01
}

fn vignette_active(fx: &FieldFx) -> bool {
    fx.vignette >= 0.01
}

fn blackout_active(fx: &FieldFx) -> bool {
    fx.blackout >= 0.01
}

fn flash_active(fx: &FieldFx) -> bool {
    fx.flash >= 0.01
}

pub const EFFECTS: &[EffectSpec] = &[
    EffectSpec {
        id: "backdrop",
        stage: Stage::Backdrop,
        params: &[FieldProp::Backdrop],
        active: backdrop_active,
    },
    EffectSpec {
        id: "stretch",
        stage: Stage::Local,
        params: &[FieldProp::StretchX, FieldProp::StretchY],
        active: stretch_active,
    },
    EffectSpec {
        id: "echo",
        stage: Stage::Local,
        params: &[
            FieldProp::Echo,
            FieldProp::EchoX,
            FieldProp::EchoY,
            FieldProp::EchoRot,
            FieldProp::EchoZoom,
            FieldProp::EchoFade,
        ],
        active: echo_active,
    },
    EffectSpec {
        id: "kaleido",
        stage: Stage::Local,
        params: &[FieldProp::Kaleido],
        active: kaleido_active,
    },
    EffectSpec {
        id: "chroma",
        stage: Stage::Local,
        params: &[FieldProp::Chroma],
        active: chroma_active,
    },
    EffectSpec {
        id: "fade",
        stage: Stage::Screen,
        params: &[FieldProp::Fade, FieldProp::LaneFade],
        active: fade_active,
    },
    EffectSpec {
        id: "slices",
        stage: Stage::Screen,
        params: &[FieldProp::Slices, FieldProp::SliceY, FieldProp::SliceX],
        active: slices_active,
    },
    EffectSpec {
        id: "glitch",
        stage: Stage::Screen,
        params: &[FieldProp::Glitch],
        active: glitch_active,
    },
    EffectSpec {
        id: "wash",
        stage: Stage::Screen,
        params: &[FieldProp::Wash, FieldProp::WashHue],
        active: wash_active,
    },
    EffectSpec {
        id: "vignette",
        stage: Stage::Screen,
        params: &[FieldProp::Vignette],
        active: vignette_active,
    },
    EffectSpec {
        id: "blackout",
        stage: Stage::Screen,
        params: &[FieldProp::Blackout],
        active: blackout_active,
    },
    EffectSpec {
        id: "flash",
        stage: Stage::Screen,
        params: &[FieldProp::Flash],
        active: flash_active,
    },
];

pub const FIELD_DEFAULTS: [f64; FIELD_PARAMS.len()] = {
    let mut out = [0.0; FIELD_PARAMS.len()];
    let mut i = 0;
    while i < FIELD_PARAMS.len() {
        out[i] = FIELD_PARAMS[i].param.default;
        i += 1;
    }
    out
};

pub const NOTE_DEFAULTS: [f64; NOTE_PARAMS.len()] = {
    let mut out = [0.0; NOTE_PARAMS.len()];
    let mut i = 0;
    while i < NOTE_PARAMS.len() {
        out[i] = NOTE_PARAMS[i].param.default;
        i += 1;
    }
    out
};

pub const COPY_DEFAULTS: [f64; COPY_PARAMS.len()] = {
    let mut out = [0.0; COPY_PARAMS.len()];
    let mut i = 0;
    while i < COPY_PARAMS.len() {
        out[i] = COPY_PARAMS[i].param.default;
        i += 1;
    }
    out
};

#[inline]
pub fn field_prop_by_name(name: &str) -> Option<FieldProp> {
    FIELD_PARAMS
        .iter()
        .find(|spec| spec.param.name == name)
        .map(|spec| spec.prop)
}

#[inline]
pub fn note_prop_by_name(name: &str) -> Option<NoteProp> {
    NOTE_PARAMS
        .iter()
        .find(|spec| spec.param.name == name)
        .map(|spec| spec.prop)
}

#[inline]
pub fn copy_prop_by_name(name: &str) -> Option<CopyProp> {
    COPY_PARAMS
        .iter()
        .find(|spec| spec.param.name == name)
        .map(|spec| spec.prop)
}

#[inline]
pub fn effect_by_id(id: &str) -> Option<&'static EffectSpec> {
    EFFECTS.iter().find(|e| e.id == id)
}

#[inline]
pub fn effect_of(prop: FieldProp) -> Option<&'static EffectSpec> {
    EFFECTS.iter().find(|e| e.params.contains(&prop))
}

pub fn effects_for_stage(stage: Stage) -> impl Iterator<Item = &'static EffectSpec> {
    EFFECTS.iter().filter(move |e| e.stage == stage)
}

const _: () = {
    assert!(FIELD_PARAMS.len() == FieldProp::ALL.len());
    let mut i = 0;
    while i < FIELD_PARAMS.len() {
        assert!(FIELD_PARAMS[i].prop as usize == i);
        assert!(FieldProp::ALL[i] as usize == i);
        assert!(FIELD_PARAMS[i].param.min <= FIELD_PARAMS[i].param.default);
        assert!(FIELD_PARAMS[i].param.default <= FIELD_PARAMS[i].param.max);
        i += 1;
    }

    assert!(NOTE_PARAMS.len() == NoteProp::ALL.len());
    let mut i = 0;
    while i < NOTE_PARAMS.len() {
        assert!(NOTE_PARAMS[i].prop as usize == i);
        assert!(NoteProp::ALL[i] as usize == i);
        assert!(NOTE_PARAMS[i].param.min <= NOTE_PARAMS[i].param.default);
        assert!(NOTE_PARAMS[i].param.default <= NOTE_PARAMS[i].param.max);
        i += 1;
    }

    assert!(COPY_PARAMS.len() == CopyProp::ALL.len());
    let mut i = 0;
    while i < COPY_PARAMS.len() {
        assert!(COPY_PARAMS[i].prop as usize == i);
        assert!(CopyProp::ALL[i] as usize == i);
        assert!(COPY_PARAMS[i].param.min <= COPY_PARAMS[i].param.default);
        assert!(COPY_PARAMS[i].param.default <= COPY_PARAMS[i].param.max);
        i += 1;
    }

    let mut e = 0;
    while e < EFFECTS.len() {
        let spec = &EFFECTS[e];
        assert!(!spec.params.is_empty());
        assert!(spec.params.len() <= MAX_EFFECT_PARAMS);
        let mut p = 0;
        while p < spec.params.len() {
            let prop_stage = FIELD_PARAMS[spec.params[p] as usize].stage;
            assert!(prop_stage as usize == spec.stage as usize);
            p += 1;
        }
        e += 1;
    }
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tko::clips::{Clip, Target as ClipTarget};
    use crate::tko::format;
    use crate::tko::gimmick::{Gimmick, Group};
    use crate::tko::graph::Target as GraphTarget;
    use crate::tko::runtime::{CopyFx, FieldFx, NoteFx, Runtime};
    use crate::tko::track::{Ease, Key};
    use std::collections::HashSet;
    use std::sync::Arc;

    const SAMPLE_OSU: &str = "osu file format v14\n\n[General]\nAudioFilename: audio.mp3\nMode: 1\n\n[Metadata]\nTitle:Test\nVersion:Oni\n\n[Difficulty]\nOverallDifficulty:5\nSliderMultiplier:1.4\nSliderTickRate:1\n\n[TimingPoints]\n0,500,4,1,0,100,1,0\n\n[HitObjects]\n256,192,1000,1,0,0:0:0:0:\n";

    #[test]
    fn registry_ids_and_param_names_are_unique_and_non_empty() {
        let mut effect_ids = HashSet::new();
        for e in EFFECTS {
            assert!(!e.id.is_empty());
            assert!(effect_ids.insert(e.id), "duplicate effect id {}", e.id);
        }

        let mut field_names = HashSet::new();
        for spec in &FIELD_PARAMS {
            assert!(!spec.param.name.is_empty());
            assert!(!spec.about.is_empty());
            assert!(
                field_names.insert(spec.param.name),
                "duplicate field param {}",
                spec.param.name
            );
            assert_eq!(FieldProp::from_name(spec.param.name), Some(spec.prop));
        }

        let mut note_names = HashSet::new();
        for spec in &NOTE_PARAMS {
            assert!(!spec.param.name.is_empty());
            assert!(!spec.about.is_empty());
            assert!(
                note_names.insert(spec.param.name),
                "duplicate note param {}",
                spec.param.name
            );
            assert_eq!(NoteProp::from_name(spec.param.name), Some(spec.prop));
        }

        let mut copy_names = HashSet::new();
        for spec in &COPY_PARAMS {
            assert!(!spec.param.name.is_empty());
            assert!(!spec.about.is_empty());
            assert!(
                copy_names.insert(spec.param.name),
                "duplicate copy param {}",
                spec.param.name
            );
            assert_eq!(CopyProp::from_name(spec.param.name), Some(spec.prop));
        }
    }

    #[test]
    fn every_non_transform_field_prop_belongs_to_exactly_one_effect() {
        for spec in &FIELD_PARAMS {
            let owners: Vec<&str> = EFFECTS
                .iter()
                .filter(|e| e.params.contains(&spec.prop))
                .map(|e| e.id)
                .collect();
            if spec.stage == Stage::Transform {
                assert!(
                    owners.is_empty(),
                    "transform prop {:?} should not be in EFFECTS, found in {owners:?}",
                    spec.prop
                );
            } else {
                assert_eq!(
                    owners.len(),
                    1,
                    "effect prop {:?} expected 1 owner, found {owners:?}",
                    spec.prop
                );
                let effect = effect_by_id(owners[0]).unwrap();
                assert_eq!(effect.stage, spec.stage);
                assert_eq!(effect_of(spec.prop).map(|e| e.id), Some(effect.id));
            }
        }
    }

    #[test]
    fn param_ranges_defaults_and_calm_factors_are_valid() {
        for spec in &FIELD_PARAMS {
            let p = spec.param;
            assert!(p.min.is_finite() && p.max.is_finite() && p.default.is_finite());
            assert!(p.min < p.max, "{}", p.name);
            assert!((p.min..=p.max).contains(&p.default), "{}", p.name);
            assert!((0.0..=1.0).contains(&spec.calm), "{}", p.name);
        }
        for spec in &NOTE_PARAMS {
            let p = spec.param;
            assert!(p.min.is_finite() && p.max.is_finite() && p.default.is_finite());
            assert!(p.min < p.max, "{}", p.name);
            assert!((p.min..=p.max).contains(&p.default), "{}", p.name);
        }
        for spec in &COPY_PARAMS {
            let p = spec.param;
            assert!(p.min.is_finite() && p.max.is_finite() && p.default.is_finite());
            assert!(p.min < p.max, "{}", p.name);
            assert!((p.min..=p.max).contains(&p.default), "{}", p.name);
        }
    }

    #[test]
    fn field_fx_get_set_and_effect_values_match_registry() {
        let mut fx = FieldFx::default();
        for spec in &FIELD_PARAMS {
            assert!(
                (fx.get(spec.prop) - spec.param.default).abs() < 1e-6,
                "{:?}",
                spec.prop
            );
        }
        for e in EFFECTS {
            assert!(!e.is_active(&fx), "default fx should not activate {}", e.id);
        }
        assert!(!fx.has_stage(Stage::Backdrop));
        assert!(!fx.has_stage(Stage::Local));
        assert!(!fx.has_stage(Stage::Screen));

        for spec in &FIELD_PARAMS {
            let v = (spec.param.min + spec.param.max) * 0.5;
            fx.set(spec.prop, v);
            assert!((fx.get(spec.prop) - v).abs() < 1e-3, "{:?}", spec.prop);
        }

        let echo = effect_by_id("echo").unwrap();
        let mut buf = [0.0f32; MAX_EFFECT_PARAMS];
        let count = fx.effect_values(echo, &mut buf);
        assert_eq!(count, echo.params.len());
        for (i, &prop) in echo.params.iter().enumerate() {
            assert!((f64::from(buf[i]) - fx.get(prop)).abs() < 1e-5);
        }
    }

    #[test]
    fn stage_activation_matches_screen_thresholds() {
        let mut fx = FieldFx {
            echo: 0.04,
            ..FieldFx::default()
        };
        assert!(!fx.has_stage(Stage::Local));
        fx.echo = 0.05;
        assert!(fx.has_stage(Stage::Local));

        let fx = FieldFx {
            backdrop: 0.01,
            ..FieldFx::default()
        };
        assert!(fx.has_stage(Stage::Backdrop));

        let mut fx = FieldFx {
            slices: 4.0,
            ..FieldFx::default()
        };
        assert!(!fx.has_stage(Stage::Screen));
        fx.slice_y = 10.0;
        assert!(fx.has_stage(Stage::Screen));

        let fx = FieldFx {
            flash: 0.01,
            ..FieldFx::default()
        };
        assert!(fx.has_stage(Stage::Screen));
    }

    #[test]
    fn copy_fx_and_note_fx_defaults_match_registry() {
        let c = CopyFx::default();
        for spec in &COPY_PARAMS {
            assert!(
                (c.get(spec.prop) - spec.param.default).abs() < 1e-6,
                "{:?}",
                spec.prop
            );
        }
        let n = NoteFx::default();
        assert_eq!(n, NoteFx::from_values(&NOTE_DEFAULTS));
    }

    #[test]
    fn all_registry_props_round_trip_through_tko_format_and_runtime() {
        let mut g = Gimmick::default();
        for (i, spec) in FIELD_PARAMS.iter().enumerate() {
            let v = if (spec.param.max - spec.param.default).abs() > 1e-6 {
                spec.param.default + (spec.param.max - spec.param.default) * 0.25
            } else {
                spec.param.default + (spec.param.min - spec.param.default) * 0.25
            };
            g.key_field(
                spec.prop,
                Key {
                    t: (i as f64) * 10.0,
                    v,
                    ease: Ease::Linear,
                },
            );

            let gt = GraphTarget::Field(spec.prop);
            let s: String = gt.into();
            assert_eq!(GraphTarget::try_from(s).unwrap(), gt);

            let clip = Clip::new(ClipTarget::Field(spec.prop), 0.0, 1000.0);
            assert_eq!(clip.target(), Some(ClipTarget::Field(spec.prop)));
        }

        g.groups.push(Group {
            name: "all".into(),
            notes: vec![1000.0],
            ..Group::default()
        });
        let mut expected_note = NOTE_DEFAULTS;
        for spec in &NOTE_PARAMS {
            let v = if spec.param.default == spec.param.max {
                spec.param.min
            } else {
                spec.param.max
            };
            expected_note[spec.prop.index()] = v;
            g.key_note(
                0,
                spec.prop,
                Key {
                    t: 0.0,
                    v,
                    ease: Ease::Linear,
                },
            );
            let gt = GraphTarget::Group(0, spec.prop);
            let s: String = gt.into();
            assert_eq!(GraphTarget::try_from(s).unwrap(), gt);

            let clip = Clip::new(ClipTarget::Notes(Some(0), spec.prop), 0.0, 1000.0);
            assert_eq!(clip.target(), Some(ClipTarget::Notes(Some(0), spec.prop)));
        }

        for spec in &COPY_PARAMS {
            let mut clip = Clip::new(ClipTarget::Copy(0, spec.prop), 0.0, 2000.0);
            clip.id = g.clips.len() as u32 + 1;
            clip.amount = 0.5;
            assert_eq!(clip.target(), Some(ClipTarget::Copy(0, spec.prop)));
            g.clips.push(clip);
        }

        let text = format::write(SAMPLE_OSU, &g).unwrap();
        let parsed = format::read(&text).unwrap().gimmick;
        assert_eq!(parsed, g);

        let mut rt = Runtime::new(Arc::new(parsed), [1000.0].into_iter(), 0.0);
        rt.prepare(1000.0);
        assert_eq!(
            rt.note(0, 1000.0),
            Some(NoteFx::from_values(&expected_note))
        );
        let fx = rt.field(1000.0);
        for spec in &COPY_PARAMS {
            assert_eq!(
                fx.copies[0].get(spec.prop),
                spec.param.default + 0.5,
                "{:?}",
                spec.prop
            );
        }
        for spec in &FIELD_PARAMS {
            let expected = g.field_track(spec.prop).unwrap().keys[0].v;
            assert!(
                (fx.get(spec.prop) - expected).abs() < 1e-3,
                "runtime mismatch for {:?}",
                spec.prop
            );
        }
    }

    #[test]
    fn unknown_effect_names_deserialize_and_sanitize_cleanly() {
        let json = r#"{"field":{"future_fx":{"keys":[{"t":0.0,"v":1.0}]},"flash":{"keys":[{"t":0.0,"v":0.5}]}},"groups":[{"name":"g","notes":[1000.0],"tracks":{"future_note":{"keys":[{"t":0.0,"v":1.0}]},"dx":{"keys":[{"t":0.0,"v":12.0}]}}}]}"#;
        let mut g: Gimmick = serde_json::from_str(json).unwrap();
        assert!(g.field.contains_key("future_fx"));
        assert!(g.groups[0].tracks.contains_key("future_note"));
        g.sanitize();
        assert!(!g.field.contains_key("future_fx"));
        assert!(g.field.contains_key("flash"));
        assert!(!g.groups[0].tracks.contains_key("future_note"));
        assert!(g.groups[0].tracks.contains_key("dx"));
    }
}
