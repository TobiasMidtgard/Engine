//! Lamp glare: the halo the eye scatters round a small bright light (`shaders/lamp_glare.wgsl`).
//!
//! The view's point lights are ranked by the light each sends to the eye (its luminous
//! intensity over the distance squared, pre-exposed: so lamps at night glare and the same lamps
//! by day don't), and the brightest [`MAX_GLARE_LAMPS`] get a halo of the eye's glare point
//! spread function, sized to where it falls below what shows. It is drawn into the HDR image
//! after anti-aliasing and motion blur and before bloom: its history stays free of it and
//! exposure metering doesn't see it. `RenderSettings::lamp_glare` scales it (0: off).

use bytemuck::{Pod, Zeroable};
use engine_core::prelude::*;

use crate::features::GpuShared;
use crate::frame::{GpuPointLight, ViewData};
use crate::renderer::layout_entry;
use crate::targets::Targets;

/// Lamps given a halo at most.
pub const MAX_GLARE_LAMPS: usize = 32;

/// Pre-exposed luminance at which a halo stops showing: its quad reaches out to there.
const GLARE_FLOOR: f32 = 3e-3;

/// Widest halo, degrees from the lamp.
const MAX_REACH_DEG: f32 = 30.0;

/// Halos narrower than this (degrees) are left out.
const MIN_REACH_DEG: f32 = 0.4;

