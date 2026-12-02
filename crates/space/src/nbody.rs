//! Coasting that feels every body at once. A ship far from its planet, or on its way to a
//! moon, falls under the pull of both (and of the Sun): here its path is integrated through
//! the bodies' pulls, the bodies themselves staying on their Kepler rails (the restricted
//! problem). Close to one body, where the others pull less than [`KEPLER_BELOW`] of its pull
//! everywhere along the path, the path stays on its exact Kepler conic, as before.
//!
//! The integrator is Dormand and Prince's 8th order Runge–Kutta pair with its 7th order dense
//! output ("DOP853", Hairer, Nørsett and Wanner, *Solving Ordinary Differential Equations I*,
//! 2nd ed., section II.10), adaptive. It steps on its own clock, toward absolute times, and a
//! position between two of its steps is read from the dense output, so a coast lands on the
//! same path at any frame rate or time warp. The map's prediction ([`crate::rails::predict`])
//! and the flown rails run this same code.
//!
//! Around each body the path is integrated relative to that body. In the frame of body `p`,
//! with `d_k` where body `k` is and `A_p` how `p` itself accelerates:
//!
//! ```text
//! a = −μp r/|r|³ + Σk μk (d_k − r)/|d_k − r|³ − A_p
//! ```
//!
//! A planet (or star) moves as the bodies pull it: `A_p = Σk μk d_k/|d_k|³`, so a ship around
//! Earth feels the Moon's and the Sun's tides, not their whole pull, as it should. A moon
//! moves with its planet plus its own rails orbit around it (`A_moon = A_planet −
//! (μplanet + μmoon) ρ/|ρ|³`), exactly as its ephemeris has it, so the frames of a planet and
//! its moons agree with each other: crossing into a moon's sphere of influence only moves the
//! origin, and the path goes on the same. (Between a planet's frame and its star's the
//! planet's sway around its moons' common center, which the rails leave out, makes a seam of
//! at most the Moon's pull on Earth, 3.3e-5 m/s², a few meters per second over a crossing.)

use engine_core::math::DVec3;

use crate::conic::Conic;
use crate::rails::{Body, ENTER, Event, bisect, next_event};

/// A path stays on its exact Kepler conic while every other body, from its nearest approach,
/// pulls less than this share of the main body's pull at the path's farthest point. Low Earth
/// orbit sees about 2e-7 (the Moon 1.5e-7, the Sun 0.6e-7); the line falls near 4,600 km up.
pub const KEPLER_BELOW: f64 = 1e-6;
/// Bodies pulling less than this share (where the path starts) are left out of the sum.
const NEGLIGIBLE: f64 = 1e-10;
/// Integration tolerances: relative, and absolute in meters and m/s.
const RTOL: f64 = 1e-12;
const ATOL_R: f64 = 1e-5;
const ATOL_V: f64 = 1e-8;
/// Steps taken in one call at most (a coast that needs more stops there for the frame).
const MAX_STEPS: usize = 200_000;

type S = [f64; 6];

fn split(y: &S) -> (DVec3, DVec3) {
    (DVec3::new(y[0], y[1], y[2]), DVec3::new(y[3], y[4], y[5]))
}

fn join(r: DVec3, v: DVec3) -> S {
    [r.x, r.y, r.z, v.x, v.y, v.z]
}

