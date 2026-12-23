//! Wounded, not killed (the wiki's Companions, "When they go down": "a companion who falls is
//! wounded, not killed: they get up after the fight, with an injury that needs treating").
//! Below Hard a companion at no health goes down instead of dying and gets up once the fight
//! has moved on (NPC AI's essential companions, [`crate::party`]); here the fall leaves its
//! mark:
//!
//! * **Hurt in the fall.** One who goes down takes a bad wound to the left forearm
//!   ([`FALL_WOUND`]: crippled, short of hanging dead, so the shield stays on it), kept in
//!   their [`BodyInjuries`] like any other ([`Wounded`]). The rules don't let it mend until it
//!   is seen to, and those who travel with the player wait for them to do it
//!   (`engine_rpg::wounds`).
//! * **Up, the arm carried.** Up again, they carry the arm across them (the animation's
//!   `sling_l`) and walk a little hunched over it (`clutch`) while it is unbound, and say so:
//!   "I'll live. But this arm's no use till it's bound."
//! * **Bound.** Out of a fight, E by them with a bandage (or a healer's satchel) in the pack:
//!   "Bind Vessa's arm". They stop, take the linen and bind it themselves, the forearm lifted
//!   across the front and the bandage wound round it and tied off (the animation's `bandage`,
//!   [`clip::BANDAGE_SECS`]; `rpg.treat` from the hero's pack dresses it, and the linen stays
//!   on the forearm). Dressed, it mends over a day or so (faster asleep); the arm stays in its
//!   sling till it is no longer hurt ([`INJURED`]), and they go on with the hero.
//!
//! On Hard and up a companion can die instead, and nothing here happens. As Dragon Age:
//! Origins' injuries after a fall, and Kingdom Come: Deliverance's bandaging.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::core::registry::call_api;
use engine::prelude::*;
use engine::world::animation::AnimationParams;
use engine::world::combat::{BodyInjuries, BodyZone};
use engine::world::interact::{Interact, Interactable};
use engine::world::{SpokenLine, StoryEvent};
use engine_anim::build::humanoid as clip;
use engine_npc::{NpcBrain, NpcOrder};
use engine_rpg::Belongings;
use engine_rpg::wounds::{BANDAGE, Care, INJURED, SATCHEL};
use engine_ui::toast::{self, ToastKind};
use serde_json::json;

use crate::flow::hero;

/// The part the fall hurts.
pub const ARM: BodyZone = BodyZone::ForearmL;
/// How badly: crippled (the rules' 0.5), short of the arm hanging dead (the animation's 0.6).
pub const FALL_WOUND: f32 = 0.55;
/// The hero within this of them (m) is offered to bind it.
pub const REACH_M: f64 = 2.4;
/// Unbound, they walk this hunched over it (0..1).
pub const HUNCHED: f32 = 0.35;
/// They stand still to bind it this long (s): the clip and a breath after.
pub const BIND_S: f32 = clip::BANDAGE_SECS + 0.4;
/// How often the slings are looked at (s).
const EVERY_S: f32 = 0.25;

/// One hurt in a fall, the part it hurt.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Wounded {
    pub zone: BodyZone,
}

/// One binding their wound, stood still: how long, and the order put by for it.
#[derive(Component, Debug, Clone, Copy)]
pub struct Binding {
    pub t: f32,
    order: Option<NpcOrder>,
}

/// The prompt by a hurt companion: whose arm.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct BindPrompt {
    pub who: Option<Entity>,
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

fn first_name(world: &World, e: Entity) -> String {
    name_of(world, e)
        .split_whitespace()
        .next()
        .unwrap_or("them")
        .to_string()
}

fn say(world: &mut World, who: Entity, to: Option<Entity>, mood: &str, line: &str) {
    let speaker = name_of(world, who);
    world.write_message(SpokenLine {
        mood: mood.into(),
        to,
        ..SpokenLine::new(who, speaker, line)
    });
}

fn note(world: &mut World, kind: ToastKind, title: &str, text: &str) {
    if world.contains_resource::<engine_ui::Theme>() {
        toast::notify(world, kind, "heart", title, text, 4.5);
    }
}

fn feet(world: &World, e: Entity) -> Option<DVec3> {
    let p = world.get::<Transform>(e)?.translation;
    Some(if world.get::<crate::Hero>(e).is_some() {
        p - DVec3::Y * 0.95
    } else {
        p
    })
}

fn param(world: &mut World, e: Entity, name: &str, v: f32) {
    let mut p = world.get::<AnimationParams>(e).cloned().unwrap_or_default();
    if p.get(name) != v {
        p.set(name, v);
        world.entity_mut(e).insert(p);
    }
}

fn down(world: &World, e: Entity) -> bool {
    world
        .get::<engine_npc::NpcVitals>(e)
        .is_some_and(|v| v.downed)
}

