//! How the range's rockets look: every part drawn from its size in the design (tanks with
//! painted bands, bells, capsules, fins), as a mesh on the part's own entity, so a dropped
//! stage takes its looks with it. The vehicle creator's detailed meshes replace these once
//! they land (they attach to the same `RocketPart` entities).

use engine::prelude::*;
use engine::render::mesh::{Mesh, cylinder};
use engine_vehicles::rocket::{PartKind, PartSpec, Rocket, RocketPart};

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
        let Some(mesh) = part_mesh(spec) else {
            // Nothing to draw: mark it so it isn't looked at again.
            commands.entity(e).insert(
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
        commands
            .entity(e)
            .insert(MeshRenderer::new(meshes.add(mesh), material(spec.kind)));
    }
}
