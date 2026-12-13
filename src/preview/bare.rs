use std::path::Path;
use std::time::Duration;

use crate::hit::{Canvas, Hit};
use crate::library::Entry;
use crate::render::rgba;

use super::panel::{fit_size, fitting_size, left_out_label, wrap};
use super::playback::{DEBOUNCE, background_path};
use super::timeline::fmt_time;
use super::types::{Details, Preview};

/// A part of the bare details coming in (`Preview::enter`): how long it takes and how far right
/// of its place it starts.
const ENTER_MS: f32 = 180.0;
const ENTER_SHIFT: f32 = 8.0;
/// When the pp row (and the Leaderboard chip ending it) comes in after a song is picked.
const PP_ENTER_MS: f32 = 260.0;
/// The details of the song before a change go out as the new ones come in: `LEAVE_SHIFT`
/// to the left and faded out over `LEAVE_MS`.
const LEAVE_MS: f32 = 80.0;
const LEAVE_SHIFT: f32 = 6.0;

/// How quickly a shown rating or pp counts to a new song's (`follow`, a time constant in ms).
const COUNT_TAU: f32 = 60.0;

/// `shown` following `target`: counting to it (`COUNT_TAU`), there at once from nothing or
/// without animations. With no target it keeps its value, for the next one to count from, and
/// gives nothing.
pub(super) fn follow(shown: &mut Option<f32>, target: Option<f32>, dt_ms: f32) -> Option<f32> {
    let t = target?;
    match shown {
        Some(v) if crate::render::animations() => {
            crate::render::approach(v, t, dt_ms, COUNT_TAU);
            if (*v - t).abs() < 0.005 {
                *v = t;
            }
        }
        _ => *shown = Some(t),
    }
    *shown
}

/// `follow` for the three full-combo pp values.
pub(super) fn follow_pp(
    shown: &mut Option<[f64; 3]>,
    target: Option<[f64; 3]>,
    dt_ms: f32,
) -> Option<[f64; 3]> {
    let t = target?;
    match shown {
        Some(v) if crate::render::animations() => {
            let k = 1.0 - (-f64::from(dt_ms) / f64::from(COUNT_TAU)).exp();
            for (v, t) in v.iter_mut().zip(t) {
                *v += (t - *v) * k;
                if (*v - t).abs() < 0.5 {
                    *v = t;
                }
            }
        }
        _ => *shown = Some(t),
    }
    *shown
}

