//! Villagers and the law: someone in their house, a thief seen at work, a blow struck. What a
//! village did about it before there were police, which is what a good RPG's townsfolk do.
//!
//! * **In my house.** Someone who is not of the household standing in a resident's home (a
//!   home is the room a [`Resident`]'s `home` names; an inn, a church, a market and a shop
//!   while someone is at work in it are open to all) is told to get out by the first of the
//!   household to see them. The owner comes up to talking distance and tells them, and tells
//!   them again ([`WARNINGS`] times, [`WARN_S`] apart) while they stay. Then the owner raises
//!   the hue and cry. If they go, the owner watches them off the doorstep and goes back to what
//!   they were doing. An owner asleep in bed wakes to someone right by them ([`WAKE_M`]).
//! * **The hue and cry.** A theft (the game's `crime` [`StoryEvent`]) or a blow struck at a
//!   resident (a [`DamageEvent`] from someone who is not one) that a resident sees makes them
//!   a witness: they shout ("Thief! Stop, thief!", [`BarkLine::HueAndCry`]), and everyone who
//!   hears the shout ([`HEAR_M`]) takes up the hue. A guard (a resident whose day keeps a
//!   post) comes running and stops the culprit (`accost`). The able-bodied close in round them
//!   and keep them there, a ring a few steps off ([`RING_M`]); children and the old get back
//!   and watch ([`KEEP_M`]). With no guard in earshot the nearest witness runs to fetch one
//!   (`report`), as the witnesses do in Kingdom Come: Deliverance and Red Dead Redemption 2.
//!   Whoever sees the culprit again shouts again, so the hue passes on down the street. If no
//!   one has seen them for [`LOSE_S`], they got away (`lost`), and everyone goes back to their
//!   day. The game says the matter is closed (fine paid, taken in, pardoned) with a `settled`
//!   [`StoryEvent`] whose actor or target is the culprit.
//!
//! Every word goes out as a [`StoryEvent`] with the culprit as the `actor`, the resident as
//! the `target` and the crime ("trespass", "theft", "assault") as the `item`: `trespass` (a
//! warning, `amount` its number), `witnessed`, `hue`, `report` (the target is the guard
//! fetched), `accost` (the target is the guard), `left` (they went when told) and `lost`. The
//! game keeps bounties, fines and jail; the villagers only see, shout, fetch and close in.
//!
//! The game tells back: `settled` (above); `resisted` (actor the culprit, target the guard who
//! stopped them): the guards in the hue fight them (their [`Npc`] bodies' minds take over with
//! an order to attack) and the able-bodied close in to lay hands on them ([`GRAB_M`]) until it
//! is settled or they get away; `wanted` (actor the culprit, item the crime, place the place
//! whose guards know them, empty for all): every guard of that place knows them on sight and
//! stops them as for a fresh crime ([`crate::word`]); `welcome` (target or actor the guest,
//! place the home, amount game hours, 0 till sent away): those who live there let the guest
//! be, and one telling it to go stops ([`Crimes::welcome`]), as a host who asked someone in;
//! `unwelcome` (place the home, empty for all) ends it.
//!
//! This follows the medieval English hue and cry, which the Statute of Winchester (1285) made
//! everyone's duty: whoever saw a felony raised it, and every able man from fifteen to sixty
//! who heard it had to join the pursuit, "from town to town" until the culprit was taken and
//! handed to the constable or the sheriff (raising it falsely was itself an offence, so it is
//! never raised for nothing). In the games: Skyrim's and Red Dead Redemption 2's owners and
//! guards tell a trespasser to leave before it becomes a crime; Kingdom Come: Deliverance's
//! witnesses confront you or run to a guard, and a crime nobody saw is not one; Red Dead
//! Redemption 2's witnesses run to the law, and a culprit who gets out of sight gets away.

use std::hash::Hash;

use engine_core::prelude::*;
use engine_world::animation::AnimationParams;
use engine_world::{DamageEvent, DamageKind, Indoors, NoiseEvent, StoryEvent};

use crate::bark::{BarkLine, Barks};
use crate::days::{Activity, Around, Resident, ResidentState, Want};
use crate::world_model::Sight;
use crate::{Npc, NpcBrain, NpcOrder};

/// A crime is seen this far off, in front, in the clear (meters); anyone this close sees it
/// whichever way they face.
pub const WITNESS_M: f64 = 20.0;
pub const NEAR_M: f64 = 3.0;
/// A shout is heard this far off (meters), and taken up after this long (seconds).
pub const HEAR_M: f64 = 35.0;
pub const HEAR_S: f64 = 0.8;
/// Someone asleep hears a shout this near, and wakes to someone this near in their house.
pub const SLEEP_HEAR_M: f64 = 14.0;
pub const WAKE_M: f64 = 2.5;
/// One who sees the culprit shouts again this often (seconds).
pub const SHOUT_EVERY_S: f64 = 6.0;
/// A trespasser is told this many times, this far apart (seconds), before the owner raises
/// the hue.
pub const WARNINGS: u8 = 2;
pub const WARN_S: f64 = 7.0;
/// An owner watches a trespasser who went this long before going back to its day (seconds).
pub const LEFT_WATCH_S: f64 = 6.0;
/// Nobody has seen the culprit this long (seconds): they got away.
pub const LOSE_S: f64 = 30.0;
/// Those who close in stand this far from the culprit (meters, between the two by a hash).
pub const RING_M: [f64; 2] = [2.6, 4.2];
/// Children and the old keep this far off and watch (meters).
pub const KEEP_M: [f64; 2] = [11.0, 16.0];
/// How often one with the hue looks for the culprit (seconds).
pub const LOOK_S: f64 = 0.25;
/// Talking distance: an owner telling someone to go and a guard stopping them (meters).
pub const TALK_M: f64 = 1.4;
/// A new goal when the culprit has moved this far from where it was set (meters).
pub const STEP_M: f64 = 1.5;
/// Where the culprit was is known to everyone in the hue this long after anyone saw them
/// (the shouts say where): seconds.
pub const SHARED_S: f64 = 3.0;
/// When the culprit resists the guard, the able-bodied close in to lay hands on them: meters.
pub const GRAB_M: f64 = 1.2;

