//! Horse theft (the wiki's Thievery: "Loot has weight, a look, an owner and a fence value";
//! Crime: theft, and the hue and cry).
//!
//! * **Stealing one.** Crouched by a horse for sale that isn't the hero's, E offers to steal it
//!   instead of buying it ("Steal Hazel"): the hero gets up and it is theirs, stolen from where
//!   it was sold ([`Steed::stolen_from`], kept in saves). That is a theft from its owner (Imke
//!   Dunmore for Halfbell's stable; the game's `crime` story event, item `horse.<id>`, and
//!   `horse_stolen`), so anyone who sees it raises the hue and cry (the NPC module's law). In the dark, with the
//!   stable asleep and the horse fed an apple first so it doesn't go up whinnying
//!   ([`crate::uneasy`]), nobody need see.
//! * **Known on it.** The folk of the place it was stolen from know their horse: one of them
//!   awake who sees the hero up on it, or leading it, within [`KNOWN_M`] ("That's Imke's
//!   Hazel! Horse thief!") takes it for the theft it is, as one who saw it done, and raises the
//!   hue (story event `horse_known`). Each of them once in [`AGAIN_H`] game hours. Halfbell's
//!   gate guards are among them, so riding a stolen horse out past them is no way out.
//!
//! As the horse thieves of every age, hanged for it in the old English law, and the
//! horse-thief's fear: not of being seen taking it, but of being seen on it.

use std::collections::HashMap;

use engine::prelude::*;
use engine::world::{MoveIntent, StoryEvent};
use engine_npc::days::{Activity, ResidentState};
use engine_rpg::horses::{self, Steeds};
use engine_ui::toast::{self, ToastKind};

use crate::flow::hero;
use crate::riding::{Horse, Mounted};

/// Who owns the horses sold at a place (person id), and the folk who know them there.
pub const OWNERS: [(&str, &str, &[&str]); 1] = [(
    crate::halfbell::STABLE,
    "imke_dunmore",
    &[
        "imke_dunmore",
        "bertil",
        "maddy",
        "tilde",
        "pim",
        "rook",
        "ewan",
        "grete",
        "vessa",
        "hob",
        "corran",
    ],
)];
/// One of the folk knows their horse this far off, in front of them, (m) ...
pub const KNOWN_M: f64 = 18.0;
/// ... and whichever way they face this near.
pub const NEAR_M: f64 = 4.0;
/// The hero leads it (stands by it) from this near (m).
const LEADING_M: f64 = 4.0;
/// Each of them knows it again no sooner than this (game hours).
pub const AGAIN_H: f64 = 12.0;
/// How often the folk look (s).
const LOOK_EVERY_S: f64 = 0.5;

/// Who has known the hero on a stolen horse, and when (game hours).
#[derive(Resource, Debug, Default, Clone)]
pub struct KnownOnIt {
    pub by: HashMap<Entity, f64>,
    next: f64,
}

/// The hero is crouched.
pub fn sneaking(world: &World, h: Entity) -> bool {
    world.get::<MoveIntent>(h).is_some_and(|m| m.crouch)
}

