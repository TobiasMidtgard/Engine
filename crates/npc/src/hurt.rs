//! The hurt are helped home. A villager knocked flat in a fight, or hurt enough to sink down
//! where it stands, lies or sits there and calls for help; its own folk come running (others
//! who see it come too), see to it, get it on its feet and walk it home with its arm over
//! their shoulders, and it keeps to its bed a while.
//!
//! * **Hurt.** Blows at a resident ([`DamageEvent`]s, bleeding aside) add up, against a body
//!   of [`BODY_HP`]: one blow of [`FLAT_BLOW`] or [`FLAT_AT`] in all knocks it flat on its back
//!   (`knocked_down`: the punch's knockout, held); [`HURT_AT`] in all sits it down slumped
//!   where it is, a hand under the ribs (`slumped`). The loser of a brawl at the inn
//!   ([`crate::tavern`]) is knocked flat already and stays down. The game can hurt someone
//!   itself: a `hurt` story event (target the hurt one, amount how badly, 0..1: half or more
//!   knocks them flat). Blows a while apart ([`MEND_S`]) don't add up.
//! * **Calling.** Down, it groans for help now and then ([`CALL_S`], "Help... someone...").
//! * **Help.** Its own household within [`KIN_M`] come running; anyone grown and able who
//!   sees it within [`SEE_M`] comes over. Only once the street is calm: nobody comes while
//!   they are caught up in a hue and cry, a fire, a fright. Nobody in [`ALONE_S`]: it gets
//!   up alone and limps home.
//! * **Seen to.** One knocked flat: the helper kneels at its right and gives it water,
//!   raising its head ([`Aid::Water`]: `give_drink` with `drink_given_downed`), or binds the
//!   thigh of the leg it will limp on ([`Aid::Bind`]: `bind_leg` with `leg_bound_downed`), or
//!   with no room at its right kneels by its chest ([`TEND_S`], `kneel`); "Easy now, I've got
//!   you". Then it comes round and gets up (`get_up_back`) and the
//!   helper takes it at its right side. One sitting slumped: the helper stands at its right
//!   side and gets it up with its arm over the shoulders (triggers `help_up` and `helped_up`;
//!   the animation module's support clips).
//! * **Home.** The two walk to its door at [`SUPPORT_MPS`], the helper's arm round its waist
//!   (`supporting`), the hurt one leaning on it and limping (`supported`, `lame_l` or
//!   `lame_r`), held at the helper's left ([`SUPPORTED_AT`]). At the door the helper lets go
//!   ("In you go. Rest now.") and goes back to its day, and the hurt one goes in to bed.
//! * **Laid up.** It keeps to its bed [`ABED_H`] game hours (asleep or lying, not at work),
//!   then is up and about again.
//!
//! * **Never a child.** A blow at a child ([`crate::play::child`]), or the game's `hurt` of one,
//!   never knocks it down nor sits it down slumped: it cries out ([`BarkLine::Cry`]), cowers a
//!   moment and runs home, frightened, and its household and those about are frightened by
//!   the blow and go for it ([`crate::danger`]'s children first). Story word `child_struck`
//!   (actor the child, target who struck it).
//!
//! Story words: `fell_hurt` (actor the hurt, target who struck them, item `flat` or
//! `slumped`), `tended` (actor the helper, target the hurt), `helped_home` (actor the helper,
//! target the hurt), `laid_up` (actor the hurt, amount hours) and `mended` (actor the hurt).
//!
//! Medieval care of the sick and hurt was at home, by the household and the neighbours, with
//! the hospital a last resort for the poor and the stranger (Carole Rawcliffe, *Medicine and
//! Society in Later Medieval England*, 1995); the parish expected neighbours to look to one
//! another, as the hue and cry expected them to turn out (the Statute of Winchester, 1285).
//! In the games: the townsfolk of Red Dead Redemption 2 and Kingdom Come: Deliverance help a
//! friend up off the floor after a fist fight; here they walk them home too.

use bevy_ecs::prelude::*;
use engine_core::math::{DVec2, DVec3, Quat, Vec3};
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::bark::BarkLine;
use crate::days::{Activity, Around, Want};