fn flat_to(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// What was done.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Crime {
    Trespass,
    /// Passing as one of the watch in its colours, and seen through (the story's word).
    Impersonation,
    Theft,
    Assault,
    /// A villager killed ([`crate::dead`]).
    Murder,
}

impl Crime {
    pub fn name(self) -> &'static str {
        match self {
            Crime::Trespass => "trespass",
            Crime::Impersonation => "impersonation",
            Crime::Theft => "theft",
            Crime::Assault => "assault",
            Crime::Murder => "murder",
        }
    }

    /// The crime a story word names (`theft`, `assault`, `trespass`, `murder`,
    /// `impersonation`; anything else is a theft).
    pub fn named(name: &str) -> Crime {
        match name {
            "assault" => Crime::Assault,
            "murder" => Crime::Murder,
            "trespass" => Crime::Trespass,
            "impersonation" => Crime::Impersonation,
            _ => Crime::Theft,
        }
    }

    /// The worse of two.
    pub(crate) fn rank(self) -> u8 {
        match self {
            Crime::Trespass => 0,
            Crime::Impersonation => 1,
            Crime::Theft => 2,
            Crime::Assault => 3,
            Crime::Murder => 4,
        }
    }
}

/// What a resident does about a crime it knows of.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HueRole {
    /// Tell the one in its house to get out.
    Warn,
    /// Close in round the culprit and keep them there.
    Chase,
    /// Get back and watch (children, the old).
    Keep,
    /// Run and fetch this guard.
    Fetch(Entity),
    /// Go and stop the culprit.
    Guard,
}

/// A crime a resident knows of, and what it does about it (in its
/// [`ResidentState`](crate::days::ResidentState); not saved: a crime in progress is not
/// carried across a load).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hue {
    pub culprit: Entity,
    pub crime: Crime,
    pub role: HueRole,
    pub since: f64,
    /// Where it last saw the culprit itself, and when.
    pub seen: Option<(DVec3, f64)>,
    pub next_look: f64,
    /// When it shouts next if it sees them (`INFINITY`: it doesn't).
    pub next_shout: f64,
    /// A trespasser told this many times, the next time.
    pub warned: u8,
    pub next_warn: f64,
    /// The trespasser went, at this time.
    pub left: Option<f64>,
    /// Said what it came to say (fetched the guard, stopped the culprit).
    pub said: bool,
    /// Where the culprit was when it set its goal, and the goal.
    pub mark: Option<DVec3>,
    pub goal: Option<DVec3>,
    /// Shocked until this time (the "aghast" pose).
    pub aghast_until: f64,
    /// Hunting for them ([`crate::hunt`]): the place it took (an index into the hue's
    /// places), when it took it, when it got there (NaN: not yet).
    pub hunt: Option<(u16, f64, f64)>,
    /// Has hunted for them (told once).
    pub hunted: bool,
}

impl Hue {
    pub fn new(culprit: Entity, crime: Crime, role: HueRole, now: f64) -> Self {
        Self {
            culprit,
            crime,
            role,
            since: now,
            seen: None,
            next_look: now,
            next_shout: f64::INFINITY,
            warned: 0,
            next_warn: now,
            left: None,
            said: false,
            mark: None,
            goal: None,
            aghast_until: now,
            hunt: None,
            hunted: false,
        }
    }
}

/// A hue and cry raised in the village: one for each culprit.
#[derive(Debug, Clone, PartialEq)]
pub struct HueAndCry {
    pub culprit: Entity,
    pub crime: Crime,
    /// Where it was done (the room's name, if any).
    pub place: String,
    pub began: f64,
    /// Where anyone last saw the culprit, and when.
    pub last_seen: (DVec3, f64),
    /// Shouts given (where, when), for those near to take up.
    pub shouts: Vec<(DVec3, f64)>,
    /// Someone has gone for a guard; a guard has stopped the culprit.
    pub fetching: Option<Entity>,
    pub accosted: bool,
    /// The culprit resisted the guard (the game's `resisted`): the guards fight them and the
    /// rest close in to lay hands on them.
    pub resisted: bool,
    /// The culprit has taken sanctuary (in a church, a chapel or a shrine) after being
    /// stopped: the watch waits at the door ([`sanctuary`]).
    pub sanctuary: bool,
    /// Lost sight of: the places to look ([`crate::hunt`]) and how far out they reach.
    pub search: Vec<crate::hunt::SearchSpot>,
    pub rings: u8,
}

/// A crime the game or a blow has told of, not yet looked at.
#[derive(Debug, Clone, PartialEq)]
pub struct Told {
    pub culprit: Entity,
    pub crime: Crime,
    pub item: String,
    /// The villager it was done to who felt it (a hand in their purse): a witness whatever
    /// they could see.
    pub felt: Option<Entity>,
}

/// A culprit the game says is wanted where they are (`wanted`).
#[derive(Debug, Clone, PartialEq)]
pub struct Wanted {
    pub culprit: Entity,
    pub crime: Crime,
    /// The place (a room or town id prefix) whose guards know them; empty: every guard.
    pub place: String,
}

/// The village's crimes: those told of this step, the hues raised and the culprits the game
/// has settled with.
#[derive(Resource, Debug, Default, Clone)]
pub struct Crimes {
    pub told: Vec<Told>,
    pub hues: Vec<HueAndCry>,
    pub settled: Vec<Entity>,
    /// Guards fetched (the guard, the culprit), to take up the hue next step.
    pub(crate) fetched: Vec<(Entity, Entity)>,
    /// Culprits the game says resisted a guard (culprit, the guard), this step.
    pub resisted: Vec<(Entity, Option<Entity>)>,
    /// Culprits the game says are wanted (a bounty owed) where they are now, this step.
    pub wanted: Vec<Wanted>,
    /// Guards fighting a culprit who resisted (guard, culprit).
    pub fighting: Vec<(Entity, Entity)>,
    /// When to look for trespassers next.
    pub(crate) next_look: f64,
    /// How well lit those the game measures are (0 dark .. 1 lamp-lit or day), this step
    /// ([`engine_world::LightOnBody`]).
    pub lit: Vec<(Entity, f32)>,
    /// Culprits the game says no longer fit the description given of them (`likeness` 0:
    /// another coat, a hood): those who only heard of them know them only up close.
    pub unlike: Vec<Entity>,
    /// Places to hide (spots the game marks [`crate::hunt::HIDE`]), while a hue is up.
    pub hides: Vec<DVec3>,
    /// Those the game has welcomed into a home (story word `welcome`): no trespassers there
    /// while their welcome lasts.
    pub guests: Vec<Guest>,
    /// The game's clock (game hours) when the law last heard the story, for guests' times.
    pub(crate) hours: f64,
}

