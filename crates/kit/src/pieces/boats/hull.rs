//! A boat's hull: its lines, the strakes over them, the rail round it and the boards inside.
//!
//! The boat lies along x with its bow at +x; y = 0 is the water it floats in.

use std::f32::consts::FRAC_PI_2;

use engine_core::math::{Quat, Vec2, Vec3};
use engine_render::{Mesh, Vertex};

use crate::build::Builder;
use crate::grain::LENGTH;
use crate::mats::{Mat, Wood};

/// Along a hull: from -1 at the stern to 1 at the stem.
const STATIONS: usize = 22;

/// The shape of a hull.
#[derive(Debug, Clone, Copy)]
pub struct Lines {
    /// Half its length and half its breadth at the rail, meters.
    pub half: f32,
    pub wide: f32,
    /// How deep the keel lies, and how high the rail stands amidships.
    pub deep: f32,
    pub free: f32,
    /// How much higher the rail is at the bow and at the stern.
    pub bow: f32,
    pub stern: f32,
    /// How far the breadth is carried toward each end: 2 begins to narrow amidships, 8 is a
    /// barge.
    pub fore: f32,
    pub aft: f32,
    /// The breadth of the bow and of the stern, as shares: 0 is a stem.
    pub nose: f32,
    pub transom: f32,
    /// How round a rib is: 0.25 a box with rounded corners, 0.8 a bowl.
    pub round: f32,
    /// How far the bow leans out over the water, and the stern.
    pub rake: [f32; 2],
}

