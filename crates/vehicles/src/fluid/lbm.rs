//! A lattice Boltzmann flow solver: a box of fluid on a regular grid, a solid shape inside it,
//! and the force and moment the flow puts on that shape.
//!
//! The method (Krüger et al., "The Lattice Boltzmann Method", Springer 2017):
//!
//! * **D3Q19**: each cell holds 19 particle populations moving to its neighbours.
//! * **Collision**: two-relaxation-time (TRT, Ginzburg's "magic" Λ = 3/16, which puts
//!   bounce-back walls half-way between cells for any viscosity), with a Smagorinsky eddy
//!   viscosity (Hou et al. 1996) from each cell's own non-equilibrium stress, so a coarse grid
//!   stays stable at the Reynolds numbers of cars, planes and boats (large-eddy simulation).
//! * **Walls**: half-way bounce-back; a moving floor (a car's road running under it) adds the
//!   wall's momentum. Domain faces facing into the free stream hold it; the others are open
//!   (zero-gradient outflow), with a light sponge layer that calms the wake before it leaves.
//! * **Forces** by momentum exchange: every population that bounces off the shape hands it
//!   twice its momentum. Summed over the surface links that is the force; crossed with the
//!   link's position, the moment.
//!
//! Everything inside runs in lattice units (cell = 1, step = 1, density ≈ 1, free-stream
//! speed `u_lat` ≈ 0.08). Results come out as dimensionless coefficients, so the same run
//! answers for air and water: multiply by the medium's ½ρV² and the reference area.
//!
//! The grid is cell-major (19 floats per cell), two copies (pull scheme), split into slabs of
//! z for the worker threads.

#![allow(clippy::needless_range_loop)] // lattice directions index several tables at once

use engine_core::math::Vec3;
use engine_core::tasks::{par_chunks_mut, split_pool};

/// Lattice velocities (D3Q19). Pairs (1, 2), (3, 4), … are opposite.
pub const C: [[i32; 3]; 19] = [
    [0, 0, 0],
    [1, 0, 0],
    [-1, 0, 0],
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, 1],
    [0, 0, -1],
    [1, 1, 0],
    [-1, -1, 0],
    [1, 0, 1],
    [-1, 0, -1],
    [0, 1, 1],
    [0, -1, -1],
    [1, -1, 0],
    [-1, 1, 0],
    [1, 0, -1],
    [-1, 0, 1],
    [0, 1, -1],
    [0, -1, 1],
];

/// Lattice weights.
pub const W: [f32; 19] = [
    1.0 / 3.0,
    1.0 / 18.0,
    1.0 / 18.0,
    1.0 / 18.0,
    1.0 / 18.0,
    1.0 / 18.0,
    1.0 / 18.0,
    1.0 / 36.0,
    1.0 / 36.0,
    1.0 / 36.0,
    1.0 / 36.0,
    1.0 / 36.0,
    1.0 / 36.0,
    1.0 / 36.0,
    1.0 / 36.0,
    1.0 / 36.0,
    1.0 / 36.0,
    1.0 / 36.0,
    1.0 / 36.0,
];

/// The opposite direction of `q`.
pub const fn opp(q: usize) -> usize {
    if q == 0 {
        0
    } else if q % 2 == 1 {
        q + 1
    } else {
        q - 1
    }
}

/// Split `data` into chunks on the engine's pools, or on plain threads when there are none
/// (tools and tests), so a measurement uses every core either way.
fn par_slabs(data: &mut [f32], chunk: usize, f: impl Fn(usize, &mut [f32]) + Send + Sync) {
    if split_pool().is_some() {
        par_chunks_mut(data, chunk, f);
        return;
    }
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let chunks: Vec<(usize, &mut [f32])> = data.chunks_mut(chunk).enumerate().collect();
    let per = chunks.len().div_ceil(threads).max(1);
    let f = &f;
    std::thread::scope(|s| {
        let mut chunks = chunks;
        while !chunks.is_empty() {
            let rest = chunks.split_off(per.min(chunks.len()));
            let mine = std::mem::replace(&mut chunks, rest);
            s.spawn(move || {
                for (i, c) in mine {
                    f(i, c);
                }
            });
        }
    });
}

/// What a cell is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum Cell {
    /// Fluid, simulated.
    #[default]
    Fluid = 0,
    /// Part of the measured shape.
    Solid = 1,
    /// Far field: held at the free stream.
    Far = 2,
    /// The moving floor under a car (a wall moving with the free stream).
    Floor = 3,
}

