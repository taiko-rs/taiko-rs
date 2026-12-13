use std::collections::{BTreeMap, HashSet};

use crate::beatmap::{Barline, Beatmap, ControlPoint, Kind, Meta, Note, Special};
use crate::tko::gimmick::{Gimmick, Motion, NoteMotion};
use crate::tko::scroll::MAX_SPEED;
use crate::tko::track::{Ease, Key, Track};

mod board;
pub use board::{BoardChart, MAX_ITEMS};

/// osu! SliderMultiplier equivalent matched by `#SCROLL 1`.
pub const SLIDER_MULTIPLIER: f64 = 1.4;
const TAIKO_VELOCITY_MULTIPLIER: f64 = 1.4;
/// Fallback pop count when `BALLOON:` runs out of entries.
pub const DEFAULT_BALLOON_HITS: u32 = 5;
const MIN_SCROLL: f64 = 0.01;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CourseKind {
    // Discriminants are persisted in BoardChart::hash and wire payloads; never renumber.
    Easy = 0,
    Normal = 1,
    Hard = 2,
    Oni = 3,
    Edit = 4,
}

impl CourseKind {
    pub fn parse(value: &str) -> Option<CourseKind> {
        Some(match value.trim().to_ascii_lowercase().as_str() {
            "easy" | "0" => CourseKind::Easy,
            "normal" | "1" => CourseKind::Normal,
            "hard" | "2" => CourseKind::Hard,
            "oni" | "3" => CourseKind::Oni,
            "edit" | "ura" | "4" => CourseKind::Edit,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            CourseKind::Easy => "Easy",
            CourseKind::Normal => "Normal",
            CourseKind::Hard => "Hard",
            CourseKind::Oni => "Oni",
            CourseKind::Edit => "Ura Oni",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            CourseKind::Easy => "easy",
            CourseKind::Normal => "normal",
            CourseKind::Hard => "hard",
            CourseKind::Oni => "oni",
            CourseKind::Edit => "edit",
        }
    }

    pub fn narrow_windows(self) -> bool {
        matches!(self, CourseKind::Hard | CourseKind::Oni | CourseKind::Edit)
    }

    fn id(self) -> u8 {
        self as u8
    }
}

#[derive(Clone, Debug)]
pub struct Song {
    pub title: String,
    /// `SUBTITLE:` stripped of any `--`/`++` display prefix.
    pub subtitle: String,
    /// Audio file path relative to the chart.
    pub wave: String,
    /// Image paths (`BGIMAGE`, `PREIMAGE`) relative to the chart.
    pub images: Vec<String>,
    pub genre: String,
    pub maker: String,
    /// Parsed courses ordered easiest to hardest.
    pub courses: Vec<Course>,
    /// Deduplicated parse warnings.
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Course {
    pub kind: CourseKind,
    /// `LEVEL:` star rating.
    pub level: u32,
    pub map: Beatmap,
    pub hash: ChartHash,
    /// Unsupported commands and symbols sorted by descending count.
    pub unsupported: Vec<Unsupported>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsupported {
    pub what: String,
    pub times: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChartHash(pub [u8; 32]);

impl ChartHash {
    pub fn hex(&self) -> String {
        self.0.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Big-endian first 8 bytes of the SHA-256 digest.
    pub fn short(&self) -> u64 {
        u64::from_be_bytes(self.0[..8].try_into().expect("8 bytes"))
    }
}

/// Decodes UTF-8/UTF-16 via BOM, falling back to Shift-JIS.
pub fn decode(bytes: &[u8]) -> String {
    if let Some((encoding, bom)) = encoding_rs::Encoding::for_bom(bytes) {
        return encoding
            .decode_without_bom_handling(&bytes[bom..])
            .0
            .into_owned();
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => encoding_rs::SHIFT_JIS
            .decode_without_bom_handling(bytes)
            .0
            .into_owned(),
    }
}

pub fn parse_bytes(bytes: &[u8]) -> Result<Song, String> {
    parse(&decode(bytes))
}

#[derive(Clone, Debug)]
struct Header {
    title: String,
    subtitle: String,
    wave: String,
    genre: String,
    maker: String,
    designers: [String; 5],
    designer: String,
    in_course: bool,
    bpm: Option<f64>,
    offset: f64,
    demo_start: f64,
    course: CourseKind,
    level: f32,
    jiro_axes: bool,
    lane_rolls: bool,
    balloon: Vec<u32>,
    branch_balloon: [Option<Vec<u32>>; 3],
    bg_image: String,
    pre_image: String,
    unknown_course: Option<String>,
}

impl Default for Header {
    fn default() -> Self {
        Header {
            title: String::new(),
            subtitle: String::new(),
            wave: String::new(),
            genre: String::new(),
            maker: String::new(),
            designers: Default::default(),
            designer: String::new(),
            in_course: false,
            bpm: None,
            offset: 0.0,
            demo_start: 0.0,
            // TJAPlayer3 treats charts without COURSE: as Oni.
            course: CourseKind::Oni,
            level: 0.0,
            jiro_axes: false,
            lane_rolls: false,
            balloon: Vec::new(),
            branch_balloon: [None, None, None],
            bg_image: String::new(),
            pre_image: String::new(),
            unknown_course: None,
        }
    }
}

impl Header {
    fn images(&self) -> Vec<String> {
        let mut images = Vec::new();
        for image in [&self.bg_image, &self.pre_image] {
            if !image.is_empty() && !images.contains(image) {
                images.push(image.clone());
            }
        }
        images
    }
}

fn image_path(value: &str) -> String {
    value.trim().replace('\\', "/")
}

#[derive(Default)]
struct Warnings {
    seen: HashSet<String>,
    list: Vec<String>,
    uses: BTreeMap<String, usize>,
}

impl Warnings {
    fn add(&mut self, text: impl Into<String>) {
        let text = text.into();
        if self.seen.insert(text.clone()) {
            self.list.push(text);
        }
    }

    fn left_out(&mut self, what: String, text: String) {
        *self.uses.entry(what).or_default() += 1;
        self.add(text);
    }
}

struct RawChart<'a> {
    header: Header,
    player: u8,
    body: Vec<&'a str>,
}

pub fn parse(text: &str) -> Result<Song, String> {
    let mut warnings = Warnings::default();
    let mut header = Header::default();
    let mut charts: Vec<RawChart> = Vec::new();
    let mut open: Option<RawChart> = None;

    for raw in text.lines() {
        let line = strip_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(chart) = open.as_mut() {
            if let Some((name, _)) = command(line)
                && name == "END"
            {
                charts.extend(open.take());
            } else if line.starts_with('#') || !is_header_like(line) {
                chart.body.push(line);
            } else {
                warnings.add(format!("header line inside a chart: {line}: ignored"));
            }
            continue;
        }
        if let Some((name, arg)) = command(line) {
            if name == "START" {
                let player = match arg.to_ascii_uppercase().as_str() {
                    "P1" | "1P" => 1,
                    "P2" | "2P" => 2,
                    _ => 0,
                };
                open = Some(RawChart {
                    header: header.clone(),
                    player,
                    body: Vec::new(),
                });
            }
            continue;
        }
        if let Some((key, value)) = header_line(line) {
            read_header(&mut header, &key, value, &mut warnings);
        }
    }
    if let Some(chart) = open {
        warnings.add("a chart has no #END: read to the end of the file");
        charts.push(chart);
    }

    let mut picked: Vec<RawChart> = Vec::new();
    for chart in charts {
        if chart.player == 2 {
            continue;
        }
        match picked
            .iter_mut()
            .find(|c| c.header.course == chart.header.course)
        {
            // Single-player chart takes precedence over STYLE: Double P1.
            Some(c) if c.player == 1 && chart.player == 0 => *c = chart,
            Some(_) => warnings.add(format!(
                "more than one {} chart: the first one is played",
                chart.header.course.name()
            )),
            None => picked.push(chart),
        }
    }
    picked.sort_by_key(|c| c.header.course);

    let mut courses = Vec::new();
    for chart in &picked {
        let (map, uses) = read_course(chart, &mut warnings);
        if map.notes.is_empty() {
            warnings.add(format!(
                "the {} chart has no notes",
                chart.header.course.name()
            ));
            continue;
        }
        // Round-trip through BoardChart so local play matches server replay verification.
        let board = BoardChart::of(chart.header.course, &map);
        let hash = board.hash();
        let map = match board.beatmap() {
            Ok(played) => Beatmap {
                meta: map.meta,
                gimmick: map.gimmick,
                ..played
            },
            Err(why) => {
                warnings.add(format!(
                    "the {} chart can't go on a leaderboard: {why}",
                    chart.header.course.name()
                ));
                map
            }
        };
        let mut unsupported: Vec<Unsupported> = uses
            .into_iter()
            .map(|(what, times)| Unsupported { what, times })
            .collect();
        if let Some(course) = &chart.header.unknown_course {
            unsupported.push(Unsupported {
                what: format!("COURSE:{course}"),
                times: 1,
            });
        }
        unsupported.sort_by_key(|u| std::cmp::Reverse(u.times));
        courses.push(Course {
            kind: chart.header.course,
            level: chart.header.level as u32,
            map,
            hash,
            unsupported,
        });
    }
    if courses.is_empty() {
        return Err("no playable chart (#START ... #END with notes)".into());
    }
    let first = &picked[0].header;
    Ok(Song {
        title: first.title.clone(),
        subtitle: first.subtitle.clone(),
        wave: first.wave.clone(),
        images: first.images(),
        genre: first.genre.clone(),
        maker: first.maker.clone(),
        courses,
        warnings: warnings.list,
    })
}

fn is_header_like(line: &str) -> bool {
    !line.starts_with(|c: char| c.is_ascii_digit()) && line.contains(':')
}

fn strip_comment(line: &str) -> &str {
    line.find("//").map_or(line, |i| &line[..i])
}

fn command(line: &str) -> Option<(String, &str)> {
    let rest = line.strip_prefix('#')?;
    let end = rest
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(rest.len());
    (end > 0).then(|| (rest[..end].to_ascii_uppercase(), rest[end..].trim()))
}

fn header_line(line: &str) -> Option<(String, &str)> {
    let (key, value) = line.split_once(':')?;
    let key = key.trim();
    (!key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric()))
        .then(|| (key.to_ascii_uppercase(), value.trim()))
}

fn read_header(h: &mut Header, key: &str, value: &str, warnings: &mut Warnings) {
    let number = |w: &mut Warnings| match value.parse::<f64>() {
        Ok(v) if v.is_finite() => Some(v),
        _ => {
            if !value.is_empty() {
                w.add(format!("{key}:{value} is not a number: ignored"));
            }
            None
        }
    };
    match key {
        "TITLE" => h.title = value.to_string(),
        "SUBTITLE" => {
            h.subtitle = value
                .strip_prefix("--")
                .or_else(|| value.strip_prefix("++"))
                .unwrap_or(value)
                .trim()
                .to_string()
        }
        "WAVE" => h.wave = value.to_string(),
        "BGIMAGE" => h.bg_image = image_path(value),
        "PREIMAGE" => h.pre_image = image_path(value),
        "GENRE" => h.genre = value.to_string(),
        "MAKER" => h.maker = value.to_string(),
        "BPM" => {
            if let Some(v) = number(warnings).filter(|v| *v > 0.0) {
                h.bpm = Some(v);
            }
        }
        "OFFSET" => h.offset = number(warnings).unwrap_or(h.offset),
        "DEMOSTART" => h.demo_start = number(warnings).unwrap_or(h.demo_start),
        "COURSE" => match CourseKind::parse(value) {
            Some(kind) => {
                h.course = kind;
                h.level = 0.0;
                h.designer = h.designers[kind as usize].clone();
                h.in_course = true;
                h.unknown_course = None;
                h.balloon.clear();
                h.branch_balloon = [None, None, None];
            }
            None => {
                h.unknown_course = Some(value.trim().to_string());
                warnings.add(format!("COURSE:{value} is not played: read as Oni"));
            }
        },
        "COMPAT" => match value.to_ascii_lowercase().as_str() {
            "jiro1" | "jiro2" | "tmg" => (h.jiro_axes, h.lane_rolls) = (true, false),
            "oos" => (h.jiro_axes, h.lane_rolls) = (false, false),
            "tjap3" => (h.jiro_axes, h.lane_rolls) = (false, true),
            _ => warnings.add(format!("COMPAT:{value} is not known: OpenTaiko's used")),
        },
        "LEVEL" => {
            h.level = value
                .parse::<f32>()
                .ok()
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(0.0)
        }
        "BALLOON" => h.balloon = balloon_list(value),
        "BALLOONNOR" => h.branch_balloon[0] = Some(balloon_list(value)),
        "BALLOONEXP" => h.branch_balloon[1] = Some(balloon_list(value)),
        "BALLOONMAS" => h.branch_balloon[2] = Some(balloon_list(value)),
        // OpenTaiko rules: numbered before courses sets that course, unnumbered sets all, inside a course overrides it.
        key if key.starts_with("NOTESDESIGNER") => {
            let which = key["NOTESDESIGNER".len()..].parse::<usize>().ok();
            match which {
                _ if h.in_course => h.designer = value.to_string(),
                Some(n) if n < h.designers.len() => h.designers[n] = value.to_string(),
                Some(_) => warnings.add(format!("{key}: no such course, ignored")),
                None => {
                    h.designers = std::array::from_fn(|_| value.to_string());
                    h.designer = value.to_string();
                }
            }
        }
        _ => {}
    }
}

fn balloon_list(value: &str) -> Vec<u32> {
    value
        .split(',')
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| {
            v.parse::<f64>()
                .map_or(DEFAULT_BALLOON_HITS, |n| n.max(1.0) as u32)
        })
        .collect()
}

type Tag = Option<(u16, u8)>;

#[derive(Debug)]
enum Item<'a> {
    Command(String, &'a str, Tag),
    Data(&'a str, Vec<Option<u32>>, Tag),
}

const BRANCHES: [&str; 3] = ["N", "E", "M"];

fn is_balloon(c: char) -> bool {
    matches!(c, '7' | '9' | 'D')
}

fn is_roll_head(c: char) -> bool {
    matches!(c, '5' | '6' | '7' | '9' | 'D' | 'H' | 'I')
}

#[derive(Default)]
struct Rolls([bool; 3]);

impl Rolls {
    fn balloons(&mut self, line: &str, branches: &[usize]) -> Vec<Vec<usize>> {
        let mut out = Vec::new();
        for c in line.chars() {
            if c == '8' {
                branches.iter().for_each(|&b| self.0[b] = false);
            } else if is_roll_head(c) {
                let mut started = Vec::new();
                for &b in branches {
                    if !self.0[b] {
                        self.0[b] = true;
                        started.push(b);
                    }
                }
                if is_balloon(c) {
                    out.push(started);
                }
            }
        }
        out
    }
}

fn affected(branch: Option<usize>) -> Vec<usize> {
    branch.map_or_else(|| vec![0, 1, 2], |b| vec![b])
}

fn branches(chart: &RawChart) -> bool {
    chart
        .body
        .iter()
        .any(|line| command(line).is_some_and(|(name, _)| name == "BRANCHSTART"))
}

fn pick_branch<'a>(chart: &RawChart<'a>, pass: usize, warnings: &mut Warnings) -> Vec<Item<'a>> {
    let mut sections: Vec<[bool; 3]> = Vec::new();
    let mut per_branch = [0usize; 3];
    let mut branch: Option<usize> = None;
    let mut rolls = Rolls::default();
    for line in &chart.body {
        match command(line).map(|(name, _)| name).as_deref() {
            Some("BRANCHSTART") => {
                sections.push([false; 3]);
                branch = None;
            }
            Some("BRANCHEND") => branch = None,
            Some(b @ ("N" | "E" | "M")) => {
                let i = BRANCHES.iter().position(|x| *x == b).expect("branch");
                if let Some(s) = sections.last_mut() {
                    s[i] = true;
                }
                branch = Some(i);
            }
            Some(_) => {}
            None => {
                for started in rolls.balloons(line, &affected(branch)) {
                    started.iter().for_each(|&b| per_branch[b] += 1);
                }
            }
        }
    }
    // A BALLOON: list matching each branch's count restarts per branch; otherwise it advances linearly in file order.
    let shared_list =
        !sections.is_empty() && per_branch.iter().all(|&n| n == chart.header.balloon.len());
    let chosen_in = |s: &[bool; 3]| {
        (0..3)
            .flat_map(|d| [pass.checked_sub(d), Some(pass + d).filter(|&b| b < 3)])
            .flatten()
            .find(|&b| s[b])
    };

