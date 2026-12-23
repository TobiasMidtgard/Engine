//! People move in. Press Play, and the houses built with the Build tool are lived in: families
//! at their doors and in their beds, the smith at the anvil, keepers behind the stalls of the
//! market, the inn full in the evening, children and a dog in the street. Nothing to set up and
//! nothing kept in the scene: Stop puts them away again.
//!
//! What stands in the scene is told to the townsfolk system (`engine_npc::populace`) as a
//! [`TownPlan`]: each building with a door out onto the ground, what it is for, and the way its
//! door faces ([`front_of`]); the market and its stalls; the benches by the doors. Its people
//! then get the building's own room, doors and furniture instead of the bare box the plan
//! describes. A building whose people are written in the game's records keeps to those, and so
//! does a world that has people already.

use std::collections::BTreeMap;

use engine::prelude::*;
use engine::world::{Building, BuildingUse, GameClock, Ground, Portal, Room, SpotKind, UseSpot};
use engine_kit::KitPiece;
use engine_kit::pieces::footing;
use engine_npc::populace::{self, PieceKind, PlanHouse, PlanPiece, PlanStall, PlanYard, TownPlan};
use engine_npc::populace::{Use, room_of};
use engine_npc::trades::{MARKET_DAY, MARKET_ROOM};

use crate::editor::{Editor, Mode};
use crate::kit::CELL;
use crate::scene_ops::InScene;
use crate::town::{self, Placed};

/// Buildings further apart than this are two places, meters.
const APART: f64 = 140.0;
/// The most people of one place: a village's worth, and light on the machine.
const MOST: usize = 70;
/// A floor higher over the ground than this is no house on land (a raft, a tree house).
const OFF_THE_GROUND: f64 = 7.0;

/// On a clock that Play set going for the people: it goes when Play ends.
#[derive(Resource)]
struct OurClock;

/// Peoples what is built when Play begins, and tidies up after it.
pub fn live(world: &mut World, mut played: Local<bool>) {
    let Some(editor) = world.get_resource::<Editor>() else {
        return;
    };
    let plays = editor.mode != Mode::Edit;
    let wanted = editor.build.folk;
    if std::mem::replace(&mut *played, plays) == plays {
        return;
    }
    if !plays {
        if world.remove_resource::<OurClock>().is_some() {
            world.remove_resource::<GameClock>();
            // (The benches and tubs of the street: told anew with the next Play.)
            world.insert_resource(engine_npc::street::Street::default());
        }
        return;
    }
    // (A script's pictures show what the script made.)
    if !wanted || world.contains_resource::<crate::shots::ShotScript>() {
        return;
    }
    let n = move_in(world);
    if n > 0 {
        let t = crate::editor::now(world);
        if let Some(mut editor) = world.get_resource_mut::<Editor>() {
            editor.info(
                t,
                format!("Play: {n} people live here. Stop puts the scene back as it was."),
            );
        }
    }
}

/// The way into a building, in its frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Front {
    /// The foot of its door, and the way out of it.
    pub door: DVec3,
    pub out: DVec3,
    /// How far the house goes back from there, and to the left and right of its door.
    pub deep: f64,
    pub sides: [f64; 2],
    /// How far its outer steps reach.
    pub steps: f64,
}

