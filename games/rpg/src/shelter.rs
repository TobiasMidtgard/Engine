//! Out of the weather: the hero under a doorway's lintel with the folk caught in a shower, and
//! a hand sheeting a woodpile as a storm brews.
//!
//! * **Under the lintel.** When the rain comes on, NPC AI's townsfolk out in it run for the
//!   nearest doorway and wait it out pressed in under the lintel, two or three strangers to a
//!   door ([`engine_npc::showers`]). A doorway now keeps the hero dry too: stood in under its
//!   lintel ([`under_a_lintel`]) counts as sheltered for the rules' wet and cold (the hero's
//!   air, `hunt::feel_the_air`). In the rain, near a doorway with room, "Shelter in the
//!   doorway": a step in under the lintel beside whoever is there, arms folded against the
//!   damp (`arms_folded`), facing the street; one of them passes a remark to the hero
//!   ("Where did that come from?"), and when it eases, says so ("That's easing off. I'll
//!   chance it."). Story word `rained_on`, as NPC AI's caught say it.
//! * **A sheet on the woodpile.** As a storm brews each household sends one out to sheet its
//!   woodpile ([`engine_npc::storm`]). Beside one at it, "Help sheet the woodpile": the hero
//!   packs at it with them (`pack_in`) and the sheet is on at once; their thanks, and the party
//!   sees a hand lent (`lent_a_hand`).
//!
//! A sudden shower empties a street into its doorways and fills it again when it passes; in
//! Red Dead Redemption 2 the townsfolk wait it out under the porches, and the hero can stand
//! with them.

use engine::prelude::*;
use engine::world::animation::{AnimationParams, AnimationTrigger};
use engine::world::interact::{Interact, Interactable};
use engine::world::{LineKind, SpokenLine, StoryEvent, WeatherState};
use engine_npc::showers::{Cover, IN_DOOR_M, SLOT_APART_M, SLOTS, Showers, Stage};
use engine_npc::storm::{COVER_S, Job, Storm};
use engine_rpg::Party;

use crate::flow::hero;

/// Under a doorway's lintel within this of its middle place (m, over the ground; its three
/// places are [`SLOT_APART_M`] apart), and no higher or lower than this (m).
pub const LINTEL_M: f64 = 0.9;
pub const LINTEL_RISE_M: f64 = 1.5;
/// "Shelter in the doorway" from this near a doorway's middle place (m).
pub const DOOR_NEAR_M: f64 = 3.0;
/// A place is taken with someone this near it (m).
pub const TAKEN_M: f64 = 0.35;
/// "Help sheet the woodpile" from this near one at it (m).
pub const SHEET_M: f64 = 2.4;
/// Sheltering, the hero stays within this of their place (m), or has stepped out.
pub const STAY_M: f64 = 0.8;
const SHELTER: &str = "Shelter in the doorway";
const SHEET: &str = "Help sheet the woodpile";
const ARMS: &str = "arms_folded";
const DEED: &str = "help";
const REMARKS: [&str; 4] = [
    "Where did that come from?",
    "Coming down in rods. Room for one more, mind the drip.",
    "It'll pass. They always do, sooner or later.",
    "And I'd just got the washing out.",
];
const EASING: &str = "That's easing off. I'll chance it.";
const THANKS: [&str; 2] = [
    "Bless you! Weigh that corner down, there. Good.",
    "That'll hold. Thank you, it's getting up something fierce.",
];

/// The hero sheltering: the doorway (its house), where they stand, and whether a remark has
/// been passed and the easing told.
#[derive(Debug, Clone, PartialEq)]
pub struct Sheltering {
    pub door: String,
    pub at: DVec3,
    pub remarked: bool,
    pub eased: bool,
}

/// The hero's doorways and sheets.
#[derive(Resource, Debug, Clone, Default)]
pub struct Shelter {
    pub under: Option<Sheltering>,
    /// The doorways sheltered in, in order.
    pub doors: Vec<String>,
    /// The households whose woodpile the hero helped sheet.
    pub sheeted: Vec<String>,
}

