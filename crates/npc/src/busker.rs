//! Street players at the market: on a working day a puppeteer or a juggler takes its pitch in
//! the market, calls the passers-by, plays to the ring of onlookers that gathers, bows to their
//! clapping and passes the hat.
//!
//! * **Who and where.** A resident in the group `trade.busker` (given by [`crate::days::Resident::living`]
//!   to a role naming a busker, a juggler, a puppeteer, a tumbler or a minstrel). What it plays
//!   ([`Act`]) is its role's word ("puppeteer": puppets; "juggler": juggling), else its own lot.
//!   Its pitch is a spot the game marks `pitch` (a [`UseSpot`] of kind `Other("pitch")`, facing
//!   the way the player faces its crowd); with two players and two pitches each keeps its own.
//! * **When.** Working days, dry, at [`SETS_H`] (a second player [`APART_H`] later, so the two
//!   draw their crowds in turn), within [`LATE_H`] of the hour.
//! * **A set.** The player walks to the pitch, sets its hat down before it (trigger `lay_hat`)
//!   and calls the crowd ([`BarkLine::RollUp`], a shout). It plays
//!   [`PLAY_S`] (param `puppets` with the arms up inside the booth, or `juggle`), bows (trigger
//!   `bow`, [`BarkLine::ThankYeKindly`]) to the crowd's clapping (param `clap`,
//!   [`BarkLine::Bravo`]), and then those who give (about half the grown, a third of the
//!   children) come up one by one and drop a coin in the hat (trigger `toss_coin`, the coin in
//!   the hat [`COIN_AT_S`] in). Last it picks the hat up (trigger `lift_hat`) and goes back to
//!   its day.
//! * **The puppets.** A puppeteer plays from a striped booth this module draws at its pitch,
//!   standing from the first set of the day until [`LAST_H`]. Two glove puppets bob and
//!   scurry along its playboard, one ducking out of sight and popping up again and one
//!   thwacking the other, while the show is on; the onlookers shout ([`BarkLine::BehindYou`])
//!   and laugh (trigger `laugh`).
//! * **The juggling.** A juggler keeps three balls going in a cascade (drawn here, in the
//!   player's hands' reach, until the animation module draws its own from `juggle`); the
//!   crowd gasps ([`BarkLine::Ooh`], trigger `gasp`).
//! * **The crowd.** Whoever is at leisure within [`GATHER_M`] (children from further,
//!   [`CHILD_GATHER_M`]) and one in [`PASSERS_IN`] of those passing come while the call and the
//!   first part of the play last ([`JOIN_UNTIL`]): a half ring before the pitch, the children
//!   in front, at most [`CROWD_MOST`].
//!
//! Story events: `busk` (actor the player, item what it plays, as a set begins), `toss_coin`
//! (actor the giver, target the player) and `busked` (actor the player, item what it plays,
//! amount the coins in the hat, as it is picked up).
//!
//! As the market and fair players of old Europe: the glove-puppet booth with its playboard and
//! the children crowding in front, the juggler's cascade, the cry to roll up, and the hat
//! passed round when the show is done.
//!
//! [`UseSpot`]: engine_world::UseSpot

use engine_core::prelude::*;
use engine_render::{MeshRenderer, Shape, StandardMaterial};
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::bark::BarkLine;
use crate::days::{Activity, Around, Want};

/// The [`UseSpot`](engine_world::UseSpot) kind of a player's pitch (`SpotKind::Other`).
pub const PITCH_KIND: &str = "pitch";
/// The sets' hours (game hours) on a working day, each started within [`LATE_H`].
pub const SETS_H: [f64; 5] = [10.0, 11.5, 13.5, 15.0, 16.5];
pub const LATE_H: f64 = 0.5;
/// A second player's sets come this much later (game hours).
pub const APART_H: f64 = 0.7;
/// The booth stands from this before the first set until this hour.
pub const BOOTH_EARLY_H: f64 = 0.6;
pub const LAST_H: f64 = 18.0;
/// The player gives up getting to its pitch after this (s).
pub const GOING_MOST_S: f64 = 120.0;
/// At its place within this (flat m).
pub const THERE_M: f64 = 0.7;
/// Setting the hat down, calling the crowd, the play, the bow (s).
pub const SETUP_S: f64 = 3.0;
pub const CALL_S: f64 = 5.0;
pub const PLAY_S: f64 = 80.0;
pub const BOW_S: f64 = 5.0;
/// The hat goes round at most this long (s); picking it up takes this, the hat off the ground
/// this far in.
pub const HAT_MOST_S: f64 = 30.0;
pub const GATHER_S: f64 = 2.4;
pub const LIFT_AT_S: f64 = 0.9;
/// Grown folk this near come to watch, children from this far; at most this many.
pub const GATHER_M: f64 = 40.0;
pub const CHILD_GATHER_M: f64 = 70.0;
pub const CROWD_MOST: usize = 14;
/// One in this many of those passing by stops.
pub const PASSERS_IN: u64 = 2;
/// Newcomers join until this much of the play is over.
pub const JOIN_UNTIL: f64 = 0.7;
/// Someone in the crowd calls out about this often while it plays (s).
pub const REACT_S: f64 = 7.0;
/// In a hundred, the grown and the children who give.
pub const GIVE_IN_100: u64 = 55;
pub const CHILD_GIVE_IN_100: u64 = 35;
/// The givers come up this far apart (s), each [`TOSS_S`] at the hat, the coin in at
/// [`COIN_AT_S`]; a giver not at the hat in [`TOSS_GOING_S`] gives up.
pub const TOSS_EVERY_S: f64 = 1.3;
pub const TOSS_S: f64 = 1.4;
pub const COIN_AT_S: f64 = 0.6;
pub const TOSS_GOING_S: f64 = 20.0;
/// A giver stands this far beyond the hat (m).
pub const TOSS_STAND_M: f64 = 0.55;
/// The booth: its front this far before the pitch, its half width (m).
pub const BOOTH_FRONT_M: f64 = 0.5;
pub const BOOTH_HALF_M: f64 = 0.8;

fn mix(parts: impl std::hash::Hash) -> u64 {
    crate::errands::mix(parts)
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// What a player plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Act {
    Puppets,
    Juggling,
}

impl Act {
    pub fn name(self) -> &'static str {
        match self {
            Act::Puppets => "puppets",
            Act::Juggling => "juggling",
        }
    }

    /// What `role` names (else by the player's own lot, from `id`).
    pub fn of(role: &str, id: &str) -> Act {
        let r = role.to_lowercase();
        if r.contains("puppet") {
            Act::Puppets
        } else if r.contains("juggl") {
            Act::Juggling
        } else if mix((id, "act")).is_multiple_of(2) {
            Act::Puppets
        } else {
            Act::Juggling
        }
    }

    /// The crowd's rows (m from the ring's middle) and the bearings in a row (radians).
    fn rows(self) -> (&'static [f64], &'static [f32]) {
        match self {
            Act::Puppets => (&[2.2, 3.1, 4.0], &[0.0, -0.38, 0.38, -0.76, 0.76]),
            Act::Juggling => (&[2.4, 3.4], &[0.0, -0.5, 0.5, -1.0, 1.0, -1.45, 1.45]),
        }
    }
}

