use super::gpu::Renderer;
use super::shape::SPRITES;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SkinLayout {
    /// How far (SD px) each digit of the score and combo fonts overlaps the one before.
    pub score_overlap: f32,
    pub combo_overlap: f32,
    pub legacy_drum: bool,
    /// Overtime's own scare: how many frames it has (0: none, the built-in bear) and how long
    /// each shows (ms).
    pub overtime_frames: usize,
    pub overtime_frame_ms: f32,
}

use super::shape::Sprite;

pub(super) type Glyph = (Sprite, [f32; 2]);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Font {
    Score,
    Combo,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PerSprite<T>(pub [T; SPRITES]);

impl<T: Default + Copy> Default for PerSprite<T> {
    fn default() -> Self {
        PerSprite([T::default(); SPRITES])
    }
}

impl<T> std::ops::Deref for PerSprite<T> {
    type Target = [T; SPRITES];
    fn deref(&self) -> &[T; SPRITES] {
        &self.0
    }
}

impl<T> std::ops::DerefMut for PerSprite<T> {
    fn deref_mut(&mut self) -> &mut [T; SPRITES] {
        &mut self.0
    }
}

#[derive(Default)]
pub struct Atlas {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub sprites: PerSprite<Option<([f32; 4], [f32; 2])>>,
    /// What each image lost to the clear margins cut off round it ([left, top, right, bottom],
    /// as fractions of its width and height): its UV rect is the part kept, its size still the
    /// whole image's. The renderer cuts its quads down to match (`trim_sprites`).
    pub trims: PerSprite<[f32; 4]>,
    pub layout: SkinLayout,
}

pub const PATH_PICTURE_PREFIX: &str = "@path/";

/// The name a picture read from `path` goes by: the prefix and a hash of the path (the canvas
/// lowercases names, which a path can't take on a case-sensitive disk).
pub fn path_picture_key(path: &std::path::Path) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut h);
    format!("{PATH_PICTURE_PREFIX}{:016x}", h.finish())
}

#[cfg(not(target_os = "android"))]
pub(super) const MEDIA_SIDE: u32 = 4096;
#[cfg(not(target_os = "android"))]
const PICTURE_GRID: u32 = 5;
#[cfg(target_os = "android")]
pub(super) const MEDIA_SIDE: u32 = 2048;
#[cfg(target_os = "android")]
const PICTURE_GRID: u32 = 4;
/// The side of one map picture's square in that texture.
pub const PICTURE_CELL: u32 = MEDIA_SIDE / PICTURE_GRID;
/// How many map pictures fit at once.
pub const PICTURE_SLOTS: u32 = (MEDIA_SIDE / PICTURE_CELL) * (MEDIA_SIDE / PICTURE_CELL) - 1;
const _: () = assert!(crate::avatars::GRID * crate::avatars::CELL <= PICTURE_CELL);
pub(super) const PICTURE_BASE: f32 = 1000.0;

#[cfg(not(target_os = "android"))]
pub const CARD_CELL: [u32; 2] = [1024, 64];
#[cfg(not(target_os = "android"))]
pub(super) const CARD_SIDE: [u32; 2] = [4096, 4096];
#[cfg(target_os = "android")]
pub const CARD_CELL: [u32; 2] = [512, 32];
#[cfg(target_os = "android")]
pub(super) const CARD_SIDE: [u32; 2] = [2048, 1024];
/// How many card pictures fit at once.
pub const CARD_SLOTS: u32 = (CARD_SIDE[0] / CARD_CELL[0]) * (CARD_SIDE[1] / CARD_CELL[1]);
/// A card picture's width over its height.
pub const CARD_ASPECT: f32 = CARD_CELL[0] as f32 / CARD_CELL[1] as f32;
pub(super) const CARD_BASE: f32 = 100_000.0;
const _: () = assert!(CARD_BASE > PICTURE_BASE + PICTURE_SLOTS as f32);

pub(super) fn write_card(queue: &wgpu::Queue, texture: &wgpu::Texture, slot: u32, rgba: &[u8]) {
    let [w, h] = CARD_CELL;
    if slot >= CARD_SLOTS || rgba.len() != (w * h * 4) as usize {
        return;
    }
    let per = CARD_SIDE[0] / w;
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d {
                x: slot % per * w,
                y: slot / per * h,
                z: 0,
            },
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * w),
            rows_per_image: Some(h),
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
}

pub(super) const MEDIA_START_HEIGHT: u32 = PICTURE_CELL.next_power_of_two();
pub(super) const CARD_START_HEIGHT: u32 = CARD_SIDE[1] / 8;

pub(super) fn grown_media_height(current: u32, row: u32) -> u32 {
    ((row + 1) * PICTURE_CELL)
        .next_power_of_two()
        .clamp(current, MEDIA_SIDE)
}

