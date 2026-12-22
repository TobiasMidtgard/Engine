//! What spells do to minds: [`engine_world::MindEffect`] (magic sends it) taken in as a
//! [`Spellbound`] on the NPC or animal it targets.
//!
//! - **Fear**: a fighter drops everything and runs from the source ([`NpcAction::Flee`]); an
//!   animal bolts from it as from a shot.
//! - **Calm**: no aggression. A fighter forgets its enemies and goes about its business, an
//!   animal settles; being hurt ends it at once.
//! - **Veil**: unseen. Nothing sees the body (it can still be heard, felt and, by animals,
//!   smelled); [`engine_world::Statuses::veil`] does the same for anyone magic veils,
//!   the player included.
//! - **Command { side }**: a fighter fights for that side. Its faction is that side's until the
//!   effect ends (it leaves its squad meanwhile), so the side's foes are its foes and the
//!   side's members its friends, for everyone (magic and other modules read [`Faction`] too).
//! - **Frenzy**: a fighter attacks whoever is nearest, friend or foe: it gets a faction of its
//!   own for the time, hostile to all, and stops taking cover or falling back.
//!
//! - **Sleep**: drugged or spellbound sleep. It drops what it is doing and sinks down where it
//!   stands (param `downed`: the collapse onto its back, then lying still), sees and hears
//!   nothing ([`Spellbound::asleep`] stops perception and the fighter's brain, a resident is
//!   held where it lies), and wakes when the time runs out, on any blow, or on a shout: a
//!   loud noise ([`ROUSE_LOUD`] m or more) within half its reach, or anyone calling out within
//!   [`ROUSE_NEAR_M`]. Waking, it gets up off its back (`downed` down) and stands a moment,
//!   dazed, before it goes on ([`WAKE_S`]; story word `woke`). A body the game holds
//!   ([`crate::agent::NpcOrder::Hold`], a takedown's out-cold) is left lying as the game has
//!   it: no collapse and no get-up from here.
//!
//! Durations run on world time (a spell lasts as long whoever it is cast on).

use engine_core::prelude::*;
use engine_world::animation::AnimationParams;
use engine_world::{DamageEvent, DamageKind, MindEffect, MindKind};

use crate::agent::{Npc, NpcBrain, NpcClock};
use crate::faction::{Faction, Squad};
use crate::wildlife::{AnimalMind, AnimalState};

/// First faction id given to frenzied fighters, each its own (hostile to every other); also
/// the first squad id given to fighters a spell takes from their squad.
pub const FRENZY_FACTIONS: u32 = 0xF2E0_0000;

/// A blow this soon after a calm takes hold was already on its way: it doesn't break it (s).
const CALM_GRACE: f64 = 1.0;

/// Veil at or above this hides a body from sight; below it, it is spotted that much slower.
pub const VEIL_UNSEEN: f32 = 0.5;

/// What spells are doing to this mind. Times are world seconds the effect lasts until.
#[derive(Component, Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Spellbound {
    pub fear_until: f64,
    /// What it fears: who cast it (followed while it can be seen), else where it was cast.
    #[serde(skip)]
    pub fear_of: Option<Entity>,
    pub fear_at: DVec3,
    pub calm_until: f64,
    /// When the calm took hold (a blow already falling then doesn't break it).
    pub calm_from: f64,
    pub veil_until: f64,
    pub command: Option<(u32, f64)>,
    pub frenzy_until: f64,
    /// Asleep until then (from `sleep_from`), and getting up till `wake_until`.
    pub sleep_until: f64,
    pub sleep_from: f64,
    pub wake_until: f64,
    /// It was laid down by this module (not held lying by the game).
    #[serde(skip)]
    pub laid: bool,
    /// The faction and squad it had before Command or Frenzy took it over.
    own: Option<(Faction, Option<Squad>)>,
    /// Its faction while frenzied.
    frenzy_faction: Option<Faction>,
}