/// Does a role name a street player?
pub fn plays(role: &str) -> bool {
    let r = role.to_lowercase();
    ["busker", "juggl", "puppet", "tumbler", "minstrel"]
        .iter()
        .any(|w| r.contains(w))
}

/// A player as the market sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Player {
    pub who: Entity,
    pub pos: DVec3,
    pub id: String,
    pub act: Act,
    /// Free for it.
    pub calm: bool,
}

/// A resident who may stop to watch.
#[derive(Debug, Clone, PartialEq)]
pub struct Onlooker {
    pub who: Entity,
    pub pos: DVec3,
    pub id: String,
    pub calm: bool,
    pub at_leisure: bool,
    pub passing: bool,
    pub child: bool,
}

/// A pitch: where the player stands, the way it faces its crowd.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pitch {
    pub spot: Entity,
    pub at: DVec3,
    pub facing: DVec3,
}

/// How far a set has got.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stage {
    Going { since: f64 },
    Setup { since: f64 },
    Calling { since: f64 },
    Playing { since: f64 },
    Bow { since: f64 },
    Hat { since: f64 },
    Gather { since: f64 },
}

/// One standing round to watch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Watcher {
    pub who: Entity,
    pub slot: usize,
    pub child: bool,
}

/// A giver's way to the hat.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Toss {
    Waiting { from: f64 },
    Going { since: f64 },
    Giving { since: f64, coin: bool },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Giver {
    pub who: Entity,
    pub k: usize,
    pub toss: Toss,
}

/// A set under way.
#[derive(Debug, Clone, PartialEq)]
pub struct Show {
    pub player: Entity,
    pub act: Act,
    pub pitch: Pitch,
    pub stage: Stage,
    pub crowd: Vec<Watcher>,
    pub givers: Vec<Giver>,
    pub coins: u32,
    /// (day, set).
    pub set: (u64, usize),
    react_at: f64,
    /// When the crowd last laughed, gasped or clapped (all eyes on the show).
    stirred: f64,
    bowed: bool,
    /// Newcomers may still join.
    joining: bool,
    /// Drawn: the hat, its coins, the puppets or balls.
    hat: Vec<Entity>,
    coins_drawn: u32,
    props: Vec<Entity>,
}

impl Show {
    fn side(&self) -> DVec3 {
        let f = self.pitch.facing;
        DVec3::new(-f.z, 0.0, f.x)
    }

    /// The middle of the crowd's ring: the booth's front, or the juggler.
    pub fn ring_middle(&self) -> DVec3 {
        match self.act {
            Act::Puppets => self.pitch.at + self.pitch.facing * BOOTH_FRONT_M,
            Act::Juggling => self.pitch.at,
        }
    }

    /// Where watcher slot `k` stands.
    pub fn ring(&self, k: usize) -> DVec3 {
        let (rows, bearings) = self.act.rows();
        let row = (k / bearings.len()).min(rows.len() - 1);
        let a = bearings[k % bearings.len()] + if row % 2 == 1 { 0.19 } else { 0.0 };
        let f = self.pitch.facing;
        let (s, c) = (a.sin() as f64, a.cos() as f64);
        let d = DVec3::new(f.x * c - f.z * s, 0.0, f.x * s + f.z * c);
        self.ring_middle() + d * rows[row]
    }

    fn slots(&self) -> usize {
        let (rows, bearings) = self.act.rows();
        (rows.len() * bearings.len()).min(CROWD_MOST + bearings.len())
    }

    /// Where the player stands to play: inside its booth, well back from the playboard, or at
    /// its pitch.
    pub fn stand(&self) -> DVec3 {
        match self.act {
            Act::Puppets => self.pitch.at - self.pitch.facing * 0.1,
            Act::Juggling => self.pitch.at,
        }
    }

    /// Where the player makes for first: behind its booth (it goes in by the open back), or its
    /// pitch.
    pub fn approach(&self) -> DVec3 {
        match self.act {
            Act::Puppets => self.pitch.at - self.pitch.facing * 1.3,
            Act::Juggling => self.pitch.at,
        }
    }

    /// Where the hat lies.
    pub fn hat(&self) -> DVec3 {
        match self.act {
            Act::Puppets => {
                self.pitch.at + self.pitch.facing * (BOOTH_FRONT_M + 0.75) + self.side() * 0.95
            }
            Act::Juggling => self.pitch.at + self.pitch.facing * 1.0,
        }
    }

    /// Where the player stands to bow and see the hat go round: before its booth beside the
    /// hat, or its pitch.
    pub fn front(&self) -> DVec3 {
        match self.act {
            Act::Puppets => {
                self.pitch.at + self.pitch.facing * (BOOTH_FRONT_M + 0.25) + self.side() * 1.45
            }
            Act::Juggling => self.pitch.at,
        }
    }

    /// Where giver `k` stands at the hat.
    pub fn toss_stand(&self, k: usize) -> DVec3 {
        self.hat() + self.pitch.facing * TOSS_STAND_M + self.side() * ((k % 3) as f64 - 1.0) * 0.32
    }

    pub fn playing(&self) -> bool {
        matches!(self.stage, Stage::Playing { .. })
    }

    pub fn bowing(&self) -> bool {
        matches!(self.stage, Stage::Bow { .. })
    }

    /// The hat lies on the ground.
    fn hat_down(&self, now: f64) -> bool {
        match self.stage {
            Stage::Going { .. } => false,
            Stage::Gather { since } => now - since < LIFT_AT_S,
            _ => true,
        }
    }
}

/// A puppet booth standing at a pitch.
#[derive(Debug, Clone, PartialEq)]
pub struct Booth {
    pub spot: Entity,
    pub at: DVec3,
    pub facing: DVec3,
    parts: Option<Entity>,
    wanted: bool,
}

/// A moving piece of a show, moved off the fixed step by [`move_show_props`]: a glove puppet
/// on the booth's playboard or a juggler's ball.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct ShowProp {
    pub puppet: bool,
    pub k: u8,
}

/// A show as the market's strollers see it ([`crate::crowd`]): they gather on a looser ring
/// outside the townsfolk's while it draws, clap at the bow, and walk on when it is over.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Audience {
    pub middle: DVec3,
    pub facing: DVec3,
    /// The strollers' ring (m from the middle) and how far round it goes either way (radians).
    pub ring_m: f64,
    pub spread: f32,
    /// Calling or young in its play: newcomers stop.
    pub drawing: bool,
    pub bowing: bool,
    /// Which show (the same through a set).
    pub key: u64,
}

