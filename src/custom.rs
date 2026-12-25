use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::download::{CustomSet, Diff, SetInfo};
use crate::online::WEBSITE;

pub mod approved;
pub mod migrate;
pub mod store;

pub const SIDECAR: &str = "taiko-rs.custom";
pub const MIN_NOTES: usize = 10;
pub const MAX_OSZ: usize = 40 << 20;
const MAX_FILES: usize = 200;
const MAX_DEPTH: usize = 3;
const SENDABLE: [&str; 16] = [
    "osu", "tko", "osb", "mp3", "ogg", "wav", "flac", "m4a", "opus", "png", "jpg", "jpeg", "gif",
    "webp", "mp4", "avi",
];
const PACKED: [&str; 10] = [
    "mp3", "ogg", "m4a", "opus", "png", "jpg", "jpeg", "gif", "webp", "mp4",
];

pub const BASED_ON_KEY: &str = "TaikoRsBasedOn";
pub const MAX_ORIGINAL_MAPPER: usize = 64;

pub fn edit_of(text: &str) -> (Option<u32>, Option<String>) {
    let (mut section, mut set, mut mapper) = ("", None, None);
    for line in text.lines() {
        let line = line.trim_start_matches('\u{feff}').trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name;
        } else if section == "Metadata"
            && let Some((key, value)) = line.split_once(':')
        {
            let value = value.trim();
            match key.trim() {
                "BeatmapSetID" if set.is_none() => {
                    set = Some(value.parse::<u32>().ok().filter(|id| *id > 0))
                }
                key if key == BASED_ON_KEY && mapper.is_none() => {
                    mapper = Some((!value.is_empty()).then(|| value.to_string()))
                }
                _ => {}
            }
        }
    }
    (set.flatten(), mapper.flatten())
}

pub fn page_url(id: u32) -> String {
    format!("{WEBSITE}/c/{id}")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    Site,
    Local,
    Collab,
    Lobby,
    Import,
}

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Manifest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<u32>,
    /// Seconds since 1970 of that version's upload.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub based_on: Option<u32>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub files: std::collections::BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installed: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub own: Vec<String>,
    #[serde(flatten)]
    pub rest: serde_json::Map<String, serde_json::Value>,
}

impl Manifest {
    pub fn read(folder: &Path) -> Option<Manifest> {
        Manifest::parse(&std::fs::read_to_string(folder.join(SIDECAR)).ok()?)
    }

    pub fn parse(text: &str) -> Option<Manifest> {
        serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
    }

    pub fn write(&self, folder: &Path) -> std::io::Result<()> {
        let mut text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        text.push('\n');
        let part = folder.join(format!("{SIDECAR}.part"));
        std::fs::write(&part, text)?;
        std::fs::rename(&part, folder.join(SIDECAR))
    }

    pub fn file_hash(&self, name: &str) -> Option<u64> {
        u64::from_str_radix(self.files.get(name)?, 16).ok()
    }

    pub fn add_file(&mut self, name: &str, hash: u64) {
        self.files.insert(name.to_string(), format!("{hash:016x}"));
    }
}

pub fn sidecar_id(folder: &Path) -> Option<u32> {
    Manifest::read(folder)?.id
}

/// Records where set folder `folder` came from, unless its manifest says so already (a lobby
/// host's copy keeps the website number its manifest has).
pub fn mark_origin(folder: &Path, origin: Origin) {
    let mut m = Manifest::read(folder).unwrap_or_default();
    if m.origin.is_none() {
        m.origin = Some(origin);
        m.installed.get_or_insert_with(now_secs);
        let _ = m.write(folder);
    }
}

/// Records that `folder` was sent as version `sent.version` of website set `sent.id`, with its
/// charts `charts` (file names) as they are now.
pub fn mark_sent(folder: &Path, sent: &Sent, charts: &[String]) {
    let mut m = Manifest::read(folder).unwrap_or_default();
    m.id = Some(sent.id);
    m.version = Some(sent.version);
    m.origin.get_or_insert(Origin::Local);
    let now = now_secs();
    m.updated = Some(now);
    m.installed = Some(now);
    m.files.clear();
    for name in charts {
        if let Ok(bytes) = std::fs::read(folder.join(name)) {
            m.add_file(name, crate::net::map_hash(&bytes));
        }
    }
    let _ = m.write(folder);
}

/// Seconds since 1970.
pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub(crate) const DELETED_KEY: &str = "deleted";

pub fn note_deleted(folder: &Path, hash: u64) -> bool {
    let path = folder.join(SIDECAR);
    let Some(mut json) = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .filter(serde_json::Value::is_object)
    else {
        return false;
    };
    let hex = serde_json::Value::String(format!("{hash:016x}"));
    let list = json.as_object_mut().map(|o| {
        o.entry(DELETED_KEY)
            .or_insert_with(|| serde_json::json!([]))
    });
    match list.and_then(serde_json::Value::as_array_mut) {
        Some(list) if list.contains(&hex) => return true,
        Some(list) => list.push(hex),
        None => return false,
    }
    std::fs::write(&path, format!("{json}\n")).is_ok()
}

