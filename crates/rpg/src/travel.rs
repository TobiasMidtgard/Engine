//! Travel (G12, engine-design/rpg-gap-plan/travel-rpg.md): where the player can go, how long
//! the road takes, and what can stop them on it.
//!
//! * **Waystations** ([`Waystation`], put by the game at its signposts): a name, a region, how
//!   far along the road they are (`road_km`, the lore's distances, not a compressed world's
//!   metres), how far off it (`side_km`), how dangerous the road there is and what waits on it.
//! * **Found by walking near** ([`DISCOVER_M`]): known ones are kept on the player
//!   ([`Travels`], saved); each found says so and teaches a little.
//! * **From a signpost to any known one** (the Witcher's rule): not in a fight, not down, not
//!   carrying more than the body can. The hours are the road's km at a walk ([`WALK_KMH`]), or
//!   at a horse's pace while riding ([`crate::horses::RIDE_KMH`]); the world lives them
//!   (wages, shops, the sun).
//! * **Waylaid** (Kingdom Come's encounters): a seeded roll per trip, from the road's danger,
//!   the hours on it (night counts double) and how many walk together, says whether something
//!   waits on the road and where. The trip stops there; the game puts what waits in front of
//!   the player.
//!
//! The game moves the bodies and darkens the screen; [`travel`] decides and lets the hours
//! pass.

use engine_core::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::RpgEvent;
use crate::api::{arg_str, bump, push_events, who};
use crate::items::CharacterStats;
use crate::reputation::game_hours;
use crate::stats::Progress;

/// A waystation becomes known within this of its signpost (m).
pub const DISCOVER_M: f64 = 18.0;
/// A trip sets out from a signpost within this (m).
pub const SET_OUT_M: f64 = 12.0;
/// Walking pace on a road, km an hour.
pub const WALK_KMH: f64 = 4.5;
/// The chance of being waylaid per hour on a road of danger 1 by day ...
pub const PER_HOUR: f64 = 0.22;
/// ... this many times that by night ([`NIGHT_FROM`] to [`NIGHT_TO`]) ...
pub const NIGHT_MULT: f64 = 2.0;
pub const NIGHT_FROM: f64 = 21.0;
pub const NIGHT_TO: f64 = 5.0;
/// ... and this much less for each who walks with the player.
pub const COMPANY_MULT: f64 = 0.75;
/// Character experience for a waystation found.
pub const FOUND_XP: f32 = 6.0;
/// What can stop a trip on the road.
pub const STOPS: [&str; 2] = ["wolves", "bandits"];

/// A place the player can travel to and from (on the game's signpost).
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Waystation {
    /// The story's place id ("halfbell").
    pub id: String,
    pub name: String,
    pub region: String,
    /// How far along the road, km (the lore's distances).
    pub road_km: f64,
    /// How far off the road, km.
    pub side_km: f64,
    /// 0 (safe as a market) .. 1 (wolf country).
    pub danger: f32,
    /// What may stop a trip on the road here: wolves, bandits ([`STOPS`]; nothing, no risk).
    pub waits: Vec<String>,
}

/// What the player knows of the roads. Saved.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Travels {
    /// Waystation ids found, in the order found.
    pub known: Vec<String>,
    pub trips: u32,
    pub waylaid: u32,
    /// A story's ambush waiting on the player's next trip (there, or anywhere).
    pub ambush: Option<Ambush>,
}

impl Travels {
    pub fn knows(&self, id: &str) -> bool {
        self.known.iter().any(|k| k == id)
    }
}

/// An ambush a story armed (`rpg.ambush`): it waylays the next trip to `to` (any trip without
/// one) `along` the way, whatever the roll or an escort, and is spent.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Ambush {
    /// A waystation id (or name); none: the next trip anywhere.
    pub to: Option<String>,
    /// What waits: bandits, wolves.
    pub kind: String,
    /// How far along, 0..1.
    pub along: f64,
}