/// One welcomed into a home ([`Crimes::welcome`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Guest {
    pub who: Entity,
    /// The home (or a room of it: its rooms are welcome too, [`in_home`]).
    pub home: String,
    /// Welcome till then (game hours, [`engine_world::GameClock::total_hours`]); infinite till sent away.
    pub until: f64,
}

impl Crimes {
    /// Welcome `who` into the home `home` (its rooms too) till `until` (game hours, the
    /// clock's [`engine_world::GameClock::total_hours`]; `f64::INFINITY` till [`Self::send_away`]): those
    /// who live there don't tell it to get out, and one telling it to stops.
    pub fn welcome(&mut self, who: Entity, home: &str, until: f64) {
        self.guests.retain(|g| !(g.who == who && g.home == home));
        self.guests.push(Guest {
            who,
            home: home.into(),
            until,
        });
    }

    /// Welcome no more: in `home`, or anywhere when it is empty.
    pub fn send_away(&mut self, who: Entity, home: &str) {
        self.guests
            .retain(|g| !(g.who == who && (home.is_empty() || g.home == home)));
    }

    /// Is `who` welcome in `room` now?
    pub fn welcome_in(&self, who: Entity, room: &str) -> bool {
        self.guests
            .iter()
            .any(|g| g.who == who && self.hours < g.until && in_home(room, &g.home))
    }

    /// How far (meters) one could make `who` out who could see them `far` off in good light:
    /// less in the dark when the game measures the light on them.
    pub fn seen_far(&self, who: Entity, far: f64) -> f64 {
        let lit = self.lit.iter().find(|l| l.0 == who).map(|l| l.1);
        far * f64::from(crate::perception::lit_by(lit, 1.0))
    }

    pub fn hue(&self, culprit: Entity) -> Option<&HueAndCry> {
        self.hues.iter().find(|h| h.culprit == culprit)
    }

    pub(crate) fn hue_mut(&mut self, culprit: Entity) -> Option<&mut HueAndCry> {
        self.hues.iter_mut().find(|h| h.culprit == culprit)
    }

    /// Raise the hue for `culprit` (or make the one raised the worse crime of the two).
    pub(crate) fn raise(
        &mut self,
        culprit: Entity,
        crime: Crime,
        at: DVec3,
        place: &str,
        now: f64,
    ) {
        match self.hue_mut(culprit) {
            Some(h) => {
                if crime.rank() > h.crime.rank() {
                    h.crime = crime;
                }
                h.last_seen = (at, now);
            }
            None => self.hues.push(HueAndCry {
                culprit,
                crime,
                place: place.to_string(),
                began: now,
                last_seen: (at, now),
                shouts: Vec::new(),
                fetching: None,
                accosted: false,
                resisted: false,
                sanctuary: false,
                search: Vec::new(),
                rings: 0,
            }),
        }
    }
}

/// The crimes the world tells of: the game's `crime` (a theft) and `settled` story events, and
/// a blow struck at a resident by someone who is not one. Before the residents' day
/// (`FixedUpdate`, `NpcSet::Prepare`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn hear_crimes(
    mut story: MessageReader<StoryEvent>,
    mut hurts: MessageReader<DamageEvent>,
    mut noises: MessageReader<engine_world::NoiseEvent>,
    residents: Query<(), With<Resident>>,
    mut crimes: ResMut<Crimes>,
    mut night: ResMut<crate::watch::Night>,
    mut disguises: ResMut<crate::disguise::Disguises>,
    mut taverns: ResMut<crate::tavern::Taverns>,
    mut stocks: ResMut<crate::stocks::Stocks>,
    mut funerals: ResMut<crate::funeral::Funerals>,
    mut weddings: ResMut<crate::wedding::Weddings>,
    mut criers: ResMut<crate::crier::Criers>,
    mut hurt: ResMut<crate::hurt::Hurt>,
    clock: Option<Res<engine_world::GameClock>>,
) {
    if let Some(c) = &clock {
        crimes.hours = c.total_hours();
    }
    let hours = crimes.hours;
    crimes.guests.retain(|g| hours < g.until);
    // The night's noises and answers to the watch, for the villagers' step.
    night.noises.clear();
    night.answered.clear();
    night
        .noises
        .extend(noises.read().map(|n| (n.position, n.radius, n.source)));
    for ev in story.read() {
        criers.hear(ev);
        match ev.kind.as_str() {
            "answered" => night.answered.extend(ev.actor),
            "disguise" | "undisguise" | "talked_past" | "seen_through" => disguises.hear(ev),
            "drink" | "round" => taverns.hear(ev),
            // The game welcomes someone into a home (target or actor; place the home; amount
            // hours, 0 till sent away), or sends them away (`unwelcome`, place empty: all).
            "welcome" => {
                if let Some(g) = ev.target.or(ev.actor)
                    && !ev.place.is_empty()
                {
                    let until = if ev.amount > 0.0 {
                        crimes.hours + ev.amount
                    } else {
                        f64::INFINITY
                    };
                    crimes.welcome(g, &ev.place, until);
                }
            }
            "unwelcome" => {
                if let Some(g) = ev.target.or(ev.actor) {
                    crimes.send_away(g, &ev.place);
                }
            }
            // The game hurts someone (target, amount how badly 0..1).
            "hurt" => hurt.heard.extend(ev.target.map(|t| (t, ev.amount))),
            // The court's sentence: the petty ones sit in the stocks.
            "punished" => stocks.heard.extend(ev.actor.map(|a| (a, ev.item.clone()))),
            // The game buries someone now (item their id; place their household).
            "bury" => funerals
                .heard
                .push((ev.actor, ev.item.clone(), ev.place.clone())),
            // The game weds two now (actor and target).
            "wed" => {
                if let (Some(a), Some(b)) = (ev.actor, ev.target) {
                    weddings.heard.push((a, b));
                }
            }
            "crime" => {
                if let Some(culprit) = ev.actor {
                    disguises.blow(culprit);
                    // A crime the story names (an impostor in watch colours), else a theft of
                    // the item.
                    let crime = match Crime::named(&ev.item) {
                        Crime::Impersonation => Crime::Impersonation,
                        _ => Crime::Theft,
                    };
                    crimes.told.push(Told {
                        culprit,
                        crime,
                        item: ev.item.clone(),
                        felt: ev.target.filter(|t| residents.contains(*t)),
                    });
                }
            }
            "settled" => crimes.settled.extend(ev.actor.into_iter().chain(ev.target)),
            // Do they still look as told of them (1) or not (0)?
            "likeness" => {
                if let Some(culprit) = ev.actor {
                    crimes.unlike.retain(|e| *e != culprit);
                    if ev.amount < 0.5 {
                        crimes.unlike.push(culprit);
                    }
                }
            }
            // Word of it faded while they kept away: forgotten, as if settled (the game tells
            // again at once of whatever still stands).
            "forgotten" => crimes.settled.extend(ev.actor),
            "resisted" => {
                if let Some(culprit) = ev.actor {
                    crimes.resisted.push((culprit, ev.target));
                }
            }
            "wanted" => {
                if let Some(culprit) = ev.actor {
                    crimes.wanted.push(Wanted {
                        culprit,
                        crime: Crime::named(&ev.item),
                        place: ev.place.clone(),
                    });
                }
            }
            _ => {}
        }
    }
    for h in hurts.read() {
        if h.kind == DamageKind::Bleed || h.amount <= 0.0 || !residents.contains(h.target) {
            continue;
        }
        hurt.blows.push((h.target, f64::from(h.amount), h.source));
        let Some(culprit) = h.source.filter(|s| !residents.contains(*s)) else {
            continue;
        };
        disguises.blow(culprit);
        if !crimes
            .told
            .iter()
            .any(|t| t.culprit == culprit && t.crime == Crime::Assault)
        {
            crimes.told.push(Told {
                culprit,
                crime: Crime::Assault,
                item: String::new(),
                felt: Some(h.target),
            });
        }
    }
}

