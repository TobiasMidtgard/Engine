//! Rain streaks, snowflakes, splashes and lightning bolts (transparent phase). Particles are
//! generated in the vertex shader from the instance index, so heavy rain costs no CPU time.

use bytemuck::{Pod, Zeroable};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_render::{
    FrameContext, GpuShared, GrowBuffer, RenderFeature, RenderPhase, RenderSettings, ViewData, wgpu,
};
use engine_world::{PrecipitationKind, WeatherState};
use serde_json::json;

use super::PrecipitationSettings;
use crate::lightning::ActiveBolts;

/// Fall speed factors of the three drop sizes.
const RAIN_SPEEDS: [f32; 3] = [0.8, 1.0, 1.25];
const SNOW_SPEEDS: [f32; 3] = [0.7, 1.0, 1.35];
/// Luminance of a lightning channel at full brightness, cd/m².
const BOLT_LUMINANCE: f32 = 6.0e7;
const BOLT_COLOR: [f32; 3] = [0.85, 0.88, 1.0];

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Default)]
struct PrecipUniform {
    area: [f32; 4],
    wrap: [[f32; 4]; 3],
    velocity: [f32; 4],
    look: [f32; 4],
    splash: [f32; 4],
    bolt: [f32; 4],
    sheet: [f32; 4],
    sheet_fall: [f32; 4],
    drip: [f32; 4],
    falls: [f32; 4],
    flash: [f32; 4],
    flash_to: [f32; 4],
}

/// Sides of a ring of rain sheets (`SHEET_PANELS` in the shader).
const SHEET_PANELS: u32 = 16;
/// The innermost ring's radius, m: where the box of drops thins out.
const SHEET_FIRST_M: f32 = 13.0;
/// How much a gust front thickens the rain it herds (1 = twice the rain at its crest).
const GUST_CURTAINS: f32 = 0.8;
/// Strings of run-off per spot of a roof's edge and drops in the air per string
/// (`DRIP_STRINGS`, `DRIP_DROPS` in the shader).
const DRIP_STRINGS: u32 = 2;
const DRIP_DROPS: u32 = 4;
/// Side of the cells a roof's edge is looked for in, m: about one dripping spot a meter of edge.
const DRIP_CELL_M: f32 = 0.5;
/// How far around the camera roofs' edges run, m.
const DRIP_REACH_M: f32 = 18.0;
/// Pieces a stream off a high edge is drawn in (`FALL_PIECES` in the shader).
const FALL_PIECES: u32 = 8;
/// Side of the cells a high edge is looked for in, m, and how far around the camera (the
/// renderer's top-down height map reaches 128 m).
const FALL_CELL_M: f32 = 3.0;
const FALL_REACH_M: f32 = 120.0;
/// The least an edge stands over what lies under it for a stream to fall from it, m: a
/// quarry's bench or a town wall, not a cottage's eaves.
const FALL_MIN_M: f32 = 4.5;
/// A camera-relative water level that is under everything: no open water near.
pub(crate) const NO_WATER: f32 = -1.0e6;

/// How hard the roofs' edges run, 0..1, from the rain falling now (`rain`, 0..1) and how wet
/// everything still is (`wetness`, 0..1): a roof goes on dripping a while after the rain.
pub(crate) fn run_off(rain: f32, wetness: f32) -> f32 {
    rain.max(0.3 * ((wetness - 0.35) / 0.65).clamp(0.0, 1.0))
        .clamp(0.0, 1.0)
}

/// How hard the streams off high edges run, 0..1, from the rain falling now (`rain`, 0..1) and
/// how wet everything still is: they need real rain to gather (a drizzle only drips), swell
/// with it, and dwindle to a trickle for a while after.
pub(crate) fn falls_run(rain: f32, wetness: f32) -> f32 {
    let raining = ((rain - 0.2) / 0.5).clamp(0.0, 1.0);
    raining
        .max(0.18 * ((wetness - 0.6) / 0.4).clamp(0.0, 1.0))
        .clamp(0.0, 1.0)
}

