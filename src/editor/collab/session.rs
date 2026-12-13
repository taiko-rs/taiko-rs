use std::collections::{BTreeMap, VecDeque};
use std::path::Path;
use std::time::Instant;

use taiko_proto::mapping::{
    CREDITS_KEY, MapDown, MapUp, Mode, Participant, Role, SessionState, SnapshotPieces,
    snapshot_lines,
};

use super::super::chart::Chart;
use super::super::state::Editor;
use super::{OutOfStep, Sync};

/// Minimum interval in ms between outgoing presence updates.
pub const PRESENCE_MS: f64 = 100.0;
/// Inactivity threshold in ms before a peer is shown as away.
pub const AWAY_MS: f64 = 60_000.0;
const CHAT_KEPT: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    People,
    Work,
    Chat,
    Notes,
}

pub fn stamp(ms: f64) -> String {
    let ms = ms.max(0.0).round() as u64;
    format!("{:02}:{:02}:{:03}", ms / 60_000, ms / 1000 % 60, ms % 1000)
}

/// Parses the first `mm:ss:mmm` timestamp in `text`, returning ms.
pub fn first_stamp(text: &str) -> Option<f64> {
    let b = text.as_bytes();
    let digits = |from: usize, n: usize| {
        (from + n <= b.len() && b[from..from + n].iter().all(u8::is_ascii_digit))
            .then(|| text[from..from + n].parse::<u64>().ok())
            .flatten()
    };
    for start in 0..b.len() {
        if !b[start].is_ascii_digit() || (start > 0 && b[start - 1].is_ascii_digit()) {
            continue;
        }
        let mut end = start;
        while end < b.len() && b[end].is_ascii_digit() {
            end += 1;
        }
        let (Some(min), true) = (digits(start, end - start), b.get(end) == Some(&b':')) else {
            continue;
        };
        let (Some(sec), true) = (digits(end + 1, 2), b.get(end + 3) == Some(&b':')) else {
            continue;
        };
        let Some(milli) = digits(end + 4, 3) else {
            continue;
        };
        if sec < 60 && !b.get(end + 7).is_some_and(u8::is_ascii_digit) {
            return Some((min * 60_000 + sec * 1000 + milli) as f64);
        }
    }
    None
}

#[derive(Clone, Debug, PartialEq)]
pub struct Remote {
    pub diff: u32,
    /// Playhead position in map ms.
    pub time: f64,
    /// Timeline cursor position in map ms, if over the timeline.
    pub cursor: Option<f64>,
    pub selection: Vec<u64>,
    /// Session clock timestamp in ms of the last update.
    pub seen: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Rights {
    All,
    Diff,
    Free,
    /// Assigned and unassigned `[from..to]` ranges in map ms.
    Parts(Vec<(f64, f64)>),
    NoPart,
    /// Another participant owns the open difficulty; carries our assigned difficulty name if any.
    NotOurs(Option<String>),
    Locked,
    ReadOnly,
}

impl Rights {
    pub fn edits(&self) -> bool {
        matches!(
            self,
            Rights::All | Rights::Free | Rights::Diff | Rights::Parts(_)
        )
    }
}

#[derive(Debug, PartialEq)]
pub enum Notice {
    Resume,
    Refused(String),
    Closed(String),
    Send(Vec<MapUp>),
}

pub struct Session {
    pub sync: Sync,
    pub state: SessionState,
    pub me: u32,
    pub remotes: BTreeMap<u32, Remote>,
    /// `(author_id, message)` ordered oldest first.
    pub chat: VecDeque<(u32, String)>,
    pub follow: Option<u32>,
    pub by_author: bool,
    pub tab: Tab,
    /// Total chat lines received (including evicted ones), for unread tracking.
    pub heard: u64,
    sent: Option<(f64, Remote)>,
    pieces: SnapshotPieces,
    done: u64,
    started: Instant,
}

impl Session {
    pub fn new(sync: Sync, state: SessionState, me: u32) -> Session {
        Session {
            sync,
            state,
            me,
            remotes: BTreeMap::new(),
            chat: VecDeque::new(),
            follow: None,
            by_author: false,
            tab: Tab::People,
            heard: 0,
            sent: None,
            pieces: SnapshotPieces::default(),
            done: 0,
            started: Instant::now(),
        }
    }

