use super::{ModDef, ModRule};

pub(super) const DEF: ModDef = ModDef {
    acronym: "FF",
    name: "Flip Flop",
    description: "Every 8 bars the lane flips over to the other side.",
    multiplier: 1.04,
    shuffle_cost: Some(2),
    rules: ModRule::FLIP_FLOP,
    ..ModDef::DEFAULT
};
