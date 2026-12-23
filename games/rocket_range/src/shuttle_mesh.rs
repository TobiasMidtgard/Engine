//! Space Shuttle Discovery's looks ([`rocket_range::shuttle`]).
//!
//! The orbiter: the fuselage lofted from its stations (the round RCC nose cap, the forward
//! fuselage rising to the flight deck with its six windscreen, two overhead and two side
//! windows, the payload bay's square-bottomed barrel under its doors, the aft fuselage and
//! the base heat shield), the double-delta wing (the 79° glove and the 45° wing with its
//! dihedral), the vertical tail with its split rudder that opens as the speed brake, the OMS
//! pods, the body flap; black tiles under, white blankets over and grey carbon on the nose
//! and the wings' leading edges, drawn as tiles 15 cm across. The three main engines' bells,
//! canted 13°, and the OMS engines' on their own parts. The landing gear and their doors,
//! which come down for the landing, the speed brake, and the drag chute behind the tail.
//! The external tank in its orange foam (the oxygen tank's ogive, the ribbed intertank, the
//! hydrogen tank, the oxygen feedline, cable trays, the bipod and the aft attach struts),
//! and the solid rocket boosters (the nose cone and frustum, four segments with their field
//! joints, the aft skirt and the nozzle, the separation motors and attach struts).
//!
//! The runway's markings at the Kennedy Space Center: threshold bars, designations, the
//! centre line, touchdown zone and aiming point markings, edge lights, distance boards, the
//! PAPIs for the outer glide slope, and the apron with the mate-demate device.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine::prelude::*;
use engine::render::{Image, MaterialRef, MeshRef};
use engine_space::SpaceFrame;
use engine_vehicles::craft::mesh::materials::{self, Mat};
use engine_vehicles::craft::mesh::shapes::{
    airfoil, loft, orient, placed, quad, rbox, rbox_rot, revolve, rod,
};
use engine_vehicles::models::aircraft::toolkit::{
    self, fan, grid, image_fn, merged, naca_at, normal_image, transformed,
};
use engine_vehicles::rocket::{Rocket, RocketPart};
use rocket_range::cape;
use rocket_range::shuttle::{sts, sts133};

/// A part already given its pieces.
#[derive(Component)]
pub struct ShuttleDressed;

/// The runway's pieces (spawned while the world turns with the Earth round the Cape).
#[derive(Component)]
pub struct RunwayPiece;

/// A piece that moves with the orbiter's controls, in its parent part's frame.
#[derive(Component, Clone, Copy, Debug)]
pub enum Moving {
    /// A gear leg hinged at `pivot`, folding forward into its well.
    Gear { pivot: Vec3 },
    /// A gear door hinged along `axis` at `pivot`, opening by `open` radians.
    Door { pivot: Vec3, axis: Vec3, open: f32 },
    /// One half of the split rudder, hinged along `axis` at `pivot`, opening to `side`.
    Speedbrake { pivot: Vec3, axis: Vec3, side: f32 },
    /// The drag chute, from its compartment at `pivot`.
    Chute { pivot: Vec3 },
}

/// What a piece is drawn with: the orbiter's tiles (coloured by its vertices) or a craft
/// surface.
#[derive(Clone, Copy)]
enum Skin {
    Tiles,
    M(Mat),
}

type Pieces = Vec<(Skin, Mesh, Option<Moving>)>;

/// Half the orbiter's length: the nose is at y = +HALF in its part's frame.
const HALF: f32 = 0.5 * sts::ORBITER_LENGTH_M;

/// The orbiter's y at `s` metres back from the nose.
fn y_at(s: f32) -> f32 {
    HALF - s
}

// ---------------------------------------------------------------- tile colours

const WHITE: Vec3 = Vec3::new(0.80, 0.79, 0.76);
const BLACK: Vec3 = Vec3::new(0.028, 0.028, 0.03);
const RCC: Vec3 = Vec3::new(0.16, 0.165, 0.17);
const BASE: Vec3 = Vec3::new(0.06, 0.058, 0.055);

/// A tile's own shade: tiles were made and replaced one by one, so neighbours differ.
fn mottle(p: Vec3, amount: f32) -> f32 {
    let c = (p / 0.6).floor();
    let r = toolkit::rand(c.x as i32, c.y as i32, c.z as i32, 133);
    1.0 + amount * (r - 0.5)
}

fn colour(c: Vec3, p: Vec3) -> Vec4 {
    let k = if c.x < 0.1 {
        mottle(p, 0.5)
    } else {
        mottle(p, 0.08)
    };
    (c * k).extend(1.0)
}

/// The tiles' textures: a 1.2 m square of 8 × 8 tiles with their gaps, each tile a touch
/// lighter or darker and rougher or smoother than the next.
fn tile_material(world: &mut World) -> String {
    let key = "sts/mat/tiles".to_string();
    if world
        .get_resource::<Assets<StandardMaterial>>()
        .is_none_or(|m| m.by_key(&key).is_some())
    {
        return key;
    }
    const N: usize = 512;
    const TILES: f32 = 8.0;
    let cell = |u: f32, v: f32| {
        let (x, y) = (u * TILES, v * TILES);
        let (i, j) = (x.floor() as i32, y.floor() as i32);
        let (fx, fy) = (x - x.floor(), y - y.floor());
        let edge = fx.min(1.0 - fx).min(fy).min(1.0 - fy);
        (i.rem_euclid(TILES as i32), j.rem_euclid(TILES as i32), edge)
    };
    let height = move |u: f32, v: f32| {
        let (_, _, e) = cell(u, v);
        // A 5 mm gap 3 mm deep, the tile's edge rounded into it.
        -0.003 * (1.0 - toolkit::smoothstep(0.012, 0.035, e))
    };
    let mut images = world.resource_mut::<Assets<Image>>();
    let color = images.get_or_insert_keyed("sts/tex/tiles_c", || {
        image_fn(N, N, true, move |u, v| {
            let (i, j, e) = cell(u, v);
            let r = toolkit::rand(i, j, 0, 71);
            let gap = toolkit::smoothstep(0.01, 0.03, e);
            let b = (0.86 + 0.22 * r) * (0.55 + 0.45 * gap);
            let s = toolkit::srgb(Vec3::splat(b.min(1.0)));
            [s[0], s[1], s[2], 255]
        })
    });
    let normal =
        images.get_or_insert_keyed("sts/tex/tiles_n", || normal_image(N, N, 1.2, 1.2, height));
    let orm = images.get_or_insert_keyed("sts/tex/tiles_orm", || {
        image_fn(N, N, false, move |u, v| {
            let (i, j, e) = cell(u, v);
            let r = toolkit::rand(i, j, 0, 72);
            let ao = 0.6 + 0.4 * toolkit::smoothstep(0.0, 0.04, e);
            let b = |x: f32| (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            [b(ao), b(0.72 + 0.2 * r), 0, 255]
        })
    });
    let m = StandardMaterial {
        base_color: [1.0; 4],
        base_color_texture: Some(color),
        normal_texture: Some(normal),
        metallic_roughness_texture: Some(orm),
        occlusion_texture: Some(orm),
        texture_scale: 1.2,
        normal_scale: 1.0,
        perceptual_roughness: 1.0,
        metallic: 0.0,
        reflectance: 0.35,
        ..Default::default()
    };
    world
        .resource_mut::<Assets<StandardMaterial>>()
        .get_or_insert_keyed(&key, || m);
    key
}

// ---------------------------------------------------------------- the fuselage

/// A smooth curve through `(xs, ys)` that never overshoots (monotone cubic).
fn curve(xs: &[f32], ys: &[f32], x: f32) -> f32 {
    let n = xs.len();
    if x <= xs[0] {
        return ys[0];
    }
    if x >= xs[n - 1] {
        return ys[n - 1];
    }
    let i = (0..n - 1).find(|&i| x < xs[i + 1]).unwrap_or(n - 2);
    let secant = |k: usize| (ys[k + 1] - ys[k]) / (xs[k + 1] - xs[k]);
    let slope = |k: usize| -> f32 {
        if k == 0 {
            return secant(0);
        }
        if k == n - 1 {
            return secant(n - 2);
        }
        let (a, b) = (secant(k - 1), secant(k));
        if a * b <= 0.0 {
            0.0
        } else {
            2.0 * a * b / (a + b)
        }
    };
    let h = xs[i + 1] - xs[i];
    let t = (x - xs[i]) / h;
    let (t2, t3) = (t * t, t * t * t);
    (2.0 * t3 - 3.0 * t2 + 1.0) * ys[i]
        + (t3 - 2.0 * t2 + t) * h * slope(i)
        + (-2.0 * t3 + 3.0 * t2) * ys[i + 1]
        + (t3 - t2) * h * slope(i + 1)
}

/// The fuselage's stations (metres back from the nose).
const ST: [f32; 15] = [
    0.0, 0.25, 0.7, 1.4, 2.4, 3.6, 5.0, 6.2, 7.4, 8.6, 10.0, 12.0, 26.0, 30.0, 33.0,
];
/// Half width, belly, top, where the sides turn into the roof (a fraction of the height),
/// and how square the lower section is.
const W: [f32; 15] = [
    0.0, 0.62, 1.0, 1.38, 1.78, 2.12, 2.38, 2.52, 2.6, 2.64, 2.65, 2.65, 2.65, 2.65, 2.62,
];
const ZB: [f32; 15] = [
    -1.05, -1.38, -1.66, -1.94, -2.2, -2.4, -2.55, -2.62, -2.66, -2.69, -2.7, -2.7, -2.7, -2.7,
    -2.68,
];
const ZT: [f32; 15] = [
    -1.05, -0.62, -0.22, 0.25, 0.85, 1.45, 2.05, 2.6, 3.0, 2.95, 2.7, 2.6, 2.6, 2.55, 2.45,
];
const FS: [f32; 15] = [
    0.5, 0.5, 0.48, 0.46, 0.44, 0.42, 0.42, 0.44, 0.48, 0.52, 0.6, 0.62, 0.62, 0.62, 0.62,
];
const PL: [f32; 15] = [
    2.0, 2.0, 2.2, 2.5, 3.0, 3.5, 4.0, 4.5, 5.0, 5.5, 6.0, 6.0, 6.0, 6.0, 6.0,
];
/// The base heat shield, metres back from the nose.
const BASE_S: f32 = 33.0;

fn sgnpow(v: f32, e: f32) -> f32 {
    v.signum() * v.abs().powf(e)
}

/// The fuselage's skin at `s` back from the nose and `a` round from the bottom (0 bottom,
/// π/2 the right side, π the top), in the orbiter's frame.
fn skin(s: f32, a: f32) -> Vec3 {
    let w = curve(&ST, &W, s);
    let zb = curve(&ST, &ZB, s);
    let zt = curve(&ST, &ZT, s);
    let zs = zb + curve(&ST, &FS, s) * (zt - zb);
    let p = curve(&ST, &PL, s);
    let th = a - FRAC_PI_2;
    let (c, sn) = (th.cos(), th.sin());
    let (x, z) = if sn < 0.0 {
        (w * sgnpow(c, 2.0 / p), zs + (zs - zb) * sgnpow(sn, 2.0 / p))
    } else {
        (w * c, zs + (zt - zs) * sn)
    };
    Vec3::new(x, y_at(s), z)
}

/// The skin's outward normal at `(s, a)`.
fn skin_normal(s: f32, a: f32) -> Vec3 {
    let da = skin(s, a + 0.01) - skin(s, a - 0.01);
    let ds = skin(s + 0.02, a) - skin((s - 0.02).max(0.0), a);
    let n = ds.cross(da).normalize_or(Vec3::Z);
    let p = skin(s, a);
    if n.dot(Vec3::new(p.x, 0.0, p.z - 0.0)) < 0.0 {
        -n
    } else {
        n
    }
}

/// Where the black tiles end on the fuselage's sides at `s` (they cover everything under).
fn black_line(s: f32) -> f32 {
    if s < 5.2 {
        9.0
    } else if s < 8.2 {
        // The windows' black frame band.
        1.85
    } else if s < 10.5 {
        1.85 + (s - 8.2) / 2.3 * (-0.95 - 1.85)
    } else {
        -0.95
    }
}

fn fuselage_colour(p: Vec3) -> Vec3 {
    let s = HALF - p.y;
    if s < 1.25 {
        return RCC;
    }
    if s >= BASE_S - 0.01 && p.z.abs() < 3.0 && p.y < y_at(BASE_S) + 0.02 {
        return BASE;
    }
    // The windscreen's frame and the black ahead of it.
    if (5.2..6.9).contains(&s) && p.z > 1.0 {
        return BLACK;
    }
    if p.z < black_line(s) { BLACK } else { WHITE }
}

fn fuselage() -> Mesh {
    let n_round = 72;
    let k_rings = 84;
    let rings: Vec<Vec<Vec3>> = (0..=k_rings)
        .map(|k| {
            let s = (BASE_S * (k as f32 / k_rings as f32).powf(1.7)).max(0.004);
            (0..n_round)
                .map(|j| skin(s, TAU * j as f32 / n_round as f32))
                .collect()
        })
        .collect();
    let mut m = grid(&rings, true, false, |i, j| {
        let s = BASE_S * (i as f32 / k_rings as f32).powf(1.7);
        Vec2::new(j as f32 / n_round as f32 * 16.6, s)
    });
    orient(&mut m, |p| Vec3::new(p.x, 0.0, p.z));
    // The base heat shield and the nose tip.
    let base = fan(rings.last().unwrap(), Vec3::NEG_Y, |p| Vec2::new(p.x, p.z));
    m.merge(&base);
    toolkit::tint(&mut m, |p, _| colour(fuselage_colour(p), p));
    m
}

/// A thin strip `w` wide along the skin from `s0` to `s1` at `a` round, raised `lift`.
fn skin_strip_along(s0: f32, s1: f32, a: f32, w: f32, lift: f32) -> Mesh {
    let n = ((s1 - s0) / 0.6).ceil().max(2.0) as usize;
    let rows: Vec<Vec<Vec3>> = (0..=n)
        .map(|i| {
            let s = s0 + (s1 - s0) * i as f32 / n as f32;
            let p = skin(s, a);
            let nrm = skin_normal(s, a);
            let t = (skin(s, a + 0.01) - skin(s, a - 0.01)).normalize_or(Vec3::X);
            vec![p + nrm * lift - t * 0.5 * w, p + nrm * lift + t * 0.5 * w]
        })
        .collect();
    let mut m = grid(&rows, false, false, |i, j| Vec2::new(j as f32, i as f32));
    orient(&mut m, |p| Vec3::new(p.x, 0.0, p.z));
    m
}

/// A thin strip round the skin at `s` from `a0` to `a1`.
fn skin_strip_round(s: f32, a0: f32, a1: f32, w: f32, lift: f32) -> Mesh {
    let n = 24;
    let rows: Vec<Vec<Vec3>> = (0..=n)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / n as f32;
            let p = skin(s, a);
            let nrm = skin_normal(s, a);
            vec![
                p + nrm * lift + Vec3::Y * 0.5 * w,
                p + nrm * lift - Vec3::Y * 0.5 * w,
            ]
        })
        .collect();
    let mut m = grid(&rows, false, false, |i, j| Vec2::new(j as f32, i as f32));
    orient(&mut m, |p| Vec3::new(p.x, 0.0, p.z));
    m
}

