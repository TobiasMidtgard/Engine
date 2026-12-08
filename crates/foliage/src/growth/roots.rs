//! Roots a tree shows above the ground: stilt roots arching out of the trunk (a red
//! mangrove's, a screw pine's props), cords hanging from the limbs and the pillars they
//! thicken into once they reach the ground (a banyan's), pegs and knees standing out of the
//! mud (a grey mangrove's breathing roots, a swamp cypress's knees), and roots running out
//! over the ground from the trunk's foot.
//!
//! They are drawn from the tree as it stands ([`TreeRoots`]): nothing here feeds back into
//! how it grew. Every root is placed from its own seed, so a tree keeps the same roots at
//! every level of detail while the far ones leave the thin ones out.

use engine_core::math::{Rng, Vec3, Vec4, smoothstep};

use super::graph::{Tree, TreeRoots};
use super::shape::{LIGHT_TREE, UP, mix3, rgba};
use crate::meshgen::MeshBuilder;

/// A shoot of the tree as it stands: its nodes and its width at each.
pub(super) struct Limb<'a> {
    pub points: &'a [Vec3],
    pub radii: &'a [f32],
    pub trunk: bool,
}

/// How far under the ground a root ends: a plant stands on ground that is never quite level.
const UNDER_M: f32 = 0.6;
const GOLDEN: f32 = 2.399_963;

/// Near (every root in the round), middle (fewer sides and joints, no cords) or far (stilts
/// and pillars as a few straight pieces).
#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Level {
    Far,
    Middle,
    Near,
}

