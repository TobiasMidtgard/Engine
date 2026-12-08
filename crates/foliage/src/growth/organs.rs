//! More organs for [`super::shape`]: fern fronds unrolling from their croziers, solids of
//! revolution (mushroom caps with pleated gills, ribbed cacti, bulbs, pitchers, pods), flower
//! heads packed in Vogel's spiral, and axes that don't stand up on their own: climbers on a
//! support, hanging lianas and aerial roots, roots over the ground.
//!
//! Sources (engine-design/foliage-research.md, section 12): Prusinkiewicz and Lindenmayer,
//! "The Algorithmic Beauty of Plants" (phyllotaxis, inflorescences); Vogel 1979 (the
//! sunflower head: floret `n` at `n x 137.5` degrees, `r = c sqrt(n)`); Luft's ivy generator
//! and Hädrich et al. 2017 (climbers: grow, cling to the surface, fall away past it).

use engine_core::math::{Quat, Rng, Vec2, Vec3, Vec4, smoothstep};

use super::develop::Organ;
use super::graph::{Axis, AxisKind, BODY_LEVELS, Body, Frond, Head, Support};
use super::shape::{
    Grown, GrownMeshes, UP, facing, hermite, mix3, perpendicular, petal, rgba, rotate,
};
use crate::meshgen::MeshBuilder;

use std::f32::consts::{PI, TAU};

/// A point `s` (0..1) of the way along a path of evenly spaced points, and the direction there.
fn along(path: &[Vec3], s: f32) -> (Vec3, Vec3) {
    let n = path.len() - 1;
    let x = (s.clamp(0.0, 1.0) * n as f32).min(n as f32 - 1e-4);
    let i = x.floor() as usize;
    let t = x - i as f32;
    let d = (path[i + 1] - path[i]).normalize_or(UP);
    (path[i].lerp(path[i + 1], t), d)
}

/// A strip from `base` along `dir`, flat in the plane of `dir` and `across`, its half width
/// `half(s)` at `s` (0..1) along it, cut into `lobes` rounded lobes a side (0: plain edges)
/// as deep as `depth` of the half width. The lobes lean toward the tip, as pinnules do.
#[allow(clippy::too_many_arguments)]
fn lobed_strip(
    b: &mut MeshBuilder,
    base: Vec3,
    dir: Vec3,
    across: Vec3,
    normal: Vec3,
    length: f32,
    half: &dyn Fn(f32) -> f32,
    lobes: u32,
    depth: f32,
    droop: f32,
    color: [f32; 3],
    sway: (f32, f32),
    plain: bool,
    round: bool,
) {
    if length < 1e-4 {
        return;
    }
    // Rows: a valley and a peak for each lobe, or a few along a plain strip.
    let rows = if lobes > 0 { 2 * lobes } else { 3 };
    if plain {
        // From the middle distance: a kite of two triangles.
        let first = b.vertices.len() as u32;
        let w = half(0.3);
        let at = |s: f32, x: f32, b: &mut MeshBuilder| {
            let p =
                base + dir * (s * length) - normal * (droop * length * s * s) + across * (x * w);
            let a = sway.0 + (sway.1 - sway.0) * s;
            let shade = 0.8 + 0.25 * x.abs();
            b.vertex(
                p,
                (normal - across * (x * 0.3)).normalize_or(normal),
                Vec2::new(x * 0.5 + 0.5, 1.0 - s),
                Vec4::new(color[0] * shade, color[1] * shade, color[2] * shade, a),
            );
        };
        at(0.0, 0.0, b);
        at(0.3, -1.0, b);
        at(0.3, 1.0, b);
        at(1.0, 0.0, b);
        b.tri(first, first + 2, first + 1);
        b.tri(first + 1, first + 2, first + 3);
        return;
    }
    // Up close each lobe is rounded: out of the notch, along its side, and round its end
    // (four rows a lobe; from further off a notch and a point, two).
    const ROUND: [(f32, f32, f32); 4] = [
        (0.0, 0.0, 0.0),
        (0.2, 0.93, 0.1),
        (0.55, 1.0, 0.2),
        (0.88, 0.8, 0.15),
    ];
    let per = if lobes == 0 {
        1
    } else if round {
        4
    } else {
        2
    };
    let rows = if lobes > 0 { per * lobes } else { rows };
    let first = b.vertices.len() as u32;
    for i in 0..=rows {
        // Where along the strip, how wide (1: full, 0: in the notch), and how far the edge
        // leads the midrib, in lobe lengths.
        let (s, full, lead) = if lobes == 0 {
            (i as f32 / rows as f32, 1.0, 0.0)
        } else if round {
            let (u, full, lead) = ROUND[(i % 4) as usize];
            (((i / 4) as f32 + u) / lobes as f32, full, lead)
        } else if i % 2 == 1 {
            (i as f32 / rows as f32, 1.0, 0.175)
        } else {
            (i as f32 / rows as f32, 0.0, 0.0)
        };
        let s = s.min(1.0);
        let w = half(s) * (1.0 - depth * (1.0 - full));
        // The midrib droops toward its tip; a lobe's end sits a little ahead of its base.
        let mid = base + dir * (s * length) - normal * (droop * length * s * s);
        let lead = if lobes > 0 {
            lead * length / lobes as f32
        } else {
            0.0
        };
        let a = sway.0 + (sway.1 - sway.0) * s;
        for x in [-1.0f32, 0.0, 1.0] {
            let p = mid + across * (x * w) + dir * (lead * x.abs()) + normal * (0.1 * w * x * x);
            let shade = 0.8 + 0.25 * x.abs();
            let n = (normal - across * (x * 0.3)).normalize_or(normal);
            b.vertex(
                p,
                n,
                Vec2::new(x * 0.5 + 0.5, 1.0 - s),
                Vec4::new(color[0] * shade, color[1] * shade, color[2] * shade, a),
            );
        }
    }
    for i in 0..rows {
        for c in 0..2u32 {
            let a = first + i * 3 + c;
            b.tri(a, a + 1, a + 4);
            b.tri(a, a + 4, a + 3);
        }
    }
}

