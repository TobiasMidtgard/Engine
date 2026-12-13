//! A day of talking to the ground: the craft flown for 24 hours round its orbit while the
//! Earth turns under it, linked whenever a station of the chosen network can see it.
//!
//! - Networks, at their real sites: near-Earth ground stations (11.3 m dishes, like NASA's
//!   Near Space Network and its commercial partners, from Svalbard to McMurdo, plus three
//!   1 m optical telescopes for laser terminals); three relay satellites in geostationary
//!   orbit (4.9 m dishes, like TDRS at 41° W, 174° W and 85° E); and the Deep Space Network
//!   (34 m dishes at Goldstone, Madrid and Canberra, and Palomar's 5 m telescope for lasers).
//! - A station sees the craft above its elevation mask (10°, 20° for telescopes). A relay sees
//!   it while the line between them clears the Earth and 100 km of air. Behind the Moon or
//!   Mars, as seen from the Earth, nothing hears it.
//! - The link is Friis, as in [`super::systems`], against the station's own dish and system
//!   noise (11.3 m: 150 / 200 / 250 K at S / X / Ka; 34 m cryogenic: 25 / 25 / 35 K;
//!   relays 600 / 700 / 800 K), 2 dB of losses, Eb/N0 2.5 dB and 3 dB of margin. Lasers count
//!   photons, 12 a bit, through 30 % optics; clouds close an optical site for 3 hours about
//!   a third of the time. A relay forwards at most 600 Mb/s.

use std::f64::consts::PI;

use super::catalog::PartKind;
use super::resolve::Placed;
use super::systems::Antenna;

const DEG: f64 = PI / 180.0;
const C: f64 = 299_792_458.0;
const BOLTZMANN_DB: f64 = -228.6;
const R_EARTH: f64 = 6_371_000.0;
const MU_EARTH: f64 = 3.986_004_418e14;
/// The Earth's turn, rad/s (a sidereal day).
const OMEGA: f64 = 7.292_115_9e-5;
const GEO_M: f64 = 42_164_170.0;
/// The simulated day and its step, s.
pub const DAY_S: f64 = 86_400.0;
pub const STEP_S: f64 = 30.0;

/// A ground station or relay satellite.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Station {
    pub name: &'static str,
    /// Degrees north and east (a relay: the longitude it hangs over).
    pub lat: f64,
    pub lon: f64,
    /// Dish or telescope aperture, m.
    pub dish_m: f32,
    pub optical: bool,
    pub relay: bool,
}

const fn site(name: &'static str, lat: f64, lon: f64, dish_m: f32) -> Station {
    Station {
        name,
        lat,
        lon,
        dish_m,
        optical: false,
        relay: false,
    }
}

const fn scope(name: &'static str, lat: f64, lon: f64, dish_m: f32) -> Station {
    Station {
        name,
        lat,
        lon,
        dish_m,
        optical: true,
        relay: false,
    }
}

const fn relay(name: &'static str, lon: f64, dish_m: f32, optical: bool) -> Station {
    Station {
        name,
        lat: 0.0,
        lon,
        dish_m,
        optical,
        relay: true,
    }
}

pub const GROUND: [Station; 15] = [
    site("Svalbard", 78.23, 15.41, 11.3),
    site("Kiruna", 67.86, 20.96, 11.3),
    site("Fairbanks", 64.86, -147.85, 11.3),
    site("Wallops", 37.92, -75.48, 11.3),
    site("White Sands", 32.50, -106.61, 11.3),
    site("Hawaii", 19.01, -155.67, 11.3),
    site("Singapore", 1.40, 103.83, 11.3),
    site("Hartebeesthoek", -25.89, 27.69, 11.3),
    site("Dongara", -29.05, 115.35, 11.3),
    site("Santiago", -33.15, -70.67, 11.3),
    site("Troll", -72.01, 2.54, 11.3),
    site("McMurdo", -77.84, 166.67, 11.3),
    scope("Table Mountain", 34.38, -117.68, 1.0),
    scope("Haleakala", 20.71, -156.26, 1.0),
    scope("Tenerife", 28.30, -16.51, 1.0),
];