// Dormand and Prince's 8(5,3) pair with its dense output of order 7 (Hairer's DOP853). Row `i`
// of `A` makes stage `i + 1` from the stages before it; stage 13 is the derivative at the end
// of the step (it starts the next step), and stages 14 to 16 serve the dense output only.
const A: [[f64; 16]; 16] = [
    [
        0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
    ],
    [
        0.05260015195876773,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ],
    [
        0.0197250569845379,
        0.0591751709536137,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ],
    [
        0.02958758547680685,
        0.0,
        0.08876275643042054,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ],
    [
        0.2413651341592667,
        0.0,
        -0.8845494793282861,
        0.924834003261792,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ],
    [
        0.037037037037037035,
        0.0,
        0.0,
        0.17082860872947386,
        0.12546768756682242,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ],
    [
        0.037109375,
        0.0,
        0.0,
        0.17025221101954405,
        0.06021653898045596,
        -0.017578125,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ],
    [
        0.03709200011850479,
        0.0,
        0.0,
        0.17038392571223998,
        0.10726203044637328,
        -0.015319437748624402,
        0.008273789163814023,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ],
    [
        0.6241109587160757,
        0.0,
        0.0,
        -3.3608926294469414,
        -0.868219346841726,
        27.59209969944671,
        20.154067550477894,
        -43.48988418106996,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ],
    [
        0.47766253643826434,
        0.0,
        0.0,
        -2.4881146199716677,
        -0.590290826836843,
        21.230051448181193,
        15.279233632882423,
        -33.28821096898486,
        -0.020331201708508627,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ],
    [
        -0.9371424300859873,
        0.0,
        0.0,
        5.186372428844064,
        1.0914373489967295,
        -8.149787010746927,
        -18.52006565999696,
        22.739487099350505,
        2.4936055526796523,
        -3.0467644718982196,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ],
    [
        2.273310147516538,
        0.0,
        0.0,
        -10.53449546673725,
        -2.0008720582248625,
        -17.9589318631188,
        27.94888452941996,
        -2.8589982771350235,
        -8.87285693353063,
        12.360567175794303,
        0.6433927460157636,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ],
    [
        0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
    ],
    [
        0.056167502283047954,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.25350021021662483,
        -0.2462390374708025,
        -0.12419142326381637,
        0.15329179827876568,
        0.00820105229563469,
        0.007567897660545699,
        -0.008298,
        0.0,
        0.0,
        0.0,
    ],
    [
        0.03183464816350214,
        0.0,
        0.0,
        0.0,
        0.0,
        0.028300909672366776,
        0.053541988307438566,
        -0.05492374857139099,
        0.0,
        0.0,
        -0.00010834732869724932,
        0.0003825710908356584,
        -0.00034046500868740456,
        0.1413124436746325,
        0.0,
        0.0,
    ],
    [
        -0.42889630158379194,
        0.0,
        0.0,
        0.0,
        0.0,
        -4.697621415361164,
        7.683421196062599,
        4.06898981839711,
        0.3567271874552811,
        0.0,
        0.0,
        0.0,
        -0.0013990241651590145,
        2.9475147891527724,
        -9.15095847217987,
        0.0,
    ],
];
const B: [f64; 16] = [
    0.054293734116568765,
    0.0,
    0.0,
    0.0,
    0.0,
    4.450312892752409,
    1.8915178993145003,
    -5.801203960010585,
    0.3111643669578199,
    -0.1521609496625161,
    0.20136540080403034,
    0.04471061572777259,
    0.0,
    0.0,
    0.0,
    0.0,
];
const E: [f64; 16] = [
    0.01312004499419488,
    0.0,
    0.0,
    0.0,
    0.0,
    -1.2251564463762044,
    -0.4957589496572502,
    1.6643771824549864,
    -0.35032884874997366,
    0.3341791187130175,
    0.08192320648511571,
    -0.022355307863886294,
    0.0,
    0.0,
    0.0,
    0.0,
];
const C: [f64; 16] = [
    0.0,
    0.05260015195876773,
    0.0789002279381516,
    0.1183503419072274,
    0.2816496580927726,
    0.3333333333333333,
    0.25,
    0.3076923076923077,
    0.6512820512820513,
    0.6,
    0.8571428571428571,
    1.0,
    1.0,
    0.1,
    0.2,
    0.7777777777777778,
];
const BHH: [f64; 3] = [0.2440944881889764, 0.7338466882816118, 0.022058823529411766];
const D: [[f64; 16]; 4] = [
    [
        -8.428938276109013,
        0.0,
        0.0,
        0.0,
        0.0,
        0.5667149535193777,
        -3.0689499459498917,
        2.38466765651207,
        2.117034582445028,
        -0.871391583777973,
        2.2404374302607883,
        0.6315787787694688,
        -0.08899033645133331,
        18.148505520854727,
        -9.194632392478356,
        -4.436036387594894,
    ],
    [
        10.427508642579134,
        0.0,
        0.0,
        0.0,
        0.0,
        242.28349177525817,
        165.20045171727028,
        -374.5467547226902,
        -22.113666853125306,
        7.733432668472264,
        -30.674084731089398,
        -9.332130526430229,
        15.697238121770845,
        -31.139403219565178,
        -9.35292435884448,
        35.81684148639408,
    ],
    [
        19.985053242002433,
        0.0,
        0.0,
        0.0,
        0.0,
        -387.0373087493518,
        -189.17813819516758,
        527.8081592054236,
        -11.57390253995963,
        6.8812326946963,
        -1.0006050966910838,
        0.7777137798053443,
        -2.778205752353508,
        -60.19669523126412,
        84.32040550667716,
        11.99229113618279,
    ],
    [
        -25.69393346270375,
        0.0,
        0.0,
        0.0,
        0.0,
        -154.18974869023643,
        -231.5293791760455,
        357.6391179106141,
        93.40532418362432,
        -37.45832313645163,
        104.0996495089623,
        29.8402934266605,
        -43.53345659001114,
        96.32455395918828,
        -39.17726167561544,
        -149.72683625798564,
    ],
];

/// The pull on a coasting craft around one body.
struct Field<'a> {
    table: &'a [Body],
    center: usize,
    pull: &'a [usize],
    thrust: DVec3,
}

/// How many generations up from `p` its planet is (the ancestor whose parent is a star, or
/// that has none): 0 for a planet or a star, 1 for a moon.
fn planet_depth(table: &[Body], p: usize) -> usize {
    let (mut j, mut depth) = (p, 0);
    while !table[j].star
        && let Some(q) = table[j].parent
        && !table[q].star
        && depth < DEPTH - 1
    {
        j = q;
        depth += 1;
    }
    depth
}

/// Up to this many generations of parents are followed.
const DEPTH: usize = 8;

/// Where body `p` is relative to itself and to each of its ancestors at `t`.
struct Ancestry {
    list: [(usize, DVec3); DEPTH],
    len: usize,
}

impl Ancestry {
    fn of(table: &[Body], p: usize, t: f64) -> Self {
        let mut list = [(p, DVec3::ZERO); DEPTH];
        let (mut j, mut len, mut at) = (p, 1, DVec3::ZERO);
        while let Some(parent) = table[j].parent {
            if len == DEPTH {
                break;
            }
            at += table[j].relative(table[parent].mu, t).0;
            list[len] = (parent, at);
            len += 1;
            j = parent;
        }
        Self { list, len }
    }

    fn entries(&self) -> &[(usize, DVec3)] {
        &self.list[..self.len]
    }