/// The use point for the weather.
#[derive(Component, Debug, Clone, Copy)]
struct WeatherPoint;

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn pos(world: &World, e: Entity) -> Option<DVec3> {
    world.get::<Transform>(e).map(|t| t.translation)
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

/// Raining as NPC AI's townsfolk take it.
pub fn raining(world: &World) -> bool {
    world
        .get_resource::<WeatherState>()
        .is_some_and(|w| w.is_raining() || w.precipitation_mm_h > 1.0)
}

/// The house a doorway belongs to (its key up to a `#`).
pub fn house_of(c: &Cover) -> &str {
    c.key.split('#').next().unwrap_or(&c.key)
}

/// A doorway's place `slot`: in under the lintel, along the wall (as NPC AI places its
/// caught).
pub fn place(c: &Cover, slot: usize) -> DVec3 {
    let right = DVec3::new(-c.out.z, 0.0, c.out.x);
    let side = match slot {
        0 => 0.0,
        1 => 1.0,
        _ => -1.0,
    };
    c.door + c.out * IN_DOOR_M + right * side * SLOT_APART_M
}

/// Is `p` in under a doorway's lintel?
pub fn under_a_lintel(world: &World, p: DVec3) -> bool {
    world.get_resource::<Showers>().is_some_and(|s| {
        s.covers.iter().any(|c| {
            let mid = place(c, 0);
            flat(mid, p) <= LINTEL_M && (p.y - mid.y).abs() <= LINTEL_RISE_M
        })
    })
}

/// A free place in a doorway: none of the caught there or on their way, and nobody stood on it.
fn free_slot(world: &World, c: &Cover) -> Option<(usize, DVec3)> {
    let s = world.get_resource::<Showers>()?;
    (0..SLOTS)
        .map(|k| (k, place(c, k)))
        .find(|(_, at)| s.caught.iter().all(|x| flat(x.at, *at) > TAKEN_M))
}

/// The doorway with room nearest `me`, within [`DOOR_NEAR_M`].
fn doorway_near(world: &World, me: DVec3) -> Option<(Cover, DVec3)> {
    let s = world.get_resource::<Showers>()?;
    s.covers
        .iter()
        .filter(|c| flat(place(c, 0), me) <= DOOR_NEAR_M)
        .filter_map(|c| Some((c.clone(), free_slot(world, c)?.1)))
        .min_by(|a, b| flat(place(&a.0, 0), me).total_cmp(&flat(place(&b.0, 0), me)))
}

fn say(world: &mut World, who: Entity, to: Entity, line: &str) {
    let name = name_of(world, who);
    world.write_message(SpokenLine {
        kind: LineKind::Bark,
        to: Some(to),
        ..SpokenLine::new(who, name, line)
    });
}

fn set_param(world: &mut World, e: Entity, name: &str, v: f32) {
    if let Some(mut p) = world.get_mut::<AnimationParams>(e)
        && p.get(name) != v
    {
        p.set(name, v);
    }
}

/// The hero steps in under the lintel of the doorway with room near them, facing the street,
/// arms folded. False when it isn't raining, they are under one already, or no doorway near
/// has room.
pub fn shelter(world: &mut World, h: Entity) -> bool {
    let Some(me) = pos(world, h) else {
        return false;
    };
    if !raining(world) || under_a_lintel(world, me) {
        return false;
    }
    let Some((c, at)) = doorway_near(world, me) else {
        return false;
    };
    if let Some(mut t) = world.get_mut::<Transform>(h) {
        t.translation = at;
    }
    crate::flow::face(world, h, c.out.as_vec3());
    set_param(world, h, ARMS, 1.0);
    let house = house_of(&c).to_string();
    world.write_message(StoryEvent {
        kind: "rained_on".into(),
        actor: Some(h),
        item: house.clone(),
        place: house.clone(),
        ..Default::default()
    });
    let mut s = world.resource_mut::<Shelter>();
    s.doors.push(house.clone());
    s.under = Some(Sheltering {
        door: house,
        at,
        remarked: false,
        eased: false,
    });
    true
}

/// Sheltering: a remark from one under the same lintel, the easing told when it passes; the
/// hero stepped out, arms down again (`Update`).
fn under(world: &mut World) {
    let Some(mut u) = world.resource::<Shelter>().under.clone() else {
        return;
    };
    let Some(h) = hero(world) else {
        world.resource_mut::<Shelter>().under = None;
        return;
    };
    if pos(world, h).is_none_or(|me| flat(me, u.at) > STAY_M) {
        set_param(world, h, ARMS, 0.0);
        world.resource_mut::<Shelter>().under = None;
        return;
    }
    // Those under the same lintel with the hero.
    let with: Vec<Entity> = world.get_resource::<Showers>().map_or_else(Vec::new, |s| {
        s.caught
            .iter()
            .filter(|x| x.door == u.door && matches!(x.stage, Stage::Under(_)))
            .map(|x| x.who)
            .collect()
    });
    let wet = raining(world);
    if let Some(&who) = with.first() {
        if !u.remarked && wet {
            let n = world.resource::<Shelter>().doors.len();
            say(world, who, h, REMARKS[n % REMARKS.len()]);
            u.remarked = true;
        } else if !u.eased && !wet {
            say(world, who, h, EASING);
            u.eased = true;
        }
    }
    world.resource_mut::<Shelter>().under = Some(u);
}

/// The one sheeting a woodpile near the hero: its index among the storm's tasks, who, the
/// household, and the way to the pile.
fn sheeting_near(world: &World, me: DVec3) -> Option<(usize, Entity, String, DVec3)> {
    let storm = world.get_resource::<Storm>()?;
    let done = &world.get_resource::<Shelter>()?.sheeted;
    storm
        .tasks
        .iter()
        .enumerate()
        .filter_map(|(k, t)| match &t.job {
            Job::Cover { home } if t.began.is_some() && !done.contains(home) => {
                Some((k, t, home.clone()))
            }
            _ => None,
        })
        .filter(|(_, t, _)| flat(t.at, me) <= SHEET_M)
        .min_by(|a, b| flat(a.1.at, me).total_cmp(&flat(b.1.at, me)))
        .map(|(k, t, home)| (k, t.who, home, t.face))
}

/// The hero helps one sheeting its household's woodpile: the sheet is on at once, their thanks
/// and the party's eye on it. False with nobody at a woodpile near.
pub fn sheet(world: &mut World, h: Entity) -> bool {
    let Some(me) = pos(world, h) else {
        return false;
    };
    let Some((k, who, home, face)) = sheeting_near(world, me) else {
        return false;
    };
    // Packed at it long enough: the storm's own clock puts the sheet on at its next step.
    if let Some(mut storm) = world.get_resource_mut::<Storm>()
        && let Some(t) = storm.tasks.get_mut(k)
        && let Some(b) = t.began
    {
        t.began = Some(b - COVER_S);
    }
    crate::flow::face(world, h, face.as_vec3());
    world.write_message(AnimationTrigger {
        entity: h,
        name: "pack_in".into(),
    });
    let n = world.resource::<Shelter>().sheeted.len();
    say(world, who, h, THANKS[n % THANKS.len()]);
    world.write_message(StoryEvent {
        kind: "lent_a_hand".into(),
        actor: Some(h),
        target: Some(who),
        item: "woodpile".into(),
        place: home.clone(),
        ..Default::default()
    });
    world.resource_mut::<Shelter>().sheeted.push(home);
    let members: Vec<Entity> = world
        .get::<Party>(h)
        .map(|party| party.members.iter().filter_map(|m| m.who).collect())
        .unwrap_or_default();
    for m in members {
        engine_rpg::party::approve(world, h, m, DEED, None);
    }
    true
}

/// What the hero may do about the weather now; where the prompt goes and from how far.
fn offer(world: &mut World) -> Option<(String, DVec3, f32)> {
    let h = hero(world)?;
    let me = pos(world, h)?;
    if let Some((_, who, ..)) = sheeting_near(world, me) {
        let at = pos(world, who)? + DVec3::Y * 1.2;
        return Some((SHEET.to_string(), at, SHEET_M as f32 + 0.4));
    }
    if world.resource::<Shelter>().under.is_some() || !raining(world) || under_a_lintel(world, me) {
        return None;
    }
    let (_, at) = doorway_near(world, me)?;
    Some((
        SHELTER.to_string(),
        at + DVec3::Y * 1.6,
        DOOR_NEAR_M as f32 + 0.4,
    ))
}

/// The use point for the weather: one prompt at a time (`Update`).
fn prompts(world: &mut World) {
    let want = offer(world);
    let found = world
        .query_filtered::<Entity, With<WeatherPoint>>()
        .iter(world)
        .next();
    let e = match (found, &want) {
        (Some(e), _) => e,
        (None, Some(_)) => world
            .spawn((
                Name::new("weather use point"),
                Transform::IDENTITY,
                GlobalTransform::IDENTITY,
                WeatherPoint,
                Interactable {
                    enabled: false,
                    ..Interactable::new(SHELTER).reach(3.4)
                },
            ))
            .id(),
        (None, None) => return,
    };
    if let Some((_, at, _)) = &want {
        let t = Transform::from_translation(*at);
        world.entity_mut(e).insert((t, GlobalTransform::from(t)));
    }
    if let Some(mut i) = world.get_mut::<Interactable>(e) {
        let on = want.is_some();
        if i.enabled != on {
            i.enabled = on;
        }
        if let Some((verb, _, reach)) = want {
            if i.verb != verb {
                i.verb = verb;
            }
            if i.reach_m != reach {
                i.reach_m = reach;
            }
        }
    }
}

/// The use key on the weather's use point (`Update`).
fn use_point(
    mut commands: Commands,
    mut used: MessageReader<Interact>,
    points: Query<&Interactable, With<WeatherPoint>>,
) {
    for u in used.read() {
        let Ok(i) = points.get(u.target) else {
            continue;
        };
        let (actor, verb) = (u.actor, i.verb.clone());
        commands.queue(move |world: &mut World| {
            if hero(world) != Some(actor) {
                return;
            }
            let done = if verb == SHEET {
                sheet(world, actor)
            } else {
                shelter(world, actor)
            };
            if !done {
                tracing::debug!("shelter: nothing for {verb}");
            }
        });
    }
}

/// The weather, the doorways and the hero in them, for the tour's log.
pub fn summary(world: &mut World) -> String {
    let wet = raining(world);
    let (covers, caught) = world
        .get_resource::<Showers>()
        .map_or((0, 0), |s| (s.covers.len(), s.caught.len()));
    let (brewing, tasks, piles) = world
        .get_resource::<Storm>()
        .map_or((false, 0, 0), |s| (s.brewing, s.tasks.len(), s.piles.len()));
    let me = hero(world).and_then(|h| pos(world, h));
    let lintel = me.is_some_and(|p| under_a_lintel(world, p));
    let s = world.resource::<Shelter>().clone();
    let offered = offer(world).map(|o| o.0);
    format!(
        "raining {wet}, {covers} doorways, {caught} caught; storm brewing {brewing}, {tasks} \
         jobs, {piles} sheets; hero under a lintel {lintel}, sheltering {:?}, doors {:?}, \
         sheeted {:?}, offered {offered:?}",
        s.under, s.doors, s.sheeted
    )
}

pub fn register(app: &mut App) {
    app.init_resource::<Shelter>()
        .add_systems(Update, (prompts, use_point, under).chain());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A doorway's places are in under the lintel, side by side along the wall, the middle one
    /// before the door; the hero stood in any of them is under it, a step out in the street is
    /// not.
    #[test]
    fn a_doorways_places_are_under_its_lintel() {
        let mut world = World::new();
        let c = Cover {
            key: "westend.holm".into(),
            door: DVec3::new(0.0, 2.0, 0.0),
            out: DVec3::NEG_Z,
        };
        let mid = place(&c, 0);
        assert!((mid - DVec3::new(0.0, 2.0, 0.7)).length() < 1e-9, "{mid:?}");
        assert!((flat(place(&c, 1), mid) - SLOT_APART_M).abs() < 1e-9);
        assert!((flat(place(&c, 2), place(&c, 1)) - 2.0 * SLOT_APART_M).abs() < 1e-9);
        let mut showers = Showers::default();
        showers.covers = vec![c.clone()];
        world.insert_resource(showers);
        for k in 0..SLOTS {
            assert!(under_a_lintel(&world, place(&c, k)), "slot {k}");
        }
        assert!(!under_a_lintel(&world, c.door + c.out * 2.0));
        assert_eq!(house_of(&c), "westend.holm");
        assert_eq!(free_slot(&world, &c).map(|s| s.0), Some(0));
    }
}
