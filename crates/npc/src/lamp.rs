//! The lamplighter: at dusk the town's lamplighter walks from lamp to lamp with a lit pole and
//! lights each one; at first light it goes round again and puts them out.
//!
//! * **Lamps.** A [`UseSpot`] of kind `Other("lamp")` stands at the foot of a lamp post (its
//!   lantern [`LAMP_H`] above), facing the side the lamplighter reaches up from. With
//!   `action` "post" this module draws the post and its lantern too (a town with no lamp models
//!   of its own, as [`crate::populace`] lays out); otherwise the game's own lamp is there and
//!   only its flame and light are added. A lit lamp is a warm flickering [`PointLight`] and a
//!   glowing flame in the lantern.
//! * **When.** Lamps should burn from [`LIGHT_FROM_H`] to [`OUT_FROM_H`] (the watch's dark is
//!   [`crate::watch::dark`]).
//! * **The rounds.** A lamplighter (a resident in the group `trade.lamplighter`) with lamps to
//!   change and nothing else on goes round them, the nearest next each time, and at each stops
//!   [`TEND_S`] reaching up with its pole (param `light_lamp`; trigger `light_lamp` or
//!   `snuff_lamp`), the lamp changing partway. Its pole (param `lamp_pole`) carries a small
//!   flame on the dusk round. Two lamplighters share the lamps out by who is nearer. A lamp it
//!   cannot reach in [`REACH_S`] is left for the next round.
//! * **No lamplighter.** A town without one has its lamps light and go out by themselves, each
//!   at its own moment in the first [`SELF_SPREAD_H`] of the hour.
//!
//! Story events: `light_lamp` and `snuff_lamp` (actor; amount the lamps left on the round).
//!
//! As in a town before gas mains were laid everywhere: the lamplighter with ladder or long pole
//! and a little flame, lighting the oil lamps one by one at nightfall and going round again at
//! dawn to put them out.
//!
//! [`UseSpot`]: engine_world::UseSpot

use engine_core::prelude::*;
use engine_render::{LampFlicker, MeshRenderer, PointLight, Shape, StandardMaterial};
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::days::{Activity, Around, Want};

/// Lamps burn from this hour, through the night, to this one.
pub const LIGHT_FROM_H: f64 = 20.0;
pub const OUT_FROM_H: f64 = 5.2;
/// The lantern's height over the foot of its post (m).
pub const LAMP_H: f64 = 2.75;
/// Where the lamplighter stands, this far out from the post (m).
pub const STAND_M: f64 = 0.65;
/// At each lamp (s), and how far into it the lamp changes.
pub const TEND_S: f64 = 3.4;
pub const CHANGE_AT: f64 = 0.62;
/// Close enough to a lamp's place (flat m).
pub const THERE_M: f64 = 0.6;
/// A lamp not reached in this long is left for the next round (s).
pub const REACH_S: f64 = 150.0;
/// Without a lamplighter, each lamp changes by itself within this much of its hour.
pub const SELF_SPREAD_H: f64 = 0.4;
/// A lamp's light.
pub const LAMP_LM: f32 = 1500.0;
pub const LAMP_RANGE_M: f32 = 15.0;