pub fn deleted(folder: &Path) -> Vec<u64> {
    let Some(json) = std::fs::read_to_string(folder.join(SIDECAR))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
    else {
        return Vec::new();
    };
    json.get(DELETED_KEY)
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| u64::from_str_radix(v.as_str()?, 16).ok())
        .collect()
}

/// `(mode, note count)` of a map file's text: the taiko ones are mode 1.
pub fn mode_and_notes(text: &str) -> (Option<u8>, usize) {
    let (mut section, mut mode, mut notes) = ("", None, 0);
    for line in text.lines() {
        let line = line.trim_start_matches('\u{feff}').trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name;
        } else if section == "HitObjects" && !line.is_empty() {
            notes += 1;
        } else if section == "General"
            && mode.is_none()
            && let Some(v) = line.strip_prefix("Mode:")
        {
            mode = v.trim().parse().ok();
        }
    }
    (mode, notes)
}

#[derive(Debug)]
pub struct Packed {
    pub bytes: Vec<u8>,
    pub sent: Vec<String>,
    pub left_out: Vec<String>,
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default()
}

fn collect(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = read.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let path = e.path();
        let hidden = e.file_name().to_string_lossy().starts_with('.');
        let Ok(kind) = e.file_type() else { continue };
        if hidden || kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            if depth < MAX_DEPTH {
                collect(&path, depth + 1, out);
            }
        } else if SENDABLE.contains(&extension(&path).as_str()) {
            out.push(path);
        }
    }
}

pub fn pack(folder: &Path) -> Result<Packed, String> {
    pack_with(folder, MIN_NOTES, MAX_OSZ, "the server takes", true)
}

/// The most a set exported to a file (`.rsz` or `.osz`) holds.
pub const MAX_EXPORT: usize = 300 << 20;

pub fn pack_export(folder: &Path) -> Result<Packed, String> {
    pack_with(folder, 1, MAX_EXPORT, "a file holds", false)
}

fn pack_with(
    folder: &Path,
    min_notes: usize,
    max: usize,
    who: &str,
    own: bool,
) -> Result<Packed, String> {
    let mut paths = Vec::new();
    collect(folder, 0, &mut paths);
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let (mut files, mut sent, mut left_out) = (0usize, Vec::new(), Vec::new());
    for path in paths {
        let ext = extension(&path);
        let name = path
            .strip_prefix(folder)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let bytes = std::fs::read(&path).map_err(|e| format!("{name}: {e}"))?;
        if ext == "osu" || ext == "tko" {
            let (mode, notes) = mode_and_notes(&String::from_utf8_lossy(&bytes));
            if mode != Some(1) {
                continue;
            }
            if notes < min_notes {
                left_out.push(format!("{name} (fewer than {min_notes} notes)"));
                continue;
            }
            if own && matches!(edit_of(&String::from_utf8_lossy(&bytes)), (Some(_), None)) {
                left_out.push(format!("{name} (an osu! map, no original mapper named)"));
                continue;
            }
            sent.push(name.clone());
        }
        let method = if PACKED.contains(&ext.as_str()) {
            zip::CompressionMethod::Stored
        } else {
            zip::CompressionMethod::Deflated
        };
        zip.start_file(
            name.as_str(),
            zip::write::SimpleFileOptions::default().compression_method(method),
        )
        .map_err(|e| e.to_string())?;
        zip.write_all(&bytes).map_err(|e| e.to_string())?;
        files += 1;
        if files > MAX_FILES {
            return Err(format!(
                "too many files in the folder (at most {MAX_FILES})"
            ));
        }
    }
    if sent.is_empty() {
        return Err(if min_notes > 1 {
            format!("no taiko difficulty with at least {min_notes} notes in the map's folder")
        } else {
            "no taiko difficulty with notes in the map's folder".into()
        });
    }
    let bytes = zip.finish().map_err(|e| e.to_string())?.into_inner();
    if bytes.len() > max {
        return Err(format!(
            "the set is {} MB, {who} {} MB at most",
            bytes.len() >> 20,
            max >> 20
        ));
    }
    Ok(Packed {
        bytes,
        sent,
        left_out,
    })
}

#[derive(Debug, PartialEq)]
pub struct Sent {
    pub id: u32,
    pub version: u32,
}

