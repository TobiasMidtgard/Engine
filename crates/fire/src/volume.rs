//! Flame volumes: the fires nearest the camera burn as gas in a box of cells on the GPU.
//!
//! The fire simulation proper (`field.rs`, `objects.rs`) decides what burns and how hard. Up
//! close, a flame is more than a picture of one: fuel gas rises off what burns, finds air,
//! burns where the two meet, makes soot that glows yellow while it is hot and trails off as
//! dark smoke when it has cooled. A flame volume simulates that for one fire or one stretch of
//! a fire front (`shaders/flame_sim.wgsl`) and the renderer marches through it
//! (`shaders/flame_volume.wgsl`). There are a few such boxes ([`FireSettings::volume_slots`]);
//! each is given to the fire that shows largest, follows it as it moves, and gives way to the
//! flame sprites (`render.rs`) for everything farther off.

use std::hash::{DefaultHasher, Hash, Hasher};

use bytemuck::{Pod, Zeroable};
use engine_core::math::{DVec3, IVec3, Vec2, Vec3};
use engine_core::prelude::Resource;
use engine_render::wgpu;
use engine_render::{FrameContext, GpuShared, ViewData};
use engine_world::WorldShift;

use crate::render::f16;
use crate::settings::FireSettings;
use crate::spectrum;

pub const SIM_SHADER: &str = include_str!("shaders/flame_sim.wgsl");
pub const VOLUME_SHADER: &str = include_str!("shaders/flame_volume.wgsl");

/// A step of the gas, seconds of world time.
pub const STEP_SECS: f32 = 1.0 / 60.0;
/// How rich the gas over the embers between a fire's logs is, against the logs' own (the
/// poorer the gas, the lower its flames).
const EMBER_BED: f32 = 0.45;
/// How far out the embers lie, of the fire's width.
const EMBER_REACH: f32 = 0.62;
/// From this far off the nearest wood (cells) a flame is free of it (`Slot::wood`).
pub const WOOD_FAR: f32 = 12.0;
/// Wood's skin: the cells this near its surface give off its gas (inside it, and outside).
const SKIN: [f32; 2] = [-0.8, 1.4];
/// Most steps a volume takes in a frame (a new volume catches up over its first frames).
const MAX_STEPS: usize = 16;
/// Steps a new volume takes before it shows in full: long enough for its flames to stand.
const WARM_STEPS: u32 = 110;
/// Cells on a side of an occupancy brick (`BRICK` in both shaders).
const BRICK: u32 = 4;
/// The air, K.
const AMBIENT_K: f32 = 293.0;

/// Bumps of the fold noise along a side before it repeats, and texels to a bump.
const FOLD_BUMPS: u32 = 8;
const FOLD_TEXELS: u32 = FOLD_BUMPS * 12;

/// The noise the flames' picture is folded by (flame_volume.wgsl): four smooth noises in a
/// texel's four channels, a bump to every twelfth texel, repeating across the texture's sides.
/// Looked up once it gives what the shader would otherwise work out from 32 hashes.
pub fn fold_noise() -> Vec<[u8; 4]> {
    let n = FOLD_BUMPS as usize;
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut dice = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 40) as f32 / (1u64 << 24) as f32
    };
    let corners: Vec<[f32; 4]> = (0..n * n * n)
        .map(|_| std::array::from_fn(|_| dice()))
        .collect();
    let corner = |x: usize, y: usize, z: usize| corners[((z % n) * n + y % n) * n + x % n];
    let t = FOLD_TEXELS as usize;
    let per = (FOLD_TEXELS / FOLD_BUMPS) as f32;
    let mut out = Vec::with_capacity(t * t * t);
    let ease = |f: f32| f * f * (3.0 - 2.0 * f);
    for z in 0..t {
        let (iz, fz) = ((z as f32 / per) as usize, ease((z as f32 / per).fract()));
        for y in 0..t {
            let (iy, fy) = ((y as f32 / per) as usize, ease((y as f32 / per).fract()));
            for x in 0..t {
                let (ix, fx) = ((x as f32 / per) as usize, ease((x as f32 / per).fract()));
                out.push(std::array::from_fn(|c| {
                    let at = |dx, dy, dz| corner(ix + dx, iy + dy, iz + dz)[c];
                    let lerp = |a: f32, b: f32, f: f32| a + (b - a) * f;
                    let near = lerp(
                        lerp(at(0, 0, 0), at(1, 0, 0), fx),
                        lerp(at(0, 1, 0), at(1, 1, 0), fx),
                        fy,
                    );
                    let far = lerp(
                        lerp(at(0, 0, 1), at(1, 0, 1), fx),
                        lerp(at(0, 1, 1), at(1, 1, 1), fx),
                        fy,
                    );
                    (lerp(near, far, fz) * 255.0 + 0.5) as u8
                }));
            }
        }
    }
    out
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Something burning, as the flame volumes see it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FirePoint {
    /// Where its flames stand (the middle of their foot).
    pub base: DVec3,
    /// How wide the burning bed is, m.
    pub radius: f32,
    /// How tall its flames stand, m.
    pub height: f32,
    /// How tall they stand when it burns at its hardest, m: a volume is sized for that, or a
    /// fire that had just caught when its volume was made would outgrow it.
    pub full_height: f32,
    /// How hard it burns, 0..1.
    pub power: f32,
    /// How sooty its fuel burns, 0 (alcohol) .. 1 (petrol).
    pub soot: f32,
    /// A cell of ground fire (the others are burning things).
    pub ground: bool,
    /// Which of the frame's lines its flames stand along: the first and how many (none: they
    /// stand all over it).
    pub lines: [u32; 2],
}

/// A line a burning thing's flames stand along (a log, a beam): its ends in the world and how
/// thick what burns there is, m.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FireLine {
    pub a: DVec3,
    pub b: DVec3,
    pub radius: f32,
    /// A split log: the way the middle of its bark faces (across the line), and how much of
    /// the round it keeps (radians; 0 or a full turn: all of it).
    pub up: Vec3,
    pub wedge: f32,
}

/// A [`FireLine`] in a volume's cells, ready to ask how far a place is from it.
struct Wood {
    a: Vec3,
    dir: Vec3,
    len: f32,
    r: f32,
    /// Across the line: the way the bark's middle faces, and the way square to that.
    up: Vec3,
    side: Vec3,
    /// Sine and cosine of half the round a split log keeps (none: a whole round).
    cut: Option<Vec2>,
}

impl Wood {
    fn new(line: &FireLine, origin: DVec3, cell: f32) -> Self {
        let a = (line.a - origin).as_vec3() / cell;
        let b = (line.b - origin).as_vec3() / cell;
        let len = (b - a).length().max(1e-4);
        let dir = (b - a) / len;
        let up = (line.up - dir * line.up.dot(dir)).normalize_or(dir.any_orthonormal_vector());
        let split = line.wedge > 0.05 && line.wedge < std::f32::consts::TAU - 0.05;
        Self {
            a,
            dir,
            len,
            r: line.radius / cell,
            up,
            side: dir.cross(up),
            cut: split.then(|| Vec2::from((0.5 * line.wedge).sin_cos())),
        }
    }

    /// How far `p` is from the wood's surface, in cells (less than nothing inside it): a
    /// round, or a wedge of one, with flat ends.
    fn distance(&self, p: Vec3) -> f32 {
        let rel = p - self.a;
        let s = rel.dot(self.dir);
        let across = rel - self.dir * s;
        let past = (s - 0.5 * self.len).abs() - 0.5 * self.len;
        let round = across.length() - self.r;
        let around = match self.cut {
            // (A slice of a pie: within the round, and between its two cut faces.)
            Some(c) => {
                let q = Vec2::new(across.dot(self.side).abs(), across.dot(self.up));
                let face = (q - c * q.dot(c).clamp(0.0, self.r)).length();
                round.max(face * (c.y * q.x - c.x * q.y).signum())
            }
            None => round,
        };
        if past > 0.0 {
            around.max(0.0).hypot(past)
        } else {
            around.max(past)
        }
    }
}

