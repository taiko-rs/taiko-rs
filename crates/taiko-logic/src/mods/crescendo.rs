use super::{ModDef, SpeedBake};

pub(super) const DEF: ModDef = ModDef {
    acronym: "CC",
    name: "Crescendo",
    description: "Notes speed up steadily over the map, from 0.8x to 1.6x.",
    multiplier: 1.04,
    shuffle_cost: Some(1),
    speed_bake: SpeedBake::CRESCENDO,
    ..ModDef::DEFAULT
};
