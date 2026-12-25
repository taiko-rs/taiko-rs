use std::sync::Arc;

use winit::window::Window;

use super::atlas::{
    Atlas, CARD_START_HEIGHT, MEDIA_START_HEIGHT, PerSprite, card_texture, make_font_texture,
    picture_texture,
};
use super::background::BgLayer;
use super::blur::{BlurFx, LowRes};
use super::pass::limit_of;
use super::shader::{
    BLUR_SHADER, DISC_SHADER, UPSCALE_SHADER, bg_shader, shape_binding_stages, shape_shader,
};
use super::shape::{GROUND_SHADE, SPRITES, Shape, VIRTUAL_HEIGHT, drawn_shapes};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresentChoice {
    Mailbox,
    Immediate,
    Fifo,
}

impl PresentChoice {
    pub const ALL: [PresentChoice; 3] = [
        PresentChoice::Fifo,
        PresentChoice::Mailbox,
        PresentChoice::Immediate,
    ];

    /// The one drawn with when `self` isn't among `modes` (what the renderer can do), as
    /// `Renderer::set_present` falls back.
    pub fn within(self, modes: &[PresentChoice]) -> PresentChoice {
        let order: &[PresentChoice] = match self {
            PresentChoice::Mailbox => &[
                PresentChoice::Mailbox,
                PresentChoice::Immediate,
                PresentChoice::Fifo,
            ],
            PresentChoice::Immediate => &[
                PresentChoice::Immediate,
                PresentChoice::Mailbox,
                PresentChoice::Fifo,
            ],
            PresentChoice::Fifo => &[PresentChoice::Fifo],
        };
        order
            .iter()
            .copied()
            .find(|p| modes.contains(p))
            .unwrap_or(PresentChoice::Fifo)
    }