pub fn upload(token: &str, id: Option<u32>, osz: &[u8]) -> Result<Sent, String> {
    crate::offline::internet()?;
    let url = match id {
        Some(id) => format!("{WEBSITE}/custom/upload?id={id}"),
        None => format!("{WEBSITE}/custom/upload"),
    };
    let reply = ureq::post(url)
        .config()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(300)))
        .build()
        .header("Authorization", format!("Bearer {token}"))
        .header("Content-Type", "application/octet-stream")
        .send(osz);
    let mut reply = reply.map_err(|e| e.to_string())?;
    let ok = reply.status().is_success();
    let text = reply
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    if !ok {
        return Err(text);
    }
    answer(&text)
}

pub fn download_url(id: u32) -> String {
    format!("{WEBSITE}/c/{id}/download")
}

pub fn search(
    query: &str,
    approved: bool,
    sort: crate::download::SortKey,
    desc: bool,
) -> Result<Vec<SetInfo>, String> {
    search_from(WEBSITE, query, approved, sort, desc)
}

pub(crate) fn search_from(
    website: &str,
    query: &str,
    approved: bool,
    sort: crate::download::SortKey,
    desc: bool,
) -> Result<Vec<SetInfo>, String> {
    use crate::download::SortKey;
    crate::offline::url(website)?;
    let parsed = crate::search::Query::parse(query);
    let text_query = parsed.remote_text();
    let mut reply = ureq::get(format!("{website}/api/custom"))
        .query("q", text_query.trim())
        .config()
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .call()
        .map_err(|e| e.to_string())?;
    let text = reply
        .body_mut()
        .with_config()
        .limit(16 << 20)
        .read_to_string()
        .map_err(|e| e.to_string())?;
    let mut sets = parse_list(&text)?;
    sets.retain(|s| {
        (!approved || s.custom.as_ref().is_some_and(|c| c.approved))
            && crate::download::matches_set(s, &parsed, false, false)
    });
    let (sort, desc) = if sort == SortKey::Relevance && text_query.trim().is_empty() {
        (SortKey::Ranked, true)
    } else {
        (sort, desc)
    };
    crate::download::sort_sets(&mut sets, sort, desc);
    Ok(sets)
}

/// One custom set by its website ID (None: the website doesn't have it).
pub fn set_by_id(id: u32) -> Result<Option<SetInfo>, String> {
    crate::offline::internet()?;
    let mut reply = ureq::get(format!("{WEBSITE}/api/custom"))
        .query("ids", id.to_string())
        .config()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .call()
        .map_err(|e| e.to_string())?;
    let text = reply
        .body_mut()
        .with_config()
        .limit(16 << 20)
        .read_to_string()
        .map_err(|e| e.to_string())?;
    let sets = parse_list(&text)?;
    Ok(sets.into_iter().find(|s| s.id == id))
}

fn parse_list(text: &str) -> Result<Vec<SetInfo>, String> {
    #[derive(serde::Deserialize)]
    struct ApiDiff {
        #[serde(default)]
        version: String,
        #[serde(default)]
        tko: bool,
    }
    #[derive(serde::Deserialize)]
    struct ApiSet {
        id: u32,
        #[serde(default)]
        artist: String,
        #[serde(default)]
        title: String,
        #[serde(default)]
        creator: String,
        #[serde(default)]
        diffs: Vec<ApiDiff>,
        #[serde(default)]
        updated: u64,
        #[serde(default)]
        version: u32,
        #[serde(default)]
        downloads: u64,
        #[serde(default)]
        bytes: u64,
        #[serde(default)]
        approved: bool,
        #[serde(default)]
        background: bool,
    }
    let sets: Vec<ApiSet> =
        serde_json::from_str(text).map_err(|e| format!("unexpected reply: {e}"))?;
    Ok(sets
        .into_iter()
        .filter(|s| !s.diffs.is_empty())
        .map(|s| SetInfo {
            id: s.id,
            artist: s.artist,
            title: s.title,
            creator: s.creator,
            status: if s.approved {
                "custom approved"
            } else {
                "custom"
            }
            .into(),
            diffs: s
                .diffs
                .iter()
                .zip(1..)
                .map(|(d, id)| Diff {
                    id,
                    version: d.version.clone(),
                    stars: 0.0,
                    ..Diff::default()
                })
                .collect(),
            play_count: s.downloads,
            custom: Some(CustomSet {
                approved: s.approved,
                version: s.version,
                bytes: s.bytes,
                updated: s.updated,
                tko: s.diffs.iter().any(|d| d.tko),
                background: s.background,
            }),
            ..SetInfo::default()
        })
        .collect())
}

fn preview_dir(set: &SetInfo) -> PathBuf {
    let version = set.custom.as_ref().map_or(0, |c| c.version);
    crate::config::cache_dir()
        .unwrap_or_else(|| std::env::temp_dir().join("taiko-rs"))
        .join("previews")
        .join(format!("c{}-v{version}", set.id))
}

#[cfg(test)]
pub fn preview_archive(set: &SetInfo) -> PathBuf {
    preview_dir(set).join("set.osz")
}

