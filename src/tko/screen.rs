use super::effects::{MAX_EFFECT_PARAMS, Stage, effects_for_stage};
use super::gimmick::FieldProp;
use super::runtime::{FieldFx, hash01};
use crate::render::Canvas;
use crate::render::{Shape, VIRTUAL_HEIGHT, rgba, rotate_shapes};

pub const MAX_ECHO: usize = FieldProp::Echo.param().max as usize;
pub const MAX_KALEIDO: usize = FieldProp::Kaleido.param().max as usize;
pub const MAX_BANDS: usize = 12;
const GLITCH_STEP_MS: f64 = 70.0;
const MAX_EXTRA_SHAPES: usize = 20_000;
// Negative `Shape::params[2]` enables additive blending in the renderer.
const ADDITIVE: f32 = -1.0e6;

#[inline]
fn clamp_prop(prop: FieldProp, v: f32) -> f32 {
    let p = prop.param();
    v.clamp(p.min as f32, p.max as f32)
}

pub fn has_local(fx: &FieldFx) -> bool {
    fx.has_stage(Stage::Local)
}

pub fn has_screen(fx: &FieldFx) -> bool {
    fx.has_stage(Stage::Screen)
}

fn cut_into(slices: f32, slice_x: f32, slice_y: f32) -> usize {
    if !slices.is_finite() || (slice_x == 0.0 && slice_y == 0.0) {
        return 0;
    }
    (slices.round().max(0.0) as usize).min(super::gimmick::MAX_SLICES)
}

fn slice<H>(c: &mut Canvas<H>, start: usize, slices: f32, slice_y: f32, slice_x: f32) {
    let n = cut_into(slices, slice_x, slice_y);
    let end = c.shapes.len();
    if n < 2 || start >= end || (end - start) * n > MAX_EXTRA_SHAPES {
        return;
    }
    let w = c.width;
    let strip = w / n as f32;
    let whole: Vec<Shape> = c.shapes[start..end].to_vec();
    fade(&mut c.shapes[start..end], 0.0);
    for k in 0..n {
        let x0 = k as f32 * strip;
        let dy = if k % 2 == 0 { slice_y } else { -slice_y };
        let side = ((k as f32 + 0.5) / n as f32) * 2.0 - 1.0;
        let dx = slice_x * side;
        let part: Vec<Shape> = whole
            .iter()
            .filter(|s| {
                let r = s.half[0].hypot(s.half[1]);
                s.center[0] + r > x0 && s.center[0] - r < x0 + strip
            })
            .map(|s| Shape {
                center: [s.center[0] + dx, s.center[1] + dy],
                ..*s
            })
            .collect();
        let first = c.shapes.len();
        c.shapes.extend(part);
        c.clip_since(first, x0 + dx, -2000.0, strip, VIRTUAL_HEIGHT + 4000.0);
    }
}

/// Transform taking playfield shapes back from clip motion (`angle` in radians, matching `rotate_shapes`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Unmove {
    pub from: [f32; 2],
    pub angle: f32,
    pub zoom: f32,
    pub to: [f32; 2],
}

impl Unmove {
    pub const NONE: Unmove = Unmove {
        from: [0.0, 0.0],
        angle: 0.0,
        zoom: 1.0,
        to: [0.0, 0.0],
    };
}

/// Renders `fx.copies` around `centre`; call after the playfield's final transform (`unmove` undoes clip motion first).
pub fn copies<H>(
    c: &mut Canvas<H>,
    start: usize,
    fx: &FieldFx,
    centre: [f32; 2],
    unmove: Unmove,
    size: [f32; 2],
) {
    let end = c.shapes.len();
    if start >= end || fx.copies.iter().all(|k| k.show < 0.01) {
        return;
    }
    let w = c.width;
    let panel: Vec<bool> = c.shapes[start..end]
        .iter()
        .map(|s| is_panel(s, w, size))
        .collect();
    let mut budget = MAX_EXTRA_SHAPES;
    let (mut lanes, mut bodies) = (Vec::new(), Vec::new());
    for k in fx.copies.iter().filter(|k| k.show >= 0.01) {
        let show = k.show.clamp(0.0, 1.0);
        let lane = show * (1.0 - k.lane_fade.clamp(0.0, 1.0));
        let (mut part, part_panel): (Vec<Shape>, Vec<bool>) = c.shapes[start..end]
            .iter()
            .zip(&panel)
            .filter(|(_, p)| lane >= 0.01 || !**p)
            .map(|(s, p)| (*s, *p))
            .unzip();
        if part.len() > budget {
            break;
        }
        budget -= part.len();
        for (s, p) in part.iter_mut().zip(&part_panel) {
            let a = if *p { lane } else { show };
            s.fill[3] *= a;
            s.border[3] *= a;
        }
        if unmove != Unmove::NONE {
            rotate_shapes(&mut part, unmove.from, unmove.angle, unmove.zoom, unmove.to);
        }
        rotate_shapes(
            &mut part,
            centre,
            k.turn.to_radians(),
            k.zoom,
            [centre[0] + k.x, centre[1] + k.y],
        );
        for (s, p) in part.into_iter().zip(part_panel) {
            if p {
                lanes.push(s);
            } else {
                bodies.push(s);
            }
        }
    }
    let at = start + panel.iter().take_while(|p| **p).count();
    insert_at(c, at, bodies);
    insert_at(c, start, lanes);
}

