//! The wind tunnel and towing tank: CFD on a craft's real mesh.
//!
//! The craft's parts are drawn as they look, voxelized, and put in a lattice Boltzmann flow
//! ([`crate::fluid::lbm`]). Aircraft and airships are swept through angles of attack and
//! sideslip; cars sit on a moving floor (the road running under them, as in a rolling-road
//! tunnel); boats go in water as a "double body": the hull below the waterline mirrored
//! above it, so the waterline acts as a flat free surface (the usual naval-architecture way
//! to measure a hull's viscous and form resistance; wave-making comes on top from the Froude
//! number). Each angle's force and moment become coefficients in an [`AeroMap`] that the
//! craft then flies on.
//!
//! The same run works in any [`Medium`]: the coefficients come from the flow pattern, which
//! depends on the Reynolds number; the forces multiply them by the medium's ½ρV².

use engine_core::math::Vec3;

use super::mesh::parts::{self, Context, Mover, Paint};
use super::resolve::{Placed, bounds};
use super::stats;
use super::{CraftDesign, CraftKind};
use crate::aeromap::{AeroMap, air_direction};
use crate::fluid::lbm::{Lattice, Setup, viscosity_for};
use crate::fluid::voxel::{Voxels, voxelize};
use crate::fluid::{FluidKind, Medium, skin_friction};

/// Form factor (1 + k) on the friction correction: a body's friction runs a little above a
/// flat plate's of the same area (ITTC 1978 uses the hull's own; this is a typical one).
const FORM_FACTOR: f32 = 1.1;

/// Wetted area of the solid cells' skin: their faces open to the fluid, less the staircase's
/// excess (a slanted surface shows about 1.3 times its area in cube faces).
fn wetted_area(v: &Voxels) -> f32 {
    let [nx, ny, nz] = v.size;
    let mut faces = 0usize;
    for z in 1..nz.saturating_sub(1) {
        for y in 1..ny.saturating_sub(1) {
            for x in 1..nx.saturating_sub(1) {
                if !v.at(x, y, z) {
                    continue;
                }
                for (dx, dy, dz) in [
                    (1, 0, 0),
                    (-1, 0, 0),
                    (0, 1, 0),
                    (0, -1, 0),
                    (0, 0, 1),
                    (0, 0, -1),
                ] {
                    let (a, b, c) = (
                        (x as i32 + dx) as usize,
                        (y as i32 + dy) as usize,
                        (z as i32 + dz) as usize,
                    );
                    if !v.at(a, b, c) {
                        faces += 1;
                    }
                }
            }
        }
    }
    faces as f32 * v.cell * v.cell / 1.3
}

const PAINT: Paint = Paint {
    own: 0xffffff,
    primary: 0xffffff,
    secondary: 0xffffff,
    accent: 0xffffff,
    trim: 0xffffff,
};

/// The craft's surface as triangles in the craft frame (spinning rotors left out: they are
/// discs of moving blades, not walls).
pub fn triangles(placed: &[Placed]) -> Vec<[Vec3; 3]> {
    surface(placed)
        .into_iter()
        .map(|t| t.map(|(p, _)| p))
        .collect()
}

/// [`triangles`] with each corner's drawn normal: (position, normal) in the craft frame.
pub fn surface(placed: &[Placed]) -> Vec<[(Vec3, Vec3); 3]> {
    let mut out = Vec::new();
    let mut push = |p: &Placed, mesh: &engine_render::Mesh, offset: Vec3| {
        for t in mesh.indices.as_chunks::<3>().0 {
            let v = |i: u32| {
                let vx = &mesh.vertices[i as usize];
                let a = Vec3::from(vx.position) + offset;
                let at = p.to_craft(a);
                let n = (p.to_craft(a + Vec3::from(vx.normal)) - at).normalize_or_zero();
                (at, n)
            };
            // A mirrored part's triangles turn inside out: wind them back.
            if p.mirrored {
                out.push([v(t[0]), v(t[2]), v(t[1])]);
            } else {
                out.push([v(t[0]), v(t[1]), v(t[2])]);
            }
        }
    };
    for p in placed {
        let drawn = parts::draw(p.kind, &p.params, PAINT, Context::default());
        for pc in &drawn.fixed {
            push(p, &pc.mesh, Vec3::ZERO);
        }
        for m in &drawn.movers {
            match m {
                // Folding legs and fins meet the tunnel's air folded, as drawn.
                Mover::Surface { pieces, .. } | Mover::Swing { pieces, .. } => {
                    for pc in pieces {
                        push(p, &pc.mesh, Vec3::ZERO);
                    }
                }
                Mover::Strut { .. } | Mover::Link { .. } => {}
                Mover::Wheel { center, pieces, .. } => {
                    for pc in pieces {
                        push(p, &pc.mesh, *center);
                    }
                }
                Mover::Prop { .. } => {}
            }
        }
    }
    out
}