    let h = &chart.header;
    let mut out = Vec::new();
    let mut section: Option<usize> = None;
    let tag = |branch: Option<usize>, section: Option<usize>| match (branch, section) {
        (Some(_), Some(s)) => Some((s.min(u16::MAX as usize) as u16, pass as u8)),
        _ => None,
    };
    branch = None;
    let mut chosen: Option<usize> = None;
    let mut played = pass;
    let mut seen_all = 0usize;
    let mut seen_branch = [0usize; 3];
    let mut rolls = Rolls::default();
    for line in &chart.body {
        if let Some((name, arg)) = command(line) {
            match name.as_str() {
                "BRANCHSTART" => {
                    let i = section.map_or(0, |i| i + 1);
                    section = Some(i);
                    chosen = sections.get(i).and_then(chosen_in);
                    played = chosen.unwrap_or(played);
                    branch = None;
                    out.push(Item::Command(name, arg, None));
                    continue;
                }
                "BRANCHEND" => {
                    branch = None;
                    chosen = None;
                    continue;
                }
                "N" | "E" | "M" => {
                    branch = BRANCHES.iter().position(|x| *x == name);
                    continue;
                }
                _ => {}
            }
            if branch.is_none() || branch == chosen {
                out.push(Item::Command(name, arg, tag(branch, section)));
            }
            continue;
        }
        let kept = branch.is_none() || branch == chosen;
        let mut pops = Vec::new();
        for started in rolls.balloons(line, &affected(branch)) {
            if !started.is_empty() {
                seen_all += 1;
            }
            started.iter().for_each(|&b| seen_branch[b] += 1);
            if !kept {
                continue;
            }
            if !started.contains(&played) {
                pops.push(None);
                continue;
            }
            let hits = match (&h.branch_balloon[played], sections.is_empty()) {
                (Some(list), false) => list.get(seen_branch[played] - 1).copied(),
                _ if shared_list => h.balloon.get(seen_branch[played] - 1).copied(),
                _ => h.balloon.get(seen_all - 1).copied(),
            };
            pops.push(Some(hits.unwrap_or_else(|| {
                warnings.add(format!(
                    "BALLOON: has too few values: {DEFAULT_BALLOON_HITS} pops used"
                ));
                DEFAULT_BALLOON_HITS
            })));
        }
        if kept {
            out.push(Item::Data(line, pops, tag(branch, section)));
        }
    }
    out
}

/// Scroll velocity in osu!px/ms for `bpm` and `#SCROLL`.
pub fn velocity(bpm: f64, scroll: f64) -> f64 {
    // Negative BPM reverses direction only; speed uses magnitude.
    SLIDER_MULTIPLIER * TAIKO_VELOCITY_MULTIPLIER * 100.0 * scroll.abs().max(MIN_SCROLL) * bpm.abs()
        / 60_000.0
}

fn tick_spacing(bpm: f64) -> f64 {
    let rate = if bpm <= 125.0 {
        8.0
    } else if bpm > 250.0 {
        2.0
    } else {
        4.0
    };
    60_000.0 / bpm / rate
}

fn scroll_value(arg: &str) -> Option<f64> {
    let arg = arg.trim();
    if !arg.contains('i') {
        return arg.parse().ok();
    }
    let body = arg.trim_end_matches('i');
    match body.rfind(['+', '-']).filter(|&i| i > 0) {
        Some(i) => body[..i].trim().parse().ok(),
        None => Some(0.0),
    }
}

fn complex_value(arg: &str) -> Option<(f64, f64)> {
    let arg = arg.trim();
    let Some(body) = arg.strip_suffix(['i', 'I']) else {
        return arg
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .map(|v| (v, 0.0));
    };
    let finite = |v: f64| v.is_finite().then_some(v);
    let part = |s: &str| match s.trim() {
        "" | "+" => Some(1.0),
        "-" => Some(-1.0),
        s => s.parse::<f64>().ok().and_then(finite),
    };
    // Find the +/- separating real and imaginary parts while skipping exponent signs.
    let split = body
        .char_indices()
        .rev()
        .filter(|&(i, c)| i > 0 && matches!(c, '+' | '-') && !body[..i].ends_with(['e', 'E']))
        .map(|(i, _)| i)
        .next();
    match split {
        Some(i) => Some((
            body[..i].trim().parse::<f64>().ok().and_then(finite)?,
            part(&body[i..])?,
        )),
        None => Some((0.0, part(body)?)),
    }
}

fn judge_tracks(moves: &mut [JudgeMove]) -> (Track, Track) {
    moves.sort_by(|a, b| a.t.total_cmp(&b.t));
    let (mut tx, mut ty) = (Track::default(), Track::default());
    let (mut x, mut y) = (0.0, 0.0);
    for i in 0..moves.len() {
        let m = moves[i];
        let dt = match moves.get(i + 1) {
            Some(next) if m.dt > 0.0 && next.t - m.t < m.dt => (next.t - m.t).max(0.0),
            _ => m.dt,
        };
        let rate = if m.dt > 0.0 { dt / m.dt } else { 1.0 };
        let (to_x, to_y) = (x + m.dx * rate, y + m.dy * rate);
        for (track, from, to) in [(&mut tx, x, to_x), (&mut ty, y, to_y)] {
            track.set(Key {
                t: m.t,
                v: from,
                ease: Ease::Linear,
            });
            track.set(Key {
                t: m.t + dt,
                v: to,
                ease: Ease::Step,
            });
        }
        (x, y) = (to_x, to_y);
    }
    let still = |t: &Track| t.keys.iter().all(|k| k.v == 0.0);
    if still(&tx) {
        tx = Track::default();
    }
    if still(&ty) {
        ty = Track::default();
    }
    (tx, ty)
}

struct OpenRoll {
    time: f64,
    kind: Kind,
    big: bool,
    velocity: f64,
    tick_spacing: f64,
    hits: u32,
    motion: NoteMotion,
    tag: Tag,
    special: Special,
}

#[derive(Clone, Copy)]
struct Cursor {
    time: f64,
    bpm: f64,
    scroll: f64,
    scroll_im: f64,
    direction: i64,
    jiro_axes: bool,
    lane_rolls: bool,
    measure: f64,
    gogo: bool,
    barlines: bool,
    beat_origin: f64,
    mode: ScrollMode,
    show: f64,
    wait: f64,
    hide_long: bool,
    tag: Tag,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScrollMode {
    Normal,
    Beats,
    BeatsScrolled,
}

impl Cursor {
    fn velocity(&self) -> f64 {
        velocity(self.bpm, self.scroll)
    }