/// Finds the door that leads out of a building on its ground floor.
pub fn front_of(pieces: &[(KitPiece, Transform)]) -> Option<Front> {
    let cells: Vec<(i32, i32)> = pieces
        .iter()
        .filter(|(p, _)| p.level == 0 && town::is_floor(&p.piece))
        .map(|(_, at)| crate::kit::cell_of(at.translation))
        .collect();
    let steps = pieces
        .iter()
        .find(|(p, _)| p.piece == "door_steps")
        .map(|(p, at)| (at.translation, f64::from(footing::steps_reach(p.size().y))));
    // Doors and arches; or where the front stands open, the middle of a cell.
    let walls: Vec<DVec3> = pieces
        .iter()
        .filter(|(p, _)| p.level == 0 && engine_kit::pieces::walls::is_wall(&p.piece))
        .map(|(_, at)| at.translation.with_y(0.0))
        .collect();
    let open = cells.iter().filter_map(|(i, j)| {
        let edge = DVec3::new(f64::from(*i) + 0.5, 0.0, f64::from(*j) + 1.0) * CELL;
        let shut = cells.contains(&(*i, *j + 1)) || walls.iter().any(|w| w.distance(edge) < 0.5);
        (!shut).then(|| Transform::from_translation(edge))
    });
    let doors = pieces
        .iter()
        .filter(|(p, _)| p.level == 0 && matches!(p.piece.as_str(), "door" | "arch" | "gatehouse"))
        .map(|(_, at)| *at);
    let mut ways: Vec<Transform> = doors.collect();
    if ways.is_empty() {
        ways.extend(open);
    }
    ways.iter()
        .filter_map(|at| {
            let door = at.translation.with_y(0.0);
            let ahead = (at.rotation * Vec3::Z).as_dvec3();
            let inside = |p: DVec3| cells.contains(&crate::kit::cell_of(p));
            // Out is where there is no floor.
            let (a, b) = (door + ahead * CELL * 0.4, door - ahead * CELL * 0.4);
            let out = match (inside(a), inside(b)) {
                (false, true) => ahead,
                (true, false) => -ahead,
                _ => return None,
            };
            let side = DVec3::Y.cross(out);
            let (mut deep, mut sides) = (CELL, [1.0f64; 2]);
            for (i, j) in &cells {
                let mid = DVec3::new(f64::from(*i) + 0.5, 0.0, f64::from(*j) + 0.5) * CELL;
                let to = mid - door;
                deep = deep.max(CELL * 0.5 - to.dot(out));
                sides[0] = sides[0].max(CELL * 0.5 - to.dot(side));
                sides[1] = sides[1].max(CELL * 0.5 + to.dot(side));
            }
            let steps = steps.map_or(0.0, |(at, reach)| {
                if at.with_y(0.0).distance(door) < 2.5 {
                    reach
                } else {
                    0.0
                }
            });
            Some(Front {
                door,
                out,
                deep,
                sides,
                steps,
            })
        })
        // (A door with steps before it is the front one; else the one nearest +z.)
        .max_by(|a, b| {
            let key = |f: &Front| f.steps * 100.0 + f.door.z;
            key(a).total_cmp(&key(b))
        })
}

/// What the building `name` is for, to the townsfolk; `None` for what nobody lives or works in.
fn use_of(what: &BuildingUse, name: &str) -> Option<(Use, &'static str)> {
    let name = name.to_lowercase();
    Some(match what {
        BuildingUse::Home => (Use::Home, ""),
        BuildingUse::Shop => (Use::Shop, ""),
        BuildingUse::Tavern => (Use::Tavern, ""),
        BuildingUse::Shrine => (Use::Temple, ""),
        BuildingUse::Barracks => (Use::Hall, ""),
        BuildingUse::Workshop if name.contains("smith") => (Use::Workshop, "smith"),
        BuildingUse::Workshop if name.contains("mill") => (Use::Workshop, "miller"),
        BuildingUse::Workshop => (Use::Workshop, ""),
        _ => return None,
    })
}

/// A building people will use, and where it stands.
struct House {
    root: Entity,
    place: String,
    plan: PlanHouse,
}

/// The place of the first part of `place` ("brook" of "brook.house_1").
fn town_of(place: &str) -> &str {
    place.split('.').next().unwrap_or(place)
}