/// A stable hash of everything that shapes the craft (not its paint).
pub fn shape_hash(design: &CraftDesign) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ design.kind as u64;
    for p in &design.parts {
        let mut x = (p.part as u64) ^ ((p.id as u64) << 16);
        if let Ok(s) =
            serde_json::to_string(&(&p.parent, &p.params, &p.attach, &p.symmetry, &p.shape))
        {
            for b in s.bytes() {
                x ^= b as u64;
                x = x.wrapping_mul(0x0100_0000_01b3);
            }
        }
        h ^= x;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// How fine and how long a run is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quality {
    /// Cells along the craft's longest side.
    pub cells: usize,
    /// Flow-throughs of the box before the first angle is measured.
    pub settle: f32,
    /// Flow-throughs between angles.
    pub between: f32,
    /// Flow-throughs averaged at each angle.
    pub average: f32,
}

impl Quality {
    /// Quick look: ~40 cells along the craft.
    pub const QUICK: Quality = Quality {
        cells: 40,
        settle: 1.6,
        between: 0.6,
        average: 0.4,
    };
    /// Standard: ~64 cells.
    pub const STANDARD: Quality = Quality {
        cells: 64,
        settle: 2.0,
        between: 0.8,
        average: 0.5,
    };
    /// Fine: ~96 cells (the GPU when there is one).
    pub const FINE: Quality = Quality {
        cells: 96,
        settle: 2.2,
        between: 1.0,
        average: 0.6,
    };
    /// Flight grade: ~160 cells, fine enough to fly on (GPU: about 10 to 20 million cells).
    pub const FLIGHT: Quality = Quality {
        cells: 160,
        settle: 2.4,
        between: 1.0,
        average: 0.6,
    };
}

/// What to measure.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// The fluid.
    pub medium: Medium,
    /// Speed of the craft through it, m/s.
    pub speed: f32,
    /// Angles of attack, degrees.
    pub alpha_deg: Vec<f32>,
    /// Sideslip angles, degrees (zero and positive: the craft is symmetric).
    pub beta_deg: Vec<f32>,
    /// A moving floor under the craft (cars).
    pub floor: bool,
    /// The hull below this height is in water, mirrored above it (boats).
    pub waterline: Option<f32>,
    /// Resolution and run length.
    pub quality: Quality,
    /// Run on the GPU when there is one.
    pub gpu: bool,
}

impl Plan {
    /// The usual plan for a craft: planes and airships sweep angle of attack in air, cars
    /// run on a rolling road, boats go in the towing tank.
    pub fn for_design(design: &CraftDesign, quality: Quality) -> Self {
        let st = stats::stats(design);
        let placed = super::resolve(design);
        // The hull's keel (screws and rudders hang below it).
        let keel = placed
            .iter()
            .filter(|p| p.kind == super::catalog::PartKind::Hull)
            .map(|p| p.craft_bounds().0.y)
            .fold(f32::MAX, f32::min);
        let keel = if keel == f32::MAX {
            bounds(&placed).0.y
        } else {
            keel
        };
        let gpu = quality.cells >= Quality::FINE.cells;
        match design.kind {
            CraftKind::Car => Self {
                medium: Medium::air_sea_level(),
                speed: 40.0,
                alpha_deg: vec![0.0],
                beta_deg: vec![0.0, 6.0],
                floor: true,
                waterline: None,
                quality,
                gpu,
            },
            CraftKind::Boat => {
                let draft = st.number("draft").unwrap_or(0.4);
                Self {
                    medium: Medium::sea(),
                    speed: 8.0,
                    alpha_deg: vec![0.0],
                    beta_deg: vec![0.0, 6.0],
                    floor: false,
                    waterline: Some(keel + draft),
                    quality,
                    gpu,
                }
            }
            _ => Self {
                medium: Medium::air_sea_level(),
                speed: st
                    .number("stall_mps")
                    .map_or(40.0, |s| (s * 1.6).clamp(20.0, 120.0)),
                alpha_deg: vec![-4.0, 0.0, 4.0, 8.0, 12.0, 16.0],
                beta_deg: vec![0.0, 8.0],
                floor: false,
                waterline: None,
                quality,
                gpu,
            },
        }
    }

