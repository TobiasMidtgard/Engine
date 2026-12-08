//! The swash band: waves running up a beach, thinning out and draining back.
//!
//! The dispersive surface ([`crate::surface`]) and the ripple grid see dry land as a wall: the
//! waterline never moves, and a wake that reaches a beach only darkens the sand
//! ([`crate::shore`]). Here a narrow strip along the shore runs the full shallow-water
//! equations, which keep their nonlinear terms and let water flood dry ground and leave it
//! again. A wave shoals into a bore, the bore collapses on the sand and climbs it like a
//! thrown ball, slows, thins out and slides back down until the next one meets it.
//!
//! - **Scheme.** Finite volumes on a cell-centred grid. Each face's flux is HLL on the
//!   hydrostatic reconstruction of Audusse et al. 2004 ("A fast and stable well-balanced
//!   scheme with hydrostatic reconstruction for shallow water flows"): depths at a face are
//!   cut to the higher of the two beds, so depth never goes negative and a lake at rest stays
//!   at rest over any bed, its waterline included. Second order (minmod slopes, SSP-RK2) where
//!   a cell and its neighbours are wet, first order at the wet/dry front. Velocities in thin
//!   water are desingularized as Kurganov & Petrova 2007 do. Friction is Manning's,
//!   semi-implicit (sand, n 0.025): it is what makes the backwash thin out and stop.
//! - **Forcing.** In a strip where the still water is [`RELAX_FROM_M`]–[`RELAX_TO_M`] deep,
//!   the state is blended toward the waves of the surface and the ripple grid (relaxation
//!   zones of numerical wave tanks, Jacobsen, Fuhrman & Fredsøe 2012): the strip lets their
//!   waves in and soaks up what the beach sends back. Deeper than that the swash is the
//!   surface's waves; shallower, it runs free.
//! - **Sand.** Water soaks into sand above the still level ([`INFILTRATION_MS`]), so the
//!   backwash carries less than the uprush (Turner & Masselink 1998). Each cell remembers
//!   being wet: the glassy sheen goes in seconds, the darkening in a minute or two (wet sand
//!   is darker because light is trapped in the water between the grains, Lekner & Dorf 1988).
//! - **Foam** rides the flow as a tracer, is made where a bore front steepens and at the tip
//!   of the uprush, and is stranded where the water drains: the swash mark at the top of
//!   each run.
//!
//! - **Things standing in it** (feet, a wader, a beached hull) press on the water as a
//!   surface pressure head, the hull pressure patch of Havelock (1908) that the dispersive
//!   surface uses too: the water flows away from under them and round them, piles up in
//!   front of a moving one and leaves a wake behind. Their wash drags the water along and
//!   they churn foam. Coupling by displaced volume as in Chentanez & Müller's shallow-water
//!   rigid bodies (2010) comes to the same at rest; the pressure keeps the scheme's balance.
//!
//! The renderer runs it on the GPU (`render/swash.rs`, `swash.wgsl`) in step with this
//! reference, which the tests use.

use std::sync::Arc;

use bevy_tasks::Task;
use bevy_tasks::futures::check_ready;
use engine_core::tasks::AsyncComputeTaskPool;

use engine_core::math::{DVec2, DVec3, Vec2};
use engine_core::prelude::*;
use engine_world::Ground;

use crate::ripples::Disturbance;
use crate::state::BodyState;

/// Cells per side.
pub const N: usize = 512;
/// Cell size, meters (two to a ripple cell's 0.25 m).
pub const CELL_M: f32 = 0.125;
/// Cells per side of a tile: what is stepped or left asleep together.
pub const TILE: usize = 16;
/// Water this deep or less counts as dry (for drawing, the sand and the foam), meters.
pub const DRY_M: f32 = 5e-4;
/// Depth below which velocities are desingularized (Kurganov & Petrova), meters.
const H_EPS: f32 = 1e-3;
/// Still water this deep or less runs free, meters.
pub const RELAX_FROM_M: f32 = 0.45;
/// Still water this deep or more is the surface's own waves, meters.
pub const RELAX_TO_M: f32 = 0.9;
/// Ground higher than this over the still level never takes part, meters (twice the
/// highest run-up a wake sends up a steep shore).
pub const BAND_RISE_M: f32 = 0.6;
/// Manning's roughness of sand, s/m^(1/3).
pub const MANNING: f32 = 0.025;
/// How fast water soaks into sand above the still level, m/s (it soaks in at the water table
/// too: the swash film there drains into the beach).
pub const INFILTRATION_MS: f32 = 6e-4;
/// Fastest water anywhere, m/s.
pub const MAX_SPEED: f32 = 5.0;
/// Courant number of a step.
pub const CFL: f32 = 0.25;
/// Most steps a frame takes.
pub const MAX_STEPS: u32 = 8;
/// How long wet sand keeps its glassy sheen, seconds (the film soaks in).
pub const SHEEN_S: f32 = 4.0;
/// How long sand stays dark once the water has gone, seconds.
pub const DAMP_S: f32 = 90.0;
/// How long the foam stranded at the top of a run stays, seconds.
pub const MARK_S: f32 = 20.0;
/// Sand this little above the still level stays wet (the water table), meters.
pub const TABLE_M: f32 = 0.05;
/// Most pushes the swash takes in a step.
pub const MAX_PUSHES: usize = 64;
/// Most pours the swash takes in a frame.
pub const MAX_POURS: usize = 8;
/// How fast a push's wash drags the water toward its own velocity, per second.
pub const STIR_RATE: f32 = 8.0;
/// Deepest a push presses, meters.
pub const MAX_PRESS_M: f32 = 1.0;
/// Cells of the swash per cell of [`SwashReach`] (1 m).
pub const REACH_BLOCK: usize = 8;

/// Cell size by simulation quality, meters: a quarter meter, [`CELL_M`], a twelfth of a meter
/// and a sixteenth (256, 512, 768 and 1024 cells across the 64 m window). The step shortens
/// with the cell, so a tier up costs about three times the last on the same shore.
pub fn cell_for(quality: engine_world::QualityPreset) -> f32 {
    use engine_world::QualityPreset as Q;
    match quality {
        Q::Low => 0.25,
        Q::Medium => CELL_M,
        Q::High => 1.0 / 12.0,
        Q::Ultra => 0.0625,
    }
}

/// Most cells per side (the finest tier).
pub const MAX_N: usize = 1024;

/// Most steps a frame takes on cells of `cell` m (a frame of 1/30 s wants 6 at [`CELL_M`],
/// 12 at half of it).
pub fn max_steps(cell: f32) -> u32 {
    ((MAX_STEPS as f32 * CELL_M / cell).ceil() as u32).clamp(MAX_STEPS / 2, 2 * MAX_STEPS)
}

/// Cells per cell of [`SwashReach`] (1 m) on a grid of `cell` m cells.
pub fn reach_block(cell: f32) -> usize {
    ((1.0 / cell).round() as usize).max(1)
}

/// Where the swash takes over from the surface's waves, by how high they come in.
///
/// Waves break where the water is little deeper than they are high (H/d ≈ 0.78, McCowan
/// 1894; 0.55 to 0.8 on beaches, Battjes 1974), and it is the shallow-water equations that
/// turn a wave into a bore there: the strip that feeds them the surface's waves has to lie
/// outside the breakers. A boat's wake on a lake breaks on the last meter of sand (the
/// default); a half-meter swell needs the strip a meter and more deep, and the whole of the
/// surf zone inside it runs free: shoaling, breaking, the bores crossing the shallows,
/// washing round rocks, up the sand and back.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Strip {
    /// Still water this deep or less runs free, meters.
    pub from_m: f32,
    /// Still water this deep or more is the surface's own waves, meters.
    pub to_m: f32,
    /// Ground higher than this over the still level never takes part, meters.
    pub rise_m: f32,
}

impl Default for Strip {
    fn default() -> Self {
        Self {
            from_m: RELAX_FROM_M,
            to_m: RELAX_TO_M,
            rise_m: BAND_RISE_M,
        }
    }
}

impl Strip {
    /// The strip for waves of significant height `hs` m: free from where the water is twice
    /// as deep as they are high (outside the break point of the highest, which run to 1.5 to
    /// 2 Hs), in quarter-meter steps so a gust doesn't move it.
    pub fn for_waves(hs: f32) -> Self {
        let hs = (hs.max(0.0) / 0.25).ceil() * 0.25;
        let from = (2.0 * hs).clamp(RELAX_FROM_M, 3.0);
        Self {
            from_m: from,
            to_m: 2.0 * from,
            // Run-up on a beach is about the wave's height (Hunt 1959), twice it up a rock.
            rise_m: (2.0 * hs).clamp(BAND_RISE_M, 3.0),
        }
    }

    /// The wave height to lay the strip out for, from the waves' height now (`hs`) and the
    /// height it is laid out for (`laid`): the next quarter meter up, kept until the waves
    /// outgrow it by 6 cm or fall 40 cm under it. A sea hovering about a step would
    /// otherwise lay the shallows out again every few seconds, and each time they start
    /// from rest.
    pub fn step_for(hs: f32, laid: f32) -> f32 {
        if hs <= laid + 0.06 && hs > laid - 0.4 {
            laid
        } else {
            (hs.max(0.0) / 0.25).ceil() * 0.25
        }
    }

    /// How much of the surface's waves water `depth` deep (still) takes: Jacobsen's
    /// exponential ramp, 0 at `from_m` and shallower, 1 at `to_m`.
    pub fn weight(&self, depth: f32) -> f32 {
        let s = ((depth - self.from_m) / (self.to_m - self.from_m)).clamp(0.0, 1.0);
        ((s.powf(3.5)).exp() - 1.0) / (std::f32::consts::E - 1.0)
    }

    /// Whether a cell of still depth `depth` (negative: ground over the still level) takes
    /// part.
    pub fn holds(&self, depth: f32) -> bool {
        depth < self.to_m && depth > -self.rise_m
    }

    /// The fastest a wave runs in the band, m/s: over the strip's depth with a crest on it.
    pub fn wave_speed(&self) -> f32 {
        (G * (self.to_m + 0.6)).sqrt()
    }
}

/// A rock standing in the shallows or on a beach: the swash runs round it, piles up against
/// its weather side and leaves a wake behind (the shallow-water equations over a bed that
/// rises out of the water, Audusse's reconstruction keeping the water off it). On an entity
/// at the rock's foot: an ellipse on the ground, domed.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
#[require(Transform)]
pub struct ShoreRock {
    /// Half its length and width on the ground, world meters (along the entity's x and z;
    /// the entity's scale is not applied).
    pub half_m: Vec2,
    /// How far its top stands over the entity, world meters.
    pub top_m: f32,
}

/// A [`ShoreRock`]'s own surface, on the same entity: the swash then runs over the rock as it
/// is drawn (its ledges, its flat top, its real waterline) in place of the dome, so what the
/// water leaves wet, where it stands against the rock and where its run-off lands are the
/// rock's own.
#[derive(Component, Debug, Clone)]
pub struct RockRelief {
    /// Half the length and width the heights cover, world meters (along the entity's x and
    /// z, about the entity; the entity's scale is not applied).
    pub half_m: Vec2,
    /// Heights along x and along z.
    pub n: [usize; 2],
    /// The rock's top over the entity at each, world meters, row by row (x runs fastest);
    /// `NEG_INFINITY` where there is no rock.
    pub heights: Arc<[f32]>,
}

impl PartialEq for RockRelief {
    fn eq(&self, other: &Self) -> bool {
        // (The same heights, shared, in all but the frame a rock changes: compared each frame.)
        self.half_m == other.half_m
            && self.n == other.n
            && (Arc::ptr_eq(&self.heights, &other.heights) || self.heights == other.heights)
    }
}

impl RockRelief {
    /// The top of a mesh's `triangles` (in the entity's frame, world meters), read every
    /// `step` m or so (no more than 128 heights a side).
    pub fn from_triangles(triangles: impl IntoIterator<Item = [Vec3; 3]>, step: f32) -> Self {
        let triangles: Vec<[Vec3; 3]> = triangles.into_iter().collect();
        let half = triangles
            .iter()
            .flatten()
            .fold(Vec2::ZERO, |h, p| h.max(Vec2::new(p.x.abs(), p.z.abs())))
            .max(Vec2::splat(step));
        let n = [half.x, half.y].map(|h| ((2.0 * h / step).ceil() as usize + 1).clamp(2, 128));
        let at = |i: usize, j: usize| {
            Vec2::new(i as f32 / (n[0] - 1) as f32, j as f32 / (n[1] - 1) as f32) * 2.0 * half
                - half
        };
        let mut heights = vec![f32::NEG_INFINITY; n[0] * n[1]];
        for [a, b, c] in triangles {
            let (a2, b2, c2) = (
                Vec2::new(a.x, a.z),
                Vec2::new(b.x, b.z),
                Vec2::new(c.x, c.z),
            );
            let area = (b2 - a2).perp_dot(c2 - a2);
            if area.abs() < 1e-9 {
                continue;
            }
            let lo = (a2.min(b2).min(c2) + half) / (2.0 * half);
            let hi = (a2.max(b2).max(c2) + half) / (2.0 * half);
            let span = |lo: f32, hi: f32, n: usize| {
                let m = (n - 1) as f32;
                ((lo * m).ceil().max(0.0) as usize)..=((hi * m).floor().min(m) as usize)
            };
            for j in span(lo.y, hi.y, n[1]) {
                for i in span(lo.x, hi.x, n[0]) {
                    let p = at(i, j);
                    let wb = (p - a2).perp_dot(c2 - a2) / area;
                    let wc = (b2 - a2).perp_dot(p - a2) / area;
                    if wb < -1e-4 || wc < -1e-4 || wb + wc > 1.0001 {
                        continue;
                    }
                    let y = a.y + (b.y - a.y) * wb + (c.y - a.y) * wc;
                    let h = &mut heights[j * n[0] + i];
                    *h = h.max(y);
                }
            }
        }
        Self {
            half_m: half,
            n,
            heights: heights.into(),
        }
    }