/// Strollers this near a show that draws (m) may stop, about this many in a hundred.
pub const STROLLER_M: f64 = 35.0;
pub const STROLLERS_IN_100: u64 = 70;

/// The market's players.
#[derive(Resource, Debug, Default, Clone)]
pub struct Busking {
    /// No playing (a test or a scene that needs the market still).
    pub quiet: bool,
    pub shows: Vec<Show>,
    pub booths: Vec<Booth>,
    /// Sets played: (player, day, set).
    pub played: Vec<(Entity, u64, usize)>,
    /// Coins taken by each player, all told.
    pub purses: Vec<(Entity, u32)>,
    /// Lines to bark, triggers to fire, for days to send.
    pub said: Vec<(Entity, DVec3, BarkLine)>,
    pub triggers: Vec<(Entity, &'static str)>,
    /// Purses cut while they watched ([`crate::cutpurse`]): at the hat they find it gone.
    pub robbed: Vec<Entity>,
    gone: Vec<Entity>,
    left: Vec<Entity>,
}

/// A crowd rapt in a show, as a cutpurse sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Rapt {
    /// Which show (the same through a set).
    pub key: u64,
    pub middle: DVec3,
    /// The way the show faces (out over its crowd).
    pub facing: DVec3,
    /// Those standing round, and whether each is a child.
    pub crowd: Vec<(Entity, bool)>,
    /// How long it has played (s).
    pub played_s: f64,
    /// All eyes on it this moment: a laugh, a gasp, the clapping at the bow.
    pub stirred: bool,
}

impl Busking {
    /// Is `who` playing, watching or giving?
    pub fn busy(&self, who: Entity) -> bool {
        self.shows.iter().any(|s| {
            s.player == who
                || s.crowd.iter().any(|w| w.who == who)
                || s.givers.iter().any(|g| g.who == who)
        })
    }

    /// The crowds rapt in a show (playing, or clapping at the bow).
    pub fn rapt(&self, now: f64) -> Vec<Rapt> {
        self.shows
            .iter()
            .filter_map(|s| {
                let played_s = match s.stage {
                    Stage::Playing { since } => now - since,
                    Stage::Bow { .. } => PLAY_S,
                    _ => return None,
                };
                Some(Rapt {
                    key: mix((s.player, s.set)),
                    middle: s.ring_middle(),
                    facing: s.pitch.facing,
                    crowd: s.crowd.iter().map(|w| (w.who, w.child)).collect(),
                    played_s,
                    stirred: now - s.stirred < 1.6 || now < s.stirred,
                })
            })
            .collect()
    }

    /// The shows strollers may stand round: from the call to the bow.
    pub fn audiences(&self) -> Vec<Audience> {
        self.shows
            .iter()
            .filter_map(|s| {
                let drawing = match s.stage {
                    Stage::Calling { .. } => true,
                    Stage::Playing { .. } => s.joining,
                    Stage::Bow { .. } => false,
                    _ => return None,
                };
                let (rows, bearings) = s.act.rows();
                let wide = bearings.iter().fold(0.0f32, |m, b| m.max(b.abs()));
                Some(Audience {
                    middle: s.ring_middle(),
                    facing: s.pitch.facing,
                    ring_m: rows[rows.len() - 1] + 1.1,
                    spread: wide + 0.3,
                    drawing,
                    bowing: s.bowing(),
                    key: mix((s.player, s.set)),
                })
            })
            .collect()
    }

    pub fn of(&self, who: Entity) -> Option<&Show> {
        self.shows.iter().find(|s| {
            s.player == who
                || s.crowd.iter().any(|w| w.who == who)
                || s.givers.iter().any(|g| g.who == who)
        })
    }

    /// The coins `who` has taken, all told.
    pub fn purse(&self, who: Entity) -> u32 {
        self.purses
            .iter()
            .find(|p| p.0 == who)
            .map(|p| p.1)
            .unwrap_or(0)
    }

