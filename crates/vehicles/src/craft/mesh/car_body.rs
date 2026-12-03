//! A car body from its outline numbers: a signed-distance shell (lower body with a raked
//! bonnet, fender flares over the wheels, a greenhouse with tumblehome, wheel wells cut
//! out, a bed for pickups and an open tub with a roll cage for buggies), meshed with the
//! car models' narrow-band surface nets and cut along its window, lamp and grille outlines
//! so those edges follow smooth curves.

use engine_core::math::{Vec2, Vec3};

use super::materials::Mat;
use super::parts::{Drawn, Paint, add};
use super::shapes::{pipe, rbox, rod, spline};
use crate::craft::Params;
use crate::craft::geometry::BodyShape;
use crate::models::cars::mesher::{self, Assign, field_ao, split, surface_nets, vtx};
use crate::models::cars::sdf::{rmax, rmin, smax};

/// Style numbers (`BODY_STYLES`).
const COUPE: usize = 0;
const PICKUP: usize = 2;
const VAN: usize = 3;
const BUGGY: usize = 4;

/// Half the width of a panel shut line (m).
const GAP: f32 = 0.0045;

/// The body's outline, worked out once.
struct Body {
    b: BodyShape,
    zf: f32,
    zr: f32,
    ay: f32,
    hub_x: f32,
    /// Belt line, nose top, tail top, roof heights.
    yb: f32,
    yn: f32,
    yt: f32,
    yr: f32,
    /// Windshield base and the backlight base (z), their rakes (z run from belt to roof).
    z0: f32,
    z3: f32,
    ws: f32,
    bl: f32,
    /// Centre of the cabin (for the B pillar).
    zc: f32,
    has_cabin: bool,
}

impl Body {
    fn new(p: &Params) -> Self {
        let b = BodyShape::of(p);
        let (l, h, c) = (b.length, b.height, b.clearance);
        let (zf, zr) = b.axles();
        let s = b.style;
        let (kb, kn, kt) = match s {
            COUPE => (0.55, 0.3, 0.5),
            PICKUP => (0.6, 0.55, 0.6),
            VAN => (0.48, 0.45, 0.95),
            BUGGY => (0.5, 0.42, 0.45),
            _ => (0.57, 0.42, 0.55),
        };
        let cab_len = match s {
            COUPE => 0.55,
            PICKUP => 0.3,
            VAN => 0.82,
            BUGGY => 0.38,
            _ => 0.56,
        } * l;
        let zc = match s {
            PICKUP => -l * 0.5 + l * (0.5 - 0.3 * b.cabin),
            VAN => -l * 0.5 + 0.12 * l + cab_len * 0.5,
            _ => -l * 0.5 + l * (0.66 - 0.32 * b.cabin),
        };
        let (ws, bl) = match s {
            COUPE => (0.75 * h, 0.85 * h),
            PICKUP => (0.55 * h, 0.08 * h),
            VAN => (0.55 * h, 0.05 * h),
            BUGGY => (0.5 * h, 0.2 * h),
            _ => (0.78 * h, 0.6 * h),
        };
        Self {
            b,
            zf,
            zr,
            ay: b.axle_height(),
            hub_x: b.hub_x(),
            yb: c + h * kb,
            yn: c + h * kn,
            yt: c + h * kt,
            yr: c + h,
            z0: zc - cab_len * 0.5,
            z3: (zc + cab_len * 0.5).min(l * 0.5 - 0.05),
            ws,
            bl,
            zc,
            has_cabin: s != BUGGY,
        }
    }

    fn front(&self) -> f32 {
        -self.b.length * 0.5
    }

    fn back(&self) -> f32 {
        self.b.length * 0.5
    }

    /// Top of the lower body along the length.
    fn lower_top(&self, z: f32) -> f32 {
        let (zn, zt) = (self.front(), self.back());
        if z < self.z0 {
            let u = ((z - zn) / (self.z0 - zn)).clamp(0.0, 1.0);
            self.yn + (self.yb - self.yn) * (1.0 - (1.0 - u).powi(2))
        } else if z > self.z3 {
            let u = ((z - self.z3) / (zt - self.z3)).clamp(0.0, 1.0);
            self.yb + (self.yt - self.yb) * u.powf(0.7)
        } else {
            self.yb
        }
    }

