//! Villagers stop to talk, talk at table, and greet you.
//!
//! * **Meeting in the street.** Two residents out and about (walking somewhere, or standing
//!   about) who come within [`MEET_M`] of each other and see each other may stop and talk:
//!   whether they do is a hash of the two and the day ([`STOP_CHANCE`]), so the same pair
//!   decides the same way all day, and each pair decides once a day. They step to the two
//!   sides of a small circle and face each other at a conversational distance, and talk for a
//!   while ([`CHAT_S`]), then go on to where their day was taking them. A third or fourth who
//!   passes may join ([`JOIN_CHANCE`]); the circle opens to take them, everyone spaced round it
//!   facing its middle (Kendon's F-formation: the members share the space between them, the
//!   "o-space", and stand on a ring round it). After a talk they don't stop again for a while
//!   ([`COOLDOWN_S`]).
//! * **Turns.** In every group one talks at a time, for a few seconds ([`TURN_S`]), with the
//!   hands (the `talk_gesture` param, `talk_gesture_kind` picking the gesture), and the others
//!   look at whoever is talking; now and then nobody does for a moment.
//! * **At table.** Those sitting near each other in one room to eat or drink (a household at
//!   dinner, a table in the inn) talk the same way, by turns, without getting up.
//! * **Greeting you.** A resident who passes close to you ([`GREET_M`]) and sees you greets you
//!   once a day ("Good day", [`BarkLine::Greet`], quietly: a greeting is no alarm), waving a
//!   hand as they say it.
//! * **Greeting each other.** Two who stop in the street greet as they come up, both at once,
//!   face to face ([`Greeting`]): kin of other households (one surname) embrace, other grown
//!   folk mostly shake hands, and a child (or one of the rest) gets a nod; those of one
//!   household just talk. Each is held at the greeting's distance on the line between them for
//!   its length (the animation's `shake_hands` [`SHAKE_APART_M`] apart, `embrace`
//!   [`EMBRACE_APART_M`]), then steps back to talking distance. One who joins a circle nods to
//!   it. When a talk is over, they go their ways with a wave.
//! * **Hands and heads.** Now and then whoever talks shrugs, points off (`point_at`) or
//!   scratches its head instead of talking with its hands, and those listening nod (`nod_yes`)
//!   or shake their heads part way into a turn ([`SHRUG_IN_100`] and the rest). Those
//!   listening in the street fold their arms or put their hands on their hips, by their habit
//!   ([`stance`]), shifting as the talk goes on; so do those standing about, watching a show
//!   or hearing the crier, and a shopkeeper at its board with nobody to serve.
//! * **Fidgets.** Everyone awake and out of a talk has the animation's idle fidgets on
//!   ([`fidget`]): standing still they look round, roll their shoulders, rub their hands now
//!   and then; in a talk they are off (the nods and gestures are the talk's).
//!
//! A handshake and an embrace among equals, a nod (or a bow, a doffed hat) to the rest:
//! Bremmer & Roodenburg (eds.), *A Cultural History of Gesture* (1991), Roodenburg's chapter
//! on the Dutch Republic in it; the embrace among kin and close friends, the handshake spreading
//! among equals through the seventeenth century. Listeners nod and shake their heads as
//! back-channel (Kendon, *Gesture: Visible Action as Utterance*, 2004; McClave 2000, "Linguistic
//! functions of head movements in the context of speech", J. Pragmatics 32).

use std::hash::Hash;

use engine_core::prelude::*;
use engine_world::animation::AnimationParams;

use crate::bark::Barks;
use crate::days::{Activity, Around, Phase, Want};
use crate::world_model::Sight;

/// Two who come this near and see each other meet (meters).
pub const MEET_M: f64 = 4.5;
/// The share of pairs who stop and talk when they meet (decided once a day for each pair).
pub const STOP_CHANCE: f64 = 0.4;
/// A passer this near a group may join it (meters), and does with this chance; groups take
/// up to [`GROUP_MAX`].
pub const JOIN_M: f64 = 5.0;
pub const JOIN_CHANCE: f64 = 0.5;
pub const GROUP_MAX: usize = 4;
/// How long a talk in the street lasts (seconds, between the two by a hash).
pub const CHAT_S: [f64; 2] = [25.0, 80.0];
/// After a talk, no new one for this long (seconds).
pub const COOLDOWN_S: f64 = 120.0;
/// Neighbours in a talking circle stand this far apart (meters); two face each other this far
/// apart.
pub const SPACING_M: f64 = 1.1;
/// A turn at talking lasts this long (seconds, by a hash); one turn in this many is a pause.
pub const TURN_S: [f64; 2] = [1.6, 4.5];
pub const PAUSE_EVERY: u64 = 7;
/// Seated within this of each other in one room is one table (meters).
pub const TABLE_M: f64 = 2.8;
/// A resident this near you who sees you greets you, once a day (meters); its hand stays up
/// this long (seconds).
pub const GREET_M: f64 = 4.0;
pub const GREET_S: f64 = 1.3;
/// How often residents look for someone to meet (seconds).
pub const LOOK_S: f64 = 0.5;