/// A fern's frond on day `age` of its life: the stalk, the rachis and the pinnae that have
/// unrolled so far, the rest still coiled in the crozier at its tip.
#[allow(clippy::too_many_arguments)]
pub(super) fn frond(
    f: &Frond,
    o: &Organ,
    age: f32,
    base: Vec3,
    dir: Vec3,
    side: Vec3,
    detail: f32,
    out: &mut GrownMeshes,
) {
    let u = age / f.grow_days.max(0.1);
    let g = hermite(u);
    if g < 0.01 {
        return;
    }
    let mut rng = Rng::new(o.seed);
    let full = rng.range(f.length_m.0, f.length_m.1.max(f.length_m.0)) * o.scale;
    let length = full * (0.2 + 0.8 * g);
    // It unrolls from the base: this share of its length is out of the coil.
    let unrolled = smoothstep(0.0, 0.9, u);
    let old = if f.senesce_days > 0.0 {
        smoothstep(f.senesce_days, f.senesce_days + f.fade_days.max(0.1), age)
    } else {
        0.0
    };
    let young = [0.24, 0.36, 0.08];
    let color = mix3(
        mix3(young, f.color, smoothstep(0.3, 1.0, u)),
        f.old_color,
        old,
    );
    let stipe_color = mix3(f.stipe_color, f.old_color, 0.6 * old);

    // The rachis: out of the crown along `dir`, arching over toward the level (and past it
    // when old); beyond the unrolled part it coils back on itself, upper side in.
    let flat = Vec3::new(dir.x, 0.0, dir.z).normalize_or(side);
    let lateral = UP.cross(flat).normalize_or(perpendicular(flat));
    // From far off (`DISTANT`) a frond is a short strip and nothing else.
    let distant = detail < super::shape::DISTANT;
    let segs = ((26.0 * detail).round() as usize).clamp(if distant { 4 } else { 6 }, 26);
    let arch = f.arch * (1.0 + 0.5 * old);
    let seg = length / segs as f32;
    let mut path = vec![base];
    let mut d = dir.normalize();
    // Where the coil starts (a point index), and how far each point is along the frond.
    let coil_at = (unrolled * segs as f32).floor() as usize;
    let mut step = seg;
    for k in 0..segs {
        let s = (k as f32 + 0.5) / segs as f32;
        if k < coil_at {
            // More of the arch toward the tip, as a frond's own weight bends it.
            d = rotate(d, lateral, arch / segs as f32 * (0.4 + 1.2 * s)).normalize();
        } else {
            // The crozier: a spiral, each turn tighter.
            d = rotate(d, lateral, -0.85).normalize();
            step *= 0.8;
            if step < seg * 0.12 {
                break;
            }
        }
        path.push(*path.last().unwrap() + d * step);
    }
    let points = path.len();
    let r0 = f.stipe_radius_m * o.scale * (0.5 + 0.5 * g);
    let radii: Vec<f32> = (0..points)
        .map(|k| {
            let s = k as f32 / segs as f32;
            // The coil is fat with what it holds.
            let coil = if k > coil_at { 1.6 } else { 1.0 };
            r0 * (1.0 - 0.75 * s) * coil
        })
        .collect();
    let stalk = if f.glow {
        &mut out.glow
    } else {
        &mut out.stems
    };
    let sides = if detail >= 0.75 { 5 } else { 3 };
    // The stalk under a far frond's blade is not seen (a tall bare one still is).
    if !distant || f.stipe > 0.3 && r0 > 0.004 {
        stalk.tube(
            &path,
            &radii,
            sides,
            1.0,
            &|k, _| {
                let s = k as f32 / segs as f32;
                // Green toward the tip, still at the base.
                rgba(mix3(stipe_color, color, smoothstep(0.1, 0.8, s)), s)
            },
            None,
            None,
        );
    }
    if coil_at < 1 {
        return;
    }
    // The open part of the frond, as its own evenly spaced path.
    let open: Vec<Vec3> = path[..=coil_at.min(points - 1)].to_vec();
    if open.len() < 2 {
        return;
    }
    let open_len = seg * (open.len() - 1) as f32;
    let stipe = f.stipe.clamp(0.0, 0.9) * full * (0.2 + 0.8 * g);
    if open_len <= stipe {
        return;
    }
    let blade_len = (length - stipe).max(1e-4);
    let leaves = if f.glow {
        &mut out.glow
    } else {
        &mut out.leaves
    };
    let widest = f.widest.clamp(0.08, 0.9);
    let power = 0.5f32.ln() / widest.ln();
    // The blade's half width at `t` (0..1) along it.
    // A divided frond's lowest pinnae are still half the longest: it does not start at nothing.
    let from = if f.division > 0 { 0.16 } else { 0.0 };
    let shape = |t: f32| {
        (PI * (from + (1.0 - from) * t.clamp(0.0, 1.0)).powf(power))
            .sin()
            .max(0.0)
    };
    let half_w = 0.5 * f.width * blade_len;
    // The frond's upper side.
    let face_of = |tangent: Vec3| lateral.cross(tangent).normalize_or(UP);

    // Far off, or a strap fern: the blade as one strip along the rachis.
    if f.division == 0 || detail < 0.22 {
        let rows = if distant {
            // A herb's small leaf: two rows; a fern's frond keeps its arch.
            if open_len < 0.3 {
                2
            } else {
                (open.len() - 1).max(2)
            }
        } else {
            ((open.len() - 1) * 2).max(4)
        };
        let first = leaves.vertices.len() as u32;
        let wavy = if f.division == 0 { 0.06 } else { 0.0 };
        for i in 0..=rows {
            let dist = stipe + (open_len - stipe) * i as f32 / rows as f32;
            let (p, tangent) = along(&open, dist / open_len);
            let t = (dist - stipe) / blade_len;
            // Pinnae drawn as teeth on the strip's edge.
            let tooth = if f.division > 0 && i % 2 == 1 && !distant {
                0.55
            } else {
                1.0
            };
            let w = half_w * shape(t) * tooth;
            let n = face_of(tangent);
            let wave = wavy * half_w * (t * 23.0).sin();
            // Far off: no midrib column, the strip is flat across.
            let across: &[f32] = if distant {
                &[-1.0, 1.0]
            } else {
                &[-1.0, 0.0, 1.0]
            };
            for &x in across {
                let shade = 0.82 + 0.2 * x.abs();
                leaves.vertex(
                    p + lateral * (x * w) + n * (wave * x.abs() + 0.12 * w * x * x),
                    (n - lateral * (x * 0.25)).normalize(),
                    Vec2::new(x * 0.5 + 0.5, 1.0 - t),
                    Vec4::new(
                        color[0] * shade,
                        color[1] * shade,
                        color[2] * shade,
                        0.3 + 0.7 * t,
                    ),
                );
            }
        }
        let per = if distant { 2u32 } else { 3 };
        for i in 0..rows as u32 {
            for c in 0..per - 1 {
                let a = first + i * per + c;
                leaves.tri(a, a + 1, a + per + 1);
                leaves.tri(a, a + per + 1, a + per);
            }
        }
        return;
    }

    // Fewer, wider pinnae from the middle distance.
    let thin = if detail >= 0.55 { 1.0 } else { 0.6 };
    let pairs = ((f.pinnae as f32 * thin).round() as u32).max(2);
    // Fewer pinnules on a pinna when seen from further off.
    let lobes_full = match f.division {
        1 => 0,
        2 => 8,
        _ => 10,
    };
    let lobes = if detail >= 0.9 {
        lobes_full
    } else if detail >= 0.75 {
        // Rounded, so fewer of them cost as much.
        lobes_full / 2
    } else if detail >= 0.55 {
        lobes_full * 2 / 3
    } else if detail >= 0.4 {
        lobes_full / 3
    } else {
        0
    };
    let depth = match f.division {
        0 | 1 => 0.0,
        2 => 0.62,
        _ => 0.8,
    };
    for i in 0..pairs {
        let t = (i as f32 + 0.5) / pairs as f32;
        let dist = stipe + t * blade_len;
        if dist >= open_len {
            break;
        }
        // Still crumpled as it leaves the coil.
        let emerge = smoothstep(0.0, 0.18 * length, open_len - dist);
        let (p, tangent) = along(&open, dist / open_len);
        let face = face_of(tangent);
        let pinna_len = half_w * shape(t) * emerge;
        if pinna_len < 0.004 * o.scale {
            continue;
        }
        // Swept more toward the tip the further along, and hanging a little.
        let angle = f.pinna_angle_deg.to_radians() * (1.0 - 0.4 * t * t) * (0.35 + 0.65 * emerge);
        let tint = rng.range(0.9, 1.1);
        let c = [color[0] * tint, color[1] * tint, color[2] * (2.0 - tint)];
        let pw = 0.5 * f.pinna_width * pinna_len / thin;
        for sign in [-1.0f32, 1.0] {
            let d = (tangent * angle.cos() + lateral * (sign * angle.sin())).normalize();
            let across = face.cross(d).normalize_or(tangent);
            let sway = (0.25 + 0.6 * t, 0.45 + 0.55 * t);
            lobed_strip(
                leaves,
                p,
                d,
                across,
                face,
                pinna_len,
                // A lance: widest near its base, running out to a point.
                &|s| pw * (1.0 - s).powf(0.55) * smoothstep(0.0, 0.08, s).max(0.35),
                lobes,
                depth,
                0.12,
                c,
                sway,
                detail < 0.55,
                detail >= 0.75,
            );
        }
    }
}

