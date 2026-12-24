//! A new part comes made for the place it goes: an engine that lifts the stack on it, a wing
//! lying flat that becomes a tail at the tail and a fin on top, landing gear under the craft
//! with legs of one length, propellers under the stern that push forward. Only parts straight off the shelf: a copy keeps its own sizes.

use engine::prelude::*;
use engine_vehicles::craft::catalog::PartKind;
use engine_vehicles::craft::geometry::{self, Form};
use engine_vehicles::craft::{self, CraftDesign, CraftKind, Part, Placed, Symmetry};

use crate::editor::Editor;
use crate::hold::Spot;

/// "Moves with" of a wing: elevator and rudder.
const ELEVATOR: f32 = 2.0;
const RUDDER: f32 = 3.0;

/// Fit the new part `p` to its place.
pub fn fit(p: &mut Part, spot: &Spot, ed: &Editor) {
    let node = p.attach.node.as_str();
    match p.part {
        PartKind::RocketEngine if node == "bottom" => engine(p, ed),
        PartKind::Wheel if node == "wheel_front" => p.set("steer", 1.0),
        PartKind::Wing if node == "surface" => wing(p, spot, ed),
        PartKind::Gear if node == "surface" => gear(p, spot, ed),
        PartKind::Screw | PartKind::Rudder if node == "surface" => stern(p, spot, ed),
        PartKind::Gondola | PartKind::Fin | PartKind::Propeller if node == "surface" => {
            airship(p, spot, ed);
        }
        _ => {}
    }
}

fn parent<'a>(spot: &Spot, ed: &'a Editor) -> Option<&'a Placed> {
    ed.placed.iter().find(|q| q.source == spot.parent)
}

fn round(q: &Placed) -> bool {
    matches!(
        Form::of(q.kind, &q.params),
        Form::Lathe { .. } | Form::Loft(_)
    )
}

/// Does the round body `q` lie along the craft?
fn lies(q: &Placed) -> bool {
    let along = q.to_craft(Vec3::Y) - q.to_craft(Vec3::ZERO);
    along.z.abs() > 0.8
}

/// A rocket engine lifts what stands on it: the usual one can leave a first rocket standing
/// on the pad.
fn engine(p: &mut Part, ed: &Editor) {
    if !ed.design.kind.vertical() {
        return;
    }
    // One and a half times the weight, and a tenth more for the air the nozzle pushes against.
    let kn = ed.stats.mass_kg * 9.81 * 1.5 * 1.1 / 1000.0;
    let most = p.part.def().param("thrust_kn").map_or(5000.0, |s| s.max);
    p.set("thrust_kn", ((kn / 10.0).ceil() * 10.0).clamp(20.0, most));
}

/// A wing lies flat along the body. On a plane its size goes by the body's length, and behind
/// the main wing it is a tailplane, on the middle line a fin with a rudder.
fn wing(p: &mut Part, spot: &Spot, ed: &Editor) {
    let Some(body) = parent(spot, ed).filter(|q| round(q)) else {
        return;
    };
    p.attach.rotation_deg.x += 90.0;
    if ed.design.kind != CraftKind::Plane || !lies(body) {
        return;
    }
    let (lo, hi) = craft::resolve::bounds(std::slice::from_ref(body));
    let len = (hi.z - lo.z).max(0.5);
    let main = ed
        .placed
        .iter()
        .filter(|q| q.kind == PartKind::Wing)
        .max_by(|a, b| a.params.get("span").total_cmp(&b.params.get("span")))
        .map(|q| q.to_craft(Vec3::ZERO).z);
    let mut sizes = |of: [f32; 3], rest: &[(&str, f32)]| {
        for (key, k) in ["span", "root_chord", "tip_chord"].into_iter().zip(of) {
            // Even figures, to 5 cm.
            p.set(key, ((len * k * 20.0).round() / 20.0).max(0.1));
        }
        for (key, v) in rest {
            p.set(key, *v);
        }
    };
    if spot.symmetry.copies() <= 1 && middle(spot) {
        sizes(
            [0.17, 0.16, 0.08],
            &[
                ("sweep_deg", 32.0),
                ("dihedral_deg", 0.0),
                ("camber", 0.0),
                ("thickness", 0.1),
                ("flap", 0.35),
                ("control", RUDDER),
            ],
        );
    } else if main.is_some_and(|z| spot.at.z > z + len * 0.2) {
        sizes(
            [0.22, 0.13, 0.08],
            &[
                ("sweep_deg", 8.0),
                ("dihedral_deg", 0.0),
                ("camber", 0.0),
                ("thickness", 0.1),
                ("flap", 0.35),
                ("control", ELEVATOR),
            ],
        );
    } else {
        sizes([0.64, 0.21, 0.14], &[]);
    }
}

