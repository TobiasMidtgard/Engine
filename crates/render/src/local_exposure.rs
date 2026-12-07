//! Local exposure: a window or a doorway onto daylight held back, a dark corner lifted, as
//! the eye and a photographer's exposure blending do, without the halos a blurred image would
//! leave round the window's edge. The tonemap (`fs_tonemap` in post.wgsl) reads a bilateral
//! grid of the image's log luminance (Chen, Paris and Durand 2007; Unreal's local exposure):
//! the mean log luminance near each pixel among pixels about as bright as it is. That mean
//! is pulled toward the exposure's middle gray by `RenderSettings::local_exposure_highlights`
//! beyond HIGHLIGHT_KNEE stops over it and `local_exposure_shadows` beyond SHADOW_KNEE stops
//! under it, and the pixel's own detail is kept.
//!
//! The grid is CELL_PX pixels a cell across and BINS bins of log luminance deep (a 2560x1440
//! image: 40 x 23 x 32), built and blurred by two small compute passes before the tonemap.

use crate::features::GpuShared;
use crate::renderer::layout_entry;
use bytemuck::{Pod, Zeroable};

/// A grid cell's side, pixels.
pub const CELL_PX: u32 = 64;
/// Bins of log2 luminance.
pub const BINS: u32 = 32;
/// The lowest log2 luminance the grid holds (pre-exposed), and its bins per stop: from 15
/// stops under the middle gray to 7 over.
pub const LOG_MIN: f32 = -18.5;
pub const BINS_PER_STOP: f32 = BINS as f32 / 22.0;
/// The middle gray's log2 in the pre-exposed image: the exposure maps the scene's average
/// luminance L to L / (1.2 * 2^EV100) with EV100 = log2(8 L) (`frame::ev100_to_exposure`).
pub const MIDDLE_LOG2: f32 = -3.263;
/// Stops over the middle gray a bright part keeps as it is (a sky outdoors), and stops under
/// it a dark one does (a shadow outdoors).
pub const HIGHLIGHT_KNEE: f32 = 2.0;
pub const SHADOW_KNEE: f32 = 1.0;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct GridParams {
    range: [f32; 4],
    size: [u32; 4],
}

/// The grid and its passes, made for one size of the HDR image.
pub struct LocalExposure {
    build: wgpu::ComputePipeline,
    blur: wgpu::ComputePipeline,
    build_group: wgpu::BindGroup,
    blur_group: wgpu::BindGroup,
    #[allow(dead_code)] // kept alive with the bind groups
    params: wgpu::Buffer,
    #[allow(dead_code)]
    raw: wgpu::Texture,
    #[allow(dead_code)]
    blurred: wgpu::Texture,
    view: wgpu::TextureView,
    size: [u32; 3],
    /// The image's uv to the grid's (the grid's cells overhang the image's right and bottom).
    uv_scale: [f32; 2],
}

