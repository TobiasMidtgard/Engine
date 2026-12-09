//! The swash band on the GPU (`swash.wgsl`), stepped like [`crate::swash::SwashField`]: the
//! shallow-water equations over the beaches under the ripple grid, driven by the dispersive
//! surface's waves through a strip offshore. Writes four textures the water shader reads: the
//! water drawn over the sand, what the sand remembers, what breaking leaves (air, froth, silt)
//! and how the sheet moves (its flow, which carries the foam's pattern, and where two waves
//! are closing on each other).

use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use engine_core::math::DVec2;
use engine_render::features::GpuShared;

use crate::swash::{
    Lip, MAX_N, MAX_POURS, MAX_PUSHES, Strip, SurfFlow, SurfSpot, SwashBed, SwashLink, SwashReach,
    TILE, reach_block,
};

const SHADER: &str = include_str!("swash.wgsl");

/// Longest step the GPU takes on cells of `cell` m, seconds: Courant 0.4 for water at the
/// fastest speed allowed under the fastest wave of the band (5 m/s over 1.5 m by default).
fn max_step_s(cell: f32, strip: &Strip) -> f32 {
    0.4 * cell / (crate::swash::MAX_SPEED + strip.wave_speed())
}
/// The step and how many of them a frame of `dt` seconds takes on cells of `cell` m, when no
/// step may be longer than `most` seconds.
fn steps_for(dt: f32, most: f32, cell: f32) -> (f32, u32) {
    let steps = ((dt / most).ceil() as u32).clamp(1, crate::swash::max_steps(cell));
    ((dt / steps as f32).min(most), steps)
}

/// The surface's levels, cells per side (`crate::surface::N`).
const SURFACE_N: f32 = crate::surface::N as f32;
/// Cells per side before any bed is laid (the textures are bound whether the swash runs or
/// not).
const IDLE_N: usize = TILE;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Default)]
struct Params {
    grid: [f32; 4],
    look: [f32; 4],
    fine: [f32; 4],
    coarse: [f32; 4],
    ripple: [f32; 4],
    shift: [i32; 4],
    more: [f32; 4],
}

/// What the frame does before stepping.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Lay {
    Nothing,
    /// A fresh bed: the water at rest.
    Rest,
    /// The grid moved by whole cells: carry the water along.
    Shift([i32; 2]),
    /// The band drew in where it stands (smaller waves bring the strip nearer the shore):
    /// the tiles it left go back to rest and are drawn no more.
    Shed,
}

/// The damp sand and the breaking water read back per meter ([`SwashLink::set_reach`], the
/// spray), copied every this many frames: spray has to keep up with a bore, which crosses a
/// meter in a fifth of a second.
const REACH_EVERY: u32 = 3;
/// Most reach cells per side (a 64 m window of 1 m blocks, or the coarsest grid's cells).
const REACH_MAX: usize = MAX_N / 4;
/// Floats per reach cell (`swash.wgsl`'s `reach_damp`).
const REACH_FLOATS: usize = 16;
/// The side of the texture that tells which square meters of the grid hold a front
/// (`front_tiles` in swash.wgsl): no grid is wider than this many meters.
const FRONT_TILES: u32 = 256;
/// A rock shedding less than this (of 1, `reach_damp`) drops nothing worth drawing.
const SHED_LEAST: f32 = 0.04;

/// Where the reach read back stands.
#[derive(Debug, Clone, Default)]
enum ReachRead {
    #[default]
    Idle,
    /// Copied this frame (where the grid lay then); mapped once that is submitted.
    Copied(ReachAt),
    /// Waiting on the map.
    Mapping(ReachAt, Arc<std::sync::atomic::AtomicBool>),
}

/// Where the grid lay when its reach was copied: its corner, datum, the reach's cell (m) and
/// its cells per side.
#[derive(Debug, Clone, Copy)]
struct ReachAt {
    origin: DVec2,
    datum: f64,
    cell: f64,
    n: usize,
}

/// What is sized by the grid: made again when the simulation's quality changes.
struct Grid {
    /// Cells per side.
    n: usize,
    water: wgpu::Buffer,
    slopes: wgpu::Buffer,
    ground: wgpu::Buffer,
    sand: wgpu::Buffer,
    targets: wgpu::Buffer,
    /// Pressure head of what stands in the water, per cell.
    press: wgpu::Buffer,
    /// What breaking leaves per cell: air under the surface, how hard it breaks, sand stirred up.
    froth: wgpu::Buffer,
    view_a: wgpu::TextureView,
    view_b: wgpu::TextureView,
    view_c: wgpu::TextureView,
    view_d: wgpu::TextureView,
    /// A front about to break as each cell finds it, and spread over the cells round it for
    /// the water shader (`front_find`, `front_spread`).
    fronts: wgpu::Buffer,
    view_e: wgpu::TextureView,
    view_f: wgpu::TextureView,
    /// Which square meters of the grid hold such a front (`front_tiles`): what the water
    /// shader's fine tiles ask, [`FRONT_TILES`] a side.
    view_t: wgpu::TextureView,
}