/// Peoples every place built in the scene. How many people there are now.
pub fn move_in(world: &mut World) -> usize {
    let mut residents = world.query::<&engine_npc::days::Resident>();
    if residents.iter(world).next().is_some() {
        return 0;
    }
    let Some(ground) = world.get_resource::<Ground>().cloned() else {
        return 0;
    };
    let height = |p: DVec3| ground.height(p.with_y(p.y + 30.0));
    let written = town::people(world);
    let mut towns: BTreeMap<String, Vec<House>> = BTreeMap::new();
    for (root, place) in town::buildings(world) {
        let Some(b) = world.get::<Building>(root).cloned() else {
            continue;
        };
        let known = |p: &town::Person| p.home == place || p.work == place;
        if !b.household.is_empty() || written.iter().any(known) {
            continue;
        }
        let Some((use_, trade)) = use_of(&b.use_, &b.name) else {
            continue;
        };
        let at = *world.get::<Transform>(root).unwrap_or(&Transform::IDENTITY);
        let placed = town::pieces(world, Some(root));
        let Some(front) = front_of(&kit_pieces(world, &placed)) else {
            continue;
        };
        let turn = at.rotation.as_dquat();
        let out = turn * front.out;
        // (Its foot is where one steps onto the ground: past the steps, if there are any.)
        let foot = at.translation + turn * front.door + out * front.steps;
        let Some(y) = height(foot + out) else {
            continue;
        };
        if (at.translation.y - y).abs() > OFF_THE_GROUND {
            continue;
        }
        let deep = front.deep + front.steps;
        let half = DVec2::new(front.sides[0].min(front.sides[1]).max(1.5), deep * 0.5);
        let list = towns.entry(town_of(&place).to_string()).or_default();
        list.push(House {
            root,
            plan: PlanHouse {
                id: format!("h{}", list.len()),
                use_,
                floor: (foot - out * half.y).with_y(y),
                half,
                yaw: out.x.atan2(out.z) as f32,
                trade: trade.into(),
            },
            place,
        });
    }
    // Houses out of ready-made parts are one piece each: people go in at their doors, and
    // what is behind those is the plan's own room.
    let mut made = world
        .query_filtered::<(Entity, &KitPiece, &Transform), (With<InScene>, Without<ChildOf>)>();
    for (root, piece, at) in made.iter(world) {
        if piece.piece != "house" {
            continue;
        }
        let list = towns.entry("quarter".into()).or_default();
        list.extend(behind_its_door(root, piece, at, list.len(), &height));
    }
    let mut n = 0;
    for (town, houses) in towns {
        for (k, houses) in places(houses).into_iter().enumerate() {
            let town = if k == 0 {
                town.clone()
            } else {
                format!("{town}{}", k + 1)
            };
            n += people(world, &town, houses, &height);
        }
    }
    if n > 0 && !world.contains_resource::<GameClock>() {
        let hour = world
            .get_resource::<engine_weather::Sky>()
            .map_or(9.0, |s| f64::from(s.hour));
        world.insert_resource(GameClock::at(MARKET_DAY.into(), hour));
        world.insert_resource(OurClock);
    }
    n
}

fn kit_pieces(world: &World, placed: &[Placed]) -> Vec<(KitPiece, Transform)> {
    placed
        .iter()
        .filter_map(|p| Some((world.get::<KitPiece>(p.entity)?.clone(), p.local)))
        .collect()
}

/// Houses within a walk of one another, place by place.
fn places(mut left: Vec<House>) -> Vec<Vec<House>> {
    let mut out = Vec::new();
    while !left.is_empty() {
        let mut place = vec![left.remove(0)];
        let mut k = 0;
        while k < place.len() {
            let here = place[k].plan.floor;
            let (near, far) = left
                .into_iter()
                .partition(|h| h.plan.floor.distance(here) < APART);
            place.extend(near);
            left = far;
            k += 1;
        }
        out.push(place);
    }
    out
}