/// What a body takes before it is hurt, for summing blows (a fighter's health is about this).
pub const BODY_HP: f64 = 100.0;
/// Blows this much in all sit one down slumped.
pub const HURT_AT: f64 = 25.0;
/// One blow this big, or this much in all, knocks one flat.
pub const FLAT_BLOW: f64 = 35.0;
pub const FLAT_AT: f64 = 55.0;
/// Blows further apart than this (s) don't add up.
pub const MEND_S: f64 = 300.0;
/// Between one call for help and the next (s).
pub const CALL_S: [f64; 2] = [7.0, 13.0];
/// Its household hear its calls within this (m).
pub const KIN_M: f64 = 60.0;
/// Others see it within this (m).
pub const SEE_M: f64 = 22.0;
/// How often it looks for a helper (s).
pub const LOOK_S: f64 = 0.5;
/// Nobody comes in this long (s): it gets up alone.
pub const ALONE_S: f64 = 90.0;
/// A helper gives up getting there after this (s).
pub const GOING_MOST_S: f64 = 60.0;
/// At its place by the hurt one within this (m).
pub const THERE_M: f64 = 0.45;
/// Kneeling by one knocked flat this long before it comes round (s).
pub const TEND_S: f64 = 6.0;
/// Getting up off its back (the animation's `get_up_back`, with a breath after), s.
pub const GET_UP_S: f64 = 2.8;
/// Helped up from sitting (the animation's `help_up`), s.
pub const HELP_UP_S: f64 = 2.8;
/// The two walk together at this (m/s).
pub const SUPPORT_MPS: f32 = 0.6;
/// The hurt one is drawn in to the helper's side over this as they set off (s).
pub const SETTLE_S: f64 = 1.5;
/// The helper lets go at the door within this (m).
pub const DOOR_M: f64 = 1.3;
/// Led this long without getting home (s): let go where they are.
pub const LED_MOST_S: f64 = 300.0;
/// One with no door to go to is walked this long (s), to somewhere quieter.
pub const NO_DOOR_S: f64 = 15.0;
/// Limping home alone this long at most (s).
pub const LIMP_MOST_S: f64 = 300.0;
/// Game hours abed.
pub const ABED_H: f64 = 12.0;
/// One flat on its back: its chest this far behind where it will stand (m; its hips lie
/// 0.75 m behind, the animation's `GET_UP_BACK_HIPS`).
pub const CHEST_M: f64 = 1.05;
/// The kneeling helper this far to the side of the chest (m: `kneel` presses its hands
/// 0.42 m ahead).
pub const KNEEL_M: f64 = 0.47;
/// Where the helper stands in the hurt one's frame to get it up (m, +X right, −Z ahead: the
/// animation's `HELPER_AT`), and where the hurt one is held in the helper's as they walk
/// (`SUPPORTED_AT`).
pub const HELPER_AT: DVec3 = DVec3::new(0.44, 0.0, -0.06);
pub const SUPPORTED_AT: DVec3 = DVec3::new(-0.44, 0.0, 0.06);
/// First aid where it fell (the animation's `give_drink` / `drink_given_downed` and
/// `bind_leg` / `leg_bound_downed`): the helper kneels at its right, by the head to give it
/// water or by the thigh to bind it (m, its frame: the animation's `WATERER_AT_DOWNED`,
/// `BINDER_AT_DOWNED`), turned a quarter left of the way it faces, so facing it.
pub const WATERER_AT: DVec3 = DVec3::new(0.56, 0.0, 1.35);
pub const BINDER_AT: DVec3 = DVec3::new(0.5, 0.0, 0.49);
/// How long the water and the binding take (the clips', s), with a breath after.
pub const DRINK_S: f64 = 6.8 + 0.4;
pub const BIND_S: f64 = 7.6 + 0.4;

fn mix(parts: impl std::hash::Hash) -> u64 {
    crate::errands::mix(parts)
}

fn between(h: u64, [lo, hi]: [f64; 2]) -> f64 {
    lo + (hi - lo) * (h % 10_000) as f64 / 10_000.0
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// Yaw (radians about +Y, 0 faces −Z) of a flat facing.
pub fn yaw_of(f: Vec3) -> f32 {
    (-f.x).atan2(-f.z)
}

/// The point `local` (+X right, −Z ahead) of a frame at `at` facing `yaw`.
pub fn in_frame(at: DVec3, yaw: f32, local: DVec3) -> DVec3 {
    at + Quat::from_rotation_y(yaw).as_dquat() * local
}

/// The way one knocked flat at `at` faces as it goes down: as it faced, unless that would lay
/// it across something (a counter, a wall, a ledge): then turned as little as lays it in the
/// clear, its body behind it ([`CHEST_M`]) and its head beyond.
pub fn fall_yaw(at: DVec3, yaw: f32, clear: &mut dyn FnMut(DVec3) -> bool) -> f32 {
    let quarter = std::f32::consts::FRAC_PI_4;
    for k in [0, 1, -1, 2, -2, 3, -3, 4] {
        let y = yaw + quarter * k as f32;
        let back = Quat::from_rotation_y(y).as_dquat() * DVec3::Z;
        if [0.5, 1.0, 1.7].iter().all(|d| clear(at + back * *d)) {
            return y;
        }
    }
    yaw
}

/// How it was hurt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// Knocked flat on its back.
    Flat,
    /// Sitting slumped where it was.
    Slumped,
}

