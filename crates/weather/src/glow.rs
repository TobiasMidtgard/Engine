//! The town's glow: the light a town's lamps send up into the night, which the clouds, the
//! rain and the fog over it shine with.
//!
//! Over a lit town an overcast night is not dark. Part of every lamp's light goes up, past
//! its shade and off the paving and the walls it lights, and a cloud deck a few hundred
//! meters up sends most of it back down. For shaded street lights Garstang's skyglow model
//! takes 15% straight up and 15% of the rest off the ground, about 0.28 of a town's lumens;
//! a [`PointLight`] shines evenly all round, as a lantern does, so half of it starts upward
//! (roofs and eaves catch a part) and the ground returns a fifth of the rest: 0.45. Kyba et al. (2011) measured
//! Berlin's overcast night sky at ten times its clear one; out in the country clouds make the
//! night darker. A storm's base over the roofs glows the colour of the street lamps, the rain
//! under it stands in a dome of light, and from the hills the town shows as a glow on the
//! clouds long before its lamps do.
//!
//! [`glow_system`] keeps a map of that light round the player ([`TownGlow`]): every
//! [`PointLight`]'s lumens, less what never gets out, summed into cells of [`GLOW_CELL_M`].
//! What reaches a point `z` meters over the ground is the map blurred about `z` wide (a flat
//! lit ground lights a level sheet over it with the kernel z² / π(r² + z²)², half of it
//! from within `z`), which the map's own smaller copies give ([`TownGlow::light_at`]; the
//! cloud shader reads the same copies as mip levels).

use engine_core::math::{DVec2, DVec3};
use engine_core::prelude::*;
use engine_render::PointLight;
use engine_world::FocusPoints;

/// Cells along a side of the map.
pub const GLOW_SIZE: u32 = 64;
/// A cell's side, meters.
pub const GLOW_CELL_M: f32 = 128.0;
/// The map and its smaller copies, down to one cell.
pub const GLOW_LEVELS: u32 = 7;
/// The lamps are counted this often while the world's time runs, seconds.
const SCAN_S: f32 = 0.5;
/// The map's corner moves in steps of this many cells, so that its smaller copies stay put.
const STEP_CELLS: i64 = 8;
/// The map moves once the player is this many cells from its middle.
const DRIFT_CELLS: f64 = 8.0;
/// A light reaching further than this is no lamp (a lightning flash reaches kilometers).
const LAMP_RANGE_M: f32 = 2000.0;
/// No one light counts for more than this, lumens (a stadium mast).
const LAMP_MOST_LM: f32 = 150_000.0;
/// A change in a cell smaller than this is taken at once, lm/m².
const LEAST_STEP: f32 = 1.0e-4;
/// How wide a level's cell must be for the light `z` over the ground, in `z`: a cell drawn
/// with its neighbours blended holds half its light within about 0.55 of its side, the
/// kernel within `z`.
/// The height over the lamps in which a town built small counts as one more time as wide
/// (m): at the roofs it is as built, a few of these up it is the town it stands for
/// ([`GlowSettings::town_scale`]). `GLOW_SCALE_RISE_M` in the shaders.
pub const SCALE_RISE_M: f32 = 30.0;

const BLUR_PER_HEIGHT: f32 = 1.8;

/// How the town's glow is made.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct GlowSettings {
    pub enabled: bool,
    /// Multiplies the glow (1 = what the lamps give).
    pub strength: f32,
    /// The share of a lamp's light that ends up going skyward: what it sends upward past the
    /// roofs, and what the paving and walls it lights send on.
    pub up_share: f32,
    /// How many times as wide the town this one stands for is (1: it is as built). A game's
    /// town is built at a fraction of its size, and a small lit place lights only a patch of
    /// cloud right over it, thinly: its light has spread out by the time it is up there, and
    /// from its own streets that patch stands out of sight overhead. With this the clouds
    /// are lit as over the full town, which is this one made that many times as wide round
    /// the middle of its lamps (the two are the same shape, so the light at a place over
    /// the wide town is the light at that place brought in by the scale, height and all):
    /// the glow spreads that much wider over the sky and comes to nearly all the streets
    /// send up, never more. Near the roofs the town is as built ([`SCALE_RISE_M`]). One
    /// town to a map: two lit places 8 km apart are widened round the point between them.
    pub town_scale: f32,
}