/// A point on a profile at `u` (0..1 of the way through its points), smoothed (Catmull-Rom).
fn profile_at(points: &[(f32, f32)], u: f32) -> (f32, f32) {
    let n = points.len();
    if n == 0 {
        return (0.0, 0.0);
    }
    if n == 1 {
        return points[0];
    }
    let x = u.clamp(0.0, 1.0) * (n - 1) as f32;
    let i = (x.floor() as usize).min(n - 2);
    let t = x - i as f32;
    let at = |k: isize| points[k.clamp(0, n as isize - 1) as usize];
    let (p0, p1, p2, p3) = (
        at(i as isize - 1),
        at(i as isize),
        at(i as isize + 1),
        at(i as isize + 2),
    );
    let cr = |a: f32, b: f32, c: f32, d: f32| {
        0.5 * ((2.0 * b)
            + (c - a) * t
            + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t
            + (3.0 * b - a - 3.0 * c + d) * t * t * t)
    };
    (
        cr(p0.0, p1.0, p2.0, p3.0),
        cr(p0.1, p1.1, p2.1, p3.1).max(0.0),
    )
}

fn color_at(colors: &[(f32, [f32; 3])], u: f32) -> [f32; 3] {
    let mut c = colors.first().map_or([0.5; 3], |c| c.1);
    for w in colors.windows(2) {
        if u >= w[0].0 {
            let k = ((u - w[0].0) / (w[1].0 - w[0].0).max(1e-4)).clamp(0.0, 1.0);
            c = mix3(w[0].1, w[1].1, smoothstep(0.0, 1.0, k));
        }
    }
    if let Some(last) = colors.last()
        && u >= last.0
    {
        c = last.1;
    }
    c
}

