//! A beggar at the church door: the town's beggar sleeps rough in the church porch, and by
//! day sits on the ground beside the door with its bowl before it, asking alms of those who
//! go by. Some stop and drop a coin in the bowl; it blesses them.
//!
//! * **Down by the door.** In the daylight hours ([`ALMS_H`], each day a little early or late
//!   by its own lot), on a dry day, the beggar goes to its pitch by the church door (a spot
//!   of kind [`PITCH_KIND`], put down by [`crate::populace`]) and sits on the ground there
//!   (params `sit_ground`, `ground_pose`: knees up with the arms round them, or cross-legged),
//!   a rag under it and its wooden bowl on the ground before it ([`BOWL_AHEAD_M`]). It gets
//!   up ([`RISE_S`]) and goes back into the porch when the hours end or the rain comes.
//! * **Asking.** It watches the nearest going by within [`WATCH_M`], and asks alms of each
//!   one who comes within [`ASK_M`] (each pair once a day, no oftener than [`ASK_GAP_S`]): both
//!   hands held out, palms up (trigger `warm_hands_seated`), and a line ([`BarkLine::Alms`]).
//! * **Giving.** Some of those asked ([`GIVE_IN_100`], more on the day of rest when the town
//!   comes out of church, fewer of the children) step over to the bowl, stand before it and
//!   toss a coin in (trigger `toss_coin`; the coin lands at [`COIN_AT_S`] and stays in the
//!   bowl); the beggar nods (`nod_yes`) and blesses them ([`BarkLine::BlessYou`]). Of those
//!   who don't, some shake their heads as they walk on ([`SHAKE_IN_100`]).
//! * **The game's.** [`Alms::give`] lets the hero (or anyone the game moves) drop a coin in a
//!   beggar's bowl and be blessed; [`Alms::beggar_near`] finds the one to give to.
//!
//! Story events: `alms_out` / `alms_in` (actor the beggar), `alms_asked` (actor the beggar,
//! target the one asked), `alms_given` (actor the giver, target the beggar).
//!
//! The beggar at the church door, cup or bowl before it, is in every picture of the
//! European town from the Middle Ages on: the "sturdy beggars" and licensed poor of the Tudor
//! poor laws had their badge and their church door, and alms at the church door after the
//! service were a Christian's duty (Bronisław Geremek, *Poverty: A History*, 1994). In the
//! games: Assassin's Creed's beggars who come after the player, Kingdom Come: Deliverance's
//! beggars at Rattay's church, The Witcher 3's beggars in Novigrad asking for a crown.

use engine_core::prelude::*;
use engine_render::{MeshRenderer, Shape, StandardMaterial};
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::bark::BarkLine;
use crate::days::{Activity, Around, Want};

/// The spot kind of a beggar's pitch.
pub const PITCH_KIND: &str = "alms";
/// A beggar's group.
pub const GROUP: &str = "trade.beggar";
/// The hours it sits out (hours) ...
pub const ALMS_H: [f64; 2] = [7.8, 19.4];
/// ... each day up to this much early or late (hours, by lot).
pub const SPREAD_H: f64 = 0.4;
/// At its pitch within this (m), or gives up getting there after this (s).
pub const THERE_M: f64 = 0.45;
pub const GOING_MOST_S: f64 = 150.0;
/// Down onto the ground and up off it (s): the body's own (`sit_to_ground`,
/// `stand_from_ground`).
pub const DOWN_S: f64 = 2.6;
pub const RISE_S: f64 = 2.6;
/// How it sits, in a hundred: knees up with the arms round them; the rest cross-legged.
pub const KNEES_IN_100: u64 = 65;
/// Its bowl on the ground ahead of its spot (m), and where a giver stands before the bowl.
pub const BOWL_AHEAD_M: f64 = 0.5;
pub const GIVE_STAND_M: f64 = 0.55;
/// A giver this near where it stands is there (m): it stops short of its goal.
pub const GIVE_THERE_M: f64 = 0.7;
/// One going by within this (m) is watched, within this asked.
pub const WATCH_M: f64 = 11.0;
pub const ASK_M: f64 = 4.5;
/// No oftener than this (s); the held-out hands last this long (s): `warm_hands_seated`.
pub const ASK_GAP_S: f64 = 5.0;
pub const ASK_S: f64 = 4.0;
/// Of those asked, this many in a hundred give; on the day of rest; of the children.
pub const GIVE_IN_100: u64 = 30;
pub const REST_DAY_GIVE_IN_100: u64 = 50;
pub const CHILD_GIVE_IN_100: u64 = 12;
/// Of those who don't, this many in a hundred shake their heads.
pub const SHAKE_IN_100: u64 = 35;
/// A giver not at the bowl in this long gives up (s); at the bowl, the coin goes in this far
/// into the toss (s), and it walks on after this (s): `toss_coin`.
pub const GIVE_GOING_S: f64 = 15.0;
pub const COIN_AT_S: f64 = 0.6;
pub const TOSS_S: f64 = 1.5;
/// The most coins drawn in a bowl.
pub const COINS_DRAWN_MOST: u32 = 24;

