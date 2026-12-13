use super::gpu::{Renderer, write_counted};
use super::shader::BG_UNIFORM_FLOATS;
use super::shape::VIRTUAL_HEIGHT;

pub(super) fn bg_window(u: f32, v: f32, zoom: f32, pan: [f32; 2]) -> [f32; 4] {
    let (u, v) = (u / zoom.max(1.0), v / zoom.max(1.0));
    let (ox, oy) = (-pan[0] * u, -pan[1] * v);
    [
        0.5 - u / 2.0 + ox,
        0.5 - v / 2.0 + oy,
        0.5 + u / 2.0 + ox,
        0.5 + v / 2.0 + oy,
    ]
}

/// A background image as the GPU keeps it: brightness at full resolution, colour at half (like
/// the JPEG it almost always came from), 1.5 bytes a pixel instead of 4. Drawing it every frame
/// reads the whole image, so this is most of what the background costs.
pub struct BgImage {
    pub width: u32,
    pub height: u32,
    /// Y, one byte a pixel.
    pub luma: Vec<u8>,
    /// Cb, Cr pairs for each 2x2 block (`chroma_size`).
    pub chroma: Vec<u8>,
    pub(super) luma_blur: Vec<u8>,
    pub(super) chroma_blur: Vec<u8>,
}

impl BgImage {
    /// Converts RGBA8 (JPEG's full-range BT.601, so a JPEG's colours come back as they were).
    pub fn from_rgba(width: u32, height: u32, rgba: &[u8]) -> BgImage {
        let (w, h) = (width as usize, height as usize);
        let mut luma = Vec::with_capacity(w * h);
        for px in rgba.as_chunks::<4>().0 {
            let (r, g, b) = (px[0] as f32, px[1] as f32, px[2] as f32);
            luma.push((0.299 * r + 0.587 * g + 0.114 * b + 0.5) as u8);
        }
        let (cw, ch) = Self::chroma_size(width, height);
        let (cw, ch) = (cw as usize, ch as usize);
        let mut chroma = Vec::with_capacity(cw * ch * 2);
        for cy in 0..ch {
            for cx in 0..cw {
                let (mut r, mut g, mut b, mut n) = (0.0, 0.0, 0.0, 0.0);
                for y in (cy * 2)..(cy * 2 + 2).min(h) {
                    for x in (cx * 2)..(cx * 2 + 2).min(w) {
                        let px = &rgba[(y * w + x) * 4..];
                        (r, g, b, n) = (
                            r + px[0] as f32,
                            g + px[1] as f32,
                            b + px[2] as f32,
                            n + 1.0,
                        );
                    }
                }
                let (r, g, b) = (r / n, g / n, b / n);
                chroma.push(
                    (128.0 - 0.168736 * r - 0.331264 * g + 0.5 * b + 0.5).clamp(0.0, 255.0) as u8,
                );
                chroma.push(
                    (128.0 + 0.5 * r - 0.418688 * g - 0.081312 * b + 0.5).clamp(0.0, 255.0) as u8,
                );
            }
        }
        let (sw, sh) = blurred_size(width, height);
        let (cw, ch) = (cw as u32, ch as u32);
        let luma_blur = shrink_blur(&luma, width, height, 1, sw, sh);
        let chroma_blur = shrink_blur(&chroma, cw, ch, 2, sw, sh);
        BgImage {
            width,
            height,
            luma,
            chroma,
            luma_blur,
            chroma_blur,
        }
    }

    pub fn bytes(&self) -> usize {
        self.luma.len() + self.chroma.len() + self.luma_blur.len() + self.chroma_blur.len()
    }

    pub fn chroma_size(width: u32, height: u32) -> (u32, u32) {
        (width.div_ceil(2), height.div_ceil(2))
    }

    pub(super) fn is_valid(&self) -> bool {
        let (cw, ch) = Self::chroma_size(self.width, self.height);
        let (sw, sh) = blurred_size(self.width, self.height);
        self.width > 0
            && self.height > 0
            && self.luma.len() == (self.width * self.height) as usize
            && self.chroma.len() == (cw * ch * 2) as usize
            && self.luma_blur.len() == (sw * sh) as usize
            && self.chroma_blur.len() == (sw * sh * 2) as usize
    }
}

pub(super) struct BgLayer {
    pub(super) bind_group: wgpu::BindGroup,
    pub(super) aspect: f32,
    pub(super) uniform: wgpu::Buffer,
    pub(super) alpha: f32,
    pub(super) disc_bind_group: wgpu::BindGroup,
    pub(super) disc_uniform: wgpu::Buffer,
}

const BLUR_ROWS: u32 = 64;

pub(super) fn blurred_size(w: u32, h: u32) -> (u32, u32) {
    let sh = BLUR_ROWS.min(h).max(1);
    ((w as u64 * sh as u64 / h.max(1) as u64).max(1) as u32, sh)
}

