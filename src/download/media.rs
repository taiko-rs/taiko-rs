use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::USER_AGENT;
use super::mirrors::{
    FailureKind, MIRRORS, MirrorRouter, classify_ureq_error, is_known_mirror, ordered_full_mirrors,
    router,
};
use super::types::SetInfo;

/// Preview clips are saved under this name; the preview treats such audio as a short clip
/// that starts at the map's preview point.
pub const CLIP_PREFIX: &str = "taiko-rs-preview-clip";

/// Preview audio that starts at 0:00 of the track (e.g. catboy.best's 30 s clip or osu.direct's
/// full track) is saved under this name so the preview seeks to the map's preview point instead of
/// shifting 0:00 onto it.
pub const FULL_PREVIEW_PREFIX: &str = "taiko-rs-preview-full";

/// Mirror URLs for a preview's `.osu` file, in adaptive health order.
pub(super) fn preview_osu_sources(beatmap: u32) -> Vec<(&'static str, String)> {
    // Three mirrors at most: each may take the whole timeout, and a preview that waits too long
    // is no preview.
    ordered_full_mirrors()
        .into_iter()
        .take(3)
        .map(|idx| {
            let m = &MIRRORS[idx];
            (m.name, format!("{}{beatmap}", m.osu))
        })
        .collect()
}

/// Mirror URLs for a set's preview audio clip (never hits `b.ppy.sh`), ordered by adaptive mirror
/// health. Dedicated short preview endpoints come first; `osu.direct`'s full-track audio endpoint
/// is kept as a last-resort fallback. The bool is `true` when the audio starts at the map's
/// `PreviewTime` (`CLIP_PREFIX`) and `false` when it starts at 0:00 (`FULL_PREVIEW_PREFIX`).
pub(super) fn preview_clip_sources(set: u32, beatmap: u32) -> Vec<(&'static str, String, bool)> {
    preview_clip_sources_with(router(), set, beatmap)
}

pub(super) fn preview_clip_sources_with(
    router: &Mutex<MirrorRouter>,
    set: u32,
    beatmap: u32,
) -> Vec<(&'static str, String, bool)> {
    let previews = [
        (
            "mirror.hinamizawa.ai",
            format!("https://mirror.hinamizawa.ai/v3/osu/music/preview/{set}"),
            true,
        ),
        (
            "catboy.best",
            format!("https://catboy.best/preview/audio/{set}?set=1"),
            false,
        ),
    ];
    let names: [&str; 2] = [previews[0].0, previews[1].0];
    let order = router
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .ordered(&names, Instant::now());
    let mut out: Vec<(&'static str, String, bool)> = order
        .into_iter()
        .map(|i| (previews[i].0, previews[i].1.clone(), previews[i].2))
        .collect();
    if beatmap > 0 {
        out.push((
            "osu.direct",
            format!("https://osu.direct/api/media/audio/{beatmap}"),
            false,
        ));
    }
    out
}

/// Mirror URLs for a set's cover/background image (never hits `assets.ppy.sh`), ordered by
/// adaptive mirror health.
pub(super) fn cover_sources(set: u32, beatmap: Option<u32>) -> Vec<(&'static str, String)> {
    cover_sources_with(router(), set, beatmap)
}

pub(super) fn cover_sources_with(
    router: &Mutex<MirrorRouter>,
    set: u32,
    beatmap: Option<u32>,
) -> Vec<(&'static str, String)> {
    let mut candidates = Vec::with_capacity(3);
    if let Some(beatmap) = beatmap.filter(|id| *id > 0) {
        candidates.push((
            "osu.direct",
            format!("https://osu.direct/api/media/background/{beatmap}"),
        ));
        candidates.push((
            "mirror.hinamizawa.ai",
            format!("https://mirror.hinamizawa.ai/api/media/background/{beatmap}"),
        ));
    }
    candidates.push((
        "catboy.best",
        format!("https://catboy.best/preview/background/{set}/set"),
    ));
    let names: Vec<&str> = candidates.iter().map(|(n, _)| *n).collect();
    let order = router
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .ordered(&names, Instant::now());
    order
        .into_iter()
        .map(|i| (candidates[i].0, candidates[i].1.clone()))
        .collect()
}

/// Basic magic-byte check so an HTML error page served with HTTP 200 isn't cached as a cover.
fn looks_like_image(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xFF, 0xD8, 0xFF])
        || bytes.starts_with(b"\x89PNG\r\n\x1A\n")
        || (bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP")
}

