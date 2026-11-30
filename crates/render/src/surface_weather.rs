//! The ground's weather around the camera for shaders: [`SurfaceLayers`] (wetness, standing
//! water, snow, scorch on 1 m cells) uploaded as a texture that follows the grid, read with
//! `surface_weather(rel)` in `lib_frame.wgsl` (frame binding 21). So every pixel shows the
//! ground's own state: dry under a roof, charred where a fire burned, snowy in the open.
//!
//! The texture is `Rgba8Unorm` in the weather module's own encoding: wetness, standing water /
//! [`SURFACE_PUDDLE_SCALE_M`], snow / [`SURFACE_SNOW_SCALE_M`], scorch. It is uploaded only when
//! the layers change (change detection, at most every [`MIN_UPLOAD_INTERVAL_S`] while they keep
//! changing) or the grid moves, and drawn where the uploaded grid lay, so a grid that is waiting
//! for its next upload still lines up with the world.

use bevy_ecs::change_detection::{DetectChanges, Ref, Tick};
use engine_core::math::DVec2;
use engine_core::prelude::*;
use engine_world::{Grid2, SurfaceCell, SurfaceLayers};

use crate::features::GpuShared;

/// Standing water depth stored as 1.0 in the map, meters (the weather's deepest puddle by
/// default). `SURFACE_PUDDLE_SCALE_M` in `lib_frame.wgsl`.
pub const SURFACE_PUDDLE_SCALE_M: f32 = 0.04;
/// Snow depth stored as 1.0 in the map, meters. `SURFACE_SNOW_SCALE_M` in `lib_frame.wgsl`.
pub const SURFACE_SNOW_SCALE_M: f32 = 0.3;
/// Shortest time between uploads while the layers keep changing, seconds (a moved grid
/// uploads at once).
pub const MIN_UPLOAD_INTERVAL_S: f32 = 0.1;

/// The texture behind `surface_weather` and what the frame uniform needs to place it.
pub(crate) struct SurfaceWeatherMap {
    texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    size: (u32, u32),
    /// Change tick of the layers last uploaded (`None`: nothing uploaded yet).
    uploaded: Option<Tick>,
    /// World X/Z of the uploaded grid's minimum corner, and its cell size (m).
    origin: DVec2,
    cell: f32,
    /// The texture holds a grid (otherwise the open-ground value applies everywhere).
    has_grid: bool,
    /// Open ground in the map's encoding (see [`open_ground`]).
    open: [f32; 4],
    since_upload: f32,
    bytes: Vec<u8>,
    /// Uploads so far (`render.surface_weather_uploads` in `Diagnostics`).
    pub uploads: u64,
    /// The last upload's time, ms: its place in the side by side when the next is due.
    pub upload_ms: f32,
}

fn create_texture(shared: &GpuShared, w: u32, h: u32) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = shared.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("surface weather"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    (texture, view)
}