    pub fn name(self) -> &'static str {
        match self {
            PresentChoice::Mailbox => "mailbox",
            PresentChoice::Immediate => "immediate",
            PresentChoice::Fifo => "vsync",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "mailbox" => Some(PresentChoice::Mailbox),
            "immediate" => Some(PresentChoice::Immediate),
            "vsync" | "fifo" => Some(PresentChoice::Fifo),
            _ => None,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct Globals {
    screen_px: [f32; 2],
    px_per_unit: f32,
    _pad: f32,
    origin: [f32; 2],
    _pad2: [f32; 2],
}

impl Globals {
    pub(super) fn new(screen: [f32; 2], ppu: f32, origin: [f32; 2]) -> Globals {
        Globals {
            screen_px: screen,
            px_per_unit: ppu,
            _pad: 0.0,
            origin,
            _pad2: [0.0; 2],
        }
    }
}

pub struct Renderer {
    pub(super) surface: Option<wgpu::Surface<'static>>,
    pub(super) device: wgpu::Device,
    pub(super) queue: wgpu::Queue,
    pub(super) surface_source: Option<(wgpu::Instance, Arc<Window>)>,
    pub(super) configured_latency: Option<u32>,
    pub(super) config: wgpu::SurfaceConfiguration,
    pub(super) pipeline: wgpu::RenderPipeline,
    pub(super) opaque_pipeline: wgpu::RenderPipeline,
    pub(super) globals: wgpu::Buffer,
    pub(super) bind_group: wgpu::BindGroup,
    pub(super) skin_view: wgpu::TextureView,
    pub(super) shape_layout: wgpu::BindGroupLayout,
    pub(super) sprite_rects: wgpu::Buffer,
    pub(super) sprite_trims: PerSprite<[f32; 4]>,
    pub(super) trimmed: Vec<Shape>,
    pub(super) folded_ground: Option<usize>,
    pub(super) sampler: wgpu::Sampler,
    pub(super) font_view: wgpu::TextureView,
    pub(super) font_texture: wgpu::Texture,
    pub(super) font_custom_height: u32,
    pub(super) font_revision: u64,
    pub(super) avatar_texture: wgpu::Texture,
    pub(super) avatar_view: wgpu::TextureView,
    pub(super) card_texture: wgpu::Texture,
    pub(super) card_view: wgpu::TextureView,
    pub(super) instances: wgpu::Buffer,
    pub(super) capacity: usize,
    pub(super) supported_modes: Vec<wgpu::PresentMode>,
    pub(super) capture_pipeline: wgpu::RenderPipeline,
    pub(super) capture_opaque_pipeline: wgpu::RenderPipeline,
    pub(super) bg_pipelines: [[wgpu::RenderPipeline; 2]; 2],
    pub(super) disc_pipelines: [wgpu::RenderPipeline; 2],
    pub disc: Option<([f32; 4], f32)>,
    pub glitch: Option<[f32; 2]>,
    pub(super) bg_layout: wgpu::BindGroupLayout,
    pub(super) bg_sampler: wgpu::Sampler,
    pub(super) bg: Option<BgLayer>,
    pub(super) bg_prev: Option<BgLayer>,
    /// Progress of the cross-fade from `bg_prev` to `bg` (0 to 1).
    pub bg_mix: f32,
    /// 0 hides the background, 1 shows it at full brightness.
    pub bg_brightness: f32,
    /// How far the background has faded into its blurred copy, 0 (sharp) to 1 (the idle screen's).
    pub bg_blur: f32,
    pub bg_arrive: f32,
    /// The background's lean with the pointer (virtual units) and how far it can lean at most
    /// (the picture is drawn that much closer, so its edges never show).
    pub bg_pan: [f32; 3],
    pub present: PresentChoice,
    pub adapter_name: String,
    pub backend: wgpu::Backend,
    /// 2: draw at half the screen's resolution, then scale up exactly 2x (crisp pixels, a
    /// quarter of the work); 1: full resolution.
    pub pixel_scale: u32,
    /// The game's `[x, y, w, h]` on the screen, in pixels, black all round; None: all of it.
    pub letterbox: Option<[u32; 4]>,
    /// The part of the screen clear of its rounded corners and camera (x, y, w, h in pixels, even
    /// so it holds at half resolution). The interface stays inside it; the background, and the
    /// bars reaching the interface's edges (`Canvas::bleed`), still fill the screen.
    pub safe: Option<[u32; 4]>,
    fast_frames: bool,
    reconfigure: bool,
    pub(super) low: Option<LowRes>,
    pub(super) upscale_layout: wgpu::BindGroupLayout,
    pub(super) upscale_pipeline: wgpu::RenderPipeline,
    pub(super) upscale_capture: wgpu::RenderPipeline,
    pub(super) gpu_timer: Option<GpuTimer>,
    pub blur: Option<(std::ops::Range<usize>, f32)>,
    pub(super) blur_fx: Option<BlurFx>,
    pub(super) blur_layout: wgpu::BindGroupLayout,
    pub(super) blur_down: wgpu::RenderPipeline,
    pub(super) blur_gauss: wgpu::RenderPipeline,
    pub(super) blur_composite: [wgpu::RenderPipeline; 2],
}

thread_local! {
    static WRITTEN: std::cell::Cell<(u32, u64)> = const { std::cell::Cell::new((0, 0)) };
}

pub(super) fn write_counted(queue: &wgpu::Queue, buffer: &wgpu::Buffer, data: &[u8]) {
    WRITTEN.set({
        let (calls, bytes) = WRITTEN.get();
        (calls + 1, bytes + data.len() as u64)
    });
    queue.write_buffer(buffer, 0, data);
}

pub(super) enum Output {
    Surface(wgpu::SurfaceTexture),
    #[cfg(all(test, feature = "gpu-tests"))]
    Image(wgpu::Texture),
}

impl Output {
    pub(super) fn view(&self) -> wgpu::TextureView {
        let texture = match self {
            Output::Surface(frame) => &frame.texture,
            #[cfg(all(test, feature = "gpu-tests"))]
            Output::Image(texture) => texture,
        };
        texture.create_view(&wgpu::TextureViewDescriptor::default())
    }

    pub(super) fn present(self, queue: &wgpu::Queue) {
        match self {
            Output::Surface(frame) => queue.present(frame),
            #[cfg(all(test, feature = "gpu-tests"))]
            Output::Image(_) => {}
        }
    }
}

pub(super) struct GpuTimer {
    queries: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    slots: Vec<(wgpu::Buffer, Arc<std::sync::atomic::AtomicU8>)>,
    current: Option<usize>,
    period_ns: f64,
    total_ms: f64,
    frames: u32,
}

const GPU_TIMER_SLOTS: usize = 4;

impl GpuTimer {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> GpuTimer {
        let queries = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("gpu timer"),
            ty: wgpu::QueryType::Timestamp,
            count: 2 * GPU_TIMER_SLOTS as u32,
        });
        let resolve = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("gpu timer"),
            size: wgpu::QUERY_RESOLVE_BUFFER_ALIGNMENT * GPU_TIMER_SLOTS as u64,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let slots = (0..GPU_TIMER_SLOTS)
            .map(|_| {
                let buf = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("gpu timer"),
                    size: 16,
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                (buf, Arc::default())
            })
            .collect();
        GpuTimer {
            queries,
            resolve,
            slots,
            current: None,
            period_ns: queue.get_timestamp_period() as f64,
            total_ms: 0.0,
            frames: 0,
        }
    }

