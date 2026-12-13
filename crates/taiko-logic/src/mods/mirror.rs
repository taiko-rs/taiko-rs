use super::{ModDef, ModRule};

pub(super) const DEF: ModDef = ModDef {
    acronym: "MR",
    name: "Mirror",
    description: "The lane is flipped: notes come from the left.",
    multiplier: 1.02,
    shuffle_cost: Some(1),
    in_rework: true,
    rules: ModRule::MIRROR,
    ..ModDef::DEFAULT
};
