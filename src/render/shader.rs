use super::atlas::{CARD_CELL, CARD_SIDE, MEDIA_SIDE, PICTURE_CELL};
use super::shape::{OCTAGON_REACH, QUAD_EDGE_PAD, QUAD_PICTURE_PAD, SPRITES};

pub(super) const UPSCALE_SHADER: &str = r#"
struct Place {
    origin: vec2<f32>,
    scale: f32,
    pad: f32,
    glitch: vec2<f32>,
    pad2: vec2<f32>,
}

@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var<uniform> place: Place;

// 0 to 1, the same for the same two numbers and random-looking between them.
fn noise(a: u32, b: u32) -> f32 {
    var h = (a * 0x9E3779B1u) ^ (b * 0x85EBCA6Bu);
    h = (h ^ (h >> 15u)) * 0x2C1B3C6Du;
    h = h ^ (h >> 13u);
    return f32(h >> 8u) / 16777216.0;
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    // One triangle covering the viewport.
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let texel = min(vec2<u32>((pos.xy - place.origin) / place.scale), textureDimensions(image) - 1u);
    let strength = place.glitch.x;
    if strength <= 0.0 {
        return textureLoad(image, texel, 0);
    }
    let size = textureDimensions(image);
    let look = u32(place.glitch.y);
    let width = f32(size.x);
    // Thin bands tear on their own, thick ones of three together tear further.
    let band = texel.y / max(size.y / 30u, 1u);
    let thick = band / 3u;
    var shift = 0.0;
    if noise(look, band) < 0.35 {
        shift += (noise(look, band + 1000u) - 0.5) * width * 0.11;
    }
    if noise(look, thick + 2000u) < 0.22 {
        shift += (noise(look, thick + 3000u) - 0.5) * width * 0.2;
    }
    let split = i32(width * 0.008 * strength * (0.5 + noise(look, 4000u)));
    // What's torn off one side comes in at the other.
    let wide = i32(size.x);
    let x = i32(texel.x) + i32(shift * strength) + wide;
    let red = textureLoad(image, vec2<u32>(u32((x + split + wide) % wide), texel.y), 0);
    let green = textureLoad(image, vec2<u32>(u32(x % wide), texel.y), 0);
    let blue = textureLoad(image, vec2<u32>(u32((x - split + wide) % wide), texel.y), 0);
    return vec4<f32>(red.r, green.g, blue.b, 1.0);
}
"#;

pub(super) const BLUR_SHADER: &str = r#"
@group(0) @binding(0) var a: texture_2d<f32>;
@group(0) @binding(1) var b: texture_2d<f32>;
@group(0) @binding(2) var s: sampler;
@group(0) @binding(3) var<uniform> u: vec4<f32>;

struct V { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };

@vertex
fn vs(@builtin(vertex_index) i: u32) -> V {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var o: V;
    o.pos = vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
    o.uv = vec2<f32>(p.x, 1.0 - p.y);
    return o;
}

@fragment
fn down(in: V) -> @location(0) vec4<f32> {
    return textureSampleLevel(a, s, in.uv, 0.0);
}

@fragment
fn gauss(in: V) -> @location(0) vec4<f32> {
    var sum = vec4<f32>(0.0);
    var total = 0.0;
    for (var i = -7; i <= 7; i += 1) {
        let k = f32(i);
        let w = exp(-k * k * u.z);
        sum += w * textureSampleLevel(a, s, in.uv + u.xy * k, 0.0);
        total += w;
    }
    return sum / total;
}

@fragment
fn composite(in: V) -> @location(0) vec4<f32> {
    let sharp = textureSampleLevel(a, s, in.uv, 0.0);
    let soft = textureSampleLevel(b, s, in.uv, 0.0);
    return mix(sharp, soft, u.x);
}
"#;

pub(super) fn bg_shader() -> String {
    BG_SHADER.replace("GROUND_ALPHA_FN", GROUND_ALPHA_WGSL)
}

pub(super) const BG_UNIFORM_FLOATS: usize = 20;

