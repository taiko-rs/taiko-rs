use super::atlas::{
    CARD_BASE, CARD_CELL, CARD_SIDE, CARD_SLOTS, CARD_START_HEIGHT, MEDIA_SIDE, MEDIA_START_HEIGHT,
    PICTURE_BASE, PICTURE_CELL, PICTURE_SLOTS, PerSprite, custom_font_height, fit_atlas_rgba,
    grown_card_height, grown_media_height, path_picture_key,
};
use super::background::{BgImage, bg_window, blurred_size, shrink_blur};
use super::blur::gauss_steps;
use super::canvas::Canvas;
use super::gpu::{PresentChoice, dx12_needs_surface_recreate, swapchain_frame_latency};
use super::pass::{clamp_shapes_and_capacity, flatten_clips, limit_of, scissor};
use super::shader::{
    BLUR_SHADER, DISC_SHADER, UPSCALE_SHADER, bg_shader, shape_binding_stages, shape_shader,
};
use super::shape::{
    GLYPH_BASE, OCTAGON_REACH, QUAD_EDGE_PAD, QUAD_PICTURE_PAD, SHAPE_VERTICES, SPRITE_BASE, Shape,
    Sprite, VIRTUAL_HEIGHT, drawn_shapes, foldable_ground, is_circle, quad_pad_px, shape_pixels,
    trim_sprites,
};
use super::text::TextSizes;
use super::theme::{
    ACCENTS, FRAME, Theme, accent, accent_name, animations, edit_frame_theme, parse_accent, rgba,
    rotate_hue, set_frame_theme, set_frame_time, set_text_grid, snap_to_grid, text_grid, theme,
    tint_grey,
};

#[cfg(test)]
mod scissor_tests {
    use super::scissor;

    #[test]
    fn a_clip_is_rounded_in_to_whole_pixels_never_past_its_edges() {
        let screen = [0.0, 0.0, 1000.0, 500.0];
        let r = [0.1004, 0.101, 0.1002, 0.2];
        assert_eq!(scissor(screen, r, [1000, 500]), [101, 51, 99, 99]);
        let r = [0.1, 0.1, 0.2, 0.2];
        assert_eq!(scissor(screen, r, [1000, 500]), [100, 50, 200, 100]);
        let inset = [20.0, 10.0, 960.0, 480.0];
        assert_eq!(
            scissor(inset, [0.5, 0.5, 0.25, 0.25], [1000, 500]),
            [500, 250, 240, 120]
        );
        assert_eq!(
            scissor(screen, [0.5004, 0.0, 0.0001, 1.0], [1000, 500])[2],
            1
        );
        let off = scissor(screen, [1.2, 0.0, 0.1, 1.0], [1000, 500]);
        assert!(off[0] + off[2] <= 1000, "{off:?}");
    }
}

#[test]
fn a_space_of_the_screens_own_size_leaves_what_is_drawn_in_it_alone() {
    let draw = |h: f32| {
        let mut c = Canvas::<()>::default();
        c.clear(800.0);
        let space = c.begin_space_in(h, TextSizes::SAME, f32::INFINITY);
        let start = c.shapes.len();
        c.rect(100.0, 60.0, 40.0, 20.0, rgba(0xffffff, 1.0));
        c.hit(100.0, 60.0, 40.0, 20.0, ());
        c.clip_since(start, 90.0, 50.0, 60.0, 40.0);
        c.end_space(space);
        let s = c.shapes[start];
        (s.center, s.half, c.hits[0].rect, c.clips[0].1)
    };
    let height = VIRTUAL_HEIGHT;
    assert_eq!(
        draw(height),
        (
            [120.0, 70.0],
            [20.0, 10.0],
            [100.0, 60.0, 40.0, 20.0],
            [90.0, 50.0, 60.0, 40.0]
        )
    );
    let (center, half, hit, clip) = draw(2.0 * height);
    assert_eq!((center, half), ([60.0, 35.0], [10.0, 5.0]));
    assert_eq!(hit, [50.0, 30.0, 20.0, 10.0]);
    assert_eq!(clip, [45.0, 25.0, 30.0, 20.0]);
}

#[test]
fn moving_shapes_moves_their_clips_and_only_theirs() {
    let mut c = Canvas::<()>::default();
    c.clear(800.0);
    c.rect(0.0, 0.0, 10.0, 10.0, rgba(0xffffff, 1.0));
    c.clip_since(0, 0.0, 0.0, 400.0, 480.0);
    let start = c.shapes.len();
    c.rect(100.0, 100.0, 40.0, 40.0, rgba(0xffffff, 1.0));
    c.clip_since(start, 90.0, 80.0, 60.0, 100.0);
    c.transform_since(start, [0.0, 0.0], 0.5, 80.0, 48.0);
    assert_eq!(c.clips[0].1, [0.0, 0.0, 400.0, 480.0]);
    assert_eq!(c.clips[1].1, [125.0, 88.0, 30.0, 50.0]);
    let s = c.shapes[start];
    let [x, y, w, h] = c.clips[1].1;
    assert!(s.center[0] - s.half[0] >= x && s.center[0] + s.half[0] <= x + w);
    assert!(s.center[1] - s.half[1] >= y && s.center[1] + s.half[1] <= y + h);
}