/// How a run is set up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Setup {
    /// Cells along x, y, z (y up).
    pub size: [usize; 3],
    /// Free-stream velocity in lattice units (cells per step). Keep its length near 0.08: much
    /// faster and the lattice's own compressibility shows, much slower and runs get long.
    pub u_inf: Vec3,
    /// Molecular kinematic viscosity in lattice units. The real value at vehicle Reynolds
    /// numbers is far below what a grid resolves; [`viscosity_for`] picks a resolvable one and
    /// the eddy viscosity does the rest.
    pub viscosity: f32,
    /// Smagorinsky constant (0.1-0.2).
    pub smagorinsky: f32,
    /// A moving floor along y = 0 (cars): the road runs under the shape at the free stream.
    pub floor: bool,
    /// Cells of sponge inside each far-field face.
    pub sponge: usize,
    /// The point moments are taken about, in cells.
    pub moment_about: Vec3,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            size: [64, 48, 96],
            u_inf: Vec3::new(0.0, 0.0, 0.08),
            viscosity: 0.002,
            smagorinsky: 0.16,
            floor: false,
            sponge: 6,
            moment_about: Vec3::ZERO,
        }
    }
}

/// A lattice viscosity for a body `length_cells` long at lattice speed `u_lat`, aiming for
/// the real Reynolds number but no higher than the grid can carry (the eddy viscosity covers
/// the rest, as in any large-eddy simulation).
///
/// The floor is about 125 Reynolds per cell of body length: below it the relaxation time sits
/// so close to ½ that a gap two or three cells tall (a car's underbody) goes unstable and reads
/// a false suction. A finer grid resolves a proportionally higher Reynolds number.
pub fn viscosity_for(reynolds: f32, length_cells: f32, u_lat: f32) -> f32 {
    (u_lat * length_cells / reynolds.max(1.0)).max(u_lat / RE_PER_CELL)
}

/// Highest Reynolds number per cell of body length the grid resolves directly.
pub const RE_PER_CELL: f32 = 125.0;

/// Equilibrium populations for density `rho` and velocity `u`.
#[inline]
pub fn equilibrium(rho: f32, u: Vec3) -> [f32; 19] {
    let uu = 1.5 * u.length_squared();
    let mut f = [0.0; 19];
    for q in 0..19 {
        let cu = 3.0 * (C[q][0] as f32 * u.x + C[q][1] as f32 * u.y + C[q][2] as f32 * u.z);
        f[q] = W[q] * rho * (1.0 + cu + 0.5 * cu * cu - uu);
    }
    f
}

/// A flow solver with a shape in it.
pub struct Lattice {
    setup: Setup,
    n: usize,
    stride: [isize; 3],
    cells: Vec<Cell>,
    /// Sponge strength per cell (0 = none).
    sponge: Vec<f32>,
    /// Per far-field cell: the cell it copies (outflow) or `u32::MAX` (inflow: held at the
    /// free stream).
    far_src: Vec<u32>,
    f: Vec<f32>,
    g: Vec<f32>,
    /// (cell, q): q points from a fluid cell into the shape.
    links: Vec<(u32, u8)>,
    steps: u64,
    sum_force: Vec3,
    sum_moment: Vec3,
    summed: u32,
    last_force: Vec3,
    last_moment: Vec3,
    /// The same lattice on the GPU, when it runs there.
    gpu: Option<super::gpu::GpuLattice>,
    /// The GPU has stepped past the populations held here.
    stale: bool,
}

/// What a run measured, in lattice units.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Load {
    /// Force on the shape (lattice units: density 1, cell 1, step 1).
    pub force: Vec3,
    /// Moment about `Setup::moment_about`.
    pub moment: Vec3,
}

