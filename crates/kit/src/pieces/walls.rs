//! Walls, openings, corners and floors in the four styles.
//!
//! A wall stands on a cell edge: x along it (−len/2..len/2), y up from its storey's floor,
//! its outside towards +Z. Openings are cut from the masonry or framing course by course, so
//! stones stop at a door's jambs and studs flank a window, the way a real wall is built.

use engine_core::math::{Quat, Vec2, Vec3};

use crate::build::Builder;
use crate::mats::{Dye, Mat};
use crate::pattern::Art;
use crate::{KitPiece, Style};

/// A hole in a wall: `w` wide, from `low` to `high` above the floor, centered at `x`.
#[derive(Debug, Clone, Copy)]
pub struct Opening {
    pub x: f32,
    pub w: f32,
    pub low: f32,
    pub high: f32,
    /// Round-headed: the top `w/2` is a half circle.
    pub arched: bool,
}

impl Opening {
    fn hits(&self, x0: f32, x1: f32, y0: f32, y1: f32) -> bool {
        x1 > self.x - self.w * 0.5 && x0 < self.x + self.w * 0.5 && y1 > self.low && y0 < self.high
    }
}

/// The opening a wall piece has, in a style.
pub fn opening(key: &str, style: Style, h: f32) -> Option<Opening> {
    let castle = style == Style::Castle;
    let o = |w: f32, low: f32, high: f32, arched: bool| {
        Some(Opening {
            x: 0.0,
            w,
            low,
            high: high.min(h - 0.35),
            arched,
        })
    };
    match key {
        "door" if castle => o(1.6, 0.0, 2.8, true),
        "door" if style == Style::Stone => o(1.2, 0.0, 2.3, true),
        "door" => o(1.2, 0.0, 2.25, false),
        "balcony" => o(1.2, 0.0, 2.25, false),
        "window" if castle => o(0.8, 1.0, 2.4, true),
        "window" => o(1.2, 1.0, 2.2, false),
        "shop" => o(2.8, 0.85, 2.4, false),
        "arch" => o(2.4, 0.0, 2.9, true),
        _ => None,
    }
}

/// A masonry wall's switch (for builders): dress only its outside face.
pub const OUTER_ONLY: u32 = 0x100;

/// Wall pieces' keys.
pub fn is_wall(key: &str) -> bool {
    matches!(
        key,
        "wall" | "door" | "window" | "shop" | "balcony" | "arch" | "half"
    )
}

pub fn wall(p: &KitPiece, b: &mut Builder) {
    let size = p.size();
    let key = p.piece.as_str();
    let len = size.x;
    let h = if key == "half" && p.size[1] <= 0.0 {
        1.1
    } else {
        size.y
    };
    let t = if p.size[2] > 0.0 {
        p.size[2]
    } else {
        p.style.thickness()
    };
    let hole = opening(key, p.style, h);
    match p.style {
        Style::Timber => timber(p, b, len, h, t, hole),
        Style::Stone => masonry(p, b, len, h, t, hole, false),
        Style::Castle => masonry(p, b, len, h, t, hole, true),
        Style::Lacquer => lacquer(p, b, len, h, t, hole),
    }
    if key == "half" {
        cope(p, b, len, h, t);
    }
    if let Some(o) = hole {
        fill_opening(p, b, key, o, t);
    }
    if p.level >= 1 && matches!(p.style, Style::Timber | Style::Lacquer) && key != "half" {
        jetty(p, b, len, t);
    }
}

/// A flat run of panel pieces filling `x0..x1` × `y0..y1` around the opening (`mat`, `t`
/// thick, its middle `z`).
#[allow(clippy::too_many_arguments)]
fn panel(
    b: &mut Builder,
    mat: Mat,
    x0: f32,
    x1: f32,
    y0: f32,
    y1: f32,
    t: f32,
    z: f32,
    hole: Option<Opening>,
    solid: bool,
) {
    let mut rects = vec![(x0, x1, y0, y1)];
    if let Some(o) = hole {
        let (ox0, ox1) = (o.x - o.w * 0.5, o.x + o.w * 0.5);
        if o.hits(x0, x1, y0, y1) {
            rects = vec![
                (x0, ox0.max(x0), y0, y1),
                (ox1.min(x1), x1, y0, y1),
                (ox0.max(x0), ox1.min(x1), y0, o.low.max(y0)),
                (ox0.max(x0), ox1.min(x1), o.high.min(y1), y1),
            ];
        }
    }
    for (a, c, lo, hi) in rects {
        if c - a > 0.005 && hi - lo > 0.005 {
            let size = Vec3::new(c - a, hi - lo, t);
            let at = Vec3::new((a + c) * 0.5, (lo + hi) * 0.5, z);
            b.cube(mat, size, at);
            if solid {
                b.solid(mat, size, at, Quat::IDENTITY);
            }
        }
    }
    // A round head: the corners above the springing are filled with stepped slivers.
    if let Some(o) = hole
        && o.arched
    {
        let r = o.w * 0.5;
        let spring = o.high - r;
        let n = 8;
        for i in 0..n {
            let y_a = spring + r * i as f32 / n as f32;
            let y_b = spring + r * (i + 1) as f32 / n as f32;
            let ym = (y_a + y_b) * 0.5 - spring;
            let half = (r * r - ym * ym).max(0.0).sqrt();
            for s in [-1.0f32, 1.0] {
                let inner = o.x + s * half;
                let outer = o.x + s * r;
                let (a, c) = if s < 0.0 {
                    (outer, inner)
                } else {
                    (inner, outer)
                };
                if c - a > 0.003 {
                    b.cube(
                        mat,
                        Vec3::new(c - a, y_b - y_a, t),
                        Vec3::new((a + c) * 0.5, (y_a + y_b) * 0.5, z),
                    );
                }
            }
        }
    }
}

// ----------------------------------------------------------------------------------- timber

/// How high the stones go that a timber house stands on: rain splashing off the street would
/// rot its sill.
const FOOT: f32 = 0.42;

fn stands_on_stone(p: &KitPiece) -> bool {
    p.level == 0 && p.piece != "half"
}