    /// Elapsed session clock in ms.
    pub fn now(&self) -> f64 {
        self.started.elapsed().as_secs_f64() * 1000.0
    }

    pub fn may_delete(&self, comment: u64) -> bool {
        self.state
            .comments
            .iter()
            .any(|k| k.id == comment && (k.author == self.me || self.state.host == self.me))
    }

    pub fn participant(&self, who: u32) -> Option<&Participant> {
        self.state.participants.iter().find(|p| p.id == who)
    }

    pub fn left_participants(&self) -> impl Iterator<Item = &Participant> {
        self.state
            .participants
            .iter()
            .filter(|p| !p.online && p.id != self.me)
    }

    pub fn may_invite(&self, name: &str) -> bool {
        self.state.host == self.me
            || self
                .left_participants()
                .any(|p| crate::social::key(&p.name) == crate::social::key(name))
    }

    /// Returns `0xRRGGBB` participant colour, or `0x9A9AA8` if unknown.
    pub fn colour(&self, who: u32) -> u32 {
        self.participant(who).map_or(0x9A9AA8, |p| p.colour)
    }

    pub fn diff_name(&self, diff: u32) -> &str {
        self.state
            .documents
            .iter()
            .find(|d| d.diff == diff)
            .map_or("?", |d| d.name.as_str())
    }

    pub fn rights_of(&self, who: u32) -> Rights {
        if who == self.state.host {
            return Rights::All;
        }
        if self.participant(who).is_none_or(|p| p.role != Role::Mapper) {
            return Rights::ReadOnly;
        }
        let open = self.sync.open();
        let Some(doc) = self.state.documents.iter().find(|d| d.diff == open) else {
            return Rights::NotOurs(None);
        };
        if doc.locked || doc.accepted {
            return Rights::Locked;
        }
        if !doc.parts.is_empty() {
            if doc.parts.iter().all(|p| p.assignee.is_none()) {
                return Rights::Free;
            }
            let mine: Vec<(f64, f64)> = doc
                .parts
                .iter()
                .filter(|p| p.assignee.is_none_or(|a| a == who))
                .map(|p| (p.from, p.to))
                .collect();
            return if mine.is_empty() {
                Rights::NoPart
            } else {
                Rights::Parts(mine)
            };
        }
        if doc.owner == Some(who) {
            return Rights::Diff;
        }
        match self.state.mode {
            Mode::Collab => Rights::NoPart,
            _ => Rights::NotOurs(
                self.state
                    .documents
                    .iter()
                    .find(|d| d.owner == Some(who))
                    .map(|d| d.name.clone()),
            ),
        }
    }

    pub fn rights(&self) -> Rights {
        self.rights_of(self.me)
    }

    pub fn free(&self) -> bool {
        let open = self.sync.open();
        self.state
            .documents
            .iter()
            .any(|d| d.diff == open && d.parts.iter().any(|p| p.assignee.is_none()))
    }

    pub fn away(&self, who: u32, now: f64) -> bool {
        self.remotes
            .get(&who)
            .is_some_and(|r| now - r.seen >= AWAY_MS)
    }

