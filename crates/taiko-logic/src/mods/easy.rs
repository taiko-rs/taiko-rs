use super::{Mod::HardRock, ModDef};

pub(super) const DEF: ModDef = ModDef {
    acronym: "EZ",
    name: "Easy",
    description: "Wider timing windows (OD x0.5), slower notes, a kinder HP bar.",
    multiplier: 0.5,
    shuffle_cost: Some(-2),
    conflicts: &[HardRock],
    od_hook: Some(|od| od * 0.5),
    hp_hook: Some(|hp| hp * 0.5),
    scroll_mult: Some(0.8),
    ..ModDef::DEFAULT
};
