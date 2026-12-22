//! Tessara: a terraced city of pale stone over a river's cascades, whose machines are the
//! bands of glazed tile in its walls.
//!
//! A [`marble_terrace`] is one step of a hillside garden: a retaining wall of cream stone
//! with pilasters, a cornice and the city's mosaic bands, and paving, lawn or a pool on top.
//! A [`river_cascade`] is a fall of the river over ledges of pale rock. A [`colonnade`] is a
//! stoa or a pergola, a [`sun_canopy`] one of the Pattern Exchange's tilting sails, a
//! [`tram_track`] the bed the driverless trams run on, a [`mosaic_wall`] a garden or
//! compound wall, a [`landing_pad`] where a skiff or a drone sets down, [`vine_rows`] a bed
//! of the Living Terraces, [`pale_ground`] the city's paving, and an [`arch_bridge`] one of
//! the bridges that carry the trams over the river.
//!
//! A terrace and a cascade have their origin at the middle of the front edge at the foot;
//! +Z looks out (downhill, downstream) and the body runs back.

use std::f32::consts::{PI, TAU};

use engine_core::math::{Quat, Vec3};

use super::arena::balustrade;
use crate::KitPiece;
use crate::build::Builder;
use crate::mats::Mat;

/// [`marble_terrace`]: no balustrade along the edge.
pub const NO_RAIL: u32 = 0x2000;
/// [`marble_terrace`] and [`pale_ground`]: lawn on top instead of paving.
pub const LAWN: u32 = 0x4000;
/// [`marble_terrace`]: a pool on top, brim-full to the front edge.
pub const POOL: u32 = 0x8000;
/// [`marble_terrace`]: a clipped hedge behind the balustrade.
pub const HEDGE: u32 = 0x1_0000;
/// [`marble_terrace`]: the pool spills down the face in a thin sheet.
pub const SPILL: u32 = 0x2_0000;
/// [`colonnade`]: a louvred roof of timber slats instead of a stone one.
pub const PERGOLA: u32 = 1;
/// [`colonnade`]: a strip of warm light under the front beam.
pub const LIT: u32 = 2;
/// [`colonnade`]: a wall with doors along the back instead of a second row of columns.
pub const BACK_WALL: u32 = 4;
/// [`colonnade`]: a half circle of paired columns, open to +Z; the length is its diameter.
pub const CURVED: u32 = 8;
/// [`mosaic_wall`]: the sealed black tile of the Closed Kilns.
pub const BLACK: u32 = 1;
/// [`pale_ground`]: a court of terracotta tile.
pub const TERRACOTTA: u32 = 1;

const FOOT: f32 = 0.8;

/// The city's routes as bands of tile on a face at `z`, from `x0` to `x1`: blue for water
/// and amber for power at `y`, and green for living things lower down when `green` is given.
fn bands(b: &mut Builder, x0: f32, x1: f32, y: f32, z: f32, green: Option<f32>) {
    let (len, mid) = (x1 - x0, (x0 + x1) * 0.5);
    if len < 0.3 {
        return;
    }
    b.plain();
    b.cube(
        Mat::BlueTile,
        Vec3::new(len, 0.24, 0.05),
        Vec3::new(mid, y, z),
    );
    b.cube(
        Mat::Gilt,
        Vec3::new(len, 0.1, 0.05),
        Vec3::new(mid, y + 0.2, z),
    );
    if let Some(low) = green {
        b.cube(
            Mat::Copper,
            Vec3::new(len, 0.16, 0.05),
            Vec3::new(mid, low, z),
        );
    }
}

