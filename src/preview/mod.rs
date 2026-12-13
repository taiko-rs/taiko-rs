//! Song select preview: the selected map's background, its music from the preview point, and a
//! live autoplay of the selected difficulty with its details, all loaded in the background.

mod bare;
mod classic;
mod panel;
mod playback;
mod reach;
#[cfg(test)]
mod tests;
mod timeline;
mod types;

pub use crate::config::PREVIEW_SIZE;
pub use bare::compact_head;
#[allow(unused_imports)]
pub(crate) use bare::{BANNER_LOOK, banner, bare_lane_end, bare_notes_end, preview_look};
pub use panel::Split;
#[allow(unused_imports)]
pub(crate) use panel::SplitLane;
pub use playback::audio_path;
pub(crate) use playback::background_path;
#[allow(unused_imports)]
pub(crate) use reach::{lane_reach, tko_reach};
#[allow(unused_imports)]
pub use timeline::END_MARKER;
pub use timeline::{MARKER, strain_colour};
#[allow(unused_imports)]
pub use types::{Details, Image};
#[allow(unused_imports)]
pub(crate) use types::{LoadedStats, left_out_text};
pub use types::{PpSim, Preview};
