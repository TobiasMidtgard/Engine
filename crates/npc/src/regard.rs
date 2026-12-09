//! Villagers treat you by your name: what each thinks of you ([`Regard`], written by the
//! game's reputation rules) shows in how they meet you.
//!
//! * **Honoured and above.** Those about who see you within [`HAIL_M`] hail you ("Well met!",
//!   [`BarkLine::Hail`]), and a few ([`ADMIRERS`] at a time, once a day each) leave what they
//!   are doing to come up to you, face you with a hand raised and stand a moment
//!   ([`ADMIRE_S`]) before going back. A keeper at its stall or counter calls you over
//!   ("Welcome back!", [`BarkLine::Welcome`]) once a day.
//! * **Known and respected.** They greet you from further off ([`FRIEND_M`]) than a stranger
//!   is greeted ([`crate::chat::GREET_M`]).
//! * **Distrusted.** No greeting; one you come near ([`COLD_M`]) stops, keeps you in sight,
//!   steps back out of your way and mutters (the wary villager of [`crate::word`]). People
//!   keep those they dislike further off (Hall's proxemics; Argyle and Dean's affiliative
//!   equilibrium).
//! * **Hated.** The same from further off ([`HATE_M`]), and a keeper turns you away (`shun`).
//! * **The watch.** A guard who thinks ill of you and sees you ([`SHADOW_SEE_M`]) says so
//!   ("I've my eye on you", [`BarkLine::EyeOnYou`]) and follows you about at a distance
//!   ([`SHADOW_GAP_M`]) for a while ([`SHADOW_S`]), as Kingdom Come's and Skyrim's guards do.
//! * **A known killer** (`fears`): they run from you as from a wolf ([`crate::danger`]),
//!   fetching their children first; the watch does not.
//!
//! Story words ([`StoryEvent`], actor = you, target = the villager, item = its tier's name):
//! `hail`, `welcome`, `wary`, `shun`, `shadow`.

use engine_core::prelude::*;
use engine_world::animation::AnimationParams;
use engine_world::{Regard, RegardTier, StoryEvent};

use crate::bark::{BarkLine, Barks};
use crate::days::{Activity, Around, Phase, Want};
use crate::word::{Wary, Word};
use crate::world_model::Sight;

/// The honoured are hailed from this far (meters).
pub const HAIL_M: f64 = 10.0;
/// The known and respected are greeted from this far (meters).
pub const FRIEND_M: f64 = 6.0;
/// The distrusted are kept clear of within this (meters), the hated within this.
pub const COLD_M: f64 = 6.0;
pub const HATE_M: f64 = 14.0;
/// At most this many come up to one honoured at a time; each stands this long (seconds),
/// once there, this far off (meters), and goes back if they walk off this far (meters).
pub const ADMIRERS: usize = 3;
pub const ADMIRE_S: f64 = 6.0;
pub const ADMIRE_GAP_M: f64 = 1.9;
pub const ADMIRE_LEAVE_M: f64 = 13.0;
/// One that can't get up to them in this long gives up (seconds).
pub const ADMIRE_COME_S: f64 = 20.0;
/// A keeper welcomes the honoured this near (meters).
pub const WELCOME_M: f64 = 5.0;
/// A guard who thinks ill of you sees you this far (meters), follows this far behind
/// (meters) for this long (seconds), and not again for this long (seconds).
pub const SHADOW_SEE_M: f64 = 20.0;
pub const SHADOW_GAP_M: f64 = 7.0;
pub const SHADOW_S: f64 = 45.0;
pub const SHADOW_EVERY_S: f64 = 600.0;
/// Out of the shadowing guard's sight this long, it gives up (seconds).
pub const SHADOW_LOST_S: f64 = 10.0;
/// How often villagers look about for you (seconds).
pub const LOOK_S: f64 = 0.4;

/// The side of `focus` (at `at`) a new admirer coming from `me` stands: the first on its own
/// side, the next two about 50 degrees either side of it, so they stand in an arc.
fn admire_side(admiring: &[(Entity, Admire)], focus: Entity, me: DVec3, at: DVec3) -> DVec2 {
    let own = DVec2::new(me.x - at.x, me.z - at.z)
        .try_normalize()
        .unwrap_or(DVec2::X);
    let mut others = admiring.iter().filter(|(_, a)| a.focus == focus);
    let Some((_, first)) = others.next() else {
        return own;
    };
    let turn = if others.next().is_none() {
        0.9_f64
    } else {
        -0.9
    };
    DVec2::from_angle(turn).rotate(first.side)
}