impl Ambush {
    pub fn waits_on(&self, dest: &Waystation) -> bool {
        self.to
            .as_deref()
            .is_none_or(|t| t == dest.id || dest.name.eq_ignore_ascii_case(t))
    }
}

/// A trip as planned (and as it went).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Trip {
    pub from: String,
    pub to: String,
    pub km: f64,
    pub hours: f64,
    /// Game hour of day it would end (0..24).
    pub arrive_hour: f64,
    /// Hours of it in the dark.
    pub night_hours: f64,
    /// The chance of being waylaid, 0..1.
    pub risk: f64,
    /// Waylaid: how far along (0..1) and by what.
    pub waylaid: Option<(f64, String)>,
}

pub(crate) fn fnv(parts: &[&str]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for p in parts {
        for b in p.bytes().chain(std::iter::once(0xff)) {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}

/// Three numbers in 0..1 from a seed (splitmix64).
pub(crate) fn rolls(seed: u64) -> (f64, f64, f64) {
    let mut s = seed;
    let mut next = || {
        s = s.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = s;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    };
    (next(), next(), next())
}

pub(crate) fn is_night(hour: f64) -> bool {
    let h = hour.rem_euclid(24.0);
    !(NIGHT_TO..NIGHT_FROM).contains(&h)
}

/// The words for an hour of the day ("at dusk").
pub fn hour_words(hour: f64) -> &'static str {
    match hour.rem_euclid(24.0) {
        h if h < 5.0 => "in the dead of night",
        h if h < 7.0 => "at dawn",
        h if h < 11.0 => "in the morning",
        h if h < 14.0 => "about noon",
        h if h < 18.0 => "in the afternoon",
        h if h < 21.0 => "at dusk",
        _ => "after dark",
    }
}

/// What waited on the road, for a toast's start ("Wolves").
pub fn waylaid_words(kind: &str) -> &'static str {
    match kind {
        "wolves" => "Wolves",
        "bandits" => "Robbers",
        _ => "Trouble",
    }
}

/// The risk in words.
pub fn risk_words(risk: f64) -> &'static str {
    match risk {
        r if r < 0.08 => "A quiet road",
        r if r < 0.2 => "Keep your eyes open",
        r if r < 0.4 => "Trouble is often met",
        _ => "Few walk it unharmed",
    }
}

/// Hours in words ("an hour and forty minutes", "two and a half hours"), to ten minutes.
pub fn hours_words(hours: f64) -> String {
    let mins = (hours.max(0.0) * 6.0).round() as i64 * 10;
    let (h, m) = (mins / 60, mins % 60);
    let hp = match h {
        1 => "an hour".to_string(),
        n => format!("{} hours", number(n)),
    };
    match (h, m) {
        (0, 0) => "a few minutes".into(),
        (0, m) => format!("{} minutes", number(m)),
        (_, 0) => hp,
        (1, 30) => "an hour and a half".into(),
        (h, 30) => format!("{} and a half hours", number(h)),
        (_, m) => format!("{hp} and {} minutes", number(m)),
    }
}

fn number(n: i64) -> String {
    const WORDS: [&str; 13] = [
        "no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        "eleven", "twelve",
    ];
    match n {
        0..=12 => WORDS[n as usize].into(),
        20 => "twenty".into(),
        30 => "thirty".into(),
        40 => "forty".into(),
        50 => "fifty".into(),
        n => n.to_string(),
    }
}

/// The waystations placed in the world, by id (the first of each).
pub fn stations(world: &mut World) -> Vec<(Entity, Waystation)> {
    let mut q = world.query::<(Entity, &Waystation)>();
    let mut out: Vec<(Entity, Waystation)> = Vec::new();
    for (e, w) in q.iter(world) {
        if !out.iter().any(|(_, o)| o.id == w.id) {
            out.push((e, w.clone()));
        }
    }
    out.sort_by(|a, b| {
        a.1.road_km
            .total_cmp(&b.1.road_km)
            .then(a.1.id.cmp(&b.1.id))
    });
    out
}

