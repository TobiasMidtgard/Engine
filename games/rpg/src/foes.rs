//! Foes on the bestiary's numbers in the game (G7; the rules in `engine_rpg::foes`): every
//! wolf, boar, bear, deer, rat, robber, guard and named enemy NPC AI brings into the world is
//! given its record's level and health, and its blows land for the wiki's damage.
//!
//! * **What it is**: a spawner's word first ([`FoeAs`]: a person record's `foe`, the road's
//!   robbers), else the animal's species (a stag or a hind by its antlers, a piglet is no
//!   foe), else who it is: a robber's outlook, the watch.
//! * **Where**: the zone it stands in, by the places the game built: the Burnt Mill (3 to 6),
//!   Halfbell and the Bell Road's foothills (1 to 12), the Barrows of Ruthven (5 to 15), else
//!   the Valley (1 to 5). The rules fix a
//!   zone's level the first time the player is met there.
//! * **Its body**: NPC AI's health becomes the record's at that level. What its own blow does
//!   (a weapon's damage; a beast's first bite) the rules rescale to the record's.
//!
//! Villagers, sheep, horses, dogs and birds are left as NPC AI made them.

use engine::prelude::*;
use engine_npc::{Animal, NpcVitals, NpcWeapon, Species};
use engine_rpg::foes::FoeLevel;
use engine_rpg::{Opinion, RpgRecords};

use crate::stage::Site;

/// A spawner's word: this body is the foe record `0` (a person record's `foe`, the road's
/// robbers). Not saved: what it made of the body ([`FoeLevel`]) is.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct FoeAs(pub String);

/// Looked at once (a foe or not).
#[derive(Component, Debug, Clone, Copy)]
pub struct FoeLooked;

/// How far round a place its zone reaches, against its footprint's half size.
const ZONE_REACH: f64 = 1.6;

/// The foe record for an animal, if it is one.
pub fn animal_kind(a: &Animal) -> Option<&'static str> {
    Some(match a.species {
        Species::Wolf => "wolf",
        Species::Boar if a.young => return None,
        Species::Boar => "boar",
        Species::Bear => "bear",
        Species::Deer if a.male => "stag",
        Species::Deer => "hind",
        Species::Rabbit => "rabbit",
        Species::Rat => "house_rat",
        _ => return None,
    })
}

/// The foe record for a person NPC, if they are one: a robber by their outlook (an archer by
/// their bow), the watch.
pub fn person_kind(
    opinion: Option<&Opinion>,
    weapon: Option<&NpcWeapon>,
    defeat: Option<&engine_rpg::Foe>,
) -> Option<&'static str> {
    let ranged = weapon.is_some_and(|w| w.style == engine_npc::WeaponStyle::Ranged);
    if opinion.is_some_and(|o| o.outlook == "bandits" || o.faction == "bandit") {
        return Some(if ranged { "bandit_archer" } else { "bandit" });
    }
    if defeat.is_some_and(|f| f.0 == engine_rpg::defeat::FoeKind::Watch) {
        return Some("town_watch");
    }
    None
}

/// The zone a point of the world is in, by the places the game built (farm frame footprints).
pub fn zone_at(site: &Site, at: DVec3) -> &'static str {
    let local = at - site.origin;
    let inside = |c: DVec3, half: [f64; 2], yaw: f64| {
        let d = local - c;
        let (s, co) = yaw.sin_cos();
        let x = d.x * co - d.z * s;
        let z = d.x * s + d.z * co;
        x.abs() <= half[0] * ZONE_REACH && z.abs() <= half[1] * ZONE_REACH
    };
    if inside(crate::mill::MILL, crate::mill::MILL_HALF, -0.13439) {
        return "burnt_mill";
    }
    if inside(
        crate::halfbell::HALFBELL,
        crate::halfbell::HALFBELL_HALF,
        0.0,
    ) {
        return "bell_foothills";
    }
    if inside(crate::barrow::BARROW, crate::barrow::BARROW_ZONE_HALF, 0.0) {
        return crate::barrow::ID;
    }
    for c in crate::cave::CAVES {
        if inside(c.at, c.half, c.yaw_deg.to_radians()) {
            return c.id;
        }
    }
    "valley"
}

