//! Potions and poisons, as the game shows them (the rules in `engine_rpg::potions`).
//!
//! * A thrown jar's cloud hangs where it broke: the smoke module's smoke rising from it and a
//!   field of the brew's colour on the ground (lilac sleeping smoke, yellow choking smoke,
//!   ochre sneezing dust, glittering silver), thinning as it goes.
//! * The world's people asleep (a nightcap, a smoke) or out cold are laid down and got up by
//!   NPC AI itself (its sleep, `engine_npc::minds`); anyone else asleep here drops limp and
//!   gets up when they wake (not a body a takedown left lying in its clip's pose); the hero
//!   asleep in a smoke drops too, controls taken, until the smoke's minute is up or a blow
//!   wakes them.
//! * Poison shows on a body as green breath every second or two; a coated blade sends a
//!   spurt of its colour on each cut; acid smokes on its lock.
//! * Night eyes light the dark round the hero with a faint cold light, a glowing brew with a
//!   warm one.
//! * Toasts for what is drunk, what takes hold and what wears off, the coating's cuts, a slip
//!   seen; cards for Blackroot and the heart stopped.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::render::{Camera, Exposure, PointLight};
use engine::world::SmokeEmission;
use engine::world::magic::SpellCue;
use engine_rpg::RpgRecords;
use engine_rpg::potions::{self, Acid, Cloud, Effects, PotionMoment};
use engine_ui::screens::ScreenRegistry;
use engine_ui::toast::{self, ToastKind};

use crate::beyond::{Card, card};
use crate::flow::hero;

/// Poison breathes from a body this often, real s.
pub const POISON_PUFF_S: f32 = 1.4;
/// A smoke cloud releases this much smoke a second at its fullest, kg (a smoke grenade's).
pub const SMOKE_KG_S: f32 = 0.06;

/// Who the game laid down asleep (to stand them up again, and only them).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct LaidAsleep;

/// A light that follows the hero while an effect is on.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct EffectLight {
    pub follow: Entity,
    pub effect: &'static str,
}

/// A cloud's colour, by brew.
pub fn cloud_colour(brew: &str) -> [f32; 3] {
    match brew {
        "sleeping_smoke" => [0.78, 0.7, 0.95],
        "choking_smoke" | "brew_choke" => [0.78, 0.74, 0.35],
        "sneezing_powder" | "brew_sour" => [0.85, 0.62, 0.3],
        "silver_dust" => [0.88, 0.9, 0.98],
        // A tinker's smoke jar (a smoke mine's load): thick plain smoke to hide in.
        "smoke_jar" => [0.8, 0.8, 0.78],
        _ => [0.7, 0.7, 0.7],
    }
}

/// How dark a cloud's smoke is (0 white .. 1 soot).
fn cloud_darkness(brew: &str) -> f32 {
    match brew {
        "choking_smoke" | "brew_choke" => 0.45,
        "sleeping_smoke" => 0.05,
        _ => 0.2,
    }
}

/// A coating's colour on the blade, by brew.
pub fn coat_colour(brew: &str) -> [f32; 3] {
    match brew {
        "wolfsbane_coating" => [0.55, 0.35, 0.85],
        "marsh_viper_venom" | "brew_paralyse" => [0.4, 0.9, 0.3],
        "brew_bane" => [0.85, 0.88, 0.95],
        "brew_weaken" => [0.6, 0.6, 0.45],
        _ => [0.35, 0.8, 0.25],
    }
}

fn note(world: &mut World, kind: ToastKind, title: &str, text: &str) {
    if world.contains_resource::<ScreenRegistry>() {
        let icon = if kind == ToastKind::Bad {
            "gilt_need_poison"
        } else {
            "potion_stamina"
        };
        toast::notify(world, kind, icon, title, text, 4.5);
    }
}

fn item_name(world: &World, id: &str) -> String {
    world
        .resource::<RpgRecords>()
        .items
        .get(id)
        .map_or(id.replace('_', " "), |d| d.name.clone())
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("someone".to_string(), |n| n.as_str().to_string())
}