    /// One step: sets begun, played and ended; the crowds; the booths wanted.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn tend(
        &mut self,
        players: &[Player],
        folk: &[Onlooker],
        pitches: &[Pitch],
        day: u64,
        hour: f64,
        working_day: bool,
        fair: bool,
        now: f64,
        events: &mut Vec<StoryEvent>,
    ) {
        self.said.clear();
        self.triggers.clear();
        // The players in a steady order, each with its pitch.
        let mut order: Vec<&Player> = players.iter().collect();
        order.sort_by(|a, b| a.id.cmp(&b.id));
        // The pitches in a steady order too (the spots come in whatever order the world keeps).
        let mut pitches = pitches.to_vec();
        pitches.sort_by_key(|p| p.spot.index_u32());
        let pitch_of = |b: usize| -> Option<Pitch> {
            if pitches.is_empty() {
                None
            } else {
                Some(pitches[b % pitches.len()])
            }
        };
        // The booths: up through the day where a puppeteer has its pitch.
        let day_on = working_day && !self.quiet;
        for b in &mut self.booths {
            b.wanted = false;
        }
        for (b, p) in order.iter().enumerate() {
            let Some(pitch) = pitch_of(b) else { break };
            if p.act != Act::Puppets {
                continue;
            }
            let first = SETS_H[0] + APART_H * (b % 2) as f64 - BOOTH_EARLY_H;
            let up = day_on && (first..LAST_H).contains(&hour);
            if let Some(bo) = self.booths.iter_mut().find(|bo| bo.spot == pitch.spot) {
                bo.wanted |= up;
                bo.at = pitch.at;
                bo.facing = pitch.facing;
            } else if up {
                self.booths.push(Booth {
                    spot: pitch.spot,
                    at: pitch.at,
                    facing: pitch.facing,
                    parts: None,
                    wanted: true,
                });
            }
        }
        // New sets.
        if day_on && fair {
            for (b, p) in order.iter().enumerate() {
                let Some(pitch) = pitch_of(b) else { break };
                if !p.calm
                    || self.busy(p.who)
                    || self.shows.iter().any(|s| s.pitch.spot == pitch.spot)
                {
                    continue;
                }
                let late = APART_H * (b % 2) as f64;
                let Some(k) = (0..SETS_H.len()).find(|&k| {
                    (SETS_H[k] + late..SETS_H[k] + late + LATE_H).contains(&hour)
                        && !self.played.contains(&(p.who, day, k))
                }) else {
                    continue;
                };
                self.played.push((p.who, day, k));
                self.played.retain(|x| x.1 + 1 >= day);
                let facing = pitch.facing.with_y(0.0).normalize_or(DVec3::Z);
                self.shows.push(Show {
                    player: p.who,
                    act: p.act,
                    pitch: Pitch { facing, ..pitch },
                    stage: Stage::Going { since: now },
                    crowd: Vec::new(),
                    givers: Vec::new(),
                    coins: 0,
                    set: (day, k),
                    react_at: 0.0,
                    stirred: f64::NEG_INFINITY,
                    bowed: false,
                    joining: false,
                    hat: Vec::new(),
                    coins_drawn: 0,
                    props: Vec::new(),
                });
            }
        }
        // The sets under way.
        let mut k = 0;
        while k < self.shows.len() {
            if self.step(k, players, folk, fair && day_on, now, events) {
                k += 1;
            } else {
                self.end(k);
            }
        }
    }

    /// One step of show `k`; false when it is over.
    fn step(
        &mut self,
        k: usize,
        players: &[Player],
        folk: &[Onlooker],
        fair: bool,
        now: f64,
        events: &mut Vec<StoryEvent>,
    ) -> bool {
        let taken: Vec<Entity> = self
            .shows
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != k)
            .flat_map(|(_, s)| {
                std::iter::once(s.player)
                    .chain(s.crowd.iter().map(|w| w.who))
                    .chain(s.givers.iter().map(|g| g.who))
            })
            .collect();
        let show = &mut self.shows[k];
        let Some(p) = players.iter().find(|p| p.who == show.player) else {
            return false;
        };
        if !fair || !p.calm {
            return false;
        }
        let ppos = p.pos;
        match show.stage {
            Stage::Going { since } => {
                if flat(ppos, show.approach()) < THERE_M {
                    show.stage = Stage::Setup { since: now };
                    self.triggers.push((show.player, "lay_hat"));
                } else if now - since > GOING_MOST_S {
                    return false;
                }
            }
            Stage::Setup { since } => {
                if now - since >= SETUP_S {
                    show.stage = Stage::Calling { since: now };
                    self.said.push((show.player, ppos, BarkLine::RollUp));
                }
            }
            Stage::Calling { since } => {
                if now - since >= CALL_S {
                    show.stage = Stage::Playing { since: now };
                    show.react_at = now + REACT_S * 0.6;
                    events.push(StoryEvent {
                        kind: "busk".into(),
                        actor: Some(show.player),
                        target: None,
                        item: show.act.name().into(),
                        place: String::new(),
                        amount: show.crowd.len() as f64,
                    });
                }
            }
            Stage::Playing { since } => {
                if now >= show.react_at && !show.crowd.is_empty() {
                    let n = (now / REACT_S) as u64;
                    let w = show.crowd
                        [(mix((show.set, n, "react")) % show.crowd.len() as u64) as usize];
                    let at = folk
                        .iter()
                        .find(|f| f.who == w.who)
                        .map(|f| f.pos)
                        .unwrap_or(show.ring(w.slot));
                    let (line, trig) = match show.act {
                        Act::Puppets => (BarkLine::BehindYou, "laugh"),
                        Act::Juggling => (BarkLine::Ooh, "gasp"),
                    };
                    self.said.push((w.who, at, line));
                    self.triggers.push((w.who, trig));
                    show.stirred = now;
                    let spread = 0.6 + 0.8 * (mix((show.set, n, "next")) % 100) as f64 / 100.0;
                    show.react_at = now + REACT_S * spread;
                }
                if now - since >= PLAY_S {
                    show.stage = Stage::Bow { since: now };
                    show.stirred = now + BOW_S;
                    self.said.push((show.player, ppos, BarkLine::ThankYeKindly));
                    if let Some(w) = show.crowd.first() {
                        let at = show.ring(w.slot);
                        self.said.push((w.who, at, BarkLine::Bravo));
                    }
                }
            }
            Stage::Bow { since } => {
                // Out before the booth to bow, then bow.
                let at_front = flat(ppos, show.front()) < THERE_M + 0.3;
                if at_front && !show.bowed {
                    self.triggers.push((show.player, "bow"));
                    show.bowed = true;
                }
                if now - since >= BOW_S {
                    show.stage = Stage::Hat { since: now };
                    // Who gives: about half the grown, a third of the children; the rest go.
                    let hat = show.hat();
                    let mut givers: Vec<Watcher> = show
                        .crowd
                        .iter()
                        .copied()
                        .filter(|w| {
                            let id = folk.iter().find(|f| f.who == w.who).map(|f| &f.id);
                            let lot = mix((id, show.set, "give")) % 100;
                            lot < if w.child {
                                CHILD_GIVE_IN_100
                            } else {
                                GIVE_IN_100
                            }
                        })
                        .collect();
                    givers.sort_by(|a, b| {
                        flat(show.ring(a.slot), hat).total_cmp(&flat(show.ring(b.slot), hat))
                    });
                    show.givers = givers
                        .iter()
                        .enumerate()
                        .map(|(j, w)| Giver {
                            who: w.who,
                            k: j,
                            toss: Toss::Waiting {
                                from: now + TOSS_EVERY_S * j as f64,
                            },
                        })
                        .collect();
                    let staying: Vec<Entity> = show.givers.iter().map(|g| g.who).collect();
                    let off: Vec<Entity> = show
                        .crowd
                        .iter()
                        .map(|w| w.who)
                        .filter(|w| !staying.contains(w))
                        .collect();
                    show.crowd.clear();
                    self.left.extend(off);
                }
            }
            Stage::Hat { since } => {
                let hat = show.hat();
                let player = show.player;
                let mut done = Vec::new();
                for g in &mut show.givers {
                    let pos = folk.iter().find(|f| f.who == g.who).map(|f| f.pos);
                    let Some(pos) = pos else {
                        done.push(g.who);
                        continue;
                    };
                    match g.toss {
                        Toss::Waiting { from } => {
                            if now >= from {
                                g.toss = Toss::Going { since: now };
                            }
                        }
                        Toss::Going { since } => {
                            let stand = hat
                                + show.pitch.facing * TOSS_STAND_M
                                + DVec3::new(-show.pitch.facing.z, 0.0, show.pitch.facing.x)
                                    * ((g.k % 3) as f64 - 1.0)
                                    * 0.32;
                            if flat(pos, stand) < 0.5 && self.robbed.contains(&g.who) {
                                // Reaching for the purse, and it is gone.
                                self.robbed.retain(|r| *r != g.who);
                                g.toss = Toss::Giving {
                                    since: now,
                                    coin: true,
                                };
                                self.triggers.push((g.who, "pat_purse"));
                                self.said.push((g.who, pos, BarkLine::PurseGone));
                                events.push(StoryEvent {
                                    kind: "purse_gone".into(),
                                    actor: Some(g.who),
                                    target: Some(player),
                                    item: show.act.name().into(),
                                    place: String::new(),
                                    amount: 0.0,
                                });
                            } else if flat(pos, stand) < 0.5 {
                                g.toss = Toss::Giving {
                                    since: now,
                                    coin: false,
                                };
                                self.triggers.push((g.who, "toss_coin"));
                            } else if now - since > TOSS_GOING_S {
                                done.push(g.who);
                            }
                        }
                        Toss::Giving { since, coin } => {
                            if !coin && now - since >= COIN_AT_S {
                                g.toss = Toss::Giving { since, coin: true };
                                show.coins += 1;
                                events.push(StoryEvent {
                                    kind: "toss_coin".into(),
                                    actor: Some(g.who),
                                    target: Some(player),
                                    item: show.act.name().into(),
                                    place: String::new(),
                                    amount: 1.0,
                                });
                                if show.coins == 1 {
                                    self.said.push((player, ppos, BarkLine::ThankYeKindly));
                                }
                            }
                            if now - since >= TOSS_S {
                                done.push(g.who);
                            }
                        }
                    }
                }
                show.givers.retain(|g| !done.contains(&g.who));
                self.left.extend(done);
                if show.givers.is_empty() || now - since >= HAT_MOST_S {
                    self.left.extend(show.givers.drain(..).map(|g| g.who));
                    show.stage = Stage::Gather { since: now };
                    self.triggers.push((show.player, "lift_hat"));
                }
            }
            Stage::Gather { since } => {
                if now - since >= GATHER_S {
                    events.push(StoryEvent {
                        kind: "busked".into(),
                        actor: Some(show.player),
                        target: None,
                        item: show.act.name().into(),
                        place: String::new(),
                        amount: show.coins as f64,
                    });
                    let (who, coins) = (show.player, show.coins);
                    match self.purses.iter_mut().find(|p| p.0 == who) {
                        Some(p) => p.1 += coins,
                        None => self.purses.push((who, coins)),
                    }
                    return false;
                }
            }
        }
        // The crowd: whoever hears the call and is free comes while the play is young.
        let joining = match show.stage {
            Stage::Calling { .. } => true,
            Stage::Playing { since } => now - since < PLAY_S * JOIN_UNTIL,
            _ => false,
        };
        show.joining = joining;
        if joining {
            let middle = show.ring_middle();
            let per = show.act.rows().1.len();
            let slots = show.slots();
            let mut come: Vec<&Onlooker> = folk
                .iter()
                .filter(|f| {
                    f.who != show.player
                        && f.calm
                        && !taken.contains(&f.who)
                        && !show.crowd.iter().any(|w| w.who == f.who)
                        && flat(f.pos, middle) <= if f.child { CHILD_GATHER_M } else { GATHER_M }
                        && (f.at_leisure
                            || f.passing && mix((&f.id, show.set, "busk")) % PASSERS_IN == 0)
                })
                .collect();
            come.sort_by(|a, b| flat(a.pos, middle).total_cmp(&flat(b.pos, middle)));
            for f in come {
                if show.crowd.len() >= CROWD_MOST {
                    break;
                }
                // The children in front; the grown behind them, in front only as a last
                // resort.
                let order: Vec<usize> = if f.child {
                    (0..slots).collect()
                } else {
                    (per..slots).chain(0..per.min(slots)).collect()
                };
                if let Some(slot) = order
                    .into_iter()
                    .find(|s| !show.crowd.iter().any(|w| w.slot == *s))
                {
                    show.crowd.push(Watcher {
                        who: f.who,
                        slot,
                        child: f.child,
                    });
                }
            }
        }
        // One called away (or gone) leaves the crowd.
        let gone: Vec<Entity> = show
            .crowd
            .iter()
            .filter(|w| folk.iter().find(|f| f.who == w.who).is_none_or(|f| !f.calm))
            .map(|w| w.who)
            .chain(
                show.givers
                    .iter()
                    .filter(|g| folk.iter().find(|f| f.who == g.who).is_none_or(|f| !f.calm))
                    .map(|g| g.who),
            )
            .collect();
        show.crowd.retain(|w| !gone.contains(&w.who));
        show.givers.retain(|g| !gone.contains(&g.who));
        self.left.extend(gone);
        true
    }

    fn end(&mut self, k: usize) {
        let s = self.shows.remove(k);
        self.gone.extend(s.hat);
        self.gone.extend(s.props);
        self.left.push(s.player);
        self.left.extend(s.crowd.iter().map(|w| w.who));
        self.left.extend(s.givers.iter().map(|g| g.who));
    }

    /// Those done with it, to go back to their day (their poses put away).
    pub(crate) fn let_go(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.left)
    }

    /// The booths, the hats and their coins, the puppets and the balls, shown as they are.
    pub(crate) fn show(&mut self, commands: &mut Commands, now: f64) {
        for e in self.gone.drain(..) {
            if let Ok(mut ec) = commands.get_entity(e) {
                ec.despawn();
            }
        }
        // Booths: up while wanted (and while a show plays at one), down after.
        let playing: Vec<Entity> = self.shows.iter().map(|s| s.pitch.spot).collect();
        self.booths.retain_mut(|b| {
            let keep = b.wanted || playing.contains(&b.spot);
            if !keep {
                if let Some(e) = b.parts.take()
                    && let Ok(mut ec) = commands.get_entity(e)
                {
                    ec.despawn();
                }
                return false;
            }
            if b.parts.is_none() {
                b.parts = Some(spawn_booth(commands, b.at, b.facing));
            }
            true
        });
        for s in &mut self.shows {
            // The hat, down from the setting up to the picking up.
            let down = s.hat_down(now);
            if down && s.hat.is_empty() {
                s.hat.push(spawn_hat(commands, s.hat(), s.pitch.facing));
                s.coins_drawn = 0;
            } else if !down && !s.hat.is_empty() {
                for e in s.hat.drain(..) {
                    if let Ok(mut ec) = commands.get_entity(e) {
                        ec.despawn();
                    }
                }
            }
            if let Some(&hat) = s.hat.first() {
                while s.coins_drawn < s.coins.min(40) {
                    let c = s.coins_drawn;
                    let u = mix((s.set, c, "coin"));
                    let a = (u % 628) as f32 / 100.0;
                    let r = 0.02 + (u / 1000 % 70) as f32 / 1000.0;
                    let coin = commands
                        .spawn((
                            Name::new("coin"),
                            Transform {
                                translation: DVec3::new(
                                    (a.cos() * r) as f64,
                                    0.108 + 0.004 * (c % 4) as f64,
                                    (a.sin() * r) as f64,
                                ),
                                rotation: Quat::from_rotation_x(0.12 * ((c % 3) as f32 - 1.0)),
                                ..Default::default()
                            },
                            MeshRenderer::new(
                                Shape::Cylinder {
                                    radius: 0.019,
                                    height: 0.005,
                                    segments: 10,
                                },
                                StandardMaterial::hex(0xd8ad44)
                                    .with_metallic(0.9)
                                    .with_roughness(0.3),
                            ),
                            ChildOf(hat),
                        ))
                        .id();
                    s.hat.push(coin);
                    s.coins_drawn += 1;
                }
            }
            // The puppets on the playboard, or the balls in the air, while it plays.
            if s.playing() && s.props.is_empty() {
                match s.act {
                    Act::Puppets => {
                        if let Some(root) = self
                            .booths
                            .iter()
                            .find(|b| b.spot == s.pitch.spot)
                            .and_then(|b| b.parts)
                        {
                            s.props = (0..2).map(|k| spawn_puppet(commands, root, k)).collect();
                        }
                    }
                    Act::Juggling => {
                        s.props = (0..3).map(|k| spawn_ball(commands, s.player, k)).collect();
                    }
                }
            } else if !s.playing() && !s.props.is_empty() {
                for e in s.props.drain(..) {
                    if let Ok(mut ec) = commands.get_entity(e) {
                        ec.despawn();
                    }
                }
            }
        }
    }
}

