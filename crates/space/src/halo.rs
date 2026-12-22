//! The Sun–Earth L2 point and the orbits round it, as James Webb flies one: where the point
//! is, the frame that turns with Earth round the Sun (where L2 holds still), and the burns that
//! put a path onto an orbit round it and keep it there.
//!
//! An orbit round L2 is unstable: left alone, a path near it drifts off toward the Sun or out
//! of the frame within months (the drift grows about tenfold a month). A halo orbit that closes
//! on itself crosses the plane through the Sun and Earth square (its speed across it, and along
//! the Sun line, nought there): [`push_to_cross`] squares a rough guess into one. Holding it is
//! done the way Webb's is: each burn along the Sun line is the one between the pushes whose
//! paths stray back toward Earth and those that stray away ([`balance_push`],
//! [`station_keeping`]); a few cm/s every three weeks keeps it on station, every burn away from
//! the Sun. [`insertion_push`] plans the burn before the last correction so that the last one
//! is a set size.
//!
//! The paths are flown with the rails' own integrator (every body pulling: the Sun, the
//! eccentric Earth, the Moon), so a planned burn is the one the rails will see work.
//!
//! The turning frame: origin at the small body (Earth), `x` from the Sun through it (out
//! toward L2), `z` along its orbit's angular momentum, `y` completing the set (the way Earth
//! goes). Positions in it are relative to the small body; velocities as seen turning with it.

use engine_core::math::DVec3;

use crate::CelestialBody;
use crate::nbody::Coast;
use crate::rails::{Body, table_of};

/// Distance of the L2 point beyond the small of two bodies `d` apart (pulls `mu_big` and
/// `mu_small`), on the line from the big one through it, m: where the two pulls and the turn
/// round their common centre balance (the restricted three-body problem's collinear point,
/// by Newton's method from Hill's approximation).
pub fn l2_distance(mu_big: f64, mu_small: f64, d: f64) -> f64 {
    let m = mu_big + mu_small;
    let w2 = m / d.powi(3);
    // The small body's distance from the common centre.
    let rs = d * mu_big / m;
    let f = |x: f64| w2 * (rs + x) - mu_big / (d + x).powi(2) - mu_small / (x * x);
    let df = |x: f64| w2 + 2.0 * mu_big / (d + x).powi(3) + 2.0 * mu_small / x.powi(3);
    let mut x = d * (mu_small / (3.0 * mu_big)).cbrt();
    for _ in 0..50 {
        let step = f(x) / df(x);
        x -= step;
        if step.abs() < 1e-6 {
            break;
        }
    }
    x
}

/// The frame turning with `bodies[small]` round its parent at one moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turning {
    pub t: f64,
    /// The small body's place and velocity against its parent (inertial axes).
    pub r: DVec3,
    pub v: DVec3,
    /// The frame's axes (inertial, unit).
    pub x: DVec3,
    pub y: DVec3,
    pub z: DVec3,
    /// Its rate of turn (inertial, rad/s).
    pub spin: DVec3,
    /// The L2 point's distance out along `x`, m (for the bodies' distance now).
    pub l2: f64,
}

impl Turning {
    /// The frame of `bodies[small]` (a planet) round its parent at `t`.
    pub fn of(bodies: &[CelestialBody], small: usize, t: f64) -> Option<Self> {
        let b = &bodies[small];
        let parent = b.parent.as_deref()?;
        let big = bodies.iter().find(|x| x.name == parent)?;
        let (r, v) = b.orbit.state_at(big.mu + b.mu, t);
        Some(Self::from_state(r, v, big.mu, b.mu, t))
    }

    fn from_state(r: DVec3, v: DVec3, mu_big: f64, mu_small: f64, t: f64) -> Self {
        let h = r.cross(v);
        let x = r.normalize();
        let z = h.normalize();
        let y = z.cross(x);
        Self {
            t,
            r,
            v,
            x,
            y,
            z,
            spin: h / r.length_squared(),
            l2: l2_distance(mu_big, mu_small, r.length()),
        }
    }

