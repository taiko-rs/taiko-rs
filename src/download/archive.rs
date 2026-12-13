use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// Whether an archive is a taiko.rs custom set's: it has the website's marker
/// (`custom::SIDECAR`) or a `.tko` chart (which only taiko.rs plays).
pub fn is_custom_archive(archive: &Path) -> bool {
    let Some(mut zip) = std::fs::File::open(archive)
        .ok()
        .and_then(|f| zip::ZipArchive::new(f).ok())
    else {
        return false;
    };
    (0..zip.len()).any(|i| {
        zip.by_index_raw(i).is_ok_and(|e| {
            let name = e
                .name()
                .map(|n| n.replace('\\', "/").to_ascii_lowercase())
                .unwrap_or_default();
            let file = name.rsplit('/').next().unwrap_or(&name).to_string();
            file == crate::custom::SIDECAR || file.ends_with(".tko")
        })
    })
}

/// The manifest (`custom::SIDECAR`) an archive brings, if it has one: the website's archives of
/// its sets do.
pub fn archive_manifest(archive: &Path) -> Option<crate::custom::Manifest> {
    let file = std::fs::File::open(archive).ok()?;
    let mut zip = zip::ZipArchive::new(file).ok()?;
    let mut entry = zip.by_name(crate::custom::SIDECAR).ok()?;
    let mut text = String::new();
    entry
        .by_ref()
        .take(64 << 10)
        .read_to_string(&mut text)
        .ok()?;
    crate::custom::Manifest::parse(&text)
}

/// Raw bytes per transfer message (well under the room's line limit once base64-encoded).
pub const PART_BYTES: usize = 96 * 1024;

/// Packs a map set folder into an `.osz` (stored, not compressed: audio and images already
/// are). Refuses absurdly large folders. Only a set's own kinds of file go in
/// ([`is_set_file`]), and links aren't followed: what a host sends is the map, never other files
/// that happen to be next to it.
pub fn pack_folder(dir: &Path) -> Result<Vec<u8>, String> {
    const LIMIT: u64 = 300 << 20;
    let mut files = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).map_err(|e| e.to_string())?.flatten() {
            let Ok(kind) = e.file_type() else { continue };
            let p = e.path();
            if kind.is_dir() {
                if files.len() < 10_000 {
                    stack.push(p);
                }
            } else if kind.is_file() && is_set_file(&p) {
                files.push(p);
            }
        }
    }
    let size: u64 = files
        .iter()
        .filter_map(|f| std::fs::metadata(f).ok())
        .map(|m| m.len())
        .sum();
    if size > LIMIT {
        return Err(format!("the set is too big to send ({} MB)", size >> 20));
    }
    zip_files(dir, &files, size)
}

/// `files` (all in `dir` or below, `size` bytes together) zipped as they are, by their paths
/// from `dir`.
fn zip_files(dir: &Path, files: &[PathBuf], size: u64) -> Result<Vec<u8>, String> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::with_capacity(
        size as usize + 4096,
    )));
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for f in files {
        let Ok(rel) = f.strip_prefix(dir) else {
            continue;
        };
        let name = rel.to_string_lossy().replace('\\', "/");
        let bytes = std::fs::read(f).map_err(|e| e.to_string())?;
        zip.start_file(name, options).map_err(|e| e.to_string())?;
        zip.write_all(&bytes).map_err(|e| e.to_string())?;
    }
    Ok(zip.finish().map_err(|e| e.to_string())?.into_inner())
}

/// What a lobby host answers for its TJA chart when the server doesn't list
/// `online::TJA_LOBBY_FILES_FEATURE`; a player told it doesn't look on the mirrors.
pub const TJA_NOT_PASSED: &str = "this server doesn't pass TJA charts on";

