//! Where the water stands around the view, for the waterline stains on what stands in it
//! (`waterline_stain` in `mesh.wgsl`): posts, piles, hulls, quay walls and the feet of houses
//! get a dark band of wet wood or stone above the water and a film of green slime right at the
//! line, as anything that stands in a swamp, a harbour or a lake does.
//!
//! The water's height comes from `engine_world::Water` (the water module's query), sampled on a
//! [`GRID`]² grid of cells over the square the sky occlusion map covers (round the camera, or
//! for a camera high over the ground round where its view meets it), and sent in the frame
//! uniform (`FrameUniform::water_levels`, nearest cell). A grid is sampled again when the
//! square moves to other cells or after [`REFRESH_S`], a few rows a frame while the one before
//! stays in use.

use engine_core::math::DVec3;
use engine_core::prelude::*;

/// Cells along each side of the grid.
pub const GRID: usize = 32;
/// Cells in the grid, and the frame uniform's vec4s that hold them.
pub const CELLS: usize = GRID * GRID;
pub const CELL_VEC4S: usize = CELLS / 4;
/// The smallest cell, meters (the sky occlusion map's 256 m round the camera in 32 cells).
pub const MIN_CELL_M: f32 = 8.0;
/// A grid is sampled again after this long, seconds: a tide, a flood, a lowered sluice.
pub const REFRESH_S: f32 = 2.0;
/// A cell with no water: below anything a shader compares it with.
pub const NO_WATER: f32 = -1.0e30;

/// The levels and where they lie, as the frame uniform takes them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaterLineFrame {
    /// Camera-relative x and z of the grid's lowest corner, the cell's size (m, 0 = no grid:
    /// off, or no water anywhere in it), the camera's absolute height (m).
    pub params: [f32; 4],
    /// Each cell's water height (absolute, m) or [`NO_WATER`], row by row from the lowest
    /// corner (x along a row), four to a vec4.
    pub levels: [[f32; 4]; CELL_VEC4S],
}

impl Default for WaterLineFrame {
    fn default() -> Self {
        Self {
            params: [0.0; 4],
            levels: [[NO_WATER; 4]; CELL_VEC4S],
        }
    }
}

struct Sampled {
    /// The lowest corner's cell coordinates and the cell's size (its bits).
    key: (i64, i64, u32),
    levels: Box<[f32; CELLS]>,
    any: bool,
    /// Seconds since it was finished; rows sampled so far while it is being filled.
    age_s: f32,
    rows: usize,
}

impl Sampled {
    fn new(key: (i64, i64, u32)) -> Self {
        Self {
            key,
            levels: Box::new([NO_WATER; CELLS]),
            any: false,
            age_s: 0.0,
            rows: 0,
        }
    }

    /// Samples up to `rows` more rows of the grid; true once it is full.
    fn fill(&mut self, water: &engine_world::Water, y: f64, rows: usize) -> bool {
        let cell = f32::from_bits(self.key.2) as f64;
        let end = (self.rows + rows).min(GRID);
        for z in self.rows..end {
            for x in 0..GRID {
                let p = DVec3::new(
                    (self.key.0 as f64 + x as f64 + 0.5) * cell,
                    y,
                    (self.key.1 as f64 + z as f64 + 0.5) * cell,
                );
                if let Some(s) = water.sample(p).filter(|s| s.surface_height.is_finite()) {
                    self.levels[z * GRID + x] = s.surface_height as f32;
                    self.any = true;
                }
            }
        }
        self.rows = end;
        end == GRID
    }
}

/// The grid in use and the one being sampled to take its place (a resource the renderer
/// keeps).
#[derive(Resource, Default)]
pub struct WaterLines {
    ready: Option<Sampled>,
    pending: Option<Sampled>,
    /// Grids finished so far.
    pub sampled: u64,
}

/// Rows of the grid sampled a frame while a grid is being replaced: a whole grid (about
/// 2 ms on the cloud machine) spread over eight frames.
pub const ROWS_PER_FRAME: usize = 4;

/// The cell size for a square `extent` meters wide.
pub fn cell_size(extent: f32) -> f32 {
    (extent / GRID as f32).max(MIN_CELL_M)
}

/// The grid's lowest corner, in cells, for a square centered on `center` (absolute x/z).
pub fn corner_cells(center: DVec3, cell: f32) -> (i64, i64) {
    let half = GRID as f64 * 0.5;
    (
        (center.x / cell as f64 - half).round() as i64,
        (center.z / cell as f64 - half).round() as i64,
    )
}

/// The cell of `p` (absolute x/z) in the grid whose lowest corner is `corner` (cells), if it
/// is in the grid: its index in [`WaterLineFrame::levels`] (vec4, then component). Mirrors
/// `water_level_at` in `lib_frame.wgsl`.
pub fn cell_of(p: DVec3, corner: (i64, i64), cell: f32) -> Option<usize> {
    let x = (p.x / cell as f64).floor() as i64 - corner.0;
    let z = (p.z / cell as f64).floor() as i64 - corner.1;
    let g = GRID as i64;
    ((0..g).contains(&x) && (0..g).contains(&z)).then(|| (z * g + x) as usize)
}

