use super::{ModDef, ModRule};

pub(super) const DEF: ModDef = ModDef {
    acronym: "OT",
    name: "Overtime",
    description: "It's me.",
    multiplier: 1.0,
    shuffle_cost: None,
    rules: ModRule::OVERTIME,
    ..ModDef::DEFAULT
};
