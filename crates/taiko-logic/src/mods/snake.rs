use super::{ModDef, ModRule};

pub(super) const DEF: ModDef = ModDef {
    acronym: "SK",
    name: "Snake",
    description: "Streams slither along the lane, triplets the other way; 1/1 notes fly straight.",
    multiplier: 1.04,
    shuffle_cost: Some(1),
    rules: ModRule::SNAKE,
    ..ModDef::DEFAULT
};