/// A window pane on the skin at `(s, a)`, `half` across and up.
fn pane(s: f32, a: f32, half: Vec2) -> Mesh {
    let p = skin(s, a);
    let n = skin_normal(s, a);
    let around = (skin(s, a + 0.01) - skin(s, a - 0.01)).normalize_or(Vec3::X);
    quad(p + n * 0.025, n, around, half)
}

fn windows() -> Mesh {
    let mut panes = Vec::new();
    // The six windscreen panes across the flight deck's brow.
    for (k, a) in [-0.62f32, -0.37, -0.12, 0.12, 0.37, 0.62]
        .into_iter()
        .enumerate()
    {
        let wide = if k == 0 || k == 5 { 0.34 } else { 0.4 };
        panes.push(pane(6.25, PI + a, Vec2::new(wide, 0.3)));
    }
    // The two overhead windows and the two side windows.
    for a in [-0.2f32, 0.2] {
        panes.push(pane(7.55, PI + a, Vec2::new(0.26, 0.22)));
    }
    for a in [2.05f32, TAU - 2.05] {
        panes.push(pane(6.6, a, Vec2::new(0.3, 0.26)));
    }
    merged(panes)
}

/// The payload bay doors' seams and the flight deck hatch's outline.
fn seams() -> Mesh {
    let (fore, aft) = (9.8, 27.4);
    let hinge = 0.26;
    let mut parts = vec![
        skin_strip_along(fore, aft, PI, 0.05, 0.012),
        skin_strip_along(fore, aft, PI / 2.0 + hinge, 0.04, 0.012),
        skin_strip_along(fore, aft, 1.5 * PI - hinge, 0.04, 0.012),
    ];
    for k in 0..=5 {
        let s = fore + (aft - fore) * k as f32 / 5.0;
        parts.push(skin_strip_round(
            s,
            PI / 2.0 + hinge,
            1.5 * PI - hinge,
            0.035,
            0.012,
        ));
    }
    merged(parts)
}

// ---------------------------------------------------------------- the wing

/// The wing's leading edge and trailing edge, metres back from the nose, at `x` out.
fn wing_le(x: f32) -> f32 {
    if x < 5.0 {
        10.2 + (x - 2.3) / 2.7 * 12.4
    } else {
        22.6 + (x - 5.0)
    }
}
fn wing_te(x: f32) -> f32 {
    33.4 - (x - 2.3) / 9.6 * 1.5
}
/// The chord plane's height (3.5° of dihedral) and the wing's thickness, m.
fn wing_z(x: f32) -> f32 {
    -2.12 + (x - 2.3) * 0.0612
}
fn wing_thick(x: f32) -> f32 {
    if x < 5.0 {
        1.25 - (x - 2.3) / 2.7 * 0.25
    } else {
        1.0 - (x - 5.0) / 6.9 * 0.74
    }
}
const TIP_X: f32 = 0.5 * 23.79;

/// The right wing (mirrored for the left), root inside the fuselage.
fn wing(side: f32) -> Mesh {
    let stations = [
        2.3, 2.65, 3.1, 3.6, 4.1, 4.5, 4.8, 5.0, 5.25, 5.7, 6.5, 7.5, 8.5, 9.5, 10.5, 11.3, TIP_X,
    ];
    let n = 30;
    let xs: Vec<f32> = (0..=n)
        .map(|k| 0.5 * (1.0 - (k as f32 / n as f32 * PI).cos()))
        .collect();
    let rings: Vec<Vec<Vec3>> = stations
        .iter()
        .map(|&x| {
            let (le, te) = (wing_le(x), wing_te(x));
            let c = te - le;
            let tc = wing_thick(x) / c;
            let z0 = wing_z(x);
            let pt = |f: f32, upper: bool| {
                let (_, yu, yl) = naca_at(f, tc, 0.0, 0.4, 0.003);
                let dz = if upper { yu } else { yl };
                Vec3::new(side * x, y_at(le + f * c), z0 + dz * c)
            };
            let mut ring: Vec<Vec3> = xs.iter().rev().map(|&f| pt(f, true)).collect();
            ring.extend(xs.iter().skip(1).take(n - 1).map(|&f| pt(f, false)));
            ring
        })
        .collect();
    let mut m = loft(&rings, |i, j| {
        Vec2::new(stations[i.min(stations.len() - 1)], j as f32 * 0.4)
    });
    m.merge(&fan(rings.last().unwrap(), Vec3::X * side, |p| {
        Vec2::new(p.y, p.z)
    }));
    toolkit::tint(&mut m, |p, n| {
        let x = p.x.abs();
        let d = (HALF - p.y) - wing_le(x);
        let upper = p.z > wing_z(x) || n.z > 0.5;
        let c = if d < 0.32 && x > 2.6 {
            RCC
        } else if !upper || d < 0.95 || (x < 4.3 && d < 3.0) {
            BLACK
        } else {
            WHITE
        };
        colour(c, p)
    });
    m
}

/// The elevons' hinge lines and the gap between the inboard and outboard pairs, drawn on
/// the wing's upper surface.
fn elevon_lines(side: f32) -> Mesh {
    let mut parts = Vec::new();
    let hinge = |x: f32| wing_te(x) - 0.17 * (wing_te(x) - wing_le(x)).min(14.0);
    let up = |x: f32, s: f32| {
        let (le, te) = (wing_le(x), wing_te(x));
        let c = te - le;
        let (_, yu, _) = naca_at(
            ((s - le) / c).clamp(0.0, 1.0),
            wing_thick(x) / c,
            0.0,
            0.4,
            0.003,
        );
        Vec3::new(side * x, y_at(s), wing_z(x) + yu * c + 0.015)
    };
    let n = 16;
    let rows: Vec<Vec<Vec3>> = (0..=n)
        .map(|k| {
            let x = 3.4 + (TIP_X - 0.5 - 3.4) * k as f32 / n as f32;
            let s = hinge(x).max(wing_te(x) - 2.6);
            vec![up(x, s - 0.03), up(x, s + 0.03)]
        })
        .collect();
    parts.push(grid(&rows, false, false, |i, j| {
        Vec2::new(i as f32, j as f32)
    }));
    for x in [7.4f32, 7.5] {
        let s0 = wing_te(x) - 2.4;
        let rows: Vec<Vec<Vec3>> = (0..=6)
            .map(|k| {
                let s = s0 + (wing_te(x) - s0) * k as f32 / 6.0;
                vec![up(x - 0.03, s), up(x + 0.03, s)]
            })
            .collect();
        parts.push(grid(&rows, false, false, |i, j| {
            Vec2::new(i as f32, j as f32)
        }));
    }
    let mut m = merged(parts);
    orient(&mut m, |_| Vec3::Z);
    m
}

// ---------------------------------------------------------------- the tail

