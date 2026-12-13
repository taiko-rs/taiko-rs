use super::{
    Mod::{Hidden, Radar, Sudden},
    ModDef, ModRule,
};

pub(super) const DEF: ModDef = ModDef {
    acronym: "MM",
    name: "Memory",
    description: "Notes are only shown for the first 15 seconds.",
    multiplier: 1.1,
    shuffle_cost: None,
    conflicts: &[Hidden, Sudden, Radar],
    rules: ModRule::MEMORY,
    ..ModDef::DEFAULT
};