impl Preview {
    /// The details in song select's main menu look at `[x, y, w]` (`l` laid out for them):
    /// a banner of the map's picture fading out downwards with the title and the artist over
    /// it, the mapper's line (with the EPIC pill, the status, the heart at its right), the
    /// difficulty as a chip in its rating's colour beside its rating pill, the stats as tiles
    /// (a caption over a value), Don and Kat as one bar split in proportion, and the pp as
    /// three chips. Returns where the OD tile's hit windows go when it's under the pointer.
    pub(super) fn draw_bare_details(
        &mut self,
        c: &mut Canvas,
        e: &Entry,
        l: &Bare,
        [x, y, w]: [f32; 3],
        shown: &BareShown,
    ) -> Option<(f32, f32)> {
        use crate::style::{Surface, ink, role, space, surface, surface_fill, text};
        let (lx, iw) = (x + 14.0, w - 28.0);
        let split = self.split.is_some();
        // Split, a tall banner for the picture to show, the title, the artist and the
        // difficulty's row down at its foot; else a short one, the title near its top.
        let (banner_h, look) = if split {
            (SPLIT_BANNER_H, SPLIT_BANNER)
        } else {
            (BANNER_H, BANNER_LOOK)
        };
        self.draw_banner(c, e, [x, y, w, banner_h], look);
        // A song picked on its own comes in a part at a time, from the title down (`enter`).
        let mut cy = if split {
            y + banner_h - SPLIT_BANNER_FOOT - l.banner_text_h()
        } else {
            y + BANNER_TOP
        };
        let part = c.shapes.len();
        for line in &l.title {
            shadowed_text(c, lx, cy, l.title_size, rgba(ink::PRIMARY, 1.0), line);
            cy += Canvas::text_height(l.title_size) + 4.0;
        }
        self.enter(c, part, 0.0);
        let part = c.shapes.len();
        let artist = rgba(ink::SECONDARY, 1.0);
        shadowed_text(c, lx, cy, l.artist_size, artist, &l.artist);
        cy += Canvas::text_height(l.artist_size) + 6.0;
        self.enter(c, part, 40.0);
        let part = c.shapes.len();

        if split {
            self.draw_compact_row(c, e, [x, cy, w], shown);
            // The stats under the banner, a little room over them.
            cy = y + banner_h + COMPACT_TOP;
        } else {
            // The mapper's line: the EPIC pill (bumping on the beat) or the status at its right,
            // the heart left of that.
            self.epic_at = None;
            let mut right = x + w - 14.0;
            if self.epic {
                let pw = crate::epic::pill_width();
                right -= pw;
                crate::epic::pill(c, right, cy, 1.0, crate::style::pulse());
                self.epic_at = Some([right, cy]);
                right -= 8.0;
            } else if let Some((label, col)) = shown.status.filter(|s| !s.0.is_empty()) {
                let cw = Canvas::text_width(text::CAPTION, label) + 12.0;
                right -= cw;
                let fill = rgba(col, 0.22);
                c.round_rect([right, cy], [cw, MAPPER_H], MAPPER_H / 2.0, fill, fill, 0.0);
                let ty = cy + (MAPPER_H - Canvas::text_height(text::CAPTION)) / 2.0;
                c.text_centered(right + cw / 2.0, ty, text::CAPTION, rgba(col, 1.0), label);
                right -= 8.0;
            }
            if let Some(liked) = shown.liked {
                const HEART_W: f32 = 16.0;
                right -= HEART_W;
                let hover = c.hovered(right, cy, HEART_W, MAPPER_H);
                let colour = match (liked, hover) {
                    (true, _) => 0xff5fa2,
                    (false, true) => ink::SECONDARY,
                    (false, false) => ink::CAPTION,
                };
                crate::player::draw_heart(c, right + 3.5, cy + 2.5, 1.0, colour);
                c.hit(right, cy, HEART_W, MAPPER_H, Hit::SelectLike);
                right -= 6.0;
            }
            let ty = cy + (MAPPER_H - Canvas::text_height(text::BODY)) / 2.0;
            // No mapper given (a TJA chart without MAKER): no empty "mapped by".
            if !e.meta.creator.trim().is_empty() {
                let by = tr!("mapped by ", "譜面: ", "маппер: ");
                let bw = c.text(lx, ty, text::BODY, rgba(ink::CAPTION, 1.0), by);
                let name = Canvas::fit(text::BODY, (right - lx - bw).max(0.0), &e.meta.creator);
                c.text(lx + bw, ty, text::BODY, rgba(ink::PRIMARY, 1.0), &name);
            }
            cy += MAPPER_H + BLOCK_GAP;
            self.enter(c, part, 70.0);

            // The difficulty: a chip of its rating's colour, its rating pill at the right. The
            // rating counts from the last song's to this one's; while it's being worked out, a
            // skeleton stands in the pill's place.
            let part = c.shapes.len();
            let level = e.meta.level;
            let stars = follow(&mut self.stars_shown, shown.stars, c.dt_ms);
            let pill_w = if level.is_none() && stars.is_none() {
                let pw = Canvas::text_width(text::HEADING, "0.00") + text::HEADING * 1.6 + 6.0;
                let ph = text::HEADING + 6.0;
                crate::style::skeleton(c, [x + w - 14.0 - pw, cy + 3.0, pw, ph], ph / 2.0);
                pw
            } else {
                crate::style::star_chip(c, x + w - 14.0, cy + 3.0, text::HEADING, level, stars)
            };
            let chip = role::rating(level, stars);
            let luma = 0.299 * (chip >> 16 & 0xff) as f32
                + 0.587 * (chip >> 8 & 0xff) as f32
                + 0.114 * (chip & 0xff) as f32;
            let chip_ink = if luma > 140.0 { 0x15151d } else { ink::PRIMARY };
            let room = (iw - pill_w - space::SECTION - 16.0).max(0.0);
            let name = Canvas::fit(text::BODY, room, &e.meta.version);
            let cw = Canvas::text_width(text::BODY, &name) + 16.0;
            let fill = rgba(chip, 1.0);
            c.round_rect(
                [lx, cy],
                [cw, CHIP_H],
                crate::style::radius::SMALL,
                fill,
                fill,
                0.0,
            );
            let ty = cy + (CHIP_H - Canvas::text_height(text::BODY)) / 2.0;
            c.text(lx + 8.0, ty, text::BODY, rgba(chip_ink, 1.0), &name);
            cy += CHIP_H + BLOCK_GAP;
            self.enter(c, part, 100.0);
        }
        // The map's name and difficulty, the stats, the pp and the preview: sections split by
        // a line of the panels' edge, each coming in with what's under it.
        let divider = |c: &mut Canvas, at: f32| {
            let at = crate::render::snap_to_grid(at);
            c.rect(
                lx,
                at,
                iw,
                crate::style::tone::LINE,
                rgba(crate::style::tone::EDGE, 1.0),
            );
        };
        // Compact, the stats, Don and Kat's bar and the pp have more room between them (their
        // text kept small), each line in the middle of its gap.
        let gap = if split { COMPACT_GAP } else { BLOCK_GAP };
        let part = c.shapes.len();
        let above = if split { COMPACT_TOP } else { BLOCK_GAP };
        divider(c, cy - above / 2.0);
        self.enter(c, part, 130.0);

        // The stats as tiles: a caption over its value. OD and HP are known at once, the rest when
        // the map is read (they fade in with it).
        let display_rate = self.display_rate();
        let speed = display_rate.max(0.01);
        let od = crate::beatmap::od_at_rate(
            self.mods.od_with(e.meta.od, crate::od_override::get()),
            display_rate,
        );
        let hp = self.mods.hp(e.meta.hp);
        let d = shown.details;
        let mut tiles: Vec<(&str, String, f32)> = vec![
            (tr!("OD", "OD", "OD"), format!("{od:.1}"), 1.0),
            (tr!("HP", "HP", "HP"), format!("{hp:.1}"), 1.0),
        ];
        let later = |v: Option<String>| v.unwrap_or_default();
        tiles.push((
            tr!("BPM", "BPM", "BPM"),
            later(d.map(|d| {
                if (d.bpm.1 - d.bpm.0).abs() < 0.5 {
                    format!("{:.0}", d.bpm.0 * speed)
                } else {
                    format!("{:.0}-{:.0}", d.bpm.0 * speed, d.bpm.1 * speed)
                }
            })),
            shown.fade,
        ));
        tiles.push((
            tr!("LENGTH", "長さ", "ДЛИНА"),
            later(d.map(|d| fmt_time(d.length_ms / speed))),
            shown.fade,
        ));
        tiles.push((
            tr!("NOTES", "ノーツ", "НОТЫ"),
            later(d.map(|d| (d.dons + d.kats).to_string())),
            shown.fade,
        ));
        if self.map_offset != 0.0 {
            let offset = format!("{:+.0}", self.map_offset);
            tiles.push((tr!("OFFSET", "オフセット", "ОФФСЕТ"), offset, 1.0));
        }
        let mut od_hovered = None;
        if self.split.is_some() {
            // Compact: one dense line, each a caption and its value, the cells even across it.
            let line_h = stat_line_h();
            let cell = iw / tiles.len() as f32;
            for (k, (caption, value, alpha)) in tiles.iter().enumerate() {
                let part = c.shapes.len();
                let tx = lx + k as f32 * cell;
                let mid = cy + line_h / 2.0;
                let caption = Canvas::fit(text::CAPTION, cell * 0.5, caption);
                let cw = c.text(
                    tx,
                    Canvas::text_y_mid(mid, text::CAPTION),
                    text::CAPTION,
                    rgba(ink::CAPTION, 1.0),
                    &caption,
                );
                let vx = tx + cw + STAT_LINE_GAP;
                let room = (tx + cell - STAT_LINE_GAP - vx).max(0.0);
                let size = fit_size(value, room);
                let value = Canvas::fit(size, room, value);
                c.text(
                    vx,
                    Canvas::text_y_mid(mid, size),
                    size,
                    rgba(ink::PRIMARY, *alpha),
                    &value,
                );
                // A value still being read: a skeleton where it goes.
                if value.is_empty() && d.is_none() {
                    let vh = Canvas::text_height(text::BODY);
                    let sw = (room * 0.6).min(28.0);
                    crate::style::skeleton(c, [vx, mid - vh / 2.0, sw, vh], 2.0);
                }
                if k == 0 && c.hovered(tx, cy, cell, line_h) {
                    od_hovered = Some((tx, cy + line_h));
                }
                self.enter(c, part, 130.0 + 25.0 * k as f32);
            }
            cy += line_h + gap;
        } else {
            let n = tiles.len() as f32;
            let tile_h = tile_h();
            let tw = (iw - (n - 1.0) * space::CARD_GAP) / n;
            for (k, (caption, value, alpha)) in tiles.iter().enumerate() {
                let part = c.shapes.len();
                let tx = lx + k as f32 * (tw + space::CARD_GAP);
                crate::style::tile(
                    c,
                    [tx, cy, tw, tile_h],
                    crate::style::radius::SMALL,
                    Surface::Raised,
                );
                // Caption and value in the tile's middle: the columns even across the row, no
                // empty run right of a short value.
                let room = tw - 12.0;
                let mid = tx + tw / 2.0;
                let caption = Canvas::fit(text::CAPTION, room, caption);
                c.text_centered(
                    mid,
                    Canvas::text_y_at(cy + TILE_PAD, text::CAPTION),
                    text::CAPTION,
                    rgba(ink::CAPTION, 1.0),
                    &caption,
                );
                // A value too long for its tile (a BPM range) gets smaller rather than cut short,
                // on the same baseline.
                let size = fitting_size(value, room);
                let value = Canvas::fit(size, room, value);
                let value_top = cy + tile_h - TILE_PAD - Canvas::text_height(text::HEADING);
                let drop = Canvas::text_height(text::HEADING) - Canvas::text_height(size);
                c.text_centered(
                    mid,
                    Canvas::text_y_at(value_top + drop, size),
                    size,
                    rgba(ink::PRIMARY, *alpha),
                    &value,
                );
                // A value still being read: a skeleton where it goes.
                if value.is_empty() && d.is_none() {
                    let vh = Canvas::text_height(text::HEADING);
                    let sw = room * 0.6;
                    crate::style::skeleton(c, [mid - sw / 2.0, value_top, sw, vh], 2.0);
                }
                if k == 0 && c.hovered(tx, cy, tw, tile_h) {
                    od_hovered = Some((tx, cy + tile_h));
                }
                self.enter(c, part, 130.0 + 25.0 * k as f32);
            }
            cy += tile_h + BLOCK_GAP;
        }

        // Don and Kat as one bar split in proportion, the counts at its ends, rolls and swells
        // between them. Compact (`split`), the pp simulator open takes its place.
        let compact = self.split.is_some();
        let bar_shown = !(compact && self.sim.is_some());
        let part = c.shapes.len();
        let notes = crate::game::note_colours();
        let caption_h = Canvas::text_height(text::CAPTION);
        let bar_y = cy + caption_h + 3.0;
        let cap_y = Canvas::text_y_at(cy, text::CAPTION);
        let bar_h = BAR_H - caption_h - 3.0;
        match d.filter(|d| d.dons + d.kats > 0 && bar_shown) {
            Some(d) => {
                let a = shown.fade;
                let parts = [(d.dons as f32, notes.don()), (d.kats as f32, notes.kat())];
                crate::style::ratio_bar(c, [lx, bar_y, iw, bar_h], &parts, a);
                let quiet = rgba(ink::CAPTION, a);
                let dons = format!("{} {}", d.dons, tr!("DON", "ドン", "ДОН"));
                let kats = format!("{} {}", d.kats, tr!("KAT", "カッ", "КАТ"));
                c.text(lx, cap_y, text::CAPTION, quiet, &dons);
                c.text_right(lx + iw, cap_y, text::CAPTION, quiet, &kats);
                let mut extra = Vec::new();
                if d.rolls > 0 {
                    extra.push(format!("{} {}", d.rolls, tr!("ROLLS", "連打", "РОЛЛЫ")));
                }
                if d.swells > 0 {
                    extra.push(format!("{} {}", d.swells, tr!("SWELLS", "風船", "БАЛЛОНЫ")));
                }
                // Compact, what a TJA course leaves out is said here (no row of its own).
                if let (true, Some(what)) = (compact, shown.left_out) {
                    let room = iw
                        - Canvas::text_width(text::CAPTION, &dons)
                        - Canvas::text_width(text::CAPTION, &kats)
                        - 24.0;
                    let line = format!("{} {what}", left_out_label());
                    let line = Canvas::fit(text::CAPTION, room.max(0.0), &line);
                    let ink = rgba(ink::SECONDARY, a);
                    c.text_centered(lx + iw / 2.0, cap_y, text::CAPTION, ink, &line);
                } else if !extra.is_empty() {
                    c.text_centered(
                        lx + iw / 2.0,
                        cap_y,
                        text::CAPTION,
                        quiet,
                        &extra.join("  "),
                    );
                }
            }
            None if !bar_shown => {}
            None if d.is_none() => crate::style::skeleton(c, [lx, bar_y, iw, bar_h], 0.0),
            None => {
                let fill = surface_fill(Surface::Lifted);
                c.rect(lx, bar_y, iw, bar_h, fill);
            }
        }
        if bar_shown {
            cy += BAR_H + gap;
        }
        self.enter(c, part, 230.0);

        // What a full combo would give, on one button that opens the pp simulator in its place,
        // counting from the last song's; a skeleton while the map is being read.
        let part = c.shapes.len();
        divider(c, cy - gap / 2.0);
        let pp_now = follow_pp(&mut self.pp_shown, self.potential, c.dt_ms);
        let row_w = iw;
        let ty = cy + (PP_H - Canvas::text_height(text::BODY)) / 2.0;
        let pointer = c.mouse;
        let over = |[x, y, w, h]: [f32; 4]| {
            pointer.0 >= x && pointer.0 < x + w && pointer.1 >= y && pointer.1 < y + h
        };
        let button = [lx, cy, row_w, PP_H];
        if let Some(sim) = self.sim {
            // Open: what the play set up below gives, on the same button (it closes it).
            pp_chip(c, button, over(button));
            c.hit(lx, cy, row_w, PP_H, Hit::PpSim);
            // What it is: the play under it works out this pp.
            let what = tr!("PP CALCULATOR", "PP計算", "РАСЧЁТ PP");
            let pp = self
                .sim_pp
                .map_or_else(|| "...".to_string(), |pp| format!("{pp:.0}pp"));
            let pw = Canvas::text_width(text::BODY, &pp);
            // Its name when it fits whole beside the pp.
            if Canvas::text_width(text::CAPTION, what) <= row_w - pw - 24.0 {
                c.text(
                    lx + 8.0,
                    ty + 1.0,
                    text::CAPTION,
                    rgba(ink::SECONDARY, 1.0),
                    what,
                );
            }
            c.text_right(
                lx + row_w - 8.0,
                ty,
                text::BODY,
                rgba(ink::PRIMARY, 1.0),
                &pp,
            );
            // Under it, the play: accuracy and misses, each with its - and +.
            let sy = cy + PP_H + SIM_GAP;
            let half = (iw - space::CARD_GAP) / 2.0;
            let fields = [
                (
                    tr!("ACC", "精度", "ТОЧН."),
                    format!("{:.2}%", sim.accuracy * 100.0),
                ),
                (tr!("MISS", "ミス", "ПРОМАХИ"), sim.misses.to_string()),
            ];
            for (field, (label, value)) in fields.iter().enumerate() {
                let fx = lx + field as f32 * (half + space::CARD_GAP);
                surface(
                    c,
                    [fx, sy, half, PP_H],
                    crate::style::radius::SMALL,
                    Surface::Lifted,
                );
                // The whole field, for the wheel (its - and +, drawn after, take their clicks).
                c.hit(fx, sy, half, PP_H, Hit::PpSimField(field as u8));
                // Its name when there's room for it beside the value and its - and +.
                let bw = 14.0;
                let value_w = Canvas::text_width(text::CAPTION, value) + 8.0;
                let name_w = Canvas::text_width(text::CAPTION, label);
                let lw = if 8.0 + name_w + 6.0 + 2.0 * bw + value_w + 2.0 <= half {
                    c.text(
                        fx + 8.0,
                        ty + PP_H + SIM_GAP + 1.0,
                        text::CAPTION,
                        rgba(ink::CAPTION, 1.0),
                        label,
                    )
                } else {
                    -6.0
                };
                let minus = [fx + 8.0 + lw + 6.0, sy + 2.0, bw, PP_H - 4.0];
                let plus = [fx + half - 2.0 - bw, sy + 2.0, bw, PP_H - 4.0];
                for (dir, mark, [bx, by, bw, bh]) in [(-1, "-", minus), (1, "+", plus)] {
                    let lit = over([bx, sy, bw, PP_H]);
                    let level = if lit {
                        Surface::Lifted
                    } else {
                        Surface::Raised
                    };
                    surface(c, [bx, by, bw, bh], crate::style::radius::SMALL, level);
                    let mw = Canvas::text_width(text::BODY, mark);
                    let ink = if lit { ink::PRIMARY } else { ink::SECONDARY };
                    c.text(
                        bx + (bw - mw) / 2.0,
                        ty + PP_H + SIM_GAP,
                        text::BODY,
                        rgba(ink, 1.0),
                        mark,
                    );
                    c.hit(bx, sy, bw, PP_H, Hit::PpSimStep(field as u8, dir));
                }
                // The value between them, whole.
                let (mx, room) = (minus[0] + bw, plus[0] - minus[0] - bw);
                let size = fit_size(value, room - 4.0);
                let vw = Canvas::text_width(size, value);
                let vy = sy + (PP_H - Canvas::text_height(size)) / 2.0;
                c.text(
                    mx + (room - vw) / 2.0,
                    vy,
                    size,
                    rgba(ink::PRIMARY, 1.0),
                    value,
                );
            }
        } else if let Some(pp) = pp_now {
            // Closed: what a full combo gives at SS, 99% and 98%, every number whole.
            pp_chip(c, button, over(button));
            c.hit(lx, cy, row_w, PP_H, Hit::PpSim);
            // As many as fit whole: a narrow panel leaves out 98%, then 99%.
            let labels = ["SS", "99%", "98%"];
            let least = |k: usize| {
                Canvas::text_width(text::CAPTION, labels[k])
                    + 16.0
                    + Canvas::text_width(text::CAPTION, &format!("{:.0}", pp[k]))
            };
            let shown = (1..=3)
                .rev()
                .find(|&n| (0..n).all(|k| least(k) <= row_w / n as f32))
                .unwrap_or(1);
            let third = row_w / shown as f32;
            for (k, (label, pp)) in labels.into_iter().zip(pp).take(shown).enumerate() {
                let px = lx + k as f32 * third;
                let lw = c.text(
                    px + 8.0,
                    ty + 1.0,
                    text::CAPTION,
                    rgba(ink::CAPTION, 1.0),
                    label,
                );
                let room = third - 12.0 - lw - 4.0;
                let with_unit = format!("{pp:.0}pp");
                let value = if Canvas::text_width(text::BODY, &with_unit) <= room {
                    with_unit
                } else {
                    format!("{pp:.0}")
                };
                let size = fit_size(&value, room);
                let vy = cy + (PP_H - Canvas::text_height(size)) / 2.0;
                c.text(px + 12.0 + lw, vy, size, rgba(ink::PRIMARY, 1.0), &value);
            }
        } else if d.is_none() {
            crate::style::skeleton(c, [lx, cy, row_w, PP_H], crate::style::radius::SMALL);
        }
        if self.sim.is_some() {
            cy += SIM_GAP + PP_H;
        }
        self.enter(c, part, PP_ENTER_MS);
        cy += PP_H;
        if let (true, Some(what), false) = (l.left_out, shown.left_out, compact) {
            cy += 4.0;
            let label = format!("{} ", left_out_label());
            let lw = c.text(
                lx,
                cy,
                text::CAPTION,
                rgba(ink::CAPTION, shown.fade),
                &label,
            );
            let what = Canvas::fit(text::CAPTION, iw - lw, what);
            c.text(
                lx + lw,
                cy,
                text::CAPTION,
                rgba(ink::SECONDARY, shown.fade),
                &what,
            );
        }
        // Under the pp, the line over the preview (in the gap the layout leaves above it); compact,
        // the preview is a section of its own.
        if !compact {
            let part = c.shapes.len();
            divider(c, y + l.head - PREVIEW_GAP / 2.0);
            self.enter(c, part, PP_ENTER_MS);
        }
        od_hovered
    }