    /// Where body `k` is relative to the body this is the ancestry of.
    fn offset(&self, table: &[Body], k: usize, t: f64) -> DVec3 {
        let (mut j, mut at) = (k, DVec3::ZERO);
        for _ in 0..=DEPTH {
            if let Some((_, own)) = self.entries().iter().find(|(i, _)| *i == j) {
                return at - *own;
            }
            let Some(parent) = table[j].parent else {
                break;
            };
            at += table[j].relative(table[parent].mu, t).0;
            j = parent;
        }
        // No common ancestor: both trees' roots taken as one origin.
        at - self.entries().last().map_or(DVec3::ZERO, |e| e.1)
    }
}

fn pull_of(mu: f64, d: DVec3) -> DVec3 {
    let d2 = d.length_squared();
    mu * d / (d2 * d2.sqrt())
}

impl Field<'_> {
    fn accel(&self, t: f64, r: DVec3) -> DVec3 {
        let table = self.table;
        let mut a = self.thrust - pull_of(table[self.center].mu, r);
        if self.pull.is_empty() {
            return a;
        }
        let up = Ancestry::of(table, self.center, t);
        let chain = up.entries();
        // The planet this body belongs to (itself, unless it is a moon), and where it is.
        let depth = planet_depth(table, self.center).min(chain.len() - 1);
        let (planet, planet_at) = (chain[depth].0, -chain[depth].1);
        let mut frame = DVec3::ZERO;
        for &k in self.pull {
            let d = up.offset(table, k, t);
            a += pull_of(table[k].mu, d - r);
            if k != planet {
                frame += pull_of(table[k].mu, d - planet_at);
            }
        }
        if depth > 0 {
            // A moon: its planet's motion (the moon pulls it too) plus its rails orbit.
            frame += pull_of(table[self.center].mu, -planet_at);
            for i in 0..depth {
                let rho = chain[i + 1].1 - chain[i].1;
                frame -= pull_of(table[chain[i + 1].0].mu + table[chain[i].0].mu, rho);
            }
        }
        a - frame
    }

    fn deriv(&self, t: f64, y: &S) -> S {
        let (r, v) = split(y);
        join(v, self.accel(t, r))
    }
}

/// The bodies whose pull a path around `p` starting at `r` (time `t`) feels besides `p`'s:
/// `p`'s moons and ancestors always (a path can reach a moon's sphere, or leave for the
/// parent's), and any other body pulling more than [`NEGLIGIBLE`] of `p`'s pull there.
fn pulls(table: &[Body], p: usize, r: DVec3, t: f64) -> Vec<usize> {
    let up = Ancestry::of(table, p, t);
    let main = table[p].mu / r.length_squared().max(1.0);
    (0..table.len())
        .filter(|&k| k != p && table[k].mu > 0.0)
        .filter(|&k| {
            if table[k].parent == Some(p) || up.entries().iter().any(|(a, _)| *a == k) {
                return true;
            }
            let d = up.offset(table, k, t);
            let s = d - r;
            if d.length_squared() <= 0.0 || s.length_squared() <= 0.0 {
                return false;
            }
            let tidal = table[k].mu * (s / s.length().powi(3) - d / d.length().powi(3));
            tidal.length() > NEGLIGIBLE * main
        })
        .collect()
}

/// How near body `k` comes to body `p`: a moon's closest pass, an ancestor's from the
/// closest pass of the link below it less the reach of the links under that, and half the
/// present distance for anything else.
fn nearest(table: &[Body], up: &Ancestry, p: usize, k: usize, t: f64) -> f64 {
    if table[k].parent == Some(p) {
        let o = &table[k].orbit;
        return o.semi_major_axis_m * (1.0 - o.eccentricity);
    }
    let chain = up.entries();
    if let Some(i) = chain.iter().position(|(a, _)| *a == k).filter(|&i| i > 0) {
        let o = &table[chain[i - 1].0].orbit;
        let mut near = o.semi_major_axis_m * (1.0 - o.eccentricity);
        for (a, _) in &chain[..i - 1] {
            let o = &table[*a].orbit;
            near -= o.semi_major_axis_m * (1.0 + o.eccentricity);
        }
        return near.max(0.0);
    }
    0.5 * up.offset(table, k, t).length()
}

/// Whether `conic` around `p` can be flown on Kepler's exact path: its farthest point stays
/// well inside `p`'s sphere of influence, and the other bodies, from their nearest approach,
/// pull less than [`KEPLER_BELOW`] of `p`'s pull there (the tidal pull 2μk·r/D³ bounds each).
fn kepler_holds(table: &[Body], p: usize, conic: &Conic, pull: &[usize], t: f64) -> bool {
    let ra = conic.apoapsis();
    let b = &table[p];
    if !ra.is_finite() || ra > 0.9 * b.soi {
        return false;
    }
    let main = b.mu / (ra * ra);
    let up = Ancestry::of(table, p, t);
    let mut share = 0.0;
    for &k in pull {
        let near = nearest(table, &up, p, k, t);
        if ra >= 0.5 * near {
            return false;
        }
        share += 2.0 * table[k].mu * ra / (near - ra).powi(3) / main;
    }
    share < KEPLER_BELOW
}

/// `y + h Σ w[j] k[j]` over the first `n` stages.
fn combine(y: &S, h: f64, w: &[f64; 16], k: &[S; 16], n: usize) -> S {
    let mut out = *y;
    for (i, o) in out.iter_mut().enumerate() {
        let mut s = 0.0;
        for j in 0..n {
            if w[j] != 0.0 {
                s += w[j] * k[j][i];
            }
        }
        *o += h * s;
    }
    out
}

