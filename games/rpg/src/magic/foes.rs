//! Those who cast back (magic round 21, engine-design/magic/round-21-plan.md).
//!
//! A foe that casts is NPC AI's body and brain: it keeps its range, strafes, guards and
//! staggers as their archers do. This file is the bridge that makes its attack a spell:
//!
//! | NPC AI's body | Magic |
//! |---|---|
//! | starts a windup (`AttackPhase::Windup`) | gathers a spell for the same time, the light at its hand growing |
//! | lets go at `hit_at` | the spell leaves the hand |
//! | is staggered or downed in the windup | the cast breaks: a pop at the hand, nothing flies, shaken a moment |
//! | drops the windup itself (to guard, a feint) | the light goes out, its hands free at once |
//! | raises its guard (`Defense::Block`) | a held ward goes up before it, at once |
//!
//! Which spell is `engine_magic::foe::choose`: by rank, by range, by what its target already
//! carries, and never a blast where one of its own would be caught. Its nerve
//! (`engine_magic::foe::nerve`) follows NPC AI's health for it: a hurt hedge caster fizzles
//! more and some of those go off at its own feet. A hit of 12% of its health breaks a cast,
//! as it does the hero's.
//!
//! Harm lands on the rules' numbers: its weapon's `damage` is its plain bolt's harm, which
//! the rules take as the blow the bestiary's damage stands for (`engine_rpg::foes`), so a
//! bolt does the record's hit and a spill half of one.
//!
//! [`spawn_hexer`] (`game.hexer`) puts a robber hexer in the world for a quest, a film or a
//! test.
//!
//! **Callings** (round 26, `engine_magic::foe::Vocation`): the same bridge casts for a
//! necromancer and a stormcaller ([`spawn_mage`], `game.mage`). What they cast is
//! `foe::choose_for`; this file tells it what the foe sees (its dead and the piles that wait
//! to get up, the sky over the fight, whether its foe is soaked), puts the spell where the
//! choice says (a raise on the ground between the two, a blink straight back), and tells a
//! necromancer's dead when their raiser has fallen. And since the rules' melee strikes only
//! people and beasts, [`hero_cuts_the_dead`] lands the hero's swing on magic's own creatures
//! and scatters a pile of bones the blade passes through.
//!
//! **The magus** (round 30, `engine-design/magic/round-30-plan.md`) answers what its foe does,
//! so the bridge does three more things for it:
//!
//! * It **plans ahead**. A great spell is gathered longer than a bolt, and the body's windup
//!   is as long as its weapon says when it begins. So while a magus's hands are free the
//!   bridge looks at its foe every [`PLAN_SECS`] (how long it has stood, how fast it comes,
//!   whether it gathers), asks `foe::choose_for`, and writes that spell's gathering into the
//!   weapon's windup; the windup that begins next casts the planned spell.
//! * A spell put on the ground (`Put::Ground`) is aimed at the foe's body for the first
//!   `foe::GROUND_FOLLOWS` of the gathering, then at the ground it stood on at that moment.
//!   The marks magic draws there (`engine_magic::tells`, on every foe that casts) stop with
//!   it, and whoever walks on is missed.
//! * It **reads a gathering**: a foe seen `foe::READ_SECS` into a spell gets a jolt at once,
//!   outside the body's attacks (`foe::reads`), no more often than `foe::READ_AGAIN_SECS`,
//!   and only where the jolt would land before the spell leaves.
//! * It **blows back a foe that charges it**: one that comes at a run inside a gust's reach,
//!   or stands on its toes, gets the gust at once, outside the body's attacks
//!   (`foe::rushed`), no more often than `foe::GUST_AGAIN_SECS`. Magic tells the player's
//!   mover the throw (`wind::Lofted`); other bodies it throws itself.
//! * It **steps out from under a falling rock**: a meteor of another's whose ring it stands
//!   in is seen for a moment (`foe::dodge_react_secs`), then it lets go of whatever it
//!   gathers and blinks out across the ring's edge (`foe::steps_out`), no more often than
//!   `foe::dodge_again_secs`. A second rock inside that time lands, and so does one thrown
//!   at a magus that is held (rooted, caged, frozen) or staggered.
//!
//! Of several foes at one target only one gathers a great spell at a time (`foe::Turns`).

use engine::prelude::*;
use engine_magic::caster::BREAK_SHARE;
use engine_magic::foe::{
    self, Choice, Falling, FoeCaster, Put, Rank, Sight, TargetState, Turns, Vocation,
};
use engine_magic::sky::{Sky, Soaked};
use engine_magic::summon::Minion;
use engine_magic::tells::ShowsTells;
use engine_magic::undead::{self, Knitter, Pile};
use engine_magic::{
    Afflictions, Aim, BreakCast, CastRequest, CastType, Casting, Living, MagicCaster, SpellChoice,
    SpellDesign,
};
use engine_npc::{
    AttackPhase, Faction, NpcBrain, NpcClock, NpcCombat, NpcSkills, NpcVitals, NpcWeapon,
};
use serde_json::{Value, json};

/// The spell may leave this long after the body's windup ended and still be its release, s
/// (the two clocks tick in different schedules).
pub const RELEASE_SLACK: f64 = 0.08;
/// A ward is not asked for again within this long of the last, s (asking every frame of a
/// guard would only be refused). A hedge caster's ward stands 1.2 s (`Rank::ward_secs`), so
/// it is open for a breath between two wards.
pub const WARD_AGAIN_SECS: f64 = 2.5;
/// A cast refused as the windup began (its hands were held: stunned, frozen, shaken by the
/// last break) is asked for again this often while the windup lasts, s ...
pub const ASK_AGAIN_SECS: f64 = 0.2;
/// ... as long as this much of the windup is left to gather in, s.
pub const LATE_GATHER_SECS: f64 = 0.4;
/// One of its own within this far of its target keeps a blast in its hand, m.
pub const FRIEND_NEAR_M: f64 = 3.0;
/// Magic's sides for foes start here (the hero is side 0).
pub const FOE_SIDE: u32 = 2000;
/// A trained caster blinks out of a crowd no more often than this, s.
pub const BLINK_AGAIN_SECS: f64 = 6.0;
/// A swing that passes this near a pile of bones scatters it, m.
pub const KICK_M: f64 = 1.5;
/// A magus looks at its foe and plans its next spell this often while its hands are free, s.
pub const PLAN_SECS: f64 = 0.2;
/// A foe that has moved less than this since a magus began to watch it stands still, m.
pub const STILL_M: f64 = 0.6;
/// A great spell has landed this long after it left the hand, s (a meteor's fall, a wall's
/// rise): its caster holds the turn until then (`foe::Turns`).
pub const GREAT_LANDS_SECS: f64 = 1.5;
/// A jolt thrown at a gathering that was read is given up as refused when no cast has begun
/// this long after it was asked for, s.
pub const READ_REFUSED_SECS: f64 = 0.5;

/// What a magus has seen of the foe it watches.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Watch {
    target: Entity,
    /// Where it has stood ...
    stood: DVec3,
    /// ... since this time of the magus's clock.
    since: f64,
    /// Where it was when last looked at, and when.
    last: DVec3,
    seen: f64,
    /// How fast it comes at the magus, m/s (smoothed over a few looks).
    closing: f32,
}

/// A foe whose attacks are spells: what the bridge remembers of it between frames.
#[derive(Component, Debug, Clone, PartialEq, Default)]
pub struct Hexer {
    /// The windup it gathers for ends at this time of its own clock.
    gathering: Option<f64>,
    /// The cast was asked for; its time is fitted to the windup once it exists.
    fit: bool,
    /// Its own clock when the cast was last asked for.
    asked_at: f64,
    /// Its own clock when it last raised a ward.
    warded_at: Option<f64>,
    /// Its own clock when it last blinked away.
    blinked_at: Option<f64>,
    /// What a magus casts next and whom at: planned while its hands are free, kept while it
    /// gathers.
    next: Option<(Choice, Entity)>,
    /// The dice its next spell is picked with (thrown once for each cast).
    roll: Option<f32>,
    /// Its own clock when it last planned.
    planned_at: Option<f64>,
    watch: Option<Watch>,
    /// Its own clock when it last threw a gust, when it last raised a wall of fire ...
    gusted_at: Option<f64>,
    walled_at: Option<f64>,
    /// ... and when its last great spell left (or will leave) its hand.
    great_at: Option<f64>,
    /// The spell it gathers is a great one: it holds the turn.
    great: bool,
    /// It has stepped into its mirror images in this fight.
    imaged: bool,
    /// The spell it gathers stops following its target at this time of its clock.
    fix_at: Option<f64>,
    /// Its own clock when it last threw a jolt at a gathering it had read.
    read_at: Option<f64>,
    /// A quick spell thrown outside its body's attacks (that jolt, a blink out from under a
    /// falling rock): when it was asked for ...
    snap_at: Option<f64>,
    /// ... the seconds it is to be gathered in, until its cast exists ...
    snap_fit: Option<f32>,
    /// ... and when it will have left: no windup's spell is asked for before.
    snap_until: Option<f64>,
    /// Its own clock when it first saw the rock that falls on it now, and when it last
    /// stepped out from under one.
    saw_fall: Option<f64>,
    dodged_at: Option<f64>,
    /// It has let go of what it gathered, to get out from under that rock.
    dropping: bool,
}

