//! Deciding and acting. Every few tenths of a second an NPC scores what it could do (utility
//! AI: engage, take cover, flank, seek high ground, shoot an explosive, retreat, revive a
//! downed squad mate, search, investigate, patrol) from what it knows, its health, how pinned
//! down it is, its squad role and its skills, and keeps doing the winner for a while. Every
//! tick, a controller turns the current action into `MoveIntent` (the same input a player
//! gives): following paths, spacing and circling in melee, striking at openings,
//! dash-attacking when skilled, shooting from cover, crouching behind low walls, kneeling over
//! a downed mate, blocking and dodging.
//!
//! A flanker of a squad maneuver (see `squad`) bounds round to its spot off the target's side
//! (square to the way its cover faces, the same side as its mate) along a path that keeps out
//! of the target's sight, from hidden point to cover, holding at each while its mate moves; a
//! suppressor keeps firing at the cover the target was last seen behind, and lobs a grenade
//! (or smoke, with a mate near) at a target that keeps still there too long (see `grenade`). A shooter
//! too dull to plan (`RUSH_LOGIC`) rushes straight in. Openings the target shows (a recovery,
//! a reload, spent stamina), seen through the reaction delay, are struck or fired into.

use engine_core::prelude::*;
use engine_world::animation::{AnimationTrigger, SkeletonPose};
use engine_world::combat::{BodyInjuries, Loadout};
use engine_world::locomotion::MoveIntent;
use engine_world::physics::{PhysicsBackend, PhysicsQueries};
use engine_world::{
    AttackEvent, DifficultyTier, FocusPoints, Ground, GroundWear, HeatField, Obscurance, Water,
};

use crate::agent::{
    AlertLevel, AttackPhase, Defense, Npc, NpcAction, NpcBrain, NpcClock, NpcCombat, NpcMotor,
    NpcOrder, NpcRole, NpcSettings, NpcVitals, NpcWeapon, WeaponStyle,
};
use crate::besiege;
use crate::combat::{Downed, Lie, begin_attack};
use crate::difficulty::Tactic;
use crate::faction::{Faction, Squad};
use crate::features::ExplosiveProp;
use crate::grenade;
use crate::learning::OpponentModels;
use crate::nav::{NavAgent, NavGrid, NavLinks, PathPlan, PathSearch, PathStatus};
use crate::pair::{self, PairRole};
use crate::perception::{Known, NpcMemory, Opening, Perceivables, Snapshot, segment_distance};
use crate::skills::NpcSkills;
use crate::smoke::SmokeClouds;
use crate::squad::{AttackTokens, CLEAR_RADIUS, ReviveClaims, SquadSettings};
use crate::tactics::{PositionQuery, PositionWeights, TacticsCtx, choose_position};
use crate::world_model::{Sight, TacticalWorld, physics_backend};
use crate::wounds::Wounds;

/// Everything the brain reads from the world.
#[derive(SystemParam)]
pub(crate) struct BrainWorld<'w, 's> {
    seen: Res<'w, Perceivables>,
    world: Res<'w, TacticalWorld>,
    nav: ResMut<'w, NavGrid>,
    ground: Res<'w, Ground>,
    water: Res<'w, Water>,
    /// Worn paths, which routes prefer (when some module provides them).
    wear: Option<Res<'w, GroundWear>>,
    /// Doorways and narrow stairs (`NavLinks`), walked single file on a go-to's path.
    links: Option<Res<'w, NavLinks>>,
    heat: Res<'w, HeatField>,
    obscurance: Res<'w, Obscurance>,
    physics: Res<'w, PhysicsQueries>,
    backend: Option<Res<'w, PhysicsBackend>>,
    settings: Res<'w, NpcSettings>,
    squad: Res<'w, SquadSettings>,
    tokens: ResMut<'w, AttackTokens>,
    /// Turns to shoot at one foe (`difficulty::Tokens::shooters`).
    shots: ResMut<'w, crate::squad::ShotTokens>,
    models: Res<'w, OpponentModels>,
    focus: Res<'w, FocusPoints>,
    /// The tier the fight is played at (`difficulty`).
    difficulty: Option<Res<'w, engine_world::CombatDifficulty>>,
    time: Res<'w, Time>,
    config: Option<Res<'w, EngineConfig>>,
    smoke: ResMut<'w, SmokeClouds>,
    /// Archers loosing together at a foe behind cover (`besiege`).
    volleys: ResMut<'w, besiege::Volleys>,
    /// When pairs' pins swing (`pair`).
    beats: ResMut<'w, pair::Beats>,
    grenades: ResMut<'w, grenade::Grenades>,
    props: Query<'w, 's, (Entity, &'static Transform, &'static ExplosiveProp)>,
    attacks: MessageWriter<'w, AttackEvent>,
    triggers: MessageWriter<'w, AnimationTrigger>,
}

type BrainItem<'a> = (
    Entity,
    &'a Npc,
    &'a Transform,
    &'a NpcSkills,
    &'a NpcWeapon,
    &'a NpcVitals,
    &'a NpcMotor,
    &'a NpcClock,
    (
        &'a Faction,
        Option<&'a Squad>,
        Option<&'a Downed>,
        Option<&'a crate::minds::Spellbound>,
        (Option<&'a BodyInjuries>, Option<&'a Loadout>),
    ),
    &'a mut NpcBrain,
    &'a mut NpcMemory,
    &'a mut NpcCombat,
    &'a mut NavAgent,
    &'a mut MoveIntent,
);

/// Where every NPC is and what it's after (so allies can spread out).
struct Claim {
    e: Entity,
    faction: Faction,
    squad: Option<Squad>,
    /// The squad's medic.
    medic: bool,
    pos: DVec3,
    dest: Option<DVec3>,
    target: Option<Entity>,
    /// Going round with the squad: where to (its flank spot, else its next stop).
    flank: Option<DVec3>,
    /// On its way to or kneeling over a downed mate.
    reviving: bool,
}

/// A downed NPC of a squad, as its squad mates see it.
#[derive(Debug, Clone, Copy)]
struct Fallen {
    e: Entity,
    squad: Squad,
    faction: Faction,
    /// Where it stood as it fell, and the turn of the frame it fell in (see [`Lie`]).
    pos: DVec3,
    frame: Quat,
    lie: Lie,
    /// How long it has been down (its own clock, s).
    down_for: f32,
    /// The squad's medic.
    medic: bool,
}

impl Fallen {
    /// A point of the frame it fell in, in the world.
    fn at(&self, p: Vec3) -> DVec3 {
        self.pos + (self.frame * p).as_dvec3()
    }

    /// About where its breastbone lies (the hands go there).
    fn chest(&self) -> DVec3 {
        self.at(self.lie.sternum())
    }
}

#[derive(Default)]
pub(crate) struct Scratch {
    claims: Vec<Claim>,
    fallen: Vec<Fallen>,
    path: Vec<DVec3>,
    spots: Vec<crate::tactics::Spot>,
    replans: u32,
    /// Spots picked this step (each weighs dozens of sight lines and a route or two).
    picks: u32,
    /// NPCs waking this step (see [`CROWD_WAKE`]).
    waking: u32,
    /// The NPC being driven (whose paths [`follow`] asks for).
    me: Option<Entity>,
    /// Path searches beside the frame (see [`Paths`]).
    paths: Paths,
}

/// Path searches beside the frame (engine-design/fixed-step-beside-frame.md, item 2): a
/// search a step asks for runs on the async pool through the rest of the frame and the next
/// step takes its answer, so a 10-17 ms search (the arena, VM) leaves the fixed step. The
/// walker keeps the path it had (or waits) for that one step; a straight walk, most trips in
/// open ground, is still answered at once. Tests and plain headless runs search at once, as
/// before ([`crate::nav::off_the_step`], `NpcSettings::paths_beside`).
#[derive(Default)]
struct Paths {
    /// Searches asked this step, started together at its end.
    asked: Vec<PathAsk>,
    /// Who waits for an answer: they don't ask again until it comes.
    waiting: Vec<Entity>,
    job: engine_core::beside::Beside<Vec<PathAnswer>>,
    /// The straight-walk check's answer, before it is swapped into the walker's path.
    out: Vec<DVec3>,
}

struct PathAsk {
    e: Entity,
    dest: DVec3,
    search: PathSearch,
    heat: engine_world::Grid2<f32>,
}

struct PathAnswer {
    e: Entity,
    dest: DVec3,
    status: PathStatus,
    path: Vec<DVec3>,
}

/// Whether paths are searched beside the frame (see [`Paths`]).
fn paths_beside(w: &BrainWorld) -> bool {
    static FORCED: std::sync::OnceLock<Option<bool>> = std::sync::OnceLock::new();
    let forced = *FORCED.get_or_init(|| match std::env::var("ENGINE_NPC_PATHS").as_deref() {
        Ok("beside") => Some(true),
        Ok("inline") => Some(false),
        _ => None,
    });
    forced
        .or(w.settings.paths_beside)
        .unwrap_or_else(|| crate::nav::off_the_step(w.config.as_deref(), &w.time))
}

/// What heat adds to a meter of path at `p` (a fire's cells are walled off).
fn heat_cost(heat: &engine_world::Grid2<f32>, p: DVec3) -> f32 {
    let h = heat.sample(p + DVec3::Y * 0.5);
    if h > 150.0 {
        f32::INFINITY
    } else {
        (h / 25.0).max(0.0)
    }
}

/// The heat field's cells over a search window and two cells round it, so the search owns
/// what it samples. Bilinear samples inside the window are those of the whole field (the
/// same cells, and the same default outside it), and inline and beside both sample the copy,
/// so the two answer alike.
fn heat_over(
    heat: &engine_world::Grid2<f32>,
    (min, max): (DVec2, DVec2),
) -> engine_world::Grid2<f32> {
    let c = heat.cell as f64;
    let lo = ((min - heat.origin) / c).floor() - DVec2::splat(2.0);
    let hi = ((max - heat.origin) / c).ceil() + DVec2::splat(2.0);
    let (x0, z0) = (lo.x as i64, lo.y as i64);
    let (w, d) = ((hi.x - lo.x).max(1.0) as i64, (hi.y - lo.y).max(1.0) as i64);
    let mut out = engine_world::Grid2::new(
        heat.origin + DVec2::new(x0 as f64, z0 as f64) * c,
        heat.cell,
        w as u32,
        d as u32,
        heat.default,
    );
    let (fw, fh) = (heat.width as i64, heat.height as i64);
    for z in 0..d {
        let sz = z0 + z;
        for x in 0..w {
            let sx = x0 + x;
            // The field's own rule: a cell one past its edge reads the edge, farther the default.
            if sx < -1 || sz < -1 || sx > fw || sz > fh {
                continue;
            }
            let (cx, cz) = (sx.clamp(0, fw - 1), sz.clamp(0, fh - 1));
            out.data[(z * w + x) as usize] = heat.data[(cz * fw + cx) as usize];
        }
    }
    out
}

/// About this many NPCs take their first thought in the step they wake: when more wake at
/// once (a crowd spawned or woken together), each of them thinks at once with odds of
/// `CROWD_WAKE` in the crowd's size, from its own random stream, and the rest spread their
/// first thought over one pace. Which ones think first doesn't depend on the order the query
/// visits them in, which changes with any unrelated entity or archetype spawned earlier.
const CROWD_WAKE: u32 = 8;

/// Spot picks a step: the rest wait a step or two (a few hundredths of a second), so a squad
/// told to move at once doesn't weigh all its spots in a single step.
const PICKS_PER_STEP: u32 = 1;

