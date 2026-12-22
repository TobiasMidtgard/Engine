//! People for the cities built in 3D (Arena City first): a city's placed buildings told to
//! the townsfolk system (`engine_npc::populace`) as a [`TownPlan`], each kind of building
//! with what it is for, the market and its stalls, and floors a finger under the city's own
//! paving (its kit pieces already carry the colliders feet and paths stand on), then the
//! world played for a while so they are about their day when the pictures are taken.
//!
//! The bodies are the townsfolk system's stand-ins, in undyed and earth-dyed cloth, until the
//! generated people are here.

use std::f64::consts::PI;

use engine::prelude::*;
use engine_npc::populace::{PlanHouse, PlanStall, PlanYard, TownPlan, Use, Walk, on_walk};
use engine_npc::trades::MARKET_ROOM;

use crate::shots::Step;

/// A building of a city as the people need it: its kind, the middle of its foot, the way its
/// front faces (a turn about up; its +z out of the door) and its width, height and depth.
#[derive(Debug, Clone)]
pub(crate) struct Building {
    pub kind: &'static str,
    pub at: DVec3,
    pub yaw: f64,
    pub size: [f64; 3],
}

/// The cloth the stand-ins wear, one each.
const CLOTH: [u32; 8] = [
    0x6b5a45, 0x7a6a52, 0x54483a, 0x5c4a3c, 0x4a5560, 0x6e4f3a, 0x59604a, 0x8a7a62,
];

fn mix(a: u64, b: u64) -> u64 {
    let mut h = a.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ b.wrapping_add(0x632b_e59b_d9b4_e019);
    h ^= h >> 31;
    h = h.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h ^ (h >> 29)
}

