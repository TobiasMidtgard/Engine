//! Habitat interiors, seen through the windows and in the creator's cutaway view: a rigid
//! module's four walls of racks round a square aisle (lockers, equipment with lit screens,
//! experiments, crew quarters at one end), light panels and handrails; an inflatable's decks
//! round its core with cabins above a galley; the cupola's console; and the spin ring's floor
//! along its outer rim (gravity points outward) with cabins and grow-lit planters.
//!
//! Everything sits inside the pressure shell's liner (the hull itself is single-sided), in the
//! part's frame: +Y along the module, as `systems::habitat_stations` lays out its profile.

use std::f32::consts::TAU;

use engine_core::math::{Quat, Vec3};
use engine_render::Mesh;

use super::materials::Mat;
use super::parts::{Drawn, add, ring};
use super::shapes::*;
use crate::craft::Params;
use crate::craft::geometry::lathe_radius;
use crate::craft::systems;
use crate::models::aircraft::toolkit::merged;

const LINER: u32 = 0xd8d5ce;
const RACK: u32 = 0xe4dfd2;
const DOOR: u32 = 0xd3cbb7;
const EQUIP: u32 = 0x3a3f47;
const CURTAIN: u32 = 0x2f4a6b;
const RAIL: u32 = 0xd6a72c;
const LIGHT: u32 = 0xfff3dc;
const SCREEN: u32 = 0x7cc4ff;
const GROW: u32 = 0xe07bff;
const LEAF: u32 = 0x3f8f3a;

fn bx(c: Vec3, h: Vec3) -> Mesh {
    rbox(c, h, 0.004)
}

/// A box in a frame: centre `c`, half sizes along `u` (along the module), `v` (across the
/// wall) and `w` (out of the wall).
fn wbox(c: Vec3, u: Vec3, v: Vec3, h: Vec3) -> Mesh {
    let w = v.cross(u);
    let q = Quat::from_mat3(&engine_core::math::Mat3::from_cols(v, u, w));
    rbox_rot(c, Vec3::new(h.y, h.x, h.z), 0.004, q)
}

/// A small deterministic hash for picking what stands where.
fn pick(a: usize, b: usize, n: usize) -> usize {
    (a.wrapping_mul(2_654_435_761) ^ b.wrapping_mul(40_503)).wrapping_add(a + 7 * b) % n
}

pub fn habitat(d: &mut Drawn, p: &Params) {
    if p.get("crew") <= 0.0 && p.choice("kind") != 3 {
        return;
    }
    match p.choice("kind") {
        1 => inflatable(d, p),
        2 => cupola(d, p),
        3 => spin_ring(d, p),
        _ => rigid(d, p),
    }
}

/// The inside face of the pressure shell.
fn liner(d: &mut Drawn, st: &[(f32, f32)], k: f32) {
    let inner: Vec<(f32, f32)> = st.iter().map(|&(y, r)| (y, r * k)).collect();
    add(d, Mat::Satin(LINER), revolve_in(&inner, 64, 40.0));
}