/// Think (every few tenths of a second) and act (every tick) for every NPC.
pub(crate) fn think_and_act(
    mut q: Query<BrainItem, Without<crate::rest::Resting>>,
    mut w: BrainWorld,
    mut revives: ResMut<ReviveClaims>,
    mut scratch: Local<Scratch>,
    seeds: Query<&crate::seed::Seed>,
    drawn: Query<
        (&SkeletonPose, &crate::intent_body::IntentBody),
        With<engine_world::animation::BodyRequest>,
    >,
    held: Query<(), With<crate::combat::HeldDown>>,
) {
    let s = &mut *scratch;
    s.claims.clear();
    s.fallen.clear();
    s.replans = 0;
    s.picks = 0;
    s.waking = 0;
    let world_now = w.time.elapsed_secs_f64();
    revives.expire(world_now);
    // Last step's path searches (beside the frame).
    if let Some(answers) = s.paths.job.take() {
        for a in answers {
            if let Ok((.., mut nav, _)) = q.get_mut(a.e)
                && nav.goal == Some(a.dest)
            {
                nav.status = Some(a.status);
                nav.path = a.path;
                if a.status == PathStatus::Failed {
                    nav.path.clear();
                    nav.path.push(a.dest);
                }
            }
        }
    }
    s.paths.waiting.clear();
    for (
        e,
        npc,
        t,
        _,
        weapon,
        vitals,
        _,
        clock,
        (faction, squad, downed, _, (injuries, loadout)),
        brain,
        ..,
    ) in q.iter()
    {
        if brain.home.is_none() && npc.active && !vitals.downed && clock.dt > 0.0 {
            s.waking += 1;
        }
        if !vitals.downed {
            s.claims.push(Claim {
                e,
                faction: *faction,
                squad: squad.copied(),
                medic: npc.role == NpcRole::Medic,
                pos: t.translation,
                dest: brain.destination,
                target: brain.target,
                flank: (brain.role == "flank").then(|| {
                    brain
                        .flank_goal
                        .or(brain.destination)
                        .unwrap_or(t.translation)
                }),
                reviving: brain.action == NpcAction::Revive,
            });
        } else if Wounds::of(injuries, loadout, weapon).dead {
            // Its neck cut through: no one comes to get it up.
        } else if held.contains(e) {
            // The game is seeing to it.
        } else if let Some(&squad) = squad {
            let f = t.forward();
            let vary = seeds.get(e).map_or(0.0, |s| s.unit());
            let lie = Lie::of(vary, downed.and_then(|d| d.push));
            let mut pos = t.translation;
            let mut frame = Quat::from_rotation_y((-f.x).atan2(-f.z) + lie.yaw);
            // A body the animation module lets fall lies where it fell: the frame is laid
            // along it (its head toward +Z) with its breastbone where that body's is.
            if let Ok((pose, body)) = drawn.get(e)
                && body.asked
                && let Some([chest, hips, head]) = crate::intent_body::drawn_lying(t, pose)
            {
                let along = Vec3::new((head.x - hips.x) as f32, 0.0, (head.z - hips.z) as f32);
                if along.length_squared() > 1e-4 {
                    let along = along.normalize();
                    frame = Quat::from_rotation_y(along.x.atan2(along.z));
                    let sternum = lie.sternum() * Vec3::new(1.0, 0.0, 1.0);
                    pos = DVec3::new(chest.x, t.translation.y, chest.z)
                        - (frame * sternum).as_dvec3();
                }
            }
            s.fallen.push(Fallen {
                e,
                squad,
                faction: *faction,
                pos,
                frame,
                lie,
                down_for: downed.map_or(0.0, |d| (clock.now - d.since) as f32),
                medic: npc.role == NpcRole::Medic,
            });
        }
    }
    for (
        me,
        npc,
        t,
        skills,
        weapon,
        vitals,
        motor,
        clock,
        (faction, squad, _, mind, (injuries, loadout)),
        mut brain,
        mut memory,
        mut combat,
        mut nav,
        mut intent,
    ) in &mut q
    {
        let now = clock.now;
        // Asleep (or getting up from it): still, and thinking nothing.
        let sleeping = mind.is_some_and(|m| m.out(world_now));
        if !npc.active || vitals.downed || sleeping || clock.dt <= 0.0 {
            // Inactive NPCs leave `MoveIntent` to game code (cutscenes, scripted moves), and
            // the revive they were going for to their mates.
            if vitals.downed || (sleeping && npc.active) {
                *intent = MoveIntent::default();
            } else if !npc.active && brain.revive.is_some() {
                stop_revive(
                    me,
                    now,
                    skills,
                    &mut brain,
                    &mut combat,
                    &mut revives,
                    false,
                );
                brain.switch(NpcAction::Idle, now);
            }
            continue;
        }
        let pos = t.translation;
        // What its wounds leave it (`wounds`): its fists once disarmed, its legs.
        let wounds = Wounds::of(injuries, loadout, weapon);
        let weapon = &wounds.weapon(weapon);
        if combat.lame != wounds.lame() {
            combat.lame = wounds.lame();
        }
        let fresh = brain.home.is_none();
        if fresh {
            brain.home = Some(npc.home.unwrap_or(pos));
            brain.rng_state = crate::seed::seed_of(&seeds, me) ^ 0x5eed;
            brain.strafe = if brain.random() < 0.5 { -1.0 } else { 1.0 };
        }
        let far =
            w.focus.points.is_empty() || w.focus.distance(pos) > w.settings.far_distance as f64;
        let far_crowd = far && !w.focus.points.is_empty();
        let spread = fresh
            && (far_crowd
                || s.waking > CROWD_WAKE && brain.random() * s.waking as f32 >= CROWD_WAKE as f32);
        if spread {
            // Spread a crowd's first thoughts over one pace, so NPCs that wake together (a zone
            // finishing loading) don't all think in one frame: 958 ms, then 409 ms near the
            // start on the showcase. The first few near ones still think at once, as a fight in
            // view needs.
            let pace = w.settings.think_secs * if far { 6.0 } else { 1.0 };
            brain.next_think = brain.next_think.max(now + (pace * brain.random()) as f64);
        }
        if now >= brain.next_think {
            let jitter = 0.8 + 0.4 * brain.random();
            let pace = w.settings.think_secs * (1.3 - 0.5 * skills.logic) * jitter;
            brain.next_think = now + (pace * if far { 6.0 } else { 1.0 }) as f64;
            let _span = tracing::info_span!("think").entered();
            let smoke = think(
                me,
                npc,
                pos,
                skills,
                weapon,
                vitals,
                (faction, squad, mind, wounds),
                (now, world_now),
                &mut brain,
                &mut memory,
                &mut combat,
                &w,
                (&s.claims, &s.fallen),
                &mut revives,
            );
            match smoke {
                Some(Throw::Smoke(at)) => {
                    w.smoke.throw(at, world_now);
                    w.grenades.thrown_at(brain.target, world_now);
                }
                Some(Throw::Frag { at, target }) => {
                    let hand = pos + DVec3::Y * 1.7;
                    w.grenades.throw(hand, at, world_now, me, Some(target));
                }
                None => {}
            }
        }
        // Pick a spot for actions that need one.
        let positional = matches!(
            brain.action,
            NpcAction::TakeCover
                | NpcAction::Flank
                | NpcAction::SeekHighGround
                | NpcAction::Retreat
                | NpcAction::Besiege
        ) || (brain.action == NpcAction::Engage
            && weapon.style == WeaponStyle::Ranged);
        if positional && now >= brain.next_position && s.picks < PICKS_PER_STEP {
            s.picks += 1;
            pick_spot(
                me, pos, skills, weapon, faction, now, &mut brain, &memory, &mut nav, &mut w, s,
            );
        }
        s.me = Some(me);
        drive(
            me,
            pos,
            t,
            skills,
            weapon,
            motor,
            clock,
            (world_now, *faction),
            &mut brain,
            &memory,
            &mut combat,
            &mut nav,
            &mut intent,
            &mut w,
            &mut revives,
            s,
        );
        hobble(&wounds, motor, &mut intent);
    }
    s.me = None;
    if !s.paths.asked.is_empty() {
        let asked = std::mem::take(&mut s.paths.asked);
        let wear = w.wear.as_ref().map(|g| g.0.clone());
        s.paths.job.start("npc paths", true, move || {
            asked
                .into_iter()
                .map(|a| {
                    let _span = tracing::info_span!("find path").entered();
                    let mut path = Vec::new();
                    let status =
                        a.search
                            .run(&mut |p| heat_cost(&a.heat, p), wear.as_deref(), &mut path);
                    PathAnswer {
                        e: a.e,
                        dest: a.dest,
                        status,
                        path,
                    }
                })
                .collect()
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn think(
    me: Entity,
    npc: &Npc,
    pos: DVec3,
    skills: &NpcSkills,
    weapon: &NpcWeapon,
    vitals: &NpcVitals,
    (faction, squad, mind, wounds): (
        &Faction,
        Option<&Squad>,
        Option<&crate::minds::Spellbound>,
        Wounds,
    ),
    (now, world_now): (f64, f64),
    brain: &mut NpcBrain,
    memory: &mut NpcMemory,
    combat: &mut NpcCombat,
    w: &BrainWorld,
    (claims, fallen): (&[Claim], &[Fallen]),
    revives: &mut ReviveClaims,
) -> Option<Throw> {
    // Target.
    let ordered_target = match brain.order {
        Some(NpcOrder::Attack { target }) => Some(Entity::from_bits(target)),
        _ => None,
    };
    let threat: Option<Known> = ordered_target
        .and_then(|e| memory.get(e).cloned())
        .or_else(|| memory.best_threat(pos, 0.5).cloned());
    // Covering or screening the squad's medic at a downed mate: the enemy that threatens it
    // first.
    let threat = match brain.guard {
        Some(at) if ordered_target.is_none() => {
            guard_threat(me, brain.role, at, now, memory, w).or(threat)
        }
        _ => threat,
    };
    // Spells on the mind (`minds`): the calmed have no enemies (nor orders to attack), the
    // terrified only what they run from, the frenzied nothing but the fight.
    let calm = mind.is_some_and(|m| m.calm(world_now));
    let fear = mind.filter(|m| m.afraid(world_now));
    let frenzied = mind.is_some_and(|m| m.frenzied(world_now));
    let threat = threat.filter(|_| !calm);
    let ordered_target = ordered_target.filter(|_| !calm);
    brain.target = threat.as_ref().map(|k| k.entity).or(ordered_target);

    let confirmed = threat.as_ref().is_some_and(|k| k.awareness >= 0.8);
    let visible = threat.as_ref().is_some_and(|k| k.visible);
    let lost_secs = threat
        .as_ref()
        .map(|k| (now - k.last_seen) as f32)
        .unwrap_or(f32::INFINITY);
    let dist = threat
        .as_ref()
        .map(|k| k.last_position.distance(pos) as f32)
        .unwrap_or(f32::INFINITY);
    let stimulus = memory
        .stimulus
        .filter(|s| now - s.time < 10.0)
        .filter(|_| !calm);

    brain.alert = if confirmed && lost_secs < 6.0 {
        AlertLevel::Combat
    } else if threat.is_some() {
        AlertLevel::Searching
    } else if stimulus.is_some() {
        AlertLevel::Suspicious
    } else {
        AlertLevel::Relaxed
    };

    let ranged = weapon.style == WeaponStyle::Ranged;
    let health = vitals.fraction();
    let supp = combat.suppression;
    let allies_near = claims
        .iter()
        .filter(|c| c.e != me && c.faction == *faction && c.pos.distance(pos) < 15.0)
        .count();
    let enemies = memory.known.iter().filter(|k| k.awareness >= 0.8).count();
    let target_pos = threat.as_ref().map(|k| k.last_position).unwrap_or(pos);

    // Explosive next to the enemy, none of ours near it, and we can see it.
    brain.explosive = None;
    // (A caster's spell is the magic module's: it sets off nothing from here.)
    if ranged && !weapon.spell && confirmed && skills.logic >= 0.4 {
        let sight = Sight {
            world: &w.world,
            physics: physics_backend(&w.backend, &w.physics),
            ground: &w.ground,
            obscurance: Some(&w.obscurance),
        };
        for (pe, pt, prop) in w.props.iter() {
            if prop.detonated {
                continue;
            }
            let c = pt.translation;
            let near_enemy = memory
                .known
                .iter()
                .filter(|k| {
                    k.awareness >= 0.8 && k.last_position.distance(c) < (prop.radius * 0.8) as f64
                })
                .count();
            let near_friend = claims.iter().any(|cl| {
                cl.faction == *faction && cl.pos.distance(c) < (prop.radius + 1.0) as f64
            });
            let d = c.distance(pos) as f32;
            if near_enemy == 0 || near_friend || d > weapon.range || d < prop.radius + 1.0 {
                continue;
            }
            if sight.clear(pos + DVec3::Y * 1.5, c + DVec3::Y * 0.5, &[me, pe]) {
                brain.explosive = Some(pe);
                break;
            }
        }
    }
    let mut scores: Vec<(NpcAction, f32)> = Vec::with_capacity(12);
    let mut add = |a: NpcAction, v: f32| scores.push((a, v));
    add(NpcAction::Idle, 0.1);
    if brain.alert == AlertLevel::Relaxed {
        add(NpcAction::Patrol, 0.16);
    }
    if let Some(st) = stimulus
        && !confirmed
    {
        add(NpcAction::Investigate, 0.35 + 0.4 * st.strength);
    }
    if let Some(k) = &threat
        && !visible
        && lost_secs > 1.5
    {
        add(NpcAction::Search, 0.42 + 0.2 * k.awareness);
    }
    // A foe gone to ground behind cover (`besiege`): its tier and skill pick how it gets at
    // it. A squad's own plan (pin it and go round, cover a mate) comes first.
    let tier = w.difficulty.as_ref().map_or_else(Default::default, |d| {
        crate::difficulty::tier_of(d, *faction)
    });
    brain.tier = tier;
    // (Sure of it to begin, and kept at while it remembers it there: unseen, a foe fades from
    // mind.)
    let sure = threat.as_ref().is_some_and(|k| {
        let besieged = brain.siege.is_some_and(|s| s.target == k.entity);
        k.awareness
            >= if besieged {
                besiege::KEEP_AWARENESS
            } else {
                0.8
            }
    });
    let besieging = ranged
        && sure
        && !frenzied
        && fear.is_none()
        && brain.role.is_empty()
        && threat.as_ref().is_some_and(|k| {
            let sight = Sight {
                world: &w.world,
                physics: physics_backend(&w.backend, &w.physics),
                ground: &w.ground,
                obscurance: Some(&w.obscurance),
            };
            besiege::update(
                &mut brain.siege,
                k,
                lost_secs,
                now,
                (tier, skills, weapon),
                &sight,
                me,
                cover_front,
            )
        });
    if besieging {
        add(NpcAction::Besiege, besiege::SCORE + 0.1 * skills.aggression);
        // Its squad's mates coming round one edge: it holds on the other, where the foe
        // breaks.
        if let Some(besiege::Order::Hold {
            foe,
            watch: Some(watch),
            ..
        }) = brain.push_order
            && let Some(s) = brain.siege.as_mut()
            && s.target == foe
        {
            s.watch = watch;
        }
    }
    // Sent round a foe's cover by its squad's archers (or waiting for the go, or falling back
    // from a push that failed): it keeps at the foe it no longer sees.
    let sent = brain
        .push_order
        .filter(|o| threat.as_ref().is_some_and(|k| k.entity == o.foe()))
        .filter(|o| !matches!(o, besiege::Order::Hold { .. }))
        .filter(|_| lost_secs < besiege::BESIEGE_SECS);
    // Pinning an enemy in cover or going round it, the squad keeps at it for a while without
    // seeing it.
    let maneuver =
        matches!(brain.role, "suppress" | "flank") && lost_secs < MANEUVER_SECS || sent.is_some();
    if confirmed && (visible || lost_secs < 2.0 || maneuver) {
        let mut engage = if ranged {
            0.55 + 0.1 * skills.aggression - supp * (1.0 - skills.courage) * 0.5
        } else {
            0.6 + 0.3 * skills.aggression
        };
        if frenzied {
            engage += 1.0;
        }
        // A mate is reviving someone: hold here and keep the enemy busy (or stand between the
        // reviver and the enemy); or an enemy stands over a downed mate: drive it off. (Not
        // the one whose turn it is to revive: it goes.)
        let my_revive = fallen
            .iter()
            .any(|f| revives.reviver(f.e, world_now) == Some(me));
        if matches!(brain.role, "cover" | "screen" | "clear") && !my_revive {
            engage += 0.1 + 0.15 * skills.teamwork;
        }
        if sent.is_some() {
            engage += 0.3;
        }
        add(NpcAction::Engage, engage);
        // Cover: when pinned down, and smart shooters take it as soon as they're exposed.
        let exposed = visible && !brain.in_cover;
        let cover = if frenzied {
            0.0
        } else if ranged {
            0.25 + 0.7 * supp * (1.2 - skills.courage)
                + if exposed { 0.35 * skills.logic } else { 0.0 }
        } else if dist > 6.0 && skills.logic > 0.4 {
            0.3 + 0.5 * supp * skills.logic
        } else {
            0.0
        };
        add(NpcAction::TakeCover, cover);
        if brain.role == "flank" {
            add(NpcAction::Flank, 0.55 + 0.45 * skills.logic);
        } else if ranged && skills.logic > 0.75 && allies_near == 0 && dist < 25.0 {
            // A lone smart shooter repositions to the enemy's side now and then.
            add(NpcAction::Flank, 0.35 * skills.logic);
        }
        if let Some(_hg) = brain.high_ground
            && pos.y < target_pos.y + 0.8
        {
            add(NpcAction::SeekHighGround, 0.5 + 0.3 * skills.logic);
        }
        if brain.explosive.is_some() {
            add(NpcAction::UseExplosive, 1.0);
        }
    }
    if confirmed && health < 0.4 && !frenzied {
        let outnumbered = if enemies > allies_near + 1 { 0.25 } else { 0.0 };
        add(
            NpcAction::Retreat,
            (0.4 - health) / 0.4 * (1.15 - skills.courage) + outnumbered * (1.0 - skills.courage),
        );
    }
    // A downed squad mate: bid for the revive; only the best placed of the squad scores it.
    let plan = squad.and_then(|&sq| {
        consider_revive(
            me,
            pos,
            sq,
            faction,
            skills,
            vitals,
            combat,
            (now, world_now),
            brain,
            memory,
            w,
            claims,
            fallen,
            revives,
        )
    });
    let mut bid = None;
    if let Some(p) = plan
        && p.score > 0.0
        && now >= brain.revive_retry
    {
        let mine = brain.action == NpcAction::Revive && brain.revive == Some(p.ally);
        let kneeling = mine && brain.revive_kneel > 0.0;
        let locked = kneeling || (mine && pos.distance(p.spot) < 3.0);
        // Once on its way it keeps to it, and once at it, it sees it through unless things get
        // bad.
        let score = p.score
            + if kneeling {
                0.2
            } else if mine {
                0.1
            } else {
                0.0
            };
        if revives.bid(p.ally, me, score, world_now, locked) {
            add(NpcAction::Revive, score);
            bid = Some(p);
        }
    }
    // The squad's medic throws smoke between the enemy and a downed mate's watched spot (and
    // waits, as any skilled fighter does, for it to hide the spot).
    let smoke = squad
        .filter(|_| npc.role == NpcRole::Medic && world_now >= brain.smoke_ready)
        .and_then(|&sq| smoke_target(me, pos, sq, faction, now, world_now, memory, w, fallen));
    if smoke.is_some() {
        brain.smoke_ready = world_now + SMOKE_EVERY_SECS;
    }
    let throw = smoke
        .map(Throw::Smoke)
        .filter(|_| fear.is_none() && !calm)
        .or_else(|| {
            if fear.is_some() || calm {
                return None;
            }
            flush(
                me,
                pos,
                skills,
                weapon,
                faction,
                (now, world_now),
                brain,
                memory,
                w,
                claims,
            )
        });
    if brain.order.is_some() && !calm {
        add(NpcAction::Obey, 2.0);
    }
    // Terror: away from what it dreads, flat out. The spot ahead is kept while it still leads
    // away (a fresh one each think would mean a fresh path search each think).
    if let Some(m) = fear {
        let from = crate::minds::fear_source(m, |e| w.seen.get(e).map(|p| p.position));
        let away = DVec3::new(pos.x - from.x, 0.0, pos.z - from.z);
        let away = if away.length() > 0.1 {
            away.normalize()
        } else {
            let a = brain.random() * TAU;
            DVec3::new(a.cos() as f64, 0.0, a.sin() as f64)
        };
        let keep = brain.action == NpcAction::Flee
            && brain.destination_reason == "flee"
            && brain.destination.is_some_and(|d| {
                let ahead = DVec3::new(d.x - pos.x, 0.0, d.z - pos.z);
                ahead.length() > FLEE_REPLAN && ahead.normalize().dot(away) > 0.7
            });
        if !keep {
            brain.destination = Some(pos + away * FLEE_AHEAD);
            brain.destination_reason = "flee";
        }
        add(NpcAction::Flee, 4.0);
    }
    // Wounds (`wounds`): on a leg it can't stand on it neither flanks, climbs, revives nor
    // chases; unless brave it crawls back to its mates, else it fights on from where it is.
    // Disarmed, it backs off to its mates unless brave or cornered.
    if (wounds.lame() || wounds.disarmed) && fear.is_none() && !calm && !frenzied {
        let reach = weapon.reach.max(1.0) + 0.8;
        let lame = wounds.lame();
        scores.retain(|&(a, _)| {
            !(lame
                && matches!(
                    a,
                    NpcAction::Flank | NpcAction::SeekHighGround | NpcAction::Revive
                ))
        });
        for (a, v) in scores.iter_mut() {
            if *a == NpcAction::Engage && !ranged && dist > reach {
                *v *= if lame {
                    0.35
                } else {
                    0.5 + 0.4 * skills.courage
                };
            }
        }
        if confirmed {
            let mates = allies_near.min(2) as f32;
            let back = if lame {
                0.45 + 0.55 * (1.0 - skills.courage) + 0.12 * mates
            } else if dist > 2.5 {
                0.55 + 0.5 * (1.0 - skills.courage) + 0.1 * mates
            } else {
                0.0
            };
            if back > 0.0 {
                scores.push((NpcAction::Retreat, back));
            }
        }
    }
    // Inertia: keep doing the current thing unless something is clearly better.
    let current = brain.action;
    let committed = now - brain.action_since < 0.6;
    let best = scores
        .iter()
        .map(|&(a, v)| (a, if a == current { v + 0.12 } else { v }))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|x| x.0)
        .unwrap_or(NpcAction::Idle);
    let current_still_valid = scores.iter().any(|(a, v)| *a == current && *v > 0.0);
    // Terror and calm take hold at once.
    if !(committed && current_still_valid) || fear.is_some() || calm {
        brain.switch(best, now);
    }
    brain.scores = scores;
    match bid {
        Some(p) if brain.action == NpcAction::Revive => {
            if brain.revive != Some(p.ally) {
                brain.revive = Some(p.ally);
                brain.revive_kneel = 0.0;
                brain.revive_progress = 0.0;
                brain.revive_closest = f32::MAX;
                brain.revive_stalled = 0.0;
            }
            // The spot stays put once it kneels there.
            if brain.revive_kneel <= 0.0 || brain.destination.is_none() {
                brain.destination = Some(p.spot);
            }
            brain.destination_reason = "revive";
        }
        _ => {
            if let Some(ally) = brain.revive {
                // Something else won: the mate is up again, a better placed mate has it, or
                // it got too hot (an abort: it waits before trying again).
                let down = fallen.iter().any(|f| f.e == ally);
                let mine = revives.reviver(ally, world_now).is_none_or(|r| r == me);
                let aborted = down && mine && brain.order.is_none() && current == NpcAction::Revive;
                stop_revive(me, now, skills, brain, combat, revives, aborted);
            } else if bid.is_some() {
                // A bid it doesn't follow up is withdrawn.
                revives.release(me);
            }
        }
    }
    throw
}

/// What legs it can't stand on leave of its moves (`wounds`): no sprint and no dash, slower,
/// and kept low, down on one knee where it fights and dragging the leg as it crawls back.
fn hobble(wounds: &Wounds, motor: &NpcMotor, intent: &mut MoveIntent) {
    if !wounds.lame() && !wounds.limping {
        return;
    }
    intent.sprint = false;
    let top = wounds.top_speed(motor.run_speed) / motor.run_speed.max(1e-3);
    intent.direction = intent.direction.clamp_length_max(top);
    if wounds.lame() {
        intent.dash_to = None;
        intent.crouch = true;
    }
}

/// Something thrown: a smoke canister to land at a spot, or a frag at an enemy.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Throw {
    Smoke(DVec3),
    Frag { at: DVec3, target: Entity },
}

/// Flushing a pinned enemy out: from this much logic a squad's suppressor throws a grenade
/// at an enemy that has kept still behind cover for [`FLUSH_SECS`] plus up to
/// [`FLUSH_SPREAD`] more the less logic it has, from [`THROW_MIN`] to [`THROW_RANGE`] m off;
/// a frag unless a mate is within [`FRAG_CLEAR`] m of the spot (then smoke, which blinds the
/// enemy while the flankers close in); one throw at an enemy every [`THROW_GAP`] s per
/// squad, and each thrower every [`THROW_EVERY`] s. Keeping still is moving less than
/// [`STILL_SLACK`] m.
const FLUSH_LOGIC: f32 = 0.4;
const FLUSH_SECS: f64 = 6.0;
const FLUSH_SPREAD: f64 = 8.0;
const THROW_MIN: f64 = 7.0;
const THROW_RANGE: f64 = 32.0;
const FRAG_CLEAR: f64 = grenade::FRAG_RADIUS as f64 + 2.0;
const THROW_GAP: f64 = 8.0;
const THROW_EVERY: f64 = 20.0;
const STILL_SLACK: f64 = 1.5;

/// A grenade or smoke at the enemy it is pinning, if it has sat still behind cover long
/// enough (see [`FLUSH_LOGIC`]). Keeps track of how long it has.
#[allow(clippy::too_many_arguments)]
fn flush(
    me: Entity,
    pos: DVec3,
    skills: &NpcSkills,
    weapon: &NpcWeapon,
    faction: &Faction,
    (now, world_now): (f64, f64),
    brain: &mut NpcBrain,
    memory: &NpcMemory,
    w: &BrainWorld,
    claims: &[Claim],
) -> Option<Throw> {
    let target = brain.target?;
    let k = memory.get(target).filter(|k| k.awareness >= 0.8)?;
    let still = brain
        .still
        .filter(|&(e, at, _)| e == target && at.distance(k.last_position) < STILL_SLACK);
    let (_, _, since) = *brain
        .still
        .insert(still.unwrap_or((target, k.last_position, now)));
    if weapon.style != WeaponStyle::Ranged
        || weapon.spell
        || skills.logic < FLUSH_LOGIC
        || brain.role != "suppress"
        || world_now < brain.grenade_ready
        || now - since < FLUSH_SECS + FLUSH_SPREAD * (1.0 - skills.logic) as f64
        || now - k.last_seen > MANEUVER_SECS as f64
        || w.grenades.lately(target, world_now, THROW_GAP)
    {
        return None;
    }
    let flat = DVec2::new(k.last_position.x - pos.x, k.last_position.z - pos.z).length();
    if !(THROW_MIN..THROW_RANGE).contains(&flat) {
        return None;
    }
    let sight = Sight {
        world: &w.world,
        physics: physics_backend(&w.backend, &w.physics),
        ground: &w.ground,
        obscurance: Some(&w.obscurance),
    };
    // Only at an enemy behind cover; it lands just behind it, off by as much as the thrower is
    // a poor shot.
    let front = cover_front(&sight, k.last_position, &[me, target])?;
    let a = brain.random() * std::f32::consts::TAU;
    let off = (1.0 - skills.accuracy) * 2.0 * brain.random();
    let at = k.last_position - front.as_dvec3() * 0.6
        + DVec3::new(a.cos() as f64, 0.0, a.sin() as f64) * off as f64;
    brain.grenade_ready = world_now + THROW_EVERY;
    brain.still = Some((target, k.last_position, now));
    let mate_near = claims
        .iter()
        .any(|c| c.e != me && c.faction == *faction && c.pos.distance(at) < FRAG_CLEAR);
    Some(if mate_near {
        Throw::Smoke(at)
    } else {
        Throw::Frag { at, target }
    })
}

/// How far a medic throws a smoke canister (m), and how often it has one ready (s).
const SMOKE_RANGE: f64 = 35.0;
const SMOKE_EVERY_SECS: f64 = 14.0;

/// Where a medic throws smoke, if anywhere: between a downed mate of its squad within throwing
/// range (down a moment, its spot not hidden already) and the enemy with the clearest view of
/// a body kneeling over it, 2 m off the chest on the enemy's side.
#[allow(clippy::too_many_arguments)]
fn smoke_target(
    me: Entity,
    pos: DVec3,
    squad: Squad,
    faction: &Faction,
    now: f64,
    world_now: f64,
    memory: &NpcMemory,
    w: &BrainWorld,
    fallen: &[Fallen],
) -> Option<DVec3> {
    let sight = Sight {
        world: &w.world,
        physics: physics_backend(&w.backend, &w.physics),
        ground: &w.ground,
        obscurance: Some(&w.obscurance),
    };
    let flat = |a: DVec3, b: DVec3| DVec2::new(b.x - a.x, b.z - a.z);
    fallen
        .iter()
        .filter(|f| f.squad == squad && f.faction == *faction && f.e != me && f.down_for > 0.5)
        .filter(|f| f.chest().distance(pos) <= SMOKE_RANGE)
        .filter(|f| !w.smoke.covers(f.chest(), world_now))
        .filter_map(|f| {
            let kneeling = f.chest() + DVec3::Y * 0.9;
            memory
                .known
                .iter()
                .filter(|k| k.awareness >= 0.8 && now - k.last_seen < 3.0)
                .filter(|k| flat(f.chest(), k.last_position).length() < 45.0)
                .map(|k| {
                    let eye = k.last_position + DVec3::Y * 1.5;
                    (
                        sight.visibility(eye, kneeling, &[me, k.entity, f.e]),
                        k.last_position,
                    )
                })
                .filter(|(v, _)| *v > 0.3)
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(v, from)| (v, f.chest(), from))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, chest, from)| {
            let d = flat(chest, from).normalize_or_zero() * 2.0;
            DVec3::new(chest.x + d.x, chest.y, chest.z + d.y)
        })
}

/// A revive it could go for: the downed squad mate, how much it wants to (see
/// [`revive_score`]), and where it would kneel.
#[derive(Debug, Clone, Copy)]
struct RevivePlan {
    ally: Entity,
    score: f32,
    spot: DVec3,
}

/// Weigh reviving each downed mate of its squad in range (see [`weigh_revive`]) that no
/// better placed mate is seeing to, and pick the one it most wants to (keeping to the one it
/// is already after unless another is clearly better).
#[allow(clippy::too_many_arguments)]
fn consider_revive(
    me: Entity,
    pos: DVec3,
    squad: Squad,
    faction: &Faction,
    skills: &NpcSkills,
    vitals: &NpcVitals,
    combat: &NpcCombat,
    (now, world_now): (f64, f64),
    brain: &NpcBrain,
    memory: &NpcMemory,
    w: &BrainWorld,
    claims: &[Claim],
    fallen: &[Fallen],
    revives: &ReviveClaims,
) -> Option<RevivePlan> {
    if w.settings.ally_revive_secs <= 0.0 || fallen.is_empty() {
        return None;
    }
    let range = revive_range(&w.settings, claims.iter().any(|c| c.e == me && c.medic));
    let mut best: Option<(f32, RevivePlan)> = None;
    for f in fallen.iter().filter(|f| {
        f.squad == squad && f.faction == *faction && f.chest().distance(pos) as f32 <= range
    }) {
        let score = weigh_revive(
            me, pos, f, faction, skills, vitals, combat, now, brain, memory, w, claims,
        );
        if score <= 0.0 || !revives.open_to(f.e, me, score, world_now) {
            continue;
        }
        let keep = if brain.revive == Some(f.e) { 0.1 } else { 0.0 };
        if best.is_none_or(|(b, _)| score + keep > b) {
            let spot = revive_spot(f, &w.world, &w.ground);
            best = Some((
                score + keep,
                RevivePlan {
                    ally: f.e,
                    score,
                    spot,
                },
            ));
        }
    }
    best.map(|(_, p)| p)
}

/// How much it wants to revive downed mate `f` (see [`revive_score`]): how far it is, how
/// exposed its spot is to the enemies it knows (by line of sight from where they were last
/// seen to a body kneeling there, through smoke; less for an enemy looking elsewhere, and less
/// for one its mates are shooting at, as far as it trusts them), how much fire it is under
/// itself, its health, and whether the squad is winning.
#[allow(clippy::too_many_arguments)]
fn weigh_revive(
    me: Entity,
    pos: DVec3,
    f: &Fallen,
    faction: &Faction,
    skills: &NpcSkills,
    vitals: &NpcVitals,
    combat: &NpcCombat,
    now: f64,
    brain: &NpcBrain,
    memory: &NpcMemory,
    w: &BrainWorld,
    claims: &[Claim],
) -> f32 {
    let chest = f.chest();
    let dist = chest.distance(pos) as f32;
    let sight = Sight {
        world: &w.world,
        physics: physics_backend(&w.backend, &w.physics),
        ground: &w.ground,
        obscurance: Some(&w.obscurance),
    };
    // A body kneeling over the chest: its head about this high.
    let kneeling = chest + DVec3::Y * 0.9;
    let (mut melee_close, mut enemies) = (false, 0usize);
    // The most dangerous view counts fully, the others less (they can't all aim at once).
    let (mut views, mut worst) = (0.0f32, 0.0f32);
    // Nobody starts with an enemy close enough to strike it or the ally; once kneeling, it
    // lets go only for one closer still.
    let going = brain.action == NpcAction::Revive && brain.revive == Some(f.e);
    let (strike_me, strike_ally) = if going { (3.0, 3.0) } else { (4.5, 4.0) };
    // (An enemy at the ally holds the medic off too, however far it is: running in at a
    // fight over the body only gets it hit on the way.)
    let medic = claims.iter().any(|c| c.e == me && c.medic);
    for k in &memory.known {
        let ago = now - k.last_seen;
        if k.awareness < 0.5 || ago > 6.0 {
            continue;
        }
        let (to_me, to_ally) = (
            k.last_position.distance(pos),
            k.last_position.distance(chest),
        );
        // (A shooter that close is a matter of what it sees, below, not of its reach.)
        let shooter = k.history.back().is_some_and(|o| o.shooter);
        if ago < 1.5 && !shooter && (to_me < strike_me || to_ally < strike_ally) {
            melee_close = true;
        }
        if k.awareness < 0.8 {
            continue;
        }
        enemies += 1;
        // In sight now counts fully, seen a moment ago half (it may have ducked).
        let fresh = if k.visible {
            1.0
        } else if ago < 2.0 {
            0.5
        } else {
            0.0
        };
        if fresh > 0.0 && to_ally < 45.0 {
            let eye = k.last_position + DVec3::Y * 1.5;
            let view = sight.visibility(eye, kneeling, &[me, k.entity, f.e]);
            // One aiming somewhere else has to turn and aim first.
            let to = (chest - k.last_position).as_vec3();
            let facing = k.history.back().map_or(1.0, |o| {
                o.forward
                    .dot(Vec3::new(to.x, 0.0, to.z).normalize_or_zero())
            });
            let aim = ((facing - 0.3) / 0.65).clamp(0.0, 1.0);
            let watching = 0.15 + 0.85 * aim * aim * (3.0 - 2.0 * aim);
            // One its mates are shooting at keeps its head down (if it trusts them to).
            let covered = claims
                .iter()
                .any(|c| c.e != me && c.faction == *faction && c.target == Some(k.entity));
            let pinned = if covered { 0.75 * skills.teamwork } else { 0.0 };
            let e = fresh * view * (1.0 - 0.5 * to_ally as f32 / 45.0) * watching * (1.0 - pinned);
            views += e;
            worst = worst.max(e);
        }
    }
    let exposure = worst + 0.4 * (views - worst);
    let around = claims
        .iter()
        .filter(|c| c.e != me && c.faction == *faction && c.pos.distance(pos) < 30.0)
        .count();
    let ours = around as f32 + 1.0;
    let theirs = enemies as f32;
    let hurt_lately = combat.last_hurt > 0.0 && now - combat.last_hurt < 2.0;
    // The squad's medic is up, in range of the ally and not much farther from it than this
    // one is: the others leave it to it.
    let medic_near = !medic
        && claims.iter().any(|c| {
            let d = c.pos.distance(chest) as f32;
            c.e != me
                && c.medic
                && c.faction == *faction
                && c.squad == Some(f.squad)
                && d <= revive_range(&w.settings, true)
                && d <= dist + MEDIC_LEAD
        });
    let case = ReviveCase {
        dist,
        range: revive_range(&w.settings, medic),
        down_for: f.down_for,
        exposure,
        under_fire: combat.suppression + if hurt_lately { 0.6 } else { 0.0 },
        health: vitals.fraction(),
        balance: (ours - theirs) / (ours + theirs).max(1.0),
        melee_close,
        medic,
        medic_near,
        ally_medic: f.medic,
        done: if going {
            brain.revive_progress / revive_secs(&w.settings, skills).max(0.1)
        } else {
            0.0
        },
    };
    revive_score(&case, skills).0
}

/// How much farther from a downed mate than another squad mate the medic may be for the other
/// to leave it to the medic (m).
const MEDIC_LEAD: f32 = 6.0;

/// For this long after a squad mate goes down (s), the others leave it to the squad's medic if
/// it is near enough to go.
const MEDIC_FIRST: f32 = 3.0;

/// How far a squad mate goes to revive a downed ally (m): `ally_revive_range`, half as far
/// again for the squad's medic.
fn revive_range(settings: &NpcSettings, medic: bool) -> f32 {
    settings.ally_revive_range * if medic { 1.5 } else { 1.0 }
}

/// The enemy that most threatens a squad mate kneeling (or about to) at `at`, for a mate
/// covering it (`"cover"`: of those seen a moment ago, the one with the clearest view of it,
/// nearer counting more) or screening it (`"screen"`: the nearest to it); or, for one driving
/// an enemy off a downed mate lying at `at` (`"clear"`), the nearest within reach of it.
fn guard_threat(
    me: Entity,
    role: &str,
    at: DVec3,
    now: f64,
    memory: &NpcMemory,
    w: &BrainWorld,
) -> Option<Known> {
    let fresh = |k: &&Known| k.awareness >= 0.8 && now - k.last_seen < 2.0;
    let flat = |p: DVec3| DVec2::new(p.x - at.x, p.z - at.z).length();
    match role {
        "clear" => memory
            .known
            .iter()
            .filter(fresh)
            .filter(|k| flat(k.last_position) < CLEAR_RADIUS + 1.0)
            .min_by(|a, b| flat(a.last_position).total_cmp(&flat(b.last_position)))
            .cloned(),
        "screen" => memory
            .known
            .iter()
            .filter(fresh)
            .filter(|k| flat(k.last_position) < 20.0)
            .min_by(|a, b| flat(a.last_position).total_cmp(&flat(b.last_position)))
            .cloned(),
        "cover" => {
            let sight = Sight {
                world: &w.world,
                physics: physics_backend(&w.backend, &w.physics),
                ground: &w.ground,
                obscurance: Some(&w.obscurance),
            };
            let kneeling = at + DVec3::Y * 0.9;
            memory
                .known
                .iter()
                .filter(fresh)
                .filter(|k| flat(k.last_position) < 45.0)
                .map(|k| {
                    let eye = k.last_position + DVec3::Y * 1.5;
                    let view = sight.visibility(eye, kneeling, &[me, k.entity]);
                    (view * (1.0 - 0.5 * flat(k.last_position) as f32 / 45.0), k)
                })
                .filter(|(v, _)| *v > 0.1)
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, k)| k.clone())
        }
        _ => None,
    }
}

