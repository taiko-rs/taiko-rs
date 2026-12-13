pub use taiko_logic::sim::*;

use std::sync::Arc;
use std::time::Instant;

use crate::beatmap::{self, Kind};
use crate::mods::ModPipeline;
use crate::multiverse::{self, Shape as NoteShape, Universe};
use crate::tko::runtime::NoteFx;
use taiko_logic::defense::DefenseItem;

mod field;
mod hud_draw;

pub use self::field::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// GREAT hits without their splash (no flash on the hit target, no "GREAT"), like osu! skins
    /// with an empty taiko-hit300: only OKs and misses stand out (Settings -> Playfield).
    pub hide_great: bool,
    pub hit_flash: bool,
    pub hit_fly_style: crate::config::HitFlyStyle,
    pub black_lane: bool,
    /// .tko notes drawn as what they are, whatever colour or size their map makes them show as
    /// (Settings -> Gameplay).
    pub true_notes: bool,
    pub note_colours: multiverse::Colours,
    /// The lane in this colour instead of its own or the skin's (the lobby's preview, in the
    /// lobby's tones).
    pub lane_colour: Option<u32>,
}

impl Default for Look {
    fn default() -> Look {
        Look {
            hide_great: true,
            hit_flash: true,
            hit_fly_style: crate::config::HitFlyStyle::Arc,
            black_lane: false,
            true_notes: false,
            note_colours: multiverse::Colours::CLASSIC,
            lane_colour: None,
        }
    }
}

thread_local! {
    static FRAME_LOOK: std::cell::Cell<Option<Look>> = const { std::cell::Cell::new(None) };
}

pub fn settings() -> Settings {
    Settings {
        shapeshift: crate::shapeshift::get(),
        tact: crate::tact::get(),
        od_override: crate::od_override::get(),
        log: crate::audiolog::sink(),
    }
}

/// This thread draws the playfield with `look` from now on (`None`: the configured note colours
/// and the defaults).
pub fn set_frame_look(look: Option<Look>) {
    FRAME_LOOK.with(|l| l.set(look));
}

/// Runs `f` with this thread drawing the playfield with `look`, then puts back the look it had.
pub fn with_look<R>(look: Look, f: impl FnOnce() -> R) -> R {
    let before = FRAME_LOOK.with(std::cell::Cell::get);
    FRAME_LOOK.with(|l| l.set(Some(look)));
    let out = f();
    FRAME_LOOK.with(|l| l.set(before));
    out
}

pub fn playfield_look() -> Look {
    FRAME_LOOK
        .with(std::cell::Cell::get)
        .unwrap_or_else(|| Look {
            note_colours: multiverse::configured_note_colours(),
            ..Look::default()
        })
}

pub fn note_colours() -> multiverse::Colours {
    playfield_look().note_colours
}

fn black_lane() -> bool {
    playfield_look().black_lane
}

#[cfg(test)]
mod tests;
