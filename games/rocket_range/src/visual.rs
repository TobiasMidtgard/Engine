//! How the range's rockets look: every part drawn from its size in the design (tanks with
//! painted bands, bells, capsules, fins), as a mesh on the part's own entity, so a dropped
//! stage takes its looks with it. The vehicle creator's detailed meshes replace these once
//! they land (they attach to the same `RocketPart` entities). A capsule flying alone gets
//! its re-entry plasma (the shock layer over its heat shield and the glowing wake, lit by
//! the vehicles module's `plasma_visuals` from the shield's heat flux), and every open
//! parachute its canopies on their risers.

use engine::prelude::*;
use engine::render::material::AlphaMode;
use engine::render::mesh::{Mesh, Vertex, cylinder};
use engine_vehicles::HeatShield;
use engine_vehicles::rocket::{PartKind, PartSpec, Rocket, RocketPart};
use engine_vehicles::visuals::{PlasmaVisual, PlasmaWake};

/// The parts' paint.
fn material(kind: PartKind) -> StandardMaterial {
    match kind {
        PartKind::Engine | PartKind::Booster => StandardMaterial::hex(0x34302c)
            .with_metallic(0.85)
            .with_roughness(0.38),
        PartKind::Command | PartKind::Probe => StandardMaterial::hex(0xc9ccd0)
            .with_metallic(0.7)
            .with_roughness(0.3),
        PartKind::HeatShield => StandardMaterial::hex(0x5b4630).with_roughness(0.8),
        PartKind::Fin => StandardMaterial::hex(0x1e2024).with_roughness(0.55),
        PartKind::Parachute => StandardMaterial::hex(0xd8a040).with_roughness(0.7),
        PartKind::Decoupler | PartKind::RadialDecoupler | PartKind::Structure => {
            StandardMaterial::hex(0xffffff).with_roughness(0.55)
        }
        _ => StandardMaterial::hex(0xffffff).with_roughness(0.42),
    }
}

const WHITE: Vec4 = Vec4::new(0.92, 0.91, 0.88, 1.0);
const DARK: Vec4 = Vec4::new(0.07, 0.075, 0.08, 1.0);
const STEEL: Vec4 = Vec4::new(0.55, 0.56, 0.58, 1.0);

/// A frustum from `y0` to `y1` (part-local), radius `r0` → `r1`, painted `color`.
fn band(r0: f32, r1: f32, y0: f32, y1: f32, color: Vec4) -> Mesh {
    let h = (y1 - y0).max(1e-3);
    let mut m = cylinder(r0.max(0.0), r1.max(0.0), h, 48).with_vertex_color(color);
    m.transform(&Mat4::from_translation(Vec3::new(
        0.0,
        0.5 * (y0 + y1),
        0.0,
    )));
    m
}