/// What a squad mate weighs before going to revive a downed ally (see [`revive_score`]).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct ReviveCase {
    /// How far it is to the ally (m), and how far squad mates go at most (m).
    pub dist: f32,
    pub range: f32,
    /// How long the ally has been down (s).
    pub down_for: f32,
    /// How exposed the ally's spot is: the known enemies that can see a body kneeling there,
    /// each 0..1 by how clear the view is (less for one not seen this moment, or far off).
    pub exposure: f32,
    /// How much fire it is under itself (suppression 0..1, plus 0.6 for a recent hit).
    pub under_fire: f32,
    /// Its own health (0..1).
    pub health: f32,
    /// Who is winning: −1 (far outnumbered) .. 1 (the enemy is).
    pub balance: f32,
    /// An enemy is close enough to strike it or the ally.
    pub melee_close: bool,
    /// It is the squad's medic; or the squad's medic is up and in range of the ally.
    pub medic: bool,
    pub medic_near: bool,
    /// The ally is the squad's medic (the squad wants it back most).
    pub ally_medic: bool,
    /// How much of the revive it has done already (0..1): nearly done, it sees it through.
    pub done: f32,
}

/// How much a fighter with `skills` wants to revive a downed ally now (a utility to set against
/// its other actions; 0 = not at all), and how risky it judges it (0..1).
///
/// It has to notice the ally went down first (later with a slow reaction and little
/// teamwork). Teamwork, a squad that is winning and a short run make it keener, and a rookie
/// also dashes in on impulse just after it notices. Danger (the ally's spot in the enemy's
/// view, being under fire itself) counts for as much as its logic lets it see: a skilled
/// fighter holds off until its mates have the enemy's heads down or smoke screens the spot; a
/// rookie runs straight in. Badly hurt, a smart fighter leaves it to someone else. Nobody
/// kneels with an enemy close enough to strike. Once well into it, it sees it through unless
/// it gets really hot. The squad's medic watches for downs (it notices in half the time) and
/// wants it most; for the first seconds the others want it less while the medic is near
/// enough to go.
pub(crate) fn revive_score(c: &ReviveCase, s: &NpcSkills) -> (f32, f32) {
    if c.melee_close || c.range <= 0.0 || c.dist > c.range {
        return (0.0, 1.0);
    }
    let notice =
        (2.0 * s.reaction_time + 0.8 * (1.0 - s.teamwork)) * if c.medic { 0.5 } else { 1.0 };
    if c.down_for < notice {
        return (0.0, 0.0);
    }
    let since = c.down_for - notice;
    let impulse = 0.45 * (1.0 - s.logic) * (1.0 - (since / 4.0).clamp(0.0, 1.0));
    let desire = 1.0
        + 0.3 * s.teamwork
        + 0.12 * c.balance.clamp(-1.0, 1.0)
        + impulse
        + 0.6 * c.done.clamp(0.0, 1.0)
        + if c.medic { 0.6 } else { 0.0 }
        + if c.ally_medic { 0.4 } else { 0.0 };
    // The medic gets the first few seconds; after that anyone goes.
    let desire = if c.medic_near && !c.ally_medic && c.down_for < MEDIC_FIRST {
        desire * 0.6
    } else {
        desire
    };
    let near = 1.0 - 0.35 * (c.dist / c.range).powi(2);
    // The more it thinks, the more a watched spot weighs: a skilled fighter waits until the
    // watcher looks away, is pinned by its mates' fire or loses the spot in smoke (all of which
    // lower `exposure`); a rookie runs straight in.
    let watched = (0.55 + 0.6 * s.logic) * c.exposure.clamp(0.0, 2.0);
    let danger = watched + 0.7 * c.under_fire.clamp(0.0, 1.5);
    let caution = 0.2 + 1.1 * s.logic;
    let risk = (danger * caution).clamp(0.0, 1.0);
    let hurt = (1.0 - c.health / 0.4).max(0.0) * (0.2 + 0.6 * s.logic);
    ((desire * near * (1.0 - risk) - hurt).max(0.0), risk)
}