/// The booth, from its pitch facing its crowd: striped canvas round a playboard at head height,
/// a painted top and a pennant. Returns its root (the playboard's frame; local +Z toward the
/// crowd).
fn spawn_booth(commands: &mut Commands, at: DVec3, facing: DVec3) -> Entity {
    let f = facing.as_vec3().with_y(0.0).normalize_or(Vec3::Z);
    let root = commands
        .spawn((
            Name::new("puppet booth"),
            Transform {
                translation: at,
                rotation: Quat::from_rotation_arc(Vec3::Z, f),
                ..Default::default()
            },
        ))
        .id();
    let red = StandardMaterial::hex(0xa8342c).with_roughness(0.85);
    let cream = StandardMaterial::hex(0xe2d4b2).with_roughness(0.85);
    let wood = StandardMaterial::hex(0x5a3f26).with_roughness(0.8);
    let gold = StandardMaterial::hex(0xc89a38).with_roughness(0.5);
    let blue = StandardMaterial::hex(0x23365c).with_roughness(0.9);
    let mut part = |at: Vec3, size: [f32; 3], m: StandardMaterial| {
        commands.spawn((
            Transform::from_translation(at.as_dvec3()),
            MeshRenderer::new(Shape::Cuboid { size }, m),
            ChildOf(root),
        ));
    };
    let (w, front, back, low) = (BOOTH_HALF_M as f32, BOOTH_FRONT_M as f32, -0.5f32, 1.75f32);
    // The striped lower walls: front and sides.
    let n = 5;
    let sw = 2.0 * w / n as f32;
    for k in 0..n {
        let x = -w + sw * (k as f32 + 0.5);
        part(
            Vec3::new(x, low * 0.5, front),
            [sw, low, 0.04],
            if k % 2 == 0 { red } else { cream },
        );
    }
    let depth = front - back;
    let m = 3;
    let sd = depth / m as f32;
    for side in [-1.0f32, 1.0] {
        for k in 0..m {
            let z = back + sd * (k as f32 + 0.5);
            part(
                Vec3::new(side * w, low * 0.5, z),
                [0.04, low, sd],
                if k % 2 == 0 { cream } else { red },
            );
        }
        // The window's posts, and the walls up to the top.
        part(
            Vec3::new(side * (w - 0.1), 2.03, front),
            [0.2, 0.56, 0.05],
            red,
        );
        part(Vec3::new(side * w, 2.18, 0.0), [0.04, 0.86, depth], red);
    }
    // The playboard ledge, the painted top over the window, the backcloth, the roof.
    part(
        Vec3::new(0.0, low, front + 0.06),
        [2.0 * w + 0.1, 0.06, 0.2],
        wood,
    );
    part(Vec3::new(0.0, 2.45, front), [2.0 * w, 0.3, 0.05], gold);
    part(
        Vec3::new(0.0, 2.02, 0.12),
        [2.0 * w - 0.08, 0.56, 0.03],
        blue,
    );
    part(
        Vec3::new(0.0, 2.64, 0.0),
        [2.0 * w + 0.16, 0.08, depth + 0.16],
        red,
    );
    // Corner posts and a pennant.
    for (x, z) in [(-w, front), (w, front), (-w, back), (w, back)] {
        part(Vec3::new(x, 1.3, z), [0.06, 2.6, 0.06], wood);
    }
    part(Vec3::new(0.0, 2.95, 0.0), [0.025, 0.55, 0.025], wood);
    part(Vec3::new(0.16, 3.1, 0.0), [0.3, 0.18, 0.01], gold);
    root
}