/// The level of open water around `origin` (the camera) relative to it, m, or [`NO_WATER`]:
/// the highest surface found at the camera and a few points around it. Open water isn't in
/// the renderer's top-down map of the highest surfaces, so without this splashes and run-off
/// land on a canal's bed.
pub(crate) fn water_level(world: &World, origin: DVec3) -> f32 {
    let Some(water) = world.get_resource::<engine_world::Water>() else {
        return NO_WATER;
    };
    let mut level = f64::NEG_INFINITY;
    for (dx, dz) in [
        (0.0, 0.0),
        (9.0, 0.0),
        (-9.0, 0.0),
        (0.0, 9.0),
        (0.0, -9.0),
        (25.0, 25.0),
        (-25.0, 25.0),
        (25.0, -25.0),
        (-25.0, -25.0),
    ] {
        if let Some(sample) = water.sample(origin + DVec3::new(dx, 0.0, dz)) {
            level = level.max(sample.surface_height);
        }
    }
    if level.is_finite() {
        ((level - origin.y) as f32).max(NO_WATER)
    } else {
        NO_WATER
    }
}

struct Gpu {
    uniform: wgpu::Buffer,
    segments: GrowBuffer,
    layout: wgpu::BindGroupLayout,
    group: wgpu::BindGroup,
    rain: wgpu::RenderPipeline,
    snow: wgpu::RenderPipeline,
    splash: wgpu::RenderPipeline,
    bolt: wgpu::RenderPipeline,
    sheet: wgpu::RenderPipeline,
    drip: wgpu::RenderPipeline,
    drip_splash: wgpu::RenderPipeline,
    fall: wgpu::RenderPipeline,
    fall_foot: wgpu::RenderPipeline,
}

/// The rain/snow/lightning [`RenderFeature`].
#[derive(Default)]
pub struct PrecipitationFeature {
    gpu: Option<Gpu>,
    time: f64,
    drops: u32,
    flakes: u32,
    splashes: u32,
    segments: u32,
    /// Rings of rain sheets drawn past the box of drops.
    rings: u32,
    /// Spots looked at for a roof's edge (a square of cells around the camera).
    drip_sites: u32,
    /// Spots looked at for a high edge that a stream falls from.
    fall_sites: u32,
}

fn bind_group(
    device: &wgpu::Device,
    g_layout: &wgpu::BindGroupLayout,
    uniform: &wgpu::Buffer,
    segments: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("precipitation"),
        layout: g_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: segments.as_entire_binding(),
            },
        ],
    })
}

/// `(offset − camera)` wrapped into `[0, box)` on each axis, in f64 so it never loses
/// precision far from the origin or after hours of falling.
fn wrapped(offset: DVec3, camera: DVec3, size: Vec3) -> [f32; 3] {
    let d = offset - camera;
    [
        d.x.rem_euclid(size.x as f64) as f32,
        d.y.rem_euclid(size.y as f64) as f32,
        d.z.rem_euclid(size.z as f64) as f32,
    ]
}

impl RenderFeature for PrecipitationFeature {
    fn name(&self) -> &str {
        "weather precipitation"
    }

    fn order(&self) -> i32 {
        20
    }