    /// How many angles it measures.
    pub fn points(&self) -> usize {
        self.alpha_deg.len() * self.beta_deg.len()
    }
}

/// A measurement in progress: call [`Tunnel::advance`] until it says it is done.
pub struct Tunnel {
    /// What it measures.
    pub plan: Plan,
    /// The craft's cells.
    pub voxels: Voxels,
    lattice: Lattice,
    /// Where it runs: the GPU's name, or CPU.
    backend: String,
    u_lat: f32,
    /// Lattice steps per flow-through of the box.
    flow_through: u32,
    about: Vec3,
    area: f32,
    length: f32,
    reynolds: f32,
    /// The Reynolds number at full scale, in the real medium.
    real_reynolds: f32,
    /// Wetted area of the cells' skin, m² (both halves of a double body).
    wetted: f32,
    shape_hash: u64,
    /// (alpha index, beta index) being measured.
    point: usize,
    /// Steps left in this point's settling, then averaging.
    settle_left: u32,
    average_left: u32,
    coeffs: Vec<[f32; 6]>,
    steps_total: u64,
    steps_done: u64,
}

/// Where a run stands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Progress {
    /// 0..1.
    pub fraction: f32,
    /// Angles measured so far.
    pub points_done: usize,
    /// Of this many.
    pub points: usize,
    /// Cells in the box.
    pub cells: usize,
}