    /// A place and velocity against the small body (inertial axes) as the turning frame has
    /// them: components along its axes, the velocity as seen turning with it.
    pub fn to_turning(&self, r: DVec3, v: DVec3) -> (DVec3, DVec3) {
        let w = v - self.spin.cross(r);
        (self.comp(r), self.comp(w))
    }

    /// Back from the turning frame to a place and velocity against the small body.
    pub fn from_turning(&self, r: DVec3, v: DVec3) -> (DVec3, DVec3) {
        let ri = self.axes(r);
        (ri, self.axes(v) + self.spin.cross(ri))
    }

    /// Components along the frame's axes.
    pub fn comp(&self, a: DVec3) -> DVec3 {
        DVec3::new(a.dot(self.x), a.dot(self.y), a.dot(self.z))
    }

    /// Inertial vector of turning-frame components.
    pub fn axes(&self, c: DVec3) -> DVec3 {
        self.x * c.x + self.y * c.y + self.z * c.z
    }

    /// Where the L2 point is against the small body (inertial axes).
    pub fn l2_point(&self) -> DVec3 {
        self.x * self.l2
    }
}

/// A crossing of the plane through the Sun and Earth (the turning frame's `y = 0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crossing {
    pub t: f64,
    /// Place and velocity in the turning frame (relative to the small body).
    pub r: DVec3,
    pub v: DVec3,
    /// The place against the L2 point (turning frame), m.
    pub from_l2: DVec3,
}

/// A path coasting through every body's pull, read against the small body.
#[derive(Clone)]
struct Track<'a> {
    table: &'a [Body],
    bodies: &'a [CelestialBody],
    small: usize,
    coast: Coast,
}

/// Place and velocity of `table[i]` against the root of its family (inertial axes).
fn from_root(table: &[Body], i: usize, t: f64) -> (DVec3, DVec3) {
    let mut r = DVec3::ZERO;
    let mut v = DVec3::ZERO;
    let mut k = i;
    while let Some(p) = table[k].parent {
        let (a, b) = table[k].relative(table[p].mu, t);
        r += a;
        v += b;
        k = p;
    }
    (r, v)
}

impl<'a> Track<'a> {
    /// State against the small body at `t` (the coast has been advanced to `t`).
    fn state(&self, t: f64) -> (DVec3, DVec3) {
        let (r, v) = self.coast.state(t);
        if self.coast.body == self.small {
            return (r, v);
        }
        let (rb, vb) = from_root(self.table, self.coast.body, t);
        let (rs, vs) = from_root(self.table, self.small, t);
        (r + rb - rs, v + vb - vs)
    }

    /// Coasts to `t`; false if it came down on a body.
    fn to(&mut self, t: f64) -> bool {
        let mut handoffs = 0;
        self.coast.advance(self.table, t, &mut handoffs).is_none()
    }

    /// The turning frame's `y` of the path at `t` (coasted there).
    fn side(&self, t: f64) -> Option<f64> {
        let f = Turning::of(self.bodies, self.small, t)?;
        Some(self.state(t).0.dot(f.y))
    }
}

/// The rails' table and a coast from `r`, `v` against `bodies[body]` at `t`.
fn track<'a>(
    table: &'a [Body],
    bodies: &'a [CelestialBody],
    small: usize,
    body: usize,
    r: DVec3,
    v: DVec3,
    t: f64,
) -> Track<'a> {
    Track {
        table,
        bodies,
        small,
        coast: start(table, body, r, v, t),
    }
}

/// A coast from `r`, `v` against `table[body]` at `t`, around the body whose sphere of
/// influence it is in (moved out to the parent's while outside the body's).
fn start(table: &[Body], body: usize, r: DVec3, v: DVec3, t: f64) -> Coast {
    let (mut b, mut r, mut v) = (body, r, v);
    while r.length() > table[b].soi
        && let Some(p) = table[b].parent
    {
        let (a, w) = table[b].relative(table[p].mu, t);
        (b, r, v) = (p, r + a, v + w);
    }
    Coast::start(table, b, r, v, t)
}

