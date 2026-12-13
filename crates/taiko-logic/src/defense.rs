use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Defense {
    pub lives: u32,
    pub bars: u32,
    #[serde(default = "two")]
    pub tag_ins: u32,
    #[serde(default = "yes")]
    pub shop: bool,
    #[serde(default = "yes")]
    pub maze: bool,
}

fn two() -> u32 {
    2
}

fn yes() -> bool {
    true
}

impl Defense {
    /// `TAG_INS`: `0` disables tag-ins.
    pub const LIVES: [u32; 4] = [10, 25, 50, 100];
    pub const BARS: [u32; 4] = [4, 8, 16, 32];
    pub const TAG_INS: [u32; 5] = [0, 1, 2, 3, 5];
    pub const DEFAULT: Defense = Defense {
        lives: 25,
        bars: 8,
        tag_ins: 2,
        shop: true,
        maze: true,
    };
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefenseItem {
    Slow,
    Shield,
    Heal,
    DonTower,
    KatTower,
}

impl DefenseItem {
    pub const ALL: [DefenseItem; 5] = [
        DefenseItem::Slow,
        DefenseItem::Shield,
        DefenseItem::Heal,
        DefenseItem::DonTower,
        DefenseItem::KatTower,
    ];

    pub fn price(self, team: &TeamState) -> u32 {
        let scale = 25.0 / team.max.max(1) as f64;
        let to5 = |g: f64| ((g / 5.0).round() * 5.0).max(5.0) as u32;
        match self {
            DefenseItem::Slow => 40,
            DefenseItem::Shield => to5((60.0 * scale).max(15.0) * 1.6f64.powi(team.shields as i32)),
            DefenseItem::Heal => to5(80.0 * scale * 1.6f64.powi(team.heals as i32)),
            DefenseItem::DonTower | DefenseItem::KatTower => {
                to5(120.0 * 1.5f64.powi(team.tower_buys as i32))
            }
        }
    }
}

pub const SHIELD_CHARGES: u32 = 3;
pub const TOWER_BARS: usize = 4;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub enum DefenseAct {
    Buy {
        item: DefenseItem,
        /// Map time (ms) on the buyer's clock.
        at: f64,
        /// Map time a tower stops shooting at (`0` for non-tower items).
        #[serde(default)]
        until: f64,
    },
    TagIn {
        at: f64,
    },
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TeamState {
    pub lives: u32,
    pub max: u32,
    pub gold: u32,
    pub shield: u32,
    pub towers: u32,
    #[serde(default)]
    pub heals: u32,
    #[serde(default)]
    pub shields: u32,
    #[serde(default)]
    pub tower_buys: u32,
}