    fn drawn_velocity(&self, reference: f64) -> f64 {
        let side = if self.scroll < 0.0 { -1.0 } else { 1.0 };
        match self.mode {
            // Negative BPM reverses note direction alongside scroll sign.
            ScrollMode::Normal => side * self.bpm.signum() * self.velocity(),
            ScrollMode::Beats => velocity(reference, 1.0),
            ScrollMode::BeatsScrolled => side * velocity(reference, self.scroll),
        }
    }

    fn lane_speed(&self, reference: f64) -> f64 {
        (self.bpm / reference).clamp(-MAX_SPEED, MAX_SPEED)
    }

    fn control_point(&self) -> ControlPoint {
        ControlPoint {
            time: self.time,
            beat_origin: self.beat_origin,
            beat_length: 60_000.0 / self.bpm.abs(),
            sv: self.scroll.abs().max(MIN_SCROLL),
            kiai: self.gogo,
            volume: 1.0,
        }
    }

    fn way(&self) -> (f64, f64) {
        let (re, im) = match self.mode {
            ScrollMode::Beats => (1.0, 0.0),
            ScrollMode::BeatsScrolled => (self.scroll, self.scroll_im),
            ScrollMode::Normal => {
                let s = self.bpm.signum();
                (s * self.scroll, s * self.scroll_im)
            }
        };
        let y = if self.jiro_axes { -im } else { im };
        let (x, turned) = match self.direction {
            1 => (0.0, -re),
            2 => (0.0, re),
            3 => (re, -re),
            4 => (re, re),
            5 => (-re, 0.0),
            6 => (-re, -re),
            7 => (-re, re),
            _ => (re, y),
        };
        // OpenTaiko keeps a complex #SCROLL's vertical component even when #DIRECTION is set.
        let y = if !self.jiro_axes && y != 0.0 {
            y
        } else {
            turned
        };
        (x, y)
    }