/// The stones under a timber wall's sill from `x0` to `x1`: a course of field stones and flat
/// ones over it, a little out from the wall.
fn stone_foot(b: &mut Builder, x0: f32, x1: f32, t: f32) {
    if x1 - x0 < 0.05 {
        return;
    }
    let top = 0.13;
    // (All of the footing's own stone: who paints the wall above does not paint this.)
    b.tinted(Vec3::splat(0.62)).cube(
        Mat::Footing,
        Vec3::new(x1 - x0, FOOT - 0.02, t + 0.04),
        Vec3::new((x0 + x1) * 0.5, FOOT * 0.5 - 0.01, 0.02),
    );
    for (low, high, short, long, out) in [
        (-0.04, FOOT - top, 0.26, 0.62, 0.075),
        (FOOT - top, FOOT, 0.55, 1.05, 0.055),
    ] {
        let mut x = x0;
        while x < x1 - 0.01 {
            let mut w = b.rng.range(short, long);
            if x1 - x - w < short * 0.7 {
                w = x1 - x;
            }
            let out = out + b.rng.range(-0.012, 0.018);
            let size = Vec3::new(w - 0.018, high - low - 0.016, t + out);
            let at = Vec3::new(x + w * 0.5, (low + high) * 0.5, out * 0.5);
            if out > 0.075 || low > 0.0 {
                b.vary(0.09).bevel(Mat::Footing, size, at, Quat::IDENTITY);
            } else {
                b.vary(0.16).cube(Mat::Footing, size, at);
            }
            x += w;
        }
    }
    b.plain();
}

fn timber(p: &KitPiece, b: &mut Builder, len: f32, h: f32, t: f32, hole: Option<Opening>) {
    let infill = 0.16;
    let beam = t;
    let half = len * 0.5;
    b.dyed(Dye::Plaster, Vec3::ONE);
    panel(
        b,
        Mat::Plaster,
        -half,
        half,
        0.0,
        h,
        infill,
        0.0,
        hole,
        true,
    );
    b.plain();
    let face = beam;
    // Sill and top plate.
    let gap = hole.filter(|o| o.low < 0.05);
    let foot = if stands_on_stone(p) { FOOT } else { 0.0 };
    let sill_h = foot + 0.22;
    match gap {
        Some(o) => {
            for (a, c) in [(-half, o.x - o.w * 0.5), (o.x + o.w * 0.5, half)] {
                if c - a > 0.02 {
                    b.vary(0.06).bevel(
                        Mat::Beam,
                        Vec3::new(c - a, 0.22, face),
                        Vec3::new((a + c) * 0.5, foot + 0.11, 0.0),
                        Quat::IDENTITY,
                    );
                }
            }
        }
        None => {
            b.vary(0.06).bevel(
                Mat::Beam,
                Vec3::new(len, 0.22, face),
                Vec3::new(0.0, foot + 0.11, 0.0),
                Quat::IDENTITY,
            );
        }
    }
    b.vary(0.06).bevel(
        Mat::Beam,
        Vec3::new(len, 0.2, face),
        Vec3::new(0.0, h - 0.1, 0.0),
        Quat::IDENTITY,
    );
    if h < 2.0 {
        b.plain();
        return;
    }
    if foot > 0.0 {
        match gap {
            Some(o) => {
                let w = o.w * 0.5 + 0.18;
                stone_foot(b, -half, o.x - w, t);
                stone_foot(b, o.x + w, half, t);
            }
            None => stone_foot(b, -half, half, t),
        }
    }
    // Studs: close studding on upper storeys, wide panels with braces on the ground.
    let close = p.level >= 1;
    let spacing = if close { 0.5 } else { 1.0 };
    let n = (len / spacing).round() as i32;
    let rail = 1.05 + foot * 0.4;
    for i in 1..n {
        let x = -half + len * i as f32 / n as f32;
        let mut runs = vec![(sill_h, h - 0.2)];
        if let Some(o) = hole {
            let near = (x - o.x).abs() < o.w * 0.5 + 0.12;
            if near {
                runs = vec![];
                if o.low > sill_h + 0.05 {
                    runs.push((sill_h, o.low));
                }
                if o.high < h - 0.25 {
                    runs.push((o.high, h - 0.2));
                }
            }
        }
        for (y0, y1) in runs {
            b.vary(0.07).bevel(
                Mat::Beam,
                Vec3::new(0.18, y1 - y0, face - 0.01),
                Vec3::new(x, (y0 + y1) * 0.5, 0.0),
                Quat::IDENTITY,
            );
        }
    }
    // Posts beside the opening, its head and (for windows) its sill rail.
    if let Some(o) = hole {
        for s in [-1.0f32, 1.0] {
            let x = o.x + s * (o.w * 0.5 + 0.09);
            b.vary(0.05).bevel(
                Mat::Beam,
                Vec3::new(0.18, h - 0.2 - sill_h.min(o.low.max(0.0)), face + 0.01),
                Vec3::new(x, (h - 0.2 + sill_h.min(o.low)) * 0.5, 0.0),
                Quat::IDENTITY,
            );
        }
        b.vary(0.05).bevel(
            Mat::Beam,
            Vec3::new(o.w + 0.36, 0.2, face + 0.01),
            Vec3::new(o.x, o.high + 0.1, 0.0),
            Quat::IDENTITY,
        );
        if o.low > 0.3 {
            b.vary(0.05).bevel(
                Mat::Beam,
                Vec3::new(o.w + 0.36, 0.16, face + 0.01),
                Vec3::new(o.x, o.low - 0.08, 0.0),
                Quat::IDENTITY,
            );
        }
    }
    // A mid rail and braces in the panels the opening leaves whole.
    let free = |x0: f32, x1: f32, y0: f32, y1: f32| {
        hole.is_none_or(|o| !o.hits(x0 - 0.1, x1 + 0.1, y0, y1))
    };
    if !close {
        for s in [-1.0f32, 1.0] {
            let (x0, x1) = if s < 0.0 {
                (-half, -half + 1.0)
            } else {
                (half - 1.0, half)
            };
            if free(x0, x1, sill_h, h - 0.2) {
                // A brace from the sill at the corner up to the stud.
                let a = Vec3::new(s * (half - 0.12), sill_h, 0.0);
                let c = Vec3::new(s * (half - 0.95), h - 0.25, 0.0);
                b.vary(0.06);
                brace(b, a, c, 0.17, face - 0.02);
            }
        }
        for i in 0..n {
            let x0 = -half + len * i as f32 / n as f32;
            let x1 = -half + len * (i + 1) as f32 / n as f32;
            if free(x0, x1, rail - 0.1, rail + 0.1) && (i > 0 && i < n - 1 || n <= 2) {
                b.vary(0.05).bevel(
                    Mat::Beam,
                    Vec3::new(x1 - x0 - 0.16, 0.16, face - 0.02),
                    Vec3::new((x0 + x1) * 0.5, rail, 0.0),
                    Quat::IDENTITY,
                );
            }
        }
    } else {
        // Upper storeys: a middle rail with curved-looking St Andrew's crosses under windows.
        for i in 0..n {
            let x0 = -half + len * i as f32 / n as f32;
            let x1 = -half + len * (i + 1) as f32 / n as f32;
            if free(x0, x1, rail - 0.1, rail + 0.1) {
                b.vary(0.05).bevel(
                    Mat::Beam,
                    Vec3::new(x1 - x0 - 0.16, 0.14, face - 0.02),
                    Vec3::new((x0 + x1) * 0.5, rail, 0.0),
                    Quat::IDENTITY,
                );
            }
        }
        if let Some(o) = hole
            && o.low > 0.6
        {
            let (x0, x1) = (o.x - o.w * 0.5, o.x + o.w * 0.5);
            for (a, c) in [
                (Vec3::new(x0, sill_h, 0.0), Vec3::new(x1, o.low - 0.16, 0.0)),
                (Vec3::new(x1, sill_h, 0.0), Vec3::new(x0, o.low - 0.16, 0.0)),
            ] {
                b.vary(0.05);
                brace(b, a, c, 0.12, face - 0.03);
            }
        }
    }
    b.plain();
}