/// One step of a terraced hillside (`p.size` = [length, rise, depth]): a retaining wall of
/// cream stone with a plinth, pilasters, a cornice and the mosaic bands, paving on top and a
/// balustrade along the edge. [`LAWN`] turfs the top, [`POOL`] fills it with water to the
/// brim ([`SPILL`] lets it run down the face), [`HEDGE`] plants a clipped hedge behind the
/// balustrade and [`NO_RAIL`] leaves the balustrade off.
pub fn marble_terrace(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (l, rise, d) = (s.x.max(1.0), s.y.max(0.3), s.z.max(1.0));
    let h = l * 0.5;
    let pool = p.flags & POOL != 0;
    b.plain();
    b.cube(
        Mat::Limestone,
        Vec3::new(l, rise + FOOT - 0.12, d),
        Vec3::new(0.0, (rise - FOOT - 0.12) * 0.5, -d * 0.5 - 0.12),
    );
    b.solid(
        Mat::Limestone,
        Vec3::new(l, rise + FOOT, d),
        Vec3::new(0.0, (rise - FOOT) * 0.5, -d * 0.5),
        Quat::IDENTITY,
    );
    // The top.
    if pool {
        let rim = 0.7;
        b.cube(
            Mat::PoolTile,
            Vec3::new(l, 0.1, d),
            Vec3::new(0.0, rise - 0.55, -d * 0.5 - 0.12),
        );
        b.cube(
            Mat::PoolWater,
            Vec3::new(l - rim * 2.0, 0.5, d - rim),
            Vec3::new(0.0, rise - 0.27, -(d - rim) * 0.5 - 0.1),
        );
        for side in [-1.0_f32, 1.0] {
            b.cube(
                Mat::Marble,
                Vec3::new(rim, 0.62, d),
                Vec3::new(side * (h - rim * 0.5), rise - 0.29, -d * 0.5 - 0.12),
            );
        }
        b.cube(
            Mat::Marble,
            Vec3::new(l, 0.62, rim),
            Vec3::new(0.0, rise - 0.29, -d + rim * 0.5 - 0.12),
        );
        // The brim the water runs over.
        b.cube(
            Mat::Marble,
            Vec3::new(l, 0.5, 0.3),
            Vec3::new(0.0, rise - 0.33, -0.05),
        );
    } else {
        let top = if p.flags & LAWN != 0 {
            Mat::Meadow
        } else {
            Mat::Marble
        };
        b.cube(
            top,
            Vec3::new(l, 0.12, d),
            Vec3::new(0.0, rise - 0.06, -d * 0.5 - 0.12),
        );
    }
    // The face: a plinth, pilasters, the bands between them and a cornice.
    b.cube(
        Mat::Marble,
        Vec3::new(l, 0.7, 0.3),
        Vec3::new(0.0, 0.35 - FOOT * 0.5, 0.05),
    );
    let bays = (l / 6.5).round().max(1.0) as usize;
    let bay = l / bays as f32;
    if rise > 2.2 {
        for i in 0..=bays {
            let x = (-h + bay * i as f32).clamp(-h + 0.4, h - 0.4);
            b.vary(0.04);
            b.cube(
                Mat::Marble,
                Vec3::new(0.8, rise - 0.3, 0.26),
                Vec3::new(x, (rise - 0.3) * 0.5, 0.02),
            );
        }
        b.plain();
        bands(
            b,
            -h,
            h,
            rise * 0.62,
            -0.08,
            (rise > 5.0).then_some(rise * 0.3),
        );
    }
    b.cube(
        Mat::Marble,
        Vec3::new(l + 0.1, 0.3, 0.6),
        Vec3::new(0.0, rise - 0.15, 0.08),
    );
    if pool && p.flags & SPILL != 0 {
        b.cube(
            Mat::StreamWater,
            Vec3::new(l - 1.6, rise, 0.08),
            Vec3::new(0.0, rise * 0.5, 0.42),
        );
        let streaks = (l * 0.8).round() as usize;
        for _ in 0..streaks {
            let run = rise * b.rng.range(0.3, 0.9);
            b.cube(
                Mat::Foam,
                Vec3::new(b.rng.range(0.15, 0.5), run, 0.05),
                Vec3::new(b.rng.range(-h + 1.2, h - 1.2), run * 0.5, 0.48),
            );
        }
    }
    if p.flags & NO_RAIL == 0 && !pool {
        balustrade(b, -h, h, rise, -0.3);
        if p.flags & HEDGE != 0 && d > 3.0 {
            b.vary(0.1);
            b.cube(
                Mat::Leaves,
                Vec3::new(l - 1.2, 1.0, 0.9),
                Vec3::new(0.0, rise + 0.5, -1.3),
            );
            b.plain();
        }
    }
}