    /// Half width of the lower body in plan, with fender flares over the wheels.
    fn half_width(&self, z: f32, y: f32) -> f32 {
        let w = self.b.width * 0.5;
        let (zn, zt) = (self.front(), self.back());
        let nose = 0.11 * self.b.width * (1.0 - ((z - zn) / 0.7).clamp(0.0, 1.0)).powi(2);
        let tail = 0.05 * self.b.width * (1.0 - ((zt - z) / 0.45).clamp(0.0, 1.0)).powi(2);
        // The tyre's outer face reaches about the body's edge: flares cover it.
        let r = self.b.wheel_radius;
        let flare = |za: f32| {
            let t = ((z - za) / (r + 0.3)).clamp(-1.0, 1.0);
            let vertical = 1.0
                - ((y - (self.ay + r * 0.25)) / (r * 1.1))
                    .clamp(-1.0, 1.0)
                    .powi(2);
            0.045 * (1.0 - t * t).powi(2) * vertical.max(0.0)
        };
        // Tumblehome: sides lean in toward the belt and tuck under at the sills.
        let mid = self.b.clearance + (self.yb - self.b.clearance) * 0.45;
        let lean = 0.065 * ((y - mid) / (self.yb - self.b.clearance).max(0.2)).powi(2);
        w - nose - tail + flare(self.zf) + flare(self.zr) - lean
    }

    /// The cabin's half width at height y (tumblehome toward the roof).
    fn cabin_half(&self, y: f32) -> f32 {
        let t = ((y - self.yb) / (self.yr - self.yb)).clamp(0.0, 1.0);
        let k = if self.b.style == VAN { 0.05 } else { 0.15 };
        self.b.width * 0.5 - 0.05 - self.b.width * k * t * t.sqrt()
    }

    /// Windshield and backlight lines (z of the glass at height y).
    fn ws_z(&self, y: f32) -> f32 {
        self.z0 + self.ws * ((y - self.yb) / (self.yr - self.yb))
    }

    fn bl_z(&self, y: f32) -> f32 {
        self.z3 - self.bl * ((y - self.yb) / (self.yr - self.yb))
    }

    /// Distance to a wheel arch's circle (side view), and the nearest axle's z.
    fn arch(&self, p: Vec3) -> f32 {
        let d = |za: f32| Vec2::new(p.z - za, p.y - self.ay).length();
        d(self.zf).min(d(self.zr)) - (self.b.wheel_radius + 0.035)
    }

    /// The lower body's top at (x, z): the bonnet crowned across, the wings over the wheels
    /// standing a little proud of it.
    fn top_at(&self, x: f32, z: f32) -> f32 {
        let w = self.b.width * 0.5;
        let u = (x / w).clamp(-1.2, 1.2);
        let crown = 0.035 * u * u;
        let r = self.b.wheel_radius;
        let near = |za: f32| (1.0 - ((z - za) / (r + 0.45)).powi(2)).max(0.0);
        let wing = 0.045
            * (1.0 - ((x.abs() - (w - 0.24)) / 0.2).powi(2)).max(0.0)
            * near(self.zf).max(near(self.zr));
        self.lower_top(z) - crown + wing
    }

    fn lower(&self, p: Vec3) -> f32 {
        let c = self.b.clearance;
        let (zn, zt) = (self.front(), self.back());
        // The nose and tail lean back toward the top.
        let lean_f = 0.32 * ((p.y - c) / (self.yn - c + 0.1)).clamp(0.0, 1.5);
        let lean_t = 0.2 * ((p.y - c) / (self.yt - c + 0.1)).clamp(0.0, 1.5);
        let side = (c + 0.02 - p.y)
            .max(p.y - self.top_at(p.x, p.z))
            .max(zn + lean_f - p.z)
            .max(p.z - (zt - lean_t));
        let plan = p.x.abs() - self.half_width(p.z, p.y);
        rmax(side, plan, 0.15).max(smax(side, plan, 0.05))
    }