/// How often a coast is looked at for a crossing, s (a quarter day: an orbit round L2 crosses
/// twice in about six months, a path from Earth once in about a month).
const LOOK_S: f64 = 21_600.0;

/// How far along the Sun line a path may stray from L2 before it counts as gone (out beyond
/// it, or back in toward Earth), m: past the orbits round it (they reach some 300 000 km along
/// the line, Webb's 800 000 km across it), short of Earth. Across the line, two and a half
/// times as far.
pub const STRAY_M: f64 = 0.7e9;

/// What became of a coast looked at for a crossing.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Fate {
    Crossed(Crossing),
    /// Strayed from L2 first: out beyond it (+1) or back in (-1).
    Strayed(f64),
    /// Neither in the time given, or came down on a body.
    Lost,
}

/// What [`fate`] looks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Look {
    Crossing,
    Stray,
}

fn fate(mut tr: Track<'_>, t0: f64, after: f64, within: f64, look: Look) -> Fate {
    let mut t = t0;
    let mut prev: Option<f64> = None;
    let end = t0 + within;
    while t < end {
        let next = (t + LOOK_S).min(end);
        let before = tr.clone();
        if !tr.to(next) {
            return Fate::Lost;
        }
        let Some(f) = Turning::of(tr.bodies, tr.small, next) else {
            return Fate::Lost;
        };
        let here = f.comp(tr.state(next).0);
        let y = here.y;
        if look == Look::Crossing
            && let Some(p) = prev
            && next > t0 + after
            && (p < 0.0) != (y < 0.0)
        {
            // Bisect between `t` and `next` from the coast at `t`.
            let (mut lo, mut hi) = (t, next);
            let mut base = before;
            let below = p < 0.0;
            for _ in 0..40 {
                if hi - lo < 1e-3 {
                    break;
                }
                let mid = 0.5 * (lo + hi);
                let mut probe = base.clone();
                if !probe.to(mid) {
                    return Fate::Lost;
                }
                let Some(ym) = probe.side(mid) else {
                    return Fate::Lost;
                };
                if (ym < 0.0) == below {
                    lo = mid;
                    base = probe;
                } else {
                    hi = mid;
                }
            }
            let mut at = base;
            at.to(hi);
            let Some(f) = Turning::of(tr.bodies, tr.small, hi) else {
                return Fate::Lost;
            };
            let (r, v) = at.state(hi);
            let (rr, vr) = f.to_turning(r, v);
            return Fate::Crossed(Crossing {
                t: hi,
                r: rr,
                v: vr,
                from_l2: rr - DVec3::X * f.l2,
            });
        }
        if look == Look::Stray && next > t0 + after {
            let off = here - DVec3::X * f.l2;
            if off.x.abs() > STRAY_M || off.y.abs() > 2.5 * STRAY_M {
                return Fate::Strayed(off.x.signum());
            }
        }
        prev = Some(y);
        t = next;
    }
    Fate::Lost
}

fn first_crossing(tr: Track<'_>, t0: f64, after: f64, within: f64) -> Option<Crossing> {
    match fate(tr, t0, after, within, Look::Crossing) {
        Fate::Crossed(c) => Some(c),
        _ => None,
    }
}

/// The first crossing of the Sun–Earth plane (the turning frame of `bodies[small]`'s `y = 0`)
/// at least `after` seconds and at most `within` seconds after `t`, of a path coasting from
/// `r`, `v` against `bodies[body]` at `t`. `None` if there is none (or it came down on a body).
#[allow(clippy::too_many_arguments)]
pub fn next_crossing(
    bodies: &[CelestialBody],
    small: usize,
    body: usize,
    r: DVec3,
    v: DVec3,
    t: f64,
    after: f64,
    within: f64,
) -> Option<Crossing> {
    let table = table_of(bodies, t);
    first_crossing(
        track(&table, bodies, small, body, r, v, t),
        t,
        after,
        within,
    )
}

