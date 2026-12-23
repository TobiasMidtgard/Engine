//! A pilot over the town's roofs, with the real physics, in the town as built: where
//! `VANTRESS_SLICE` names the file `editor --script vantress_highroad` writes with
//! `HIGHROAD_SLICE=1` (everything solid that stands still, every traversal mark and every
//! kit piece), a part of the town is stood up again and a route is run in it in seconds.
//! Without the file these tests pass without doing anything (the houses' bodies are made
//! from generated models and stay out of git).

use std::sync::OnceLock;

use engine_core::math::{DVec3, Quat, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_kit::KitPiece;
use engine_movement::prelude::*;
use engine_movement::{TraversalElement, Zipline};
use engine_world::locomotion::{Climbable, MoveIntent};
use engine_world::physics::{Collider, ColliderShape, RigidBody};
use engine_world::{SimulationFocus, WorldPlugin};
use serde::Deserialize;

const DT: f64 = 1.0 / 60.0;

#[derive(Deserialize, Clone, Copy)]
struct Frame {
    at: [f64; 3],
    rot: [f32; 4],
    scale: [f32; 3],
}

impl Frame {
    fn at(&self) -> DVec3 {
        DVec3::from_array(self.at)
    }

    fn transform(&self) -> Transform {
        Transform::from_translation(self.at())
            .with_rotation(Quat::from_array(self.rot))
            .with_scale(Vec3::from_array(self.scale))
    }
}

#[derive(Deserialize)]
struct Body {
    shape: usize,
    frame: Frame,
    collider: Collider,
    /// A house's model, else empty.
    name: String,
}

#[derive(Deserialize)]
struct Mark<T> {
    frame: Frame,
    mark: T,
}

#[derive(Deserialize)]
struct Slice {
    shapes: Vec<ColliderShape>,
    bodies: Vec<Body>,
    elements: Vec<Mark<TraversalElement>>,
    ziplines: Vec<Mark<Zipline>>,
    ladders: Vec<Mark<Climbable>>,
    pieces: Vec<Mark<KitPiece>>,
}

/// The town, read once.
fn slice() -> Option<&'static Slice> {
    static SLICE: OnceLock<Option<Slice>> = OnceLock::new();
    SLICE
        .get_or_init(|| {
            let file = std::env::var("VANTRESS_SLICE").ok()?;
            let text = std::fs::read_to_string(&file).expect("VANTRESS_SLICE: no such file");
            Some(serde_json::from_str(&text).expect("VANTRESS_SLICE: not a slice"))
        })
        .as_ref()
}

fn level(a: DVec3, b: DVec3) -> f64 {
    DVec3::new(a.x - b.x, 0.0, a.z - b.z).length()
}

/// How far a shape reaches from its middle, m (a ground or a quay is in every part).
fn reach(shape: &ColliderShape) -> f64 {
    match shape {
        ColliderShape::Sphere { radius } => *radius as f64,
        ColliderShape::Cuboid { half_extents } => half_extents.length() as f64,
        ColliderShape::Capsule {
            radius,
            half_height,
        }
        | ColliderShape::Cylinder {
            radius,
            half_height,
        } => (*radius + *half_height) as f64,
        ColliderShape::ConvexHull { points } => {
            points.iter().map(|p| p.length()).fold(0.0, f32::max) as f64
        }
        ColliderShape::TriMesh { vertices, .. } => {
            vertices.iter().map(|p| p.length()).fold(0.0, f32::max) as f64
        }
        ColliderShape::Heightfield { size, .. } => (size[0].max(size[1])) as f64,
        ColliderShape::Compound(pieces) => pieces
            .iter()
            .map(|(off, _, s)| off.length() as f64 + reach(s))
            .fold(0.0, f64::max),
    }
}

/// The town within `radius` of `mid`, standing.
/// What the movement called out since the log's last line (leap, vault, mantle, duck…).
#[derive(Resource, Default)]
struct Said(Vec<String>);

fn said(
    mut seen: ResMut<Said>,
    mut events: MessageReader<engine_world::animation::AnimationTrigger>,
) {
    seen.0.extend(events.read().map(|t| t.name.clone()));
}

fn town(mid: DVec3, radius: f64) -> Option<App> {
    let slice = slice()?;
    let mut app = App::new();
    app.add_plugins(WorldPlugin)
        .add_plugins(engine_physics::PhysicsPlugin)
        .add_plugins(MovementPlugin);
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual { step_secs: DT });
    app.world.resource_mut::<FixedTime>().set_hz(60.0);
    app.init_resource::<Said>();
    app.add_systems(Last, said);
    app.world
        .spawn((Transform::from_translation(mid), SimulationFocus::default()));
    for b in &slice.bodies {
        let shape = &slice.shapes[b.shape];
        let scale = b.frame.scale.iter().fold(0.0, |a: f32, s| a.max(s.abs())) as f64;
        if level(b.frame.at(), mid) > radius + reach(shape) * scale {
            continue;
        }
        app.world.spawn((
            b.frame.transform(),
            RigidBody::fixed(),
            Collider {
                shape: shape.clone(),
                ..b.collider.clone()
            },
        ));
    }
    let near = |f: &Frame| level(f.at(), mid) < radius + 60.0;
    for m in slice.elements.iter().filter(|m| near(&m.frame)) {
        app.world.spawn((m.frame.transform(), m.mark));
    }
    for m in slice.ziplines.iter().filter(|m| near(&m.frame)) {
        app.world.spawn((m.frame.transform(), m.mark));
    }
    for m in slice.ladders.iter().filter(|m| near(&m.frame)) {
        app.world.spawn((m.frame.transform(), m.mark));
    }
    // (The physics builds the houses' shapes beside the frame and takes them in over the
    // next half second.)
    app.update_n(90);
    Some(app)
}

/// The height of whatever is highest at a place.
fn top(app: &App, x: f64, z: f64) -> f64 {
    let q = app
        .world
        .resource::<engine_world::physics::PhysicsQueries>()
        .0
        .clone();
    let filter = engine_world::physics::QueryFilter::default();
    q.raycast(DVec3::new(x, 60.0, z), Vec3::NEG_Y, 80.0, &filter)
        .map_or(0.0, |h| 60.0 - h.distance as f64)
}

fn run(app: &mut App, secs: f64) {
    app.update_n((secs / DT).round() as usize);
}

fn pilot(app: &mut App, at: DVec3) -> Entity {
    let e = app
        .world
        .spawn((
            Transform::from_translation(at),
            // (`ROOF_NO_FREE`: a held jump is one jump, as it was before the free run.)
            MovementProfile {
                free_run: std::env::var_os("ROOF_NO_FREE").is_none(),
                ..MovementProfile::pilot()
            },
        ))
        .id();
    app.update();
    app.world.get_mut::<Mover>(e).unwrap().variable_jump = true;
    run(app, 0.3);
    e
}

fn intent(app: &mut App, e: Entity, f: impl FnOnce(&mut MoveIntent)) {
    f(&mut app.world.get_mut::<MoveIntent>(e).unwrap());
}

fn pos(app: &App, e: Entity) -> DVec3 {
    app.world.get::<Transform>(e).unwrap().translation
}

fn mover(app: &App, e: Entity) -> Mover {
    app.world.get::<Mover>(e).unwrap().clone()
}

/// What the pilot holds, in a word.
fn held(m: &Mover) -> &'static str {
    if m.face
        .is_some_and(|f| f.wall.is_some_and(|w| w.round.is_some()))
    {
        "round"
    } else if m.face.is_some() {
        "wall"
    } else if m.hang.is_some() {
        "hang"
    } else if m.mantle.is_some() {
        "mantle"
    } else if m.perch.is_some() {
        "perch"
    } else if m.zip.is_some() {
        "zip"
    } else if m.line.is_some() {
        "line"
    } else if m.ladder.is_some() {
        "ladder"
    } else if m.pole.is_some() {
        "pole"
    } else if m.leap.is_some() {
        "leap"
    } else if m.rope.is_some() {
        "rope"
    } else if m.runup.is_some() {
        "runup"
    } else if m.grounded {
        "ground"
    } else {
        "air"
    }
}

/// One leg of a plan: the stick, for how long, and what is held with it.
#[derive(Debug, Clone, Copy, Default)]
struct Leg {
    stick: Vec3,
    secs: f64,
    jump: bool,
    sprint: bool,
    crouch: bool,
    /// Jumps (0.2 s) where the pilot has stood still for a third of a second, as a player
    /// does who is stopped by something.
    stalled: bool,
    /// Jumps where the roof underfoot ends over a drop, as a player does at an edge.
    edges: bool,
    /// Jump held all the way (a free run: the pilot finds its own moments).
    held: bool,
}

/// "x,z,secs[,jscaeh]; ..." (j jump held for the first 0.2 s, s sprint, c crouch, a jump
/// again wherever stopped, e jump at the edge of a drop, h jump held all the way).
fn plan(text: &str) -> Vec<Leg> {
    text.split(';')
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split(',').map(str::trim).collect();
            let n = |k: usize| f.get(k).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
            let keys = f.get(3).copied().unwrap_or("");
            Leg {
                stick: Vec3::new(n(0), 0.0, n(1)).normalize_or_zero(),
                secs: n(2) as f64,
                jump: keys.contains('j'),
                sprint: keys.contains('s'),
                crouch: keys.contains('c'),
                stalled: keys.contains('a'),
                edges: keys.contains('e'),
                held: keys.contains('h'),
            }
        })
        .collect()
}