impl How {
    fn name(self) -> &'static str {
        match self {
            How::Flat => "flat",
            How::Slumped => "slumped",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Stage {
    /// Down and calling.
    Down { since: f64 },
    /// A helper on its way.
    Coming {
        helper: Entity,
        since: f64,
        run: bool,
    },
    /// The helper kneeling by one knocked flat.
    Tending { helper: Entity, since: f64 },
    /// Getting up, helped or alone.
    Rising { helper: Option<Entity>, since: f64 },
    /// Walked home leaning on the helper.
    Led { helper: Entity, since: f64 },
    /// Limping home alone.
    Limping { since: f64 },
}

/// How the helper sees to one knocked flat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Aid {
    /// Kneels by its chest a while (no room at its right).
    #[default]
    Kneel,
    /// Raises its head and gives it water.
    Water,
    /// Binds its right thigh (the leg it limps on).
    Bind,
}

/// One hurt and down (or on its way home).
#[derive(Debug, Clone, PartialEq)]
pub struct Case {
    pub who: Entity,
    pub how: How,
    /// Where it lies or sits, and the way it faces (and will face, up).
    pub at: DVec3,
    pub yaw: f32,
    id: String,
    house: String,
    stage: Stage,
    /// Its door: outside its home.
    door: Option<DVec3>,
    /// The leg it limps on (0 left, 1 right).
    lame: usize,
    /// The side its helper kneels on (+1 its right).
    side: f64,
    /// How the helper sees to it.
    pub aid: Aid,
    next_call: f64,
    calls: u64,
    /// Those who set out to help and gave up.
    tried: Vec<Entity>,
}

impl Case {
    /// Its helper, if one is with it or on the way.
    pub fn helper(&self) -> Option<Entity> {
        match self.stage {
            Stage::Coming { helper, .. }
            | Stage::Tending { helper, .. }
            | Stage::Led { helper, .. } => Some(helper),
            Stage::Rising { helper, .. } => helper,
            _ => None,
        }
    }

    /// Lying or sitting where it fell, nobody with it yet.
    pub fn down(&self) -> bool {
        matches!(self.stage, Stage::Down { .. } | Stage::Coming { .. })
    }

    /// Being walked home.
    pub fn led(&self) -> bool {
        matches!(self.stage, Stage::Led { .. })
    }

    /// A helper kneeling by it.
    pub fn tended(&self) -> bool {
        matches!(self.stage, Stage::Tending { .. })
    }

    /// Limping home alone.
    pub fn limping(&self) -> bool {
        matches!(self.stage, Stage::Limping { .. })
    }

    fn facing(&self) -> DVec3 {
        Quat::from_rotation_y(self.yaw).as_dquat() * DVec3::NEG_Z
    }

    /// Where the helper kneels by one knocked flat, and the way it faces.
    fn kneel(&self) -> (DVec3, Vec3) {
        let aid_at = match self.aid {
            Aid::Water => Some(WATERER_AT),
            Aid::Bind => Some(BINDER_AT),
            Aid::Kneel => None,
        };
        if let Some(local) = aid_at {
            let turned = self.yaw + std::f32::consts::FRAC_PI_2;
            let f = Quat::from_rotation_y(turned) * Vec3::NEG_Z;
            return (in_frame(self.at, self.yaw, local), f);
        }
        let f = self.facing();
        let right = DVec3::new(-f.z, 0.0, f.x);
        let chest = self.at - f * CHEST_M;
        (
            chest + right * self.side * KNEEL_M,
            (-right * self.side).as_vec3(),
        )
    }

    /// Where the helper stands to get it up: at its right side, facing its way.
    fn beside(&self) -> DVec3 {
        in_frame(self.at, self.yaw, HELPER_AT)
    }

    /// Where its helper goes now, and the way it faces there.
    fn goal(&self) -> (DVec3, Vec3) {
        if self.how == How::Flat
            && matches!(self.stage, Stage::Coming { .. } | Stage::Tending { .. })
        {
            self.kneel()
        } else {
            (self.beside(), self.facing().as_vec3())
        }
    }