/// What a burn aims a crossing for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Square {
    /// Its velocity along the Sun line nought (`vx`): an orbit round L2 kept on station.
    SunLine,
    /// Its velocity along the Sun line and across the plane of Earth's orbit nought (`vx`,
    /// `vz`): the crossing of a halo orbit, which closes on itself.
    Halo,
}

/// A burn found by [`push_to_cross`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Push {
    /// The velocity change, inertial axes, m/s.
    pub dv: DVec3,
    /// The crossing it makes.
    pub crossing: Crossing,
    /// The crossing as the path went without it.
    pub before: Crossing,
}

fn solve(a: &[[f64; 3]], b: &[f64]) -> Option<Vec<f64>> {
    // Gaussian elimination with partial pivoting on an n×n system (n ≤ 3).
    let n = b.len();
    let mut m: Vec<Vec<f64>> = (0..n)
        .map(|i| {
            let mut row = a[i][..n].to_vec();
            row.push(b[i]);
            row
        })
        .collect();
    for c in 0..n {
        let p = (c..n).max_by(|&i, &j| m[i][c].abs().total_cmp(&m[j][c].abs()))?;
        if m[p][c].abs() < 1e-300 {
            return None;
        }
        m.swap(c, p);
        let pivot = m[c].clone();
        for (i, row) in m.iter_mut().enumerate() {
            if i != c {
                let k = row[c] / pivot[c];
                for (x, p) in row.iter_mut().zip(&pivot).skip(c) {
                    *x -= k * p;
                }
            }
        }
    }
    Some((0..n).map(|i| m[i][n] / m[i][i]).collect())
}

/// The smallest burn at `t` (velocity change along the span of `dirs`, inertial unit vectors,
/// one to three) on a path coasting from `r`, `v` against `bodies[body]` that makes its first
/// crossing of the Sun–Earth plane from `after` to `within` seconds on square as `square`
/// says: Newton's method on the crossing's misses, the slopes by finite differences, the
/// smallest burn when there are more directions than misses. Velocities converge to `tol`
/// m/s. `None` when the crossing is lost or the method does not settle.
#[allow(clippy::too_many_arguments)]
pub fn push_to_cross(
    bodies: &[CelestialBody],
    small: usize,
    body: usize,
    r: DVec3,
    v: DVec3,
    t: f64,
    dirs: &[DVec3],
    square: Square,
    after: f64,
    within: f64,
    tol: f64,
) -> Option<Push> {
    let table = table_of(bodies, t);
    let cross = |k: &[f64]| -> Option<Crossing> {
        let dv = dirs.iter().zip(k).map(|(d, s)| *d * *s).sum::<DVec3>();
        first_crossing(
            track(&table, bodies, small, body, r, v + dv, t),
            t,
            after,
            within,
        )
    };
    let miss = |c: &Crossing| -> Vec<f64> {
        match square {
            Square::SunLine => vec![c.v.x],
            Square::Halo => vec![c.v.x, c.v.z],
        }
    };
    let n = dirs.len().min(3);
    let mut k = vec![0.0; n];
    let before = cross(&k)?;
    let mut c = before;
    for _ in 0..20 {
        let f = miss(&c);
        if f.iter().all(|x| x.abs() <= tol) {
            let dv = dirs.iter().zip(&k).map(|(d, s)| *d * *s).sum::<DVec3>();
            return Some(Push {
                dv,
                crossing: c,
                before,
            });
        }
        // Slopes of the misses against each direction.
        let h = 1e-3;
        let mut jac = vec![vec![0.0; n]; f.len()];
        for j in 0..n {
            let mut kk = k.clone();
            kk[j] += h;
            let cj = cross(&kk)?;
            let fj = miss(&cj);
            for i in 0..f.len() {
                jac[i][j] = (fj[i] - f[i]) / h;
            }
        }
        // The step: least squares when over-determined, smallest when under-determined.
        let m = f.len();
        let step: Vec<f64> = if n <= m {
            // (JᵀJ) s = -Jᵀ f
            let mut a = [[0.0; 3]; 3];
            let mut b = vec![0.0; n];
            for p in 0..n {
                for q in 0..n {
                    a[p][q] = (0..m).map(|i| jac[i][p] * jac[i][q]).sum();
                }
                b[p] = -(0..m).map(|i| jac[i][p] * f[i]).sum::<f64>();
            }
            solve(&a, &b)?
        } else {
            // s = -Jᵀ (J Jᵀ)⁻¹ f
            let mut a = [[0.0; 3]; 3];
            for p in 0..m {
                for q in 0..m {
                    a[p][q] = (0..n).map(|j| jac[p][j] * jac[q][j]).sum();
                }
            }
            let y = solve(&a, &f.iter().map(|x| -x).collect::<Vec<_>>())?;
            (0..n)
                .map(|j| (0..m).map(|i| jac[i][j] * y[i]).sum())
                .collect()
        };
        // Damped: never more than doubles the burn, so a far guess walks in.
        let size = k.iter().map(|x| x * x).sum::<f64>().sqrt();
        let len = step.iter().map(|x| x * x).sum::<f64>().sqrt();
        let cap = (2.0 * size).max(5.0);
        let scale = if len > cap { cap / len } else { 1.0 };
        let mut tried = 0;
        let mut s = scale;
        loop {
            let kk: Vec<f64> = k.iter().zip(&step).map(|(a, b)| a + b * s).collect();
            if let Some(cn) = cross(&kk) {
                let fnew = miss(&cn);
                let old: f64 = f.iter().map(|x| x * x).sum();
                let new: f64 = fnew.iter().map(|x| x * x).sum();
                if new < old || tried >= 6 {
                    k = kk;
                    c = cn;
                    break;
                }
            }
            tried += 1;
            s *= 0.5;
            if tried > 8 {
                return None;
            }
        }
    }
    None
}