fn rigid(d: &mut Drawn, p: &Params) {
    let st = systems::habitat_stations(p);
    let r = p.get("radius");
    let (y0, y1) = (st[1].0, st[2].0);
    liner(d, &st, 0.97);
    let a = r * 0.55;
    let walls = [Vec3::X, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Z];
    let length = y1 - y0 - 0.3;
    let n = (length / 1.07).floor().max(1.0) as usize;
    let pitch = length / n as f32;
    let crew = p.get("crew").round() as usize;
    // Racks as deep as fits with their outer corners still inside the liner.
    let outer = ((r * 0.95).powi(2) - (a * 0.96).powi(2)).sqrt();
    let depth = (outer - a).min(0.9) * 0.5;
    let mut racks = Vec::new();
    let mut doors = Vec::new();
    let mut equip = Vec::new();
    let mut screens = Vec::new();
    let mut lights = Vec::new();
    let mut curtains = Vec::new();
    let mut rails = Vec::new();
    let mut trays = Vec::new();
    for (wi, &out) in walls.iter().enumerate() {
        let across = Vec3::Y.cross(out);
        let half = a * 0.96;
        for k in 0..n {
            let y = y0 + 0.15 + pitch * (k as f32 + 0.5);
            let c = out * (a + depth) + Vec3::Y * y;
            let face = out * a + Vec3::Y * y;
            let quarters = wi % 2 == 1 && k < crew.div_ceil(2) && crew > 0;
            let kind = if quarters { 3 } else { pick(k, wi, 5) };
            let hs = Vec3::new(pitch * 0.47, half, depth);
            match kind {
                // Crew quarters: a closet with a curtain and a reading light.
                3 => {
                    racks.push(wbox(c, Vec3::Y, across, hs));
                    curtains.push(wbox(
                        face + out * 0.01,
                        Vec3::Y,
                        across,
                        Vec3::new(pitch * 0.4, half * 0.85, 0.012),
                    ));
                    lights.push(wbox(
                        face + out * 0.02 + across * half * 0.7,
                        Vec3::Y,
                        across,
                        Vec3::new(0.06, 0.04, 0.01),
                    ));
                }
                // Equipment: a dark face with lit screens and switch rows.
                0 | 1 => {
                    equip.push(wbox(c, Vec3::Y, across, hs));
                    for s in 0..2 {
                        let v = (s as f32 - 0.5) * half * 0.9;
                        screens.push(wbox(
                            face + out * 0.015 + across * v,
                            Vec3::Y,
                            across,
                            Vec3::new(pitch * 0.28, half * 0.18, 0.01),
                        ));
                        doors.push(wbox(
                            face + out * 0.012 + across * (v - half * 0.3),
                            Vec3::Y,
                            across,
                            Vec3::new(pitch * 0.32, half * 0.06, 0.012),
                        ));
                    }
                }
                // Stowage: a grid of locker doors.
                _ => {
                    racks.push(wbox(c, Vec3::Y, across, hs));
                    for i in 0..2 {
                        for j in 0..4 {
                            let u = (i as f32 - 0.5) * pitch * 0.47;
                            let v = (j as f32 - 1.5) * half * 0.47;
                            doors.push(wbox(
                                face + out * 0.012 + Vec3::Y * u + across * v,
                                Vec3::Y,
                                across,
                                Vec3::new(pitch * 0.22, half * 0.21, 0.012),
                            ));
                        }
                    }
                }
            }
            // A light panel on every other rack of two walls.
            if wi % 2 == 0 && k % 2 == 0 {
                lights.push(wbox(
                    face + out * 0.02 + across * half * 0.8,
                    Vec3::Y,
                    across,
                    Vec3::new(pitch * 0.35, 0.06, 0.012),
                ));
            }
        }
        // A handrail along the wall.
        let rail_at = out * (a - 0.06) + across * (-half * 0.6);
        rails.push(rod(
            rail_at + Vec3::Y * (y0 + 0.3),
            rail_at + Vec3::Y * (y1 - 0.3),
            0.018,
            6,
        ));
        // Cable trays in the corners.
        let corner = (out + across).normalize() * a * 1.18;
        trays.push(bx(
            corner + Vec3::Y * (y0 + y1) * 0.5,
            Vec3::new(0.06, (y1 - y0) * 0.5 - 0.1, 0.06),
        ));
    }
    add(d, Mat::Satin(RACK), merged(racks));
    add(d, Mat::Satin(DOOR), merged(doors));
    add(d, Mat::Satin(EQUIP), merged(equip));
    add(d, Mat::Glow(SCREEN), merged(screens));
    add(d, Mat::Glow(LIGHT), merged(lights));
    if !curtains.is_empty() {
        add(d, Mat::Satin(CURTAIN), merged(curtains));
    }
    add(d, Mat::Satin(RAIL), merged(rails));
    add(d, Mat::Gunmetal, merged(trays));
    // Square hatch frames at both ends of the aisle.
    for y in [y0 + 0.1, y1 - 0.1] {
        let s = a * 0.55;
        let mut frame = Vec::new();
        for (u, v) in [(Vec3::X, Vec3::Z), (Vec3::Z, Vec3::X)] {
            for sgn in [-1.0, 1.0] {
                frame.push(bx(
                    u * s * sgn + Vec3::Y * y,
                    u * 0.05 + v * (s + 0.05) + Vec3::Y * 0.05,
                ));
            }
        }
        add(d, Mat::Gunmetal, merged(frame));
    }
}

