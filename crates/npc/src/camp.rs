//! A gang holding a place (the Burnt Mill's bandits): each [`Bandit`] has a [`Post`], and the
//! gang as a whole is quiet until it is raised.
//!
//! * The **lookout** holds a spot watching a place (the mill's trough): anyone who stops there
//!   for [`LOITER_S`] raises the gang with a shout (a loud noise, [`StoryEvent`] `raise`).
//!   A member who sees a foe and fights, or is hurt, raises it too; a guard dog's barking (a
//!   noise, `guard.rs`) brings them to look.
//! * **Ambushers** keep hidden in their spot (the AI hands their body to the level: they do not
//!   move or show) until the raised gang's quarry is inside their yard, a member is hurt, or
//!   [`AMBUSH_WAIT_S`] has passed: then they spring ([`StoryEvent`] `ambush`) at the quarry.
//! * The **archer at the window** holds it and shoots from there; whoever reaches her within
//!   [`REACH_M`] puts her to flight (a short fright) to her fall-back spot, where she holds
//!   again.
//! * The **leader behind her barricade** holds it, fighting whoever comes round it.
//! * Everyone else fights as the squad does (its flankers go round).
//!
//! When half the gang is down, the leader surrenders: she drops her aggression for a long while
//! (a calm that a blow ends at once, `minds.rs`), plays `surrender` (kneels, weapon down) and
//! says so ([`StoryEvent`] `surrender`), and the rest run (a fright). Struck after that, she
//! fights on ([`StoryEvent`] `fight_on`).
//!
//! Names, places and lines are data: a gang is named by its members' [`Bandit::gang`], which
//! is the place its story events carry.

use bevy_platform::collections::HashMap;
use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::locomotion::LocomotionMode;
use engine_world::{MindEffect, MindKind, NoiseEvent, StoryEvent};

use crate::agent::{Npc, NpcBrain, NpcOrder, NpcVitals};
use crate::faction::Faction;
use crate::minds::Spellbound;
use crate::perception::Perceivables;

/// What a bandit does for its gang.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(tag = "post", rename_all = "snake_case")]
pub enum Post {
    /// Fights as its squad does.
    #[default]
    Free,
    /// Holds `at`, watching `watch` within `radius` m.
    Lookout {
        at: DVec3,
        watch: DVec3,
        radius: f32,
    },
    /// Hidden at `at` until the quarry is within `radius` m of `zone`.
    Ambush { at: DVec3, zone: DVec3, radius: f32 },
    /// Shoots from `at`; reached there, runs to `fall_back`.
    Window { at: DVec3, fall_back: DVec3 },
    /// Holds `at` (behind her sacks) and fights whoever comes round.
    Barricade { at: DVec3 },
}

impl Post {
    /// Into a new frame (`WorldShift`).
    pub(crate) fn shift(&mut self, s: &engine_world::WorldShift) {
        match self {
            Post::Free => {}
            Post::Lookout { at, watch, .. } => {
                *at = s.point(*at);
                *watch = s.point(*watch);
            }
            Post::Ambush { at, zone, .. } => {
                *at = s.point(*at);
                *zone = s.point(*zone);
            }
            Post::Window { at, fall_back } => {
                *at = s.point(*at);
                *fall_back = s.point(*fall_back);
            }
            Post::Barricade { at } => *at = s.point(*at),
        }
    }
}

/// A member of a gang. Put it on an NPC fighter.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Bandit {
    /// The gang, by its place's name (`"valley.burnt_mill"`): the place its story events carry.
    pub gang: String,
    pub post: Post,
    /// The one who surrenders for them all.
    pub leader: bool,
    /// Sprung from hiding.
    #[serde(skip)]
    pub sprung: bool,
    /// Put to flight from its window.
    #[serde(skip)]
    pub fled: bool,
}

impl Bandit {
    pub fn new(gang: impl Into<String>, post: Post) -> Self {
        Self {
            gang: gang.into(),
            post,
            ..Default::default()
        }
    }

    pub fn leader(mut self) -> Self {
        self.leader = true;
        self
    }
}