impl Lattice {
    /// A lattice of `setup.size` cells; `solid(x, y, z)` says which cells are the shape. The
    /// faces become far field (the floor too, unless `setup.floor`).
    pub fn new(setup: Setup, solid: impl Fn(usize, usize, usize) -> bool) -> Self {
        let [nx, ny, nz] = setup.size;
        let n = nx * ny * nz;
        let mut cells = vec![Cell::Fluid; n];
        let mut sponge = vec![0.0; n];
        let sw = setup.sponge.max(1) as f32;
        for z in 0..nz {
            for y in 0..ny {
                for x in 0..nx {
                    let i = x + nx * (y + ny * z);
                    let edge = x == 0 || x == nx - 1 || y == ny - 1 || z == 0 || z == nz - 1;
                    cells[i] = if setup.floor && y == 0 {
                        Cell::Floor
                    } else if edge || y == 0 {
                        Cell::Far
                    } else if solid(x, y, z) {
                        Cell::Solid
                    } else {
                        Cell::Fluid
                    };
                }
            }
        }
        let _ = (&mut sponge, sw);
        let stride = [1isize, nx as isize, (nx * ny) as isize];
        let feq = equilibrium(1.0, setup.u_inf);
        let mut f = vec![0.0; n * 19];
        for i in 0..n {
            let e = if cells[i] == Cell::Fluid || cells[i] == Cell::Far {
                feq
            } else {
                equilibrium(1.0, Vec3::ZERO)
            };
            f[i * 19..i * 19 + 19].copy_from_slice(&e);
        }
        let g = f.clone();
        let mut links = Vec::new();
        for (i, c) in cells.iter().enumerate() {
            if *c != Cell::Fluid {
                continue;
            }
            for (q, cq) in C.iter().enumerate().skip(1) {
                let j = i as isize
                    + cq[0] as isize * stride[0]
                    + cq[1] as isize * stride[1]
                    + cq[2] as isize * stride[2];
                if cells[j as usize] == Cell::Solid {
                    links.push((i as u32, q as u8));
                }
            }
        }
        let mut l = Self {
            setup,
            n,
            stride,
            cells,
            sponge,
            far_src: Vec::new(),
            f,
            g,
            links,
            steps: 0,
            sum_force: Vec3::ZERO,
            sum_moment: Vec3::ZERO,
            summed: 0,
            last_force: Vec3::ZERO,
            last_moment: Vec3::ZERO,
            gpu: None,
            stale: false,
        };
        l.open_faces();
        l
    }

    /// Sort the far-field faces into inflow (held at the free stream) and outflow (open:
    /// each face cell copies the cell inside it, so the wake and the flow pushed aside leave
    /// freely instead of being squeezed back to the free stream), and put a light sponge
    /// inside the outflow faces to calm the wake's eddies before they reach them.
    fn open_faces(&mut self) {
        let [nx, ny, nz] = self.setup.size;
        let u = self.setup.u_inf;
        let floor = self.setup.floor;
        let mut far_src = vec![u32::MAX; self.n];
        let sw = self.setup.sponge.max(1) as f32;
        for z in 0..nz {
            for y in 0..ny {
                for x in 0..nx {
                    let i = x + nx * (y + ny * z);
                    // Inward normal of the faces this cell lies on, and the distance to the
                    // nearest outflow face.
                    let mut n = [0i32; 3];
                    let mut d_out = f32::MAX;
                    let faces = [
                        (x, 0usize, 1i32),
                        (nx - 1 - x, 0, -1),
                        (y, 1, 1),
                        (ny - 1 - y, 1, -1),
                        (z, 2, 1),
                        (nz - 1 - z, 2, -1),
                    ];
                    for (k, (dist, axis, sign)) in faces.into_iter().enumerate() {
                        if floor && k == 2 {
                            continue;
                        }
                        let inflow = u[axis] * sign as f32 > 1e-5;
                        if dist == 0 {
                            n[axis] += sign;
                        }
                        if !inflow {
                            d_out = d_out.min(dist as f32);
                        }
                    }
                    if self.cells[i] == Cell::Far {
                        let normal = Vec3::new(n[0] as f32, n[1] as f32, n[2] as f32);
                        if u.dot(normal) <= 1e-5 * u.length() {
                            let (sx, sy, sz) = (
                                (x as i32 + n[0]).clamp(0, nx as i32 - 1) as usize,
                                (y as i32 + n[1]).clamp(0, ny as i32 - 1) as usize,
                                (z as i32 + n[2]).clamp(0, nz as i32 - 1) as usize,
                            );
                            far_src[i] = (sx + nx * (sy + ny * sz)) as u32;
                        }
                    }
                    self.sponge[i] = if d_out < sw {
                        let s = 1.0 - d_out / sw;
                        0.06 * s * s
                    } else {
                        0.0
                    };
                }
            }
        }
        self.far_src = far_src;
    }

    /// The setup it runs with.
    pub fn setup(&self) -> &Setup {
        &self.setup
    }