#[test]
fn nested_clips_flatten_to_the_part_both_allow() {
    let frame = [0.0, 0.0, 0.5, 1.0];
    let slice = [0.25, 0.0, 0.5, 0.25];
    let other = [0.0, 0.5, 1.0, 0.5];
    let got = flatten_clips(vec![(0..10, frame), (3..5, slice), (12..14, other)]);
    assert_eq!(
        got,
        vec![
            (0..3, frame),
            (3..5, [0.25, 0.0, 0.25, 0.25]),
            (5..10, frame),
            (12..14, other),
        ]
    );
    let got = flatten_clips(vec![
        (0..4, frame),
        (0..2, slice),
        (2..4, other),
        (6..6, other),
    ]);
    assert_eq!(
        got,
        vec![
            (0..2, [0.25, 0.0, 0.25, 0.25]),
            (2..4, [0.0, 0.5, 0.5, 0.5])
        ]
    );
}

#[test]
fn an_outer_clip_keeps_the_inner_ones_cut_down_to_it() {
    let mut c = Canvas::<()>::default();
    for i in 0..10 {
        c.rect(i as f32, 0.0, 1.0, 1.0, [1.0; 4]);
        if i == 3 {
            c.rect(0.0, 0.0, 1.0, 1.0, [1.0; 4]);
        }
    }
    c.clips.push((5..7, [50.0, 0.0, 100.0, 480.0]));
    c.clip_since(2, 0.0, 10.0, 120.0, 100.0);
    let mut got = c.clips.clone();
    got.sort_by_key(|(r, _)| r.start);
    assert_eq!(
        got,
        vec![
            (2..5, [0.0, 10.0, 120.0, 100.0]),
            (5..7, [50.0, 10.0, 70.0, 100.0]),
            (7..11, [0.0, 10.0, 120.0, 100.0]),
        ]
    );
    let mut c = Canvas::<()>::default();
    c.rect(0.0, 0.0, 1.0, 1.0, [1.0; 4]);
    c.clip_since(0, 1.0, 2.0, 3.0, 4.0);
    assert_eq!(c.clips, vec![(0..1, [1.0, 2.0, 3.0, 4.0])]);
}

#[test]
fn a_frame_s_theme_holds_while_another_thread_draws_with_its_own() {
    let mine = Theme {
        accent: 0x123456,
        animations: false,
        ..Theme::default()
    };
    set_frame_theme(Some(mine));
    let other = std::thread::spawn(|| {
        let before = theme();
        for i in 0..1000 {
            set_frame_theme(Some(Theme {
                accent: i,
                ..Theme::default()
            }));
        }
        (before, accent())
    });
    let (before, seen) = other.join().unwrap();
    assert_eq!(
        accent(),
        0x123456,
        "the frame's accent holds on this thread"
    );
    assert!(!animations());
    assert_eq!(theme(), mine);
    assert_eq!(
        before,
        Theme::DEFAULT,
        "a thread without a frame draws with the defaults"
    );
    assert_eq!(seen, 999, "the other thread draws with its own");
    edit_frame_theme(|t| t.pulse = 0.5);
    assert_eq!(theme().pulse, 0.5);
    assert_eq!(accent(), 0x123456, "an edit keeps the rest");
    set_frame_theme(None);
    assert_eq!(theme(), Theme::DEFAULT);
}

#[test]
fn the_text_grid_and_the_frame_s_time_are_this_thread_s_own() {
    let now = std::time::Instant::now();
    set_text_grid(Some(2.0));
    set_frame_time(Some(now));
    let other = std::thread::spawn(|| (text_grid(), FRAME.with(|f| f.time.get())));
    assert_eq!(other.join().unwrap(), (0.0, None));
    assert_eq!(text_grid(), 2.0);
    assert_eq!(FRAME.with(|f| f.time.get()), Some(now));
    assert_eq!(snap_to_grid(1.3), 1.5, "on this thread's grid");
    set_frame_time(None);
    set_text_grid(None);
    assert_eq!(snap_to_grid(1.3), 1.3);
}

#[test]
fn a_background_s_window_zooms_in_on_its_middle_and_moves_with_its_lean() {
    use bg_window;
    assert_eq!(bg_window(1.0, 0.5, 1.0, [0.0; 2]), [0.0, 0.25, 1.0, 0.75]);
    assert_eq!(bg_window(1.0, 1.0, 2.0, [0.0; 2]), [0.25, 0.25, 0.75, 0.75]);
    let [u0, _, u1, _] = bg_window(1.0, 1.0, 2.0, [0.1, 0.0]);
    assert!(
        (u0 - 0.2).abs() < 1e-6 && (u1 - 0.7).abs() < 1e-6,
        "{u0} {u1}"
    );
}

#[test]
fn a_background_s_blurred_copy_is_small_and_keeps_its_colours() {
    assert_eq!(blurred_size(1920, 1080), (113, 64));
    assert_eq!(
        blurred_size(10, 4),
        (10, 4),
        "never bigger than the picture"
    );
    let flat = shrink_blur(&[90; 64 * 32 * 2], 64, 32, 2, 16, 8);
    assert!(flat.iter().all(|&v| v == 90));
    let half: Vec<u8> = (0..64 * 32)
        .map(|i| if i % 64 < 32 { 0 } else { 255 })
        .collect();
    let soft = shrink_blur(&half, 64, 32, 1, 16, 8);
    assert!(
        soft[7] > 0 && soft[7] < soft[8] && soft[8] < 255,
        "{:?}",
        &soft[..16]
    );
}

