//! Cold days and late evenings: the weather felt on the body, braziers lit in the street, folk
//! gathered round them warming their hands, and yawns as bedtime comes on.
//!
//! * **Feeling the cold.** What the air feels like ([`feels_c`]): the temperature, less a
//!   wind chill ([`WIND_CHILL_C`] a metre a second past the first) and the wet
//!   ([`WET_C`]). Out of doors below [`CHILL_FROM_C`], anyone standing or walking with its
//!   hands free hunches into its coat, arms wrapped round, shivering (param `chill`, 0 to 1,
//!   full at [`CHILL_FULL_C`]), eased in and out over [`CHILL_EASE_S`]; not indoors, and not
//!   by a fire ([`WARM_HEAT_C`] in the heat field, or at a brazier). Below [`MILD_C`] nobody
//!   sits out on a bench or by the door, cooks out of doors or limewashes: those are for
//!   fine days.
//! * **Braziers.** A town's braziers ([`crate::street::PieceKind::Brazier`]) are lit on cold
//!   days ([`BRAZIER_C`]) through the waking hours ([`BRAZIER_H`]): coals and a flickering
//!   light drawn here (the city's kit draws the basket).
//! * **Round the brazier.** One out and about with nothing to do, cold, within
//!   [`WARM_REACH_M`] of a lit brazier with room round it, goes over now and then
//!   ([`WARM_IN_100`] each [`WARM_WINDOW_S`]) and stands in the ring round it ([`RING_M`] from
//!   the coals, the fire before its hands: param `warm_hands`) a while ([`WARM_S`]). Two or
//!   more talk by turns ([`TURN_S`], `talk_gesture`; the hands come off the fire to talk), the
//!   cold first ([`BarkLine::Bitter`]).
//! * **Yawning.** In the last [`YAWN_BEFORE_H`] before its bed, or late ([`YAWN_LATE_H`]), one
//!   awake and calm yawns now and then (trigger `yawn`, by lot each [`YAWN_EVERY_S`], at most
//!   once in [`YAWN_GAP_S`]).
//!
//! The brazier in the street was the winter's gathering place of the old town: the
//! watchmen's and the chestnut sellers' fire baskets, the "warming fires" of a hard frost
//! when the Thames froze and fairs were held on the ice (the Frost Fair of 1683–84), and the
//! ring of men round a fire basket at a street corner in Victorian photographs. In the games:
//! Kingdom Come: Deliverance's guards warming their hands at braziers on winter nights, and
//! The Witcher 3's villagers huddled round fires in Velen.

use engine_core::prelude::*;
use engine_render::{LampFlicker, MeshRenderer, PointLight, Shape, StandardMaterial};
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::bark::BarkLine;
use crate::days::{Activity, Around, Want};
use crate::street::{PieceKind, Street};