/// A culprit who resisted the guard: the guards in that hue fight them (their bodies' minds
/// take over, with an order to attack), until the game settles with them or they get away;
/// then the guards go back to their day. After [`hear_crimes`], before the residents' day.
pub(crate) fn take_sides(
    mut crimes: ResMut<Crimes>,
    mut guards: Query<(Entity, &Resident, &ResidentState, &mut Npc, &mut NpcBrain)>,
) {
    if crimes.resisted.is_empty() && crimes.fighting.is_empty() {
        return;
    }
    for (culprit, guard) in std::mem::take(&mut crimes.resisted) {
        let Some(h) = crimes.hue_mut(culprit) else {
            continue;
        };
        h.resisted = true;
        for (e, who, st, mut npc, mut brain) in guards.iter_mut() {
            let on_it = Some(e) == guard
                || st
                    .hue
                    .is_some_and(|h| h.culprit == culprit && h.role == HueRole::Guard);
            if !on_it || !is_guard(who) || crimes.fighting.contains(&(e, culprit)) {
                continue;
            }
            npc.active = true;
            brain.order = Some(NpcOrder::Attack {
                target: culprit.to_bits(),
            });
            brain.next_think = 0.0;
            crimes.fighting.push((e, culprit));
        }
    }
    // Settled with, got away: back to their day.
    let over: Vec<(Entity, Entity)> = crimes
        .fighting
        .iter()
        .copied()
        .filter(|&(_, c)| crimes.hue(c).is_none() || crimes.settled.contains(&c))
        .collect();
    for (g, c) in over {
        crimes.fighting.retain(|&f| f != (g, c));
        if let Ok((_, _, _, mut npc, mut brain)) = guards.get_mut(g) {
            npc.active = false;
            if brain.order
                == Some(NpcOrder::Attack {
                    target: c.to_bits(),
                })
            {
                brain.order = None;
            }
        }
    }
}

pub(crate) fn mix(parts: impl Hash) -> u64 {
    crate::errands::mix(parts)
}

/// Does one at `eye` facing `facing` notice someone (their chest at `them`)? In front within
/// `far` in the clear, or within [`NEAR_M`] any way; asleep, only within [`WAKE_M`].
pub fn notices(
    sight: &crate::world_model::Sight,
    eye: DVec3,
    facing: Vec3,
    them: DVec3,
    far: f64,
    asleep: bool,
    ignore: &[Entity],
) -> bool {
    let to = them - eye;
    let flat = DVec2::new(to.x, to.z).length();
    if asleep {
        return flat <= WAKE_M && to.y.abs() < 2.5;
    }
    if flat > far {
        return false;
    }
    let ahead = to.as_vec3().with_y(0.0).normalize_or_zero().dot(facing) > 0.2;
    (ahead || flat <= NEAR_M) && sight.visibility(eye, them, ignore) > 0.3
}

/// Where one closing in on a culprit at `them` stands: [`RING_M`] off, on its own side of
/// them (from the way it came, turned a little by its id), so a crowd makes a ring.
pub fn ring_point(them: DVec3, me: DVec3, id: &str) -> DVec3 {
    let h = mix((id, "ring"));
    let from = DVec3::new(me.x - them.x, 0.0, me.z - them.z);
    let base = if from.length() > 0.3 {
        from.z.atan2(from.x)
    } else {
        (h % 628) as f64 / 100.0
    };
    let turn = ((h >> 12) % 1000) as f64 / 1000.0 - 0.5;
    let a = base + turn * 1.6;
    let [lo, hi] = RING_M;
    let r = lo + (hi - lo) * ((h >> 24) % 1000) as f64 / 1000.0;
    them + DVec3::new(a.cos() * r, 0.0, a.sin() * r)
}