#[test]
fn a_present_mode_the_renderer_lacks_falls_back_like_the_renderer_does() {
    use PresentChoice::*;
    assert_eq!(Mailbox.within(&[Fifo]), Fifo);
    assert_eq!(Immediate.within(&[Fifo]), Fifo);
    assert_eq!(Mailbox.within(&[Fifo, Immediate]), Immediate);
    assert_eq!(Immediate.within(&[Fifo, Mailbox, Immediate]), Immediate);
}

use wgpu::naga;

#[test]
fn accents_tint_the_greys_and_round_trip() {
    let [r, g, b] = tint_grey(0x6f6f86, 0xFF5FA2).unwrap();
    assert!(r > b && b > g, "{r} {g} {b}");
    assert!(((r + g + b) / 3.0 - (0x6f as f32 + 0x17 as f32 / 3.0) / 255.0).abs() < 0.01);
    for hex in [0xffffff, 0x000000, 0x438EAD, 0xFFD34D, 0x2b2433] {
        assert!(tint_grey(hex, 0xFF5FA2).is_none(), "{hex:06x}");
    }
    for (_, hex) in ACCENTS {
        assert_eq!(parse_accent(&accent_name(hex)), Some(hex));
        assert_eq!(rotate_hue(hex, 360.0), hex);
    }
    assert_eq!(parse_accent("#12ab9F"), Some(0x12ab9f));
    assert_eq!(accent_name(0x12ab9f), "#12ab9f");
    assert_eq!(parse_accent("#12ab9"), None);
    assert_eq!(rotate_hue(0xff0000, 120.0), 0x00ff00);
}

#[test]
fn every_binding_the_shape_shader_reads_is_visible_to_the_stage_reading_it() {
    let src = shape_shader(crate::system_font::HEIGHT as u32);
    let module = naga::front::wgsl::parse_str(&src).expect("parses");
    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::default(),
    )
    .validate(&module)
    .expect("valid");
    let mut checked = 0;
    for (i, ep) in module.entry_points.iter().enumerate() {
        let stage = match ep.stage {
            naga::ShaderStage::Vertex => wgpu::ShaderStages::VERTEX,
            naga::ShaderStage::Fragment => wgpu::ShaderStages::FRAGMENT,
            _ => continue,
        };
        let used = info.get_entry_point(i);
        for (h, var) in module.global_variables.iter() {
            let Some(b) = &var.binding else { continue };
            if used[h].is_empty() {
                continue;
            }
            checked += 1;
            assert!(
                shape_binding_stages(b.binding).contains(stage),
                "{} reads binding {}, which its layout hides from it",
                ep.name,
                b.binding
            );
        }
    }
    assert!(checked > 2, "{checked}");
}

#[test]
fn blurring_takes_one_run_of_shapes_a_frame() {
    use Canvas;
    let mut c = Canvas::<()>::default();
    c.clear(854.0);
    let square = |c: &mut Canvas<()>| {
        c.round_rect([0.0, 0.0], [4.0, 4.0], 0.0, [1.0; 4], [1.0; 4], 0.0);
    };
    square(&mut c);
    c.blur_since(0, 0.0);
    assert_eq!(c.blur, None, "no strength, nothing");
    c.blur_since(1, 1.0);
    assert_eq!(
        c.blur,
        Some((1..1, 1.0)),
        "no shapes yet: how far, nothing to draw"
    );
    square(&mut c);
    c.blur_since(0, 0.5);
    assert_eq!(c.blur, Some((0..2, 0.5)));
    square(&mut c);
    c.blur_since(2, 2.0);
    assert_eq!(c.blur, Some((0..3, 1.0)), "strength at most 1");
    c.clear(854.0);
    assert_eq!(c.blur, None, "a new frame starts sharp");
}

#[test]
fn the_blur_s_reads_cover_its_spread_at_any_size() {
    use gauss_steps;
    for (small, div, sigma_px) in [
        ((240, 135), 8.0, 18.0),
        ((60, 34), 8.0, 4.5),
        ((480, 270), 8.0, 64.0),
    ] {
        let [across, up] = gauss_steps(small, div, sigma_px);
        assert_eq!((across[1], up[0]), (0.0, 0.0), "one axis each");
        assert_eq!(across[2], up[2]);
        let sigma_steps = (1.0 / (2.0 * across[2])).sqrt();
        assert!(7.0 / sigma_steps >= 2.0, "{small:?}: {sigma_steps}");
        assert!(across[0] * small.0 as f32 >= 1.0 - 1e-5);
        assert!(up[1] * small.1 as f32 >= 1.0 - 1e-5);
    }
}