/// The animation module's greetings, stood this far apart (root to root, m; its
/// `SHAKE_APART` and `EMBRACE_APART`), and how long each plays (s; its `HANDSHAKE_SECS`,
/// `EMBRACE_SECS`, `NOD_SECS`).
pub const SHAKE_APART_M: f64 = 0.95;
pub const EMBRACE_APART_M: f64 = 0.36;
pub const SHAKE_S: f64 = 3.0;
pub const EMBRACE_S: f64 = 3.8;
pub const NOD_S: f64 = 1.2;
/// Both this near their places (m) and the greeting begins.
pub const GREET_THERE_M: f64 = 0.45;
/// Not both there by this long after they met (s): they talk without it.
pub const GREET_WAIT_S: f64 = 8.0;
/// Grown folk not of one blood shake hands, in a hundred (else a nod).
pub const SHAKE_IN_100: u64 = 70;
/// In a hundred turns, whoever talks shrugs, points off, or scratches its head instead.
pub const SHRUG_IN_100: u64 = 12;
pub const POINT_IN_100: u64 = 9;
pub const SCRATCH_IN_100: u64 = 6;
/// In a hundred turns, each listening nods, or shakes its head.
pub const NOD_IN_100: u64 = 35;
pub const HEAD_SHAKE_IN_100: u64 = 7;
/// Of a hundred people, those who fold their arms standing about, and those who put their
/// hands on their hips; the rest keep them down.
pub const CROSS_IN_100: u64 = 45;
pub const HIPS_IN_100: u64 = 30;
/// Those standing about shift their stance this often (s), dropping it one time in
/// [`SHIFT_OFF_IN`].
pub const SHIFT_S: f64 = 40.0;
pub const SHIFT_OFF_IN: u64 = 4;

/// How two who stop in the street greet each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Greeting {
    /// A nod each (the animation's `nod_yes`), where they stand.
    Nod,
    /// A handshake (`shake_hands`), [`SHAKE_APART_M`] apart.
    Shake,
    /// An embrace (`embrace`), [`EMBRACE_APART_M`] apart.
    Embrace,
}

impl Greeting {
    pub fn trigger(self) -> &'static str {
        match self {
            Greeting::Nod => "nod_yes",
            Greeting::Shake => "shake_hands",
            Greeting::Embrace => "embrace",
        }
    }

    /// How long it lasts (s).
    pub fn secs(self) -> f64 {
        match self {
            Greeting::Nod => NOD_S,
            Greeting::Shake => SHAKE_S,
            Greeting::Embrace => EMBRACE_S,
        }
    }

    /// How far apart the two stand for it (`None`: where they are).
    pub fn apart(self) -> Option<f64> {
        match self {
            Greeting::Nod => None,
            Greeting::Shake => Some(SHAKE_APART_M),
            Greeting::Embrace => Some(EMBRACE_APART_M),
        }
    }
}

/// One of two who meet, as the greeting sees it.
#[derive(Debug, Clone, Copy)]
pub struct Kin<'a> {
    pub id: &'a str,
    /// Its household (else its home).
    pub house: &'a str,
    /// Its family name (empty: none known).
    pub surname: &'a str,
    pub child: bool,
}

/// How `a` and `b` greet on `day` (`None`: of one household, they just talk). Kin of other
/// households embrace; a child gets a nod; other grown folk shake hands, or nod, by the pair
/// and the day.
pub fn greeting(a: &Kin, b: &Kin, day: u64) -> Option<Greeting> {
    if !a.house.is_empty() && a.house == b.house {
        return None;
    }
    if a.child || b.child {
        return Some(Greeting::Nod);
    }
    if !a.surname.is_empty() && a.surname == b.surname {
        return Some(Greeting::Embrace);
    }
    let (x, y) = if a.id < b.id {
        (a.id, b.id)
    } else {
        (b.id, a.id)
    };
    Some(if mix((x, y, day, "greet")) % 100 < SHAKE_IN_100 {
        Greeting::Shake
    } else {
        Greeting::Nod
    })
}

/// A greeting under way: how, and when it began (`None`: still coming up to it).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Greet {
    pub how: Greeting,
    pub began: Option<f64>,
}

/// How one stands about with its hands free.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Stance {
    #[default]
    Down,
    /// Arms folded (the animation's `cross_arms`).
    Crossed,
    /// Hands on the hips (`hands_on_hips`).
    Hips,
}

/// Its habit standing about: arms folded, hands on hips, or neither (children keep them
/// down).
pub fn habit(id: &str, child: bool) -> Stance {
    if child {
        return Stance::Down;
    }
    habit_by(mix((id, "stance")))
}

/// A habit standing about from a hash of whoever it is.
pub(crate) fn habit_by(h: u64) -> Stance {
    match h % 100 {
        h if h < CROSS_IN_100 => Stance::Crossed,
        h if h < CROSS_IN_100 + HIPS_IN_100 => Stance::Hips,
        _ => Stance::Down,
    }
}