    /// The params it shows: knocked flat, slumped, leaning on the helper, limping.
    fn shows(&self) -> [(&'static str, f32); 4] {
        let on = |b: bool| if b { 1.0 } else { 0.0 };
        let lying = matches!(
            self.stage,
            Stage::Down { .. } | Stage::Coming { .. } | Stage::Tending { .. }
        );
        let leaning = match self.stage {
            Stage::Led { .. } => true,
            Stage::Rising {
                helper: Some(_), ..
            } => self.how == How::Slumped,
            _ => false,
        };
        let limp = matches!(
            self.stage,
            Stage::Led { .. } | Stage::Limping { .. } | Stage::Rising { .. }
        );
        [
            ("knocked_down", on(self.how == How::Flat && lying)),
            ("slumped", on(self.how == How::Slumped && lying)),
            ("supported", on(leaning)),
            (if self.lame == 0 { "lame_l" } else { "lame_r" }, on(limp)),
        ]
    }

    /// The params its helper shows: kneeling by it, holding it up.
    fn helper_shows(&self) -> [(&'static str, f32); 2] {
        let holding = match self.stage {
            Stage::Led { .. } => true,
            Stage::Rising {
                helper: Some(_), ..
            } => self.how == How::Slumped,
            _ => false,
        };
        [
            (
                "kneel",
                if self.tended() && self.aid == Aid::Kneel {
                    1.0
                } else {
                    0.0
                },
            ),
            ("supporting", if holding { 1.0 } else { 0.0 }),
        ]
    }
}

/// A resident as the hurt see it this step.
#[derive(Debug, Clone, PartialEq)]
pub struct Folk {
    pub who: Entity,
    pub pos: DVec3,
    pub facing: Vec3,
    pub id: String,
    /// Its household ("household.miller", else its home).
    pub house: String,
    pub child: bool,
    /// Old or infirm: doesn't carry anyone.
    pub frail: bool,
    /// Not caught up in anything (a fire, a hue, a fright, an errand).
    pub calm: bool,
    pub asleep: bool,
    /// Far from every focus (its day runs on the clock).
    pub resting: bool,
    /// Held still by the game or a spell ([`crate::minds::Sleepers`]: put to sleep, fainted
    /// in the game's own care): not taken up as hurt, nor a helper.
    pub held: bool,
}

/// Where the mover holds someone this step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Held {
    pub at: DVec3,
    pub yaw: Option<f32>,
    pub blend: f32,
    pub walk: bool,
}

/// The hurt, their helpers and who is laid up.
#[derive(Resource, Debug, Default)]
pub struct Hurt {
    /// Nobody is hurt (tests and films that want blows without it).
    pub quiet: bool,
    /// Blows this step: (who, how much, from whom).
    pub(crate) blows: Vec<(Entity, f64, Option<Entity>)>,
    /// The game's `hurt` this step: (who, how badly 0..1).
    pub(crate) heard: Vec<(Entity, f64)>,
    /// Brawl losers left lying this step ([`crate::tavern`]).
    pub(crate) knocked: Vec<Entity>,
    /// Died this step.
    pub(crate) died: Vec<Entity>,
    /// Children struck at this step (never hurt: they run home): (who, from whom).
    pub(crate) struck: Vec<(Entity, Option<Entity>)>,
    cases: Vec<Case>,
    /// Blows so far: (who, in all, the biggest, the last when).
    taken: Vec<(Entity, f64, f64, f64)>,
    /// Laid up: (who, until the game hour).
    abed: Vec<(Entity, f64)>,
    /// Who it set params on last step, and who it lets go of: (who, until).
    shown: Vec<Entity>,
    released: Vec<(Entity, f64)>,
    next_look: f64,
    /// Lines this step: (speaker, at, line).
    pub(crate) said: Vec<(Entity, DVec3, BarkLine)>,
    /// Animation triggers this step: (who, trigger).
    pub(crate) triggers: Vec<(Entity, &'static str)>,
}

impl Hurt {
    /// Those hurt now.
    pub fn cases(&self) -> &[Case] {
        &self.cases
    }

    /// `who`'s hurt, if it is.
    pub fn case_of(&self, who: Entity) -> Option<&Case> {
        self.cases.iter().find(|c| c.who == who)
    }

    /// Helping someone hurt (on the way, kneeling, walking them home).
    pub fn helping(&self, who: Entity) -> Option<&Case> {
        self.cases.iter().find(|c| c.helper() == Some(who))
    }

    /// Laid up abed.
    pub fn abed(&self, who: Entity) -> bool {
        self.abed.iter().any(|a| a.0 == who)
    }

    /// Hurt, helping, or laid up.
    pub fn busy(&self, who: Entity) -> bool {
        self.case_of(who).is_some() || self.helping(who).is_some() || self.abed(who)
    }

    /// Kept down by its hurt (so the inn doesn't stand it up).
    pub fn keeps_down(&self, who: Entity) -> bool {
        self.case_of(who)
            .is_some_and(|c| c.how == How::Flat && c.shows()[0].1 > 0.5)
    }

    /// Walking at the hurt's pace: a helper walking someone home, or one limping.
    pub fn slow(&self, who: Entity) -> bool {
        self.cases
            .iter()
            .any(|c| (c.led() && c.helper() == Some(who)) || (c.limping() && c.who == who))
    }