/// How bad the fall's wound is now.
pub fn wound(world: &World, e: Entity) -> f32 {
    let Some(w) = world.get::<Wounded>(e) else {
        return 0.0;
    };
    world
        .get::<BodyInjuries>(e)
        .map_or(0.0, |i| i.get(w.zone).wound)
}

/// Whether the fall's wound has been seen to (bound or treated).
pub fn dressed(world: &World, e: Entity) -> bool {
    let Some(w) = world.get::<Wounded>(e) else {
        return true;
    };
    world
        .get::<Care>(e)
        .is_some_and(|c| c.zones[w.zone.index()].dressed)
}

/// What the hero would bind it with: a satchel (kept) or a bandage (used).
fn linen(world: &World, h: Entity) -> Option<&'static str> {
    let b = world.get::<Belongings>(h)?;
    if b.count(SATCHEL) > 0 {
        Some(SATCHEL)
    } else if b.count(BANDAGE) > 0 {
        Some(BANDAGE)
    } else {
        None
    }
}

/// `e` goes down: the fall hurts their arm (once; a second fall on a hurt arm opens it again).
pub fn hurt_in_fall(world: &mut World, e: Entity) {
    let mut inj = world.get::<BodyInjuries>(e).copied().unwrap_or_default();
    let z = inj.get_mut(ARM);
    z.wound = z.wound.max(FALL_WOUND);
    world.entity_mut(e).insert((inj, Wounded { zone: ARM }));
}

/// Companions down and up (NPC AI's story events): hurt in the fall, and saying so once up
/// (`Update`).
fn falls(world: &mut World, mut cursor: Local<MessageCursor<StoryEvent>>) {
    let evs: Vec<(String, Entity)> = match world.get_resource::<Messages<StoryEvent>>() {
        Some(m) => cursor
            .read(m)
            .filter(|e| e.kind == "companion_down" || e.kind == "companion_up")
            .filter_map(|e| Some((e.kind.clone(), e.actor?)))
            .collect(),
        None => return,
    };
    for (kind, e) in evs {
        if world.get_entity(e).is_err() {
            continue;
        }
        if kind == "companion_down" {
            hurt_in_fall(world, e);
        } else if world.get::<Wounded>(e).is_some() && !dressed(world, e) {
            let h = hero(world);
            say(
                world,
                e,
                h,
                "pained",
                "I'll live. But this arm's no use till it's bound.",
            );
            let name = name_of(world, e);
            note(
                world,
                ToastKind::Bad,
                &format!("{name} is hurt"),
                "Their arm needs binding: a bandage, or a healer.",
            );
        }
    }
}

/// The hurt arm carried in its sling, hunched over while unbound; off once it no longer hurts
/// (`Update`).
fn slings(world: &mut World, mut next: Local<f32>) {
    *next -= world.resource::<Time>().delta_secs();
    if *next > 0.0 {
        return;
    }
    *next = EVERY_S;
    let hurt: Vec<Entity> = world
        .query_filtered::<Entity, With<Wounded>>()
        .iter(world)
        .collect();
    for e in hurt {
        let healed = wound(world, e) < INJURED;
        let (sling, hunched) = if healed || down(world, e) {
            (0.0, 0.0)
        } else if dressed(world, e) {
            (1.0, 0.0)
        } else {
            (1.0, HUNCHED)
        };
        param(world, e, clip::SLING[0], sling);
        param(world, e, clip::CLUTCH, hunched);
        if healed {
            world.entity_mut(e).remove::<Wounded>();
        }
    }
}

/// The hurt companion the hero could bind now: out of a fight, standing, unbound, near, and
/// linen in the pack.
pub fn reachable(world: &mut World, h: Entity) -> Option<Entity> {
    if crate::rest::fight_on(world) || linen(world, h).is_none() {
        return None;
    }
    let me = feet(world, h)?;
    let hurt: Vec<Entity> = world
        .query_filtered::<Entity, (With<Wounded>, Without<Binding>)>()
        .iter(world)
        .collect();
    hurt.into_iter()
        .filter(|e| !down(world, *e) && !dressed(world, *e) && wound(world, *e) >= INJURED)
        .filter_map(|e| Some((e, feet(world, e)?.distance(me))))
        .filter(|(_, d)| *d <= REACH_M)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(e, _)| e)
}