    /// The rock's top over the entity at `l` (the entity's x and z, meters), `None` beside
    /// the rock.
    pub fn height(&self, l: Vec2) -> Option<f32> {
        let m = Vec2::new((self.n[0] - 1) as f32, (self.n[1] - 1) as f32);
        let g = (l + self.half_m) / (2.0 * self.half_m) * m;
        if g.x < 0.0 || g.y < 0.0 || g.x > m.x || g.y > m.y {
            return None;
        }
        let (i, j) = (
            (g.x as usize).min(self.n[0] - 2),
            (g.y as usize).min(self.n[1] - 2),
        );
        let f = g - Vec2::new(i as f32, j as f32);
        let node = |di: usize, dj: usize| self.heights[(j + dj) * self.n[0] + i + di];
        // Among the heights round it that the rock has (its outline runs between them);
        // none where the nearest has none.
        if !node(f.x.round() as usize, f.y.round() as usize).is_finite() {
            return None;
        }
        let (mut sum, mut weight) = (0.0, 0.0);
        for (di, dj, w) in [
            (0, 0, (1.0 - f.x) * (1.0 - f.y)),
            (1, 0, f.x * (1.0 - f.y)),
            (0, 1, (1.0 - f.x) * f.y),
            (1, 1, f.x * f.y),
        ] {
            let h = node(di, dj);
            if h.is_finite() {
                sum += h * w;
                weight += w;
            }
        }
        (weight > 0.0).then(|| sum / weight)
    }
}

/// A [`ShoreRock`] in the world.
#[derive(Debug, Clone, PartialEq)]
pub struct RockShape {
    /// World x/z of its middle.
    pub center: DVec2,
    /// World height of its foot.
    pub foot: f64,
    pub half_m: Vec2,
    pub top_m: f32,
    /// Turn about the vertical, radians.
    pub yaw: f32,
    /// Its own surface, where it has told it.
    pub relief: Option<RockRelief>,
}

impl RockShape {
    /// World height of the rock's surface at world x/z `p` (`None` beside it): its
    /// [`RockRelief`], or without one a dome that keeps two thirds of its height to the rim,
    /// so its sides are walls to the water.
    pub fn height(&self, p: DVec2) -> Option<f64> {
        let d = (p - self.center).as_vec2();
        let (s, c) = self.yaw.sin_cos();
        let l = Vec2::new(c * d.x - s * d.y, s * d.x + c * d.y);
        if let Some(relief) = &self.relief {
            return relief.height(l).map(|h| self.foot + h as f64);
        }
        let l = l / self.half_m.max(Vec2::splat(0.05));
        let r2 = l.length_squared();
        (r2 < 1.0).then_some(self.foot + (self.top_m * (1.0 - 0.35 * r2)) as f64)
    }

    /// Its reach from its middle, meters.
    pub fn radius(&self) -> f64 {
        match &self.relief {
            Some(relief) => relief.half_m.length() as f64,
            None => self.half_m.max_element() as f64,
        }
    }
}

/// A bore front steeper than this foams.
pub const BORE_SLOPE: f32 = 0.3;
/// Foam a bore front makes per second.
const BORE_FOAM: f32 = 4.0;
/// The tip of the uprush foams when this thin and this fast (m, m/s).
const TIP_DEPTH_M: f32 = 0.02;
const TIP_SPEED_MS: f32 = 0.4;
const TIP_FOAM: f32 = 2.0;
/// Foam a breaking crest of energy 1 makes per second.
const CREST_FOAM: f32 = 8.0;
/// Air a breaking crest of energy 1 drives under the surface per second (0..1 of a full
/// plume), and how long the plume takes to rise out, seconds: the white water left behind a
/// bore is bubbles under the surface for a second or two after the foam on it has thinned
/// (Deane & Stokes 2002: the plume's large bubbles are gone within a second, the small ones
/// stay for tens).
const AIR_RATE: f32 = 5.0;
pub const AIR_LIFE_S: f32 = 2.6;
/// How long the air stays in a sheet a few centimeters deep, s: it has no way to rise.
pub const AIR_THIN_S: f32 = 0.45;
/// Two waves meet head-on where the water this many cells either side runs at each other,
/// from [`CLASH_FROM`] m/s each (nothing) to [`CLASH_FULL`] (all of it).
const CLASH_CELLS: usize = 3;
/// Foam packed thicker than this opens into lace within [`FOAM_THICK_S`] seconds (its big
/// bubbles burst); the lace lasts the foam's life.
const FOAM_THICK: f32 = 0.4;
const FOAM_THICK_S: f32 = 0.7;
const CLASH_FROM: f32 = 0.5;
const CLASH_FULL: f32 = 2.0;
/// What throws spray is held this long, s, so a meeting that lasts a frame is not missed
/// between two readings of it.
const CREST_HOLD_S: f32 = 0.15;
/// Sand stirred up: water whose speed² over depth^⅓ (what the bed's drag goes with, Manning)
/// passes [`SILT_FROM`] m^(5/3)/s² starts to carry it, and is full of it at [`SILT_FULL`];
/// it comes up in under a second and settles in a few.
const SILT_FROM: f32 = 0.3;
const SILT_FULL: f32 = 3.0;
const SILT_UP_S: f32 = 0.4;
pub const SILT_DOWN_S: f32 = 2.5;
/// A dry neighbour whose ground stands this far over the water is a wall to it (a rock, a
/// quay), not sand it will climb, meters.
const WALL_M: f32 = 0.05;
const G: f32 = 9.81;

/// Hermite step from 0 at `e0` to 1 at `e1`.
#[inline]
fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// What breaking leaves in a cell besides the foam riding on it (each 0..1 but `crest`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Froth {
    /// Air under the surface: the pale plume behind a bore.
    pub air: f32,
    /// How hard the water is breaking here now (0 calm, 1 a bore's front, up to 2 where it
    /// hits a rock): what throws spray.
    pub crest: f32,
    /// Sand in suspension.
    pub silt: f32,
}

/// How hard water is breaking in a cell (see [`Froth::crest`]): `h` deep, moving at `v`,
/// its surface sloping by `grad`, its velocity diverging by `div` (1/s), running at
/// `into_wall` m/s into ground that stands over it, and the water either side of it closing
/// on it at `closing` m/s (two waves meeting head-on).
#[inline]
pub fn crest_energy(h: f32, v: Vec2, grad: Vec2, div: f32, into_wall: f32, closing: f32) -> f32 {
    let speed = v.length();
    let deep = smooth(0.03, 0.12, h);
    // A bore's front: steep, and the water running up it.
    let front = if grad.dot(v) < 0.0 {
        smooth(0.6 * BORE_SLOPE, 1.6 * BORE_SLOPE, grad.length()) * smooth(0.3, 1.2, speed)
    } else {
        0.0
    };
    // Water piling into itself: a plunging crest, two washes meeting.
    let meet = ((-div - 1.1) * 0.22).clamp(0.0, 1.0);
    // Thrown against a rock, or against water coming the other way.
    let wall = 1.5 * smooth(0.4, 2.0, into_wall) + 1.5 * smooth(CLASH_FROM, CLASH_FULL, closing);
    ((front + meet + wall) * deep).min(2.0)
}

/// A cell's water: depth (m) and discharge (m²/s) along x and z, and foam carried along
/// (concentration × depth, m).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Cell {
    pub h: f32,
    pub hu: f32,
    pub hv: f32,
    pub hc: f32,
}

impl Cell {
    fn axpy(self, a: f32, o: Cell) -> Cell {
        Cell {
            h: self.h + a * o.h,
            hu: self.hu + a * o.hu,
            hv: self.hv + a * o.hv,
            hc: self.hc + a * o.hc,
        }
    }

    fn lerp(self, o: Cell, t: f32) -> Cell {
        self.axpy(t, o.axpy(-1.0, self))
    }
}

/// What the surface and the ripple grid want the water to do over a cell: height over the
/// still level (m), velocity (world x/z, m/s), foam (0..1).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Target {
    pub eta: f32,
    pub vel: Vec2,
    pub foam: f32,
}

/// What a cell's sand remembers of the water (each 0..1, `reach` in meters).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Sand {
    /// The film's sheen: 1 while covered, gone in about [`SHEEN_S`].
    pub sheen: f32,
    /// Darkening: 1 while covered, gone in about [`DAMP_S`].
    pub damp: f32,
    /// Foam stranded where the water drained.
    pub mark: f32,
    /// Foam on the water while covered.
    pub foam: f32,
}

/// Desingularized velocity of discharge `q` in water `h` deep (Kurganov & Petrova 2007, eq.
/// 2.17): q/h where the water is deep, going to 0 as it thins out.
#[inline]
pub fn velocity(h: f32, q: f32) -> f32 {
    let h4 = h * h * h * h;
    let v = std::f32::consts::SQRT_2 * h * q / (h4 + h4.max(H_EPS * H_EPS * H_EPS * H_EPS)).sqrt();
    v.clamp(-MAX_SPEED, MAX_SPEED)
}

/// Minmod of three: 0 where they disagree in sign, else the smallest.
#[inline]
fn minmod(a: f32, b: f32, c: f32) -> f32 {
    if a > 0.0 && b > 0.0 && c > 0.0 {
        a.min(b).min(c)
    } else if a < 0.0 && b < 0.0 && c < 0.0 {
        a.max(b).max(c)
    } else {
        0.0
    }
}

/// Limited slope (per cell) of `l`, `c`, `r`, with θ 1.3 (generalized minmod).
#[inline]
pub fn slope(l: f32, c: f32, r: f32) -> f32 {
    const THETA: f32 = 1.3;
    minmod(THETA * (c - l), 0.5 * (r - l), THETA * (r - c))
}

/// One side of a face: depth, bed, velocity across and along it, foam concentration.
#[derive(Debug, Clone, Copy, Default)]
pub struct Side {
    pub h: f32,
    pub b: f32,
    pub un: f32,
    pub ut: f32,
    pub c: f32,
}

/// The flux through a face between `l` and `r` (normal along +x or +z): (depth, normal
/// discharge, tangential discharge, foam), plus the hydrostatic corrections each side adds
/// to its normal momentum (Audusse et al. 2004). Zero where both sides are dry.
#[inline]
pub fn face_flux(l: Side, r: Side) -> ([f32; 4], f32, f32) {
    let b = l.b.max(r.b);
    let hl = (l.h + l.b - b).max(0.0);
    let hr = (r.h + r.b - b).max(0.0);
    let corr_l = 0.5 * G * (l.h * l.h - hl * hl);
    let corr_r = 0.5 * G * (r.h * r.h - hr * hr);
    if hl <= 0.0 && hr <= 0.0 {
        return ([0.0; 4], corr_l, corr_r);
    }
    let (cl, cr) = ((G * hl).sqrt(), (G * hr).sqrt());
    let sl = (l.un - cl).min(r.un - cr);
    let sr = (l.un + cl).max(r.un + cr);
    let flux = |h: f32, s: Side| [h * s.un, h * s.un * s.un + 0.5 * G * h * h, h * s.un * s.ut];
    let (fl, fr) = (flux(hl, l), flux(hr, r));
    let f = if sl >= 0.0 {
        fl
    } else if sr <= 0.0 {
        fr
    } else {
        let ul = [hl, hl * l.un, hl * l.ut];
        let ur = [hr, hr * r.un, hr * r.ut];
        let k = 1.0 / (sr - sl);
        [0, 1, 2].map(|m| (sr * fl[m] - sl * fr[m] + sl * sr * (ur[m] - ul[m])) * k)
    };
    // Foam goes with the water, from upwind.
    let c = if f[0] >= 0.0 { l.c } else { r.c };
    ([f[0], f[1], f[2], f[0] * c], corr_l, corr_r)
}

/// The swash over a square grid.
#[derive(Debug, Clone)]
pub struct SwashField {
    /// Cells per side.
    pub n: usize,
    /// Cell size, meters.
    pub cell: f32,
    /// World x/z of the corner of cell (0, 0).
    pub origin: DVec2,
    /// World height the heights here are measured from.
    pub datum: f64,
    /// Ground per cell, over `datum`, meters.
    pub bed: Vec<f32>,
    /// Still water level per cell over `datum` (`NAN` where no water lies).
    pub still: Vec<f32>,
    /// How much of the surface's waves a cell takes each step: 1 in deep water (it is the
    /// surface), 0 where it runs free.
    pub relax: Vec<f32>,
    /// The water.
    pub water: Vec<Cell>,
    /// What the sand remembers.
    pub sand: Vec<Sand>,
    /// Highest water level reached per cell since it was last taken (`take_reach`), over
    /// `datum` (`NEG_INFINITY` where none).
    pub reach: Vec<f32>,
    /// The surface's waves per cell (set before each step).
    pub target: Vec<Target>,
    /// Pressure head of what stands in the water, per cell, meters ([`Self::push`]).
    pub press: Vec<f32>,
    /// Tiles that take part (the shore runs through them).
    pub band: Vec<bool>,
    /// Steps taken in the last frame.
    pub steps: u32,
    /// Whether the bed drags on the water (off for the analytic tests).
    pub friction: bool,
    /// Where the surface's waves come in.
    pub strip: Strip,
    /// What breaking leaves per cell.
    pub froth: Vec<Froth>,
    // Scratch: the state at the start of the step, the change, and limited slopes per cell
    // ((depth, level, u, v) along x, then along z).
    start: Vec<Cell>,
    change: Vec<Cell>,
    slopes: Vec<[[f32; 4]; 2]>,
    vel: Vec<Vec2>,
    /// Tiles the step touches: the band and its neighbours.
    reach_tiles: Vec<bool>,
}

impl SwashField {
    /// An empty field (all dry, nothing in the band).
    pub fn new(n: usize, cell: f32) -> Self {
        assert!(n.is_multiple_of(TILE), "the grid is whole tiles");
        let cells = n * n;
        let tiles = (n / TILE) * (n / TILE);
        Self {
            n,
            cell,
            origin: DVec2::ZERO,
            datum: 0.0,
            bed: vec![0.0; cells],
            still: vec![f32::NAN; cells],
            relax: vec![0.0; cells],
            water: vec![Cell::default(); cells],
            sand: vec![Sand::default(); cells],
            reach: vec![f32::NEG_INFINITY; cells],
            target: vec![Target::default(); cells],
            press: vec![0.0; cells],
            band: vec![false; tiles],
            steps: 0,
            friction: true,
            strip: Strip::default(),
            froth: vec![Froth::default(); cells],
            start: vec![Cell::default(); cells],
            change: vec![Cell::default(); cells],
            slopes: vec![[[0.0; 4]; 2]; cells],
            vel: vec![Vec2::ZERO; cells],
            reach_tiles: vec![false; tiles],
        }
    }

