use super::{ModDef, SpeedBake};

pub(super) const DEF: ModDef = ModDef {
    acronym: "SL",
    name: "Split",
    description: "Dons are 20% faster and kats 15% slower: colours overtake each other.",
    multiplier: 1.06,
    shuffle_cost: Some(2),
    speed_bake: SpeedBake::SPLIT,
    ..ModDef::DEFAULT
};