/// A part's mesh in its own frame (its center at the origin, +Y toward the nose).
pub fn part_mesh(p: &PartSpec) -> Option<Mesh> {
    let (rb, rt, l) = (p.radius_m, p.top_radius(), p.length_m);
    if l <= 0.0 {
        return None;
    }
    let (lo, hi) = (-0.5 * l, 0.5 * l);
    let r_at = |y: f32| rb + (rt - rb) * ((y - lo) / l);
    let mut m = Mesh::default();
    match p.kind {
        PartKind::Tank => {
            // White with a dark roll band near each end and a thin seam line: what tells one
            // stage from the next at a glance and shows the roll in flight.
            let b = (0.06 * l).min(1.2);
            m.merge(&band(r_at(lo), r_at(lo + b), lo, lo + b, DARK));
            m.merge(&band(r_at(lo + b), r_at(hi - b), lo + b, hi - b, WHITE));
            m.merge(&band(r_at(hi - b), r_at(hi), hi - b, hi, DARK));
            if l > 8.0 {
                // A row of dark panels on one side (a quarter turn wide) for roll.
                let mut strip = band(
                    r_at(0.0) * 1.003,
                    r_at(0.0) * 1.003,
                    -0.2 * l,
                    0.2 * l,
                    DARK,
                );
                strip.indices = strip
                    .indices
                    .chunks(3)
                    .filter(|t| {
                        let v = strip.vertices[t[0] as usize].position;
                        v[1].abs() < 0.2 * l + 1e-3 && v[0] > 0.0 && v[2] > 0.0
                    })
                    .flatten()
                    .copied()
                    .collect();
                m.merge(&strip);
            }
        }
        PartKind::Engine => {
            // A bell from the throat (top) to the exit (bottom), with a dark turbopump block
            // above it.
            let exit = p.engine.as_ref().map_or(rb, |e| e.nozzle_radius_m.max(0.2));
            let throat = (exit * 0.28).max(0.08);
            let n = 8;
            for k in 0..n {
                let (t0, t1) = (k as f32 / n as f32, (k + 1) as f32 / n as f32);
                let y = |t: f32| hi - 0.25 * l - t * 0.75 * l;
                let r = |t: f32| throat + (exit - throat) * t.powf(0.6);
                m.merge(&band(r(t1), r(t0), y(t1), y(t0), STEEL));
            }
            m.merge(&band(throat * 1.6, throat * 1.4, hi - 0.25 * l, hi, DARK));
        }
        PartKind::Fin => {
            // A flat swept plate standing out along +X from the body.
            let span = rb.max(1.0);
            let t = (0.02 * l).max(0.05);
            let v = |x: f32, y: f32, z: f32, n: Vec3| {
                engine::render::mesh::Vertex::new(Vec3::new(x, y, z), n, Vec2::ZERO)
                    .with_color(DARK)
            };
            for side in [1.0f32, -1.0] {
                let n = Vec3::new(0.0, 0.0, side);
                let base = m.vertices.len() as u32;
                m.vertices.extend([
                    v(0.0, lo, side * t, n),
                    v(span, lo, side * t, n),
                    v(span, lo + 0.35 * l, side * t, n),
                    v(0.0, hi, side * t, n),
                ]);
                let q = if side > 0.0 {
                    [0, 1, 2, 0, 2, 3]
                } else {
                    [0, 2, 1, 0, 3, 2]
                };
                m.indices.extend(q.iter().map(|i| base + i));
            }
        }
        PartKind::Command | PartKind::Probe => {
            m.merge(&band(rb, rt.max(0.15 * rb), lo, hi, Vec4::ONE));
        }
        PartKind::HeatShield => {
            m.merge(&band(rb, rb, lo, hi, Vec4::ONE));
        }
        PartKind::Decoupler | PartKind::RadialDecoupler | PartKind::Structure => {
            m.merge(&band(rb, rt, lo, hi, Vec4::new(0.8, 0.8, 0.78, 1.0)));
            // A dark ring where it splits.
            let r = r_at(0.0) * 1.004;
            m.merge(&band(r, r, -0.04 * l.max(1.0), 0.04 * l.max(1.0), DARK));
        }
        PartKind::Legs | PartKind::LaunchClamp => return None,
        _ => {
            m.merge(&band(rb, rt, lo, hi, WHITE));
        }
    }
    Some(m)
}

/// Draw every rocket part that has no look yet.
pub fn dress_parts(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    rockets: Query<&Rocket>,
    parts: Query<(Entity, &RocketPart, &ChildOf), Without<MeshRenderer>>,
) {
    for (e, part, parent) in &parts {
        let Ok(rocket) = rockets.get(parent.parent()) else {
            continue;
        };
        let Some(spec) = rocket.design.parts.iter().find(|p| p.part == part.index) else {
            continue;
        };
        // A part from the vehicle creator has the creator's own model hung on it.
        let Some(mesh) = part_mesh(spec).filter(|_| spec.catalog.is_empty()) else {
            // Nothing to draw: mark it so it isn't looked at again.
            commands.entity(e).try_insert(
                MeshRenderer::new(
                    Shape::Sphere {
                        radius: 0.0,
                        segments: 3,
                    },
                    material(spec.kind),
                )
                .without_shadows(),
            );
            continue;
        };
        // (try: the film despawns a scene's rockets between shots, parts and all.)
        commands
            .entity(e)
            .try_insert(MeshRenderer::new(meshes.add(mesh), material(spec.kind)));
    }
}