fn mix(parts: impl std::hash::Hash) -> u64 {
    crate::errands::mix(parts)
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// Is one of `role` a beggar?
pub fn is_beggar(role: &str) -> bool {
    let r = role.to_lowercase();
    ["beggar", "mendicant", "pauper", "vagrant"]
        .iter()
        .any(|w| r.split(|c: char| !c.is_alphanumeric()).any(|t| t == *w))
}

/// A beggar's pitch: where it sits and the way it faces (out from the wall).
#[derive(Debug, Clone, PartialEq)]
pub struct Pitch {
    pub at: DVec3,
    pub face: DVec3,
    /// Its beggar's id, if the spot names one.
    pub owner: Option<String>,
}

/// A beggar as the alms see it.
#[derive(Debug, Clone, PartialEq)]
pub struct Asker {
    pub who: Entity,
    pub id: String,
    pub pos: DVec3,
    /// In its own hours with nothing else on.
    pub free: bool,
    pub calm: bool,
}

/// Anyone else out of doors.
#[derive(Debug, Clone, PartialEq)]
pub struct Passer {
    pub who: Entity,
    pub id: String,
    pub pos: DVec3,
    /// On its way somewhere with nothing in hand: may stop to give.
    pub passing: bool,
    pub child: bool,
}

/// One stopped to give.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Giver {
    pub who: Entity,
    pub since: f64,
    /// At the bowl (since when), tossing.
    pub at_bowl: Option<f64>,
    pub coin: bool,
}

/// A beggar out at its pitch (or on its way, or getting up).
#[derive(Debug, Clone, PartialEq)]
pub struct Beggar {
    pub who: Entity,
    pub id: String,
    pub pitch: Pitch,
    pub since: f64,
    pub sat: Option<f64>,
    /// Getting up to go in (since when).
    pub rise: Option<f64>,
    /// How it sits (`ground_pose`).
    pub pose: u8,
    pub watch: Option<Entity>,
    pub asked_at: f64,
    pub coins: u32,
    pub giver: Option<Giver>,
    /// Its rag and bowl as drawn, and the coins drawn in it.
    drawn: Option<(Entity, Entity)>,
    coins_drawn: u32,
}

impl Beggar {
    /// Where its bowl lies.
    pub fn bowl(&self) -> DVec3 {
        self.pitch.at + self.pitch.face * BOWL_AHEAD_M
    }

    /// Where one giving stands.
    pub fn give_stand(&self) -> DVec3 {
        self.bowl() + self.pitch.face * GIVE_STAND_M
    }

    fn down(&self, now: f64) -> bool {
        self.rise.is_none() && self.sat.is_some_and(|t| now - t >= DOWN_S)
    }
}

/// Where one of the alms goes, what it looks at, the way it faces, and how it sits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Goal {
    pub at: DVec3,
    pub face: Option<DVec3>,
    pub look: Option<DVec3>,
    /// Sat on the ground, and how.
    pub sit: Option<u8>,
}

