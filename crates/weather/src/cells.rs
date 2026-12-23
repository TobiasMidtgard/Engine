//! Thunderheads: single thunderstorm cells that stand alone in a fair sky.
//!
//! The cloud pattern ([`crate::sim::cloud_cell`]) gives fields of cloud: heaps, decks, a
//! squall line's wall. A thunderstorm on a hot afternoon is none of those. It is one cloud
//! with a life of an hour: a tower that boils up from a field of small heaps in a quarter of
//! an hour, hits the tropopause and spreads there into an anvil that the wind aloft draws
//! out tens of kilometers downwind, rains itself out from its core, and leaves the anvil
//! behind as a sheet of ice cloud drifting off (Byers and Braham's three stages: cumulus,
//! mature, dissipating).
//!
//! A [`StormCell`] is that cloud. The simulation keeps a handful of them
//! ([`crate::sim::WeatherSim::cells`]), spawns them where the regime asks for them
//! ([`crate::presets::Regime::cells`]) and paints each into the weather at a spot
//! ([`StormCell::paint`]): the tower into the cover, type and rain every cloud has, and the
//! anvil into a second set of numbers ([`crate::sim::CloudCell::anvil`] and what follows it)
//! that the cloud map carries beside the first and the clouds' march draws as a sheet under
//! the top of the layer.

use engine_core::math::{DVec2, Rng, Vec2, smoothstep};

use crate::sim::CloudCell;

/// The share of a cell's life it spends towering up before its top reaches the tropopause.
pub const GROWING: f32 = 0.27;
/// The share of its life after which the rain weakens and the tower falls apart.
pub const DYING: f32 = 0.62;
/// How long the anvil outlives the tower, seconds: an orphan anvil drifts on for the better
/// part of an hour, thinning.
pub const ANVIL_LINGERS_S: f32 = 2700.0;
/// How fast the anvil's leading edge runs ahead of the tower, m/s: the wind at the
/// tropopause less the tower's own drift with the wind lower down. (Measured anvils are 25
/// to 35 km long half an hour after they form and 40 km and more in the end: Short et al.
/// 2004, Florida.)
pub const ANVIL_SPEED_M_S: f32 = 16.0;
/// The farthest an anvil is drawn out, meters.
/// How the map says an anvil: up to this much is the sheet's cover, the rest how deep the
/// tower's flare hangs under it (`clouds.wgsl` reads it the same way).
pub const ANVIL_SHEET: f32 = 0.7;
pub const ANVIL_REACH_M: f32 = 48_000.0;
/// How fast it spreads sideways and back against the wind, m/s.
const ANVIL_SIDEWAYS_M_S: f32 = 2.2;
/// How fast an orphan anvil's upwind edge leaves the place its tower stood, m/s.
const ANVIL_LEAVES_M_S: f32 = 9.0;
/// The most cells kept at once.
pub const MAX_CELLS: usize = 8;
/// Cells a regime asking for them in full (`Regime::cells` 1) keeps alive round the player.
pub const FULL_COUNT: f32 = 5.0;
/// New cells rise at least this far from the player and at most this far, meters: far
/// enough to be seen whole, near enough to matter.
const RISE_NEAR_M: f64 = 14_000.0;
const RISE_FAR_M: f64 = 52_000.0;
/// No two cells rise closer than this, meters.
const APART_M: f64 = 16_000.0;

/// One thunderstorm cell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StormCell {
    /// Where its updraft stands in the drifting cloud pattern (pattern X/Z less the drift:
    /// it travels with the clouds round it).
    pub at: DVec2,
    /// Weather time its tower began to rise, seconds.
    pub born_s: f64,
    /// From the first tower to the last rain, seconds.
    pub life_s: f32,
    /// The radius of the grown tower, meters.
    pub radius_m: f32,
    /// How strong it is, 0..1: its rain, its lightning, how tall it stands.
    pub strength: f32,
    /// Tells its shapes from another cell's.
    pub seed: u32,
}

/// Where a cell is in its life.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stage {
    /// How tall the tower stands, 0 a heap among heaps .. 1 at the tropopause.
    pub tower: f32,
    /// How much of the tower still stands, 0..1 (it falls apart as the cell dies).
    pub standing: f32,
    /// Its rain, 0..1 of the cell's hardest.
    pub rain: f32,
    /// Lightning, 0..1.
    pub storm: f32,
    /// Seconds the anvil has been fed by the tower (0 before the top spreads).
    pub fed_s: f32,
    /// Seconds since the tower stopped feeding it (0 while it does).
    pub orphan_s: f32,
    /// How much of the rain evaporates on the way down, 0..1 (a dying cell's rain hangs
    /// under it as virga).
    pub virga: f32,
}