/// A fall of the river (`p.size` = [width, drop, run]) over ledges of pale rock: sheets of
/// white water, a pool on every ledge and a boil at each foot. The river above is at the
/// height of `drop`, `run` back from the origin; the foot is at the origin.
pub fn river_cascade(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (w, drop, run) = (s.x.max(1.0), s.y.max(0.5), s.z.max(1.0));
    let steps = (drop / 2.2).round().clamp(1.0, 6.0) as usize;
    let (sh, sr) = (drop / steps as f32, run / steps as f32);
    let rock = Vec3::new(0.86, 0.84, 0.78);
    for i in 0..steps {
        // The fall off ledge `i` and the ledge below it.
        let top = drop - sh * i as f32;
        let low = top - sh;
        let z = -run + sr * (i as f32 + 0.35);
        b.tinted(rock);
        b.vary(0.06);
        b.cube(
            Mat::DamStone,
            Vec3::new(w, top + 1.5, sr),
            Vec3::new(0.0, (top - 1.5) * 0.5 - 0.1, z - sr * 0.5),
        );
        b.plain();
        b.cube(
            Mat::StreamWater,
            Vec3::new(w * 0.97, sh, 0.14),
            Vec3::new(0.0, low + sh * 0.5, z + 0.1),
        );
        b.cube(
            Mat::StreamWater,
            Vec3::new(w * 0.97, 0.14, sr),
            Vec3::new(0.0, top - 0.02, z - sr * 0.5),
        );
        let streaks = (w * 1.6).round().max(5.0) as usize;
        for _ in 0..streaks {
            let wide = b.rng.range(0.3, 1.3);
            let part = b.rng.range(0.55, 1.0);
            b.cube(
                Mat::Foam,
                Vec3::new(wide, sh * part, 0.08),
                Vec3::new(
                    b.rng.range(-w * 0.47, w * 0.47),
                    low + sh * part * 0.5,
                    z + 0.2,
                ),
            );
        }
        let boils = (w * 1.2).round().max(5.0) as usize;
        for _ in 0..boils {
            let r = b.rng.range(0.35, 0.95);
            b.ball(
                Mat::Foam,
                r,
                Vec3::new(
                    b.rng.range(-w * 0.48, w * 0.48),
                    low + r * 0.15,
                    z + 0.3 + b.rng.range(0.0, sr * 0.3),
                ),
                7,
            );
        }
        // Rocks that part the water on the ledge.
        for _ in 0..(w / 9.0).round() as usize {
            let r = b.rng.range(0.6, 1.4);
            b.tinted(rock);
            b.ball(
                Mat::DamStone,
                r,
                Vec3::new(
                    b.rng.range(-w * 0.45, w * 0.45),
                    top - r * 0.3,
                    z - b.rng.range(0.1, 0.8) * sr,
                ),
                7,
            );
            b.plain();
        }
    }
    // The wash running out from the foot.
    for _ in 0..(w * 0.9).round() as usize {
        let long = b.rng.range(3.0, 11.0);
        b.cube(
            Mat::Foam,
            Vec3::new(b.rng.range(0.3, 1.1), 0.05, long),
            Vec3::new(
                b.rng.range(-w * 0.48, w * 0.48),
                0.06,
                1.0 + b.rng.range(0.0, 14.0) + long * 0.5,
            ),
        );
    }
    b.solid(
        Mat::DamStone,
        Vec3::new(w, drop, run),
        Vec3::new(0.0, drop * 0.5 - 0.3, -run * 0.5 - sr * 0.3),
        Quat::IDENTITY,
    );
}