/// Is the spot on the craft's middle line?
fn middle(spot: &Spot) -> bool {
    spot.at.x.abs() < 0.02
        || (spot.attach.around_deg - 90.0).abs() < 0.5
        || (spot.attach.around_deg - 270.0).abs() < 0.5
}

/// Landing gear hangs below, wherever the cursor is. The first leg ahead of the centre of mass
/// goes on the middle line and steers.
fn gear(p: &mut Part, spot: &Spot, ed: &Editor) {
    let Some(q) = parent(spot, ed) else { return };
    let a = p.attach.around_deg.rem_euclid(360.0);
    match Form::of(q.kind, &q.params) {
        // A panel's underside.
        Form::Panel { .. } => {
            let down = [90.0, 270.0].into_iter().min_by(|x, y| {
                let n = |a: f32| {
                    let (at, n) = geometry::surface(q.kind, &q.params, p.attach.along, a);
                    (q.to_craft(at + n) - q.to_craft(at)).y
                };
                n(*x).total_cmp(&n(*y))
            });
            p.attach.around_deg = down.unwrap_or(a);
            p.attach.offset.y = 0.0;
        }
        Form::Lathe { .. } | Form::Loft(_) if lies(q) => {
            let below = if a > 180.0 { 360.0 - a } else { a };
            let middle =
                |g: &&Placed| g.kind == PartKind::Gear && g.to_craft(Vec3::ZERO).x.abs() < 0.05;
            p.attach.around_deg =
                if spot.at.z < ed.stats.com.z - 0.5 && !ed.placed.iter().any(|g| middle(&g)) {
                    // The nose leg: one, on the middle line.
                    90.0
                } else {
                    // Legs in a pair splay, but reach down.
                    below.clamp(50.0, 130.0)
                };
        }
        _ => {}
    }
    if ed.design.kind != CraftKind::Plane {
        return;
    }
    let (lo, hi) = craft::resolve::bounds(&ed.placed);
    let len = (hi.z - lo.z).max(0.5);
    let r = ((len * 0.026 * 100.0).round() / 100.0).clamp(0.14, 0.6);
    p.set("wheel_radius", r);
    p.set(
        "height",
        ((len * 0.09 * 20.0).round() / 20.0).clamp(0.5, 3.0),
    );
    if middle(spot) || (p.attach.around_deg - 90.0).abs() < 0.5 && round(q) {
        p.symmetry = Symmetry::NONE;
        p.set("steer", f32::from(spot.at.z < ed.stats.com.z));
    }
}

/// Under a hull's stern: propellers in a pair either side of the keel (or one on it), and the
/// rudder behind them.
fn stern(p: &mut Part, spot: &Spot, ed: &Editor) {
    let Some(hull) = parent(spot, ed).filter(|q| q.kind == PartKind::Hull) else {
        return;
    };
    let beam = hull.params.get("beam");
    p.attach.offset = Vec3::ZERO;
    if p.part == PartKind::Rudder {
        p.symmetry = Symmetry::NONE;
        p.attach.along = 0.975;
        p.attach.around_deg = 270.0;
        p.set("span", beam * 0.2);
        p.set("chord", beam * 0.145);
        return;
    }
    let d = beam * 0.17;
    p.set("diameter", d);
    p.attach.along = 0.88;
    p.attach.out_m = d * 0.67;
    p.attach.around_deg = if p.symmetry.copies() > 1 {
        282.0
    } else {
        270.0
    };
}

