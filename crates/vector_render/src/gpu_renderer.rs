//! `vello` + `wgpu` GPU vector renderer and offscreen PNG readback harness.

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use kurbo::Affine;
use vello::{peniko::Color, AaConfig, AaSupport, RenderParams, RendererOptions};

use crate::bloom::BloomPipeline;

/// Errors returned by [`HeadlessGpu`] or [`VectorGpuRenderer`].
#[derive(Debug)]
pub enum RenderError {
    NoAdapter,
    RequestDevice(String),
    Vello(vello::Error),
    Io(std::io::Error),
    Png(String),
    BufferMap(String),
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoAdapter => write!(f, "No compatible wgpu GPU adapter found"),
            Self::RequestDevice(e) => write!(f, "Failed to request wgpu device: {e}"),
            Self::Vello(e) => write!(f, "Vello render error: {e}"),
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::Png(e) => write!(f, "PNG encode error: {e}"),
            Self::BufferMap(e) => write!(f, "Buffer map error: {e}"),
        }
    }
}

impl std::error::Error for RenderError {}

impl From<vello::Error> for RenderError {
    fn from(value: vello::Error) -> Self {
        Self::Vello(value)
    }
}

impl From<std::io::Error> for RenderError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

/// Standalone headless `wgpu` GPU context used by `asset_preview` and `perf_bench`.
pub struct HeadlessGpu {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub adapter_name: String,
}

impl HeadlessGpu {
    /// Initializes a high-performance headless `wgpu` device suitable for `vello` compute.
    pub fn new() -> Result<Self, RenderError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            display: None,
            backends: wgpu::Backends::from_env().unwrap_or_default(),
            flags: wgpu::InstanceFlags::from_build_config().with_env(),
            memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
            backend_options: wgpu::BackendOptions::from_env_or_default(),
        });

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .map_err(|_| RenderError::NoAdapter)?;

        let info = adapter.get_info();
        let adapter_name = format!("{} ({:?})", info.name, info.backend);

        let features = adapter.features();
        let maybe_features = wgpu::Features::CLEAR_TEXTURE | wgpu::Features::PIPELINE_CACHE;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("kraftwerk_headless_device"),
            required_features: features & maybe_features,
            required_limits: wgpu::Limits::default(),
            ..Default::default()
        }))
        .map_err(|e| RenderError::RequestDevice(e.to_string()))?;

        Ok(Self {
            instance,
            adapter,
            device,
            queue,
            adapter_name,
        })
    }
}

/// GPU analytical vector renderer combining `vello` (`AaSupport::area_only`) with
/// a half-resolution `wgpu` separable emissive bloom pass.
pub struct VectorGpuRenderer {
    vello_renderer: vello::Renderer,
    bloom: BloomPipeline,
    bloom_intensity: f32,
    width: u32,
    height: u32,
    base_tex: wgpu::Texture,
    base_view: wgpu::TextureView,
    emissive_tex: wgpu::Texture,
    emissive_view: wgpu::TextureView,
    scaled_emissive_scene: vello::Scene,
    offscreen_tex: Option<(u32, u32, wgpu::Texture, wgpu::TextureView)>,
}

impl VectorGpuRenderer {
    /// Creates a new `VectorGpuRenderer` with area-only analytical anti-aliasing for 4K/120 FPS speed.
    pub fn new(device: &wgpu::Device, width: u32, height: u32) -> Result<Self, RenderError> {
        let w = width.max(1);
        let h = height.max(1);
        let vello_renderer = vello::Renderer::new(
            device,
            RendererOptions {
                use_cpu: false,
                antialiasing_support: AaSupport::area_only(),
                num_init_threads: None,
                pipeline_cache: None,
            },
        )?;

        let (base_tex, base_view) = create_vello_target(device, w, h, "kraftwerk_base_target");
        let half_w = (w / 2).max(1);
        let half_h = (h / 2).max(1);
        let (emissive_tex, emissive_view) =
            create_vello_target(device, half_w, half_h, "kraftwerk_emissive_target");

        let bloom = BloomPipeline::new(device, w, h);

        Ok(Self {
            vello_renderer,
            bloom,
            bloom_intensity: 1.0,
            width: w,
            height: h,
            base_tex,
            base_view,
            emissive_tex,
            emissive_view,
            scaled_emissive_scene: vello::Scene::new(),
            offscreen_tex: None,
        })
    }