/// Where to kneel to revive `f`: where its knees go beside its chest (see [`Lie::kneel_by`]),
/// on the side of the arm along its body (clear of the arm flung out wide and of what it
/// flung), unless that is inside an obstacle or off an edge and the other side isn't.
fn revive_spot(f: &Fallen, world: &TacticalWorld, ground: &Ground) -> DVec3 {
    let feet = f.pos.y;
    let spot = |side: usize| {
        let p = f.at(f.lie.sternum() * Vec3::new(1.0, 0.0, 1.0) + f.lie.kneel_by(side));
        let h = world.surface_height(p, feet, 0.5, ground);
        let ok = (h - feet).abs() < 0.3 && !world.blocked_at(p, 0.35, 1.0, None);
        (DVec3::new(p.x, h, p.z), ok)
    };
    match (spot(f.lie.along()), spot(f.lie.flung)) {
        ((_, false), (p, true)) | ((p, _), _) => p,
    }
}

/// How far from where its knees go a reviver may kneel down (m, flat): as close as it gets
/// with someone standing on the spot (the body kneels over to it). Once down, it stays down
/// as long as it is within [`REVIVE_STAY`] of it.
pub(crate) const REVIVE_ARRIVE: f64 = 0.9;

/// How far from where its knees go a kneeling reviver may be pushed and stay down (m, flat;
/// the body kneels over to the spot from as far). Pushed farther, it gets up and goes back.
pub(crate) const REVIVE_STAY: f64 = 1.0;

/// How far it has left to go to `dest` along its path (m, flat).
fn way_left(pos: DVec3, dest: DVec3, nav: &NavAgent) -> f32 {
    let flat = |a: DVec3, b: DVec3| DVec2::new(b.x - a.x, b.z - a.z).length();
    let (mut at, mut left) = (pos, 0.0);
    for &p in &nav.path {
        left += flat(at, p);
        at = p;
    }
    (left + flat(at, dest)) as f32
}

/// How long a fighter with `skills` takes to revive a downed mate (s): `ally_revive_secs`, a
/// fifth quicker with teamwork 1, a fifth slower with 0.
pub(crate) fn revive_secs(settings: &NpcSettings, skills: &NpcSkills) -> f32 {
    settings.ally_revive_secs * (1.2 - 0.4 * skills.teamwork.clamp(0.0, 1.0))
}

/// Stop reviving: give up the claim and the progress. After an abort (`aborted`: it broke it
/// off while the mate is still down) it counts it and waits a while before trying again, the
/// skilled longer (they let things calm down first).
pub(crate) fn stop_revive(
    me: Entity,
    now: f64,
    skills: &NpcSkills,
    brain: &mut NpcBrain,
    combat: &mut NpcCombat,
    revives: &mut ReviveClaims,
    aborted: bool,
) {
    revives.release(me);
    brain.revive = None;
    if brain.revive_kneel > 0.0 {
        // Off its knees first, its weapon taken up again.
        brain.revive_rise_until = now + NpcBrain::REVIVE_STAND_SECS;
    }
    brain.revive_kneel = 0.0;
    brain.revive_progress = 0.0;
    if brain.destination_reason == "revive" {
        brain.destination = None;
        brain.destination_reason = "";
    }
    if aborted {
        combat.stats.revives_aborted += 1;
        brain.revive_retry = now + 0.75 + 1.5 * skills.logic as f64;
    }
}