/// One trial step of `h` from `(t, y)` with derivative `f0` there: the new state and its
/// scaled error estimate (the step is good when it is at most 1). Fills stages 1 to 12.
fn trial(field: &Field, t: f64, y: &S, f0: &S, h: f64, k: &mut [S; 16]) -> (S, f64) {
    k[0] = *f0;
    for s in 1..12 {
        let ys = combine(y, h, &A[s], k, s);
        k[s] = field.deriv(t + C[s] * h, &ys);
    }
    let y1 = combine(y, h, &B, k, 12);
    let (mut err5, mut err3) = (0.0, 0.0);
    for i in 0..6 {
        let (mut e5, mut b8) = (0.0, 0.0);
        for j in 0..12 {
            e5 += E[j] * k[j][i];
            b8 += B[j] * k[j][i];
        }
        let e3 = b8 - BHH[0] * k[0][i] - BHH[1] * k[8][i] - BHH[2] * k[11][i];
        let atol = if i < 3 { ATOL_R } else { ATOL_V };
        let sc = atol + y[i].abs().max(y1[i].abs()) * RTOL;
        err5 += (e5 / sc) * (e5 / sc);
        err3 += (e3 / sc) * (e3 / sc);
    }
    let mut deno = err5 + 0.01 * err3;
    if deno <= 0.0 {
        deno = 1.0;
    }
    (y1, h.abs() * err5 / (deno * 6.0).sqrt())
}

/// The dense output's coefficients for an accepted step (`f1`: the derivative at its end).
fn dense(field: &Field, t: f64, y: &S, y1: &S, f1: &S, h: f64, k: &mut [S; 16]) -> [S; 8] {
    k[12] = *f1;
    for s in 13..16 {
        let ys = combine(y, h, &A[s], k, s);
        k[s] = field.deriv(t + C[s] * h, &ys);
    }
    let mut r = [[0.0; 6]; 8];
    for i in 0..6 {
        let dy = y1[i] - y[i];
        let bspl = h * k[0][i] - dy;
        r[0][i] = y[i];
        r[1][i] = dy;
        r[2][i] = bspl;
        r[3][i] = dy - h * f1[i] - bspl;
        for (row, d) in D.iter().enumerate() {
            let mut s = 0.0;
            for j in 0..16 {
                s += d[j] * k[j][i];
            }
            r[4 + row][i] = h * s;
        }
    }
    r
}

/// The state a share `th` (0..1) of the way through a step.
fn interp(r: &[S; 8], th: f64) -> S {
    let th1 = 1.0 - th;
    let mut out = [0.0; 6];
    for (i, o) in out.iter_mut().enumerate() {
        *o = r[0][i]
            + th * (r[1][i]
                + th1
                    * (r[2][i]
                        + th * (r[3][i]
                            + th1 * (r[4][i] + th * (r[5][i] + th1 * (r[6][i] + th * r[7][i]))))));
    }
    out
}

/// The closest pass to the center along `at` over `a..b` (looked for in pieces of at most
/// `piece` seconds, each holding at most one low point): (time, distance).
pub(crate) fn closest(
    at: impl Fn(f64) -> (DVec3, DVec3),
    a: f64,
    b: f64,
    piece: f64,
) -> (f64, f64) {
    let dist = |t: f64| at(t).0.length();
    let radial = |t: f64| {
        let (r, v) = at(t);
        r.dot(v)
    };
    let mut best = (a, dist(a));
    let n = ((b - a) / piece.max(1e-3)).ceil().clamp(1.0, 4096.0) as usize;
    let mut s0 = a;
    let mut r0 = radial(a);
    for i in 1..=n {
        let s1 = if i == n {
            b
        } else {
            a + (b - a) * i as f64 / n as f64
        };
        let r1 = radial(s1);
        let low = if r0 < 0.0 && r1 >= 0.0 {
            bisect(s0, s1, |t| radial(t) >= 0.0)
        } else {
            s1
        };
        let d = dist(low);
        if d < best.1 {
            best = (low, d);
        }
        s0 = s1;
        r0 = r1;
    }
    best
}

/// One accepted step of the integrator: where it ends, its dense output, the first event in
/// it, and its lowest point if it passes one.
#[derive(Debug, Clone, PartialEq)]
struct Step {
    h: f64,
    y1: S,
    f1: S,
    next_h: f64,
    dense: [S; 8],
    event: Option<(f64, Event)>,
    lowest: Option<(f64, f64)>,
}

/// A path being integrated around one body.
#[derive(Debug, Clone, PartialEq)]
struct Numeric {
    mu: f64,
    pull: Vec<usize>,
    thrust: DVec3,
    /// The last step's end: time, state and derivative, and the size to try next.
    t: f64,
    y: S,
    f: S,
    h: f64,
    /// The step after `t`, once taken.
    step: Option<Step>,
}

impl Numeric {
    fn new(table: &[Body], p: usize, r: DVec3, v: DVec3, t: f64, thrust: DVec3) -> Self {
        let pull = pulls(table, p, r, t);
        let y = join(r, v);
        let mu = table[p].mu;
        let f = Field {
            table,
            center: p,
            pull: &pull,
            thrust,
        }
        .deriv(t, &y);
        let h = (0.01 * (r.length().powi(3) / mu).sqrt()).max(1e-3);
        Self {
            mu,
            pull,
            thrust,
            t,
            y,
            f,
            h,
            step: None,
        }
    }

