use super::{
    Mod::{
        Crossfire, Echo, Elbow, Loop, Mania, Maze, Multiverse, Shapeshift, Spiral, UTurn, Zigzag,
    },
    ModDef, ModRule,
};

pub(super) const DEF: ModDef = ModDef {
    acronym: "SN",
    name: "Spin",
    description: "The lane moves to the middle and turns full circle every 24 seconds.",
    multiplier: 1.06,
    shuffle_cost: Some(2),
    conflicts: &[
        Mania, Zigzag, UTurn, Spiral, Loop, Elbow, Maze, Shapeshift, Multiverse, Crossfire, Echo,
    ],
    in_rework: true,
    rules: ModRule::SPIN,
    ..ModDef::DEFAULT
};
