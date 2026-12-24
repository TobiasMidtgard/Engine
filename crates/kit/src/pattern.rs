//! What is drawn on cloth: woven blankets and rugs, heraldic banners and shields, painted
//! awnings, a book's pages, and the tongues of a fire.
//!
//! A pattern in vertex colours goes to mud at a distance, when the mesh loses its vertices.
//! So each of these is a small picture, painted here once and shared by every piece that
//! wears it ([`crate::mats::Mat::Drawn`]); the cloth that carries it needs no more triangles
//! than its folds.

use std::f32::consts::TAU;

use engine_core::math::{Vec2, Vec3, Vec4};
use engine_render::Image;
use serde::{Deserialize, Serialize};

/// A picture some piece wears. The number picks its colours (and its arms), as a building's
/// seed picks its paint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Art {
    /// A checked wool blanket.
    Blanket(u8),
    /// A knotted rug: a border and a field of lozenges.
    Rug(u8),
    /// A banner's cloth, down to the notch between its two tails.
    Banner(u8),
    /// A heater shield's painted face.
    Shield(u8),
    /// The square of cloth behind a lord's back.
    Hanging(u8),
    /// The long carpet that runs up to a high seat.
    Carpet(u8),
    /// A linen runner with a woven band at its hanging end.
    Runner(u8),
    /// The cloth over an altar.
    AltarCloth(u8),
    /// A written page, the left one with a red initial.
    Page { left: bool },
    /// A market awning: seams, stripes, rain marks and a patch.
    Awning(u8),
    /// A market tent's undyed cloth, all four sides of it as seen from above: its colour is
    /// the piece's own.
    Tent,
    /// The coarse cloth down the front of a counter.
    Skirt(u8),
    /// A fire's tongues, one of [`FLAME_FRAMES`] moments.
    Flame(u8),
    /// A lighthouse's beam in the damp air, from the lamp (v = 0) out to where it is lost.
    Shaft,
    /// A room by candlelight, as it shows through a window's panes from the street.
    Evening(u8),
    /// A lighthouse's rendered wall, all the way round and from its gallery (v = 0) down:
    /// how its bands are painted, and what rain and spray have done to them.
    Tower(u8),
    /// The outside of a haycock: straw over straw, all the way round.
    Hay,
    /// A tuft of straws standing out of it, clear between them.
    Tuft(u8),
    /// A clump of ivy leaves, clear round them.
    Ivy(u8),
    /// A geranium of a window box: its leaves and three or four heads of flowers.
    Posy(u8),
    /// A plant of a cottage garden, foot to top, one of [`BLOOMS`]: lavender, hollyhock,
    /// marguerites, foxglove, a rose bush, catmint.
    Bloom(u8),
    /// A clump of a clipped hedge's leaves: box or hawthorn.
    Hedge(u8),
}

/// The plants of a cottage garden, and how wide and tall one stands, meters.
pub const BLOOMS: [[f32; 2]; 6] = [
    [0.56, 0.62],
    [0.62, 1.86],
    [0.58, 0.66],
    [0.54, 1.24],
    [0.84, 0.92],
    [0.62, 0.42],
];

/// A fire goes round in this many pictures.
pub const FLAME_FRAMES: u8 = 12;

/// So many different rooms are seen through the windows of an evening.
pub const EVENINGS: u8 = 8;

/// Heraldic colours: a field and its charge.
pub const ARMS: [[[f32; 3]; 2]; 6] = [
    [[0.34, 0.035, 0.03], [0.72, 0.45, 0.09]],
    [[0.035, 0.08, 0.2], [0.74, 0.7, 0.6]],
    [[0.05, 0.12, 0.055], [0.72, 0.45, 0.09]],
    [[0.62, 0.4, 0.07], [0.07, 0.05, 0.045]],
    [[0.09, 0.035, 0.12], [0.74, 0.7, 0.6]],
    [[0.7, 0.66, 0.56], [0.34, 0.035, 0.03]],
];

/// What blankets are woven of, a ground and its stripe: madder, woad, weld and wool as the
/// sheep wore it.
pub const WOVEN: [[[f32; 3]; 2]; 5] = [
    [[0.36, 0.06, 0.045], [0.62, 0.42, 0.2]],
    [[0.07, 0.13, 0.24], [0.62, 0.56, 0.44]],
    [[0.2, 0.17, 0.12], [0.5, 0.41, 0.29]],
    [[0.1, 0.17, 0.08], [0.55, 0.45, 0.2]],
    [[0.47, 0.28, 0.08], [0.2, 0.06, 0.05]],
];

/// The awnings of a market: faded dyes, each striped with undyed cloth.
pub const AWNINGS: [[f32; 3]; 6] = [
    [0.42, 0.075, 0.05],
    [0.08, 0.16, 0.27],
    [0.13, 0.22, 0.1],
    [0.55, 0.33, 0.08],
    [0.3, 0.1, 0.13],
    [0.1, 0.24, 0.25],
];

const CREAM: Vec3 = Vec3::new(0.6, 0.53, 0.4);
const GOLD: Vec3 = Vec3::new(0.62, 0.38, 0.09);

/// A field and its charge for number `k`.
pub fn arms(k: u8) -> [Vec3; 2] {
    ARMS[k as usize % ARMS.len()].map(Vec3::from_array)
}

/// The two wools of blanket `k`.
pub fn wool(k: u8) -> [Vec3; 2] {
    WOVEN[k as usize % WOVEN.len()].map(Vec3::from_array)
}

/// The dye of awning `k`.
pub fn awning(k: u8) -> Vec3 {
    Vec3::from_array(AWNINGS[k as usize % AWNINGS.len()])
}

fn hash(x: i32, y: i32, k: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x27d4_eb2f)
        ^ (y as u32).wrapping_mul(0x1656_67b1)
        ^ (k as u32).wrapping_mul(0x9e37_79b9);
    h = (h ^ (h >> 15)).wrapping_mul(0x85eb_ca6b);
    h = (h ^ (h >> 13)).wrapping_mul(0xc2b2_ae35);
    ((h ^ (h >> 16)) >> 8) as f32 / (1u32 << 24) as f32
}

