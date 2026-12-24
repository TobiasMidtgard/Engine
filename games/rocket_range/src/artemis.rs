//! Artemis I (16 November to 11 December 2022): the Space Launch System's first flight, from
//! pad 39B, and Orion's trip round the Moon without a crew:
//!
//! 1. **Launch** on two five-segment solid boosters and four RS-25s under the core stage,
//!    straight into a 30 × 1,800 km orbit; the interim cryogenic propulsion stage (ICPS)
//!    raises the low point to 185 km at the high point (52:56 in), then, at the low point
//!    again, burns 18 minutes for the Moon (TLI at 1:29:27). Orion leaves it at 1:57.
//! 2. **Outbound.** Five days out, not Apollo's three: a slow, cheap path that passes 130 km
//!    over the Moon's far side, where Orion's main engine fires (the outbound powered flyby)
//!    to send it on out to the distant retrograde orbit.
//! 3. **The distant retrograde orbit (DRO).** Seen turning with the Moon round Earth, a loop
//!    round the Moon going against its turn, some 70,000 km out, which closes on itself with
//!    no burns at all: Earth's and the Moon's pulls hold it. Orion goes in on 25 November
//!    (DRI), flies half a lap past its farthest from Earth (432,210 km, 28 November) and
//!    leaves on 1 December (DRD).
//! 4. **Home.** The return powered flyby 127 km over the Moon on 5 December sends Orion back
//!    to Earth, six days, to the top of the air at 400,000 ft over the Pacific south of the
//!    equator, 11 km/s at −5.66°: and a skip entry, 3,177 nmi of it, down to 60 km, back up
//!    to 88 km and down again, to the sea west of Baja California.
//!
//! Planning works against the paths the rails will fly (every body pulling,
//! [`engine_space::rails::predict`]). The DRO is found the way it is defined: a path that
//! crosses the Earth–Moon line square, then crosses it square again half a lap later, which
//! by the problem's mirror symmetry then retraces itself
//! ([`engine_space::halo::push_to_cross`] with the Moon as the small body).

use engine::prelude::*;
use engine_space::halo::{Square, Turning, push_to_cross};
use engine_space::rails::{Leg, predict};
use engine_space::trip::{
    self, Burn, MoonTransfer, leg_state_at, perigee_height, plan_correction, plan_moon_flyby,
};
use engine_space::{CelestialBody, Conic, DAY};

use crate::mars_trip::clock_at;

/// What Artemis I flew (NASA's Artemis I timeline and flight-day blogs; Sarafin and Logan,
/// "Artemis I: test flight buys down risk", IAC-23-B3.1; Rea, McNamara and Kane, "Orion
/// Artemis I entry performance", AAS 24-174).
pub mod a1 {
    pub type Utc = (i64, i64, i64, i64, i64, f64);
    /// Liftoff from 39B: 06:47:44 UTC, 16 November 2022, toward 78.5°.
    pub const LAUNCH_UTC: Utc = (2022, 11, 16, 6, 47, 44.0);
    pub const AZIMUTH_DEG: f64 = 78.5;
    /// The launch flown here: the same day, 9 h 10 min after the real one, toward 62°. The
    /// engine's Moon keeps fixed mean elements (no turning of its orbit's node or perigee), so
    /// in 2022 it stands some 35° from the real Moon in declination. At the real launch time
    /// the translunar injection would come 130° past the first orbit's perigee and ask
    /// 3,080 m/s of a stage that has 2,980; at 15:57:44 the engine's Moon lines up with the
    /// perigee as the real Moon did at 06:47:44 (injection near perigee, 2,746 m/s).
    pub const LAUNCH_FLOWN_UTC: Utc = (2022, 11, 16, 15, 57, 44.0);
    pub const AZIMUTH_FLOWN_DEG: f64 = 62.0;
    /// Pad 39B.
    pub const PAD: (f64, f64) = (28.627_2, -80.620_8);
    /// The first orbit, 16 × 972 nmi; raised to 100 × 974.5 nmi at the high point.
    pub const FIRST_ORBIT_M: (f64, f64) = (16.0 * 1_852.0, 972.0 * 1_852.0);
    pub const RAISED_LOW_M: f64 = 100.0 * 1_852.0;
    /// Perigee raise 52:56 and translunar injection 1:29:27 after liftoff; Orion's
    /// separation at 1:57:36.
    pub const PRM_MET_S: f64 = 52.0 * 60.0 + 56.0;
    pub const TLI_MET_S: f64 = 3_600.0 + 29.0 * 60.0 + 27.0;
    pub const SEP_MET_S: f64 = 3_600.0 + 57.0 * 60.0 + 36.0;
    /// The outbound powered flyby: 21 November, burn at 12:44 UTC, closest 130 km over the
    /// far side at 12:57.
    pub const OPF_UTC: Utc = (2022, 11, 21, 12, 44, 0.0);
    pub const OPF_PASS_UTC: Utc = (2022, 11, 21, 12, 57, 0.0);
    pub const OPF_HEIGHT_M: f64 = 130e3;
    /// DRO insertion 25 November 21:52 UTC; departure 1 December 21:53 UTC.
    pub const DRI_UTC: Utc = (2022, 11, 25, 21, 52, 0.0);
    pub const DRD_UTC: Utc = (2022, 12, 1, 21, 53, 0.0);
    /// Farthest from Earth: 268,563 miles (432,210 km), on 28 November.
    pub const FARTHEST_M: f64 = 432_210e3;
    /// The return powered flyby: 5 December, burn 16:43 UTC for 3 min 27 s, 127 km up.
    pub const RPF_UTC: Utc = (2022, 12, 5, 16, 43, 0.0);
    pub const RPF_BURN_S: f64 = 207.0;
    pub const RPF_HEIGHT_M: f64 = 127e3;
    /// Entry interface: 400,000 ft at 25.828° S, 120.081° W, 36,063 ft/s inertial at −5.664°,
    /// heading 4.65°, 3,176.65 nmi from the target; about 17:20 UTC, 11 December.
    pub const EI_UTC: Utc = (2022, 12, 11, 17, 20, 0.0);
    pub const EI_HEIGHT_M: f64 = 121_920.0;
    pub const EI_LAT_LON: (f64, f64) = (-25.828_47, -120.080_71);
    pub const EI_SPEED_MPS: f64 = 36_062.66 * 0.3048;
    pub const EI_GAMMA_DEG: f64 = -5.663_67;
    pub const EI_RANGE_M: f64 = 3_176.65 * 1_852.0;
    /// The skip's top: 287.4 kft.
    pub const SKIP_TOP_M: f64 = 287_400.0 * 0.3048;
    /// Splashdown 17:40 UTC at 27.349° N, 118.102° W.
    pub const SPLASH_UTC: Utc = (2022, 12, 11, 17, 40, 0.0);
    pub const SPLASH: (f64, f64) = (27.348_52, -118.101_81);
}

/// Space clock seconds of a UTC time.
pub fn utc(t: a1::Utc) -> f64 {
    clock_at(t.0, t.1, t.2, t.3, t.4, t.5)
}

/// Liftoff as flown here ([`a1::LAUNCH_FLOWN_UTC`]).
pub fn launch_t() -> f64 {
    utc(a1::LAUNCH_FLOWN_UTC)
}

/// Position and velocity against the Moon at `t` on predicted legs (inertial axes).
pub fn moon_relative(
    bodies: &[CelestialBody],
    earth: usize,
    moon: usize,
    legs: &[Leg],
    t: f64,
) -> Option<(DVec3, DVec3)> {
    let leg = legs.iter().find(|l| l.start <= t && t <= l.end)?;
    let (r, v) = leg_state_at(leg, t);
    if leg.body == moon {
        return Some((r, v));
    }
    let (mr, mv) = trip::moon_state(bodies, earth, moon, t);
    if leg.body == earth {
        Some((r - mr, v - mv))
    } else {
        None
    }
}

