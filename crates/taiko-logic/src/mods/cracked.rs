use super::{
    Mod::{Crossfire, Crumble},
    ModDef,
};

pub(super) const DEF: ModDef = ModDef {
    acronym: "CK",
    name: "Cracked",
    description: "Every miss cracks the lane and knocks a piece out of line; 50 hits mend it.",
    multiplier: 1.02,
    shuffle_cost: Some(1),
    conflicts: &[Crumble, Crossfire],
    ..ModDef::DEFAULT
};