/// The beggars at the church doors, and those who give.
#[derive(Resource, Debug, Default, Clone)]
pub struct Alms {
    /// Nobody begs (a test or a scene that needs the doors left alone: the film's before).
    pub quiet: bool,
    /// Every one asked gives (`Some(100)`), none (`Some(0)`); `None`: by [`GIVE_IN_100`].
    pub give_in_100: Option<u64>,
    pub beggars: Vec<Beggar>,
    pub said: Vec<(Entity, DVec3, BarkLine)>,
    pub triggers: Vec<(Entity, &'static str)>,
    day: u64,
    /// Today: (beggar, one going by) asked.
    told: Vec<(Entity, Entity)>,
    left: Vec<Entity>,
    /// Drawn for beggars gone in, to take away.
    trash: Vec<Entity>,
    at: std::collections::HashMap<Entity, DVec3>,
    now: f64,
}

impl Alms {
    pub fn beggar(&self, who: Entity) -> Option<&Beggar> {
        self.beggars.iter().find(|b| b.who == who)
    }

    fn giving(&self, who: Entity) -> Option<&Beggar> {
        self.beggars
            .iter()
            .find(|b| b.giver.is_some_and(|g| g.who == who))
    }

    /// Is `who` out begging, or stopped to give?
    pub fn busy(&self, who: Entity) -> bool {
        self.beggar(who).is_some() || self.giving(who).is_some()
    }

    /// Those let go this step (back to their day): up off the ground.
    pub fn let_go(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.left)
    }

    /// The beggar sat at its pitch within `m` of `pos`, if any (the nearest).
    pub fn beggar_near(&self, pos: DVec3, m: f64) -> Option<Entity> {
        self.beggars
            .iter()
            .filter(|b| b.down(self.now) && flat(b.pitch.at, pos) <= m)
            .min_by(|a, b| flat(a.pitch.at, pos).total_cmp(&flat(b.pitch.at, pos)))
            .map(|b| b.who)
    }

    /// The game's: `giver` drops a coin in `beggar`'s bowl, and is blessed. False if that
    /// one isn't sat begging.
    pub fn give(&mut self, beggar: Entity, giver: Entity, events: &mut Vec<StoryEvent>) -> bool {
        let now = self.now;
        let Some(b) = self
            .beggars
            .iter_mut()
            .find(|b| b.who == beggar && b.down(now))
        else {
            return false;
        };
        b.coins += 1;
        b.watch = Some(giver);
        let at = b.pitch.at;
        self.triggers.push((beggar, "nod_yes"));
        self.said.push((beggar, at, BarkLine::BlessYou));
        events.push(StoryEvent {
            kind: "alms_given".into(),
            actor: Some(giver),
            target: Some(beggar),
            ..Default::default()
        });
        true
    }

    /// The hour `id` sits out from and goes in at on `day`.
    pub fn hours(id: &str, day: u64) -> (f64, f64) {
        let u = |k: &str| (mix((id, day, "alms", k)) % 1000) as f64 / 1000.0 - 0.5;
        (
            ALMS_H[0] + 2.0 * SPREAD_H * u("out"),
            ALMS_H[1] + 2.0 * SPREAD_H * u("in"),
        )
    }

