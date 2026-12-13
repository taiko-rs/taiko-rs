use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use crate::net;

use super::archive::{
    archive_tja_courses, extract, extract_keeping, free_folder, holds_map, is_custom_archive,
    is_set_file, safe_folder_name, unpack_tja,
};
use super::checksums::{
    Check, LocalDiff, is_own, json_sources, md5_hex, osu_file_sources, replacing, set_checksums,
    update_from_mirrors,
};
use super::fetch::{CANCELLED, ROUNDS, download_to, fetch, mirror_sources};
use super::search::search;
use super::types::{Category, CustomSet, SearchFilter, SetInfo, SortKey};

/// A download in progress. `done`/`total` are bytes (total 0 until known).
pub struct Job {
    pub set: SetInfo,
    pub done: Arc<AtomicU64>,
    pub total: Arc<AtomicU64>,
    pub rx: Receiver<Result<PathBuf, String>>,
    /// Content hashes of the difficulties an import brings (empty for downloads), so the same
    /// set dropped twice isn't unpacked twice.
    pub maps: Vec<u64>,
    /// A newer version of a set that's already here (see [`start_update`]).
    pub update: bool,
    /// Set to stop the download: it then ends with [`CANCELLED`].
    pub cancel: Arc<AtomicBool>,
    /// Set when what was unpacked is an older version of the set than osu! has: no mirror had
    /// the current one, and osu! didn't hand over its changed files either.
    pub old_version: Arc<AtomicBool>,
}

impl Job {
    pub fn fraction(&self) -> Option<f32> {
        let total = self.total.load(Ordering::Relaxed);
        (total > 0).then(|| self.done.load(Ordering::Relaxed) as f32 / total as f32)
    }
}

/// Downloads set `set` into `songs` (as "<id> <artist> - <title>/") on a background thread.
/// The job reports the extracted folder.
pub fn start(set: SetInfo, songs: PathBuf) -> Job {
    let (tx, rx) = mpsc::channel();
    let done = Arc::new(AtomicU64::new(0));
    let total = Arc::new(AtomicU64::new(0));
    let (d, t) = (done.clone(), total.clone());
    let cancel = Arc::new(AtomicBool::new(false));
    let stop = cancel.clone();
    let old_version = Arc::new(AtomicBool::new(false));
    let old = old_version.clone();
    let set_for_thread = set.clone();
    std::thread::spawn(move || {
        let (result, is_old) = fetch_set(&set_for_thread, &songs, &d, &t, &stop);
        old.store(is_old, Ordering::Relaxed);
        let _ = tx.send(result);
    });
    Job {
        set,
        done,
        total,
        rx,
        maps: Vec::new(),
        update: false,
        cancel,
        old_version,
    }
}

/// Synchronously downloads/extracts `set` into `songs`, updating `done`/`total` and respecting
/// `cancel`. Intended to be called from a background worker thread. Returns `(folder, old_version)`.
pub(crate) fn fetch_set(
    set: &SetInfo,
    songs: &Path,
    done: &Arc<AtomicU64>,
    total: &Arc<AtomicU64>,
    cancel: &Arc<AtomicBool>,
) -> (Result<PathBuf, String>, bool) {
    let name = set.folder_name();
    // A custom set the preview fetched already is unpacked from there.
    let cached = set
        .custom
        .is_some()
        .then(|| crate::custom::cached_archive(set));
    let sources = match &set.custom {
        Some(_) => vec![("taiko.rs", crate::custom::download_url(set.id))],
        None => mirror_sources(set.id),
    };
    // An osu! set is checked against osu!'s MD5s; a taiko.rs custom set has none.
    let mut check = set.custom.is_none().then(|| Check::set(set.id));
    let result = match cached.flatten() {
        Some(archive) => std::fs::create_dir_all(songs)
            .map_err(|e| format!("{}: {e}", songs.display()))
            .and_then(|()| {
                let dest = songs.join(&name);
                extract(&archive, &dest).map(|()| dest)
            }),
        None => fetch(&sources, &name, songs, done, total, cancel, check.as_mut()),
    };
    let is_old = check.is_some_and(|c| c.older);
    (result, is_old)
}

