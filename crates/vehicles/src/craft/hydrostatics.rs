//! Hydrostatics: how a craft floats, and whether it comes back up when it heels.
//!
//! The craft's drawn surface is voxelized (closed bodies filled, see
//! [`crate::fluid::voxel`]), so a hull, a pontoon, an airbag or a capsule displaces exactly
//! the water its shape does. For a heel angle the craft is turned about its length (and freely
//! in trim, so it settles bow up or down as it would), the waterline is found where the
//! displaced sea water weighs what the craft weighs, and the centre of that volume is the
//! centre of buoyancy B. The craft's weight acts at its centre of mass G, so the horizontal
//! distance between them, the righting arm GZ, is what turns it back upright (positive) or
//! further over (negative). The GZ curve from 0° to 180° tells the whole story:
//!
//! - its slope at 0° is the metacentric height GM, how stiff it is upright (and, with the
//!   roll inertia, its roll period);
//! - where it falls back through zero is the angle of vanishing stability: past it the craft
//!   goes over;
//! - if it is still negative near 180°, upside down is a stable way to float too (Apollo's
//!   "stable 2", which its uprighting bags were there to fix);
//! - a beam gale's heeling arm against it gives the steady heel in a wind, or a capsize.

use engine_core::math::{Quat, Vec3};

use super::catalog::PartKind;
use super::physics::G0;
use super::resolve::Placed;
use super::stats;
use super::tunnel;
use crate::fluid::voxel::{Voxels, voxelize};

/// Sea water, kg/m³.
pub const SEA_WATER: f32 = 1025.0;
/// The beam wind the stability is checked against (a gale, Beaufort 8), m/s.
pub const GALE_MS: f32 = 20.0;
/// Air density for the wind, kg/m³.
const AIR: f32 = 1.225;
/// Drag coefficient of the side the wind sees.
const WIND_CD: f32 = 1.2;
/// Heel angles of the curve, every this many degrees from 0 to 180.
pub const STEP_DEG: f32 = 5.0;

/// A craft's shape as filled cells around its centre of mass, with its weight.
#[derive(Debug, Clone)]
pub struct Body {
    /// Cell centres relative to the centre of mass, craft frame (+Y up, −Z forward).
    pub cells: Vec<Vec3>,
    /// Cell size, m.
    pub cell: f32,
    pub mass: f32,
    /// Centre of mass, craft frame.
    pub com: Vec3,
    /// Moment of inertia about the craft's length (Z) through the centre of mass, kg·m².
    pub roll_inertia: f32,
    /// The craft seen end on: its outline across (x) and up (y), relative to the centre of
    /// mass.
    pub section: Section,
}

/// A craft's end-on outline as a bitmap (x across, y up), relative to its centre of mass.
#[derive(Debug, Clone, Default)]
pub struct Section {
    /// Lower corner (x, y), m.
    pub lo: [f32; 2],
    /// Pixel size, m.
    pub px: f32,
    pub w: usize,
    pub h: usize,
    /// Row-major, from the bottom row.
    pub on: Vec<bool>,
}

impl Section {
    /// Is the craft there at (x, y) (craft frame relative to the centre of mass)?
    pub fn at(&self, x: f32, y: f32) -> bool {
        let i = ((x - self.lo[0]) / self.px).floor();
        let j = ((y - self.lo[1]) / self.px).floor();
        if i < 0.0 || j < 0.0 || i as usize >= self.w || j as usize >= self.h {
            return false;
        }
        self.on[i as usize + self.w * j as usize]
    }

    /// Half the diagonal of its box around the centre of mass, m (what to fit in a view).
    pub fn reach(&self) -> f32 {
        let hi = [
            self.lo[0] + self.w as f32 * self.px,
            self.lo[1] + self.h as f32 * self.px,
        ];
        let mut r: f32 = 0.0;
        for x in [self.lo[0], hi[0]] {
            for y in [self.lo[1], hi[1]] {
                r = r.max((x * x + y * y).sqrt());
            }
        }
        r
    }

