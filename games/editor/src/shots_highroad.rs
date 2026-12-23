//! `--script vantress_highroad`: a pilot on Vantress's high road and over its bridges (the
//! Movement thread's films of the city the city script builds).
//!
//! ```text
//! VANTRESS_ONLY=0 cargo run -p editor --release -- --headless --size 2560x1440 \
//!     --shots out/ --script vantress_highroad
//! ```
//!
//! The city script runs first (`VANTRESS_ONLY=0` takes none of its own pictures); then each
//! clip finds its pieces in the built city (a mast with a zip line, two masts with a
//! tightrope, a rope bridge, a scaffold), puts a pilot at its start and steers it the way a
//! player would, on a 60 Hz manual clock, with a camera that follows. The last clip climbs
//! a house free, from the street to its roof (the town run's bodies, see `town_run`).
//!
//! - `HIGHROAD_CLIPS` ("mast_zip,rope_bridge") picks clips; all by default.
//! - `HIGHROAD_STILLS` ("2.0,mast_zip@5.5"): only frames at these seconds of each clip (or
//!   of the clip named) are drawn (`<clip>_<hundredths>.png`); else every third step is
//!   (`<clip>/0000.png` on, 20 a second, for a film).
//! - `HIGHROAD_DRY=1`: nothing is drawn; where the pilot is and what it holds is logged four
//!   times a second (to work a route out).
//! - `HIGHROAD_LOG` (3): in a dry run, a line every so many steps instead of every 15.
//! - `HIGHROAD_NO_FREE=1`: the pilot has no free run (a held jump is one jump).
//! - `HIGHROAD_NO_HOP=1`: a run that jumps where it is stopped does not (a sprint alone).
//! - `HIGHROAD_BEFORE=1`: the pieces' markup is taken off first, as the city was before the
//!   movement module knew its pieces, and the pilot cannot climb a wall free.
//! - `HIGHROAD_PICK` ("mast_zip=2,scaffold=1"): which of the pieces found a clip uses.
//! - `HIGHROAD_TRY` ("9,3,4"): each clip is played on each of these picks in turn (its
//!   pictures are named `<clip>_<pick>`).
//! - `HIGHROAD_HOUSE` ("mansion side 1"): the house climbed is one whose name and side say so.
//! - `HIGHROAD_ROOF` ("x z dx dz", or "x z dx dz y" for what is under the height y): the
//!   roof the roof run starts on, and its way.
//! - `HIGHROAD_HOUR` (1500): the hour, in hundredths.
//! - `HIGHROAD_HULLS` ("tavern,tenement"): writes those models' fitted bodies to files.
//! - `HIGHROAD_SLICE=1`: writes everything solid that stands still, every traversal mark
//!   and every kit piece to `vantress.slice.json` (the town for `kit_moves`' tests, which
//!   then run a route in seconds; the houses' bodies are made from the generated models, so
//!   the file stays out of git like them).

use std::path::PathBuf;

use engine::prelude::*;
use engine::render::{RenderPaused, Screenshots};
use engine::world::locomotion::MoveIntent;
use engine_kit::KitPiece;
use engine_kit::pieces::layers;
use engine_movement::markup::{Marked, Way};
use engine_movement::{MovementProfile, Mover};

use crate::editor::Editor;
use crate::shots::{ShotScript, Step};

const DT: f64 = 1.0 / 60.0;

/// A kit piece found in the built city.
#[derive(Debug, Clone)]
struct Found {
    piece: KitPiece,
    at: GlobalTransform,
}

impl Found {
    fn point(&self, x: f64, y: f64, z: f64) -> DVec3 {
        self.at.transform_point(DVec3::new(x, y, z))
    }

    fn dir(&self, x: f32, z: f32) -> Vec3 {
        flat(self.at.transform_vector(Vec3::new(x, 0.0, z))).normalize_or_zero()
    }
}

fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}

fn level(a: DVec3, b: DVec3) -> f64 {
    (a.x - b.x).hypot(a.z - b.z)
}

fn toward(from: DVec3, to: DVec3) -> Vec3 {
    let d = to - from;
    Vec3::new(d.x as f32, 0.0, d.z as f32).normalize_or_zero()
}

