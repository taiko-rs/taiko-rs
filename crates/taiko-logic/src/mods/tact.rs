use super::{
    Mod::{Pulse, Stutter},
    ModDef, ModRule,
};

pub(super) const DEF: ModDef = ModDef {
    acronym: "TC",
    name: "Tact",
    description: "Notes crawl through each bar, then rush to where they belong (C: how often).",
    multiplier: 1.06,
    shuffle_cost: Some(2),
    conflicts: &[Pulse, Stutter],
    in_rework: true,
    setup_tab: Some(3),
    rules: ModRule::TACT,
    ..ModDef::DEFAULT
};