    fn init(&mut self, gpu: &GpuShared) {
        let device = &gpu.device;
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("precipitation"),
            size: std::mem::size_of::<PrecipUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let segments = GrowBuffer::new(
            device,
            "lightning segments",
            wgpu::BufferUsages::STORAGE,
            4096,
        );
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("precipitation"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let group = bind_group(device, &layout, &uniform, &segments.buffer);
        let shader = gpu.shader(
            "precipitation",
            &super::shader_source(
                "precipitation.wgsl",
                include_str!("../shaders/precipitation.wgsl"),
            ),
            true,
        );
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("precipitation"),
            bind_group_layouts: &[Some(&gpu.frame_layout), Some(&layout)],
            immediate_size: 0,
        });
        let over = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        };
        let additive = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: over.alpha,
        };
        let pipeline = |label: &str, vs: &str, fs: &str, blend: wgpu::BlendState| {
            super::clouds::fullscreen_pipeline(
                gpu,
                label,
                &pipeline_layout,
                &shader,
                vs,
                fs,
                &[Some(wgpu::ColorTargetState {
                    format: gpu.formats.hdr,
                    blend: Some(blend),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                Some(gpu.depth_state(false)),
            )
        };
        self.gpu = Some(Gpu {
            rain: pipeline("rain", "vs_rain", "fs_rain", over),
            snow: pipeline("snow", "vs_snow", "fs_snow", over),
            splash: pipeline("splashes", "vs_splash", "fs_splash", over),
            bolt: pipeline("lightning", "vs_bolt", "fs_bolt", additive),
            sheet: pipeline("rain sheets", "vs_sheet", "fs_sheet", over),
            drip: pipeline("roof run-off", "vs_drip", "fs_rain", over),
            drip_splash: pipeline("run-off splashes", "vs_drip_splash", "fs_splash", over),
            fall: pipeline("streams off ledges", "vs_fall", "fs_fall", over),
            fall_foot: pipeline("stream feet", "vs_fall_foot", "fs_fall_foot", over),
            uniform,
            segments,
            layout,
            group,
        });
    }

    fn prepare(
        &mut self,
        world: &mut World,
        gpu: &GpuShared,
        view: &ViewData,
        _settings: &RenderSettings,
    ) {
        self.drops = 0;
        self.flakes = 0;
        self.splashes = 0;
        self.segments = 0;
        self.rings = 0;
        self.drip_sites = 0;
        self.fall_sites = 0;
        let settings = world
            .get_resource::<PrecipitationSettings>()
            .copied()
            .unwrap_or_default();
        let Some(state) = world.get_resource::<WeatherState>() else {
            return;
        };
        if !settings.enabled || self.gpu.is_none() {
            return;
        }
        self.time += view.delta.max(0.0) as f64;
        let t = self.time;
        let mm = state.precipitation_mm_h.max(0.0);
        let (rain_share, snow_share) = match state.precipitation_kind {
            PrecipitationKind::None => (0.0, 0.0),
            PrecipitationKind::Rain | PrecipitationKind::Hail => (1.0, 0.0),
            PrecipitationKind::Snow => (0.0, 1.0),
            PrecipitationKind::Sleet => (0.6, 0.6),
        };
        let rain = (1.0 - (-mm / 8.0).exp()) * rain_share;
        let snow = (1.0 - (-mm / 1.5).exp()) * snow_share;
        let drops = (settings.max_drops as f32 * rain) as u32;
        let flakes = (settings.max_flakes as f32 * snow) as u32;
        let splashes = (settings.max_splashes as f32 * rain) as u32;

        // Rain falls faster than snow; both drift with the wind.
        let snowing = flakes > drops;
        let fall = if snowing { 1.1 } else { 6.0 + 3.0 * rain };
        let speeds = if snowing { SNOW_SPEEDS } else { RAIN_SPEEDS };
        let wind = state.wind;
        // Snow is drawn densely close to the eye (flakes far off are too small to see).
        let area = settings.area_m.clamp(8.0, 120.0) * if snowing { 0.45 } else { 1.0 };
        let size = Vec3::new(area, area * 0.6, area);
        let mut wrap = [[0.0f32; 4]; 3];
        for (k, s) in speeds.iter().enumerate() {
            let offset = DVec3::new(wind.x as f64, -(fall * s) as f64, wind.z as f64) * t;
            let w = wrapped(offset, view.origin, size);
            wrap[k] = [w[0], w[1], w[2], *s];
        }

        // Lightning channels, camera-relative.
        let mut segs: Vec<[f32; 4]> = Vec::new();
        if settings.bolts
            && let Some(bolts) = world.get_resource::<ActiveBolts>()
        {
            for bolt in bolts.bolts.iter().filter(|b| b.ground) {
                let b = bolt.brightness();
                if b < 0.01 {
                    continue;
                }
                for s in &bolt.segments {
                    let a = (s.a - view.origin).as_vec3();
                    let e = (s.b - view.origin).as_vec3();
                    segs.push([a.x, a.y, a.z, s.width]);
                    segs.push([e.x, e.y, e.z, b]);
                    segs.push([s.brightness, 0.0, 0.0, 0.0]);
                }
            }
        }
        // The brightest flash's channel, for the rain it lights.
        let (flash, flash_to) = world
            .get_resource::<ActiveBolts>()
            .and_then(|b| {
                b.bolts
                    .iter()
                    .map(|bolt| (bolt.channel, bolt.brightness()))
                    .max_by(|a, b| a.1.total_cmp(&b.1))
            })
            .filter(|(_, b)| *b > 0.01)
            .map_or(([0.0; 4], [0.0; 4]), |(channel, b)| {
                let from = (channel[0] - view.origin).as_vec3();
                let to = (channel[1] - view.origin).as_vec3();
                let candela = world
                    .get_resource::<crate::lightning::Lightning>()
                    .map_or(4.0e9, |l| l.flash_lumens)
                    / (4.0 * std::f32::consts::PI);
                (
                    [from.x, from.y, from.z, candela * b],
                    [to.x, to.y, to.z, 0.0],
                )
            });
        let cloud_base = state.cloud_base_m.max(150.0);
        // Past the drops the rain is sheets, and the roofs' edges run while they are wet.
        // `ENGINE_RAIN_SHEETS=off`: the rain as it was before the sheets, halos and run-off, for
        // measuring what they cost.
        static PLAIN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let plain = *PLAIN
            .get_or_init(|| std::env::var_os("ENGINE_RAIN_SHEETS").is_some_and(|v| v == "off"));
        let rings = if settings.sheets && !plain && !snowing && rain > 0.02 {
            settings.sheet_rings.min(8)
        } else {
            0
        };
        let wetness = world
            .get_resource::<engine_world::SurfaceLayers>()
            .map_or(0.0, |s| s.sample(view.origin).wetness);
        let run_off = if settings.run_off && !plain && snow_share == 0.0 {
            run_off(rain, wetness)
        } else {
            0.0
        };
        let drip_side = (2.0 * DRIP_REACH_M / DRIP_CELL_M).round() as u32;
        let falls = if settings.falls && !plain && snow_share == 0.0 {
            falls_run(rain, wetness)
        } else {
            0.0
        };
        let fall_side = (2.0 * FALL_REACH_M / FALL_CELL_M).round() as u32;

        let u = PrecipUniform {
            area: [size.x, size.y, size.z, settings.shutter_s.max(0.0)],
            wrap,
            velocity: [wind.x, -fall, wind.z, settings.drop_width_m.max(0.0002)],
            look: [0.32, 1.0, 0.3, (t % 3600.0) as f32],
            splash: [
                settings.splash_radius_m.clamp(2.0, 40.0),
                0.06,
                0.02,
                water_level(world, view.origin),
            ],
            bolt: [
                BOLT_COLOR[0] * BOLT_LUMINANCE,
                BOLT_COLOR[1] * BOLT_LUMINANCE,
                BOLT_COLOR[2] * BOLT_LUMINANCE,
                cloud_base,
            ],
            sheet: [
                0.5 * (0.35 + 0.65 * rain),
                // Rain's own haze is about 0.25 R^0.63 per km (Atlas 1953), a view of a mile
                // in a cloudburst; drawn stronger, as a downpour is remembered.
                0.0004 * mm.powf(0.63) * rain_share * settings.spray.max(0.0),
                SHEET_FIRST_M,
                fall * settings.shutter_s.max(0.0) * 1.5,
            ],
            sheet_fall: [
                ((fall as f64 * t) % 4096.0) as f32,
                GUST_CURTAINS,
                (rain * 1.5).min(1.0),
                (state.cloud_base_m as f64 - view.origin.y).max(30.0) as f32,
            ],
            drip: [run_off, DRIP_REACH_M, DRIP_CELL_M, rings as f32],
            falls: [falls, FALL_REACH_M, FALL_CELL_M, FALL_MIN_M],
            flash,
            flash_to,
        };
        let Some(g) = &mut self.gpu else { return };
        gpu.queue
            .write_buffer(&g.uniform, 0, bytemuck::bytes_of(&u));
        if !segs.is_empty()
            && g.segments
                .write(&gpu.device, &gpu.queue, bytemuck::cast_slice(&segs))
        {
            g.group = bind_group(&gpu.device, &g.layout, &g.uniform, &g.segments.buffer);
        }
        self.drops = drops;
        self.flakes = flakes;
        self.splashes = splashes;
        self.segments = (segs.len() / 3) as u32;
        self.rings = rings;
        self.drip_sites = if run_off > 0.02 {
            drip_side * drip_side
        } else {
            0
        };
        self.fall_sites = if falls > 0.02 {
            fall_side * fall_side
        } else {
            0
        };
    }

    fn draw(&self, phase: RenderPhase, pass: &mut wgpu::RenderPass<'_>, _ctx: &FrameContext) {
        if phase != RenderPhase::Transparent {
            return;
        }
        let Some(g) = &self.gpu else { return };
        pass.set_bind_group(1, &g.group, &[]);
        // Far to near: the sheets from the outermost ring in, then what falls close by.
        if self.rings > 0 {
            pass.set_pipeline(&g.sheet);
            for ring in (0..self.rings).rev() {
                pass.draw(0..SHEET_PANELS * 6, ring..ring + 1);
            }
            // The lamps' halos in the rainy air, over all of it.
            pass.draw(0..SHEET_PANELS * 6, self.rings..self.rings + 1);
        }
        // Streams off the ledges, and the spray they land in.
        if self.fall_sites > 0 {
            pass.set_pipeline(&g.fall_foot);
            pass.draw(0..6, 0..self.fall_sites);
            pass.set_pipeline(&g.fall);
            pass.draw(0..FALL_PIECES * 6, 0..self.fall_sites);
        }
        for (pipeline, count) in [
            (&g.bolt, self.segments),
            (&g.splash, self.splashes),
            (&g.drip_splash, self.drip_sites * DRIP_STRINGS),
            (&g.snow, self.flakes),
            (&g.drip, self.drip_sites * DRIP_STRINGS * DRIP_DROPS),
            (&g.rain, self.drops),
        ] {
            if count > 0 {
                pass.set_pipeline(pipeline);
                pass.draw(0..6, 0..count);
            }
        }
    }

    fn stats(&self) -> engine_render::FeatureStats {
        let drips = self.drip_sites * DRIP_STRINGS * (DRIP_DROPS + 1);
        let falls = self.fall_sites * 2;
        let instances = self.drops + self.flakes + self.splashes + self.segments + drips + falls;
        engine_render::FeatureStats {
            draw_calls: [self.drops, self.flakes, self.splashes, self.segments]
                .iter()
                .filter(|c| **c > 0)
                .count() as u32
                + self.rings
                + if drips > 0 { 2 } else { 0 }
                + if falls > 0 { 2 } else { 0 },
            instances: instances + self.rings,
            triangles: instances as u64 * 2
                + (self.rings * SHEET_PANELS) as u64 * 2
                + (self.fall_sites * (FALL_PIECES - 1)) as u64 * 2,
            culled: 0,
        }
    }

    fn describe(&self) -> serde_json::Value {
        json!({
            "drops": self.drops,
            "flakes": self.flakes,
            "splashes": self.splashes,
            "bolt_segments": self.segments,
            "sheet_rings": self.rings,
            "run_off_sites": self.drip_sites,
            "fall_sites": self.fall_sites,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roofs_run_in_the_rain_and_drip_on_while_they_are_wet() {
        assert_eq!(run_off(0.0, 0.0), 0.0);
        // A storm runs them hard, whatever the ground remembers.
        assert!(run_off(0.97, 0.2) > 0.9);
        // The rain is over and everything is still soaked: a slow drip.
        let after = run_off(0.0, 1.0);
        assert!(after > 0.2 && after < 0.4, "{after}");
        // Nearly dry again: nothing.
        assert_eq!(run_off(0.0, 0.3), 0.0);
    }

    #[test]
    fn streams_off_ledges_need_real_rain_and_trickle_on_after_it() {
        // A drizzle only drips from the lips (the run-off); nothing gathers into a stream.
        assert_eq!(falls_run(0.15, 0.3), 0.0);
        // Steady rain (5 mm/h is 0.57 here) runs them well, a downpour fully.
        let steady = falls_run(0.57, 0.8);
        assert!(steady > 0.6 && steady < 0.9, "{steady}");
        assert_eq!(falls_run(0.95, 1.0), 1.0);
        // After the rain, with everything soaked, a trickle; nearly dry, none.
        let after = falls_run(0.0, 1.0);
        assert!(after > 0.1 && after < 0.25, "{after}");
        assert_eq!(falls_run(0.0, 0.5), 0.0);
    }

    #[test]
    fn open_water_near_the_camera_gives_its_level() {
        struct Lake;
        impl engine_world::WaterQuery for Lake {
            fn sample(&self, p: DVec3) -> Option<engine_world::WaterSample> {
                // A canal east of x = 5, its surface at 2 m.
                (p.x > 5.0).then_some(engine_world::WaterSample {
                    surface_height: 2.0,
                    depth: 3.0,
                    velocity: Vec3::ZERO,
                    normal: Vec3::Y,
                })
            }
        }
        let mut world = World::new();
        assert_eq!(water_level(&world, DVec3::ZERO), NO_WATER);
        world.insert_resource(engine_world::Water(std::sync::Arc::new(Lake)));
        // Standing on a deck at 3.5 m beside it: the water lies 1.5 m below the eye.
        let level = water_level(&world, DVec3::new(0.0, 3.5, 0.0));
        assert!((level + 1.5).abs() < 1e-5, "{level}");
        // Far from any water.
        assert_eq!(water_level(&world, DVec3::new(-200.0, 3.5, 0.0)), NO_WATER);
    }
}
