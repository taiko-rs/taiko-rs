mod archive;
mod checksums;
mod fetch;
mod jobs;
mod media;
mod mirrors;
mod search;
#[cfg(test)]
mod tests;
mod types;

use std::time::Duration;

pub(crate) use archive::put_aside;
pub use archive::{
    MAX_HOST_MAP, PART_BYTES, TJA_NOT_PASSED, archive_manifest, archive_maps, base64_decode,
    base64_encode, is_custom_archive, is_set_folder, pack_folder, pack_tja, partial_of,
    safe_folder_name, set_id_of_folder, unpack,
};
#[cfg(test)]
pub(crate) use checksums::update_from_osu;
pub use checksums::{LocalDiff, freshest_checksums, is_osus, md5_hex, outdated, set_checksums};
pub use fetch::CANCELLED;
pub(crate) use fetch::download_to;
pub use jobs::{
    Job, import, import_custom, receive, start, start_custom, start_custom_update, start_update,
};
pub(crate) use jobs::{download_text, fetch_set, lobby_set, map_download};
pub use media::{CLIP_PREFIX, clip_in, cover_name, covers_dir, fetch_cover, fetch_preview};
#[cfg(test)]
pub(crate) use mirrors::mirror_cooling;
pub(crate) use search::matches_set;
pub use search::{loved_here, search, set_by_id, set_status, sort_sets};
pub use types::{Category, CustomSet, Diff, OsuGenre, OsuLanguage, SearchFilter, SetInfo, SortKey};

#[allow(unused_imports)]
pub use archive::{SET_ASIDE, is_set_file};
#[allow(unused_imports)]
pub(crate) use checksums::{Check, checksums_from, update_from_mirrors};
#[allow(unused_imports)]
pub use checksums::{OnlineDiff, OnlineSet, is_own};
#[allow(unused_imports)]
pub(crate) use fetch::{SpeedPolicy, fetch, fetch_with_policy};
#[allow(unused_imports)]
pub use media::FULL_PREVIEW_PREFIX;
#[allow(unused_imports)]
pub(crate) use mirrors::{FailureKind, Mirror, MirrorRouter, SearchStyle};
#[allow(unused_imports)]
pub use search::PAGE;
#[allow(unused_imports)]
pub(crate) use search::{search_status_from, set_status_from};

pub(super) const USER_AGENT: &str = concat!(
    "taiko-rs/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/taiko-rs/taiko-rs)"
);

pub(super) fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_per_read(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .into()
}
