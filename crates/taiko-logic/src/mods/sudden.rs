use super::{
    Mod::{Hidden, Memory, Radar},
    ModDef, ModRule,
};

pub(super) const DEF: ModDef = ModDef {
    acronym: "SU",
    name: "Sudden",
    description: "Notes only show up close to the drum.",
    multiplier: 1.06,
    shuffle_cost: Some(2),
    conflicts: &[Hidden, Memory, Radar],
    obscures: true,
    rules: ModRule::SUDDEN,
    ..ModDef::DEFAULT
};