/// The waystation whose signpost the player stands by, if any.
pub fn here(world: &mut World, player: Entity) -> Option<Waystation> {
    let at = world.get::<GlobalTransform>(player)?.translation();
    let mut q = world.query::<(&Waystation, &GlobalTransform)>();
    q.iter(world)
        .map(|(w, g)| (g.translation().distance(at), w.clone()))
        .filter(|(d, _)| *d <= SET_OUT_M)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|x| x.1)
}

/// The trip from `a` to `b` leaving at game hour `now_h` with `company` walking along, and its
/// roll from `seed`.
pub fn plan(
    a: &Waystation,
    b: &Waystation,
    all: &[Waystation],
    now_h: f64,
    company: usize,
    seed: u64,
) -> Trip {
    plan_at(a, b, all, now_h, company, seed, WALK_KMH)
}

/// [`plan`] at `kmh` km an hour (a horse's pace).
pub fn plan_at(
    a: &Waystation,
    b: &Waystation,
    all: &[Waystation],
    now_h: f64,
    company: usize,
    seed: u64,
    kmh: f64,
) -> Trip {
    let km = (a.road_km - b.road_km).abs() + a.side_km + b.side_km;
    let hours = km / kmh.max(0.5);
    // The road passes every waystation between: the worst of them is the road's danger, and
    // what waits at any of them may wait on it.
    let (lo, hi) = (a.road_km.min(b.road_km), a.road_km.max(b.road_km));
    let between: Vec<&Waystation> = all
        .iter()
        .filter(|w| w.road_km >= lo - 1e-6 && w.road_km <= hi + 1e-6)
        .chain([a, b])
        .collect();
    // What waits on the road: only what stops a trip (wolves, robbers).
    let mut waits: Vec<&str> = between
        .iter()
        .flat_map(|w| w.waits.iter().map(String::as_str))
        .filter(|w| STOPS.contains(w))
        .collect();
    waits.sort_unstable();
    waits.dedup();
    let danger = if waits.is_empty() {
        0.0
    } else {
        between
            .iter()
            .map(|w| f64::from(w.danger))
            .fold(0.0, f64::max)
    };
    let mut night_hours = 0.0;
    let steps = (hours * 12.0).ceil().max(1.0) as usize;
    for i in 0..steps {
        let t = now_h + hours * (i as f64 + 0.5) / steps as f64;
        if is_night(t) {
            night_hours += hours / steps as f64;
        }
    }
    let day_hours = hours - night_hours;
    let exposure = PER_HOUR * danger * (day_hours + night_hours * NIGHT_MULT);
    let risk = (1.0 - (-exposure * COMPANY_MULT.powi(company as i32)).exp()).clamp(0.0, 1.0);
    let (r, at, pick) = rolls(seed);
    let waylaid = (r < risk && !waits.is_empty()).then(|| {
        let f = 0.2 + 0.6 * at;
        // By night the beasts first; by day the robbers.
        let dark = is_night(now_h + hours * f);
        let first = if dark { "wolves" } else { "bandits" };
        let kind = if waits.len() > 1 && pick < 0.7 {
            first
        } else if waits.len() > 1 {
            waits.iter().copied().find(|w| *w != first).unwrap_or(first)
        } else {
            waits[0]
        };
        (f, kind.to_string())
    });
    Trip {
        from: a.id.clone(),
        to: b.id.clone(),
        km,
        hours,
        arrive_hour: (now_h + hours).rem_euclid(24.0),
        night_hours,
        risk,
        waylaid,
    }
}