/// How one standing about with its hands free stands now: by its habit, shifting every
/// [`SHIFT_S`] (`beat`: something of its own that moves on, as the turns of its talk).
pub fn stance(id: &str, child: bool, beat: u64) -> Stance {
    if mix((id, beat, "shift")).is_multiple_of(SHIFT_OFF_IN) {
        Stance::Down
    } else {
        habit(id, child)
    }
}

/// Holding something, or the hands busy with something else (a basket, a lantern, a wave,
/// talking with them, warming them): no folding of arms.
pub(crate) fn hands_full(an: &AnimationParams) -> bool {
    const BUSY: [&str; 16] = [
        "basket",
        "lantern",
        "hold_hands",
        "jeer",
        "cheer",
        "clap",
        "toast",
        "warm_hands",
        "wave",
        "talk_gesture",
        "supporting",
        "cover_head",
        "afraid",
        "aghast",
        "surrender",
        "cower",
    ];
    an.values
        .iter()
        .any(|(k, &v)| v > 0.01 && (k.starts_with("carry_") || BUSY.contains(&k.as_str())))
        || an.values.get("chill").copied().unwrap_or(0.0) > 0.3
}

/// The animation's idle fidgets (`fidget`, 0 or 1: looking round, rolling the shoulders,
/// rubbing the hands, shading the eyes, brushing a sleeve, a yawn, now and then while
/// standing still with nothing else played over): up for the ambient, off in a talk (set
/// only when it changes).
pub(crate) fn fidget(anim: Option<&mut AnimationParams>, on: bool) {
    let Some(an) = anim else {
        return;
    };
    let v = if on { 1.0 } else { 0.0 };
    if an.values.get("fidget").copied().unwrap_or(0.0) != v {
        an.set("fidget", v);
    }
}

/// Sets the stance params (only when they change: setting one allocates).
pub(crate) fn set_stance(anim: Option<&mut AnimationParams>, s: Stance) {
    let Some(an) = anim else {
        return;
    };
    let s = if s != Stance::Down && hands_full(an) {
        Stance::Down
    } else {
        s
    };
    for (name, on) in [
        ("cross_arms", s == Stance::Crossed),
        ("hands_on_hips", s == Stance::Hips),
    ] {
        let v = if on { 1.0 } else { 0.0 };
        if an.values.get(name).copied().unwrap_or(0.0) != v {
            an.set(name, v);
        }
    }
}

/// A group talking: in the street (standing round `centre`) or at table (seated).
#[derive(Debug, Clone, PartialEq)]
pub struct ChatGroup {
    pub key: u64,
    pub centre: DVec3,
    pub members: Vec<Entity>,
    pub seated: bool,
    pub began: f64,
    /// When it breaks up (seated: while they sit).
    pub until: f64,
    /// Who is talking (an index into `members`; `None`: a pause).
    pub speaker: Option<usize>,
    pub next_turn: f64,
    pub turns: u64,
    /// The ring's turn: member 0's place is this way from the middle (radians).
    pub turn: f64,
    /// The two greeting each other as they come up (street pairs only).
    pub greet: Option<Greet>,
}

impl ChatGroup {
    /// Where member `k` of `n` stands: on a ring round the middle, spaced [`SPACING_M`] apart
    /// (two face each other across it), turned by [`ChatGroup::turn`].
    pub fn slot(&self, k: usize) -> DVec3 {
        let n = self.members.len().max(2);
        let r = if n == 2 {
            SPACING_M * 0.5
        } else {
            SPACING_M * 0.5 / (std::f64::consts::PI / n as f64).sin()
        };
        let a = self.turn + std::f64::consts::TAU * k as f64 / n as f64;
        self.centre + DVec3::new(a.cos() * r, 0.0, a.sin() * r)
    }
}