impl Tunnel {
    /// Set up the box around `design` for `plan`.
    pub fn new(design: &CraftDesign, plan: Plan) -> Self {
        let placed = super::resolve(design);
        let st = stats::stats(design);
        let mut tris = triangles(&placed);
        let (lo, hi) = bounds(&placed);
        let size = (hi - lo).max(Vec3::splat(0.1));
        // For a boat, keep only the hull's underwater part and mirror it above the waterline.
        let (lo, hi) = if let Some(wl) = plan.waterline {
            tris.retain(|t| t.iter().any(|v| v.y <= wl));
            let mirrored: Vec<[Vec3; 3]> = tris
                .iter()
                .map(|t| t.map(|v| Vec3::new(v.x, 2.0 * wl - v.y.min(wl), v.z)))
                .collect();
            for t in &mut tris {
                for v in t.iter_mut() {
                    v.y = v.y.min(wl);
                }
            }
            tris.extend(mirrored);
            let depth = wl - lo.y;
            (
                Vec3::new(lo.x, wl - depth, lo.z),
                Vec3::new(hi.x, wl + depth, hi.z),
            )
        } else {
            (lo, hi)
        };
        let longest = size.max_element();
        let cell = longest / plan.quality.cells as f32;
        // The box: room ahead, a longer wake behind, room around (the floor right under a
        // car's wheels).
        // Room around grows with the craft's cross-section, so the flow it pushes aside is
        // not squeezed (a crowded box overstates drag and a car's underbody suction).
        let ext = hi - lo;
        let side = (ext.x * 1.5).clamp(longest * 0.3, longest * 0.6);
        let up = (ext.y * 2.0).clamp(longest * 0.3, longest * 0.6);
        let ahead = longest * 0.45;
        let behind = longest * 1.0;
        let floor_y = lo.y - cell * 0.5;
        let box_lo = Vec3::new(
            lo.x - side,
            if plan.floor {
                floor_y - cell
            } else {
                lo.y - up
            },
            lo.z - ahead,
        );
        let box_hi = Vec3::new(hi.x + side, hi.y + up, hi.z + behind);
        let dims = ((box_hi - box_lo) / cell).ceil();
        // Crafts are mirror-symmetric about x = 0: lay the cells out symmetric about it too,
        // or the staircase differs left and right and a straight-ahead run reads a side force.
        let half = ((lo.x.abs().max(hi.x.abs()) + side) / cell).ceil();
        let box_lo = Vec3::new(-half * cell, box_lo.y, box_lo.z);
        let n = [
            2 * half as usize + 1,
            dims.y as usize + 1,
            dims.z as usize + 1,
        ];
        let voxels = voxelize(&tris, box_lo, cell, n);
        let u_lat = 0.08;
        let wing = st
            .number("wing_area")
            .filter(|a| *a > 0.1 && design.kind == CraftKind::Plane);
        let area = wing.unwrap_or_else(|| voxels.frontal_area(2).max(0.01));
        // Mean chord: wing area over span (the craft's width).
        let length = match wing {
            Some(a) => (a / size.x.max(0.5)).max(0.1),
            None => size.z,
        };
        let reynolds = plan.medium.reynolds(plan.speed, size.z);
        let viscosity = viscosity_for(reynolds, size.z / cell, u_lat);
        let mp = stats::mass_props(&placed);
        let about = mp.com;
        let setup = Setup {
            size: n,
            u_inf: air_direction(
                plan.alpha_deg[0].to_radians(),
                plan.beta_deg[0].to_radians(),
            ) * u_lat,
            viscosity,
            smagorinsky: 0.16,
            floor: plan.floor,
            sponge: (n[2] / 14).clamp(3, 10),
            moment_about: voxels.to_cell(about),
        };
        let vx = &voxels;
        let mut lattice = Lattice::new(setup, |x, y, z| vx.at(x, y, z));
        let backend = if plan.gpu {
            match lattice.use_gpu() {
                Ok(name) => name,
                Err(e) => format!("CPU ({e})"),
            }
        } else {
            "CPU".to_string()
        };
        let flow_through = (n[2] as f32 / u_lat) as u32;
        let q = plan.quality;
        let points = plan.points();
        let per_point = ((q.between + q.average) * flow_through as f32) as u64;
        let steps_total = (q.settle * flow_through as f32) as u64 + per_point * points as u64;
        let resolved = u_lat * size.z / cell / viscosity;
        let wetted = wetted_area(&voxels);
        Self {
            settle_left: (q.settle * flow_through as f32) as u32,
            average_left: (q.average * flow_through as f32) as u32,
            plan,
            voxels,
            lattice,
            backend,
            u_lat,
            flow_through,
            about,
            area,
            length,
            reynolds: resolved.min(reynolds),
            real_reynolds: reynolds,
            wetted,
            shape_hash: shape_hash(design),
            point: 0,
            coeffs: Vec::new(),
            steps_total,
            steps_done: 0,
        }
    }

    /// The flow solver (for pictures: streamlines, pressure).
    pub fn lattice(&self) -> &Lattice {
        &self.lattice
    }

    /// Where the run stands.
    pub fn progress(&self) -> Progress {
        let [nx, ny, nz] = self.voxels.size;
        Progress {
            fraction: (self.steps_done as f32 / self.steps_total.max(1) as f32).min(1.0),
            points_done: self.coeffs.len(),
            points: self.plan.points(),
            cells: nx * ny * nz,
        }
    }

    /// Is every angle measured?
    pub fn done(&self) -> bool {
        self.coeffs.len() >= self.plan.points()
    }

    /// Run up to `steps` lattice steps.
    pub fn advance(&mut self, mut steps: u32) {
        while steps > 0 && !self.done() {
            if self.settle_left > 0 {
                let k = self.settle_left.min(steps);
                self.lattice.run(k, false);
                self.settle_left -= k;
                steps -= k;
                self.steps_done += k as u64;
                if self.settle_left == 0 {
                    self.lattice.reset_mean();
                }
                continue;
            }
            let k = self.average_left.min(steps);
            self.lattice.run(k, true);
            self.average_left -= k;
            steps -= k;
            self.steps_done += k as u64;
            if self.average_left == 0 {
                self.finish_point();
            }
        }
    }