    /// The longest step that can't jump through a moon's sphere of influence between the
    /// points where entering one is looked for.
    fn cap(&self, table: &[Body], p: usize) -> f64 {
        let (r, v) = split(&self.y);
        let mut cap = f64::INFINITY;
        for &c in &table[p].children {
            let (rc, vc) = table[c].relative(table[p].mu, self.t);
            let gap = (r - rc).length() - table[c].soi;
            let speed = (v - vc).length() + 1.0;
            cap = cap.min((0.5 * gap).max(4.0 * table[c].soi) / speed);
        }
        cap
    }

    /// Takes the next step (no longer than `limit`), shrinking it until it is good.
    fn take_step(&self, table: &[Body], p: usize, limit: Option<f64>) -> Step {
        let field = Field {
            table,
            center: p,
            pull: &self.pull,
            thrust: self.thrust,
        };
        let mut h = self.h.min(self.cap(table, p));
        if let Some(l) = limit {
            h = h.min(l);
        }
        let mut k = [[0.0; 6]; 16];
        let mut rejected = false;
        loop {
            let (y1, err) = trial(&field, self.t, &self.y, &self.f, h, &mut k);
            if err <= 1.0 || h <= 1e-6 {
                let fac11 = err.max(1e-30).powf(0.125);
                let mut next_h = h / (fac11 / 0.9).clamp(1.0 / 6.0, 3.0);
                if rejected {
                    next_h = next_h.min(h);
                }
                let f1 = field.deriv(self.t + h, &y1);
                let dense = dense(&field, self.t, &self.y, &y1, &f1, h, &mut k);
                let (event, lowest) = scan(table, p, self.t, h, &dense);
                return Step {
                    h,
                    y1,
                    f1,
                    next_h,
                    dense,
                    event,
                    lowest,
                };
            }
            h /= if err.is_finite() {
                (err.powf(0.125) / 0.9).min(3.0)
            } else {
                10.0
            };
            rejected = true;
        }
    }

    fn at(&self, step: &Step, t: f64) -> (DVec3, DVec3) {
        split(&interp(&step.dense, (t - self.t) / step.h))
    }

    fn commit(&mut self, step: Step) {
        self.t += step.h;
        self.y = step.y1;
        self.f = step.f1;
        self.h = step.next_h;
        self.step = None;
    }
}

/// A lowest point passed: (time, distance from the center).
type Lowest = Option<(f64, f64)>;

/// The first event in a step around `p` from `t0` lasting `h`, and its lowest point.
fn scan(
    table: &[Body],
    p: usize,
    t0: f64,
    h: f64,
    dense: &[S; 8],
) -> (Option<(f64, Event)>, Lowest) {
    let t1 = t0 + h;
    let at = |s: f64| split(&interp(dense, (s - t0) / h));
    let radial = |s: f64| {
        let (r, v) = at(s);
        r.dot(v)
    };
    let dist = |s: f64| at(s).0.length();
    let b = &table[p];
    let (ra0, ra1) = (radial(t0), radial(t1));
    let low = (ra0 < 0.0 && ra1 >= 0.0).then(|| bisect(t0, t1, |s| radial(s) >= 0.0));
    let lowest = low.map(|s| (s, dist(s)));
    let mut found: Option<(f64, Event)> = None;
    let mut take = |s: f64, ev: Event| {
        if found.is_none_or(|(f, _)| s < f) {
            found = Some((s, ev));
        }
    };
    let deepest = low.unwrap_or(t1);
    if dist(deepest) < b.floor {
        take(bisect(t0, deepest, |s| dist(s) < b.floor), Event::Floor);
    }
    if b.soi.is_finite() {
        let high = if ra0 > 0.0 && ra1 <= 0.0 {
            bisect(t0, t1, |s| radial(s) <= 0.0)
        } else {
            t1
        };
        if dist(high) > b.soi {
            take(bisect(t0, high, |s| dist(s) > b.soi), Event::Leave);
        }
    }
    let speed = at(t0).1.length().max(at(t1).1.length());
    for &c in &b.children {
        let edge = table[c].soi * ENTER;
        let moon = |s: f64| table[c].relative(b.mu, s);
        let gap = |s: f64| (at(s).0 - moon(s).0).length();
        let (_, vc) = moon(t0);
        if gap(t0) - 2.0 * (speed + vc.length()) * h > edge {
            continue;
        }
        let mut prev = t0;
        for i in 1..=8 {
            let s = if i == 8 { t1 } else { t0 + h * i as f64 / 8.0 };
            if gap(s) < edge {
                take(bisect(prev, s, |x| gap(x) < edge), Event::Enter(c));
                break;
            }
            prev = s;
        }
    }
    (found, lowest)
}

/// What one call of [`Coast::next`] did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Progress {
    /// Took an integrator step from `t0` to `t1` (passing its lowest point, if `lowest`).
    Step {
        t0: f64,
        t1: f64,
        lowest: Option<(f64, f64)>,
    },
    /// Crossed into another body's sphere of influence at `at`: the coast is around the new
    /// body now. `before` is the state around the old one there, and `lowest` the lowest
    /// point over the old body since the last step.
    Handoff {
        at: f64,
        from: usize,
        before: (DVec3, DVec3),
        ends: Event,
        lowest: Option<(f64, f64)>,
    },
    /// Came down to the floor (air, or low space) at this time; the coast stops there.
    Floor(f64),
    /// The time asked for is reached (the state there is [`Coast::state`]).
    Reached,
}

#[derive(Debug, Clone, PartialEq)]
enum Mode {
    /// On the exact conic (events looked for from `from` on).
    Kepler {
        conic: Conic,
        from: f64,
    },
    Numeric(Box<Numeric>),
}