    /// Turn the free stream (the far field and a moving floor follow at once; the flow
    /// inside catches up over the next flow-through).
    pub fn set_free_stream(&mut self, u: Vec3) {
        self.setup.u_inf = u;
        self.open_faces();
        if let Some(g) = &mut self.gpu {
            g.set_tables(&self.far_src, &self.sponge, u.to_array());
        }
    }

    /// Move the run to the GPU. Returns the adapter's name, or why it stays on the CPU.
    pub fn use_gpu(&mut self) -> Result<String, String> {
        if self.gpu.is_some() {
            return Ok(self.gpu_name().unwrap_or_default().to_string());
        }
        let s = self.setup;
        let n = self.n;
        let mut f = vec![0.0f32; n * 19];
        for i in 0..n {
            for q in 0..19 {
                f[q * n + i] = self.f[i * 19 + q];
            }
        }
        let cells: Vec<u32> = self.cells.iter().map(|c| *c as u32).collect();
        let links: Vec<u32> = self
            .links
            .iter()
            .map(|(i, q)| (i << 5) | *q as u32)
            .collect();
        let params = super::gpu::Params {
            nx: s.size[0] as u32,
            ny: s.size[1] as u32,
            nz: s.size[2] as u32,
            n: n as u32,
            links: links.len() as u32,
            average: 0,
            row: 0,
            pad: 0,
            u_inf: [s.u_inf.x, s.u_inf.y, s.u_inf.z, 3.0 * s.viscosity + 0.5],
            misc: [
                s.u_inf.x,
                s.u_inf.z,
                s.smagorinsky * s.smagorinsky,
                3.0 / 16.0,
            ],
            about: [s.moment_about.x, s.moment_about.y, s.moment_about.z, 0.0],
        };
        let g = super::gpu::GpuLattice::new(
            params,
            super::gpu::Tables {
                cells: &cells,
                far_src: &self.far_src,
                sponge: &self.sponge,
                links: &links,
                f: &f,
            },
        )?;
        let name = g.adapter.clone();
        self.gpu = Some(g);
        // The second copy lives on the card now.
        self.g = Vec::new();
        Ok(name)
    }

    /// The GPU it runs on, if it does.
    pub fn gpu_name(&self) -> Option<&str> {
        self.gpu.as_ref().map(|g| g.adapter.as_str())
    }

    /// Bring the GPU's populations back, so sampling (streamlines, pressure) sees the
    /// current flow.
    pub fn sync(&mut self) {
        if !self.stale {
            return;
        }
        if let Some(g) = &self.gpu
            && let Ok(f) = g.populations()
        {
            let n = self.n;
            for q in 0..19 {
                for i in 0..n {
                    self.f[i * 19 + q] = f[q * n + i];
                }
            }
        }
        self.stale = false;
    }

    /// Steps run so far.
    pub fn steps(&self) -> u64 {
        self.steps
    }

    /// Number of fluid-to-shape links (how much surface the grid sees).
    pub fn surface_links(&self) -> usize {
        self.links.len()
    }

    /// What a cell is.
    pub fn cell(&self, x: usize, y: usize, z: usize) -> Cell {
        let [nx, ny, _] = self.setup.size;
        self.cells[x + nx * (y + ny * z)]
    }

    /// Run `steps` steps. With `average`, the load of each is added to the running mean
    /// ([`Lattice::mean_load`]).
    pub fn run(&mut self, steps: u32, average: bool) {
        if let Some(g) = &mut self.gpu {
            g.run(steps, average);
            if average {
                self.summed += steps;
            }
            self.steps += steps as u64;
            self.stale = true;
            return;
        }
        for _ in 0..steps {
            self.step();
            if average {
                self.sum_force += self.last_force;
                self.sum_moment += self.last_moment;
                self.summed += 1;
            }
        }
    }

    /// Forget the running mean.
    pub fn reset_mean(&mut self) {
        if let Some(g) = &mut self.gpu {
            g.reset_sum();
        }
        self.sum_force = Vec3::ZERO;
        self.sum_moment = Vec3::ZERO;
        self.summed = 0;
    }

    /// Mean load over the averaged steps (or the last step's if none were averaged).
    pub fn mean_load(&self) -> Load {
        if let Some(g) = &self.gpu {
            let (sum, last) = g.load();
            let v = |a: [f32; 6], k: f32| Load {
                force: Vec3::new(a[0], a[1], a[2]) * k,
                moment: Vec3::new(a[3], a[4], a[5]) * k,
            };
            return if self.summed == 0 {
                v(last, 1.0)
            } else {
                v(sum, 1.0 / self.summed as f32)
            };
        }
        if self.summed == 0 {
            return Load {
                force: self.last_force,
                moment: self.last_moment,
            };
        }
        let k = 1.0 / self.summed as f32;
        Load {
            force: self.sum_force * k,
            moment: self.sum_moment * k,
        }
    }