pub const RELAYS: [Station; 6] = [
    relay("Relay over 41° W", -41.0, 4.9, false),
    relay("Relay over 174° W", -174.0, 4.9, false),
    relay("Relay over 85° E", 85.0, 4.9, false),
    relay("Laser relay over 41° W", -41.0, 0.25, true),
    relay("Laser relay over 174° W", -174.0, 0.25, true),
    relay("Laser relay over 85° E", 85.0, 0.25, true),
];

pub const DEEP_SPACE: [Station; 4] = [
    site("Goldstone", 35.43, -116.89, 34.0),
    site("Madrid", 40.43, -4.25, 34.0),
    site("Canberra", -35.40, 148.98, 34.0),
    scope("Palomar", 33.36, -116.86, 5.0),
];

pub const NETWORKS: [&str; 3] = ["Ground stations", "Relay satellites", "Deep Space Network"];

pub fn network(i: usize) -> &'static [Station] {
    match i {
        0 => &GROUND,
        1 => &RELAYS,
        _ => &DEEP_SPACE,
    }
}

/// System noise by band (S, X, Ka), K.
fn t_sys(net: usize, band: usize) -> f64 {
    let t = match net {
        0 => [150.0, 200.0, 250.0],
        1 => [600.0, 700.0, 800.0],
        _ => [25.0, 25.0, 35.0],
    };
    t[band.min(2)]
}

/// Where the craft flies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CommsCase {
    pub name: &'static str,
    pub alt_m: f64,
    pub incl_deg: f64,
    /// Round the Earth (`None`), or round a body this far off: (name, distance m, radius m,
    /// μ m³/s²).
    pub far: Option<(&'static str, f64, f64, f64)>,
}

pub const CASES: [CommsCase; 5] = [
    CommsCase {
        name: "Station orbit · 420 km, 51.6°",
        alt_m: 420e3,
        incl_deg: 51.6,
        far: None,
    },
    CommsCase {
        name: "Polar sun-synchronous · 700 km",
        alt_m: 700e3,
        incl_deg: 98.2,
        far: None,
    },
    CommsCase {
        name: "Geostationary · over 75° W",
        alt_m: GEO_M - R_EARTH,
        incl_deg: 0.0,
        far: None,
    },
    CommsCase {
        name: "Low lunar orbit · 100 km",
        alt_m: 100e3,
        incl_deg: 90.0,
        far: Some(("Moon", 3.844e8, 1.7374e6, 4.904_87e12)),
    },
    CommsCase {
        name: "Low Mars orbit · 300 km",
        alt_m: 300e3,
        incl_deg: 93.0,
        far: Some(("Mars", 2.25e11, 3.3895e6, 4.282_837e13)),
    },
];

/// One step of the day.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    pub t: f32,
    /// The point on the Earth under the craft (far cases: under the body), degrees.
    pub lat: f32,
    pub lon: f32,
    pub bps: f64,
    /// The station or relay carrying the link.
    pub via: Option<u8>,
    /// Behind the body it orbits, as seen from the Earth.
    pub hidden: bool,
    /// An optical site could see it but clouds were in the way.
    pub clouded: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CommsDay {
    pub case: CommsCase,
    pub network: usize,
    pub stations: &'static [Station],
    pub samples: Vec<Sample>,
    /// Seconds each station carried the link.
    pub per_station_s: Vec<f32>,
    pub data_bits: f64,
    pub contact_s: f32,
    /// Separate contacts (passes).
    pub contacts: usize,
    pub longest_gap_s: f32,
    /// One-way light time while linked, s.
    pub delay_s: (f32, f32),
    pub best_bps: f64,
    pub antennas: usize,
    pub period_s: f32,
    /// How far from a station (or relay) the craft may be and still be heard, degrees of
    /// arc across the Earth; far cases: how far from a station the body's sub-point may be.
    pub reach_deg: Vec<f32>,
    pub note: Option<&'static str>,
}