impl Spellbound {
    pub fn afraid(&self, now: f64) -> bool {
        now < self.fear_until
    }
    pub fn calm(&self, now: f64) -> bool {
        now < self.calm_until
    }
    pub fn veiled(&self, now: f64) -> bool {
        now < self.veil_until
    }
    pub fn frenzied(&self, now: f64) -> bool {
        now < self.frenzy_until
    }
    /// Asleep: blind, deaf and still.
    pub fn asleep(&self, now: f64) -> bool {
        now < self.sleep_until
    }
    /// Asleep, or still getting up from it: it does nothing of its own.
    pub fn out(&self, now: f64) -> bool {
        now < self.sleep_until.max(self.wake_until)
    }
    /// The side it fights for while commanded.
    pub fn commanded(&self, now: f64) -> Option<u32> {
        self.command.filter(|c| now < c.1).map(|c| c.0)
    }
    /// The faction it had of its own, if a spell has taken it over.
    pub fn own_faction(&self) -> Option<Faction> {
        self.own.map(|o| o.0)
    }
    /// Anything still running.
    fn active(&self, now: f64) -> bool {
        self.afraid(now)
            || self.calm(now)
            || self.veiled(now)
            || self.frenzied(now)
            || self.out(now)
            || self.laid
            || self.commanded(now).is_some()
            || self.own.is_some()
    }
}

/// Wakes a sleeper now (its calm with it, if the sleep brought the calm).
fn wake(m: &mut Spellbound, now: f64) {
    if m.calm_until <= m.sleep_until {
        m.calm_until = m.calm_until.min(now);
    }
    m.sleep_until = now;
}

/// Where the fear comes from now: the caster where it stands, else where it was cast.
pub fn fear_source(mind: &Spellbound, positions: impl Fn(Entity) -> Option<DVec3>) -> DVec3 {
    mind.fear_of.and_then(positions).unwrap_or(mind.fear_at)
}

type MindItem<'a> = (
    &'a mut Spellbound,
    Option<&'a mut NpcBrain>,
    &'a NpcClock,
    Option<&'a mut Faction>,
    Option<&'a mut Squad>,
    Has<Npc>,
    Option<&'a mut AnimalMind>,
    Option<&'a mut AnimationParams>,
    Entity,
);

/// Those beaten down but not dead (the hero of the game's `defeated` story word): no fighter
/// or beast sees them as a foe till they are up again (a [`MindEffect`] they send on waking,
/// getting up and walking off [`UP_M`], or dying; not the calm it sends as it goes down).
#[derive(Resource, Debug, Default, Clone)]
pub struct Beaten {
    /// Who, where they went down, and when.
    pub down: Vec<(Entity, DVec3, f64)>,
}

/// A noise at least this loud (its reach, m) rouses a sleeper within half that reach; anyone
/// calling out within [`ROUSE_NEAR_M`] (m) does too.
pub const ROUSE_LOUD: f32 = 40.0;
pub const ROUSE_NEAR_M: f64 = 2.2;
/// Out cold by the game's rules (knocked out, hidden in a chest): the game puts this on while
/// it lasts and takes it off when they come round. No shout or loud noise rouses one; a blow
/// still does.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Senseless;

/// Getting up off its back and standing dazed after waking (s).
pub const WAKE_S: f64 = 3.4;

/// Those asleep or getting up (for the residents' days, who hold them where they lie).
#[derive(Resource, Debug, Default, Clone)]
pub struct Sleepers {
    /// Who, and whether it is still asleep (else getting up).
    pub out: Vec<(Entity, bool)>,
    /// Woken since the residents' days last looked (they tell the story: `woke`).
    pub woke: Vec<Entity>,
}

impl Sleepers {
    pub fn holds(&self, e: Entity) -> bool {
        self.out.iter().any(|x| x.0 == e)
    }
    pub fn asleep(&self, e: Entity) -> bool {
        self.out.iter().any(|x| x.0 == e && x.1)
    }
}

/// One down who is [`UP_M`] from where they went down (after [`UP_AFTER_S`]) is up again.
pub const UP_M: f64 = 3.0;
pub const UP_AFTER_S: f64 = 5.0;

impl Beaten {
    pub fn is_down(&self, e: Entity) -> bool {
        self.down.iter().any(|d| d.0 == e)
    }
}

