use super::{
    Mod::{ActiveHealth, Autoplay, Perfect, Relax, SuddenDeath},
    ModDef, ModRule,
};

pub(super) const DEF: ModDef = ModDef {
    acronym: "NF",
    name: "No Fail",
    description: "You can't fail, whatever the HP bar says.",
    multiplier: 0.5,
    shuffle_cost: Some(0),
    conflicts: &[SuddenDeath, Perfect, ActiveHealth, Relax, Autoplay],
    in_defense: false,
    rules: ModRule::NO_FAIL,
    ..ModDef::DEFAULT
};