fn inflatable(d: &mut Drawn, p: &Params) {
    let st = systems::habitat_stations(p);
    let h = p.get("length") * 0.5;
    liner(d, &st, 0.97);
    let core = st[0].1 * 0.8;
    // The core: a lattice tube up the middle.
    add(
        d,
        Mat::Aluminium,
        revolve(&[(-h * 0.9, core), (h * 0.9, core)], 40, 0.0, 30.0),
    );
    let decks = ((1.6 * h) / 2.4).floor().max(1.0) as usize;
    let spacing = 1.6 * h / decks as f32;
    let mut floors = Vec::new();
    let mut walls = Vec::new();
    let mut lights = Vec::new();
    let mut furniture = Vec::new();
    let mut screens = Vec::new();
    for k in 0..=decks {
        let y = -0.8 * h + spacing * k as f32;
        let outer = lathe_radius(&st, y) * 0.95;
        if outer <= core + 0.3 {
            continue;
        }
        floors.push(annulus(y, core, outer, 64, false));
        floors.push(annulus(y - 0.04, core, outer, 64, true));
        lights.push(ring(y - 0.08, (core + outer) * 0.5, 0.05, 0.02, 64));
        if k == decks {
            continue;
        }
        let top = y + spacing - 0.06;
        let mid = (y + top) * 0.5;
        // The narrowest the shell gets across this deck (it domes at the ends).
        let r_in = [y, mid, top]
            .into_iter()
            .map(|q| lathe_radius(&st, q))
            .fold(f32::MAX, f32::min)
            * 0.93;
        if k % 2 == 1 {
            // Cabins: radial walls round the core, a bunk and a desk in each.
            let cabins = ((TAU * r_in) / 2.2).floor().clamp(4.0, 10.0) as usize;
            for c in 0..cabins {
                let ang = c as f32 / cabins as f32 * TAU;
                let out = Vec3::new(ang.cos(), 0.0, -ang.sin());
                let side = Vec3::Y.cross(out);
                let len = (r_in - core) * 0.5;
                walls.push(wbox(
                    out * (core + len) + Vec3::Y * mid,
                    Vec3::Y,
                    out,
                    Vec3::new((top - y) * 0.5, len, 0.025),
                ));
                let mid_ang = ang + 0.5 * TAU / cabins as f32;
                let o2 = Vec3::new(mid_ang.cos(), 0.0, -mid_ang.sin());
                let s2 = Vec3::Y.cross(o2);
                furniture.push(wbox(
                    o2 * (r_in * 0.82) + Vec3::Y * (y + 0.3),
                    s2,
                    o2,
                    Vec3::new(0.9, 0.4, 0.25),
                ));
                screens.push(wbox(
                    o2 * (core + 0.6) + Vec3::Y * (y + 1.1) + s2 * 0.3,
                    Vec3::Y,
                    s2,
                    Vec3::new(0.18, 0.25, 0.02),
                ));
                let _ = side;
            }
        } else {
            // The galley: a round table and seats.
            let tr = (r_in - core) * 0.35;
            let at = Vec3::X * (core + (r_in - core) * 0.5);
            furniture
                .push(revolve(&[(y + 0.72, tr), (y + 0.76, tr)], 32, 0.0, 30.0).pipe_moved(at));
            furniture.push(bx(at + Vec3::Y * (y + 0.36), Vec3::new(0.06, 0.36, 0.06)));
            for s in 0..4 {
                let ang = s as f32 / 4.0 * TAU;
                let o = Vec3::new(ang.cos(), 0.0, -ang.sin());
                let seat = at + o * (tr + 0.35);
                // Only the seats with room between the core and the wall.
                let reach = Vec3::new(seat.x.abs() + 0.2, 0.0, seat.z.abs() + 0.2).length();
                if reach > r_in || seat.x - 0.2 < core {
                    continue;
                }
                furniture.push(bx(seat + Vec3::Y * (y + 0.24), Vec3::new(0.2, 0.24, 0.2)));
            }
            // Racks along the outer wall.
            let n = ((TAU * r_in) / 1.3).floor().clamp(6.0, 24.0) as usize;
            for s in 0..n {
                if s % 3 == 0 {
                    continue;
                }
                let ang = s as f32 / n as f32 * TAU;
                let o = Vec3::new(ang.cos(), 0.0, -ang.sin());
                let side = Vec3::Y.cross(o);
                furniture.push(wbox(
                    o * (r_in - 0.3) + Vec3::Y * (y + 0.9),
                    Vec3::Y,
                    side,
                    Vec3::new(0.9, 0.5, 0.28),
                ));
                if s % 3 == 1 {
                    screens.push(wbox(
                        o * (r_in - 0.59) + Vec3::Y * (y + 1.2),
                        Vec3::Y,
                        side,
                        Vec3::new(0.2, 0.3, 0.01),
                    ));
                }
            }
        }
    }
    add(d, Mat::Satin(0x9aa0a6), merged(floors));
    add(d, Mat::Satin(0xe9e4d8), merged(walls));
    add(d, Mat::Satin(RACK), merged(furniture));
    add(d, Mat::Glow(LIGHT), merged(lights));
    if !screens.is_empty() {
        add(d, Mat::Glow(SCREEN), merged(screens));
    }
}