    pub fn handle(&mut self, ed: &mut Editor, down: MapDown, now: f64) -> Option<Notice> {
        match down {
            MapDown::State(state) => {
                self.remotes
                    .retain(|who, _| state.participants.iter().any(|p| p.id == *who && p.online));
                if self.follow.is_some_and(|f| !self.remotes.contains_key(&f)) {
                    self.follow = None;
                }
                self.state = state;
            }
            MapDown::Op(s) => {
                if self.sync.receive(ed, &s) == Err(OutOfStep) {
                    return Some(Notice::Resume);
                }
            }
            MapDown::Refused { client_seq, why } => {
                self.sync.refused(ed, client_seq);
                return Some(Notice::Refused(why));
            }
            MapDown::Presence {
                who,
                diff,
                time,
                cursor,
                selection,
            } if who != self.me => {
                let r = Remote {
                    diff,
                    time,
                    cursor,
                    selection,
                    seen: now,
                };
                self.remotes.insert(who, r);
            }
            MapDown::Chat { who, text, .. } => {
                self.heard += 1;
                self.chat.push_back((who, text));
                while self.chat.len() > CHAT_KEPT {
                    self.chat.pop_front();
                }
            }
            MapDown::Comment(c) => match self.state.comments.iter_mut().find(|k| k.id == c.id) {
                Some(k) => *k = c,
                None => self.state.comments.push(c),
            },
            MapDown::Resolved {
                comment, resolved, ..
            } => {
                if let Some(k) = self.state.comments.iter_mut().find(|k| k.id == comment) {
                    k.resolved = resolved;
                }
            }
            MapDown::CommentDeleted { comment } => {
                self.state.comments.retain(|k| k.id != comment);
            }
            MapDown::Closed(why) => return Some(Notice::Closed(why)),
            MapDown::Snapshot {
                seq,
                part,
                parts,
                data,
            } => {
                let (seq, data) = self.pieces.add(seq, part, parts, data)?;
                if self.sync.resync(ed, &data, seq, &[], self.done).is_err() {
                    return Some(Notice::Resume);
                }
            }
            MapDown::SnapshotWanted { seq } if seq == self.sync.last_seq() => {
                let data = self.sync.snapshot().ok()?;
                return Some(Notice::Send(snapshot_lines(seq, &data)));
            }
            MapDown::AssetPart { .. }
            | MapDown::Presence { .. }
            | MapDown::SnapshotWanted { .. }
            | MapDown::Pong => {}
        }
        None
    }

    pub fn credits_line(&self, diff: u32, chart: &Chart) -> String {
        self.sync
            .credits(diff, chart, self.state.host)
            .into_iter()
            .filter_map(|(who, _)| self.participant(who).map(|p| p.name.clone()))
            .collect::<Vec<_>>()
            .join(", ")
    }

    pub fn credit(&self, diff: u32, chart: &mut Chart) {
        let line = self.credits_line(diff, chart);
        if line.is_empty() {
            return;
        }
        if chart.gimmick.is_some() {
            chart.set_key("Metadata", CREDITS_KEY, &line);
        } else if chart.get_key("Metadata", CREDITS_KEY).is_some() {
            chart.remove_key("Metadata", CREDITS_KEY);
        }
        let host = self.participant(self.state.host).map(|p| p.name.as_str());
        let old = chart.get_key("Metadata", "Tags").unwrap_or_default();
        let mut tags: Vec<String> = old.split_whitespace().map(str::to_string).collect();
        for name in line.split(", ") {
            if Some(name) == host {
                continue;
            }
            let tag = name.split_whitespace().collect::<Vec<_>>().join("_");
            if !tags.iter().any(|t| t.eq_ignore_ascii_case(&tag)) {
                tags.push(tag);
            }
        }
        let new = tags.join(" ");
        if new != old.trim() {
            chart.set_key("Metadata", "Tags", &new);
        }
    }

    /// Applies credits and saves all other session difficulties to disk, returning the number of other files written.
    pub fn save_with_credits(&self, ed: &mut Editor) -> Result<usize, String> {
        self.credit(self.sync.open(), &mut ed.chart);
        let dir = ed.path.parent().map(Path::to_path_buf).unwrap_or_default();
        let files = super::connect::chart_files(&dir);
        self.backup_chart(&dir, &ed.path)?;
        let mut written = 0;
        for (diff, name, mut chart) in self.sync.others() {
            self.credit(diff, &mut chart);
            let path = self.diff_path(&dir, &files, name, &chart);
            if path == ed.path {
                continue;
            }
            self.backup_chart(&dir, &path)?;
            chart.save(&path, true)?;
            written += 1;
        }
        Ok(written)
    }