/// Why the player can't set out now, in words.
pub fn why_not(world: &mut World, player: Entity) -> Option<String> {
    if crate::defeat::in_fight(world, player) {
        return Some("You can't travel in a fight.".into());
    }
    if world
        .get::<crate::defeat::Defeats>(player)
        .is_some_and(|d| d.down.is_some())
    {
        return Some("You're in no state to travel.".into());
    }
    if world
        .get::<CharacterStats>(player)
        .is_some_and(|s| s.overloaded)
    {
        return Some("You carry too much to travel.".into());
    }
    None
}

fn seed_of(world: &World, player: Entity, from: &str, to: &str) -> u64 {
    let trips = world.get::<Travels>(player).map_or(0, |t| t.trips);
    let minute = (game_hours(world) * 60.0).floor() as i64;
    fnv(&[from, to, &trips.to_string(), &minute.to_string()])
}

fn company(world: &World, player: Entity) -> usize {
    world
        .get::<crate::party::Party>(player)
        .map_or(0, |p| p.members.len())
}

/// Sets out from the signpost the player stands by for `to`: the hours pass (up to where they
/// were waylaid) and [`RpgEvent::Travelled`] says where to put them. `force` waylays the trip
/// (how far along, by what) whatever the roll: a story's ambush. Errors say why not.
pub fn travel(
    world: &mut World,
    player: Entity,
    to: &str,
    force: Option<(f64, String)>,
) -> Result<Trip, String> {
    travel_with(world, player, to, force, false)
}

/// [`travel`], `safe` under a bought escort or a safe conduct: no roll waylays it (a story's
/// `force` still does).
pub fn travel_with(
    world: &mut World,
    player: Entity,
    to: &str,
    force: Option<(f64, String)>,
    safe: bool,
) -> Result<Trip, String> {
    if let Some(why) = why_not(world, player) {
        return Err(why);
    }
    let from = here(world, player).ok_or("Find a signpost to set out from.")?;
    let all: Vec<Waystation> = stations(world).into_iter().map(|s| s.1).collect();
    let dest = all
        .iter()
        .find(|w| w.id == to || w.name.eq_ignore_ascii_case(to))
        .cloned()
        .ok_or_else(|| format!("No waystation '{to}'."))?;
    if dest.id == from.id {
        return Err(format!("You are at {} already.", dest.name));
    }
    let known = world
        .get::<Travels>(player)
        .is_some_and(|t| t.knows(&dest.id));
    if !known {
        return Err(format!("You haven't found the way to {} yet.", dest.name));
    }
    let now = game_hours(world);
    let seed = seed_of(world, player, &from.id, &dest.id);
    let pace = crate::horses::pace_kmh(world, player);
    let mut trip = plan_at(&from, &dest, &all, now, company(world, player), seed, pace);
    if safe {
        trip.waylaid = None;
    }
    // A story's armed ambush is its force on this trip, once.
    let armed = world
        .get::<Travels>(player)
        .and_then(|t| t.ambush.clone())
        .filter(|a| a.waits_on(&dest));
    let force = force.or_else(|| armed.as_ref().map(|a| (a.along, a.kind.clone())));
    if let Some((along, kind)) = force {
        trip.waylaid = Some((along.clamp(0.05, 0.95), kind));
    }
    let hours = trip
        .waylaid
        .as_ref()
        .map_or(trip.hours, |(f, _)| trip.hours * f);
    if hours > 0.0 && world.contains_resource::<engine_world::GameClock>() {
        world.write_message(engine_world::WaitRequest { hours });
    }
    {
        let mut t = world.get::<Travels>(player).cloned().unwrap_or_default();
        t.trips += 1;
        t.waylaid += u32::from(trip.waylaid.is_some());
        if armed.is_some() {
            t.ambush = None;
        }
        world.entity_mut(player).insert(t);
    }
    push_events(
        world,
        vec![RpgEvent::Travelled {
            who: player,
            from: from.id.clone(),
            to: dest.id.clone(),
            to_name: dest.name.clone(),
            hours,
            along: trip.waylaid.as_ref().map_or(1.0, |w| w.0),
            waylaid: trip.waylaid.as_ref().map(|w| w.1.clone()),
        }],
    );
    bump(world);
    Ok(trip)
}