pub(super) fn shrink_blur(src: &[u8], w: u32, h: u32, comps: usize, sw: u32, sh: u32) -> Vec<u8> {
    let (w, h, sw, sh) = (w as usize, h as usize, sw as usize, sh as usize);
    let mut out = vec![0f32; sw * sh * comps];
    for sy in 0..sh {
        let (y0, y1) = (sy * h / sh, ((sy + 1) * h / sh).max(sy * h / sh + 1).min(h));
        for sx in 0..sw {
            let (x0, x1) = (sx * w / sw, ((sx + 1) * w / sw).max(sx * w / sw + 1).min(w));
            let n = ((y1 - y0) * (x1 - x0)).max(1) as f32;
            for c in 0..comps {
                let mut sum = 0u32;
                for y in y0..y1 {
                    for x in x0..x1 {
                        sum += src.get((y * w + x) * comps + c).copied().unwrap_or(0) as u32;
                    }
                }
                out[(sy * sw + sx) * comps + c] = sum as f32 / n;
            }
        }
    }
    for _ in 0..3 {
        for (dx, dy) in [(1isize, 0isize), (0, 1)] {
            let prev = out.clone();
            for y in 0..sh as isize {
                for x in 0..sw as isize {
                    for c in 0..comps {
                        let at = |x: isize, y: isize| {
                            let (x, y) = (
                                x.clamp(0, sw as isize - 1) as usize,
                                y.clamp(0, sh as isize - 1) as usize,
                            );
                            prev[(y * sw + x) * comps + c]
                        };
                        out[(y as usize * sw + x as usize) * comps + c] =
                            (at(x - dx, y - dy) + at(x, y) + at(x + dx, y + dy)) / 3.0;
                    }
                }
            }
        }
    }
    out.into_iter()
        .map(|v| v.round().clamp(0.0, 255.0) as u8)
        .collect()
}

impl Renderer {
    pub(super) fn write_disc(&self) {
        let (Some(([x, y, r, angle], width)), Some(l)) = (self.disc, &self.bg) else {
            return;
        };
        let (sin, cos) = angle.sin_cos();
        let (u, v) = if l.aspect > 1.0 {
            (1.0 / l.aspect, 1.0)
        } else {
            (1.0, l.aspect)
        };
        let (sw, sh) = self.size();
        let [ax, ay, aw, ah] = self.safe_rect().map(|v| v as f32);
        let (px, py) = (ax + x / width * aw, ay + y / VIRTUAL_HEIGHT * ah);
        let (sw, sh) = (sw.max(1) as f32, sh.max(1) as f32);
        let uniform = [
            px / sw * 2.0 - 1.0,
            1.0 - py / sh * 2.0,
            r / width * aw / sw * 2.0,
            r / VIRTUAL_HEIGHT * ah / sh * 2.0,
            cos,
            sin,
            u,
            v,
        ];
        write_counted(&self.queue, &l.disc_uniform, bytemuck::cast_slice(&uniform));
    }

    /// Replaces the background image, or removes it with `None`. The old one stays drawn
    /// underneath while the new one fades in over it (`bg_mix`).
    pub fn set_background(&mut self, image: Option<BgImage>) {
        if let Some(old) = self.bg.take() {
            self.bg_prev = Some(old);
        }
        let Some(img) = image.filter(BgImage::is_valid) else {
            return;
        };
        let (w, h) = (img.width, img.height);
        let plane = |label, w: u32, h: u32, format, bytes: u32, data: &[u8]| {
            let size = wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            };
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            self.queue.write_texture(
                texture.as_image_copy(),
                data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes * w),
                    rows_per_image: Some(h),
                },
                size,
            );
            texture.create_view(&wgpu::TextureViewDescriptor::default())
        };
        let (cw, ch) = BgImage::chroma_size(w, h);
        let luma = plane(
            "background luma",
            w,
            h,
            wgpu::TextureFormat::R8Unorm,
            1,
            &img.luma,
        );
        let chroma = plane(
            "background chroma",
            cw,
            ch,
            wgpu::TextureFormat::Rg8Unorm,
            2,
            &img.chroma,
        );
        let (sw, sh) = blurred_size(w, h);
        let luma_blur = plane(
            "background luma blurred",
            sw,
            sh,
            wgpu::TextureFormat::R8Unorm,
            1,
            &img.luma_blur,
        );
        let chroma_blur = plane(
            "background chroma blurred",
            sw,
            sh,
            wgpu::TextureFormat::Rg8Unorm,
            2,
            &img.chroma_blur,
        );
        let uniform = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("background"),
            size: (BG_UNIFORM_FLOATS * 4) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("background"),
            layout: &self.bg_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&luma),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.bg_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&chroma),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&luma_blur),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(&chroma_blur),
                },
            ],
        });
        let disc_uniform = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("disc"),
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let disc_bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("disc"),
            layout: &self.bg_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: disc_uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&luma),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.bg_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&chroma),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&luma_blur),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(&chroma_blur),
                },
            ],
        });
        self.bg = Some(BgLayer {
            bind_group,
            aspect: w as f32 / h as f32,
            uniform,
            alpha: 1.0,
            disc_bind_group,
            disc_uniform,
        });
    }
}