/// Downloads set `set` again into its folder `folder`, for the newer version osu! has. Of
/// `here` (the difficulties in the folder), only the set's own (`is_own`, asked of osu! first)
/// make way for the new ones; everything else in the folder stays: a difficulty of your own,
/// a copy with a rate baked in or OD changed, whatever IDs it carries. If the download fails
/// they're put back.
pub fn start_update(set: SetInfo, folder: PathBuf, here: Vec<LocalDiff>) -> Job {
    let (tx, rx) = mpsc::channel();
    let done = Arc::new(AtomicU64::new(0));
    let total = Arc::new(AtomicU64::new(0));
    let (d, t) = (done.clone(), total.clone());
    let cancel = Arc::new(AtomicBool::new(false));
    let stop = cancel.clone();
    let old_version = Arc::new(AtomicBool::new(false));
    let old = old_version.clone();
    let id = set.id;
    std::thread::spawn(move || {
        let result = (|| {
            let songs = folder.parent().ok_or("no Songs folder")?;
            let name = folder
                .file_name()
                .ok_or("no set folder")?
                .to_string_lossy()
                .into_owned();
            let online = set_checksums(id)?;
            let own: Vec<LocalDiff> = here
                .into_iter()
                .filter(|m| {
                    std::fs::read(&m.path)
                        .is_ok_and(|bytes| is_own(m.id, &m.version, &md5_hex(&bytes), &online))
                })
                .collect();
            // Only the files that changed, fetched from mirrors and verified by MD5.
            match update_from_mirrors(&folder, &own, &online, &osu_file_sources()) {
                Ok(()) => return Ok(folder.clone()),
                Err(e) => eprintln!("set {id}: mirror .osu files didn't do ({e}), downloading it"),
            }
            let replaced: Vec<PathBuf> = own.into_iter().map(|m| m.path).collect();
            let mut check = Check::new(json_sources(id), Some(online));
            let result = replacing(&replaced, || {
                fetch(
                    &mirror_sources(id),
                    &name,
                    songs,
                    &d,
                    &t,
                    &stop,
                    Some(&mut check),
                )
            });
            old.store(check.older, Ordering::Relaxed);
            result
        })();
        let _ = tx.send(result);
    });
    Job {
        set,
        done,
        total,
        rx,
        maps: Vec::new(),
        update: true,
        cancel,
        old_version,
    }
}

/// Downloads custom set `set`'s newest version from the website into its folder `folder`: the
/// archive's files take the place of those of the same name, and what else is in the folder (a
/// difficulty of your own) stays.
pub fn start_custom_update(set: SetInfo, folder: PathBuf) -> Job {
    let (tx, rx) = mpsc::channel();
    let done = Arc::new(AtomicU64::new(0));
    let total = Arc::new(AtomicU64::new(0));
    let (d, t) = (done.clone(), total.clone());
    let cancel = Arc::new(AtomicBool::new(false));
    let stop = cancel.clone();
    let sources = vec![("taiko.rs", crate::custom::download_url(set.id))];
    std::thread::spawn(move || {
        let result = (|| {
            let songs = folder.parent().ok_or("no Songs folder")?;
            let name = folder
                .file_name()
                .ok_or("no set folder")?
                .to_string_lossy()
                .into_owned();
            fetch(&sources, &name, songs, &d, &t, &stop, None)
        })();
        let _ = tx.send(result);
    });
    Job {
        set,
        done,
        total,
        rx,
        maps: Vec::new(),
        update: true,
        cancel,
        old_version: Arc::default(),
    }
}

/// What installing website set `set` says of it (`custom::store::Install`).
fn custom_install(set: &SetInfo, folder: Option<PathBuf>) -> crate::custom::store::Install {
    let custom = set.custom.clone().unwrap_or_default();
    crate::custom::store::Install {
        id: set.id,
        version: (custom.version > 0).then_some(custom.version),
        updated: (custom.updated > 0).then_some(custom.updated),
        origin: Some(crate::custom::Origin::Site),
        name: set.folder_name(),
        folder,
    }
}

