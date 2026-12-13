use super::ModDef;

pub(super) const DEF: ModDef = ModDef {
    acronym: "CH",
    name: "SV Chaos",
    description: "Every note gets its own speed (+-30%): they overtake each other.",
    multiplier: 1.08,
    shuffle_cost: Some(2),
    in_rework: true,
    ..ModDef::DEFAULT
};