/// The city's buildings as houses of the plan: `use_of` says what each kind is for (with a
/// workshop's trade; `None` for a tower, a garden), and `share` homes in a hundred are lived in.
/// Houses whose door is on none of the plan's floors are left out.
pub(crate) fn houses(
    plan: &mut TownPlan,
    buildings: &[Building],
    use_of: impl Fn(&str) -> Option<(Use, &'static str)>,
    share: u64,
) {
    for (k, b) in buildings.iter().enumerate() {
        let Some((use_, trade)) = use_of(b.kind) else {
            continue;
        };
        if use_ == Use::Home && mix(plan.seed, k as u64) % 100 >= share {
            continue;
        }
        let h = PlanHouse {
            id: format!("h{k}"),
            use_,
            floor: b.at,
            half: DVec2::new(b.size[0] * 0.5, b.size[2] * 0.5),
            yaw: b.yaw as f32,
            trade: trade.into(),
        };
        if on_walk(plan, engine_npc::populace::door(&h)) {
            plan.houses.push(h);
        }
    }
}

/// Floors over a ring of terrace from `inner` to `outer` (from the middle) at `y`, in pieces
/// of about `piece` m along it, between the bearings `from` and `to` (degrees clockwise from
/// north; north is +z and east -x, as the cities have it).
pub(crate) fn ring_floors(
    plan: &mut TownPlan,
    inner: f64,
    outer: f64,
    y: f64,
    from: f64,
    to: f64,
    piece: f64,
) {
    ring_floors_about(plan, DVec3::ZERO, inner, outer, y, from, to, piece);
}

/// [`ring_floors`] about `centre` instead of the city's middle.
#[allow(clippy::too_many_arguments)]
pub(crate) fn ring_floors_about(
    plan: &mut TownPlan,
    centre: DVec3,
    inner: f64,
    outer: f64,
    y: f64,
    from: f64,
    to: f64,
    piece: f64,
) {
    let mid = (inner + outer) * 0.5;
    let span = (to - from).to_radians() * mid;
    let n = (span / piece).ceil().max(1.0) as i32;
    let step = (to - from) / n as f64;
    for i in 0..n {
        let a = from + step * (i as f64 + 0.5);
        let r = a.to_radians();
        let dir = DVec3::new(-r.sin(), 0.0, r.cos());
        // Wide enough at the outer edge to meet the next piece.
        let half_along = outer * (step.to_radians() * 0.5).tan() + 0.05;
        plan.walks.push(Walk::new(
            centre + dir * mid + DVec3::Y * (y - 0.04),
            DVec2::new(half_along, (outer - inner) * 0.5),
            (PI - r) as f32,
        ));
    }
}

/// The market stalls already standing in the world (the Vantress stall models): their keepers
/// stand behind the counter, looking out over it at the buyers, inside `reach` of `centre`.
pub(crate) fn stalls_in_world(world: &mut World, centre: DVec3, reach: f64) -> Vec<PlanStall> {
    let deep = 1.6;
    let mut q = world.query::<(&Name, &Transform)>();
    q.iter(world)
        .filter(|(n, _)| n.as_str().starts_with("market_stall"))
        .filter(|(_, t)| t.translation.distance(centre) < reach)
        .map(|(_, t)| {
            let facing = (t.rotation * Vec3::Z).with_y(0.0).normalize_or(Vec3::Z);
            PlanStall {
                at: t.translation - facing.as_dvec3() * (deep * 0.5 + 0.45),
                facing,
            }
        })
        .collect()
}

/// People the city from its plan: households, shopkeepers, stallholders, craftsmen and the
/// watch at its halls, in the stand-ins' plainest cloth. The city keeps its own lamps, puppet
/// booths and goods, so the townsfolk system's are put away.
pub(crate) fn people(world: &mut World, plan: &TownPlan) -> usize {
    let made = engine_npc::populace::people_town(world, plan);
    // The buildings are whole models with no rooms inside: a room that keeps the sky's light
    // out would black out an arcade its box takes in.
    let prefix = format!("{}.", plan.town);
    let mut rooms = world.query::<&mut engine::world::Room>();
    for mut room in rooms.iter_mut(world) {
        if room.name.starts_with(&prefix) {
            room.indoor = false;
        }
    }
    for (k, &e) in made.folk.iter().enumerate() {
        let color = CLOTH[(mix(plan.seed ^ 0x5eed, k as u64) >> 7) as usize % CLOTH.len()];
        world.entity_mut(e).insert(engine_npc::StandIn {
            color: Some(color),
            plain: true,
        });
    }
    if let Some(mut busking) = world.get_resource_mut::<engine_npc::busker::Busking>() {
        busking.quiet = true;
    }
    if let Some(mut haul) = world.get_resource_mut::<engine_npc::haul::Haul>() {
        haul.quiet = true;
    }
    let mut spots = world.query::<(Entity, &engine::world::UseSpot)>();
    let lamps: Vec<Entity> = spots
        .iter(world)
        .filter(|(_, s)| s.kind == engine::world::SpotKind::Other("lamp".into()))
        .map(|(e, _)| e)
        .collect();
    for e in lamps {
        world.despawn(e);
    }
    engine::core::log::info!(
        "{}: {} people, {} dogs, {} rooms, {} places, {} floors",
        plan.town,
        made.folk.len(),
        made.dogs.len(),
        made.rooms,
        made.spots,
        made.floors
    );
    made.folk.len()
}

/// Steps that play the world and let the city's people be about their day at `hour` of a
/// market day: the clock is set `seconds` before it and the world runs that long, two seconds
/// a frame with the view turned out over empty ground at `away` (looking further out), then
/// time stands still for the pictures.
pub(crate) fn settle(
    steps: &mut Vec<Step>,
    town: &'static str,
    hour: f32,
    seconds: u32,
    away: DVec3,
) {
    use engine::core::time::TimeSource;
    const FRAME_S: f64 = 2.0;
    let from = hour as f64 - seconds as f64 / 3600.0;
    steps.push(Step::Do(Box::new(|world, editor| {
        // The weather as it was set for the pictures, kept to be put back after; while the
        // world plays it is held still at the same cover (it would cloud over otherwise).
        let kept = KeptWeather(
            world.get_resource::<engine_weather::Weather>().cloned(),
            world.get_resource::<engine_weather::WeatherSim>().cloned(),
            world.get_resource::<engine::world::WeatherState>().cloned(),
        );
        if let (Some(state), Some(mut weather)) = (
            kept.2.clone(),
            world.get_resource_mut::<engine_weather::Weather>(),
        ) {
            weather.time_scale = 0.0;
            weather.tweaks.cloud_cover = Some(state.cloud_cover);
            weather.tweaks.fog = Some(state.fog);
            weather.tweaks.precipitation_mm_h = Some(0.0);
        }
        world.insert_resource(kept);
        // The whole city lives while it settles, not only round the camera (which waits
        // outside it, where the frames are cheap to draw).
        let range = world
            .get_resource::<engine::world::SimulationRange>()
            .copied();
        let focus = world
            .spawn((
                Name::new("city settles about here"),
                Transform::from_translation(DVec3::Y * 2.0),
                engine::world::SimulationFocus::default(),
            ))
            .id();
        world.insert_resource(engine::world::SimulationRange {
            active_m: SETTLE_REACH_M,
            ..range.unwrap_or_default()
        });
        world.insert_resource(KeptRange(range, focus));
        crate::town_run::sync_now(world);
        crate::editor::play(world, editor);
    })));
    steps.push(Step::Wait(4));
    steps.push(Step::Do(Box::new(move |world, _| tell(world, town))));
    steps.push(Step::Camera(away, away * 2.0 + DVec3::Y * away.y));
    steps.push(Step::Do(Box::new(move |world, _| {
        world.insert_resource(engine::world::GameClock {
            timescale: 1.0,
            ..engine::world::GameClock::at(engine_npc::trades::MARKET_DAY as u64, from)
        });
        let mut time = world.resource_mut::<Time>();
        time.resume();
        time.set_source(TimeSource::Manual { step_secs: FRAME_S });
        time.set_max_delta(FRAME_S);
        let mut fixed = world.resource_mut::<FixedTime>();
        let hz = fixed.hz();
        fixed.set_max_steps((FRAME_S * hz) as u32);
    })));
    steps.push(Step::Wait((seconds as f64 / FRAME_S).ceil() as u32));
    steps.push(Step::Do(Box::new(move |world, editor| {
        // The city stays as it settled, out of play mode (no play frame in the pictures; the
        // snapshot of the empty city is not needed).
        editor.mode = crate::editor::Mode::Edit;
        editor.play = None;
        let mut time = world.resource_mut::<Time>();
        time.set_source(TimeSource::Realtime);
        time.set_max_delta(0.25);
        time.pause();
        world.resource_mut::<FixedTime>().set_max_steps(8);
        if let Some(KeptRange(range, focus)) = world.remove_resource::<KeptRange>() {
            world.despawn(focus);
            match range {
                Some(r) => world.insert_resource(r),
                None => {
                    world.remove_resource::<engine::world::SimulationRange>();
                }
            }
        }
        if let Some(KeptWeather(weather, sim, state)) = world.remove_resource::<KeptWeather>() {
            if let Some(weather) = weather {
                world.insert_resource(weather);
            }
            if let Some(sim) = sim {
                world.insert_resource(sim);
            }
            if let Some(state) = state {
                world.insert_resource(state);
            }
        }
        tell(world, town);
    })));
}

/// How far from the city's middle everyone lives while it settles (m).
const SETTLE_REACH_M: f64 = 340.0;

/// The simulation's range before the city settled, and the focus it settles about.
#[derive(Resource)]
struct KeptRange(Option<engine::world::SimulationRange>, Entity);

/// The weather before the world played (see [`settle`]).
#[derive(Resource)]
struct KeptWeather(
    Option<engine_weather::Weather>,
    Option<engine_weather::WeatherSim>,
    Option<engine::world::WeatherState>,
);

/// Says in the log how many of the city's people there are, how high the lowest stands and
/// how many are about outdoors in each band of distance from the middle.
pub(crate) fn tell(world: &mut World, town: &str) {
    let mut q = world.query::<(&Transform, &engine_npc::days::Resident)>();
    let mut bands = [0u32; 8];
    let (mut low, mut count) = (f64::MAX, 0);
    let mut fallen = Vec::new();
    for (t, _) in q.iter(world) {
        let r = t.translation.with_y(0.0).length();
        if t.translation.y < 1.0 && fallen.len() < 6 {
            fallen.push(t.translation);
        }
        bands[((r / 30.0) as usize).min(7)] += 1;
        low = low.min(t.translation.y);
        count += 1;
    }
    let mut q = world.query_filtered::<
        (Has<engine_npc::rest::Resting>, &Transform),
        With<engine_npc::crowd::CrowdAgent>,
    >();
    let (mut strolling, mut resting) = (0, 0);
    for (r, t) in q.iter(world) {
        strolling += 1;
        resting += usize::from(r);
        if t.translation.y < 1.0 && fallen.len() < 12 {
            fallen.push(t.translation);
        }
    }
    // Strollers that have strayed from their strip (m).
    let mut q = world.query::<(Entity, &Transform, &engine_npc::crowd::CrowdDistrict)>();
    let districts: Vec<(Entity, DVec3, engine_npc::crowd::CrowdDistrict)> = q
        .iter(world)
        .map(|(e, t, d)| (e, t.translation, d.clone()))
        .collect();
    let mut q = world.query::<(&Transform, &engine_npc::crowd::CrowdAgent)>();
    let mut strayed: Vec<(String, f64, DVec3)> = q
        .iter(world)
        .filter_map(|(t, a)| {
            let (_, c, d) = districts.iter().find(|x| x.0 == a.district)?;
            let off = d
                .outside(*c, t.translation)
                .max((t.translation.y - c.y).abs());
            (off > 2.0).then(|| {
                (
                    format!("{} {:?} {:?}", d.name, a.mood, a.errand),
                    off,
                    t.translation,
                )
            })
        })
        .collect();
    // Each strip's strollers (grouped by the name before its last part): how many, how many
    // on it.
    let mut strips: Vec<(String, u32, u32)> = Vec::new();
    for (t, a) in q.iter(world) {
        let Some((_, c, d)) = districts.iter().find(|x| x.0 == a.district) else {
            continue;
        };
        let key = d
            .name
            .rsplit_once('.')
            .map_or(d.name.as_str(), |x| x.0)
            .to_string();
        let on = d.outside(*c, t.translation) <= 2.0 && (t.translation.y - c.y).abs() <= 2.0;
        match strips.iter_mut().find(|x| x.0 == key) {
            Some(x) => {
                x.1 += 1;
                x.2 += u32::from(on);
            }
            None => strips.push((key, 1, u32::from(on))),
        }
    }
    strips.sort();
    engine::core::log::info!("{town}: strollers on each strip (all, on it): {strips:?}");
    strayed.sort_by(|a, b| b.1.total_cmp(&a.1));
    if !strayed.is_empty() {
        engine::core::log::info!(
            "{town}: {} strollers off their strip, the worst {:?}",
            strayed.len(),
            &strayed[..strayed.len().min(8)]
        );
    }
    let mut q = world.query_filtered::<(), (
        With<engine_npc::rest::Resting>,
        With<engine_npc::days::Resident>,
    )>();
    resting += q.iter(world).count();
    let hour = world
        .get_resource::<engine::world::GameClock>()
        .map_or(0.0, |c| c.hour());
    engine::core::log::info!(
        "{town}: at {hour:.2} h {count} people and {strolling} strolling ({resting} of all \
         resting), by 30 m from the middle {bands:?}, the lowest at {low:.2} m; low ones at \
         {fallen:?}"
    );
}

/// Strollers along a curved strip at height `y`: between `inner` and `outer` m from the
/// city's middle, from bearing `from` to `to` (degrees clockwise from north, as the cities
/// lay out), `count` of them, in the townsfolk's cloth.
pub(crate) fn strollers(
    world: &mut World,
    name: &str,
    y: f64,
    (inner, outer): (f64, f64),
    (from, to): (f64, f64),
    count: u32,
) {
    strollers_in(
        world,
        name,
        DVec3::Y * y,
        DVec2::splat(outer),
        Some((inner, outer, from, to)),
        count,
    );
}

/// Strollers about `centre` (its height their floor's): over a box of `half` along x and z,
/// or with `ring` (inner, outer, from, to) along a curved strip as [`strollers`] has it.
pub(crate) fn strollers_in(
    world: &mut World,
    name: &str,
    centre: DVec3,
    half: DVec2,
    ring: Option<(f64, f64, f64, f64)>,
    count: u32,
) {
    use engine_npc::crowd::{CrowdArc, CrowdDistrict};
    let seed = name.bytes().fold(0x5eed_u64, |h, b| mix(h, b as u64));
    world.spawn((
        Name::new(format!("{name} crowd")),
        Transform::from_translation(centre),
        CrowdDistrict {
            name: name.into(),
            seed,
            half,
            count,
            // North is +Z and east -X: a bearing is 90 degrees on from the arc's angle.
            arc: ring.map(|(inner, outer, from, to)| CrowdArc {
                inner,
                outer,
                from: (from + 90.0).to_radians(),
                to: (to + 90.0).to_radians(),
            }),
            weatherproof: true,
            cloth: CLOTH.to_vec(),
            plain: true,
            ..Default::default()
        },
    ));
}

/// The stall with the most others within 25 m on its own terrace.
pub(crate) fn busiest(stalls: &[PlanStall]) -> Option<DVec3> {
    stalls
        .iter()
        .max_by_key(|s| {
            stalls
                .iter()
                .filter(|o| o.at.distance(s.at) < 25.0 && (o.at.y - s.at.y).abs() < 2.0)
                .count()
        })
        .map(|s| s.at)
}

/// How many homes in a hundred are lived in, from `var` (unset or 0: no people).
pub(crate) fn share(var: &str) -> u64 {
    std::env::var(var)
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

/// Arena City's people: its rings of terraces, the floor and the Exchange as floors, the
/// market on the floor, and what each of its kinds of building is for.
pub(crate) mod arena {
    use super::*;
    use crate::shots_arena_city::{
        CHANNEL, DEPTH, EXCHANGE, FLOOR, FLOOR_R, House, MOAT_R, RINGS, STAIR, inward, ring_r,
        ring_y,
    };

    /// What a kind of the arena's building is for, and a workshop's trade.
    fn use_of(kind: &str) -> Option<(Use, &'static str)> {
        Some(match kind {
            "canal_tavern" | "wine_house" | "dining_house" | "grand_hotel" => (Use::Tavern, ""),
            "counting_house" => (Use::Shop, ""),
            "forge_house" => (Use::Workshop, "smith"),
            "workshop_court" => (Use::Workshop, ""),
            "porters_shed" | "deep_shed" => (Use::Warehouse, ""),
            "fighters_hall" | "bath_house" => (Use::Hall, ""),
            "banner_tower" | "wind_garden" | "training_yard" => return None,
            _ => (Use::Home, ""),
        })
    }

    /// The plan: `share` homes in a hundred lived in, at most `most` people.
    pub(crate) fn plan(world: &mut World, houses: &[House], share: u64, most: usize) -> TownPlan {
        let mut plan = TownPlan {
            town: "arena".into(),
            seed: 0xa7e4a,
            most,
            ..Default::default()
        };
        // The floor in tiles, clear of the four channels and the moat; the Exchange's disc.
        let tile = 4.0;
        let n = (FLOOR_R / tile).ceil() as i32;
        for i in -n..n {
            for j in -n..n {
                let c = DVec3::new((i as f64 + 0.5) * tile, 0.0, (j as f64 + 0.5) * tile);
                let r = c.length();
                let off_channel =
                    c.x.abs() - tile * 0.5 > CHANNEL && c.z.abs() - tile * 0.5 > CHANNEL;
                if r + tile * 0.7 < FLOOR_R - 0.6 && r - tile * 0.7 > MOAT_R && off_channel {
                    plan.walks.push(Walk::new(
                        c + DVec3::Y * (FLOOR - 0.04),
                        DVec2::splat(tile * 0.5),
                        0.0,
                    ));
                }
            }
        }
        plan.walks.push(Walk::new(
            DVec3::Y * (FLOOR + 0.2 - 0.04),
            DVec2::splat(EXCHANGE * 0.5 * 0.7),
            0.0,
        ));
        // The rings, between the great stairs.
        for k in 0..RINGS {
            for j in 0..8 {
                let (from, to) = (
                    45.0 * j as f64 + STAIR * 0.5,
                    45.0 * (j + 1) as f64 - STAIR * 0.5,
                );
                ring_floors(
                    &mut plan,
                    ring_r(k),
                    ring_r(k) + DEPTH,
                    ring_y(k),
                    from,
                    to,
                    4.0,
                );
            }
        }
        let buildings: Vec<Building> = houses
            .iter()
            .map(|h| Building {
                kind: h.name,
                at: h.at,
                yaw: inward(h.bearing),
                size: h.size,
            })
            .collect();
        super::houses(&mut plan, &buildings, use_of, share);
        // The market: the whole floor round the Exchange, its stalls those standing there.
        plan.yards.push(PlanYard {
            name: MARKET_ROOM.into(),
            centre: DVec3::new(0.0, FLOOR, 0.0),
            half: DVec2::splat(FLOOR_R * 0.7),
            yaw: 0.0,
            crowd: 0,
        });
        plan.stalls = stalls_in_world(world, DVec3::new(0.0, FLOOR, 0.0), FLOOR_R);
        plan
    }

    /// People Arena City (`ARENA_PEOPLE` homes in a hundred; at most `ARENA_MOST`, 400), and
    /// its promenades (`ARENA_STROLL` strollers to 100 m, 14).
    pub(crate) fn people(world: &mut World, houses: &[House]) {
        let share = super::share("ARENA_PEOPLE");
        if share == 0 {
            return;
        }
        let most = std::env::var("ARENA_MOST")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(400);
        let plan = plan(world, houses, share, most);
        engine::core::log::info!(
            "arena: plan of {} houses, {} stalls, {} floors",
            plan.houses.len(),
            plan.stalls.len(),
            plan.walks.len()
        );
        super::people(world, &plan);
        let per_100 = std::env::var("ARENA_STROLL")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(14.0);
        promenades(world, per_100);
    }

    /// Strollers along the promenades: on every ring, between each two great stairs, the
    /// strip between the terrace's lip and the house fronts, about `per_100` people to a
    /// hundred meters of it (more on the low rings, fewer toward the rim).
    pub(crate) fn promenades(world: &mut World, per_100: f64) {
        if per_100 <= 0.0 {
            return;
        }
        let mut total = 0;
        for k in 0..RINGS {
            for j in 0..8 {
                // Bearings clockwise from north; the arc's angles run from +X toward +Z.
                let (from, to) = (
                    45.0 * j as f64 + STAIR * 0.5 + 1.0,
                    45.0 * (j + 1) as f64 - STAIR * 0.5 - 1.0,
                );
                let (inner, outer) = (ring_r(k) + 0.7, ring_r(k) + PROMENADE);
                let long = (to - from).to_radians() * (inner + outer) * 0.5;
                // Busiest low down, by the market and the eating houses; thinner up to the rim.
                let busy = 1.7 - 0.13 * k as f64;
                let count = (long * per_100 * busy / 100.0).round() as u32;
                if count == 0 {
                    continue;
                }
                strollers(
                    world,
                    &format!("arena.promenade.{k}.{j}"),
                    ring_y(k),
                    (inner, outer),
                    (from, to),
                    count,
                );
                total += count;
            }
        }
        engine::core::log::info!("arena: {total} strollers on the promenades");
    }

    /// The promenade's outer edge from a ring's lip (the house fronts stand beyond, m).
    const PROMENADE: f64 = 3.7;
}

/// The Sifting Basin's people: the floor round the Cistern Ward and the six rings of mud
/// terraces as floors (not the Windward Steps' dry sand steps), each ring's lane between its
/// front and back rows walked by strollers, the market in the Weighmarket's stalls.
pub(crate) mod basin {
    use super::*;
    use crate::shots_arena_city::{inward, outward};
    use crate::shots_sifting_basin::{
        DEPTH, District, FLOOR_R, House, LANE, LANE_WIDE, RINGS, STAIRS, district, ring_r, ring_y,
        sector,
    };

    /// What a kind of the Basin's building is for, and a workshop's trade.
    fn use_of(kind: &str) -> Option<(Use, &'static str)> {
        Some(match kind {
            "guesthouse" | "caravan_court" => (Use::Tavern, ""),
            "glass_studio" | "kiln_house" => (Use::Workshop, "glassblower"),
            "furnace_stack" | "crushing_shed" => (Use::Workshop, ""),
            "warehouse" => (Use::Warehouse, ""),
            "basin_baths" | "measures_house" | "brood_registry" => (Use::Hall, ""),
            "exchange_hall" | "great_scales" => (Use::Shop, ""),
            "long_furnace" => (Use::Workshop, ""),
            "well_court" | "domed_cistern" | "sailhouse" | "sifters_shrine" => return None,
            _ => (Use::Home, ""),
        })
    }

    /// The plan: `share` homes in a hundred lived in, at most `most` people.
    pub(crate) fn plan(world: &mut World, houses: &[House], share: u64, most: usize) -> TownPlan {
        let mut plan = TownPlan {
            town: "basin".into(),
            seed: 0xba51,
            most,
            ..Default::default()
        };
        // The floor in tiles.
        let tile = 4.0;
        let n = (FLOOR_R / tile).ceil() as i32;
        for i in -n..n {
            for j in -n..n {
                let c = DVec3::new((i as f64 + 0.5) * tile, 0.0, (j as f64 + 0.5) * tile);
                if c.length() + tile * 0.7 < FLOOR_R - 0.6 {
                    plan.walks.push(Walk::new(
                        c - DVec3::Y * 0.04,
                        DVec2::splat(tile * 0.5),
                        0.0,
                    ));
                }
            }
        }
        // The rings, between the stairs; the Windward Steps are left to the sifters.
        for k in 0..RINGS {
            for j in 0..STAIRS.len() {
                let (from, to) = sector(j);
                if district((from + to) * 0.5) == District::Windward {
                    continue;
                }
                ring_floors(
                    &mut plan,
                    ring_r(k),
                    ring_r(k) + DEPTH,
                    ring_y(k),
                    from,
                    to,
                    4.0,
                );
            }
        }
        let buildings: Vec<Building> = houses
            .iter()
            .map(|h| Building {
                kind: h.name,
                at: h.at,
                // The front row's doors open on the lane, the back row's too, across it.
                yaw: if h.front {
                    outward(h.bearing)
                } else {
                    inward(h.bearing)
                },
                size: h.size,
            })
            .collect();
        super::houses(&mut plan, &buildings, use_of, share);
        // The market: about the Weighmarket's stalls, where they stand thickest.
        plan.stalls = stalls_in_world(world, DVec3::ZERO, ring_r(RINGS));
        if let Some(middle) = super::busiest(&plan.stalls) {
            plan.yards.push(PlanYard {
                name: MARKET_ROOM.into(),
                centre: middle,
                half: DVec2::splat(14.0),
                yaw: 0.0,
                crowd: 24,
            });
        }
        plan
    }

    /// People the Sifting Basin (`BASIN_PEOPLE` homes in a hundred; at most `BASIN_MOST`,
    /// 400), and its lanes (`BASIN_STROLL` strollers to 100 m, 22).
    pub(crate) fn people(world: &mut World, houses: &[House]) {
        let share = super::share("BASIN_PEOPLE");
        if share == 0 {
            return;
        }
        let most = std::env::var("BASIN_MOST")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(400);
        let plan = plan(world, houses, share, most);
        engine::core::log::info!(
            "basin: plan of {} houses, {} stalls, {} floors",
            plan.houses.len(),
            plan.stalls.len(),
            plan.walks.len()
        );
        super::people(world, &plan);
        let per_100 = std::env::var("BASIN_STROLL")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(22.0);
        lanes(world, per_100);
    }

    /// Strollers along every ring's lane, about `per_100` to a hundred meters (most in the
    /// Weighmarket and on the low rings).
    pub(crate) fn lanes(world: &mut World, per_100: f64) {
        if per_100 <= 0.0 {
            return;
        }
        let mut total = 0;
        for k in 0..RINGS {
            for j in 0..STAIRS.len() {
                let (from, to) = sector(j);
                let here = district((from + to) * 0.5);
                if here == District::Windward {
                    continue;
                }
                let r = ring_r(k);
                let (from, to) = (from + (2.0 / r).to_degrees(), to - (2.0 / r).to_degrees());
                let (inner, outer) = (
                    r + LANE - LANE_WIDE * 0.5 + 0.3,
                    r + LANE + LANE_WIDE * 0.5 - 0.3,
                );
                let long = (to - from).to_radians() * r;
                let busy = match here {
                    District::Weighmarket => 1.6,
                    District::HighTerraces => 1.1,
                    _ => 1.0,
                } * (1.4 - 0.12 * k as f64);
                let count = (long * per_100 * busy / 100.0).round() as u32;
                if count == 0 {
                    continue;
                }
                strollers(
                    world,
                    &format!("basin.lane.{k}.{j}"),
                    ring_y(k),
                    (inner, outer),
                    (from, to),
                    count,
                );
                total += count;
            }
        }
        engine::core::log::info!("basin: {total} strollers in the lanes");
    }
}

/// Veyrhold's people: the floor of the pit, every ledge and Sunledge on the rim as floors,
/// the Rim Market's stalls, and a lane of strollers along the front of every ledge. The pit
/// is a stadium: straight sides along x and round ends about (±`HALF`, 0).
pub(crate) mod veyrhold {
    use super::*;
    use crate::shots_arena_city::inward;
    use crate::shots_veyrhold::{
        District, FACES, FLIGHT, FLOOR_LIFT, FLOOR_R, HALF, House, RIM_BAND, WORKING, district,
        face_r, ledge_y, rim_r, rim_y,
    };

    /// What a kind of Veyrhold's building is for, and a workshop's trade.
    fn use_of(kind: &str) -> Option<(Use, &'static str)> {
        Some(match kind {
            "rim_shop" | "mending_shop" => (Use::Shop, ""),
            "cut_workshop" => (Use::Workshop, "mason"),
            "smiths_lodge" => (Use::Workshop, "smith"),
            "binding_chamber" => (Use::Workshop, ""),
            "canteen" | "last_step_inn" | "common_hearths" | "three_benches" => (Use::Tavern, ""),
            "warehouse_q" => (Use::Warehouse, ""),
            "wardhouse" | "firm_house" | "assay_court" | "grey_baths" => (Use::Hall, ""),
            _ => (Use::Home, ""),
        })
    }

    /// The round ends: the east one about (−`HALF`, 0) through the bearings 0 to 180, the
    /// west one about (`HALF`, 0) from 180 to 360.
    fn ends() -> [(DVec3, f64, f64); 2] {
        [
            (DVec3::new(-HALF, 0.0, 0.0), 0.0, 180.0),
            (DVec3::new(HALF, 0.0, 0.0), 180.0, 360.0),
        ]
    }

    /// The stretches of a band from `inner` to `outer` that people use: the straight sides
    /// (north, south) and stretches of the round ends by bearing.
    struct Band {
        north: bool,
        south: bool,
        east: Vec<(f64, f64)>,
        west: Vec<(f64, f64)>,
    }

    /// A ledge's band: all of it but the working face, which is still being cut.
    fn ledge_band() -> Band {
        Band {
            north: true,
            south: true,
            east: vec![(0.0, WORKING.0 - 3.0), (WORKING.1 + 3.0, 180.0)],
            west: vec![(180.0, 360.0)],
        }
    }

    /// Sunledge, the town on the rim: the north side and the ends' northern quarters.
    fn sunledge() -> Band {
        Band {
            north: true,
            south: false,
            east: vec![(0.0, 70.0)],
            west: vec![(236.0, 360.0)],
        }
    }

    fn floors(plan: &mut TownPlan, band: &Band, inner: f64, outer: f64, y: f64) {
        let n = 8;
        let each = 2.0 * HALF / n as f64;
        let mid = (inner + outer) * 0.5;
        for (keep, z) in [(band.north, mid), (band.south, -mid)] {
            if !keep {
                continue;
            }
            for i in 0..n {
                plan.walks.push(Walk::new(
                    DVec3::new(HALF - each * (i as f64 + 0.5), y - 0.04, z),
                    DVec2::new(each * 0.5 + 0.05, (outer - inner) * 0.5),
                    0.0,
                ));
            }
        }
        let [(east, ..), (west, ..)] = ends();
        for (centre, spans) in [(east, &band.east), (west, &band.west)] {
            for &(from, to) in spans {
                ring_floors_about(plan, centre, inner, outer, y, from, to, 4.0);
            }
        }
    }

    /// The plan: `share` homes in a hundred lived in, at most `most` people.
    pub(crate) fn plan(world: &mut World, houses: &[House], share: u64, most: usize) -> TownPlan {
        let mut plan = TownPlan {
            town: "veyrhold".into(),
            seed: 0x7e11,
            most,
            ..Default::default()
        };
        // The floor in tiles, inside the lowest face.
        let tile = 4.0;
        let nx = ((HALF + FLOOR_R) / tile).ceil() as i32;
        let nz = (FLOOR_R / tile).ceil() as i32;
        for i in -nx..nx {
            for j in -nz..nz {
                let c = DVec3::new((i as f64 + 0.5) * tile, 0.0, (j as f64 + 0.5) * tile);
                let off = DVec2::new((c.x.abs() - HALF).max(0.0), c.z).length();
                if off + tile * 0.7 < FLOOR_R - 0.6 {
                    plan.walks.push(Walk::new(
                        c + DVec3::Y * (FLOOR_LIFT - 0.04),
                        DVec2::splat(tile * 0.5),
                        0.0,
                    ));
                }
            }
        }
        // Every ledge, from its edge to the wall behind it, and Sunledge on the rim.
        for l in 0..FACES - 1 {
            floors(
                &mut plan,
                &ledge_band(),
                face_r(l),
                face_r(l + 1),
                ledge_y(l),
            );
        }
        floors(&mut plan, &sunledge(), rim_r(), rim_r() + RIM_BAND, rim_y());
        let buildings: Vec<Building> = houses
            .iter()
            .map(|h| Building {
                kind: h.name,
                at: h.at,
                yaw: inward(h.normal),
                size: h.size,
            })
            .collect();
        super::houses(&mut plan, &buildings, use_of, share);
        // The Rim Market: its stalls along the promenade over the north side.
        plan.stalls = stalls_in_world(world, DVec3::ZERO, rim_r() + HALF + RIM_BAND);
        if let Some(middle) = super::busiest(&plan.stalls) {
            plan.yards.push(PlanYard {
                name: MARKET_ROOM.into(),
                centre: middle,
                half: DVec2::splat(14.0),
                yaw: 0.0,
                crowd: 48,
            });
        }
        plan
    }

    /// People Veyrhold (`VEYRHOLD_PEOPLE` homes in a hundred; at most `VEYRHOLD_MOST`, 400),
    /// and the lanes along its ledges (`VEYRHOLD_STROLL` strollers to 100 m, 26).
    pub(crate) fn people(world: &mut World, houses: &[House]) {
        let share = super::share("VEYRHOLD_PEOPLE");
        if share == 0 {
            return;
        }
        let most = std::env::var("VEYRHOLD_MOST")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(400);
        let plan = plan(world, houses, share, most);
        engine::core::log::info!(
            "veyrhold: plan of {} houses, {} stalls, {} floors",
            plan.houses.len(),
            plan.stalls.len(),
            plan.walks.len()
        );
        super::people(world, &plan);
        let per_100 = std::env::var("VEYRHOLD_STROLL")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(26.0);
        lanes(world, per_100);
    }

    /// How busy the lane on ledge `l` is at bearing `b` from the middle of the pit.
    fn busy(l: i32, b: f64) -> f64 {
        if l == FACES - 1 {
            return 2.4;
        }
        match district(l, b) {
            District::Chainmarket => 1.35,
            District::FirstCut => 1.0,
            District::RestHouses => 0.85,
            District::BindingYards => 0.85,
            District::LongWall => 0.75,
        }
    }

    /// Strollers along the front of every ledge and the Rimwall promenade, about `per_100`
    /// to a hundred metres (most in the Chainmarket and by the Rim Market).
    pub(crate) fn lanes(world: &mut World, per_100: f64) {
        if per_100 <= 0.0 {
            return;
        }
        let mut total = 0;
        for l in 0..FACES {
            let (band, wide) = if l == FACES - 1 {
                (sunledge(), 9.0)
            } else {
                (ledge_band(), 5.4)
            };
            let (inner, outer) = (face_r(l) + 1.8, face_r(l) + 1.8 + wide);
            let y = ledge_y(l);
            let mid = (inner + outer) * 0.5;
            // Either side of the Great Stair's head, where the parapet stands open.
            let (from, to) = (FLIGHT + 2.0, HALF + 1.0);
            for (keep, z, side) in [(band.north, mid, "n"), (band.south, -mid, "s")] {
                if !keep {
                    continue;
                }
                let b = if z > 0.0 { 0.0 } else { 180.0 };
                // The promenade past the Rim Market is the town's busiest walk.
                let market = if l == FACES - 1 { 2.0 } else { 1.0 };
                let count = ((to - from) * per_100 * busy(l, b) * market / 100.0).round() as u32;
                for (k, x) in [(0, (from + to) * 0.5), (1, -(from + to) * 0.5)] {
                    total += count;
                    strollers_in(
                        world,
                        &format!("veyrhold.lane.{l}.{side}{k}"),
                        DVec3::new(x, y, z),
                        DVec2::new((to - from) * 0.5, (outer - inner) * 0.5),
                        None,
                        count,
                    );
                }
            }
            let [(east, ..), (west, ..)] = ends();
            for (centre, spans, side) in [(east, &band.east, "e"), (west, &band.west, "w")] {
                for (k, &(from, to)) in spans.iter().enumerate() {
                    let long = (to - from).to_radians() * mid;
                    let at = centre + dir((from + to) * 0.5) * mid;
                    let b = (-at.x).atan2(at.z).to_degrees().rem_euclid(360.0);
                    let count = (long * per_100 * busy(l, b) / 100.0).round() as u32;
                    total += count;
                    strollers_in(
                        world,
                        &format!("veyrhold.lane.{l}.{side}{k}"),
                        centre + DVec3::Y * y,
                        DVec2::splat(outer),
                        Some((inner, outer, from, to)),
                        count,
                    );
                }
            }
        }
        engine::core::log::info!("veyrhold: {total} strollers in the lanes");
    }

    fn dir(b: f64) -> DVec3 {
        let r = b.to_radians();
        DVec3::new(-r.sin(), 0.0, r.cos())
    }
}