/// The closest pass of the Moon on `legs` after `after`: when, and how high (m).
pub fn moon_pass(
    bodies: &[CelestialBody],
    moon: usize,
    legs: &[Leg],
    after: f64,
) -> Option<(f64, f64)> {
    moon_pass_at(bodies, moon, legs, after).map(|(t, h, _)| (t, h))
}

/// As [`moon_pass`], with where the pass is against the Moon (inertial).
pub fn moon_pass_at(
    bodies: &[CelestialBody],
    moon: usize,
    legs: &[Leg],
    after: f64,
) -> Option<(f64, f64, DVec3)> {
    let leg = legs
        .iter()
        .filter(|l| l.body == moon && l.lowest.0 > after)
        .min_by(|a, b| a.lowest.1.total_cmp(&b.lowest.1))?;
    // Down on the Moon is no pass.
    if leg.ends == engine_space::LegEnd::Floor {
        return None;
    }
    // The leg's own lowest is of its integrator's steps: found again on the path.
    let dist = |t: f64| leg_state_at(leg, t).0.length();
    let (mut a, mut c) = (
        (leg.lowest.0 - 1_800.0).max(leg.start),
        (leg.lowest.0 + 1_800.0).min(leg.end),
    );
    let k = 0.5 * (5f64.sqrt() - 1.0);
    for _ in 0..40 {
        let (x1, x2) = (c - k * (c - a), a + k * (c - a));
        if dist(x1) < dist(x2) {
            c = x2;
        } else {
            a = x1;
        }
    }
    let t = 0.5 * (a + c);
    let r = leg_state_at(leg, t).0;
    Some((t, r.length() - bodies[moon].radius_m, r))
}

/// The state against the Moon at the low point of a pass near `t` on the coast from `from`
/// (round `bodies[body]`): flown there by the rails themselves (a leg's stored points are
/// too far apart through a close pass to read it from them), then the last hour on the
/// Moon's conic to its low point and the rails again to that moment.
pub fn pass_state(
    bodies: &[CelestialBody],
    earth: usize,
    moon: usize,
    body: usize,
    from: &Conic,
    t: f64,
) -> Option<(f64, DVec3, DVec3)> {
    let at = |s: f64| moon_state_on(bodies, earth, moon, body, from, s);
    let s0 = t - 3_600.0;
    let (r, v) = at(s0)?;
    let c = Conic::new(r, v, bodies[moon].mu, s0);
    // Time to the conic's low point: radial speed through zero.
    let radial = |s: f64| {
        let (r, v) = c.state_at(s);
        r.dot(v)
    };
    let (mut a, mut b) = (s0, s0 + 4.0 * 3_600.0);
    if radial(a) >= 0.0 || radial(b) <= 0.0 {
        return None;
    }
    for _ in 0..60 {
        let m = 0.5 * (a + b);
        if radial(m) < 0.0 {
            a = m;
        } else {
            b = m;
        }
    }
    let tp = 0.5 * (a + b);
    let (r, v) = at(tp)?;
    Some((tp, r, v))
}

/// The state against the Moon at `s` (inertial axes) coasting from `from` (round
/// `bodies[body]`), flown there by the rails themselves.
pub fn moon_state_on(
    bodies: &[CelestialBody],
    earth: usize,
    moon: usize,
    body: usize,
    from: &Conic,
    s: f64,
) -> Option<(DVec3, DVec3)> {
    let legs = predict(bodies, body, *from, s, 8);
    let last = legs.last()?;
    if (last.end - s).abs() > 1.0 {
        return None;
    }
    let (r, v) = last.end_state();
    if last.body == moon {
        Some((r, v))
    } else if last.body == earth {
        let (mr, mv) = trip::moon_state(bodies, earth, moon, s);
        Some((r - mr, v - mv))
    } else {
        None
    }
}

/// When to leave the DRO coasting from `from` (round `bodies[body]`): where the path comes
/// nearest the reference orbit's departure point in the frame turning with the Moon, within
/// three quarters of a day of the reference's own time (and not before `from` starts). The
/// orbit flown is never quite the reference: Orion's ran 13 hours ahead of it, and leaving at
/// the reference's time brought the pass of the Moon a day early, for 820 m/s home instead
/// of 460.
pub fn drd_time(
    bodies: &[CelestialBody],
    earth: usize,
    moon: usize,
    body: usize,
    from: &Conic,
    dro: &DroRef,
) -> Option<f64> {
    let aim = Turning::of(bodies, moon, dro.drd.0)?.comp(dro.drd.1);
    let legs = predict(bodies, body, *from, dro.drd.0 + DRI_SLACK_S + 3_600.0, 8);
    nearest_in_turning(bodies, earth, moon, &legs, aim, dro.drd.0, DRI_SLACK_S).map(|(t, _)| t)
}

/// Where the DRO's insertion point is in the frame turning with the Moon.
pub fn dri_aim(bodies: &[CelestialBody], moon: usize, dro: &DroRef) -> Option<DVec3> {
    Some(Turning::of(bodies, moon, dro.dri.0)?.comp(dro.dri.1))
}

/// The distant retrograde orbit Orion is aimed at, worked out from its farthest point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DroRef {
    /// The square crossing of the Earth–Moon line beyond the Moon: when, and the state there
    /// against the Moon (inertial).
    pub t_far: f64,
    pub far: (DVec3, DVec3),
    /// How far beyond the Moon it crosses, m.
    pub beyond_m: f64,
    /// The insertion (half of `half_s` before the far crossing) and departure (after it):
    /// the places against the Moon, and the velocities the orbit has there.
    pub dri: (f64, DVec3, DVec3),
    pub drd: (f64, DVec3, DVec3),
    /// Half a lap: the time from the far crossing to the near one.
    pub half_lap_s: f64,
}

/// The DRO that crosses the Earth–Moon line square at `t_far`, `far_m` from Earth's center,
/// with the insertion and departure `quarter_s` either side of it.
pub fn dro_reference(
    bodies: &[CelestialBody],
    earth: usize,
    moon: usize,
    t_far: f64,
    far_m: f64,
    quarter_s: f64,
) -> Option<DroRef> {
    let f = Turning::of(bodies, moon, t_far)?;
    let beyond = far_m - f.r.length();
    // In the turning frame: out along the line, moving against the Moon's turn. Hill's
    // problem gives the speed of a small DRO's crossing as twice its size times the Moon's
    // turn rate; the Moon's own pull adds to it.
    let n = f.spin.length();
    let guess = 2.0 * beyond * n + 0.6 * (bodies[moon].mu / beyond).sqrt();
    let (r, v) = f.from_turning(DVec3::X * beyond, DVec3::new(0.0, -guess, 0.0));
    let push = push_to_cross(
        bodies,
        moon,
        moon,
        r,
        v,
        t_far,
        &[f.y],
        Square::SunLine,
        DAY,
        20.0 * DAY,
        1e-4,
    )?;
    let v_far = v + push.dv;
    let half_lap_s = push.crossing.t - t_far;
    // A quarter on, by the rails; a quarter back, the mirror image of it.
    let t1 = t_far + quarter_s;
    let legs = predict(
        bodies,
        moon,
        Conic::new(r, v_far, bodies[moon].mu, t_far),
        t1,
        6,
    );
    let (r1, v1) = moon_relative(bodies, earth, moon, &legs, t1)?;
    let (rr, vr) = Turning::of(bodies, moon, t1)?.to_turning(r1, v1);
    let t0 = t_far - quarter_s;
    let (r0, v0) = Turning::of(bodies, moon, t0)?.from_turning(
        DVec3::new(rr.x, -rr.y, rr.z),
        DVec3::new(-vr.x, vr.y, -vr.z),
    );
    Some(DroRef {
        t_far,
        far: (r, v_far),
        beyond_m: beyond,
        dri: (t0, r0, v0),
        drd: (t1, r1, v1),
        half_lap_s,
    })
}

/// The path coasting from `coast` (round `bodies[body]`) to `until`.
fn ahead(bodies: &[CelestialBody], body: usize, coast: &Conic, until: f64) -> Vec<Leg> {
    predict(bodies, body, *coast, until, 6)
}