/// An upturned hat on the ground, its crown down. Returns the hat (the coins are its children).
fn spawn_hat(commands: &mut Commands, at: DVec3, facing: DVec3) -> Entity {
    let felt = StandardMaterial::hex(0x3b2c22).with_roughness(0.95);
    let hat = commands
        .spawn((
            Name::new("busker's hat"),
            Transform {
                translation: at,
                rotation: Quat::from_rotation_arc(Vec3::Z, facing.as_vec3()),
                ..Default::default()
            },
        ))
        .id();
    for (y, r, h, m) in [
        (0.05, 0.11, 0.1, felt),
        (0.1, 0.18, 0.012, felt),
        (
            0.104,
            0.096,
            0.006,
            StandardMaterial::hex(0x1c1510).with_roughness(1.0),
        ),
    ] {
        commands.spawn((
            Transform::from_translation(DVec3::Y * y),
            MeshRenderer::new(
                Shape::Cylinder {
                    radius: r,
                    height: h,
                    segments: 16,
                },
                m,
            ),
            ChildOf(hat),
        ));
    }
    hat
}

/// Glove puppet `k` on the booth `root`'s playboard: a robe, a head, a hat, two hands.
fn spawn_puppet(commands: &mut Commands, root: Entity, k: u8) -> Entity {
    let skin = StandardMaterial::hex(0xe2b48a).with_roughness(0.6);
    let (robe, cap) = if k == 0 {
        (0xb0302a, 0xd8b030)
    } else {
        (0x2f5f9a, 0xece4d4)
    };
    let p = commands
        .spawn((
            Name::new("glove puppet"),
            ShowProp { puppet: true, k },
            puppet_place(k, 0.0),
            MeshRenderer::new(
                Shape::Cone {
                    radius: 0.11,
                    height: 0.3,
                    segments: 10,
                },
                StandardMaterial::hex(robe).with_roughness(0.8),
            ),
            ChildOf(root),
        ))
        .id();
    let mut bit = |at: Vec3, shape: Shape, m: StandardMaterial, scale: Vec3| {
        commands.spawn((
            Transform {
                translation: at.as_dvec3(),
                scale,
                ..Default::default()
            },
            MeshRenderer::new(shape, m),
            ChildOf(p),
        ));
    };
    let sphere = |r: f32| Shape::Sphere {
        radius: r,
        segments: 10,
    };
    bit(Vec3::new(0.0, 0.21, 0.0), sphere(0.085), skin, Vec3::ONE);
    bit(
        Vec3::new(0.0, 0.2, 0.08),
        sphere(0.025),
        StandardMaterial::hex(0xc0503a),
        Vec3::ONE,
    );
    for x in [-0.12f32, 0.12] {
        bit(Vec3::new(x, 0.08, 0.03), sphere(0.035), skin, Vec3::ONE);
    }
    if k == 0 {
        bit(
            Vec3::new(0.0, 0.33, 0.0),
            Shape::Cone {
                radius: 0.07,
                height: 0.17,
                segments: 10,
            },
            StandardMaterial::hex(cap).with_roughness(0.7),
            Vec3::ONE,
        );
    } else {
        bit(
            Vec3::new(0.0, 0.26, -0.01),
            sphere(0.092),
            StandardMaterial::hex(cap).with_roughness(0.8),
            Vec3::new(1.05, 0.6, 1.05),
        );
    }
    p
}