/// The hero hands `e` the linen and they bind their arm themselves. False if they can't.
pub fn bind(world: &mut World, e: Entity) -> bool {
    let Some(h) = hero(world) else { return false };
    if world.get::<Binding>(e).is_some() || dressed(world, e) || linen(world, h).is_none() {
        return false;
    }
    let ok = call_api(
        world,
        "rpg.treat",
        json!({"how": "bandage", "who": e.to_bits(), "from": h.to_bits()}),
    )
    .is_ok_and(|r| r["ok"] == true);
    if !ok {
        return false;
    }
    // Stood still for it, turned to the hero.
    let order = world.get::<NpcBrain>(e).and_then(|b| b.order);
    if let Some(at) = feet(world, e) {
        if let Some(mut b) = world.get_mut::<NpcBrain>(e) {
            b.order = Some(NpcOrder::Hold { at });
        }
        if let Some(me) = feet(world, h)
            && let Some(q) = crate::alarm::facing_turn((me - at).as_vec3())
            && let Some(mut t) = world.get_mut::<Transform>(e)
        {
            t.rotation = q;
        }
    }
    world.entity_mut(e).insert(Binding { t: 0.0, order });
    say(
        world,
        e,
        Some(h),
        "",
        "Give it here. Hold that end... there.",
    );
    true
}

/// Binding: stood still for the clip, then on again with a word (`Update`).
fn binding(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let all: Vec<(Entity, Binding)> = world
        .query::<(Entity, &Binding)>()
        .iter(world)
        .map(|(e, b)| (e, *b))
        .collect();
    for (e, mut b) in all {
        b.t += dt;
        if b.t < BIND_S {
            world.entity_mut(e).insert(b);
            continue;
        }
        world.entity_mut(e).remove::<Binding>();
        if let Some(mut brain) = world.get_mut::<NpcBrain>(e)
            && matches!(brain.order, Some(NpcOrder::Hold { .. }))
        {
            brain.order = b.order;
        }
        let h = hero(world);
        say(world, e, h, "", "That's better. My thanks.");
        world.write_message(StoryEvent {
            kind: "wound_bound".into(),
            actor: h,
            target: Some(e),
            ..Default::default()
        });
    }
}

/// The prompt at the hurt companion: "Bind Vessa's arm" (`Update`).
fn offer(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let who = reachable(world, h);
    let verb = who.map(|e| format!("Bind {}'s arm", first_name(world, e)));
    // At the arm, a little toward the hero (so it, not their talk, is picked).
    let spot = who.and_then(|e| {
        let (them, me) = (feet(world, e)?, feet(world, h)?);
        let toward = (me - them).with_y(0.0).normalize_or(DVec3::Z);
        Some(them + toward * 0.5 + DVec3::Y * 1.1)
    });
    let found = {
        let mut q = world.query::<(Entity, &BindPrompt)>();
        q.iter(world).next().map(|(e, p)| (e, *p))
    };
    let (pe, was) = match found {
        Some(f) => f,
        None => {
            let blank = BindPrompt { who: None };
            let e = world
                .spawn((
                    Name::new("bind arm"),
                    blank,
                    Transform::default(),
                    GlobalTransform::default(),
                    Interactable {
                        verb: "bind".into(),
                        reach_m: 3.0,
                        enabled: false,
                        ..Default::default()
                    },
                ))
                .id();
            (e, blank)
        }
    };
    let now = BindPrompt { who };
    if now != was {
        if let Some(mut i) = world.get_mut::<Interactable>(pe) {
            i.enabled = verb.is_some();
            if let Some(v) = verb {
                i.verb = v;
            }
        }
        world.entity_mut(pe).insert(now);
    }
    if let Some(p) = spot {
        let t = Transform::from_translation(p);
        world.entity_mut(pe).insert((t, GlobalTransform::from(t)));
    }
}

/// E at the prompt (`Update`).
fn use_prompt(world: &mut World, mut seen: Local<MessageCursor<Interact>>) {
    let uses: Vec<Interact> = match world.get_resource::<Messages<Interact>>() {
        Some(m) => seen.read(m).copied().collect(),
        None => return,
    };
    for u in uses {
        if let Some(BindPrompt { who: Some(e) }) = world.get::<BindPrompt>(u.target).copied() {
            bind(world, e);
        }
    }
}

/// What the tour logs.
pub fn summary(world: &mut World) -> String {
    let hurt: Vec<Entity> = world
        .query_filtered::<Entity, With<Wounded>>()
        .iter(world)
        .collect();
    let mut out = Vec::new();
    for e in hurt {
        let p = world.get::<AnimationParams>(e);
        out.push(format!(
            "{}: wound {:.2} dressed {} down {} binding {} sling {:.1} hunched {:.2}",
            name_of(world, e),
            wound(world, e),
            dressed(world, e),
            down(world, e),
            world.get::<Binding>(e).is_some(),
            p.map_or(0.0, |p| p.get(clip::SLING[0])),
            p.map_or(0.0, |p| p.get(clip::CLUTCH)),
        ));
    }
    if out.is_empty() {
        "nobody hurt in a fall".into()
    } else {
        out.join("; ")
    }
}