/// Downloads website set `set` (or takes the archive its preview fetched) and installs it whole
/// into taiko.rs's own custom maps folder `custom` (`custom::store::install`), on a background
/// thread: a first download, or (`update`) its newer version over the folder that has it
/// (`into`, else the one holding the set). A failed download leaves the folder as it was. The
/// job reports the set's folder.
pub fn start_custom(set: SetInfo, custom: PathBuf, update: Option<PathBuf>) -> Job {
    let (tx, rx) = mpsc::channel();
    let done = Arc::new(AtomicU64::new(0));
    let total = Arc::new(AtomicU64::new(0));
    let (d, t) = (done.clone(), total.clone());
    let cancel = Arc::new(AtomicBool::new(false));
    let stop = cancel.clone();
    let cached = crate::custom::cached_archive(&set);
    let url = crate::custom::download_url(set.id);
    let install = custom_install(&set, update.clone());
    let update = update.is_some();
    std::thread::spawn(move || {
        let result = (|| {
            if let Some(archive) = cached {
                return crate::custom::store::install(&custom, &archive, &install);
            }
            // Not to be tried again (tests reach no website).
            crate::offline::url(&url).map_err(|e| format!("taiko.rs: {e}"))?;
            let dir = crate::custom::store::set_versions(&custom, install.id);
            std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            let archive = dir.join("download.rsz.part");
            let mut error = String::new();
            for round in 0..ROUNDS {
                if round > 0 {
                    let until = std::time::Instant::now() + Duration::from_secs(5 * round);
                    while std::time::Instant::now() < until && !stop.load(Ordering::Relaxed) {
                        std::thread::sleep(Duration::from_millis(100));
                    }
                }
                if stop.load(Ordering::Relaxed) {
                    let _ = std::fs::remove_file(&archive);
                    return Err(CANCELLED.into());
                }
                d.store(0, Ordering::Relaxed);
                t.store(0, Ordering::Relaxed);
                match download_to(&url, &archive, &d, &t, &stop) {
                    Ok(()) => {
                        let result = crate::custom::store::install(&custom, &archive, &install);
                        let _ = std::fs::remove_file(&archive);
                        return result;
                    }
                    Err((e, retry)) => {
                        let _ = std::fs::remove_file(&archive);
                        error = format!("taiko.rs: {e}");
                        if !retry {
                            break;
                        }
                    }
                }
            }
            Err(error)
        })();
        let _ = tx.send(result);
    });
    Job {
        set,
        done,
        total,
        rx,
        maps: Vec::new(),
        update,
        cancel,
        old_version: Arc::default(),
    }
}

/// Installs website set `install` from archive `archive` (one opened in the game, which names
/// the set) whole into taiko.rs's own custom maps folder `custom`, on a background thread, like
/// [`import`]. `temporary`: delete the archive whatever happens.
pub fn import_custom(
    archive: PathBuf,
    name: &str,
    custom: PathBuf,
    install: crate::custom::store::Install,
    temporary: bool,
    maps: Vec<u64>,
) -> Job {
    let set = SetInfo {
        id: install.id,
        title: name.to_string(),
        ..SetInfo::default()
    };
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let result = crate::custom::store::install(&custom, &archive, &install);
        if temporary || result.is_ok() {
            let _ = std::fs::remove_file(&archive);
        }
        let _ = tx.send(result);
    });
    Job {
        set,
        done: Arc::default(),
        total: Arc::default(),
        rx,
        maps,
        update: false,
        cancel: Arc::default(),
        old_version: Arc::default(),
    }
}

/// Where a lobby map we don't have comes from: the website for a taiko.rs custom map
/// (`custom_set` names its set by the map's hash), else the osu! set its ID names, else the
/// mirrors' set with its title and difficulty.
pub(crate) fn lobby_set(
    m: &net::MapInfo,
    custom_set: impl FnOnce(u64) -> Option<u32>,
) -> Result<SetInfo, String> {
    let set = |id, custom| SetInfo {
        id,
        artist: m.artist.clone(),
        title: m.title.clone(),
        custom,
        ..SetInfo::default()
    };
    if let Some(id) = custom_set(m.hash) {
        return Ok(set(id, Some(CustomSet::default())));
    }
    if let Some(id) = m.set_id {
        return Ok(set(id, None));
    }
    search(
        &format!("{} {}", m.artist, m.title),
        Category::Any,
        SortKey::Relevance,
        true,
        SearchFilter::default(),
        0,
    )
    .and_then(|(sets, _)| {
        sets.into_iter()
            .find(|s| {
                s.title.eq_ignore_ascii_case(&m.title)
                    && s.diffs.iter().any(|d| d.version == m.version)
            })
            .ok_or_else(|| "not found on the mirrors".to_string())
    })
}

