use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;

use super::USER_AGENT;
use super::archive::safe_folder_name;
use super::mirrors::{
    FailureKind, MIRRORS, classify_ureq_error, ordered_full_mirrors, record_mirror_failure,
    record_mirror_success,
};

/// A difficulty in a set's folder, for an update: its beatmap ID, its [Version] and its file.
pub struct LocalDiff {
    pub id: Option<u32>,
    pub version: String,
    pub path: PathBuf,
}

/// Runs `get` (which brings the new files) with `old` set aside, not deleted, until it worked;
/// if it fails they're put back.
pub(super) fn replacing<T>(
    old: &[PathBuf],
    get: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    let aside: Vec<(&PathBuf, PathBuf)> = old
        .iter()
        .map(|p| (p, p.with_extension("osu.old")))
        .filter(|(p, o)| std::fs::rename(p, o).is_ok())
        .collect();
    let result = get();
    for (p, o) in &aside {
        if result.is_ok() {
            let _ = std::fs::remove_file(o);
        } else {
            let _ = std::fs::rename(o, p);
        }
    }
    result
}

#[derive(Deserialize)]
struct ApiSetMaps {
    #[serde(default)]
    beatmaps: Vec<ApiChecksum>,
    /// When osu! last changed the set, as the mirror saw it (ISO 8601): which mirror's copy of
    /// the set is the newest.
    #[serde(default)]
    last_updated: Option<String>,
}

#[derive(Deserialize)]
struct ApiChecksum {
    id: u32,
    #[serde(default)]
    checksum: Option<String>,
    #[serde(default)]
    version: Option<String>,
}

/// A difficulty of a set as osu! has it now.
#[derive(Clone)]
pub struct OnlineDiff {
    pub md5: String,
    /// Its [Version] (None: the mirror didn't say).
    pub version: Option<String>,
}

pub type OnlineSet = std::collections::HashMap<u32, OnlineDiff>;

/// Where the mirrors describe osu! set `id` (name, URL of its JSON), in the router's priority
/// order.
pub(super) fn json_sources(id: u32) -> Vec<(&'static str, String)> {
    ordered_full_mirrors()
        .into_iter()
        .map(|i| {
            let m = &MIRRORS[i];
            (m.name, format!("{}{id}", m.set))
        })
        .collect()
}

/// Each difficulty of set `id` as osu! has it now, by beatmap ID (from the first mirror that
/// answers).
pub fn set_checksums(id: u32) -> Result<OnlineSet, String> {
    crate::offline::internet()?;
    checksums_from(&json_sources(id), false)
}

/// `set_checksums`, from whichever mirror saw the newest version of the set: a mirror's
/// description of a set can be years old (catboy.best still had one set as it was in 2019 after
/// osu! updated and ranked it), so one that says a set here is out of date is checked against
/// the others.
pub fn freshest_checksums(id: u32) -> Result<OnlineSet, String> {
    crate::offline::internet()?;
    checksums_from(&json_sources(id), true)
}

/// A set's difficulties from `sources` (name, JSON URL): the first that answers, or with
/// `freshest` every one asked and the newest kept (`last_updated`; one that doesn't say counts
/// as the oldest).
pub(crate) fn checksums_from(
    sources: &[(&str, String)],
    freshest: bool,
) -> Result<OnlineSet, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(8)))
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into();
    let mut errors = Vec::new();
    let mut best: Option<(Option<String>, OnlineSet)> = None;
    for (name, url) in sources {
        let reply = crate::offline::url(url)
            .map_err(|e| (e, None))
            .and_then(|()| {
                agent
                    .get(url)
                    .header("User-Agent", USER_AGENT)
                    .call()
                    .map_err(|e| (e.to_string(), classify_ureq_error(&e)))
            })
            .and_then(|mut r| {
                r.body_mut()
                    .read_to_string()
                    .map_err(|e| (e.to_string(), Some(FailureKind::Transient)))
            });
        match reply.and_then(|json| {
            serde_json::from_str::<ApiSetMaps>(&json).map_err(|e| {
                (
                    format!("unexpected reply: {e}"),
                    Some(FailureKind::Transient),
                )
            })
        }) {
            Ok(set) if !set.beatmaps.is_empty() => {
                record_mirror_success(name);
                let online: OnlineSet = set
                    .beatmaps
                    .into_iter()
                    .filter_map(|b| {
                        Some((
                            b.id,
                            OnlineDiff {
                                md5: b.checksum?.to_ascii_lowercase(),
                                version: b.version,
                            },
                        ))
                    })
                    .collect();
                if !freshest {
                    return Ok(online);
                }
                // ISO 8601 times in UTC sort as text.
                if best.as_ref().is_none_or(|(at, _)| set.last_updated > *at) {
                    best = Some((set.last_updated, online));
                }
            }
            Ok(_) => errors.push(format!("{name}: no such set")),
            Err((e, kind)) => {
                if let Some(kind) = kind {
                    record_mirror_failure(name, kind);
                }
                errors.push(format!("{name}: {e}"));
            }
        }
    }
    best.map(|(_, online)| online)
        .ok_or_else(|| errors.join("; "))
}