    /// World x/z of cell (i, j)'s center.
    pub fn cell_center(&self, i: usize, j: usize) -> DVec2 {
        self.origin + DVec2::new(i as f64 + 0.5, j as f64 + 0.5) * self.cell as f64
    }

    /// How much of the surface's waves water `depth` deep (still) takes under the default
    /// [`Strip`]: 0 at [`RELAX_FROM_M`] and shallower, 1 at [`RELAX_TO_M`].
    pub fn relax_weight(depth: f32) -> f32 {
        Strip::default().weight(depth)
    }

    /// Lay the field over the ground: `ground` and `still` per cell (world heights at world
    /// x/z; `None` still where no water lies), heights measured from `datum`. The water starts
    /// at rest, the sand dry.
    pub fn lay(
        &mut self,
        origin: DVec2,
        datum: f64,
        ground: &dyn Fn(DVec2) -> f64,
        still: &dyn Fn(DVec2) -> Option<f64>,
    ) {
        self.origin = origin;
        self.datum = datum;
        let n = self.n;
        for j in 0..n {
            for i in 0..n {
                let k = j * n + i;
                let p = self.cell_center(i, j);
                self.bed[k] = (ground(p) - datum) as f32;
                self.still[k] = still(p).map_or(f32::NAN, |s| (s - datum) as f32);
            }
        }
        self.settle();
    }

    /// After the bed or the still levels changed: the strip's weights, the band, and the
    /// water at rest.
    pub fn settle(&mut self) {
        let n = self.n;
        let t = n / TILE;
        self.band.fill(false);
        for k in 0..n * n {
            let (b, s) = (self.bed[k], self.still[k]);
            let depth = if s.is_nan() { -1.0 } else { s - b };
            self.relax[k] = if s.is_nan() {
                0.0
            } else {
                self.strip.weight(depth)
            };
            self.water[k] = Cell {
                h: depth.max(0.0),
                ..Cell::default()
            };
            if !s.is_nan() && self.strip.holds(depth) {
                let (i, j) = (k % n, k / n);
                self.band[(j / TILE) * t + i / TILE] = true;
            }
        }
        self.sand.fill(Sand::default());
        self.froth.fill(Froth::default());
        self.reach.fill(f32::NEG_INFINITY);
        self.target.fill(Target::default());
        self.mark_reach_tiles();
    }

    fn mark_reach_tiles(&mut self) {
        let t = self.n / TILE;
        self.reach_tiles.fill(false);
        for tj in 0..t {
            for ti in 0..t {
                if !self.band[tj * t + ti] {
                    continue;
                }
                for dj in -1i32..=1 {
                    for di in -1i32..=1 {
                        let (x, z) = (ti as i32 + di, tj as i32 + dj);
                        if x >= 0 && z >= 0 && (x as usize) < t && (z as usize) < t {
                            self.reach_tiles[z as usize * t + x as usize] = true;
                        }
                    }
                }
            }
        }
    }

    /// Every tile takes part (the tests' small basins).
    pub fn band_everywhere(&mut self) {
        self.band.fill(true);
        self.mark_reach_tiles();
    }

    /// Water level over `datum` at cell `k`.
    pub fn level(&self, k: usize) -> f32 {
        self.bed[k] + self.water[k].h
    }

    /// Water held in the band, m³.
    pub fn volume(&self) -> f64 {
        let a = (self.cell * self.cell) as f64;
        self.water.iter().map(|c| c.h as f64 * a).sum()
    }

    /// Cells of tiles in `tiles`, row by row.
    fn cells_of(&self, tiles: &[bool]) -> Vec<usize> {
        let (n, t) = (self.n, self.n / TILE);
        let mut out = Vec::new();
        for j in 0..n {
            let tj = j / TILE;
            for ti in 0..t {
                if tiles[tj * t + ti] {
                    out.extend((ti * TILE..(ti + 1) * TILE).map(|i| j * n + i));
                }
            }
        }
        out
    }

    /// Run `dt` seconds: as many steps as the fastest wave allows (at most [`MAX_STEPS`];
    /// past that the frame is cut short), each blended toward `target` in the strip; then
    /// the sand and the foam.
    pub fn step(&mut self, dt: f32, foam_life_s: f32) {
        let cells = self.cells_of(&self.reach_tiles.clone());
        let band = self.cells_of(&self.band.clone());
        let mut left = dt;
        self.steps = 0;
        let most = max_steps(self.cell);
        while left > 1e-6 && self.steps < most {
            let mut fastest = 0.0f32;
            for &k in &band {
                let c = self.water[k];
                if c.h > DRY_M {
                    let v = Vec2::new(velocity(c.h, c.hu), velocity(c.h, c.hv));
                    fastest = fastest.max(v.x.abs().max(v.y.abs()) + (G * c.h).sqrt());
                }
            }
            let mut sub = if fastest > 0.0 {
                CFL * self.cell / fastest
            } else {
                left
            };
            // Even steps over what is left, so the last isn't a sliver.
            sub = left / (left / sub).ceil();
            self.rk2(sub, &cells, &band);
            self.relax_toward_target(&band);
            left -= sub;
            self.steps += 1;
        }
        self.after_frame(dt, foam_life_s, &band);
    }

    /// One SSP-RK2 step (Shu & Osher) of `dt`.
    fn rk2(&mut self, dt: f32, cells: &[usize], band: &[usize]) {
        for &k in cells {
            self.start[k] = self.water[k];
        }
        self.rates(cells, band);
        for &k in band {
            self.water[k] = self.water[k].axpy(dt, self.change[k]);
            clamp_cell(&mut self.water[k]);
        }
        self.rates(cells, band);
        for &k in band {
            let euler = self.water[k].axpy(dt, self.change[k]);
            let mut c = self.start[k].lerp(euler, 0.5);
            clamp_cell(&mut c);
            self.water[k] = c;
        }
        // Friction and the sand soaking water up.
        let n_dt = if self.friction {
            G * MANNING * MANNING * dt
        } else {
            0.0
        };
        for &k in band {
            let c = &mut self.water[k];
            if c.h <= DRY_M {
                c.hu = 0.0;
                c.hv = 0.0;
                continue;
            }
            let speed = (velocity(c.h, c.hu).powi(2) + velocity(c.h, c.hv).powi(2)).sqrt();
            let keep = 1.0 / (1.0 + n_dt * speed / c.h.powf(4.0 / 3.0));
            c.hu *= keep;
            c.hv *= keep;
            let s = self.still[k];
            if !s.is_nan() && self.bed[k] > s {
                let was = c.h;
                c.h = (c.h - INFILTRATION_MS * dt).max(0.0);
                let kept = if was > 0.0 { c.h / was } else { 0.0 };
                c.hu *= kept;
                c.hv *= kept;
                c.hc *= kept;
            }
        }
    }

    /// d(water)/dt over `band` into `change` (`cells` are the band and a tile around it).
    fn rates(&mut self, cells: &[usize], band: &[usize]) {
        let n = self.n;
        let inv_dx = 1.0 / self.cell;
        // Velocities, then slopes (first order at the wet/dry front).
        for &k in cells {
            let c = &mut self.water[k];
            let v = Vec2::new(velocity(c.h, c.hu), velocity(c.h, c.hv));
            c.hu = c.h * v.x;
            c.hv = c.h * v.y;
            self.vel[k] = v;
        }
        let at = |i: isize, j: isize| -> usize {
            let m = n as isize - 1;
            (j.clamp(0, m) * n as isize + i.clamp(0, m)) as usize
        };
        for &k in cells {
            let (i, j) = ((k % n) as isize, (k / n) as isize);
            let wet = |k: usize| self.water[k].h > DRY_M;
            let nb = [at(i - 1, j), at(i + 1, j), at(i, j - 1), at(i, j + 1)];
            if !wet(k) || nb.iter().any(|&o| !wet(o)) {
                self.slopes[k] = [[0.0; 4]; 2];
                continue;
            }
            let q = |o: usize| {
                let c = self.water[o];
                [
                    c.h,
                    c.h + self.bed[o] + self.press[o],
                    self.vel[o].x,
                    self.vel[o].y,
                ]
            };
            let (c, w, e, s, nn) = (q(k), q(nb[0]), q(nb[1]), q(nb[2]), q(nb[3]));
            self.slopes[k] = [
                [0, 1, 2, 3].map(|m| slope(w[m], c[m], e[m])),
                [0, 1, 2, 3].map(|m| slope(s[m], c[m], nn[m])),
            ];
        }
        // One side of cell `k`'s face along `axis` (0 x, 1 z), `sign` +1 the far face.
        let side = |k: usize, axis: usize, sign: f32| -> Side {
            let c = self.water[k];
            let d = self.slopes[k][axis];
            let h = (c.h + 0.5 * sign * d[0]).max(0.0);
            let level = c.h + self.bed[k] + self.press[k] + 0.5 * sign * d[1];
            let (u, v) = (
                self.vel[k].x + 0.5 * sign * d[2],
                self.vel[k].y + 0.5 * sign * d[3],
            );
            let (un, ut) = if axis == 0 { (u, v) } else { (v, u) };
            Side {
                h,
                b: level - h,
                un,
                ut,
                c: if c.h > DRY_M {
                    (c.hc / c.h).clamp(0.0, 1.0)
                } else {
                    0.0
                },
            }
        };
        for &k in band {
            let (i, j) = ((k % n) as isize, (k / n) as isize);
            let mut d = Cell::default();
            for axis in 0..2 {
                let (lo, hi) = if axis == 0 {
                    (at(i - 1, j), at(i + 1, j))
                } else {
                    (at(i, j - 1), at(i, j + 1))
                };
                let near = side(k, axis, -1.0);
                let far = side(k, axis, 1.0);
                // The grid's edge is a wall: a mirrored cell beyond it.
                let mirror = |s: Side| Side { un: -s.un, ..s };
                let (first, last) = if axis == 0 {
                    (i == 0, i == n as isize - 1)
                } else {
                    (j == 0, j == n as isize - 1)
                };
                let beyond_hi = if last {
                    mirror(far)
                } else {
                    side(hi, axis, -1.0)
                };
                let beyond_lo = if first {
                    mirror(near)
                } else {
                    side(lo, axis, 1.0)
                };
                // Through the far face (this cell on the left) and the near one (on the right).
                let (f_hi, corr_l, _) = face_flux(far, beyond_hi);
                let (f_lo, _, corr_r) = face_flux(beyond_lo, near);
                // The bed's slope inside the cell (zero at first order).
                let source = -G * 0.5 * (near.h + far.h) * (far.b - near.b);
                let dn = -(f_hi[1] + corr_l - f_lo[1] - corr_r) + source;
                let dt_ = -(f_hi[2] - f_lo[2]);
                d.h -= (f_hi[0] - f_lo[0]) * inv_dx;
                d.hc -= (f_hi[3] - f_lo[3]) * inv_dx;
                if axis == 0 {
                    d.hu += dn * inv_dx;
                    d.hv += dt_ * inv_dx;
                } else {
                    d.hv += dn * inv_dx;
                    d.hu += dt_ * inv_dx;
                }
            }
            self.change[k] = d;
        }
    }

    /// Blend the strip toward the surface's waves.
    fn relax_toward_target(&mut self, band: &[usize]) {
        for &k in band {
            let r = self.relax[k];
            if r <= 0.0 {
                continue;
            }
            let t = self.target[k];
            let h = (self.still[k] + t.eta - self.bed[k] - self.press[k]).max(0.0);
            let want = Cell {
                h,
                hu: h * t.vel.x,
                hv: h * t.vel.y,
                hc: h * t.foam,
            };
            self.water[k] = self.water[k].lerp(want, r);
        }
    }

