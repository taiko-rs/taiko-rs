use super::atlas::PerSprite;
use super::text::TextSizes;

/// Virtual canvas height. Width follows the window aspect ratio.
pub const VIRTUAL_HEIGHT: f32 = 480.0;

/// How tall the interface's own space is on a desktop at `ui_scale` 1 (`Canvas::begin_space`):
/// a unit is a pixel at 720p, 1.5 at 1080p and 2 at 1440p, where the screen's 480 units are
/// 1.5, 2.25 and 3.
pub const UI_SPACE_HEIGHT: f32 = 720.0;

/// How tall the interface's space is at `ui_scale` (bigger `ui_scale`, fewer units, all bigger).
pub fn ui_space_height(ui_scale: f32) -> f32 {
    let scale = if ui_scale.is_finite() {
        ui_scale.clamp(0.5, 2.0)
    } else {
        1.0
    };
    UI_SPACE_HEIGHT / scale
}

/// A screen drawn in a space of its own, `Canvas::begin_space` to `Canvas::end_space`: how its
/// units map onto the screen's, and what the canvas had before it.
#[must_use = "end_space puts the canvas back"]
pub struct Space {
    pub(super) scale: f32,
    pub(super) left: f32,
    pub(super) start: usize,
    pub(super) hits: usize,
    pub(super) regions: usize,
    pub(super) width: f32,
    pub(super) height: f32,
    pub(super) left_before: f32,
    pub(super) mouse: (f32, f32),
    pub(super) grid: f32,
    pub(super) art_grid: f32,
    pub(super) art_origin: [f32; 2],
    pub(super) font_scale: f32,
    pub(super) text: TextSizes,
    pub(super) disc: Option<[f32; 4]>,
}

impl Space {
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// A point of the space on the screen (virtual units, 480 tall): for what other screens
    /// take from this one, as the place a note flies to.
    pub fn to_screen(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        [(x + self.left) * self.scale, y * self.scale]
    }

    /// A rect `[x, y, w, h]` of the space on the screen.
    pub fn rect_to_screen(&self, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
        let [x, y] = self.to_screen([x, y]);
        [x, y, w * self.scale, h * self.scale]
    }