fn chest(world: &World, e: Entity) -> Option<DVec3> {
    world
        .get::<Transform>(e)
        .map(|t| t.translation + DVec3::Y * 0.35)
}

fn burst(world: &mut World, at: DVec3, look: &str, scale: f32, c: [f32; 3]) {
    world.write_message(SpellCue::Impact {
        at,
        normal: Vec3::Y,
        look: look.into(),
        scale,
        color: c,
    });
}

// ---------------------------------------------------------------- clouds and acid

/// A cloud that has burst (its first thick puff given).
#[derive(Component, Debug, Clone, Copy)]
struct Burst;

/// A new cloud bursts in one thick puff; every cloud breathes smoke, less as it thins: real
/// smoke of the fire module's, no spell's ring (`Update`).
fn clouds(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let fresh: Vec<(Entity, Cloud)> = world
        .query_filtered::<(Entity, &Cloud), Without<Burst>>()
        .iter(world)
        .map(|(e, c)| (e, c.clone()))
        .collect();
    for (e, c) in fresh {
        world.entity_mut(e).insert(Burst);
        if let Some(at) = world.get::<Transform>(e).map(|t| t.translation) {
            world.write_message(SmokeEmission {
                position: at + DVec3::Y * 0.2,
                velocity: Vec3::new(0.0, 0.6, 0.0),
                radius: c.radius_m * 0.8,
                mass_kg: SMOKE_KG_S * 1.5,
                temperature_c: 30.0,
                darkness: cloud_darkness(&c.brew),
            });
            // A brewed cloud (not a tinker's plain smoke) puffs out in its own colour.
            if c.brew != "smoke_jar" {
                burst(world, at, "blight", c.radius_m * 0.3, cloud_colour(&c.brew));
            }
        }
    }
    let live: Vec<(Cloud, DVec3)> = world
        .query::<(&Cloud, &Transform)>()
        .iter(world)
        .map(|(c, t)| (c.clone(), t.translation))
        .collect();
    for (c, at) in live {
        let left = (c.left_s / c.total_s.max(0.1)).clamp(0.0, 1.0);
        let dust = potions::brew_def(world, &c.brew).is_some_and(|b| b.form == "dust");
        world.write_message(SmokeEmission {
            position: at + DVec3::Y * 0.3,
            velocity: Vec3::new(0.0, 0.35, 0.0),
            radius: c.radius_m * 0.6,
            mass_kg: SMOKE_KG_S * dt * left * if dust { 0.3 } else { 1.0 },
            temperature_c: 24.0,
            darkness: cloud_darkness(&c.brew),
        });
    }
}

/// Acid hisses and smokes on its lock (`Update`).
fn acids(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let list: Vec<DVec3> = world
        .query::<(&Acid, &Transform)>()
        .iter(world)
        .map(|(_, t)| t.translation)
        .collect();
    for at in list {
        world.write_message(SmokeEmission {
            position: at,
            velocity: Vec3::new(0.0, 0.5, 0.0),
            radius: 0.15,
            mass_kg: 0.01 * dt,
            temperature_c: 60.0,
            darkness: 0.25,
        });
    }
}

// ---------------------------------------------------------------- bodies

/// Whether NPC AI lays `e` down and gets them up itself while they sleep: any of its people or
/// beasts (they have a mind it plays) not held lying by an order (a takedown's).
fn sleeps_itself(world: &World, e: Entity) -> bool {
    world.get::<engine_npc::Spellbound>(e).is_some()
        && !world
            .get::<engine_npc::NpcBrain>(e)
            .is_some_and(|b| matches!(b.order, Some(engine_npc::NpcOrder::Hold { .. })))
}

