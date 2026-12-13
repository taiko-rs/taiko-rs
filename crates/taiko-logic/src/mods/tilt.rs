use super::{Mod::Multiverse, ModDef, ModRule};

pub(super) const DEF: ModDef = ModDef {
    acronym: "TL",
    name: "Tilt",
    description: "The lane rocks from side to side with the beat.",
    multiplier: 1.02,
    shuffle_cost: Some(1),
    // Its playfields are small windows side by side: nothing may move them off their spots,
    // light only one of them or take its colours away.
    conflicts: &[Multiverse],
    rules: ModRule::TILT,
    ..ModDef::DEFAULT
};