fn mix(parts: impl std::hash::Hash) -> u64 {
    crate::errands::mix(parts)
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn unit(seed: u64) -> f64 {
    (seed >> 11) as f64 / (1u64 << 53) as f64
}

/// Should the lamps burn at `hour`?
pub fn lamps_lit(hour: f64) -> bool {
    !(OUT_FROM_H..LIGHT_FROM_H).contains(&hour)
}

/// A lamp this step (from the planner's spots).
#[derive(Debug, Clone, PartialEq)]
pub struct LampSite {
    pub spot: Entity,
    pub at: DVec3,
    pub facing: DVec3,
    /// Draw the post and its lantern.
    pub post: bool,
}

/// A lamplighter this step (from the planner).
#[derive(Debug, Clone)]
pub struct Lighter {
    pub who: Entity,
    pub pos: DVec3,
    /// Free to go round (not taken up by something else).
    pub calm: bool,
}

/// A lamp in the town.
#[derive(Debug, Clone, PartialEq)]
pub struct Lamp {
    pub spot: Entity,
    pub at: DVec3,
    pub facing: DVec3,
    pub post: bool,
    pub lit: bool,
    /// Left this dusk or dawn (could not be reached).
    skipped: bool,
    drawn: Vec<Entity>,
    flame: Option<(Entity, Entity)>,
}

impl Lamp {
    /// Its lantern's middle.
    pub fn head(&self) -> DVec3 {
        self.at + DVec3::Y * LAMP_H
    }

    /// Where the lamplighter stands to reach it, and the way it faces then.
    pub fn stand(&self) -> (DVec3, DVec3) {
        (self.at + self.facing * STAND_M, -self.facing)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stage {
    Going { since: f64 },
    Tending { since: f64, changed: bool },
}

/// A lamplighter's round.
#[derive(Debug, Clone, PartialEq)]
pub struct Round {
    pub who: Entity,
    /// Lighting (dusk) or putting out (dawn).
    pub lighting: bool,
    /// The lamps still to do, next first.
    pub lamps: Vec<Entity>,
    pub stage: Stage,
    pub place: DVec3,
    pub face: DVec3,
    pub look: DVec3,
    pole: Option<Vec<Entity>>,
}

impl Round {
    pub fn tending(&self) -> bool {
        matches!(self.stage, Stage::Tending { .. })
    }
}

/// The town's lamps and its lamplighters' rounds.
#[derive(Resource, Debug, Default, Clone)]
pub struct Lamps {
    /// Lamps left as they are (a test or a scene that sets them itself).
    pub quiet: bool,
    pub lamps: Vec<Lamp>,
    pub rounds: Vec<Round>,
    /// Whether the lamps should burn, as of the last step (a change clears the skipped).
    wanted: Option<bool>,
    pub(crate) triggers: Vec<(Entity, &'static str)>,
    left: Vec<Entity>,
    gone: Vec<Entity>,
}

impl Lamps {
    pub fn of(&self, who: Entity) -> Option<&Round> {
        self.rounds.iter().find(|r| r.who == who)
    }

    pub fn busy(&self, who: Entity) -> bool {
        self.of(who).is_some()
    }

    pub fn lamp(&self, spot: Entity) -> Option<&Lamp> {
        self.lamps.iter().find(|l| l.spot == spot)
    }

    /// How many lamps burn.
    pub fn burning(&self) -> usize {
        self.lamps.iter().filter(|l| l.lit).count()
    }

    /// Keeps the lamps in step with the town's spots.
    pub(crate) fn sites(&mut self, sites: &[LampSite], hour: f64) {
        let mut gone = Vec::new();
        for (k, l) in self.lamps.iter().enumerate() {
            if !sites.iter().any(|s| s.spot == l.spot) {
                gone.push(k);
            }
        }
        for k in gone.into_iter().rev() {
            let l = self.lamps.remove(k);
            self.gone.extend(l.drawn);
            if let Some((a, b)) = l.flame {
                self.gone.extend([a, b]);
            }
        }
        for s in sites {
            match self.lamps.iter_mut().find(|l| l.spot == s.spot) {
                Some(l) => {
                    l.at = s.at;
                    l.facing = s.facing;
                }
                None => self.lamps.push(Lamp {
                    spot: s.spot,
                    at: s.at,
                    facing: s.facing,
                    post: s.post,
                    // A lamp found at night is already burning (the round was before we came).
                    lit: lamps_lit(hour) && !self.quiet,
                    skipped: false,
                    drawn: Vec::new(),
                    flame: None,
                }),
            }
        }
    }

    /// One step: rounds planned, walked and tended; lamps lit and put out.
    pub(crate) fn tend(
        &mut self,
        lighters: &[Lighter],
        hour: f64,
        now: f64,
        events: &mut Vec<StoryEvent>,
    ) {
        self.triggers.clear();
        let want = lamps_lit(hour);
        if self.wanted != Some(want) {
            self.wanted = Some(want);
            for l in &mut self.lamps {
                l.skipped = false;
            }
        }
        // Gone or taken up by something else: the round ends where it is.
        let mut ended = Vec::new();
        for (k, r) in self.rounds.iter().enumerate() {
            let calm = lighters.iter().any(|l| l.who == r.who && l.calm);
            if !calm || self.quiet || r.lighting != want {
                ended.push(k);
            }
        }
        for k in ended.into_iter().rev() {
            self.end(k);
        }
        if self.quiet {
            return;
        }
        if lighters.is_empty() {
            // Nobody to go round: each lamp by itself, at its own moment.
            let from = if want { LIGHT_FROM_H } else { OUT_FROM_H };
            let since = (hour - from).rem_euclid(24.0);
            for l in &mut self.lamps {
                let at = unit(mix((l.spot.index_u32(), "self"))) * SELF_SPREAD_H;
                if l.lit != want && since >= at {
                    l.lit = want;
                }
            }
            return;
        }
        // New rounds: the lamps still to change, shared out to the nearer free lamplighter.
        let free: Vec<&Lighter> = lighters
            .iter()
            .filter(|l| l.calm && !self.busy(l.who))
            .collect();
        if !free.is_empty() {
            let taken: Vec<Entity> = self.rounds.iter().flat_map(|r| r.lamps.clone()).collect();
            let due: Vec<&Lamp> = self
                .lamps
                .iter()
                .filter(|l| l.lit != want && !l.skipped && !taken.contains(&l.spot))
                .collect();
            for f in &free {
                let mine: Vec<&Lamp> = due
                    .iter()
                    .copied()
                    .filter(|l| {
                        let near = free
                            .iter()
                            .min_by(|a, b| flat(a.pos, l.at).total_cmp(&flat(b.pos, l.at)));
                        near.is_some_and(|n| n.who == f.who)
                    })
                    .collect();
                if mine.is_empty() {
                    continue;
                }
                // The nearest next, from where it stands.
                let mut order: Vec<Entity> = Vec::new();
                let mut left: Vec<&Lamp> = mine;
                let mut from = f.pos;
                while !left.is_empty() {
                    let (k, _) = left
                        .iter()
                        .enumerate()
                        .min_by(|a, b| flat(a.1.at, from).total_cmp(&flat(b.1.at, from)))
                        .unwrap();
                    let l = left.remove(k);
                    from = l.at;
                    order.push(l.spot);
                }
                let mut r = Round {
                    who: f.who,
                    lighting: want,
                    lamps: order,
                    stage: Stage::Going { since: now },
                    place: f.pos,
                    face: DVec3::Z,
                    look: f.pos,
                    pole: None,
                };
                self.aim(&mut r);
                self.rounds.push(r);
            }
        }
        // The rounds.
        let pos = |e: Entity| lighters.iter().find(|l| l.who == e).map(|l| l.pos);
        let mut done = Vec::new();
        for k in 0..self.rounds.len() {
            let Some(p) = pos(self.rounds[k].who) else {
                continue;
            };
            let Some(&lamp) = self.rounds[k].lamps.first() else {
                done.push(k);
                continue;
            };
            match self.rounds[k].stage {
                Stage::Going { since } => {
                    if flat(p, self.rounds[k].place) < THERE_M {
                        let r = &mut self.rounds[k];
                        r.stage = Stage::Tending {
                            since: now,
                            changed: false,
                        };
                        let t = if r.lighting {
                            "light_lamp"
                        } else {
                            "snuff_lamp"
                        };
                        self.triggers.push((r.who, t));
                    } else if now - since > REACH_S {
                        if let Some(l) = self.lamps.iter_mut().find(|l| l.spot == lamp) {
                            l.skipped = true;
                        }
                        self.next(k, now);
                    }
                }
                Stage::Tending { since, changed } => {
                    if !changed && now - since >= TEND_S * CHANGE_AT {
                        let lighting = self.rounds[k].lighting;
                        if let Some(l) = self.lamps.iter_mut().find(|l| l.spot == lamp) {
                            l.lit = lighting;
                        }
                        let r = &mut self.rounds[k];
                        r.stage = Stage::Tending {
                            since,
                            changed: true,
                        };
                        events.push(StoryEvent {
                            kind: if lighting { "light_lamp" } else { "snuff_lamp" }.into(),
                            actor: Some(r.who),
                            amount: (r.lamps.len() - 1) as f64,
                            ..Default::default()
                        });
                    }
                    if now - since >= TEND_S {
                        self.next(k, now);
                    }
                }
            }
        }
        for k in done.into_iter().rev() {
            self.end(k);
        }
    }

    /// On to the round's next lamp (any already as wanted passed over).
    fn next(&mut self, k: usize, now: f64) {
        let mut r = self.rounds[k].clone();
        if !r.lamps.is_empty() {
            r.lamps.remove(0);
        }
        r.lamps.retain(|s| {
            self.lamp(*s)
                .is_some_and(|l| l.lit != r.lighting && !l.skipped)
        });
        r.stage = Stage::Going { since: now };
        self.aim(&mut r);
        self.rounds[k] = r;
    }

    /// Points the round at its next lamp.
    fn aim(&self, r: &mut Round) {
        if let Some(l) = r.lamps.first().and_then(|s| self.lamp(*s)) {
            let (at, face) = l.stand();
            r.place = at;
            r.face = face;
            r.look = l.head();
        }
    }

    fn end(&mut self, k: usize) {
        let r = self.rounds.remove(k);
        self.gone.extend(r.pole.into_iter().flatten());
        self.left.push(r.who);
    }

    /// Those done going round (their poses put away).
    pub(crate) fn let_go(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.left)
    }

    /// Posts, lanterns, flames and lights, and the lamplighters' poles, shown as they are.
    pub(crate) fn show(&mut self, commands: &mut Commands) {
        for e in self.gone.drain(..) {
            if let Ok(mut ec) = commands.get_entity(e) {
                ec.despawn();
            }
        }
        let iron = StandardMaterial::hex(0x2b2a28).with_roughness(0.55);
        let glass = StandardMaterial::hex(0x6a6250).with_roughness(0.2);
        for l in &mut self.lamps {
            if l.post && l.drawn.is_empty() {
                let at = l.at;
                l.drawn.push(
                    commands
                        .spawn((
                            Name::new("lamp post"),
                            Transform::from_translation(at + DVec3::Y * (LAMP_H - 0.25) * 0.5),
                            MeshRenderer::new(
                                Shape::Cylinder {
                                    radius: 0.055,
                                    height: (LAMP_H - 0.25) as f32,
                                    segments: 10,
                                },
                                iron.clone(),
                            ),
                        ))
                        .id(),
                );
                // The lantern: a glass box under a little roof.
                l.drawn.push(
                    commands
                        .spawn((
                            Transform::from_translation(l.head()),
                            MeshRenderer::new(
                                Shape::Cuboid {
                                    size: [0.3, 0.4, 0.3],
                                },
                                glass.clone(),
                            ),
                        ))
                        .id(),
                );
                l.drawn.push(
                    commands
                        .spawn((
                            Transform::from_translation(l.head() + DVec3::Y * 0.25),
                            MeshRenderer::new(
                                Shape::Cuboid {
                                    size: [0.42, 0.08, 0.42],
                                },
                                iron.clone(),
                            ),
                        ))
                        .id(),
                );
            }
            match (l.lit, l.flame) {
                (true, None) => {
                    let head = l.head();
                    let flame = commands
                        .spawn((
                            Name::new("lamp flame"),
                            Transform {
                                translation: head - DVec3::Y * 0.04,
                                scale: Vec3::new(0.7, 1.3, 0.7),
                                ..Default::default()
                            },
                            MeshRenderer::new(
                                Shape::Sphere {
                                    radius: 0.06,
                                    segments: 8,
                                },
                                StandardMaterial::hex(0xffc36a)
                                    .with_emissive([1.0, 0.62, 0.22], 18.0),
                            ),
                        ))
                        .id();
                    let light = commands
                        .spawn((
                            Name::new("lamp light"),
                            Transform::from_translation(head),
                            PointLight {
                                color: [1.0, 0.66, 0.34],
                                intensity_lm: LAMP_LM,
                                range: LAMP_RANGE_M,
                                radius: 0.08,
                            },
                            LampFlicker {
                                seed: mix((l.spot.index_u32(), "flicker")) as u32,
                                ..LampFlicker::candle()
                            },
                        ))
                        .id();
                    l.flame = Some((flame, light));
                }
                (false, Some((a, b))) => {
                    for e in [a, b] {
                        if let Ok(mut ec) = commands.get_entity(e) {
                            ec.despawn();
                        }
                    }
                    l.flame = None;
                }
                _ => {}
            }
        }
        // The pole, held up and forward; a small flame on its tip at dusk.
        for r in &mut self.rounds {
            if r.pole.is_some() {
                continue;
            }
            let pole = commands
                .spawn((
                    Name::new("lamplighter's pole"),
                    Transform {
                        translation: DVec3::new(0.22, 1.55, -0.32),
                        rotation: Quat::from_rotation_x(-0.42),
                        ..Default::default()
                    },
                    MeshRenderer::new(
                        Shape::Cylinder {
                            radius: 0.018,
                            height: 2.1,
                            segments: 6,
                        },
                        StandardMaterial::hex(0x5a4128).with_roughness(0.8),
                    ),
                    ChildOf(r.who),
                ))
                .id();
            let mut parts = vec![pole];
            if r.lighting {
                parts.push(
                    commands
                        .spawn((
                            Transform::from_translation(DVec3::Y * 1.07),
                            MeshRenderer::new(
                                Shape::Sphere {
                                    radius: 0.03,
                                    segments: 6,
                                },
                                StandardMaterial::hex(0xffc36a)
                                    .with_emissive([1.0, 0.6, 0.2], 14.0),
                            ),
                            PointLight {
                                color: [1.0, 0.62, 0.3],
                                intensity_lm: 60.0,
                                range: 4.0,
                                radius: 0.03,
                            },
                            ChildOf(pole),
                        ))
                        .id(),
                );
            }
            r.pole = Some(parts);
        }
    }
}

fn poses(anim: Option<&mut AnimationParams>, poses: &[(&str, bool)]) {
    if let Some(an) = anim {
        for &(n, on) in poses {
            let v = if on { 1.0 } else { 0.0 };
            if an.values.get(n).copied().unwrap_or(0.0) != v {
                an.set(n, v);
            }
        }
    }
}

/// Off with the lamplighter's poses.
pub(crate) fn calm(anim: Option<&mut AnimationParams>) {
    poses(anim, &[("lamp_pole", false), ("light_lamp", false)]);
}

/// A lamplighter on its round: to the next lamp, reaching up to it.
pub(crate) fn lamp_want(l: &Lamps, a: &Around, anim: Option<&mut AnimationParams>) -> Option<Want> {
    let r = l.of(a.me)?;
    poses(anim, &[("lamp_pole", true), ("light_lamp", r.tending())]);
    Some(Want {
        activity: Activity::Lamps,
        at: Some(r.place),
        facing: Some(r.face.as_vec3()),
        look: Some(r.look),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(n: u32) -> Entity {
        Entity::from_raw_u32(n).unwrap()
    }

    fn sites() -> Vec<LampSite> {
        (0..5)
            .map(|k| LampSite {
                spot: e(1 + k),
                at: DVec3::new(k as f64 * 10.0, 0.0, 0.0),
                facing: DVec3::Z,
                post: true,
            })
            .collect()
    }

    fn walk(l: &Lamps, who: &mut [Lighter]) {
        for w in who.iter_mut() {
            if let Some(r) = l.of(w.who) {
                w.pos = r.place;
            }
        }
    }

    #[test]
    fn the_lamplighter_lights_them_one_by_one_at_dusk_and_puts_them_out_at_dawn() {
        let mut l = Lamps::default();
        l.sites(&sites(), 15.0);
        assert_eq!(l.burning(), 0, "dark by day");
        let mut who = vec![Lighter {
            who: e(50),
            pos: DVec3::new(-5.0, 0.0, 0.0),
            calm: true,
        }];
        let mut ev = Vec::new();
        l.tend(&who, 19.0, 0.0, &mut ev);
        assert!(l.rounds.is_empty(), "not before dusk");
        let mut now = 0.0;
        let mut order = Vec::new();
        for _ in 0..400 {
            now += 0.1;
            l.tend(&who, 20.1, now, &mut ev);
            walk(&l, &mut who);
            for lamp in &l.lamps {
                if lamp.lit && !order.contains(&lamp.spot) {
                    order.push(lamp.spot);
                }
            }
        }
        assert_eq!(l.burning(), 5, "all lit");
        assert_eq!(
            order,
            (1..6).map(e).collect::<Vec<_>>(),
            "nearest next, one by one"
        );
        assert!(l.rounds.is_empty(), "the round done");
        assert_eq!(ev.iter().filter(|x| x.kind == "light_lamp").count(), 5);
        assert_eq!(l.let_go(), vec![e(50)]);
        for _ in 0..400 {
            now += 0.1;
            l.tend(&who, 5.5, now, &mut ev);
            walk(&l, &mut who);
        }
        assert_eq!(l.burning(), 0, "out at dawn");
    }

    #[test]
    fn without_a_lamplighter_the_lamps_light_themselves() {
        let mut l = Lamps::default();
        l.sites(&sites(), 12.0);
        let mut ev = Vec::new();
        l.tend(&[], 20.0 + SELF_SPREAD_H, 0.0, &mut ev);
        assert_eq!(l.burning(), 5);
        l.tend(&[], 1.0, 1.0, &mut ev);
        assert_eq!(l.burning(), 5, "through the night");
        l.tend(&[], OUT_FROM_H + SELF_SPREAD_H, 2.0, &mut ev);
        assert_eq!(l.burning(), 0);
    }
}