/// What a downloaded set is checked against: the MD5s osu! has for its difficulties, asked of
/// the mirrors (`sources`, JSON URLs) only once an archive needs checking.
pub(crate) struct Check {
    sources: Vec<(&'static str, String)>,
    online: Option<OnlineSet>,
    asked: bool,
    freshest: bool,
    /// Mirror bases asked in turn for individual `.osu` files (see [`osu_file_sources`]).
    files: Vec<String>,
    /// What was unpacked is an older version of the set than osu! has (see [`fetch`]).
    pub(crate) older: bool,
}

impl Check {
    /// `known`: the set's difficulties if they were asked for already (an update has).
    pub(crate) fn new(sources: Vec<(&'static str, String)>, known: Option<OnlineSet>) -> Self {
        let asked = known.is_some();
        Self {
            sources,
            online: known,
            asked,
            freshest: false,
            files: osu_file_sources(),
            older: false,
        }
    }

    /// Asks `base` for `.osu` files instead of live mirrors (tests).
    #[cfg(test)]
    pub(crate) fn with_osu_files(mut self, base: impl Into<String>) -> Self {
        self.files = vec![base.into()];
        self
    }

    /// For osu! set `id`, from the mirrors.
    pub(super) fn set(id: u32) -> Self {
        Self::new(json_sources(id), None)
    }

    fn online(&mut self) -> Option<&OnlineSet> {
        if !self.asked {
            self.asked = true;
            self.online = checksums_from(&self.sources, false).ok();
        }
        self.online.as_ref()
    }

    /// Asks every mirror and keeps the newest description of the set (once).
    fn freshen(&mut self) {
        if !self.freshest {
            self.freshest = true;
            if let Ok(online) = checksums_from(&self.sources, true) {
                self.online = Some(online);
            }
        }
    }

    /// How many of `md5s` (an archive's `.osu` files) are osu!'s; None when that can't be told.
    pub(super) fn matching(&mut self, md5s: &[String]) -> Option<usize> {
        let online = self.online()?;
        Some(md5s.iter().filter(|m| is_osus(m, online)).count())
    }

    /// Whether an archive with these `.osu` files is the set as osu! has it now: every file is
    /// one of osu!'s. When the first mirror's description says no, the others are asked too, in
    /// case it's that description that's old. An archive with no `.osu`, or one that can't be
    /// checked (no mirror describes the set), is taken as it is.
    pub(super) fn current(&mut self, md5s: &[String]) -> bool {
        if md5s.is_empty() || self.matching(md5s).is_none_or(|n| n == md5s.len()) {
            return true;
        }
        self.freshen();
        self.matching(md5s).is_none_or(|n| n == md5s.len())
    }
}

impl Check {
    /// What makes an older archive of the set current (see [`Patch`]): osu!'s own files for the
    /// difficulties it changed or added since, fetched from osu! (see [`osus_files`]).
    pub(super) fn patch(&mut self, archive: &Path) -> Result<Patch, String> {
        let bases = self.files.clone();
        let online = self.online().ok_or("no description of the set")?.clone();
        let file = std::fs::File::open(archive).map_err(|e| e.to_string())?;
        let mut zip =
            zip::ZipArchive::new(file).map_err(|e| format!("not a beatmap archive ({e})"))?;
        // Every file of the archive (see `file_key`), and each `.osu`: name, key, MD5, header.
        let mut names = std::collections::HashSet::new();
        let mut osus: Vec<(String, String, String, crate::beatmap::Meta)> = Vec::new();
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
            let Some(path) = entry.enclosed_name().filter(|_| entry.is_file()) else {
                continue;
            };
            let key = file_key(&path.to_string_lossy());
            if key.ends_with(".osu") {
                if path.parent().is_some_and(|p| !p.as_os_str().is_empty()) {
                    return Err("difficulties in a subfolder".into());
                }
                let mut bytes = Vec::new();
                entry
                    .by_ref()
                    .take(16 << 20)
                    .read_to_end(&mut bytes)
                    .map_err(|e| e.to_string())?;
                let meta = crate::beatmap::read_meta(&String::from_utf8_lossy(&bytes));
                let name = path.to_string_lossy().into_owned();
                osus.push((name, key.clone(), md5_hex(&bytes), meta));
            }
            names.insert(key);
        }
        let have = osus.iter().map(|(_, _, md5, _)| md5.clone()).collect();
        let fetched = osus_files(&online, &have, &|f| names.contains(f), &bases)?;
        let mut patch = Patch::default();
        for (id, bytes) in fetched {
            // The archive's old version of that difficulty makes way for it, under its name.
            // Its [Version] as osu!'s file has it (a mirror's description can word it otherwise).
            let version = crate::beatmap::read_meta(&String::from_utf8_lossy(&bytes)).version;
            let old = osus.iter().find(|(_, key, md5, meta)| {
                !is_osus(md5, &online)
                    && !patch.skip.contains(key)
                    // By ID; one osu! doesn't know (a difficulty uploaded again) by its name.
                    && match meta.beatmap_id.filter(|b| online.contains_key(b)) {
                        Some(b) => b == id,
                        None => same_version(&version, &meta.version),
                    }
            });
            let name = match old {
                Some((name, key, ..)) => {
                    patch.skip.insert(key.clone());
                    name.clone()
                }
                None => {
                    let name = osu_file_name(&bytes);
                    if names.contains(&file_key(&name)) {
                        return Err(format!("{name} is in the archive already"));
                    }
                    name
                }
            };
            patch.files.push((name, bytes));
        }
        Ok(patch)
    }
}

/// An older archive of a set made current: its `.osu` files to leave out (old versions of
/// difficulties osu! has changed since, by [`file_key`]) and osu!'s own files to put in.
#[derive(Default)]
pub(super) struct Patch {
    pub(super) skip: std::collections::HashSet<String>,
    pub(super) files: Vec<(String, Vec<u8>)>,
}

/// Mirror bases serving individual `.osu` files by beatmap ID, in adaptive health order.
pub(super) fn osu_file_sources() -> Vec<String> {
    ordered_full_mirrors()
        .into_iter()
        .map(|idx| MIRRORS[idx].osu.to_string())
        .collect()
}

/// With more difficulties to bring than this, the whole archive is the quicker way.
const MAX_OSU_FILES: usize = 24;

/// How the files of a set are compared: maps name theirs in any case and with either slash.
pub(super) fn file_key(path: &str) -> String {
    path.trim()
        .replace('\\', "/")
        .trim_start_matches("./")
        .to_lowercase()
}

/// The files a difficulty needs next to it: its music and its background (see [`file_key`]).
fn needed_files(meta: &crate::beatmap::Meta) -> Vec<String> {
    let audio = meta.audio_file.trim();
    let mut out = Vec::new();
    if !audio.is_empty() && !audio.eq_ignore_ascii_case("virtual") {
        out.push(file_key(audio));
    }
    out.extend(
        meta.background
            .as_deref()
            .filter(|b| !b.trim().is_empty())
            .map(file_key),
    );
    out
}

/// Whether two [Version]s name the same difficulty.
fn same_version(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// The name osu! gives a difficulty's file: `Artist - Title (Creator) [Version].osu`.
fn osu_file_name(bytes: &[u8]) -> String {
    let m = crate::beatmap::read_meta(&String::from_utf8_lossy(bytes));
    let name = format!("{} - {} ({}) [{}]", m.artist, m.title, m.creator, m.version);
    format!("{}.osu", safe_folder_name(&name))
}

/// Fetches the current `.osu` files for the difficulties of a set (`online`) that aren't among
/// `have` (the MD5s of the `.osu` files at hand) from mirror `bases` (`base` + beatmap ID), in
/// beatmap ID order. Each difficulty tries `bases` in order until one answers with the exact MD5
/// in `online`. An error when too many difficulties changed, no mirror has the matching MD5, or a
/// file needs music or a background that `present` (by [`file_key`]) says isn't there.
fn osus_files(
    online: &OnlineSet,
    have: &std::collections::HashSet<String>,
    present: &dyn Fn(&str) -> bool,
    bases: &[String],
) -> Result<Vec<(u32, Vec<u8>)>, String> {
    let mut wanted: Vec<(u32, &OnlineDiff)> = online
        .iter()
        .filter(|(_, d)| !have.contains(&d.md5))
        .map(|(id, d)| (*id, d))
        .collect();
    if wanted.is_empty() {
        return Err("no difficulty to bring".into());
    }
    if wanted.len() > MAX_OSU_FILES {
        return Err(format!("{} difficulties to bring", wanted.len()));
    }
    if bases.is_empty() {
        return Err("no mirror configured".into());
    }
    wanted.sort_by_key(|(id, _)| *id);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into();
    let mut out = Vec::new();
    for (id, diff) in wanted {
        let mut last_err = String::new();
        let mut matched = None;
        for base in bases {
            let url = format!("{base}{id}");
            crate::offline::url(&url)?;
            let bytes = match agent
                .get(&url)
                .header("User-Agent", USER_AGENT)
                .call()
                .and_then(|mut r| r.body_mut().with_config().limit(16 << 20).read_to_vec())
            {
                Ok(bytes) => bytes,
                Err(e) => {
                    last_err = format!("difficulty {id}: {e}");
                    continue;
                }
            };
            if md5_hex(&bytes) != diff.md5 {
                last_err = format!(
                    "difficulty {id}: mirror has another version than the description says"
                );
                continue;
            }
            matched = Some(bytes);
            break;
        }
        let Some(bytes) = matched else {
            return Err(last_err);
        };
        let meta = crate::beatmap::read_meta(&String::from_utf8_lossy(&bytes));
        if let Some(missing) = needed_files(&meta).into_iter().find(|f| !present(f)) {
            return Err(format!("difficulty {id} needs {missing}, which isn't here"));
        }
        out.push((id, bytes));
    }
    Ok(out)
}

/// Every file in a set's folder, by [`file_key`] (relative to it).
fn folder_files(folder: &Path) -> std::collections::HashSet<String> {
    fn walk(dir: &Path, prefix: &str, depth: u32, out: &mut std::collections::HashSet<String>) {
        let Ok(read) = std::fs::read_dir(dir) else {
            return;
        };
        for e in read.flatten() {
            let name = format!("{prefix}{}", e.file_name().to_string_lossy());
            match e.file_type() {
                Ok(t) if t.is_dir() && depth > 0 => {
                    walk(&e.path(), &format!("{name}/"), depth - 1, out)
                }
                Ok(t) if t.is_file() => {
                    out.insert(file_key(&name));
                }
                _ => {}
            }
        }
    }
    let mut out = std::collections::HashSet::new();
    walk(folder, "", 4, &mut out);
    out
}

/// Brings set folder `folder` up to date the way osu! does, without an archive: osu!'s current
/// files (see [`osus_files`]) for the difficulties it changed or added, when the music and
/// pictures they need are in the folder already. `own`: the set's own difficulties here (see
/// [`is_own`]); an old one makes way for its new version, under its name, and so does the old
/// file of a difficulty osu! has under a new ID now (uploaded again: same name, an ID osu!
/// doesn't know). Home-made difficulties and edited copies stay as they are. An error (why)
/// leaves the folder untouched.
#[cfg(test)]
pub(crate) fn update_from_osu(
    folder: &Path,
    own: &[LocalDiff],
    online: &OnlineSet,
    base: &str,
) -> Result<(), String> {
    update_from_mirrors(folder, own, online, &[base.to_string()])
}

pub(crate) fn update_from_mirrors(
    folder: &Path,
    own: &[LocalDiff],
    online: &OnlineSet,
    bases: &[String],
) -> Result<(), String> {
    let present = folder_files(folder);
    let mut have = std::collections::HashSet::new();
    let mut taken = std::collections::HashSet::new();
    // Each `.osu` here that isn't osu!'s file: path, beatmap ID, [Version].
    let mut not_osus: Vec<(PathBuf, Option<u32>, String)> = Vec::new();
    for e in std::fs::read_dir(folder)
        .map_err(|e| e.to_string())?
        .flatten()
    {
        let path = e.path();
        if path
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("osu"))
            && let Ok(bytes) = std::fs::read(&path)
        {
            let md5 = md5_hex(&bytes);
            if !is_osus(&md5, online) {
                let meta = crate::beatmap::read_meta(&String::from_utf8_lossy(&bytes));
                not_osus.push((path.clone(), meta.beatmap_id, meta.version));
            }
            have.insert(md5);
            taken.insert(file_key(&e.file_name().to_string_lossy()));
        }
    }
    let fetched = osus_files(online, &have, &|f| present.contains(f), bases)?;
    // Where each goes: over the old version of that difficulty, else a file of its own.
    let mut old = Vec::new();
    let mut writes = Vec::new();
    for (id, bytes) in fetched {
        // Its [Version] as osu!'s file has it (a mirror's description can word it otherwise:
        // osu.direct puts "[4K] " before a mania difficulty's).
        let version = crate::beatmap::read_meta(&String::from_utf8_lossy(&bytes)).version;
        let stale = not_osus.iter().find(|(path, file_id, file_version)| {
            !old.contains(path)
                && (own.iter().any(|d| d.path == *path && d.id == Some(id))
                    // An older version of that difficulty: same ID and name. A copy with a rate
                    // baked in keeps the ID under another name, and stays.
                    || same_version(&version, file_version)
                        && file_id.is_some_and(|b| b == id || b > 0 && !online.contains_key(&b)))
        });
        let path = match stale {
            Some((path, ..)) => {
                old.push(path.clone());
                path.clone()
            }
            None => {
                let name = osu_file_name(&bytes);
                if !taken.insert(file_key(&name)) {
                    return Err(format!("{name} is in the folder already"));
                }
                folder.join(name)
            }
        };
        writes.push((path, bytes));
    }
    let written = std::cell::RefCell::new(Vec::new());
    let result = replacing(&old, || {
        for (path, bytes) in &writes {
            std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
            written.borrow_mut().push(path.clone());
        }
        Ok(())
    });
    if result.is_err() {
        // The new files that were written before it went wrong (the old ones are back).
        for p in written.borrow().iter().filter(|p| !old.contains(p)) {
            let _ = std::fs::remove_file(p);
        }
    }
    result
}

/// The MD5 of each `.osu` in an archive.
pub(super) fn archive_md5s(archive: &Path) -> Result<Vec<String>, String> {
    let file = std::fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("not a beatmap archive ({e})"))?;
    let mut md5s = Vec::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        if !entry.is_file()
            || !entry
                .name()
                .is_ok_and(|n| n.to_ascii_lowercase().ends_with(".osu"))
        {
            continue;
        }
        let mut bytes = Vec::new();
        entry
            .by_ref()
            .take(16 << 20)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        md5s.push(md5_hex(&bytes));
    }
    Ok(md5s)
}

