use super::{
    Mod::{AntiSv, ConstantSpeed},
    ModDef,
};

pub(super) const DEF: ModDef = ModDef {
    acronym: "HS",
    name: "Hyper SV",
    description: "The map's speed changes are exaggerated: 1.5x becomes 2.25x.",
    multiplier: 1.06,
    shuffle_cost: Some(2),
    conflicts: &[AntiSv, ConstantSpeed],
    ..ModDef::DEFAULT
};