/// A timber across a wall's panel from `a` to `c`, `w` wide on its face and `d` deep. (Not
/// [`Builder::beam`], which turns a steep timber on its side: a brace has to stand proud of
/// the plaster like the studs beside it, or it flickers through it.)
fn brace(b: &mut Builder, a: Vec3, c: Vec3, w: f32, d: f32) {
    let way = c - a;
    b.bevel(
        Mat::Beam,
        Vec3::new(way.length(), w, d),
        (a + c) * 0.5,
        Quat::from_rotation_z(way.y.atan2(way.x)),
    );
}

/// Upper timber and lacquer storeys overhang the one below on joist ends and a bressummer.
fn jetty(p: &KitPiece, b: &mut Builder, len: f32, t: f32) {
    let half = len * 0.5;
    let mat = if p.style == Style::Lacquer {
        Mat::Lacquer
    } else {
        Mat::Beam
    };
    b.vary(0.05).bevel(
        mat,
        Vec3::new(len, 0.26, 0.2),
        Vec3::new(0.0, 0.05, t * 0.5 + 0.08),
        Quat::IDENTITY,
    );
    let n = (len / 0.5).round() as i32;
    for i in 0..n {
        let x = -half + (i as f32 + 0.5) * len / n as f32;
        b.vary(0.08).bevel(
            mat,
            Vec3::new(0.13, 0.16, 0.34),
            Vec3::new(x, -0.14, t * 0.5 + 0.05),
            Quat::IDENTITY,
        );
    }
    if p.style == Style::Lacquer {
        // Red-painted brackets under the overhang every other bay.
        for i in [0, n / 2, n - 1] {
            let x = -half + (i as f32 + 0.5) * len / n as f32;
            b.plain();
            b.beam(
                Mat::LacquerRed,
                Vec3::new(x, -0.75, t * 0.5),
                Vec3::new(x, -0.2, t * 0.5 + 0.3),
                0.09,
                0.09,
            );
        }
    }
    b.plain();
}

// --------------------------------------------------------------------------------- masonry

/// Coursed stone (`castle` false: rubble courses of uneven stones and a plastered inside;
/// true: big dressed ashlar on both faces).
#[allow(clippy::too_many_arguments)]
pub(crate) fn masonry(
    p: &KitPiece,
    b: &mut Builder,
    len: f32,
    h: f32,
    t: f32,
    hole: Option<Opening>,
    castle: bool,
) {
    let half = len * 0.5;
    let skin = if castle { 0.14 } else { 0.1 };
    // The core the stones are set in, solid for walking into.
    b.plain();
    panel(
        b,
        Mat::Mortar,
        -half,
        half,
        0.0,
        h,
        t - skin * 2.0 + 0.02,
        0.0,
        hole,
        true,
    );
    let stone = if castle { Mat::Ashlar } else { Mat::Stone };
    // Castle walls are dressed on both faces, unless the inside is hidden (a gatehouse's).
    let faces: &[f32] = if castle && p.flags & OUTER_ONLY == 0 {
        &[1.0, -1.0]
    } else {
        &[1.0]
    };
    if !castle {
        // Lime plaster inside.
        b.dyed(Dye::Plaster, Vec3::splat(0.97));
        panel(
            b,
            Mat::Plaster,
            -half,
            half,
            0.0,
            h,
            0.03,
            -t * 0.5 + 0.015,
            hole,
            false,
        );
        b.plain();
    }
    for &side in faces {
        let z = side * (t * 0.5 - skin * 0.5);
        let mut y = 0.0;
        let mut row = 0u32;
        while y < h - 0.01 {
            let ch = if castle { 0.5 } else { b.rng.range(0.2, 0.36) };
            let ch = ch.min(h - y);
            let mut x = -half
                + if castle && row % 2 == 1 {
                    -0.45
                } else {
                    -b.rng.range(0.0, 0.3)
                };
            while x < half - 0.01 {
                let w = if castle {
                    b.rng.range(0.8, 1.15)
                } else {
                    b.rng.range(0.28, 0.72)
                };
                let (x0, x1) = (x.max(-half), (x + w).min(half));
                x += w;
                if x1 - x0 < 0.04 {
                    continue;
                }
                let (y0, y1) = (y, y + ch);
                let mut spans = vec![(x0, x1)];
                if let Some(o) = hole
                    && o.hits(x0, x1, y0, y1)
                {
                    // Under a round head the stones follow the curve (cut to the arch's width
                    // at the course's foot) so no corner of the opening is left empty.
                    let r = o.w * 0.5;
                    let spring = o.high - r;
                    let half_w = if o.arched && y0 > spring {
                        let dy = y0 - spring;
                        (r * r - dy * dy).max(0.0).sqrt()
                    } else {
                        r
                    };
                    let (ox0, ox1) = (o.x - half_w - 0.02, o.x + half_w + 0.02);
                    spans = vec![(x0, ox0.min(x1)), (ox1.max(x0), x1)];
                }
                for (a, c) in spans {
                    if c - a < 0.05 {
                        continue;
                    }
                    let g = 0.018;
                    let depth = skin + b.rng.range(-0.012, 0.018);
                    if castle {
                        super::stonework::stone(b);
                    } else {
                        b.vary(0.16);
                    }
                    let size = Vec3::new(c - a - g, ch - g, depth);
                    let at = Vec3::new(
                        (a + c) * 0.5,
                        y0 + ch * 0.5,
                        z + side * (depth - skin) * 0.5,
                    );
                    if castle || size.min_element() > 0.12 {
                        b.bevel(stone, size, at, Quat::IDENTITY);
                    } else {
                        b.cube(stone, size, at);
                    }
                }
            }
            y += ch;
            row += 1;
        }
    }
    b.plain();
    // A plinth course on the ground.
    if p.level == 0 && p.piece != "half" {
        let gap = hole.filter(|o| o.low < 0.05);
        let runs: Vec<(f32, f32)> = match gap {
            Some(o) => vec![(-half, o.x - o.w * 0.5), (o.x + o.w * 0.5, half)],
            None => vec![(-half, half)],
        };
        for (a, c) in runs {
            if c - a > 0.05 {
                b.vary(0.05).bevel(
                    Mat::Footing,
                    Vec3::new(c - a, 0.34, t + 0.12),
                    Vec3::new((a + c) * 0.5, 0.17, 0.0),
                    Quat::IDENTITY,
                );
            }
        }
    }
    // Dressed surrounds: jambs of alternating long and short stones, a lintel or an arch.
    if let Some(o) = hole {
        let dressed = if castle { Mat::Ashlar } else { Mat::Footing };
        let mut y = o.low;
        let mut k = 0;
        let top = if o.arched { o.high - o.w * 0.5 } else { o.high };
        while y < top - 0.05 {
            let ch = (0.32f32).min(top - y);
            for s in [-1.0f32, 1.0] {
                let w = if k % 2 == 0 { 0.42 } else { 0.28 };
                b.vary(0.05).bevel(
                    dressed,
                    Vec3::new(w, ch - 0.02, t + 0.04),
                    Vec3::new(o.x + s * (o.w * 0.5 + w * 0.5), y + ch * 0.5, 0.0),
                    Quat::IDENTITY,
                );
            }
            y += ch;
            k += 1;
        }
        if o.arched {
            // Voussoirs around the half circle, a keystone at the top.
            let r = o.w * 0.5;
            let spring = o.high - r;
            let n = if castle { 9 } else { 7 };
            for i in 0..n {
                let a = std::f32::consts::PI * (i as f32 + 0.5) / n as f32;
                let depth = if i == n / 2 { 0.48 } else { 0.38 };
                let c = Vec3::new(
                    o.x + a.cos() * (r + depth * 0.5),
                    spring + a.sin() * (r + depth * 0.5),
                    0.0,
                );
                let w = std::f32::consts::PI * (r + depth * 0.5) / n as f32 - 0.025;
                b.vary(0.05).bevel(
                    dressed,
                    Vec3::new(w, depth, t + 0.05),
                    c,
                    Quat::from_rotation_z(a - std::f32::consts::FRAC_PI_2),
                );
            }
        } else {
            b.vary(0.04).bevel(
                dressed,
                Vec3::new(o.w + 0.6, 0.3, t + 0.05),
                Vec3::new(o.x, o.high + 0.15, 0.0),
                Quat::IDENTITY,
            );
        }
        if o.low > 0.3 {
            b.vary(0.04).bevel(
                dressed,
                Vec3::new(o.w + 0.3, 0.1, t + 0.12),
                Vec3::new(o.x, o.low - 0.05, 0.03),
                Quat::IDENTITY,
            );
        }
        b.plain();
    }
}

