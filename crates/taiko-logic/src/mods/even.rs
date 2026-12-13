use super::{ModDef, SpeedBake};

pub(super) const DEF: ModDef = ModDef {
    acronym: "EV",
    name: "Even",
    description: "Notes are evenly spaced: bursts fly in fast, slow parts crawl. Play by ear.",
    multiplier: 1.08,
    shuffle_cost: Some(2),
    speed_bake: SpeedBake::EVEN,
    ..ModDef::DEFAULT
};
