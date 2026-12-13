use super::{Mod::Mercy, ModDef, ModRule};

pub(super) const DEF: ModDef = ModDef {
    acronym: "PN",
    name: "Panic",
    description: "Every miss makes notes 15% faster for 4 seconds; misses stack.",
    multiplier: 1.04,
    shuffle_cost: Some(2),
    conflicts: &[Mercy],
    rules: ModRule::PANIC,
    ..ModDef::DEFAULT
};