/// The village's talk: the groups, who has met whom today, who has greeted you today.
#[derive(Resource, Debug, Default, Clone)]
pub struct Chats {
    /// No new talks or greetings (a cutscene; a film's "before").
    pub quiet: bool,
    /// Talk without greeting each other, gestures, nods or stances (a film's "before").
    pub bare: bool,
    /// Nobody fidgets standing about (a film's "before"; see [`fidget`]).
    pub still: bool,
    /// Animation triggers this step: (who, trigger).
    pub(crate) triggers: Vec<(Entity, &'static str)>,
    /// Nods and head shakes to come: (who, when, trigger).
    cues: Vec<(Entity, f64, &'static str)>,
    pub groups: Vec<ChatGroup>,
    /// Pairs (and passers and groups) that have decided today: their hash, the day.
    met: Vec<(u64, u64)>,
    /// Residents who greeted a focus today (resident, focus, day), and the hands still up.
    pub greeted: Vec<(Entity, Entity, u64)>,
    hands: Vec<(Entity, f64)>,
    /// When the waving hands were last moved (seconds).
    waved: f64,
    next_look: f64,
    next_tables: f64,
}

impl Chats {
    pub fn group(&self, key: u64) -> Option<&ChatGroup> {
        self.groups.iter().find(|g| g.key == key)
    }

    fn decided(&mut self, h: u64, day: u64) -> bool {
        if self.met.iter().any(|&(m, d)| m == h && d == day) {
            return true;
        }
        self.met.retain(|&(_, d)| d + 1 >= day);
        self.met.push((h, day));
        false
    }
}

fn mix(parts: impl Hash) -> u64 {
    crate::errands::mix(parts)
}

/// Do the residents `a` and `b` stop to talk if they meet on `day`? (Each pair decides once a
/// day, the same way all that day.)
pub fn would_stop(a: &str, b: &str, day: u64) -> bool {
    let (x, y) = if a < b { (a, b) } else { (b, a) };
    unit(mix((mix((x, y, "meet")), day))) < STOP_CHANCE
}

/// 0..1 from a hash.
fn unit(h: u64) -> f64 {
    (h % 10_000) as f64 / 10_000.0
}

/// A resident as the talk sees it this step.
struct Person {
    e: Entity,
    id: String,
    pos: DVec3,
    facing: Vec3,
    room: String,
    /// Out and about: walking between places, or standing about.
    free: bool,
    /// Sitting to eat or drink.
    seated: bool,
    /// Not asleep.
    awake: bool,
    chat: Option<u64>,
    cool: bool,
    house: String,
    surname: String,
    child: bool,
}

/// The talk before each resident's own step: groups that break up, pairs that meet, passers
/// who join, tables, whose turn it is (the hands), and greetings.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tend_chats(
    c: &mut Chats,
    residents: &mut Query<crate::days::ResidentItem, Without<crate::dead::Dead>>,
    bodies: &Query<&Transform>,
    focus: &[Entity],
    indoors: Option<&engine_world::Indoors>,
    sight: &Sight,
    knows: &dyn Fn(Entity, Entity) -> bool,
    now: f64,
    day: u64,
    word: &crate::word::Word,
    night: &crate::watch::Night,
    regards: &crate::regard::Regards,
    plays: &crate::play::Plays,
    dances: &crate::merry::Dances,
    taverns: &crate::tavern::Taverns,
    engaged: &dyn Fn(Entity) -> bool,
    names: &Query<&Name>,
    barks: &mut Barks,
) {
    c.triggers.clear();
    // Who can talk: not fighting, not far, not on an errand, in a fire or a hue, nor keeping
    // an eye on someone.
    macro_rules! busy {
        ($item:expr) => {
            $item.8
                || $item.9.is_some_and(|n| n.active)
                || $item.10.is_some()
                || $item.2.alarm.is_some()
                || $item.2.hue.is_some()
                || $item.2.fright.is_some()
                || $item.2.at_body.is_some()
                || $item.2.mourning.is_some()
                || $item.2.dead
                || regards.busy($item.0)
                || night.busy($item.0)
                || word.wary_of($item.0).is_some()
                || plays.of($item.0).is_some()
                || dances.of($item.0).is_some()
                || taverns.busy($item.0)
                || engaged($item.0)
        };
    }
    // Groups whose members have gone elsewhere, or whose time is up, break up.
    let mut gone: Vec<(Entity, u64)> = Vec::new();
    for g in &mut c.groups {
        g.members.retain(|&m| {
            let ok = residents
                .get(m)
                .is_ok_and(|item| !busy!(item) && item.2.chat == Some(g.key));
            if !ok {
                gone.push((m, g.key));
            }
            ok
        });
    }
    let mut parting: Vec<Entity> = Vec::new();
    c.groups.retain(|g| {
        let over = g.members.len() < 2 || (!g.seated && now >= g.until);
        if over {
            gone.extend(g.members.iter().map(|&m| (m, g.key)));
            // Talked out in the street: they go their ways with a wave.
            if !g.seated && g.members.len() >= 2 {
                parting.extend(g.members.iter().copied());
            }
        }
        !over
    });
    if !c.bare {
        for m in parting {
            if !c.hands.iter().any(|&(e, _)| e == m) {
                c.hands.push((m, now + GREET_S));
            }
        }
    }
    for (m, key) in gone {
        if let Ok(mut item) = residents.get_mut(m)
            && item.2.chat == Some(key)
        {
            item.2.chat = None;
            item.2.chat_cool = now + COOLDOWN_S;
            hands(item.7.as_deref_mut(), 0.0, 0);
        }
    }
    let people: Vec<Person> = residents
        .iter()
        .filter(|item| !busy!(item))
        .map(|item| {
            let st = item.2;
            let walking = st.phase == Phase::Going && !st.running();
            // Not yet set going on its day (`Phase::New`, placed at its spot first): not about.
            let about =
                st.activity == Activity::Wander && matches!(st.phase, Phase::Idle | Phase::Using);
            let seated = st.phase == Phase::Using
                && st.action == "sit"
                && matches!(st.activity, Activity::Eat | Activity::Inn);
            Person {
                e: item.0,
                id: item.1.id.clone(),
                pos: item.3.translation,
                facing: (item.3.rotation * Vec3::NEG_Z)
                    .with_y(0.0)
                    .normalize_or_zero(),
                room: if seated {
                    indoors
                        .and_then(|i| i.room_at(item.3.translation))
                        .map(|r| r.name.clone())
                        .unwrap_or_default()
                } else {
                    String::new()
                },
                free: (walking || about) && st.activity != Activity::Sleep,
                seated,
                awake: st.activity != Activity::Sleep && st.phase != Phase::New,
                chat: st.chat,
                cool: now < st.chat_cool,
                house: item
                    .1
                    .groups
                    .iter()
                    .find_map(|g| g.strip_prefix("household."))
                    .unwrap_or(&item.1.home)
                    .to_string(),
                surname: names
                    .get(item.0)
                    .ok()
                    .and_then(|n| n.as_str().rsplit_once(' ').map(|x| x.1.to_string()))
                    .unwrap_or_default(),
                child: item.1.groups.iter().any(|g| g == "trade.child"),
            }
        })
        .collect();
    let eye = |p: &Person| p.pos + DVec3::Y * 1.6;
    let mut join: Vec<(Entity, u64)> = Vec::new();
    if now >= c.next_look && !c.quiet {
        c.next_look = now + LOOK_S;
        // Passers join a group in the street.
        for p in people
            .iter()
            .filter(|p| p.free && p.chat.is_none() && !p.cool)
        {
            let Some(g) = c.groups.iter().find(|g| {
                !g.seated
                    && g.members.len() < GROUP_MAX
                    && g.centre.distance(p.pos) <= JOIN_M
                    && now < g.until - 8.0
            }) else {
                continue;
            };
            let h = mix((&p.id, g.key, "join"));
            let key = g.key;
            if !c.decided(h, day) && unit(h) < JOIN_CHANCE {
                join.push((p.e, key));
            }
        }
        // Two meet.
        let free: Vec<&Person> = people
            .iter()
            .filter(|p| p.free && p.chat.is_none() && !p.cool && !join.iter().any(|j| j.0 == p.e))
            .collect();
        let mut taken: Vec<Entity> = Vec::new();
        for (i, a) in free.iter().enumerate() {
            for b in &free[i + 1..] {
                if taken.contains(&a.e) || taken.contains(&b.e) {
                    continue;
                }
                if a.pos.distance(b.pos) > MEET_M || (a.pos.y - b.pos.y).abs() > 1.5 {
                    continue;
                }
                let seen = |x: &Person, y: &Person| {
                    crate::law::notices(
                        sight,
                        eye(x),
                        x.facing,
                        y.pos + DVec3::Y,
                        MEET_M,
                        false,
                        &[x.e, y.e],
                    )
                };
                if !seen(a, b) || !seen(b, a) {
                    continue;
                }
                let (x, y) = if a.id < b.id { (a, b) } else { (b, a) };
                let h = mix((x.id.as_str(), y.id.as_str(), "meet"));
                if c.decided(h, day) || !would_stop(&x.id, &y.id, day) {
                    continue;
                }
                let key = mix((h, day, (now * 10.0) as u64));
                let len = CHAT_S[0] + (CHAT_S[1] - CHAT_S[0]) * unit(key >> 8);
                let centre = (a.pos + b.pos) * 0.5;
                fn kin(p: &Person) -> Kin<'_> {
                    Kin {
                        id: &p.id,
                        house: &p.house,
                        surname: &p.surname,
                        child: p.child,
                    }
                }
                let greet = (!c.bare)
                    .then(|| greeting(&kin(a), &kin(b), day))
                    .flatten()
                    .map(|how| Greet { how, began: None });
                c.groups.push(ChatGroup {
                    key,
                    centre: DVec3::new(centre.x, a.pos.y.min(b.pos.y), centre.z),
                    // (Filled below, as those who join are, and laid out.)
                    members: Vec::new(),
                    seated: false,
                    began: now,
                    until: now + len,
                    speaker: None,
                    // (Greeting each other first.)
                    next_turn: if greet.is_some() {
                        f64::INFINITY
                    } else {
                        now + 0.8
                    },
                    turns: 0,
                    turn: 0.0,
                    greet,
                });
                taken.extend([a.e, b.e]);
                join.extend([(a.e, key), (b.e, key)]);
            }
        }
    }
    // Tables: those sitting together in one room.
    if now >= c.next_tables && !c.quiet {
        c.next_tables = now + 1.0;
        let seated: Vec<&Person> = people.iter().filter(|p| p.seated).collect();
        let mut tables: Vec<Vec<usize>> = Vec::new();
        for (i, p) in seated.iter().enumerate() {
            let near: Vec<usize> = tables
                .iter()
                .enumerate()
                .filter(|(_, t)| {
                    t.iter().any(|&j| {
                        seated[j].room == p.room && seated[j].pos.distance(p.pos) <= TABLE_M
                    })
                })
                .map(|(k, _)| k)
                .collect();
            match near.split_first() {
                None => tables.push(vec![i]),
                Some((&first, rest)) => {
                    // (Joining two tables it sits between.)
                    let mut merged = std::mem::take(&mut tables[first]);
                    merged.push(i);
                    for &k in rest.iter().rev() {
                        merged.extend(std::mem::take(&mut tables[k]));
                    }
                    tables[first] = merged;
                    tables.retain(|t| !t.is_empty());
                }
            }
        }
        let mut keep: Vec<u64> = Vec::new();
        for t in tables.iter().filter(|t| t.len() >= 2) {
            let mut ids: Vec<&str> = t.iter().map(|&j| seated[j].id.as_str()).collect();
            ids.sort();
            let key = mix((ids, "table"));
            keep.push(key);
            if c.group(key).is_none() {
                let centre = t.iter().map(|&j| seated[j].pos).sum::<DVec3>() / t.len() as f64;
                c.groups.push(ChatGroup {
                    key,
                    centre,
                    members: t.iter().map(|&j| seated[j].e).collect(),
                    seated: true,
                    began: now,
                    until: f64::INFINITY,
                    speaker: None,
                    next_turn: now + 0.5,
                    turns: 0,
                    turn: 0.0,
                    greet: None,
                });
                join.extend(t.iter().map(|&j| (seated[j].e, key)));
            }
        }
        // A table that has got up, or sits differently now, is over.
        for g in c
            .groups
            .iter_mut()
            .filter(|g| g.seated && !keep.contains(&g.key))
        {
            g.until = now;
            g.members.clear();
        }
        let ended: Vec<u64> = c
            .groups
            .iter()
            .filter(|g| g.seated && g.members.is_empty())
            .map(|g| g.key)
            .collect();
        c.groups.retain(|g| !ended.contains(&g.key));
        for mut item in residents.iter_mut() {
            if item.2.chat.is_some_and(|k| ended.contains(&k)) {
                item.2.chat = None;
                hands(item.7.as_deref_mut(), 0.0, 0);
            }
        }
    }
    let mut grown: Vec<u64> = Vec::new();
    for (e, key) in join {
        let Some(g) = c.groups.iter_mut().find(|g| g.key == key) else {
            continue;
        };
        if !g.members.contains(&e) {
            // One joining a circle already talking nods to it as it comes up.
            if !g.seated && !g.members.is_empty() && !c.bare {
                c.cues.push((e, now + 0.6, "nod_yes"));
            }
            g.members.push(e);
            grown.push(key);
        }
        if let Ok(mut item) = residents.get_mut(e) {
            item.2.chat = Some(key);
        }
    }
    // A circle that has grown is laid out again: everyone keeps their side of it, in the
    // order they stand round it, so nobody crosses through the middle.
    for g in c
        .groups
        .iter_mut()
        .filter(|g| !g.seated && grown.contains(&g.key))
    {
        let centre = g.centre;
        let angle = |m: Entity| {
            bodies
                .get(m)
                .map(|t| {
                    let d = t.translation - centre;
                    d.z.atan2(d.x)
                })
                .unwrap_or(0.0)
        };
        let mut by: Vec<(f64, Entity)> = g.members.iter().map(|&m| (angle(m), m)).collect();
        by.sort_by(|x, y| x.0.total_cmp(&y.0));
        g.members = by.iter().map(|p| p.1).collect();
        // Turned so the places sit as near as can be to where each stands.
        let n = by.len() as f64;
        let (s, c2) = by
            .iter()
            .enumerate()
            .fold((0.0, 0.0), |(s, c2), (k, (a, _))| {
                let off = a - std::f64::consts::TAU * k as f64 / n;
                (s + off.sin(), c2 + off.cos())
            });
        g.turn = s.atan2(c2);
        g.speaker = None;
        // (A third come up before the two greeted: a nod from it, and they talk.)
        if g.members.len() > 2 && g.greet.is_some_and(|gr| gr.began.is_none()) {
            g.greet = None;
            g.next_turn = now + 0.8;
        }
    }
    // Greeting each other: once both are at their places, both at once; done, they talk.
    for g in c.groups.iter_mut().filter(|g| !g.seated) {
        let Some(gr) = g.greet else {
            continue;
        };
        match gr.began {
            Some(t) => {
                if now >= t + gr.how.secs() {
                    g.greet = None;
                }
            }
            None => {
                let there = g.members.len() == 2
                    && g.members.iter().enumerate().all(|(k, &m)| {
                        bodies.get(m).is_ok_and(|t| {
                            let d = t.translation - g.slot(k);
                            d.x.hypot(d.z) <= GREET_THERE_M
                        })
                    });
                if there {
                    g.greet = Some(Greet {
                        how: gr.how,
                        began: Some(now),
                    });
                    g.next_turn = now + gr.how.secs() + 0.4;
                    for &m in &g.members {
                        c.triggers.push((m, gr.how.trigger()));
                    }
                } else if now - g.began > GREET_WAIT_S || g.members.len() != 2 {
                    g.greet = None;
                    g.next_turn = now + 0.5;
                }
            }
        }
    }
    // Nods and head shakes falling due, from those still in a talk.
    let mut due: Vec<(Entity, &'static str)> = Vec::new();
    c.cues.retain(|&(e, t, name)| {
        if now < t {
            return true;
        }
        due.push((e, name));
        false
    });
    for (e, name) in due {
        if residents.get(e).is_ok_and(|item| item.2.chat.is_some()) {
            c.triggers.push((e, name));
        }
    }
    // Whose turn it is.
    for g in &mut c.groups {
        if now < g.next_turn {
            continue;
        }
        g.turns += 1;
        let h = mix((g.key, g.turns));
        let n = g.members.len() as u64;
        g.speaker = if h % PAUSE_EVERY == 0 {
            None
        } else {
            // Someone else than last time, mostly.
            let mut k = ((h >> 8) % n) as usize;
            if Some(k) == g.speaker && n > 1 {
                k = (k + 1 + ((h >> 16) % (n - 1)) as usize) % n as usize;
            }
            Some(k)
        };
        let len = TURN_S[0] + (TURN_S[1] - TURN_S[0]) * unit(h >> 24);
        g.next_turn = now + len;
        // Now and then whoever talks shrugs, points off or scratches its head instead of
        // talking with its hands (standing: not at table).
        let one_off = (!c.bare && !g.seated && g.speaker.is_some())
            .then(|| match mix((h, "gesture")) % 100 {
                r if r < SHRUG_IN_100 => Some("shrug"),
                r if r < SHRUG_IN_100 + POINT_IN_100 => Some("point_at"),
                r if r < SHRUG_IN_100 + POINT_IN_100 + SCRATCH_IN_100 => Some("scratch_head"),
                _ => None,
            })
            .flatten();
        for (k, &m) in g.members.iter().enumerate() {
            if c.hands.iter().any(|&(e, _)| e == m) {
                continue;
            }
            let talking = g.speaker == Some(k);
            if talking && let Some(name) = one_off {
                c.triggers.push((m, name));
            }
            // Those listening nod, or shake their heads, part way into the turn.
            if !talking && g.speaker.is_some() && !c.bare {
                let r = mix((h, k, "nod"));
                let head = match r % 100 {
                    x if x < NOD_IN_100 => Some("nod_yes"),
                    x if x < NOD_IN_100 + HEAD_SHAKE_IN_100 => Some("shake_head"),
                    _ => None,
                };
                if let Some(name) = head {
                    let at = now + len * (0.3 + 0.5 * unit(r >> 16));
                    c.cues.push((m, at, name));
                }
            }
            if let Ok(mut item) = residents.get_mut(m) {
                let lift = if talking && one_off.is_none() {
                    0.6 + 0.4 * unit(h >> 32)
                } else {
                    0.0
                };
                hands(item.7.as_deref_mut(), lift as f32, ((h >> 40) % 5) as u8);
            }
        }
    }
    // Greeting you: the hand waves up, and down again after a moment.
    let dt = (now - c.waved).clamp(0.0, 0.25) as f32;
    c.waved = now;
    c.hands.retain(|&(e, until)| {
        let Ok(mut item) = residents.get_mut(e) else {
            return false;
        };
        wave(item.7.as_deref_mut(), now < until, dt) || now < until
    });
    for &f in focus.iter().filter(|_| !c.quiet) {
        let Ok(ft) = bodies.get(f) else {
            continue;
        };
        let at = ft.translation;
        for p in &people {
            // (Nor does it greet one it knows for a thief, nor one it thinks ill of; the
            // known and the honoured it greets from further off.)
            let Some((greet_m, line)) = regards.greeting(p.e, f) else {
                continue;
            };
            if p.e == f
                || p.chat.is_some()
                || word.knows(p.e, f).is_some()
                || !p.awake
                || !knows(p.e, f)
                || p.pos.distance(at) > greet_m
                || c.greeted
                    .iter()
                    .any(|&(e, ff, d)| e == p.e && ff == f && d == day)
            {
                continue;
            }
            // (One of the household at home is no stranger, nor are you to yourself.)
            if !crate::law::notices(
                sight,
                eye(p),
                p.facing,
                at + DVec3::Y,
                greet_m,
                false,
                &[p.e, f],
            ) {
                continue;
            }
            c.greeted.retain(|&(_, _, d)| d + 1 >= day);
            c.greeted.push((p.e, f, day));
            barks.say_quietly(now, p.e, line, p.pos);
            c.hands.push((p.e, now + GREET_S));
        }
    }
}

/// The animation module's greeting wave (`wave`, 0 to 1, an upper-body layer over standing
/// and walking) is eased in and out over this long (seconds).
pub const WAVE_S: f32 = 0.3;

/// Eases the greeting wave up (`up`) or down by a step `dt` long (set only when it changes:
/// setting one allocates). Whether the hand is still up at all.
pub(crate) fn wave(anim: Option<&mut AnimationParams>, up: bool, dt: f32) -> bool {
    let Some(an) = anim else {
        return false;
    };
    let was = an.values.get("wave").copied().unwrap_or(0.0);
    let to = if up { 1.0 } else { 0.0 };
    let step = dt / WAVE_S;
    let v = was + (to - was).clamp(-step, step);
    if v != was {
        an.set("wave", v);
    }
    v > 0.0
}

/// The talking hands: how high, and which gesture (set only when they change: setting one
/// allocates).
pub(crate) fn hands(anim: Option<&mut AnimationParams>, lift: f32, kind: u8) {
    let Some(an) = anim else {
        return;
    };
    for (name, v) in [("talk_gesture", lift), ("talk_gesture_kind", kind as f32)] {
        if name == "talk_gesture_kind" && lift == 0.0 {
            continue;
        }
        if an.values.get(name).copied().unwrap_or(0.0) != v {
            an.set(name, v);
        }
    }
}

/// What a resident talking in the street does: stands at its place on the ring, looking at
/// whoever is talking (or round the circle when it talks itself). `None`: not in a group in
/// the street (at table it keeps its seat).
pub(crate) fn chat_want(
    key: u64,
    c: &Chats,
    a: &Around,
    bodies: &Query<&Transform>,
) -> Option<Want> {
    let g = c.group(key)?;
    if g.seated {
        return None;
    }
    let k = g.members.iter().position(|&m| m == a.me)?;
    let look = match g.speaker {
        Some(s) if s != k => g
            .members
            .get(s)
            .and_then(|&m| bodies.get(m).ok())
            .map(|t| t.translation),
        _ => {
            let n = g.members.len();
            g.members
                .get((k + 1 + (g.turns as usize % (n - 1).max(1))) % n)
                .and_then(|&m| bodies.get(m).ok())
                .map(|t| t.translation)
        }
    }
    .or(Some(g.centre));
    Some(Want {
        activity: Activity::Chat,
        at: Some(g.slot(k)),
        look,
        ..Default::default()
    })
}

impl Chats {
    /// Where the mover holds one greeting another (a handshake, an embrace): on the line
    /// between the two at the greeting's distance, facing the other; drawn in over the first
    /// moments (stepping in, for an embrace). `y`: its height where it stands. (Where, yaw,
    /// blend, walking.)
    pub(crate) fn hold(&self, me: Entity, now: f64, y: f64) -> Option<(DVec3, f32, f32, bool)> {
        let g = self
            .groups
            .iter()
            .find(|g| !g.seated && g.members.len() == 2 && g.members.contains(&me))?;
        let gr = g.greet?;
        let t = gr.began?;
        let apart = gr.how.apart()?;
        if now >= t + gr.how.secs() {
            return None;
        }
        let k = g.members.iter().position(|&m| m == me)?;
        let out = (g.slot(k) - g.centre).with_y(0.0).normalize_or(DVec3::X);
        let at = g.centre + out * apart * 0.5;
        let yaw = (out.x as f32).atan2(out.z as f32);
        let embrace = gr.how == Greeting::Embrace;
        Some((
            DVec3::new(at.x, y, at.z),
            yaw,
            if embrace { 0.08 } else { 0.15 },
            embrace && now - t < 0.7,
        ))
    }