    /// Rasterize triangles seen along Z.
    fn of(tris: &[[Vec3; 3]], com: Vec3, res: usize) -> Self {
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for t in tris {
            for p in t {
                lo = lo.min(*p - com);
                hi = hi.max(*p - com);
            }
        }
        if lo.x > hi.x {
            return Self::default();
        }
        let px = ((hi.x - lo.x).max(hi.y - lo.y) / res as f32).max(1e-3);
        let w = ((hi.x - lo.x) / px).ceil() as usize + 2;
        let h = ((hi.y - lo.y) / px).ceil() as usize + 2;
        let lo2 = [lo.x - px, lo.y - px];
        let mut on = vec![false; w * h];
        for t in tris {
            let q = t.map(|p| {
                let d = p - com;
                [(d.x - lo2[0]) / px, (d.y - lo2[1]) / px]
            });
            let area = (q[1][0] - q[0][0]) * (q[2][1] - q[0][1])
                - (q[2][0] - q[0][0]) * (q[1][1] - q[0][1]);
            let x0 = q
                .iter()
                .map(|v| v[0])
                .fold(f32::MAX, f32::min)
                .floor()
                .max(0.0) as usize;
            let x1 = (q.iter().map(|v| v[0]).fold(f32::MIN, f32::max).ceil() as usize).min(w);
            let y0 = q
                .iter()
                .map(|v| v[1])
                .fold(f32::MAX, f32::min)
                .floor()
                .max(0.0) as usize;
            let y1 = (q.iter().map(|v| v[1]).fold(f32::MIN, f32::max).ceil() as usize).min(h);
            // Corners and centre, so slivers smaller than a pixel still leave a mark.
            let mid = [
                (q[0][0] + q[1][0] + q[2][0]) / 3.0,
                (q[0][1] + q[1][1] + q[2][1]) / 3.0,
            ];
            for v in q.iter().chain(std::iter::once(&mid)) {
                let (i, j) = (v[0] as usize, v[1] as usize);
                if i < w && j < h {
                    on[i + w * j] = true;
                }
            }
            if area.abs() < 1e-6 {
                continue;
            }
            for j in y0..y1 {
                for i in x0..x1 {
                    let (x, y) = (i as f32 + 0.5, j as f32 + 0.5);
                    let e = |a: [f32; 2], b: [f32; 2]| {
                        ((b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0])) / area
                    };
                    if e(q[0], q[1]) >= 0.0 && e(q[1], q[2]) >= 0.0 && e(q[2], q[0]) >= 0.0 {
                        on[i + w * j] = true;
                    }
                }
            }
        }
        // Close pinholes left between small triangles: grow by a pixel, then shrink back.
        let grow = |src: &[bool], keep: bool| -> Vec<bool> {
            let mut out = src.to_vec();
            for j in 0..h {
                for i in 0..w {
                    let mut any = !keep;
                    for (di, dj) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                        let (x, y) = (i as i32 + di, j as i32 + dj);
                        let v = x >= 0
                            && y >= 0
                            && (x as usize) < w
                            && (y as usize) < h
                            && src[x as usize + w * y as usize];
                        if keep {
                            any |= v;
                        } else {
                            any &= v;
                        }
                    }
                    out[i + w * j] = if keep {
                        src[i + w * j] || any
                    } else {
                        src[i + w * j] && any
                    };
                }
            }
            out
        };
        let on = grow(&grow(&on, true), false);
        Self {
            lo: lo2,
            px,
            w,
            h,
            on,
        }
    }
}

/// How the craft floats at one heel.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pose {
    pub heel_deg: f32,
    /// Bow down positive, deg.
    pub trim_deg: f32,
    /// Height of the water above the centre of mass, m.
    pub water_y: f32,
    /// Centre of buoyancy relative to the centre of mass, world axes (x across, y up), m.
    pub b: Vec3,
    /// Righting arm, m: positive turns it back upright.
    pub gz: f32,
    /// Deepest point below the water, m.
    pub draft: f32,
}

impl Pose {
    /// The craft's turn at this pose (craft frame to world, about the centre of mass).
    pub fn rotation(&self) -> Quat {
        turn(self.heel_deg.to_radians(), self.trim_deg.to_radians())
    }
}

/// Heel about the craft's length (its right side down for positive), then trim about the
/// world's crosswise axis (bow down for positive).
fn turn(heel: f32, trim: f32) -> Quat {
    Quat::from_rotation_x(-trim) * Quat::from_rotation_z(-heel)
}