    fn finish_point(&mut self) {
        let load = self.lattice.mean_load();
        let cell = self.voxels.cell;
        let a_lat = self.area / (cell * cell);
        let l_lat = self.length / cell;
        let q = 0.5 * self.u_lat * self.u_lat;
        let mut c = [0.0f32; 6];
        let f = load.force / (q * a_lat);
        let m = load.moment / (q * a_lat * l_lat);
        // Scale the skin friction to full size, as a towing tank does with its models (ITTC
        // 1978): the grid's boundary layer is that of its resolved Reynolds number, much
        // thicker than the real one, so take the friction line's difference off along the flow.
        let nb = self.plan.beta_deg.len();
        let i = self.coeffs.len();
        let (a, b) = (self.plan.alpha_deg[i / nb], self.plan.beta_deg[i % nb]);
        let flow = air_direction(a.to_radians(), b.to_radians());
        let dcf = skin_friction(self.real_reynolds) - skin_friction(self.reynolds);
        let f = f + flow * (FORM_FACTOR * dcf * self.wetted / self.area);
        // A double body has twice the hull: half of it is the boat.
        let k = if self.plan.waterline.is_some() {
            0.5
        } else {
            1.0
        };
        c[0] = f.x * k;
        c[1] = f.y * k;
        c[2] = f.z * k;
        c[3] = m.x * k;
        c[4] = m.y * k;
        c[5] = m.z * k;
        self.coeffs.push(c);
        if self.done() {
            return;
        }
        // Next angle: turn the free stream and let the flow follow.
        let nb = self.plan.beta_deg.len();
        let i = self.coeffs.len();
        let (a, b) = (self.plan.alpha_deg[i / nb], self.plan.beta_deg[i % nb]);
        let u = air_direction(a.to_radians(), b.to_radians()) * self.u_lat;
        self.lattice.set_free_stream(u);
        let q = self.plan.quality;
        self.settle_left = (q.between * self.flow_through as f32) as u32;
        self.average_left = (q.average * self.flow_through as f32) as u32;
        self.point = i;
    }

    /// The measured map (complete once [`Tunnel::done`]).
    pub fn map(&self) -> AeroMap {
        AeroMap {
            area: self.area,
            length: self.length,
            about: self.about,
            alpha_deg: self.plan.alpha_deg.clone(),
            beta_deg: self.plan.beta_deg.clone(),
            coeffs: self.coeffs.clone(),
            floor: self.plan.floor,
            shape_hash: self.shape_hash,
            reynolds: self.reynolds,
            cells: self.plan.quality.cells as u32,
        }
    }

    /// Smoke streamlines from a rake ahead of the craft, in the craft frame: `rows` × `cols`
    /// seeds across the craft's front.
    pub fn streamlines(&self, rows: usize, cols: usize) -> Vec<Vec<Vec3>> {
        let v = &self.voxels;
        let [nx, ny, nz] = v.size;
        // The craft's extent in cells.
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for z in 0..nz {
            for y in 0..ny {
                for x in 0..nx {
                    if v.at(x, y, z) {
                        let p = Vec3::new(x as f32, y as f32, z as f32);
                        lo = lo.min(p);
                        hi = hi.max(p);
                    }
                }
            }
        }
        if lo.x > hi.x {
            return Vec::new();
        }
        let z0 = (lo.z - (hi.z - lo.z) * 0.15).max(2.0);
        let mut out = Vec::new();
        for r in 0..rows {
            for c in 0..cols {
                let fx = (c as f32 + 0.5) / cols as f32;
                let fy = (r as f32 + 0.5) / rows as f32;
                let seed = Vec3::new(
                    lo.x - 1.0 + (hi.x - lo.x + 2.0) * fx,
                    lo.y - 0.5 + (hi.y - lo.y + 1.0) * fy,
                    z0,
                );
                let line = self.lattice.streamline(seed, 0.5, nz * 3);
                if line.len() > 4 {
                    out.push(line.iter().map(|p| v.to_world(*p)).collect());
                }
            }
        }
        out
    }