/// One marble column on `base`, `h` tall with its base block and capital.
fn column(b: &mut Builder, base: Vec3, h: f32, r: f32) {
    b.cube(
        Mat::Marble,
        Vec3::new(r * 2.7, 0.22, r * 2.7),
        base + Vec3::Y * 0.11,
    );
    b.post(Mat::Marble, r, r * 0.84, h - 0.5, base + Vec3::Y * 0.22, 12);
    b.cube(
        Mat::Marble,
        Vec3::new(r * 2.9, 0.28, r * 2.9),
        base + Vec3::Y * (h - 0.14),
    );
}

/// A stoa (`p.size` = [length, height, depth]): two steps, a row of marble columns along the
/// front and another along the back, beams and a flat stone roof. [`PERGOLA`] roofs it with
/// tilted timber slats, [`BACK_WALL`] closes the back with a wall and its mosaic bands, and
/// [`LIT`] runs a strip of warm light under the front beam.
pub fn colonnade(p: &KitPiece, b: &mut Builder) {
    if p.flags & CURVED != 0 {
        curved_colonnade(p, b);
        return;
    }
    let s = p.size();
    let (l, h, d) = (s.x.max(2.0), s.y.max(2.5), s.z.max(1.6));
    let half = l * 0.5;
    b.plain();
    b.cube(
        Mat::Marble,
        Vec3::new(l + 0.9, 0.2, d + 0.9),
        Vec3::new(0.0, 0.1, 0.0),
    );
    b.cube(
        Mat::Marble,
        Vec3::new(l + 0.3, 0.2, d + 0.3),
        Vec3::new(0.0, 0.3, 0.0),
    );
    b.solid(
        Mat::Marble,
        Vec3::new(l + 0.3, 0.4, d + 0.3),
        Vec3::new(0.0, 0.2, 0.0),
        Quat::IDENTITY,
    );
    let floor = 0.4;
    let shaft = h - floor - 0.55;
    let r = (shaft * 0.055).clamp(0.2, 0.42);
    let n = (l / (r * 9.5)).round().max(1.0) as usize;
    let gap = (l - 0.9) / n as f32;
    let (front, back) = (d * 0.5 - 0.45, -d * 0.5 + 0.45);
    let wall = p.flags & BACK_WALL != 0;
    for i in 0..=n {
        let x = -half + 0.45 + gap * i as f32;
        column(b, Vec3::new(x, floor, front), shaft, r);
        if !wall && d > 2.6 {
            column(b, Vec3::new(x, floor, back), shaft, r);
        }
    }
    if wall {
        b.wall(
            Mat::Limestone,
            Vec3::new(l, shaft, 0.4),
            Vec3::new(0.0, floor + shaft * 0.5, back),
        );
        bands(b, -half, half, floor + shaft * 0.66, back + 0.22, None);
        // Doors with warm light behind them.
        for i in 0..n {
            if i % 2 == 1 {
                continue;
            }
            let x = -half + 0.45 + gap * (i as f32 + 0.5);
            b.cube(
                Mat::LitWindow,
                Vec3::new(1.1, shaft * 0.5, 0.06),
                Vec3::new(x, floor + shaft * 0.25, back + 0.22),
            );
        }
    }
    // Beams over both rows and across the ends.
    let beam_y = floor + shaft + 0.24;
    for z in [front, back] {
        b.cube(
            Mat::Marble,
            Vec3::new(l + 0.2, 0.48, 0.7),
            Vec3::new(0.0, beam_y, z),
        );
    }
    for x in [-half + 0.45, half - 0.45] {
        b.cube(
            Mat::Marble,
            Vec3::new(0.7, 0.48, d - 0.9),
            Vec3::new(x, beam_y, 0.0),
        );
    }
    if p.flags & LIT != 0 {
        b.cube(
            Mat::LitWindow,
            Vec3::new(l - 1.2, 0.05, 0.14),
            Vec3::new(0.0, beam_y - 0.27, front - 0.1),
        );
    }
    let top = beam_y + 0.24;
    if p.flags & PERGOLA != 0 {
        let slats = (l / 0.42).round() as usize;
        let tilt = Quat::from_rotation_z(0.5);
        for i in 0..slats {
            let x = -half + 0.3 + (l - 0.6) * (i as f32 + 0.5) / slats as f32;
            b.cube_r(
                Mat::Boards,
                Vec3::new(0.3, 0.035, d + 0.5),
                Vec3::new(x, top + 0.14, 0.0),
                tilt,
            );
        }
        for z in [front, 0.0, back] {
            b.cube(
                Mat::Brass,
                Vec3::new(l + 0.4, 0.1, 0.12),
                Vec3::new(0.0, top + 0.03, z),
            );
        }
    } else {
        b.cube(
            Mat::Marble,
            Vec3::new(l + 0.7, 0.22, d + 0.7),
            Vec3::new(0.0, top + 0.11, 0.0),
        );
        b.cube(
            Mat::Marble,
            Vec3::new(l + 1.0, 0.14, d + 1.0),
            Vec3::new(0.0, top + 0.29, 0.0),
        );
    }
}