const FIN_ROOT_Z: f32 = 2.45;
const FIN_TIP_Z: f32 = 10.4;
fn fin_le(t: f32) -> Vec3 {
    Vec3::new(
        0.0,
        y_at(26.2 + 7.7 * t),
        FIN_ROOT_Z + (FIN_TIP_Z - FIN_ROOT_Z) * t,
    )
}
fn fin_te(t: f32) -> Vec3 {
    Vec3::new(
        0.0,
        y_at(34.6 + 1.8 * t),
        FIN_ROOT_Z + (FIN_TIP_Z - FIN_ROOT_Z) * t,
    )
}
const RUDDER_X: f32 = 0.62;
const RUDDER_T: (f32, f32) = (0.12, 0.93);

fn fin_colour(p: Vec3) -> Vec4 {
    let t = ((p.z - FIN_ROOT_Z) / (FIN_TIP_Z - FIN_ROOT_Z)).clamp(0.0, 1.0);
    let d = fin_le(t).y - p.y;
    let c = if d < 0.25 { Vec3::splat(0.5) } else { WHITE };
    colour(c, p)
}

fn fin() -> Vec<Mesh> {
    let foil =
        |x: (f32, f32), t: (f32, f32)| airfoil(fin_le, fin_te, Vec3::X, 0.11, 0.0, x, t, 10, 18);
    let mut fixed = merged([
        foil((0.0, RUDDER_X), (0.0, 1.0)),
        foil((RUDDER_X, 1.0), (0.0, RUDDER_T.0)),
        foil((RUDDER_X, 1.0), (RUDDER_T.1, 1.0)),
    ]);
    toolkit::tint(&mut fixed, |p, _| fin_colour(p));
    vec![fixed]
}

/// The rudder's hinge line: its bottom and its direction up.
fn rudder_hinge() -> (Vec3, Vec3) {
    let at = |t: f32| fin_le(t) + (fin_te(t) - fin_le(t)) * RUDDER_X;
    let (a, b) = (at(RUDDER_T.0), at(RUDDER_T.1));
    (a, (b - a).normalize())
}

/// One half of the split rudder, about its hinge's bottom.
fn rudder_half(side: f32) -> Mesh {
    let full = airfoil(
        fin_le,
        fin_te,
        Vec3::X,
        0.11,
        0.0,
        (RUDDER_X, 1.0),
        RUDDER_T,
        8,
        12,
    );
    let (pivot, _) = rudder_hinge();
    let mut m = transformed(
        full,
        Mat4::from_translation(Vec3::new(side * 0.07, 0.0, 0.0))
            * Mat4::from_scale(Vec3::new(0.5, 1.0, 1.0)),
    );
    toolkit::tint(&mut m, |p, _| {
        fin_colour(p) * Vec4::new(0.95, 0.95, 0.95, 1.0)
    });
    transformed(m, Mat4::from_translation(-pivot))
}

// ---------------------------------------------------------------- OMS pods, body flap

fn oms_pod(side: f32) -> Mesh {
    let (s0, s_full, s1) = (24.4, 27.2, 33.7);
    let n = 28;
    let rings: Vec<Vec<Vec3>> = (0..=n)
        .map(|k| {
            let f = k as f32 / n as f32;
            let s = s0 + 0.02 + (s1 - s0 - 0.02) * f.powf(1.3);
            let g = if s < s_full {
                let q = (s_full - s) / (s_full - s0);
                (1.0 - q * q).max(0.0).sqrt()
            } else {
                1.0 - 0.12 * (s - s_full) / (s1 - s_full)
            };
            let (a, b) = (1.12 * g, 0.85 * g);
            let cz = 2.15 + 0.15 * (1.0 - g);
            (0..32)
                .map(|j| {
                    let th = TAU * j as f32 / 32.0;
                    let (c, sn) = (th.cos(), th.sin());
                    Vec3::new(
                        side * 2.15 + a * sgnpow(c, 2.0 / 2.6),
                        y_at(s),
                        cz + b * sgnpow(sn, 2.0 / 2.6),
                    )
                })
                .collect()
        })
        .collect();
    let mut m = loft(&rings, |i, j| Vec2::new(j as f32 * 0.2, i as f32 * 0.3));
    m.merge(&fan(rings.last().unwrap(), Vec3::NEG_Y, |p| {
        Vec2::new(p.x, p.z)
    }));
    toolkit::tint(&mut m, |p, _| {
        let s = HALF - p.y;
        let c = if s > s1 - 0.05 {
            BASE
        } else if s < 26.4 && p.z < 2.4 {
            BLACK
        } else {
            WHITE
        };
        colour(c, p)
    });
    m
}

/// The aft thrusters' ports on the pods and the forward ones on the nose: dark squares.
fn thruster_ports() -> Mesh {
    let mut parts = Vec::new();
    for side in [-1.0f32, 1.0] {
        for k in 0..4 {
            let s = 32.6 - 0.5 * k as f32;
            parts.push(quad(
                Vec3::new(side * 3.28, y_at(s), 2.05),
                Vec3::X * side,
                Vec3::Y,
                Vec2::new(0.16, 0.12),
            ));
        }
        for k in 0..3 {
            let a = PI / 2.0 + side * (-0.55 + 0.25 * k as f32);
            let a = if side < 0.0 { TAU - a + PI } else { a };
            parts.push(pane(2.2, a.rem_euclid(TAU), Vec2::new(0.1, 0.08)));
        }
    }
    merged(parts)
}

fn body_flap() -> Mesh {
    let mut m = rbox(
        Vec3::new(0.0, y_at(34.6), -2.32),
        Vec3::new(3.0, 1.55, 0.22),
        0.08,
    );
    toolkit::tint(&mut m, |p, n| {
        let c = if n.z > 0.6 { Vec3::splat(0.12) } else { BLACK };
        colour(c, p)
    });
    m
}

/// The main engines' power heads under their heat shields, between the base and the bells.
fn engine_boots() -> Mesh {
    let cant = 13f32.to_radians();
    let axis = Vec3::new(0.0, cant.cos(), -cant.sin());
    let mut parts = Vec::new();
    for (x, z) in [(0.0f32, 1.55f32), (-1.35, -0.95), (1.35, -0.95)] {
        let throat = Vec3::new(x, y_at(35.84) + 2.15, z) + axis * 0.0;
        parts.push(rod(throat, throat + axis * 0.95, 0.62, 20));
    }
    merged(parts)
}

// ---------------------------------------------------------------- gear, doors, chute

/// A wheel of radius `r` and width `w` about the x axis at `c`: tyre and hub.
fn wheel(c: Vec3, r: f32, w: f32) -> (Mesh, Mesh) {
    let prof = [
        (-0.5 * w, 0.55 * r),
        (-0.5 * w, 0.8 * r),
        (-0.42 * w, 0.97 * r),
        (-0.2 * w, r),
        (0.2 * w, r),
        (0.42 * w, 0.97 * r),
        (0.5 * w, 0.8 * r),
        (0.5 * w, 0.55 * r),
    ];
    let tyre = placed(
        revolve(&prof, 32, 0.0, 40.0),
        Quat::from_rotation_z(FRAC_PI_2),
        c,
    );
    let hub = placed(
        revolve(
            &[
                (-0.52 * w, 0.0),
                (-0.52 * w, 0.56 * r),
                (0.52 * w, 0.56 * r),
                (0.52 * w, 0.0),
            ],
            20,
            0.0,
            60.0,
        ),
        Quat::from_rotation_z(FRAC_PI_2),
        c,
    );
    (tyre, hub)
}

/// A gear leg about its pivot: strut, torque links, axle and twin wheels.
fn gear_leg(len: f32, r: f32, w: f32, spread: f32) -> Vec<(Skin, Mesh)> {
    let axle = Vec3::new(0.0, -0.12, -len);
    let mut metal = vec![
        rod(Vec3::ZERO, axle + Vec3::Z * 0.25, 0.17, 14),
        rod(axle + Vec3::Z * 0.35, axle + Vec3::Z * 0.05, 0.12, 12),
        rod(axle - Vec3::X * spread, axle + Vec3::X * spread, 0.08, 10),
        rod(
            Vec3::new(0.0, 0.55, -0.15),
            axle + Vec3::new(0.0, 0.1, 0.6),
            0.06,
            8,
        ),
    ];
    // The torque links' scissor.
    metal.push(rbox_rot(
        axle + Vec3::new(0.0, 0.25, 0.55),
        Vec3::new(0.04, 0.2, 0.05),
        0.02,
        Quat::from_rotation_x(0.6),
    ));
    let mut tyres = Vec::new();
    let mut hubs = Vec::new();
    for sx in [-1.0f32, 1.0] {
        let (t, h) = wheel(axle + Vec3::X * sx * spread, r, w);
        tyres.push(t);
        hubs.push(h);
    }
    vec![
        (Skin::M(Mat::Gunmetal), merged(metal)),
        (Skin::M(Mat::Rubber), merged(tyres)),
        (Skin::M(Mat::Alloy), merged(hubs)),
    ]
}

fn gear() -> Pieces {
    let mut out = Pieces::new();
    let wing = rocket_range::shuttle::orbiter_wing();
    for g in &wing.gear {
        let (len, spread, door_w, door_l) = if g.nose {
            (1.35, 0.24, 0.55, 1.6)
        } else {
            (1.42, 0.3, 0.75, 2.6)
        };
        let top_z = -4.3 + g.radius_m + len;
        let pivot = Vec3::new(g.at_m.x, g.at_m.y + 0.12, top_z);
        for (skin, mesh) in gear_leg(len, g.radius_m, if g.nose { 0.3 } else { 0.4 }, spread) {
            out.push((skin, mesh, Some(Moving::Gear { pivot })));
        }
        // The doors: two for the nose gear, one hinged outboard for each main gear.
        let belly = if g.nose { -2.5 } else { -2.72 };
        let doors: Vec<(f32, f32)> = if g.nose {
            vec![(-1.0, 1.0), (1.0, -1.0)]
        } else {
            vec![(g.at_m.x.signum(), -g.at_m.x.signum())]
        };
        for (hinge_side, open_dir) in doors {
            let hinge = Vec3::new(g.at_m.x + hinge_side * door_w, g.at_m.y, belly);
            let mut panel = rbox(
                Vec3::new(-hinge_side * 0.5 * door_w, 0.0, -0.03),
                Vec3::new(0.5 * door_w, 0.5 * door_l, 0.03),
                0.01,
            );
            toolkit::tint(&mut panel, |p, n| {
                let c = if n.z < -0.5 { BLACK } else { Vec3::splat(0.35) };
                colour(c, p)
            });
            out.push((
                Skin::Tiles,
                panel,
                Some(Moving::Door {
                    pivot: hinge,
                    axis: Vec3::Y,
                    open: open_dir * 1.45,
                }),
            ));
        }
    }
    out
}