    fn speed(&self, k: f64, reference: f64) -> f64 {
        match self.mode {
            ScrollMode::Normal => velocity(self.bpm, k),
            ScrollMode::Beats => velocity(reference, 1.0) * k,
            ScrollMode::BeatsScrolled => velocity(reference, k),
        }
    }

    fn motion(&self, t: f64, reference: f64) -> NoteMotion {
        let (x, y) = self.way();
        let (velocity, dir) = if self.direction == 0 && y == 0.0 {
            (self.drawn_velocity(reference), None)
        } else if y == 0.0 || x.hypot(y) == 0.0 {
            let side = if x < 0.0 { -1.0 } else { 1.0 };
            (side * self.speed(x.abs(), reference), None)
        } else {
            let k = x.hypot(y);
            (self.speed(k, reference), Some([x / k, y / k]))
        };
        NoteMotion {
            t,
            velocity,
            show: self.show,
            wait: self.wait,
            hide_long: self.hide_long,
            dir,
            timed: self.mode == ScrollMode::Normal,
        }
    }
}

struct Drawing {
    reference: f64,
    speed: Track,
    by_beats: bool,
    notes: Vec<NoteMotion>,
    barlines: Vec<(f64, f64)>,
    barline_dirs: Vec<(f64, [f64; 2])>,
    timed_barlines: Vec<f64>,
    moves: Vec<JudgeMove>,
    lyrics: Vec<(f64, String)>,
}

#[derive(Clone, Copy, Debug)]
struct JudgeMove {
    t: f64,
    dt: f64,
    dx: f64,
    dy: f64,
}

const JUDGE_PX: f64 = 2.0 / 3.0;

impl Drawing {
    fn key(&mut self, cur: &Cursor) {
        self.key_at(cur.time, cur.lane_speed(self.reference));
    }

