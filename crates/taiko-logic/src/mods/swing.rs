use super::{ModDef, SpeedBake};

pub(super) const DEF: ModDef = ModDef {
    acronym: "SG",
    name: "Swing",
    description: "Notes on the beat are faster, notes between beats slower.",
    multiplier: 1.04,
    shuffle_cost: Some(1),
    speed_bake: SpeedBake::SWING,
    ..ModDef::DEFAULT
};