    pub(super) fn begin(&mut self, device: &wgpu::Device) {
        use std::sync::atomic::Ordering;
        let _ = device.poll(wgpu::PollType::Poll);
        for (buf, state) in &self.slots {
            if state.load(Ordering::Acquire) == 2 {
                if let Ok(data) = buf.slice(..).get_mapped_range() {
                    let t: &[u64] = bytemuck::cast_slice(&data);
                    if t[1] > t[0] {
                        self.total_ms += (t[1] - t[0]) as f64 * self.period_ns / 1e6;
                        self.frames += 1;
                    }
                }
                buf.unmap();
                state.store(0, Ordering::Release);
            }
        }
        self.current = self
            .slots
            .iter()
            .position(|(_, s)| s.load(Ordering::Acquire) == 0);
    }

    pub(super) fn writes(
        &self,
        begin: bool,
        end: bool,
    ) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        let i = self.current? as u32;
        Some(wgpu::RenderPassTimestampWrites {
            query_set: &self.queries,
            beginning_of_pass_write_index: begin.then_some(2 * i),
            end_of_pass_write_index: end.then_some(2 * i + 1),
        })
    }

    pub(super) fn resolve(&self, encoder: &mut wgpu::CommandEncoder) {
        let Some(i) = self.current else { return };
        let at = wgpu::QUERY_RESOLVE_BUFFER_ALIGNMENT * i as u64;
        encoder.resolve_query_set(
            &self.queries,
            2 * i as u32..2 * i as u32 + 2,
            &self.resolve,
            at,
        );
        encoder.copy_buffer_to_buffer(&self.resolve, at, &self.slots[i].0, 0, 16);
    }

    pub(super) fn submitted(&mut self) {
        use std::sync::atomic::Ordering;
        let Some(i) = self.current.take() else { return };
        let (buf, state) = &self.slots[i];
        state.store(1, Ordering::Release);
        let state = state.clone();
        buf.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            state.store(if r.is_ok() { 2 } else { 0 }, Ordering::Release)
        });
    }
}

pub(crate) fn swapchain_frame_latency(present: PresentChoice, fast_frames: bool) -> u32 {
    match present {
        PresentChoice::Fifo => 2,
        _ if fast_frames => 4,
        _ => 1,
    }
}

pub(crate) fn dx12_needs_surface_recreate(
    backend: wgpu::Backend,
    configured_latency: Option<u32>,
    new_latency: u32,
) -> bool {
    backend == wgpu::Backend::Dx12 && configured_latency.is_some_and(|prev| new_latency < prev)
}