/// [`colonnade`] with [`CURVED`]: a half ring of paired columns round the origin, open to
/// +Z, on two steps, under a flat roof with urns over every other pair.
fn curved_colonnade(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (dia, h) = (s.x.max(6.0), s.y.max(2.5));
    let d = s.z.clamp(1.6, dia * 0.3);
    let (outer, inner) = (dia * 0.5, dia * 0.5 - d);
    let floor = 0.4;
    let shaft = h - floor - 0.55;
    let r = (shaft * 0.055).clamp(0.2, 0.42);
    let n = ((PI * outer) / (r * 9.5)).round().max(4.0) as usize;
    let step = PI / n as f32;
    let chord = |radius: f32| 2.0 * radius * (step * 0.5).sin();
    let beam_y = floor + shaft + 0.24;
    let top = beam_y + 0.24;
    b.plain();
    for i in 0..=n {
        // From the +X end round the back to the -X end.
        let a = step * i as f32;
        let dir = Vec3::new(a.cos(), 0.0, -a.sin());
        column(b, dir * (outer - 0.45) + Vec3::Y * floor, shaft, r);
        column(b, dir * (inner + 0.45) + Vec3::Y * floor, shaft, r);
        if i % 2 == 0 {
            let at = dir * (outer - 0.45) + Vec3::Y * (top + 0.36);
            b.post(Mat::Marble, 0.2, 0.3, 0.7, at, 8);
            b.ball(Mat::Marble, 0.26, at + Vec3::Y * 0.85, 8);
        }
        if i == n {
            break;
        }
        let am = step * (i as f32 + 0.5);
        let mid = Vec3::new(am.cos(), 0.0, -am.sin());
        let rot = Quat::from_rotation_y(am + PI * 0.5);
        let ring = mid * (outer - d * 0.5);
        let long = chord(outer + 0.5) + 0.05;
        b.cube_r(
            Mat::Marble,
            Vec3::new(long, 0.2, d + 0.9),
            ring + Vec3::Y * 0.1,
            rot,
        );
        b.cube_r(
            Mat::Marble,
            Vec3::new(long, 0.2, d + 0.3),
            ring + Vec3::Y * 0.3,
            rot,
        );
        b.solid(
            Mat::Marble,
            Vec3::new(long, 0.4, d + 0.3),
            ring + Vec3::Y * 0.2,
            rot,
        );
        for radius in [outer - 0.45, inner + 0.45] {
            b.cube_r(
                Mat::Marble,
                Vec3::new(chord(radius + 0.35) + 0.05, 0.48, 0.7),
                mid * radius + Vec3::Y * beam_y,
                rot,
            );
        }
        if p.flags & LIT != 0 {
            b.cube_r(
                Mat::LitWindow,
                Vec3::new(chord(inner + 0.45) * 0.8, 0.05, 0.14),
                mid * (inner + 0.55) + Vec3::Y * (beam_y - 0.27),
                rot,
            );
        }
        b.cube_r(
            Mat::Marble,
            Vec3::new(long, 0.22, d + 0.7),
            ring + Vec3::Y * (top + 0.11),
            rot,
        );
        b.cube_r(
            Mat::Marble,
            Vec3::new(long + 0.1, 0.14, d + 1.0),
            ring + Vec3::Y * (top + 0.29),
            rot,
        );
        // The mosaic band round the roof's edge, outside and in.
        for (radius, mat) in [(outer + 0.36, Mat::BlueTile), (inner - 0.36, Mat::Gilt)] {
            b.cube_r(
                mat,
                Vec3::new(chord(radius) + 0.03, 0.1, 0.04),
                mid * radius + Vec3::Y * (top + 0.11),
                rot,
            );
        }
    }
}