impl Default for GlowSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            strength: 1.0,
            up_share: 0.45,
            town_scale: 1.0,
        }
    }
}

/// The light the lamps round the player send up, as a map.
#[derive(Resource, Debug, Clone)]
pub struct TownGlow {
    /// The map's minimum corner, in whole cells of world X and Z.
    pub corner: [i64; 2],
    /// The map and its smaller copies ([`GLOW_LEVELS`] of them, each half the side of the one
    /// before): light sent up, lm/m² for red, green and blue, in rows of Z.
    pub levels: Vec<Vec<[f32; 3]>>,
    /// All the light going up from the map, lumens (0: no lit place near, nothing to draw).
    pub total_lm: f32,
    /// The lamps counted.
    pub lamps: u32,
    /// The height the lamps stand at, world Y (the brighter count for more): heights over
    /// the town are taken from here.
    pub lamps_y: f64,
    /// [`GlowSettings::town_scale`] as the map was made.
    pub town_scale: f32,
    /// The middle of the lamps, world x and z (by their light): what
    /// [`GlowSettings::town_scale`] widens the town round.
    pub middle: [f64; 2],
    /// Goes up whenever the map changes (the renderer uploads it again).
    pub revision: u64,
    since_scan: f32,
    scanned: bool,
}

impl Default for TownGlow {
    fn default() -> Self {
        Self {
            corner: [-(GLOW_SIZE as i64) / 2; 2],
            levels: levels_of(vec![[0.0; 3]; (GLOW_SIZE * GLOW_SIZE) as usize]),
            total_lm: 0.0,
            lamps: 0,
            lamps_y: 0.0,
            town_scale: 1.0,
            middle: [0.0; 2],
            revision: 0,
            since_scan: 0.0,
            scanned: false,
        }
    }
}

/// A lamp as the map takes it: where it stands (world), its colour and its lumens.
pub type Lamp = (DVec3, [f32; 3], f32);

impl TownGlow {
    /// The map's side, meters.
    pub const SPAN_M: f32 = GLOW_SIZE as f32 * GLOW_CELL_M;

    /// World X/Z of the map's minimum corner.
    pub fn origin(&self) -> DVec2 {
        DVec2::new(self.corner[0] as f64, self.corner[1] as f64) * GLOW_CELL_M as f64
    }

    /// The light arriving from below `over_m` over the lamps at world `x`, `z`: lux for red,
    /// green and blue. As the cloud shader reads it (`town_light` in clouds.wgsl).
    pub fn light_at(&self, x: f64, z: f64, over_m: f32) -> [f32; 3] {
        if self.total_lm <= 0.0 {
            return [0.0; 3];
        }
        // The town this one stands for: this one widened round its middle, so the light
        // there is the light here at the place brought in by the scale.
        let scale = self.scale_at(over_m) as f64;
        let x = self.middle[0] + (x - self.middle[0]) / scale;
        let z = self.middle[1] + (z - self.middle[1]) / scale;
        let over_m = over_m / scale as f32;
        let o = self.origin();
        let u = ((x - o.x) / Self::SPAN_M as f64) as f32;
        let v = ((z - o.y) / Self::SPAN_M as f64) as f32;
        let edge = u.min(1.0 - u).min(v).min(1.0 - v);
        if edge <= 0.0 {
            return [0.0; 3];
        }
        let lod = (over_m.max(1.0) * BLUR_PER_HEIGHT / GLOW_CELL_M)
            .max(1.0)
            .log2()
            .min(GLOW_LEVELS as f32 - 1.0);
        let lo = lod.floor() as usize;
        let hi = (lo + 1).min(GLOW_LEVELS as usize - 1);
        let f = lod - lo as f32;
        let a = sample(&self.levels[lo], GLOW_SIZE >> lo, u, v);
        let b = sample(&self.levels[hi], GLOW_SIZE >> hi, u, v);
        let rim = smooth(0.0, 0.1, edge);
        [0, 1, 2].map(|c| (a[c] + (b[c] - a[c]) * f) * rim)
    }

    /// How many times as wide the town counts as, `over_m` over its lamps: as built at the
    /// roofs, [`GlowSettings::town_scale`] from some way up.
    pub fn scale_at(&self, over_m: f32) -> f32 {
        (1.0 + over_m.max(0.0) / SCALE_RISE_M).min(self.town_scale.max(1.0))
    }