/// The weapon windup that comes out as `secs` of gathering in the hands of a fighter of
/// `rank` (`engine_npc`'s ranged windup: the weapon's times 1.4 - 0.7 x accuracy).
pub fn windup_for(rank: Rank, secs: f32) -> f32 {
    secs / (1.4 - 0.7 * caster_skills(rank).accuracy).max(0.1)
}

/// The weapon NPC AI fights a caster with (its `spells` preset: an archer's footwork at spell
/// range, empty hands, a ward for a guard, nothing shot from its own crate), with a windup
/// that comes out as long as its rank gathers ([`Rank::gather_secs`]) in the hands of a
/// fighter of the rank's skill ([`caster_skills`]: NPC AI stretches a poor shot's aim). `raw`
/// is its plain bolt's harm (see the module's words on the rules' numbers). A necromancer's
/// gathers are longer ([`Vocation::gather_k`]), so its raise is a tell there is time to break.
pub fn caster_weapon_for(calling: Vocation, rank: Rank, raw: f32) -> NpcWeapon {
    NpcWeapon {
        damage: raw,
        windup: windup_for(rank, rank.gather_secs() * calling.gather_k()),
        ..NpcWeapon::spells()
    }
}

/// How a caster of this rank fights ([`Rank::skill`] on NPC AI's scale): a hedge caster is
/// slower to react and guards less than a soldier, and does not drop a spell it has begun.
pub fn caster_skills(rank: Rank) -> NpcSkills {
    NpcSkills::at_level(rank.skill())
}

/// What a plain bolt of `caster` does, for [`caster_weapon_for`].
pub fn plain_bolt_harm(caster: &MagicCaster) -> f32 {
    caster
        .compile(&SpellDesign::new(&["fire"], CastType::Bolt), 0.0)
        .map_or(0.0, |s| s.payload.damage)
}

type FoeItem<'a> = (
    Entity,
    &'a mut Hexer,
    &'a mut FoeCaster,
    &'a mut MagicCaster,
    &'a NpcCombat,
    &'a NpcClock,
    &'a NpcVitals,
    &'a GlobalTransform,
    Option<&'a Faction>,
    Option<&'a mut Casting>,
    Option<&'a mut Knitter>,
    Option<&'a mut NpcWeapon>,
    Option<&'a NpcBrain>,
);

/// What the bridge looks at beside the foes themselves.
#[derive(bevy_ecs::system::SystemParam)]
pub struct FoeWorld<'w, 's> {
    minions: Query<'w, 's, &'static Minion>,
    piles: Query<'w, 's, &'static Pile>,
    soaked: Query<'w, 's, &'static Soaked>,
    sky: Option<Res<'w, Sky>>,
    indoors: Option<Res<'w, engine::world::Indoors>>,
    /// The spells others gather (a magus reads its foe's).
    gathers: Query<'w, 's, &'static Casting, Without<Hexer>>,
    knocked: Query<'w, 's, (), With<engine_magic::cataclysm::Knocked>>,
    /// The rocks in the air (a trained magus steps out from under one).
    meteors: Query<'w, 's, &'static engine_magic::cataclysm::Meteor>,
    time: Res<'w, Time>,
    /// Whose turn it is to throw a great spell at each target.
    turns: Local<'s, Turns>,
}

/// The foe that looks, for [`sight_of`].
struct Looker<'a> {
    e: Entity,
    me: DVec3,
    faction: Option<&'a Faction>,
    /// The share of its health it has left.
    share: f32,
    /// Its own clock, and the world's.
    now: f64,
    world_now: f64,
}

/// What a foe sees of `target` (or, with none, of the point its body aims at), and where
/// that is.
fn sight_of(
    by: &Looker,
    hexer: &Hexer,
    target: Option<Entity>,
    aim: DVec3,
    bodies: &Query<(&GlobalTransform, Option<&Afflictions>)>,
    others: &Query<(Entity, &GlobalTransform, Option<&Faction>), With<NpcCombat>>,
    seen: &FoeWorld,
) -> (Sight, DVec3) {
    let (at, state, held) = target.and_then(|x| bodies.get(x).ok()).map_or(
        (aim, TargetState::default(), false),
        |(g, a)| {
            let held = a.is_some_and(Afflictions::held);
            (g.translation(), TargetState::of(a), held)
        },
    );
    let friend_near = others.iter().any(|(o, g, f)| {
        o != by.e
            && Some(o) != target
            && f == by.faction
            && g.translation().distance(at) < FRIEND_NEAR_M
    });
    let dead = seen
        .minions
        .iter()
        .filter(|m| m.cast.caster == Some(by.e) && m.kind.skeletal())
        .count()
        + seen.piles.iter().filter(|p| p.master == by.e).count();
    let sky = seen.sky.as_deref().filter(|s| s.present);
    let now = by.now;
    let within = |t: Option<f64>, secs: f64| t.is_some_and(|t| now - t < secs);
    let watch = hexer.watch.filter(|w| Some(w.target) == target);
    let gathers = target
        .and_then(|x| seen.gathers.get(x).ok())
        .filter(|c| c.echo_in.is_none());
    let sight = Sight {
        range_m: by.me.distance(at) as f32,
        target: state,
        friend_near,
        hurt: 1.0 - by.share,
        dead: dead as u32,
        // (A raise put between the two finds a body lying there by itself.)
        corpse_near: false,
        open_sky: sky.is_some() && engine_magic::sky::open(seen.indoors.as_deref(), by.me),
        // (A storm on its way counts as here: it is not called twice.)
        storm: sky.map_or(0.0, |s| {
            let coming = s.working.as_ref().is_some_and(|w| {
                !w.letting_go
                    && matches!(
                        w.calling,
                        engine_magic::sky::Calling::Storm | engine_magic::sky::Calling::Blizzard
                    )
            });
            if coming { 1.0 } else { s.storm }
        }),
        soaked: target.is_some_and(|x| seen.soaked.get(x).is_ok_and(|s| s.soaked())),
        can_blink: hexer.blinked_at.is_none_or(|b| now - b >= BLINK_AGAIN_SECS),
        target_gathers: gathers.map_or(0.0, |c| c.t),
        target_gather_left: gathers.map_or(0.0, |c| (c.release_at - c.t).max(0.0)),
        target_still: watch.map_or(0.0, |w| (now - w.since) as f32),
        closing: watch.map_or(0.0, |w| w.closing),
        target_held: held || state.frozen || target.is_some_and(|x| seen.knocked.get(x).is_ok()),
        spent: within(hexer.great_at, foe::GREAT_AGAIN_SECS),
        gusted: within(hexer.gusted_at, foe::GUST_AGAIN_SECS),
        walled: within(hexer.walled_at, foe::WALL_AGAIN_SECS),
        imaged: hexer.imaged,
        waits: target.is_some_and(|x| seen.turns.waits(x, by.e, by.world_now)),
    };
    (sight, at)
}

/// A magus looks at its target again: how long it has stood where it stands, and how fast
/// it comes (its own steps toward the magus, not the magus's toward it).
fn watch(hexer: &mut Hexer, target: Entity, at: DVec3, me: DVec3, now: f64) {
    let fresh = Watch {
        target,
        stood: at,
        since: now,
        last: at,
        seen: now,
        closing: 0.0,
    };
    let mut w = hexer.watch.filter(|w| w.target == target).unwrap_or(fresh);
    let dt = (now - w.seen) as f32;
    if dt > 1e-3 {
        let toward = DVec3::new(me.x - at.x, 0.0, me.z - at.z).normalize_or_zero();
        let came = (at - w.last).dot(toward) as f32 / dt;
        w.closing += (came - w.closing) * 0.5;
    }
    if w.stood.distance(at) > STILL_M {
        w.stood = at;
        w.since = now;
    }
    w.last = at;
    w.seen = now;
    hexer.watch = Some(w);
}

