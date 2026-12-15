//! Light in the dark in the game (magic round 22, engine-design/magic/round-22-plan.md): who
//! of the bestiary a spell's light turns, and what it finds.
//!
//! * **The dead** are [`Deathly`]: the bestiary's undead, its vampires, and everything that
//!   rises in the Barrows of Ruthven. A Daybreak burns and turns them, and a heal burns them.
//!   A boss among them burns and stands (the wiki's Barrow King: "maces, fire, Radiance").
//! * **Beasts** are [`Lightshy`]: the bestiary's beasts, changed beasts, vermin, animals and
//!   birds, but for their bosses (a den mother does not leave her den). A Daybreak sends them
//!   running. Working animals are used to lanterns.
//! * **A spell's light finds traps**: an armed plate nobody has seen, within a light's reach
//!   ([`SpellLight::reach_m`]) and in its sight, is looked for as if the hero had crouched by
//!   it: the rules' own check (`engine_rpg::dungeons::notice`), so Perception still counts.
//!   A found plate that is still armed shows its seams in a spell's light ([`Glint`]).
//!
//! (A wolf of a raiding pack that a spell frightens gives up the raid: NPC AI's own rule,
//! `engine_npc::raid::Raider::break_off`.)
//!
//! A spell's light is a real light, so what measures light reads it with no word from here:
//! the sneak eye opens by a Candle, and a guard sees its bearer sooner.

use engine::prelude::*;
use engine::render::{MaterialRef, MeshRef, MeshRenderer, Shape, StandardMaterial};
use engine::world::physics::PhysicsQueries;
use engine_magic::light::{self, Deathly, Lightshy, SpellLight};
use engine_rpg::RpgRecords;
use engine_rpg::dungeons::{self, Trap};
use engine_rpg::foes::{FoeDef, FoeLevel};

use crate::barrow::BarrowDead;
use crate::cave::CaveFoe;
use crate::flow::hero;

/// Looked at once for what light does to it.
#[derive(Component, Debug, Clone, Copy)]
pub struct LightLooked;

/// What light does to a foe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// Dead and walking: daylight and healing burn it (`steadfast`: it does not run).
    Dead { steadfast: bool },
    /// A beast that runs from a sudden light.
    Shy,
    /// Neither.
    None,
}

/// What light does to a foe of record `def` (`boss`: met as a boss; `risen`: one of the
/// Barrows' dead, whatever its record says).
pub fn mark(def: Option<&FoeDef>, boss: bool, risen: bool) -> Mark {
    let kind = def.map_or("", |d| d.kind.as_str());
    let family = def.map_or("", |d| d.family.as_str());
    let boss = boss || def.is_some_and(|d| d.boss);
    if risen || kind == "undead" || family == "undead" || family == "vampire" {
        return Mark::Dead { steadfast: boss };
    }
    let beast = matches!(
        kind,
        "beast" | "changed beast" | "vermin" | "animal" | "bird"
    );
    if beast && !boss {
        Mark::Shy
    } else {
        Mark::None
    }
}

/// Every foe the game has fitted since last time is marked for light (`Update`, exclusive,
/// after `crate::foes::fit_new`).
pub fn mark_foes(world: &mut World) {
    let mut q = world.query_filtered::<(Entity, &FoeLevel, Has<BarrowDead>, Option<&CaveFoe>), Without<LightLooked>>();
    let new: Vec<(Entity, String, bool, bool)> = q
        .iter(world)
        .map(|(e, f, risen, den)| {
            // (A cave's boss is a plain record met as one: the den mother.)
            let boss = f.boss || den.is_some_and(|d| d.boss);
            (e, f.kind.clone(), boss, risen)
        })
        .collect();
    if new.is_empty() {
        return;
    }
    let marks: Vec<(Entity, Mark)> = {
        let records = world.get_resource::<RpgRecords>();
        new.into_iter()
            .map(|(e, kind, boss, risen)| {
                let def = records.and_then(|r| r.foes.get(&kind));
                (e, mark(def, boss, risen))
            })
            .collect()
    };
    for (e, m) in marks {
        let Ok(mut ec) = world.get_entity_mut(e) else {
            continue;
        };
        ec.insert(LightLooked);
        match m {
            Mark::Dead { steadfast } => {
                ec.insert(Deathly { steadfast });
            }
            Mark::Shy => {
                ec.insert(Lightshy);
            }
            Mark::None => {}
        }
    }
}