const BG_SHADER: &str = r#"
struct Bg { uv: vec4<f32>, params: vec4<f32>, ground: vec4<f32>, ground_edge: vec4<f32>, ground_rect: vec4<f32> };
@group(0) @binding(0) var<uniform> bg: Bg;
@group(0) @binding(1) var luma: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var chroma: texture_2d<f32>;

struct V { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };

@vertex
fn vs(@builtin(vertex_index) vi: u32) -> V {
    let c = vec2<f32>(f32(vi & 1u), f32((vi >> 1u) & 1u));
    var o: V;
    o.pos = vec4<f32>(c.x * 2.0 - 1.0, 1.0 - c.y * 2.0, 0.0, 1.0);
    o.uv = mix(bg.uv.xy, bg.uv.zw, c);
    return o;
}

@group(0) @binding(4) var luma_blur: texture_2d<f32>;
@group(0) @binding(5) var chroma_blur: texture_2d<f32>;

// YCbCr (JPEG's full-range BT.601) back to RGB.
fn to_rgb(y: f32, cbcr: vec2<f32>) -> vec3<f32> {
    let c = cbcr - vec2<f32>(0.5);
    return vec3<f32>(y + 1.402 * c.y, y - 0.344136 * c.x - 0.714136 * c.y, y + 1.772 * c.x);
}

@fragment
fn fs(i: V) -> @location(0) vec4<f32> {
    // params: brightness, opacity (for cross-fading into a new background), how far into its
    // blurred copy (song select's main look and the idle screen).
    // In a song (z == 0) only the sharp planes are read; in song select and idle (z >= 1) only
    // the small blurred planes are read; only while fading between them are both read.
    // The image has no mipmaps, so level 0 is what `textureSample` read too.
    var rgb: vec3<f32>;
    if bg.params.z >= 1.0 {
        rgb = to_rgb(
            textureSampleLevel(luma_blur, samp, i.uv, 0.0).r,
            textureSampleLevel(chroma_blur, samp, i.uv, 0.0).rg,
        );
    } else {
        rgb = to_rgb(
            textureSampleLevel(luma, samp, i.uv, 0.0).r,
            textureSampleLevel(chroma, samp, i.uv, 0.0).rg,
        );
        if bg.params.z > 0.0 {
            let soft = to_rgb(
                textureSampleLevel(luma_blur, samp, i.uv, 0.0).r,
                textureSampleLevel(chroma_blur, samp, i.uv, 0.0).rg,
            );
            rgb = mix(rgb, soft, bg.params.z);
        }
    }
    var out = clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)) * bg.params.x;
    // Song select's ground over it, as its shape would have laid it over (`foldable_ground`).
    if (bg.ground.a > 0.0 || bg.ground_edge.x > 0.0) {
        let r = bg.ground_rect;
        let half = (r.zw - r.xy) * 0.5;
        let local = i.pos.xy - (r.xy + half);
        let q = abs(local) - half;
        let d = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0);
        let a = ground_alpha(local, half, bg.ground.a, bg.ground_edge.x) * clamp(0.5 - d, 0.0, 1.0);
        out = mix(out, bg.ground.rgb, a);
    }
    return vec4<f32>(out, bg.params.y);
}

GROUND_ALPHA_FN
"#;

pub(super) const DISC_SHADER: &str = r#"
struct Disc { rect: vec4<f32>, turn: vec4<f32> };
@group(0) @binding(0) var<uniform> disc: Disc;
@group(0) @binding(1) var luma: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var chroma: texture_2d<f32>;

struct V { @builtin(position) pos: vec4<f32>, @location(0) p: vec2<f32> };

@vertex
fn vs(@builtin(vertex_index) vi: u32) -> V {
    let c = vec2<f32>(f32(vi & 1u), f32((vi >> 1u) & 1u)) * 2.0 - vec2<f32>(1.0);
    var o: V;
    o.pos = vec4<f32>(disc.rect.x + c.x * disc.rect.z, disc.rect.y - c.y * disc.rect.w, 0.0, 1.0);
    o.p = c;
    return o;
}

