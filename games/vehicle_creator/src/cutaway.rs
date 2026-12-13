//! The cutaway view: habitat modules sliced open toward the camera so their interiors show
//! (`craft::mesh::interior`). Each habitat piece's triangles past a plane through the
//! module's axis are dropped, its hull and its fittings alike, like an architect's section;
//! a spin ring loses the half of its tube facing the camera. The cut follows the camera
//! round in 45° steps.

use engine::prelude::*;
use engine::render::Vertex;
use engine_vehicles::craft::catalog::PartKind;
use engine_vehicles::craft::mesh::CraftVisual;

use crate::editor::Editor;
use crate::hangar::{Orbit, orbit_dir};

/// Which way the camera looks from, in 45° steps (yaw) and above or below.
fn bucket(o: &Orbit) -> (i32, bool) {
    (
        (o.yaw / std::f32::consts::FRAC_PI_4).round() as i32,
        o.pitch > 0.0,
    )
}

/// Slices the habitats after each rebuild while the cutaway is on; when the camera swings a
/// step round, the craft is redrawn whole and sliced again.
#[allow(clippy::type_complexity)]
pub fn cut(
    mut editor: ResMut<Editor>,
    cams: Query<&Orbit>,
    mut parts: Query<(&CraftVisual, &mut MeshRenderer)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut last: Local<Option<(u64, (i32, bool))>>,
) {
    if !editor.cutaway || editor.solo() {
        *last = None;
        return;
    }
    let Some(orbit) = cams.iter().next() else {
        return;
    };
    let b = bucket(orbit);
    if let Some((built, was)) = *last {
        if built == editor.built && was == b {
            return;
        }
        if built == editor.built && was != b {
            // Swung round: redraw whole, slice next time.
            editor.version += 1;
            *last = None;
            return;
        }
    }
    if parts.is_empty() {
        return;
    }
    // The view direction, snapped to its step, from the craft toward the camera.
    let snapped = Orbit {
        yaw: b.0 as f32 * std::f32::consts::FRAC_PI_4,
        ..*orbit
    };
    let toward = orbit_dir(&snapped);
    let mut cut = 0;
    for (tag, mut r) in &mut parts {
        let Some(p) = editor.placed.get(tag.placed) else {
            continue;
        };
        if p.kind != PartKind::Habitat {
            continue;
        }
        let (h, key) = match &r.mesh {
            MeshRef::Handle(h) => (*h, format!("{h:?}")),
            MeshRef::Asset(k) => match meshes.by_key(k) {
                Some(h) => (h, k.clone()),
                None => continue,
            },
            MeshRef::Shape(_) => continue,
        };
        let Some(mesh) = meshes.get(h) else {
            continue;
        };
        let axis = p.rotation * Vec3::Y;
        let ring = p.params.choice("kind") == 3;
        // The cut plane's normal, toward the camera (craft frame), and how far past the axis
        // it lies.
        let (n, keep) = if ring {
            let s = if axis.dot(toward) >= 0.0 { 1.0 } else { -1.0 };
            (
                axis * s,
                0.15 * engine_vehicles::craft::systems::ring_tube_radius(&p.params),
            )
        } else {
            let side = toward - axis * axis.dot(toward);
            let n = side.normalize_or(Vec3::X);
            (n, 0.2 * p.params.get("radius"))
        };
        let local = p.rotation.inverse() * n;
        let Some(sliced) = slice(mesh, local, keep) else {
            continue;
        };
        // Keyed by the piece and the cut, so redrawing reuses it instead of piling up copies.
        let q = (local * 8.0).round();
        let cut_key = format!("vc/cut/{key}/{}/{}/{}", q.x, q.y, q.z);
        r.mesh = MeshRef::Handle(meshes.insert_keyed(&cut_key, sliced));
        cut += 1;
    }
    *last = Some((editor.built, b));
    if cut > 0 {
        tracing::info!("cutaway: {cut} habitat pieces sliced");
    }
}

fn lerp_vertex(a: &Vertex, b: &Vertex, t: f32) -> Vertex {
    let l3 = |x: [f32; 3], y: [f32; 3]| std::array::from_fn(|i| x[i] + (y[i] - x[i]) * t);
    let n = Vec3::from(l3(a.normal, b.normal)).normalize_or(Vec3::from(a.normal));
    Vertex {
        position: l3(a.position, b.position),
        normal: n.to_array(),
        uv: std::array::from_fn(|i| a.uv[i] + (b.uv[i] - a.uv[i]) * t),
        color: std::array::from_fn(|i| a.color[i] + (b.color[i] - a.color[i]) * t),
    }
}

/// The mesh with everything past the plane `p·n = keep` cut away, triangles crossing the
/// plane clipped exactly so the section edge runs clean (dropping whole triangles leaves a
/// saw-tooth edge on long hull strips). `None` when nothing lies past the plane.
pub fn slice(mesh: &Mesh, n: Vec3, keep: f32) -> Option<Mesh> {
    let d: Vec<f32> = mesh
        .vertices
        .iter()
        .map(|v| Vec3::from(v.position).dot(n) - keep)
        .collect();
    if d.iter().all(|&x| x <= 0.0) {
        return None;
    }
    let mut vertices = mesh.vertices.clone();
    let mut indices = Vec::with_capacity(mesh.indices.len());
    for tri in mesh.indices.as_chunks::<3>().0 {
        let inside = tri.iter().filter(|&&i| d[i as usize] <= 0.0).count();
        match inside {
            3 => indices.extend_from_slice(tri),
            0 => {}
            _ => {
                // Sutherland-Hodgman against one plane, then a fan.
                let mut poly: Vec<u32> = Vec::with_capacity(4);
                for k in 0..3 {
                    let (a, b) = (tri[k], tri[(k + 1) % 3]);
                    let (da, db) = (d[a as usize], d[b as usize]);
                    if da <= 0.0 {
                        poly.push(a);
                    }
                    if (da <= 0.0) != (db <= 0.0) {
                        let t = da / (da - db);
                        let v =
                            lerp_vertex(&mesh.vertices[a as usize], &mesh.vertices[b as usize], t);
                        vertices.push(v);
                        poly.push(vertices.len() as u32 - 1);
                    }
                }
                for k in 1..poly.len().saturating_sub(1) {
                    indices.extend_from_slice(&[poly[0], poly[k], poly[k + 1]]);
                }
            }
        }
    }
    Some(Mesh::new(vertices, indices))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slice_clips_crossing_triangles_on_the_plane() {
        let v = |x: f32, y: f32| Vertex::new(Vec3::new(x, y, 0.0), Vec3::Z, Vec2::ZERO);
        let mesh = Mesh::new(vec![v(-1.0, 0.0), v(1.0, 0.0), v(0.0, 1.0)], vec![0, 1, 2]);
        let cut = slice(&mesh, Vec3::X, 0.25).expect("crosses the plane");
        assert!(!cut.indices.is_empty());
        for &i in &cut.indices {
            assert!(cut.vertices[i as usize].position[0] <= 0.25 + 1e-5);
        }
        // Something reaches the plane itself: a clean edge, not a gap.
        assert!(
            cut.indices
                .iter()
                .any(|&i| (cut.vertices[i as usize].position[0] - 0.25).abs() < 1e-5)
        );
        assert!(slice(&mesh, Vec3::X, 2.0).is_none());
    }
}