fn apply_backdrop_effect<H>(c: &mut Canvas<H>, id: &str, vals: &[f32]) -> bool {
    match id {
        "backdrop" => {
            let a = clamp_prop(FieldProp::Backdrop, vals[0]);
            if a >= 0.01 {
                c.rect(
                    -200.0,
                    -200.0,
                    c.width + 400.0,
                    VIRTUAL_HEIGHT + 400.0,
                    [0.0, 0.0, 0.0, a],
                );
            }
            true
        }
        _ => false,
    }
}

/// Draws the black backdrop behind the playfield; call before drawing the playfield.
pub fn backdrop<H>(c: &mut Canvas<H>, fx: &FieldFx) {
    if !fx.has_stage(Stage::Backdrop) {
        return;
    }
    let mut vals = [0.0f32; MAX_EFFECT_PARAMS];
    for spec in effects_for_stage(Stage::Backdrop) {
        if !spec.is_active(fx) {
            continue;
        }
        let n = fx.effect_values(spec, &mut vals);
        let handled = apply_backdrop_effect(c, spec.id, &vals[..n]);
        debug_assert!(handled, "unhandled backdrop effect {}", spec.id);
    }
}

fn is_panel(s: &Shape, w: f32, size: [f32; 2]) -> bool {
    s.half[0].abs() >= 0.3 * w * size[0].abs()
        || s.half[1].abs() >= 0.3 * VIRTUAL_HEIGHT * size[1].abs()
}

pub const AS_DRAWN: [f32; 2] = [1.0, 1.0];

fn fade(shapes: &mut [Shape], alpha: f32) {
    for s in shapes {
        s.fill[3] *= alpha;
        s.border[3] *= alpha;
    }
}

fn light(shapes: &mut [Shape], rgb: [f32; 3], strength: f32) {
    for s in shapes {
        let a = s.fill[3].max(s.border[3]) * strength;
        let on = |alpha: f32| if alpha > 0.0 { a } else { 0.0 };
        s.fill = [rgb[0], rgb[1], rgb[2], on(s.fill[3])];
        s.border = [rgb[0], rgb[1], rgb[2], on(s.border[3])];
        s.params[2] = ADDITIVE;
    }
}

fn insert_at<H>(c: &mut Canvas<H>, at: usize, shapes: Vec<Shape>) {
    let n = shapes.len();
    if n == 0 {
        return;
    }
    c.shapes.splice(at..at, shapes);
    for (range, _) in &mut c.clips {
        if range.start >= at {
            range.start += n;
        }
        if range.end > at {
            range.end += n;
        }
    }
    for h in &mut c.hits {
        if h.shape >= at {
            h.shape += n;
        }
    }
    if let Some(o) = &mut c.opaque
        && *o >= at
    {
        *o += n;
    }
}

struct LocalContext {
    start: usize,
    pivot: [f32; 2],
    size: [f32; 2],
    body: Option<(Vec<Shape>, usize)>,
    behind: Vec<Shape>,
    budget: usize,
}

impl LocalContext {
    fn ensure_body<H>(&mut self, c: &Canvas<H>) {
        if self.body.is_some() {
            return;
        }
        let w = c.width;
        let body: Vec<Shape> = c.shapes[self.start..]
            .iter()
            .filter(|s| !is_panel(s, w, self.size))
            .copied()
            .collect();
        let at = self.start
            + c.shapes[self.start..]
                .iter()
                .take_while(|s| is_panel(s, w, self.size))
                .count();
        self.body = Some((body, at));
    }
}

