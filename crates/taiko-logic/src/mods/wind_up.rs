use super::{
    Mod::{Daycore, DoubleTime, HalfTime, Nightcore, WindDown, WindUp},
    ModDef,
};

pub(super) const DEF: ModDef = ModDef {
    acronym: "WU",
    name: "Wind Up",
    description: "The song speeds up from 1.0x to 1.5x of your speed.",
    multiplier: 1.06,
    shuffle_cost: Some(2),
    conflicts: &[HalfTime, Daycore, DoubleTime, Nightcore, WindUp, WindDown],
    lobby_wide: true,
    wind_factor: Some(1.5),
    ..ModDef::DEFAULT
};