    fn key_at(&mut self, t: f64, v: f64) {
        self.speed.set(Key {
            t,
            v,
            ease: Ease::Step,
        });
    }

    fn gimmick(mut self) -> Option<Gimmick> {
        let plain = |n: &NoteMotion| {
            n.velocity >= 0.0 && n.show.is_infinite() && n.wait.is_infinite() && n.dir.is_none()
        };
        if !self.by_beats
            && self.notes.iter().all(plain)
            && self.barlines.iter().all(|b| b.1 >= 0.0)
            && self.barline_dirs.is_empty()
            && self.moves.is_empty()
            && self.lyrics.is_empty()
        {
            return None;
        }
        let (judge_x, judge_y) = judge_tracks(&mut self.moves);
        self.lyrics.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Negative #DELAY can place later items earlier in time.
        self.notes.sort_by(|a, b| a.t.total_cmp(&b.t));
        self.barlines.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.barline_dirs.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.timed_barlines.sort_by(f64::total_cmp);
        Some(Gimmick {
            scroll: if self.by_beats {
                self.speed
            } else {
                Track::default()
            },
            motion: Motion {
                map_clock: true,
                notes: self.notes,
                barlines: self.barlines,
                barline_dirs: self.barline_dirs,
                timed_barlines: if self.by_beats {
                    self.timed_barlines
                } else {
                    Vec::new()
                },
                judge_x,
                judge_y,
                lyrics: self.lyrics,
            },
            ..Default::default()
        })
    }
}

struct RawPoint {
    start: f64,
    bar: f64,
    roll_end: Option<f64>,
    roll_open: bool,
    arg: String,
}

struct Built {
    map: Beatmap,
    tags: Vec<Tag>,
    drawing: Drawing,
    points: Vec<RawPoint>,
    resets: Vec<f64>,
    holds: Vec<f64>,
    level_holds: Vec<usize>,
}

impl Built {
    fn finish(self) -> Beatmap {
        Beatmap {
            gimmick: self.drawing.gimmick().map(std::sync::Arc::new),
            ..self.map
        }
    }
}

fn read_course(chart: &RawChart, warnings: &mut Warnings) -> (Beatmap, BTreeMap<String, usize>) {
    warnings.uses.clear();
    if !branches(chart) {
        let map = build(chart, 2, warnings).finish();
        return (map, std::mem::take(&mut warnings.uses));
    }
    let mut most = BTreeMap::new();
    let mut passes = Vec::new();
    for pass in 0..3 {
        passes.push(build(chart, pass, warnings));
        for (what, times) in std::mem::take(&mut warnings.uses) {
            let n: &mut usize = most.entry(what).or_default();
            *n = (*n).max(times);
        }
    }
    (merge(passes, warnings), most)
}

fn merge(mut passes: Vec<Built>, warnings: &mut Warnings) -> Beatmap {
    let count = passes[2].points.len();
    let mut points = Vec::with_capacity(count);
    let mut last_judge = f64::NEG_INFINITY;
    for i in 0..count {
        let master = &passes[2].points[i];
        let raw: Vec<&RawPoint> = passes
            .iter()
            .map(|p| p.points.get(i).unwrap_or(master))
            .collect();
        let start = master.start;
        let condition = crate::branch::Condition::parse(&master.arg).unwrap_or_else(|| {
            warnings.add(format!(
                "#BRANCHSTART {}: not a condition this game reads: the branch stays",
                master.arg
            ));
            crate::branch::Condition::KEEP
        });
        let bar = raw.iter().map(|p| p.bar).fold(f64::NEG_INFINITY, f64::max);
        let rolls = matches!(
            condition.measure,
            crate::branch::Measure::Rolls | crate::branch::Measure::BalloonHits
        );
        let judge = if rolls && raw.iter().any(|p| p.roll_open) {
            start
        } else if rolls {
            raw.iter().filter_map(|p| p.roll_end).fold(bar, f64::max)
        } else {
            bar
        };
        let judge = judge.max(last_judge).min(start);
        last_judge = judge;
        points.push(crate::branch::Point {
            judge,
            start,
            condition,
            hold: std::array::from_fn(|b| passes[b].level_holds.contains(&i)),
        });
    }
    if passes.iter().any(|p| p.points.len() != count) {
        warnings.add("branches: the branches don't agree on the branch points");
    }

    let master = passes.pop().expect("three passes");
    let mut rows: Vec<(Note, Tag, NoteMotion)> = Vec::new();
    for p in passes {
        rows.extend(
            (p.map.notes.into_iter().zip(p.tags).zip(p.drawing.notes))
                .filter(|((_, tag), _)| tag.is_some())
                .map(|((n, tag), m)| (n, tag, m)),
        );
    }
    let Built {
        mut map,
        tags,
        mut drawing,
        resets,
        holds,
        ..
    } = master;
    rows.extend(
        (std::mem::take(&mut map.notes).into_iter())
            .zip(tags)
            .zip(std::mem::take(&mut drawing.notes))
            .map(|((n, tag), m)| (n, tag, m)),
    );
    rows.sort_by(|a, b| {
        a.0.time
            .total_cmp(&b.0.time)
            .then(a.1.map(|t| t.1).cmp(&b.1.map(|t| t.1)))
    });
    let mut notes = Vec::with_capacity(rows.len());
    let mut tags = Vec::with_capacity(rows.len());
    for (n, tag, m) in rows {
        notes.push(n);
        tags.push(tag);
        drawing.notes.push(m);
    }
    Beatmap {
        notes,
        gimmick: drawing.gimmick().map(std::sync::Arc::new),
        branching: Some(std::sync::Arc::new(crate::branch::Branching {
            notes: tags,
            points,
            resets,
            holds,
        })),
        ..map
    }
}

fn build(chart: &RawChart, pass: usize, warnings: &mut Warnings) -> Built {
    let h = &chart.header;
    let bpm = h.bpm.unwrap_or_else(|| {
        warnings.add("no BPM: 120 used");
        120.0
    });
    let start = -h.offset * 1000.0;
    let mut cur = Cursor {
        time: start,
        bpm,
        scroll: 1.0,
        scroll_im: 0.0,
        direction: 0,
        jiro_axes: h.jiro_axes,
        lane_rolls: h.lane_rolls,
        measure: 1.0,
        gogo: false,
        barlines: true,
        beat_origin: start,
        mode: ScrollMode::Normal,
        show: f64::INFINITY,
        wait: f64::INFINITY,
        hide_long: false,
        tag: None,
    };
    let mut notes: Vec<(Note, Tag)> = Vec::new();
    let mut raw_points: Vec<RawPoint> = Vec::new();
    let (mut resets, mut holds, mut level_holds) = (Vec::new(), Vec::new(), Vec::new());
    let mut last_bar: Option<f64> = None;
    let mut last_roll_end = f64::NEG_INFINITY;
    let mut barlines: Vec<Barline> = Vec::new();
    let mut points: Vec<ControlPoint> = vec![cur.control_point()];
    let mut roll: Option<OpenRoll> = None;
    let mut drawing = Drawing {
        reference: bpm,
        speed: Track::default(),
        by_beats: false,
        notes: Vec::new(),
        barlines: Vec::new(),
        barline_dirs: Vec::new(),
        timed_barlines: Vec::new(),
        moves: Vec::new(),
        lyrics: Vec::new(),
    };
    drawing.key(&cur);

    enum Step<'a> {
        Command(&'a str, &'a str, Tag),
        Symbol(char, Option<u32>, Tag),
    }
    let items = pick_branch(chart, pass, warnings);
    let mut bar: Vec<Step> = Vec::new();
    let mut bars: Vec<Vec<Step>> = Vec::new();
    for item in &items {
        match item {
            Item::Command(name, arg, tag) => bar.push(Step::Command(name, arg, *tag)),
            Item::Data(line, pops, tag) => {
                let mut pops = pops.iter().copied();
                for c in line.chars() {
                    if c == ',' {
                        bars.push(std::mem::take(&mut bar));
                    } else if c.is_ascii_alphanumeric() {
                        let p = if is_balloon(c) {
                            pops.next().flatten()
                        } else {
                            None
                        };
                        bar.push(Step::Symbol(c, p, *tag));
                    } else if !c.is_whitespace() {
                        warnings.left_out(
                            format!("note {c}"),
                            format!("unknown symbol {c:?} in the notes: skipped"),
                        );
                    }
                }
            }
        }
    }
    if bar.iter().any(|s| matches!(s, Step::Symbol(..))) {
        warnings.add("the last bar has no closing comma: played as a bar");
        bars.push(bar);
    }