    /// Whether it stands listening in a talk in the street (not talking, not greeting), and
    /// the talk's beat (its turns, every other one) for its stance.
    pub(crate) fn listening(&self, me: Entity) -> Option<u64> {
        let g = self
            .groups
            .iter()
            .find(|g| !g.seated && g.members.contains(&me))?;
        if g.greet.is_some() || self.hands.iter().any(|&(e, _)| e == me) {
            return None;
        }
        let k = g.members.iter().position(|&m| m == me)?;
        (g.speaker != Some(k)).then_some(mix((g.key, g.turns / 2)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(n: usize) -> ChatGroup {
        ChatGroup {
            key: 12345,
            centre: DVec3::new(3.0, 0.0, -2.0),
            members: {
                let mut w = World::new();
                (0..n).map(|_| w.spawn_empty().id()).collect()
            },
            seated: false,
            began: 0.0,
            until: 60.0,
            speaker: None,
            next_turn: 0.0,
            turns: 0,
            turn: 0.7,
            greet: None,
        }
    }

    #[test]
    fn a_talking_circle_keeps_its_neighbours_at_talking_distance() {
        for n in 2..=GROUP_MAX {
            let g = group(n);
            let slots: Vec<DVec3> = (0..n).map(|k| g.slot(k)).collect();
            for k in 0..n {
                let next = slots[(k + 1) % n];
                let d = slots[k].distance(next);
                assert!((d - SPACING_M).abs() < 1e-6, "{n}: {d}");
                assert!((slots[k].distance(g.centre) - slots[0].distance(g.centre)).abs() < 1e-9);
            }
        }
    }
}