    /// One step.
    #[allow(clippy::too_many_arguments)]
    pub fn tend(
        &mut self,
        folk: &[Asker],
        passers: &[Passer],
        pitches: &[Pitch],
        day: u64,
        hour: f64,
        fair: bool,
        rest_day: bool,
        now: f64,
        events: &mut Vec<StoryEvent>,
    ) {
        if day != self.day {
            self.day = day;
            self.told.clear();
        }
        self.now = now;
        self.at.clear();
        self.at.extend(folk.iter().map(|f| (f.who, f.pos)));
        self.at.extend(passers.iter().map(|p| (p.who, p.pos)));
        let find = |who: Entity| folk.iter().find(|f| f.who == who);
        let in_hours = |id: &str| {
            let (from, to) = Self::hours(id, day);
            hour >= from && hour < to
        };
        // In again: the hour, the rain, a fright, its day, or never got there. Sat, it gets
        // up first (unless frightened).
        let mut gone = Vec::new();
        for b in &mut self.beggars {
            let f = find(b.who);
            let calm = f.is_some_and(|f| f.calm);
            let stay = !self.quiet
                && fair
                && in_hours(&b.id)
                && f.is_some_and(|f| f.free && f.calm)
                && (b.sat.is_some() || now - b.since < GOING_MOST_S);
            if stay {
                continue;
            }
            match (b.sat, b.rise) {
                (Some(_), None) if calm => {
                    b.rise = Some(now);
                    if let Some(g) = b.giver.take() {
                        self.left.push(g.who);
                    }
                }
                (Some(_), Some(r)) if calm && now - r < RISE_S => {}
                _ => gone.push(b.who),
            }
        }
        self.beggars.retain(|b| {
            if gone.contains(&b.who) {
                if let Some(g) = b.giver {
                    self.left.push(g.who);
                }
                if let Some((rag, bowl)) = b.drawn {
                    self.trash.extend([rag, bowl]);
                }
                false
            } else {
                true
            }
        });
        for who in gone {
            self.left.push(who);
            events.push(said("alms_in", who, None));
        }
        // Sat down at its pitch.
        for b in &mut self.beggars {
            if b.sat.is_none() && find(b.who).is_some_and(|f| flat(f.pos, b.pitch.at) < THERE_M) {
                b.sat = Some(now);
            }
        }
        // Out to its pitch.
        if !self.quiet && fair {
            for f in folk.iter().filter(|f| f.free && f.calm) {
                if self.busy(f.who) || !in_hours(&f.id) {
                    continue;
                }
                let own = Some(f.id.clone());
                let taken: Vec<DVec3> = self.beggars.iter().map(|b| b.pitch.at).collect();
                let Some(pitch) = pitches
                    .iter()
                    .filter(|p| p.owner.is_none() || p.owner == own)
                    .filter(|p| taken.iter().all(|t| flat(*t, p.at) > 0.5))
                    .min_by(|a, b| {
                        let key = |p: &Pitch| (p.owner != own, flat(p.at, f.pos));
                        let (ka, kb) = (key(a), key(b));
                        ka.0.cmp(&kb.0).then(ka.1.total_cmp(&kb.1))
                    })
                    .cloned()
                else {
                    continue;
                };
                let pose = if mix((&f.id, "alms_pose")) % 100 < KNEES_IN_100 {
                    1
                } else {
                    0
                };
                events.push(said("alms_out", f.who, None));
                self.beggars.push(Beggar {
                    who: f.who,
                    id: f.id.clone(),
                    pitch,
                    since: now,
                    sat: None,
                    rise: None,
                    pose,
                    watch: None,
                    asked_at: f64::NEG_INFINITY,
                    coins: 0,
                    giver: None,
                    drawn: None,
                    coins_drawn: 0,
                });
            }
        }
        self.ask_and_give(passers, day, rest_day, now, events);
    }