impl Body {
    /// Fill the shape with cells (`budget` = about how many the box holds) and weigh it.
    pub fn of(placed: &[Placed], budget: usize) -> Option<Self> {
        // Stowed airbags are folded away: they displace nothing until inflated.
        let shown: Vec<Placed> = placed
            .iter()
            .filter(|p| {
                !(p.kind == PartKind::Float && p.params.choice("kind") == 1 && !p.params.enabled)
            })
            .cloned()
            .collect();
        let tris = tunnel::triangles(&shown);
        if tris.is_empty() {
            return None;
        }
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for t in &tris {
            for p in t {
                lo = lo.min(*p);
                hi = hi.max(*p);
            }
        }
        let ext = (hi - lo).max(Vec3::splat(0.05));
        let fill = |cell: f32| {
            let size = (ext / cell).ceil().as_uvec3() + 3;
            let size = [size.x as usize, size.y as usize, size.z as usize];
            voxelize(&tris, lo - Vec3::splat(cell), cell, size)
        };
        // A coarse pass to see how much of the box the craft fills, then cells sized so
        // the craft itself (not its box) gets about the budget.
        let budget = budget.max(1000) as f32;
        let coarse = ((ext.x * ext.y * ext.z) / (budget * 0.25)).cbrt();
        let vox = fill(coarse);
        let cell = (coarse * (vox.count().max(1) as f32 / budget).cbrt())
            .max(ext.max_element() / 400.0)
            .min(coarse);
        let vox = fill(cell);
        let mp = stats::mass_props(placed);
        let mut body = Self::from_voxels(&vox, mp.mass, mp.com, mp.tensor.z_axis.z);
        body.section = Section::of(&tris, mp.com, 220);
        Some(body)
    }

    /// From filled cells, a mass at `com` and a roll inertia.
    pub fn from_voxels(v: &Voxels, mass: f32, com: Vec3, roll_inertia: f32) -> Self {
        let [nx, ny, nz] = v.size;
        let mut cells = Vec::new();
        for z in 0..nz {
            for y in 0..ny {
                for x in 0..nx {
                    if v.at(x, y, z) {
                        cells.push(v.to_world(Vec3::new(x as f32, y as f32, z as f32)) - com);
                    }
                }
            }
        }
        Self {
            cells,
            cell: v.cell,
            mass,
            com,
            roll_inertia,
            section: Section::default(),
        }
    }

    /// The whole closed volume, m³.
    pub fn volume(&self) -> f32 {
        self.cells.len() as f32 * self.cell.powi(3)
    }

    /// Settle at a turn: the waterline height and centre of buoyancy (world axes, about the
    /// centre of mass), or `None` if the craft is too heavy to float.
    fn settle(&self, q: Quat, ys: &mut Vec<Vec3>) -> Option<(f32, Vec3, f32)> {
        let need = self.mass / SEA_WATER / self.cell.powi(3);
        if need >= self.cells.len() as f32 || self.cells.is_empty() {
            return None;
        }
        ys.clear();
        ys.extend(self.cells.iter().map(|c| q * *c));
        let c = self.cell;
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for p in ys.iter() {
            lo = lo.min(p.y);
            hi = hi.max(p.y);
        }
        let (mut a, mut b) = (lo - c, hi + c);
        // Each cell is under by the share of its height below the water.
        let under = |h: f32| -> f32 {
            ys.iter()
                .map(|p| ((h - p.y) / c + 0.5).clamp(0.0, 1.0))
                .sum()
        };
        for _ in 0..30 {
            let m = 0.5 * (a + b);
            if under(m) < need {
                a = m;
            } else {
                b = m;
            }
        }
        let h = 0.5 * (a + b);
        let (mut sum, mut w) = (Vec3::ZERO, 0.0);
        for p in ys.iter() {
            let f = ((h - p.y) / c + 0.5).clamp(0.0, 1.0);
            sum += *p * f;
            w += f;
        }
        Some((h, sum / w.max(1e-6), h - lo + 0.5 * c))
    }

    /// Float at a heel, free to trim.
    pub fn pose(&self, heel_deg: f32) -> Option<Pose> {
        let heel = heel_deg.to_radians();
        let mut ys = Vec::with_capacity(self.cells.len());
        let mut at =
            |trim: f32| -> Option<(f32, Vec3, f32)> { self.settle(turn(heel, trim), &mut ys) };
        // Trim until the buoyancy is under the centre of mass along the length.
        let (mut t0, mut t1) = (0.0f32, 0.03f32);
        let mut s0 = at(t0)?;
        let mut best = (s0.1.z.abs(), t0, s0);
        let mut s1 = at(t1)?;
        for _ in 0..8 {
            if s1.1.z.abs() < best.0 {
                best = (s1.1.z.abs(), t1, s1);
            }
            if best.0 < 1e-3 {
                break;
            }
            let d = s1.1.z - s0.1.z;
            if d.abs() < 1e-7 {
                break;
            }
            let t2 = (t1 - s1.1.z * (t1 - t0) / d).clamp(-0.6, 0.6);
            (t0, s0) = (t1, s1);
            t1 = t2;
            s1 = at(t1)?;
        }
        if s1.1.z.abs() < best.0 {
            best = (s1.1.z.abs(), t1, s1);
        }
        let (_, trim, (h, b, draft)) = best;
        Some(Pose {
            heel_deg,
            trim_deg: trim.to_degrees(),
            water_y: h,
            b,
            gz: b.x,
            draft,
        })
    }