    for bar in &bars {
        let divisions = bar.iter().filter(|s| matches!(s, Step::Symbol(..))).count();
        cur.beat_origin = cur.time;
        points.push(cur.control_point());
        let mut barline_due = true;
        let put_barline = |cur: &Cursor, barlines: &mut Vec<Barline>, drawing: &mut Drawing| {
            if cur.barlines {
                barlines.push(Barline {
                    time: cur.time,
                    velocity: cur.velocity(),
                });
                let m = cur.motion(cur.time, drawing.reference);
                drawing.barlines.push((cur.time, m.velocity));
                if let Some(dir) = m.dir {
                    drawing.barline_dirs.push((cur.time, dir));
                }
                if m.timed {
                    drawing.timed_barlines.push(cur.time);
                }
            }
        };
        for step in bar {
            match *step {
                Step::Command("BRANCHSTART", arg, _) => raw_points.push(RawPoint {
                    start: cur.time,
                    // Before the first bar, OpenTaiko evaluates branches 4 beats before chart start.
                    bar: last_bar.unwrap_or(start - 240_000.0 / bpm),
                    roll_end: last_bar
                        .is_none_or(|b| last_roll_end >= b)
                        .then_some(last_roll_end)
                        .filter(|t| t.is_finite()),
                    roll_open: roll.is_some(),
                    arg: arg.to_string(),
                }),
                Step::Command("SECTION", _, _) => resets.push(cur.time),
                Step::Command("LEVELHOLD", _, tag) => match tag {
                    Some((point, _)) => level_holds.push(usize::from(point)),
                    None => holds.push(cur.time),
                },
                Step::Command(name, arg, _) => {
                    apply(name, arg, &mut cur, &mut points, &mut drawing, warnings);
                }
                Step::Symbol(c, pops, tag) => {
                    if barline_due {
                        put_barline(&cur, &mut barlines, &mut drawing);
                        last_bar = Some(cur.time);
                        barline_due = false;
                    }
                    cur.tag = tag;
                    let open = roll.is_some();
                    note(c, pops, &cur, &mut roll, &mut notes, &mut drawing, warnings);
                    if open && roll.is_none() {
                        last_roll_end = cur.time;
                    }
                    cur.time += 240_000.0 / cur.bpm * cur.measure / divisions as f64;
                }
            }
        }
        if barline_due {
            put_barline(&cur, &mut barlines, &mut drawing);
            last_bar = Some(cur.time);
        }
        if divisions == 0 {
            cur.time += 240_000.0 / cur.bpm * cur.measure;
        }
    }
    if roll.is_some() {
        warnings.add("a roll or balloon has no end (8): dropped");
    }

