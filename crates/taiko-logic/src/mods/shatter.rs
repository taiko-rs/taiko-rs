use super::{Mod::Crossfire, ModDef, ModRule};

pub(super) const DEF: ModDef = ModDef {
    acronym: "SH",
    name: "Shatter",
    description: "The lane breaks into pieces that slide apart and back; further where streams are.",
    multiplier: 1.04,
    shuffle_cost: Some(1),
    conflicts: &[Crossfire],
    rules: ModRule::SHATTER,
    ..ModDef::DEFAULT
};
