//! Suppers out of doors in the West End: a cook stand by each door and the bench under the
//! front window for NPC AI's street life, and the hero sat down to a family's supper.
//!
//! * **The cook stands.** On a mild, dry evening NPC AI's households cook their supper out of
//!   doors (`engine_npc::street::Cookouts`): one of the house comes out to the cook stand by
//!   the door and stirs the pot, lays a trestle table before the house when it is done, and
//!   the household sits down to it on the benches, eats by spoonfuls, drinks, talks by turns
//!   and drinks the health. The West End had no cook stands, so nobody ever did: [`build`]
//!   sets one against the front wall of each cottage between the bench and the door (an iron
//!   firebox on legs with its flue up the wall, the pot of pottage on top, split logs beside),
//!   all but the potter's, whose yard holds the wheel and the drying plank. The firebox glows
//!   while the pot is on.
//! * **The benches.** The bench under each front window is the house's street bench for NPC
//!   AI too: the household sits out on it of a fine evening, the old sit out on it by day.
//! * **The hour.** NPC AI's suppers start from half past five and run by the sim's minutes;
//!   the West End sups at home from six and the game's clock runs thirty times as fast, so the
//!   stands are lit from [`START_H`] and the pot and the meal take [`COOK_S`] and
//!   [`SUPPER_S`] (twenty minutes and three quarters of an hour of the game's day).
//! * **The hero.** At a supper under way with a place free, "Sit down to supper with Garr":
//!   the hero sits on the bench at the free place (the dining module's sitting, at the
//!   household's table), the head of the table bids them welcome, and a bowl of the
//!   household's pottage and a tankard are set before them ("Eat the pottage", "Drink your
//!   ale"). A companion following takes the place across if none of the household has it.
//!   When the household gets up from the table, so does the hero.
//!
//! The supper set out before the door in the long evenings, as the harvesters sit to their
//! meal in the open in Bruegel's *The Harvesters* (1565).

use engine::core::registry::call_api;
use engine::prelude::*;
use engine::world::interact::{Interact, Interactable};
use engine::world::{GameClock, LineKind, SpokenLine, SpotKind, StoryEvent, UseSpot};
use engine_npc::street::{
    Cookouts, Meal, Piece, PieceKind, PlanPiece, Stage, Street, Supper, TABLE_DEPTH_M, TABLE_H,
    TABLE_LEN_M,
};
use serde_json::json;
use showcase::furniture::Kind;

use crate::builder::{Builder, FurnitureLook, flame, timber};
use crate::flow::hero;
use crate::stage::{Site, prop};
use crate::village::{HOUSES, House, LANE};

/// A cook stand's half width and half depth, its height to the pot's rim, and how far it
/// stands out from the front wall (m).
const STAND_HALF: [f64; 2] = [0.32, 0.24];
const STAND_TALL: f64 = 0.9;
const STAND_OFF_M: f64 = 0.03;
/// The cottages' wall thickness, and the bench under the front window: its middle along the
/// front (a share of the half width), its half length and half depth, how far out from the
/// wall it stands and its seat's height (village.rs).
const WALL_M: f64 = 0.45;
const BENCH_X: f64 = -0.45;
const BENCH_HALF: [f64; 2] = [0.7, 0.19];
const BENCH_IN_M: f64 = 0.12;
const BENCH_TALL: f64 = 0.45;
/// Half the width of the path from each door to the lane (village.rs lays them 1.2 m wide).
const PATH_HALF_M: f64 = 0.6;
/// The cottages without a cook stand: the potter's yard is the wheel's and the drying plank's.
const NO_STAND: [&str; 1] = ["tull"];
/// The stands are lit from this hour; the pot and the meal take this long (s of the sim: the
/// game's day runs thirty times as fast).
pub const START_H: f64 = 18.0;
pub const COOK_S: f64 = 40.0;
pub const SUPPER_S: f64 = 90.0;
/// A cook stand's fire while the pot is on: its light (lm, m).
const FIRE_LM: f32 = 240.0;
const FIRE_RANGE_M: f32 = 4.0;
/// A free place at a supper is offered from this near (m, the use point's reach), until this
/// long before the meal is over (s of the sim). The places at a table.
const OFFER_M: f64 = 2.2;
const REACH_M: f32 = 2.6;
const LATE_S: f64 = 15.0;
const PLACES: usize = 4;
/// Whose the places made at a supper table for the hero and a companion are (nobody of the
/// town's).
const GUEST_OWNER: &str = "rpg.supper_guest";
/// What the household sets before the hero (items.json).
pub const POTTAGE: &str = "pottage";
const PROMPT: &str = "Sit down to supper";
/// The head of the table's welcome, and goodbye to one who ate.
const WELCOME: [&str; 4] = [
    "Sit yourself down, there's plenty in the pot.",
    "Room for one more. Pass the bowl along.",
    "Pull up a bench. It's only pottage, but it's hot.",
    "You'll eat with us? Good. Mind, it's hot.",
];
const GOODBYE: &str = "Come by again, any fair evening.";

