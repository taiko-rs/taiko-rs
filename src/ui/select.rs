use winit::keyboard::KeyCode;

use crate::library::Entry;
use crate::render::Glide;

use super::lens::{Facets, Filters, LensUi, Source, Tabs};
use super::list_layout::Section;
use super::popups::{
    DeleteAsk, MoveAsk, Naming, PickList, ServerEpic, ServerLoved, SetUpdate, Shown, SongMenu,
};
use super::sort::SortMode;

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
    pub(super) pinned: std::collections::HashSet<std::path::PathBuf>,
    pub(super) pinned_view: View,
    pub(super) drag: Option<ListDrag>,
    pub(super) visible: Vec<usize>,
    pub(super) groups: Vec<std::ops::Range<usize>>,
    pub(super) group_of: Vec<usize>,
    pub(super) sections: Vec<Section>,
    pub(super) section_of: Vec<usize>,
    pub(super) flipped: std::collections::HashSet<String>,
    pub(super) flipped_before_search: Option<std::collections::HashSet<String>>,
    pub(super) open_for: SortMode,
    pub headings: bool,
    pub tabs: Tabs,
    /// Maps from each source (`Source::index`; all at 0) the list could show: not counting
    /// converts while they're hidden.
    pub source_maps: [usize; 4],
    /// What each source's tab lists, the search and filters as they are (all at 0).
    pub source_listed: [usize; 4],
    pub facets: Facets,
    pub lens_ui: Option<LensUi>,
    pub(super) source_switched: Option<std::time::Instant>,
    pub(super) song_count: usize,
    pub(super) cursor_label: Option<String>,
    pub(super) auto_open: Option<String>,
    pub(super) closed_at: Option<usize>,
    pub(super) row_value: Vec<f64>,
    pub(super) cursor: usize,
    pub(super) scroll: f32,
    pub(super) anim: ListAnim,
    pub(super) remembered: std::collections::HashMap<std::path::PathBuf, usize>,
    pub(super) hardest_pending: Option<usize>,
    pub(super) free: Option<FreeScroll>,
    pub(super) scroll_max: f32,
    pub(super) thumb: f32,
    pub scrubbing: Option<f32>,
    pub(super) hold_pictures: bool,
    pub(super) flying: bool,
    pub(super) seen_scroll: Option<f32>,
    pub(super) scroll_speed: f32,
    /// How far the routes behind lean away from the pointer now (virtual units, eased).
    pub parallax: [f32; 2],
    pub(super) random_history: Vec<usize>,
    pub(super) rng: u64,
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

pub(super) type View = (String, Option<usize>, bool, Source, Filters);

#[derive(Default)]
pub(super) struct ListAnim {
    pub(super) cursor: Option<usize>,
    pub(super) start: Option<std::time::Instant>,
    pub(super) scroll_from: f32,
    pub(super) outline_from: f32,
    pub(super) open: Option<usize>,
    pub(super) open_from: f32,
    pub(super) closing: Option<usize>,
    pub(super) closing_from: f32,
    pub(super) scroll: f32,
    pub(super) outline: f32,
    pub(super) open_now: f32,
    pub(super) closing_now: f32,
    pub(super) ms: f32,
    pub(super) card_light: std::collections::HashMap<usize, f32>,
    pub(super) covers: std::collections::HashMap<String, std::time::Instant>,
    pub(super) last_start: Option<std::time::Instant>,
    pub(super) landed: Option<usize>,
    pub(super) flash: Option<std::time::Instant>,
    pub(super) opened_at: Option<(usize, std::time::Instant)>,
}

pub(super) struct ListDrag {
    pub(super) scroll: f32,
    pub(super) now: f32,
    pub(super) samples: std::collections::VecDeque<(std::time::Instant, f32)>,
}

pub(super) struct FreeScroll {
    pub(super) glide: Glide,
    pub(super) tau: f32,
    pub(super) song: Option<std::path::PathBuf>,
}

pub(super) const WHEEL_STEP: f32 = SONG_ROW_H * 3.0;
pub(super) const WHEEL_TAU: f32 = 110.0;
pub(super) const WHEEL_TAU_CLASSIC: f32 = 45.0;
pub(super) const WHEEL_END_BUMP: f32 = 10.0;
pub(super) const FROM_FREE_MS: (f32, f32) = (260.0, 520.0);
pub(super) const SCRUB_TAU: f32 = 20.0;
pub(super) const THROW_TAU: f32 = 130.0;