/// The name a tier goes by in story words.
pub fn tier_name(t: RegardTier) -> &'static str {
    match t {
        RegardTier::Hated => "hated",
        RegardTier::Distrusted => "distrusted",
        RegardTier::Unknown => "unknown",
        RegardTier::Known => "known",
        RegardTier::Respected => "respected",
        RegardTier::Honoured => "honoured",
        RegardTier::Revered => "revered",
    }
}

/// One come up to greet someone they honour.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Admire {
    pub focus: Entity,
    pub since: f64,
    /// When it got up to them.
    pub arrived: Option<f64>,
    /// Which side of them it stands (a unit step on the ground from them): those who come
    /// up together stand in an arc in front of them, not one behind another.
    pub side: DVec2,
}

/// A guard following someone it thinks ill of.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shadow {
    pub focus: Entity,
    pub since: f64,
    /// Where it last saw them, and when.
    pub seen: (DVec3, f64),
}

/// How the village meets those it has a name for.
#[derive(Resource, Debug, Default, Clone)]
pub struct Regards {
    /// This step's regards (person, what it thinks).
    pub of: Vec<(Entity, Regard)>,
    pub admiring: Vec<(Entity, Admire)>,
    pub shadowing: Vec<(Entity, Shadow)>,
    /// (person, focus, day): came up to them today; (keeper, focus, day): welcomed them.
    pub(crate) admired: Vec<(Entity, Entity, u64)>,
    pub(crate) welcomed: Vec<(Entity, Entity, u64)>,
    /// (guard, focus, when): followed them.
    pub(crate) shadowed: Vec<(Entity, Entity, f64)>,
    pub(crate) next_look: f64,
    /// Nobody minds a name (films, tests).
    pub quiet: bool,
}

impl Regards {
    /// What `who` thinks of `focus`, if it has a name for them.
    pub fn of(&self, who: Entity, focus: Entity) -> Option<Regard> {
        if self.quiet {
            return None;
        }
        self.of
            .iter()
            .find(|(e, r)| *e == who && r.of == focus)
            .map(|(_, r)| *r)
    }

    /// Coming up to someone or following them.
    pub fn busy(&self, who: Entity) -> bool {
        self.admiring.iter().any(|(e, _)| *e == who)
            || self.shadowing.iter().any(|(e, _)| *e == who)
    }

    /// How far off `who` greets `focus` (a stranger at the usual distance), and with what;
    /// `None`: it won't greet them.
    pub fn greeting(&self, who: Entity, focus: Entity) -> Option<(f64, BarkLine)> {
        match self.of(who, focus) {
            None => Some((crate::chat::GREET_M, BarkLine::Greet)),
            Some(r) if r.fears || r.tier.ill() => None,
            Some(r) if r.tier >= RegardTier::Honoured => Some((HAIL_M, BarkLine::Hail)),
            Some(r) if r.tier >= RegardTier::Known => Some((FRIEND_M, BarkLine::Greet)),
            Some(_) => Some((crate::chat::GREET_M, BarkLine::Greet)),
        }
    }

    /// (person, the one it fears): those who know someone for a killer.
    pub fn afraid(&self) -> Vec<(Entity, Entity)> {
        if self.quiet {
            return Vec::new();
        }
        self.of
            .iter()
            .filter(|(_, r)| r.fears)
            .map(|(e, r)| (*e, r.of))
            .collect()
    }
}

fn said(kind: &str, focus: Entity, who: Entity, tier: RegardTier) -> StoryEvent {
    StoryEvent {
        kind: kind.into(),
        actor: Some(focus),
        target: Some(who),
        item: tier_name(tier).into(),
        ..Default::default()
    }
}

