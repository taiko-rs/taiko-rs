use crate::difficulty::Graph;
use crate::hit::{Canvas, Hit};
use crate::library::Entry;
use crate::render::rgba;

use super::types::Preview;

impl Preview {
    /// The difficulty timeline of `e` (the selected map) in `rect`, with the start point and,
    /// if `button` is given as (verb, key hint), a "<verb> 1:23" button under it.
    pub fn draw_timeline(
        &mut self,
        c: &mut Canvas,
        e: &Entry,
        rect: [f32; 4],
        button: Option<(&str, &str)>,
    ) {
        self.draw_timeline_styled(c, e, rect, button, !self.bare, !self.bare);
    }

    pub(super) fn draw_timeline_styled(
        &mut self,
        c: &mut Canvas,
        e: &Entry,
        rect: [f32; 4],
        button: Option<(&str, &str)>,
        boxed: bool,
        hint: bool,
    ) {
        self.graph_rect = None;
        self.play_rect = None;
        self.end_rect = None;
        let loaded = self.map.as_ref().filter(|(mi, ..)| Some(*mi) == self.seen);
        let (Some((_, _, _, graph)), Some(game)) = (loaded, self.game.as_ref()) else {
            return;
        };
        let marker = self.marker(e);
        let end_marker = self.end_marker(e);
        // The playhead goes where it was sent at once, not when the music gets there.
        self.timeline = draw_graph(
            c,
            graph,
            rect,
            self.pending_seek.unwrap_or(game.time()),
            e.meta.preview_time,
            marker,
            end_marker,
            boxed,
        );
        self.graph_rect = Some(rect);
        self.drawn_in(c);
        let allow_end =
            !self.hide_end && button.is_some_and(|(verb, _)| verb != "Start the match from");
        let (play_rect, end_rect) = if button.is_some() || hint {
            draw_play_button(
                c,
                rect[0] + rect[2] / 2.0,
                rect[1] + rect[3] + 17.0,
                marker,
                end_marker,
                button,
                allow_end,
                hint,
            )
        } else {
            (None, None)
        };
        self.play_rect = play_rect;
        self.end_rect = end_rect;
        // The same slack as `time_at`.
        c.hit(
            rect[0] - 2.0,
            rect[1] - 2.0,
            rect[2] + 4.0,
            rect[3] + 4.0,
            Hit::Preview,
        );
        if let Some([x, y, w, h]) = self.play_rect {
            c.hit(x, y, w, h, Hit::Preview);
        }
        if let Some([x, y, w, h]) = self.end_rect {
            c.hit(x, y, w, h, Hit::Preview);
        }
    }

    pub fn graph_rect(&self) -> Option<[f32; 4]> {
        self.graph_rect
    }

    /// Map time under a point of the difficulty timeline, if the point is on it.
    pub fn time_at(&self, x: f32, y: f32) -> Option<f64> {
        let (x, y) = self.drawn_at(x, y);
        let [gx, gy, gw, gh] = self.graph_rect?;
        if x < gx - 2.0 || x > gx + gw + 2.0 || y < gy - 2.0 || y > gy + gh + 2.0 {
            return None;
        }
        let f = ((x - gx) / gw).clamp(0.0, 1.0) as f64;
        Some(self.timeline.0 + f * (self.timeline.1 - self.timeline.0))
    }
}

pub(super) const BARE_GRAPH_H: f32 = 28.0;
/// The room under the timeline for its "Play from" button, past its times' line.
pub(super) const PLAY_FROM_ROOM: f32 = 22.0;
/// Bare: the timeline's bars, a neutral ink (the accent is Play's and the selection's), kiai's in
/// gold; how strong they are ahead of the playhead and behind it.
const KIAI_GOLD: u32 = 0xFFD34D;
const BARS_AHEAD: f32 = 0.24;
const BARS_PLAYED: f32 = 0.6;
/// Bare, the density graph's bins: how wide, the steps their heights go in, and how much
/// stronger than their fill their top edge is.
const BIN_W: f32 = 5.0;
const BIN_STEP: f32 = 2.0;
const BIN_CAP: f32 = 0.3;