/// The glow of a cook stand's fire (its embers and its light), shown while the pot is on.
#[derive(Component, Debug, Clone)]
struct StandFire {
    home: String,
}

/// A free place at a supper under way: the household, the place, where one sits and the way
/// it faces, and the head of the table.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub home: String,
    pub k: usize,
    pub at: DVec3,
    pub face: DVec3,
    pub host: Entity,
}

/// The hero sat down to a household's supper.
#[derive(Resource, Debug, Clone)]
pub struct Guest {
    pub home: String,
    pub host: Entity,
    /// The table's middle on the ground.
    pub at: DVec3,
    /// The place made for the hero, the one across for a companion, and the table's outline
    /// for the dining module (not drawn: the household's own table is).
    spot: Entity,
    across: Option<Entity>,
    table: Entity,
    /// The companion sat across, once it is.
    with: Option<Entity>,
    /// Sat this long (s); the bowl emptied.
    pub t: f32,
    pub ate: bool,
}

/// The hero's suppers out of doors, and what they left on tables still laid.
#[derive(Resource, Debug, Default, Clone)]
pub struct Suppers {
    pub sat: u32,
    pub ate: u32,
    left: Vec<(String, Entity)>,
}

/// The use point for a place at a supper (one, moved to the place offered).
#[derive(Component, Debug, Clone, Default)]
struct Aim {
    home: Option<String>,
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn feet(world: &World, h: Entity) -> Option<DVec3> {
    world
        .get::<Transform>(h)
        .map(|t| t.translation - DVec3::Y * 0.95)
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

/// What they are called to their face: the first name.
fn first_name(world: &World, e: Entity) -> String {
    let n = name_of(world, e);
    n.split_whitespace().next().unwrap_or("them").to_string()
}

fn says(world: &mut World, who: Entity, h: Entity, line: &str) {
    let name = name_of(world, who);
    world.write_message(SpokenLine {
        kind: LineKind::Bark,
        to: Some(h),
        ..SpokenLine::new(who, name, line)
    });
}

/// A point `x` along a frame turned `yaw` degrees and `z` out before its middle `o`.
fn turned(o: DVec3, yaw: f32, x: f64, z: f64) -> DVec3 {
    o + (Quat::from_rotation_y(yaw.to_radians()) * Vec3::new(x as f32, 0.0, z as f32)).as_dvec3()
}

/// A cottage's own frame in the world: its middle on the ground and its turn (degrees; +Z its
/// front, toward the lane).
fn frame(site: &Site, h: &House) -> (DVec3, f32) {
    let o = h.point(0.0, 0.0, 0.0);
    let z = h.point(0.0, 0.0, 1.0) - o;
    (site.at(o), (z.x as f32).atan2(z.z as f32).to_degrees())
}

/// The door's middle along a cottage's front (its own frame).
pub fn door_x(h: &House) -> f64 {
    let o = h.point(0.0, 0.0, 0.0);
    let x = h.point(1.0, 0.0, 0.0) - o;
    (h.doorstep() - o).dot(x)
}

/// Where a cottage's cook stand stands along its front (its own frame): halfway between the
/// bench's end and the path to the door.
pub fn stand_x(h: &House) -> f64 {
    let (hx, _) = h.half();
    let bench_end = BENCH_X * hx + BENCH_HALF[0];
    (bench_end + door_x(h) - PATH_HALF_M) * 0.5
}

/// The West End's street furniture for NPC AI: each cottage's bench, and a cook stand by each
/// door but the potter's (drawn here: NPC AI draws the supper tables); NPC AI's suppers timed
/// to the West End's evening.
pub fn build(world: &mut World) {
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    if let Some(mut c) = world.get_resource_mut::<Cookouts>() {
        c.start_h.get_or_insert(START_H);
        c.cook_s.get_or_insert(COOK_S);
        c.supper_s.get_or_insert(SUPPER_S);
    }
    let mut pieces = Vec::new();
    let mut queue = bevy_ecs::world::CommandQueue::default();
    {
        let mut commands = Commands::new(&mut queue, world);
        for h in &HOUSES {
            let (o, yaw) = frame(&site, h);
            let (hx, hz) = h.half();
            let room = h.room();
            let bench = turned(
                o,
                yaw,
                BENCH_X * hx,
                hz + WALL_M + BENCH_IN_M + BENCH_HALF[1],
            );
            pieces.push(Piece::new(
                &PlanPiece {
                    kind: PieceKind::Bench,
                    at: bench,
                    yaw: yaw.to_radians(),
                    half: DVec2::from(BENCH_HALF),
                    tall: BENCH_TALL,
                },
                Some(room.clone()),
            ));
            if NO_STAND.contains(&h.id) {
                continue;
            }
            let at = turned(
                o,
                yaw,
                stand_x(h),
                hz + WALL_M + STAND_OFF_M + STAND_HALF[1],
            );
            stand(
                &mut Builder {
                    c: &mut commands,
                    o: at,
                    yaw,
                },
                &room,
            );
            pieces.push(Piece::new(
                &PlanPiece {
                    kind: PieceKind::CookStand,
                    at,
                    yaw: yaw.to_radians(),
                    half: DVec2::from(STAND_HALF),
                    tall: STAND_TALL,
                },
                Some(room),
            ));
        }
    }
    queue.apply(world);
    let Some(mut street) = world.get_resource_mut::<Street>() else {
        tracing::warn!("suppers: no street to set the benches and cook stands in");
        return;
    };
    for p in pieces {
        if !street
            .pieces
            .iter()
            .any(|q| q.kind == p.kind && q.home == p.home)
        {
            street.add(p);
        }
    }
}

/// A cook stand in its own frame (its middle on the ground, +Z out toward the cook): an iron
/// firebox on four legs with its door toward the cook, the flue up the wall behind, the pot of
/// pottage and its ladle on the top plate, split logs stacked beside toward the bench.
fn stand(b: &mut Builder, home: &str) {
    let iron = || {
        StandardMaterial::hex(0x2a2826)
            .with_roughness(0.55)
            .with_metallic(0.7)
    };
    let [hx, hz] = STAND_HALF;
    let name = |what: &str| format!("{home} cook stand {what}");
    // In the way as a whole (a box nothing draws), drawn piece by piece.
    let solid = b.bx(&name("solid"), [-hx, 0.0, -hz], [hx, 0.7, hz], iron());
    b.c.entity(solid).remove::<MeshRenderer>();
    for (sx, sz) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let (x, z) = (sx * (hx - 0.04), sz * (hz - 0.04));
        b.deco(
            &name("leg"),
            [x - 0.02, 0.0, z - 0.02],
            [x + 0.02, 0.42, z + 0.02],
            iron(),
        );
    }
    b.deco(
        &name("firebox"),
        [-hx + 0.02, 0.4, -hz + 0.02],
        [hx - 0.02, 0.68, hz - 0.02],
        iron(),
    );
    b.deco(&name("plate"), [-hx, 0.68, -hz], [hx, 0.7, hz], iron());
    // The fire door, dark, and the embers through it while the pot is on.
    let front = hz - 0.02;
    b.deco(
        &name("fire door"),
        [-0.12, 0.45, front],
        [0.12, 0.62, front + 0.006],
        StandardMaterial::hex(0x0e0c0b).with_roughness(0.9),
    );
    let embers = b.p(0.0, 0.51, front + 0.008);
    let mut ember = MeshRenderer::new(
        Shape::Cuboid {
            size: [0.2, 0.1, 0.004],
        },
        StandardMaterial::hex(0xff7a2a).with_emissive([1.0, 0.42, 0.12], 8.0),
    );
    ember.visible = false;
    b.c.spawn((
        Name::new(name("embers")),
        Transform::from_translation(embers).with_rotation(b.turn()),
        ember,
        StandFire {
            home: home.to_string(),
        },
    ));
    // The flue from the firebox's back up the wall, capped.
    let pipe = b.p(0.18, 1.12, -hz + 0.07);
    prop(
        b.c,
        &name("flue"),
        Transform::from_translation(pipe),
        Shape::Cylinder {
            radius: 0.05,
            height: 0.88,
            segments: 12,
        },
        iron(),
    );
    let cap = b.p(0.18, 1.58, -hz + 0.07);
    prop(
        b.c,
        &name("flue cap"),
        Transform::from_translation(cap),
        Shape::Cylinder {
            radius: 0.075,
            height: 0.04,
            segments: 12,
        },
        iron(),
    );
    // The pot toward the cook (where the animation's hands stir), the pottage in it, the
    // ladle leant in it.
    let pot = b.p(0.0, 0.8, 0.06);
    prop(
        b.c,
        &name("pot"),
        Transform::from_translation(pot),
        Shape::Cylinder {
            radius: 0.16,
            height: 0.2,
            segments: 18,
        },
        iron(),
    );
    let stew = b.p(0.0, 0.885, 0.06);
    prop(
        b.c,
        &name("pottage"),
        Transform::from_translation(stew),
        Shape::Cylinder {
            radius: 0.145,
            height: 0.012,
            segments: 18,
        },
        StandardMaterial::hex(0x7a5a2e).with_roughness(0.4),
    );
    let ladle = b.p(0.07, 0.95, 0.04);
    prop(
        b.c,
        &name("ladle"),
        Transform::from_translation(ladle).with_rotation(b.turn() * Quat::from_rotation_z(-0.5)),
        Shape::Cylinder {
            radius: 0.011,
            height: 0.36,
            segments: 8,
        },
        timber(),
    );
    // Split logs stacked on the ground beside it, toward the bench.
    let lying = b.turn() * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    for (k, (x, y)) in [(-0.5, 0.06), (-0.63, 0.06), (-0.565, 0.165)]
        .into_iter()
        .enumerate()
    {
        let p = b.p(x, y, 0.0);
        prop(
            b.c,
            &name(&format!("log {}", k + 1)),
            Transform::from_translation(p).with_rotation(lying),
            Shape::Cylinder {
                radius: 0.06,
                height: 0.42,
                segments: 10,
            },
            timber(),
        );
    }
    // The fire's light through the door, out while the pot is off.
    let at = b.p(0.0, 0.5, hz + 0.25);
    let (flicker, radius) = flame(&name("fire"), at);
    let mut e = b.c.spawn((
        Name::new(name("fire")),
        Transform::from_translation(at),
        PointLight {
            color: [1.0, 0.55, 0.25],
            intensity_lm: 0.0,
            range: FIRE_RANGE_M,
            radius,
        },
        StandFire {
            home: home.to_string(),
        },
    ));
    if let Some(f) = flicker {
        e.insert(f);
    }
}

/// The cook stands' fires shown while their household's pot is on (`Update`).
fn glow(world: &mut World) {
    let cooking: Vec<String> = world
        .get_resource::<Cookouts>()
        .map(|c| {
            c.jobs
                .iter()
                .filter(|j| matches!(j.stage, Stage::Cooking { .. }))
                .map(|j| j.home.clone())
                .collect()
        })
        .unwrap_or_default();
    let mut q = world.query::<(
        &StandFire,
        Option<&mut MeshRenderer>,
        Option<&mut PointLight>,
    )>();
    for (f, r, l) in q.iter_mut(world) {
        let on = cooking.contains(&f.home);
        if let Some(mut r) = r
            && r.visible != on
        {
            r.visible = on;
        }
        let lm = if on { FIRE_LM } else { 0.0 };
        if let Some(mut l) = l
            && (l.intensity_lm - lm).abs() > 0.5
        {
            l.intensity_lm = lm;
        }
    }
}

/// The first free place at a supper (none of the household has it): its number, where one
/// sits and the way it faces.
pub fn free_place(s: &Supper) -> Option<(usize, DVec3, DVec3)> {
    (0..PLACES)
        .map(|k| {
            let (at, face) = Supper::place(s.table, s.along, s.out, k);
            (k, at, face)
        })
        .find(|(_, at, _)| s.diners.iter().all(|d| flat(d.at, *at) > 0.2))
}

/// `home`'s supper, if it is under way with a place free a while yet.
pub fn laid(world: &World, home: &str) -> Option<Offer> {
    let now = world.get_resource::<Time>()?.elapsed_secs_f64();
    let s = world
        .get_resource::<Cookouts>()?
        .suppers
        .iter()
        .find(|s| s.home == home)?;
    let Meal::Eating { until, .. } = s.meal else {
        return None;
    };
    let host = s.diners.first()?.who;
    let (k, at, face) = free_place(s)?;
    (until - now > LATE_S).then(|| Offer {
        home: home.to_string(),
        k,
        at,
        face,
        host,
    })
}

/// Whether `home`'s supper is being eaten.
fn eating(world: &World, home: &str) -> bool {
    world.get_resource::<Cookouts>().is_some_and(|c| {
        c.suppers
            .iter()
            .any(|s| s.home == home && matches!(s.meal, Meal::Eating { .. }))
    })
}

fn busy(world: &World, h: Entity) -> bool {
    world.get::<crate::dining::Seated>(h).is_some()
        || crate::beds::abed(world, h)
        || crate::woodcut::at_it(world)
        || crate::wells::at_it(world)
        || crate::stocks::at_it(world)
        || crate::street::at_it(world)
        || crate::dancing::at_it(world)
        || crate::chapel::at_it(world)
        || crate::wedding::at_it(world)
        || crate::firepit::at_it(world)
        || crate::bodies::carrying(world).is_some()
        || crate::drag::dragging(world).is_some()
        || crate::escort::escorting(world).is_some()
        || crate::tend::tending(world).is_some()
        || crate::threaten::menacing(world).is_some()
        || crate::reactions::holding(world)
        || crate::rest::fight_on(world)
        || world.get::<crate::riding::Mounted>(h).is_some()
}

/// The free place at a supper under way nearest the hero, within reach, if any.
pub fn offer(world: &World, h: Entity) -> Option<Offer> {
    if world.contains_resource::<Guest>() || busy(world, h) {
        return None;
    }
    let me = feet(world, h)?;
    let homes: Vec<String> = world
        .get_resource::<Cookouts>()?
        .suppers
        .iter()
        .map(|s| s.home.clone())
        .collect();
    homes
        .iter()
        .filter_map(|home| laid(world, home))
        .map(|o| (flat(me, o.at), o))
        .filter(|(d, _)| *d <= OFFER_M)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, o)| o)
}

