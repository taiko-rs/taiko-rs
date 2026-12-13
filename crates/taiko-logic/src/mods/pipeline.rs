use super::{ALL, COUNT, DEFS, Mod, Mods};
use crate::beatmap::Kind;
use crate::sim::{Judge, RailShape, hash01};

pub(super) const MAX_OD_HOOKS: usize = 4;
pub(super) type ScalarHook = fn(f64) -> f64;

const _: () = {
    let mut od_count = 0;
    let mut i = 0;
    while i < COUNT {
        if DEFS[i].od_hook.is_some() {
            od_count += 1;
        }
        i += 1;
    }
    assert!(od_count <= MAX_OD_HOOKS);
};

macro_rules! def_mask {
    ($def:ident => $test:expr) => {{
        let mut bits = 0u128;
        let mut i = 0;
        while i < COUNT {
            let $def = DEFS[i];
            if $test {
                bits |= 1 << i;
            }
            i += 1;
        }
        bits
    }};
}

const SCROLL_TIME_MASK: u128 = def_mask!(d => d.scroll_time != 0);
const SCROLL_CURVE_MASK: u128 = def_mask!(d => d.scroll_curve.is_some());
const RAIL_MASK: u128 = def_mask!(d => d.rail_shape.is_some());
pub(super) const UNRANKED_MASK: u128 = def_mask!(d => d.unranked);
const RELAX_MASK: u128 = def_mask!(d => d.rules & ModRule::RELAX != 0);
const OD_MASK: u128 = def_mask!(d => d.od_override || d.od_hook.is_some());
const HP_MASK: u128 = def_mask!(d => d.hp_hook.is_some());
const SCROLL_MULT_MASK: u128 = def_mask!(d => d.scroll_mult.is_some());
const RATE_MASK: u128 = def_mask!(d => d.rate_override.is_some());
const WIND_MASK: u128 = def_mask!(d => d.wind_factor.is_some());

pub(super) struct ModRule;

impl ModRule {
    pub(super) const ACTIVE_HEALTH: u64 = 1 << 0;
    pub(super) const NO_FAIL: u64 = 1 << 1;
    pub(super) const AUTOPLAY: u64 = 1 << 2;
    pub(super) const RELAX: u64 = 1 << 3;
    pub(super) const ALTERNATE: u64 = 1 << 4;
    pub(super) const GREAT_OR_NOTHING: u64 = 1 << 5;
    pub(super) const SUDDEN_DEATH: u64 = 1 << 6;
    pub(super) const PERFECT: u64 = 1 << 7;
    pub(super) const CRUMBLE: u64 = 1 << 8;
    pub(super) const CRACKED: u64 = 1 << 9;
    pub(super) const OVERTIME: u64 = 1 << 10;
    pub(super) const SHAPESHIFT: u64 = 1 << 11;
    pub(super) const DECOY: u64 = 1 << 12;
    pub(super) const LIAR: u64 = 1 << 13;
    pub(super) const MULTIVERSE: u64 = 1 << 14;
    pub(super) const MIRROR: u64 = 1 << 15;
    pub(super) const PARTY: u64 = 1 << 16;
    pub(super) const CROSSFIRE: u64 = 1 << 17;
    pub(super) const RADAR: u64 = 1 << 18;
    pub(super) const TACT: u64 = 1 << 19;
    pub(super) const SHATTER: u64 = 1 << 20;
    pub(super) const MEMORY: u64 = 1 << 21;
    pub(super) const HIDDEN: u64 = 1 << 22;
    pub(super) const SUDDEN: u64 = 1 << 23;
    pub(super) const BLINK: u64 = 1 << 24;
    pub(super) const COLORLESS: u64 = 1 << 25;
    pub(super) const ECHO: u64 = 1 << 26;
    pub(super) const SNAKE: u64 = 1 << 27;
    pub(super) const TILT: u64 = 1 << 28;
    pub(super) const SPIN: u64 = 1 << 29;
    pub(super) const MANIA: u64 = 1 << 30;
    pub(super) const BARREL_ROLL: u64 = 1 << 31;
    pub(super) const FLASHLIGHT: u64 = 1 << 32;
    pub(super) const SPOTLIGHT: u64 = 1 << 33;
    pub(super) const BLACKOUT: u64 = 1 << 34;
    pub(super) const FLIP_FLOP: u64 = 1 << 35;
    pub(super) const PULSE: u64 = 1 << 36;
    pub(super) const STUTTER: u64 = 1 << 37;
    pub(super) const PANIC: u64 = 1 << 38;
    pub(super) const MERCY: u64 = 1 << 39;
    pub(super) const LAG_SPIKE: u64 = 1 << 40;
    pub(super) const MOONWALK: u64 = 1 << 41;
    pub(super) const PORTAL: u64 = 1 << 42;
}

pub(super) struct MapHook;