    /// Once a frame: foam made and fading, what the sand remembers, the highest reach.
    fn after_frame(&mut self, dt: f32, foam_life_s: f32, band: &[usize]) {
        let n = self.n;
        let fade = (-dt / foam_life_s.max(1e-3)).exp();
        let (sheen, damp, mark) = (
            (-dt / SHEEN_S).exp(),
            (-dt / DAMP_S).exp(),
            (-dt / MARK_S).exp(),
        );
        let inv_2dx = 0.5 / self.cell;
        for &k in band {
            let (i, j) = (k % n, k / n);
            let c = self.water[k];
            let mut sd = self.sand[k];
            let wet = c.h > DRY_M;
            if wet {
                let conc = (c.hc / c.h).clamp(0.0, 1.0);
                let v = Vec2::new(velocity(c.h, c.hu), velocity(c.h, c.hv));
                // A bore front: the surface steep and the water running into the slope.
                let lvl = |ii: usize, jj: usize| {
                    let o = jj * n + ii;
                    if self.water[o].h > DRY_M {
                        self.level(o)
                    } else {
                        self.level(k)
                    }
                };
                let (im, ip) = (i.saturating_sub(1), (i + 1).min(n - 1));
                let (jm, jp) = (j.saturating_sub(1), (j + 1).min(n - 1));
                let grad = Vec2::new(lvl(ip, j) - lvl(im, j), lvl(i, jp) - lvl(i, jm)) * inv_2dx;
                let mut make = 0.0;
                if grad.length() > BORE_SLOPE && grad.dot(v) < 0.0 {
                    make += BORE_FOAM * dt;
                }
                // Breaking: the front of a bore, water piling into itself, water thrown at a
                // rock. It foams, drives air under and stirs the sand up.
                let level = self.level(k);
                let mut into_wall = 0.0f32;
                let mut vel = [v; 4];
                let around = [
                    (ip, j, Vec2::X),
                    (im, j, -Vec2::X),
                    (i, jp, Vec2::Y),
                    (i, jm, -Vec2::Y),
                ];
                let flow = |ii: usize, jj: usize| {
                    let w = self.water[jj * n + ii];
                    (w.h > DRY_M).then(|| Vec2::new(velocity(w.h, w.hu), velocity(w.h, w.hv)))
                };
                let (ie, iw) = ((i + CLASH_CELLS).min(n - 1), i.saturating_sub(CLASH_CELLS));
                let (jn, js) = ((j + CLASH_CELLS).min(n - 1), j.saturating_sub(CLASH_CELLS));
                // (A few cells back from each neighbor, the other way.)
                let behind = [(iw, j), (ie, j), (i, js), (i, jn)];
                for (m, &(ii, jj, dir)) in around.iter().enumerate() {
                    let o = jj * n + ii;
                    let w = self.water[o];
                    if w.h > DRY_M {
                        vel[m] = Vec2::new(velocity(w.h, w.hu), velocity(w.h, w.hv));
                    } else if o != k && self.bed[o] > level + WALL_M {
                        // The water at a wall has stopped: what hits the wall is what comes
                        // on a few cells behind it.
                        let on = flow(behind[m].0, behind[m].1).map_or(0.0, |b| b.dot(dir));
                        into_wall = into_wall.max(v.dot(dir)).max(on);
                    }
                }
                let div = (vel[0].x - vel[1].x + vel[2].y - vel[3].y) * inv_2dx;
                // Two waves meeting head-on: the water a few cells either side running at
                // each other (a bore has still water ahead of it; here both sides come on).
                let mut closing = Vec2::ZERO;
                if let (Some(e), Some(w)) = (flow(ie, j), flow(iw, j)) {
                    closing.x = w.x.min(-e.x).max(0.0);
                }
                if let (Some(nn), Some(ss)) = (flow(i, jn), flow(i, js)) {
                    closing.y = ss.y.min(-nn.y).max(0.0);
                }
                let crest = crest_energy(c.h, v, grad, div, into_wall, closing.length());
                make += CREST_FOAM * crest * dt;
                let fr = &mut self.froth[k];
                fr.crest = crest.max(fr.crest * (-dt / CREST_HOLD_S).exp());
                // The air leaves a thin sheet in a moment: it has centimeters to rise.
                let air_life = AIR_THIN_S + (AIR_LIFE_S - AIR_THIN_S) * smooth(0.15, 1.0, c.h);
                fr.air = (fr.air * (-dt / air_life).exp() + AIR_RATE * crest * dt).min(1.0);
                let stir = v.length_squared() / c.h.max(0.02).cbrt();
                let want = smooth(SILT_FROM, SILT_FULL, stir).max(0.5 * crest.min(1.0));
                let rate = if want > fr.silt {
                    SILT_UP_S
                } else {
                    SILT_DOWN_S
                };
                fr.silt += (want - fr.silt) * (1.0 - (-dt / rate).exp());
                // The tip of the uprush: thin, fast, toward dry sand.
                let dry_ahead = {
                    let ahead = Vec2::new(v.x.signum(), v.y.signum());
                    let (ai, aj) = (
                        (i as i32 + ahead.x as i32).clamp(0, n as i32 - 1) as usize,
                        (j as i32 + ahead.y as i32).clamp(0, n as i32 - 1) as usize,
                    );
                    self.water[aj * n + ai].h <= DRY_M
                };
                if c.h < TIP_DEPTH_M && v.length() > TIP_SPEED_MS && dry_ahead {
                    make += TIP_FOAM * dt;
                }
                let all = (conc + make).min(1.0);
                let thick = (all - FOAM_THICK).max(0.0);
                let conc = (all - thick) * fade + thick * (-dt / FOAM_THICK_S).exp();
                self.water[k].hc = conc * c.h;
                sd.sheen = 1.0;
                sd.damp = 1.0;
                sd.foam = conc;
                let lv = self.bed[k] + c.h;
                self.reach[k] = self.reach[k].max(lv);
            } else {
                // Just drained: the foam it carried stays on the sand.
                if sd.sheen >= 1.0 {
                    sd.mark = sd.mark.max(sd.foam);
                }
                sd.foam = 0.0;
                self.water[k].hc = 0.0;
                self.froth[k] = Froth::default();
                let table = !self.still[k].is_nan() && self.bed[k] <= self.still[k] + TABLE_M;
                sd.sheen *= sheen;
                if !table {
                    sd.damp *= damp;
                }
                sd.mark *= mark;
            }
            self.sand[k] = sd;
        }
    }

    /// What stands in the water this frame (`dt` s): each push presses on it (its `depth` as a
    /// pressure head, a Gaussian of its radius as the ripple grid spreads it), drags it toward
    /// its `stir` and churns `foam` into it. The pressure stays until the next call.
    pub fn push(&mut self, pushes: &[Disturbance], dt: f32) {
        self.press.fill(0.0);
        let n = self.n as i64;
        let cell = self.cell as f64;
        let drag = 1.0 - (-STIR_RATE * dt).exp();
        for d in pushes.iter().take(MAX_PUSHES) {
            let r = d.radius.max(self.cell * 0.75);
            let reach = (r * 2.0 / self.cell).ceil() as i64;
            let c = ((d.pos - self.origin) / cell).floor();
            let (i0, i1) = ((c.x as i64 - reach).max(0), (c.x as i64 + reach).min(n - 1));
            let (j0, j1) = ((c.y as i64 - reach).max(0), (c.y as i64 + reach).min(n - 1));
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let k = (j * n + i) as usize;
                    let p = self.cell_center(i as usize, j as usize);
                    let dist = (p - d.pos).length() as f32 / r;
                    let g = (-2.0 * dist * dist).exp();
                    if g < 1e-3 {
                        continue;
                    }
                    self.press[k] = (self.press[k] + d.depth.max(0.0) * g).min(MAX_PRESS_M);
                    let w = &mut self.water[k];
                    if w.h <= DRY_M {
                        continue;
                    }
                    if let Some(s) = d.stir {
                        let v = Vec2::new(velocity(w.h, w.hu), velocity(w.h, w.hv));
                        let v = v + (s - v) * (drag * g);
                        w.hu = w.h * v.x;
                        w.hv = w.h * v.y;
                    }
                    w.hc = (w.hc + w.h * d.foam * g).min(w.h);
                }
            }
        }
    }

    /// Water that lands on the swash: each pour adds its depth, with the velocity it arrives
    /// with and its share of foam, over a Gaussian of its radius, on wet cells and dry sand
    /// alike. Only the band takes it.
    pub fn pour(&mut self, pours: &[Pour]) {
        let n = self.n as i64;
        let cell = self.cell as f64;
        for d in pours.iter().take(MAX_POURS) {
            let r = d.radius.max(self.cell * 0.75);
            let c = ((d.pos - self.origin) / cell).floor();
            let reach = |across: f32| ((r * 2.0 + across.abs()) / self.cell).ceil() as i64;
            let (ri, rj) = (reach(d.across.x), reach(d.across.y));
            let (i0, i1) = ((c.x as i64 - ri).max(0), (c.x as i64 + ri).min(n - 1));
            let (j0, j1) = ((c.y as i64 - rj).max(0), (c.y as i64 + rj).min(n - 1));
            for j in j0..=j1 {
                for i in i0..=i1 {
                    if !self.band[(j as usize / TILE) * (self.n / TILE) + i as usize / TILE] {
                        continue;
                    }
                    let p = self.cell_center(i as usize, j as usize);
                    let dist = d.dist(p, r);
                    if dist > 2.0 {
                        continue;
                    }
                    let add = d.depth_m * (-2.0 * dist * dist).exp();
                    let w = &mut self.water[(j * n + i) as usize];
                    if add < 0.0 {
                        // Drawn up out of it: what is left keeps its speed.
                        if w.h > DRY_M {
                            let keep = (w.h + add).max(0.0) / w.h;
                            w.h *= keep;
                            w.hu *= keep;
                            w.hv *= keep;
                            w.hc = (w.hc * keep + w.h * d.foam * (1.0 - keep)).min(w.h);
                        }
                        continue;
                    }
                    if add < 1e-6 {
                        continue;
                    }
                    w.h += add;
                    w.hu += add * d.vel.x;
                    w.hv += add * d.vel.y;
                    w.hc = (w.hc + add * d.foam).min(w.h);
                }
            }
        }
    }

    /// The highest level reached per cell since the last call (over `datum`), and forget it.
    pub fn take_reach(&mut self) -> Vec<f32> {
        std::mem::replace(&mut self.reach, vec![f32::NEG_INFINITY; self.n * self.n])
    }
}

/// Ground the world's height query doesn't know: a zone drawn as a mesh of its own (the
/// demo's tarn and its beach) tells the swash its shape. On an entity: `height` takes x/z
/// meters from the entity and answers meters above it, within `half_size` each way.
#[derive(Component, Clone)]
pub struct BeachGround {
    pub half_size: f32,
    pub height: Arc<dyn Fn(f32, f32) -> f32 + Send + Sync>,
}

/// `ENGINE_WATER_OLD_SURF` set: the shallows as before round 67 (a narrow strip at the
/// waterline in 12.5 cm cells, no rocks, no breaking energy), for before shots.
pub fn old_surf() -> bool {
    static OLD: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OLD.get_or_init(|| std::env::var_os("ENGINE_WATER_OLD_SURF").is_some())
}

/// The drawn ground at world x/z (world height) where a [`BeachGround`] covers it: the
/// highest of those that do (a cove's sand lying against a hill's foot).
pub fn beach_height(beaches: &[(DVec3, BeachGround)], x: f64, z: f64) -> Option<f64> {
    beaches
        .iter()
        .filter_map(|(c, g)| {
            let (lx, lz) = ((x - c.x) as f32, (z - c.z) as f32);
            (lx.abs() <= g.half_size && lz.abs() <= g.half_size)
                .then(|| c.y + (g.height)(lx, lz) as f64)
        })
        .reduce(f64::max)
}

/// Water coming down on the swash from above: a ball of it let go, a bucket emptied, a burst
/// pipe. The swash takes its volume and its momentum ([`SwashField::pour`]), so it spreads
/// as a wave that breaks, runs up the sand and carries what floats.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pour {
    /// World x/z of its middle.
    pub pos: DVec2,
    /// Gaussian radius, meters.
    pub radius: f32,
    /// Depth added at the middle, meters (negative: drawn up out of the water there).
    pub depth_m: f32,
    /// The velocity it lands with (world x/z, m/s).
    pub vel: Vec2,
    /// How much of it is white water, 0..1.
    pub foam: f32,
    /// Landing as a front and not a round heap: from `pos - across` to `pos + across`
    /// (world x/z, m), `radius` to either side of that line. Zero: round.
    pub across: Vec2,
}

impl Pour {
    /// `volume_m3` of water landing round `pos`, spread over `radius`.
    pub fn of(pos: DVec2, radius: f32, volume_m3: f32) -> Self {
        Self::front(pos, radius, Vec2::ZERO, volume_m3)
    }

    /// `volume_m3` of water landing along the line from `pos - across` to `pos + across`,
    /// spread `radius` to either side of it.
    pub fn front(pos: DVec2, radius: f32, across: Vec2, volume_m3: f32) -> Self {
        // A Gaussian exp(-2 d²/r²) holds π r²/2 of its height round a point and r √(π/2)
        // per meter of a line.
        let area = 0.5 * std::f32::consts::PI * radius * radius
            + 2.0 * across.length() * radius * std::f32::consts::FRAC_PI_2.sqrt();
        Self {
            pos,
            radius,
            depth_m: volume_m3 / area,
            vel: Vec2::ZERO,
            foam: 0.5,
            across,
        }
    }

    /// How far `p` is from where it lands, in radii.
    fn dist(&self, p: DVec2, radius: f32) -> f32 {
        let rel = (p - self.pos).as_vec2();
        let len2 = self.across.length_squared();
        let along = if len2 > 0.0 {
            (rel.dot(self.across) / len2).clamp(-1.0, 1.0)
        } else {
            0.0
        };
        (rel - self.across * along).length() / radius
    }
}

/// What the swash and the rest of the water hand each other across the simulation and the
/// renderer ([`crate::ripples::RippleField::swash_link`]): the pushes of the latest step, and
/// how wet the swash has left the sand.
#[derive(Debug, Default)]
pub struct SwashLink {
    pushes: parking_lot::Mutex<Arc<Vec<Disturbance>>>,
    pours: parking_lot::Mutex<Vec<Pour>>,
    reach: parking_lot::Mutex<Option<Arc<SwashReach>>>,
}

impl SwashLink {
    /// The pushes the ripple grid took this step (they replace the last step's).
    pub fn set_pushes(&self, pushes: Vec<Disturbance>) {
        *self.pushes.lock() = Arc::new(pushes);
    }

    /// The latest step's pushes.
    pub fn pushes(&self) -> Arc<Vec<Disturbance>> {
        self.pushes.lock().clone()
    }

    /// Water landing on the swash, kept until the renderer takes it ([`Self::take_pours`]):
    /// more in the same place adds to what waits there.
    pub fn add_pour(&self, pour: Pour) {
        let mut pours = self.pours.lock();
        if let Some(p) = pours.iter_mut().find(|p| {
            p.pos.distance_squared(pour.pos) < 0.01
                && (p.radius - pour.radius).abs() < 0.01
                && p.across.distance_squared(pour.across) < 0.01
        }) {
            let all = p.depth_m + pour.depth_m;
            if all > 0.0 {
                p.vel = (p.vel * p.depth_m + pour.vel * pour.depth_m) / all;
                p.foam = (p.foam * p.depth_m + pour.foam * pour.depth_m) / all;
            }
            p.depth_m = all;
        } else if pours.len() < MAX_POURS {
            pours.push(pour);
        }
    }

    /// What has landed since the last call.
    pub fn take_pours(&self) -> Vec<Pour> {
        std::mem::take(&mut *self.pours.lock())
    }

    /// Hand out how wet the sand is (the renderer reads it back from the GPU now and then).
    pub fn set_reach(&self, reach: Option<SwashReach>) {
        *self.reach.lock() = reach.map(Arc::new);
    }

    /// How wet the swash has left the sand, when it runs.
    pub fn reach(&self) -> Option<Arc<SwashReach>> {
        self.reach.lock().clone()
    }
}

/// How damp the swash has left the sand, per meter ([`REACH_BLOCK`] swash cells): the wettest
/// cell in each.
#[derive(Debug, Clone, PartialEq)]
pub struct SwashReach {
    /// World x/z of the corner.
    pub origin: DVec2,
    /// Cell size, meters.
    pub cell: f64,
    /// Cells per side.
    pub n: usize,
    /// Damp 0..1 per cell (row-major).
    pub damp: Vec<f32>,
    /// Where the water is breaking.
    pub surf: Arc<Vec<SurfSpot>>,
    /// World height the flow's levels are measured from.
    pub datum: f64,
    /// The water over each cell (row-major; empty when not read).
    pub flow: Vec<SurfFlow>,
}