    /// The whole picture: upright float, GZ curve, and what it means.
    pub fn stability(&self) -> Stability {
        let volume = self.volume();
        let mut s = Stability {
            mass: self.mass,
            volume,
            ..Stability::default()
        };
        let Some(up) = self.pose(0.0) else {
            return s;
        };
        s.floats = true;
        s.displaced = self.mass / SEA_WATER;
        s.reserve = (volume - s.displaced) / s.displaced.max(1e-6);
        s.upright = up;
        // Stiffness upright, across and along.
        let small = 2.0f32;
        if let Some(p) = self.pose(small) {
            s.gm_t = p.gz / small.to_radians().sin();
        }
        let mut ys = Vec::new();
        let trim = up.trim_deg.to_radians();
        let d = 1.0f32.to_radians();
        if let Some((_, b, _)) = self.settle(turn(0.0, trim + d), &mut ys) {
            // Bow down pushes the buoyancy forward (−Z); it turns the bow back up if so.
            s.gm_l = (up.b.z - b.z) / d.sin();
        }
        s.curve = (0..=(180.0 / STEP_DEG) as usize)
            .filter_map(|i| self.pose(i as f32 * STEP_DEG))
            .collect();
        let gz: Vec<(f32, f32)> = s.curve.iter().map(|p| (p.heel_deg, p.gz)).collect();
        if let Some(m) = gz.iter().copied().max_by(|a, b| a.1.total_cmp(&b.1)) {
            s.max_gz = m;
        }
        // Equilibria: zero crossings. Rising through zero is stable, falling is a tipping
        // point.
        if s.gm_t > 0.0 {
            s.rests.push(0.0);
        }
        for w in gz.windows(2) {
            let ((a, ga), (b, gb)) = (w[0], w[1]);
            if ga < 0.0 && gb >= 0.0 {
                let x = a + (b - a) * (-ga / (gb - ga));
                if x > 3.0 && x < 179.5 {
                    s.rests.push(x);
                }
            }
            let x = a + (b - a) * (ga / (ga - gb));
            if ga > 1e-3 && gb <= 0.0 && s.vanish_deg.is_none() && x < 179.0 {
                s.vanish_deg = Some(x);
            }
        }
        let tail = gz.len().saturating_sub(2);
        s.capsized_stable = gz.get(tail).is_some_and(|g| g.1 < -0.002);
        if s.capsized_stable {
            s.rests.push(180.0);
        }
        s.self_righting = gz
            .iter()
            .skip(1)
            .take(gz.len().saturating_sub(2))
            .all(|g| g.1 > 0.0);
        // Roll period, with a fifth more inertia for the water that rolls with it.
        if s.gm_t > 0.0 {
            s.roll_period_s = Some(
                std::f32::consts::TAU
                    * (self.roll_inertia * 1.2 / (self.mass * G0 * s.gm_t)).sqrt(),
            );
        }
        // A beam gale on the side above the water: area, and its centre's height.
        let q = up.rotation();
        let c = self.cell;
        let mut seen = std::collections::HashSet::new();
        let (mut area, mut moment) = (0.0, 0.0);
        for p in &self.cells {
            let w = q * *p;
            if w.y > up.water_y && seen.insert(((w.y / c) as i32, (w.z / c) as i32)) {
                area += c * c;
                moment += c * c * (w.y - up.water_y);
            }
        }
        s.windage_m2 = area;
        if area > 0.0 {
            let lever = moment / area + 0.5 * up.draft;
            s.wind_arm = 0.5 * AIR * GALE_MS * GALE_MS * WIND_CD * area * lever / (self.mass * G0);
            s.wind_heel_deg = s.heel_in_wind();
        }
        s
    }
}

