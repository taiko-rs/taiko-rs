use super::{
    Mod::{Cracked, Crossfire},
    ModDef, ModRule,
};

pub(super) const DEF: ModDef = ModDef {
    acronym: "CR",
    name: "Crumble",
    description: "Hits knock pieces out of the lane, harder as the combo grows; a miss puts them back.",
    multiplier: 1.04,
    shuffle_cost: Some(1),
    conflicts: &[Cracked, Crossfire],
    rules: ModRule::CRUMBLE,
    ..ModDef::DEFAULT
};