/// The push along `dir` (inertial, unit) at `t` that leaves a path from `r`, `v` against
/// `bodies[body]` balanced at L2 of `bodies[small]`: neither falling back toward Earth nor
/// going on out past L2, from `after` seconds on for the rest of `horizon` seconds (m/s; `None`
/// if no push within ±40 m/s does).
///
/// A path near L2 balances between two ways off: a push too small leaves it falling back
/// toward Earth and the Sun, one too big sends it on out. The push between is found by
/// bisection (a path off by a millionth of a m/s has strayed within a year: the drift grows
/// about tenfold a month). From Earth, the same balance is the path that coasts out to L2
/// and stays: the transfer, flown with no burn to stop at the end (Webb's MCC-1).
#[allow(clippy::too_many_arguments)]
pub fn balance_push(
    bodies: &[CelestialBody],
    small: usize,
    body: usize,
    r: DVec3,
    v: DVec3,
    t: f64,
    dir: DVec3,
    after: f64,
    horizon: f64,
) -> Option<f64> {
    let table = table_of(bodies, t);
    // Which way the path strays with push `k`: out (+1), in (-1), or not within the horizon (0).
    let way = |k: f64| -> Option<f64> {
        match fate(
            track(&table, bodies, small, body, r, v + dir * k, t),
            t,
            after,
            horizon,
            Look::Stray,
        ) {
            Fate::Strayed(s) => Some(s),
            Fate::Lost => Some(0.0),
            Fate::Crossed(_) => None,
        }
    };
    let w0 = way(0.0)?;
    if w0 == 0.0 {
        return Some(0.0);
    }
    // Bracket: pushes the other way (out if it falls back, sunward if it goes on), growing
    // until it strays the other way.
    let (mut a, mut b) = (0.0, f64::NAN);
    let mut step = -w0 * 0.001;
    while step.abs() <= 40.0 {
        let k = a + step;
        let w = way(k)?;
        if w == 0.0 {
            return Some(k);
        }
        if w != w0 {
            b = k;
            break;
        }
        a = k;
        step *= 2.0;
    }
    if b.is_nan() {
        return None;
    }
    for _ in 0..60 {
        let k = 0.5 * (a + b);
        if (b - a).abs() < 1e-8 {
            return Some(k);
        }
        let w = way(k)?;
        if w == 0.0 {
            return Some(k);
        }
        if w == w0 {
            a = k;
        } else {
            b = k;
        }
    }
    Some(0.5 * (a + b))
}

