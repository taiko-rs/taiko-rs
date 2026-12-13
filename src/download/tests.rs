use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::net;

use super::archive::{
    extract, extract_keeping, free_folder, holds_map, not_runnable, unpack_within,
};
use super::checksums::{osu_file_sources, replacing};
use super::media::{
    cover_sources, cover_sources_with, fetch_cover_from, fetch_preview_into, preview_clip_sources,
    preview_clip_sources_with, preview_osu_sources,
};
use super::mirrors::{MIRRORS, default_mirror_order, unix_now};
use super::search::{matches_query, nekoha_page, parse_page_for, parse_sets, parse_sets_for};
use super::*;

/// A zip of (name, bytes) at a temporary path.
fn a_zip(tag: &str, entries: &[(&str, &[u8])]) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("taiko-unpack-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let archive = dir.join("a.osz");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&archive).unwrap());
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, bytes) in entries {
        zip.start_file(*name, stored).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
    (dir, archive)
}

#[test]
fn a_custom_sets_archive_is_told_by_its_marker_or_a_tko() {
    let (dir, osu) = a_zip(
        "kind-osu",
        &[("a [Oni].osu", b"osu"), ("audio.mp3", b"mp3")],
    );
    assert!(!is_custom_archive(&osu));
    assert_eq!(archive_manifest(&osu), None);
    let (_, tko) = a_zip("kind-tko", &[("a [Oni].TKO", b"tko")]);
    assert!(is_custom_archive(&tko));
    let (_, marked) = a_zip(
        "kind-marked",
        &[
            ("a [Oni].osu", b"osu"),
            (crate::custom::SIDECAR, b"{\"id\": 12, \"version\": 3}"),
        ],
    );
    assert!(is_custom_archive(&marked));
    let m = archive_manifest(&marked).unwrap();
    assert_eq!((m.id, m.version), (Some(12), Some(3)));
    std::fs::write(dir.join("not.zip"), "x").unwrap();
    assert!(!is_custom_archive(&dir.join("not.zip")));
}

#[test]
fn a_custom_lobby_map_comes_from_the_website_not_the_osu_set_its_id_names() {
    let m = net::MapInfo {
        hash: 0x4afe_7841_b490_d3f8,
        artist: "KNOWER".into(),
        title: "Time Traveler".into(),
        version: "Inner Oni".into(),
        rate: 1.0,
        from: None,
        // A custom map made from osu! set 622136 keeps its ID.
        set_id: Some(622_136),
        mods: Vec::new(),
        multiverse: None,
        shapeshift: None,
        seed: None,
        defense: None,
        stats: None,
        host_mods: false,
        freestyle: false,
    };
    let site = lobby_set(&m, |h| (h == m.hash).then_some(12)).unwrap();
    assert_eq!(site.id, 12);
    assert!(site.custom.is_some(), "the website's set 12");
    // A map the website doesn't know: the osu! set, as before.
    let osu = lobby_set(&m, |_| None).unwrap();
    assert_eq!(osu.id, 622_136);
    assert!(osu.custom.is_none());
}