/// A body on day `age`: its skin (and inside, if open), gills, warts and spines, and the
/// levels children grow at.
#[allow(clippy::too_many_arguments)]
pub(super) fn body(
    b: &Body,
    o: &Organ,
    age: f32,
    base: Vec3,
    dir: Vec3,
    side: Vec3,
    detail: f32,
    out: &mut GrownMeshes,
) -> Grown {
    let g = hermite(age / b.grow_days.max(0.1));
    let mut rng = Rng::new(o.seed);
    let old = if b.senesce_days > 0.0 {
        smoothstep(b.senesce_days, b.senesce_days + b.fade_days.max(0.1), age)
    } else {
        0.0
    };
    let size = o.scale * (0.1 + 0.9 * g);
    // Old ones sink in on themselves.
    let height =
        rng.range(b.height_m.0, b.height_m.1.max(b.height_m.0)) * size * (1.0 - 0.35 * old);
    let radius = rng.range(b.radius_m.0, b.radius_m.1.max(b.radius_m.0)) * size;
    let axis = dir.normalize_or(UP);
    let side0 = (side - axis * side.dot(axis)).normalize_or(perpendicular(axis));
    let side1 = axis.cross(side0);
    // Opening out of its button shape.
    let open = smoothstep(0.35, 1.0, g);
    let outline = |u: f32| -> (f32, f32) {
        let (h, r) = profile_at(&b.profile, u);
        if b.young_profile.len() >= 2 && open < 1.0 {
            let (h0, r0) = profile_at(&b.young_profile, u);
            (h0 + (h - h0) * open, r0 + (r - r0) * open)
        } else {
            (h, r)
        }
    };
    // The outline's first point sits on the base.
    let h0 = outline(0.0).0;
    // The way it points at `h`: turning from its own axis toward straight up.
    let turn = b.upright.clamp(0.0, 1.0);
    let turned_by = (1.0 - 0.8 * b.elbow.clamp(0.0, 1.0)).max(0.05);
    let heading = |h: f32| {
        let k = turn * smoothstep(0.0, turned_by, (h - h0).clamp(0.0, 1.0));
        (axis * (1.0 - k) + UP * k).normalize_or(axis)
    };
    // The path of `heading`, summed from the base in steps.
    const STEPS: usize = 16;
    let mut path = [Vec3::ZERO; STEPS + 1];
    for i in 0..STEPS {
        path[i + 1] = path[i] + heading(h0 + (i as f32 + 0.5) / STEPS as f32) / STEPS as f32;
    }
    let center = |h: f32| {
        let f = h - h0;
        let along = if turn <= 0.0 || f <= 0.0 {
            axis * f
        } else {
            let x = f.min(1.0) * STEPS as f32;
            let i = (x.floor() as usize).min(STEPS - 1);
            path[i].lerp(path[i + 1], x - i as f32) + heading(h0 + 1.0) * (f - 1.0).max(0.0)
        };
        base + along * height + side0 * (b.lean * f * height * f.abs())
    };
    // The way out of the body at `h`, an angle `a` round it: its cross section turns with it.
    let radial_at = |h: f32, a: f32| {
        let flat = side0 * a.cos() + side1 * a.sin();
        if turn <= 0.0 {
            flat
        } else {
            Quat::from_rotation_arc(axis, heading(h)) * flat
        }
    };
    let phase = rng.range(0.0, TAU);
    // A bead of a body (a bulb on a stalk, a berry) needs few sides.
    let detail = detail * (radius.max(0.5 * height) / 0.03).clamp(0.4, 1.0);

    let gills = if detail >= 0.3 {
        let least = if detail >= 0.55 { 10 } else { 6 };
        ((b.gills as f32 * detail.min(1.0)).round() as u32).max(if b.gills > 0 { least } else { 0 })
    } else {
        0
    };
    let distant = detail < super::shape::DISTANT;
    let cols = if gills > 0 {
        2 * gills
    } else if distant {
        if b.ribs > 0 { b.ribs.clamp(5, 8) } else { 5 }
    } else if b.ribs > 0 {
        (b.ribs * if detail >= 0.6 { 4 } else { 2 }).max(6)
    } else {
        ((18.0 * detail).round() as u32).clamp(6, 24)
    };
    let rows = if distant {
        (b.profile.len() as u32).clamp(4, 8)
    } else {
        ((6.0 + 16.0 * detail).round() as u32)
            .clamp(6, 28)
            .max(if detail >= 0.55 { 2 } else { 1 } * b.profile.len() as u32)
    };
    let skin_color = |u: f32, around: f32, groove: f32| -> Vec4 {
        let c = color_at(&b.colors, u);
        let c = if u < b.gill_to && b.gills > 0 {
            b.gill_color
        } else {
            c
        };
        let c = mix3(c, [0.12, 0.09, 0.06], 0.75 * old);
        // Darker in the grooves between ribs and gills; a mottle so no two sides match.
        let mottle = 0.94 + 0.12 * ((around * 5.0 + phase).sin() * (u * 9.0 + phase).cos());
        let shade = (1.0 - 0.45 * groove) * mottle;
        Vec4::new(c[0] * shade, c[1] * shade, c[2] * shade, 0.25 + 0.5 * u)
    };
    // Where the skin is at (u, column): position, and how deep in a groove.
    let skin = |u: f32, k: u32, inset: f32| -> (Vec3, f32) {
        let (h, r) = outline(u);
        let a = k as f32 / cols as f32 * TAU;
        let mut rr = r * radius * (1.0 - inset);
        let mut groove = 0.0;
        if b.ribs > 0 {
            let x = 0.5 - 0.5 * (b.ribs as f32 * (a + b.twist * TAU * u)).cos();
            groove = 1.0 - x;
            rr *= 1.0 - b.rib_depth * groove;
        }
        let radial = radial_at(h, a);
        let mut p = center(h) + radial * rr;
        if gills > 0 && u < b.gill_to {
            // Gills: every other column hangs down, deepest midway from stalk to rim.
            let fold = (PI * (u / b.gill_to.max(1e-3))).sin().max(0.0);
            if k % 2 == 1 {
                p -= axis * (0.1 * radius * fold);
                groove = 0.0;
            } else {
                groove = 0.8 * fold;
            }
        }
        (p, groove)
    };
    let surface = if b.glow {
        &mut out.glow
    } else if b.gloss > 0.5 {
        &mut out.fruit
    } else {
        &mut out.stems
    };
    let walls: &[(f32, bool)] = if b.open {
        &[(0.0, false), (0.1, true)]
    } else {
        &[(0.0, false)]
    };
    for &(inset, inside) in walls {
        let first = surface.vertices.len() as u32;
        let mut grid = Vec::with_capacity(((rows + 1) * (cols + 1)) as usize);
        for i in 0..=rows {
            let u = i as f32 / rows as f32;
            for k in 0..=cols {
                grid.push(skin(u, k % cols, inset));
            }
        }
        let at = |i: i32, k: i32| {
            let i = i.clamp(0, rows as i32) as u32;
            let k = k.rem_euclid(cols as i32) as u32;
            grid[(i * (cols + 1) + k) as usize].0
        };
        for i in 0..=rows {
            let u = i as f32 / rows as f32;
            for k in 0..=cols {
                let (p, groove) = grid[(i * (cols + 1) + k) as usize];
                let (ii, kk) = (i as i32, k as i32);
                let du = at(ii + 1, kk) - at(ii - 1, kk);
                let dk = at(ii, kk + 1) - at(ii, kk - 1);
                let a = k as f32 / cols as f32 * TAU;
                let radial = radial_at(outline(u).0, a);
                let mut n = dk.cross(du).normalize_or(radial);
                // Out of the solid (or into the hollow).
                let out_of = p - center(outline(u).0);
                let facing_out = n.dot(out_of) >= 0.0 || out_of.length_squared() < 1e-10;
                if facing_out == inside {
                    n = -n;
                }
                let mut c = skin_color(u, a, groove);
                if inside {
                    c = Vec4::new(c.x * 0.45, c.y * 0.45, c.z * 0.45, c.w);
                }
                surface.vertex(p, n, Vec2::new(k as f32 / cols as f32, u), c);
            }
        }
        for i in 0..rows {
            for k in 0..cols {
                let a = first + i * (cols + 1) + k;
                let c = a + cols + 1;
                if inside {
                    surface.tri(a, a + 1, c);
                    surface.tri(a + 1, c + 1, c);
                } else {
                    surface.tri(a, c, a + 1);
                    surface.tri(a + 1, c, c + 1);
                }
            }
        }
    }

    // Warts: flattened flecks left by the veil, more of them toward the top.
    if b.warts > 0 && detail >= 0.35 && g > 0.2 {
        let warts = if b.wart_glow {
            &mut out.glow
        } else {
            &mut out.stems
        };
        let count = (b.warts as f32 * detail.min(1.0)).round() as u32;
        // Where the body's middle is, to tell a wart's outer side.
        let middle = center(outline(0.5).0);
        for _ in 0..count {
            // Spread evenly over the skin: fewer where the outline draws in to a point.
            let mut u = b.wart_from;
            for _ in 0..8 {
                u = b.wart_from + (1.0 - b.wart_from) * rng.f32() * 0.98;
                if rng.f32() < outline(u).1 {
                    break;
                }
            }
            let a = rng.range(0.0, TAU);
            let at = |u: f32, a: f32| {
                let (h, r) = outline(u);
                center(h) + radial_at(h, a) * (r * radius)
            };
            let p = at(u, a);
            let along =
                (at((u + 0.02).min(1.0), a) - at((u - 0.02).max(0.0), a)).normalize_or(axis);
            let around = (at(u, a + 0.05) - at(u, a - 0.05)).normalize_or(side0);
            let mut n = around.cross(along).normalize_or(axis);
            if n.dot(p - middle) < 0.0 {
                n = -n;
            }
            let r = b.wart_m * o.scale * rng.range(0.5, 1.3) * (0.4 + 0.6 * g);
            let c = mix3(b.wart_color, [0.15, 0.1, 0.07], 0.6 * old);
            // A scrap of the veil: a low, ragged flake lying on the skin.
            let top = warts.vertex(
                p + n * (0.38 * r),
                n,
                Vec2::splat(0.5),
                rgba(c, 0.25 + 0.5 * u),
            );
            let corners = 6u32;
            let turn = rng.range(0.0, TAU);
            let rim: Vec<u32> = (0..corners)
                .map(|k| {
                    let t = turn + k as f32 / corners as f32 * TAU;
                    let d = around * t.cos() + along * t.sin();
                    let q = p + d * (r * rng.range(0.65, 1.2)) + n * (0.04 * r);
                    warts.vertex(
                        q,
                        (n + d * 0.9).normalize(),
                        Vec2::ZERO,
                        rgba(scale3(c, 0.82), 0.25 + 0.5 * u),
                    )
                })
                .collect();
            for k in 0..corners as usize {
                let (i, j) = (rim[k], rim[(k + 1) % corners as usize]);
                warts.tri(top, i, j);
                warts.tri(top, j, i);
            }
        }
    }
    // Spines: tufts along each rib's crest.
    if b.spines > 0 && b.ribs > 0 && detail >= 0.45 && g > 0.3 {
        let c = rgba(b.spine_color, 0.5);
        for rib in 0..b.ribs {
            for j in 0..b.spines {
                let u = 0.12 + 0.8 * (j as f32 + 0.5) / b.spines as f32;
                let a = (rib as f32 + 0.5) / b.ribs as f32 * TAU - b.twist * TAU * u;
                let (h, r) = outline(u);
                let radial = radial_at(h, a);
                let axis = heading(h);
                let tangent = axis.cross(radial);
                let p = center(h) + radial * (r * radius);
                let len = b.spine_m * o.scale * (0.5 + 0.5 * g);
                for (lean_t, lean_a) in [(0.0f32, 0.0f32), (0.7, 0.2), (-0.7, 0.2), (0.0, -0.6)] {
                    let d = (radial + tangent * lean_t + axis * lean_a).normalize();
                    let w = d.cross(axis).normalize_or(tangent) * (len * 0.035);
                    let i0 = out.stems.vertex(p - w, radial, Vec2::ZERO, c);
                    let i1 = out.stems.vertex(p + w, radial, Vec2::ZERO, c);
                    let i2 = out.stems.vertex(p + d * len, radial, Vec2::ZERO, c);
                    out.stems.tri(i0, i1, i2);
                    out.stems.tri(i0, i2, i1);
                }
            }
        }
    }

    // The levels children grow at: up the outline, each with the skin's radius there.
    let mut grown = Grown::default();
    for k in 0..=BODY_LEVELS {
        let u = k as f32 / BODY_LEVELS as f32;
        let (h, r) = outline(u);
        grown.points.push(center(h));
        grown.tangents.push(heading(h));
        grown.normals.push(side0);
        grown.radii.push(r * radius);
    }
    grown
}