/// A craft coasting through the bodies' pulls: around which body, and how its path is
/// flown. The flown rails and [`crate::rails::predict`] both move it with [`Coast::next`].
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Coast {
    pub body: usize,
    mode: Mode,
}

/// The state around the body a path enters or leaves for: `(body, r, v)`.
fn recenter(
    table: &[Body],
    p: usize,
    ev: Event,
    at: f64,
    r: DVec3,
    v: DVec3,
) -> Option<(usize, DVec3, DVec3)> {
    match ev {
        Event::Leave => {
            let parent = table[p].parent?;
            let (pr, pv) = table[p].relative(table[parent].mu, at);
            Some((parent, r + pr, v + pv))
        }
        Event::Enter(c) => {
            let (cr, cv) = table[c].relative(table[p].mu, at);
            Some((c, r - cr, v - cv))
        }
        Event::Floor => None,
    }
}

impl Coast {
    /// A coast around `table[p]` from `r`, `v` (relative to it) at time `t`: on the exact
    /// conic where that holds, integrated otherwise.
    pub fn start(table: &[Body], p: usize, r: DVec3, v: DVec3, t: f64) -> Self {
        let conic = Conic::new(r, v, table[p].mu, t);
        let pull = pulls(table, p, r, t);
        let mode = if kepler_holds(table, p, &conic, &pull, t) {
            Mode::Kepler { conic, from: t }
        } else {
            Mode::Numeric(Box::new(Numeric::new(table, p, r, v, t, DVec3::ZERO)))
        };
        Self { body: p, mode }
    }

    /// Whether it still fits a body list (indices in range).
    pub fn fits(&self, table: &[Body]) -> bool {
        self.body < table.len()
            && match &self.mode {
                Mode::Kepler { .. } => true,
                Mode::Numeric(n) => n.pull.iter().all(|&k| k < table.len()),
            }
    }

    /// Whether the path is flown on its exact conic.
    pub fn is_kepler(&self) -> bool {
        matches!(self.mode, Mode::Kepler { .. })
    }

    /// Position and velocity relative to the body at `t` (between the last step and the
    /// next one; on the conic anywhere).
    pub fn state(&self, t: f64) -> (DVec3, DVec3) {
        match &self.mode {
            Mode::Kepler { conic, .. } => conic.state_at(t),
            Mode::Numeric(n) => match &n.step {
                Some(step) => n.at(step, t),
                None => {
                    let (r, v) = split(&n.y);
                    if t == n.t {
                        (r, v)
                    } else {
                        Conic::new(r, v, n.mu, n.t).state_at(t)
                    }
                }
            },
        }
    }

    /// Hands the path over at an edge (or reports the floor).
    fn cross(
        &mut self,
        table: &[Body],
        at: f64,
        before: (DVec3, DVec3),
        ev: Event,
        lowest: Option<(f64, f64)>,
    ) -> Progress {
        let from = self.body;
        let Some((q, r, v)) = recenter(table, from, ev, at, before.0, before.1) else {
            return Progress::Floor(at);
        };
        *self = Coast::start(table, q, r, v, at);
        Progress::Handoff {
            at,
            from,
            before,
            ends: ev,
            lowest,
        }
    }

    /// One piece of work toward time `to`: an integrator step (taken on the integrator's own
    /// clock, never cut short for `to`), a hand-over, the floor, or `to` reached.
    pub fn next(&mut self, table: &[Body], to: f64) -> Progress {
        let p = self.body;
        match &mut self.mode {
            Mode::Kepler { conic, from } => {
                let conic = *conic;
                match next_event(&conic, p, table, *from, to) {
                    None => {
                        *from = from.max(to);
                        Progress::Reached
                    }
                    Some((at, Event::Floor)) => Progress::Floor(at),
                    Some((at, ev)) => {
                        let piece = conic.period().map_or(at - *from, |q| q / 8.0);
                        let lowest = Some(closest(|t| conic.state_at(t), *from, at, piece));
                        self.cross(table, at, conic.state_at(at), ev, lowest)
                    }
                }
            }
            Mode::Numeric(n) => {
                if n.step.is_none() {
                    n.step = Some(n.take_step(table, p, None));
                }
                let step = n.step.as_ref().expect("taken above");
                if let Some((te, ev)) = step.event
                    && te <= to
                {
                    let before = n.at(step, te);
                    if ev == Event::Floor {
                        return Progress::Floor(te);
                    }
                    let lowest = Some(closest(|t| n.at(step, t), n.t, te, te - n.t));
                    return self.cross(table, te, before, ev, lowest);
                }
                let (t0, t1) = (n.t, n.t + step.h);
                if t1 > to {
                    return Progress::Reached;
                }
                let step = n.step.take().expect("taken above");
                let lowest = step.lowest;
                n.commit(step);
                Progress::Step { t0, t1, lowest }
            }
        }
    }

    /// Coasts to `to`. Returns the time it came down to the floor, if it did.
    pub fn advance(&mut self, table: &[Body], to: f64, handoffs: &mut u64) -> Option<f64> {
        let mut steps = MAX_STEPS;
        self.advance_within(table, to, handoffs, &mut steps)
    }