/// The village meets those it has a name for: who comes up to hail them, who keeps clear,
/// which keeper welcomes or turns them away, which guard follows them. After the talk and the
/// word, before each villager's own step.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tend_regard(
    r: &mut Regards,
    word: &mut Word,
    residents: &mut Query<crate::days::ResidentItem, Without<crate::dead::Dead>>,
    bodies: &Query<&Transform>,
    focus: &[Entity],
    sight: &Sight,
    busy: &dyn Fn(Entity) -> bool,
    knows: &dyn Fn(Entity, Entity) -> bool,
    now: f64,
    day: u64,
    events: &mut Vec<StoryEvent>,
    barks: &mut Barks,
) {
    let at_of = |f: Entity| bodies.get(f).ok().map(|t| t.translation);
    // Done with: stood long enough, or they walked off; followed long enough, or lost.
    r.admiring.retain(|(e, a)| {
        let near = at_of(a.focus)
            .zip(bodies.get(*e).ok())
            .is_some_and(|(f, t)| f.distance(t.translation) <= ADMIRE_LEAVE_M);
        let time = match a.arrived {
            Some(t) => now - t <= ADMIRE_S,
            None => now - a.since <= ADMIRE_COME_S,
        };
        time && near && !busy(*e)
    });
    r.shadowing
        .retain(|(e, s)| now - s.since <= SHADOW_S && now - s.seen.1 <= SHADOW_LOST_S && !busy(*e));
    r.admired.retain(|&(_, _, d)| d + 1 >= day);
    r.welcomed.retain(|&(_, _, d)| d + 1 >= day);
    r.shadowed.retain(|&(_, _, t)| now - t < SHADOW_EVERY_S);
    if r.quiet || r.of.is_empty() || now < r.next_look {
        return;
    }
    r.next_look = now + LOOK_S;
    for &f in focus {
        let Some(fat) = at_of(f) else { continue };
        for mut item in residents.iter_mut() {
            let me = item.0;
            let Some(reg) = r.of(me, f) else { continue };
            let st = &*item.2;
            if me == f
                || item.8
                || item.9.is_some_and(|n| n.active)
                || item.10.is_some()
                || st.alarm.is_some()
                || st.hue.is_some()
                || st.fright.is_some()
                || st.at_body.is_some()
                || busy(me)
                || (st.activity == Activity::Sleep && st.phase == Phase::Using)
            {
                continue;
            }
            let pos = item.3.translation;
            let facing = (item.3.rotation * Vec3::NEG_Z)
                .with_y(0.0)
                .normalize_or_zero();
            let guard = crate::law::is_guard(item.1);
            let keeping =
                st.phase == Phase::Using && matches!(st.action.as_str(), "sell" | "serve");
            // (The watch looks about it.)
            let look = if guard {
                (fat - pos).as_vec3().with_y(0.0).normalize_or(facing)
            } else {
                facing
            };
            let sees = |far: f64| {
                knows(me, f)
                    && crate::law::notices(
                        sight,
                        pos + DVec3::Y * 1.6,
                        look,
                        fat + DVec3::Y,
                        far,
                        false,
                        &[me, f],
                    )
            };
            let ill = reg.tier.ill() || reg.fears;
            // The watch follows one it thinks ill of.
            if ill {
                if guard {
                    let following = r.shadowing.iter_mut().find(|(e, _)| *e == me);
                    if let Some((_, s)) = following {
                        if sees(SHADOW_SEE_M + SHADOW_GAP_M) {
                            s.seen = (fat, now);
                        }
                    } else if !r.shadowed.iter().any(|&(g, ff, _)| g == me && ff == f)
                        && sees(SHADOW_SEE_M)
                    {
                        r.shadowing.push((
                            me,
                            Shadow {
                                focus: f,
                                since: now,
                                seen: (fat, now),
                            },
                        ));
                        r.shadowed.push((me, f, now));
                        item.2.chat = None;
                        barks.say_quietly(now, me, BarkLine::EyeOnYou, pos);
                        events.push(said("shadow", f, me, reg.tier));
                    }
                    continue;
                }
                // Keeps clear of them: the wary villager of the word.
                let far = if reg.tier == RegardTier::Hated || reg.fears {
                    HATE_M
                } else {
                    COLD_M
                };
                if !sees(far) {
                    continue;
                }
                match word.wary.iter_mut().find(|(e, _)| *e == me) {
                    Some((_, w)) if w.culprit == f => w.seen = (fat, now),
                    Some(_) => {}
                    None => {
                        word.wary.push((
                            me,
                            Wary {
                                culprit: f,
                                seen: (fat, now),
                                stay: pos,
                                back: None,
                                muttered: false,
                            },
                        ));
                        item.2.chat = None;
                        events.push(said("wary", f, me, reg.tier));
                    }
                }
                if keeping
                    && reg.tier == RegardTier::Hated
                    && pos.distance(fat) <= crate::word::SHUN_M
                    && !word
                        .shunned
                        .iter()
                        .any(|&(e, c, t)| e == me && c == f && now - t < crate::word::SHUN_EVERY_S)
                {
                    word.shunned
                        .retain(|&(_, _, t)| now - t < crate::word::SHUN_EVERY_S);
                    word.shunned.push((me, f, now));
                    events.push(said("shun", f, me, reg.tier));
                }
                continue;
            }
            if reg.tier < RegardTier::Honoured {
                continue;
            }
            // A keeper calls the honoured over.
            if keeping {
                if pos.distance(fat) <= WELCOME_M
                    && !r
                        .welcomed
                        .iter()
                        .any(|&(k, ff, d)| k == me && ff == f && d == day)
                    && sees(WELCOME_M)
                {
                    r.welcomed.push((me, f, day));
                    barks.say_quietly(now, me, BarkLine::Welcome, pos);
                    events.push(said("welcome", f, me, reg.tier));
                }
                continue;
            }
            // Those about come up to hail them.
            // (Those about, walking or talking in the street, or leaning on a wall; not one
            // at its anvil or at table.)
            let about = matches!(st.activity, Activity::Wander | Activity::Chat)
                || st.phase == Phase::Going
                || (st.phase == Phase::Using && st.action == "lean");
            if about
                && r.admiring.iter().filter(|(_, a)| a.focus == f).count() < ADMIRERS
                && !r
                    .admired
                    .iter()
                    .any(|&(e, ff, d)| e == me && ff == f && d == day)
                && pos.distance(fat) <= HAIL_M
                && sees(HAIL_M)
            {
                let side = admire_side(&r.admiring, f, pos, fat);
                r.admiring.push((
                    me,
                    Admire {
                        focus: f,
                        since: now,
                        arrived: None,
                        side,
                    },
                ));
                r.admired.push((me, f, day));
                item.2.chat = None;
                barks.say_quietly(now, me, BarkLine::Hail, pos);
                events.push(said("hail", f, me, reg.tier));
            }
        }
    }
}

