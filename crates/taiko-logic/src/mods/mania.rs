use super::{
    Mod::{
        Crossfire, Echo, Elbow, Loop, Maze, Multiverse, Shapeshift, Spin, Spiral, UTurn, Zigzag,
    },
    ModDef, ModRule,
};

pub(super) const DEF: ModDef = ModDef {
    acronym: "MN",
    name: "Mania",
    description: "The lane stands up: notes fall down onto the drum.",
    multiplier: 1.02,
    shuffle_cost: Some(1),
    conflicts: &[
        Spin, Zigzag, UTurn, Spiral, Loop, Elbow, Maze, Shapeshift, Multiverse, Crossfire, Echo,
    ],
    rules: ModRule::MANIA,
    ..ModDef::DEFAULT
};