// ---------------------------------------------------------------- re-entry plasma

/// The hottest gas, nearest the shield and in the wake's core: orange-white. Farther out
/// the air glows orange-pink (Apollo's crews saw orange, then a pale pink-violet wake).
pub(crate) const HOT_COLOR: [f32; 3] = [1.0, 0.68, 0.42];
pub(crate) const SHEATH_COLOR: [f32; 3] = [1.0, 0.5, 0.45];
pub(crate) const WAKE_COLOR: [f32; 3] = [0.92, 0.45, 0.62];
/// Shock-layer shells over the heat shield, inside out: standoff from its face (m) and
/// opacity at its centre.
const SHEATH_HOT: [(f32, f32); 3] = [(0.08, 0.16), (0.2, 0.13), (0.36, 0.1)];
const SHEATH_OUTER: [(f32, f32); 3] = [(0.55, 0.07), (0.8, 0.05), (1.1, 0.035)];
/// Wake shells: (radius where it leaves, radius at its end, opacity, cooling rate), in units
/// of the wake's radius and length.
pub(crate) const WAKE_OUTER: [(f32, f32, f32, f32); 4] = [
    (1.0, 2.4, 0.03, 1.8),
    (0.85, 2.0, 0.035, 2.1),
    (0.7, 1.6, 0.04, 2.4),
    (0.55, 1.3, 0.045, 2.8),
];
pub(crate) const WAKE_CORE: [(f32, f32, f32, f32); 4] = [
    (0.45, 1.0, 0.05, 3.2),
    (0.35, 0.8, 0.06, 3.8),
    (0.25, 0.6, 0.07, 4.4),
    (0.15, 0.4, 0.09, 5.2),
];
/// Wake length at full glow, m (the capsule is 3.9 m across; the glowing trail behind an
/// Apollo capsule ran for tens of its diameters).
const WAKE_LENGTH_M: f32 = 110.0;

/// Capsules not yet given their plasma.
type Undressed = (With<HeatShield>, Without<PlasmaDressed>);

/// A capsule given its plasma.
#[derive(Component)]
pub struct PlasmaDressed;

/// Glowing gas: unlit, blended, both sides.
pub(crate) fn glow_material(color: [f32; 3], strength: f32) -> StandardMaterial {
    let mut m = StandardMaterial::color(0.0, 0.0, 0.0).with_emissive(color, strength);
    m.unlit = true;
    m.alpha_mode = AlphaMode::Blend;
    m.receives_wetness = false;
    m.double_sided = true;
    m
}

/// Shells of glowing air standing off a heat shield's face (`center` the middle of the
/// face, `down` the way it faces, `radius` its radius, `curvature` its face's radius of
/// curvature), wrapping round its shoulder and fading up the capsule's side.
fn sheath_mesh(
    center: Vec3,
    down: Vec3,
    radius: f32,
    curvature: f32,
    shells: &[(f32, f32)],
) -> Mesh {
    let rot = Quat::from_rotation_arc(Vec3::NEG_Y, down);
    let (rings, segs) = (10usize, 48usize);
    let mut out = Mesh::default();
    for &(standoff, opacity) in shells {
        let r_out = radius + 0.5 * standoff;
        // Radial profile: across the face (domed like the shield), then back up the side.
        let mut prof: Vec<(f32, f32, f32)> = Vec::new(); // (radius, height above face centre, alpha)
        for i in 0..=rings {
            let u = i as f32 / rings as f32;
            let rho = u * r_out;
            let sag = rho * rho / (2.0 * curvature.max(radius));
            prof.push((rho, sag - standoff, opacity * (1.0 - 0.35 * u * u)));
        }
        let rim = prof[rings].1;
        for i in 1..=4 {
            let u = i as f32 / 4.0;
            prof.push((
                r_out * (1.0 - 0.18 * u),
                rim + u * (0.9 + 2.0 * standoff),
                opacity * 0.65 * (1.0 - u).powi(2),
            ));
        }
        let mut vertices = Vec::new();
        for &(rho, h, a) in &prof {
            for j in 0..=segs {
                let phi = j as f32 / segs as f32 * std::f32::consts::TAU;
                let local = Vec3::new(rho * phi.cos(), h, rho * phi.sin());
                vertices.push(
                    Vertex::new(
                        center + rot * local,
                        down,
                        Vec2::new(j as f32 / segs as f32, 0.0),
                    )
                    .with_color(Vec4::new(1.0, 1.0, 1.0, a.clamp(0.0, 1.0))),
                );
            }
        }
        let mut indices = Vec::new();
        let w = (segs + 1) as u32;
        for i in 0..(prof.len() as u32 - 1) {
            for j in 0..segs as u32 {
                let (a, b) = (i * w + j, (i + 1) * w + j);
                indices.extend([a, b, a + 1, a + 1, b, b + 1]);
            }
        }
        out.merge(&Mesh::new(vertices, indices));
    }
    out
}