/// What one coming up to hail someone, or a guard following someone, does this step; `None`:
/// neither.
pub(crate) fn regard_want(
    r: &mut Regards,
    a: &Around,
    bodies: &Query<&Transform>,
    anim: Option<&mut AnimationParams>,
) -> Option<Want> {
    if let Some((_, ad)) = r.admiring.iter_mut().find(|(e, _)| *e == a.me) {
        let f = bodies.get(ad.focus).ok()?.translation;
        let flat = DVec2::new(f.x - a.pos.x, f.z - a.pos.z).length();
        let spot = DVec3::new(
            f.x + ad.side.x * ADMIRE_GAP_M,
            a.pos.y,
            f.z + ad.side.y * ADMIRE_GAP_M,
        );
        let there = ad.arrived.is_some()
            || DVec2::new(spot.x - a.pos.x, spot.z - a.pos.z).length() <= 0.5
            || flat <= ADMIRE_GAP_M - 0.4;
        if there && ad.arrived.is_none() {
            ad.arrived = Some(a.now);
        }
        // A hand up as it comes near, down after a moment.
        let up =
            flat <= ADMIRE_GAP_M + 2.5 && ad.arrived.is_none_or(|t| a.now - t <= ADMIRE_S - 2.0);
        crate::chat::hands(anim, if up { 0.9 } else { 0.0 }, 1);
        return Some(Want {
            activity: Activity::Greet,
            at: Some(if there { a.pos } else { spot }),
            look: Some(f),
            facing: Some((f - a.pos).as_vec3().with_y(0.0).normalize_or_zero()),
            ..Default::default()
        });
    }
    let (_, s) = r.shadowing.iter().find(|(e, _)| *e == a.me)?;
    let f = bodies.get(s.focus).ok().map_or(s.seen.0, |t| t.translation);
    let flat = DVec2::new(f.x - a.pos.x, f.z - a.pos.z).length();
    Some(Want {
        activity: Activity::Shadow,
        at: Some(if flat > SHADOW_GAP_M + 1.5 {
            crate::errands::gap_point(a.pos, f, SHADOW_GAP_M)
        } else {
            a.pos
        }),
        look: Some(f),
        run: flat > SHADOW_GAP_M + 10.0,
        ..Default::default()
    })
}
