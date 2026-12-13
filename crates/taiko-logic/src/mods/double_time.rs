use super::{
    Mod::{Daycore, DoubleTime, HalfTime, Nightcore, WindDown, WindUp},
    ModDef,
};

pub(super) const DEF: ModDef = ModDef {
    acronym: "DT",
    name: "Double Time",
    description: "1.5x speed, same pitch.",
    multiplier: 1.12,
    shuffle_cost: Some(3),
    conflicts: &[HalfTime, Daycore, DoubleTime, Nightcore, WindUp, WindDown],
    lobby_wide: true,
    rate_override: Some((1.5, true)),
    ..ModDef::DEFAULT
};