    /// The compact details' (`split`) one row under the artist at `[x, y, w]`: the difficulty as
    /// a chip in its rating's colour and who mapped it at the left; the rating badge at the right,
    /// the EPIC pill or the status and the heart left of it. Returns where what's under it starts.
    fn draw_compact_row(
        &mut self,
        c: &mut Canvas,
        e: &Entry,
        [x, y, w]: [f32; 3],
        shown: &BareShown,
    ) -> f32 {
        use crate::style::{ink, role, text};
        let lx = x + 14.0;
        let part = c.shapes.len();
        let mut right = x + w - 14.0;
        let level = e.meta.level;
        let stars = follow(&mut self.stars_shown, shown.stars, c.dt_ms);
        let pill_w = if level.is_none() && stars.is_none() {
            let pw = Canvas::text_width(text::HEADING, "0.00") + text::HEADING * 1.6 + 6.0;
            let ph = text::HEADING + 6.0;
            crate::style::skeleton(c, [right - pw, y, pw, ph], ph / 2.0);
            pw
        } else {
            crate::style::star_chip(c, right, y + 3.0, text::HEADING, level, stars)
        };
        right -= pill_w + 8.0;
        // The small marks on the row's middle line.
        let my = y + (CHIP_H - MAPPER_H) / 2.0;
        self.epic_at = None;
        if self.epic {
            let pw = crate::epic::pill_width();
            right -= pw;
            crate::epic::pill(c, right, my, 1.0, crate::style::pulse());
            self.epic_at = Some([right, my]);
            right -= 8.0;
        } else if let Some((label, col)) = shown.status.filter(|s| !s.0.is_empty()) {
            let cw = Canvas::text_width(text::CAPTION, label) + 12.0;
            right -= cw;
            crate::style::badge(c, [right, my, cw, MAPPER_H], col);
            let ty = Canvas::text_y_mid(my + MAPPER_H / 2.0, text::CAPTION);
            let ink = rgba(crate::style::badge_ink(col), 1.0);
            c.text_centered(right + cw / 2.0, ty, text::CAPTION, ink, label);
            right -= 8.0;
        }
        if let Some(liked) = shown.liked {
            const HEART_W: f32 = 16.0;
            right -= HEART_W;
            let hover = c.hovered(right, my, HEART_W, MAPPER_H);
            let colour = match (liked, hover) {
                (true, _) => 0xff5fa2,
                (false, true) => ink::SECONDARY,
                (false, false) => ink::CAPTION,
            };
            crate::player::draw_heart(c, right + 3.5, my + 2.5, 1.0, colour);
            c.hit(right, my, HEART_W, MAPPER_H, Hit::SelectLike);
            right -= 6.0;
        }
        // The difficulty: a badge as the rating's (a dark tint of its colour, a line of it round,
        // its name in it), up to most of the room left.
        let chip = role::rating(level, stars);
        let room = (right - lx).max(0.0);
        let name = Canvas::fit(text::BODY, (room * 0.6 - 16.0).max(0.0), &e.meta.version);
        let cw = if name.is_empty() {
            0.0
        } else {
            Canvas::text_width(text::BODY, &name) + 16.0
        };
        if cw > 0.0 {
            crate::style::badge(c, [lx, y, cw, CHIP_H], chip);
            let ty = Canvas::text_y_mid(y + CHIP_H / 2.0, text::BODY);
            let ink = rgba(crate::style::badge_ink(chip), 1.0);
            c.text(lx + 8.0, ty, text::BODY, ink, &name);
        }
        // Who mapped it, after it, where there's room (no empty "mapped by").
        let mx = lx + cw + if cw > 0.0 { 10.0 } else { 0.0 };
        if !e.meta.creator.trim().is_empty() && right - mx > 40.0 {
            let ty = Canvas::text_y_mid(y + CHIP_H / 2.0, text::BODY);
            let by = tr!("by ", "譜面: ", "маппер: ");
            let bw = shadowed_text(c, mx, ty, text::BODY, rgba(ink::CAPTION, 1.0), by);
            let name = Canvas::fit(text::BODY, (right - mx - bw).max(0.0), &e.meta.creator);
            shadowed_text(c, mx + bw, ty, text::BODY, rgba(ink::PRIMARY, 1.0), &name);
        }
        self.enter(c, part, 70.0);
        y + CHIP_H + BLOCK_GAP
    }