/// Where one keeping clear of a culprit at `them` stands and watches from: [`KEEP_M`] off,
/// away from them on its own side.
pub fn keep_point(them: DVec3, me: DVec3, id: &str) -> DVec3 {
    let h = mix((id, "keep"));
    let away = DVec3::new(me.x - them.x, 0.0, me.z - them.z);
    let base = if away.length() > 0.3 {
        away.z.atan2(away.x)
    } else {
        (h % 628) as f64 / 100.0
    };
    let turn = ((h >> 12) % 1000) as f64 / 1000.0 - 0.5;
    let a = base + turn * 0.8;
    let [lo, hi] = KEEP_M;
    let r = lo + (hi - lo) * ((h >> 24) % 1000) as f64 / 1000.0;
    them + DVec3::new(a.cos() * r, 0.0, a.sin() * r)
}

/// The line a resident shouts in its part of the hue.
pub fn line_for(role: HueRole, warned: bool) -> BarkLine {
    match role {
        HueRole::Warn if warned => BarkLine::GetOut,
        HueRole::Guard => BarkLine::Halt,
        HueRole::Fetch(_) => BarkLine::FetchGuard,
        _ => BarkLine::HueAndCry,
    }
}

/// A resident's day keeps a guard post: it is the law here.
pub fn is_guard(who: &Resident) -> bool {
    who.groups
        .iter()
        .any(|g| g.contains("guard") || g.contains("watch"))
        || who
            .schedule
            .blocks
            .iter()
            .any(|b| b.activity == crate::days::Activity::Guard)
}

/// Is a room a church, a chapel, a shrine (by the parts of its name), where one who has
/// taken sanctuary may not be laid hands on?
pub fn sanctuary(name: &str) -> bool {
    let words = crate::days::Activity::Worship
        .public_rooms()
        .unwrap_or_default();
    name.to_ascii_lowercase()
        .split(['.', '_', '-', ' '])
        .any(|part| {
            words.iter().any(|w| part.starts_with(w))
                || ["shrine", "abbey", "minster", "sanctuary"]
                    .iter()
                    .any(|w| part.starts_with(w))
        })
}

/// Just outside the door of `room` nearest `near`, `out` meters out, and the door itself.
fn outside_door(indoors: &Indoors, room: &str, near: DVec3, out: f64) -> Option<(DVec3, DVec3)> {
    let r = indoors.room(room)?;
    indoors
        .portals_of(room)
        .map(|p| {
            let n = p.normal.as_dvec3().with_y(0.0).normalize_or_zero();
            let a = p.center + n * out;
            let b = p.center - n * out;
            let o = if r.contains(a) { b } else { a };
            (DVec3::new(o.x, near.y, o.z), p.center)
        })
        .min_by(|x, y| x.1.distance(near).total_cmp(&y.1.distance(near)))
}

/// Is a room open to anyone (an inn, a church, a market)?
pub fn public_room(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    let words: Vec<&str> = [crate::days::Activity::Inn, crate::days::Activity::Worship]
        .into_iter()
        .flat_map(|a| a.public_rooms().unwrap_or_default().iter().copied())
        .chain(["market"])
        .collect();
    // By the parts of its name ("valley.tavern.taproom"), so a spinnery is no inn.
    n.split(['.', '_', '-', ' '])
        .any(|part| words.iter().any(|w| part.starts_with(w)))
}

/// A story event about a crime: the culprit did it, `target` saw, told, fetched or stopped.
fn said(
    kind: &str,
    culprit: Entity,
    target: Option<Entity>,
    crime: Crime,
    place: &str,
    amount: f64,
) -> StoryEvent {
    StoryEvent {
        kind: kind.into(),
        actor: Some(culprit),
        target,
        item: crime.name().into(),
        place: place.to_string(),
        amount,
    }
}

fn room_name(indoors: Option<&Indoors>, at: DVec3) -> String {
    indoors
        .and_then(|i| i.room_at(at))
        .map(|r| r.name.clone())
        .unwrap_or_default()
}

/// Is `room` (part of) the home `home`?
pub fn in_home(room: &str, home: &str) -> bool {
    !home.is_empty()
        && (room == home || room.strip_prefix(home).is_some_and(|r| r.starts_with('.')))
}

/// Off with the law's poses (a hue over).
pub(crate) fn calm(anim: Option<&mut AnimationParams>) {
    if let Some(an) = anim
        && an.values.get("aghast").copied().unwrap_or(0.0) != 0.0
    {
        an.set("aghast", 0.0);
    }
}

/// A resident as the law looks at them this step.
struct Person {
    e: Entity,
    pos: DVec3,
    facing: Vec3,
    asleep: bool,
    frail: bool,
    guard: bool,
    home: String,
    /// The culprit of the hue it has.
    hue: Option<Entity>,
}

/// What a resident who takes up the hue for `h` does: a guard goes to stop them, a child or
/// one of the old keeps clear, and the rest close in, unless no guard is in earshot and nobody
/// has gone for one: then the first to take it up runs to fetch the nearest.
fn role_for(p: &Person, people: &[Person], h: &mut HueAndCry) -> HueRole {
    if p.guard {
        return HueRole::Guard;
    }
    if p.frail {
        return HueRole::Keep;
    }
    let guard_on_it = people.iter().any(|q| q.guard && q.hue == Some(h.culprit));
    if h.fetching.is_none() && !h.accosted && !guard_on_it {
        let nearest = people
            .iter()
            .filter(|q| q.guard && q.e != h.culprit)
            .min_by(|a, b| {
                a.pos
                    .distance_squared(p.pos)
                    .total_cmp(&b.pos.distance_squared(p.pos))
            });
        if let Some(g) = nearest
            && g.pos.distance(h.last_seen.0) > HEAR_M
        {
            h.fetching = Some(p.e);
            return HueRole::Fetch(g.e);
        }
    }
    HueRole::Chase
}