/// Widest source the halo spreads over, meters (a large fire's flames).
const MAX_SOURCE_RADIUS_M: f32 = 8.0;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable, Default, PartialEq)]
pub struct GlareLamp {
    /// NDC x y, the reverse-Z depth a surface must be under for the lamp to show, the halo's
    /// reach (tan of its angle).
    pub at: [f32; 4],
    /// Illuminance at the eye times the setting, pre-exposed; the source's angular radius in
    /// degrees.
    pub light: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct GlareUniform {
    view: [f32; 4],
    lamps: [GlareLamp; MAX_GLARE_LAMPS],
}

/// Of the luminance a halo has at `theta` degrees per unit of illuminance (Spencer et al.
/// 1995, the halo of the eye's glare point spread function; `fs_glare`).
pub fn glare_psf(theta_deg: f32) -> f32 {
    let t = theta_deg + 0.02;
    0.478 * 20.91 / (t * t * t) + 0.138 * 72.37 / (t * t)
}

/// How far from a lamp (degrees) a halo of pre-exposed illuminance `e` (times the setting)
/// stays above [`GLARE_FLOOR`].
fn reach_deg(e: f32) -> f32 {
    // Solve e P(θ) = floor; the 1/θ² term dominates past a degree, the 1/θ³ one within.
    let mut theta = (e * 0.138 * 72.37 / GLARE_FLOOR).sqrt();
    for _ in 0..4 {
        let p = glare_psf(theta) * e;
        if p <= GLARE_FLOOR {
            break;
        }
        theta *= (p / GLARE_FLOOR).sqrt();
    }
    theta.min(MAX_REACH_DEG)
}

fn luminance(c: Vec3) -> f32 {
    c.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}

/// The halos for the view's lamps, brightest first (empty with the setting at 0, in an
/// orthographic view or a mirror's).
///
/// `seen`: how much of each of the first lights the eye sees past smoke (`ViewData::lamp_seen`;
/// lights past its end are seen whole): a halo dims with it.
pub fn glare_lamps(
    lights: &[GpuPointLight],
    seen: &[f32],
    view_proj: Mat4,
    exposure: f32,
    near: f32,
    strength: f32,
) -> Vec<GlareLamp> {
    if strength <= 0.0 || !exposure.is_finite() {
        return Vec::new();
    }
    let mut out: Vec<(f32, GlareLamp)> = lights
        .iter()
        .enumerate()
        .filter_map(|(i, l)| {
            let rel = Vec3::new(
                l.position_range[0],
                l.position_range[1],
                l.position_range[2],
            );
            let d = rel.length();
            if d < near.max(0.05) * 2.0 {
                return None;
            }
            let clip = view_proj * rel.extend(1.0);
            if clip.w <= near {
                return None;
            }
            let ndc = clip.truncate() / clip.w;
            if ndc.x.abs() > 1.2 || ndc.y.abs() > 1.2 {
                return None;
            }
            // The light it sends to the eye: candela times color over the distance squared.
            let e = Vec3::new(l.color_radius[0], l.color_radius[1], l.color_radius[2])
                * (exposure * strength / (d * d))
                * seen.get(i).copied().unwrap_or(1.0).clamp(0.0, 1.0);
            let lum = luminance(e);
            if !lum.is_finite() || lum <= 0.0 {
                return None;
            }
            let reach = reach_deg(lum);
            if reach < MIN_REACH_DEG {
                return None;
            }
            // A surface must be farther than a point a little in front of the lamp (its glass,
            // the wick it stands on, a bracket round it don't hide it).
            let slack = (0.12 + 0.02 * d).min(d * 0.5);
            let front = view_proj * (rel * (1.0 - slack / d)).extend(1.0);
            let limit = front.z / front.w;
            // The halo is flat across the source: a lantern's glass, or a fire's flames (a fire's
            // light carries half their width, up to 4 m). Capped at a lantern's size, a fire's
            // halo was a lantern's: a bright ball over the flames.
            let radius = (l.color_radius[3].abs().clamp(0.005, MAX_SOURCE_RADIUS_M) / d)
                .atan()
                .to_degrees();
            Some((
                lum * reach,
                GlareLamp {
                    at: [ndc.x, ndc.y, limit, reach.to_radians().tan()],
                    light: [e.x, e.y, e.z, radius],
                },
            ))
        })
        .collect();
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.truncate(MAX_GLARE_LAMPS);
    out.into_iter().map(|(_, g)| g).collect()
}

pub(crate) struct LampGlarePass {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    params: wgpu::Buffer,
    group: Option<(wgpu::TextureView, wgpu::BindGroup)>,
}

impl LampGlarePass {
    pub fn new(shared: &GpuShared) -> Self {
        use wgpu::ShaderStages as S;
        let layout = shared.bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lamp glare"),
            entries: &[
                layout_entry(
                    0,
                    S::VERTEX_FRAGMENT,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                layout_entry(
                    1,
                    S::VERTEX,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
            ],
        });
        let module = shared.shader("lamp glare", include_str!("shaders/lamp_glare.wgsl"), false);
        let pipeline_layout = shared.pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("lamp glare"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let add = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        let pipeline = shared.render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("lamp glare"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_glare"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_glare"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: shared.formats.hdr,
                    blend: Some(wgpu::BlendState {
                        color: add,
                        alpha: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::Zero,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let params = shared.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lamp glare params"),
            size: std::mem::size_of::<GlareUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            layout,
            pipeline,
            params,
            group: None,
        }
    }

    /// Draw the halos of `lamps` into the image bloom and tonemapping read.
    pub fn encode(
        &mut self,
        shared: &GpuShared,
        targets: &Targets,
        encoder: &mut wgpu::CommandEncoder,
        view: &ViewData,
        lamps: &[GlareLamp],
    ) {
        if lamps.is_empty() || view.fov_y <= 0.0 {
            return;
        }
        let mut u = GlareUniform {
            view: [
                targets.width as f32 / targets.height.max(1) as f32,
                (view.fov_y * 0.5).tan(),
                targets.width as f32,
                targets.height as f32,
            ],
            lamps: [GlareLamp::default(); MAX_GLARE_LAMPS],
        };
        let n = lamps.len().min(MAX_GLARE_LAMPS);
        u.lamps[..n].copy_from_slice(&lamps[..n]);
        shared
            .queue
            .write_buffer(&self.params, 0, bytemuck::bytes_of(&u));
        // The depth view changes when the targets are made again (a resize).
        let depth = &targets.depth.view;
        if self.group.as_ref().is_none_or(|(v, _)| v != depth) {
            let group = shared.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("lamp glare"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.params.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(depth),
                    },
                ],
            });
            self.group = Some((depth.clone(), group));
        }
        let group = &self.group.as_ref().expect("lamp glare group").1;
        let mut pass =
            crate::renderer::fullscreen_pass(encoder, "lamp glare", &targets.post().view, false);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..6, 0..n as u32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lamp(at: Vec3, lm: f32) -> GpuPointLight {
        let cd = lm / (4.0 * std::f32::consts::PI);
        GpuPointLight {
            position_range: [at.x, at.y, at.z, 10.0],
            color_radius: [cd, cd * 0.6, cd * 0.3, 0.03],
        }
    }

    /// Looking down -Z from the origin.
    fn view_proj() -> Mat4 {
        crate::frame::perspective_infinite_reverse(65f32.to_radians(), 16.0 / 9.0, 0.1)
    }

    /// The halo spreads as the light reaching the eye grows, and stops at the widest.
    #[test]
    fn brighter_lamps_reach_farther() {
        let a = reach_deg(0.01);
        let b = reach_deg(0.1);
        assert!(b > a * 2.0, "{a} -> {b}");
        assert!(glare_psf(a) * 0.01 <= GLARE_FLOOR * 1.01);
        assert_eq!(reach_deg(1e9), MAX_REACH_DEG);
    }

    /// A lantern glares at night and not by day; one behind the camera not at all.
    #[test]
    fn lanterns_glare_at_night_only() {
        let lights = [
            lamp(Vec3::new(1.0, 0.5, -10.0), 600.0),
            lamp(Vec3::new(0.0, 0.0, 10.0), 600.0),
        ];
        // Night: the eye opened up so moonlit ground (0.02 cd/m²) shows dark gray.
        let night = glare_lamps(&lights, &[], view_proj(), 5.0, 0.1, 0.04);
        assert_eq!(night.len(), 1, "only the lamp in front");
        assert!(night[0].at[3] > 2f32.to_radians().tan(), "{:?}", night[0]);
        // Noon: exposure about 1/20000 of that.
        assert!(glare_lamps(&lights, &[], view_proj(), 2.5e-4, 0.1, 0.04).is_empty());
        assert!(glare_lamps(&lights, &[], view_proj(), 5.0, 0.1, 0.0).is_empty());
    }

    /// A fire's halo spreads over its flames: with the same light at the eye, a light 2 m across
    /// has a core about as wide as it looks and far dimmer than a lantern's, not a lantern's ball.
    #[test]
    fn a_fires_glare_spreads_over_its_flames() {
        let mut fire = lamp(Vec3::new(1.0, 0.5, -30.0), 20_000.0);
        let lantern = glare_lamps(&[fire], &[], view_proj(), 5.0, 0.1, 0.04);
        fire.color_radius[3] = 2.0;
        let flames = glare_lamps(&[fire], &[], view_proj(), 5.0, 0.1, 0.04);
        assert_eq!((lantern.len(), flames.len()), (1, 1));
        let core = flames[0].light[3];
        let wide = (2.0f32 / 30.0).atan().to_degrees();
        assert!(
            (core - wide).abs() < 0.05,
            "core {core} deg, flames {wide} deg"
        );
        let peak = |g: &GlareLamp| g.light[0] * glare_psf(g.light[3]);
        assert!(
            peak(&flames[0]) < peak(&lantern[0]) * 0.05,
            "{flames:?} {lantern:?}"
        );
    }

    /// A lamp behind thick smoke has no halo, one behind thin smoke a fainter one: the halo is
    /// the eye scattering the light that reaches it.
    #[test]
    fn smoke_dims_a_lamps_glare() {
        let lights = [lamp(Vec3::new(1.0, 0.5, -10.0), 600.0)];
        let clear = glare_lamps(&lights, &[], view_proj(), 5.0, 0.1, 0.04);
        let thin = glare_lamps(&lights, &[0.3], view_proj(), 5.0, 0.1, 0.04);
        assert_eq!((clear.len(), thin.len()), (1, 1));
        assert!(
            thin[0].light[0] < clear[0].light[0] * 0.31,
            "{thin:?} {clear:?}"
        );
        assert!(glare_lamps(&lights, &[0.0], view_proj(), 5.0, 0.1, 0.04).is_empty());
    }
}