    /// A point of the screen in the space.
    pub fn to_space(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        [x / self.scale - self.left, y / self.scale]
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Shape {
    pub center: [f32; 2],
    pub half: [f32; 2],
    pub fill: [f32; 4],
    pub border: [f32; 4],
    /// x: corner radius, y: border width, z: glow/softness width. w says what the shape is: a half
    /// clip (0 none, 1 left, 2 right) or a plain shape's kind (`SHADE_ACROSS`, `SHADE_EASED`,
    /// `GROUND_SHADE`); a skin image (`SPRITE_BASE` + `Sprite`, tinted by `fill`); a character of
    /// the font (`GLYPH_BASE` + `font::index`, in `fill`, sampled from the font atlas) or of the
    /// system font (`system_font::BASE` + its slot); a profile picture (-1 - its `avatars` slot,
    /// rounded by x, faded by fill's alpha); a map picture (-`PICTURE_BASE` - slot) or a card
    /// picture (-`CARD_BASE` - slot).
    pub params: [f32; 4],
    /// Rotation (radians, clockwise on screen) about the centre; 0 for nearly everything.
    pub angle: f32,
}

pub(super) const GLYPH_BASE: f32 = 100.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sprite {
    HitCircle,
    HitCircleOverlay,
    BigCircle,
    BigCircleOverlay,
    RollMiddle,
    RollEnd,
    SpinnerWarning,
    SpinnerCircle,
    SpinnerApproach,
    RollTick,
    LaneBar,
    LaneKiai,
    Barline,
    HitTarget,
    HitTargetBig,
    DrumPanel,
    DrumInner,
    DrumInnerFlipped,
    DrumOuter,
    DrumOuterFlipped,
    JudgeGreat,
    JudgeOk,
    JudgeMiss,
    Score0,
    Score1,
    Score2,
    Score3,
    Score4,
    Score5,
    Score6,
    Score7,
    Score8,
    Score9,
    ScorePercent,
    ScoreDot,
    Combo0,
    Combo1,
    Combo2,
    Combo3,
    Combo4,
    Combo5,
    Combo6,
    Combo7,
    Combo8,
    Combo9,
    HealthBg,
    HealthFill,
    Overtime0,
    Overtime1,
    Overtime2,
    Overtime3,
    Overtime4,
    Overtime5,
    Overtime6,
    Overtime7,
}

/// How many `Sprite`s there are (the shader's `sprites` array is this long too).
pub const SPRITES: usize = 55;

/// How many frames of a skin's Overtime animation are kept.
pub const OVERTIME_FRAMES: usize = 8;

impl Sprite {
    pub const ALL: [Sprite; SPRITES] = [
        Sprite::HitCircle,
        Sprite::HitCircleOverlay,
        Sprite::BigCircle,
        Sprite::BigCircleOverlay,
        Sprite::RollMiddle,
        Sprite::RollEnd,
        Sprite::SpinnerWarning,
        Sprite::SpinnerCircle,
        Sprite::SpinnerApproach,
        Sprite::RollTick,
        Sprite::LaneBar,
        Sprite::LaneKiai,
        Sprite::Barline,
        Sprite::HitTarget,
        Sprite::HitTargetBig,
        Sprite::DrumPanel,
        Sprite::DrumInner,
        Sprite::DrumInnerFlipped,
        Sprite::DrumOuter,
        Sprite::DrumOuterFlipped,
        Sprite::JudgeGreat,
        Sprite::JudgeOk,
        Sprite::JudgeMiss,
        Sprite::Score0,
        Sprite::Score1,
        Sprite::Score2,
        Sprite::Score3,
        Sprite::Score4,
        Sprite::Score5,
        Sprite::Score6,
        Sprite::Score7,
        Sprite::Score8,
        Sprite::Score9,
        Sprite::ScorePercent,
        Sprite::ScoreDot,
        Sprite::Combo0,
        Sprite::Combo1,
        Sprite::Combo2,
        Sprite::Combo3,
        Sprite::Combo4,
        Sprite::Combo5,
        Sprite::Combo6,
        Sprite::Combo7,
        Sprite::Combo8,
        Sprite::Combo9,
        Sprite::HealthBg,
        Sprite::HealthFill,
        Sprite::Overtime0,
        Sprite::Overtime1,
        Sprite::Overtime2,
        Sprite::Overtime3,
        Sprite::Overtime4,
        Sprite::Overtime5,
        Sprite::Overtime6,
        Sprite::Overtime7,
    ];

    /// The score font's glyph for `ch` (digits, '%' and '.').
    pub fn score_glyph(ch: char) -> Option<Sprite> {
        match ch {
            '0'..='9' => Some(Sprite::ALL[Sprite::Score0 as usize + ch as usize - '0' as usize]),
            '%' => Some(Sprite::ScorePercent),
            '.' => Some(Sprite::ScoreDot),
            _ => None,
        }
    }

    /// The combo font's glyph for `ch` (digits).
    pub fn combo_glyph(ch: char) -> Option<Sprite> {
        ch.to_digit(10)
            .map(|d| Sprite::ALL[Sprite::Combo0 as usize + d as usize])
    }
}
pub(crate) const SPRITE_BASE: f32 = 10.0;

/// A plain shape's kind (`params[3]`) for `Canvas::shade_across`: its fill sweeps from `fill`
/// to `border` across it.
pub const SHADE_ACROSS: f32 = 3.0;
/// A plain shape's kind for `Canvas::shade_eased`: as `SHADE_ACROSS`, eased in and out (no edge
/// shows where it starts or ends against something of its colour).
pub const SHADE_EASED: f32 = 4.0;
/// A plain shape's kind for `Canvas::ground_shade`: `fill` over it all, darker towards its
/// edges up to `border`'s alpha.
/// (Not 5: #643's frosted routes had that, and a test keeps it unused.)
pub const GROUND_SHADE: f32 = 7.0;

pub(super) fn flip_x(sh: &mut Shape) {
    let sprite = |s: Sprite| SPRITE_BASE + s as usize as f32;
    let pairs = [
        (Sprite::DrumInner, Sprite::DrumInnerFlipped),
        (Sprite::DrumOuter, Sprite::DrumOuterFlipped),
    ];
    sh.angle = -sh.angle;
    if sh.params[3] == SHADE_ACROSS || sh.params[3] == SHADE_EASED {
        std::mem::swap(&mut sh.fill, &mut sh.border);
    } else if (0.5..2.5).contains(&sh.params[3]) {
        sh.params[3] = 3.0 - sh.params[3];
    } else if sh.params[3] == sprite(Sprite::RollEnd) {
        sh.angle += std::f32::consts::PI;
    } else if let Some(&(a, b)) = pairs
        .iter()
        .find(|&&(a, b)| sh.params[3] == sprite(a) || sh.params[3] == sprite(b))
    {
        sh.params[3] = if sh.params[3] == sprite(a) {
            sprite(b)
        } else {
            sprite(a)
        };
    }
}

pub(super) const QUAD_EDGE_PAD: f32 = 0.5;
pub(super) const QUAD_PICTURE_PAD: f32 = 1.5;

pub(super) const SHAPE_VERTICES: u32 = 8;
pub(super) const OCTAGON_REACH: f32 = 1.085;

pub fn is_circle(half: [f32; 2], params: [f32; 4]) -> bool {
    (-0.5..=9.5).contains(&params[3])
        && (half[0] - half[1]).abs() < 0.001
        && params[0] >= half[0].min(half[1]) - 0.001
}

/// A shape's quad's margin in pixels at `ppu` pixels per unit (the vertex shader's `pad`).
pub fn quad_pad_px(params: [f32; 4], ppu: f32) -> f32 {
    let plain = (-0.5..=9.5).contains(&params[3]);
    let base = if params[3] >= -0.5 {
        QUAD_EDGE_PAD
    } else {
        QUAD_PICTURE_PAD
    };
    base + if plain { params[2].max(0.0) * ppu } else { 0.0 }
}

/// The pixels a shape's quad covers on a target `target_h` pixels tall, padding for anti-aliasing and
/// glow included; 0 for a shape the vertex shader discards.
pub fn shape_pixels(sh: &Shape, target_h: u32) -> f32 {
    if sh.fill[3] <= 0.0 && sh.border[3] <= 0.0 {
        return 0.0;
    }
    let ppu = target_h as f32 / VIRTUAL_HEIGHT;
    let pad = quad_pad_px(sh.params, ppu);
    let side = |half: f32| (half * ppu + pad) * 2.0;
    if is_circle(sh.half, sh.params) {
        let reach = (sh.half[0] * ppu + pad) * OCTAGON_REACH;
        return 8.0 * 0.5 * reach * reach * std::f32::consts::FRAC_1_SQRT_2;
    }
    side(sh.half[0]) * side(sh.half[1])
}

pub(super) fn drawn_shapes(
    shapes: &[Shape],
    trims: &PerSprite<[f32; 4]>,
    hide: Option<usize>,
    out: &mut Vec<Shape>,
) -> bool {
    let mut changed = trim_sprites(shapes, trims, out);
    if let Some(i) = hide.filter(|&i| i < shapes.len()) {
        if !changed {
            out.clear();
            out.extend_from_slice(shapes);
            changed = true;
        }
        out[i].fill[3] = 0.0;
        out[i].border[3] = 0.0;
    }
    changed
}

pub(crate) fn foldable_ground(
    shapes: &[Shape],
    bottom: Option<f32>,
    cut: &[std::ops::Range<usize>],
    opaque: Option<usize>,
    between: bool,
) -> Option<usize> {
    if between || bottom.is_none_or(|a| a < 1.0) {
        return None;
    }
    let i = shapes
        .iter()
        .position(|sh| sh.fill[3] > 0.0 || sh.border[3] > 0.0)?;
    let sh = &shapes[i];
    (sh.params[3] == GROUND_SHADE
        && sh.angle == 0.0
        && opaque != Some(i)
        && !cut.iter().any(|r| r.contains(&i)))
    .then_some(i)
}

pub(crate) fn trim_sprites(
    shapes: &[Shape],
    trims: &PerSprite<[f32; 4]>,
    out: &mut Vec<Shape>,
) -> bool {
    if trims.iter().all(|t| *t == [0.0; 4]) {
        return false;
    }
    out.clear();
    out.extend(shapes.iter().map(|&sh| trim_sprite(sh, trims)));
    true
}

fn trim_sprite(mut sh: Shape, trims: &PerSprite<[f32; 4]>) -> Shape {
    let k = sh.params[3] - SPRITE_BASE;
    if !(-0.5..SPRITES as f32 - 0.5).contains(&k) {
        return sh;
    }
    let [l, t, r, b] = trims[k.round() as usize];
    if [l, t, r, b] == [0.0; 4] {
        return sh;
    }
    let (dx, dy) = ((l - r) * sh.half[0], (t - b) * sh.half[1]);
    let (sin, cos) = sh.angle.sin_cos();
    sh.center = [
        sh.center[0] + dx * cos - dy * sin,
        sh.center[1] + dx * sin + dy * cos,
    ];
    sh.half = [sh.half[0] * (1.0 - l - r), sh.half[1] * (1.0 - t - b)];
    sh
}

pub fn rotate_shapes(
    shapes: &mut [Shape],
    pivot: [f32; 2],
    angle: f32,
    scale: f32,
    dest: [f32; 2],
) {
    let (sin, cos) = angle.sin_cos();
    for sh in shapes {
        let (x, y) = (
            (sh.center[0] - pivot[0]) * scale,
            (sh.center[1] - pivot[1]) * scale,
        );
        sh.center = [dest[0] + x * cos - y * sin, dest[1] + x * sin + y * cos];
        sh.half = [sh.half[0] * scale, sh.half[1] * scale];
        if sh.params[3] < crate::system_font::BASE {
            sh.params[0] *= scale;
            sh.params[1] *= scale;
        }
        sh.params[2] *= scale;
        sh.angle += angle;
    }
}