    /// The bare details' part drawn since shape `start` coming in `delay` ms after its song was
    /// picked: from `ENTER_SHIFT` right of its place and faded out, into place over `ENTER_MS`.
    fn enter(&self, c: &mut Canvas, start: usize, delay: f32) {
        let Some((_, at)) = self.entered else {
            return;
        };
        use crate::style::motion;
        let since = at + Duration::from_secs_f32(delay / 1000.0);
        let p = motion::entrance(since, ENTER_MS, motion::out_quint);
        if p >= 1.0 {
            return;
        }
        c.transform_since(start, [0.0, 0.0], 1.0, ENTER_SHIFT * (1.0 - p), 0.0);
        c.fade_since(start, p, 1.0);
    }

    /// The map's picture over `[x, y, w, h]` (cover-cropped), whole down to `whole` of it and
    /// fading out downwards in its shader, with a shade over it darkening the left side under the
    /// title. It fades in when it first arrives; nothing until then.
    fn draw_banner(
        &mut self,
        c: &mut Canvas,
        e: &Entry,
        rect: [f32; 4],
        (whole, plate): (f32, (f32, f32)),
    ) {
        let Some(bg) = background_path(e) else {
            return;
        };
        // Songs changing fast (Random spammed, the list flown through): a picture not read yet
        // waits for them to settle, as the map itself does (`DEBOUNCE`).
        let settling = self
            .changed_at
            .is_some_and(|t| crate::render::frame_now().saturating_duration_since(t) < DEBOUNCE);
        let read = c
            .picture_slots
            .contains_key(&crate::render::path_picture_key(&bg));
        if settling && !read {
            return;
        }
        let since = self
            .banner_seen
            .as_ref()
            .filter(|(p, _)| *p == bg)
            .map(|(_, t)| *t);
        let a = match since {
            Some(t) => crate::render::progress(t, crate::style::motion::CONTENT_MS),
            None if crate::render::animations() => 0.0,
            None => 1.0,
        };
        let drawn = banner(c, &bg, rect, (whole, plate), a);
        if drawn && since.is_none() {
            self.banner_seen = Some((bg, crate::render::frame_now()));
        }
    }