/// How high over a plate its light is looked for, m (a ray to the floor itself grazes it).
const PLATE_UP_M: f64 = 0.2;

/// A spell's light finds the traps it falls on (`Update`, exclusive).
pub fn find_by_light(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let lights: Vec<(DVec3, SpellLight)> = {
        let mut q = world.query::<(&SpellLight, &Transform)>();
        q.iter(world)
            .filter(|(l, _)| l.shine > 0.5)
            .map(|(l, t)| (t.translation, l.clone()))
            .collect()
    };
    if lights.is_empty() {
        return;
    }
    let plates: Vec<(Entity, DVec3)> = {
        let mut q = world.query::<(Entity, &Trap, &Transform)>();
        q.iter(world)
            .filter(|(_, t, _)| t.armed && !t.found)
            .map(|(e, _, t)| (e, t.translation + DVec3::Y * PLATE_UP_M))
            .collect()
    };
    if plates.is_empty() {
        return;
    }
    let Some(queries) = world.get_resource::<PhysicsQueries>().cloned() else {
        return;
    };
    let lit: Vec<Entity> = plates
        .into_iter()
        .filter(|&(plate, p)| {
            // (Bodies and the plate itself do not shade it.)
            let body = |e: Entity| {
                e == plate
                    || e == h
                    || world.get::<engine_npc::NpcVitals>(e).is_some()
                    || world.get::<Trap>(e).is_some()
            };
            lights
                .iter()
                .any(|(at, l)| l.finds(*at, p) && light::falls_on(&queries, *at, p, &body))
        })
        .map(|(plate, _)| plate)
        .collect();
    for plate in lit {
        dungeons::notice(world, h, plate);
    }
}

/// The seams of a found plate, shown in a spell's light: four lines round `plate`.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Glint {
    pub plate: Entity,
}

/// A plate's half width, m (what the dungeons step on).
const PLATE_HALF_M: f32 = 0.42;
/// A glint shows within this many times a light's reach.
const GLINT_REACH: f64 = 1.5;

/// Found plates that are still armed show their seams while a spell's light is near, and stop
/// when it has gone or they are safe (`Update`, exclusive).
pub fn glints(world: &mut World) {
    let plates: Vec<(Entity, DVec3, bool)> = {
        let mut q = world.query::<(Entity, &Trap, &Transform)>();
        q.iter(world)
            .map(|(e, t, tr)| (e, tr.translation, t.armed && t.found))
            .collect()
    };
    let old: Vec<(Entity, Entity)> = {
        let mut q = world.query::<(Entity, &Glint)>();
        q.iter(world).map(|(e, g)| (e, g.plate)).collect()
    };
    if old.is_empty() && !plates.iter().any(|p| p.2) {
        return;
    }
    let lights: Vec<(DVec3, f64, [f32; 3])> = {
        let mut q = world.query::<(&SpellLight, &Transform)>();
        q.iter(world)
            .filter(|(l, _)| l.shine > 0.5)
            .map(|(l, t)| {
                (
                    t.translation,
                    f64::from(l.reach_m) * GLINT_REACH,
                    l.kind.color(),
                )
            })
            .collect()
    };
    let lit = |p: DVec3| {
        lights
            .iter()
            .find(|(at, reach, _)| at.distance_squared(p) <= reach * reach)
            .map(|l| l.2)
    };
    for &(e, plate) in &old {
        let keep = plates
            .iter()
            .any(|&(p, at, shows)| p == plate && shows && lit(at).is_some());
        if !keep {
            world.despawn(e);
        }
    }
    for &(plate, at, shows) in &plates {
        if !shows || old.iter().any(|o| o.1 == plate) {
            continue;
        }
        let Some(color) = lit(at) else { continue };
        let line = |w: f32, d: f32| {
            MeshRenderer::new(
                MeshRef::Shape(Shape::Cuboid {
                    size: [w, 0.012, d],
                }),
                MaterialRef::Inline(
                    StandardMaterial::default()
                        .with_tint(color[0], color[1], color[2])
                        .with_emissive(color, 900.0),
                ),
            )
            .without_shadows()
        };
        let h = PLATE_HALF_M;
        for (x, z, w, d) in [
            (0.0, -h, 2.0 * h, 0.014),
            (0.0, h, 2.0 * h, 0.014),
            (-h, 0.0, 0.014, 2.0 * h),
            (h, 0.0, 0.014, 2.0 * h),
        ] {
            world.spawn((
                Name::new("Trap seam in the light"),
                Transform::from_translation(at + DVec3::new(f64::from(x), 0.03, f64::from(z))),
                line(w, d),
                Glint { plate },
            ));
        }
    }
}

