use super::{ModDef, SpeedBake};

pub(super) const DEF: ModDef = ModDef {
    acronym: "RL",
    name: "Roulette",
    description: "Every 4 bars a random speed (0.5x-2x); a marker shows where it changes.",
    multiplier: 1.06,
    shuffle_cost: Some(2),
    speed_bake: SpeedBake::ROULETTE,
    ..ModDef::DEFAULT
};