    /// The details of the song before the one just picked on its own (`entered`), as they
    /// were last drawn, going out: `LEAVE_SHIFT` left and fading over `LEAVE_MS`.
    pub(super) fn draw_leaving(&mut self, c: &mut Canvas) {
        let Some(at) = self.entered.map(|(_, at)| at) else {
            self.leaving = None;
            return;
        };
        if self.leaving.as_ref().is_none_or(|(_, t)| *t != at) {
            self.leaving = Some((std::mem::take(&mut self.drawn), at));
        }
        let Some((gone, at)) = &self.leaving else {
            return;
        };
        let p = crate::style::motion::entrance(*at, LEAVE_MS, |t| t * t);
        if p >= 1.0 || gone.shapes.is_empty() {
            return;
        }
        let start = c.shapes.len();
        c.shapes.extend_from_slice(&gone.shapes);
        for (r, rect) in &gone.clips {
            c.clips.push((r.start + start..r.end + start, *rect));
        }
        c.transform_since(start, [0.0, 0.0], 1.0, -LEAVE_SHIFT * p, 0.0);
        c.fade_since(start, 1.0 - p, 1.0);
    }

    /// Keeps what the details drew since shape `start` for `draw_leaving`, the preview's lane
    /// (`lane`, cut to its box by a clip of its own) left out.
    pub(super) fn keep_drawn(
        &mut self,
        c: &Canvas,
        start: usize,
        lane: Option<std::ops::Range<usize>>,
    ) {
        let d = &mut self.drawn;
        d.shapes.clear();
        d.clips.clear();
        let Some(drawn) = c.shapes.get(start..) else {
            return;
        };
        d.shapes.extend_from_slice(drawn);
        if let Some(r) = lane {
            let n = d.shapes.len();
            let (a, b) = (
                r.start.saturating_sub(start).min(n),
                r.end.saturating_sub(start).min(n),
            );
            for sh in &mut d.shapes[a..b] {
                sh.fill[3] = 0.0;
                sh.border[3] = 0.0;
            }
        }
        d.clips.extend(
            c.clips
                .iter()
                .filter(|(r, _)| r.start >= start && r.start < r.end)
                .map(|(r, rect)| (r.start - start..r.end - start, *rect)),
        );
    }
}

