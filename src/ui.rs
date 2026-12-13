use winit::keyboard::KeyCode;

use crate::game::{Stats, Windows};
use crate::hit::{Canvas, Hit};
use crate::library::Entry;
use crate::render::{Glide, accent, progress, rgba};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SortMode {
    Artist,
    Title,
    Difficulty,
    Length,
    Bpm,
    Hp,
    Od,
    Status,
    Played,
    Added,
    Folder,
}

impl SortMode {
    pub const ALL: [SortMode; 11] = [
        SortMode::Artist,
        SortMode::Title,
        SortMode::Difficulty,
        SortMode::Length,
        SortMode::Bpm,
        SortMode::Hp,
        SortMode::Od,
        SortMode::Status,
        SortMode::Played,
        SortMode::Added,
        SortMode::Folder,
    ];

    pub fn name(self) -> &'static str {
        match self {
            SortMode::Artist => "artist",
            SortMode::Title => "title",
            SortMode::Difficulty => "difficulty",
            SortMode::Length => "length",
            SortMode::Bpm => "bpm",
            SortMode::Hp => "hp",
            SortMode::Od => "od",
            SortMode::Status => "status",
            SortMode::Played => "recently played",
            SortMode::Added => "date added",
            SortMode::Folder => "folder",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SortMode::Artist => tr!("artist", "アーティスト", "исполнитель"),
            SortMode::Title => tr!("title", "曲名", "название"),
            SortMode::Difficulty => tr!("difficulty", "難易度", "сложность"),
            SortMode::Length => tr!("length", "長さ", "длина"),
            SortMode::Bpm => tr!("bpm", "BPM", "BPM"),
            SortMode::Hp => tr!("hp", "HP", "HP"),
            SortMode::Od => tr!("od", "OD", "OD"),
            SortMode::Status => tr!("status", "ステータス", "статус"),
            SortMode::Played => tr!("recently played", "最近プレイ", "недавно сыгранные"),
            SortMode::Added => tr!("date added", "追加日", "дата добавления"),
            SortMode::Folder => tr!("folder", "フォルダー", "папка"),
        }
    }

    pub fn parse(s: &str) -> Option<SortMode> {
        SortMode::ALL.into_iter().find(|m| m.name() == s)
    }

    pub fn step(self, dir: i32) -> SortMode {
        let i = SortMode::ALL.iter().position(|&m| m == self).unwrap_or(0) as i32;
        SortMode::ALL[(i + dir).rem_euclid(SortMode::ALL.len() as i32) as usize]
    }

    pub fn needs_info(self) -> bool {
        matches!(
            self,
            SortMode::Difficulty | SortMode::Length | SortMode::Bpm
        )
    }
}

fn star_heading(stars: f64) -> i64 {
    if stars.is_nan() {
        -1
    } else {
        (stars.floor() as i64).min(10)
    }
}

fn source_folder(e: &Entry) -> (u8, std::borrow::Cow<'static, str>) {
    if e.is_tja() {
        let file = crate::tja_maps::split(&e.path).map_or_else(|| e.path.clone(), |(f, _)| f);
        let song = file.parent().unwrap_or(&file);
        let group = song.parent().unwrap_or(song);
        let names: Vec<String> = crate::tja_maps::root_of(&file)
            .and_then(|root| {
                group
                    .strip_prefix(root)
                    .ok()
                    .map(std::path::Path::to_path_buf)
            })
            .map(|rel| {
                rel.components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        return match names.is_empty() {
            true => (0, std::borrow::Cow::Borrowed("TJA")),
            false => (0, std::borrow::Cow::Owned(names.join(" / "))),
        };
    }
    if e.is_own() {
        (1, std::borrow::Cow::Borrowed("taiko.rs maps"))
    } else {
        (2, std::borrow::Cow::Borrowed("osu! Songs"))
    }
}

type FolderKey<'a> = ((u8, std::borrow::Cow<'static, str>), (&'a str, &'a str));

struct Section {
    label: String,
    colour: Option<u32>,
    groups: std::ops::Range<usize>,
}

#[cfg(test)]
mod list_layout_tests;

mod classic;
mod results;
pub use results::{Detail, Head, Opened, Results, Tab, Total};
pub mod lens;
pub use lens::{Facets, Filters, LensItem, LensUi, Order, Source, Tabs, Token, course_colour};

struct ListLayout<'a> {
    sections: &'a [Section],
    headings: bool,
    song_h: f32,
    heading_h: f32,
    extras: Vec<(usize, f32)>,
    tops: Vec<f32>,
    total: f32,
}

impl<'a> ListLayout<'a> {
    fn new(
        sections: &'a [Section],
        open: &[bool],
        headings: bool,
        (song_h, heading_h): (f32, f32),
        extras: Vec<(usize, f32)>,
    ) -> Self {
        let mut tops = Vec::with_capacity(sections.len());
        let mut y = 0.0;
        for (si, sec) in sections.iter().enumerate() {
            tops.push(y);
            if headings {
                y += heading_h;
            }
            if open[si] {
                y += sec.groups.len() as f32 * song_h;
                y += extras
                    .iter()
                    .filter(|(g, _)| sec.groups.contains(g))
                    .map(|(_, e)| e)
                    .sum::<f32>();
            }
        }
        ListLayout {
            sections,
            headings,
            song_h,
            heading_h,
            extras,
            tops,
            total: y,
        }
    }

    fn song_y(&self, si: usize, g: usize) -> f32 {
        let sec = &self.sections[si];
        let head = if self.headings { self.heading_h } else { 0.0 };
        let before: f32 = self
            .extras
            .iter()
            .filter(|(e, _)| sec.groups.contains(e) && *e < g)
            .map(|(_, e)| e)
            .sum();
        self.tops[si] + head + (g - sec.groups.start) as f32 * self.song_h + before
    }

    fn extra(&self, g: usize) -> f32 {
        self.extras
            .iter()
            .find(|(e, _)| *e == g)
            .map_or(0.0, |(_, e)| *e)
    }

    fn visible_songs(&self, si: usize, from: f32, to: f32) -> std::ops::Range<usize> {
        let groups = &self.sections[si].groups;
        let ends = |g: usize| self.song_y(si, g) + self.song_h + self.extra(g);
        let (mut lo, mut hi) = (groups.start, groups.end);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if ends(mid) < from {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let first = lo;
        let last = first
            + (first..groups.end)
                .take_while(|&g| self.song_y(si, g) <= to)
                .count();
        first..last
    }

    fn sticky_section(&self, open: &[bool], scroll: f32) -> Option<(usize, f32)> {
        if !self.headings || self.sections.is_empty() {
            return None;
        }
        let si = self.tops.partition_point(|&t| t < scroll).checked_sub(1)?;
        if !open[si] || scroll <= self.tops[si] + 0.5 {
            return None;
        }
        let end = self.tops.get(si + 1).copied().unwrap_or(self.total);
        if end <= scroll {
            return None;
        }
        let y_off = (end - scroll - self.heading_h).min(0.0);
        Some((si, y_off))
    }
}

pub struct Select {
    pub(crate) clears: crate::clears::Progress,
    pub(crate) clears_open: bool,
    pub(crate) clear_lamps: bool,
    pub filter: String,
    pub searching: bool,
    pub sort: SortMode,
    pub info: Option<crate::mapinfo::Shared>,
    /// When each map was last played (Unix seconds), from taiko.rs and osu!.
    pub played: std::collections::HashMap<std::path::PathBuf, u64>,
    /// Each map's status on osu! (`search`'s codes), from osu!.db and the mirrors, for the
    /// search's `status=` filter.
    pub status: std::collections::HashMap<std::path::PathBuf, u8>,
    pub server_loved: ServerLoved,
    pub custom_folder: std::collections::HashMap<std::path::PathBuf, u32>,
    pub custom_approved: std::collections::HashSet<u32>,
    pub server_epic: ServerEpic,
    pub nominator: bool,
    pub admin: bool,
    pub collections: Vec<Shown>,
    /// The collection shown (None: everything) and the open list's cursor.
    pub collection: Option<usize>,
    pub picker: Option<usize>,
    pub list: PickList,
    pub naming: Option<Naming>,
    pub can_export: bool,
    pub scanning: Option<crate::library::ScanShown>,
    pub picking_folder: bool,
    /// Speed modifier shown in the header ("" at 1.0x).
    pub rate_label: String,
    pub mods_label: String,
    pub show_converts: bool,
    pub deleting: Option<DeleteAsk>,
    pub moving: Option<MoveAsk>,
    pub map_skins_off: std::collections::HashSet<String>,
    pub menu: Option<SongMenu>,
    pub favourites: std::collections::HashSet<String>,
    pub updates: std::collections::HashMap<u32, SetUpdate>,
    pub custom_updates: std::collections::HashMap<u32, SetUpdate>,
    /// Difficulties an update took out of their set (renamed or dropped on osu!): not listed.
    pub gone: std::collections::HashSet<std::path::PathBuf>,
    /// Difficulties osu! doesn't have though their set is on it (edited copies: OD changed, a
    /// rate baked in): not submitted, whatever the set's status.
    pub edited: std::collections::HashSet<std::path::PathBuf>,
    pinned: std::collections::HashSet<std::path::PathBuf>,
    pinned_view: View,
    drag: Option<ListDrag>,
    visible: Vec<usize>,
    groups: Vec<std::ops::Range<usize>>,
    group_of: Vec<usize>,
    sections: Vec<Section>,
    section_of: Vec<usize>,
    flipped: std::collections::HashSet<String>,
    flipped_before_search: Option<std::collections::HashSet<String>>,
    open_for: SortMode,
    pub headings: bool,
    pub tabs: Tabs,
    /// Maps from each source (`Source::index`; all at 0) the list could show: not counting
    /// converts while they're hidden.
    pub source_maps: [usize; 4],
    /// What each source's tab lists, the search and filters as they are (all at 0).
    pub source_listed: [usize; 4],
    pub facets: Facets,
    pub lens_ui: Option<LensUi>,
    source_switched: Option<std::time::Instant>,
    song_count: usize,
    cursor_label: Option<String>,
    auto_open: Option<String>,
    closed_at: Option<usize>,
    row_value: Vec<f64>,
    cursor: usize,
    scroll: f32,
    anim: ListAnim,
    remembered: std::collections::HashMap<std::path::PathBuf, usize>,
    hardest_pending: Option<usize>,
    free: Option<FreeScroll>,
    scroll_max: f32,
    thumb: f32,
    pub scrubbing: Option<f32>,
    hold_pictures: bool,
    flying: bool,
    seen_scroll: Option<f32>,
    scroll_speed: f32,
    /// How far the routes behind lean away from the pointer now (virtual units, eased).
    pub parallax: [f32; 2],
    random_history: Vec<usize>,
    rng: u64,
    pub list_share: f32,
    /// How tall the space it's laid out in is (`render::Canvas::begin_space`), as last drawn:
    /// the screen's 480, or the interface's own.
    pub height: f32,
    pub banner: bool,
    pub legacy: bool,
    pub classic: bool,
    pub to_menu: bool,
    pub covered: bool,
    pub show_info: bool,
    pub card_greys: [f32; 2],
    pub arriving: Option<f32>,
    pub list_shapes: [usize; 2],
}

type View = (String, Option<usize>, bool, Source, Filters);

#[derive(Default)]
struct ListAnim {
    cursor: Option<usize>,
    start: Option<std::time::Instant>,
    scroll_from: f32,
    outline_from: f32,
    open: Option<usize>,
    open_from: f32,
    closing: Option<usize>,
    closing_from: f32,
    scroll: f32,
    outline: f32,
    open_now: f32,
    closing_now: f32,
    ms: f32,
    card_light: std::collections::HashMap<usize, f32>,
    covers: std::collections::HashMap<String, std::time::Instant>,
    last_start: Option<std::time::Instant>,
    landed: Option<usize>,
    flash: Option<std::time::Instant>,
    opened_at: Option<(usize, std::time::Instant)>,
}

struct ListDrag {
    scroll: f32,
    now: f32,
    samples: std::collections::VecDeque<(std::time::Instant, f32)>,
}

struct FreeScroll {
    glide: Glide,
    tau: f32,
    song: Option<std::path::PathBuf>,
}

const WHEEL_STEP: f32 = SONG_ROW_H * 3.0;
const WHEEL_TAU: f32 = 110.0;
const WHEEL_TAU_CLASSIC: f32 = 45.0;
const WHEEL_END_BUMP: f32 = 10.0;
const FROM_FREE_MS: (f32, f32) = (260.0, 520.0);
const SCRUB_TAU: f32 = 20.0;
const THROW_TAU: f32 = 130.0;

const LIST_ANIM_MS: f32 = 200.0;
const LIST_TOP_LEGACY: f32 = 86.0;
const LIST_TOP: f32 = 60.0;
const LIST_TOP_CLASSIC: f32 = 52.0;
const SEARCH_ROW_CLASSIC: f32 = 20.0;
pub(crate) const SEARCH_ROW: f32 = 28.0;
pub(crate) const SEARCH_STRIP_PAD: f32 = 4.0;
pub use crate::config::LIST_SHARE;
const LIST_MIN: f32 = 260.0;
const PANEL_MIN: f32 = 220.0;
const LIST_MIN_UI: f32 = 360.0;
const PANEL_MIN_UI: f32 = 420.0;
const LIST_MAX_UI: f32 = 580.0;
pub const SONG_ROW_H: f32 = 34.0;
const DIFF_ROW_H: f32 = 22.0;
const SECTION_ROW_H: f32 = 20.0;
const SONG_ROW_H_UI: f32 = 44.0;
const DIFF_ROW_H_UI: f32 = 26.0;
const SECTION_ROW_H_UI: f32 = 24.0;

const CARD_HOVER: f32 = 4.0;
const CARD_DIM: f32 = 0.7;
const CARD_RADIUS: f32 = crate::style::radius::CARD;
const CARD_EDGE: f32 = 0.18;
const DIFF_DROP: f32 = 8.0;
const DIFF_CASCADE_MS: f32 = 30.0;
const DIFF_CASCADE_SPAN_MS: f32 = 120.0;
const COVER_FADE_MS: f32 = 140.0;
const DIFF_ROUND: f32 = 4.0;
pub(crate) const CARD_ART: (f32, f32, f32) = (0.32, 0.33, 0.58);
const DIFF_BADGE_INSET: f32 = 18.0;
const OPEN_EDGE: f32 = 0.5;
const OPEN_BRACKETS: f32 = 0.8;
const DIFF_LINK_X: f32 = 34.0;
const DIFF_LINK_GAP: f32 = 5.0;
const EDGE_DIM: f32 = 0.35;
const DIFF_BAR_DIM: f32 = 0.35;
const PICTURE_SETTLE_MS: f32 = 60.0;
const CARD_AHEAD_MS: f32 = 400.0;
const CARD_AHEAD_TAU: f32 = 80.0;
const FLYING_SPEED: f32 = 0.05;

const ARC_STRAIGHT: f32 = 0.12;
pub(crate) const WAVE_MAX: f32 = 16.0;
const ARC_FADE: f32 = 0.3;
const ARC_FADE_REACH: f32 = 0.5;
const LAND_FLASH_MS: f32 = 300.0;
const LAND_FLASH_GROW: f32 = 6.0;

pub(crate) fn list_wave(cy: f32, top: f32, bottom: f32) -> f32 {
    let half = ((bottom - top) / 2.0).max(1.0);
    let d = ((cy - (top + bottom) / 2.0) / half).clamp(-1.0, 1.0);
    WAVE_MAX * d * d
}

fn initial(name: &str) -> std::borrow::Cow<'static, str> {
    const ASCII_LETTERS: [&str; 26] = [
        "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R",
        "S", "T", "U", "V", "W", "X", "Y", "Z",
    ];
    match name.trim_start().chars().next() {
        Some(c) if c.is_ascii_digit() => std::borrow::Cow::Borrowed("0-9"),
        Some(c) if c.is_ascii_alphabetic() => {
            let idx = (c.to_ascii_uppercase() as u8 - b'A') as usize;
            std::borrow::Cow::Borrowed(ASCII_LETTERS[idx])
        }
        Some(c) if c.is_alphabetic() && (c as u32) < 0x250 => {
            std::borrow::Cow::Owned(c.to_uppercase().collect())
        }
        _ => std::borrow::Cow::Borrowed("Other"),
    }
}

pub(crate) const TJA_COLOUR: u32 = 0xff8a3d;

fn status_heading(code: u8) -> (&'static str, u32) {
    use crate::search::*;
    match code {
        RANKED => ("Ranked", 0x6ecb63),
        APPROVED => ("Approved", 0x6ecb63),
        QUALIFIED => ("Qualified", 0x4fb4ff),
        LOVED => ("Loved", 0xff66aa),
        PENDING | GRAVEYARD => ("Pending / Graveyard", 0xb0a06a),
        NOT_SUBMITTED => ("Not submitted", 0x8a8aa0),
        CUSTOM => ("taiko.rs custom", 0x9b6cff),
        CUSTOM_APPROVED => ("Custom, approved", 0x4fd1b0),
        TJA => ("TJA charts", TJA_COLOUR),
        _ => ("Status not known yet", 0x8a8aa0),
    }
}
const LIST_BOTTOM_LEGACY: f32 = 440.0;
const LIST_BOTTOM: f32 = 454.0;
pub(crate) const FOOT_ROW_H: f32 = 50.0;
pub(crate) const FOOT_ROW_INSET: f32 = 8.0;
const LIST_BOTTOM_BANNER: f32 = 432.0;

pub enum SelectAction {
    None,
    Play(usize),
    Settings,
    Mods,
    Quit,
}

impl Select {
    pub fn new(library: &[Entry]) -> Select {
        let mut s = Self::new_unfiltered(library);
        s.refilter(library);
        s
    }

