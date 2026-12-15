//! Each kind of bird's own ways near people and water (by [`crate::wildlife::Animal::breed`]):
//! how far off it sees a walker and takes flight, whether it sits tight, where it goes once
//! flushed, and what it does on and by the water.
//!
//! Flight-initiation distances follow the field figures for a person walking up in the open,
//! roughly (Blumstein 2006, Anim. Behav. 71; Livezey et al. 2016, J. Fish Wildl. Manag. 7,
//! a database of them): a heron goes at about 40–60 m, a mallard on open water at about
//! 20–25 m, gulls at 15–20 m, rooks and ravens at 20–30 m, starlings and finches at 5–10 m. A red grouse sits tight in the heather and bursts up only
//! a few meters off, with its "go-back, go-back", then whirrs away low and glides down a
//! couple of hundred meters on. A flushed heron does not circle home as a flock does: it
//! croaks, flaps off low and slow along the water and stands again somewhere else. Mallards
//! go straight up off the water, circle and come back down onto it; on the water they paddle
//! about, keep away from the bank someone walks along, and upend to feed.
//!
//! Through the day: rooks, gulls and starlings sleep together at a roost (a wood, a reed bed,
//! the open water) and fly out from it to feed and back to it at dusk, in the last light, and
//! out again at first light. Rooks gather first in a field short of the roost and go in
//! together late; starlings wheel over the roost before dropping into it. On these flights
//! gulls and ducks keep to a V or a slanting line, each bird about a wingspan out and back from
//! the one ahead (Portugal et al. 2014, Nature 505, on ibises: each sits in the upwash off the
//! wingtip of the bird in front, about 45 degrees back), and rooks straggle in a loose stream.
//! Other animals heed birds' alarms: a heron's croak or a flock going up in a fright makes deer,
//! hares and sheep nearby lift their heads and look (Magrath et al. 2015, Biol. Rev. 90, on
//! eavesdropping on other kinds' alarm calls).
//!
//! Scavengers come down to the dead: ravens, crows, gulls, eagles and vultures spot a carcass
//! from far off, and spot each other circling over one (vultures find carrion mostly by
//! watching other vultures go down); they circle it a while, land a few meters off and hop in
//! to feed, hopping back now and then, and wait round the edge while a wolf is at it (ravens
//! keep company with wolves and are at their kills within minutes: Stahler et al. 2002, Anim.
//! Behav. 64). Rooks, crows, ravens and gulls mob a fox, a wolf or an eagle near their flock:
//! up together, wheeling and diving at it, calling, until it is gone; an eagle mobbed moves on.

use engine_core::prelude::*;

/// A bird looks up from feeding (head up, still) at this much danger, before it flies at 1.
pub const ALERT_DANGER: f32 = 0.45;
/// A wading bird stands in water no deeper than this (m); a swimming one sits on water at
/// least this deep.
pub const WADE_DEPTH_M: f32 = 0.45;
pub const SWIM_DEPTH_M: f32 = 0.25;

/// How a kind of bird behaves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ways {
    /// How far it sees someone (m), and how far off it takes flight from a walker (m).
    pub sight: f32,
    pub flight: f32,
    /// Sits tight: it crouches as someone comes near and bursts up only this close (m).
    pub sits_tight: Option<f32>,
    /// Flushed, it flies off this far (m: least, plus up to) and settles there, rather than
    /// circling home.
    pub flies_off: Option<(f32, f32)>,
    /// Its height on the wing (m) and its top speed (m/s).
    pub cruise: f32,
    pub speed: f32,
    /// Wades the shallows: stands still for long spells, steps slowly, strikes at fish.
    pub wader: bool,
    /// Swims: sits on open water, paddles, upends to feed.
    pub swimmer: bool,
    /// What it calls as it goes up ([`engine_world::AnimalCall::call`]).
    pub alarm: Option<&'static str>,
    /// Sleeps at a communal roost ([`Roost`]), flying there at dusk and out at dawn.
    pub roosts: bool,
    /// Gathers short of the roost first, and goes in late (rooks).
    pub stages: bool,
    /// How a flock keeps together on a long flight.
    pub formation: Formation,
    /// Comes down to carrion.
    pub scavenges: bool,
    /// Mobs foxes, wolves and eagles near its flock.
    pub mobs: bool,
}