pub(super) fn grown_card_height(current: u32, row: u32) -> u32 {
    ((row + 1) * CARD_CELL[1])
        .next_power_of_two()
        .clamp(current, CARD_SIDE[1])
}

#[cfg(test)]
pub(crate) fn picture_texture_bytes_after(pictures: u32, cards: u32) -> u64 {
    let (mut media, mut strips) = (MEDIA_START_HEIGHT, CARD_START_HEIGHT);
    let per = MEDIA_SIDE / PICTURE_CELL;
    for slot in 0..pictures.min(PICTURE_SLOTS) {
        media = grown_media_height(media, (slot + 1) / per);
    }
    let per = CARD_SIDE[0] / CARD_CELL[0];
    for slot in 0..cards.min(CARD_SLOTS) {
        strips = grown_card_height(strips, slot / per);
    }
    4 * (MEDIA_SIDE as u64 * media as u64 + CARD_SIDE[0] as u64 * strips as u64)
}

fn grown_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    old: &wgpu::Texture,
    height: u32,
    make: fn(&wgpu::Device, u32) -> wgpu::Texture,
) -> wgpu::Texture {
    let (width, texture) = (old.width(), make(device, height));
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_texture(
        old.as_image_copy(),
        texture.as_image_copy(),
        wgpu::Extent3d {
            width,
            height: old.height(),
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    texture
}

pub(super) fn picture_texture(device: &wgpu::Device, height: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("avatars and map pictures"),
        size: wgpu::Extent3d {
            width: MEDIA_SIDE,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

pub(super) fn card_texture(device: &wgpu::Device, height: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("card pictures"),
        size: wgpu::Extent3d {
            width: CARD_SIDE[0],
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

pub(super) fn fit_atlas_rgba<'a>(
    width: u32,
    height: u32,
    rgba: &'a [u8],
    max_dim: u32,
) -> (u32, u32, std::borrow::Cow<'a, [u8]>) {
    const EMPTY: [u8; 4] = [0; 4];
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4));
    if width == 0 || height == 0 || max_dim == 0 || expected != Some(rgba.len()) {
        return (1, 1, std::borrow::Cow::Borrowed(&EMPTY));
    }
    if width <= max_dim && height <= max_dim {
        return (width, height, std::borrow::Cow::Borrowed(rgba));
    }
    let scale = max_dim as f64 / width.max(height) as f64;
    let nw = ((width as f64 * scale).round() as u32).clamp(1, max_dim);
    let nh = ((height as f64 * scale).round() as u32).clamp(1, max_dim);
    if let Some(src) = image::RgbaImage::from_raw(width, height, rgba.to_vec()) {
        let resized = image::imageops::resize(&src, nw, nh, image::imageops::FilterType::Triangle);
        return (nw, nh, std::borrow::Cow::Owned(resized.into_raw()));
    }
    (1, 1, std::borrow::Cow::Borrowed(&EMPTY))
}

pub(super) fn custom_font_height(base_h: u32, max_dim: u32) -> u32 {
    max_dim
        .saturating_sub(base_h)
        .min(crate::system_font::HEIGHT as u32)
}

pub(super) fn make_font_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
) -> (wgpu::TextureView, wgpu::Texture, u32) {
    let (w, base_h, mut px) = crate::font::atlas();
    let custom_h = custom_font_height(base_h, device.limits().max_texture_dimension_2d);
    crate::system_font::set_atlas_height(custom_h as usize);
    let h = base_h + custom_h;
    px.resize(w as usize * h as usize, 0);
    let size = wgpu::Extent3d {
        width: w,
        height: h,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("font"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        texture.as_image_copy(),
        &px,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(w),
            rows_per_image: Some(h),
        },
        size,
    );
    (
        texture.create_view(&wgpu::TextureViewDescriptor::default()),
        texture,
        custom_h,
    )
}

pub(super) fn upload_font_glyphs(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    custom_height: u32,
    last_revision: &mut u64,
) {
    let base_h = texture.height().saturating_sub(custom_height);
    for glyph in crate::system_font::uploads(*last_revision) {
        *last_revision = (*last_revision).max(glyph.revision);
        let m = glyph.metrics;
        let (w, h) = (m.width + 2, m.height + 2);
        let x = (glyph.slot % crate::system_font::WIDTH) as u32;
        let y = base_h + (glyph.slot / crate::system_font::WIDTH) as u32;
        if x + w as u32 > texture.width() || y + h as u32 > texture.height() {
            continue;
        }
        let mut pixels = vec![0; w * h];
        for row in 0..m.height {
            let start = (row + 1) * w + 1;
            pixels[start..start + m.width]
                .copy_from_slice(&glyph.pixels[row * m.width..(row + 1) * m.width]);
        }
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x, y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            &pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w as u32),
                rows_per_image: Some(h as u32),
            },
            wgpu::Extent3d {
                width: w as u32,
                height: h as u32,
                depth_or_array_layers: 1,
            },
        );
    }
}

