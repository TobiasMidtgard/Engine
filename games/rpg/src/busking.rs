//! Street players on the market square, the strollers who stand round them, and the hero's
//! chit in the hat.
//!
//! * **The square.** NPC AI's street players ([`engine_npc::busker`]) and its market crowds
//!   ([`engine_npc::crowd`]) never ran in the Valley: no player, no pitch, nobody strolling.
//!   [`build`] marks two pitches on the square's south side, between the benches and the corner
//!   oaks ([`PITCHES`], each facing the fountain, so the crowd gathers between), and
//!   [`strollers`] fills the square inside the stalls with townsfolk ([`STROLLERS`]) who come
//!   in twos and threes, look at the stalls and stop round a show, from early morning until
//!   the stalls shut ([`STROLL_H`]). They come and go only while the hero is away from the
//!   square ([`UNSEEN_M`]), so nobody pops in or out before their eyes; the rain sends them in
//!   by themselves.
//! * **The players** lodge at the tavern (a second bed in each room to let is theirs,
//!   [`LODGERS`]) and sit on the square's benches between sets ([`BENCHES`]): Wyn Quill the
//!   juggler and Yeva Tuck the puppeteer (STAND-IN names), whose striped booth stands at her
//!   pitch from before her first set. On a dry working day from ten, each in turn lays the hat,
//!   calls "Roll up!", plays, bows to the clapping and lets the hat go round. (NPC AI pairs
//!   players and pitches in the order of the players' ids and of the pitches' spots: theirs
//!   sort after the West End lane's two, Pell and Wat, whose pitches are marked first, so each
//!   keeps their own, [`PLAYERS`].)
//! * **The hero** claps with any show's crowd at the bow while standing still in its ring;
//!   the hat is the lane's ([`crate::street::toss`], "Toss a coin in the hat", at any show).
//!
//! The glove-puppet booth with the children packed in front and the juggler's cascade were
//! the market and fair entertainers of old Europe (Punch's booth in Covent Garden from 1662);
//! the hat went round when the show was done.

use engine::prelude::*;
use engine::world::animation::AnimationParams;
use engine::world::{GameClock, MoveIntent, SpotKind, UseSpot};
use engine_anim::build::humanoid as clip;
use engine_npc::busker::{Busking, GATHER_M, PITCH_KIND, Show};
use engine_npc::crowd::{CrowdAgent, CrowdArc, CrowdDistrict};
use engine_rpg::Belongings;

use crate::flow::hero;
use crate::stage::Site;
use crate::village::MARKET;

/// The players' beds' and bench seats' owner: the tavern's lodgers.
pub const LODGERS: &str = "tavern.lodgers";
/// The players' records: the juggler, the puppeteer (ids after the lane's players').
pub const PLAYERS: [&str; 2] = ["wyn", "yeva"];
/// The pitches' spots' names (the lane's are "westend pitch").
pub const PITCH_NAME: &str = "market pitch";
/// The pitches: angle round the fountain (degrees, the square's: −90 north, 90 south) and
/// distance (m). The south side has no stalls; the benches stand at 30 and 100 degrees 12.5 m
/// out, the corner oaks at 45 and 135 degrees 21 m out, the baker's stall at 160.
pub const PITCHES: [(f64, f64); 2] = [(65.0, 13.5), (140.0, 13.0)];
/// The benches the players sit on between sets (angle, distance), and how far before a seat's
/// middle its spot stands (the animation's: the seat that far behind the spot).
pub const BENCHES: [(f64, f64); 2] = [(30.0, 12.5), (100.0, 12.5)];
const SEAT_BACK_M: f64 = 0.38;
/// The bench seats' room (the players' day keeps about the square between sets).
pub const BENCH_ROOM: &str = "market.benches";
/// The strollers: how many, between these distances from the fountain (inside the stalls,
/// outside its basin), the hours they are about, and the colours they wear.
pub const STROLLERS: u32 = 14;
const STROLL_M: [f64; 2] = [5.5, 17.0];
pub const STROLL_H: [f64; 2] = [8.0, 18.5];
const CLOTH: [u32; 8] = [
    0x6b5a45, 0x7a6a52, 0x54483a, 0x5c4a3c, 0x4a5560, 0x6e4f3a, 0x59604a, 0x8a7a62,
];
/// They come and go only while the hero is this far from the square's middle (m).
pub const UNSEEN_M: f64 = 60.0;
/// The ways out: the square's four roads (angle), this far out (m).
const ROADS: [f64; 4] = [0.0, 90.0, 180.0, 270.0];
const EXIT_M: f64 = 34.0;
/// The paving's top over the square, in the Valley (m).
const PAVING: f64 = 0.2;
/// The hero stands still at this pace or less (the move key's length) to clap along.
const STILL: f32 = 0.1;