    /// Each sat watches the nearest going by, asks alms of those who come close, and takes
    /// what they give.
    fn ask_and_give(
        &mut self,
        passers: &[Passer],
        day: u64,
        rest_day: bool,
        now: f64,
        events: &mut Vec<StoryEvent>,
    ) {
        let beggars: Vec<Entity> = self.beggars.iter().map(|b| b.who).collect();
        let givers: Vec<Entity> = self
            .beggars
            .iter()
            .filter_map(|b| b.giver.map(|g| g.who))
            .collect();
        for k in 0..self.beggars.len() {
            // The one giving: to the bowl, the toss, the coin in, off again.
            if let Some(mut g) = self.beggars[k].giver {
                let b = &self.beggars[k];
                let pos = passers.iter().find(|p| p.who == g.who).map(|p| p.pos);
                let mut done = false;
                match (g.at_bowl, pos) {
                    (_, None) => done = true,
                    (None, Some(p)) => {
                        if flat(p, b.give_stand()) < GIVE_THERE_M {
                            g.at_bowl = Some(now);
                            self.triggers.push((g.who, "toss_coin"));
                        } else if now - g.since > GIVE_GOING_S {
                            done = true;
                        }
                    }
                    (Some(t), Some(_)) => {
                        if !g.coin && now - t >= COIN_AT_S {
                            g.coin = true;
                            self.triggers.push((b.who, "nod_yes"));
                            self.said.push((b.who, b.pitch.at, BarkLine::BlessYou));
                            events.push(StoryEvent {
                                kind: "alms_given".into(),
                                actor: Some(g.who),
                                target: Some(b.who),
                                ..Default::default()
                            });
                        }
                        done = now - t >= TOSS_S;
                    }
                }
                let b = &mut self.beggars[k];
                if g.coin && b.giver.is_some_and(|x| !x.coin) {
                    b.coins += 1;
                }
                if done {
                    b.giver = None;
                    self.left.push(g.who);
                } else {
                    b.giver = Some(g);
                }
            }
            let b = &self.beggars[k];
            if !b.down(now) {
                continue;
            }
            let seat = b.pitch.at;
            let by: Vec<&Passer> = passers
                .iter()
                .filter(|p| {
                    !beggars.contains(&p.who)
                        && !givers.contains(&p.who)
                        && flat(p.pos, seat) <= WATCH_M
                })
                .collect();
            let watch = b.giver.map(|g| g.who).or_else(|| {
                by.iter()
                    .min_by(|x, y| flat(x.pos, seat).total_cmp(&flat(y.pos, seat)))
                    .map(|p| p.who)
            });
            let mut ask = None;
            if b.giver.is_none() && now - b.asked_at >= ASK_GAP_S {
                for p in by.iter().filter(|p| flat(p.pos, seat) <= ASK_M) {
                    if self.told.contains(&(b.who, p.who)) {
                        continue;
                    }
                    self.told.push((b.who, p.who));
                    ask = Some((*p).clone());
                    break;
                }
            }
            let (who, id) = (b.who, b.id.clone());
            let b = &mut self.beggars[k];
            b.watch = ask.as_ref().map(|p| p.who).or(watch);
            let Some(p) = ask else {
                continue;
            };
            b.asked_at = now;
            self.triggers.push((who, "warm_hands_seated"));
            self.said.push((who, seat, BarkLine::Alms));
            events.push(said("alms_asked", who, Some(p.who)));
            let odds = self.give_in_100.unwrap_or(if p.child {
                CHILD_GIVE_IN_100
            } else if rest_day {
                REST_DAY_GIVE_IN_100
            } else {
                GIVE_IN_100
            });
            let lot = mix((&id, &p.id, day, "alms"));
            if p.passing && lot % 100 < odds {
                b.giver = Some(Giver {
                    who: p.who,
                    since: now,
                    at_bowl: None,
                    coin: false,
                });
            } else if lot / 100 % 100 < SHAKE_IN_100 {
                self.triggers.push((p.who, "shake_head"));
            }
        }
    }

    /// Where `who` goes, what it looks at, the way it faces, and how it sits.
    pub fn goal_of(&self, who: Entity) -> Option<Goal> {
        let head = |e: Entity| self.at.get(&e).map(|p| *p + DVec3::Y * 1.3);
        if let Some(b) = self.beggar(who) {
            let sat = b.sat.is_some() && b.rise.is_none();
            let look = b
                .watch
                .and_then(head)
                .unwrap_or(b.pitch.at + b.pitch.face * 5.0 + DVec3::Y * 1.0);
            return Some(Goal {
                at: b.pitch.at,
                face: b.sat.is_some().then_some(b.pitch.face),
                look: Some(look),
                sit: sat.then_some(b.pose),
            });
        }
        let b = self.giving(who)?;
        Some(Goal {
            at: b.give_stand(),
            face: Some(-b.pitch.face),
            look: Some(b.bowl()),
            sit: None,
        })
    }

    /// Held at its pitch, or at the bowl, once near it (where, facing).
    pub fn held(&self, who: Entity, pos: DVec3) -> Option<(DVec3, DVec3)> {
        if let Some(b) = self.beggar(who) {
            return (b.sat.is_some() && flat(pos, b.pitch.at) < 1.2)
                .then_some((b.pitch.at, b.pitch.face));
        }
        let b = self.giving(who)?;
        let at = b.give_stand();
        (b.giver.is_some_and(|g| g.at_bowl.is_some()) && flat(pos, at) < GIVE_THERE_M + 0.3)
            .then_some((at, -b.pitch.face))
    }