/// One flame volume: a box of cells in the world.
#[derive(Debug, Clone, PartialEq)]
pub struct Slot {
    /// The box's least corner (a whole number of cells from the world's origin).
    pub min: DVec3,
    /// Cell size, m.
    pub voxel: f32,
    /// Cells along x, y, z.
    pub grid: [u32; 3],
    /// Steps taken since it started.
    pub steps: u32,
    /// How much of it shows, 0..1: it fades in as its flames stand up, and out when dropped.
    pub show: f32,
    /// Dropped: fading out.
    pub leaving: bool,
    /// Seconds since it last held anything burning.
    pub empty_secs: f32,
    /// World time not yet stepped, s.
    acc: f32,
    /// Steps to take this frame.
    pub run: u32,
    /// Cells the box moved this frame (the frame's first step carries the gas across).
    pub shift: IVec3,
    /// Its cells hold nothing yet: the next step starts from still air.
    pub fresh: bool,
    pub seed: f32,
    /// Wind over it, m/s.
    pub wind: Vec3,
    /// How sooty what it holds burns.
    pub soot: f32,
    /// Holds ground fire (a stretch of a front) rather than a burning thing.
    pub ground: bool,
    /// What feeds it, a texel per column of cells (x then z): how rich the fuel gas, from and
    /// to which height it comes off (cells; less than none where it comes off the embers of
    /// a fire of logs, which lie too low to stand in the gas's way), how tall the flame
    /// should stand (cells). A fire of logs gives off most of its gas from `wood`.
    pub source: Vec<[f32; 4]>,
    /// Where the flames over each column stand from, and how tall (cells): the fire's own
    /// foot and height, which change evenly from column to column where what feeds them
    /// (a log here, embers there) does not.
    pub span: Vec<[f32; 2]>,
    /// The wood its flames stand on (logs, beams: the fires' lines), a texel per cell (x,
    /// then y, then z, as the grid's textures have it): whether the cell lies inside it (the
    /// gas goes round), how much of its gas the cell gives off (its skin, where it lies in
    /// the fire), and how far the cell is from the nearest wood, in `WOOD_FAR`s (1: free).
    /// Empty where nothing in the box has lines: free air throughout.
    pub wood: Vec<[u8; 4]>,
    /// Changes when `wood` does.
    pub wood_key: u64,
}

impl Slot {
    pub fn size(&self) -> Vec3 {
        Vec3::new(
            self.grid[0] as f32,
            self.grid[1] as f32,
            self.grid[2] as f32,
        ) * self.voxel
    }

    pub fn center(&self) -> DVec3 {
        self.min + (self.size() * 0.5).as_dvec3()
    }

    /// Whether the box holds a fire standing at `base`: over its floor plan less a margin
    /// (where the gas fades out), with its foot in the lower part of the box.
    pub fn holds(&self, base: DVec3) -> bool {
        let s = self.size();
        let d = (base - self.min).as_vec3();
        let m = s.x * 0.08;
        d.x > m && d.x < s.x - m && d.z > m && d.z < s.z - m && d.y > -0.25 * s.y && d.y < 0.6 * s.y
    }

    /// How large the fire at `p` shows from `eye`: what the volumes are handed out by.
    fn score(p: &FirePoint, eye: DVec3) -> f32 {
        let d = (p.base - eye).length() as f32;
        p.power.max(0.2) * (p.height + p.radius) / d.max(2.0).powi(2)
    }

    /// A new volume round the fire at `points[seed]`.
    fn around(points: &[FirePoint], seed: usize, grid: [u32; 3], id: u32) -> Slot {
        let s = points[seed];
        let flat = |a: DVec3, b: DVec3| ((a.x - b.x).powi(2) + (a.z - b.z).powi(2)).sqrt() as f32;
        let voxel = if s.ground {
            // A stretch of a front: sized to the tallest flames near the seed.
            let tall = points
                .iter()
                .filter(|p| p.ground && flat(p.base, s.base) < 4.0)
                .fold(s.full_height, |m, p| m.max(p.full_height));
            (1.9 * tall / grid[1] as f32).clamp(0.045, 0.2)
        } else {
            // Room for the flames to sway, and no more: every cell left empty is detail
            // the flames don't get.
            ((3.0 * s.radius + 0.5 * s.full_height) / grid[0] as f32)
                .max(1.45 * s.full_height / grid[1] as f32)
                .clamp(0.015, 0.3)
        };
        let w = voxel * grid[0] as f32;
        let mut slot = Slot {
            min: DVec3::ZERO,
            voxel,
            grid,
            steps: 0,
            show: 0.0,
            leaving: false,
            empty_secs: 0.0,
            acc: 0.0,
            run: 0,
            shift: IVec3::ZERO,
            fresh: true,
            seed: (id % 97) as f32 * 1.37,
            wind: Vec3::ZERO,
            soot: s.soot,
            ground: s.ground,
            source: Vec::new(),
            span: Vec::new(),
            wood: Vec::new(),
            wood_key: 0,
        };
        let (center, floor) = slot
            .wanted(points, s.base, w * 0.4)
            .unwrap_or((s.base, s.base.y));
        let h = voxel as f64;
        let snap = |v: f64| (v / h).floor() * h;
        slot.min = DVec3::new(
            snap(center.x - w as f64 * 0.5),
            snap(floor - 2.0 * h),
            snap(center.z - voxel as f64 * grid[2] as f64 * 0.5),
        );
        slot
    }

    /// Where the box should stand for the fire within `reach` of `near`: the middle of what
    /// burns there (by how hard), and its lowest foot. `None` when nothing burns there.
    fn wanted(&self, points: &[FirePoint], near: DVec3, reach: f32) -> Option<(DVec3, f64)> {
        let mut sum = DVec3::ZERO;
        let mut weight = 0.0f64;
        let mut floor = f64::INFINITY;
        let tall = self.size().y as f64;
        for p in points {
            let d = p.base - near;
            if p.ground != self.ground
                || (d.x * d.x + d.z * d.z).sqrt() as f32 > reach
                || d.y.abs() > 0.3 * tall
            {
                continue;
            }
            // (By how much flame: a front's volume stands over its tall flames, not over
            // the low ones dying out behind it.)
            let w = (p.power.max(0.05) * (p.radius + 0.1) * p.height * p.height) as f64;
            sum += p.base * w;
            weight += w;
            floor = floor.min(p.base.y);
        }
        (weight > 0.0).then(|| (sum / weight, floor))
    }

    /// Move the box after its fire, a few cells at most, once the fire has left its middle.
    fn follow(&mut self, points: &[FirePoint]) {
        self.shift = IVec3::ZERO;
        if self.run == 0 {
            return;
        }
        let s = self.size();
        let c = self.center();
        let h = self.voxel as f64;
        // (From the middle of its floor, where its fire stands.)
        let foot = DVec3::new(c.x, self.min.y + 2.0 * h, c.z);
        let Some((want, floor)) = self.wanted(points, foot, s.x * 0.6) else {
            return;
        };
        let most = (2 * self.run.min(4)) as i32;
        let slack = (s.x * 0.12) as f64;
        let cells = |off: f64, slack: f64| {
            if off.abs() <= slack {
                0
            } else {
                (((off.abs() - slack * 0.5) / h).round() as i32).clamp(0, most)
                    * off.signum() as i32
            }
        };
        let shift = IVec3::new(
            cells(want.x - c.x, slack),
            cells(floor - 2.0 * h - self.min.y, 5.0 * h),
            cells(want.z - c.z, slack),
        );
        self.min += shift.as_dvec3() * h;
        self.shift = shift;
    }