/// The bridge (`Update`): windups gather spells, early ends break them, guards raise wards,
/// a foe's nerve and poise follow its health, and a magus plans, fixes what it puts on the
/// ground and reads its foe's gatherings (the module's words).
pub fn cast_for_foes(
    mut foes: Query<FoeItem>,
    bodies: Query<(&GlobalTransform, Option<&Afflictions>)>,
    others: Query<(Entity, &GlobalTransform, Option<&Faction>), With<NpcCombat>>,
    mut seen: FoeWorld,
    mut requests: MessageWriter<CastRequest>,
    mut breaks: MessageWriter<BreakCast>,
) {
    let world_now = seen.time.elapsed_secs_f64();
    seen.turns.tidy(world_now);
    for (
        e,
        mut hexer,
        mut fc,
        mut caster,
        combat,
        clock,
        vitals,
        t,
        faction,
        mut casting,
        knitter,
        weapon,
        brain,
    ) in &mut foes
    {
        let now = clock.now;
        // Its dead stand while it does.
        if let Some(mut k) = knitter
            && k.alive == vitals.downed
        {
            k.alive = !vitals.downed;
        }
        // Its hands are as steady as its health; a heavy hit is a share of that health.
        let share = if vitals.max_health > 0.0 {
            (vitals.health / vitals.max_health).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let (fizzle, spill) = foe::nerve(fc.rank, share);
        let poise = vitals.max_health.max(1.0) * BREAK_SHARE;
        if caster.fizzle_add != fizzle || caster.spill != spill || caster.poise != poise {
            caster.fizzle_add = fizzle;
            caster.spill = spill;
            caster.poise = poise;
        }
        if vitals.downed {
            if hexer.gathering.take().is_some() {
                breaks.write(BreakCast {
                    caster: e,
                    let_go: false,
                });
            }
            if hexer.great {
                hexer.great = false;
                seen.turns.drop_of(e, world_now);
            }
            continue;
        }
        let me = t.translation();
        let by = Looker {
            e,
            me,
            faction,
            share,
            now,
            world_now,
        };
        let magus = fc.calling == Vocation::Magus;
        // A jolt thrown at a gathering it read leaves as fast as it was meant to.
        if let Some(secs) = hexer.snap_fit {
            if let Some(c) = casting.as_mut() {
                c.release_at = c.t + secs.max(0.05);
                hexer.snap_fit = None;
            } else if hexer.snap_at.is_none_or(|at| now - at > READ_REFUSED_SECS) {
                hexer.snap_fit = None;
                hexer.snap_until = None;
            }
        }
        let snapping = hexer.snap_until.is_some_and(|until| now < until);
        // A trained magus steps out from under a rock that falls on it: it lets go of what
        // it gathers and blinks out of the ring (`foe::steps_out`).
        let falling = seen
            .meteors
            .iter()
            .filter(|m| {
                magus
                    && m.cast.caster != Some(e)
                    && (m.cast.faction.is_none() || m.cast.faction.as_ref() != faction)
            })
            .map(|m| Falling {
                ground: m.ground,
                radius: engine_magic::cataclysm::blast_radius(m.size),
                eta: m.eta(),
            })
            .filter(|f| {
                let off = me - f.ground;
                off.x.hypot(off.z) < f64::from(f.radius)
            })
            .min_by(|a, b| a.eta.total_cmp(&b.eta));
        match (falling, foe::dodge_react_secs(fc.rank)) {
            (Some(fall), Some(react)) => {
                let saw = *hexer.saw_fall.get_or_insert(now);
                // (Held by roots, a cage or ice it stays where it is.)
                let held = bodies.get(e).is_ok_and(|(_, a)| {
                    a.is_some_and(Afflictions::held) || TargetState::of(a).frozen
                });
                if now - saw >= f64::from(react)
                    && !snapping
                    && !held
                    && !matches!(combat.phase, AttackPhase::Staggered { .. })
                    && hexer
                        .dodged_at
                        .is_none_or(|d| now - d >= foe::dodge_again_secs(fc.rank))
                {
                    let foe_at = brain
                        .and_then(|b| b.target)
                        .and_then(|x| bodies.get(x).ok())
                        .map_or(me + (t.rotation() * Vec3::NEG_Z).as_dvec3(), |(g, _)| {
                            g.translation()
                        });
                    let roll = *hexer.roll.get_or_insert_with(|| fc.roll());
                    if let Some((blink, to)) = foe::steps_out(fc.rank, me, foe_at, &fall, roll) {
                        if casting.is_some() {
                            if !hexer.dropping {
                                hexer.dropping = true;
                                breaks.write(BreakCast {
                                    caster: e,
                                    let_go: true,
                                });
                            }
                        } else {
                            let secs = blink.gather_secs(fc.calling, fc.rank);
                            requests.write(CastRequest {
                                caster: e,
                                spell: SpellChoice::Design(blink.design),
                                aim: Aim::Point(to),
                                charge: 0.0,
                                gathered: false,
                                off_hand: false,
                            });
                            hexer.dropping = false;
                            hexer.dodged_at = Some(now);
                            hexer.blinked_at = Some(now);
                            hexer.snap_at = Some(now);
                            hexer.snap_fit = Some(secs);
                            hexer.snap_until = Some(now + f64::from(secs) + 0.15);
                        }
                        continue;
                    }
                }
            }
            _ => {
                if hexer.saw_fall.is_some() || hexer.dropping {
                    hexer.saw_fall = None;
                    hexer.dropping = false;
                }
            }
        }
        if let AttackPhase::Windup {
            target,
            hit_at,
            aim,
            ..
        } = combat.phase
        {
            if snapping {
                // (The windup's own spell is asked for when the jolt has left.)
                continue;
            }
            // The spell is asked for as the windup begins; one that was refused then (its
            // hands were held) is asked for again while there is windup left to gather in.
            let fresh = hexer.gathering.is_none();
            let again = hexer.fit
                && casting.is_none()
                && now - hexer.asked_at >= ASK_AGAIN_SECS
                && hit_at - now >= LATE_GATHER_SECS
                && caster.mana > 0.0;
            if fresh || again {
                let (sight, at) = sight_of(&by, &hexer, target, aim, &bodies, &others, &seen);
                let choice = if magus {
                    // What it planned for this foe; its body began this windup for that.
                    match hexer.next.clone().filter(|(_, x)| Some(*x) == target) {
                        Some((planned, _)) => planned,
                        None => {
                            // Met this moment: nothing that needs a longer windup than the
                            // one its body has begun.
                            let roll = *hexer.roll.get_or_insert_with(|| fc.roll());
                            let rushed = Sight {
                                spent: true,
                                ..sight
                            };
                            foe::choose_for(fc.calling, fc.rank, &rushed, roll)
                        }
                    }
                } else {
                    let roll = fc.roll();
                    foe::choose_for(fc.calling, fc.rank, &sight, roll)
                };
                if choice.put == Put::Away {
                    hexer.blinked_at = Some(now);
                }
                if fresh {
                    let has = |key: &str| choice.design.effects.iter().any(|x| x == key);
                    if has("wind") && choice.design.cast == CastType::Cone {
                        hexer.gusted_at = Some(now);
                    }
                    if has("fire") && choice.design.cast == CastType::Wall {
                        hexer.walled_at = Some(now);
                    }
                    if has("phantasm") {
                        hexer.imaged = true;
                    }
                    hexer.great = choice.great;
                    if choice.great {
                        hexer.great_at = Some(hit_at);
                        if let Some(x) = target {
                            let lands = world_now + (hit_at - now) + GREAT_LANDS_SECS;
                            seen.turns.take(x, e, lands);
                        }
                    }
                    hexer.fix_at = (choice.put == Put::Ground)
                        .then(|| now + (hit_at - now) * f64::from(foe::GROUND_FOLLOWS));
                }
                let put = match foe::put_at(choice.put, me, at) {
                    Some(point) => Aim::Point(point),
                    None => target.map_or(Aim::Point(aim), Aim::Entity),
                };
                requests.write(CastRequest {
                    caster: e,
                    spell: SpellChoice::Design(choice.design.clone()),
                    aim: put,
                    charge: 0.0,
                    gathered: false,
                    off_hand: false,
                });
                if magus && let Some(x) = target {
                    hexer.next = Some((choice, x));
                }
                hexer.gathering = Some(hit_at);
                hexer.fit = true;
                hexer.asked_at = now;
            } else if let Some(mut c) = casting {
                if hexer.fit {
                    // The spell leaves when the body lets go, whatever its own cast time.
                    c.release_at = c.t + ((hit_at - now) as f32).max(0.05);
                    hexer.fit = false;
                }
                // What is put on the ground stays where its target stood at this moment.
                if hexer.fix_at.is_some_and(|at| now >= at) {
                    hexer.fix_at = None;
                    if let Aim::Entity(x) = c.aim
                        && let Ok((g, _)) = bodies.get(x)
                    {
                        c.aim = Aim::Point(g.translation());
                    }
                }
            }
            continue;
        }
        if let Some(planned) = hexer.gathering.take() {
            hexer.fit = false;
            hexer.fix_at = None;
            hexer.next = None;
            hexer.roll = None;
            let great = std::mem::take(&mut hexer.great);
            let released = matches!(combat.phase, AttackPhase::Recovery { .. })
                && now + RELEASE_SLACK >= planned;
            if !released {
                // Knocked out of it, or it dropped the cast itself (to guard, a feint).
                breaks.write(BreakCast {
                    caster: e,
                    let_go: !matches!(combat.phase, AttackPhase::Staggered { .. }),
                });
                if great {
                    seen.turns.drop_of(e, world_now);
                }
            }
        }
        let foe_seen = brain
            .and_then(|b| b.target)
            .and_then(|x| Some((x, bodies.get(x).ok()?.0.translation())));
        // A magus looks at its foe and plans: the windup its body begins next is as long as
        // the planned spell is gathered.
        if magus
            && let Some((target, at)) = foe_seen
            && hexer.planned_at.is_none_or(|p| now - p >= PLAN_SECS)
        {
            hexer.planned_at = Some(now);
            watch(&mut hexer, target, at, me, now);
            let (sight, _) = sight_of(&by, &hexer, Some(target), at, &bodies, &others, &seen);
            let roll = *hexer.roll.get_or_insert_with(|| fc.roll());
            let choice = foe::choose_for(fc.calling, fc.rank, &sight, roll);
            let windup = windup_for(fc.rank, choice.gather_secs(fc.calling, fc.rank));
            if let Some(mut w) = weapon
                && (w.windup - windup).abs() > 1e-3
            {
                w.windup = windup;
            }
            hexer.next = Some((choice, target));
        }
        if combat.is_blocking(now)
            && casting.is_none()
            && hexer.warded_at.is_none_or(|w| now - w >= WARD_AGAIN_SECS)
        {
            // Toward whoever it guards against; else the way it faces.
            let aim = combat
                .incoming
                .iter()
                .min_by(|a, b| a.lands_at.total_cmp(&b.lands_at))
                .map_or(Aim::Direction(t.rotation() * Vec3::NEG_Z), |i| {
                    Aim::Entity(i.attacker)
                });
            requests.write(CastRequest {
                caster: e,
                spell: SpellChoice::Design(foe::ward(fc.rank)),
                aim,
                charge: 0.0,
                gathered: true,
                off_hand: false,
            });
            hexer.warded_at = Some(now);
            continue;
        }
        // A trained magus answers at once, between its body's attacks: a gust at a foe that
        // charges it (`foe::rushed`), a jolt at a gathering it has read (`foe::reads`).
        if magus
            && !snapping
            && casting.is_none()
            && matches!(
                combat.phase,
                AttackPhase::Ready | AttackPhase::Recovery { .. }
            )
            && !combat.is_blocking(now)
            && let Some((target, at)) = foe_seen
        {
            // (How fast it comes is what the last plan saw: a look every `PLAN_SECS`.)
            let (sight, _) = sight_of(&by, &hexer, Some(target), at, &bodies, &others, &seen);
            let gust = foe::rushed(fc.rank, &sight);
            let jolt = || {
                hexer
                    .read_at
                    .is_none_or(|r| now - r >= foe::READ_AGAIN_SECS)
                    .then(|| foe::reads(fc.rank, &sight))
                    .flatten()
            };
            let gusts = gust.is_some();
            if let Some(answer) = gust.or_else(jolt) {
                let secs = answer.gather_secs(fc.calling, fc.rank);
                requests.write(CastRequest {
                    caster: e,
                    spell: SpellChoice::Design(answer.design),
                    aim: Aim::Entity(target),
                    charge: 0.0,
                    gathered: false,
                    off_hand: false,
                });
                if gusts {
                    hexer.gusted_at = Some(now);
                } else {
                    hexer.read_at = Some(now);
                }
                hexer.snap_at = Some(now);
                hexer.snap_fit = Some(secs);
                hexer.snap_until = Some(now + f64::from(secs) + 0.15);
            }
        }
    }
}

/// The light a caster gathers sits at its own hand (`Update`): the drawing module hangs it at
/// a standing body's hand height, which is beside the hero's raised palm rather than in it
/// (the game moves `MagicCaster::hand` with the casting arm).
pub fn seat_charges(
    casters: Query<(Entity, &MagicCaster, &engine_vfx::spells::DrawnSpellLook)>,
    mut lights: Query<&mut Transform>,
) {
    for (e, caster, drawn) in &casters {
        if drawn.on == e {
            continue;
        }
        if let Ok(mut t) = lights.get_mut(drawn.on) {
            let at = caster.hand.as_dvec3();
            if t.translation.distance_squared(at) > 1e-6 {
                t.translation = at;
            }
        }
    }
}

/// The dice of a hexer that stands at `at` and is called `name` (what it picks, whether it
/// fizzles): from where it is put and what it is, never from its entity id, which moves with
/// every entity made before it (the same duel drawn at another picture size threw other
/// spells). NPC AI seeds its bodies the same way (`engine_npc::Seed`).
pub fn hexer_seed(at: DVec3, name: &str) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    let mut eat = |b: u8| {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    };
    for v in [at.x, at.y, at.z] {
        // To the centimetre.
        for b in ((v * 100.0).round() as i64).to_le_bytes() {
            eat(b);
        }
    }
    for b in name.bytes() {
        eat(b);
    }
    h
}

