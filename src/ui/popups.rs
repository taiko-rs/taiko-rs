use crate::hit::{Canvas, Hit};
use crate::library::Entry;
use crate::render::{accent, rgba};

use super::select::Select;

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
