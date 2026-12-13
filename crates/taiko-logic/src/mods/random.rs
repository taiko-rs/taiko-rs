use super::{MapHook, Mod::Swap, ModDef};

pub(super) const DEF: ModDef = ModDef {
    acronym: "RD",
    name: "Random",
    description: "Every note gets a random colour.",
    multiplier: 1.04,
    shuffle_cost: Some(2),
    conflicts: &[Swap],
    setup_tab: Some(0),
    map_hooks: MapHook::RANDOM,
    ..ModDef::DEFAULT
};