    fn start(
        &mut self,
        me: &Folk,
        how: How,
        now: f64,
        hours: f64,
        clear: &mut dyn FnMut(DVec3) -> bool,
    ) -> bool {
        if self.busy(me.who) {
            return false;
        }
        self.taken.retain(|t| t.0 != me.who);
        if me.resting {
            // Nobody is looking: home and abed at once.
            self.abed.push((me.who, hours + ABED_H));
            return true;
        }
        let h = mix((&me.id, "hurt"));
        let yaw = match how {
            How::Flat => fall_yaw(me.pos, yaw_of(me.facing), clear),
            How::Slumped => yaw_of(me.facing),
        };
        self.cases.push(Case {
            who: me.who,
            how,
            at: me.pos,
            yaw,
            id: me.id.clone(),
            house: me.house.clone(),
            stage: Stage::Down { since: now },
            door: None,
            lame: (h % 2) as usize,
            side: 1.0,
            aid: Aid::Kneel,
            next_call: now + between(h / 3, [2.0, 4.0]),
            calls: 0,
            tried: Vec::new(),
        });
        true
    }

    /// The step. `doors` holds the door of each one hurt (outside its home); `sees` says
    /// whether one sees a point.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn tend(
        &mut self,
        folk: &[Folk],
        doors: &[(Entity, Option<DVec3>)],
        sees: &dyn Fn(&Folk, DVec3) -> bool,
        clear: &mut dyn FnMut(DVec3) -> bool,
        now: f64,
        hours: f64,
        events: &mut Vec<StoryEvent>,
    ) {
        self.said.clear();
        self.triggers.clear();
        let blows = std::mem::take(&mut self.blows);
        let heard = std::mem::take(&mut self.heard);
        let knocked = std::mem::take(&mut self.knocked);
        let died = std::mem::take(&mut self.died);
        if self.quiet {
            self.cases.clear();
            self.abed.clear();
            self.taken.clear();
            self.release(now);
            return;
        }
        let of = |who: Entity| folk.iter().find(|f| f.who == who);
        // The dead are past help.
        self.cases.retain(|c| !died.contains(&c.who));
        self.abed.retain(|a| !died.contains(&a.0));
        self.taken.retain(|t| !died.contains(&t.0));
        self.shown.retain(|e| !died.contains(e));
        self.released.retain(|r| !died.contains(&r.0));
        // Blows add up.
        self.taken.retain(|t| now - t.3 <= MEND_S);
        let mut new: Vec<(Entity, How, Option<Entity>)> = Vec::new();
        // A child is never hurt: it cries out and runs home.
        let mut strike = |who: Entity, by: Option<Entity>, events: &mut Vec<StoryEvent>| {
            if !of(who).is_some_and(|f| f.child) {
                return false;
            }
            if !self.struck.iter().any(|s| s.0 == who) {
                self.struck.push((who, by));
                events.push(StoryEvent {
                    kind: "child_struck".into(),
                    actor: Some(who),
                    target: by,
                    ..Default::default()
                });
            }
            true
        };
        let blows: Vec<_> = blows
            .into_iter()
            .filter(|&(who, _, by)| !strike(who, by, events))
            .collect();
        let heard: Vec<_> = heard
            .into_iter()
            .filter(|&(who, _)| !strike(who, None, events))
            .collect();
        let knocked: Vec<_> = knocked
            .into_iter()
            .filter(|&who| !strike(who, None, events))
            .collect();
        for (who, amount, by) in blows {
            if self.busy(who) || of(who).is_none() {
                continue;
            }
            let t = match self.taken.iter_mut().find(|t| t.0 == who) {
                Some(t) => t,
                None => {
                    self.taken.push((who, 0.0, 0.0, now));
                    self.taken.last_mut().unwrap()
                }
            };
            t.1 += amount;
            t.2 = t.2.max(amount);
            t.3 = now;
            let how = if t.2 >= FLAT_BLOW || t.1 >= FLAT_AT {
                Some(How::Flat)
            } else if t.1 >= HURT_AT {
                Some(How::Slumped)
            } else {
                None
            };
            if let Some(how) = how
                && !new.iter().any(|n| n.0 == who)
            {
                new.push((who, how, by));
            }
        }
        for (who, badly) in heard {
            let how = if badly >= 0.5 {
                How::Flat
            } else {
                How::Slumped
            };
            new.push((who, how, None));
        }
        for who in knocked {
            new.push((who, How::Flat, None));
        }
        for (who, how, by) in new {
            let Some(me) = of(who).filter(|f| !f.held) else {
                continue;
            };
            if self.start(me, how, now, hours, clear) {
                events.push(StoryEvent {
                    kind: "fell_hurt".into(),
                    actor: Some(who),
                    target: by,
                    item: how.name().into(),
                    place: String::new(),
                    amount: 0.0,
                });
            }
        }
        let look = now >= self.next_look;
        if look {
            self.next_look = now + LOOK_S;
        }
        let mut done: Vec<(usize, bool)> = Vec::new();
        for k in 0..self.cases.len() {
            let Some(me) = of(self.cases[k].who) else {
                // Gone (unloaded, taken by a mind).
                done.push((k, false));
                continue;
            };
            if me.resting {
                done.push((k, true));
                continue;
            }
            if let Some(d) = doors.iter().find(|d| d.0 == me.who) {
                self.cases[k].door = d.1;
            }
            let helper = self.cases[k].helper().and_then(of);
            let helper_ok = helper.is_some_and(|h| h.calm && !h.resting && !h.held);
            // Down, it calls till someone is by it.
            if self.cases[k].down() && now >= self.cases[k].next_call {
                let c = &mut self.cases[k];
                c.calls += 1;
                c.next_call = now + between(mix((&c.id, c.calls, "call")), CALL_S);
                self.said.push((c.who, c.at, BarkLine::HelpMe));
            }
            let c = &self.cases[k];
            match c.stage {
                Stage::Down { since } => {
                    let c = &self.cases[k];
                    if now - since >= ALONE_S {
                        self.cases[k].stage = Stage::Rising {
                            helper: None,
                            since: now,
                        };
                        continue;
                    }
                    if !look {
                        continue;
                    }
                    let mark = c.at + DVec3::Y * 0.4;
                    let able = |f: &&Folk| {
                        f.who != c.who
                            && f.calm
                            && !f.held
                            && !f.child
                            && !f.frail
                            && !f.asleep
                            && !f.resting
                            && !c.tried.contains(&f.who)
                            && !self.busy(f.who)
                    };
                    let kin = |f: &Folk| !c.house.is_empty() && f.house == c.house;
                    let near =
                        |a: &&Folk, b: &&Folk| flat(a.pos, c.at).total_cmp(&flat(b.pos, c.at));
                    let found = folk
                        .iter()
                        .filter(able)
                        .filter(|f| kin(f) && flat(f.pos, c.at) <= KIN_M)
                        .min_by(near)
                        .map(|f| (f, true))
                        .or_else(|| {
                            folk.iter()
                                .filter(able)
                                .filter(|f| flat(f.pos, c.at) <= SEE_M && sees(f, mark))
                                .min_by(near)
                                .map(|f| (f, false))
                        });
                    if let Some((f, kin)) = found {
                        // Kneels on the side it comes from.
                        let fwd = c.facing();
                        let right = DVec3::new(-fwd.z, 0.0, fwd.x);
                        let near_side = if (f.pos - c.at).dot(right) >= 0.0 {
                            1.0
                        } else {
                            -1.0
                        };
                        // (The side it comes from, unless there is no room to kneel there.)
                        let chest = c.at - fwd * CHEST_M;
                        let side = if clear(chest + right * near_side * KNEEL_M) {
                            near_side
                        } else if clear(chest - right * near_side * KNEEL_M) {
                            -near_side
                        } else {
                            near_side
                        };
                        // First aid at its right where there is room for it: the thigh it
                        // limps on bound, else water.
                        let mut aid_room = |local: DVec3| {
                            clear(in_frame(c.at, c.yaw, local))
                                && clear(in_frame(c.at, c.yaw, local + DVec3::X * 0.4))
                        };
                        let aid = if c.how != How::Flat {
                            Aid::Kneel
                        } else if c.lame == 1 && aid_room(BINDER_AT) {
                            Aid::Bind
                        } else if aid_room(WATERER_AT) {
                            Aid::Water
                        } else {
                            Aid::Kneel
                        };
                        let (who, fpos) = (f.who, f.pos);
                        let c = &mut self.cases[k];
                        c.side = side;
                        c.aid = aid;
                        c.stage = Stage::Coming {
                            helper: who,
                            since: now,
                            run: kin || flat(fpos, c.at) > 8.0,
                        };
                    }
                }
                Stage::Coming {
                    helper: h, since, ..
                } => {
                    let Some(hf) = helper.filter(|_| helper_ok) else {
                        let c = &mut self.cases[k];
                        c.tried.push(h);
                        c.stage = Stage::Down { since: now };
                        continue;
                    };
                    if now - since > GOING_MOST_S {
                        let c = &mut self.cases[k];
                        c.tried.push(h);
                        c.stage = Stage::Down { since: now };
                        continue;
                    }
                    let (goal, _) = c.goal();
                    if flat(hf.pos, goal) < THERE_M {
                        events.push(StoryEvent {
                            kind: "tended".into(),
                            actor: Some(h),
                            target: Some(c.who),
                            item: c.how.name().into(),
                            place: String::new(),
                            amount: 0.0,
                        });
                        match c.how {
                            How::Flat => {
                                self.said.push((h, hf.pos, BarkLine::EasyNow));
                                match c.aid {
                                    Aid::Water => {
                                        self.triggers.push((h, "give_drink"));
                                        self.triggers.push((c.who, "drink_given_downed"));
                                    }
                                    Aid::Bind => {
                                        self.triggers.push((h, "bind_leg"));
                                        self.triggers.push((c.who, "leg_bound_downed"));
                                    }
                                    Aid::Kneel => {}
                                }
                                self.cases[k].stage = Stage::Tending {
                                    helper: h,
                                    since: now,
                                };
                            }
                            How::Slumped => {
                                self.said.push((h, hf.pos, BarkLine::LeanOnMe));
                                self.triggers.push((h, "help_up"));
                                self.triggers.push((c.who, "helped_up"));
                                self.cases[k].stage = Stage::Rising {
                                    helper: Some(h),
                                    since: now,
                                };
                            }
                        }
                    }
                }
                Stage::Tending { helper: h, since } => {
                    if !helper_ok {
                        self.cases[k].stage = Stage::Down { since: now };
                        continue;
                    }
                    let secs = match c.aid {
                        Aid::Water => DRINK_S,
                        Aid::Bind => BIND_S,
                        Aid::Kneel => TEND_S,
                    };
                    if now - since >= secs {
                        if let Some(hf) = helper {
                            self.said.push((h, hf.pos, BarkLine::LeanOnMe));
                        }
                        self.cases[k].stage = Stage::Rising {
                            helper: Some(h),
                            since: now,
                        };
                    }
                }
                Stage::Rising { helper: h, since } => {
                    let secs = match c.how {
                        How::Flat => GET_UP_S,
                        How::Slumped => HELP_UP_S,
                    };
                    match h {
                        Some(h) if !helper_ok => {
                            // Left on its feet: home alone.
                            let _ = h;
                            self.cases[k].stage = Stage::Limping { since: now };
                        }
                        Some(h) => {
                            // Up, and (knocked flat) the helper at its side.
                            let beside = helper.is_some_and(|hf| flat(hf.pos, c.beside()) < 0.6);
                            let ready = now - since >= secs
                                && (c.how == How::Slumped || beside || now - since > secs + 4.0);
                            if ready {
                                self.cases[k].stage = Stage::Led {
                                    helper: h,
                                    since: now,
                                };
                            }
                        }
                        None => {
                            if now - since >= secs {
                                self.cases[k].stage = Stage::Limping { since: now };
                            }
                        }
                    }
                }
                Stage::Led { helper: h, since } => {
                    let Some(hf) = helper.filter(|_| helper_ok) else {
                        self.cases[k].stage = Stage::Limping { since: now };
                        continue;
                    };
                    let home = match c.door {
                        Some(d) => flat(hf.pos, d) < DOOR_M,
                        None => now - since > NO_DOOR_S,
                    };
                    if home || now - since > LED_MOST_S {
                        self.said.push((h, hf.pos, BarkLine::RestNow));
                        events.push(StoryEvent {
                            kind: "helped_home".into(),
                            actor: Some(h),
                            target: Some(c.who),
                            item: c.how.name().into(),
                            place: String::new(),
                            amount: 0.0,
                        });
                        done.push((k, true));
                    }
                }
                Stage::Limping { since } => {
                    let home = c.door.is_none_or(|d| flat(me.pos, d) < DOOR_M);
                    if home || now - since > LIMP_MOST_S {
                        done.push((k, true));
                    }
                }
            }
        }
        for (k, abed) in done.into_iter().rev() {
            let c = self.cases.remove(k);
            if abed {
                self.abed.push((c.who, hours + ABED_H));
                events.push(StoryEvent {
                    kind: "laid_up".into(),
                    actor: Some(c.who),
                    target: None,
                    item: c.how.name().into(),
                    place: String::new(),
                    amount: ABED_H,
                });
            }
        }
        // Up and about again.
        let mut i = 0;
        while i < self.abed.len() {
            if hours >= self.abed[i].1 {
                let (who, _) = self.abed.remove(i);
                events.push(StoryEvent {
                    kind: "mended".into(),
                    actor: Some(who),
                    ..Default::default()
                });
                continue;
            }
            i += 1;
        }
        self.release(now);
    }

