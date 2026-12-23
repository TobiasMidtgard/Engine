//! Takedowns from behind as the hero does them (the rules in `engine_rpg::takedowns`).
//!
//! Crouched at someone's back (or by a sleeper), E opens the screen behind them (thief.rs's
//! pockets screen, with the three takedowns over the pockets). Picking one plays the animation
//! module's paired clips (`engine_anim::build::humanoid::Takedown`): the victim stands
//! [`TAKEDOWN_BEHIND`] ahead of the hero (× the hero's height / 1.8), both facing the same way,
//! held where they stand, and both clips start on the same frame.
//!
//! * The move lands at the clip's moment: the choke when the body goes limp (`choke_limp`),
//!   the knockout when the fist comes down (`ko_hit`), the knife when the body is down on its
//!   side (`lethal_down`, so the death's limp body takes over a body already lying), each with
//!   its clip time as the fallback.
//! * Out cold, the body stays in the clip's lying pose ([`TakenDown`]; brews.rs lays limp only
//!   the other senseless), held where it lies, for its hours; when it comes to it gets up
//!   (`get_up_back` from the choke's side, `get_up_front` from the knockout's face, the root
//!   first moved under the hips) and goes back to what it was doing. Killed, it dies as any
//!   body does.
//! * A miss: the knockout's blow still comes down (and glances off). A choke that fails is
//!   broken (`takedown_choke_broken`: the elbow back into the hero's belly, they duck out at
//!   `broke_free`), a knife twisted out of the fist (`takedown_knife_twisted`: the blade drops
//!   at `dagger_dropped`, to the floor if it is a plain one, else only out of the hand); they
//!   step away and turn to face the hero (their root moved [`ESCAPED_TO`] and turned round when
//!   the clip ends) and fight.
//! * A sleeper in their own bed: the hero steps to the bedside ([`SLEEPER_FROM`], turned
//!   [`SLEEPER_TURN`]), and smothers them (`takedown_smother`, out cold at `smother_limp`, left
//!   lying in bed till the night is out, then out of bed, `woke_in_bed`) or stabs them (`takedown_sleeper_lethal`, dead once the body has sagged
//!   still). A bedside against a wall, a sleeper of a potion's (no back to come at), or one
//!   that wakes: the hero turns to them and it lands at once, no clips; the body stays limp
//!   where it lies.
//! * From above ([`crate::above`]): the leap lands the hero at their back ([`start_above`])
//!   and the takedown from behind plays from there. One that fails, or with no room at their
//!   back, lands at once where the hero came down.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::animation::{AnimationEvent, AnimationParams, AnimationTrigger, BodyRequest};
use engine::world::physics::{ColliderShape, PhysicsQueries, QueryFilter};
use engine::world::{MindEffect, MindKind};
use engine_anim::build::humanoid::{
    BROKE_CHOKE, CHOKE_BROKE_FREE_AT, CHOKE_BROKEN_SECS, CHOKE_LIMP_AT, DAGGER_DROPPED_AT,
    DROP_DOWN_AT, DROP_ENDS_AT, DROP_FROM, DROP_HIT_AT, DROP_LETHAL_SECS, DROP_SECS, DROPPED_ON,
    ESCAPED_TO, ESCAPED_TURN, GET_UP_FRONT_HIPS, KNIFE_BROKE_FREE_AT, KNIFE_TWISTED_SECS,
    KO_HIT_AT, KO_LIES_AT, LETHAL_DOWN_AT, OUT_OF_BED_SECS, SLEEP, SLEEPER_FROM,
    SLEEPER_LETHAL_SECS, SLEEPER_SHEATHED_AT, SLEEPER_TURN, SMOTHER_LIMP_AT, SMOTHER_SECS,
    SMOTHERED, STABBED_ASLEEP, STABBED_FROM_ABOVE, TAKEDOWN_BEHIND, TAKEDOWN_CHOKE_BROKEN,
    TAKEDOWN_DROP, TAKEDOWN_DROP_LETHAL, TAKEDOWN_KNIFE_TWISTED, TAKEDOWN_SLEEPER_LETHAL,
    TAKEDOWN_SMOTHER, TWISTED_KNIFE_AWAY, Takedown, WOKE_IN_BED,
};
use engine_npc::days::{Activity, Phase as DayPhase, ResidentState};
use engine_npc::{NpcBrain, NpcOrder, NpcVitals};
use engine_rpg::items::Slot;
use engine_rpg::takedowns::{self, How, Outcome};
use engine_rpg::{Belongings, RpgRecords};
use engine_ui::screens::{self, ScreenRegistry};
use engine_ui::toast::{self, ToastKind};

use crate::flow::hero;
use crate::thief::{POCKETS_SCREEN, Pocketing};

/// The animation's takedown for the rules'.
pub fn clip_of(how: How) -> Takedown {
    match how {
        How::Choke => Takedown::Choke,
        How::Knockout => Takedown::Knockout,
        How::Lethal => Takedown::Lethal,
    }
}

/// A body's height over the clips' 1.8 m.
pub(crate) fn scale(world: &World, e: Entity) -> f32 {
    world
        .get::<BodyRequest>(e)
        .and_then(|b| b.height)
        .map_or(1.0, |h| (h / 1.8).clamp(0.5, 1.5))
}

/// Where the hero's feet stand behind theirs, m (the clips' pair spacing, the hero's size).
pub fn behind_m(world: &World, h: Entity) -> f64 {
    f64::from(TAKEDOWN_BEHIND * scale(world, h))
}

/// The clip's moment the move lands at, and its time in the clip, s.
pub fn land_at(how: How) -> (&'static str, f32) {
    match how {
        How::Choke => ("choke_limp", CHOKE_LIMP_AT),
        How::Knockout => ("ko_hit", KO_HIT_AT),
        How::Lethal => ("lethal_down", LETHAL_DOWN_AT),
    }
}

/// A miss without a clip lands this soon, s.
const MISS_AT: f32 = 0.25;

/// The clips a takedown plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pair {
    /// None: a sleeper of a potion's (no back to come at), a bedside against a wall, a
    /// sleeper that wakes.
    Still,
    /// From behind (a knockout that glances off still brings the blow down, on nobody).
    Behind,
    /// A choke or a knife that failed: they break free, step away and turn.
    BrokeFree,
    /// A sleeper in their own bed: smothered, or stabbed.
    InBed,
    /// Dropped onto from above (`above.rs`): the animation's drop pairs, the hero's knees
    /// onto their back (`takedown_drop`) or the knife down into the shoulder
    /// (`takedown_drop_lethal`), from the last of the fall.
    Above,
}