/// The cold is felt from this (°C, as it feels) and is felt fully at this.
pub const CHILL_FROM_C: f32 = 7.0;
pub const CHILL_FULL_C: f32 = -4.0;
/// Each metre a second of wind past the first takes this off how warm it feels (°C), up to
/// [`WIND_CHILL_MOST_C`]; rain or snow this.
pub const WIND_CHILL_C: f32 = 0.7;
pub const WIND_CHILL_MOST_C: f32 = 8.0;
pub const WET_C: f32 = 3.0;
/// The hunch eased in and out over this (s).
pub const CHILL_EASE_S: f32 = 2.5;
/// Warmer than the air by this in the heat field (°C): by a fire, not cold.
pub const WARM_HEAT_C: f32 = 4.0;
/// Below this (°C, as it feels) nobody sits out, cooks out of doors or limewashes.
pub const MILD_C: f32 = 8.0;
/// Braziers are lit below this (°C, as it feels), between these hours.
pub const BRAZIER_C: f32 = 9.0;
pub const BRAZIER_H: [f64; 2] = [6.5, 23.5];
/// Round a brazier: this far from its middle (the fire before the hands), up to this many.
pub const RING_M: f64 = 0.9;
pub const RING_MOST: usize = 6;
pub const RING_AGAIN_S: f64 = 5.0;
/// A place in the ring is come to from this far out from the coals (m), where the ground is
/// open.
pub const FROM_M: f64 = 1.4;
/// One cold this near a lit brazier may go over (m): this many in a hundred, each window this
/// long (s); it stays this long (s, by lot).
pub const WARM_REACH_M: f64 = 25.0;
pub const WARM_IN_100: u64 = 70;
pub const WARM_WINDOW_S: f64 = 600.0;
pub const WARM_S: [f64; 2] = [100.0, 260.0];
/// One walking past within this of a lit brazier (m) may stop at it a moment (this many in a
/// hundred, each window), for this long (s, by lot), then goes on its way.
pub const PASS_M: f64 = 5.0;
pub const STOP_IN_100: u64 = 45;
pub const STOP_S: [f64; 2] = [35.0, 90.0];
/// A market stroller ([`crate::crowd`]) picks a lit brazier this near for its next stop (m),
/// this many in a hundred of its stops, and stays this long (s).
pub const STROLLER_M: f64 = 22.0;
pub const STROLLER_IN_100: u64 = 55;
pub const STROLLER_S: (f64, f64) = (40.0, 110.0);
/// Cold enough to go over: its hunch at least this (0 to 1).
pub const WARM_WHEN: f32 = 0.3;
/// At its place within this (m), or gives up getting there after this (s).
pub const THERE_M: f64 = 0.6;
pub const GOING_MOST_S: f64 = 60.0;
/// Talking by turns round the fire: a turn this long (s, by lot); one turn in this many
/// nobody talks.
pub const TURN_S: [f64; 2] = [2.5, 6.0];
pub const QUIET_IN_100: u64 = 30;
/// Yawning: in the last this long before its bed (hours), or after this hour; a lot drawn each
/// this long (s), this many in a hundred; never twice in this long (s).
pub const YAWN_BEFORE_H: f64 = 1.2;
pub const YAWN_LATE_H: f64 = 22.0;
pub const YAWN_EVERY_S: f64 = 30.0;
pub const YAWN_IN_100: u64 = 30;
pub const YAWN_GAP_S: f64 = 40.0;

fn mix(parts: impl std::hash::Hash) -> u64 {
    crate::errands::mix(parts)
}

fn between(h: u64, [lo, hi]: [f64; 2]) -> f64 {
    lo + (hi - lo) * (h % 10_000) as f64 / 10_000.0
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// How warm the air feels (°C): `temp_c`, less the chill of `wind_ms` and the wet.
pub fn feels_c(temp_c: f32, wind_ms: f32, wet: bool) -> f32 {
    let wind = ((wind_ms - 1.0).max(0.0) * WIND_CHILL_C).min(WIND_CHILL_MOST_C);
    temp_c - wind - if wet { WET_C } else { 0.0 }
}

/// How hunched against the cold one out of doors is at `feels` (°C), 0 to 1.
pub fn chill_at(feels: f32) -> f32 {
    ((CHILL_FROM_C - feels) / (CHILL_FROM_C - CHILL_FULL_C)).clamp(0.0, 1.0)
}

/// Mild enough to sit out, cook out of doors, limewash.
pub fn mild(feels: f32) -> bool {
    feels >= MILD_C
}

/// Can the cold show on a body doing this (standing or walking with its hands free: not one
/// round the stalls with its basket)?
pub fn hands_free(a: Activity) -> bool {
    matches!(
        a,
        Activity::Wander
            | Activity::Errand
            | Activity::Shelter
            | Activity::Onlook
            | Activity::Hearken
            | Activity::Chat
            | Activity::Greet
            | Activity::Curious
            | Activity::Search
            | Activity::Wary
            | Activity::Gather
            | Activity::Funeral
    )
}

/// One out and about as the braziers see it.
#[derive(Debug, Clone, PartialEq)]
pub struct Warmfolk {
    pub who: Entity,
    pub id: String,
    pub pos: DVec3,
    /// Not caught up in anything else (a chore, a stall, a game, a talk).
    pub free: bool,
    /// Free, and out and about with nothing to do.
    pub idle: bool,
    /// Free, and walking somewhere on its day's business.
    pub passing: bool,
    /// Not alarmed, frightened, mourning or the like.
    pub calm: bool,
    /// Out of doors.
    pub out: bool,
}

/// One at a brazier (or on its way).
#[derive(Debug, Clone, PartialEq)]
pub struct Warmer {
    pub who: Entity,
    pub id: String,
    /// The brazier (its index among the street's pieces), its place in the ring and the way
    /// it faces (the coals).
    pub fire: usize,
    pub at: DVec3,
    pub face: DVec3,
    pub since: f64,
    pub there: Option<f64>,
    pub until: f64,
    /// Said how cold it is this time.
    pub spoke: bool,
}

/// What one at a brazier does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Goal {
    pub at: DVec3,
    pub look: Option<DVec3>,
    pub face: Option<DVec3>,
    pub warm: bool,
    pub talk: (f32, u8),
}

