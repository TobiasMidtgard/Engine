//! Docking: two ships joined at their docking ports become one.
//!
//! - [`ports`]: a piece's docking ports, where each meets another (the hatch's plane) and
//!   which way it faces, and whether something is already fastened to it.
//! - [`Docking`]: put it on a ship closing on another, naming the two ports. Each step
//!   [`docking_system`] measures the ports against each other; when the chaser's ring touches
//!   the target's inside its guide petals, slowly enough and straight enough, the latches
//!   catch (soft capture), the rings pull the two square and the hooks close (hard dock).
//!   Touching outside those limits is a failed contact, noted, and the chaser is left to back
//!   off and try again.
//! - On the hard dock the chaser's parts move onto the target's body ([`merge`]): one rigid
//!   body, one mass, one collider, momentum kept. The target's control stays in charge; the
//!   chaser's parts, models and propellant come along. [`Docked`] on the joined body keeps
//!   how each contact went.
//!
//! The limits are those of the androgynous ports flown to the International Space Station
//! (the International Docking System Standard, IDSS IDD rev. E, 2016: closing 0.05 to
//! 0.10 m/s, up to 0.1 m off the axis, 4° of angle and 0.04 m/s sideways), widened a little
//! at the top as real capture rings are.

use engine_core::math::{DVec3, Quat, Vec3};
use engine_core::prelude::*;
use engine_world::physics::{RigidBody, Velocity};
use engine_world::{Gravity, SimulationFocus};

use super::RocketPart;
use super::design::RocketDesign;
use super::flight::{Rocket, apply_mass, part_transform, piece_collider, rebase, rebase_shift};

/// A docking port on a piece.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Port {
    /// The port's part slot.
    pub slot: usize,
    /// The middle of its mating face (where its hatch is), in the piece's axes, m.
    pub at: Vec3,
    /// Which way it faces (out of the ship), unit, in the piece's axes.
    pub axis: Vec3,
    /// Its ring's radius, m.
    pub radius_m: f32,
    /// Nothing is fastened to its face.
    pub free: bool,
}

/// The creator's catalogue id of a docking port part.
pub const PORT_CATALOG: &str = "docking_port";

/// Is this part a docking port?
pub fn is_port(design: &RocketDesign, slot: usize) -> bool {
    design.parts[slot].catalog == PORT_CATALOG
}

/// The docking ports of a set of parts (a piece of a design).
pub fn ports(design: &RocketDesign, parts: &[usize]) -> Vec<Port> {
    parts
        .iter()
        .copied()
        .filter(|&i| is_port(design, i))
        .map(|i| {
            let p = &design.parts[i];
            let axis = (p.rotation * Vec3::Y).normalize_or(Vec3::Y);
            // The drawn ring is 8% wider than the port's radius; the hatch sits 0.3 radius out.
            let r = p.radius_m / 1.08;
            let at = p.position + axis * (0.3 * r);
            let on_face = |q: Vec3| (q - p.position).dot(axis) > 0.05;
            // Taken: a part hangs from its face, or it hangs by its face from its parent.
            let child = parts.iter().any(|&j| {
                j != i
                    && design.parts[j].parent == Some(p.part)
                    && on_face(design.parts[j].position)
            });
            let parent = p
                .parent
                .and_then(|q| design.slot(q))
                .is_some_and(|q| parts.contains(&q) && on_face(design.parts[q].position));
            Port {
                slot: i,
                at,
                axis,
                radius_m: r,
                free: !child && !parent,
            }
        })
        .collect()
}

/// What makes a contact a capture.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CaptureLimits {
    /// Closing speed, m/s: at most (faster bounces off or damages the ring).
    pub closing_max_ms: f32,
    /// Off the axis, m.
    pub offset_max_m: f32,
    /// Angle between the two axes (from straight opposite), degrees.
    pub angle_max_deg: f32,
    /// Sideways speed, m/s.
    pub lateral_speed_max_ms: f32,
    /// How close the faces come before the latches reach, m.
    pub reach_m: f32,
}