/// A place to sit at a supper table for the dining module (a bench place, facing the table).
fn place_spot(world: &mut World, home: &str, at: DVec3, face: DVec3) -> Entity {
    let f = face.as_vec3();
    let t =
        Transform::from_translation(at).with_rotation(Quat::from_rotation_y((-f.x).atan2(-f.z)));
    world
        .spawn((
            Name::new(format!("{home} supper place")),
            t,
            GlobalTransform::from(t),
            UseSpot {
                kind: SpotKind::Chair,
                owner: GUEST_OWNER.into(),
                hours: [0.0, 0.0],
                action: "sit".into(),
                room: LANE.into(),
            },
        ))
        .id()
}

/// The hero sits down to `home`'s supper at its free place (the dining module seats them at
/// the household's table), bidden welcome by the head of the table and given a bowl of
/// pottage and a tankard; a companion following takes the place across if it is free. False
/// if they can't.
pub fn sit_down(world: &mut World, h: Entity, home: &str) -> bool {
    if world.contains_resource::<Guest>() || busy(world, h) {
        return false;
    }
    let Some(o) = laid(world, home) else {
        return false;
    };
    let Some(s) = world
        .get_resource::<Cookouts>()
        .and_then(|c| c.suppers.iter().find(|s| s.home == home).cloned())
    else {
        return false;
    };
    // The table's outline for the dining module, where the household's is drawn.
    let yaw = (s.out.x as f32).atan2(s.out.z as f32);
    let t = Transform::from_translation(s.table + DVec3::Y * (TABLE_H * 0.5))
        .with_rotation(Quat::from_rotation_y(yaw));
    let table = world
        .spawn((
            Name::new(format!("{home} supper table outline")),
            FurnitureLook {
                kind: Kind::Table,
                size: Vec3::new(TABLE_LEN_M as f32, TABLE_H as f32, TABLE_DEPTH_M as f32),
                seed: 0,
            },
            t,
            GlobalTransform::from(t),
        ))
        .id();
    // The place across the table, for a companion, if none of the household has it.
    let (at2, face2) = Supper::place(s.table, s.along, s.out, o.k ^ 1);
    let across = s
        .diners
        .iter()
        .all(|d| flat(d.at, at2) > 0.2)
        .then(|| place_spot(world, home, at2, face2));
    let spot = place_spot(world, home, o.at, o.face);
    if !crate::dining::sit(world, h, spot) {
        for e in [Some(spot), across, Some(table)].into_iter().flatten() {
            world.despawn(e);
        }
        return false;
    }
    let _ = call_api(
        world,
        "rpg.give",
        json!({"item": POTTAGE, "count": 1, "who": h.to_bits()}),
    );
    crate::dining::serve(world, h, POTTAGE, crate::dining::SIPS);
    let day = world.get_resource::<GameClock>().map_or(0, |c| c.day());
    let line = WELCOME[(day as usize + home.len()) % WELCOME.len()];
    says(world, o.host, h, line);
    world.write_message(StoryEvent {
        kind: "supper_guest".into(),
        actor: Some(h),
        target: Some(o.host),
        item: "supper".into(),
        place: home.into(),
        ..Default::default()
    });
    if let Some(mut x) = world.get_resource_mut::<Suppers>() {
        x.sat += 1;
    }
    world.insert_resource(Guest {
        home: home.to_string(),
        host: o.host,
        at: s.table,
        spot,
        across,
        table,
        with: None,
        t: 0.0,
        ate: false,
    });
    true
}