fn apply_local_effect<H>(
    c: &mut Canvas<H>,
    ctx: &mut LocalContext,
    id: &str,
    vals: &[f32],
) -> bool {
    match id {
        "stretch" => {
            let (sx, sy) = (vals[0], vals[1]);
            if sx != 1.0 || sy != 1.0 {
                c.stretch_since(ctx.start, ctx.pivot, sx, sy);
            }
            ctx.size = [ctx.size[0] * sx, ctx.size[1] * sy];
            true
        }
        "echo" => {
            ctx.ensure_body(c);
            let Some((body, _)) = &ctx.body else {
                return true;
            };
            if body.is_empty() {
                return true;
            }
            let echo = clamp_prop(FieldProp::Echo, vals[0]);
            let (echo_x, echo_y, echo_rot) = (vals[1], vals[2], vals[3]);
            let echo_zoom = clamp_prop(FieldProp::EchoZoom, vals[4]);
            let echo_fade = clamp_prop(FieldProp::EchoFade, vals[5]);
            let count = echo.ceil() as usize;
            for i in (1..=count).rev() {
                if body.len() > ctx.budget {
                    break;
                }
                let step = i as f32;
                let mut part = body.clone();
                rotate_shapes(
                    &mut part,
                    ctx.pivot,
                    (echo_rot * step).to_radians(),
                    echo_zoom.powf(step),
                    [ctx.pivot[0] + echo_x * step, ctx.pivot[1] + echo_y * step],
                );
                let mut alpha = echo_fade.powf(step);
                if i == count {
                    alpha *= echo - (count - 1) as f32;
                }
                fade(&mut part, alpha);
                ctx.budget -= part.len();
                ctx.behind.extend(part);
            }
            true
        }
        "kaleido" => {
            ctx.ensure_body(c);
            let Some((body, _)) = &ctx.body else {
                return true;
            };
            if body.is_empty() {
                return true;
            }
            let kaleido = clamp_prop(FieldProp::Kaleido, vals[0]).round() as usize;
            let mid = [c.width / 2.0, VIRTUAL_HEIGHT / 2.0];
            for k in 1..kaleido {
                if body.len() > ctx.budget {
                    break;
                }
                let mut part = body.clone();
                rotate_shapes(
                    &mut part,
                    mid,
                    std::f32::consts::TAU * k as f32 / kaleido as f32,
                    1.0,
                    mid,
                );
                fade(&mut part, 0.85);
                ctx.budget -= part.len();
                ctx.behind.extend(part);
            }
            true
        }
        "chroma" => {
            ctx.ensure_body(c);
            let Some((body, _)) = &ctx.body else {
                return true;
            };
            if body.is_empty() {
                return true;
            }
            let chroma = clamp_prop(FieldProp::Chroma, vals[0]);
            if chroma >= 0.5 && body.len() * 2 <= ctx.budget {
                for (sign, rgb) in [(-1.0, [1.0, 0.12, 0.12]), (1.0, [0.1, 0.55, 1.0])] {
                    let mut part = body.clone();
                    for s in &mut part {
                        s.center[0] += sign * chroma;
                    }
                    light(&mut part, rgb, 0.6);
                    c.shapes.extend(part);
                }
            }
            true
        }
        _ => false,
    }
}

/// Applies pre-rotation/zoom effects to shapes drawn since `start` around `pivot`.
pub fn local<H>(c: &mut Canvas<H>, start: usize, fx: &FieldFx, pivot: [f32; 2], size: [f32; 2]) {
    if start >= c.shapes.len() || !has_local(fx) {
        return;
    }
    let mut ctx = LocalContext {
        start,
        pivot,
        size,
        body: None,
        behind: Vec::new(),
        budget: MAX_EXTRA_SHAPES,
    };
    let mut vals = [0.0f32; MAX_EFFECT_PARAMS];
    for spec in effects_for_stage(Stage::Local) {
        if !spec.is_active(fx) {
            continue;
        }
        let n = fx.effect_values(spec, &mut vals);
        let handled = apply_local_effect(c, &mut ctx, spec.id, &vals[..n]);
        debug_assert!(handled, "unhandled local effect {}", spec.id);
    }
    if let Some((_, at)) = ctx.body {
        insert_at(c, at, ctx.behind);
    }
}

/// Full-saturation RGB for `hue` in degrees.
pub fn hue_rgb(hue: f32) -> [f32; 3] {
    let h = hue.rem_euclid(360.0) / 60.0;
    let x = 1.0 - (h % 2.0 - 1.0).abs();
    match h as u32 {
        0 => [1.0, x, 0.0],
        1 => [x, 1.0, 0.0],
        2 => [0.0, 1.0, x],
        3 => [0.0, x, 1.0],
        4 => [x, 0.0, 1.0],
        _ => [1.0, 0.0, x],
    }
}