pub fn register(app: &mut App) {
    app.add_systems(Update, (falls, slings, offer, use_prompt, binding).chain());
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;
    use engine_rpg::RpgRecords;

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
                records: Some(RpgRecords::base()),
            },
        ));
        register(&mut app);
        app
    }

    fn vessa(app: &mut App) -> Entity {
        app.world
            .spawn((
                Name::new("Vessa Thorn"),
                Belongings::default(),
                Transform::from_xyz(1.2, 0.0, 0.0),
                NpcBrain::default(),
            ))
            .id()
    }

    fn hero(app: &mut App, bandages: u32) -> Entity {
        let mut bag = Belongings::default();
        if bandages > 0 {
            bag.stacks.push(engine_rpg::Stack::new(BANDAGE, bandages));
        }
        app.world
            .spawn((
                Name::new("Wren"),
                engine::world::Interactor,
                crate::Hero,
                bag,
                Transform::from_xyz(0.0, 0.95, 0.0),
            ))
            .id()
    }

    fn told(app: &mut App, kind: &str, actor: Entity) {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(actor),
            ..Default::default()
        });
    }

    fn heard(app: &App, cursor: &mut MessageCursor<SpokenLine>) -> Vec<String> {
        let m = app.world.resource::<Messages<SpokenLine>>();
        cursor.read(m).map(|l| l.text.clone()).collect()
    }

    fn params(app: &App, e: Entity) -> (f32, f32) {
        let p = app
            .world
            .get::<AnimationParams>(e)
            .cloned()
            .unwrap_or_default();
        (p.get(clip::SLING[0]), p.get(clip::CLUTCH))
    }

    /// Down, she is hurt in the fall; up, she carries the arm and says it wants binding.
    #[test]
    fn she_goes_down_and_gets_up_with_her_arm_carried() {
        let mut app = app();
        let v = vessa(&mut app);
        let mut said = MessageCursor::<SpokenLine>::default();
        told(&mut app, "companion_down", v);
        app.update_n(2);
        assert!(app.world.get::<Wounded>(v).is_some());
        assert!((wound(&app.world, v) - FALL_WOUND).abs() < 1e-4);
        told(&mut app, "companion_up", v);
        let mut lines = Vec::new();
        for _ in 0..8 {
            app.update();
            lines.extend(heard(&app, &mut said));
        }
        assert!(
            lines.iter().any(|l| l.contains("till it's bound")),
            "{lines:?}"
        );
        assert_eq!(params(&app, v), (1.0, HUNCHED));
    }

    /// With a bandage, E binds it: she stops and binds it herself from the hero's pack (the
    /// linen gone, the wound dressed), the sling kept but no longer hunched; healed, the
    /// sling comes off.
    #[test]
    fn the_hero_hands_her_the_linen_and_she_binds_it() {
        let mut app = app();
        let v = vessa(&mut app);
        let h0 = hero(&mut app, 0);
        hurt_in_fall(&mut app.world, v);
        app.update_n(3);
        assert_eq!(
            reachable(&mut app.world, h0),
            None,
            "nothing to bind it with"
        );
        app.world
            .get_mut::<Belongings>(h0)
            .unwrap()
            .stacks
            .push(engine_rpg::Stack::new(BANDAGE, 1));
        assert_eq!(reachable(&mut app.world, h0), Some(v));
        app.update_n(2);
        let prompt = {
            let mut q = app.world.query::<(Entity, &BindPrompt, &Interactable)>();
            q.iter(&app.world)
                .map(|(e, p, i)| (e, p.who, i.verb.clone(), i.enabled))
                .next()
                .unwrap()
        };
        assert_eq!(prompt.1, Some(v));
        assert_eq!(prompt.2, "Bind Vessa's arm");
        assert!(prompt.3);
        app.world.write_message(Interact {
            actor: h0,
            target: prompt.0,
            from: DVec3::ZERO,
        });
        app.update_n(2);
        assert!(app.world.get::<Binding>(v).is_some());
        assert!(dressed(&app.world, v));
        assert_eq!(app.world.get::<Belongings>(h0).unwrap().count(BANDAGE), 0);
        assert!(matches!(
            app.world.get::<NpcBrain>(v).unwrap().order,
            Some(NpcOrder::Hold { .. })
        ));
        app.update_n((BIND_S / 0.05) as usize + 2);
        assert!(app.world.get::<Binding>(v).is_none());
        assert_eq!(app.world.get::<NpcBrain>(v).unwrap().order, None);
        assert_eq!(params(&app, v), (1.0, 0.0));
        // Mended past hurting: the sling off.
        app.world
            .get_mut::<BodyInjuries>(v)
            .unwrap()
            .get_mut(ARM)
            .wound = 0.1;
        app.update_n(8);
        assert!(app.world.get::<Wounded>(v).is_none());
        assert_eq!(params(&app, v), (0.0, 0.0));
    }
}