/// What the hero left on tables now cleared away with them (`Update`).
fn clear_left(world: &mut World) {
    let Some(left) = world.get_resource::<Suppers>().map(|s| s.left.clone()) else {
        return;
    };
    if left.is_empty() {
        return;
    }
    let laid: Vec<String> = world
        .get_resource::<Cookouts>()
        .map(|c| c.suppers.iter().map(|s| s.home.clone()).collect())
        .unwrap_or_default();
    let mut keep = Vec::new();
    for (home, e) in left {
        if world.get_entity(e).is_err() {
            continue;
        }
        if laid.contains(&home) {
            keep.push((home, e));
        } else {
            world.despawn(e);
        }
    }
    if let Some(mut s) = world.get_resource_mut::<Suppers>() {
        s.left = keep;
    }
}

/// The hero at a supper: the companion's bowl once it sits across, the bowl noted when
/// emptied, up from the table when the household gets up, and the places made for them taken
/// away once they are on their feet (`Update`).
fn at_table(world: &mut World) {
    clear_left(world);
    let Some(mut g) = world.get_resource::<Guest>().cloned() else {
        return;
    };
    g.t += world.resource::<Time>().delta_secs();
    let h = hero(world);
    let seat = h.and_then(|h| world.get::<crate::dining::Seated>(h).cloned());
    let on = eating(world, &g.home);
    if let (Some(h), Some(s)) = (h, seat)
        && s.spot == g.spot
    {
        if s.up.is_none() && !on {
            crate::dining::get_up(world, h);
        }
        if !g.ate
            && world
                .get::<crate::dining::Place>(h)
                .is_some_and(|p| !p.full && !p.bowl.is_empty())
        {
            g.ate = true;
            if let Some(mut x) = world.get_resource_mut::<Suppers>() {
                x.ate += 1;
            }
        }
        if let (Some(c), Some(a)) = (s.with, g.across)
            && world
                .get::<crate::dining::Seated>(c)
                .is_some_and(|cs| cs.spot == a)
        {
            g.with = Some(c);
            if world.get::<crate::dining::Place>(c).is_none() {
                crate::dining::serve(world, c, "", crate::dining::SIPS);
            }
        }
        world.insert_resource(g);
        return;
    }
    // On their feet (a companion still getting up from across is waited for).
    let across_held = g.across.is_some_and(|a| {
        world
            .query::<&crate::dining::Seated>()
            .iter(world)
            .any(|s| s.spot == a)
    });
    if across_held {
        world.insert_resource(g);
        return;
    }
    // What they left on the table goes with the household's things.
    let theirs: Vec<Entity> = world
        .query::<(Entity, &crate::dining::MealProp, &Transform)>()
        .iter(world)
        .filter(|(_, m, t)| {
            (Some(m.of) == h || Some(m.of) == g.with) && flat(t.translation, g.at) < 2.0
        })
        .map(|(e, _, _)| e)
        .collect();
    if on {
        if let Some(mut x) = world.get_resource_mut::<Suppers>() {
            x.left
                .extend(theirs.into_iter().map(|e| (g.home.clone(), e)));
        }
        if g.ate
            && let Some(h) = h
        {
            says(world, g.host, h, GOODBYE);
        }
    } else {
        for e in theirs {
            world.despawn(e);
        }
    }
    for e in [Some(g.spot), g.across, Some(g.table)]
        .into_iter()
        .flatten()
    {
        if world.get_entity(e).is_ok() {
            world.despawn(e);
        }
    }
    world.remove_resource::<Guest>();
}