#[test]
fn a_sharp_background_never_reads_its_blurred_copy() {
    // The background covers the screen every frame: reading all four planes unconditionally
    // doubled what it cost a weak GPU. Sharp frames (a song) read only the sharp planes, and
    // fully blurred frames (song select's main look, idle) read only the small blurred planes.
    let module = naga::front::wgsl::parse_str(&bg_shader()).unwrap();
    let find_globals = |names: &[&str]| -> Vec<_> {
        module
            .global_variables
            .iter()
            .filter(|(_, g)| g.name.as_deref().is_some_and(|n| names.contains(&n)))
            .map(|(h, _)| h)
            .collect()
    };
    let sharp = find_globals(&["luma", "chroma"]);
    let blurred = find_globals(&["luma_blur", "chroma_blur"]);
    assert_eq!((sharp.len(), blurred.len()), (2, 2));
    let fs = &module
        .entry_points
        .iter()
        .find(|e| e.name == "fs")
        .unwrap()
        .function;
    let reads_in = |vars: &[_]| -> Vec<usize> {
        fs.expressions
            .iter()
            .filter(|(_, e)| match e {
                naga::Expression::ImageSample { image, .. } => matches!(
                    fs.expressions[*image],
                    naga::Expression::GlobalVariable(g) if vars.contains(&g)
                ),
                _ => false,
            })
            .map(|(h, _)| h.index())
            .collect()
    };
    let sharp_reads = reads_in(&sharp);
    let blur_reads = reads_in(&blurred);
    let evaluated = |reads: &[usize], s: &naga::Statement| match s {
        naga::Statement::Emit(range) => {
            let r = range.index_range();
            reads
                .iter()
                .filter(|&&i| (r.start as usize..r.end as usize).contains(&i))
                .count()
        }
        _ => 0,
    };
    let shallow = |reads: &[usize], stmts: &[naga::Statement]| -> usize {
        stmts.iter().map(|s| evaluated(reads, s)).sum()
    };
    assert_eq!(shallow(&sharp_reads, &fs.body), 0);
    assert_eq!(shallow(&blur_reads, &fs.body), 0);
    let (accept, reject) = fs
        .body
        .iter()
        .find_map(|s| match s {
            naga::Statement::If { accept, reject, .. } => Some((accept, reject)),
            _ => None,
        })
        .expect("top-level blur check");
    assert_eq!(shallow(&blur_reads, accept), 2);
    assert_eq!(shallow(&sharp_reads, accept), 0);
    assert_eq!(shallow(&sharp_reads, reject), 2);
    assert_eq!(shallow(&blur_reads, reject), 0);
    let inner_accept = reject
        .iter()
        .find_map(|s| match s {
            naga::Statement::If { accept, .. } => Some(accept),
            _ => None,
        })
        .expect("inner partial-blur check");
    assert_eq!(shallow(&blur_reads, inner_accept), 2);
    assert_eq!(shallow(&sharp_reads, inner_accept), 0);
}

#[test]
fn shaders_compile() {
    let shapes = shape_shader(crate::system_font::HEIGHT as u32);
    let background = bg_shader();
    for (name, src) in [
        ("shapes", shapes.as_str()),
        ("background", background.as_str()),
        ("disc", DISC_SHADER),
        ("upscale", UPSCALE_SHADER),
        ("blur", BLUR_SHADER),
    ] {
        let module = naga::front::wgsl::parse_str(src)
            .unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(src)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::default(),
        )
        .validate(&module)
        .unwrap_or_else(|e| panic!("{name}: {e:?}"));
    }
}

#[cfg(test)]
mod picture_texture_tests {
    use super::*;

    #[test]
    fn the_picture_textures_start_a_fraction_of_their_full_size() {
        let bytes = |w: u32, h: u32| 4 * w as u64 * h as u64;
        let start = bytes(MEDIA_SIDE, MEDIA_START_HEIGHT) + bytes(CARD_SIDE[0], CARD_START_HEIGHT);
        let full = bytes(MEDIA_SIDE, MEDIA_SIDE) + bytes(CARD_SIDE[0], CARD_SIDE[1]);
        assert!(start * 5 < full, "{start} of {full} bytes up front");
    }

    #[test]
    fn the_textures_heights_stay_powers_of_two() {
        assert!(MEDIA_START_HEIGHT.is_power_of_two() && CARD_START_HEIGHT.is_power_of_two());
        for row in 0..MEDIA_SIDE / PICTURE_CELL {
            assert!(grown_media_height(MEDIA_START_HEIGHT, row).is_power_of_two());
        }
        for row in 0..CARD_SIDE[1] / CARD_CELL[1] {
            assert!(grown_card_height(CARD_START_HEIGHT, row).is_power_of_two());
        }
    }

    #[test]
    fn every_media_slot_fits_once_the_texture_has_grown_to_it() {
        let per = MEDIA_SIDE / PICTURE_CELL;
        let mut height = MEDIA_START_HEIGHT;
        for slot in 0..PICTURE_SLOTS {
            let row = (slot + 1) / per;
            let grown = grown_media_height(height, row);
            assert!(grown >= height && grown <= MEDIA_SIDE);
            assert!(grown >= (row + 1) * PICTURE_CELL, "slot {slot}");
            height = grown;
        }
        assert_eq!(grown_media_height(height, 1), height, "never shrinks");
    }

    #[test]
    fn every_card_slot_fits_once_the_texture_has_grown_to_it() {
        let per = CARD_SIDE[0] / CARD_CELL[0];
        let mut height = CARD_START_HEIGHT;
        for slot in 0..CARD_SLOTS {
            let row = slot / per;
            let grown = grown_card_height(height, row);
            assert!(grown >= height && grown <= CARD_SIDE[1]);
            assert!(grown >= (row + 1) * CARD_CELL[1], "slot {slot}");
            height = grown;
        }
        assert_eq!(height, CARD_SIDE[1]);
    }

    #[test]
    fn the_shader_reads_the_textures_own_size_and_skips_what_has_not_grown_yet() {
        let src = shape_shader(crate::system_font::HEIGHT as u32);
        assert!(src.contains("textureDimensions(cards)"));
        assert!(src.contains("textureDimensions(avatars)"));
        assert!(!src.contains("f32(MEDIA_SIDE)") && !src.contains("f32(4096)"));
    }
}

#[cfg(test)]
mod quad_pad_tests {
    use super::*;

    fn sd_round_box(p: [f32; 2], b: [f32; 2], r: f32) -> f32 {
        let q = [p[0].abs() - b[0] + r, p[1].abs() - b[1] + r];
        let outside = (q[0].max(0.0).powi(2) + q[1].max(0.0).powi(2)).sqrt();
        outside + q[0].max(q[1]).min(0.0) - r
    }

