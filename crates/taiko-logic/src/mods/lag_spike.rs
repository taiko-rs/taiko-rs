use super::{ModDef, ModRule};

pub(super) const DEF: ModDef = ModDef {
    acronym: "LG",
    name: "Lag Spike",
    description: "The lane freezes now and then, then skips ahead. Like a bad stream.",
    multiplier: 1.06,
    shuffle_cost: Some(2),
    rules: ModRule::LAG_SPIKE,
    ..ModDef::DEFAULT
};
