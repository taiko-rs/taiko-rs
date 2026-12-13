use std::collections::HashMap;
use std::path::Path;

const FLOAT_STARS_VERSION: i32 = 20250107;
const NO_ENTRY_SIZE_VERSION: i32 = 20191106;
const FLOAT_DIFF_VERSION: i32 = 20140609;

pub struct DbMap {
    pub folder: String,
    pub file: String,
    /// Unix seconds, 0 if never played.
    pub last_played: u64,
    /// osu!stable's ranked status: 4 ranked, 5 approved, 6 qualified, 7 loved, 2 pending (or
    /// graveyard / WIP: stable doesn't tell them apart), 1 not submitted, 0 unknown.
    pub status: u8,
    /// The difficulty's name, and its beatmap and set IDs (None when 0: not submitted).
    pub version: String,
    pub beatmap_id: Option<u32>,
    pub set_id: Option<u32>,
}

#[derive(Default)]
pub struct OsuDb {
    pub by_md5: HashMap<String, DbMap>,
    /// (name, map MD5s).
    pub collections: Vec<(String, Vec<String>)>,
    /// Which `collection.db` that was and how it looked (path, size, modified): a different one
    /// means osu!'s collections changed. None without one.
    pub collections_stamp: Option<String>,
}

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.b.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(s)
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn i16(&mut self) -> Option<i16> {
        Some(i16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }
    fn i32(&mut self) -> Option<i32> {
        Some(i32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn i64(&mut self) -> Option<i64> {
        Some(i64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
    fn skip(&mut self, n: usize) -> Option<()> {
        self.take(n).map(|_| ())
    }
    fn string(&mut self) -> Option<String> {
        match self.u8()? {
            0x00 => Some(String::new()),
            0x0b => {
                let len = self.string_len()?;
                Some(String::from_utf8_lossy(self.take(len)?).into_owned())
            }
            _ => None,
        }
    }

    fn string_len(&mut self) -> Option<usize> {
        let mut len = 0u32;
        let mut shift = 0;
        loop {
            let byte = self.u8()?;
            let place = 1u32.checked_shl(shift)?;
            len |= u32::from(byte & 0x7f).checked_mul(place)?;
            if byte & 0x80 == 0 {
                return usize::try_from(len).ok();
            }
            shift += 7;
        }
    }
}

fn ticks_to_unix(ticks: i64) -> u64 {
    const EPOCH_TICKS: i64 = 621_355_968_000_000_000;
    if ticks <= EPOCH_TICKS {
        0
    } else {
        ((ticks - EPOCH_TICKS) / 10_000_000) as u64
    }
}

fn parse_osu_db(b: &[u8]) -> Option<HashMap<String, DbMap>> {
    let mut r = Reader { b, at: 0 };
    let version = r.i32()?;
    r.i32()?;
    r.u8()?;
    r.i64()?;
    r.string()?;
    let count = r.i32()?.max(0) as usize;
    let mut out = HashMap::new();
    for _ in 0..count {
        if version < NO_ENTRY_SIZE_VERSION {
            r.i32()?;
        }
        for _ in 0..5 {
            r.string()?;
        }
        let diff = r.string()?;
        r.string()?;
        let md5 = r.string()?;
        let file = r.string()?;
        let status = r.u8()?;
        r.skip(6)?;
        r.i64()?;
        if version < FLOAT_DIFF_VERSION {
            r.skip(4)?;
        } else {
            r.skip(16)?;
        }
        r.skip(8)?;
        if version >= FLOAT_DIFF_VERSION {
            let pair = if version >= FLOAT_STARS_VERSION {
                1 + 4 + 1 + 4
            } else {
                1 + 4 + 1 + 8
            };
            for _ in 0..4 {
                let n = r.i32()?.max(0) as usize;
                r.skip(n.checked_mul(pair)?)?;
            }
        }
        r.skip(12)?;
        let points = r.i32()?.max(0) as usize;
        r.skip(points.checked_mul(17)?)?;
        let id = |v: i32| u32::try_from(v).ok().filter(|&v| v > 0);
        let beatmap_id = id(r.i32()?);
        let set_id = id(r.i32()?);
        r.i32()?;
        r.skip(4)?;
        r.skip(2)?;
        r.skip(4)?;
        r.u8()?;
        r.string()?;
        r.string()?;
        r.i16()?;
        r.string()?;
        r.u8()?;
        let last_played = r.i64()?;
        r.u8()?;
        let folder = r.string()?;
        r.i64()?;
        r.skip(5)?;
        if version < FLOAT_DIFF_VERSION {
            r.skip(2)?;
        }
        r.i32()?;
        r.u8()?;
        if !md5.is_empty() {
            out.insert(
                md5,
                DbMap {
                    folder,
                    file,
                    last_played: ticks_to_unix(last_played),
                    status,
                    version: diff,
                    beatmap_id,
                    set_id,
                },
            );
        }
    }
    Some(out)
}

pub(crate) fn collections_version(b: &[u8]) -> Option<i32> {
    Reader { b, at: 0 }.i32()
}

pub(crate) fn write_collections(version: i32, collections: &[(String, Vec<String>)]) -> Vec<u8> {
    fn string(out: &mut Vec<u8>, s: &str) {
        if s.is_empty() {
            out.push(0x00);
            return;
        }
        out.push(0x0b);
        let mut len = s.len();
        loop {
            let byte = (len & 0x7f) as u8;
            len >>= 7;
            if len == 0 {
                out.push(byte);
                break;
            }
            out.push(byte | 0x80);
        }
        out.extend_from_slice(s.as_bytes());
    }
    let mut out = Vec::new();
    out.extend_from_slice(&version.to_le_bytes());
    out.extend_from_slice(&(collections.len() as i32).to_le_bytes());
    for (name, maps) in collections {
        string(&mut out, name);
        out.extend_from_slice(&(maps.len() as i32).to_le_bytes());
        for m in maps {
            string(&mut out, m);
        }
    }
    out
}

pub(crate) fn parse_collections(b: &[u8]) -> Option<Vec<(String, Vec<String>)>> {
    let mut r = Reader { b, at: 0 };
    r.i32()?;
    let count = r.i32()?.max(0) as usize;
    let mut out = Vec::new();
    for _ in 0..count {
        let name = r.string()?;
        let n = r.i32()?.max(0) as usize;
        let mut maps = Vec::with_capacity(n.min(100_000));
        for _ in 0..n {
            maps.push(r.string()?);
        }
        out.push((name, maps));
    }
    Some(out)
}

pub fn load(songs: &Path) -> Option<OsuDb> {
    let dir = songs.parent()?;
    let db = std::fs::read(dir.join("osu!.db")).ok()?;
    let by_md5 = parse_osu_db(&db).unwrap_or_else(|| {
        eprintln!("osu!.db: unrecognised format, collections and play history unavailable");
        HashMap::new()
    });
    let path = dir.join("collection.db");
    let (collections, collections_stamp) = std::fs::read(&path)
        .ok()
        .and_then(|b| parse_collections(&b))
        .map(|c| {
            let (size, modified) = crate::library::file_stats(&path);
            (c, Some(format!("{} {size} {modified}", path.display())))
        })
        .unwrap_or_default();
    Some(OsuDb {
        by_md5,
        collections,
        collections_stamp,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_truncated_database_does_not_allocate_its_declared_entry_count() {
        let mut osu = (FLOAT_STARS_VERSION).to_le_bytes().to_vec();
        osu.extend_from_slice(&[0; 14]);
        osu.extend_from_slice(&i32::MAX.to_le_bytes());
        assert!(parse_osu_db(&osu).is_none());
        let mut collection = (FLOAT_STARS_VERSION).to_le_bytes().to_vec();
        collection.extend_from_slice(&i32::MAX.to_le_bytes());
        assert!(parse_collections(&collection).is_none());
    }

    #[test]
    fn string_lengths_that_overflow_32_bits_are_rejected() {
        let mut reader = Reader {
            b: &[0x80, 0x80, 0x80, 0x80, 0x10],
            at: 0,
        };
        assert_eq!(reader.string_len(), None);
        let mut reader = Reader {
            b: &[0xff, 0xff, 0xff, 0xff, 0x0f],
            at: 0,
        };
        assert_eq!(reader.string_len(), Some(u32::MAX as usize));
    }

    use super::*;

    fn s(out: &mut Vec<u8>, v: &str) {
        out.push(0x0b);
        out.push(v.len() as u8);
        out.extend_from_slice(v.as_bytes());
    }

    #[test]
    fn reads_a_minimal_osu_db_and_collections() {
        let mut b = Vec::new();
        b.extend_from_slice(&20250108i32.to_le_bytes());
        b.extend_from_slice(&1i32.to_le_bytes());
        b.push(1);
        b.extend_from_slice(&0i64.to_le_bytes());
        s(&mut b, "me");
        b.extend_from_slice(&1i32.to_le_bytes());
        for v in [
            "A",
            "A",
            "T",
            "T",
            "C",
            "Oni",
            "audio.mp3",
            "abc123",
            "A - T (C) [Oni].osu",
        ] {
            s(&mut b, v);
        }
        b.push(4);
        b.extend_from_slice(&[0; 6]);
        b.extend_from_slice(&0i64.to_le_bytes());
        b.extend_from_slice(&[0; 16]);
        b.extend_from_slice(&1.4f64.to_le_bytes());
        for _ in 0..4 {
            b.extend_from_slice(&1i32.to_le_bytes());
            b.push(0x08);
            b.extend_from_slice(&0i32.to_le_bytes());
            b.push(0x0c);
            b.extend_from_slice(&4.5f32.to_le_bytes());
        }
        b.extend_from_slice(&[0; 12]);
        b.extend_from_slice(&1i32.to_le_bytes());
        b.extend_from_slice(&[0; 17]);
        b.extend_from_slice(&75i32.to_le_bytes());
        b.extend_from_slice(&123i32.to_le_bytes());
        b.extend_from_slice(&[0; 4 + 4 + 2 + 4]);
        b.push(1);
        b.push(0);
        b.push(0);
        b.extend_from_slice(&0i16.to_le_bytes());
        b.push(0);
        b.push(0);
        b.extend_from_slice(
            &(621_355_968_000_000_000i64 + 1_609_459_200 * 10_000_000).to_le_bytes(),
        );
        b.push(0);
        s(&mut b, "123 A - T");
        b.extend_from_slice(&0i64.to_le_bytes());
        b.extend_from_slice(&[0; 5]);
        b.extend_from_slice(&0i32.to_le_bytes());
        b.push(0);
        let maps = parse_osu_db(&b).expect("parses");
        let m = &maps["abc123"];
        assert_eq!(
            (m.folder.as_str(), m.file.as_str(), m.last_played),
            ("123 A - T", "A - T (C) [Oni].osu", 1_609_459_200)
        );
        assert_eq!(
            (m.version.as_str(), m.beatmap_id, m.set_id),
            ("Oni", Some(75), Some(123))
        );

        let mut c = Vec::new();
        c.extend_from_slice(&20250108i32.to_le_bytes());
        c.extend_from_slice(&1i32.to_le_bytes());
        s(&mut c, "practice");
        c.extend_from_slice(&2i32.to_le_bytes());
        s(&mut c, "abc123");
        s(&mut c, "def456");
        assert_eq!(
            write_collections(20250108, &parse_collections(&c).unwrap()),
            c
        );
        let long = vec![("x".repeat(300), vec![String::new(), "abc".into()])];
        assert_eq!(
            parse_collections(&write_collections(1, &long)).unwrap(),
            long
        );
        assert_eq!(
            parse_collections(&c).unwrap(),
            vec![(
                "practice".to_string(),
                vec!["abc123".to_string(), "def456".to_string()]
            )]
        );
    }
}
