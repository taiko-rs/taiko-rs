use super::gpu::{Renderer, write_counted};
use super::shape::SHAPE_VERTICES;

pub(super) struct LowRes {
    pub(super) view: wgpu::TextureView,
    pub(super) bind_group: wgpu::BindGroup,
    pub(super) place: wgpu::Buffer,
    pub(super) width: u32,
    pub(super) height: u32,
}

/// How soft song select's note routes are behind it (`Canvas::blur_since`): the blur's spread
/// (sigma) in virtual units, as soft as the map's picture reads behind them.
pub const ROUTES_BLUR: f32 = 6.0;
const BLUR_HALVINGS: usize = 3;

pub(super) struct BlurFx {
    pub(super) size: (u32, u32),
    pub(super) sharp: wgpu::TextureView,
    pub(super) halves: Vec<(wgpu::TextureView, (u32, u32))>,
    pub(super) across: wgpu::TextureView,
    pub(super) down: Vec<wgpu::BindGroup>,
    pub(super) gauss: [wgpu::BindGroup; 2],
    pub(super) composite: wgpu::BindGroup,
    pub(super) uniforms: [wgpu::Buffer; 3],
}

fn blur_pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("blur"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    })
}

pub(super) fn gauss_steps(small: (u32, u32), div: f32, sigma_px: f32) -> [[f32; 4]; 2] {
    let sigma = (sigma_px / div).max(0.5);
    let spacing = (sigma * 3.0 / 7.0).max(1.0);
    let k = 1.0 / (2.0 * (sigma / spacing).powi(2));
    [
        [spacing / small.0.max(1) as f32, 0.0, k, 0.0],
        [0.0, spacing / small.1.max(1) as f32, k, 0.0],
    ]
}

impl Renderer {
    pub(super) fn ensure_blur(&mut self, width: u32, height: u32) {
        if self
            .blur_fx
            .as_ref()
            .is_some_and(|b| b.size == (width, height))
        {
            return;
        }
        let image = |label: &str, (w, h): (u32, u32)| {
            self.device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: w,
                        height: h,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: self.config.format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        let sharp = image("blur sharp", (width, height));
        let mut halves = Vec::new();
        let mut size = (width, height);
        for _ in 0..BLUR_HALVINGS {
            size = (size.0.div_ceil(2).max(1), size.1.div_ceil(2).max(1));
            halves.push((image("blur half", size), size));
        }
        let across = image("blur across", size);
        let uniforms = [0, 1, 2].map(|_| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("blur"),
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        let group = |a: &wgpu::TextureView, b: &wgpu::TextureView, u: &wgpu::Buffer| {
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("blur"),
                layout: &self.blur_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(a),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(b),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.bg_sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: u.as_entire_binding(),
                    },
                ],
            })
        };
        let mut down = Vec::new();
        let mut from = &sharp;
        for (half, _) in &halves {
            down.push(group(from, from, &uniforms[2]));
            from = half;
        }
        let last = &halves[halves.len() - 1].0;
        let gauss = [
            group(last, last, &uniforms[0]),
            group(&across, &across, &uniforms[1]),
        ];
        let composite = group(&sharp, last, &uniforms[2]);
        self.blur_fx = Some(BlurFx {
            size: (width, height),
            sharp,
            halves,
            across,
            down,
            gauss,
            composite,
            uniforms,
        });
    }

    pub(super) fn encode_blur(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        range: std::ops::Range<u32>,
        strength: f32,
        ppu: f32,
    ) {
        let Some(fx) = &self.blur_fx else { return };
        let (last, small) = &fx.halves[fx.halves.len() - 1];
        let div = fx.size.1 as f32 / small.1.max(1) as f32;
        let [across, up] = gauss_steps(*small, div, ROUTES_BLUR * ppu);
        write_counted(&self.queue, &fx.uniforms[0], bytemuck::cast_slice(&across));
        write_counted(&self.queue, &fx.uniforms[1], bytemuck::cast_slice(&up));
        write_counted(
            &self.queue,
            &fx.uniforms[2],
            bytemuck::cast_slice(&[strength.clamp(0.0, 1.0), 0.0, 0.0, 0.0]),
        );
        let begin = blur_pass;
        {
            let mut pass = begin(encoder, &fx.sharp);
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_vertex_buffer(0, self.instances.slice(..));
            pass.draw(0..SHAPE_VERTICES, range);
        }
        for ((half, _), group) in fx.halves.iter().zip(&fx.down) {
            let mut pass = begin(encoder, half);
            pass.set_pipeline(&self.blur_down);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
        for (view, group) in [(&fx.across, &fx.gauss[0]), (last, &fx.gauss[1])] {
            let mut pass = begin(encoder, view);
            pass.set_pipeline(&self.blur_gauss);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
    }

    pub(super) fn ensure_low(&mut self, width: u32, height: u32) {
        if self
            .low
            .as_ref()
            .is_some_and(|l| (l.width, l.height) == (width, height))
        {
            return;
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("half resolution"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.config.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let place = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("upscale place"),
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("half resolution"),
            layout: &self.upscale_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: place.as_entire_binding(),
                },
            ],
        });
        self.low = Some(LowRes {
            view,
            bind_group,
            place,
            width,
            height,
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn encode_upscale(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        low: &LowRes,
        origin: [u32; 2],
        scale: u32,
        clear: [f64; 3],
        capture: bool,
        timestamp_writes: Option<wgpu::RenderPassTimestampWrites>,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("upscale"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: clear[0],
                        g: clear[1],
                        b: clear[2],
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            timestamp_writes,
            ..Default::default()
        });
        pass.set_viewport(
            origin[0] as f32,
            origin[1] as f32,
            (low.width * scale) as f32,
            (low.height * scale) as f32,
            0.0,
            1.0,
        );
        pass.set_pipeline(if capture {
            &self.upscale_capture
        } else {
            &self.upscale_pipeline
        });
        pass.set_bind_group(0, &low.bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}