/// The drag chute's compartment at the fin's foot, and the canopy 40 ft across trailing
/// on its risers: a ring-slot canopy of five bands, seen from either side.
const CHUTE_AT_S: f32 = 34.3;
const CHUTE_AT_Z: f32 = 3.0;
fn chute() -> Pieces {
    let r = 6.1;
    let trail = 32.0;
    let mut bands = Vec::new();
    for k in 0..5 {
        let a0 = 0.12 + k as f32 * 0.27;
        let a1 = a0 + 0.24;
        let prof: Vec<(f32, f32)> = (0..=4)
            .map(|i| {
                let a = a0 + (a1 - a0) * i as f32 / 4.0;
                // The dome bulges aft (−Y); its mouth opens toward the orbiter.
                (-trail - r * 0.62 * a.cos(), r * a.sin())
            })
            .collect();
        let mut out = revolve(&prof, 40, 0.0, 60.0);
        orient(&mut out, |p| Vec3::new(p.x, -0.4 * (p.y + trail), p.z));
        let mut inner = out.clone();
        toolkit::flip_faces(&mut inner);
        bands.push(out);
        bands.push(inner);
    }
    let crown = revolve(
        &[(-trail - r * 0.62, 0.0), (-trail - r * 0.62 * 0.993, 0.6)],
        16,
        0.0,
        60.0,
    );
    bands.push(crown);
    let mut canopy = merged(bands);
    toolkit::tint(&mut canopy, |p, _| {
        let band = (((p.x.atan2(p.z) + PI) / TAU * 20.0) as i32) % 2;
        if band == 0 {
            Vec4::new(0.92, 0.9, 0.86, 1.0)
        } else {
            Vec4::new(0.95, 0.42, 0.12, 1.0)
        }
    });
    let mut lines = Vec::new();
    let confluence = Vec3::new(0.0, -trail * 0.42, 0.0);
    for k in 0..24 {
        let a = TAU * k as f32 / 24.0;
        let skirt = Vec3::new(
            r * 0.99 * a.cos(),
            -trail - r * 0.62 * 0.12f32.cos(),
            r * 0.99 * a.sin(),
        );
        lines.push(rod(confluence, skirt, 0.03, 4));
    }
    lines.push(rod(Vec3::ZERO, confluence, 0.07, 6));
    let pivot = Vec3::new(0.0, y_at(CHUTE_AT_S), CHUTE_AT_Z);
    vec![
        (
            Skin::M(Mat::Fabric(0xffffff)),
            canopy,
            Some(Moving::Chute { pivot }),
        ),
        (
            Skin::M(Mat::Satin(0xe8e4da)),
            merged(lines),
            Some(Moving::Chute { pivot }),
        ),
    ]
}

/// The orbiter's airframe.
fn orbiter() -> Pieces {
    let mut out: Pieces = vec![
        (Skin::Tiles, fuselage(), None),
        (Skin::Tiles, wing(1.0), None),
        (Skin::Tiles, wing(-1.0), None),
        (Skin::Tiles, oms_pod(1.0), None),
        (Skin::Tiles, oms_pod(-1.0), None),
        (Skin::Tiles, body_flap(), None),
        (Skin::M(Mat::Glass), windows(), None),
        (
            Skin::M(Mat::Satin(0x2a2a2a)),
            merged([
                seams(),
                elevon_lines(1.0),
                elevon_lines(-1.0),
                thruster_ports(),
            ]),
            None,
        ),
        (Skin::M(Mat::Satin(0xdedbd2)), engine_boots(), None),
    ];
    for m in fin() {
        out.push((Skin::Tiles, m, None));
    }
    let (pivot, axis) = rudder_hinge();
    for side in [1.0f32, -1.0] {
        out.push((
            Skin::Tiles,
            rudder_half(side),
            Some(Moving::Speedbrake { pivot, axis, side }),
        ));
    }
    out.extend(gear());
    out.extend(chute());
    out
}

// ---------------------------------------------------------------- engines

/// A bell from its throat at `top` to its exit at `bottom` about +Y: outside and inside.
fn bell(throat: f32, exit: f32, top: f32, bottom: f32, seg: usize, power: f32) -> (Mesh, Mesh) {
    let n = 16;
    let prof: Vec<(f32, f32)> = (0..=n)
        .map(|k| {
            let t = k as f32 / n as f32;
            (
                top + (bottom - top) * t,
                throat + (exit - throat) * t.powf(power),
            )
        })
        .collect();
    let mut out = revolve(&prof, seg, 0.0, 50.0);
    orient(&mut out, |p| Vec3::new(p.x, 0.0, p.z));
    let inner: Vec<(f32, f32)> = prof.iter().map(|&(y, r)| (y, r - 0.015)).collect();
    let mut inside = revolve(&inner, seg, 0.0, 50.0);
    orient(&mut inside, |p| -Vec3::new(p.x, 0.0, p.z));
    (out, inside)
}

/// An RS-25 on its part (the part's middle at the origin), turned onto its axis: the bell
/// with its hatbands and the coolant manifold at its exit, the throat and chamber.
fn ssme(axis: Vec3) -> Pieces {
    let (out, inside) = bell(0.3, 1.15, 2.15, -2.15, 48, 0.55);
    let mut bands = Vec::new();
    for k in 1..6 {
        let t = k as f32 / 6.0;
        let y = 2.15 - 4.3 * t;
        let r = 0.3 + 0.85 * t.powf(0.55) + 0.02;
        bands.push(revolve(&[(y + 0.04, r), (y - 0.04, r)], 48, 0.0, 80.0));
    }
    bands.push(revolve(
        &[(-2.05, 1.16), (-2.05, 1.2), (-2.17, 1.2), (-2.17, 1.15)],
        48,
        0.0,
        60.0,
    ));
    let chamber = revolve(
        &[(2.15, 0.3), (2.35, 0.42), (2.75, 0.45), (2.9, 0.3)],
        24,
        0.0,
        50.0,
    );
    let q = Quat::from_rotation_arc(Vec3::Y, axis.normalize());
    let turn = |m: Mesh| placed(m, q, Vec3::ZERO);
    vec![
        (Skin::M(Mat::Stainless), turn(out), None),
        (Skin::M(Mat::Soot), turn(inside), None),
        (Skin::M(Mat::Gunmetal), turn(merged(bands)), None),
        (Skin::M(Mat::Copper), turn(chamber), None),
    ]
}

/// An OMS engine on its part, turned onto its axis.
fn oms_engine(axis: Vec3) -> Pieces {
    let (out, inside) = bell(0.13, 0.58, 0.95, -0.95, 32, 0.6);
    let q = Quat::from_rotation_arc(Vec3::Y, axis.normalize());
    vec![
        (Skin::M(Mat::Niobium), placed(out, q, Vec3::ZERO), None),
        (Skin::M(Mat::Soot), placed(inside, q, Vec3::ZERO), None),
    ]
}

// ---------------------------------------------------------------- the external tank

const ET_HALF: f32 = 0.5 * sts::ET_LENGTH_M;
const ET_R: f32 = sts::ET_RADIUS_M;

fn et_profile() -> Vec<(f32, f32)> {
    let mut p = Vec::new();
    // The aft dome.
    for k in 0..=8 {
        let a = k as f32 / 8.0 * FRAC_PI_2;
        p.push((-ET_HALF + 1.9 * (1.0 - a.cos()), ET_R * a.sin().max(0.02)));
    }
    // The hydrogen tank, the intertank and the oxygen tank's barrel.
    p.push((14.0, ET_R));
    // The ogive.
    for k in 1..=14 {
        let t = k as f32 / 14.0;
        p.push((
            14.0 + 8.9 * t,
            ET_R * (1.0 - t * t).max(0.0).powf(0.62).max(0.1),
        ));
    }
    p.push((ET_HALF - 0.55, 0.42));
    p.push((ET_HALF, 0.12));
    p.push((ET_HALF + 0.02, 0.0));
    p
}

fn external_tank() -> Pieces {
    let mut foam = revolve(&et_profile(), 72, 0.0, 30.0);
    // The intertank's band: a darker, ribbed foam; the thrust ring for the boosters.
    toolkit::tint(&mut foam, |p, _| {
        let y = p.y;
        let k = if (6.05..12.95).contains(&y) {
            0.78
        } else if y > 12.95 {
            1.06
        } else {
            1.0
        };
        Vec4::new(k, k * 0.97, k * 0.95, 1.0)
    });
    let mut ribs = Vec::new();
    for k in 0..48 {
        let a = TAU * k as f32 / 48.0;
        let n = Vec3::new(a.cos(), 0.0, a.sin());
        ribs.push(rbox_rot(
            n * (ET_R + 0.04) + Vec3::Y * 9.5,
            Vec3::new(0.06, 3.35, 0.05),
            0.02,
            Quat::from_rotation_y(-a),
        ));
    }
    let mut ribs = merged(ribs);
    toolkit::tint(&mut ribs, |_, _| Vec4::new(0.72, 0.7, 0.68, 1.0));
    let ring = revolve(
        &[
            (-19.9, ET_R + 0.01),
            (-19.8, ET_R + 0.12),
            (-19.3, ET_R + 0.12),
            (-19.2, ET_R + 0.01),
        ],
        72,
        0.0,
        50.0,
    );
    // The oxygen feedline down the orbiter's side of the hydrogen tank, and the cable tray
    // and pressurisation lines on the other.
    let around = |a: f32, r: f32, y: f32| Vec3::new(r * a.sin(), y, r * a.cos());
    let feed_a = 0.45f32;
    let feedline = toolkit::tube(
        &[
            around(feed_a, ET_R + 0.05, 13.2),
            around(feed_a, ET_R + 0.35, 11.8),
            around(feed_a, ET_R + 0.35, -19.6),
            around(feed_a * 0.6, ET_R + 0.9, -20.6),
            Vec3::new(1.0, -20.8, ET_R + 1.3),
        ],
        |_| 0.22,
        16,
        true,
    );
    let tray = merged([
        rbox(
            around(-0.45, ET_R + 0.18, -4.0),
            Vec3::new(0.22, 17.0, 0.14),
            0.05,
        ),
        toolkit::tube(
            &[
                around(-0.62, ET_R + 0.1, 14.0),
                around(-0.62, ET_R + 0.22, 12.5),
                around(-0.62, ET_R + 0.22, -19.8),
                Vec3::new(-1.0, -20.8, ET_R + 1.3),
            ],
            |_| 0.09,
            10,
            true,
        ),
    ]);
    // The forward bipod up to the orbiter's belly, and the aft attach structure with the
    // two umbilical plates.
    let belly = rocket_range::shuttle::at::ORBITER_Z - 2.7;
    let bipod_top = Vec3::new(0.0, 8.6, belly);
    let struts = merged([
        rod(Vec3::new(-0.95, 7.9, ET_R + 0.05), bipod_top, 0.13, 10),
        rod(Vec3::new(0.95, 7.9, ET_R + 0.05), bipod_top, 0.13, 10),
        rod(
            Vec3::new(-2.0, -19.6, ET_R - 0.2),
            Vec3::new(-1.5, -20.3, belly),
            0.18,
            10,
        ),
        rod(
            Vec3::new(2.0, -19.6, ET_R - 0.2),
            Vec3::new(1.5, -20.3, belly),
            0.18,
            10,
        ),
        rod(
            Vec3::new(-2.2, -20.0, ET_R + 0.1),
            Vec3::new(2.2, -20.0, ET_R + 0.1),
            0.16,
            10,
        ),
        rod(
            Vec3::new(0.0, -18.0, ET_R - 0.1),
            Vec3::new(0.0, -20.3, belly),
            0.15,
            10,
        ),
    ]);
    let plates = merged([
        rbox(
            Vec3::new(1.4, -20.6, belly - 0.35),
            Vec3::new(0.65, 0.75, 0.35),
            0.06,
        ),
        rbox(
            Vec3::new(-1.4, -20.6, belly - 0.35),
            Vec3::new(0.65, 0.75, 0.35),
            0.06,
        ),
    ]);
    // The boosters' attach fittings at the intertank and the thrust ring.
    let fittings = merged(
        [1.0f32, -1.0]
            .into_iter()
            .flat_map(|sx| {
                [
                    rbox(
                        Vec3::new(sx * (ET_R + 0.2), 9.0, 0.0),
                        Vec3::new(0.3, 0.5, 0.45),
                        0.05,
                    ),
                    rbox(
                        Vec3::new(sx * (ET_R + 0.2), -19.55, 0.0),
                        Vec3::new(0.3, 0.45, 0.9),
                        0.05,
                    ),
                ]
            })
            .collect::<Vec<_>>(),
    );
    vec![
        (Skin::M(Mat::Foam), foam, None),
        (Skin::M(Mat::Foam), ribs, None),
        (Skin::M(Mat::Foam), merged([ring, feedline, tray]), None),
        (Skin::M(Mat::Gunmetal), merged([struts, fittings]), None),
        (Skin::M(Mat::Satin(0x8c8a84)), plates, None),
    ]
}

