//! The living mist, drawn by a small GPU shader (`smoke.wgsl`) inside egui: the fog stills flow
//! like smoke and breathe. If the GPU path can't start, the overlay falls back to cross-fading
//! the stills as plain textures.

use eframe::egui;
use eframe::egui_wgpu::{self, wgpu};
use std::num::NonZeroU64;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

const SLOTS: u32 = 64;
const STRIDE: u32 = 256;
const USIZE: u64 = 80;

static READY: AtomicBool = AtomicBool::new(false);
static SLOT: AtomicU32 = AtomicU32::new(0);

struct Smoke {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    ubo: wgpu::Buffer,
}

pub fn ready() -> bool {
    READY.load(Ordering::Relaxed)
}

/// Set up the shader once, on the app's GPU device.
pub fn init(rs: &egui_wgpu::RenderState) -> Result<(), String> {
    let dev = &rs.device;
    let img = image::load_from_memory(include_bytes!("../assets/mist/density.png"))
        .map_err(|e| e.to_string())?
        .to_rgba8();
    let (w, h) = img.dimensions();
    let size = wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 };
    let tex = dev.create_texture(&wgpu::TextureDescriptor {
        label: Some("mist-density"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    rs.queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        img.as_raw(),
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * w), rows_per_image: Some(h) },
        size,
    );
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    let sampler = dev.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("mist-sampler"),
        address_mode_u: wgpu::AddressMode::MirrorRepeat,
        address_mode_v: wgpu::AddressMode::MirrorRepeat,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let ubo = dev.create_buffer(&wgpu::BufferDescriptor {
        label: Some("mist-uniforms"),
        size: (SLOTS * STRIDE) as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("mist-layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: NonZeroU64::new(USIZE),
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    multisampled: false,
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });
    let bind_group = dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("mist-bind"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &ubo, offset: 0, size: NonZeroU64::new(USIZE) }),
            },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
        ],
    });
    let module = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("mist-shader"),
        source: wgpu::ShaderSource::Wgsl(include_str!("smoke.wgsl").into()),
    });
    let pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("mist-pipeline-layout"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let pipeline = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("mist-pipeline"),
        layout: Some(&pl),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs"),
            buffers: &[],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs"),
            targets: &[Some(wgpu::ColorTargetState {
                format: rs.target_format,
                blend: Some(wgpu::BlendState {
                    color: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::One,
                        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                        operation: wgpu::BlendOperation::Add,
                    },
                    alpha: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::OneMinusDstAlpha,
                        dst_factor: wgpu::BlendFactor::One,
                        operation: wgpu::BlendOperation::Add,
                    },
                }),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        multiview_mask: None,
        cache: None,
    });
    rs.renderer.write().callback_resources.insert(Smoke { pipeline, bind_group, ubo });
    READY.store(true, Ordering::Relaxed);
    Ok(())
}

struct Cb {
    slot: u32,
    u: [f32; 20],
}

impl egui_wgpu::CallbackTrait for Cb {
    fn prepare(
        &self,
        _device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen: &egui_wgpu::ScreenDescriptor,
        _encoder: &mut wgpu::CommandEncoder,
        res: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if let Some(s) = res.get::<Smoke>() {
            let bytes: Vec<u8> = self.u.iter().flat_map(|f| f.to_le_bytes()).collect();
            queue.write_buffer(&s.ubo, (self.slot * STRIDE) as u64, &bytes);
        }
        Vec::new()
    }

    fn paint(&self, _info: egui::PaintCallbackInfo, rp: &mut wgpu::RenderPass<'static>, res: &egui_wgpu::CallbackResources) {
        if let Some(s) = res.get::<Smoke>() {
            rp.set_pipeline(&s.pipeline);
            rp.set_bind_group(0, &s.bind_group, &[self.slot * STRIDE]);
            rp.draw(0..3, 0..1);
        }
    }
}

/// Paint the mist over `painter`'s clip area. `screen` is the whole screen in this window's
/// coordinates (so a small window shows the same mist as the screen behind it); `edge` keeps
/// the middle of the screen clear; `feather` (points) fades the veil out toward its clip edge.
static GLOW: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// How strongly the violet border glow answers the audio right now (0..1).
pub fn set_glow(g: f32) {
    GLOW.store(g.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
}

static BEAT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x42c8_0000); // 100.0
/// Seconds since the last beat Lookout heard (large when there's no beat): each beat is a gust
/// blowing out from the orb, reaching the border a moment later.
pub fn set_beat(since: f32) {
    BEAT.store(since.clamp(0.0, 100.0).to_bits(), Ordering::Relaxed);
}

pub fn paint(painter: &egui::Painter, screen: egui::Rect, t: f32, energy: f32, alpha: f32, edge: bool, feather: f32) {
    let ctx = painter.ctx();
    let rect = painter.clip_rect().intersect(ctx.content_rect());
    if !rect.is_positive() || alpha <= 0.01 {
        return;
    }
    // which stills are showing: one fades into the next every 11 s
    let phase = t / 11.0;
    let i = phase.floor() as usize % 4;
    let f = phase.fract();
    let mix = f * f * (3.0 - 2.0 * f);
    let mut w = [0.0f32; 4];
    w[i] += 1.0 - mix;
    w[(i + 1) % 4] += mix;
    let origin = -screen.min.to_vec2();
    let u = [
        w[0], w[1], w[2], w[3],
        t, energy, alpha, if edge { 1.0 } else { 0.0 },
        screen.width(), screen.height(), origin.x, origin.y,
        ctx.pixels_per_point(), feather, f32::from_bits(GLOW.load(Ordering::Relaxed)), f32::from_bits(BEAT.load(Ordering::Relaxed)),
        rect.min.x, rect.min.y, rect.max.x, rect.max.y,
    ];
    let slot = SLOT.fetch_add(1, Ordering::Relaxed) % SLOTS;
    painter.add(egui_wgpu::Callback::new_paint_callback(rect, Cb { slot, u }));
}
