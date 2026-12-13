use super::{
    Mod::{ActiveHealth, Alternate, NoFail, Perfect, Relax, SuddenDeath},
    ModDef, ModRule,
};

pub(super) const DEF: ModDef = ModDef {
    acronym: "AT",
    name: "Autoplay",
    description: "Watch the map play itself.",
    multiplier: 1.0,
    shuffle_cost: None,
    conflicts: &[Relax, NoFail, SuddenDeath, Perfect, ActiveHealth, Alternate],
    in_defense: false,
    unranked: true,
    rules: ModRule::AUTOPLAY,
    ..ModDef::DEFAULT
};
