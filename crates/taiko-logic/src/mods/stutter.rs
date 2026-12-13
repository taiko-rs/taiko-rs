use super::{
    Mod::{Pulse, Tact},
    ModDef, ModRule,
};

pub(super) const DEF: ModDef = ModDef {
    acronym: "ST",
    name: "Stutter",
    description: "Notes freeze for half a beat, then catch up.",
    multiplier: 1.06,
    shuffle_cost: Some(2),
    conflicts: &[Pulse, Tact],
    rules: ModRule::STUTTER,
    ..ModDef::DEFAULT
};
