use super::background::{BgLayer, bg_window};
use super::gpu::{Globals, Output, Renderer, write_counted};
use super::shader::BG_UNIFORM_FLOATS;
use super::shape::{SHAPE_VERTICES, Shape, VIRTUAL_HEIGHT, foldable_ground};

pub(super) struct Target<'a> {
    size: (u32, u32),
    clips: &'a [(std::ops::Range<usize>, [u32; 4])],
    hole: Option<[u32; 4]>,
    opaque_shape: Option<u32>,
    blur: Option<std::ops::Range<u32>>,
}

pub(super) fn scissor(area: [f32; 4], r: [f32; 4], [w, h]: [u32; 2]) -> [u32; 4] {
    const EPS: f32 = 1e-3;
    let span = |o: f32, len: f32, from: f32, size: f32, limit: f32| {
        let a = (o + from * len - EPS).ceil().clamp(0.0, limit - 1.0);
        let b = (o + (from + size) * len + EPS)
            .floor()
            .clamp(a + 1.0, limit);
        (a as u32, (b - a) as u32)
    };
    let (x, cw) = span(area[0], area[2], r[0], r[2], w as f32);
    let (y, ch) = span(area[1], area[3], r[1], r[3], h as f32);
    [x, y, cw, ch]
}

pub(super) fn flatten_clips(
    clips: Vec<(std::ops::Range<usize>, [f32; 4])>,
) -> Vec<(std::ops::Range<usize>, [f32; 4])> {
    let clips: Vec<_> = clips.into_iter().filter(|(r, _)| r.start < r.end).collect();
    let mut cuts: Vec<usize> = clips.iter().flat_map(|(r, _)| [r.start, r.end]).collect();
    cuts.sort_unstable();
    cuts.dedup();
    let mut out: Vec<(std::ops::Range<usize>, [f32; 4])> = Vec::new();
    for pair in cuts.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let rect = clips
            .iter()
            .filter(|(r, _)| r.start <= a && r.end >= b)
            .map(|(_, c)| *c)
            .reduce(intersect);
        let Some(rect) = rect else { continue };
        match out.last_mut() {
            Some((r, c)) if r.end == a && *c == rect => r.end = b,
            _ => out.push((a..b, rect)),
        }
    }
    out
}

pub(super) fn intersect(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let (x0, y0) = (a[0].max(b[0]), a[1].max(b[1]));
    let (x1, y1) = (
        (a[0] + a[2]).min(b[0] + b[2]),
        (a[1] + a[3]).min(b[1] + b[3]),
    );
    [x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0)]
}

pub(super) fn limit_of(bytes: u64) -> usize {
    (bytes / std::mem::size_of::<Shape>() as u64) as usize
}

pub(super) fn clamp_shapes_and_capacity(
    shapes: &[Shape],
    limit: usize,
    capacity: usize,
) -> (&[Shape], usize) {
    let shapes = &shapes[..shapes.len().min(limit)];
    let capacity = if shapes.len() > capacity {
        shapes.len().next_power_of_two().min(limit)
    } else {
        capacity
    };
    (shapes, capacity)
}

impl Renderer {
    /// Draws `shapes` into an acquired frame and presents it; with `capture`, also returns the
    /// frame as tightly packed RGB.
    /// `clips`: shape ranges clipped to rects given as fractions of the interface's area
    /// (x, y, w, h), so notes can't spill outside the playfield. `opaque`: a shape that hides the
    /// background under its rect.
    pub fn submit(
        &mut self,
        frame: wgpu::SurfaceTexture,
        shapes: &[Shape],
        clear: [f64; 3],
        capture: bool,
        clips: Vec<(std::ops::Range<usize>, [f32; 4])>,
        opaque: Option<(usize, [f32; 4])>,
    ) -> Option<(u32, u32, Vec<u8>)> {
        self.submit_to(
            Output::Surface(frame),
            shapes,
            clear,
            capture,
            clips,
            opaque,
        )
    }