// -------------------------------------------------------------------------------- lacquer

fn lacquer(p: &KitPiece, b: &mut Builder, len: f32, h: f32, t: f32, hole: Option<Opening>) {
    let half = len * 0.5;
    // Studs and an inner board lining, solid.
    b.plain();
    panel(
        b,
        Mat::Deck,
        -half,
        half,
        0.0,
        h,
        0.04,
        -t * 0.5 + 0.02,
        hole,
        true,
    );
    for x in [-half + 0.1, -0.68, 0.68, half - 0.1] {
        if hole.is_some_and(|o| (x - o.x).abs() < o.w * 0.5 + 0.08) {
            continue;
        }
        b.cube(
            Mat::Lacquer,
            Vec3::new(0.12, h, t - 0.06),
            Vec3::new(x, h * 0.5, 0.0),
        );
    }
    // Weatherboards outside: each overlaps the one below and tilts out at its foot.
    let board = 0.2;
    let n = (h / board).ceil() as i32;
    let tilt = Quat::from_rotation_x(0.07);
    for i in 0..n {
        let y0 = i as f32 * board;
        let y1 = (y0 + board + 0.03).min(h);
        if y1 - y0 < 0.03 {
            continue;
        }
        let spans: Vec<(f32, f32)> = match hole {
            Some(o) if o.hits(-half, half, y0, y1) => {
                vec![
                    (-half, o.x - o.w * 0.5 - 0.06),
                    (o.x + o.w * 0.5 + 0.06, half),
                ]
            }
            _ => vec![(-half, half)],
        };
        for (a, c) in spans {
            if c - a < 0.05 {
                continue;
            }
            // Boards come in lengths, so joints wander.
            let mut x = a;
            while x < c - 0.02 {
                let l = b.rng.range(1.3, 3.2).min(c - x);
                b.vary(0.12);
                b.cube_r(
                    Mat::Lacquer,
                    Vec3::new(l - 0.008, y1 - y0, 0.028),
                    Vec3::new(x + l * 0.5, (y0 + y1) * 0.5, t * 0.5 - 0.02),
                    tilt,
                );
                x += l;
            }
        }
    }
    b.plain();
    // Red sill band and a red cornice under the eaves.
    if p.piece != "half" {
        b.bevel(
            Mat::LacquerRed,
            Vec3::new(len, 0.16, 0.08),
            Vec3::new(0.0, h - 0.12, t * 0.5 + 0.03),
            Quat::IDENTITY,
        );
    }
    let gap = hole.filter(|o| o.low < 0.05);
    let runs: Vec<(f32, f32)> = match gap {
        Some(o) => vec![(-half, o.x - o.w * 0.5), (o.x + o.w * 0.5, half)],
        None => vec![(-half, half)],
    };
    for (a, c) in runs {
        if c - a > 0.05 {
            b.bevel(
                Mat::Lacquer,
                Vec3::new(c - a, 0.22, 0.1),
                Vec3::new((a + c) * 0.5, 0.11, t * 0.5 + 0.02),
                Quat::IDENTITY,
            );
        }
    }
}

/// The top of a low wall: coping stones, a rail or a capping board.
fn cope(p: &KitPiece, b: &mut Builder, len: f32, h: f32, t: f32) {
    let (mat, hh) = match p.style {
        Style::Timber => (Mat::Beam, 0.1),
        Style::Stone => (Mat::Footing, 0.12),
        Style::Castle => (Mat::Ashlar, 0.18),
        Style::Lacquer => (Mat::LacquerRed, 0.08),
    };
    b.vary(0.05).bevel(
        mat,
        Vec3::new(len, hh, t + 0.1),
        Vec3::new(0.0, h + hh * 0.5, 0.0),
        Quat::IDENTITY,
    );
    b.solid(
        mat,
        Vec3::new(len, hh, t + 0.1),
        Vec3::new(0.0, h + hh * 0.5, 0.0),
        Quat::IDENTITY,
    );
    b.plain();
}

// -------------------------------------------------------------------- what fills an opening

fn fill_opening(p: &KitPiece, b: &mut Builder, key: &str, o: Opening, t: f32) {
    match key {
        "door" | "balcony" => door(p, b, o, t),
        "window" => window(p, b, o, t, true),
        "shop" => shop(p, b, o, t),
        _ => {}
    }
    if key == "balcony" {
        balcony(p, b, t);
    }
}