/// "Sit down to supper with …" over the free place at a supper under way near the hero
/// (`Update`).
fn prompts(world: &mut World) {
    let offer = hero(world).and_then(|h| offer(world, h));
    let verb = offer
        .as_ref()
        .map(|o| format!("{PROMPT} with {}", first_name(world, o.host)));
    let found = world
        .query_filtered::<Entity, With<Aim>>()
        .iter(world)
        .next();
    let e = match (found, &offer) {
        (Some(e), _) => e,
        (None, Some(_)) => world
            .spawn((
                Name::new("supper place"),
                Transform::IDENTITY,
                GlobalTransform::IDENTITY,
                Aim::default(),
                Interactable {
                    enabled: false,
                    ..Interactable::new(PROMPT).reach(REACH_M)
                },
            ))
            .id(),
        (None, None) => return,
    };
    if let Some(o) = &offer {
        let t = Transform::from_translation(o.at + DVec3::Y * 0.6);
        world.entity_mut(e).insert((t, GlobalTransform::from(t)));
    }
    let home = offer.map(|o| o.home);
    if let Some(mut a) = world.get_mut::<Aim>(e)
        && a.home != home
    {
        a.home = home.clone();
    }
    if let Some(mut i) = world.get_mut::<Interactable>(e) {
        if i.enabled != home.is_some() {
            i.enabled = home.is_some();
        }
        if let Some(v) = verb
            && i.verb != v
        {
            i.verb = v;
        }
    }
}