    fn cabin(&self, p: Vec3) -> f32 {
        if !self.has_cabin {
            return f32::MAX;
        }
        let k = 1.0 / (1.0 + (self.ws / (self.yr - self.yb)).powi(2)).sqrt();
        let kb = 1.0 / (1.0 + (self.bl / (self.yr - self.yb)).powi(2)).sqrt();
        // An arched, crowned roof that rolls into the windshield and backlight.
        let top = p.y - self.roof(p.x, p.z);
        let front = (self.ws_z(p.y) - p.z) * k;
        let back = (p.z - self.bl_z(p.y)) * kb;
        let (rf, rb) = match self.b.style {
            VAN => (0.12, 0.06),
            PICKUP => (0.14, 0.06),
            _ => (0.18, 0.16),
        };
        let side = rmax(rmax(top, front, rf), back, rb).max(self.yb - 0.2 - p.y);
        let plan = p.x.abs() - self.cabin_half(p.y);
        rmax(side, plan, 0.08)
    }

    /// The roof's height at (x, z): crowned across and arched along.
    fn roof(&self, x: f32, z: f32) -> f32 {
        let crown = 0.035 * (1.0 - (x / (self.b.width * 0.5)).powi(2));
        let (za, zb) = (self.ws_z(self.yr), self.bl_z(self.yr));
        let mid = (za + zb) * 0.5;
        let half = ((zb - za) * 0.5).max(0.35);
        let arch = if self.b.style == VAN { 0.03 } else { 0.07 };
        // Only over the roof panel itself: past the glass lines the screens take over.
        self.yr + crown - arch * ((z - mid) / half).clamp(-1.2, 1.2).powi(2)
    }

    fn shell(&self, p: Vec3) -> f32 {
        let mut d = rmin(self.lower(p), self.cabin(p), 0.05);
        // Wheel wells, with the inner wall left standing.
        let well = self.arch(p).max(self.hub_x - 0.05 - p.x.abs());
        d = rmax(d, -well, 0.02);
        match self.b.style {
            PICKUP => {
                let bed = (self.z3 + 0.07 - p.z)
                    .max(p.z - (self.back() - 0.08))
                    .max(p.x.abs() - (self.b.width * 0.5 - 0.07))
                    .max(self.b.clearance + self.b.height * 0.26 - p.y);
                d = rmax(d, -bed, 0.02);
            }
            BUGGY => {
                let tub = (self.z0 + 0.1 - p.z)
                    .max(p.z - (self.z3 + 0.25))
                    .max(p.x.abs() - (self.b.width * 0.5 - 0.12))
                    .max(self.b.clearance + 0.18 - p.y);
                d = rmax(d, -tub, 0.03);
            }
            _ => {}
        }
        d
    }

    /// Negative over the side windows, windshield and backlight.
    fn window(&self, p: Vec3) -> f32 {
        if !self.has_cabin {
            return 1.0;
        }
        let band = (self.yb + 0.045 - p.y).max(p.y - (self.roof(p.x, p.z) - 0.09));
        let half = self.cabin_half(p.y);
        let side = band
            .max(self.ws_z(p.y) + 0.07 - p.z)
            .max(p.z - (self.bl_z(p.y) - 0.07))
            .max(half - 0.14 - p.x.abs());
        // The B pillar on saloons and vans.
        let side = if matches!(self.b.style, 1 | VAN) && self.z3 - self.z0 > 1.8 {
            side.max(0.045 - (p.z - (self.zc + 0.05)).abs())
        } else {
            side
        };
        let screen = band
            .max(p.x.abs() - (half - 0.09))
            .max(p.z - self.zc)
            .max(self.z0 - 0.02 - p.z);
        let back = band.max(p.x.abs() - (half - 0.1)).max(self.zc - p.z);
        let back = if self.bl < 0.15 * self.b.height {
            back.max(self.bl_z(p.y) - 0.15 - p.z)
        } else {
            back
        };
        side.min(screen).min(back)
    }

    /// The tail lamps' height: down the tail from its top edge, on the face proper.
    fn tail_y(&self) -> f32 {
        self.yt - 0.11
    }

    /// Negative over the head and tail lamps: ellipsoids at the body's corners, so the lamps
    /// wrap round them.
    fn lamp(&self, p: Vec3, front: bool) -> f32 {
        let w = self.b.width * 0.5;
        let (c, r) = if front {
            (
                Vec3::new(w * 0.66, self.yn - 0.05, self.front() + 0.2),
                Vec3::new(w * 0.26, 0.055, 0.26),
            )
        } else if self.b.style == PICKUP {
            // Tall lamps up the tailgate's corners.
            (
                Vec3::new(w * 0.95, self.tail_y() - 0.1, self.back() - 0.1),
                Vec3::new(0.09, 0.15, 0.24),
            )
        } else {
            (
                Vec3::new(w * 0.62, self.tail_y(), self.back() - 0.1),
                Vec3::new(w * 0.34, 0.05, 0.24),
            )
        };
        let q = (Vec3::new(p.x.abs(), p.y, p.z) - c) / r;
        (q.length() - 1.0) * r.min_element()
    }