/// Sleepers drop limp and get up when they wake; poison breathes green; night eyes and glow
/// light the hero (`Update`).
fn bodies(world: &mut World, mut puff: Local<f32>) {
    // Asleep: down; awake: up again (only those the game laid down). A body a takedown left
    // lying in its clip's pose stays in it (takedown.rs gets it up).
    let asleep: Vec<Entity> = world
        .query::<(Entity, &Effects)>()
        .iter(world)
        .filter(|(e, f)| {
            (f.has("asleep") || f.has("out_cold"))
                && !crate::takedown::lying(world, *e)
                && !sleeps_itself(world, *e)
        })
        .map(|(e, _)| e)
        .collect();
    for e in &asleep {
        if world.get::<LaidAsleep>(*e).is_none() {
            crate::down::limp(world, *e, true);
            world.entity_mut(*e).insert(LaidAsleep);
        }
    }
    let woke: Vec<Entity> = world
        .query_filtered::<Entity, With<LaidAsleep>>()
        .iter(world)
        .filter(|e| !asleep.contains(e))
        .collect();
    for e in woke {
        world.entity_mut(e).remove::<LaidAsleep>();
        let down = world
            .get::<engine_rpg::Vitals>(e)
            .is_some_and(|v| v.down || v.health <= 0.0);
        if !down {
            crate::down::limp(world, e, false);
            crate::down::give_back_controls(world, e);
        }
    }
    // Poison breathes from the poisoned now and then.
    *puff += world.resource::<Time>().delta_secs();
    if *puff >= POISON_PUFF_S {
        *puff = 0.0;
        let poisoned: Vec<(Entity, bool)> = world
            .query::<(Entity, &Effects)>()
            .iter(world)
            .filter(|(_, f)| f.has("poisoned") || f.has("bane") || f.has("choking"))
            .map(|(e, f)| (e, f.has("bane")))
            .collect();
        for (e, bane) in poisoned {
            if let Some(at) = chest(world, e) {
                let c = if bane {
                    [0.9, 0.92, 1.0]
                } else {
                    [0.45, 0.95, 0.3]
                };
                burst(world, at, "blight", 0.35, c);
            }
        }
    }
    lights(world);
}

/// The camera as it was before night eyes opened it.
#[derive(Resource, Debug, Clone, Copy)]
struct NightSight {
    cam: Entity,
    was: Exposure,
}

/// Night eyes open the eye to the dark: the camera's exposure may adapt four stops further
/// into the dark and sits a stop and a half brighter, until the brew wears off.
fn night_sight(world: &mut World) {
    let on = hero(world)
        .and_then(|h| world.get::<Effects>(h))
        .is_some_and(|f| f.has("night_eyes"));
    match (on, world.get_resource::<NightSight>().copied()) {
        (true, None) => {
            let cam = world
                .query::<(Entity, &Camera)>()
                .iter(world)
                .filter(|(_, c)| c.active)
                .max_by_key(|(_, c)| c.order)
                .map(|(e, c)| (e, c.exposure));
            let Some((cam, was)) = cam else { return };
            if let Some(mut c) = world.get_mut::<Camera>(cam) {
                c.exposure = opened(was);
            }
            world.insert_resource(NightSight { cam, was });
        }
        (false, Some(n)) => {
            if let Some(mut c) = world.get_mut::<Camera>(n.cam) {
                c.exposure = n.was;
            }
            world.remove_resource::<NightSight>();
        }
        _ => {}
    }
}

/// An exposure opened to the dark.
fn opened(e: Exposure) -> Exposure {
    match e {
        Exposure::Auto {
            min_ev100,
            max_ev100,
            speed,
            compensation,
        } => Exposure::Auto {
            min_ev100: min_ev100 - 4.0,
            max_ev100,
            speed,
            compensation: compensation + 1.5,
        },
        Exposure::Manual { ev100 } => Exposure::Manual { ev100: ev100 - 3.0 },
    }
}