impl Pair {
    /// The attacker's clip, the victim's (if they play one) and how long the pair runs, s.
    pub fn clips(
        self,
        how: How,
        worked: bool,
    ) -> Option<(&'static str, Option<&'static str>, f32)> {
        match self {
            Pair::Still => None,
            Pair::Behind => {
                let k = clip_of(how);
                Some((k.attacker_clip(), worked.then(|| k.victim_clip()), k.secs()))
            }
            Pair::Above => worked.then_some(match how {
                How::Lethal => (
                    TAKEDOWN_DROP_LETHAL,
                    Some(STABBED_FROM_ABOVE),
                    DROP_LETHAL_SECS,
                ),
                _ => (TAKEDOWN_DROP, Some(DROPPED_ON), DROP_SECS),
            }),
            Pair::BrokeFree => Some(match how {
                How::Lethal => (
                    TAKEDOWN_KNIFE_TWISTED,
                    Some(TWISTED_KNIFE_AWAY),
                    KNIFE_TWISTED_SECS,
                ),
                _ => (TAKEDOWN_CHOKE_BROKEN, Some(BROKE_CHOKE), CHOKE_BROKEN_SECS),
            }),
            Pair::InBed => Some(match how {
                How::Lethal => (
                    TAKEDOWN_SLEEPER_LETHAL,
                    Some(STABBED_ASLEEP),
                    SLEEPER_LETHAL_SECS,
                ),
                _ => (TAKEDOWN_SMOTHER, Some(SMOTHERED), SMOTHER_SECS),
            }),
        }
    }

    /// The clips' moment it lands at (if one marks it) and its time, s.
    pub fn lands(self, how: How) -> (Option<&'static str>, f32) {
        match self {
            Pair::Still => (None, MISS_AT),
            Pair::Behind => {
                let (cue, at) = land_at(how);
                (Some(cue), at)
            }
            // The knees on the back; the knife once the body lies on its face (the death's
            // limp body takes over a body already down).
            Pair::Above => match how {
                How::Lethal => (Some("drop_down"), DROP_DOWN_AT),
                _ => (Some("drop_hit"), DROP_HIT_AT),
            },
            Pair::BrokeFree => (
                Some("broke_free"),
                if how == How::Lethal {
                    KNIFE_BROKE_FREE_AT
                } else {
                    CHOKE_BROKE_FREE_AT
                },
            ),
            Pair::InBed => match how {
                // Once the body has sagged still in the bed (the death's limp body takes over
                // a body lying), before the blade is put away.
                How::Lethal => (None, SLEEPER_SHEATHED_AT - 0.4),
                _ => (Some("smother_limp"), SMOTHER_LIMP_AT),
            },
        }
    }
}

/// Whether `e` sleeps in their own bed (lying there, not stopped on the way to it).
pub fn asleep_in_bed(world: &World, e: Entity) -> bool {
    world
        .get::<ResidentState>(e)
        .is_some_and(|s| s.activity == Activity::Sleep && s.phase == DayPhase::Using)
}

/// Whether `e` lies in their own bed: asleep there, or out cold there.
pub fn in_bed(world: &World, e: Entity) -> bool {
    asleep_in_bed(world, e) || world.get::<TakenDown>(e).is_some_and(|t| t.in_bed)
}

/// Where the hero stands at a sleeper's bedside (feet, world) and the way it faces: the
/// clips' spot in the sleeper's frame (its head toward +Z), the hero's size.
pub fn bedside(world: &World, h: Entity, sleeper: &Transform) -> (DVec3, Vec3) {
    let s = scale(world, h);
    let feet = sleeper.translation + (sleeper.rotation * (SLEEPER_FROM * s)).as_dvec3();
    let face = sleeper.rotation * Quat::from_rotation_y(SLEEPER_TURN.to_radians()) * Vec3::NEG_Z;
    (feet, face.with_y(0.0).normalize_or(Vec3::NEG_Z))
}

/// Whether a body can stand at `feet` (nothing in the way at the hips and the shoulders but
/// the two of them).
pub(crate) fn room_at(world: &World, feet: DVec3, skip: [Entity; 2]) -> bool {
    let Some(q) = world.get_resource::<PhysicsQueries>() else {
        return true;
    };
    let filter = QueryFilter {
        exclude: skip.to_vec(),
        ..Default::default()
    };
    let ball = ColliderShape::Sphere { radius: 0.2 };
    let mut hit = Vec::new();
    for up in [0.75, 1.35] {
        q.0.overlap(
            &ball,
            feet + DVec3::Y * up,
            Quat::IDENTITY,
            &filter,
            &mut hit,
        );
    }
    hit.is_empty()
}

/// A body a takedown left lying in the clip's pose (or limp, a sleeper), held where it lies
/// until it comes to; then it gets up and goes back to its order.
#[derive(Component, Debug, Clone, Copy)]
pub struct TakenDown {
    pub how: How,
    /// In the clip's lying pose (else limp, the brews' way).
    pub lying: bool,
    /// Lying in their own bed (smothered there).
    pub in_bed: bool,
    /// The order they had before they were held.
    pub order: Option<NpcOrder>,
    /// Out cold has taken hold (the potions begin it a tick late).
    pub cold: bool,
}

/// Whether `e` lies in a takedown clip's pose (brews.rs leaves those be).
pub fn lying(world: &World, e: Entity) -> bool {
    world.get::<TakenDown>(e).is_some_and(|t| t.lying)
}

/// A takedown playing.
#[derive(Resource, Debug, Clone)]
pub struct TakingDown {
    pub victim: Entity,
    pub out: Outcome,
    pub t: f32,
    pub landed: bool,
    /// The clips playing.
    pub pair: Pair,
    /// The order the victim had before they were held.
    pub order: Option<NpcOrder>,
    /// The blade is out of the hero's fist (a knife twisted away).
    pub dropped: bool,
    /// The victim has stepped away and turned (a takedown broken).
    pub escaped: bool,
    /// Dropped onto from above.
    pub from_above: bool,
    /// Stood up astride the body as the drop's clip ends (the root moved there).
    pub stood: bool,
}

impl TakingDown {
    /// The clip's moment it lands at (if the clips play), and when, s.
    fn lands(&self) -> (Option<&'static str>, f32) {
        self.pair.lands(self.out.how)
    }