fn pieces(world: &mut World, key: &str) -> Vec<Found> {
    let mut q = world.query::<(&KitPiece, &GlobalTransform)>();
    let mut found: Vec<Found> = q
        .iter(world)
        .filter(|(p, _)| p.piece == key)
        .map(|(p, g)| Found {
            piece: p.clone(),
            at: *g,
        })
        .collect();
    // (In the same order every run.)
    found.sort_by(|a, b| {
        let (a, b) = (a.at.translation(), b.at.translation());
        (a.x, a.z, a.y)
            .partial_cmp(&(b.x, b.z, b.y))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    found
}

/// A line's two ends: the one its piece starts from (the higher, for a zip line) first.
fn ends(line: &Found) -> (DVec3, DVec3) {
    let [len, _, rise] = line.piece.size;
    (
        line.point(-len as f64 * 0.5, 0.0, 0.0),
        line.point(len as f64 * 0.5, rise as f64, 0.0),
    )
}

/// The mast whose nest a line's end hangs over.
fn mast_at(masts: &[Found], end: DVec3) -> Option<&Found> {
    masts.iter().find(|m| {
        let foot = m.at.translation();
        level(foot, end) < 0.6 && (foot.y + m.piece.size[1] as f64 - 0.8 - end.y).abs() < 0.6
    })
}

/// What a clip plays on, and where the pilot starts.
#[derive(Debug, Clone)]
struct Route {
    start: DVec3,
    facing: Vec3,
    /// The mast climbed, and the one at the far end of its line (a tightrope's).
    mast: Option<Found>,
    far: Option<Found>,
    /// The line from the nest: its near end and its far end.
    line: Option<(DVec3, DVec3)>,
    /// A bridge's or a scaffold's piece.
    piece: Option<Found>,
    /// A scaffold's corner pole (its foot) and the lifts' heights above the scaffold's foot.
    pole: Option<DVec3>,
    /// A house climbed: where its wall is met, and its height.
    house: Option<(DVec3, f64)>,
    /// A run along a line of the town (a zip line, a rope, a catwalk): how it is played.
    plan: Option<Plan>,
    /// A run by points of the town in turn (`HIGHROAD_TOUR`): after the first, where it
    /// begins, the end of a line and the start of the next in turn.
    points: Vec<DVec3>,
}

/// A run the way the route faces, as the town's tests make it.
#[derive(Debug, Clone, Copy)]
struct Plan {
    sprint: bool,
    /// Crouch held all the way (the way down from a roof): no jump where stopped, and done
    /// on the ground below.
    crouch: bool,
    /// A jump at the start (into a zip line); else a jump wherever stopped.
    jump: bool,
    /// That jump is held this long, s (longer at a rope over the head: caught by the hands
    /// and gone up onto with the jump still held), or till the feet are on a line.
    hop: f32,
    /// Jump held all the way from a jump on the spot (the free run): no jump of the
    /// script's own.
    held: bool,
    /// Done this far from the start, m, or after this long, s.
    far: f64,
    secs: f32,
}

impl Route {
    fn new(start: DVec3, facing: Vec3) -> Self {
        Self {
            start,
            facing,
            mast: None,
            far: None,
            line: None,
            piece: None,
            pole: None,
            house: None,
            plan: None,
            points: Vec::new(),
        }
    }
}

/// The nest's floor of a mast, and whether feet at `p` stand on it.
fn nest(mast: &Found) -> f64 {
    mast.at.translation().y + mast.piece.size[1] as f64 - 2.4
}

fn on_nest(mast: &Found, feet: DVec3, grounded: bool) -> bool {
    grounded && (feet.y - nest(mast)).abs() < 0.25 && level(feet, mast.at.translation()) < 1.2
}

/// A mast with a line of `kind` from its nest: the pilot starts on the deck before its rungs.
fn mast_route(world: &mut World, kind: u32, pick: usize) -> Option<Route> {
    let masts = pieces(world, "mast");
    let lines: Vec<Found> = pieces(world, "line")
        .into_iter()
        .filter(|l| l.piece.flags & 3 == kind)
        .collect();
    let mut routes = Vec::new();
    for line in &lines {
        let (a, b) = ends(line);
        // A tightrope is walked from either end; a zip line is ridden from its high one.
        let from: &[(DVec3, DVec3)] = if kind == layers::ZIPLINE {
            &[(a, b)]
        } else {
            &[(a, b), (b, a)]
        };
        for &(near, far) in from {
            let Some(mast) = mast_at(&masts, near) else {
                continue;
            };
            // Its rungs are on its +z, turned to the deck: start four meters out from them.
            let out = mast.dir(0.0, 1.0);
            let mut route = Route::new(
                mast.at.translation() + (out * 4.0).as_dvec3() + DVec3::Y * 1.2,
                -out,
            );
            route.mast = Some(mast.clone());
            route.far = mast_at(&masts, far).cloned();
            route.line = Some((near, far));
            routes.push(route);
        }
    }
    // A line to another mast's nest first: there is a floor at its far end (the houses a
    // line may end on have no solids yet).
    routes.sort_by_key(|r| r.far.is_none());
    engine::core::log::info!(
        "highroad: {} masts, {} lines of kind {kind}, {} routes",
        masts.len(),
        lines.len(),
        routes.len()
    );
    (!routes.is_empty()).then(|| routes[pick % routes.len()].clone())
}

fn bridge_route(world: &mut World, pick: usize) -> Option<Route> {
    let mut bridges = pieces(world, "rope_bridge");
    // The longest first: the best run.
    bridges.sort_by(|a, b| b.piece.size[0].total_cmp(&a.piece.size[0]));
    engine::core::log::info!("highroad: {} rope bridges", bridges.len());
    let bridge = bridges.get(pick % bridges.len().max(1))?.clone();
    let half = bridge.piece.size[0] as f64 * 0.5;
    let mut route = Route::new(bridge.point(-half - 5.0, 1.3, 0.0), bridge.dir(1.0, 0.0));
    route.piece = Some(bridge);
    Some(route)
}

fn scaffold_route(world: &mut World, pick: usize) -> Option<Route> {
    let mut scaffolds = pieces(world, "scaffold");
    // The one with the most open ground before it (fewest models placed there: a quay, not
    // a lane), then the tallest: there is room to run at it and to film it from.
    let mut q = world.query::<(&crate::models::Model, &GlobalTransform)>();
    let models: Vec<DVec3> = q.iter(world).map(|(_, g)| g.translation()).collect();
    let crowd = |s: &Found| {
        let inv = s.at.inverse();
        models
            .iter()
            .filter(|&&m| {
                let l = inv.transform_point3(m);
                l.x.abs() < 10.0 && l.z > 1.5 && l.z < 18.0
            })
            .count()
    };
    scaffolds.sort_by(|a, b| {
        crowd(a)
            .cmp(&crowd(b))
            .then(b.piece.size[1].total_cmp(&a.piece.size[1]))
    });
    engine::core::log::info!(
        "highroad: {} scaffolds, {:?} models before the first five",
        scaffolds.len(),
        scaffolds.iter().take(5).map(crowd).collect::<Vec<_>>()
    );
    let scaffold = scaffolds.get(pick % scaffolds.len().max(1))?.clone();
    // It stands on its wall's +z: the run at it comes from out there.
    let mut route = Route::new(scaffold.point(0.0, 1.3, 7.5), scaffold.dir(0.0, -1.0));
    route.pole = kit_moves::features(&scaffold.piece)
        .into_iter()
        .filter(|f| f.way == Way::Pole)
        .map(|f| scaffold.point(f.a.x as f64, f.a.y as f64, f.a.z as f64))
        .next();
    route.piece = Some(scaffold);
    Some(route)
}

/// The controls for one step.
#[derive(Debug, Clone, Copy, Default)]
struct Pad {
    stick: Vec3,
    jump: bool,
    sprint: bool,
    crouch: bool,
}

fn walk(stick: Vec3) -> Pad {
    Pad {
        stick,
        ..Default::default()
    }
}

fn run(stick: Vec3) -> Pad {
    Pad {
        stick,
        sprint: true,
        ..Default::default()
    }
}

/// Where a clip's pilot is in its route, kept between steps.
#[derive(Debug, Clone, Copy, Default)]
struct Progress {
    stage: u32,
    /// Seconds in this stage.
    secs: f32,
    /// A lift reached (the scaffold).
    lift: u32,
    /// The route is done: the clip ends a moment later.
    done: bool,
    /// How high over the route's start the pilot is (the camera looks up at a climber).
    high: f32,
    /// Where the feet were a step ago, and at the last look (a roof run: stopped or not).
    was: DVec3,
    mark: DVec3,
    /// Seconds it has stood still, and seconds of jump still held.
    still: f32,
    hold: f32,
    /// What is under the feet ends over a drop a step ahead.
    edge: bool,
    /// The line a tour is on, whose end it runs to.
    rope: Option<Entity>,
}

impl Progress {
    fn next(&mut self) {
        self.stage += 1;
        self.secs = 0.0;
    }
}

/// On a nest, round the mast to the side a line leaves from. Returns the stick, and whether
/// the pilot stands there.
fn to_the_line(mast: &Found, line: (DVec3, DVec3), feet: DVec3) -> (Vec3, bool) {
    let foot = mast.at.translation();
    let along = toward(line.0, line.1);
    let side = Vec3::Y.cross(along);
    // Beside the line's start, a step along it.
    let stand = foot + (along * 0.5 + side * 0.35).as_dvec3();
    let off = level(feet, stand);
    if off < 0.12 {
        return (Vec3::ZERO, true);
    }
    let from = toward(foot, feet);
    let to = toward(foot, stand);
    let stick = if from.dot(to) > 0.5 {
        toward(feet, stand)
    } else {
        // Round the mast the shorter way, keeping a step off it.
        let way = from.cross(to).y.signum();
        let tangent = Vec3::Y.cross(from) * way;
        let r = level(feet, foot) as f32;
        (tangent + from * (0.6 - r) * 2.0).normalize_or_zero()
    };
    (stick * 0.45, false)
}

type Script = fn(&Route, &mut Progress, &Mover, DVec3) -> Pad;

/// Up the mast's rungs and round its rim onto the nest: forward held the whole way. Returns
/// the stick until the pilot stands on the nest.
fn up_the_mast(r: &Route, feet: DVec3, grounded: bool) -> Option<Pad> {
    let mast = r.mast.as_ref()?;
    if on_nest(mast, feet, grounded) {
        return None;
    }
    let rungs = mast.point(0.0, 0.0, 0.3);
    Some(walk(toward(feet, rungs)))
}

fn mast_zip(r: &Route, p: &mut Progress, m: &Mover, feet: DVec3) -> Pad {
    let (Some(mast), Some(line)) = (r.mast.as_ref(), r.line) else {
        return Pad::default();
    };
    let along = toward(line.0, line.1);
    match p.stage {
        0 => match up_the_mast(r, feet, m.grounded) {
            Some(pad) => pad,
            None => {
                p.next();
                Pad::default()
            }
        },
        // A breath on the nest, then round to the line.
        1 => {
            let (stick, there) = to_the_line(mast, line, feet);
            if there && p.secs > 0.6 {
                p.next();
            }
            walk(stick)
        }
        // A hop into the line.
        2 => {
            if m.zip.is_some() {
                p.next();
            }
            Pad {
                stick: along,
                jump: p.secs < 0.05,
                sprint: false,
                crouch: false,
            }
        }
        // Down it, and on where it lets go.
        3 => {
            if m.zip.is_none() {
                p.next();
            }
            walk(along)
        }
        // Off its end onto the far nest (or, where it ends on a roof, on along the roof).
        _ => {
            let landed = r
                .far
                .as_ref()
                .is_some_and(|far| on_nest(far, feet, m.grounded));
            p.done = landed || p.secs > 1.2;
            if r.far.is_none() && p.secs < 1.2 {
                run(along)
            } else {
                Pad::default()
            }
        }
    }
}

fn mast_rope(r: &Route, p: &mut Progress, m: &Mover, feet: DVec3) -> Pad {
    let (Some(mast), Some(line)) = (r.mast.as_ref(), r.line) else {
        return Pad::default();
    };
    let along = toward(line.0, line.1);
    match p.stage {
        0 => match up_the_mast(r, feet, m.grounded) {
            Some(pad) => pad,
            None => {
                p.next();
                Pad::default()
            }
        },
        1 => {
            let (stick, there) = to_the_line(mast, line, feet);
            if there && p.secs > 0.6 {
                p.next();
            }
            walk(stick)
        }
        // A held jump up onto the rope.
        2 => {
            if m.line.is_some() {
                p.next();
            }
            Pad {
                stick: along,
                jump: true,
                sprint: false,
                crouch: false,
            }
        }
        // Along it to the far nest.
        3 => {
            let there = r
                .far
                .as_ref()
                .is_some_and(|far| on_nest(far, feet, m.grounded));
            if there || m.line.is_none() && m.grounded && p.secs > 1.0 {
                p.next();
            }
            // (Off the rope's end the stick is let go: the nest is a step wide.)
            if m.line.is_some() {
                walk(along)
            } else {
                Pad::default()
            }
        }
        _ => {
            p.done = true;
            Pad::default()
        }
    }
}

fn rope_bridge(r: &Route, p: &mut Progress, _: &Mover, feet: DVec3) -> Pad {
    let Some(bridge) = r.piece.as_ref() else {
        return Pad::default();
    };
    let half = bridge.piece.size[0] as f64 * 0.5;
    let end = bridge.point(half + 4.0, 0.0, 0.0);
    // Along its middle: steered back onto its axis.
    let ahead = bridge.point(
        (bridge.at.inverse().transform_point3(feet).x + 3.0).min(half + 4.0),
        0.0,
        0.0,
    );
    if level(feet, end) < 1.0 && p.stage == 0 {
        p.next();
    }
    match p.stage {
        0 => run(toward(feet, ahead)),
        _ => {
            p.done = true;
            Pad::default()
        }
    }
}

fn scaffold(r: &Route, p: &mut Progress, m: &Mover, feet: DVec3) -> Pad {
    let (Some(scaffold), Some(pole)) = (r.piece.as_ref(), r.pole) else {
        return Pad::default();
    };
    let foot = scaffold.at.translation();
    let wall = scaffold.dir(0.0, -1.0);
    let local = scaffold.at.inverse().transform_point3(feet);
    let lifts = (scaffold.piece.size[1] / 3.0).floor() as u32;
    let lift = |n: u32| foot.y + n as f64 * 3.0;
    let on_lift = |n: u32| m.grounded && (feet.y - lift(n)).abs() < 0.15;
    match p.stage {
        // A running jump at the first lift, caught by its edge and climbed.
        0 => {
            if on_lift(1) {
                p.lift = 1;
                p.next();
            }
            // (The planks are a step deep: no stick once the hands have the edge.)
            let caught = m.hang.is_some() || m.mantle.is_some() || feet.y > lift(1) - 0.3;
            Pad {
                stick: if caught { Vec3::ZERO } else { wall },
                sprint: !caught,
                jump: local.z < 4.6 && local.y < 0.6 && m.grounded,
                crouch: false,
            }
        }
        // Along the planks to the corner pole; a hop at it.
        1 => {
            if m.pole.is_some() {
                p.next();
                return Pad::default();
            }
            if p.lift >= lifts {
                p.stage = 4;
                p.secs = 0.0;
                return Pad::default();
            }
            let near = level(feet, pole) < 0.7;
            Pad {
                stick: toward(feet, pole) * if near { 1.0 } else { 0.6 },
                jump: near && m.grounded && p.secs > 0.3,
                sprint: false,
                crouch: false,
            }
        }
        // Up the pole (round it to the open side, under the next lift) until that lift is
        // at the hips.
        2 => {
            let Some(hold) = m.pole else {
                p.stage = 1;
                p.secs = 0.0;
                return Pad::default();
            };
            if feet.y > lift(p.lift + 1) - 1.25 {
                p.next();
            }
            Pad {
                stick: if p.secs < 0.2 {
                    -hold.out
                } else {
                    m_stick(m, -hold.out)
                },
                sprint: true,
                jump: false,
                crouch: false,
            }
        }
        // Step off onto the planks.
        3 => {
            if on_lift(p.lift + 1) {
                p.lift += 1;
                p.stage = 1;
                p.secs = 0.0;
                return Pad::default();
            }
            let onto = toward(feet, scaffold.point(local.x * 0.5, 0.0, 0.7));
            Pad {
                stick: onto,
                jump: m.pole.is_some() && p.secs > 0.05 && p.secs < 0.1,
                sprint: false,
                crouch: false,
            }
        }
        // On the top lift: to its middle, and look out.
        _ => {
            let mid = scaffold.point(0.0, 0.0, 0.75);
            if level(feet, mid) > 0.3 && p.secs < 3.0 {
                walk(toward(feet, mid) * 0.6)
            } else {
                p.done = true;
                Pad::default()
            }
        }
    }
}

/// The stick that goes on meaning "climb" on a pole: the one that was held (the hold keeps
/// it while the body goes round), else toward the pole.
/// A house with open, level ground before one of its walls: the pilot starts seven meters
/// out, facing it. The tallest first.
fn house_route(world: &mut World, pick: usize) -> Option<Route> {
    use engine::world::physics::{Collider, ColliderShape, PhysicsQueries, QueryFilter};
    let mut q = world.query::<(Entity, &crate::models::Model, &GlobalTransform)>();
    let models: Vec<(Entity, String, GlobalTransform)> = q
        .iter(world)
        .filter(|(_, m, _)| m.path.contains("city/vantress/"))
        .map(|(e, m, g)| (e, m.path.clone(), *g))
        .collect();
    let mut parts = world.query::<(Entity, &crate::town_run::RunPart, &Collider, &ChildOf)>();
    let bodies: Vec<(Entity, Entity, ColliderShape)> = parts
        .iter(world)
        .map(|(e, _, c, parent)| (parent.parent(), e, c.shape.clone()))
        .collect();
    let queries = world.resource::<PhysicsQueries>().0.clone();
    let filter = QueryFilter::default();
    const OUT: f64 = 7.0;
    let mut found: Vec<(f64, String, Route)> = Vec::new();
    for (root, path, at) in &models {
        let Some((_, part, shape)) = bodies.iter().find(|(r, _, _)| r == root) else {
            continue;
        };
        // Its body's box, in the model's own frame.
        let mut points: Vec<Vec3> = Vec::new();
        match shape {
            ColliderShape::ConvexHull { points: p } => points.extend(p.iter().copied()),
            ColliderShape::Compound(pieces) => {
                for (off, _, piece) in pieces {
                    if let ColliderShape::ConvexHull { points: p } = piece {
                        points.extend(p.iter().map(|p| *p + *off));
                    }
                }
            }
            _ => {}
        }
        let (Some(low), Some(high)) = (
            points.iter().copied().reduce(Vec3::min),
            points.iter().copied().reduce(Vec3::max),
        ) else {
            continue;
        };
        let scale = at.to_transform().scale;
        let height = ((high.y - low.y) * scale.y) as f64;
        if height < 6.0 {
            continue;
        }
        let mid = (low + high) * 0.5;
        let foot = at.transform_point(DVec3::new(mid.x as f64, low.y as f64, mid.z as f64));
        let name = path
            .rsplit('/')
            .next()
            .and_then(|f| f.split('.').next())
            .unwrap_or("")
            .to_string();
        for (side, local) in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z]
            .into_iter()
            .enumerate()
        {
            let way = flat(at.transform_vector(local)).normalize_or_zero();
            let half = ((high - low) * 0.5 * scale).dot(local.abs()) as f64;
            let from = foot - (way * (half + OUT) as f32).as_dvec3();
            // Level ground to start on, and nothing between it and this house's wall.
            let Some(ground) = queries
                .raycast(from + DVec3::Y * 4.0, Vec3::NEG_Y, 6.0, &filter)
                .filter(|g| g.normal.y > 0.95 && (g.point.y - foot.y).abs() < 0.8)
            else {
                continue;
            };
            let clear = |h: f64| {
                queries
                    .raycast(
                        ground.point + DVec3::Y * h,
                        way,
                        (OUT + 2.0) as f32,
                        &filter,
                    )
                    .filter(|w| w.entity == *part && w.distance as f64 > OUT - 2.0)
            };
            let (Some(wall), Some(_)) = (clear(0.6), clear(1.7)) else {
                continue;
            };
            let mut route = Route::new(ground.point + DVec3::Y * 1.1, way);
            route.house = Some((wall.point, height));
            found.push((height, format!("{name} side {side}"), route));
        }
    }
    found.sort_by(|a, b| {
        let (p, q) = (a.2.start, b.2.start);
        b.0.total_cmp(&a.0).then(
            (p.x, p.z)
                .partial_cmp(&(q.x, q.z))
                .unwrap_or(std::cmp::Ordering::Equal),
        )
    });
    engine::core::log::info!(
        "highroad: {} house walls with room before them; the first: {:?}",
        found.len(),
        found
            .iter()
            .take(12)
            .map(|f| (&f.1, f.0 as f32))
            .collect::<Vec<_>>()
    );
    // (`HIGHROAD_HOUSE`: of those whose name and side say so, as "mansion side 1".)
    if let Ok(only) = std::env::var("HIGHROAD_HOUSE") {
        found.retain(|f| f.1.contains(&only));
    }
    let (_, name, route) = found.get(pick % found.len().max(1))?;
    engine::core::log::info!("highroad: climbing {name}");
    Some(route.clone())
}

/// At a house's wall and up it: a run and a jump at it with the stick held into it, the
/// stick held on up the wall, round its eaves and onto its roof (a jump where it stops).
fn house_climb(r: &Route, p: &mut Progress, m: &Mover, feet: DVec3) -> Pad {
    let Some((wall, height)) = r.house else {
        p.done = true;
        return Pad::default();
    };
    let stick = r.facing;
    let up = feet.y - (r.start.y - 1.1);
    p.high = up as f32;
    match p.stage {
        0 => {
            // (Or stopped short of it by something on the street: over that.)
            if level(feet, wall) < 2.2 || (p.secs > 0.6 && m.velocity.length() < 1.2) {
                p.next();
            }
            walk(stick)
        }
        1 => {
            // (Held, for a full jump.)
            if p.secs > 0.25 {
                p.next();
            }
            Pad {
                jump: true,
                ..walk(stick)
            }
        }
        2 => {
            if (m.perch.is_some() || (m.grounded && m.face.is_none() && m.mantle.is_none()))
                && up > height * 0.45
            {
                p.next();
            }
            // Where it has stopped a while, jump: up the wall, or at it again.
            p.lift = if m.velocity.length() < 0.05 {
                p.lift + 1
            } else {
                0
            };
            let jump = p.lift > 45;
            if p.lift > 57 {
                p.lift = 0;
            }
            Pad {
                jump,
                ..walk(stick)
            }
        }
        _ => {
            // Up: stands there and looks.
            if p.secs > 1.2 {
                p.done = true;
            }
            Pad::default()
        }
    }
}

/// A roof to run from: the west end of the harbour street's row (`pick` starts a quarter
/// of a meter further across it), eastward. `HIGHROAD_ROOF` ("x z dx dz") is another roof
/// and way.
fn roof_route(world: &mut World, pick: usize) -> Option<Route> {
    use engine::world::physics::{PhysicsQueries, QueryFilter};
    let n: Vec<f64> = std::env::var("HIGHROAD_ROOF")
        .unwrap_or_default()
        .split_whitespace()
        .filter_map(|v| v.parse().ok())
        .collect();
    let (x, z, dx, dz) = if n.len() >= 4 {
        (n[0], n[1], n[2], n[3])
    } else {
        (-112.7, -11.3 + 0.25 * pick as f64, 1.0, 0.0)
    };
    // (A fifth number: what is under that height, where a street runs under a roof.)
    let from = n.get(4).copied().unwrap_or(60.0);
    let top = world.resource::<PhysicsQueries>().0.raycast(
        DVec3::new(x, from, z),
        Vec3::NEG_Y,
        from as f32 + 20.0,
        &QueryFilter::default(),
    )?;
    let way = Vec3::new(dx as f32, 0.0, dz as f32).normalize_or_zero();
    Some(Route::new(top.point + DVec3::Y * 0.95, way))
}

/// How far a roof run goes, m, and for how long at most, s.
const ROOF_RUN: f64 = 62.0;
const ROOF_SECS: f32 = 13.0;

/// Over the roofs as a player runs them: the stick held one way at a sprint, a jump at
/// each edge over a drop and wherever stopped.
fn roof_run(r: &Route, p: &mut Progress, m: &Mover, feet: DVec3) -> Pad {
    p.high = (feet.y - (r.start.y - 0.95)) as f32;
    if p.lift == 0 {
        (p.was, p.mark) = (feet, feet);
    }
    p.lift += 1;
    // (Where it is, not how fast it means to go: a body pushing at a wall reads a walk's
    // speed. Or going nowhere for over half a second: swinging on a rope.)
    let stopped = feet.distance(p.was) < 0.6 * DT;
    p.was = feet;
    if p.lift.is_multiple_of(36) {
        if feet.distance(p.mark) < 0.5 {
            p.still = 1.0;
        }
        p.mark = feet;
    }
    p.still = if stopped || p.still >= 1.0 {
        p.still + DT as f32
    } else {
        0.0
    };
    p.hold -= DT as f32;
    if p.hold < -0.3 && (p.still > 0.33 || (p.edge && m.grounded)) {
        p.hold = 0.2;
        p.still = 0.0;
    }
    if level(feet, r.start) > ROOF_RUN || p.secs > ROOF_SECS {
        p.done = true;
    }
    Pad {
        jump: p.hold > 0.0,
        ..run(r.facing)
    }
}

/// A route with a [`Plan`] from where the feet stand at `feet`, going `way`.
fn line_route(feet: DVec3, way: Vec3, plan: Plan) -> Option<Route> {
    let mut route = Route::new(feet + DVec3::Y * 0.95, way.normalize_or_zero());
    route.plan = Some(plan);
    Some(route)
}

/// Along a line of the town as a player takes it: a breath, then the stick held the way it
/// goes (with a jump into a zip line, else a jump wherever stopped), and let go of where a
/// ride ends.
fn line_run(r: &Route, p: &mut Progress, m: &Mover, feet: DVec3) -> Pad {
    let Some(plan) = r.plan else {
        return Pad::default();
    };
    p.high = (feet.y - (r.start.y - 0.95)) as f32;
    if p.done {
        return Pad::default();
    }
    let stopped = feet.distance(p.was) < 0.6 * DT;
    p.was = feet;
    p.still = if stopped { p.still + DT as f32 } else { 0.0 };
    p.hold -= DT as f32;
    match p.stage {
        0 => {
            // (The free run is held from a jump on the spot, down again before the run.)
            if p.secs > if plan.held { 1.6 } else { 0.6 } {
                p.next();
                p.still = 0.0;
            }
            Pad {
                jump: plan.held && p.secs > 0.3,
                ..Pad::default()
            }
        }
        1 => {
            if m.zip.is_some() {
                p.next();
                return walk(r.facing);
            }
            // (`HIGHROAD_NO_HOP`: no jump where it is stopped either, a sprint and no more.)
            let hops = std::env::var_os("HIGHROAD_NO_HOP").is_none();
            if hops && !plan.jump && !plan.crouch && !plan.held && p.hold < -0.3 && p.still > 0.33 {
                p.hold = 0.2;
                p.still = 0.0;
            }
            let landed = plan.crouch && m.grounded && p.high < -4.0;
            if level(feet, r.start) > plan.far || p.secs > plan.secs || landed {
                p.done = true;
            }
            Pad {
                stick: r.facing,
                jump: if plan.jump {
                    p.secs < plan.hop && m.line.is_none()
                } else {
                    plan.held || p.hold > 0.0
                },
                sprint: plan.sprint,
                crouch: plan.crouch,
            }
        }
        // Down a zip line, and put down where it ends.
        2 => {
            if m.zip.is_none() {
                p.next();
            }
            walk(r.facing)
        }
        _ => {
            p.done = p.secs > 1.0;
            Pad::default()
        }
    }
}

/// The points of `HIGHROAD_TOUR` ("x y z; x y z; ..."), the pilot on what is under the first.
fn tour_route(world: &mut World, _: usize) -> Option<Route> {
    use engine::world::physics::{PhysicsQueries, QueryFilter};
    let points: Vec<DVec3> = std::env::var("HIGHROAD_TOUR")
        .unwrap_or_default()
        .split(';')
        .filter_map(|p| {
            let n: Vec<f64> = p
                .split_whitespace()
                .filter_map(|v| v.parse().ok())
                .collect();
            (n.len() == 3).then(|| DVec3::new(n[0], n[1], n[2]))
        })
        .collect();
    let (first, next) = (*points.first()?, *points.get(1)?);
    let q = world.resource::<PhysicsQueries>().0.clone();
    let floor = [(0.0, 0.0), (0.5, 0.0), (-0.5, 0.0), (0.0, 0.5), (0.0, -0.5)]
        .into_iter()
        .find_map(|(x, z)| {
            q.raycast(
                first + DVec3::new(x, 0.6, z),
                Vec3::NEG_Y,
                4.0,
                &QueryFilter::default(),
            )
            .filter(|h| h.distance > 0.3 && h.normal.y > 0.52)
        })?;
    let mut route = Route::new(floor.point + DVec3::Y * 0.95, toward(first, next));
    route.points = points;
    Some(route)
}

/// A run by the route's points as a player runs it who knows the way: a breath, then the
/// stick toward the next point with sprint and jump held all the way (the free run). A
/// point is got to within 1.5 m of it on the level, or once it is passed close by; a
/// line's end once the line is stepped off.
fn tour_run(r: &Route, p: &mut Progress, m: &Mover, feet: DVec3) -> Pad {
    p.high = (feet.y - (r.start.y - 0.95)) as f32;
    if p.done {
        return Pad::default();
    }
    if p.stage == 0 {
        if p.secs > 0.6 {
            p.next();
            p.mark = feet;
        }
        return Pad::default();
    }
    let Some(&to) = r.points.get(p.stage as usize) else {
        p.done = true;
        return Pad::default();
    };
    let way = toward(p.mark, to);
    let past = (feet - to).as_vec3().dot(way) > 0.0 && level(feet, to) < 2.5;
    let near = (level(feet, to) < 1.5 || past) && (feet.y - to.y).abs() < 3.0;
    // (The points after the first: a line's end, the next one's start, in turn.)
    // (A line's end is got to once the line is left: on the feet, in the hop from it over
    // its mast, or on the next line already. A hop never touches a floor.)
    let end = p.stage % 2 == 1;
    let line = m.line.as_ref().map(|l| l.element);
    if end && p.rope.is_none() {
        p.rope = line;
    }
    let on = if end {
        (m.grounded && line.is_none()) || m.leap.is_some() || (line.is_some() && line != p.rope)
    } else {
        m.grounded || line.is_some()
    };
    let near = near || (!end && line.is_some() && level(feet, to) < 4.0);
    if near && on && m.zip.is_none() {
        p.next();
        p.mark = feet;
        p.rope = None;
    }
    Pad {
        stick: toward(feet, to),
        jump: true,
        sprint: true,
        crouch: false,
    }
}

fn m_stick(m: &Mover, fallback: Vec3) -> Vec3 {
    m.pole
        .and_then(|h| h.held)
        .map_or(fallback, |(stick, _)| stick)
}

struct Clip {
    name: &'static str,
    secs: f32,
    route: fn(&mut World, usize) -> Option<Route>,
    script: Script,
    camera: fn(&Route, &Progress) -> Cam,
}

/// The camera, from the pilot: meters behind the way it goes, to its right and up; how far
/// over the pilot's middle it looks; and the way it looks along, where that is not the way
/// the pilot goes (a street too narrow to stand behind it in).
struct Cam {
    back: f32,
    right: f32,
    up: f32,
    look_up: f32,
    along: Option<Vec3>,
    /// Where it stands instead, when it doesn't follow (over the roofs across a street).
    eye: Option<DVec3>,
}

fn cam(back: f32, right: f32, up: f32, look_up: f32) -> Cam {
    Cam {
        back,
        right,
        up,
        look_up,
        along: None,
        eye: None,
    }
}

/// Frames drawn before a clip starts (the pilot stands; the exposure settles on the view).
const WARM_UP: u32 = 20;
/// Frames drawn before a still, for the same.
const BEFORE_A_STILL: f32 = 6.0;

/// The frames to draw before a clip: none in a dry run, a few for stills (each still has
/// its own before it; these bring the city's textures in).
fn warm_up() -> u32 {
    if dry() {
        0
    } else if env_list("HIGHROAD_STILLS").is_empty() {
        WARM_UP
    } else {
        4
    }
}

const CLIPS: &[Clip] = &[
    Clip {
        name: "mast_zip",
        secs: 24.0,
        route: |world, pick| mast_route(world, layers::ZIPLINE, pick),
        script: mast_zip,
        camera: |_, p| match p.stage {
            0 => cam(5.0, 1.8, 1.2, 0.6),
            1 | 2 => cam(3.6, 1.2, 1.6, 0.3),
            _ => cam(4.6, 1.8, 1.4, 0.1),
        },
    },
    Clip {
        name: "mast_rope",
        secs: 34.0,
        route: |world, pick| mast_route(world, layers::TIGHTROPE, pick),
        script: mast_rope,
        camera: |_, p| match p.stage {
            0 => cam(5.0, 1.8, 1.2, 0.6),
            1 | 2 => cam(3.6, 1.2, 1.6, 0.3),
            _ => cam(3.8, 1.5, 1.2, 0.2),
        },
    },
    Clip {
        name: "rope_bridge",
        secs: 9.0,
        route: bridge_route,
        script: rope_bridge,
        camera: |_, _| cam(4.2, 1.2, 1.4, 0.4),
    },
    Clip {
        name: "scaffold",
        secs: 26.0,
        route: scaffold_route,
        script: scaffold,
        // Along the wall toward the corner pole, from out before the scaffold and above:
        // down between its lifts.
        camera: |r, _| {
            let side = r.piece.as_ref().zip(r.pole).map(|(scaffold, pole)| {
                let x = scaffold.at.inverse().transform_point3(pole).x.signum() as f32;
                (scaffold.dir(x, 0.0), x)
            });
            Cam {
                along: side.map(|(along, _)| along),
                ..cam(5.5, 4.0 * side.map_or(1.0, |(_, x)| x), 2.8, 0.4)
            }
        },
    },
    Clip {
        name: "house_climb",
        secs: 40.0,
        route: house_route,
        script: house_climb,
        // From the street behind, off to a side; under the climber as it goes up.
        camera: |r, p| Cam {
            along: Some(r.facing),
            ..cam(6.5, 3.2, (1.3 - p.high * 0.3).max(-2.2), 0.7)
        },
    },
    Clip {
        name: "roof_run",
        secs: ROOF_SECS + 1.5,
        route: roof_route,
        script: roof_run,
        // From behind and over the street's side of the row, above the roofs.
        camera: |r, _| Cam {
            along: Some(r.facing),
            ..cam(7.5, 3.6, 2.8, 0.5)
        },
    },
    // The free run: over the roofs with the stick, sprint and jump held, from a jump on the
    // spot (the roof and way of `HIGHROAD_ROOF`, else the harbour row's eastward).
    Clip {
        name: "free_run",
        secs: 12.5,
        route: |world, pick| {
            let mut route = roof_route(world, pick)?;
            route.plan = Some(Plan {
                sprint: true,
                crouch: false,
                jump: false,
                hop: 0.2,
                held: true,
                far: 80.0,
                secs: 12.0,
            });
            Some(route)
        },
        script: line_run,
        camera: |r, _| Cam {
            along: Some(r.facing),
            ..cam(7.5, 3.6, 2.8, 0.5)
        },
    },
    // A sprint alone, from the place and along the way of `HIGHROAD_ROOF` (a jump only where
    // it is stopped): under what is at the head on the way.
    Clip {
        name: "sprint_on",
        secs: 9.0,
        route: |world, pick| {
            let mut route = roof_route(world, pick)?;
            route.plan = Some(Plan {
                sprint: true,
                crouch: false,
                jump: false,
                hop: 0.2,
                held: false,
                far: 60.0,
                secs: 8.5,
            });
            Some(route)
        },
        script: line_run,
        camera: |r, _| Cam {
            along: Some(r.facing),
            ..cam(6.0, 2.4, 2.0, 0.5)
        },
    },
    // A run by points of the town with sprint and jump held (`HIGHROAD_TOUR`; as long as
    // `HIGHROAD_SECS` says).
    Clip {
        name: "tour",
        secs: 30.0,
        route: tour_route,
        script: tour_run,
        camera: |_, _| cam(4.4, 1.6, 1.8, 0.5),
    },
    // A rope over the head: from the roof or the nest under its end (the place and way of
    // `HIGHROAD_ROOF`), a jump held along it, and the walk over.
    Clip {
        name: "rope_on",
        secs: 9.0,
        route: |world, pick| {
            let mut route = roof_route(world, pick)?;
            route.plan = Some(Plan {
                sprint: false,
                crouch: false,
                jump: true,
                hop: 1.2,
                held: false,
                far: 40.0,
                secs: 8.5,
            });
            Some(route)
        },
        script: line_run,
        camera: |r, _| Cam {
            along: Some(r.facing),
            ..cam(5.2, 2.4, 1.6, 0.35)
        },
    },
    // A zip line made fast to a roof at the feet, down to a lower roof (zip 14 of the town).
    Clip {
        name: "roof_zip",
        secs: 9.0,
        route: |_, _| {
            line_route(
                DVec3::new(-143.93, 11.47, -39.41),
                Vec3::new(-4.2, 0.0, -30.2),
                Plan {
                    sprint: false,
                    crouch: false,
                    jump: true,
                    hop: 0.2,
                    held: false,
                    far: 60.0,
                    secs: 6.0,
                },
            )
        },
        script: line_run,
        camera: |r, _| Cam {
            along: Some(r.facing),
            ..cam(7.0, 3.2, 2.6, 0.2)
        },
    },
    // A rope from roof to roof, made fast inside both (rope 2393).
    Clip {
        name: "roof_rope",
        secs: 13.0,
        route: |_, _| {
            line_route(
                DVec3::new(63.92, 6.79, -59.67),
                Vec3::new(11.8, 0.0, -10.4),
                Plan {
                    sprint: false,
                    crouch: false,
                    jump: false,
                    hop: 0.2,
                    held: false,
                    far: 15.3,
                    secs: 10.0,
                },
            )
        },
        script: line_run,
        camera: |r, _| Cam {
            along: Some(r.facing),
            ..cam(5.5, 4.2, 1.8, 0.3)
        },
    },
    // A catwalk that ends at a wall with a jetty over the head (catwalk 914, from its east).
    Clip {
        name: "catwalk_wall",
        secs: 9.0,
        route: |_, _| {
            line_route(
                DVec3::new(-126.92, 4.87, -10.33),
                Vec3::new(-6.1, 0.0, 1.3),
                Plan {
                    sprint: true,
                    crouch: false,
                    jump: false,
                    hop: 0.2,
                    held: false,
                    far: 7.5,
                    secs: 6.0,
                },
            )
        },
        script: line_run,
        camera: |r, p| Cam {
            along: Some(r.facing),
            ..cam(6.5, 3.0, (2.2 - p.high * 0.3).max(0.6), 0.6)
        },
    },
    // Down from a roof with crouch held: over the eaves by the hands, in under them, down
    // the wall and off (a house of the harbour quarter, seen from the street).
    Clip {
        name: "roof_down",
        secs: 9.0,
        route: |_, _| {
            line_route(
                DVec3::new(-92.0, 10.45, -21.0),
                Vec3::NEG_Z,
                Plan {
                    sprint: false,
                    crouch: true,
                    jump: false,
                    hop: 0.2,
                    held: false,
                    far: 12.0,
                    secs: 7.0,
                },
            )
        },
        script: line_run,
        camera: |r, _| Cam {
            along: Some(r.facing),
            eye: Some(DVec3::new(-97.2, 4.6, -27.6)),
            ..cam(6.0, 3.0, 2.0, 0.3)
        },
    },
    // The same down a roof with a moulding across it, a skirt and eaves (the row house).
    Clip {
        name: "roof_down_row",
        secs: 9.5,
        route: |_, _| {
            line_route(
                DVec3::new(-87.0, 9.05, -11.0),
                Vec3::NEG_Z,
                Plan {
                    sprint: false,
                    crouch: true,
                    jump: false,
                    hop: 0.2,
                    held: false,
                    far: 12.0,
                    secs: 7.5,
                },
            )
        },
        script: line_run,
        camera: |r, _| Cam {
            along: Some(r.facing),
            eye: Some(DVec3::new(-90.6, 4.2, -18.2)),
            ..cam(6.0, 3.0, 2.0, 0.3)
        },
    },
    // A sprint east along the harbour row: the verge of a roof that meets another's side,
    // a step too tall for the feet, taken in the stride.
    Clip {
        name: "roof_stride",
        secs: 9.5,
        route: |_, _| {
            line_route(
                DVec3::new(-112.7, 8.7, -10.05),
                Vec3::X,
                Plan {
                    sprint: true,
                    crouch: false,
                    jump: false,
                    hop: 0.2,
                    held: false,
                    far: 36.0,
                    secs: 8.0,
                },
            )
        },
        script: line_run,
        camera: |r, _| Cam {
            along: Some(r.facing),
            ..cam(7.5, 3.6, 2.8, 0.5)
        },
    },
];

/// The clip being played.
#[derive(Resource)]
struct Playing {
    clip: usize,
    pilot: Entity,
    route: Route,
    progress: Progress,
    step: u32,
    frame: u32,
    /// The camera's eye, eased.
    eye: Option<DVec3>,
    /// The way the camera looks along (the route's, eased).
    heading: Vec3,
    /// Seconds since the route was done.
    over: f32,
    /// Frames still to draw before the clip starts.
    warm: u32,
    /// How much of the way from the pilot out to the eye is clear (1: all of it).
    reach: f32,
    /// What its pictures are named after: the clip, and the pick of a try.
    tag: String,
}

fn env_list(name: &str) -> Vec<String> {
    std::env::var(name)
        .unwrap_or_default()
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn dry() -> bool {
    std::env::var_os("HIGHROAD_DRY").is_some()
}

fn pick_of(name: &str) -> usize {
    env_list("HIGHROAD_PICK")
        .iter()
        .find_map(|p| {
            let (clip, n) = p.split_once('=')?;
            (clip == name).then(|| n.parse().ok())?
        })
        .unwrap_or(0)
}

/// What the pilot holds, in a word (for the dry run's log).
fn held(m: &Mover) -> &'static str {
    if m.zip.is_some() {
        "zip"
    } else if m.ladder.is_some() {
        "ladder"
    } else if m.line.is_some() {
        "line"
    } else if m.bar.is_some() {
        "bar"
    } else if m.pole.is_some() {
        "pole"
    } else if m.face.is_some() {
        "wall"
    } else if m.hang.is_some() {
        "hang"
    } else if m.mantle.is_some() {
        "mantle"
    } else if m.perch.is_some() {
        "perch"
    } else if m.leap.is_some() {
        "leap"
    } else if m.grounded {
        "ground"
    } else {
        "air"
    }
}

fn begin(world: &mut World, k: usize, pick: Option<usize>) {
    let clip = &CLIPS[k];
    if let Some(old) = world.remove_resource::<Playing>()
        && let Ok(e) = world.get_entity_mut(old.pilot)
    {
        e.despawn();
    }
    if std::env::var_os("HIGHROAD_BEFORE").is_some() {
        let mut q = world.query_filtered::<Entity, With<Marked>>();
        let marks: Vec<Entity> = q.iter(world).collect();
        for e in marks {
            if let Ok(e) = world.get_entity_mut(e) {
                e.despawn();
            }
        }
    }
    if dry() {
        world.insert_resource(RenderPaused);
    }
    let Some(route) = (clip.route)(world, pick.unwrap_or_else(|| pick_of(clip.name))) else {
        engine::core::log::warn!("highroad: nothing in the city for {}", clip.name);
        return;
    };
    engine::core::log::info!(
        "highroad: {} starts at {:.1} {:.1} {:.1}",
        clip.name,
        route.start.x,
        route.start.y,
        route.start.z
    );
    let mut queue = engine::core::ecs::world::CommandQueue::default();
    let profile = MovementProfile {
        wall_climb: std::env::var_os("HIGHROAD_BEFORE").is_none(),
        // (`HIGHROAD_NO_FREE`: a held jump is one jump, as before the free run.)
        free_run: std::env::var_os("HIGHROAD_NO_FREE").is_none(),
        ..MovementProfile::pilot()
    };
    let pilot = {
        let mut commands = Commands::new(&mut queue, world);
        engine_movement::demo::spawn_character(
            &mut commands,
            "Pilot",
            route.start,
            route.facing,
            engine_movement::look::fighter::Style::Pilot,
            profile,
            (),
        )
    };
    queue.apply(world);
    let heading = route.facing;
    world.insert_resource(Playing {
        clip: k,
        pilot,
        route,
        progress: Progress::default(),
        step: 0,
        frame: 0,
        eye: None,
        heading,
        over: 0.0,
        warm: warm_up(),
        reach: 1.0,
        tag: pick.map_or(clip.name.to_string(), |n| format!("{}_{n}", clip.name)),
    });
}

/// One step of the clip: the pad from its script, the camera, and a picture when one is due.
fn step(world: &mut World, editor: &mut Editor, dir: &std::path::Path) {
    let Some(mut playing) = world.remove_resource::<Playing>() else {
        return;
    };
    let clip = &CLIPS[playing.clip];
    let (Some(mover), Some(at)) = (
        world.get::<Mover>(playing.pilot).cloned(),
        world.get::<Transform>(playing.pilot).map(|t| t.translation),
    ) else {
        // (The mover is added on the pilot's first frame.)
        world.insert_resource(playing);
        return;
    };
    // The route done and looked at for a moment: the rest of the clip's steps pass undrawn.
    if playing.progress.done {
        playing.over += DT as f32;
    }
    if playing.over > 1.5 {
        world.insert_resource(RenderPaused);
        world.insert_resource(playing);
        return;
    }
    let t = playing.step as f32 * DT as f32;
    let feet = at - DVec3::Y * 0.9;
    let warming = playing.warm > 0;
    let pad = if warming {
        Pad::default()
    } else {
        // (A step ahead the way the route goes, whatever is highest stands well under the
        // feet: an edge over a drop.)
        let ahead = feet + (playing.route.facing * 0.9).as_dvec3();
        playing.progress.edge = world
            .resource::<engine::world::physics::PhysicsQueries>()
            .0
            .raycast(
                DVec3::new(ahead.x, 60.0, ahead.z),
                Vec3::NEG_Y,
                80.0,
                &engine::world::physics::QueryFilter::excluding(playing.pilot),
            )
            .is_none_or(|h| h.point.y < feet.y - 1.2);
        let pad = (clip.script)(&playing.route, &mut playing.progress, &mover, feet);
        playing.progress.secs += DT as f32;
        pad
    };
    if let Some(mut m) = world.get_mut::<Mover>(playing.pilot) {
        m.variable_jump = true;
    }
    if let Some(mut intent) = world.get_mut::<MoveIntent>(playing.pilot) {
        intent.direction = pad.stick;
        intent.jump = pad.jump;
        intent.sprint = pad.sprint;
        intent.crouch = pad.crouch;
    }
    // The camera: behind the way the pilot goes (eased, so a turn swings it round slowly).
    let going = flat(mover.velocity);
    if going.length() > 1.5 {
        let want = going.normalize();
        playing.heading = (playing.heading + (want - playing.heading) * 0.02).normalize_or(want);
    }
    let view = (clip.camera)(&playing.route, &playing.progress);
    let along = view.along.unwrap_or(playing.heading);
    let side = along.cross(Vec3::Y);
    let want = view
        .eye
        .unwrap_or(at + (-along * view.back + side * view.right + Vec3::Y * view.up).as_dvec3());
    let eye = match playing.eye {
        Some(eye) => eye + (want - eye) * 0.08,
        None => want,
    };
    playing.eye = Some(eye);
    let target = at + DVec3::Y * view.look_up as f64;
    // Nothing between the pilot and the eye: the eye comes in to before a house in the way
    // (at once), and goes back out slowly when the way is clear again.
    let head = at + DVec3::Y * 0.6;
    let way = (eye - head).as_vec3();
    let clear = world
        .resource::<engine::world::physics::PhysicsQueries>()
        .0
        .raycast(
            head,
            way.normalize_or_zero(),
            way.length(),
            &engine::world::physics::QueryFilter::excluding(playing.pilot),
        )
        .map_or(1.0, |h| {
            ((h.distance - 0.4) / way.length().max(0.01)).clamp(0.12, 1.0)
        });
    playing.reach = if clear < playing.reach {
        clear
    } else {
        playing.reach + (clear - playing.reach) * 0.03
    };
    let eye = head + (way * playing.reach).as_dvec3();
    if let Some(mut cam) = world.get_mut::<Transform>(editor.camera) {
        *cam = Transform::from_translation(eye).looking_at(target, Vec3::Y);
        let fwd = cam.forward();
        if let Some(mut c) = world.get_mut::<crate::camera::EditorCamera>(editor.camera) {
            *c = crate::camera::EditorCamera::looking(fwd);
        }
    }
    if warming {
        // The pilot stands where it starts, drawn and not kept.
        world.remove_resource::<RenderPaused>();
        playing.warm -= 1;
        world.insert_resource(playing);
        return;
    }
    if dry() {
        let every = std::env::var("HIGHROAD_LOG")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(15);
        if playing.step.is_multiple_of(every) {
            let aim = mover.leap.map_or(String::new(), |l| {
                format!(
                    " to {:?} at {:.1} {:.1} {:.1}",
                    l.aim, l.to.x, l.to.y, l.to.z
                )
            });
            let pole = playing.route.pole.map_or(String::new(), |p| {
                format!(" pole {:.1} {:.1} {:.1}", p.x, p.y, p.z)
            });
            engine::core::log::info!(
                "  {} {t:5.2} stage {} {} {:.1} m/s at {:.2} {:.2} {:.2}{aim}{pole}",
                clip.name,
                playing.progress.stage,
                held(&mover),
                mover.velocity.length(),
                feet.x,
                feet.y,
                feet.z
            );
        }
    } else {
        let listed = env_list("HIGHROAD_STILLS");
        let stills: Vec<f32> = listed
            .iter()
            .filter_map(|s| match s.split_once('@') {
                Some((name, at)) => (name == clip.name).then(|| at.parse().ok())?,
                None => s.parse().ok(),
            })
            .collect();
        let path = if listed.is_empty() {
            playing.step.is_multiple_of(3).then(|| {
                let d = dir.join(&playing.tag);
                let _ = std::fs::create_dir_all(&d);
                d.join(format!("{:04}.png", playing.frame))
            })
        } else {
            stills
                .iter()
                .find(|&&at| (t - at).abs() < DT as f32 * 0.5)
                .map(|at| dir.join(format!("{}_{:04.0}.png", playing.tag, at * 100.0)))
        };
        // (The frames just before a still are drawn too: the exposure follows the view.)
        let soon = stills
            .iter()
            .any(|&at| at > t && at - t < BEFORE_A_STILL * DT as f32);
        match path {
            Some(path) => {
                world.remove_resource::<RenderPaused>();
                world
                    .resource_mut::<Screenshots>()
                    .request(path.to_string_lossy().to_string());
                playing.frame += 1;
            }
            None if soon => {
                world.remove_resource::<RenderPaused>();
            }
            None => world.insert_resource(RenderPaused),
        }
    }
    playing.step += 1;
    world.insert_resource(playing);
}

/// `HIGHROAD_HULLS` ("house_narrow,tavern"): the body of the first model of each name, as
/// the town run fitted it, into `<name>.hulls` under the pictures' folder: a line a convex
/// piece, its corners as "x y z" in meters in the model's own frame. (The movement tests
/// climb the same shapes without the city: `games/kit_moves/tests/houses`.)
fn dump_hulls(world: &mut World, dir: &std::path::Path) {
    use engine::world::physics::{Collider, ColliderShape};
    let names = env_list("HIGHROAD_HULLS");
    if names.is_empty() {
        return;
    }
    let mut q = world.query::<(Entity, &crate::models::Model, &GlobalTransform)>();
    let models: Vec<(Entity, String, GlobalTransform)> = q
        .iter(world)
        .map(|(e, m, g)| (e, m.path.clone(), *g))
        .collect();
    let mut parts = world.query::<(&crate::town_run::RunPart, &Collider, &ChildOf)>();
    for name in names {
        let Some((root, _, at)) = models.iter().find(|(_, p, _)| {
            p.rsplit('/').next().and_then(|f| f.split('.').next()) == Some(name.as_str())
        }) else {
            engine::core::log::warn!("hulls: no {name} in the city");
            continue;
        };
        let Some(shape) = parts
            .iter(world)
            .find(|(_, _, parent)| parent.parent() == *root)
            .map(|(_, c, _)| c.shape.clone())
        else {
            engine::core::log::warn!("hulls: {name} has no body");
            continue;
        };
        let scale = at.to_transform().scale;
        let mut text = String::new();
        let mut line = |points: &[Vec3], off: Vec3| {
            for p in points {
                let p = (*p + off) * scale;
                text.push_str(&format!("{:.3} {:.3} {:.3} ", p.x, p.y, p.z));
            }
            text.push('\n');
        };
        match &shape {
            ColliderShape::ConvexHull { points } => line(points, Vec3::ZERO),
            ColliderShape::Compound(pieces) => {
                for (off, _, piece) in pieces {
                    if let ColliderShape::ConvexHull { points } = piece {
                        line(points, *off);
                    }
                }
            }
            _ => {}
        }
        let file = dir.join(format!("{name}.hulls"));
        match std::fs::write(&file, &text) {
            Ok(()) => engine::core::log::info!(
                "hulls: {name}, {} pieces, scale {scale:?}",
                text.lines().count()
            ),
            Err(e) => engine::core::log::warn!("hulls: {}: {e}", file.display()),
        }
    }
}

/// Where something is: translation, rotation (x y z w), scale.
fn frame(at: &GlobalTransform) -> serde_json::Value {
    let t = at.to_transform();
    serde_json::json!({
        "at": [t.translation.x, t.translation.y, t.translation.z],
        "rot": [t.rotation.x, t.rotation.y, t.rotation.z, t.rotation.w],
        "scale": [t.scale.x, t.scale.y, t.scale.z],
    })
}

/// `HIGHROAD_SLICE`: the town as a test can stand it up again (see the module docs). A shape
/// many bodies share (a house model's) is written once.
fn dump_slice(world: &mut World, dir: &std::path::Path) {
    use engine::world::locomotion::Climbable;
    use engine::world::physics::{Collider, ColliderShape, RigidBody};
    use engine_movement::{TraversalElement, Zipline};
    use std::collections::HashMap;
    if std::env::var_os("HIGHROAD_SLICE").is_none() {
        return;
    }
    let mut names = world.query::<(Entity, &crate::models::Model)>();
    let names: HashMap<Entity, String> = names
        .iter(world)
        .map(|(e, m)| {
            let stem = m.path.rsplit('/').next().unwrap_or(&m.path);
            (e, stem.split('.').next().unwrap_or(stem).to_string())
        })
        .collect();
    let mut shapes: Vec<serde_json::Value> = Vec::new();
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut bodies = Vec::new();
    let mut q = world.query::<(Entity, &Collider, &GlobalTransform, Option<&ChildOf>)>();
    let all: Vec<(Entity, Collider, GlobalTransform, Option<Entity>)> = q
        .iter(world)
        .map(|(e, c, g, p)| (e, c.clone(), *g, p.map(|p| p.parent())))
        .collect();
    for (e, collider, at, parent) in all {
        // (Only what stands still: a body of its own or its parent's that moves is left.)
        let moves = [Some(e), parent].into_iter().flatten().any(|e| {
            world
                .get::<RigidBody>(e)
                .is_some_and(|b| !matches!(b.kind, engine::world::physics::BodyKind::Static))
        });
        if collider.sensor || moves || world.get::<Mover>(e).is_some() {
            continue;
        }
        let Ok(text) = serde_json::to_string(&collider.shape) else {
            continue;
        };
        let k = *seen.entry(text).or_insert_with(|| {
            shapes.push(serde_json::to_value(&collider.shape).unwrap_or_default());
            shapes.len() - 1
        });
        let flat = Collider {
            shape: ColliderShape::Sphere { radius: 0.0 },
            ..collider
        };
        bodies.push(serde_json::json!({
            "shape": k,
            "frame": frame(&at),
            "collider": flat,
            "name": parent.and_then(|p| names.get(&p)).cloned().unwrap_or_default(),
        }));
    }
    fn marks<C: Component + Clone + serde::Serialize>(world: &mut World) -> Vec<serde_json::Value> {
        let mut q = world.query::<(&C, &GlobalTransform)>();
        q.iter(world)
            .map(|(c, g)| serde_json::json!({ "frame": frame(g), "mark": c }))
            .collect()
    }
    let slice = serde_json::json!({
        "shapes": shapes,
        "bodies": bodies,
        "elements": marks::<TraversalElement>(world),
        "ziplines": marks::<Zipline>(world),
        "ladders": marks::<Climbable>(world),
        "pieces": marks::<KitPiece>(world),
    });
    // (`HIGHROAD_SLICE=second`: `second.slice.json`, another city's.)
    let name = std::env::var("HIGHROAD_SLICE")
        .ok()
        .filter(|n| n.chars().any(char::is_alphabetic))
        .unwrap_or_else(|| "vantress".into());
    let file = dir.join(format!("{name}.slice.json"));
    match std::fs::write(&file, slice.to_string()) {
        Ok(()) => engine::core::log::info!(
            "slice: {} bodies of {} shapes, {} elements, {} zip lines, {} ladders, {} pieces",
            slice["bodies"].as_array().map_or(0, Vec::len),
            slice["shapes"].as_array().map_or(0, Vec::len),
            slice["elements"].as_array().map_or(0, Vec::len),
            slice["ziplines"].as_array().map_or(0, Vec::len),
            slice["ladders"].as_array().map_or(0, Vec::len),
            slice["pieces"].as_array().map_or(0, Vec::len),
        ),
        Err(e) => engine::core::log::warn!("slice: {}: {e}", file.display()),
    }
}

/// The city script's steps, then the clips.
pub fn highroad(city: ShotScript, dir: impl Into<PathBuf>) -> ShotScript {
    let dir: PathBuf = dir.into();
    let only = env_list("HIGHROAD_CLIPS");
    let hour = std::env::var("HIGHROAD_HOUR")
        .ok()
        .and_then(|s| s.parse::<f32>().ok())
        .unwrap_or(1500.0)
        / 100.0;
    let mut steps = vec![
        // The city's models load and its pieces build (nothing is drawn meanwhile: a frame
        // of the whole city costs many seconds without a graphics card).
        Step::Do(Box::new(|world, _| world.insert_resource(RenderPaused))),
        Step::Wait(40),
        Step::Do(Box::new(move |world, editor| {
            crate::shots_kit::hold_hour(world, hour);
            editor.game_view = true;
            editor.bare = true;
            if let Some(mut c) = world.get_mut::<Camera>(editor.camera) {
                c.projection = Projection::Perspective {
                    fov_y_deg: 62.0,
                    near: 0.2,
                };
                c.exposure = Exposure::Auto {
                    min_ev100: -3.0,
                    max_ev100: 18.0,
                    speed: 4.0,
                    compensation: 0.0,
                };
            }
            // The world runs: a fixed step a frame, whatever a frame costs to draw.
            let mut time = world.resource_mut::<Time>();
            time.set_source(engine::core::time::TimeSource::Manual { step_secs: DT });
            time.resume();
            world.resource_mut::<FixedTime>().set_hz(60.0);
            // The houses get their bodies now, not one model file a frame.
            crate::town_run::sync_now(world);
        })),
        // (The physics takes the bodies in on its next steps.)
        Step::Wait(40),
        Step::Do(Box::new({
            let dir = dir.clone();
            move |world, _| {
                dump_hulls(world, &dir);
                dump_slice(world, &dir);
            }
        })),
    ];
    for (k, clip) in CLIPS.iter().enumerate() {
        if !only.is_empty() && !only.iter().any(|n| n == clip.name) {
            continue;
        }
        // (On each of the pieces `HIGHROAD_TRY` lists.)
        let tries: Vec<Option<usize>> = env_list("HIGHROAD_TRY")
            .iter()
            .map(|n| n.parse().ok())
            .collect();
        for pick in if tries.is_empty() { vec![None] } else { tries } {
            steps.push(Step::Do(Box::new(move |world, _| begin(world, k, pick))));
            let secs = std::env::var("HIGHROAD_SECS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(clip.secs as f64);
            for _ in 0..(secs / DT).round() as u32 + WARM_UP {
                let dir = dir.clone();
                steps.push(Step::Do(Box::new(move |world, editor| {
                    step(world, editor, &dir)
                })));
            }
            // The last picture is read back.
            steps.push(Step::Do(Box::new(|world, _| {
                world.remove_resource::<RenderPaused>();
            })));
            steps.push(Step::Wait(2));
        }
    }
    city.then(steps)
}
