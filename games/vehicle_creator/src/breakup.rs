//! Structural failure in flight: the joints worked out in the Structure tab
//! ([`engine_vehicles::craft::structure`]) hold the aircraft together while it flies, and
//! a pull past what one can take breaks it off. Each joint's use per g is worked out at
//! take-off (the craft fully fuelled, its wings carrying it); the live load factor scales
//! it, and at the safety factor (the material's real strength) the part and everything
//! hanging on it come away: its lift goes, and its pieces fly on as a wreck of their own.
//!
//! The pull-up test (`--pull`, or "Pull until it breaks" in the Structure tab) starts the
//! aircraft fast and high and has the test pilot haul the stick back.

use engine::prelude::*;
use engine::world::physics::{Collider, ColliderShape, RigidBody, Velocity};
use engine_vehicles::craft::catalog::PartKind;
use engine_vehicles::craft::mesh::CraftVisual;
use engine_vehicles::craft::structure::{self, Case, Push};
use engine_vehicles::craft::{CraftKind, physics};
use engine_vehicles::visuals::{
    GearFold, HeatGlow, PlumeVisual, PropellerPart, PropellerVisual, SurfaceVisual, WheelVisual,
};
use engine_vehicles::{Aircraft, VehicleTelemetry};

use crate::editor::Editor;
use crate::flight::Flight;

/// One joint's strength in flight.
#[derive(Debug, Clone)]
struct Limit {
    child: usize,
    /// Its use (stress over allowable) for each g pulled.
    per_g: f32,
    /// The part and everything hanging on it.
    subtree: Vec<usize>,
    name: String,
    material: String,
}

/// The flight being watched.
#[derive(Default)]
pub struct Watch {
    body: Option<Entity>,
    limits: Vec<Limit>,
    fs: f32,
    gone: Vec<bool>,
    /// The load factor, smoothed over a few frames (the first instants of a flight and a
    /// single contact spike are not a sustained pull).
    g: f32,
}

/// Each joint's use per g for an aircraft carried on its wings.
fn limits(ed: &Editor) -> (Vec<Limit>, f32) {
    let placed = &ed.placed;
    let case = Case {
        name: "1 g".into(),
        blurb: String::new(),
        n: Vec3::Y,
        push: Push::Lift,
        fuel: 1.0,
    };
    let loads = structure::analyse(&ed.design, placed, &case);
    let mut kids: Vec<Vec<usize>> = vec![Vec::new(); placed.len()];
    for (i, p) in placed.iter().enumerate() {
        if let Some(q) = p.parent {
            kids[q].push(i);
        }
    }
    let out = loads
        .joints
        .iter()
        .map(|j| {
            let mut subtree = vec![j.child];
            let mut k = 0;
            while k < subtree.len() {
                subtree.extend(kids[subtree[k]].iter().copied());
                k += 1;
            }
            Limit {
                child: j.child,
                per_g: j.used,
                subtree,
                name: j.name.clone(),
                material: j.material.clone(),
            }
        })
        .collect();
    (out, loads.safety_factor)
}