/// One of the tilting sails of a market (`p.size` = [length, height of the high edge,
/// width]): four bronze masts, a sheet of cream canvas stretched between them and stays down
/// to the paving. The high edge is along +Z.
pub fn sun_canopy(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (l, h, w) = (s.x.max(2.0), s.y.max(2.5), s.z.max(2.0));
    let low = h * b.rng.range(0.62, 0.78);
    let (hx, hz) = (l * 0.5, w * 0.5);
    b.plain();
    for (x, z, top) in [(-hx, hz, h), (hx, hz, h), (-hx, -hz, low), (hx, -hz, low)] {
        b.post(Mat::Brass, 0.11, 0.07, top + 0.5, Vec3::new(x, 0.0, z), 8);
        b.ball(Mat::Brass, 0.14, Vec3::new(x, top + 0.55, z), 6);
        let out = Vec3::new(x.signum() * 2.2, 0.0, z.signum() * 1.2);
        b.rod(
            Mat::LineSteel,
            Vec3::new(x, top + 0.3, z),
            Vec3::new(x, 0.05, z) + out,
            0.02,
            4,
        );
    }
    let slope = (h - low).atan2(w);
    let len = (h - low).hypot(w);
    let tilt = Quat::from_rotation_x(-slope);
    b.vary(0.05);
    b.cube_r(
        Mat::Sailcloth,
        Vec3::new(l * 0.97, 0.05, len * 0.97),
        Vec3::new(0.0, (h + low) * 0.5, 0.0),
        tilt,
    );
    b.plain();
    // The hem, in the amber of the routes that tilt it.
    for (z, y) in [(hz, h), (-hz, low)] {
        b.cube(
            Mat::Gilt,
            Vec3::new(l * 0.97, 0.07, 0.07),
            Vec3::new(0.0, y, z * 0.97),
        );
    }
}

/// The bed a tram runs on (`p.size` = [length, thickness, width]): pale slabs, two bronze
/// rails and the amber route between them. The origin is the middle of its top.
pub fn tram_track(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (l, t, w) = (s.x.max(1.0), s.y.max(0.05), s.z.max(1.6));
    b.plain();
    b.cube(
        Mat::Marble,
        Vec3::new(l, t, w),
        Vec3::new(0.0, -t * 0.5, 0.0),
    );
    for z in [-0.72_f32, 0.72] {
        b.cube(
            Mat::Brass,
            Vec3::new(l, 0.07, 0.08),
            Vec3::new(0.0, 0.035, z),
        );
    }
    b.cube(
        Mat::Gilt,
        Vec3::new(l, 0.02, 0.16),
        Vec3::new(0.0, 0.01, 0.0),
    );
}

