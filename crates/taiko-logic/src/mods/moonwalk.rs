use super::{ModDef, ModRule};

pub(super) const DEF: ModDef = ModDef {
    acronym: "MW",
    name: "Moonwalk",
    description: "On every bar the notes slide backwards for a moment.",
    multiplier: 1.06,
    shuffle_cost: Some(2),
    rules: ModRule::MOONWALK,
    ..ModDef::DEFAULT
};