    fn backup_chart(&self, dir: &Path, path: &Path) -> Result<(), String> {
        let Some(name) = path.file_name() else {
            return Ok(());
        };
        let backup_dir = dir
            .join(".collab-backup")
            .join(self.state.session.to_string());
        let backup = backup_dir.join(name);
        if backup.is_file() {
            return Ok(());
        }
        let previous = match std::fs::read(path) {
            Ok(previous) => previous,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        std::fs::create_dir_all(&backup_dir)
            .map_err(|e| format!("{}: {e}", backup_dir.display()))?;
        super::super::chart::write_atomic(&backup, &previous)
    }

    pub fn diff_path(
        &self,
        dir: &Path,
        files: &[(std::path::PathBuf, String)],
        name: &str,
        chart: &Chart,
    ) -> std::path::PathBuf {
        let ext = if chart.gimmick.is_some() {
            "tko"
        } else {
            "osu"
        };
        let named: Vec<&std::path::PathBuf> = files
            .iter()
            .filter(|(_, text)| super::connect::version(text).as_deref() == Some(name))
            .map(|(p, _)| p)
            .collect();
        // Keep .tko separate from its source .osu so the plain osu! chart stays intact.
        let same_kind = named
            .iter()
            .find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext)));
        match (same_kind, named.first()) {
            (Some(p), _) => (*p).clone(),
            (None, Some(p)) => p.with_extension(ext),
            (None, None) => {
                let file = format!("{} [{name}].{ext}", self.state.title);
                dir.join(crate::download::safe_folder_name(&file))
            }
        }
    }

    pub fn work_of(&self, who: u32) -> Vec<u32> {
        self.state
            .documents
            .iter()
            .filter(|d| d.owner == Some(who) || d.parts.iter().any(|p| p.assignee == Some(who)))
            .map(|d| d.diff)
            .collect()
    }

    pub fn resumed(&mut self, ed: &mut Editor, done: u64) {
        self.done = done;
        self.pieces = SnapshotPieces::default();
        self.sync.resumed(ed, done);
    }

    /// Returns a presence update if state changed and at least `PRESENCE_MS` elapsed (`now` in ms).
    pub fn presence(&mut self, ed: &Editor, cursor: Option<f64>, now: f64) -> Option<MapUp> {
        let here = Remote {
            diff: self.sync.open,
            time: ed.time,
            cursor,
            selection: ed.selection.iter().copied().collect(),
            seen: now,
        };
        if let Some((at, last)) = &self.sent {
            let same = last.diff == here.diff
                && last.time == here.time
                && last.cursor == here.cursor
                && last.selection == here.selection;
            if same || now - at < PRESENCE_MS {
                return None;
            }
        }
        let up = MapUp::Presence {
            diff: here.diff,
            time: here.time,
            cursor: here.cursor,
            selection: here.selection.clone(),
        };
        self.sent = Some((now, here));
        Some(up)
    }

    /// Followed peer's playhead in map ms if on the same difficulty, else `None`.
    pub fn followed_time(&self) -> Option<f64> {
        let r = self.remotes.get(&self.follow?)?;
        (r.diff == self.sync.open).then_some(r.time)
    }

    /// Returns `0xRRGGBB` author colour when `by_author` is enabled, else `None`.
    pub fn author_colour(&self, id: u64) -> Option<u32> {
        if !self.by_author {
            return None;
        }
        Some(self.colour(self.sync.author(self.sync.open, id)?))
    }

    pub fn selected_by(&self, id: u64) -> Option<u32> {
        self.remotes
            .iter()
            .find(|(_, r)| r.diff == self.sync.open && r.selection.contains(&id))
            .map(|(who, _)| *who)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::PathBuf;

    use taiko_proto::mapping::{Document, MapOp, Mode, Obj, Role, Sequenced};

    use super::super::super::chart::tests::MAP;
    use super::super::host_snapshot;
    use super::*;

    fn participant(id: u32, name: &str, role: Role, colour: u32) -> Participant {
        Participant {
            id,
            name: name.into(),
            role,
            colour,
            online: true,
        }
    }

    pub(crate) fn state() -> SessionState {
        SessionState {
            session: 1,
            title: "Test".into(),
            mode: Mode::Guest,
            host: 1,
            participants: vec![
                participant(1, "host", Role::Host, 0xF2D45C),
                participant(2, "anna", Role::Mapper, 0x5CC8F2),
                participant(3, "bob", Role::Modder, 0xB36BFF),
            ],
            documents: vec![
                Document {
                    diff: 0,
                    name: "Oni".into(),
                    owner: None,
                    parts: Vec::new(),
                    locked: false,
                    accepted: false,
                },
                Document {
                    diff: 1,
                    name: "Anna's Muzukashii".into(),
                    owner: Some(2),
                    parts: Vec::new(),
                    locked: false,
                    accepted: false,
                },
            ],
            comments: Vec::new(),
            folder: String::new(),
            assets: Vec::new(),
        }
    }

    pub(crate) fn session() -> (Session, Editor) {
        let files = vec![
            ("Oni".to_string(), MAP.to_string()),
            ("Anna's Muzukashii".to_string(), MAP.to_string()),
        ];
        let data = host_snapshot(&files).unwrap();
        let (sync, ed) = Sync::join(&data, 0, 1, 1, 0, PathBuf::from("map.osu")).unwrap();
        (Session::new(sync, state(), 1), ed)
    }

    #[test]
    fn anyone_calls_back_who_left_and_only_the_host_invites_someone_new() {
        let (mut s, _) = session();
        assert!(s.may_invite("vic"), "the host invites anyone");
        s.me = 2;
        s.state.participants[0].online = false;
        assert!(s.may_invite("HOST"));
        assert!(!s.may_invite("bob"), "bob is still in");
        assert!(!s.may_invite("vic"));
        assert!(!s.may_invite("anna"));
        let left: Vec<&str> = s.left_participants().map(|p| p.name.as_str()).collect();
        assert_eq!(left, vec!["host"]);
        s.state.participants[2].online = false;
        assert!(s.may_invite("bob"));
    }

    fn presence(who: u32, diff: u32, time: f64, selection: Vec<u64>) -> MapDown {
        MapDown::Presence {
            who,
            diff,
            time,
            cursor: None,
            selection,
        }
    }

    #[test]
    fn a_difficulty_made_a_tko_is_saved_beside_its_osu_not_over_it() {
        let (s, ed) = session();
        let dir = PathBuf::from("set");
        let osu = dir.join("Test [Oni].osu");
        let files = vec![(osu.clone(), MAP.to_string())];
        let mut chart = ed.chart.clone();
        assert_eq!(s.diff_path(&dir, &files, "Oni", &chart), osu);
        chart.gimmick = Some(Default::default());
        assert_eq!(
            s.diff_path(&dir, &files, "Oni", &chart),
            dir.join("Test [Oni].tko")
        );
        let tko = dir.join("Test [Oni].tko");
        let files = vec![
            (osu.clone(), MAP.to_string()),
            (tko.clone(), MAP.to_string()),
        ];
        assert_eq!(s.diff_path(&dir, &files, "Oni", &chart), tko);
        chart.gimmick = None;
        assert_eq!(s.diff_path(&dir, &files, "Oni", &chart), osu);
    }

    #[test]
    fn map_times_are_written_and_found_like_modders_write_them() {
        assert_eq!(stamp(62_345.4), "01:02:345");
        assert_eq!(stamp(-5.0), "00:00:000");
        assert_eq!(stamp(3_725_007.0), "62:05:007");
        assert_eq!(first_stamp("see 01:02:345 (1,2) - x"), Some(62_345.0));
        assert_eq!(first_stamp("123:00:001"), Some(7_380_001.0));
        assert_eq!(first_stamp("at 1:2:345, 12:61:000, 01:02:3456"), None);
        assert_eq!(first_stamp("10:00 then 00:01:500"), Some(1500.0));
        assert_eq!(first_stamp("nothing"), None);
    }

    #[test]
    fn the_others_places_are_kept_and_ours_ignored() {
        let (mut s, mut ed) = session();
        let id = ed.chart.objects[0].id;
        assert_eq!(
            s.handle(&mut ed, presence(2, 0, 1500.0, vec![id]), 10.0),
            None
        );
        assert_eq!(s.handle(&mut ed, presence(1, 0, 99.0, vec![]), 10.0), None);
        assert_eq!(s.remotes.len(), 1);
        assert_eq!(s.selected_by(id), Some(2));
        assert!(!s.away(2, 10.0 + AWAY_MS - 1.0) && s.away(2, 10.0 + AWAY_MS));
        s.follow = Some(2);
        assert_eq!(s.followed_time(), Some(1500.0));
        s.handle(&mut ed, presence(2, 1, 2500.0, vec![]), 20.0);
        assert_eq!(s.followed_time(), None);
        assert_eq!(s.selected_by(id), None);
        let mut st = state();
        st.participants[1].online = false;
        s.handle(&mut ed, MapDown::State(st), 30.0);
        assert!(s.remotes.is_empty() && s.follow.is_none());
    }

    #[test]
    fn our_place_goes_out_when_it_moves_a_few_times_a_second() {
        let (mut s, mut ed) = session();
        assert!(s.presence(&ed, None, 0.0).is_some());
        assert!(s.presence(&ed, None, 500.0).is_none(), "nothing moved");
        ed.time = 1000.0;
        assert!(s.presence(&ed, None, 550.0).is_some());
        ed.time = 1100.0;
        assert!(s.presence(&ed, None, 600.0).is_none(), "too soon");
        assert_eq!(
            s.presence(&ed, Some(1200.0), 650.0),
            Some(MapUp::Presence {
                diff: 0,
                time: 1100.0,
                cursor: Some(1200.0),
                selection: Vec::new(),
            })
        );
    }

    #[test]
    fn edits_refusals_chat_and_the_end_come_through() {
        let (mut s, mut ed) = session();
        let op = MapOp::InsertObjects(vec![Obj {
            id: (2 << 40) | 1,
            line: "256,192,3000,1,0,0:0:0:0:".into(),
            fake: false,
            group: None,
        }]);
        let seq = |seq: u64| {
            MapDown::Op(Sequenced {
                seq,
                author: 2,
                epoch: 2,
                client_seq: seq,
                diff: Some(0),
                op: op.clone(),
            })
        };
        assert_eq!(s.handle(&mut ed, seq(1), 0.0), None);
        assert!(ed.chart.objects.iter().any(|o| o.time == 3000.0));
        assert_eq!(s.author_colour((2 << 40) | 1), None);
        s.by_author = true;
        assert_eq!(s.author_colour((2 << 40) | 1), Some(0x5CC8F2));
        assert_eq!(
            s.handle(&mut ed, seq(3), 0.0),
            Some(Notice::Resume),
            "a gap in the order"
        );
        ed.place_hit(4000.0, false).unwrap();
        s.sync.collect(&mut ed);
        let sent = s.sync.outgoing(0.0, false);
        let MapUp::Op { client_seq, .. } = sent[0] else {
            panic!("an op");
        };
        let why = "only the host changes the timing".to_string();
        assert_eq!(
            s.handle(
                &mut ed,
                MapDown::Refused {
                    client_seq,
                    why: why.clone()
                },
                0.0
            ),
            Some(Notice::Refused(why))
        );
        assert!(!ed.chart.objects.iter().any(|o| o.time == 4000.0));
        for i in 0..250 {
            s.handle(
                &mut ed,
                MapDown::Chat {
                    who: 2,
                    text: format!("{i}"),
                    at: 0,
                },
                0.0,
            );
        }
        assert_eq!(s.chat.len(), 200);
        assert_eq!(s.chat.back(), Some(&(2, "249".to_string())));
        let note = taiko_proto::mapping::Comment {
            id: 4,
            diff: 0,
            time: 1000.0,
            author: 3,
            text: "00:01:000 (1) - too dense".into(),
            resolved: false,
        };
        s.handle(&mut ed, MapDown::Comment(note.clone()), 0.0);
        s.handle(&mut ed, MapDown::Comment(note), 0.0);
        s.handle(
            &mut ed,
            MapDown::Resolved {
                comment: 4,
                resolved: true,
                by: 1,
            },
            0.0,
        );
        assert_eq!(
            s.state.comments.len(),
            1,
            "the same comment again replaces it"
        );
        assert!(s.state.comments[0].resolved);
        assert_eq!(
            s.handle(&mut ed, MapDown::Closed("bye".into()), 0.0),
            Some(Notice::Closed("bye".into()))
        );
    }

    #[test]
    fn a_resume_drops_what_the_server_took_and_snapshots_come_and_go_at_our_seq() {
        let (mut s, mut ed) = session();
        ed.place_hit(4000.0, false).unwrap();
        ed.place_hit(5000.0, false).unwrap();
        s.sync.collect(&mut ed);
        assert_eq!(s.sync.outgoing(0.0, false).len(), 2);
        s.resumed(&mut ed, 1);
        assert_eq!(s.sync.pending(), 1);
        let again = s.sync.outgoing(100.0, false);
        assert!(matches!(again[..], [MapUp::Op { client_seq: 2, .. }]));
        assert!(!ed.chart.objects.iter().any(|o| o.time == 4000.0));
        assert!(ed.chart.objects.iter().any(|o| o.time == 5000.0));
        let confirmed = s.sync.snapshot().unwrap();
        let lines = snapshot_lines(7, &confirmed);
        for up in lines {
            let MapUp::Snapshot {
                seq,
                part,
                parts,
                data,
            } = up
            else {
                panic!("a snapshot part");
            };
            let down = MapDown::Snapshot {
                seq,
                part,
                parts,
                data,
            };
            assert_eq!(s.handle(&mut ed, down, 0.0), None);
        }
        assert_eq!(s.sync.last_seq(), 7);
        assert!(
            ed.chart.objects.iter().any(|o| o.time == 5000.0),
            "our pending op stays on top"
        );
        assert_eq!(
            s.handle(&mut ed, MapDown::SnapshotWanted { seq: 6 }, 0.0),
            None
        );
        let Some(Notice::Send(lines)) = s.handle(&mut ed, MapDown::SnapshotWanted { seq: 7 }, 0.0)
        else {
            panic!("our snapshot");
        };
        assert!(matches!(lines[0], MapUp::Snapshot { seq: 7, .. }));
    }

    #[test]
    fn saving_credits_every_difficulty_and_writes_the_others() {
        let (mut s, mut ed) = session();
        let dir =
            std::env::temp_dir().join(format!("taiko-rs-session-credits-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        ed.path = dir.join("Test [Oni].osu");
        let note = |t: f64, n: u64| {
            MapDown::Op(Sequenced {
                seq: n,
                author: 2,
                epoch: 2,
                client_seq: n,
                diff: Some(0),
                op: MapOp::InsertObjects(
                    (0..6)
                        .map(|i| Obj {
                            id: (2 << 40) | (n * 10 + i),
                            line: format!("256,192,{},1,0,0:0:0:0:", t + i as f64 * 100.0),
                            fake: false,
                            group: None,
                        })
                        .collect(),
                ),
            })
        };
        s.handle(&mut ed, note(12000.0, 1), 0.0);
        assert_eq!(
            s.credits_line(0, &ed.chart),
            "anna, host",
            "six of anna's, five of the set's own"
        );
        ed.chart.set_key("Metadata", "Tags", "taiko Anna");
        ed.chart.set_key("Metadata", CREDITS_KEY, "stale");
        assert_eq!(s.save_with_credits(&mut ed).unwrap(), 1);
        ed.save().unwrap();
        let oni = std::fs::read_to_string(&ed.path).unwrap();
        assert!(
            oni.contains("Tags:taiko Anna\r\n"),
            "a name already tagged stays: {oni}"
        );
        assert!(!oni.contains(CREDITS_KEY), "{oni}");
        let other = std::fs::read_to_string(dir.join("Test [Anna's Muzukashii].osu")).unwrap();
        assert!(
            !other.contains(CREDITS_KEY) && !other.contains("Tags:"),
            "the host's own: {other}"
        );
        let mut tko = ed.chart.clone();
        tko.remove_key("Metadata", "Tags");
        tko.gimmick = Some(Default::default());
        s.credit(0, &mut tko);
        assert_eq!(
            tko.get_key("Metadata", CREDITS_KEY).as_deref(),
            Some("anna, host")
        );
        assert_eq!(tko.get_key("Metadata", "Tags").as_deref(), Some("anna"));
        s.state.participants[1].name = "anna maria".into();
        let mut plain = ed.chart.clone();
        plain.remove_key("Metadata", "Tags");
        s.credit(0, &mut plain);
        assert_eq!(
            plain.get_key("Metadata", "Tags").as_deref(),
            Some("anna_maria")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_tko_difficulty_missing_from_the_folder_is_written_as_a_tko() {
        let (mut s, mut ed) = session();
        let dir = std::env::temp_dir().join(format!("taiko-rs-session-tko-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        ed.path = dir.join("Test [Oni].osu");
        s.sync.set_gimmick_for_tests(1, Default::default());
        assert_eq!(s.save_with_credits(&mut ed).unwrap(), 1);
        assert!(dir.join("Test [Anna's Muzukashii].tko").exists());
        assert!(!dir.join("Test [Anna's Muzukashii].osu").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