/// A robber hexer at `at` (the ground under its feet), facing `face`, of the level the place
/// gives robbers unless `level` says (a hedge caster to 14, guild-trained above:
/// [`Rank::of_level`]). It is one of the bandits (their outlook, the bestiary's
/// `bandit_hexer`) and fights as NPC AI's archers do. Its dice are `seed`, or
/// [`hexer_seed`] of where it stands.
pub fn spawn_hexer(
    world: &mut World,
    at: DVec3,
    face: DVec3,
    level: Option<u32>,
    name: &str,
    seed: Option<u32>,
) -> Result<Entity, String> {
    spawn_mage(world, Vocation::Hexer, at, face, level, name, seed)
}

/// The name a foe of `calling` goes by when none is said, and the level it is met at when
/// neither the call nor the place says.
pub fn calling_defaults(calling: Vocation) -> (&'static str, u32) {
    match calling {
        Vocation::Hexer => ("Bandit hexer", 4),
        Vocation::Necromancer => ("Necromancer", 30),
        Vocation::Stormcaller => ("Stormcaller", 20),
        Vocation::Magus => ("Magus", 40),
    }
}

/// The bestiary's record a foe of `calling` takes its numbers from (the rules' own: a
/// necromancer is met from level 30, an unlicensed mage from 15, and a level said below
/// that is raised to it).
pub fn bestiary_key(calling: Vocation) -> &'static str {
    match calling {
        Vocation::Hexer => "bandit_hexer",
        Vocation::Necromancer => "necromancer",
        Vocation::Stormcaller => "unlicensed_mage",
        // (Until the bestiary has a record of its own for it.)
        Vocation::Magus => "unlicensed_mage",
    }
}