/// The use key at a supper table (`Update`).
fn use_aim(mut commands: Commands, mut used: MessageReader<Interact>, aims: Query<&Aim>) {
    for u in used.read() {
        let Ok(a) = aims.get(u.target) else { continue };
        let Some(home) = a.home.clone() else { continue };
        let actor = u.actor;
        commands.queue(move |world: &mut World| {
            if hero(world) == Some(actor) && !sit_down(world, actor, &home) {
                tracing::debug!("suppers: no place at {home}'s table");
            }
        });
    }
}

/// The stands, the cooking, the suppers out and the hero at one, for the tour's log.
pub fn summary(world: &World) -> String {
    let count = |kind: PieceKind| {
        world
            .get_resource::<Street>()
            .map_or(0, |s| s.pieces.iter().filter(|p| p.kind == kind).count())
    };
    let (stands, benches) = (count(PieceKind::CookStand), count(PieceKind::Bench));
    let c = world.get_resource::<Cookouts>();
    let tuned = c.map(|c| (c.start_h, c.cook_s, c.supper_s, c.cook_in_100));
    let cooking: Vec<String> = c.map_or(Vec::new(), |c| {
        c.jobs
            .iter()
            .map(|j| {
                let stage = match j.stage {
                    Stage::Going { .. } => "going",
                    Stage::Cooking { .. } => "cooking",
                };
                format!("{} {stage}", j.home)
            })
            .collect()
    });
    let suppers: Vec<String> = c.map_or(Vec::new(), |c| {
        c.suppers
            .iter()
            .map(|s| {
                let meal = match s.meal {
                    Meal::Gathering { .. } => "gathering",
                    Meal::Eating { .. } => "eating",
                };
                format!("{} {meal} x{}", s.home, s.diners.len())
            })
            .collect()
    });
    let feels = world
        .get_resource::<engine_npc::cold::Cold>()
        .and_then(|c| c.feels);
    let guest = world
        .get_resource::<Guest>()
        .map(|g| (g.home.clone(), g.t, g.ate));
    let s = world.get_resource::<Suppers>().cloned().unwrap_or_default();
    let prompts: Vec<(bool, String)> = world
        .try_query::<(&Aim, &Interactable)>()
        .map(|mut q| {
            q.iter(world)
                .map(|(_, i)| (i.enabled, i.verb.clone()))
                .collect()
        })
        .unwrap_or_default();
    format!(
        "{stands} cook stands, {benches} benches; tuned {tuned:?}, feels {feels:?} C; cooking \
         {cooking:?}; suppers {suppers:?}; hero at supper {guest:?}, sat {} ate {}; prompts \
         {prompts:?}",
        s.sat, s.ate
    )
}