/// A house out of ready-made parts as one that people use: a shop where it has a shop front,
/// a tavern now and then, else a home. `None` where its door is not on land.
fn behind_its_door(
    root: Entity,
    piece: &KitPiece,
    at: &Transform,
    n: usize,
    height: &dyn Fn(DVec3) -> Option<f64>,
) -> Option<House> {
    let size = piece.size();
    let plan = engine_kit::house::plan(piece, &engine_kit::house::traits(&piece.look));
    let to_the_street = |p: &&engine_kit::house::plan::Placed| {
        p.part == "door" && p.of.is_some_and(|o| (o.side, o.floor) == (0, 0))
    };
    let door = plan.parts.iter().find(to_the_street)?;
    let out = (at.rotation * Vec3::Z).as_dvec3();
    let foot = Vec3::new(door.at.x, 0.0, size.z * 0.5);
    let foot = at.translation + (at.rotation * foot).as_dvec3();
    let y = height(foot + out)?;
    if (at.translation.y - y).abs() > OFF_THE_GROUND {
        return None;
    }
    let half = DVec2::new(
        f64::from(size.x * 0.5 - door.at.x.abs()).max(0.9),
        f64::from(size.z) * 0.5,
    );
    let use_ = match plan.parts.iter().any(|p| p.part == "shop") {
        false => Use::Home,
        _ if n % 7 == 3 => Use::Tavern,
        _ => Use::Shop,
    };
    Some(House {
        root,
        place: String::new(),
        plan: PlanHouse {
            id: format!("q{n}"),
            use_,
            floor: (foot - out * half.y).with_y(y),
            half,
            yaw: out.x.atan2(out.z) as f32,
            trade: String::new(),
        },
    })
}

/// Peoples one place.
fn people(
    world: &mut World,
    town: &str,
    houses: Vec<House>,
    height: &dyn Fn(DVec3) -> Option<f64>,
) -> usize {
    if !houses.iter().any(|h| h.plan.use_ == Use::Home) {
        return 0;
    }
    let mid = houses.iter().map(|h| h.plan.floor).sum::<DVec3>() / houses.len() as f64;
    let mut plan = TownPlan {
        town: town.into(),
        seed: houses.len() as u64 * 7 + (mid.x.abs() + mid.z.abs()) as u64,
        most: MOST,
        ..Default::default()
    };
    let stalls = stalls(world, mid);
    let market = market(world, &stalls);
    if let Some((_, yard)) = &market {
        plan.yards.push(yard.clone());
    }
    plan.stalls = stalls.iter().map(|(_, s)| *s).collect();
    plan.pieces = furniture(world, mid);
    plan.houses = houses.iter().map(|h| h.plan.clone()).collect();

    let before: std::collections::HashSet<Entity> = {
        let mut q = world.query::<(Entity, &UseSpot)>();
        q.iter(world).map(|(e, _)| e).collect()
    };
    let made = populace::people_town(world, &plan);

    // The rooms the plan drew stand aside for the buildings' own, under the plan's names.
    // (A house out of parts has none: its place is not named.)
    let roomy = |h: &&House| !h.place.is_empty();
    let mut names: Vec<(Entity, String, String)> = houses
        .iter()
        .filter(roomy)
        .map(|h| (h.root, h.place.clone(), room_of(town, &h.plan)))
        .collect();
    if let Some((Some(root), _)) = &market
        && let Some(room) = world.get::<Room>(*root)
    {
        names.push((*root, room.name.clone(), MARKET_ROOM.into()));
    }
    let mut rooms = world.query::<(Entity, &Room)>();
    let doubles: Vec<Entity> = rooms
        .iter(world)
        .filter(|(e, r)| {
            names
                .iter()
                .any(|(root, _, new)| r.name == *new && e != root)
        })
        .map(|(e, _)| e)
        .collect();
    for e in doubles {
        world.despawn(e);
    }
    for (root, old, new) in &names {
        rename(world, *root, old, new);
    }
    // Their places: at the furniture that is there, on the ground out of doors.
    let mut spots = world.query::<(Entity, &UseSpot, &Transform)>();
    let ours: Vec<(Entity, UseSpot, DVec3)> = spots
        .iter(world)
        .filter(|(e, ..)| !before.contains(e))
        .map(|(e, s, t)| (e, s.clone(), t.translation))
        .collect();
    for h in houses.iter().filter(roomy) {
        furnish(world, h, &room_of(town, &h.plan), &ours);
    }
    for (e, _) in &stalls {
        world.entity_mut(*e).remove::<UseSpot>();
    }
    for (e, s, at) in &ours {
        // (The place has its own lanterns.)
        if s.kind == SpotKind::Other("lamp".into()) {
            world.despawn(*e);
            continue;
        }
        let indoors = matches!(
            s.kind,
            SpotKind::Bed
                | SpotKind::Chair
                | SpotKind::Hearth
                | SpotKind::Workbench
                | SpotKind::Counter
                | SpotKind::Altar
        );
        if !indoors
            && let Some(y) = height(*at)
            && let Some(mut t) = world.get_mut::<Transform>(*e)
        {
            t.translation.y = y;
        }
    }
    for (k, &e) in made.folk.iter().enumerate() {
        // Their bodies are stand-ins until the generated people are here: in the plainest
        // cloth, each their own.
        const CLOTH: [u32; 8] = [
            0x6b5a45, 0x7a6a52, 0x54483a, 0x5c4a3c, 0x4a5560, 0x6e4f3a, 0x59604a, 0x8a7a62,
        ];
        world.entity_mut(e).insert(engine_npc::StandIn {
            color: Some(CLOTH[(k * 5 + plan.seed as usize) % CLOTH.len()]),
            plain: true,
        });
    }
    engine::core::log::info!(
        "{town}: {} people in {} houses, {} stalls, {} places",
        made.folk.len(),
        houses.len(),
        plan.stalls.len(),
        made.spots
    );
    made.folk.len()
}