/// A craft's float and stability.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Stability {
    pub mass: f32,
    /// Closed volume, m³.
    pub volume: f32,
    /// Volume under water, m³.
    pub displaced: f32,
    /// Spare buoyancy as a share of the displaced volume.
    pub reserve: f32,
    pub floats: bool,
    pub upright: Pose,
    /// Metacentric height across (roll) and along (pitch), m.
    pub gm_t: f32,
    pub gm_l: f32,
    /// One pose every [`STEP_DEG`] from 0° to 180°.
    pub curve: Vec<Pose>,
    /// (heel °, GZ m) where the righting arm peaks.
    pub max_gz: (f32, f32),
    /// Where the righting arm falls back through zero, °.
    pub vanish_deg: Option<f32>,
    /// Heels it floats steadily at, °.
    pub rests: Vec<f32>,
    /// Upside down is stable too.
    pub capsized_stable: bool,
    /// It comes back upright from any heel.
    pub self_righting: bool,
    pub roll_period_s: Option<f32>,
    /// Side area above the water, m².
    pub windage_m2: f32,
    /// The gale's heeling arm upright, m.
    pub wind_arm: f32,
    /// Steady heel in the gale (`None`: it goes over, or no wind data).
    pub wind_heel_deg: Option<f32>,
}

impl Stability {
    /// Righting arm at any heel, m (between the curve's samples).
    pub fn gz_at(&self, heel_deg: f32) -> f32 {
        self.pose_at(heel_deg).gz
    }

    /// The pose nearest a heel, blended between samples.
    pub fn pose_at(&self, heel_deg: f32) -> Pose {
        let n = self.curve.len();
        if n == 0 {
            return Pose::default();
        }
        let x = (heel_deg.clamp(0.0, 180.0) / STEP_DEG).min((n - 1) as f32);
        let i = (x.floor() as usize).min(n - 1);
        let j = (i + 1).min(n - 1);
        let t = x - i as f32;
        let (a, b) = (self.curve[i], self.curve[j]);
        let l = |u: f32, v: f32| u + (v - u) * t;
        Pose {
            heel_deg,
            trim_deg: l(a.trim_deg, b.trim_deg),
            water_y: l(a.water_y, b.water_y),
            b: a.b.lerp(b.b, t),
            gz: l(a.gz, b.gz),
            draft: l(a.draft, b.draft),
        }
    }

    /// The gale's heeling arm at a heel, m (falls off as cos² of the heel).
    pub fn wind_arm_at(&self, heel_deg: f32) -> f32 {
        self.wind_arm * heel_deg.to_radians().cos().powi(2)
    }

    /// Where the righting arm first holds the gale's heeling arm.
    fn heel_in_wind(&self) -> Option<f32> {
        let mut prev: Option<(f32, f32)> = None;
        let stop = self.vanish_deg.unwrap_or(180.0);
        let mut h = 0.0;
        while h <= stop {
            let d = self.gz_at(h) - self.wind_arm_at(h);
            if d >= 0.0 {
                return Some(match prev {
                    Some((ph, pd)) => ph + (h - ph) * (-pd / (d - pd)),
                    None => h,
                });
            }
            prev = Some((h, d));
            h += 0.5;
        }
        None
    }
}