/// How far from its reference time the insertion may come, s: the flyby's burn reaches for
/// the insertion point in the frame turning with the Moon, whenever in this much of the
/// time it passes nearest (the path after a flyby is too sensitive to aim at a moment too).
pub const DRI_SLACK_S: f64 = 0.75 * DAY;

/// When, within `slack` of `t`, a path passes nearest `aim` (a place in the frame turning
/// with the Moon), and how far off it is then (turning frame, m).
pub fn nearest_in_turning(
    bodies: &[CelestialBody],
    earth: usize,
    moon: usize,
    legs: &[Leg],
    aim: DVec3,
    t: f64,
    slack: f64,
) -> Option<(f64, DVec3)> {
    let off = |s: f64| -> Option<DVec3> {
        let (r, _) = moon_relative(bodies, earth, moon, legs, s)?;
        Some(Turning::of(bodies, moon, s)?.comp(r) - aim)
    };
    // Only where the legs reach: close to the insertion, the window's early part is past.
    let lo = (t - slack).max(legs.first()?.start);
    let hi = (t + slack).min(legs.last()?.end);
    if hi <= lo {
        return None;
    }
    let n = 36;
    let mut best: Option<(f64, f64)> = None;
    for i in 0..=n {
        let s = lo + (hi - lo) * i as f64 / n as f64;
        let d = off(s)?.length();
        if best.is_none_or(|b| d < b.1) {
            best = Some((s, d));
        }
    }
    let (s0, _) = best?;
    let h = (hi - lo) / n as f64;
    let (mut a, mut c) = ((s0 - h).max(lo), (s0 + h).min(hi));
    let k = 0.5 * (5f64.sqrt() - 1.0);
    for _ in 0..30 {
        let (x1, x2) = (c - k * (c - a), a + k * (c - a));
        if off(x1)?.length() < off(x2)?.length() {
            c = x2;
        } else {
            a = x1;
        }
    }
    let s = 0.5 * (a + c);
    Some((s, off(s)?))
}

/// The outbound powered flyby: the burn at the start of `coast` (round the Moon, at the
/// pass) that takes Orion to the DRO's insertion point at its time.
pub fn plan_opf(
    bodies: &[CelestialBody],
    earth: usize,
    moon: usize,
    coast: &Conic,
    dro: &DroRef,
) -> Option<Burn> {
    let (t_dri, aim, _) = dro.dri;
    let aim = Turning::of(bodies, moon, t_dri)?.comp(aim);
    let miss = |legs: &[Leg]| {
        let (_, d) = nearest_in_turning(bodies, earth, moon, legs, aim, t_dri, DRI_SLACK_S)?;
        Some(vec![d.x, d.y, d.z])
    };
    best_correction(
        bodies,
        moon,
        coast,
        t_dri + DRI_SLACK_S + 3600.0,
        &miss,
        &[2_000.0, 2_000.0, 2_000.0],
        &along(coast.velocity, -600.0, 600.0, 10.0),
        // A miss of up to some 6,000 km at the insertion, 86,000 km out: the corrections on
        // the way finish it for a few m/s (the path after the flyby is so weakly bound that
        // the search stalls a few thousand km off).
        1e7,
    )
}

/// A correction on the way from the flyby to the insertion: the smallest burn at the start
/// of `coast` (round `bodies[body]`) that brings the path nearest the DRO's insertion point
/// (in the frame turning with the Moon) within the insertion's slack of `t_dri`.
pub fn plan_to_dri(
    bodies: &[CelestialBody],
    earth: usize,
    moon: usize,
    coast: &Conic,
    body: usize,
    dro: &DroRef,
    t_dri: f64,
) -> Option<Burn> {
    let aim = Turning::of(bodies, moon, dro.dri.0)?.comp(dro.dri.1);
    let miss = |legs: &[Leg]| {
        let (_, d) = nearest_in_turning(bodies, earth, moon, legs, aim, t_dri, DRI_SLACK_S)?;
        Some(vec![d.x, d.y, d.z])
    };
    let mut tries = vec![DVec3::ZERO];
    tries.extend(guesses(
        coast.velocity,
        coast.position,
        &[0.5, 2.0, 5.0, 10.0],
    ));
    best_correction(
        bodies,
        body,
        coast,
        t_dri + DRI_SLACK_S + 3600.0,
        &miss,
        &[2_000.0, 2_000.0, 2_000.0],
        &tries,
        1e4,
    )
}

/// The way out, planned for the DRO: the translunar injection out of `parking` (at or
/// after `from`) passing the Moon at `height_m` at `arrive`, on the side that makes the
/// outbound powered flyby and the insertion cheapest; with that flyby and insertion.
#[allow(clippy::too_many_arguments)]
pub fn plan_way_out(
    bodies: &[CelestialBody],
    earth: usize,
    moon: usize,
    parking: &Conic,
    from: f64,
    arrive: f64,
    height_m: f64,
    dro: &DroRef,
) -> Option<WayOut> {
    let try_turn = |turn: f64| -> Option<WayOut> {
        let tli = plan_moon_flyby(bodies, earth, moon, parking, from, arrive, height_m, turn)?;
        let leg = tli.burn.legs.iter().find(|l| l.body == moon)?;
        let (r, v) = leg_state_at(leg, tli.perilune.t);
        let coast = Conic::new(r, v, bodies[moon].mu, tli.perilune.t);
        let opf = plan_opf(bodies, earth, moon, &coast, dro)?;
        let aim = Turning::of(bodies, moon, dro.dri.0)?.comp(dro.dri.1);
        let (t_dri, _) =
            nearest_in_turning(bodies, earth, moon, &opf.legs, aim, dro.dri.0, DRI_SLACK_S)?;
        let (ra, va) = moon_relative(bodies, earth, moon, &opf.legs, t_dri)?;
        let dri = plan_dri(bodies, moon, ra, va, t_dri, Some(dro))?;
        Some(WayOut {
            t_dri,
            turn,
            cost: opf.dv.length() + dri.dv.length(),
            tli,
            opf,
            dri,
        })
    };
    let mut best: Option<WayOut> = None;
    let keep = |w: Option<WayOut>, best: &mut Option<WayOut>| {
        if let Some(w) = w
            && best.as_ref().is_none_or(|b| w.cost < b.cost)
        {
            *best = Some(w);
        }
    };
    let n = 24;
    for i in 0..n {
        let turn = std::f64::consts::TAU * i as f64 / n as f64;
        keep(try_turn(turn), &mut best);
    }
    // Narrowed round the best.
    let mut step = std::f64::consts::TAU / n as f64 / 2.0;
    while step > 0.2f64.to_radians() {
        let at = best.as_ref()?.turn;
        keep(try_turn(at - step), &mut best);
        keep(try_turn(at + step), &mut best);
        step *= 0.5;
    }
    best
}

/// The way out to the DRO as planned: the injection, the flyby's burn and the insertion.
#[derive(Debug, Clone)]
pub struct WayOut {
    /// The pass's turn from retrograde (radians), and the flyby and insertion's cost, m/s.
    pub turn: f64,
    pub cost: f64,
    /// When the insertion comes.
    pub t_dri: f64,
    pub tli: MoonTransfer,
    pub opf: Burn,
    pub dri: engine_space::halo::Push,
}

/// DRO insertion at `t` from `r`, `v` (against the Moon): the smallest burn that makes the
/// path cross the Earth–Moon line square beyond the Moon (both across it and out of the
/// Moon's plane), so that it closes on itself. With `dro`, the search starts from the
/// reference orbit's own velocity there too (in the frame turning with the Moon): from the
/// arrival's velocity alone it finds nothing when the way in comes at the orbit from far off
/// its direction, and the cheaper of the two is kept.
pub fn plan_dri(
    bodies: &[CelestialBody],
    moon: usize,
    r: DVec3,
    v: DVec3,
    t: f64,
    dro: Option<&DroRef>,
) -> Option<engine_space::halo::Push> {
    let from = |start: DVec3| {
        let mut p = push_to_cross(
            bodies,
            moon,
            moon,
            r,
            start,
            t,
            &[DVec3::X, DVec3::Y, DVec3::Z],
            Square::Halo,
            0.5 * DAY,
            8.0 * DAY,
            1e-4,
        )?;
        p.dv += start - v;
        Some(p)
    };
    let plain = from(v);
    let along = dro.and_then(|d| from(dro_velocity_at(bodies, moon, d, r, t)?));
    match (plain, along) {
        (Some(a), Some(b)) => Some(if a.dv.length() <= b.dv.length() { a } else { b }),
        (a, b) => a.or(b),
    }
}