impl StormCell {
    /// A cell of average size and full strength, born `age_s` ago.
    pub fn new(at: DVec2, now_s: f64, age_s: f32, seed: u32) -> Self {
        Self {
            at,
            born_s: now_s - age_s as f64,
            life_s: 3300.0,
            radius_m: 5500.0,
            strength: 1.0,
            seed,
        }
    }

    /// Seconds since its tower began to rise.
    pub fn age_s(&self, t: f64) -> f32 {
        (t - self.born_s) as f32
    }

    /// Whether nothing is left of it, anvil and all.
    pub fn gone(&self, t: f64) -> bool {
        self.age_s(t) > self.life_s + ANVIL_LINGERS_S
    }

    /// Whether it still has a tower.
    pub fn alive(&self, t: f64) -> bool {
        (0.0..self.life_s).contains(&self.age_s(t))
    }

    pub fn stage(&self, t: f64) -> Stage {
        let age = self.age_s(t);
        let life = self.life_s.max(60.0);
        let a = age / life;
        if age < 0.0 {
            return Stage {
                tower: 0.0,
                standing: 0.0,
                rain: 0.0,
                storm: 0.0,
                fed_s: 0.0,
                orphan_s: 0.0,
                virga: 0.0,
            };
        }
        // The top climbs steadily, then slows under the tropopause.
        let climb = (a / GROWING).min(1.0);
        let tower = 1.0 - (1.0 - climb) * (1.0 - climb);
        // The anvil starts once the top is nearly there.
        let spreads_at = GROWING * 0.8 * life;
        let fed_until = (DYING + 0.5 * (1.0 - DYING)) * life;
        let fed_s = (age.min(fed_until) - spreads_at).max(0.0);
        let orphan_s = (age - fed_until).max(0.0);
        let dying = smoothstep(DYING, 1.0, a);
        // Rain starts as the top glaciates, is hardest through the mature stage and thins
        // out as the downdraft chokes the updraft.
        let rain =
            smoothstep(GROWING * 0.75, GROWING * 1.25, a) * (1.0 - smoothstep(DYING, 0.97, a));
        let storm = smoothstep(GROWING * 0.9, GROWING * 1.4, a) * (1.0 - smoothstep(DYING, 0.9, a));
        Stage {
            tower,
            standing: 1.0 - 0.92 * dying,
            rain,
            storm,
            fed_s,
            orphan_s,
            virga: smoothstep(DYING, 0.9, a),
        }
    }