/// What goes on an airship's envelope: the gondola hangs below, fins make a cross at the tail,
/// propellers stand off the side of what they are on.
fn airship(p: &mut Part, spot: &Spot, ed: &Editor) {
    let Some(q) = parent(spot, ed).filter(|_| ed.design.kind == CraftKind::Airship) else {
        return;
    };
    let hull = q.kind == PartKind::Envelope;
    let (len, wide) = (q.params.get("length"), q.params.get("diameter"));
    match p.part {
        PartKind::Gondola if hull => {
            p.symmetry = Symmetry::NONE;
            p.attach.around_deg = 90.0;
            p.set("length", len * 0.19);
            p.set("width", wide * 0.17);
            p.set("height", wide * 0.145);
            // Its roof is let into the round belly.
            p.attach.out_m = -0.02 * wide;
        }
        PartKind::Fin if hull => {
            if p.attach.along < 0.35 {
                p.symmetry = Symmetry::radial(4);
                p.attach.around_deg = (p.attach.around_deg / 45.0).round() * 45.0;
            }
            p.set("span", wide * 0.28);
            p.set("root_chord", len * 0.093);
            p.set("tip_chord", len * 0.053);
            p.set("sweep_deg", 35.0);
            p.set("control", 1.0);
            p.set("hinge", 0.3);
            p.attach.out_m = -0.017 * wide;
        }
        PartKind::Propeller => p.attach.out_m = p.param("diameter") * 0.55,
        _ => {}
    }
}

/// Once the new part `id` is on: a craft's engines push it forward, and gear reaches the ground.
pub fn settle(design: &mut CraftDesign, placed: &mut Vec<Placed>, id: u32, turn: Vec3) {
    let Some(p) = design.part(id) else { return };
    let pushes = matches!(
        p.part,
        PartKind::Jet | PartKind::Propeller | PartKind::Screw
    );
    if pushes && !design.kind.vertical() && design.root().is_some_and(|r| r.id != id) {
        // Turns by hand come on top.
        let set = |design: &mut CraftDesign, deg: Vec3| {
            if let Some(p) = design.part_mut(id) {
                p.attach.rotation_deg = deg;
            }
        };
        set(design, Vec3::ZERO);
        craft::presets::aim(design, id, Vec3::Y, Vec3::NEG_Z);
        let ahead = design
            .part(id)
            .map_or(Vec3::ZERO, |p| p.attach.rotation_deg);
        set(design, ahead + turn);
        *placed = craft::resolve(design);
    }
    level(design, placed, id);
}

/// Give the new gear `id` legs that reach the ground with the gear already there.
fn level(design: &mut CraftDesign, placed: &mut Vec<Placed>, id: u32) {
    if design.part(id).is_none_or(|p| p.part != PartKind::Gear) {
        return;
    }
    let foot = |placed: &[Placed], own: bool| {
        placed
            .iter()
            .filter(|q| q.kind == PartKind::Gear && (q.source == id) == own)
            .map(|q| q.craft_bounds().0.y)
            .reduce(f32::min)
    };
    let Some(ground) = foot(placed, false) else {
        return;
    };
    for _ in 0..3 {
        let Some(at) = foot(placed, true) else { return };
        if (at - ground).abs() < 0.01 {
            return;
        }
        let Some(p) = design.part_mut(id) else { return };
        let h = p.param("height") + at - ground;
        p.set("height", h);
        *placed = craft::resolve(design);
    }
}