/// How a gang stands.
#[derive(Debug, Clone, Default)]
pub struct GangState {
    /// Members (the most it has had: game code may take the dead away), and how many are down
    /// (health gone, or gone).
    pub size: u32,
    pub down: u32,
    /// When it was raised (world seconds), and at whom.
    pub raised_at: Option<f64>,
    pub quarry: Option<Entity>,
    /// Someone stopped at the lookout's watched spot, since when.
    loiter: Option<(Entity, f64)>,
    pub sprung: bool,
    /// When the leader gave up, and whether she fought on after.
    pub surrendered_at: Option<f64>,
    pub fought_on: bool,
    pub leader: Option<Entity>,
}

/// Every gang, by name.
#[derive(Resource, Debug, Default)]
pub struct Gangs(pub HashMap<String, GangState>);

/// Stopped at the watched spot this long (s), and the lookout raises the gang.
pub const LOITER_S: f64 = 2.0;
/// Moving slower than this (m/s) counts as stopped.
pub const STOPPED_MS: f32 = 0.6;
/// The lookout's shout carries this far (m).
pub const SHOUT_M: f32 = 60.0;
/// Raised this long (s) with the quarry not in their yard, and the ambushers come out anyway.
pub const AMBUSH_WAIT_S: f64 = 20.0;
/// Someone this near (m) the archer at her window puts her to flight, for this long (s).
pub const REACH_M: f64 = 3.0;
pub const ARCHER_FRIGHT_S: f32 = 3.0;
/// The leader fights whoever comes this near (m) her barricade, and goes back to it once
/// nobody is within `LEADER_BACK_M`.
pub const LEADER_CLOSE_M: f64 = 4.0;
pub const LEADER_BACK_M: f64 = 8.0;
/// The surrender: the leader's calm (s), the others' flight (s).
pub const SURRENDER_S: f32 = 600.0;
pub const ROUT_S: f32 = 25.0;

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn animal(f: Faction) -> bool {
    f == Faction::PREY || f == Faction::PREDATOR
}

fn give(brain: &mut NpcBrain, order: Option<NpcOrder>) {
    if brain.order != order {
        brain.order = order;
        brain.next_think = 0.0;
    }
}

type BanditItem<'a> = (
    Entity,
    &'a mut Bandit,
    &'a mut Npc,
    &'a mut NpcBrain,
    &'a NpcVitals,
    &'a Transform,
    &'a Faction,
    Option<&'a Spellbound>,
    Option<&'a mut AnimationParams>,
);

#[derive(Default)]
struct Seen {
    faction: Option<Faction>,
    hurt: bool,
    /// The first member fighting, where it is, and at whom.
    fighting: Option<(Entity, DVec3, Option<Entity>)>,
    lookout: Option<(Entity, DVec3, DVec3, f32)>,
}