/// A juggler's ball, a child of the juggler's body.
fn spawn_ball(commands: &mut Commands, player: Entity, k: u8) -> Entity {
    let colour = [0xc8402e, 0xe0b830, 0x3a7ac0][k as usize % 3];
    commands
        .spawn((
            Name::new("juggling ball"),
            ShowProp { puppet: false, k },
            ball_place(k, 0.0),
            MeshRenderer::new(
                Shape::Sphere {
                    radius: 0.04,
                    segments: 10,
                },
                StandardMaterial::hex(colour).with_roughness(0.55),
            ),
            ChildOf(player),
        ))
        .id()
}

/// Where glove puppet `k` is at time `t` (s), in the booth's frame: scurrying along the
/// playboard, bobbing as it talks; the first now and then thwacking the second, the second
/// now and then ducking out of sight and popping up again.
pub fn puppet_place(k: u8, t: f64) -> Transform {
    let kf = k as f64;
    let sign = if k == 0 { -1.0 } else { 1.0 };
    let mut x = sign * 0.27 + 0.17 * (0.7 * t + kf * 2.1).sin();
    let mut y = 1.86 + 0.045 * (3.3 * t + kf).sin().abs();
    let mut lean = 0.12 * (1.9 * t + kf).sin();
    let mut turn = -sign * 0.5;
    if k == 0 {
        // The thwack: a lunge at the other every 5 s.
        let u = t.rem_euclid(5.0);
        if u < 0.7 {
            let s = (u / 0.7 * std::f64::consts::PI).sin();
            x += 0.18 * s;
            lean -= 0.55 * s;
            turn = 0.9;
        }
    } else {
        // Down out of sight, and up again, every 9 s.
        let u = t.rem_euclid(9.0);
        if (6.0..7.6).contains(&u) {
            let s = ((u - 6.0) / 1.6 * std::f64::consts::PI).sin();
            y -= 0.5 * s.min(0.8) / 0.8;
        }
    }
    Transform {
        translation: DVec3::new(x, y, BOOTH_FRONT_M - 0.08),
        rotation: Quat::from_rotation_y(turn as f32) * Quat::from_rotation_z(lean as f32),
        ..Default::default()
    }
}

/// Where juggling ball `k` of three is at time `t` (s), in the juggler's frame (forward -Z): a
/// three-ball cascade, each ball thrown from the inside of one hand to the outside of the
/// other, caught and carried under to the inside again.
pub fn ball_place(k: u8, t: f64) -> Transform {
    const BEAT_S: f64 = 0.23;
    let u = (t / BEAT_S + 2.0 * k as f64).rem_euclid(6.0);
    // Right to left in the first half, left to right in the second.
    let (half, v) = if u < 3.0 { (1.0, u) } else { (-1.0, u - 3.0) };
    let (hand_y, fwd) = (1.08, -0.32);
    let (x, y) = if v < 2.0 {
        let s = v / 2.0;
        let x0 = half * 0.1;
        let x1 = -half * 0.24;
        (x0 + (x1 - x0) * s, hand_y + 0.62 * 4.0 * s * (1.0 - s))
    } else {
        let s = v - 2.0;
        let x0 = -half * 0.24;
        let x1 = -half * 0.1;
        (
            x0 + (x1 - x0) * s,
            hand_y - 0.07 * (s * std::f64::consts::PI).sin(),
        )
    };
    Transform::from_translation(DVec3::new(x, y, fwd))
}

