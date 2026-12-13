use winit::keyboard::KeyCode;

use crate::hit::{Canvas, Hit};
use crate::render::{accent, rgba};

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