/// Night eyes: a faint cold light round the hero; a glowing brew: a warm one.
fn lights(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let fx = world.get::<Effects>(h).cloned().unwrap_or_default();
    let at = world
        .get::<Transform>(h)
        .map_or(DVec3::ZERO, |t| t.translation);
    for (effect, light) in [
        (
            "night_eyes",
            PointLight {
                color: [0.62, 0.72, 1.0],
                intensity_lm: 900.0,
                range: 16.0,
                radius: 0.4,
            },
        ),
        (
            "glow",
            PointLight {
                color: [1.0, 0.82, 0.5],
                intensity_lm: 180.0,
                range: 6.0,
                radius: 0.15,
            },
        ),
    ] {
        let have: Vec<Entity> = world
            .query::<(Entity, &EffectLight)>()
            .iter(world)
            .filter(|(_, l)| l.effect == effect)
            .map(|(e, _)| e)
            .collect();
        let on = fx.has(effect);
        let lift = if effect == "glow" { 1.1 } else { 2.2 };
        if on && have.is_empty() {
            world.spawn((
                Name::new(format!("{effect} light")),
                Transform::from_translation(at + DVec3::Y * lift),
                light,
                EffectLight { follow: h, effect },
            ));
        } else if !on {
            for e in have {
                world.despawn(e);
            }
        } else {
            for e in have {
                if let Some(mut t) = world.get_mut::<Transform>(e) {
                    t.translation = at + DVec3::Y * lift;
                }
            }
        }
    }
}

// ---------------------------------------------------------------- words

/// What the rules say about potions, shown for the hero (and what the hero does to others).
fn moments(world: &mut World, mut seen: Local<MessageCursor<PotionMoment>>) {
    let ms: Vec<PotionMoment> = match world.get_resource::<Messages<PotionMoment>>() {
        Some(m) => seen.read(m).cloned().collect(),
        None => return,
    };
    let Some(h) = hero(world) else { return };
    for m in ms {
        let item = item_name(world, &m.item);
        let mine = m.who == h;
        let by_me = m.from == Some(h);
        match m.what.as_str() {
            "drank" if mine => {
                let does = potions::brew_def(world, &m.item)
                    .and_then(|b| b.effects.first().map(|s| potions::effect_words(&s.effect)))
                    .unwrap_or("")
                    .to_string();
                if !does.is_empty() {
                    note(world, ToastKind::Good, &item, &does);
                }
            }
            "took_hold" if mine && potions::harmful(&m.effect) => {
                let what = potions::effect_name(&m.effect).to_string();
                if m.effect == "blackroot" {
                    card(
                        world,
                        Card {
                            kicker: "Poisoned".into(),
                            title: "Blackroot".into(),
                            struck: None,
                            lines: vec![
                                "It is in your blood. By this hour tomorrow it will kill you."
                                    .into(),
                                "Only a Masterwork clean-blood tonic, inside the hour, can stop it."
                                    .into(),
                            ],
                            colour: [0.45, 0.85, 0.35],
                        },
                    );
                } else {
                    note(
                        world,
                        ToastKind::Bad,
                        &what,
                        potions::effect_words(&m.effect),
                    );
                }
            }
            "took_hold" if mine && m.effect == "seem_dead" => card(
                world,
                Card {
                    kicker: "Death's door".into(),
                    title: "Your heart stops".into(),
                    struck: None,
                    lines: vec![
                        "For an hour you are a corpse to anyone who looks.".into(),
                        "Anyone but a necromancer.".into(),
                    ],
                    colour: [0.75, 0.78, 0.85],
                },
            ),
            "took_hold" if by_me && !mine && potions::harmful(&m.effect) => {
                let who = name_of(world, m.who);
                let what = potions::effect_name(&m.effect).to_lowercase();
                note(world, ToastKind::Info, &who, &format!("{what}."));
                if let Some(at) = chest(world, m.who) {
                    burst(world, at, "blight", 0.5, coat_colour(&m.item));
                }
            }
            "catch" if mine => {
                let what = potions::effect_name(&m.effect).to_string();
                note(
                    world,
                    ToastKind::Warn,
                    &what,
                    &format!(
                        "The {} wears off. {}.",
                        item.to_lowercase(),
                        potions::effect_words(&m.effect)
                    ),
                );
            }
            "shook_off" if mine => note(
                world,
                ToastKind::Good,
                "You master the rage",
                "It wants out, and you don't let it.",
            ),
            "wore_off" if mine && !potions::harmful(&m.effect) => {
                let what = potions::effect_name(&m.effect).to_string();
                note(world, ToastKind::Info, &what, "It wears off.");
            }
            "coated" if mine => {
                let doses = world
                    .get::<Effects>(h)
                    .and_then(|f| f.coat.as_ref().map(|c| (c.doses, c.weapon.clone())));
                if let Some((n, weapon)) = doses {
                    let weapon = item_name(world, &weapon);
                    note(
                        world,
                        ToastKind::Good,
                        &item,
                        &format!("On the {}: {n} cuts.", weapon.to_lowercase()),
                    );
                }
            }
            "coat_spent" if mine => note(world, ToastKind::Info, &item, "The coating is spent."),
            "slipped" if by_me => {
                let who = name_of(world, m.who);
                note(
                    world,
                    ToastKind::Good,
                    &format!("{item} in {who}'s cup"),
                    "Unseen. It takes a little while.",
                );
            }
            "seen" if by_me => {
                let who = name_of(world, m.who);
                note(
                    world,
                    ToastKind::Bad,
                    &format!("{who} saw you"),
                    "The cup goes flying. That was an assault, as the law sees it.",
                );
            }
            "acid" if mine => note(
                world,
                ToastKind::Info,
                "Lock acid",
                "It hisses into the lock. A minute, and loudly.",
            ),
            "lock_eaten" if mine => note(
                world,
                ToastKind::Good,
                "The lock gives",
                "Eaten through, and smoking.",
            ),
            "woke" if !mine && by_me => {
                let who = name_of(world, m.who);
                note(world, ToastKind::Warn, &format!("{who} wakes"), "");
            }
            "died" if mine => {}
            _ => {}
        }
    }
}

