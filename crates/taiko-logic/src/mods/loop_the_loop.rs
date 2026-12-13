use crate::sim::RailShape;

use super::{
    Mod::{
        Crossfire, Echo, Elbow, Loop, Mania, Maze, Multiverse, Shapeshift, Spin, Spiral, UTurn,
        Zigzag,
    },
    ModDef,
};

pub(super) const DEF: ModDef = ModDef {
    acronym: "LP",
    name: "Loop",
    description: "The lane has a loop-the-loop in the middle.",
    multiplier: 1.04,
    shuffle_cost: Some(1),
    conflicts: &[
        Zigzag, UTurn, Spiral, Loop, Elbow, Maze, Shapeshift, Mania, Spin, Multiverse, Crossfire,
        Echo,
    ],
    rail_shape: Some(RailShape::Loop),
    ..ModDef::DEFAULT
};