@fragment
fn fs(i: V) -> @location(0) vec4<f32> {
    let r = length(i.p);
    let edge = fwidth(r);
    let alpha = 1.0 - smoothstep(1.0 - edge, 1.0, r);
    let q = vec2<f32>(i.p.x * disc.turn.x + i.p.y * disc.turn.y, i.p.y * disc.turn.x - i.p.x * disc.turn.y);
    let uv = vec2<f32>(0.5) + q * disc.turn.zw * 0.5;
    // The image is much bigger than the disc and has no mipmaps: averaging what one screen pixel
    // covers keeps it from shimmering as it turns.
    let dx = dpdx(uv);
    let dy = dpdy(uv);
    var y = 0.0;
    var c = vec2<f32>(0.0);
    for (var a = 0; a < 4; a++) {
        for (var b = 0; b < 4; b++) {
            let at = uv + dx * ((f32(a) + 0.5) / 4.0 - 0.5) + dy * ((f32(b) + 0.5) / 4.0 - 0.5);
            y += textureSample(luma, samp, at).r;
            c += textureSample(chroma, samp, at).rg;
        }
    }
    y /= 16.0;
    c = c / 16.0 - vec2<f32>(0.5);
    let rgb = vec3<f32>(y + 1.402 * c.y, y - 0.344136 * c.x - 0.714136 * c.y, y + 1.772 * c.x);
    return vec4<f32>(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), alpha);
}
"#;

pub(super) fn shape_binding_stages(binding: u32) -> wgpu::ShaderStages {
    if binding == 0 {
        wgpu::ShaderStages::VERTEX
    } else {
        wgpu::ShaderStages::FRAGMENT
    }
}

pub(super) fn shape_shader(custom_height: u32) -> String {
    SHADER
        .replace("GROUND_ALPHA_FN", GROUND_ALPHA_WGSL)
        .replace("OCTAGON_REACH", &format!("{OCTAGON_REACH:?}"))
        .replace("QUAD_EDGE_PAD", &format!("{QUAD_EDGE_PAD:?}"))
        .replace("QUAD_PICTURE_PAD", &format!("{QUAD_PICTURE_PAD:?}"))
        .replace("SPRITE_COUNT", &SPRITES.to_string())
        .replace("SPRITE_LAST", &(SPRITES - 1).to_string())
        .replace("CUSTOM_BASE", &format!("{:.1}", crate::system_font::BASE))
        .replace("CUSTOM_WIDTH", &crate::system_font::WIDTH.to_string())
        .replace("CUSTOM_HEIGHT", &custom_height.to_string())
        .replace("FONT_COLS", &crate::font::ATLAS_COLS.to_string())
        .replace("FONT_CELL_W", &crate::font::CELL_W.to_string())
        .replace("CJK_BASE", &crate::font::CHINESE_BASE.to_string())
        .replace("CJK_COLS", &crate::font::CHINESE_COLS.to_string())
        .replace("CJK_SIDE", &crate::font::CHINESE_SIDE.to_string())
        .replace("CJK_Y", &crate::font::CHINESE_Y.to_string())
        .replace("AVATAR_GRID", &crate::avatars::GRID.to_string())
        .replace("AVATAR_CELL", &crate::avatars::CELL.to_string())
        .replace("MEDIA_SIDE", &MEDIA_SIDE.to_string())
        .replace("PICTURE_CELL", &PICTURE_CELL.to_string())
        .replace("CARD_CELL_X", &CARD_CELL[0].to_string())
        .replace("CARD_CELL_Y", &CARD_CELL[1].to_string())
        .replace("CARD_SIDE_X", &CARD_SIDE[0].to_string())
        .replace("CARD_SIDE_Y", &CARD_SIDE[1].to_string())
}