/// Plays `legs` and says where the pilot was and what it held, `every` steps.
fn play(app: &mut App, e: Entity, legs: &[Leg], every: usize) -> String {
    let mut log = String::new();
    let mut t = 0.0;
    let mut k = 0;
    for leg in legs {
        let mut into = 0.0;
        let (mut still, mut jump) = (0.0, 0.0);
        let mut was = pos(app, e);
        let mut trail = std::collections::VecDeque::new();
        while into < leg.secs {
            intent(app, e, |i| {
                i.direction = leg.stick;
                // (`ROOF_TOUR_FILM`: as a film of a run is played, which looks nowhere.)
                if let Some(l) = leg
                    .stick
                    .try_normalize()
                    .filter(|_| std::env::var_os("ROOF_TOUR_FILM").is_none())
                {
                    i.look = Some(l);
                }
                i.sprint = leg.sprint;
                i.crouch = leg.crouch;
                i.jump = leg.held || (leg.jump && into < 0.2) || jump > 0.0;
            });
            app.update();
            // (Where it is, not how fast it means to go: a body pushing at a wall reads a
            // walk's speed.)
            let now = pos(app, e);
            trail.push_back(now);
            if trail.len() > 36 {
                trail.pop_front();
            }
            // (Or going nowhere for over half a second: swinging on a rope.)
            let nowhere = trail.len() == 36 && now.distance(trail[0]) < 0.5;
            still = if now.distance(was) < 0.6 * DT || nowhere {
                still + DT
            } else {
                0.0
            };
            was = now;
            jump -= DT;
            if leg.stalled && still > 0.33 && jump < -0.3 {
                jump = 0.2;
                log.push_str(" JUMP");
            }
            if leg.edges && jump < -0.3 && mover(app, e).grounded {
                let ahead = now + (leg.stick * 0.9).as_dvec3();
                if top(app, ahead.x, ahead.z) < now.y - 0.95 - 1.2 {
                    jump = 0.2;
                    log.push_str(" EDGE");
                }
            }
            into += DT;
            t += DT;
            if k % every == 0 {
                let m = mover(app, e);
                let p = pos(app, e);
                log.push_str(&format!(
                    "\n{t:5.2} {:7.2} {:6.2} {:7.2} {:6} {:?} v {:.1} up {:.1}",
                    p.x,
                    p.y - 0.95,
                    p.z,
                    held(&m),
                    m.mode,
                    m.velocity.length(),
                    m.velocity.y
                ));
                let said = std::mem::take(&mut app.world.resource_mut::<Said>().0);
                if !said.is_empty() {
                    log.push_str(&format!(" [{}]", said.join(" ")));
                }
                if let Some(c) = app.world.get::<engine_world::physics::CharacterState>(e) {
                    if let Some(n) = c.wall_normal {
                        log.push_str(&format!(" wall {:.1} {:.1} {:.1}", n.x, n.y, n.z));
                    }
                    if c.ceiling {
                        log.push_str(" ceiling");
                    }
                }
                if let Some(l) = m.leap {
                    log.push_str(&format!(
                        " at {:?} {:.2} {:.2} {:.2}",
                        l.aim,
                        l.to.x,
                        l.to.y - 0.95,
                        l.to.z
                    ));
                }
            }
            k += 1;
        }
    }
    log
}