    /// Pressure coefficient at a point on the craft's surface (craft frame): the nearest
    /// fluid cell's.
    pub fn pressure_at(&self, p: Vec3) -> f32 {
        let v = &self.voxels;
        let c = v.to_cell(p);
        let [nx, ny, nz] = v.size;
        let mut best = (f32::MAX, 0.0);
        for dz in -2i32..=2 {
            for dy in -2i32..=2 {
                for dx in -2i32..=2 {
                    let x = c.x.round() as i32 + dx;
                    let y = c.y.round() as i32 + dy;
                    let z = c.z.round() as i32 + dz;
                    if x < 1
                        || y < 1
                        || z < 1
                        || x >= nx as i32 - 1
                        || y >= ny as i32 - 1
                        || z >= nz as i32 - 1
                    {
                        continue;
                    }
                    let (x, y, z) = (x as usize, y as usize, z as usize);
                    if v.at(x, y, z) {
                        continue;
                    }
                    let d = (Vec3::new(x as f32, y as f32, z as f32) - c).length_squared();
                    if d < best.0 {
                        best = (d, self.lattice.pressure_coefficient(x, y, z));
                    }
                }
            }
        }
        best.1
    }

    /// Turn the flow to angle of attack `alpha_deg` and sideslip `beta_deg` and let it settle
    /// for `flow_throughs` of the box (for pictures once the sweep is done).
    pub fn show_flow(&mut self, alpha_deg: f32, beta_deg: f32, flow_throughs: f32) {
        let u = air_direction(alpha_deg.to_radians(), beta_deg.to_radians()) * self.u_lat;
        self.lattice.set_free_stream(u);
        self.lattice
            .run((flow_throughs * self.flow_through as f32) as u32, false);
        self.lattice.sync();
    }

    /// Where it runs: the GPU's name, or CPU.
    pub fn backend(&self) -> &str {
        &self.backend
    }

    /// Flow speed at a point (craft frame) over the free stream's.
    pub fn speed_at(&self, p: Vec3) -> f32 {
        self.lattice.velocity_at(self.voxels.to_cell(p)).length() / self.u_lat
    }

    /// The craft's reference area, length and the Reynolds number the grid resolved.
    pub fn reference(&self) -> (f32, f32, f32) {
        (self.area, self.length, self.reynolds)
    }

    /// The medium it runs in.
    pub fn medium(&self) -> &Medium {
        &self.plan.medium
    }

    /// Is it a towing-tank run (water)?
    pub fn in_water(&self) -> bool {
        self.plan.medium.kind == FluidKind::Water
    }
}

/// Measure `design` with `plan` in one go (blocking). For tools and tests; the creator runs a
/// [`Tunnel`] a slice at a time.
pub fn measure(design: &CraftDesign, plan: Plan) -> AeroMap {
    let mut t = Tunnel::new(design, plan);
    while !t.done() {
        t.advance(500);
    }
    t.map()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::presets;

    /// Every non-rocket preset voxelizes into one solid craft that fills a sensible share of
    /// its bounding box.
    #[test]
    fn presets_voxelize() {
        for (name, d) in presets::all() {
            if d.kind.vertical() {
                continue;
            }
            let t = Tunnel::new(&d, Plan::for_design(&d, Quality::QUICK));
            let solid = t.voxels.count();
            let p = t.progress();
            println!(
                "{name}: {} cells, {solid} solid, {} links, area {:.2} m²",
                p.cells,
                t.lattice().surface_links(),
                t.area
            );
            assert!(solid > 50, "{name}: {solid}");
            assert!(p.cells < 2_000_000, "{name}: {}", p.cells);
        }
    }
}

#[cfg(test)]
mod measure_tests {
    use super::*;
    use crate::craft::presets;