/// The village's part before each resident's own step: the game settles with culprits,
/// crimes told of find their witnesses, trespassers are noticed by those whose house they are
/// in, the hue passes to those who hear it, a guard fetched takes it up, and a culprit nobody
/// has seen for a while has got away.
#[allow(clippy::too_many_arguments)]
pub(crate) fn raise_hues(
    c: &mut Crimes,
    residents: &mut Query<crate::days::ResidentItem, Without<crate::dead::Dead>>,
    bodies: &Query<&Transform>,
    focus: &[Entity],
    indoors: Option<&Indoors>,
    sight: &Sight,
    open: &[String],
    knows: &dyn Fn(Entity, Entity) -> bool,
    now: f64,
    events: &mut Vec<StoryEvent>,
) {
    if c.told.is_empty()
        && c.hues.is_empty()
        && c.settled.is_empty()
        && c.fetched.is_empty()
        && (focus.is_empty() || now < c.next_look)
    {
        return;
    }
    // Settled with, or gone: everyone lets them be.
    let mut over: Vec<Entity> = std::mem::take(&mut c.settled);
    over.extend(
        c.hues
            .iter()
            .map(|h| h.culprit)
            .filter(|&e| bodies.get(e).is_err()),
    );
    // Not seen for a while: they got away.
    for h in &c.hues {
        if now - h.last_seen.1 > LOSE_S && !over.contains(&h.culprit) {
            events.push(said("lost", h.culprit, None, h.crime, &h.place, 0.0));
            over.push(h.culprit);
        }
    }
    if !over.is_empty() {
        c.hues.retain(|h| !over.contains(&h.culprit));
        for mut item in residents.iter_mut() {
            if item
                .2
                .hue
                .is_some_and(|h| over.contains(&h.culprit) && h.role != HueRole::Warn)
            {
                item.2.hue = None;
                calm(item.7.as_deref_mut());
            }
        }
    }
    let people: Vec<Person> = residents
        .iter()
        .filter(|item| item.9.is_none_or(|n| !n.active) && !item.2.dead)
        .map(|item| Person {
            e: item.0,
            pos: item.3.translation,
            facing: (item.3.rotation * Vec3::NEG_Z)
                .with_y(0.0)
                .normalize_or_zero(),
            asleep: item.2.activity == Activity::Sleep && item.2.phase == crate::days::Phase::Using,
            frail: crate::errands::frail(&item.1.groups),
            guard: is_guard(item.1),
            home: item.1.home.clone(),
            hue: item.2.hue.map(|h| h.culprit),
        })
        .collect();
    let eye = |p: &Person| p.pos + DVec3::Y * 1.6;
    let mut give: Vec<(Entity, Hue)> = Vec::new();
    // Crimes told of: who saw.
    for t in std::mem::take(&mut c.told) {
        let Ok(ct) = bodies.get(t.culprit) else {
            continue;
        };
        let at = ct.translation;
        let chest = at + DVec3::Y;
        let place = room_name(indoors, at);
        let mut seen = false;
        let far = c.seen_far(t.culprit, WITNESS_M);
        for p in people.iter().filter(|p| p.e != t.culprit) {
            // The one it was done to felt it; others must see it (less far in the dark).
            if t.felt != Some(p.e)
                && !notices(
                    sight,
                    eye(p),
                    p.facing,
                    chest,
                    far,
                    p.asleep,
                    &[p.e, t.culprit],
                )
            {
                continue;
            }
            if !seen {
                seen = true;
                c.raise(t.culprit, t.crime, at, &place, now);
                events.push(said("hue", t.culprit, Some(p.e), t.crime, &place, 0.0));
            }
            events.push(said(
                "witnessed",
                t.culprit,
                Some(p.e),
                t.crime,
                &place,
                0.0,
            ));
            let h = c.hue_mut(t.culprit).expect("raised");
            let mut hue = Hue::new(t.culprit, h.crime, role_for(p, &people, h), now);
            hue.seen = Some((at, now));
            hue.next_shout = now;
            hue.aghast_until = now + 1.2;
            give.push((p.e, hue));
        }
    }
    // Someone in a house that is not theirs.
    if now >= c.next_look {
        c.next_look = now + 0.5;
        for &f in focus {
            if c.hue(f).is_some() {
                continue;
            }
            let Ok(ft) = bodies.get(f) else {
                continue;
            };
            let at = ft.translation;
            let room = room_name(indoors, at);
            if room.is_empty()
                || public_room(&room)
                || open.contains(&room)
                || c.welcome_in(f, &room)
            {
                continue;
            }
            // (One of the household walking in is at home.)
            let own = residents
                .get(f)
                .is_ok_and(|item| in_home(&room, &item.1.home));
            if own {
                continue;
            }
            // One of the household does the telling: the nearest grown one who sees them (a
            // child only when no grown one does).
            if people.iter().any(|p| p.hue == Some(f)) {
                continue;
            }
            let far = c.seen_far(f, WITNESS_M);
            let teller = people
                .iter()
                .filter(|p| p.e != f && in_home(&room, &p.home) && knows(p.e, f))
                .filter(|p| {
                    notices(
                        sight,
                        eye(p),
                        p.facing,
                        at + DVec3::Y,
                        far,
                        p.asleep,
                        &[p.e, f],
                    )
                })
                .min_by(|a, b| {
                    a.frail.cmp(&b.frail).then(
                        a.pos
                            .distance_squared(at)
                            .total_cmp(&b.pos.distance_squared(at)),
                    )
                });
            if let Some(p) = teller {
                let mut hue = Hue::new(f, Crime::Trespass, HueRole::Warn, now);
                hue.seen = Some((at, now));
                give.push((p.e, hue));
            }
        }
    }
    // The hue heard, and taken up.
    for h in &mut c.hues {
        h.shouts.retain(|(_, t)| now - t < HEAR_S + 3.0);
        let heard: Vec<DVec3> = h
            .shouts
            .iter()
            .filter(|(_, t)| now - t >= HEAR_S)
            .map(|(p, _)| *p)
            .collect();
        if heard.is_empty() {
            continue;
        }
        for p in &people {
            if p.e == h.culprit || p.hue.is_some() || give.iter().any(|(e, _)| *e == p.e) {
                continue;
            }
            let reach = if p.asleep { SLEEP_HEAR_M } else { HEAR_M };
            if heard.iter().any(|s| s.distance(p.pos) <= reach) {
                let mut hue = Hue::new(h.culprit, h.crime, role_for(p, &people, h), now);
                hue.next_shout = now + SHOUT_EVERY_S;
                give.push((p.e, hue));
            }
        }
    }
    // A guard fetched.
    for (g, culprit) in std::mem::take(&mut c.fetched) {
        if let Some(h) = c.hue(culprit) {
            let mut hue = Hue::new(culprit, h.crime, HueRole::Guard, now);
            hue.next_shout = now;
            give.retain(|(e, _)| *e != g);
            give.push((g, hue));
        }
    }
    for (e, hue) in give {
        let Ok(mut item) = residents.get_mut(e) else {
            continue;
        };
        let st = &mut item.2;
        match st.hue {
            // Already on it (a guard fetched becomes the guard).
            Some(old)
                if old.culprit == hue.culprit
                    && old.role != HueRole::Warn
                    && hue.role != HueRole::Guard => {}
            _ => st.hue = Some(hue),
        }
    }
}