/// Float a craft (about 40,000 cells: a few tenths of a second).
pub fn analyse(placed: &[Placed]) -> Option<Stability> {
    Body::of(placed, 40_000).map(|b| b.stability())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A solid box barge of cells.
    fn barge(len: f32, beam: f32, depth: f32, cell: f32, mass: f32, kg: f32) -> Body {
        let size = [
            (beam / cell).round() as usize,
            (depth / cell).round() as usize,
            (len / cell).round() as usize,
        ];
        let v = Voxels {
            size,
            origin: Vec3::new(
                -beam * 0.5 + cell * 0.5,
                cell * 0.5,
                -len * 0.5 + cell * 0.5,
            ),
            cell,
            solid: vec![true; size[0] * size[1] * size[2]],
        };
        let i = mass * (beam * beam + depth * depth) / 12.0;
        Body::from_voxels(&v, mass, Vec3::new(0.0, kg, 0.0), i)
    }

    #[test]
    fn a_box_barge_floats_and_rights_by_the_textbook() {
        // 10 x 4 x 2 m, 20 t, centre of mass 0.8 m above the keel.
        let (l, b, d, m, kg) = (10.0, 4.0, 2.0, 20_000.0, 0.8);
        let body = barge(l, b, d, 0.1, m, kg);
        let s = body.stability();
        assert!(s.floats);
        let t = m / (SEA_WATER * l * b);
        let draft = s.upright.draft;
        assert!((draft - t).abs() < 0.03, "draft {draft:.3} vs {t:.3}");
        // GM = KB + BM − KG = T/2 + B²/12T − KG.
        let gm = t / 2.0 + b * b / (12.0 * t) - kg;
        assert!(
            (s.gm_t - gm).abs() < 0.08 * gm,
            "GM {:.3} vs {gm:.3}",
            s.gm_t
        );
        // Wall sided, GZ = sin φ (GM + BM tan²φ / 2) until the deck edge goes under (about
        // 22° here).
        let phi = 15.0f32.to_radians();
        let bm = b * b / (12.0 * t);
        let wall = phi.sin() * (gm + 0.5 * bm * phi.tan().powi(2));
        let gz = s.gz_at(15.0);
        assert!(
            (gz - wall).abs() < 0.06 * wall,
            "GZ(15°) {gz:.3} vs {wall:.3}"
        );
        assert!(s.rests.first() == Some(&0.0));
        assert!(s.vanish_deg.is_some_and(|v| v > 40.0 && v < 120.0));
        assert!(s.roll_period_s.is_some_and(|p| p > 1.0 && p < 6.0));
        assert!(s.wind_heel_deg.is_some_and(|h| h > 0.0 && h < 15.0));
    }

    #[test]
    fn top_heavy_and_overweight_barges() {
        // Centre of mass near the deck of a narrow barge: it turns turtle and floats
        // upside down.
        let s = barge(10.0, 2.0, 2.0, 0.1, 15_000.0, 1.9).stability();
        assert!(s.floats && s.gm_t < 0.0, "GM {}", s.gm_t);
        assert_eq!(s.rests, vec![180.0]);
        assert!(s.capsized_stable && !s.self_righting && s.vanish_deg.is_none());
        // A wider one with its weight a little high lolls: it floats steadily to one side.
        let s = barge(10.0, 3.0, 2.0, 0.1, 30_000.0, 1.35).stability();
        assert!(s.gm_t < 0.0, "GM {}", s.gm_t);
        assert!(
            s.rests.iter().any(|r| *r > 5.0 && *r < 60.0),
            "{:?}",
            s.rests
        );
        // Heavier than the water it can push aside: it sinks.
        let s = barge(4.0, 2.0, 1.0, 0.1, 9_000.0, 0.5).stability();
        assert!(!s.floats);
    }

    fn stability_of(name: &str, bags: bool) -> Stability {
        let mut d = crate::craft::presets::by_name(name).unwrap();
        for p in d.parts.iter_mut() {
            if p.part == PartKind::Float && p.param("kind") == 1.0 {
                p.enabled = bags;
            }
        }
        Body::of(&crate::craft::resolve(&d), 20_000)
            .unwrap()
            .stability()
    }

    #[test]
    fn the_uprighting_bags_right_the_capsule() {
        let s = stability_of("splashdown_capsule", true);
        assert!(s.floats && s.gm_t > 0.1, "GM {}", s.gm_t);
        assert!(s.self_righting, "{:?}", s.rests);
        assert_eq!(s.rests, vec![0.0]);
        // Stowed, it can come to rest on its side.
        let s = stability_of("splashdown_capsule", false);
        assert!(!s.self_righting);
        assert!(
            s.rests.iter().any(|r| *r > 45.0 && *r < 135.0),
            "{:?}",
            s.rests
        );
    }

    #[test]
    fn boats_and_floatplanes_float_upright() {
        for name in ["speedboat", "floatplane"] {
            let s = stability_of(name, true);
            assert!(s.floats && s.reserve > 0.8, "{name}: reserve {}", s.reserve);
            assert!(s.gm_t > 0.3 && s.rests[0] == 0.0, "{name}: GM {}", s.gm_t);
            assert!(
                s.vanish_deg.is_some_and(|v| v > 70.0),
                "{name}: {:?}",
                s.vanish_deg
            );
            assert!(
                s.upright.trim_deg.abs() < 5.0,
                "{name}: trim {}",
                s.upright.trim_deg
            );
            assert!(
                s.wind_heel_deg.is_some_and(|h| h < 15.0),
                "{name}: {:?}",
                s.wind_heel_deg
            );
        }
    }
}