    /// How long the clips run, s.
    fn secs(&self) -> f32 {
        self.pair
            .clips(self.out.how, self.out.worked)
            .map_or(MISS_AT, |c| c.2)
    }

    /// When it lets go, s.
    fn ends(&self) -> f32 {
        self.secs() + 0.3
    }
}

fn trigger(world: &mut World, e: Entity, name: &str) {
    world.write_message(AnimationTrigger {
        entity: e,
        name: name.into(),
    });
}

fn note(world: &mut World, kind: ToastKind, title: &str, text: &str) {
    if world.contains_resource::<ScreenRegistry>() {
        toast::notify(world, kind, "dagger", title, text, 4.5);
    }
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

/// The screen's choice (`rpg.takedown:<how>`): the takedown on whoever's back the screen is at.
pub fn choose(world: &mut World, how: &str) -> Result<(), String> {
    let how = How::parse(how).ok_or("no such takedown")?;
    let p = world
        .get_resource::<Pocketing>()
        .cloned()
        .ok_or("nobody before you")?;
    let h = hero(world).ok_or("no player")?;
    let out = takedowns::resolve(world, h, p.victim, how, p.moment, None)?;
    world.remove_resource::<Pocketing>();
    screens::hide(world, POCKETS_SCREEN, false);
    start(world, h, p.victim, out);
    Ok(())
}

/// Starts a decided takedown: the hero at their back, the victim held, the clips.
pub fn start(world: &mut World, h: Entity, victim: Entity, out: Outcome) {
    begin(world, h, victim, out, false);
}

/// Starts a takedown the hero dropped onto from above as its leap lands (`above.rs`): down at
/// their back if there is room there and it worked, else only turned to them.
pub fn start_above(world: &mut World, h: Entity, victim: Entity, out: Outcome) {
    begin(world, h, victim, out, true);
}

/// Where the hero's feet go for the drop pairs as the fall ends: [`DROP_FROM`] in the victim's
/// frame (at their back), the hero's size.
pub fn drop_feet(world: &World, h: Entity, victim: &Transform) -> DVec3 {
    let off = (victim.rotation * (DROP_FROM * scale(world, h))).with_y(0.0);
    victim.translation + off.as_dvec3()
}

/// Where the hero's feet go at `victim`'s back for the clips (as they stand now).
pub fn behind_feet(world: &World, h: Entity, victim: &Transform) -> DVec3 {
    let face = (victim.rotation * Vec3::NEG_Z)
        .with_y(0.0)
        .normalize_or(Vec3::NEG_Z);
    victim.translation - (face * behind_m(world, h) as f32).as_dvec3()
}

fn begin(world: &mut World, h: Entity, victim: Entity, out: Outcome, above: bool) {
    if world.contains_resource::<TakingDown>() {
        return;
    }
    let Some(vt) = world.get::<Transform>(victim).copied() else {
        return;
    };
    let face = (vt.rotation * Vec3::NEG_Z)
        .with_y(0.0)
        .normalize_or(Vec3::NEG_Z);
    // Which clips: at the bedside of one lying in their bed (asleep, or out cold there), if
    // there is room to stand there; none for a potion's sleeper elsewhere; from behind, or
    // broken free of, for anyone else.
    let mut pair = if above {
        if out.worked { Pair::Above } else { Pair::Still }
    } else if in_bed(world, victim) {
        if out.worked { Pair::InBed } else { Pair::Still }
    } else if takedowns::senseless(world, victim) {
        Pair::Still
    } else if out.worked || out.how == How::Knockout {
        Pair::Behind
    } else {
        Pair::BrokeFree
    };
    let side = bedside(world, h, &vt);
    if pair == Pair::InBed && !room_at(world, side.0, [h, victim]) {
        pair = Pair::Still;
    }
    if pair == Pair::Above && !room_at(world, drop_feet(world, h, &vt), [h, victim]) {
        pair = Pair::Still;
    }
    match pair {
        Pair::Still => {
            // No back to come at: only turned to them.
            let me = world
                .get::<Transform>(h)
                .map_or(vt.translation, |t| t.translation);
            let to = (vt.translation - me).as_vec3().with_y(0.0);
            crate::flow::face(world, h, to.normalize_or(face));
        }
        Pair::InBed => crate::flow::place_hero(world, h, side.0, side.1),
        Pair::Behind | Pair::BrokeFree => {
            let feet = behind_feet(world, h, &vt);
            crate::flow::place_hero(world, h, feet, face);
        }
        // On the ground at their back; the clip's hips start above it, carrying the fall.
        Pair::Above => crate::flow::place_hero(world, h, drop_feet(world, h, &vt), face),
    }
    let clips = pair.clips(out.how, out.worked);
    let secs = clips.map_or(MISS_AT, |c| c.2);
    // Held where they stand (or lie), too slow to turn (until it lands).
    let order = world.get::<NpcBrain>(victim).and_then(|b| b.order);
    if let Some(mut b) = world.get_mut::<NpcBrain>(victim) {
        b.order = Some(NpcOrder::Hold { at: vt.translation });
    }
    world.write_message(MindEffect {
        target: victim,
        kind: MindKind::Calm,
        secs: secs + 0.5,
        source: Some(h),
    });
    // The pair: both clips on this frame.
    if let Some((attacker, theirs, _)) = clips {
        trigger(world, h, attacker);
        if let Some(theirs) = theirs {
            trigger(world, victim, theirs);
        }
    }
    world.insert_resource(TakingDown {
        victim,
        out,
        t: 0.0,
        landed: false,
        pair,
        order,
        dropped: false,
        escaped: false,
        from_above: above,
        stood: false,
    });
}

/// The blade twisted out of the hero's fist: a plain one falls to the floor before them, to
/// be picked up again; one enchanted, cursed, finely made or not their own only falls from
/// the hand (still theirs, to be drawn again). Says which.
fn knocked_from_hand(world: &mut World, h: Entity) -> Option<String> {
    let records = world.get_resource::<RpgRecords>()?;
    let mut bag = world.get::<Belongings>(h)?.clone();
    let (i, stack) = bag.worn_in(records, Slot::MainHand)?;
    let item = stack.item.clone();
    let name = records
        .items
        .get(&item)
        .map_or(item.clone(), |d| d.name.to_lowercase());
    let plain = stack.enchant.is_none() && stack.quality.is_common() && stack.stolen_from.is_none();
    let at = world.get::<Transform>(h).map(|t| {
        let ahead = (t.rotation * Vec3::new(0.12, 0.0, -0.55)).with_y(0.0);
        t.translation - DVec3::Y * 0.9 + ahead.as_dvec3()
    })?;
    if plain {
        bag.stacks[i].count -= 1;
        if bag.stacks[i].count == 0 {
            bag.stacks.remove(i);
        }
        bag.dirty = true;
        world.entity_mut(h).insert(bag);
        let _ = engine::core::registry::call_api(
            world,
            "rpg.spawn_item",
            serde_json::json!({"item": item, "at": [at.x, at.y, at.z]}),
        );
        Some(format!("Your {name} is on the floor."))
    } else {
        let records = world.resource::<RpgRecords>().clone();
        bag.unequip(&records, None, Some(Slot::MainHand)).ok()?;
        world.entity_mut(h).insert(bag);
        Some(format!("Your {name} is out of your hand."))
    }
}

/// The victim of a broken takedown has stepped away and turned to face the hero: its root
/// goes where its clip left it.
fn escaped(world: &mut World, victim: Entity) {
    let s = scale(world, victim);
    let Some(mut t) = world.get_mut::<Transform>(victim) else {
        return;
    };
    let away = (t.rotation * (ESCAPED_TO * s)).with_y(0.0);
    t.translation += away.as_dvec3();
    t.rotation *= Quat::from_rotation_y(ESCAPED_TURN.to_radians());
    let at = t.translation;
    if let Some(mut b) = world.get_mut::<NpcBrain>(victim)
        && matches!(b.order, Some(NpcOrder::Hold { .. }))
    {
        b.order = Some(NpcOrder::Hold { at });
    }
}

/// The hero as the drop's clip ends: its root moved to where the clip has it standing
/// ([`DROP_ENDS_AT`], its frame, its size).
fn stand_astride(world: &mut World, h: Entity) {
    let s = scale(world, h);
    let Some(t) = world.get::<Transform>(h).copied() else {
        return;
    };
    let face = crate::flow::facing(world, h);
    let step = Quat::from_rotation_arc(Vec3::NEG_Z, face) * (DROP_ENDS_AT * s);
    let feet = t.translation - DVec3::Y * 0.95 + step.with_y(0.0).as_dvec3();
    crate::flow::place_hero(world, h, feet, face);
}

/// Lands it: the rules' consequences, and the word.
fn land(world: &mut World, h: Entity, td: &TakingDown) {
    takedowns::land(world, h, td.victim, &td.out);
    let name = name_of(world, td.victim);
    let o = &td.out.odds;
    let heard = match o.noise {
        "quiet" => "Nobody heard it.".to_string(),
        n => format!(
            "{} carried {} m.",
            crate::thief::first_up(n.to_string()),
            o.noise_m
        ),
    };
    if td.out.worked {
        match td.out.how {
            How::Lethal => note(
                world,
                ToastKind::Bad,
                &format!("{name} is dead"),
                &format!("Killed with {}. {heard}", o.with),
            ),
            how => {
                let hours = td.out.hours.round().max(1.0);
                let what = if how == How::Choke {
                    "Choked".to_string()
                } else {
                    format!("Struck down with {}", o.with)
                };
                note(
                    world,
                    ToastKind::Good,
                    &format!("{name} is out cold"),
                    &format!("{what}: out for about {hours} hours. {heard}"),
                )
            }
        }
    } else {
        let title = match td.out.how {
            _ if td.from_above => format!("{name} heard you coming"),
            How::Choke => format!("{name} broke your hold"),
            How::Knockout => "The blow glanced off".to_string(),
            How::Lethal => format!("{name} twisted away"),
        };
        note(world, ToastKind::Bad, &title, "They know it was you.");
    }
}

/// Lands the move, and lays a body it left out cold where it lies.
fn land_and_lay(world: &mut World, h: Entity, td: &TakingDown) {
    land(world, h, td);
    if td.out.worked
        && td.out.how != How::Lethal
        && let Ok(mut v) = world.get_entity_mut(td.victim)
    {
        v.insert(TakenDown {
            how: td.out.how,
            lying: td.pair != Pair::Still,
            in_bed: td.pair == Pair::InBed,
            order: td.order,
            cold: false,
        });
    }
}

/// Ends a takedown at once (the tour's cut to later): landed if it hadn't yet, the body left
/// out cold where it lies.
pub fn finish_now(world: &mut World) {
    let Some(td) = world.get_resource::<TakingDown>().cloned() else {
        return;
    };
    if let Some(h) = hero(world)
        && !td.landed
    {
        land_and_lay(world, h, &td);
    }
    world.remove_resource::<TakingDown>();
    crate::acts::cut(world);
}

/// The move playing: lands at the clip's moment or its time, then lets go; a body left out
/// cold stays held where it lies (`Update`).
pub(crate) fn play(world: &mut World, mut seen: Local<MessageCursor<AnimationEvent>>) {
    let evs: Vec<AnimationEvent> = world
        .get_resource::<Messages<AnimationEvent>>()
        .map(|m| seen.read(m).cloned().collect())
        .unwrap_or_default();
    let Some(mut td) = world.get_resource::<TakingDown>().cloned() else {
        return;
    };
    let Some(h) = hero(world) else {
        world.remove_resource::<TakingDown>();
        return;
    };
    td.t += world.resource::<Time>().delta_secs();
    let (cue, at) = td.lands();
    let cued = cue.is_some_and(|c| {
        evs.iter()
            .any(|e| (e.entity == h || e.entity == td.victim) && e.name == c)
    });
    if !td.landed && (cued || td.t >= at) {
        td.landed = true;
        land_and_lay(world, h, &td);
    }
    // A knife twisted away: out of the fist at the clip's moment.
    if td.pair == Pair::BrokeFree && td.out.how == How::Lethal && !td.dropped {
        let cued = evs
            .iter()
            .any(|e| (e.entity == h || e.entity == td.victim) && e.name == "dagger_dropped");
        if cued || td.t >= DAGGER_DROPPED_AT + 0.1 {
            td.dropped = true;
            if let Some(line) = knocked_from_hand(world, h) {
                note(world, ToastKind::Bad, "Disarmed", &line);
            }
        }
    }
    // Broken free: stepped away and turned once the clip is done.
    if td.pair == Pair::BrokeFree && !td.escaped && td.t >= td.secs() {
        td.escaped = true;
        escaped(world, td.victim);
    }
    // Dropped on: the hero stands astride the body where the clip left it.
    if td.pair == Pair::Above && !td.stood && td.t >= td.secs() {
        td.stood = true;
        stand_astride(world, h);
    }
    if td.t >= td.ends() || world.get_entity(td.victim).is_err() {
        // Out cold: held where they lie until they come to (see `come_to`).
        if world.get::<TakenDown>(td.victim).is_none()
            && let Some(mut b) = world.get_mut::<NpcBrain>(td.victim)
            && matches!(b.order, Some(NpcOrder::Hold { .. }))
        {
            b.order = td.order;
        }
        world.remove_resource::<TakingDown>();
        return;
    }
    world.insert_resource(td);
}

/// Whether `e` is down for good (dead, or out of the fight).
fn dead(world: &World, e: Entity) -> bool {
    world.get::<NpcVitals>(e).is_some_and(|v| v.downed)
        || world
            .get::<engine_rpg::Vitals>(e)
            .is_some_and(|v| v.down || v.health <= 0.0)
}

/// Bodies a takedown left out cold come to when the hours are up (or a blow wakes them): up
/// from the clip's lying pose, and back to their order (`Update`).
pub(crate) fn come_to(world: &mut World) {
    let bodies: Vec<(Entity, TakenDown)> = world
        .query::<(Entity, &TakenDown)>()
        .iter(world)
        .map(|(e, t)| (e, *t))
        .collect();
    for (e, mut td) in bodies {
        let cold = engine_rpg::potions::has(world, e, "out_cold");
        if cold && !td.cold {
            td.cold = true;
            world.entity_mut(e).insert(td);
            continue;
        }
        if cold || !td.cold || world.contains_resource::<TakingDown>() {
            continue;
        }
        // Out cold in bed is as good as asleep there: they lie on until the night is over.
        if td.in_bed && asleep_in_bed(world, e) {
            continue;
        }
        world.entity_mut(e).remove::<TakenDown>();
        if dead(world, e) {
            continue;
        }
        // Tied while out (bound.rs): they come to where they lie, and lie on.
        if crate::bound::bound(world, e) {
            crate::bound::came_to(world, e);
            continue;
        }
        if td.in_bed {
            // Awake and out of bed, held until the clip has them standing.
            rouse_from_bed(world, e, td.order);
            continue;
        }
        if td.lying && crate::helped::sits_up(world, e) {
            // Shaken awake by a mate (helped.rs): they come to sitting where they lie, slumped
            // with a hand to the head, the root moved as the clip is made from.
            use engine_anim::build::humanoid::{COME_TO_SITTING, SIT_UP_MOVE, SLUMPED};
            let from = usize::from(td.how == How::Knockout);
            let s = scale(world, e);
            if let Some(mut t) = world.get_mut::<Transform>(e) {
                let d = (t.rotation * (SIT_UP_MOVE[from] * s)).with_y(0.0);
                t.translation += d.as_dvec3();
            }
            let mut p = world.get::<AnimationParams>(e).cloned().unwrap_or_default();
            p.set(SLUMPED, 1.0);
            world.entity_mut(e).insert(p);
            trigger(world, e, COME_TO_SITTING);
        } else if td.lying {
            get_up(world, e, td.how == How::Knockout);
        }
        if let Some(mut b) = world.get_mut::<NpcBrain>(e)
            && matches!(b.order, Some(NpcOrder::Hold { .. }))
        {
            b.order = td.order;
        }
    }
}

/// One lying in a takedown's pose gets up: from their face (a knockout's, the root moved under
/// the hips first, which lie ahead of the feet) or from their side.
pub(crate) fn get_up(world: &mut World, e: Entity, face_down: bool) {
    let up = if face_down {
        let s = scale(world, e);
        if let Some(mut t) = world.get_mut::<Transform>(e) {
            let ahead = Vec3::new(0.0, 0.0, KO_LIES_AT.z - GET_UP_FRONT_HIPS.z) * s;
            let d = (t.rotation * ahead).with_y(0.0);
            t.translation += d.as_dvec3();
        }
        "get_up_front"
    } else {
        "get_up_back"
    };
    trigger(world, e, up);
}

/// Someone getting out of bed as the animation's `get_out_of_bed` plays: held for
/// [`OUT_OF_BED_SECS`] (it ends standing on the bed's own spot, facing the way they lay), then
/// back to their order.
#[derive(Component, Debug, Clone, Copy)]
pub struct OutOfBed {
    pub t: f32,
    pub order: Option<NpcOrder>,
}

/// Someone out cold in their bed comes round: awake and out of bed (`woke_in_bed`, `sleep`
/// let go with it).
pub fn rouse_from_bed(world: &mut World, e: Entity, order: Option<NpcOrder>) {
    let mut p = world.get::<AnimationParams>(e).cloned().unwrap_or_default();
    p.set(SLEEP, 0.0);
    world.entity_mut(e).insert((p, OutOfBed { t: 0.0, order }));
    trigger(world, e, WOKE_IN_BED);
}

/// Out of bed when the clip ends: the order back (`Update`).
pub(crate) fn out_of_bed(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let all: Vec<(Entity, OutOfBed)> = world
        .query::<(Entity, &OutOfBed)>()
        .iter(world)
        .map(|(e, o)| (e, *o))
        .collect();
    for (e, mut o) in all {
        o.t += dt;
        // The clip's fade in, then the clip.
        if o.t < OUT_OF_BED_SECS + 0.5 {
            world.entity_mut(e).insert(o);
            continue;
        }
        world.entity_mut(e).remove::<OutOfBed>();
        if let Some(mut b) = world.get_mut::<NpcBrain>(e)
            && matches!(b.order, Some(NpcOrder::Hold { .. }))
        {
            b.order = o.order;
        }
    }
}

/// The tour's takedown on `victim`: from behind, and sure to work.
pub fn tour(world: &mut World, victim: Entity, how: How) {
    let Some(h) = hero(world) else { return };
    let m = engine_rpg::thievery::Moment {
        behind: true,
        ..crate::thief::moment(world, h, victim)
    };
    match takedowns::resolve(world, h, victim, how, m, Some(0.0)) {
        Ok(out) => start(world, h, victim, out),
        Err(why) => tracing::warn!("tour: takedown: {why}"),
    }
}

/// The tour's takedown on `victim` that goes wrong: from behind, and sure to fail.
pub fn tour_miss(world: &mut World, victim: Entity, how: How) {
    let Some(h) = hero(world) else { return };
    let m = engine_rpg::thievery::Moment {
        behind: true,
        ..crate::thief::moment(world, h, victim)
    };
    match takedowns::resolve(world, h, victim, how, m, Some(0.999)) {
        Ok(out) => start(world, h, victim, out),
        Err(why) => tracing::warn!("tour: takedown: {why}"),
    }
}

/// Whether a takedown is playing (the hands busy).
pub fn busy(world: &World) -> bool {
    world.contains_resource::<TakingDown>()
}

/// How often the out cold are told to the NPC module, s.
const SENSELESS_EVERY_S: f32 = 0.5;

/// Who the rules keep out cold or asleep (a takedown's, a potion's), or hidden in a chest, carry
/// the NPC module's `Senseless` while it lasts: no shout or shot rouses them, only a blow
/// (`Update`, every [`SENSELESS_EVERY_S`]).
fn keep_senseless(world: &mut World, mut next: Local<f32>) {
    *next -= world.resource::<Time>().delta_secs();
    if *next > 0.0 {
        return;
    }
    *next = SENSELESS_EVERY_S;
    let folk: Vec<(Entity, bool)> = world
        .query_filtered::<(Entity, Has<engine_npc::minds::Senseless>), With<NpcBrain>>()
        .iter(world)
        .collect();
    for (e, has) in folk {
        let want = takedowns::senseless(world, e) || crate::bodies::hidden(world, e);
        if want && !has {
            world.entity_mut(e).insert(engine_npc::minds::Senseless);
        } else if !want && has {
            world.entity_mut(e).remove::<engine_npc::minds::Senseless>();
        }
    }
}

pub fn register(app: &mut App) {
    app.add_systems(Update, (play, come_to, out_of_bed, keep_senseless).chain());
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::registry::call_api;
    use engine::core::time::TimeSource;
    use engine_anim::build::humanoid::DROP_HEIGHT;
    use engine_rpg::thievery::Moment;
    use serde_json::json;

    fn app() -> (App, Entity, Entity) {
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
        register(&mut app);
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                engine::world::Interactor,
                crate::Hero,
                Transform::from_translation(DVec3::new(2.0, 0.95, 2.0)),
            ))
            .id();
        call_api(
            &mut app.world,
            "rpg.new_character",
            json!({"name": "Wren", "origin": "valley_hand", "points": ["strength", "agility"],
                   "keepsake": "nothing"}),
        )
        .unwrap();
        // Facing +X (their -Z turned to +X).
        let v = app
            .world
            .spawn((
                Name::new("Joss"),
                Transform::from_translation(DVec3::new(0.0, 0.0, 0.0))
                    .with_rotation(Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2)),
                engine_rpg::Vitals::default(),
                engine_rpg::Belongings::default(),
                NpcBrain::default(),
            ))
            .id();
        app.update();
        (app, h, v)
    }

    fn triggers(app: &App) -> Vec<(Entity, String)> {
        let m = app.world.resource::<Messages<AnimationTrigger>>();
        m.get_cursor()
            .read(m)
            .map(|t| (t.entity, t.name.clone()))
            .collect()
    }

    fn sure(app: &App, h: Entity, v: Entity, how: How, roll: f32) -> Outcome {
        let m = Moment {
            aware: 0.1,
            asleep: false,
            behind: true,
            light: 0.2,
        };
        takedowns::resolve(&app.world, h, v, how, m, Some(roll)).unwrap()
    }

    /// A choke steps the hero in at their back (the clips' spacing) facing the way they face,
    /// starts both clips on one frame, holds them, and leaves them out cold in the clip's
    /// lying pose when the body goes limp; held there until they come to, then up from their
    /// back and free.
    #[test]
    fn a_choke_from_behind_holds_them_and_puts_them_out() {
        let (mut app, h, v) = app();
        let out = sure(&app, h, v, How::Choke, 0.0);
        start(&mut app.world, h, v, out);
        let t = triggers(&app);
        assert!(t.contains(&(h, "takedown_choke".into())), "{t:?}");
        assert!(t.contains(&(v, "choked".into())), "{t:?}");
        app.update();
        let feet = app.world.get::<Transform>(h).unwrap().translation - DVec3::Y * 0.95;
        assert!(
            (feet - DVec3::new(-f64::from(TAKEDOWN_BEHIND), 0.0, 0.0)).length() < 0.05,
            "{feet}"
        );
        let f = crate::flow::facing(&app.world, h);
        assert!(f.dot(Vec3::X) > 0.99, "{f}");
        assert!(matches!(
            app.world.get::<NpcBrain>(v).unwrap().order,
            Some(NpcOrder::Hold { .. })
        ));
        assert!(!engine_rpg::potions::has(&app.world, v, "out_cold"));
        let at = land_at(How::Choke).1;
        app.update_n((at / 0.05) as usize + 2);
        assert!(engine_rpg::potions::has(&app.world, v, "out_cold"));
        assert!(lying(&app.world, v));
        app.update_n(((How::Choke.secs() - at) / 0.05) as usize + 10);
        assert!(!busy(&app.world));
        // Still held where they lie while out cold.
        assert!(matches!(
            app.world.get::<NpcBrain>(v).unwrap().order,
            Some(NpcOrder::Hold { .. })
        ));
        engine_rpg::potions::end(&mut app.world, v, "out_cold");
        app.update();
        app.update();
        assert!(app.world.get::<TakenDown>(v).is_none());
        assert!(app.world.get::<NpcBrain>(v).unwrap().order.is_none());
    }

    /// A knockout that glances off still brings the blow down (the hero's clip, not theirs)
    /// and lands at the blow; a failed choke is broken (both clips) and lands when they duck
    /// out, then they step away and turn round. Neither leaves a body down, and both let
    /// them go.
    #[test]
    fn a_miss_is_broken_free_of_and_lets_them_go() {
        let (mut app, h, v) = app();
        let out = sure(&app, h, v, How::Knockout, 0.999);
        assert!(!out.worked);
        start(&mut app.world, h, v, out);
        let t = triggers(&app);
        assert!(t.contains(&(h, "takedown_knockout".into())), "{t:?}");
        assert!(!t.iter().any(|(e, _)| *e == v), "{t:?}");
        app.update_n((KO_HIT_AT / 0.05) as usize + 2);
        assert!(app.world.resource::<TakingDown>().landed);
        app.update_n(40);
        assert!(!busy(&app.world));
        assert!(app.world.get::<TakenDown>(v).is_none());
        assert!(app.world.get::<NpcBrain>(v).unwrap().order.is_none());

        let was = *app.world.get::<Transform>(v).unwrap();
        let out = sure(&app, h, v, How::Choke, 0.999);
        start(&mut app.world, h, v, out);
        let t = triggers(&app);
        assert!(t.contains(&(h, TAKEDOWN_CHOKE_BROKEN.into())), "{t:?}");
        assert!(t.contains(&(v, BROKE_CHOKE.into())), "{t:?}");
        assert_eq!(app.world.resource::<TakingDown>().pair, Pair::BrokeFree);
        app.update_n((CHOKE_BROKE_FREE_AT / 0.05) as usize - 3);
        assert!(
            !app.world.resource::<TakingDown>().landed,
            "not before they duck out"
        );
        app.update_n(5);
        assert!(app.world.resource::<TakingDown>().landed);
        assert!(!engine_rpg::potions::has(&app.world, v, "out_cold"));
        app.update_n(((CHOKE_BROKEN_SECS - CHOKE_BROKE_FREE_AT) / 0.05) as usize + 10);
        assert!(!busy(&app.world));
        // Stepped away the way they faced, and turned round to face the hero.
        let now = *app.world.get::<Transform>(v).unwrap();
        let moved = (now.translation - was.translation).as_vec3();
        let ahead = was.rotation * Vec3::NEG_Z;
        assert!((moved.dot(ahead) - 0.8).abs() < 0.05, "{moved}");
        let f = now.rotation * Vec3::NEG_Z;
        assert!(f.dot(ahead) < -0.99, "{f}");
        assert!(app.world.get::<NpcBrain>(v).unwrap().order.is_none());
    }

    /// A knife twisted away: both clips, and the plain dagger out of the hero's fist and on
    /// the floor before them at the clip's moment.
    #[test]
    fn a_knife_twisted_away_puts_the_dagger_on_the_floor() {
        let (mut app, h, v) = app();
        call_api(&mut app.world, "rpg.give", json!({"item": "dirk"})).unwrap();
        call_api(&mut app.world, "rpg.equip", json!({"item": "dirk"})).unwrap();
        app.update();
        let records = app.world.resource::<RpgRecords>().clone();
        let worn = |app: &App| {
            app.world
                .get::<Belongings>(h)
                .unwrap()
                .main_hand(&records)
                .map(|d| d.id.clone())
        };
        assert_eq!(worn(&app).as_deref(), Some("dirk"));
        let out = sure(&app, h, v, How::Lethal, 0.999);
        assert!(!out.worked);
        start(&mut app.world, h, v, out);
        let t = triggers(&app);
        assert!(t.contains(&(h, TAKEDOWN_KNIFE_TWISTED.into())), "{t:?}");
        assert!(t.contains(&(v, TWISTED_KNIFE_AWAY.into())), "{t:?}");
        app.update_n((DAGGER_DROPPED_AT / 0.05) as usize + 4);
        assert!(app.world.resource::<TakingDown>().dropped);
        assert_eq!(worn(&app), None);
        assert_eq!(app.world.get::<Belongings>(h).unwrap().count("dirk"), 0);
        let on_floor = app
            .world
            .query::<&engine_rpg::WorldItem>()
            .iter(&app.world)
            .any(|p| p.item == "dirk");
        assert!(on_floor);
        app.update_n(60);
        assert!(!busy(&app.world));
    }

    /// A sleeper in their own bed: the hero at the bedside facing the bed, both clips on one
    /// frame, out cold when the body goes limp and left lying in bed while the night lasts.
    #[test]
    fn a_sleeper_in_bed_is_smothered_at_the_bedside() {
        let (mut app, h, v) = app();
        let mut st = ResidentState::default();
        st.activity = Activity::Sleep;
        st.phase = DayPhase::Using;
        app.world.entity_mut(v).insert(st);
        let m = Moment {
            aware: 0.0,
            asleep: true,
            behind: false,
            light: 0.1,
        };
        let out = takedowns::resolve(&app.world, h, v, How::Choke, m, Some(0.0)).unwrap();
        assert!(out.worked);
        start(&mut app.world, h, v, out);
        let t = triggers(&app);
        assert!(t.contains(&(h, TAKEDOWN_SMOTHER.into())), "{t:?}");
        assert!(t.contains(&(v, SMOTHERED.into())), "{t:?}");
        app.update();
        // The bedside: the clips' spot in the sleeper's frame, facing the bed.
        let vt = *app.world.get::<Transform>(v).unwrap();
        let (spot, face) = bedside(&app.world, h, &vt);
        let feet = app.world.get::<Transform>(h).unwrap().translation - DVec3::Y * 0.95;
        assert!((feet - spot).length() < 0.05, "{feet} {spot}");
        let f = crate::flow::facing(&app.world, h);
        assert!(f.dot(face) > 0.99, "{f} {face}");
        let to_bed = (vt.translation - feet).as_vec3().with_y(0.0).normalize();
        assert!(f.dot(to_bed) > 0.5, "facing the bed: {f} {to_bed}");
        app.update_n((SMOTHER_LIMP_AT / 0.05) as usize + 2);
        assert!(engine_rpg::potions::has(&app.world, v, "out_cold"));
        let td = *app.world.get::<TakenDown>(v).unwrap();
        assert!(td.lying && td.in_bed);
        app.update_n(((SMOTHER_SECS - SMOTHER_LIMP_AT) / 0.05) as usize + 10);
        assert!(!busy(&app.world));
        // Come to while the night lasts: lying on in bed, held.
        engine_rpg::potions::end(&mut app.world, v, "out_cold");
        app.update_n(3);
        assert!(app.world.get::<TakenDown>(v).is_some());
        // Morning: awake and out of bed, held until the clip has them standing on the bed's
        // own spot (the root unmoved), then free.
        let bed = *app.world.get::<Transform>(v).unwrap();
        app.world.get_mut::<ResidentState>(v).unwrap().activity = Activity::Work;
        app.update_n(2);
        assert!(app.world.get::<TakenDown>(v).is_none());
        let t = triggers(&app);
        assert!(t.contains(&(v, WOKE_IN_BED.into())), "{t:?}");
        assert_eq!(app.world.get::<AnimationParams>(v).unwrap().get(SLEEP), 0.0);
        assert!(matches!(
            app.world.get::<NpcBrain>(v).unwrap().order,
            Some(NpcOrder::Hold { .. })
        ));
        app.update_n((OUT_OF_BED_SECS / 0.05) as usize);
        assert!(app.world.get::<OutOfBed>(v).is_some(), "still getting up");
        app.update_n((0.5 / 0.05) as usize + 2);
        assert!(app.world.get::<OutOfBed>(v).is_none());
        let up = *app.world.get::<Transform>(v).unwrap();
        assert!((up.translation - bed.translation).length() < 1e-6);
        let turned = bed.rotation.angle_between(up.rotation);
        assert!(turned < 0.01, "{turned}");
        assert!(app.world.get::<NpcBrain>(v).unwrap().order.is_none());
    }

    /// The pairs' clips and moments.
    #[test]
    fn each_pair_plays_its_clips_and_lands_at_its_moment() {
        assert_eq!(Pair::Still.clips(How::Choke, true), None);
        assert_eq!(Pair::Still.lands(How::Lethal), (None, MISS_AT));
        assert_eq!(
            Pair::Behind.clips(How::Knockout, false),
            Some(("takedown_knockout", None, Takedown::Knockout.secs()))
        );
        assert_eq!(
            Pair::BrokeFree.lands(How::Lethal),
            (Some("broke_free"), KNIFE_BROKE_FREE_AT)
        );
        assert_eq!(
            Pair::InBed.clips(How::Knockout, true).map(|c| c.0),
            Some(TAKEDOWN_SMOTHER)
        );
        assert_eq!(
            Pair::InBed.clips(How::Lethal, true).map(|c| c.1),
            Some(Some(STABBED_ASLEEP))
        );
        let (cue, at) = Pair::InBed.lands(How::Lethal);
        assert!(cue.is_none() && at < SLEEPER_LETHAL_SECS && at > 1.5);
        assert_eq!(
            Pair::Above.clips(How::Knockout, true),
            Some((TAKEDOWN_DROP, Some(DROPPED_ON), DROP_SECS))
        );
        assert_eq!(
            Pair::Above.clips(How::Lethal, true),
            Some((
                TAKEDOWN_DROP_LETHAL,
                Some(STABBED_FROM_ABOVE),
                DROP_LETHAL_SECS
            ))
        );
        assert_eq!(Pair::Above.clips(How::Knockout, false), None);
        assert_eq!(
            Pair::Above.lands(How::Knockout),
            (Some("drop_hit"), DROP_HIT_AT)
        );
        assert_eq!(
            Pair::Above.lands(How::Lethal),
            (Some("drop_down"), DROP_DOWN_AT)
        );
    }

    /// Dropped onto from above: the leap flies the hero from over them down over their back,
    /// the hips as high as the drop's clip starts them; the drop pair plays from there, the
    /// landing a thud, and the hero stands astride the body where the clip leaves it.
    #[test]
    fn a_drop_from_above_lands_at_their_back_and_plays_the_takedown_from_there() {
        let (mut app, h, v) = app();
        crate::above::register(&mut app);
        let start_at = DVec3::new(0.5, 4.95, 1.0);
        app.world.get_mut::<Transform>(h).unwrap().translation = start_at;
        crate::above::tour(&mut app.world, v, How::Knockout);
        assert!(crate::above::busy(&app.world));
        let d = app.world.resource::<crate::above::Dropping>().clone();
        assert!(d.out.worked);
        assert_eq!(d.out.odds.noise, "a thud", "the landing is heard");
        app.update();
        let mid = app.world.get::<Transform>(h).unwrap().translation;
        assert!(
            mid.y < start_at.y + crate::above::HOP + 0.01 && mid != start_at,
            "{mid}"
        );
        assert!(!busy(&app.world), "still in the air");
        let vt = *app.world.get::<Transform>(v).unwrap();
        let down = drop_feet(&app.world, h, &vt);
        let mut frames = 1;
        let mut last = mid;
        while !busy(&app.world) && frames < 40 {
            last = app.world.get::<Transform>(h).unwrap().translation;
            app.update();
            frames += 1;
        }
        // The leap's last frame: over where it lands, the clip's height up.
        let high = down + DVec3::Y * (0.95 + f64::from(DROP_HEIGHT));
        assert!((last - high).length() < 0.6, "{last} vs {high}");
        assert!(busy(&app.world), "landed: the takedown plays");
        assert!(!crate::above::busy(&app.world));
        let flown = frames as f32 * 0.05;
        assert!((flown - d.total).abs() < 0.11, "{flown} vs {}", d.total);
        assert_eq!(app.world.resource::<TakingDown>().pair, Pair::Above);
        let t = triggers(&app);
        assert!(t.contains(&(h, TAKEDOWN_DROP.into())), "{t:?}");
        assert!(t.contains(&(v, DROPPED_ON.into())), "{t:?}");
        let feet = app.world.get::<Transform>(h).unwrap().translation - DVec3::Y * 0.95;
        assert!(
            (feet - down).length() < 0.05,
            "at their back: {feet} {down}"
        );
        let back = (vt.rotation * DROP_FROM).as_dvec3();
        assert!((feet - vt.translation - back).length() < 0.05, "{feet}");
        app.update_n((DROP_HIT_AT / 0.05) as usize + 3);
        assert!(engine_rpg::potions::has(&app.world, v, "out_cold"));
        assert!(lying(&app.world, v));
        // The clip done: standing astride the body, ahead of where it came down.
        app.update_n(((DROP_SECS - DROP_HIT_AT) / 0.05) as usize + 2);
        let stood = app.world.get::<Transform>(h).unwrap().translation - DVec3::Y * 0.95;
        let f = crate::flow::facing(&app.world, h);
        let want = feet + (Quat::from_rotation_arc(Vec3::NEG_Z, f) * DROP_ENDS_AT).as_dvec3();
        assert!((stood - want).length() < 0.05, "{stood} vs {want}");
    }

    /// A miss from above: no clips, it lands at once, and they are let go.
    #[test]
    fn a_drop_from_above_that_fails_lands_where_it_came_down() {
        let (mut app, h, v) = app();
        let out = sure(&app, h, v, How::Knockout, 0.999);
        start_above(&mut app.world, h, v, out);
        assert_eq!(app.world.resource::<TakingDown>().pair, Pair::Still);
        assert!(
            triggers(&app)
                .iter()
                .all(|(_, n)| !n.starts_with("takedown_"))
        );
        app.update_n((MISS_AT / 0.05) as usize + 12);
        assert!(!busy(&app.world));
        assert!(app.world.get::<TakenDown>(v).is_none());
    }
}