impl Default for CaptureLimits {
    fn default() -> Self {
        Self {
            closing_max_ms: 0.15,
            offset_max_m: 0.12,
            angle_max_deg: 5.0,
            lateral_speed_max_ms: 0.05,
            reach_m: 0.06,
        }
    }
}

/// How a contact went.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DockingContact {
    /// Space-free time: the chaser's [`Docking::elapsed_s`] at contact, s.
    pub at_s: f64,
    pub closing_ms: f32,
    pub offset_m: f32,
    pub angle_deg: f32,
    pub lateral_speed_ms: f32,
    pub captured: bool,
    /// Why not, when it wasn't.
    pub why: String,
    /// The two ships' names.
    pub chaser: String,
    pub target: String,
    /// Mass joined, kg (the chaser's), and the whole after.
    pub chaser_kg: f32,
    pub joined_kg: f32,
}

/// Put on a ship to dock it with `target` (its port at part slot `target_port`, ours at
/// `port`). Measured each step; on a capture the ship is joined to the target and this
/// entity is gone (its parts live on, on the target's body).
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Docking {
    #[serde(skip)]
    pub target: Option<Entity>,
    pub port: usize,
    pub target_port: usize,
    pub limits: CaptureLimits,
    /// Seconds since it was put on.
    pub elapsed_s: f64,
    /// The faces' gap along the target's axis (negative: pressed in), m, and the rest of the
    /// last measurement, for flight displays and guidance.
    pub gap_m: f32,
    pub offset_m: f32,
    pub angle_deg: f32,
    pub closing_ms: f32,
    /// Contacts that did not catch.
    pub misses: Vec<DockingContact>,
    /// Touching now (no new contact is counted until the faces part again).
    pub touching: bool,
}

impl Default for Docking {
    fn default() -> Self {
        Self {
            target: None,
            port: 0,
            target_port: 0,
            limits: CaptureLimits::default(),
            elapsed_s: 0.0,
            gap_m: f32::INFINITY,
            offset_m: 0.0,
            angle_deg: 0.0,
            closing_ms: 0.0,
            misses: Vec::new(),
            touching: false,
        }
    }
}

/// The dockings a body has taken, on the joined body.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Docked {
    pub contacts: Vec<DockingContact>,
}

/// Where two ports stand against each other.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PortsMeasure {
    /// Gap between the faces along the target port's axis, m (negative: overlapping).
    pub gap_m: f64,
    /// The chaser port's middle off the target port's axis, m.
    pub offset_m: f64,
    /// The two axes from straight opposite, degrees.
    pub angle_deg: f64,
    /// Closing speed along the axis (positive: closing), m/s.
    pub closing_ms: f64,
    /// Speed across the axis, m/s.
    pub lateral_ms: f64,
}

/// A port's face in the world: middle and facing (unit), from its body's pose.
pub fn port_in_world(port: &Port, tf: &Transform) -> (DVec3, DVec3) {
    (
        tf.translation + (tf.rotation * port.at).as_dvec3(),
        (tf.rotation * port.axis).as_dvec3().normalize(),
    )
}

/// The velocity of a body's point (world), from its velocity about its centre of mass.
fn point_velocity(tf: &Transform, body: &RigidBody, vel: &Velocity, p: DVec3) -> DVec3 {
    let com = tf.translation + (tf.rotation * body.center_of_mass.unwrap_or(Vec3::ZERO)).as_dvec3();
    vel.linear.as_dvec3() + vel.angular.as_dvec3().cross(p - com)
}