/// The hero clapping with a crowd at the bow (so only this module's clapping is stopped).
#[derive(Resource, Debug, Clone, Copy)]
struct Clapping;

/// The square's strollers' district.
#[derive(Component, Debug, Clone, Copy)]
struct MarketCrowd;

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn feet(world: &World, h: Entity) -> Option<DVec3> {
    world
        .get::<Transform>(h)
        .map(|t| t.translation - DVec3::Y * 0.95)
}

fn param(world: &mut World, e: Entity, name: &str, v: f32) {
    let mut p = world.get::<AnimationParams>(e).cloned().unwrap_or_default();
    if p.get(name) != v {
        p.set(name, v);
        world.entity_mut(e).insert(p);
    }
}

fn site(world: &World) -> Site {
    world.get_resource::<Site>().copied().unwrap_or_default()
}

/// A point round the fountain, world: `a_deg` round it, `r` out, on the paving.
pub fn round(site: &Site, a_deg: f64, r: f64) -> DVec3 {
    let a = a_deg.to_radians();
    let floor = if site.valley { PAVING } else { 0.0 };
    site.at(MARKET + DVec3::new(a.cos() * r, floor, a.sin() * r))
}

/// The way in to the fountain from `a_deg` round it.
fn inward(a_deg: f64) -> DVec3 {
    let a = a_deg.to_radians();
    DVec3::new(-a.cos(), 0.0, -a.sin())
}

fn spot(world: &mut World, name: &str, at: DVec3, facing: DVec3, kind: SpotKind, s: (&str, &str)) {
    let t = Transform::from_translation(at)
        .with_rotation(Quat::from_rotation_y((-facing.x).atan2(-facing.z) as f32));
    let (owner, room) = s;
    world.spawn((
        Name::new(name.to_string()),
        t,
        GlobalTransform::from(t),
        UseSpot {
            kind,
            owner: owner.into(),
            hours: [0.0, 0.0],
            action: String::new(),
            room: room.into(),
        },
    ));
}

/// The pitches and the players' seats on the benches (world frame, after the market).
pub fn build(world: &mut World) {
    let built = world
        .query::<(&Name, &UseSpot)>()
        .iter(world)
        .any(|(n, s)| s.room == BENCH_ROOM || n.as_str().starts_with(PITCH_NAME));
    if built {
        return;
    }
    let site = site(world);
    for (k, (a, r)) in PITCHES.into_iter().enumerate() {
        spot(
            world,
            &format!("{PITCH_NAME} {}", k + 1),
            round(&site, a, r),
            inward(a),
            SpotKind::Other(PITCH_KIND.into()),
            ("", "market.pitches"),
        );
    }
    for (k, (a, r)) in BENCHES.into_iter().enumerate() {
        spot(
            world,
            &format!("market bench seat {}", k + 1),
            round(&site, a, r - SEAT_BACK_M),
            inward(a),
            SpotKind::Chair,
            (LODGERS, BENCH_ROOM),
        );
    }
}

/// The square's strollers, out now if they aren't (a district NPC AI fills at once).
pub fn fill(world: &mut World) -> Entity {
    let have = world
        .query_filtered::<Entity, With<MarketCrowd>>()
        .iter(world)
        .next();
    if let Some(d) = have {
        return d;
    }
    let site = site(world);
    let middle = round(&site, 0.0, 0.0);
    world
        .spawn((
            Name::new("market square strollers"),
            Transform::from_translation(middle),
            MarketCrowd,
            CrowdDistrict {
                name: "market".into(),
                half: DVec2::splat(STROLL_M[1]),
                count: STROLLERS,
                seed: 0x5e11_5ca1_e000_0064,
                exits: ROADS.iter().map(|&a| round(&site, a, EXIT_M)).collect(),
                calm_after_s: Some(120.0),
                arc: Some(CrowdArc {
                    inner: STROLL_M[0],
                    outer: STROLL_M[1],
                    from: 0.0,
                    to: std::f64::consts::TAU,
                }),
                cloth: CLOTH.to_vec(),
                plain: true,
                ..Default::default()
            },
        ))
        .id()
}

/// The strollers gone home, and their district.
fn empty(world: &mut World, d: Entity) {
    let gone: Vec<Entity> = world
        .query::<(Entity, &CrowdAgent)>()
        .iter(world)
        .filter(|(_, a)| a.district == d)
        .map(|(e, _)| e)
        .collect();
    for e in gone.into_iter().chain([d]) {
        world.despawn(e);
    }
}