impl CommsDay {
    pub fn contact_share(&self) -> f32 {
        self.contact_s / DAY_S as f32
    }
}

/// One step's rate through one station from `d_m`.
pub fn rate(a: &Antenna, net: usize, st: &Station, d_m: f64) -> f64 {
    if (a.kind == 3) != st.optical {
        return 0.0;
    }
    let cap = if st.relay { 6.0e8 } else { 2.0e9 };
    if a.kind == 3 {
        let lambda = 1.55e-6;
        let gr = (PI * st.dish_m as f64 / lambda).powi(2);
        let gt = 10f64.powf(a.gain_dbi as f64 / 10.0);
        let space = (lambda / (4.0 * PI * d_m)).powi(2);
        let pr = a.power_w as f64 * gt * gr * space * 0.3;
        let photon = 6.626e-34 * C / lambda;
        return (pr / photon / 12.0).min(cap);
    }
    let band = if a.frequency < 4.0e9 {
        0
    } else if a.frequency < 20.0e9 {
        1
    } else {
        2
    };
    let lambda = C / a.frequency;
    let g_rx = 0.6 * (PI * st.dish_m as f64 / lambda).powi(2);
    let gt_db = 10.0 * g_rx.log10() - 10.0 * t_sys(net, band).log10();
    let fspl = 20.0 * (4.0 * PI * d_m / lambda).log10();
    let eirp = 10.0 * (a.power_w.max(1e-3) as f64).log10() + a.gain_dbi as f64;
    let pr_n0 = eirp + gt_db - fspl - BOLTZMANN_DB - 2.0;
    10f64.powf((pr_n0 - 2.5 - 3.0) / 10.0).min(cap.min(1.5e9))
}

type V = [f64; 3];

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn len(a: V) -> f64 {
    dot(a, a).sqrt()
}

/// Ground site at time `t`, Earth-centred inertial (z north), m.
fn site_at(st: &Station, t: f64) -> V {
    let (la, lo) = (st.lat * DEG, st.lon * DEG + OMEGA * t);
    [
        R_EARTH * la.cos() * lo.cos(),
        R_EARTH * la.cos() * lo.sin(),
        R_EARTH * la.sin(),
    ]
}

fn relay_at(st: &Station, t: f64) -> V {
    let lo = st.lon * DEG + OMEGA * t;
    [GEO_M * lo.cos(), GEO_M * lo.sin(), 0.0]
}

/// Whether the segment `a`–`b` clears a sphere of `r` round the origin.
fn clears(a: V, b: V, r: f64) -> bool {
    let d = sub(b, a);
    let t = (-dot(a, d) / dot(d, d).max(1e-9)).clamp(0.0, 1.0);
    len([a[0] + d[0] * t, a[1] + d[1] * t, a[2] + d[2] * t]) > r
}

fn wrap(deg: f64) -> f64 {
    (deg + 540.0).rem_euclid(360.0) - 180.0
}

/// A small deterministic hash: whether clouds cover optical site `i` in block `b`.
fn cloudy(i: usize, b: usize) -> bool {
    let h = (i as u64 + 1)
        .wrapping_mul(0x9e37_79b9_7f4a_7c15)
        .wrapping_add((b as u64 + 7).wrapping_mul(0xbf58_476d_1ce4_e5b9));
    (h ^ (h >> 29)).wrapping_mul(0x94d0_49bb_1331_11eb) >> 40 & 1023 < 350
}

/// The craft's antennas (each symmetry copy counts).
pub fn antennas(placed: &[Placed]) -> Vec<Antenna> {
    placed
        .iter()
        .filter(|p| p.kind == PartKind::Antenna && p.params.enabled)
        .map(|p| Antenna::of(&p.params))
        .collect()
}