/// Measure a chaser's port against a target's (velocities inertial, world axes).
pub fn measure(target: (DVec3, DVec3, DVec3), chaser: (DVec3, DVec3, DVec3)) -> PortsMeasure {
    let (tp, ta, tv) = target;
    let (cp, ca, cv) = chaser;
    let d = cp - tp;
    let along = d.dot(ta);
    let across = d - ta * along;
    let dv = cv - tv;
    let closing = -dv.dot(ta);
    PortsMeasure {
        gap_m: along,
        offset_m: across.length(),
        angle_deg: ca.angle_between(-ta).to_degrees(),
        closing_ms: closing,
        lateral_ms: (dv + ta * closing).length(),
    }
}

/// Join `chaser` onto `target` at the two port slots: the chaser's parts (as placed now,
/// `chaser_tf` against `target_tf`) are pulled square onto the target's port and added to its
/// design, links, propellant and engines. Returns the joined rocket and, for each part the
/// chaser brought, its old slot and its new one.
pub fn merge(
    target: &Rocket,
    target_tf: &Transform,
    target_port: usize,
    chaser: &Rocket,
    chaser_tf: &Transform,
    chaser_port: usize,
) -> (Rocket, Vec<(usize, usize)>) {
    let mut out = target.clone();
    // The target's own staging stays as it was (the chaser's parts carry stage numbers too).
    if out.design.stages.is_empty() {
        out.design.stages = target.design.sequence();
    }
    let base = out.design.parts.len();
    let offset = target
        .design
        .parts
        .iter()
        .map(|p| p.part)
        .max()
        .unwrap_or(0)
        + 1;
    // Chaser placed in the target's axes.
    let inv = target_tf.rotation.inverse();
    let rel_rot = inv * chaser_tf.rotation;
    let rel_pos = (inv.as_dquat() * (chaser_tf.translation - target_tf.translation)).as_vec3();
    let place = |p: Vec3| rel_pos + rel_rot * p;
    // Pull square: turn the chaser about its port so its axis is straight opposite the
    // target's, then slide it face to face.
    let tport = ports(&target.design, &[target_port]);
    let cport = ports(&chaser.design, &[chaser_port]);
    let (fix_rot, fix_at, fix_to) = match (tport.first(), cport.first()) {
        (Some(t), Some(c)) => {
            let c_axis = rel_rot * c.axis;
            let q = Quat::from_rotation_arc(c_axis.normalize(), -t.axis);
            (q, place(c.at), t.at)
        }
        _ => (Quat::IDENTITY, Vec3::ZERO, Vec3::ZERO),
    };
    let square = |p: Vec3| fix_to + fix_rot * (p - fix_at);
    let mut map = Vec::new();
    for (k, &old) in chaser.parts.iter().enumerate() {
        let new = base + k;
        map.push((old, new));
        let mut spec = chaser.design.parts[old].clone();
        spec.position = square(place(spec.position));
        spec.rotation = (fix_rot * rel_rot * spec.rotation).normalize();
        spec.part += offset;
        spec.parent = spec.parent.map(|q| q + offset);
        out.design.parts.push(spec);
        out.fuel.push(chaser.fuel[old]);
        out.engines.push(chaser.engines[old]);
        out.chutes.push(chaser.chutes[old]);
        out.part_entities
            .push(chaser.part_entities.get(old).copied().flatten());
        out.parts.push(new);
    }
    // Links: within the chaser as they were; its own root (and its port) onto the target's port.
    let slot_of = |old: usize| map.iter().find(|(o, _)| *o == old).map(|(_, n)| *n);
    let croot = chaser
        .parts
        .iter()
        .copied()
        .find(|&i| chaser.assembly.link.get(i).copied().flatten().is_none())
        .unwrap_or(chaser_port);
    for &(old, _) in &map {
        let link = chaser
            .assembly
            .link
            .get(old)
            .copied()
            .flatten()
            .and_then(slot_of);
        out.assembly.link.push(link);
    }
    for (old, new) in &map {
        if *old == croot || (*old == chaser_port && out.assembly.link[*new].is_none()) {
            out.assembly.link[*new] = Some(target_port);
        }
    }
    // The chaser's root, and any part whose parent stayed behind, hangs from the target's
    // port (so the port reads as taken).
    let brought: Vec<u32> = map
        .iter()
        .map(|(o, _)| chaser.design.parts[*o].part + offset)
        .collect();
    let port_part = target.design.parts[target_port].part;
    for &(old, new) in &map {
        let p = &mut out.design.parts[new];
        if old == croot || p.parent.is_none_or(|q| !brought.contains(&q)) {
            p.parent = Some(port_part);
        }
    }
    out.telemetry.stages = out.design.sequence().len();
    (out, map)
}