impl Grid {
    fn new(device: &wgpu::Device, n: usize) -> Self {
        let cells = (n * n) as u64;
        let buffer = |label: &str, size: u64, usage: wgpu::BufferUsages| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let storage_dst = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST;
        // Read back by the debug probe.
        let storage_src = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC;
        let tex = |label: &str| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: n as u32,
                        height: n as u32,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba16Float,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING
                        | wgpu::TextureUsages::STORAGE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        Self {
            n,
            water: buffer("water swash", cells * 32, storage_src),
            slopes: buffer(
                "water swash slopes",
                cells * 32,
                wgpu::BufferUsages::STORAGE,
            ),
            ground: buffer("water swash ground", cells * 16, storage_dst),
            sand: buffer("water swash sand", cells * 16, storage_src),
            targets: buffer("water swash targets", cells * 16, storage_src),
            press: buffer("water swash press", cells * 4, wgpu::BufferUsages::STORAGE),
            froth: buffer("water swash froth", cells * 16, wgpu::BufferUsages::STORAGE),
            view_a: tex("water swash"),
            view_b: tex("water swash sand"),
            view_c: tex("water swash froth"),
            view_d: tex("water swash flow"),
            fronts: buffer(
                "water swash fronts",
                cells * 48,
                wgpu::BufferUsages::STORAGE,
            ),
            view_e: tex("water swash fronts"),
            view_f: tex("water swash fronts' facing"),
            view_t: device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("water swash front tiles"),
                    size: wgpu::Extent3d {
                        width: FRONT_TILES,
                        height: FRONT_TILES,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba16Float,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING
                        | wgpu::TextureUsages::STORAGE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default()),
        }
    }
}

/// Where the swash lies this frame, for the water shader.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SwashFrame {
    /// World x/z of the grid's corner.
    pub origin: DVec2,
    /// Its size, meters.
    pub size: f32,
    /// World height its levels are measured from.
    pub datum: f64,
    /// Its cell, meters.
    pub cell: f32,
}

pub struct SwashGpu {
    layout: wgpu::BindGroupLayout,
    pipelines: [wgpu::ComputePipeline; 12],
    params: wgpu::Buffer,
    grid: Grid,
    /// Counts the grids made: whoever binds its textures binds them again when it changes.
    generation: u32,
    tiles: wgpu::Buffer,
    /// The lake's long waves over the band: (dir x, z, k, amp), (ω, phase at the grid's
    /// corner, 0, 0) each.
    waves: wgpu::Buffer,
    /// What stands in the water (see `swash.wgsl`).
    pushes: wgpu::Buffer,
    push_count: u32,
    pour_count: u32,
    /// The damp sand per meter, and its copy read back.
    reach: wgpu::Buffer,
    reach_read: wgpu::Buffer,
    reach_state: ReachRead,
    reach_frames: u32,
    /// Where the water breaks, from the last reach read back.
    surf: Arc<Vec<SurfSpot>>,
    /// The lips of the bed's rocks ([`SwashBed::lips`]), by the world meter they lie in.
    lips: std::collections::HashMap<(i64, i64), Vec<Lip>>,
    /// The lips water is falling from, and how hard each sheds (0..1), from the last reach
    /// read back.
    shed: Arc<Vec<(Lip, f32)>>,
    /// The bed laid: (version, corner, cell size).
    laid: Option<(u64, DVec2, f32)>,
    frame: Option<SwashFrame>,
    tile_count: u32,
    /// The band's tiles as last laid ([`SwashBed::band`]).
    band: Vec<bool>,
    lay: Lay,
    steps: u32,
    group: Option<wgpu::BindGroup>,
    /// The fronts about to break (`front_find`, `front_spread`): a layout of their own (the
    /// stepping's already holds four storage textures, as many as a device has to allow).
    front_layout: wgpu::BindGroupLayout,
    front_pipelines: [wgpu::ComputePipeline; 3],
    front_group: Option<wgpu::BindGroup>,
    /// `ENGINE_WATER_SWASH_DEBUG`: copies of the water, sand and targets read back now and
    /// then, and the frames since the last.
    probe: Option<(wgpu::Buffer, u32, bool)>,
}

// Pipelines by entry point.
const PREP_A: usize = 0;
const PREP_B: usize = 1;
const STAGE1: usize = 2;
const STAGE2: usize = 3;
const TARGET: usize = 4;
const AFTER: usize = 5;
const REST: usize = 6;
const SHIFT_OUT: usize = 7;
const SHIFT_IN: usize = 8;
const PUSH: usize = 9;
const REACH: usize = 10;
const SHED: usize = 11;
const ENTRIES: [&str; 12] = [
    "prep_a",
    "prep_b",
    "stage1",
    "stage2",
    "sample_targets",
    "after",
    "rest",
    "shift_out",
    "shift_in",
    "push",
    "reach_damp",
    "shed",
];

fn entry(binding: u32, ty: wgpu::BindingType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty,
        count: None,
    }
}