fn apply_screen_effect<H>(
    c: &mut Canvas<H>,
    start: usize,
    size: [f32; 2],
    seed: u64,
    t: f64,
    id: &str,
    vals: &[f32],
) -> bool {
    let w = c.width;
    let h = VIRTUAL_HEIGHT;
    match id {
        "fade" => {
            let fade_all = 1.0 - clamp_prop(FieldProp::Fade, vals[0]);
            let fade_lane = 1.0 - clamp_prop(FieldProp::LaneFade, vals[1]);
            if (fade_all < 0.99 || fade_lane < 0.99) && start < c.shapes.len() {
                for s in &mut c.shapes[start..] {
                    let a = if is_panel(s, w, size) {
                        fade_all * fade_lane
                    } else {
                        fade_all
                    };
                    s.fill[3] *= a;
                    s.border[3] *= a;
                }
            }
            true
        }
        "slices" => {
            slice(c, start, vals[0], vals[1], vals[2]);
            true
        }
        "glitch" => {
            let glitch = clamp_prop(FieldProp::Glitch, vals[0]);
            if glitch >= 0.01 && start < c.shapes.len() {
                let bands = 4 + (glitch * 8.0).round() as usize;
                let bands = bands.min(MAX_BANDS);
                let row = h / bands as f32;
                let slot = (t / GLITCH_STEP_MS).floor() as i64 as u64;
                let end = c.shapes.len();
                let mut budget = MAX_EXTRA_SHAPES;
                for k in 0..bands {
                    if hash01(seed, k as u64 * 7 + 1, slot) >= f64::from(glitch) * 0.7 {
                        continue;
                    }
                    let (y0, y1) = (k as f32 * row, (k + 1) as f32 * row);
                    let shift = (hash01(seed, k as u64 * 7 + 2, slot) as f32 - 0.5)
                        * 2.0
                        * (8.0 + 70.0 * glitch);
                    let part: Vec<Shape> = c.shapes[start..end]
                        .iter()
                        .filter(|s| {
                            let r = s.half[0].hypot(s.half[1]);
                            !is_panel(s, w, size) && s.center[1] + r > y0 && s.center[1] - r < y1
                        })
                        .map(|s| Shape {
                            center: [s.center[0] + shift, s.center[1]],
                            ..*s
                        })
                        .collect();
                    if part.is_empty() || part.len() > budget {
                        continue;
                    }
                    budget -= part.len();
                    let first = c.shapes.len();
                    c.shapes.extend(part);
                    c.clip_since(first, 0.0, y0, w, row);
                }
            }
            true
        }
        "wash" => {
            let wash = clamp_prop(FieldProp::Wash, vals[0]);
            if wash >= 0.01 {
                let [r, g, b] = hue_rgb(vals[1]);
                c.rect(0.0, 0.0, w, h, [r, g, b, wash * 0.55]);
            }
            true
        }
        "vignette" => {
            let vignette = clamp_prop(FieldProp::Vignette, vals[0]);
            if vignette >= 0.01 {
                let far = (w / 2.0).hypot(h / 2.0) * 1.05;
                let near = far * (0.3 + 0.5 * (1.0 - vignette));
                let rings = 12;
                let step = (far - near) / rings as f32;
                for i in 0..rings {
                    let u = (i + 1) as f32 / rings as f32;
                    let outer = near + step * (i + 1) as f32;
                    let width = if i + 1 == rings {
                        step + 200.0
                    } else {
                        step + 1.0
                    };
                    c.ring(
                        w / 2.0,
                        h / 2.0,
                        outer + if i + 1 == rings { 200.0 } else { 0.0 },
                        rgba(0x000000, vignette * 0.95 * u * u),
                        width,
                    );
                }
            }
            true
        }
        "blackout" => {
            let blackout = clamp_prop(FieldProp::Blackout, vals[0]);
            if blackout >= 0.01 {
                c.rect(
                    -200.0,
                    -200.0,
                    w + 400.0,
                    h + 400.0,
                    [0.0, 0.0, 0.0, blackout],
                );
            }
            true
        }
        "flash" => {
            let flash = clamp_prop(FieldProp::Flash, vals[0]);
            if flash >= 0.01 {
                c.rect(0.0, 0.0, w, h, [1.0, 1.0, 1.0, flash * 0.9]);
                if let Some(s) = c.shapes.last_mut() {
                    s.params[2] = ADDITIVE;
                }
            }
            true
        }
        _ => false,
    }
}