impl Renderer {
    pub fn new(
        instance: &wgpu::Instance,
        window: Arc<Window>,
        present: PresentChoice,
    ) -> Result<Renderer, String> {
        let size = window.inner_size();
        let surface = instance
            .create_surface(window.clone())
            .map_err(|e| e.to_string())?;
        let surface_source = Some((instance.clone(), window));
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .map_err(|e| e.to_string())?;
        let time_gpu = std::env::var_os("TAIKO_PROFILE").is_some()
            && adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY);
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("taiko"),
            required_features: if time_gpu {
                wgpu::Features::TIMESTAMP_QUERY
            } else {
                wgpu::Features::empty()
            },
            required_limits:
                wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .map_err(|e| e.to_string())?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| !f.is_srgb())
            .unwrap_or(caps.formats[0]);
        let alpha_mode = caps.alpha_modes[0];
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("surface not supported by adapter")?;
        config.format = format;
        config.alpha_mode = alpha_mode;
        Self::assemble(
            &adapter,
            device,
            queue,
            Some(surface),
            surface_source,
            config,
            caps.present_modes,
            present,
            time_gpu,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn assemble(
        adapter: &wgpu::Adapter,
        device: wgpu::Device,
        queue: wgpu::Queue,
        surface: Option<wgpu::Surface<'static>>,
        surface_source: Option<(wgpu::Instance, Arc<Window>)>,
        config: wgpu::SurfaceConfiguration,
        supported_modes: Vec<wgpu::PresentMode>,
        present: PresentChoice,
        time_gpu: bool,
    ) -> Result<Renderer, String> {
        let format = config.format;
        let adapter_name = format!(
            "{} ({:?})",
            adapter.get_info().name,
            adapter.get_info().backend
        );
        let (font_view, font_texture, font_custom_height) = make_font_texture(&device, &queue);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shapes"),
            source: wgpu::ShaderSource::Wgsl(shape_shader(font_custom_height).into()),
        });
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let uniform = |binding, visibility| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                uniform(0, shape_binding_stages(0)),
                uniform(1, shape_binding_stages(1)),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: shape_binding_stages(2),
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: shape_binding_stages(3),
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: shape_binding_stages(4),
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: shape_binding_stages(5),
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: shape_binding_stages(6),
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let sprite_rects = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sprites"),
            size: (SPRITES * 16) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let avatar_texture = picture_texture(&device, MEDIA_START_HEIGHT);
        let avatar_view = avatar_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let card_texture = card_texture(&device, CARD_START_HEIGHT);
        let card_view = card_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let skin_view = Self::skin_view(&device, &queue, &sprite_rects, &Atlas::default());
        let bind_group = Self::shape_group(
            &device,
            &bgl,
            &globals,
            &sprite_rects,
            &sampler,
            &skin_view,
            &font_view,
            &avatar_view,
            &card_view,
        );
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let attrs = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32];
        let make_pipeline = |format: wgpu::TextureFormat, blend: Option<wgpu::BlendState>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("shapes"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<Shape>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &attrs,
                    })],
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleStrip,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipeline = make_pipeline(format, Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING));
        let opaque_pipeline = make_pipeline(format, None);
        let capture_pipeline = make_pipeline(
            wgpu::TextureFormat::Rgba8Unorm,
            Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        );
        let capture_opaque_pipeline = make_pipeline(wgpu::TextureFormat::Rgba8Unorm, None);
        let bg_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("background"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let bg_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("background"),
            source: wgpu::ShaderSource::Wgsl(bg_shader().into()),
        });
        let bg_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&bg_layout)],
            immediate_size: 0,
        });
        let make_bg_pipeline = |format: wgpu::TextureFormat, opaque: bool| {
            let blend = if opaque {
                None
            } else {
                Some(wgpu::BlendState::ALPHA_BLENDING)
            };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("background"),
                layout: Some(&bg_pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &bg_shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleStrip,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &bg_shader,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let bg_pipelines = [format, wgpu::TextureFormat::Rgba8Unorm]
            .map(|f| [make_bg_pipeline(f, false), make_bg_pipeline(f, true)]);
        let disc_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("disc"),
            source: wgpu::ShaderSource::Wgsl(DISC_SHADER.into()),
        });
        let disc_pipelines = [format, wgpu::TextureFormat::Rgba8Unorm].map(|format| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("disc"),
                layout: Some(&bg_pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &disc_shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleStrip,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &disc_shader,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        });
        let bg_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("background"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let capacity = 4096;
        let instances = Self::make_instance_buffer(&device, capacity);
        let upscale_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("upscale"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let upscale_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("upscale"),
            source: wgpu::ShaderSource::Wgsl(UPSCALE_SHADER.into()),
        });
        let make_upscale = |format| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("upscale"),
                layout: Some(
                    &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                        label: None,
                        bind_group_layouts: &[Some(&upscale_layout)],
                        immediate_size: 0,
                    }),
                ),
                vertex: wgpu::VertexState {
                    module: &upscale_shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &upscale_shader,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let upscale_pipeline = make_upscale(format);
        let upscale_capture = make_upscale(wgpu::TextureFormat::Rgba8Unorm);
        let texture_entry = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let blur_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("blur"),
            entries: &[
                texture_entry(0),
                texture_entry(1),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let blur_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("blur"),
            source: wgpu::ShaderSource::Wgsl(BLUR_SHADER.into()),
        });
        let blur_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&blur_layout)],
            immediate_size: 0,
        });
        let make_blur = |entry: &str, format: wgpu::TextureFormat, blend| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("blur"),
                layout: Some(&blur_pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &blur_shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &blur_shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let blur_down = make_blur("down", format, None);
        let blur_gauss = make_blur("gauss", format, None);
        let blur_composite = [format, wgpu::TextureFormat::Rgba8Unorm].map(|f| {
            make_blur(
                "composite",
                f,
                Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            )
        });

        let gpu_timer = time_gpu.then(|| GpuTimer::new(&device, &queue));
        let mut r = Renderer {
            surface,
            device,
            queue,
            surface_source,
            configured_latency: None,
            config,
            pipeline,
            opaque_pipeline,
            globals,
            bind_group,
            skin_view,
            shape_layout: bgl,
            sprite_rects,
            sprite_trims: PerSprite::default(),
            trimmed: Vec::new(),
            folded_ground: None,
            sampler,
            font_view,
            font_texture,
            font_custom_height,
            font_revision: 0,
            avatar_texture,
            avatar_view,
            card_texture,
            card_view,
            instances,
            capacity,
            supported_modes,
            capture_pipeline,
            capture_opaque_pipeline,
            bg_pipelines,
            disc_pipelines,
            disc: None,
            glitch: None,
            bg_layout,
            bg_sampler,
            bg: None,
            bg_prev: None,
            bg_mix: 1.0,
            bg_brightness: 0.0,
            bg_blur: 0.0,
            bg_arrive: 0.0,
            bg_pan: [0.0; 3],
            present,
            adapter_name,
            backend: adapter.get_info().backend,
            pixel_scale: 1,
            letterbox: None,
            safe: None,
            fast_frames: false,
            reconfigure: false,
            low: None,
            upscale_layout,
            upscale_pipeline,
            upscale_capture,
            gpu_timer,
            blur: None,
            blur_fx: None,
            blur_layout,
            blur_down,
            blur_gauss,
            blur_composite,
        };
        r.set_present(present);
        Ok(r)
    }

    /// Average GPU time per frame (ms) since the last call, when it is being measured.
    pub fn take_gpu_ms(&mut self) -> Option<f64> {
        let t = self.gpu_timer.as_mut()?;
        let avg = (t.frames > 0).then_some(t.total_ms / t.frames as f64);
        (t.total_ms, t.frames) = (0.0, 0);
        avg
    }

    pub(super) fn upload_shapes(&mut self, shapes: &[Shape], hide: Option<usize>) {
        let shapes = &shapes[..shapes.len().min(self.capacity)];
        let mut out = std::mem::take(&mut self.trimmed);
        let drawn = if drawn_shapes(shapes, &self.sprite_trims, hide, &mut out) {
            &out[..]
        } else {
            shapes
        };
        write_counted(&self.queue, &self.instances, bytemuck::cast_slice(drawn));
        self.trimmed = out;
    }

    pub fn as_drawn<'a>(&self, shapes: &'a [Shape]) -> std::borrow::Cow<'a, [Shape]> {
        let hide = self
            .folded_ground
            .filter(|&i| shapes.get(i).is_some_and(|sh| sh.params[3] == GROUND_SHADE));
        let mut out = Vec::new();
        if drawn_shapes(shapes, &self.sprite_trims, hide, &mut out) {
            std::borrow::Cow::Owned(out)
        } else {
            std::borrow::Cow::Borrowed(shapes)
        }
    }

    pub(super) fn shape_limit(&self) -> usize {
        limit_of(self.device.limits().max_buffer_size)
    }

    pub(super) fn make_instance_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("instances"),
            size: (capacity * std::mem::size_of::<Shape>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    pub fn present_choices(&self) -> Vec<PresentChoice> {
        let to_wgpu = |p: PresentChoice| match p {
            PresentChoice::Mailbox => wgpu::PresentMode::Mailbox,
            PresentChoice::Immediate => wgpu::PresentMode::Immediate,
            PresentChoice::Fifo => wgpu::PresentMode::Fifo,
        };
        PresentChoice::ALL
            .into_iter()
            .filter(|&p| p == PresentChoice::Fifo || self.supported_modes.contains(&to_wgpu(p)))
            .collect()
    }

    pub fn set_present(&mut self, want: PresentChoice) {
        let order: &[PresentChoice] = match want {
            PresentChoice::Mailbox => &[
                PresentChoice::Mailbox,
                PresentChoice::Immediate,
                PresentChoice::Fifo,
            ],
            PresentChoice::Immediate => &[
                PresentChoice::Immediate,
                PresentChoice::Mailbox,
                PresentChoice::Fifo,
            ],
            PresentChoice::Fifo => &[PresentChoice::Fifo],
        };
        let to_wgpu = |p: PresentChoice| match p {
            PresentChoice::Mailbox => wgpu::PresentMode::Mailbox,
            PresentChoice::Immediate => wgpu::PresentMode::Immediate,
            PresentChoice::Fifo => wgpu::PresentMode::Fifo,
        };
        let chosen = order
            .iter()
            .copied()
            .find(|p| self.supported_modes.contains(&to_wgpu(*p)))
            .unwrap_or(PresentChoice::Fifo);
        self.present = chosen;
        self.config.present_mode = to_wgpu(chosen);
        self.config.desired_maximum_frame_latency = self.frame_latency();
        self.configure();
    }

    pub fn set_fast_frames(&mut self, fast: bool) {
        if self.fast_frames != fast {
            self.fast_frames = fast;
            let latency = self.frame_latency();
            if self.config.desired_maximum_frame_latency != latency {
                self.config.desired_maximum_frame_latency = latency;
                self.configure();
            }
        }
    }

    fn frame_latency(&self) -> u32 {
        swapchain_frame_latency(self.present, self.fast_frames)
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.configure();
    }

    /// Swaps in a surface for a new window (or drops it with `None` when the window goes away),
    /// keeping everything else on the GPU.
    pub fn set_surface(
        &mut self,
        surface: Option<wgpu::Surface<'static>>,
        width: u32,
        height: u32,
    ) {
        self.surface = surface;
        self.configured_latency = None;
        if width > 0 && height > 0 {
            self.config.width = width;
            self.config.height = height;
        }
        self.configure();
    }

    fn configure(&mut self) {
        if self.surface.is_none() {
            self.configured_latency = None;
            return;
        }
        let latency = self.config.desired_maximum_frame_latency;
        if dx12_needs_surface_recreate(self.backend, self.configured_latency, latency)
            && let Some((instance, window)) = &self.surface_source
            && let Ok(next) = instance.create_surface(window.clone())
        {
            // Drop the old surface first so DXGI releases the existing IDXGISwapChain3 on
            // this HWND before `configure` creates a new one via CreateSwapChainForHwnd.
            self.surface = None;
            self.configured_latency = None;
            self.surface = Some(next);
        }
        if let Some(surface) = &self.surface {
            surface.configure(&self.device, &self.config);
            self.configured_latency = Some(latency);
        }
    }

    pub fn text_bias(&self) -> f32 {
        self.size().1 as f32 / self.game_size().1.max(1) as f32
    }

    /// Render pixels per virtual unit for crisp text (`set_text_grid`) when drawing at half
    /// resolution.
    pub fn text_grid(&self) -> Option<f32> {
        let scale = if crate::mobile::active() {
            2
        } else {
            self.pixel_scale
        };
        (scale > 1).then(|| (self.game_size().1 / scale).max(1) as f32 / VIRTUAL_HEIGHT)
    }

    pub fn art_grid(&self) -> f32 {
        (self.game_size().1 / self.pixel_scale).max(1) as f32 / VIRTUAL_HEIGHT
    }

    pub(super) fn placed(&self) -> Option<[u32; 4]> {
        self.letterbox.filter(|&[x, y, w, h]| {
            w > 0 && h > 0 && x + w <= self.config.width && y + h <= self.config.height
        })
    }

    pub fn size(&self) -> (u32, u32) {
        self.placed()
            .map_or((self.config.width, self.config.height), |[_, _, w, h]| {
                (w, h)
            })
    }

    pub(super) fn safe_rect(&self) -> [u32; 4] {
        let (w, h) = self.size();
        self.safe
            .filter(|&[x, y, sw, sh]| sw > 0 && sh > 0 && x + sw <= w && y + sh <= h)
            .unwrap_or([0, 0, w, h])
    }

    pub fn game_size(&self) -> (u32, u32) {
        let [_, _, w, h] = self.safe_rect();
        (w, h)
    }

    pub fn virtual_width(&self) -> f32 {
        let (w, h) = self.game_size();
        VIRTUAL_HEIGHT * w as f32 / h.max(1) as f32
    }

    /// Waits for a swapchain image. Under vsync this is where the frame may block, so callers
    /// should sample the game clock only after it returns.
    pub fn acquire(&mut self) -> Option<wgpu::SurfaceTexture> {
        if std::mem::take(&mut self.reconfigure) {
            self.configure();
        }
        match self.surface.as_ref()?.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f) => Some(f),
            wgpu::CurrentSurfaceTexture::Suboptimal(f) => {
                self.reconfigure = true;
                Some(f)
            }
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.configure();
                None
            }
            _ => None,
        }
    }
}