    let mut order: Vec<usize> = (0..notes.len()).collect();
    order.sort_by(|&a, &b| notes[a].0.time.total_cmp(&notes[b].0.time));
    let motions = std::mem::take(&mut drawing.notes);
    drawing.notes = order.iter().map(|&i| motions[i]).collect();
    let (notes, tags): (Vec<Note>, Vec<Tag>) = order.iter().map(|&i| notes[i].clone()).unzip();
    barlines.sort_by(|a, b| a.time.total_cmp(&b.time));
    points.sort_by(|a, b| a.time.total_cmp(&b.time));
    points.dedup_by(|later, earlier| {
        let same = later.time == earlier.time;
        if same {
            *earlier = *later;
        }
        same
    });

    let meta = Meta {
        title: h.title.clone(),
        artist: h.subtitle.clone(),
        creator: if h.designer.is_empty() {
            h.maker.clone()
        } else {
            h.designer.clone()
        },
        version: h.course.name().to_string(),
        level: (h.level > 0.0).then_some(h.level),
        audio_file: h.wave.clone(),
        preview_time: h.demo_start * 1000.0,
        background: h.images().into_iter().next(),
        genres: crate::genres::of(&h.genre),
        tags: h.genre.clone(),
        ..board::meta(h.course)
    };
    Built {
        map: Beatmap {
            meta,
            notes,
            barlines,
            control_points: points,
            first_velocity: velocity(bpm, 1.0),
            gimmick: None,
            fakes: Vec::new(),
            branching: None,
        },
        tags,
        drawing,
        points: raw_points,
        resets,
        holds,
        level_holds,
    }
}

fn apply(
    name: &str,
    arg: &str,
    cur: &mut Cursor,
    points: &mut Vec<ControlPoint>,
    drawing: &mut Drawing,
    warnings: &mut Warnings,
) {
    let number = |w: &mut Warnings| match arg.parse::<f64>() {
        Ok(v) if v.is_finite() => Some(v),
        _ => {
            w.add(format!("#{name} {arg}: not a number, ignored"));
            None
        }
    };
    match name {
        "BPMCHANGE" => match number(warnings) {
            // Negative BPM runs time backwards in OpenTaiko (paired with negative #MEASURE to move forward).
            Some(bpm) if bpm != 0.0 => {
                cur.bpm = bpm;
                cur.beat_origin = cur.time;
                points.push(cur.control_point());
                drawing.key(cur);
            }
            Some(_) => warnings.add(format!("#BPMCHANGE {arg}: 0 BPM never ends, ignored")),
            None => {}
        },
        "MEASURE" => {
            let parsed = arg.split_once('/').and_then(|(a, b)| {
                Some((a.trim().parse::<f64>().ok()?, b.trim().parse::<f64>().ok()?))
            });
            match parsed {
                Some((a, b)) if (a / b).is_finite() => cur.measure = a / b,
                _ => warnings.add(format!("#MEASURE {arg}: not a time signature, ignored")),
            }
        }
        "SCROLL" => match scroll_value(arg) {
            Some(v) if v.is_finite() => {
                cur.scroll = v;
                cur.scroll_im = complex_value(arg).map_or(0.0, |c| c.1);
                points.push(cur.control_point());
            }
            _ => warnings.add(format!("#SCROLL {arg}: not a number, ignored")),
        },
        "DELAY" => {
            if let Some(s) = number(warnings) {
                // #DELAY freezes the beat-scrolled lane across all modes for notes already on it.
                if s > 0.0 {
                    drawing.key_at(cur.time, 0.0);
                }
                cur.time += s * 1000.0;
                cur.beat_origin = cur.time;
                points.push(cur.control_point());
                drawing.key(cur);
            }
        }
        "DIRECTION" => match arg.trim().parse::<f64>() {
            Ok(v) if v.is_finite() => cur.direction = v as i64,
            _ => warnings.add(format!("#DIRECTION {arg}: not a number, ignored")),
        },
        "NMSCROLL" | "BMSCROLL" | "HBSCROLL" => {
            cur.mode = match name {
                "BMSCROLL" => ScrollMode::Beats,
                "HBSCROLL" => ScrollMode::BeatsScrolled,
                _ => ScrollMode::Normal,
            };
            drawing.by_beats |= cur.mode != ScrollMode::Normal;
        }
        "JPOSSCROLL" => {
            let mut parts = arg.split_whitespace();
            let dt = parts
                .next()
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|v| v.is_finite());
            let d = parts.next().and_then(complex_value);
            // Direction 0 moves opposite to note flow.
            let side = match parts.next().map(str::parse::<i64>) {
                Some(Ok(0)) | None => -1.0,
                Some(Ok(_)) => 1.0,
                Some(Err(_)) => {
                    warnings.add(format!("#JPOSSCROLL {arg}: not a direction, ignored"));
                    return;
                }
            };
            match (dt, d) {
                (Some(dt), Some((dx, dy))) => drawing.moves.push(JudgeMove {
                    t: cur.time,
                    dt: (dt * 1000.0).max(0.0),
                    dx: side * dx * JUDGE_PX,
                    dy: side * dy * JUDGE_PX,
                }),
                _ => warnings.add(format!(
                    "#JPOSSCROLL {arg}: not a time and a distance, ignored"
                )),
            }
        }
        "LYRIC" => drawing.lyrics.push((cur.time, arg.to_string())),
        "SUDDEN" => {
            let mut parts = arg
                .split_whitespace()
                // `inf` is valid in OpenTaiko; sub-1ms values disable that phase.
                .map(|v| v.parse::<f64>().ok().filter(|v| !v.is_nan()));
            match (parts.next().flatten(), parts.next().flatten()) {
                (Some(show), Some(wait)) => {
                    let set = |s: f64| (s * 1000.0).trunc().abs() >= 1.0;
                    let ms = |s: f64| {
                        if set(s) && s.is_finite() {
                            s * 1000.0
                        } else {
                            f64::INFINITY
                        }
                    };
                    cur.show = ms(show);
                    cur.wait = ms(wait);
                    cur.hide_long = set(show) && !set(wait);
                }
                _ => warnings.add(format!("#SUDDEN {arg}: not two numbers, ignored")),
            }
        }
        "GOGOSTART" | "GOGOEND" => {
            cur.gogo = name == "GOGOSTART";
            points.push(cur.control_point());
        }
        "BARLINEON" | "BARLINEOFF" => cur.barlines = name == "BARLINEON",
        "SECTION" | "LEVELHOLD" => {}
        _ => warnings.left_out(
            format!("#{name}"),
            format!("#{name} is not supported: ignored"),
        ),
    }
}