/// The market stalls within a place, and where each one's keeper stands: behind the counter,
/// looking out over it.
fn stalls(world: &mut World, mid: DVec3) -> Vec<(Entity, PlanStall)> {
    let mut q = world.query::<(Entity, &KitPiece, &GlobalTransform)>();
    q.iter(world)
        .filter(|(_, p, at)| p.piece == "stall" && at.translation().distance(mid) < APART)
        .map(|(e, _, at)| {
            let facing = (at.rotation() * Vec3::Z).with_y(0.0).normalize_or(Vec3::Z);
            // (Between the counter and the poles behind it.)
            let stall = PlanStall {
                at: at.translation() - facing.as_dvec3() * 0.82,
                facing,
            };
            (e, stall)
        })
        .collect()
}

/// The square the stalls stand on: the paved yard that has the most of them (with its
/// building), or else the ground about them.
fn market(world: &mut World, stalls: &[(Entity, PlanStall)]) -> Option<(Option<Entity>, PlanYard)> {
    let mut yards: BTreeMap<Entity, usize> = BTreeMap::new();
    for (e, _) in stalls {
        if let Some(yard) = world.get::<ChildOf>(*e).map(|c| c.parent()) {
            *yards.entry(yard).or_default() += 1;
        }
    }
    let first = stalls.first()?.1.at;
    let yard = |centre: DVec3, half: DVec2, yaw: f32| PlanYard {
        name: MARKET_ROOM.into(),
        centre,
        half,
        yaw,
        crowd: 0,
    };
    let most = yards.into_iter().max_by_key(|(_, n)| *n).map(|(e, _)| e);
    if let Some(root) = most
        && let Some(at) = world.get::<Transform>(root).copied()
    {
        let (mut low, mut high) = (DVec2::MAX, DVec2::MIN);
        for p in town::pieces(world, Some(root)) {
            if p.piece.key == "paving" {
                let c = DVec2::new(p.local.translation.x, p.local.translation.z);
                low = low.min(c - DVec2::splat(CELL * 0.5));
                high = high.max(c + DVec2::splat(CELL * 0.5));
            }
        }
        if low.x < high.x {
            let c = (low + high) * 0.5;
            let centre = at.translation + at.rotation.as_dquat() * DVec3::new(c.x, 0.05, c.y);
            let front = at.rotation * Vec3::Z;
            let yaw = front.x.atan2(front.z);
            return Some((Some(root), yard(centre, (high - low) * 0.5, yaw)));
        }
    }
    Some((None, yard(first, DVec2::splat(7.0), 0.0)))
}

