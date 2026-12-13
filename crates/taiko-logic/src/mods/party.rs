use super::ModDef;

pub(super) const DEF: ModDef = ModDef {
    acronym: "PY",
    name: "Party",
    description: "Everything flashy at once; notes pulse to their own rhythm, 1/4s four times a beat.",
    multiplier: 1.02,
    shuffle_cost: Some(1),
    ..ModDef::DEFAULT
};