    /// Adds this cell to the weather at `d`, a spot in the drifting cloud pattern (the
    /// same coordinates as [`Self::at`]), at weather time `t`. `aloft` is the way the wind
    /// at the tropopause blows (unit, pattern frame): the anvil is drawn out that way.
    pub fn paint(&self, cell: &mut CloudCell, d: DVec2, t: f64, aloft: Vec2) {
        let rel = (d - self.at).as_vec2();
        // Nothing of a cell reaches farther than its anvil.
        if rel.length_squared() > (ANVIL_REACH_M + 30_000.0) * (ANVIL_REACH_M + 30_000.0) {
            return;
        }
        let s = self.stage(t);
        if s.tower <= 0.0 {
            return;
        }
        let r = rel.length();
        let radius = self.radius_m * (0.45 + 0.55 * s.tower);

        // --- The tower.
        let core = (1.0 - smoothstep(0.62 * radius, radius, r)) * s.standing;
        // The air sinking round a storm clears the small heaps off: it stands in a moat of
        // blue.
        let moat = (1.0 - smoothstep(1.4 * radius, 3.2 * radius, r)) * s.tower * s.standing.sqrt();
        cell.coverage *= 1.0 - 0.75 * moat;
        cell.precipitation_mm_h *= 1.0 - moat;
        cell.storm *= 1.0 - moat;
        if core > 0.0 {
            cell.coverage = cell.coverage.max(0.97 * core.sqrt());
            // The middle stands tallest (every grown storm reaches the same tropopause);
            // its flanks step down in lower turrets.
            let tall = 0.6 + 0.4 * s.tower;
            let kind = 0.6 + (tall - 0.6) * smoothstep(0.0, 0.7, core);
            cell.cloud_type +=
                (kind.max(cell.cloud_type) - cell.cloud_type) * smoothstep(0.0, 0.25, core);
            cell.density = cell.density.max(core.sqrt());
        }
        // The rain falls from the half of the tower the wind aloft leans it toward.
        let along = rel.dot(aloft);
        let across = rel.perp_dot(aloft);
        if s.rain > 0.0 {
            let off = Vec2::new(along - 0.3 * radius, across).length();
            // The shaft is a good deal narrower than the tower over it.
            let shaft = 1.0 - smoothstep(0.15 * radius, 0.6 * radius, off);
            let hardest = 14.0 + 34.0 * self.strength.clamp(0.0, 1.0);
            cell.precipitation_mm_h = cell.precipitation_mm_h.max(hardest * s.rain * shaft);
            cell.storm = cell.storm.max(
                s.storm * self.strength.clamp(0.0, 1.0) * smoothstep(0.0, 0.5, shaft.max(core)),
            );
            cell.virga = cell.virga.max(s.virga * smoothstep(0.0, 0.3, shaft));
        }

        // --- The anvil.
        let spread = s.fed_s;
        if spread <= 0.0 {
            return;
        }
        let ahead = (ANVIL_SPEED_M_S * spread).min(ANVIL_REACH_M);
        let back = (0.5 * self.radius_m + ANVIL_SIDEWAYS_M_S * spread).min(1.7 * self.radius_m);
        // An orphan anvil leaves with the wind aloft.
        let left = ANVIL_LEAVES_M_S * s.orphan_s;
        let a = along - left;
        let long = ahead + back;
        let u = (a + back) / long;
        // It fans out downwind of the tower.
        let half =
            1.25 * self.radius_m + ANVIL_SIDEWAYS_M_S * spread * 0.8 + 0.3 * a.clamp(0.0, ahead);
        let v = across.abs() / half;
        // Ice that left the tower long ago has been combed out by the wind: the far end is
        // fibrous, and so is all of an anvil nothing feeds any more. (Said for a margin
        // round the sheet too: the renderer frays the rim by it, and faded to nothing
        // there the rim was one clean line.)
        if (-0.15..=1.2).contains(&u) && v < 1.3 {
            let combed = smoothstep(0.25, 0.85, u).max(smoothstep(0.0, 1200.0, s.orphan_s));
            cell.fibrous = cell.fibrous.max(combed);
        }
        if !(0.0..=1.0).contains(&u) || v >= 1.0 {
            return;
        }
        // A firm edge upwind, where the tower feeds it; drawn thin toward its tip.
        let lengthwise =
            smoothstep(0.0, (0.6 * back / long).max(0.03), u) * (1.0 - smoothstep(0.6, 1.0, u));
        let sideways = 1.0 - smoothstep(0.55, 1.0, v);
        let young = smoothstep(0.0, 420.0, spread);
        let fades = 1.0 - smoothstep(0.0, ANVIL_LINGERS_S, s.orphan_s);
        let sheet = lengthwise * sideways * young * fades;
        if sheet <= 0.0 {
            return;
        }
        // Where the tower pours into it the anvil is deepest: the tower flares into the
        // sheet like a trumpet's bell.
        let from_tower = Vec2::new(a - 0.4 * radius, across).length();
        let skirt = (1.0 - smoothstep(0.8 * radius, 1.7 * radius, from_tower)) * s.standing;
        cell.anvil = cell
            .anvil
            .max(sheet * (ANVIL_SHEET + (1.0 - ANVIL_SHEET) * skirt));
        // Mammatus hang under the anvil a few kilometers downwind of a storm in its prime.
        let under = smoothstep(0.6 * self.radius_m, 1.6 * self.radius_m, a)
            * (1.0 - smoothstep(3.0 * self.radius_m, 6.5 * self.radius_m, a))
            * (1.0 - smoothstep(0.3, 0.8, v));
        let prime =
            smoothstep(600.0, 1500.0, spread) * (1.0 - smoothstep(300.0, 1500.0, s.orphan_s));
        cell.mammatus = cell
            .mammatus
            .max(under * prime * self.strength.clamp(0.0, 1.0));
    }
}

