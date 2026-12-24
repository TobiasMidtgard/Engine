//! Shaping a fuselage in the 3D view, as in a modelling tool. With a shaped fuselage
//! selected, its cross-sections show as rings; the selected section carries white handles
//! on its points (the left side mirrors the right), drag one and the section follows in its
//! own plane. The orange handle above the section slides the whole section along the body;
//! the small blue balls on the other rings pick that section. With a panel brush on
//! (Metal, Glass, Open), a click on the skin paints the panel under the cursor, which is how
//! canopies, windscreens, cabin windows and open cockpits are made.

use engine::prelude::*;
use engine_vehicles::craft::Placed;
use engine_vehicles::craft::catalog::PartKind;
use engine_vehicles::craft::loft::{self, Loft, Skin};
use engine_vehicles::craft::mesh::shapes;

use crate::editor::{Editor, Marker};

/// Handles are picked within this many pixels of the cursor.
const PICK_PX: f32 = 14.0;

/// What the shape tool is doing.
#[derive(Debug, Clone, Default)]
pub struct ShapeTool {
    /// The section being shaped (an index into the fuselage's stations).
    pub station: usize,
    /// Painting panels: a click on the skin sets the panel under it to this.
    pub brush: Option<Skin>,
    /// A handle being dragged.
    pub grab: Option<Grab>,
    /// The last left press was taken by the tool (a handle or the brush), so it must not
    /// also select a part or turn the view.
    pub took_press: bool,
}

/// A handle held by the mouse.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Grab {
    /// Point `k` of the selected section, on the left (mirrored) side or the right.
    Point { k: usize, left: bool },
    /// The whole selected section, sliding along the body.
    Station { start_y: f32, start_t: f32 },
}

/// What a handle does when pressed.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Handle {
    Point { k: usize, left: bool },
    Station,
    Select(usize),
}

/// The selected part when it is a shaped fuselage: its placed copy, its shape as designed
/// and the stretch its sliders apply.
pub fn selected_fuselage(ed: &Editor) -> Option<(&Placed, Loft, Vec3)> {
    let id = ed.selected?;
    let part = ed.design.part(id)?;
    if part.part != PartKind::Fuselage {
        return None;
    }
    let placed = ed
        .placed
        .iter()
        .find(|p| p.source == id && p.copy == 0 && !p.mirrored)?;
    Some((placed, part.loft(), placed.params.loft_scale()))
}

/// Where the handles are (craft frame) and what each does.
fn handles(pl: &Placed, shape: &Loft, scale: Vec3, station: usize) -> Vec<(Vec3, Handle)> {
    let at = |y: f32, p: Vec2| pl.to_craft(Vec3::new(p.x * scale.x, y * scale.y, p.y * scale.z));
    let mut out = Vec::new();
    for (i, s) in shape.stations.iter().enumerate() {
        if i == station {
            for (k, p) in s.points.iter().enumerate() {
                out.push((at(s.y, *p), Handle::Point { k, left: false }));
                if k > 0 && k + 1 < s.points.len() {
                    out.push((
                        at(s.y, Vec2::new(-p.x, p.y)),
                        Handle::Point { k, left: true },
                    ));
                }
            }
            out.push((at(s.y, station_grip(s)), Handle::Station));
        } else {
            out.push((at(s.y, s.points[0]), Handle::Select(i)));
        }
    }
    out
}

/// The grip that slides a section: above its top point.
fn station_grip(s: &loft::Station) -> Vec2 {
    let h = s.half_size().y.max(0.1);
    Vec2::new(0.0, s.points[0].y + (h * 0.45).clamp(0.12, 0.6))
}