/// A look round: `ROOF_AT` ("x y z") puts a pilot down, `ROOF_PLAN` steers it (see [`plan`])
/// and what happened is printed (`ROOF_LOG` steps between lines, `ROOF_NEAR=1` lists what
/// stands and hangs within 25 m first).
#[test]
fn a_look_round_the_town() {
    let (Ok(at), Some(slice)) = (std::env::var("ROOF_AT"), slice()) else {
        return;
    };
    let n: Vec<f64> = at
        .split_whitespace()
        .filter_map(|v| v.parse().ok())
        .collect();
    // ("x z" alone stands the pilot on whatever is highest there.)
    let mut at = DVec3::new(n[0], if n.len() == 2 { 0.0 } else { n[1] }, n[n.len() - 1]);
    if std::env::var_os("ROOF_NEAR").is_some() {
        for b in slice.bodies.iter().filter(|b| !b.name.is_empty()) {
            if level(b.frame.at(), at) < 25.0 {
                println!("house {} at {:.1?}", b.name, b.frame.at);
            }
        }
        for p in &slice.pieces {
            if level(p.frame.at(), at) < 25.0 {
                println!(
                    "piece {} at {:.1?} size {:.1?}",
                    p.mark.piece, p.frame.at, p.mark.size
                );
            }
        }
    }
    // `ROOF_ZIPS=1`: every zip line of the town ridden from its high end, a line each
    // (`ROOF_ZIP` "k": that one alone, with what happened).
    if std::env::var_os("ROOF_ZIPS").is_some() {
        let only: Option<usize> = std::env::var("ROOF_ZIP").ok().and_then(|v| v.parse().ok());
        for k in 0..slice.ziplines.len() {
            if only.is_some_and(|o| o != k) {
                continue;
            }
            let r = ride(k);
            println!("zip {k:2}: {}", r.line);
            if only.is_some() {
                println!("{}", r.log);
            }
        }
        return;
    }
    // `ROOF_ROPES` "Tightrope" (or "Beam", "Rail", "Clothesline"): every such line of the
    // town walked from each end, a line each (`ROOF_ROPE` "k": that one alone, with what
    // happened).
    if let Ok(kind) = std::env::var("ROOF_ROPES") {
        let only: Option<usize> = std::env::var("ROOF_ROPE").ok().and_then(|v| v.parse().ok());
        for (k, e) in slice.elements.iter().enumerate() {
            if format!("{:?}", e.mark.kind) != kind || only.is_some_and(|o| o != k) {
                continue;
            }
            for back in [false, true] {
                let w = walk(k, back);
                println!(
                    "rope {k:4} {}: {}",
                    if back { "back" } else { "out " },
                    w.line
                );
                if only.is_some() {
                    println!("{}", w.log);
                }
            }
        }
        return;
    }
    // `ROOF_PIECES` "catwalk" (or "rope_bridge", "pile_bridge"): every such piece of the
    // town run along from each end and on, a line each (`ROOF_PIECE` "k": that one alone,
    // with what happened).
    if let Ok(name) = std::env::var("ROOF_PIECES") {
        let only: Option<usize> = std::env::var("ROOF_PIECE")
            .ok()
            .and_then(|v| v.parse().ok());
        for (k, p) in slice.pieces.iter().enumerate() {
            if p.mark.piece != name || only.is_some_and(|o| o != k) {
                continue;
            }
            for back in [false, true] {
                let c = cross(k, back);
                println!(
                    "{name} {k:4} {}: {}",
                    if back { "back" } else { "out " },
                    c.line
                );
                if only.is_some() {
                    println!("{}", c.log);
                }
            }
        }
        return;
    }
    // `ROOF_TOUR` "x y z; x y z; ...": a run by those points with sprint and jump held (see
    // [`tour`]), with what happened. `ROOF_TOURS` a file of such runs, a line each: a line
    // of each (`ROOF_RUN_PART` "k n": the kth of n shares of them).
    let points = |text: &str| -> Vec<DVec3> {
        text.split(';')
            .filter_map(|p| {
                let n: Vec<f64> = p
                    .split_whitespace()
                    .filter_map(|v| v.parse().ok())
                    .collect();
                (n.len() == 3).then(|| DVec3::new(n[0], n[1], n[2]))
            })
            .collect()
    };
    if let Ok(text) = std::env::var("ROOF_TOUR") {
        let every = std::env::var("ROOF_LOG")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(6);
        let t = tour(&points(&text), every);
        println!("{}\n{}", t.log, t.line);
        return;
    }
    if let Ok(file) = std::env::var("ROOF_TOURS") {
        let part: Vec<usize> = std::env::var("ROOF_RUN_PART")
            .unwrap_or_default()
            .split_whitespace()
            .filter_map(|v| v.parse().ok())
            .collect();
        let text = std::fs::read_to_string(file).unwrap();
        for (k, l) in text.lines().enumerate() {
            if part.len() == 2 && k % part[1] != part[0] {
                continue;
            }
            let t = tour(&points(l), 0);
            println!("tour {k:4}: {}", t.line);
        }
        return;
    }
    // `ROOF_LADDERS` "m": every upright ladder of the town at least that long, run at with
    // sprint and jump held from the five sides a player comes at one (see [`ladder`]), a
    // line each (`ROOF_LADDER` "k": that one alone, with what happened; `ROOF_RUN_PART`
    // "k n": the kth of n shares of them).
    if let Ok(least) = std::env::var("ROOF_LADDERS") {
        let least: f64 = least.parse().unwrap_or(2.0);
        let only: Option<usize> = std::env::var("ROOF_LADDER")
            .ok()
            .and_then(|v| v.parse().ok());
        let part: Vec<usize> = std::env::var("ROOF_RUN_PART")
            .unwrap_or_default()
            .split_whitespace()
            .filter_map(|v| v.parse().ok())
            .collect();
        for (k, l) in slice.ladders.iter().enumerate() {
            let t = l.frame.transform();
            let (low, high) = (
                t.transform_point(l.mark.bottom.as_dvec3()),
                t.transform_point(l.mark.top.as_dvec3()),
            );
            let upright = (high.y - low.y) > 0.95 * high.distance(low);
            if !upright
                || high.y - low.y < least
                || only.is_some_and(|o| o != k)
                || (part.len() == 2 && k % part[1] != part[0])
            {
                continue;
            }
            let (line, log) = ladder(k, only.is_some());
            println!("ladder {k:4}: {line}");
            if only.is_some() {
                println!("{log}");
            }
        }
        return;
    }
    // (`ROOF_TOWN`: how far about the place the town stands, 70 m unless said.)
    let radius = std::env::var("ROOF_TOWN")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(70.0);
    let mut app = town(at, radius).unwrap();
    if n.len() == 2 {
        at.y = top(&app, at.x, at.z) + 0.95;
    }
    // `ROOF_PITCH`: how steep the roofs within 60 m are (a count of 0.25 m cells over 3 m
    // up, by slope in steps of 5 degrees).
    if std::env::var_os("ROOF_PITCH").is_some() {
        let mut bins = [0usize; 18];
        let cell = 0.25;
        let n = (60.0 / cell) as i32;
        let h = |i: i32, k: i32| top(&app, at.x + i as f64 * cell, at.z + k as f64 * cell);
        for i in -n..n {
            let mut row: Vec<[f64; 2]> = Vec::new();
            for k in -n..n {
                row.push([h(i, k), h(i + 1, k)]);
            }
            for k in 0..row.len() - 1 {
                let (a, bx, bz) = (row[k][0], row[k][1], row[k + 1][0]);
                if a < 3.0 || (bx - a).abs() > 0.6 || (bz - a).abs() > 0.6 {
                    continue;
                }
                let slope = ((bx - a) / cell).hypot((bz - a) / cell).atan().to_degrees();
                bins[(slope / 5.0) as usize] += 1;
            }
        }
        for (k, n) in bins.iter().enumerate() {
            println!(
                "{:2}-{:2} deg {n:6} {}",
                k * 5,
                k * 5 + 5,
                "#".repeat(n / 400)
            );
        }
        return;
    }
    // `ROOF_SECTION` ("x z x z"): the height of what stands along a line, every 0.25 m.
    if let Ok(line) = std::env::var("ROOF_SECTION") {
        let n: Vec<f64> = line
            .split_whitespace()
            .filter_map(|v| v.parse().ok())
            .collect();
        let (a, b) = (DVec3::new(n[0], 0.0, n[1]), DVec3::new(n[2], 0.0, n[3]));
        let steps = (a.distance(b) / 0.25).ceil() as usize;
        for k in 0..=steps {
            let p = a.lerp(b, k as f64 / steps as f64);
            let h = top(&app, p.x, p.z);
            println!(
                "{:7.2} {:7.2} {h:6.2} {}",
                p.x,
                p.z,
                "#".repeat((h * 4.0).max(0.0) as usize)
            );
        }
        return;
    }
    // `ROOF_MAP` ("half step"): the height of what stands about the place, a row for each
    // z and a column for each x.
    if let Ok(line) = std::env::var("ROOF_MAP") {
        let n: Vec<f64> = line
            .split_whitespace()
            .filter_map(|v| v.parse().ok())
            .collect();
        let k = (n[0] / n[1]).round() as i32;
        let xs: Vec<f64> = (-k..=k).map(|i| at.x + i as f64 * n[1]).collect();
        let head: String = xs.iter().map(|x| format!("{x:7.2}")).collect();
        println!("      z\\x{head}");
        for j in -k..=k {
            let z = at.z + j as f64 * n[1];
            let row: String = xs
                .iter()
                .map(|x| format!("{:7.2}", top(&app, *x, z)))
                .collect();
            println!("{z:9.2}{row}");
        }
        return;
    }
    // `ROOF_FACE` ("x y z dx dz rise"): what a level look from a place meets, every 0.1 m up.
    if let Ok(line) = std::env::var("ROOF_FACE") {
        let n: Vec<f64> = line
            .split_whitespace()
            .filter_map(|v| v.parse().ok())
            .collect();
        let q = app
            .world
            .resource::<engine_world::physics::PhysicsQueries>()
            .0
            .clone();
        let filter = engine_world::physics::QueryFilter::default();
        let dir = Vec3::new(n[3] as f32, 0.0, n[4] as f32).normalize();
        for k in 0..(n[5] / 0.1) as usize {
            let from = DVec3::new(n[0], n[1] + k as f64 * 0.1, n[2]);
            match q.raycast(from, dir, 6.0, &filter) {
                Some(h) => println!(
                    "{:6.2} {:5.2} {:5.2?} {}",
                    from.y,
                    h.distance,
                    h.normal,
                    "#".repeat((h.distance * 10.0) as usize)
                ),
                None => println!("{:6.2} none", from.y),
            }
        }
        return;
    }
    let every = std::env::var("ROOF_LOG")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(15);
    let legs = plan(&std::env::var("ROOF_PLAN").unwrap_or_default());
    // `ROOF_SWEEP` ("dx dz n"): the plan again from n starts that far apart, a line each:
    // where it ended, how often it was stopped, and what it held for how long.
    if let Ok(line) = std::env::var("ROOF_SWEEP") {
        let n: Vec<f64> = line
            .split_whitespace()
            .filter_map(|v| v.parse().ok())
            .collect();
        for k in 0..n[2] as usize {
            let mut from = at + DVec3::new(n[0], 0.0, n[1]) * k as f64;
            from.y = top(&app, from.x, from.z) + 0.95;
            let e = pilot(&mut app, from);
            let log = play(&mut app, e, &legs, 1);
            let mut held: Vec<(&str, usize)> = Vec::new();
            for l in log.lines().filter(|l| !l.is_empty()) {
                let word = l.split_whitespace().nth(4).unwrap_or("");
                match held.iter_mut().find(|(w, _)| *w == word) {
                    Some((_, n)) => *n += 1,
                    None => held.push((word, 1)),
                }
            }
            let end = pos(&app, e);
            let highest = log
                .lines()
                .filter_map(|l| l.split_whitespace().nth(2)?.parse::<f64>().ok())
                .fold(0.0, f64::max);
            println!(
                "from {:7.2} {:7.2}: to {:7.2} {:5.2} {:7.2}, highest {highest:5.2}, stopped {}, {}",
                from.x,
                from.z,
                end.x,
                end.y - 0.95,
                end.z,
                log.matches("JUMP").count(),
                held.iter()
                    .map(|(w, n)| format!("{w} {:.1}", *n as f64 * DT))
                    .collect::<Vec<_>>()
                    .join(" ")
            );
            app.world.despawn(e);
        }
        return;
    }
    // `ROOF_GRID` ("half step secs"): from every roof on a grid about the place, a sprint
    // each of four ways (jumping at edges and where stopped); the runs that got stuck are
    // listed, and how far the rest got.
    if let Ok(line) = std::env::var("ROOF_GRID") {
        let n: Vec<f64> = line
            .split_whitespace()
            .filter_map(|v| v.parse().ok())
            .collect();
        let (half, step, secs) = (n[0], n[1], n[2]);
        let k = (half / step) as i32;
        let (mut runs, mut stuck, mut far) = (0, 0, Vec::new());
        for i in -k..=k {
            for j in -k..=k {
                let (x, z) = (at.x + i as f64 * step, at.z + j as f64 * step);
                let y = top(&app, x, z);
                if y < 4.0 {
                    continue;
                }
                for (dx, dz) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                    let from = DVec3::new(x, y + 0.95, z);
                    let e = pilot(&mut app, from);
                    let leg = Leg {
                        stick: Vec3::new(dx, 0.0, dz),
                        secs,
                        sprint: true,
                        stalled: true,
                        edges: true,
                        ..Leg::default()
                    };
                    let log = play(&mut app, e, &[leg], 1);
                    let end = pos(&app, e);
                    app.world.despawn(e);
                    app.update();
                    runs += 1;
                    // The longest it held one thing (but the ground and the air) on end.
                    let (mut longest, mut run, mut last) = ((0usize, ""), 0usize, "");
                    let mut lines: Vec<&str> = Vec::new();
                    for l in log.lines().filter(|l| !l.is_empty()) {
                        lines.push(l);
                        let word = l.split_whitespace().nth(4).unwrap_or("");
                        run = if word == last { run + 1 } else { 1 };
                        last = word;
                        if run > longest.0 && word != "ground" {
                            longest = (run, word);
                        }
                    }
                    let stops = log.matches("JUMP").count();
                    let went = level(from, end);
                    far.push(went);
                    if stops >= 3 || longest.0 as f64 * DT > 2.5 {
                        stuck += 1;
                        let at = lines
                            .iter()
                            .find(|l| l.contains("JUMP"))
                            .or(lines.last())
                            .map_or("", |l| &l[..l.len().min(34)]);
                        println!(
                            "stuck from {x:7.2} {z:7.2} going {dx:2} {dz:2}: went {went:5.1} m, stopped {stops}, {} for {:.1} s, first at{at}",
                            longest.1,
                            longest.0 as f64 * DT
                        );
                    }
                }
            }
        }
        far.sort_by(|a, b| a.total_cmp(b));
        println!(
            "{runs} runs, {stuck} stuck; went {:.1} m at the least, {:.1} m in the middle, {:.1} m at the most",
            far.first().copied().unwrap_or(0.0),
            far.get(far.len() / 2).copied().unwrap_or(0.0),
            far.last().copied().unwrap_or(0.0)
        );
        return;
    }
    // `ROOF_RUN` ("half step secs"): from every place to stand on a grid about the place, a
    // free run each of four ways (`ROOF_RUN_HOW`: "held" sprint and jump held, "keys" a
    // sprint with a jump at edges and where stopped, "sprint" a sprint alone); a line for
    // each that fell far or stood long, and the sums (`ROOF_RUN_ONE` "x z dx dz": that one
    // alone with its log).
    if let Ok(line) = std::env::var("ROOF_RUN") {
        let n: Vec<f64> = line
            .split_whitespace()
            .filter_map(|v| v.parse().ok())
            .collect();
        let (half, step, secs) = (n[0], n[1], n[2]);
        let how = std::env::var("ROOF_RUN_HOW").unwrap_or("held".into());
        let one: Vec<f64> = std::env::var("ROOF_RUN_ONE")
            .unwrap_or_default()
            .split_whitespace()
            .filter_map(|v| v.parse().ok())
            .collect();
        if one.len() == 4 {
            let way = Vec3::new(one[2] as f32, 0.0, one[3] as f32);
            let f = free_run(&mut app, one[0], one[1], way, secs, &how, every);
            println!("{}{}", f.log, f.line);
            return;
        }
        let k = (half / step) as i32;
        // (`ROOF_RUN_PART` "k n": the k-th of n shares of the grid, to run them side by
        // side.)
        let part: Vec<i32> = std::env::var("ROOF_RUN_PART")
            .unwrap_or_default()
            .split_whitespace()
            .filter_map(|v| v.parse().ok())
            .collect();
        // (`ROOF_RUN_ALL`: a line of every run, not only of those that fell or stood.)
        let all = std::env::var_os("ROOF_RUN_ALL").is_some();
        let show: Option<f64> = std::env::var("ROOF_RUN_SHOW")
            .ok()
            .and_then(|v| v.parse().ok());
        let (mut runs, mut made, mut still, mut far, mut hard) = (0, Vec::new(), 0.0, 0, 0);
        for i in -k..=k {
            for j in -k..=k {
                let (x, z) = (at.x + i as f64 * step, at.z + j as f64 * step);
                let cell = (i + k) * (2 * k + 1) + j + k;
                if top(&app, x, z) < 0.4 || (part.len() == 2 && cell % part[1] != part[0]) {
                    continue;
                }
                for (dx, dz) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                    let f = free_run(&mut app, x, z, Vec3::new(dx, 0.0, dz), secs, &how, 1);
                    if f.bad {
                        continue;
                    }
                    runs += 1;
                    made.push(f.made);
                    still += f.still;
                    far += (f.fall > ROLL_OK) as usize;
                    hard += (f.fall > FALL_OK) as usize;
                    if f.fall > ROLL_OK || f.still > secs * 0.5 || all {
                        println!("{x:7.2} {z:7.2} going {dx:2} {dz:2}: {}", f.line);
                    }
                    // (`ROOF_RUN_SHOW` secs: the log of each that stood longer, as it
                    // went in its turn; alone it can go another way.)
                    if show.is_some_and(|s| f.still > s) {
                        for l in f.log.lines().step_by(every) {
                            println!("{l}");
                        }
                    }
                }
            }
        }
        made.sort_by(|a, b| a.total_cmp(b));
        let sum: f64 = made.iter().sum();
        println!(
            "{runs} runs ({how}): made {:.1} m in the middle, {:.1} m a run; stood {:.1} s a run; {hard} fell over {FALL_OK} m, {far} over {ROLL_OK} m (sums: made {sum:.1} stood {still:.1})",
            made.get(made.len() / 2).copied().unwrap_or(0.0),
            sum / runs.max(1) as f64,
            still / runs.max(1) as f64,
        );
        return;
    }
    // `ROOF_DOWN` ("half step secs"): from every roof on a grid about the place, down to
    // the street each of four ways as a player goes down (the stick held, crouch held); a
    // line for each that fell far or did not get down (`ROOF_DOWN_ONE` "x z dx dz": that
    // one alone, with what happened).
    if let Ok(line) = std::env::var("ROOF_DOWN") {
        let n: Vec<f64> = line
            .split_whitespace()
            .filter_map(|v| v.parse().ok())
            .collect();
        let (half, step, secs) = (n[0], n[1], n[2]);
        let one: Vec<f64> = std::env::var("ROOF_DOWN_ONE")
            .unwrap_or_default()
            .split_whitespace()
            .filter_map(|v| v.parse().ok())
            .collect();
        if one.len() == 4 {
            let d = descend(
                &mut app,
                one[0],
                one[1],
                Vec3::new(one[2] as f32, 0.0, one[3] as f32),
                secs,
                every,
            );
            println!("{}\n{}", d.line, d.log);
            return;
        }
        let k = (half / step) as i32;
        let (mut runs, mut down, mut fell, mut stuck, mut stopped) = (0, 0, 0, 0, 0);
        for i in -k..=k {
            for j in -k..=k {
                let (x, z) = (at.x + i as f64 * step, at.z + j as f64 * step);
                if top(&app, x, z) < 4.0 {
                    continue;
                }
                for (dx, dz) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                    let d = descend(&mut app, x, z, Vec3::new(dx, 0.0, dz), secs, usize::MAX);
                    runs += 1;
                    if d.fall > FALL_OK {
                        fell += 1;
                    } else if !d.down && d.afoot {
                        // (On its feet higher up: a house in the way, a long roof, or an
                        // edge with no way down.)
                        stopped += 1;
                    } else if !d.down {
                        stuck += 1;
                    } else {
                        down += 1;
                        continue;
                    }
                    println!("from {x:7.2} {z:7.2} going {dx:2} {dz:2}: {}", d.line);
                }
            }
        }
        println!(
            "{runs} descents: {down} down with no fall over {FALL_OK} m, {fell} fell further, {stuck} stuck on the way, {stopped} still afoot higher up"
        );
        return;
    }
    let e = pilot(&mut app, at);
    println!("{}", play(&mut app, e, &legs, every));
}