    /// What the hurt and their helpers want this step.
    pub(crate) fn want(&self, a: &Around) -> Option<Want> {
        if let Some(c) = self.case_of(a.me) {
            let at = match c.stage {
                Stage::Limping { .. } => c.door,
                _ => None,
            };
            return Some(Want {
                activity: Activity::Hurt,
                at,
                ..Default::default()
            });
        }
        let c = self.helping(a.me)?;
        let (at, facing, run) = match c.stage {
            Stage::Coming { run, .. } => {
                let (at, f) = c.goal();
                (at, Some(f), run)
            }
            Stage::Led { .. } => (c.door.unwrap_or(a.pos), None, false),
            _ => {
                let (at, f) = c.goal();
                (at, Some(f), false)
            }
        };
        Some(Want {
            activity: Activity::Tend,
            at: Some(at),
            facing,
            look: (!c.led()).then_some(c.at + DVec3::Y * 0.5),
            run,
            ..Default::default()
        })
    }

    /// Where the mover holds the hurt (where it lies, sits, gets up; beside its helper on
    /// the way home) and the helper (kneeling, getting it up). `pose` is where someone is and
    /// the way it faces.
    pub(crate) fn hold(
        &self,
        me: Entity,
        now: f64,
        pose: &dyn Fn(Entity) -> Option<(DVec3, Vec3)>,
    ) -> Option<Held> {
        if let Some(c) = self.case_of(me) {
            return match c.stage {
                Stage::Limping { .. } => None,
                Stage::Led { helper, since } => {
                    let (at, f) = pose(helper)?;
                    let yaw = yaw_of(f);
                    Some(Held {
                        at: in_frame(at, yaw, SUPPORTED_AT),
                        yaw: Some(yaw),
                        // Drawn in to its side over the first moments, then kept there.
                        blend: if now - since < SETTLE_S { 0.05 } else { 1.0 },
                        walk: true,
                    })
                }
                _ => Some(Held {
                    at: c.at,
                    yaw: Some(c.yaw),
                    blend: 1.0,
                    walk: false,
                }),
            };
        }
        let c = self.helping(me)?;
        let hold = match c.stage {
            Stage::Tending { .. } => true,
            Stage::Rising { .. } => c.how == How::Slumped,
            _ => false,
        };
        if !hold {
            return None;
        }
        let (at, f) = c.goal();
        Some(Held {
            at,
            yaw: Some(yaw_of(f)),
            blend: 0.25,
            walk: false,
        })
    }

