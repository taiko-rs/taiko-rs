use super::{
    Mod::{Stutter, Tact},
    ModDef, ModRule,
};

pub(super) const DEF: ModDef = ModDef {
    acronym: "PU",
    name: "Pulse",
    description: "Notes jump forward on every beat.",
    multiplier: 1.04,
    shuffle_cost: Some(1),
    // They all move notes in steps with the beat: one at a time.
    conflicts: &[Stutter, Tact],
    rules: ModRule::PULSE,
    ..ModDef::DEFAULT
};
