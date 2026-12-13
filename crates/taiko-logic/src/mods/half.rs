use super::{MapHook, ModDef};

pub(super) const DEF: ModDef = ModDef {
    acronym: "HA",
    name: "Half Notes",
    description: "Streams lose their finest notes, on the beat. For learning hard maps.",
    multiplier: 0.5,
    shuffle_cost: Some(-3),
    map_hooks: MapHook::HALF,
    ..ModDef::DEFAULT
};