/// Keeps the cells the weather asks for: `asked` is [`crate::presets::Regime::cells`] at the
/// player (0 = none rise). Cells already up live out their lives whatever is asked. `focus`
/// is the player's place in the drifting cloud pattern.
pub fn tend(cells: &mut Vec<StormCell>, asked: f32, focus: DVec2, t: f64, rng: &mut Rng) {
    cells.retain(|c| !c.gone(t));
    let want = (asked.clamp(0.0, 1.0) * FULL_COUNT).round() as usize;
    let alive = cells.iter().filter(|c| c.alive(t)).count();
    if alive >= want.min(MAX_CELLS) || cells.len() >= MAX_CELLS {
        return;
    }
    // One at a time, a few minutes apart: a sky that sprouts five towers at once is a line.
    let newest = cells
        .iter()
        .map(|c| c.born_s)
        .fold(f64::NEG_INFINITY, f64::max);
    if t - newest < 420.0 {
        return;
    }
    if let Some(at) = place(cells, focus, t, rng) {
        cells.push(rise(at, t, 0.0, rng));
    }
}

/// Fills the sky with cells of every age at once (the weather was switched on everywhere,
/// or the world begins in it): `asked` as for [`tend`].
pub fn seed(cells: &mut Vec<StormCell>, asked: f32, focus: DVec2, t: f64, rng: &mut Rng) {
    let want = ((asked.clamp(0.0, 1.0) * FULL_COUNT).round() as usize).min(MAX_CELLS);
    for i in 0..want {
        if cells.len() >= MAX_CELLS {
            break;
        }
        let Some(at) = place(cells, focus, t, rng) else {
            continue;
        };
        // Spread over a life: one towering, some in their prime, one dying.
        let share = (i as f32 + rng.range(0.15, 0.85)) / want as f32;
        let mut cell = rise(at, t, 0.0, rng);
        cell.born_s = t - (share * 0.95 * cell.life_s) as f64;
        cells.push(cell);
    }
}

/// A new cell at `at`, `age_s` old.
fn rise(at: DVec2, t: f64, age_s: f32, rng: &mut Rng) -> StormCell {
    StormCell {
        at,
        born_s: t - age_s as f64,
        // Half an hour to an hour (NWS: 30 to 60 minutes for an ordinary cell).
        life_s: rng.range(2700.0, 3900.0),
        // A grown storm's stem is about as wide as it is deep (Stull: 10 to 15 km).
        radius_m: rng.range(4600.0, 6400.0),
        strength: rng.range(0.65, 1.0),
        seed: rng.next_u32(),
    }
}