fn owner_of(place: &str) -> Option<(&'static str, &'static [&'static str])> {
    OWNERS
        .iter()
        .find(|(p, _, _)| *p == place)
        .map(|&(_, o, folk)| (o, folk))
}

fn person(world: &mut World, id: &str) -> Option<Entity> {
    let mut q = world.query::<(Entity, &crate::people::Person)>();
    q.iter(world).find(|(_, p)| p.id == id).map(|(e, _)| e)
}

fn hours(world: &World) -> f64 {
    engine_rpg::reputation::game_hours(world)
}

/// The hero steals `horse` (a horse for sale): theirs, stolen, and the theft told to the law.
/// Gets them up on it. Whether it was taken.
pub fn steal(world: &mut World, h: Entity, horse: Entity) -> bool {
    let Some(def) = world.get::<Horse>(horse).map(|x| x.def.clone()) else {
        return false;
    };
    if def.price == 0 || world.get::<Steeds>(h).is_some_and(|s| s.has(&def.id)) {
        return false;
    }
    horses::give(world, h, &def.id, false);
    if let Some(mut s) = world.get_mut::<Steeds>(h)
        && let Some(st) = s.get_mut(&def.id)
    {
        st.stolen_from = Some(def.sold_at.clone());
    }
    let owner = owner_of(&def.sold_at).and_then(|(o, _)| person(world, o));
    // Told to the law with no victim who felt it: a witness is one who saw it done.
    world.write_message(StoryEvent {
        kind: "crime".into(),
        actor: Some(h),
        item: format!("horse.{}", def.id),
        place: def.sold_at.clone(),
        amount: def.price as f64,
        ..Default::default()
    });
    world.write_message(StoryEvent {
        kind: "horse_stolen".into(),
        actor: Some(h),
        target: owner,
        item: def.id.clone(),
        place: def.sold_at.clone(),
        amount: def.price as f64,
    });
    crate::riding::mount(world, h, horse);
    if world.contains_resource::<engine_ui::Theme>() {
        toast::notify(
            world,
            ToastKind::Bad,
            "ui_lock",
            &format!("{} stolen", def.name),
            "A horse thief, if anyone saw. Its own folk will know it under you.",
            4.0,
        );
    }
    true
}

/// The place the hero's horse `id` was stolen from, if it was.
pub fn stolen_from(world: &World, h: Entity, id: &str) -> Option<String> {
    world.get::<Steeds>(h)?.get(id)?.stolen_from.clone()
}

/// The stolen horse the hero is on or leading, and where it was stolen from.
pub fn on_stolen(world: &mut World, h: Entity) -> Option<(Entity, String, String)> {
    let me = world.get::<Transform>(h)?.translation;
    let up = world.get::<Mounted>(h).map(|m| m.horse);
    let horses: Vec<(Entity, String, String, DVec3)> = world
        .query::<(Entity, &Horse, &Transform)>()
        .iter(world)
        .map(|(e, x, t)| (e, x.def.id.clone(), x.def.name.clone(), t.translation))
        .collect();
    horses.into_iter().find_map(|(e, id, name, at)| {
        let by = up == Some(e) || (at - me).with_y(0.0).length() <= LEADING_M;
        let from = stolen_from(world, h, &id)?;
        by.then_some((e, name, from))
    })
}

/// The folk of a stolen horse's place who see the hero on it raise the hue (`Update`).
fn known_on_it(world: &mut World) {
    let now = world.resource::<Time>().elapsed_secs_f64();
    {
        let mut k = world.resource_mut::<KnownOnIt>();
        if now < k.next {
            return;
        }
        k.next = now + LOOK_EVERY_S;
    }
    let Some(h) = hero(world) else { return };
    let Some((horse, name, from)) = on_stolen(world, h) else {
        return;
    };
    let Some((owner, folk)) = owner_of(&from) else {
        return;
    };
    let Some(me) = world.get::<Transform>(h).map(|t| t.translation) else {
        return;
    };
    let now_h = hours(world);
    let seers: Vec<(Entity, String)> = world
        .query::<(Entity, &Transform, &ResidentState, &crate::people::Person)>()
        .iter(world)
        .filter(|(_, _, s, p)| s.activity != Activity::Sleep && folk.contains(&p.id.as_str()))
        .filter(|(_, t, _, _)| {
            let to = (me - t.translation).with_y(0.0);
            let d = to.length();
            let ahead = (t.rotation * Vec3::NEG_Z).with_y(0.0).normalize_or_zero();
            d <= NEAR_M || (d <= KNOWN_M && ahead.dot(to.as_vec3().normalize_or_zero()) > 0.2)
        })
        .map(|(e, _, _, p)| (e, p.id.clone()))
        .collect();
    for (e, id) in seers {
        if crate::bodies::body(world, e).is_some() {
            continue;
        }
        let fresh = world
            .resource::<KnownOnIt>()
            .by
            .get(&e)
            .is_none_or(|&at| now_h - at >= AGAIN_H);
        if !fresh {
            continue;
        }
        world.resource_mut::<KnownOnIt>().by.insert(e, now_h);
        let whose = if id == owner {
            "my".to_string()
        } else {
            let o = person(world, owner)
                .and_then(|o| world.get::<Name>(o).map(|n| n.as_str().to_string()))
                .unwrap_or_else(|| "our".into());
            let first = o.split(' ').next().unwrap_or("our").to_string();
            if first == "our" {
                first
            } else {
                format!("{first}'s")
            }
        };
        let line = format!("That's {whose} {name}! Horse thief!");
        let speaker = world
            .get::<Name>(e)
            .map_or(String::new(), |n| n.as_str().to_string());
        world.write_message(engine::world::SpokenLine {
            mood: "shout".into(),
            to: Some(h),
            ..engine::world::SpokenLine::new(e, speaker, line)
        });
        // As one who saw it taken: the law's hue, with them its witness.
        let item = world
            .get::<Horse>(horse)
            .map_or(String::from("horse"), |x| format!("horse.{}", x.def.id));
        world.write_message(StoryEvent {
            kind: "crime".into(),
            actor: Some(h),
            target: Some(e),
            item: item.clone(),
            place: from.clone(),
            ..Default::default()
        });
        world.write_message(StoryEvent {
            kind: "horse_known".into(),
            actor: Some(e),
            target: Some(h),
            item,
            place: from.clone(),
            ..Default::default()
        });
    }
}

pub fn register(app: &mut App) {
    app.init_resource::<KnownOnIt>()
        .add_systems(Update, known_on_it);
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;
    use engine::world::interact::{Interact, Interactable};
    use engine_rpg::RpgRecords;
    use serde_json::json;

    #[derive(Resource, Default)]
    struct Heard(Vec<(String, String, Option<Entity>)>);

    fn record(mut evs: MessageReader<StoryEvent>, mut heard: ResMut<Heard>) {
        for e in evs.read() {
            heard.0.push((e.kind.clone(), e.item.clone(), e.target));
        }
    }

    fn app() -> (App, Entity) {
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
        app.insert_resource(crate::stage::Site::default());
        app.insert_resource(crate::Phase::Play);
        app.init_resource::<crate::view::View>();
        app.init_resource::<Heard>();
        crate::riding::register(&mut app);
        register(&mut app);
        app.add_systems(Update, record);
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                engine::world::Interactor,
                crate::Hero,
                Transform::from_translation(DVec3::new(0.0, 0.95, 0.0)),
                engine::world::physics::CharacterController::default(),
                engine_movement::player::PlayerControlled::default(),
                engine::world::animation::AnimationParams::default(),
                MoveIntent::default(),
            ))
            .id();
        engine::core::registry::call_api(
            &mut app.world,
            "rpg.new_character",
            json!({"name": "Wren", "origin": "lamplighter",
                   "points": ["agility", "perception"], "keepsake": "nothing"}),
        )
        .unwrap();
        app.update();
        (app, h)
    }

    fn heard(app: &App, kind: &str) -> Vec<(String, Option<Entity>)> {
        app.world
            .resource::<Heard>()
            .0
            .iter()
            .filter(|(k, _, _)| k == kind)
            .map(|(_, i, t)| (i.clone(), *t))
            .collect()
    }

    fn folk(app: &mut App, id: &str, name: &str, p: DVec3, look: DVec3) -> Entity {
        let d = look - p;
        app.world
            .spawn((
                Name::new(name.to_string()),
                Transform::from_translation(p)
                    .with_rotation(Quat::from_rotation_y((-d.x).atan2(-d.z) as f32)),
                {
                    let mut s = ResidentState::default();
                    s.activity = Activity::Work;
                    s
                },
                crate::people::Person { id: id.into() },
            ))
            .id()
    }

    /// Crouched by a horse for sale, E steals it: up on it, it is theirs, stolen from the
    /// stable, and the theft is told to the law (Imke's).
    #[test]
    fn crouched_e_steals_a_horse_for_sale() {
        let (mut app, h) = app();
        let imke = folk(
            &mut app,
            "imke_dunmore",
            "Imke Dunmore",
            DVec3::new(40.0, 0.0, 40.0),
            DVec3::new(40.0, 0.0, 30.0),
        );
        app.update();
        let hazel = crate::riding::horse_named(&mut app.world, "hazel").unwrap();
        let at = app.world.get::<Transform>(hazel).unwrap().translation;
        app.world.get_mut::<Transform>(h).unwrap().translation = at + DVec3::new(0.0, 0.95, -1.8);
        app.update();
        assert!(
            app.world
                .get::<Interactable>(hazel)
                .unwrap()
                .verb
                .starts_with("Buy Hazel")
        );
        app.world.get_mut::<MoveIntent>(h).unwrap().crouch = true;
        app.update();
        assert_eq!(
            app.world.get::<Interactable>(hazel).unwrap().verb,
            "Steal Hazel"
        );
        let chits = app.world.get::<engine_rpg::Belongings>(h).unwrap().chits;
        app.world.write_message(Interact {
            actor: h,
            target: hazel,
            from: DVec3::ZERO,
        });
        app.update();
        assert!(app.world.get::<Steeds>(h).unwrap().has("hazel"));
        assert_eq!(
            stolen_from(&app.world, h, "hazel").as_deref(),
            Some(crate::halfbell::STABLE)
        );
        assert_eq!(
            app.world.get::<engine_rpg::Belongings>(h).unwrap().chits,
            chits,
            "not paid for"
        );
        assert_eq!(app.world.get::<Mounted>(h).map(|m| m.horse), Some(hazel));
        // The recorder may have read this frame's news before the theft was written.
        app.update();
        assert_eq!(
            heard(&app, "crime"),
            vec![("horse.hazel".to_string(), None)]
        );
        assert_eq!(
            heard(&app, "horse_stolen"),
            vec![("hazel".to_string(), Some(imke))],
            "from Imke"
        );
    }

    /// Up on a stolen horse, one of its stable's folk who sees it shouts and raises the hue,
    /// once; one of them facing away far off, asleep, or a stranger, doesn't.
    #[test]
    fn the_folk_know_their_horse_under_a_thief() {
        let (mut app, h) = app();
        app.update();
        let hazel = crate::riding::horse_named(&mut app.world, "hazel").unwrap();
        assert!(steal(&mut app.world, h, hazel));
        app.update();
        app.world.resource_mut::<Heard>().0.clear();
        let me = app.world.get::<Transform>(h).unwrap().translation;
        let at = |x: f64, z: f64| DVec3::new(me.x + x, 0.0, me.z + z);
        // Facing away 12 m off, a stranger looking right at them, one asleep near.
        folk(&mut app, "pim", "Pim Hale", at(12.0, 0.0), at(30.0, 0.0));
        folk(&mut app, "garr", "Garr", at(-6.0, 0.0), me);
        let rook = folk(&mut app, "rook", "Rook Varr", at(0.0, 3.0), me);
        app.world.get_mut::<ResidentState>(rook).unwrap().activity = Activity::Sleep;
        app.update_n(30);
        assert!(
            heard(&app, "horse_known").is_empty(),
            "nobody of the stable sees"
        );
        // One of them in front, 10 m off.
        let ewan = folk(&mut app, "ewan", "Ewan Dray", at(0.0, -10.0), me);
        app.update_n(30);
        assert_eq!(
            heard(&app, "horse_known"),
            vec![("horse.hazel".to_string(), Some(h))]
        );
        assert_eq!(
            heard(&app, "crime"),
            vec![("horse.hazel".to_string(), Some(ewan))]
        );
        app.update_n(30);
        assert_eq!(heard(&app, "horse_known").len(), 1, "once");
    }
}