/// A foe that casts, of `calling` ([`spawn_hexer`]'s body and bridge, another list): a
/// necromancer keeps its dead between itself and you, and they get up again while it lives;
/// a stormcaller calls the storm over the fight first; a magus answers what you do with the
/// high spells and the wind. Whatever any of them puts on the ground is marked there while
/// it gathers (`engine_magic::tells`).
#[allow(clippy::too_many_arguments)]
pub fn spawn_mage(
    world: &mut World,
    calling: Vocation,
    at: DVec3,
    face: DVec3,
    level: Option<u32>,
    name: &str,
    seed: Option<u32>,
) -> Result<Entity, String> {
    use engine::core::registry::{call_api, resolve_entity};
    let v = call_api(
        world,
        "npc.spawn",
        json!({"position": [at.x, at.y, at.z], "skills": "soldier", "weapon": "spells",
               "faction": "enemy", "name": name, "face": [face.x, face.y, face.z]}),
    )
    .map_err(|e| e.to_string())?;
    let e = resolve_entity(world, &v["id"]).map_err(|e| e.to_string())?;
    let said = level;
    let level = said.unwrap_or(calling_defaults(calling).1);
    let fc = FoeCaster::of(
        calling,
        Rank::of_level(level),
        seed.unwrap_or_else(|| hexer_seed(at, name)),
    );
    let caster = fc.caster(level, FOE_SIDE + Faction::ENEMY.0);
    let weapon = caster_weapon_for(calling, fc.rank, plain_bolt_harm(&caster));
    if calling.knits() {
        world.entity_mut(e).insert(Knitter::default());
    }
    world.entity_mut(e).insert((
        Hexer::default(),
        ShowsTells,
        caster_skills(fc.rank),
        fc,
        caster,
        weapon,
        engine_rpg::Opinion {
            outlook: "bandits".into(),
            faction: "bandit".into(),
            ..Default::default()
        },
        crate::foes::FoeAs(bestiary_key(calling).into()),
    ));
    // The bestiary's numbers now (its own record: robes, not a gambeson), at the level that
    // is said or the zone's, as the game's own fitting would give it, under its own name.
    if world.contains_resource::<engine_rpg::RpgRecords>() {
        let raw = world.get::<NpcWeapon>(e).map_or(0.0, |w| w.damage);
        let site = world
            .get_resource::<crate::stage::Site>()
            .copied()
            .unwrap_or_default();
        let zone = said.is_none().then(|| crate::foes::zone_at(&site, at));
        let health = engine_rpg::foes::fit(world, e, bestiary_key(calling), zone, said, raw)
            .ok()
            .map(|stats| stats.health);
        if let Some(health) = health
            && let Some(mut v) = world.get_mut::<NpcVitals>(e)
        {
            v.max_health = health;
            v.health = health;
        }
        if let Some(mut f) = world.get_mut::<engine_rpg::foes::FoeLevel>(e) {
            f.name = name.to_string();
        }
        world.entity_mut(e).insert(crate::foes::FoeLooked);
    }
    Ok(e)
}

/// The hero's swing on magic's own creatures (`Update`). The rules' melee strikes people and
/// beasts (`strikes.rs`); a raised skeleton is neither, so here the moment the swing comes
/// out it lands on every creature of magic's that is not the hero's own, with the rules'
/// melee damage and the main hand's kind. A swing that meets none of them scatters a pile
/// of bones in its path for good (a knitter's fallen skeleton gets up again otherwise).
pub fn hero_cuts_the_dead(
    world: &mut World,
    mut was: Local<Option<engine_movement::combat::AttackPhase>>,
) {
    use engine::world::DamageEvent;
    use engine_movement::combat::{AttackPhase, CombatState, Fighter};
    let Some(h) = crate::flow::hero(world) else {
        return;
    };
    let attack = world.get::<CombatState>(h).and_then(|c| c.attack);
    let phase = attack.map(|a| a.phase);
    let began = phase == Some(AttackPhase::Strike) && *was != Some(AttackPhase::Strike);
    *was = phase;
    let (Some(attack), true) = (attack, began) else {
        return;
    };
    let (Some(f), Some(mid)) = (
        world.get::<Fighter>(h).cloned(),
        world.get::<Transform>(h).map(|t| t.translation),
    ) else {
        return;
    };
    let feet = mid - DVec3::Y * 0.95;
    let dir = if attack.dir.length_squared() > 0.5 {
        attack.dir
    } else {
        world
            .get::<engine_movement::mover::Mover>(h)
            .map_or(Vec3::NEG_Z, |m| m.facing)
    };
    let bodies: Vec<(Entity, DVec3, f32)> = {
        let mut q = world.query::<(Entity, &Transform, &Minion, &engine_magic::Vitality)>();
        q.iter(world)
            .filter(|(_, _, m, v)| m.cast.caster != Some(h) && !v.down())
            .map(|(e, t, _, _)| (e, t.translation, 0.3))
            .filter(|(_, p, _)| p.distance(feet) < 6.0)
            .collect()
    };
    let struck = crate::strikes::in_swing(&bodies, feet, dir, f.reach, f.arc_deg);
    if struck.is_empty() {
        // A swing that meets nothing standing breaks the bones that lie in its path: a cut
        // spent on a pile, not one that passes over it in a fight.
        undead::scatter(world, feet + (dir * (f.reach * 0.6)).as_dvec3(), KICK_M);
        return;
    }
    let (_, kind) = crate::strikes::main_hand(world, h);
    let amount = world
        .get::<engine_rpg::items::CharacterStats>(h)
        .map_or(f.damage, |s| s.melee_damage);
    for (e, p) in struck {
        world.write_message(DamageEvent {
            target: e,
            amount,
            kind,
            point: p + DVec3::Y * 1.1,
            impulse: dir * f.knockback,
            source: Some(h),
        });
    }
}

/// What magic's creatures need to know of the bodies whose health the rules and NPC AI keep
/// (`Update`): while any creature of magic's walks, the hero and every NPC body carry
/// [`Living`] (a raised skeleton sees no body without it: the necromancer's dead walked past
/// the hero, and the hero's own stood by while the wolves came). The winds ask the same of
/// what they carry: a cyclone lets its dead go, and held four it could not know were dead.
#[allow(clippy::type_complexity)]
pub fn report_living(
    creatures: Query<
        (),
        Or<(
            With<Minion>,
            With<undead::Thrall>,
            With<engine_magic::wind::Aloft>,
            With<engine_magic::wind::Cyclone>,
            With<engine_magic::wind::Updraft>,
            With<engine_magic::wind::WindWall>,
        )>,
    >,
    heroes: Query<(Entity, &engine_rpg::Vitals, Option<&Living>), With<crate::Hero>>,
    npcs: Query<(Entity, &NpcVitals, Option<&Living>), Without<crate::Hero>>,
    mut commands: Commands,
) {
    if creatures.is_empty() {
        return;
    }
    let mut say = |e: Entity, now: Living, was: Option<&Living>| {
        if was != Some(&now) {
            commands.entity(e).try_insert(now);
        }
    };
    for (e, v, was) in &heroes {
        let share = v.health / v.max_health.max(1e-3);
        say(e, Living::new(share, v.health <= 0.0), was);
    }
    for (e, v, was) in &npcs {
        let share = v.health / v.max_health.max(1e-3);
        say(e, Living::new(share, v.downed || v.health <= 0.0), was);
    }
}

fn point_arg(args: &Value, key: &str) -> Option<DVec3> {
    let a = args.get(key)?.as_array()?;
    Some(DVec3::new(
        a.first()?.as_f64()?,
        a.get(1)?.as_f64()?,
        a.get(2)?.as_f64()?,
    ))
}