/// A TJA chart file as a lobby host sends it: the `.tja` and the music and pictures it names
/// (`tja_maps::files_named`: beside it or below, never above), not the rest of its folder,
/// which can be a pack of other songs. With the name of the folder it goes into.
pub fn pack_tja(file: &Path) -> Result<(String, Vec<u8>), String> {
    const LIMIT: u64 = 300 << 20;
    let dir = file.parent().ok_or("the chart has no folder")?;
    let mut files = vec![file.to_path_buf()];
    for named in crate::tja_maps::files_named(file) {
        if named.is_file() && is_set_file(&named) && !files.contains(&named) {
            files.push(named);
        }
    }
    let size: u64 = files
        .iter()
        .filter_map(|f| std::fs::metadata(f).ok())
        .map(|m| m.len())
        .sum();
    if size > LIMIT {
        return Err(format!("the chart is too big to send ({} MB)", size >> 20));
    }
    // The chart's own folder, unless it lies loose in the TJA folder: then its name.
    let folder = Some(dir)
        .filter(|d| !crate::tja_maps::is_root(d))
        .and_then(Path::file_name)
        .or_else(|| file.file_stem())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok((folder, zip_files(dir, &files, size)?))
}

/// Whether `folder` is a set folder a lobby host may send: inside one of `roots` (the Songs
/// folders), and not one of them. A map lying loose in a Songs folder, or opened from anywhere
/// else (Downloads, the desktop), would otherwise send everything in the folder it's in.
pub fn is_set_folder(folder: &Path, roots: &[PathBuf]) -> bool {
    let real = |p: &Path| std::fs::canonicalize(p).ok();
    let Some(folder) = real(folder) else {
        return false;
    };
    roots
        .iter()
        .filter_map(|r| real(r))
        .any(|r| folder != r && folder.starts_with(&r))
}

/// A file's kind (its extension, lowercase) as Windows reads its name: without trailing dots and
/// spaces, since "x.exe." is saved as x.exe there. None for a name with a `:`, which on Windows
/// writes an NTFS stream ("x.exe:y.png" makes x.exe).
fn kind_of(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_string_lossy();
    if name.contains(':') {
        return None;
    }
    let name = name.trim_end_matches(['.', ' ']);
    Some(
        Path::new(name)
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default(),
    )
}

/// What a map set is made of: its maps and storyboard, and the music, sounds, images and videos
/// they use, and a taiko.rs custom set's number (`custom::SIDECAR`). A set from a lobby host is
/// sent and unpacked with only these.
pub fn is_set_file(path: &Path) -> bool {
    const KINDS: &[&str] = &[
        "osu", "osb", "tko", "mp3", "ogg", "wav", "flac", "jpg", "jpeg", "png", "gif", "webp",
        "bmp", "mp4", "avi", "flv", "wmv", "mkv", "webm", "m4v", "mov", "mpg", "mpeg",
    ];
    path.file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case(crate::custom::SIDECAR))
        || kind_of(path).is_some_and(|k| KINDS.contains(&k.as_str()))
}

/// Programs, scripts and shortcuts: no map set or skin needs one, and a double click on it in a
/// file manager would run it. No archive is unpacked with them (nor with Windows's folder
/// settings files, which can point Explorer elsewhere).
fn is_runnable(path: &Path) -> bool {
    const KINDS: &[&str] = &[
        "exe",
        "dll",
        "scr",
        "com",
        "pif",
        "bat",
        "cmd",
        "ps1",
        "psm1",
        "psd1",
        "vbs",
        "vbe",
        "js",
        "jse",
        "wsf",
        "wsh",
        "hta",
        "msi",
        "msp",
        "mst",
        "msc",
        "cpl",
        "lnk",
        "url",
        "scf",
        "inf",
        "reg",
        "jar",
        "appref-ms",
        "application",
        "gadget",
        "sys",
        "drv",
        "ocx",
        "sh",
        "desktop",
        "appimage",
        "command",
        "app",
        "pkg",
        "dmg",
        "deb",
        "rpm",
        "run",
    ];
    let named = path.file_name().is_some_and(|n| {
        let n = n.to_string_lossy().to_ascii_lowercase();
        let n = n.trim_end_matches(['.', ' ']);
        n == "desktop.ini" || n == "autorun.inf"
    });
    named || kind_of(path).is_none_or(|k| KINDS.contains(&k.as_str()))
}

