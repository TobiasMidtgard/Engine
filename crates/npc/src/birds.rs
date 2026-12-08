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
        }
    }
}

/// The ways of the bird of this breed (`None`: a small flocking bird).
pub fn ways(breed: Option<&str>) -> Ways {
    let d = Ways::default();
    match breed.unwrap_or("") {
        "heron" => Ways {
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
            ..d
        },
        "gull" => Ways {
            sight: 50.0,
            flight: 17.0,
            cruise: 14.0,
            alarm: Some("kek"),
            ..d
        },
        "rook" => Ways {
            sight: 60.0,
            flight: 24.0,
            alarm: Some("caw"),
            ..d
        },
        "raven" => Ways {
            sight: 70.0,
            flight: 28.0,
            alarm: Some("kronk"),
            ..d
        },
        "grouse" => Ways {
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
            sight: 150.0,
            flight: 70.0,
            ..d
        },
        "vulture" => Ways {
            sight: 120.0,
            flight: 40.0,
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