/// Bare: how far the autoplay's lane fades in at its left end (out from the drum's side) and its
/// right (where the notes come in), and how tall the timeline's bars are.
pub(super) const LANE_FADE: [f32; 2] = [10.0, 28.0];

/// The look the preview's playfield is drawn with: the play's, but never the black playfield.
pub(crate) fn preview_look(play: crate::game::Look) -> crate::game::Look {
    crate::game::Look {
        black_lane: false,
        ..play
    }
}

/// Bare, where the lane's notes end, its tile's right edge (the lane ending at `lane_end`, the
/// tile running on past it): they come in out of it, not out of the middle of the tile.
pub(crate) fn bare_notes_end(lane_end: f32) -> f32 {
    lane_end + LANE_FADE[0]
}

/// Bare, the lane's shapes as drawn from `start` (its drum's panel from `lane_x`, the lane on
/// to `notes_end`, `band_h` tall) fitted to its tile, which starts at `tile_left`: at the drum
/// (`lane_x`), or right of it with the drum off. Its own bands (as tall as the tile, running its
/// length) start at the tile's edges and are as round (square, it made the lane read as a square
/// box on a dark picture); the drum's panel is round at the tile's edge and square against the
/// lane, or not drawn at all left of the tile; the lines along it aren't drawn.
pub(crate) fn bare_lane_end(
    shapes: &mut Vec<crate::render::Shape>,
    start: usize,
    lane_x: f32,
    tile_left: f32,
    notes_end: f32,
    band_h: f32,
) {
    let round = crate::style::radius::SMALL;
    let mut panels = Vec::new();
    for (i, sh) in shapes.iter_mut().enumerate().skip(start) {
        if sh.params != [0.0; 4] || sh.angle != 0.0 {
            continue;
        }
        let (left, right) = (sh.center[0] - sh.half[0], sh.center[0] + sh.half[0]);
        let tall = sh.half[1] * 2.0 >= band_h * 0.5;
        if tall && right >= notes_end - 0.5 {
            // From the tile's left edge, so it's round at both ends.
            if (left - lane_x).abs() < 0.5 {
                sh.center[0] = (tile_left + right) / 2.0;
                sh.half[0] = (right - tile_left) / 2.0;
            }
            sh.params[0] = round;
        } else if tall && (left - lane_x).abs() < 0.5 && right - left < (notes_end - lane_x) / 2.0 {
            if right <= tile_left + 0.5 {
                // Left of the tile, cut off with the drum: none of it shows.
                sh.fill[3] = 0.0;
                sh.border[3] = 0.0;
            } else {
                panels.push(i);
            }
        } else if !tall && left <= lane_x + 0.5 && right >= notes_end - 0.5 {
            // The lines along it: none (the tile is its frame). Cut by the tile's edge, what was
            // left of them flickered as a hairline as the panel followed the pointer.
            sh.fill[3] = 0.0;
            sh.border[3] = 0.0;
        }
    }
    // The drum's panel round at the tile's edge; a square copy over its right half keeps it
    // square against the lane.
    for i in panels.into_iter().rev() {
        let mut square = shapes[i];
        shapes[i].params[0] = round;
        square.half[0] /= 2.0;
        square.center[0] += square.half[0];
        shapes.insert(i + 1, square);
    }
}