/// Makes `id` known to the player (`found`: by walking there) and says so.
pub fn discover(world: &mut World, player: Entity, id: &str) -> bool {
    let Some(w) = stations(world)
        .into_iter()
        .find(|s| s.1.id == id)
        .map(|s| s.1)
    else {
        return false;
    };
    let mut t = world.get::<Travels>(player).cloned().unwrap_or_default();
    if t.knows(id) {
        return false;
    }
    t.known.push(id.to_string());
    world.entity_mut(player).insert(t);
    let mut events = vec![RpgEvent::Discovered {
        who: player,
        id: w.id.clone(),
        name: w.name.clone(),
        region: w.region.clone(),
    }];
    if let Some(mut p) = world.get_mut::<Progress>(player) {
        p.gain_xp(player, FOUND_XP, &mut events);
    }
    push_events(world, events);
    bump(world);
    true
}

/// Waystations become known as the player walks near (`Update`, every half second).
pub fn find(world: &mut World) {
    let players: Vec<(Entity, DVec3)> = {
        let mut q = world.query_filtered::<(Entity, &GlobalTransform), (
            With<Progress>,
            With<engine_world::Interactor>,
        )>();
        q.iter(world).map(|(e, g)| (e, g.translation())).collect()
    };
    if players.is_empty() {
        return;
    }
    let posts: Vec<(String, DVec3)> = {
        let mut q = world.query::<(&Waystation, &GlobalTransform)>();
        q.iter(world)
            .map(|(w, g)| (w.id.clone(), g.translation()))
            .collect()
    };
    for (p, at) in players {
        for (id, post) in &posts {
            let known = world.get::<Travels>(p).is_some_and(|t| t.knows(id));
            if !known && post.distance(at) <= DISCOVER_M {
                discover(world, p, id);
            }
        }
    }
}

/// Every half second.
pub fn find_now(time: Res<Time>, mut next: Local<f64>, posts: Query<(), With<Waystation>>) -> bool {
    let now = time.elapsed_secs_f64();
    if posts.is_empty() || now < *next {
        return false;
    }
    *next = now + 0.5;
    true
}

/// Every waystation as the player sees it from here: known, km and hours from the signpost
/// they stand by, risk, arrival hour.
pub fn waystations_json(world: &mut World, player: Entity) -> Value {
    let all: Vec<Waystation> = stations(world).into_iter().map(|s| s.1).collect();
    let from = here(world, player);
    let travels = world.get::<Travels>(player).cloned().unwrap_or_default();
    let now = game_hours(world);
    let n = company(world, player);
    let pace = crate::horses::pace_kmh(world, player);
    let list: Vec<Value> = all
        .iter()
        .map(|w| {
            let mut v = json!({
                "id": w.id, "name": w.name, "region": w.region, "road_km": w.road_km,
                "known": travels.knows(&w.id), "here": from.as_ref().is_some_and(|f| f.id == w.id),
            });
            if let Some(f) = from.as_ref().filter(|f| f.id != w.id) {
                let t = plan_at(f, w, &all, now, n, 0, pace);
                v["km"] = json!(t.km);
                v["hours"] = json!(t.hours);
                v["arrive_hour"] = json!(t.arrive_hour);
                v["risk"] = json!(t.risk);
                v["risk_words"] = json!(risk_words(t.risk));
                v["arrive_words"] = json!(hour_words(t.arrive_hour));
                v["hours_words"] = json!(hours_words(t.hours));
            }
            v
        })
        .collect();
    json!({"from": from.map(|f| f.id), "waystations": list, "why_not": why_not(world, player)})
}