pub fn register(app: &mut App) {
    app.add_systems(
        Update,
        (clouds, acids, bodies, moments, night_sight).chain(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_thrown_brew_has_its_own_colour_and_coatings_theirs() {
        let records = RpgRecords::base();
        let thrown: Vec<&String> = records
            .brews
            .values()
            .filter(|b| b.thrown())
            .map(|b| &b.id)
            .collect();
        assert!(thrown.len() >= 5);
        for id in thrown {
            assert_ne!(cloud_colour(id), [0.7, 0.7, 0.7], "{id} has no colour");
        }
        assert_ne!(
            coat_colour("wolfsbane_coating"),
            coat_colour("marsh_viper_venom")
        );
    }

    /// Night eyes open the camera to the dark while they last, and give it back after.
    #[test]
    fn night_eyes_open_the_camera_to_the_dark_and_give_it_back() {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.add_plugins((
            engine::input::InputPlugin,
            engine::world::WorldPlugin,
            engine_rpg::RpgPlugin {
                records: Some(RpgRecords::base()),
            },
        ));
        crate::beyond::register(&mut app);
        register(&mut app);
        app.world.spawn((
            Name::new("Wren"),
            engine::world::Interactor,
            crate::Hero,
            Transform::default(),
        ));
        engine::core::registry::call_api(
            &mut app.world,
            "rpg.new_character",
            json!({"name": "Wren", "origin": "valley_hand", "points": ["agility", "perception"],
                   "keepsake": "nothing"}),
        )
        .unwrap();
        let cam = app.world.spawn(Camera::default()).id();
        let was = app.world.get::<Camera>(cam).unwrap().exposure;
        engine::core::registry::call_api(
            &mut app.world,
            "rpg.affect",
            json!({"effect": "night_eyes", "secs": 60.0}),
        )
        .unwrap();
        app.update_n(3);
        let now = app.world.get::<Camera>(cam).unwrap().exposure;
        let (Exposure::Auto { min_ev100: a, .. }, Exposure::Auto { min_ev100: b, .. }) = (was, now)
        else {
            panic!("auto exposure");
        };
        assert!(b < a - 3.0, "{a} -> {b}");
        engine::core::registry::call_api(
            &mut app.world,
            "rpg.affect",
            json!({"effect": "night_eyes", "end": true}),
        )
        .unwrap();
        app.update_n(3);
        assert_eq!(app.world.get::<Camera>(cam).unwrap().exposure, was);
    }
}