/// A flower head on day `age`: bracts, the disk of florets opening from the rim inward, and
/// the rays round it.
#[allow(clippy::too_many_arguments)]
pub(super) fn head(
    h: &Head,
    o: &Organ,
    age: f32,
    base: Vec3,
    dir: Vec3,
    detail: f32,
    out: &mut GrownMeshes,
) {
    let bud = hermite(age / h.bud_days.max(0.1));
    if bud < 0.01 {
        return;
    }
    let open = hermite((age - h.bud_days) / h.open_days.max(0.1));
    let since_open = age - h.bud_days - h.open_days;
    let wilt = smoothstep(h.bloom_days * 0.7, h.bloom_days, since_open);
    // Florets open ring by ring from the rim to the center over the bloom.
    let frontier = 1.0 - smoothstep(0.0, h.bloom_days * 0.6, since_open + 0.3 * h.open_days);
    let mut rng = Rng::new(o.seed);
    let s = o.scale * (0.4 + 0.6 * bud);
    let radius = rng.range(h.radius_m.0, h.radius_m.1.max(h.radius_m.0)) * s;
    let face = facing(dir, 0.1 * (1.0 - open));
    // A heavy head turns east as it opens.
    let east = Vec3::new(0.8, 0.12, 0.58).normalize();
    let face = face
        .lerp(east, h.tilt.clamp(0.0, 1.0) * open)
        .normalize_or(face);
    let side0 = perpendicular(face);
    let side1 = face.cross(side0);
    // From far off a head is its disk and a few broad rays.
    let light = detail < 0.3;
    let distant = detail < super::shape::DISTANT;
    if !distant {
        super::shape::sepals_of(
            &mut out.leaves,
            base,
            face,
            if light {
                3
            } else if detail < 0.55 {
                h.bracts.clamp(3, 8)
            } else {
                h.bracts.max(3)
            },
            radius * 1.5,
            0.35 + 0.95 * open,
            h.bract_color,
            o.seed,
            if detail < 0.55 { 2 } else { 5 },
        );
    }
    // The disk's surface: flat, a dome, or (dome above 1) a cone.
    let lift = |q: f32| {
        let round = (1.0 - q * q).max(0.0).sqrt();
        let cone = 1.0 - q;
        let d = h.dome.max(0.0);
        radius
            * if d <= 1.0 {
                d * round
            } else {
                round + (d - 1.0) * cone
            }
    };
    let disk = if h.glow {
        &mut out.glow
    } else {
        &mut out.petals
    };
    let top = base + face * (0.15 * radius);
    let (rings, sides) = if distant {
        (1u32, 5u32)
    } else if light {
        (2, 6)
    } else {
        (5, ((14.0 * detail).round() as u32).clamp(6, 16))
    };
    let first = disk.vertices.len() as u32;
    for i in 0..=rings {
        let q = i as f32 / rings as f32;
        let c = if q > frontier {
            h.disk_color
        } else {
            h.bud_color
        };
        let c = mix3(c, [0.2, 0.14, 0.08], 0.7 * wilt);
        for k in 0..=sides {
            let a = k as f32 / sides as f32 * TAU;
            let radial = side0 * a.cos() + side1 * a.sin();
            let p = top + radial * (q * radius) + face * lift(q);
            let n = (face + radial * (q * h.dome.min(1.5))).normalize();
            disk.vertex(p, n, Vec2::new(q, a / TAU), rgba(scale3(c, 0.7), 0.6));
        }
    }
    for i in 0..rings {
        for k in 0..sides {
            let a = first + i * (sides + 1) + k;
            let c = a + sides + 1;
            disk.tri(a, a + 1, c);
            disk.tri(a + 1, c + 1, c);
        }
    }
    // Florets in Vogel's spiral: each a little four-sided spike standing on the disk.
    if detail >= 0.5 && h.florets > 0 {
        let count = (h.florets as f32 * ((detail - 0.3) / 0.7).clamp(0.3, 1.0)).round() as u32;
        let golden = PI * (3.0 - 5f32.sqrt());
        let pitch = radius * 1.9 / (count as f32).sqrt();
        for n in 0..count {
            let q = ((n as f32 + 0.5) / count as f32).sqrt();
            let a = n as f32 * golden;
            let radial = side0 * a.cos() + side1 * a.sin();
            let tangent = face.cross(radial);
            let opened = q > frontier;
            let c = if opened { h.disk_color } else { h.bud_color };
            let c = mix3(c, [0.2, 0.14, 0.08], 0.7 * wilt);
            let p = top + radial * (q * radius) + face * lift(q);
            // Standing out of the dome's surface, taller once open.
            let n_out = (face + radial * (q * h.dome.min(1.5))).normalize();
            let len = h.floret_length * radius * if opened { 1.0 } else { 0.45 };
            let w = 0.5 * pitch;
            let tip = p + n_out * (len + 0.2 * pitch);
            let corners = [
                p + radial * w,
                p + tangent * w,
                p - radial * w,
                p - tangent * w,
            ];
            let lit = rgba(scale3(c, 1.15), 0.6);
            let dark = rgba(scale3(c, 0.6), 0.6);
            let t = disk.vertex(tip, n_out, Vec2::ZERO, lit);
            let ids: Vec<u32> = corners
                .iter()
                .map(|&q| disk.vertex(q, (q - p + n_out * w).normalize_or(n_out), Vec2::ZERO, dark))
                .collect();
            for k in 0..4 {
                disk.tri(t, ids[(k + 1) % 4], ids[k]);
            }
        }
    }
    // Rays: upright and short in bud, then spread flat (or swept back).
    if h.rays > 0 {
        let rays = if h.glow {
            &mut out.glow
        } else {
            &mut out.petals
        };
        let spread = 0.12 + (1.4 + 0.75 * h.ray_droop) * open + 0.5 * wilt;
        let color = mix3([0.5, 0.58, 0.35], h.ray_color, smoothstep(0.4, 1.0, bud));
        let color = mix3(color, [0.4, 0.3, 0.2], 0.7 * wilt);
        let (len, wid) = (
            h.ray_m.0 * s * (0.3 + 0.7 * open) * (1.0 - 0.4 * wilt),
            h.ray_m.1 * s,
        );
        // Far off: fewer rays, each as wide as those it stands for, in two triangles.
        let count = if distant {
            h.rays.min(6)
        } else if light {
            h.rays.min(10)
        } else {
            h.rays
        };
        let wid = wid * (h.rays as f32 / count as f32).min(3.0);
        for k in 0..count {
            let roll = (k as f32 + rng.range(-0.2, 0.2)) / count as f32 * TAU;
            let outward = rotate(side0, face, roll);
            let d = (face * spread.cos() + outward * spread.sin()).normalize();
            let at = top + outward * (radius * 0.9);
            let len = len * rng.range(0.9, 1.08);
            let root = mix3(color, h.disk_color, 0.2);
            if light {
                super::shape::petal_light(
                    rays,
                    at,
                    d,
                    face,
                    len,
                    wid,
                    0.12,
                    true,
                    root,
                    color,
                    if distant { 1 } else { 2 },
                );
            } else {
                petal(rays, at, d, face, len, wid, 0.12, true, root, color);
            }
        }
    }
}