/// Whether a difficulty here (beatmap ID, [Version], the `.osu`'s MD5) is one of the set's own,
/// as osu! has it now or an older version of it: its file is osu!'s, or its ID is in the set
/// under the same name. A copy edited here (a rate baked in, OD changed) keeps the original's
/// IDs but not its name or file, so it isn't, and an update leaves it alone.
pub fn is_own(id: Option<u32>, version: &str, md5: &str, online: &OnlineSet) -> bool {
    is_osus(md5, online)
        || id
            .and_then(|id| online.get(&id))
            .and_then(|d| d.version.as_deref())
            .is_some_and(|v| v.trim().eq_ignore_ascii_case(version.trim()))
}

/// Whether osu! has a newer version of a set than the difficulties here (beatmap ID, [Version]
/// and the `.osu`'s MD5 each): one of the set's own changed. Home-made difficulties and edited
/// copies (see `is_own`) don't count, or a set with rates of its own would always look old.
pub fn outdated(local: &[(Option<u32>, String, String)], online: &OnlineSet) -> bool {
    local
        .iter()
        .any(|(id, version, md5)| is_own(*id, version, md5, online) && !is_osus(md5, online))
}

/// Whether a `.osu` with this MD5 is one of the set's on osu! (any of its difficulties; an
/// edited copy, OD changed or a rate baked in, isn't).
pub fn is_osus(md5: &str, online: &OnlineSet) -> bool {
    online.values().any(|d| d.md5 == md5)
}

/// MD5 (RFC 1321) of `data` in lowercase hex: how osu! tells versions of a difficulty apart.
pub fn md5_hex(data: &[u8]) -> String {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    let k: Vec<u32> = (0..64)
        .map(|i| ((i as f64 + 1.0).sin().abs() * 4_294_967_296.0) as u32)
        .collect();
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64).wrapping_mul(8)).to_le_bytes());
    let mut h: [u32; 4] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
    for chunk in msg.chunks(64) {
        let m: Vec<u32> = chunk
            .chunks(4)
            .map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]))
            .collect();
        let [mut a, mut b, mut c, mut d] = h;
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let f = f.wrapping_add(a).wrapping_add(k[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(S[i]));
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d]) {
            *x = x.wrapping_add(y);
        }
    }
    h.iter()
        .flat_map(|x| x.to_le_bytes())
        .map(|b| format!("{b:02x}"))
        .collect()
}
