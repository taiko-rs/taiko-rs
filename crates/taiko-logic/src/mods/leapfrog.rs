use super::{ModDef, SpeedBake};

pub(super) const DEF: ModDef = ModDef {
    acronym: "LF",
    name: "Leapfrog",
    description: "Every other note is faster: pairs swap places on the way in.",
    multiplier: 1.06,
    shuffle_cost: Some(2),
    speed_bake: SpeedBake::LEAPFROG,
    ..ModDef::DEFAULT
};