/// The swash's water over a meter of shore: what a floating thing there rides on and is
/// carried by.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SurfFlow {
    /// Mean depth of its wet cells, meters.
    pub depth: f32,
    /// The water's mean velocity (world x/z, m/s).
    pub vel: Vec2,
    /// Its mean level over the datum ([`NO_LEVEL`] where the swash doesn't run free: dry
    /// sand, or the lake's own water in the strip and beyond).
    pub level: f32,
}

/// A meter of the swash where the water is breaking: what throws spray, and what a listener
/// hears as surf.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfSpot {
    /// World position, on the water.
    pub at: DVec3,
    /// The water's velocity there, m/s (world x/z).
    pub vel: Vec2,
    /// How hard it breaks ([`Froth::crest`]).
    pub energy: f32,
    /// How much of that is water thrown against a rock, a wall or water coming the other
    /// way (0..1).
    pub wall: f32,
    /// What throws it: the way the water is driven into the wall or into the water meeting
    /// it, and how fast, m/s (world x/z; zero for a bore's own front). The sheet it throws up
    /// stands across this.
    pub thrown: Vec2,
    /// How hard it was hit, as the speed of water coming on at a wall, m/s: what comes on
    /// behind the water at the wall (which has itself stopped, so `thrown` there is small
    /// however hard the wave came in); two waves meeting count by the slower one's speed
    /// less a walk's (0.8 m/s). 0 for a bore's own front.
    pub hit: f32,
}

impl SurfSpot {
    /// Breaking weaker than this is not worth a spot.
    pub const LEAST: f32 = 0.25;
}

impl SwashReach {
    /// How damp the sand is at world x/z (`None` outside).
    pub fn damp_at(&self, xz: DVec2) -> Option<f32> {
        let g = ((xz - self.origin) / self.cell).floor();
        if g.x < 0.0 || g.y < 0.0 || g.x >= self.n as f64 || g.y >= self.n as f64 {
            return None;
        }
        Some(self.damp[g.y as usize * self.n + g.x as usize])
    }

    /// The water at world x/z where the swash has some: (its level, world; its mean depth;
    /// its velocity).
    pub fn flow_at(&self, xz: DVec2) -> Option<(f64, f32, Vec2)> {
        let g = ((xz - self.origin) / self.cell).floor();
        if g.x < 0.0 || g.y < 0.0 || g.x >= self.n as f64 || g.y >= self.n as f64 {
            return None;
        }
        let f = self.flow.get(g.y as usize * self.n + g.x as usize)?;
        (f.level > NO_LEVEL * 0.5 && f.depth > 0.0).then_some((
            self.datum + f.level as f64,
            f.depth,
            f.vel,
        ))
    }

    /// The reach of a field's sand (the CPU's own, for tests and the CPU fallback).
    pub fn of(field: &SwashField) -> Self {
        let m = field.n / REACH_BLOCK;
        let mut damp = vec![0.0f32; m * m];
        for (k, s) in field.sand.iter().enumerate() {
            let (i, j) = ((k % field.n) / REACH_BLOCK, (k / field.n) / REACH_BLOCK);
            let d = &mut damp[j * m + i];
            *d = d.max(s.damp);
        }
        Self {
            origin: field.origin,
            cell: field.cell as f64 * REACH_BLOCK as f64,
            n: m,
            damp,
            surf: Arc::default(),
            datum: field.datum,
            flow: Vec::new(),
        }
    }
}

/// The ground and the still water under the swash grid, laid over the ripple grid's window
/// ([`crate::ripples::RippleField::swash`]).
#[derive(Debug, Clone, PartialEq)]
pub struct SwashBed {
    /// World x/z of the corner of cell (0, 0).
    pub origin: DVec2,
    /// Cells per side.
    pub n: usize,
    /// Cell size, meters.
    pub cell: f32,
    /// World height the heights are measured from.
    pub datum: f64,
    /// Ground per cell over `datum`, meters.
    pub bed: Vec<f32>,
    /// Still water level per cell over `datum` (`NAN` where none, or a stream runs).
    pub still: Vec<f32>,
    /// Tiles the shore runs through ([`TILE`]² cells each, row-major).
    pub band: Vec<bool>,
    /// Cells a rock stands in ([`ShoreRock`]): its dome is the bed there, rounder than the
    /// rock itself, so only water deep enough to be going over the rock is drawn on it.
    pub rock: Vec<bool>,
    /// Where the surface's waves come in.
    pub strip: Strip,
    /// Counts up whenever any of it changes.
    pub version: u64,
}

/// A still level the GPU reads as none ([`SwashBed::packed`]).
pub const NO_LEVEL: f32 = -1e4;

/// How far from a rock the water it sheds lands, meters (what pours off it shoots a little
/// clear of its foot).
pub const RUNOFF_REACH_M: f32 = 0.3;

/// A lip of rock: an edge where the water a wave left on a rock leaves the stone and falls
/// (a ledge's edge over the ledge below, the rock's edge over the sea).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lip {
    /// World position: on the edge, at the height of the stone the water leaves.
    pub at: DVec3,
    /// The way it leaves (unit, world x/z).
    pub out: Vec2,
    /// How far it falls, meters: to the stone or the still water below.
    pub drop: f32,
}

/// A step down lower than this is no lip, meters: the water runs down it.
pub const LIP_LEAST_M: f32 = 0.07;

impl SwashBed {
    /// The lips of the rocks that stand out of the still water ([`Lip`]): each cell of rock
    /// with a step down before it and about level stone behind it (a tread's edge; on a
    /// steep face the water slides and does not fall).
    pub fn lips(&self) -> Vec<Lip> {
        let n = self.n as isize;
        let floor = |k: usize| {
            if self.still[k].is_nan() {
                self.bed[k]
            } else {
                self.bed[k].max(self.still[k])
            }
        };
        let mut lips = Vec::new();
        for j in 1..n - 1 {
            for i in 1..n - 1 {
                let k = (j * n + i) as usize;
                if !self.rock[k] || !(self.still[k].is_nan() || self.still[k] < self.bed[k]) {
                    continue;
                }
                let top = self.bed[k];
                let (mut out, mut drop) = (Vec2::ZERO, 0.0f32);
                for (di, dj) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let before = ((j + dj) * n + i + di) as usize;
                    let behind = ((j - dj) * n + i - di) as usize;
                    let d = top - floor(before);
                    if d >= LIP_LEAST_M && (self.bed[behind] - top).abs() < 0.5 * d {
                        out += Vec2::new(di as f32, dj as f32) * d;
                        drop = drop.max(d);
                    }
                }
                let Some(out) = out.try_normalize() else {
                    continue;
                };
                let xz = self.origin
                    + (DVec2::new(i as f64 + 0.5, j as f64 + 0.5) + out.as_dvec2() * 0.5)
                        * self.cell as f64;
                lips.push(Lip {
                    at: DVec3::new(xz.x, self.datum + top as f64, xz.y),
                    out,
                    drop,
                });
            }
        }
        lips
    }

    /// Whether tile `t`, by its cells, lies in the band ([`Strip::holds`]).
    fn tile_in_band(&self, t: usize) -> bool {
        let tiles = self.n / TILE;
        let (ti, tj) = (t % tiles, t / tiles);
        (tj * TILE..(tj + 1) * TILE).any(|j| {
            (ti * TILE..(ti + 1) * TILE).any(|i| {
                let k = j * self.n + i;
                let depth = self.still[k] - self.bed[k];
                !depth.is_nan() && self.strip.holds(depth)
            })
        })
    }

    /// For each cell beside a rock (within [`RUNOFF_REACH_M`] of where one stands out of the
    /// still water, not such a cell itself): the nearest cell where it does, as cells along x
    /// and z from it; (0, 0) elsewhere. What runs off the rock lands there.
    fn rock_beside(&self) -> Vec<(i8, i8)> {
        let n = self.n as isize;
        let reach = ((RUNOFF_REACH_M / self.cell).ceil() as isize).clamp(1, 7);
        let mut near = vec![(0i8, 0i8); self.n * self.n];
        let on = |i: isize, j: isize| {
            if !(0..n).contains(&i) || !(0..n).contains(&j) {
                return false;
            }
            let k = (j * n + i) as usize;
            // (A rock's sunk foot sheds nothing.)
            self.rock[k] && (self.still[k].is_nan() || self.still[k] < self.bed[k])
        };
        for j in 0..n {
            for i in 0..n {
                // (Only a rock's rim cells can be the nearest.)
                if !on(i, j) || (on(i + 1, j) && on(i - 1, j) && on(i, j + 1) && on(i, j - 1)) {
                    continue;
                }
                for dj in -reach..=reach {
                    for di in -reach..=reach {
                        let (ci, cj) = (i + di, j + dj);
                        if !(0..n).contains(&ci) || !(0..n).contains(&cj) || on(ci, cj) {
                            continue;
                        }
                        let d2 = di * di + dj * dj;
                        if d2 > reach * reach {
                            continue;
                        }
                        let was = &mut near[(cj * n + ci) as usize];
                        let was2 =
                            was.0 as isize * was.0 as isize + was.1 as isize * was.1 as isize;
                        if was2 == 0 || d2 < was2 {
                            *was = (-di as i8, -dj as i8);
                        }
                    }
                }
            }
        }
        near
    }

    /// Per cell as the GPU takes it: the bed, the still level ([`NO_LEVEL`]: none), the
    /// strip's weight, and flags: 1 where the cell's tile is in the band (0: it is not
    /// stepped), 2 where a rock stands in it, and from 8 up where the nearest cell of a rock
    /// beside it lies ([`SwashBed::rock_beside`]; x then z, each 4 bits, 8 more than the
    /// count of cells).
    pub fn packed(&self) -> Vec<[f32; 4]> {
        let t = self.n / TILE;
        let beside = self.rock_beside();
        self.bed
            .iter()
            .zip(&self.still)
            .enumerate()
            .map(|(k, (&b, &s))| {
                let tile = (k / self.n / TILE) * t + (k % self.n) / TILE;
                let (di, dj) = beside[k];
                let to_rock = if (di, dj) == (0, 0) {
                    0
                } else {
                    (((di + 8) as u32) << 3) | (((dj + 8) as u32) << 7)
                };
                let band = (self.band[tile] as u32 + 2 * self.rock[k] as u32 + to_rock) as f32;
                if s.is_nan() {
                    [b, NO_LEVEL, 0.0, band]
                } else {
                    [b, s, self.strip.weight(s - b), band]
                }
            })
            .collect()
    }

    /// Any tile in the band.
    pub fn any(&self) -> bool {
        self.band.iter().any(|b| *b)
    }
}

/// How far past a lake's edge its beach is laid, meters.
pub const BEACH_M: f32 = 4.0;
/// The ground is read this far apart and smoothed in between, meters (the drawn waterline
/// comes from the real ground, so this only moves where the water flows).
pub const SAMPLE_M: f32 = 0.5;
/// Ground samples read per step after a jump. A step of the grid (8 m of 0.5 m samples across a
/// 64 m window, about 2 100) is read in one go: ~0.2 ms on the VM, under the grid's ground cache.
const SAMPLE_READS: usize = 8192;

/// How the swash is laid out besides the ground under it: how fine, how far out, and the
/// rocks standing in it.
#[derive(Debug, Clone, PartialEq)]
pub struct SwashSetup {
    /// Cell size, meters ([`cell_for`]).
    pub cell: f32,
    pub strip: Strip,
    pub rocks: Arc<Vec<RockShape>>,
}

impl Default for SwashSetup {
    fn default() -> Self {
        Self {
            cell: CELL_M,
            strip: Strip::default(),
            rocks: Arc::default(),
        }
    }
}

impl SwashSetup {
    /// Changes when any of it does.
    fn key(&self) -> u64 {
        let mut h = engine_core::math::hash_u64(self.cell.to_bits() as u64);
        let mut mix = |v: u64| h = engine_core::math::hash_u64(h ^ v);
        mix(self.strip.from_m.to_bits() as u64);
        mix(self.strip.to_m.to_bits() as u64);
        mix(self.strip.rise_m.to_bits() as u64);
        for r in self.rocks.iter() {
            mix(r.center.x.to_bits());
            mix(r.center.y.to_bits());
            mix(r.foot.to_bits());
            mix(r.half_m.x.to_bits() as u64 | (r.half_m.y.to_bits() as u64) << 32);
            mix(r.top_m.to_bits() as u64 | (r.yaw.to_bits() as u64) << 32);
        }
        h
    }
}

/// Where streams run under the ripple grid (no swash there): its corner, cells per side, cell
/// size, and per cell whether a stream runs there. Empty: none known.
#[derive(Clone, Default)]
pub struct StreamMask {
    pub origin: DVec2,
    pub n: usize,
    pub cell: f32,
    pub wet: Arc<Vec<bool>>,
}

impl StreamMask {
    /// A stream runs at world x/z `p` (the cell holding it, clamped into the grid).
    pub fn at(&self, p: DVec2) -> bool {
        if self.wet.len() != self.n * self.n || self.n == 0 {
            return false;
        }
        let g = ((p - self.origin) / self.cell as f64 - DVec2::splat(0.5)).round();
        self.wet[(g.y as usize * self.n + g.x as usize).min(self.n * self.n - 1)]
    }
}

/// Reads the ground and the still water under the swash grid, like the ripple grid's still
/// depths ([`crate::sim`]): only the samples the window newly covers, nearest the focus first.
#[derive(Default)]
pub struct SwashReader {
    /// (window corner, samples per side, layout) the samples were read for.
    at: Option<(DVec2, usize, u64)>,
    /// Per sample: (ground, still) world heights (`NAN` none); `INFINITY` ground unread.
    samples: Vec<(f64, f64)>,
    unread: usize,
    /// What was last handed out: (window corner, layout, samples unread then, setup).
    built: Option<(DVec2, u64, usize, u64)>,
    version: u64,
    /// Beds are built on a worker (a 512² bed took 15 ms on the VM, at every step of the grid),
    /// from ground read there too: off in headless runs, which read and build them in place.
    pub off_frame: bool,
    /// The bed being built, for (window corner, layout, setup).
    job: Option<((DVec2, u64, u64), Task<ReadOut>)>,
}

impl SwashReader {
    /// Samples still to read.
    pub fn unread(&self) -> usize {
        self.unread
    }