pub fn register(app: &mut App) {
    app.add_systems(
        Update,
        (
            mark_foes.after(crate::foes::fit_new),
            (find_by_light, glints).chain(),
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def(kind: &str, family: &str, boss: bool) -> FoeDef {
        FoeDef {
            kind: kind.into(),
            family: family.into(),
            boss,
            ..Default::default()
        }
    }

    #[test]
    fn the_particle_module_takes_lights_own_looks() {
        let looks = serde_json::Value::Array(engine_magic::light_art::light_looks());
        let parsed = engine_vfx::library::parse_effects(&looks.to_string()).unwrap();
        assert_eq!(parsed.len(), 3);
        // Light gathers with no lamp at the hand (a lamp there whites a dark cave out).
        let charge = parsed
            .iter()
            .find(|e| e.name == "spell.lumen.charge")
            .unwrap();
        assert!(charge.light.is_none());
    }

    #[test]
    fn the_dead_burn_beasts_shy_and_people_do_neither() {
        let dead = Mark::Dead { steadfast: false };
        assert_eq!(
            mark(Some(&def("undead", "undead", false)), false, false),
            dead
        );
        assert_eq!(
            mark(
                Some(&def("afflicted person", "vampire", false)),
                false,
                false
            ),
            dead
        );
        assert_eq!(
            mark(Some(&def("beast", "wolf", false)), false, false),
            Mark::Shy
        );
        assert_eq!(
            mark(Some(&def("vermin", "house_rat", false)), false, false),
            Mark::Shy
        );
        assert_eq!(
            mark(Some(&def("people", "outlaws", false)), false, false),
            Mark::None
        );
        assert_eq!(
            mark(Some(&def("working animal", "gate_ox", false)), false, false),
            Mark::None
        );
        assert_eq!(mark(None, false, false), Mark::None);
    }

    #[test]
    fn a_boss_of_the_dead_burns_and_stands_and_a_boss_beast_does_not_run() {
        // The Barrow King's record is a boss's; he is dead because he rose in the barrow.
        assert_eq!(
            mark(Some(&def("boss", "boss", true)), true, true),
            Mark::Dead { steadfast: true }
        );
        assert_eq!(
            mark(Some(&def("undead", "undead", false)), false, true),
            Mark::Dead { steadfast: false }
        );
        // A den mother is the pack leader's record met as a boss.
        assert_eq!(
            mark(Some(&def("beast", "wolf", false)), true, false),
            Mark::None
        );
        assert_eq!(
            mark(Some(&def("beast", "bear", true)), false, false),
            Mark::None
        );
    }

    #[test]
    fn every_record_of_the_bestiary_has_a_plain_answer() {
        let records = RpgRecords::base();
        let of = |id: &str| mark(records.foes.get(id), false, false);
        assert_eq!(of("skeleton_warrior"), Mark::Dead { steadfast: false });
        assert_eq!(of("fledgling"), Mark::Dead { steadfast: false });
        assert_eq!(of("wolf"), Mark::Shy);
        assert_eq!(of("house_rat"), Mark::Shy);
        assert_eq!(of("bandit"), Mark::None);
        assert_eq!(of("gate_ox"), Mark::None);
        // What the wiki says of the Barrow King: Radiance.
        assert_eq!(
            mark(records.foes.get("barrow_king"), true, true),
            Mark::Dead { steadfast: true }
        );
    }
}