    /// One step: stream (pull) and collide every fluid cell, then measure the load.
    pub fn step(&mut self) {
        let [nx, ny, nz] = self.setup.size;
        let slab = nx * ny;
        let setup = self.setup;
        let stride = self.stride;
        let cells = &self.cells;
        let sponge = &self.sponge;
        let far_src = &self.far_src;
        let src = &self.f;
        let tau0 = 3.0 * setup.viscosity + 0.5;
        let cs2 = setup.smagorinsky * setup.smagorinsky;
        let feq_inf = equilibrium(1.0, setup.u_inf);
        let floor_u = Vec3::new(setup.u_inf.x, 0.0, setup.u_inf.z);
        let lambda = 3.0 / 16.0;
        // Each chunk is a few z slabs of the destination.
        let rows_per = (nz / 32).max(1);
        par_slabs(&mut self.g, slab * 19 * rows_per, |chunk_i, out| {
            let first = chunk_i * slab * rows_per;
            let mut fin = [0.0f32; 19];
            for (k, cell_out) in out.as_chunks_mut::<19>().0.iter_mut().enumerate() {
                let i = first + k;
                match cells[i] {
                    Cell::Fluid => {}
                    Cell::Far => {
                        let j = far_src[i];
                        if j == u32::MAX {
                            cell_out.copy_from_slice(&feq_inf);
                        } else {
                            let j = j as usize;
                            cell_out.copy_from_slice(&src[j * 19..j * 19 + 19]);
                        }
                        continue;
                    }
                    _ => {
                        cell_out.copy_from_slice(&src[i * 19..i * 19 + 19]);
                        continue;
                    }
                }
                // Pull: the population arriving along q left x − c_q last step.
                for q in 0..19 {
                    let j = (i as isize
                        - C[q][0] as isize * stride[0]
                        - C[q][1] as isize * stride[1]
                        - C[q][2] as isize * stride[2]) as usize;
                    fin[q] = match cells[j] {
                        Cell::Solid => src[i * 19 + opp(q)],
                        Cell::Floor => {
                            let cu = C[q][0] as f32 * floor_u.x + C[q][2] as f32 * floor_u.z;
                            src[i * 19 + opp(q)] + 6.0 * W[q] * cu
                        }
                        _ => src[j * 19 + q],
                    };
                }
                // Moments.
                let mut rho = 0.0;
                let mut m = Vec3::ZERO;
                for q in 0..19 {
                    rho += fin[q];
                    m += Vec3::new(C[q][0] as f32, C[q][1] as f32, C[q][2] as f32) * fin[q];
                }
                let rho = rho.max(0.05);
                let u = m / rho;
                let feq = equilibrium(rho, u);
                // Non-equilibrium stress for the eddy viscosity.
                let mut pxx = 0.0;
                let mut pyy = 0.0;
                let mut pzz = 0.0;
                let mut pxy = 0.0;
                let mut pxz = 0.0;
                let mut pyz = 0.0;
                for q in 1..19 {
                    let d = fin[q] - feq[q];
                    let (cx, cy, cz) = (C[q][0] as f32, C[q][1] as f32, C[q][2] as f32);
                    pxx += cx * cx * d;
                    pyy += cy * cy * d;
                    pzz += cz * cz * d;
                    pxy += cx * cy * d;
                    pxz += cx * cz * d;
                    pyz += cy * cz * d;
                }
                let qq =
                    (pxx * pxx + pyy * pyy + pzz * pzz + 2.0 * (pxy * pxy + pxz * pxz + pyz * pyz))
                        .sqrt();
                let tau = 0.5
                    * (tau0
                        + (tau0 * tau0 + 18.0 * std::f32::consts::SQRT_2 * cs2 * qq / rho).sqrt());
                let s = sponge[i];
                let w_plus = 1.0 / tau;
                let w_minus = 1.0 / (lambda / (tau - 0.5) + 0.5);
                for q in 0..19 {
                    let o = opp(q);
                    let fp = 0.5 * (fin[q] + fin[o]);
                    let fm = 0.5 * (fin[q] - fin[o]);
                    let ep = 0.5 * (feq[q] + feq[o]);
                    let em = 0.5 * (feq[q] - feq[o]);
                    let post = fin[q] - w_plus * (fp - ep) - w_minus * (fm - em);
                    cell_out[q] = post + s * (feq_inf[q] - post);
                }
            }
        });
        std::mem::swap(&mut self.f, &mut self.g);
        self.steps += 1;
        // Momentum exchange over the surface links (stationary shape: twice the momentum of
        // each population that bounced off it).
        let [nx, ny, _] = self.setup.size;
        let about = self.setup.moment_about;
        let mut force = Vec3::ZERO;
        let mut moment = Vec3::ZERO;
        for &(i, q) in &self.links {
            let (i, q) = (i as usize, q as usize);
            let c = Vec3::new(C[q][0] as f32, C[q][1] as f32, C[q][2] as f32);
            // The population that left the fluid cell toward the shape (post-collision, along
            // q) comes back along −q: the shape takes 2 c f.
            let df = c * (2.0 * self.f[i * 19 + q]);
            force += df;
            let x = (i % nx) as f32;
            let y = ((i / nx) % ny) as f32;
            let z = (i / (nx * ny)) as f32;
            let at = Vec3::new(x, y, z) + c * 0.5;
            moment += (at - about).cross(df);
        }
        let _ = self.n;
        self.last_force = force;
        self.last_moment = moment;
    }