fn unorm(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// One cell in the map's encoding (`Rgba8Unorm`).
pub fn encode_cell(c: &SurfaceCell) -> [u8; 4] {
    [
        unorm(c.wetness),
        unorm(c.puddle_m / SURFACE_PUDDLE_SCALE_M),
        unorm(c.snow_m / SURFACE_SNOW_SCALE_M),
        unorm(c.scorch),
    ]
}

/// Every cell of `cells` in the map's encoding, four bytes a cell into `bytes`: the bytes of
/// [`encode_cell`], for every value (NaN and the infinities included). On x86-64 four cells
/// at a time with SSE2: a 512 x 512 grid in about 0.35 ms on the cloud VM, against 1.8 to
/// 2.1 ms a cell at a time (the upload then held the frame's shared prepares by ~3 ms every
/// tenth of a second while the ground's weather changed).
pub fn encode_cells(cells: &[SurfaceCell], bytes: &mut Vec<u8>) {
    bytes.clear();
    bytes.resize(cells.len() * 4, 0);
    #[cfg(target_arch = "x86_64")]
    let done = encode_sse2(cells, bytes);
    #[cfg(not(target_arch = "x86_64"))]
    let done = 0;
    for (out, c) in bytes[done * 4..]
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(&cells[done..])
    {
        out.copy_from_slice(&encode_cell(c));
    }
}

/// [`encode_cells`]' whole groups of four cells; returns how many cells it encoded. Each lane
/// as [`encode_cell`] does it: the IEEE division (by 1 for wetness and scorch, which leaves
/// them as they are); `max(x, 0)` then `min(x, 1)`, where `maxps` returns its second operand
/// for a NaN, so NaN gives 0 as `NaN.clamp(0, 1) as u8` does; `* 255 + 0.5`, rounded twice
/// as Rust's scalar code is (never fused); then truncation, which for 0.5..=255.5 agrees with
/// `as u8`'s.
#[cfg(target_arch = "x86_64")]
fn encode_sse2(cells: &[SurfaceCell], bytes: &mut [u8]) -> usize {
    use std::arch::x86_64::{
        __m128i, _mm_add_ps, _mm_cvttps_epi32, _mm_div_ps, _mm_max_ps, _mm_min_ps, _mm_mul_ps,
        _mm_packs_epi32, _mm_packus_epi16, _mm_set1_ps, _mm_setr_ps, _mm_setzero_ps,
    };
    // SAFETY: SSE2 is part of x86-64 itself (every x86-64 processor has it), and these
    // intrinsics only compute on registers: no pointer is read or written.
    unsafe {
        let div = _mm_setr_ps(1.0, SURFACE_PUDDLE_SCALE_M, SURFACE_SNOW_SCALE_M, 1.0);
        let (zero, one) = (_mm_setzero_ps(), _mm_set1_ps(1.0));
        let (scale, half) = (_mm_set1_ps(255.0), _mm_set1_ps(0.5));
        let lanes = |c: &SurfaceCell| -> __m128i {
            let v = _mm_div_ps(_mm_setr_ps(c.wetness, c.puddle_m, c.snow_m, c.scorch), div);
            let v = _mm_min_ps(_mm_max_ps(v, zero), one);
            _mm_cvttps_epi32(_mm_add_ps(_mm_mul_ps(v, scale), half))
        };
        let mut done = 0;
        for (quad, out) in cells
            .as_chunks::<4>()
            .0
            .iter()
            .zip(bytes.as_chunks_mut::<16>().0.iter_mut())
        {
            // 0..=255 in every lane: both packs keep the values as they are.
            let low = _mm_packs_epi32(lanes(&quad[0]), lanes(&quad[1]));
            let high = _mm_packs_epi32(lanes(&quad[2]), lanes(&quad[3]));
            let packed: [u8; 16] = bytemuck::cast(_mm_packus_epi16(low, high));
            out.copy_from_slice(&packed);
            done += 4;
        }
        done
    }
}

/// The open ground's wetness and snow in the map's encoding (wetness, 0, snow / 0.3 m, 0):
/// the upper quartile of the grid's outer four cells, so roofs, fires and a strip the grid has
/// just uncovered (empty until the weather fills it) don't count. The terrain uses the same
/// value beyond the grid. `surface_weather` returns it beyond the grid and gives it to roofs
/// over sheltered ground.
pub fn open_ground(g: &Grid2<SurfaceCell>) -> [f32; 4] {
    let ring = 4.min(g.width / 2).min(g.height / 2);
    let (mut wet, mut snow) = (Vec::new(), Vec::new());
    for y in 0..g.height {
        let row = &g.data[(y * g.width) as usize..((y + 1) * g.width) as usize];
        let edge_row = y < ring || y >= g.height - ring;
        let (left, rest) = row.split_at(if edge_row { row.len() } else { ring as usize });
        let right = &rest[rest.len() - if edge_row { 0 } else { ring as usize }..];
        for c in left.iter().chain(right) {
            wet.push(c.wetness);
            snow.push(c.snow_m);
        }
    }
    let upper_quartile = |v: &mut Vec<f32>| {
        if v.is_empty() {
            return 0.0;
        }
        let i = v.len() * 3 / 4;
        *v.select_nth_unstable_by(i, f32::total_cmp).1
    };
    [
        upper_quartile(&mut wet).clamp(0.0, 1.0),
        0.0,
        (upper_quartile(&mut snow) / SURFACE_SNOW_SCALE_M).clamp(0.0, 1.0),
        0.0,
    ]
}

impl SurfaceWeatherMap {
    /// A 1x1 dry stand-in until the layers are uploaded.
    pub fn new(shared: &GpuShared) -> Self {
        let (texture, view) = create_texture(shared, 1, 1);
        Self {
            texture,
            view,
            size: (1, 1),
            uploaded: None,
            origin: DVec2::ZERO,
            cell: 1.0,
            has_grid: false,
            open: [0.0; 4],
            since_upload: 0.0,
            bytes: Vec::new(),
            uploads: 0,
            upload_ms: 1.0,
        }
    }

    /// Whether [`Self::prepare`] uploads this frame, given the same `real_dt`: the side by
    /// side then starts it among the first jobs, by its last time ([`Self::upload_ms`]),
    /// instead of last.
    pub fn due(&self, world: &World, real_dt: f32) -> bool {
        world
            .get_resource_ref::<SurfaceLayers>()
            .is_some_and(|layers| self.wants(&layers, self.since_upload + real_dt.max(0.0)))
    }

    /// The layers want uploading: they changed since the last upload, and moved or the
    /// shortest interval has gone by (`since`: seconds since the last upload, this frame's
    /// included).
    fn wants(&self, layers: &Ref<SurfaceLayers>, since: f32) -> bool {
        let g = &layers.grid;
        if self.uploaded == Some(layers.last_changed()) || g.width == 0 || g.height == 0 {
            return false;
        }
        self.moved(g) || since >= MIN_UPLOAD_INTERVAL_S
    }

    /// The grid is not where the uploaded one lay (or nothing is uploaded yet).
    fn moved(&self, g: &Grid2<SurfaceCell>) -> bool {
        self.uploaded.is_none()
            || g.origin != self.origin
            || g.cell != self.cell
            || (g.width, g.height) != self.size
    }

    /// Upload the world's [`SurfaceLayers`] if they changed or moved since the last upload.
    /// Returns true when the texture was recreated (the frame bind groups must be rebuilt).
    pub fn prepare(&mut self, world: &World, shared: &GpuShared, real_dt: f32) -> bool {
        self.since_upload += real_dt.max(0.0);
        let Some(layers) = world.get_resource_ref::<SurfaceLayers>() else {
            self.has_grid = false;
            self.open = [0.0; 4];
            self.uploaded = None;
            return false;
        };
        if !self.wants(&layers, self.since_upload) {
            return false;
        }
        let started = std::time::Instant::now();
        let g = &layers.grid;
        let resized = (g.width, g.height) != self.size;
        if resized {
            (self.texture, self.view) = create_texture(shared, g.width, g.height);
            self.size = (g.width, g.height);
        }
        encode_cells(&g.data, &mut self.bytes);
        shared.queue.write_texture(
            self.texture.as_image_copy(),
            &self.bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(g.width * 4),
                rows_per_image: Some(g.height),
            },
            wgpu::Extent3d {
                width: g.width,
                height: g.height,
                depth_or_array_layers: 1,
            },
        );
        self.open = open_ground(g);
        self.origin = g.origin;
        self.cell = g.cell;
        self.has_grid = true;
        self.uploaded = Some(layers.last_changed());
        self.since_upload = 0.0;
        self.uploads += 1;
        self.upload_ms = started.elapsed().as_secs_f32() * 1000.0;
        resized
    }

    /// `frame.surface_map` (the grid's minimum corner relative to the camera at `origin`, x and
    /// z, then its size along x and z in meters; size 0 = no grid) and `frame.surface_open`.
    pub fn frame_params(&self, origin: DVec3) -> ([f32; 4], [f32; 4]) {
        if !self.has_grid {
            return ([0.0; 4], self.open);
        }
        let corner = self.origin - DVec2::new(origin.x, origin.z);
        (
            [
                corner.x as f32,
                corner.y as f32,
                self.size.0 as f32 * self.cell,
                self.size.1 as f32 * self.cell,
            ],
            self.open,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_are_encoded_like_the_weather_module_does() {
        let c = SurfaceCell {
            wetness: 0.5,
            puddle_m: 0.02,
            snow_m: 0.6,
            scorch: 1.0,
        };
        assert_eq!(encode_cell(&c), [128, 128, 255, 255]);
        assert_eq!(encode_cell(&SurfaceCell::default()), [0, 0, 0, 0]);
    }

    #[test]
    fn whole_grids_encode_as_cell_by_cell() {
        // The edges the four-at-a-time path must keep: both clamps, NaN, the infinities,
        // negative zero, the tiny and huge, every half step of 1/255 and its neighbours, any
        // bit pattern at all, and a tail that is not a whole group of four.
        let mut values = vec![
            f32::NAN,
            -f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            -0.0,
            0.0,
            -1.0,
            2.0,
            1.0,
            1e-30,
            f32::MIN_POSITIVE,
            f32::MAX,
            f32::MIN,
        ];
        for k in 0..=255 {
            let half = (k as f32 + 0.5) / 255.0;
            for v in [half, f32::from_bits(half.to_bits() - 1), half.next_up()] {
                values.extend([v, v * SURFACE_PUDDLE_SCALE_M, v * SURFACE_SNOW_SCALE_M]);
            }
        }
        let mut seed = 0x9e37_79b9_u32;
        for _ in 0..40_000 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            values.push(f32::from_bits(seed));
        }
        let n = values.len();
        let cells: Vec<SurfaceCell> = (0..n + 3)
            .map(|i| SurfaceCell {
                wetness: values[i % n],
                puddle_m: values[(i * 7 + 1) % n],
                snow_m: values[(i * 13 + 2) % n],
                scorch: values[(i * 31 + 3) % n],
            })
            .collect();
        let mut bytes = vec![7; 5];
        encode_cells(&cells, &mut bytes);
        let one_by_one: Vec<u8> = cells.iter().flat_map(encode_cell).collect();
        assert_eq!(bytes.len(), one_by_one.len());
        let first = bytes.iter().zip(&one_by_one).position(|(a, b)| a != b);
        assert!(first.is_none(), "byte {first:?} differs");
    }

    #[test]
    fn open_ground_ignores_sheltered_and_burnt_patches() {
        let snowy = SurfaceCell {
            wetness: 0.8,
            snow_m: 0.15,
            ..Default::default()
        };
        let mut g = Grid2::new(DVec2::ZERO, 1.0, 64, 48, snowy);
        // A roof's dry footprint on the rim and a strip the grid has just uncovered.
        for x in 0..10 {
            for y in 0..4 {
                g.set(engine_core::math::IVec2::new(x, y), SurfaceCell::default());
            }
        }
        for y in 0..48 {
            g.set(engine_core::math::IVec2::new(63, y), SurfaceCell::default());
        }
        let open = open_ground(&g);
        assert_eq!(open[0], 0.8);
        assert!((open[2] - 0.5).abs() < 1e-6, "snow {}", open[2]);
    }
}