fn frame_mat(style: Style) -> Mat {
    match style {
        Style::Lacquer => Mat::LacquerRed,
        _ => Mat::Beam,
    }
}

/// A plank door with battens, strap hinges and a ring; a step and the house's lamp outside.
fn door(p: &KitPiece, b: &mut Builder, o: Opening, t: f32) {
    let lacquer = p.style == Style::Lacquer;
    let castle = p.style == Style::Castle;
    let fm = frame_mat(p.style);
    if matches!(p.style, Style::Timber | Style::Lacquer) {
        // Door frame posts and head.
        for s in [-1.0f32, 1.0] {
            b.vary(0.04).bevel(
                fm,
                Vec3::new(0.12, o.high, t + 0.04),
                Vec3::new(o.x + s * (o.w * 0.5 - 0.06), o.high * 0.5, 0.0),
                Quat::IDENTITY,
            );
        }
        b.bevel(
            fm,
            Vec3::new(o.w + 0.1, 0.14, t + 0.05),
            Vec3::new(o.x, o.high - 0.07, 0.0),
            Quat::IDENTITY,
        );
    }
    // The leaf, set back in the opening, made of vertical boards.
    let leaf_w = o.w - if castle { 0.06 } else { 0.24 };
    let leaf_h = if o.arched {
        o.high - 0.02
    } else {
        o.high - 0.14
    };
    let z = -t * 0.5 + 0.12;
    let boards = if castle { 7 } else { 5 };
    let bw = leaf_w / boards as f32;
    // Lacquered doors stay red; painted boards take the building's paint.
    let (mat, dye) = if lacquer {
        (Mat::LacquerRed, Dye::None)
    } else {
        (Mat::Boards, Dye::Paint)
    };
    for i in 0..boards {
        let x = o.x - leaf_w * 0.5 + bw * (i as f32 + 0.5);
        // Under a round head the boards are cut to the arch.
        let mut top = leaf_h;
        if o.arched {
            let r = o.w * 0.5;
            let dx = (x - o.x).abs();
            top = o.high - r + (r * r - dx * dx).max(0.0).sqrt() - 0.02;
        }
        let shade = Vec3::splat(1.0 + b.rng.s() * 0.08);
        b.dyed(dye, shade);
        b.cube(
            mat,
            Vec3::new(bw - 0.012, top, 0.07),
            Vec3::new(x, top * 0.5, z),
        );
    }
    b.plain();
    // Ledges inside, iron outside.
    for y in [0.35, leaf_h - 0.45] {
        b.cube(
            Mat::Boards,
            Vec3::new(leaf_w - 0.05, 0.14, 0.05),
            Vec3::new(o.x, y, z - 0.06),
        );
        let metal = if lacquer { Mat::Brass } else { Mat::Iron };
        b.cube(
            metal,
            Vec3::new(leaf_w * 0.72, 0.06, 0.02),
            Vec3::new(o.x - leaf_w * 0.12, y, z + 0.045),
        );
        b.ball(
            metal,
            0.045,
            Vec3::new(o.x + leaf_w * 0.25, y, z + 0.045),
            6,
        );
    }
    let metal = if lacquer { Mat::Brass } else { Mat::Iron };
    b.add(
        metal,
        &engine_render::mesh::torus(0.07, 0.012, 12),
        Vec3::new(o.x + leaf_w * 0.33, 1.05, z + 0.07),
        Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
    );
    if castle {
        // Nail heads in rows.
        for iy in 0..6 {
            for ix in 0..4 {
                b.ball(
                    Mat::Iron,
                    0.022,
                    Vec3::new(
                        o.x - leaf_w * 0.36 + ix as f32 * leaf_w * 0.24,
                        0.4 + iy as f32 * 0.38,
                        z + 0.045,
                    ),
                    4,
                );
            }
        }
    }
    if lacquer {
        // The building's brass mooring seal beside the door.
        b.add(
            Mat::Brass,
            &engine_render::mesh::cylinder(0.16, 0.16, 0.03, 20),
            Vec3::new(o.x + o.w * 0.5 + 0.35, 1.55, t * 0.5 + 0.03),
            Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
        );
        b.add(
            Mat::Gold,
            &engine_render::mesh::cylinder(0.1, 0.1, 0.035, 16),
            Vec3::new(o.x + o.w * 0.5 + 0.35, 1.55, t * 0.5 + 0.035),
            Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
        );
    }
    // A stone step outside on the ground floor.
    if p.level == 0 && p.piece == "door" {
        let mat = if lacquer { Mat::Deck } else { Mat::Footing };
        b.vary(0.05).bevel(
            mat,
            Vec3::new(o.w + 0.4, 0.14, 0.55),
            Vec3::new(o.x, 0.07, t * 0.5 + 0.27),
            Quat::IDENTITY,
        );
        b.plain();
        // An iron lantern bracket by the door.
        let lx = lantern_x(&o);
        b.cube(
            Mat::Iron,
            Vec3::new(0.04, 0.04, 0.32),
            Vec3::new(lx, 2.2, t * 0.5 + 0.16),
        );
        b.cube(
            Mat::Iron,
            Vec3::new(0.18, 0.04, 0.18),
            Vec3::new(lx, 2.1, t * 0.5 + 0.3),
        );
        let glow = if lacquer { Mat::Paper } else { Mat::LitWindow };
        b.cube(
            glow,
            Vec3::new(0.13, 0.2, 0.13),
            Vec3::new(lx, 1.97, t * 0.5 + 0.3),
        );
        b.cube(
            Mat::Iron,
            Vec3::new(0.18, 0.03, 0.18),
            Vec3::new(lx, 1.86, t * 0.5 + 0.3),
        );
    }
}

fn lantern_x(o: &Opening) -> f32 {
    o.x - o.w * 0.5 - 0.45
}

/// Where the light of the lantern beside a door is, just before its glass; `None` for what has
/// none.
pub fn lantern_at(p: &KitPiece) -> Option<Vec3> {
    if p.piece != "door" || p.level != 0 {
        return None;
    }
    let o = opening("door", p.style, p.size().y)?;
    let t = if p.size[2] > 0.0 {
        p.size[2]
    } else {
        p.style.thickness()
    };
    Some(Vec3::new(lantern_x(&o), 1.95, t * 0.5 + 0.45))
}