/// Smooth noise 0 to 1; `wrap` (in cells) makes it repeat along y.
pub(crate) fn noise(p: Vec2, k: i32, wrap: i32) -> f32 {
    let (x, y) = (p.x.floor(), p.y.floor());
    let (fx, fy) = (p.x - x, p.y - y);
    let (fx, fy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let at = |i: i32, j: i32| {
        let row = y as i32 + j;
        hash(
            x as i32 + i,
            if wrap > 0 { row.rem_euclid(wrap) } else { row },
            k,
        )
    };
    let (a, b) = (
        at(0, 0) + (at(1, 0) - at(0, 0)) * fx,
        at(0, 1) + (at(1, 1) - at(0, 1)) * fx,
    );
    a + (b - a) * fy
}

/// Smooth from 0 at `a` to 1 at `b`.
fn ramp(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Whether the point (`x`, `y`, each -1 to 1) lies on charge `k`: a chevron, a tower, a
/// cross, a star, three pales, a crescent.
pub fn charge_at(k: u8, x: f32, y: f32) -> bool {
    match k % 6 {
        0 => (y - (0.35 - x.abs() * 0.9)).abs() < 0.2 && x.abs() < 0.86,
        1 => {
            // A tower with its battlements and its door.
            let body = x.abs() < 0.42 && (-0.75..0.35).contains(&y);
            let head = x.abs() < 0.56 && (0.35..0.55).contains(&y);
            let teeth =
                x.abs() < 0.56 && (0.55..0.78).contains(&y) && ((x + 0.56) / 0.224) as i32 % 2 == 0;
            let door = x.abs() < 0.14 && (-0.75..-0.3).contains(&y);
            (body || head || teeth) && !door
        }
        2 => (x.abs() < 0.17 || (y - 0.18).abs() < 0.13) && x.abs() < 0.72 && y.abs() < 0.86,
        3 => {
            let (r, a) = ((x * x + y * y).sqrt(), x.atan2(y));
            let point = (a * 8.0 / TAU).rem_euclid(1.0);
            r < 0.32 + 0.44 * (1.0 - (point - 0.5).abs() * 2.0)
        }
        4 => (x.abs() < 0.1 || (x.abs() - 0.42).abs() < 0.1) && y.abs() < 0.86,
        _ => {
            let near = |cx: f32, cy: f32| ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
            near(0.0, 0.0) < 0.66 && near(0.0, 0.26) > 0.52
        }
    }
}

/// How much of a heater shield's half width there is at `v` (0 at the top): straight sides,
/// then an arc to the point.
pub fn heater(v: f32) -> f32 {
    if v < 0.4 {
        1.0
    } else {
        (1.0 - ((v - 0.4) / 0.6).powi(2)).max(0.0).sqrt()
    }
}

impl Art {
    /// The picture's size: pixels across and down, and the metres of cloth it is drawn for.
    fn size(self) -> (u32, u32, Vec2) {
        match self {
            Art::Blanket(_) => (512, 448, Vec2::new(1.47, 1.3)),
            Art::Rug(_) => (768, 512, Vec2::new(2.4, 1.6)),
            Art::Banner(_) => (384, 768, Vec2::new(1.1, 2.2)),
            Art::Shield(_) => (256, 320, Vec2::new(0.5, 0.62)),
            Art::Hanging(_) => (192, 384, Vec2::new(0.44, 0.86)),
            Art::Carpet(_) => (256, 640, Vec2::new(0.9, 2.3)),
            Art::Runner(_) => (128, 256, Vec2::new(0.26, 0.52)),
            Art::AltarCloth(_) => (256, 640, Vec2::new(0.56, 1.45)),
            Art::Page { .. } => (192, 256, Vec2::new(0.19, 0.25)),
            Art::Awning(_) => (640, 384, Vec2::new(2.78, 1.7)),
            Art::Tent => (608, 608, Vec2::new(3.3, 3.3)),
            Art::Skirt(_) => (640, 224, Vec2::new(2.58, 0.8)),
            Art::Flame(_) => (96, 160, Vec2::new(0.6, 1.0)),
            Art::Shaft => (64, 256, Vec2::new(4.0, 90.0)),
            Art::Evening(_) => (128, 160, Vec2::new(1.0, 1.25)),
            Art::Tower(_) => (512, 768, Vec2::new(14.0, 15.0)),
            Art::Hay => (1024, 344, Vec2::new(4.8, 1.6)),
            Art::Tuft(_) => (192, 160, Vec2::new(0.6, 0.5)),
            Art::Ivy(_) => (256, 256, Vec2::new(0.5, 0.5)),
            Art::Posy(_) => (256, 224, Vec2::new(0.4, 0.35)),
            Art::Bloom(k) => {
                let [w, h] = BLOOMS[k as usize % BLOOMS.len()];
                (256, (256.0 * h / w) as u32 / 8 * 8, Vec2::new(w, h))
            }
            Art::Hedge(_) => (256, 256, Vec2::new(0.44, 0.44)),
        }
    }

    /// Its colour (linear) and cover at (`u`, `v`), v from the top (or a cloth's far end) down.
    fn at(self, u: f32, v: f32, m: Vec2) -> Vec4 {
        let (x, y) = (u * m.x, v * m.y);
        let c = match self {
            Art::Blanket(k) => blanket(k, x, y),
            Art::Rug(k) => rug(k, x, y, m),
            Art::Banner(k) => banner(k, u, v, m),
            Art::Shield(k) => shield(k, u, v, m),
            Art::Hanging(k) => {
                let [field, charge] = arms(k);
                let edge = x.min(m.x - x).min(y).min(m.y - y);
                let (cx, cy) = ((u - 0.5) * 2.5, (0.42 - v) * 4.9);
                let on = cx.abs() < 1.0 && cy.abs() < 1.0 && charge_at(k, cx, cy);
                let line = (0.014..0.024).contains(&edge);
                (if line || on {
                    charge
                } else {
                    damask(field, x, y, 0.11)
                }) * linen(x, y, 0.05)
            }
            Art::Carpet(k) => {
                let [field, charge] = arms(k);
                let e = x.min(m.x - x);
                let band = (0.045..0.08).contains(&e) || (0.108..0.12).contains(&e);
                let end = m.y - y < 0.05;
                // Trodden pale down its middle.
                let trod = 1.0
                    + 0.35
                        * ramp(0.3, 0.0, (x - m.x * 0.5).abs())
                        * noise(Vec2::new(x * 9.0, y * 5.0), 4, 0);
                let c = if band || end {
                    charge
                } else {
                    damask(field, x, y, 0.16)
                };
                c * trod * linen(x, y, 0.09)
            }
            Art::Runner(k) => {
                let dye = arms(k)[0];
                let e = x.min(m.x - x);
                let band = (0.8..0.86).contains(&v) || (0.89..0.92).contains(&v) || e < 0.012;
                let tooth = (0.7..0.77).contains(&v)
                    && ((x / 0.024).fract() - 0.5).abs() * 2.0 < 1.0 - (v - 0.7) / 0.07;
                (if band || tooth {
                    dye * 1.3
                } else {
                    CREAM * 1.15
                }) * linen(x, y, 0.05)
            }
            Art::AltarCloth(k) => {
                let ground = awning(k) * 0.72;
                let e = x.min(m.x - x);
                let from_end = m.y - y;
                let line = (0.03..0.05).contains(&e)
                    || (0.058..0.063).contains(&e)
                    || (0.07..0.1).contains(&from_end)
                    || (0.115..0.121).contains(&from_end);
                // A star of eight points in a ring, where it hangs down the front.
                let (cx, cy) = (x - m.x * 0.5, y - 1.1);
                let (r, a) = (cx.hypot(cy), cx.atan2(cy));
                let point = (a * 8.0 / TAU).rem_euclid(1.0);
                let star = r < 0.03 + 0.068 * (1.0 - (point - 0.5).abs() * 2.0).powi(2);
                let halo = (0.118..0.126).contains(&r);
                let gold = line || star || halo;
                (if gold {
                    GOLD * 1.1
                } else {
                    damask(ground, x, y, 0.13)
                }) * linen(x, y, 0.05)
            }
            Art::Page { left } => page(left, x, y, m),
            Art::Awning(k) => canvas(k, u, v, m),
            Art::Tent => tent(x - m.x * 0.5, y - m.y * 0.5, m.x * 0.5),
            Art::Skirt(k) => {
                let band = (0.84..0.92).contains(&v);
                let c = if band { awning(k) } else { CREAM * 0.9 };
                // Mud from the street up its foot, hands on its upper edge.
                let mud = ramp(
                    0.7,
                    1.0,
                    v + 0.16 * noise(Vec2::new(x * 11.0, y * 6.0), 9, 0) - 0.08,
                );
                let worn = c.lerp(Vec3::new(0.2, 0.145, 0.09), mud * 0.6);
                worn * linen(x, y, 0.12) * stain(x, y, 21)
            }
            Art::Flame(f) => return flame(u, v, f),
            Art::Shaft => return shaft(u, v),
            Art::Evening(k) => evening(u, v, m, k),
            Art::Tower(k) => tower(u, v, y, k),
            Art::Hay => haycock(x, y, m),
            Art::Tuft(k) => return tuft(x, y, m, k),
            Art::Ivy(k) => return ivy(x, y, m, k),
            Art::Posy(k) => return posy(x, y, m, k),
            Art::Bloom(k) => return bloom(x, y, m, k),
            Art::Hedge(k) => return hedge(x, y, m, k),
        };
        c.extend(1.0)
    }

    /// Paint it.
    pub fn paint(self) -> Image {
        let (w, h, m) = self.size();
        let mut data = Vec::with_capacity((w * h * 4) as usize);
        for j in 0..h {
            for i in 0..w {
                let (u, v) = ((i as f32 + 0.5) / w as f32, (j as f32 + 0.5) / h as f32);
                let c = self.at(u, v, m);
                for x in [c.x, c.y, c.z] {
                    data.push(to_srgb(x));
                }
                data.push((c.w.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            }
        }
        Image::new(w, h, data, true)
    }
}

fn to_srgb(x: f32) -> u8 {
    let x = x.clamp(0.0, 1.0);
    let y = if x <= 0.003_130_8 {
        x * 12.92
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    };
    (y * 255.0 + 0.5) as u8
}

/// Dry grass from fresh to weathered.
fn straw(k: f32) -> Vec3 {
    Vec3::new(0.52, 0.4, 0.17).lerp(Vec3::new(0.36, 0.31, 0.19), k)
}

/// How far across a straw from `a` to `b` the point is, 1 at its edge.
fn across(p: Vec2, a: Vec2, b: Vec2, thick: f32) -> f32 {
    let d = b - a;
    let t = ((p - a).dot(d) / d.length_squared()).clamp(0.0, 1.0);
    p.distance(a + d * t) / (thick * 0.5)
}

/// Straws lying every way but mostly down, in five layers with the dark between them; it
/// meets itself round the heap.
fn haycock(x: f32, y: f32, m: Vec2) -> Vec3 {
    const CELL: f32 = 0.05;
    let round = (m.x / CELL).round() as i32;
    let p = Vec2::new(x, y);
    let (i, j) = ((x / CELL).floor() as i32, (y / CELL).floor() as i32);
    for layer in 0..5 {
        let mut best = f32::MAX;
        let mut tone = 0.0;
        for (di, dj) in (-2..=2).flat_map(|di| (-2..=2).map(move |dj| (di, dj))) {
            let (ci, cj) = ((i + di).rem_euclid(round), j + dj);
            let h = |k: i32| hash(ci, cj, layer * 16 + k);
            let mid = Vec2::new((i + di) as f32 + h(0), cj as f32 + h(1)) * CELL;
            let turn = (h(2) - 0.5) * 2.6 * (0.4 + h(3));
            let half = Vec2::new(turn.sin(), turn.cos()) * (0.03 + 0.045 * h(4));
            let far = across(p, mid - half, mid + half, 0.0055 + 0.003 * h(5));
            if far < best {
                (best, tone) = (far, h(6));
            }
        }
        if best < 1.0 {
            let deep = 1.0 - 0.17 * layer as f32;
            return straw(tone) * (0.6 + 0.95 * tone) * deep * (1.12 - 0.45 * best * best);
        }
    }
    Vec3::new(0.09, 0.065, 0.03)
}

/// Straws fanning out from the foot of the picture.
fn tuft(x: f32, y: f32, m: Vec2, k: u8) -> Vec4 {
    let p = Vec2::new(x, y);
    for n in 0..30 {
        let h = |i: i32| hash(n, i, 90 + i32::from(k));
        let foot = Vec2::new(m.x * (0.5 + 0.55 * (h(0) - 0.5)), m.y);
        let turn = (h(1) - 0.5) * 1.9;
        let tip = foot + Vec2::new(turn.sin(), -turn.cos()) * m.y * (0.35 + 0.6 * h(2));
        let bend = (foot + tip) * 0.5 + Vec2::new(h(3) - 0.5, 0.0) * 0.07;
        let thick = 0.0085;
        let far = across(p, foot, bend, thick).min(across(p, bend, tip, thick));
        if far < 1.0 {
            let tone = h(4);
            return (straw(tone) * (0.75 + 0.7 * tone) * (1.1 - 0.4 * far * far)).extend(1.0);
        }
    }
    // (Straw-coloured where it is clear, so that no dark edge shows from afar.)
    straw(0.5).extend(0.0)
}

/// Ivy: leaves with five points lapped like scales, the ones on top lighter, stems between.
fn ivy(x: f32, y: f32, m: Vec2, k: u8) -> Vec4 {
    const DEEP: Vec3 = Vec3::new(0.021, 0.052, 0.014);
    const FRESH: Vec3 = Vec3::new(0.085, 0.15, 0.03);
    let p = Vec2::new(x, y);
    // From the top one down.
    for n in 0..46 {
        let h = |i: i32| hash(n, i, 131 + i32::from(k));
        let (a, r) = (h(0) * TAU, h(1).sqrt() * 0.4);
        let mid = m * 0.5 + Vec2::from_angle(a) * r * m.x;
        // They hang, each a little its own way.
        let turn = (h(2) - 0.5) * 1.5 + (mid.x / m.x - 0.5) * 1.1;
        let size = m.x * (0.075 + 0.055 * h(3));
        let d = p - mid;
        let (s, c) = turn.sin_cos();
        let q = Vec2::new(d.x * c + d.y * s, d.y * c - d.x * s) / size;
        // (q.y runs down to the leaf's tip.)
        let angle = q.x.atan2(q.y);
        let points = (angle * 2.5).cos().abs().powf(1.5);
        let reach = 0.5 + 0.5 * points - 0.16 * ramp(2.2, 3.1, angle.abs());
        let far = q.length() / reach;
        if far < 1.0 {
            let tone = h(4);
            let rib = q.x.abs() < 0.035 && q.y > -0.4;
            let vein = ((angle * 2.5).sin().abs() < 0.07) && far < 0.85;
            // The deeper in the clump, the darker.
            let deep = 1.0 - 0.6 * n as f32 / 46.0;
            let mut col = DEEP.lerp(FRESH, 0.15 + 0.75 * tone * tone) * deep;
            col *= 0.82 + 0.3 * q.y + 0.12 * q.x;
            if rib || vein {
                col *= 1.45;
            }
            if h(5) > 0.93 {
                col = col.lerp(Vec3::new(0.16, 0.05, 0.02), 0.45);
            }
            return (col * ramp(1.02, 0.86, far).mul_add(0.35, 0.65)).extend(1.0);
        }
    }
    DEEP.extend(0.0)
}

/// A geranium: round scalloped leaves with a darker ring in them, and over them flowers in
/// heads on thin stems: red, gold, violet or white by `k`.
fn posy(x: f32, y: f32, m: Vec2, k: u8) -> Vec4 {
    const LEAF: Vec3 = Vec3::new(0.055, 0.12, 0.025);
    let p = Vec2::new(x, y);
    let petal = [
        Vec3::new(0.62, 0.028, 0.02),
        Vec3::new(0.78, 0.36, 0.03),
        Vec3::new(0.3, 0.09, 0.42),
        Vec3::new(0.72, 0.68, 0.62),
    ][k as usize % 4];
    let h = |n: i32, i: i32| hash(n, i, 171 + i32::from(k));
    // The heads, a dozen florets each, the front ones over the ones behind.
    let heads = 5;
    let head = |n: i32| {
        let across = (n as f32 + 0.5 + 0.6 * (h(n, 0) - 0.5)) / heads as f32;
        Vec2::new(m.x * (0.1 + 0.8 * across), m.y * (0.13 + 0.24 * h(n, 1)))
    };
    for n in 0..heads {
        let mid = head(n);
        if (p - mid).length() > 0.05 {
            continue;
        }
        for i in 0..15 {
            let g = |j: i32| h(n * 40 + i + 50, j);
            let off = Vec2::from_angle(g(0) * TAU) * (g(1).sqrt() * 0.031);
            let d = p - mid - off * Vec2::new(1.0, 0.75);
            let r = 0.0115 * (0.8 + 0.4 * g(2));
            let lobe = 0.72 + 0.28 * (d.x.atan2(d.y) * 2.5 + g(3) * TAU).cos().abs();
            let far = d.length() / (r * lobe);
            if far < 1.0 {
                let shade = 0.6 + 0.55 * g(4) - 0.25 * (off.y / 0.031);
                let eye = if far < 0.2 { 0.55 } else { 1.0 };
                return (petal * shade * eye).extend(1.0);
            }
        }
    }
    // Its leaves, from the top one down.
    for n in 0..34 {
        let g = |j: i32| h(n + 700, j);
        let mid = Vec2::new(
            m.x * (0.1 + 0.8 * g(0)),
            m.y * (0.42 + 0.46 * (1.0 - g(1) * g(1))),
        );
        let d = (p - mid) * Vec2::new(1.0, 1.25);
        let r = 0.027 + 0.017 * g(2);
        let a = d.x.atan2(d.y) + g(3) * 2.0;
        let edge = 1.0 - 0.09 * (a * 4.5).sin().abs();
        // (The slit where the stem comes in.)
        let far = d.length() / (r * edge * (1.0 - 0.45 * ramp(0.35, 0.0, a.abs())));
        if far < 1.0 {
            let ring = ramp(0.45, 0.58, far) * ramp(0.8, 0.66, far);
            let rib = ((a * 3.5).sin().abs() < 0.09) as u8 as f32;
            let deep = 1.0 - 0.62 * n as f32 / 34.0;
            let c = LEAF * (0.75 + 0.75 * g(4)) * deep * (1.0 - 0.42 * ring + 0.3 * rib);
            return c.extend(1.0);
        }
    }
    // The stems.
    for n in 0..heads {
        let top = head(n);
        let foot = Vec2::new(m.x * 0.5 + (top.x - m.x * 0.5) * 0.7, m.y * 0.7);
        if across(p, top, foot, 0.0028) < 1.0 {
            return (LEAF * 0.9).extend(1.0);
        }
    }
    let clear = if y < m.y * 0.36 { petal } else { LEAF };
    (clear * 0.7).extend(0.0)
}

/// A narrow leaf from `a` to `b`, widest `wide` below its middle: how far across it `p` is
/// (under 1: on it), signed, and how far along.
fn blade(p: Vec2, a: Vec2, b: Vec2, wide: f32) -> Option<(f32, f32)> {
    let d = b - a;
    let t = (p - a).dot(d) / d.length_squared();
    if !(0.0..1.0).contains(&t) {
        return None;
    }
    let off = (p - a).perp_dot(d) / d.length();
    let w = wide * 0.5 * (4.0 * t * (1.0 - t)).powf(0.7) * (1.2 - 0.4 * t);
    let s = off / w.max(1e-5);
    (s.abs() < 1.0).then_some((s, t))
}

/// A round leaf, lobed `lobes` times, with its ribs drawn: its colour where `p` is on it.
fn round_leaf(p: Vec2, mid: Vec2, r: f32, turn: f32, lobes: f32, col: Vec3) -> Option<Vec3> {
    let d = p - mid;
    let a = d.x.atan2(d.y) + turn;
    let edge = 0.84 + 0.16 * (a * lobes * 0.5).cos().abs();
    let far = d.length() / (r * edge);
    if far > 1.0 {
        return None;
    }
    let rib = f32::from((a * lobes * 0.5).sin().abs() < 0.08 && far < 0.85);
    Some(col * (1.12 - 0.35 * far + 0.35 * rib))
}

/// A plant of a cottage garden, foot at the bottom of its card.
fn bloom(x: f32, y: f32, m: Vec2, k: u8) -> Vec4 {
    const GREEN: Vec3 = Vec3::new(0.06, 0.125, 0.028);
    let k = k % BLOOMS.len() as u8;
    let p = Vec2::new(x, y);
    let h = |n: i32, i: i32| hash(n, i, 401 + i32::from(k));
    let at = |u: f32, v: f32| Vec2::new(m.x * u, m.y * v);
    match k {
        // Lavender and catmint: thin stems fanned out of a grey cushion, flowers up their tops.
        0 | 5 => {
            let (petal, leaf, n) = if k == 0 {
                (Vec3::new(0.2, 0.12, 0.42), Vec3::new(0.12, 0.16, 0.085), 30)
            } else {
                (Vec3::new(0.24, 0.2, 0.52), Vec3::new(0.09, 0.14, 0.06), 34)
            };
            for i in 0..n {
                let u = (i as f32 + 0.5) / n as f32;
                let arch = 1.0 - (u * 2.0 - 1.0).powi(2);
                let top = at(
                    0.04 + 0.92 * u,
                    0.4 - 0.36 * arch + 0.16 * h(i, 0) * (1.2 - arch),
                );
                let foot = at(0.3 + 0.4 * u, 1.0);
                let long = m.y * (0.16 + 0.1 * h(i, 1));
                let down = (foot - top).normalize();
                let along = (p - top).dot(down);
                if (0.0..long).contains(&along) {
                    let off = (p - top).perp_dot(down).abs();
                    let whorl = 0.65 + 0.35 * (along * 420.0 + h(i, 2) * TAU).sin();
                    if off < 0.0085 * whorl * (0.5 + 1.2 * (along / long).min(0.5)) {
                        let c = petal * (0.65 + 0.7 * h(i, 3)) * (0.75 + 0.4 * whorl);
                        return c.extend(1.0);
                    }
                }
                if across(p, top, foot, 0.0034) < 1.0 {
                    return (leaf * (0.7 + 0.4 * h(i, 4))).extend(1.0);
                }
            }
            for i in 0..70 {
                let g = |j: i32| h(i + 200, j);
                let u = g(0);
                let arch = 1.0 - (u * 2.0 - 1.0).powi(2);
                let tip = at(0.06 + 0.88 * u, 0.86 - 0.34 * arch * g(1));
                let foot = at(0.25 + 0.5 * u, 1.02);
                let near = tip.lerp(foot, 0.45);
                if let Some((s, t)) = blade(p, near, tip, 0.014) {
                    let deep = 1.0 - 0.5 * i as f32 / 70.0;
                    let c = leaf * (0.75 + 0.7 * g(2)) * deep * (0.9 + 0.2 * s + 0.2 * t);
                    return c.extend(1.0);
                }
            }
            (petal.lerp(leaf, ramp(0.35, 0.6, y / m.y)) * 0.8).extend(0.0)
        }
        // Hollyhocks and foxgloves: spires set with flowers, buds at their tips.
        1 | 3 => {
            let holly = k == 1;
            let spires = if holly { 3 } else { 4 };
            let petal = if holly {
                Vec3::new(0.62, 0.16, 0.24)
            } else {
                Vec3::new(0.46, 0.12, 0.36)
            };
            for i in 0..spires {
                let u = (i as f32 + 0.5 + 0.5 * (h(i, 0) - 0.5)) / spires as f32;
                let top = at(0.12 + 0.76 * u, 0.02 + 0.2 * h(i, 1));
                let foot = at(0.35 + 0.3 * u, 1.0);
                let down = (foot - top).normalize();
                let side = down.perp();
                let long = (foot - top).length() * if holly { 0.68 } else { 0.58 };
                // (Each spire its own shade: they seed themselves.)
                let tone = petal.lerp(Vec3::new(0.72, 0.56, 0.5), h(i, 2) * 0.55);
                let step = if holly { 0.066 } else { 0.034 };
                let n = (long / step) as i32;
                // From the lowest up: a flower lies over the one above it.
                for j in (0..n).rev() {
                    let t = j as f32 / n as f32;
                    let g = |q: i32| h(i * 97 + j + 300, q);
                    let s = if j % 2 == 0 { 1.0 } else { -1.0 };
                    if holly {
                        let r = 0.012 + 0.043 * ramp(0.0, 0.45, t);
                        let c = top + down * (t * long) + side * (s * r * 0.5 * (0.6 + g(0)));
                        let d = p - c;
                        let a = d.x.atan2(d.y) + g(1) * TAU;
                        let far = d.length() / (r * (0.9 + 0.1 * (a * 2.5).cos().abs()));
                        if far < 1.0 {
                            if t < 0.14 {
                                return (GREEN * 1.5).extend(1.0);
                            }
                            let eye = ramp(0.42, 0.16, far);
                            let vein = 0.93 + 0.07 * (a * 20.0).cos();
                            let mut c = tone * (0.72 + 0.4 * far) * vein;
                            c = c.lerp(tone * 0.25, eye);
                            if far < 0.13 {
                                c = Vec3::new(0.8, 0.7, 0.3);
                            }
                            return c.extend(1.0);
                        }
                    } else {
                        let r = 0.006 + 0.0115 * ramp(0.0, 0.4, t);
                        let c = top + down * (t * long) + side * (s * r * 0.9);
                        // A bell that hangs, its lip wider than its crown.
                        let d = p - c - Vec2::new(0.0, r * 1.2);
                        let v = (d.y / (r * 1.9)).clamp(-1.0, 1.0);
                        let wide = r * (0.72 + 0.32 * v);
                        if d.y.abs() < r * 1.9 && d.x.abs() < wide * (1.0 - v.powi(6)).sqrt() {
                            if t < 0.12 {
                                return (GREEN * 1.6).extend(1.0);
                            }
                            let mouth = v > 0.66 && d.x.abs() < wide * 0.6;
                            let round = 1.08 - 0.45 * (d.x / wide).abs();
                            let c = tone * round * if mouth { 0.42 } else { 1.0 };
                            return c.extend(1.0);
                        }
                    }
                }
                if across(p, top, foot, if holly { 0.014 } else { 0.009 }) < 1.0 {
                    return (GREEN * 1.15).extend(1.0);
                }
            }
            for i in 0..if holly { 26 } else { 22 } {
                let g = |j: i32| h(i + 700, j);
                let deep = 1.0 - 0.5 * i as f32 / 26.0;
                let c = GREEN * (0.75 + 0.7 * g(3)) * deep;
                if holly {
                    let mid = at(0.12 + 0.76 * g(0), 0.98 - 0.4 * g(1) * g(1));
                    let r = 0.05 + 0.034 * g(2);
                    if let Some(c) = round_leaf(p, mid, r, g(4) * TAU, 5.0, c) {
                        return c.extend(1.0);
                    }
                } else {
                    let lean = g(0) * 2.0 - 1.0;
                    let foot = at(0.5 + 0.1 * lean, 1.0);
                    let tip = foot + Vec2::new(lean * 0.24, -0.12 - 0.17 * (1.0 - lean.abs()));
                    if let Some((s, _)) = blade(p, foot, tip, 0.075) {
                        let rib = if s.abs() < 0.06 { 1.4 } else { 1.0 };
                        return (c * rib * (1.0 + 0.2 * s)).extend(1.0);
                    }
                }
            }
            let clear = if y < m.y * 0.6 { petal } else { GREEN };
            (clear * 0.7).extend(0.0)
        }
        // Marguerites: white stars with gold eyes over feathery green.
        2 => {
            for i in 0..19 {
                let g = |j: i32| h(i, j);
                let (u, v) = (g(0), g(1));
                let arch = 1.0 - (u * 2.0 - 1.0).powi(2);
                let mid = at(0.08 + 0.84 * u, 0.06 + 0.5 * v + 0.16 * (1.0 - arch));
                let d = (p - mid) * Vec2::new(1.0, 1.0 + 0.5 * g(2));
                let a = d.x.atan2(d.y) + g(3) * TAU;
                let r = 0.027 + 0.007 * g(4);
                let far = d.length() / (r * (0.74 + 0.26 * (a * 6.5).cos().abs().sqrt()));
                if far < 1.0 {
                    let light = 0.85 + 0.2 * g(5);
                    let c = if d.length() < r * 0.33 {
                        Vec3::new(0.75, 0.47, 0.03) * (1.1 - 0.5 * d.length() / (r * 0.33))
                    } else {
                        Vec3::new(0.78, 0.77, 0.72) * (0.78 + 0.22 * far) * light
                    };
                    return c.extend(1.0);
                }
            }
            // (Each on its own thin stem out of the green.)
            for i in 0..19 {
                let u = h(i, 0);
                let arch = 1.0 - (u * 2.0 - 1.0).powi(2);
                let head = at(0.08 + 0.84 * u, 0.06 + 0.5 * h(i, 1) + 0.16 * (1.0 - arch));
                if across(p, head, at(0.3 + 0.4 * u, 1.0), 0.0045) < 1.0 {
                    return (GREEN * (0.9 + 0.5 * h(i, 6))).extend(1.0);
                }
            }
            leaves(p, m, 0.34, 300, 0.055, GREEN, &h)
        }
        // A rose bush.
        _ => {
            let petal = Vec3::new(0.58, 0.05, 0.06);
            for i in 0..17 {
                let g = |j: i32| h(i, j);
                let (u, v) = (g(0), g(1));
                let arch = 1.0 - (u * 2.0 - 1.0).powi(2);
                let mid = at(0.1 + 0.8 * u, 0.1 + 0.56 * v + 0.14 * (1.0 - arch));
                let d = p - mid;
                let r = 0.03 + 0.013 * g(2);
                let a = d.x.atan2(d.y) + g(3) * TAU;
                let far = d.length() / (r * (0.88 + 0.12 * (a * 2.5).cos().abs()));
                if far < 1.0 {
                    // Petals wound round each other, darker where one goes under the next.
                    let wound = (a / TAU * 5.0 + far * 3.2).rem_euclid(1.0);
                    let c = petal * (0.45 + 0.6 * wound) * (0.72 + 0.5 * far) * (0.8 + 0.5 * g(4));
                    return c.extend(1.0);
                }
            }
            leaves(p, m, 0.1, 520, 0.056, GREEN * 0.8, &h)
        }
    }
}

/// The leaves of a bush that fills its card from `top` (a share of its height) down: `n` of
/// them, `long` each, the front ones light and the ones behind dark.
fn leaves(
    p: Vec2,
    m: Vec2,
    top: f32,
    n: i32,
    long: f32,
    col: Vec3,
    h: &dyn Fn(i32, i32) -> f32,
) -> Vec4 {
    for i in 0..n {
        let g = |j: i32| h(i + 900, j);
        let u = g(0) * 2.0 - 1.0;
        let rim = top + (1.0 - top) * 0.55 * u.abs().powi(3);
        let mid = Vec2::new(m.x * (0.5 + 0.46 * u), m.y * (rim + (1.0 - rim) * g(1)));
        let way = Vec2::from_angle(-1.57 + u * 1.1 + (g(2) - 0.5) * 2.2);
        let half = way * (long * (0.35 + 0.3 * g(3)));
        if let Some((s, _)) = blade(p, mid - half, mid + half, long * 0.42) {
            let deep = 1.0 - 0.62 * i as f32 / n as f32;
            let rib = if s.abs() < 0.09 { 1.35 } else { 1.0 };
            let c = col * (0.7 + 0.85 * g(4)) * deep * rib * (1.0 + 0.22 * s);
            return c.extend(1.0);
        }
    }
    (col * 0.7).extend(0.0)
}

/// A clump of a clipped hedge: small leaves every way, close together, sparser at its rim.
fn hedge(x: f32, y: f32, m: Vec2, k: u8) -> Vec4 {
    const BOX: Vec3 = Vec3::new(0.05, 0.105, 0.022);
    const THORN: Vec3 = Vec3::new(0.07, 0.125, 0.03);
    let p = Vec2::new(x, y);
    let col = if k.is_multiple_of(2) { BOX } else { THORN };
    let (n, long) = if k.is_multiple_of(2) {
        (330, 0.03)
    } else {
        (230, 0.04)
    };
    for i in 0..n {
        let h = |j: i32| hash(i, j, 531 + i32::from(k));
        let mid = m * 0.5 + Vec2::from_angle(h(0) * TAU) * (h(1).sqrt() * 0.46 * m.x);
        if p.distance_squared(mid) > long * long {
            continue;
        }
        let way = Vec2::from_angle(h(2) * TAU) * (long * (0.35 + 0.2 * h(3)));
        if let Some((s, _)) = blade(p, mid - way, mid + way, long * 0.55) {
            let deep = 1.0 - 0.6 * i as f32 / n as f32;
            // (Fresh tips at the front, where it was clipped last.)
            let fresh = if h(4) > 0.8 { 1.5 } else { 1.0 };
            let c = col * (0.7 + 0.7 * h(5)) * fresh * deep * (1.0 + 0.25 * s);
            return c.extend(1.0);
        }
    }
    (col * 0.6).extend(0.0)
}

/// The threads of a weave as a brightness: each warp and weft thread a little lighter or
/// darker than the next, thick and thin along its length.
fn linen(x: f32, y: f32, much: f32) -> f32 {
    let (i, j) = ((x / 0.0032) as i32, (y / 0.0032) as i32);
    let warp = hash(i, (y / 0.11) as i32, 1) - 0.5;
    let weft = hash((x / 0.11) as i32, j, 2) - 0.5;
    1.0 + much * 1.6 * (warp + weft)
}

/// Large soft marks: where cloth has been wet, faded or handled.
fn stain(x: f32, y: f32, k: i32) -> f32 {
    let a = noise(Vec2::new(x * 3.1, y * 3.1), k, 0);
    let b = noise(Vec2::new(x * 9.0, y * 9.0), k + 1, 0);
    1.0 - 0.22 * ramp(0.55, 0.85, a) - 0.12 * ramp(0.6, 0.9, b)
}

/// A ground with small sprigs in it, half a shade lighter.
fn damask(c: Vec3, x: f32, y: f32, step: f32) -> Vec3 {
    let row = (y / step).floor();
    let sx = x / step + 0.5 * (row as i32).rem_euclid(2) as f32;
    let (fx, fy) = (sx - sx.floor() - 0.5, y / step - row - 0.5);
    let r = fx.hypot(fy);
    let a = fx.atan2(fy);
    if r < 0.1 + 0.15 * (a * 2.0).cos().abs() {
        c * 1.45
    } else {
        c
    }
}

fn blanket(k: u8, x: f32, y: f32) -> Vec3 {
    let [ground, stripe] = wool(k);
    let band = |s: f32| {
        let s = s.rem_euclid(0.36);
        (0.03..0.085).contains(&s) || (0.115..0.13).contains(&s) || (0.265..0.275).contains(&s)
    };
    let c = match (band(x + 0.06), band(y + 0.11)) {
        (true, true) => stripe,
        (true, false) => ground.lerp(stripe, twill(x, y, 0.55)),
        (false, true) => ground.lerp(stripe, twill(y, x, 0.5)),
        _ => ground,
    };
    let felt = 0.9 + 0.2 * noise(Vec2::new(x * 60.0, y * 60.0), 3, 0);
    c * linen(x, y, 0.14) * felt * stain(x, y, 5)
}

/// Where a stripe crosses the ground its thread shows on every other diagonal.
fn twill(x: f32, y: f32, much: f32) -> f32 {
    if (((x + y) / 0.0058) as i32) % 2 == 0 {
        much + 0.35
    } else {
        much - 0.35
    }
}

fn rug(k: u8, x: f32, y: f32, m: Vec2) -> Vec3 {
    let [field, charge] = arms(k);
    // (It is knotted: every edge follows the knots.)
    let knot = 0.0066;
    let (x, y) = (
        ((x / knot).floor() + 0.5) * knot,
        ((y / knot).floor() + 0.5) * knot,
    );
    let edge = x.min(m.x - x).min(y).min(m.y - y);
    let dark = field * 0.32;
    let lozenge = |cx: f32, cy: f32| {
        let (fx, fy) = (cx - cx.round(), cy - cy.round());
        fx.abs() + fy.abs()
    };
    let c = if edge < 0.035 {
        dark
    } else if edge < 0.05 {
        charge
    } else if edge < 0.19 {
        // The border: diamonds with a heart, on the darker ground.
        let r = lozenge(x / 0.14, y / 0.14 + 0.5);
        if r < 0.13 {
            dark
        } else if r < 0.3 {
            charge
        } else if (0.38..0.44).contains(&r) {
            charge * 0.7
        } else {
            field * 0.55
        }
    } else if edge < 0.205 {
        charge
    } else if edge < 0.222 {
        dark
    } else {
        // The field: lozenges one inside the other, stepped at their sides.
        let r = lozenge((x - m.x * 0.5) / 0.44, (y - m.y * 0.5) / 0.44);
        let step = 0.02 * (((x / 0.0264) as i32 + (y / 0.0264) as i32) % 2) as f32;
        let r = r + step;
        if r < 0.075 {
            charge
        } else if r < 0.16 {
            dark
        } else if r < 0.2 {
            charge * 0.85
        } else if (0.36..0.41).contains(&r) {
            charge * 0.8
        } else if r > 0.45 {
            dark * 1.5
        } else {
            field
        }
    };
    // Each knot its own wool; paths trodden pale across it; dust in its lap.
    let tuft = 0.86 + 0.28 * hash((x / knot) as i32, (y / knot) as i32, 7);
    let abrash = 0.9 + 0.2 * noise(Vec2::new(0.5, y * 7.0), 8, 0);
    let path = ramp(0.34, 0.75, noise(Vec2::new(x * 1.9, y * 2.3), 6, 0));
    (c * tuft * abrash).lerp(Vec3::new(0.32, 0.26, 0.18), 0.2 * path)
}

fn banner(k: u8, u: f32, v: f32, m: Vec2) -> Vec3 {
    let [field, charge] = arms(k);
    let mid = (u - 0.5).abs() * 2.0;
    let notch = 1.0 - 0.13 * (1.0 - mid);
    let y = v * notch * m.y;
    let foot = (notch - v * notch) * m.y;
    let side = (0.5 - (u - 0.5).abs()) * m.x;
    let edge = side.min(foot).min(y);
    let s = m.x * 0.36;
    let (cx, cy) = (((u - 0.5) * m.x) / s, (m.y * 0.36 - y) / s);
    let on = |g: f32| {
        let (cx, cy) = (cx * g, cy * g);
        cx.abs() < 1.0 && cy.abs() < 1.0 && charge_at(k, cx, cy)
    };
    let bars = (1.45..1.51).contains(&y) || (1.55..1.58).contains(&y);
    let (x, yy) = (u * m.x, v * m.y);
    let c = if edge < 0.03 || (0.042..0.048).contains(&edge) || bars {
        charge * 1.05
    } else if on(1.0) {
        // Applied cloth: a line of stitches runs just inside its edge.
        if on(1.07) { charge } else { charge * 0.62 }
    } else if on(0.95) {
        field * 0.55
    } else {
        damask(field, x, yy, 0.12)
    };
    // The sun and the smoke of the hall: paler at the top, dark toward its foot.
    let smoke = 1.08 - 0.2 * (y / m.y);
    c * smoke * linen(x, yy, 0.06) * stain(x, yy, 31)
}

fn shield(k: u8, u: f32, v: f32, m: Vec2) -> Vec3 {
    let [field, charge] = arms(k);
    let s = u * 2.0 - 1.0;
    let half = heater(v);
    let (x, y) = (s * half * m.x * 0.5, v * m.y);
    let rim = ((1.0 - s.abs()) * half * m.x * 0.5).min(y);
    if rim < 0.016 {
        let nail = ((y / 0.05).fract() - 0.5).abs() < 0.09 && (0.005..0.012).contains(&rim);
        return if nail {
            Vec3::splat(0.4)
        } else {
            Vec3::new(0.11, 0.105, 0.1) * linen(x, y, 0.3)
        };
    }
    let (cx, cy) = (s * half * 1.35, (0.42 - v) * 2.4);
    let on = cx.abs() < 1.0 && cy.abs() < 1.0 && charge_at(k, cx, cy);
    let c = if on { charge } else { field };
    // Blows: long thin cuts through the paint into the lime wood.
    let mut cut = false;
    for i in 0..9 {
        let h = |n: i32| hash(i, n, k as i32 + 40);
        let at = Vec2::new((h(1) - 0.5) * m.x * 0.8, h(2) * m.y * 0.8 + 0.04);
        let way = Vec2::from_angle((h(3) - 0.5) * 2.4);
        let d = Vec2::new(x, y) - at;
        let (along, off) = (d.dot(way), d.perp_dot(way));
        let len = 0.02 + 0.05 * h(4);
        cut |= along.abs() < len && off.abs() < 0.0022 * (1.0 - (along / len).powi(2)) + 0.0004;
    }
    let chipped = noise(Vec2::new(x * 70.0, y * 70.0), 44, 0) > 0.72 + 1.6 * rim;
    if cut || chipped {
        Vec3::new(0.42, 0.29, 0.16)
    } else {
        c * (0.86 + 0.28 * noise(Vec2::new(x * 12.0, y * 12.0), 45, 0))
    }
}

fn page(left: bool, x: f32, y: f32, m: Vec2) -> Vec3 {
    let gutter = if left { m.x - x } else { x };
    let paper = Vec3::new(0.74, 0.64, 0.46)
        * (0.92 + 0.1 * noise(Vec2::new(x * 40.0, y * 40.0), 12, 0))
        * (0.72 + 0.28 * ramp(0.0, 0.03, gutter));
    let edge = x.min(m.x - x).min(y).min(m.y - y);
    let brown = 1.0 - 0.25 * ramp(0.014, 0.0, edge);
    let ink = Vec3::new(0.07, 0.045, 0.03);
    let (x0, x1) = (0.024, m.x - 0.024);
    let (y0, y1) = (0.024, m.y - 0.026);
    if left && x < x0 + 0.042 && x > x0 && y > y0 && y < y0 + 0.042 {
        // A red initial with a gold heart.
        let (cx, cy) = ((x - x0) / 0.021 - 1.0, (y - y0) / 0.021 - 1.0);
        let r = cx.hypot(cy);
        return if r < 0.3 {
            GOLD
        } else if (0.55..0.85).contains(&r) && !(cx > 0.4 && cy.abs() < 0.2) {
            paper
        } else {
            Vec3::new(0.38, 0.035, 0.025)
        };
    }
    if x > x0 && x < x1 && y > y0 && y < y1 && !(left && x < x0 + 0.048 && y < y0 + 0.046) {
        let step = 0.0108;
        let line = (y - y0) / step;
        let (row, f) = (line as i32, line.fract());
        // Words: runs of strokes with gaps between them.
        let word = noise(Vec2::new(x * 130.0, row as f32 * 7.3), 13, 0);
        let tall = noise(Vec2::new(x * 420.0, row as f32 * 3.1), 14, 0);
        let last = row == 18 && x > x0 + 0.07;
        let stroke = ((x * 780.0) as i32 % 2 == 0) || (0.52..0.62).contains(&f);
        let up = if tall > 0.72 { 0.16 } else { 0.32 };
        if !last && word > 0.24 && stroke && (up..0.66).contains(&f) {
            return ink.lerp(paper, 0.25 * tall);
        }
    }
    paper * brown
}

fn canvas(k: u8, u: f32, v: f32, m: Vec2) -> Vec3 {
    const SCALLOPS: f32 = 9.0;
    let (x, y) = (u * m.x, v * m.y);
    let dye = awning(k);
    let i = (u * SCALLOPS) as i32;
    let across = (u * SCALLOPS).fract();
    let mut c = if i % 2 == 0 { dye } else { CREAM };
    // The seam between two strips: a double thickness with a line of thread.
    let seam = across.min(1.0 - across) * m.x / SCALLOPS;
    if seam < 0.008 {
        c *= 0.78;
    }
    // A patch somebody sewed over a tear.
    let at = Vec2::new(m.x * (0.18 + 0.6 * hash(k as i32, 3, 50)), m.y * 0.44);
    let d = (Vec2::new(x, y) - at).abs();
    let r = d.x.max(d.y);
    if r < 0.085 {
        c = Vec3::new(0.4, 0.31, 0.2) * if r > 0.074 { 0.6 } else { 1.0 };
    }
    // The sun has been at its top, rain has run down it and stood along its edge.
    let sun = ramp(0.75, 0.0, v);
    c = c.lerp(c * 1.25 + Vec3::splat(0.05), sun);
    let run = noise(Vec2::new(x * 26.0, y * 1.6), 51, 0);
    let run = ramp(0.52, 0.9, run) * ramp(0.0, 0.6, v);
    let stood = ramp(0.72, 0.84, v) * (0.5 + noise(Vec2::new(x * 7.0, 0.0), 52, 0));
    let grime = Vec3::new(0.16, 0.135, 0.09);
    c = c.lerp(grime, (0.34 * run + 0.22 * stood).min(0.6));
    c * linen(x, y, 0.09) * stain(x, y, 53)
}

/// A tent's cloth at (`x`, `z`) from its peak, `half` from there to its hem: on each side
/// strips sewn side by side from the hem up, a rope sewn into every hip, a few patches, and
/// what the rain has run down and left standing along the hem.
fn tent(x: f32, z: f32, half: f32) -> Vec3 {
    let (out, along, side) = if x.abs() > z.abs() {
        (x.abs(), z, i32::from(x > 0.0))
    } else {
        (z.abs(), x, 2 + i32::from(z > 0.0))
    };
    let r = out / half;
    const STRIP: f32 = 0.41;
    let s = along / STRIP + 0.5;
    let (i, across) = (s.floor(), s - s.floor());
    let mut c = Vec3::new(0.93, 0.85, 0.69) * (0.9 + 0.18 * hash(i as i32, side, 60));
    // The seam between two strips: a double thickness, its thread to be seen beside it.
    let seam = across.min(1.0 - across) * STRIP;
    if seam < 0.01 {
        c *= 0.7;
    } else if seam < 0.018 && (out / 0.03).fract() < 0.5 {
        c *= 1.12;
    }
    // Patches somebody sewed over tears.
    for k in 0..5 {
        let at = Vec2::new(hash(k, 1, 61) - 0.5, hash(k, 2, 61) - 0.5) * half * 1.7;
        let (sin, cos) = (hash(k, 3, 61) * 0.5 - 0.25).sin_cos();
        let d = Vec2::new(x, z) - at;
        let d = Vec2::new(d.x * cos + d.y * sin, d.y * cos - d.x * sin).abs();
        let room = Vec2::new(0.09 + 0.07 * hash(k, 4, 61), 0.08 + 0.05 * hash(k, 5, 61));
        let edge = (room.x - d.x).min(room.y - d.y);
        if edge > 0.0 {
            let cloth = [0.62, 1.12, 0.8][k as usize % 3];
            c = Vec3::new(0.86, 0.8, 0.68) * cloth * if edge < 0.011 { 0.68 } else { 1.0 };
        }
    }
    let hip = (x.abs() - z.abs()).abs() * std::f32::consts::FRAC_1_SQRT_2;
    let rope = ramp(0.03, 0.012, hip);
    c *= 1.0 - 0.42 * rope;
    // Bleached toward the peak; rain has run down from it and stood along the hem.
    c *= 1.0 + 0.14 * ramp(0.7, 0.0, r);
    let salt = 62 + side;
    let run = noise(Vec2::new(along * 21.0, out * 1.5), salt, 0);
    let run = ramp(0.5, 0.88, run) * ramp(0.05, 0.75, r);
    let stood = ramp(
        0.8,
        1.0,
        r + 0.08 * (noise(Vec2::new(along * 6.0, 0.0), salt, 0) - 0.5),
    );
    let grime = Vec3::new(0.3, 0.26, 0.19);
    c = c.lerp(grime, (0.42 * run + 0.5 * stood).min(0.72));
    // Mould in the folds near the hem.
    let mould = noise(Vec2::new(x * 34.0, z * 34.0), 67, 0) * noise(Vec2::new(x, z) * 5.0, 68, 0);
    c *= 1.0 - 0.34 * ramp(0.36, 0.72, mould) * ramp(0.35, 0.9, r);
    if half - out < 0.022 {
        c *= 0.76;
    }
    c * linen(x, z, 0.09) * stain(x, z, 69)
}

/// Whitewash with red bands. Rain draws the dirt down from the gallery in streaks, moss and
/// spray darken the foot, and under old paint the render shows.
fn tower(u: f32, v: f32, y: f32, k: u8) -> Vec3 {
    let a = u * TAU;
    let up = 1.0 - v;
    // (Round the tower everything ends where it began.)
    let ring =
        |n: i32, high: f32, salt: i32| noise(Vec2::new(y * high + 3.0, u * n as f32), salt, n);
    let edge = 0.004 * (ring(24, 0.0, 80) - 0.5);
    let red = |lo: f32, hi: f32| (lo..hi).contains(&(up + edge));
    let band = match k % 4 {
        0 => red(0.42, 0.62),
        1 => red(0.28, 0.44) || red(0.62, 0.78),
        2 => false,
        _ => red(0.72, 1.1),
    };
    let paint = if band {
        Vec3::new(0.4, 0.05, 0.036)
    } else {
        Vec3::new(0.8, 0.78, 0.71)
    };
    let render = Vec3::new(0.46, 0.42, 0.35);
    let lost = ramp(
        0.66,
        0.74,
        ring(12, 0.8, 81) * 0.62 + ring(42, 2.9, 82) * 0.36,
    );
    let c = paint.lerp(render, lost * if band { 0.55 } else { 0.8 });
    let streak = (0.5 + 0.5 * (a * 23.0 + (a * 7.0 + k as f32).sin() * 2.0).sin()).powi(4);
    let under = ramp(0.45, 1.0, up);
    let run = ring(22, 0.3, 83);
    let c = c * (1.0 - (0.42 * streak * under * run + 0.1 * streak * run));
    let c = c * (0.9 + 0.2 * ring(7, 0.5, 84));
    let moss = ramp(0.2, 0.02, up + 0.08 * (ring(18, 0.9, 85) - 0.5)) * 0.7;
    c.lerp(Vec3::new(0.13, 0.14, 0.075), moss)
}

/// A beam of light: dense along its middle and by the lamp, nothing at its sides and its end.
fn shaft(u: f32, v: f32) -> Vec4 {
    let x = u * 2.0 - 1.0;
    let across = (1.0 - x * x).max(0.0).powi(2);
    let far = (1.0 - v).powf(1.5);
    // Mist drifts through it.
    let mist = 0.8 + 0.4 * noise(Vec2::new(x * 1.5 + 4.0, v * 14.0), 71, 0);
    let a = (0.34 * across * far * mist).min(1.0);
    Vec4::new(1.0, 0.84, 0.58, a)
}

/// A room by one candle: its glow on the back wall, beams overhead, curtains at the sides or
/// drawn across, something standing on the sill.
fn evening(u: f32, v: f32, m: Vec2, k: u8) -> Vec3 {
    let f = |n: i32| hash(k as i32, n, 83);
    let p = Vec2::new(u, v) * m;
    let candle = Vec2::new(0.24 + 0.52 * f(0), 0.46 + 0.2 * f(1)) * m;
    let d = p.distance(candle);
    let near = (-d * 2.6).exp();
    let c = Vec3::new(0.86, 0.3, 0.055).lerp(Vec3::new(1.0, 0.56, 0.18), near);
    let mut c = c * (0.17 + 0.68 * near) * (0.8 + 0.4 * noise(p * 6.0, 84 + k as i32, 0));
    // The ceiling: beams with the dark between them, out of the light.
    let ceiling = m.y * (0.13 + 0.05 * f(2)) + (p.x - candle.x).abs() * 0.05;
    if p.y < ceiling {
        let beam = ((p.x + f(3)) / 0.3).fract() < 0.42;
        c *= if beam { 0.5 } else { 0.24 };
    }
    // A shelf with crocks on the back wall, or a cupboard's side.
    let shelf = m.y * (0.36 + 0.08 * f(4));
    let (sx, to) = ((p.x + f(5)) / 0.13, p.y - shelf);
    if k.is_multiple_of(3) {
        let crock = 0.05 + 0.07 * hash(sx as i32, k as i32, 85);
        let round = ((sx.fract() - 0.5).abs() * 2.6).min(1.0);
        if (0.0..0.022).contains(&to) || to < 0.0 && -to < crock * (1.0 - round * round) {
            c *= 0.3;
        }
    } else if k % 3 == 1 && u > 0.62 + 0.1 * f(5) && v > 0.34 {
        c *= 0.42;
    }
    // The candle on the table before the window, in a dish.
    let (x, y) = (p.x - candle.x, p.y - candle.y);
    let table = m.y * 0.9;
    let foot = (table - candle.y).min(0.26);
    if x.abs() < 0.011 && (0.03..foot * 0.62).contains(&y) {
        c = Vec3::new(0.9, 0.5, 0.2);
    } else if x.abs() < 0.034 && (foot * 0.62..foot * 0.62 + 0.016).contains(&y)
        || x.abs() < 0.007 && (foot * 0.62..foot).contains(&y)
        || x.abs() < 0.03 && (foot - 0.012..foot).contains(&y)
    {
        c *= 0.12;
    }
    // (Where it stands on nothing it hangs from a beam: a cupboard's top is under it.)
    if y >= foot && (p.y >= table || x.abs() < 0.13) {
        c *= if y < foot + 0.02 { 0.5 } else { 0.16 };
    }
    let tongue = (x / 0.017).powi(2) + ((y - 0.005) / 0.034).powi(2);
    c = c.lerp(Vec3::new(1.0, 0.86, 0.55), ramp(1.6, 0.5, tongue));
    // A pot of herbs on the sill.
    if k % 4 == 2 {
        let (px, up) = (p.x - m.x * (0.2 + 0.6 * f(6)), m.y - p.y);
        let pot = up < 0.13 && px.abs() < 0.055 + 0.25 * up * up;
        let leaf = up > 0.12
            && (px.abs() * 1.3).hypot(up - 0.22) < 0.1 * (0.6 + 0.8 * noise(p * 34.0, 86, 0));
        if pot || leaf {
            c *= 0.1;
        }
    }
    // Curtains, the light coming through them: held back, or drawn for the night.
    let dye = [
        CREAM,
        awning(0) * 1.6,
        CREAM,
        awning(3) * 1.2,
        awning(2) * 1.7,
    ][k as usize % 5];
    let half = match k % 4 {
        0 => 0.0,
        1 => 0.17,
        3 => 0.52,
        _ => 0.24,
    };
    let side = u.min(1.0 - u);
    // (Tied back, they hang free again below the tie.)
    let tie = if half < 0.5 {
        half * (0.5 + 0.5 * ramp(0.62, 0.0, v) + 0.16 * ramp(0.62, 0.74, v))
    } else {
        half
    };
    if side < tie {
        let fold = 0.5 + 0.5 * (p.x * 78.0 + 2.4 * noise(p * Vec2::new(5.0, 1.5), 87, 0)).sin();
        let through = 0.1 + 0.55 * (-d * 1.7).exp();
        c = dye * Vec3::new(1.0, 0.6, 0.27) * through * (0.45 + 0.75 * fold);
        if v < 0.035 {
            c *= 0.3;
        }
    }
    c.min(Vec3::ONE)
}

/// The tongues of a fire at moment `f`: hot and nearly white at the root, thin and red where
/// they tear off. Everything in it repeats after [`FLAME_FRAMES`] pictures.
fn flame(u: f32, v: f32, f: u8) -> Vec4 {
    let t = f as f32 / FLAME_FRAMES as f32;
    let up = 1.0 - v;
    let x = u - 0.5;
    // Rolling air pulls it sideways, more the higher it is.
    let wrap = 5;
    let drift = noise(
        Vec2::new(
            x * 2.0 + 3.0,
            (up * 2.4 - t * wrap as f32).rem_euclid(wrap as f32),
        ),
        60,
        wrap,
    ) - 0.5;
    let lick = noise(
        Vec2::new(x * 7.0 + 9.0, (up * 5.0 - t * 10.0).rem_euclid(10.0)),
        61,
        10,
    ) - 0.5;
    let x = x + drift * 0.34 * up + lick * 0.16 * up;
    // Tongues that run together at their feet: each takes its share of what is left cold.
    let mut cold = 1.0f32;
    for (cx, tall, wide, k) in [
        (0.02f32, 0.95f32, 0.23f32, 0.0f32),
        (-0.17, 0.66, 0.17, 2.1),
        (0.18, 0.74, 0.17, 4.3),
        (0.3, 0.4, 0.13, 1.2),
        (-0.31, 0.38, 0.13, 5.0),
        (0.0, 0.2, 0.42, 3.0),
    ] {
        let tall = tall * (0.86 + 0.14 * (t * TAU + k).sin());
        let s = up / tall;
        if s < 1.0 {
            // A drop's outline: round at the foot, drawn out to a point.
            let half = wide * (0.45 + 2.0 * s).min(1.0) * (1.0 - s).powf(0.7);
            let h = (1.0 - ((x - cx) / half.max(1e-3)).powi(2)).max(0.0);
            cold *= 1.0 - h * (0.8 - 0.35 * s);
        }
    }
    let heat = 1.0 - cold;
    let torn = 0.9 * up * lick.max(0.0) + 0.5 * up * drift.max(0.0);
    let h = (heat - torn).clamp(0.0, 1.0);
    let foot = ramp(0.0, 0.07, up);
    let cover = ramp(0.0, 0.42, h) * foot * (0.55 + 0.45 * ramp(0.2, 0.7, h));
    let c = Vec3::new(0.55, 0.05, 0.006)
        .lerp(Vec3::new(0.95, 0.24, 0.03), ramp(0.1, 0.55, h))
        .lerp(Vec3::new(1.0, 0.6, 0.2), ramp(0.55, 1.0, h));
    c.extend(cover)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Art; 38] = [
        Art::Blanket(0),
        Art::Rug(1),
        Art::Banner(1),
        Art::Shield(2),
        Art::Hanging(3),
        Art::Carpet(0),
        Art::Runner(4),
        Art::AltarCloth(0),
        Art::Page { left: true },
        Art::Page { left: false },
        Art::Awning(0),
        Art::Tent,
        Art::Skirt(1),
        Art::Flame(3),
        Art::Shaft,
        Art::Evening(0),
        Art::Evening(1),
        Art::Evening(2),
        Art::Evening(3),
        Art::Evening(4),
        Art::Evening(5),
        Art::Evening(6),
        Art::Evening(7),
        Art::Tower(1),
        Art::Hay,
        Art::Tuft(1),
        Art::Ivy(0),
        Art::Ivy(1),
        Art::Posy(0),
        Art::Posy(2),
        Art::Bloom(0),
        Art::Bloom(1),
        Art::Bloom(2),
        Art::Bloom(3),
        Art::Bloom(4),
        Art::Bloom(5),
        Art::Hedge(0),
        Art::Hedge(1),
    ];

    /// Every picture has something on it, and is small enough to share by the dozen.
    #[test]
    fn every_picture_shows_something() {
        for art in ALL {
            let image = art.paint();
            let px: Vec<&[u8]> = image.data.chunks(4).collect();
            let grey = |p: &&[u8]| (p[0] as u32 + p[1] as u32 + p[2] as u32) * p[3] as u32 / 765;
            let (lo, hi) = (
                px.iter().map(grey).min().unwrap_or(0),
                px.iter().map(grey).max().unwrap_or(0),
            );
            assert!(hi > lo + 40, "{art:?} is one flat colour: {lo}..{hi}");
            assert!(px.len() <= 768 * 512, "{art:?} is {} pixels", px.len());
            if let Ok(dir) = std::env::var("KIT_ART") {
                // (To look at them: raw RGBA, its size in the name.)
                let name = format!("{art:?}").replace(|c: char| !c.is_alphanumeric(), "");
                let path = format!("{dir}/{name}_{}x{}.rgba", image.width, image.height);
                std::fs::write(path, &image.data).expect("written");
            }
        }
    }

    /// A fire's last picture leads back to its first.
    #[test]
    fn a_fire_goes_round() {
        let differ = |a: u8, b: u8| {
            let (a, b) = (Art::Flame(a).paint(), Art::Flame(b).paint());
            let sum: u64 = a
                .data
                .iter()
                .zip(&b.data)
                .map(|(a, b)| a.abs_diff(*b) as u64)
                .sum();
            sum as f64 / a.data.len() as f64
        };
        let step = differ(0, 1);
        let round = differ(FLAME_FRAMES - 1, 0);
        assert!(step > 0.5, "nothing moves: {step}");
        assert!(
            round < step * 2.0,
            "a jump of {round} where a step is {step}"
        );
    }
}