pub fn register(app: &mut App) {
    app.add_systems(
        Update,
        (
            cast_for_foes,
            seat_charges,
            hero_cuts_the_dead,
            report_living,
        ),
    );
    app.register_api(
        "game.mage",
        "Brings a foe that casts, of a calling: {calling: \"hexer\" | \"necromancer\" | \
         \"stormcaller\" | \"magus\", at: [x, y, z] (the ground it stands on), face: \
         [x, y, z]?, level: 1..100?, name?, seed?, attack: true?}. A necromancer raises the \
         dead between itself and you, and they get up again until it falls or their bones are \
         scattered; a stormcaller calls the storm over the fight first; a magus (a master \
         from level 35) answers what you do: a gust or a wall of fire for a rush, a jolt \
         into a long gathering, bone round whoever stands still, a meteor on whoever keeps \
         far. Whatever they put on the ground is marked there while it gathers. Their \
         numbers are the bestiary's (bandit_hexer, necromancer, unlicensed_mage). Answers \
         its id.",
        r#"{"calling": "necromancer", "at": [12.0, 0.0, -8.0], "level": 30, "attack": true}"#,
        |world, args| {
            let key = args
                .get("calling")
                .and_then(Value::as_str)
                .unwrap_or("hexer");
            let calling = Vocation::from_key(key).ok_or_else(|| {
                format!("no calling \"{key}\": hexer, necromancer, stormcaller or magus")
            })?;
            let at = point_arg(&args, "at").ok_or("\"at\" is required: [x, y, z]")?;
            let face = point_arg(&args, "face").unwrap_or(at + DVec3::NEG_Z);
            let level = args.get("level").and_then(Value::as_u64).map(|l| l as u32);
            let name = args
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(calling_defaults(calling).0);
            let seed = args.get("seed").and_then(Value::as_u64).map(|s| s as u32);
            let e = spawn_mage(world, calling, at, face, level, name, seed)?;
            if args.get("attack").and_then(Value::as_bool).unwrap_or(false)
                && let Some(h) = crate::flow::hero(world)
            {
                let _ = engine::core::registry::call_api(
                    world,
                    "npc.order",
                    json!({"ids": [e.to_bits()], "order": {"attack": h.to_bits()}}),
                );
            }
            Ok(json!({"id": e.to_bits(), "calling": calling.key()}))
        },
    );
    app.register_api(
        "game.hexer",
        "Brings a robber hexer (a foe that casts): {at: [x, y, z] (the ground it stands on), \
         face: [x, y, z]?, level: 1..100?, name?, seed? (its dice; else from where it \
         stands), attack: true? (it goes for the player at once)}. Answers its id and \
         hero_seen: NPC AI's bodies fight only a hero that carries a Faction. For quests, \
         films and tests.",
        r#"{"at": [12.0, 0.0, -8.0], "level": 4, "attack": true}"#,
        |world, args| {
            let point = |key: &str| {
                args.get(key).and_then(Value::as_array).and_then(|a| {
                    Some(DVec3::new(
                        a.first()?.as_f64()?,
                        a.get(1)?.as_f64()?,
                        a.get(2)?.as_f64()?,
                    ))
                })
            };
            let at = point("at").ok_or("\"at\" is required: [x, y, z]")?;
            let face = point("face").unwrap_or(at + DVec3::NEG_Z);
            let level = args.get("level").and_then(Value::as_u64).map(|l| l as u32);
            let name = args
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("Bandit hexer");
            let seed = args.get("seed").and_then(Value::as_u64).map(|s| s as u32);
            let e = spawn_hexer(world, at, face, level, name, seed)?;
            if args.get("attack").and_then(Value::as_bool).unwrap_or(false)
                && let Some(h) = crate::flow::hero(world)
            {
                let _ = engine::core::registry::call_api(
                    world,
                    "npc.order",
                    json!({"ids": [e.to_bits()], "order": {"attack": h.to_bits()}}),
                );
            }
            // (NPC AI's bodies see only what carries a side; a hero without one is never
            // looked at, whatever the order.)
            let seen = crate::flow::hero(world).is_some_and(|h| world.get::<Faction>(h).is_some());
            Ok(json!({"id": e.to_bits(), "hero_seen": seen}))
        },
    );
}

#[cfg(test)]
mod tests {
    use engine::core::time::TimeSource;
    use engine_magic::{CastOutcome, SpellCast};

    use super::*;

    /// Every cast's end, as it happened.
    #[derive(Resource, Default)]
    struct Outcomes(Vec<(Entity, CastOutcome)>);

    fn collect(mut out: ResMut<Outcomes>, mut casts: MessageReader<SpellCast>) {
        out.0.extend(casts.read().map(|c| (c.caster, c.outcome)));
    }