    /// Negative over the front grille and lower intake.
    fn grille(&self, p: Vec3) -> f32 {
        let w = self.b.width * 0.5;
        let c = self.b.clearance;
        let yc = c + (self.yn - c) * 0.38;
        let hy = (self.yn - c) * 0.18;
        let q = Vec2::new(p.x.abs() / (w * 0.55), (p.y - yc) / hy);
        let r = (q.x.powi(4) + q.y.powi(4)).powf(0.25) - 1.0;
        (r * hy).max(p.z - (self.front() + 0.3))
    }

    /// The z of each vertical door shut line (front edge first), by style.
    fn door_lines(&self) -> Vec<f32> {
        let r = self.b.wheel_radius;
        let za = self.zf + r + 0.2;
        let behind = self.zr - r - 0.14;
        match self.b.style {
            COUPE => vec![za, ((self.zc + self.z3) * 0.5).min(behind)],
            PICKUP => vec![za, self.z3 - 0.07],
            VAN => {
                let zb = (za + 1.05).min(behind - 0.5);
                vec![za, zb, (zb + 1.15).min(behind)]
            }
            BUGGY => vec![],
            _ => vec![za, self.zc + 0.05, behind.min(self.z3 - 0.05)],
        }
    }

    /// The doors' handles: (z, y) of each, just ahead of each door's rear edge.
    fn handles(&self) -> Vec<(f32, f32)> {
        let lines = self.door_lines();
        lines
            .windows(2)
            .map(|w| (w[1] - 0.17, self.yb - 0.085))
            .collect()
    }

    /// Signed offset from the nearest panel shut line (the doors, the bonnet, the boot lid or
    /// tailgate, a van's rear doors and the fuel flap), 1 m where no line runs. The line is
    /// a band |g| < [`GAP`]; the mesh is cut at g = ±GAP, two fields that each cross zero
    /// once, since a band narrower than the mesh's cells can fall between its vertices.
    /// Where the nearest line changes, g jumps: the cuts there make slivers whose corner
    /// values straddle the band, so a triangle's own centre must lie in the band too.
    fn seam_g(&self, p: Vec3) -> f32 {
        let half = self.b.width * 0.5;
        let c = self.b.clearance;
        let ax = p.x.abs();
        let side = (half - 0.26) - ax;
        let mut best = 1.0f32;
        let mut take = |g: f32, mask: f32| {
            if mask < 0.0 && g.abs() < best.abs() {
                best = g;
            }
        };
        // Doors: vertical lines from the sill to the belt, on the body's sides.
        let doors = self.door_lines();
        for &z in &doors {
            let mask = (c + 0.1 - p.y).max(p.y - (self.yb + 0.03)).max(side);
            take(p.z - z, mask);
        }
        if self.b.style == BUGGY {
            return best;
        }
        // The bonnet: a lid between the wings, from the nose's top edge to the cowl.
        let xb = half - 0.15;
        take(
            (ax - xb)
                .max(p.z - (self.z0 - 0.05))
                .max(self.yn - 0.035 - p.y),
            -1.0,
        );
        // The boot lid or tailgate, down the tail to below the lamps.
        let boot = match self.b.style {
            PICKUP => Some((half - 0.08, self.back() - 0.3, c + self.b.height * 0.3)),
            VAN => None,
            _ => Some((half - 0.17, self.z3 + 0.06, self.tail_y() - 0.1)),
        };
        if let Some((xs, zs, ys)) = boot {
            take((ax - xs).max(zs - p.z).max(ys - p.y), -1.0);
        }
        if self.b.style == VAN {
            // Twin rear doors meet down the middle.
            let mask = (self.back() - 0.3 - p.z)
                .max(c + 0.12 - p.y)
                .max(p.y - (self.yr - 0.1));
            take(p.x, mask);
        }
        // The fuel flap on the right rear wing.
        if let Some(&last) = doors.last() {
            let zf = last + if self.b.style == PICKUP { 0.45 } else { 0.26 };
            let q = Vec2::new(p.z - zf, p.y - (self.yb - 0.13));
            let e = q.abs() - Vec2::splat(0.06);
            let sq = e.max(Vec2::ZERO).length() + e.x.max(e.y).min(0.0) - 0.02;
            take(sq, (-p.x).max(side));
        }
        best
    }