/// Runs every gang: posts, the raise, the ambush, the archer's flight and the surrender.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_gangs(
    mut q: Query<BanditItem>,
    seen: Res<Perceivables>,
    time: Res<Time>,
    mut gangs: ResMut<Gangs>,
    mut minds: MessageWriter<MindEffect>,
    mut noise: MessageWriter<NoiseEvent>,
    mut story: MessageWriter<StoryEvent>,
    mut triggers: MessageWriter<AnimationTrigger>,
    mut near: Local<Vec<u32>>,
) {
    if q.is_empty() {
        return;
    }
    let now = time.elapsed_secs_f64();
    let mut look: HashMap<String, Seen> = HashMap::new();
    // Members, and those still up, by gang.
    let mut up: HashMap<String, (u32, u32)> = HashMap::new();
    for (e, b, _, brain, vitals, t, faction, _, _) in q.iter() {
        let g = gangs.0.entry(b.gang.clone()).or_default();
        let count = up.entry(b.gang.clone()).or_default();
        count.0 += 1;
        if !(vitals.downed || vitals.health <= 0.0) {
            count.1 += 1;
        }
        if b.leader {
            g.leader = Some(e);
        }
        let s = look.entry(b.gang.clone()).or_default();
        s.faction = Some(*faction);
        s.hurt |= vitals.health < vitals.max_health - 0.5;
        // (The lookout's call first, if it is fighting.)
        if brain.alert == crate::agent::AlertLevel::Combat
            && !vitals.downed
            && (s.fighting.is_none() || matches!(b.post, Post::Lookout { .. }))
        {
            s.fighting = Some((e, t.translation, brain.target));
        }
        if let Post::Lookout { watch, radius, .. } = b.post
            && !vitals.downed
        {
            s.lookout = Some((e, t.translation, watch, radius));
        }
    }
    for (name, g) in gangs.0.iter_mut() {
        let (all, standing) = up.get(name).copied().unwrap_or_default();
        g.size = g.size.max(all);
        g.down = g.size - standing;
    }
    // Raise each gang that has cause.
    for (name, s) in &look {
        let Some(g) = gangs.0.get_mut(name) else {
            continue;
        };
        if g.raised_at.is_some() {
            continue;
        }
        let ours = s.faction.unwrap_or_default();
        let mut cause = None;
        if let Some((lookout, at, watch, radius)) = s.lookout {
            seen.near(watch, radius as f64, &mut near);
            let stopped = near
                .iter()
                .map(|&i| &seen.list[i as usize])
                .filter(|p| p.faction != ours && !animal(p.faction))
                .find(|p| {
                    p.velocity.length() < STOPPED_MS
                        && matches!(p.mode, LocomotionMode::Idle | LocomotionMode::Crouch)
                })
                .map(|p| p.entity);
            match (stopped, g.loiter) {
                (Some(who), Some((was, since))) if who == was => {
                    if now - since >= LOITER_S {
                        cause = Some((Some(who), Some(lookout), at));
                    }
                }
                (Some(who), _) => g.loiter = Some((who, now)),
                (None, _) => g.loiter = None,
            }
        }
        // A member who sees a foe and fights calls out.
        if cause.is_none()
            && let Some((by, at, target)) = s.fighting
        {
            cause = Some((target, Some(by), at));
        }
        if cause.is_none() && s.hurt {
            cause = Some((None, None, DVec3::ZERO));
        }
        if let Some((quarry, by, at)) = cause {
            g.raised_at = Some(now);
            g.quarry = quarry;
            if let Some(lookout) = by {
                noise.write(NoiseEvent {
                    position: at + DVec3::Y * 1.6,
                    radius: SHOUT_M,
                    source: Some(lookout),
                });
                triggers.write(AnimationTrigger {
                    entity: lookout,
                    name: "shout".into(),
                });
            }
            story.write(StoryEvent {
                kind: "raise".into(),
                actor: by,
                target: quarry,
                place: name.clone(),
                ..Default::default()
            });
        }
    }
    // The quarry: who they were raised at, else whom the fighters fight.
    for (name, s) in &look {
        if let Some(g) = gangs.0.get_mut(name)
            && g.raised_at.is_some()
            && g.quarry.is_none()
        {
            g.quarry = s.fighting.and_then(|f| f.2);
        }
    }
    for (e, mut b, mut npc, mut brain, vitals, t, faction, mind, mut anim) in q.iter_mut() {
        let Some(g) = gangs.0.get_mut(&b.gang) else {
            continue;
        };
        if vitals.downed {
            continue;
        }
        let pos = t.translation;
        let quarry_at = g.quarry.and_then(|q| seen.get(q)).map(|p| p.position);
        // ---------------------------------------------------------------- surrender
        if g.surrendered_at.is_none() && g.size >= 2 && g.down * 2 >= g.size {
            g.surrendered_at = Some(now);
        }
        if let Some(when) = g.surrendered_at {
            npc.active = true;
            if b.leader {
                if when == now {
                    give(&mut brain, None);
                    minds.write(MindEffect {
                        target: e,
                        kind: MindKind::Calm,
                        secs: SURRENDER_S,
                        source: g.quarry,
                    });
                    triggers.write(AnimationTrigger {
                        entity: e,
                        name: "surrender".into(),
                    });
                    story.write(StoryEvent {
                        kind: "surrender".into(),
                        actor: Some(e),
                        target: g.quarry,
                        place: b.gang.clone(),
                        ..Default::default()
                    });
                }
                let calm = mind.is_some_and(|m| m.calm(now));
                let kneeling = !g.fought_on && (calm || now - when < 1.0);
                if !kneeling && !g.fought_on {
                    // Struck after she gave up: she fights on.
                    g.fought_on = true;
                    story.write(StoryEvent {
                        kind: "fight_on".into(),
                        actor: Some(e),
                        target: g.quarry,
                        place: b.gang.clone(),
                        ..Default::default()
                    });
                }
                if let Some(a) = anim.as_mut() {
                    a.set("surrender", if kneeling { 1.0 } else { 0.0 });
                }
            } else if when == now {
                give(&mut brain, None);
                minds.write(MindEffect {
                    target: e,
                    kind: MindKind::Fear,
                    secs: ROUT_S,
                    source: g.quarry,
                });
            }
            continue;
        }
        let raised = g.raised_at.is_some();
        match b.post {
            Post::Free => {
                if raised
                    && let Some(q) = g.quarry
                    && brain.order.is_none()
                    && brain.target.is_none()
                {
                    give(
                        &mut brain,
                        Some(NpcOrder::Attack {
                            target: q.to_bits(),
                        }),
                    );
                }
            }
            Post::Lookout { at, .. } => {
                // At its post and not yet raised: shading its eyes, scanning the road.
                let looking = !raised && flat(pos, at) < 1.0;
                if let Some(a) = anim.as_mut() {
                    let v = if looking { 1.0 } else { 0.0 };
                    if a.get("lookout") != v {
                        a.set("lookout", v);
                    }
                }
                if !raised {
                    give(&mut brain, Some(NpcOrder::Hold { at }));
                } else if matches!(brain.order, Some(NpcOrder::Hold { .. })) {
                    give(&mut brain, None);
                }
            }
            Post::Ambush { zone, radius, .. } => {
                if b.sprung {
                    continue;
                }
                let in_yard = quarry_at.is_some_and(|p| flat(p, zone) < radius as f64);
                let waited = g.raised_at.is_some_and(|r| now - r >= AMBUSH_WAIT_S);
                let hurt = vitals.health < vitals.max_health - 0.5;
                if raised && (in_yard || waited || hurt || g.sprung) {
                    b.sprung = true;
                    npc.active = true;
                    let order = g.quarry.map(|q| NpcOrder::Attack {
                        target: q.to_bits(),
                    });
                    give(&mut brain, order);
                    triggers.write(AnimationTrigger {
                        entity: e,
                        name: "spring".into(),
                    });
                    if !g.sprung {
                        g.sprung = true;
                        story.write(StoryEvent {
                            kind: "ambush".into(),
                            actor: Some(e),
                            target: g.quarry,
                            place: b.gang.clone(),
                            ..Default::default()
                        });
                    }
                } else {
                    npc.active = false;
                }
            }
            Post::Window { at, fall_back } => {
                let spot = if b.fled { fall_back } else { at };
                give(&mut brain, Some(NpcOrder::Hold { at: spot }));
                if !b.fled {
                    seen.near(pos, REACH_M, &mut near);
                    let reached = near
                        .iter()
                        .map(|&i| &seen.list[i as usize])
                        .find(|p| p.faction != *faction && !animal(p.faction))
                        .map(|p| p.entity);
                    if let Some(by) = reached {
                        b.fled = true;
                        give(&mut brain, Some(NpcOrder::Hold { at: fall_back }));
                        minds.write(MindEffect {
                            target: e,
                            kind: MindKind::Fear,
                            secs: ARCHER_FRIGHT_S,
                            source: Some(by),
                        });
                    }
                }
            }
            Post::Barricade { at } => {
                seen.near(pos, LEADER_BACK_M, &mut near);
                let foes = near
                    .iter()
                    .map(|&i| &seen.list[i as usize])
                    .filter(|p| p.faction != *faction && !animal(p.faction));
                let close = foes
                    .clone()
                    .filter(|p| flat(p.position, pos) < LEADER_CLOSE_M)
                    .min_by(|a, b| flat(a.position, pos).total_cmp(&flat(b.position, pos)))
                    .map(|p| p.entity);
                let any = foes.count() > 0;
                match (close, &brain.order) {
                    (Some(f), _) => give(
                        &mut brain,
                        Some(NpcOrder::Attack {
                            target: f.to_bits(),
                        }),
                    ),
                    (None, Some(NpcOrder::Attack { .. })) if any => {}
                    _ => give(&mut brain, Some(NpcOrder::Hold { at })),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn posts_read_from_data() {
        let b: Bandit = serde_json::from_str(
            r#"{"gang":"valley.burnt_mill","post":{"post":"window","at":[1,4,2],"fall_back":[3,0,9]}}"#,
        )
        .unwrap();
        assert_eq!(
            b.post,
            Post::Window {
                at: DVec3::new(1.0, 4.0, 2.0),
                fall_back: DVec3::new(3.0, 0.0, 9.0)
            }
        );
        assert!(!b.leader);
    }
}