    pub fn new_unfiltered(library: &[Entry]) -> Select {
        let has_taiko = library.iter().any(|e| e.meta.mode == 1);
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9e37_79b9_7f4a_7c15);
        Select {
            clears: Default::default(),
            clears_open: false,
            clear_lamps: false,
            list_share: LIST_SHARE.2,
            height: crate::render::VIRTUAL_HEIGHT,
            banner: false,
            legacy: false,
            classic: false,
            to_menu: true,
            covered: false,
            show_info: false,
            card_greys: [0.0; 2],
            arriving: None,
            list_shapes: [0, 0],
            filter: String::new(),
            searching: false,
            sort: SortMode::Artist,
            info: None,
            played: std::collections::HashMap::new(),
            status: std::collections::HashMap::new(),
            server_loved: ServerLoved::new(),
            custom_folder: std::collections::HashMap::new(),
            custom_approved: std::collections::HashSet::new(),
            custom_updates: std::collections::HashMap::new(),
            server_epic: ServerEpic::default(),
            nominator: false,
            admin: false,
            collections: Vec::new(),
            collection: None,
            picker: None,
            list: PickList::Collections,
            naming: None,
            can_export: false,
            scanning: None,
            favourites: crate::playlist::load_favourites(),
            picking_folder: false,
            rate_label: String::new(),
            mods_label: String::new(),
            show_converts: !has_taiko,
            deleting: None,
            moving: None,
            map_skins_off: crate::config::load_map_skins_off(),
            menu: None,
            updates: std::collections::HashMap::new(),
            edited: std::collections::HashSet::new(),
            gone: std::collections::HashSet::new(),
            pinned: std::collections::HashSet::new(),
            pinned_view: Default::default(),
            drag: None,
            visible: Vec::new(),
            groups: Vec::new(),
            group_of: Vec::new(),
            sections: Vec::new(),
            section_of: Vec::new(),
            flipped: Default::default(),
            flipped_before_search: None,
            open_for: SortMode::Artist,
            headings: true,
            tabs: Tabs::default(),
            source_maps: [0; 4],
            source_listed: [0; 4],
            facets: Facets::default(),
            lens_ui: None,
            source_switched: None,
            song_count: 0,
            cursor_label: None,
            auto_open: None,
            closed_at: None,
            row_value: Vec::new(),
            cursor: 0,
            scroll: 0.0,
            anim: ListAnim::default(),
            remembered: std::collections::HashMap::new(),
            hardest_pending: None,
            free: None,
            scroll_max: 0.0,
            thumb: 0.0,
            scrubbing: None,
            hold_pictures: false,
            flying: false,
            seen_scroll: None,
            scroll_speed: 0.0,
            parallax: [0.0; 2],
            random_history: Vec::new(),
            rng: seed | 1,
        }
    }

    #[cfg(test)]
    pub fn keep_converts(&mut self, library: &[Entry], on: bool) {
        if on && !self.show_converts {
            self.show_converts = true;
            self.refilter(library);
        }
    }

    pub fn lists_by_status(&self) -> bool {
        self.sort == SortMode::Status
            || self.tabs.filters.statuses != 0
            || crate::search::Query::parse(&self.filter).asks_status()
    }

    pub fn lists_by_played(&self) -> bool {
        self.sort == SortMode::Played || crate::search::Query::parse(&self.filter).asks_played()
    }

    pub fn refilter(&mut self, library: &[Entry]) {
        if self.pinned_view != self.view() {
            self.pinned.clear();
        }
        match (self.filter.is_empty(), self.flipped_before_search.take()) {
            (false, None) => {
                self.flipped_before_search = Some(std::mem::take(&mut self.flipped));
                self.auto_open = None;
            }
            (false, kept) => self.flipped_before_search = kept,
            (true, Some(kept)) => {
                self.flipped = kept;
                self.auto_open = None;
            }
            (true, None) => {}
        }
        let selected = self.visible.get(self.cursor).copied();
        let query = crate::search::Query::parse(&self.filter);
        let asks_epic = query.asks_epic();
        let only = self
            .collection
            .and_then(|c| self.collections.get(c))
            .map(|c| &c.maps);
        let in_any = || -> std::collections::HashSet<usize> {
            self.collections
                .iter()
                .flat_map(|c| c.maps.iter().copied())
                .collect()
        };
        let by_collection: Vec<(bool, bool, std::collections::HashSet<usize>)> = query
            .collections()
            .map(|(name, negated)| match name {
                crate::search::InCollection::Named(name) => (
                    negated,
                    true,
                    self.collections
                        .iter()
                        .filter(|c| c.name.to_lowercase() == *name)
                        .flat_map(|c| c.maps.iter().copied())
                        .collect(),
                ),
                crate::search::InCollection::None => (negated, false, in_any()),
            })
            .collect();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let query_facts = query.needs_facts();
        let no_facts = crate::search::Facts::default();
        let active = Source::ALL.map(|s| self.tabs.active(s));
        let lens_open = self.lens_ui.is_some();
        let filtering = !self.tabs.filters.is_empty() || lens_open;
        let info = (query_facts || filtering)
            .then(|| self.info.as_ref().map(|i| i.lock().unwrap()))
            .flatten();
        let facts = |i: usize, e: &Entry| {
            let known = info.as_ref().and_then(|v| v.get(i).copied().flatten());
            crate::search::Facts {
                stars: e
                    .meta
                    .level
                    .map(f64::from)
                    .or(known.map(|x| x.stars as f64)),
                length_s: known.map(|x| x.length_ms as f64 / 1000.0),
                bpm: known.map(|x| x.bpm as f64),
                played_days: self
                    .played
                    .get(&e.path)
                    .filter(|&&t| t > 0)
                    .map(|&t| now.saturating_sub(t) as f64 / 86_400.0),
                status: self.status_of(e),
                epic: asks_epic && self.is_epic(e),
            }
        };
        let picked = self.tabs.source;
        let mut maps = [0; 4];
        let mut listed = [0; 4];
        let mut facets = [Facets::default(); 4];
        let mut visible = Vec::new();
        let mut others = Vec::new();
        for (i, e) in library.iter().enumerate() {
            if self.gone.contains(&e.path) {
                continue;
            }
            let listable = self.show_converts || e.meta.mode == 1;
            let source = listable.then(|| Source::of(e));
            if let Some(s) = source {
                maps[0] += 1;
                maps[s.index()] += 1;
                if lens_open && let Some(k) = lens::status_choice(self.status_of(e)) {
                    facets[0].has_status |= 1 << k;
                    facets[s.index()].has_status |= 1 << k;
                }
            }
            if self.pinned.contains(&e.path) {
                visible.push(i);
                continue;
            }
            let Some(source) = source else {
                continue;
            };
            if !(only.is_none_or(|set| set.contains(&i))
                && by_collection
                    .iter()
                    .all(|(negated, inside, set)| (set.contains(&i) == *inside) != *negated))
            {
                continue;
            }
            let known = (query_facts || filtering).then(|| facts(i, e));
            if !query.is_empty()
                && !query.matches_text(&e.meta, e.text(), known.as_ref().unwrap_or(&no_facts))
            {
                continue;
            }
            let (in_own, in_all) = match known.as_ref().filter(|_| filtering) {
                Some(f) => {
                    let course = e
                        .is_tja()
                        .then(|| crate::tja_maps::split(&e.path).map(|(_, k)| k))
                        .flatten();
                    let (own, all) = (&active[source.index()], &active[0]);
                    if lens_open {
                        facets[source.index()].count(own, f, course);
                        facets[0].count(all, f, course);
                    }
                    (own.keeps(f, course, None), all.keeps(f, course, None))
                }
                None => (true, true),
            };
            listed[source.index()] += in_own as usize;
            listed[0] += in_all as usize;
            if (picked == Source::All && in_all) || (picked == source && in_own) {
                visible.push(i);
            } else if in_all {
                others.push(i);
            }
        }
        drop(info);
        self.source_maps = maps;
        self.source_listed = listed;
        let shown = self.shown_source();
        if shown != picked {
            visible.extend(others);
            visible.sort_unstable();
        }
        self.visible = visible;
        self.facets = facets[shown.index()];
        self.sort_visible(library);
        self.regroup(library);
        match selected.and_then(|s| self.visible.iter().position(|&v| v == s)) {
            Some(pos) => self.cursor = pos,
            None => {
                self.cursor = 0;
                self.enter_song(0, library);
            }
        }
        self.open_cursor_section();
    }

    #[cfg(test)]
    pub fn list_scroll(&self) -> f32 {
        self.anim.scroll
    }

    #[cfg(test)]
    pub fn list_end(&self) -> f32 {
        self.scroll_max
    }

    #[cfg(test)]
    pub fn songs(&self) -> Vec<Vec<usize>> {
        self.groups
            .iter()
            .map(|g| self.visible[g.clone()].to_vec())
            .collect()
    }

    fn status_section(&self, e: &Entry) -> u8 {
        match self.status_of(e) {
            crate::search::GRAVEYARD => crate::search::PENDING,
            c => c,
        }
    }

    #[cfg(test)]
    pub fn sections(&self) -> Vec<(String, usize)> {
        self.sections
            .iter()
            .map(|s| (s.label.clone(), s.groups.len()))
            .collect()
    }

    #[cfg(test)]
    pub fn sections_end(&self, s: usize) -> usize {
        self.sections[s].groups.end
    }

    #[cfg(test)]
    pub fn open_sections(&self) -> Vec<usize> {
        (0..self.sections.len())
            .filter(|&s| self.section_open(s))
            .collect()
    }

    fn custom_id(&self, e: &Entry) -> Option<u32> {
        e.path
            .parent()
            .and_then(|d| self.custom_folder.get(d))
            .copied()
    }

    pub fn update_of(&self, e: &Entry) -> Option<&SetUpdate> {
        match self.custom_id(e) {
            Some(id) => self.custom_updates.get(&id),
            None => e.set_id().and_then(|id| self.updates.get(&id)),
        }
    }

    pub fn is_epic(&self, e: &Entry) -> bool {
        self.server_epic.covers(e, || self.custom_id(e))
    }

    fn status_of(&self, e: &Entry) -> u8 {
        if e.is_tja() {
            return crate::search::TJA;
        }
        if self.edited.contains(&e.path) && !e.is_own() {
            return crate::search::NOT_SUBMITTED;
        }
        if let Some(id) = e.path.parent().and_then(|d| self.custom_folder.get(d)) {
            return if self.custom_approved.contains(id) {
                crate::search::CUSTOM_APPROVED
            } else {
                crate::search::CUSTOM
            };
        }
        if e.is_own() {
            return crate::search::NOT_SUBMITTED;
        }
        match e.set_id() {
            Some(_) if loved_here(&self.server_loved, e) => crate::search::LOVED,
            set => self
                .status
                .get(&e.path)
                .copied()
                .unwrap_or(if set.is_some() {
                    crate::search::UNKNOWN
                } else {
                    crate::search::NOT_SUBMITTED
                }),
        }
    }

    fn sort_visible(&mut self, library: &[Entry]) {
        self.sort_by_sort(library);
        self.order_songs(library);
    }

    fn cuts(&self, library: &[Entry]) -> Vec<std::ops::Range<usize>> {
        let each = self.split_difficulties();
        let mut out = Vec::new();
        let mut start = 0;
        for i in 1..=self.visible.len() {
            let split = i == self.visible.len()
                || each
                // As bytes: `Path`'s own == goes component by component, and this runs for
                // every row of the list on each refilter.
                || library[self.visible[i]].set_key().as_os_str() != library[self.visible[i - 1]].set_key().as_os_str()
                || (self.sort == SortMode::Difficulty && star_heading(self.row_value[i]) != star_heading(self.row_value[i - 1]));
            if split {
                out.push(start..i);
                start = i;
            }
        }
        out
    }

    fn order_songs(&mut self, library: &[Entry]) {
        let (order, desc) = (self.tabs.order, self.tabs.desc);
        if order == Order::Sort && !desc {
            return;
        }
        let cuts = self.cuts(library);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        enum Key<'a> {
            Text(&'a str, &'a str),
            Value(f64),
        }
        let needs_info = matches!(order, Order::Stars | Order::Length | Order::Bpm);
        let info = needs_info
            .then(|| self.info.as_ref().map(|i| i.lock().unwrap()))
            .flatten();
        let known = |i: usize| info.as_ref().and_then(|v| v.get(i).copied().flatten());
        let most = |song: &std::ops::Range<usize>, value: &dyn Fn(usize) -> Option<f64>| {
            self.visible[song.clone()]
                .iter()
                .filter_map(|&i| value(i))
                .filter(|v| v.is_finite())
                .fold(f64::NAN, |a, b| if a.is_nan() || b > a { b } else { a })
        };
        let mut headings: std::collections::HashMap<std::borrow::Cow<'static, str>, usize> =
            Default::default();
        let mut keyed: Vec<(usize, Key, usize)> = Vec::with_capacity(cuts.len());
        for (k, song) in cuts.iter().enumerate() {
            let heading = if self.headings {
                self.section_heading(library, song.start, now).0
            } else {
                std::borrow::Cow::Borrowed("")
            };
            let n = headings.len();
            let h = *headings.entry(heading).or_insert(n);
            let e = &library[self.visible[song.start]];
            let key = match order {
                Order::Sort => Key::Value(k as f64),
                Order::Title => Key::Text(&e.text().title, &e.text().artist),
                Order::Artist => Key::Text(&e.text().artist, &e.text().title),
                Order::Stars => Key::Value(most(song, &|i| {
                    library[i]
                        .meta
                        .level
                        .map(f64::from)
                        .or(known(i).map(|x| x.stars as f64))
                })),
                Order::Length => Key::Value(most(song, &|i| known(i).map(|x| x.length_ms as f64))),
                Order::Bpm => Key::Value(most(song, &|i| known(i).map(|x| x.bpm as f64))),
                Order::Added => Key::Value(most(song, &|i| Some(library[i].modified as f64))),
                Order::Played => Key::Value(most(song, &|i| {
                    self.played.get(&library[i].path).map(|&t| t as f64)
                })),
            };
            keyed.push((h, key, k));
        }
        keyed.sort_by(|a, b| {
            let by_key = match (&a.1, &b.1) {
                (Key::Text(x0, x1), Key::Text(y0, y1)) => {
                    let o = (x0, x1).cmp(&(y0, y1));
                    if desc { o.reverse() } else { o }
                }
                (Key::Value(x), Key::Value(y)) => match (x.is_nan(), y.is_nan()) {
                    (true, true) => std::cmp::Ordering::Equal,
                    (true, false) => std::cmp::Ordering::Greater,
                    (false, true) => std::cmp::Ordering::Less,
                    _ if desc => y.total_cmp(x),
                    _ => x.total_cmp(y),
                },
                _ => std::cmp::Ordering::Equal,
            };
            a.0.cmp(&b.0).then(by_key).then(a.2.cmp(&b.2))
        });
        let order: Vec<usize> = keyed.into_iter().map(|(_, _, k)| k).collect();
        drop(info);
        let (mut visible, mut values) = (Vec::with_capacity(self.visible.len()), Vec::new());
        for k in order {
            visible.extend_from_slice(&self.visible[cuts[k].clone()]);
            values.extend_from_slice(&self.row_value[cuts[k].clone()]);
        }
        self.visible = visible;
        self.row_value = values;
    }

    fn sort_by_sort(&mut self, library: &[Entry]) {
        if self.sort == SortMode::Artist {
            self.row_value = vec![f64::NAN; self.visible.len()];
            return;
        }
        let needs_info = matches!(
            self.sort,
            SortMode::Difficulty | SortMode::Length | SortMode::Bpm
        );
        let info = needs_info
            .then(|| self.info.as_ref().map(|i| i.lock().unwrap()))
            .flatten();
        let value = |i: usize| -> f64 {
            let info = || info.as_ref().and_then(|v| v.get(i).copied().flatten());
            match self.sort {
                SortMode::Difficulty => match library[i].meta.level {
                    Some(level) => level as f64,
                    None => info().map(|x| x.stars as f64).unwrap_or(f64::NAN),
                },
                SortMode::Length => info().map(|x| x.length_ms as f64).unwrap_or(f64::NAN),
                SortMode::Bpm => info().map(|x| x.bpm as f64).unwrap_or(f64::NAN),
                SortMode::Hp => library[i].meta.hp,
                SortMode::Od => library[i].meta.od,
                SortMode::Status => match self.status_section(&library[i]) {
                    crate::search::UNKNOWN => f64::NAN,
                    c => c as f64,
                },
                SortMode::Played => self
                    .played
                    .get(&library[i].path)
                    .map(|&t| t as f64)
                    .unwrap_or(f64::NAN),
                SortMode::Added => library[i].modified as f64,
                SortMode::Artist | SortMode::Title | SortMode::Folder => 0.0,
            }
        };
        let mut folder_ids: std::collections::HashMap<(&std::ffi::OsStr, i64), usize> =
            std::collections::HashMap::new();
        let split = self.split_difficulties();
        let folder = |i: usize| {
            if split {
                return (library[i].path.as_os_str(), 0);
            }
            let stars = if self.sort == SortMode::Difficulty {
                star_heading(value(i))
            } else {
                0
            };
            (library[i].set_key().as_os_str(), stars)
        };
        let mut set_value: Vec<f64> = Vec::new();
        let mut keyed = Vec::with_capacity(self.visible.len());
        for &i in &self.visible {
            let n = folder_ids.len();
            let f = *folder_ids.entry(folder(i)).or_insert(n);
            if f == set_value.len() {
                set_value.push(f64::NAN);
            }
            keyed.push((f, i));
            if self.sort != SortMode::Title {
                let v = value(i);
                if v.is_finite() && (set_value[f].is_nan() || set_value[f] < v) {
                    set_value[f] = v;
                }
            }
        }
        let newest_first = matches!(
            self.sort,
            SortMode::Played | SortMode::Added | SortMode::Status
        );
        let title = |i: usize| {
            (
                library[i].text().title.as_str(),
                library[i].text().artist.as_str(),
            )
        };
        if self.sort == SortMode::Folder {
            let mut keys: Vec<Option<FolderKey>> = vec![None; folder_ids.len()];
            for &(f, i) in &keyed {
                keys[f].get_or_insert_with(|| (source_folder(&library[i]), title(i)));
            }
            keyed.sort_by(|a, b| keys[a.0].cmp(&keys[b.0]).then(a.0.cmp(&b.0)));
        } else if self.sort == SortMode::Title {
            let titles: Vec<(&str, &str)> = {
                let mut t = vec![("", ""); folder_ids.len()];
                for &(f, i) in &keyed {
                    if t[f].0.is_empty() {
                        t[f] = title(i);
                    }
                }
                t
            };
            keyed.sort_by(|a, b| titles[a.0].cmp(&titles[b.0]).then(a.0.cmp(&b.0)));
        } else {
            keyed.sort_by(|a, b| {
                let (x, y) = (set_value[a.0], set_value[b.0]);
                let order = match (x.is_nan(), y.is_nan()) {
                    (true, true) => std::cmp::Ordering::Equal,
                    (true, false) => std::cmp::Ordering::Greater,
                    (false, true) => std::cmp::Ordering::Less,
                    _ if newest_first => y.total_cmp(&x),
                    _ => x.total_cmp(&y),
                };
                order.then(a.0.cmp(&b.0))
            });
        }
        self.row_value = keyed
            .iter()
            .map(|&(f, _)| {
                if matches!(self.sort, SortMode::Title | SortMode::Folder) {
                    f64::NAN
                } else {
                    set_value[f]
                }
            })
            .collect();
        self.visible = keyed.into_iter().map(|(_, i)| i).collect();
    }

    pub fn cycle_sort(&mut self, dir: i32, library: &[Entry]) {
        self.set_sort(self.sort.step(dir), library);
    }

    pub fn set_sort(&mut self, sort: SortMode, library: &[Entry]) {
        self.sort = sort;
        self.picker = None;
        self.refilter(library);
    }

    pub fn pick_collection(&mut self, row: usize, library: &[Entry]) {
        self.collection = row.checked_sub(1).filter(|&c| c < self.collections.len());
        self.picker = None;
        self.refilter(library);
    }

    fn regroup(&mut self, library: &[Entry]) {
        // Row indices change meaning: start the list's motion afresh. The card pictures shown
        // are kept (they go by picture, not row): dropped, every card on screen faded its
        // picture in again, a blink across the list whenever it was rebuilt.
        let covers = std::mem::take(&mut self.anim.covers);
        self.anim = ListAnim::default();
        self.anim.covers = covers;
        self.groups.clear();
        self.group_of.clear();
        let each = self.split_difficulties();
        for song in self.cuts(library) {
            self.group_of
                .extend(std::iter::repeat_n(self.groups.len(), song.len()));
            self.groups.push(song);
        }
        self.sections.clear();
        self.section_of.clear();
        if self.open_for != self.sort {
            self.open_for = self.sort;
            self.flipped.clear();
            self.flipped_before_search = self
                .flipped_before_search
                .take()
                .map(|_| Default::default());
            self.cursor_label = None;
            self.auto_open = None;
        }
        self.song_count = if each {
            self.visible
                .iter()
                .map(|&i| library[i].set_key())
                .collect::<std::collections::HashSet<_>>()
                .len()
        } else {
            self.groups.len()
        };
        if !self.headings {
            if !self.groups.is_empty() {
                self.sections.push(Section {
                    label: String::new(),
                    colour: None,
                    groups: 0..self.groups.len(),
                });
            }
            self.section_of = vec![0; self.groups.len()];
            return;
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        for g in 0..self.groups.len() {
            let (label, colour) = self.section_heading(library, self.groups[g].start, now);
            match self.sections.last_mut() {
                Some(last) if last.label == *label => last.groups.end = g + 1,
                _ => self.sections.push(Section {
                    label: label.into_owned(),
                    colour,
                    groups: g..g + 1,
                }),
            }
            self.section_of.push(self.sections.len() - 1);
        }
    }

    fn section_heading(
        &self,
        library: &[Entry],
        row: usize,
        now: u64,
    ) -> (std::borrow::Cow<'static, str>, Option<u32>) {
        use std::borrow::Cow;
        let e = &library[self.visible[row]];
        let v = self.row_value.get(row).copied().unwrap_or(f64::NAN);
        let age = |t: f64| -> Cow<'static, str> {
            let days = now.saturating_sub(t as u64) / 86_400;
            Cow::Borrowed(match days {
                0 => "Today",
                1 => "Yesterday",
                2..=6 => "Last 7 days",
                7..=29 => "Last 30 days",
                30..=179 => "Last 6 months",
                _ => "Older",
            })
        };
        let label = match self.sort {
            SortMode::Artist => initial(&e.meta.artist),
            SortMode::Title => initial(&e.meta.title),
            SortMode::Folder => return (source_folder(e).1, None),
            SortMode::Status => {
                let code = if v.is_nan() {
                    crate::search::UNKNOWN
                } else {
                    v as u8
                };
                let (name, colour) = status_heading(code);
                return (Cow::Borrowed(name), Some(colour));
            }
            _ if v.is_nan() && self.sort == SortMode::Played => Cow::Borrowed("Never played"),
            _ if v.is_nan() => Cow::Borrowed("Not worked out yet"),
            SortMode::Difficulty => match star_heading(v) {
                10 => Cow::Borrowed("10+ stars"),
                n => Cow::Owned(format!("{n}.00 - {n}.99 stars")),
            },
            SortMode::Length => match (v / 60_000.0).floor() as i64 {
                0 => Cow::Borrowed("Under 1 minute"),
                m if m >= 10 => Cow::Borrowed("10+ minutes"),
                m => Cow::Owned(format!("{m} - {} minutes", m + 1)),
            },
            SortMode::Bpm => match v {
                v if v < 60.0 => Cow::Borrowed("Under 60 BPM"),
                v if v >= 300.0 => Cow::Borrowed("300+ BPM"),
                v => Cow::Owned(format!(
                    "{} - {} BPM",
                    (v / 20.0).floor() as i64 * 20,
                    (v / 20.0).floor() as i64 * 20 + 19
                )),
            },
            SortMode::Hp => Cow::Owned(format!("HP {:.0}.0 - {:.0}.9", v.floor(), v.floor())),
            SortMode::Od => Cow::Owned(format!("OD {:.0}.0 - {:.0}.9", v.floor(), v.floor())),
            SortMode::Played | SortMode::Added => age(v),
        };
        (label, None)
    }

    fn cursor_section(&self) -> Option<usize> {
        self.group_of.get(self.cursor).map(|&g| self.section_of[g])
    }

    fn starts_open(&self) -> bool {
        !self.filter.is_empty() || matches!(self.sort, SortMode::Artist | SortMode::Title)
    }

    fn label_open(&self, label: &str) -> bool {
        !self.headings || self.starts_open() != self.flipped.contains(label)
    }

    fn split_difficulties(&self) -> bool {
        !self.headings && self.sort == SortMode::Difficulty
    }

    pub fn set_headings(&mut self, on: bool, library: &[Entry]) {
        if self.headings != on {
            self.headings = on;
            self.refilter(library);
        }
    }

    fn set_open(&mut self, label: &str, open: bool) {
        if open == self.starts_open() {
            self.flipped.remove(label);
        } else {
            self.flipped.insert(label.to_string());
        }
    }

    fn section_open(&self, s: usize) -> bool {
        self.label_open(&self.sections[s].label)
    }

    fn open_cursor_section(&mut self) {
        let Some(s) = self.cursor_section() else {
            return;
        };
        let label = self.sections[s].label.clone();
        if self.cursor_label.as_ref() != Some(&label) {
            self.cursor_label = Some(label.clone());
            if let Some(left) = self.auto_open.take().filter(|left| *left != label) {
                self.set_open(&left, false);
            }
        }
        if self.closed_at != Some(self.cursor) && !self.label_open(&label) {
            self.set_open(&label, true);
            self.auto_open = Some(label);
        }
    }

    fn section_top(&self, s: usize) -> f32 {
        let (song_h, diff_h, section_h) = self.row_heights();
        let open: Vec<bool> = (0..self.sections.len())
            .map(|i| self.section_open(i))
            .collect();
        let cursor_hidden = self.cursor_section().is_some_and(|si| !open[si]);
        let extras = self
            .group_of
            .get(self.cursor)
            .copied()
            .filter(|_| !cursor_hidden)
            .map(|g| (g, self.groups[g].len() as f32 * diff_h))
            .into_iter()
            .collect();
        let layout = ListLayout::new(
            &self.sections,
            &open,
            self.headings,
            (song_h, section_h),
            extras,
        );
        layout.tops.get(s).copied().unwrap_or(0.0)
    }

    pub fn click_section(&mut self, s: usize, library: &[Entry]) {
        let Some(label) = self.sections.get(s).map(|sec| sec.label.clone()) else {
            return;
        };
        let open = !self.label_open(&label);
        let top = (!open).then(|| self.section_top(s));
        let scrolled_past = top.is_some_and(|t| self.anim.scroll > t + 0.5);
        let free = self.free(library, WHEEL_TAU);
        if let Some(t) = top.filter(|_| scrolled_past) {
            free.now = t;
            free.goal = t;
        }
        self.set_open(&label, open);
        if self.auto_open.as_ref() == Some(&label) {
            self.auto_open = None;
        }
        if self.cursor_section() == Some(s) {
            self.closed_at = (!open).then_some(self.cursor);
        }
    }

    fn selected_folder<'a>(&self, library: &'a [Entry]) -> Option<&'a std::path::Path> {
        self.selected().map(|i| library[i].set_key())
    }

    fn free(&mut self, library: &[Entry], tau: f32) -> &mut Glide {
        let song = self.selected_folder(library).map(|p| p.to_path_buf());
        let now = self.anim.scroll;
        let free = self.free.get_or_insert_with(|| FreeScroll {
            glide: Glide::at(now),
            tau,
            song,
        });
        free.tau = tau;
        &mut free.glide
    }

    fn frame_top(&self) -> f32 {
        let top = if self.legacy {
            LIST_TOP_LEGACY
        } else if self.classic {
            LIST_TOP_CLASSIC
        } else {
            self.search_row() + LIST_TOP - SEARCH_ROW
        };
        top + self.lens_chips_height()
    }

    pub(crate) fn search_row(&self) -> f32 {
        if self.legacy {
            54.0
        } else if self.classic {
            SEARCH_ROW_CLASSIC
        } else {
            SEARCH_ROW * self.height / crate::render::VIRTUAL_HEIGHT
        }
    }

    fn foot(&self) -> f32 {
        self.height - crate::render::VIRTUAL_HEIGHT
    }

    pub(crate) fn list_top(&self) -> f32 {
        if self.source_tabs().is_empty() {
            self.frame_top()
        } else {
            self.frame_top() + self.source_tab_h() + 3.0
        }
    }

    fn column_end(&self) -> f32 {
        if self.legacy {
            LIST_BOTTOM_LEGACY
        } else if self.banner {
            LIST_BOTTOM_BANNER + self.foot()
        } else {
            LIST_BOTTOM + self.foot()
        }
    }

    pub(crate) fn list_bottom(&self) -> f32 {
        let below = if self.back_below() { FOOT_ROW_H } else { 0.0 };
        self.column_end() - below
    }

    pub(crate) fn back_below(&self) -> bool {
        self.in_ui_space() && !crate::mobile::active()
    }

    fn draw_back_below(&self, c: &mut Canvas) {
        if !self.back_below() {
            return;
        }
        let back = if self.to_menu {
            tr!("Menu", "メニュー", "Меню")
        } else {
            tr!("Back", "戻る", "Назад")
        };
        let mid = self.column_end() + 4.0 - FOOT_ROW_H / 2.0;
        let bh = FOOT_ROW_H - 2.0 * FOOT_ROW_INSET;
        let back_w = crate::style::block_button(
            c,
            [24.0 + 6.0, mid],
            &crate::style::BACK,
            back,
            None,
            8.0,
            false,
            Hit::ToMenu,
            bh,
        );
        if self.to_menu {
            let journey_word = tr!("Journey", "ジャーニー", "Journey");
            let jx = 24.0 + back_w + 8.0;
            crate::style::block_button(
                c,
                [jx + 6.0, mid],
                crate::menu::Item::Journey.icon_art(),
                journey_word,
                None,
                8.0,
                false,
                Hit::JourneyButton,
                bh,
            );
        }
    }

    pub fn frame_span(&self) -> [f32; 2] {
        [self.frame_top() - 4.0, self.column_end() + 4.0]
    }

    pub fn scroll_by(&mut self, notches: i32, library: &[Entry]) {
        let max = self.scroll_max;
        let tau = if self.classic {
            WHEEL_TAU_CLASSIC
        } else {
            WHEEL_TAU
        };
        let glide = self.free(library, tau);
        let goal = glide.goal + notches as f32 * WHEEL_STEP;
        let past = goal - goal.clamp(0.0, max);
        if past != 0.0 && crate::render::animations() && (glide.now - glide.goal).abs() < 1.0 {
            glide.now += past.signum() * WHEEL_END_BUMP;
        }
        glide.goal = goal.clamp(0.0, max);
    }

    pub fn follow_selection(&mut self) {
        if self.free.take().is_some() {
            let a = &mut self.anim;
            (a.scroll_from, a.outline_from, a.open_from, a.closing_from) =
                (a.scroll, a.outline, a.open_now, a.closing_now);
            a.last_start = a.start;
            a.start = Some(crate::render::frame_now());
            a.ms = 0.0;
        }
    }

    fn listed_groups(&self) -> Vec<usize> {
        let open: Vec<bool> = (0..self.sections.len())
            .map(|s| self.section_open(s))
            .collect();
        (0..self.groups.len())
            .filter(|&g| open[self.section_of[g]])
            .collect()
    }

    fn cursor_group(&self) -> Option<std::ops::Range<usize>> {
        self.group_of
            .get(self.cursor)
            .map(|&g| self.groups[g].clone())
    }

    pub fn select_path(&mut self, library: &[Entry], path: &std::path::Path) {
        if let Some(pos) = self.visible.iter().position(|&i| library[i].path == path) {
            self.cursor = pos;
        }
    }

    fn view(&self) -> View {
        (
            self.filter.clone(),
            self.collection,
            self.show_converts,
            self.tabs.source,
            self.tabs.filters,
        )
    }

    pub fn pin(&mut self, library: &[Entry], maps: Vec<std::path::PathBuf>) {
        if self.pinned_view != self.view() {
            self.pinned.clear();
            self.pinned_view = self.view();
        }
        self.pinned.extend(maps);
        self.refilter(library);
    }

    pub fn reveal(&mut self, library: &[Entry], maps: Vec<std::path::PathBuf>) {
        self.pin(library, maps.clone());
        if let Some(path) = maps
            .iter()
            .find(|p| self.visible.iter().any(|&i| library[i].path == **p))
        {
            self.select_path(library, path);
            self.open_cursor_section();
        }
    }

    pub fn key(&mut self, key: KeyCode, library: &[Entry]) -> SelectAction {
        let n = self.visible.len();
        if !matches!(key, KeyCode::Tab | KeyCode::F1) {
            self.follow_selection();
        }
        match key {
            KeyCode::ArrowDown => self.step(1, library),
            KeyCode::ArrowUp => self.step(-1, library),
            KeyCode::PageDown => self.jump_songs(5, library),
            KeyCode::PageUp => self.jump_songs(-5, library),
            KeyCode::Home | KeyCode::End => {
                let listed = self.listed_groups();
                if let Some(&g) = if key == KeyCode::Home {
                    listed.first()
                } else {
                    listed.last()
                } {
                    self.enter_song(self.groups[g].start, library);
                }
            }
            KeyCode::ArrowRight | KeyCode::ArrowLeft if self.split_difficulties() => {
                self.move_songs(
                    if key == KeyCode::ArrowRight { 1 } else { -1 },
                    library,
                    true,
                );
            }
            KeyCode::ArrowRight | KeyCode::ArrowLeft => {
                if let Some(&cur) = self.visible.get(self.cursor) {
                    let dir = library[cur].set_key();
                    let fwd = key == KeyCode::ArrowRight;
                    let mut i = self.cursor;
                    loop {
                        if fwd {
                            if i + 1 >= n {
                                break;
                            }
                            i += 1
                        } else {
                            if i == 0 {
                                break;
                            }
                            i -= 1
                        }
                        if library[self.visible[i]].set_key() != dir {
                            break;
                        }
                    }
                    if !fwd {
                        let d = library[self.visible[i]].set_key();
                        while i > 0 && library[self.visible[i - 1]].set_key() == d {
                            i -= 1;
                        }
                    }
                    self.enter_song(i, library);
                }
            }
            KeyCode::Enter | KeyCode::NumpadEnter => {
                if let Some(&i) = self.visible.get(self.cursor) {
                    self.searching = false;
                    return SelectAction::Play(i);
                }
            }
            KeyCode::Tab => return SelectAction::Settings,
            KeyCode::F1 => return SelectAction::Mods,
            KeyCode::Backspace => {
                self.filter.pop();
                self.refilter(library);
            }
            KeyCode::Escape if self.searching => self.searching = false,
            KeyCode::Escape => {
                if self.filter.is_empty() {
                    return SelectAction::Quit;
                }
                self.filter.clear();
                self.refilter(library);
            }
            _ => {}
        }
        SelectAction::None
    }

    pub fn step(&mut self, n: i32, library: &[Entry]) {
        for _ in 0..n.unsigned_abs() {
            let Some(g) = self.cursor_group() else { return };
            let next = self.cursor as i64 + n.signum() as i64;
            if (g.start as i64..g.end as i64).contains(&next) {
                self.cursor = next as usize;
            } else {
                self.move_songs(n.signum(), library, true);
            }
        }
    }

    pub fn jump_songs(&mut self, n: i32, library: &[Entry]) {
        self.move_songs(n, library, false);
    }

    fn move_songs(&mut self, n: i32, library: &[Entry], open_next: bool) {
        let Some(&g) = self.group_of.get(self.cursor) else {
            return;
        };
        let listed = self.listed_groups();
        let pos = listed.partition_point(|&k| k < g);
        let base = match listed.get(pos) {
            Some(&k) if k == g => pos as i64,
            _ if n > 0 => pos as i64 - 1,
            _ => pos as i64,
        };
        let idx = base + n as i64;
        let target = if (0..listed.len() as i64).contains(&idx) {
            listed[idx as usize]
        } else if open_next && n.abs() == 1 {
            let edge = if n > 0 {
                listed.last().copied().unwrap_or(g) as i64 + 1
            } else {
                listed.first().copied().unwrap_or(g) as i64 - 1
            };
            if !(0..self.groups.len() as i64).contains(&edge) {
                return;
            }
            edge as usize
        } else {
            match listed.get(idx.clamp(0, listed.len() as i64 - 1) as usize) {
                Some(&k) => k,
                None => return,
            }
        };
        if target != g {
            self.enter_song(self.groups[target].start, library);
        }
    }

    pub fn type_text(&mut self, text: &str, library: &[Entry]) {
        if !self.searching {
            return;
        }
        self.follow_selection();
        let mut changed = false;
        for ch in text.chars().filter(|c| !c.is_control()) {
            self.filter.push(ch);
            changed = true;
        }
        if changed {
            self.refilter(library);
        }
    }

    pub fn is_song_start(&self, row: usize) -> bool {
        self.group_of
            .get(row)
            .is_some_and(|&g| self.groups[g].start == row)
    }

    pub fn in_open_song(&self, row: usize) -> bool {
        self.group_of.get(row).is_some() && self.group_of.get(row) == self.group_of.get(self.cursor)
    }

    #[cfg(test)]
    pub fn visible_index(&self, row: usize) -> usize {
        self.visible[row]
    }

    pub fn song_groups(&self) -> &[std::ops::Range<usize>] {
        &self.groups
    }

    pub fn rows(&self) -> &[usize] {
        &self.visible
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn set_cursor(&mut self, row: usize) {
        if row < self.visible.len() {
            self.cursor = row;
            self.open_cursor_section();
        }
    }

    pub fn selected(&self) -> Option<usize> {
        self.visible.get(self.cursor).copied()
    }

    pub fn list_width(screen_w: f32, share: f32) -> f32 {
        Self::list_width_in(screen_w, share, false)
    }

    fn list_width_in(screen_w: f32, share: f32, ui: bool) -> f32 {
        match Self::share_range_in(screen_w, ui) {
            Some((min, max)) if ui => (screen_w * share.clamp(min, max)).min(LIST_MAX_UI),
            Some((min, max)) => screen_w * share.clamp(min, max),
            None => (screen_w * LIST_SHARE.2).max(300.0).min(screen_w - 48.0),
        }
    }

    pub(crate) fn in_ui_space(&self) -> bool {
        !self.legacy && !self.classic && self.height != crate::render::VIRTUAL_HEIGHT
    }

    pub(crate) fn row_heights(&self) -> (f32, f32, f32) {
        if self.in_ui_space() {
            (SONG_ROW_H_UI, DIFF_ROW_H_UI, SECTION_ROW_H_UI)
        } else {
            (SONG_ROW_H, DIFF_ROW_H, SECTION_ROW_H)
        }
    }

    pub fn flying(&self) -> bool {
        self.flying
    }

    pub fn list_w(&self, screen_w: f32) -> f32 {
        Self::list_width_in(screen_w, self.list_share, self.in_ui_space())
    }

    pub fn share_range_here(&self, screen_w: f32) -> Option<(f32, f32)> {
        Self::share_range_in(screen_w, self.in_ui_space())
    }

    pub fn panel_width(screen_w: f32, share: f32) -> f32 {
        screen_w - 24.0 - Self::list_width(screen_w, share) - 12.0 - 24.0
    }

    fn share_range_in(screen_w: f32, ui: bool) -> Option<(f32, f32)> {
        let (list_min, panel_min) = if ui {
            (LIST_MIN_UI, PANEL_MIN_UI)
        } else {
            (LIST_MIN, PANEL_MIN)
        };
        let w = screen_w.max(1.0);
        let (min, max) = (
            LIST_SHARE.0.max(list_min / w),
            LIST_SHARE.1.min((w - 60.0 - panel_min) / w),
        );
        (min <= max).then_some((min, max))
    }

    pub fn random(&mut self, library: &[Entry]) {
        let groups = &self.groups;
        if groups.len() < 2 {
            return;
        }
        let current = self.group_of.get(self.cursor).copied();
        let offset = current.map(|g| self.cursor - groups[g].start).unwrap_or(0);
        // xorshift64*: plenty for picking songs, no dependency.
        self.rng ^= self.rng >> 12;
        self.rng ^= self.rng << 25;
        self.rng ^= self.rng >> 27;
        let r = self.rng.wrapping_mul(0x2545_f491_4f6c_dd1d);
        let mut pick = (r % groups.len() as u64) as usize;
        if Some(pick) == current {
            pick = (pick + 1) % groups.len();
        }
        if let Some(&here) = self.visible.get(self.cursor) {
            self.random_history.push(here);
        }
        let _ = offset;
        let start = groups[pick].start;
        self.enter_song(start, library);
    }

    pub(crate) fn random_clear(&mut self, library: &[Entry], failed: bool) -> bool {
        let mut choices: Vec<usize> = self
            .visible
            .iter()
            .enumerate()
            .filter_map(|(row, &i)| {
                let lamp = self.clears.get(library[i].hash());
                (lamp == failed.then_some(crate::clears::Lamp::Failed)).then_some(row)
            })
            .collect();
        if choices.is_empty() {
            return false;
        }
        if choices.len() > 1 {
            choices.retain(|&row| row != self.cursor);
        }
        self.rng ^= self.rng >> 12;
        self.rng ^= self.rng << 25;
        self.rng ^= self.rng >> 27;
        let pick = (self.rng.wrapping_mul(0x2545_f491_4f6c_dd1d) % choices.len() as u64) as usize;
        if let Some(&here) = self.visible.get(self.cursor) {
            self.random_history.push(here);
        }
        self.hardest_pending = None;
        self.set_cursor(choices[pick]);
        self.open_cursor_section();
        self.remember_selection(library);
        self.follow_selection();
        true
    }

    pub fn enter_song(&mut self, row: usize, library: &[Entry]) {
        let Some(&g) = self.group_of.get(row) else {
            return;
        };
        let g = self.groups[g].clone();
        let song = library[self.visible[g.start]].set_key();
        let remembered = self
            .remembered
            .get(song)
            .copied()
            .and_then(|i| self.visible[g.clone()].iter().position(|&v| v == i));
        match remembered {
            Some(pos) => {
                self.cursor = g.start + pos;
                self.hardest_pending = None;
            }
            None => {
                self.cursor = g.end - 1;
                self.hardest_pending = Some(g.start);
            }
        }
        self.open_cursor_section();
    }

    pub fn drag_to(&mut self, dy: f32, now: std::time::Instant) {
        let a = &self.anim;
        let d = self.drag.get_or_insert_with(|| ListDrag {
            scroll: a.scroll,
            now: a.scroll,
            samples: Default::default(),
        });
        d.now = d.scroll - dy;
        d.samples.push_back((now, d.now));
        while d
            .samples
            .front()
            .is_some_and(|(t, _)| now.duration_since(*t).as_millis() > 100)
        {
            d.samples.pop_front();
        }
    }

    pub fn cancel_drag(&mut self) {
        self.drag = None;
    }

    pub fn drag_end(&mut self, library: &[Entry], now: std::time::Instant) {
        let Some(d) = self.drag.take() else { return };
        let velocity = match (d.samples.front(), d.samples.back()) {
            (Some(&(t0, s0)), Some(&(t1, s1))) if t1 > t0 => {
                (s1 - s0) / t1.duration_since(t0).as_secs_f32() / 1000.0
            }
            _ => 0.0,
        };
        let still = d
            .samples
            .back()
            .is_none_or(|(t, _)| now.saturating_duration_since(*t).as_millis() > 60);
        let throw = if still {
            0.0
        } else {
            (velocity * 250.0).clamp(-3000.0, 3000.0)
        };
        let shown = self.anim.scroll;
        let glide = self.free(library, THROW_TAU);
        *glide = Glide {
            now: shown,
            goal: d.now + throw,
        };
    }

    pub fn current_song(&self) -> Option<usize> {
        self.group_of.get(self.cursor).copied()
    }

    pub fn go_to_song(&mut self, g: i64, library: &[Entry]) {
        if self.groups.is_empty() {
            return;
        }
        let g = g.clamp(0, self.groups.len() as i64 - 1) as usize;
        if self.group_of.get(self.cursor) != Some(&g) {
            self.enter_song(self.groups[g].start, library);
        }
    }

    pub fn menu_map(&self) -> Option<usize> {
        self.visible.get(self.menu.as_ref()?.row).copied()
    }

    pub fn is_liked(&self, e: &Entry) -> bool {
        self.favourites.contains(&crate::playlist::favourite_key(e))
    }

    pub fn toggle_like(&mut self, e: &Entry) -> bool {
        let key = crate::playlist::favourite_key(e);
        let liked = !self.favourites.remove(&key);
        if liked {
            self.favourites.insert(key);
        }
        crate::playlist::save_favourites(&self.favourites);
        liked
    }

    pub fn row_map(&self, row: usize) -> Option<usize> {
        self.visible.get(row).copied()
    }

    pub fn map_skin_off(&self, dir: &std::path::Path) -> bool {
        !self.map_skins_off.is_empty()
            && folder_name(dir).is_some_and(|n| self.map_skins_off.contains(&n))
    }

    pub fn toggle_map_skin(&mut self, entry: &Entry) -> bool {
        let Some(name) = entry.path.parent().and_then(folder_name) else {
            return false;
        };
        let off = self.map_skins_off.insert(name.clone());
        if !off {
            self.map_skins_off.remove(&name);
        }
        crate::config::save_map_skins_off(&self.map_skins_off);
        off
    }

    pub fn menu_items(&self, library: &[Entry]) -> Vec<MenuItem> {
        let Some(m) = &self.menu else {
            return Vec::new();
        };
        let Some(&i) = self.visible.get(m.row) else {
            return Vec::new();
        };
        let e = &library[i];
        let mut items = Vec::new();
        let mut add = |label: String, scope, on, part, action| {
            items.push(MenuItem {
                label,
                scope,
                on,
                part,
                action,
            })
        };
        let (own, online, delete) = (MenuPart::Own, MenuPart::Online, MenuPart::Delete);
        let (one, set) = (Some(MenuScope::Difficulty), Some(MenuScope::Set));
        let liked = self.is_liked(e);
        add(
            if liked { "Unlike" } else { "Like" }.into(),
            None,
            false,
            own,
            MenuAction::Like,
        );
        if !m.header {
            add("Edit".into(), None, false, own, MenuAction::Edit);
            add(
                "New difficulty from this".into(),
                None,
                false,
                own,
                MenuAction::NewDifficulty,
            );
            add(
                "Collect".into(),
                one,
                false,
                own,
                MenuAction::Collect(false),
            );
        }
        add("Collect".into(), set, false, own, MenuAction::Collect(true));
        if e.set_id().is_some() || self.custom_id(e).is_some() {
            let label = match self.update_of(e) {
                Some(SetUpdate::Updating) => "Updating...",
                Some(SetUpdate::Available) => "Update",
                _ => "Download again",
            };
            add(label.into(), None, false, own, MenuAction::UpdateSong);
        }
        if let Some(version) = m.previous {
            let label = match version {
                0 => tr!(
                    "Previous version",
                    "前のバージョンに戻す",
                    "Вернуть прошлую версию"
                )
                .to_string(),
                v => tr!(
                    "Previous version (v{v})",
                    "前のバージョン (v{v}) に戻す",
                    "Прошлая версия (v{v})"; [] [v]
                ),
            };
            add(label, None, false, own, MenuAction::PreviousVersion);
        }
        if m.skin {
            let off = e.path.parent().is_some_and(|d| self.map_skin_off(d));
            let label = if off {
                tr!(
                    "Use this map's skin",
                    "この譜面のスキンを使う",
                    "Включить скин карты"
                )
            } else {
                tr!(
                    "Turn off this map's skin",
                    "この譜面のスキンをオフ",
                    "Выключить скин карты"
                )
            };
            add(label.to_string(), None, false, own, MenuAction::MapSkin);
        }
        if let Some(id) = e.set_id().filter(|_| self.nominator) {
            let versions = self.server_loved.get(&id);
            let whole = versions.is_some_and(|v| v.is_empty());
            if !m.header && !whole {
                let on = versions.is_some_and(|v| covers(v, &e.meta.version));
                add(
                    "Love".into(),
                    one,
                    on,
                    online,
                    MenuAction::Love(id, !on, true),
                );
            }
            add(
                "Love".into(),
                set,
                whole,
                online,
                MenuAction::Love(id, !whole, false),
            );
        }
        if self.admin {
            if let Some(id) = self.custom_id(e) {
                let on = self.server_epic.custom.contains(&id);
                add("EPIC".into(), set, on, online, MenuAction::Epic(!on, false));
            } else if let Some(id) = e.set_id() {
                let versions = self.server_epic.sets.get(&id);
                let whole = versions.is_some_and(|v| v.is_empty());
                if !m.header && !whole {
                    let on = versions.is_some_and(|v| covers(v, &e.meta.version));
                    add("EPIC".into(), one, on, online, MenuAction::Epic(!on, true));
                }
                add(
                    "EPIC".into(),
                    set,
                    whole,
                    online,
                    MenuAction::Epic(!whole, false),
                );
            }
        }
        let label = tr!("Delete", "削除", "Удалить").to_string();
        if !m.header && !e.is_tja() {
            add(
                label.clone(),
                one,
                false,
                delete,
                MenuAction::DeleteDifficulty,
            );
        }
        add(label, set, false, delete, MenuAction::DeleteSet);
        items
    }

    pub fn epic_target(&self, library: &[Entry], one: bool) -> Option<crate::online::EpicMap> {
        let e = &library[self.menu_map()?];
        if let Some(id) = self.custom_id(e) {
            return Some(crate::online::EpicMap::Custom(id));
        }
        Some(crate::online::EpicMap::Set {
            set: e.set_id()?,
            version: one.then(|| e.meta.version.clone()),
        })
    }

    pub fn forget_maps(&mut self, paths: &[std::path::PathBuf], library: &[Entry]) {
        let place = self.current_song();
        let current = self.visible.get(self.cursor).copied();
        self.gone.extend(paths.iter().cloned());
        for p in paths {
            self.pinned.remove(p);
            self.edited.remove(p);
            self.played.remove(p);
        }
        let stay = current
            .filter(|&c| !self.gone.contains(&library[c].path))
            .or_else(|| {
                let g = self.current_song()?;
                self.groups[g]
                    .clone()
                    .map(|r| self.visible[r])
                    .rev()
                    .find(|&v| !self.gone.contains(&library[v].path))
            });
        self.refilter(library);
        match stay.and_then(|v| self.visible.iter().position(|&x| x == v)) {
            Some(pos) => self.cursor = pos,
            None => {
                if let Some(g) = place {
                    self.go_to_song(g as i64, library);
                }
            }
        }
        self.open_cursor_section();
    }

    pub fn scroll_to(&mut self, y: f32, library: &[Entry]) {
        let top = self.list_top();
        let (track, thumb) = (self.list_bottom() - top, self.thumb);
        let frac = ((y - top - thumb / 2.0) / (track - thumb).max(1.0)).clamp(0.0, 1.0);
        let max = self.scroll_max;
        self.free(library, SCRUB_TAU).goal = frac * max;
    }

    pub fn random_back(&mut self) {
        while let Some(prev) = self.random_history.pop() {
            if let Some(pos) = self.visible.iter().position(|&v| v == prev) {
                self.cursor = pos;
                return;
            }
        }
    }

    pub fn sort_selected_set(&mut self, library: &[Entry], stars: &dyn Fn(usize) -> Option<f32>) {
        let Some(g) = self.cursor_group() else { return };
        let Some(keys) = self.visible[g.clone()]
            .iter()
            .map(|&i| stars(i))
            .collect::<Option<Vec<f32>>>()
        else {
            return;
        };
        if keys.windows(2).all(|w| w[0] <= w[1]) {
            return;
        }
        let current = self.visible[self.cursor];
        let to_last = self.hardest_pending == Some(g.start) && self.cursor == g.end - 1;
        let mut set: Vec<(f32, usize)> = keys
            .into_iter()
            .zip(self.visible[g.clone()].iter().copied())
            .collect();
        set.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (slot, (_, i)) in g.clone().zip(set) {
            self.visible[slot] = i;
        }
        if to_last
            && library[self.visible[g.end - 1]].meta.audio_file == library[current].meta.audio_file
        {
            self.cursor = g.end - 1;
        } else if let Some(pos) = self.visible[g.clone()].iter().position(|&v| v == current) {
            self.cursor = g.start + pos;
        }
        self.hardest_pending = None;
    }

    pub fn selected_set(&self) -> Vec<usize> {
        self.cursor_group()
            .map(|g| self.visible[g].to_vec())
            .unwrap_or_default()
    }

    pub fn remember_selection(&mut self, library: &[Entry]) {
        if let Some(&i) = self.visible.get(self.cursor) {
            let song = library[i].set_key();
            if self.remembered.get(song) != Some(&i) {
                self.remembered.insert(song.to_path_buf(), i);
            }
        }
    }

    pub fn draw(
        &mut self,
        c: &mut Canvas,
        library: &[Entry],
        dt_ms: f64,
        status: &str,
        stars: &dyn Fn(usize) -> Option<f32>,
        grade: &dyn Fn(&Entry) -> Option<&'static str>,
    ) {
        self.open_cursor_section();
        self.height = c.height;
        self.draw_back_below(c);
        let w = c.width;
        let mode = if self.show_converts {
            "taiko + converts"
        } else {
            "taiko only"
        };
        let groups = &self.groups;
        let summary = format!(
            "{} songs, {} maps  |  {mode}{}",
            self.song_count,
            self.visible.len(),
            self.rate_label
        );
        let lw = self.list_w(w);
        let legacy = self.legacy;
        let row = self.search_row();
        let blocks = !self.classic;
        let mut left = 24.0;
        if legacy {
            crate::settings::tab_bar(c, 0, &summary);
        } else {
            if !self.covered && self.classic {
                let (top, bottom) = (row - 6.0, self.frame_top() - 4.0);
                let rect = [20.0, top, lw + 8.0, bottom - top];
                crate::style::surface(
                    c,
                    rect,
                    crate::style::radius::PANEL,
                    crate::style::Surface::Raised,
                );
            }
            let back = if self.to_menu {
                tr!("Menu", "メニュー", "Меню")
            } else {
                tr!("Back", "戻る", "Назад")
            };
            if self.back_below() {
            } else if self.covered {
                left += 8.0;
                left += crate::style::icon_button_width(back, None, 8.0) + 6.0;
            } else {
                left += 8.0;
                let at = [left, row + 12.0];
                let (icon, hit) = (&crate::style::BACK, Hit::ToMenu);
                let bw = if blocks {
                    crate::style::block_button(
                        c,
                        at,
                        icon,
                        back,
                        None,
                        8.0,
                        false,
                        hit,
                        crate::style::BLOCK_H,
                    )
                } else {
                    crate::style::icon_button(c, at, icon, back, None, 8.0, false, hit)
                };
                left += bw + 6.0;
            }
            let (x, right) = (24.0 + lw + 12.0, w - 24.0);
            if self.show_info && right - x > 60.0 {
                let text = Canvas::fit(6.0, right - x - 16.0, &summary);
                let chip = [x, row + 4.0, Canvas::text_width(6.0, &text) + 16.0, 16.0];
                crate::style::surface(
                    c,
                    chip,
                    crate::style::radius::CARD,
                    crate::style::Surface::Raised,
                );
                c.text(
                    x + 8.0,
                    row + 12.0 - Canvas::text_height(6.0) / 2.0,
                    6.0,
                    rgba(crate::style::ink::CAPTION, 1.0),
                    &text,
                );
            }
        }
        const SEARCH_MIN: f32 = 140.0;
        let mods = if self.mods_label.is_empty() {
            vec!["Mods".to_string()]
        } else {
            vec![
                format!("Mods: {}", self.mods_label),
                format!("Mods ({})", self.mods_label.len() / 2),
            ]
        };
        let sort = self.sort.label();
        let then = match self.tabs.order {
            Order::Sort => String::new(),
            o => format!(", {}", o.label()),
        };
        let filters = self.tabs.active(self.shown_source()).tokens().len();
        let more = if filters > 0 {
            format!(" +{filters}")
        } else {
            String::new()
        };
        let sort_labels = if legacy {
            vec![
                tr!("Sort: {sort}{then}{more}", "並び替え: {sort}{then}{more}", "Сортировка: {sort}{then}{more}"; [] [sort, then, more]),
                format!("{sort}{more}"),
            ]
        } else {
            vec![format!("{sort}{then}{more}"), format!("{sort}{more}")]
        };
        let mut buttons = vec![(
            sort_labels,
            Hit::SortList,
            filters > 0 || self.lens_ui.is_some(),
            (&crate::style::SORT, tr!("SORT", "ソート", "СОРТ")),
        )];
        if legacy {
            buttons.insert(
                0,
                (
                    mods.clone(),
                    Hit::ModsButton,
                    !self.mods_label.is_empty(),
                    (&crate::style::SPARK, ""),
                ),
            );
        }
        let collection = self
            .collection
            .and_then(|i| self.collections.get(i))
            .map(|c| c.name.as_str());
        let all = tr!("All songs", "全曲", "Все песни");
        let label = collection.unwrap_or(all);
        let name = tr!("Collections", "コレクション", "Коллекции");
        let labels = match (legacy, collection) {
            (true, Some(name)) => vec![
                tr!("Collection: {name}", "コレクション: {name}", "Коллекция: {name}"; [] [name]),
                name.to_string(),
            ],
            (true, None) => vec![name.to_string()],
            (false, _) => vec![label.to_string()],
        };
        buttons.push((
            labels,
            Hit::CollectionPick,
            self.collection.is_some(),
            (
                &crate::style::FOLDER,
                tr!("COLLECTION", "コレクション", "КОЛЛЕКЦИЯ"),
            ),
        ));
        if self.clear_lamps {
            buttons.push((
                vec![tr!("Progress", "進捗", "Прогресс").to_string()],
                Hit::ClearProgress,
                self.clears_open,
                (&crate::style::PROGRESS, ""),
            ));
        }
        let width = |label: &str, caption: &str| {
            if legacy {
                Canvas::text_width(7.0, label) + 20.0
            } else {
                crate::style::icon_button_width(label, Some(caption), 7.0)
            }
        };
        let budget = lw - (left - 24.0) - SEARCH_MIN - 6.0 * buttons.len() as f32;
        let mut pick = vec![0; buttons.len()];
        loop {
            let widths: Vec<f32> = buttons
                .iter()
                .zip(&pick)
                .map(|((labels, .., (_, cap)), &k)| width(&labels[k], cap))
                .collect();
            if widths.iter().sum::<f32>() <= budget {
                break;
            }
            let shorter = (0..buttons.len())
                .filter(|&i| pick[i] + 1 < buttons[i].0.len())
                .max_by(|&a, &b| widths[a].total_cmp(&widths[b]));
            let Some(i) = shorter else { break };
            pick[i] += 1;
        }
        let labels: Vec<&str> = buttons
            .iter()
            .zip(&pick)
            .map(|((labels, ..), &k)| labels[k].as_str())
            .collect();
        let natural: Vec<f32> = labels
            .iter()
            .zip(&buttons)
            .map(|(l, (.., (_, cap)))| width(l, cap))
            .collect();
        let cap = shared_cap(&natural, budget);
        let mut bx = 24.0 + lw - if legacy { 0.0 } else { 6.0 };
        for ((label, (_, hit, accent, (icon, caption))), nw) in
            labels.iter().zip(&buttons).zip(natural)
        {
            let bw = nw.min(cap);
            bx -= bw;
            if legacy {
                c.button(bx, row + 2.0, bw, 20.0, label, 7.0, *hit, *accent);
            } else {
                let room = bw - crate::style::icon_button_width("", None, 7.0);
                let label = Canvas::fit(7.0, room, label);
                let caption = Canvas::fit(5.0, room, caption);
                let at = [bx + 6.0, row + 12.0];
                if blocks {
                    let h = crate::style::BLOCK_H;
                    crate::style::block_button(
                        c,
                        at,
                        icon,
                        &label,
                        Some(&caption),
                        7.0,
                        *accent,
                        *hit,
                        h,
                    );
                } else {
                    crate::style::icon_button(
                        c,
                        at,
                        icon,
                        &label,
                        Some(&caption),
                        7.0,
                        *accent,
                        *hit,
                    );
                }
            }
            bx -= 6.0;
        }
        let search_w = bx - left;
        let edge = if self.searching {
            rgba(crate::render::accent(), 1.0)
        } else {
            rgba(0x3a3a4e, 1.0)
        };
        if legacy {
            c.round_rect(
                [left, row],
                [search_w, 24.0],
                6.0,
                rgba(0x23232f, 0.9),
                edge,
                1.0,
            );
        } else {
            let field = [left, row, search_w, 24.0];
            crate::style::surface(
                c,
                field,
                crate::style::radius::CONTROL,
                crate::style::Surface::Lifted,
            );
            if self.searching {
                c.rect(
                    left + 6.0,
                    row + 21.0,
                    (search_w - 12.0).max(0.0),
                    1.5,
                    edge,
                );
            }
        }
        let glass = if legacy { 0.0 } else { 14.0 };
        if !legacy {
            crate::style::icon(
                c,
                &crate::style::SEARCH,
                [left + 12.0, row + 12.0],
                10.0,
                crate::style::ink::CAPTION,
                1.0,
            );
        }
        let left = left + glass;
        let search_w = search_w - glass;
        let text_x = left + 10.0;
        let room = search_w - 20.0;
        let caret = "";
        let hint_size = if legacy { 10.0 } else { 8.0 };
        let mut room = room;
        if !legacy && self.filter.is_empty() && !self.searching {
            let key = "ctrl+f";
            let kw = Canvas::text_width(5.0, key) + 8.0;
            if room - kw - 8.0 >= Canvas::text_width(hint_size, "search...") {
                let kx = left + search_w - 6.0 - kw;
                c.text(
                    kx + 4.0,
                    Canvas::text_y_mid(row + 12.0, 5.0),
                    5.0,
                    rgba(crate::style::ink::CAPTION, 1.0),
                    key,
                );
                room -= kw + 8.0;
            }
        }
        let (search, search_col) = if self.filter.is_empty() {
            let (long, short) = if self.searching {
                ("type to search...", "search...")
            } else if legacy {
                ("click to search (ctrl+f)...", "search...")
            } else {
                ("click to search...", "search...")
            };
            let hint = if Canvas::text_width(hint_size, long) <= room {
                long
            } else {
                short
            };
            let quiet = if legacy {
                0x6f6f86
            } else {
                crate::style::ink::CAPTION
            };
            (
                Canvas::fit(hint_size, room, &format!("{hint}{caret}")),
                quiet,
            )
        } else {
            let full = format!("search: {}{caret}", self.filter);
            let text = if Canvas::text_width(10.0, &full) <= room {
                full
            } else {
                Canvas::fit_end(10.0, room, &format!("{}{caret}", self.filter))
            };
            (text, 0xffffff)
        };
        if self.searching {
            c.input(
                crate::text_input::Field::SongSearch,
                [text_x, row + 7.0, room, 12.0],
                10.0,
                &self.filter,
                "type to search...",
                rgba(0xffffff, 1.0),
                false,
                true,
            );
        } else if self.filter.is_empty() {
            let y = Canvas::text_y_mid(row + 12.0, hint_size);
            c.text(text_x, y, hint_size, rgba(search_col, 1.0), &search);
        } else {
            c.text(text_x, row + 7.0, 10.0, rgba(search_col, 1.0), &search);
        }
        c.hit(left - glass, row, search_w + glass, 24.0, Hit::TextField);
        self.draw_tokens(c, 24.0, row + 28.0, lw);

        if let Some(n) = self.scanning {
            c.text_centered(
                24.0 + lw / 2.0,
                200.0,
                12.0,
                rgba(0xc8c8d8, 1.0),
                "Scanning your Songs folder...",
            );
            c.text_centered(
                24.0 + lw / 2.0,
                222.0,
                10.0,
                rgba(0x8a8aa0, 1.0),
                &n.label(),
            );
        } else if library.is_empty() && !cfg!(target_os = "android") {
            let cx = 24.0 + lw / 2.0;
            c.text_centered(cx, 190.0, 12.0, rgba(0xc8c8d8, 1.0), "No maps found.");
            let hint = "Show taiko.rs where your osu! Songs folder is, or get maps in DOWNLOAD.";
            let size = Canvas::fit_size(10.0, 7.0, lw, hint);
            c.text_centered(
                cx,
                212.0,
                size,
                rgba(0x8a8aa0, 1.0),
                &Canvas::fit(size, lw, hint),
            );
            let label = if self.picking_folder {
                "Choosing in the folder dialog..."
            } else {
                "Choose Songs folder"
            };
            let bw = (Canvas::text_width(9.0, label) + 32.0).min(lw);
            c.button(
                cx - bw / 2.0,
                234.0,
                bw,
                26.0,
                label,
                9.0,
                Hit::SongsFolder,
                true,
            );
            let later = "or press Enter. Change it later in Settings > Library.";
            c.text_centered(
                cx,
                268.0,
                7.0,
                rgba(0x6f6f86, 1.0),
                &Canvas::fit(7.0, lw, later),
            );
        } else if self.visible.is_empty() {
            let narrowed = !self.filter.is_empty()
                || !self.tabs.active(self.shown_source()).is_empty()
                || self.collection.is_some();
            c.text_centered(
                24.0 + lw / 2.0,
                200.0,
                12.0,
                rgba(0xc8c8d8, 1.0),
                if narrowed {
                    "No maps match."
                } else {
                    "No maps found."
                },
            );
            let hint = if narrowed && self.collection.is_some() {
                "Ctrl+Backspace clears the search and filters, Ctrl+L: collections"
            } else if narrowed {
                "Ctrl+Backspace clears the search and filters"
            } else if cfg!(target_os = "android") {
                "Open .osz files with taiko.rs, or get maps in DOWNLOAD"
            } else {
                "Run: taiko-rs <Songs folder | map.osz | map.osu>"
            };
            let size = Canvas::fit_size(10.0, 7.0, lw, hint);
            c.text_centered(
                24.0 + lw / 2.0,
                222.0,
                size,
                rgba(0x8a8aa0, 1.0),
                &Canvas::fit(size, lw, hint),
            );
        }

        let (song_h, diff_h, section_h) = self.row_heights();
        let (sk, dk, hk) = (
            song_h / SONG_ROW_H,
            diff_h / DIFF_ROW_H,
            section_h / SECTION_ROW_H,
        );
        enum Row {
            Section(usize),
            Song(std::ops::Range<usize>),
            Diff(usize),
        }
        let _ = dt_ms;
        let (top, bottom) = (self.list_top(), self.list_bottom());
        let view = bottom - top;
        let open_start = self.group_of.get(self.cursor).map(|&g| groups[g].start);
        let section_open: Vec<bool> = (0..self.sections.len())
            .map(|s| self.section_open(s))
            .collect();
        let cursor_section = self.cursor_section();
        let cursor_hidden = cursor_section.is_some_and(|si| !section_open[si]);
        let cursor_group = self.group_of.get(self.cursor).copied();
        let final_layout = ListLayout::new(
            &self.sections,
            &section_open,
            self.headings,
            (song_h, section_h),
            cursor_group
                .filter(|_| !cursor_hidden)
                .map(|g| (g, groups[g].len() as f32 * diff_h))
                .into_iter()
                .collect(),
        );
        let final_y = final_layout.total;
        let final_cursor = match (cursor_section, cursor_group) {
            (Some(si), _) if !section_open[si] => final_layout.tops[si],
            (Some(si), Some(g)) => {
                final_layout.song_y(si, g)
                    + song_h
                    + (self.cursor - groups[g].start) as f32 * diff_h
            }
            _ => 0.0,
        };

        let max_scroll = (final_y - view).max(0.0);
        self.scroll_max = max_scroll;
        let final_scroll = (final_cursor - view * 0.4).clamp(0.0, max_scroll);
        let final_outline = top + final_cursor - final_scroll;
        let from_free = self
            .free
            .as_ref()
            .is_some_and(|f| f.song.as_deref() != self.selected_folder(library));
        if from_free {
            self.free = None;
        }

        let a = &mut self.anim;
        if a.cursor != Some(self.cursor) || a.open != open_start {
            if a.cursor.is_none() {
                *a = ListAnim {
                    open: open_start,
                    open_from: 1.0,
                    scroll_from: final_scroll,
                    outline_from: final_outline,
                    covers: std::mem::take(&mut a.covers),
                    ..Default::default()
                };
            } else {
                if open_start != a.open {
                    a.opened_at = open_start.map(|s| (s, crate::render::frame_now()));
                    let reopen = open_start.is_some() && open_start == a.closing;
                    let from = if reopen { a.closing_now } else { 0.0 };
                    a.closing = a.open;
                    a.closing_from = a.open_now;
                    a.open = open_start;
                    a.open_from = from;
                } else {
                    a.open_from = a.open_now;
                    a.closing_from = a.closing_now;
                }
                a.scroll_from = a.scroll;
                a.outline_from = a.outline;
                a.last_start = a.start;
                a.start = Some(crate::render::frame_now());
                if a.cursor != Some(usize::MAX) {
                    a.ms = 0.0;
                }
                if from_free {
                    let far = (final_scroll - a.scroll_from).abs();
                    a.ms = (FROM_FREE_MS.0 + far * 1.2).min(FROM_FREE_MS.1);
                }
            }
            a.cursor = Some(self.cursor);
        }
        let ms = if a.ms > 0.0 { a.ms } else { LIST_ANIM_MS };
        let p = a.start.map(|t| progress(t, ms)).unwrap_or(1.0);
        let open_f = a.open_from + (1.0 - a.open_from) * p;
        let closing_f = a.closing_from * (1.0 - p);
        let flying = self.drag.is_some() || self.free.is_some();
        if p >= 1.0 && !flying && a.landed != a.cursor {
            if a.landed.is_some() && crate::render::animations() {
                a.flash = Some(crate::render::frame_now());
            }
            a.landed = a.cursor;
        }
        let mut scroll = a.scroll_from + (final_scroll - a.scroll_from) * p;
        let mut outline = a.outline_from + (final_outline - a.outline_from) * p;
        if let Some(f) = &mut self.free {
            f.glide.settle(max_scroll, c.dt_ms, f.tau);
            scroll = f.glide.now;
            outline = top + final_cursor - scroll;
        }
        if let Some(d) = &self.drag {
            let max = max_scroll;
            scroll = if d.now < 0.0 {
                d.now * 0.3
            } else if d.now > max {
                max + (d.now - max) * 0.3
            } else {
                d.now
            };
            outline = top + final_cursor - scroll;
        }
        (a.scroll, a.outline, a.open_now, a.closing_now) = (scroll, outline, open_f, closing_f);
        let (open_g, closing_g) = (a.open, a.closing);
        self.scroll = scroll;

        let group_at = |start: Option<usize>| {
            start
                .and_then(|s| self.group_of.get(s).copied())
                .filter(|&g| Some(groups[g].start) == start)
        };
        let anim_extra = |g: Option<usize>, f: f32| {
            g.map(|g| {
                (
                    g,
                    if f > 0.001 {
                        groups[g].len() as f32 * diff_h * f
                    } else {
                        0.0
                    },
                )
            })
        };
        let open_gi = group_at(open_g);
        let closing_gi = group_at(closing_g).filter(|g| Some(*g) != open_gi);
        let mut extras: Vec<(usize, f32)> = [
            anim_extra(open_gi, open_f),
            anim_extra(closing_gi, closing_f),
        ]
        .into_iter()
        .flatten()
        .collect();
        extras.sort_by_key(|(g, _)| *g);
        let layout = ListLayout::new(
            &self.sections,
            &section_open,
            self.headings,
            (song_h, section_h),
            extras,
        );
        let mut rows: Vec<(Row, f32, f32, f32)> = Vec::new();
        let (from, to) = (scroll - 2.0, scroll + view + 2.0);
        for (si, sec) in self.sections.iter().enumerate() {
            let end = layout.tops.get(si + 1).copied().unwrap_or(layout.total);
            if end < from || layout.tops[si] > to {
                continue;
            }
            if self.headings {
                rows.push((Row::Section(si), layout.tops[si], section_h, 1.0));
            }
            if !section_open[si] {
                continue;
            }
            let shown = layout.visible_songs(si, from, to);
            let mut y = if shown.is_empty() {
                0.0
            } else {
                layout.song_y(si, shown.start)
            };
            for gi in shown {
                let g = &groups[gi];
                rows.push((Row::Song(g.clone()), y, song_h, 1.0));
                y += song_h;
                let f = if Some(gi) == open_gi {
                    open_f
                } else if Some(gi) == closing_gi {
                    closing_f
                } else {
                    0.0
                };
                if f > 0.001 {
                    for i in g.clone() {
                        rows.push((Row::Diff(i), y, diff_h, f * f));
                        y += diff_h * f;
                    }
                }
            }
            let _ = sec;
        }
        let moved = self.seen_scroll.map_or(0.0, |s| scroll - s);
        self.seen_scroll = Some(scroll);
        if c.dt_ms > 0.0 {
            let speed = moved / c.dt_ms;
            crate::render::approach(&mut self.scroll_speed, speed, c.dt_ms, CARD_AHEAD_TAU);
        }
        if !legacy {
            let lead = (self.scroll_speed.abs() * CARD_AHEAD_MS).clamp(view, view * 8.0);
            let (back, ahead) = if self.scroll_speed < 0.0 {
                (lead, view * 0.5)
            } else {
                (view * 0.5, lead)
            };
            let (from, to) = (scroll - back, scroll + view + ahead);
            let mut near: Vec<(f32, usize)> = Vec::new();
            for (si, &open) in section_open.iter().enumerate() {
                if !open {
                    continue;
                }
                for gi in layout.visible_songs(si, from, to) {
                    let y = layout.song_y(si, gi);
                    let off = if y < scroll {
                        (scroll - y) * if self.scroll_speed < 0.0 { 1.0 } else { 2.0 }
                    } else if y > scroll + view {
                        (y - scroll - view) * if self.scroll_speed < 0.0 { 2.0 } else { 1.0 }
                    } else {
                        0.0
                    };
                    near.push((off, gi));
                }
            }
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (_, gi) in near {
                let e = &library[self.visible[groups[gi].start]];
                if let Some((bg, key)) = e.cover() {
                    c.want_card_keyed(key, bg);
                }
            }
        }
        let frame_top = self.frame_top();
        let frame = [20.0, frame_top - 4.0, lw + 8.0, bottom - frame_top + 8.0];
        if legacy {
            crate::style::panel(c, frame[0], frame[1], frame[2], frame[3]);
        } else {
            let [px, py, pw, ph] = [20.0, top - 4.0, lw + 8.0, bottom - top + 8.0];
            let r = crate::style::radius::CARD;
            crate::style::cold_panel(c, [px, py, pw, ph]);
            crate::style::rule(c, px + r, py, pw - 2.0 * r);
        }
        let tabs = self.source_tabs();
        if !tabs.is_empty() {
            self.draw_source_tabs(c, 24.0, frame_top, lw, &tabs);
        }
        let switch_ms = self
            .source_switched
            .map(|t| t.elapsed().as_secs_f32() * 1000.0)
            .filter(|_| crate::render::animations());
        if switch_ms.is_some_and(|ms| ms > 1000.0) {
            self.source_switched = None;
        }
        let mut drawn = 0usize;
        let mut cursor_row = 0usize;
        let arriving = self.arriving.filter(|_| !legacy);
        let list_start = c.shapes.len();
        let hits_start = c.hits.len();
        let fit = |s: String, size: f32, room: f32| {
            Canvas::fit(size, room.max(Canvas::char_width(size) * 4.0), &s)
        };
        let hover_fill = |alpha: f32| {
            if legacy {
                rgba(0x24242f, 0.6 * alpha)
            } else {
                let [r, g, b, a] = crate::style::surface_fill(crate::style::Surface::Lifted);
                [r, g, b, a * alpha]
            }
        };
        let settle = LIST_ANIM_MS + PICTURE_SETTLE_MS;
        let ms = |t: std::time::Instant, since: std::time::Instant| {
            t.saturating_duration_since(since).as_secs_f32() * 1000.0
        };
        let now = crate::render::frame_now();
        let rushed = match (self.anim.start, self.anim.last_start) {
            (Some(t), Some(last)) => ms(t, last) < settle && ms(now, t) < settle,
            _ => false,
        };
        self.hold_pictures =
            self.scrubbing.is_some() || self.drag.is_some() || self.free.is_some() || rushed;
        self.flying = self.scrubbing.is_some()
            || self.drag.is_some()
            || rushed
            || self.scroll_speed.abs() > FLYING_SPEED;
        if !legacy
            && self.anim.start.is_some_and(|t| ms(now, t) < LIST_ANIM_MS)
            && let Some(g0) = cursor_group
        {
            let above = final_cursor - final_scroll;
            let up = (above / song_h).ceil() as usize + 1;
            let down = ((view - above) / song_h).ceil() as usize + 1;
            for g in g0.saturating_sub(up)..(g0 + down + 1).min(groups.len()) {
                let e = &library[self.visible[groups[g].start]];
                if let Some((bg, key)) = e.cover() {
                    c.want_card_keyed(key, bg);
                    if g == g0 && !self.hold_pictures {
                        c.want_picture_path(bg);
                    }
                }
            }
        }
        let target_y = outline + diff_h / 2.0;
        let away = |cy: f32| ((cy - target_y).abs() / view.max(1.0) - ARC_STRAIGHT).max(0.0);
        let wave = |cy: f32| {
            if legacy {
                0.0
            } else {
                list_wave(cy, top, bottom)
            }
        };
        let mut trunks: Vec<(usize, f32)> = Vec::new();
        for (row, ry, rh, _) in &rows {
            let g = match row {
                Row::Song(g) => self.group_of.get(g.start).copied(),
                Row::Diff(i) => self.group_of.get(*i).copied(),
                Row::Section(_) => None,
            };
            let Some(g) = g else { continue };
            let dx = wave(top + ry - self.scroll + rh / 2.0);
            match trunks.iter_mut().find(|(k, _)| *k == g) {
                Some((_, x)) => *x = x.min(dx),
                None => trunks.push((g, dx)),
            }
        }
        let sticky = layout.sticky_section(&section_open, scroll);
        let pointer_on_sticky = sticky.is_some_and(|(_, y_off)| {
            let bottom_y = top + y_off + section_h;
            c.hovered(20.0, top - 2.0, lw + 8.0, (bottom_y - (top - 2.0)).max(0.0))
        });
        let draw_section = |c: &mut Canvas,
                            si: usize,
                            y: f32,
                            rh: f32,
                            open: bool,
                            hover: bool,
                            holds_cursor: bool| {
            let sec = &self.sections[si];
            let col = sec.colour.unwrap_or_else(|| {
                if legacy {
                    accent()
                } else {
                    crate::style::role::NEUTRAL
                }
            });
            if hover {
                c.round_rect(
                    [24.0, y],
                    [lw, rh - 3.0],
                    6.0,
                    hover_fill(1.0),
                    rgba(0, 0.0),
                    0.0,
                );
            }
            if holds_cursor {
                crate::style::brackets_in(
                    c,
                    [21.0, y - 3.0, lw + 6.0, rh + 3.0],
                    1.0,
                    crate::style::role::primary(),
                );
            }
            c.hit(24.0, y, lw, rh, Hit::SectionHeader(si));
            let n = sec.groups.len();
            let ty = y + 6.0 * hk;
            c.text(32.0, ty, 7.0, rgba(col, 1.0), if open { "v" } else { ">" });
            let label = fit(sec.label.clone(), 7.0, lw - 140.0);
            let pw = Canvas::text_width(7.0, &label) + 14.0;
            crate::style::pill(c, 44.0, y + 1.5, pw, rh - 6.0, col);
            c.text(51.0, ty, 7.0, rgba(0xffffff, 1.0), &label);
            let count = format!("{n} song{}", if n == 1 { "" } else { "s" });
            let after = c.text(
                44.0 + pw + 8.0,
                ty,
                7.0,
                rgba(0x8a8aa0, 1.0),
                &fit(count, 7.0, lw - pw - 40.0),
            );
            let line_x = 44.0 + pw + 8.0 + after + 8.0;
            if line_x < 16.0 + lw {
                c.rect(
                    line_x,
                    y + rh / 2.0 - 1.5,
                    16.0 + lw - line_x,
                    1.0,
                    rgba(col, 0.3),
                );
            }
        };
        let mut lights = std::mem::take(&mut self.anim.card_light);
        let mut covers = std::mem::take(&mut self.anim.covers);
        for (row, ry, rh, alpha) in &rows {
            if let Row::Section(si) = row
                && sticky.is_some_and(|(s, _)| s == *si)
            {
                continue;
            }
            let y = top + ry - self.scroll;
            if y + rh <= top || y >= bottom || *alpha < 0.02 {
                continue;
            }
            let row_start = c.shapes.len();
            drawn += 1;
            match row {
                Row::Section(si) => {
                    let open = section_open[*si];
                    let hover = !pointer_on_sticky && c.hovered(24.0, y, lw, rh - 2.0);
                    let holds_cursor = cursor_section == Some(*si) && !open;
                    draw_section(c, *si, y, *rh, open, hover, holds_cursor);
                }
                Row::Song(g) => {
                    let e = &library[self.visible[g.start]];
                    let open = g.contains(&self.cursor);
                    if open {
                        cursor_row = drawn - 1;
                    }
                    let hover = !open && !pointer_on_sticky && c.hovered(24.0, y, lw, rh - 4.0);
                    let light = if legacy {
                        0.0
                    } else {
                        let l = lights.entry(g.start).or_insert(0.0);
                        let tau = crate::style::motion::MICRO_MS / 3.0;
                        crate::render::approach(l, if hover { 1.0 } else { 0.0 }, c.dt_ms, tau);
                        *l
                    };
                    let (x0, rw) = if legacy {
                        (24.0, lw)
                    } else {
                        let inset = (wave(y + rh / 2.0) - CARD_HOVER * light).max(0.0);
                        (24.0 + inset, lw - inset)
                    };
                    if legacy {
                        if open {
                            c.round_rect(
                                [24.0, y],
                                [lw, rh - 4.0],
                                7.0,
                                rgba(crate::style::selector_colour(), 0.08),
                                rgba(0, 0.0),
                                0.0,
                            );
                        } else if hover {
                            c.round_rect(
                                [24.0, y],
                                [lw, rh - 4.0],
                                7.0,
                                rgba(0x262634, 0.6),
                                rgba(0, 0.0),
                                0.0,
                            );
                        }
                        c.rect(32.0, y + rh - 3.0, lw - 16.0, 1.0, rgba(0x23232f, 1.0));
                    } else {
                        let card = [x0, y, rw, rh - 4.0];
                        self.draw_set_card(c, e, card, open, light, &mut covers);
                    }
                    c.hit(x0, y, rw, *rh, Hit::SongHeader(g.start));
                    if self.clear_lamps {
                        for &i in &self.visible[g.clone()] {
                            let _ = grade(&library[i]);
                        }
                        let lamp = self
                            .clears
                            .group(self.visible[g.clone()].iter().map(|&i| &library[i]));
                        let lamp_x = if legacy { 21.0 } else { x0 + 2.0 };
                        crate::clears::draw_lamp(
                            c,
                            lamp,
                            [lamp_x, y + 6.0, if legacy { 4.0 } else { 5.0 }, rh - 16.0],
                            1.0,
                        );
                    }
                    if legacy {
                        let any_taiko = g.clone().any(|i| library[self.visible[i]].meta.mode == 1);
                        let colours = crate::game::note_colours();
                        let tag = if any_taiko {
                            colours.don()
                        } else {
                            colours.kat()
                        };
                        let (nr, ny) = (if open { 6.5 } else { 5.0 }, y + (rh - 4.0) / 2.0);
                        crate::style::note(c, 33.0, ny, nr, tag, open, 0.7);
                    }
                    let tx = if legacy { 44.0 } else { x0 + 12.0 };
                    let epic = g.clone().any(|i| self.is_epic(&library[self.visible[i]]));
                    let one = self.split_difficulties();
                    let ladder: Vec<(u32, String, f32)> = if e.is_tja() && !one {
                        g.clone()
                            .map(|i| {
                                let course = &library[self.visible[i]];
                                let kind = crate::tja_maps::split(&course.path).map(|(_, k)| k);
                                let text = course
                                    .meta
                                    .level
                                    .map_or("?".to_string(), crate::style::level_text);
                                let bw = (Canvas::text_width(6.0, &text) + 6.0).max(12.0);
                                (kind.map_or(0x8a8aa0, course_colour), text, bw)
                            })
                            .collect()
                    } else {
                        Vec::new()
                    };
                    let ladder_w: f32 = ladder.iter().map(|l| l.2 + 2.0).sum();
                    let title_room = (rw - 110.0).min(rw - 12.0 - ladder_w - 28.0);
                    let title = fit(e.title().to_string(), 10.0, title_room);
                    if epic {
                        crate::epic::stripe(c, x0, y + 3.0, rh - 10.0, 1.0);
                        crate::epic::text(c, tx, y + 6.0 * sk, 10.0, &title, 1.0);
                        if open {
                            crate::epic::spark_round(c, [x0, y, rw, rh - 4.0], 1.0);
                        }
                    } else {
                        c.text(tx, y + 6.0 * sk, 10.0, rgba(0xffffff, 1.0), &title);
                    }
                    let sub = if one {
                        format!("{}  |  {}", e.artist(), e.meta.version)
                    } else if e.meta.creator.trim().is_empty() {
                        e.artist().to_string()
                    } else {
                        format!("{}  |  mapped by {}", e.artist(), e.meta.creator)
                    };
                    let title_bottom = 11.0 * sk + Canvas::text_height(10.0) / 2.0;
                    let sub_mid = 23.5 * sk;
                    let room = 2.0 * (sub_mid - title_bottom - 1.5).min(rh - 4.0 - 1.5 - sub_mid);
                    let sub_size = Canvas::fit_height(7.0, room);
                    let sub_ink = if legacy {
                        0x9a9ab0
                    } else {
                        crate::style::ink::SECONDARY
                    };
                    c.text(
                        tx,
                        y + 20.0 * sk + (7.0 - sub_size) / 2.0,
                        sub_size,
                        rgba(sub_ink, 1.0),
                        &fit(sub, sub_size, rw - 110.0),
                    );
                    let update = self.update_of(e).filter(|u| {
                        matches!(u, SetUpdate::Available | SetUpdate::Updating)
                            && y + rh - 4.0 <= bottom
                    });
                    let n = g.len();
                    let diffs_y = y + if update.is_some() { 6.0 } else { 11.0 } * sk;
                    if one {
                        let sorted_by = self
                            .row_value
                            .get(g.start)
                            .copied()
                            .filter(|v| v.is_finite())
                            .map(|v| v as f32);
                        let level = e.meta.level.filter(|_| self.sort == SortMode::Difficulty);
                        crate::style::map_badge(
                            c,
                            x0 + rw - 12.0,
                            diffs_y - 1.0,
                            8.0,
                            level,
                            sorted_by,
                            legacy || open,
                        );
                    } else if !ladder.is_empty() {
                        let mut right = x0 + rw - 12.0;
                        for (colour, text, bw) in ladder.iter().rev() {
                            let (colour, bw) = (*colour, *bw);
                            right -= bw;
                            c.rect(right, diffs_y - 2.0, bw, 11.0, rgba(colour, 1.0));
                            c.rect(right, diffs_y + 8.0, bw, 1.0, rgba(0x000000, 0.35));
                            c.text_centered(
                                right + bw / 2.0,
                                diffs_y,
                                6.0,
                                rgba(0x15151d, 1.0),
                                text,
                            );
                            right -= 2.0;
                        }
                    } else if legacy {
                        c.text_right(
                            x0 + rw - 12.0,
                            diffs_y,
                            8.0,
                            rgba(0x8a8aa0, 1.0),
                            &format!("{n} diff{}", if n == 1 { "" } else { "s" }),
                        );
                    }
                    let bh = (Canvas::text_height(6.0) + 3.0).max(9.0);
                    let by = y + 19.0 * sk;
                    let ty = Canvas::text_y_mid(by + bh / 2.0, 6.0);
                    match update {
                        Some(SetUpdate::Available) => {
                            let label = "update";
                            let bw = Canvas::text_width(6.0, label) + 10.0;
                            let bx = x0 + rw - 12.0 - bw;
                            let hover = !pointer_on_sticky && c.hovered(bx, by, bw, bh);
                            c.round_rect(
                                [bx, by],
                                [bw, bh],
                                3.0,
                                rgba(if hover { 0x5a4a1a } else { 0x3a3218 }, 1.0),
                                rgba(0xFFD34D, 1.0),
                                1.0,
                            );
                            c.text_centered(bx + bw / 2.0, ty, 6.0, rgba(0xFFD34D, 1.0), label);
                            c.hit(bx, by, bw, bh, Hit::UpdateSet(self.visible[g.start]));
                        }
                        Some(SetUpdate::Updating) => c.text_right(
                            x0 + rw - 12.0,
                            ty,
                            6.0,
                            rgba(0x4fb4ff, 1.0),
                            "updating...",
                        ),
                        _ => {}
                    }
                }
                Row::Diff(i) => {
                    let a = *alpha;
                    let e = &library[self.visible[*i]];
                    let selected = *i == self.cursor;
                    if selected {
                        cursor_row = drawn - 1;
                    }
                    let dx = wave(y + rh / 2.0);
                    let (dl, dw) = (44.0 + dx, lw - 20.0 - dx);
                    if !legacy {
                        use crate::style::tone;
                        let [r, g, b, fa] =
                            crate::style::surface_fill(crate::style::Surface::Raised);
                        let card = [dl, y, dw, rh - 3.0];
                        let fill = [r, g, b, fa * a];
                        c.round_rect(
                            [card[0], card[1]],
                            [card[2], card[3]],
                            DIFF_ROUND,
                            fill,
                            fill,
                            0.0,
                        );
                        let set = self.group_of.get(*i).copied();
                        let last =
                            set.is_some_and(|g| groups.get(g).is_some_and(|g| g.end == *i + 1));
                        let mid = (y + (rh - 3.0) / 2.0).round();
                        let link = rgba(tone::EDGE, a);
                        let end = if last { mid + 1.0 } else { y + rh };
                        let trunk = trunks
                            .iter()
                            .find(|(g, _)| Some(*g) == set)
                            .map_or(dx, |(_, x)| *x);
                        let link_x = (DIFF_LINK_X + trunk).round();
                        c.rect(link_x, y - 4.0, 1.0, end - (y - 4.0), link);
                        let step = card[0] - DIFF_LINK_GAP - link_x;
                        if step > 0.0 {
                            c.rect(link_x, mid, step, 1.0, link);
                        }
                    }
                    if selected && !legacy {
                        let lift = 0.07 + 0.03 * crate::style::pulse();
                        c.round_rect(
                            [dl, y],
                            [dw, rh - 3.0],
                            DIFF_ROUND,
                            rgba(0xffffff, lift * a),
                            rgba(0, 0.0),
                            0.0,
                        );
                    } else if selected {
                        let col = crate::style::selector_colour();
                        c.round_rect(
                            [dl, y],
                            [dw, rh - 3.0],
                            DIFF_ROUND,
                            rgba(col, (0.12 + 0.05 * crate::style::pulse()) * a),
                            rgba(col, 0.0),
                            1.0,
                        );
                    } else if !pointer_on_sticky && c.hovered(dl, y, dw, rh - 3.0) {
                        c.round_rect(
                            [dl, y],
                            [dw, rh - 3.0],
                            DIFF_ROUND,
                            hover_fill(a),
                            rgba(0, 0.0),
                            0.0,
                        );
                    }
                    if !legacy {
                        let rating =
                            crate::style::role::rating(e.meta.level, stars(self.visible[*i]));
                        let bar = crate::style::role::rating_mark(rating);
                        let lit = if selected { 1.0 } else { DIFF_BAR_DIM };
                        c.rect(dl, y + 3.0, 3.0, rh - 9.0, rgba(bar, lit * a));
                    }
                    if self.clear_lamps {
                        let lamp = e.known_hash().and_then(|hash| self.clears.get(hash));
                        let lamp_x = if legacy { dl + 1.0 } else { dl - 8.0 };
                        crate::clears::draw_lamp(c, lamp, [lamp_x, y + 3.0, 5.0, rh - 9.0], a);
                    }
                    if legacy {
                        c.rect(52.0, y + rh - 2.0, lw - 36.0, 1.0, rgba(0x1d1d27, a));
                    }
                    c.hit(dl, y, dw, *rh, Hit::SongRow(*i));
                    let col = match (selected, legacy) {
                        (true, _) => crate::style::ink::PRIMARY,
                        (false, true) => 0xc8c8d8,
                        (false, false) => crate::style::ink::SECONDARY,
                    };
                    let convert = if e.meta.mode == 0 { "  (convert)" } else { "" };
                    let inset = if legacy { 10.0 } else { DIFF_BADGE_INSET };
                    let pill = if a > 0.6 {
                        crate::style::map_badge(
                            c,
                            24.0 + lw - inset,
                            y + 6.0 * dk,
                            7.0,
                            e.meta.level,
                            stars(self.visible[*i]),
                            legacy || selected,
                        )
                    } else {
                        40.0
                    };
                    if let Some(g) = grade(e) {
                        let right = 24.0 + lw - inset - 8.0 - pill;
                        let gy = y + 5.0 * dk;
                        if g == "SS" {
                            c.text_right(right - 1.0, gy, 9.0, rgba(0xEB452C, a), g);
                            c.text_right(right + 1.0, gy, 9.0, rgba(0x4fb4ff, a), g);
                        }
                        c.text_right(right, gy, 9.0, rgba(crate::style::role::grade(g), a), g);
                    }
                    c.text(
                        dl + 12.0,
                        y + 6.0 * dk,
                        8.0,
                        rgba(col, a),
                        &fit(format!("{}{convert}", e.meta.version), 8.0, lw - 170.0 - dx),
                    );
                }
            }
            if !legacy {
                if let Row::Song(g) = row
                    && !g.contains(&self.cursor)
                {
                    let l = lights.get(&g.start).copied().unwrap_or(0.0);
                    c.fade_since(row_start, 1.0, CARD_DIM + (1.0 - CARD_DIM) * l);
                }
                let e = (away(y + rh / 2.0) / ARC_FADE_REACH).min(1.0);
                if e > 0.0 {
                    c.fade_since(row_start, 1.0 - ARC_FADE * e * e, 1.0);
                }
                let cut = ((top - y).max(0.0) + (y + rh - bottom).max(0.0)) / rh.max(1.0);
                let f = cut.clamp(0.0, 1.0);
                if f > 0.0 {
                    c.fade_since(row_start, 1.0 - EDGE_DIM * f * f * (3.0 - 2.0 * f), 1.0);
                }
            }
            if !legacy
                && let Row::Diff(i) = row
                && let Some((start, at)) = self.anim.opened_at
                && let Some(&g) = self.group_of.get(*i)
                && groups[g].start == start
            {
                use crate::style::motion;
                let set = &groups[g];
                let from = if set.contains(&self.cursor) {
                    self.cursor
                } else {
                    start
                };
                let far = (from - set.start).max(set.end - 1 - from).max(1) as f32;
                let step = DIFF_CASCADE_MS.min(DIFF_CASCADE_SPAN_MS / far);
                let k = i.abs_diff(from) as f32;
                let since = at + std::time::Duration::from_secs_f32(step * k / 1000.0);
                let p = motion::entrance(since, motion::CONTENT_MS, motion::out_quint);
                if p < 1.0 {
                    c.transform_since(row_start, [0.0, 0.0], 1.0, 0.0, -DIFF_DROP * (1.0 - p));
                    c.fade_since(row_start, p, 1.0);
                }
            }
            if let Some(ms) = switch_ms {
                let t = ((ms - drawn as f32 * 18.0) / lens::SWITCH_MS).clamp(0.0, 1.0);
                if t < 1.0 {
                    let ease = 1.0 - (1.0 - t).powi(3);
                    c.transform_since(row_start, [0.0, 0.0], 1.0, (1.0 - ease) * 28.0, 0.0);
                    c.fade_since(row_start, ease, 1.0);
                }
            }
            if let Some(f) = arriving {
                let (dy, a) = crate::menu_shift::card_drop(f, drawn - 1);
                if dy != 0.0 || a < 1.0 {
                    c.transform_since(row_start, [0.0, 0.0], 1.0, 0.0, dy);
                    c.fade_since(row_start, a, 1.0);
                }
            }
        }
        lights.retain(|_, l| *l > 0.001);
        self.anim.card_light = lights;
        self.anim.covers = covers;
        if let Some(ms) = switch_ms.filter(|&ms| ms < 160.0) {
            crate::style::glitch_bars(c, [24.0, top, lw, bottom - top], ms / 160.0);
        }

        let oy = outline;
        let outline_start = c.shapes.len();
        if !self.visible.is_empty() && !cursor_hidden && oy > top - diff_h && oy < bottom {
            let dx = wave(oy + diff_h / 2.0);
            let target = [41.0 + dx, oy - 3.0, lw - 14.0 - dx, diff_h + 3.0];
            let mark = crate::style::role::primary();
            crate::style::brackets_in(c, target, 1.0, mark);
            if let Some(t) = self
                .anim
                .flash
                .filter(|_| !legacy)
                .map(|t| progress(t, LAND_FLASH_MS))
            {
                if t < 1.0 {
                    let [x, y, w, h] = target;
                    let flash = rgba(0xffffff, 0.22 * (1.0 - t));
                    c.round_rect(
                        [x + 3.0, y + 3.0],
                        [w - 6.0, h - 3.0],
                        5.0,
                        flash,
                        flash,
                        0.0,
                    );
                    let g = LAND_FLASH_GROW * t;
                    let out = [x - g, y - g, w + 2.0 * g, h + 2.0 * g];
                    crate::style::brackets_in(c, out, 1.0 - t, mark);
                } else {
                    self.anim.flash = None;
                }
            }
        }
        if let Some(f) = arriving {
            let (dy, a) = crate::menu_shift::card_drop(f, cursor_row);
            c.transform_since(outline_start, [0.0, 0.0], 1.0, 0.0, dy);
            c.fade_since(outline_start, a, 1.0);
        }
        // Drawn after the rows and selection outline so scrolling items pass cleanly underneath,
        // and inside the list clip so it never overlaps the search row or source tabs.
        if let Some((si, y_off)) = sticky {
            let sy = top + y_off;
            let sticky_start = c.shapes.len();
            let bg = if legacy {
                rgba(crate::style::tone::PANEL, crate::style::tone::OVERLAY_ALPHA)
            } else {
                rgba(crate::style::PANEL_COLD, crate::style::tone::OVERLAY_ALPHA)
            };
            c.rect(20.0, sy - 2.0, lw + 8.0, section_h + 2.0, bg);
            c.rect(
                24.0,
                sy + section_h - 1.0,
                lw,
                crate::style::tone::LINE,
                rgba(crate::style::tone::EDGE, 0.7),
            );
            let hover_y = sy.max(top - 2.0);
            let hover = c.hovered(24.0, hover_y, lw, (sy + section_h - hover_y).max(0.0));
            draw_section(c, si, sy, section_h, true, hover, false);
            if let Some(f) = arriving {
                let (dy, a) = crate::menu_shift::card_drop(f, 0);
                if dy != 0.0 || a < 1.0 {
                    c.transform_since(sticky_start, [0.0, 0.0], 1.0, 0.0, dy);
                    c.fade_since(sticky_start, a, 1.0);
                }
            }
        }
        c.clip_since(list_start, 20.0, top - 2.0, lw + 8.0, bottom - top + 4.0);
        self.list_shapes = [list_start, c.shapes.len()];
        for h in &mut c.hits[hits_start..] {
            let [_, y, _, hh] = &mut h.rect;
            let (y0, y1) = (y.max(top - 2.0), (*y + *hh).min(bottom + 2.0));
            (*y, *hh) = (y0, (y1 - y0).max(0.0));
        }
        if groups.len() > 1 {
            let (track_x, track_w) = (8.0, 8.0);
            let track = bottom - top;
            let hover = c.hovered(track_x - 4.0, top, track_w + 12.0, track);
            if legacy {
                c.round_rect(
                    [track_x, top],
                    [track_w, track],
                    4.0,
                    rgba(0x15151d, if hover { 0.9 } else { 0.6 }),
                    rgba(0x2a2a38, 1.0),
                    1.0,
                );
            } else {
                let level = if hover {
                    crate::style::Surface::Lifted
                } else {
                    crate::style::Surface::Raised
                };
                crate::style::surface(c, [track_x, top, track_w, track], 4.0, level);
            }
            let total = final_y.max(view);
            if self.headings && self.sections.len() > 1 {
                for (si, sec) in self.sections.iter().enumerate() {
                    let ty = top + final_layout.tops[si] / total * track;
                    let col = sec.colour.unwrap_or(0x6f6f86);
                    c.rect(track_x - 3.0, ty, 3.0, 1.0, rgba(col, 0.9));
                }
            }
            let thumb = (track * view / total).clamp(18.0, track);
            self.thumb = thumb;
            let pos = (scroll / (total - view).max(1.0)).clamp(0.0, 1.0);
            c.round_rect(
                [track_x + 1.0, top + pos * (track - thumb)],
                [track_w - 2.0, thumb],
                3.0,
                rgba(
                    match (hover, legacy) {
                        (true, true) => accent(),
                        (true, false) => crate::style::ink::PRIMARY,
                        (false, _) => 0x8a8aa8,
                    },
                    0.95,
                ),
                rgba(0, 0.0),
                0.0,
            );
            c.hit(
                track_x - 4.0,
                top,
                track_w + 12.0,
                track,
                Hit::SongScrollbar,
            );
        }

        if let Some(py) = self.scrubbing {
            let line = scroll + view / 2.0;
            let heading = self
                .headings
                .then(|| layout.tops.partition_point(|t| *t <= line).checked_sub(1))
                .flatten();
            if let Some(si) = heading {
                let label = Canvas::fit(10.0, lw - 40.0, &self.sections[si].label);
                let bw = Canvas::text_width(10.0, &label) + 24.0;
                let by = (py - 13.0).clamp(top, bottom - 26.0);
                if legacy {
                    c.round_rect(
                        [30.0, by],
                        [bw, 26.0],
                        6.0,
                        rgba(0x15151d, 0.96),
                        rgba(accent(), 1.0),
                        1.5,
                    );
                } else {
                    let fill = rgba(crate::style::SURFACE_2, 0.96);
                    c.round_rect([30.0, by], [bw, 26.0], 6.0, fill, fill, 0.0);
                }
                c.text(42.0, by + 8.0, 10.0, rgba(0xffffff, 1.0), &label);
            }
        }
        let cursor_y = top + final_cursor - scroll;
        if self.free.is_some()
            && self.scrubbing.is_none()
            && !self.visible.is_empty()
            && (cursor_y < top - diff_h || cursor_y > bottom)
        {
            let label = tr!(
                "back to the selected song",
                "選択中の曲へ戻る",
                "к выбранной песне"
            );
            let bw = Canvas::text_width(7.0, label) + 20.0;
            c.button(
                24.0 + (lw - bw) / 2.0,
                bottom - 24.0,
                bw,
                20.0,
                label,
                7.0,
                Hit::ListBack,
                true,
            );
        }

        let hints = tr!(
            "Enter play  Up/Down difficulty  Left/Right song  Wheel or right drag scroll  F1 mods  F2 random  [ ] rate  Ctrl+S sort and filter  Ctrl+L collection  Tab settings  Esc quit",
            "Enter プレイ  上下 難易度  左右 曲  ホイールか右ドラッグ スクロール  F1 Mod  F2 ランダム  [ ] レート  Ctrl+S 並び替えと絞り込み  Ctrl+L コレクション  Tab 設定  Esc 終了",
            "Enter играть  Вверх/вниз сложность  Влево/вправо песня  Колесо или правый драг: прокрутка  F1 моды  F2 случайная  [ ] рейт  Ctrl+S сортировка и фильтры  Ctrl+L коллекция  Tab настройки  Esc выход"
        );
        let foot = self.foot();
        if legacy {
            c.text(
                24.0,
                452.0 + foot,
                7.0,
                rgba(0x6f6f86, 1.0),
                &Canvas::fit_hints(7.0, w - 48.0, hints),
            );
        }
        let status_size = Canvas::fit_height(
            7.0,
            2.0 * (469.5 - (455.5 + Canvas::text_height(7.0) / 2.0) - 3.0),
        );
        if legacy || self.show_info {
            c.text(
                24.0,
                466.0 + foot + (7.0 - status_size) / 2.0,
                status_size,
                rgba(0x55556a, 1.0),
                &Canvas::fit(status_size, w - 48.0, status),
            );
        }
    }

    fn draw_set_card(
        &self,
        c: &mut Canvas,
        e: &Entry,
        [x, y, w, h]: [f32; 4],
        open: bool,
        light: f32,
        covers: &mut std::collections::HashMap<String, std::time::Instant>,
    ) {
        use crate::style::{self, Surface};
        let level = if open || light > 0.5 {
            Surface::Lifted
        } else {
            Surface::Raised
        };
        style::tile(c, [x, y, w, h], CARD_RADIUS, level);
        if let Some((bg, key)) = e.cover() {
            let shown = c.card_slots.contains_key(key);
            if !shown {
                covers.remove(key);
            }
            let since = covers.get(key).copied();
            let a = match since {
                Some(t) => crate::render::progress(t, COVER_FADE_MS),
                None if crate::render::animations() => 0.0,
                None => 1.0,
            };
            let inner = [x + 1.0, y + 1.0, w - 2.0, h - 2.0];
            let colour = c.card_colour_keyed(key);
            let round = CARD_RADIUS - 1.0;
            let (from, rest, lit) = CARD_ART;
            let strength = if open {
                lit
            } else {
                rest + (lit - rest) * light
            };
            let [cx, cy, cw, ch] = inner;
            let start = cx + cw * from;
            if let Some([r, g, b]) = colour
                && (!shown || a < 1.0)
            {
                let col = |s: f32| [r, g, b, s];
                c.shade_eased(
                    [start, cy],
                    [cx + cw - start, ch],
                    round,
                    col(0.0),
                    col(strength * (1.0 - a)),
                );
            }
            let tint = [1.0, 1.0, 1.0, strength * a];
            let come = Some([from, 1.0]);
            let drawn = c.card_picture_keyed(key, bg, inner, tint, round, self.card_greys, come);
            if drawn && since.is_none() {
                covers.insert(key.to_string(), crate::render::frame_now());
            }
        }
        if open {
            let col = style::role::primary();
            let beat = style::pulse();
            c.round_rect(
                [x, y],
                [w, h],
                CARD_RADIUS,
                rgba(col, 0.08 + 0.03 * beat),
                rgba(col, OPEN_EDGE + 0.2 * beat),
                1.0,
            );
            style::brackets_in(c, [x - 3.0, y - 3.0, w + 6.0, h + 6.0], OPEN_BRACKETS, col);
        } else {
            if light > 0.0 {
                let lift = rgba(0xffffff, 0.06 * light);
                let edge = rgba(0xffffff, CARD_EDGE * light);
                c.round_rect([x, y], [w, h], CARD_RADIUS, lift, edge, 1.0);
            }
        }
    }

    pub fn draw_popups(&self, c: &mut Canvas, library: &[Entry]) {
        self.draw_overlays(c, library);
        self.draw_lens_popup(c);
    }

    pub fn draw_overlays(&self, c: &mut Canvas, library: &[Entry]) {
        if let Some(cursor) = self.picker {
            self.draw_picker(c, cursor);
        }
        if self.menu.is_some() {
            self.draw_menu(c, library);
        }
    }

    pub fn draw_lens_popup(&self, c: &mut Canvas) {
        self.draw_lens(c, 20.0, self.frame_top() - 2.0);
    }
}