    /// Takes a new count of the lamps: `blend` 1 at once, less to ease toward it. True if
    /// the map changed.
    fn take(&mut self, corner: [i64; 2], count: Count, blend: f32) -> bool {
        let Count {
            up: fresh,
            lamps,
            lamps_y,
            middle,
        } = count;
        let moved = corner != self.corner;
        let blend = if moved { 1.0 } else { blend.clamp(0.0, 1.0) };
        let old = &self.levels[0];
        // What is near enough to take at once: a hundredth of the brightest cell asked for,
        // and never less than a candle's worth in a cell (or a town put out would fade for
        // ever, and be uploaded for ever).
        let near = fresh
            .iter()
            .map(|c| c[0].max(c[1]).max(c[2]))
            .fold(0.0f32, f32::max)
            * 0.01
            + LEAST_STEP;
        let mut changed = moved;
        let mut next = fresh;
        for (n, o) in next.iter_mut().zip(old.iter()) {
            for c in 0..3 {
                let target = n[c];
                let v = if (target - o[c]).abs() <= near {
                    target
                } else {
                    o[c] + (target - o[c]) * blend
                };
                changed |= v != o[c];
                n[c] = v;
            }
        }
        self.lamps = lamps;
        if lamps > 0 {
            self.lamps_y = lamps_y;
            self.middle = middle;
        }
        if !changed {
            return false;
        }
        let area = GLOW_CELL_M * GLOW_CELL_M;
        self.total_lm = next
            .iter()
            .map(|c| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2])
            .sum::<f32>()
            * area;
        self.corner = corner;
        self.levels = levels_of(next);
        self.revision += 1;
        true
    }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A level read between its cells, as a clamped linear sampler does.
fn sample(level: &[[f32; 3]], side: u32, u: f32, v: f32) -> [f32; 3] {
    let n = side as i32;
    let x = u * side as f32 - 0.5;
    let y = v * side as f32 - 0.5;
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let at = |i: i32, j: i32| level[(j.clamp(0, n - 1) * n + i.clamp(0, n - 1)) as usize];
    let (i, j) = (x0 as i32, y0 as i32);
    let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1));
    [0, 1, 2].map(|k| {
        (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy) + (c[k] * (1.0 - fx) + d[k] * fx) * fy
    })
}

/// The map with its smaller copies: each the mean of the four cells under it.
fn levels_of(base: Vec<[f32; 3]>) -> Vec<Vec<[f32; 3]>> {
    let mut levels = vec![base];
    for l in 1..GLOW_LEVELS {
        let side = (GLOW_SIZE >> l) as usize;
        let above = &levels[l as usize - 1];
        let wide = side * 2;
        let mut level = Vec::with_capacity(side * side);
        for j in 0..side {
            for i in 0..side {
                let at = |di: usize, dj: usize| above[(j * 2 + dj) * wide + i * 2 + di];
                let (a, b, c, d) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
                level.push([0, 1, 2].map(|k| (a[k] + b[k] + c[k] + d[k]) * 0.25));
            }
        }
        levels.push(level);
    }
    levels
}

/// Where the map's corner belongs for a player at `focus`: where it is while the player is
/// near its middle, else centered on the player, in steps of [`STEP_CELLS`].
pub fn corner_for(focus: DVec3, current: [i64; 2], placed: bool) -> [i64; 2] {
    let half = GLOW_SIZE as f64 * 0.5;
    let cell = DVec2::new(focus.x, focus.z) / GLOW_CELL_M as f64;
    let off = cell - DVec2::new(current[0] as f64 + half, current[1] as f64 + half);
    if placed && off.x.abs() <= DRIFT_CELLS && off.y.abs() <= DRIFT_CELLS {
        return current;
    }
    let snap = |c: f64| ((c - half) / STEP_CELLS as f64).round() as i64 * STEP_CELLS;
    [snap(cell.x), snap(cell.y)]
}

/// A count of the lamps: their light going up in each cell of the map (lm/m²), how many
/// there were and the height they stand at.
#[derive(Debug, Clone, PartialEq)]
pub struct Count {
    pub up: Vec<[f32; 3]>,
    pub lamps: u32,
    pub lamps_y: f64,
    /// The middle of the lamps by their light, world x and z.
    pub middle: [f64; 2],
}

impl Count {
    fn none() -> Self {
        Self {
            up: vec![[0.0; 3]; (GLOW_SIZE * GLOW_SIZE) as usize],
            lamps: 0,
            lamps_y: 0.0,
            middle: [0.0; 2],
        }
    }
}