/// Measures every [`Docking`] ship against its target and joins them on a capture.
#[allow(clippy::type_complexity)]
pub fn docking_system(
    mut commands: Commands,
    time: Res<Time>,
    gravity: Res<Gravity>,
    mut q: Query<(
        Entity,
        &mut Rocket,
        &Transform,
        &Velocity,
        &mut RigidBody,
        Option<&mut Docking>,
        Option<&SimulationFocus>,
        Option<&mut Docked>,
        Option<&Name>,
    )>,
) {
    let dt = time.delta_secs_f64();
    let chasers: Vec<Entity> = q
        .iter()
        .filter_map(|(e, _, _, _, _, d, ..)| d.and_then(|d| d.target).map(|_| e))
        .collect();
    for chaser_e in chasers {
        let Some(target_e) = q
            .get(chaser_e)
            .ok()
            .and_then(|(_, _, _, _, _, d, ..)| d.and_then(|d| d.target))
        else {
            continue;
        };
        let Ok(
            [
                (_, mut trocket, ttf, tvel, mut tbody, _, tfocus, tdocked, tname),
                (_, crocket, ctf, cvel, cbody, cdock, cfocus, _, cname),
            ],
        ) = q.get_many_mut([target_e, chaser_e])
        else {
            continue;
        };
        let Some(mut dock) = cdock else { continue };
        dock.elapsed_s += dt;
        let (Some(tp), Some(cp)) = (
            ports(&trocket.design, &[dock.target_port]).first().copied(),
            ports(&crocket.design, &[dock.port]).first().copied(),
        ) else {
            continue;
        };
        if !trocket.parts.contains(&tp.slot) || !crocket.parts.contains(&cp.slot) {
            continue;
        }
        let (tpos, taxis) = port_in_world(&tp, ttf);
        let (cpos, caxis) = port_in_world(&cp, ctf);
        let tv =
            gravity.inertial_velocity(tpos, Vec3::ZERO) + point_velocity(ttf, &tbody, tvel, tpos);
        let cv =
            gravity.inertial_velocity(cpos, Vec3::ZERO) + point_velocity(ctf, &cbody, cvel, cpos);
        let m = measure((tpos, taxis, tv), (cpos, caxis, cv));
        dock.gap_m = m.gap_m as f32;
        dock.offset_m = m.offset_m as f32;
        dock.angle_deg = m.angle_deg as f32;
        dock.closing_ms = m.closing_ms as f32;
        let lim = dock.limits;
        let ring = tp.radius_m.max(cp.radius_m) as f64;
        // In reach: faces together, the ring inside the petals.
        let reach = m.gap_m <= lim.reach_m as f64 && m.gap_m > -0.5 && m.offset_m < ring;
        if !reach {
            if m.gap_m > lim.reach_m as f64 + 0.05 {
                dock.touching = false;
            }
            continue;
        }
        if dock.touching {
            continue;
        }
        dock.touching = true;
        let mut why = Vec::new();
        if m.closing_ms > lim.closing_max_ms as f64 {
            why.push(format!("closing {:.3} m/s", m.closing_ms));
        }
        if m.closing_ms < 0.0 {
            why.push("backing away".to_string());
        }
        if m.offset_m > lim.offset_max_m as f64 {
            why.push(format!("{:.3} m off the axis", m.offset_m));
        }
        if m.angle_deg > lim.angle_max_deg as f64 {
            why.push(format!("{:.1}° askew", m.angle_deg));
        }
        if m.lateral_ms > lim.lateral_speed_max_ms as f64 {
            why.push(format!("sliding {:.3} m/s", m.lateral_ms));
        }
        let (tm, ..) = trocket.mass_properties();
        let (cm, ..) = crocket.mass_properties();
        let mut contact = DockingContact {
            at_s: dock.elapsed_s,
            closing_ms: m.closing_ms as f32,
            offset_m: m.offset_m as f32,
            angle_deg: m.angle_deg as f32,
            lateral_speed_ms: m.lateral_ms as f32,
            captured: why.is_empty(),
            why: why.join(", "),
            chaser: cname.map_or(crocket.design.name.clone(), |n| n.to_string()),
            target: tname.map_or(trocket.design.name.clone(), |n| n.to_string()),
            chaser_kg: cm,
            joined_kg: tm + cm,
        };
        if !contact.captured {
            engine_core::log::info!(
                "docking: {} touched {} but did not catch: {}",
                contact.chaser,
                contact.target,
                contact.why
            );
            dock.misses.push(contact);
            continue;
        }
        // Hard dock: one body.
        let (mut joined, map) = merge(&trocket, ttf, tp.slot, &crocket, ctf, cp.slot);
        // Momentum kept: the joined centre of mass moves at the mass-weighted velocity.
        let total = (tm + cm).max(1.0) as f64;
        let v = (tvel.linear.as_dvec3() * tm as f64 + cvel.linear.as_dvec3() * cm as f64) / total;
        let w = (tvel.angular.as_dvec3() * tm as f64 + cvel.angular.as_dvec3() * cm as f64) / total;
        // Origin to the new centre of mass (see `flight::REBASE_M`).
        let (_, com, _) = joined.mass_properties();
        let shift = rebase_shift(com);
        rebase(&mut joined.design, shift);
        let new_tf = Transform {
            translation: ttf.translation + (ttf.rotation * shift).as_dvec3(),
            ..*ttf
        };
        for &(old, new) in &map {
            if let Some(e) = crocket.part_entities.get(old).copied().flatten() {
                let p = &joined.design.parts[new];
                commands.entity(e).insert((
                    ChildOf(target_e),
                    part_transform(&joined.design, new),
                    RocketPart {
                        index: p.part,
                        stage: p.stage,
                    },
                ));
            }
        }
        for &i in &trocket.parts {
            if shift != Vec3::ZERO
                && let Some(e) = joined.part_entities.get(i).copied().flatten()
            {
                commands.entity(e).insert(part_transform(&joined.design, i));
            }
        }
        commands.entity(target_e).insert((
            new_tf,
            piece_collider(&joined.design, &joined.parts, joined.legs >= 1.0),
            Velocity {
                linear: v.as_vec3(),
                angular: w.as_vec3(),
            },
        ));
        if let Some(f) = cfocus {
            let p = tfocus.map_or(f.priority, |t| t.priority.max(f.priority));
            commands
                .entity(target_e)
                .insert(SimulationFocus { priority: p });
        }
        engine_core::log::info!(
            "docking: {} caught {} closing at {:.3} m/s, {:.3} m off the axis, {:.2}° askew; {:.1} t joined",
            contact.target,
            contact.chaser,
            contact.closing_ms,
            contact.offset_m,
            contact.angle_deg,
            contact.joined_kg / 1e3
        );
        contact.captured = true;
        match tdocked {
            Some(mut d) => d.contacts.push(contact),
            None => {
                commands.entity(target_e).insert(Docked {
                    contacts: vec![contact],
                });
            }
        }
        *trocket = joined;
        apply_mass(&trocket, &mut tbody);
        commands.entity(chaser_e).despawn();
    }
}