// ---------------------------------------------------------------- the boosters

const SRB_HALF: f32 = 0.5 * sts::SRB_LENGTH_M;
const SRB_R: f32 = sts::SRB_RADIUS_M;

/// A solid rocket booster on its part (its middle at the origin; `side` +1 for the one on
/// +X): the tank is toward −side.
fn booster(side: f32) -> Pieces {
    let bottom = -SRB_HALF;
    let top = SRB_HALF;
    // The aft skirt flaring to its foot, the four segments, the forward skirt, the frustum
    // and the nose cap.
    let mut prof = vec![
        (bottom, 0.0),
        (bottom, 2.62),
        (bottom + 0.35, 2.6),
        (bottom + 3.1, SRB_R + 0.04),
        (bottom + 3.2, SRB_R),
    ];
    prof.push((top - 8.0, SRB_R));
    prof.push((top - 5.9, SRB_R));
    // Frustum and the ogive nose with its cap.
    for k in 1..=10 {
        let t = k as f32 / 10.0;
        let y = top - 5.9 + 5.4 * t;
        let r = SRB_R * (1.0 - t * t).max(0.0).powf(0.55);
        prof.push((y, r.max(0.33)));
    }
    prof.push((top - 0.2, 0.28));
    prof.push((top, 0.0));
    let mut casing = revolve(&prof, 64, 0.0, 30.0);
    // The nose cap and frustum are a cooler white; the aft skirt a little greyer.
    toolkit::tint(&mut casing, |p, _| {
        let k = if p.y < bottom + 3.1 { 0.92 } else { 1.0 };
        Vec4::new(k, k, k * 0.98, 1.0)
    });
    // The field joints between the segments and the factory joints.
    let mut joints = Vec::new();
    for y in [bottom + 11.6, bottom + 20.9, bottom + 30.2] {
        joints.push(revolve(
            &[
                (y - 0.25, SRB_R + 0.005),
                (y - 0.18, SRB_R + 0.05),
                (y + 0.18, SRB_R + 0.05),
                (y + 0.25, SRB_R + 0.005),
            ],
            64,
            0.0,
            50.0,
        ));
    }
    for y in [bottom + 7.0, bottom + 16.3, bottom + 25.5, bottom + 34.8] {
        joints.push(revolve(
            &[(y - 0.06, SRB_R + 0.012), (y + 0.06, SRB_R + 0.012)],
            64,
            0.0,
            80.0,
        ));
    }
    // The separation motors: four in the frustum, four on the aft skirt (on the side away
    // from the tank), and the attach struts to the tank.
    let mut motors = Vec::new();
    for k in 0..4 {
        let a = -0.55 + 0.37 * k as f32;
        let n = Vec3::new(side * a.cos(), 0.0, a.sin());
        motors.push(rbox_rot(
            n * 1.6 + Vec3::Y * (top - 4.6),
            Vec3::new(0.14, 0.55, 0.14),
            0.04,
            Quat::from_rotation_y(-a),
        ));
        motors.push(rbox_rot(
            n * 2.3 + Vec3::Y * (bottom + 1.6),
            Vec3::new(0.16, 0.65, 0.16),
            0.04,
            Quat::from_rotation_y(-a),
        ));
    }
    let gap_in = -side * SRB_R;
    let gap_out = -side * (rocket_range::shuttle::at::SRB_X - ET_R);
    let mut struts = Vec::new();
    // Forward attach (one strut into the intertank's beam, design y ≈ 35.4).
    let fwd = 35.4 - SRB_HALF;
    struts.push(rbox(
        Vec3::new(0.5 * (gap_in + gap_out), fwd, 0.0),
        Vec3::new(0.5 * (gap_in - gap_out).abs() + 0.1, 0.25, 0.35),
        0.05,
    ));
    // Aft attach: three struts at the thrust ring (design y ≈ 6.9).
    let aft = 6.9 - SRB_HALF;
    for (dy, dz) in [(0.0f32, 0.0f32), (0.15, 0.6), (-0.15, -0.6)] {
        struts.push(rod(
            Vec3::new(gap_in, aft + dy, dz),
            Vec3::new(gap_out, aft + dy, dz * 1.4),
            0.1,
            8,
        ));
    }
    struts.push(revolve(
        &[
            (aft - 0.35, SRB_R + 0.005),
            (aft - 0.3, SRB_R + 0.09),
            (aft + 0.3, SRB_R + 0.09),
            (aft + 0.35, SRB_R + 0.005),
        ],
        64,
        0.0,
        50.0,
    ));
    // The hold-down shoes on the skirt's foot.
    for k in 0..4 {
        let a = PI * 0.25 + FRAC_PI_2 * k as f32;
        struts.push(rbox(
            Vec3::new(2.35 * a.cos(), bottom + 0.45, 2.35 * a.sin()),
            Vec3::new(0.3, 0.45, 0.3),
            0.05,
        ));
    }
    // The nozzle inside the skirt: its exit flush with the foot.
    let (n_out, n_in) = bell(0.55, 1.9, bottom + 2.6, bottom + 0.05, 40, 0.7);
    vec![
        (Skin::M(Mat::Satin(0xf2f1ec)), casing, None),
        (Skin::M(Mat::Satin(0xdcdad4)), merged(joints), None),
        (Skin::M(Mat::Satin(0x3a3835)), merged(motors), None),
        (Skin::M(Mat::Gunmetal), merged(struts), None),
        (Skin::M(Mat::Ablator), n_out, None),
        (Skin::M(Mat::Soot), n_in, None),
    ]
}

// ---------------------------------------------------------------- dressing

fn pieces(catalog: &str, spec: &engine_vehicles::rocket::PartSpec) -> Pieces {
    match catalog {
        "sts:orbiter" => orbiter(),
        "sts:ssme" => spec.engine.as_ref().map_or_else(Vec::new, |e| ssme(e.axis)),
        "sts:oms" => spec
            .engine
            .as_ref()
            .map_or_else(Vec::new, |e| oms_engine(e.axis)),
        "sts:et" => external_tank(),
        "sts:srb" => booster(spec.position.x.signum()),
        _ => Vec::new(),
    }
}

/// Give the Shuttle's parts their pieces.
pub fn dress_shuttle(world: &mut World) {
    let mut todo: Vec<(Entity, engine_vehicles::rocket::PartSpec)> = Vec::new();
    {
        let mut q =
            world.query_filtered::<(Entity, &RocketPart, &ChildOf), Without<ShuttleDressed>>();
        let found: Vec<(Entity, u32, Entity)> = q
            .iter(world)
            .map(|(e, p, c)| (e, p.index, c.parent()))
            .collect();
        for (e, index, body) in found {
            let Some(rocket) = world.get::<Rocket>(body) else {
                continue;
            };
            let Some(spec) = rocket.design.parts.iter().find(|p| p.part == index) else {
                continue;
            };
            if spec.catalog.starts_with("sts:") {
                todo.push((e, spec.clone()));
            }
        }
    }
    if todo.is_empty()
        || !world.contains_resource::<Assets<Mesh>>()
        || !world.contains_resource::<Assets<StandardMaterial>>()
        || !world.contains_resource::<Assets<Image>>()
    {
        return;
    }
    let tiles = tile_material(world);
    for (e, spec) in todo {
        for (i, (skin, mesh, moving)) in pieces(&spec.catalog, &spec).into_iter().enumerate() {
            let key = format!("sts/{}/{}/{i}", spec.catalog, spec.part);
            if world.resource::<Assets<Mesh>>().by_key(&key).is_none() {
                world
                    .resource_mut::<Assets<Mesh>>()
                    .insert_keyed(&key, mesh);
            }
            let m = match skin {
                Skin::Tiles => tiles.clone(),
                Skin::M(mat) => materials::ensure(world, mat),
            };
            let r = MeshRenderer::new(MeshRef::Asset(key), MaterialRef::Asset(m));
            let mut piece = world.spawn((Transform::default(), r, ChildOf(e)));
            if let Some(mv) = moving {
                piece.insert((mv, hidden_at(mv)));
            }
        }
        world.entity_mut(e).insert(ShuttleDressed);
    }
}

/// A moving piece's place before its first update: folded away.
fn hidden_at(m: Moving) -> Transform {
    let pivot = match m {
        Moving::Gear { pivot } | Moving::Chute { pivot } => pivot,
        Moving::Door { pivot, .. } | Moving::Speedbrake { pivot, .. } => pivot,
    };
    let mut tf = Transform::from_translation(pivot.as_dvec3());
    if !matches!(m, Moving::Speedbrake { .. }) {
        tf.scale = Vec3::splat(1e-4);
    }
    tf
}