/// How a flock keeps together flying somewhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Formation {
    /// A loose flock, wheeling together (starlings).
    #[default]
    Flock,
    /// A loose straggling stream, one behind another (rooks).
    Stream,
    /// A V, or a slanting line when it is short (gulls, ducks, geese).
    Vee,
}

impl Default for Ways {
    /// A small flocking bird (a starling).
    fn default() -> Self {
        Self {
            sight: 30.0,
            flight: 8.0,
            sits_tight: None,
            flies_off: None,
            cruise: 12.0,
            speed: 11.0,
            wader: false,
            swimmer: false,
            alarm: None,
            roosts: true,
            stages: false,
            formation: Formation::Flock,
            scavenges: false,
            mobs: false,
        }
    }
}

/// The ways of the bird of this breed (`None`: a small flocking bird).
pub fn ways(breed: Option<&str>) -> Ways {
    let d = Ways::default();
    match breed.unwrap_or("") {
        "heron" => Ways {
            roosts: false,
            sight: 110.0,
            flight: 48.0,
            flies_off: Some((90.0, 90.0)),
            cruise: 6.0,
            speed: 8.0,
            wader: true,
            alarm: Some("croak"),
            ..d
        },
        "mallard" => Ways {
            sight: 60.0,
            flight: 22.0,
            swimmer: true,
            alarm: Some("quack"),
            roosts: false,
            formation: Formation::Vee,
            ..d
        },
        "gull" => Ways {
            sight: 50.0,
            flight: 17.0,
            cruise: 14.0,
            alarm: Some("kek"),
            formation: Formation::Vee,
            scavenges: true,
            mobs: true,
            ..d
        },
        "rook" => Ways {
            sight: 60.0,
            flight: 24.0,
            alarm: Some("caw"),
            stages: true,
            scavenges: true,
            mobs: true,
            formation: Formation::Stream,
            ..d
        },
        "raven" => Ways {
            roosts: false,
            sight: 70.0,
            flight: 28.0,
            alarm: Some("kronk"),
            scavenges: true,
            mobs: true,
            ..d
        },
        "grouse" => Ways {
            roosts: false,
            sight: 40.0,
            flight: 40.0,
            sits_tight: Some(7.0),
            flies_off: Some((120.0, 100.0)),
            cruise: 2.5,
            speed: 15.0,
            alarm: Some("go_back"),
            ..d
        },
        "eagle" => Ways {
            roosts: false,
            sight: 150.0,
            flight: 70.0,
            scavenges: true,
            ..d
        },
        "vulture" => Ways {
            roosts: false,
            sight: 120.0,
            flight: 40.0,
            scavenges: true,
            ..d
        },
        _ => d,
    }
}

/// Is a perched bird with these ways, `close` meters from what threatens it at `danger`,
/// flushed now?
pub fn flushes(ways: &Ways, danger: f32, close: f32) -> bool {
    danger >= 1.0 && ways.sits_tight.is_none_or(|r| close < r)
}

/// The way it goes up, at take-off (m/s): a duck straight up off the water, a heron heavily,
/// away from what flushed it, a grouse low and fast, others in a burst.
pub fn take_off(ways: &Ways, away: Vec3, afloat: bool) -> Vec3 {
    if afloat {
        away * 0.8 + Vec3::Y * 7.5
    } else if ways.wader {
        away * 3.0 + Vec3::Y * 3.5
    } else if ways.sits_tight.is_some() {
        away * 7.0 + Vec3::Y * 3.5
    } else {
        away * 2.0 + Vec3::Y * 6.0
    }
}

/// Where a bird sleeps, with its flock, and where it is in its day.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Roost {
    /// The roost (on the ground there: a wood's floor stands in for its branches).
    pub at: DVec3,
    /// Where it fed today, to go back to in the morning.
    pub feed: Option<DVec3>,
    pub phase: RoostPhase,
}

impl Roost {
    pub fn new(at: DVec3) -> Self {
        Self {
            at,
            feed: None,
            phase: RoostPhase::Out,
        }
    }

    /// Where a staging bird gathers: this far short of the roost toward where it fed.
    pub fn stage(&self) -> DVec3 {
        let feed = self.feed.unwrap_or(self.at + DVec3::X);
        let d = DVec3::new(feed.x - self.at.x, 0.0, feed.z - self.at.z);
        let len = d.length();
        if len < 1.0 {
            return self.at;
        }
        self.at + d / len * len.min(STAGE_M)
    }
}

/// Where a roosting bird is in its day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoostPhase {
    /// Out feeding.
    Out,
    /// Gathered short of the roost.
    Staging,
    /// At the roost, or on its way there.
    In,
}