    /// Draw each sat beggar's rag and bowl, and the coins in it; clear them away when it goes.
    pub fn show(&mut self, commands: &mut Commands) {
        let now = self.now;
        for b in &mut self.beggars {
            let out = b.sat.is_some_and(|t| now - t >= 0.5 * DOWN_S) && b.rise.is_none();
            match (out, b.drawn) {
                (true, None) => {
                    b.drawn = Some(draw_pitch(commands, b));
                    b.coins_drawn = 0;
                }
                (false, Some((rag, bowl))) => {
                    for e in [rag, bowl] {
                        if let Ok(mut ec) = commands.get_entity(e) {
                            ec.despawn();
                        }
                    }
                    b.drawn = None;
                }
                _ => {}
            }
            if let Some((_, bowl)) = b.drawn {
                while b.coins_drawn < b.coins.min(COINS_DRAWN_MOST) {
                    draw_coin(commands, bowl, &b.id, b.coins_drawn);
                    b.coins_drawn += 1;
                }
            }
        }
        // Those gone in: their things too.
        for e in self.trash.drain(..) {
            if let Ok(mut ec) = commands.get_entity(e) {
                ec.despawn();
            }
        }
    }
}

fn said(kind: &str, who: Entity, target: Option<Entity>) -> StoryEvent {
    StoryEvent {
        kind: kind.into(),
        actor: Some(who),
        target,
        ..Default::default()
    }
}

/// The rag it sits on and the bowl before it.
fn draw_pitch(commands: &mut Commands, b: &Beggar) -> (Entity, Entity) {
    let face = b.pitch.face.with_y(0.0).normalize_or(DVec3::Z);
    let turn = Quat::from_rotation_arc(Vec3::Z, face.as_vec3());
    let rag = commands
        .spawn((
            Name::new("beggar's rag"),
            Transform {
                // Under the hips, which sit behind the spot.
                translation: b.pitch.at - face * 0.2 + DVec3::Y * 0.006,
                rotation: turn * Quat::from_rotation_y(0.12),
                ..Default::default()
            },
            MeshRenderer::new(
                Shape::Cuboid {
                    size: [0.78, 0.012, 0.92],
                },
                StandardMaterial::hex(0x5a4b3a).with_roughness(1.0),
            ),
        ))
        .id();
    // A bundle at its side.
    commands.spawn((
        Name::new("beggar's bundle"),
        Transform {
            translation: DVec3::new(0.48, 0.13, 0.25),
            rotation: Quat::from_rotation_y(0.5),
            ..Default::default()
        },
        MeshRenderer::new(
            Shape::RoundedCuboid {
                size: [0.36, 0.24, 0.28],
                radius: 0.09,
                segments: 3,
            },
            StandardMaterial::hex(0x6e5f48).with_roughness(1.0),
        ),
        ChildOf(rag),
    ));
    let wood = StandardMaterial::hex(0x7a5232).with_roughness(0.8);
    let bowl = commands
        .spawn((
            Name::new("beggar's bowl"),
            Transform {
                translation: b.bowl(),
                rotation: turn,
                ..Default::default()
            },
        ))
        .id();
    for (y, r, h, m) in [
        (0.012, 0.055, 0.024, wood),
        (0.045, 0.095, 0.05, wood),
        (
            0.071,
            0.083,
            0.004,
            StandardMaterial::hex(0x3a2614).with_roughness(1.0),
        ),
    ] {
        commands.spawn((
            Transform::from_translation(DVec3::Y * y),
            MeshRenderer::new(
                Shape::Cylinder {
                    radius: r,
                    height: h,
                    segments: 18,
                },
                m,
            ),
            ChildOf(bowl),
        ));
    }
    (rag, bowl)
}

/// Coin `c` in the bowl.
fn draw_coin(commands: &mut Commands, bowl: Entity, id: &str, c: u32) {
    let u = mix((id, c, "coin"));
    let a = (u % 628) as f32 / 100.0;
    let r = 0.01 + (u / 1000 % 55) as f32 / 1000.0;
    commands.spawn((
        Name::new("coin"),
        Transform {
            translation: DVec3::new(
                (a.cos() * r) as f64,
                0.075 + 0.004 * (c % 3) as f64,
                (a.sin() * r) as f64,
            ),
            rotation: Quat::from_rotation_x(0.15 * ((c % 3) as f32 - 1.0)),
            ..Default::default()
        },
        MeshRenderer::new(
            Shape::Cylinder {
                radius: 0.017,
                height: 0.004,
                segments: 10,
            },
            if c % 4 == 3 {
                StandardMaterial::hex(0xb9bcc0)
                    .with_metallic(0.9)
                    .with_roughness(0.35)
            } else {
                StandardMaterial::hex(0xa8673a)
                    .with_metallic(0.85)
                    .with_roughness(0.45)
            },
        ),
        ChildOf(bowl),
    ));
}