/// The benches, tubs and barrels of the street.
fn furniture(world: &mut World, mid: DVec3) -> Vec<PlanPiece> {
    let mut q = world.query::<(&KitPiece, &GlobalTransform)>();
    q.iter(world)
        .filter(|(p, at)| p.level == 0 && at.translation().distance(mid) < APART)
        .filter_map(|(p, at)| {
            let kind = match p.piece.as_str() {
                "stoop" => PieceKind::Bench,
                "wash_tub" => PieceKind::WashTub,
                "cook_stand" => PieceKind::CookStand,
                "timber_stack" => PieceKind::TimberStack,
                "brazier" => PieceKind::Brazier,
                "rain_barrel" => PieceKind::Other,
                _ => return None,
            };
            let front = at.rotation() * Vec3::Z;
            let size = p.size();
            Some(PlanPiece {
                kind,
                at: at.translation(),
                yaw: front.x.atan2(front.z),
                half: DVec2::new(f64::from(size.x), f64::from(size.z)) * 0.5,
                tall: f64::from(size.y),
            })
        })
        .collect()
}

/// Calls the room `old` of the building `root` by the name its people know, `new`.
fn rename(world: &mut World, root: Entity, old: &str, new: &str) {
    if let Some(mut r) = world.get_mut::<Room>(root) {
        r.name = new.into();
    }
    if let Some(mut b) = world.get_mut::<Building>(root) {
        b.place = new.into();
    }
    let mut portals = world.query::<&mut Portal>();
    for mut p in portals.iter_mut(world) {
        if p.front == old {
            p.front = new.into();
        }
        if p.back == old {
            p.back = new.into();
        }
    }
}

/// How somebody uses a piece of furniture: where they are, from its middle in its own frame,
/// and which way they look.
fn stand(p: &KitPiece) -> (Vec3, f32) {
    let back = p.size().z * 0.5 + 0.35;
    match p.piece.as_str() {
        "bed" | "chair" | "bench" | "throne" => (Vec3::ZERO, 0.0),
        // Behind the counter, looking over it.
        "counter" => (Vec3::Z * -back, 0.0),
        _ => (Vec3::Z * back, std::f32::consts::PI),
    }
}