impl WaterLines {
    /// The levels over the square `extent` meters wide round `center` (absolute) for a camera
    /// at `origin`. `dt` seconds passed since the last call. The first grid is sampled whole;
    /// a grid that has moved or grown old is sampled again [`ROWS_PER_FRAME`] rows a frame
    /// while the one before stays in use.
    pub fn frame(
        &mut self,
        water: Option<&engine_world::Water>,
        center: DVec3,
        extent: f32,
        origin: DVec3,
        dt: f32,
    ) -> WaterLineFrame {
        let Some(water) = water else {
            return WaterLineFrame::default();
        };
        let cell = cell_size(extent);
        let corner = corner_cells(center, cell);
        let key = (corner.0, corner.1, cell.to_bits());
        if let Some(r) = &mut self.ready {
            r.age_s += dt.max(0.0);
        }
        let wanted = match &self.ready {
            None => true,
            Some(r) => r.key != key || r.age_s >= REFRESH_S,
        };
        if wanted {
            if self.pending.as_ref().is_none_or(|p| p.key != key) {
                self.pending = Some(Sampled::new(key));
            }
            let rows = if self.ready.is_none() {
                GRID
            } else {
                ROWS_PER_FRAME
            };
            let pending = self.pending.as_mut().expect("just set");
            if pending.fill(water, origin.y, rows) {
                self.ready = self.pending.take();
                self.sampled += 1;
            }
        }
        let Some(s) = self.ready.as_ref().filter(|s| s.any) else {
            return WaterLineFrame::default();
        };
        let cell = f32::from_bits(s.key.2);
        let mut out = WaterLineFrame {
            params: [
                (s.key.0 as f64 * cell as f64 - origin.x) as f32,
                (s.key.1 as f64 * cell as f64 - origin.z) as f32,
                cell,
                origin.y as f32,
            ],
            ..Default::default()
        };
        for (i, level) in s.levels.iter().enumerate() {
            out.levels[i / 4][i % 4] = *level;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_world::{Water, WaterQuery, WaterSample};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A round pond of radius 40 m at (100, _, 0), its surface at 2.5 m; counts its samples.
    struct Pond(Arc<AtomicUsize>);

    impl WaterQuery for Pond {
        fn sample(&self, p: DVec3) -> Option<WaterSample> {
            self.0.fetch_add(1, Ordering::Relaxed);
            ((p.x - 100.0).hypot(p.z) < 40.0).then_some(WaterSample {
                surface_height: 2.5,
                depth: 3.0,
                velocity: Vec3::ZERO,
                normal: Vec3::Y,
            })
        }
    }

    #[test]
    fn the_grid_holds_the_ponds_level_where_the_pond_is() {
        let count = Arc::new(AtomicUsize::new(0));
        let water = Water(Arc::new(Pond(count.clone())));
        let mut lines = WaterLines::default();
        let origin = DVec3::new(90.0, 4.0, -10.0);
        let f = lines.frame(Some(&water), origin, 256.0, origin, 0.016);
        assert_eq!(f.params[2], 8.0);
        assert_eq!(f.params[3], 4.0);
        let corner = corner_cells(origin, 8.0);
        let level = |p: DVec3| {
            let i = cell_of(p, corner, 8.0).expect("in the grid");
            f.levels[i / 4][i % 4]
        };
        assert_eq!(level(DVec3::new(100.0, 0.0, 0.0)), 2.5);
        assert_eq!(level(DVec3::new(0.0, 0.0, 0.0)), NO_WATER);
        // The corner as the shader takes it: camera-relative.
        let rel_corner = (corner.0 as f64 * 8.0 - origin.x) as f32;
        assert_eq!(f.params[0], rel_corner);
        assert!(cell_of(DVec3::new(1000.0, 0.0, 0.0), corner, 8.0).is_none());
        // The same square again within the refresh: no new samples.
        let n = count.load(Ordering::Relaxed);
        assert_eq!(n, CELLS);
        lines.frame(
            Some(&water),
            origin + DVec3::new(1.0, 0.0, 1.0),
            256.0,
            origin,
            0.016,
        );
        assert_eq!(count.load(Ordering::Relaxed), n);
        // Past the refresh: sampled again, a few rows a frame, the old grid in use meanwhile.
        let again = lines.frame(Some(&water), origin, 256.0, origin, REFRESH_S);
        assert_eq!(again, f);
        assert_eq!(count.load(Ordering::Relaxed), n + ROWS_PER_FRAME * GRID);
        for _ in 1..GRID / ROWS_PER_FRAME {
            lines.frame(Some(&water), origin, 256.0, origin, 0.016);
        }
        assert_eq!(count.load(Ordering::Relaxed), 2 * n);
        assert_eq!(lines.sampled, 2);
    }

    #[test]
    fn no_water_anywhere_sends_no_grid() {
        let mut lines = WaterLines::default();
        let dry = Water::default();
        let f = lines.frame(Some(&dry), DVec3::ZERO, 256.0, DVec3::ZERO, 0.016);
        assert_eq!(f.params[2], 0.0);
        assert_eq!(
            lines
                .frame(None, DVec3::ZERO, 256.0, DVec3::ZERO, 0.016)
                .params[2],
            0.0
        );
    }
}
