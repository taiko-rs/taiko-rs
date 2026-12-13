use super::{
    Mod::{Autoplay, NoFail, Perfect, Relax, SuddenDeath},
    ModDef, ModRule,
};

pub(super) const DEF: ModDef = ModDef {
    acronym: "AH",
    name: "Active Health",
    description: "Start at full HP. Misses drain it and hitting 0% fails immediately.",
    multiplier: 1.0,
    shuffle_cost: None,
    conflicts: &[NoFail, SuddenDeath, Perfect, Relax, Autoplay],
    in_defense: false,
    rules: ModRule::ACTIVE_HEALTH,
    ..ModDef::DEFAULT
};