impl LocalExposure {
    /// For the pre-exposed HDR image `hdr`, `width` x `height` pixels.
    pub fn new(shared: &GpuShared, hdr: &wgpu::TextureView, width: u32, height: u32) -> Self {
        use wgpu::ShaderStages as S;
        let device = &shared.device;
        let size = [
            width.div_ceil(CELL_PX).max(1),
            height.div_ceil(CELL_PX).max(1),
            BINS,
        ];
        let grid = |label: &str| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: size[2],
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D3,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
        };
        let raw = grid("local exposure grid");
        let blurred = grid("local exposure grid blurred");
        let raw_view = raw.create_view(&Default::default());
        let view = blurred.create_view(&Default::default());
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("local exposure params"),
            size: std::mem::size_of::<GridParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        shared.queue.write_buffer(
            &params,
            0,
            bytemuck::bytes_of(&GridParams {
                range: [LOG_MIN, BINS_PER_STOP, width as f32, height as f32],
                size: [size[0], size[1], size[2], CELL_PX],
            }),
        );
        let storage = |binding| {
            layout_entry(
                binding,
                S::COMPUTE,
                wgpu::BindingType::StorageTexture {
                    access: wgpu::StorageTextureAccess::WriteOnly,
                    format: wgpu::TextureFormat::Rgba16Float,
                    view_dimension: wgpu::TextureViewDimension::D3,
                },
            )
        };
        let uniform = layout_entry(
            1,
            S::COMPUTE,
            wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
        );
        let texture = |binding, dimension| {
            layout_entry(
                binding,
                S::COMPUTE,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: dimension,
                    multisampled: false,
                },
            )
        };
        let build_layout = shared.bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("local exposure build"),
            entries: &[
                texture(0, wgpu::TextureViewDimension::D2),
                uniform,
                storage(2),
            ],
        });
        let blur_layout = shared.bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("local exposure blur"),
            entries: &[
                uniform,
                texture(3, wgpu::TextureViewDimension::D3),
                storage(4),
            ],
        });
        let module = shared.shader(
            "local exposure",
            include_str!("shaders/local_exposure.wgsl"),
            false,
        );
        let pipeline = |label: &str, layout: &wgpu::BindGroupLayout, entry: &str| {
            let pipeline_layout = shared.pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[Some(layout)],
                immediate_size: 0,
            });
            shared.compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let build = pipeline("local exposure build", &build_layout, "cs_build");
        let blur = pipeline("local exposure blur", &blur_layout, "cs_blur");
        let build_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("local exposure build"),
            layout: &build_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(hdr),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&raw_view),
                },
            ],
        });
        let blur_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("local exposure blur"),
            layout: &blur_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&raw_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
            ],
        });
        Self {
            build,
            blur,
            build_group,
            blur_group,
            params,
            raw,
            blurred,
            view,
            size,
            uv_scale: [
                width as f32 / (size[0] * CELL_PX) as f32,
                height as f32 / (size[1] * CELL_PX) as f32,
            ],
        }
    }

    /// What the tonemap needs (`PostParams::local*` in post.wgsl): the scales and their
    /// knees; uv to grid scale and log luminance to grid depth; the middle gray and 1 when
    /// on.
    pub fn uniform(&self, settings: &crate::settings::RenderSettings) -> [[f32; 4]; 3] {
        let [highlights, shadows] = scales(settings);
        let on = Self::on(settings);
        let z_scale = BINS_PER_STOP / BINS as f32;
        [
            [highlights, shadows, HIGHLIGHT_KNEE, SHADOW_KNEE],
            [
                self.uv_scale[0],
                self.uv_scale[1],
                -LOG_MIN * z_scale,
                z_scale,
            ],
            [MIDDLE_LOG2, if on { 1.0 } else { 0.0 }, 0.0, 0.0],
        ]
    }

    /// Whether the tonemap reads the grid, so it is worth building this frame.
    pub fn on(settings: &crate::settings::RenderSettings) -> bool {
        let [h, s] = scales(settings);
        h < 1.0 || s < 1.0
    }

    /// The blurred grid the tonemap reads.
    pub fn view(&self) -> &wgpu::TextureView {
        &self.view
    }

    /// Build and blur the grid from this frame's HDR image.
    pub fn encode(&self, encoder: &mut wgpu::CommandEncoder) {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("local exposure"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.build);
        pass.set_bind_group(0, &self.build_group, &[]);
        pass.dispatch_workgroups(self.size[0], self.size[1], 1);
        pass.set_pipeline(&self.blur);
        pass.set_bind_group(0, &self.blur_group, &[]);
        pass.dispatch_workgroups(
            self.size[0].div_ceil(4),
            self.size[1].div_ceil(4),
            self.size[2].div_ceil(4),
        );
    }
}

/// The highlights' and shadows' contrast scales the tonemap applies (1 leaves them as they
/// are): none with no tonemapper, whose picture shows the scene's values as they are.
pub fn scales(settings: &crate::settings::RenderSettings) -> [f32; 2] {
    if settings.tonemapper == crate::settings::Tonemapper::None {
        return [1.0, 1.0];
    }
    [
        settings.local_exposure_highlights.clamp(0.0, 1.0),
        settings.local_exposure_shadows.clamp(0.0, 1.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The grid holds the middle gray well inside its range, and a 1440p image in 40 x 23
    /// cells.
    #[test]
    fn the_grid_spans_the_image_and_the_middle_gray() {
        let top = LOG_MIN + BINS as f32 / BINS_PER_STOP;
        assert!(MIDDLE_LOG2 - LOG_MIN > 12.0 && top - MIDDLE_LOG2 > 6.0);
        assert_eq!(
            (2560u32.div_ceil(CELL_PX), 1440u32.div_ceil(CELL_PX)),
            (40, 23)
        );
        // The exposure's middle gray: an average scene luminance L pre-exposed.
        let l = 37.0f32;
        let ev100 = (l * 8.0).log2();
        let pre = l * crate::frame::ev100_to_exposure(ev100);
        assert!((pre.log2() - MIDDLE_LOG2).abs() < 1e-3, "{}", pre.log2());
    }
}