/// Applies post-transform screen-space effects to shapes drawn since `start`.
pub fn screen<H>(c: &mut Canvas<H>, start: usize, fx: &FieldFx, t: f64, size: [f32; 2]) {
    if !has_screen(fx) {
        return;
    }
    let mut vals = [0.0f32; MAX_EFFECT_PARAMS];
    for spec in effects_for_stage(Stage::Screen) {
        if !spec.is_active(fx) {
            continue;
        }
        let n = fx.effect_values(spec, &mut vals);
        let handled = apply_screen_effect(c, start, size, fx.seed, t, spec.id, &vals[..n]);
        debug_assert!(handled, "unhandled screen effect {}", spec.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(notes: usize) -> Canvas<()> {
        let mut c = Canvas {
            width: 640.0,
            ..Canvas::default()
        };
        c.rect(0.0, 190.0, 640.0, 100.0, rgba(0x202020, 1.0));
        for i in 0..notes {
            c.circle(
                150.0 + 40.0 * i as f32,
                240.0,
                18.0,
                rgba(0xee4422, 1.0),
                rgba(0, 1.0),
                1.0,
            );
        }
        c
    }

    const PIVOT: [f32; 2] = [100.0, 240.0];

    #[test]
    fn a_plain_playfield_is_left_exactly_as_it_is() {
        let mut c = field(5);
        let before: Vec<[f32; 2]> = c.shapes.iter().map(|s| s.center).collect();
        let fx = FieldFx::default();
        assert!(!has_local(&fx) && !has_screen(&fx));
        local(&mut c, 0, &fx, PIVOT, AS_DRAWN);
        screen(&mut c, 0, &fx, 1234.0, AS_DRAWN);
        assert_eq!(c.shapes.len(), 6);
        assert_eq!(
            c.shapes.iter().map(|s| s.center).collect::<Vec<_>>(),
            before
        );
    }

    #[test]
    fn a_trail_adds_a_copy_of_the_notes_per_step_and_leaves_the_lane_alone() {
        let mut c = field(5);
        let fx = FieldFx {
            echo: 3.0,
            ..FieldFx::default()
        };
        local(&mut c, 0, &fx, PIVOT, AS_DRAWN);
        assert_eq!(
            c.shapes.len(),
            1 + 5 + 3 * 5,
            "one lane, the notes and 3 trails"
        );
        assert!(c.shapes[0].half[0] >= 300.0);
        let last = &c.shapes[c.shapes.len() - 5..];
        assert!(
            last.iter()
                .all(|s| s.fill[3] == 1.0 && s.center[1] == 240.0)
        );
        let faint: Vec<f32> = c.shapes[1..16].iter().map(|s| s.fill[3]).collect();
        assert!(faint.iter().all(|a| *a < 1.0));
    }

    #[test]
    fn the_last_trail_copy_only_has_the_fraction_of_its_strength() {
        let mut c = field(1);
        let fx = FieldFx {
            echo: 1.5,
            echo_fade: 1.0,
            ..FieldFx::default()
        };
        local(&mut c, 0, &fx, PIVOT, AS_DRAWN);
        let alphas: Vec<f32> = c.shapes[1..3].iter().map(|s| s.fill[3]).collect();
        assert_eq!(alphas, [0.5, 1.0]);
    }

    #[test]
    fn a_kaleidoscope_turns_copies_about_the_middle() {
        let mut c = field(2);
        let fx = FieldFx {
            kaleido: 4.0,
            ..FieldFx::default()
        };
        local(&mut c, 0, &fx, PIVOT, AS_DRAWN);
        assert_eq!(c.shapes.len(), 1 + 2 + 3 * 2);
        let want = [640.0 - 190.0, 240.0];
        assert!(c.shapes.iter().any(|s| {
            (s.center[0] - want[0]).abs() < 0.01 && (s.center[1] - want[1]).abs() < 0.01
        }));
    }

    #[test]
    fn chroma_adds_a_red_and_a_blue_copy_as_light_on_top() {
        let mut c = field(3);
        let fx = FieldFx {
            chroma: 10.0,
            ..FieldFx::default()
        };
        local(&mut c, 0, &fx, PIVOT, AS_DRAWN);
        assert_eq!(c.shapes.len(), 1 + 3 + 6);
        let top = &c.shapes[4..];
        assert!(top.iter().all(|s| s.params[2] < -0.5), "added as light");
        assert!(top[0].fill[0] > top[0].fill[2] && top[3].fill[2] > top[3].fill[0]);
        assert_eq!(top[0].center[0], 150.0 - 10.0);
        assert_eq!(top[3].center[0], 150.0 + 10.0);
    }

    #[test]
    fn stretching_makes_ovals_of_the_notes() {
        let mut c = field(1);
        let fx = FieldFx {
            stretch_x: 2.0,
            stretch_y: 0.5,
            ..FieldFx::default()
        };
        local(&mut c, 0, &fx, PIVOT, AS_DRAWN);
        let n = &c.shapes[1];
        assert_eq!((n.half[0], n.half[1]), (36.0, 9.0));
    }

    #[test]
    fn copies_are_capped() {
        let mut c = field(2000);
        let fx = FieldFx {
            echo: 8.0,
            kaleido: 8.0,
            chroma: 30.0,
            ..FieldFx::default()
        };
        local(&mut c, 0, &fx, PIVOT, AS_DRAWN);
        assert!(c.shapes.len() <= 1 + 2000 + MAX_EXTRA_SHAPES + 2000 * 2);
    }

    #[test]
    fn a_glitch_tears_slices_each_clipped_to_its_row_and_replays_the_same() {
        let fx = FieldFx {
            glitch: 1.0,
            seed: 9,
            ..FieldFx::default()
        };
        let run = |t: f64| {
            let mut c = field(8);
            screen(&mut c, 0, &fx, t, AS_DRAWN);
            c
        };
        let (a, b) = (run(5000.0), run(5000.0));
        assert!(a.shapes.len() > 9, "some slice was torn");
        assert!(!a.clips.is_empty());
        assert_eq!(a.clips, b.clips);
        assert_eq!(
            a.shapes.iter().map(|s| s.center).collect::<Vec<_>>(),
            b.shapes.iter().map(|s| s.center).collect::<Vec<_>>()
        );
        let mut next = 9;
        let row_height = VIRTUAL_HEIGHT / 12.0;
        for (range, [x, y, w, h]) in &a.clips {
            assert_eq!(range.start, next);
            assert!(!range.is_empty() && range.end <= a.shapes.len());
            next = range.end;
            assert_eq!((*x, *w), (0.0, 640.0));
            assert!(*y >= 0.0 && y + h <= VIRTUAL_HEIGHT + 0.01);
            assert_eq!(*h, row_height);
            assert_eq!(*y % row_height, 0.0);
            for shape in &a.shapes[range.clone()] {
                assert!(shape.center[1] + shape.half[1] > *y);
                assert!(shape.center[1] - shape.half[1] < y + h);
            }
        }
        assert_eq!(next, a.shapes.len());
        let other = run(5000.0 + 10.0 * GLITCH_STEP_MS);
        assert_ne!(
            a.shapes
                .iter()
                .map(|s| s.center[0].to_bits())
                .collect::<Vec<_>>(),
            other
                .shapes
                .iter()
                .map(|s| s.center[0].to_bits())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_glitch_never_lays_a_copy_of_the_lane_over_the_notes() {
        let fx = FieldFx {
            glitch: 1.0,
            seed: 3,
            ..FieldFx::default()
        };
        for step in 0..40 {
            let mut c = field(8);
            let before = c.shapes.clone();
            screen(
                &mut c,
                0,
                &fx,
                5000.0 + step as f64 * GLITCH_STEP_MS,
                AS_DRAWN,
            );
            assert_eq!(
                c.shapes[..before.len()]
                    .iter()
                    .map(|s| (s.center, s.half))
                    .collect::<Vec<_>>(),
                before
                    .iter()
                    .map(|s| (s.center, s.half))
                    .collect::<Vec<_>>(),
                "the playfield itself is left as it was"
            );
            assert!(
                c.shapes[before.len()..]
                    .iter()
                    .all(|s| !is_panel(s, c.width, AS_DRAWN)),
                "step {step}: a panel-sized copy lies over the notes"
            );
        }
    }

    #[test]
    fn washes_vignette_and_flash_lie_over_the_picture() {
        let mut c = field(1);
        let fx = FieldFx {
            wash: 1.0,
            wash_hue: 120.0,
            vignette: 1.0,
            flash: 1.0,
            ..FieldFx::default()
        };
        screen(&mut c, 0, &fx, 0.0, AS_DRAWN);
        let wash = &c.shapes[2];
        assert!(
            wash.fill[1] > wash.fill[0] && wash.fill[1] > wash.fill[2],
            "green"
        );
        assert!(c.shapes.len() > 2 + 10, "the vignette's rings");
        let flash = c.shapes.last().unwrap();
        assert_eq!(flash.fill, [1.0, 1.0, 1.0, 0.9]);
        assert!(flash.params[2] < -0.5, "added as light");
    }

    #[test]
    fn the_playfield_or_its_lane_alone_turns_see_through() {
        let mut c = field(2);
        let fx = FieldFx {
            lane_fade: 1.0,
            ..FieldFx::default()
        };
        screen(&mut c, 0, &fx, 0.0, AS_DRAWN);
        assert_eq!(c.shapes[0].fill[3], 0.0, "the lane is gone");
        assert_eq!(c.shapes[1].fill[3], 1.0, "the notes are kept");
        let mut c = field(2);
        let fx = FieldFx {
            fade: 0.75,
            ..FieldFx::default()
        };
        screen(&mut c, 1, &fx, 0.0, AS_DRAWN);
        assert_eq!(
            c.shapes[0].fill[3], 1.0,
            "what was drawn before is left alone"
        );
        assert!(c.shapes[1..].iter().all(|s| s.fill[3] == 0.25));
        assert_eq!(c.shapes.len(), 3, "nothing added");
    }

    #[test]
    fn copies_lanes_go_behind_the_playfield_and_their_notes_over_its_lane() {
        use super::super::runtime::CopyFx;
        let mut c = field(2);
        let mut fx = FieldFx::default();
        fx.copies[0] = CopyFx {
            show: 0.5,
            y: -100.0,
            ..CopyFx::default()
        };
        fx.copies[2] = CopyFx {
            show: 1.0,
            lane_fade: 1.0,
            turn: 180.0,
            ..CopyFx::default()
        };
        copies(&mut c, 0, &fx, [320.0, 240.0], Unmove::NONE, AS_DRAWN);
        assert_eq!(c.shapes.len(), 1 + 1 + 2 + 2 + 2);
        assert_eq!(c.shapes[0].fill[3], 0.5, "the copy's lane, behind");
        assert_eq!(c.shapes[0].center[1], 140.0, "a hundred up");
        assert_eq!(c.shapes[1].fill[3], 1.0, "the field's own lane");
        assert!(c.shapes[2..4].iter().all(|s| s.fill[3] == 0.5));
        assert_eq!(c.shapes[2].center, [150.0, 140.0]);
        let at = c.shapes[4].center;
        assert!(
            (at[0] - 490.0).abs() < 1e-3 && (at[1] - 240.0).abs() < 1e-3,
            "turned about the middle: {at:?}"
        );
        assert_eq!(
            c.shapes[6].center,
            [150.0, 240.0],
            "the field's notes, on top"
        );
        let mut c = field(1);
        copies(
            &mut c,
            0,
            &FieldFx::default(),
            [320.0, 240.0],
            Unmove::NONE,
            AS_DRAWN,
        );
        assert_eq!(c.shapes.len(), 2, "no copies, nothing added");
    }

    #[test]
    fn a_zoomed_out_lane_is_still_the_lane() {
        use super::super::runtime::CopyFx;
        let mut c = field(2);
        c.rotate_since(0, PIVOT, 0.0, 0.4, PIVOT);
        let fx = FieldFx {
            lane_fade: 1.0,
            ..FieldFx::default()
        };
        screen(&mut c, 0, &fx, 0.0, [0.4, 0.4]);
        assert_eq!(c.shapes[0].fill[3], 0.0, "the lane is gone");
        assert!(
            c.shapes[1..].iter().all(|s| s.fill[3] == 1.0),
            "the notes are kept"
        );
        let mut c = field(2);
        let mut fx = FieldFx::default();
        fx.copies[0] = CopyFx {
            show: 1.0,
            zoom: 0.4,
            ..CopyFx::default()
        };
        copies(&mut c, 0, &fx, [320.0, 240.0], Unmove::NONE, AS_DRAWN);
        assert_eq!(c.shapes.len(), 2 * 3);
        assert!(
            (c.shapes[0].half[0] - 0.4 * 320.0).abs() < 1e-3,
            "the copy's lane first: {:?}",
            c.shapes[0].half
        );
        assert_eq!(c.shapes[1].half[0], 320.0, "then the field's lane");
    }

    #[test]
    fn moving_the_playfield_leaves_its_copies_where_they_are() {
        use super::super::runtime::CopyFx;
        let mut c = field(1);
        let (half, home) = (c.shapes[1].half, [100.0, 240.0]);
        let dest = [160.0, 210.0];
        c.rotate_since(0, home, 0.5, 1.5, dest);
        let mut fx = FieldFx::default();
        fx.copies[0] = CopyFx {
            show: 1.0,
            y: -100.0,
            ..CopyFx::default()
        };
        let unmove = Unmove {
            from: dest,
            angle: -0.5,
            zoom: 1.0 / 1.5,
            to: home,
        };
        copies(&mut c, 0, &fx, [320.0, 240.0], unmove, AS_DRAWN);
        assert_eq!(c.shapes.len(), 4);
        let near =
            |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3;
        assert!(
            near(c.shapes[0].center, [320.0, 140.0]),
            "{:?}",
            c.shapes[0].center
        );
        assert!(
            near(c.shapes[2].center, [150.0, 140.0]),
            "{:?}",
            c.shapes[2].center
        );
        assert!(near(c.shapes[2].half, half), "its own size");
        assert!(c.shapes[2].angle.abs() < 1e-5, "upright");
        assert!(
            !near(c.shapes[3].center, [150.0, 240.0]),
            "the field itself moved"
        );
    }

    #[test]
    fn the_picture_is_cut_into_pieces_pushed_every_other_way() {
        let mut c = field(1);
        let fx = FieldFx {
            slices: 2.0,
            slice_y: 10.0,
            slice_x: 40.0,
            ..FieldFx::default()
        };
        assert!(has_screen(&fx));
        screen(&mut c, 0, &fx, 0.0, AS_DRAWN);
        assert!(c.shapes[..2].iter().all(|s| s.fill[3] == 0.0));
        assert_eq!(c.shapes.len(), 2 + 2 + 1);
        assert_eq!(
            c.shapes[3].center,
            [150.0 - 20.0, 240.0 + 10.0],
            "left: up is down"
        );
        assert_eq!(
            c.shapes[4].center,
            [320.0 + 20.0, 240.0 - 10.0],
            "right: the other way"
        );
        let strips: Vec<[f32; 4]> = c.clips.iter().map(|(_, r)| *r).collect();
        assert_eq!(strips[0][0], -20.0);
        assert_eq!(strips[1][0], 340.0);
        let mut c = field(1);
        let fx = FieldFx {
            slices: 4.0,
            ..FieldFx::default()
        };
        screen(&mut c, 0, &fx, 0.0, AS_DRAWN);
        assert_eq!(c.shapes.len(), 2);
    }

    #[test]
    fn a_blackout_covers_the_screen_and_a_backdrop_goes_under_the_playfield() {
        let mut c = field(1);
        let fx = FieldFx {
            blackout: 1.0,
            flash: 0.5,
            ..FieldFx::default()
        };
        screen(&mut c, 0, &fx, 0.0, AS_DRAWN);
        let n = c.shapes.len();
        assert_eq!(
            c.shapes[n - 2].fill,
            [0.0, 0.0, 0.0, 1.0],
            "black over it all"
        );
        assert!(
            c.shapes[n - 1].params[2] < -0.5,
            "a flash still shows on black"
        );
        let mut c = Canvas::<()> {
            width: 640.0,
            ..Canvas::default()
        };
        let fx = FieldFx {
            backdrop: 0.5,
            ..FieldFx::default()
        };
        backdrop(&mut c, &fx);
        assert_eq!(c.shapes.len(), 1);
        assert_eq!(c.shapes[0].fill, [0.0, 0.0, 0.0, 0.5]);
        backdrop(&mut c, &FieldFx::default());
        assert_eq!(c.shapes.len(), 1, "none without one");
    }

    #[test]
    fn hues_walk_round_the_colour_wheel() {
        assert_eq!(hue_rgb(0.0), [1.0, 0.0, 0.0]);
        assert_eq!(hue_rgb(120.0), [0.0, 1.0, 0.0]);
        assert_eq!(hue_rgb(240.0), [0.0, 0.0, 1.0]);
        assert_eq!(hue_rgb(360.0 + 60.0), hue_rgb(60.0));
        assert_eq!(hue_rgb(-120.0), hue_rgb(240.0));
    }

    #[test]
    fn inserting_keeps_clips_and_marks_on_what_they_belonged_to() {
        let mut c = field(2);
        c.mark_opaque();
        c.clip_since(1, 0.0, 0.0, 10.0, 10.0);
        let marked = c.opaque;
        let extra = vec![c.shapes[1]; 4];
        insert_at(&mut c, 1, extra);
        assert_eq!(c.clips[0].0, 5..7);
        assert_eq!(c.opaque, marked.map(|o| o + 4));
        let mut d = field(2);
        d.mark_opaque();
        let extra = vec![d.shapes[1]; 4];
        insert_at(&mut d, 3, extra);
        assert_eq!(d.opaque, Some(2), "a mark before the insert stays");
    }

    #[test]
    fn every_registry_effect_is_handled_in_its_stage() {
        use super::super::effects::EFFECTS;

        for spec in EFFECTS {
            let mut fx = FieldFx {
                seed: 9,
                ..FieldFx::default()
            };
            for &prop in spec.params {
                let p = prop.param();
                let active_val = if (p.max - p.default).abs() > 1e-6 {
                    p.max
                } else {
                    p.min
                };
                fx.set(prop, active_val);
            }
            assert!(
                spec.is_active(&fx),
                "effect {} should be active with extreme params",
                spec.id
            );
            assert!(fx.has_stage(spec.stage));

            let mut vals = [0.0f32; MAX_EFFECT_PARAMS];
            let n = fx.effect_values(spec, &mut vals);
            let mut c = field(4);
            let handled = match spec.stage {
                Stage::Backdrop => apply_backdrop_effect(&mut c, spec.id, &vals[..n]),
                Stage::Local => {
                    assert!(has_local(&fx));
                    let mut ctx = LocalContext {
                        start: 0,
                        pivot: PIVOT,
                        size: AS_DRAWN,
                        body: None,
                        behind: Vec::new(),
                        budget: MAX_EXTRA_SHAPES,
                    };
                    apply_local_effect(&mut c, &mut ctx, spec.id, &vals[..n])
                }
                Stage::Screen => {
                    assert!(has_screen(&fx));
                    apply_screen_effect(&mut c, 0, AS_DRAWN, fx.seed, 5000.0, spec.id, &vals[..n])
                }
                Stage::Transform => panic!("unexpected transform effect {}", spec.id),
            };
            assert!(
                handled,
                "effect {} in stage {:?} is not handled by screen renderer",
                spec.id, spec.stage
            );
        }
    }
}
