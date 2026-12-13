use super::{MapHook, Mod::NoFinishers, ModDef};

pub(super) const DEF: ModDef = ModDef {
    acronym: "AB",
    name: "All Big",
    description: "Every don and kat is a big note.",
    multiplier: 1.02,
    shuffle_cost: Some(1),
    conflicts: &[NoFinishers],
    map_hooks: MapHook::ALL_BIG,
    ..ModDef::DEFAULT
};