/// The square's strollers out in its hours and home after, changed only while the hero is
/// away from it (`Update`).
fn strollers(world: &mut World) {
    let Some(hour) = world.get_resource::<GameClock>().map(|c| c.hour()) else {
        return;
    };
    let middle = round(&site(world), 0.0, 0.0);
    let near = hero(world)
        .and_then(|h| feet(world, h))
        .is_some_and(|p| flat(p, middle) < UNSEEN_M);
    if near {
        return;
    }
    let open = (STROLL_H[0]..STROLL_H[1]).contains(&hour);
    let have = world
        .query_filtered::<Entity, With<MarketCrowd>>()
        .iter(world)
        .next();
    match (open, have) {
        (true, None) => {
            fill(world);
        }
        (false, Some(d)) => empty(world, d),
        _ => {}
    }
}

/// The show playing to a ring the hero stands in, if one is.
fn ring_of(world: &World, at: DVec3) -> Option<Show> {
    let b = world.get_resource::<Busking>()?;
    b.audiences()
        .iter()
        .filter(|a| flat(a.middle, at) <= a.ring_m + 0.8)
        .find_map(|a| {
            b.shows
                .iter()
                .find(|s| flat(s.ring_middle(), a.middle) < 0.1)
                .cloned()
        })
}

/// The hero claps with the crowd while the show they stand still round bows (`Update`).
fn clap(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let still = world
        .get::<MoveIntent>(h)
        .is_none_or(|i| i.direction.length() <= STILL);
    let bowing = still
        && !crate::street::at_it(world)
        && feet(world, h)
            .and_then(|me| ring_of(world, me))
            .is_some_and(|s| s.bowing());
    let clapping = world.contains_resource::<Clapping>();
    if bowing && !clapping {
        world.insert_resource(Clapping);
        param(world, h, clip::CLAP, 1.0);
    } else if !bowing && clapping {
        world.remove_resource::<Clapping>();
        param(world, h, clip::CLAP, 0.0);
    }
}

