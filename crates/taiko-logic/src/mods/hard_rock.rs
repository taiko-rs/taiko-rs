use super::{Mod::Easy, ModDef};

pub(super) const DEF: ModDef = ModDef {
    acronym: "HR",
    name: "Hard Rock",
    description: "Tighter windows (OD x1.4), much faster notes, a stricter HP bar.",
    multiplier: 1.06,
    shuffle_cost: Some(2),
    conflicts: &[Easy],
    od_hook: Some(|od| (od * 1.4).min(10.0)),
    hp_hook: Some(|hp| (hp * 1.4).min(10.0)),
    scroll_mult: Some(1.4 * 4.0 / 3.0),
    ..ModDef::DEFAULT
};