impl MapHook {
    pub(super) const HALF: u32 = 1 << 0;
    pub(super) const SWAP: u32 = 1 << 1;
    pub(super) const RANDOM: u32 = 1 << 2;
    pub(super) const NO_FINISHERS: u32 = 1 << 3;
    pub(super) const ALL_BIG: u32 = 1 << 4;
}

pub(crate) struct SpeedBake;

impl SpeedBake {
    pub(crate) const CONSTANT_SPEED: u32 = 1 << 0;
    pub(crate) const ANTI_SV: u32 = 1 << 1;
    pub(crate) const HYPER_SV: u32 = 1 << 2;
    pub(crate) const CRESCENDO: u32 = 1 << 3;
    pub(crate) const DROP: u32 = 1 << 4;
    pub(crate) const GEARBOX: u32 = 1 << 5;
    pub(crate) const ROULETTE: u32 = 1 << 6;
    pub(crate) const SWING: u32 = 1 << 7;
    pub(crate) const SNAP_SPEED: u32 = 1 << 8;
    pub(crate) const SPLIT: u32 = 1 << 9;
    pub(crate) const LEAPFROG: u32 = 1 << 10;
    pub(crate) const EVEN: u32 = 1 << 11;

    pub(crate) const POINT_MASK: u32 = Self::CONSTANT_SPEED
        | Self::ANTI_SV
        | Self::HYPER_SV
        | Self::CRESCENDO
        | Self::DROP
        | Self::GEARBOX
        | Self::ROULETTE
        | Self::SWING;
    pub(crate) const HIT_MASK: u32 = Self::SNAP_SPEED | Self::SPLIT | Self::LEAPFROG | Self::EVEN;
}

pub(super) struct ScrollTime;