    pub(super) fn submit_to(
        &mut self,
        frame: Output,
        shapes: &[Shape],
        clear: [f64; 3],
        capture: bool,
        clips: Vec<(std::ops::Range<usize>, [f32; 4])>,
        opaque: Option<(usize, [f32; 4])>,
    ) -> Option<(u32, u32, Vec<u8>)> {
        self.upload_font();
        let (shapes, new_capacity) =
            clamp_shapes_and_capacity(shapes, self.shape_limit(), self.capacity);
        let place = self.placed();
        let scaled = self.pixel_scale > 1 || place.is_some();
        let (gw, gh) = self.size();
        let (w, h) = (
            (gw / self.pixel_scale).max(1),
            (gh / self.pixel_scale).max(1),
        );
        let glitch = self.glitch;
        let through_image = scaled || glitch.is_some();
        if through_image {
            self.ensure_low(w, h);
        } else {
            self.low = None;
        }
        let clips: Vec<(std::ops::Range<usize>, [f32; 4])> = clips
            .into_iter()
            .filter(|(range, _)| range.start < range.end && range.end <= shapes.len())
            .collect();
        let [ax, ay, aw, ah] = self.safe_rect().map(|v| (v / self.pixel_scale) as f32);
        let clip: Vec<(std::ops::Range<usize>, [u32; 4])> = flatten_clips(clips)
            .into_iter()
            .map(|(range, r)| {
                if r[2] <= 0.0 || r[3] <= 0.0 {
                    return (range, [0; 4]);
                }
                (range, scissor([ax, ay, aw, ah], r, [w, h]))
            })
            .collect();
        if new_capacity > self.capacity {
            self.capacity = new_capacity;
            self.instances = Self::make_instance_buffer(&self.device, self.capacity);
        }
        let globals = Globals::new([w as f32, h as f32], ah / VIRTUAL_HEIGHT, [ax, ay]);
        write_counted(&self.queue, &self.globals, bytemuck::bytes_of(&globals));
        if self.bg_mix >= 1.0 {
            self.bg_prev = None;
        }
        let mix = self.bg_mix.clamp(0.0, 1.0);
        let prev_alpha = if self.bg.is_some() { 1.0 } else { 1.0 - mix };
        let bottom = match (&self.bg_prev, &self.bg) {
            _ if self.bg_brightness <= 0.0 => None,
            (Some(_), _) => Some(prev_alpha),
            (None, Some(_)) => Some(mix),
            (None, None) => None,
        };
        let cut: Vec<std::ops::Range<usize>> = clip
            .iter()
            .map(|(r, _)| r.clone())
            .chain(self.blur.as_ref().map(|(r, _)| r.clone()))
            .collect();
        let fold = foldable_ground(
            shapes,
            bottom,
            &cut,
            opaque.map(|(i, _)| i),
            self.disc.is_some() || glitch.is_some(),
        );
        self.folded_ground = fold;
        let ground = fold.map_or([0.0; 12], |i| {
            let sh = &shapes[i];
            let ppu = ah / VIRTUAL_HEIGHT;
            let [x, y] = [ax + sh.center[0] * ppu, ay + sh.center[1] * ppu];
            let [hw, hh] = [sh.half[0] * ppu, sh.half[1] * ppu];
            [
                sh.fill[0],
                sh.fill[1],
                sh.fill[2],
                sh.fill[3],
                sh.border[3],
                0.0,
                0.0,
                0.0,
                x - hw,
                y - hh,
                x + hw,
                y + hh,
            ]
        });
        if !shapes.is_empty() {
            self.upload_shapes(shapes, fold);
        }
        let screen = w as f32 / h.max(1) as f32;
        let [px, py, room] = self.bg_pan;
        let lean_zoom = 1.0 / (1.0 - 2.0 * room.max(0.0) / VIRTUAL_HEIGHT).max(0.5);
        let pan = [px / (screen * VIRTUAL_HEIGHT), py / VIRTUAL_HEIGHT];
        let arrive = 1.0 + self.bg_arrive * (1.0 - mix).powi(3);
        for (layer, alpha, zoom) in [
            (&mut self.bg_prev, prev_alpha, lean_zoom),
            (&mut self.bg, mix, lean_zoom * arrive),
        ] {
            if let Some(l) = layer {
                let (u, v) = if l.aspect > screen {
                    (screen / l.aspect, 1.0)
                } else {
                    (1.0, l.aspect / screen)
                };
                let [u0, v0, u1, v1] = bg_window(u, v, zoom, pan);
                let mut uniform = [0.0f32; BG_UNIFORM_FLOATS];
                uniform[..8].copy_from_slice(&[
                    u0,
                    v0,
                    u1,
                    v1,
                    self.bg_brightness,
                    alpha,
                    self.bg_blur.clamp(0.0, 1.0),
                    0.0,
                ]);
                uniform[8..].copy_from_slice(&ground);
                write_counted(&self.queue, &l.uniform, bytemuck::cast_slice(&uniform));
                l.alpha = alpha;
            }
        }
        self.write_disc();
        let blur = self
            .blur
            .take()
            .filter(|(r, s)| r.start < r.end && r.end <= shapes.len() && *s > 0.0)
            .map(|(r, s)| (r.start as u32..r.end as u32, s));
        if blur.is_some() {
            self.ensure_blur(w, h);
        }
        let hole = opaque.and_then(|(_, [x, y, rw, rh])| {
            let (sw, sh) = (w as f32, h as f32);
            let (x0, y0) = ((ax + x * aw).ceil() + 1.0, (ay + y * ah).ceil() + 1.0);
            let (x1, y1) = (
                (ax + (x + rw) * aw).floor() - 1.0,
                (ay + (y + rh) * ah).floor() - 1.0,
            );
            let (x0, y0, x1, y1) = (x0.max(0.0), y0.max(0.0), x1.min(sw), y1.min(sh));
            (x1 > x0 && y1 > y0).then_some([x0 as u32, y0 as u32, x1 as u32, y1 as u32])
        });
        let opaque_shape = hole
            .and(opaque)
            .and_then(|(i, _)| u32::try_from(i).ok())
            .filter(|&i| (i as usize) < shapes.len());
        if let Some(t) = &mut self.gpu_timer {
            t.begin(&self.device);
        }
        let view = frame.view();
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        if let Some((range, strength)) = &blur {
            self.encode_blur(&mut encoder, range.clone(), *strength, ah / VIRTUAL_HEIGHT);
        }
        let timer = self.gpu_timer.as_ref();
        let into = Target {
            size: (w, h),
            clips: &clip,
            hole,
            opaque_shape,
            blur: blur.map(|(r, _)| r),
        };
        match self.low.as_ref().filter(|_| through_image) {
            Some(low) => {
                self.encode_pass(
                    &mut encoder,
                    &low.view,
                    false,
                    shapes.len(),
                    clear,
                    &into,
                    timer.and_then(|t| t.writes(true, false)),
                );
                let origin = place.map_or([0, 0], |[x, y, ..]| [x, y]);
                let round = if place.is_some() { [0.0; 3] } else { clear };
                let [strength, look] = glitch.unwrap_or_default();
                let uniform = [
                    origin[0] as f32,
                    origin[1] as f32,
                    self.pixel_scale as f32,
                    0.0,
                    strength,
                    look,
                    0.0,
                    0.0,
                ];
                write_counted(&self.queue, &low.place, bytemuck::cast_slice(&uniform));
                self.encode_upscale(
                    &mut encoder,
                    &view,
                    low,
                    origin,
                    self.pixel_scale,
                    round,
                    false,
                    timer.and_then(|t| t.writes(false, true)),
                );
            }
            None => self.encode_pass(
                &mut encoder,
                &view,
                false,
                shapes.len(),
                clear,
                &into,
                timer.and_then(|t| t.writes(true, true)),
            ),
        }
        if let Some(t) = timer {
            t.resolve(&mut encoder);
        }

        let readback = capture.then(|| {
            let target = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("capture"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let target_view = target.create_view(&wgpu::TextureViewDescriptor::default());
            match self.low.as_ref().filter(|_| glitch.is_some() && !scaled) {
                Some(low) => self.encode_upscale(
                    &mut encoder,
                    &target_view,
                    low,
                    [0, 0],
                    1,
                    clear,
                    true,
                    None,
                ),
                None => self.encode_pass(
                    &mut encoder,
                    &target_view,
                    true,
                    shapes.len(),
                    clear,
                    &into,
                    None,
                ),
            }
            let bpr = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
            let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("capture"),
                size: (bpr * h) as u64,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            encoder.copy_texture_to_buffer(
                target.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &buf,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(bpr),
                        rows_per_image: None,
                    },
                },
                wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
            );
            (buf, bpr)
        });
        self.queue.submit([encoder.finish()]);
        if let Some(t) = &mut self.gpu_timer {
            t.submitted();
        }
        frame.present(&self.queue);