/// Put on a docked body to let go of what is fastened to its port at part slot `port`: the
/// hooks open and the springs push the two apart at `push_ms` (Soyuz leaves the station at
/// about 0.1 m/s). The ship leaves as a body of its own, its own staging with it, named as it
/// docked; it gets [`Undocked`]. Taken off again once done.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Undock {
    pub port: usize,
    /// Speed the two part at, m/s.
    pub push_ms: f32,
}

impl Default for Undock {
    fn default() -> Self {
        Self {
            port: 0,
            push_ms: 0.1,
        }
    }
}

/// On a ship that has undocked: the body it left and that body's port.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct Undocked {
    pub from: Entity,
    pub port: usize,
    /// The ship's name (as it docked).
    pub name: String,
}

/// Lets go of what each [`Undock`] body holds at its port (with staging, which flies the
/// pieces the same way).
#[allow(clippy::type_complexity)]
pub fn undock_system(
    mut commands: Commands,
    mut impulses: MessageWriter<engine_world::physics::ApplyImpulse>,
    mut q: Query<(
        Entity,
        &mut Rocket,
        &Transform,
        Option<&Velocity>,
        &crate::chassis::VehicleForces,
        &mut RigidBody,
        &Undock,
        Option<&Docked>,
    )>,
) {
    for (entity, mut rocket, tf, vel, forces, mut body, undock, docked) in &mut q {
        commands.entity(entity).remove::<Undock>();
        let port = undock.port;
        if !rocket.parts.contains(&port) || !is_port(&rocket.design, port) {
            continue;
        }
        // What hangs from the port's face.
        let p = rocket.design.parts[port].clone();
        let axis = (p.rotation * Vec3::Y).normalize_or(Vec3::Y);
        let held: Vec<usize> = rocket
            .parts
            .iter()
            .copied()
            .filter(|&i| {
                rocket.assembly.link[i] == Some(port)
                    && (rocket.design.parts[i].position - p.position).dot(axis) > 0.05
            })
            .collect();
        if held.is_empty() {
            continue;
        }
        for &i in &held {
            rocket.assembly.link[i] = None;
        }
        // Pushed apart at `push_ms`: the springs' impulse on the two masses.
        let root = rocket.design.root();
        let mask = rocket.mask();
        let pieces: Vec<Vec<usize>> = rocket
            .assembly
            .pieces(root)
            .into_iter()
            .map(|g| g.into_iter().filter(|&i| mask[i]).collect::<Vec<_>>())
            .filter(|g: &Vec<usize>| !g.is_empty())
            .collect();
        let mass = |g: &[usize]| super::flight::piece_mass(&rocket.design, g, &rocket.fuel).0;
        let total = mass(&rocket.parts);
        let ship = pieces
            .iter()
            .find(|g| g.contains(&held[0]))
            .map_or(0.0, |g| mass(g));
        let reduced = ship * (total - ship) / total.max(1.0);
        let separations = vec![(held[0], undock.push_ms * reduced)];
        let name = docked
            .and_then(|d| d.contacts.last())
            .map(|c| c.chaser.clone())
            .unwrap_or_else(|| "Ship".into());
        let spawned = super::flight::split_pieces(
            &mut commands,
            &mut impulses,
            entity,
            &mut rocket,
            tf,
            vel,
            forces,
            &mut body,
            &separations,
            true,
        );
        for (e, _) in spawned {
            engine_core::log::info!("docking: {name} undocked");
            let name = name.clone();
            commands.entity(e).insert((
                Undocked {
                    from: entity,
                    port,
                    name: name.clone(),
                },
                Name::new(name.clone()),
            ));
            commands.queue(move |world: &mut World| {
                let mut e = world.entity_mut(e);
                if let Some(mut r) = e.get_mut::<Rocket>() {
                    r.design.name = name.clone();
                }
                if let Some(mut v) = e.get_mut::<crate::chassis::Vehicle>() {
                    v.name = name;
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rocket::design::{PartKind, PartSpec};

    fn port(part: u32, parent: Option<u32>, at: Vec3, facing: Vec3) -> PartSpec {
        PartSpec {
            part,
            catalog: PORT_CATALOG.into(),
            name: "Docking port".into(),
            kind: PartKind::Structure,
            parent,
            position: at,
            rotation: Quat::from_rotation_arc(Vec3::Y, facing),
            radius_m: 0.8 * 1.08,
            length_m: 0.3,
            dry_mass_kg: 300.0,
            ..Default::default()
        }
    }

    fn body(part: u32, parent: Option<u32>, at: Vec3, mass: f32) -> PartSpec {
        PartSpec {
            part,
            name: "module".into(),
            parent,
            position: at,
            radius_m: 2.0,
            length_m: 6.0,
            dry_mass_kg: mass,
            ..Default::default()
        }
    }

    fn rocket(design: RocketDesign) -> Rocket {
        let n = design.parts.len();
        let mut r = Rocket::default();
        r.parts = (0..n).collect();
        r.assembly = super::super::design::Assembly::new(&design);
        r.fuel = vec![0.0; n];
        r.engines = vec![Default::default(); n];
        r.chutes = vec![Default::default(); n];
        r.part_entities = vec![None; n];
        r.controlled = true;
        r.design = design;
        r
    }

    fn station() -> Rocket {
        rocket(RocketDesign {
            name: "station".into(),
            parts: vec![
                body(0, None, Vec3::ZERO, 20_000.0),
                // Aft port, free; a top port with a module on its face.
                port(1, Some(0), Vec3::new(0.0, 0.0, 3.2), Vec3::Z),
                port(2, Some(0), Vec3::new(0.0, 3.2, 0.0), Vec3::Y),
                body(3, Some(2), Vec3::new(0.0, 6.5, 0.0), 5_000.0),
            ],
            stages: Vec::new(),
        })
    }

    fn ship() -> Rocket {
        rocket(RocketDesign {
            name: "ship".into(),
            parts: vec![
                body(0, None, Vec3::ZERO, 7_000.0),
                port(1, Some(0), Vec3::new(0.0, 3.2, 0.0), Vec3::Y),
            ],
            stages: Vec::new(),
        })
    }

    #[test]
    fn ports_know_which_are_free() {
        let s = station();
        let p = ports(&s.design, &s.parts);
        assert_eq!(p.len(), 2);
        let aft = p.iter().find(|p| p.slot == 1).unwrap();
        let top = p.iter().find(|p| p.slot == 2).unwrap();
        assert!(aft.free && !top.free, "{p:?}");
        assert!((aft.axis - Vec3::Z).length() < 1e-5);
        assert!((aft.at.z - (3.2 + 0.24)).abs() < 1e-4, "face at {}", aft.at);
    }

    #[test]
    fn measuring_two_ports_reads_gap_offset_angle_and_speeds() {
        let ta = DVec3::Z;
        let m = measure(
            (DVec3::ZERO, ta, DVec3::new(7_000.0, 0.0, 0.0)),
            (
                DVec3::new(0.05, 0.0, 1.0),
                (-DVec3::Z + DVec3::X * 0.035).normalize(),
                DVec3::new(7_000.02, 0.0, -0.1),
            ),
        );
        assert!((m.gap_m - 1.0).abs() < 1e-9);
        assert!((m.offset_m - 0.05).abs() < 1e-9);
        assert!((m.angle_deg - 2.0).abs() < 0.01, "{}", m.angle_deg);
        assert!((m.closing_ms - 0.1).abs() < 1e-9);
        assert!((m.lateral_ms - 0.02).abs() < 1e-6);
    }

    #[test]
    fn merging_pulls_the_ship_square_onto_the_port() {
        let s = station();
        let c = ship();
        let st_tf = Transform::default();
        // The ship nose-in toward the aft port, a little askew and off, faces touching.
        let tport = ports(&s.design, &[1])[0];
        let cport = ports(&c.design, &[1])[0];
        let tilt = Quat::from_rotation_x(0.03);
        let rot = Quat::from_rotation_arc(Vec3::Y, -Vec3::Z) * tilt;
        let face = tport.at + Vec3::new(0.04, -0.03, 0.0);
        let at = face - rot * cport.at;
        let ch_tf = Transform {
            translation: at.as_dvec3(),
            rotation: rot,
            ..Default::default()
        };
        let (joined, map) = merge(&s, &st_tf, 1, &c, &ch_tf, 1);
        assert_eq!(joined.design.parts.len(), 6);
        assert_eq!(map, vec![(0, 4), (1, 5)]);
        // Unique part numbers; the ship's root hangs from the station's port.
        let mut nums: Vec<u32> = joined.design.parts.iter().map(|p| p.part).collect();
        nums.sort();
        nums.dedup();
        assert_eq!(nums.len(), 6);
        assert_eq!(joined.assembly.link[4], Some(1));
        assert_eq!(joined.assembly.pieces(joined.design.root()).len(), 1);
        // The ship's port face sits on the station's, axes straight opposite.
        let jp = ports(&joined.design, &[5])[0];
        assert!(
            (jp.at - tport.at).length() < 1e-4,
            "{} vs {}",
            jp.at,
            tport.at
        );
        assert!(jp.axis.angle_between(-tport.axis) < 1e-4);
        // Mass adds up; the station's staging is kept.
        let (m, ..) = joined.mass_properties();
        assert!((m - 32_900.0).abs() < 1.0, "{m}");
        assert_eq!(joined.design.sequence().len(), s.design.sequence().len());
        // A merged port is no longer free.
        let after = ports(&joined.design, &joined.parts);
        assert!(!after.iter().find(|p| p.slot == 1).unwrap().free);
    }

    /// A ship that docked leaves with its own staging, where it left off: its engine (lit on
    /// the way up) spent, its decoupler next.
    #[test]
    fn a_ship_leaving_takes_its_own_staging() {
        use crate::rocket::design::{DecouplerSpec, EngineSpec};
        let s = station();
        let mut c = ship();
        let mut engine = body(2, Some(0), Vec3::new(0.0, -3.5, 0.0), 300.0);
        engine.engine = Some(EngineSpec::default());
        engine.stage = 3;
        let mut ring = body(3, Some(0), Vec3::new(0.0, -3.2, 0.0), 50.0);
        ring.decoupler = Some(DecouplerSpec::default());
        ring.stage = 4;
        c = rocket(RocketDesign {
            parts: [c.design.parts.clone(), vec![engine, ring]].concat(),
            ..c.design
        });
        c.engines[2].ignitions_used = 1;
        let tport = ports(&s.design, &[1])[0];
        let cport = ports(&c.design, &[1])[0];
        let rot = Quat::from_rotation_arc(Vec3::Y, -Vec3::Z);
        let ch_tf = Transform {
            translation: (tport.at - rot * cport.at).as_dvec3(),
            rotation: rot,
            ..Default::default()
        };
        let (joined, map) = merge(&s, &Transform::default(), 1, &c, &ch_tf, 1);
        // The ship's parts alone, as undocking leaves them.
        let mut left = joined.clone();
        left.parts = map.iter().map(|(_, n)| *n).collect();
        super::super::flight::own_sequence(&mut left);
        let seq = left.design.sequence();
        assert_eq!(seq.len(), 2, "{seq:?}");
        assert_eq!(left.next_stage, 1, "the engine's press is spent");
        let next = left.design.slot(seq[1].activate[0]).unwrap();
        assert!(left.design.parts[next].decoupler.is_some());
    }
}