/// Watches the aircraft in flight and breaks off whatever is pulled past its strength.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn breakup(
    mut commands: Commands,
    time: Res<Time>,
    mut editor: ResMut<Editor>,
    mut flight: ResMut<Flight>,
    mut watch: Local<Watch>,
    mut bodies: Query<(&Transform, &Velocity, &VehicleTelemetry, &mut Aircraft)>,
    visuals: Query<(Entity, &CraftVisual, &ChildOf, &Transform), Without<VehicleTelemetry>>,
) {
    let Some(body) = flight.body else {
        watch.body = None;
        return;
    };
    if !matches!(editor.design.kind, CraftKind::Plane) {
        return;
    }
    if watch.body != Some(body) {
        let (limits, fs) = limits(&editor);
        *watch = Watch {
            body: Some(body),
            gone: vec![false; editor.placed.len()],
            limits,
            fs,
            g: 1.0,
        };
    }
    let Ok((tf, vel, tel, mut aircraft)) = bodies.get_mut(body) else {
        return;
    };
    if flight.t < 0.5 || !tel.g_load.is_finite() {
        return;
    }
    let k = (time.delta_secs() * 6.0).min(1.0);
    watch.g += (tel.g_load - watch.g) * k;
    let g = watch.g;
    if g <= 1.0 {
        return;
    }
    // The first joint to go at this load (the rest of its side goes with it).
    let fs = watch.fs;
    let Some(l) = watch
        .limits
        .iter()
        .filter(|l| !watch.gone[l.child] && g * l.per_g >= fs)
        .max_by(|a, b| a.per_g.total_cmp(&b.per_g))
        .cloned()
    else {
        return;
    };
    // Mirror copies carry the same load and go together.
    let twins: Vec<Limit> = watch
        .limits
        .iter()
        .filter(|o| {
            !watch.gone[o.child]
                && o.name == l.name
                && (o.per_g - l.per_g).abs() <= 0.02 * l.per_g.max(1e-6)
        })
        .cloned()
        .collect();
    let placed = editor.placed.clone();
    for t in &twins {
        let mut lost = Vec::new();
        for &i in &t.subtree {
            if !watch.gone[i] {
                watch.gone[i] = true;
                lost.push(i);
            }
        }
        if lost.is_empty() {
            continue;
        }
        // Its lift goes: every strip of every surface it carried.
        let indices: Vec<String> = lost.iter().map(|&i| placed[i].index.to_string()).collect();
        for s in aircraft.surfaces.iter_mut() {
            let tail = s.name.rsplit(' ').next().unwrap_or("");
            let id = tail.split('.').next().unwrap_or("");
            if indices.iter().any(|x| x == id) {
                s.span = 1e-4;
                s.chord = 1e-4;
            }
        }
        // Its pieces fly on as a wreck: centred on its own mass, moving with the aircraft at
        // that point, kicked on by the lift it was carrying and spinning about its root.
        let (mut m, mut c) = (0.0f32, Vec3::ZERO);
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for &i in &lost {
            let mi = physics::mass(placed[i].kind, &placed[i].params);
            let w = mi.dry_kg + mi.propellant_kg;
            m += w;
            c += placed[i].to_craft(mi.com) * w;
            let (a, b) = placed[i].craft_bounds();
            lo = lo.min(a);
            hi = hi.max(b);
        }
        let c = c / m.max(1e-3);
        let up = tf.rotation * Vec3::Y;
        let r = tf.rotation * c;
        let side = r.dot(tf.rotation * Vec3::X).signum();
        let linear = vel.linear + vel.angular.cross(r) + up * (2.0 + g * 1.2);
        let angular = vel.angular + tf.rotation * Vec3::new(0.0, 0.4, side * -2.5);
        let at = Transform {
            translation: tf.translation + r.as_dvec3(),
            rotation: tf.rotation,
            scale: Vec3::ONE,
        };
        let wreck = commands
            .spawn((
                Name::new(format!("wreck: {}", t.name)),
                at,
                RigidBody::dynamic().with_mass(m.max(1.0)),
                Collider {
                    shape: ColliderShape::Cuboid {
                        half_extents: ((hi - lo) * 0.5).max(Vec3::splat(0.05)),
                    },
                    ..Default::default()
                },
                Velocity { linear, angular },
                engine_vehicles::crash::Debris { age: 0.0 },
            ))
            .id();
        for (e, tag, parent, ptf) in &visuals {
            if parent.parent() != body || !lost.contains(&tag.placed) {
                continue;
            }
            let mut local = *ptf;
            local.translation -= c.as_dvec3();
            commands
                .entity(e)
                .insert((ChildOf(wreck), local))
                .remove::<(
                    SurfaceVisual,
                    PropellerVisual,
                    PropellerPart,
                    WheelVisual,
                    GearFold,
                    PlumeVisual,
                    HeatGlow,
                )>();
        }
    }
    let what = if twins.len() > 1 {
        format!("{} ×{}", l.name, twins.len())
    } else {
        l.name.clone()
    };
    let wing = flight.broke.is_none() && placed[l.child].kind == PartKind::Wing;
    let line = format!(
        "At {g:.1} g the {} broke ({}, {:.0}% of its limit per g){}.",
        what.to_lowercase(),
        l.material,
        l.per_g * 100.0,
        if wing { ": the wings are gone" } else { "" }
    );
    tracing::info!("breakup: {line} ({:.2} s into the flight)", flight.t);
    flight.broke = Some(g);
    flight.report.push(line.clone());
    editor.note = line;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_steel_airliner_would_break_well_below_the_aluminium_one() {
        let al = Editor::new("twin_jet");
        let (la, fs) = limits(&al);
        let mut steel = Editor::new("twin_jet");
        steel.edit(|d| *d = structure::built_in(d, "ss304l"));
        let (ls, _) = limits(&steel);
        let worst = |l: &[Limit]| l.iter().map(|l| l.per_g).fold(0.0, f32::max);
        // Breaking load factor: the safety factor over the use per g.
        let (ga, gs) = (fs / worst(&la), fs / worst(&ls));
        assert!(gs < 4.5 && gs > 2.5, "steel breaks at {gs} g");
        assert!(ga > gs * 1.8, "aluminium breaks at {ga} g, steel at {gs} g");
    }
}