fn scale3(c: [f32; 3], k: f32) -> [f32; 3] {
    [c[0] * k, c[1] * k, c[2] * k]
}

/// An axis that doesn't hold itself up, on day `age`: a climber on the graph's support (or
/// creeping over the ground without one), a hanging liana or aerial root, a root running out
/// over the ground.
#[allow(clippy::too_many_arguments)]
pub(super) fn grow_trailing(
    a: &Axis,
    o: &Organ,
    age: f32,
    base: Vec3,
    dir: Vec3,
    side: Vec3,
    support: Option<Support>,
    detail: f32,
    stems: &mut MeshBuilder,
) -> Grown {
    let total = o.internodes.len() as u32;
    let laid = ((age / a.plastochron_days.max(1e-3)).floor() as u32 + 1).min(total);
    let mut rng = Rng::new(o.seed ^ 0x71e);
    let mut g = Grown::default();
    let tip_r = a.tip_radius_m * o.scale;
    // A climber's place on its support: angle round it, and its heading on the bark (0: up).
    let support = support.filter(|_| a.kind == AxisKind::Vine);
    let mut p = base;
    let mut d = dir.normalize_or(UP);
    let mut on_support = false;
    let (mut theta, mut heading) = (0.0f32, 0.0f32);
    if let Some(s) = support {
        let from_axis = Vec2::new(p.x, p.z).length();
        if o.parent.is_none() || from_axis < 0.05 {
            // From the seed, or out of the plant's foot: at the support's foot.
            theta = rng.range(0.0, TAU);
            p = Vec3::new(theta.cos(), 0.0, theta.sin()) * (s.radius_m + tip_r);
            on_support = true;
        } else if (from_axis - s.radius_m).abs() < 0.06 + 3.0 * tip_r && p.y < s.height_m {
            theta = p.z.atan2(p.x);
            let tangent = Vec3::new(-theta.sin(), 0.0, theta.cos());
            heading = d.dot(tangent).atan2(d.dot(UP));
            on_support = true;
        }
    }
    let outward_at = |theta: f32| Vec3::new(theta.cos(), 0.0, theta.sin());
    let mut normal = (side - d * side.dot(d)).normalize_or(perpendicular(d));
    let mut ages = Vec::with_capacity(laid as usize + 1);
    let push = |g: &mut Grown, p: Vec3, d: Vec3, normal: Vec3, outward: Option<Vec3>| {
        g.points.push(p);
        g.tangents.push(d);
        g.normals.push(normal);
        if let Some(out) = outward {
            g.outward.push(out);
        }
    };
    let ground = a.kind == AxisKind::Vine && support.is_none();
    let lying = ground || a.kind == AxisKind::Root;
    let start_out = if on_support {
        Some(outward_at(theta))
    } else if lying {
        Some(UP)
    } else {
        None
    };
    push(&mut g, p, d, normal, start_out);
    ages.push(age);
    let full: f32 = o.internodes.iter().sum::<f32>().max(1e-3);
    let mut run = 0.0;
    for k in 0..laid {
        let node_age = age - k as f32 * a.plastochron_days;
        let full_len = o.internodes[k as usize];
        let len = full_len * hermite(node_age / a.internode_days.max(1e-3));
        let (b0, b1) = o.bends[k as usize];
        run += full_len;
        let mut outward = None;
        if on_support {
            let s = support.expect("on a support");
            // Wanders over the bark, and is pulled to its winding (or straight up).
            heading += b0;
            let target = a.twine.clamp(-1.5, 1.5) * 0.25 * PI;
            heading += (target - heading) * (0.25 + a.gravitropism * full_len * 4.0).min(1.0);
            heading = heading.clamp(-1.9, 1.9);
            let r = s.radius_m + tip_r * 1.2;
            theta += len * heading.sin() / r.max(0.02);
            let y = (p.y + len * heading.cos()).max(0.01);
            let out = outward_at(theta);
            let tangent = Vec3::new(-theta.sin(), 0.0, theta.cos());
            p = out * r + UP * y;
            d = (UP * heading.cos() + tangent * heading.sin()).normalize();
            normal = out.cross(d).normalize_or(tangent);
            outward = Some(out);
            if y >= s.height_m {
                // Off the top: it reaches out, then trails.
                on_support = false;
                d = (d + out * 0.6).normalize();
            }
        } else {
            let binormal = d.cross(normal);
            d = rotate(rotate(d, normal, b0), binormal, b1);
            match a.kind {
                AxisKind::Hanging => {
                    // Straight down under its own weight, swinging a little.
                    d = (d - UP * (2.5 * full_len.max(0.02) / 0.1)).normalize_or(-UP);
                }
                AxisKind::Root => {
                    // Along the ground, then down into it over its last third.
                    let dive = smoothstep(0.65, 1.0, run / full);
                    let flat = Vec3::new(d.x, 0.0, d.z).normalize_or(side);
                    d = (flat - UP * (1.2 * dive)).normalize();
                }
                _ if ground => {
                    let flat = Vec3::new(d.x, 0.0, d.z).normalize_or(side);
                    d = (d + (flat - d) * 0.7).normalize_or(flat);
                }
                _ => {
                    // A climber with nothing left to climb: arches over and trails.
                    d = (d - UP * (0.9 * full_len.max(0.02) / 0.1 * 0.35)).normalize_or(-UP);
                }
            }
            normal = (normal - d * normal.dot(d)).normalize_or(perpendicular(d));
            p += d * len;
            match a.kind {
                AxisKind::Root => {
                    // Half sunk, rising and dipping as it goes.
                    let r = tip_r + a.thickening_m * o.scale * (laid - k) as f32;
                    let dive = smoothstep(0.65, 1.0, run / full);
                    let ripple = 0.35 * r * ((k as f32 * 1.7 + (o.seed % 97) as f32).sin());
                    p.y = (0.2 * r + ripple) * (1.0 - dive) - 2.5 * r * dive;
                    outward = Some(UP);
                }
                AxisKind::Hanging => p.y = p.y.max(0.01),
                _ if ground => {
                    p.y = 0.004 + tip_r;
                    outward = Some(UP);
                }
                _ => p.y = p.y.max(0.004 + tip_r),
            }
        }
        let out = outward.or(g.outward.last().copied());
        push(&mut g, p, d, normal, out);
        ages.push(node_age);
    }
    // Keep the per-point lists the same length, or what grows here loses its way out.
    if g.outward.len() != g.points.len() {
        g.outward.clear();
    }
    let grown_nodes = laid as f32;
    let young = hermite(age / a.internode_days.max(1e-3));
    for k in 0..g.points.len() {
        let above = (grown_nodes - k as f32).max(0.0);
        g.radii.push(
            (a.tip_radius_m + a.thickening_m * above.powf(0.7)) * o.scale * (0.3 + 0.7 * young),
        );
    }
    if g.points.len() >= 2 && !super::shape::too_thin(g.radii[0], detail) {
        let r0 = g.radii[0];
        let sides = if r0 > 0.03 {
            9
        } else if r0 > 0.006 {
            6
        } else {
            4
        };
        let sides = ((sides as f32 * detail).round() as u32).max(3);
        let colors: Vec<Vec4> = ages
            .iter()
            .enumerate()
            .map(|(k, &na)| {
                let woody = if a.lignify_days > 0.0 {
                    smoothstep(0.0, a.lignify_days, na)
                } else {
                    0.0
                };
                // Held still by what it lies on; a hanging one swings more toward its end.
                let sway = match a.kind {
                    AxisKind::Hanging => (k as f32 / laid.max(1) as f32).min(1.0),
                    AxisKind::Root => 0.0,
                    _ if k < g.outward.len() => 0.1,
                    _ => 0.6,
                };
                rgba(mix3(a.color, a.wood_color, woody), sway)
            })
            .collect();
        let keep = super::shape::kept_points(g.points.len(), detail, true);
        let points: Vec<Vec3> = keep.iter().map(|&k| g.points[k]).collect();
        let radii: Vec<f32> = keep.iter().map(|&k| g.radii[k]).collect();
        let colors: Vec<Vec4> = keep.iter().map(|&k| colors[k]).collect();
        stems.tube(
            &points,
            &radii,
            sides,
            1.0,
            &|k, _| colors[k],
            None,
            Some(&|_| colors[colors.len() - 1]),
        );
    }
    g
}