    fn ensure_size(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if self.width != w || self.height != h {
            self.width = w;
            self.height = h;
            let (base_tex, base_view) = create_vello_target(device, w, h, "kraftwerk_base_target");
            let half_w = (w / 2).max(1);
            let half_h = (h / 2).max(1);
            let (emissive_tex, emissive_view) =
                create_vello_target(device, half_w, half_h, "kraftwerk_emissive_target");
            self.base_tex = base_tex;
            self.base_view = base_view;
            self.emissive_tex = emissive_tex;
            self.emissive_view = emissive_view;
            self.bloom.invalidate_bind_groups();
        }
        self.bloom
            .resize(device, queue, w, h, &self.base_view, &self.emissive_view);
    }

    /// Configures the bloom composite intensity (`0.0..=1.5`, default `1.0`).
    #[inline]
    pub fn set_bloom_intensity(&mut self, intensity: f32) {
        self.bloom_intensity = if intensity.is_finite() {
            intensity.clamp(0.0, 1.5)
        } else {
            1.0
        };
    }

    /// Returns the currently configured bloom composite intensity (`0.0..=1.5`).
    #[inline]
    pub fn bloom_intensity(&self) -> f32 {
        self.bloom_intensity
    }

    /// Renders `base_scene` + bloomed `emissive_scene` onto any `target_view` using
    /// the configured `bloom_intensity`.
    #[allow(clippy::too_many_arguments)]
    pub fn render_to_view(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target_view: &wgpu::TextureView,
        target_format: wgpu::TextureFormat,
        width: u32,
        height: u32,
        base_scene: &vello::Scene,
        emissive_scene: &vello::Scene,
    ) -> Result<(), RenderError> {
        self.render_to_view_with_bloom(
            device,
            queue,
            target_view,
            target_format,
            width,
            height,
            base_scene,
            emissive_scene,
            self.bloom_intensity,
        )
    }