/// What a resident does about the crime it knows of this step, the words it says and the
/// shouts it gives; `None` once it is over for them (back to their day). `culprit_at` is
/// where the culprit stands, `fetch_at` the guard it runs to fetch.
#[allow(clippy::too_many_arguments)]
pub(crate) fn hue_want(
    hue: &mut Hue,
    c: &mut Crimes,
    who: &Resident,
    a: &Around,
    culprit_at: Option<DVec3>,
    fetch_at: Option<DVec3>,
    events: &mut Vec<StoryEvent>,
    barks: &mut Barks,
    noise: &mut MessageWriter<NoiseEvent>,
    anim: Option<&mut AnimationParams>,
) -> Option<Want> {
    let now = a.now;
    let culprit = hue.culprit;
    let at = culprit_at?;
    if hue.role != HueRole::Warn && c.hue(culprit).is_none() {
        return None;
    }
    // It looks for them.
    if now >= hue.next_look {
        hue.next_look = now + LOOK_S;
        if notices(
            &a.sight,
            a.pos + DVec3::Y * 1.6,
            a.facing,
            at + DVec3::Y,
            WITNESS_M,
            false,
            &[a.me, culprit],
        ) {
            hue.seen = Some((at, now));
            if let Some(h) = c.hue_mut(culprit)
                && now >= h.last_seen.1
            {
                // Found again after a hunt: the places are forgotten.
                if !h.search.is_empty() && now - h.last_seen.1 >= crate::hunt::GRACE_S {
                    events.push(said(
                        "found",
                        culprit,
                        Some(a.me),
                        h.crime,
                        &room_name(a.indoors, at),
                        0.0,
                    ));
                    h.search.clear();
                    h.rings = 0;
                }
                h.last_seen = (at, now);
            }
        }
    }
    let sees = hue
        .seen
        .is_some_and(|(_, t)| now - t <= LOOK_S * 2.0 + 1e-6);
    // Where it takes them to be: where it saw them, or where the hue says they were.
    let known = [hue.seen, c.hue(culprit).map(|h| h.last_seen)]
        .into_iter()
        .flatten()
        .max_by(|x, y| x.1.total_cmp(&y.1))
        .map_or(at, |k| k.0);
    let place = room_name(a.indoors, a.pos);
    let mut want = Want {
        activity: Activity::Hue,
        look: Some(known),
        ..Default::default()
    };
    let flat = |p: DVec3| DVec2::new(p.x - a.pos.x, p.z - a.pos.z).length();
    // Sanctuary: stopped once and gone into a church, they may not be taken there. The watch
    // and the rest wait outside its door, where they would come out (as a medieval town
    // kept watch on a church for the forty days); out again, the guard stops them again.
    if let Some(ind) = a.indoors
        && matches!(hue.role, HueRole::Guard | HueRole::Chase)
    {
        let room = room_name(Some(ind), at);
        let inside = !room.is_empty() && sanctuary(&room);
        if let Some(h) = c.hue_mut(culprit) {
            if inside && h.accosted && !h.sanctuary {
                h.sanctuary = true;
                events.push(said("sanctuary", culprit, Some(a.me), h.crime, &room, 0.0));
            } else if !inside && h.sanctuary {
                // Out: stopped again.
                h.sanctuary = false;
                h.accosted = false;
            }
            if h.sanctuary {
                // They are known to be in there.
                h.last_seen = (at, now);
                hue.seen = Some((at, now));
                let out = if hue.role == HueRole::Guard {
                    1.6
                } else {
                    3.0 + (crate::errands::mix(&who.id) % 100) as f64 / 50.0
                };
                if let Some((wait, door)) = outside_door(ind, &room, a.pos, out) {
                    // The rest spread round the door, not in one heap.
                    let wait = if hue.role == HueRole::Guard {
                        wait
                    } else {
                        let k = (crate::errands::mix((&who.id, 1u8)) % 5) as f64 - 2.0;
                        let along = (wait - door).with_y(0.0).normalize_or_zero();
                        let side = DVec3::new(-along.z, 0.0, along.x);
                        wait + side * k * 1.3
                    };
                    want.at = Some(wait);
                    want.look = Some(door + DVec3::Y * 1.2);
                    want.run = flat(wait) > 8.0;
                    return Some(want);
                }
            }
        }
    }
    // Shouting what it sees, so the hue goes on.
    if sees && now >= hue.next_shout && hue.role != HueRole::Warn {
        hue.next_shout = now + SHOUT_EVERY_S;
        // (A killer is cried as one: "Murder!", not "Stop, thief!"; an impostor as one.)
        let line = match line_for(hue.role, false) {
            BarkLine::HueAndCry if hue.crime == Crime::Murder => BarkLine::Murder,
            BarkLine::HueAndCry if hue.crime == Crime::Impersonation => BarkLine::NoWatchman,
            line => line,
        };
        barks.say(now, a.me, line, a.pos, noise);
        if let Some(h) = c.hue_mut(culprit) {
            h.shouts.push((a.pos, now));
        }
    }
    // A new mark when they have moved on, or when the goal from the old one would leave it
    // out of talking reach of them (a few short steps away add up).
    let goal_near = |hue: &mut Hue, gap: f64| {
        if hue.goal.is_none_or(|g| g.distance(known) > gap + 0.4)
            || hue.mark.is_none_or(|m| m.distance(known) > STEP_M)
        {
            hue.mark = Some(known);
            hue.goal = Some(crate::errands::gap_point(a.pos, known, gap));
        }
    };
    // Lost sight of: the guards and the able-bodied look for them.
    if matches!(hue.role, HueRole::Guard | HueRole::Chase) && !sees {
        if let Some(w) = crate::hunt::hunt_want(hue, c, who, a, &want, events, barks, noise) {
            return Some(w);
        }
    } else {
        hue.hunt = None;
    }
    match hue.role {
        HueRole::Warn => {
            // The owner keeps an eye on them in the house itself (it hears them, too).
            let them = at;
            want.look = Some(them);
            // Welcomed in after all (the game said so): no more telling.
            if c.welcome_in(culprit, &room_name(a.indoors, them)) {
                return None;
            }
            if !in_home(&room_name(a.indoors, them), &who.home) {
                let left = *hue.left.get_or_insert_with(|| {
                    events.push(said("left", culprit, Some(a.me), hue.crime, &who.home, 0.0));
                    now
                });
                if now - left > LEFT_WATCH_S {
                    return None;
                }
                want.at = hue.goal.or(Some(a.pos));
                return Some(want);
            }
            hue.left = None;
            if hue.goal.is_none_or(|g| g.distance(them) > TALK_M + 0.4)
                || hue.mark.is_none_or(|m| m.distance(them) > STEP_M)
            {
                hue.mark = Some(them);
                hue.goal = Some(crate::errands::gap_point(a.pos, them, TALK_M));
            }
            if flat(them) <= TALK_M + 0.5 && now >= hue.next_warn {
                if hue.warned < WARNINGS {
                    hue.warned += 1;
                    hue.next_warn = now + WARN_S;
                    barks.say(now, a.me, BarkLine::GetOut, a.pos, noise);
                    events.push(said(
                        "trespass",
                        culprit,
                        Some(a.me),
                        Crime::Trespass,
                        &place,
                        f64::from(hue.warned),
                    ));
                } else {
                    // Told and told again: the hue and cry.
                    c.raise(culprit, Crime::Trespass, them, &place, now);
                    events.push(said(
                        "hue",
                        culprit,
                        Some(a.me),
                        Crime::Trespass,
                        &place,
                        0.0,
                    ));
                    hue.role = if is_guard(who) {
                        HueRole::Guard
                    } else if crate::errands::frail(&who.groups) {
                        HueRole::Keep
                    } else {
                        HueRole::Chase
                    };
                    hue.seen = Some((them, now));
                    hue.next_shout = now;
                    hue.goal = None;
                }
            }
            want.at = hue.goal;
            want.run = flat(them) > 8.0;
        }
        HueRole::Guard => {
            goal_near(hue, TALK_M);
            if flat(known) <= TALK_M + 0.5
                && sees
                && let Some(h) = c.hue_mut(culprit)
                && !h.accosted
            {
                h.accosted = true;
                hue.said = true;
                barks.say(now, a.me, BarkLine::Halt, a.pos, noise);
                events.push(said("accost", culprit, Some(a.me), h.crime, &place, 0.0));
            }
            want.at = hue.goal;
            want.run = flat(known) > 3.0;
        }
        HueRole::Chase => {
            let resisted = c.hue(culprit).is_some_and(|h| h.resisted);
            if hue.goal.is_none()
                || hue.mark.is_none_or(|m| m.distance(known) > STEP_M)
                || (resisted && hue.goal.is_some_and(|g| flat_to(g, known) > GRAB_M + 0.3))
            {
                hue.mark = Some(known);
                hue.goal = Some(if resisted {
                    crate::errands::gap_point(a.pos, known, GRAB_M)
                } else {
                    ring_point(known, a.pos, &who.id)
                });
            }
            want.at = hue.goal;
            want.run = flat(known) > 5.0;
        }
        HueRole::Keep => {
            if hue.goal.is_none() || hue.mark.is_none_or(|m| m.distance(known) > 3.0) {
                hue.mark = Some(known);
                hue.goal = Some(keep_point(known, a.pos, &who.id));
            }
            want.at = hue.goal;
            want.run = flat(known) < KEEP_M[0] - 2.0;
        }
        HueRole::Fetch(guard) => match fetch_at {
            Some(g) => {
                want.look = Some(g);
                want.run = true;
                if hue.goal.is_none() || hue.mark.is_none_or(|m| m.distance(g) > STEP_M) {
                    hue.mark = Some(g);
                    hue.goal = Some(crate::errands::gap_point(a.pos, g, TALK_M));
                }
                want.at = hue.goal;
                if flat(g) <= TALK_M + 0.6 && !hue.said {
                    hue.said = true;
                    barks.say(now, a.me, BarkLine::FetchGuard, a.pos, noise);
                    events.push(said("report", culprit, Some(guard), hue.crime, &place, 0.0));
                    c.fetched.push((guard, culprit));
                    hue.role = HueRole::Chase;
                    hue.goal = None;
                }
            }
            None => {
                hue.role = HueRole::Chase;
                hue.goal = None;
                want.at = Some(a.pos);
            }
        },
    }
    // Shocked at what it saw; the children and the old stay shocked.
    let aghast = if hue.role == HueRole::Keep || now < hue.aghast_until {
        1.0
    } else {
        0.0
    };
    if let Some(an) = anim
        && an.values.get("aghast").copied().unwrap_or(0.0) != aghast
    {
        an.set("aghast", aghast);
    }
    Some(want)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rings_and_keeps_are_at_their_distances_on_the_near_side() {
        let them = DVec3::new(10.0, 0.0, 5.0);
        for k in 0..30 {
            let id = format!("npc.v{k}");
            let me = them + DVec3::new(-8.0, 0.0, 1.0);
            let r = ring_point(them, me, &id);
            let d = r.distance(them);
            assert!((RING_M[0] - 1e-6..=RING_M[1] + 1e-6).contains(&d), "{d}");
            assert!(r.x < them.x + 2.0, "ring point on the far side: {r}");
            let k = keep_point(them, me, &id);
            let d = k.distance(them);
            assert!((KEEP_M[0] - 1e-6..=KEEP_M[1] + 1e-6).contains(&d), "{d}");
            assert!(k.x < them.x, "keep point on the far side: {k}");
        }
    }

    #[test]
    fn inns_churches_and_markets_are_open_to_all() {
        for n in ["town.inn", "valley.tavern.taproom", "town.chapel", "market"] {
            assert!(public_room(n), "{n}");
        }
        for n in [
            "town.ward",
            "town.smithy",
            "valley.mill.loft",
            "town.spinnery",
        ] {
            assert!(!public_room(n), "{n}");
        }
    }
}
