use crate::hit::{Canvas, Hit};
use crate::library::Entry;
use crate::render::{accent, progress, rgba};

use super::lens::{self, Order, course_colour};
use super::list_layout::ListLayout;
use super::popups::SetUpdate;
use super::select::{
    ARC_FADE, ARC_FADE_REACH, ARC_STRAIGHT, CARD_AHEAD_MS, CARD_AHEAD_TAU, CARD_ART, CARD_DIM,
    CARD_EDGE, CARD_HOVER, CARD_RADIUS, COVER_FADE_MS, DIFF_BADGE_INSET, DIFF_BAR_DIM,
    DIFF_CASCADE_MS, DIFF_CASCADE_SPAN_MS, DIFF_DROP, DIFF_LINK_GAP, DIFF_LINK_X, DIFF_ROUND,
    DIFF_ROW_H, EDGE_DIM, FLYING_SPEED, FOOT_ROW_H, FOOT_ROW_INSET, FROM_FREE_MS, LAND_FLASH_GROW,
    LAND_FLASH_MS, LIST_ANIM_MS, ListAnim, OPEN_BRACKETS, OPEN_EDGE, PICTURE_SETTLE_MS,
    SECTION_ROW_H, SONG_ROW_H, Select, list_wave,
};
use super::sort::SortMode;

impl Select {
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
}

pub(super) fn shared_cap(widths: &[f32], total: f32) -> f32 {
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
