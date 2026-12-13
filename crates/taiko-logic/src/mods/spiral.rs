use crate::sim::RailShape;

use super::{
    Mod::{
        Crossfire, Echo, Elbow, Loop, Mania, Maze, Multiverse, Shapeshift, Spin, Spiral, UTurn,
        Zigzag,
    },
    ModDef,
};

pub(super) const DEF: ModDef = ModDef {
    acronym: "SI",
    name: "Spiral",
    description: "The lane coils into a spiral; notes wind their way in.",
    multiplier: 1.06,
    shuffle_cost: Some(2),
    conflicts: &[
        Zigzag, UTurn, Spiral, Loop, Elbow, Maze, Shapeshift, Mania, Spin, Multiverse, Crossfire,
        Echo,
    ],
    rail_shape: Some(RailShape::Spiral),
    ..ModDef::DEFAULT
};