fn ease(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Lines {
    /// Half the breadth at the rail.
    fn breadth(&self, t: f32) -> f32 {
        let (full, end) = if t > 0.0 {
            (self.fore, self.nose)
        } else {
            (self.aft, self.transom)
        };
        let narrow = (1.0 - t.abs().min(1.0).powf(full)).max(0.0).powf(0.86);
        self.wide * (end + (1.0 - end) * narrow)
    }

    /// How high the rail is.
    pub fn sheer(&self, t: f32) -> f32 {
        let rise = if t > 0.0 { self.bow } else { self.stern };
        self.free + rise * t.abs().powf(2.3)
    }

    fn keel(&self, t: f32) -> f32 {
        // It comes up toward the ends.
        -self.deep * (1.0 - 0.75 * t.abs().powi(5))
    }

    /// The side at `t` along it, `v` of the way from the keel (0) up to the rail (1).
    pub fn skin(&self, t: f32, v: f32) -> Vec3 {
        let ends = t.abs().powi(3);
        let round = self.round + (1.05 - self.round) * ends * (1.0 - self.nose);
        let flare = 1.0 - 0.1 * (1.0 - v);
        let lean = if t > 0.0 { self.rake[0] } else { -self.rake[1] };
        Vec3::new(
            self.half * t + lean * t.abs().powi(6) * (v - 1.0),
            self.keel(t) + (self.sheer(t) - self.keel(t)) * v,
            self.breadth(t) * (v * FRAC_PI_2).sin().max(0.0).powf(round) * flare,
        )
    }

    /// Which way the side looks.
    fn out(&self, t: f32, v: f32) -> Vec3 {
        let e = 0.02;
        let along = self.skin((t + e).min(1.0), v) - self.skin((t - e).max(-1.0), v);
        let up = self.skin(t, (v + e).min(1.0)) - self.skin(t, (v - e).max(0.0));
        along.cross(up).normalize_or(Vec3::Z)
    }

    /// The height `y` as a share of the way up the side.
    pub fn level(&self, t: f32, y: f32) -> f32 {
        ((y - self.keel(t)) / (self.sheer(t) - self.keel(t))).clamp(0.0, 1.0)
    }

    /// Half the room inside at height `y`, `x` along the hull.
    pub fn room(&self, x: f32, y: f32) -> f32 {
        // (The ends lean: the side stands farther in the lower one looks.)
        let mut t = x / self.half;
        for _ in 0..10 {
            let q = t.clamp(-1.0, 1.0);
            t = (x - (self.skin(q, self.level(q, y)).x - self.half * q)) / self.half;
        }
        if t.abs() > 0.985 {
            return 0.0;
        }
        (self.skin(t, self.level(t, y)).z - 0.05).max(0.0)
    }
}

/// The stations of a hull, closer together toward its ends, where it curves.
fn station(i: usize) -> f32 {
    let u = i as f32 / STATIONS as f32 * 2.0 - 1.0;
    u * 1.3 - 0.3 * u * u * u
}

/// The colours of a hull: the wood of its strakes, and what its top strake and rail are
/// painted.
#[derive(Debug, Clone, Copy)]
pub struct Coat {
    pub wood: Vec3,
    pub paint: Vec3,
}

/// What a hull has been through at `at`: green and dark where the water keeps it wet, pale
/// where it dries.
fn weather(at: Vec3, k: f32) -> Vec3 {
    let run = 0.035 * (at.x * 3.1 + k).sin() + 0.02 * (at.x * 9.7 - k).sin();
    let dry = ease(0.0, 0.2, at.y + run);
    let salt = 1.0 + 0.16 * ease(0.1, 0.16, at.y + run) * (1.0 - ease(0.16, 0.32, at.y + run));
    let streak = 1.0 - 0.12 * (0.5 + 0.5 * (at.x * 21.0 + k * 3.0).sin()).powi(3);
    Vec3::new(0.3, 0.42, 0.27).lerp(Vec3::ONE, dry) * salt * streak
}

/// A band between two lines of points, `(a, b, normal)` from one end to the other.
fn band(mesh: &mut Mesh, line: &[(Vec3, Vec3, Vec3)], turned: bool, shade: &dyn Fn(Vec3) -> Vec3) {
    lapped(mesh, line, turned, shade, 1.0);
}

/// [`band`], its upper line in the shadow of what laps over it: `under` as bright.
fn lapped(
    mesh: &mut Mesh,
    line: &[(Vec3, Vec3, Vec3)],
    turned: bool,
    shade: &dyn Fn(Vec3) -> Vec3,
    under: f32,
) {
    let base = mesh.vertices.len() as u32;
    let mut run = 0.0;
    for (i, &(a, b, n)) in line.iter().enumerate() {
        if i > 0 {
            run += (a - line[i - 1].0).length();
        }
        let wide = (b - a).length();
        for (p, u, dark) in [(a, 0.0, 1.0), (b, wide, under)] {
            // (The grain is painted 0.5 m across and 2 m along.)
            let mut v = Vertex::new(p, n, Vec2::new(u, run) / LENGTH);
            let c = shade(p) * dark;
            v.color = [c.x, c.y, c.z, 1.0];
            mesh.vertices.push(v);
        }
    }
    for i in 0..line.len() as u32 - 1 {
        let q = base + i * 2;
        // Along x first, then up.
        let (a, b, c, d) = (q, q + 2, q + 1, q + 3);
        if turned {
            mesh.indices.extend_from_slice(&[a, c, b, b, c, d]);
        } else {
            mesh.indices.extend_from_slice(&[a, b, c, b, d, c]);
        }
    }
}

const SIDES: [f32; 2] = [-1.0, 1.0];

fn mirror(p: Vec3, side: f32) -> Vec3 {
    Vec3::new(p.x, p.y, p.z * side)
}

/// The outside: strake over strake, each lapped over the one below, each length of plank its
/// own shade, the top one painted, and the flat stern (or bow) closed with boards.
pub fn planking(b: &mut Builder, l: &Lines, coat: Coat, strakes: usize) {
    let k = b.rng.range(0.0, 9.0);
    // Below the water nobody sees strakes: one plain band.
    let low = l.level(0.0, -0.18);
    let wood = Mat::Sawn(Wood::Boards);
    for side in SIDES {
        let mut mesh = Mesh::default();
        let line: Vec<_> = (0..=STATIONS)
            .map(|i| {
                let t = station(i);
                let (a, c) = (l.skin(t, 0.0), l.skin(t, low));
                (
                    mirror(a, side),
                    mirror(c, side),
                    mirror(l.out(t, low * 0.5), side),
                )
            })
            .collect();
        band(&mut mesh, &line, side < 0.0, &|_| {
            Vec3::new(0.3, 0.42, 0.27)
        });
        b.tinted(coat.wood);
        b.add(wood, &mesh, Vec3::ZERO, Quat::IDENTITY);
        for s in 0..strakes {
            let v = |n: usize| low + (1.0 - low) * n as f32 / strakes as f32;
            let (v0, v1) = (v(s), v(s + 1));
            let painted = s + 1 == strakes;
            // A strake is two or three planks long, their joints nowhere above each other.
            let first = 4 + b.rng.pick(5);
            let cuts = [0, first, first + 6 + b.rng.pick(4), STATIONS];
            for c in 0..3 {
                let (from, to) = (cuts[c].min(STATIONS), cuts[c + 1].min(STATIONS));
                if to <= from {
                    continue;
                }
                let lap = 0.03;
                let mut mesh = Mesh::default();
                let mut face = Vec::new();
                let mut under = Vec::new();
                for i in from..=to {
                    let t = station(i);
                    let n = l.out(t, (v0 + v1) * 0.5);
                    let (a, up) = (l.skin(t, v0), l.skin(t, v1));
                    // (Flush with the boards across a flat end.)
                    let flat = (i == 0 && l.transom > 0.0) || (i == STATIONS && l.nose > 0.0);
                    let low = a + if flat { Vec3::Z } else { n } * lap;
                    face.push((mirror(low, side), mirror(up, side), mirror(n, side)));
                    under.push((mirror(a, side), mirror(low, side), Vec3::NEG_Y));
                }
                let coat_at = |p: Vec3| {
                    if painted {
                        // Paint wears off at the edge and where ropes rub.
                        let worn = 0.5 + 0.5 * (p.x * 5.3 + k).sin() * (p.x * 13.1 - k).sin();
                        weather(p, k) * (1.0 - 0.3 * worn * worn)
                    } else {
                        weather(p, k)
                    }
                };
                let shadow = if painted { 0.85 } else { 0.52 };
                lapped(&mut mesh, &face, side < 0.0, &coat_at, shadow);
                band(&mut mesh, &under, side < 0.0, &|p| weather(p, k) * 0.3);
                let shade = b.rng.range(0.78, 1.16);
                b.tinted(if painted {
                    coat.paint * b.rng.range(0.9, 1.06)
                } else {
                    coat.wood * shade
                });
                b.add(wood, &mesh, Vec3::ZERO, Quat::IDENTITY);
            }
        }
    }
    // A flat stern or bow, boarded across.
    for (end, share) in [(-1.0f32, l.transom), (1.0, l.nose)] {
        if share <= 0.0 {
            continue;
        }
        let rows = strakes + 1;
        for r in 0..rows {
            let v = |n: usize| low * 0.6 + (1.0 - low * 0.6) * n as f32 / rows as f32;
            let (p, q) = (l.skin(end, v(r)), l.skin(end, v(r + 1)));
            let up = (q - p).with_z(0.0).normalize_or(Vec3::Y);
            let n = Vec3::new(up.y, -up.x, 0.0) * end;
            let mut mesh = Mesh::default();
            band(
                &mut mesh,
                &[(mirror(p, -1.0), mirror(q, -1.0), n), (p, q, n)],
                end > 0.0,
                &|p| weather(p, k),
            );
            let painted = r + 1 == rows;
            let shade = b.rng.range(0.78, 1.16);
            b.tinted(if painted {
                coat.paint
            } else {
                coat.wood * shade
            });
            b.add(wood, &mesh, Vec3::ZERO, Quat::IDENTITY);
        }
    }
    b.plain();
}

/// The inside of the sides from the height `floor` up to the rail, with its ribs.
pub fn lining(b: &mut Builder, l: &Lines, floor: f32, wood: Vec3, ribs: bool) {
    let inset = 0.045;
    let inside = |t: f32, v: f32| {
        let n = l.out(t, v);
        let p = l.skin(t, v) - n * inset;
        Vec3::new(p.x, p.y, p.z.max(0.0))
    };
    for side in SIDES {
        let mut mesh = Mesh::default();
        for (lo, hi) in [(0.0f32, 0.5f32), (0.5, 1.0)] {
            let line: Vec<_> = (0..=STATIONS)
                .map(|i| {
                    let t = station(i) * 0.985;
                    let v0 = l.level(t, floor - 0.03);
                    let (a, c) = (v0 + (1.0 - v0) * lo, v0 + (1.0 - v0) * hi);
                    (
                        mirror(inside(t, a), side),
                        mirror(inside(t, c), side),
                        mirror(-l.out(t, (a + c) * 0.5), side),
                    )
                })
                .collect();
            band(&mut mesh, &line, side > 0.0, &|p| {
                Vec3::splat(0.55 + 0.35 * ease(floor, l.free, p.y))
            });
        }
        b.tinted(wood * b.rng.range(0.7, 0.85));
        b.add(Mat::Sawn(Wood::Boards), &mesh, Vec3::ZERO, Quat::IDENTITY);
        if !ribs {
            continue;
        }
        let n = (l.half * 2.0 / 0.55) as usize;
        for i in 1..n {
            let t = i as f32 / n as f32 * 2.0 - 1.0;
            let v0 = l.level(t, floor);
            let line: Vec<Vec3> = (0..=3)
                .map(|j| {
                    let v = v0 + (0.98 - v0) * j as f32 / 3.0;
                    mirror(inside(t, v) - l.out(t, v) * 0.02, side)
                })
                .collect();
            b.tinted(wood * b.rng.range(0.55, 0.85));
            swept(b, Mat::Sawn(Wood::Boards), &line, 0.055, 0.05);
        }
    }
    b.plain();
}

/// A squared timber `w` wide and `h` high that follows `line`.
pub fn swept(b: &mut Builder, mat: Mat, line: &[Vec3], w: f32, h: f32) {
    let mut mesh = Mesh::default();
    let last = line.len() - 1;
    let frames: Vec<_> = (0..=last)
        .map(|i| {
            let way = (line[(i + 1).min(last)] - line[i.saturating_sub(1)]).normalize_or(Vec3::X);
            let up = if way.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
            let side = way.cross(up).normalize_or(Vec3::Z);
            (line[i], side, side.cross(way))
        })
        .collect();
    let corner = |i: usize, s: f32, u: f32| {
        let (p, side, up) = frames[i];
        p + side * (s * w * 0.5) + up * (u * h * 0.5)
    };
    // Its four faces, each from one corner to the next round it.
    let round = [(-1.0f32, 1.0f32), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)];
    for f in 0..4 {
        let ((s0, u0), (s1, u1)) = (round[f], round[(f + 1) % 4]);
        let face: Vec<_> = (0..=last)
            .map(|i| {
                let (_, side, up) = frames[i];
                let n = side * ((s0 + s1) * 0.5) + up * ((u0 + u1) * 0.5);
                (corner(i, s0, u0), corner(i, s1, u1), n)
            })
            .collect();
        band(&mut mesh, &face, true, &|_| Vec3::ONE);
    }
    for (i, out) in [(0usize, -1.0f32), (last, 1.0)] {
        let (_, side, up) = frames[i];
        let n = up.cross(side) * out;
        let base = mesh.vertices.len() as u32;
        for (s, u) in round {
            mesh.vertices.push(Vertex::new(
                corner(i, s, u),
                n,
                Vec2::new(s * w, u * h * 0.1) / LENGTH,
            ));
        }
        if out < 0.0 {
            mesh.indices
                .extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
        } else {
            mesh.indices
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
    b.add(mat, &mesh, Vec3::ZERO, Quat::IDENTITY);
}

/// The rail along both sides, a rubbing strake under it, the stem and what closes the ends.
pub fn rail(b: &mut Builder, l: &Lines, coat: Coat, thick: f32) {
    let wood = Mat::Sawn(Wood::Boards);
    for side in SIDES {
        let along = |v: f32, off: f32, up: f32| -> Vec<Vec3> {
            (0..=STATIONS)
                .map(|i| {
                    let t = station(i);
                    let p = l.skin(t, v) + l.out(t, v).with_y(0.0).normalize_or(Vec3::Z) * off;
                    mirror(p + Vec3::Y * up, side)
                })
                .collect()
        };
        b.tinted(coat.wood * b.rng.range(1.05, 1.25));
        swept(b, wood, &along(1.0, 0.0, thick * 0.3), thick * 1.7, thick);
        // (Short of the ends, where it would stand out past them.)
        b.tinted(coat.wood * b.rng.range(0.6, 0.8));
        let rub = along(0.8, 0.045, 0.0);
        swept(b, wood, &rub[1..STATIONS - 1], 0.06, 0.07);
    }
    for (end, share) in [(-1.0f32, l.transom), (1.0, l.nose)] {
        b.tinted(coat.wood * b.rng.range(0.85, 1.05));
        if share > 0.0 {
            let p = l.skin(end, 1.0) + Vec3::Y * thick * 0.3;
            let z = p.z + thick * 0.8;
            swept(
                b,
                wood,
                &[Vec3::new(p.x, p.y, -z), Vec3::new(p.x, p.y, z)],
                thick * 1.7,
                thick * 1.05,
            );
            continue;
        }
        // The stem, standing a hand over the rail.
        let mut line: Vec<Vec3> = (0..=6)
            .map(|i| l.skin(end, i as f32 / 6.0).with_z(0.0) + Vec3::X * end * 0.05)
            .collect();
        let top = line[6];
        line.push(top + Vec3::new(end * 0.05, 0.24, 0.0));
        swept(b, wood, &line, 0.13, 0.17);
        b.tinted(coat.paint);
        b.cube(
            Mat::Boards,
            Vec3::new(0.2, 0.06, 0.16),
            top + Vec3::new(end * 0.055, 0.27, 0.0),
        );
    }
    b.plain();
}

/// Boards the long way over the hull at height `y`, from `x0` to `x1`, cut to its sides; a
/// dark floor under them, for the gaps.
pub fn deck(b: &mut Builder, l: &Lines, y: f32, [x0, x1]: [f32; 2], wood: Vec3, board: f32) {
    // (A leaning bow or stern ends sooner down here than its rail does.)
    let inside = |from: f32, to: f32| {
        (0..=60)
            .map(|i| from + (to - from) * i as f32 / 60.0)
            .find(|x| l.room(*x, y) > 0.0)
            .unwrap_or(from)
    };
    let (x0, x1) = (inside(x0, x1), inside(x1, x0));
    let mut mesh = Mesh::default();
    let n = 14;
    let line: Vec<_> = (0..=n)
        .map(|i| {
            let x = x0 + (x1 - x0) * i as f32 / n as f32;
            let z = l.room(x, y);
            let at = Vec3::new(x, y - 0.025, z);
            (at, mirror(at, -1.0), Vec3::Y)
        })
        .collect();
    band(&mut mesh, &line, false, &|_| Vec3::ONE);
    b.tinted(wood * 0.4);
    b.add(Mat::Sawn(Wood::Boards), &mesh, Vec3::ZERO, Quat::IDENTITY);
    let widest = (0..=40)
        .map(|i| l.room(x0 + (x1 - x0) * i as f32 / 40.0, y))
        .fold(0.0f32, f32::max);
    let rows = (widest * 2.0 / board).ceil() as i32;
    for r in 0..rows {
        let z = (r as f32 - (rows - 1) as f32 * 0.5) * board;
        let reach = z.abs() + board * 0.5 - 0.03;
        // Where there is room for it.
        let fits = |x: f32| l.room(x, y) >= reach;
        let steps = 60;
        let xs: Vec<f32> = (0..=steps)
            .map(|i| x0 + (x1 - x0) * i as f32 / steps as f32)
            .filter(|x| fits(*x))
            .collect();
        let (Some(&a), Some(&c)) = (xs.first(), xs.last()) else {
            continue;
        };
        if c - a < 0.2 {
            continue;
        }
        // Two lengths of board, butted.
        let cut = a + (c - a) * b.rng.range(0.3, 0.7);
        let whole = c - a < 2.4;
        for (p, q) in if whole {
            vec![(a, c)]
        } else {
            vec![(a, cut - 0.004), (cut + 0.004, c)]
        } {
            b.tinted(wood * b.rng.range(0.72, 1.18));
            b.cube_r(
                Mat::Boards,
                Vec3::new(q - p, 0.03, board - 0.012),
                Vec3::new((p + q) * 0.5, y + b.rng.s() * 0.003, z),
                Quat::IDENTITY,
            );
        }
    }
    b.plain();
}
