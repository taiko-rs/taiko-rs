use super::ModDef;

pub(super) const DEF: ModDef = ModDef {
    acronym: "LI",
    name: "Liar",
    description: "Far off, triplets are spaced like 1/4s; their real spacing shows near the drum.",
    multiplier: 1.06,
    shuffle_cost: Some(1),
    obscures: true,
    ..ModDef::DEFAULT
};