    #[test]
    fn a_quads_margin_adds_a_glows_width_to_the_edge_margin() {
        let ppu = 2.25;
        assert_eq!(quad_pad_px([8.0, 1.0, 0.0, 0.0], ppu), QUAD_EDGE_PAD);
        assert_eq!(
            quad_pad_px([0.0, 0.0, 0.0, GLYPH_BASE + 4.0], ppu),
            QUAD_EDGE_PAD
        );
        assert_eq!(quad_pad_px([0.0, 0.0, 0.0, 12.0], ppu), QUAD_EDGE_PAD);
        assert_eq!(
            quad_pad_px([8.0, 0.0, 4.0, 0.0], ppu),
            QUAD_EDGE_PAD + 4.0 * ppu
        );
        assert_eq!(
            quad_pad_px([0.0, 0.0, 0.0, -0.0 - 1.0], ppu),
            QUAD_PICTURE_PAD
        );
        assert_eq!(
            quad_pad_px([0.0, 0.0, 0.0, -PICTURE_BASE - 3.0], ppu),
            QUAD_PICTURE_PAD
        );
        assert_eq!(
            quad_pad_px([0.0, 0.0, 0.0, -CARD_BASE - 3.0], ppu),
            QUAD_PICTURE_PAD
        );
    }

    #[test]
    fn the_shader_pads_its_quads_by_the_same_rule() {
        let src = shape_shader(crate::system_font::HEIGHT as u32);
        assert!(
            src.contains(&format!(
                "select({QUAD_PICTURE_PAD:?}, {QUAD_EDGE_PAD:?}, inst.params.w >= -0.5)"
            )),
            "vertex shader and `quad_pad_px` must agree"
        );
        assert!(!src.contains("QUAD_"));
    }

    #[test]
    fn a_plain_shapes_quad_reaches_past_everything_it_draws() {
        let ppu = 1.5;
        for half in [[1.0, 1.0], [2.0, 30.0], [48.0, 48.0], [300.0, 4.0]] {
            for radius in [0.0, 1.0, 7.0, 48.0] {
                let params = [radius, 0.0, 0.0, 0.0];
                let pad = quad_pad_px(params, ppu);
                let r = radius.min(half[0]).min(half[1]) * ppu;
                let b = [half[0] * ppu, half[1] * ppu];
                let (ex, ey) = (b[0] + pad, b[1] + pad);
                for k in 0..=40 {
                    let t = k as f32 / 40.0;
                    for p in [
                        [ex, (2.0 * t - 1.0) * ey],
                        [(2.0 * t - 1.0) * ex, ey],
                        [-ex, (2.0 * t - 1.0) * ey],
                        [(2.0 * t - 1.0) * ex, -ey],
                    ] {
                        let coverage = (0.5 - sd_round_box(p, b, r)).clamp(0.0, 1.0);
                        assert!(coverage < 1e-4, "{half:?} r {radius} at {p:?}: {coverage}");
                    }
                }
            }
        }
    }

    #[test]
    fn only_a_plain_shape_rounded_all_the_way_is_a_circle() {
        assert!(is_circle([46.0, 46.0], [46.0, 4.6, 0.0, 0.0]));
        assert!(is_circle([48.0, 48.0], [60.0, 0.0, 0.0, 0.0]));
        assert!(is_circle([33.0, 33.0], [33.0, 0.0, 5.0, 0.0]));
        assert!(!is_circle([46.0, 30.0], [46.0, 0.0, 0.0, 0.0]), "a pill");
        assert!(
            !is_circle([46.0, 46.0], [8.0, 0.0, 0.0, 0.0]),
            "a rounded square"
        );
        assert!(
            !is_circle([46.0, 46.0], [46.0, 0.0, 0.0, 12.0]),
            "a skin image"
        );
        assert!(
            !is_circle([4.0, 4.0], [4.0, 0.0, 0.0, GLYPH_BASE + 2.0]),
            "a character"
        );
        assert!(
            !is_circle([40.0, 40.0], [40.0, 0.0, 0.0, -PICTURE_BASE - 1.0]),
            "a picture"
        );
    }

    fn octagon(reach_px: f32) -> [[f32; 2]; 8] {
        std::array::from_fn(|k| {
            let a = (k as f32 + 0.5) * std::f32::consts::FRAC_PI_4;
            [
                a.cos() * reach_px * OCTAGON_REACH,
                a.sin() * reach_px * OCTAGON_REACH,
            ]
        })
    }

    #[test]
    fn a_circles_octagon_holds_everything_the_circle_draws() {
        let ppu = 2.25;
        for radius in [1.0, 3.0, 20.0, 46.0, 48.0] {
            for glow in [0.0, 6.0, 14.2] {
                let params = [radius, 0.0, glow, 0.0];
                let half = [radius, radius];
                assert!(is_circle(half, params));
                let r = radius * ppu;
                let reach = r + quad_pad_px(params, ppu);
                let corners = octagon(reach);
                for step in 0..720 {
                    let a = step as f32 * std::f32::consts::PI / 360.0;
                    let at_edge = [reach * a.cos(), reach * a.sin()];
                    for k in 0..8 {
                        let (p, q) = (corners[k], corners[(k + 1) % 8]);
                        let cross = (q[0] - p[0]) * (at_edge[1] - p[1])
                            - (q[1] - p[1]) * (at_edge[0] - p[0]);
                        assert!(
                            cross >= 0.0,
                            "r {radius} glow {glow}: {at_edge:?} past side {k}"
                        );
                    }
                    let d = reach - r;
                    let drawn = if glow > 0.0 {
                        (1.0 - d / (glow * ppu)).clamp(0.0, 1.0)
                    } else {
                        (0.5 - d).clamp(0.0, 1.0)
                    };
                    assert!(
                        drawn < 1e-4,
                        "r {radius} glow {glow}: {drawn} on the disc's rim"
                    );
                }
            }
        }
    }