    /// Magic and the bridge, with a body whose NPC AI state the test sets by hand.
    fn app() -> (App, Entity, Entity) {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 60.0,
            });
        app.add_plugins((engine::world::WorldPlugin, engine_magic::MagicPlugin));
        app.add_systems(Update, cast_for_foes);
        let fc = FoeCaster::new(Rank::Hedge, 11);
        let caster = fc.caster(4, FOE_SIDE + 1);
        app.world.init_resource::<Outcomes>();
        app.add_systems(Update, collect);
        let foe = app
            .world
            .spawn((
                Name::new("Bandit hexer"),
                Transform::default(),
                Hexer::default(),
                fc,
                caster,
                NpcCombat::default(),
                NpcClock {
                    now: 10.0,
                    dt: 1.0 / 60.0,
                    rate: 1.0,
                },
                NpcVitals::default(),
                Faction::ENEMY,
            ))
            .id();
        let hero = app
            .world
            .spawn((
                Name::new("Wren"),
                Transform::from_translation(DVec3::new(0.0, 0.0, -12.0)),
            ))
            .id();
        app.update();
        (app, foe, hero)
    }

    /// One frame, the body's own clock ticking with the world's.
    fn step(app: &mut App, foe: Entity, frames: usize) {
        for _ in 0..frames {
            app.world.get_mut::<NpcClock>(foe).unwrap().now += 1.0 / 60.0;
            app.update();
        }
    }

    fn windup(app: &mut App, foe: Entity, hero: Entity, secs: f64) -> f64 {
        let hit_at = app.world.get::<NpcClock>(foe).unwrap().now + secs;
        app.world.get_mut::<NpcCombat>(foe).unwrap().phase = AttackPhase::Windup {
            target: Some(hero),
            hit_at,
            heavy: false,
            feint: false,
            aim: DVec3::new(0.0, 1.0, -12.0),
        };
        hit_at
    }

    fn outcomes(app: &App, foe: Entity) -> Vec<CastOutcome> {
        app.world
            .resource::<Outcomes>()
            .0
            .iter()
            .filter(|(e, _)| *e == foe)
            .map(|(_, o)| *o)
            .collect()
    }

    #[test]
    fn a_windup_gathers_a_spell_that_leaves_when_the_body_lets_go() {
        let (mut app, foe, hero) = app();
        // Make sure of the cast (an Apprentice fizzles one in seven).
        app.world.get_mut::<MagicCaster>(foe).unwrap().steady = true;
        let hit_at = windup(&mut app, foe, hero, 0.9);
        step(&mut app, foe, 6);
        let c = app.world.get::<Casting>(foe).expect("gathering").clone();
        assert!(c.spell.design.cast == CastType::Bolt, "far: a bolt");
        let now = app.world.get::<NpcClock>(foe).unwrap().now;
        assert!(
            ((c.release_at - c.t) as f64 - (hit_at - now)).abs() < 0.06,
            "fitted to the windup: {} left of the cast, {} of the windup",
            c.release_at - c.t,
            hit_at - now
        );
        // The body lets go on time.
        step(&mut app, foe, 46);
        assert!(outcomes(&app, foe).is_empty(), "not before the windup ends");
        app.world.get_mut::<NpcCombat>(foe).unwrap().phase = AttackPhase::Recovery {
            until: hit_at + 0.5,
        };
        step(&mut app, foe, 20);
        assert_eq!(outcomes(&app, foe), vec![CastOutcome::Released]);
        assert!(app.world.get::<Casting>(foe).is_none());
    }

    #[test]
    fn a_stagger_breaks_the_cast_it_was_gathering() {
        let (mut app, foe, hero) = app();
        app.world.get_mut::<MagicCaster>(foe).unwrap().steady = false;
        windup(&mut app, foe, hero, 0.9);
        step(&mut app, foe, 20);
        assert!(app.world.get::<Casting>(foe).is_some());
        let now = app.world.get::<NpcClock>(foe).unwrap().now;
        app.world.get_mut::<NpcCombat>(foe).unwrap().phase =
            AttackPhase::Staggered { until: now + 0.9 };
        step(&mut app, foe, 12);
        assert_eq!(outcomes(&app, foe), vec![CastOutcome::Interrupted]);
        assert!(app.world.get::<Casting>(foe).is_none());
        assert!(app.world.get::<MagicCaster>(foe).unwrap().shaken > 0.0);
    }

    #[test]
    fn a_hexers_dice_come_from_where_it_stands_and_its_name() {
        let at = DVec3::new(12.0, 0.0, -8.0);
        assert_eq!(
            hexer_seed(at, "Bandit hexer"),
            hexer_seed(at, "Bandit hexer")
        );
        assert_ne!(
            hexer_seed(at, "Bandit hexer"),
            hexer_seed(at + DVec3::X, "Bandit hexer")
        );
        assert_ne!(hexer_seed(at, "Bandit hexer"), hexer_seed(at, "Old Sorrel"));
    }

    #[test]
    fn a_windup_it_drops_to_guard_lets_the_light_go_and_raises_a_ward() {
        use engine_magic::wards::HeldShield;
        let (mut app, foe, hero) = app();
        windup(&mut app, foe, hero, 1.6);
        step(&mut app, foe, 20);
        assert!(app.world.get::<Casting>(foe).is_some());
        let mana = app.world.get::<MagicCaster>(foe).unwrap().mana;
        // As NPC AI's `defend` does for a fighter with the wits to: the windup is dropped and
        // the guard goes up.
        let now = app.world.get::<NpcClock>(foe).unwrap().now;
        {
            let mut c = app.world.get_mut::<NpcCombat>(foe).unwrap();
            c.phase = AttackPhase::Ready;
            c.defense = engine_npc::Defense::Block { until: now + 1.2 };
        }
        app.world.get_mut::<MagicCaster>(foe).unwrap().steady = true;
        step(&mut app, foe, 30);
        assert!(
            !outcomes(&app, foe).contains(&CastOutcome::Interrupted),
            "nobody broke it: {:?}",
            outcomes(&app, foe)
        );
        let c = app.world.get::<MagicCaster>(foe).unwrap();
        assert_eq!(c.shaken, 0.0);
        assert!(
            c.mana >= mana - 0.01 - foe::ward_cost(c, Rank::Hedge),
            "the dropped bolt cost nothing"
        );
        let mut q = app.world.query::<&HeldShield>();
        assert_eq!(q.iter(&app.world).count(), 1, "the ward is up");
    }

    #[test]
    fn a_guard_raises_a_ward_once() {
        use engine_magic::wards::HeldShield;
        let (mut app, foe, hero) = app();
        app.world.get_mut::<MagicCaster>(foe).unwrap().steady = true;
        let now = app.world.get::<NpcClock>(foe).unwrap().now;
        {
            let mut c = app.world.get_mut::<NpcCombat>(foe).unwrap();
            c.defense = engine_npc::Defense::Block { until: now + 1.5 };
            c.incoming.push(engine_npc::agent::IncomingAttack {
                attacker: hero,
                lands_at: now + 0.6,
                react_at: now,
                ranged: true,
                reach: 20.0,
                handled: false,
            });
        }
        step(&mut app, foe, 40);
        let mut q = app.world.query::<&HeldShield>();
        let held: Vec<Entity> = q.iter(&app.world).map(|h| h.holder).collect();
        assert_eq!(held, vec![foe], "one ward, held by the hexer");
    }

    #[test]
    fn its_nerve_and_poise_follow_its_health() {
        let (mut app, foe, _) = app();
        step(&mut app, foe, 2);
        let c = app.world.get::<MagicCaster>(foe).unwrap().clone();
        assert_eq!((c.fizzle_add, c.spill), (0.0, 0.0));
        assert!((c.poise - 12.0).abs() < 1e-4, "12% of 100: {}", c.poise);
        app.world.get_mut::<NpcVitals>(foe).unwrap().health = 30.0;
        step(&mut app, foe, 2);
        let c = app.world.get::<MagicCaster>(foe).unwrap().clone();
        assert_eq!(
            (c.fizzle_add, c.spill),
            (foe::PANIC_FIZZLE, foe::PANIC_SPILL)
        );
    }

    #[test]
    fn a_hexers_weapon_keeps_an_archers_distance_and_its_bolts_harm() {
        let fc = FoeCaster::new(Rank::Hedge, 3);
        let caster = fc.caster(4, FOE_SIDE);
        let raw = plain_bolt_harm(&caster);
        assert!(raw > 0.0);
        let w = caster_weapon_for(Vocation::Hexer, fc.rank, raw);
        assert_eq!(w.damage, raw);
        assert_eq!(w.style, engine_npc::WeaponStyle::Ranged);
        assert!(
            w.spell,
            "NPC AI lets nothing fly for it: the spell is magic's"
        );
        // (What NPC AI makes of the windup in this fighter's hands is the rank's gathering.)
        let gathers = w.windup * (1.4 - 0.7 * caster_skills(fc.rank).accuracy);
        assert!(
            w.range >= 12.0 && (gathers - fc.rank.gather_secs()).abs() < 1e-3 && gathers >= 1.5,
            "room and time to read it: {gathers}"
        );
        assert!(
            caster_skills(fc.rank).logic < 0.4,
            "a hedge caster finishes what it began (NPC AI drops a windup to guard above 0.4)"
        );
        assert!(caster_weapon_for(Vocation::Hexer, Rank::Master, raw).windup < w.windup);
        assert!(w.can_block, "it can raise a ward");
    }

    /// The test's body with another calling: a guild-trained caster of it, sure of its casts.
    fn called(app: &mut App, foe: Entity, calling: Vocation) {
        let fc = FoeCaster::of(calling, Rank::Journeyman, 11);
        let mut caster = fc.caster(16, FOE_SIDE + 1);
        caster.steady = true;
        app.world.entity_mut(foe).insert((fc, caster));
        if calling.knits() {
            app.world.entity_mut(foe).insert(Knitter::default());
        }
    }

    fn dead_of(app: &mut App, foe: Entity) -> usize {
        let mut q = app.world.query::<&Minion>();
        q.iter(&app.world)
            .filter(|m| m.cast.caster == Some(foe))
            .count()
    }

    #[test]
    fn a_necromancer_raises_its_dead_first_and_they_fall_with_it() {
        let (mut app, foe, hero) = app();
        called(&mut app, foe, Vocation::Necromancer);
        let hit_at = windup(&mut app, foe, hero, 1.2);
        step(&mut app, foe, 6);
        let c = app.world.get::<Casting>(foe).expect("gathering").clone();
        assert!(
            c.spell.design.cast == CastType::Summon,
            "its dead before anything else: {:?}",
            c.spell.design
        );
        step(&mut app, foe, 70);
        app.world.get_mut::<NpcCombat>(foe).unwrap().phase = AttackPhase::Recovery {
            until: hit_at + 0.5,
        };
        step(&mut app, foe, 90);
        assert!(dead_of(&mut app, foe) >= 1, "a skeleton stands for it");
        assert!(app.world.get::<Knitter>(foe).unwrap().alive);
        // It falls, and its dead with it.
        app.world.get_mut::<NpcVitals>(foe).unwrap().downed = true;
        step(&mut app, foe, 60);
        assert!(!app.world.get::<Knitter>(foe).unwrap().alive);
        assert_eq!(dead_of(&mut app, foe), 0, "they fall with their raiser");
    }

    #[test]
    fn the_dead_a_necromancer_raises_go_for_the_hero() {
        let (mut app, foe, hero) = app();
        app.add_systems(Update, report_living);
        // The hero as the game has them: the rules keep their health, on the player's side.
        app.world.entity_mut(hero).insert((
            crate::Hero,
            engine_rpg::Vitals::default(),
            Faction::PLAYER,
        ));
        step(&mut app, foe, 3);
        assert!(
            app.world.get::<Living>(hero).is_none(),
            "nothing is kept while no creature of magic's walks"
        );
        called(&mut app, foe, Vocation::Necromancer);
        let hit_at = windup(&mut app, foe, hero, 1.2);
        step(&mut app, foe, 76);
        app.world.get_mut::<NpcCombat>(foe).unwrap().phase = AttackPhase::Recovery {
            until: hit_at + 0.5,
        };
        step(&mut app, foe, 300);
        let fares = *app.world.get::<Living>(hero).expect("the hero is reported");
        assert!(!fares.down && fares.health > 0.99);
        assert!(app.world.get::<Living>(foe).is_some(), "and every NPC body");
        let mut q = app.world.query::<&Minion>();
        let dead: Vec<&Minion> = q
            .iter(&app.world)
            .filter(|m| m.cast.caster == Some(foe))
            .collect();
        assert!(!dead.is_empty());
        assert!(
            dead.iter().all(|m| m.target == Some(hero)),
            "its dead go for the hero, not past them"
        );
    }

    #[test]
    fn a_stormcaller_indoors_or_with_no_sky_throws_lightning_instead() {
        let (mut app, foe, hero) = app();
        called(&mut app, foe, Vocation::Stormcaller);
        windup(&mut app, foe, hero, 1.2);
        step(&mut app, foe, 6);
        let c = app.world.get::<Casting>(foe).expect("gathering").clone();
        assert!(
            c.spell.design.effects.iter().any(|e| e == "storm")
                && c.spell.design.cast != CastType::Rain,
            "no sky to call: {:?}",
            c.spell.design
        );
    }

    /// The test's body as a guild-trained magus that has seen the hero.
    fn magus(app: &mut App, foe: Entity, hero: Entity) {
        called(app, foe, Vocation::Magus);
        app.world.entity_mut(foe).insert((
            caster_weapon_for(Vocation::Magus, Rank::Journeyman, 10.0),
            NpcBrain {
                target: Some(hero),
                ..Default::default()
            },
            ShowsTells,
        ));
    }

    #[test]
    fn a_magus_plans_a_great_spell_and_its_body_winds_up_as_long_as_it_gathers() {
        use engine_magic::tells::TellPart;
        let (mut app, foe, hero) = app();
        magus(&mut app, foe, hero);
        let plain = app.world.get::<NpcWeapon>(foe).unwrap().windup;
        step(&mut app, foe, 3);
        // Its foe keeps far: a rain of fire, gathered for two seconds.
        let planned = app.world.get::<NpcWeapon>(foe).unwrap().windup;
        assert!(
            (planned - windup_for(Rank::Journeyman, foe::RAIN_SECS)).abs() < 1e-3
                && planned > plain,
            "{plain} then {planned}"
        );
        // The body begins the windup its weapon says, and the planned spell is gathered.
        windup(&mut app, foe, hero, f64::from(foe::RAIN_SECS));
        step(&mut app, foe, 6);
        let c = app.world.get::<Casting>(foe).expect("gathering").clone();
        assert!(
            c.spell.design.cast == CastType::Rain && c.spell.design.effects == ["fire"],
            "{:?}",
            c.spell.design
        );
        assert!(
            matches!(c.aim, Aim::Entity(x) if x == hero),
            "it follows its foe at first: {:?}",
            c.aim
        );
        assert!((c.release_at - c.t) > 1.7, "as long as the windup");
        let mut marks = app.world.query::<&TellPart>();
        let mine = marks.iter(&app.world).filter(|p| p.caster == foe).count();
        assert_eq!(mine, 4, "marked on the ground while it gathers");
        // Its foe walks while the place still follows ...
        app.world.get_mut::<Transform>(hero).unwrap().translation.x = 2.0;
        step(&mut app, foe, 78);
        let Aim::Point(p) = app.world.get::<Casting>(foe).expect("still gathering").aim else {
            panic!("the place is fixed 60% of the way through");
        };
        assert!((p.x - 2.0).abs() < 1e-6 && (p.z + 12.0).abs() < 1e-6, "{p}");
        // ... and walks on after it has stopped: the rain falls where it stood.
        app.world.get_mut::<Transform>(hero).unwrap().translation.x = 8.0;
        step(&mut app, foe, 10);
        assert!(matches!(
            app.world.get::<Casting>(foe).unwrap().aim,
            Aim::Point(q) if (q.x - 2.0).abs() < 1e-6
        ));
    }

    #[test]
    fn a_magus_reads_a_long_gathering_and_breaks_it_with_a_quick_jolt() {
        let (mut app, foe, hero) = app();
        magus(&mut app, foe, hero);
        // The hero begins something long.
        let mut wren = MagicCaster::new(40.0, engine_magic::Mastery::Master);
        wren.steady = true;
        app.world.entity_mut(hero).insert(wren);
        app.world.write_message(CastRequest {
            caster: hero,
            spell: SpellChoice::Design(SpellDesign::new(&["stone", "fire"], CastType::Rain)),
            aim: Aim::Point(DVec3::ZERO),
            charge: 0.0,
            gathered: false,
            off_hand: false,
        });
        step(&mut app, foe, 3);
        app.world
            .get_mut::<Casting>(hero)
            .expect("the hero gathers")
            .release_at = 5.0;
        assert!(
            app.world.get::<Casting>(foe).is_none(),
            "not before it has read it"
        );
        step(&mut app, foe, 30);
        let c = app.world.get::<Casting>(foe).expect("a jolt").clone();
        assert!(
            c.spell.design.cast == CastType::Bolt && c.spell.design.effects == ["storm"],
            "{:?}",
            c.spell.design
        );
        let quick = Rank::Journeyman.gather_secs() * foe::QUICK_K;
        assert!(c.release_at <= quick + 0.1, "thrown fast: {}", c.release_at);
        step(&mut app, foe, 60);
        assert_eq!(outcomes(&app, foe), vec![CastOutcome::Released]);
        // Not again at once: its jolt is drawn, and a long spell can be gathered now.
        step(&mut app, foe, 60);
        assert!(app.world.get::<Casting>(foe).is_none());
        assert_eq!(outcomes(&app, foe).len(), 1);
    }

    #[test]
    fn a_master_magus_blinks_out_from_under_a_meteor_thrown_at_it() {
        use engine_magic::cataclysm::{Meteor, blast_radius};
        let (mut app, foe, hero) = app();
        magus(&mut app, foe, hero);
        let fc = FoeCaster::of(Vocation::Magus, Rank::Master, 11);
        let mut caster = fc.caster(40, FOE_SIDE + 1);
        caster.steady = true;
        app.world.entity_mut(foe).insert((fc, caster));
        let mut wren = MagicCaster::new(40.0, engine_magic::Mastery::Master);
        wren.steady = true;
        app.world.entity_mut(hero).insert((wren, Faction::PLAYER));
        app.world.write_message(CastRequest {
            caster: hero,
            spell: SpellChoice::Design(SpellDesign::new(&["stone", "fire"], CastType::Rain)),
            aim: Aim::Point(DVec3::ZERO),
            charge: 0.0,
            gathered: false,
            off_hand: false,
        });
        // The hero's rock is gathered in half a second: too quick to break, so no jolt is
        // wasted on it, and the magus's hands are free when the rock is in the air.
        let mut rocks = app.world.query::<&Meteor>();
        let mut ring = None;
        for _ in 0..90 {
            step(&mut app, foe, 1);
            if let Some(m) = rocks.iter(&app.world).next() {
                ring = Some((m.ground, blast_radius(m.size), m.eta()));
                break;
            }
        }
        let (ground, radius, eta) = ring.expect("the hero's meteor falls");
        assert!(ground.length() < 0.5 && eta > 1.0, "{ground} in {eta} s");
        assert!(
            outcomes(&app, foe).is_empty() && app.world.get::<Casting>(foe).is_none(),
            "no jolt at a spell that leaves first"
        );
        // It looks up for a quarter of a second, blinks, and stands outside the ring before
        // the rock is down.
        step(&mut app, foe, ((eta - 0.1) * 60.0) as usize);
        assert!(rocks.iter(&app.world).next().is_some(), "still falling");
        let at = app.world.get::<Transform>(foe).unwrap().translation;
        assert!(
            at.distance(ground) > f64::from(radius),
            "out of the ring of {radius} m: {at}"
        );
        assert_eq!(outcomes(&app, foe), vec![CastOutcome::Released]);
    }

    #[test]
    fn a_magus_blows_back_a_foe_that_comes_at_it_at_a_run() {
        let (mut app, foe, hero) = app();
        magus(&mut app, foe, hero);
        // The hero comes from 12 m at 4.5 m/s. Nothing at that range ...
        let mut gust = None;
        for i in 0..150 {
            let z = -12.0 + 4.5 * (f64::from(i) / 60.0);
            app.world.get_mut::<Transform>(hero).unwrap().translation.z = z.min(-1.0);
            step(&mut app, foe, 1);
            if let Some(c) = app.world.get::<Casting>(foe) {
                gust = Some((c.spell.design.clone(), -z));
                break;
            }
        }
        // ... and inside the cone's reach the gust, at once, with no windup of its body.
        let (design, m) = gust.expect("a gust");
        assert!(
            design.cast == CastType::Cone && design.effects == ["wind"],
            "{design:?}"
        );
        assert!(
            m <= f64::from(foe::GUST_REACH_M) + 0.3 && m > 3.0,
            "from {m} m"
        );
        step(&mut app, foe, 60);
        assert_eq!(outcomes(&app, foe), vec![CastOutcome::Released]);
        // Not twice in a breath, though the hero still stands inside its reach.
        step(&mut app, foe, 120);
        assert_eq!(outcomes(&app, foe).len(), 1);
    }

    #[test]
    fn a_magus_is_a_master_by_default_and_takes_the_mages_numbers() {
        let (name, level) = calling_defaults(Vocation::Magus);
        assert_eq!((name, Rank::of_level(level)), ("Magus", Rank::Master));
        assert_eq!(bestiary_key(Vocation::Magus), "unlicensed_mage");
        // A bolt between great spells is gathered as any master's.
        let w = caster_weapon_for(Vocation::Magus, Rank::Master, 10.0);
        let hexer = caster_weapon_for(Vocation::Hexer, Rank::Master, 10.0);
        assert_eq!(w.windup, hexer.windup);
        assert!(
            (windup_for(Rank::Master, foe::METEOR_SECS) / w.windup - foe::METEOR_SECS / 0.85).abs()
                < 1e-3
        );
    }

    #[test]
    fn a_necromancers_gather_is_the_long_tell() {
        let hexer = caster_weapon_for(Vocation::Hexer, Rank::Journeyman, 10.0);
        let necro = caster_weapon_for(Vocation::Necromancer, Rank::Journeyman, 10.0);
        assert!(necro.windup > hexer.windup * 1.3);
        assert_eq!(calling_defaults(Vocation::Necromancer).0, "Necromancer");
        assert!(Vocation::Necromancer.knits() && !Vocation::Hexer.knits());
    }
}
