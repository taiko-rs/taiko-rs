use std::sync::Arc;

use super::*;
use crate::beatmap;
use crate::mods::Mods;

pub fn game() -> Game {
    let map = beatmap::calibration_map(500.0, 0, 64);
    Game::new(map, Arc::new(Silence), None)
}

pub fn modded(mods: &str) -> Game {
    let map = beatmap::calibration_map(500.0, 0, 64);
    Game::with_mods(map, Arc::new(Silence), None, Mods::parse(mods))
}

/// Hits every note `err` ms off, then advances past the end.
pub fn play_all(g: &mut Game, err: f64) {
    let times: Vec<f64> = g.map.notes.iter().map(|n| n.time).collect();
    for t in times {
        g.press_at(1, t + err, None);
    }
    let end = g.end_time + 2000.0;
    g.set_time(end);
}

pub fn kiai_game(mods: &str) -> Game {
    let mut map = beatmap::calibration_map(500.0, 0, 64);
    let cp = map.control_points[0];
    map.control_points.push(beatmap::ControlPoint {
        time: 8000.0,
        kiai: true,
        ..cp
    });
    Game::with_mods(map, Arc::new(Silence), None, Mods::parse(mods))
}

pub fn quiet_game(osu: &str) -> Game {
    Game::new(beatmap::parse_raw(osu), Arc::new(Silence), None)
}

pub fn defense_game(team: usize) -> Game {
    let map = beatmap::calibration_map(500.0, 0, 64);
    let mut g = Game::new(map, Arc::new(Silence), None);
    let team = (0..team as u32).map(|k| (k + 1, format!("p{k}"))).collect();
    g.set_defense(
        team,
        1,
        Defense {
            lives: 25,
            bars: 4,
            ..Defense::DEFAULT
        },
    );
    g
}

impl Game {
    pub fn live_pp_busy(&self) -> bool {
        self.live_pp.as_ref().is_some_and(|l| l.is_busy())
    }

    /// Sets map time in ms without triggering playback steps (`set_time`).
    pub fn put_at(&mut self, t: f64) {
        self.time = t;
    }

    pub fn stats_mut(&mut self) -> &mut Stats {
        &mut self.stats
    }

    pub fn set_live_pp_value(&mut self, pp: Option<f64>) {
        self.live_pp_value = pp;
    }

    pub fn set_offset(&mut self, offset: f64) {
        self.offset = offset;
    }

    pub fn set_held(&mut self, held: bool) {
        self.held = held;
    }

    pub fn set_played_ms(&mut self, ms: f64) {
        self.played_ms = ms;
    }

    pub fn set_paused(&mut self, paused: Option<usize>) {
        self.phase = match paused {
            Some(item) => PlayPhase::Paused {
                item,
                at: Instant::now(),
                resuming: None,
            },
            None => PlayPhase::Active,
        };
    }
}
