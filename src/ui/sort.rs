use crate::library::Entry;

use super::lens::{self, Facets, Order, Source};
use super::list_layout::{ListLayout, Section};
use super::popups::{SetUpdate, loved_here};
use super::select::{ListAnim, Select, View, WHEEL_TAU};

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

pub(super) fn star_heading(stars: f64) -> i64 {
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
        LOVED_HERE => ("Loved here", 0xff66aa),
        PENDING | GRAVEYARD => ("Pending / Graveyard", 0xb0a06a),
        NOT_SUBMITTED => ("Not submitted", 0x8a8aa0),
        CUSTOM => ("taiko.rs custom", 0x9b6cff),
        CUSTOM_APPROVED => ("Custom, approved", 0x4fd1b0),
        TJA => ("TJA charts", TJA_COLOUR),
        _ => ("Status not known yet", 0x8a8aa0),
    }
}

impl Select {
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

    pub(super) fn custom_id(&self, e: &Entry) -> Option<u32> {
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

    pub(super) fn status_of(&self, e: &Entry) -> u8 {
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
            Some(_) if loved_here(&self.server_loved, e) => crate::search::LOVED_HERE,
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

    pub(super) fn cursor_section(&self) -> Option<usize> {
        self.group_of.get(self.cursor).map(|&g| self.section_of[g])
    }

    fn starts_open(&self) -> bool {
        !self.filter.is_empty() || matches!(self.sort, SortMode::Artist | SortMode::Title)
    }

    fn label_open(&self, label: &str) -> bool {
        !self.headings || self.starts_open() != self.flipped.contains(label)
    }

    pub(super) fn split_difficulties(&self) -> bool {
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

    pub(super) fn section_open(&self, s: usize) -> bool {
        self.label_open(&self.sections[s].label)
    }

    pub(super) fn open_cursor_section(&mut self) {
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
}