    /// A bed is being built on a worker: keep calling [`read`](Self::read) to collect it.
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    /// Read the ground under a window `size` m wide from `origin` (the ripple grid's), and
    /// return a new bed when it changed. `stream` says where a stream runs (no swash there).
    #[allow(clippy::too_many_arguments)]
    pub fn read(
        &mut self,
        origin: DVec2,
        size: f64,
        layout: u64,
        bodies: &[BodyState],
        beaches: &[(DVec3, BeachGround)],
        ground: &Ground,
        focus: DVec3,
        stream: &StreamMask,
        setup: &SwashSetup,
    ) -> Option<Arc<SwashBed>> {
        let setup_key = setup.key();
        let m = (size / SAMPLE_M as f64).round() as usize + 1;
        let at = (origin, m, layout);
        let mut budget = SAMPLE_READS;
        if self.at != Some(at) {
            let mut samples = vec![(f64::INFINITY, f64::NAN); m * m];
            match self.at {
                Some((old, old_m, old_layout)) if old_m == m && old_layout == layout => {
                    let step = ((origin - old) / SAMPLE_M as f64).round();
                    let (di, dj) = (step.x as i64, step.y as i64);
                    if di.abs() < m as i64 && dj.abs() < m as i64 {
                        for (idx, s) in samples.iter_mut().enumerate() {
                            let (i, j) = ((idx % m) as i64 + di, (idx / m) as i64 + dj);
                            if i >= 0 && j >= 0 && i < m as i64 && j < m as i64 {
                                *s = self.samples[j as usize * m + i as usize];
                            }
                        }
                    }
                }
                _ => budget = usize::MAX,
            }
            self.unread = samples.iter().filter(|s| s.0 == f64::INFINITY).count();
            self.samples = samples;
            self.at = Some(at);
        }
        if self.off_frame {
            return self.read_off_frame(
                origin, size, layout, bodies, beaches, ground, focus, stream, setup,
            );
        }
        if self.unread > 0 {
            let _part = tracing::info_span!("water", name = "swash: ground").entered();
            let at_sample = |idx: usize| {
                origin + DVec2::new((idx % m) as f64, (idx / m) as f64) * SAMPLE_M as f64
            };
            let f = DVec2::new(focus.x, focus.z);
            let mut todo: Vec<(f64, usize)> = (0..m * m)
                .filter(|&idx| self.samples[idx].0 == f64::INFINITY)
                .map(|idx| ((at_sample(idx) - f).length_squared(), idx))
                .collect();
            if todo.len() > budget {
                todo.select_nth_unstable_by(budget, |a, b| a.0.total_cmp(&b.0));
                todo.truncate(budget);
            }
            for (_, idx) in todo {
                self.samples[idx] = sample(at_sample(idx), bodies, beaches, ground, focus.y);
                self.unread -= 1;
            }
        }
        // Hand out a bed once the samples near the focus are in, and again when all are.
        let key = (origin, layout, self.unread, setup_key);
        if !self.built.is_some_and(|b| {
            b.0 == origin && b.1 == layout && b.3 == setup_key && (b.2 == 0 || self.unread > 0)
        }) {
            self.built = Some(key);
            self.version += 1;
            let job = BedJob {
                samples: self.samples.clone(),
                origin,
                size,
                m,
                level_y: focus.y,
                stream: stream.clone(),
                version: self.version,
                setup: setup.clone(),
            };
            let _part = tracing::info_span!("water", name = "swash: bed").entered();
            self.job = None;
            return Some(Arc::new(job.build()));
        }
        None
    }

    /// [`read`](Self::read) in a game: the ground under a new window is read on a worker with
    /// the bed built from it (on the PC a jump to the lake read 16 000 samples in the frame,
    /// 12.7 ms, round 26), and both come back together.
    #[allow(clippy::too_many_arguments)]
    fn read_off_frame(
        &mut self,
        origin: DVec2,
        size: f64,
        layout: u64,
        bodies: &[BodyState],
        beaches: &[(DVec3, BeachGround)],
        ground: &Ground,
        focus: DVec3,
        stream: &StreamMask,
        setup: &SwashSetup,
    ) -> Option<Arc<SwashBed>> {
        let m = (size / SAMPLE_M as f64).round() as usize + 1;
        let setup_key = setup.key();
        if !self
            .built
            .is_some_and(|b| b.0 == origin && b.1 == layout && b.2 == 0 && b.3 == setup_key)
        {
            self.built = Some((origin, layout, 0, setup_key));
            self.version += 1;
            let job = ReadJob {
                bed: BedJob {
                    samples: self.samples.clone(),
                    origin,
                    size,
                    m,
                    level_y: focus.y,
                    stream: stream.clone(),
                    version: self.version,
                    setup: setup.clone(),
                },
                bodies: bodies.to_vec(),
                beaches: beaches.to_vec(),
                ground: ground.clone(),
            };
            // (Replacing a job still running drops it: its window is gone.)
            let task = AsyncComputeTaskPool::get().spawn(async move { job.run() });
            self.job = Some(((origin, layout, setup_key), task));
        }
        let (at, task) = self.job.as_mut()?;
        let (samples, bed) = check_ready(task)?;
        let at = *at;
        self.job = None;
        if at != (origin, layout, setup_key) || self.at != Some((origin, m, layout)) {
            return None;
        }
        self.samples = samples;
        self.unread = 0;
        Some(Arc::new(bed))
    }
}

/// The samples a [`ReadJob`] read, with the bed built from them.
type ReadOut = (Vec<(f64, f64)>, SwashBed);

/// Read the ground a new window lacks, then build its bed (on a worker).
struct ReadJob {
    bed: BedJob,
    bodies: Vec<BodyState>,
    beaches: Vec<(DVec3, BeachGround)>,
    ground: Ground,
}

impl ReadJob {
    fn run(mut self) -> ReadOut {
        let b = &mut self.bed;
        let (origin, m, level_y) = (b.origin, b.m, b.level_y);
        {
            let _part = tracing::info_span!("water", name = "swash: ground").entered();
            for (idx, s) in b.samples.iter_mut().enumerate() {
                if s.0 == f64::INFINITY {
                    let p =
                        origin + DVec2::new((idx % m) as f64, (idx / m) as f64) * SAMPLE_M as f64;
                    *s = sample(p, &self.bodies, &self.beaches, &self.ground, level_y);
                }
            }
        }
        let _part = tracing::info_span!("water", name = "swash: bed").entered();
        let bed = self.bed.build();
        (self.bed.samples, bed)
    }
}

/// A swash bed to build from the samples read (on a worker, or in place).
struct BedJob {
    samples: Vec<(f64, f64)>,
    origin: DVec2,
    size: f64,
    m: usize,
    level_y: f64,
    stream: StreamMask,
    version: u64,
    setup: SwashSetup,
}

impl BedJob {
    fn build(&self) -> SwashBed {
        let Self {
            samples,
            origin,
            size,
            m,
            level_y,
            stream,
            version,
            setup,
        } = self;
        let (origin, size, m, level_y, version) = (*origin, *size, *m, *level_y, *version);
        let n = ((size / setup.cell as f64).round() as usize).clamp(TILE, MAX_N) / TILE * TILE;
        let cell = (size / n as f64) as f32;
        let datum = level_y.round();
        let mut bed = vec![0.0f32; n * n];
        let mut still = vec![f32::NAN; n * n];
        let ratio = cell as f64 / SAMPLE_M as f64;
        for j in 0..n {
            for i in 0..n {
                let g = DVec2::new((i as f64 + 0.5) * ratio, (j as f64 + 0.5) * ratio);
                let (i0, j0) = (
                    (g.x.floor() as usize).min(m - 2),
                    (g.y.floor() as usize).min(m - 2),
                );
                let (fx, fz) = (g.x - i0 as f64, g.y - j0 as f64);
                let s = |a: usize, b: usize| samples[b * m + a];
                let corners = [s(i0, j0), s(i0 + 1, j0), s(i0, j0 + 1), s(i0 + 1, j0 + 1)];
                if corners.iter().any(|c| !c.0.is_finite()) {
                    continue;
                }
                let w = [
                    (1.0 - fx) * (1.0 - fz),
                    fx * (1.0 - fz),
                    (1.0 - fx) * fz,
                    fx * fz,
                ];
                let ground: f64 = (0..4).map(|c| corners[c].0 * w[c]).sum();
                let k = j * n + i;
                bed[k] = (ground - datum) as f32;
                // The still level is the lake's: the same at all four, or none.
                let levels = corners.iter().filter(|c| !c.1.is_nan());
                let level = levels.clone().map(|c| c.1).fold(f64::NAN, f64::max);
                let p = origin + DVec2::new(i as f64 + 0.5, j as f64 + 0.5) * cell as f64;
                if levels.count() == 4 && !stream.at(p) {
                    still[k] = (level - datum) as f32;
                }
            }
        }
        // The rocks standing in it, at the grid's own grain (the samples are too far apart
        // for them): each raises the bed under it.
        let mut on_rock = vec![false; n * n];
        for rock in setup.rocks.iter() {
            let reach = rock.radius();
            let lo = ((rock.center - DVec2::splat(reach) - origin) / cell as f64).floor();
            let hi = ((rock.center + DVec2::splat(reach) - origin) / cell as f64).ceil();
            let span = |a: f64, b: f64| (a.max(0.0) as usize)..(b.min(n as f64).max(0.0) as usize);
            for j in span(lo.y, hi.y) {
                for i in span(lo.x, hi.x) {
                    let p = origin + DVec2::new(i as f64 + 0.5, j as f64 + 0.5) * cell as f64;
                    if let Some(top) = rock.height(p) {
                        let k = j * n + i;
                        on_rock[k] |= (top - datum) as f32 > bed[k];
                        bed[k] = bed[k].max((top - datum) as f32);
                    }
                }
            }
        }
        let tiles = n / TILE;
        let mut out = SwashBed {
            origin,
            n,
            cell,
            datum,
            bed,
            still,
            band: vec![false; tiles * tiles],
            rock: on_rock,
            strip: setup.strip,
            version,
        };
        out.band = (0..tiles * tiles).map(|t| out.tile_in_band(t)).collect();
        out
    }
}

/// The ground and the still water level at world x/z (world heights; `INFINITY`-free).
fn sample(
    p: DVec2,
    bodies: &[BodyState],
    beaches: &[(DVec3, BeachGround)],
    ground: &Ground,
    level_y: f64,
) -> (f64, f64) {
    let mut still = f64::NAN;
    let mut under = None;
    // Under a lake, wet or dry, its bed grid has the ground (`BedCache`).
    let mut over = None;
    for b in bodies.iter().filter(|b| b.body.interactive) {
        let p3 = DVec3::new(p.x, b.center.y, p.y);
        let inset = b.body.extent.inset(b.local(p3));
        if inset > -BEACH_M {
            still = still.max(b.center.y);
            if let Some(d) = b.depth_at(p3, ground) {
                if d > 0.0 {
                    under = Some(b.center.y - d as f64);
                } else if b.bed.is_some() {
                    over = Some(b.center.y - d as f64);
                }
            }
        }
    }
    let beach = beach_height(beaches, p.x, p.y);
    // Far from any lake and off the beaches the swash never runs: a dry bank stands there
    // instead of asking the terrain (16 000 samples over a fresh window, 0.25 s on the VM).
    if still.is_nan() && beach.is_none() {
        return (level_y + 100.0, f64::NAN);
    }
    let under = under.or(over);
    let probe = DVec3::new(p.x, level_y + 50.0, p.y);
    let g = beach
        .or(under)
        .or_else(|| ground.height(probe))
        .unwrap_or(f64::NAN);
    if g.is_nan() {
        (f64::NAN, f64::NAN)
    } else {
        (g, still)
    }
}