pub fn cached_archive(set: &SetInfo) -> Option<PathBuf> {
    let file = preview_dir(set).join("set.osz");
    file.is_file().then_some(file)
}

pub fn fetch_preview(set: &SetInfo) -> Result<PathBuf, String> {
    let dir = preview_dir(set);
    let maps = dir.join("maps");
    if maps.is_dir() {
        return Ok(maps);
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let archive = dir.join("set.osz");
    if !archive.is_file() {
        let part = dir.join("set.osz.part");
        let (done, total, cancel) = Default::default();
        crate::download::download_to(&download_url(set.id), &part, &done, &total, &cancel)
            .map_err(|(e, _)| e)?;
        std::fs::rename(&part, &archive).map_err(|e| e.to_string())?;
    }
    let unpacking = dir.join("maps.part");
    let _ = std::fs::remove_dir_all(&unpacking);
    crate::download::unpack(&archive, &unpacking)?;
    std::fs::rename(&unpacking, &maps).map_err(|e| e.to_string())?;
    Ok(maps)
}

/// The website's custom set that has (or had, in an older version) the difficulty with content
/// hash `hash`; None when it's none of them, or the website can't be asked.
pub fn set_of_map(hash: u64) -> Option<u32> {
    crate::offline::internet().ok()?;
    let mut reply = ureq::get(format!("{WEBSITE}/api/custom/status?hashes={hash:x}"))
        .config()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .call()
        .ok()?;
    status_set(&reply.body_mut().read_to_string().ok()?, hash)
}

fn status_set(text: &str, hash: u64) -> Option<u32> {
    let found: std::collections::HashMap<String, serde_json::Value> =
        serde_json::from_str(text).ok()?;
    found
        .iter()
        .find(|(k, _)| u64::from_str_radix(k, 16).ok() == Some(hash))?
        .1
        .get("id")?
        .as_u64()
        .and_then(|id| u32::try_from(id).ok())
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SiteSet {
    pub id: u32,
    pub approved: bool,
    /// Its difficulties' content hashes (`Entry::hash`): what a folder with this version of the
    /// set has.
    pub hashes: Vec<u64>,
    /// Seconds since 1970 of its last upload.
    pub updated: u64,
}

/// These custom sets as the website has them; None when it can't be asked.
pub fn site_sets(ids: &[u32]) -> Option<Vec<SiteSet>> {
    crate::offline::internet().ok()?;
    let list: Vec<String> = ids.iter().map(u32::to_string).collect();
    let mut reply = ureq::get(format!("{WEBSITE}/api/custom?ids={}", list.join(",")))
        .config()
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .call()
        .ok()?;
    let text = reply.body_mut().read_to_string().ok()?;
    sets_in(&text)
}

fn sets_in(text: &str) -> Option<Vec<SiteSet>> {
    #[derive(serde::Deserialize)]
    struct ApiDiff {
        #[serde(default)]
        hash: String,
    }
    #[derive(serde::Deserialize)]
    struct ApiSet {
        id: u32,
        #[serde(default)]
        approved: bool,
        #[serde(default)]
        diffs: Vec<ApiDiff>,
        #[serde(default)]
        updated: u64,
    }
    let sets: Vec<ApiSet> = serde_json::from_str(text).ok()?;
    Some(
        sets.into_iter()
            .map(|s| SiteSet {
                id: s.id,
                approved: s.approved,
                hashes: s
                    .diffs
                    .iter()
                    .filter_map(|d| u64::from_str_radix(&d.hash, 16).ok())
                    .collect(),
                updated: s.updated,
            })
            .collect(),
    )
}

pub fn outdated(folder: &Path, site: &SiteSet) -> bool {
    let deleted = deleted(folder);
    let wanted: Vec<u64> = site
        .hashes
        .iter()
        .copied()
        .filter(|h| !deleted.contains(h))
        .collect();
    if wanted.is_empty() {
        return false;
    }
    if let Some(m) = Manifest::read(folder).filter(|m| !m.files.is_empty()) {
        let have: Vec<u64> = m
            .files
            .values()
            .filter_map(|h| u64::from_str_radix(h, 16).ok())
            .collect();
        return wanted.iter().any(|h| !have.contains(h));
    }
    let Ok(dir) = std::fs::read_dir(folder) else {
        return false;
    };
    let mut hashes = Vec::new();
    let mut newest = 0;
    for entry in dir.flatten() {
        let path = entry.path();
        let ext = extension(&path);
        if ext != "osu" && ext != "tko" {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        hashes.push(crate::net::map_hash(&bytes));
        newest = newest.max(crate::library::file_stats(&path).1);
    }
    wanted.iter().any(|h| !hashes.contains(h)) && newest < site.updated
}

fn answer(text: &str) -> Result<Sent, String> {
    let json: serde_json::Value =
        serde_json::from_str(text).map_err(|_| "the server's answer made no sense".to_string())?;
    let field = |k: &str| {
        json.get(k)
            .and_then(serde_json::Value::as_u64)
            .and_then(|v| u32::try_from(v).ok())
    };
    Ok(Sent {
        id: field("id").ok_or("the server's answer made no sense")?,
        version: field("version").unwrap_or(1),
    })
}

pub fn export(folder: &Path, dir: &Path) -> Result<PathBuf, String> {
    let packed = pack_export(folder)?;
    let tko = packed
        .sent
        .iter()
        .any(|n| n.to_ascii_lowercase().ends_with(".tko"));
    let stem: String = folder
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "map".into())
        .chars()
        .map(|c| {
            if "<>:\"/\\|?*".contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let file = dir.join(format!(
        "{}.{}",
        stem.trim(),
        if tko { "rsz" } else { "osz" }
    ));
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    // Written whole first, so a half-written file is never mistaken for the set.
    let part = file.with_extension("part");
    std::fs::write(&part, &packed.bytes)
        .and_then(|_| std::fs::rename(&part, &file))
        .map_err(|e| {
            let _ = std::fs::remove_file(&part);
            format!("{}: {e}", file.display())
        })?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn map(mode: u8, notes: usize) -> String {
        let mut text = format!(
            "osu file format v14\r\n\r\n[General]\r\nAudioFilename: audio.mp3\r\nMode: {mode}\r\n\r\n[HitObjects]\r\n"
        );
        for k in 0..notes {
            text += &format!("256,192,{},1,0\r\n", 1000 + k * 200);
        }
        text
    }

    fn write_sidecar(folder: &Path, id: u32) {
        let mut m = Manifest::read(folder).unwrap_or_default();
        m.id = Some(id);
        m.write(folder).unwrap();
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("taiko-custom-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sb")).unwrap();
        dir
    }

    #[test]
    fn mode_and_notes_are_read() {
        assert_eq!(mode_and_notes(&map(1, 12)), (Some(1), 12));
        assert_eq!(mode_and_notes(&map(0, 3)), (Some(0), 3));
        assert_eq!(mode_and_notes("nothing"), (None, 0));
    }

    #[test]
    fn the_sidecar_remembers_the_set() {
        let dir = folder("sidecar");
        assert_eq!(sidecar_id(&dir), None);
        write_sidecar(&dir, 42);
        assert_eq!(sidecar_id(&dir), Some(42));
        std::fs::write(dir.join(SIDECAR), "junk").unwrap();
        assert_eq!(sidecar_id(&dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_manifest_reads_version_one_and_keeps_what_it_doesnt_know() {
        let v1 = Manifest::parse("{\"id\": 12}\n").unwrap();
        assert_eq!(v1.id, Some(12));
        assert_eq!(v1.version, None);
        assert!(v1.files.is_empty());
        assert_eq!(Manifest::parse("{\"origin\": \"local\"}").unwrap().id, None);
        assert_eq!(Manifest::parse("junk"), None);
        let dir = folder("manifest");
        let mut m = Manifest::parse("{\"id\": 12, \"later\": [1, 2]}").unwrap();
        m.version = Some(4);
        m.updated = Some(1_763_251_200);
        m.origin = Some(Origin::Site);
        m.based_on = Some(622_136);
        m.installed = Some(1_763_300_000);
        m.add_file("a [Inner Oni].tko", 0x4afe_7841_b490_d3f8);
        m.write(&dir).unwrap();
        let text = std::fs::read_to_string(dir.join(SIDECAR)).unwrap();
        assert!(
            text.contains("\"a [Inner Oni].tko\": \"4afe7841b490d3f8\""),
            "{text}"
        );
        assert!(text.contains("\"origin\": \"site\""), "{text}");
        let back = Manifest::read(&dir).unwrap();
        assert_eq!(back, m);
        assert_eq!(back.rest.get("later"), Some(&serde_json::json!([1, 2])));
        assert_eq!(
            back.file_hash("a [Inner Oni].tko"),
            Some(0x4afe_7841_b490_d3f8)
        );
        assert_eq!(back.file_hash("other.tko"), None);
        assert!(!dir.join(format!("{SIDECAR}.part")).exists());
        write_sidecar(&dir, 13);
        let again = Manifest::read(&dir).unwrap();
        assert_eq!(again.id, Some(13));
        assert_eq!(again.version, Some(4));
        assert_eq!(again.files, m.files);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_sent_folder_records_its_version_and_charts() {
        let dir = folder("sent");
        std::fs::write(dir.join("a [Oni].tko"), map(1, 20)).unwrap();
        std::fs::write(dir.join("a [Mine].osu"), map(1, 20)).unwrap();
        mark_sent(
            &dir,
            &Sent { id: 9, version: 3 },
            &["a [Oni].tko".to_string()],
        );
        let m = Manifest::read(&dir).unwrap();
        assert_eq!(
            (m.id, m.version, m.origin),
            (Some(9), Some(3), Some(Origin::Local))
        );
        assert_eq!(
            m.file_hash("a [Oni].tko"),
            Some(crate::net::map_hash(map(1, 20).as_bytes()))
        );
        assert_eq!(m.files.len(), 1, "only what went");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn packing_takes_the_set_and_leaves_the_rest() {
        let dir = folder("pack");
        std::fs::write(dir.join("a [Oni].osu"), map(1, 20)).unwrap();
        std::fs::write(dir.join("a [Inner].tko"), map(1, 30)).unwrap();
        std::fs::write(dir.join("a [Empty].osu"), map(1, 2)).unwrap();
        std::fs::write(dir.join("a [Std].osu"), map(0, 50)).unwrap();
        std::fs::write(dir.join("a [Oni].osu.old"), map(1, 20)).unwrap();
        std::fs::write(dir.join("a [Oni].osu.bak"), map(1, 20)).unwrap();
        std::fs::write(dir.join("audio.mp3"), [1u8; 64]).unwrap();
        std::fs::write(dir.join("bg.png"), [2u8; 16]).unwrap();
        std::fs::write(dir.join("sb/star.png"), [3u8; 16]).unwrap();
        std::fs::write(dir.join("fx.gif"), [4u8; 16]).unwrap();
        std::fs::write(dir.join("sb/fx.webp"), [5u8; 16]).unwrap();
        std::fs::write(dir.join("notes.txt"), "mine").unwrap();
        write_sidecar(&dir, 7);
        let packed = pack(&dir).unwrap();
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(packed.bytes.clone())).unwrap();
        let mut names: Vec<String> = (0..zip.len())
            .map(|i| {
                zip.by_index(i)
                    .unwrap()
                    .enclosed_name()
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "a [Inner].tko",
                "a [Oni].osu",
                "audio.mp3",
                "bg.png",
                "fx.gif",
                "sb/fx.webp",
                "sb/star.png"
            ]
        );
        assert_eq!(packed.sent, ["a [Inner].tko", "a [Oni].osu"]);
        assert_eq!(packed.left_out.len(), 1);
        assert!(packed.left_out[0].contains("Empty"));
        let mut got = Vec::new();
        zip.by_name("a [Oni].osu")
            .unwrap()
            .read_to_end(&mut got)
            .unwrap();
        assert_eq!(got, std::fs::read(dir.join("a [Oni].osu")).unwrap());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_edit_of_an_osu_map_goes_only_with_its_original_mapper_named() {
        let osu = |version: &str, credit: &str| {
            map(1, 20).replace(
                "[HitObjects]",
                &format!(
                    "[Metadata]\r\nVersion:{version}\r\nBeatmapSetID:123\r\n{credit}\r\n[HitObjects]"
                ),
            )
        };
        assert_eq!(edit_of(&map(1, 20)), (None, None));
        assert_eq!(edit_of(&osu("Oni", "")), (Some(123), None));
        assert_eq!(edit_of(&osu("Oni", "TaikoRsBasedOn:  ")), (Some(123), None));
        assert_eq!(
            edit_of(&osu("Oni", "TaikoRsBasedOn: Someone Else ")),
            (Some(123), Some("Someone Else".to_string()))
        );
        assert_eq!(
            edit_of(
                &map(1, 20).replace("[HitObjects]", "[Metadata]\nBeatmapSetID:-1\n[HitObjects]")
            ),
            (None, None)
        );
        let dir = folder("edit");
        std::fs::write(
            dir.join("a [Mine].osu"),
            osu("Mine", "TaikoRsBasedOn:Someone"),
        )
        .unwrap();
        std::fs::write(dir.join("a [Theirs].osu"), osu("Theirs", "")).unwrap();
        std::fs::write(dir.join("audio.mp3"), [1u8; 8]).unwrap();
        let packed = pack(&dir).unwrap();
        assert_eq!(packed.sent, ["a [Mine].osu"]);
        assert_eq!(
            packed.left_out,
            ["a [Theirs].osu (an osu! map, no original mapper named)"]
        );
        assert_eq!(pack_export(&dir).unwrap().sent.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_folder_without_a_sendable_map_is_refused_in_words() {
        let dir = folder("none");
        std::fs::write(dir.join("a.osu"), map(1, 3)).unwrap();
        std::fs::write(dir.join("audio.mp3"), [1u8; 8]).unwrap();
        assert!(pack(&dir).unwrap_err().contains("at least 10 notes"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_servers_answer_is_read() {
        assert_eq!(
            answer(r#"{"id": 5, "version": 2, "url": "/c/5"}"#),
            Ok(Sent { id: 5, version: 2 })
        );
        assert!(answer("nope").is_err());
        assert!(answer("{}").is_err());
    }

    #[test]
    fn approved_sets_are_picked_from_the_list() {
        let text = r#"[{"id": 1, "approved": true}, {"id": 2, "approved": false}, {"id": 3, "approved": true}]"#;
        let approved = |sets: Vec<SiteSet>| -> Vec<u32> {
            sets.iter().filter(|s| s.approved).map(|s| s.id).collect()
        };
        assert_eq!(sets_in(text).map(approved), Some(vec![1, 3]));
        assert_eq!(sets_in("[]"), Some(vec![]));
        assert_eq!(sets_in("oops"), None);
    }

    #[test]
    fn a_sets_difficulties_are_known_by_their_hashes() {
        let text = r#"[{"id":12,"diffs":[{"version":"Go backwards (TKO)","hash":"4afe7841b490d3f8","tko":true}],"updated":1794723058,"approved":true}]"#;
        assert_eq!(
            sets_in(text),
            Some(vec![SiteSet {
                id: 12,
                approved: true,
                hashes: vec![0x4afe_7841_b490_d3f8],
                updated: 1_794_723_058,
            }])
        );
    }

    #[test]
    fn an_older_copy_of_a_custom_set_is_outdated_and_a_mappers_newer_edit_is_not() {
        let dir = folder("outdated");
        std::fs::write(dir.join("a [Oni].tko"), "old version").unwrap();
        let new = crate::net::map_hash(b"new version");
        let now = crate::library::file_stats(&dir.join("a [Oni].tko")).1;
        let site = |updated| SiteSet {
            id: 1,
            approved: true,
            hashes: vec![new],
            updated,
        };
        assert!(outdated(&dir, &site(now + 60)));
        assert!(!outdated(&dir, &site(now - 60)));
        std::fs::write(dir.join("a [Oni].tko"), "new version").unwrap();
        std::fs::write(dir.join("a [Mine].osu"), "home-made").unwrap();
        assert!(!outdated(&dir, &site(now + 3600)));
        assert!(!outdated(&dir, &SiteSet::default()));
        let mut m = Manifest {
            id: Some(1),
            ..Manifest::default()
        };
        m.add_file("a [Oni].tko", crate::net::map_hash(b"old version"));
        m.write(&dir).unwrap();
        assert!(outdated(&dir, &site(0)));
        m.add_file("a [Oni].tko", new);
        m.write(&dir).unwrap();
        assert!(!outdated(&dir, &site(now + 3600)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_difficulty_the_player_deleted_doesnt_make_the_set_outdated() {
        let dir = folder("deleted-diff");
        std::fs::write(dir.join("a [Oni].tko"), "oni").unwrap();
        let (oni, easy) = (crate::net::map_hash(b"oni"), crate::net::map_hash(b"easy"));
        let now = crate::library::file_stats(&dir.join("a [Oni].tko")).1;
        let site = SiteSet {
            id: 3,
            approved: true,
            hashes: vec![oni, easy],
            updated: now + 60,
        };
        assert!(!note_deleted(&dir, easy));
        write_sidecar(&dir, 3);
        assert!(outdated(&dir, &site), "[Easy] is missing");
        assert!(note_deleted(&dir, easy));
        assert!(note_deleted(&dir, easy), "noted once");
        assert_eq!(deleted(&dir), vec![easy]);
        assert_eq!(sidecar_id(&dir), Some(3), "the set number stays");
        assert!(!outdated(&dir, &site), "the player deleted it");
        let hard = crate::net::map_hash(b"hard");
        let newer = SiteSet {
            hashes: vec![oni, easy, hard],
            ..site
        };
        assert!(outdated(&dir, &newer));
    }

    #[test]
    fn deleted_difficulty_with_v2_manifest_is_not_outdated() {
        let dir = folder("deleted-diff-manifest");
        let (oni, easy) = (crate::net::map_hash(b"oni"), crate::net::map_hash(b"easy"));
        let mut m = Manifest {
            id: Some(4),
            ..Manifest::default()
        };
        m.add_file("a [Oni].tko", oni);
        m.write(&dir).unwrap();
        let site = SiteSet {
            id: 4,
            approved: true,
            hashes: vec![oni, easy],
            updated: 100,
        };
        assert!(outdated(&dir, &site), "[Easy] is missing from manifest");
        assert!(note_deleted(&dir, easy));
        assert!(
            !outdated(&dir, &site),
            "deleted difficulty must not keep v2 manifest outdated"
        );
        let hard = crate::net::map_hash(b"hard");
        let newer = SiteSet {
            hashes: vec![oni, easy, hard],
            ..site
        };
        assert!(outdated(&dir, &newer), "new non-deleted diff still updates");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_websites_status_answer_names_a_maps_set() {
        let text = r#"{"4afe7841b490d3f8": {"id": 12, "owner": "a", "approved": true},
            "ff": {"id": 3, "owner": "b", "approved": false}}"#;
        assert_eq!(status_set(text, 0x4afe_7841_b490_d3f8), Some(12));
        assert_eq!(status_set(text, 0xff), Some(3));
        assert_eq!(status_set(text, 7), None);
        assert_eq!(status_set("{}", 7), None);
        assert_eq!(status_set("junk", 7), None);
        assert_eq!(set_of_map(7), None, "tests ask no website");
    }

    #[test]
    fn a_sets_page_is_on_our_site() {
        assert_eq!(page_url(9), format!("{WEBSITE}/c/9"));
    }

    #[test]
    fn an_export_is_an_rsz_with_a_tko_and_an_osz_without() {
        let dir = folder("export");
        let out = dir.join("Exports");
        std::fs::write(dir.join("a [Oni].osu"), map(1, 3)).unwrap();
        std::fs::write(dir.join("audio.mp3"), [1u8; 64]).unwrap();
        write_sidecar(&dir, 7);
        let osz = export(&dir, &out).unwrap();
        assert_eq!(osz.extension().unwrap(), "osz");
        let mut zip = zip::ZipArchive::new(std::fs::File::open(&osz).unwrap()).unwrap();
        assert!(zip.by_name("a [Oni].osu").is_ok() && zip.by_name("audio.mp3").is_ok());
        assert!(zip.by_name(SIDECAR).is_err(), "the set number stays home");
        std::fs::write(dir.join("a [Fx].tko"), map(1, 3)).unwrap();
        let rsz = export(&dir, &out).unwrap();
        assert_eq!(rsz.extension().unwrap(), "rsz");
        assert_eq!(rsz.file_stem(), osz.file_stem());
        let again = export(&dir, &out).unwrap();
        assert_eq!(again, rsz);
        let maps = crate::download::archive_maps(&rsz).unwrap();
        assert_eq!(maps.len(), 2, "both difficulties count as maps");
        let empty = folder("export-empty");
        assert!(export(&empty, &empty.join("Exports")).is_err());
        assert!(!empty.join("Exports").exists());
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&empty);
    }

    #[test]
    fn the_websites_list_becomes_custom_sets_that_no_osu_set_is_taken_for() {
        let text = r#"[
            {"id": 4, "artist": "A", "title": "T/x", "creator": "M", "owner": "M",
             "diffs": [{"version": "Oni", "hash": "1", "tko": false, "approved": true},
                       {"version": "Oni (fx)", "hash": "2", "tko": true, "approved": true}],
             "updated": 20, "version": 3, "downloads": 7, "bytes": 1048576,
             "background": true, "approved": true},
            {"id": 9, "artist": "B", "title": "U", "creator": "N", "diffs": [], "approved": false},
            {"id": 5, "artist": "C", "title": "V", "creator": "N",
             "diffs": [{"version": "Muzukashii"}], "updated": 30}
        ]"#;
        let sets = parse_list(text).unwrap();
        assert_eq!(sets.iter().map(|s| s.id).collect::<Vec<_>>(), [4, 5]);
        let a = &sets[0];
        let custom = a.custom.as_ref().unwrap();
        assert!(custom.approved && custom.tko);
        assert_eq!(
            (custom.version, custom.bytes, a.play_count),
            (3, 1 << 20, 7)
        );
        assert_eq!(a.diffs.iter().map(|d| d.id).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(a.diffs[1].version, "Oni (fx)");
        assert!(!sets[1].custom.as_ref().unwrap().approved);
        let folder = a.folder_name();
        assert_eq!(folder, "c4 A - T_x");
        assert_eq!(crate::download::set_id_of_folder(Path::new(&folder)), None);
        let osu = SetInfo {
            id: 4,
            ..SetInfo::default()
        };
        assert!(!a.same(&osu) && a.same(&a.clone()));
        assert!(osu.is_osu_set(Some(4)) && !a.is_osu_set(Some(4)));
    }

    #[test]
    fn custom_sets_list_newest_first_without_search_text() {
        use crate::download::{SortKey, sort_sets};
        let mut sets = parse_list(
            r#"[{"id": 1, "title": "b", "diffs": [{"version": "x"}], "updated": 10, "downloads": 5},
                {"id": 2, "title": "a", "diffs": [{"version": "x"}], "updated": 30, "downloads": 1},
                {"id": 3, "title": "c", "diffs": [{"version": "x"}], "updated": 20, "downloads": 9}]"#,
        )
        .unwrap();
        let ids = |s: &[SetInfo]| s.iter().map(|s| s.id).collect::<Vec<_>>();
        sort_sets(&mut sets, SortKey::Ranked, true);
        assert_eq!(ids(&sets), [2, 3, 1]);
        sort_sets(&mut sets, SortKey::Plays, true);
        assert_eq!(ids(&sets), [3, 1, 2]);
        sort_sets(&mut sets, SortKey::Title, false);
        assert_eq!(ids(&sets), [2, 1, 3]);
    }
}