/// Puts the places the plan gave a house (`ours`) at its own furniture, on its ground floor;
/// those it has no furniture for stand about its rooms.
fn furnish(world: &mut World, h: &House, room: &str, ours: &[(Entity, UseSpot, DVec3)]) {
    let frame = *world
        .get::<Transform>(h.root)
        .unwrap_or(&Transform::IDENTITY);
    let f = (frame.translation, frame.rotation.as_dquat());
    let placed = town::pieces(world, Some(h.root));
    let mut free: Vec<(SpotKind, Transform)> = Vec::new();
    for p in &placed {
        let Some(spot) = world.get::<UseSpot>(p.entity).cloned() else {
            continue;
        };
        world.entity_mut(p.entity).remove::<UseSpot>();
        let Some(piece) = world.get::<KitPiece>(p.entity) else {
            continue;
        };
        if p.level() == 0 {
            let (off, turn) = stand(piece);
            let at = Transform {
                translation: p.local.translation + (p.local.rotation * off).as_dvec3(),
                rotation: p.local.rotation * Quat::from_rotation_y(turn),
                ..Default::default()
            };
            free.push((spot.kind, town::to_world(f, at)));
        }
    }
    let cells: Vec<DVec3> = placed
        .iter()
        .filter(|p| p.piece.key == "floor" && p.level() == 0)
        .map(|p| p.local.translation.with_y(0.0))
        .collect();
    let work = |k: &SpotKind| matches!(k, SpotKind::Workbench | SpotKind::Anvil);
    let mut about = 0;
    for (e, spot, _) in ours.iter().filter(|(_, s, _)| s.room == room) {
        if matches!(spot.kind, SpotKind::Other(_) | SpotKind::Post) {
            continue;
        }
        let fits = |k: &SpotKind| *k == spot.kind || work(k) && work(&spot.kind);
        let at = if let Some(i) = free.iter().position(|(k, _)| fits(k)) {
            free.swap_remove(i).1
        } else if let Some(cell) = cells.get(about % cells.len().max(1)) {
            // Round the cells, a little further round each time.
            let a = about as f64 * 2.4;
            about += 1;
            let off = DVec3::new(a.sin(), 0.0, a.cos()) * 0.7;
            town::to_world(f, Transform::from_translation(*cell + off))
        } else {
            continue;
        };
        if let Some(mut t) = world.get_mut::<Transform>(*e) {
            *t = at;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::town_blueprints as blueprints;
    use engine_kit::Style;

    /// Every house of a village has a door people come out of, with nothing of the house
    /// before it, and is as deep and wide as it is drawn.
    #[test]
    fn every_house_has_a_way_out() {
        for (key, size) in [
            ("cottage", [2, 2, 1]),
            ("cottage", [3, 2, 1]),
            ("house", [3, 2, 2]),
            ("townhouse", [2, 3, 3]),
            ("shop", [2, 2, 2]),
            ("inn", [4, 3, 2]),
            ("chapel", [2, 4, 1]),
            ("smithy", [3, 2, 1]),
            ("watermill", [3, 2, 2]),
            ("keep", [3, 3, 3]),
        ] {
            let plan = blueprints::plan(key, size, Style::Timber, None, false);
            let Some((name, use_)) = plan.building.clone() else {
                panic!("{key} is no building");
            };
            assert!(use_of(&use_, name).is_some(), "{key}: nobody's");
            let pieces: Vec<(KitPiece, Transform)> =
                plan.items.into_iter().map(|i| (i.piece, i.at)).collect();
            let f = front_of(&pieces).unwrap_or_else(|| panic!("{key}: no way out"));
            assert!((f.out.length() - 1.0).abs() < 1e-6 && f.steps == 0.0);
            assert!(f.deep >= CELL && f.sides[0] + f.sides[1] >= CELL, "{f:?}");
            let ahead = f.door + f.out * 1.5;
            let on = pieces
                .iter()
                .filter(|(p, _)| p.level == 0 && p.piece == "floor")
                .any(|(_, at)| {
                    let d = at.translation - ahead;
                    d.x.abs() < CELL * 0.5 && d.z.abs() < CELL * 0.5
                });
            assert!(!on, "{key}: its door leads indoors");
        }
    }

    #[test]
    fn far_hamlets_are_places_of_their_own() {
        let house = |x: f64| House {
            root: Entity::PLACEHOLDER,
            place: "brook.house".into(),
            plan: PlanHouse {
                id: String::new(),
                use_: Use::Home,
                floor: DVec3::new(x, 0.0, 0.0),
                half: DVec2::ONE,
                yaw: 0.0,
                trade: String::new(),
            },
        };
        // A street of houses a hundred meters apart hangs together; a farm beyond does not.
        let all = [0.0, 100.0, 200.0, 300.0, 600.0].map(house);
        let found: Vec<usize> = places(all.into()).iter().map(Vec::len).collect();
        assert_eq!(found, [4, 1]);
    }
}