pub(super) fn not_runnable(path: &Path) -> bool {
    !is_runnable(path)
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut lookup = [255u8; 256];
    for (i, &c) in B64.iter().enumerate() {
        lookup[c as usize] = i as u8;
    }
    let bytes: Vec<u8> = text.bytes().filter(|&c| c != b'=').collect();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let mut n = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            let v = lookup[c as usize];
            if v == 255 {
                return None;
            }
            n |= (v as u32) << (18 - 6 * i);
        }
        for i in 0..chunk.len().saturating_sub(1) {
            out.push((n >> (16 - 8 * i)) as u8);
        }
    }
    Some(out)
}

/// A folder name from another machine, made safe to create here.
pub fn safe_folder_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let clean = clean
        .trim()
        .trim_matches('.')
        .chars()
        .take(120)
        .collect::<String>();
    if clean.is_empty() {
        "map from host".into()
    } else {
        clean
    }
}

/// The difficulties in an `.osz`: each `.osu`'s header and content hash (the same hash as
/// `Entry::hash`), to tell whether the set is already in the list before unpacking it.
/// Whether the archive has the map with this content hash.
pub(super) fn holds_map(archive: &Path, map: u64) -> Result<(), String> {
    if archive_maps(archive)?.iter().any(|(_, hash)| *hash == map) {
        Ok(())
    } else {
        Err("that isn't the lobby's map".into())
    }
}

/// The hashes (`Entry::hash`) of the TJA courses in an archive's `.tja` files: none for a map
/// set, or one that can't be read.
pub(super) fn archive_tja_courses(archive: &Path) -> Vec<u64> {
    let Ok(f) = std::fs::File::open(archive) else {
        return Vec::new();
    };
    let Ok(mut zip) = zip::ZipArchive::new(f) else {
        return Vec::new();
    };
    let mut hashes = Vec::new();
    for i in 0..zip.len() {
        let Ok(mut entry) = zip.by_index(i) else {
            continue;
        };
        if !entry.is_file()
            || !entry
                .enclosed_name()
                .is_some_and(|n| crate::tja_maps::is_tja_file(&n))
        {
            continue;
        }
        let mut bytes = Vec::new();
        if entry
            .by_ref()
            .take(16 << 20)
            .read_to_end(&mut bytes)
            .is_err()
        {
            continue;
        }
        if let Ok(song) = taiko_logic::tja::parse_bytes(&bytes) {
            hashes.extend(song.courses.iter().map(|c| c.hash.short()));
        }
    }
    hashes
}

/// A TJA chart from the lobby host, unpacked into a folder of its own in the TJA folder `tja`
/// (with only its chart, music and pictures) once it's the lobby's: one of its `courses` is
/// `map`.
pub(super) fn unpack_tja(
    archive: &Path,
    courses: &[u64],
    map: u64,
    tja: Option<&Path>,
    name: &str,
) -> Result<PathBuf, String> {
    if !courses.contains(&map) {
        return Err("that isn't the lobby's map".into());
    }
    let root = tja.ok_or("there's no TJA folder to put the chart in")?;
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let dest = free_folder(root, name);
    extract_keeping(archive, &dest, &|p| {
        is_set_file(p) || crate::tja_maps::is_tja_file(p)
    })?;
    Ok(dest)
}

/// `name` in `songs`, or with a number if that's taken.
pub(super) fn free_folder(songs: &Path, name: &str) -> PathBuf {
    let dest = songs.join(name);
    if !dest.exists() {
        return dest;
    }
    (2..)
        .map(|n| songs.join(format!("{name} ({n})")))
        .find(|d| !d.exists())
        .unwrap_or(dest)
}