/// A unit re-entry wake along +Z (radius 1 where it leaves, length 1), a flat strip across
/// local X that `plasma_visuals` turns to face the camera. Across the strip each shell adds
/// the glow a column of hot gas of its radius shows side on, so the wake reads as one soft
/// volume; it fades in over its first few percent and out as each shell cools, streaked
/// along its length.
pub(crate) fn wake_mesh(
    shells: &[(f32, f32, f32, f32)],
    cols: usize,
    rows: usize,
    neck: f32,
) -> Mesh {
    let radius = |r0: f32, r1: f32, t: f32| r0 * neck + (r1 - r0 * neck) * t.powf(0.7);
    let half = |t: f32| {
        shells
            .iter()
            .map(|s| radius(s.0, s.1, t))
            .fold(0.0, f32::max)
            * 1.3
    };
    let mut vertices = Vec::new();
    for i in 0..=rows {
        let t = (i as f32 / rows as f32).powf(1.6);
        for j in 0..=cols {
            let x = (j as f32 / cols as f32 * 2.0 - 1.0) * half(t);
            let mut a = 0.0;
            for (k, &(r0, r1, a0, cooling)) in shells.iter().enumerate() {
                let phase = k as f32 * 1.9;
                let u = x / radius(r0, r1, t);
                let streaks = 0.6
                    + 0.22 * (9.0 * u + 7.0 * t + phase).sin()
                    + 0.18 * (23.0 * u - 13.0 * t + 2.0 * phase).sin();
                let edge = ((t / 0.03).clamp(0.0, 1.0)).powi(2);
                let glow = edge * (-cooling * t).exp() * (1.0 - t);
                a += 2.0 * a0 * 1.6 * glow * streaks * (-2.2 * u * u).exp();
            }
            vertices.push(
                Vertex::new(
                    Vec3::new(x, 0.0, t),
                    Vec3::Y,
                    Vec2::new(j as f32 / cols as f32, t),
                )
                .with_color(Vec4::new(1.0, 1.0, 1.0, a.min(1.0))),
            );
        }
    }
    let w = (cols + 1) as u32;
    let mut indices = Vec::new();
    for i in 0..rows as u32 {
        for j in 0..cols as u32 {
            let (a, b) = (i * w + j, (i + 1) * w + j);
            indices.extend([a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    Mesh::new(vertices, indices)
}

/// Give each capsule flying on its own (a heat shield and no engines left) its re-entry
/// plasma.
pub fn dress_plasma(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    q: Query<(Entity, &Rocket), Undressed>,
) {
    for (e, rocket) in &q {
        // The Shuttle's orbiter has its own shock layer under its belly (`shuttle_mesh`).
        if rocket
            .design
            .parts
            .iter()
            .any(|p| p.catalog == "sts:orbiter")
        {
            continue;
        }
        let parts: Vec<&PartSpec> = rocket
            .parts
            .iter()
            .map(|&i| &rocket.design.parts[i])
            .collect();
        // A capsule alone (a solid soft-landing motor in its base is still a capsule, and so is
        // an aeroshell with a lander's engines shut inside its backshell, as MSL's).
        let shut_in = parts
            .iter()
            .any(|p| p.kind == PartKind::Command && p.heat_shield.is_some());
        if !shut_in
            && parts.iter().any(|p| {
                p.engine
                    .as_ref()
                    .is_some_and(|e| e.propellant != engine_vehicles::rocket::Propellant::Solid)
            })
        {
            continue;
        }
        let Some(shield) =
            engine_vehicles::rocket::flight::shield_part(&rocket.design, &rocket.parts)
                .map(|i| &rocket.design.parts[i])
        else {
            continue;
        };
        let down = shield.rotation * Vec3::NEG_Y;
        let center = shield.position + down * (0.5 * shield.length_m);
        let curvature = shield.heat_shield.as_ref().map_or(4.7, |h| {
            h.nose_radius_m
                .max(engine_vehicles::rocket::shield::base_radius(shield))
        });
        let radius = engine_vehicles::rocket::shield::base_radius(shield);
        // The capsule's half extents about its body origin (its centre of mass).
        let mut skin = Vec3::splat(0.5);
        for p in &parts {
            let reach = p.position.abs() + Vec3::new(p.radius_m, 0.5 * p.length_m, p.radius_m);
            skin = skin.max(reach);
        }
        let wake = PlasmaWake {
            from: None,
            skin,
            radius: radius * 1.05,
            length: WAKE_LENGTH_M,
        };
        let sheath_hot = meshes.add(sheath_mesh(center, down, radius, curvature, &SHEATH_HOT));
        let sheath = meshes.add(sheath_mesh(center, down, radius, curvature, &SHEATH_OUTER));
        let wake_hot = meshes.add(wake_mesh(&WAKE_CORE, 32, 24, 0.6));
        let wake_outer = meshes.add(wake_mesh(&WAKE_OUTER, 32, 24, 0.6));
        for (mesh, base, wake) in [
            (sheath_hot, glow_material(HOT_COLOR, 70_000.0), None),
            (sheath, glow_material(SHEATH_COLOR, 30_000.0), None),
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
        commands.entity(e).insert(PlasmaDressed);
    }
}

/// Heat flux at the shield below which a capsule's air does not glow yet, W/m²: Apollo's
/// crews saw the glow build a minute or so past the entry interface, near 90 km, where the
/// shield takes about 0.2 MW/m² (the vehicles' plasma starts at 15 kW/m², right for a
/// spaceplane's sharp nose, and lit the capsule's air at the entry interface itself).
const CAPSULE_GLOW_FLUX: f32 = 1.0e5;

/// Keep a capsule's plasma dark until its air glows (runs after `plasma_visuals`).
pub fn capsule_glow_onset(
    shields: Query<&HeatShield, With<PlasmaDressed>>,
    mut q: Query<(&ChildOf, &mut PlasmaVisual, &mut MeshRenderer)>,
) {
    for (parent, mut plasma, mut r) in &mut q {
        let Ok(shield) = shields.get(parent.parent()) else {
            continue;
        };
        if shield.heat_flux_w_m2 < CAPSULE_GLOW_FLUX && (r.visible || plasma.level != 0) {
            r.visible = false;
            plasma.level = 0;
        }
    }
}

// ---------------------------------------------------------------- parachutes

/// Canopy paint: Apollo's ringsail canopies were rings of orange and white.
const ORANGE: Vec4 = Vec4::new(0.86, 0.33, 0.08, 1.0);
const CANOPY_WHITE: Vec4 = Vec4::new(0.93, 0.92, 0.89, 1.0);
const RISER: Vec4 = Vec4::new(0.75, 0.72, 0.64, 1.0);

/// One canopy of a parachute part's cluster.
#[derive(Component)]
pub struct Canopy {
    /// The parachute part's slot in the design.
    pub slot: usize,
    /// Which of the cluster's canopies, of how many.
    pub k: usize,
    pub n: usize,
}

/// The parachute parts whose canopies are drawn, per rocket.
#[derive(Component, Default)]
pub struct CanopiesDressed(pub Vec<usize>);

/// How many canopies a parachute part opens: three mains, a pair of drogues (Apollo's), one
/// for anything small.
fn canopy_count(area_m2: f32) -> usize {
    if area_m2 > 300.0 {
        3
    } else if area_m2 > 20.0 {
        2
    } else {
        1
    }
}

/// A parachute part's canopies: how many, how wide each, and how many diameters out on
/// their lines (mains ride farther out than drogues do).
pub fn canopy_size(area_m2: f32) -> (usize, f32, f32) {
    let n = canopy_count(area_m2);
    let d = (4.0 * area_m2 / n as f32 / std::f32::consts::PI).sqrt();
    (n, d, if n == 3 { 1.25 } else { 1.6 })
}

/// How far above its attach point a parachute part's open canopies reach, m.
pub fn canopy_reach(area_m2: f32) -> f32 {
    let (_, d, lines) = canopy_size(area_m2);
    (lines + 0.42) * d
}

/// [`canopy_reach`] for a part: MSL's single disk-gap-band canopy flies on its own lines.
pub fn part_canopy_reach(p: &PartSpec, area_m2: f32) -> f32 {
    if p.catalog == "msl:chute" {
        let d = (4.0 * area_m2 / std::f32::consts::PI).sqrt();
        (1.7 + 0.42) * d
    } else {
        canopy_reach(area_m2)
    }
}

/// A canopy `d` across with its risers, in its own frame: the risers meet at the origin
/// and the canopy's crown is up +Y, `lines` times its diameter away.
fn canopy_mesh(d: f32, lines: f32) -> Mesh {
    let r = 0.5 * d;
    let skirt_y = lines * d;
    let height = 0.42 * d;
    let mut m = Mesh::default();
    let rings = 12;
    // The inflated shape: a flattened dome, widest just above the skirt.
    let at = |u: f32| {
        // u: 0 at the skirt, 1 at the vent.
        let phi = u * std::f32::consts::FRAC_PI_2;
        (
            r * (0.93 + 0.07 * (1.0 - u)) * phi.cos().max(0.08),
            skirt_y + height * phi.sin(),
        )
    };
    for i in 0..rings {
        let (u0, u1) = (i as f32 / rings as f32, (i + 1) as f32 / rings as f32);
        let ((r0, y0), (r1, y1)) = (at(u0), at(u1));
        let color = if i % 2 == 0 { ORANGE } else { CANOPY_WHITE };
        m.merge(&band(r0, r1, y0, y1, color));
    }
    // Suspension lines from the skirt to the riser's join.
    let n_lines = 16;
    for j in 0..n_lines {
        let phi = j as f32 / n_lines as f32 * std::f32::consts::TAU;
        let top = Vec3::new(r * 0.93 * phi.cos(), skirt_y, r * 0.93 * phi.sin());
        let len = top.length();
        let mut line =
            cylinder(0.025 * d.max(1.0) / 10.0 + 0.02, 0.02, len, 4).with_vertex_color(RISER);
        line.transform(&Mat4::from_rotation_translation(
            Quat::from_rotation_arc(Vec3::Y, top / len),
            top * 0.5,
        ));
        m.merge(&line);
    }
    m
}

/// A disk-gap-band canopy `d` across (Mars landers' supersonic parachute: Viking's shape,
/// flown by every lander since), in its own frame as [`canopy_mesh`]: a shallow disk of
/// orange and white gores, an open gap, then a band below it, on 80 lines.
fn dgb_mesh(d: f32, lines: f32) -> Mesh {
    let r = 0.5 * d;
    let skirt = lines * d;
    let mut m = Mesh::default();
    let gores = 40usize;
    // (radius, height over the band's foot) from the band's foot to the vent.
    let band = [(0.86 * r, 0.0), (0.88 * r, 0.12 * d)];
    let gap = 0.045 * d;
    let disk: Vec<(f32, f32)> = (0..=8)
        .map(|k| {
            let u = k as f32 / 8.0;
            let phi = u * std::f32::consts::FRAC_PI_2 * 0.92;
            (
                r * phi.cos().max(0.07),
                0.12 * d + gap + 0.3 * d * phi.sin(),
            )
        })
        .collect();
    let mut panel = |p: &[(f32, f32)], color: &dyn Fn(usize, usize) -> Vec4| {
        for i in 0..p.len() - 1 {
            for g in 0..gores {
                let (a0, a1) = (
                    g as f32 / gores as f32 * std::f32::consts::TAU,
                    (g + 1) as f32 / gores as f32 * std::f32::consts::TAU,
                );
                let c = color(i, g);
                let v =
                    |(rr, y): (f32, f32), a: f32| Vec3::new(rr * a.cos(), skirt + y, rr * a.sin());
                let (p00, p01, p10, p11) =
                    (v(p[i], a0), v(p[i], a1), v(p[i + 1], a0), v(p[i + 1], a1));
                let n = (p01 - p00).cross(p10 - p00).normalize_or(Vec3::Y);
                let n = if n.dot(Vec3::new(p00.x, 0.0, p00.z)) < 0.0 && i > 0 {
                    -n
                } else {
                    n
                };
                let base = m.vertices.len() as u32;
                for q in [p00, p01, p11, p10] {
                    m.vertices.push(Vertex::new(q, n, Vec2::ZERO).with_color(c));
                }
                m.indices
                    .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
            }
        }
    };
    panel(&band, &|_, g| if g % 8 < 4 { CANOPY_WHITE } else { ORANGE });
    panel(&disk, &|i, g| {
        if (g / 2 + i / 3) % 2 == 0 {
            ORANGE
        } else {
            CANOPY_WHITE
        }
    });
    let n_lines = 40;
    for j in 0..n_lines {
        let phi = j as f32 / n_lines as f32 * std::f32::consts::TAU;
        let top = Vec3::new(0.86 * r * phi.cos(), skirt, 0.86 * r * phi.sin());
        let len = top.length();
        let mut line = cylinder(0.03, 0.02, len, 4).with_vertex_color(RISER);
        line.transform(&Mat4::from_rotation_translation(
            Quat::from_rotation_arc(Vec3::Y, top / len),
            top * 0.5,
        ));
        m.merge(&line);
    }
    m
}

/// Draw the canopies of every parachute that opens, once.
pub fn dress_canopies(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut q: Query<(Entity, &Rocket, Option<&mut CanopiesDressed>)>,
) {
    for (e, rocket, dressed) in &mut q {
        let opening: Vec<usize> = rocket
            .parts
            .iter()
            .copied()
            .filter(|&i| rocket.design.parts[i].parachute.is_some() && rocket.chutes[i].open > 0.0)
            .filter(|i| dressed.as_ref().is_none_or(|d| !d.0.contains(i)))
            .collect();
        if opening.is_empty() {
            continue;
        }
        for &slot in &opening {
            let c = rocket.design.parts[slot].parachute.as_ref().unwrap();
            let dgb = rocket.design.parts[slot].catalog == "msl:chute";
            let (n, d, lines) = if dgb {
                // One canopy, on lines about 1.7 of its diameters long.
                (1, (4.0 * c.area_m2 / std::f32::consts::PI).sqrt(), 1.7)
            } else {
                canopy_size(c.area_m2)
            };
            let mesh = meshes.add(if dgb {
                dgb_mesh(d, lines)
            } else {
                canopy_mesh(d, lines)
            });
            let mut material = StandardMaterial::hex(0xffffff).with_roughness(0.85);
            material.double_sided = true;
            for k in 0..n {
                let mut r = MeshRenderer::new(mesh, material);
                r.visible = false;
                commands.spawn((Transform::default(), r, Canopy { slot, k, n }, ChildOf(e)));
            }
        }
        match dressed {
            Some(mut d) => d.0.extend(opening),
            None => {
                commands.entity(e).insert(CanopiesDressed(opening));
            }
        }
    }
}

/// Canopies follow their parachute: they bloom from a reefed sliver as it opens, the cluster
/// spread a little apart, and go when it is cut away.
pub fn canopy_visuals(
    rockets: Query<&Rocket>,
    mut q: Query<(&ChildOf, &Canopy, &mut Transform, &mut MeshRenderer)>,
) {
    for (parent, canopy, mut t, mut r) in &mut q {
        let Ok(rocket) = rockets.get(parent.parent()) else {
            continue;
        };
        let run = rocket.chutes[canopy.slot];
        let shown = run.open > 0.0 && !run.cut && rocket.parts.contains(&canopy.slot);
        if r.visible != shown {
            r.visible = shown;
        }
        if !shown {
            continue;
        }
        let p = &rocket.design.parts[canopy.slot];
        let attach = p.position + p.rotation * (Vec3::Y * (0.5 * p.length_m));
        let spread = if canopy.n > 1 { 0.26 } else { 0.0 };
        let az = canopy.k as f32 / canopy.n as f32 * std::f32::consts::TAU + 0.4;
        let tilt = Quat::from_axis_angle(Vec3::new(az.cos(), 0.0, az.sin()), spread);
        let bloom = run.open.max(0.08);
        let new = Transform {
            translation: attach.as_dvec3(),
            rotation: p.rotation * tilt,
            scale: Vec3::new(bloom, 0.7 + 0.3 * bloom, bloom),
        };
        if *t != new {
            *t = new;
        }
    }
}

// ---------------------------------------------------------------- recovery beacon

/// The capsule's flashing recovery beacon, lit once it is down with its parachutes let go
/// (Apollo's flashed on top of the capsule for the recovery helicopters, with its VHF
/// beacon beside it).
#[derive(Component)]
pub struct Beacon {
    /// When it came on, s.
    pub since: f32,
}

/// Flash period, s, and how long each flash lasts.
const BEACON_PERIOD_S: f32 = 1.5;
const BEACON_FLASH_S: f32 = 0.25;
const BEACON_LUMENS: f32 = 60_000.0;

/// Light a capsule's beacon once it is down: a heat shield, no engines, and every parachute
/// that opened let go.
pub fn light_beacons(mut commands: Commands, time: Res<Time>, q: Query<(Entity, &Rocket), Unlit>) {
    for (e, rocket) in &q {
        let down =
            rocket.chutes.iter().any(|c| c.cut) && rocket.chutes.iter().all(|c| c.open == 0.0);
        if !down {
            continue;
        }
        let top = rocket
            .parts
            .iter()
            .map(|&i| &rocket.design.parts[i])
            .filter(|p| p.kind == PartKind::Command)
            .map(|p| p.position + p.rotation * (Vec3::Y * (0.5 * p.length_m + 0.25)))
            .next()
            .unwrap_or(Vec3::Y * 2.0);
        let mut glow =
            StandardMaterial::color(0.0, 0.0, 0.0).with_emissive([1.0, 0.97, 0.9], 400_000.0);
        glow.unlit = true;
        commands.spawn((
            Transform::from_translation(top.as_dvec3()),
            PointLight {
                color: [1.0, 0.97, 0.92],
                intensity_lm: BEACON_LUMENS,
                range: 120.0,
                radius: 0.1,
            },
            MeshRenderer::new(
                Shape::Sphere {
                    radius: 0.14,
                    segments: 12,
                },
                glow,
            )
            .without_shadows(),
            BeaconFlash,
            ChildOf(e),
        ));
        commands.entity(e).insert(Beacon {
            since: time.elapsed_secs(),
        });
    }
}

/// Capsules whose beacon is not lit yet.
type Unlit = (With<PlasmaDressed>, Without<Beacon>);

/// The beacon's lamp.
#[derive(Component)]
pub struct BeaconFlash;

/// Flash the beacons.
pub fn flash_beacons(
    time: Res<Time>,
    beacons: Query<&Beacon>,
    mut q: Query<(&ChildOf, &mut PointLight, &mut MeshRenderer), With<BeaconFlash>>,
) {
    for (parent, mut light, mut r) in &mut q {
        let Ok(b) = beacons.get(parent.parent()) else {
            continue;
        };
        // On for its first few seconds (the lamp warming through its first flash), then
        // flashing.
        let lit = time.elapsed_secs() - b.since;
        let on = lit < 3.0 || lit.rem_euclid(BEACON_PERIOD_S) < BEACON_FLASH_S;
        let lm = if on { BEACON_LUMENS } else { 0.0 };
        if light.intensity_lm != lm {
            light.intensity_lm = lm;
        }
        if r.visible != on {
            r.visible = on;
        }
    }
}