fn storage(read_only: bool) -> wgpu::BindingType {
    wgpu::BindingType::Buffer {
        ty: wgpu::BufferBindingType::Storage { read_only },
        has_dynamic_offset: false,
        min_binding_size: None,
    }
}

fn texture() -> wgpu::BindingType {
    wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Float { filterable: true },
        view_dimension: wgpu::TextureViewDimension::D2,
        multisampled: false,
    }
}

fn storage_texture() -> wgpu::BindingType {
    wgpu::BindingType::StorageTexture {
        access: wgpu::StorageTextureAccess::WriteOnly,
        format: wgpu::TextureFormat::Rgba16Float,
        view_dimension: wgpu::TextureViewDimension::D2,
    }
}

/// Whether any tile of the band `was` is out of the band that `is` (the same grid's).
fn left_the_band(was: &[bool], is: &[bool]) -> bool {
    was.len() == is.len() && was.iter().zip(is).any(|(was, is)| *was && !*is)
}

/// The tiles the GPU works on: the band's (top bit set) and the ones round it it reads.
fn tile_list(band: &[bool]) -> Vec<u32> {
    let t = band.len().isqrt();
    let mut out = Vec::new();
    for tj in 0..t {
        for ti in 0..t {
            let idx = tj * t + ti;
            let near = (-1i32..=1).any(|dj| {
                (-1i32..=1).any(|di| {
                    let (x, z) = (ti as i32 + di, tj as i32 + dj);
                    x >= 0
                        && z >= 0
                        && (x as usize) < t
                        && (z as usize) < t
                        && band[z as usize * t + x as usize]
                })
            });
            if band[idx] {
                out.push(idx as u32 | 1 << 31);
            } else if near {
                out.push(idx as u32);
            }
        }
    }
    out
}