/// Where `dest` is unpacked to first. Added to the name, not replacing its end: a set called
/// "A.B" shouldn't share this with "A.C".
pub fn partial_of(dest: &Path) -> PathBuf {
    let mut name = dest.file_name().unwrap_or_default().to_os_string();
    name.push(".partial");
    dest.with_file_name(name)
}

/// Biggest archive taken from a lobby host: more than a host sends (`pack_folder`).
pub const MAX_HOST_MAP: u64 = 512 << 20;

/// Most an archive may unpack to, and the most files in it: sets and skins are far under
/// these, and a few bytes of zip can claim to be (or turn out to be) any size.
const MAX_UNPACKED: u64 = 2 << 30;
const MAX_ENTRIES: usize = 20_000;

/// Unpacks a zip into `to`, which is gone again if it fails. Entries that would land outside
/// `to` fail it (zip-slip), links aren't made, and programs and shortcuts are left out
/// ([`is_runnable`]).
pub fn unpack(archive: &Path, to: &Path) -> Result<(), String> {
    unpack_keeping(archive, to, &not_runnable)
}

/// [`unpack`] with only the files `keep` takes.
fn unpack_keeping(archive: &Path, to: &Path, keep: &dyn Fn(&Path) -> bool) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(to);
    let result = unpack_within(archive, to, MAX_UNPACKED, keep);
    if result.is_err() {
        let _ = std::fs::remove_dir_all(to);
    }
    result
}

pub(super) fn unpack_within(
    archive: &Path,
    to: &Path,
    limit: u64,
    keep: &dyn Fn(&Path) -> bool,
) -> Result<(), String> {
    let file = std::fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("not a beatmap archive ({e})"))?;
    if zip.len() > MAX_ENTRIES {
        return Err("too many files in the archive".into());
    }
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    let mut left = limit;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_symlink() {
            continue;
        }
        let path = entry
            .enclosed_name()
            .map(|p| to.join(p))
            .ok_or("the archive has a bad file path")?;
        if entry.is_dir() {
            std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
            continue;
        }
        if !keep(&path) {
            continue;
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let mut out = std::fs::File::create(&path).map_err(|e| e.to_string())?;
        // One byte past what's left tells a file that fits exactly from one that doesn't.
        let written = std::io::copy(&mut entry.by_ref().take(left + 1), &mut out)
            .map_err(|e| e.to_string())?;
        if written > left {
            return Err("the archive unpacks to too much".into());
        }
        left -= written;
    }
    Ok(())
}

pub fn archive_maps(archive: &Path) -> Result<Vec<(crate::beatmap::Meta, u64)>, String> {
    let file = std::fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("not a beatmap archive ({e})"))?;
    let mut maps = Vec::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        if !entry.is_file()
            || !entry.name().is_ok_and(|n| {
                let n = n.to_ascii_lowercase();
                // `.tko` is a map with the client's effects (custom maps made in the editor).
                n.ends_with(".osu") || n.ends_with(".tko")
            })
        {
            continue;
        }
        let mut bytes = Vec::new();
        entry
            .by_ref()
            .take(16 << 20)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        maps.push((
            crate::beatmap::read_meta(&String::from_utf8_lossy(&bytes)),
            crate::net::map_hash(&bytes),
        ));
    }
    Ok(maps)
}

/// Unpacks an `.osz` into `dest` (via a temporary folder, so a half-extracted set never shows up).
/// A set that is already there gets the archive's files on top: what else is in its folder (a
/// difficulty of your own) stays.
pub(super) fn extract(archive: &Path, dest: &Path) -> Result<(), String> {
    extract_keeping(archive, dest, &not_runnable)
}