impl ScrollTime {
    pub(super) const WAVE: u8 = 1 << 0;
    pub(super) const SV_CHAOS: u8 = 1 << 1;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ScrollCurve {
    Accel,
    Brake,
}

impl ScrollCurve {
    #[inline]
    pub fn apply(self, u: f64) -> f64 {
        match self {
            ScrollCurve::Accel => 1.6 * u - 0.6 * u * u,
            ScrollCurve::Brake => 0.4 * u + 0.6 * u * u,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ModPipeline {
    mods: Mods,
    rate_override: Option<(f64, bool)>,
    wind_factor: Option<f64>,
    scroll_mult: f64,
    score_mult: f64,
    od_hooks: [Option<ScalarHook>; MAX_OD_HOOKS],
    od_hook_len: u8,
    hp_hook: Option<ScalarHook>,
    od_override: bool,
    unranked: bool,
    rules: u64,
    map_hooks: u32,
    speed_bake: u32,
    scroll_time: u8,
    scroll_curve: Option<ScrollCurve>,
    rail_shape: Option<RailShape>,
}

impl PartialEq for ModPipeline {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.mods == other.mods
    }
}

impl Eq for ModPipeline {}

impl ModPipeline {
    pub const NONE: ModPipeline = ModPipeline {
        mods: Mods::NONE,
        rate_override: None,
        wind_factor: None,
        scroll_mult: 1.0,
        score_mult: 1.0,
        od_hooks: [None; MAX_OD_HOOKS],
        od_hook_len: 0,
        hp_hook: None,
        od_override: false,
        unranked: false,
        rules: 0,
        map_hooks: 0,
        speed_bake: 0,
        scroll_time: 0,
        scroll_curve: None,
        rail_shape: None,
    };

    #[inline]
    pub fn build(mods: Mods) -> ModPipeline {
        if mods.is_empty() {
            return ModPipeline::NONE;
        }
        let mut out = ModPipeline {
            mods,
            ..ModPipeline::NONE
        };
        let mut scroll_mult_set = false;
        let mut bits = mods.0;
        while bits != 0 {
            let idx = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            if idx >= COUNT {
                break;
            }
            let def = DEFS[idx];
            out.score_mult *= def.multiplier;
            if out.rate_override.is_none() {
                out.rate_override = def.rate_override;
            }
            if out.wind_factor.is_none() {
                out.wind_factor = def.wind_factor;
            }
            if !scroll_mult_set && let Some(s) = def.scroll_mult {
                out.scroll_mult = s;
                scroll_mult_set = true;
            }
            if let Some(hook) = def.od_hook {
                out.od_hooks[out.od_hook_len as usize] = Some(hook);
                out.od_hook_len += 1;
            }
            if out.hp_hook.is_none() {
                out.hp_hook = def.hp_hook;
            }
            out.od_override |= def.od_override;
            out.unranked |= def.unranked;
            out.rules |= def.rules;
            out.map_hooks |= def.map_hooks;
            out.speed_bake |= def.speed_bake;
            out.scroll_time |= def.scroll_time;
            if out.scroll_curve.is_none() {
                out.scroll_curve = def.scroll_curve;
            }
            if out.rail_shape.is_none() {
                out.rail_shape = def.rail_shape;
            }
        }
        out
    }

    #[inline]
    pub fn mods(&self) -> Mods {
        self.mods
    }

    #[inline]
    pub fn rate_override(&self) -> Option<(f64, bool)> {
        self.rate_override
    }

    #[inline]
    pub fn speed(&self, rate: f64, keep_pitch: bool) -> (f64, bool) {
        self.rate_override.unwrap_or((rate, keep_pitch))
    }

    #[inline]
    pub fn wind_factor(&self) -> Option<f64> {
        self.wind_factor
    }

    #[inline]
    pub fn scroll_mult(&self) -> f64 {
        self.scroll_mult
    }

    #[inline]
    pub fn score_multiplier(&self) -> f64 {
        self.score_mult
    }

    #[inline]
    pub fn od_with(&self, od: f64, override_od: f64) -> f64 {
        if self.od_override {
            return crate::od_override::clamped(override_od);
        }
        let mut od = od;
        let mut i = 0;
        while i < self.od_hook_len as usize {
            if let Some(hook) = self.od_hooks[i] {
                od = hook(od);
            }
            i += 1;
        }
        od
    }

    #[inline]
    pub fn hp(&self, hp: f64) -> f64 {
        match self.hp_hook {
            Some(hook) => hook(hp),
            None => hp,
        }
    }

    #[inline]
    pub fn unranked(&self) -> bool {
        self.unranked
    }

    #[inline]
    pub fn active_health(&self) -> bool {
        self.rules & ModRule::ACTIVE_HEALTH != 0
    }

    #[inline]
    pub fn initial_hp(&self) -> f64 {
        if self.active_health() { 1.0 } else { 0.0 }
    }

    #[inline]
    pub fn no_fail(&self) -> bool {
        self.rules & ModRule::NO_FAIL != 0
    }

    #[inline]
    pub fn autoplay(&self) -> bool {
        self.rules & ModRule::AUTOPLAY != 0
    }

    #[inline]
    pub fn fails_below_half_hp(&self) -> bool {
        self.rules & (ModRule::NO_FAIL | ModRule::AUTOPLAY | ModRule::ACTIVE_HEALTH) == 0
    }

    #[inline]
    pub fn relax(&self) -> bool {
        self.rules & ModRule::RELAX != 0
    }

    #[inline]
    pub fn alternate(&self) -> bool {
        self.rules & ModRule::ALTERNATE != 0
    }

    #[inline]
    pub fn transform_judge(&self, judge: Judge) -> Judge {
        if judge == Judge::Ok && self.rules & ModRule::GREAT_OR_NOTHING != 0 {
            Judge::Miss
        } else {
            judge
        }
    }

    #[inline]
    pub fn fails_on_judge(&self, judge: Judge) -> bool {
        (judge == Judge::Miss && self.rules & ModRule::SUDDEN_DEATH != 0)
            || (judge != Judge::Great && self.rules & ModRule::PERFECT != 0)
    }

    #[inline]
    pub fn fails_on_bomb(&self) -> bool {
        self.rules & (ModRule::SUDDEN_DEATH | ModRule::PERFECT) != 0
    }

    #[inline]
    pub fn has_crumble(&self) -> bool {
        self.rules & ModRule::CRUMBLE != 0
    }

    #[inline]
    pub fn has_cracked(&self) -> bool {
        self.rules & ModRule::CRACKED != 0
    }

    #[inline]
    pub fn has_overtime(&self) -> bool {
        self.rules & ModRule::OVERTIME != 0
    }

    #[inline]
    pub fn has_shapeshift(&self) -> bool {
        self.rules & ModRule::SHAPESHIFT != 0
    }

    #[inline]
    pub fn has_roulette(&self) -> bool {
        self.speed_bake & SpeedBake::ROULETTE != 0
    }

    #[inline]
    pub fn has_drop(&self) -> bool {
        self.speed_bake & SpeedBake::DROP != 0
    }

    #[inline]
    pub fn has_decoy(&self) -> bool {
        self.rules & ModRule::DECOY != 0
    }

    #[inline]
    pub fn has_liar(&self) -> bool {
        self.rules & ModRule::LIAR != 0
    }

    #[inline]
    pub fn has_multiverse(&self) -> bool {
        self.rules & ModRule::MULTIVERSE != 0
    }

    #[inline]
    pub fn has_mirror(&self) -> bool {
        self.rules & ModRule::MIRROR != 0
    }

    #[inline]
    pub fn has_party(&self) -> bool {
        self.rules & ModRule::PARTY != 0
    }

    #[inline]
    pub fn has_crossfire(&self) -> bool {
        self.rules & ModRule::CROSSFIRE != 0
    }

    #[inline]
    pub fn has_radar(&self) -> bool {
        self.rules & ModRule::RADAR != 0
    }

    #[inline]
    pub fn has_tact(&self) -> bool {
        self.rules & ModRule::TACT != 0
    }

    #[inline]
    pub fn has_shatter(&self) -> bool {
        self.rules & ModRule::SHATTER != 0
    }

    #[inline]
    pub fn has_memory(&self) -> bool {
        self.rules & ModRule::MEMORY != 0
    }

    #[inline]
    pub fn has_hidden(&self) -> bool {
        self.rules & ModRule::HIDDEN != 0
    }

    #[inline]
    pub fn has_sudden(&self) -> bool {
        self.rules & ModRule::SUDDEN != 0
    }

    #[inline]
    pub fn has_blink(&self) -> bool {
        self.rules & ModRule::BLINK != 0
    }

    #[inline]
    pub fn has_colorless(&self) -> bool {
        self.rules & ModRule::COLORLESS != 0
    }

    #[inline]
    pub fn has_echo(&self) -> bool {
        self.rules & ModRule::ECHO != 0
    }

    #[inline]
    pub fn colorless_notes(&self) -> bool {
        self.rules & (ModRule::COLORLESS | ModRule::ECHO) != 0
    }

    #[inline]
    pub fn has_snake(&self) -> bool {
        self.rules & ModRule::SNAKE != 0
    }

    #[inline]
    pub fn has_tilt(&self) -> bool {
        self.rules & ModRule::TILT != 0
    }

    #[inline]
    pub fn has_spin(&self) -> bool {
        self.rules & ModRule::SPIN != 0
    }

    #[inline]
    pub fn has_mania(&self) -> bool {
        self.rules & ModRule::MANIA != 0
    }

    #[inline]
    pub fn has_barrel_roll(&self) -> bool {
        self.rules & ModRule::BARREL_ROLL != 0
    }

    #[inline]
    pub fn turns_playfield(&self) -> bool {
        self.rules
            & (ModRule::TILT
                | ModRule::SPIN
                | ModRule::MANIA
                | ModRule::BARREL_ROLL
                | ModRule::CROSSFIRE)
            != 0
    }

    #[inline]
    pub fn has_flashlight(&self) -> bool {
        self.rules & ModRule::FLASHLIGHT != 0
    }

    #[inline]
    pub fn has_spotlight(&self) -> bool {
        self.rules & ModRule::SPOTLIGHT != 0
    }

    #[inline]
    pub fn has_blackout(&self) -> bool {
        self.rules & ModRule::BLACKOUT != 0
    }

    #[inline]
    pub fn has_flip_flop(&self) -> bool {
        self.rules & ModRule::FLIP_FLOP != 0
    }

    #[inline]
    pub fn has_pulse(&self) -> bool {
        self.rules & ModRule::PULSE != 0
    }

    #[inline]
    pub fn has_stutter(&self) -> bool {
        self.rules & ModRule::STUTTER != 0
    }

    #[inline]
    pub fn has_panic(&self) -> bool {
        self.rules & ModRule::PANIC != 0
    }

    #[inline]
    pub fn has_mercy(&self) -> bool {
        self.rules & ModRule::MERCY != 0
    }

    #[inline]
    pub fn has_lag_spike(&self) -> bool {
        self.rules & ModRule::LAG_SPIKE != 0
    }

    #[inline]
    pub fn has_moonwalk(&self) -> bool {
        self.rules & ModRule::MOONWALK != 0
    }

    #[inline]
    pub fn has_portal(&self) -> bool {
        self.rules & ModRule::PORTAL != 0
    }

    #[inline]
    pub fn has_half(&self) -> bool {
        self.map_hooks & MapHook::HALF != 0
    }

    #[inline]
    pub fn has_swap(&self) -> bool {
        self.map_hooks & MapHook::SWAP != 0
    }

    #[inline]
    pub fn has_random(&self) -> bool {
        self.map_hooks & MapHook::RANDOM != 0
    }

    #[inline]
    pub fn affects_star_notes(&self) -> bool {
        self.map_hooks & (MapHook::HALF | MapHook::SWAP | MapHook::RANDOM) != 0
    }

    #[inline]
    pub fn has_note_transforms(&self) -> bool {
        self.map_hooks
            & (MapHook::SWAP | MapHook::RANDOM | MapHook::NO_FINISHERS | MapHook::ALL_BIG)
            != 0
    }

    #[inline]
    pub fn transform_hit_note(&self, kind: &mut Kind, big: &mut bool, time: f64, seed: u64) {
        if self.map_hooks & MapHook::SWAP != 0 {
            *kind = if *kind == Kind::Don {
                Kind::Kat
            } else {
                Kind::Don
            };
        }
        if self.map_hooks & MapHook::RANDOM != 0 {
            *kind = if crate::sim::random_don(time, seed) {
                Kind::Don
            } else {
                Kind::Kat
            };
        }
        if self.map_hooks & MapHook::NO_FINISHERS != 0 {
            *big = false;
        }
        if self.map_hooks & MapHook::ALL_BIG != 0 {
            *big = true;
        }
    }

    #[inline]
    pub(crate) fn speed_bake(&self) -> u32 {
        self.speed_bake
    }

    #[inline]
    pub fn has_speed_bake(&self) -> bool {
        self.speed_bake != 0
    }

    #[inline]
    pub fn scroll_curve_kind(&self) -> Option<ScrollCurve> {
        self.scroll_curve
    }

    #[inline]
    pub fn scroll_factor(&self, time: f64) -> f64 {
        let mut k = 1.0;
        if self.scroll_time & ScrollTime::WAVE != 0 {
            k *= 1.0 + 0.35 * (std::f64::consts::TAU * time / 4000.0).sin();
        }
        if self.scroll_time & ScrollTime::SV_CHAOS != 0 {
            k *= 0.7 + 0.6 * hash01(time);
        }
        k
    }

    #[inline]
    pub fn scroll_min_factor(&self) -> f64 {
        let mut k = 1.0;
        if self.scroll_time & ScrollTime::WAVE != 0 {
            k *= 0.65;
        }
        if self.scroll_time & ScrollTime::SV_CHAOS != 0 {
            k *= 0.7;
        }
        k
    }

    #[inline]
    pub fn scroll_curve(&self, u: f64) -> f64 {
        if !(0.0..=1.0).contains(&u) {
            return u;
        }
        match self.scroll_curve {
            Some(curve) => curve.apply(u),
            None => u,
        }
    }

    #[inline]
    pub fn rail_shape(&self) -> Option<RailShape> {
        self.rail_shape
    }

    #[inline]
    pub fn scroll_factor_for(mods: Mods, time: f64) -> f64 {
        let mut bits = mods.0 & SCROLL_TIME_MASK;
        if bits == 0 {
            return 1.0;
        }
        let mut flags = 0u8;
        while bits != 0 {
            let idx = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            flags |= DEFS[idx].scroll_time;
        }
        let mut k = 1.0;
        if flags & ScrollTime::WAVE != 0 {
            k *= 1.0 + 0.35 * (std::f64::consts::TAU * time / 4000.0).sin();
        }
        if flags & ScrollTime::SV_CHAOS != 0 {
            k *= 0.7 + 0.6 * hash01(time);
        }
        k
    }

    #[inline]
    pub fn scroll_min_factor_for(mods: Mods) -> f64 {
        let mut bits = mods.0 & SCROLL_TIME_MASK;
        if bits == 0 {
            return 1.0;
        }
        let mut flags = 0u8;
        while bits != 0 {
            let idx = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            flags |= DEFS[idx].scroll_time;
        }
        let mut k = 1.0;
        if flags & ScrollTime::WAVE != 0 {
            k *= 0.65;
        }
        if flags & ScrollTime::SV_CHAOS != 0 {
            k *= 0.7;
        }
        k
    }

    #[inline]
    pub fn scroll_curve_for(mods: Mods, u: f64) -> f64 {
        let bits = mods.0 & SCROLL_CURVE_MASK;
        if bits == 0 || !(0.0..=1.0).contains(&u) {
            return u;
        }
        let idx = bits.trailing_zeros() as usize;
        match DEFS[idx].scroll_curve {
            Some(curve) => curve.apply(u),
            None => u,
        }
    }

    #[inline]
    pub fn rail_shape_for(mods: Mods) -> Option<RailShape> {
        let bits = mods.0 & RAIL_MASK;
        if bits == 0 {
            return None;
        }
        DEFS[bits.trailing_zeros() as usize].rail_shape
    }

    #[inline]
    pub(super) fn rate_override_for(mods: Mods) -> Option<(f64, bool)> {
        let bits = mods.0 & RATE_MASK;
        if bits == 0 {
            return None;
        }
        DEFS[bits.trailing_zeros() as usize].rate_override
    }

    #[inline]
    pub(super) fn wind_for(mods: Mods) -> Option<f64> {
        let bits = mods.0 & WIND_MASK;
        if bits == 0 {
            return None;
        }
        DEFS[bits.trailing_zeros() as usize].wind_factor
    }

    #[inline]
    pub(super) fn od_with_for(mods: Mods, od: f64, override_od: f64) -> f64 {
        let mut bits = mods.0 & OD_MASK;
        if bits == 0 {
            return od;
        }
        let mut out = od;
        while bits != 0 {
            let idx = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            let def = DEFS[idx];
            if def.od_override {
                return crate::od_override::clamped(override_od);
            }
            if let Some(hook) = def.od_hook {
                out = hook(out);
            }
        }
        out
    }

    #[inline]
    pub(super) fn hp_for(mods: Mods, hp: f64) -> f64 {
        let bits = mods.0 & HP_MASK;
        if bits == 0 {
            return hp;
        }
        match DEFS[bits.trailing_zeros() as usize].hp_hook {
            Some(hook) => hook(hp),
            None => hp,
        }
    }

    #[inline]
    pub(super) fn scroll_mult_for(mods: Mods) -> f64 {
        let bits = mods.0 & SCROLL_MULT_MASK;
        if bits == 0 {
            return 1.0;
        }
        DEFS[bits.trailing_zeros() as usize]
            .scroll_mult
            .unwrap_or(1.0)
    }

    #[inline]
    pub(super) fn relax_for(mods: Mods) -> bool {
        mods.0 & RELAX_MASK != 0
    }

    pub fn speed_mods() -> impl Iterator<Item = Mod> {
        ALL.into_iter().filter(|&m| {
            let def = DEFS[m as usize];
            def.speed_bake != 0 || def.scroll_time != 0
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::beatmap;
    use crate::sim::{Game, SPEED_MODS, Silence};

    #[test]
    fn empty_pipeline_is_identity() {
        let p = ModPipeline::build(Mods::NONE);
        assert_eq!(p, ModPipeline::NONE);
        assert_eq!(p.mods(), Mods::NONE);
        assert_eq!(p.rate_override(), None);
        assert_eq!(p.speed(1.25, true), (1.25, true));
        assert_eq!(p.wind_factor(), None);
        assert_eq!(p.scroll_mult(), 1.0);
        assert_eq!(p.score_multiplier(), 1.0);
        assert_eq!(p.od_with(6.5, 9.0), 6.5);
        assert_eq!(p.hp(5.0), 5.0);
        assert!(!p.unranked());
        assert!(!p.active_health());
        assert_eq!(p.initial_hp(), 0.0);
        assert!(p.fails_below_half_hp());
        assert!(!p.autoplay());
        assert!(!p.relax());
        assert!(!p.alternate());
        assert_eq!(p.transform_judge(Judge::Ok), Judge::Ok);
        assert!(!p.fails_on_judge(Judge::Miss));
        assert!(!p.fails_on_bomb());
        assert!(!p.has_half());
        assert!(!p.has_note_transforms());
        assert!(!p.has_speed_bake());
        assert_eq!(p.scroll_factor(1234.0), 1.0);
        assert_eq!(p.scroll_min_factor(), 1.0);
        assert_eq!(p.scroll_curve(0.4), 0.4);
        assert_eq!(p.rail_shape(), None);
    }

    #[test]
    fn pipeline_matches_direct_mods_across_all_mods_and_stacks() {
        let mut cases: Vec<Mods> = ALL.into_iter().map(|m| Mods::NONE.flip(m)).collect();
        cases.extend([
            Mods::NONE,
            Mods::parse("HD,HR,DT,PR"),
            Mods::parse("EZ,HT,NF,GN"),
            Mods::parse("NC,PF,WV,CH,AC"),
            Mods::parse("DC,SD,SL,LF,EV,BR"),
            Mods::parse("OV,HR,PR,AT"),
            Mods::parse("AH,AL,CR,OT,SS"),
            Mods::parse("HA,SW,NB,CS,CC,GB,RL,SG,SR"),
            Mods::parse("RD,WU,MZ"),
            Mods::parse_set("EZ,HR,PR"),
            Mods::parse_set("AC,BR"),
            Mods::parse_set("ZZ,MZ"),
            Mods::parse_set("HT,DT"),
        ]);

        for mods in cases {
            let p = ModPipeline::build(mods);
            assert_eq!(p.mods(), mods);
            assert_eq!(p.rate_override(), mods.rate_override(), "{mods:?}");
            assert_eq!(p.speed(1.15, false), mods.speed(1.15, false), "{mods:?}");
            assert_eq!(p.wind_factor(), mods.wind(), "{mods:?}");
            assert_eq!(p.scroll_mult(), mods.scroll(), "{mods:?}");
            assert!(
                (p.score_multiplier() - mods.multiplier()).abs() < 1e-12,
                "{mods:?}"
            );
            assert_eq!(p.od_with(6.0, 14.5), mods.od_with(6.0, 14.5), "{mods:?}");
            assert_eq!(p.hp(6.0), mods.hp(6.0), "{mods:?}");
            assert_eq!(p.unranked(), mods.unranked(), "{mods:?}");
            assert_eq!(p.relax(), mods.relax(), "{mods:?}");
            assert_eq!(p.rail_shape(), RailShape::of(mods), "{mods:?}");
            assert_eq!(
                p.scroll_factor(1500.0),
                ModPipeline::scroll_factor_for(mods, 1500.0),
                "{mods:?}"
            );
            assert_eq!(
                p.scroll_min_factor(),
                ModPipeline::scroll_min_factor_for(mods),
                "{mods:?}"
            );
            for u in [-0.2, 0.0, 0.25, 0.5, 1.0, 1.3] {
                assert_eq!(
                    p.scroll_curve(u),
                    ModPipeline::scroll_curve_for(mods, u),
                    "{mods:?} u={u}"
                );
            }
        }
    }

    #[test]
    fn od_and_rate_hooks_apply_in_deterministic_order() {
        let ez_pr = ModPipeline::build(Mods::parse("EZ,PR"));
        assert_eq!(ez_pr.od_with(8.0, 10.0), 6.0);

        let hr_pr = ModPipeline::build(Mods::parse("HR,PR"));
        assert_eq!(hr_pr.od_with(5.0, 10.0), 9.0);
        assert_eq!(hr_pr.od_with(7.0, 10.0), 10.0);

        let stacked = ModPipeline::build(Mods::parse_set("EZ,HR,PR"));
        assert_eq!(
            stacked.od_with(6.0, 10.0),
            (6.0_f64 * 0.5 * 1.4 + 2.0).min(10.0)
        );

        let ov = ModPipeline::build(Mods::parse("OV,HR,PR"));
        assert_eq!(ov.od_with(5.0, 18.0), 18.0);
        assert_eq!(ov.od_with(5.0, 99.0), 20.0);
        assert_eq!(ov.od_with(5.0, -5.0), 0.0);

        assert_eq!(
            ModPipeline::build(Mods::parse("DT")).speed(0.8, false),
            (1.5, true)
        );
        assert_eq!(
            ModPipeline::build(Mods::parse("NC")).speed(0.8, true),
            (1.5, false)
        );
        assert_eq!(
            ModPipeline::build(Mods::parse("HT")).speed(1.2, false),
            (0.75, true)
        );
        assert_eq!(
            ModPipeline::build(Mods::parse("DC")).speed(1.2, true),
            (0.75, false)
        );
        assert_eq!(
            ModPipeline::build(Mods::parse("WU")).wind_factor(),
            Some(1.5)
        );
        assert_eq!(
            ModPipeline::build(Mods::parse("WD")).wind_factor(),
            Some(0.75)
        );
    }

    #[test]
    fn conflicting_bit_sets_pick_deterministic_registry_order() {
        let curve = ModPipeline::build(Mods::parse_set("BR,AC"));
        assert_eq!(curve.scroll_curve_kind(), Some(ScrollCurve::Accel));

        let rail = ModPipeline::build(Mods::parse_set("MZ,ZZ"));
        assert_eq!(rail.rail_shape(), Some(RailShape::Zigzag));

        let hp = ModPipeline::build(Mods::parse_set("HR,EZ"));
        assert_eq!(hp.hp(6.0), 3.0);
        assert_eq!(hp.scroll_mult(), 0.8);
    }

    #[test]
    fn judge_health_and_note_hooks_match_rules() {
        let gn = ModPipeline::build(Mods::parse("GN"));
        assert_eq!(gn.transform_judge(Judge::Great), Judge::Great);
        assert_eq!(gn.transform_judge(Judge::Ok), Judge::Miss);
        assert_eq!(gn.transform_judge(Judge::Miss), Judge::Miss);

        let sd = ModPipeline::build(Mods::parse("SD"));
        assert!(!sd.fails_on_judge(Judge::Great));
        assert!(!sd.fails_on_judge(Judge::Ok));
        assert!(sd.fails_on_judge(Judge::Miss));
        assert!(sd.fails_on_bomb());

        let pf = ModPipeline::build(Mods::parse("PF"));
        assert!(!pf.fails_on_judge(Judge::Great));
        assert!(pf.fails_on_judge(Judge::Ok));
        assert!(pf.fails_on_judge(Judge::Miss));
        assert!(pf.fails_on_bomb());

        for acronym in ["NF", "AT", "AH"] {
            assert!(!ModPipeline::build(Mods::parse(acronym)).fails_below_half_hp());
        }
        assert_eq!(ModPipeline::build(Mods::parse("AH")).initial_hp(), 1.0);

        let p = ModPipeline::build(Mods::parse("SW,AB"));
        let (mut kind, mut big) = (Kind::Don, false);
        p.transform_hit_note(&mut kind, &mut big, 1000.0, 0);
        assert_eq!((kind, big), (Kind::Kat, true));

        let nb = ModPipeline::build(Mods::parse("NB"));
        let (mut kind, mut big) = (Kind::Kat, true);
        nb.transform_hit_note(&mut kind, &mut big, 1000.0, 0);
        assert_eq!((kind, big), (Kind::Kat, false));
    }

    #[test]
    fn speed_mods_registry_matches_public_list() {
        let mut from_pipeline: Vec<Mod> = ModPipeline::speed_mods().collect();
        let mut from_sim: Vec<Mod> = SPEED_MODS.to_vec();
        from_pipeline.sort_by_key(|m| *m as u8);
        from_sim.sort_by_key(|m| *m as u8);
        assert_eq!(from_pipeline, from_sim);
    }

    #[test]
    fn game_set_mods_updates_pipeline() {
        let map = beatmap::calibration_map(500.0, 0, 8);
        let mut g = Game::with_mods(map, Arc::new(Silence), None, Mods::NONE);
        assert_eq!(g.pipeline(), ModPipeline::NONE);

        let mods = Mods::parse("HD,HR,SD");
        g.set_mods(mods);
        assert_eq!(g.pipeline(), ModPipeline::build(mods));
        assert!(g.pipeline().fails_on_judge(Judge::Miss));
    }

    #[test]
    fn playfield_and_visual_flags_match_direct_mods() {
        let mut cases: Vec<Mods> = ALL.into_iter().map(|m| Mods::NONE.flip(m)).collect();
        cases.extend([
            Mods::NONE,
            Mods::parse("HD,SU,BL,CL,EC"),
            Mods::parse("DY,LI,MV,MR,PY,XF"),
            Mods::parse("RA,TC,SH,MM,SK,PT"),
            Mods::parse("TL,SN,MN,BA,FL,SP,BO,FF"),
            Mods::parse("PU,ST,PN,MC,DR,LG,MW,RL,SS"),
        ]);

        for mods in cases {
            let p = ModPipeline::build(mods);
            assert_eq!(p.has_roulette(), mods.has(Mod::Roulette), "{mods:?}");
            assert_eq!(p.has_drop(), mods.has(Mod::Drop), "{mods:?}");
            assert_eq!(p.has_decoy(), mods.has(Mod::Decoy), "{mods:?}");
            assert_eq!(p.has_liar(), mods.has(Mod::Liar), "{mods:?}");
            assert_eq!(p.has_multiverse(), mods.has(Mod::Multiverse), "{mods:?}");
            assert_eq!(p.has_mirror(), mods.has(Mod::Mirror), "{mods:?}");
            assert_eq!(p.has_party(), mods.has(Mod::Party), "{mods:?}");
            assert_eq!(p.has_crossfire(), mods.has(Mod::Crossfire), "{mods:?}");
            assert_eq!(p.has_radar(), mods.has(Mod::Radar), "{mods:?}");
            assert_eq!(p.has_tact(), mods.has(Mod::Tact), "{mods:?}");
            assert_eq!(p.has_shatter(), mods.has(Mod::Shatter), "{mods:?}");
            assert_eq!(p.has_memory(), mods.has(Mod::Memory), "{mods:?}");
            assert_eq!(p.has_hidden(), mods.has(Mod::Hidden), "{mods:?}");
            assert_eq!(p.has_sudden(), mods.has(Mod::Sudden), "{mods:?}");
            assert_eq!(p.has_blink(), mods.has(Mod::Blink), "{mods:?}");
            assert_eq!(p.has_colorless(), mods.has(Mod::Colorless), "{mods:?}");
            assert_eq!(p.has_echo(), mods.has(Mod::Echo), "{mods:?}");
            assert_eq!(
                p.colorless_notes(),
                mods.has(Mod::Colorless) || mods.has(Mod::Echo),
                "{mods:?}"
            );
            assert_eq!(p.has_snake(), mods.has(Mod::Snake), "{mods:?}");
            assert_eq!(p.has_tilt(), mods.has(Mod::Tilt), "{mods:?}");
            assert_eq!(p.has_spin(), mods.has(Mod::Spin), "{mods:?}");
            assert_eq!(p.has_mania(), mods.has(Mod::Mania), "{mods:?}");
            assert_eq!(p.has_barrel_roll(), mods.has(Mod::BarrelRoll), "{mods:?}");
            assert_eq!(
                p.turns_playfield(),
                mods.has(Mod::Tilt)
                    || mods.has(Mod::Spin)
                    || mods.has(Mod::Mania)
                    || mods.has(Mod::BarrelRoll)
                    || mods.has(Mod::Crossfire),
                "{mods:?}"
            );
            assert_eq!(p.has_flashlight(), mods.has(Mod::Flashlight), "{mods:?}");
            assert_eq!(p.has_spotlight(), mods.has(Mod::Spotlight), "{mods:?}");
            assert_eq!(p.has_blackout(), mods.has(Mod::Blackout), "{mods:?}");
            assert_eq!(p.has_flip_flop(), mods.has(Mod::FlipFlop), "{mods:?}");
            assert_eq!(p.has_pulse(), mods.has(Mod::Pulse), "{mods:?}");
            assert_eq!(p.has_stutter(), mods.has(Mod::Stutter), "{mods:?}");
            assert_eq!(p.has_panic(), mods.has(Mod::Panic), "{mods:?}");
            assert_eq!(p.has_mercy(), mods.has(Mod::Mercy), "{mods:?}");
            assert_eq!(p.has_lag_spike(), mods.has(Mod::LagSpike), "{mods:?}");
            assert_eq!(p.has_moonwalk(), mods.has(Mod::Moonwalk), "{mods:?}");
            assert_eq!(p.has_shapeshift(), mods.has(Mod::Shapeshift), "{mods:?}");
            assert_eq!(p.has_portal(), mods.has(Mod::Portal), "{mods:?}");
        }
    }
}