    /// Renders `base_scene` + bloomed `emissive_scene` onto any `target_view` (swapchain or offscreen)
    /// with an explicit `bloom_intensity` (`0.0..=1.5`).
    #[allow(clippy::too_many_arguments)]
    pub fn render_to_view_with_bloom(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target_view: &wgpu::TextureView,
        target_format: wgpu::TextureFormat,
        width: u32,
        height: u32,
        base_scene: &vello::Scene,
        emissive_scene: &vello::Scene,
        bloom_intensity: f32,
    ) -> Result<(), RenderError> {
        let w = width.max(1);
        let h = height.max(1);
        self.set_bloom_intensity(bloom_intensity);
        self.ensure_size(device, queue, w, h);
        self.bloom.set_bloom_intensity(queue, self.bloom_intensity);

        // 1. Render base scene at full resolution
        self.vello_renderer.render_to_texture(
            device,
            queue,
            base_scene,
            &self.base_view,
            &RenderParams {
                base_color: Color::from_rgba8(18, 22, 36, 255), // #121624 BG_NIGHT_SLATE
                width: w,
                height: h,
                antialiasing_method: AaConfig::Area,
            },
        )?;

        // 2. Render emissive scene at half resolution
        let half_w = (w / 2).max(1);
        let half_h = (h / 2).max(1);
        self.scaled_emissive_scene.reset();
        self.scaled_emissive_scene
            .append(emissive_scene, Some(Affine::scale(0.5)));

        self.vello_renderer.render_to_texture(
            device,
            queue,
            &self.scaled_emissive_scene,
            &self.emissive_view,
            &RenderParams {
                base_color: Color::TRANSPARENT,
                width: half_w,
                height: half_h,
                antialiasing_method: AaConfig::Area,
            },
        )?;

        // 3. Separable Gaussian bloom + additive composite to target_view
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("kraftwerk_bloom_composite_encoder"),
        });
        self.bloom.encode(
            device,
            &mut encoder,
            &self.base_view,
            &self.emissive_view,
            target_view,
            target_format,
        );
        queue.submit(Some(encoder.finish()));

        Ok(())
    }

    /// Renders `base_scene` + bloomed `emissive_scene` into an internal offscreen texture
    /// without CPU readback (ideal for GPU-synchronized `perf_bench` benchmarking).
    pub fn render_offscreen_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
        base_scene: &vello::Scene,
        emissive_scene: &vello::Scene,
    ) -> Result<(), RenderError> {
        let w = width.max(1);
        let h = height.max(1);
        let need_alloc = !matches!(&self.offscreen_tex, Some((ow, oh, _, _)) if *ow == w && *oh == h);
        if need_alloc {
            let (tex, view) = create_offscreen_readback_target(device, w, h);
            self.offscreen_tex = Some((w, h, tex, view));
        }

        // Borrow view cleanly via temporary clone? TextureView doesn't own the borrow issue if we clone TextureView?
        // Actually create_view is cheap, or split out offscreen_tex before calling render_to_view.
        let (_, _, tex, view) = self.offscreen_tex.take().expect("offscreen target allocated");
        let res = self.render_to_view(
            device,
            queue,
            &view,
            wgpu::TextureFormat::Rgba8Unorm,
            w,
            h,
            base_scene,
            emissive_scene,
        );
        self.offscreen_tex = Some((w, h, tex, view));
        res
    }

    /// Renders `base_scene` + bloomed `emissive_scene` offscreen and writes an RGBA8 PNG file.
    #[allow(clippy::too_many_arguments)]
    pub fn render_offscreen_png(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
        base_scene: &vello::Scene,
        emissive_scene: &vello::Scene,
        out_path: &Path,
    ) -> Result<(), RenderError> {
        self.render_offscreen_png_with_bloom(
            device,
            queue,
            width,
            height,
            base_scene,
            emissive_scene,
            self.bloom_intensity,
            out_path,
        )
    }

    /// Renders `base_scene` + bloomed `emissive_scene` offscreen with an explicit `bloom_intensity`
    /// and writes an RGBA8 PNG file.
    #[allow(clippy::too_many_arguments)]
    pub fn render_offscreen_png_with_bloom(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
        base_scene: &vello::Scene,
        emissive_scene: &vello::Scene,
        bloom_intensity: f32,
        out_path: &Path,
    ) -> Result<(), RenderError> {
        let w = width.max(1);
        let h = height.max(1);
        self.set_bloom_intensity(bloom_intensity);
        self.render_offscreen_frame(device, queue, w, h, base_scene, emissive_scene)?;

        let (_, _, tex, _) = self.offscreen_tex.as_ref().expect("offscreen target exists");
        let bytes_per_pixel = 4u32;
        let unpadded_bpr = w * bytes_per_pixel;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bpr = unpadded_bpr.div_ceil(align) * align;
        let buffer_size = (padded_bpr as u64) * (h as u64);

        let readback_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("kraftwerk_png_readback"),
            size: buffer_size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("kraftwerk_png_copy_encoder"),
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback_buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bpr),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        queue.submit(Some(encoder.finish()));

        let slice = readback_buf.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
        rx.recv()
            .map_err(|e| RenderError::BufferMap(e.to_string()))?
            .map_err(|e| RenderError::BufferMap(format!("{e:?}")))?;

        let mapped = slice
            .get_mapped_range()
            .map_err(|e| RenderError::BufferMap(format!("{e:?}")))?;
        let mut pixels = Vec::with_capacity((w * h * 4) as usize);
        for row in 0..h {
            let start = (row * padded_bpr) as usize;
            let end = start + (unpadded_bpr as usize);
            pixels.extend_from_slice(&mapped[start..end]);
        }
        drop(mapped);
        readback_buf.unmap();

        if let Some(parent) = out_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let file = File::create(out_path)?;
        let bw = BufWriter::new(file);
        let mut encoder = png::Encoder::new(bw, w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|e| RenderError::Png(e.to_string()))?;
        writer
            .write_image_data(&pixels)
            .map_err(|e| RenderError::Png(e.to_string()))?;

        Ok(())
    }
}

fn create_vello_target(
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
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    (tex, view)
}

fn create_offscreen_readback_target(
    device: &wgpu::Device,
    width: u32,
    height: u32,
) -> (wgpu::Texture, wgpu::TextureView) {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("kraftwerk_offscreen_output"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    (tex, view)
}