fn shared_cap(widths: &[f32], total: f32) -> f32 {
    let mut sorted = widths.to_vec();
    sorted.sort_by(f32::total_cmp);
    let mut left = total.max(0.0);
    for (i, &w) in sorted.iter().enumerate() {
        let n = (sorted.len() - i) as f32;
        if w * n > left {
            return left / n;
        }
        left -= w;
    }
    f32::INFINITY
}

pub fn draw_mod_select(
    c: &mut Canvas,
    mods: crate::mods::Mods,
    favourites: crate::mods::Mods,
    presets: &[crate::mods::Preset],
    rate: f64,
    cursor: usize,
    seed: u64,
) {
    use crate::mods::{ALL, GROUPS};
    const GOLD: u32 = 0xffd34d;
    let w = c.width;
    c.rect(0.0, 0.0, w, 480.0, rgba(0x000000, 0.72));
    let (px, py, pw, ph) = (16.0, 44.0, w - 32.0, 410.0);
    crate::style::modal_frame(c, [px, py, pw, ph], accent());
    c.text(
        px + 16.0,
        py + 12.0,
        12.0,
        rgba(0xffffff, 1.0),
        tr!("MODS", "MOD", "МОДЫ"),
    );
    let mult = mods.multiplier();
    let rank = if mods.unranked() {
        tr!(
            "  (not saved)",
            "  （保存されません）",
            "  (не сохраняется)"
        )
    } else if mods.in_rework() {
        tr!(
            "  (no pp: being reworked)",
            "  （調整中のため pp なし）",
            "  (без pp: в переработке)"
        )
    } else {
        ""
    };
    let score = tr!("score x{mult:.2}{rank}", "スコア x{mult:.2}{rank}", "счёт x{mult:.2}{rank}"; [] [mult, rank]);
    c.text_right(px + pw - 16.0, py + 14.0, 8.0, rgba(0xc8c8d8, 1.0), &score);
    let hint = tr!(
        "Arrows move   Space toggles   Esc closes",
        "方向キーで移動   Space で切り替え   Esc で閉じる",
        "Стрелки выбирают   Пробел включает   Esc закрывает"
    );
    let room = pw - 70.0 - 16.0 - Canvas::text_width(8.0, &score) - 16.0;
    c.text(
        px + 70.0,
        py + 16.0,
        6.0,
        rgba(0x6f6f86, 1.0),
        &Canvas::fit(6.0, room, hint),
    );
    let col_w = (pw - 24.0) / GROUPS.len() as f32;
    let fav_y = py + ph - 76.0;
    let preset_y = fav_y - 22.0;
    let rows = GROUPS.iter().map(|g| g.2.len()).max().unwrap_or(1) as f32;
    let row_h = ((preset_y - 4.0 - (py + 52.0)) / rows).min(27.0);
    let mut hovered = None;
    for (g, (title, accent, list)) in GROUPS.iter().enumerate() {
        let x = px + 12.0 + g as f32 * col_w;
        c.text(
            x + 4.0,
            py + 38.0,
            7.0,
            rgba(*accent, 1.0),
            &Canvas::fit(7.0, col_w - 8.0, title),
        );
        for (r, &m) in list.iter().enumerate() {
            let y = py + 52.0 + r as f32 * row_h;
            let i = ALL.iter().position(|&x| x == m).unwrap_or(0);
            let on = mods.has(m);
            let incompatible = mods.incompatible(m);
            let accent = if incompatible { &0x555560 } else { accent };
            let h = row_h - 4.0;
            let hover = c.hovered(x, y, col_w - 6.0, h);
            if hover {
                hovered = Some(m);
            }
            let bg = if i == cursor {
                0x34344a
            } else if hover {
                0x262634
            } else {
                0x1d1d27
            };
            let border = if i == cursor {
                crate::render::accent()
            } else if on {
                *accent
            } else {
                0x2a2a38
            };
            c.round_rect(
                [x, y],
                [col_w - 6.0, h],
                5.0,
                rgba(bg, 1.0),
                rgba(border, 1.0),
                if i == cursor { 1.5 } else { 1.0 },
            );
            let inset = ((h - 13.0) / 2.0).clamp(1.0, 4.0);
            c.round_rect(
                [x + 4.0, y + inset],
                [22.0, h - 2.0 * inset],
                3.0,
                rgba(*accent, if on { 1.0 } else { 0.0 }),
                rgba(*accent, 1.0),
                1.0,
            );
            c.text_centered(
                x + 15.0,
                y + h / 2.0 - 3.5,
                7.0,
                rgba(if on { 0x15151d } else { *accent }, 1.0),
                m.acronym(),
            );
            let fav = favourites.has(m);
            if fav {
                c.text(x + col_w - 15.0, y + 3.0, 7.0, rgba(GOLD, 1.0), "*");
            }
            let name = Canvas::fit(6.0, col_w - if fav { 48.0 } else { 40.0 }, m.name());
            c.text(
                x + 31.0,
                y + h / 2.0 - 3.0,
                6.0,
                rgba(
                    if on {
                        0xffffff
                    } else if incompatible {
                        0x626270
                    } else {
                        0x9a9ab0
                    },
                    1.0,
                ),
                &name,
            );
            c.hit(x, y, col_w - 6.0, h, Hit::ModToggle(i));
        }
    }
    const TEAL: u32 = 0x5ad6e0;
    let label_w = c.text(
        px + 16.0,
        preset_y + 4.5,
        7.0,
        rgba(TEAL, 1.0),
        tr!("PRESETS", "プリセット", "ПРЕСЕТЫ"),
    );
    let mut x = px
        + 28.0
        + label_w.max(Canvas::text_width(
            7.0,
            tr!("* FAVOURITES", "* お気に入り", "* ИЗБРАННОЕ"),
        ));
    let row_end = px + pw - 16.0;
    let mut hovered_preset = None;
    for (k, p) in presets.iter().enumerate() {
        let text = format!("{} {}", k + 1, p.name);
        let cw = (Canvas::text_width(6.0, &text) + 14.0).min(140.0);
        if x + cw > row_end - 60.0 {
            c.text(
                x,
                preset_y + 5.0,
                7.0,
                rgba(0x8a8aa0, 1.0),
                &format!("+{}", presets.len() - k),
            );
            x += Canvas::text_width(7.0, &format!("+{}", presets.len() - k)) + 8.0;
            break;
        }
        if c.hovered(x, preset_y, cw, 16.0) {
            hovered_preset = Some(p);
        }
        let on = p.mods == mods && (p.rate - rate).abs() < 1e-6;
        c.round_rect(
            [x, preset_y],
            [cw, 16.0],
            4.0,
            rgba(if on { TEAL } else { 0x1d1d27 }, if on { 0.9 } else { 1.0 }),
            rgba(TEAL, if on { 1.0 } else { 0.6 }),
            1.0,
        );
        c.text(
            x + 7.0,
            preset_y + 5.0,
            6.0,
            rgba(if on { 0x15151d } else { 0xc8c8d8 }, 1.0),
            &Canvas::fit(6.0, cw - 12.0, &text),
        );
        c.hit(x, preset_y, cw, 16.0, Hit::ModPreset(k));
        x += cw + 5.0;
    }
    if presets.len() < crate::mods::MAX_PRESETS {
        let save = tr!("+ Save", "+ 保存", "+ Сохранить");
        let cw = Canvas::text_width(6.0, save) + 14.0;
        if presets.is_empty() {
            let hint = tr!(
                "keep the mods on now (and the speed) to put back with one click or 1-9",
                "今の Mod と速度を保存し、クリックまたは 1～9 で呼び出せます",
                "Сохранить моды и скорость, чтобы вернуть их кликом или клавишами 1–9"
            );
            c.text(
                x + cw + 8.0,
                preset_y + 5.0,
                6.0,
                rgba(0x6f6f86, 1.0),
                &Canvas::fit(6.0, row_end - x - cw - 8.0, hint),
            );
        }
        let hover = c.hovered(x, preset_y, cw, 16.0);
        c.round_rect(
            [x, preset_y],
            [cw, 16.0],
            4.0,
            rgba(if hover { 0x262634 } else { 0x15151d }, 1.0),
            rgba(TEAL, 0.6),
            1.0,
        );
        c.text(x + 7.0, preset_y + 5.0, 6.0, rgba(TEAL, 1.0), save);
        c.hit(x, preset_y, cw, 16.0, Hit::ModPresetSave);
    }
    let label_w = c.text(
        px + 16.0,
        fav_y + 4.5,
        7.0,
        rgba(GOLD, 1.0),
        tr!("* FAVOURITES", "* お気に入り", "* ИЗБРАННОЕ"),
    );
    let mut fx = px
        + 28.0
        + label_w.max(Canvas::text_width(
            7.0,
            tr!("PRESETS", "プリセット", "ПРЕСЕТЫ"),
        ));
    if favourites.is_empty() {
        c.text(
            fx,
            fav_y + 5.0,
            6.0,
            rgba(0x6f6f86, 1.0),
            &Canvas::fit(
                6.0,
                px + pw - 16.0 - fx,
                tr!(
                    "right-click a mod (or F on it) to keep it here",
                    "右クリックまたは F で Mod をお気に入りに追加",
                    "ПКМ или F добавляет мод в избранное"
                ),
            ),
        );
    }
    let favs: Vec<crate::mods::Mod> = favourites.iter().collect();
    for (k, &m) in favs.iter().enumerate() {
        let i = ALL.iter().position(|&x| x == m).unwrap_or(0);
        let col = GROUPS
            .iter()
            .find(|g| g.2.contains(&m))
            .map_or(0x9a9ab0, |g| g.1);
        let on = mods.has(m);
        let col = if mods.incompatible(m) { 0x555560 } else { col };
        let text = format!("{} {}", m.acronym(), m.name());
        let cw = Canvas::text_width(6.0, &text) + 14.0;
        let more = format!("+{}", favs.len() - k);
        let reserve = if k + 1 < favs.len() {
            Canvas::text_width(7.0, &more) + 4.0
        } else {
            0.0
        };
        if fx + cw + reserve > px + pw - 16.0 {
            c.text(fx, fav_y + 5.0, 7.0, rgba(0x8a8aa0, 1.0), &more);
            break;
        }
        if c.hovered(fx, fav_y, cw, 16.0) {
            hovered = Some(m);
        }
        let border = if i == cursor {
            crate::render::accent()
        } else {
            col
        };
        c.round_rect(
            [fx, fav_y],
            [cw, 16.0],
            4.0,
            rgba(if on { col } else { 0x1d1d27 }, if on { 0.9 } else { 1.0 }),
            rgba(border, 1.0),
            1.0,
        );
        c.text(
            fx + 7.0,
            fav_y + 5.0,
            6.0,
            rgba(
                if on {
                    0x15151d
                } else if mods.incompatible(m) {
                    0x626270
                } else {
                    0xc8c8d8
                },
                1.0,
            ),
            &text,
        );
        c.hit(fx, fav_y, cw, 16.0, Hit::ModToggle(i));
        fx += cw + 5.0;
    }
    let shown = hovered.unwrap_or(ALL[cursor.min(ALL.len() - 1)]);
    let dy = py + ph - 46.0;
    if let Some(p) = hovered_preset {
        c.text(px + 16.0, dy, 8.0, rgba(0xffffff, 1.0), &p.name);
        let summary = p.summary();
        let what = tr!("{summary}   (click applies, right-click removes)", "{summary}   （クリックで適用、右クリックで削除）", "{summary}   (клик применяет, ПКМ удаляет)"; [] [summary]);
        c.text(
            px + 16.0,
            dy + 13.0,
            7.0,
            rgba(0x9a9ab0, 1.0),
            &Canvas::fit(7.0, pw - 32.0, &what),
        );
    }
    if hovered_preset.is_none() {
        c.text(
            px + 16.0,
            dy,
            8.0,
            rgba(0xffffff, 1.0),
            &format!("{} ({})", shown.name(), shown.acronym()),
        );
        let description = if mods.incompatible(shown) {
            let removed = mods
                .iter()
                .filter(|&m| crate::mods::Mods::parse_set(shown.acronym()).incompatible(m))
                .map(|m| m.acronym())
                .collect::<Vec<_>>()
                .join(" ");
            tr!("Selecting this mod switches off: {removed}", "この Mod を選ぶと次が解除されます: {removed}", "Выбор мода отключит: {removed}"; [] [removed])
        } else if shown == crate::mods::Mod::Random {
            tr!("Seed: {seed}   C: customize seed", "シード: {seed}   C: シードを設定", "Сид: {seed}   C: задать сид"; [] [seed])
        } else {
            shown.description().to_string()
        };
        c.text(
            px + 16.0,
            dy + 13.0,
            7.0,
            rgba(0x9a9ab0, 1.0),
            &Canvas::fit(7.0, pw - 32.0, &description),
        );
    }
    let bw = 60.0;
    let active = if mods.is_empty() {
        tr!("none", "なし", "нет").to_string()
    } else {
        mods.iter()
            .map(|m| m.acronym())
            .collect::<Vec<_>>()
            .join(" ")
    };
    c.text(
        px + 16.0,
        py + ph - 16.0,
        7.0,
        rgba(0xc8c8d8, 1.0),
        &Canvas::fit(
            7.0,
            pw - 4.0 * bw - 64.0,
            &tr!("on: {active}", "有効: {active}", "включены: {active}"; [] [active]),
        ),
    );
    c.button(
        px + pw - bw - 12.0,
        py + ph - 24.0,
        bw,
        16.0,
        tr!("Close", "閉じる", "Закрыть"),
        7.0,
        Hit::Key(KeyCode::F1),
        true,
    );
    c.button(
        px + pw - 2.0 * bw - 18.0,
        py + ph - 24.0,
        bw,
        16.0,
        tr!("Clear", "解除", "Сбросить"),
        7.0,
        Hit::Key(KeyCode::Backspace),
        false,
    );
    c.button(
        px + pw - 3.0 * bw - 24.0,
        py + ph - 24.0,
        bw,
        16.0,
        tr!("Shuffle", "シャッフル", "Перемешать"),
        7.0,
        Hit::Key(KeyCode::KeyR),
        false,
    );
    if !crate::mods::customizable(mods).is_empty() {
        c.button(
            px + pw - 4.0 * bw - 30.0,
            py + ph - 24.0,
            bw,
            16.0,
            tr!("Customize", "カスタマイズ", "Настроить"),
            7.0,
            Hit::Key(KeyCode::KeyC),
            true,
        );
    }
}

