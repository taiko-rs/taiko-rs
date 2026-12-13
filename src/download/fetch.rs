use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use super::USER_AGENT;
use super::archive::{extract, extract_adding, not_runnable, partial_of};
use super::checksums::{Check, archive_md5s, file_key};
use super::mirrors::{
    FailureKind, is_reserve_mirror, ordered_download_mirrors, record_mirror_failure,
    record_mirror_success,
};

/// What a download stopped by [`Job::cancel`] ends with.
pub const CANCELLED: &str = "cancelled";

/// Passes over the mirrors before a download gives up: osu.direct often answers 503 for a
/// moment and catboy.best rate-limits (425), and the next try usually works. The waits
/// between passes (5, 10, 15 s) add up to the 30 s osu.direct's 503s ask for.
pub(super) const ROUNDS: u64 = 4;

/// Where the mirrors give osu! set `id`, in the router's priority order.
pub(super) fn mirror_sources(id: u32) -> Vec<(&'static str, String)> {
    ordered_download_mirrors()
        .into_iter()
        .map(|(name, base)| (name, format!("{base}{id}")))
        .collect()
}

#[derive(Clone, Copy)]
pub(crate) struct SpeedPolicy {
    /// Grace window from the start of body transfer before enforcing `min_bytes_per_sec`.
    pub(crate) grace: Duration,
    /// Minimum sustained average throughput once `grace` has elapsed.
    pub(crate) min_bytes_per_sec: u64,
    /// Per-read socket timeout.
    pub(crate) read_timeout: Duration,
}

/// Abort a crawling mirror (e.g. heavily throttled `beatconnect.io` or DPI-throttled streams)
/// after 5 s if sustained throughput stays below 64 KiB/s.
const DOWNLOAD_SPEED_POLICY: SpeedPolicy = SpeedPolicy {
    grace: Duration::from_secs(5),
    min_bytes_per_sec: 64 * 1024,
    read_timeout: Duration::from_secs(15),
};