#[test]
fn unpacking_stops_at_the_limit_and_leaves_nothing() {
    let (dir, archive) = a_zip(
        "limit",
        &[("a/map.osu", &[b'x'; 600]), ("b.bin", &[b'y'; 600])],
    );
    let to = dir.join("set");
    assert!(unpack_within(&archive, &to, 1200, &not_runnable).is_ok());
    assert_eq!(std::fs::read(to.join("a/map.osu")).unwrap().len(), 600);
    assert!(unpack_within(&archive, &dir.join("over"), 1199, &not_runnable).is_err());
    assert!(unpack(&archive, &to).is_ok());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_archive_reaching_outside_fails_and_is_cleaned_up() {
    let (dir, archive) = a_zip("slip", &[("ok.txt", b"fine"), ("../escape.txt", b"no")]);
    let to = dir.join("set");
    assert!(unpack(&archive, &to).is_err());
    assert!(!to.exists() && !dir.join("escape.txt").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_the_host_sends_leaves_existing_sets_alone() {
    let (dir, archive) = a_zip(
        "host",
        &[("map [Oni].osu", b"the lobby map"), ("run-me.bat", b"x")],
    );
    let songs = dir.join("Songs");
    let theirs = songs.join("999 Someone - Set");
    std::fs::create_dir_all(&theirs).unwrap();
    std::fs::write(theirs.join("map [Oni].osu"), b"mine").unwrap();
    let map = crate::net::map_hash(b"the lobby map");
    assert!(holds_map(&archive, map).is_ok());
    assert!(holds_map(&archive, map + 1).is_err());
    let dest = free_folder(&songs, "999 Someone - Set");
    extract(&archive, &dest).unwrap();
    assert_eq!(dest, songs.join("999 Someone - Set (2)"));
    assert_eq!(
        std::fs::read(theirs.join("map [Oni].osu")).unwrap(),
        b"mine"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn no_archive_unpacks_programs_or_shortcuts() {
    let (dir, archive) = a_zip(
        "runnable",
        &[
            ("map [Oni].osu", b"map"),
            ("bg.jpg", b"bg"),
            ("skin.ini", b"ini"),
            ("sb/notes.txt", b"txt"),
            ("setup.exe", b"MZ"),
            ("sb/run.BAT", b"x"),
            ("open me.lnk", b"x"),
            ("trailing.exe.", b"x"),
            ("trailing.exe ", b"x"),
            ("desktop.ini", b"x"),
        ],
    );
    let to = dir.join("set");
    unpack(&archive, &to).unwrap();
    let mut left: Vec<String> = Vec::new();
    let mut stack = vec![to.clone()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            if e.path().is_dir() {
                stack.push(e.path());
            } else {
                let rel = e.path().strip_prefix(&to).unwrap().to_path_buf();
                left.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    left.sort();
    assert_eq!(
        left,
        ["bg.jpg", "map [Oni].osu", "sb/notes.txt", "skin.ini"]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_set_from_the_host_keeps_only_map_files() {
    let (dir, archive) = a_zip(
        "host-kinds",
        &[
            ("map [Oni].osu", b"the lobby map"),
            ("audio.MP3", b"mp3"),
            ("sb/star.png", b"png"),
            (crate::custom::SIDECAR, b"{\"id\": 7}"),
            ("notes.txt", b"txt"),
            ("payload.dat", b"x"),
            ("x.exe:y.png", b"x"),
        ],
    );
    let dest = dir.join("Songs").join("set");
    extract_keeping(&archive, &dest, &is_set_file).unwrap();
    assert!(dest.join("map [Oni].osu").is_file());
    assert!(dest.join("audio.MP3").is_file());
    assert!(dest.join("sb/star.png").is_file());
    // A custom set stays one on the player's side.
    assert!(dest.join(crate::custom::SIDECAR).is_file());
    assert!(!dest.join("notes.txt").exists());
    assert!(!dest.join("payload.dat").exists());
    assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 4);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_host_packs_only_the_set_and_only_from_a_set_folder() {
    let dir = std::env::temp_dir().join(format!("taiko-pack-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let songs = dir.join("Songs");
    let set = songs.join("1 A - T");
    std::fs::create_dir_all(set.join("sb")).unwrap();
    std::fs::write(set.join("map [Oni].osu"), b"map").unwrap();
    std::fs::write(set.join("sb").join("star.png"), b"png").unwrap();
    std::fs::write(set.join("passwords.txt"), b"secret").unwrap();
    std::fs::write(set.join("tool.exe"), b"MZ").unwrap();
    let bytes = pack_folder(&set).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut names: Vec<String> = (0..zip.len())
        .map(|i| zip.by_index(i).unwrap().name().unwrap().to_string())
        .collect();
    names.sort();
    assert_eq!(names, ["map [Oni].osu", "sb/star.png"]);

    // A loose map: its folder is the Songs folder itself, or somewhere else entirely.
    let downloads = dir.join("Downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    let roots = [songs.clone()];
    assert!(is_set_folder(&set, &roots));
    assert!(is_set_folder(&set.join("sb"), &roots));
    assert!(!is_set_folder(&songs, &roots));
    assert!(!is_set_folder(&downloads, &roots));
    assert!(!is_set_folder(&dir, &roots));
    assert!(!is_set_folder(&songs.join("..").join("Downloads"), &roots));
    assert!(!is_set_folder(&songs.join("gone"), &roots));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_cancelled_download_stops_before_asking_anyone_and_says_so() {
    let songs = std::env::temp_dir().join(format!("taiko-rs-cancel-{}", std::process::id()));
    let (done, total) = Default::default();
    let cancel = AtomicBool::new(true);
    // Nothing listens there: asking would fail with another error, not "cancelled".
    let sources = [("nowhere", "http://127.0.0.1:9/set".to_string())];
    let started = std::time::Instant::now();
    let got = fetch(&sources, "1 A - T", &songs, &done, &total, &cancel, None);
    assert_eq!(got, Err(CANCELLED.to_string()));
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(!songs.join("1 A - T").exists());
    let _ = std::fs::remove_dir_all(&songs);
}

#[test]
fn dotted_names_keep_their_own_partial_folder() {
    assert_ne!(
        partial_of(Path::new("Songs/A.B")),
        partial_of(Path::new("Songs/A.C"))
    );
}

#[test]
fn parses_search_results_and_keeps_taiko_difficulties() {
    let json = r#"[{"id": 7, "artist": "A", "title": "T: x?", "creator": "c", "status": "ranked", "beatmaps": [
        {"version": "Oni", "mode": "taiko", "mode_int": 1, "difficulty_rating": 4.5},
        {"version": "Kantan", "mode": "taiko", "mode_int": 1, "difficulty_rating": 1.2},
        {"version": "Insane", "mode": "osu", "mode_int": 0, "difficulty_rating": 5.0}]},
        {"id": 8, "beatmaps": [{"version": "4K", "mode": "mania", "mode_int": 3, "difficulty_rating": 2.0}]}]"#;
    let (sets, count) = parse_sets(json).unwrap();
    assert_eq!(count, 2, "the reply's own count, for paging");
    assert_eq!(sets.len(), 1, "sets without taiko difficulties are dropped");
    let names: Vec<(&str, f32)> = sets[0]
        .diffs
        .iter()
        .map(|d| (d.version.as_str(), d.stars))
        .collect();
    assert_eq!(names, vec![("Kantan", 1.2), ("Oni", 4.5)]);
    assert_eq!(sets[0].folder_name(), "7 A - T_ x_");
    assert_eq!(set_id_of_folder(Path::new("/s/7 A - T_ x_")), Some(7));
    assert_eq!(set_id_of_folder(Path::new("/s/Some folder")), None);
}

#[test]
fn md5_matches_the_rfc_examples() {
    assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
    assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
    assert_eq!(
        md5_hex(b"message digest"),
        "f96b697d7cb7938d525a2f31aaf161d0"
    );
    assert_eq!(
        md5_hex(
            b"12345678901234567890123456789012345678901234567890123456789012345678901234567890"
        ),
        "57edf4a22be3c955ac49da2e2107b67a"
    );
}

fn online_set() -> OnlineSet {
    let diff = |md5: &str, version: &str| OnlineDiff {
        md5: md5.into(),
        version: Some(version.into()),
    };
    [(1, diff("aa", "Oni")), (2, diff("bb", "Inner Oni"))].into()
}

#[test]
fn a_set_is_outdated_when_one_of_its_own_difficulties_changed() {
    let online = online_set();
    let here = |v: &[(Option<u32>, &str, &str)]| {
        v.iter()
            .map(|(id, version, m)| (*id, version.to_string(), m.to_string()))
            .collect::<Vec<_>>()
    };
    assert!(!outdated(
        &here(&[
            (Some(1), "Oni", "aa"),
            (Some(2), "Inner Oni", "bb"),
            (None, "mine", "home-made")
        ]),
        &online
    ));
    // A new difficulty online alone doesn't make the ones here outdated.
    assert!(!outdated(&here(&[(Some(1), "Oni", "aa")]), &online));
    assert!(outdated(
        &here(&[(Some(1), "Oni", "aa"), (Some(2), "inner oni", "old")]),
        &online
    ));
    // Copies with a rate baked in keep the original's IDs: they aren't a newer version.
    assert!(!outdated(
        &here(&[
            (Some(1), "Oni", "aa"),
            (Some(1), "Oni 1.2x", "rated"),
            (Some(2), "Inner Oni (OD8)", "od")
        ]),
        &online
    ));
    // Nor is a difficulty osu! no longer has (or never had) under that ID.
    assert!(!outdated(&here(&[(Some(3), "Oni", "cc")]), &online));
    // A mirror that doesn't name the difficulties: only files osu! has are the set's own.
    let unnamed: OnlineSet = [(
        1,
        OnlineDiff {
            md5: "aa".into(),
            version: None,
        },
    )]
    .into();
    assert!(!outdated(&here(&[(Some(1), "Oni", "old")]), &unnamed));
    assert!(is_own(Some(9), "anything", "aa", &unnamed));
}

/// The bug a player hit: updating a set took the copies of its difficulties with rates baked
/// in (they carry the original's IDs) along with the old difficulties.
#[test]
fn an_update_leaves_edited_copies_and_home_made_difficulties_alone() {
    let dir = std::env::temp_dir().join(format!("taiko-rs-update-own-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let online = online_set();
    let files = [
        ("A - T [Oni].osu", Some(1), "Oni", "old version"),
        ("A - T [Oni 1.2x].osu", Some(1), "Oni 1.2x", "rated"),
        (
            "A - T [Inner Oni (OD8)].osu",
            Some(2),
            "Inner Oni (OD8)",
            "od changed",
        ),
        ("A - T [mine].osu", None, "mine", "home-made"),
    ];
    let mut here = Vec::new();
    for (name, id, version, text) in files {
        std::fs::write(dir.join(name), text).unwrap();
        here.push(LocalDiff {
            id,
            version: version.into(),
            path: dir.join(name),
        });
    }
    let replaced: Vec<PathBuf> = here
        .iter()
        .filter(|m| {
            is_own(
                m.id,
                &m.version,
                &md5_hex(&std::fs::read(&m.path).unwrap()),
                &online,
            )
        })
        .map(|m| m.path.clone())
        .collect();
    assert_eq!(replaced, [dir.join("A - T [Oni].osu")]);
    replacing(&replaced, || {
        std::fs::write(dir.join("A - T [Oni].osu"), "new").map_err(|e| e.to_string())
    })
    .unwrap();
    for (name, _, _, text) in &files[1..] {
        assert_eq!(
            std::fs::read_to_string(dir.join(name)).unwrap(),
            *text,
            "{name}"
        );
    }
    assert_eq!(
        std::fs::read_to_string(dir.join("A - T [Oni].osu")).unwrap(),
        "new"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_update_replaces_the_old_difficulties_or_puts_them_back_if_it_fails() {
    let dir = std::env::temp_dir().join(format!("taiko-rs-update-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (kept, renamed) = (
        dir.join("A - T [Oni].osu"),
        dir.join("A - T [Muzukashii].osu"),
    );
    let own = dir.join("A - T [mine].osu");
    for p in [&kept, &renamed, &own] {
        std::fs::write(p, "old").unwrap();
    }
    let old = [kept.clone(), renamed.clone()];
    assert!(replacing(&old, || Err::<(), _>("mirror down".into())).is_err());
    for p in [&kept, &renamed, &own] {
        assert_eq!(std::fs::read_to_string(p).unwrap(), "old");
    }
    // The new version keeps one difficulty's name and drops the other's.
    replacing(&old, || {
        std::fs::write(&kept, "new").map_err(|e| e.to_string())
    })
    .unwrap();
    assert_eq!(std::fs::read_to_string(&kept).unwrap(), "new");
    assert!(!renamed.exists());
    assert_eq!(std::fs::read_to_string(&own).unwrap(), "old");
    assert_eq!(
        std::fs::read_dir(&dir).unwrap().count(),
        2,
        "nothing set aside is left behind"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn base64_round_trips() {
    for len in 0..40usize {
        let data: Vec<u8> = (0..len).map(|i| (i * 37 + 11) as u8).collect();
        assert_eq!(base64_decode(&base64_encode(&data)).unwrap(), data);
    }
    assert_eq!(base64_encode(b"taiko"), "dGFpa28=");
    assert_eq!(safe_folder_name("../../etc"), "_.._etc");
}

#[test]
fn reimporting_twice_keeps_both_local_edits() {
    use std::io::Write;

    let root = std::env::temp_dir().join(format!("taiko-import-backups-{}", std::process::id()));
    let archive = root.join("set.osz");
    let dest = root.join("set");
    std::fs::create_dir_all(&dest).unwrap();
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&archive).unwrap());
    zip.start_file("Oni.osu", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"archive").unwrap();
    zip.finish().unwrap();

    let chart = dest.join("Oni.osu");
    std::fs::write(&chart, b"first edit").unwrap();
    extract(&archive, &dest).unwrap();
    std::fs::write(&chart, b"second edit").unwrap();
    extract(&archive, &dest).unwrap();
    let current = std::fs::read(&chart);
    let first = std::fs::read(dest.join("Oni.osu.replaced"));
    let second = std::fs::read(dest.join("Oni.osu.replaced.2"));
    std::fs::remove_dir_all(root).unwrap();
    assert_eq!(current.unwrap(), b"archive");
    assert_eq!(first.unwrap(), b"first edit");
    assert_eq!(second.unwrap(), b"second edit");
}

#[cfg(unix)]
#[test]
fn import_stops_if_it_cannot_back_up_the_chart() {
    use std::io::Write;

    let root =
        std::env::temp_dir().join(format!("taiko-import-backup-error-{}", std::process::id()));
    let archive = root.join("set.osz");
    let dest = root.join("set");
    std::fs::create_dir_all(&dest).unwrap();
    let name = format!("{}.osu", "a".repeat(251));
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&archive).unwrap());
    zip.start_file(&name, zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"archive").unwrap();
    zip.finish().unwrap();

    let chart = dest.join(name);
    std::fs::write(&chart, b"local edit").unwrap();
    let result = extract(&archive, &dest);
    let current = std::fs::read(&chart);
    let partial = partial_of(&dest).exists();
    std::fs::remove_dir_all(root).unwrap();
    assert!(result.is_err());
    assert_eq!(current.unwrap(), b"local edit");
    assert!(!partial);
}

#[test]
fn importing_a_set_again_keeps_what_else_is_in_its_folder() {
    use std::io::Write;
    let root = std::env::temp_dir().join(format!("taiko-rs-extract-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let archive = root.join("set.osz");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&archive).unwrap());
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("map [Oni].osu", stored).unwrap();
    zip.write_all(b"new").unwrap();
    zip.finish().unwrap();
    let dest = root.join("123 Artist - Title");
    std::fs::create_dir_all(&dest).unwrap();
    std::fs::write(dest.join("map [Oni].osu"), b"old").unwrap();
    std::fs::write(dest.join("map [My Inner Oni].osu"), b"mine").unwrap();
    extract(&archive, &dest).unwrap();
    assert_eq!(std::fs::read(dest.join("map [Oni].osu")).unwrap(), b"new");
    assert_eq!(
        std::fs::read(dest.join(format!("map [Oni].osu.{SET_ASIDE}"))).unwrap(),
        b"old",
        "the overwritten chart is preserved as .replaced"
    );
    assert_eq!(
        std::fs::read(dest.join("map [My Inner Oni].osu")).unwrap(),
        b"mine"
    );
    assert!(
        !dest
            .join(format!("map [My Inner Oni].osu.{SET_ASIDE}"))
            .exists()
    );
    // Re-extracting an identical file does not leave a spurious .replaced backup.
    let _ = std::fs::remove_file(dest.join(format!("map [Oni].osu.{SET_ASIDE}")));
    extract(&archive, &dest).unwrap();
    assert!(!dest.join(format!("map [Oni].osu.{SET_ASIDE}")).exists());

    // A custom archive (with SIDECAR) also preserves same-named charts whose bytes differ.
    let custom_archive = root.join("custom-same-name.rsz");
    {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&custom_archive).unwrap());
        zip.start_file("map [Oni].osu", stored).unwrap();
        zip.write_all(b"site-v1").unwrap();
        zip.start_file(crate::custom::SIDECAR, stored).unwrap();
        zip.write_all(b"{\"id\": 42}\n").unwrap();
        zip.finish().unwrap();
    }
    let custom_dest = root.join("42 Artist - Title");
    std::fs::create_dir_all(&custom_dest).unwrap();
    std::fs::write(custom_dest.join("map [Oni].osu"), b"my-local-edits").unwrap();
    extract(&custom_archive, &custom_dest).unwrap();
    assert_eq!(
        std::fs::read(custom_dest.join("map [Oni].osu")).unwrap(),
        b"site-v1"
    );
    assert_eq!(
        std::fs::read(custom_dest.join(format!("map [Oni].osu.{SET_ASIDE}"))).unwrap(),
        b"my-local-edits",
        "same-named local chart is kept as .replaced instead of destroyed"
    );
    assert!(!dest.with_extension("partial").exists());
    let maps = archive_maps(&archive).unwrap();
    assert_eq!(
        maps.iter().map(|m| m.1).collect::<Vec<_>>(),
        [crate::net::map_hash(b"new")]
    );
    // A custom map's `.tko` counts as a map too.
    let tko = root.join("custom.osz");
    {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&tko).unwrap());
        zip.start_file("a [Oni].tko", zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut zip, b"tko map").unwrap();
        zip.finish().unwrap();
    }
    assert_eq!(archive_maps(&tko).unwrap().len(), 1);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_imported_archive_is_deleted_only_once_it_is_unpacked() {
    use std::io::Write;
    let root = std::env::temp_dir().join(format!("taiko-rs-import-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let songs = root.join("Songs");

    let good = root.join("good.osz");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&good).unwrap());
    zip.start_file("map [Oni].osu", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"map").unwrap();
    zip.finish().unwrap();
    let unpacked = import(good.clone(), "good", songs.clone(), false, Vec::new(), None)
        .rx
        .recv()
        .unwrap()
        .unwrap();
    assert!(unpacked.join("map [Oni].osu").is_file());
    assert!(!good.exists());

    let broken = root.join("broken.osz");
    std::fs::write(&broken, b"not a zip").unwrap();
    assert!(
        import(
            broken.clone(),
            "broken",
            songs.clone(),
            false,
            Vec::new(),
            None
        )
        .rx
        .recv()
        .unwrap()
        .is_err()
    );
    assert!(broken.exists());
    // A temporary copy doesn't stay around either way.
    assert!(
        import(broken.clone(), "broken", songs, true, Vec::new(), None)
            .rx
            .recv()
            .unwrap()
            .is_err()
    );
    assert!(!broken.exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_loved_here_search_matches_every_word_anywhere_or_the_set_id() {
    let set = SetInfo {
        id: 1098825,
        artist: "Camellia".into(),
        title: "Exit This Earth's Atomosphere".into(),
        creator: "Mapper".into(),
        diffs: vec![Diff {
            id: 1,
            version: "Inner Oni".into(),
            stars: 6.0,
        }],
        ..SetInfo::default()
    };
    assert!(matches_query(&set, ""));
    assert!(matches_query(&set, "camellia earth"));
    assert!(matches_query(&set, "INNER oni"));
    assert!(matches_query(&set, "1098825"));
    assert!(!matches_query(&set, "camellia kantan"));
    assert!(!matches_query(&set, "109882"));
}

#[test]
fn nothing_loved_here_asks_no_mirror() {
    assert_eq!(
        loved_here(&[], "", SortKey::Relevance, true, &|_, _, _| {}).map(|s| s.len()),
        Ok(0)
    );
}

#[test]
fn parses_nekoha_wrapped_search_results() {
    let json = r#"{"beatmapsets":[
        {"id": 2617901, "artist": "kaitendaentai", "title": "Hubris", "creator": "ulko", "status": "ranked",
         "ranked_date": "2026-11-24T00:03:28Z", "favourite_count": 4, "play_count": 100,
         "beatmaps": [
             {"id": 2, "version": "Oni", "mode": "taiko", "mode_int": 1, "difficulty_rating": 6.2},
             {"id": 1, "version": "Kantan", "mode": "taiko", "mode_int": 1, "difficulty_rating": 1.9},
             {"id": 3, "version": "4K", "mode": "mania", "mode_int": 3, "difficulty_rating": 4.0}
         ]},
        {"id": 9, "beatmaps": [{"id": 4, "version": "Std", "mode": "osu", "mode_int": 0, "difficulty_rating": 3.0}]}
    ]}"#;
    let (sets, count) = parse_sets_for(json, SearchStyle::Nekoha).unwrap();
    assert_eq!(count, 2);
    assert_eq!(sets.len(), 1);
    assert_eq!(sets[0].id, 2617901);
    assert_eq!(sets[0].diffs.len(), 2);
    assert_eq!(sets[0].diffs[0].version, "Kantan");
    assert_eq!(sets[0].diffs[1].version, "Oni");
}

#[test]
fn mirror_router_promotes_working_fallback_and_persists_across_restarts() {
    let dir = std::env::temp_dir().join(format!(
        "taiko-rs-mirror-router-persist-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("mirror-order");
    let defaults = vec![
        "osu.direct".to_string(),
        "mirror.nekoha.moe".to_string(),
        "mirror.hinamizawa.ai".to_string(),
        "catboy.best".to_string(),
    ];
    let names = [
        "osu.direct",
        "mirror.nekoha.moe",
        "mirror.hinamizawa.ai",
        "catboy.best",
    ];
    let t0 = Instant::now();
    let mut r = MirrorRouter::new(defaults.clone(), Some(path.clone()));
    assert_eq!(r.ordered(&names, t0), vec![0, 1, 2, 3]);

    // Primary fails transiently; fallback succeeds and takes over permanently.
    r.record_failure("osu.direct", FailureKind::Transient, t0);
    r.record_success("mirror.nekoha.moe", t0);

    // During cooldown, nekoha is first and osu.direct is only asked after every healthy
    // mirror (a set only it has is still found).
    assert_eq!(
        r.ordered(&names, t0 + Duration::from_secs(30)),
        vec![1, 2, 3, 0]
    );
    // After cooldown expires, nekoha stays #1 and osu.direct returns behind it.
    assert_eq!(
        r.ordered(&names, t0 + Duration::from_secs(180)),
        vec![1, 0, 2, 3]
    );
    // Persisted order survives a fresh router load (next launch).
    let reloaded = MirrorRouter::new(defaults, Some(path));
    assert_eq!(reloaded.order()[0], "mirror.nekoha.moe");
    assert_eq!(reloaded.ordered(&names, t0), vec![1, 0, 2, 3]);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn mirror_router_demotes_blocked_mirror_and_recovers_when_all_cooling() {
    let defaults = vec![
        "osu.direct".to_string(),
        "mirror.nekoha.moe".to_string(),
        "catboy.best".to_string(),
    ];
    let names = ["osu.direct", "mirror.nekoha.moe", "catboy.best"];
    let t0 = Instant::now();
    let mut r = MirrorRouter::new(defaults, None);

    // 403 immediately demotes catboy.best to the back and skips it while healthy ones exist.
    r.record_failure("catboy.best", FailureKind::Blocked, t0);
    assert_eq!(r.ordered(&names, t0 + Duration::from_secs(1)), vec![0, 1]);
    assert_eq!(r.order().last().map(String::as_str), Some("catboy.best"));

    // Transient failures on the remaining mirrors leave every mirror in cooldown (e.g. brief
    // offline blip): ordered() must still return all mirrors so the player is never locked
    // out, trying soonest-expiring non-blocked mirrors first and blocked mirrors dead last.
    r.record_failure(
        "osu.direct",
        FailureKind::Transient,
        t0 + Duration::from_secs(1),
    );
    r.record_failure(
        "mirror.nekoha.moe",
        FailureKind::Transient,
        t0 + Duration::from_secs(5),
    );
    assert_eq!(
        r.ordered(&names, t0 + Duration::from_secs(10)),
        vec![0, 1, 2]
    );
}

#[test]
fn mirror_router_keeps_healthy_primary_and_escalates_repeated_failures() {
    let defaults = vec!["osu.direct".to_string(), "mirror.nekoha.moe".to_string()];
    let names = ["osu.direct", "mirror.nekoha.moe"];
    let t0 = Instant::now();
    let mut r = MirrorRouter::new(defaults, None);

    // Fallback succeeding after a 404 (primary never marked unhealthy) does not demote primary.
    r.record_success("mirror.nekoha.moe", t0);
    assert_eq!(r.ordered(&names, t0), vec![0, 1]);

    // Parallel failures in the same outage wave count as a single 2-minute cooldown.
    r.record_failure("osu.direct", FailureKind::Transient, t0);
    r.record_failure(
        "osu.direct",
        FailureKind::Transient,
        t0 + Duration::from_secs(1),
    );
    assert_eq!(r.ordered(&names, t0 + Duration::from_secs(60)), vec![1, 0]);
    assert_eq!(r.ordered(&names, t0 + Duration::from_secs(121)), vec![0, 1]);

    // Failing again after cooldown expires escalates to 10 minutes.
    let t2 = t0 + Duration::from_secs(125);
    r.record_failure("osu.direct", FailureKind::Transient, t2);
    assert_eq!(r.ordered(&names, t2 + Duration::from_secs(300)), vec![1, 0]);
    assert_eq!(r.ordered(&names, t2 + Duration::from_secs(601)), vec![0, 1]);
}

#[test]
fn a_learned_mirror_order_expires_and_an_unstamped_one_is_ignored() {
    let dir =
        std::env::temp_dir().join(format!("taiko-rs-mirror-router-ttl-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("mirror-order");
    let defaults = vec!["osu.direct".to_string(), "mirror.nekoha.moe".to_string()];
    let day = 24 * 60 * 60;
    std::fs::write(&path, "saved 1000000\nmirror.nekoha.moe\nosu.direct\n").unwrap();
    let r = MirrorRouter::new_at(defaults.clone(), Some(path.clone()), 1_000_000 + day / 2);
    assert_eq!(r.order()[0], "mirror.nekoha.moe", "kept within a day");
    let r = MirrorRouter::new_at(defaults.clone(), Some(path.clone()), 1_000_000 + 2 * day);
    assert_eq!(
        r.order()[0],
        "osu.direct",
        "the default order is back after a day"
    );
    // An order written by an older build (no time) isn't trusted.
    std::fs::write(&path, "mirror.nekoha.moe\nosu.direct\n").unwrap();
    let r = MirrorRouter::new_at(defaults, Some(path), 1_000_000);
    assert_eq!(r.order()[0], "osu.direct");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_nekoha_page_of_100_is_cut_to_the_same_50_sets_other_mirrors_give() {
    assert_eq!(nekoha_page(0), (1, 0));
    assert_eq!(nekoha_page(1), (1, 50));
    assert_eq!(nekoha_page(2), (2, 0));
    let sets: Vec<serde_json::Value> = (0..100)
        .map(|i| {
            serde_json::json!({
                "id": i + 1, "artist": "a", "title": "t", "creator": "c", "status": "ranked",
                "beatmaps": [{"id": i + 1000, "version": "Oni", "mode": "taiko",
                              "mode_int": 1, "difficulty_rating": 5.0}]
            })
        })
        .collect();
    let full = serde_json::json!({ "beatmapsets": sets }).to_string();
    let (first, count) = parse_page_for(&full, SearchStyle::Nekoha, 0).unwrap();
    assert_eq!(first.len(), 50);
    assert_eq!((first[0].id, first[49].id), (1, 50));
    assert_eq!(count, PAGE, "a full reply may have more");
    let (second, count) = parse_page_for(&full, SearchStyle::Nekoha, 1).unwrap();
    assert_eq!((second[0].id, second[49].id), (51, 100));
    assert_eq!(count, PAGE);
    // A short last page: 60 sets, so our page 1 holds 10 and nothing comes after.
    let short = serde_json::json!({ "beatmapsets": &sets_short(60) }).to_string();
    let (tail, count) = parse_page_for(&short, SearchStyle::Nekoha, 1).unwrap();
    assert_eq!(tail.len(), 10);
    assert!(count < PAGE);
}

fn sets_short(n: usize) -> Vec<serde_json::Value> {
    (0..n)
        .map(|i| {
            serde_json::json!({
                "id": i + 1, "beatmaps": [{"id": i + 1000, "version": "Oni", "mode": "taiko",
                                           "mode_int": 1, "difficulty_rating": 5.0}]
            })
        })
        .collect()
}

#[test]
fn aborting_an_earlier_host_receive_does_not_delete_a_newer_transfers_part_file() {
    let map_bytes = b"osu file format v14\n[Metadata]\nTitle:T\nArtist:A\nVersion:Oni\n";
    let (dir, zip_path) = a_zip("receive-unique", &[("map [Oni].osu", map_bytes)]);
    let archive_bytes = std::fs::read(&zip_path).unwrap();
    let hash = crate::net::map_hash(map_bytes);
    let songs = dir.join("Songs");
    let custom = dir.join("Custom");
    let mid = archive_bytes.len() / 2;

    let (job1, feed1) = receive(
        SetInfo::default(),
        "42 A - T".into(),
        archive_bytes.len() as u64,
        hash,
        songs.clone(),
        custom.clone(),
        None,
    );
    feed1.send(Some(archive_bytes[..mid].to_vec())).unwrap();

    let (job2, feed2) = receive(
        SetInfo::default(),
        "42 A - T".into(),
        archive_bytes.len() as u64,
        hash,
        songs.clone(),
        custom.clone(),
        None,
    );
    feed2.send(Some(archive_bytes[..mid].to_vec())).unwrap();

    // Wait until both threads have created their .part files, then abort transfer 1.
    let deadline = Instant::now() + Duration::from_secs(5);
    while (job1.done.load(Ordering::Relaxed) == 0 || job2.done.load(Ordering::Relaxed) == 0)
        && Instant::now() < deadline
    {
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(feed1);
    assert!(
        job1.rx
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .is_err()
    );

    // Transfer 2 finishes and unpacks cleanly even after transfer 1 cleaned up.
    feed2.send(Some(archive_bytes[mid..].to_vec())).unwrap();
    let dest = job2
        .rx
        .recv_timeout(Duration::from_secs(5))
        .unwrap()
        .expect("second transfer must survive first transfer cleanup");
    assert!(dest.join("map [Oni].osu").is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn no_download_or_preview_source_contacts_ppy_sh() {
    let mut urls: Vec<String> = Vec::new();
    urls.extend(osu_file_sources());
    urls.extend(preview_osu_sources(75).into_iter().map(|(_, u)| u));
    urls.extend(preview_clip_sources(1, 75).into_iter().map(|(_, u, _)| u));
    urls.extend(cover_sources(1, Some(75)).into_iter().map(|(_, u)| u));
    urls.extend(cover_sources(1, None).into_iter().map(|(_, u)| u));
    for m in MIRRORS {
        urls.push(m.search.into());
        urls.push(m.set.into());
        urls.push(m.download.into());
        urls.push(m.osu.into());
    }
    assert!(!urls.is_empty());
    for url in urls {
        assert!(
            !url.to_ascii_lowercase().contains("ppy.sh"),
            "client must not contact ppy.sh: {url}"
        );
    }
}

#[test]
fn fetch_cover_from_falls_back_past_errors_and_non_images() {
    use std::io::{BufRead, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F'];
    let jpeg_reply = jpeg.clone();
    std::thread::spawn(move || {
        for _ in 0..3 {
            let Ok((stream, _)) = listener.accept() else {
                break;
            };
            let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
            let mut out = stream;
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() {
                continue;
            }
            loop {
                let mut h = String::new();
                if reader.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() {
                    break;
                }
            }
            let path = line.split_whitespace().nth(1).unwrap_or("");
            if path == "/err" {
                let _ = out.write_all(
                    b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
            } else if path == "/html" {
                let body = b"<html>nope</html>";
                let _ = write!(
                    out,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = out.write_all(body);
            } else {
                let _ = write!(
                    out,
                    "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    jpeg_reply.len()
                );
                let _ = out.write_all(&jpeg_reply);
            }
        }
    });

    let dir = std::env::temp_dir().join(format!("taiko-rs-cover-fallback-{}", std::process::id()));
    let file = dir.join("o1.img");
    let router = Mutex::new(MirrorRouter::new(default_mirror_order(), None));
    let sources = vec![
        ("osu.direct", format!("{base}/err")),
        ("catboy.best", format!("{base}/html")),
        ("mirror.hinamizawa.ai", format!("{base}/ok")),
    ];
    fetch_cover_from(&sources, &file, &router, Duration::from_secs(5)).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), jpeg);
    // Failing mirrors were put in cooldown so subsequent cover requests try the working one first.
    let ordered = cover_sources_with(&router, 1, Some(75));
    assert_eq!(ordered[0].0, "mirror.hinamizawa.ai");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn preview_clip_sources_prefer_short_previews_and_respect_mirror_health() {
    let router = Mutex::new(MirrorRouter::new(default_mirror_order(), None));
    let default = preview_clip_sources_with(&router, 2645097, 5970506);
    assert_eq!(default[0].0, "mirror.hinamizawa.ai");
    assert!(default[0].1.contains("/v3/osu/music/preview/2645097"));
    assert!(default[0].2, "hinamizawa preview starts at PreviewTime");
    assert_eq!(default[1].0, "catboy.best");
    assert!(!default[1].2, "catboy preview starts at 0:00");
    // Full-track osu.direct audio stays last as a fallback.
    assert_eq!(default[2].0, "osu.direct");
    assert!(!default[2].2, "osu.direct full audio starts at 0:00");

    // When hinamizawa enters cooldown, catboy.best moves ahead of it, while osu.direct stays last.
    router.lock().unwrap().record_failure(
        "mirror.hinamizawa.ai",
        FailureKind::Transient,
        Instant::now(),
    );
    let failover = preview_clip_sources_with(&router, 2645097, 5970506);
    assert_eq!(failover[0].0, "catboy.best");
    assert_eq!(failover[1].0, "mirror.hinamizawa.ai");
    assert_eq!(failover[2].0, "osu.direct");
}

#[test]
fn fetch_preview_reuses_cached_cover_and_records_clip_mirror_failures() {
    use std::io::{BufRead, Write};
    use std::sync::atomic::{AtomicUsize, Ordering};

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let cover_hits = Arc::new(AtomicUsize::new(0));
    let cover_hits_srv = Arc::clone(&cover_hits);
    let ogg = b"OggS\x00\x02preview-clip".to_vec();
    let osu_body = b"osu file format v14\n[General]\nMode: 1\n".to_vec();
    let ogg_reply = ogg.clone();
    let osu_reply = osu_body.clone();
    std::thread::spawn(move || {
        for _ in 0..3 {
            let Ok((stream, _)) = listener.accept() else {
                break;
            };
            let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
            let mut out = stream;
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() {
                continue;
            }
            loop {
                let mut h = String::new();
                if reader.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() {
                    break;
                }
            }
            let path = line.split_whitespace().nth(1).unwrap_or("");
            match path {
                "/osu" => {
                    let _ = write!(
                        out,
                        "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        osu_reply.len()
                    );
                    let _ = out.write_all(&osu_reply);
                }
                "/clip-fail" => {
                    let _ = out.write_all(
                        b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                }
                "/clip-ok" => {
                    let _ = write!(
                        out,
                        "HTTP/1.1 200 OK\r\nContent-Type: audio/ogg\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        ogg_reply.len()
                    );
                    let _ = out.write_all(&ogg_reply);
                }
                "/cover" => {
                    cover_hits_srv.fetch_add(1, Ordering::Relaxed);
                    let _ = out.write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                }
                _ => {}
            }
        }
    });

    let dir = std::env::temp_dir().join(format!("taiko-rs-preview-reuse-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cached_cover = dir.join("o1.img");
    let jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F'];
    std::fs::write(&cached_cover, &jpeg).unwrap();

    let preview_dir = dir.join("preview");
    let router = Mutex::new(MirrorRouter::new(default_mirror_order(), None));
    let osu_sources = vec![("osu.direct", format!("{base}/osu"))];
    let clip_sources = vec![
        ("catboy.best", format!("{base}/clip-fail"), false),
        ("mirror.hinamizawa.ai", format!("{base}/clip-ok"), true),
    ];
    let cover_sources = vec![("osu.direct", format!("{base}/cover"))];

    let osu_path = fetch_preview_into(
        &preview_dir,
        Some(&cached_cover),
        75,
        &osu_sources,
        &clip_sources,
        &cover_sources,
        &router,
    )
    .unwrap();

    assert_eq!(std::fs::read(&osu_path).unwrap(), osu_body);
    assert_eq!(
        std::fs::read(preview_dir.join(format!("{CLIP_PREFIX}.ogg"))).unwrap(),
        ogg
    );
    assert_eq!(std::fs::read(preview_dir.join("cover.jpg")).unwrap(), jpeg);
    assert_eq!(
        cover_hits.load(Ordering::Relaxed),
        0,
        "cached list cover must be reused without an HTTP request"
    );
    // catboy.best returned 403 -> put in blocked cooldown and skipped next time.
    let next_clips = preview_clip_sources_with(&router, 1, 75);
    assert_eq!(next_clips[0].0, "mirror.hinamizawa.ai");
    assert!(
        !next_clips.iter().any(|(n, _, _)| *n == "catboy.best"),
        "blocked mirror must be skipped while healthy mirrors exist"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn start_of_track_preview_fallback_uses_full_preview_prefix() {
    use std::io::{BufRead, Write};

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let mp3 = b"ID3\x04\x00start-of-track".to_vec();
    let osu_body = b"osu file format v14\n[General]\nMode: 1\n".to_vec();
    let mp3_reply = mp3.clone();
    let osu_reply = osu_body.clone();
    std::thread::spawn(move || {
        for _ in 0..2 {
            let Ok((stream, _)) = listener.accept() else {
                break;
            };
            let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
            let mut out = stream;
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() {
                continue;
            }
            loop {
                let mut h = String::new();
                if reader.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() {
                    break;
                }
            }
            let path = line.split_whitespace().nth(1).unwrap_or("");
            if path == "/osu" {
                let _ = write!(
                    out,
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    osu_reply.len()
                );
                let _ = out.write_all(&osu_reply);
            } else {
                let _ = write!(
                    out,
                    "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    mp3_reply.len()
                );
                let _ = out.write_all(&mp3_reply);
            }
        }
    });

    let dir = std::env::temp_dir().join(format!(
        "taiko-rs-preview-full-prefix-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let router = Mutex::new(MirrorRouter::new(default_mirror_order(), None));
    let osu_sources = vec![("osu.direct", format!("{base}/osu"))];
    let clip_sources = vec![("catboy.best", format!("{base}/mp3"), false)];
    let cover_sources: Vec<(&str, String)> = Vec::new();

    fetch_preview_into(
        &dir,
        None,
        75,
        &osu_sources,
        &clip_sources,
        &cover_sources,
        &router,
    )
    .unwrap();

    let saved = clip_in(&dir).expect("clip_in must find start-of-track preview");
    assert_eq!(saved, format!("{FULL_PREVIEW_PREFIX}.mp3"));
    assert!(!saved.starts_with(CLIP_PREFIX));
    assert_eq!(std::fs::read(dir.join(&saved)).unwrap(), mp3);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn reserve_mirror_is_never_promoted_and_healthy_primaries_are_not_jumped() {
    let dir = std::env::temp_dir().join(format!(
        "taiko-rs-mirror-router-reserve-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("mirror-order");
    let defaults = vec![
        "osu.direct".to_string(),
        "mirror.nekoha.moe".to_string(),
        "mirror.hinamizawa.ai".to_string(),
        "catboy.best".to_string(),
        "beatconnect.io".to_string(),
    ];
    let names = [
        "osu.direct",
        "mirror.nekoha.moe",
        "mirror.hinamizawa.ai",
        "catboy.best",
        "beatconnect.io",
    ];
    let t0 = Instant::now();
    let mut r =
        MirrorRouter::new(defaults.clone(), Some(path.clone())).with_reserve(["beatconnect.io"]);

    // hinamizawa returns 503 (Transient), catboy is geo-blocked (403), and reserve
    // beatconnect.io succeeds: beatconnect.io must NOT be promoted above any primary mirror.
    r.record_failure("mirror.hinamizawa.ai", FailureKind::Transient, t0);
    r.record_failure("catboy.best", FailureKind::Blocked, t0);
    r.record_success("beatconnect.io", t0);
    assert_eq!(
        r.order(),
        &[
            "osu.direct",
            "mirror.nekoha.moe",
            "mirror.hinamizawa.ai",
            "catboy.best",
            "beatconnect.io",
        ]
    );
    // While catboy is blocked and hinamizawa is cooling, healthy primaries come first,
    // then healthy reserve, then cooling primary; blocked catboy is skipped.
    assert_eq!(
        r.ordered(&names, t0 + Duration::from_secs(10)),
        vec![0, 1, 4, 2]
    );

    // When catboy recovers and succeeds while only hinamizawa (index 2) is unhealthy,
    // catboy moves ahead of hinamizawa (index 2) without jumping healthy osu.direct / nekoha.
    r.record_success("catboy.best", t0 + Duration::from_secs(20));
    assert_eq!(
        r.order(),
        &[
            "osu.direct",
            "mirror.nekoha.moe",
            "catboy.best",
            "mirror.hinamizawa.ai",
            "beatconnect.io",
        ]
    );

    // A stale mirror-order file written by an older build with beatconnect.io first is
    // normalized so the reserve mirror stays at the back.
    std::fs::write(
        &path,
        format!(
            "saved {}\nbeatconnect.io\nmirror.nekoha.moe\nosu.direct\ncatboy.best\nmirror.hinamizawa.ai\n",
            unix_now()
        ),
    )
    .unwrap();
    let healed = MirrorRouter::new(defaults, Some(path)).with_reserve(["beatconnect.io"]);
    assert_eq!(
        healed.order(),
        &[
            "mirror.nekoha.moe",
            "osu.direct",
            "catboy.best",
            "mirror.hinamizawa.ai",
            "beatconnect.io",
        ]
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rate_limited_429_mirror_cools_down_and_is_not_retried_across_rounds() {
    use std::io::{BufRead, Write};
    use std::sync::atomic::AtomicUsize;

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let limited_hits = Arc::new(AtomicUsize::new(0));
    let hits = limited_hits.clone();
    std::thread::spawn(move || {
        for _ in 0..4 {
            let Ok((stream, _)) = listener.accept() else {
                break;
            };
            let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
            let mut out = stream;
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() {
                continue;
            }
            loop {
                let mut h = String::new();
                if reader.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() {
                    break;
                }
            }
            let path = line.split_whitespace().nth(1).unwrap_or("");
            if path == "/limited" {
                hits.fetch_add(1, Ordering::Relaxed);
                let _ = out.write_all(
                    b"HTTP/1.1 429 Too Many Requests\r\nRetry-After: 3600\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
            } else {
                let _ = out.write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
            }
        }
    });

    let dir = std::env::temp_dir().join(format!("taiko-rs-download-429-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let done = AtomicU64::new(0);
    let total = AtomicU64::new(0);
    let cancel = AtomicBool::new(false);
    let sources = [
        ("beatconnect.io", format!("{base}/limited")),
        ("osu.direct", format!("{base}/missing")),
    ];
    let started = Instant::now();
    let err = fetch(&sources, "1 A - T", &dir, &done, &total, &cancel, None).unwrap_err();
    assert!(err.contains("beatconnect.io"), "unexpected error: {err}");
    assert_eq!(
        limited_hits.load(Ordering::Relaxed),
        1,
        "429 must not be retried across fetch rounds"
    );
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "429 + 404 must finish immediately without waiting between rounds"
    );

    // Router puts a 429 mirror on the longer RateLimited cooldown without demoting its rank.
    let mut r = MirrorRouter::new(vec!["osu.direct".into(), "mirror.nekoha.moe".into()], None);
    let t0 = Instant::now();
    r.record_failure("osu.direct", FailureKind::RateLimited, t0);
    let names = ["osu.direct", "mirror.nekoha.moe"];
    assert_eq!(
        r.ordered(&names, t0 + Duration::from_secs(10 * 60)),
        vec![1, 0]
    );
    assert_eq!(
        r.ordered(&names, t0 + Duration::from_secs(16 * 60)),
        vec![0, 1]
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn slow_mirror_is_aborted_and_fetch_falls_back_to_fast_mirror() {
    use std::io::{BufRead, Write};

    let (zip_dir, zip_path) = a_zip(
        "slow-fallback",
        &[(
            "map [Oni].osu",
            b"osu file format v14\n[Metadata]\nTitle:T\n",
        )],
    );
    let good_zip = std::fs::read(&zip_path).unwrap();
    let _ = std::fs::remove_dir_all(&zip_dir);

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let good_reply = good_zip.clone();
    std::thread::spawn(move || {
        for _ in 0..3 {
            let Ok((stream, _)) = listener.accept() else {
                break;
            };
            let good = good_reply.clone();
            std::thread::spawn(move || {
                let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
                let mut out = stream;
                let mut line = String::new();
                if reader.read_line(&mut line).is_err() {
                    return;
                }
                loop {
                    let mut h = String::new();
                    if reader.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() {
                        break;
                    }
                }
                let path = line.split_whitespace().nth(1).unwrap_or("");
                if path == "/slow" {
                    // Advertise a 512 KiB archive and trickle 1 KiB every 30 ms (~33 KB/s).
                    let header = "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: 524288\r\nConnection: close\r\n\r\n";
                    if out.write_all(header.as_bytes()).is_err() {
                        return;
                    }
                    let chunk = [b'x'; 1024];
                    for _ in 0..512 {
                        if out.write_all(&chunk).is_err() || out.flush().is_err() {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(30));
                    }
                } else {
                    let _ = write!(
                        out,
                        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        good.len()
                    );
                    let _ = out.write_all(&good);
                }
            });
        }
    });

    let dir = std::env::temp_dir().join(format!("taiko-rs-download-slow-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let done = AtomicU64::new(0);
    let total = AtomicU64::new(0);
    let cancel = AtomicBool::new(false);
    let sources = [
        ("beatconnect.io", format!("{base}/slow")),
        ("osu.direct", format!("{base}/fast")),
    ];
    let policy = SpeedPolicy {
        grace: Duration::from_millis(120),
        min_bytes_per_sec: 128 * 1024,
        read_timeout: Duration::from_secs(2),
    };
    let started = Instant::now();
    let dest = fetch_with_policy(
        &sources,
        "1 A - T",
        &dir,
        &done,
        &total,
        &cancel,
        None,
        Some(policy),
    )
    .expect("should abort slow mirror and succeed via fast mirror");
    assert!(dest.join("map [Oni].osu").is_file());
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "slow mirror should have been aborted promptly"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn genre_and_language_filters_parse_and_filter_sets() {
    // Real response shape from mirrors: both genre_id and language_id are present.
    let json = serde_json::json!([
        {
            "id": 2577963, "title": "Track A", "artist": "Artist A", "creator": "Mapper",
            "status": "ranked", "genre_id": 10, "language_id": 12,
            "beatmaps": [{"id": 1, "version": "Oni", "mode_int": 1, "difficulty_rating": 5.0}]
        },
        {
            "id": 2355532, "title": "Track B", "artist": "Artist B", "creator": "Mapper",
            "status": "ranked", "genre_id": 11, "language_id": 2,
            "beatmaps": [{"id": 2, "version": "Oni", "mode_int": 1, "difficulty_rating": 5.5}]
        }
    ])
    .to_string();
    let (sets, count) = parse_sets(&json).unwrap();
    assert_eq!(count, 2);
    assert_eq!(sets[0].genre_id, Some(10));
    assert_eq!(sets[0].language_id, Some(12));
    assert_eq!(sets[1].genre_id, Some(11));
    assert_eq!(sets[1].language_id, Some(2));

    let electronic = SearchFilter {
        genre: OsuGenre::Electronic,
        language: OsuLanguage::Any,
    };
    assert!(electronic.matches(&sets[0]));
    assert!(!electronic.matches(&sets[1]));

    let english_metal = SearchFilter {
        genre: OsuGenre::Metal,
        language: OsuLanguage::English,
    };
    assert!(!english_metal.matches(&sets[0]));
    assert!(english_metal.matches(&sets[1]));
}