/// Set a param only when it changes.
fn param(anim: Option<&mut AnimationParams>, name: &str, v: f32) {
    if let Some(an) = anim
        && an.values.get(name).copied().unwrap_or(0.0) != v
    {
        an.set(name, v);
    }
}

/// Up off the ground.
pub(crate) fn calm(anim: Option<&mut AnimationParams>) {
    param(anim, "sit_ground", 0.0);
}

/// What a beggar, or one stopped to give, wants this step.
pub(crate) fn alms_want(
    alms: &Alms,
    a: &Around,
    mut anim: Option<&mut AnimationParams>,
) -> Option<Want> {
    let g = alms.goal_of(a.me)?;
    if let Some(pose) = g.sit {
        param(anim.as_deref_mut(), "ground_pose", f32::from(pose));
    }
    param(anim, "sit_ground", if g.sit.is_some() { 1.0 } else { 0.0 });
    Some(Want {
        activity: Activity::Alms,
        at: Some(g.at),
        facing: g.face.map(|f| f.as_vec3()),
        look: g.look,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(n: u32) -> Entity {
        Entity::from_raw_u32(n).unwrap()
    }

    fn pitch() -> Pitch {
        Pitch {
            at: DVec3::new(0.0, 0.0, 0.0),
            face: DVec3::Z,
            owner: Some("beggar".into()),
        }
    }

    /// Steps from `from_h` to `to_h`: the beggar walks to its goal (back to the porch, 6 m
    /// behind, when not out), two walkers go up and down the street 3 m before the pitch
    /// (stepping over to the bowl when they give).
    fn run(
        a: &mut Alms,
        from_h: f64,
        to_h: f64,
        fair: impl Fn(f64) -> bool,
        events: &mut Vec<StoryEvent>,
        each: &mut dyn FnMut(&Alms, f64),
    ) {
        let porch = DVec3::new(-3.0, 0.0, -1.0);
        let mut me = Asker {
            who: e(1),
            id: "beggar".into(),
            pos: porch,
            free: true,
            calm: true,
        };
        let mut walkers: Vec<Passer> = (0..2)
            .map(|k| Passer {
                who: e(10 + k),
                id: format!("walker{k}"),
                pos: DVec3::new(-14.0 + 10.0 * k as f64, 0.0, 3.0),
                passing: true,
                child: false,
            })
            .collect();
        let mut dir = [1.0, -1.0];
        let mut now = 0.0;
        loop {
            let hour = from_h + now / 3600.0;
            if hour >= to_h {
                break;
            }
            a.tend(
                std::slice::from_ref(&me),
                &walkers,
                &[pitch()],
                4,
                hour,
                fair(hour),
                false,
                now,
                events,
            );
            let to = a.goal_of(me.who).map_or(porch, |g| g.at);
            let dv = (to - me.pos).with_y(0.0);
            me.pos += dv.normalize_or_zero() * dv.length().min(0.5);
            for (k, w) in walkers.iter_mut().enumerate() {
                if let Some(g) = a.goal_of(w.who) {
                    let dv = (g.at - w.pos).with_y(0.0);
                    w.pos += dv.normalize_or_zero() * dv.length().min(0.6);
                    continue;
                }
                // Back onto the street, then along it.
                if (w.pos.z - 3.0).abs() > 0.05 {
                    w.pos.z += (3.0 - w.pos.z).clamp(-0.6, 0.6);
                    continue;
                }
                if w.pos.x.abs() > 15.0 {
                    dir[k] = -w.pos.x.signum();
                }
                w.pos.x += dir[k] * 0.6;
            }
            each(a, hour);
            a.said.clear();
            a.triggers.clear();
            now += 0.5;
        }
    }

    #[test]
    fn the_beggar_sits_by_the_door_asks_alms_and_one_who_gives_drops_a_coin_in_the_bowl() {
        let mut a = Alms {
            give_in_100: Some(100),
            ..Default::default()
        };
        let mut events = Vec::new();
        let (mut sat, mut asks, mut blessed, mut tossed, mut held_out) = (0, 0, 0, 0, 0);
        let mut stood_at_bowl = true;
        let (from, to) = Alms::hours("beggar", 4);
        run(
            &mut a,
            from - 0.02,
            from + 0.08,
            |_| true,
            &mut events,
            &mut |a, _| {
                if let Some(b) = a.beggar(e(1)) {
                    if b.sat.is_some() {
                        sat += 1;
                    }
                    if let Some(g) = b.giver
                        && let Some(goal) = a.goal_of(g.who)
                    {
                        stood_at_bowl &= flat(goal.at, b.bowl()) < GIVE_STAND_M + 0.01;
                        stood_at_bowl &= goal.face.is_some_and(|f| f.dot(-b.pitch.face) > 0.99);
                    }
                }
                asks += a.said.iter().filter(|s| s.2 == BarkLine::Alms).count();
                blessed += a.said.iter().filter(|s| s.2 == BarkLine::BlessYou).count();
                tossed += a.triggers.iter().filter(|t| t.1 == "toss_coin").count();
                held_out += a
                    .triggers
                    .iter()
                    .filter(|t| t.0 == e(1) && t.1 == "warm_hands_seated")
                    .count();
            },
        );
        let _ = to;
        assert!(sat > 100, "sat at its pitch: {sat}");
        assert_eq!(asks, 2, "asked each walker once");
        assert_eq!(held_out, 2, "hands held out each time");
        assert_eq!(tossed, 2, "both gave");
        assert_eq!(blessed, 2, "and were blessed");
        assert!(stood_at_bowl, "givers stand before the bowl facing it");
        assert_eq!(a.beggar(e(1)).unwrap().coins, 2);
        let told = |k: &str| events.iter().filter(|x| x.kind == k).count();
        assert_eq!(told("alms_out"), 1);
        assert_eq!(told("alms_asked"), 2);
        assert_eq!(told("alms_given"), 2);
        assert!(!a.busy(e(10)) && !a.busy(e(11)), "the givers walked on");
    }

    #[test]
    fn at_the_hours_end_or_in_the_rain_the_beggar_gets_up_and_goes_in() {
        let (from, to) = Alms::hours("beggar", 4);
        for (start, end, rain_at) in [
            (to - 0.05, to + 0.02, 99.0),
            (from, from + 0.1, from + 0.05),
        ] {
            let mut a = Alms {
                give_in_100: Some(0),
                ..Default::default()
            };
            let mut events = Vec::new();
            let (mut rose, mut sat) = (false, false);
            run(
                &mut a,
                start,
                end,
                |h| h < rain_at,
                &mut events,
                &mut |a, _| {
                    if let Some(b) = a.beggar(e(1)) {
                        sat |= b.sat.is_some();
                        rose |= b.rise.is_some();
                        if b.rise.is_some() {
                            assert_eq!(a.goal_of(e(1)).unwrap().sit, None, "up off the ground");
                        }
                    }
                },
            );
            assert!(sat && rose, "sat, then got up first");
            assert!(a.beggars.is_empty(), "and went in");
            assert!(a.let_go().contains(&e(1)));
            assert_eq!(events.iter().filter(|x| x.kind == "alms_in").count(), 1);
            assert_eq!(
                events.iter().filter(|x| x.kind == "alms_given").count(),
                0,
                "nobody gave at 0 in 100"
            );
        }
    }

    #[test]
    fn beggars_by_their_names_and_the_hours_vary_a_little() {
        assert!(is_beggar("beggar") && is_beggar("Old Beggar") && is_beggar("a vagrant"));
        assert!(!is_beggar("beggarman's son's dog-") || is_beggar("beggarman's"));
        assert!(!is_beggar("baker"));
        for day in 0..50 {
            let (from, to) = Alms::hours("beggar", day);
            assert!((from - ALMS_H[0]).abs() <= SPREAD_H && (to - ALMS_H[1]).abs() <= SPREAD_H);
        }
    }
}