/// Fly the day.
pub fn simulate(placed: &[Placed], case: &CommsCase, net: usize) -> CommsDay {
    let ants = antennas(placed);
    let stations = network(net);
    let mask = |st: &Station| if st.optical { 20.0 * DEG } else { 10.0 * DEG };
    let (mu, r_body) = case.far.map_or((MU_EARTH, R_EARTH), |f| (f.3, f.2));
    let a = r_body + case.alt_m;
    let n = (mu / (a * a * a)).sqrt();
    let period = std::f64::consts::TAU / n;
    let incl = case.incl_deg * DEG;
    // A geostationary craft starts over its longitude.
    let u0 = if case.far.is_none() && case.incl_deg == 0.0 {
        -75.0 * DEG
    } else {
        0.0
    };
    let mut note = None;
    if ants.is_empty() {
        note = Some("No antenna aboard: add one from the Comms parts.");
    } else if net == 1 && case.far.is_some() {
        note = Some("The relay satellites circle the Earth: out here only the ground hears it.");
    } else if ants.iter().all(|x| x.kind == 3) && !stations.iter().any(|s| s.optical) {
        note = Some("A laser terminal needs a telescope on the other end.");
    }
    let reach_deg: Vec<f32> = stations
        .iter()
        .map(|st| {
            let deg = if st.relay {
                let air = R_EARTH + 100e3;
                ((air / a).min(1.0).acos() + (air / GEO_M).acos()) / DEG
            } else if case.far.is_some() {
                90.0 - mask(st) / DEG
            } else {
                let e = mask(st);
                ((R_EARTH * e.cos() / a).acos() - e) / DEG
            };
            deg as f32
        })
        .collect();

    let steps = (DAY_S / STEP_S) as usize;
    let mut out = CommsDay {
        case: *case,
        network: net,
        stations,
        samples: Vec::with_capacity(steps),
        per_station_s: vec![0.0; stations.len()],
        data_bits: 0.0,
        contact_s: 0.0,
        contacts: 0,
        longest_gap_s: 0.0,
        delay_s: (f32::MAX, 0.0),
        best_bps: 0.0,
        antennas: ants.len(),
        period_s: period as f32,
        reach_deg,
        note,
    };
    let mut gap = 0.0f32;
    let mut was = false;
    for k in 0..steps {
        let t = k as f64 * STEP_S;
        let u = u0 + n * t;
        let (pos, hidden, lat, lon) = match case.far {
            None => {
                let p = [
                    a * u.cos(),
                    a * u.sin() * incl.cos(),
                    a * u.sin() * incl.sin(),
                ];
                let lat = (p[2] / a).asin() / DEG;
                let lon = wrap((p[1].atan2(p[0]) - OMEGA * t) / DEG);
                (p, false, lat, lon)
            }
            Some((_, dist, rb, _)) => {
                // Polar, edge-on to the Earth: the worst case, hidden once an orbit.
                let rel = [a * u.cos(), 0.0, a * u.sin()];
                let hidden = rel[0] > 0.0 && (rel[1] * rel[1] + rel[2] * rel[2]).sqrt() < rb;
                let p = [dist + rel[0], rel[1], rel[2]];
                (p, hidden, 0.0, wrap(-OMEGA * t / DEG))
            }
        };
        let mut best = (0.0f64, None, f64::MAX);
        let mut clouded = false;
        if !hidden && !(net == 1 && case.far.is_some()) {
            for (i, st) in stations.iter().enumerate() {
                let (from, seen) = if st.relay {
                    let r = relay_at(st, t);
                    (r, clears(pos, r, R_EARTH + 100e3))
                } else {
                    let s = site_at(st, t);
                    let d = sub(pos, s);
                    let el = (dot(d, s) / (len(d) * R_EARTH)).asin();
                    (s, el >= mask(st))
                };
                if !seen {
                    continue;
                }
                let d = len(sub(pos, from));
                let bps = ants.iter().map(|x| rate(x, net, st, d)).fold(0.0, f64::max);
                if bps <= 0.0 {
                    continue;
                }
                if st.optical && !st.relay && cloudy(i, (t / 10_800.0) as usize) {
                    clouded = true;
                    continue;
                }
                if bps > best.0 {
                    best = (bps, Some(i as u8), d);
                }
            }
        }
        let on = best.0 > 1.0;
        if on {
            let i = best.1.unwrap_or(0) as usize;
            out.per_station_s[i] += STEP_S as f32;
            out.data_bits += best.0 * STEP_S;
            out.contact_s += STEP_S as f32;
            out.best_bps = out.best_bps.max(best.0);
            let lt = (best.2 / C) as f32;
            out.delay_s = (out.delay_s.0.min(lt), out.delay_s.1.max(lt));
            if !was {
                out.contacts += 1;
            }
            gap = 0.0;
        } else {
            gap += STEP_S as f32;
            out.longest_gap_s = out.longest_gap_s.max(gap);
        }
        was = on;
        out.samples.push(Sample {
            t: t as f32,
            lat: lat as f32,
            lon: lon as f32,
            bps: if on { best.0 } else { 0.0 },
            via: if on { best.1 } else { None },
            hidden,
            clouded: clouded && !on,
        });
    }
    if out.delay_s.0 == f32::MAX {
        out.delay_s = (0.0, 0.0);
    }
    out
}