    #[test]
    fn a_circles_octagon_costs_a_sixth_less_than_its_square() {
        let circle = Shape {
            center: [0.0; 2],
            half: [48.0, 48.0],
            fill: [0.0, 0.0, 0.0, 0.35],
            border: [0.0; 4],
            params: [48.0, 0.0, 0.0, 0.0],
            angle: 0.0,
        };
        let square = Shape {
            params: [8.0, 0.0, 0.0, 0.0],
            ..circle
        };
        let (a, b) = (shape_pixels(&circle, 1080), shape_pixels(&square, 1080));
        assert!(a < b * 0.85 && a > b * 0.78, "{a} against {b}");
    }

    #[test]
    fn the_octagon_strip_triangles_tile_the_octagon() {
        let corners = octagon(10.0);
        let at = |vi: u32| {
            let k = if vi & 1 == 0 { vi / 2 } else { 7 - vi / 2 };
            corners[k as usize]
        };
        let area: f32 = (0..6)
            .map(|t| {
                let (a, b, c) = (at(t), at(t + 1), at(t + 2));
                ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs() / 2.0
            })
            .sum();
        let circumradius = 10.0 * OCTAGON_REACH;
        let octagon_area = 2.0 * std::f32::consts::SQRT_2 * circumradius * circumradius;
        assert!(
            (area - octagon_area).abs() < 1e-2,
            "{area} against {octagon_area}"
        );
        assert_eq!(
            (0..8u32).map(|vi| vi.min(3)).collect::<Vec<_>>(),
            [0, 1, 2, 3, 3, 3, 3, 3]
        );
    }

    #[test]
    fn the_shader_draws_a_circle_as_an_octagon_strip() {
        let src = shape_shader(crate::system_font::HEIGHT as u32);
        assert!(src.contains("select(7u - vi / 2u, vi / 2u, (vi & 1u) == 0u)"));
        assert!(src.contains("let quad_vi = min(vi, 3u);"));
        assert!(src.contains(&format!("* {OCTAGON_REACH:?})")));
        assert_eq!(SHAPE_VERTICES, 8);
    }

    #[test]
    fn a_glow_fades_to_nothing_by_the_edge_of_its_quad() {
        let ppu = 1.5;
        let (half, glow) = ([20.0, 20.0], 6.0);
        let params = [20.0, 0.0, glow, 0.0];
        let pad = quad_pad_px(params, ppu);
        let b = [half[0] * ppu, half[1] * ppu];
        for k in 0..=40 {
            let t = (2.0 * k as f32 / 40.0 - 1.0) * (b[0] + pad);
            for p in [[b[0] + pad, t], [t, b[1] + pad]] {
                let d = sd_round_box(p, b, b[0]);
                assert!((1.0 - d / (glow * ppu)).clamp(0.0, 1.0) < 1e-4, "{p:?}");
            }
        }
    }
}

#[cfg(test)]
mod shape_limit_tests {
    use super::*;

    fn sampled(sh: &Shape, part: [f32; 4], p: [f32; 2]) -> Option<[f32; 2]> {
        let (sin, cos) = sh.angle.sin_cos();
        let (dx, dy) = (p[0] - sh.center[0], p[1] - sh.center[1]);
        let local = [dx * cos + dy * sin, -dx * sin + dy * cos];
        let uv = [
            local[0] / (2.0 * sh.half[0]) + 0.5,
            local[1] / (2.0 * sh.half[1]) + 0.5,
        ];
        uv.iter()
            .all(|u| (0.0..=1.0).contains(u))
            .then(|| [part[0] + uv[0] * part[2], part[1] + uv[1] * part[3]])
    }

    #[test]
    fn the_background_draws_the_ground_only_where_it_looks_the_same() {
        let mut c = Canvas::<()>::default();
        c.rect(0.0, 0.0, 10.0, 10.0, [1.0, 1.0, 1.0, 0.0]);
        c.ground_shade([0.0, 0.0], [854.0, 480.0], [0.04, 0.05, 0.08, 0.72], 0.6);
        c.rect(10.0, 10.0, 100.0, 100.0, [0.1, 0.1, 0.1, 0.94]);
        let s = &c.shapes;
        assert_eq!(foldable_ground(s, Some(1.0), &[], None, false), Some(1));
        assert_eq!(foldable_ground(s, Some(0.6), &[], None, false), None);
        assert_eq!(foldable_ground(s, None, &[], None, false), None);
        let cut = |r: std::ops::Range<usize>| [r];
        assert_eq!(foldable_ground(s, Some(1.0), &cut(1..3), None, false), None);
        assert_eq!(
            foldable_ground(s, Some(1.0), &cut(2..3), None, false),
            Some(1)
        );
        assert_eq!(foldable_ground(s, Some(1.0), &[], Some(1), false), None);
        assert_eq!(foldable_ground(s, Some(1.0), &[], None, true), None);
        let mut under = Canvas::<()>::default();
        under.rect(0.0, 0.0, 10.0, 10.0, [1.0, 1.0, 1.0, 0.5]);
        under.ground_shade([0.0, 0.0], [854.0, 480.0], [0.04, 0.05, 0.08, 0.72], 0.6);
        assert_eq!(
            foldable_ground(&under.shapes, Some(1.0), &[], None, false),
            None
        );
        let mut out = Vec::new();
        assert!(drawn_shapes(s, &PerSprite::default(), Some(1), &mut out));
        assert!(out[1].fill[3] == 0.0 && out[1].border[3] == 0.0);
        let bytes = bytemuck::bytes_of::<Shape>;
        assert!(bytes(&out[0]) == bytes(&s[0]) && bytes(&out[2]) == bytes(&s[2]));
        assert!(!drawn_shapes(s, &PerSprite::default(), None, &mut out));
    }