/// The gear, its doors, the speed brake and the drag chute follow the orbiter's controls.
pub fn shuttle_motion(
    mut pieces: Query<(&Moving, &ChildOf, &mut Transform)>,
    parts: Query<&ChildOf, With<RocketPart>>,
    rockets: Query<&Rocket>,
) {
    for (m, child, mut tf) in &mut pieces {
        let Some(rocket) = parts
            .get(child.parent())
            .ok()
            .and_then(|c| rockets.get(c.parent()).ok())
        else {
            continue;
        };
        let w = &rocket.wing;
        let want = match *m {
            Moving::Gear { pivot } => {
                let g = w.gear.clamp(0.0, 1.0);
                let mut t = Transform::from_translation(pivot.as_dvec3())
                    .with_rotation(Quat::from_rotation_x(FRAC_PI_2 * (1.0 - g)));
                if g < 0.03 {
                    t.scale = Vec3::splat(1e-4);
                }
                t
            }
            Moving::Door { pivot, axis, open } => {
                let g = (w.gear * 3.0).clamp(0.0, 1.0);
                let mut t = Transform::from_translation(pivot.as_dvec3())
                    .with_rotation(Quat::from_axis_angle(axis, open * g));
                if w.gear < 0.01 {
                    t.scale = Vec3::splat(1e-4);
                }
                t
            }
            Moving::Speedbrake { pivot, axis, side } => {
                let a = side * 49.3f32.to_radians() * w.speedbrake.clamp(0.0, 1.0);
                Transform::from_translation(pivot.as_dvec3())
                    .with_rotation(Quat::from_axis_angle(axis, a))
            }
            Moving::Chute { pivot } => {
                let c = w.chute.clamp(0.0, 1.0);
                let mut t = Transform::from_translation(pivot.as_dvec3())
                    .with_rotation(Quat::from_rotation_x(-0.05));
                t.scale = if w.chute_gone || c < 0.02 {
                    Vec3::splat(1e-4)
                } else {
                    // The canopy fills from a streamer.
                    let k = c.powf(1.6);
                    Vec3::new(0.15 + 0.85 * k, 0.35 + 0.65 * c, 0.15 + 0.85 * k)
                };
                t
            }
        };
        if *tf != want {
            *tf = want;
        }
    }
}

// ---------------------------------------------------------------- the shock layer

/// The belly's outline seen from below (x out, metres back from the nose), right half from
/// the nose round the wing to the body flap's middle.
const BELLY: [(f32, f32); 13] = [
    (0.0, 0.25),
    (0.95, 0.8),
    (1.7, 2.1),
    (2.35, 4.6),
    (2.65, 9.0),
    (2.75, 10.6),
    (5.0, 22.6),
    (TIP_X, 29.5),
    (TIP_X, 31.9),
    (5.0, 33.1),
    (2.9, 33.4),
    (3.0, 36.1),
    (0.0, 36.1),
];

/// How far under the orbiter's middle the belly is at `(x, s)`.
fn belly_z(x: f32, s: f32) -> f32 {
    if x < 2.65 {
        curve(&ST, &ZB, s.min(BASE_S))
    } else {
        wing_z(x) - 0.5 * wing_thick(x)
    }
}

/// A glowing pillow of shocked air under the belly and round the nose and the wings'
/// leading edges, `stand` m off the skin, the outline grown by `grow` m; its opacity
/// `alpha` in the middle, fading to its rim and aft.
fn shock_pillow(stand: f32, grow: f32, alpha: f32) -> Mesh {
    let mut outline: Vec<(f32, f32)> = BELLY.to_vec();
    let left: Vec<(f32, f32)> = BELLY
        .iter()
        .rev()
        .skip(1)
        .take(BELLY.len() - 2)
        .map(|&(x, s)| (-x, s))
        .collect();
    outline.extend(left);
    let centre = (0.0f32, 22.0f32);
    let rings = 5;
    let rows: Vec<Vec<Vec3>> = (0..=rings)
        .map(|k| {
            let f = k as f32 / rings as f32;
            outline
                .iter()
                .map(|&(x, s)| {
                    let (dx, ds) = (x - centre.0, s - centre.1);
                    let len = (dx * dx + ds * ds).sqrt().max(1e-3);
                    // Closed to the middle: an open centre showed the dark belly through
                    // it as an orbiter-shaped hole in the glow.
                    let shrink = 1.0 - f;
                    let (x2, s2) = (
                        centre.0 + dx * shrink + dx / len * grow * (1.0 - f),
                        centre.1 + ds * shrink + ds / len * grow * (1.0 - f),
                    );
                    // The rim rises round the leading edges; the middle sags off the skin.
                    let z = belly_z(x2.abs(), s2) - stand * (0.35 + 0.65 * (f * PI * 0.5).sin());
                    let rim_up = (1.0 - f).powi(2) * 0.6 * stand;
                    Vec3::new(x2, y_at(s2), z + rim_up)
                })
                .collect()
        })
        .collect();
    let mut m = grid(&rows, true, false, |i, j| Vec2::new(j as f32, i as f32));
    orient(&mut m, |_| Vec3::NEG_Z);
    toolkit::tint(&mut m, |p, _| {
        let s = HALF - p.y;
        // Hottest at the nose cap and along the wings' leading edges, a fainter haze over
        // the rest of the belly, cooling aft.
        let fore = 1.0 - 0.6 * (s / 36.0).clamp(0.0, 1.0);
        let nose = 1.0 - (s / 9.0).clamp(0.0, 1.0);
        let edge = (p.x.abs() / TIP_X).clamp(0.0, 1.0).powf(1.5);
        Vec4::new(1.0, 1.0, 1.0, alpha * fore * (0.3 + 0.7 * nose.max(edge)))
    });
    m
}

/// A heat-shielded craft without its glow yet.
type Undressed = (
    With<engine_vehicles::HeatShield>,
    Without<crate::visual::PlasmaDressed>,
);

/// The orbiter's shock layer and wake, glowing with the heat on its belly: children of the
/// rocket's body like every other craft's (`engine_vehicles::visuals::plasma_visuals` lights
/// them), drawn in the orbiter's frame moved to where its part sits in the design.
pub fn dress_orbiter_plasma(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    q: Query<(Entity, &Rocket), Undressed>,
) {
    use crate::visual::{
        HOT_COLOR, SHEATH_COLOR, WAKE_COLOR, WAKE_CORE, WAKE_OUTER, glow_material, wake_mesh,
    };
    use engine_vehicles::visuals::{PlasmaVisual, PlasmaWake};
    for (e, rocket) in &q {
        let Some(orbiter) = rocket
            .design
            .parts
            .iter()
            .find(|p| p.catalog == "sts:orbiter")
        else {
            continue;
        };
        let at = Mat4::from_translation(orbiter.position);
        let hot = meshes.add(transformed(shock_pillow(0.45, 0.25, 0.14), at));
        let outer = meshes.add(transformed(shock_pillow(1.3, 0.9, 0.06), at));
        let wake = PlasmaWake {
            from: None,
            skin: Vec3::new(TIP_X, HALF, 3.2),
            radius: 7.0,
            length: 260.0,
        };
        let wake_hot = meshes.add(wake_mesh(&WAKE_CORE, 32, 24, 0.6));
        let wake_outer = meshes.add(wake_mesh(&WAKE_OUTER, 32, 24, 0.6));
        for (mesh, base, wake) in [
            (hot, glow_material(HOT_COLOR, 70_000.0), None),
            (outer, glow_material(SHEATH_COLOR, 30_000.0), None),
            (wake_hot, glow_material(HOT_COLOR, 90_000.0), Some(wake)),
            (wake_outer, glow_material(WAKE_COLOR, 40_000.0), Some(wake)),
        ] {
            let mut r = MeshRenderer::new(mesh, base).without_shadows();
            r.visible = false;
            commands.spawn((
                Transform::default(),
                r,
                PlasmaVisual {
                    base,
                    level: 0,
                    wake,
                },
                ChildOf(e),
            ));
        }
        commands.entity(e).insert(crate::visual::PlasmaDressed);
    }
}

// ---------------------------------------------------------------- the runway

/// A flat rectangle on the runway from `s0` to `s1` along it and `c0` to `c1` across, its
/// vertices on the ground (lifted a few centimetres), relative to `origin`.
fn mark(s0: f64, s1: f64, c0: f64, c1: f64, origin: DVec3) -> Mesh {
    let strip = cape::strip();
    let n = ((s1 - s0) / 20.0).ceil().max(1.0) as usize;
    let rows: Vec<Vec<Vec3>> = (0..=n)
        .map(|i| {
            let s = s0 + (s1 - s0) * i as f64 / n as f64;
            vec![
                (strip.point(s, c0, 0.05) - origin).as_vec3(),
                (strip.point(s, c1, 0.05) - origin).as_vec3(),
            ]
        })
        .collect();
    let mut m = grid(&rows, false, false, |i, j| Vec2::new(j as f32, i as f32));
    orient(&mut m, |_| Vec3::Y);
    m
}

/// A digit in strokes (seven segments), `h` tall and `w` wide, its foot at `s` (reading
/// from the approach), across from `c` to `c + w`; the runway's direction `dir` (+1 for a
/// number read landing on 15, −1 for 33).
fn digit(d: u8, s: f64, c: f64, h: f64, w: f64, dir: f64, origin: DVec3) -> Vec<Mesh> {
    let k = 1.6;
    // Segments: a top, b top right, c bottom right, d bottom, e bottom left, f top left, g
    // middle (reading the digit from the approach end).
    let on = match d {
        0 => "abcdef",
        1 => "bc",
        2 => "abged",
        3 => "abgcd",
        4 => "fgbc",
        5 => "afgcd",
        6 => "afgedc",
        7 => "abc",
        8 => "abcdefg",
        _ => "abcdfg",
    };
    let mut out = Vec::new();
    // In reading coordinates: u across (left to right), v up the digit (away from the
    // reader): converted to runway s, c.
    let rect = |u0: f64, u1: f64, v0: f64, v1: f64| {
        let (s0, s1) = (s + dir * v0, s + dir * v1);
        let (c0, c1) = (c + dir * u0, c + dir * u1);
        mark(s0.min(s1), s0.max(s1), c0.min(c1), c0.max(c1), origin)
    };
    for seg in on.chars() {
        out.push(match seg {
            'a' => rect(0.0, w, h - k, h),
            'b' => rect(w - k, w, 0.5 * h, h),
            'c' => rect(w - k, w, 0.0, 0.5 * h),
            'd' => rect(0.0, w, 0.0, k),
            'e' => rect(0.0, k, 0.0, 0.5 * h),
            'f' => rect(0.0, k, 0.5 * h, h),
            _ => rect(0.0, w, 0.5 * h - 0.5 * k, 0.5 * h + 0.5 * k),
        });
    }
    out
}