/// Facts: known_<id>, waystations_known, trips, waylaid, ambush_armed.
pub fn facts(world: &mut World, player: Entity, f: &mut Map<String, Value>) {
    let t = world.get::<Travels>(player).cloned().unwrap_or_default();
    for k in &t.known {
        f.insert(format!("known_{k}"), json!(1));
    }
    f.insert("waystations_known".into(), json!(t.known.len()));
    f.insert("trips".into(), json!(t.trips));
    f.insert("waylaid".into(), json!(t.waylaid));
    f.insert("ambush_armed".into(), json!(u8::from(t.ambush.is_some())));
}

/// Arms (`Some`) or disarms (`None`) a story's ambush on the player's next trip.
pub fn arm_ambush(world: &mut World, player: Entity, ambush: Option<Ambush>) {
    let mut t = world.get::<Travels>(player).cloned().unwrap_or_default();
    t.ambush = ambush.map(|a| Ambush {
        along: a.along.clamp(0.05, 0.95),
        ..a
    });
    world.entity_mut(player).insert(t);
    bump(world);
}

fn ambush_json(world: &World, player: Entity) -> Value {
    match world.get::<Travels>(player).and_then(|t| t.ambush.clone()) {
        Some(a) => json!({"armed": true, "to": a.to, "kind": a.kind, "along": a.along}),
        None => json!({"armed": false}),
    }
}