/// A place for a new cell: clear of the others, at a middle distance from the player.
fn place(cells: &[StormCell], focus: DVec2, t: f64, rng: &mut Rng) -> Option<DVec2> {
    for _ in 0..12 {
        let bearing = rng.range(0.0, std::f32::consts::TAU) as f64;
        let far = RISE_NEAR_M + (RISE_FAR_M - RISE_NEAR_M) * (rng.f32() as f64).sqrt();
        let at = focus + DVec2::new(bearing.cos(), bearing.sin()) * far;
        if cells
            .iter()
            .filter(|c| c.alive(t))
            .all(|c| (c.at - at).length() > APART_M)
        {
            return Some(at);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn painted(cell: &StormCell, d: DVec2, t: f64) -> CloudCell {
        let mut c = CloudCell {
            coverage: 0.3,
            cloud_type: 0.55,
            density: 0.8,
            ..Default::default()
        };
        cell.paint(&mut c, d, t, Vec2::X);
        c
    }

    #[test]
    fn a_cell_towers_up_spreads_an_anvil_rains_and_leaves_the_anvil_behind() {
        let cell = StormCell::new(DVec2::ZERO, 0.0, 0.0, 7);
        let life = cell.life_s as f64;
        // A few minutes old: a heap growing, no rain, no anvil.
        let young = painted(&cell, DVec2::ZERO, 0.08 * life);
        assert!(
            young.cloud_type > 0.6 && young.cloud_type < 0.9,
            "{young:?}"
        );
        assert_eq!(young.precipitation_mm_h, 0.0);
        assert_eq!(young.anvil, 0.0);
        // In its prime: a full tower, hard rain under it, lightning.
        let prime = painted(&cell, DVec2::ZERO, 0.45 * life);
        assert!(prime.cloud_type > 0.97 && prime.coverage > 0.9, "{prime:?}");
        let rain = painted(
            &cell,
            DVec2::new(0.3 * cell.radius_m as f64, 0.0),
            0.45 * life,
        );
        assert!(
            rain.precipitation_mm_h > 30.0 && rain.storm > 0.8,
            "{rain:?}"
        );
        // A while later its anvil reaches kilometers downwind and hardly any upwind.
        let ahead = painted(&cell, DVec2::new(9000.0, 0.0), 0.6 * life);
        assert!(ahead.anvil > 0.6 * ANVIL_SHEET, "{ahead:?}");
        // Under the anvil ahead of the tower there is no tower and no rain.
        assert!(
            ahead.cloud_type < 0.6 && ahead.precipitation_mm_h == 0.0,
            "{ahead:?}"
        );
        let behind = painted(&cell, DVec2::new(-9000.0, 0.0), 0.6 * life);
        assert_eq!(behind.anvil, 0.0, "{behind:?}");
        let beside = painted(&cell, DVec2::new(0.0, 20_000.0), 0.6 * life);
        assert_eq!(beside.anvil, 0.0, "{beside:?}");
        // Mammatus hang under it a few kilometers downwind.
        assert!(ahead.mammatus > 0.5, "{ahead:?}");
        // Dead: the tower is gone and so is the rain, the anvil drifts on, fibrous.
        let after = life + 600.0;
        let gone = painted(&cell, DVec2::ZERO, after);
        assert!(
            gone.coverage < 0.35 && gone.precipitation_mm_h == 0.0,
            "{gone:?}"
        );
        let orphan = painted(&cell, DVec2::new(25_000.0, 0.0), after);
        assert!(
            orphan.anvil > 0.3 * ANVIL_SHEET && orphan.fibrous > 0.3,
            "{orphan:?}"
        );
        assert!(!cell.gone(after));
        // And in the end nothing is left.
        assert!(cell.gone(life + ANVIL_LINGERS_S as f64 + 1.0));
        let last = painted(
            &cell,
            DVec2::new(25_000.0, 0.0),
            life + ANVIL_LINGERS_S as f64 - 1.0,
        );
        assert!(last.anvil < 0.01, "{last:?}");
    }

    #[test]
    fn a_storm_stands_in_a_moat_of_clear_sky() {
        let cell = StormCell::new(DVec2::ZERO, 0.0, 0.0, 7);
        let t = 0.45 * cell.life_s as f64;
        let moat = painted(&cell, DVec2::new(0.0, 1.8 * cell.radius_m as f64), t);
        assert!(moat.coverage < 0.15, "{moat:?}");
        let far = painted(&cell, DVec2::new(0.0, 5.0 * cell.radius_m as f64), t);
        assert!((far.coverage - 0.3).abs() < 1e-3, "{far:?}");
    }

    #[test]
    fn the_sky_keeps_the_cells_it_is_asked_for() {
        let mut rng = Rng::new(3);
        let mut cells = Vec::new();
        seed(&mut cells, 1.0, DVec2::ZERO, 0.0, &mut rng);
        assert!(cells.len() >= 4, "{}", cells.len());
        for (i, a) in cells.iter().enumerate() {
            let far = a.at.length();
            assert!((RISE_NEAR_M..=RISE_FAR_M).contains(&far), "{far}");
            for b in &cells[i + 1..] {
                assert!((a.at - b.at).length() > APART_M);
            }
        }
        // Of every age.
        let ages: Vec<f32> = cells.iter().map(|c| c.age_s(0.0) / c.life_s).collect();
        assert!(
            ages.iter().any(|a| *a < 0.35) && ages.iter().any(|a| *a > 0.6),
            "{ages:?}"
        );
        // As they die new ones rise, one at a time; asked for none, the sky empties.
        let mut t = 0.0;
        for _ in 0..400 {
            t += 60.0;
            tend(&mut cells, 1.0, DVec2::ZERO, t, &mut rng);
        }
        let alive = cells.iter().filter(|c| c.alive(t)).count();
        assert!((3..=5).contains(&alive), "{alive}");
        for _ in 0..200 {
            t += 60.0;
            tend(&mut cells, 0.0, DVec2::ZERO, t, &mut rng);
        }
        assert!(cells.is_empty(), "{}", cells.len());
    }
}
