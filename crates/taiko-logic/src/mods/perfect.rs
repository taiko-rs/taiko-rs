use super::{
    Mod::{ActiveHealth, Autoplay, NoFail, Relax, SuddenDeath},
    ModDef, ModRule,
};

pub(super) const DEF: ModDef = ModDef {
    acronym: "PF",
    name: "Perfect",
    description: "Anything but a GREAT fails the play.",
    multiplier: 1.0,
    shuffle_cost: None,
    conflicts: &[NoFail, SuddenDeath, ActiveHealth, Relax, Autoplay],
    in_defense: false,
    rules: ModRule::PERFECT,
    ..ModDef::DEFAULT
};