/// The camera ray under the cursor, in the craft's frame (origin, direction).
pub fn cursor_ray(
    px: Vec2,
    window: &engine::core::window::Window,
    t: &Transform,
    cam: &Camera,
    lift: f32,
) -> (Vec3, Vec3, f32) {
    let fov = match cam.projection {
        Projection::Perspective { fov_y_deg, .. } => fov_y_deg.to_radians(),
        _ => 0.6,
    };
    let (w, h) = (window.width.max(1) as f32, window.height.max(1) as f32);
    let x = px.x / w * 2.0 - 1.0;
    let y = 1.0 - px.y / h * 2.0;
    let th = (fov * 0.5).tan();
    let dir = t.rotation * Vec3::new(x * th * w / h, y * th, -1.0).normalize();
    let origin = t.translation.as_vec3() - Vec3::Y * lift;
    // Radians per pixel near the centre of the view.
    (origin, dir, 2.0 * th / h)
}

/// Where a ray first meets the loft's skin (part frame, scaled loft).
fn hit_skin(l: &Loft, o: Vec3, d: Vec3) -> Option<Vec3> {
    let s = l.sample(3, 3);
    let n = s.ring_len();
    let mut best: Option<f32> = None;
    for r in 0..s.rows.len().saturating_sub(1) {
        let (a, b) = (&s.rows[r], &s.rows[r + 1]);
        for k in 0..n {
            let k1 = (k + 1) % n;
            for tri in [[a[k], b[k], b[k1]], [a[k], b[k1], a[k1]]] {
                if let Some(t) = ray_triangle(o, d, tri)
                    && best.is_none_or(|bt| t < bt)
                {
                    best = Some(t);
                }
            }
        }
    }
    best.map(|t| o + d * t)
}

/// Möller–Trumbore: distance along the ray to the triangle, either face.
pub fn ray_triangle(o: Vec3, d: Vec3, [a, b, c]: [Vec3; 3]) -> Option<f32> {
    let (e1, e2) = (b - a, c - a);
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-9 {
        return None;
    }
    let inv = 1.0 / det;
    let s = o - a;
    let u = s.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = d.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv;
    (t > 1e-4).then_some(t)
}

/// Where the ray meets the plane through `p0` with normal `n`.
fn ray_plane(o: Vec3, d: Vec3, p0: Vec3, n: Vec3) -> Option<Vec3> {
    let den = d.dot(n);
    if den.abs() < 1e-5 {
        return None;
    }
    let t = (p0 - o).dot(n) / den;
    (t > 0.0).then_some(o + d * t)
}

/// Along a line (point `p0`, unit direction `a`), the parameter nearest the ray.
fn line_param(o: Vec3, d: Vec3, p0: Vec3, a: Vec3) -> Option<f32> {
    let w = p0 - o;
    let (b, dd, e) = (a.dot(d), a.dot(w), d.dot(w));
    let den = 1.0 - b * b;
    if den < 1e-5 {
        return None;
    }
    Some((b * e - dd) / den)
}