/// A wall (`p.size` = [length, height, thickness]) of cream stone with a coping, piers and
/// the mosaic bands on both faces; with [`BLACK`] the bands and the coping are the sealed
/// black tile of the Closed Kilns.
pub fn mosaic_wall(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (l, h, t) = (s.x.max(0.5), s.y.max(0.5), s.z.max(0.2));
    let half = l * 0.5;
    let black = p.flags & BLACK != 0;
    b.plain();
    b.wall(
        Mat::Limestone,
        Vec3::new(l, h, t),
        Vec3::new(0.0, h * 0.5, 0.0),
    );
    b.cube(
        if black { Mat::Blackstone } else { Mat::Marble },
        Vec3::new(l + 0.1, 0.18, t + 0.24),
        Vec3::new(0.0, h + 0.09, 0.0),
    );
    let piers = (l / 8.0).round().max(1.0) as usize;
    for i in 0..=piers {
        let x = (-half + l * i as f32 / piers as f32).clamp(-half + 0.35, half - 0.35);
        b.cube(
            Mat::Marble,
            Vec3::new(0.7, h + 0.3, t + 0.3),
            Vec3::new(x, (h + 0.3) * 0.5, 0.0),
        );
    }
    for side in [-1.0_f32, 1.0] {
        let z = side * (t * 0.5 + 0.02);
        if black {
            b.cube(
                Mat::Blackstone,
                Vec3::new(l, 0.5, 0.05),
                Vec3::new(0.0, h * 0.66, z),
            );
        } else {
            bands(b, -half, half, h * 0.66, z, None);
        }
    }
}

/// Where a skiff or a cargo drone sets down (`p.size` = [diameter, height, -]): a round
/// plate of white tile with a bronze rim, a blue mark and amber lights round its edge.
pub fn landing_pad(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (r, h) = (s.x.max(1.0) * 0.5, s.y.max(0.1));
    b.plain();
    b.post(Mat::Ceramic, r, r, h, Vec3::ZERO, 28);
    b.post(Mat::Brass, r + 0.12, r + 0.12, h * 0.6, Vec3::ZERO, 28);
    b.post(Mat::BlueTile, r * 0.42, r * 0.42, 0.02, Vec3::Y * h, 20);
    b.post(Mat::Ceramic, r * 0.3, r * 0.3, 0.03, Vec3::Y * h, 20);
    let lights = 10;
    for i in 0..lights {
        let a = TAU * i as f32 / lights as f32;
        b.cube(
            Mat::LitWindow,
            Vec3::new(0.16, 0.05, 0.16),
            Vec3::new(a.cos() * r * 0.88, h + 0.02, a.sin() * r * 0.88),
        );
    }
    b.solid(
        Mat::Ceramic,
        Vec3::new(r * 1.6, h, r * 1.6),
        Vec3::Y * (h * 0.5),
        Quat::IDENTITY,
    );
}

/// A bed of the Living Terraces (`p.size` = [length, height of the crop, width]): dark soil
/// and rows of vine or vegetables along its length, with the green band of tile that feeds
/// them along the front.
pub fn vine_rows(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (l, h, w) = (s.x.max(1.0), s.y.max(0.2), s.z.max(1.0));
    b.plain();
    b.cube(Mat::Soil, Vec3::new(l, 0.16, w), Vec3::new(0.0, 0.08, 0.0));
    b.cube(
        Mat::Copper,
        Vec3::new(l, 0.2, 0.12),
        Vec3::new(0.0, 0.1, w * 0.5),
    );
    let rows = (w / 1.7).floor().max(1.0) as usize;
    let gap = w / rows as f32;
    for i in 0..rows {
        let z = -w * 0.5 + gap * (i as f32 + 0.5);
        let mut x = -l * 0.5 + 0.4;
        while x < l * 0.5 - 0.6 {
            let long = b.rng.range(1.6, 3.4).min(l * 0.5 - 0.3 - x);
            let tall = h * b.rng.range(0.75, 1.1);
            b.vary(0.16);
            b.cube(
                if b.rng.f() < 0.8 {
                    Mat::Leaves
                } else {
                    Mat::Crop
                },
                Vec3::new(long - 0.15, tall, 0.55),
                Vec3::new(x + long * 0.5, 0.16 + tall * 0.5, z),
            );
            x += long;
        }
    }
    b.plain();
}