fn write_atomic(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let part = file.with_extension(format!(
        "{}.part",
        file.extension().and_then(|e| e.to_str()).unwrap_or("tmp")
    ));
    if let Err(e) = std::fs::write(&part, bytes) {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&part, file) {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    Ok(())
}

/// Fetches what a preview needs without downloading the set: the difficulty's `.osu`, the
/// set's music clip and its cover from public mirrors, cached per set. Returns the `.osu` path;
/// the clip and cover sit next to it.
pub fn fetch_preview(set: u32, beatmap: u32) -> Result<PathBuf, String> {
    crate::offline::internet()?;
    let dir = crate::config::cache_dir()
        .unwrap_or_else(|| std::env::temp_dir().join("taiko-rs"))
        .join("previews")
        .join(set.to_string());
    let cached_cover = covers_dir().join(format!("o{set}.img"));
    let osu_sources = preview_osu_sources(beatmap);
    let clip_sources = preview_clip_sources(set, beatmap);
    let cover_sources = cover_sources(set, Some(beatmap));
    fetch_preview_into(
        &dir,
        Some(&cached_cover),
        beatmap,
        &osu_sources,
        &clip_sources,
        &cover_sources,
        router(),
    )
}

pub(super) fn fetch_preview_into(
    dir: &Path,
    cached_cover: Option<&Path>,
    beatmap: u32,
    osu_sources: &[(&str, String)],
    clip_sources: &[(&str, String, bool)],
    cover_sources: &[(&str, String)],
    router: &Mutex<MirrorRouter>,
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let osu = dir.join(format!("{beatmap}.osu"));
    let have_osu = osu.is_file();
    let have_clip = clip_in(dir).is_some();
    let cover = dir.join("cover.jpg");
    // Reuse the list card's cover when already cached, avoiding a duplicate background fetch.
    if !cover.is_file()
        && let Some(src) = cached_cover.filter(|p| p.is_file())
        && let Ok(bytes) = std::fs::read(src)
        && looks_like_image(&bytes)
    {
        let _ = write_atomic(&cover, &bytes);
    }
    let have_cover = cover.is_file();

    let preview_agent = || -> ureq::Agent {
        ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(4)))
            .timeout_recv_response(Some(Duration::from_secs(6)))
            .timeout_global(Some(Duration::from_secs(8)))
            .build()
            .into()
    };
    let fetch_bytes = |agent: &ureq::Agent,
                       url: &str|
     -> Result<(Vec<u8>, String), (String, Option<FailureKind>)> {
        let mut r = agent
            .get(url)
            .header("User-Agent", USER_AGENT)
            .call()
            .map_err(|e| (e.to_string(), classify_ureq_error(&e)))?;
        let mime = r.body().mime_type().unwrap_or("").to_string();
        let bytes = r
            .body_mut()
            .with_config()
            .limit(32 << 20)
            .read_to_vec()
            .map_err(|e| (e.to_string(), Some(FailureKind::Transient)))?;
        Ok((bytes, mime))
    };

    let (osu_res, clip_res) = std::thread::scope(|s| {
        let osu_handle = (!have_osu).then(|| {
            let osu_path = &osu;
            s.spawn(move || -> Result<(), String> {
                let agent = preview_agent();
                let mut errors = Vec::new();
                for (name, url) in osu_sources {
                    match fetch_bytes(&agent, url) {
                        Ok((bytes, _))
                            if bytes.starts_with(b"osu file format")
                                || bytes.windows(15).take(64).any(|w| w == b"osu file format") =>
                        {
                            if is_known_mirror(name) {
                                router
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .record_success(name, Instant::now());
                            }
                            write_atomic(osu_path, &bytes).map_err(|e| e.to_string())?;
                            return Ok(());
                        }
                        Ok(_) => {
                            if is_known_mirror(name) {
                                router
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .record_failure(name, FailureKind::Transient, Instant::now());
                            }
                            errors.push(format!("{name}: not a beatmap"));
                        }
                        Err((e, kind)) => {
                            if let Some(kind) = kind
                                && is_known_mirror(name)
                            {
                                router
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .record_failure(name, kind, Instant::now());
                            }
                            errors.push(format!("{name}: {e}"));
                        }
                    }
                }
                Err(format!("difficulty: {}", errors.join("; ")))
            })
        });

        let clip_handle = (!have_clip).then(|| {
            s.spawn(move || -> Result<(), String> {
                let agent = preview_agent();
                let mut clip_errors = Vec::new();
                for (name, url, starts_at_preview) in clip_sources {
                    match fetch_bytes(&agent, url) {
                        Ok((bytes, mime))
                            if !bytes.is_empty()
                                && !mime.contains("text/html")
                                && !mime.contains("json") =>
                        {
                            if is_known_mirror(name) {
                                router
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .record_success(name, Instant::now());
                            }
                            let ext = if mime.contains("ogg") || bytes.starts_with(b"OggS") {
                                "ogg"
                            } else {
                                "mp3"
                            };
                            let prefix = if *starts_at_preview {
                                CLIP_PREFIX
                            } else {
                                FULL_PREVIEW_PREFIX
                            };
                            write_atomic(&dir.join(format!("{prefix}.{ext}")), &bytes)
                                .map_err(|e| e.to_string())?;
                            return Ok(());
                        }
                        Ok(_) => {
                            if is_known_mirror(name) {
                                router
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .record_failure(name, FailureKind::Transient, Instant::now());
                            }
                            clip_errors.push(format!("{name}: empty or non-audio response"));
                        }
                        Err((e, kind)) => {
                            if let Some(kind) = kind
                                && is_known_mirror(name)
                            {
                                router
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .record_failure(name, kind, Instant::now());
                            }
                            clip_errors.push(format!("{name}: {e}"));
                        }
                    }
                }
                Err(format!("music: {}", clip_errors.join("; ")))
            })
        });

        let _cover_handle = (!have_cover).then(|| {
            let cover_path = &cover;
            s.spawn(move || {
                // Optional: short timeout so a slow background never holds up the preview.
                let _ = fetch_cover_from(cover_sources, cover_path, router, Duration::from_secs(5));
            })
        });

        let osu_res = osu_handle.map_or(Ok(()), |h| {
            h.join()
                .unwrap_or_else(|_| Err("difficulty: panicked".into()))
        });
        let clip_res = clip_handle.map_or(Ok(()), |h| {
            h.join().unwrap_or_else(|_| Err("music: panicked".into()))
        });
        (osu_res, clip_res)
    });

    osu_res?;
    clip_res?;
    Ok(osu)
}