/// The lamps' light going up, as a map with its minimum corner at cell `corner`. A lamp's light is shared among the four cells
/// round it, and the whole is smoothed over a cell either way (a lamp's light leaves the
/// ground over the street and the fronts it lights, not at a point).
pub fn gather(
    lamps: impl Iterator<Item = Lamp>,
    corner: [i64; 2],
    settings: &GlowSettings,
) -> Count {
    let n = GLOW_SIZE as i32;
    let mut raw = vec![[0.0f32; 3]; (n * n) as usize];
    let mut count = 0;
    let (mut height, mut weight) = (0.0f64, 0.0f64);
    let mut middle = [0.0f64; 2];
    let per_lm = settings.up_share * settings.strength / (GLOW_CELL_M * GLOW_CELL_M);
    for (at, color, lm) in lamps {
        if lm.is_nan() || lm <= 0.0 {
            continue;
        }
        let x = (at.x / GLOW_CELL_M as f64 - corner[0] as f64) as f32 - 0.5;
        let z = (at.z / GLOW_CELL_M as f64 - corner[1] as f64) as f32 - 0.5;
        // One cell in from the rim, so the smoothing loses nothing.
        if x < 1.0 || z < 1.0 || x >= (n - 2) as f32 || z >= (n - 2) as f32 {
            continue;
        }
        count += 1;
        let (i, j) = (x.floor() as i32, z.floor() as i32);
        let (fx, fz) = (x - i as f32, z - j as f32);
        let up = lm.min(LAMP_MOST_LM) * per_lm;
        let counted = lm.min(LAMP_MOST_LM) as f64;
        height += at.y * counted;
        middle[0] += at.x * counted;
        middle[1] += at.z * counted;
        weight += counted;
        for (di, dj, w) in [
            (0, 0, (1.0 - fx) * (1.0 - fz)),
            (1, 0, fx * (1.0 - fz)),
            (0, 1, (1.0 - fx) * fz),
            (1, 1, fx * fz),
        ] {
            let cell = &mut raw[((j + dj) * n + i + di) as usize];
            for c in 0..3 {
                cell[c] += color[c].max(0.0) * up * w;
            }
        }
    }
    if count == 0 {
        return Count::none();
    }
    let mut out = vec![[0.0f32; 3]; raw.len()];
    for j in 1..n - 1 {
        for i in 1..n - 1 {
            let mut sum = [0.0f32; 3];
            for (dj, wj) in [(-1, 0.25), (0, 0.5), (1, 0.25)] {
                for (di, wi) in [(-1, 0.25), (0, 0.5), (1, 0.25)] {
                    let cell = raw[((j + dj) * n + i + di) as usize];
                    for c in 0..3 {
                        sum[c] += cell[c] * wi * wj;
                    }
                }
            }
            out[(j * n + i) as usize] = sum;
        }
    }
    Count {
        up: out,
        lamps: count,
        lamps_y: height / weight.max(1e-9),
        middle: middle.map(|sum| sum / weight.max(1e-9)),
    }
}

/// Keeps [`TownGlow`] to the lamps round the player.
pub(crate) fn glow_system(
    time: Res<Time>,
    settings: Res<GlowSettings>,
    focus: Res<FocusPoints>,
    mut glow: ResMut<TownGlow>,
    lights: Query<(&GlobalTransform, &PointLight)>,
) {
    let dt = time.delta_secs();
    let corner = corner_for(focus.primary(), glow.corner, glow.scanned);
    // While the world's time stands still (an editor's still) every frame counts afresh.
    let due = !glow.scanned || dt <= 0.0 || corner != glow.corner || settings.is_changed();
    glow.since_scan += dt;
    if !due && glow.since_scan < SCAN_S {
        return;
    }
    let settle = !glow.scanned || dt <= 0.0 || settings.is_changed();
    glow.since_scan = 0.0;
    glow.scanned = true;
    let count = if settings.enabled && settings.strength > 0.0 {
        gather(
            lights
                .iter()
                .filter(|(_, light)| light.range <= LAMP_RANGE_M)
                .map(|(at, light)| (at.translation(), light.color, light.intensity_lm)),
            corner,
            &settings,
        )
    } else {
        Count::none()
    };
    glow.town_scale = settings.town_scale.clamp(1.0, 100.0);
    // A lamp lit or put out shows on the clouds over a second or two; a flash of a spell
    // hardly at all.
    glow.take(corner, count, if settle { 1.0 } else { 0.5 });
}