/// The pp row's button: a block as the way to the board beside it is, lighter under the pointer.
fn pp_chip(c: &mut Canvas, rect: [f32; 4], lit: bool) {
    use crate::style::{block_tones, radius, tone};
    let [x, y, w, h] = rect;
    // Its tone alone at rest (no line round a strip of numbers); the edge under the pointer,
    // as a button's.
    let (fill, edge) = block_tones(lit, false);
    let (edge, line) = if lit {
        (rgba(edge, 1.0), tone::LINE)
    } else {
        (rgba(fill, 1.0), 0.0)
    };
    c.round_rect([x, y], [w, h], radius::CONTROL, rgba(fill, 1.0), edge, line);
}

/// The details in song select's main menu look (`Preview::bare`): how tall the map picture's
/// banner is and where the title starts on it (under the leaderboard button's row), the rows'
/// heights (the mapper's line, the difficulty's chip, the stat tiles, the Don/Kat bar with its
/// counts, the pp chips, what a TJA course leaves out) and the gaps between the blocks.
const BANNER_H: f32 = 96.0;
/// The plate over the banner, under its text: how dark at its left and at its right end, an
/// eased sweep between. Dense under the title and the artist at the left, open towards the top
/// right where the picture shows; the picture's own fade down the banner darkens it downwards,
/// and the text has a soft shadow (`shadowed_text`) to read on a white or yellow picture.
const BANNER_PLATE: (f32, f32) = (0.82, 0.1);
const BANNER_TOP: f32 = 14.0;
const MAPPER_H: f32 = 13.0;
const CHIP_H: f32 = 18.0;
const TILE_H: f32 = 30.0;
/// How far in from a stat tile's top its caption is, and from its bottom its value.
const TILE_PAD: f32 = 5.0;

/// The compact details' (`Split`) one line of stats: its height (or taller where text comes out
/// taller than asked), and the room between a caption and its value.
const STAT_LINE_H: f32 = 14.0;
const STAT_LINE_GAP: f32 = 4.0;

fn stat_line_h() -> f32 {
    (Canvas::text_height(crate::style::text::BODY) + 4.0).max(STAT_LINE_H)
}

/// How tall a stat tile is: `TILE_H`, or taller where text comes out taller than asked
/// (`render::TextSizes`), for its caption and value to keep apart.
fn tile_h() -> f32 {
    use crate::style::text::{CAPTION, HEADING};
    let fits = 2.0 * TILE_PAD + Canvas::text_height(CAPTION) + 1.0 + Canvas::text_height(HEADING);
    fits.max(TILE_H)
}
const BAR_H: f32 = 14.0;
const PP_H: f32 = 16.0;
/// Between the pp button, open, and the play it works out under it.
const SIM_GAP: f32 = 4.0;
const LEFT_OUT_H: f32 = 12.0;
const BLOCK_GAP: f32 = 8.0;
/// Bare, the room between the pp row and the preview under it.
const PREVIEW_GAP: f32 = 10.0;
/// How far down the banner's picture stays whole before fading out.
const BANNER_WHOLE: f32 = 0.45;
/// The short banner's look (`banner`): how much of the picture shows whole, and its plate.
pub(crate) const BANNER_LOOK: (f32, (f32, f32)) = (BANNER_WHOLE, BANNER_PLATE);
/// Split (song select's right column), the banner's height, its look (how far down the picture
/// stays whole; the plate at its left and its right) and the room under its text. Tall enough
/// for the picture to show on 720, the text down at its foot over the picture fading out into
/// the panel, a plate at the left only: its top and right open.
const SPLIT_BANNER_H: f32 = 240.0;
const SPLIT_BANNER: (f32, (f32, f32)) = (0.58, (0.55, 0.0));
const SPLIT_BANNER_FOOT: f32 = 8.0;
/// How bright the banner's picture is drawn: near its own, the plate under the text does the rest.
const BANNER_BRIGHT: f32 = 0.85;