/// Downloads the archive from the first of `sources` (name, URL) that has it and unpacks it
/// into `songs`/`name`. With a `check`, an archive whose difficulties aren't osu!'s current ones
/// (a mirror can keep serving a set as it was before an update: empty placeholder difficulties,
/// old files) is set aside and the next mirror asked; when none has the current version, the
/// archive with the most of osu!'s files is unpacked. Each mirror is asked once for that.
pub(crate) fn fetch(
    sources: &[(&str, String)],
    name: &str,
    songs: &Path,
    done: &AtomicU64,
    total: &AtomicU64,
    cancel: &AtomicBool,
    check: Option<&mut Check>,
) -> Result<PathBuf, String> {
    fetch_with_policy(
        sources,
        name,
        songs,
        done,
        total,
        cancel,
        check,
        Some(DOWNLOAD_SPEED_POLICY),
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn fetch_with_policy(
    sources: &[(&str, String)],
    name: &str,
    songs: &Path,
    done: &AtomicU64,
    total: &AtomicU64,
    cancel: &AtomicBool,
    mut check: Option<&mut Check>,
    speed: Option<SpeedPolicy>,
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(songs).map_err(|e| format!("{}: {e}", songs.display()))?;
    let dest = songs.join(name);
    let archive = songs.join(format!("{name}.osz.part"));
    let mut errors: Vec<Option<String>> = vec![None; sources.len()];
    // A mirror that doesn't have the set (404) isn't asked again.
    let mut gone = vec![false; sources.len()];
    // Archives of an older version of the set, kept in case no mirror has the current one.
    let mut older: Vec<PathBuf> = Vec::new();
    let forget = |older: &[PathBuf]| {
        for p in older {
            let _ = std::fs::remove_file(p);
        }
    };
    for round in 0..ROUNDS {
        if gone.iter().all(|&g| g) {
            break;
        }
        if round > 0 {
            // osu.direct's 503s ask for up to 30 s.
            let until = std::time::Instant::now() + Duration::from_secs(5 * round);
            while std::time::Instant::now() < until && !cancel.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        for (k, (source_name, url)) in sources.iter().enumerate() {
            if gone[k] {
                continue;
            }
            done.store(0, Ordering::Relaxed);
            total.store(0, Ordering::Relaxed);
            if cancel.load(Ordering::Relaxed) {
                let _ = std::fs::remove_file(&archive);
                forget(&older);
                return Err(CANCELLED.into());
            }
            // Enforce the low-speed cutoff whenever another mirror can step in or the source is
            // a reserve-only mirror; single-origin custom downloads keep only the socket timeout.
            let source_speed = if sources.len() > 1 || is_reserve_mirror(source_name) {
                speed
            } else {
                None
            };
            match download_to_classified(url, &archive, done, total, cancel, source_speed) {
                Ok(()) => {
                    let md5s = archive_md5s(&archive);
                    // Whether what came is an archive at all: if it is, a failure to unpack it
                    // is this computer's (disk full, no access) and no fault of the mirror.
                    let readable = md5s.is_ok();
                    let current = match (check.as_deref_mut(), md5s) {
                        (Some(check), Ok(md5s)) => check.current(&md5s),
                        // Nothing to check against, or not an archive (unpacking says why).
                        _ => true,
                    };
                    if !current {
                        // The difficulties osu! changed since, from osu! itself: the music and
                        // pictures are the same, and the next mirror is often as old (or
                        // limiting downloads).
                        if let Some(check) = check.as_deref_mut() {
                            match check.patch(&archive).and_then(|patch| {
                                let tmp = partial_of(&dest);
                                let keep = |p: &Path| {
                                    not_runnable(p)
                                        && !(p.parent() == Some(tmp.as_path())
                                            && p.file_name().is_some_and(|n| {
                                                patch.skip.contains(&file_key(&n.to_string_lossy()))
                                            }))
                                };
                                extract_adding(&archive, &dest, &keep, &patch.files)
                            }) {
                                Ok(()) => {
                                    let _ = std::fs::remove_file(&archive);
                                    forget(&older);
                                    record_mirror_success(source_name);
                                    return Ok(dest);
                                }
                                Err(e) => eprintln!(
                                    "{name}: {} has an old version, and osu!'s own files didn't do: {e}",
                                    sources[k].0
                                ),
                            }
                        }
                        let kept = songs.join(format!("{name}.osz.{k}"));
                        if std::fs::rename(&archive, &kept).is_ok() {
                            older.push(kept);
                        }
                        (errors[k], gone[k]) = (Some("an older version of the set".into()), true);
                        continue;
                    }
                    let result = extract(&archive, &dest);
                    let _ = std::fs::remove_file(&archive);
                    match result {
                        Ok(()) => {
                            forget(&older);
                            record_mirror_success(source_name);
                            return Ok(dest);
                        }
                        Err(e) => {
                            if !readable {
                                record_mirror_failure(source_name, FailureKind::Transient);
                            }
                            (errors[k], gone[k]) = (Some(e), true);
                        }
                    }
                }
                Err((e, retry, failure)) => {
                    let _ = std::fs::remove_file(&archive);
                    if let Some(kind) = failure {
                        record_mirror_failure(source_name, kind);
                    }
                    (errors[k], gone[k]) = (Some(e), !retry);
                }
            }
        }
    }
    if cancel.load(Ordering::Relaxed) {
        forget(&older);
        return Err(CANCELLED.into());
    }
    // No mirror has the current version: the closest of the older ones beats none.
    if let Some(check) = check
        && !older.is_empty()
    {
        let best = older
            .iter()
            .enumerate()
            .max_by_key(|(i, p)| {
                let matching = archive_md5s(p)
                    .ok()
                    .and_then(|md5s| check.matching(&md5s))
                    .unwrap_or(0);
                // On a tie the mirror asked first.
                (matching, std::cmp::Reverse(*i))
            })
            .map(|(_, p)| p.clone());
        let result = best
            .map(|p| extract(&p, &dest))
            .unwrap_or_else(|| Err("no archive".into()));
        forget(&older);
        if result.is_ok() {
            eprintln!("{name}: no mirror has the current version, an older one was unpacked");
            check.older = true;
            return Ok(dest);
        }
    }
    forget(&older);
    Err(sources
        .iter()
        .zip(errors)
        .filter_map(|((source, _), e)| Some(format!("{source}: {}", e?)))
        .collect::<Vec<_>>()
        .join("; "))
}

/// Errors say whether trying again later could help (not for a set the mirror doesn't have).
pub(crate) fn download_to(
    url: &str,
    path: &Path,
    done: &AtomicU64,
    total: &AtomicU64,
    cancel: &AtomicBool,
) -> Result<(), (String, bool)> {
    download_to_classified(url, path, done, total, cancel, None).map_err(|(e, retry, _)| (e, retry))
}

fn download_to_classified(
    url: &str,
    path: &Path,
    done: &AtomicU64,
    total: &AtomicU64,
    cancel: &AtomicBool,
    speed: Option<SpeedPolicy>,
) -> Result<(), (String, bool, Option<FailureKind>)> {
    // Blocked in tests: no later pass would get through either.
    crate::offline::url(url).map_err(|e| (e, false, None))?;
    let read_timeout = speed.map_or(Duration::from_secs(15), |s| s.read_timeout);
    // Per-read and response-header timeouts catch stalled connections (e.g. ISP DPI drops after
    // the first few KB); `speed` also catches crawling mirrors that trickle bytes continuously.
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(15)))
        .timeout_per_read(Some(read_timeout))
        .build()
        .into();
    let mut response = agent
        .get(url)
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| match e {
            ureq::Error::StatusCode(404 | 410) => {
                ("doesn't have this set".to_string(), false, None)
            }
            // catboy.best's guard turning us away: asking again only keeps it shut.
            ureq::Error::StatusCode(403) => (e.to_string(), false, Some(FailureKind::Blocked)),
            // Explicit rate limits (e.g. beatconnect.io's hourly 429): skip remaining rounds.
            ureq::Error::StatusCode(429) => (e.to_string(), false, Some(FailureKind::RateLimited)),
            e => (e.to_string(), true, Some(FailureKind::Transient)),
        })?;
    let body = response.body_mut();
    let content_len = body.content_length();
    if let Some(len) = content_len {
        total.store(len, Ordering::Relaxed);
    }
    // A mirror that has no such set answers with a small JSON error instead of an archive;
    // an HTML page usually means a proxy/CDN error or block page.
    if let Some(mime) = body.mime_type().map(str::to_string)
        && (mime.contains("json") || mime.contains("html"))
    {
        let text = body.read_to_string().unwrap_or_default();
        let failure = mime.contains("html").then_some(FailureKind::Transient);
        return Err((
            if text.is_empty() {
                "no archive".into()
            } else {
                text.chars().take(120).collect()
            },
            false,
            failure,
        ));
    }
    let mut reader = body.with_config().limit(512 << 20).reader();
    let mut file = std::fs::File::create(path).map_err(|e| (e.to_string(), false, None))?;
    let mut buf = vec![0u8; 64 * 1024];
    let started = Instant::now();
    let mut transferred: u64 = 0;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err((CANCELLED.into(), false, None));
        }
        // A dropped or stalled transfer is worth trying another mirror.
        let n = reader
            .read(&mut buf)
            .map_err(|e| (e.to_string(), true, Some(FailureKind::Transient)))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])
            .map_err(|e| (e.to_string(), false, None))?;
        transferred = transferred.saturating_add(n as u64);
        done.fetch_add(n as u64, Ordering::Relaxed);
        if let Some(policy) = speed {
            let elapsed = started.elapsed();
            if elapsed >= policy.grace {
                let remaining = content_len.map(|len| len.saturating_sub(transferred));
                let almost_done = remaining.is_some_and(|rem| rem <= policy.min_bytes_per_sec);
                let elapsed_ms = elapsed.as_millis();
                let too_slow =
                    (transferred as u128) * 1000 < (policy.min_bytes_per_sec as u128) * elapsed_ms;
                if !almost_done && too_slow {
                    let kbps = (transferred as u128 * 1000 / elapsed_ms.max(1)) / 1024;
                    return Err((
                        format!("transfer too slow ({kbps} KB/s)"),
                        false,
                        Some(FailureKind::Transient),
                    ));
                }
            }
        }
    }
    file.flush().map_err(|e| (e.to_string(), false, None))?;
    Ok(())
}
