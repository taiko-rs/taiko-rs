use super::{
    Mod::{Autoplay, Relax},
    ModDef, ModRule,
};

pub(super) const DEF: ModDef = ModDef {
    acronym: "AL",
    name: "Alternate",
    description: "Hands must alternate; either may follow a finisher, drumroll or swell.",
    multiplier: 1.06,
    shuffle_cost: Some(2),
    conflicts: &[Relax, Autoplay],
    rules: ModRule::ALTERNATE,
    ..ModDef::DEFAULT
};