/// The map's picture `bg` as a banner over `rect` (cover-cropped) at the top of a panel, whole
/// down to `whole` of it and fading out downwards, under a plate of the panel's tone (`plate`:
/// how dark at its left and at its right), `alpha` of the way in. False while the picture isn't
/// read yet: nothing is drawn.
pub(crate) fn banner(
    c: &mut Canvas,
    bg: &Path,
    rect: [f32; 4],
    (whole, plate): (f32, (f32, f32)),
    alpha: f32,
) -> bool {
    let [x, y, w, h] = rect;
    let dim = BANNER_BRIGHT;
    // Its top corners as round as the panel's, fading out downwards in the shader (one quad
    // instead of stacked clipped layers).
    let drawn = c.picture_cover_round_top(
        bg,
        rect,
        rect,
        [dim, dim, dim, alpha],
        crate::style::radius::CARD,
        Some(whole),
    );
    // A plate of the panel's tone over the banner, dark under the title and artist at its left
    // and lighter to its right end in an eased sweep, fading out downwards with the picture so
    // no edge shows where the picture has gone.
    if drawn {
        let tone = crate::style::SURFACE_1;
        c.shade_eased_fade_down(
            [x, y],
            [w, h],
            crate::style::radius::CARD,
            rgba(tone, plate.0 * alpha),
            rgba(tone, plate.1 * alpha),
            whole,
        );
    }
    drawn
}

/// The banner text's shadow: how far down it is, and how strong.
const TEXT_SHADOW: (f32, f32) = (1.0, 0.6);

/// Text with a soft shadow under it (a dark copy `TEXT_SHADOW` down, drawn first), to read on
/// a bright picture. Hands back its width, as `Canvas::text`.
fn shadowed_text(c: &mut Canvas, x: f32, y: f32, size: f32, color: [f32; 4], s: &str) -> f32 {
    let (start, texts) = (c.shapes.len(), c.texts.len());
    let w = c.text(x, y, size, color, s);
    let shadow: Vec<crate::render::Shape> = c.shapes[start..]
        .iter()
        .map(|sh| {
            let mut sh = *sh;
            sh.center[1] += TEXT_SHADOW.0;
            for col in [&mut sh.fill, &mut sh.border] {
                *col = [0.0, 0.0, 0.0, col[3] * TEXT_SHADOW.1];
            }
            sh
        })
        .collect();
    let n = shadow.len();
    c.shapes.splice(start..start, shadow);
    // The text itself is after its shadow now.
    for (r, _) in &mut c.texts[texts..] {
        *r = r.start + n..r.end + n;
    }
    w
}

/// The bare details' text, laid out before anything is drawn (the panel's height follows it):
/// the title at the title size on one line, or two lines a step smaller; the artist one step
/// below the title, on one line.
pub(super) struct Bare {
    title_size: f32,
    title: Vec<String>,
    artist_size: f32,
    artist: String,
    pub(super) left_out: bool,
    pub(super) head: f32,
}

impl Bare {
    /// Split, how tall the banner's text is: the title, the artist, the difficulty's row.
    fn banner_text_h(&self) -> f32 {
        self.title.len() as f32 * (Canvas::text_height(self.title_size) + 4.0)
            + Canvas::text_height(self.artist_size)
            + 6.0
            + CHIP_H
    }

    pub(super) fn new(e: &Entry, iw: f32, left_out: bool, sim: bool, compact: bool) -> Bare {
        use crate::style::text::{BODY, HEADING, TITLE};
        let (title_size, title, artist_size) = if Canvas::text_width(TITLE, e.title()) <= iw {
            (TITLE, vec![e.title().to_string()], HEADING)
        } else if compact {
            // Compact, the title keeps to one line, a step smaller and cut short if need be.
            (HEADING, vec![Canvas::fit(HEADING, iw, e.title())], BODY)
        } else {
            (HEADING, wrap(HEADING, iw, e.title(), 2), BODY)
        };
        let artist = Canvas::fit(artist_size, iw, e.artist());
        if compact {
            return Bare {
                title_size,
                title,
                artist_size,
                artist,
                left_out,
                head: compact_head(),
            };
        }
        let head = BANNER_TOP
            + title.len() as f32 * (Canvas::text_height(title_size) + 4.0)
            + Canvas::text_height(artist_size)
            + 6.0
            + MAPPER_H
            + BLOCK_GAP
            + CHIP_H
            + BLOCK_GAP
            + tile_h()
            + BLOCK_GAP
            + BAR_H
            + BLOCK_GAP
            + PP_H
            + if sim { SIM_GAP + PP_H } else { 0.0 }
            + if left_out { 4.0 + LEFT_OUT_H } else { 0.0 }
            + PREVIEW_GAP;
        Bare {
            title_size,
            title,
            artist_size,
            artist,
            left_out,
            head,
        }
    }
}

/// How tall the compact details (`Split`) are, whatever the map: the banner (the title on one
/// line, the difficulty and its mapper on one row at its foot), the stats on one line, Don and
/// Kat's bar (or the pp simulator's play in its place) and the pp, with no room left under it.
pub fn compact_head() -> f32 {
    SPLIT_BANNER_H
        + COMPACT_TOP
        + stat_line_h()
        + COMPACT_GAP
        + BAR_H
        + COMPACT_GAP
        + PP_H
        + COMPACT_FOOT
}

/// The compact details' rows under the banner: the room over the stats' line, between it, Don
/// and Kat's bar and the pp row (air for the three small lines to read apart, rather than
/// bigger text), and under the pp before the section's end (a little room, no empty band).
const COMPACT_TOP: f32 = 12.0;
const COMPACT_GAP: f32 = 14.0;
const COMPACT_FOOT: f32 = 6.0;

/// What the bare details show of the map besides its entry.
pub(super) struct BareShown<'a> {
    pub(super) stars: Option<f32>,
    pub(super) status: Option<(&'a str, u32)>,
    pub(super) liked: Option<bool>,
    /// Once the map is read: its BPM, length and notes.
    pub(super) details: Option<Details>,
    pub(super) left_out: Option<&'a str>,
    /// How far the details read with the map have faded in.
    pub(super) fade: f32,
}