/// The show's moving pieces moved (off the fixed step: they are for the eye only).
pub(crate) fn move_show_props(time: Res<Time>, mut props: Query<(&ShowProp, &mut Transform)>) {
    let t = time.elapsed_secs_f64();
    for (p, mut tr) in &mut props {
        *tr = if p.puppet {
            puppet_place(p.k, t)
        } else {
            ball_place(p.k, t)
        };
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

/// Off with the players' and the crowd's poses.
pub(crate) fn calm(anim: Option<&mut AnimationParams>) {
    poses(
        anim,
        &[("puppets", false), ("juggle", false), ("clap", false)],
    );
}

/// The player at its pitch, playing; the crowd round it; the givers to the hat.
pub(crate) fn busker_want(
    b: &Busking,
    a: &Around,
    anim: Option<&mut AnimationParams>,
) -> Option<Want> {
    let s = b.of(a.me)?;
    let look_at = match s.act {
        Act::Puppets => s.ring_middle() + DVec3::Y * 1.95,
        Act::Juggling => s.pitch.at + DVec3::Y * 1.6,
    };
    if s.player == a.me {
        poses(
            anim,
            &[
                ("puppets", s.act == Act::Puppets && s.playing()),
                ("juggle", s.act == Act::Juggling && s.playing()),
                ("clap", false),
            ],
        );
        let (at, look) = match s.stage {
            Stage::Bow { .. } | Stage::Hat { .. } => {
                (s.front(), s.ring(s.act.rows().1.len()) + DVec3::Y * 1.5)
            }
            Stage::Gather { .. } => (s.hat() - s.pitch.facing * 0.5, s.hat()),
            Stage::Going { .. } => (s.approach(), s.pitch.at + s.pitch.facing * 4.0),
            _ => (
                s.stand(),
                s.pitch.at + s.pitch.facing * 4.0 + DVec3::Y * 1.5,
            ),
        };
        return Some(Want {
            activity: Activity::Busk,
            at: Some(at),
            facing: Some(s.pitch.facing.as_vec3()),
            look: Some(look),
            ..Default::default()
        });
    }
    if let Some(g) = s.givers.iter().find(|g| g.who == a.me) {
        poses(anim, &[("clap", false)]);
        let at = match g.toss {
            Toss::Waiting { .. } => a.pos,
            _ => s.toss_stand(g.k),
        };
        return Some(Want {
            activity: Activity::Onlook,
            at: Some(at),
            facing: Some((-s.pitch.facing).as_vec3()),
            look: Some(s.hat()),
            ..Default::default()
        });
    }
    let w = s.crowd.iter().find(|w| w.who == a.me)?;
    poses(anim, &[("clap", s.bowing())]);
    let at = s.ring(w.slot);
    let face =
        DVec3::new(s.ring_middle().x - at.x, 0.0, s.ring_middle().z - at.z).normalize_or_zero();
    Some(Want {
        activity: Activity::Onlook,
        at: Some(at),
        facing: Some(face.as_vec3()),
        look: Some(look_at),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(n: u32) -> Entity {
        Entity::from_raw_u32(n).unwrap()
    }

    fn folk(n: u32) -> Vec<Onlooker> {
        (0..n)
            .map(|k| Onlooker {
                who: e(100 + k),
                pos: DVec3::new(k as f64 - 5.0, 0.0, 12.0),
                id: format!("npc.{k}"),
                calm: true,
                at_leisure: true,
                passing: false,
                child: k % 4 == 0,
            })
            .collect()
    }

    /// Everyone walks straight to where they want to be.
    fn walk(b: &Busking, players: &mut [Player], folk: &mut [Onlooker]) {
        for s in &b.shows {
            for p in players.iter_mut().filter(|p| p.who == s.player) {
                p.pos = match s.stage {
                    Stage::Bow { .. } | Stage::Hat { .. } => s.front(),
                    Stage::Gather { .. } => s.hat() - s.pitch.facing * 0.5,
                    Stage::Going { .. } => s.approach(),
                    _ => s.stand(),
                };
            }
            for f in folk.iter_mut() {
                if let Some(w) = s.crowd.iter().find(|w| w.who == f.who) {
                    f.pos = s.ring(w.slot);
                }
                if let Some(g) = s.givers.iter().find(|g| g.who == f.who)
                    && !matches!(g.toss, Toss::Waiting { .. })
                {
                    f.pos = s.toss_stand(g.k);
                }
            }
        }
    }

    #[test]
    fn a_set_draws_a_crowd_children_in_front_then_the_hat_goes_round() {
        let mut b = Busking::default();
        let pitch = Pitch {
            spot: e(1),
            at: DVec3::ZERO,
            facing: DVec3::Z,
        };
        let mut players = vec![Player {
            who: e(10),
            pos: DVec3::new(-8.0, 0.0, 0.0),
            id: "npc.puppeteer".into(),
            act: Act::Puppets,
            calm: true,
        }];
        let mut crowd = folk(12);
        let mut ev = Vec::new();
        b.tend(&players, &crowd, &[pitch], 0, 9.0, true, true, 0.0, &mut ev);
        assert!(b.shows.is_empty(), "not before its hour");
        assert!(b.booths.is_empty(), "the booth not up yet");
        b.tend(&players, &crowd, &[pitch], 0, 9.6, true, true, 0.0, &mut ev);
        assert_eq!(b.booths.len(), 1, "the booth up before the first set");
        let mut now = 0.0;
        let mut most = 0;
        let mut front_children = true;
        while now < 300.0 {
            now += 0.1;
            b.tend(
                &players,
                &crowd,
                &[pitch],
                0,
                10.1,
                true,
                true,
                now,
                &mut ev,
            );
            walk(&b, &mut players, &mut crowd);
            if let Some(s) = b.shows.first() {
                most = most.max(s.crowd.len());
                for w in &s.crowd {
                    let row = w.slot / s.act.rows().1.len();
                    if w.child && row != 0 {
                        front_children = false;
                    }
                }
            }
            if b.shows.is_empty() && now > 10.0 {
                break;
            }
        }
        assert!(b.shows.is_empty(), "the set over");
        assert_eq!(most, 12, "all twelve came to watch");
        assert!(front_children, "the children at the front");
        let coins = ev.iter().filter(|x| x.kind == "toss_coin").count();
        assert!(coins >= 3, "some gave: {coins}");
        let busked = ev.iter().find(|x| x.kind == "busked").unwrap();
        assert_eq!(busked.amount as usize, coins);
        assert_eq!(b.purse(e(10)), coins as u32);
        assert!(ev.iter().any(|x| x.kind == "busk" && x.item == "puppets"));
        let mut left = b.let_go();
        left.sort();
        left.dedup();
        assert_eq!(left.len(), 13, "everyone back to their day");
        // Not twice in a set's hour; the next set later; the booth down in the evening.
        b.tend(
            &players,
            &crowd,
            &[pitch],
            0,
            10.3,
            true,
            true,
            now,
            &mut ev,
        );
        assert!(b.shows.is_empty());
        b.tend(
            &players,
            &crowd,
            &[pitch],
            0,
            11.6,
            true,
            true,
            now,
            &mut ev,
        );
        assert_eq!(b.shows.len(), 1);
        b.tend(
            &players,
            &crowd,
            &[pitch],
            0,
            11.7,
            true,
            false,
            now,
            &mut ev,
        );
        assert!(b.shows.is_empty(), "rain ends it");
        b.tend(
            &players,
            &crowd,
            &[pitch],
            0,
            18.5,
            true,
            true,
            now,
            &mut ev,
        );
        assert!(b.booths.iter().all(|b| !b.wanted), "the booth packed away");
    }

    #[test]
    fn two_players_keep_their_own_pitches_one_booth_and_take_turns() {
        let mut b = Busking::default();
        let pitches = [
            Pitch {
                spot: e(1),
                at: DVec3::new(-5.0, 0.0, 0.0),
                facing: DVec3::X,
            },
            Pitch {
                spot: e(2),
                at: DVec3::new(5.0, 0.0, 0.0),
                facing: -DVec3::X,
            },
        ];
        let players = vec![
            Player {
                who: e(10),
                pos: DVec3::ZERO,
                id: "npc.a".into(),
                act: Act::Puppets,
                calm: true,
            },
            Player {
                who: e(11),
                pos: DVec3::ZERO,
                id: "npc.b".into(),
                act: Act::Juggling,
                calm: true,
            },
        ];
        let mut ev = Vec::new();
        for k in 0..50 {
            b.tend(
                &players,
                &[],
                &pitches,
                0,
                10.05,
                true,
                true,
                k as f64 * 0.1,
                &mut ev,
            );
        }
        assert_eq!(b.booths.len(), 1, "one booth, the puppeteer's");
        assert_eq!(b.booths[0].spot, e(1));
        assert_eq!(b.shows.len(), 1, "the juggler's turn comes later");
        assert_eq!(b.shows[0].player, e(10));
        b.shows.clear();
        b.tend(&players, &[], &pitches, 0, 10.75, true, true, 6.0, &mut ev);
        assert_eq!(b.shows.len(), 1);
        assert_eq!(b.shows[0].player, e(11));
        assert_eq!(b.shows[0].pitch.spot, e(2));
    }

    #[test]
    fn the_juggling_balls_cross_in_a_cascade() {
        // Each ball goes from one hand to the other and back; at any time one is high.
        for k in 0..3 {
            let xs: Vec<f64> = (0..60)
                .map(|i| ball_place(k, i as f64 * 0.023).translation.x)
                .collect();
            assert!(xs.iter().any(|x| *x > 0.15) && xs.iter().any(|x| *x < -0.15));
        }
        for i in 0..50 {
            let t = i as f64 * 0.05;
            let top = (0..3)
                .map(|k| ball_place(k, t).translation.y)
                .fold(0.0, f64::max);
            assert!(top > 1.3, "a ball in the air at {t}");
        }
    }
}