    /// Coasts toward `to`, taking at most `*steps` integrator steps (counted off). Returns
    /// the time it came down to the floor, if it did; [`Coast::valid_until`] says how far
    /// it got.
    pub fn advance_within(
        &mut self,
        table: &[Body],
        to: f64,
        handoffs: &mut u64,
        steps: &mut usize,
    ) -> Option<f64> {
        loop {
            if *steps == 0 && self.valid_until() < to {
                return None;
            }
            match self.next(table, to) {
                Progress::Reached => return None,
                Progress::Floor(at) => return Some(at),
                Progress::Handoff { .. } => {
                    *handoffs += 1;
                    *steps = steps.saturating_sub(1);
                }
                Progress::Step { .. } => *steps = steps.saturating_sub(1),
            }
        }
    }

    /// The latest time [`Coast::state`] holds for: the end of the step in hand (any time on
    /// the exact conic).
    pub fn valid_until(&self) -> f64 {
        match &self.mode {
            Mode::Kepler { .. } => f64::INFINITY,
            Mode::Numeric(n) => n.step.as_ref().map_or(n.t, |s| n.t + s.h),
        }
    }

    /// Flies from `from` to `to` with the engines pushing `accel` (m/s², inertial axes) the
    /// whole time, then coasts on from `to`. Returns the time it came down to the floor.
    pub fn burn(
        &mut self,
        table: &[Body],
        from: f64,
        to: f64,
        accel: DVec3,
        handoffs: &mut u64,
    ) -> Option<f64> {
        let (r, v) = self.state(from);
        let mut p = self.body;
        let mut n = Numeric::new(table, p, r, v, from, accel);
        for _ in 0..MAX_STEPS {
            let left = to - n.t;
            if left <= 1e-9 {
                break;
            }
            let step = n.take_step(table, p, Some(left));
            if let Some((te, ev)) = step.event {
                let (r, v) = n.at(&step, te);
                match recenter(table, p, ev, te, r, v) {
                    Some((q, r, v)) => {
                        *handoffs += 1;
                        p = q;
                        n = Numeric::new(table, q, r, v, te, accel);
                        continue;
                    }
                    None => {
                        n.step = Some(step);
                        *self = Coast {
                            body: p,
                            mode: Mode::Numeric(Box::new(n)),
                        };
                        return Some(te);
                    }
                }
            }
            let last = step.h >= left;
            n.commit(step);
            if last {
                n.t = to;
            }
        }
        let (r, v) = split(&n.y);
        *self = Coast::start(table, p, r, v, n.t);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orbit::Orbit;

    fn lone(mu: f64) -> Vec<Body> {
        vec![Body {
            name: "Lone".into(),
            mu,
            soi: f64::INFINITY,
            floor: 1.0,
            parent: None,
            children: Vec::new(),
            orbit: Orbit::default(),
            star: false,
        }]
    }

    #[test]
    fn the_integrator_flies_a_kepler_ellipse_exactly() {
        let mu = 3.986e14;
        let table = lone(mu);
        let r = DVec3::new(7.0e6, 0.0, 0.0);
        let v = DVec3::new(0.0, 0.0, (mu / 7.0e6 * 1.5).sqrt());
        let conic = Conic::new(r, v, mu, 0.0);
        let period = conic.period().unwrap();
        let mut n = Numeric::new(&table, 0, r, v, 0.0, DVec3::ZERO);
        let mut steps = 0;
        while n.t < 10.0 * period {
            let s = n.take_step(&table, 0, None);
            // Halfway through the step, from the dense output.
            let mid = n.t + 0.5 * s.h;
            let (rm, _) = n.at(&s, mid);
            let (want, _) = conic.state_at(mid);
            let off = (rm - want).length();
            assert!(off < 0.1, "dense output {off} m off");
            n.commit(s);
            steps += 1;
        }
        let (r1, v1) = split(&n.y);
        let (r2, v2) = conic.state_at(n.t);
        let (dr, dv) = ((r1 - r2).length(), (v1 - v2).length());
        println!("{steps} steps, {dr} m, {dv} m/s");
        // 55 steps a turn; 5 cm and 0.04 mm/s off after ten turns of 2,600 to 18,000 km.
        assert!(steps < 600, "{steps} steps");
        assert!(dr < 0.1 && dv < 1e-4, "{dr} m, {dv} m/s after 10 turns");
    }

    use crate::maneuver::lambert;
    use crate::rails::{predict, table_of};
    use crate::{CelestialBody, DAY};

    /// A burn toward the Moon from 300 km over Earth, aimed `aside` meters off its center
    /// three days on: the bodies, their table, Earth's and the Moon's index, and the start.
    fn toward_moon(aside: f64) -> (Vec<CelestialBody>, Vec<Body>, usize, usize, Conic) {
        let bodies = crate::system::solar_system();
        let earth = bodies.iter().position(|b| b.name == "Earth").unwrap();
        let moon = bodies.iter().position(|b| b.name == "Moon").unwrap();
        let (mu_e, mu_m) = (bodies[earth].mu, bodies[moon].mu);
        let tof = 3.0 * DAY;
        let (moon_then, _) = bodies[moon].orbit.state_at(mu_e + mu_m, tof);
        let side = moon_then.cross(DVec3::Y).normalize();
        let dir = (-moon_then.normalize() * 0.985 + side * 0.17).normalize();
        let start = dir * (6_371_000.0 + 300e3);
        let aim = moon_then + side * aside;
        let (v1, _) = lambert(mu_e, start, aim, tof, start.cross(aim)).unwrap();
        let table = table_of(&bodies, 0.0);
        (bodies, table, earth, moon, Conic::new(start, v1, mu_e, 0.0))
    }

    /// Flies `coast` to `until` in frames of `frame` seconds; the state at each of `checks`.
    fn fly(
        mut coast: Coast,
        table: &[Body],
        frame: f64,
        until: f64,
        checks: &[f64],
    ) -> Vec<(usize, DVec3, DVec3)> {
        let mut out = Vec::new();
        let mut handoffs = 0;
        let t0 = 0.0;
        let frames = ((until - t0) / frame).round() as u64;
        let mut next = 0;
        for i in 1..=frames {
            let to = if i == frames {
                until
            } else {
                t0 + frame * i as f64
            };
            // Checks fall between frames: a frame ends there too.
            while next < checks.len() && checks[next] <= to {
                assert!(coast.advance(table, checks[next], &mut handoffs).is_none());
                let (r, v) = coast.state(checks[next]);
                out.push((coast.body, r, v));
                next += 1;
            }
            assert!(
                coast.advance(table, to, &mut handoffs).is_none(),
                "came down"
            );
        }
        out
    }

    #[test]
    fn a_coast_lands_on_the_same_path_at_any_warp_or_frame_rate() {
        let (_, table, earth, moon, c) = toward_moon(8_000e3);
        let start = || Coast::start(&table, earth, c.position, c.velocity, 0.0);
        assert!(
            !start().is_kepler(),
            "on its way to the Moon the coast is integrated"
        );
        // 2x at 30 fps, 1,000x at 144 fps and 100,000x at 60 fps.
        let early = [600.0, 3_600.0, 7_200.0];
        let slow = fly(start(), &table, 2.0 / 30.0, 7_200.0, &early);
        let mid = fly(start(), &table, 1_000.0 / 144.0, 7_200.0, &early);
        let fast = fly(start(), &table, 100_000.0 / 60.0, 7_200.0, &early);
        for i in 0..early.len() {
            for other in [&mid, &fast] {
                let (dr, dv) = (
                    (slow[i].1 - other[i].1).length(),
                    (slow[i].2 - other[i].2).length(),
                );
                assert!(
                    dr < 1e-3 && dv < 1e-6,
                    "{dr} m, {dv} m/s apart at {} s",
                    early[i]
                );
            }
        }
        // The whole trip, past the Moon and back out: 1,000x at 144 fps against 100,000x.
        let late = [1.0 * DAY, 2.9 * DAY, 3.1 * DAY, 4.0 * DAY];
        let mid = fly(start(), &table, 1_000.0 / 144.0, 4.0 * DAY, &late);
        let fast = fly(start(), &table, 100_000.0 / 60.0, 4.0 * DAY, &late);
        assert!(mid.iter().any(|s| s.0 == moon), "never reached the Moon");
        for i in 0..late.len() {
            assert_eq!(mid[i].0, fast[i].0);
            let (dr, dv) = (
                (mid[i].1 - fast[i].1).length(),
                (mid[i].2 - fast[i].2).length(),
            );
            assert!(
                dr < 1e-3 && dv < 1e-6,
                "{dr} m, {dv} m/s apart at {} d",
                late[i] / DAY
            );
        }
    }

    #[test]
    fn the_map_predicts_the_path_the_rails_fly() {
        let (bodies, table, earth, _, c) = toward_moon(8_000e3);
        let until = 4.0 * DAY;
        let legs = predict(&bodies, earth, c, until, 8);
        let last = legs.last().unwrap();
        let flown = fly(
            Coast::start(&table, earth, c.position, c.velocity, 0.0),
            &table,
            1_667.0,
            until,
            &[until],
        );
        assert_eq!(last.body, flown[0].0);
        let (r, v) = last.end_state();
        assert!((r - flown[0].1).length() < 1e-3 && (v - flown[0].2).length() < 1e-6);
    }

    /// Ships coasting at 100,000x (frames of 1,667 s): the cost of one frame for each kind.
    /// `cargo test -p engine_space --release rails_cost -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn rails_cost_per_ship() {
        let (_, table, earth, moon, c) = toward_moon(8_000e3);
        let mu_e = table[earth].mu;
        let mu_m = table[moon].mu;
        let circle = |mu: f64, r: f64| {
            (
                DVec3::new(r, 0.0, 0.0),
                DVec3::new(0.0, 0.3, 1.0).normalize() * (mu / r).sqrt(),
            )
        };
        let (leo_r, leo_v) = circle(mu_e, 6_771e3);
        let (geo_r, geo_v) = circle(mu_e, 42_164e3);
        let (llo_r, llo_v) = circle(mu_m, 1_837e3);
        let kinds: [(&str, Coast); 4] = [
            (
                "low Earth orbit",
                Coast::start(&table, earth, leo_r, leo_v, 0.0),
            ),
            (
                "geostationary",
                Coast::start(&table, earth, geo_r, geo_v, 0.0),
            ),
            (
                "toward the Moon",
                Coast::start(&table, earth, c.position, c.velocity, 0.0),
            ),
            (
                "low lunar orbit",
                Coast::start(&table, moon, llo_r, llo_v, 0.0),
            ),
        ];
        let frame = 100_000.0 / 60.0;
        for (name, coast) in kinds {
            let kepler = coast.is_kepler();
            let mut c = coast;
            let mut h = 0;
            let frames = 150;
            let t = std::time::Instant::now();
            for i in 1..=frames {
                c.advance(&table, frame * i as f64, &mut h);
            }
            let us = t.elapsed().as_secs_f64() * 1e6 / frames as f64;
            println!(
                "{name}: {us:.1} us a frame (kepler {kepler}), {} ships in 0.5 ms",
                (500.0 / us) as u64
            );
        }
    }
}
