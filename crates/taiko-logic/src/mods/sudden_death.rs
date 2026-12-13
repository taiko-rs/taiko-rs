use super::{
    Mod::{ActiveHealth, Autoplay, NoFail, Perfect, Relax},
    ModDef, ModRule,
};

pub(super) const DEF: ModDef = ModDef {
    acronym: "SD",
    name: "Sudden Death",
    description: "The first miss fails the play.",
    multiplier: 1.0,
    shuffle_cost: None,
    conflicts: &[NoFail, Perfect, ActiveHealth, Relax, Autoplay],
    in_defense: false,
    rules: ModRule::SUDDEN_DEATH,
    ..ModDef::DEFAULT
};