fn note(
    c: char,
    pops: Option<u32>,
    cur: &Cursor,
    roll: &mut Option<OpenRoll>,
    notes: &mut Vec<(Note, Tag)>,
    drawing: &mut Drawing,
    warnings: &mut Warnings,
) {
    let before = notes.len();
    let hit = |kind: Kind, big: bool, special: Special| {
        let note = Note {
            time: cur.time,
            end_time: cur.time,
            kind,
            big,
            velocity: cur.velocity(),
            tick_spacing: 0.0,
            required_hits: 0,
            fake_len: 0.0,
            fake_fades: false,
            fake_length: 0.0,
            tiny: false,
            unhittable: false,
            special,
        };
        (note, cur.tag)
    };
    let start =
        |kind: Kind, big: bool, hits: u32, special: Special, roll: &mut Option<OpenRoll>| {
            // Ignore nested roll/balloon heads while one is open (OpenTaiko kusudama rule).
            if roll.is_none() {
                *roll = Some(OpenRoll {
                    time: cur.time,
                    kind,
                    big,
                    velocity: cur.velocity(),
                    motion: if cur.lane_rolls {
                        NoteMotion {
                            dir: None,
                            ..cur.motion(cur.time, drawing.reference)
                        }
                    } else {
                        cur.motion(cur.time, drawing.reference)
                    },
                    tick_spacing: if kind == Kind::Roll {
                        tick_spacing(cur.bpm.abs())
                    } else {
                        0.0
                    },
                    hits,
                    tag: cur.tag,
                    special,
                });
            }
        };
    match c {
        '0' => {}
        '1' => notes.push(hit(Kind::Don, false, Special::None)),
        '2' => notes.push(hit(Kind::Kat, false, Special::None)),
        '3' | 'A' => notes.push(hit(Kind::Don, true, Special::None)),
        '4' | 'B' => notes.push(hit(Kind::Kat, true, Special::None)),
        'G' => notes.push(hit(Kind::Kat, true, Special::Kadon)),
        'C' => notes.push(hit(Kind::Don, false, Special::Bomb)),
        'F' => notes.push(hit(Kind::Don, false, Special::Adlib)),
        '5' | 'I' => start(Kind::Roll, false, 0, Special::None, roll),
        '6' | 'H' => start(Kind::Roll, true, 0, Special::None, roll),
        'D' => start(
            Kind::Swell,
            false,
            pops.unwrap_or(DEFAULT_BALLOON_HITS),
            Special::Fuse,
            roll,
        ),
        '7' | '9' => start(
            Kind::Swell,
            false,
            pops.unwrap_or(DEFAULT_BALLOON_HITS),
            Special::None,
            roll,
        ),
        '8' => match roll.take() {
            Some(r) => {
                drawing.notes.push(r.motion);
                let note = Note {
                    time: r.time,
                    end_time: cur.time.max(r.time),
                    kind: r.kind,
                    big: r.big,
                    velocity: r.velocity,
                    tick_spacing: r.tick_spacing,
                    required_hits: r.hits,
                    fake_len: 0.0,
                    fake_fades: false,
                    fake_length: 0.0,
                    tiny: false,
                    unhittable: false,
                    special: r.special,
                };
                notes.push((note, r.tag));
            }
            None => warnings.add("a roll end (8) with no roll: skipped"),
        },
        _ => warnings.left_out(format!("note {c}"), format!("unknown note {c:?}: skipped")),
    }
    if notes.len() > before && c != '8' {
        drawing.notes.push(cur.motion(cur.time, drawing.reference));
    }
}

#[cfg(test)]
mod tests;