/// The shows under way (what, where, how far, their crowds and coins), the strollers, the
/// hero's chits, for the tour's log.
pub fn summary(world: &mut World) -> String {
    let shows: Vec<String> = world
        .get_resource::<Busking>()
        .map(|b| {
            b.shows
                .iter()
                .map(|s| {
                    format!(
                        "{} at {:.0},{:.0} {:?} crowd {} givers {} coins {}",
                        s.act.name(),
                        s.pitch.at.x,
                        s.pitch.at.z,
                        s.stage,
                        s.crowd.len(),
                        s.givers.len(),
                        s.coins
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let (booths, watching) = world
        .get_resource::<Busking>()
        .map_or((0, 0), |b| (b.booths.len(), b.audiences().len()));
    let strollers = world.query::<&CrowdAgent>().iter(world).count();
    let site = site(world);
    let h = hero(world);
    let chits = h.and_then(|h| world.get::<Belongings>(h).map(|b| b.chits));
    let near = h
        .and_then(|h| feet(world, h))
        .map(|me| {
            PITCHES
                .iter()
                .map(|&(a, r)| flat(round(&site, a, r), me))
                .fold(f64::INFINITY, f64::min)
        })
        .unwrap_or(f64::INFINITY);
    format!(
        "shows {shows:?}, booths {booths}, audiences {watching}, strollers {strollers}, the hero \
         {near:.1} m from a pitch (crowds gather from {GATHER_M} m), chits {chits:?}, at the hat \
         {}, clapping {}",
        crate::street::at_it(world),
        world.contains_resource::<Clapping>()
    )
}

pub fn register(app: &mut App) {
    app.init_resource::<Busking>()
        .add_systems(Update, (strollers, clap).chain());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pitches face the fountain on the square's south side, clear of its basin, the
    /// stalls, the benches, the corner oaks and each other; the players' seats face it too;
    /// the strollers' district is out once.
    #[test]
    fn the_pitches_stand_clear_on_the_south_side() {
        let site = Site::VALLEY;
        let centre = round(&site, 0.0, 0.0);
        let stalls: Vec<DVec3> = crate::village::STALLS
            .iter()
            .map(|&(_, a, _)| round(&site, a, 19.5))
            .collect();
        let benches: Vec<DVec3> = [30.0, -150.0, 100.0]
            .iter()
            .map(|&a| round(&site, a, 12.5))
            .collect();
        let oaks: Vec<DVec3> = [45.0, 135.0, -45.0, -135.0]
            .iter()
            .map(|&a| round(&site, a, 21.5))
            .collect();
        let pitches: Vec<DVec3> = PITCHES.iter().map(|&(a, r)| round(&site, a, r)).collect();
        for (k, (&(a, _), p)) in PITCHES.iter().zip(&pitches).enumerate() {
            // The strollers' ring before it (the puppets' back row 4.5 m out, and 1.1 more)
            // stays off the basin.
            let ring = *p + inward(a) * 5.6;
            assert!(
                flat(ring, centre) > 4.0,
                "pitch {k}: {}",
                flat(ring, centre)
            );
            for s in &stalls {
                assert!(flat(*p, *s) > 6.0, "pitch {k} by a stall");
            }
            for b in &benches {
                assert!(flat(*p, *b) > 6.0, "pitch {k} by a bench: {}", flat(*p, *b));
            }
            for o in &oaks {
                assert!(flat(*p, *o) > 6.0, "pitch {k} by an oak: {}", flat(*p, *o));
            }
        }
        assert!(flat(pitches[0], pitches[1]) > 14.0);
        let mut app = App::new();
        app.add_plugins(engine::world::WorldPlugin);
        app.insert_resource(site);
        build(&mut app.world);
        let mut q = app.world.query::<(&UseSpot, &GlobalTransform)>();
        let spots: Vec<(UseSpot, GlobalTransform)> =
            q.iter(&app.world).map(|(s, g)| (s.clone(), *g)).collect();
        let to_middle = |g: &GlobalTransform| {
            let f = (g.rotation() * Vec3::NEG_Z).as_dvec3();
            let d = (centre - g.translation()).with_y(0.0).normalize();
            f.dot(d)
        };
        let pitches: Vec<_> = spots
            .iter()
            .filter(|(s, _)| matches!(&s.kind, SpotKind::Other(k) if k == PITCH_KIND))
            .collect();
        assert_eq!(pitches.len(), 2);
        assert!(pitches.iter().all(|(_, g)| to_middle(g) > 0.99));
        let seats: Vec<_> = spots
            .iter()
            .filter(|(s, _)| s.kind == SpotKind::Chair && s.owner == LODGERS)
            .collect();
        assert_eq!(seats.len(), 2);
        assert!(
            seats
                .iter()
                .all(|(s, g)| s.room == BENCH_ROOM && to_middle(g) > 0.99)
        );
        // Built once; the strollers out once.
        build(&mut app.world);
        let n = app.world.query::<&UseSpot>().iter(&app.world).count();
        assert_eq!(n, 4);
        let d = fill(&mut app.world);
        assert_eq!(fill(&mut app.world), d);
        let crowds = app.world.query::<&CrowdDistrict>().iter(&app.world).count();
        assert_eq!(crowds, 1);
        empty(&mut app.world, d);
        let crowds = app.world.query::<&CrowdDistrict>().iter(&app.world).count();
        assert_eq!(crowds, 0);
        // Beside the lane's pitches (marked first), built all the same.
        let mut app = App::new();
        app.add_plugins(engine::world::WorldPlugin);
        app.insert_resource(site);
        crate::street::build(&mut app.world);
        build(&mut app.world);
        let ours = app
            .world
            .query::<&UseSpot>()
            .iter(&app.world)
            .filter(|s| s.room == BENCH_ROOM || s.room == "market.pitches")
            .count();
        assert_eq!(ours, 4);
    }

    /// The players' records: street players of their acts, lodgers at the tavern who keep
    /// about the square by day.
    #[test]
    fn the_players_lodge_at_the_tavern() {
        let file: serde_json::Value = serde_json::from_str(crate::people::BASE).unwrap();
        let records = file["records"].as_array().unwrap();
        for (id, act) in [
            (PLAYERS[0], "busker.juggling"),
            (PLAYERS[1], "busker.puppets"),
        ] {
            let p = records
                .iter()
                .find(|r| r["id"] == id)
                .unwrap_or_else(|| panic!("{id}"));
            let groups: Vec<&str> = p["groups"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|g| g.as_str())
                .collect();
            for g in ["trade.busker", act, LODGERS] {
                assert!(groups.contains(&g), "{id}: {groups:?}");
            }
            let blocks = p["day"]["blocks"].as_array().unwrap();
            assert!(
                blocks
                    .iter()
                    .any(|b| b["activity"] == "sleep" && b["room"] == crate::tavern::UPSTAIRS)
            );
            assert!(
                blocks
                    .iter()
                    .any(|b| b["activity"] == "wander" && b["room"] == BENCH_ROOM)
            );
        }
    }
}