/// Pick, drag and paint with the mouse. Runs before part picking and the orbit camera.
#[allow(clippy::too_many_arguments)]
pub fn shape_tool(
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<Mouse>,
    window: Res<engine::core::window::Window>,
    ui: Option<Res<engine_ui::input::UiInputState>>,
    cams: Query<(&Transform, &Camera), With<crate::hangar::Orbit>>,
    flight: Res<crate::flight::Flight>,
    tools: Res<crate::tools::Tools>,
    mut editor: ResMut<Editor>,
) {
    if !mouse.pressed(MouseButton::Left) {
        editor.shape.grab = None;
    }
    if flight.active() || tools.tool != crate::tools::Tool::Shape || tools.held.is_some() {
        editor.shape.took_press = false;
        return;
    }
    let Some(px) = motion.position else {
        return;
    };
    let Ok((t, cam)) = cams.single() else {
        return;
    };
    let (o, d, rad_per_px) = cursor_ray(px, &window, t, cam, editor.lift);
    let Some((pl, shape, scale)) = selected_fuselage(&editor) else {
        editor.shape.grab = None;
        if mouse.just_pressed(MouseButton::Left) {
            editor.shape.took_press = false;
        }
        return;
    };
    let pl = pl.clone();
    let station = editor.shape.station.min(shape.stations.len() - 1);
    if mouse.just_pressed(MouseButton::Left) {
        editor.shape.took_press = false;
        if ui.is_some_and(|u| u.hit.is_some()) {
            return;
        }
        // The nearest handle the cursor is over (by angle from the ray).
        let hit = handles(&pl, &shape, scale, station)
            .into_iter()
            .filter_map(|(at, h)| {
                let v = at - o;
                let along = v.dot(d);
                if along <= 0.0 {
                    return None;
                }
                let off = (v - d * along).length() / along;
                (off < PICK_PX * rad_per_px).then_some((off, h))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        match hit.map(|h| h.1) {
            Some(Handle::Select(i)) => {
                editor.shape.station = i;
                editor.shape.took_press = true;
            }
            Some(Handle::Point { k, left }) => {
                editor.begin_live();
                editor.shape.grab = Some(Grab::Point { k, left });
                editor.shape.took_press = true;
            }
            Some(Handle::Station) => {
                let axis = pl.dir_to_craft(Vec3::Y);
                let start_t = line_param(o, d, pl.to_craft(Vec3::ZERO), axis).unwrap_or(0.0);
                editor.begin_live();
                editor.shape.grab = Some(Grab::Station {
                    start_y: shape.stations[station].y,
                    start_t,
                });
                editor.shape.took_press = true;
            }
            None => {
                if let Some(skin) = editor.shape.brush {
                    let scaled = pl.params.loft();
                    let lo = pl.to_local(o);
                    let ld = (pl.to_local(o + d) - lo).normalize_or(Vec3::NEG_Z);
                    if let Some(p) = hit_skin(&scaled, lo, ld) {
                        let (seg, edge) = scaled.panel_at(p);
                        let id = pl.source;
                        editor.edit(|des| {
                            if let Some(part) = des.part_mut(id) {
                                let mut l = part.loft();
                                l.set_skin(seg, edge, skin);
                                part.shape = Some(l);
                            }
                        });
                        editor.note = format!(
                            "Panel {}/{} is now {}",
                            seg + 1,
                            edge + 1,
                            skin.name().to_lowercase()
                        );
                        editor.shape.took_press = true;
                    }
                }
            }
        }
        return;
    }
    let Some(grab) = editor.shape.grab else {
        return;
    };
    if !mouse.pressed(MouseButton::Left) || motion.delta == Vec2::ZERO {
        return;
    }
    let id = pl.source;
    let s = &shape.stations[station];
    match grab {
        Grab::Point { k, left } => {
            // In the section's own plane.
            let p0 = pl.to_craft(Vec3::new(0.0, s.y * scale.y, 0.0));
            let n = pl.dir_to_craft(Vec3::Y);
            let Some(hit) = ray_plane(o, d, p0, n) else {
                return;
            };
            let local = pl.to_local(hit);
            let x = local.x / scale.x;
            let x = if left { -x } else { x };
            let p = Vec2::new(x, local.z / scale.z);
            editor.live(|des| {
                if let Some(part) = des.part_mut(id) {
                    let mut l = part.loft();
                    l.set_point(station, k, p);
                    part.shape = Some(l);
                }
            });
        }
        Grab::Station { start_y, start_t } => {
            let axis = pl.dir_to_craft(Vec3::Y);
            let Some(now) = line_param(o, d, pl.to_craft(Vec3::ZERO), axis) else {
                return;
            };
            let want = start_y + (now - start_t) / scale.y.max(1e-3);
            let dy = want - s.y;
            editor.live(|des| {
                if let Some(part) = des.part_mut(id) {
                    let mut l = part.loft();
                    l.move_station(station, dy, 0.0);
                    part.shape = Some(l);
                }
            });
        }
    }
}

/// The rings of every section and the handles of the selected one, redrawn with the
/// design. Returns nothing when no shaped fuselage is selected.
pub fn draw(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    editor: &Editor,
    unlit: &dyn Fn(u32) -> StandardMaterial,
) {
    let Some((pl, shape, scale)) = selected_fuselage(editor) else {
        return;
    };
    let station = editor.shape.station.min(shape.stations.len() - 1);
    let up = Vec3::Y * editor.lift;
    let size = (shape.length() * scale.y * 0.004).clamp(0.008, 0.05);
    let mut rings = Mesh::default();
    let mut chosen = Mesh::default();
    for (i, s) in shape.stations.iter().enumerate() {
        let ring = Loft::ring(&s.points, 6);
        let mut path: Vec<Vec3> = ring
            .iter()
            .map(|p| pl.to_craft(Vec3::new(p.x * scale.x, s.y * scale.y, p.y * scale.z)))
            .collect();
        if let Some(f) = path.first().copied() {
            path.push(f);
        }
        if i == station {
            chosen.merge(&shapes::pipe(&path, size * 1.3, 6));
        } else {
            rings.merge(&shapes::pipe(&path, size * 0.7, 5));
        }
    }
    for (key, mesh, hex) in [
        ("vc/shape/rings", rings, 0x6fb6ff),
        ("vc/shape/chosen", chosen, 0xffffff),
    ] {
        let h = meshes.insert_keyed(key, mesh);
        let mut mr = MeshRenderer::new(h, unlit(hex));
        mr.cast_shadows = false;
        commands.spawn((Marker, Transform::from_translation(up.as_dvec3()), mr));
    }
    for (at, h) in handles(pl, &shape, scale, station) {
        let (r, hex) = match h {
            Handle::Point { .. } => (size * 3.2, 0xffffff),
            Handle::Station => (size * 4.0, 0xff8a1f),
            Handle::Select(_) => (size * 2.6, 0x6fb6ff),
        };
        let mut mr = MeshRenderer::new(
            Shape::Sphere {
                radius: r,
                segments: 16,
            },
            unlit(hex),
        );
        mr.cast_shadows = false;
        commands.spawn((
            Marker,
            Transform::from_translation((at + up).as_dvec3()),
            mr,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ray straight down onto the cabin hits the roof: the top panel of that station gap.
    #[test]
    fn a_click_on_the_roof_picks_the_roof_panel() {
        let l = Loft::fuselage(8.0, 0.75, 0.8);
        let y = 0.3 * l.length() + l.stations[0].y;
        let hit = hit_skin(&l, Vec3::new(0.05, y, 5.0), Vec3::NEG_Z).expect("hit the skin");
        assert!(hit.z > 0.3, "{hit}");
        let (seg, edge) = l.panel_at(hit);
        assert_eq!(edge, 0, "top panel, got {seg}/{edge}");
        // From the side, a middle panel.
        let side = hit_skin(&l, Vec3::new(5.0, y, 0.0), Vec3::NEG_X).expect("hit the side");
        let (_, edge) = l.panel_at(side);
        assert!((3..=4).contains(&edge), "side panel, got {edge}");
    }

    /// Dragging a point lands it where the ray meets the section's plane; sliding a section
    /// follows the ray's nearest point on the body's axis.
    #[test]
    fn rays_meet_planes_and_lines_where_they_should() {
        let hit = ray_plane(Vec3::new(0.0, 5.0, 0.0), Vec3::NEG_Y, Vec3::ZERO, Vec3::Y).unwrap();
        assert!(hit.length() < 1e-5, "{hit}");
        // A ray along −Z from (3, 0, 10) passes the X axis line at x = 3.
        let t = line_param(Vec3::new(3.0, 0.0, 10.0), Vec3::NEG_Z, Vec3::ZERO, Vec3::X).unwrap();
        assert!((t - 3.0).abs() < 1e-4, "{t}");
    }
}