pub(super) fn fmt_time(ms: f64) -> String {
    let s = (ms / 1000.0).max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Difficulty timeline like lazer's song progress graph: strain bars over the map's length,
/// kiai tinted, the preview point marked, and a playhead. Returns the time range it spans.
/// `boxed`: in a box of its own, else its bars bare over what's behind them.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_graph(
    c: &mut Canvas,
    g: &Graph,
    [x, y, w, h]: [f32; 4],
    now: f64,
    preview_at: f64,
    marker: Option<f64>,
    end_marker: Option<f64>,
    boxed: bool,
) -> (f64, f64) {
    let (t0, t1) = (g.start.min(0.0).max(g.start - 2000.0), g.end);
    let span = (t1 - t0).max(1.0);
    let x_of = |t: f64| x + (((t - t0) / span).clamp(0.0, 1.0) as f32) * w;
    // A line `lw` wide at `at`: its left edge, kept on the timeline (at its very ends, centred on
    // them, half of it stuck out past the playfield's edge).
    let line = |at: f32, lw: f32| (at - lw / 2.0).clamp(x, x + w - lw);
    if boxed {
        c.round_rect(
            [x, y],
            [w, h],
            5.0,
            rgba(0x0c0c12, 1.0),
            rgba(0x2a2a38, 1.0),
            1.0,
        );
    }
    // Boxed, kiai is a tint behind the bars; bare, it's their colour.
    if boxed {
        for &(s, e) in &g.kiai {
            c.rect(
                x_of(s),
                y + 1.0,
                (x_of(e) - x_of(s)).max(1.0),
                h - 2.0,
                rgba(0xff8a3d, 0.12),
            );
        }
    }
    let span_at = |px: f32| t0 + f64::from((px - x) / w.max(1.0)) * span;
    // Bars cover the strain sections; the axis starts a little earlier for the intro.
    let (bx0, bx1) = (
        x_of(g.peaks_start),
        x_of(g.peaks_start + g.peaks.len() as f64 * g.section),
    );
    // Bare, wider bins side by side with no room between them, their heights in whole steps:
    // a blocky stepped profile rather than a comb of thin bars.
    let n = (((bx1 - bx0) / if boxed { 2.5 } else { BIN_W }) as usize).max(1);
    let bar_w = (bx1 - bx0) / n as f32;
    let snap = crate::render::snap_to_grid;
    let base = snap(y + h - 3.0);
    for (i, v) in g.bins(n).into_iter().enumerate() {
        let bh = if boxed {
            2.0 + v * (h - 8.0)
        } else {
            ((2.0 + v * (h - 8.0)) / BIN_STEP).round().max(1.0) * BIN_STEP
        };
        let mid = bx0 + (i as f32 + 0.5) * bar_w;
        let played = mid <= x_of(now);
        let colour = if boxed {
            rgba(strain_colour(v), if played { 1.0 } else { 0.55 })
        } else {
            let t = span_at(mid);
            let kiai = g.kiai.iter().any(|&(s, e)| t >= s && t < e);
            let ink = match (kiai, played) {
                (true, _) => KIAI_GOLD,
                (false, true) => crate::style::ink::PRIMARY,
                (false, false) => crate::style::ink::SECONDARY,
            };
            rgba(ink, if played { BARS_PLAYED } else { BARS_AHEAD })
        };
        if boxed {
            let (left, right) = (bx0 + i as f32 * bar_w, bx0 + (i as f32 + 1.0) * bar_w - 0.5);
            c.rect(left, y + h - 3.0 - bh, (right - left).max(0.5), bh, colour);
            continue;
        }
        // Bare, each bin's ends on whole pixels, the next one starting where it ends: no gap.
        let (left, right) = (
            snap(bx0 + i as f32 * bar_w),
            snap(bx0 + (i as f32 + 1.0) * bar_w),
        );
        let top = snap(base - bh);
        c.rect(left, top, (right - left).max(0.5), base - top, colour);
        // A crisp top edge, a step stronger than the fill.
        let cap = [
            colour[0],
            colour[1],
            colour[2],
            (colour[3] + BIN_CAP).min(1.0),
        ];
        c.rect(
            left,
            top,
            (right - left).max(0.5),
            crate::style::tone::LINE,
            cap,
        );
    }
    // Bare, the bars stand on a line of the panels' edge.
    if !boxed {
        let edge = rgba(crate::style::tone::EDGE, 1.0);
        c.rect(x, base, w, crate::style::tone::LINE, edge);
    }
    if preview_at >= 0.0 {
        let px = x_of(preview_at);
        c.rect(line(px, 1.0), y + 1.0, 1.0, 5.0, rgba(0x86E05A, 1.0));
    }
    if let Some(em) = end_marker {
        // Highlight the selected practice slice [start, end] on the timeline.
        let sx = x_of(marker.unwrap_or(t0));
        let ex = x_of(em);
        if ex > sx {
            c.rect(sx, y + 1.0, ex - sx, h - 2.0, rgba(MARKER, 0.14));
        }
    }
    if let Some(m) = marker {
        // The picked start point: a blue line with a little flag.
        // The flag points right, or left where there's no room for it before the end.
        let mx = line(x_of(m), 1.5);
        c.rect(mx, y - 3.0, 1.5, h + 6.0, rgba(MARKER, 1.0));
        let flag = if mx + 1.5 + 6.0 <= x + w {
            mx + 1.5
        } else {
            mx - 6.0
        };
        c.rect(flag, y - 3.0, 6.0, 4.5, rgba(MARKER, 1.0));
    }
    if let Some(em) = end_marker {
        // The picked end point: a coral line with a little flag pointing inward (left), or right
        // where there's no room for it at the left edge.
        let ex = line(x_of(em), 1.5);
        c.rect(ex, y - 3.0, 1.5, h + 6.0, rgba(END_MARKER, 1.0));
        let flag = if ex - 6.0 >= x { ex - 6.0 } else { ex + 1.5 };
        c.rect(flag, y - 3.0, 6.0, 4.5, rgba(END_MARKER, 1.0));
    }
    let hx = x_of(now);
    // Bare, the playhead is a plain line of the bars' ink, as tall as they are: no glow round
    // it and no white past their ends, so it reads as part of the timeline beside the marker.
    if boxed {
        c.rect(line(hx, 1.5), y - 2.0, 1.5, h + 4.0, rgba(0xffffff, 0.95));
    } else {
        c.rect(
            line(hx, 1.0),
            y + 1.0,
            1.0,
            h - 4.0,
            rgba(crate::style::ink::PRIMARY, 0.9),
        );
    }
    let times = format!("{} / {}", fmt_time(now - t0.min(0.0)), fmt_time(t1));
    c.text(x, y + h + 5.0, 7.0, rgba(0xc8c8d8, 1.0), &times);
    // The peak at the right, shorter where the timeline is narrow, none where even that would
    // run into the times.
    let room = w - Canvas::text_width(7.0, &times) - 8.0;
    let peak = [
        format!(
            "peak {:.1} notes/s at {}",
            g.peak_nps,
            fmt_time(g.peak_nps_at)
        ),
        format!("peak {:.1} notes/s", g.peak_nps),
        format!("{:.1}/s", g.peak_nps),
    ]
    .into_iter()
    .find(|s| Canvas::text_width(7.0, s) <= room);
    if let Some(peak) = peak {
        c.text_right(x + w, y + h + 5.0, 7.0, rgba(0x8a8aa0, 1.0), &peak);
    }
    (t0, t1)
}