/// Rooks gather this far short of the roost (m).
pub const STAGE_M: f64 = 90.0;
/// Height (m) over the ground of a flight to or from the roost.
pub const COMMUTE_CRUISE_M: f32 = 24.0;
/// Starlings wheel over the roost this long (s: least, plus up to) before dropping in.
pub const WHEEL_S: (f32, f32) = (35.0, 40.0);
/// Each bird of a V sits this far back from the line of the one ahead (radians off its
/// heading) and this many wingspans out along that slant.
pub const VEE_ANGLE: f32 = 0.785;
pub const VEE_GAP_SPANS: f32 = 1.3;
/// A bird's wingspan (m) at a scale of 1 (a starling's 0.4 m).
pub const SPAN_M: f32 = 0.42;
/// Other animals within this distance (m) heed a bird's alarm call, and within this one a
/// silent bird's going up.
pub const HEED_CALL_M: f64 = 70.0;
pub const HEED_SEEN_M: f64 = 30.0;
/// Having heeded an alarm, it stays wary this long (s), letting threats come only this much
/// less close (its flight distance this many times longer).
pub const HEED_WARY_S: f64 = 25.0;
pub const HEED_WARY: f32 = 1.6;

/// How far through dusk it is (0 at sunset's start, 1 at dark), by the sun's height.
pub fn dusk(sun_y: f32) -> f32 {
    let (dark, risen) = (crate::wildlife::DARK_SUN, crate::wildlife::RISEN_SUN);
    ((risen - sun_y) / (risen - dark)).clamp(0.0, 1.0)
}

/// Where the `k`th bird behind the leader flies, relative to the leader: (back along its
/// heading, out to the left; m), for a bird of wingspan `span`, with `jitter` 0..1 its own.
pub fn slot(formation: Formation, k: usize, span: f32, jitter: f32) -> (f32, f32) {
    if k == 0 {
        return (0.0, 0.0);
    }
    match formation {
        Formation::Vee => {
            let rank = k.div_ceil(2) as f32;
            let side = if k % 2 == 1 { 1.0 } else { -1.0 };
            // No V is drawn with a ruler: each bird sits a little in or out of true.
            let gap = VEE_GAP_SPANS * span * rank * (0.85 + 0.3 * jitter);
            let angle = VEE_ANGLE + (jitter - 0.5) * 0.25;
            (gap * angle.cos(), side * gap * angle.sin())
        }
        Formation::Stream => {
            // Straggling: a few lengths back each, wandering a little to either side.
            let back = k as f32 * span * (5.0 + 4.0 * jitter);
            (back, (jitter - 0.5) * span * 12.0)
        }
        Formation::Flock => (0.0, 0.0),
    }
}

/// A scavenger spots carrion this many times as far off as it sees a person, and another
/// scavenger over carrion twice that.
pub const CARRION_SIGHT: f64 = 3.0;
/// Something dead this long (s) is carrion (killed just now, the killer is still at it); this
/// long and it is picked clean.
pub const CARRION_AFTER_S: f64 = 8.0;
pub const CARRION_GONE_S: f64 = 1800.0;
/// Over carrion it circles this long (s: least, plus up to) before going down, and feeds this
/// long (s: least, plus up to) before it has had its fill.
pub const CARRION_CIRCLE_S: (f32, f32) = (10.0, 20.0);
pub const CARRION_FEED_S: (f32, f32) = (90.0, 120.0);
/// It waits this far off (m) while a wolf, a fox or a boar is at the carcass (closer than
/// [`CARRION_GUARD_M`]).
pub const CARRION_WAIT_M: f64 = 7.0;
pub const CARRION_GUARD_M: f64 = 4.5;
/// A gull down to the guts at a landing lets the folk there come this near (m) before it
/// minds them; guts thrown within this of the last are the same place (m).
pub const SCRAP_ROOM_M: f32 = 2.0;
pub const SCRAP_SAME_M: f64 = 4.5;
/// A flock mobs a fox, a wolf or an eagle within this (m) of one of it, for this long (s: least,
/// plus up to), then leaves it be this long (s).
pub const MOB_M: f64 = 35.0;
pub const MOB_S: (f32, f32) = (18.0, 15.0);
pub const MOB_REST_S: f64 = 45.0;
/// An eagle with this many mobbing it moves on.
pub const MOBBED_BY: usize = 2;
