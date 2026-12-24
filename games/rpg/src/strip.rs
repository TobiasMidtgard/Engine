//! Clothes off the fallen (the wiki's Stealth, "Disguises": "Wearing someone's clothes makes
//! you look like them from a distance").
//!
//! * **Taken.** E at someone lying out cold or dead in clothes that pass for someone (the
//!   watch's gambeson and green tabard, a caravan guard's, a warden's surcoat, a priest's
//!   habit: the disguise whose look they wear, [`coat_of`]): "Take Aldo Wren's watch coat".
//!   The body is laid on its back ([`crate::frisk::lay_on_back`]) and the hero kneels at its
//!   right shoulder and works it off (the animation's `strip_cloak` and `cloak_stripped`, its
//!   round 83, [`clip::STRIP_SECS`]: an arm drawn out of its sleeve, the body rolled away and
//!   the coat tugged from under it, laid back, the other arm out), and at
//!   [`clip::CLOAK_TAKEN_AT`] it is bundled in the hero's hand and in the pack, stolen from
//!   them; off one killed with a blade it is
//!   bloodied ([`BLOODIED`] of its condition: a worse disguise). They are left lying in their
//!   shirt ([`Stripped`]). Walking off before it is done leaves it on them. Story event
//!   `stripped` (actor the hero, target the body, item the coat).
//! * **Found in their shirt.** Whoever finds a stripped body knows what was taken ("They've had
//!   his coat off him!"): word goes round ([`engine_rpg::disguise::Sought`]), and for
//!   [`engine_rpg::disguise::SOUGHT_H`] game hours a disguise of that kind counts for
//!   [`engine_rpg::disguise::SOUGHT_KEEPS`] of itself, so those who wear the real thing look
//!   closer at a face in it, and sooner. Story event `stripped_found` (actor the body, target
//!   the finder, item what it passed for).
//!
//! As in Hitman, where a body left in its underclothes tells whoever finds it what to look for.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::StoryEvent;
use engine::world::animation::{AnimationParams, AnimationTrigger};
use engine::world::character::Appearance;
use engine::world::interact::{Interact, Interactable};
use engine_anim::build::humanoid as clip;
use engine_rpg::{Belongings, Quality, RpgRecords};
use engine_ui::toast::{self, ToastKind};

use crate::flow::hero;

/// The hero gets this near a body's chest (m) to take its coat.
pub const REACH_M: f64 = 1.6;
/// A coat off one killed with a blade keeps this much of its condition (torn and bloodied).
pub const BLOODIED: f32 = 0.5;
/// Walking this far from where the kneel began (m) leaves the coat on them.
const LEFT_M: f64 = 0.9;
/// What they are left in: a linen shirt.
pub const SHIRT: [f32; 3] = [0.6, 0.56, 0.47];
/// A body's chest in its frame (m, × height / 1.8; lying in a takedown's pose the head end
/// toward −Z) and, on its back, from its hips toward its head.
const CHEST_AT: Vec3 = Vec3::new(0.0, 0.0, -1.1);
const CHEST_ON_BACK: f32 = 0.45;
/// How near a body's clothes must be to a disguise's look (colour distance) to be that one.
const MATCH: f32 = 0.35;

/// A body whose coat was taken: what it was, what it passed for, and whether anyone has found
/// it so.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct Stripped {
    pub item: String,
    pub what: String,
    pub known: bool,
}

/// The hero taking a coat off a body.
#[derive(Resource, Debug, Clone)]
pub struct Stripping {
    pub body: Entity,
    pub item: String,
    pub t: f32,
    /// Where the hero knelt (feet).
    at: DVec3,
    took: bool,
}

/// The body whose coat the hero is taking.
pub fn stripping(world: &World) -> Option<Entity> {
    world.get_resource::<Stripping>().map(|s| s.body)
}

/// The prompt, at the chest of the body whose coat can be taken.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
struct StripReach {
    body: Option<Entity>,
}

