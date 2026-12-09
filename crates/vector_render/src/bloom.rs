//! Half-resolution separable Gaussian emissive bloom and additive compositing pipeline (`wgpu 30`).

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

const BLOOM_WGSL: &str = r#"
struct VertexOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_fullscreen(@builtin(vertex_index) vid: u32) -> VertexOut {
    let x = f32((vid << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(vid & 2u) * 2.0 - 1.0;
    var out: VertexOut;
    out.pos = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>(x * 0.5 + 0.5, 1.0 - (y * 0.5 + 0.5));
    return out;
}

struct BlurParams {
    texel_step: vec2<f32>,
    _pad: vec2<f32>,
};

@group(0) @binding(0) var src_tex: texture_2d<f32>;
@group(0) @binding(1) var src_sampler: sampler;
@group(0) @binding(2) var<uniform> blur_params: BlurParams;

@fragment
fn fs_blur(in: VertexOut) -> @location(0) vec4<f32> {
    // 9-tap separable Gaussian using bilinear texture filtering taps
    let step1 = blur_params.texel_step * 1.3846154;
    let step2 = blur_params.texel_step * 3.2307692;

    var sum = textureSample(src_tex, src_sampler, in.uv) * 0.22702703;
    sum += textureSample(src_tex, src_sampler, in.uv + step1) * 0.31621622;
    sum += textureSample(src_tex, src_sampler, in.uv - step1) * 0.31621622;
    sum += textureSample(src_tex, src_sampler, in.uv + step2) * 0.07027027;
    sum += textureSample(src_tex, src_sampler, in.uv - step2) * 0.07027027;
    return sum;
}

struct CompositeParams {
    bloom_intensity: f32,
    core_boost: f32,
    _pad: vec2<f32>,
};

@group(0) @binding(0) var base_tex: texture_2d<f32>;
@group(0) @binding(1) var bloom_tex: texture_2d<f32>;
@group(0) @binding(2) var emissive_tex: texture_2d<f32>;
@group(0) @binding(3) var comp_sampler: sampler;
@group(0) @binding(4) var<uniform> comp_params: CompositeParams;

@fragment
fn fs_composite(in: VertexOut) -> @location(0) vec4<f32> {
    let base = textureSample(base_tex, comp_sampler, in.uv);
    let bloom = textureSample(bloom_tex, comp_sampler, in.uv);
    let emissive = textureSample(emissive_tex, comp_sampler, in.uv);

    let glow = bloom.rgb * comp_params.bloom_intensity + emissive.rgb * comp_params.core_boost;
    let rgb = clamp(base.rgb + glow, vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(rgb, 1.0);
}
"#;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BlurParams {
    texel_step: [f32; 2],
    _pad: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CompositeParams {
    bloom_intensity: f32,
    core_boost: f32,
    _pad: [f32; 2],
}

/// Manages half-resolution ping-pong blur targets and additive bloom compositing.
pub struct BloomPipeline {
    shader: wgpu::ShaderModule,
    sampler: wgpu::Sampler,
    blur_bgl: wgpu::BindGroupLayout,
    composite_bgl: wgpu::BindGroupLayout,
    composite_pipeline_layout: wgpu::PipelineLayout,
    blur_pipeline: wgpu::RenderPipeline,
    composite_pipelines: Vec<(wgpu::TextureFormat, wgpu::RenderPipeline)>,

    blur_h1_buf: wgpu::Buffer,
    blur_v1_buf: wgpu::Buffer,
    blur_h2_buf: wgpu::Buffer,
    blur_v2_buf: wgpu::Buffer,
    comp_buf: wgpu::Buffer,
    bloom_intensity: f32,

    half_w: u32,
    half_h: u32,
    bloom_a_tex: wgpu::Texture,
    bloom_a_view: wgpu::TextureView,
    bloom_b_tex: wgpu::Texture,
    bloom_b_view: wgpu::TextureView,

    cached_bind_groups: Option<CachedBloomBindGroups>,
}

struct CachedBloomBindGroups {
    bg_h1: wgpu::BindGroup,
    bg_v1: wgpu::BindGroup,
    bg_h2: wgpu::BindGroup,
    bg_v2: wgpu::BindGroup,
    bg_composite: wgpu::BindGroup,
}

impl BloomPipeline {
    /// Initializes shader modules, layouts, sampler, and half-resolution ping-pong textures.
    pub fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("kraftwerk_bloom_wgsl"),
            source: wgpu::ShaderSource::Wgsl(BLOOM_WGSL.into()),
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("kraftwerk_bloom_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        let blur_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("kraftwerk_blur_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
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

        let composite_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("kraftwerk_composite_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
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
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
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

        let blur_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("kraftwerk_blur_pipeline_layout"),
            bind_group_layouts: &[Some(&blur_bgl)],
            immediate_size: 0,
        });

        let composite_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("kraftwerk_composite_pipeline_layout"),
                bind_group_layouts: &[Some(&composite_bgl)],
                immediate_size: 0,
            });

        let blur_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("kraftwerk_blur_pipeline"),
            layout: Some(&blur_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_fullscreen"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_blur"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let half_w = (width / 2).max(1);
        let half_h = (height / 2).max(1);

        let zero_blur = BlurParams {
            texel_step: [1.0 / half_w as f32, 0.0],
            _pad: [0.0; 2],
        };
        let create_blur_buf = |label: &str| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: bytemuck::bytes_of(&zero_blur),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            })
        };

        let blur_h1_buf = create_blur_buf("kraftwerk_blur_h1_u");
        let blur_v1_buf = create_blur_buf("kraftwerk_blur_v1_u");
        let blur_h2_buf = create_blur_buf("kraftwerk_blur_h2_u");
        let blur_v2_buf = create_blur_buf("kraftwerk_blur_v2_u");

        let comp_init = CompositeParams {
            bloom_intensity: 1.0,
            core_boost: 0.08,
            _pad: [0.0; 2],
        };
        let comp_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("kraftwerk_comp_u"),
            contents: bytemuck::bytes_of(&comp_init),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let (bloom_a_tex, bloom_a_view) = create_half_tex(device, half_w, half_h, "bloom_a");
        let (bloom_b_tex, bloom_b_view) = create_half_tex(device, half_w, half_h, "bloom_b");

        let mut pipeline = Self {
            shader,
            sampler,
            blur_bgl,
            composite_bgl,
            composite_pipeline_layout,
            blur_pipeline,
            composite_pipelines: Vec::with_capacity(2),
            blur_h1_buf,
            blur_v1_buf,
            blur_h2_buf,
            blur_v2_buf,
            comp_buf,
            bloom_intensity: 1.0,
            half_w,
            half_h,
            bloom_a_tex,
            bloom_a_view,
            bloom_b_tex,
            bloom_b_view,
            cached_bind_groups: None,
        };
        pipeline.write_blur_uniforms_raw(half_w, half_h);
        let _ = pipeline.ensure_composite_pipeline(device, wgpu::TextureFormat::Rgba8Unorm);
        pipeline
    }

    fn write_blur_uniforms_raw(&self, _half_w: u32, _half_h: u32) {
        // Written via queue in resize/run when queue is available.
    }

    /// Returns the currently configured bloom composite intensity (`0.0..=1.5`).
    #[inline]
    pub fn bloom_intensity(&self) -> f32 {
        self.bloom_intensity
    }

    /// Updates the bloom composite uniform buffer (`0.0..=1.5`, default `1.0`).
    pub fn set_bloom_intensity(&mut self, queue: &wgpu::Queue, intensity: f32) {
        let clamped = if intensity.is_finite() {
            intensity.clamp(0.0, 1.5)
        } else {
            1.0
        };
        if (clamped - self.bloom_intensity).abs() > 1e-4 {
            self.bloom_intensity = clamped;
            let params = CompositeParams {
                bloom_intensity: clamped,
                core_boost: 0.08 * clamped,
                _pad: [0.0; 2],
            };
            queue.write_buffer(&self.comp_buf, 0, bytemuck::bytes_of(&params));
        }
    }

    /// Invalidates cached `wgpu::BindGroup`s so they are rebuilt on the next `encode`.
    #[inline]
    pub fn invalidate_bind_groups(&mut self) {
        self.cached_bind_groups = None;
    }

    /// Reallocates half-resolution ping-pong textures when viewport size changes.
    pub fn resize(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
        base_view: &wgpu::TextureView,
        emissive_view: &wgpu::TextureView,
    ) {
        let half_w = (width / 2).max(1);
        let half_h = (height / 2).max(1);
        if self.half_w != half_w || self.half_h != half_h {
            self.half_w = half_w;
            self.half_h = half_h;
            let (a_tex, a_view) = create_half_tex(device, half_w, half_h, "bloom_a");
            let (b_tex, b_view) = create_half_tex(device, half_w, half_h, "bloom_b");
            self.bloom_a_tex = a_tex;
            self.bloom_a_view = a_view;
            self.bloom_b_tex = b_tex;
            self.bloom_b_view = b_view;
            self.cached_bind_groups = None;
        }

        let tx = 1.0 / half_w as f32;
        let ty = 1.0 / half_h as f32;
        let h1 = BlurParams {
            texel_step: [tx, 0.0],
            _pad: [0.0; 2],
        };
        let v1 = BlurParams {
            texel_step: [0.0, ty],
            _pad: [0.0; 2],
        };
        let h2 = BlurParams {
            texel_step: [tx * 2.1, 0.0],
            _pad: [0.0; 2],
        };
        let v2 = BlurParams {
            texel_step: [0.0, ty * 2.1],
            _pad: [0.0; 2],
        };
        queue.write_buffer(&self.blur_h1_buf, 0, bytemuck::bytes_of(&h1));
        queue.write_buffer(&self.blur_v1_buf, 0, bytemuck::bytes_of(&v1));
        queue.write_buffer(&self.blur_h2_buf, 0, bytemuck::bytes_of(&h2));
        queue.write_buffer(&self.blur_v2_buf, 0, bytemuck::bytes_of(&v2));

        if self.cached_bind_groups.is_none() {
            self.rebuild_bind_groups(device, base_view, emissive_view);
        }
    }

    fn rebuild_bind_groups(
        &mut self,
        device: &wgpu::Device,
        base_view: &wgpu::TextureView,
        emissive_view: &wgpu::TextureView,
    ) {
        let mk_blur_bg = |label: &str, tex_view: &wgpu::TextureView, buf: &wgpu::Buffer| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &self.blur_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(tex_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: buf.as_entire_binding(),
                    },
                ],
            })
        };

        let bg_h1 = mk_blur_bg("bg_blur_h1", emissive_view, &self.blur_h1_buf);
        let bg_v1 = mk_blur_bg("bg_blur_v1", &self.bloom_a_view, &self.blur_v1_buf);
        let bg_h2 = mk_blur_bg("bg_blur_h2", &self.bloom_b_view, &self.blur_h2_buf);
        let bg_v2 = mk_blur_bg("bg_blur_v2", &self.bloom_a_view, &self.blur_v2_buf);

        let bg_composite = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bg_bloom_composite"),
            layout: &self.composite_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(base_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&self.bloom_b_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(emissive_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: self.comp_buf.as_entire_binding(),
                },
            ],
        });

        self.cached_bind_groups = Some(CachedBloomBindGroups {
            bg_h1,
            bg_v1,
            bg_h2,
            bg_v2,
            bg_composite,
        });
    }

    fn ensure_composite_pipeline(&mut self, device: &wgpu::Device, format: wgpu::TextureFormat) -> usize {
        if let Some(idx) = self
            .composite_pipelines
            .iter()
            .position(|(fmt, _)| *fmt == format)
        {
            return idx;
        }
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("kraftwerk_composite_pipeline"),
            layout: Some(&self.composite_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &self.shader,
                entry_point: Some("vs_fullscreen"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &self.shader,
                entry_point: Some("fs_composite"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        self.composite_pipelines.push((format, pipeline));
        self.composite_pipelines.len() - 1
    }

    /// Encodes two separable Gaussian bloom passes and composites `base + bloom` onto `target_view`.
    pub fn encode(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        base_view: &wgpu::TextureView,
        emissive_view: &wgpu::TextureView,
        target_view: &wgpu::TextureView,
        target_format: wgpu::TextureFormat,
    ) {
        if self.cached_bind_groups.is_none() {
            self.rebuild_bind_groups(device, base_view, emissive_view);
        }
        let comp_idx = self.ensure_composite_pipeline(device, target_format);
        let bgs = self.cached_bind_groups.as_ref().expect("bind groups built");

        let run_blur_pass =
            |encoder: &mut wgpu::CommandEncoder, dst_view: &wgpu::TextureView, bg: &wgpu::BindGroup, label: &str| {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some(label),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: dst_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(&self.blur_pipeline);
                pass.set_bind_group(0, bg, &[]);
                pass.draw(0..3, 0..1);
            };

        run_blur_pass(encoder, &self.bloom_a_view, &bgs.bg_h1, "bloom_blur_h1");
        run_blur_pass(encoder, &self.bloom_b_view, &bgs.bg_v1, "bloom_blur_v1");
        run_blur_pass(encoder, &self.bloom_a_view, &bgs.bg_h2, "bloom_blur_h2");
        run_blur_pass(encoder, &self.bloom_b_view, &bgs.bg_v2, "bloom_blur_v2");

        let mut comp_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("bloom_composite"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        comp_pass.set_pipeline(&self.composite_pipelines[comp_idx].1);
        comp_pass.set_bind_group(0, &bgs.bg_composite, &[]);
        comp_pass.draw(0..3, 0..1);
    }
}

fn create_half_tex(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    label: &str,
) -> (wgpu::Texture, wgpu::TextureView) {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    (tex, view)
}