    /// The params `me` shows this step, if it is hurt, helping, or was a moment ago.
    /// Compared before set.
    pub(crate) fn pose(&self, me: Entity, now: f64, an: &mut AnimationParams) {
        let mut set = |name: &str, v: f32| {
            if an.get(name) != v {
                an.set(name, v);
            }
        };
        if let Some(c) = self.case_of(me) {
            for (name, v) in c.shows() {
                set(name, v);
            }
        } else if let Some(c) = self.helping(me) {
            for (name, v) in c.helper_shows() {
                set(name, v);
            }
        } else if self.released.iter().any(|r| r.0 == me && now < r.1) {
            for name in PARAMS {
                set(name, 0.0);
            }
        }
    }

    /// Those hurt or helping now; those who were and are not have their params let go.
    fn release(&mut self, now: f64) {
        let mut on: Vec<Entity> = Vec::new();
        for c in &self.cases {
            on.push(c.who);
            on.extend(c.helper());
        }
        for e in std::mem::take(&mut self.shown) {
            if !on.contains(&e) {
                self.released.push((e, now + RELEASE_S));
            }
        }
        self.released.retain(|r| now < r.1 && !on.contains(&r.0));
        self.shown = on;
    }
}

/// The params this module sets.
const PARAMS: [&str; 7] = [
    "knocked_down",
    "slumped",
    "supported",
    "lame_l",
    "lame_r",
    "kneel",
    "supporting",
];

/// Params of one no longer hurt or helping are set back for this long (s), so a body its
/// day skips a step still gets them.
const RELEASE_S: f64 = 1.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_knocked_flat_against_a_wall_falls_away_from_it() {
        // A wall along z = 1 behind one at the origin facing −Z (its back to the wall).
        let mut clear = |q: DVec3| q.z < 1.0;
        let yaw = fall_yaw(DVec3::ZERO, yaw_of(Vec3::NEG_Z), &mut clear);
        let back = Quat::from_rotation_y(yaw).as_dquat() * DVec3::Z;
        assert!(back.z < 0.01, "lies into the wall: {back:?}");
        // In the clear it falls as it faced.
        let mut open = |_: DVec3| true;
        assert_eq!(fall_yaw(DVec3::ZERO, 0.3, &mut open), 0.3);
    }

    #[test]
    fn frames_and_yaws_agree() {
        let f = Vec3::new(1.0, 0.0, 0.0);
        let yaw = yaw_of(f);
        let ahead = in_frame(DVec3::ZERO, yaw, DVec3::NEG_Z);
        assert!(ahead.distance(DVec3::X) < 1e-6, "{ahead:?}");
        // Its right, facing +X, is +Z.
        let right = in_frame(DVec3::ZERO, yaw, DVec3::X);
        assert!(right.distance(DVec3::Z) < 1e-6, "{right:?}");
        // Held at the helper's left, the helper is at the hurt one's right.
        let helper = in_frame(DVec3::ZERO, yaw, HELPER_AT);
        let back = in_frame(helper, yaw, SUPPORTED_AT);
        assert!(back.length() < 1e-6, "{back:?}");
    }
}