/// Fixed format for a day's data.
pub fn fmt_bytes(bits: f64) -> String {
    let b = bits / 8.0;
    if b >= 1.0e12 {
        format!("{:.1} TB", b / 1.0e12)
    } else if b >= 1.0e9 {
        format!("{:.1} GB", b / 1.0e9)
    } else if b >= 1.0e6 {
        format!("{:.0} MB", b / 1.0e6)
    } else if b >= 1.0e3 {
        format!("{:.0} kB", b / 1.0e3)
    } else {
        "nothing".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::{presets, resolve};

    fn craft_with(kind: f32, band: f32, d: f32, w: f32) -> Vec<Placed> {
        let mut design = presets::all()
            .into_iter()
            .find(|(n, _)| *n == "orbital_station")
            .unwrap()
            .1;
        for p in design.parts.iter_mut() {
            if p.part == PartKind::Antenna {
                p.set("kind", kind);
                p.set("band", band);
                p.set("diameter", d);
                p.set("power_w", w);
            }
        }
        resolve::resolve(&design)
    }

    #[test]
    fn a_low_orbit_hears_ground_stations_in_short_passes_and_relays_almost_always() {
        let craft = craft_with(1.0, 1.0, 1.0, 20.0);
        let g = simulate(&craft, &CASES[0], 0);
        assert!(g.note.is_none(), "{:?}", g.note);
        // Passes of a few minutes over a handful of sites: a minority of the day.
        assert!(g.contacts >= 10, "{} contacts", g.contacts);
        assert!(
            g.contact_share() > 0.05 && g.contact_share() < 0.6,
            "{}",
            g.contact_share()
        );
        assert!(g.longest_gap_s > 600.0);
        let r = simulate(&craft, &CASES[0], 1);
        assert!(r.contact_share() > 0.9, "relays {}", r.contact_share());
        assert!(r.data_bits > g.data_bits);
        // Light time from low orbit is milliseconds.
        assert!(g.delay_s.1 < 0.02);
    }

    #[test]
    fn the_far_side_goes_quiet_and_mars_is_minutes_away() {
        let craft = craft_with(1.0, 1.0, 2.0, 40.0);
        let moon = simulate(&craft, &CASES[3], 2);
        assert!(moon.samples.iter().any(|s| s.hidden));
        let hidden =
            moon.samples.iter().filter(|s| s.hidden).count() as f32 / moon.samples.len() as f32;
        // A 100 km polar orbit spends about 40 % of each orbit behind the Moon.
        assert!(hidden > 0.3 && hidden < 0.5, "{hidden}");
        assert!((moon.delay_s.1 - 1.28).abs() < 0.05, "{:?}", moon.delay_s);
        let mars = simulate(&craft, &CASES[4], 2);
        assert!(mars.delay_s.0 > 700.0 && mars.delay_s.0 < 800.0);
        assert!(mars.best_bps > 1.0e3 && mars.best_bps < moon.best_bps);
        // Relays don't reach Mars.
        assert!(simulate(&craft, &CASES[4], 1).note.is_some());
    }
}