/// Paving (`p.size` = [length, thickness, width]; the origin is the middle of its top): the
/// city's pale stone, or with [`LAWN`] grass, or with [`TERRACOTTA`] a court of clay tile.
pub fn pale_ground(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (l, t, w) = (s.x.max(0.5), s.y.max(0.05), s.z.max(0.5));
    b.plain();
    let mat = if p.flags & LAWN != 0 {
        Mat::Meadow
    } else if p.flags & TERRACOTTA != 0 {
        Mat::ClayTile
    } else {
        Mat::Limestone
    };
    b.cube(mat, Vec3::new(l, t, w), Vec3::new(0.0, -t * 0.5, 0.0));
}

/// A bridge of pale stone on round arches (`p.size` = [span, height of the deck over the
/// water, width]): piers, arch rings of marble, parapets with the mosaic bands outside. The
/// origin is the middle of the deck's top and the bridge runs along X.
pub fn arch_bridge(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (l, h, w) = (s.x.max(4.0), s.y.max(2.0), s.z.max(2.0));
    let half = l * 0.5;
    let arches = (l / (h * 1.7).clamp(9.0, 20.0)).round().max(1.0) as usize;
    let bay = l / arches as f32;
    let pier = 1.7_f32.min(bay * 0.25);
    b.plain();
    b.cube(
        Mat::Marble,
        Vec3::new(l, 0.5, w),
        Vec3::new(0.0, -0.25, 0.0),
    );
    b.solid(
        Mat::Marble,
        Vec3::new(l, 0.5, w),
        Vec3::new(0.0, -0.25, 0.0),
        Quat::IDENTITY,
    );
    for side in [-1.0_f32, 1.0] {
        let z = side * (w * 0.5 - 0.18);
        b.wall(
            Mat::Limestone,
            Vec3::new(l, 1.0, 0.36),
            Vec3::new(0.0, 0.5, z),
        );
        b.cube(
            Mat::Marble,
            Vec3::new(l + 0.1, 0.12, 0.5),
            Vec3::new(0.0, 1.06, z),
        );
        bands(b, -half, half, 0.45, z + side * 0.2, None);
    }
    for i in 0..=arches {
        let x = -half + bay * i as f32;
        b.cube(
            Mat::Limestone,
            Vec3::new(pier, h + 1.0, w + 0.7),
            Vec3::new(x, -0.5 - (h + 1.0) * 0.5, 0.0),
        );
        b.cube(
            Mat::Marble,
            Vec3::new(pier + 0.4, 0.4, w + 1.1),
            Vec3::new(x, -0.5 - h * 0.45, 0.0),
        );
    }
    let r = ((bay - pier) * 0.5).min(h - 0.8).max(0.8);
    let cy = -0.5 - 0.7 - r;
    for i in 0..arches {
        let cx = -half + bay * (i as f32 + 0.5);
        let stones = 14;
        let long = PI * (r + 0.3) / stones as f32 + 0.06;
        for k in 0..stones {
            let a = PI * (k as f32 + 0.5) / stones as f32;
            b.vary(0.05);
            b.cube_r(
                Mat::Marble,
                Vec3::new(0.6, long, w + 0.16),
                Vec3::new(cx + a.cos() * (r + 0.3), cy + a.sin() * (r + 0.3), 0.0),
                Quat::from_rotation_z(a),
            );
        }
        b.plain();
        // The wall over the arch, in slices that follow its curve.
        let slices = 12;
        let wide = (bay - pier) / slices as f32;
        for j in 0..slices {
            let dx = -(bay - pier) * 0.5 + wide * (j as f32 + 0.5);
            let under = if dx.abs() < r {
                cy + (r * r - dx * dx).sqrt() + 0.3
            } else {
                cy
            };
            let tall = -0.5 - under;
            if tall > 0.05 {
                b.cube(
                    Mat::Limestone,
                    Vec3::new(wide + 0.02, tall, w),
                    Vec3::new(cx + dx, under + tall * 0.5, 0.0),
                );
            }
        }
    }
}
