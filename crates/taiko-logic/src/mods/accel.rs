use super::{Mod::Brake, ModDef, ScrollCurve};

pub(super) const DEF: ModDef = ModDef {
    acronym: "AC",
    name: "Accel",
    description: "Notes start slow and rush in near the drum.",
    multiplier: 1.04,
    shuffle_cost: Some(1),
    conflicts: &[Brake],
    scroll_curve: Some(ScrollCurve::Accel),
    ..ModDef::DEFAULT
};