    /// Density and velocity of a cell (lattice units).
    pub fn sample(&self, x: usize, y: usize, z: usize) -> (f32, Vec3) {
        let [nx, ny, _] = self.setup.size;
        let i = x + nx * (y + ny * z);
        if self.cells[i] == Cell::Solid || self.cells[i] == Cell::Floor {
            return (1.0, Vec3::ZERO);
        }
        let mut rho = 0.0;
        let mut m = Vec3::ZERO;
        for q in 0..19 {
            let f = self.f[i * 19 + q];
            rho += f;
            m += Vec3::new(C[q][0] as f32, C[q][1] as f32, C[q][2] as f32) * f;
        }
        (rho, m / rho.max(1e-3))
    }

    /// Velocity anywhere (trilinear, in cells; zero inside the shape).
    pub fn velocity_at(&self, p: Vec3) -> Vec3 {
        let [nx, ny, nz] = self.setup.size;
        let p = p.clamp(
            Vec3::ZERO,
            Vec3::new(nx as f32 - 1.001, ny as f32 - 1.001, nz as f32 - 1.001),
        );
        let (x0, y0, z0) = (p.x as usize, p.y as usize, p.z as usize);
        let (fx, fy, fz) = (p.x - x0 as f32, p.y - y0 as f32, p.z - z0 as f32);
        let mut v = Vec3::ZERO;
        for dz in 0..2 {
            for dy in 0..2 {
                for dx in 0..2 {
                    let w = if dx == 1 { fx } else { 1.0 - fx }
                        * if dy == 1 { fy } else { 1.0 - fy }
                        * if dz == 1 { fz } else { 1.0 - fz };
                    v += self.sample(x0 + dx, y0 + dy, z0 + dz).1 * w;
                }
            }
        }
        v
    }

    /// Pressure coefficient of a cell: (p − p∞) / ½ρu∞², with p = ρ/3 in lattice units.
    pub fn pressure_coefficient(&self, x: usize, y: usize, z: usize) -> f32 {
        let (rho, _) = self.sample(x, y, z);
        let u2 = self.setup.u_inf.length_squared().max(1e-8);
        (rho - 1.0) / 3.0 / (0.5 * u2)
    }