#[cfg(all(test, feature = "gpu-tests"))]
impl Renderer {
    pub(crate) fn headless(width: u32, height: u32) -> Renderer {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .expect("gpu-tests requires a GPU or software graphics adapter");
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("taiko headless"),
            required_limits:
                wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .unwrap();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: wgpu::TextureFormat::Rgba8Unorm,
            width,
            height,
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 2,
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            color_space: Default::default(),
            view_formats: Vec::new(),
        };
        Self::assemble(
            &adapter,
            device,
            queue,
            None,
            None,
            config,
            vec![wgpu::PresentMode::Fifo],
            PresentChoice::Fifo,
            false,
        )
        .unwrap()
    }

    pub(crate) fn new_image(&self) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("headless frame"),
            size: wgpu::Extent3d {
                width: self.config.width,
                height: self.config.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.config.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    }

    pub(crate) fn submit_image(
        &mut self,
        image: wgpu::Texture,
        shapes: &[Shape],
        clear: [f64; 3],
        clips: Vec<(std::ops::Range<usize>, [f32; 4])>,
        opaque: Option<(usize, [f32; 4])>,
    ) {
        self.submit_to(Output::Image(image), shapes, clear, false, clips, opaque);
    }

    pub(crate) fn empty_frame(&self, image: &wgpu::Texture) {
        let view = image.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        drop(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        }));
        self.queue.submit([encoder.finish()]);
    }

    pub(crate) fn take_written(&self) -> (u32, u64) {
        WRITTEN.take()
    }

    pub(crate) fn wait_idle(&self) {
        let _ = self.device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
    }
}