/// The reference DRO's velocity at its insertion, carried to `r` at `t` in the frame turning
/// with the Moon (inertial, against the Moon).
pub fn dro_velocity_at(
    bodies: &[CelestialBody],
    moon: usize,
    dro: &DroRef,
    r: DVec3,
    t: f64,
) -> Option<DVec3> {
    let (_, vt) = Turning::of(bodies, moon, dro.dri.0)?.to_turning(dro.dri.1, dro.dri.2);
    let f = Turning::of(bodies, moon, t)?;
    let (rt, _) = f.to_turning(r, DVec3::ZERO);
    Some(f.from_turning(rt, vt).1)
}

/// DRO departure: the burn at the start of `coast` that brings Orion past the Moon
/// `height_m` up at `t_pass`, the pass at `angle` round the Moon (radians from the far side
/// toward the way the Moon goes, in the frame turning with it).
#[allow(clippy::too_many_arguments)]
pub fn plan_drd(
    bodies: &[CelestialBody],
    moon: usize,
    coast: &Conic,
    body: usize,
    t_pass: f64,
    height_m: f64,
    angle: f64,
) -> Option<Burn> {
    let t0 = coast.epoch;
    let radius = bodies[moon].radius_m;
    let miss = |legs: &[Leg]| {
        let (t, h, r) = moon_pass_at(bodies, moon, legs, t0 + DAY)?;
        let c = Turning::of(bodies, moon, t)?.comp(r);
        let off = (c.y.atan2(c.x) - angle + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
            - std::f64::consts::PI;
        Some(vec![h - height_m, (t - t_pass) / 10.0, off * radius])
    };
    best_correction(
        bodies,
        body,
        coast,
        t_pass + 0.5 * DAY,
        &miss,
        // The pass's time held loosely (half a day): the burn home sets the arrival.
        &[5_000.0, 4_320.0, 20_000.0],
        &guesses(
            coast.velocity,
            coast.position,
            &[60.0, 100.0, 140.0, 180.0, 220.0],
        ),
        10.0,
    )
}

/// The way home: the departure from the DRO and the return powered flyby.
#[derive(Debug, Clone)]
pub struct WayHome {
    /// Where round the Moon the pass is (see [`plan_drd`]) and the two burns' cost, m/s.
    pub angle: f64,
    pub cost: f64,
    pub drd: Burn,
    pub rpf: Burn,
    /// The pass: when, and the state there against the Moon.
    pub pass: (f64, DVec3, DVec3),
}

/// The way home from `coast` (round `bodies[body]`, on the DRO at the departure): past the
/// Moon `height_m` up at `t_pass`, on the side that makes the departure and the return
/// powered flyby cheapest, to the top of Earth's air at `t_ei` with the vacuum perigee
/// `perigee_m` up.
#[allow(clippy::too_many_arguments)]
pub fn plan_way_home(
    bodies: &[CelestialBody],
    earth: usize,
    moon: usize,
    coast: &Conic,
    body: usize,
    t_pass: f64,
    height_m: f64,
    perigee_m: f64,
    t_ei: f64,
    ei: Option<(f64, f64, f64)>,
) -> Option<WayHome> {
    let try_angle = |angle: f64| -> Option<WayHome> {
        let drd = plan_drd(bodies, moon, coast, body, t_pass, height_m, angle)?;
        let (tp, _, _) = moon_pass_at(bodies, moon, &drd.legs, coast.epoch + DAY)?;
        let after = Conic::new(
            coast.position,
            coast.velocity + drd.dv,
            coast.mu,
            coast.epoch,
        );
        let (tp, rp, vp) = pass_state(bodies, earth, moon, body, &after, tp)?;
        let at = Conic::new(rp, vp, bodies[moon].mu, tp);
        let rpf = plan_rpf(bodies, earth, moon, &at, perigee_m, t_ei, ei)?;
        // Coming home on the day counts too: 2 m/s for each hour off the entry's time.
        let late = rpf
            .legs
            .last()
            .map_or(0.0, |l| (l.end - t_ei).abs() / 3_600.0);
        Some(WayHome {
            angle,
            cost: drd.dv.length() + rpf.dv.length() + 2.0 * late,
            drd,
            rpf,
            pass: (tp, rp, vp),
        })
    };
    let mut best: Option<WayHome> = None;
    let keep = |w: Option<WayHome>, best: &mut Option<WayHome>| {
        if let Some(w) = w
            && best.as_ref().is_none_or(|b| w.cost < b.cost)
        {
            *best = Some(w);
        }
    };
    let n = 24;
    for i in 0..n {
        keep(
            try_angle(std::f64::consts::TAU * i as f64 / n as f64),
            &mut best,
        );
    }
    let mut step = std::f64::consts::TAU / n as f64 / 2.0;
    while step > 0.5f64.to_radians() {
        let at = best.as_ref()?.angle;
        keep(try_angle(at - step), &mut best);
        keep(try_angle(at + step), &mut best);
        step *= 0.5;
    }
    best
}

/// Where and when a path home crosses `height_m` over `bodies[earth]` coming down: the
/// time, and latitude and longitude on the turning Earth (degrees).
pub fn entry_point(
    bodies: &[CelestialBody],
    earth: usize,
    legs: &[Leg],
    height_m: f64,
) -> Option<(f64, f64, f64)> {
    let home = legs.last().filter(|l| l.body == earth)?;
    let (r, v) = home.end_state();
    let c = Conic::new(r, v, home.conic.mu, home.end);
    let want = bodies[earth].radius_m + height_m;
    let (mut a, mut b) = (home.end - 3_600.0, home.end);
    if c.state_at(a).0.length() < want {
        return None;
    }
    for _ in 0..50 {
        let m = 0.5 * (a + b);
        if c.state_at(m).0.length() > want {
            a = m;
        } else {
            b = m;
        }
    }
    let t = 0.5 * (a + b);
    let p = trip::bodies_at(bodies, t)[earth].orientation.inverse() * c.state_at(t).0;
    let d = p.normalize();
    Some((t, d.y.asin().to_degrees(), d.x.atan2(d.z).to_degrees()))
}

/// The return powered flyby: the burn at the start of `coast` (round the Moon, at the pass)
/// that brings Orion home with its vacuum perigee `perigee_m` up: to the top of Earth's air
/// at `t_ei`, or, with `ei` (latitude, longitude, degrees), there at that height whenever
/// that comes.
pub fn plan_rpf(
    bodies: &[CelestialBody],
    earth: usize,
    moon: usize,
    coast: &Conic,
    perigee_m: f64,
    t_ei: f64,
    ei: Option<(f64, f64, f64)>,
) -> Option<Burn> {
    let deg = bodies[earth].radius_m.to_radians();
    let miss = |legs: &[Leg]| {
        let home = legs.last().filter(|l| l.body == earth)?;
        let h = perigee_height(bodies, legs, earth)?;
        match ei {
            Some((height, lat, lon)) => {
                let (_, la, lo) = entry_point(bodies, earth, legs, height)?;
                let dlon = (lo - lon + 540.0).rem_euclid(360.0) - 180.0;
                Some(vec![
                    h - perigee_m,
                    (la - lat) * deg,
                    dlon * deg * lat.to_radians().cos(),
                ])
            }
            None => Some(vec![h - perigee_m, (home.end - t_ei) / 10.0]),
        }
    };
    // The entry's time held to six hours (the flight's own can't be met to the minute with
    // the engine's Moon elsewhere in its orbit; the corrections on the way home keep it).
    let tol: &[f64] = if ei.is_some() {
        &[300.0, 5_000.0, 5_000.0]
    } else {
        &[300.0, 2_160.0]
    };
    // The cheapest of the burns that meet it: a powered flyby's burn turns the path home
    // through a wide fan, and the nearest answer to the best first guess can cost twice
    // the flight's (570 m/s against 290).
    let mut tries = along(coast.velocity, -700.0, 700.0, 10.0);
    tries.extend(guesses(
        coast.velocity,
        coast.position,
        &[100.0, 200.0, 300.0, 400.0, 500.0, 600.0],
    ));
    cheap_correction(
        bodies,
        moon,
        coast,
        t_ei + 0.5 * DAY,
        &miss,
        tol,
        &tries,
        // Perigee within some 10 km: the corrections on the way home finish it.
        1e3,
        250.0,
    )
    .or_else(|| {
        best_correction(
            bodies,
            moon,
            coast,
            t_ei + 0.5 * DAY,
            &miss,
            tol,
            &tries,
            1e3,
        )
    })
}

/// Starting burns to try along the velocity, from `lo` to `hi` m/s every `step`: a flyby's
/// burn, where the path after it bends so sharply with its size that a few guesses miss
/// everything.
fn along(v: DVec3, lo: f64, hi: f64, step: f64) -> Vec<DVec3> {
    let a = v.normalize();
    let n = ((hi - lo) / step).round() as usize;
    (0..=n).map(|i| a * (lo + step * i as f64)).collect()
}

/// Starting burns to try: along, against and across the velocity and out from the body,
/// at each size.
fn guesses(v: DVec3, r: DVec3, sizes: &[f64]) -> Vec<DVec3> {
    let a = v.normalize();
    let n = r.cross(v).normalize();
    let out = n.cross(a);
    let mut g = Vec::new();
    for &s in sizes {
        for d in [
            a,
            -a,
            out,
            -out,
            (a + out).normalize(),
            (a - out).normalize(),
        ] {
            g.push(d * s);
        }
        for d in [(-a + out).normalize(), (-a - out).normalize()] {
            g.push(d * s);
        }
    }
    g
}

/// The correction from the starting burn among `guesses` whose path misses least (each miss
/// over its tolerance), finished by Newton's method.
#[allow(clippy::too_many_arguments)]
fn best_correction(
    bodies: &[CelestialBody],
    body: usize,
    coast: &Conic,
    until: f64,
    miss: &dyn Fn(&[Leg]) -> Option<Vec<f64>>,
    tolerance: &[f64],
    guesses: &[DVec3],
    accept: f64,
) -> Option<Burn> {
    cheap_correction(
        bodies,
        body,
        coast,
        until,
        miss,
        tolerance,
        guesses,
        accept,
        f64::INFINITY,
    )
}

/// As [`best_correction`], with the burn's size counted as one more miss (over `dv_tol`,
/// m/s) in the search: where the misses leave the burn free along a line (a pass's height
/// and time, three components to set), the search walks toward the cheap end of it before
/// Newton's method closes the misses.
#[allow(clippy::too_many_arguments)]
fn cheap_correction(
    bodies: &[CelestialBody],
    body: usize,
    coast: &Conic,
    until: f64,
    miss: &dyn Fn(&[Leg]) -> Option<Vec<f64>>,
    tolerance: &[f64],
    guesses: &[DVec3],
    accept: f64,
    dv_tol: f64,
) -> Option<Burn> {
    let price = |dv: DVec3| (dv_tol.is_finite()).then(|| dv.length() / dv_tol);
    let score = |dv: DVec3| {
        let legs = ahead(
            bodies,
            body,
            &Conic::new(coast.position, coast.velocity + dv, coast.mu, coast.epoch),
            until,
        );
        miss(&legs).map(|f| {
            f.iter()
                .zip(tolerance)
                .map(|(x, t)| (x / t).powi(2))
                .sum::<f64>()
                + price(dv).map_or(0.0, |p| p * p)
        })
    };
    let mut ranked: Vec<(f64, DVec3)> = guesses
        .iter()
        .filter_map(|&g| score(g).map(|s| (s, g)))
        .collect();
    ranked.sort_by(|a, b| a.0.total_cmp(&b.0));
    let resid = |dv: DVec3| -> Option<Vec<f64>> {
        let legs = ahead(
            bodies,
            body,
            &Conic::new(coast.position, coast.velocity + dv, coast.mu, coast.epoch),
            until,
        );
        miss(&legs).map(|f| {
            f.iter()
                .zip(tolerance)
                .map(|(x, t)| x / t)
                .chain(price(dv))
                .collect()
        })
    };
    for (s0, g) in ranked.iter().take(3) {
        // Walked in by damped least squares (Levenberg–Marquardt) first: far off, Newton's
        // method strays where the path bends sharply with the burn.
        let (mut at, mut best) = (*g, *s0);
        let Some(mut f) = resid(at) else { continue };
        let mut lambda = 1e-3;
        for _ in 0..60 {
            if best <= 1.0 {
                break;
            }
            let h = 1e-3;
            let mut jac = vec![[0.0; 3]; f.len()];
            let mut ok = true;
            for (k, axis) in [DVec3::X, DVec3::Y, DVec3::Z].into_iter().enumerate() {
                match resid(at + axis * h) {
                    Some(fk) => {
                        for i in 0..f.len() {
                            jac[i][k] = (fk[i] - f[i]) / h;
                        }
                    }
                    None => ok = false,
                }
            }
            if !ok {
                break;
            }
            let mut jtj = engine::core::math::DMat3::ZERO;
            let mut jtf = DVec3::ZERO;
            for (row, fi) in jac.iter().zip(&f) {
                let r = DVec3::from_array(*row);
                jtj += engine::core::math::DMat3::from_cols(r * r.x, r * r.y, r * r.z);
                jtf += r * *fi;
            }
            let mut moved = false;
            for _ in 0..12 {
                let d = DVec3::new(jtj.x_axis.x, jtj.y_axis.y, jtj.z_axis.z);
                let a = jtj
                    + engine::core::math::DMat3::from_diagonal(d * lambda + DVec3::splat(1e-12));
                if a.determinant().abs() < 1e-300 {
                    lambda *= 10.0;
                    continue;
                }
                let step = a.inverse() * -jtf;
                if let Some(fn_) = resid(at + step) {
                    let sn: f64 = fn_.iter().map(|x| x * x).sum();
                    if sn < best {
                        (at, best, f) = (at + step, sn, fn_);
                        lambda = (lambda / 3.0).max(1e-9);
                        moved = true;
                        break;
                    }
                }
                lambda *= 4.0;
            }
            if !moved {
                break;
            }
        }
        if let Some(b) = plan_correction(bodies, body, coast, until, 6, at, miss, tolerance) {
            return Some(b);
        }
        // Newton's method can't hold on where the path bends this sharply (a weakly bound
        // path's place days on moves thousands of km per m/s): the search's own answer, if
        // it is near enough for the corrections on the way to finish.
        if best < accept {
            let legs = ahead(
                bodies,
                body,
                &Conic::new(coast.position, coast.velocity + at, coast.mu, coast.epoch),
                until,
            );
            return Some(Burn {
                at: coast.epoch,
                body,
                dv: at,
                legs,
            });
        }
    }
    None
}

/// The vacuum perigee height (m) that makes an entry at `speed` m/s and `gamma_deg` at
/// `ei_m` over a planet of `radius` and gravity `mu`.
pub fn perigee_for(mu: f64, radius: f64, ei_m: f64, speed: f64, gamma_deg: f64) -> f64 {
    let r = radius + ei_m;
    let e = 0.5 * speed * speed - mu / r;
    let h = r * speed * gamma_deg.to_radians().cos();
    let rp = if e.abs() < 1e-9 {
        h * h / (2.0 * mu)
    } else {
        (-mu + (mu * mu + 2.0 * e * h * h).sqrt()) / (2.0 * e)
    };
    rp - radius
}

// ---------------------------------------------------------------- the stack

use engine_vehicles::rocket::{
    AscentGuidance, DecouplerSpec, EngineSpec, HeatShieldSpec, ParachuteSpec, PartKind, PartSpec,
    Propellant, RcsSpec, ReactionWheelSpec, RocketDesign, StageEvent, TankSpec,
};

/// The stack's part numbers.
pub mod part {
    pub const CM: u32 = 100;
    pub const DROGUES: u32 = 101;
    pub const MAINS: u32 = 102;
    pub const LAS: u32 = 103;
    pub const CM_SEP: u32 = 104;
    pub const ESM: u32 = 105;
    pub const OMS_E: u32 = 106;
    pub const FAIRINGS: u32 = 107;
    pub const ORION_SEP: u32 = 108;
    pub const OSA: u32 = 109;
    pub const ICPS: u32 = 110;
    pub const RL10: u32 = 111;
    pub const CORE_SEP: u32 = 112;
    pub const LVSA: u32 = 113;
    pub const CORE: u32 = 114;
    pub const RS25: [u32; 4] = [115, 116, 117, 118];
    pub const SRB_SEP: [u32; 2] = [119, 120];
    pub const SRB: [u32; 2] = [121, 122];
    pub const CLAMPS: u32 = 123;
}

/// What the Space Launch System (Block 1) and Orion are, from NASA's public fact sheets
/// (rounded; the parts' masses split so they add up to the 2.6 million kg it weighed on the
/// pad).
pub mod sls {
    /// Each five-segment solid booster: 53.9 m by 3.71 m, 726 t, about 626 t of PBAN burning
    /// 126 s (Isp 242 s at sea level, 268 s in vacuum).
    pub const SRB_PROPELLANT_KG: f32 = 626_000.0;
    pub const SRB_DRY_KG: f32 = 100_000.0;
    pub const SRB_BURN_S: f32 = 126.0;
    pub const SRB_ISP_SL_S: f32 = 242.0;
    pub const SRB_ISP_VAC_S: f32 = 268.0;
    pub const SRB_LENGTH_M: f32 = 53.9;
    pub const SRB_RADIUS_M: f32 = 1.855;
    /// The core stage: 64.6 m by 8.4 m, 987 t of liquid oxygen and hydrogen, 85 t empty
    /// with its four engines.
    pub const CORE_PROPELLANT_KG: f32 = 987_000.0;
    pub const CORE_DRY_KG: f32 = 85_300.0;
    pub const CORE_LENGTH_M: f32 = 64.6;
    pub const CORE_RADIUS_M: f32 = 4.2;
    /// RS-25 at 109 %: 2,279 kN in vacuum, 1,859 kN at sea level, Isp 452 / 366 s; 3.5 t.
    pub const RS25_VAC_N: f32 = 2_279_000.0;
    pub const RS25_SL_N: f32 = 1_859_000.0;
    pub const RS25_ISP_VAC_S: f32 = 452.3;
    pub const RS25_ISP_SL_S: f32 = 366.0;
    pub const RS25_KG: f32 = 3_527.0;
    /// The launch vehicle stage adapter, 8.4 m tapering to 5 m (goes with the core stage).
    pub const LVSA_KG: f32 = 4_000.0;
    /// The interim cryogenic propulsion stage: 13.7 m by 5 m, 32.7 t full and 3.8 t empty
    /// (so 28.9 t of propellant); one RL10B-2, 110.1 kN, Isp 465.5 s.
    pub const ICPS_PROPELLANT_KG: f32 = 28_948.0;
    pub const ICPS_DRY_KG: f32 = 3_800.0;
    pub const RL10_N: f32 = 110_100.0;
    pub const RL10_ISP_S: f32 = 465.5;
    /// The Orion stage adapter (stays on the ICPS).
    pub const OSA_KG: f32 = 500.0;
    /// Orion's European service module: 15.5 t with 8.6 t of propellant; its main engine (a
    /// Shuttle OMS engine) 26.7 kN, Isp 316 s.
    pub const ESM_DRY_KG: f32 = 6_850.0;
    pub const ESM_PROPELLANT_KG: f32 = 8_600.0;
    pub const OMS_E_N: f32 = 26_700.0;
    pub const OMS_E_ISP_S: f32 = 316.0;
    /// The crew module: 5.0 m across, 3.3 m tall, 10 t.
    pub const CM_KG: f32 = 9_800.0;
    pub const CM_RCS_KG: f32 = 200.0;
    pub const CM_RADIUS_M: f32 = 2.51;
    pub const CM_HEIGHT_M: f32 = 3.3;
    /// The three spacecraft adapter fairings round the service module, and the launch
    /// abort system.
    pub const FAIRINGS_KG: f32 = 1_400.0;
    pub const LAS_KG: f32 = 7_700.0;
    /// Two 7 m drogues at 22,274 ft; three 35.4 m mains at 6,352 ft (Artemis I).
    pub const DROGUE_M: f32 = 6_789.0;
    pub const MAIN_M: f32 = 1_936.0;
}

/// Where the stack's pieces sit (design frame: +Y up, the boosters' feet at y = 0).
pub mod at {
    use super::sls;
    pub const SRB_X: f32 = sls::CORE_RADIUS_M + sls::SRB_RADIUS_M + 0.6;
    pub const CORE_BASE: f32 = 3.0;
    pub const CORE_TOP: f32 = CORE_BASE + sls::CORE_LENGTH_M;
    pub const LVSA_TOP: f32 = CORE_TOP + 8.9;
    pub const ICPS_BASE: f32 = CORE_TOP + 0.5;
    pub const ICPS_TOP: f32 = ICPS_BASE + 13.7;
    pub const ESM_BASE: f32 = ICPS_TOP + 1.5;
    pub const CM_BASE: f32 = ESM_BASE + 4.8;
    pub const TOP: f32 = 98.1;
}

#[allow(clippy::too_many_arguments)]
fn add(
    parts: &mut Vec<PartSpec>,
    part: u32,
    name: &str,
    catalog: &str,
    kind: PartKind,
    parent: Option<u32>,
    pos: [f32; 3],
    (radius, length, dry): (f32, f32, f32),
) -> usize {
    parts.push(PartSpec {
        part,
        name: name.into(),
        catalog: catalog.into(),
        kind,
        parent,
        position: Vec3::from_array(pos),
        radius_m: radius,
        length_m: length,
        dry_mass_kg: dry,
        ..Default::default()
    });
    parts.len() - 1
}

/// Orion: the crew module (the root) with its parachutes and the abort tower, the service
/// module under it with its engine, solar wings and fairings. `y` is the crew module's
/// base.
fn orion_parts(parts: &mut Vec<PartSpec>, y: f32) {
    use part::*;
    use sls as s;
    let i = add(
        parts,
        CM,
        "Orion crew module",
        "orion:cm",
        PartKind::Command,
        None,
        [0.0, y + 0.5 * s::CM_HEIGHT_M, 0.0],
        (s::CM_RADIUS_M, s::CM_HEIGHT_M, s::CM_KG),
    );
    let p = &mut parts[i];
    p.top_radius_m = 0.75;
    // The centre of mass 1.1 m up from the shield and 0.13 m off the axis: the trim near 17°
    // and a lift-to-drag of about 0.27 (Newtonian flow over the capsule, as Apollo's).
    p.mass_offset_m = Vec3::new(0.13, 1.1 - 0.5 * s::CM_HEIGHT_M, 0.0);
    p.heat_shield = Some(HeatShieldSpec {
        nose_radius_m: 6.04,
        heat_capacity_j_k: 4.0e5,
        ..Default::default()
    });
    p.rcs = Some(RcsSpec {
        thrust_n: 711.0,
        nozzles: 12,
        isp_s: 230.0,
        propellant: Propellant::Monoprop,
    });
    p.tank = Some(TankSpec::full(Propellant::Monoprop, s::CM_RCS_KG));
    p.wheel = Some(ReactionWheelSpec { torque_nm: 0.0 });
    // Three mains, reefed as they fill.
    p.parachute = Some(ParachuteSpec {
        area_m2: 3.0 * 984.0,
        cd: 0.8,
        deploy_altitude_m: s::MAIN_M,
        max_q_pa: 9_000.0,
        open_s: 10.0,
    });
    p.stage = 8;
    let d = add(
        parts,
        DROGUES,
        "Drogue parachutes",
        "orion:hidden",
        PartKind::Structure,
        Some(CM),
        [0.0, y + s::CM_HEIGHT_M - 0.2, 0.0],
        (0.5, 0.3, 60.0),
    );
    parts[d].parachute = Some(ParachuteSpec {
        area_m2: 2.0 * 38.5,
        cd: 0.6,
        deploy_altitude_m: s::DROGUE_M,
        max_q_pa: 25_000.0,
        open_s: 3.0,
    });
    parts[d].stage = 8;
    let l = add(
        parts,
        LAS,
        "Launch abort system",
        "orion:las",
        PartKind::Structure,
        Some(CM),
        [0.0, y + 0.5 * (at::TOP - y), 0.0],
        (s::CM_RADIUS_M + 0.1, at::TOP - y, s::LAS_KG),
    );
    parts[l].top_radius_m = 0.4;
    parts[l].decoupler = Some(DecouplerSpec {
        impulse_ns: 40_000.0,
        cut_parent: true,
    });
    parts[l].stage = 3;
    let c = add(
        parts,
        CM_SEP,
        "Crew module separation",
        "orion:hidden",
        PartKind::Decoupler,
        Some(CM),
        [0.0, y - 0.05, 0.0],
        (s::CM_RADIUS_M, 0.1, 50.0),
    );
    parts[c].decoupler = Some(DecouplerSpec {
        impulse_ns: 6_000.0,
        cut_parent: true,
    });
    parts[c].stage = 7;
    let e = add(
        parts,
        ESM,
        "European service module",
        "orion:esm",
        PartKind::Tank,
        Some(CM_SEP),
        [0.0, y - 2.5, 0.0],
        (2.05, 4.8, s::ESM_DRY_KG),
    );
    parts[e].tank = Some(TankSpec::full(Propellant::Hypergolic, s::ESM_PROPELLANT_KG));
    // 24 attitude thrusters of 220 N (the eight 490 N auxiliary engines stand in the
    // attitude thrusters' push for the small corrections).
    parts[e].rcs = Some(RcsSpec {
        thrust_n: 490.0,
        nozzles: 8,
        isp_s: 270.0,
        propellant: Propellant::Monoprop,
    });
    let k = add(
        parts,
        OMS_E,
        "Orion main engine (OMS-E)",
        "orion:omse",
        PartKind::Engine,
        Some(ESM),
        [0.0, y - 5.4, 0.0],
        (0.5, 1.9, 118.0),
    );
    parts[k].engine = Some(EngineSpec {
        thrust_vac_n: s::OMS_E_N,
        thrust_sl_n: 10_000.0,
        isp_vac_s: s::OMS_E_ISP_S,
        isp_sl_s: 150.0,
        gimbal_deg: 6.0,
        throttle_min: 1.0,
        propellant: Propellant::Hypergolic,
        ignitions: 50,
        spool_s: 0.5,
        axis: Vec3::Y,
        nozzle_radius_m: 0.55,
        nozzles: Vec::new(),
    });
    parts[k].stage = 6;
    // Propellant for the service module's attitude thrusters and auxiliary engines.
    let m = add(
        parts,
        ESM + 50,
        "Service module attitude propellant",
        "orion:hidden",
        PartKind::Tank,
        Some(ESM),
        [0.0, y - 1.5, 0.0],
        (0.5, 0.5, 20.0),
    );
    parts[m].tank = Some(TankSpec::full(Propellant::Monoprop, 600.0));
    let f = add(
        parts,
        FAIRINGS,
        "Spacecraft adapter fairings",
        "orion:fairings",
        PartKind::Structure,
        Some(ESM),
        [0.0, y - 2.6, 0.0],
        (2.6, 5.2, s::FAIRINGS_KG),
    );
    parts[f].decoupler = Some(DecouplerSpec {
        impulse_ns: 8_000.0,
        cut_parent: true,
    });
    parts[f].stage = 3;
}

/// Orion's entry as flown (AAS 24-174): the entry interface at 400,000 ft over the
/// Pacific, 3,176.65 nmi from the splash point west of Baja California, flown as a skip:
/// down to about 61 km, back up to 87.6 km, then down to the drogues at 22,274 ft. The
/// peak deceleration isn't in the paper (`NAN`); from the entry interface to splashdown
/// about 20 minutes.
pub const ARTEMIS_I_ENTRY: crate::entry::ApolloEntry = crate::entry::ApolloEntry {
    name: "Artemis I",
    lat_deg: a1::EI_LAT_LON.0,
    lon_deg: a1::EI_LAT_LON.1,
    speed_ft_s: 36_062.66,
    gamma_deg: a1::EI_GAMMA_DEG,
    heading_deg: 4.654,
    splash: a1::SPLASH,
    max_g: f64::NAN,
    range_nmi: 3_176.65,
    duration_s: 1_200.0,
    miss_nmi: 2.1,
};

/// The crew module on its own, as it comes into the air: its mains and drogues, armed by
/// one press.
pub fn orion_cm_design() -> RocketDesign {
    let full = sls_design();
    let cm = full
        .parts
        .iter()
        .find(|p| p.part == part::CM)
        .expect("crew module")
        .clone();
    let drogue = full
        .parts
        .iter()
        .find(|p| p.part == part::DROGUES)
        .expect("drogues")
        .clone();
    let lift = Vec3::Y * cm.position.y;
    let mut cm = cm;
    cm.part = 0;
    cm.parent = None;
    cm.position -= lift;
    cm.stage = 0;
    let mut drogue = drogue;
    drogue.part = 1;
    drogue.parent = Some(0);
    drogue.position -= lift;
    drogue.stage = 0;
    RocketDesign {
        name: "Orion crew module".into(),
        parts: vec![cm, drogue],
        stages: Vec::new(),
    }
}

/// SLS and Orion on mobile launcher 1 at 39B, Artemis I.
///
/// Staging presses: core stage engine start; booster ignition and liftoff; booster
/// separation; fairings and abort tower; core stage separation (the ICPS's engine armed);
/// Orion's separation; Orion's main engine armed; crew module separation; parachutes.
pub fn sls_design() -> RocketDesign {
    use part::*;
    use sls as s;
    let mut parts = Vec::new();
    orion_parts(&mut parts, at::CM_BASE);
    let o = add(
        &mut parts,
        ORION_SEP,
        "Orion separation",
        "orion:hidden",
        PartKind::Decoupler,
        Some(ESM),
        [0.0, at::ESM_BASE - 0.05, 0.0],
        (2.5, 0.1, 50.0),
    );
    parts[o].decoupler = Some(DecouplerSpec {
        impulse_ns: 12_000.0,
        cut_parent: true,
    });
    parts[o].stage = 5;
    add(
        &mut parts,
        OSA,
        "Orion stage adapter",
        "sls:osa",
        PartKind::Structure,
        Some(ORION_SEP),
        [0.0, at::ICPS_TOP + 0.75, 0.0],
        (2.5, 1.5, s::OSA_KG),
    );
    let i = add(
        &mut parts,
        ICPS,
        "Interim cryogenic propulsion stage",
        "sls:icps",
        PartKind::Tank,
        Some(OSA),
        [0.0, 0.5 * (at::ICPS_BASE + at::ICPS_TOP), 0.0],
        (2.5, 13.7, s::ICPS_DRY_KG - 277.0),
    );
    parts[i].tank = Some(TankSpec::full(Propellant::Hydrolox, s::ICPS_PROPELLANT_KG));
    // Hydrazine attitude thrusters on the stage's aft skirt.
    parts[i].rcs = Some(RcsSpec {
        thrust_n: 600.0,
        nozzles: 12,
        isp_s: 230.0,
        propellant: Propellant::Monoprop,
    });
    let h = add(
        &mut parts,
        ICPS + 50,
        "ICPS hydrazine",
        "sls:hidden",
        PartKind::Tank,
        Some(ICPS),
        [0.0, at::ICPS_BASE + 1.5, 0.0],
        (0.4, 0.4, 10.0),
    );
    parts[h].tank = Some(TankSpec::full(Propellant::Monoprop, 300.0));
    let r = add(
        &mut parts,
        RL10,
        "RL10B-2",
        "sls:rl10",
        PartKind::Engine,
        Some(ICPS),
        [0.0, at::ICPS_BASE - 1.0, 0.0],
        (1.1, 4.2, 277.0),
    );
    parts[r].engine = Some(EngineSpec {
        thrust_vac_n: s::RL10_N,
        thrust_sl_n: 40_000.0,
        isp_vac_s: s::RL10_ISP_S,
        isp_sl_s: 200.0,
        gimbal_deg: 4.0,
        throttle_min: 1.0,
        propellant: Propellant::Hydrolox,
        ignitions: 3,
        spool_s: 2.0,
        axis: Vec3::Y,
        nozzle_radius_m: 1.07,
        nozzles: Vec::new(),
    });
    parts[r].stage = 4;
    let c = add(
        &mut parts,
        CORE_SEP,
        "Core stage separation",
        "sls:hidden",
        PartKind::Decoupler,
        Some(ICPS),
        [0.0, at::CORE_TOP + 0.2, 0.0],
        (2.5, 0.2, 100.0),
    );
    parts[c].decoupler = Some(DecouplerSpec {
        impulse_ns: 30_000.0,
        cut_parent: true,
    });
    parts[c].stage = 4;
    add(
        &mut parts,
        LVSA,
        "Launch vehicle stage adapter",
        "sls:lvsa",
        PartKind::Structure,
        Some(CORE_SEP),
        [0.0, 0.5 * (at::CORE_TOP + at::LVSA_TOP), 0.0],
        (s::CORE_RADIUS_M, at::LVSA_TOP - at::CORE_TOP, s::LVSA_KG),
    );
    let k = add(
        &mut parts,
        CORE,
        "Core stage",
        "sls:core",
        PartKind::Tank,
        Some(LVSA),
        [0.0, 0.5 * (at::CORE_BASE + at::CORE_TOP), 0.0],
        (
            s::CORE_RADIUS_M,
            s::CORE_LENGTH_M,
            s::CORE_DRY_KG - 4.0 * s::RS25_KG,
        ),
    );
    parts[k].tank = Some(TankSpec::full(Propellant::Hydrolox, s::CORE_PROPELLANT_KG));
    // Oxygen (six times the hydrogen's mass) in the forward tank: the full stage's centre
    // of mass is high.
    parts[k].mass_offset_m = Vec3::new(0.0, 10.0, 0.0);
    for (n, (x, z)) in [(1.6f32, 1.6f32), (-1.6, 1.6), (-1.6, -1.6), (1.6, -1.6)]
        .into_iter()
        .enumerate()
    {
        let e = add(
            &mut parts,
            RS25[n],
            "RS-25",
            "sls:rs25",
            PartKind::Engine,
            Some(CORE),
            [x, at::CORE_BASE - 1.2, z],
            (1.15, 4.3, s::RS25_KG),
        );
        parts[e].engine = Some(EngineSpec {
            thrust_vac_n: s::RS25_VAC_N,
            thrust_sl_n: s::RS25_SL_N,
            isp_vac_s: s::RS25_ISP_VAC_S,
            isp_sl_s: s::RS25_ISP_SL_S,
            gimbal_deg: 8.5,
            throttle_min: 0.67,
            propellant: Propellant::Hydrolox,
            ignitions: 1,
            spool_s: 3.0,
            axis: Vec3::Y,
            nozzle_radius_m: 1.15,
            nozzles: Vec::new(),
        });
        parts[e].stage = 0;
    }
    let flow = s::SRB_PROPELLANT_KG / s::SRB_BURN_S;
    let vac = flow * s::SRB_ISP_VAC_S * 9.806_65;
    for (n, side) in [1.0f32, -1.0].into_iter().enumerate() {
        let d = add(
            &mut parts,
            SRB_SEP[n],
            "Booster attach",
            "sls:hidden",
            PartKind::RadialDecoupler,
            Some(CORE),
            [side * (s::CORE_RADIUS_M + 0.3), 40.0, 0.0],
            (0.3, 1.0, 300.0),
        );
        parts[d].decoupler = Some(DecouplerSpec {
            impulse_ns: 1_000_000.0,
            cut_parent: true,
        });
        parts[d].stage = 2;
        let b = add(
            &mut parts,
            SRB[n],
            "Five-segment solid rocket booster",
            "sls:srb",
            PartKind::Booster,
            Some(SRB_SEP[n]),
            [side * at::SRB_X, 0.5 * s::SRB_LENGTH_M, 0.0],
            (s::SRB_RADIUS_M, s::SRB_LENGTH_M, s::SRB_DRY_KG),
        );
        parts[b].top_radius_m = 0.35;
        parts[b].tank = Some(TankSpec::full(Propellant::Solid, s::SRB_PROPELLANT_KG));
        parts[b].engine = Some(EngineSpec {
            thrust_vac_n: vac,
            thrust_sl_n: vac * s::SRB_ISP_SL_S / s::SRB_ISP_VAC_S,
            isp_vac_s: s::SRB_ISP_VAC_S,
            isp_sl_s: s::SRB_ISP_SL_S,
            gimbal_deg: 6.0,
            throttle_min: 1.0,
            propellant: Propellant::Solid,
            ignitions: 1,
            spool_s: 0.3,
            axis: Vec3::Y,
            nozzle_radius_m: 1.9,
            nozzles: Vec::new(),
        });
        parts[b].stage = 1;
    }
    let i = add(
        &mut parts,
        CLAMPS,
        "Hold-down posts",
        "sls:hidden",
        PartKind::LaunchClamp,
        Some(CORE),
        [0.0, 3.0, -4.5],
        (0.4, 3.0, 1.0),
    );
    parts[i].stage = 1;
    let event = |name: &str, activate: Vec<u32>| StageEvent {
        name: name.into(),
        activate,
    };
    let mut lit = SRB.to_vec();
    lit.push(CLAMPS);
    RocketDesign {
        name: "SLS and Orion, Artemis I".into(),
        parts,
        stages: vec![
            event("Core stage engine start", RS25.to_vec()),
            event("Booster ignition, liftoff", lit),
            event("Booster separation", SRB_SEP.to_vec()),
            event(
                "Fairings and launch abort system jettison",
                vec![FAIRINGS, LAS],
            ),
            event("Core stage separation, ICPS armed", vec![CORE_SEP, RL10]),
            event("Orion separation", vec![ORION_SEP]),
            event("Orion main engine armed", vec![OMS_E]),
            event("Crew module separation", vec![CM_SEP]),
            event("Parachutes", vec![DROGUES, CM]),
        ],
    }
}

/// The climb: heads up on the azimuth, the core stage's engines throttled through max-Q,
/// cut off on the way up from a 30 km low point to a 1,800 km high point (the core stage
/// falls back over the Pacific; the ICPS raises the low point at the high point).
pub fn sls_ascent() -> AscentGuidance {
    AscentGuidance {
        periapsis_m: a1::FIRST_ORBIT_M.0,
        apoapsis_m: a1::FIRST_ORBIT_M.1,
        cutoff_m: 157_000.0,
        azimuth_deg: a1::AZIMUTH_FLOWN_DEG as f32,
        kick_deg: 2.0,
        kick_speed_ms: 40.0,
        handover_gamma_deg: 25.0,
        max_accel_g: 3.5,
        max_q_pa: 33_000.0,
        release_twr: 1.1,
        tower_clear_m: 120.0,
        guided_from_press: Some(2),
        ignition_hold_s: 6.4,
        ..AscentGuidance::circular(200_000.0, a1::AZIMUTH_FLOWN_DEG as f32)
    }
}