pub fn draw_customization_tabs(c: &mut Canvas, tabs: &[crate::mods::Mod], open: crate::mods::Mod) {
    let phone = crate::mobile::active();
    let (y, h) = if phone { (0.0, 44.0) } else { (20.0, 18.0) };
    let mut x = if phone {
        c.rect(0.0, 0.0, c.width, 49.0, rgba(0x0b0b10, 1.0));
        0.0
    } else {
        let title = tr!("MOD CUSTOMIZATION", "MOD のカスタマイズ", "НАСТРОЙКА МОДОВ");
        let tw = Canvas::text_width(9.0, title);
        crate::style::surface(
            c,
            [10.0, y, tw + 12.0, h],
            crate::style::radius::SMALL,
            crate::style::Surface::Raised,
        );
        let ty = Canvas::text_y_mid(y + h / 2.0, 9.0);
        16.0 + c.text(16.0, ty, 9.0, rgba(0xffffff, 1.0), title) + 12.0
    };
    for (i, &m) in tabs.iter().enumerate() {
        let name = m.name().to_uppercase();
        let tw = Canvas::text_width(7.0, &name) + crate::mobile::pick(20.0, 36.0);
        let on = m == open;
        c.round_rect(
            [x, y],
            [tw, h],
            5.0,
            rgba(if on { 0x34344a } else { 0x1d1d27 }, 1.0),
            rgba(if on { accent() } else { 0x3a3a4e }, 1.0),
            if on { 1.5 } else { 1.0 },
        );
        c.text_centered(
            x + tw / 2.0,
            y + (h - 7.0) / 2.0,
            7.0,
            rgba(if on { 0xffffff } else { 0x9a9ab0 }, 1.0),
            &name,
        );
        c.hit(x, y, tw, h, Hit::CustomTab(i));
        x += tw + 6.0;
    }
    if tabs.len() > 1 && !phone {
        c.text(
            x + 4.0,
            y + 6.0,
            6.0,
            rgba(0x6f6f86, 1.0),
            tr!("Tab: next", "Tab: 次へ", "Tab: дальше"),
        );
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeleteAsk {
    pub maps: Vec<usize>,
    pub whole: bool,
    pub set: bool,
    pub folder: std::path::PathBuf,
    pub name: String,
    pub osu: bool,
    pub system_bin: bool,
    pub on_delete: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MoveAsk {
    pub found: Vec<crate::custom::migrate::Found>,
    pub sets: usize,
    pub bytes: u64,
    pub on_move: bool,
}

pub struct SongMenu {
    pub row: usize,
    pub header: bool,
    pub skin: bool,
    /// A custom set in taiko.rs's own folder with an older version kept: the website's version
    /// number of that one (0: not known).
    pub previous: Option<u32>,
    /// The item (in `Select::menu_items`) the arrow keys are on; none until one is pressed.
    pub cursor: Option<usize>,
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub name: String,
    pub own: bool,
    pub maps: std::collections::HashSet<usize>,
    pub missing: usize,
}

/// A row of the list opened over song select: its label, what's marked on it ("sorted",
/// "shown", "in it") and whether it has a list of its own (a collection's "...").
pub type PickRow = (String, Option<&'static str>, bool);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PickList {
    Collections,
    AddTo(Vec<usize>),
    Manage(usize),
    Delete(usize),
    Export,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NameFor {
    New(Vec<usize>),
    Rename(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Naming {
    pub text: String,
    pub then: NameFor,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuScope {
    Difficulty,
    Set,
}

impl MenuScope {
    pub fn label(self) -> &'static str {
        match self {
            MenuScope::Difficulty => tr!("difficulty", "難易度", "сложность"),
            MenuScope::Set => tr!("whole set", "セット全体", "весь сет"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuPart {
    Own,
    Online,
    Delete,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuItem {
    pub label: String,
    /// The button it is in its row, or none: the whole row is the item.
    pub scope: Option<MenuScope>,
    pub on: bool,
    pub part: MenuPart,
    pub action: MenuAction,
}

pub fn menu_rows(items: &[MenuItem]) -> Vec<std::ops::Range<usize>> {
    let mut rows: Vec<std::ops::Range<usize>> = Vec::new();
    for (k, it) in items.iter().enumerate() {
        match rows.last_mut() {
            Some(r)
                if it.scope.is_some()
                    && items[r.start].scope.is_some()
                    && items[r.start].label == it.label
                    && items[r.start].part == it.part =>
            {
                r.end = k + 1
            }
            _ => rows.push(k..k + 1),
        }
    }
    rows
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuAction {
    DeleteDifficulty,
    DeleteSet,
    Love(u32, bool, bool),
    Epic(bool, bool),
    UpdateSong,
    PreviousVersion,
    Like,
    MapSkin,
    Edit,
    NewDifficulty,
    Collect(bool),
}

/// The map sets loved on the online server, each with the difficulties loved (none: all of them).
pub type ServerLoved = std::collections::HashMap<u32, Vec<String>>;

pub fn covers(versions: &[String], version: &str) -> bool {
    versions.is_empty()
        || versions
            .iter()
            .any(|v| v.trim().eq_ignore_ascii_case(version.trim()))
}

/// The maps marked EPIC on the online server: osu! sets with the difficulties marked (none: all
/// of them), and custom sets.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerEpic {
    pub sets: ServerLoved,
    pub custom: std::collections::HashSet<u32>,
}

impl ServerEpic {
    pub fn from_list(list: crate::online::EpicList) -> ServerEpic {
        ServerEpic {
            sets: list.sets.into_iter().collect(),
            custom: list.custom.into_iter().collect(),
        }
    }

    pub fn covers(&self, e: &Entry, custom: impl FnOnce() -> Option<u32>) -> bool {
        let in_set = !self.sets.is_empty() && loved_here(&self.sets, e);
        if !in_set && self.custom.is_empty() {
            return false;
        }
        match custom() {
            Some(id) => self.custom.contains(&id),
            None => in_set,
        }
    }
}

pub fn loved_here(loved: &ServerLoved, e: &Entry) -> bool {
    e.set_id()
        .and_then(|set| loved.get(&set))
        .is_some_and(|v| covers(v, &e.meta.version))
}

fn folder_name(dir: &std::path::Path) -> Option<String> {
    Some(dir.file_name()?.to_string_lossy().into_owned())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SetUpdate {
    Checking,
    UpToDate,
    Available,
    Updating,
    Unknown,
}

impl Select {
    pub(crate) fn draw_menu(&self, c: &mut Canvas, library: &[Entry]) {
        let phone = crate::mobile::active();
        let Some(m) = &self.menu else { return };
        let Some(&i) = self.visible.get(m.row) else {
            return;
        };
        let items = self.menu_items(library);
        let rows = menu_rows(&items);
        let (mut row, size, pad): (f32, f32, f32) = if phone {
            (44.0, 12.0, 10.0)
        } else {
            (18.0, 7.0, 6.0)
        };
        let (title_size, sub_size, head) = if phone {
            (13.0, 10.0, 48.0)
        } else {
            (8.0, 6.0, 31.0)
        };
        let (gap, caption) = if phone { (12.0, 24.0) } else { (7.0, 13.0) };
        let bw = if phone { 380.0 } else { 236.0 };
        let chip_w = [MenuScope::Difficulty, MenuScope::Set]
            .iter()
            .map(|s| Canvas::text_width(size, s.label()))
            .fold(0.0, f32::max)
            + pad * 2.0;
        let part_gap = |p: MenuPart| match p {
            MenuPart::Own => 0.0,
            MenuPart::Online => caption,
            MenuPart::Delete => gap,
        };
        let mut bh = head + 8.0;
        let mut part = MenuPart::Own;
        for r in &rows {
            if items[r.start].part != part {
                part = items[r.start].part;
                bh += part_gap(part);
            }
        }
        row = row.min((464.0 - bh) / rows.len().max(1) as f32);
        bh += row * rows.len() as f32;
        let x = m.x.min(c.width - bw - 8.0).max(8.0);
        let y = m.y.min(480.0 - bh - 8.0).max(8.0);
        c.round_rect(
            [x, y],
            [bw, bh],
            6.0,
            rgba(0x15151d, 0.98),
            rgba(accent(), 0.8),
            1.5,
        );
        let e = &library[i];
        let (title, sub) = if m.header {
            (e.title().to_string(), e.artist().to_string())
        } else {
            (e.title().to_string(), format!("[{}]", e.meta.version))
        };
        let tw = bw - 24.0;
        let top = y + if phone { 8.0 } else { 6.0 };
        c.text(
            x + 12.0,
            top,
            title_size,
            rgba(0xffffff, 1.0),
            &Canvas::fit(title_size, tw, &title),
        );
        c.text(
            x + 12.0,
            top + title_size + if phone { 6.0 } else { 3.0 },
            sub_size,
            rgba(0x9a9ab4, 1.0),
            &Canvas::fit(sub_size, tw, &sub),
        );
        let mut ry = y + head;
        c.rect(x + 8.0, ry - 2.0, bw - 16.0, 1.0, rgba(0x34344a, 1.0));
        let mut part = MenuPart::Own;
        for r in rows {
            let first = &items[r.start];
            if first.part != part {
                part = first.part;
                let line = ry + part_gap(part) / 2.0;
                if part == MenuPart::Online {
                    let label = "taiko.rs";
                    let lw = Canvas::text_width(sub_size, label);
                    c.text(
                        x + 12.0,
                        line - sub_size / 2.0,
                        sub_size,
                        rgba(0x7a7a96, 1.0),
                        label,
                    );
                    let lx = x + 18.0 + lw;
                    c.rect(lx, line, x + bw - 8.0 - lx, 1.0, rgba(0x34344a, 1.0));
                } else {
                    c.rect(x + 8.0, line, bw - 16.0, 1.0, rgba(0x34344a, 1.0));
                }
                ry += part_gap(part);
            }
            let danger = part == MenuPart::Delete;
            let colour = if danger {
                crate::style::DANGER
            } else {
                0xffffff
            };
            let (rx, rw, rh) = (x + 4.0, bw - 8.0, row - 2.0);
            let text_y = ry + (rh - size) / 2.0;
            if first.scope.is_none() {
                if c.hovered(rx, ry, rw, rh) || m.cursor == Some(r.start) {
                    c.round_rect(
                        [rx, ry],
                        [rw, rh],
                        4.0,
                        rgba(0x34344a, 1.0),
                        rgba(accent(), 1.0),
                        1.0,
                    );
                }
                c.hit(rx, ry, rw, rh, Hit::SongMenu(r.start));
                c.text(
                    x + 12.0,
                    text_y,
                    size,
                    rgba(colour, 1.0),
                    &Canvas::fit(size, bw - 20.0, &first.label),
                );
                ry += row;
                continue;
            }
            let right = x + bw - 8.0;
            let chip_x = |s: MenuScope| match s {
                MenuScope::Set => right - chip_w,
                MenuScope::Difficulty => right - chip_w * 2.0 - 4.0,
            };
            c.text(
                x + 12.0,
                text_y,
                size,
                rgba(colour, 1.0),
                &Canvas::fit(size, right - chip_w * 2.0 - 8.0 - (x + 12.0), &first.label),
            );
            for k in r {
                let it = &items[k];
                let Some(scope) = it.scope else { continue };
                let (cx, cy, ch) = (chip_x(scope), ry + 1.0, rh - 2.0);
                let hover = c.hovered(cx, cy, chip_w, ch) || m.cursor == Some(k);
                let lit = match it.action {
                    MenuAction::Epic(..) => 0x9b7bff,
                    _ => 0xff66aa,
                };
                let (fill, border) = match (it.on, hover, danger) {
                    (true, false, _) => (rgba(lit, 0.85), rgba(lit, 1.0)),
                    (true, true, _) => (rgba(lit, 0.55), rgba(0xffffff, 1.0)),
                    (false, true, true) => (
                        rgba(crate::style::DANGER, 0.3),
                        rgba(crate::style::DANGER, 1.0),
                    ),
                    (false, true, false) => (rgba(0x34344a, 1.0), rgba(accent(), 1.0)),
                    (false, false, true) => (rgba(0x1d1d27, 1.0), rgba(crate::style::DANGER, 0.55)),
                    (false, false, false) => (rgba(0x1d1d27, 1.0), rgba(0x4a4a60, 1.0)),
                };
                c.round_rect([cx, cy], [chip_w, ch], 4.0, fill, border, 1.0);
                c.hit(cx, cy, chip_w, ch, Hit::SongMenu(k));
                let label = scope.label();
                let lw = Canvas::text_width(size, label);
                c.text(
                    cx + (chip_w - lw) / 2.0,
                    cy + (ch - size) / 2.0,
                    size,
                    rgba(if it.on { 0xffffff } else { colour }, 1.0),
                    label,
                );
            }
            ry += row;
        }
    }

    fn draw_picker(&self, c: &mut Canvas, cursor: usize) {
        let phone = crate::mobile::active();
        let (row, size) = if phone { (40.0, 12.0) } else { (18.0, 7.0) };
        let w = c.width;
        c.rect(0.0, 0.0, w, 480.0, rgba(0x000000, 0.5));
        let (title, rows, hint) = self.picker_rows();
        let (bw, max_h) = if phone {
            (440.0, 472.0)
        } else {
            (320.0, 380.0)
        };
        let bh = (rows.len() as f32 * row + if phone { 46.0 } else { 56.0 }).min(max_h);
        let (bx, by) = ((w - bw) / 2.0, (480.0 - bh) / 2.0);
        c.round_rect(
            [bx, by],
            [bw, bh],
            8.0,
            rgba(crate::style::PANEL_COLD, 0.98),
            rgba(crate::style::tone::EDGE, 1.0),
            crate::style::tone::LINE,
        );
        let title_size = if phone { 12.0 } else { 9.0 };
        c.text(
            bx + 14.0,
            by + 12.0,
            title_size,
            rgba(0xffffff, 1.0),
            &Canvas::fit(title_size, bw - 28.0, &title),
        );
        let (top, view) = if phone {
            (by + 38.0, bh - 44.0)
        } else {
            (by + 32.0, bh - 50.0)
        };
        let scroll = (cursor as f32 * row - view / 2.0)
            .clamp(0.0, (rows.len() as f32 * row - view).max(0.0));
        for (i, label) in rows.iter().enumerate() {
            let y = top + i as f32 * row - scroll;
            if y < top - 1.0 || y + row > top + view + 1.0 {
                continue;
            }
            let selected = i == cursor;
            let (label, mark, more) = (&label.0, label.1, label.2);
            let hover = c.hovered(bx + 8.0, y, bw - 16.0, row - 2.0);
            if selected || hover {
                c.round_rect(
                    [bx + 8.0, y],
                    [bw - 16.0, row - 2.0],
                    4.0,
                    rgba(0x34344a, 1.0),
                    rgba(if selected { accent() } else { 0x3a3a4e }, 1.0),
                    1.0,
                );
            }
            c.hit(bx + 8.0, y, bw - 16.0, row, Hit::PickRow(i));
            let more_w = if more { row.max(28.0) } else { 0.0 };
            if more {
                let mx = bx + bw - 8.0 - more_w;
                c.hit(mx, y, more_w, row, Hit::PickRowMore(i));
                c.text_centered(
                    mx + more_w / 2.0,
                    y + (row - 2.0 - size) / 2.0,
                    size,
                    rgba(0x9a9ab0, 1.0),
                    "...",
                );
            }
            let shown_w = mark.map_or(0.0, |m| Canvas::text_width(size, m) + 10.0) + more_w;
            let ty = y + (row - 2.0 - size) / 2.0;
            c.text(
                bx + 20.0,
                ty,
                size,
                rgba(if selected { 0xffffff } else { 0xc8c8d8 }, 1.0),
                &Canvas::fit(size, bw - 40.0 - shown_w, label),
            );
            if let Some(mark) = mark {
                c.text_right(bx + bw - 20.0 - more_w, ty, size, rgba(0x86E05A, 1.0), mark);
            }
        }
        if !phone {
            c.text_centered(
                w / 2.0,
                by + bh - 11.0,
                6.0,
                rgba(0x6f6f86, 1.0),
                &Canvas::fit(6.0, bw - 24.0, hint),
            );
        }
    }

    pub fn picker_len(&self) -> usize {
        self.picker_rows().1.len()
    }

    /// How many collections are the player's own (they come first).
    pub fn own_collections(&self) -> usize {
        self.collections.iter().take_while(|c| c.own).count()
    }

    pub fn picker_rows(&self) -> (String, Vec<PickRow>, &'static str) {
        let new = || {
            (
                tr!(
                    "+ New collection",
                    "+ 新しいコレクション",
                    "+ Новая коллекция"
                )
                .to_string(),
                None,
                false,
            )
        };
        let count = |c: &Shown| {
            let n = c.maps.len();
            let mut label = match c.missing {
                0 => format!("{}  ({n})", c.name),
                m => {
                    let name = &c.name;
                    tr!("{name}  ({n}, {m} not here)", "{name}  （{n} 件、{m} 件が未取得）", "{name}  ({n}, отсутствуют {m})"; [] [name, n, m])
                }
            };
            if !c.own {
                label += "  osu!";
            }
            label
        };
        match &self.list {
            PickList::Collections => (
                tr!("Collections", "コレクション", "Коллекции").into(),
                std::iter::once((
                    tr!("All songs", "全曲", "Все песни").to_string(),
                    self.collection.is_none().then_some(tr!("shown", "表示中", "открыта")),
                    false,
                ))
                .chain(self.collections.iter().enumerate().map(|(k, c)| {
                    (
                        count(c),
                        (self.collection == Some(k)).then_some(tr!("shown", "表示中", "открыта")),
                        true,
                    )
                }))
                .chain(std::iter::once(new()))
                .chain(
                    self.can_export
                        .then(|| (tr!("Export my collections to osu!", "コレクションを osu! にエクスポート", "Экспортировать коллекции в osu!").to_string(), None, false)),
                )
                .collect(),
                tr!("Enter show   Tab more   F2 rename   Del delete", "Enter 表示   Tab 詳細   F2 名前変更   Del 削除", "Enter открыть   Tab ещё   F2 переименовать   Del удалить"),
            ),
            PickList::AddTo(maps) => (
                if maps.len() == 1 {
                    tr!("Put the difficulty in", "譜面をコレクションに追加", "Добавить сложность в коллекцию").into()
                } else {
                    tr!("Put the song in", "曲をコレクションに追加", "Добавить песню в коллекцию").into()
                },
                self.collections[..self.own_collections()]
                    .iter()
                    .map(|c| {
                        let all = maps.iter().all(|i| c.maps.contains(i));
                        (count(c), all.then_some(tr!("in it", "追加済み", "добавлено")), false)
                    })
                    .chain(std::iter::once(new()))
                    .collect(),
                tr!("Enter/click puts it in (or takes it out)   Esc close", "Enter/クリックで追加または削除   Esc 閉じる", "Enter или клик добавляет или убирает   Esc закрывает"),
            ),
            PickList::Manage(k) => {
                let Some(c) = self.collections.get(*k) else {
                    return (String::new(), Vec::new(), "");
                };
                let rows: &[&str] = if c.own {
                    &[tr!("Rename", "名前を変更", "Переименовать"), tr!("Move up", "上へ移動", "Поднять"), tr!("Move down", "下へ移動", "Опустить"), tr!("Delete", "削除", "Удалить")]
                } else {
                    &[tr!("Copy to my collections", "自分のコレクションにコピー", "Скопировать в мои коллекции")]
                };
                let mut rows: Vec<PickRow> =
                    rows.iter().map(|r| (r.to_string(), None, false)).collect();
                if c.missing > 0 {
                    rows.push((
                        match c.missing {
                            1 => tr!("Download the map not here", "見つからない譜面をダウンロード", "Скачать отсутствующую карту").into(),
                            n => tr!("Download the {n} maps not here", "見つからない譜面 {n} 件をダウンロード", "Скачать отсутствующие карты ({n})"; [] [n]),
                        },
                        None,
                        false,
                    ));
                }
                (c.name.clone(), rows, tr!("Enter/click   Esc back", "Enter/クリック   Esc 戻る", "Enter или клик   Esc назад"))
            }
            PickList::Export => (
                tr!("Put your collections in osu!?", "コレクションを osu! に追加しますか？", "Добавить коллекции в osu!?").into(),
                vec![
                    (
                        tr!("Export (osu!'s stay; the old file is kept as collection.db.bak)", "エクスポート（osu! のコレクションは維持。古いファイルは collection.db.bak に保存）", "Экспортировать (коллекции osu! останутся, старый файл сохранится как collection.db.bak)").into(),
                        None,
                        false,
                    ),
                    (tr!("Cancel", "キャンセル", "Отмена").into(), None, false),
                ],
                tr!("With osu! closed   Enter/click   Esc cancel", "osu! を閉じて Enter/クリック   Esc キャンセル", "Закройте osu!   Enter или клик   Esc отменить"),
            ),
            PickList::Delete(k) => {
                let Some(c) = self.collections.get(*k) else {
                    return (String::new(), Vec::new(), "");
                };
                let name = &c.name;
                (
                    tr!("Delete {name}?", "{name} を削除しますか？", "Удалить «{name}»?"; [] [name]),
                    vec![
                        (
                            match c.maps.len() {
                                1 => tr!("Delete it (1 map; the map stays)", "コレクションを削除（譜面 1 件は残ります）", "Удалить коллекцию (карта останется)").to_string(),
                                n => tr!("Delete it ({n} maps; the maps stay)", "コレクションを削除（譜面 {n} 件は残ります）", "Удалить коллекцию (карт останется {n})"; [] [n]),
                            },
                            None,
                            false,
                        ),
                        (tr!("Keep it", "残す", "Оставить").into(), None, false),
                    ],
                    tr!("Enter/click   Esc keep it", "Enter/クリック   Esc 残す", "Enter или клик   Esc оставить"),
                )
            }
        }
    }
}
