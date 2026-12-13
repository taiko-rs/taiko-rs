use super::ModDef;

pub(super) const DEF: ModDef = ModDef {
    acronym: "PR",
    name: "Precise",
    description: "OD +2.",
    multiplier: 1.06,
    shuffle_cost: Some(1),
    od_hook: Some(|od| (od + 2.0).min(10.0)),
    ..ModDef::DEFAULT
};