    /// Draw what feeds the box: a disc of fuel for each fire it holds that is `free` (no
    /// volume before this one holds it too: where two overlap, a fire burns in one).
    fn feed(
        &mut self,
        points: &[FirePoint],
        lines: &[FireLine],
        free: impl Fn(&FirePoint) -> bool,
    ) {
        let [nx, _, nz] = self.grid;
        self.source.clear();
        self.source.resize((nx * nz) as usize, [0.0, 1e9, 0.0, 0.0]);
        self.span.clear();
        self.span.resize((nx * nz) as usize, [0.0; 2]);
        let h = self.voxel;

        let mut soot = 0.0;
        let mut weight = 0.0;
        let mut tallest = 0.0f32;
        let mut foot = f32::INFINITY;
        let mut logs: Vec<(&[FireLine], Vec3, f32)> = Vec::new();
        for p in points {
            let d = (p.base - self.min).as_vec3();
            let r = (p.radius * if p.ground { 1.0 } else { 1.2 }).max(1.5 * h);
            if !self.holds(p.base) || !free(p) {
                continue;
            }
            soot += p.soot * p.power;
            weight += p.power;
            // The taller a flame should stand for its width, the richer the gas it is fed.
            let rich = (0.12 + 0.2 * p.height / (2.0 * p.radius.max(0.05))).clamp(0.1, 1.0)
                * p.power.clamp(0.0, 1.0).sqrt();
            let y0 = d.y / h;
            // Fuel comes off a bed of some depth: the foot of a ground fire's flames, and
            // the lower part of a burning thing's, which burns up its sides and over its
            // top (its flames come out all round it, not from a disc inside it).
            let wide = ((p.radius - 0.6) / 1.0).clamp(0.0, 1.0);
            let depth = if p.ground { 0.12 } else { 0.4 } * p.height / h;
            let tall = p.height / h;
            tallest = tallest.max(tall);
            foot = foot.min(y0);
            let (cx, cz, rc) = (d.x / h, d.z / h, r / h);
            let x0 = ((cx - rc).floor().max(0.0)) as u32;
            let x1 = ((cx + rc).ceil().min(nx as f32 - 1.0)).max(0.0) as u32;
            let z0 = ((cz - rc).floor().max(0.0)) as u32;
            let z1 = ((cz + rc).ceil().min(nz as f32 - 1.0)).max(0.0) as u32;
            let own = lines
                .get(p.lines[0] as usize..(p.lines[0] + p.lines[1]) as usize)
                .unwrap_or(&[]);
            if !p.ground && !own.is_empty() {
                // A fire of logs: its gas comes off the logs' own skins (`wood`, below), and
                // here only a little off the embers heaped under them.
                let reach = EMBER_REACH * EMBER_REACH;
                for z in z0..=z1 {
                    for x in x0..=x1 {
                        let q = ((x as f32 + 0.5 - cx).powi(2) + (z as f32 + 0.5 - cz).powi(2))
                            / (rc * rc);
                        if q >= reach {
                            continue;
                        }
                        let t = &mut self.source[(z * nx + x) as usize];
                        let strength = EMBER_BED * rich * (1.0 - q / reach);
                        if strength > t[0] {
                            t[0] = strength;
                            t[3] = tall;
                            self.span[(z * nx + x) as usize] = [y0, tall];
                        }
                        t[1] = t[1].min(y0);
                        t[2] = -(y0 + 2.0);
                    }
                }
                logs.push((own, Vec3::new(cx, cz, rc), rich));
                continue;
            }
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let q =
                        ((x as f32 + 0.5 - cx).powi(2) + (z as f32 + 0.5 - cz).powi(2)) / (rc * rc);
                    if q >= 1.0 {
                        continue;
                    }
                    let t = &mut self.source[(z * nx + x) as usize];
                    if p.ground {
                        let strength = rich * (1.0 - q).powf(0.5 + wide);
                        if strength > t[0] {
                            t[0] = strength;
                            t[3] = tall;
                        }
                        // (Deepest in the middle and thin at its rim, like a lens: not a
                        // drum with a flat floor.)
                        let half = 0.5 * depth * (1.0 - q).sqrt();
                        let mid = y0 + 0.5 * depth;
                        t[1] = t[1].min((mid - half).min(mid - 1.0));
                        t[2] = t[2].max((mid + half).max(mid + 1.0));
                    } else {
                        // A burning thing gives off its gas from its skin: a shell like a
                        // dome over it, at the ground round its rim and highest over its
                        // middle. Flames stand all over it, apart from one another, and
                        // not as one column out of its heart.
                        let strength = rich * (1.0 - q * q).powf(0.3 + wide);
                        if strength > t[0] {
                            t[0] = strength;
                            t[3] = tall;
                        }
                        let top = y0 + depth * (1.0 - q).sqrt();
                        let skin = (0.3 * depth).max(3.0);
                        t[1] = t[1].min((top - skin).max(y0));
                        t[2] = t[2].max(top.max(y0 + 2.0));
                    }
                }
            }
        }
        if weight > 0.0 {
            self.soot = soot / weight;
        }
        // Beside the fires, flames blown over still end at the height of the tallest.
        let foot = if foot.is_finite() { foot } else { 0.0 };
        for (t, span) in self.source.iter_mut().zip(&mut self.span) {
            if t[0] == 0.0 {
                *t = [0.0, foot, 0.0, tallest];
                *span = [foot, tallest];
            } else if t[2] >= 0.0 {
                *span = [t[1], t[3]];
            }
        }
        self.lay_wood(&logs);
    }

    /// Draw the wood of the fires of logs in the box (each: its lines, the fire's middle
    /// and reach in cells, how rich its gas), when it is not as it was drawn last.
    fn lay_wood(&mut self, logs: &[(&[FireLine], Vec3, f32)]) {
        let h = self.voxel;
        let [nx, ny, nz] = self.grid;
        let mut key = DefaultHasher::new();
        (logs.len(), self.grid).hash(&mut key);
        let fine = |v: f32| (v * 16.0).round() as i32;
        for (lines, heart, rich) in logs {
            [heart.x, heart.y, heart.z, *rich * 16.0]
                .map(fine)
                .hash(&mut key);
            for l in *lines {
                let (a, b) = (
                    (l.a - self.min).as_vec3() / h,
                    (l.b - self.min).as_vec3() / h,
                );
                [a.x, a.y, a.z, b.x, b.y, b.z, l.radius / h, l.wedge]
                    .map(fine)
                    .hash(&mut key);
                l.up.to_array().map(fine).hash(&mut key);
            }
        }
        let key = key.finish();
        if key == self.wood_key {
            return;
        }
        self.wood_key = key;
        self.wood.clear();
        if logs.is_empty() {
            return;
        }
        self.wood.resize((nx * ny * nz) as usize, [0, 0, 255, 0]);
        let top = Vec3::new(nx as f32, ny as f32, nz as f32) - 1.0;
        for (lines, heart, rich) in logs {
            for l in *lines {
                let wood = Wood::new(l, self.min, h);
                let end = wood.a + wood.dir * wood.len;
                let lo = (wood.a.min(end) - (wood.r + WOOD_FAR))
                    .floor()
                    .clamp(Vec3::ZERO, top);
                let hi = (wood.a.max(end) + (wood.r + WOOD_FAR))
                    .ceil()
                    .clamp(Vec3::ZERO, top);
                for z in lo.z as u32..=hi.z as u32 {
                    for y in lo.y as u32..=hi.y as u32 {
                        for x in lo.x as u32..=hi.x as u32 {
                            let c = Vec3::new(x as f32, y as f32, z as f32) + 0.5;
                            let d = wood.distance(c);
                            if d >= WOOD_FAR {
                                continue;
                            }
                            let t = &mut self.wood[((z * ny + y) * nx + x) as usize];
                            t[2] = t[2].min((d.max(0.0) / WOOD_FAR * 255.0) as u8);
                            if d <= SKIN[0] {
                                t[0] = 255;
                            } else if d <= SKIN[1] {
                                // (A log burns where it lies in the fire, not out at its
                                // cold end.)
                                let out =
                                    Vec2::new(c.x - heart.x, c.z - heart.y).length() / heart.z;
                                let lit = 1.0 - smoothstep(0.55, 0.95, out);
                                // And from its upper sides: what comes off its underside
                                // has no way out but round it, and pools between the logs.
                                let rises = wood.distance(c + Vec3::Y * 0.5)
                                    - wood.distance(c - Vec3::Y * 0.5);
                                let open = smoothstep(-0.5, 0.3, rises);
                                t[1] = t[1].max((rich * lit * open * 255.0).min(255.0) as u8);
                            }
                        }
                    }
                }
            }
        }
    }
}

/// How the volumes are handed out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlanConfig {
    pub grid: [u32; 3],
    pub slots: usize,
    /// Fires farther than this get no volume, m.
    pub range_m: f32,
}