/// The cold: braziers, those round them, and the hunch and yawns on each body.
#[derive(Resource, Debug, Default, Clone)]
pub struct Cold {
    /// None of it (a test or a scene that needs the old ways).
    pub quiet: bool,
    /// How warm the air feels, as of the last step (°C); none before the first.
    pub feels: Option<f32>,
    /// Go over to a brazier always (`Some(100)`), never (`Some(0)`); `None`: by
    /// [`WARM_IN_100`].
    pub warm_in_100: Option<u64>,
    /// Each brazier's ring of places (where, facing), from the street's version.
    pub rings: std::collections::HashMap<usize, Vec<(DVec3, DVec3)>>,
    pub rings_from: u64,
    /// When the rings were last worked out (again every [`RING_AGAIN_S`] while one has no
    /// place: the walkable ground may not be known yet).
    pub rings_at: f64,
    /// The braziers lit now.
    pub lit: Vec<usize>,
    pub warmers: Vec<Warmer>,
    pub said: Vec<(Entity, DVec3, BarkLine)>,
    pub triggers: Vec<(Entity, &'static str)>,
    /// Today's windows gone over: (who, window).
    done: Vec<(Entity, u64)>,
    day: u64,
    turns: Vec<(usize, Option<Entity>, f64, u8)>,
    left: Vec<Entity>,
    /// The coals and light drawn at each lit brazier.
    glows: Vec<(usize, Entity, Entity)>,
    /// Each body's hunch now, and its last yawn (when).
    hunch: std::collections::HashMap<Entity, f32>,
    yawned: std::collections::HashMap<Entity, f64>,
    at: std::collections::HashMap<Entity, DVec3>,
    now: f64,
}

impl Cold {
    pub fn warmer(&self, who: Entity) -> Option<&Warmer> {
        self.warmers.iter().find(|w| w.who == who)
    }

    /// Is `who` at (or going to) a brazier?
    pub fn busy(&self, who: Entity) -> bool {
        self.warmer(who).is_some()
    }

    pub fn let_go(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.left)
    }

    pub fn talker(&self, fire: usize) -> Option<Entity> {
        self.turns.iter().find(|t| t.0 == fire).and_then(|t| t.1)
    }

    fn gesture(&self, fire: usize) -> u8 {
        self.turns.iter().find(|t| t.0 == fire).map_or(0, |t| t.3)
    }

    /// Is `p` warmed by a lit brazier (within its ring and a little)?
    pub fn by_a_fire(&self, street: &Street, p: DVec3) -> bool {
        self.lit
            .iter()
            .filter_map(|&k| street.pieces.get(k))
            .any(|b| flat(b.at, p) <= RING_M + 0.6 && (b.at.y - p.y).abs() < 2.0)
    }

    /// Are the rings to be worked out again (the street changed, or one has no place and a
    /// while has gone by)?
    pub fn rings_stale(&self, version: u64, now: f64) -> bool {
        self.rings_from != version
            || (self.rings.values().any(Vec::is_empty) && now - self.rings_at >= RING_AGAIN_S)
    }

    /// Held at its place in the ring once near it.
    pub fn held(&self, who: Entity, pos: DVec3) -> Option<(DVec3, DVec3)> {
        let w = self.warmer(who)?;
        (flat(pos, w.at) < 1.2).then_some((w.at, w.face))
    }

    /// The ring of places round brazier `b`: those `open` (walkable, clear of the furniture).
    pub fn ring(
        b: &crate::street::Piece,
        mut open: impl FnMut(DVec3) -> bool,
    ) -> Vec<(DVec3, DVec3)> {
        (0..RING_MOST)
            .map(|k| {
                let a = f64::from(b.yaw) + k as f64 * std::f64::consts::TAU / RING_MOST as f64;
                let out = DVec3::new(a.sin(), 0.0, a.cos());
                (b.at + out * RING_M, -out)
            })
            .filter(|(p, _)| open(*p))
            .collect()
    }