#[allow(clippy::too_many_arguments)]
fn pick_spot(
    me: Entity,
    pos: DVec3,
    skills: &NpcSkills,
    weapon: &NpcWeapon,
    faction: &Faction,
    now: f64,
    brain: &mut NpcBrain,
    memory: &NpcMemory,
    nav: &mut NavAgent,
    w: &mut BrainWorld,
    s: &mut Scratch,
) {
    let Some(target) = brain.target else {
        return;
    };
    let Some(k) = memory.get(target) else {
        return;
    };
    // Besieging it behind its cover: the spot is weighed against where it would show (or,
    // closing in, where it hides).
    let siege = brain
        .siege
        .filter(|s| brain.action == NpcAction::Besiege && s.target == target);
    let target_pos = siege.map_or(k.last_position, |s| s.aim_feet());
    let target_forward = k.history.back().map(|h| h.forward).unwrap_or_else(|| {
        Vec3::new(
            (pos.x - target_pos.x) as f32,
            0.0,
            (pos.z - target_pos.z) as f32,
        )
        .normalize_or(Vec3::Z)
    });
    // The medic fights from the back line, a little farther off than its weapon would have it.
    let back = if s.claims.iter().any(|c| c.e == me && c.medic) {
        3.0
    } else {
        0.0
    };
    // A rookie with a gun doesn't weigh positions: it rushes straight at the enemy (closing on
    // one behind cover too, `besiege`).
    let closing = siege.is_some_and(|s| s.tactic == Tactic::CloseOnHidden);
    if (brain.action == NpcAction::Engage || closing)
        && weapon.style == WeaponStyle::Ranged
        && skills.logic < RUSH_LOGIC
    {
        let target_pos = k.last_position;
        let mut ctx = w.nav.ctx(&w.world, &w.ground, &w.water);
        let back = DVec3::new(pos.x - target_pos.x, 0.0, pos.z - target_pos.z);
        let back = back.normalize_or(DVec3::Z) * RUSH_GAP.min(back.length());
        let spot = target_pos + back;
        brain.destination = Some(ctx.nearest_walkable(spot, 1.5).unwrap_or(spot));
        brain.destination_reason = "rush";
        brain.in_cover = false;
        brain.low_cover = false;
        brain.next_position = now + 1.0;
        return;
    }
    let going_round = brain.action == NpcAction::Flank && brain.role == "flank";
    let ideal = match brain.action {
        NpcAction::Besiege if let Some(s) = siege => {
            let off = DVec2::new(pos.x - target_pos.x, pos.z - target_pos.z).length() as f32;
            besiege::range_for(s.tactic, off, weapon.ideal_range())
        }
        NpcAction::Retreat => weapon.ideal_range().max(8.0) * 2.2,
        NpcAction::Flank => weapon.ideal_range().clamp(6.0, 14.0),
        _ => weapon.ideal_range() + back,
    };
    let mut allies = Vec::new();
    let mut ally_angles = Vec::new();
    let mut flank_angles = Vec::new();
    for c in &s.claims {
        if c.e == me || c.faction != *faction {
            continue;
        }
        allies.push(c.pos);
        if let Some(d) = c.dest {
            allies.push(d);
        }
        if c.target != Some(target) {
            continue;
        }
        let angle = |p: DVec3| {
            Vec3::new(
                (p.x - target_pos.x) as f32,
                0.0,
                (p.z - target_pos.z) as f32,
            )
            .normalize_or_zero()
        };
        ally_angles.push(angle(c.dest.unwrap_or(c.pos)));
        // Going round a target in cover, a flanker weighs only its fellow flankers' ways
        // round (to go the same way unless the other side is clearly better).
        if let Some(p) = c.flank {
            flank_angles.push(angle(p));
        }
    }
    let other_threats: Vec<DVec3> = memory
        .known
        .iter()
        .filter(|o| o.entity != target && o.awareness >= 0.8)
        .map(|o| o.last_position)
        .take(4)
        .collect();
    let explosives: Vec<(DVec3, f32)> = w
        .props
        .iter()
        .filter(|(_, _, p)| !p.detonated)
        .map(|(_, t, p)| (t.translation, p.radius))
        .collect();
    let mut q = PositionQuery {
        me,
        from: pos,
        target,
        target_pos,
        target_forward,
        other_threats,
        allies,
        ally_angles,
        front: None,
        ideal_range: ideal,
        // (Not a spot picked for something else.)
        current_destination: brain.destination.filter(|_| {
            siege.is_none()
                || Tactic::ALL
                    .iter()
                    .any(|t| t.name() == brain.destination_reason)
        }),
        logic: skills.logic,
        weights: if let Some(s) = siege {
            besiege::weights(s.tactic, skills.logic)
        } else if brain.role == "suppress" {
            // Pinning: a spot to fire on the enemy's cover from and stay at, not a way round
            // to a shot at the enemy itself (that's the flankers' job).
            let w = PositionWeights::for_action(brain.action, skills.logic);
            PositionWeights {
                flank: 0.0,
                pincer: 0.0,
                can_shoot: w.can_shoot * 0.3,
                travel: w.travel + 0.7,
                stay: w.stay + 1.5,
                ..w
            }
        } else {
            PositionWeights::for_action(brain.action, skills.logic)
        },
        explosives,
        search_radius: (ideal + 10.0).clamp(14.0, 32.0),
    };
    let BrainWorld {
        world,
        nav: grid,
        ground,
        water,
        heat,
        obscurance,
        physics,
        backend,
        ..
    } = w;
    let mut navctx = grid.ctx(world, ground, water);
    // Arriving somewhere new, the ground round us and the enemy is worked out off the step
    // first (`nav::NavCtx::ensure_around`): look again in a moment rather than weighing spots
    // on ground that isn't walkable yet and settling on none for seconds.
    navctx.ensure_around([pos, target_pos], 1.5);
    if !navctx.built_around(pos, 1.5) || !navctx.built_around(target_pos, 1.5) {
        brain.next_position = now + 0.1;
        return;
    }
    let mut ctx = TacticsCtx {
        sight: Sight {
            world,
            physics: physics_backend(backend, physics),
            ground,
            obscurance: Some(obscurance),
        },
        nav: &mut navctx,
        heat,
    };
    // A target behind cover is flanked from its side: off the side of its cover, on cover that
    // sees past it, the same side as the other flanker unless the other side is clearly
    // better, not round behind it. One in the open is simply gone round (pincer and flank).
    if going_round && let Some(front) = cover_front(&ctx.sight, target_pos, &[me, target]) {
        let w = q.weights;
        q.front = Some(front);
        q.ally_angles = flank_angles;
        q.weights = PositionWeights {
            flank: 0.0,
            pincer: -1.0,
            side: 3.0,
            can_shoot: w.can_shoot * 1.6,
            cover: w.cover + 0.3,
            ..w
        };
    }
    let chosen = choose_position(&mut ctx, &q, &mut s.path, &mut s.spots);
    // Remember high ground for later (it shows up among the spots when the weights ask for it).
    if brain.action == NpcAction::SeekHighGround && chosen.is_none_or(|c| c.reason != "high_ground")
    {
        brain.high_ground = None;
    }
    brain.spots.clear();
    brain.spots.extend_from_slice(&s.spots);
    let settle = match brain.action {
        NpcAction::Engage => 2.5,
        NpcAction::Flank => 3.0,
        _ => 2.0,
    } * (0.8 + 0.4 * brain.random() as f64);
    // Nothing found while the ground round the enemy is still being worked out: look
    // again soon, not after settling.
    brain.next_position = if chosen.is_none() && ctx.nav.warming() {
        now + 0.25
    } else {
        now + settle
    };
    if let Some(spot) = chosen.filter(|_| going_round) {
        // Round to the flank with the squad: a way out of the enemy's sight, taken from cover
        // to cover in turns (see `bound`).
        let eye = target_pos + DVec3::Y * 1.6;
        let ignore = [me, target];
        let sight = Sight {
            world,
            physics: physics_backend(backend, physics),
            ground,
            obscurance: Some(obscurance),
        };
        // The sight line to each block of 2×2 cells (1 m) and metre of height is asked once,
        // from the first cell searched in it: the search weighs thousands of cells, and a
        // line for each was nine tenths of its time (25 ms for a 41 m flank at the arena,
        // VM). Game AI Pro 3's tactical navmesh paths likewise weigh exposure per polygon.
        let mut seen_blocks =
            bevy_platform::collections::HashMap::<(i64, i64, i64), bool>::default();
        let mut seen = |p: DVec3| {
            let block = (p.x.floor() as i64, p.z.floor() as i64, p.y.floor() as i64);
            *seen_blocks
                .entry(block)
                .or_insert_with(|| sight.clear(eye, p + DVec3::Y * BODY_SEEN, &ignore))
        };
        let mut ctx = grid.ctx(world, ground, water);
        let mut cost = |p: DVec3| {
            let h = heat.sample(p + DVec3::Y * 0.5);
            if h > 150.0 {
                f32::INFINITY
            } else {
                (h / 25.0).max(0.0) + if seen(p) { IN_SIGHT_COST } else { 0.0 }
            }
        };
        ctx.find_path(pos, spot.position, &mut cost, &mut s.path);
        if s.path.is_empty() {
            s.path.push(spot.position);
        }
        let moved = brain
            .flank_goal
            .is_none_or(|g| g.distance(spot.position) > 1.5);
        if moved {
            brain.in_position = false;
        }
        brain.flank_goal = Some(spot.position);
        brain.flank_route.clear();
        let mut from = pos;
        brain.flank_route.push(pos);
        for &p in &s.path {
            let n = (from.distance(p) / ROUTE_STEP).ceil().max(1.0) as usize;
            for k in 1..=n {
                brain.flank_route.push(from.lerp(p, k as f64 / n as f64));
            }
            from = p;
        }
        brain.destination_reason = "flank";
        brain.in_cover = spot.covered;
        brain.low_cover = spot.low_cover;
        if brain.in_position {
            brain.destination = Some(spot.position);
        } else if brain.holding {
            brain.destination = Some(pos);
        } else {
            next_hop(brain, nav, now, &sight, eye, &ignore);
        }
    } else if let Some(spot) = chosen {
        brain.destination = Some(spot.position);
        brain.destination_reason = match brain.action {
            NpcAction::TakeCover => "cover",
            NpcAction::Flank => "flank",
            NpcAction::SeekHighGround => "high ground",
            NpcAction::Retreat => "fall back",
            NpcAction::Besiege => siege.map_or(spot.reason, |s| s.tactic.name()),
            _ => spot.reason,
        };
        brain.in_cover = spot.covered;
        brain.low_cover = spot.low_cover;
        nav.path.clear();
        nav.path.extend_from_slice(&s.path);
        nav.goal = Some(spot.position);
        nav.status = Some(PathStatus::Complete);
        nav.planned_at = now;
    }
    // Look for high ground to remember (cheap scan, smart shooters only).
    if weapon.style == WeaponStyle::Ranged
        && skills.logic >= 0.5
        && brain.high_ground.is_none()
        && now >= brain.next_high_ground_check
    {
        brain.next_high_ground_check = now + 4.0;
        let mut nctx = grid.ctx(world, ground, water);
        let step = 2.0f64;
        // One route check a look (a hilltop of unreachable cells would otherwise search its
        // way round each one in a single step): each look starts the scan somewhere else.
        let start = (now * 37.0) as usize;
        for k in 0..17 * 17 {
            let c = (start + k) % (17 * 17);
            let (i, j) = ((c / 17) as f64 - 8.0, (c % 17) as f64 - 8.0);
            let p = target_pos + DVec3::new(i * step, 0.0, j * step);
            let (h, ok) = nctx.sample(DVec3::new(p.x, p.y + 1.0, p.z));
            if ok && h > target_pos.y + 0.9 && h < target_pos.y + 6.0 {
                let spot = DVec3::new(p.x, h, p.z);
                // Reachable?
                let status = nctx.find_path(pos, spot, &mut |_| 0.0, &mut s.path);
                if status == PathStatus::Complete {
                    brain.high_ground = Some(spot);
                }
                break;
            }
        }
    }
}

/// Which way the cover the enemy at `at` is behind faces (XZ, from it), if it is behind any:
/// the mean of the ways round it that are blocked within [`COVER_PROBE`] m at chest height.
pub(crate) fn cover_front(sight: &Sight, at: DVec3, ignore: &[Entity]) -> Option<Vec3> {
    let chest = at + DVec3::Y * 1.0;
    let mut sum = Vec3::ZERO;
    let mut blocked = 0;
    for k in 0..16 {
        let a = k as f32 / 16.0 * std::f32::consts::TAU;
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        if !sight.clear(chest, chest + d.as_dvec3() * COVER_PROBE, ignore) {
            sum += d;
            blocked += 1;
        }
    }
    // Walled in all round (or nearly): no one way.
    (blocked > 0 && sum.length() > 0.25 * blocked as f32).then(|| sum.normalize())
}

/// How far round an enemy [`cover_front`] looks for its cover (m).
const COVER_PROBE: f64 = 2.5;

/// How long a squad keeps pinning an enemy in cover or going round it without seeing it (s).
const MANEUVER_SECS: f32 = 10.0;

/// Running in terror: the spot it runs for, this far ahead (m), and how near it gets before it
/// picks the next.
const FLEE_AHEAD: f64 = 16.0;
const FLEE_REPLAN: f64 = 5.0;
/// Below this much logic a shooter rushes straight at its enemy (to this far from it, m).
const RUSH_LOGIC: f32 = 0.3;
const RUSH_GAP: f64 = 4.0;
/// Going round to a flank: a body is seen at this height (m); a stretch of the way the enemy
/// sees costs this many times its length more; the way is followed in steps this long (m).
const BODY_SEEN: f64 = 1.2;
const IN_SIGHT_COST: f32 = 4.0;
const ROUTE_STEP: f64 = 1.0;
/// A bound from cover to cover is at least this long (m), and a cover more than this far on
/// is taken before it (or, with no cover, a stop this far on); the flanker holds each cover
/// at least this long (s).
const HOP_MIN: f64 = 3.5;
const HOP_MAX: f64 = 9.0;
const HOLD_SECS: f64 = 0.6;

/// How long after it last saw its enemy a shooter keeps firing at where it was: the squad's
/// suppressor as long as the maneuver lasts, a flanker holding a cover (covering its mate) or
/// a shooter covering a revive a few seconds.
fn suppress_secs(brain: &NpcBrain) -> f64 {
    match brain.role {
        "suppress" => MANEUVER_SECS as f64,
        "cover" => 4.0,
        "flank" if brain.holding || !brain.bound => 4.0,
        _ => 0.0,
    }
}

/// The flanker's next bound along its way round: to the last spot out of the enemy's sight
/// before the way shows it (at least [`HOP_MIN`] on), to a cover once it is [`HOP_MAX`] on, or,
/// with no cover, a stop a little farther; the flank spot itself last.
fn next_hop(
    brain: &mut NpcBrain,
    nav: &mut NavAgent,
    now: f64,
    sight: &Sight,
    eye: DVec3,
    ignore: &[Entity],
) {
    let route = &brain.flank_route;
    if route.is_empty() {
        return;
    }
    let hidden = |p: DVec3| !sight.clear(eye, p + DVec3::Y * BODY_SEEN, ignore);
    let mut along = 0.0;
    let mut pick = route.len() - 1;
    let mut cover = None;
    for i in 1..route.len() {
        along += route[i - 1].distance(route[i]);
        if hidden(route[i]) {
            if along >= HOP_MIN {
                cover = Some(i);
            }
        } else if let Some(c) = cover {
            pick = c;
            break;
        }
        if along >= HOP_MAX
            && let Some(c) = cover
        {
            pick = c;
            break;
        }
        if along >= HOP_MAX * 1.6 {
            pick = i;
            break;
        }
    }
    nav.path.clear();
    nav.path.extend_from_slice(&route[1..=pick]);
    brain.flank_route.drain(..pick);
    let hop = brain.flank_route[0];
    brain.destination = Some(hop);
    nav.goal = Some(hop);
    nav.status = Some(PathStatus::Complete);
    nav.planned_at = now;
}

/// Flanking with the squad: it holds the cover it has reached while it isn't its turn
/// (crouched, covering the mate that moves) and a moment after, then runs on to the next cover
/// on its way round; at its flank spot it stays. Returns whether it is where it should be
/// now (holding, or there): it shoots from there.
#[allow(clippy::too_many_arguments)]
fn bound(
    me: Entity,
    pos: DVec3,
    known: Option<&Known>,
    now: f64,
    brain: &mut NpcBrain,
    nav: &mut NavAgent,
    w: &mut BrainWorld,
    s: &mut Scratch,
    out: &mut MoveIntent,
) -> bool {
    let Some(goal) = brain.flank_goal else {
        return true;
    };
    if brain.in_position {
        follow(pos, goal, JOG, nav, now, w, s, out);
        return true;
    }
    if !brain.bound || (brain.holding && now < brain.hold_until) {
        out.crouch = true;
        return true;
    }
    if brain.holding {
        // Its turn again: on to the next cover.
        brain.holding = false;
        if let (Some(k), Some(target)) = (known, brain.target) {
            let sight = Sight {
                world: &w.world,
                physics: physics_backend(&w.backend, &w.physics),
                ground: &w.ground,
                obscurance: Some(&w.obscurance),
            };
            let eye = k.last_position + DVec3::Y * 1.6;
            next_hop(brain, nav, now, &sight, eye, &[me, target]);
        }
    }
    let Some(dest) = brain.destination else {
        return true;
    };
    let far = DVec2::new(dest.x - pos.x, dest.z - pos.z).length() > 2.5;
    let there = follow(pos, dest, 1.0, nav, now, w, s, out);
    out.sprint = far;
    if there {
        if dest.distance(goal) < 1.0 {
            brain.in_position = true;
        } else {
            brain.holding = true;
            brain.hold_until = now + HOLD_SECS;
        }
    }
    there
}

/// A melee mate screening a kneeling medic stands this far from it toward the enemy (m, flat),
/// and goes for an enemy only once it is within [`SCREEN_ENGAGE`] of the medic.
const SCREEN_GAP: f64 = 2.0;
const SCREEN_ENGAGE: f64 = 5.0;

const WALK: f32 = 0.36;
/// How long a turn to shoot at a foe lasts (s).
const SHOT_TOKEN_SECS: f32 = 1.5;
/// A flusher this near the edge it was sent round goes for the foe.
const FLUSH_THERE: f64 = 1.2;
const JOG: f32 = 0.7;
/// `logic × defense` above which a melee fighter waits out an enemy's swing to counter it
/// instead of trading blows (elites and masters; veterans still trade).
const COUNTER_FIGHTER: f32 = 0.6;