/// Takes in this step's [`MindEffect`]s, ends calm on a blow, and gives commanded and
/// frenzied fighters their faction for the time (and back after). (Every fighter and animal
/// carries a [`Spellbound`], so nothing is inserted or removed: no command sync point.)
#[allow(clippy::too_many_arguments)]
pub(crate) fn take_minds(
    mut effects: MessageReader<MindEffect>,
    mut hurts: MessageReader<DamageEvent>,
    mut story: MessageReader<engine_world::StoryEvent>,
    mut died: MessageReader<engine_world::Died>,
    mut noises: MessageReader<engine_world::NoiseEvent>,
    mut downed: ResMut<Beaten>,
    mut sleepers: ResMut<Sleepers>,
    mut q: Query<MindItem>,
    positions: Query<&GlobalTransform>,
    senseless: Query<(), With<Senseless>>,
    mut frenzies: Local<u32>,
    time: Res<Time>,
) {
    let now = time.elapsed_secs_f64();
    let at = |e: Entity| positions.get(e).ok().map(|g| g.translation());
    // Beaten down (not dead): out of every fight till up again.
    for ev in story.read() {
        if ev.kind == "defeated"
            && let Some(t) = ev.target
            && !downed.is_down(t)
        {
            downed.down.push((t, at(t).unwrap_or_default(), now));
        }
    }
    for d in died.read() {
        downed.down.retain(|x| x.0 != d.entity);
    }
    downed.down.retain(|&(e, lay, since)| {
        at(e).is_some_and(|p| {
            now - since < UP_AFTER_S || DVec2::new(p.x - lay.x, p.z - lay.z).length() < UP_M
        })
    });
    for ev in effects.read() {
        // The one down sends its calm to its foes on waking: it is up. (The calm it sends
        // as it goes down doesn't get it up.)
        if let Some(src) = ev.source {
            downed.down.retain(|x| x.0 != src || now - x.2 < UP_AFTER_S);
        }
        let Ok((mut m, brain, clock, ..)) = q.get_mut(ev.target) else {
            continue;
        };
        // A fighter takes it in at once, not at its next think.
        if let Some(mut brain) = brain {
            brain.next_think = brain.next_think.min(clock.now);
        }
        let until = now + ev.secs.max(0.0) as f64;
        match ev.kind {
            MindKind::Fear => {
                m.fear_until = m.fear_until.max(until);
                m.fear_of = ev.source.filter(|&s| s != ev.target);
                m.fear_at = ev.source.and_then(at).unwrap_or(m.fear_at);
            }
            MindKind::Calm => {
                if !m.calm(now) {
                    m.calm_from = now;
                }
                m.calm_until = m.calm_until.max(until);
            }
            MindKind::Veil => m.veil_until = m.veil_until.max(until),
            // A later command takes over from an earlier one.
            MindKind::Command { side } => m.command = Some((side, until)),
            MindKind::Frenzy => m.frenzy_until = m.frenzy_until.max(until),
            // Asleep (and no aggression while it lasts).
            MindKind::Sleep => {
                if !m.asleep(now) {
                    m.sleep_from = now;
                }
                m.sleep_until = m.sleep_until.max(until);
                m.wake_until = 0.0;
                if !m.calm(now) {
                    m.calm_from = now;
                }
                m.calm_until = m.calm_until.max(until);
            }
        }
    }
    // A blow wakes the calmed (a hit from anyone but itself, swung after the calm fell), and
    // any hurt wakes a sleeper.
    for h in hurts.read() {
        let Ok((mut m, ..)) = q.get_mut(h.target) else {
            continue;
        };
        if h.amount > 0.0
            && h.kind != DamageKind::Bleed
            && h.source != Some(h.target)
            && m.calm(now)
            && now > m.calm_from + CALM_GRACE
        {
            m.calm_until = now;
        }
        if h.amount > 0.0 && m.asleep(now) && now > m.sleep_from + CALM_GRACE {
            wake(&mut m, now);
        }
    }
    // A shout rouses a sleeper: a loud noise within half its reach, or anyone calling out
    // right by it.
    let heard: Vec<engine_world::NoiseEvent> = noises.read().copied().collect();
    if !heard.is_empty() && !sleepers.out.is_empty() {
        for &(e, asleep) in &sleepers.out {
            if !asleep || senseless.contains(e) {
                continue;
            }
            let Some(p) = at(e) else { continue };
            let roused = heard.iter().any(|n| {
                let d = n.position.distance(p);
                // (Not the mumble of one getting up, or the snore of another.)
                n.source.is_none_or(|s| !sleepers.holds(s))
                    && ((n.radius >= ROUSE_LOUD && d <= n.radius as f64 * 0.5)
                        || (n.radius >= crate::bark::BARK_RADIUS && d <= ROUSE_NEAR_M))
            });
            if roused
                && let Ok((mut m, ..)) = q.get_mut(e)
                && now > m.sleep_from + CALM_GRACE
            {
                wake(&mut m, now);
            }
        }
    }
    sleepers.out.clear();
    for (mut m, brain, clock, faction, squad, npc, animal, anim, me) in &mut q {
        if !m.active(now) {
            continue;
        }
        // Asleep: down where it stands (unless the game holds it lying already), and up again
        // when it wakes.
        if m.out(now) || m.laid {
            let held = brain
                .as_deref()
                .is_some_and(|b| matches!(b.order, Some(crate::agent::NpcOrder::Hold { .. })));
            if m.asleep(now) {
                if !m.laid && !held {
                    m.laid = true;
                }
            } else if m.laid && m.wake_until <= m.sleep_until {
                m.wake_until = now + WAKE_S;
                // (Told by the residents' days; kept short where there are none.)
                if sleepers.woke.len() >= 64 {
                    sleepers.woke.remove(0);
                }
                sleepers.woke.push(me);
            } else if m.laid && now >= m.wake_until {
                m.laid = false;
            }
            let down = m.laid && m.asleep(now);
            if let Some(mut an) = anim
                && m.laid
            {
                let v = if down { 1.0 } else { 0.0 };
                if an.get("downed") != v {
                    an.set("downed", v);
                }
            }
            if m.out(now) {
                sleepers.out.push((me, m.asleep(now)));
            }
        }
        // Command and Frenzy: the faction a fighter fights under, alone (a squad of its own
        // while it lasts).
        if let (true, Some(mut faction)) = (npc, faction) {
            let mut squad = squad;
            let want = if m.frenzied(now) {
                Some(*m.frenzy_faction.get_or_insert_with(|| {
                    *frenzies = frenzies.wrapping_add(1);
                    Faction(FRENZY_FACTIONS + (*frenzies & 0xFFFF))
                }))
            } else {
                m.commanded(now).map(Faction)
            };
            if !m.frenzied(now) {
                m.frenzy_faction = None;
            }
            match (want, m.own) {
                (Some(f), own) => {
                    if own.is_none() {
                        m.own = Some((*faction, squad.as_deref().copied()));
                        if let Some(sq) = squad.as_deref_mut() {
                            *frenzies = frenzies.wrapping_add(1);
                            *sq = Squad(FRENZY_FACTIONS + (*frenzies & 0xFFFF));
                        }
                    }
                    if *faction != f {
                        *faction = f;
                    }
                }
                (None, Some((f, own_squad))) => {
                    *faction = f;
                    if let (Some(sq), Some(own)) = (squad.as_deref_mut(), own_squad) {
                        *sq = own;
                    }
                    m.own = None;
                }
                (None, None) => {}
            }
        }
        // Animals: fear is a fright that keeps coming from the source; calm settles them.
        if let Some(mut mind) = animal
            && mind.state != AnimalState::Dead
        {
            if m.afraid(now) {
                let from = fear_source(&m, at);
                if mind.heard.is_none_or(|(_, l)| l < 3.0) {
                    mind.heard = Some((from, 3.0));
                }
            } else if m.calm(now) {
                mind.heard = None;
                mind.hurt_from = None;
                mind.danger = 0.0;
                mind.threat = None;
                mind.threat_pos = None;
                mind.contagion_at = None;
                mind.flee_until = mind.flee_until.min(clock.now);
                if matches!(
                    mind.state,
                    AnimalState::Flee
                        | AnimalState::Alert
                        | AnimalState::Chase
                        | AnimalState::Charge
                        | AnimalState::Stalk
                ) {
                    mind.set(AnimalState::Graze, clock.now);
                }
            }
        }
    }
}