fn runway_markings(origin: DVec3) -> Mesh {
    let s = cape::strip();
    let len = s.length;
    let ft = 0.3048;
    let half = cape::RUNWAY_HALF_W;
    let mut parts = Vec::new();
    for (from, dir) in [(0.0f64, 1.0f64), (len, -1.0)] {
        let at = |d: f64| from + dir * d;
        let span = |d0: f64, d1: f64| (at(d0).min(at(d1)), at(d0).max(at(d1)));
        // Threshold bars: eight either side of the centre line.
        for k in 0..8 {
            let c = 3.0 + k as f64 * 4.9;
            let (a, b) = span(6.0, 6.0 + 150.0 * ft);
            parts.push(mark(a, b, c, c + 1.75, origin));
            parts.push(mark(a, b, -c - 1.75, -c, origin));
        }
        // The designation: 15 landing south-east, 33 the other way.
        let (d1, d2) = if dir > 0.0 { (1u8, 5u8) } else { (3, 3) };
        let foot = at(150.0 * ft + 12.0 + 6.0);
        let h = 60.0 * ft;
        let w = 20.0 * ft;
        for (i, d) in [d1, d2].into_iter().enumerate() {
            let c = if i == 0 { -w - 2.0 } else { 2.0 };
            parts.extend(digit(d, foot, c, h, w, dir, origin));
        }
        // Touchdown zone bars and the aiming point.
        for (d, n) in [
            (500.0, 3),
            (1500.0, 3),
            (2000.0, 2),
            (2500.0, 2),
            (3000.0, 1),
        ] {
            let (a, b) = span(d * ft, (d + 75.0) * ft);
            for k in 0..n {
                let c = 11.0 + k as f64 * 3.3;
                parts.push(mark(a, b, c, c + 1.8, origin));
                parts.push(mark(a, b, -c - 1.8, -c, origin));
            }
        }
        let (a, b) = span(1000.0 * ft, 1150.0 * ft);
        parts.push(mark(a, b, 11.0, 20.1, origin));
        parts.push(mark(a, b, -20.1, -11.0, origin));
    }
    // The centre line: 120 ft stripes, 80 ft gaps, between the designations.
    let mut d = 150.0 * ft + 12.0 + 6.0 + 60.0 * ft + 12.0;
    while d + 120.0 * ft < len - (150.0 * ft + 12.0 + 6.0 + 60.0 * ft + 12.0) {
        parts.push(mark(d, d + 120.0 * ft, -0.46, 0.46, origin));
        d += 200.0 * ft;
    }
    // The side stripes.
    parts.push(mark(0.0, len, half - 1.8, half - 0.9, origin));
    parts.push(mark(0.0, len, -half + 0.9, -half + 1.8, origin));
    merged(parts)
}

/// The runway's pieces near the ground: markings, lights, boards, PAPIs, the apron and the
/// mate-demate device, each a mesh relative to its own origin.
fn runway_pieces() -> Vec<(DVec3, Mat, Mesh)> {
    let s = cape::strip();
    let len = s.length;
    let half = cape::RUNWAY_HALF_W;
    let mid = s.point(0.5 * len, 0.0, 0.0);
    let mut out = vec![(mid, Mat::Satin(0xeceae2), runway_markings(mid))];
    // Edge lights every 200 ft and the threshold lights.
    let mut lights = Vec::new();
    let mut d = 0.0;
    while d <= len {
        for c in [-half - 3.0, half + 3.0] {
            let p = (s.point(d, c, 0.0) - mid).as_vec3();
            lights.push(rod(p, p + Vec3::Y * 0.4, 0.07, 6));
            lights.push(rbox(p + Vec3::Y * 0.45, Vec3::new(0.1, 0.06, 0.1), 0.02));
        }
        d += 61.0;
    }
    for e in [-8.0f64, len + 8.0] {
        let mut c = -half;
        while c <= half {
            let p = (s.point(e, c, 0.0) - mid).as_vec3();
            lights.push(rbox(p + Vec3::Y * 0.2, Vec3::new(0.18, 0.2, 0.18), 0.03));
            c += 3.0;
        }
    }
    out.push((mid, Mat::Satin(0xc9a53a), merged(lights)));
    // The distance-remaining boards, black with white numbers, every 1 000 ft on both sides.
    let mut boards = Vec::new();
    let mut faces = Vec::new();
    for k in 1..15 {
        let d = k as f64 * 304.8;
        for c in [-half - 25.0, half + 25.0] {
            let p = (s.point(d, c, 0.0) - mid).as_vec3();
            let along = s.along.as_vec3();
            let q = Quat::from_rotation_arc(Vec3::Z, Vec3::new(along.x, 0.0, along.z).normalize());
            boards.push(rbox_rot(
                p + Vec3::Y * 1.4,
                Vec3::new(1.3, 0.75, 0.12),
                0.04,
                q,
            ));
            boards.push(rod(
                p + Vec3::X * 0.8,
                p + Vec3::X * 0.8 + Vec3::Y * 0.7,
                0.06,
                6,
            ));
            boards.push(rod(
                p - Vec3::X * 0.8,
                p - Vec3::X * 0.8 + Vec3::Y * 0.7,
                0.06,
                6,
            ));
            for side in [1.0f32, -1.0] {
                faces.push(placed(
                    quad(
                        Vec3::new(0.0, 0.0, side * 0.125),
                        Vec3::Z * side,
                        Vec3::X,
                        Vec2::new(0.25, 0.45),
                    ),
                    q,
                    p + Vec3::Y * 1.4,
                ));
            }
        }
    }
    out.push((mid, Mat::Satin(0x141414), merged(boards)));
    out.push((mid, Mat::Satin(0xf0f0f0), merged(faces)));
    // The PAPIs for the outer glide slope, 6 500 and 7 500 ft short of the threshold, left
    // of the approach, and the ball-bar light 1 500 ft down the runway.
    let mut red = Vec::new();
    let mut white = Vec::new();
    for (d, k0) in [(-6_500.0 * 0.3048, 0), (-7_500.0 * 0.3048, 2)] {
        for k in 0..4 {
            let p = (s.point(d, -half - 15.0 - 9.0 * k as f64, 0.0) - mid).as_vec3();
            let lamp = rbox(p + Vec3::Y * 0.6, Vec3::new(0.7, 0.35, 0.5), 0.05);
            if k < k0 || (k0 == 0 && k >= 2) {
                red.push(lamp);
            } else {
                white.push(lamp);
            }
        }
    }
    for k in 0..6 {
        let p = (s.point(1_500.0 * 0.3048, -half - 12.0 - 3.0 * k as f64, 0.0) - mid).as_vec3();
        white.push(rbox(p + Vec3::Y * 0.4, Vec3::new(0.35, 0.25, 0.35), 0.04));
    }
    out.push((mid, Mat::Glow(0xff2a1c), merged(red)));
    out.push((mid, Mat::Glow(0xfff4e0), merged(white)));
    // The apron off the runway's south-east end, the tow-way, and the mate-demate device:
    // a steel gantry 32 m tall that lifted the orbiter onto its carrier aircraft.
    let apron_at = s.point(len - 420.0, -half - 260.0, 0.0);
    let mut apron = vec![mark(
        len - 560.0,
        len - 280.0,
        -half - 330.0,
        -half - 160.0,
        apron_at,
    )];
    apron.push(mark(
        len - 470.0,
        len - 400.0,
        -half - 160.0,
        -half,
        apron_at,
    ));
    out.push((apron_at, Mat::Satin(0x9b988f), merged(apron)));
    let mdd_at = s.point(len - 430.0, -half - 300.0, 0.0);
    let mut steel = Vec::new();
    let g = mdd_at;
    let local = |c: DVec3| (c - g).as_vec3();
    for (dx, dz) in [
        (-14.0f64, -12.0f64),
        (14.0, -12.0),
        (-14.0, 12.0),
        (14.0, 12.0),
    ] {
        let base = s.point(len - 430.0 + dz, -half - 300.0 + dx, 0.0);
        let b = local(base);
        steel.push(rbox(b + Vec3::Y * 16.0, Vec3::new(1.2, 16.0, 1.2), 0.1));
    }
    for y in [10.0f32, 20.0, 31.0] {
        steel.push(rbox(Vec3::Y * y, Vec3::new(15.5, 0.8, 1.0), 0.1));
        steel.push(rbox(Vec3::Y * y, Vec3::new(1.0, 0.8, 13.5), 0.1));
    }
    steel.push(rbox(Vec3::Y * 31.8, Vec3::new(15.5, 0.6, 13.5), 0.1));
    out.push((g, Mat::Panels(0xd6d3cb), merged(steel)));
    out
}

/// The runway's pieces stand while the world turns with the Earth (the frame the ground
/// round the Cape is drawn in), and go when it stops.
pub fn runway_dressing(world: &mut World) {
    let earthbound = world.get_resource::<SpaceFrame>().is_some_and(|f| {
        f.rotating && (f.anchor == "Earth" || f.anchor.is_empty()) && f.origin_m == [0.0; 3]
    });
    let have: Vec<Entity> = {
        let mut q = world.query_filtered::<Entity, With<RunwayPiece>>();
        q.iter(world).collect()
    };
    if !earthbound {
        for e in have {
            world.despawn(e);
        }
        return;
    }
    if !have.is_empty()
        || !world.contains_resource::<Assets<Mesh>>()
        || !world.contains_resource::<Assets<StandardMaterial>>()
    {
        return;
    }
    for (i, (at, mat, mesh)) in runway_pieces().into_iter().enumerate() {
        let key = format!("sts/runway/{i}");
        if world.resource::<Assets<Mesh>>().by_key(&key).is_none() {
            world
                .resource_mut::<Assets<Mesh>>()
                .insert_keyed(&key, mesh);
        }
        let m = materials::ensure(world, mat);
        world.spawn((
            Transform::from_translation(at),
            MeshRenderer::new(MeshRef::Asset(key), MaterialRef::Asset(m)),
            RunwayPiece,
        ));
    }
    let _ = sts133::RUNWAY_M;
}

// ---------------------------------------------------------------- pad 39A

/// The towers of pad 39A (spawned while a Shuttle stands on the range's pad).
#[derive(Component)]
pub struct Pad39a;

/// The fixed service structure's middle, beside the stack's starboard booster (the stack's
/// own frame: tank axis at x = z = 0, orbiter on +z), its half width and its top deck.
const FSS_AT: Vec3 = Vec3::new(17.5, 0.0, 3.0);
const FSS_HALF: f32 = 5.35;
const FSS_TOP: f32 = 73.2;
/// The levels: every 20 ft, as the real tower's.
const FSS_LEVEL: f32 = 6.1;