    #[test]
    fn a_trimmed_sprite_samples_its_image_where_the_whole_one_did() {
        let (iw, ih) = (100.0, 50.0);
        let kept = [10.0, 5.0, 60.0, 30.0];
        let mut trims = PerSprite::<[f32; 4]>::default();
        trims[Sprite::HealthBg as usize] = [
            kept[0] / iw,
            kept[1] / ih,
            (iw - kept[0] - kept[2]) / iw,
            (ih - kept[1] - kept[3]) / ih,
        ];
        let sprite = |half: [f32; 2], angle: f32| Shape {
            center: [300.0, 200.0],
            half,
            fill: [1.0; 4],
            border: [1.0; 4],
            params: [
                0.0,
                0.0,
                0.0,
                SPRITE_BASE + Sprite::HealthBg as usize as f32,
            ],
            angle,
        };
        let plain = Shape {
            params: [0.0, 0.0, 0.0, 0.0],
            ..sprite([50.0, 25.0], 0.0)
        };
        let other = Shape {
            params: [
                0.0,
                0.0,
                0.0,
                SPRITE_BASE + Sprite::HitCircle as usize as f32,
            ],
            ..sprite([50.0, 25.0], 0.0)
        };
        for whole in [
            sprite([100.0, 40.0], 0.0),
            sprite([100.0, 40.0], 0.7),
            sprite([-100.0, 40.0], -2.1),
        ] {
            let mut out = Vec::new();
            assert!(trim_sprites(&[plain, whole, other], &trims, &mut out));
            let bytes = bytemuck::bytes_of::<Shape>;
            assert!(bytes(&out[0]) == bytes(&plain) && bytes(&out[2]) == bytes(&other));
            let cut = out[1];
            assert!(
                (cut.half[0] * cut.half[1]).abs() < 0.4 * (whole.half[0] * whole.half[1]).abs()
            );
            for i in 0..=200 {
                for j in 0..=200 {
                    let p = [180.0 + i as f32 * 1.2, 80.0 + j as f32 * 1.2];
                    let a = sampled(&whole, [0.0, 0.0, iw, ih], p);
                    let b = sampled(&cut, kept, p);
                    match (a, b) {
                        (Some(a), Some(b)) => assert!(
                            (a[0] - b[0]).abs() < 1e-2 && (a[1] - b[1]).abs() < 1e-2,
                            "{p:?}: {a:?} vs {b:?}"
                        ),
                        (Some(a), None) => assert!(
                            a[0] <= kept[0] + 1e-2
                                || a[1] <= kept[1] + 1e-2
                                || a[0] >= kept[0] + kept[2] - 1e-2
                                || a[1] >= kept[1] + kept[3] - 1e-2,
                            "{p:?}: {a:?}"
                        ),
                        (None, Some(b)) => panic!("{p:?}: {b:?} drawn outside the image"),
                        (None, None) => {}
                    }
                }
            }
        }
        let mut out = Vec::new();
        assert!(!trim_sprites(&[plain], &PerSprite::default(), &mut out));
        assert!(out.is_empty());
    }

    #[test]
    fn a_background_comes_with_its_blurred_copies_made_where_it_was_read() {
        let (w, h) = (37, 21);
        let rgba: Vec<u8> = (0..w * h * 4).map(|i| (i * 7 % 251) as u8).collect();
        let img = BgImage::from_rgba(w, h, &rgba);
        assert!(img.is_valid());
        let (sw, sh) = blurred_size(w, h);
        let (cw, ch) = BgImage::chroma_size(w, h);
        assert_eq!(img.luma_blur, shrink_blur(&img.luma, w, h, 1, sw, sh));
        assert_eq!(img.chroma_blur, shrink_blur(&img.chroma, cw, ch, 2, sw, sh));
        assert_eq!(
            img.bytes(),
            img.luma.len() + img.chroma.len() + (sw * sh * 3) as usize
        );
    }

    #[test]
    fn a_card_picture_asked_for_twice_in_a_frame_is_one_and_drawn_if_either_draws_it() {
        let mut c = Canvas::<()>::default();
        c.clear(800.0);
        let (a, b) = (
            std::path::Path::new("/s/a/bg.jpg"),
            std::path::Path::new("/s/b/bg.jpg"),
        );
        c.want_card(a);
        c.want_card_keyed(&path_picture_key(b), b);
        c.card_picture(a, [0.0, 0.0, 10.0, 10.0], [1.0; 4], 0.0, [0.0; 2], None);
        c.want_card(b);
        let wanted: Vec<_> = c.cards_wanted.iter().map(|w| (w.0.clone(), w.2)).collect();
        assert_eq!(
            wanted,
            [(path_picture_key(a), true), (path_picture_key(b), false)]
        );
        c.clear(800.0);
        assert!(c.cards_wanted.is_empty());
        c.want_card(b);
        assert_eq!(c.cards_wanted.len(), 1, "a new frame asks afresh");
        assert_eq!(c.card_colour(a), c.card_colour_keyed(&path_picture_key(a)));
    }