/// The burn along the Sun line (the turning frame's `x`, at `t`) that keeps a path near L2 on
/// station, from `r`, `v` against `bodies[body]`: the push, m/s (positive away from the Sun),
/// that leaves it leaning `lean` m/s back toward the Sun from the balance
/// ([`balance_push`] over `horizon` seconds).
///
/// Webb's thrusters are on its sunward side and can only push it away from the Sun (turning
/// round would burn the telescope), so its orbit is kept leaning a little back toward the Sun
/// and each burn pushes it out again: `lean` does the same (the drift back grows about 2.4
/// times in the three weeks between burns, so each burn is about 1.4 `lean`).
#[allow(clippy::too_many_arguments)]
pub fn station_keeping(
    bodies: &[CelestialBody],
    small: usize,
    body: usize,
    r: DVec3,
    v: DVec3,
    t: f64,
    horizon: f64,
    lean: f64,
) -> Option<f64> {
    let f = Turning::of(bodies, small, t)?;
    balance_push(bodies, small, body, r, v, t, f.x, 0.0, horizon).map(|k| k - lean)
}

/// The push along `dir` now (at `t`) that leaves a path needing a push of `then` along the
/// Sun line at `at` to stay round L2 (with the same `horizon`): how Webb's second correction
/// left a deliberate 1.5 m/s for the third, 28 days on, so that one too pushes away from the
/// Sun, whatever the second's error. Secant steps from the balance push, which leaves none.
#[allow(clippy::too_many_arguments)]
pub fn insertion_push(
    bodies: &[CelestialBody],
    small: usize,
    body: usize,
    r: DVec3,
    v: DVec3,
    t: f64,
    dir: DVec3,
    at: f64,
    then: f64,
    horizon: f64,
) -> Option<f64> {
    let table = table_of(bodies, t);
    let need = |k: f64| -> Option<f64> {
        let mut tr = track(&table, bodies, small, body, r, v + dir * k, t);
        if !tr.to(at) {
            return None;
        }
        let (rs, vs) = tr.state(at);
        let f = Turning::of(bodies, small, at)?;
        balance_push(bodies, small, small, rs, vs, at, f.x, 0.0, horizon)
    };
    let k0 = balance_push(bodies, small, body, r, v, t, dir, at - t, horizon)?;
    let (mut a, mut fa) = (k0, need(k0)? - then);
    // Pushing less leaves more to do later: the second guess pushes less by a tenth of `then`.
    let mut b = k0 - 0.1 * then.abs().max(0.01);
    let mut fb = need(b)? - then;
    for _ in 0..12 {
        // A balance push is only as sharp as the band of pushes whose path stays the whole
        // horizon (a few mm/s): closer than a centimetre per second is as close as it gets.
        if fb.abs() < 0.01 {
            break;
        }
        let slope = (fb - fa) / (b - a);
        if !slope.is_finite() || slope == 0.0 {
            break;
        }
        let next = b - fb / slope;
        (a, fa) = (b, fb);
        b = next;
        fb = need(b)? - then;
    }
    Some(b)
}

