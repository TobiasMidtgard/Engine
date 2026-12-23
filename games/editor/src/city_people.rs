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

/// The stall models of the cities: Vantress's market stalls, Orath's lamp stalls, Keth
/// Veyra's fruit stalls.
const STALLS: [&str; 4] = ["market_stall", "lamp_stall", "fruit_stall", "bazaar_stall"];

/// The market stalls already standing in the world (the Vantress stall models): their keepers
/// stand behind the counter, looking out over it at the buyers, inside `reach` of `centre`.
pub(crate) fn stalls_in_world(world: &mut World, centre: DVec3, reach: f64) -> Vec<PlanStall> {
    let deep = 1.6;
    // The models themselves, not the parts inside them (whose places are their own).
    let mut q = world.query_filtered::<(&Name, &Transform), Without<ChildOf>>();
    q.iter(world)
        // A placed model is named for its file with spaces for underscores.
        .filter(|(n, _)| {
            let n = n.as_str().replace(' ', "_");
            STALLS.iter().any(|k| n.starts_with(k))
        })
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
    settle_about(steps, town, hour, seconds, away, vec![DVec3::ZERO]);
}

/// [`settle`] for a city too long for one reach from its middle: everyone within
/// [`SETTLE_REACH_M`] of any of `middles` lives while it settles.
pub(crate) fn settle_about(
    steps: &mut Vec<Step>,
    town: &'static str,
    hour: f32,
    seconds: u32,
    away: DVec3,
    middles: Vec<DVec3>,
) {
    use engine::core::time::TimeSource;
    const FRAME_S: f64 = 2.0;
    let from = hour as f64 - seconds as f64 / 3600.0;
    steps.push(Step::Do(Box::new(move |world, editor| {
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
        let focus: Vec<Entity> = middles
            .iter()
            .map(|&at| {
                world
                    .spawn((
                        Name::new("city settles about here"),
                        Transform::from_translation(at + DVec3::Y * 2.0),
                        engine::world::SimulationFocus::default(),
                    ))
                    .id()
            })
            .collect();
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
            for e in focus {
                world.despawn(e);
            }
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
struct KeptRange(Option<engine::world::SimulationRange>, Vec<Entity>);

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
    // Those below their strip (fallen off it), each strip's first few.
    let mut fell: Vec<(String, u32, Vec<DVec3>)> = Vec::new();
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
        if t.translation.y < c.y - 2.0 {
            match fell.iter_mut().find(|x| x.0 == key) {
                Some(x) => {
                    x.1 += 1;
                    if x.2.len() < 4 {
                        x.2.push(t.translation);
                    }
                }
                None => fell.push((key.clone(), 1, vec![t.translation])),
            }
        }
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
    if !fell.is_empty() {
        fell.sort_by(|a, b| a.0.cmp(&b.0));
        engine::core::log::info!("{town}: fallen below their strip (count, some): {fell:?}");
    }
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

/// A lane of strollers: its name, x and z spans, height and how busy it is.
pub(crate) type Strip = (String, (f64, f64), (f64, f64), f64, f64);

/// Floors over the box from `x0` to `x1` and `z0` to `z1` with its top at `y`, in pieces
/// of at most 40 m a side.
pub(crate) fn floor_box(plan: &mut TownPlan, (x0, x1): (f64, f64), (z0, z1): (f64, f64), y: f64) {
    let (nx, nz) = (
        ((x1 - x0) / 40.0).ceil().max(1.0) as i32,
        ((z1 - z0) / 40.0).ceil().max(1.0) as i32,
    );
    let (dx, dz) = ((x1 - x0) / nx as f64, (z1 - z0) / nz as f64);
    for i in 0..nx {
        for j in 0..nz {
            plan.walks.push(Walk::new(
                DVec3::new(
                    x0 + dx * (i as f64 + 0.5),
                    y - 0.04,
                    z0 + dz * (j as f64 + 0.5),
                ),
                DVec2::new(dx * 0.5, dz * 0.5),
                0.0,
            ));
        }
    }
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

/// Orath's people: the Shared Ring round the Crown, the three streets of the hill and the
/// Outer Round as floors (between the avenues' stairs and the waters' channels), the Lamp
/// Market's stalls, and strollers along the Shared Ring and every street's lane.
pub(crate) mod orath {
    use super::*;
    use crate::shots_arena_city::{inward, outward};
    use crate::shots_orath::{AVENUE, CROWN_R, CROWN_Y, House, ROUND_Y, STREETS, WALL_R, WATER};

    /// What a kind of Orath's building is for, and a workshop's trade.
    fn use_of(kind: &str) -> Option<(Use, &'static str)> {
        Some(match kind {
            "shop_house_o" | "changers_arcade" => (Use::Shop, ""),
            "common_ovens_o" => (Use::Workshop, "baker"),
            "washing_house" => (Use::Workshop, ""),
            "name_hall" | "house_of_screens" | "cloister" | "great_yard" => (Use::Temple, ""),
            "teaching_court" | "wound_house" | "embassy" | "archive_hall" | "four_courts"
            | "keyhouse" => (Use::Hall, ""),
            "road_shrine" => return None,
            _ => (Use::Home, ""),
        })
    }

    /// The rings people use: inner and outer edge (m from the centre) and height. The Shared
    /// Ring, the three streets, the Outer Round.
    fn rings() -> Vec<(f64, f64, f64)> {
        let mut out = vec![(CROWN_R, STREETS[0].0, CROWN_Y)];
        for k in 1..STREETS.len() {
            out.push((STREETS[k - 1].0, STREETS[k].0, STREETS[k].1));
        }
        out.push((STREETS[STREETS.len() - 1].0, WALL_R, ROUND_Y));
        out
    }

    /// The stretches of a ring between an avenue's stair and a water's channel (degrees),
    /// kept `clear` degrees off each.
    fn stretches(clear: f64) -> Vec<(f64, f64)> {
        let mut out = Vec::new();
        for q in 0..4 {
            let a = 90.0 * q as f64;
            out.push((a + AVENUE + clear, a + 45.0 - WATER - clear));
            out.push((a + 45.0 + WATER + clear, a + 90.0 - AVENUE - clear));
        }
        out
    }

    /// The way a house's door faces: toward the street it stands on (a long house standing
    /// with its side to the street is turned a quarter from its model).
    fn door_way(h: &House) -> f64 {
        let off = |a: f64, b: f64| ((a - b + PI).rem_euclid(2.0 * PI) - PI).abs();
        let (i, o) = (inward(h.bearing), outward(h.bearing));
        let base = if off(h.front, i).min(off(h.front, o)) < 0.3 {
            h.front
        } else {
            h.front - PI * 0.5
        };
        if off(base, i) < off(base, o) { i } else { o }
    }

    /// The plan: `share` homes in a hundred lived in, at most `most` people.
    pub(crate) fn plan(world: &mut World, houses: &[House], share: u64, most: usize) -> TownPlan {
        let mut plan = TownPlan {
            town: "orath".into(),
            seed: 0x0a47,
            most,
            ..Default::default()
        };
        for (inner, outer, y) in rings() {
            for (from, to) in stretches(0.1) {
                ring_floors(&mut plan, inner + 0.3, outer - 0.3, y, from, to, 4.0);
            }
        }
        let buildings: Vec<Building> = houses
            .iter()
            .map(|h| Building {
                kind: h.name,
                at: h.at,
                yaw: door_way(h),
                size: h.size,
            })
            .collect();
        super::houses(&mut plan, &buildings, use_of, share);
        // The Lamp Market, inside the East Gate.
        plan.stalls = stalls_in_world(world, DVec3::ZERO, WALL_R + 10.0);
        if let Some(middle) = super::busiest(&plan.stalls) {
            plan.yards.push(PlanYard {
                name: MARKET_ROOM.into(),
                centre: middle,
                half: DVec2::splat(14.0),
                yaw: 0.0,
                crowd: 40,
            });
        }
        plan
    }

    /// People Orath (`ORATH_PEOPLE` homes in a hundred; at most `ORATH_MOST`, 400), and the
    /// lanes of its streets (`ORATH_STROLL` strollers to 100 m, 24).
    pub(crate) fn people(world: &mut World, houses: &[House]) {
        let share = super::share("ORATH_PEOPLE");
        if share == 0 {
            return;
        }
        let most = std::env::var("ORATH_MOST")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(400);
        let plan = plan(world, houses, share, most);
        engine::core::log::info!(
            "orath: plan of {} houses, {} stalls, {} floors",
            plan.houses.len(),
            plan.stalls.len(),
            plan.walks.len()
        );
        super::people(world, &plan);
        let per_100 = std::env::var("ORATH_STROLL")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(24.0);
        lanes(world, per_100);
        // The Lamp Market fills the East Gate's avenue, where the Round's lanes break off:
        // shoppers over the square its stalls stand round.
        if per_100 > 0.0 && !plan.stalls.is_empty() {
            let (mut lo, mut hi) = (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN));
            for st in &plan.stalls {
                lo = lo.min(st.at);
                hi = hi.max(st.at);
            }
            let half = DVec2::new(hi.x - lo.x, hi.z - lo.z) * 0.5 + DVec2::splat(1.0);
            let area = half.x * half.y * 4.0;
            let count = (area / 45.0).max(half.max_element() * 2.0 * per_100 * 2.5 / 100.0);
            strollers_in(
                world,
                "orath.lamp_market",
                (lo + hi) * 0.5,
                half,
                None,
                count.round() as u32,
            );
            engine::core::log::info!(
                "orath: {} shoppers in the Lamp Market ({:.0} by {:.0} m)",
                count.round(),
                half.x * 2.0,
                half.y * 2.0
            );
        }
    }

    /// Strollers round the Shared Ring under the Crown, along every street's lane between its
    /// two rows, and along the Outer Round's two lanes, about `per_100` to a hundred metres.
    pub(crate) fn lanes(world: &mut World, per_100: f64) {
        if per_100 <= 0.0 {
            return;
        }
        // Inner and outer edge of each lane, its height and how busy it is.
        let mut strips = vec![(CROWN_R + 3.0, CROWN_R + 16.0, CROWN_Y, 1.5)];
        for &(r, y) in &STREETS[1..] {
            strips.push((r - 14.6, r - 9.8, y, 1.0));
        }
        let last = STREETS[STREETS.len() - 1].0;
        strips.push((last + 16.0, last + 19.5, ROUND_Y, 1.2));
        strips.push((WALL_R - 17.5, WALL_R - 13.0, ROUND_Y, 1.2));
        let mut total = 0;
        for (k, &(inner, outer, y, busy)) in strips.iter().enumerate() {
            let mid = (inner + outer) * 0.5;
            for (j, (from, to)) in stretches(1.5).into_iter().enumerate() {
                let long = (to - from).to_radians() * mid;
                // By the Lamp Market (inside the East Gate) the Round is busier still.
                let market = if y == ROUND_Y && ((from + to) * 0.5 - 90.0).abs() < 45.0 {
                    1.5
                } else {
                    1.0
                };
                let count = (long * per_100 * busy * market / 100.0).round() as u32;
                if count == 0 {
                    continue;
                }
                total += count;
                strollers(
                    world,
                    &format!("orath.lane.{k}.{j}"),
                    y,
                    (inner, outer),
                    (from, to),
                    count,
                );
            }
        }
        engine::core::log::info!("orath: {total} strollers in the lanes");
    }
}

/// Keth Veyra's people: the terraces of the Wet Face bay by bay, the crest, the steps of the
/// gorge's sides and the high ground over them, Lowgate on the north bank and Dry Foot's
/// market downstream as floors, and lanes of strollers along each. +X is west, +Z north.
pub(crate) mod keth {
    use super::*;
    use crate::shots_keth_veyra::{
        CREST_W, CREST_X, CREST_Y, FLOOR_Y, HALF, House, RISE, RIVER_HALF, SIDE_DEEP, SIDES,
        SPILLS, STEPS, bays, step_top, step_x,
    };

    /// What a kind of Keth Veyra's building is for, and a workshop's trade.
    fn use_of(kind: &str) -> Option<(Use, &'static str)> {
        Some(match kind {
            "harness_workshop" | "old_harness_house" => (Use::Workshop, "saddler"),
            "forge" => (Use::Workshop, "smith"),
            "animal_pens" => (Use::Workshop, ""),
            "fodder_store" => (Use::Warehouse, ""),
            "infirmary" | "keeper_hall" => (Use::Hall, ""),
            // A stall in a row has no room behind it; Dry Foot's are the market's stalls.
            "fruit_stall" => return None,
            "tavern" => (Use::Tavern, ""),
            _ => (Use::Home, ""),
        })
    }

    /// The far end of the gorge's steps from the dam, and of the high ground: where the
    /// gorge's sides end their climb.
    fn end() -> f64 {
        HALF + SIDE_DEEP * SIDES as f64
    }

    /// The north edge of the gorge's step `j` on `side` (1 north, -1 south) and its far edge.
    fn side_step(side: f64, j: i32) -> (f64, f64) {
        let near = HALF + SIDE_DEEP * j as f64;
        let (a, b) = (side * near, side * (near + SIDE_DEEP));
        (a.min(b), a.max(b))
    }

    /// The far end (downstream) of the houses on the gorge's step `j` on `side`.
    fn side_reach(side: f64, j: i32) -> f64 {
        (if side > 0.0 { 420.0 } else { 300.0 }) - 14.0 * j as f64
    }

    /// Where Dry Foot's lamp stalls stand.
    const DRY_FOOT: DVec3 = DVec3::new(440.0, FLOOR_Y + 0.3, -170.0);

    /// The plan: `share` homes in a hundred lived in, at most `most` people.
    pub(crate) fn plan(world: &mut World, houses: &[House], share: u64, most: usize) -> TownPlan {
        let mut plan = TownPlan {
            town: "keth".into(),
            seed: 0x4e7a,
            most,
            ..Default::default()
        };
        // The terraces of the face, bay by bay; the end bays run on to the gorge's sides.
        for k in 0..STEPS {
            let end = HALF + SIDE_DEEP * (k + 1) as f64 - 3.0;
            for (z0, z1) in bays(end) {
                floor_box(
                    &mut plan,
                    (step_x(k + 1) + 0.4, step_x(k) - 0.4),
                    (z0 + 0.3, z1 - 0.3),
                    step_top(k),
                );
            }
        }
        // The crest, and the high ground either side over the gorge (with its last step).
        floor_box(
            &mut plan,
            (CREST_X - CREST_W + 0.3, CREST_X - 0.3),
            (-end() + 1.0, end() - 1.0),
            CREST_Y,
        );
        for side in [1.0, -1.0] {
            let (z0, z1) = side_step(side, SIDES - 1);
            let (z0, z1) = if side > 0.0 {
                (z0, end() + 50.0)
            } else {
                (-end() - 50.0, z1)
            };
            floor_box(&mut plan, (30.0, 310.0), (z0, z1), CREST_Y);
            // The steps of the gorge's sides that Lowgate and the south bank climb.
            for j in 0..SIDES - 1 {
                let (z0, z1) = side_step(side, j);
                floor_box(
                    &mut plan,
                    (100.0, side_reach(side, j) + 6.0),
                    (z0 + 0.3, z1 - 0.3),
                    RISE * (j + 1) as f64,
                );
            }
        }
        // Lowgate's paving and its quay; Dry Foot.
        floor_box(&mut plan, (142.5, 399.5), (99.3, 244.7), FLOOR_Y + 0.3);
        floor_box(&mut plan, (141.0, 399.0), (RIVER_HALF + 1.5, 99.0), 2.2);
        floor_box(&mut plan, (350.5, 499.5), (-224.5, -95.5), FLOOR_Y + 0.3);
        let mut buildings: Vec<Building> = houses
            .iter()
            .map(|h| Building {
                kind: h.name,
                at: h.at,
                yaw: h.yaw,
                size: h.size,
            })
            .collect();
        // The Broken Halter, Dry Foot's inn, looking up at the dam.
        let mut q = world.query::<(&Name, &Transform)>();
        buildings.extend(
            q.iter(world)
                .filter(|(n, t)| {
                    n.as_str().starts_with("tavern") && t.translation.distance(DRY_FOOT) < 90.0
                })
                .map(|(_, t)| Building {
                    kind: "tavern",
                    at: t.translation,
                    yaw: PI * 0.5,
                    size: [15.5, 11.0, 9.2],
                }),
        );
        super::houses(&mut plan, &buildings, use_of, share);
        // Dry Foot's inspected market: its lamp stalls.
        plan.stalls = stalls_in_world(world, DRY_FOOT, 60.0);
        if let Some(middle) = super::busiest(&plan.stalls) {
            plan.yards.push(PlanYard {
                name: MARKET_ROOM.into(),
                centre: middle,
                half: DVec2::splat(14.0),
                yaw: 0.0,
                crowd: 36,
            });
        }
        plan
    }

    /// People Keth Veyra (`KETH_PEOPLE` homes in a hundred; at most `KETH_MOST`, 400), and
    /// its lanes (`KETH_STROLL` strollers to 100 m, 24).
    pub(crate) fn people(world: &mut World, houses: &[House]) {
        let share = super::share("KETH_PEOPLE");
        if share == 0 {
            return;
        }
        let most = std::env::var("KETH_MOST")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(400);
        let plan = plan(world, houses, share, most);
        engine::core::log::info!(
            "keth: plan of {} houses, {} stalls, {} floors",
            plan.houses.len(),
            plan.stalls.len(),
            plan.walks.len()
        );
        super::people(world, &plan);
        let per_100 = std::env::var("KETH_STROLL")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(24.0);
        lanes(world, per_100);
    }

    /// Strollers in the lane before every terrace's houses, on the crest road between the
    /// gate wheels, along the gorge's steps and the high ground, in Lowgate's streets and on
    /// its quay front and in Dry Foot's market, about `per_100` to a hundred metres.
    pub(crate) fn lanes(world: &mut World, per_100: f64) {
        if per_100 <= 0.0 {
            return;
        }
        let mut strips: Vec<Strip> = Vec::new();
        for k in 0..STEPS {
            let end = HALF + SIDE_DEEP * (k + 1) as f64 - 3.0;
            for (i, (z0, z1)) in bays(end).into_iter().enumerate() {
                // The middle bays, under the Gateworks, are the busiest.
                let busy = if i == 2 || i == 3 { 2.2 } else { 1.4 };
                strips.push((
                    format!("keth.terrace.{k}.{i}"),
                    (step_x(k + 1) + 11.9, step_x(k) - 1.0),
                    // Clear of the spillways' buttresses, whose sloping tops meet the
                    // terraces at the bays' ends.
                    (z0 + 3.5, z1 - 3.5),
                    step_top(k),
                    busy,
                ));
            }
        }
        // The crest road: from the Keepers' Rise to the first gate, and between the gates
        // of the south half (where its shops and stalls are), clear of the gate wheels; at
        // the north end before the keepers' lofts.
        let (east, west) = (CREST_X - CREST_W, CREST_X);
        strips.push((
            "keth.crest.rise".into(),
            (east + CREST_W * 0.55, west - 0.8),
            (-end() + 4.0, -238.0),
            CREST_Y,
            1.0,
        ));
        for pair in SPILLS.windows(2).take(2) {
            let ((a, wa), (b, wb)) = (pair[0], pair[1]);
            strips.push((
                format!("keth.crest.{a}"),
                (east + 8.5, west - 0.8),
                (a + wa * 0.5 + 23.0, b - wb * 0.5 - 23.0),
                CREST_Y,
                1.8,
            ));
        }
        strips.push((
            "keth.crest.lofts".into(),
            (east + 15.6, west - 0.8),
            (274.0, end() - 10.0),
            CREST_Y,
            0.8,
        ));
        // The gorge's steps, before their houses, and the high ground's two streets.
        for side in [1.0, -1.0] {
            for j in 0..SIDES - 1 {
                let (z0, z1) = side_step(side, j);
                // The river side of the step: the houses' fronts face it. Its edge has no
                // parapet, so the lane keeps well off it (jostled at the lip, the crowd's
                // bodies push one another over).
                let (z0, z1) = if side > 0.0 {
                    (z0 + 3.0, z0 + 5.4)
                } else {
                    (z1 - 5.4, z1 - 3.0)
                };
                strips.push((
                    format!("keth.gorge.{}.{j}", side as i32),
                    (114.0, side_reach(side, j)),
                    (z0, z1),
                    RISE * (j + 1) as f64,
                    0.4,
                ));
            }
            for (r, (near, far, reach)) in [(1.5, 10.5, 300.0), (21.5, 34.5, 240.0)]
                .into_iter()
                .enumerate()
            {
                let (a, b) = (side * (end() + near), side * (end() + far));
                strips.push((
                    format!("keth.high.{}.{r}", side as i32),
                    (44.0, reach),
                    (a.min(b), a.max(b)),
                    CREST_Y,
                    0.5,
                ));
            }
        }
        // Lowgate: the quay and its front (a short step down to the paving), the streets
        // across either end of its blocks, and the street between each block and the next.
        let low = FLOOR_Y + 0.3;
        strips.push((
            "keth.lowgate.quay".into(),
            (148.0, 396.0),
            (RIVER_HALF + 5.0, 103.2),
            low,
            3.2,
        ));
        for (end, (x0, x1)) in [("east", (143.5, 150.5)), ("west", (389.0, 398.5))] {
            strips.push((
                format!("keth.lowgate.{end}"),
                (x0, x1),
                (104.0, 243.0),
                low,
                1.0,
            ));
        }
        for (j, (north_row, south_row)) in [
            (116.5, 134.0),
            (142.5, 160.0),
            (168.5, 186.0),
            (194.5, 212.0),
            (220.5, 238.0),
        ]
        .into_iter()
        .enumerate()
        {
            strips.push((
                format!("keth.lowgate.{j}"),
                (154.0, 394.0),
                (north_row + 5.0, south_row - 5.0),
                low,
                1.2,
            ));
        }
        // Dry Foot's market, between the Broken Halter and the caravans' camp.
        strips.push((
            "keth.dry_foot".into(),
            (408.0, 468.0),
            (-205.0, -110.0),
            low,
            2.6,
        ));
        let mut total = 0;
        for (name, (x0, x1), (z0, z1), y, busy) in strips {
            if x1 - x0 < 1.0 || z1 - z0 < 1.0 {
                continue;
            }
            let long = (x1 - x0).max(z1 - z0);
            let count = (long * per_100 * busy / 100.0).round() as u32;
            if count == 0 {
                continue;
            }
            total += count;
            strollers_in(
                world,
                &name,
                DVec3::new((x0 + x1) * 0.5, y, (z0 + z1) * 0.5),
                DVec2::new((x1 - x0) * 0.5, (z1 - z0) * 0.5),
                None,
                count,
            );
        }
        engine::core::log::info!("keth: {total} strollers in the lanes");
    }
}

/// The Second City's people: the whole of the lower city's paving and the decks of the Eaves
/// (the roof street either side, its platforms and bridges, the Hollow Market and the Moon
/// Runs) as floors; strollers on the boulevard's pavements, the back streets and cross
/// streets, the Arcades, the Courts' square and the harbour below, and along the roof street,
/// the Red Exchange's square, the Hollow Market and the Moon Runs above. +X is west.
pub(crate) mod second {
    use super::*;
    use crate::shots_second_city::{
        ARCADE_Z, ARCADES, BACK, BLVD, BRIDGES, CROSS, DECK_W, DECK_Y, DECK_Z, G, House, QUAY_X,
        RUN_X, RUNS, UP_FRONT, WALL_N, WALL_S, WALL_X, WEST_END, blocks,
    };

    /// What a kind of the Second City's building is for, and a workshop's trade.
    fn use_of(kind: &str) -> Option<(Use, &'static str)> {
        Some(match kind {
            "curio_shop" | "arcade_shops" => (Use::Shop, ""),
            "eaves_tavern" => (Use::Tavern, ""),
            "sail_loft" => (Use::Workshop, ""),
            "tannery" => (Use::Workshop, "tanner"),
            "harbour_warehouse" => (Use::Warehouse, ""),
            _ => (Use::Home, ""),
        })
    }

    /// The Hollow Market's deck over the Arcades: its middle, width and ends.
    fn market() -> (f64, f64, (f64, f64)) {
        (150.0, 24.0, (ARCADES[0] - 19.5, BRIDGES[2] + 3.0))
    }

    /// The plan: `share` homes in a hundred lived in, at most `most` people.
    pub(crate) fn plan(world: &mut World, houses: &[House], share: u64, most: usize) -> TownPlan {
        let mut plan = TownPlan {
            town: "second".into(),
            seed: 0x5ec0,
            most,
            ..Default::default()
        };
        // The lower city, wall to quay.
        floor_box(
            &mut plan,
            (WALL_X + 2.0, QUAY_X - 0.5),
            (WALL_S + 2.0, WALL_N - 2.0),
            G,
        );
        // The Eaves: the deck in each court, the platforms over Court Street, the bridges,
        // the way up to the Hollow Market and its deck, and the Moon Runs.
        let (east, west) = (WALL_X + 6.0, WEST_END - 4.0);
        let half = DECK_W * 0.5;
        for side in [1.0, -1.0] {
            let (a, b) = (side * (DECK_Z - half), side * (DECK_Z + half));
            floor_box(&mut plan, (east, west), (a.min(b), a.max(b)), DECK_Y);
        }
        for (x0, x1) in blocks(CROSS[1] + 6.0, west) {
            floor_box(&mut plan, (x0, x1), (DECK_Z + half, BACK + 1.0), DECK_Y);
        }
        for b in BRIDGES {
            floor_box(
                &mut plan,
                (b - 2.6, b + 2.6),
                (-(DECK_Z - half), DECK_Z - half),
                DECK_Y,
            );
        }
        let (mz, mw, (mx0, mx1)) = market();
        let spur = BRIDGES[2];
        floor_box(
            &mut plan,
            (spur - 2.9, spur + 2.9),
            (DECK_Z + half, mz - mw * 0.5),
            DECK_Y,
        );
        floor_box(
            &mut plan,
            (mx0, mx1),
            (mz - mw * 0.5, mz + mw * 0.5),
            DECK_Y,
        );
        for z in RUNS {
            floor_box(&mut plan, RUN_X, (z - 9.0, z + 9.0), DECK_Y);
        }
        let buildings: Vec<Building> = houses
            .iter()
            .map(|h| Building {
                kind: h.name,
                at: h.at,
                yaw: h.yaw,
                size: h.size,
            })
            .collect();
        super::houses(&mut plan, &buildings, use_of, share);
        // The stalls of the Hollow Market and the roof street, and the fish market on the
        // harbour square; the market is where they stand thickest.
        plan.stalls = stalls_in_world(world, DVec3::new(0.0, G, 0.0), 420.0);
        // The market's crowd keeps to the Hollow Market's deck, in the aisle between its two
        // rows of stalls, about the busiest of them.
        if let Some(middle) = super::busiest(&plan.stalls) {
            let x = middle.x.clamp(mx0 + 34.0, mx1 - 34.0);
            plan.yards.push(PlanYard {
                name: MARKET_ROOM.into(),
                centre: DVec3::new(x, DECK_Y, mz - 6.3),
                half: DVec2::new(30.0, 4.5),
                yaw: 0.0,
                crowd: 40,
            });
        }
        plan
    }

    /// People the Second City (`SECOND_PEOPLE` homes in a hundred; at most `SECOND_MOST`,
    /// 400), and its streets (`SECOND_STROLL` strollers to 100 m, 24).
    pub(crate) fn people(world: &mut World, houses: &[House]) {
        let share = super::share("SECOND_PEOPLE");
        if share == 0 {
            return;
        }
        let most = std::env::var("SECOND_MOST")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(400);
        let plan = plan(world, houses, share, most);
        engine::core::log::info!(
            "second: plan of {} houses, {} stalls, {} floors",
            plan.houses.len(),
            plan.stalls.len(),
            plan.walks.len()
        );
        super::people(world, &plan);
        let per_100 = std::env::var("SECOND_STROLL")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(24.0);
        lanes(world, per_100);
    }

    /// The strollers of the streets below and of the roof street above, about `per_100` to a
    /// hundred metres.
    pub(crate) fn lanes(world: &mut World, per_100: f64) {
        if per_100 <= 0.0 {
            return;
        }
        // Each lane: its name, x and z spans, height and how busy it is.
        let mut strips: Vec<Strip> = Vec::new();
        let mut push = |name: String, x: (f64, f64), z: (f64, f64), y: f64, busy: f64| {
            strips.push((name, x, z, y, busy));
        };
        // Below: the boulevard's pavements, Court Street and Tallow Lane, block by block.
        for (j, (x0, x1)) in blocks(WALL_X + 12.0, WEST_END).into_iter().enumerate() {
            for (k, side) in [1.0, -1.0].into_iter().enumerate() {
                let (a, b) = (side * (BLVD - 4.4), side * (BLVD - 0.6));
                push(
                    format!("second.boulevard.{j}.{k}"),
                    (x0 + 1.0, x1 - 1.0),
                    (a.min(b), a.max(b)),
                    G,
                    1.8,
                );
                let (a, b) = (side * (BACK + 1.2), side * (BACK + 10.8));
                push(
                    format!("second.back.{j}.{k}"),
                    (x0, x1),
                    (a.min(b), a.max(b)),
                    G,
                    0.9,
                );
            }
        }
        // The cross streets, between the boulevard and the back streets.
        for (j, c) in CROSS.into_iter().enumerate() {
            for (k, side) in [1.0, -1.0].into_iter().enumerate() {
                let (a, b) = (side * (BLVD + 0.5), side * (BACK - 0.5));
                push(
                    format!("second.cross.{j}.{k}"),
                    (c - 4.5, c + 4.5),
                    (a.min(b), a.max(b)),
                    G,
                    0.7,
                );
            }
        }
        // Lampward's two streets, the Arcades' covered streets, the square before the Hall of
        // Magistrates, and the harbour: its quay, the square at the boulevard's end and the
        // street between the warehouses and the net rows.
        for (j, (a, b)) in [(-139.5, -128.5), (-191.5, -180.5)].into_iter().enumerate() {
            push(
                format!("second.lampward.{j}"),
                (WALL_X + 14.0, WEST_END),
                (a, b),
                G,
                0.8,
            );
        }
        for (j, c) in ARCADES.into_iter().enumerate() {
            push(
                format!("second.arcade.{j}"),
                (c - 3.2, c + 3.2),
                (ARCADE_Z.0 + 2.0, ARCADE_Z.1 - 2.0),
                G,
                1.8,
            );
        }
        push(
            "second.courts".into(),
            (24.0, 120.0),
            (BACK + 14.0, BACK + 42.0),
            G,
            1.0,
        );
        push(
            "second.quay".into(),
            (QUAY_X - 22.0, QUAY_X - 3.0),
            (WALL_S + 14.0, WALL_N - 14.0),
            G,
            1.2,
        );
        push(
            "second.harbour_square".into(),
            (WEST_END + 4.0, QUAY_X - 28.0),
            (-30.0, 16.0),
            G,
            1.8,
        );
        for (k, (a, b)) in [(34.0, WALL_N - 12.0), (WALL_S + 12.0, -34.0)]
            .into_iter()
            .enumerate()
        {
            push(
                format!("second.net_rows.{k}"),
                (210.8, 223.2),
                (a, b),
                G,
                0.7,
            );
        }
        // Above: the roof street either side, between its bridges; the Red Exchange's
        // square; the bridges; the Hollow Market; the Moon Runs.
        let (east, west) = (WALL_X + 8.0, WEST_END - 6.0);
        let mut cuts: Vec<f64> = vec![east];
        cuts.extend(
            BRIDGES
                .iter()
                .rev()
                .copied()
                .filter(|b| *b > east && *b < west),
        );
        cuts.push(west);
        for (j, pair) in cuts.windows(2).enumerate() {
            for (k, side) in [1.0, -1.0].into_iter().enumerate() {
                let (a, b) = (
                    side * (DECK_Z - DECK_W * 0.5 + 2.0),
                    side * (UP_FRONT - 0.6),
                );
                push(
                    format!("second.eaves.{j}.{k}"),
                    (pair[0] + 3.0, pair[1] - 3.0),
                    (a.min(b), a.max(b)),
                    DECK_Y,
                    2.0,
                );
            }
        }
        let mid = (CROSS[0] + CROSS[1]) * 0.5;
        push(
            "second.exchange".into(),
            (mid - 12.0, mid + 12.0),
            (DECK_Z + 3.0, DECK_Z + 13.0),
            DECK_Y,
            2.0,
        );
        for (j, b) in BRIDGES.into_iter().enumerate() {
            push(
                format!("second.bridge.{j}"),
                (b - 1.6, b + 1.6),
                (-(DECK_Z - DECK_W * 0.5 - 1.0), DECK_Z - DECK_W * 0.5 - 1.0),
                DECK_Y,
                0.5,
            );
        }
        let (mz, _, (mx0, mx1)) = market();
        push(
            "second.hollow_market".into(),
            (mx0 + 3.0, mx1 - 3.0),
            (mz - 10.5, mz + 1.4),
            DECK_Y,
            2.6,
        );
        for (j, z) in RUNS.into_iter().enumerate() {
            push(
                format!("second.moon_run.{j}"),
                (RUN_X.0 + 4.0, RUN_X.1 - 4.0),
                (z - 5.5, z + 5.5),
                DECK_Y,
                0.8,
            );
        }
        let mut total = 0;
        for (name, (x0, x1), (z0, z1), y, busy) in strips {
            if x1 - x0 < 1.0 || z1 - z0 < 1.0 {
                continue;
            }
            let long = (x1 - x0).max(z1 - z0);
            let count = (long * per_100 * busy / 100.0).round() as u32;
            if count == 0 {
                continue;
            }
            total += count;
            strollers_in(
                world,
                &name,
                DVec3::new((x0 + x1) * 0.5, y, (z0 + z1) * 0.5),
                DVec2::new((x1 - x0) * 0.5, (z1 - z0) * 0.5),
                None,
                count,
            );
        }
        engine::core::log::info!("second: {total} strollers in the lanes");
    }
}