    /// Negative over the black frames round the glass (and blacked-out B pillars).
    fn frame(&self, p: Vec3) -> f32 {
        if !self.has_cabin {
            return 1.0;
        }
        let mut d = self.window(p) - 0.028;
        if matches!(self.b.style, 1 | VAN) && self.z3 - self.z0 > 1.8 {
            let band = (self.yb + 0.03 - p.y).max(p.y - (self.roof(p.x, p.z) - 0.07));
            let pillar = band
                .max((p.z - (self.zc + 0.05)).abs() - 0.05)
                .max(self.cabin_half(p.y) - 0.16 - p.x.abs());
            d = d.min(pillar);
        }
        d
    }

    /// The headlamp's running-light ring lies between these depths inside the lens's edge,
    /// and the tail lamp's lit ring between these (m, in the lamp field's units).
    const DRL: (f32, f32) = (0.007, 0.019);
    const GLOW: (f32, f32) = (0.005, 0.017);

    /// The projector lenses' x centres and height.
    fn projectors(&self) -> ([f32; 2], f32) {
        let w = self.b.width * 0.5;
        ([w * 0.55, w * 0.75], self.yn - 0.058)
    }

    /// Negative inside the projector bezels (radius r) behind the headlamp lens.
    fn projector(&self, p: Vec3, r: f32) -> f32 {
        let (xs, yc) = self.projectors();
        let x = p.x.abs();
        let d = xs
            .iter()
            .map(|&xk| Vec2::new(x - xk, p.y - yc).length())
            .fold(f32::MAX, f32::min);
        (d - r).max(p.z - (self.front() + 0.55))
    }

    /// A full-width light bar joining the tail lamps (coupes and saloons).
    fn tail_bar(&self, p: Vec3) -> f32 {
        if !matches!(self.b.style, COUPE | 1) {
            return f32::MAX;
        }
        let w = self.b.width * 0.5;
        ((p.y - self.tail_y()).abs() - 0.017)
            .max(p.x.abs() - w * 0.64)
            .max(self.back() - 0.3 - p.z)
    }

    /// Negative over the dark lower trim: the rear diffuser and the front splitter.
    fn lower_trim(&self, p: Vec3) -> f32 {
        let c = self.b.clearance;
        let diffuser = (p.y - (c + 0.15)).max(self.back() - 0.45 - p.z);
        let lip = (p.y - (c + 0.1)).max(p.z - (self.front() + 0.45));
        diffuser.min(lip)
    }

    /// x of the body's outer surface at (y, z), found by bisection outward from the middle.
    fn surface_x(&self, y: f32, z: f32) -> f32 {
        let (mut lo, mut hi) = (0.0f32, self.b.width * 0.5 + 0.2);
        for _ in 0..30 {
            let m = (lo + hi) * 0.5;
            if self.shell(Vec3::new(m, y, z)) < 0.0 {
                lo = m;
            } else {
                hi = m;
            }
        }
        lo
    }
}