/// A path's place in the turning frame of `bodies[small]` (relative to it) over time: samples
/// every `every` seconds from `t` to `until` of a coast from `r`, `v` against `bodies[body]`,
/// as (time, place). Stops early if it comes down on a body.
#[allow(clippy::too_many_arguments)]
pub fn turning_track(
    bodies: &[CelestialBody],
    small: usize,
    body: usize,
    r: DVec3,
    v: DVec3,
    t: f64,
    until: f64,
    every: f64,
) -> Vec<(f64, DVec3)> {
    let table = table_of(bodies, t);
    let mut tr = track(&table, bodies, small, body, r, v, t);
    let mut out = Vec::new();
    let mut at = t;
    while at <= until {
        if !tr.to(at) {
            break;
        }
        let Some(f) = Turning::of(bodies, small, at) else {
            break;
        };
        let (rr, _) = f.to_turning(tr.state(at).0, DVec3::ZERO);
        out.push((at, rr));
        at += every;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::solar_system;

    fn earth(bodies: &[CelestialBody]) -> usize {
        bodies.iter().position(|b| b.name == "Earth").unwrap()
    }

    #[test]
    fn l2_is_a_hundredth_of_the_way_out() {
        let bodies = solar_system();
        let e = earth(&bodies);
        let f = Turning::of(&bodies, e, 0.0).unwrap();
        // 1.5 million km beyond Earth (γ = 0.010078 of the way at 1 AU, the restricted
        // problem's textbook value).
        let at_1au = l2_distance(1.327_124_4e20, 3.986e14 + 4.9e12, 1.495_978_7e11);
        assert!((at_1au - 1.5077e9).abs() < 1e6, "{at_1au}");
        assert!((f.l2 - 1.5e9).abs() < 3e7, "{}", f.l2);
        // The frame: a body held still at L2 in it.
        let (r, v) = f.from_turning(DVec3::X * f.l2, DVec3::ZERO);
        let (rr, vr) = f.to_turning(r, v);
        assert!((rr - DVec3::X * f.l2).length() < 1e-3);
        assert!(vr.length() < 1e-9);
    }

    /// A halo orbit round L2 from a rough guess (the linear solution's size), squared up by
    /// [`push_to_cross`], then flown two years on station-keeping burns every three weeks: it
    /// stays round L2 on a centimetre or two a second a burn, every one pushing away from the
    /// Sun, as Webb's does (on about 2.5 m/s a year, with its navigation's errors and the
    /// sunlight's push on its sunshield to make up for as well).
    #[test]
    fn a_halo_orbit_round_l2_is_kept_on_station() {
        let bodies = solar_system();
        let e = earth(&bodies);
        let sun = bodies.iter().position(|b| b.name == "Sun").unwrap();
        let t0 = 7_000.0 * 86_400.0;
        let f = Turning::of(&bodies, e, t0).unwrap();
        // Start on the plane, sunward of L2, moving across it (the linear in-plane motion:
        // speed across about 3.2 × the in-plane frequency × the size).
        let ax = 250e6;
        let az = 300e6;
        let n = f.spin.length();
        let r_rot = DVec3::new(f.l2 - ax, 0.0, az);
        let v_rot = DVec3::new(0.0, 3.19 * 2.057 * n * ax, 0.0);
        let (r, v) = f.from_turning(r_rot, v_rot);
        let day = 86_400.0;
        // Square it into a halo: speed across y and up z free.
        let p = push_to_cross(
            &bodies,
            e,
            e,
            r,
            v,
            t0,
            &[f.y, f.z],
            Square::Halo,
            30.0 * day,
            150.0 * day,
            1e-4,
        )
        .expect("a halo orbit");
        let half = p.crossing.t - t0;
        assert!(
            half > 70.0 * day && half < 110.0 * day,
            "half period {:.1} d",
            half / day
        );
        // Fly two years, a burn every 21 days.
        let table = table_of(&bodies, t0);
        let _ = sun;
        let mut coast = start(&table, e, r, v + p.dv, t0);
        let mut t = t0;
        let mut spent = 0.0;
        let mut away = 0;
        let mut burns = 0;
        let mut far: f64 = 0.0;
        let end = t0 + 730.0 * day;
        while t < end {
            let next = t + 21.0 * day;
            let mut h = 0;
            assert!(coast.advance(&table, next, &mut h).is_none());
            t = next;
            let tr = Track {
                table: &table,
                bodies: &bodies,
                small: e,
                coast: coast.clone(),
            };
            let (r, v) = tr.state(t);
            let fr = Turning::of(&bodies, e, t).unwrap();
            let rr = fr.to_turning(r, v).0;
            far = far.max((rr - DVec3::X * fr.l2).length());
            let along = station_keeping(&bodies, e, e, r, v, t, 365.0 * day, 0.01)
                .expect("a station-keeping burn");
            burns += 1;
            if along > 0.0 {
                away += 1;
            }
            let along = along.max(0.0);
            spent += along;
            // Restart the coast round Earth with the burn (as the rails do after one).
            coast = start(&table, e, r, v + fr.x * along, t);
        }
        let per_year = spent / 2.0;
        eprintln!(
            "halo: half period {:.1} d, start push {:.2} m/s, {burns} burns {:.3} m/s a year, \
             {away} away from the Sun, farthest {:.0} km from L2",
            half / day,
            p.dv.length(),
            per_year,
            far / 1e3
        );
        assert!(per_year < 1.5, "{per_year} m/s a year");
        assert_eq!(away, burns, "every burn pushes away from the Sun");
        assert!(far < 0.8e9, "{far}");
    }

    /// Exploration (prints): a Webb-like launch from the Cape on 25 December 2021 at each hour,
    /// its injection balanced at L2 by a push along the velocity, and the orbit it comes to.
    #[test]
    #[ignore]
    fn explore_transfers() {
        let bodies = solar_system();
        let e = earth(&bodies);
        let day = 86_400.0;
        // 2021-12-25 00:00 UTC on the space clock (J2000 epoch, 12:00).
        let midnight = 8_029.5 * day;
        let mu = bodies[e].mu;
        let re = bodies[e].radius_m;
        let rp = re + 250e3;
        let theta: f64 = std::env::var("THETA")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(85.0);
        for h in 0..24 {
            let tl = midnight + h as f64 * 3_600.0;
            let tinj = tl + 1_500.0;
            let turn = crate::trip::bodies_at(&bodies, tl)[e].orientation;
            let up = turn * crate::dir_from_lat_lon(28.608, -80.604);
            let n = crate::trip::launch_plane(&bodies, e, 28.608, -80.604, 90.0, tl);
            let rot = |a: f64| engine_core::math::DQuat::from_axis_angle(n, a);
            let along = |a: f64| rot(a) * up;
            let th = theta.to_radians();
            let d = along(th);
            let fwd = (along(th + 1e-4) - d).normalize();
            let ra = 1.4e9;
            let vp = (mu * (2.0 / rp - 2.0 / (rp + ra))).sqrt();
            let r = d * rp;
            let v = fwd * vp;
            let Some(k) = balance_push(&bodies, e, e, r, v, tinj, fwd, 30.0 * day, 200.0 * day)
            else {
                eprintln!("{h:02}:00 no balance");
                continue;
            };
            let tr = turning_track(&bodies, e, e, r, v + fwd * k, tinj, tinj + 250.0 * day, day);
            let f0 = Turning::of(&bodies, e, tinj).unwrap();
            let (mut ymax, mut zmax, mut xmin, mut xmax) = (0.0f64, 0.0f64, f64::MAX, f64::MIN);
            let mut arrive = f64::NAN;
            for (tt, p) in &tr {
                let off = *p - DVec3::X * f0.l2;
                if (tt - tinj) > 40.0 * day && (tt - tinj) < 200.0 * day {
                    ymax = ymax.max(off.y.abs());
                    zmax = zmax.max(off.z.abs());
                    xmin = xmin.min(off.x);
                    xmax = xmax.max(off.x);
                }
                if arrive.is_nan() && off.x > -0.3e9 {
                    arrive = (tt - tinj) / day;
                }
            }
            eprintln!(
                "{h:02}:00 push {k:+8.2} m/s (vp {:.1}), arrives ~{arrive:.0} d, y ±{:.0}k z ±{:.0}k x {:.0}k..{:.0}k km",
                vp + k,
                ymax / 1e6,
                zmax / 1e6,
                xmin / 1e6,
                xmax / 1e6
            );
        }
    }
}