/// Draws `tr`'s roots under `limbs` (its shoots as grown, the trunk among them).
pub(super) fn draw(
    tr: &Tree,
    limbs: &[Limb],
    seed: u64,
    detail: f32,
    stems: &mut MeshBuilder,
    glow: &mut MeshBuilder,
) {
    let r = &tr.roots;
    let Some(trunk) = limbs.iter().find(|l| l.trunk && l.points.len() >= 2) else {
        return;
    };
    let level = if detail >= LIGHT_TREE {
        Level::Near
    } else if detail >= 0.1 {
        Level::Middle
    } else {
        Level::Far
    };
    let color = mix3(tr.wood_color, r.color, r.color_mix.clamp(0.0, 1.0));
    let top = trunk.points.last().map_or(0.0, |p| p.y);
    if r.stilts > 0 {
        // A young tree's stilts leave from no higher than half way up it.
        let height = r.stilt_height_m.min(top * 0.5);
        let turn = Rng::new(seed ^ 0x57).range(0.0, std::f32::consts::TAU);
        for i in 0..r.stilts {
            let mut g = Rng::new(seed ^ 0x5717 ^ (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let u = (i as f32 + g.range(0.2, 0.8)) / r.stilts as f32;
            let h = height * (0.2 + 0.8 * u);
            let az = turn + i as f32 * GOLDEN + g.range(-0.3, 0.3);
            let radial = Vec3::new(az.cos(), 0.0, az.sin());
            let (at, wide) = at_height(trunk, h);
            let r0 = (wide * r.stilt_radius * g.range(0.8, 1.2)).clamp(0.012, 0.2);
            let reach = h * r.stilt_reach * g.range(0.75, 1.25) + wide;
            arch(
                at + radial * (wide * 0.5),
                radial,
                reach,
                r0,
                r.stilt_arch,
                r.stilt_forks,
                &mut g,
                level,
                color,
                stems,
            );
        }
    }
    if r.hanging_every_m > 0.0 {
        let (_, wide) = at_height(trunk, 1.3);
        hanging(r, limbs, wide, seed, level, color, stems, glow);
    }
    if r.pegs > 0 {
        let (_, wide) = at_height(trunk, 0.3);
        pegs(r, wide, seed, level, color, stems);
    }
    if r.surface > 0 && level > Level::Far {
        let turn = Rng::new(seed ^ 0x5f).range(0.0, std::f32::consts::TAU);
        for i in 0..r.surface {
            let mut g = Rng::new(seed ^ 0x50f ^ (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let az =
                turn + (i as f32 + g.range(-0.3, 0.3)) / r.surface as f32 * std::f32::consts::TAU;
            let (_, foot) = at_height(trunk, 0.05);
            let (at, wide) = at_height(trunk, foot * g.range(0.5, 1.4));
            let radial = Vec3::new(az.cos(), 0.0, az.sin());
            run(
                at + radial * (wide * 0.6),
                az,
                r.surface_m * g.range(0.55, 1.15),
                wide * g.range(0.28, 0.45),
                1,
                &mut g,
                level,
                color,
                stems,
            );
        }
    }
}

/// The trunk's place and half-width at height `h` over the ground.
fn at_height(trunk: &Limb, h: f32) -> (Vec3, f32) {
    let n = trunk.points.len();
    for k in 1..n {
        let (a, b) = (trunk.points[k - 1], trunk.points[k]);
        if b.y >= h && b.y > a.y {
            let f = ((h - a.y) / (b.y - a.y)).clamp(0.0, 1.0);
            let (ra, rb) = (radius(trunk, k - 1), radius(trunk, k));
            return (a.lerp(b, f), ra + (rb - ra) * f);
        }
    }
    (trunk.points[n - 1], radius(trunk, n - 1))
}

fn radius(l: &Limb, k: usize) -> f32 {
    l.radii.get(k).copied().unwrap_or(0.01)
}

/// Wood sways with its height over the ground, as the tree's own does: a root stays with the
/// limb it hangs from and stands still where it enters the ground.
fn sway(y: f32) -> f32 {
    (y / 3.0).clamp(0.05, 1.0)
}

fn tube(out: &mut MeshBuilder, path: &[Vec3], radii: &[f32], sides: u32, color: [f32; 3]) {
    let colors: Vec<Vec4> = path.iter().map(|p| rgba(color, sway(p.y))).collect();
    out.tube(
        path,
        radii,
        sides,
        1.0,
        &|k, _| colors[k],
        None,
        Some(&|_| colors[colors.len() - 1]),
    );
}

fn sides_of(r0: f32, level: Level) -> u32 {
    match level {
        Level::Near if r0 > 0.05 => 8,
        Level::Near if r0 > 0.02 => 6,
        Level::Near => 4,
        Level::Middle if r0 > 0.03 => 4,
        _ => 3,
    }
}

/// One stilt root: out of the trunk at `from`, over to `reach` out along `radial`, and down
/// into the ground. It may send a further arch out on its way.
#[allow(clippy::too_many_arguments)]
fn arch(
    from: Vec3,
    radial: Vec3,
    reach: f32,
    r0: f32,
    bow: f32,
    forks: u32,
    g: &mut Rng,
    level: Level,
    color: [f32; 3],
    out: &mut MeshBuilder,
) {
    let foot = Vec3::new(from.x, -UNDER_M, from.z) + radial * reach;
    let chord = foot.distance(from).max(1e-3);
    let straight = (foot - from) / chord;
    let bow = bow.clamp(0.0, 1.0);
    // It leaves between straight at its foot (a prop) and level (an arch), and comes down
    // between along that line and plumb.
    let leave = straight
        .lerp((radial + UP * 0.15).normalize(), bow)
        .normalize_or(straight);
    let land = (-straight).lerp(UP, (bow * 1.2).min(1.0)).normalize_or(UP);
    let c1 = from + leave * (0.5 * chord);
    let c2 = foot + land * (0.42 * chord);
    let n = match level {
        Level::Near => 10,
        Level::Middle => 5,
        Level::Far => 3,
    };
    let side = radial.cross(UP).normalize_or(Vec3::X);
    let lean = g.range(-0.06, 0.06) * reach;
    let at = |t: f32| {
        let u = 1.0 - t;
        let p = from * (u * u * u)
            + c1 * (3.0 * u * u * t)
            + c2 * (3.0 * u * t * t)
            + foot * (t * t * t);
        // No two arches bend alike.
        p + side * (lean * (std::f32::consts::PI * t).sin())
    };
    let path: Vec<Vec3> = (0..=n).map(|k| at(k as f32 / n as f32)).collect();
    let radii: Vec<f32> = (0..=n)
        .map(|k| {
            let t = k as f32 / n as f32;
            // A collar where it leaves the trunk, then nearly even to the ground.
            r0 * (1.0 - 0.3 * t) * (1.0 + 0.3 * (1.0 - smoothstep(0.0, 0.12, t)))
        })
        .collect();
    tube(out, &path, &radii, sides_of(r0, level), color);
    // The further arch is drawn or not, and drawn from the same numbers either way.
    let (go, t, turn, share) = (
        g.f32() < 0.7,
        g.range(0.4, 0.7),
        g.range(0.4, 1.1) * if g.f32() < 0.5 { -1.0 } else { 1.0 },
        g.range(0.4, 0.65),
    );
    if forks > 0 && go && level > Level::Far && r0 > 0.01 {
        let p = at(t);
        let (s, c) = turn.sin_cos();
        let out_dir = Vec3::new(
            radial.x * c - radial.z * s,
            0.0,
            radial.x * s + radial.z * c,
        );
        arch(
            p,
            out_dir,
            reach * share + r0,
            r0 * (0.75 - 0.2 * t),
            bow * 0.9,
            forks - 1,
            g,
            level,
            color,
            out,
        );
    }
}

/// Curtains of root cords under the thick limbs, and the pillars some have become.
#[allow(clippy::too_many_arguments)]
fn hanging(
    r: &TreeRoots,
    limbs: &[Limb],
    trunk: f32,
    seed: u64,
    level: Level,
    color: [f32; 3],
    stems: &mut MeshBuilder,
    glow: &mut MeshBuilder,
) {
    let every = r.hanging_every_m.max(0.05);
    for (li, limb) in limbs.iter().enumerate() {
        if limb.trunk {
            continue;
        }
        let mut walk = Rng::new(seed ^ 0xa1 ^ (li as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93));
        let mut next = every * walk.range(0.2, 1.0);
        for k in 1..limb.points.len() {
            let wide = radius(limb, k);
            if wide < r.hanging_limb_m {
                // Limbs only thin outward.
                break;
            }
            let (a, b) = (limb.points[k - 1], limb.points[k]);
            next -= a.distance(b);
            while next <= 0.0 {
                next += every * walk.range(0.6, 1.4);
                let mut g = walk.fork(0x51);
                let under = a.lerp(b, g.f32()) - UP * (wide * 0.8);
                let pillar = g.f32() < r.pillars;
                if under.y < 1.2 {
                    continue;
                }
                let along = (b - a).normalize_or(Vec3::X);
                // A pillar holds up a limb worth holding, out from the trunk.
                if pillar && wide > 0.04 && under.x.hypot(under.z) > trunk + 0.8 {
                    // As thick as the limb needs, and no thinner than a young trunk.
                    let rp = ((wide * 1.6).max(trunk * 0.45) * r.pillar_radius * g.range(0.6, 1.3))
                        .clamp(0.04, 0.45);
                    pillar_root(under + UP * (wide * 0.8), rp, &mut g, level, color, stems);
                } else if level == Level::Near {
                    let out = if r.glow { &mut *glow } else { &mut *stems };
                    let c = if r.glow { r.color } else { color };
                    let drift = Vec3::new(g.range(-1.0, 1.0), 0.0, g.range(-1.0, 1.0));
                    for _ in 0..r.strands {
                        let from = under
                            + along * g.range(-0.25, 0.25)
                            + along.cross(UP).normalize_or(Vec3::Z) * (wide * g.range(-0.8, 0.8));
                        let share =
                            g.range(r.hanging_reach.0, r.hanging_reach.1.max(r.hanging_reach.0));
                        let len = (from.y * share).min(from.y + 0.1);
                        let rc = g.range(0.003, 0.008) * (1.0 + wide * 3.0);
                        cord(out, from, len, rc, drift, &mut g, c);
                    }
                }
            }
        }
    }
}

/// One root cord hanging `len` down from `from`. It moves with the limb it hangs from.
fn cord(
    out: &mut MeshBuilder,
    from: Vec3,
    len: f32,
    r0: f32,
    drift: Vec3,
    g: &mut Rng,
    color: [f32; 3],
) {
    let wobble = Vec3::new(g.range(-1.0, 1.0), 0.0, g.range(-1.0, 1.0)) * (0.012 * len);
    let path: Vec<Vec3> = (0..=4)
        .map(|k| {
            let t = k as f32 / 4.0;
            from - UP * (len * t)
                + drift * (0.02 * len * t * t)
                + wobble * (std::f32::consts::TAU * t).sin()
        })
        .collect();
    let radii = [r0, r0, r0 * 0.9, r0 * 0.7, r0 * 0.3];
    let c = rgba(color, sway(from.y));
    out.tube(&path, &radii, 3, 1.0, &|_, _| c, None, None);
}

/// A root that reached the ground and thickened into a trunk of its own, from `top` (in the
/// limb it holds up) down; near, a younger root or two winds down it.
fn pillar_root(
    top: Vec3,
    r0: f32,
    g: &mut Rng,
    level: Level,
    color: [f32; 3],
    out: &mut MeshBuilder,
) {
    // Pillars stand furthest from the trunk, where the ground has fallen or risen most.
    let foot = Vec3::new(
        top.x + g.range(-0.2, 0.2),
        -2.0 * UNDER_M,
        top.z + g.range(-0.2, 0.2),
    );
    let bend = Vec3::new(g.range(-1.0, 1.0), 0.0, g.range(-1.0, 1.0)) * (0.03 * (top.y + 1.0));
    let at = |t: f32| top.lerp(foot, t) + bend * (std::f32::consts::PI * t).sin();
    // Wider where it meets the limb, and flared where it enters the ground.
    let wide = |t: f32| {
        r0 * (1.0
            + 0.3 * (1.0 - smoothstep(0.0, 0.15, t))
            + 0.8 * smoothstep(0.8, 1.0, t) * smoothstep(0.8, 1.0, t))
    };
    let ts: &[f32] = match level {
        Level::Near => &[0.0, 0.08, 0.25, 0.5, 0.72, 0.86, 0.94, 1.0],
        Level::Middle => &[0.0, 0.5, 0.88, 1.0],
        Level::Far => &[0.0, 1.0],
    };
    // From far the thin ones are not seen.
    if level > Level::Far || r0 > 0.07 {
        let path: Vec<Vec3> = ts.iter().map(|&t| at(t)).collect();
        let radii: Vec<f32> = ts.iter().map(|&t| wide(t)).collect();
        tube(out, &path, &radii, sides_of(r0, level), color);
    }
    let more = g.range(0.0, 2.99) as u32;
    let (turn0, turns) = (g.range(0.0, std::f32::consts::TAU), g.range(0.3, 0.9));
    if level == Level::Near && r0 > 0.04 {
        for m in 0..more {
            let phase = turn0 + m as f32 * 2.4;
            let path: Vec<Vec3> = (0..=8)
                .map(|k| {
                    let t = k as f32 / 8.0;
                    let a = phase + turns * std::f32::consts::TAU * t;
                    at(t) + Vec3::new(a.cos(), 0.0, a.sin()) * (wide(t) * 0.95)
                })
                .collect();
            let rr = r0 * 0.3;
            tube(out, &path, &[rr; 9], 4, color);
        }
    }
}

/// Breathing roots or knees round the tree, standing along the roots that run out from it
/// under the mud.
fn pegs(
    r: &TreeRoots,
    trunk: f32,
    seed: u64,
    level: Level,
    color: [f32; 3],
    out: &mut MeshBuilder,
) {
    let knees = r.peg_radius_m > 0.03;
    let lines = (r.pegs / 14).max(5);
    let turn = Rng::new(seed ^ 0xbe6).range(0.0, std::f32::consts::TAU);
    // Pencil-thin pegs: a quarter of them from the middle distance, each wider; none from
    // far. Knees: all, then a third.
    let (keep, grow) = match (level, knees) {
        (Level::Near, _) | (Level::Middle, true) => (1.0, 1.0),
        (Level::Middle, false) => (0.25, 2.0),
        (Level::Far, true) => (0.35, 1.5),
        (Level::Far, false) => return,
    };
    let inner = trunk * 2.0 + 0.2;
    let reach = r.peg_reach_m.max(inner + 0.5);
    for i in 0..r.pegs {
        let mut g = Rng::new(seed ^ 0xbe65 ^ (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let line = i % lines;
        let line_turn = Rng::new(seed ^ 0x11e ^ line as u64).range(-0.25, 0.25);
        let az = turn + (line as f32 + line_turn) / lines as f32 * std::f32::consts::TAU;
        let d = inner + (reach - inner) * g.f32();
        let across = g.range(-0.3, 0.3) * (0.4 + d / reach);
        let (s, c) = az.sin_cos();
        let (x, z) = (c * d - s * across, s * d + c * across);
        let tall = g.range(r.peg_m.0, r.peg_m.1.max(r.peg_m.0)) * (1.0 - 0.45 * d / reach);
        let wide = r.peg_radius_m * g.range(0.7, 1.3) * grow;
        let lean = Vec3::new(g.range(-1.0, 1.0), 0.0, g.range(-1.0, 1.0)) * (0.12 * tall);
        if g.f32() >= keep {
            continue;
        }
        let base = Vec3::new(x, -0.3, z);
        let path = [
            base,
            Vec3::new(x, tall * 0.55, z) + lean * 0.5,
            Vec3::new(x, tall, z) + lean,
        ];
        let radii = if knees {
            [wide * 1.6, wide * 0.9, wide * 0.4]
        } else {
            [wide, wide * 0.9, wide * 0.45]
        };
        let sides = match (level, knees) {
            (Level::Near, true) => 6,
            (Level::Near, false) | (Level::Middle, true) => 4,
            _ => 3,
        };
        // Standing in the ground: still.
        let c = rgba(color, 0.05);
        out.tube(&path, &radii, sides, 1.0, &|_, _| c, None, Some(&|_| c));
    }
}

/// A root running out over the ground from `start` heading `az`, half sunk, `len` long before
/// it dives under; it forks once.
#[allow(clippy::too_many_arguments)]
fn run(
    start: Vec3,
    az: f32,
    len: f32,
    r0: f32,
    forks: u32,
    g: &mut Rng,
    level: Level,
    color: [f32; 3],
    out: &mut MeshBuilder,
) {
    let n = if level == Level::Near { 12 } else { 4 };
    let radial = Vec3::new(az.cos(), 0.0, az.sin());
    let side = Vec3::new(-az.sin(), 0.0, az.cos());
    let (waves, phase, swing) = (
        g.range(1.0, 2.5),
        g.range(0.0, std::f32::consts::TAU),
        g.range(0.04, 0.1) * len,
    );
    let wide = |t: f32| r0 * (1.0 - 0.8 * t).max(0.12);
    let at = |t: f32| {
        let snake = (std::f32::consts::PI * waves * t + phase).sin() - phase.sin();
        let flat = start + radial * (len * t) + side * (swing * snake * t.sqrt());
        // Down the trunk's flare to the ground, along it half sunk and sinking, then under.
        let lying = wide(t) * 0.3 - 0.05 * len * t;
        let y = start.y + (lying - start.y) * smoothstep(0.0, 0.22, t)
            - smoothstep(0.75, 1.0, t) * (wide(t) + 0.15);
        Vec3::new(flat.x, y, flat.z)
    };
    let path: Vec<Vec3> = (0..=n).map(|k| at(k as f32 / n as f32)).collect();
    let radii: Vec<f32> = (0..=n).map(|k| wide(k as f32 / n as f32)).collect();
    let c = |p: &Vec3| rgba(color, sway(p.y));
    let colors: Vec<Vec4> = path.iter().map(c).collect();
    out.tube(
        &path,
        &radii,
        sides_of(r0, level),
        1.0,
        &|k, _| colors[k],
        None,
        None,
    );
    let (t, turn) = (
        g.range(0.3, 0.5),
        g.range(0.45, 0.9) * if g.f32() < 0.5 { -1.0 } else { 1.0 },
    );
    if forks > 0 && level == Level::Near && r0 > 0.02 {
        run(
            at(t),
            az + turn,
            len * (1.0 - t) * 0.8,
            wide(t) * 0.7,
            forks - 1,
            g,
            level,
            color,
            out,
        );
    }
}