type Unlooked = (With<NpcVitals>, Without<FoeLevel>, Without<FoeLooked>);

/// Every body NPC AI brought in since last time, looked at once: a foe gets its record's
/// level and health (`Update`, exclusive).
pub fn fit_new(world: &mut World) {
    if !world.contains_resource::<RpgRecords>() {
        return;
    }
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let mut q = world.query_filtered::<(
        Entity,
        Option<&GlobalTransform>,
        Option<&FoeAs>,
        Option<&Animal>,
        Option<&NpcWeapon>,
        Option<&Opinion>,
        Option<&engine_rpg::Foe>,
    ), Unlooked>();
    let todo: Vec<(Entity, Option<String>, DVec3, f32)> = q
        .iter(world)
        .map(|(e, g, said, animal, weapon, opinion, defeat)| {
            let kind = said
                .map(|s| s.0.clone())
                .or_else(|| animal.and_then(animal_kind).map(str::to_string))
                .or_else(|| person_kind(opinion, weapon, defeat).map(str::to_string));
            // A beast's bite is learned from its first (0); a person's blow is their weapon's.
            let raw = if animal.is_some() {
                0.0
            } else {
                weapon.map_or(0.0, |w| w.damage)
            };
            (e, kind, g.map_or(DVec3::ZERO, |g| g.translation()), raw)
        })
        .collect();
    for (e, kind, at, raw) in todo {
        world.entity_mut(e).insert(FoeLooked);
        let Some(kind) = kind else { continue };
        let zone = zone_at(&site, at);
        match engine_rpg::foes::fit(world, e, &kind, Some(zone), None, raw) {
            Ok(stats) => {
                if let Some(mut v) = world.get_mut::<NpcVitals>(e) {
                    let frac = if v.max_health > 0.0 {
                        (v.health / v.max_health).clamp(0.0, 1.0)
                    } else {
                        1.0
                    };
                    v.max_health = stats.health;
                    v.health = stats.health * frac;
                }
            }
            Err(err) => tracing::warn!("foes: {err}"),
        }
    }
}