#[allow(clippy::too_many_arguments)]
fn drive(
    me: Entity,
    pos: DVec3,
    t: &Transform,
    skills: &NpcSkills,
    weapon: &NpcWeapon,
    motor: &NpcMotor,
    clock: &NpcClock,
    (world_now, faction): (f64, Faction),
    brain: &mut NpcBrain,
    memory: &NpcMemory,
    combat: &mut NpcCombat,
    nav: &mut NavAgent,
    intent: &mut MoveIntent,
    w: &mut BrainWorld,
    revives: &mut ReviveClaims,
    s: &mut Scratch,
) {
    let now = clock.now;
    // Hit or knocked off balance on the way or kneeling: it lets go at once.
    if brain.action == NpcAction::Revive
        && (combat.last_hurt > brain.action_since || combat.is_staggered(now))
    {
        stop_revive(me, now, skills, brain, combat, revives, true);
        brain.switch(NpcAction::Idle, now);
        brain.next_think = now;
    }
    let mut out = MoveIntent::default();
    let fwd = {
        let f = t.forward();
        Vec3::new(f.x, 0.0, f.z).normalize_or(Vec3::NEG_Z)
    };
    let known = brain.target.and_then(|e| memory.get(e));
    // What it acts on: the enemy as it was one reaction time ago.
    let perceived: Option<Snapshot> =
        known.and_then(|k| k.perceived(now, skills.reaction_time).copied());
    let target_pos = perceived
        .map(|p| p.position)
        .or(known.map(|k| k.last_position));
    let to_target = target_pos.map(|p| {
        let v = Vec3::new((p.x - pos.x) as f32, 0.0, (p.z - pos.z) as f32);
        (v.normalize_or(fwd), v.length())
    });
    if let Some((d, _)) = to_target
        && brain.alert >= AlertLevel::Searching
    {
        out.look = Some(d);
    }

    // ------------------------------------------------------------ defense overrides
    let attacker_dir = combat
        .incoming
        .iter()
        .rev()
        .find_map(|a| w.seen.get(a.attacker))
        .map(|a| {
            Vec3::new(
                (a.position.x - pos.x) as f32,
                0.0,
                (a.position.z - pos.z) as f32,
            )
            .normalize_or(fwd)
        });
    if combat.is_staggered(now) {
        *intent = out;
        return;
    }
    // Read the swing and holding the guard back for a parry: don't start anything now.
    if combat
        .incoming
        .iter()
        .any(|a| !a.handled && now >= a.react_at && now < a.lands_at)
    {
        out.look = attacker_dir.or(out.look);
        *intent = out;
        return;
    }
    match combat.defense {
        Defense::Block { until } | Defense::Parry { until } if now < until => {
            out.block = true;
            if let Some(d) = attacker_dir {
                out.look = Some(d);
                out.direction = -d * 0.15;
            }
            *intent = out;
            return;
        }
        Defense::Dodge { until } if now < until => {
            if brain.dodge_issued != until {
                brain.dodge_issued = until;
                let d = attacker_dir.unwrap_or(fwd);
                let side =
                    Vec3::new(-d.z, 0.0, d.x) * if brain.random() < 0.5 { 1.0 } else { -1.0 };
                let back = -d * 0.4;
                let mut landing =
                    pos + ((side + back).normalize() * motor.dash_distance).as_dvec3();
                let mut ctx = w.nav.ctx(&w.world, &w.ground, &w.water);
                if !ctx.walkable(landing) {
                    landing = pos + ((-side + back).normalize() * motor.dash_distance).as_dvec3();
                }
                out.dash_to = Some(landing);
            }
            out.look = attacker_dir.or(out.look);
            *intent = out;
            return;
        }
        _ => {}
    }
    // Holding a draw on where a foe in cover will show (`besiege`): loosed when it shows,
    // lobbed over when it doesn't, lowered when the arms tire.
    if brain.action == NpcAction::Besiege && matches!(combat.phase, AttackPhase::Windup { .. }) {
        hold_draw(
            me,
            pos,
            known,
            skills,
            weapon,
            (clock, world_now, faction),
            brain,
            combat,
            w,
        );
    }
    // Mid-attack: commit.
    if let AttackPhase::Windup { aim, heavy, .. } = combat.phase {
        let d = Vec3::new((aim.x - pos.x) as f32, 0.0, (aim.z - pos.z) as f32).normalize_or(fwd);
        out.look = Some(d);
        // (An archer or rifleman the animation module poses shoots on its own cues:
        // `intent_body.rs`.)
        let cued = combat.anim_strikes && weapon.style == WeaponStyle::Ranged;
        out.attack = (!cued).then_some(if weapon.spell {
            engine_world::AttackKind::Spell
        } else if weapon.style == WeaponStyle::Ranged {
            engine_world::AttackKind::Ranged
        } else if heavy && combat.anim_strikes {
            // The animation module presses a heavy strike for it.
            engine_world::AttackKind::Dash
        } else {
            engine_world::AttackKind::Melee
        });
        if weapon.style == WeaponStyle::Melee {
            out.direction = d * 0.25;
        }
        *intent = out;
        return;
    }

    let ready = combat.phase == AttackPhase::Ready && now >= combat.ready_at;
    let explosive_target = brain
        .explosive
        .and_then(|e| w.props.get(e).ok().map(|(_, pt, _)| (e, pt.translation)));
    let mut stuck = false;
    match brain.action {
        NpcAction::Idle | NpcAction::Down => {}
        NpcAction::Patrol => {
            let home = brain.home.unwrap_or(pos);
            if (brain.destination.is_none() || brain.destination_reason != "patrol")
                && now >= brain.wait_until
            {
                let a = brain.random() * TAU;
                let r = 8.0 * brain.random().sqrt();
                let p = home + DVec3::new((a.cos() * r) as f64, 0.0, (a.sin() * r) as f64);
                brain.destination = Some(p);
                brain.destination_reason = "patrol";
            }
            if let Some(dest) = brain.destination
                && follow(pos, dest, WALK, nav, now, w, s, &mut out)
            {
                brain.destination = None;
                brain.wait_until = now + 2.0 + 3.0 * brain.random() as f64;
            }
        }
        NpcAction::Investigate => {
            if let Some(st) = memory.stimulus {
                brain.destination = Some(st.position);
                brain.destination_reason = "investigate";
                let d = Vec3::new(
                    (st.position.x - pos.x) as f32,
                    0.0,
                    (st.position.z - pos.z) as f32,
                );
                out.look = Some(d.normalize_or(fwd));
                if d.length() > 2.0 {
                    follow(pos, st.position, JOG, nav, now, w, s, &mut out);
                }
            }
        }
        NpcAction::Search => {
            if let Some(k) = known {
                let guess = k.predicted(now, skills.logic);
                if brain.destination_reason != "search" || brain.destination.is_none() {
                    brain.destination = Some(guess);
                    brain.destination_reason = "search";
                }
                if let Some(dest) = brain.destination
                    && follow(pos, dest, JOG, nav, now, w, s, &mut out)
                {
                    // Sweep nearby.
                    let a = brain.random() * TAU;
                    let r = 3.0 + 5.0 * brain.random();
                    brain.destination =
                        Some(guess + DVec3::new((a.cos() * r) as f64, 0.0, (a.sin() * r) as f64));
                }
            }
        }
        NpcAction::Engage
            if weapon.style == WeaponStyle::Melee
                && known.is_some_and(|k| !k.visible)
                && brain
                    .push_order
                    .is_some_and(|o| !matches!(o, besiege::Order::Hold { .. }))
                && known.is_some_and(|k| brain.push_order.is_some_and(|o| o.foe() == k.entity)) =>
        {
            // Its squad's plan against a foe behind cover (`besiege`): round the edge it was
            // sent to, then at the foe; or out of its sight until the go; or back to the
            // archers.
            let k = known.expect("known foe");
            let to_foe = (k.last_position - pos).as_vec3();
            let look = Vec3::new(to_foe.x, 0.0, to_foe.z).normalize_or(Vec3::NEG_Z);
            match brain.push_order {
                Some(besiege::Order::Flush { goal, .. }) => {
                    let flat = |a: DVec3, b: DVec3| DVec2::new(a.x - b.x, a.z - b.z).length();
                    if brain.destination_reason != "flush" {
                        brain.destination = Some(goal);
                        brain.destination_reason = "flush";
                    }
                    let dest = brain.destination.unwrap_or(goal);
                    if follow(pos, dest, 1.0, nav, now, w, s, &mut out)
                        || flat(pos, dest) < FLUSH_THERE
                    {
                        // Round the edge: at it.
                        brain.destination = Some(k.last_position);
                    }
                }
                Some(
                    besiege::Order::FallBack { to, .. } | besiege::Order::Guard { at: to, .. },
                ) => {
                    brain.destination_reason = brain.role;
                    if follow(pos, to, JOG, nav, now, w, s, &mut out) {
                        out.direction = Vec3::ZERO;
                    }
                    out.look = Some(look);
                }
                _ => {
                    // Waiting for the go, where it stands.
                    brain.destination_reason = "wait";
                    out.direction = Vec3::ZERO;
                    out.look = Some(look);
                }
            }
        }
        NpcAction::Engage if weapon.style == WeaponStyle::Melee => {
            // Screening a kneeling mate (the squad's medic most of all): it stands between it
            // and the enemy, and takes on only one that comes close to it.
            let screen = brain
                .guard
                .filter(|_| brain.role == "screen")
                .and_then(|g| {
                    let p = target_pos?;
                    let from = DVec2::new(p.x - g.x, p.z - g.z);
                    (from.length() > SCREEN_ENGAGE).then(|| {
                        let d = from.normalize_or_zero() * SCREEN_GAP;
                        DVec3::new(g.x + d.x, g.y, g.z + d.y)
                    })
                });
            if let Some(spot) = screen {
                if follow(pos, spot, 1.0, nav, now, w, s, &mut out) {
                    out.direction = Vec3::ZERO;
                }
                if let Some((d, _)) = to_target {
                    out.look = Some(d);
                }
            } else if let (Some(p), Some(k), Some((dir, dist))) = (perceived, known, to_target) {
                melee(
                    me, pos, fwd, dir, dist, &p, k, skills, weapon, motor, clock, world_now, ready,
                    brain, combat, &mut out, w,
                );
            } else if let Some(k) = known {
                follow(pos, k.last_position, 1.0, nav, now, w, s, &mut out);
            }
        }
        NpcAction::UseExplosive => {
            if let Some((e, at)) = explosive_target {
                let aim = at + DVec3::Y * 0.5;
                out.look = Some(
                    Vec3::new((at.x - pos.x) as f32, 0.0, (at.z - pos.z) as f32).normalize_or(fwd),
                );
                if ready {
                    begin_attack(
                        me,
                        combat,
                        weapon,
                        skills,
                        clock,
                        Some(e),
                        aim,
                        false,
                        false,
                        false,
                        &mut w.attacks,
                        &mut w.triggers,
                    );
                    brain.explosive = None;
                    brain.next_think = now;
                }
            }
        }
        NpcAction::Revive => {
            let ally = brain
                .revive
                .and_then(|a| s.fallen.iter().find(|f| f.e == a).copied());
            match (ally, brain.destination) {
                (Some(f), Some(_)) if !revives.renew(f.e, me, world_now) => {
                    // A better placed mate took it over.
                    stop_revive(me, now, skills, brain, combat, revives, false);
                    brain.switch(NpcAction::Idle, now);
                    brain.next_think = now;
                }
                (Some(f), Some(spot)) => {
                    let chest = f.chest();
                    let to_chest =
                        Vec3::new((chest.x - pos.x) as f32, 0.0, (chest.z - pos.z) as f32);
                    let gap = DVec2::new(spot.x - pos.x, spot.z - pos.z).length();
                    // (Not from a floor above or below it.)
                    let level = (spot.y - pos.y).abs() < 1.2;
                    // Kneeling already: it stays down (it doesn't shuffle after the spot)
                    // unless pushed off it; then it gets up and goes back (getting down again
                    // before its hands go back on).
                    let arrived = if brain.revive_kneel > 0.0 && gap < REVIVE_STAY && level {
                        nav.clear();
                        brain.revive_closest = 0.0;
                        brain.revive_stalled = 0.0;
                        true
                    } else {
                        brain.revive_kneel = 0.0;
                        if gap > 2.5 {
                            // Running to it, facing the way it goes.
                            out.look = None;
                        }
                        // Getting there along its path (round a wall, or down a ramp and back
                        // up, is getting there too): one whose way stops getting shorter is
                        // stuck. A longer way found counts from where it is.
                        let left = way_left(pos, spot, nav);
                        if left + 0.3 < brain.revive_closest {
                            brain.revive_closest = left;
                            brain.revive_stalled = 0.0;
                        } else {
                            if left > brain.revive_closest + 1.0 {
                                brain.revive_closest = left;
                            }
                            brain.revive_stalled += clock.dt;
                            stuck = brain.revive_stalled > 2.5;
                        }
                        // It kneels where it gets to (the body kneels over to the spot);
                        // close enough counts when it gets no closer (someone stands there).
                        // A body the animation module poses kneels where it stands (its
                        // hands reach no farther), so it walks right up to the spot.
                        let near = if combat.anim_strikes { 0.25 } else { 1.0 };
                        let arrived = follow(pos, spot, near, nav, now, w, s, &mut out)
                            || (gap < REVIVE_ARRIVE && level && brain.revive_stalled > 0.4);
                        // Every second counts: it sprints unless nearly there.
                        out.sprint = gap > 3.5;
                        arrived
                    };
                    if arrived {
                        out.direction = Vec3::ZERO;
                        out.sprint = false;
                        out.crouch = true;
                        out.look = Some(to_chest.normalize_or(fwd));
                        // Down on its knees, the hands on the chest; the revive counts from
                        // then.
                        brain.revive_kneel += clock.dt;
                        brain.revive_progress +=
                            (brain.revive_kneel - NpcBrain::REVIVE_KNEEL_SECS).clamp(0.0, clock.dt);
                    } else if gap < 2.5 {
                        out.look = Some(to_chest.normalize_or(fwd));
                    }
                }
                _ => brain.next_think = now,
            }
        }
        NpcAction::Flee => {
            if let Some(dest) = brain.destination {
                if follow(pos, dest, 1.0, nav, now, w, s, &mut out) {
                    brain.destination = None;
                    brain.next_think = now;
                }
                // Flat out, looking where it runs.
                out.sprint = true;
                out.look = None;
            } else {
                brain.next_think = now;
            }
        }
        NpcAction::Besiege => match (
            brain.siege.filter(|s| brain.target == Some(s.target)),
            known,
        ) {
            (Some(mut siege), Some(k)) => {
                let hold = siege.tactic == Tactic::CoverAndHold;
                let mut arrived = true;
                if let Some(dest) = brain.destination {
                    let urgency = if hold { 1.0 } else { JOG };
                    arrived = follow(pos, dest, urgency, nav, now, w, s, &mut out);
                }
                let there = arrived
                    || brain
                        .destination
                        .is_some_and(|d| DVec2::new(d.x - pos.x, d.z - pos.z).length() < 1.5);
                // Closing in, the shot is from the spot itself (a step short of it, the
                // cover's corner may still be in the way).
                if siege.tactic == Tactic::CloseOnHidden
                    && arrived
                    && !k.visible
                    && let Some(d) = brain.destination
                {
                    let to = Vec3::new((d.x - pos.x) as f32, 0.0, (d.z - pos.z) as f32);
                    if to.length() > 0.15 {
                        out.direction = to.normalize() * WALK;
                    }
                }
                // Not winding a shot up (that returned above): no draw held.
                siege.drawn_since = None;
                if k.visible {
                    // It shows: a shot at it (a draw held on it was loosed above).
                    ranged_fire(
                        me,
                        pos,
                        k,
                        perceived.as_ref(),
                        skills,
                        weapon,
                        clock,
                        ready,
                        brain,
                        combat,
                        w,
                        &s.claims,
                        &mut out,
                    );
                } else {
                    out.look = Some(
                        Vec3::new(
                            (siege.watch.x - pos.x) as f32,
                            0.0,
                            (siege.watch.z - pos.z) as f32,
                        )
                        .normalize_or(fwd),
                    );
                    let shoot = match siege.tactic {
                        Tactic::HarassEdge if now >= siege.next_shot => {
                            let wait = besiege::HARASS_EVERY * (1.0 + 0.5 * brain.random() as f64);
                            siege.next_shot = now + wait;
                            true
                        }
                        Tactic::CoverAndHold => {
                            siege.drawn_since = Some(now);
                            true
                        }
                        _ => false,
                    };
                    if ready && there && shoot {
                        begin_attack(
                            me,
                            combat,
                            weapon,
                            skills,
                            clock,
                            Some(k.entity),
                            siege.watch,
                            false,
                            false,
                            false,
                            &mut w.attacks,
                            &mut w.triggers,
                        );
                    } else if !(ready && there) {
                        // (No shot yet: the edge's timer waits for it.)
                        if siege.tactic == Tactic::HarassEdge && shoot {
                            siege.next_shot = now;
                        }
                        siege.drawn_since = None;
                        if there && brain.low_cover && brain.in_cover {
                            out.crouch = true;
                        }
                    }
                }
                brain.siege = Some(siege);
            }
            _ => brain.next_think = now,
        },
        NpcAction::Obey => match brain.order {
            Some(NpcOrder::Hold { at }) | Some(NpcOrder::MoveTo { at }) => {
                let arrived = follow(pos, at, JOG, nav, now, w, s, &mut out);
                if arrived && matches!(brain.order, Some(NpcOrder::MoveTo { .. })) {
                    brain.order = None;
                }
                if let (Some(k), true) = (known, arrived) {
                    ranged_fire(
                        me,
                        pos,
                        k,
                        perceived.as_ref(),
                        skills,
                        weapon,
                        clock,
                        ready,
                        brain,
                        combat,
                        w,
                        &s.claims,
                        &mut out,
                    );
                }
            }
            Some(NpcOrder::Escort { at, pace }) => {
                let arrived = follow(pos, at, pace.min(1.0), nav, now, w, s, &mut out);
                if !arrived && pace > 1.0 {
                    out.sprint = true;
                }
            }
            Some(NpcOrder::Attack { .. }) | None => {
                brain.action = NpcAction::Engage;
            }
        },
        _ => {
            // Ranged engage, cover, flank, high ground, retreat: go to the chosen spot and shoot
            // when it makes sense.
            let urgency = match brain.action {
                NpcAction::TakeCover | NpcAction::Retreat => 1.0,
                NpcAction::Flank => 0.85,
                _ => JOG,
            };
            let mut arrived = true;
            let bounding = brain.action == NpcAction::Flank
                && brain.role == "flank"
                && brain.flank_goal.is_some();
            if bounding {
                arrived = bound(me, pos, known, now, brain, nav, w, s, &mut out);
            } else if let Some(dest) = brain.destination {
                arrived = follow(pos, dest, urgency, nav, now, w, s, &mut out);
                if !arrived && matches!(brain.action, NpcAction::TakeCover | NpcAction::Retreat) {
                    out.sprint = combat.suppression > 0.3 || brain.action == NpcAction::Retreat;
                }
            }
            if arrived && brain.low_cover && brain.in_cover {
                out.crouch = true;
            }
            if weapon.style == WeaponStyle::Melee {
                // Melee fighters taking cover from shooters close in when the shooter reloads.
                if let (Some(p), Some(k), Some((dir, dist))) = (perceived, known, to_target)
                    && (arrived || dist < 4.0)
                    && brain.action != NpcAction::Retreat
                {
                    melee(
                        me, pos, fwd, dir, dist, &p, k, skills, weapon, motor, clock, world_now,
                        ready, brain, combat, &mut out, w,
                    );
                }
            } else if let (true, Some((dir, dist))) = (
                weapon.spell && known.is_some_and(|k| k.visible),
                to_target.filter(|&(_, d)| d < BACK_OFF_M),
            ) {
                // A caster doesn't brawl: a foe this close, it backs away from (to its range,
                // on its own side of the foe, not round past it), facing it, and casts only
                // once it has room.
                if brain.destination_reason != "back off" || now >= brain.next_position {
                    let back = (-dir * (weapon.ideal_range() - dist).max(2.0)).as_dvec3();
                    let mut ctx = w.nav.ctx(&w.world, &w.ground, &w.water);
                    let spot = pos + back;
                    brain.destination = Some(ctx.nearest_walkable(spot, 2.0).unwrap_or(spot));
                    brain.destination_reason = "back off";
                    brain.next_position = now + 1.0;
                }
                if let Some(dest) = brain.destination {
                    follow(pos, dest, 1.0, nav, now, w, s, &mut out);
                }
                out.sprint = false;
                out.look = Some(dir);
                out.crouch = false;
            } else if let Some(k) = known {
                // Flankers keep quiet until they're in position (if they're smart).
                let quiet = brain.action == NpcAction::Flank && !arrived && skills.logic > 0.6;
                let on_the_move = !arrived && skills.accuracy < 0.7;
                // An enemy caught reloading or spent is worth a shot on the run.
                let opening = k.visible && k.opening(now, skills.reaction_time).is_some();
                if !quiet && (!on_the_move || opening) {
                    ranged_fire(
                        me,
                        pos,
                        k,
                        perceived.as_ref(),
                        skills,
                        weapon,
                        clock,
                        ready,
                        brain,
                        combat,
                        w,
                        &s.claims,
                        &mut out,
                    );
                }
            }
        }
    }

    if stuck {
        // It can't get to the spot (something in the way): it gives up for now.
        stop_revive(me, now, skills, brain, combat, revives, true);
        brain.switch(NpcAction::Idle, now);
        brain.next_think = now;
    }
    // Keep a little distance from allies (don't stack); one kneeling over a mate stays put.
    let kneeling = brain.action == NpcAction::Revive && brain.revive_kneel > 0.0;
    let mut push = Vec3::ZERO;
    for c in &s.claims {
        if c.e == me {
            continue;
        }
        let d = Vec3::new((pos.x - c.pos.x) as f32, 0.0, (pos.z - c.pos.z) as f32);
        let len = d.length();
        if len < 1.1 && len > 1e-4 {
            push += d / len * (1.1 - len);
        }
    }
    if push != Vec3::ZERO && out.dash_to.is_none() && !kneeling {
        out.direction = (out.direction + push).clamp_length_max(1.0);
    }
    if now < brain.revive_rise_until {
        // Getting up off its knees: it moves once it is up.
        out.direction = Vec3::ZERO;
        out.sprint = false;
        out.crouch = false;
        out.dash_to = None;
    }
    *intent = out;
}