/// The suppers' systems.
pub fn register(app: &mut App) {
    app.init_resource::<Suppers>();
    app.add_systems(Update, (prompts, use_aim, at_table, glow).chain());
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;
    use engine::world::physics::CharacterController;
    use engine_movement::mover::Mover;
    use engine_movement::player::PlayerControlled;
    use engine_npc::chores::Homebody;
    use engine_rpg::{Belongings, RpgRecords};

    const HOME: &str = "westend.holm";

    fn app() -> App {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 20.0,
            });
        app.add_plugins((
            engine::input::InputPlugin,
            engine::world::WorldPlugin,
            engine_rpg::RpgPlugin {
                records: Some(RpgRecords::base()),
            },
        ));
        app.add_message::<StoryEvent>().add_message::<SpokenLine>();
        app.insert_resource(Site::default());
        app.init_resource::<Street>();
        app.init_resource::<Cookouts>();
        app.world.insert_resource(crate::archery::Arms::default());
        crate::dining::register(&mut app);
        register(&mut app);
        build(&mut app.world);
        app
    }

    /// Every cottage has its bench for NPC AI, and all but the potter's a cook stand by the
    /// door, clear of the bench and the path; NPC AI's suppers timed to the West End.
    #[test]
    fn the_cottages_have_benches_and_cook_stands() {
        let app = app();
        let street = app.world.resource::<Street>();
        let homes = |kind: PieceKind| -> Vec<String> {
            street
                .pieces
                .iter()
                .filter(|p| p.kind == kind)
                .filter_map(|p| p.home.clone())
                .collect()
        };
        assert_eq!(homes(PieceKind::Bench).len(), HOUSES.len());
        let stands = homes(PieceKind::CookStand);
        assert_eq!(stands.len(), HOUSES.len() - NO_STAND.len());
        assert!(!stands.contains(&"westend.tull".to_string()));
        assert!(stands.contains(&HOME.to_string()));
        for h in HOUSES.iter().filter(|h| !NO_STAND.contains(&h.id)) {
            let (hx, _) = h.half();
            let x = stand_x(h);
            assert!(
                x - STAND_HALF[0] > BENCH_X * hx + BENCH_HALF[0],
                "{}: clear of the bench",
                h.id
            );
            assert!(
                x + STAND_HALF[0] < door_x(h) - PATH_HALF_M,
                "{}: clear of the path",
                h.id
            );
        }
        let c = app.world.resource::<Cookouts>();
        assert_eq!(c.start_h, Some(START_H));
        assert_eq!(c.cook_s, Some(COOK_S));
        assert_eq!(c.supper_s, Some(SUPPER_S));
    }

    /// The Holms' supper cooked at their stand and laid by NPC AI's own steps, three of the
    /// household sat down to it; then the hero sits down at the free place, is given a bowl of
    /// pottage, and gets up with the household when the supper is over.
    #[test]
    fn the_hero_sits_down_to_a_familys_supper() {
        let mut app = app();
        let piece = app
            .world
            .resource::<Street>()
            .of(HOME, PieceKind::CookStand)
            .cloned()
            .expect("the Holms' cook stand");
        let mut street = Street::default();
        street.add(piece.clone());
        let mut folk: Vec<Homebody> = [
            ("Garr Holm", 0.0),
            ("Hesse Holm", 1.0),
            ("Edric Holm", -1.0),
        ]
        .iter()
        .enumerate()
        .map(|(n, (name, x))| {
            let pos = piece.local(*x, 1.4);
            let who = app
                .world
                .spawn((Name::new(*name), Transform::from_translation(pos)))
                .id();
            Homebody {
                who,
                id: format!("p{n}"),
                pos,
                home: HOME.into(),
                homemaker: n == 0,
                child: false,
                free: true,
                calm: true,
            }
        })
        .collect();
        // (Its other fields are NPC AI's own.)
        let mut c = Cookouts::default();
        c.cook_in_100 = Some(100);
        c.start_h = Some(17.4);
        c.cook_s = Some(10.0);
        c.supper_s = Some(300.0);
        let mut ev = Vec::new();
        let dt = 1.0 / 30.0;
        for k in 0..(30 * 120) {
            let now = k as f64 * dt;
            c.tend(
                &folk,
                &street,
                1,
                17.398 + now / 3600.0,
                true,
                now,
                &mut |_| true,
                &mut ev,
            );
            for f in &mut folk {
                let to = c
                    .supper_of(f.who)
                    .and_then(|s| s.diner(f.who))
                    .map(|d| d.at)
                    .or(c.of(f.who).map(|j| j.at));
                if let Some(to) = to {
                    f.pos += (to - f.pos).clamp_length_max(1.4 * dt);
                }
            }
            if c.suppers
                .first()
                .is_some_and(|s| matches!(s.meal, Meal::Eating { .. }))
            {
                break;
            }
        }
        let s = c.suppers.first().cloned().expect("the supper laid");
        assert!(matches!(s.meal, Meal::Eating { .. }), "{ev:?}");
        let (_, at, _) = free_place(&s).expect("a place free");
        app.world.insert_resource(c);
        let t = Transform::from_translation(at + s.out * 0.5 + DVec3::Y * 0.95);
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                crate::Hero,
                Belongings::default(),
                CharacterController::default(),
                PlayerControlled::default(),
                Mover::default(),
                t,
                GlobalTransform::from(t),
            ))
            .id();
        app.update();
        let o = offer(&app.world, h).expect("a place offered");
        assert_eq!(o.home, HOME);
        let verb = app
            .world
            .query::<(&Aim, &Interactable)>()
            .iter(&app.world)
            .find(|(_, i)| i.enabled)
            .map(|(_, i)| i.verb.clone());
        assert_eq!(verb.as_deref(), Some("Sit down to supper with Garr"));
        assert!(sit_down(&mut app.world, h, HOME));
        assert!(crate::dining::seated(&app.world, h));
        let seat = app.world.get::<crate::dining::Seated>(h).expect("sat");
        assert!(seat.table.is_some(), "at the household's table");
        assert!(flat(seat.at, at) < 0.01, "on the free place");
        let bag = app.world.get::<Belongings>(h).expect("pack");
        assert_eq!(bag.count(POTTAGE), 1, "given a bowl of pottage");
        let place = app.world.get::<crate::dining::Place>(h).expect("laid");
        assert!(place.full && place.item == POTTAGE);
        assert!(offer(&app.world, h).is_none(), "sat already");
        for _ in 0..10 {
            app.update();
        }
        // The supper over: up with the household, the places made for them taken away.
        app.world.resource_mut::<Cookouts>().suppers.clear();
        for _ in 0..((crate::dining::UP_S * 20.0) as usize + 10) {
            app.update();
        }
        assert!(!app.world.contains_resource::<Guest>(), "up from the table");
        assert!(app.world.get::<crate::dining::Seated>(h).is_none());
        assert!(
            app.world.get::<PlayerControlled>(h).is_some(),
            "the keys back"
        );
        let outlines = app.world.query::<&FurnitureLook>().iter(&app.world).count();
        assert_eq!(outlines, 0, "the table's outline gone");
        assert_eq!(app.world.resource::<Suppers>().sat, 1);
    }
}