/// A window: frame, mullion and transom, leaded panes, shutters, sill and a flower box.
fn window(p: &KitPiece, b: &mut Builder, o: Opening, t: f32, shutters: bool) {
    let lacquer = p.style == Style::Lacquer;
    let castle = p.style == Style::Castle;
    let fm = frame_mat(p.style);
    let outer = t * 0.5;
    let z = outer - if castle { 0.3 } else { 0.1 };
    let x0 = o.x - o.w * 0.5;
    let top = if o.arched { o.high - o.w * 0.5 } else { o.high };
    // Frame.
    for s in [-1.0f32, 1.0] {
        b.bevel(
            fm,
            Vec3::new(0.07, top - o.low, 0.1),
            Vec3::new(o.x + s * (o.w * 0.5 - 0.035), (o.low + top) * 0.5, z),
            Quat::IDENTITY,
        );
    }
    b.bevel(
        fm,
        Vec3::new(o.w, 0.07, 0.1),
        Vec3::new(o.x, o.low + 0.035, z),
        Quat::IDENTITY,
    );
    if !o.arched {
        b.bevel(
            fm,
            Vec3::new(o.w, 0.07, 0.1),
            Vec3::new(o.x, top - 0.035, z),
            Quat::IDENTITY,
        );
    }
    // Glass (lit from inside in Vantress) and lead cames.
    let glass = if lacquer { Mat::LitWindow } else { Mat::Glass };
    b.cube(
        glass,
        Vec3::new(o.w - 0.1, top - o.low - 0.1, 0.012),
        Vec3::new(o.x, (o.low + top) * 0.5, z - 0.01),
    );
    if o.arched {
        let r = o.w * 0.5;
        b.prism(
            glass,
            &(0..=8)
                .map(|i| {
                    let a = std::f32::consts::PI * i as f32 / 8.0;
                    Vec2::new(a.cos() * (r - 0.05), a.sin() * (r - 0.05))
                })
                .collect::<Vec<_>>(),
            0.012,
            Vec3::new(o.x, top, z - 0.01),
            Quat::IDENTITY,
        );
    }
    // The room behind them, after dark (which one, [`crate::evening`] says).
    if !lacquer {
        let up = if o.arched { o.w * 0.5 } else { 0.0 };
        b.sheet(
            Art::Evening(0),
            Vec3::new(o.x, (o.low + top + up) * 0.5, z - 0.05),
            Vec2::new(o.w - 0.06, top + up - o.low - 0.06),
        );
    }
    let mull = if lacquer { Mat::Lacquer } else { fm };
    b.bevel(
        mull,
        Vec3::new(0.06, top - o.low, 0.08),
        Vec3::new(o.x, (o.low + top) * 0.5, z),
        Quat::IDENTITY,
    );
    if top - o.low > 0.9 {
        b.bevel(
            mull,
            Vec3::new(o.w, 0.06, 0.08),
            Vec3::new(o.x, o.low + (top - o.low) * 0.62, z),
            Quat::IDENTITY,
        );
    }
    let came = if lacquer { Mat::Lacquer } else { Mat::Lead };
    let (pw, ph) = (if lacquer { 0.15 } else { 0.2 }, 0.24);
    let nx = ((o.w - 0.1) / pw).round().max(2.0) as i32;
    let ny = ((top - o.low - 0.1) / ph).round().max(2.0) as i32;
    for i in 1..nx {
        let x = x0 + 0.05 + (o.w - 0.1) * i as f32 / nx as f32;
        b.cube(
            came,
            Vec3::new(0.014, top - o.low - 0.1, 0.02),
            Vec3::new(x, (o.low + top) * 0.5, z - 0.002),
        );
    }
    for j in 1..ny {
        let y = o.low + 0.05 + (top - o.low - 0.1) * j as f32 / ny as f32;
        b.cube(
            came,
            Vec3::new(o.w - 0.1, 0.014, 0.02),
            Vec3::new(o.x, y, z - 0.002),
        );
    }
    // Sill outside.
    let sill_mat = match p.style {
        Style::Stone | Style::Castle => Mat::Footing,
        Style::Lacquer => Mat::LacquerRed,
        Style::Timber => Mat::Beam,
    };
    if !matches!(p.style, Style::Stone | Style::Castle) {
        b.bevel(
            sill_mat,
            Vec3::new(o.w + 0.26, 0.07, t * 0.5 + 0.16),
            Vec3::new(o.x, o.low - 0.02, t * 0.25 + 0.06),
            Quat::IDENTITY,
        );
    }
    if castle {
        return;
    }
    // Shutters folded back, made of boards with a Z-brace.
    if shutters {
        let leaf = o.w * 0.5;
        let sh = top - o.low;
        let smat = if lacquer {
            Mat::LacquerRed
        } else {
            Mat::Shutter
        };
        for s in [-1.0f32, 1.0] {
            let cx = o.x + s * (o.w * 0.5 + 0.1 + leaf * 0.5);
            let zz = outer + 0.04;
            for k in 0..3 {
                let bx = cx - leaf * 0.5 + leaf * (k as f32 + 0.5) / 3.0;
                let shade = Vec3::splat(1.0 + b.rng.s() * 0.07);
                b.dyed(Dye::Paint, shade);
                b.cube(
                    smat,
                    Vec3::new(leaf / 3.0 - 0.01, sh, 0.035),
                    Vec3::new(bx, o.low + sh * 0.5, zz),
                );
            }
            b.dyed(Dye::Paint, Vec3::splat(0.9));
            for y in [o.low + 0.15, top - 0.15] {
                b.cube(
                    smat,
                    Vec3::new(leaf - 0.04, 0.09, 0.03),
                    Vec3::new(cx, y, zz + 0.03),
                );
            }
            b.beam(
                smat,
                Vec3::new(cx - s * (leaf * 0.5 - 0.06), o.low + 0.2, zz + 0.03),
                Vec3::new(cx + s * (leaf * 0.5 - 0.06), top - 0.2, zz + 0.03),
                0.08,
                0.03,
            );
            b.plain();
        }
    }
    // A flower box under the window.
    let boxed = !lacquer || p.seed.is_multiple_of(2);
    if boxed && o.low > 0.6 {
        let bz = outer + 0.17;
        b.vary(0.05).bevel(
            if lacquer { Mat::Lacquer } else { Mat::Boards },
            Vec3::new(o.w + 0.1, 0.2, 0.26),
            Vec3::new(o.x, o.low - 0.2, bz),
            Quat::IDENTITY,
        );
        // Geraniums shoulder to shoulder, some leaning out, and a little ivy over the edge.
        let kind = ((p.seed / 25) % 4) as u8;
        let n = (o.w / 0.17).round().max(3.0) as usize;
        for i in 0..n {
            let x = o.x + (o.w * 0.94) * ((i as f32 + 0.5) / n as f32 - 0.5);
            let size = b.rng.range(0.34, 0.43);
            let lean = b.rng.range(-0.1, 0.45);
            let turn = Quat::from_rotation_y(b.rng.s() * 0.55) * Quat::from_rotation_x(lean);
            let at = Vec3::new(
                x + b.rng.s() * 0.02,
                o.low - 0.1 + size * 0.36,
                bz - 0.03 + 0.09 * lean + b.rng.s() * 0.03,
            );
            let light = b.rng.range(0.85, 1.2);
            // (Now and then one that has no flowers yet.)
            let art = if b.rng.f() < 0.16 {
                Art::Ivy(1)
            } else {
                Art::Posy(kind)
            };
            b.card(art, at, turn, Vec2::new(size * 1.1, size), light);
        }
        for _ in 0..2 {
            let x = o.x + b.rng.s() * o.w * 0.42;
            let turn = Quat::from_rotation_z(b.rng.s() * 0.5) * Quat::from_rotation_x(-0.1);
            let size = b.rng.range(0.16, 0.24);
            b.card(
                Art::Ivy(0),
                Vec3::new(x, o.low - 0.17, bz + 0.15),
                turn,
                Vec2::splat(size),
                1.0,
            );
        }
        b.plain();
    }
}