/// Follow a path to `dest` at `speed` (fraction of run speed). Returns true on arrival.
#[allow(clippy::too_many_arguments)]
fn follow(
    pos: DVec3,
    dest: DVec3,
    speed: f32,
    nav: &mut NavAgent,
    now: f64,
    w: &mut BrainWorld,
    s: &mut Scratch,
    out: &mut MoveIntent,
) -> bool {
    let flat = DVec2::new(dest.x - pos.x, dest.z - pos.z).length();
    if flat < 0.6 && (dest.y - pos.y).abs() < 1.2 {
        nav.clear();
        return true;
    }
    let stale = nav.goal.is_none_or(|g| g.distance(dest) > 1.0)
        || (nav.path.is_empty() && flat > 0.8)
        || (nav.status == Some(PathStatus::Partial) && now - nav.planned_at > 1.5);
    let me = s.me;
    let waiting = me.is_some_and(|e| s.paths.waiting.contains(&e));
    if stale && !waiting && s.replans < 8 {
        s.replans += 1;
        let beside = me.is_some() && paths_beside(w);
        let mut ctx = w
            .nav
            .ctx(&w.world, &w.ground, &w.water)
            .worn(w.wear.as_deref())
            .linked_on_foot(w.links.as_deref());
        let heat = &w.heat.grid;
        nav.goal = Some(dest);
        nav.planned_at = now;
        let plan = {
            let _span = tracing::info_span!("find path: window").entered();
            ctx.plan_path(
                pos,
                dest,
                &mut |p| heat_cost(heat, p),
                &mut s.paths.out,
                usize::MAX,
            )
        };
        let status = match plan {
            PathPlan::Done(status) => {
                std::mem::swap(&mut nav.path, &mut s.paths.out);
                Some(status)
            }
            PathPlan::Search(search) => {
                let heat = heat_over(heat, search.bounds());
                if let (true, Some(e)) = (beside, me) {
                    // Answered next step; until then it keeps the path it has.
                    s.paths.asked.push(PathAsk {
                        e,
                        dest,
                        search,
                        heat,
                    });
                    s.paths.waiting.push(e);
                    None
                } else {
                    let _span = tracing::info_span!("find path").entered();
                    let wear = w.wear.as_deref().map(|g| &*g.0);
                    Some(search.run(&mut |p| heat_cost(&heat, p), wear, &mut nav.path))
                }
            }
        };
        if let Some(status) = status {
            nav.status = Some(status);
            if status == PathStatus::Failed {
                nav.path.clear();
                nav.path.push(dest);
            }
        }
    }
    if let Some(wp) = nav.next_waypoint(pos, 0.45) {
        let d = Vec3::new((wp.x - pos.x) as f32, 0.0, (wp.z - pos.z) as f32);
        let len = d.length();
        if len > 1e-3 {
            // Slow down for the last meter.
            let last = nav.path.len() <= 1;
            let scale = if last { (len / 1.0).min(1.0) } else { 1.0 };
            out.direction = d / len * speed * scale.max(0.35);
            if out.look.is_none() {
                out.look = Some(d / len);
            }
        }
    }
    false
}

/// Pick where on the foe the strike just begun aims (`aim.rs`).
fn aim_at(
    p: &Snapshot,
    skills: &NpcSkills,
    from: DVec3,
    heavy: bool,
    moving: bool,
    brain: &mut NpcBrain,
    combat: &mut NpcCombat,
) {
    let a = crate::aim::AimInput {
        from,
        heavy,
        moving,
        last: combat.zone,
        roll: brain.random(),
    };
    combat.zone = Some(crate::aim::pick_zone(p, skills, a));
}

/// A pair's flanker goes round its foe this far out past its own spacing (m), this much of a
/// turn round the foe at a time (rad).
const PAIR_WIDE: f32 = 0.8;
const PAIR_STEP: f32 = 0.9;
/// Once in, how long either of a pair keeps going in (s).
const PAIR_COMMIT: f64 = 0.8;
/// How often a pin on Extreme baits with a feint (s), and how long it has to step in and make
/// it.
const BAIT_EVERY: f64 = 2.5;
const BAIT_SECS: f64 = 1.0;

/// Melee: keep the right distance, circle, take turns, strike at openings, punish mistakes.
#[allow(clippy::too_many_arguments)]
fn melee(
    me: Entity,
    pos: DVec3,
    fwd: Vec3,
    dir: Vec3,
    dist: f32,
    p: &Snapshot,
    k: &Known,
    skills: &NpcSkills,
    weapon: &NpcWeapon,
    motor: &NpcMotor,
    clock: &NpcClock,
    world_now: f64,
    ready: bool,
    brain: &mut NpcBrain,
    combat: &mut NpcCombat,
    out: &mut MoveIntent,
    w: &mut BrainWorld,
) {
    let now = clock.now;
    out.look = Some(dir);
    let reach = weapon.reach;
    let space = reach.max(2.0) + 0.7;
    let max_attackers = if skills.teamwork >= 0.3 {
        // As many at a time as the tier lets swing at one foe.
        if w.difficulty.is_some() {
            crate::difficulty::Tokens::for_tier(brain.tier).melee
        } else {
            w.squad.max_melee_attackers
        }
    } else {
        16
    };
    let has_turn = ready
        && w.tokens
            .request(k.entity, me, world_now, max_attackers, w.squad.token_secs);
    // An opening it has seen (as late as its reactions let it: a short one is over before a
    // slow fighter knows it was there). A long one (a reload, stamina spent) is worth running
    // in for.
    let seen = k.opening(now, skills.reaction_time);
    let opening = seen.is_some();
    let long = matches!(seen, Some(Opening::Reloading | Opening::Spent));
    if has_turn && now >= brain.next_commit_roll {
        brain.next_commit_roll = now + 0.5;
        if brain.random() < 0.25 + 0.6 * skills.aggression {
            brain.committed_until = now + 1.6;
        }
    }
    // Punish openings at once (as fast as reactions allow: `p` is already reaction-delayed).
    if ready && opening && (dist < reach + motor.dash_distance + 0.5 || (long && dist < 12.0)) {
        brain.committed_until = now + 1.0;
    }
    let mut committed = has_turn && now < brain.committed_until;
    // One of a pair on this foe (`pair`, Very hard and up). Whichever of the two the foe faces
    // more holds it; the other cuts in from where it isn't looking. (So the roles swap as it
    // turns: it can only face one of them.)
    let pair = brain.pair.filter(|r| r.foe() == k.entity);
    let front = {
        let v = (pos - p.position).as_vec3();
        p.forward.dot(Vec3::new(v.x, 0.0, v.z).normalize_or_zero())
    };
    let mut cutting = false;
    if let Some(role) = pair {
        let (foe, mate) = (role.foe(), role.mate());
        w.beats.front.insert(me, (world_now, front, ready));
        let mate_note = w
            .beats
            .front
            .get(&mate)
            .filter(|f| world_now - f.0 < pair::FRESH_SECS)
            .copied();
        let mate_front = mate_note.map(|f| f.1);
        let holds = mate_front.map_or(matches!(role, PairRole::Pin { .. }), |m| front >= m);
        let latch = |brain: &mut NpcBrain, committed: &mut bool| {
            if has_turn {
                brain.committed_until = brain.committed_until.max(now + PAIR_COMMIT);
                *committed = true;
            }
        };
        if holds {
            // In its face: it keeps the foe busy, just out of its reach. On Extreme, with its mate
            // placed to cut in, it steps in with a feint to draw the foe's guard (the feint's
            // beat is its mate's cue).
            brain.destination_reason = "pin";
            let bait = Tactic::Bait.allowed(brain.tier, skills);
            let mate_placed = mate_note.is_some_and(|m| m.1 < pair::CUT_FRONT + 0.3 && m.2);
            if bait && mate_placed && has_turn && !opening && now >= brain.next_bait {
                brain.next_bait = now + BAIT_EVERY;
                brain.bait_until = now + BAIT_SECS;
            }
            if now < brain.bait_until {
                brain.destination_reason = "bait";
                committed |= has_turn;
            } else if mate_front.is_some_and(|m| m < pair::CUT_FRONT) && !opening {
                // (Its mate is going in: it doesn't crowd the foe's face with a second cut.)
                committed = false;
            }
        } else {
            cutting = true;
            let beat = w
                .beats
                .at
                .get(&foe)
                .is_some_and(|&at| at >= world_now && at - world_now < pair::BEAT_SECS);
            if front < pair::CUT_FRONT || (beat && front < 0.0) || (p.attacking && front < 0.3) {
                // Behind it, its mate's cut is coming, or it is swinging at its mate: in, and on
                // in as the foe turns.
                latch(brain, &mut committed);
                if !committed && !(ready && opening) {
                    // Waiting its turn: it keeps to the foe's back as it turns.
                    let spot = p.position - (p.forward * (reach + 0.6)).as_dvec3();
                    let v = (spot - pos).as_vec3();
                    brain.destination_reason = "behind";
                    out.direction = Vec3::new(v.x, 0.0, v.z).clamp_length_max(1.0) * 0.8;
                    return;
                }
            } else if !committed && !(ready && opening) {
                // Round it, wider than its mate (so the foe keeps its eyes on that one), the short
                // way to its back.
                let side = Vec3::new(-dir.x, 0.0, -dir.z).normalize_or(Vec3::Z);
                let back = -p.forward;
                let turn = if side.x * back.z - side.z * back.x >= 0.0 {
                    PAIR_STEP
                } else {
                    -PAIR_STEP
                };
                let mut ctx = w.nav.ctx(&w.world, &w.ground, &w.water);
                let way = |a: f32| {
                    let (s, c) = a.sin_cos();
                    let round = Vec3::new(side.x * c - side.z * s, 0.0, side.x * s + side.z * c);
                    let spot = p.position + (round * (space + PAIR_WIDE)).as_dvec3();
                    let v = (spot - pos).as_vec3();
                    Vec3::new(v.x, 0.0, v.z)
                };
                let mut go = way(turn);
                if !ctx.walkable(pos + (go.normalize_or_zero() * 1.0).as_dvec3()) {
                    go = way(-turn);
                }
                brain.destination_reason = "behind";
                out.direction = go.normalize_or_zero();
                out.sprint = go.length() > 4.0;
                return;
            }
        }
    }
    // Elites and masters fight on the counter: never swing into an attack they can parry.
    // They let it come, parry or slip it, and punish the opening it leaves. (Not one behind
    // a foe swinging at its mate.)
    let counter = p.attacking
        && !opening
        && !cutting
        && weapon.can_block
        && !combat.lame
        && skills.logic * skills.defense > COUNTER_FIGHTER;
    if (committed && !counter) || (ready && opening) {
        if dist > reach + 0.15 {
            let gap = dist - reach * 0.7;
            // (Into an opening, from any way out: the window is short.)
            if (opening || skills.agility >= 1.1)
                && now >= brain.bait_until
                && skills.agility >= 1.0
                && !combat.lame
                && (dist > reach + 0.8 || opening)
                && gap < motor.dash_distance
            {
                // Blink in and strike.
                out.dash_to = Some(pos + (dir * gap).as_dvec3());
                if opening {
                    combat.stats.punishes += 1;
                }
                begin_attack(
                    me,
                    combat,
                    weapon,
                    skills,
                    clock,
                    Some(k.entity),
                    p.position,
                    false,
                    false,
                    true,
                    &mut w.attacks,
                    &mut w.triggers,
                );
                aim_at(p, skills, pos, false, true, brain, combat);
                brain.committed_until = 0.0;
            } else {
                out.direction = dir;
                out.sprint = dist > if long { 3.0 } else { 5.0 };
            }
        } else {
            let model = w.models.get(k.entity);
            let learned = skills.learning * model.confidence();
            let blocks_a_lot = model.block_rate * learned;
            let baiting = now < brain.bait_until;
            let heavy = !baiting && p.blocking && brain.random() < 0.25 + 0.6 * blocks_a_lot;
            // (On Easy it walks straight in and swings: no feints.)
            let feint = baiting
                || !heavy
                    && !opening
                    && brain.tier > DifficultyTier::Easy
                    && skills.logic > 0.45
                    && brain.random() < 0.08 + 0.55 * blocks_a_lot;
            if opening {
                combat.stats.punishes += 1;
            }
            begin_attack(
                me,
                combat,
                weapon,
                skills,
                clock,
                Some(k.entity),
                p.position,
                heavy,
                feint,
                false,
                &mut w.attacks,
                &mut w.triggers,
            );
            aim_at(p, skills, pos, heavy, false, brain, combat);
            brain.committed_until = 0.0;
            brain.bait_until = 0.0;
        }
        // (A pin's swing, for its mate to time its own by.)
        if let (Some(PairRole::Pin { foe, .. }), AttackPhase::Windup { hit_at, .. }) =
            (pair, combat.phase)
        {
            let rate = clock.rate.max(1e-3) as f64;
            w.beats.at.insert(foe, world_now + (hit_at - now) / rate);
        }
        return;
    }
    // Spacing: hover just outside the enemy's reach, circling; wait farther out without a turn.
    let others = w.tokens.holders(k.entity, world_now);
    let desired = space + if !has_turn && others > 0 { 1.4 } else { 0.0 };
    let mut radial = ((dist - desired) * 0.9).clamp(-1.0, 1.0);
    if p.attacking && dist < space + 0.3 && brain.random() < 0.4 + 0.5 * skills.logic {
        radial = -1.0; // step out of the swing
    }
    if now >= brain.next_strafe_flip {
        brain.next_strafe_flip = now + 1.2 + 2.5 * brain.random() as f64;
        brain.strafe = -brain.strafe;
        if skills.logic > 0.5 && brain.random() < skills.logic {
            // Circle toward the enemy's back.
            let tangent = Vec3::new(-dir.z, 0.0, dir.x);
            let from_target = -dir;
            let behind = |s: f32| {
                let v = (from_target + tangent * s * 0.3).normalize_or_zero();
                (1.0 - p.forward.dot(v)) * 0.5
            };
            brain.strafe = if behind(1.0) > behind(-1.0) {
                1.0
            } else {
                -1.0
            };
        }
    }
    // (On Easy it doesn't circle.)
    let circle = if brain.tier == DifficultyTier::Easy {
        0.0
    } else {
        brain.strafe
    };
    let tangent = Vec3::new(-dir.z, 0.0, dir.x) * circle;
    let mut move_dir = dir * radial + tangent * 0.55;
    // Don't circle into walls.
    let ahead = pos + (move_dir.normalize_or_zero() * 1.0).as_dvec3();
    let mut ctx = w.nav.ctx(&w.world, &w.ground, &w.water);
    if !ctx.walkable(ahead) {
        brain.strafe = -brain.strafe;
        move_dir = dir * radial - tangent * 0.55;
    }
    out.direction = move_dir.clamp_length_max(1.0) * 0.6;
    let _ = fwd;
}