    /// One step: braziers lit or out, folk going over, talk round the fire.
    #[allow(clippy::too_many_arguments)]
    pub fn tend(
        &mut self,
        folk: &[Warmfolk],
        street: &Street,
        feels: f32,
        day: u64,
        hour: f64,
        now: f64,
        events: &mut Vec<StoryEvent>,
    ) {
        if day != self.day {
            self.day = day;
            self.done.clear();
        }
        self.feels = Some(feels);
        self.now = now;
        self.at.clear();
        self.at.extend(folk.iter().map(|f| (f.who, f.pos)));
        let lighting =
            !self.quiet && feels < BRAZIER_C && (BRAZIER_H[0]..BRAZIER_H[1]).contains(&hour);
        let was = std::mem::take(&mut self.lit);
        if lighting {
            self.lit = street
                .pieces
                .iter()
                .enumerate()
                .filter(|(_, p)| p.kind == PieceKind::Brazier)
                .map(|(k, _)| k)
                .collect();
        }
        for &k in self.lit.iter().filter(|k| !was.contains(k)) {
            events.push(StoryEvent {
                kind: "brazier_lit".into(),
                amount: k as f64,
                ..Default::default()
            });
        }
        let find = |who: Entity| folk.iter().find(|f| f.who == who);
        let lit = self.lit.clone();
        let mut gone = Vec::new();
        self.warmers.retain(|w| {
            let keep = lit.contains(&w.fire)
                && now < w.until
                && find(w.who).is_some_and(|f| f.free && f.calm)
                && (w.there.is_some() || now - w.since < GOING_MOST_S);
            if !keep {
                gone.push(w.who);
            }
            keep
        });
        self.left.extend(gone);
        for w in &mut self.warmers {
            if w.there.is_none() && find(w.who).is_some_and(|f| flat(f.pos, w.at) < THERE_M) {
                w.there = Some(now);
            }
        }
        if !self.lit.is_empty() && chill_at(feels) >= WARM_WHEN {
            let window = (now / WARM_WINDOW_S) as u64;
            for f in folk
                .iter()
                .filter(|f| (f.idle || f.passing) && f.calm && f.out)
            {
                if self.busy(f.who) || self.done.contains(&(f.who, window)) {
                    continue;
                }
                // One walking by decides as it comes up to a brazier.
                let reach = if f.idle { WARM_REACH_M } else { PASS_M };
                let near = self
                    .lit
                    .iter()
                    .filter_map(|&k| street.pieces.get(k))
                    .any(|b| flat(b.at, f.pos) <= reach);
                if !near {
                    continue;
                }
                self.done.push((f.who, window));
                let odds = match (f.idle, self.warm_in_100) {
                    (_, Some(odds)) => odds,
                    (true, None) => WARM_IN_100,
                    (false, None) => STOP_IN_100,
                };
                if mix((&f.id, day, window, "warm")) % 100 >= odds {
                    continue;
                }
                // The nearest lit brazier with a place free; the place nearest it.
                let pick = self
                    .lit
                    .iter()
                    .filter_map(|&k| Some((k, street.pieces.get(k)?)))
                    .filter(|(_, b)| flat(b.at, f.pos) <= reach)
                    .filter_map(|(k, b)| {
                        let taken: Vec<DVec3> = self
                            .warmers
                            .iter()
                            .filter(|w| w.fire == k)
                            .map(|w| w.at)
                            .collect();
                        let place = self
                            .rings
                            .get(&k)?
                            .iter()
                            .filter(|(p, _)| taken.iter().all(|t| flat(*t, *p) > 0.2))
                            .min_by(|a, b| flat(a.0, f.pos).total_cmp(&flat(b.0, f.pos)))
                            .copied()?;
                        Some((flat(b.at, f.pos), k, place))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                let Some((_, fire, (at, face))) = pick else {
                    continue;
                };
                events.push(StoryEvent {
                    kind: "warm_hands".into(),
                    actor: Some(f.who),
                    ..Default::default()
                });
                self.warmers.push(Warmer {
                    who: f.who,
                    id: f.id.clone(),
                    fire,
                    at,
                    face,
                    since: now,
                    there: None,
                    until: now
                        + between(
                            mix((&f.id, day, window, "stay")),
                            if f.idle { WARM_S } else { STOP_S },
                        ),
                    spoke: false,
                });
            }
        }
        self.talk(day, now);
    }

    fn talk(&mut self, day: u64, now: f64) {
        let there = |f: usize, w: &Warmer| w.fire == f && w.there.is_some();
        let mut fires: Vec<usize> = self.warmers.iter().map(|w| w.fire).collect();
        fires.sort_unstable();
        fires.dedup();
        fires.retain(|f| self.warmers.iter().filter(|w| there(*f, w)).count() >= 2);
        self.turns.retain(|t| fires.contains(&t.0));
        for f in fires {
            let held = self.turns.iter().position(|t| t.0 == f);
            let talker = held.and_then(|k| self.turns[k].1);
            let over = held.is_none_or(|k| now >= self.turns[k].2)
                || talker.is_some_and(|t| !self.warmers.iter().any(|w| w.who == t && there(f, w)));
            if !over {
                continue;
            }
            let on: Vec<(Entity, &str)> = self
                .warmers
                .iter()
                .filter(|w| there(f, w))
                .map(|w| (w.who, w.id.as_str()))
                .collect();
            let ids: Vec<&str> = on.iter().map(|o| o.1).collect();
            let lot = mix((&ids, day, (now / TURN_S[0]) as u64, "turn"));
            let next = if talker.is_some() && lot % 100 < QUIET_IN_100 {
                None
            } else {
                let others: Vec<Entity> = on
                    .iter()
                    .map(|o| o.0)
                    .filter(|e| Some(*e) != talker)
                    .collect();
                Some(others[(lot / 100) as usize % others.len()])
            };
            let turn = (
                f,
                next,
                now + between(lot / 7, TURN_S),
                (lot / 11 % 4) as u8,
            );
            match held {
                Some(k) => self.turns[k] = turn,
                None => self.turns.push(turn),
            }
            if let Some(t) = next
                && let Some(w) = self.warmers.iter_mut().find(|w| w.who == t)
                && !w.spoke
            {
                w.spoke = true;
                self.said.push((t, w.at, BarkLine::Bitter));
            }
        }
    }

    /// Where `who` stands at the brazier, what it looks at, and what its hands do.
    pub fn goal_of(&self, who: Entity) -> Option<Goal> {
        let w = self.warmer(who)?;
        let talker = self.talker(w.fire);
        let talking = w.there.is_some() && talker == Some(who);
        let fire = w.at + w.face * RING_M;
        let look = talker
            .filter(|t| *t != who)
            .and_then(|t| self.at.get(&t).map(|p| *p + DVec3::Y * 1.5))
            .or(Some(fire + DVec3::Y * 0.8));
        Some(Goal {
            at: w.at,
            look,
            face: w.there.is_some().then_some(w.face),
            warm: w.there.is_some() && !talking,
            talk: if talking {
                (0.7, self.gesture(w.fire))
            } else {
                (0.0, 0)
            },
        })
    }

    /// The cold and the hour on one body this step: its hunch eased toward `chill` (0 to 1,
    /// already 0 where it is warm, indoors or busy with its hands), and a yawn when its bed is
    /// near (`bed_in` hours, `late`) and it is `awake`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn body(
        &mut self,
        me: Entity,
        id: &str,
        chill: f32,
        sleepy: bool,
        now: f64,
        dt: f32,
        anim: Option<&mut AnimationParams>,
    ) {
        let target = if self.quiet { 0.0 } else { chill };
        let was = self.hunch.get(&me).copied().unwrap_or(0.0);
        let step = dt / CHILL_EASE_S;
        let v = was + (target - was).clamp(-step, step);
        if v == 0.0 {
            self.hunch.remove(&me);
        } else {
            self.hunch.insert(me, v);
        }
        if let Some(an) = anim
            && an.values.get("chill").copied().unwrap_or(0.0) != v
            && ((v - an.values.get("chill").copied().unwrap_or(0.0)).abs() >= 0.02
                || v == 0.0
                || v == target)
        {
            an.set("chill", v);
        }
        if sleepy && !self.quiet {
            let draw = (now / YAWN_EVERY_S) as u64;
            let last = self.yawned.get(&me).copied().unwrap_or(f64::NEG_INFINITY);
            let fresh = now - last >= YAWN_GAP_S;
            let drawn = (last / YAWN_EVERY_S).floor() as i64 != draw as i64;
            if fresh && drawn && mix((id, draw, "yawn")) % 100 < YAWN_IN_100 {
                self.yawned.insert(me, now);
                self.triggers.push((me, "yawn"));
            }
        }
    }

    /// Is one whose bed starts in `bed_in` hours (if it has one ahead) sleepy at `hour`?
    pub fn sleepy(hour: f64, bed_in: Option<f64>) -> bool {
        hour >= YAWN_LATE_H || hour < 3.0 || bed_in.is_some_and(|h| h > 0.0 && h <= YAWN_BEFORE_H)
    }

    /// How hunched those out of doors are now (0 to 1).
    pub fn chill_now(&self) -> f32 {
        if self.quiet {
            0.0
        } else {
            self.feels.map_or(0.0, chill_at)
        }
    }

    /// The lit braziers' rings (middle, places).
    pub fn lit_rings<'a>(
        &'a self,
        street: &'a Street,
    ) -> impl Iterator<Item = (DVec3, &'a [(DVec3, DVec3)])> + 'a {
        self.lit
            .iter()
            .filter_map(move |k| Some((street.pieces.get(*k)?.at, self.rings.get(k)?.as_slice())))
    }

    /// The coals and the light at each lit brazier.
    pub(crate) fn show(&mut self, street: &Street, commands: &mut Commands) {
        let lit = self.lit.clone();
        self.glows.retain(|(k, a, b)| {
            let keep = lit.contains(k);
            if !keep {
                for e in [*a, *b] {
                    if let Ok(mut ec) = commands.get_entity(e) {
                        ec.despawn();
                    }
                }
            }
            keep
        });
        for k in lit {
            if self.glows.iter().any(|g| g.0 == k) {
                continue;
            }
            let Some(b) = street.pieces.get(k) else {
                continue;
            };
            let top = b.at + DVec3::Y * b.tall;
            let coals = commands
                .spawn((
                    Name::new("brazier coals"),
                    Transform {
                        translation: top - DVec3::Y * 0.06,
                        scale: Vec3::new(1.0, 0.45, 1.0),
                        ..Default::default()
                    },
                    MeshRenderer::new(
                        Shape::Sphere {
                            radius: (b.half.x.min(b.half.y) * 0.8) as f32,
                            segments: 10,
                        },
                        StandardMaterial::hex(0xff8a3a).with_emissive([1.0, 0.45, 0.12], 14.0),
                    ),
                ))
                .id();
            let light = commands
                .spawn((
                    Name::new("brazier light"),
                    Transform::from_translation(top + DVec3::Y * 0.35),
                    PointLight {
                        color: [1.0, 0.55, 0.25],
                        intensity_lm: 900.0,
                        range: 7.0,
                        radius: 0.15,
                    },
                    LampFlicker {
                        seed: mix((k, "brazier")) as u32,
                        ..LampFlicker::candle()
                    },
                ))
                .id();
            self.glows.push((k, coals, light));
        }
    }
}

/// Off with the brazier's poses.
pub(crate) fn calm(mut anim: Option<&mut AnimationParams>) {
    if let Some(an) = anim.as_deref_mut()
        && an.values.get("warm_hands").copied().unwrap_or(0.0) != 0.0
    {
        an.set("warm_hands", 0.0);
    }
    crate::chat::hands(anim, 0.0, 0);
}

/// What one going to or at a brazier wants this step.
pub(crate) fn warm_want(
    c: &Cold,
    a: &Around,
    mut anim: Option<&mut AnimationParams>,
) -> Option<Want> {
    let g = c.goal_of(a.me)?;
    if let Some(an) = anim.as_deref_mut() {
        let v = if g.warm { 1.0 } else { 0.0 };
        if an.values.get("warm_hands").copied().unwrap_or(0.0) != v {
            an.set("warm_hands", v);
        }
    }
    crate::chat::hands(anim, g.talk.0, g.talk.1);
    Some(Want {
        activity: Activity::Warm,
        at: Some(g.at),
        facing: g.face.map(|f| f.as_vec3()),
        look: g.look,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::street::{Piece, PlanPiece};

    fn e(n: u32) -> Entity {
        Entity::from_raw_u32(n).unwrap()
    }

    fn street() -> Street {
        let mut s = Street::default();
        s.add(Piece::new(
            &PlanPiece {
                kind: PieceKind::Brazier,
                at: DVec3::ZERO,
                yaw: 0.0,
                half: DVec2::new(0.3, 0.3),
                tall: 0.9,
            },
            None,
        ));
        s
    }

    #[test]
    fn the_cold_is_felt_by_the_wind_and_the_wet_and_mild_days_stay_mild() {
        assert_eq!(feels_c(5.0, 1.0, false), 5.0);
        assert!((feels_c(5.0, 6.0, false) - 1.5).abs() < 1e-5);
        assert!((feels_c(5.0, 40.0, true) - (5.0 - WIND_CHILL_MOST_C - WET_C)).abs() < 1e-5);
        assert_eq!(chill_at(15.0), 0.0);
        assert_eq!(chill_at(CHILL_FULL_C - 3.0), 1.0);
        assert!(chill_at(1.5) > 0.4 && chill_at(1.5) < 0.6);
        assert!(mild(12.0) && !mild(4.0));
    }

    #[test]
    fn on_a_cold_day_the_brazier_is_lit_and_folk_gather_round_it_and_talk() {
        let st = street();
        let mut c = Cold {
            warm_in_100: Some(100),
            ..Default::default()
        };
        c.rings.insert(0, Cold::ring(&st.pieces[0], |_| true));
        let mut folk: Vec<Warmfolk> = (1..=3)
            .map(|n| Warmfolk {
                who: e(n),
                id: format!("f{n}"),
                pos: DVec3::new(n as f64 * 4.0, 0.0, 6.0),
                free: true,
                idle: true,
                passing: false,
                calm: true,
                out: true,
            })
            .collect();
        let mut events = Vec::new();
        let (mut most, mut talkers, mut lines, mut ring_ok) = (0, Vec::new(), Vec::new(), true);
        let mut now = 0.0;
        while now < 200.0 {
            c.tend(&folk, &st, -2.0, 3, 10.0, now, &mut events);
            for f in folk.iter_mut() {
                if let Some(g) = c.goal_of(f.who) {
                    let d = (g.at - f.pos).with_y(0.0);
                    f.pos += d.normalize_or_zero() * d.length().min(0.6);
                }
            }
            for w in &c.warmers {
                ring_ok &= (flat(w.at, DVec3::ZERO) - RING_M).abs() < 1e-6;
                ring_ok &= (w.at + w.face * RING_M).length() < 1e-6;
            }
            most = most.max(c.warmers.iter().filter(|w| w.there.is_some()).count());
            if let Some(t) = c.talker(0)
                && !talkers.contains(&t)
            {
                talkers.push(t);
            }
            lines.extend(c.said.drain(..).map(|s| s.2));
            now += 0.5;
        }
        assert_eq!(c.lit, vec![0], "lit on a cold day");
        assert_eq!(most, 3, "all three round the fire");
        assert!(ring_ok, "each in the ring, facing the coals");
        assert!(talkers.len() >= 2, "they talked by turns: {talkers:?}");
        assert!(lines.contains(&BarkLine::Bitter));
        assert!(events.iter().any(|e| e.kind == "brazier_lit"));
        // A mild day: out, and all home.
        c.tend(&folk, &st, 14.0, 3, 10.1, now, &mut events);
        assert!(c.lit.is_empty() && c.warmers.is_empty());
        assert_eq!(c.let_go().len(), 3);
    }

    #[test]
    fn the_hunch_eases_in_and_a_sleepy_one_yawns_now_and_then() {
        let mut c = Cold::default();
        let mut an = AnimationParams::default();
        let mut now = 0.0;
        for _ in 0..40 {
            c.body(e(1), "f1", 0.8, false, now, 0.1, Some(&mut an));
            now += 0.1;
        }
        let v = an.values.get("chill").copied().unwrap_or(0.0);
        assert!(v > 0.7 && v <= 0.8, "eased up to its chill: {v}");
        for _ in 0..40 {
            c.body(e(1), "f1", 0.0, false, now, 0.1, Some(&mut an));
            now += 0.1;
        }
        assert_eq!(an.values.get("chill").copied().unwrap_or(0.0), 0.0);
        let mut yawns = Vec::new();
        for k in 0..2400 {
            let now = k as f64 * 0.5;
            c.body(e(1), "f1", 0.0, true, now, 0.5, Some(&mut an));
            for t in c.triggers.drain(..) {
                assert_eq!(t.1, "yawn");
                yawns.push(now);
            }
        }
        assert!(
            (5..=20).contains(&yawns.len()),
            "now and then: {}",
            yawns.len()
        );
        assert!(yawns.windows(2).all(|w| w[1] - w[0] >= YAWN_GAP_S));
        assert!(Cold::sleepy(21.0, Some(0.5)) && Cold::sleepy(22.5, None));
        assert!(!Cold::sleepy(14.0, Some(6.0)));
    }
}