fn param(world: &mut World, e: Entity, name: &str, v: f32) {
    let mut p = world.get::<AnimationParams>(e).cloned().unwrap_or_default();
    if p.get(name) != v {
        p.set(name, v);
        world.entity_mut(e).insert(p);
    }
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

/// The body's frame: its root and the way its head points.
fn frame(world: &World, body: Entity) -> Option<(DVec3, Vec3)> {
    let t = world.get::<Transform>(body)?;
    let f = (t.rotation * Vec3::NEG_Z)
        .with_y(0.0)
        .normalize_or(Vec3::NEG_Z);
    Some((t.translation, f))
}

/// A point in a frame (+X right, −Z ahead).
fn in_frame(root: DVec3, f: Vec3, local: Vec3) -> DVec3 {
    let right = f.cross(Vec3::Y);
    root + (right * local.x + Vec3::Y * local.y - f * local.z).as_dvec3()
}

fn feet(world: &World, h: Entity) -> Option<DVec3> {
    world
        .get::<Transform>(h)
        .map(|t| t.translation - DVec3::Y * 0.95)
}

fn chest(world: &World, body: Entity) -> Option<DVec3> {
    let k = crate::takedown::scale(world, body);
    if world.get::<crate::frisk::OnBack>(body).is_some() {
        let t = world.get::<Transform>(body)?;
        return Some(t.translation + (t.rotation * Vec3::Z * CHEST_ON_BACK * k).as_dvec3());
    }
    frame(world, body).map(|(root, f)| in_frame(root, f, CHEST_AT * k))
}

fn colour_gap(a: [f32; 3], b: [f32; 3]) -> f32 {
    Vec3::from(a).distance(Vec3::from(b))
}

/// The disguise whose look `body` wears (the same top, the accent where it shows, the nearest
/// colours), if any.
pub fn coat_of(world: &World, body: Entity) -> Option<String> {
    let records = world.get_resource::<RpgRecords>()?;
    let o = &world.get::<Appearance>(body)?.outfit;
    records
        .items
        .iter()
        .filter(|(_, d)| d.disguise.is_some())
        .filter_map(|(id, d)| {
            let look = d.look.as_ref()?;
            // A plain shirt is what one is left in, not a coat to take (the linen shirt off a
            // washing line passes in a crowd, but nobody strips a man of it).
            if look.top.as_deref() == Some("shirt")
                && look.accent_on.as_deref().unwrap_or("none") == "none"
            {
                return None;
            }
            if look.top.as_deref() != Some(o.top.as_str())
                || look.accent_on.as_deref().unwrap_or("none") != o.accent_on.as_str()
            {
                return None;
            }
            let gap = look.accent.map_or(0.0, |c| colour_gap(c, o.accent))
                + 0.5 * look.top_color.map_or(0.0, |c| colour_gap(c, o.top_color));
            (gap <= MATCH).then_some((gap, id.clone()))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, id)| id)
}

fn item_name(world: &World, item: &str) -> String {
    world
        .get_resource::<RpgRecords>()
        .and_then(|r| r.items.get(item))
        .map_or(item.replace('_', " "), |d| d.name.to_lowercase())
}

fn busy(world: &World) -> bool {
    stripping(world).is_some()
        || crate::frisk::frisking(world).is_some()
        || crate::bodies::carrying(world).is_some()
        || crate::bodies::putting_away(world)
        || crate::drag::dragging(world).is_some()
        || crate::escort::escorting(world).is_some()
        || crate::tend::tending(world).is_some()
        || crate::threaten::menacing(world).is_some()
        || crate::escort::cutting(world).is_some()
        || crate::takedown::busy(world)
        || crate::above::busy(world)
        || crate::bell::busy(world)
}

/// Whether `body` lies where its coat can be taken: down, not hidden, carried or dragged, its
/// coat still on.
fn takeable(world: &World, body: Entity) -> bool {
    crate::bodies::body(world, body).is_some()
        && !crate::bodies::hidden(world, body)
        && crate::bodies::carrying(world) != Some(body)
        && crate::drag::dragging(world) != Some(body)
        && !crate::bearers::borne(world, body)
        && world.get::<Stripped>(body).is_none()
        && world.get::<engine_npc::Animal>(body).is_none()
        && world.get::<crate::Hero>(body).is_none()
}

/// The nearest body whose coat the hero can take, its chest within [`REACH_M`].
pub fn strippable(world: &mut World, h: Entity) -> Option<Entity> {
    let me = feet(world, h)?;
    let all: Vec<Entity> = world
        .query_filtered::<Entity, With<Appearance>>()
        .iter(world)
        .collect();
    all.into_iter()
        .filter(|&e| e != h && takeable(world, e) && coat_of(world, e).is_some())
        .filter_map(|e| {
            let c = chest(world, e)?;
            let d = (c - me).with_y(0.0).length();
            (d <= REACH_M && (c.y - me.y).abs() < 1.2).then_some((d, e))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, e)| e)
}

/// The hero kneels at `body`'s side and starts taking its coat. False if it can't be.
pub fn begin(world: &mut World, body: Entity) -> bool {
    let Some(h) = hero(world) else { return false };
    if busy(world) || !takeable(world, body) {
        return false;
    }
    let Some(item) = coat_of(world, body) else {
        return false;
    };
    // On its back, the hero at its right shoulder (the animation's frame).
    let Some((root, turn)) = crate::frisk::lay_on_back(world, body) else {
        return false;
    };
    let k = crate::takedown::scale(world, h);
    let at = root + (turn * (clip::STRIPPER_AT * k)).as_dvec3();
    let face = turn * Quat::from_rotation_y(clip::STRIPPER_TURN.to_radians()) * Vec3::NEG_Z;
    crate::flow::place_hero(world, h, at, face);
    for (e, name) in [(h, clip::STRIP_CLOAK), (body, clip::CLOAK_STRIPPED)] {
        world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    }
    world.insert_resource(Stripping {
        body,
        item,
        t: 0.0,
        at,
        took: false,
    });
    true
}

/// Ends a coat taking where it is: the bundle out of the hand.
fn done(world: &mut World) {
    world.remove_resource::<Stripping>();
    if let Some(h) = hero(world) {
        param(world, h, engine_anim::strip::HOLDING_CLOAK, 0.0);
    }
}

/// The coat off `body` and into the hero's pack (stolen; bloodied off one knifed), the body
/// left in its shirt.
pub fn take(world: &mut World, h: Entity, body: Entity, item: &str) {
    let owner = world
        .get::<crate::people::Person>(body)
        .map_or_else(|| name_of(world, body), |p| p.id.clone());
    let bloodied = world.get::<crate::drag::Bled>(body).is_some();
    let added = world.resource_scope(|world, records: Mut<RpgRecords>| {
        let mut bag = world.get_mut::<Belongings>(h)?;
        bag.add_quality(&records, item, 1, Quality::Common, Some(&owner))
            .ok()?;
        if bloodied
            && let Some(s) = bag
                .stacks
                .iter_mut()
                .rev()
                .find(|s| s.item == item && s.worn.is_none() && s.condition >= 1.0)
        {
            s.condition = BLOODIED;
        }
        Some(())
    });
    if added.is_none() {
        return;
    }
    let what = world
        .get_resource::<RpgRecords>()
        .and_then(|r| r.items.get(item))
        .and_then(|d| d.disguise.as_ref())
        .map_or_else(String::new, |d| d.what.clone());
    if let Some(mut a) = world.get_mut::<Appearance>(body) {
        a.outfit.top = "shirt".into();
        a.outfit.top_color = SHIRT;
        a.outfit.accent_on = "none".into();
    }
    world.entity_mut(body).insert(Stripped {
        item: item.to_string(),
        what,
        known: false,
    });
    world.write_message(StoryEvent {
        kind: "stripped".into(),
        actor: Some(h),
        target: Some(body),
        item: item.to_string(),
        ..Default::default()
    });
    // (No UI in a headless world: the toasts need its theme.)
    if world.contains_resource::<engine_ui::Theme>() {
        let mut name = item_name(world, item);
        if let Some(c) = name.get_mut(0..1) {
            c.make_ascii_uppercase();
        }
        let text = if bloodied {
            "Torn and bloodied: it won't pass a close look."
        } else {
            "Stolen. Wear it to pass for one of them."
        };
        toast::notify(world, ToastKind::Info, "gilt_character", &name, text, 4.5);
    }
}

/// Kneeling, the coat coming off, and walking away before it does (`Update`).
fn strip(world: &mut World) {
    let Some(mut s) = world.get_resource::<Stripping>().cloned() else {
        return;
    };
    let Some(h) = hero(world) else {
        done(world);
        return;
    };
    let gone = world.get_entity(s.body).is_err()
        || crate::bodies::body(world, s.body).is_none()
        || feet(world, h).is_none_or(|p| (p - s.at).with_y(0.0).length() > LEFT_M);
    if gone && !s.took {
        done(world);
        return;
    }
    s.t += world.resource::<Time>().delta_secs();
    if !s.took && s.t >= clip::CLOAK_TAKEN_AT {
        s.took = true;
        let (body, item) = (s.body, s.item.clone());
        take(world, h, body, &item);
        param(world, h, engine_anim::strip::HOLDING_CLOAK, 1.0);
    }
    if s.t >= clip::STRIP_SECS {
        done(world);
        return;
    }
    world.insert_resource(s);
}

/// Whoever finds a stripped body knows what was taken, and word goes round (`Update`).
fn found_stripped(world: &mut World, mut seen: Local<MessageCursor<StoryEvent>>) {
    let found: Vec<(Entity, Option<Entity>)> = match world.get_resource::<Messages<StoryEvent>>() {
        Some(m) => seen
            .read(m)
            .filter(|e| matches!(e.kind.as_str(), "found_body" | "found_dead" | "viewed"))
            .filter_map(|e| Some((e.actor?, e.target)))
            .collect(),
        None => return,
    };
    for (body, finder) in found {
        let Some(st) = world.get::<Stripped>(body).cloned() else {
            continue;
        };
        if st.known {
            continue;
        }
        world.entity_mut(body).insert(Stripped {
            known: true,
            ..st.clone()
        });
        if !st.what.is_empty() {
            let now = engine_rpg::reputation::game_hours(world);
            world
                .get_resource_or_insert_with(engine_rpg::disguise::Sought::default)
                .add(&st.what, now);
        }
        if let Some(f) = finder.filter(|f| world.get_entity(*f).is_ok()) {
            let him = match world.get::<Appearance>(body) {
                Some(a) if a.sex < 0.5 => "her",
                _ => "his",
            };
            let coat = item_name(world, &st.item);
            let line = format!(
                "Someone's had {him} {coat} off {}!",
                if him == "his" { "him" } else { "her" }
            );
            crate::searches::say(world, f, None, &line);
        }
        world.write_message(StoryEvent {
            kind: "stripped_found".into(),
            actor: Some(body),
            target: finder,
            item: st.what.clone(),
            ..Default::default()
        });
    }
}

/// The prompt at the chest of a body whose coat can be taken (`Update`).
fn offer(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let now = if busy(world) {
        StripReach::default()
    } else {
        StripReach {
            body: strippable(world, h),
        }
    };
    let reach = {
        let mut q = world.query::<(Entity, &StripReach)>();
        q.iter(world).next().map(|(e, r)| (e, *r))
    };
    let (re, was) = match reach {
        Some(r) => r,
        None => {
            let e = world
                .spawn((
                    Name::new("take coat"),
                    StripReach::default(),
                    Transform::default(),
                    GlobalTransform::default(),
                    Interactable {
                        verb: "Take the coat".into(),
                        reach_m: 2.0,
                        enabled: false,
                        ..Default::default()
                    },
                ))
                .id();
            (e, StripReach::default())
        }
    };
    if now != was {
        let verb = now.body.and_then(|b| {
            let item = coat_of(world, b)?;
            Some(format!(
                "Take {}'s {}",
                name_of(world, b),
                item_name(world, &item)
            ))
        });
        if let Some(mut i) = world.get_mut::<Interactable>(re) {
            i.enabled = verb.is_some();
            if let Some(v) = verb {
                i.verb = v;
            }
        }
        world.entity_mut(re).insert(now);
    }
    if let Some(p) = now.body.and_then(|b| chest(world, b)) {
        let t = Transform::from_translation(p + DVec3::Y * 0.3);
        world.entity_mut(re).insert((t, GlobalTransform::from(t)));
    }
}

/// E at the prompt (`Update`).
fn use_strip(world: &mut World, mut seen: Local<MessageCursor<Interact>>) {
    let uses: Vec<Interact> = match world.get_resource::<Messages<Interact>>() {
        Some(m) => seen.read(m).copied().collect(),
        None => return,
    };
    for u in uses {
        if let Some(b) = world.get::<StripReach>(u.target).and_then(|r| r.body) {
            begin(world, b);
        }
    }
}

pub fn register(app: &mut App) {
    app.add_systems(Update, (offer, use_strip, strip, found_stripped).chain());
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;

    fn app() -> App {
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
                records: Some(engine_rpg::RpgRecords::base()),
            },
        ));
        crate::lids::register(&mut app);
        crate::takedown::register(&mut app);
        crate::searches::register(&mut app);
        crate::watch::register(&mut app);
        crate::bodies::register(&mut app);
        register(&mut app);
        app
    }

    fn hero_at(app: &mut App, feet: DVec3) -> Entity {
        app.world
            .spawn((
                Name::new("Wren"),
                engine::world::Interactor,
                crate::Hero,
                Belongings::default(),
                Transform::from_translation(feet + DVec3::Y * 0.95),
            ))
            .id()
    }

    /// One of the watch lying out cold on their face (the head toward −Z), in the watch's
    /// gambeson and green tabard.
    fn watchman_down(app: &mut App) -> Entity {
        let look = app
            .world
            .resource::<RpgRecords>()
            .items
            .get("watch_coat")
            .and_then(|d| d.look.clone())
            .unwrap();
        let mut a = Appearance::default();
        a.outfit.top = look.top.unwrap();
        a.outfit.top_color = look.top_color.unwrap();
        a.outfit.accent = look.accent.unwrap();
        a.outfit.accent_on = look.accent_on.unwrap();
        let v = app
            .world
            .spawn((
                Name::new("Aldo Wren"),
                Transform::default(),
                engine_rpg::Vitals::default(),
                engine_npc::NpcBrain::default(),
                crate::people::Person { id: "aldo".into() },
                a,
            ))
            .id();
        let b = engine_rpg::takedowns::brew("takedown.knockout").unwrap();
        engine_rpg::potions::give(&mut app.world, v, &b, Quality::Common, None, 0.0);
        app.world.entity_mut(v).insert(crate::takedown::TakenDown {
            how: engine_rpg::takedowns::How::Knockout,
            lying: true,
            in_bed: false,
            order: None,
            cold: true,
        });
        app.update_n(3);
        v
    }

    /// Out cold in the watch's coat: E at the chest kneels the hero at their side, facing
    /// them; the coat comes off into the pack, stolen from them; they lie in their shirt.
    /// Found so, the finder says what was taken and the watch's coat is sought.
    #[test]
    fn a_coat_is_taken_off_one_out_cold_and_found_missing() {
        let mut app = app();
        let v = watchman_down(&mut app);
        assert_eq!(coat_of(&app.world, v).as_deref(), Some("watch_coat"));
        let h = hero_at(&mut app, DVec3::new(0.9, 0.0, -1.0));
        app.update_n(2);
        assert_eq!(strippable(&mut app.world, h), Some(v));
        assert!(begin(&mut app.world, v));
        // Laid on its back where its hips were, the hero at its right shoulder facing it.
        let t = *app.world.get::<Transform>(v).unwrap();
        assert!(t.translation.distance(DVec3::new(0.0, 0.0, -0.6)) < 0.01);
        let at = app.world.get::<Transform>(h).unwrap().translation - DVec3::Y * 0.95;
        let want = t.translation + (t.rotation * clip::STRIPPER_AT).as_dvec3();
        assert!(at.distance(want) < 0.05, "{at} not {want}");
        let f = crate::flow::facing(&app.world, h);
        assert!(f.dot(Vec3::X) > 0.99, "{f}");
        app.update_n((clip::CLOAK_TAKEN_AT / 0.05) as usize + 2);
        assert_eq!(
            app.world
                .get::<AnimationParams>(h)
                .unwrap()
                .get(engine_anim::strip::HOLDING_CLOAK),
            1.0,
            "the coat bundled in the hand"
        );
        app.update_n(((clip::STRIP_SECS - clip::CLOAK_TAKEN_AT) / 0.05) as usize + 4);
        assert!(stripping(&app.world).is_none());
        let bag = app.world.get::<Belongings>(h).unwrap();
        let s = bag.stacks.iter().find(|s| s.item == "watch_coat").unwrap();
        assert_eq!(s.stolen_from.as_deref(), Some("aldo"));
        assert_eq!(s.condition, 1.0, "out cold: not bloodied");
        let a = app.world.get::<Appearance>(v).unwrap();
        assert_eq!(a.outfit.top, "shirt");
        assert_eq!(a.outfit.accent_on, "none");
        assert!(coat_of(&app.world, v).is_none());
        assert!(strippable(&mut app.world, h).is_none(), "only once");
        // Found in his shirt.
        let finder = app
            .world
            .spawn((
                Name::new("Brannoc"),
                Transform::from_translation(DVec3::new(0.0, 0.0, 4.0)),
            ))
            .id();
        app.world.write_message(StoryEvent {
            kind: "found_body".into(),
            actor: Some(v),
            target: Some(finder),
            item: "out_cold".into(),
            ..Default::default()
        });
        app.update_n(2);
        assert!(app.world.get::<Stripped>(v).unwrap().known);
        let now = engine_rpg::reputation::game_hours(&app.world);
        assert!(
            app.world
                .resource::<engine_rpg::disguise::Sought>()
                .on("watch", now)
        );
    }

    /// Walking off mid-kneel leaves the coat on them.
    #[test]
    fn walking_off_leaves_the_coat_on() {
        let mut app = app();
        let v = watchman_down(&mut app);
        let h = hero_at(&mut app, DVec3::new(0.9, 0.0, -1.0));
        app.update_n(2);
        assert!(begin(&mut app.world, v));
        app.update_n(10);
        crate::flow::place_hero(&mut app.world, h, DVec3::new(3.0, 0.0, -1.0), Vec3::X);
        app.update_n(2);
        assert!(stripping(&app.world).is_none());
        assert!(app.world.get::<Stripped>(v).is_none());
        assert_eq!(coat_of(&app.world, v).as_deref(), Some("watch_coat"));
    }
}