const GROUND_ALPHA_WGSL: &str = r#"
// `Canvas::ground_shade`'s alpha at `local` (from the middle of a rect `half` in size): `dim`
// over it all and, up to `edge`, eased in from each side over a fifth of its width and in eight
// steps from the top and the bottom over 16% of its height, half as strong; all of them laid
// over one another as separate shapes of one colour would be.
fn ground_alpha(local: vec2<f32>, half: vec2<f32>, dim: f32, edge: f32) -> f32 {
    let size = 2.0 * half;
    let p = local + half;
    let side = max(size.x * 0.2, 1e-4);
    let left = edge * (1.0 - smoothstep(0.0, 1.0, clamp(p.x / side, 0.0, 1.0)));
    let right = edge * (1.0 - smoothstep(0.0, 1.0, clamp((size.x - p.x) / side, 0.0, 1.0)));
    let band = max(size.y * 0.02, 1e-4);
    var top = 0.0;
    var bottom = 0.0;
    let kt = floor(p.y / band);
    if (kt >= 0.0 && kt < 8.0) {
        let f = 1.0 - (kt + 0.5) / 8.0;
        top = edge * f * f * (3.0 - 2.0 * f) / 2.0;
    }
    let kb = floor((size.y - p.y) / band);
    if (kb >= 0.0 && kb < 8.0) {
        let f = 1.0 - (kb + 0.5) / 8.0;
        bottom = edge * f * f * (3.0 - 2.0 * f) / 2.0;
    }
    return 1.0 - (1.0 - dim) * (1.0 - left) * (1.0 - right) * (1.0 - top) * (1.0 - bottom);
}
"#;

const SHADER: &str = r#"
struct Globals { screen_px: vec2<f32>, px_per_unit: f32, _pad: f32, origin: vec2<f32>, _pad2: vec2<f32> };
@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var<uniform> sprites: array<vec4<f32>, SPRITE_COUNT>;
@group(0) @binding(2) var atlas: texture_2d<f32>;
@group(0) @binding(3) var samp: sampler;
@group(0) @binding(4) var font: texture_2d<f32>;
@group(0) @binding(5) var avatars: texture_2d<f32>;
@group(0) @binding(6) var cards: texture_2d<f32>;

struct Inst {
    @location(0) center: vec2<f32>,
    @location(1) half: vec2<f32>,
    @location(2) fill: vec4<f32>,
    @location(3) border: vec4<f32>,
    @location(4) params: vec4<f32>,
    @location(5) angle: f32,
};

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) half: vec2<f32>,
    @location(2) @interpolate(flat) fill: vec4<f32>,
    @location(3) @interpolate(flat) border: vec4<f32>,
    @location(4) @interpolate(flat) params: vec4<f32>,
};

@vertex
fn vs(@builtin(vertex_index) vi: u32, inst: Inst) -> VOut {
    // A quad is the first four of the eight vertices (the rest repeat the last, drawing nothing).
    let quad_vi = min(vi, 3u);
    let corner = vec2<f32>(f32(quad_vi & 1u), f32((quad_vi >> 1u) & 1u)) * 2.0 - 1.0;
    // Everything below is in physical pixels so anti-aliasing is exactly one pixel wide.
    let half_px = inst.half * g.px_per_unit;
    let has_glow = inst.params.w >= -0.5 && inst.params.w <= 9.5;
    let pad = select(QUAD_PICTURE_PAD, QUAD_EDGE_PAD, inst.params.w >= -0.5)
        + select(0.0, max(inst.params.z, 0.0) * g.px_per_unit, has_glow);
    var local = corner * (half_px + vec2<f32>(pad));
    // A circle's quad is an octagon round it, a fifth less to fill than the square.
    let is_circle = has_glow && abs(inst.half.x - inst.half.y) < 0.001
        && inst.params.x >= min(inst.half.x, inst.half.y) - 0.001;
    if (is_circle) {
        // A strip round the octagon, from both ends in turn.
        let k = select(7u - vi / 2u, vi / 2u, (vi & 1u) == 0u);
        let angle = (f32(k) + 0.5) * 0.7853982;
        local = vec2<f32>(cos(angle), sin(angle)) * ((half_px.x + pad) * OCTAGON_REACH);
    }
    let center_px = inst.center * g.px_per_unit + g.origin;
    // Rotated shapes turn their quad; the fragment works in the shape's own (unrotated) frame.
    let cs = vec2<f32>(cos(inst.angle), sin(inst.angle));
    let p = center_px + vec2<f32>(local.x * cs.x - local.y * cs.y, local.x * cs.y + local.y * cs.x);
    var out: VOut;
    out.pos = vec4<f32>(p.x / g.screen_px.x * 2.0 - 1.0, 1.0 - p.y / g.screen_px.y * 2.0, 0.0, 1.0);
    out.local = local;
    out.half = half_px;
    out.fill = inst.fill;
    out.border = inst.border;
    out.params = inst.params;
    // Custom glyph dimensions address texture pixels, independently of screen scaling.
    if (inst.params.w < CUSTOM_BASE) {
        out.params = vec4<f32>(inst.params.xyz * g.px_per_unit, inst.params.w);
    }
    if (inst.fill.a <= 0.0 && inst.border.a <= 0.0) {
        // Invisible (e.g. a fade at rest): no pixels at all.
        out.pos = vec4<f32>(-2.0, -2.0, 0.0, 1.0);
    }
    return out;
}