pub fn register(app: &mut App) {
    app.add_systems(Update, fit_new);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> (App, Entity) {
        use engine::core::time::TimeSource;
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 60.0,
            });
        app.add_plugins((
            engine::world::WorldPlugin,
            engine_rpg::RpgPlugin {
                records: Some(RpgRecords::base()),
            },
        ));
        app.world.insert_resource(Site::VALLEY);
        register(&mut app);
        let me = app
            .world
            .spawn((
                Name::new("Wren"),
                engine::world::Interactor,
                crate::Hero,
                Transform::default(),
            ))
            .id();
        engine::core::registry::call_api(
            &mut app.world,
            "rpg.new_character",
            serde_json::json!({"name": "Wren", "origin": "valley_hand",
                               "points": ["agility", "endurance"], "keepsake": "nothing"}),
        )
        .unwrap();
        app.update();
        (app, me)
    }

    fn at(site: Site, local: DVec3) -> GlobalTransform {
        GlobalTransform::from(Transform::from_translation(site.at(local)))
    }

    /// A wolf on the farm, a stag, a piglet, a robber at the mill and a guard: each the
    /// wiki's, in its zone; a sheep and a villager left alone; a load's foe not fitted again.
    #[test]
    fn the_valleys_creatures_and_the_mills_robbers_get_the_bestiarys_numbers() {
        let (mut app, _me) = app();
        let site = Site::VALLEY;
        let wolf = app
            .world
            .spawn((
                Animal::new(Species::Wolf),
                NpcVitals::default(),
                at(site, DVec3::new(20.0, 0.0, 10.0)),
            ))
            .id();
        let stag = app
            .world
            .spawn((
                Animal {
                    male: true,
                    ..Animal::new(Species::Deer)
                },
                NpcVitals::default(),
                at(site, DVec3::new(-40.0, 0.0, 30.0)),
            ))
            .id();
        let piglet = app
            .world
            .spawn((
                Animal {
                    young: true,
                    ..Animal::new(Species::Boar)
                },
                NpcVitals::default(),
                at(site, DVec3::ZERO),
            ))
            .id();
        let sheep = app
            .world
            .spawn((Animal::new(Species::Sheep), NpcVitals::default()))
            .id();
        let robber = app
            .world
            .spawn((
                Opinion {
                    outlook: "bandits".into(),
                    faction: "bandit".into(),
                    ..Default::default()
                },
                NpcWeapon::sword(),
                NpcVitals::default(),
                at(site, crate::mill::MILL + DVec3::new(3.0, 0.0, 2.0)),
            ))
            .id();
        let archer = app
            .world
            .spawn((
                Opinion {
                    outlook: "bandits".into(),
                    ..Default::default()
                },
                NpcWeapon::bow(),
                NpcVitals::default(),
                at(site, DVec3::new(0.0, 0.0, 40.0)),
            ))
            .id();
        let sorrel = app
            .world
            .spawn((
                FoeAs("old_sorrel".into()),
                NpcVitals::default(),
                at(site, crate::mill::MILL),
            ))
            .id();
        let villager = app
            .world
            .spawn((
                Opinion::new("villager", "folk", "westend.holm"),
                NpcVitals::default(),
            ))
            .id();
        let loaded = app
            .world
            .spawn((
                Animal::new(Species::Wolf),
                NpcVitals {
                    health: 30.0,
                    max_health: 100.0,
                    ..Default::default()
                },
                FoeLevel {
                    kind: "wolf".into(),
                    level: 3,
                    ..Default::default()
                },
            ))
            .id();
        app.update();
        let lv = |app: &App, e: Entity| {
            app.world
                .get::<FoeLevel>(e)
                .map(|f| (f.kind.clone(), f.level))
        };
        let hp = |app: &App, e: Entity| app.world.get::<NpcVitals>(e).unwrap().max_health;
        assert_eq!(lv(&app, wolf), Some(("wolf".into(), 3)));
        assert_eq!(hp(&app, wolf), 60.0);
        assert_eq!(lv(&app, stag), Some(("stag".into(), 4)));
        assert_eq!(hp(&app, stag), 90.0);
        assert_eq!(lv(&app, piglet), None);
        assert_eq!(lv(&app, sheep), None);
        assert_eq!(hp(&app, sheep), 100.0);
        // The mill holds its bandits at 3 or more.
        assert_eq!(lv(&app, robber), Some(("bandit".into(), 3)));
        assert_eq!(hp(&app, robber), 80.0);
        let raw = app.world.get::<FoeLevel>(robber).unwrap().raw;
        assert_eq!(
            raw,
            NpcWeapon::sword().damage,
            "its sword's blow is rescaled"
        );
        assert_eq!(lv(&app, archer).unwrap().0, "bandit_archer");
        assert_eq!(lv(&app, sorrel), Some(("old_sorrel".into(), 6)));
        assert!(app.world.get::<FoeLevel>(sorrel).unwrap().boss);
        assert_eq!(hp(&app, sorrel), 140.0);
        assert_eq!(lv(&app, villager), None);
        assert_eq!(
            hp(&app, loaded),
            100.0,
            "a load's foe keeps what the save said"
        );
        assert_eq!(zone_at(&site, site.at(crate::mill::MILL)), "burnt_mill");
        assert_eq!(zone_at(&site, site.at(DVec3::ZERO)), "valley");
    }
}
