use super::{ModDef, SpeedBake};

pub(super) const DEF: ModDef = ModDef {
    acronym: "GB",
    name: "Gearbox",
    description: "Every beat of a bar shifts up a gear (+15%); the next bar starts over.",
    multiplier: 1.04,
    shuffle_cost: Some(1),
    speed_bake: SpeedBake::GEARBOX,
    ..ModDef::DEFAULT
};