pub const MARKER: u32 = 0x4fb4ff;
pub const END_MARKER: u32 = crate::style::DANGER;

/// A difficulty bar's colour for strain `v` (0..1): cool blue for easy parts, through yellow,
/// to red at the peaks.
pub fn strain_colour(v: f32) -> u32 {
    let lerp = |a: u32, b: u32, t: f32| -> u32 {
        let ch = |s: u32| {
            ((a >> s & 0xff) as f32 + ((b >> s & 0xff) as f32 - (a >> s & 0xff) as f32) * t) as u32
        };
        (ch(16) << 16) | (ch(8) << 8) | ch(0)
    };
    if v < 0.5 {
        lerp(0x3d6f8c, 0xFCB806, v * 2.0)
    } else {
        lerp(0xFCB806, 0xEB452C, (v - 0.5) * 2.0)
    }
}

/// "<verb> 1:23" (or "Play 1:00 - 1:23" when an end point is set) under the timeline once a
/// practice point is picked (else a hint, when `show_hint`). `button` is (verb, key hint); None
/// shows no button (only the host picks a match's start). Returns `(play_rect, end_rect)`.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_play_button(
    c: &mut Canvas,
    cx: f32,
    y: f32,
    marker: Option<f64>,
    end_marker: Option<f64>,
    button: Option<(&str, &str)>,
    allow_end: bool,
    show_hint: bool,
) -> (Option<[f32; 4]>, Option<[f32; 4]>) {
    let Some((verb, hint)) = button else {
        if !show_hint {
            return (None, None);
        }
        let text = if crate::mobile::active() {
            "tap or drag to scroll"
        } else {
            "click / drag / wheel to scroll"
        };
        c.text_centered(cx, y + 4.0, 6.0, rgba(0x6f6f86, 1.0), text);
        return (None, None);
    };
    let label = match (marker, end_marker) {
        (Some(s), Some(e)) => format!("Play {} - {}", fmt_time(s), fmt_time(e)),
        (None, Some(e)) => format!("Play to {}", fmt_time(e)),
        (Some(s), None) => format!("{verb} {}", fmt_time(s)),
        (None, None) => {
            if !show_hint {
                return (None, None);
            }
            let text = if crate::mobile::active() {
                "tap or drag to scroll"
            } else {
                "click / drag / wheel to scroll - play from where you stop"
            };
            c.text_centered(cx, y + 4.0, 6.0, rgba(0x6f6f86, 1.0), text);
            return (None, None);
        }
    };
    let (lw, hw) = (
        Canvas::text_width(8.0, &label),
        Canvas::text_width(6.0, hint),
    );
    let bw = 14.0 + 10.0 + lw + 10.0 + hw + 10.0;
    let end_btn = allow_end.then(|| {
        let end_label = if end_marker.is_some() { "x" } else { "End" };
        let ew = Canvas::text_width(7.0, end_label) + 12.0;
        (end_label, ew)
    });
    let total_w = bw + end_btn.map_or(0.0, |(_, ew)| 6.0 + ew);
    let (bx, bh) = (cx - total_w / 2.0, 17.0);
    c.round_rect(
        [bx, y],
        [bw, bh],
        5.0,
        rgba(0x173049, 1.0),
        rgba(MARKER, 1.0),
        1.0,
    );
    // A play triangle out of thin slices (the font is plain ASCII).
    for i in 0..7 {
        let f = i as f32;
        c.rect(
            bx + 9.0 + f,
            y + 4.5 + f * 0.5,
            1.0,
            8.0 - f,
            rgba(0xffffff, 1.0),
        );
    }
    c.text(bx + 24.0, y + 5.0, 8.0, rgba(0xffffff, 1.0), &label);
    c.text(
        bx + 24.0 + lw + 10.0,
        y + 6.0,
        6.0,
        rgba(0x9ac8f0, 1.0),
        hint,
    );
    let end_rect = end_btn.map(|(end_label, ew)| {
        let ex = bx + bw + 6.0;
        let (fill, edge, ink) = if end_marker.is_some() {
            (
                rgba(0x3a1c22, 1.0),
                rgba(END_MARKER, 1.0),
                rgba(0xffc0c0, 1.0),
            )
        } else {
            (
                rgba(crate::style::tone::CONTROL, 1.0),
                rgba(END_MARKER, 0.85),
                rgba(0xf0d8d8, 1.0),
            )
        };
        c.round_rect([ex, y], [ew, bh], 5.0, fill, edge, 1.0);
        c.text_centered(ex + ew / 2.0, y + 5.5, 7.0, ink, end_label);
        [ex, y, ew, bh]
    });
    (Some([bx, y, bw, bh]), end_rect)
}