/// Depth never below 0 (rounding), and dry cells hold no momentum or foam.
fn clamp_cell(c: &mut Cell) {
    if c.h <= 0.0 {
        *c = Cell::default();
    } else {
        c.hc = c.hc.clamp(0.0, c.h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A field `n` cells of `cell` m over the given ground, the still water at 0, all of it
    /// in the band and running free.
    fn basin(n: usize, cell: f32, ground: &dyn Fn(f32, f32) -> f32) -> SwashField {
        let mut s = SwashField::new(n, cell);
        s.lay(
            DVec2::ZERO,
            0.0,
            &|p| ground(p.x as f32, p.y as f32) as f64,
            &|_| Some(0.0),
        );
        s.band_everywhere();
        s.relax.fill(0.0);
        s
    }

    fn noise(x: f32, z: f32) -> f32 {
        let h = ((x * 12.9898 + z * 78.233).sin() * 43758.547).fract();
        (h - 0.5) * 0.04
    }

    #[test]
    fn the_gpu_is_told_which_tiles_are_in_the_band() {
        // Two tiles by two, the band in the first and the last.
        let n = 2 * TILE;
        let bed = SwashBed {
            origin: DVec2::ZERO,
            n,
            cell: 0.125,
            datum: 0.0,
            // (Two rocks stand out of the still water; a third lies under it.)
            bed: (0..n * n)
                .map(|k| if k == 1 || k == TILE { 0.3 } else { -0.5 })
                .collect(),
            still: vec![0.0; n * n],
            band: vec![true, false, false, true],
            rock: (0..n * n)
                .map(|k| k == 1 || k == TILE || k == 20 * n + 20)
                .collect(),
            strip: Strip::default(),
            version: 1,
        };
        let packed = bed.packed();
        let flag = |i: usize, j: usize| packed[j * n + i][3];
        // A rock's cells are marked too, in the band or out of it.
        assert_eq!(flag(1, 0), 3.0);
        assert_eq!(flag(TILE, 0), 2.0);
        assert_eq!(flag(TILE - 1, TILE - 1), 1.0);
        assert_eq!(flag(TILE + 6, 6), 0.0);
        assert_eq!(flag(6, TILE), 0.0);
        assert_eq!(flag(n - 1, n - 1), 1.0);
        // The cells beside a rock know the way to its nearest cell (x then z, 8 more than the
        // count of cells), out to `RUNOFF_REACH_M`; a rock's own cells and those further off
        // carry none.
        let way = |i: usize, j: usize| {
            let f = packed[j * n + i][3] as u32 >> 3;
            (f != 0).then(|| ((f & 15) as i32 - 8, ((f >> 4) & 15) as i32 - 8))
        };
        assert_eq!(flag(0, 0) as u32 & 7, 1);
        assert_eq!(way(0, 0), Some((1, 0)));
        assert_eq!(way(3, 2), Some((-2, -2)));
        assert_eq!(way(TILE - 2, 0), Some((2, 0)));
        assert_eq!(way(1, 0), None);
        assert_eq!(way(1, 3), Some((0, -3)));
        assert_eq!(way(1, 4), None);
        assert_eq!(way(8, 8), None);
        // A rock under the still water sheds nothing.
        assert_eq!(way(21, 20), None);
    }

    #[test]
    fn a_stepped_rock_has_lips_at_its_ledges_edges_and_none_down_its_slope() {
        // A rock in 0.5 m of water: a ledge 0.2 m over the sea from x = 4 to 8 cells, a top
        // 0.15 m higher from 8 to 12, and a ramp back down to the sea bed from 12 to 20
        // (9 cm a cell).
        let n = 2 * TILE;
        let top = |i: usize| match i {
            4..8 => Some(0.2),
            8..12 => Some(0.35),
            12..20 => Some(0.35 - 0.09 * (i - 11) as f32),
            _ => None,
        };
        let on = |k: usize| (6..14).contains(&(k / n)).then(|| top(k % n)).flatten();
        let bed = SwashBed {
            origin: DVec2::new(10.0, 20.0),
            n,
            cell: 0.125,
            datum: 3.0,
            bed: (0..n * n).map(|k| on(k).unwrap_or(-0.5)).collect(),
            still: vec![0.0; n * n],
            band: vec![true; 4],
            rock: (0..n * n).map(|k| on(k).is_some()).collect(),
            strip: Strip::default(),
            version: 1,
        };
        let lips = bed.lips();
        assert!(!lips.is_empty());
        let cell_of = |l: &Lip| ((l.at.x - 10.0) / 0.125 - 0.5 * l.out.x as f64).floor() as usize;
        for l in &lips {
            assert!(
                l.drop >= LIP_LEAST_M && (l.out.length() - 1.0).abs() < 1e-5,
                "{l:?}"
            );
            // None down the ramp (the water slides down it; off its sides it falls) or under
            // the still water.
            let i = cell_of(l);
            assert!(l.at.y > 3.0 && (4..15).contains(&i), "{l:?}");
            assert!(i < 12 || l.out.x.abs() < 1e-5, "{l:?}");
        }
        // The top's edge over the ledge: the water leaves toward -x and falls 0.15 m.
        let over_ledge: Vec<_> = lips
            .iter()
            .filter(|l| cell_of(l) == 8 && l.out.x < -0.99)
            .collect();
        assert_eq!(over_ledge.len(), 6, "{over_ledge:?}");
        for l in &over_ledge {
            assert!((l.drop - 0.15).abs() < 1e-5 && (l.at.y - 3.35).abs() < 1e-5);
            assert!((l.at.x - 11.0).abs() < 1e-9, "{l:?}");
        }
        // The ledge's edge over the sea: 0.2 m down to the still water, not to the bed.
        let over_sea: Vec<_> = lips
            .iter()
            .filter(|l| cell_of(l) == 4 && l.out.x < -0.99)
            .collect();
        assert_eq!(over_sea.len(), 6);
        assert!(over_sea.iter().all(|l| (l.drop - 0.2).abs() < 1e-5));
    }

    #[test]
    fn a_still_lake_stays_off_the_sand() {
        // A 1:10 beach rising out of 0.6 m of water, with 4 cm of bumps.
        let mut s = basin(64, 0.125, &|x, z| -0.6 + x * 0.1 + noise(x, z));
        let v0 = s.volume();
        for _ in 0..600 {
            s.step(1.0 / 60.0, 6.0);
        }
        let fastest = s
            .water
            .iter()
            .map(|c| velocity(c.h, c.hu).abs().max(velocity(c.h, c.hv).abs()))
            .fold(0.0f32, f32::max);
        assert!(fastest < 1e-4, "the lake moves: {fastest} m/s");
        for (k, c) in s.water.iter().enumerate() {
            if s.bed[k] > TABLE_M {
                assert!(c.h <= DRY_M, "water climbed to {} at cell {k}", s.bed[k]);
            }
        }
        assert!(
            (s.volume() - v0).abs() < 1e-4 * v0,
            "{} -> {}",
            v0,
            s.volume()
        );
    }

    #[test]
    fn depth_never_goes_negative_and_water_is_kept() {
        // A closed bumpy box, half full, stirred hard and often.
        let mut s = basin(48, 0.125, &|x, z| {
            -0.3 + 0.25 * (x * 1.3).sin() * (z * 0.9).cos()
        });
        // No infiltration: the still level is above every bed.
        s.still.fill(1.0);
        let v0 = s.volume();
        let mut seed = 1u32;
        for step in 0..1500 {
            if step % 20 == 0 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let k = (seed as usize >> 8) % s.water.len();
                let c = &mut s.water[k];
                c.hu += 0.5 * ((seed >> 4) % 7) as f32 - 1.5;
                c.hv -= 0.5 * ((seed >> 7) % 5) as f32 - 1.0;
            }
            s.step(1.0 / 60.0, 6.0);
            assert!(s.water.iter().all(|c| c.h >= 0.0 && c.h.is_finite()));
        }
        let drift = (s.volume() - v0).abs() / v0;
        assert!(drift < 1e-4, "volume drifted by {drift}");
    }

    #[test]
    fn water_sloshes_in_a_bowl_on_time() {
        // Thacker's planar surface in a paraboloid (SWASHES §4.2.2), frictionless.
        let (a, h0, eta) = (8.0f32, 0.5f32, 0.5f32);
        let (n, cell) = (160usize, 0.125f32);
        let half = n as f32 * cell * 0.5;
        let omega = (2.0 * G * h0).sqrt() / a;
        let bed = |x: f32, z: f32| {
            let (x, z) = (x - half, z - half);
            -h0 * (1.0 - (x * x + z * z) / (a * a))
        };
        let exact = |x: f32, z: f32, t: f32| {
            let (xc, zc) = (x - half, z - half);
            let level = eta * h0 / (a * a)
                * (2.0 * xc * (omega * t).cos() + 2.0 * zc * (omega * t).sin() - eta);
            (level - bed(x, z)).max(0.0)
        };
        let mut s = basin(n, cell, &bed);
        s.still.fill(10.0); // no infiltration, no water table
        for j in 0..n {
            for i in 0..n {
                let p = s.cell_center(i, j);
                let h = exact(p.x as f32, p.y as f32, 0.0);
                s.water[j * n + i] = Cell {
                    h,
                    hu: 0.0,
                    hv: h * eta * omega,
                    hc: 0.0,
                };
            }
        }
        s.friction = false;
        let period = std::f32::consts::TAU / omega;
        let frames = (period * 60.0).round() as usize;
        let mut t = 0.0;
        let mut worst_shore = 0.0f32;
        for f in 0..frames {
            s.step(1.0 / 60.0, 6.0);
            t += 1.0 / 60.0;
            if f % 60 == 59 {
                // Shoreline along the x axis through the middle: furthest wet cell each way.
                let row = n / 2;
                let wet_x = |h: &dyn Fn(usize) -> f32| {
                    let xs: Vec<usize> = (0..n).filter(|&i| h(i) > 1e-3).collect();
                    (xs[0] as f32 * cell, *xs.last().unwrap() as f32 * cell)
                };
                let sim = wet_x(&|i| s.water[row * n + i].h);
                let ex = wet_x(&|i| {
                    let p = s.cell_center(i, row);
                    exact(p.x as f32, p.y as f32, t)
                });
                worst_shore = worst_shore
                    .max((sim.0 - ex.0).abs())
                    .max((sim.1 - ex.1).abs());
            }
        }
        assert!(
            worst_shore <= 3.0 * cell,
            "shoreline off by {worst_shore} m"
        );
    }

    #[test]
    fn a_bore_runs_up_like_a_thrown_ball() {
        // A thin sheet thrown up a frictionless 1:10 slope at 1.5 m/s climbs about u²/2g.
        let (n, cell) = (128usize, 0.05f32);
        let mut s = basin(n, cell, &|x, _| (x - 1.0) * 0.1);
        s.still.fill(10.0);
        s.friction = false;
        for k in 0..s.water.len() {
            let x = s.cell_center(k % n, k / n).x as f32;
            let h = if (0.5..1.2).contains(&x) { 0.02 } else { 0.0 };
            s.water[k] = Cell {
                h,
                hu: h * 1.5,
                hv: 0.0,
                hc: 0.0,
            };
        }
        let top0 = (1.2 - 1.0) * 0.1;
        let mut top = f32::NEG_INFINITY;
        // Up for u/(g·tanβ), about 1.5 s, and as long back down.
        for _ in 0..210 {
            s.step(1.0 / 60.0, 6.0);
            for (k, c) in s.water.iter().enumerate() {
                if c.h > 2e-3 {
                    top = top.max(s.bed[k]);
                }
            }
        }
        let rise = top - top0;
        // At least a ball thrown at the sheet's speed; at most one thrown at the speed of a
        // dam break's tip into dry land (Ritter: u + 2√(gh)).
        let ball = 1.5 * 1.5 / (2.0 * G);
        let tip = 1.5 + 2.0 * (G * 0.02f32).sqrt();
        let ritter = tip * tip / (2.0 * G);
        assert!(
            (0.9 * ball..ritter).contains(&rise),
            "climbed {rise} m, a ball {ball} m, a dam-break tip {ritter} m"
        );
        // And slid back down.
        let now = s
            .water
            .iter()
            .enumerate()
            .filter(|(_, c)| c.h > 2e-3)
            .map(|(k, _)| s.bed[k])
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(now < top - 0.03, "still up at {now} (top {top})");
    }

    #[test]
    fn waves_from_the_strip_run_up_the_beach_and_drain() {
        // A 1:12 beach; the surface's waves (0.08 m, 2 s) arrive through the strip for 6 s.
        let (n, cell) = (128usize, 0.125f32);
        let mut s = SwashField::new(n, cell);
        s.lay(DVec2::ZERO, 0.0, &|p| -1.0 + p.x / 12.0, &|_| Some(0.0));
        let still_front = (0..n)
            .find(|&i| s.water[(n / 2) * n + i].h <= DRY_M)
            .unwrap();
        let mut highest = 0.0f32;
        let mut top = still_front;
        let mut t = 0.0f32;
        let k_wave = std::f32::consts::TAU / (2.0 * (G * 0.7).sqrt());
        for f in 0..1200 {
            let on = t < 6.0;
            for k in 0..s.water.len() {
                let x = s.cell_center(k % n, k / n).x as f32;
                let depth = (s.still[k] - s.bed[k]).max(0.05);
                let phase = k_wave * x - std::f32::consts::PI * t;
                let eta = if on { 0.08 * phase.cos() } else { 0.0 };
                s.target[k] = Target {
                    eta,
                    vel: Vec2::new(eta * (G / depth).sqrt(), 0.0),
                    foam: 0.0,
                };
            }
            s.step(1.0 / 60.0, 6.0);
            t += 1.0 / 60.0;
            let row = n / 2;
            let front = (0..n)
                .rev()
                .find(|&i| s.water[row * n + i].h > DRY_M)
                .unwrap_or(0);
            if front > still_front {
                highest = highest.max((front - still_front) as f32 * cell);
                top = top.max(front);
            }
            if f == 1199 {
                assert!(
                    front <= still_front + 2,
                    "the beach didn't drain: front {front}, still {still_front}"
                );
            }
        }
        assert!(highest >= 0.3, "waves ran up only {highest} m");
        // The sand remembers: dark just under the highest reach, the sheen gone.
        let row = n / 2;
        let k = row * n + top - 1;
        assert!(s.sand[k].damp > 0.5, "{:?}", s.sand[k]);
        assert!(s.sand[k].sheen < 0.2, "{:?}", s.sand[k]);
    }

    /// A push `depth` deep at `pos`, its wash at `stir`.
    fn foot(pos: DVec2, depth: f32, stir: Option<Vec2>) -> Disturbance {
        Disturbance {
            pos,
            radius: 0.25,
            depth,
            foam: 0.0,
            stir,
            ..Default::default()
        }
    }

    /// A flat bed under `depth` m of water, 16 m square, the infiltration off.
    fn shallows(depth: f32) -> SwashField {
        let mut s = basin(128, 0.125, &|_, _| -depth);
        s.still.fill(1.0);
        s
    }

    #[test]
    fn poured_water_is_kept_and_spreads_as_a_ring() {
        // Three cubic meters land in the middle of 0.3 m of water, over a quarter second.
        let mut s = shallows(0.3);
        let v0 = s.volume();
        let mid = DVec2::splat(8.0);
        let at = |s: &SwashField, p: DVec2| {
            let g = (p / 0.125).floor();
            s.water[g.y as usize * 128 + g.x as usize].h
        };
        let out = mid + DVec2::new(4.0, 0.0);
        let (mut heaped, mut passed) = (0.0f32, 0.0f32);
        for step in 0..150 {
            if step < 15 {
                s.pour(&[Pour::of(mid, 1.1, 3.0 / 15.0)]);
            }
            s.push(&[], 1.0 / 60.0);
            s.step(1.0 / 60.0, 6.0);
            assert!(s.water.iter().all(|c| c.h >= 0.0 && c.h.is_finite()));
            heaped = heaped.max(at(&s, mid));
            passed = passed.max(at(&s, out));
        }
        let gained = s.volume() - v0;
        assert!((gained - 3.0).abs() < 0.03, "3 m3 poured, {gained} m3 kept");
        // A heap where it landed, a wave four meters out a moment later, and the middle
        // fallen back by then.
        assert!(heaped > 0.9, "heaped to {heaped} m");
        assert!(passed > 0.36, "the ring passed at {passed} m over 0.3");
        assert!(
            at(&s, mid) < 0.45,
            "the middle still {} m deep",
            at(&s, mid)
        );
    }

    #[test]
    fn water_landing_as_a_front_lies_along_its_line_and_runs_on_as_a_wave() {
        let mut s = shallows(0.3);
        let v0 = s.volume();
        let mid = DVec2::new(5.0, 8.0);
        // Three cubic meters over a line 5 m long across x, thrown on at 4 m/s.
        let mut front = Pour::front(mid, 0.8, Vec2::new(0.0, 2.5), 3.0);
        front.vel = Vec2::new(4.0, 0.0);
        s.pour(&[front]);
        let gained = s.volume() - v0;
        assert!((gained - 3.0).abs() < 0.05, "3 m3 poured, {gained} m3 kept");
        let at = |s: &SwashField, p: DVec2| {
            let g = (p / 0.125).floor();
            s.water[g.y as usize * 128 + g.x as usize].h
        };
        // As deep at its ends as in its middle, and nothing a little way past them.
        let (middle, end) = (at(&s, mid), at(&s, mid + DVec2::new(0.0, 2.4)));
        assert!(
            (middle - end).abs() < 0.05 * middle,
            "{middle} m and {end} m"
        );
        assert!(at(&s, mid + DVec2::new(0.0, 4.5)) < 0.301);
        // A second on, a wave has passed 4 m ahead of it all along the line, and none
        // behind it to speak of.
        let ahead = [mid + DVec2::new(4.0, 0.0), mid + DVec2::new(4.0, 2.0)];
        let behind = mid - DVec2::new(4.0, 0.0);
        let (mut passed, mut back) = ([0.0f32; 2], 0.0f32);
        for _ in 0..90 {
            s.push(&[], 1.0 / 60.0);
            s.step(1.0 / 60.0, 6.0);
            for (p, a) in passed.iter_mut().zip(ahead) {
                *p = p.max(at(&s, a));
            }
            back = back.max(at(&s, behind));
        }
        assert!(passed[0] > 0.5 && passed[1] > 0.45, "{passed:?} m over 0.3");
        assert!(
            back < 0.6 * passed[0],
            "{back} m went back, {} on",
            passed[0]
        );
    }

    #[test]
    fn water_drawn_up_is_taken_from_the_sea() {
        let mut s = shallows(0.5);
        let v0 = s.volume();
        let mid = DVec2::splat(8.0);
        for _ in 0..120 {
            s.pour(&[Pour::of(mid, 1.2, -1.0 / 120.0)]);
            s.push(&[], 1.0 / 60.0);
            s.step(1.0 / 60.0, 6.0);
        }
        let taken = v0 - s.volume();
        assert!((taken - 1.0).abs() < 0.02, "1 m3 drawn up, {taken} m3 gone");
        // More than is there leaves the bed dry, never less than nothing.
        let mut s = shallows(0.05);
        s.pour(&[Pour::of(mid, 1.2, -50.0)]);
        assert!(s.water.iter().all(|c| c.h >= 0.0));
        let g = (mid / 0.125).floor();
        assert!(s.water[g.y as usize * 128 + g.x as usize].h < 1e-4);
    }

    #[test]
    fn two_poured_waves_break_where_they_meet() {
        // The level and the breaking on the line midway between two heaps of water landing
        // eight meters apart, against one of them landing alone.
        let run = |both: bool| {
            let mut s = shallows(0.3);
            let (a, b) = (DVec2::new(4.0, 8.0), DVec2::new(12.0, 8.0));
            let k = 64 * 128 + 64;
            let (mut level, mut breaking) = (0.0f32, 0.0f32);
            for step in 0..240 {
                if step < 15 {
                    let mut pours = vec![Pour::of(a, 1.1, 3.0 / 15.0)];
                    if both {
                        pours.push(Pour::of(b, 1.1, 3.0 / 15.0));
                    }
                    s.pour(&pours);
                }
                s.push(&[], 1.0 / 60.0);
                s.step(1.0 / 60.0, 6.0);
                level = level.max(s.water[k].h);
                breaking = breaking.max(s.froth[k].crest);
            }
            (level, breaking)
        };
        let (alone, alone_breaking) = run(false);
        let (met, met_breaking) = run(true);
        // Head on, two bores pile up to more than twice one's height over the still water.
        assert!(
            met - 0.3 > 1.9 * (alone - 0.3),
            "one wave {alone} m, two meeting {met} m"
        );
        assert!(
            met_breaking > 0.5 && met_breaking > alone_breaking,
            "breaking {alone_breaking} alone, {met_breaking} where they meet"
        );
    }

    #[test]
    fn a_foot_parts_the_water_and_keeps_it() {
        // 0.15 m of water on a flat bed; a foot stands in the middle for 4 s.
        let mut s = basin(64, 0.125, &|_, _| -0.15);
        let v0 = s.volume();
        let mid = DVec2::splat(4.0);
        for _ in 0..240 {
            s.push(&[foot(mid, 0.08, None)], 1.0 / 60.0);
            s.step(1.0 / 60.0, 6.0);
        }
        let at = |s: &SwashField, p: DVec2| {
            let g = (p / 0.125).floor();
            s.water[g.y as usize * 64 + g.x as usize].h
        };
        let (under, away) = (at(&s, mid), at(&s, mid + DVec2::new(2.5, 0.0)));
        assert!(
            (away - under - 0.08).abs() < 0.02,
            "under the foot {under}, away {away}"
        );
        assert!(
            (s.volume() - v0).abs() < 1e-3 * v0,
            "{} vs {v0}",
            s.volume()
        );
        // Stepped away: the water closes over where it stood.
        for _ in 0..240 {
            s.push(&[], 1.0 / 60.0);
            s.step(1.0 / 60.0, 6.0);
        }
        assert!((at(&s, mid) - 0.15).abs() < 0.01, "{}", at(&s, mid));
    }

    #[test]
    fn a_wading_foot_pushes_a_bow_wave_and_drags_a_wash() {
        // 0.2 m of water; a foot wades along x at 1.2 m/s.
        let mut s = basin(96, 0.125, &|_, _| -0.2);
        let mut bow = 0.0f32;
        let mut wash = 0.0f32;
        for f in 0..180 {
            let x = 2.0 + 1.2 * f as f64 / 60.0;
            let at = DVec2::new(x, 6.0);
            s.push(&[foot(at, 0.1, Some(Vec2::new(1.2, 0.0)))], 1.0 / 60.0);
            s.step(1.0 / 60.0, 6.0);
            let cell = |p: DVec2| {
                let g = (p / 0.125).floor();
                g.y as usize * 96 + g.x as usize
            };
            let ahead = cell(at + DVec2::new(0.4, 0.0));
            bow = bow.max(s.level(ahead));
            let behind = s.water[cell(at - DVec2::new(0.4, 0.0))];
            wash = wash.max(velocity(behind.h, behind.hu));
        }
        assert!(bow > 0.01, "no bow wave: {bow}");
        assert!(wash > 0.3, "no wash behind: {wash}");
    }

    #[test]
    fn the_reach_says_where_the_sand_is_wet() {
        let mut s = basin(64, 0.125, &|x, _| -0.3 + x * 0.1);
        // Wet the sand up to 5 m by hand, as a run that drained.
        for k in 0..s.sand.len() {
            if s.cell_center(k % 64, k / 64).x < 5.0 {
                s.sand[k].damp = 1.0;
            }
        }
        let r = SwashReach::of(&s);
        assert_eq!(r.n, 64 / REACH_BLOCK);
        assert_eq!(r.damp_at(DVec2::new(4.5, 3.0)), Some(1.0));
        assert_eq!(r.damp_at(DVec2::new(6.5, 3.0)), Some(0.0));
        assert_eq!(r.damp_at(DVec2::new(-1.0, 3.0)), None);
    }
    #[test]
    fn the_strip_moves_out_with_the_waves() {
        // A lake's ripples and wakes: the strip where it always was.
        assert_eq!(Strip::for_waves(0.0), Strip::default());
        assert_eq!(Strip::for_waves(0.1).from_m, 0.5);
        // A half-meter swell breaks in about 0.7 m of water: free from 1 m in.
        let surf = Strip::for_waves(0.45);
        assert_eq!((surf.from_m, surf.to_m), (1.0, 2.0));
        assert!(surf.holds(1.9) && !surf.holds(2.1));
        assert!(surf.weight(1.0) == 0.0 && (surf.weight(2.0) - 1.0).abs() < 1e-5);
        // Never deeper than the shallow-water equations hold for.
        assert_eq!(Strip::for_waves(4.0).from_m, 3.0);
        // The height it is laid out for holds while the sea hovers about a step.
        let laid = Strip::step_for(0.48, 0.0);
        assert_eq!(laid, 0.5);
        assert_eq!(Strip::step_for(0.54, laid), 0.5);
        assert_eq!(Strip::step_for(0.3, laid), 0.5);
        assert_eq!(Strip::step_for(0.6, laid), 0.75);
        assert_eq!(Strip::step_for(0.05, laid), 0.25);
    }

    #[test]
    fn each_quality_step_halves_the_cell_or_nearly() {
        use engine_world::QualityPreset as Q;
        let cells: Vec<f32> = Q::ALL.iter().map(|q| cell_for(*q)).collect();
        assert_eq!(cell_for(Q::Medium), CELL_M);
        for pair in cells.windows(2) {
            assert!(pair[1] < pair[0]);
        }
        for cell in cells {
            // The 64 m window in whole tiles, within the GPU's grid.
            let n = (64.0 / cell).round() as usize;
            assert!(
                n <= MAX_N && n.is_multiple_of(TILE),
                "{n} cells of {cell} m"
            );
            // A frame's steps keep the fastest wave under a cell a step.
            let dt = 1.0 / 30.0 / max_steps(cell) as f32;
            let surf = Strip::for_waves(0.5);
            assert!(surf.wave_speed() * dt < cell, "{cell} m cells");
            assert!((reach_block(cell) as f32 * cell - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn a_rock_is_a_dome_on_its_ellipse() {
        let rock = RockShape {
            center: DVec2::new(10.0, -4.0),
            foot: 2.0,
            half_m: Vec2::new(1.5, 0.8),
            top_m: 1.0,
            yaw: 0.0,
            relief: None,
        };
        assert_eq!(rock.height(DVec2::new(10.0, -4.0)), Some(3.0));
        // Lower toward its edge, nothing past it; longer along its x.
        let side = rock.height(DVec2::new(11.2, -4.0)).unwrap();
        assert!(side > 2.6 && side < 3.0, "{side}");
        assert!(rock.height(DVec2::new(10.0, -3.0)).is_none());
        assert!(rock.height(DVec2::new(11.7, -4.0)).is_none());
        // Turned a quarter, it is long along z.
        let turned = RockShape {
            yaw: std::f32::consts::FRAC_PI_2,
            ..rock.clone()
        };
        assert!(turned.height(DVec2::new(10.0, -2.8)).is_some());
        assert!(turned.height(DVec2::new(11.2, -4.0)).is_none());
    }

    #[test]
    fn a_rock_with_a_relief_is_its_own_shape() {
        // A slab 2 m by 1 m: 0.5 m high over its near half, a step 0.2 m high over the far.
        let quad = |x0: f32, x1: f32, y: f32| {
            let p = |x: f32, z: f32| Vec3::new(x, y, z);
            [
                [p(x0, -0.5), p(x1, -0.5), p(x1, 0.5)],
                [p(x0, -0.5), p(x1, 0.5), p(x0, 0.5)],
            ]
        };
        let relief = RockRelief::from_triangles(
            quad(-1.0, 0.0, 0.5).into_iter().chain(quad(0.0, 1.0, 0.2)),
            0.05,
        );
        assert_eq!(relief.half_m, Vec2::new(1.0, 0.5));
        assert_eq!(relief.n, [41, 21]);
        let rock = RockShape {
            center: DVec2::new(10.0, -4.0),
            foot: 2.0,
            half_m: Vec2::new(0.9, 0.45),
            top_m: 0.5,
            yaw: 0.0,
            relief: Some(relief),
        };
        let h = |x: f64, z: f64| rock.height(DVec2::new(x, z));
        assert!((h(9.5, -4.0).unwrap() - 2.5).abs() < 1e-5);
        assert!((h(10.6, -3.7).unwrap() - 2.2).abs() < 1e-5);
        // Out to its own edge (past the dome's), nothing beyond.
        assert!((h(10.98, -3.52).unwrap() - 2.2).abs() < 1e-5);
        assert!(h(11.1, -4.0).is_none() && h(10.0, -3.4).is_none());
        assert!((rock.radius() - 1.25f64.sqrt()).abs() < 1e-6);
        // Turned a quarter, it is long along z.
        let turned = RockShape {
            yaw: std::f32::consts::FRAC_PI_2,
            ..rock
        };
        assert!(turned.height(DVec2::new(10.0, -3.2)).is_some());
        assert!(turned.height(DVec2::new(10.8, -4.0)).is_none());
    }

    #[test]
    fn breaking_is_a_steep_front_a_meeting_or_a_wall() {
        // Still water, and a smooth swell passing: nothing.
        assert_eq!(
            crest_energy(0.5, Vec2::ZERO, Vec2::ZERO, 0.0, 0.0, 0.0),
            0.0
        );
        assert_eq!(
            crest_energy(
                0.5,
                Vec2::new(0.5, 0.0),
                Vec2::new(-0.02, 0.0),
                0.0,
                0.0,
                0.0
            ),
            0.0
        );
        // A bore: water running at its own steep front (the surface falls ahead of it).
        let bore = crest_energy(
            0.4,
            Vec2::new(2.0, 0.0),
            Vec2::new(-2.0 * BORE_SLOPE, 0.0),
            0.0,
            0.0,
            0.0,
        );
        assert!(bore > 0.8, "a bore's front: {bore}");
        // The same slope with the water running the other way is its back: nothing.
        let back = crest_energy(
            0.4,
            Vec2::new(-2.0, 0.0),
            Vec2::new(-2.0 * BORE_SLOPE, 0.0),
            0.0,
            0.0,
            0.0,
        );
        assert_eq!(back, 0.0);
        // Two sheets running into each other, and water thrown at a rock.
        assert!(crest_energy(0.3, Vec2::ZERO, Vec2::ZERO, -4.0, 0.0, 0.0) > 0.4);
        assert!(crest_energy(0.3, Vec2::new(2.0, 0.0), Vec2::ZERO, 0.0, 2.0, 0.0) > 1.0);
        // Two waves closing head-on at 2 m/s each, where the water between has stopped:
        // thrown up as hard as against a rock; a meter a second slower each, hardly.
        assert!(crest_energy(0.3, Vec2::ZERO, Vec2::ZERO, 0.0, 0.0, 2.0) > 1.0);
        assert!(crest_energy(0.3, Vec2::ZERO, Vec2::ZERO, 0.0, 0.0, 0.6) < 0.1);
        // A film a centimeter deep doesn't break, whatever it does.
        assert_eq!(
            crest_energy(0.01, Vec2::new(2.0, 0.0), Vec2::ZERO, 0.0, 2.0, 2.0),
            0.0
        );
    }
}