/// [`extract`] with only the files `keep` takes.
pub(super) fn extract_keeping(
    archive: &Path,
    dest: &Path,
    keep: &dyn Fn(&Path) -> bool,
) -> Result<(), String> {
    extract_adding(archive, dest, keep, &[])
}

/// [`extract_keeping`], with files of its own (`add`: name, contents) put in the set's folder
/// next to the archive's.
pub(super) fn extract_adding(
    archive: &Path,
    dest: &Path,
    keep: &dyn Fn(&Path) -> bool,
    add: &[(String, Vec<u8>)],
) -> Result<(), String> {
    let tmp = partial_of(dest);
    unpack_keeping(archive, &tmp, keep)?;
    for (name, bytes) in add {
        if let Err(e) = std::fs::write(tmp.join(name), bytes) {
            let _ = std::fs::remove_dir_all(&tmp);
            return Err(format!("{name}: {e}"));
        }
    }
    let result = if dest.is_dir() {
        merge_preserving_charts(&tmp, dest)
    } else {
        std::fs::rename(&tmp, dest)
    };
    let _ = std::fs::remove_dir_all(&tmp);
    result.map_err(|e| e.to_string())
}

/// The suffix of the first backup of a chart replaced by an import.
pub const SET_ASIDE: &str = "replaced";

fn is_chart_file(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("osu") || e.eq_ignore_ascii_case("tko"))
}

pub(crate) fn put_aside(path: &Path, reserved: impl Fn(&Path) -> bool) -> std::io::Result<()> {
    use std::io::ErrorKind::AlreadyExists;

    let mut source = std::fs::File::open(path)?;
    let mut base = path.as_os_str().to_owned();
    base.push(".");
    base.push(SET_ASIDE);
    for number in 1.. {
        let mut name = base.clone();
        if number > 1 {
            name.push(format!(".{number}"));
        }
        let backup = PathBuf::from(name);
        if reserved(&backup) {
            continue;
        }
        match std::fs::File::create_new(&backup) {
            Ok(mut file) => {
                let result = std::io::copy(&mut source, &mut file);
                if result.is_err() {
                    drop(file);
                    let _ = std::fs::remove_file(&backup);
                }
                return result.map(|_| ());
            }
            Err(e) if e.kind() == AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}

fn same_contents(a: &Path, b: &Path) -> bool {
    match (std::fs::read(a), std::fs::read(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn merge_preserving_charts(new: &Path, folder: &Path) -> std::io::Result<()> {
    // A custom archive is authoritative even when it drops a difficulty.
    let replaces_set = new.join(crate::custom::SIDECAR).is_file();
    let reserved = |backup: &Path| new.join(backup.file_name().unwrap_or_default()).exists();
    let mut retired = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        if !is_chart_file(&path) {
            continue;
        }
        let incoming = new.join(entry.file_name());
        if incoming.exists() {
            if !same_contents(&path, &incoming) {
                put_aside(&path, reserved)?;
            }
        } else if replaces_set {
            put_aside(&path, reserved)?;
            retired.push(path);
        }
    }
    merge(new, folder)?;
    for path in retired {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

/// Moves everything in `from` into `into`, replacing files of the same name.
fn merge(from: &Path, into: &Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let to = into.join(entry.file_name());
        if entry.file_type()?.is_dir() && to.is_dir() {
            merge(&entry.path(), &to)?;
        } else {
            if to.is_dir() {
                std::fs::remove_dir_all(&to)?;
            }
            std::fs::rename(entry.path(), &to)?;
        }
    }
    Ok(())
}

/// The beatmap set ID a library folder or map belongs to: "123456 Artist - Title" folders, as
/// osu! names them.
pub fn set_id_of_folder(path: &Path) -> Option<u32> {
    let name = path.file_name()?.to_str()?;
    let digits: String = name.chars().take_while(|c| c.is_ascii_digit()).collect();
    (!digits.is_empty() && name[digits.len()..].starts_with(' '))
        .then(|| digits.parse().ok())
        .flatten()
}
