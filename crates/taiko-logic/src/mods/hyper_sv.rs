use super::{
    Mod::{AntiSv, ConstantSpeed},
    ModDef, SpeedBake,
};

pub(super) const DEF: ModDef = ModDef {
    acronym: "HS",
    name: "Hyper SV",
    description: "The map's speed changes are exaggerated: 1.5x becomes 2.25x.",
    multiplier: 1.06,
    shuffle_cost: Some(2),
    conflicts: &[AntiSv, ConstantSpeed],
    speed_bake: SpeedBake::HYPER_SV,
    ..ModDef::DEFAULT
};