impl SwashGpu {
    pub fn new(gpu: &GpuShared) -> Self {
        let device = &gpu.device;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("water swash"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(1, storage(false)),
                entry(2, storage(false)),
                entry(3, storage(true)),
                entry(4, storage(false)),
                entry(5, storage(false)),
                entry(6, storage(true)),
                entry(7, storage(true)),
                entry(8, storage(true)),
                entry(9, texture()),
                entry(10, texture()),
                entry(11, storage_texture()),
                entry(12, storage_texture()),
                entry(13, storage(true)),
                entry(14, storage(false)),
                entry(15, storage(true)),
                entry(16, storage(false)),
                entry(17, storage(false)),
                entry(18, storage_texture()),
                entry(19, storage_texture()),
            ],
        });
        let module = gpu.shader("water swash", SHADER, false);
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("water swash"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipelines = ENTRIES.map(|name| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(name),
                layout: Some(&pl),
                module: &module,
                entry_point: Some(name),
                compilation_options: Default::default(),
                cache: None,
            })
        });
        let front_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("water swash fronts"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(1, storage(false)),
                entry(3, storage(true)),
                entry(6, storage(true)),
                entry(16, storage(false)),
                entry(17, storage(false)),
                entry(20, storage(false)),
                entry(21, storage_texture()),
                entry(22, storage_texture()),
                entry(23, storage_texture()),
            ],
        });
        let front_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("water swash fronts"),
            bind_group_layouts: &[Some(&front_layout)],
            immediate_size: 0,
        });
        let front_pipelines = ["front_find", "front_spread", "front_tiles"].map(|name| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(name),
                layout: Some(&front_pl),
                module: &module,
                entry_point: Some(name),
                compilation_options: Default::default(),
                cache: None,
            })
        });
        let buffer = |label: &str, size: u64, usage: wgpu::BufferUsages| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let storage_dst = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST;
        let storage_src = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC;
        let tiles_max = ((MAX_N / TILE) * (MAX_N / TILE)) as u64;
        let reach_bytes = (REACH_MAX * REACH_MAX * REACH_FLOATS * 4) as u64;
        Self {
            layout,
            pipelines,
            params: buffer(
                "water swash params",
                std::mem::size_of::<Params>() as u64,
                wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            ),
            grid: Grid::new(device, IDLE_N),
            generation: 0,
            tiles: buffer("water swash tiles", tiles_max * 4, storage_dst),
            waves: buffer(
                "water swash waves",
                (crate::waves::MAX_WAVES * 32) as u64,
                storage_dst,
            ),
            pushes: buffer(
                "water swash pushes",
                ((MAX_PUSHES + 2 * MAX_POURS) * 32) as u64,
                storage_dst,
            ),
            push_count: 0,
            pour_count: 0,
            reach: buffer("water swash reach", reach_bytes, storage_src),
            reach_read: buffer(
                "water swash reach read",
                reach_bytes,
                wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            ),
            reach_state: ReachRead::Idle,
            reach_frames: 0,
            surf: Arc::default(),
            lips: Default::default(),
            shed: Arc::default(),
            laid: None,
            frame: None,
            tile_count: 0,
            band: Vec::new(),
            lay: Lay::Nothing,
            steps: 0,
            probe: std::env::var_os("ENGINE_WATER_SWASH_DEBUG").map(|_| {
                let probe = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("water swash probe"),
                    size: (3 * MAX_N * MAX_N * 16) as u64,
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                });
                (probe, 0, false)
            }),
            group: None,
            front_layout,
            front_pipelines,
            front_group: None,
        }
    }

    /// The water over the sand (level, depth, strip weight, foam).
    pub fn view_a(&self) -> &wgpu::TextureView {
        &self.grid.view_a
    }

    /// What the sand remembers (sheen, damp, mark, bed).
    pub fn view_b(&self) -> &wgpu::TextureView {
        &self.grid.view_b
    }

    /// What breaking leaves (air under the surface, how hard it breaks, sand stirred up).
    pub fn view_c(&self) -> &wgpu::TextureView {
        &self.grid.view_c
    }

    /// How the sheet moves (velocity x, z; two waves closing on each other).
    pub fn view_d(&self) -> &wgpu::TextureView {
        &self.grid.view_d
    }

    /// A front about to break, spread over the cells round each: its foot's level, height,
    /// face length and how long ago it broke, each times how much of one is there.
    pub fn view_e(&self) -> &wgpu::TextureView {
        &self.grid.view_e
    }

    /// The way such a front faces (x, z), how near its crest, how much of one is there.
    pub fn view_f(&self) -> &wgpu::TextureView {
        &self.grid.view_f
    }

    /// Which square meters of the grid hold such a front or have one within a hand of them
    /// (1 or 0, a texel a meter from the grid's corner).
    pub fn view_t(&self) -> &wgpu::TextureView {
        &self.grid.view_t
    }

    /// Counts the times the textures were made again (the simulation's quality changed):
    /// whoever holds them in a bind group makes it again.
    pub fn generation(&self) -> u32 {
        self.generation
    }

    /// Where the water breaks, as last read back.
    pub fn surf(&self) -> &Arc<Vec<SurfSpot>> {
        &self.surf
    }

    /// The lips of rock water is falling from, and how hard each sheds (0..1), as last read
    /// back.
    pub fn shed(&self) -> &Arc<Vec<(Lip, f32)>> {
        &self.shed
    }

    /// Where the swash lies this frame, while it runs.
    pub fn frame(&self) -> Option<SwashFrame> {
        self.frame
    }

    /// Follow the ripple grid's beaches this frame (`bed`, `None` when no shore is near) and
    /// set the steps for `dt` seconds. `surface` binds the dispersive surface's levels, when
    /// it runs, `ripple` and `currents` the ripple grid's textures (corner, cell, cells);
    /// `link` brings what stands in the water and takes how wet the sand is.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        shared: &GpuShared,
        bed: Option<&Arc<SwashBed>>,
        surface: &super::surface::SurfaceGpu,
        ripple: (DVec2, f32, usize),
        ripple_views: (&wgpu::TextureView, &wgpu::TextureView),
        lake: Option<(DVec2, &[crate::waves::Wave])>,
        link: &SwashLink,
        dt: f32,
        foam_life_s: f32,
    ) {
        self.frame = None;
        self.group = None;
        if let Some(bed) = bed {
            self.read_probe(shared, bed);
        }
        self.read_reach(shared, link);
        // Taken whether the swash runs or not: nothing waits for a later frame.
        let pours = link.take_pours();
        let Some(bed) =
            bed.filter(|b| b.n >= TILE && b.n <= MAX_N && b.n.is_multiple_of(TILE) && dt > 0.0)
        else {
            if self.laid.take().is_some() {
                link.set_reach(None);
                self.surf = Arc::default();
                self.shed = Arc::default();
            }
            return;
        };
        let n = bed.n;
        if self.grid.n != n {
            // The simulation's quality changed: a grid of the new size, the water at rest.
            self.grid = Grid::new(&shared.device, n);
            self.generation += 1;
            self.laid = None;
            self.band.clear();
            self.reach_state = ReachRead::Idle;
        }
        // What stands in the water, from the grid's corner.
        // And what lands on it, after them.
        // (A pour takes two entries: the second holds the line it lands along.)
        let mut pushes = [[[0.0f32; 4]; 2]; MAX_PUSHES + 2 * MAX_POURS];
        self.pour_count = pours.len().min(MAX_POURS) as u32;
        let (pairs, _) = pushes[MAX_PUSHES..].as_chunks_mut::<2>();
        for (g, d) in pairs.iter_mut().zip(pours.iter()) {
            let at = (d.pos - bed.origin).as_vec2();
            g[0] = [
                [at.x, at.y, d.radius, d.depth_m],
                [d.vel.x, d.vel.y, d.foam, 0.0],
            ];
            g[1] = [[d.across.x, d.across.y, 0.0, 0.0], [0.0; 4]];
        }
        let latest = link.pushes();
        self.push_count = latest.len().min(MAX_PUSHES) as u32;
        for (g, d) in pushes.iter_mut().zip(latest.iter()) {
            let at = (d.pos - bed.origin).as_vec2();
            let stir = d.stir.unwrap_or_default();
            *g = [
                [at.x, at.y, d.radius, d.depth],
                [stir.x, stir.y, d.foam, d.stir.is_some() as u32 as f32],
            ];
        }
        shared
            .queue
            .write_buffer(&self.pushes, 0, bytemuck::cast_slice(&pushes));
        if self
            .laid
            .is_none_or(|l| l.0 != bed.version || l.1 != bed.origin)
        {
            shared
                .queue
                .write_buffer(&self.grid.ground, 0, bytemuck::cast_slice(&bed.packed()));
            let tiles = tile_list(&bed.band);
            shared
                .queue
                .write_buffer(&self.tiles, 0, bytemuck::cast_slice(&tiles));
            self.lips.clear();
            for lip in bed.lips() {
                let meter = (lip.at.x.floor() as i64, lip.at.z.floor() as i64);
                self.lips.entry(meter).or_default().push(lip);
            }
            self.tile_count = tiles.len() as u32;
            if std::env::var_os("ENGINE_WATER_SWASH_DEBUG").is_some() {
                let band = bed.band.iter().filter(|b| **b).count();
                let wet = bed.still.iter().filter(|s| !s.is_nan()).count();
                eprintln!(
                    "swash: v{} origin {:?} band tiles {band} dispatched {} still cells {wet}",
                    bed.version, bed.origin, self.tile_count
                );
            }
            // Tiles the band had and has no more are stepped no longer: left alone they
            // stand as they were, and the waves of that moment stayed drawn out there, frozen
            // (the cove's far water when its swell was turned down, 2026-12-01).
            let left = left_the_band(&self.band, &bed.band);
            self.band.clone_from(&bed.band);
            self.lay = match self.laid {
                Some((_, origin, cell)) if cell == bed.cell => {
                    let step = ((bed.origin - origin) / cell as f64).round();
                    if step.x.abs() < n as f64 && step.y.abs() < n as f64 {
                        if step == DVec2::ZERO {
                            if left { Lay::Shed } else { Lay::Nothing }
                        } else {
                            Lay::Shift([step.x as i32, step.y as i32])
                        }
                    } else {
                        Lay::Rest
                    }
                }
                _ => Lay::Rest,
            };
            self.laid = Some((bed.version, bed.origin, bed.cell));
        }
        // Steps of at most `max_step_s`, and no more of them than `max_steps`: a long frame
        // is cut short, so the water slows down rather than blowing up. (Sharing the whole
        // frame out over the steps allowed took them past the Courant limit below 20 frames
        // a second, and the bay flooded.)
        let dt = dt.min(1.0 / 15.0);
        let (step, steps) = steps_for(dt, max_step_s(bed.cell, &bed.strip), bed.cell);
        self.steps = steps;
        let rel = |corner: DVec2| (corner - bed.origin).as_vec2();
        let fine = surface.level_at(0);
        let coarse = surface.level_at(1);
        let level = |at: Option<(DVec2, f32)>| match at {
            Some((corner, cell)) => {
                let r = rel(corner);
                [r.x, r.y, cell, SURFACE_N]
            }
            None => [0.0, 0.0, 1.0, SURFACE_N],
        };
        let r = rel(ripple.0);
        // How far up the beach the lake's waves keep the sand damp, over its still water:
        // about their highest crest's height (the run-up of a swell of that height on a
        // beach of one in nine is three quarters of it, the wash of the wind's waves on top).
        let foreshore_m = lake.map_or(0.0, |(_, w)| {
            (0.9 * w.iter().map(|w| w.amp).sum::<f32>()).clamp(0.02, 1.0)
        });
        // The lake's waves as the water shader draws them (`eval_waves`), their phases taken
        // to the grid's corner.
        let mut waves = [[[0.0f32; 4]; 2]; crate::waves::MAX_WAVES];
        let count = lake.map_or(0, |(center, w)| {
            let n = w.len().min(waves.len());
            for (g, w) in waves.iter_mut().zip(&w[..n]) {
                let shift = bed.origin - center;
                let phase = (w.phase as f64 - w.k as f64 * w.dir.as_dvec2().dot(shift))
                    .rem_euclid(std::f64::consts::TAU);
                *g = [
                    [w.dir.x, w.dir.y, w.k, w.amp],
                    [w.omega, phase as f32, 0.0, 0.0],
                ];
            }
            n
        });
        shared
            .queue
            .write_buffer(&self.waves, 0, bytemuck::cast_slice(&waves));
        let params = Params {
            grid: [n as f32, bed.cell, step, dt],
            look: [
                foam_life_s,
                count as f32,
                fine.is_some() as u32 as f32,
                coarse.is_some() as u32 as f32,
            ],
            fine: level(fine),
            coarse: level(coarse),
            ripple: [r.x, r.y, ripple.1, ripple.2 as f32],
            shift: match self.lay {
                Lay::Shift(s) => [s[0], s[1], self.push_count as i32, self.pour_count as i32],
                _ => [0, 0, self.push_count as i32, self.pour_count as i32],
            },
            more: [
                reach_block(bed.cell) as f32,
                if crate::swash::old_surf() { 0.0 } else { 1.0 },
                foreshore_m,
                0.0,
            ],
        };
        shared
            .queue
            .write_buffer(&self.params, 0, bytemuck::bytes_of(&params));
        fn res(b: &wgpu::Buffer, binding: u32) -> wgpu::BindGroupEntry<'_> {
            wgpu::BindGroupEntry {
                binding,
                resource: b.as_entire_binding(),
            }
        }
        self.group = Some(shared.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("water swash"),
            layout: &self.layout,
            entries: &[
                res(&self.params, 0),
                res(&self.grid.water, 1),
                res(&self.grid.slopes, 2),
                res(&self.grid.ground, 3),
                res(&self.grid.sand, 4),
                res(&self.grid.targets, 5),
                res(&self.tiles, 6),
                res(surface.level_buffer(0), 7),
                res(surface.level_buffer(1), 8),
                wgpu::BindGroupEntry {
                    binding: 9,
                    resource: wgpu::BindingResource::TextureView(ripple_views.0),
                },
                wgpu::BindGroupEntry {
                    binding: 10,
                    resource: wgpu::BindingResource::TextureView(ripple_views.1),
                },
                wgpu::BindGroupEntry {
                    binding: 11,
                    resource: wgpu::BindingResource::TextureView(&self.grid.view_a),
                },
                wgpu::BindGroupEntry {
                    binding: 12,
                    resource: wgpu::BindingResource::TextureView(&self.grid.view_b),
                },
                res(&self.waves, 13),
                res(&self.grid.press, 14),
                res(&self.pushes, 15),
                res(&self.reach, 16),
                res(&self.grid.froth, 17),
                wgpu::BindGroupEntry {
                    binding: 18,
                    resource: wgpu::BindingResource::TextureView(&self.grid.view_c),
                },
                wgpu::BindGroupEntry {
                    binding: 19,
                    resource: wgpu::BindingResource::TextureView(&self.grid.view_d),
                },
            ],
        }));
        self.front_group = Some(shared.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("water swash fronts"),
            layout: &self.front_layout,
            entries: &[
                res(&self.params, 0),
                res(&self.grid.water, 1),
                res(&self.grid.ground, 3),
                res(&self.tiles, 6),
                res(&self.reach, 16),
                res(&self.grid.froth, 17),
                res(&self.grid.fronts, 20),
                wgpu::BindGroupEntry {
                    binding: 21,
                    resource: wgpu::BindingResource::TextureView(&self.grid.view_e),
                },
                wgpu::BindGroupEntry {
                    binding: 22,
                    resource: wgpu::BindingResource::TextureView(&self.grid.view_f),
                },
                wgpu::BindGroupEntry {
                    binding: 23,
                    resource: wgpu::BindingResource::TextureView(&self.grid.view_t),
                },
            ],
        }));
        self.frame = Some(SwashFrame {
            origin: bed.origin,
            size: bed.cell * n as f32,
            datum: bed.datum,
            cell: bed.cell,
        });
    }

    /// Map the reach copied last frame, and hand it out once mapped.
    fn read_reach(&mut self, shared: &GpuShared, link: &SwashLink) {
        match std::mem::take(&mut self.reach_state) {
            ReachRead::Idle => {}
            ReachRead::Copied(at) => {
                let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
                let flag = done.clone();
                self.reach_read
                    .slice(..)
                    .map_async(wgpu::MapMode::Read, move |r| {
                        if r.is_ok() {
                            flag.store(true, std::sync::atomic::Ordering::Release);
                        }
                    });
                self.reach_state = ReachRead::Mapping(at, done);
            }
            ReachRead::Mapping(at, done) => {
                let _ = shared.device.poll(wgpu::PollType::Poll);
                if !done.load(std::sync::atomic::Ordering::Acquire) {
                    self.reach_state = ReachRead::Mapping(at, done);
                    return;
                }
                if let Ok(data) = self.reach_read.slice(..).get_mapped_range() {
                    let cells: &[[f32; REACH_FLOATS]] =
                        bytemuck::cast_slice(&data[..at.n * at.n * REACH_FLOATS * 4]);
                    // The damp sand for the shore; where the water breaks for the spray.
                    let mut surf = Vec::new();
                    for (k, c) in cells.iter().enumerate() {
                        if c[1] > SurfSpot::LEAST {
                            let (i, j) = ((k % at.n) as f64, (k / at.n) as f64);
                            let xz = at.origin
                                + DVec2::new(i + 0.5 + c[12] as f64, j + 0.5 + c[13] as f64)
                                    * at.cell;
                            surf.push(SurfSpot {
                                at: engine_core::math::DVec3::new(
                                    xz.x,
                                    at.datum + c[2] as f64,
                                    xz.y,
                                ),
                                vel: engine_core::math::Vec2::new(c[4], c[5]),
                                energy: c[1],
                                wall: c[3],
                                thrown: engine_core::math::Vec2::new(c[14], c[15]),
                                landing: c[7],
                            });
                        }
                    }
                    self.surf = Arc::new(surf);
                    // Where a rock sheds, the lips in that cell of the reach.
                    let mut shed = Vec::new();
                    for (k, c) in cells.iter().enumerate() {
                        if c[6] < SHED_LEAST {
                            continue;
                        }
                        let lo =
                            at.origin + DVec2::new((k % at.n) as f64, (k / at.n) as f64) * at.cell;
                        let hi = lo + DVec2::splat(at.cell);
                        for x in lo.x.floor() as i64..=hi.x.floor() as i64 {
                            for z in lo.y.floor() as i64..=hi.y.floor() as i64 {
                                for lip in self.lips.get(&(x, z)).into_iter().flatten() {
                                    let p = DVec2::new(lip.at.x, lip.at.z);
                                    if p.cmpge(lo).all() && p.cmplt(hi).all() {
                                        shed.push((*lip, c[6].min(1.0)));
                                    }
                                }
                            }
                        }
                    }
                    self.shed = Arc::new(shed);
                    link.set_reach(Some(SwashReach {
                        origin: at.origin,
                        cell: at.cell,
                        n: at.n,
                        damp: cells.iter().map(|c| c[0]).collect(),
                        surf: self.surf.clone(),
                        datum: at.datum,
                        flow: cells
                            .iter()
                            .map(|c| SurfFlow {
                                depth: c[8],
                                vel: engine_core::math::Vec2::new(c[9], c[10]),
                                level: c[11],
                            })
                            .collect(),
                    }));
                }
                self.reach_read.unmap();
            }
        }
    }

    /// Print what the band holds (`ENGINE_WATER_SWASH_DEBUG`).
    fn read_probe(&mut self, shared: &GpuShared, bed: &SwashBed) {
        let Some((probe, _, pending @ true)) = &mut self.probe else {
            return;
        };
        *pending = false;
        probe.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        let _ = shared.device.poll(wgpu::PollType::wait_indefinitely());
        if let Ok(data) = probe.slice(..).get_mapped_range() {
            let n = bed.n;
            let all: &[[f32; 4]] = bytemuck::cast_slice(&data[..3 * n * n * 16]);
            let (water, rest) = all.split_at(n * n);
            let (sand, targets) = rest.split_at(n * n);
            let (mut up, mut up_max, mut damp, mut sheen, mut lo, mut hi) =
                (0, 0.0f32, 0.0f32, 0.0f32, f32::MAX, f32::MIN);
            let mut volume = 0.0f64;
            for k in 0..n * n {
                let (b, still) = (bed.bed[k], bed.still[k]);
                if still.is_nan() {
                    continue;
                }
                let h = water[k][0];
                volume += h as f64;
                if b > still && h > 5e-3 {
                    up += 1;
                    up_max = up_max.max(b + h - still);
                }
                damp = damp.max(sand[k][1]);
                sheen = sheen.max(sand[k][0]);
                let ti = (k % n) / TILE + (k / n) / TILE * (n / TILE);
                if bed.band[ti] && still - b > bed.strip.from_m {
                    lo = lo.min(targets[k][0]);
                    hi = hi.max(targets[k][0]);
                }
            }
            // `ENGINE_WATER_SWASH_DEBUG=<dir>`: the whole grid too, as raw f32s (water, sand,
            // targets as 4 each, then bed and still), for a look with numpy.
            if let Some(dir) = std::env::var_os("ENGINE_WATER_SWASH_DEBUG").filter(|d| d != "1") {
                let mut raw: Vec<f32> = all.iter().flatten().copied().collect();
                raw.extend_from_slice(&bed.bed);
                raw.extend_from_slice(&bed.still);
                // `ENGINE_WATER_SWASH_EVERY=<frames>`: one file per reading, numbered, for
                // how it changes over a scene.
                static TAKEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
                let name = if std::env::var_os("ENGINE_WATER_SWASH_EVERY").is_some() {
                    let k = TAKEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    format!("swash-{}-{k:04}.bin", bed.version)
                } else {
                    format!("swash-{}.bin", bed.version)
                };
                let path = std::path::Path::new(&dir).join(name);
                let _ = std::fs::write(&path, bytemuck::cast_slice(&raw));
            }
            eprintln!(
                "swash probe: run-up cells {up} (highest {up_max:.3} m over still), damp {damp:.2}, \
                 sheen {sheen:.2}, strip waves {lo:.3}..{hi:.3} m, volume {:.1} m³",
                volume * (bed.cell * bed.cell) as f64
            );
        }
        probe.unmap();
    }

    /// Lay or move the water, then step it.
    pub fn dispatch(&mut self, encoder: &mut wgpu::CommandEncoder) {
        let Some(group) = &self.group else {
            return;
        };
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("water swash"),
            timestamp_writes: None,
        });
        pass.set_bind_group(0, group, &[]);
        let n = self.grid.n;
        let all = (n / 16) as u32;
        let mut run = |p: usize, groups: (u32, u32)| {
            pass.set_pipeline(&self.pipelines[p]);
            pass.dispatch_workgroups(groups.0, groups.1, 1);
        };
        match self.lay {
            Lay::Rest => run(REST, (all, all)),
            Lay::Shift(_) => {
                run(SHIFT_OUT, (all, all));
                run(SHIFT_IN, (all, all));
            }
            Lay::Shed => run(SHED, (all, all)),
            Lay::Nothing => {}
        }
        self.lay = Lay::Nothing;
        let tiles = (self.tile_count, 1);
        if self.tile_count == 0 {
            return;
        }
        run(PUSH, tiles);
        run(TARGET, tiles);
        for _ in 0..self.steps {
            run(PREP_A, tiles);
            run(STAGE1, tiles);
            run(PREP_B, tiles);
            run(STAGE2, tiles);
        }
        run(AFTER, tiles);
        self.reach_frames += 1;
        let copy_reach = self.reach_frames >= REACH_EVERY
            && matches!(self.reach_state, ReachRead::Idle)
            && self.frame.is_some();
        let block = self.frame.map_or(1, |f| reach_block(f.cell));
        let reach_n = n / block;
        if copy_reach {
            let groups = (reach_n as u32).div_ceil(8);
            run(REACH, (groups, groups));
        }
        // The fronts about to break, from the water as this frame leaves it.
        if let Some(fronts) = &self.front_group {
            pass.set_bind_group(0, fronts, &[]);
            for pipeline in &self.front_pipelines[..2] {
                pass.set_pipeline(pipeline);
                pass.dispatch_workgroups(tiles.0, tiles.1, 1);
            }
            // Which square meters hold one, for the fine tiles.
            pass.set_pipeline(&self.front_pipelines[2]);
            pass.dispatch_workgroups(FRONT_TILES / 8, FRONT_TILES / 8, 1);
        }
        drop(pass);
        if copy_reach && let Some(f) = self.frame {
            self.reach_frames = 0;
            encoder.copy_buffer_to_buffer(
                &self.reach,
                0,
                &self.reach_read,
                0,
                (reach_n * reach_n * REACH_FLOATS * 4) as u64,
            );
            self.reach_state = ReachRead::Copied(ReachAt {
                origin: f.origin,
                datum: f.datum,
                cell: f.cell as f64 * block as f64,
                n: reach_n,
            });
        }
        if let Some((probe, frames, pending)) = &mut self.probe {
            *frames += 1;
            let every = std::env::var("ENGINE_WATER_SWASH_EVERY")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(30);
            if *frames >= every && !*pending {
                *frames = 0;
                *pending = true;
                let size = (n * n * 16) as u64;
                encoder.copy_buffer_to_buffer(&self.grid.water, 0, probe, 0, size);
                encoder.copy_buffer_to_buffer(&self.grid.sand, 0, probe, size, size);
                encoder.copy_buffer_to_buffer(&self.grid.targets, 0, probe, 2 * size, size);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_frame_never_takes_a_step_past_the_limit() {
        // Every tier, with a swell's strip, from 120 frames a second down to the 15 a frame
        // is cut to: no step longer than the Courant limit allows, however long the frame.
        let strip = Strip::for_waves(0.6);
        for cell in [0.25f32, 0.125, 1.0 / 12.0, 0.0625] {
            let most = max_step_s(cell, &strip);
            for fps in [120.0f32, 60.0, 30.0, 20.0, 15.0] {
                let (step, steps) = steps_for(1.0 / fps, most, cell);
                assert!(
                    step <= most * 1.0001,
                    "{cell} m cells at {fps} fps: {step} s"
                );
                assert!(steps >= 1 && steps <= crate::swash::max_steps(cell));
                // And a frame the steps allowed can cover is covered whole.
                if 1.0 / fps <= most * crate::swash::max_steps(cell) as f32 {
                    assert!((step * steps as f32 - 1.0 / fps).abs() < 1e-6);
                }
            }
        }
    }

    #[test]
    fn shader_validates() {
        let code = engine_render::features::compose_shader(SHADER, false);
        engine_render::features::validate_wgsl("swash", &code).unwrap_or_else(|e| panic!("{e}"));
    }

    #[test]
    fn params_match_the_shader() {
        assert_eq!(std::mem::size_of::<Params>(), 7 * 16);
    }

    #[test]
    fn a_band_that_draws_in_sheds_the_tiles_it_left() {
        let was = [true, true, false, false];
        assert!(left_the_band(&was, &[true, false, false, false]));
        assert!(!left_the_band(&was, &was));
        // Grown, or another grid altogether (that one is laid afresh).
        assert!(!left_the_band(&was, &[true, true, true, false]));
        assert!(!left_the_band(&was, &[false; 9]));
        assert!(!left_the_band(&[], &was));
    }

    #[test]
    fn the_band_brings_its_neighbours_along() {
        let t = crate::swash::N / TILE;
        let mut band = vec![false; t * t];
        band[5 * t + 5] = true;
        let list = tile_list(&band);
        assert_eq!(list.len(), 9);
        assert_eq!(list.iter().filter(|x| **x >> 31 == 1).count(), 1);
    }
}