/// A shop front: a counter board, two lower shutters and a striped awning.
fn shop(p: &KitPiece, b: &mut Builder, o: Opening, t: f32) {
    let fm = frame_mat(p.style);
    let outer = t * 0.5;
    for s in [-1.0f32, 1.0] {
        b.bevel(
            fm,
            Vec3::new(0.14, o.high, t + 0.06),
            Vec3::new(o.x + s * (o.w * 0.5 - 0.07), o.high * 0.5, 0.0),
            Quat::IDENTITY,
        );
    }
    b.bevel(
        fm,
        Vec3::new(o.w + 0.2, 0.18, t + 0.08),
        Vec3::new(o.x, o.high + 0.05, 0.0),
        Quat::IDENTITY,
    );
    // Counter board on brackets.
    b.vary(0.05).bevel(
        Mat::Planks,
        Vec3::new(o.w - 0.2, 0.06, 0.6),
        Vec3::new(o.x, o.low, outer + 0.15),
        Quat::IDENTITY,
    );
    b.plain();
    for x in [o.x - o.w * 0.35, o.x + o.w * 0.35] {
        b.beam(
            Mat::Beam,
            Vec3::new(x, o.low - 0.45, outer),
            Vec3::new(x, o.low - 0.03, outer + 0.4),
            0.07,
            0.07,
        );
    }
    // Goods on the counter.
    for i in 0..5 {
        let x = o.x - o.w * 0.38 + o.w * 0.76 * i as f32 / 4.0;
        let mat = [Mat::Apple, Mat::Hay, Mat::Linen, Mat::Ceramic, Mat::Leaves]
            [((p.seed + i) % 5) as usize];
        b.vary(0.1);
        b.bevel(
            mat,
            Vec3::new(0.32, 0.16, 0.26),
            Vec3::new(x, o.low + 0.11, outer + 0.16),
            Quat::IDENTITY,
        );
    }
    b.plain();
    // Awning: stripes of two colours over a light frame.
    awning_over(b, o.x, o.w + 0.6, o.high + 0.35, outer, 1.3, p.seed);
}

/// A striped canvas awning sloping out from a wall at height `y` (z = the wall face).
pub fn awning_over(b: &mut Builder, x: f32, w: f32, y: f32, z: f32, out: f32, seed: u32) {
    let colours = [
        Mat::AwningRed,
        Mat::AwningBlue,
        Mat::AwningGold,
        Mat::AwningGreen,
    ];
    let main = colours[(seed % 4) as usize];
    let drop = 0.55;
    let slope = (drop / out).atan();
    let len = (out * out + drop * drop).sqrt();
    let n = ((w / 0.35).round() as i32).max(3);
    let sw = w / n as f32;
    for i in 0..n {
        let mat = if i % 2 == 0 { main } else { Mat::Canvas };
        let cx = x - w * 0.5 + sw * (i as f32 + 0.5);
        b.cube_r(
            mat,
            Vec3::new(sw, 0.025, len),
            Vec3::new(cx, y - drop * 0.5, z + out * 0.5),
            Quat::from_rotation_x(slope),
        );
        // Scalloped valance.
        b.cube(
            mat,
            Vec3::new(sw, 0.22, 0.02),
            Vec3::new(cx, y - drop - 0.1, z + out),
        );
    }
    for s in [-1.0f32, 1.0] {
        b.rod(
            Mat::Iron,
            Vec3::new(x + s * (w * 0.5 - 0.05), y - 0.05, z),
            Vec3::new(x + s * (w * 0.5 - 0.05), y - drop, z + out),
            0.018,
            6,
        );
    }
}

/// A railed balcony on brackets outside a door.
fn balcony(p: &KitPiece, b: &mut Builder, t: f32) {
    let lacquer = p.style == Style::Lacquer;
    let (deck, rail) = if lacquer {
        (Mat::Deck, Mat::LacquerRed)
    } else {
        (Mat::Planks, Mat::Beam)
    };
    let w = 2.6;
    let d = 1.1;
    let z0 = t * 0.5;
    b.vary(0.05).bevel(
        deck,
        Vec3::new(w, 0.1, d),
        Vec3::new(0.0, -0.02, z0 + d * 0.5),
        Quat::IDENTITY,
    );
    b.solid(
        deck,
        Vec3::new(w, 0.1, d),
        Vec3::new(0.0, -0.02, z0 + d * 0.5),
        Quat::IDENTITY,
    );
    b.plain();
    for x in [-w * 0.4, 0.0, w * 0.4] {
        b.beam(
            rail,
            Vec3::new(x, -0.9, z0),
            Vec3::new(x, -0.08, z0 + d * 0.85),
            0.1,
            0.1,
        );
    }
    // Railing: top rail, bottom rail and balusters.
    let top = 1.0;
    for (a, c) in [
        (
            Vec3::new(-w * 0.5, 0.0, z0 + d),
            Vec3::new(w * 0.5, 0.0, z0 + d),
        ),
        (
            Vec3::new(-w * 0.5, 0.0, z0),
            Vec3::new(-w * 0.5, 0.0, z0 + d),
        ),
        (Vec3::new(w * 0.5, 0.0, z0), Vec3::new(w * 0.5, 0.0, z0 + d)),
    ] {
        b.beam(rail, a + Vec3::Y * top, c + Vec3::Y * top, 0.07, 0.09);
        b.beam(rail, a + Vec3::Y * 0.1, c + Vec3::Y * 0.1, 0.05, 0.06);
        let n = ((c - a).length() / 0.16).round() as i32;
        for i in 0..=n {
            let q = a.lerp(c, i as f32 / n.max(1) as f32);
            b.cube(
                rail,
                Vec3::new(0.035, top - 0.1, 0.035),
                q + Vec3::Y * ((top + 0.1) * 0.5),
            );
        }
        let dir = c - a;
        let mid = (a + c) * 0.5 + Vec3::Y * 0.55;
        let size = if dir.x.abs() > dir.z.abs() {
            Vec3::new(dir.length(), 1.0, 0.08)
        } else {
            Vec3::new(0.08, 1.0, dir.length())
        };
        b.solid(rail, size, mid, Quat::IDENTITY);
    }
    // Laundry or a plant pot.
    if p.seed.is_multiple_of(3) {
        b.ball(
            Mat::Leaves,
            0.25,
            Vec3::new(-w * 0.35, 0.35, z0 + d * 0.6),
            8,
        );
        b.post(
            Mat::ClayTile,
            0.16,
            0.2,
            0.3,
            Vec3::new(-w * 0.35, 0.0, z0 + d * 0.6),
            10,
        );
    }
}