    #[test]
    fn a_frame_never_asks_for_a_bigger_buffer_than_the_card_has() {
        let max = 268_435_456;
        let limit = limit_of(max);
        assert!((limit * std::mem::size_of::<Shape>()) as u64 <= max);
        let capacity = (limit + 1000).next_power_of_two().min(limit);
        assert!((capacity * std::mem::size_of::<Shape>()) as u64 <= max);
    }

    #[test]
    fn frame_shapes_are_clamped_to_buffer_limit_before_upload() {
        let shape = Shape {
            center: [0.0; 2],
            half: [1.0; 2],
            fill: [1.0; 4],
            border: [0.0; 4],
            params: [0.0; 4],
            angle: 0.0,
        };
        let shapes = vec![shape; 10];
        let (clamped, cap) = clamp_shapes_and_capacity(&shapes, 6, 4);
        assert_eq!(clamped.len(), 6);
        assert_eq!(cap, 6);
        assert!(clamped.len() <= cap);
        let (within, same_cap) = clamp_shapes_and_capacity(&shapes[..3], 6, 4);
        assert_eq!(within.len(), 3);
        assert_eq!(same_cap, 4);
    }

    #[test]
    fn font_texture_height_fits_within_gpu_texture_limit() {
        let (_, base_h, _) = crate::font::atlas();
        assert!(base_h > 0 && base_h < 2048);
        for max_dim in [2048u32, 4096, 8192, 16384] {
            let custom_h = custom_font_height(base_h, max_dim);
            assert!(
                base_h + custom_h <= max_dim,
                "font atlas {} + {custom_h} exceeds GPU limit {max_dim}",
                base_h
            );
            assert!(custom_h <= crate::system_font::HEIGHT as u32);
            let src = super::shape_shader(custom_h);
            let module = wgpu::naga::front::wgsl::parse_str(&src).expect("parses");
            wgpu::naga::valid::Validator::new(
                wgpu::naga::valid::ValidationFlags::all(),
                wgpu::naga::valid::Capabilities::default(),
            )
            .validate(&module)
            .expect("valid");
        }
        assert_eq!(custom_font_height(base_h, base_h), 0);
        assert_eq!(
            custom_font_height(base_h, 8192),
            crate::system_font::HEIGHT as u32
        );
    }

    #[test]
    fn oversized_skin_atlas_is_scaled_within_gpu_texture_limit() {
        let rgba = vec![128u8; 64 * 120 * 4];
        let (w, h, data) = fit_atlas_rgba(64, 120, &rgba, 256);
        assert_eq!((w, h), (64, 120));
        assert!(matches!(data, std::borrow::Cow::Borrowed(_)));
        let (w, h, data) = fit_atlas_rgba(64, 120, &rgba, 60);
        assert!(w <= 60 && h <= 60 && w > 0 && h > 0);
        assert_eq!((w, h), (32, 60));
        assert_eq!(data.len(), (w * h * 4) as usize);
        let (w, h, data) = fit_atlas_rgba(0, 0, &[], 2048);
        assert_eq!((w, h), (1, 1));
        assert_eq!(data.as_ref(), &[0u8; 4]);
    }

    #[test]
    fn swapchain_frame_latency_uses_queue_for_fifo_and_fast_frames() {
        assert_eq!(swapchain_frame_latency(PresentChoice::Fifo, false), 2);
        assert_eq!(swapchain_frame_latency(PresentChoice::Fifo, true), 2);
        assert_eq!(swapchain_frame_latency(PresentChoice::Immediate, false), 1);
        assert_eq!(swapchain_frame_latency(PresentChoice::Immediate, true), 4);
        assert_eq!(swapchain_frame_latency(PresentChoice::Mailbox, false), 1);
        assert_eq!(swapchain_frame_latency(PresentChoice::Mailbox, true), 4);
    }

    #[test]
    fn dx12_recreates_surface_only_when_frame_latency_decreases() {
        assert!(!dx12_needs_surface_recreate(wgpu::Backend::Dx12, None, 1));
        assert!(!dx12_needs_surface_recreate(wgpu::Backend::Dx12, None, 2));
        assert!(dx12_needs_surface_recreate(wgpu::Backend::Dx12, Some(2), 1));
        assert!(dx12_needs_surface_recreate(wgpu::Backend::Dx12, Some(4), 1));
        assert!(dx12_needs_surface_recreate(wgpu::Backend::Dx12, Some(4), 2));
        assert!(!dx12_needs_surface_recreate(
            wgpu::Backend::Dx12,
            Some(1),
            1
        ));
        assert!(!dx12_needs_surface_recreate(
            wgpu::Backend::Dx12,
            Some(1),
            4
        ));
        assert!(!dx12_needs_surface_recreate(
            wgpu::Backend::Dx12,
            Some(1),
            2
        ));
        for backend in [
            wgpu::Backend::Vulkan,
            wgpu::Backend::Metal,
            wgpu::Backend::Gl,
        ] {
            assert!(!dx12_needs_surface_recreate(backend, Some(4), 1));
            assert!(!dx12_needs_surface_recreate(backend, Some(2), 1));
        }
    }
}