/// Receives a map set from the multiplayer host: feed the parts (None aborts); the job
/// reports the unpacked folder like a mirror download. A TJA chart (`pack_tja`) goes into the
/// TJA folder `tja`, the only place it's read from.
#[allow(clippy::too_many_arguments)]
pub fn receive(
    set: SetInfo,
    name: String,
    total: u64,
    map: u64,
    songs: PathBuf,
    custom: PathBuf,
    tja: Option<PathBuf>,
) -> (Job, Sender<Option<Vec<u8>>>) {
    let (feed, parts) = mpsc::channel::<Option<Vec<u8>>>();
    let (tx, rx) = mpsc::channel();
    let done = Arc::new(AtomicU64::new(0));
    let total_bytes = Arc::new(AtomicU64::new(total));
    let d = done.clone();
    static RECEIVE_SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = RECEIVE_SEQ.fetch_add(1, Ordering::Relaxed);
    std::thread::spawn(move || {
        let result = (|| {
            std::fs::create_dir_all(&songs).map_err(|e| e.to_string())?;
            let name = safe_folder_name(&name);
            let archive = songs.join(format!("{name}.{}.{seq}.osz.part", std::process::id()));
            let mut file = std::fs::File::create(&archive).map_err(|e| e.to_string())?;
            let mut got = 0u64;
            while got < total {
                match parts.recv() {
                    Ok(Some(bytes)) => {
                        file.write_all(&bytes).map_err(|e| e.to_string())?;
                        got += bytes.len() as u64;
                        d.store(got, Ordering::Relaxed);
                    }
                    _ => {
                        drop(file);
                        let _ = std::fs::remove_file(&archive);
                        return Err("the transfer was interrupted".to_string());
                    }
                }
            }
            drop(file);
            let courses = archive_tja_courses(&archive);
            if !courses.is_empty() {
                let result = unpack_tja(&archive, &courses, map, tja.as_deref(), &name);
                let _ = std::fs::remove_file(&archive);
                return result;
            }
            let result = holds_map(&archive, map).and_then(|_| {
                // In a folder of its own: what the host sent doesn't touch what's there. Only a
                // set's kinds of file: the host is just another player. A taiko.rs custom set goes
                // into taiko.rs's own folder, an osu! set into osu!'s Songs folder.
                let own = is_custom_archive(&archive);
                let root = if own { &custom } else { &songs };
                std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
                let dest = free_folder(root, &name);
                extract_keeping(&archive, &dest, &is_set_file)?;
                if own {
                    crate::custom::mark_origin(&dest, crate::custom::Origin::Lobby);
                }
                Ok(dest)
            });
            let _ = std::fs::remove_file(&archive);
            result
        })();
        let _ = tx.send(result);
    });
    (
        Job {
            set,
            done,
            total: total_bytes,
            rx,
            maps: Vec::new(),
            update: false,
            cancel: Arc::default(),
            old_version: Arc::default(),
        },
        feed,
    )
}

/// Imports an `.osz` that is already on disk (dropped on the window, opened with the game on
/// Android) like a download: unpacked into `songs/<name>/` on a background thread.
/// The archive is deleted once unpacked; if that fails it stays, unless it's `temporary` (a copy,
/// not the player's own file).
/// `maps`: the content hashes of its difficulties ([`archive_maps`]).
pub fn import(
    archive: PathBuf,
    name: &str,
    songs: PathBuf,
    temporary: bool,
    maps: Vec<u64>,
    origin: Option<crate::custom::Origin>,
) -> Job {
    let name = safe_folder_name(name);
    let set = SetInfo {
        // osu! names its exports "<set id> <artist> - <title>.osz".
        id: name
            .split(' ')
            .next()
            .and_then(|n| n.parse().ok())
            .unwrap_or(0),
        artist: String::new(),
        title: name.clone(),
        creator: String::new(),
        status: String::new(),
        diffs: Vec::new(),
        play_count: 0,
        favourite_count: 0,
        rating: 0.0,
        ranked_date: String::new(),
        genre_id: None,
        language_id: None,
        custom: None,
    };
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let result = std::fs::create_dir_all(&songs)
            .map_err(|e| e.to_string())
            .and_then(|_| {
                let dest = songs.join(&name);
                extract(&archive, &dest)?;
                if let Some(origin) = origin {
                    crate::custom::mark_origin(&dest, origin);
                }
                Ok(dest)
            });
        if temporary || result.is_ok() {
            let _ = std::fs::remove_file(&archive);
        }
        let _ = tx.send(result);
    });
    Job {
        set,
        done: Arc::default(),
        total: Arc::default(),
        rx,
        maps,
        update: false,
        cancel: Arc::default(),
        old_version: Arc::default(),
    }
}

/// How far along the download of the set `m` is from is, if there's one (None inside: it's going,
/// its size not known yet).
pub(crate) fn map_download(downloads: &[Job], m: &net::MapInfo) -> Option<Option<f32>> {
    downloads
        .iter()
        .find(|j| {
            j.set.is_osu_set(m.set_id) || (j.set.title == m.title && j.set.artist == m.artist)
        })
        .map(Job::fraction)
}

pub(crate) fn download_text(done: Option<f32>) -> String {
    match done {
        Some(f) => {
            let percent = f * 100.0;
            tr!("downloading {percent:.0}%", "ダウンロード中 {percent:.0}%", "скачивание {percent:.0}%"; [] [percent])
        }
        None => tr!("downloading...", "ダウンロード中...", "скачивание...").into(),
    }
}