/// Moving a mesh as a method, for chaining.
trait PipeMoved {
    fn pipe_moved(self, at: Vec3) -> Mesh;
}
impl PipeMoved for Mesh {
    fn pipe_moved(self, at: Vec3) -> Mesh {
        moved(self, at)
    }
}

fn cupola(d: &mut Drawn, p: &Params) {
    let st = systems::habitat_stations(p);
    let h = p.get("length") * 0.5;
    let r = p.get("radius");
    liner(d, &st, 0.96);
    // The robotics console round the bottom of the window ring.
    let y = -h + 0.25;
    add(
        d,
        Mat::Satin(EQUIP),
        bx(Vec3::new(0.0, y, -r * 0.55), Vec3::new(r * 0.5, 0.22, 0.18)),
    );
    add(
        d,
        Mat::Glow(SCREEN),
        merged((0..2).map(|k| {
            bx(
                Vec3::new((k as f32 - 0.5) * r * 0.45, y + 0.3, -r * 0.5),
                Vec3::new(r * 0.18, 0.12, 0.01),
            )
        })),
    );
}

fn spin_ring(d: &mut Drawn, p: &Params) {
    let rr = systems::ring_radius(p);
    let t = systems::ring_tube_radius(p);
    // The tube's inside face.
    let circle: Vec<(f32, f32)> = (0..=24)
        .map(|k| {
            let a = k as f32 / 24.0 * TAU;
            (t * 0.95 * a.sin(), rr + t * 0.95 * a.cos())
        })
        .collect();
    let seg = 192;
    add(d, Mat::Satin(LINER), revolve_in(&circle, seg, 80.0));
    // The floor: along the outer rim, facing the hub (gravity points outward).
    let rf = rr + 0.55 * t;
    let w = (t * t - (0.55 * t) * (0.55 * t)).sqrt() * 0.94;
    add(d, Mat::Deck, revolve_in(&[(-w, rf), (w, rf)], seg, 10.0));
    // A light strip along the ceiling.
    add(
        d,
        Mat::Glow(LIGHT),
        revolve(
            &[(-0.08, rr - 0.55 * t), (0.08, rr - 0.55 * t)],
            seg,
            0.0,
            10.0,
        ),
    );
    // Sections along the ring: cabins, planters under grow lights, a common room.
    let height = (rf - (rr - 0.6 * t)).min(2.3);
    let n = ((TAU * rr) / 3.2).floor() as usize;
    let mut walls = Vec::new();
    let mut beds = Vec::new();
    let mut planters = Vec::new();
    let mut leaves = Vec::new();
    let mut grow = Vec::new();
    let mut tables = Vec::new();
    let mut lockers = Vec::new();
    let mut equip = Vec::new();
    let mut screens = Vec::new();
    for k in 0..n {
        let a = k as f32 / n as f32 * TAU;
        let out = Vec3::new(a.cos(), 0.0, -a.sin());
        let along = Vec3::Y.cross(out);
        let up = -out;
        let floor = out * rf;
        let kind = k % 4;
        // A partition between sections, with a door gap in the middle.
        if kind == 0 || kind == 2 {
            for side in [-1.0f32, 1.0] {
                walls.push(wbox(
                    floor + up * height * 0.5 + Vec3::Y * side * w * 0.65,
                    up,
                    Vec3::Y,
                    Vec3::new(height * 0.5, w * 0.33, 0.03),
                ));
            }
        }
        let mid = a + 0.5 / n as f32 * TAU;
        let o2 = Vec3::new(mid.cos(), 0.0, -mid.sin());
        let al2 = Vec3::Y.cross(o2);
        let f2 = o2 * rf;
        let u2 = -o2;
        match kind {
            // Planters: troughs of green under pink grow lights.
            1 => {
                for side in [-1.0f32, 1.0] {
                    let c = f2 + u2 * 0.35 + Vec3::Y * side * w * 0.55;
                    planters.push(wbox(c, al2, Vec3::Y, Vec3::new(1.2, w * 0.2, 0.35)));
                    leaves.push(wbox(
                        c + u2 * 0.4,
                        al2,
                        Vec3::Y,
                        Vec3::new(1.1, w * 0.18, 0.06),
                    ));
                    grow.push(wbox(
                        c + u2 * 1.3,
                        al2,
                        Vec3::Y,
                        Vec3::new(1.1, w * 0.12, 0.02),
                    ));
                }
            }
            // A cabin: bunks along both walls.
            0 | 2 => {
                for side in [-1.0f32, 1.0] {
                    beds.push(wbox(
                        f2 + u2 * 0.3 + Vec3::Y * side * w * 0.7,
                        al2,
                        Vec3::Y,
                        Vec3::new(1.0, w * 0.22, 0.3),
                    ));
                }
            }
            // The common room: a table.
            _ => {
                tables.push(wbox(
                    f2 + u2 * 0.75,
                    al2,
                    Vec3::Y,
                    Vec3::new(0.8, w * 0.3, 0.03),
                ));
                tables.push(wbox(
                    f2 + u2 * 0.37,
                    al2,
                    Vec3::Y,
                    Vec3::new(0.05, 0.05, 0.37),
                ));
            }
        }
        // Lockers along both side walls where nothing else stands; the common room's are
        // equipment with lit screens.
        if kind == 1 || kind == 3 {
            let tall = (height * 0.75).min(1.7);
            for side in [-1.0f32, 1.0] {
                let c = f2 + u2 * (tall * 0.5 + 0.02) + Vec3::Y * side * (w - 0.24);
                let shelf = if kind == 3 { &mut equip } else { &mut lockers };
                shelf.push(wbox(c, al2, Vec3::Y, Vec3::new(1.2, 0.22, tall * 0.5)));
                if kind == 3 {
                    screens.push(wbox(
                        c + u2 * (tall * 0.15) - Vec3::Y * side * 0.225,
                        al2,
                        Vec3::Y,
                        Vec3::new(0.35, 0.006, 0.22),
                    ));
                }
            }
        }
        let _ = along;
    }
    add(d, Mat::Satin(0xe9e4d8), merged(walls));
    add(d, Mat::Satin(CURTAIN), merged(beds));
    add(d, Mat::Satin(0x8a6a4a), merged(planters));
    add(d, Mat::Satin(LEAF), merged(leaves));
    add(d, Mat::Glow(GROW), merged(grow));
    add(d, Mat::Satin(RACK), merged(tables));
    add(d, Mat::Satin(DOOR), merged(lockers));
    add(d, Mat::Satin(EQUIP), merged(equip));
    add(d, Mat::Glow(SCREEN), merged(screens));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::Part;
    use crate::craft::catalog::PartKind;

    #[test]
    fn crewed_habitats_are_furnished_inside_their_shell() {
        for kind in 0..4 {
            let part = Part::new(PartKind::Habitat)
                .with("kind", kind as f32)
                .with("crew", 4.0);
            let p = part.all_params();
            let mut d = Drawn::default();
            habitat(&mut d, &p);
            let tris: usize = d.fixed.iter().map(|pc| pc.mesh.triangle_count()).sum();
            assert!(tris > 200, "kind {kind} has only {tris} interior triangles");
            assert!(
                d.fixed.iter().any(|pc| matches!(pc.mat, Mat::Glow(_))),
                "kind {kind} has no lights or screens"
            );
            // Nothing pokes out through the hull: inside the module's radius (rigid,
            // inflatable, cupola) or the ring tube.
            for pc in &d.fixed {
                for v in &pc.mesh.vertices {
                    let q = Vec3::from(v.position);
                    assert!(q.is_finite());
                    if kind == 3 {
                        let rr = systems::ring_radius(&p);
                        let t = systems::ring_tube_radius(&p);
                        let rho = (q.x * q.x + q.z * q.z).sqrt();
                        let off = ((rho - rr).powi(2) + q.y * q.y).sqrt();
                        assert!(off <= t * 1.001, "ring piece at {q} is outside the tube");
                    } else {
                        let rho = (q.x * q.x + q.z * q.z).sqrt();
                        let hull = lathe_radius(&systems::habitat_stations(&p), q.y);
                        assert!(
                            rho <= hull * 1.001,
                            "kind {kind} piece at {q} ({:?}) is outside the hull {hull}",
                            pc.mat
                        );
                    }
                }
            }
        }
        // An uncrewed module stays empty.
        let p = Part::new(PartKind::Habitat).with("crew", 0.0).all_params();
        let mut d = Drawn::default();
        habitat(&mut d, &p);
        assert!(d.fixed.is_empty());
    }
}