/// A 32-bit float as the 16-bit float nearest below it in size (for the map's texture).
pub(crate) fn half(v: f32) -> u16 {
    let bits = v.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    let frac = bits & 0x007f_ffff;
    if exp >= 31 {
        // Too big (or not a number): the largest finite half.
        return sign | 0x7bff;
    }
    if exp <= 0 {
        if exp < -10 {
            return sign;
        }
        let m = (frac | 0x0080_0000) >> (1 - exp);
        return sign | (m >> 13) as u16;
    }
    sign | ((exp as u16) << 10) | (frac >> 13) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lamp(x: f64, z: f64, lm: f32) -> Lamp {
        (DVec3::new(x, 3.0, z), [1.0, 1.0, 1.0], lm)
    }

    fn town(lamps: &[Lamp]) -> TownGlow {
        let mut glow = TownGlow::default();
        let settings = GlowSettings::default();
        let count = gather(lamps.iter().copied(), glow.corner, &settings);
        glow.take(glow.corner, count, 1.0);
        glow
    }

    #[test]
    fn the_map_holds_the_share_of_the_lamps_light_that_goes_up() {
        let lamps: Vec<Lamp> = (0..50)
            .map(|i| lamp(i as f64 * 20.0 - 500.0, (i % 7) as f64 * 40.0, 7000.0))
            .collect();
        let glow = town(&lamps);
        assert_eq!(glow.lamps, 50);
        let up = 50.0 * 7000.0 * GlowSettings::default().up_share;
        assert!(
            (glow.total_lm - up).abs() < up * 0.01,
            "{} of {up}",
            glow.total_lm
        );
        // Every smaller copy holds the same light.
        for (l, level) in glow.levels.iter().enumerate() {
            let cell = GLOW_CELL_M * (1u32 << l) as f32;
            let sum: f32 = level.iter().map(|c| c[1]).sum::<f32>() * cell * cell;
            assert!((sum - up).abs() < up * 0.01, "level {l}: {sum}");
        }
    }

    #[test]
    fn a_wide_lit_town_lights_the_cloud_over_it_with_all_it_sends_up() {
        // A town two kilometers square, a 7,000 lm lamp every 25 m: 11.2 lm/m², 5 sent up.
        let mut lamps = Vec::new();
        for i in 0..80 {
            for j in 0..80 {
                lamps.push(lamp(
                    i as f64 * 25.0 - 1000.0,
                    j as f64 * 25.0 - 1000.0,
                    7000.0,
                ));
            }
        }
        let glow = town(&lamps);
        let sent = 7000.0 * GlowSettings::default().up_share / 625.0;
        // A low cloud base over its middle gets nearly all of it; a high one much less, and
        // so does one over open country three kilometers off.
        let low = glow.light_at(0.0, 0.0, 300.0)[1];
        let high = glow.light_at(0.0, 0.0, 3000.0)[1];
        let away = glow.light_at(3000.0, 0.0, 300.0)[1];
        assert!(low > sent * 0.85 && low <= sent * 1.02, "{low} of {sent}");
        assert!(high < low * 0.5 && high > low * 0.03, "{high}");
        assert!(away < low * 0.03, "{away}");
    }

    #[test]
    fn a_town_built_small_lights_the_cloud_as_the_town_it_stands_for() {
        // 600 m of streets under a cloud base at 300 m: as built, the cloud gets a part of
        // what the streets send up; standing for a town eight times as wide, nearly all of
        // it, and no more.
        let mut lamps = Vec::new();
        for i in 0..24 {
            for j in 0..24 {
                lamps.push(lamp(
                    i as f64 * 25.0 - 300.0,
                    j as f64 * 25.0 - 300.0,
                    7000.0,
                ));
            }
        }
        let mut glow = town(&lamps);
        let sent = 7000.0 * GlowSettings::default().up_share / 625.0;
        let built = glow.light_at(0.0, 0.0, 300.0)[1];
        glow.town_scale = 8.0;
        let full = glow.light_at(0.0, 0.0, 300.0)[1];
        assert!(built < sent * 0.6, "{built} of {sent}");
        assert!(
            full > built * 1.5 && full <= sent * 1.02,
            "{full} of {sent}"
        );
        // A kilometer and a half out the wide town still stands under that cloud.
        let far = glow.light_at(1500.0, 0.0, 300.0)[1];
        assert!(far > sent * 0.5, "{far} of {sent}");
        // At the roofs the town is as built: the fog in its streets ends where they do.
        let low = glow.light_at(100.0, 0.0, 0.0)[1];
        let beyond = glow.light_at(1500.0, 0.0, 0.0)[1];
        glow.town_scale = 1.0;
        assert_eq!(low, glow.light_at(100.0, 0.0, 0.0)[1]);
        assert_eq!(beyond, 0.0);
        assert!(glow.light_at(1500.0, 0.0, 300.0)[1] < sent * 0.01);
    }

    #[test]
    fn with_no_lamps_there_is_no_glow() {
        let glow = town(&[]);
        assert_eq!(glow.total_lm, 0.0);
        assert_eq!(glow.light_at(0.0, 0.0, 300.0), [0.0; 3]);
        assert_eq!(glow.revision, 0, "an empty map is not uploaded again");
    }

    #[test]
    fn a_lightning_flash_and_a_bonfire_of_a_spell_are_no_town() {
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<FocusPoints>();
        world.init_resource::<GlowSettings>();
        world.init_resource::<TownGlow>();
        world.spawn((
            GlobalTransform::default(),
            PointLight {
                intensity_lm: 4e9,
                range: 9000.0,
                ..Default::default()
            },
        ));
        world.run_system_cached(glow_system).unwrap();
        assert_eq!(world.resource::<TownGlow>().total_lm, 0.0);
        assert_eq!(world.resource::<TownGlow>().lamps, 0);
        // A light of any strength counts for a mast's at most.
        world.spawn((
            GlobalTransform::default(),
            PointLight {
                color: [1.0; 3],
                intensity_lm: 1e9,
                range: 60.0,
                ..Default::default()
            },
        ));
        world.run_system_cached(glow_system).unwrap();
        assert_eq!(world.resource::<TownGlow>().lamps, 1);
        let total = world.resource::<TownGlow>().total_lm;
        let most = LAMP_MOST_LM * GlowSettings::default().up_share;
        assert!((total - most).abs() < most * 0.01, "{total}");
    }

    #[test]
    fn the_map_stays_put_while_the_player_walks_the_town_and_follows_a_journey() {
        let at = |x: f64| DVec3::new(x, 0.0, 0.0);
        let first = corner_for(at(0.0), [0, 0], false);
        assert_eq!(first, [-32, -32]);
        assert_eq!(corner_for(at(900.0), first, true), first);
        let far = corner_for(at(5000.0), first, true);
        assert_eq!(far[0] % STEP_CELLS, 0);
        let middle = (far[0] + 32) as f64 * GLOW_CELL_M as f64;
        assert!((middle - 5000.0).abs() <= STEP_CELLS as f64 * GLOW_CELL_M as f64 * 0.5 + 1.0);
    }

    #[test]
    fn a_lamp_put_out_fades_from_the_map_and_then_leaves_it_alone() {
        let mut glow = town(&[lamp(0.0, 0.0, 7000.0)]);
        let lit = glow.total_lm;
        let dark = Count::none();
        assert!(glow.take(glow.corner, dark.clone(), 0.5));
        assert_eq!(glow.lamps_y, 3.0, "the height stays for the fading glow");
        assert!(glow.total_lm < lit * 0.6 && glow.total_lm > lit * 0.4);
        let mut steps = 0;
        while glow.take(glow.corner, dark.clone(), 0.5) {
            steps += 1;
            assert!(steps < 20);
        }
        assert_eq!(glow.total_lm, 0.0);
    }

    #[test]
    fn halves_hold_the_maps_range() {
        for (v, bits) in [
            (0.0f32, 0u16),
            (1.0, 0x3c00),
            (0.5, 0x3800),
            (2.0, 0x4000),
            (1e9, 0x7bff),
        ] {
            assert_eq!(half(v), bits, "{v}");
        }
        // Small values keep their size (a far hamlet's share of a lumen a square meter).
        let small = half(3.0e-4);
        let back = ((small & 0x3ff) as f32 / 1024.0 + 1.0) * 2f32.powi((small >> 10) as i32 - 15);
        assert!((back - 3.0e-4).abs() < 3.0e-6, "{back}");
    }
}