/// Where the download tab keeps its result covers (`pictures.rs` reads them from there).
pub fn covers_dir() -> PathBuf {
    crate::config::cache_dir()
        .unwrap_or_else(|| std::env::temp_dir().join("taiko-rs"))
        .join("covers")
}

/// A set's cover file in [`covers_dir`]: "o<id>.img" for osu!'s sets, "c<id>-v<n>.img" for the
/// website's custom ones (a new upload may bring a new background).
pub fn cover_name(set: &SetInfo) -> String {
    match &set.custom {
        Some(c) => format!("c{}-v{}.img", set.id, c.version),
        None => format!("o{}.img", set.id),
    }
}

/// Fetches a set's cover into [`covers_dir`] from mirrors (or a custom set's background from
/// the website). Err when it has none or it couldn't be fetched.
pub fn fetch_cover(set: &SetInfo) -> Result<(), String> {
    crate::offline::internet()?;
    let sources = match &set.custom {
        Some(c) if c.background => {
            vec![(
                "taiko.rs",
                format!("{}/c/{}/bg", crate::online::WEBSITE, set.id),
            )]
        }
        Some(_) => return Err("no background".into()),
        None => cover_sources(set.id, set.diffs.first().map(|d| d.id)),
    };
    let dir = covers_dir();
    fetch_cover_from(
        &sources,
        &dir.join(cover_name(set)),
        router(),
        Duration::from_secs(8),
    )
}

pub(super) fn fetch_cover_from(
    sources: &[(&str, String)],
    file: &Path,
    router: &Mutex<MirrorRouter>,
    timeout: Duration,
) -> Result<(), String> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(4).min(timeout)))
        .timeout_recv_response(Some(Duration::from_secs(6).min(timeout)))
        .timeout_global(Some(timeout))
        .build()
        .into();
    let mut last_err = "no cover source".to_string();
    for (name, url) in sources {
        let reply = agent
            .get(url)
            .header("User-Agent", USER_AGENT)
            .call()
            .map_err(|e| (e.to_string(), classify_ureq_error(&e)));
        let bytes = match reply.and_then(|mut r| {
            r.body_mut()
                .with_config()
                .limit(8 << 20)
                .read_to_vec()
                .map_err(|e| (e.to_string(), Some(FailureKind::Transient)))
        }) {
            Ok(bytes) => bytes,
            Err((e, kind)) => {
                if let Some(kind) = kind
                    && is_known_mirror(name)
                {
                    router
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .record_failure(name, kind, Instant::now());
                }
                last_err = e;
                continue;
            }
        };
        if !looks_like_image(&bytes) {
            if is_known_mirror(name) {
                router
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .record_failure(name, FailureKind::Transient, Instant::now());
            }
            last_err = "not an image".into();
            continue;
        }
        if is_known_mirror(name) {
            router
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .record_success(name, Instant::now());
        }
        return write_atomic(file, &bytes).map_err(|e| e.to_string());
    }
    Err(last_err)
}

/// The preview audio file in a preview folder (either a `PreviewTime`-offset clip or a
/// start-of-track fallback).
pub fn clip_in(dir: &Path) -> Option<String> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .find(|n| n.starts_with(CLIP_PREFIX) || n.starts_with(FULL_PREVIEW_PREFIX))
}