/// The furthest a way down may fall in one go, m (a floor's height and a little).
/// How a free run went.
struct Free {
    /// The furthest it got the way it was going, m.
    made: f64,
    /// The furthest it fell in one go, m.
    fall: f64,
    /// How long it went nowhere (under half a meter in 0.6 s), s.
    still: f64,
    /// It did not stand where it was put (a ridge, a lip, a spire): no run.
    bad: bool,
    line: String,
    log: String,
}

/// From what stands at `x`, `z` a run going `way` with one thing held all the way (`how`:
/// "held" sprint and jump, "keys" a sprint with a jump at edges and where stopped,
/// "sprint" a sprint alone). `every`: steps per line of the log.
fn free_run(app: &mut App, x: f64, z: f64, way: Vec3, secs: f64, how: &str, every: usize) -> Free {
    let from = DVec3::new(x, top(app, x, z) + 0.95, z);
    let e = pilot(app, from);
    let leg = Leg {
        stick: way,
        secs,
        sprint: true,
        held: how == "held",
        stalled: how == "keys",
        edges: how == "keys",
        ..Leg::default()
    };
    // (Stood first, to see that it stands there; held from a jump on the spot: the press
    // that begins it is a jump like any other.)
    const STAND: f64 = 0.6;
    const SPOT: f64 = 1.3;
    let stand = Leg {
        secs: STAND,
        ..Leg::default()
    };
    let spot = Leg {
        secs: SPOT,
        held: leg.held,
        ..Leg::default()
    };
    let all = play(app, e, &[stand, spot, leg], 1);
    let (end, m) = (pos(app, e), mover(app, e));
    // What is past where it ended: how far down the next two meters go at the most.
    let ahead = (1..=4)
        .map(|k| {
            end.y
                - 0.95
                - top(
                    app,
                    end.x + way.x as f64 * 0.5 * k as f64,
                    end.z + way.z as f64 * 0.5 * k as f64,
                )
        })
        .fold(f64::MIN, f64::max);
    app.world.despawn(e);
    app.update();
    let (mut made, mut fall, mut still, mut bad) = (0.0f64, 0.0f64, 0.0, false);
    let (mut from, mut begun, mut stood_at) = (from, false, from);
    let (mut high, mut fell_at, mut held_at) = (from.y - 0.95, from, from);
    // What it held before the fall under way, when that began, and the same of the furthest.
    let (mut off, mut fell_off) = (("ground", 0.0), ("ground", 0.0));
    let mut trail: Vec<DVec3> = Vec::new();
    let mut log = String::new();
    let mut walls = false;
    for (k, l) in all.lines().filter(|l| !l.is_empty()).enumerate() {
        if k % every == 0 {
            log.push_str(l);
            log.push('\n');
        }
        let f: Vec<&str> = l.split_whitespace().collect();
        let n = |k: usize| f.get(k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
        let now = DVec3::new(n(1), n(2), n(3));
        // (The run is from where the jump on the spot came down.)
        if n(0) < STAND + SPOT {
            if n(0) < STAND + SPOT - 0.2 {
                stood_at = now;
            }
            continue;
        }
        if !begun {
            begun = true;
            // (Not where it was put, or sliding there.)
            bad = f.get(4) != Some(&"ground")
                || now.distance(from - DVec3::Y * 0.95) > 0.6
                || now.distance(stood_at) > 0.03;
            from = now;
            (high, fell_at, held_at) = (now.y, now, now);
        }
        made = made.max((now - from).dot(way.as_dvec3()));
        // (A run along a wall is a hold of its own.)
        let on_wall = f.get(5) == Some(&"WallRun");
        walls |= on_wall;
        if matches!(f.get(4), Some(&"air") | Some(&"leap")) && !on_wall {
            if high - now.y > fall {
                fall = high - now.y;
                fell_at = held_at;
                fell_off = off;
            }
        } else {
            high = now.y;
            held_at = now;
            off = (
                match f.get(4).copied().unwrap_or("") {
                    _ if on_wall => "wallrun",
                    "wall" => "wall",
                    "round" => "round",
                    "hang" => "hang",
                    "mantle" => "mantle",
                    "perch" => "perch",
                    "zip" => "zip",
                    "line" => "line",
                    "ladder" => "ladder",
                    "pole" => "pole",
                    "rope" => "rope",
                    "runup" => "runup",
                    _ => "ground",
                },
                n(0),
            );
        }
        if trail.len() >= 36 && now.distance(trail[trail.len() - 36]) < 0.5 {
            still += DT;
        }
        trail.push(now);
    }
    let line = format!(
        "made {made:5.1} m, stood {still:4.1} s, furthest fall {fall:4.1} m (off {} at {:.2} s, {:.1} {:.1} {:.1}), ends {} at {:.1} {:.1} {:.1} over {ahead:.1}{}",
        fell_off.0,
        fell_off.1,
        fell_at.x,
        fell_at.y,
        fell_at.z,
        held(&m),
        end.x,
        end.y - 0.95,
        end.z,
        if walls { ", ran a wall" } else { "" },
    );
    // (And what it ducked under.)
    let ducks = all.matches("duck").count();
    let line = if ducks > 0 {
        format!("{line}, ducked {ducks}")
    } else {
        line
    };
    Free {
        made,
        fall,
        still,
        bad,
        line,
        log,
    }
}

const FALL_OK: f64 = 3.5;

/// How a way down from a roof went.
struct Descent {
    /// On the street (or a deck, a quay) at the end.
    down: bool,
    /// On its feet at the end.
    afoot: bool,
    /// The furthest it fell in one go, m.
    fall: f64,
    line: String,
    log: String,
}

/// From the roof at `x`, `z` down to the street going `way`, as a player goes down: the
/// stick held that way at a walk with crouch held. `every`: steps per line of the log.
fn descend(app: &mut App, x: f64, z: f64, way: Vec3, secs: f64, every: usize) -> Descent {
    let from = DVec3::new(x, top(app, x, z) + 0.905, z);
    let e = pilot(app, from);
    // (`ROOF_DOWN_HOW`: "walk" or "sprint" in place of crouch held.)
    let how = std::env::var("ROOF_DOWN_HOW").unwrap_or_default();
    let leg = Leg {
        stick: way,
        secs: DT,
        crouch: how.is_empty(),
        sprint: how == "sprint",
        ..Leg::default()
    };
    let (mut t, mut log) = (0.0, String::new());
    // The fall under way (from where the pilot last held or stood on something), the
    // furthest so far and where it began.
    let (mut high, mut fall, mut fell_at) = (from.y, 0.0f64, from);
    let (mut held_at, mut step) = (from, 0usize);
    let down = loop {
        let l = play(app, e, &[leg], 1);
        if every != usize::MAX && step.is_multiple_of(every) {
            log.push_str(&l.replace('\n', &format!("\n{t:5.2}+")));
        }
        step += 1;
        t += DT;
        let (now, m) = (pos(app, e), mover(app, e));
        if held(&m) == "air" || held(&m) == "leap" {
            if high - now.y > fall {
                fall = high - now.y;
                fell_at = held_at;
            }
        } else {
            high = now.y;
            held_at = now;
        }
        // Down: on its feet within a meter and a half of the water's level.
        if m.grounded && now.y - 0.9 < 1.6 {
            break true;
        }
        if t > secs {
            break false;
        }
    };
    let (end, m) = (pos(app, e), mover(app, e));
    app.world.despawn(e);
    app.update();
    let line = format!(
        "from {:.1} up, {} after {t:4.1} s: {} at {:.1} {:.1} {:.1}, furthest fall {fall:.1} m (from {:.1} {:.1} {:.1})",
        from.y - 0.9,
        if down { "down" } else { "NOT DOWN" },
        held(&m),
        end.x,
        end.y - 0.9,
        end.z,
        fell_at.x,
        fell_at.y - 0.9,
        fell_at.z,
    );
    Descent {
        down,
        afoot: m.grounded,
        fall,
        line,
        log,
    }
}

/// What is under a place within `reach`, from `from` down: the hit.
fn under(app: &App, from: DVec3, reach: f32) -> Option<engine_world::physics::Hit> {
    let q = app
        .world
        .resource::<engine_world::physics::PhysicsQueries>()
        .0
        .clone();
    q.raycast(
        from,
        Vec3::NEG_Y,
        reach,
        &engine_world::physics::QueryFilter::default(),
    )
}

/// How a ride down a zip line went.
#[derive(Default)]
struct Ride {
    /// The cable was caught, and it was the one meant.
    caught: bool,
    meant: bool,
    /// How far (level) before the low end it was let go of, m.
    short: f64,
    /// What the pilot holds two seconds later, and how high its feet are, m.
    held: &'static str,
    up: f64,
    /// In a line, and step by step.
    line: String,
    log: String,
}

/// Zip line `k` of the town ridden from its high end by a pilot who stands by it there,
/// holds the stick along it and jumps.
fn ride(k: usize) -> Ride {
    let z = &slice().unwrap().ziplines[k];
    let near = z.frame.at();
    let far = near + (Quat::from_array(z.frame.rot) * z.mark.to).as_dvec3();
    let (high, low) = if near.y >= far.y {
        (near, far)
    } else {
        (far, near)
    };
    let way = Vec3::new((low.x - high.x) as f32, 0.0, (low.z - high.z) as f32).normalize();
    let span = level(high, low);
    let Some(mut app) = town((high + low) * 0.5, span * 0.5 + 30.0) else {
        return Ride::default();
    };
    if std::env::var("ROOF_ZIP_UNDER").is_ok() {
        println!(
            "  zip {k} from {high:.2?} to {low:.2?} sag {} clear {} hop {}",
            z.mark.sag, z.mark.end_clear, z.mark.exit_hop
        );
        // What is under the cable's first metres (and behind its high end).
        for i in -4..=16 {
            let d = i as f32 * 0.5;
            let at = high + (way * d).as_dvec3();
            let cable = high.y + (low.y - high.y) * (d as f64 / span).clamp(0.0, 1.0);
            match under(&app, at + DVec3::Y * 3.0, 30.0) {
                Some(h) => println!(
                    "  zip {k} {d:5.1} m: cable {cable:5.1}, top {:5.1} (normal up {:.2}), {}",
                    h.point.y,
                    h.normal.y,
                    under(&app, at - DVec3::Y * 0.4, 30.0)
                        .map_or("-".into(), |h| format!("under the cable {:.1}", h.point.y)),
                ),
                None => println!("  zip {k} {d:5.1} m: cable {cable:5.1}, nothing"),
            }
        }
    }
    // Somewhere to stand by its high end: under the cable (a nest's floor), else on what
    // the cable leaves (a roof it is made fast to, the cable at the feet or in the roof).
    let stand = [0.5, 0.8, 1.2, 1.6, 2.2, 3.0, 0.2]
        .into_iter()
        .find_map(|d| {
            let from = high + (way * d).as_dvec3() - DVec3::Y * 0.4;
            under(&app, from, 4.5).filter(|h| h.distance > 1.0 && h.normal.y > 0.5)
        })
        .or_else(|| {
            [0.5, 1.0, 1.5, 2.0, 2.5, -0.5, -1.0, -1.5, -2.0]
                .into_iter()
                .find_map(|d| {
                    let from = high + (way * d).as_dvec3() + DVec3::Y * 3.0;
                    under(&app, from, 6.0).filter(|h| h.normal.y > 0.52)
                })
        });
    let Some(stand) = stand else {
        return Ride {
            line: format!("span {span:.0} m: nowhere to stand by its high end at {high:.1?}"),
            ..Ride::default()
        };
    };
    let e = pilot(&mut app, stand.point + DVec3::Y * 0.905);
    let jump = Leg {
        stick: way,
        secs: 0.2,
        jump: true,
        ..Leg::default()
    };
    let mut log = play(&mut app, e, &[jump], 6);
    // On the cable (or not), then to its end and two seconds more.
    // (The stick is let go of with the cable: where the ride puts the pilot down.)
    let (mut on, mut rode, mut after, mut t) = (false, 0.0, 0.0, 0.2);
    let mut off = pos(&app, e);
    while t < 40.0 && after < 2.0 {
        let hold = Leg {
            stick: if after > 0.0 && on { Vec3::ZERO } else { way },
            secs: DT,
            ..Leg::default()
        };
        log.push_str(&play(&mut app, e, &[hold], 1).replace('\n', &format!("\n{t:5.2}+")));
        t += DT;
        let m = mover(&app, e);
        if m.zip.is_some() {
            on = true;
            rode += DT;
            off = pos(&app, e);
        } else if on || t > 1.5 {
            after += DT;
        }
    }
    let (end, m) = (pos(&app, e), mover(&app, e));
    // What is under the cable 1.5 m before its low end, under that end, and 1.5 m past it.
    let floors: Vec<String> = [-1.5, 0.0, 1.5]
        .into_iter()
        .map(|d| {
            let at = low + (way * d).as_dvec3();
            under(&app, at + DVec3::Y * 0.3, 30.0)
                .map_or("-".to_string(), |h| format!("{:.1}", h.point.y))
        })
        .collect();
    // (Off the cable's line: it rode another line from the same nest.)
    let along = (off - high).dot(way.as_dvec3());
    let aside = level(off, high + way.as_dvec3() * along);
    let line = if on {
        format!(
            "span {span:3.0} drop {:4.1}: rode {rode:4.1} s, off {:4.1} m short at {:5.1} up{}, then {} at {:5.1} up, {:4.1} m on; low end {:4.1} over {} [{:.1} {:.1} {:.1} / {:.1} {:.1} {:.1} / {:.1} {:.1}]",
            high.y - low.y,
            level(off, low),
            off.y - 0.95,
            if aside > 2.0 { " ON ANOTHER LINE" } else { "" },
            held(&m),
            end.y - 0.95,
            level(end, off),
            low.y,
            floors.join(" "),
            high.x,
            high.y,
            high.z,
            low.x,
            low.y,
            low.z,
            off.x,
            off.z,
        )
    } else {
        format!(
            "span {span:3.0} m, drop {:4.1}: NOT CAUGHT from {:.1?} (cable {:.1} over the floor), ends {} at {:.1?}",
            high.y - low.y,
            stand.point,
            high.y - stand.point.y,
            held(&m),
            end
        )
    };
    Ride {
        caught: on,
        meant: aside <= 2.0,
        short: level(off, low),
        held: held(&m),
        up: end.y - 0.95,
        line,
        log,
    }
}

/// How a run over a catwalk or a bridge went.
#[derive(Default)]
struct Cross {
    /// The pilot ran its length and on, and is still up (not down in the street).
    over: bool,
    line: String,
    log: String,
}

/// Piece `k` of the town (a catwalk, a bridge) run from one end (`back`: from its far end)
/// by a pilot who starts on it, sprints along it and jumps where it has stopped.
fn cross(k: usize, back: bool) -> Cross {
    let p = &slice().unwrap().pieces[k];
    let rot = Quat::from_array(p.frame.rot);
    let (len, width) = (p.mark.size[0] as f64, p.mark.size[2]);
    let axis = (rot * Vec3::X).as_dvec3() * len * 0.5;
    let mid = p.frame.at();
    let (from, to) = if back {
        (mid + axis, mid - axis)
    } else {
        (mid - axis, mid + axis)
    };
    let way = Vec3::new((to.x - from.x) as f32, 0.0, (to.z - from.z) as f32).normalize();
    let Some(mut app) = town(mid, len * 0.5 + 30.0) else {
        return Cross::default();
    };
    // On it by its end: where the house it leads from begins, if that stands over its end.
    let q = app
        .world
        .resource::<engine_world::physics::PhysicsQueries>()
        .0
        .clone();
    let deck = under(&app, mid + DVec3::Y * 2.5, 4.0).map_or(mid.y, |h| h.point.y);
    let chest = DVec3::new(mid.x, deck + 0.9, mid.z);
    let filter = engine_world::physics::QueryFilter::default();
    let free = q
        .raycast(chest, -way, (len * 0.5) as f32, &filter)
        .map_or(len * 0.5, |h| h.distance as f64);
    let on = mid - (way * (free as f32 - 0.7).max(0.0)).as_dvec3();
    let Some(stand) = under(&app, DVec3::new(on.x, mid.y + 2.5, on.z), 4.0) else {
        return Cross {
            line: format!("nothing to stand on at {on:.1?}"),
            ..Cross::default()
        };
    };
    let pilot = pilot(&mut app, stand.point + DVec3::Y * 0.905);
    let leg = Leg {
        stick: way,
        secs: DT,
        sprint: true,
        ..Leg::default()
    };
    // Along it and 2 m on from its far end: onto the house it leads to (its roof, a wall
    // climbed), not down into the street.
    let (mut t, mut still, mut jump, mut stops) = (0.0, 0.0, 0.0, 0);
    let mut was = pos(&app, pilot);
    let mut log = String::new();
    let mut step = 0;
    let mut lowest = f64::MAX;
    let went;
    let every = std::env::var("ROOF_LOG")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(6);
    let mut trail = std::collections::VecDeque::new();
    let over = loop {
        let hold = Leg {
            jump: jump > 0.0,
            ..leg
        };
        let l = play(&mut app, pilot, &[hold], 1);
        if step % every == 0 {
            log.push_str(&l.replace('\n', &format!("\n{t:5.2}+")));
        }
        step += 1;
        t += DT;
        jump -= DT;
        let now = pos(&app, pilot);
        // (Going nowhere, or pushing at something and shaking: stopped.)
        trail.push_back(now);
        if trail.len() > 36 {
            trail.pop_front();
        }
        let nowhere = trail.len() == 36 && now.distance(trail[0]) < 0.5;
        still = if now.distance(was) < 0.6 * DT || nowhere {
            still + DT
        } else {
            0.0
        };
        was = now;
        if still > 0.33 && jump < -0.3 {
            jump = 0.2;
            stops += 1;
            log.push_str(" JUMP");
        }
        let gone = (now - from).dot(way.as_dvec3());
        lowest = lowest.min(now.y - 0.95);
        if lowest < stand.point.y - 1.5 || t > len / 3.0 + 9.0 {
            went = gone;
            break false;
        }
        if gone > len + 2.0 {
            went = gone;
            break true;
        }
    };
    let (end, m) = (pos(&app, pilot), mover(&app, pilot));
    let line = format!(
        "{len:4.1} m long {width:.1} wide at {:4.1} up from {:.1} {:.1}: went {went:5.1} m in {t:4.1} s, {} at {:4.1} up, stopped {stops} [{:.1} {:.1}]{}",
        stand.point.y,
        from.x,
        from.z,
        held(&m),
        end.y - 0.95,
        end.x,
        end.z,
        if over { "" } else { " NOT OVER" },
    );
    Cross { over, line, log }
}

/// How a walk over a rope went.
#[derive(Default)]
struct Walk {
    /// The pilot got onto the rope, and off it at the far end onto something to stand on.
    across: bool,
    line: String,
    log: String,
}

/// Rope `k` of the town (the `k`th element of a kind that is walked) walked from one end
/// (`back`: from its far end) by a pilot who stands by that end, holds the stick along it
/// and jumps where it has stopped, as a player does.
fn walk(k: usize, back: bool) -> Walk {
    let e = &slice().unwrap().elements[k];
    let rot = Quat::from_array(e.frame.rot);
    let at = |p: Vec3| e.frame.at() + (rot * (p * Vec3::from_array(e.frame.scale))).as_dvec3();
    let (a, b) = (at(e.mark.a), at(e.mark.b));
    let (from, to) = if back { (b, a) } else { (a, b) };
    let way = Vec3::new((to.x - from.x) as f32, 0.0, (to.z - from.z) as f32).normalize();
    let span = level(from, to);
    let Some(mut app) = town((from + to) * 0.5, span * 0.5 + 30.0) else {
        return Walk::default();
    };
    // Somewhere to stand by its end: beside it a little along (a nest's floor round its
    // mast), behind it, or under it.
    let side = Vec3::new(-way.z, 0.0, way.x);
    let stand = [
        (0.5, 0.5),
        (0.5, -0.5),
        (-0.6, 0.0),
        (-1.0, 0.0),
        (-0.3, 0.0),
        (-1.5, 0.0),
        (0.3, 0.0),
        (0.8, 0.0),
    ]
    .into_iter()
    .filter_map(|(d, s)| {
        let p = from + (way * d + side * s).as_dvec3() + DVec3::Y * 0.6;
        under(&app, p, 4.0).filter(|h| h.distance > 0.3 && h.normal.y > 0.52)
    })
    .collect::<Vec<_>>();
    // (The first of those within a jump's reach under the rope's end, else the nearest: a
    // board it is made fast over, not a crate in the street beside the house.)
    let stand = stand
        .iter()
        .find(|h| h.distance < 3.1)
        .or(stand
            .iter()
            .min_by(|a, b| a.distance.total_cmp(&b.distance)))
        .cloned();
    // A rope made fast in a house (its end in the roof's body or under the eaves): how far
    // along it comes out into the open, and the roof over it a step before that.
    let open = |app: &App, from: DVec3, to: DVec3| {
        (0..(span / 0.25) as usize)
            .map(|i| i as f64 * 0.25)
            .find(|s| {
                let p = from.lerp(to, s / span);
                top(app, p.x, p.z) < p.y + 0.2
            })
            .unwrap_or(0.0)
    };
    let (out, into) = (open(&app, from, to), open(&app, to, from));
    let stand = if out > 0.3 {
        [0.8, 0.5, 1.2, 1.6, 0.3].into_iter().find_map(|d| {
            let p = from.lerp(to, (out - d) / span);
            under(&app, DVec3::new(p.x, p.y + 4.0, p.z), 6.0).filter(|h| h.normal.y > 0.52)
        })
    } else {
        stand
    };
    let Some(stand) = stand else {
        return Walk {
            line: format!("span {span:.0} m: nowhere to stand by its end at {from:.1?}"),
            ..Walk::default()
        };
    };
    // (A rope at the head over the floor is got onto with a held jump toward it.)
    let high = from.lerp(to, out / span).y - stand.point.y > 0.6;
    let pilot = pilot(&mut app, stand.point + DVec3::Y * 0.905);
    let leg = Leg {
        stick: way,
        secs: DT,
        ..Leg::default()
    };
    let secs = span / 1.5 + 6.0;
    let (mut t, mut on, mut on_secs, mut still, mut jump) = (0.0, false, 0.0, 0.0, 0.0);
    let mut was = pos(&app, pilot);
    let mut log = format!(
        "stood at {:.2} {:.2} {:.2}, {} after 0.3 s at {:.2} {:.2} {:.2}",
        stand.point.x,
        stand.point.y,
        stand.point.z,
        held(&mover(&app, pilot)),
        was.x,
        was.y - 0.95,
        was.z
    );
    let mut step = 0;
    // (`ROOF_WALK_LOG`: steps between the log's lines, 6 unless said.)
    let every = std::env::var("ROOF_WALK_LOG")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(6);
    let across = loop {
        let hold = Leg {
            jump: jump > 0.0 || (high && !on && t < 1.2),
            ..leg
        };
        // (play() holds a leg's jump for its first 0.2 s: one step at a time here.)
        let l = play(&mut app, pilot, &[hold], 1);
        if step % every == 0 {
            log.push_str(&l.replace('\n', &format!("\n{t:5.2}+")));
        }
        step += 1;
        t += DT;
        jump -= DT;
        let (now, m) = (pos(&app, pilot), mover(&app, pilot));
        if m.line.is_some() {
            on = true;
            on_secs += DT;
        }
        still = if now.distance(was) < 0.6 * DT {
            still + DT
        } else {
            0.0
        };
        was = now;
        // Stopped on the way (under the rope at its start): a jump. (Not at its far end:
        // there the pilot steps down by itself.)
        if still > 0.33 && jump < -0.3 && (level(now, to) > 1.5 || into > 0.3) {
            jump = 0.2;
            log.push_str(" JUMP");
        }
        let near = level(now, to) < 2.0 || (now - from).dot(way.as_dvec3()) > span - into - 0.5;
        if on && m.line.is_none() && m.grounded && near {
            break true;
        }
        if now.y < from.y.min(to.y) - 4.0 || t > secs {
            break false;
        }
    };
    let (end, m) = (pos(&app, pilot), mover(&app, pilot));
    let line = format!(
        "span {span:3.0} (in the open from {out:.1} to {:.1}) rise {:4.1} from {:4.1} over the floor: {} {:4.1} s on it, {} after {t:4.1} s: {} at {:5.1} up, {:4.1} m from its end [{:.1} {:.1} {:.1} / {:.1} {:.1} {:.1} / {:.1} {:.1}]",
        span - into,
        to.y - from.y,
        from.y - stand.point.y,
        if on { "walked" } else { "NEVER ON IT," },
        on_secs,
        if across { "across" } else { "NOT ACROSS" },
        held(&m),
        end.y - 0.95,
        level(end, to),
        from.x,
        from.y,
        from.z,
        to.x,
        to.y,
        to.z,
        end.x,
        end.z,
    );
    Walk { across, line, log }
}

/// How a run by a list of points went.
#[derive(Default)]
struct Tour {
    /// How many of the points after the first it got to.
    got: usize,
    /// The furthest it fell in one go, m.
    fall: f64,
    line: String,
    log: String,
}

/// A run from the first of `points` by the others in turn, as a player runs it who knows
/// the way: the stick toward the next point, sprint and jump held all the way (a free run,
/// held from before it begins). The points after the first are in turn the end of a line
/// and the start of the next. A point is got to within 1.5 m of it on the level and 3 m of
/// its height, or once it is passed close by; a line's end once the line is stepped off. `every`: steps per line of the log
/// (0: none).
fn tour(points: &[DVec3], every: usize) -> Tour {
    let Some((&first, rest)) = points.split_first() else {
        return Tour::default();
    };
    let (lo, hi) = points
        .iter()
        .fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    let mid = (lo + hi) * 0.5;
    let Some(mut app) = town(mid, level(lo, hi) * 0.5 + 35.0) else {
        return Tour::default();
    };
    // Somewhere to stand at the first point: under it, or a step to a side of it.
    let stand = [(0.0, 0.0), (0.5, 0.0), (-0.5, 0.0), (0.0, 0.5), (0.0, -0.5)]
        .into_iter()
        .find_map(|(x, z)| {
            under(&app, first + DVec3::new(x, 0.6, z), 4.0)
                .filter(|h| h.distance > 0.3 && h.normal.y > 0.52)
        });
    let Some(stand) = stand else {
        return Tour {
            line: format!("nowhere to stand at {first:.1?}"),
            ..Tour::default()
        };
    };
    let e = pilot(&mut app, stand.point + DVec3::Y * 0.905);
    // (The jump is held already as the run begins: the player came here with it held. A
    // jump on the spot at a rope's end comes down on the rope.)
    // (`ROOF_TOUR_PRESS`: begun with a press instead, as a film of it is.)
    // (`ROOF_TOUR_FILM`: as the editor's film of it is played: begun with a press after
    // a breath of 0.6 s, the stick with no look.)
    let film = std::env::var_os("ROOF_TOUR_FILM").is_some();
    app.world.get_mut::<Mover>(e).unwrap().prev_jump =
        std::env::var_os("ROOF_TOUR_PRESS").is_none() && !film;
    if film {
        run(&mut app, 0.6);
    }
    let (mut t, mut got, mut fall, mut step) = (0.0, 0, 0.0f64, 0usize);
    let mut high = pos(&app, e).y;
    let mut log = String::new();
    let mut legs = String::new();
    let mut from = pos(&app, e) - DVec3::Y * 0.95;
    for (k, &to) in rest.iter().enumerate() {
        // (The points are lines' ends and starts in turn: an end is got to once the line
        // is stepped off.)
        let end = k % 2 == 0;
        let span = level(from, to);
        let way =
            Vec3::new((to.x - from.x) as f32, 0.0, (to.z - from.z) as f32).normalize_or_zero();
        let (began, mut how) = (t, std::collections::BTreeSet::new());
        // (At it already: the line that leaves from where the last one ends.)
        let at = pos(&app, e) - DVec3::Y * 0.95;
        let there =
            level(at, to) < 1.5 && (at.y - to.y).abs() < 3.0 && mover(&app, e).line.is_none();
        let there = there
            || loop {
                let now = pos(&app, e) - DVec3::Y * 0.95;
                let stick = Vec3::new((to.x - now.x) as f32, 0.0, (to.z - now.z) as f32)
                    .normalize_or_zero();
                let leg = Leg {
                    stick,
                    secs: DT,
                    sprint: true,
                    held: true,
                    ..Leg::default()
                };
                let l = play(&mut app, e, &[leg], 1);
                if every > 0 && step % every == 0 {
                    log.push_str(&format!(
                        "\n{t:6.2}+{}",
                        l.trim_start_matches('\n').trim_start()
                    ));
                }
                step += 1;
                t += DT;
                let (now, m) = (pos(&app, e) - DVec3::Y * 0.95, mover(&app, e));
                let h = held(&m);
                if matches!(h, "air" | "leap") && m.mode != engine_world::LocomotionMode::WallRun {
                    fall = fall.max(high - now.y);
                } else {
                    high = now.y;
                    how.insert(h);
                }
                let past = (now - to).dot(way.as_dvec3()) > 0.0 && level(now, to) < 2.5;
                // (Nor on the rungs up to it.)
                let on = h == "air" || h == "ladder" || (end && h == "line");
                if (level(now, to) < 1.5 || past) && (now.y - to.y).abs() < 3.0 && !on {
                    break true;
                }
                if t - began > span / 1.5 + 10.0 {
                    break false;
                }
            };
        let now = pos(&app, e) - DVec3::Y * 0.95;
        legs.push_str(&format!(
            " [{:.0} m {} in {:.1} s by {}]",
            span,
            if there { "got to" } else { "NOT GOT TO" },
            t - began,
            how.into_iter().collect::<Vec<_>>().join(" ")
        ));
        if !there {
            legs.push_str(&format!(
                " ends {} at {:.1} {:.1} {:.1}, {:.1} m from {:.1} {:.1} {:.1}",
                held(&mover(&app, e)),
                now.x,
                now.y,
                now.z,
                level(now, to),
                to.x,
                to.y,
                to.z
            ));
            break;
        }
        got += 1;
        from = now;
    }
    Tour {
        got,
        fall,
        line: format!(
            "got to {got} of {} in {t:.1} s, furthest fall {fall:.1} m:{legs}",
            rest.len()
        ),
        log,
    }
}

/// The sides a ladder is come at from: a name, how far out from its foot and to its right
/// the run begins, m, and whether the stick is held at the ladder (else square at its wall,
/// as a player holds it who is a step off its line). The last two are runs along its wall.
const LADDER_SIDES: [(&str, f64, f64, bool); 7] = [
    ("front", 4.0, 0.0, false),
    ("left", 4.0, -0.8, false),
    ("right", 4.0, 0.8, false),
    ("slant left", 2.8, -2.8, true),
    ("slant right", 2.8, 2.8, true),
    ("along left", 0.6, -3.0, true),
    ("along right", 0.6, 3.0, true),
];

/// Ladder `k` of the town run at with sprint and jump held from each of [`LADDER_SIDES`]
/// that has a floor to begin on at its foot's height: whether the pilot is at its top
/// within the time a climb of it takes and a few seconds, and what it held on the way.
fn ladder(k: usize, logged: bool) -> (String, String) {
    let l = &slice().unwrap().ladders[k];
    let t = l.frame.transform();
    let (low, high) = (
        t.transform_point(l.mark.bottom.as_dvec3()),
        t.transform_point(l.mark.top.as_dvec3()),
    );
    let facing = (t.rotation * l.mark.facing).normalize_or_zero();
    let right = Vec3::Y.cross(facing).normalize_or_zero();
    let len = high.y - low.y;
    let Some(mut app) = town(low, 30.0) else {
        return Default::default();
    };
    let mut line = format!("{len:4.1} m at {:.1} {:.1} {:.1}:", low.x, low.y, low.z);
    let mut log = String::new();
    let (mut up, mut tried) = (0, 0);
    let every: usize = std::env::var("ROOF_LOG")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(6);
    for (name, out, side, at_it) in LADDER_SIDES {
        // (As far out as there is room in front of it: an alley is narrower.)
        let foot = low - facing.as_dvec3() * 0.45 + DVec3::Y;
        let to = low - facing.as_dvec3() * out + right.as_dvec3() * side + DVec3::Y;
        let (way, far) = ((to - foot).normalize().as_vec3(), to.distance(foot) as f32);
        let q = app
            .world
            .resource::<engine_world::physics::PhysicsQueries>()
            .0
            .clone();
        let room = q
            .raycast(
                foot,
                way,
                far + 0.5,
                &engine_world::physics::QueryFilter::default(),
            )
            .map_or(far, |h| h.distance - 0.5);
        let from = foot + (way * room).as_dvec3();
        let stand = (room > 1.0)
            .then(|| under(&app, from + DVec3::Y * 0.2, 2.4).filter(|h| h.normal.y > 0.7))
            .flatten();
        let Some(stand) = stand else {
            line.push_str(&format!(" [{name}: no floor]"));
            continue;
        };
        tried += 1;
        let e = pilot(&mut app, stand.point + DVec3::Y * 0.905);
        app.world.get_mut::<Mover>(e).unwrap().prev_jump = true;
        let (mut secs, mut how) = (0.0, std::collections::BTreeSet::new());
        let mut climbed = false;
        let there = loop {
            let now = pos(&app, e) - DVec3::Y * 0.95;
            // (At it: at where its rungs meet the wall, half a meter behind them, so that
            // the stick does not swing about once the pilot is on them.)
            let aim = low + facing.as_dvec3() * 0.5;
            let stick = if at_it {
                Vec3::new((aim.x - now.x) as f32, 0.0, (aim.z - now.z) as f32)
                    .try_normalize()
                    .unwrap_or(facing)
            } else {
                facing
            };
            let leg = Leg {
                stick,
                secs: DT,
                sprint: true,
                held: true,
                ..Leg::default()
            };
            let l = play(&mut app, e, &[leg], 1);
            if logged && ((secs / DT).round() as usize).is_multiple_of(every) {
                log.push_str(&format!(
                    "\n{name} {secs:5.2}+{}",
                    l.trim_start_matches('\n').trim_start()
                ));
            }
            secs += DT;
            let (now, m) = (pos(&app, e) - DVec3::Y * 0.95, mover(&app, e));
            climbed |= m.ladder.is_some();
            how.insert(held(&m));
            if now.y > high.y - 0.4 && m.ladder.is_none() && held(&m) != "air" {
                break true;
            }
            if secs > len / 1.2 + 5.0 {
                break false;
            }
        };
        let now = pos(&app, e) - DVec3::Y * 0.95;
        if there {
            up += 1;
            line.push_str(&format!(
                " [{name}: up in {secs:.1} s{}]",
                if climbed { "" } else { ", not by it" }
            ));
        } else {
            line.push_str(&format!(
                " [{name}: NOT UP, {} at {:.1} {:.1} {:.1} by {}]",
                held(&mover(&app, e)),
                now.x,
                now.y,
                now.z,
                how.into_iter().collect::<Vec<_>>().join(" ")
            ));
        }
        app.world.despawn(e);
        app.update();
    }
    (format!("up {up} of {tried}; {line}"), log)
}

/// A pilot on whatever is highest at a place, sprinting one way for `secs`, jumping at
/// edges and wherever stopped: where it ended, the highest its feet were, how often it was
/// stopped, and what happened.
fn sprint(app: &mut App, x: f64, z: f64, way: Vec3, secs: f64) -> (DVec3, f64, usize, String) {
    let from = DVec3::new(x, top(app, x, z) + 0.95, z);
    let e = pilot(app, from);
    let leg = Leg {
        stick: way,
        secs,
        sprint: true,
        stalled: true,
        edges: true,
        ..Leg::default()
    };
    let log = play(app, e, &[leg], 6);
    let end = pos(app, e);
    let highest = log
        .lines()
        .filter_map(|l| l.split_whitespace().nth(2)?.parse::<f64>().ok())
        .fold(0.0, f64::max);
    app.world.despawn(e);
    app.update();
    (end, highest, log.matches("JUMP").count(), log)
}

#[test]
fn every_zip_line_of_the_town_is_taken_at_its_high_end_and_sets_its_rider_down() {
    let Some(slice) = slice() else {
        return;
    };
    // From the roof or the nest it leaves (the cable over the head on a nest, at the feet
    // or in the roof where it is made fast to one): caught with a jump along it, ridden,
    // and at its end the pilot stands on a roof or a nest, or holds the wall under the
    // eaves. None is left in the street or the water.
    let mut bad = Vec::new();
    for k in 0..slice.ziplines.len() {
        let r = ride(k);
        if !(r.caught && r.meant && r.short < 6.0 && r.up > 2.3 && r.held != "air") {
            bad.push(format!("zip {k}: {}", r.line));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn every_rope_of_the_town_is_walked_from_end_to_end_both_ways() {
    let Some(slice) = slice() else {
        return;
    };
    // From mast to mast (the rope at the head of one who stands in the nest: leapt onto,
    // and at its end stepped down off into the far nest), from roof to roof (made fast in
    // the roofs: walked onto where it leaves one, and off it onto the other's eaves), and
    // the low ropes over the decks.
    let mut bad = Vec::new();
    for (k, e) in slice.elements.iter().enumerate() {
        if e.mark.kind != engine_movement::ElementKind::Tightrope {
            continue;
        }
        for back in [false, true] {
            let w = walk(k, back);
            if !w.across {
                bad.push(format!(
                    "rope {k} {}: {}",
                    if back { "back" } else { "out" },
                    w.line
                ));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn every_catwalk_and_bridge_of_the_town_is_run_over_from_each_end() {
    let Some(slice) = slice() else {
        return;
    };
    // The catwalks between the houses (0.4 to 1.1 m wide, 4 to 9 m up: on from their ends
    // onto the roof or up the wall they lead to), the rope bridges between the rafts and
    // the pile bridges.
    let mut bad = Vec::new();
    for (k, p) in slice.pieces.iter().enumerate() {
        let name = p.mark.piece.as_str();
        if !["catwalk", "rope_bridge", "pile_bridge"].contains(&name) {
            continue;
        }
        for back in [false, true] {
            let c = cross(k, back);
            if !c.over {
                bad.push(format!(
                    "{name} {k} {}: {}",
                    if back { "back" } else { "out" },
                    c.line
                ));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The row of houses along the harbour street (cracks of half a meter to a meter between
/// them, roofs 3 to 5 m apart in height, a shop's narrow pent roof under a tall wall).
/// Over the lanes east of the market: a rope from a roof to a mast, three more from mast to
/// mast and a zip line down from the last, each made fast where the one before it ends.
const HIGH_ROPES: [[f64; 3]; 10] = [
    [66.22, 13.20, -87.39],
    [63.50, 12.10, -71.81],
    [63.50, 12.10, -71.81],
    [87.59, 12.10, -52.37],
    [87.59, 12.10, -52.37],
    [87.59, 12.10, -44.83],
    [87.59, 12.10, -44.83],
    [70.21, 11.92, -62.09],
    [70.21, 11.92, -62.09],
    [84.09, 7.48, -60.65],
];

#[test]
fn four_ropes_and_a_zip_line_are_run_from_mast_to_mast_in_one_hold() {
    if slice().is_none() {
        return;
    }
    let points: Vec<DVec3> = HIGH_ROPES.iter().map(|p| DVec3::from_array(*p)).collect();
    let t = tour(&points, 0);
    assert!(t.got == points.len() - 1 && t.fall < FALL_OK, "{}", t.line);
}

/// From the quay under a mast up its rungs into its nest, and on over three ropes and a
/// zip line: the high road got onto and run in one hold.
const QUAY_TO_ROPES: [[f64; 3]; 10] = [
    [55.5, 0.61, -73.3],
    [63.50, 12.10, -71.81],
    [63.50, 12.10, -71.81],
    [87.59, 12.10, -52.37],
    [87.59, 12.10, -52.37],
    [87.59, 12.10, -44.83],
    [87.59, 12.10, -44.83],
    [70.21, 11.92, -62.09],
    [70.21, 11.92, -62.09],
    [84.09, 7.48, -60.65],
];

#[test]
fn a_mast_is_climbed_from_the_quay_and_its_ropes_run_in_one_hold() {
    if slice().is_none() {
        return;
    }
    let points: Vec<DVec3> = QUAY_TO_ROPES
        .iter()
        .map(|p| DVec3::from_array(*p))
        .collect();
    let t = tour(&points, 0);
    assert!(t.got == points.len() - 1 && t.fall < FALL_OK, "{}", t.line);
}

/// Ladders of the town a held run did not get up (x and z of their feet): a mast's rungs
/// that begin over the quay, leapt at from the pile walk and caught low out of the fall;
/// a ladder with a catwalk's edge over half its rungs; a net with a roof plank over its
/// middle.
const HARD_LADDERS: [[f64; 2]; 3] = [[128.05, 85.81], [-115.14, 21.32], [-149.77, -14.43]];

#[test]
fn a_mast_s_rungs_and_ladders_under_decks_are_climbed_from_a_held_run() {
    let Some(s) = slice() else {
        return;
    };
    for [x, z] in HARD_LADDERS {
        let far = |l: &Mark<Climbable>| {
            let low = l
                .frame
                .transform()
                .transform_point(l.mark.bottom.as_dvec3());
            (low.x - x).hypot(low.z - z)
        };
        let k = (0..s.ladders.len())
            .min_by(|a, b| far(&s.ladders[*a]).total_cmp(&far(&s.ladders[*b])))
            .unwrap();
        assert!(far(&s.ladders[k]) < 0.5, "the ladder at {x} {z}");
        let (line, _) = ladder(k, false);
        assert!(line.contains("[front: up"), "{line}");
    }
}

const ROW: DVec3 = DVec3::new(-92.0, 0.0, -11.0);

#[test]
fn a_sprint_along_a_row_of_roofs_goes_on_from_house_to_house() {
    let Some(mut app) = town(ROW, 70.0) else {
        return;
    };
    // From its west end, wherever on the first roof it starts.
    for k in 0..13 {
        let z = -12.3 + 0.25 * k as f64;
        let (end, _, stops, log) = sprint(&mut app, -112.7, z, Vec3::X, 11.5);
        assert!(
            end.x > -112.7 + 40.0 && stops <= 2,
            "east from z {z}: to {end:.1?}, stopped {stops}:{log}"
        );
    }
    // And back from the tall row house at its east end.
    for k in 0..13 {
        let z = -12.3 + 0.25 * k as f64;
        let (end, _, stops, log) = sprint(&mut app, -72.0, z, Vec3::NEG_X, 9.0);
        assert!(
            end.x < -72.0 - 22.0 && stops <= 5,
            "west from z {z}: to {end:.1?}, stopped {stops}:{log}"
        );
    }
}

/// A drop a roll takes with ease (crouch is held all the way down), m.
const ROLL_OK: f64 = 5.0;

#[test]
fn the_roofs_of_the_row_are_come_down_from_with_crouch_held() {
    let Some(mut app) = town(ROW, 70.0) else {
        return;
    };
    // From every roof on a grid about the row, each of four ways, as a player goes down:
    // the stick held that way and crouch held. Over the eaves by the hands and in under
    // them, down the wall, off where the legs take the drop; where there is no way down,
    // no step off into a long fall. (Before 2026-12-15 most of these walked off the eaves
    // and fell the height of the house.)
    let (mut runs, mut down, mut fell) = (0, 0, Vec::new());
    for i in -2..=2 {
        for j in -2..=2 {
            let (x, z) = (ROW.x + 5.0 * i as f64, ROW.z + 5.0 * j as f64);
            if top(&app, x, z) < 4.0 {
                continue;
            }
            for (dx, dz) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                let d = descend(&mut app, x, z, Vec3::new(dx, 0.0, dz), 14.0, usize::MAX);
                runs += 1;
                if d.fall > ROLL_OK {
                    fell.push(format!("from {x} {z} going {dx} {dz}: {}", d.line));
                } else if d.down && d.fall <= FALL_OK + 1.0 {
                    down += 1;
                }
            }
        }
    }
    assert!(fell.is_empty(), "{}", fell.join("\n"));
    // (The rest stand on a lower roof, a jetty or a stall, or hold a wall with no way on.)
    assert!(
        runs >= 50 && down * 3 >= runs * 2,
        "{down} of {runs} down on the street"
    );
}

#[test]
fn the_roofs_of_the_row_are_run_with_sprint_and_jump_held() {
    let Some(mut app) = town(ROW, 70.0) else {
        return;
    };
    // From every roof on a grid about the row where the pilot can stand, each of four
    // ways, as a player free runs: the stick that way, sprint and jump held. A leap is
    // flown to a roof the legs take the drop to, a wall in the way is jumped at and gone
    // up, and where there is nothing to leap to the run stops at the edge. (Before
    // 2026-12-22 a held jump was one jump: 105 of 232 such runs over the town went off a
    // roof into a fall of over 5 m; `ROOF_RUN` in the workbench below is that survey.)
    let (mut runs, mut made, mut far) = (0, 0.0, Vec::new());
    for i in -2..=2 {
        for j in -2..=2 {
            let (x, z) = (ROW.x + 5.0 * i as f64, ROW.z + 5.0 * j as f64);
            if top(&app, x, z) < 4.0 {
                continue;
            }
            for (dx, dz) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                let f = free_run(
                    &mut app,
                    x,
                    z,
                    Vec3::new(dx, 0.0, dz),
                    8.0,
                    "held",
                    usize::MAX,
                );
                if f.bad {
                    continue;
                }
                runs += 1;
                made += f.made;
                if f.fall > ROLL_OK {
                    far.push(format!("from {x} {z} going {dx} {dz}: {}", f.line));
                }
            }
        }
    }
    assert!(far.is_empty(), "{}", far.join("\n"));
    // (It goes somewhere: not a stop at the first edge everywhere.)
    assert!(
        runs >= 30 && made / runs as f64 > 8.0,
        "{runs} runs, made {:.1} m a run",
        made / runs as f64
    );
}

#[test]
fn the_row_is_run_up_to_its_tallest_roof() {
    let Some(mut app) = town(ROW, 70.0) else {
        return;
    };
    // Roofs at 5 to 8 m, a fisher's hut, then the row houses' wall to eaves at 8 m and a
    // roof to 11 m.
    let (end, highest, _, log) = sprint(&mut app, -112.7, -11.3, Vec3::X, 12.0);
    assert!(
        highest > 10.5 && end.x > -75.0,
        "to {end:.1?}, highest {highest:.1}:{log}"
    );
}

#[test]
fn out_of_an_alley_under_eaves_up_the_house_and_on() {
    let Some(mut app) = town(ROW, 70.0) else {
        return;
    };
    // Off a roof into a meter between a market stall and a house whose eaves hang over
    // it: up past the eaves from as far out as the stall lets the body go, over the roof,
    // off it and onto the next house's wall.
    // (The way up round the eaves is held up by the stall where the body is a hand's width
    // off the line: it lets go and takes hold again, which the time allows for twice.)
    let (end, highest, stops, log) = sprint(&mut app, -100.0, -3.0, Vec3::NEG_Z, 8.5);
    assert!(
        end.z < -15.0 && highest > 5.0 && stops <= 3,
        "to {end:.1?}, stopped {stops}:{log}"
    );
}

#[test]
fn up_a_shop_front_past_the_fascia_of_its_eaves_and_over_the_ridge() {
    let Some(mut app) = town(ROW, 70.0) else {
        return;
    };
    // A pent roof, a jetty, a face that leans back under eaves whose fascia stands out
    // over it (a pull-up pressed in under that went nowhere), a roof to 9 m.
    let (end, highest, stops, log) = sprint(&mut app, -100.0, -11.0, Vec3::Z, 6.0);
    assert!(
        end.z > 0.0 && highest > 8.5 && stops <= 2,
        "to {end:.1?}, highest {highest:.1}, stopped {stops}:{log}"
    );
}