GROUND_ALPHA_FN
fn sd_round_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2<f32>(r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

@fragment
fn fs(in: VOut) -> @location(0) vec4<f32> {
    let c = shade(in);
    // Pixels that wouldn't change anything (corners, ring holes, glow tails, the gaps in letters)
    // skip blending, which would read and write the screen for nothing.
    if (c.a < 0.001 && max(c.r, max(c.g, c.b)) < 0.001) {
        discard;
    }
    return c;
}

fn shade(in: VOut) -> vec4<f32> {
    if (in.params.w < -99999.5) {
        // A card's picture (premultiplied): its strip stretched over the quad, tinted by fill.
        // Skip sampling the large card atlas across the faded-out left portion.
        let across = clamp(in.local.x / (2.0 * in.half.x) + 0.5, 0.0, 1.0);
        var come = 1.0;
        if (in.border.w > 0.0) {
            if (across <= in.border.z) {
                return vec4<f32>(0.0);
            }
            let f = clamp((across - in.border.z) / max(in.border.w - in.border.z, 1e-4), 0.0, 1.0);
            come = f * f * (3.0 - 2.0 * f);
        }
        let slot = u32(-in.params.w - 99999.5);
        let per = CARD_SIDE_Xu / CARD_CELL_Xu;
        let cell = vec2<f32>(f32(slot % per), f32(slot / per));
        let size = vec2<f32>(f32(CARD_CELL_X), f32(CARD_CELL_Y));
        let edge = vec2<f32>(0.5) / size;
        // The part of the strip the rect shows (`Canvas::card_picture`): `k` of its width, or
        // `-k` of its height.
        let k = in.params.z / max(in.params.y, 1e-6);
        let part = select(vec2<f32>(1.0, -k), vec2<f32>(k, 1.0), k > 0.0);
        let uv = clamp(in.local / (2.0 * in.half) * part + 0.5, edge, vec2<f32>(1.0) - edge);
        let side = vec2<f32>(textureDimensions(cards));
        // A strip past the rows the texture has grown to yet is not there: clear, as an empty texture was.
        if ((cell.y + 1.0) * size.y > side.y) {
            return vec4<f32>(0.0);
        }
        var t = textureSampleLevel(cards, samp, (cell + uv) * size / side, 0.0);
        // Its colour going to grey across it (`border`: how grey at the left and right edges).
        let grey = mix(in.border.x, in.border.y, across);
        let luma = dot(t.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
        t = vec4<f32>(mix(t.rgb, vec3<f32>(luma), grey), t.a);
        let r = min(in.params.x, min(in.half.x, in.half.y));
        let cover = clamp(0.5 - sd_round_box(in.local, in.half, r), 0.0, 1.0);
        return t * vec4<f32>(in.fill.rgb, 1.0) * in.fill.a * cover * come;
    }
    if (in.params.w < -999.5) {
        // A map's picture (premultiplied), its square stretched over the quad, tinted by fill.
        let slot = u32(-in.params.w - 999.5) + 1u;
        let per = MEDIA_SIDEu / PICTURE_CELLu;
        let cell = vec2<f32>(f32(slot % per), f32(slot / per));
        let edge = 0.5 / f32(PICTURE_CELL);
        let uv = clamp(in.local / (2.0 * in.half) + 0.5, vec2<f32>(edge), vec2<f32>(1.0 - edge));
        let side = vec2<f32>(textureDimensions(avatars));
        // A square past the rows the texture has grown to yet is not there: clear, as an empty texture was.
        if ((cell.y + 1.0) * f32(PICTURE_CELL) > side.y) {
            return vec4<f32>(0.0);
        }
        let t = textureSampleLevel(avatars, samp, (cell + uv) * f32(PICTURE_CELL) / side, 0.0);
        var cover = 1.0;
        if (in.params.y > 0.0) {
            // `Canvas::picture_cover_round_top`: the rect it covers is .yz half, its top
            // corners .x round; when `border.y > 0`, fades out downwards from `border.x` to
            // `border.y` of its height (eased).
            let b = vec2<f32>(in.params.y, in.params.z);
            let r = select(0.0, min(in.params.x, min(b.x, b.y)), in.local.y < 0.0);
            cover = clamp(0.5 - sd_round_box(in.local, b, r), 0.0, 1.0);
            if (in.border.y > 0.0) {
                let down = clamp(in.local.y / (2.0 * b.y) + 0.5, 0.0, 1.0);
                let t = clamp((down - in.border.x) / max(in.border.y - in.border.x, 1e-4), 0.0, 1.0);
                cover *= 1.0 - t * t * (3.0 - 2.0 * t);
            }
        }
        return t * vec4<f32>(in.fill.rgb, 1.0) * in.fill.a * cover;
    }
    if (in.params.w < -0.5) {
        // A profile picture (premultiplied) from its cell of the avatar texture, rounded.
        let slot = u32(-in.params.w - 0.5);
        let cell = vec2<f32>(f32(slot % AVATAR_GRIDu), f32(slot / AVATAR_GRIDu));
        let edge = 0.5 / f32(AVATAR_CELL);
        let uv = clamp(in.local / (2.0 * in.half) + 0.5, vec2<f32>(edge), vec2<f32>(1.0 - edge));
        let t = textureSampleLevel(avatars, samp, (cell + uv) * f32(AVATAR_CELL) / vec2<f32>(textureDimensions(avatars)), 0.0);
        let r = min(in.params.x, min(in.half.x, in.half.y));
        let cover = clamp(0.5 - sd_round_box(in.local, in.half, r), 0.0, 1.0);
        return t * in.fill.a * cover;
    }
    if (in.params.w >= CUSTOM_BASE) {
        // The quad includes padding for shape anti-aliasing; it must not repeat edge texels.
        if (any(abs(in.local) > in.half)) {
            return vec4<f32>(0.0);
        }
        let slot = i32(round(in.params.w - CUSTOM_BASE));
        let origin = vec2<i32>(slot % CUSTOM_WIDTH, i32(textureDimensions(font).y) - CUSTOM_HEIGHT + slot / CUSTOM_WIDTH);
        let uv = clamp(in.local / (2.0 * in.half) + 0.5, vec2<f32>(0.0), vec2<f32>(1.0));
        let pos = (vec2<f32>(origin) + vec2<f32>(1.0) + uv * in.params.xy) / vec2<f32>(textureDimensions(font));
        let a = textureSampleLevel(font, samp, pos, 0.0).r * in.fill.a;
        return vec4<f32>(in.fill.rgb * a, a);
    }
    if (in.params.w > 99.5) {
        // A character: how much of this pixel the font pixels under it cover (a box filter, so
        // edges look like single rects did, with no seams between neighbouring font pixels).
        let glyph = i32(in.params.w - 99.5);
        var bounds = vec2<i32>(i32(round(in.half.x * 7.0 / in.half.y)), 7);
        var cell = vec2<i32>(glyph % FONT_COLS * FONT_CELL_W, glyph / FONT_COLS * 7);
        if (glyph >= CJK_BASE) {
            let cjk = glyph - CJK_BASE;
            bounds = vec2<i32>(CJK_SIDE);
            cell = vec2<i32>(cjk % CJK_COLS * CJK_SIDE, CJK_Y + cjk / CJK_COLS * CJK_SIDE);
        }
        let sample_size = 2.0 * in.half / vec2<f32>(bounds);
        let p = in.local + in.half;
        let lo = (p - vec2<f32>(0.5)) / sample_size;
        let hi = (p + vec2<f32>(0.5)) / sample_size;
        var cover = 0.0;
        for (var y = max(i32(floor(lo.y)), 0); y < min(i32(ceil(hi.y)), bounds.y); y++) {
            let oy = min(hi.y, f32(y + 1)) - max(lo.y, f32(y));
            for (var x = max(i32(floor(lo.x)), 0); x < min(i32(ceil(hi.x)), bounds.x); x++) {
                let ox = min(hi.x, f32(x + 1)) - max(lo.x, f32(x));
                cover += textureLoad(font, cell + vec2<i32>(x, y), 0).r * ox * oy;
            }
        }
        let a = in.fill.a * cover * sample_size.x * sample_size.y;
        return vec4<f32>(in.fill.rgb * a, a);
    }
    if (in.params.w > 9.5) {
        // A skin image (premultiplied), tinted by fill.
        let rect = sprites[min(u32(in.params.w - 9.5), SPRITE_LASTu)];
        let uv = in.local / (2.0 * in.half) + 0.5;
        let t = textureSampleLevel(atlas, samp, rect.xy + clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)) * rect.zw, 0.0);
        let inside = select(0.0, 1.0, all(uv >= vec2<f32>(0.0)) && all(uv <= vec2<f32>(1.0)));
        if (in.params.z < -0.5) {
            // Light (`Canvas::light`): fill added over the image's shape, alpha 0 so it adds.
            return vec4<f32>(in.fill.rgb * t.a * in.fill.a * inside, 0.0);
        }
        return vec4<f32>(t.rgb * in.fill.rgb, t.a) * in.fill.a * inside;
    }
    let r = min(in.params.x, min(in.half.x, in.half.y));
    let d = sd_round_box(in.local, in.half, r);
    let glow = in.params.z;
    var color: vec4<f32>;
    if (glow > 0.0) {
        // Soft falloff outside the shape, used for hit flashes and kiai glow.
        let a = clamp(1.0 - d / glow, 0.0, 1.0);
        color = vec4<f32>(in.fill.rgb, in.fill.a * a * a);
    } else {
        let coverage = clamp(0.5 - d, 0.0, 1.0);
        if (in.params.w > 2.5 && in.params.w < 3.5) {
            // `Canvas::shade_across`: fill at the left edge, border at the right.
            let u = clamp(in.local.x / (2.0 * in.half.x) + 0.5, 0.0, 1.0);
            let c = mix(in.fill, in.border, u);
            color = vec4<f32>(c.rgb, c.a * coverage);
        } else if (in.params.w > 3.5 && in.params.w < 4.5) {
            // `Canvas::shade_eased`: as across, eased in and out; with `params.y > 0`
            // (`shade_eased_fade_down`), also fades out downwards over its bottom `params.y`
            // pixels.
            let u = clamp(in.local.x / (2.0 * in.half.x) + 0.5, 0.0, 1.0);
            let c = mix(in.fill, in.border, smoothstep(0.0, 1.0, u));
            var vfade = 1.0;
            if (in.params.y > 0.0) {
                let whole = 1.0 - in.params.y / max(2.0 * in.half.y, 1e-4);
                let down = clamp(in.local.y / (2.0 * in.half.y) + 0.5, 0.0, 1.0);
                let t = clamp((down - whole) / max(1.0 - whole, 1e-4), 0.0, 1.0);
                vfade = 1.0 - t * t * (3.0 - 2.0 * t);
            }
            color = vec4<f32>(c.rgb, c.a * coverage * vfade);
        } else if (in.params.w > 6.5 && in.params.w < 7.5) {
            color = vec4<f32>(in.fill.rgb, ground_alpha(in.local, in.half, in.fill.a, in.border.a) * coverage);
        } else {
            let bw = in.params.y;
            let inner = clamp(0.5 - (d + bw), 0.0, 1.0);
            let c = mix(in.border, in.fill, select(1.0, inner, bw > 0.0));
            color = vec4<f32>(c.rgb, c.a * coverage);
        }
    }
    let side = in.params.w;
    if (side > 0.5 && side < 2.5) {
        let dir = select(-1.0, 1.0, side > 1.5);
        color.a *= clamp(0.5 + in.local.x * dir, 0.0, 1.0);
    }
    if (glow < -0.5) {
        return vec4<f32>(color.rgb * color.a, 0.0);
    }
    return vec4<f32>(color.rgb * color.a, color.a);
}
"#;