pub(super) const LIST_ANIM_MS: f32 = 200.0;
pub(super) const LIST_TOP_LEGACY: f32 = 86.0;
pub(super) const LIST_TOP: f32 = 60.0;
pub(super) const LIST_TOP_CLASSIC: f32 = 52.0;
pub(super) const SEARCH_ROW_CLASSIC: f32 = 20.0;
pub(crate) const SEARCH_ROW: f32 = 28.0;
pub(crate) const SEARCH_STRIP_PAD: f32 = 4.0;
pub use crate::config::LIST_SHARE;
pub(super) const LIST_MIN: f32 = 260.0;
pub(super) const PANEL_MIN: f32 = 220.0;
pub(super) const LIST_MIN_UI: f32 = 360.0;
pub(super) const PANEL_MIN_UI: f32 = 420.0;
pub(super) const LIST_MAX_UI: f32 = 580.0;
pub const SONG_ROW_H: f32 = 34.0;
pub(super) const DIFF_ROW_H: f32 = 22.0;
pub(super) const SECTION_ROW_H: f32 = 20.0;
pub(super) const SONG_ROW_H_UI: f32 = 44.0;
pub(super) const DIFF_ROW_H_UI: f32 = 26.0;
pub(super) const SECTION_ROW_H_UI: f32 = 24.0;

pub(super) const CARD_HOVER: f32 = 4.0;
pub(super) const CARD_DIM: f32 = 0.7;
pub(super) const CARD_RADIUS: f32 = crate::style::radius::CARD;
pub(super) const CARD_EDGE: f32 = 0.18;
pub(super) const DIFF_DROP: f32 = 8.0;
pub(super) const DIFF_CASCADE_MS: f32 = 30.0;
pub(super) const DIFF_CASCADE_SPAN_MS: f32 = 120.0;
pub(super) const COVER_FADE_MS: f32 = 140.0;
pub(super) const DIFF_ROUND: f32 = 4.0;
pub(crate) const CARD_ART: (f32, f32, f32) = (0.32, 0.33, 0.58);
pub(super) const DIFF_BADGE_INSET: f32 = 18.0;
pub(super) const OPEN_EDGE: f32 = 0.5;
pub(super) const OPEN_BRACKETS: f32 = 0.8;
pub(super) const DIFF_LINK_X: f32 = 34.0;
pub(super) const DIFF_LINK_GAP: f32 = 5.0;
pub(super) const EDGE_DIM: f32 = 0.35;
pub(super) const DIFF_BAR_DIM: f32 = 0.35;
pub(super) const PICTURE_SETTLE_MS: f32 = 60.0;
pub(super) const CARD_AHEAD_MS: f32 = 400.0;
pub(super) const CARD_AHEAD_TAU: f32 = 80.0;
pub(super) const FLYING_SPEED: f32 = 0.05;

pub(super) const ARC_STRAIGHT: f32 = 0.12;
pub(crate) const WAVE_MAX: f32 = 16.0;
pub(super) const ARC_FADE: f32 = 0.3;
pub(super) const ARC_FADE_REACH: f32 = 0.5;
pub(super) const LAND_FLASH_MS: f32 = 300.0;
pub(super) const LAND_FLASH_GROW: f32 = 6.0;

pub(crate) fn list_wave(cy: f32, top: f32, bottom: f32) -> f32 {
    let half = ((bottom - top) / 2.0).max(1.0);
    let d = ((cy - (top + bottom) / 2.0) / half).clamp(-1.0, 1.0);
    WAVE_MAX * d * d
}

pub(super) const LIST_BOTTOM_LEGACY: f32 = 440.0;
pub(super) const LIST_BOTTOM: f32 = 454.0;
pub(crate) const FOOT_ROW_H: f32 = 50.0;
pub(crate) const FOOT_ROW_INSET: f32 = 8.0;
pub(super) const LIST_BOTTOM_BANNER: f32 = 432.0;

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

    pub(super) fn selected_folder<'a>(&self, library: &'a [Entry]) -> Option<&'a std::path::Path> {
        self.selected().map(|i| library[i].set_key())
    }

    pub(super) fn free(&mut self, library: &[Entry], tau: f32) -> &mut Glide {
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

    pub(super) fn frame_top(&self) -> f32 {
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

    pub(super) fn foot(&self) -> f32 {
        self.height - crate::render::VIRTUAL_HEIGHT
    }

    pub(crate) fn list_top(&self) -> f32 {
        if self.source_tabs().is_empty() {
            self.frame_top()
        } else {
            self.frame_top() + self.source_tab_h() + 3.0
        }
    }

    pub(super) fn column_end(&self) -> f32 {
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

    pub(super) fn cursor_group(&self) -> Option<std::ops::Range<usize>> {
        self.group_of
            .get(self.cursor)
            .map(|&g| self.groups[g].clone())
    }

    pub fn select_path(&mut self, library: &[Entry], path: &std::path::Path) {
        if let Some(pos) = self.visible.iter().position(|&i| library[i].path == path) {
            self.cursor = pos;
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

    pub fn row_map(&self, row: usize) -> Option<usize> {
        self.visible.get(row).copied()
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

    pub fn remember_selection(&mut self, library: &[Entry]) {
        if let Some(&i) = self.visible.get(self.cursor) {
            let song = library[i].set_key();
            if self.remembered.get(song) != Some(&i) {
                self.remembered.insert(song.to_path_buf(), i);
            }
        }
    }
}