        let (buf, bpr) = readback?;
        buf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: None,
            })
            .ok()?;
        let padded_rows = buf.slice(..).get_mapped_range().ok()?;
        let mut rgb = Vec::with_capacity((w * h * 3) as usize);
        for row in padded_rows.chunks_exact(bpr as usize) {
            for px in row[..(w * 4) as usize].as_chunks::<4>().0 {
                rgb.extend_from_slice(&px[..3]);
            }
        }
        Some((w, h, rgb))
    }

    /// Renders shapes (with the background) into an offscreen `w` x `h` image and reads it back as
    /// RGBA rows. `clips` are rects as fractions of the image. Used for video frames.
    pub fn render_offscreen(
        &mut self,
        shapes: &[Shape],
        clips: &[(std::ops::Range<usize>, [f32; 4])],
        w: u32,
        h: u32,
        clear: [f64; 3],
    ) -> Option<Vec<u8>> {
        self.upload_font();
        let (shapes, new_capacity) =
            clamp_shapes_and_capacity(shapes, self.shape_limit(), self.capacity);
        let clips: Vec<(std::ops::Range<usize>, [f32; 4])> = clips
            .iter()
            .filter(|(range, _)| range.start < range.end && range.end <= shapes.len())
            .cloned()
            .collect();
        let clip: Vec<(std::ops::Range<usize>, [u32; 4])> = flatten_clips(clips)
            .into_iter()
            .map(|(range, r)| {
                if r[2] <= 0.0 || r[3] <= 0.0 {
                    return (range.clone(), [0; 4]);
                }
                let area = [0.0, 0.0, w as f32, h as f32];
                (range.clone(), scissor(area, r, [w, h]))
            })
            .collect();
        if new_capacity > self.capacity {
            self.capacity = new_capacity;
            self.instances = Self::make_instance_buffer(&self.device, self.capacity);
        }
        let globals = Globals::new([w as f32, h as f32], h as f32 / VIRTUAL_HEIGHT, [0.0; 2]);
        write_counted(&self.queue, &self.globals, bytemuck::bytes_of(&globals));
        if !shapes.is_empty() {
            self.upload_shapes(shapes, None);
        }
        let screen = w as f32 / h.max(1) as f32;
        if let Some(l) = &mut self.bg {
            let (u, v) = if l.aspect > screen {
                (screen / l.aspect, 1.0)
            } else {
                (1.0, l.aspect / screen)
            };
            let mut uniform = [0.0f32; BG_UNIFORM_FLOATS];
            uniform[..8].copy_from_slice(&[
                (1.0 - u) / 2.0,
                (1.0 - v) / 2.0,
                (1.0 + u) / 2.0,
                (1.0 + v) / 2.0,
                self.bg_brightness,
                1.0,
                0.0,
                0.0,
            ]);
            write_counted(&self.queue, &l.uniform, bytemuck::cast_slice(&uniform));
            l.alpha = 1.0;
        }
        self.write_disc();
        let prev = self.bg_prev.take();
        let target = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        self.encode_pass(
            &mut encoder,
            &view,
            true,
            shapes.len(),
            clear,
            &Target {
                size: (w, h),
                clips: &clip,
                hole: None,
                opaque_shape: None,
                blur: None,
            },
            None,
        );
        self.bg_prev = prev;
        let bpr = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("offscreen"),
            size: (bpr * h) as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bpr),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([encoder.finish()]);
        buf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: None,
            })
            .ok()?;
        let padded_rows = buf.slice(..).get_mapped_range().ok()?;
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for row in padded_rows.chunks_exact(bpr as usize) {
            rgba.extend_from_slice(&row[..(w * 4) as usize]);
        }
        Some(rgba)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn encode_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        capture: bool,
        count: usize,
        clear: [f64; 3],
        target: &Target,
        timestamp_writes: Option<wgpu::RenderPassTimestampWrites>,
    ) {
        let size = target.size;
        let layers: Vec<&BgLayer> = if self.bg_brightness > 0.0 {
            [&self.bg_prev, &self.bg].into_iter().flatten().collect()
        } else {
            Vec::new()
        };
        let load = if layers.first().is_some_and(|l| l.alpha >= 1.0) {
            // SAFETY: the opaque layer writes every pixel before anything reads them.
            wgpu::LoadOp::DontCare(unsafe { wgpu::LoadOpDontCare::enabled() })
        } else {
            wgpu::LoadOp::Clear(wgpu::Color {
                r: clear[0],
                g: clear[1],
                b: clear[2],
                a: 1.0,
            })
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            timestamp_writes,
            ..Default::default()
        });
        let (w, h) = size;
        let bands: Vec<[u32; 4]> = match target.hole {
            Some([x0, y0, x1, y1]) => [
                [0, 0, w, y0],
                [0, y1, w, h - y1],
                [0, y0, x0, y1 - y0],
                [x1, y0, w - x1, y1 - y0],
            ]
            .into_iter()
            .filter(|r| r[2] > 0 && r[3] > 0)
            .collect(),
            None => vec![[0, 0, w, h]],
        };
        for layer in &layers {
            let opaque = layer.alpha >= 1.0;
            pass.set_pipeline(&self.bg_pipelines[capture as usize][opaque as usize]);
            pass.set_bind_group(0, &layer.bind_group, &[]);
            for &[x, y, bw, bh] in &bands {
                pass.set_scissor_rect(x, y, bw, bh);
                pass.draw(0..4, 0..1);
            }
        }
        if !layers.is_empty() {
            pass.set_scissor_rect(0, 0, w, h);
        }
        if let (Some(_), Some(l)) = (self.disc, &self.bg) {
            pass.set_pipeline(&self.disc_pipelines[capture as usize]);
            pass.set_bind_group(0, &l.disc_bind_group, &[]);
            pass.draw(0..4, 0..1);
        }
        let shapes = |pass: &mut wgpu::RenderPass<'_>| {
            pass.set_pipeline(if capture {
                &self.capture_pipeline
            } else {
                &self.pipeline
            });
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_vertex_buffer(0, self.instances.slice(..));
        };
        shapes(&mut pass);
        let mut runs: Vec<(std::ops::Range<u32>, Option<[u32; 4]>)> = Vec::new();
        let mut at = 0u32;
        for (range, [x, y, w, h]) in target.clips {
            if (range.start as u32) > at {
                runs.push((at..range.start as u32, None));
            }
            at = range.end as u32;
            if *w == 0 || *h == 0 {
                continue;
            }
            runs.push((range.start as u32..range.end as u32, Some([*x, *y, *w, *h])));
        }
        if (count as u32) > at {
            runs.push((at..count as u32, None));
        }
        let draw_plain =
            |pass: &mut wgpu::RenderPass<'_>, span: std::ops::Range<u32>, cut: Option<[u32; 4]>| {
                if span.start >= span.end {
                    return;
                }
                if let Some([x, y, w, h]) = cut {
                    pass.set_scissor_rect(x, y, w, h);
                }
                pass.draw(0..SHAPE_VERTICES, span);
                if cut.is_some() {
                    pass.set_scissor_rect(0, 0, size.0, size.1);
                }
            };
        let draw = |pass: &mut wgpu::RenderPass<'_>,
                    span: std::ops::Range<u32>,
                    cut: Option<[u32; 4]>| {
            if span.start >= span.end {
                return;
            }
            if let (Some(oi), Some([hx0, hy0, hx1, hy1])) = (target.opaque_shape, target.hole)
                && span.contains(&oi)
            {
                let [ox, oy, ow, oh] = cut.unwrap_or([0, 0, size.0, size.1]);
                let (ox1, oy1) = (ox + ow, oy + oh);
                let (ix0, iy0, ix1, iy1) = (hx0.max(ox), hy0.max(oy), hx1.min(ox1), hy1.min(oy1));
                if ix1 > ix0 && iy1 > iy0 {
                    draw_plain(pass, span.start..oi, cut);
                    for [bx, by, bw, bh] in [
                        [ox, oy, ow, iy0 - oy],
                        [ox, iy1, ow, oy1 - iy1],
                        [ox, iy0, ix0 - ox, iy1 - iy0],
                        [ix1, iy0, ox1 - ix1, iy1 - iy0],
                    ] {
                        if bw > 0 && bh > 0 {
                            pass.set_scissor_rect(bx, by, bw, bh);
                            pass.draw(0..SHAPE_VERTICES, oi..oi + 1);
                        }
                    }
                    pass.set_pipeline(if capture {
                        &self.capture_opaque_pipeline
                    } else {
                        &self.opaque_pipeline
                    });
                    pass.set_scissor_rect(ix0, iy0, ix1 - ix0, iy1 - iy0);
                    pass.draw(0..SHAPE_VERTICES, oi..oi + 1);
                    shapes(pass);
                    pass.set_scissor_rect(0, 0, size.0, size.1);
                    draw_plain(pass, oi + 1..span.end, cut);
                    return;
                }
            }
            draw_plain(pass, span, cut);
        };
        let blur = target.blur.clone().zip(self.blur_fx.as_ref());
        let (from, to) = blur
            .as_ref()
            .map_or((u32::MAX, u32::MAX), |(r, _)| (r.start, r.end));
        let mut composite = blur.as_ref().map(|(_, fx)| &fx.composite);
        let mut put_blur = |pass: &mut wgpu::RenderPass<'_>| {
            if let Some(group) = composite.take() {
                pass.set_pipeline(&self.blur_composite[capture as usize]);
                pass.set_bind_group(0, group, &[]);
                pass.draw(0..3, 0..1);
                shapes(pass);
            }
        };
        for (span, cut) in runs {
            draw(&mut pass, span.start..span.end.min(from), cut);
            if span.end > from {
                put_blur(&mut pass);
            }
            draw(&mut pass, span.start.max(to)..span.end, cut);
        }
        put_blur(&mut pass);
    }
}