/// Draw a car body (part local: ground at y = 0, nose toward −Z).
pub fn draw(d: &mut Drawn, p: &Params, paint: Paint) {
    if matches!(p.choice("style"), COUPE | super::car_sculpt::SALOON) {
        return super::car_sculpt::draw(d, p, paint);
    }
    let body = Body::new(p);
    let b = body.b;
    let shell = |q: Vec3| body.shell(q);
    let h = (b.length / 170.0).clamp(0.018, 0.05);
    let min = Vec3::new(
        -b.width * 0.5 - 0.15,
        b.clearance - 0.1,
        -b.length * 0.5 - 0.1,
    );
    let max = Vec3::new(
        b.width * 0.5 + 0.15,
        b.clearance + b.height + 0.12,
        b.length * 0.5 + 0.1,
    );
    let raw = surface_nets(&shell, min, max, h, true, 1.6);
    let raw = mesher::refine(&raw, &shell, 1, 22.0, 0.0006);
    let window = |q: Vec3| body.window(q);
    let head = |q: Vec3| body.lamp(q, true);
    let tail = |q: Vec3| body.lamp(q, false).min(body.tail_bar(q));
    let grille = |q: Vec3| body.grille(q);
    let sill_y = b.clearance + 0.075;
    let sill = |q: Vec3| (q.y - sill_y).min(body.lower_trim(q));
    let seam_out = |q: Vec3| body.seam_g(q) - GAP;
    let seam_in = |q: Vec3| body.seam_g(q) + GAP;
    let frame = |q: Vec3| body.frame(q);
    let drl_out = |q: Vec3| body.lamp(q, true) + Body::DRL.0;
    let drl_in = |q: Vec3| body.lamp(q, true) + Body::DRL.1;
    let bezel = |q: Vec3| body.projector(q, 0.037);
    let lens = |q: Vec3| body.projector(q, 0.027);
    let surround = |q: Vec3| body.grille(q) - 0.01;
    let glow_out = |q: Vec3| body.lamp(q, false) + Body::GLOW.0;
    let glow_in = |q: Vec3| body.lamp(q, false) + Body::GLOW.1;
    let bar = |q: Vec3| body.tail_bar(q);
    // Bands narrower than the mesh's cells are cut at both edges (see `Body::seam_g`).
    let fields: [&(dyn Fn(Vec3) -> f32 + Sync); 16] = [
        &window, &head, &tail, &grille, &sill, &seam_out, &frame, &drl_out, &bezel, &lens,
        &surround, &glow_out, &seam_in, &drl_in, &glow_in, &bar,
    ];
    let raw = mesher::decimate(&raw, 0.0012, 9.0, 0.3, true, |q| {
        if fields.iter().any(|f| f(q).abs() < 0.015) {
            0.0
        } else {
            1.0
        }
    });
    let cm = mesher::cut(&raw, &fields);
    let well_x = body.hub_x - 0.03;
    let inside = |k: usize, t: [u32; 3]| cm.side(k, t) < 0.0;
    let meshes = split(
        &cm.raw,
        9,
        |c, n, t| {
            let mesh = if inside(0, t) && n.y < 0.93 {
                1 // glass
            } else if inside(1, t) && n.z < 0.15 {
                if inside(9, t) || (inside(7, t) && !inside(13, t)) {
                    3 // projector lens, running-light strip
                } else if inside(8, t) {
                    6 // projector bezel
                } else {
                    7 // dark reflector behind the lens
                }
            } else if inside(2, t) && n.z > -0.15 {
                if (inside(11, t) && !inside(14, t)) || inside(15, t) {
                    4 // lit tail-lamp strips
                } else {
                    8 // smoked tail-lamp lens
                }
            } else if (inside(3, t) && n.z < -0.2)
                || inside(4, t)
                || (body.arch(c) < 0.012 && c.x.abs() < well_x + 0.04)
                || c.x.abs() < well_x && body.arch(c) < 0.03
            {
                2 // grille, sills, diffuser, wheel-well liners
            } else if inside(10, t) && n.z < -0.2 {
                6 // chrome grille surround
            } else if (inside(6, t) && n.y < 0.93)
                || (inside(5, t) && !inside(12, t) && body.seam_g(c).abs() < GAP)
            {
                2 // glass frames, shut lines
            } else if b.style == PICKUP
                && c.z > body.z3 + 0.05
                && c.x.abs() < b.width * 0.5 - 0.06
                && c.y > b.clearance + b.height * 0.25
                && c.y < body.yb - 0.02
            {
                5 // bed liner
            } else {
                0
            };
            Some(Assign { mesh, mode: 0 })
        },
        |_, _, q, n| vtx(q, n, Vec2::new(q.z, q.y), field_ao(&shell, q, n, 0.12)),
    );
    let mats = [
        Mat::Gloss(paint.own),
        Mat::Glass,
        Mat::Trim,
        Mat::Lamp,
        Mat::TailLamp,
        Mat::Trim,
        Mat::Chrome,
        Mat::LampLens,
        Mat::TailLens,
    ];
    for (m, mesh) in mats.into_iter().zip(meshes) {
        add(d, m, mesh);
    }
    // Door handles: flush chrome pulls just ahead of each door's rear edge.
    for (z, y) in body.handles() {
        let x = body.surface_x(y, z);
        for s in [-1.0f32, 1.0] {
            add(
                d,
                Mat::Chrome,
                rbox(
                    Vec3::new(s * (x + 0.002), y, z),
                    Vec3::new(0.009, 0.014, 0.075),
                    0.008,
                ),
            );
        }
    }
    // Diffuser fins under the tail.
    if matches!(b.style, COUPE | 1) {
        for k in [-1.5f32, -0.5, 0.5, 1.5] {
            add(
                d,
                Mat::Trim,
                rbox(
                    Vec3::new(k * b.width * 0.12, b.clearance + 0.06, body.back() - 0.22),
                    Vec3::new(0.008, 0.055, 0.2),
                    0.006,
                ),
            );
        }
    }
    // Mirrors, number plates, exhausts.
    if body.has_cabin {
        for s in [-1.0f32, 1.0] {
            let z = body.ws_z(body.yb + 0.09) + 0.14;
            let at = Vec3::new(
                s * (body.cabin_half(body.yb + 0.09) + 0.1),
                body.yb + 0.1,
                z,
            );
            add(
                d,
                Mat::Gloss(paint.own),
                rbox(at, Vec3::new(0.085, 0.05, 0.035), 0.022),
            );
            // The arm back to the door's sail panel.
            add(
                d,
                Mat::Trim,
                rbox(
                    Vec3::new(
                        s * (body.cabin_half(body.yb + 0.06) + 0.0),
                        body.yb + 0.07,
                        z + 0.02,
                    ),
                    Vec3::new(0.06, 0.025, 0.05),
                    0.012,
                ),
            );
            add(
                d,
                Mat::Chrome,
                rbox(
                    at + Vec3::new(0.0, 0.0, 0.031),
                    Vec3::new(0.065, 0.037, 0.002),
                    0.002,
                ),
            );
        }
    }
    let plate_y = b.clearance + (body.yn - b.clearance) * 0.32;
    let front_z = body.front() + 0.18 * ((plate_y - b.clearance) / (body.yn - b.clearance + 0.1));
    add(
        d,
        Mat::Satin(0xf0efe9),
        rbox(
            Vec3::new(0.0, plate_y, front_z - 0.015),
            Vec3::new(0.26, 0.055, 0.006),
            0.004,
        ),
    );
    let tail_y = b.clearance + (body.yt - b.clearance) * 0.55;
    let back_z = body.back() - 0.12 * ((tail_y - b.clearance) / (body.yt - b.clearance + 0.1));
    add(
        d,
        Mat::Satin(0xf0efe9),
        rbox(
            Vec3::new(0.0, tail_y, back_z + 0.012),
            Vec3::new(0.26, 0.055, 0.006),
            0.004,
        ),
    );
    for s in [-1.0f32, 1.0] {
        let x = s * b.width * 0.28;
        add(
            d,
            Mat::Chrome,
            rod(
                Vec3::new(x, b.clearance + 0.06, body.back() - 0.25),
                Vec3::new(x, b.clearance + 0.06, body.back() + 0.04),
                0.04,
                16,
            ),
        );
    }
    if b.style == BUGGY {
        // Roll cage: hoops over the tub and braces to the nose.
        let r = 0.028;
        let top = b.clearance + b.height * 1.02;
        let w = b.width * 0.5 - 0.15;
        let front = body.z0 + 0.15;
        let rear = body.z3 + 0.1;
        for (z, lean) in [(front, 0.35f32), (rear, -0.05)] {
            let hoop = spline(
                &[
                    Vec3::new(-w, body.yb - 0.1, z),
                    Vec3::new(-w * 0.85, top - 0.1, z + lean * 0.5),
                    Vec3::new(0.0, top, z + lean * 0.6),
                    Vec3::new(w * 0.85, top - 0.1, z + lean * 0.5),
                    Vec3::new(w, body.yb - 0.1, z),
                ],
                6,
            );
            add(d, Mat::Satin(paint.trim), pipe(&hoop, r, 10));
        }
        for s in [-1.0f32, 1.0] {
            add(
                d,
                Mat::Satin(paint.trim),
                rod(
                    Vec3::new(s * w * 0.85, top - 0.1, front + 0.17),
                    Vec3::new(s * w * 0.85, top - 0.1, rear - 0.05),
                    r,
                    10,
                ),
            );
        }
        // Seats.
        for s in [-1.0f32, 1.0] {
            add(
                d,
                Mat::Trim,
                rbox(
                    Vec3::new(s * w * 0.45, b.clearance + 0.35, (front + rear) * 0.5 + 0.2),
                    Vec3::new(0.2, 0.3, 0.06),
                    0.05,
                ),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::Part;
    use crate::craft::catalog::PartKind;
    use crate::craft::mesh::parts::{Drawn, Paint};

    #[test]
    fn every_body_style_meshes_with_glass_and_lamps() {
        let paint = Paint {
            own: 0xaa2222,
            primary: 0xaa2222,
            secondary: 0x111111,
            accent: 0xffcc00,
            trim: 0x333333,
        };
        for style in 0..5 {
            let p = Part::new(PartKind::CarBody)
                .with("style", style as f32)
                .all_params();
            let t = std::time::Instant::now();
            let mut d = Drawn::default();
            draw(&mut d, &p, paint);
            let ms = t.elapsed().as_millis();
            let count = |m: Mat| {
                d.fixed
                    .iter()
                    .filter(|p| p.mat == m)
                    .map(|p| p.mesh.triangle_count())
                    .sum::<usize>()
            };
            let paint_tris = count(Mat::Gloss(0xaa2222));
            println!(
                "style {style}: {paint_tris} paint, {} glass, {} lamp tris in {ms} ms",
                count(Mat::Glass),
                count(Mat::Lamp)
            );
            assert!(paint_tris > 2000);
            if style != BUGGY {
                assert!(count(Mat::Glass) > 50, "style {style} has no glass");
            }
            assert!(count(Mat::Lamp) > 4, "style {style} has no headlamps");
            assert!(
                count(Mat::LampLens) > 4,
                "style {style}: no headlamp housing"
            );
            assert!(count(Mat::TailLens) > 4, "style {style}: no tail-lamp lens");
            if style != BUGGY {
                assert!(
                    count(Mat::Chrome) > 20,
                    "style {style}: no handles or bezels"
                );
            }
        }
    }

    /// The doors' shut lines are drawn: dark trim crosses the side at each door line,
    /// between the sill and the belt.
    #[test]
    fn doors_have_shut_lines() {
        let paint = Paint {
            own: 0xaa2222,
            primary: 0xaa2222,
            secondary: 0x111111,
            accent: 0xffcc00,
            trim: 0x333333,
        };
        // Coupés and saloons are sculpted (`car_sculpt`), with their own tests.
        for style in [2usize, 3] {
            let p = Part::new(PartKind::CarBody)
                .with("style", style as f32)
                .all_params();
            let body = Body::new(&p);
            let mut d = Drawn::default();
            draw(&mut d, &p, paint);
            for z in body.door_lines() {
                let on_line = d
                    .fixed
                    .iter()
                    .filter(|p| p.mat == Mat::Trim)
                    .flat_map(|p| p.mesh.vertices.iter())
                    .filter(|v| {
                        (v.position[2] - z).abs() < 0.006
                            && v.normal[0].abs() > 0.7
                            && v.position[1] > body.b.clearance + 0.2
                            && v.position[1] < body.yb - 0.05
                    })
                    .count();
                assert!(on_line > 6, "style {style}: no shut line at z {z:.2}");
            }
        }
    }

    /// The windshield is glass, not paint: forward-facing glass above the belt.
    #[test]
    fn windshields_are_glass() {
        let paint = Paint {
            own: 0xaa2222,
            primary: 0xaa2222,
            secondary: 0x111111,
            accent: 0xffcc00,
            trim: 0x333333,
        };
        // Coupés and saloons are sculpted (`car_sculpt`), with their own tests.
        for style in [2usize, 3] {
            let p = Part::new(PartKind::CarBody)
                .with("style", style as f32)
                .all_params();
            let body = Body::new(&p);
            let mut d = Drawn::default();
            draw(&mut d, &p, paint);
            let forward = |m: Mat| {
                d.fixed
                    .iter()
                    .filter(|p| p.mat == m)
                    .flat_map(|p| p.mesh.vertices.iter())
                    .filter(|v| {
                        v.normal[2] < -0.3
                            && v.position[1] > body.yb + 0.1
                            && v.position[1] < body.yr - 0.18
                            && v.position[0].abs() < 0.3
                    })
                    .count()
            };
            let (glass, paint_n) = (forward(Mat::Glass), forward(Mat::Gloss(0xaa2222)));
            println!("style {style}: windshield {glass} glass, {paint_n} paint vertices");
            assert!(
                glass > 4 * paint_n.max(1),
                "style {style}: windshield is paint"
            );
        }
    }
}