// ----------------------------------------------------------------------- corners and floors

pub fn corner(p: &KitPiece, b: &mut Builder) {
    let h = p.size().y;
    match p.style {
        Style::Timber => {
            b.vary(0.05).bevel(
                Mat::Beam,
                Vec3::new(0.28, h, 0.28),
                Vec3::new(0.0, h * 0.5, 0.0),
                Quat::IDENTITY,
            );
            b.solid(
                Mat::Beam,
                Vec3::new(0.28, h, 0.28),
                Vec3::new(0.0, h * 0.5, 0.0),
                Quat::IDENTITY,
            );
            if stands_on_stone(p) {
                b.vary(0.08).bevel(
                    Mat::Footing,
                    Vec3::new(0.46, FOOT + 0.05, 0.46),
                    Vec3::new(0.0, FOOT * 0.5 - 0.02, 0.0),
                    Quat::IDENTITY,
                );
                b.plain();
            }
            if p.level >= 1 {
                // The dragon beam's end at the jetty.
                b.bevel(
                    Mat::Beam,
                    Vec3::new(0.3, 0.3, 0.3),
                    Vec3::new(0.0, -0.1, 0.0),
                    Quat::IDENTITY,
                );
            }
        }
        Style::Stone | Style::Castle => {
            let castle = p.style == Style::Castle;
            let ch = if castle { 0.5 } else { 0.42 };
            let n = (h / ch).round().max(1.0) as i32;
            let ch = h / n as f32;
            let (long, short, depth) = if castle {
                (1.25, 0.95, 1.25)
            } else {
                (0.78, 0.56, 0.62)
            };
            let mat = if castle { Mat::Ashlar } else { Mat::Footing };
            for i in 0..n {
                let size = if i % 2 == 0 {
                    Vec3::new(long, ch - 0.02, short)
                } else {
                    Vec3::new(short, ch - 0.02, long)
                };
                let size = Vec3::new(size.x.min(depth + 0.2), size.y, size.z.min(depth + 0.2));
                b.vary(0.06).bevel(
                    mat,
                    size,
                    Vec3::new(0.0, ch * (i as f32 + 0.5), 0.0),
                    Quat::IDENTITY,
                );
                b.solid(
                    mat,
                    size,
                    Vec3::new(0.0, ch * (i as f32 + 0.5), 0.0),
                    Quat::IDENTITY,
                );
            }
        }
        Style::Lacquer => {
            b.vary(0.04).bevel(
                Mat::Lacquer,
                Vec3::new(0.26, h, 0.26),
                Vec3::new(0.0, h * 0.5, 0.0),
                Quat::IDENTITY,
            );
            b.solid(
                Mat::Lacquer,
                Vec3::new(0.26, h, 0.26),
                Vec3::new(0.0, h * 0.5, 0.0),
                Quat::IDENTITY,
            );
            b.plain();
            b.bevel(
                Mat::LacquerRed,
                Vec3::new(0.3, 0.18, 0.3),
                Vec3::new(0.0, h - 0.12, 0.0),
                Quat::IDENTITY,
            );
            b.bevel(
                Mat::LacquerRed,
                Vec3::new(0.3, 0.12, 0.3),
                Vec3::new(0.0, 0.3, 0.0),
                Quat::IDENTITY,
            );
        }
    }
    b.plain();
}

pub fn floor(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (w, d) = (s.x, s.z);
    let ground = p.level == 0;
    let boards_mat = if p.style == Style::Lacquer {
        Mat::Deck
    } else {
        Mat::Planks
    };
    if ground && p.style == Style::Castle {
        // Flagstones on the ground floor of a castle.
        let mut z = -d * 0.5;
        while z < d * 0.5 - 0.01 {
            let fd = b.rng.range(0.5, 0.9).min(d * 0.5 - z);
            let mut x = -w * 0.5;
            while x < w * 0.5 - 0.01 {
                let fw = b.rng.range(0.5, 1.1).min(w * 0.5 - x);
                let lift = b.rng.range(-0.005, 0.005);
                b.vary(0.1).cube(
                    Mat::Ashlar,
                    Vec3::new(fw - 0.02, 0.1, fd - 0.02),
                    Vec3::new(x + fw * 0.5, 0.05 + lift, z + fd * 0.5),
                );
                x += fw;
            }
            z += fd;
        }
        b.plain();
    } else {
        // A tongue through all of them, so that no daylight falls between two boards or cells.
        b.tinted(Vec3::splat(0.3));
        b.cube(boards_mat, Vec3::new(w, 0.01, d), Vec3::Y * 0.095);
        b.plain();
        // Boards along Z, in random lengths.
        let bw = 0.22;
        let n = (w / bw).round() as i32;
        for i in 0..n {
            let x = -w * 0.5 + w * (i as f32 + 0.5) / n as f32;
            let mut z = -d * 0.5;
            while z < d * 0.5 - 0.01 {
                let l = b.rng.range(1.4, 4.0).min(d * 0.5 - z);
                b.vary(0.12).cube(
                    boards_mat,
                    Vec3::new(w / n as f32 - 0.008, 0.05, l - 0.006),
                    Vec3::new(x, 0.095, z + l * 0.5),
                );
                z += l;
            }
        }
        b.plain();
        // Joists under it (a beamed ceiling for the room below).
        let jn = (w / 0.6).round() as i32;
        for i in 0..jn {
            let x = -w * 0.5 + w * (i as f32 + 0.5) / jn as f32;
            b.vary(0.05).cube(
                if p.style == Style::Lacquer {
                    Mat::Lacquer
                } else {
                    Mat::Beam
                },
                Vec3::new(0.14, 0.2, d - 0.02),
                Vec3::new(x, -0.03, 0.0),
            );
        }
        b.plain();
    }
    b.solid(
        boards_mat,
        Vec3::new(w, 0.12, d),
        Vec3::new(0.0, 0.06, 0.0),
        Quat::IDENTITY,
    );
    if ground && p.style != Style::Lacquer {
        let mat = if p.style == Style::Timber {
            Mat::Footing
        } else {
            Mat::Stone
        };
        b.vary(0.04).cube(
            mat,
            Vec3::new(w + 0.2, 0.5, d + 0.2),
            Vec3::new(0.0, -0.19, 0.0),
        );
        b.solid(
            mat,
            Vec3::new(w + 0.2, 0.5, d + 0.2),
            Vec3::new(0.0, -0.19, 0.0),
            Quat::IDENTITY,
        );
        b.plain();
    }
}