pub fn register(app: &mut App) {
    use engine_world::SaveAppExt;
    app.register_component::<Waystation>(
        "A place to travel to and from (on a signpost): id, name, region, road_km (along the \
         road, the lore's km), side_km, danger 0..1, waits (what may stop a trip: wolves, \
         bandits).",
    )
    .register_component::<Travels>(
        "What the player knows of the roads: known waystation ids, trips, times waylaid.",
    )
    .save_component::<Travels>();
    app.register_api(
        "rpg.waystations",
        "Every waystation: {from (the signpost you stand by), why_not (why you can't set out), \
         waystations [{id, name, region, road_km, known, here, km, hours, hours_words, \
         arrive_hour, arrive_words, risk 0..1, risk_words}]}.",
        "{}",
        |world, args| {
            let p = who(world, &args)?;
            Ok(waystations_json(world, p))
        },
    )
    .register_api(
        "rpg.travel",
        "Sets out from the signpost the player stands by for a known waystation: {to}. The \
         hours pass (to where they were waylaid, if they were); an RpgEvent Travelled says \
         where the game puts them. A story's ambush: waylaid (wolves, bandits) and along \
         (0..1, default 0.5) stop it whatever the roll; safe: true (an escort, a safe conduct) \
         and no roll waylays it. Returns the trip {from, to, km, hours, arrive_hour, \
         night_hours, risk, waylaid [along, kind]}, or why not.",
        r#"{"to": "halfbell"}"#,
        |world, args| {
            let p = who(world, &json!({}))?;
            let to = arg_str(&args, "to")?.to_string();
            let force = args["waylaid"]
                .as_str()
                .map(|k| (args["along"].as_f64().unwrap_or(0.5), k.to_string()));
            let safe = args["safe"].as_bool().unwrap_or(false);
            let trip = travel_with(world, p, &to, force, safe)?;
            Ok(json!(trip))
        },
    )
    .register_api(
        "rpg.ambush",
        "Arms a story's ambush on the player's NEXT trip, which their travel screen starts: \
         {to (a waystation; left out: any trip), kind (bandits, wolves; default bandits), \
         along (0..1, default 0.6)}. It waylays that trip whatever the roll or an escort, then \
         is spent. {} says whether one is armed: {armed, to, kind, along}; {clear: true} \
         disarms it. Fact ambush_armed.",
        r#"{"to": "halfbell", "kind": "bandits", "along": 0.6}"#,
        |world, args| {
            let p = who(world, &json!({}))?;
            if args["clear"].as_bool() == Some(true) {
                arm_ambush(world, p, None);
            } else if ["to", "kind", "along"].iter().any(|k| !args[*k].is_null()) {
                let to = args["to"].as_str().map(str::to_string);
                if let Some(to) = &to {
                    let all = stations(world);
                    if !all.is_empty()
                        && !all
                            .iter()
                            .any(|(_, w)| w.id == *to || w.name.eq_ignore_ascii_case(to))
                    {
                        return Err(format!("No waystation '{to}'."));
                    }
                }
                let kind = args["kind"].as_str().unwrap_or("bandits").to_string();
                let along = args["along"].as_f64().unwrap_or(0.6);
                arm_ambush(world, p, Some(Ambush { to, kind, along }));
            }
            Ok(ambush_json(world, p))
        },
    )
    .register_api(
        "rpg.discover",
        "Makes a waystation known to the player: {id} (a story's map, a told way).",
        r#"{"id": "halfbell"}"#,
        |world, args| {
            let p = who(world, &json!({}))?;
            let id = arg_str(&args, "id")?.to_string();
            Ok(json!({"ok": true, "new": discover(world, p, &id)}))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ws(id: &str, km: f64, danger: f32, waits: &[&str]) -> Waystation {
        Waystation {
            id: id.into(),
            name: id.into(),
            road_km: km,
            danger,
            waits: waits.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn the_road_takes_its_km_at_a_walk_and_night_and_company_change_the_risk() {
        let farm = ws("farm", 0.0, 0.05, &["wolves"]);
        let halfbell = ws("halfbell", 7.0, 0.3, &["bandits"]);
        let mill = ws("mill", 11.0, 0.7, &["wolves"]);
        let all = vec![farm.clone(), halfbell.clone(), mill.clone()];
        let t = plan(&farm, &halfbell, &all, 10.0, 0, 1);
        assert!((t.hours - 7.0 / WALK_KMH).abs() < 1e-9);
        assert!((t.arrive_hour - (10.0 + t.hours)).abs() < 1e-9);
        assert_eq!(t.night_hours, 0.0);
        let by_night = plan(&farm, &halfbell, &all, 22.0, 0, 1);
        assert!(by_night.night_hours > 1.0);
        assert!(
            by_night.risk > t.risk * 1.6,
            "{} vs {}",
            by_night.risk,
            t.risk
        );
        let together = plan(&farm, &halfbell, &all, 10.0, 2, 1);
        assert!(together.risk < t.risk);
        // The mill's road passes Halfbell: the worst danger on it counts.
        let far = plan(&farm, &mill, &all, 10.0, 0, 1);
        assert!(far.risk > t.risk);
        // Over many seeds the roll comes up about as often as the risk says.
        let n = 2000;
        let hit = (0..n)
            .filter(|s| plan(&farm, &mill, &all, 10.0, 0, *s).waylaid.is_some())
            .count() as f64
            / n as f64;
        assert!((hit - far.risk).abs() < 0.05, "{hit} vs {}", far.risk);
        // By night only the beasts and the robbers wait.
        for s in 0..200 {
            if let Some((f, kind)) = plan(&farm, &mill, &all, 23.0, 0, s).waylaid {
                assert!((0.2..=0.8).contains(&f));
                assert!(kind == "wolves" || kind == "bandits", "{kind}");
            }
        }
        assert_eq!(hours_words(1.0 + 40.0 / 60.0), "an hour and forty minutes");
        assert_eq!(hours_words(2.5), "two and a half hours");
        assert_eq!(hours_words(0.33), "twenty minutes");
        assert_eq!(hours_words(3.0), "three hours");
        // A road nothing waits on is no risk, however dark.
        let market = ws("market", 0.0, 0.0, &[]);
        let lane = ws("lane", 1.0, 0.9, &[]);
        let quiet = plan(&market, &lane, &[market.clone(), lane.clone()], 23.0, 0, 3);
        assert_eq!(quiet.risk, 0.0);
        assert!(quiet.waylaid.is_none());
        assert_eq!(hour_words(19.5), "at dusk");
    }
}