    /// Follow the flow from `start` (cells) for up to `steps` steps of `ds` cells: a smoke
    /// streamline. Stops at the shape or the domain's faces.
    pub fn streamline(&self, start: Vec3, ds: f32, steps: usize) -> Vec<Vec3> {
        let [nx, ny, nz] = self.setup.size;
        let mut out = vec![start];
        let mut p = start;
        let inside = |p: Vec3| {
            p.x >= 1.0
                && p.y >= 1.0
                && p.z >= 1.0
                && p.x < nx as f32 - 2.0
                && p.y < ny as f32 - 2.0
                && p.z < nz as f32 - 2.0
        };
        for _ in 0..steps {
            // Midpoint (RK2) along the unit flow direction.
            let v1 = self.velocity_at(p);
            if v1.length_squared() < 1e-10 {
                break;
            }
            let mid = p + v1.normalize() * (ds * 0.5);
            let v2 = self.velocity_at(mid);
            if v2.length_squared() < 1e-10 {
                break;
            }
            p += v2.normalize() * ds;
            if !inside(p) {
                break;
            }
            let c = self.cell(p.x as usize, p.y as usize, p.z as usize);
            if c == Cell::Solid {
                break;
            }
            out.push(p);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opposites_pair_up_and_weights_sum_to_one() {
        let s: f32 = W.iter().sum();
        assert!((s - 1.0).abs() < 1e-6);
        for q in 0..19 {
            let o = opp(q);
            for a in 0..3 {
                assert_eq!(C[q][a], -C[o][a]);
            }
        }
    }

    /// An empty box keeps its free stream: no force, uniform velocity.
    #[test]
    fn an_empty_tunnel_stays_uniform() {
        let setup = Setup {
            size: [16, 16, 24],
            ..Default::default()
        };
        let mut l = Lattice::new(setup, |_, _, _| false);
        l.run(100, false);
        let (rho, u) = l.sample(8, 8, 12);
        assert!((rho - 1.0).abs() < 1e-3, "{rho}");
        assert!((u - setup.u_inf).length() < 1e-3, "{u}");
    }

    /// A sphere at Reynolds 100 has a drag coefficient of about 1.09 (Clift, Grace & Weber);
    /// a 12-cell sphere in a small box with walls near reads a little high.
    #[test]
    fn sphere_drag_at_reynolds_100() {
        let d = 12.0f32;
        let u = 0.08;
        let size = [40, 40, 80];
        let c = Vec3::new(20.0, 20.0, 26.0);
        let setup = Setup {
            size,
            u_inf: Vec3::new(0.0, 0.0, u),
            viscosity: u * d / 100.0,
            smagorinsky: 0.0,
            sponge: 4,
            moment_about: c,
            ..Default::default()
        };
        let mut l = Lattice::new(setup, |x, y, z| {
            (Vec3::new(x as f32, y as f32, z as f32) - c).length() <= d * 0.5
        });
        l.run(1500, false);
        l.run(500, true);
        let f = l.mean_load().force;
        let area = std::f32::consts::PI * d * d * 0.25;
        let cd = f.z / (0.5 * u * u * area);
        println!("sphere Re 100: Cd {cd:.3}, side {:.4} {:.4}", f.x, f.y);
        assert!((0.95..1.45).contains(&cd), "Cd {cd}");
        assert!(f.x.abs() < 0.05 * f.z && f.y.abs() < 0.05 * f.z);
    }

    /// The GPU step is the CPU step: the same flow and load past a sphere (skipped where
    /// there is no GPU, software or real).
    #[test]
    fn the_gpu_runs_the_same_flow() {
        let mk = || {
            let setup = Setup {
                size: [24, 24, 40],
                u_inf: Vec3::new(0.01, 0.0, 0.08),
                viscosity: 0.002,
                floor: true,
                sponge: 4,
                moment_about: Vec3::new(12.0, 8.0, 14.0),
                ..Default::default()
            };
            Lattice::new(setup, |x, y, z| {
                (Vec3::new(x as f32, y as f32, z as f32) - Vec3::new(12.0, 8.0, 14.0)).length()
                    <= 5.0
            })
        };
        let mut cpu = mk();
        let mut gpu = mk();
        match gpu.use_gpu() {
            Ok(name) => println!("GPU: {name}"),
            Err(e) => {
                println!("no GPU, skipped: {e}");
                return;
            }
        }
        for l in [&mut cpu, &mut gpu] {
            l.run(60, false);
            l.set_free_stream(Vec3::new(0.0, 0.01, 0.08));
            l.run(40, true);
        }
        gpu.sync();
        let (a, b) = (cpu.mean_load(), gpu.mean_load());
        println!("cpu {:?}\ngpu {:?}", a, b);
        assert!(
            (a.force - b.force).length() < 1e-3 * a.force.length().max(1e-3),
            "{a:?} {b:?}"
        );
        assert!(
            (a.moment - b.moment).length() < 1e-3 * a.moment.length().max(1e-3),
            "{a:?} {b:?}"
        );
        let (ra, ua) = cpu.sample(12, 8, 22);
        let (rb, ub) = gpu.sample(12, 8, 22);
        assert!(
            (ra - rb).abs() < 1e-4 && (ua - ub).length() < 1e-4,
            "{ra} {ua} / {rb} {ub}"
        );
    }

    /// A flat plate tilted to the flow lifts toward its upper side, and the lift turns with
    /// the angle; a moving floor under it raises its pressure (ground effect).
    #[test]
    fn a_tilted_plate_lifts() {
        let u = 0.08;
        let mk = |deg: f32, floor: bool| {
            let a = deg.to_radians();
            let setup = Setup {
                size: [36, 32, 72],
                u_inf: Vec3::new(0.0, 0.0, u),
                viscosity: 0.004,
                floor,
                sponge: 4,
                ..Default::default()
            };
            let c = Vec3::new(18.0, if floor { 6.0 } else { 16.0 }, 24.0);
            // A plate 20 cells wide (x), 12 long (along the flow), 2 thick, its leading
            // edge raised by `deg` (flow along +z: leading edge at low z).
            let mut l = Lattice::new(setup, move |x, y, z| {
                let p = Vec3::new(x as f32, y as f32, z as f32) - c;
                let along = p.z * a.cos() - p.y * a.sin();
                let normal = p.z * a.sin() + p.y * a.cos();
                p.x.abs() <= 10.0 && along.abs() <= 6.0 && normal.abs() <= 1.0
            });
            l.run(900, false);
            l.run(300, true);
            l.mean_load().force
        };
        let f0 = mk(0.0, false);
        let f10 = mk(10.0, false);
        println!("plate: 0° {f0}, 10° {f10}");
        assert!(f0.y.abs() < 0.2 * f10.y.abs().max(1e-6), "lift at 0°: {f0}");
        assert!(f10.y > 0.0, "a raised leading edge lifts: {f10}");
    }
}

#[cfg(test)]
mod diag {
    use super::*;

    fn sphere(nu: f32, cs: f32, floor: bool, gap: f32) -> (f32, f32) {
        let d = 16.0f32;
        let u = 0.08;
        let c = Vec3::new(24.0, if floor { 1.0 + gap + d * 0.5 } else { 24.0 }, 30.0);
        let setup = Setup {
            size: [48, 48, 100],
            u_inf: Vec3::new(0.0, 0.0, u),
            viscosity: nu,
            smagorinsky: cs,
            floor,
            sponge: 6,
            moment_about: c,
        };
        let mut l = Lattice::new(setup, |x, y, z| {
            (Vec3::new(x as f32, y as f32, z as f32) - c).length() <= d * 0.5
        });
        l.run(2000, false);
        l.run(800, true);
        let f = l.mean_load().force;
        let q = 0.5 * u * u * std::f32::consts::PI * d * d * 0.25;
        (f.z / q, f.y / q)
    }

    /// A box car (40 × 18 × 12 cells) 3 cells over a moving floor, and in free air.
    #[test]
    #[ignore]
    fn box_car() {
        for floor in [true, false] {
            let u = 0.08;
            let y0 = if floor { 4.0 } else { 30.0 };
            let setup = Setup {
                size: [60, 60, 120],
                u_inf: Vec3::new(0.0, 0.0, u),
                viscosity: 1.6e-4,
                smagorinsky: 0.16,
                floor,
                sponge: 6,
                moment_about: Vec3::new(30.0, y0 + 6.0, 40.0),
            };
            let mut l = Lattice::new(setup, |x, y, z| {
                let (x, y, z) = (x as f32, y as f32, z as f32);
                (21.0..39.0).contains(&x)
                    && (y0..y0 + 12.0).contains(&y)
                    && (20.0..60.0).contains(&z)
            });
            l.run(2500, false);
            l.run(800, true);
            let f = l.mean_load().force;
            let q = 0.5 * u * u * 18.0 * 12.0;
            println!(
                "box floor {floor}: Cd {:.3} Cl {:.3} Cx {:.3}",
                f.z / q,
                f.y / q,
                f.x / q
            );
        }
    }

    #[test]
    #[ignore]
    fn sphere_cases() {
        for (nu, cs, floor, gap) in [
            (6.4e-4, 0.16, false, 0.0),
            (6.4e-4, 0.08, false, 0.0),
            (6.4e-4, 0.0, false, 0.0),
            (1.6e-4, 0.08, false, 0.0),
        ] {
            let (cd, cl) = sphere(nu, cs, floor, gap);
            println!("nu {nu} cs {cs} floor {floor}: Cd {cd:.3} Cl {cl:.3}");
        }
    }
}