/// A caster steps back from a foe closer than this rather than cast at it, meters.
pub const BACK_OFF_M: f32 = 4.0;

/// How close to its line of fire a fighter lets a mate reviving someone be (m).
const REVIVER_CLEARANCE: f64 = 1.2;

/// Shoot at the enemy when there's a shot (or suppress its last position for the squad).
#[allow(clippy::too_many_arguments)]
fn ranged_fire(
    me: Entity,
    pos: DVec3,
    k: &Known,
    perceived: Option<&Snapshot>,
    skills: &NpcSkills,
    weapon: &NpcWeapon,
    clock: &NpcClock,
    ready: bool,
    brain: &mut NpcBrain,
    combat: &mut NpcCombat,
    w: &mut BrainWorld,
    claims: &[Claim],
    out: &mut MoveIntent,
) {
    if !ready || weapon.style != WeaponStyle::Ranged {
        return;
    }
    let now = clock.now;
    let dist = k.last_position.distance(pos) as f32;
    if dist > weapon.range * 1.3 {
        return;
    }
    let aim = if k.visible {
        shot_at(me, pos, k, perceived, skills, weapon, None, w)
    } else if now - k.last_seen < suppress_secs(brain) {
        // Pin it behind its cover.
        k.last_position + DVec3::Y * 1.0
    } else {
        return;
    };
    // It doesn't fire past a mate reviving someone (if it has any teamwork): a stray shot
    // would make it let go.
    if skills.teamwork >= 0.3 {
        let muzzle = pos + DVec3::Y * 1.4;
        let mine = claims.iter().find(|c| c.e == me).map(|c| c.faction);
        let in_line = claims.iter().any(|c| {
            c.reviving
                && c.e != me
                && Some(c.faction) == mine
                && segment_distance(c.pos + DVec3::Y * 0.8, muzzle, aim) < REVIVER_CLEARANCE
        });
        if in_line {
            return;
        }
    }
    // No more than the tier's shooters loose at one foe at a time (those with the teamwork to
    // wait their turn).
    if skills.teamwork >= 0.3 && w.difficulty.is_some() {
        let max = crate::difficulty::Tokens::for_tier(brain.tier).shooters;
        let world_now = w.time.elapsed_secs_f64();
        if !w
            .shots
            .0
            .request(k.entity, me, world_now, max, SHOT_TOKEN_SECS)
        {
            return;
        }
    }
    if k.visible && k.opening(now, skills.reaction_time).is_some() {
        combat.stats.punishes += 1;
    }
    let d =
        Vec3::new((aim.x - pos.x) as f32, 0.0, (aim.z - pos.z) as f32).normalize_or(Vec3::NEG_Z);
    out.look = Some(d);
    out.crouch = false;
    begin_attack(
        me,
        combat,
        weapon,
        skills,
        clock,
        Some(k.entity),
        aim,
        false,
        false,
        false,
        &mut w.attacks,
        &mut w.triggers,
    );
}

/// Where a shot at a foe in sight goes: its chest (led when it moves, by smart shooters; its
/// middle when it crouches), or its head when that is all that shows over its cover.
#[allow(clippy::too_many_arguments)]
fn shot_at(
    me: Entity,
    pos: DVec3,
    k: &Known,
    perceived: Option<&Snapshot>,
    skills: &NpcSkills,
    weapon: &NpcWeapon,
    lead_secs: Option<f32>,
    w: &BrainWorld,
) -> DVec3 {
    let dist = k.last_position.distance(pos) as f32;
    let (at, vel) = perceived
        .map(|p| (p.position, p.velocity))
        .unwrap_or((k.last_position, k.last_velocity));
    // Led by its flight and the draw, or as given (a held draw).
    let flight = lead_secs.unwrap_or(dist / weapon.projectile_speed.max(1.0) + weapon.windup);
    let lead = (vel * flight * skills.logic).as_dvec3();
    // (Lower on one crouching.)
    let height = w.seen.get(k.entity).map_or(1.7, |p| p.height as f64);
    let chest = at + DVec3::Y * (0.68 * height).min(1.15) + lead;
    let head = at + DVec3::Y * (height * 0.88) + lead;
    if head.y <= chest.y + 0.1 {
        return chest;
    }
    let sight = Sight {
        world: &w.world,
        physics: physics_backend(&w.backend, &w.physics),
        ground: &w.ground,
        obscurance: None,
    };
    let muzzle = pos + DVec3::Y * 1.45;
    let ignore = [me, k.entity];
    if !sight.clear(muzzle, chest, &ignore) && sight.clear(muzzle, head, &ignore) {
        head
    } else {
        chest
    }
}

/// A draw held on where a foe behind cover will show (`besiege`, [`Tactic::CoverAndHold`]):
/// kept at full draw while it stays hidden; loosed [`besiege::LOOSE_SECS`] after it is seen
/// to show (its reaction time on); lobbed over the cover after [`besiege::LOB_AFTER`] without
/// a show, by an archer good enough; lowered after [`besiege::HOLD_MAX`].
#[allow(clippy::too_many_arguments)]
fn hold_draw(
    me: Entity,
    pos: DVec3,
    known: Option<&Known>,
    skills: &NpcSkills,
    weapon: &NpcWeapon,
    (clock, world_now, faction): (&NpcClock, f64, Faction),
    brain: &mut NpcBrain,
    combat: &mut NpcCombat,
    w: &mut BrainWorld,
) {
    let now = clock.now;
    let Some(mut siege) = brain.siege else {
        return;
    };
    let AttackPhase::Windup {
        target,
        mut hit_at,
        heavy,
        feint,
        mut aim,
    } = combat.phase
    else {
        return;
    };
    if siege.tactic != Tactic::CoverAndHold || combat.lob.is_some() {
        return;
    }
    let Some(since) = siege.drawn_since else {
        // A shot it started at the foe in sight: it flies as it was aimed.
        return;
    };
    let k = known.filter(|k| k.entity == siege.target);
    let shown =
        k.filter(|k| besiege::shown_for(k, now).is_some_and(|s| s >= skills.reaction_time as f64));
    let volley = Tactic::Volley.allowed(brain.tier, skills);
    let order = brain.push_order.filter(|o| o.foe() == siege.target);
    let soften = matches!(order, Some(besiege::Order::Hold { soften: true, .. }));
    let flushing = matches!(order, Some(besiege::Order::Hold { flushing: true, .. }));
    let full = since + crate::combat::ranged_windup(weapon, skills) as f64;
    // A mate's volley at it: loosed with it, at where it showed to that mate.
    let joining = volley
        .then(|| w.volleys.joining(siege.target, faction, world_now))
        .flatten()
        .filter(|_| shown.is_none());
    if let Some(k) = shown {
        let perceived = k.perceived(now, skills.reaction_time);
        // (Loosed in a moment from full draw: led only by what its reactions lag.)
        let lag = skills.reaction_time + besiege::LOOSE_SECS as f32;
        aim = shot_at(me, pos, k, perceived, skills, weapon, Some(lag), w);
        hit_at = full.max(now + besiege::LOOSE_SECS);
        siege.drawn_since = None;
        if volley
            && w.volleys
                .joining(siege.target, faction, world_now)
                .is_none()
        {
            // "Loose!": the others holding on it loose with this one.
            w.volleys
                .called
                .insert(siege.target, (world_now, faction, aim));
        }
    } else if let Some((at, when)) = joining {
        aim = at;
        hit_at = full.max(now + (when - world_now).max(0.0) + besiege::LOOSE_SECS);
        siege.drawn_since = None;
    } else if now - since > besiege::HOLD_MAX {
        // Arms tired: it lowers, and draws again in a moment.
        combat.phase = AttackPhase::Ready;
        combat.ready_at = now + 0.6;
        siege.drawn_since = None;
        brain.siege = Some(siege);
        return;
    } else if siege.lobs
        && !flushing
        && ((now - since > besiege::LOB_AFTER && now >= siege.next_lob)
            || (soften && now >= full && now >= siege.next_lob - 0.5 * besiege::LOB_EVERY))
    {
        siege.next_lob = now + besiege::LOB_EVERY;
        // Onto the hiding spot, as near as its skill puts it.
        let a = brain.random() * TAU;
        let r = 0.15 + 1.2 * (1.0 - skills.accuracy.clamp(0.0, 1.0)) * brain.random().sqrt();
        let land = siege.at + DVec3::new((a.cos() * r) as f64, 0.9, (a.sin() * r) as f64);
        let eye = pos + DVec3::Y * 1.45;
        let over = siege.top.unwrap_or(siege.at.y + 2.0);
        let sight = Sight {
            world: &w.world,
            physics: physics_backend(&w.backend, &w.physics),
            ground: &w.ground,
            obscurance: None,
        };
        let ignore = [me, siege.target];
        if let Some(v) = crate::lob::aim(
            eye,
            land,
            over,
            weapon.projectile_speed,
            crate::lob::arc_clear(&sight, &ignore),
        ) {
            combat.lob = Some(v);
            aim = eye + v.normalize() * 20.0;
            hit_at = now;
            siege.drawn_since = None;
        } else {
            hit_at = hit_at.max(now + besiege::HOLD_SLACK);
        }
    } else {
        hit_at = hit_at.max(now + besiege::HOLD_SLACK);
    }
    combat.phase = AttackPhase::Windup {
        target,
        hit_at,
        heavy,
        feint,
        aim,
    };
    brain.siege = Some(siege);
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_world::Grid2;

    #[test]
    fn heat_over_a_window_samples_as_the_whole_field() {
        let mut heat = Grid2::centered(DVec2::new(3.0, -2.0), 64.0, 1.0, 0.0f32);
        for (i, v) in heat.data.iter_mut().enumerate() {
            *v = ((i * 7919) % 400) as f32;
        }
        // Windows inside the field, over its edge and past it.
        for (min, max) in [
            (DVec2::new(-10.3, -7.9), DVec2::new(12.6, 9.1)),
            (DVec2::new(20.0, -40.0), DVec2::new(45.5, -20.0)),
            (DVec2::new(-100.0, -100.0), DVec2::new(-80.0, -70.0)),
        ] {
            let part = heat_over(&heat, (min, max));
            for k in 0..997 {
                let t = DVec2::new((k * 37 % 101) as f64 / 100.0, (k * 61 % 103) as f64 / 102.0);
                let p = min + (max - min) * t;
                let p = DVec3::new(p.x, 0.3, p.y);
                assert_eq!(
                    heat.sample(p).to_bits(),
                    part.sample(p).to_bits(),
                    "at {p} in {min} .. {max}"
                );
            }
        }
    }
}