impl Renderer {
    /// Uploads a skin's images; an empty atlas removes them.
    pub fn set_sprites(&mut self, atlas: &Atlas) {
        self.sprite_trims = atlas.trims;
        self.skin_view = Self::skin_view(&self.device, &self.queue, &self.sprite_rects, atlas);
        self.rebind_shapes();
    }

    fn rebind_shapes(&mut self) {
        self.bind_group = Self::shape_group(
            &self.device,
            &self.shape_layout,
            &self.globals,
            &self.sprite_rects,
            &self.sampler,
            &self.skin_view,
            &self.font_view,
            &self.avatar_view,
            &self.card_view,
        );
    }

    fn grow_media(&mut self, row: u32) {
        let height = grown_media_height(self.avatar_texture.height(), row);
        if height == self.avatar_texture.height() {
            return;
        }
        self.avatar_texture = grown_texture(
            &self.device,
            &self.queue,
            &self.avatar_texture,
            height,
            picture_texture,
        );
        self.avatar_view = self.avatar_texture.create_view(&Default::default());
        self.rebind_shapes();
    }

    fn grow_cards(&mut self, row: u32) {
        let height = grown_card_height(self.card_texture.height(), row);
        if height == self.card_texture.height() {
            return;
        }
        self.card_texture = grown_texture(
            &self.device,
            &self.queue,
            &self.card_texture,
            height,
            card_texture,
        );
        self.card_view = self.card_texture.create_view(&Default::default());
        self.rebind_shapes();
    }

    pub fn picture_texture_bytes(&self) -> u64 {
        let bytes = |t: &wgpu::Texture| 4 * t.width() as u64 * t.height() as u64;
        bytes(&self.avatar_texture) + bytes(&self.card_texture)
    }

    /// Puts a profile picture (`avatars::CELL` square, premultiplied RGBA) in `slot`.
    pub fn set_avatar(&mut self, slot: u32, rgba: &[u8]) {
        let cell = crate::avatars::CELL;
        if slot >= crate::avatars::GRID * crate::avatars::GRID
            || rgba.len() != (cell * cell * 4) as usize
        {
            return;
        }
        let (gx, gy) = (slot % crate::avatars::GRID, slot / crate::avatars::GRID);
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.avatar_texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: gx * cell,
                    y: gy * cell,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * cell),
                rows_per_image: Some(cell),
            },
            wgpu::Extent3d {
                width: cell,
                height: cell,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Puts a card's picture (a `CARD_CELL` strip, premultiplied RGBA) in `slot`.
    pub fn set_card(&mut self, slot: u32, rgba: &[u8]) {
        if slot < CARD_SLOTS {
            self.grow_cards(slot / (CARD_SIDE[0] / CARD_CELL[0]));
        }
        write_card(&self.queue, &self.card_texture, slot, rgba);
    }

    /// Puts a map's picture (`PICTURE_CELL` square, premultiplied RGBA) in `slot`.
    pub fn set_picture(&mut self, slot: u32, rgba: &[u8]) {
        let cell = PICTURE_CELL;
        if slot >= PICTURE_SLOTS || rgba.len() != (cell * cell * 4) as usize {
            return;
        }
        let per = MEDIA_SIDE / cell;
        let (gx, gy) = ((slot + 1) % per, (slot + 1) / per);
        self.grow_media(gy);
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.avatar_texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: gx * cell,
                    y: gy * cell,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * cell),
                rows_per_image: Some(cell),
            },
            wgpu::Extent3d {
                width: cell,
                height: cell,
                depth_or_array_layers: 1,
            },
        );
    }

    pub(super) fn skin_view(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        rects: &wgpu::Buffer,
        atlas: &Atlas,
    ) -> wgpu::TextureView {
        let (w, h, atlas_rgba) = fit_atlas_rgba(
            atlas.width,
            atlas.height,
            atlas.rgba.as_slice(),
            device.limits().max_texture_dimension_2d,
        );
        let size = wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("skin"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            texture.as_image_copy(),
            &atlas_rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * w),
                rows_per_image: Some(h),
            },
            size,
        );
        let uv: [[f32; 4]; SPRITES] = atlas
            .sprites
            .map(|s| s.map(|(uv, _)| uv).unwrap_or_default());
        queue.write_buffer(rects, 0, bytemuck::cast_slice(&uv));
        texture.create_view(&wgpu::TextureViewDescriptor::default())
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn shape_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        globals: &wgpu::Buffer,
        rects: &wgpu::Buffer,
        sampler: &wgpu::Sampler,
        view: &wgpu::TextureView,
        font: &wgpu::TextureView,
        avatars: &wgpu::TextureView,
        cards: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: globals.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: rects.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(font),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(avatars),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(cards),
                },
            ],
        })
    }

    pub(super) fn upload_font(&mut self) {
        upload_font_glyphs(
            &self.queue,
            &self.font_texture,
            self.font_custom_height,
            &mut self.font_revision,
        );
    }
}