    /// Prints the measured maps (slow: `--ignored --nocapture`).
    #[test]
    #[ignore]
    fn print_measurements() {
        let only = std::env::var("TUNNEL_ONLY").unwrap_or_else(|_| "coupe,prop_plane".into());
        for (name, d) in presets::all() {
            if !only.split(',').any(|o| o == name) {
                continue;
            }
            let t0 = std::time::Instant::now();
            let q = match std::env::var("TUNNEL_Q").as_deref() {
                Ok("std") => Quality::STANDARD,
                Ok("fine") => Quality::FINE,
                Ok("flight") => Quality::FLIGHT,
                _ => Quality::QUICK,
            };
            let plan = Plan::for_design(&d, q);
            let speed = plan.speed;
            let rho = plan.medium.density;
            let mut t = Tunnel::new(&d, plan);
            let cells = t.progress().cells;
            while !t.done() {
                t.advance(500);
            }
            let m = t.map();
            let secs = t0.elapsed().as_secs_f32();
            println!(
                "{name}: {cells} cells, {secs:.0} s, area {:.2} m², length {:.2} m, Re {:.0}",
                m.area, m.length, m.reynolds
            );
            for (i, a) in m.alpha_deg.iter().enumerate() {
                for (j, b) in m.beta_deg.iter().enumerate() {
                    let c = m.coeffs[i * m.beta_deg.len() + j];
                    let dir = crate::aeromap::air_direction(a.to_radians(), b.to_radians());
                    let f = Vec3::new(c[0], c[1], c[2]);
                    let drag = f.dot(dir);
                    let lift = (f - dir * drag).y;
                    println!(
                        "  α {a:5.1} β {b:4.1}: CL {lift:6.3} CD {drag:6.3} | C {:6.3} {:6.3} {:6.3} | Cm {:6.3} {:6.3} {:6.3} | drag {:.0} N at {speed:.0} m/s",
                        c[0],
                        c[1],
                        c[2],
                        c[3],
                        c[4],
                        c[5],
                        drag * 0.5 * rho * speed * speed * m.area
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod slice_tests {
    use super::*;
    use crate::craft::presets;

    /// Prints the coupe's middle slice (`--ignored --nocapture`).
    #[test]
    #[ignore]
    fn print_slice() {
        let name = std::env::var("TUNNEL_ONLY").unwrap_or_else(|_| "coupe".into());
        let d = presets::by_name(&name).unwrap();
        let t = Tunnel::new(&d, Plan::for_design(&d, Quality::QUICK));
        let [nx, ny, nz] = t.voxels.size;
        let x = std::env::var("SLICE_X")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(nx / 2);
        for y in (0..ny).rev() {
            let row: String = (0..nz)
                .map(|z| match t.lattice().cell(x, y, z) {
                    crate::fluid::lbm::Cell::Solid => '#',
                    crate::fluid::lbm::Cell::Floor => '=',
                    crate::fluid::lbm::Cell::Far => '.',
                    _ => ' ',
                })
                .collect();
            println!("{row}");
        }
    }
}

#[cfg(test)]
mod cp_tests {
    use super::*;
    use crate::craft::presets;

    /// Prints Cp under and over the coupe (`--ignored --nocapture`).
    #[test]
    #[ignore]
    fn print_cp() {
        let d = presets::by_name("coupe").unwrap();
        let mut plan = Plan::for_design(&d, Quality::QUICK);
        plan.beta_deg = vec![0.0];
        plan.floor = std::env::var("NO_FLOOR").is_err();
        let mut t = Tunnel::new(&d, plan);
        while !t.done() {
            t.advance(500);
        }
        let l = t.lattice();
        let [nx, ny, nz] = t.voxels.size;
        let x = nx / 2;
        println!("force {:?}", l.mean_load());
        for y in (0..ny).rev().step_by(2) {
            let row: String = (0..nz)
                .step_by(1)
                .map(|z| {
                    if t.voxels.at(x, y, z) {
                        '#'
                    } else {
                        let cp = l.pressure_coefficient(x, y, z);
                        let k = ((cp + 2.0) / 3.0 * 9.0).round().clamp(0.0, 9.0) as u8;
                        (b'0' + k) as char
                    }
                })
                .collect();
            println!("{row}");
        }
        let (rho, u) = l.sample(x, 2, nz / 3);
        println!("under: rho {rho} u {u}; inflow {:?}", l.setup().u_inf);
        let (rho, u) = l.sample(x, ny - 3, nz / 3);
        println!("top: rho {rho} u {u}");
    }
}