/// The fixed service structure: the square lattice tower with its twelve levels, the
/// hammerhead crane and the lightning mast with its two catenary wires on top, the crew access
/// arm with the white room at the orbiter's hatch, the oxygen vent arm swung back from the
/// tank's nose, and the rotating service structure parked open on its hinge.
fn pad_39a_pieces() -> Vec<(Mat, Mesh)> {
    let t = FSS_AT;
    let s = FSS_HALF;
    let corners = [
        Vec3::new(-s, 0.0, -s),
        Vec3::new(s, 0.0, -s),
        Vec3::new(s, 0.0, s),
        Vec3::new(-s, 0.0, s),
    ];
    let mut steel = Vec::new();
    let mut grating = Vec::new();
    for c in corners {
        steel.push(rod(t + c, t + c + Vec3::Y * FSS_TOP, 0.45, 6));
        // The middle column of each face.
    }
    for k in 0..4 {
        let (a, b) = (corners[k], corners[(k + 1) % 4]);
        let mid = 0.5 * (a + b);
        steel.push(rod(t + mid, t + mid + Vec3::Y * FSS_TOP, 0.3, 6));
    }
    let mut y = 0.0;
    let mut level = 0;
    while y < FSS_TOP - 0.1 {
        let top = (y + FSS_LEVEL).min(FSS_TOP);
        for k in 0..4 {
            let (a, b) = (corners[k], corners[(k + 1) % 4]);
            let mid = 0.5 * (a + b);
            steel.push(rod(t + a + Vec3::Y * top, t + b + Vec3::Y * top, 0.24, 4));
            // K bracing on each half face, the halves mirrored.
            for (p, q) in [(a, mid), (mid, b)] {
                let (lo, hi) = if level % 2 == 0 { (p, q) } else { (q, p) };
                steel.push(rod(t + lo + Vec3::Y * y, t + hi + Vec3::Y * top, 0.13, 4));
            }
        }
        // Each level's deck grating, and its handrail on the stack's side.
        grating.push(rbox(
            t + Vec3::Y * (top - 0.15),
            Vec3::new(s - 0.2, 0.12, s - 0.2),
            0.02,
        ));
        grating.push(rod(
            t + Vec3::new(-s - 0.1, top + 1.1, -s),
            t + Vec3::new(-s - 0.1, top + 1.1, s),
            0.04,
            4,
        ));
        // The stairs and the lift shaft on the far side.
        steel.push(rod(
            t + Vec3::new(s + 1.4, y, -s + 1.0 + (level % 2) as f32 * 3.0),
            t + Vec3::new(s + 1.4, top, -s + 4.0 - (level % 2) as f32 * 3.0),
            0.2,
            4,
        ));
        y = top;
        level += 1;
    }
    // The lift shaft's cladding and the stair tower's posts.
    let mut cladding = vec![rbox(
        t + Vec3::new(-0.5 * s, 0.5 * FSS_TOP, 0.4 * s),
        Vec3::new(1.4, 0.5 * FSS_TOP, 1.4),
        0.05,
    )];
    for z in [-s, -s + 5.0] {
        steel.push(rod(
            t + Vec3::new(s + 2.6, 0.0, z),
            t + Vec3::new(s + 2.6, FSS_TOP, z),
            0.16,
            4,
        ));
    }
    // The hammerhead crane on top, its boom reaching over the stack, and the cab.
    let crane_y = FSS_TOP + 4.5;
    steel.push(rbox(
        t + Vec3::new(0.0, FSS_TOP + 2.2, 0.0),
        Vec3::new(2.0, 2.2, 2.0),
        0.05,
    ));
    let boom = [
        rbox(
            t + Vec3::new(-6.0, crane_y, 0.0),
            Vec3::new(14.0, 0.9, 1.0),
            0.05,
        ),
        rbox(
            t + Vec3::new(7.5, crane_y - 0.2, 0.0),
            Vec3::new(1.6, 1.4, 1.8),
            0.1,
        ),
    ];
    cladding.extend(boom);
    // The lightning mast: an 80 ft fibreglass pole on the crane, and the catenary wire run
    // from its tip down to anchors far out on either side.
    let mast_foot = t + Vec3::Y * (crane_y + 0.9);
    let mast_top = mast_foot + Vec3::Y * 24.4;
    let mut mast = vec![
        rod(mast_foot, mast_top, 0.45, 10),
        rod(mast_top, mast_top + Vec3::Y * 1.2, 0.12, 6),
    ];
    let mut wire = Vec::new();
    for dir in [Vec3::new(-0.35, 0.0, 1.0), Vec3::new(0.35, 0.0, -1.0)] {
        let far = t + dir.normalize() * 330.0;
        // A sagging wire: a catenary drawn as a few straight runs.
        let n = 12;
        let mut last = mast_top;
        for i in 1..=n {
            let u = i as f32 / n as f32;
            let sag = 18.0 * 4.0 * u * (1.0 - u);
            let p = mast_top.lerp(far, u) - Vec3::Y * sag;
            wire.push(rod(last, p, 0.09, 4));
            last = p;
        }
        mast.push(rbox(far + Vec3::Y * 1.0, Vec3::new(1.0, 1.0, 1.0), 0.1));
    }
    // The crew access arm at the hatch's level, the white room at its end against the
    // orbiter's side.
    let hatch_y = rocket_range::shuttle::at::ORBITER_Y + HALF - 7.4;
    let orb_z = rocket_range::shuttle::at::ORBITER_Z + 0.6;
    let arm_from = t + Vec3::new(-s, hatch_y, orb_z - t.z);
    let room = Vec3::new(3.0 + 1.6, hatch_y + 0.3, orb_z);
    let mut arm = vec![rbox(
        0.5 * (arm_from + room) + Vec3::Y * -0.2,
        Vec3::new(0.5 * (arm_from.x - room.x), 1.3, 1.1),
        0.05,
    )];
    for z in [-1.15f32, 1.15] {
        for yy in [-1.5f32, 1.1] {
            steel.push(rod(
                arm_from + Vec3::new(0.0, yy, z),
                room + Vec3::new(1.6, yy, z),
                0.1,
                4,
            ));
        }
    }
    let white_room = rbox(room, Vec3::new(1.6, 1.9, 1.7), 0.15);
    arm.push(white_room.clone());
    // The oxygen vent arm, swung back along the tower's face from the tank's nose, with the
    // "beanie cap" hood at its end.
    let et_top = 2.9 + sts::ET_LENGTH_M;
    let vent_y = et_top + 1.5;
    let pivot = t + Vec3::new(-s, vent_y, -s + 0.5);
    let swung = pivot + Vec3::new(-2.5, 0.0, -14.0);
    steel.push(rod(pivot, swung, 0.35, 6));
    steel.push(rod(pivot + Vec3::Y * 1.6, swung + Vec3::Y * 0.3, 0.15, 4));
    let mut hood = revolve(
        &[(-1.6, 2.0), (0.4, 2.0), (1.2, 1.5), (1.6, 0.4), (1.7, 0.0)],
        24,
        0.0,
        60.0,
    );
    hood = transformed(hood, Mat4::from_translation(swung - Vec3::Y * 1.2));
    arm.push(hood);
    // The rotating service structure, parked open: hinged at the tower's corner and swung
    // round away from the stack, standing on its column and the hinge's pivot post.
    let hinge = t + Vec3::new(-s, 0.0, -s);
    let yaw = Quat::from_rotation_y(-0.35);
    let rss_len = 31.0;
    let rss_deep = 12.0;
    let rss_lo = 18.0;
    let rss_hi = 62.0;
    let along = yaw * Vec3::new(0.0, 0.0, -1.0);
    let across = yaw * Vec3::new(-1.0, 0.0, 0.0);
    let centre = hinge
        + along * (0.5 * rss_len + 1.5)
        + across * (0.5 * rss_deep)
        + Vec3::Y * (0.5 * (rss_lo + rss_hi));
    let rss_body = rbox_rot(
        centre,
        Vec3::new(0.5 * rss_deep, 0.5 * (rss_hi - rss_lo), 0.5 * rss_len),
        0.1,
        yaw,
    );
    let mut rss = vec![rss_body];
    // The payload changeout room's seal face and its doors, darker, on the stack's side.
    let mut doors = vec![rbox_rot(
        centre - across * (0.5 * rss_deep + 0.05) + Vec3::Y * 4.0,
        Vec3::new(0.08, 0.5 * (rss_hi - rss_lo) - 8.0, 0.5 * rss_len - 3.0),
        0.02,
        yaw,
    )];
    // Its bands of floors on the outside.
    for k in 1..7 {
        let yy = rss_lo + k as f32 * (rss_hi - rss_lo) / 7.0;
        doors.push(rbox_rot(
            hinge + along * (0.5 * rss_len + 1.5) + across * (rss_deep + 0.06) + Vec3::Y * yy,
            Vec3::new(0.06, 0.18, 0.5 * rss_len),
            0.01,
            yaw,
        ));
    }
    // The column under its far end, the truck it rolls on and the hinge's post.
    let far_end = hinge + along * (rss_len + 1.0) + across * (0.5 * rss_deep);
    for dz in [-0.4f32, 0.4] {
        steel.push(rod(
            far_end + across * (dz * rss_deep),
            far_end + across * (dz * rss_deep) + Vec3::Y * rss_lo,
            0.7,
            6,
        ));
    }
    steel.push(rod(
        far_end - across * (0.4 * rss_deep) + Vec3::Y * (0.5 * rss_lo),
        far_end + across * (0.4 * rss_deep) + Vec3::Y * (0.5 * rss_lo),
        0.35,
        4,
    ));
    rss.push(rbox(far_end + Vec3::Y * 0.6, Vec3::new(3.0, 0.6, 3.0), 0.1));
    steel.push(rod(hinge, hinge + Vec3::Y * rss_hi, 0.9, 8));
    // The rail it rolls round on, an arc in the concrete.
    let mut rail = Vec::new();
    for i in 0..24 {
        let a0 = -0.35 + i as f32 * 0.08;
        let a1 = a0 + 0.08;
        let p = |a: f32| hinge + Quat::from_rotation_y(-a) * Vec3::new(0.0, 0.08, -(rss_len + 1.0));
        rail.push(rod(p(a0), p(a1), 0.15, 4));
    }
    let _ = &mut rss;
    vec![
        (Mat::Satin(0x7b776f), merged(steel)),
        (Mat::Satin(0x5f5c57), merged(grating)),
        (Mat::Panels(0xb9b6ae), merged(cladding)),
        (Mat::Satin(0xe9e5d8), merged(mast)),
        (Mat::Gunmetal, merged(wire)),
        (Mat::Panels(0xdcdad3), merged(arm)),
        (Mat::Panels(0xd2d0c9), merged(rss)),
        (Mat::Satin(0x8e8b84), merged(doors)),
        (Mat::Gunmetal, merged(rail)),
    ]
}

/// The 39A towers stand while a Shuttle is on the range's pad (not on landing day, whose
/// world is the Cape's, round the runway).
pub fn pad_39a(world: &mut World) {
    let on_pad = {
        let mut q = world.query::<(&rocket_range::shuttle::ShuttleFlight, &Transform)>();
        q.iter(world)
            .any(|(_, tf)| tf.translation.length() < 200_000.0)
    };
    let have: Vec<Entity> = {
        let mut q = world.query_filtered::<Entity, With<Pad39a>>();
        q.iter(world).collect()
    };
    if !on_pad {
        for e in have {
            world.despawn(e);
        }
        return;
    }
    if !have.is_empty()
        || !world.contains_resource::<Assets<Mesh>>()
        || !world.contains_resource::<Assets<StandardMaterial>>()
    {
        return;
    }
    let root = world
        .spawn((Transform::default(), Name::new("Pad 39A"), Pad39a))
        .id();
    for (i, (mat, mesh)) in pad_39a_pieces().into_iter().enumerate() {
        let key = format!("sts/pad39a/{i}");
        if world.resource::<Assets<Mesh>>().by_key(&key).is_none() {
            world
                .resource_mut::<Assets<Mesh>>()
                .insert_keyed(&key, mesh);
        }
        let m = materials::ensure(world, mat);
        world.spawn((
            Transform::default(),
            MeshRenderer::new(MeshRef::Asset(key), MaterialRef::Asset(m)),
            ChildOf(root),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fuselage_is_as_wide_and_tall_as_discoverys() {
        // 5.3 m across the payload bay, about 5.7 m from belly to the flight deck's roof.
        let w = skin(18.0, FRAC_PI_2).x - skin(18.0, 1.5 * PI).x;
        assert!((w - 5.3).abs() < 0.05, "{w}");
        let h = skin(7.4, PI).z - skin(7.4, 0.0).z;
        assert!((h - 5.66).abs() < 0.1, "{h}");
        // The wing spans 23.79 m.
        assert!((2.0 * TIP_X - 23.79).abs() < 0.01);
    }
}