/// How much of a ground flame this tall (m) burns as gas when a volume holds it, 0..1. Low
/// flames are a few cells of a volume and look better as sprites: the creeping edge and
/// the flames dying down behind a front stay sprites, the front's tall flames are gas.
pub fn ground_share(flame_m: f32) -> f32 {
    let t = ((flame_m - 0.45) / 0.4).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The world's re-anchorings (floating-origin moves, new reference frames), counted, for the
/// flame volumes to follow: the renderer keeps them and only reads the world, so `shift_fire`
/// notes each one here.
#[derive(Resource, Debug, Default)]
pub struct WorldMoves {
    /// How many there have been.
    pub count: u64,
    /// The last few, oldest first.
    recent: Vec<WorldShift>,
}

impl WorldMoves {
    const KEPT: usize = 8;

    pub fn push(&mut self, s: WorldShift) {
        self.count += 1;
        if self.recent.len() == Self::KEPT {
            self.recent.remove(0);
        }
        self.recent.push(s);
    }

    /// The moves after the first `seen`, oldest first; `None` when some were not kept.
    pub fn since(&self, seen: u64) -> Option<&[WorldShift]> {
        let missed = self.count.saturating_sub(seen) as usize;
        (missed <= self.recent.len()).then(|| &self.recent[self.recent.len() - missed..])
    }
}

/// Which fires burn in volumes this frame.
#[derive(Debug, Default)]
pub struct Plan {
    pub slots: Vec<Option<Slot>>,
    made: u32,
}

impl Plan {
    /// The world was re-anchored: the boxes go with it, by whole cells. A world that turned
    /// would leave them askew, so their fires start new ones.
    pub fn moved(&mut self, s: &WorldShift) {
        let turned = s.rotation.to_axis_angle().1.abs() > 1e-6;
        for entry in &mut self.slots {
            let Some(slot) = entry else { continue };
            if turned {
                *entry = None;
                continue;
            }
            let v = slot.voxel as f64;
            slot.min = (s.point(slot.min) / v).round() * v;
        }
    }

    /// A frame: keep the volumes whose fires still burn in view, move them after their
    /// fires, drop the others, hand free ones to the fires that show largest, and say how many
    /// steps each takes. `dt` is the frame's world time.
    pub fn update(
        &mut self,
        points: &[FirePoint],
        lines: &[FireLine],
        eye: DVec3,
        dt: f32,
        cfg: &PlanConfig,
    ) {
        self.slots.resize(cfg.slots, None);
        let fits = |p: &FirePoint| {
            let d = (p.base - eye).length() as f32;
            d < cfg.range_m && (p.height + p.radius) / d.max(0.5) > 0.02
        };
        for entry in self.slots.iter_mut() {
            let Some(slot) = entry else { continue };
            if slot.grid != cfg.grid {
                *entry = None;
                continue;
            }
            let held = points.iter().any(|p| slot.holds(p.base));
            slot.empty_secs = if held { 0.0 } else { slot.empty_secs + dt };
            let far = (slot.center() - eye).length() as f32 > cfg.range_m * 1.25 + slot.size().x;
            if slot.empty_secs > 1.5 || far {
                slot.leaving = true;
            }
            // Steps: world time in whole steps, and a new volume's catching up.
            slot.acc += dt;
            let mut run = (slot.acc / STEP_SECS).floor();
            slot.acc -= run * STEP_SECS;
            if run > 4.0 {
                run = 4.0;
                slot.acc = 0.0;
            }
            slot.run = run as u32;
            if slot.steps < WARM_STEPS && dt > 0.0 {
                // A slower frame holds more time: it catches up more of it.
                slot.run += ((dt * 60.0 * 4.0).ceil() as u32).clamp(4, 12);
            }
            slot.run = slot.run.min(MAX_STEPS as u32);
            if slot.leaving {
                slot.show -= dt * 2.5;
                if slot.show <= 0.0 {
                    *entry = None;
                    continue;
                }
            } else {
                let x = ((slot.steps as f32 / WARM_STEPS as f32 - 0.35) / 0.65).clamp(0.0, 1.0);
                slot.show = x * x * (3.0 - 2.0 * x);
            }
            slot.follow(points);
            slot.steps += slot.run;
        }
        for i in 0..self.slots.len() {
            let (before, rest) = self.slots.split_at_mut(i);
            if let Some(slot) = &mut rest[0] {
                slot.feed(points, lines, |p| !held_by(before, p.base));
            }
        }

        // Fires without a volume, largest first.
        loop {
            let open: Vec<FirePoint> = points
                .iter()
                .filter(|p| fits(p) && !held_by(&self.slots, p.base))
                .copied()
                .collect();
            let best = open
                .iter()
                .enumerate()
                .map(|(i, p)| (Slot::score(p, eye), i))
                .max_by(|a, b| a.0.total_cmp(&b.0));
            let Some((score, seed)) = best else { break };
            if let Some(free) = self.slots.iter().position(Option::is_none) {
                self.made += 1;
                let mut slot = Slot::around(&open, seed, cfg.grid, self.made);
                if !slot.holds(open[seed].base) {
                    // (Can't be, but a volume that doesn't hold its fire would be made again
                    // every frame.)
                    break;
                }
                slot.feed(&open, lines, |_| true);
                self.slots[free] = Some(slot);
                continue;
            }
            // All taken: a fire that shows three times as large as the least of them takes
            // its place (once that one has faded out).
            let least = self
                .slots
                .iter()
                .enumerate()
                .filter_map(|(i, s)| s.as_ref().map(|s| (i, s)))
                .filter(|(_, s)| !s.leaving)
                .map(|(i, s)| {
                    let best = points
                        .iter()
                        .filter(|p| s.holds(p.base))
                        .map(|p| Slot::score(p, eye))
                        .fold(0.0, f32::max);
                    (best, i)
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((held, i)) = least
                && score > held * 3.0
                && let Some(s) = &mut self.slots[i]
            {
                s.leaving = true;
            }
            break;
        }
    }

    /// How much of the fire standing at `base` a volume shows (0 none .. 1 all of it): its
    /// flame sprites fade by as much.
    pub fn cover(&self, base: DVec3, ground: bool) -> f32 {
        self.slots
            .iter()
            .flatten()
            .find(|s| !s.leaving && s.ground == ground && s.holds(base))
            .map_or(0.0, |s| s.show)
    }
}

/// Whether one of `slots` (that isn't being dropped) holds the fire standing at `base`.
fn held_by(slots: &[Option<Slot>], base: DVec3) -> bool {
    slots.iter().flatten().any(|s| !s.leaving && s.holds(base))
}

/// `Sim` in flame_sim.wgsl.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct SimParams {
    dims: [u32; 4],
    shift_dt: [f32; 4],
    voxel: [f32; 4],
    wind: [f32; 4],
    tune: [f32; 4],
}

/// `FlameVolume` in flame_volume.wgsl.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct DrawParams {
    min_rel: [f32; 4],
    size: [f32; 4],
    look: [f32; 4],
    more: [f32; 4],
}

struct Tex {
    view: wgpu::TextureView,
    _texture: wgpu::Texture,
}

/// A volume's textures and bind groups.
struct SlotGpu {
    grid: [u32; 3],
    state: [Tex; 3],
    _occupancy: Tex,
    /// The bricks the picture's folds can bring gas into: those within two of one that holds any.
    reach: Tex,
    source: wgpu::Texture,
    span: wgpu::Texture,
    span_view: wgpu::TextureView,
    /// The wood in the box (`Slot::wood`), and which the texture holds.
    wood: wgpu::Texture,
    wood_view: wgpu::TextureView,
    wood_key: Option<u64>,
    sim_params: wgpu::Buffer,
    draw_params: wgpu::Buffer,
    params_group: wgpu::BindGroup,
    advect: [wgpu::BindGroup; 3],
    burn: [wgpu::BindGroup; 3],
    diverge: [wgpu::BindGroup; 3],
    pressure: [wgpu::BindGroup; 2],
    project: wgpu::BindGroup,
    curl: wgpu::BindGroup,
    occupy: [wgpu::BindGroup; 3],
    spread: wgpu::BindGroup,
    /// Which of `state` holds the gas now.
    cur: usize,
    draw_group: Option<wgpu::BindGroup>,
    /// Steps to record this frame, and whether to draw.
    run: u32,
    shown: bool,
}

struct Shared {
    params_layout: wgpu::BindGroupLayout,
    advect_layout: wgpu::BindGroupLayout,
    burn_layout: wgpu::BindGroupLayout,
    wide_layout: wgpu::BindGroupLayout,
    narrow_layout: wgpu::BindGroupLayout,
    draw_layout: wgpu::BindGroupLayout,
    advect: wgpu::ComputePipeline,
    burn: wgpu::ComputePipeline,
    divergence: wgpu::ComputePipeline,
    pressure: wgpu::ComputePipeline,
    project: wgpu::ComputePipeline,
    curl: wgpu::ComputePipeline,
    occupancy: wgpu::ComputePipeline,
    reach: wgpu::ComputePipeline,
    draw: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    table: wgpu::TextureView,
    /// Smooth noise for the flames' folds (`fold_noise`).
    noise: wgpu::TextureView,
    /// Bytes between one step's `SimParams` and the next in a volume's buffer.
    stride: u32,
}

/// What a frame brings the flame volumes.
pub struct FrameFires<'a> {
    /// The fires in view (the main view only: an extra view draws the volumes as the main
    /// view left them).
    pub points: Option<&'a [FirePoint]>,
    /// The lines their flames stand along (`FirePoint::lines`).
    pub lines: &'a [FireLine],
    /// The frame's world time, s.
    pub dt: f32,
    pub settings: &'a FireSettings,
    pub moves: Option<&'a WorldMoves>,
}

/// The flame volumes: the plan, and what it takes on the GPU.
#[derive(Default)]
pub struct FlameVolumes {
    pub plan: Plan,
    shared: Option<Shared>,
    gpu: Vec<Option<SlotGpu>>,
    /// Pressure passes a step.
    iterations: u32,
    /// The frame being prepared is the main view's: its `compute` steps the gas.
    steps_this_view: bool,
    /// How many of the world's moves the boxes have followed.
    moves_seen: u64,
}

const RGBA: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const R32: wgpu::TextureFormat = wgpu::TextureFormat::R32Float;

fn tex3(gpu: &GpuShared, label: &str, dims: [u32; 3], format: wgpu::TextureFormat) -> Tex {
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: dims[0],
            height: dims[1],
            depth_or_array_layers: dims[2],
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
        view_formats: &[],
    });
    Tex {
        view: texture.create_view(&Default::default()),
        _texture: texture,
    }
}

fn bind(binding: u32, view: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::TextureView(view),
    }
}

impl FlameVolumes {
    pub fn init(&mut self, gpu: &GpuShared) {
        let device = &gpu.device;
        let cs = wgpu::ShaderStages::COMPUTE;
        let tex = |binding, dim, filterable, visibility| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable },
                view_dimension: dim,
                multisampled: false,
            },
            count: None,
        };
        let d3 = wgpu::TextureViewDimension::D3;
        let d2 = wgpu::TextureViewDimension::D2;
        let out = |binding, format| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: cs,
            ty: wgpu::BindingType::StorageTexture {
                access: wgpu::StorageTextureAccess::WriteOnly,
                format,
                view_dimension: d3,
            },
            count: None,
        };
        let sampler_entry = wgpu::BindGroupLayoutEntry {
            binding: 3,
            visibility: cs,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };
        let layout = |label, entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
                entries,
            })
        };
        let params_layout = layout(
            "flame sim params",
            &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: cs,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(size_of::<SimParams>() as u64),
                },
                count: None,
            }],
        );
        let advect_layout = layout(
            "flame advect",
            &[
                tex(0, d3, true, cs),
                tex(1, d3, true, cs),
                tex(2, d3, true, cs),
                sampler_entry,
                out(4, RGBA),
                out(5, RGBA),
                tex(7, d2, true, cs),
                tex(14, d3, false, cs),
            ],
        );
        let burn_layout = layout(
            "flame burn",
            &[
                tex(0, d3, true, cs),
                tex(1, d3, true, cs),
                sampler_entry,
                out(5, RGBA),
                tex(6, d3, true, cs),
                tex(7, d2, true, cs),
                tex(13, d2, true, cs),
                tex(14, d3, false, cs),
            ],
        );
        let reads = [
            tex(8, d3, false, cs),
            tex(9, d3, false, cs),
            tex(10, d3, false, cs),
        ];
        let wide_layout = layout(
            "flame cells to rgba",
            &[
                reads[0],
                reads[1],
                reads[2],
                out(11, RGBA),
                tex(14, d3, false, cs),
            ],
        );
        let narrow_layout = layout(
            "flame cells to r32",
            &[
                reads[0],
                reads[1],
                reads[2],
                out(12, R32),
                tex(14, d3, false, cs),
            ],
        );
        let fs = wgpu::ShaderStages::FRAGMENT;
        let draw_layout = layout(
            "flame volume",
            &[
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
                tex(1, d3, true, fs),
                tex(2, d3, false, fs),
                tex(3, d2, true, fs),
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: fs,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: d2,
                        multisampled: false,
                    },
                    count: None,
                },
                tex(5, d3, true, fs),
                tex(6, d2, true, fs),
                tex(7, d3, true, fs),
            ],
        );

        let sim = gpu.shader("flame sim", SIM_SHADER, false);
        let pipeline = |label: &str, entry: &str, group: &wgpu::BindGroupLayout| {
            let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[Some(&params_layout), Some(group)],
                immediate_size: 0,
            });
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(label),
                layout: Some(&pl),
                module: &sim,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let advect = pipeline("flame advect", "cs_advect", &advect_layout);
        let burn = pipeline("flame burn", "cs_burn", &burn_layout);
        let divergence = pipeline("flame divergence", "cs_divergence", &narrow_layout);
        let pressure = pipeline("flame pressure", "cs_pressure", &narrow_layout);
        let project = pipeline("flame project", "cs_project", &wide_layout);
        let curl = pipeline("flame curl", "cs_curl", &wide_layout);
        let occupancy = pipeline("flame occupancy", "cs_occupancy", &narrow_layout);
        let reach = pipeline("flame reach", "cs_reach", &narrow_layout);

        let shader = gpu.shader("flame volume", VOLUME_SHADER, true);
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flame volume"),
            bind_group_layouts: &[Some(&gpu.frame_layout), Some(&draw_layout)],
            immediate_size: 0,
        });
        let mut depth = gpu.depth_state(false);
        // The shader stops the march at the scene depth itself.
        depth.depth_compare = Some(wgpu::CompareFunction::Always);
        let premultiplied = wgpu::BlendState {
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
        let draw = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("flame volume"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_volume"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(depth),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_volume"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: gpu.formats.hdr,
                    blend: Some(premultiplied),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("flame cells"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let texels: Vec<[u16; 4]> = spectrum::glow_table().iter().map(|c| c.map(f16)).collect();
        let size = wgpu::Extent3d {
            width: spectrum::LUT_SIZE as u32,
            height: 1,
            depth_or_array_layers: 1,
        };
        let table = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("soot glow table"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: RGBA,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        gpu.queue.write_texture(
            table.as_image_copy(),
            bytemuck::cast_slice(&texels),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size.width * 8),
                rows_per_image: Some(1),
            },
            size,
        );
        let folds = fold_noise();
        let size = wgpu::Extent3d {
            width: FOLD_TEXELS,
            height: FOLD_TEXELS,
            depth_or_array_layers: FOLD_TEXELS,
        };
        let noise = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("flame folds"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        gpu.queue.write_texture(
            noise.as_image_copy(),
            bytemuck::cast_slice(&folds),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(FOLD_TEXELS * 4),
                rows_per_image: Some(FOLD_TEXELS),
            },
            size,
        );
        let align = device.limits().min_uniform_buffer_offset_alignment.max(1);
        self.shared = Some(Shared {
            params_layout,
            advect_layout,
            burn_layout,
            wide_layout,
            narrow_layout,
            draw_layout,
            advect,
            burn,
            divergence,
            pressure,
            project,
            curl,
            occupancy,
            reach,
            draw,
            sampler,
            table: table.create_view(&Default::default()),
            noise: noise.create_view(&Default::default()),
            stride: (size_of::<SimParams>() as u32).div_ceil(align) * align,
        });
    }

    fn make_slot(shared: &Shared, gpu: &GpuShared, grid: [u32; 3]) -> SlotGpu {
        let device = &gpu.device;
        let vel = [
            tex3(gpu, "flame velocity", grid, RGBA),
            tex3(gpu, "flame velocity", grid, RGBA),
        ];
        let state = [
            tex3(gpu, "flame gas", grid, RGBA),
            tex3(gpu, "flame gas", grid, RGBA),
            tex3(gpu, "flame gas", grid, RGBA),
        ];
        let curl = tex3(gpu, "flame curl", grid, RGBA);
        let div = tex3(gpu, "flame divergence", grid, R32);
        let p = [
            tex3(gpu, "flame pressure", grid, R32),
            tex3(gpu, "flame pressure", grid, R32),
        ];
        let occupancy = tex3(gpu, "flame occupancy", grid.map(|n| n.div_ceil(BRICK)), R32);
        let reach = tex3(gpu, "flame reach", grid.map(|n| n.div_ceil(BRICK)), R32);
        let source = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("flame feed"),
            size: wgpu::Extent3d {
                width: grid[0],
                height: grid[2],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: RGBA,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let source_view = source.create_view(&Default::default());
        let span = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("flame spans"),
            size: wgpu::Extent3d {
                width: grid[0],
                height: grid[2],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: RGBA,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let span_view = span.create_view(&Default::default());
        let wood = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("flame wood"),
            size: wgpu::Extent3d {
                width: grid[0],
                height: grid[1],
                depth_or_array_layers: grid[2],
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let wood_view = wood.create_view(&Default::default());
        let sim_params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("flame sim params"),
            size: shared.stride as u64 * MAX_STEPS as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let draw_params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("flame volume params"),
            size: size_of::<DrawParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let params_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("flame sim params"),
            layout: &shared.params_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &sim_params,
                    offset: 0,
                    size: wgpu::BufferSize::new(size_of::<SimParams>() as u64),
                }),
            }],
        });
        let group = |label, layout: &wgpu::BindGroupLayout, entries: &[wgpu::BindGroupEntry]| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout,
                entries,
            })
        };
        let sampler = wgpu::BindGroupEntry {
            binding: 3,
            resource: wgpu::BindingResource::Sampler(&shared.sampler),
        };
        // With the gas in `state[s]`: the first guess goes to the next, the step's result to
        // the one after.
        let advect = [0, 1, 2].map(|s| {
            group(
                "flame advect",
                &shared.advect_layout,
                &[
                    bind(0, &vel[0].view),
                    bind(1, &state[s].view),
                    bind(2, &curl.view),
                    sampler.clone(),
                    bind(4, &vel[1].view),
                    bind(5, &state[(s + 1) % 3].view),
                    bind(7, &source_view),
                    bind(14, &wood_view),
                ],
            )
        });
        let burn = [0, 1, 2].map(|s| {
            group(
                "flame burn",
                &shared.burn_layout,
                &[
                    bind(0, &vel[0].view),
                    bind(1, &state[s].view),
                    sampler.clone(),
                    bind(5, &state[(s + 2) % 3].view),
                    bind(6, &state[(s + 1) % 3].view),
                    bind(7, &source_view),
                    bind(13, &span_view),
                    bind(14, &wood_view),
                ],
            )
        });
        let diverge = [0, 1, 2].map(|s| {
            group(
                "flame divergence",
                &shared.narrow_layout,
                &[
                    bind(8, &vel[1].view),
                    bind(9, &state[(s + 2) % 3].view),
                    bind(10, &state[(s + 1) % 3].view),
                    bind(12, &div.view),
                    bind(14, &wood_view),
                ],
            )
        });
        let pressure = [0, 1].map(|i| {
            group(
                "flame pressure",
                &shared.narrow_layout,
                &[
                    bind(8, &p[i].view),
                    bind(9, &div.view),
                    bind(10, &div.view),
                    bind(12, &p[1 - i].view),
                    bind(14, &wood_view),
                ],
            )
        });
        let project = group(
            "flame project",
            &shared.wide_layout,
            &[
                bind(8, &vel[1].view),
                bind(9, &p[0].view),
                bind(10, &p[0].view),
                bind(11, &vel[0].view),
                bind(14, &wood_view),
            ],
        );
        let curl_group = group(
            "flame curl",
            &shared.wide_layout,
            &[
                bind(8, &vel[0].view),
                bind(9, &p[0].view),
                bind(10, &p[0].view),
                bind(11, &curl.view),
                bind(14, &wood_view),
            ],
        );
        let occupy = [0, 1, 2].map(|s| {
            group(
                "flame occupancy",
                &shared.narrow_layout,
                &[
                    bind(8, &state[(s + 2) % 3].view),
                    bind(9, &div.view),
                    bind(10, &div.view),
                    bind(12, &occupancy.view),
                    bind(14, &wood_view),
                ],
            )
        });
        let spread = group(
            "flame reach",
            &shared.narrow_layout,
            &[
                bind(8, &occupancy.view),
                bind(9, &div.view),
                bind(10, &div.view),
                bind(12, &reach.view),
                bind(14, &wood_view),
            ],
        );
        SlotGpu {
            grid,
            state,
            _occupancy: occupancy,
            reach,
            source,
            span,
            span_view,
            wood,
            wood_view,
            wood_key: None,
            sim_params,
            draw_params,
            params_group,
            advect,
            burn,
            diverge,
            pressure,
            project,
            curl: curl_group,
            occupy,
            spread,
            cur: 0,
            draw_group: None,
            run: 0,
            shown: false,
        }
    }

    /// The frame's plan, and its uploads. `wind` is the wind at a place.
    pub fn prepare(
        &mut self,
        gpu: &GpuShared,
        view: &ViewData,
        wind: impl Fn(DVec3) -> Vec3,
        frame: FrameFires,
    ) {
        let FrameFires {
            points,
            lines,
            dt,
            settings,
            moves,
        } = frame;
        self.steps_this_view = false;
        if let (Some(moves), true) = (moves, points.is_some()) {
            match moves.since(self.moves_seen) {
                Some(new) => new.iter().for_each(|s| self.plan.moved(s)),
                None => self.plan.slots.clear(),
            }
            self.moves_seen = moves.count;
        }
        let Some(shared) = &self.shared else { return };
        if !settings.volumes || settings.volume_slots == 0 {
            self.plan.slots.clear();
            self.gpu.clear();
            return;
        }
        // Whole bricks, and within what a device surely takes.
        let grid = settings
            .volume_grid
            .map(|n| (n.clamp(16, 256) / BRICK) * BRICK);
        self.iterations = settings.volume_iterations.clamp(2, 60) / 2 * 2;
        if let Some(points) = points {
            self.steps_this_view = true;
            let cfg = PlanConfig {
                grid,
                slots: settings.volume_slots.min(8) as usize,
                range_m: settings.volume_range_m,
            };
            self.plan.update(points, lines, view.origin, dt, &cfg);
        }
        self.gpu.resize_with(self.plan.slots.len(), || None);
        for (i, entry) in self.plan.slots.iter_mut().enumerate() {
            let Some(slot) = entry else {
                // Its textures go with it: a volume is tens of megabytes.
                self.gpu[i] = None;
                continue;
            };
            if self.gpu[i].as_ref().is_some_and(|g| g.grid != slot.grid) {
                self.gpu[i] = None;
            }
            let g = self.gpu[i].get_or_insert_with(|| {
                slot.fresh = true;
                Self::make_slot(shared, gpu, slot.grid)
            });
            g.shown = slot.show > 0.0;
            g.run = 0;
            if self.steps_this_view {
                g.run = slot.run;
                if slot.run > 0 {
                    // (Less of a gale than of a breeze: a flame in a storm is torn to pieces
                    // too small for the cells, not laid flat.)
                    let w = wind(slot.center());
                    slot.wind = w * (settings.volume_wind / (1.0 + 0.12 * w.length()));
                    let texels: Vec<[u16; 4]> = slot
                        .source
                        .iter()
                        .map(|t| [t[0], t[1].min(60000.0), t[2], t[3]].map(f16))
                        .collect();
                    gpu.queue.write_texture(
                        g.source.as_image_copy(),
                        bytemuck::cast_slice(&texels),
                        wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(slot.grid[0] * 8),
                            rows_per_image: Some(slot.grid[2]),
                        },
                        wgpu::Extent3d {
                            width: slot.grid[0],
                            height: slot.grid[2],
                            depth_or_array_layers: 1,
                        },
                    );
                    let spans: Vec<[u16; 4]> = slot
                        .span
                        .iter()
                        .map(|s| [s[0], s[1], 0.0, 0.0].map(f16))
                        .collect();
                    gpu.queue.write_texture(
                        g.span.as_image_copy(),
                        bytemuck::cast_slice(&spans),
                        wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(slot.grid[0] * 8),
                            rows_per_image: Some(slot.grid[2]),
                        },
                        wgpu::Extent3d {
                            width: slot.grid[0],
                            height: slot.grid[2],
                            depth_or_array_layers: 1,
                        },
                    );
                    if g.wood_key != Some(slot.wood_key) {
                        g.wood_key = Some(slot.wood_key);
                        let cells = (slot.grid[0] * slot.grid[1] * slot.grid[2]) as usize;
                        let free =
                            vec![[0u8, 0, 255, 0]; if slot.wood.is_empty() { cells } else { 0 }];
                        let texels = if slot.wood.is_empty() {
                            &free
                        } else {
                            &slot.wood
                        };
                        gpu.queue.write_texture(
                            g.wood.as_image_copy(),
                            bytemuck::cast_slice(texels),
                            wgpu::TexelCopyBufferLayout {
                                offset: 0,
                                bytes_per_row: Some(slot.grid[0] * 4),
                                rows_per_image: Some(slot.grid[1]),
                            },
                            wgpu::Extent3d {
                                width: slot.grid[0],
                                height: slot.grid[1],
                                depth_or_array_layers: slot.grid[2],
                            },
                        );
                    }
                    let done = slot.steps - slot.run;
                    let mut bytes = vec![0u8; shared.stride as usize * slot.run as usize];
                    for k in 0..slot.run {
                        let first = k == 0;
                        let shift = if first { slot.shift } else { IVec3::ZERO };
                        let p = SimParams {
                            dims: [
                                slot.grid[0],
                                slot.grid[1],
                                slot.grid[2],
                                (first && slot.fresh) as u32,
                            ],
                            shift_dt: [shift.x as f32, shift.y as f32, shift.z as f32, STEP_SECS],
                            voxel: [
                                slot.voxel,
                                slot.size().x,
                                // (The feed's clock: how fast jets and tongues come and go.)
                                (done + k) as f32 * STEP_SECS * settings.volume_pace,
                                slot.seed,
                            ],
                            wind: [slot.wind.x, slot.wind.y, slot.wind.z, AMBIENT_K],
                            tune: [
                                0.35 + 0.9 * slot.soot,
                                settings.volume_buoyancy,
                                settings.volume_swirl,
                                settings.volume_gusts,
                            ],
                        };
                        let at = (k * shared.stride) as usize;
                        bytes[at..at + size_of::<SimParams>()]
                            .copy_from_slice(bytemuck::bytes_of(&p));
                    }
                    gpu.queue.write_buffer(&g.sim_params, 0, &bytes);
                    slot.fresh = false;
                }
            }
            let rel = (slot.min - view.origin).as_vec3();
            let size = slot.size();
            let p = DrawParams {
                min_rel: [rel.x, rel.y, rel.z, slot.voxel],
                size: [size.x, size.y, size.z, slot.show.clamp(0.0, 1.0)],
                look: [
                    settings.volume_march_steps.clamp(8, 768) as f32,
                    settings.volume_brightness_stops,
                    settings.volume_detail,
                    slot.seed,
                ],
                more: [
                    AMBIENT_K,
                    slot.steps as f32 * STEP_SECS,
                    0.6 + 0.8 * slot.soot,
                    0.0,
                ],
            };
            gpu.queue
                .write_buffer(&g.draw_params, 0, bytemuck::bytes_of(&p));
        }
    }

    /// Record the frame's steps, and make what the draw binds.
    pub fn compute(&mut self, encoder: &mut wgpu::CommandEncoder, ctx: &FrameContext) {
        let Some(shared) = &self.shared else { return };
        let iterations = self.iterations.max(2);
        let stepping = self.steps_this_view;
        for g in self.gpu.iter_mut().flatten() {
            if stepping && g.run > 0 {
                let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("flame volume step"),
                    timestamp_writes: None,
                });
                let groups = g.grid.map(|n| n.div_ceil(4));
                let bricks = g.grid.map(|n| n.div_ceil(BRICK).div_ceil(4));
                for k in 0..g.run {
                    let s = g.cur;
                    pass.set_bind_group(0, &g.params_group, &[k * shared.stride]);
                    let mut run =
                        |p: &wgpu::ComputePipeline, group: &wgpu::BindGroup, n: [u32; 3]| {
                            pass.set_pipeline(p);
                            pass.set_bind_group(1, group, &[]);
                            pass.dispatch_workgroups(n[0], n[1], n[2]);
                        };
                    run(&shared.advect, &g.advect[s], groups);
                    run(&shared.burn, &g.burn[s], groups);
                    run(&shared.divergence, &g.diverge[s], groups);
                    for i in 0..iterations {
                        run(&shared.pressure, &g.pressure[(i % 2) as usize], groups);
                    }
                    run(&shared.project, &g.project, groups);
                    run(&shared.curl, &g.curl, groups);
                    // The march reads the occupancy of the frame's last step only.
                    if k + 1 == g.run {
                        run(&shared.occupancy, &g.occupy[s], bricks);
                        run(&shared.reach, &g.spread, bricks);
                    }
                    g.cur = (s + 2) % 3;
                }
                g.run = 0;
            }
            g.draw_group = g.shown.then(|| {
                ctx.gpu
                    .device
                    .create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("flame volume"),
                        layout: &shared.draw_layout,
                        entries: &[
                            wgpu::BindGroupEntry {
                                binding: 0,
                                resource: g.draw_params.as_entire_binding(),
                            },
                            bind(1, &g.state[g.cur].view),
                            bind(2, &g.reach.view),
                            bind(3, &shared.table),
                            bind(4, ctx.scene_depth_copy),
                            bind(5, &shared.noise),
                            bind(6, &g.span_view),
                            bind(7, &g.wood_view),
                        ],
                    })
            });
        }
    }

    /// Draw the volumes (transparent phase; group 0 is the frame's).
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        let Some(shared) = &self.shared else { return };
        let mut set = false;
        for g in self.gpu.iter().flatten() {
            let Some(group) = &g.draw_group else { continue };
            if !set {
                pass.set_pipeline(&shared.draw);
                set = true;
            }
            pass.set_bind_group(1, group, &[]);
            pass.draw(0..36, 0..1);
        }
    }

    /// Volumes drawn this frame.
    pub fn shown(&self) -> u32 {
        self.gpu
            .iter()
            .flatten()
            .filter(|g| g.draw_group.is_some())
            .count() as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_render::{compose_shader, validate_wgsl};

    const CFG: PlanConfig = PlanConfig {
        grid: [88, 88, 88],
        slots: 2,
        range_m: 60.0,
    };

    fn campfire(at: DVec3) -> FirePoint {
        FirePoint {
            base: at,
            radius: 0.35,
            height: 1.1,
            full_height: 1.1,
            power: 1.0,
            soot: 0.5,
            ground: false,
            lines: [0; 2],
        }
    }

    #[test]
    fn shaders_validate() {
        validate_wgsl("flame sim", &compose_shader(SIM_SHADER, false)).unwrap();
        validate_wgsl("flame volume", &compose_shader(VOLUME_SHADER, true)).unwrap();
    }

    #[test]
    fn a_fire_in_view_gets_a_volume_that_fits_it() {
        let mut plan = Plan::default();
        let fire = campfire(DVec3::new(10.0, 2.0, -4.0));
        plan.update(&[fire], &[], DVec3::new(6.0, 3.0, -4.0), 1.0 / 60.0, &CFG);
        let slot = plan.slots[0].as_ref().expect("a volume");
        assert!(plan.slots[1].is_none());
        assert!(slot.holds(fire.base));
        let size = slot.size();
        // Room for the flames and their tips, with the fire in the middle of the floor.
        assert!(size.y > 1.4 * fire.height && size.y < 3.0, "{size}");
        let c = slot.center();
        assert!((c.x - 10.0).abs() < 0.1 && (c.z + 4.0).abs() < 0.1, "{c}");
        assert!(slot.min.y < fire.base.y && slot.min.y > fire.base.y - 0.3);
        // Fuel comes off under the fire and nowhere else.
        let [nx, _, nz] = slot.grid;
        let mid = slot.source[(nz / 2 * nx + nx / 2) as usize];
        assert!(mid[0] > 0.25 && mid[3] > 20.0, "{mid:?}");
        assert_eq!(slot.source[0][0], 0.0);
        // It shows nothing until its flames have had time to stand.
        assert_eq!(plan.cover(fire.base, false), 0.0);
        assert!(slot.fresh && slot.steps == 0);
    }

    #[test]
    fn a_burning_thing_gives_off_its_gas_from_a_skin_over_it() {
        let mut plan = Plan::default();
        let fire = campfire(DVec3::new(10.0, 2.0, -4.0));
        plan.update(&[fire], &[], DVec3::new(6.0, 3.0, -4.0), 1.0 / 60.0, &CFG);
        let slot = plan.slots[0].as_ref().expect("a volume");
        let [nx, _, nz] = slot.grid;
        let at = |dx: f32| {
            let d = (fire.base - slot.min).as_vec3() / slot.voxel;
            slot.source[((d.z as u32).min(nz - 1) * nx + ((d.x + dx / slot.voxel) as u32)) as usize]
        };
        let foot = ((fire.base.y - slot.min.y) / slot.voxel as f64) as f32;
        // Over its middle the skin is well off the ground, with the thing itself under it;
        // at its rim it is at the ground. Nowhere is it a column from the ground up.
        let (mid, rim) = (at(0.0), at(0.39));
        assert!(mid[0] > 0.0 && rim[0] > 0.0, "{mid:?} {rim:?}");
        assert!(
            mid[1] > foot + 8.0 && mid[2] > mid[1] + 2.0,
            "{mid:?} from {foot}"
        );
        assert!(
            rim[1] < foot + 5.0 && rim[2] < mid[1],
            "{rim:?} against {mid:?}"
        );
        // A flame out at the rim is fed nearly as richly as one over the middle.
        assert!(rim[0] > 0.5 * mid[0], "{rim:?} against {mid:?}");
    }

    #[test]
    fn a_volume_warms_up_then_keeps_time() {
        let mut plan = Plan::default();
        let fire = [campfire(DVec3::ZERO)];
        let eye = DVec3::new(3.0, 1.0, 0.0);
        plan.update(&fire, &[], eye, 1.0 / 120.0, &CFG);
        let mut frames = 0;
        while plan.cover(fire[0].base, false) < 1.0 {
            plan.update(&fire, &[], eye, 1.0 / 120.0, &CFG);
            frames += 1;
            assert!(frames < 200, "never showed");
        }
        // At 120 frames a second it caught up in about a quarter of a second...
        assert!((15..40).contains(&frames), "{frames} frames");
        // ...and from then on takes a step every other frame.
        let before = plan.slots[0].as_ref().unwrap().steps;
        for _ in 0..120 {
            plan.update(&fire, &[], eye, 1.0 / 120.0, &CFG);
        }
        let taken = plan.slots[0].as_ref().unwrap().steps - before;
        assert!((59..=61).contains(&taken), "{taken} steps in a second");
        // A paused world steps nothing.
        plan.update(&fire, &[], eye, 0.0, &CFG);
        assert_eq!(plan.slots[0].as_ref().unwrap().run, 0);
    }

    #[test]
    fn a_volume_follows_its_fire_and_leaves_with_it() {
        let mut plan = Plan::default();
        let eye = DVec3::new(0.0, 1.5, -6.0);
        let mut fire = [campfire(DVec3::ZERO)];
        for _ in 0..60 {
            plan.update(&fire, &[], eye, 1.0 / 60.0, &CFG);
        }
        let start = plan.slots[0].as_ref().unwrap().min;
        // The burning thing is carried off at 2 m/s: the box goes with it, in whole cells.
        for _ in 0..120 {
            fire[0].base.x += 2.0 / 60.0;
            plan.update(&fire, &[], eye, 1.0 / 60.0, &CFG);
            let slot = plan.slots[0].as_ref().unwrap();
            assert!(
                slot.holds(fire[0].base),
                "lost its fire at {}",
                fire[0].base
            );
            let cells = (slot.min - start) / slot.voxel as f64;
            assert!(
                (cells - cells.round()).abs().max_element() < 1e-3,
                "{cells}"
            );
        }
        let moved = plan.slots[0].as_ref().unwrap().min.x - start.x;
        assert!(moved > 3.0, "moved {moved} m");
        // The fire goes out: the volume fades and is given up.
        for _ in 0..180 {
            plan.update(&[], &[], eye, 1.0 / 60.0, &CFG);
        }
        assert!(plan.slots[0].is_none());
    }

    #[test]
    fn a_volume_goes_with_the_world_when_it_is_re_anchored() {
        let mut plan = Plan::default();
        let mut eye = DVec3::new(0.0, 1.5, -6.0);
        let mut fire = [campfire(DVec3::ZERO)];
        for _ in 0..200 {
            plan.update(&fire, &[], eye, 1.0 / 60.0, &CFG);
        }
        let before = plan.slots[0].clone().unwrap();
        // The origin moves 2 km: the fire, the eye and the box are all somewhere else, and
        // the gas in the box is the same gas.
        let s = WorldShift::translate(DVec3::new(-2000.0, 3.21, 512.5));
        let mut moves = WorldMoves::default();
        moves.push(s);
        assert_eq!(moves.since(0).map(<[_]>::len), Some(1));
        assert_eq!(moves.since(1).map(<[_]>::len), Some(0));
        fire[0].base = s.point(fire[0].base);
        eye = s.point(eye);
        plan.moved(&s);
        plan.update(&fire, &[], eye, 1.0 / 60.0, &CFG);
        let after = plan.slots[0].as_ref().unwrap();
        assert!(after.holds(fire[0].base));
        assert!(
            after.steps >= before.steps && after.seed == before.seed,
            "it started over"
        );
        assert_eq!(
            after.shift,
            IVec3::ZERO,
            "the gas was carried across the box"
        );
        assert!(
            (after.min - s.point(before.min)).abs().max_element()
                <= 0.5 * after.voxel as f64 + 1e-9
        );
        // Moves the list no longer holds cannot be followed.
        for _ in 0..20 {
            moves.push(s);
        }
        assert!(moves.since(1).is_none());
    }

    #[test]
    fn a_front_gets_a_volume_over_its_middle_and_the_nearest_fires_come_first() {
        let mut plan = Plan::default();
        // A line of ground fire 12 m long, and a campfire far behind it.
        let mut points: Vec<FirePoint> = (0..24)
            .map(|i| FirePoint {
                base: DVec3::new(i as f64 * 0.5 - 6.0, 0.0, 10.0),
                radius: 0.3,
                height: 1.6,
                full_height: 1.8,
                power: 0.8,
                soot: 0.35,
                ground: true,
                lines: [0; 2],
            })
            .collect();
        points.push(campfire(DVec3::new(0.0, 0.0, 55.0)));
        let eye = DVec3::new(0.0, 1.7, 0.0);
        plan.update(&points, &[], eye, 1.0 / 60.0, &CFG);
        let a = plan.slots[0].as_ref().unwrap();
        assert!(a.ground);
        // Sized to the flames, standing over the front.
        assert!(a.size().y > 1.5 * 1.6);
        assert!((a.center().z - 10.0).abs() < 1.0, "{}", a.center());
        // The rest of the front takes the second volume before the far campfire does.
        let b = plan.slots[1].as_ref().unwrap();
        assert!(b.ground, "the far campfire took a volume from the front");
        // A fire right at the camera takes the far end's volume.
        points.push(campfire(DVec3::new(1.0, 0.0, 2.0)));
        for _ in 0..90 {
            plan.update(&points, &[], eye, 1.0 / 60.0, &CFG);
        }
        assert!(
            plan.slots
                .iter()
                .flatten()
                .any(|s| !s.ground && s.holds(points[25].base)),
            "the fire at the camera has no volume"
        );
    }

    #[test]
    fn a_fire_of_logs_gives_off_its_gas_from_their_skins() {
        let mut plan = Plan::default();
        let base = DVec3::new(10.0, 2.0, -4.0);
        let fire = FirePoint {
            lines: [0, 2],
            ..campfire(base)
        };
        // One log across the fire's middle, along x, a hand above the embers, and half a
        // log beside it, its bark up and its cut face down.
        let logs = [
            FireLine {
                a: base + DVec3::new(-0.5, 0.12, 0.0),
                b: base + DVec3::new(0.5, 0.12, 0.0),
                radius: 0.06,
                up: Vec3::Y,
                wedge: 0.0,
            },
            FireLine {
                a: base + DVec3::new(-0.3, 0.3, 0.2),
                b: base + DVec3::new(0.3, 0.3, 0.2),
                radius: 0.08,
                up: Vec3::Y,
                wedge: std::f32::consts::PI,
            },
        ];
        let eye = DVec3::new(6.0, 3.0, -4.0);
        plan.update(&[fire], &logs, eye, 1.0 / 60.0, &CFG);
        let slot = plan.slots[0].as_ref().expect("a volume");
        let [nx, ny, nz] = slot.grid;
        let h = slot.voxel;
        let cell = |d: Vec3| {
            let c = ((base - slot.min).as_vec3() + d) / h;
            (
                (c.x as u32).min(nx - 1),
                (c.y as u32).min(ny - 1),
                (c.z as u32).min(nz - 1),
            )
        };
        let wood = |d: Vec3| {
            let (x, y, z) = cell(d);
            slot.wood[((z * ny + y) * nx + x) as usize]
        };
        let bed = |dx: f32, dz: f32| {
            let (x, _, z) = cell(Vec3::new(dx, 0.0, dz));
            (
                slot.source[(z * nx + x) as usize],
                slot.span[(z * nx + x) as usize],
            )
        };
        // Inside the log the gas can't go; the skin of its upper side gives off its gas and
        // its underside does not; a hand above it nothing does, and the wood is that far off.
        let on = Vec3::new(0.1, 0.12, 0.0);
        assert_eq!(wood(on)[0], 255, "{:?}", wood(on));
        let skin = wood(on + Vec3::Y * (0.06 + 0.6 * h));
        assert!(skin[0] == 0 && skin[1] > 60 && skin[2] < 30, "{skin:?}");
        let under = wood(on - Vec3::Y * (0.06 + 0.6 * h));
        assert!(under[0] == 0 && under[1] < 8 && under[2] < 30, "{under:?}");
        let over = wood(on + Vec3::Y * (0.06 + 6.0 * h));
        assert!(over[0] == 0 && over[1] == 0, "{over:?}");
        let far = (over[2] as f32 / 255.0 * WOOD_FAR - 6.0).abs();
        assert!(far < 1.0, "{over:?}");
        // Out at its cold end, past the fire's rim, the log is wood still, and not alight.
        let end = wood(Vec3::new(0.47, 0.12 + 0.06 + 0.6 * h, 0.0));
        assert!(end[1] < 8 && end[2] < 30, "{end:?}");
        // The half log: wood under its bark, the wood's surface at its cut face, and free
        // air where the other half of the round would be.
        let half = Vec3::new(0.0, 0.3, 0.2);
        assert_eq!(wood(half + Vec3::Y * 0.04)[0], 255);
        let face = wood(half - Vec3::Y * 1.2 * h);
        assert!(face[0] == 0 && face[2] < 30, "{face:?}");
        let cut_away = wood(half - Vec3::Y * 0.05);
        assert!(cut_away[0] == 0 && cut_away[1] == 0, "{cut_away:?}");
        // A corner of the box is free of all wood.
        assert_eq!(slot.wood[0], [0, 0, 255, 0]);
        // The embers under the logs give off a little gas, from the ground (the mark that
        // they don't stand in the gas's way is `to` < 0), and only in the fire's middle:
        // nothing burns on the bare ground between the embers and the stones.
        let foot = ((base.y - slot.min.y) / h as f64) as f32;
        let (mid, mid_span) = bed(0.0, 0.1);
        assert!(
            mid[0] > 0.0 && mid[2] < 0.0 && mid[1] <= foot + 0.5,
            "{mid:?}"
        );
        let (rim, rim_span) = bed(0.0, 0.3);
        assert_eq!(rim[0], 0.0, "{rim:?}");
        // The flames' foot and height are the fire's own everywhere in the box (the march
        // reads them bilinearly).
        assert_eq!(mid_span, rim_span);
        assert_eq!(bed(1.2, 1.2).1, mid_span);
        assert!(
            (mid_span[0] - foot).abs() < 0.01 && mid_span[1] > 4.0,
            "{mid_span:?}"
        );
        // The wood is drawn once: the same fire a frame later leaves it be.
        let key = slot.wood_key;
        plan.update(&[fire], &logs, eye, 1.0 / 60.0, &CFG);
        assert_eq!(plan.slots[0].as_ref().unwrap().wood_key, key);
    }

    #[test]
    fn the_fold_noise_repeats_and_fills_its_range() {
        let noise = fold_noise();
        let t = FOLD_TEXELS as usize;
        assert_eq!(noise.len(), t * t * t);
        let at = |x: usize, y: usize, z: usize| noise[((z % t) * t + y % t) * t + x % t];
        // Across a side it carries on as smoothly as it does inside (it is sampled repeating).
        let mut inside = 0i32;
        let mut across = 0i32;
        for k in 0..t {
            for c in 0..4 {
                let step = |a: [u8; 4], b: [u8; 4]| (a[c] as i32 - b[c] as i32).abs();
                inside = inside.max(step(at(40, k, 7), at(41, k, 7)));
                across = across
                    .max(step(at(t - 1, k, 7), at(t, k, 7)))
                    .max(step(at(k, t - 1, 7), at(k, t, 7)))
                    .max(step(at(k, 7, t - 1), at(k, 7, t)));
            }
        }
        assert!(across <= inside.max(24), "{across} against {inside}");
        // Each channel is its own noise, about its middle, using most of its range.
        for c in 0..4 {
            let (mut low, mut high, mut sum) = (255u8, 0u8, 0u64);
            for v in &noise {
                low = low.min(v[c]);
                high = high.max(v[c]);
                sum += v[c] as u64;
            }
            let mean = sum as f64 / noise.len() as f64;
            assert!(low < 40 && high > 215, "channel {c}: {low}..{high}");
            assert!((mean - 127.5).abs() < 12.0, "channel {c}: mean {mean}");
        }
        assert!(noise.iter().any(|v| v[0].abs_diff(v[1]) > 60));
    }
}
