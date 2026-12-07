//! The fire field: a sparse grid of ground cells that heat up, dry out, ignite, burn and
//! glow, spreading fire to their neighbors.
//!
//! The ground is split into square tiles of [`TILE`]² cells (0.5 m cells by default, so a tile
//! is 16 m across). Tiles only exist where fire has been: igniting a point creates its tile,
//! and burning tiles create their neighbors as the fire reaches them. A world can be any size;
//! the cost is proportional to the area that is burning or still hot.
//!
//! # Model
//!
//! Each cell holds a fuel bed (grass, litter, brush, wood) with a dry load (kg/m²) and a
//! moisture content (kg water per kg fuel). Burning cells release heat at
//! `load / burn_secs × 18 MJ/kg × 0.6` W/m² (cured grass ≈ 0.5 MW/m²). Part of it reaches the
//! cells around them through a kernel that reaches farther and harder downwind (flames lean
//! over the fuel ahead) and much less upwind. An intact cell ignites once the absorbed heat
//! covers drying its water and raising it to its ignition temperature, and loses heat to the
//! air meanwhile, so a weak fire stops at a gap instead of creeping across it. Wet fuel needs
//! more heat and burns weaker (Rothermel's moisture damping); above the fuel's moisture of
//! extinction it doesn't carry fire at all. Rain soaks fuel and puts fires out; dry weather
//! dries dead fuel toward the air's equilibrium, while green fuel keeps its own moisture.
//!
//! Calibrated against the CSIRO grassland fire spread model: cured grass spreads about
//! 0.02–0.1 m/s in still air, about 0.5 m/s in a 3 m/s wind and 1.5–2.5 m/s in a 10 m/s
//! wind, and backs into the wind at a small fraction of that (see the tests).

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use engine_core::math::{DVec2, DVec3, IVec2, Vec2, Vec3, smoothstep};
use engine_world::WorldShift;

use crate::fuel::{ACCELERANT_BURN_RATE, ACCELERANT_HEAT, CellFuel, FuelKind};

/// Cells along one side of a tile.
pub const TILE: i32 = 32;
/// Cells in a tile.
pub const TILE_CELLS: usize = (TILE * TILE) as usize;
/// Kernel reach in cells (heat travels up to this many cells from a burning cell).
pub const REACH: i32 = 4;
/// Wind change (m/s) after which a tile's spread kernel is rebuilt.
const KERNEL_WIND_STEP: f32 = 0.25;
const KERNEL_W: i32 = 2 * REACH + 1;
const KERNEL_LEN: usize = (KERNEL_W * KERNEL_W) as usize;
const PADDED: i32 = TILE + 2 * REACH;

/// Fuel placed at least this wet is green (live): the plant holds its water, so it doesn't dry
/// below its own moisture the way dead fuel dries toward the air's. Damp air alone can't wet
/// dead fuel past about this (fiber saturation).
pub const LIVE_MOISTURE: f32 = 0.3;

/// Heat of combustion of dry vegetation, J/kg.
pub const HEAT_OF_COMBUSTION: f32 = 18.0e6;
/// Share of the heat of combustion released in flames.
pub const COMBUSTION_EFFICIENCY: f32 = 0.6;
/// Specific heat of dry fuel, J/(kg·K).
pub const FUEL_SPECIFIC_HEAT: f32 = 1500.0;
/// Latent heat of evaporating water, J/kg.
pub const LATENT_HEAT: f32 = 2.26e6;

/// Flame temperature above ambient at full intensity, °C.
pub const FLAME_TEMP_C: f32 = 900.0;

/// Tunable spread constants (exposed through `FireSettings`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpreadParams {
    /// Fraction of a burning cell's heat release that preheats the cells around it.
    pub transfer: f32,
    /// Decay length of heat transfer in still air, meters.
    pub reach_m: f32,
    /// How much farther heat reaches downwind per m/s of wind.
    pub wind_reach: f32,
    /// How much more heat goes downwind per m/s of wind.
    pub wind_boost: f32,
    /// How quickly upwind transfer falls off per m/s of wind.
    pub upwind_damping: f32,
    /// Fraction of absorbed heat a cell loses to the air per second.
    pub cooling: f32,
    /// How much farther heat reaches up a slope (flames lean over the fuel above them):
    /// doublings per 10° of slope, halvings down it.
    pub slope_reach: f32,
    /// How much more heat goes up a slope: doublings per 10°, halvings down it.
    pub slope_boost: f32,
}

impl Default for SpreadParams {
    fn default() -> Self {
        Self {
            transfer: 0.2,
            reach_m: 0.6,
            wind_reach: 0.3,
            wind_boost: 1.0,
            upwind_damping: 0.9,
            cooling: 0.03,
            slope_reach: 0.3,
            slope_boost: 1.0,
        }
    }
}

/// One ground cell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cell {
    pub kind: FuelKind,
    /// Dry fuel load when intact, kg/m².
    pub load: f32,
    /// Fuel left, kg/m².
    pub fuel: f32,
    /// The fuel's own moisture, kg water per kg fuel.
    pub moisture: f32,
    /// Green fuel's own moisture, which it dries back to after rain (0 for dead fuel).
    pub green_moisture: f32,
    /// Ignition temperature, °C.
    pub ignition_c: f32,
    /// Heat absorbed toward ignition, J/m².
    pub heat: f32,
    /// Flame intensity 0..1.
    pub burn: f32,
    /// Glowing coals 0..1.
    pub glow: f32,
    /// Temperature above ambient, °C.
    pub temp: f32,
    /// How charred the ground is, 0..1.
    pub scorch: f32,
    /// Ground height relative to the tile's `base_y`, meters.
    pub ground_y: f32,
    /// Surface wetness 0..1 (rain, puddles), sampled from `SurfaceLayers`.
    pub wet: f32,
    /// Seconds after burning out before the fuel regrows (0 = never).
    pub regrow_secs: f32,
    /// Seconds since this cell burnt out.
    pub burnt_for: f32,
    /// Heat release this step, W/m².
    pub hrr: f32,
    /// Heat arriving from outside the field (burning objects, explosions), W/m².
    pub external: f32,
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            kind: FuelKind::None,
            load: 0.0,
            fuel: 0.0,
            moisture: 0.0,
            green_moisture: 0.0,
            ignition_c: 900.0,
            heat: 0.0,
            burn: 0.0,
            glow: 0.0,
            temp: 0.0,
            scorch: 0.0,
            ground_y: 0.0,
            wet: 0.0,
            regrow_secs: 0.0,
            burnt_for: 0.0,
            hrr: 0.0,
            external: 0.0,
        }
    }
}

/// What a cell is doing, derived from its numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellState {
    /// No fuel (rock, gravel, water).
    Bare,
    Intact,
    Burning,
    /// Flames out, coals glowing.
    Smoldering,
    Burnt,
}

impl Cell {
    pub fn from_fuel(fuel: CellFuel, ground_y: f32) -> Self {
        Self {
            kind: if fuel.burns() {
                fuel.kind
            } else {
                FuelKind::None
            },
            load: fuel.load_kg_m2,
            fuel: fuel.load_kg_m2,
            moisture: fuel.moisture,
            green_moisture: if fuel.moisture >= LIVE_MOISTURE {
                fuel.moisture
            } else {
                0.0
            },
            ignition_c: fuel.ignition_c,
            regrow_secs: fuel.regrow_secs,
            ground_y,
            ..Default::default()
        }
    }

    pub fn state(&self) -> CellState {
        if self.burn > 0.01 {
            CellState::Burning
        } else if self.glow > 0.01 {
            CellState::Smoldering
        } else if self.load <= 0.0 || self.kind == FuelKind::None {
            CellState::Bare
        } else if self.fuel < self.load * 0.5 {
            CellState::Burnt
        } else {
            CellState::Intact
        }
    }

    pub fn is_burning(&self) -> bool {
        self.burn > 0.01
    }

    /// Can still catch fire.
    pub fn is_intact(&self) -> bool {
        self.kind != FuelKind::None && self.burn <= 0.0 && self.fuel >= self.load * 0.5
    }

    /// Rain (mm/h) soaks the fuel; dry weather dries it toward `emc`, the moisture dead fuel
    /// settles at in the air (green fuel keeps its own).
    pub fn weather(&mut self, rain_mm_h: f32, emc: f32, dt: f32) {
        if rain_mm_h > 0.0 {
            self.moisture += rain_mm_h / 3600.0 * 0.15 / self.load.max(0.05) * dt;
            self.moisture = self.moisture.min(3.0);
            return;
        }
        let dry = emc.max(self.green_moisture);
        if self.moisture > dry {
            self.moisture += (dry - self.moisture) * (dt / 1800.0);
        }
    }

    /// Fuel moisture including surface water.
    pub fn effective_moisture(&self) -> f32 {
        self.moisture + self.wet * 1.2
    }

    /// Heat needed to dry and ignite this cell, J/m².
    pub fn ignition_energy(&self, ambient_c: f32) -> f32 {
        let dt = (self.ignition_c - ambient_c).max(50.0);
        self.fuel * (FUEL_SPECIFIC_HEAT * dt + self.effective_moisture() * LATENT_HEAT)
    }

    /// Rothermel's moisture damping: 1 for bone-dry fuel, 0 at the moisture of extinction.
    pub fn moisture_damping(&self) -> f32 {
        let mx = self.kind.behavior().extinction_moisture;
        if mx <= 0.0 {
            return 0.0;
        }
        let r = (self.effective_moisture() / mx).clamp(0.0, 1.0);
        (1.0 - 2.59 * r + 5.11 * r * r - 3.52 * r * r * r).clamp(0.0, 1.0)
    }

    /// Seconds this cell's fuel flames at full intensity: its kind's, or for spilled petrol
    /// as long as the puddle takes to burn off at a pool fire's rate.
    pub fn burn_secs(&self) -> f32 {
        match self.kind {
            FuelKind::Accelerant => (self.load / ACCELERANT_BURN_RATE).max(0.5),
            k => k.behavior().burn_secs,
        }
    }

    /// Heat released in flames per kg of this cell's fuel, J.
    pub fn flame_heat_j_kg(&self) -> f32 {
        let heat = match self.kind {
            FuelKind::Accelerant => ACCELERANT_HEAT,
            _ => HEAT_OF_COMBUSTION,
        };
        heat * COMBUSTION_EFFICIENCY
    }

    /// Flaming heat release at full intensity, W/m².
    pub fn peak_hrr(&self) -> f32 {
        self.load / self.burn_secs().max(0.1) * self.flame_heat_j_kg()
    }

    /// Start flaming now if the fuel can carry fire. Returns whether it ignited.
    pub fn ignite(&mut self) -> bool {
        if !self.is_intact() || self.moisture_damping() <= 0.05 {
            return false;
        }
        self.burn = self.burn.max(0.25);
        self.heat = 0.0;
        true
    }

    /// Flame length, meters.
    pub fn flame_length(&self) -> f32 {
        let b = self.kind.behavior();
        // Tallest at the front where the fuel is fresh, dying down behind it.
        let left = (self.fuel / self.load.max(1e-3)).clamp(0.0, 1.0);
        b.flame_m
            * self.burn.sqrt()
            * (self.load / 0.35).clamp(0.3, 3.0).powf(0.46)
            * (0.2 + 0.8 * left.sqrt())
    }
}

/// A tile of cells.
#[derive(Debug, Clone)]
pub struct Tile {
    pub key: IVec2,
    /// World height that cell `ground_y` values are relative to.
    pub base_y: f64,
    pub cells: Vec<Cell>,
    /// Cells flaming after the last step.
    pub burning: u32,
    /// Anything to simulate (flames, coals, heat, regrowth).
    pub active: bool,
    /// Bumped whenever cells change in a way that shows (for GPU uploads).
    pub version: u64,
    /// Heat release of the tile, W.
    pub hrr_w: f64,
    /// Steps it has been simulated (a tile far from everyone keeps its cells as they are),
    /// and a number no other tile ever had: with `version`, readers can tell its cells are
    /// exactly as they last saw them.
    pub steps: u64,
    pub serial: u64,
    /// Kernel used for this tile in the last step (depends on the local wind).
    kernel: Vec<f32>,
    /// The wind, slope and constants `kernel` was built for.
    kernel_for: Option<(Vec2, Vec2, SpreadParams)>,
    /// The ground's slope under the tile ([`ground_slope`]), worked out once its cells' ground
    /// heights are set; `None` after they change.
    slope: Option<Vec2>,
    /// Some cell got [`FireField::add_external`] heat since the tile last stepped (cleared with
    /// the cells' `external`), so growing doesn't scan every tile's cells for it.
    heated: bool,
}

fn next_serial() -> u64 {
    static SERIAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    SERIAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl Tile {
    pub fn cell(&self, local: IVec2) -> &Cell {
        &self.cells[(local.y * TILE + local.x) as usize]
    }

    pub fn cell_mut(&mut self, local: IVec2) -> &mut Cell {
        &mut self.cells[(local.y * TILE + local.x) as usize]
    }
}

/// Environment for one simulation step.
pub struct StepInput<'a> {
    pub dt: f32,
    /// Air temperature, °C.
    pub ambient_c: f32,
    /// Precipitation, mm/hour (rain soaks fuel).
    pub rain_mm_h: f32,
    /// Relative humidity 0..1 (sets how far fuel dries).
    pub humidity: f32,
    /// Wind at a world point, m/s.
    pub wind: &'a (dyn Fn(DVec3) -> Vec3 + Sync),
    /// Surface wetness 0..1 at a world point.
    pub wetness: &'a (dyn Fn(DVec3) -> f32 + Sync),
    pub params: SpreadParams,
    /// Only tiles whose center is this close to a focus simulate (meters); `None` = all.
    pub near: Option<&'a (dyn Fn(DVec3) -> bool + Sync)>,
}

/// Totals after a step.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FieldStats {
    pub tiles: u32,
    pub active_tiles: u32,
    pub burning_cells: u32,
    /// Area in flames, m².
    pub burning_m2: f32,
    /// Total heat release, MW.
    pub hrr_mw: f32,
}

/// The sparse fire field. See the [module docs](self).
#[derive(Debug, Clone, bevy_ecs::prelude::Resource)]
pub struct FireField {
    /// Cell size, meters.
    pub cell_m: f32,
    /// World X/Z of the minimum corner of cell (0, 0): cell and tile coordinates count from
    /// here. A floating-origin shift moves it (see [`FireField::shift`]), so every cell keeps
    /// its coordinates and its exact place on the ground.
    pub origin: DVec2,
    pub tiles: Vec<Tile>,
    map: HashMap<IVec2, usize>,
    /// Simulated seconds.
    pub time: f64,
    pub steps: u64,
    pub stats: FieldStats,
    /// Most tiles kept; when full, new tiles are not created (fire stops at the edge).
    pub max_tiles: usize,
    /// Most tiles a step makes as the fire walks or objects heat new ground (each asks the
    /// world for a thousand cells' ground and fuel). The rest wait for the next steps, so a
    /// fire that suddenly needs many tiles grows into them over a few frames instead of in one
    /// long one. A fire front crosses a tile in many steps, so it never outruns the budget.
    pub new_tiles_per_step: usize,
    /// What is left of `new_tiles_per_step` this step.
    new_tiles_left: usize,
    /// Tiles objects wanted heated that the budget couldn't make yet: made first next step.
    wanted: Vec<(IVec2, f64)>,
    incoming: Vec<Vec<f32>>,
    /// Cells a rotating shift created where the old field had none: (tile key, cell indices).
    /// They get their fuel from the world at the next step, once the world answers in the new
    /// frame.
    unfueled: Vec<(IVec2, Vec<u16>)>,
    /// Set while [`Self::add_external`] visits its disc, so the tiles it heats are marked.
    marking_heat: bool,
    /// Tiles the fire walks into whose ground the world is answering off the frame
    /// ([`FuelSource::fuel_later`]): key, answer, and the step it was asked. Made at the first
    /// step after the answer lands.
    growing: Vec<(IVec2, FuelAnswer, u64)>,
}

/// A tile's `(fuel, ground height)` per cell, filled off the frame once the world answers.
pub type FuelAnswer = std::sync::Arc<std::sync::OnceLock<Vec<(CellFuel, f64)>>>;

/// Steps after which an answer that never came is asked again (its job died).
const GROW_GIVE_UP_STEPS: u64 = 600;

/// Where the fuel for a new cell comes from: `(fuel, ground height)` at a world X/Z (the `y`
/// of the point is a height hint).
pub trait FuelSource {
    fn fuel_at(&mut self, p: DVec3) -> (CellFuel, f64);

    /// [`fuel_at`](Self::fuel_at) at many points (a tile's worth), into `out` in order. The
    /// world's source asks in parallel: its ground is dear to ask and a tile has a thousand
    /// cells.
    fn fuel_many(&mut self, points: &[DVec3], out: &mut Vec<(CellFuel, f64)>) {
        out.extend(points.iter().map(|p| self.fuel_at(*p)));
    }

    /// [`fuel_many`](Self::fuel_many) off the frame, for a tile the fire walks into: the
    /// answer lands in the returned slot later. `None` (the default) means ask now. A new
    /// tile's thousand ground queries took 25-70 ms in one step at the showcase's fortress
    /// (VM), where the ground's paint is dear to ask.
    fn fuel_later(&mut self, _points: Vec<DVec3>) -> Option<FuelAnswer> {
        None
    }
}

impl<F: FnMut(DVec3) -> (CellFuel, f64)> FuelSource for F {
    fn fuel_at(&mut self, p: DVec3) -> (CellFuel, f64) {
        self(p)
    }
}

impl FireField {
    pub fn new(cell_m: f32) -> Self {
        Self {
            cell_m: cell_m.max(0.05),
            origin: DVec2::ZERO,
            tiles: Vec::new(),
            map: HashMap::new(),
            time: 0.0,
            steps: 0,
            stats: FieldStats::default(),
            max_tiles: 4096,
            new_tiles_per_step: 2,
            new_tiles_left: 2,
            wanted: Vec::new(),
            incoming: Vec::new(),
            unfueled: Vec::new(),
            marking_heat: false,
            growing: Vec::new(),
        }
    }

    /// Global cell coordinates of a world point.
    pub fn cell_coord(&self, p: DVec3) -> IVec2 {
        let c = self.cell_m as f64;
        IVec2::new(
            ((p.x - self.origin.x) / c).floor() as i32,
            ((p.z - self.origin.y) / c).floor() as i32,
        )
    }

    /// Whether every tile under the square `reach` meters round `p` is there, for an ignition
    /// or a splash there. The missing ones are asked for: off the frame where the world can
    /// answer there ([`FuelSource::fuel_later`]; they land at a later step or at
    /// [`Self::land_grown`]), else made now. A tile the field has no room for counts as there
    /// (the ignition just finds no cells in it).
    pub fn ask_tiles(&mut self, p: DVec3, reach: f32, fuel: &mut dyn FuelSource) -> bool {
        let (lo, _) = Self::split(self.cell_coord(p - DVec3::splat(reach as f64)));
        let (hi, _) = Self::split(self.cell_coord(p + DVec3::splat(reach as f64)));
        let mut ready = true;
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let k = IVec2::new(x, y);
                if self.map.contains_key(&k) {
                    continue;
                }
                if self.growing.iter().any(|(g, _, _)| *g == k) {
                    ready = false;
                    continue;
                }
                if self.tiles.len() + self.growing.len() >= self.max_tiles {
                    continue;
                }
                match fuel.fuel_later(self.tile_points(k, p.y + 2.0)) {
                    Some(answer) => {
                        self.growing.push((k, answer, self.steps));
                        ready = false;
                    }
                    None => {
                        self.ensure_tile(k, p.y + 2.0, fuel);
                    }
                }
            }
        }
        ready
    }

    /// Tile key and local cell of global cell coordinates.
    pub fn split(c: IVec2) -> (IVec2, IVec2) {
        let key = IVec2::new(c.x.div_euclid(TILE), c.y.div_euclid(TILE));
        (key, c - key * TILE)
    }

    /// World X/Z of a cell center.
    pub fn cell_center(&self, c: IVec2) -> DVec2 {
        self.origin + (c.as_dvec2() + DVec2::splat(0.5)) * self.cell_m as f64
    }

    /// World X/Z of a tile's minimum corner.
    pub fn tile_origin(&self, key: IVec2) -> DVec2 {
        tile_origin(self.origin, self.cell_m, key)
    }

    /// Tile edge length, meters.
    pub fn tile_size(&self) -> f64 {
        TILE as f64 * self.cell_m as f64
    }

    pub fn tile_index(&self, key: IVec2) -> Option<usize> {
        self.map.get(&key).copied()
    }

    pub fn tile(&self, key: IVec2) -> Option<&Tile> {
        self.map.get(&key).map(|&i| &self.tiles[i])
    }

    /// The cell at a world point, if its tile exists.
    pub fn cell_at(&self, p: DVec3) -> Option<&Cell> {
        let (key, local) = Self::split(self.cell_coord(p));
        self.tile(key).map(|t| t.cell(local))
    }

    /// World position (with ground height) of a cell center.
    pub fn cell_world(&self, tile: &Tile, local: IVec2) -> DVec3 {
        let c = self.cell_center(tile.key * TILE + local);
        DVec3::new(c.x, tile.base_y + tile.cell(local).ground_y as f64, c.y)
    }

    /// Create the tile `key` if it doesn't exist, filling its cells from `fuel`.
    /// Returns its index, or `None` when the tile budget is used up.
    /// `hint_y` is a height near the ground (multi-level terrain returns the first surface at
    /// or below it).
    pub fn ensure_tile(
        &mut self,
        key: IVec2,
        hint_y: f64,
        fuel: &mut dyn FuelSource,
    ) -> Option<usize> {
        if let Some(&i) = self.map.get(&key) {
            return Some(i);
        }
        if self.tiles.len() >= self.max_tiles {
            return None;
        }
        let points = self.tile_points(key, hint_y);
        let mut found = Vec::with_capacity(TILE_CELLS);
        fuel.fuel_many(&points, &mut found);
        Some(self.insert_tile(key, found))
    }

    /// The world points a new tile asks its fuel at, cell centers at height `hint_y`.
    fn tile_points(&self, key: IVec2, hint_y: f64) -> Vec<DVec3> {
        let origin = self.tile_origin(key);
        let cell = self.cell_m as f64;
        let mut points = Vec::with_capacity(TILE_CELLS);
        for y in 0..TILE {
            for x in 0..TILE {
                points.push(DVec3::new(
                    origin.x + (x as f64 + 0.5) * cell,
                    hint_y,
                    origin.y + (y as f64 + 0.5) * cell,
                ));
            }
        }
        points
    }

    /// Make tile `key` from its cells' `(fuel, ground height)` in [`Self::tile_points`] order.
    fn insert_tile(&mut self, key: IVec2, found: Vec<(CellFuel, f64)>) -> usize {
        let base_y = found.iter().map(|(_, h)| *h).fold(f64::INFINITY, f64::min);
        let base_y = if base_y.is_finite() { base_y } else { 0.0 };
        let cells = found
            .into_iter()
            .map(|(f, h)| Cell::from_fuel(f, (h - base_y) as f32))
            .collect();
        let i = self.tiles.len();
        self.tiles.push(Tile {
            key,
            base_y,
            cells,
            burning: 0,
            active: false,
            version: 1,
            hrr_w: 0.0,
            steps: 0,
            serial: next_serial(),
            kernel: vec![0.0; KERNEL_LEN],
            kernel_for: None,
            slope: None,
            heated: false,
        });
        self.map.insert(key, i);
        i
    }

    /// Refill intact (not burning) cells inside `contains` from `fuel`, e.g. after a fuel
    /// patch changed. Returns how many cells changed.
    pub fn refuel(
        &mut self,
        min: DVec2,
        max: DVec2,
        contains: &dyn Fn(DVec3) -> bool,
        fuel: &mut dyn FuelSource,
    ) -> usize {
        self.refill(min, max, contains, fuel, false)
    }

    /// Put out and reset every cell inside `contains` to fresh fuel with no scorch, as if it
    /// never burned. Returns how many cells changed.
    pub fn reset_area(
        &mut self,
        min: DVec2,
        max: DVec2,
        contains: &dyn Fn(DVec3) -> bool,
        fuel: &mut dyn FuelSource,
    ) -> usize {
        self.refill(min, max, contains, fuel, true)
    }

    fn refill(
        &mut self,
        min: DVec2,
        max: DVec2,
        contains: &dyn Fn(DVec3) -> bool,
        fuel: &mut dyn FuelSource,
        reset: bool,
    ) -> usize {
        let cell = self.cell_m as f64;
        let field_origin = self.origin;
        let mut changed = 0;
        for tile in &mut self.tiles {
            let origin = tile_origin(field_origin, self.cell_m, tile.key);
            let size = TILE as f64 * cell;
            if origin.x > max.x
                || origin.y > max.y
                || origin.x + size < min.x
                || origin.y + size < min.y
            {
                continue;
            }
            // The cells to refill, then their fuel asked all at once.
            let mut which = Vec::new();
            let mut points = Vec::new();
            for y in 0..TILE {
                for x in 0..TILE {
                    let p = DVec3::new(
                        origin.x + (x as f64 + 0.5) * cell,
                        tile.base_y + 20.0,
                        origin.y + (y as f64 + 0.5) * cell,
                    );
                    if !contains(p) {
                        continue;
                    }
                    let c = &tile.cells[(y * TILE + x) as usize];
                    if !reset && (c.burn > 0.0 || c.glow > 0.0) {
                        continue;
                    }
                    which.push((y * TILE + x) as usize);
                    points.push(p);
                }
            }
            let mut found = Vec::with_capacity(points.len());
            fuel.fuel_many(&points, &mut found);
            let touched = !which.is_empty();
            for (i, (f, h)) in which.into_iter().zip(found) {
                let c = &mut tile.cells[i];
                let mut next = Cell::from_fuel(f, (h - tile.base_y) as f32);
                next.wet = c.wet;
                if !reset {
                    next.scorch = c.scorch;
                }
                *c = next;
                changed += 1;
            }
            if touched {
                tile.version += 1;
                tile.active = true;
                tile.slope = None;
                tile.kernel_for = None;
            }
        }
        changed
    }

    /// Ignite every cell within `radius` of `p` that can burn. Creates tiles as needed.
    /// Returns how many cells caught.
    pub fn ignite(&mut self, p: DVec3, radius: f32, fuel: &mut dyn FuelSource) -> usize {
        let mut caught = 0;
        self.for_cells_in_disc(p, radius.max(self.cell_m * 0.5), fuel, |c, _| {
            if c.ignite() {
                caught += 1;
            }
        });
        caught
    }

    /// Spill `kg` of petrol round `p` (a Molotov breaking): a ragged puddle about `radius`
    /// meters across, deepest in the middle, and a few splashes flung past its edge. Soaked
    /// cells burn at a pool fire's rate whatever lay there (bare rock and gravel too), and fuel
    /// already there (grass) burns with it. With `lit` (a burning wick) the middle catches at
    /// once and the flames run across the rest of the film within a step or two, as they do
    /// over spilled petrol. `seed` picks the puddle's shape. Returns how many cells it soaked.
    pub fn splash(
        &mut self,
        p: DVec3,
        radius: f32,
        kg: f32,
        seed: u32,
        lit: bool,
        fuel: &mut dyn FuelSource,
    ) -> usize {
        let radius = radius.max(self.cell_m);
        // The puddle's edge wanders in and out with direction (three lobes' worth of sines).
        let s =
            |k: u32| (seed.wrapping_mul(2654435761).wrapping_add(k * 40503) % 6283) as f32 * 1e-3;
        let edge = |a: f32| {
            radius
                * (0.8
                    + 0.14 * (2.0 * a + s(1)).sin()
                    + 0.1 * (3.0 * a + s(2)).sin()
                    + 0.06 * (5.0 * a + s(3)).sin())
        };
        // Splashes: small pools flung out past the edge.
        let drops: Vec<(DVec2, f32)> = (0..5u32)
            .map(|i| {
                let a = s(10 + i) + i as f32 * 1.2566;
                let d = edge(a) * (1.15 + 0.35 * (s(20 + i) / std::f32::consts::TAU));
                let r = (radius * 0.18).max(self.cell_m * 0.75);
                (
                    DVec2::new(p.x, p.z) + DVec2::new(a.cos() as f64, a.sin() as f64) * d as f64,
                    r,
                )
            })
            .collect();
        let reach = radius * 1.6 + self.cell_m;
        let lo = self.cell_coord(p - DVec3::splat(reach as f64));
        let hi = self.cell_coord(p + DVec3::splat(reach as f64));
        let mut wet: Vec<(IVec2, f32, f32)> = Vec::new();
        for cy in lo.y..=hi.y {
            for cx in lo.x..=hi.x {
                let c = IVec2::new(cx, cy);
                let at = self.cell_center(c) - DVec2::new(p.x, p.z);
                let d = at.length() as f32;
                let e = edge(at.y.atan2(at.x) as f32);
                let mut w = (1.0 - (d / e).powi(2)).max(0.0);
                for (center, r) in &drops {
                    let dd = (self.cell_center(c) - *center).length() as f32;
                    w = w.max(0.45 * (1.0 - (dd / r).powi(2)).max(0.0));
                }
                if w > 0.0 {
                    wet.push((c, w, d / e));
                }
            }
        }
        let area = self.cell_m * self.cell_m;
        let total: f32 = wet.iter().map(|(_, w, _)| w * area).sum();
        if total <= 0.0 {
            return 0;
        }
        let per = kg.max(0.0) / total;
        let mut soaked = 0;
        // A small spill (a lantern's oil) may have no cell center within the middle of its
        // puddle: the cell it lands in catches anyway.
        let landed = self.cell_coord(p);
        for (c, w, near) in wet {
            let (key, local) = Self::split(c);
            let Some(i) = self.ensure_tile(key, p.y + 2.0, fuel) else {
                continue;
            };
            let tile = &mut self.tiles[i];
            let cell = tile.cell_mut(local);
            let petrol = w * per;
            // Grass under the petrol burns with it; a burnt or bare cell has only the petrol.
            let under = if cell.is_intact() || cell.is_burning() {
                cell.fuel
            } else {
                0.0
            };
            cell.kind = FuelKind::Accelerant;
            cell.fuel = under + petrol;
            cell.load = cell.fuel;
            cell.moisture = 0.0;
            cell.green_moisture = 0.0;
            cell.ignition_c = 0.0;
            cell.regrow_secs = 0.0;
            cell.burnt_for = 0.0;
            if lit && (near < 0.35 || c == landed) {
                cell.burn = cell.burn.max(0.25);
                cell.heat = 0.0;
            }
            tile.active = true;
            tile.version += 1;
            soaked += 1;
        }
        soaked
    }

    /// Add heat (J/m²) to cells within `radius` of `p`, fading to zero at the edge.
    pub fn add_heat(&mut self, p: DVec3, radius: f32, joules_m2: f32, fuel: &mut dyn FuelSource) {
        self.for_cells_in_disc(p, radius.max(self.cell_m * 0.5), fuel, |c, d| {
            let falloff = 1.0 - (d / radius.max(1e-3)).min(1.0);
            if c.is_intact() {
                c.heat += joules_m2 * falloff;
            }
            c.temp = c.temp.max(joules_m2 * falloff / 2000.0);
        });
    }

    /// Soak cells within `radius` with `water_kg_m2` of water and douse flames.
    pub fn extinguish(&mut self, p: DVec3, radius: f32, water_kg_m2: f32) -> usize {
        let mut doused = 0;
        let r = radius.max(self.cell_m * 0.5);
        let mut none = |_p: DVec3| (CellFuel::NONE, 0.0);
        self.for_cells_in_disc_existing(p, r, &mut none, |c, _| {
            let was = c.is_burning() || c.glow > 0.0;
            c.moisture += water_kg_m2 / c.load.max(0.1);
            c.burn = 0.0;
            c.glow *= 0.2;
            c.heat = 0.0;
            c.temp *= 0.3;
            if was {
                doused += 1;
            }
        });
        doused
    }

    fn for_cells_in_disc(
        &mut self,
        p: DVec3,
        radius: f32,
        fuel: &mut dyn FuelSource,
        mut f: impl FnMut(&mut Cell, f32),
    ) {
        self.visit_disc(p, radius, Reach::Make(fuel), &mut f);
    }

    fn for_cells_in_disc_existing(
        &mut self,
        p: DVec3,
        radius: f32,
        _fuel: &mut dyn FuelSource,
        mut f: impl FnMut(&mut Cell, f32),
    ) {
        self.visit_disc(p, radius, Reach::Existing, &mut f);
    }

    fn visit_disc(
        &mut self,
        p: DVec3,
        radius: f32,
        mut reach: Reach,
        f: &mut dyn FnMut(&mut Cell, f32),
    ) {
        let lo = self.cell_coord(p - DVec3::splat(radius as f64));
        let hi = self.cell_coord(p + DVec3::splat(radius as f64));
        let heat = self.marking_heat;
        for cy in lo.y..=hi.y {
            for cx in lo.x..=hi.x {
                let c = IVec2::new(cx, cy);
                let center = self.cell_center(c);
                let d = DVec2::new(center.x - p.x, center.y - p.z).length() as f32;
                if d > radius {
                    continue;
                }
                let (key, local) = Self::split(c);
                let index = match &mut reach {
                    Reach::Make(src) => self.ensure_tile(key, p.y + 2.0, *src),
                    Reach::Budgeted(src) => self.budgeted_tile(key, p.y + 2.0, *src),
                    Reach::Existing => self.tile_index(key),
                };
                let Some(i) = index else { continue };
                let tile = &mut self.tiles[i];
                f(tile.cell_mut(local), d);
                tile.active = true;
                tile.heated |= heat;
                tile.version += 1;
            }
        }
    }

    /// Heat (W/m²) cells around `p` within `radius` are releasing, averaged over the disc.
    pub fn heat_release_around(&self, p: DVec3, radius: f32) -> f32 {
        let r = radius.max(self.cell_m);
        let lo = self.cell_coord(p - DVec3::splat(r as f64));
        let hi = self.cell_coord(p + DVec3::splat(r as f64));
        let mut sum = 0.0;
        let mut n = 0;
        for cy in lo.y..=hi.y {
            for cx in lo.x..=hi.x {
                let c = IVec2::new(cx, cy);
                let center = self.cell_center(c);
                if DVec2::new(center.x - p.x, center.y - p.z).length() as f32 > r {
                    continue;
                }
                n += 1;
                let (key, local) = Self::split(c);
                if let Some(t) = self.tile(key) {
                    sum += t.cell(local).hrr;
                }
            }
        }
        if n == 0 { 0.0 } else { sum / n as f32 }
    }

    /// Add heat from outside (W/m², this step) to cells within `radius` of `p`.
    pub fn add_external(
        &mut self,
        p: DVec3,
        radius: f32,
        watts_m2: f32,
        fuel: &mut dyn FuelSource,
    ) {
        // Within the step's tile budget: a tile it can't make yet is made at the next step and
        // heated from then on.
        let r = radius.max(self.cell_m * 0.5);
        self.marking_heat = watts_m2 > 0.0;
        self.visit_disc(p, r, Reach::Budgeted(fuel), &mut |c, _| {
            c.external += watts_m2;
        });
        self.marking_heat = false;
    }

    /// Advance the field by `input.dt` seconds.
    pub fn step(&mut self, input: &StepInput, fuel: &mut dyn FuelSource) {
        let dt = input.dt;
        if dt <= 0.0 {
            return;
        }
        self.time += dt as f64;
        self.steps += 1;
        self.new_tiles_left = self.new_tiles_per_step;
        {
            let _span = tracing::info_span!("fire refuel").entered();
            self.fuel_unfueled(fuel);
        }

        // Burning tiles bring their neighbors into existence so the fire can walk into them,
        // a few a step (`new_tiles_per_step`); those left out are asked for again next step.
        let grow_span = tracing::info_span!("fire grow").entered();
        self.land_grown();
        let mut grow = Vec::new();
        for t in &self.tiles {
            if t.burning == 0 && !t.heated {
                continue;
            }
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let k = t.key + IVec2::new(dx, dy);
                    if !self.map.contains_key(&k) {
                        grow.push((k, t.base_y + 20.0));
                    }
                }
            }
        }
        grow.sort_by_key(|(k, _)| (k.x, k.y));
        grow.dedup_by_key(|(k, _)| *k);
        // Start somewhere new each step so no side of a big fire waits on the others.
        if !grow.is_empty() {
            let start = (self.steps % grow.len() as u64) as usize;
            grow.rotate_left(start);
        }
        // Tiles objects asked to heat come first: they were waiting already.
        let wanted = std::mem::take(&mut self.wanted);
        for (k, hint_y) in wanted.into_iter().chain(grow) {
            if self.map.contains_key(&k) {
                continue;
            }
            let center = self.tile_origin(k) + DVec2::splat(self.tile_size() * 0.5);
            if let Some(near) = input.near
                && !near(DVec3::new(center.x, 0.0, center.y))
            {
                continue;
            }
            if self.new_tiles_left == 0 {
                break;
            }
            if self.growing.iter().any(|(g, _, _)| *g == k) {
                continue;
            }
            // Off the frame when the world can answer there, a few tiles at a time.
            if self.growing.len() < 4 * self.new_tiles_per_step.max(1)
                && self.tiles.len() + self.growing.len() < self.max_tiles
                && let Some(answer) = fuel.fuel_later(self.tile_points(k, hint_y))
            {
                self.new_tiles_left -= 1;
                self.growing.push((k, answer, self.steps));
                continue;
            }
            if let Some(i) = self.budgeted_tile(k, hint_y, fuel) {
                self.tiles[i].active = true;
            }
        }
        drop(grow_span);

        // Which tiles run: active ones, and every neighbor of a burning tile.
        let n = self.tiles.len();
        let mut process = vec![false; n];
        for (i, t) in self.tiles.iter().enumerate() {
            if !t.active {
                continue;
            }
            let center = self.tile_origin(t.key) + DVec2::splat(self.tile_size() * 0.5);
            if let Some(near) = input.near
                && !near(DVec3::new(center.x, t.base_y, center.y))
            {
                continue;
            }
            process[i] = true;
            if t.burning > 0 {
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        if let Some(&j) = self.map.get(&(t.key + IVec2::new(dx, dy))) {
                            process[j] = true;
                        }
                    }
                }
            }
        }

        // Kernels from the local wind (2 m above the ground at the tile center).
        let kernel_span = tracing::info_span!("fire kernels").entered();
        let cell = self.cell_m;
        let field_origin = self.origin;
        {
            // Only the tiles that run, and each rebuilt only once the wind has moved on: the
            // pool's chunks went over every tile, and a thread waiting in a compute scope runs
            // other systems' tasks meanwhile (2.8 ms a frame at the fortress, VM).
            let mut running: Vec<&mut Tile> = self
                .tiles
                .iter_mut()
                .zip(&process)
                .filter_map(|(t, &p)| p.then_some(t))
                .collect();
            let params = input.params;
            engine_core::tasks::par_chunks_mut(&mut running, 16, |_, chunk| {
                for t in chunk.iter_mut() {
                    let half = TILE as f64 * cell as f64 * 0.5;
                    let c = tile_origin(field_origin, cell, t.key) + DVec2::splat(half);
                    let w = (input.wind)(DVec3::new(c.x, t.base_y + 2.0, c.y));
                    let wind = Vec2::new(w.x, w.z);
                    // The ground under a tile only changes when its cells are refuelled.
                    let slope = *t.slope.get_or_insert_with(|| ground_slope(&t.cells, cell));
                    let same = t.kernel_for.is_some_and(|(w0, s0, p0)| {
                        w0.distance(wind) < KERNEL_WIND_STEP && s0 == slope && p0 == params
                    });
                    if !same {
                        build_kernel(&mut t.kernel, wind, slope, cell, &params);
                        t.kernel_for = Some((wind, slope, params));
                    }
                }
            });
        }

        drop(kernel_span);

        // Gather incoming heat for every processed tile (reads neighbors, writes scratch).
        let spread_span = tracing::info_span!("fire spread").entered();
        self.incoming.resize_with(n, Vec::new);
        {
            let tiles = &self.tiles;
            let map = &self.map;
            let process = &process;
            engine_core::tasks::par_chunks_mut(&mut self.incoming, 4, |chunk_index, chunk| {
                let mut padded = vec![0.0f32; (PADDED * PADDED) as usize];
                for (k, incoming) in chunk.iter_mut().enumerate() {
                    let i = chunk_index * 4 + k;
                    if !process[i] {
                        continue;
                    }
                    incoming.resize(TILE_CELLS, 0.0);
                    gather_tile(tiles, map, i, &mut padded, incoming, input.params.transfer);
                }
            });
        }

        // Update cells.
        {
            let incoming = &self.incoming;
            let process = &process;
            let map = &self.map;
            let _ = map;
            engine_core::tasks::par_chunks_mut(&mut self.tiles, 4, |chunk_index, chunk| {
                for (k, tile) in chunk.iter_mut().enumerate() {
                    let i = chunk_index * 4 + k;
                    if !process[i] {
                        continue;
                    }
                    tile.steps += 1;
                    tile.heated = false;
                    update_tile(tile, &incoming[i], input, cell, field_origin);
                }
            });
        }

        drop(spread_span);

        // Stats.
        let mut stats = FieldStats {
            tiles: self.tiles.len() as u32,
            ..Default::default()
        };
        let area = cell * cell;
        for t in &self.tiles {
            if t.active {
                stats.active_tiles += 1;
            }
            stats.burning_cells += t.burning;
            stats.hrr_mw += (t.hrr_w / 1e6) as f32;
        }
        stats.burning_m2 = stats.burning_cells as f32 * area;
        self.stats = stats;
    }

    /// Iterate cells in tiles that intersect the disc around `p`, with their world position.
    pub fn cells_near(&self, p: DVec3, radius: f64) -> impl Iterator<Item = (DVec3, &Cell)> {
        let size = self.tile_size();
        let cell = self.cell_m as f64;
        let (field_origin, cell_m) = (self.origin, self.cell_m);
        self.tiles
            .iter()
            .filter(move |t| {
                let o = tile_origin(field_origin, cell_m, t.key);
                let c = o + DVec2::splat(size * 0.5);
                (DVec2::new(p.x, p.z) - c).length() < radius + size
            })
            .flat_map(move |t| {
                let o = tile_origin(field_origin, cell_m, t.key);
                t.cells.iter().enumerate().map(move |(i, c)| {
                    let x = (i as i32 % TILE) as f64;
                    let y = (i as i32 / TILE) as f64;
                    (
                        DVec3::new(
                            o.x + (x + 0.5) * cell,
                            t.base_y + c.ground_y as f64,
                            o.y + (y + 0.5) * cell,
                        ),
                        c,
                    )
                })
            })
    }

    /// Drop tiles with nothing left to show or simulate (no fire, coals, scorch or regrowth),
    /// keeping memory proportional to what has burned. Cheap; call now and then.
    pub fn prune(&mut self) {
        let mut keep: Vec<bool> = self
            .tiles
            .iter()
            .map(|t| {
                t.active
                    || t.burning > 0
                    || t.cells
                        .iter()
                        .any(|c| c.scorch > 0.0 || c.glow > 0.0 || c.temp > 1.0 || c.heat > 0.0)
            })
            .collect();
        // The tiles around a burning or heated one stay: the next step would only make them
        // again (asking the world for 1,024 cells' fuel each, the fortress's grass fire spent
        // ~25 ms a step for seconds after every prune remaking them).
        for t in &self.tiles {
            if t.burning == 0 && !t.heated {
                continue;
            }
            for dy in -1..=1 {
                for dx in -1..=1 {
                    if let Some(&j) = self.map.get(&(t.key + IVec2::new(dx, dy))) {
                        keep[j] = true;
                    }
                }
            }
        }
        if keep.iter().all(|k| *k) {
            return;
        }
        let mut i = 0;
        self.tiles.retain(|_| {
            let k = keep[i];
            i += 1;
            k
        });
        self.map.clear();
        for (i, t) in self.tiles.iter().enumerate() {
            self.map.insert(t.key, i);
        }
        self.incoming.clear();
    }

    /// Move the field into a new reference frame (see [`WorldShift`]).
    ///
    /// A translation moves [`FireField::origin`] and every tile's `base_y`: cells keep their
    /// coordinates and land exactly where the ground they burn on went, whatever the distance.
    /// A rotation resamples every tile into the new frame (each new cell takes the nearest old
    /// one; a quarter turn about +Y maps cells onto cells), keeping burning tiles and those
    /// nearest `focus` (old frame) first should the turned field need more than `max_tiles`.
    /// New cells the old field didn't cover get their fuel from the world at the next
    /// [`FireField::step`], when the world answers in the new frame.
    pub fn shift(&mut self, s: &WorldShift, focus: Option<DVec3>) {
        // Answers asked in the old frame would land at the old heights: ask again.
        self.growing.clear();
        if s.is_translation_only() {
            self.origin += DVec2::new(s.translation.x, s.translation.z);
            for t in &mut self.tiles {
                t.base_y += s.translation.y;
                t.version += 1;
            }
        } else {
            self.rotate(s, focus);
        }
    }

    fn rotate(&mut self, s: &WorldShift, focus: Option<DVec3>) {
        let budget = self.max_tiles.max(self.tiles.len());
        let mut old = std::mem::replace(self, FireField::new(self.cell_m));
        self.max_tiles = old.max_tiles;
        self.new_tiles_per_step = old.new_tiles_per_step;
        self.time = old.time;
        self.steps = old.steps;
        self.stats = old.stats;
        // Where the old origin went (at height 0), so a quarter turn about +Y maps the old
        // cells onto new ones.
        let o = s.point(DVec3::new(old.origin.x, 0.0, old.origin.y));
        self.origin = DVec2::new(o.x, o.z);
        // Burning tiles first, then the ones nearest the focus.
        let size = old.tile_size();
        let center_of = |t: &Tile| {
            let c = old.tile_origin(t.key) + DVec2::splat(size * 0.5);
            DVec3::new(c.x, t.base_y, c.y)
        };
        let mut order: Vec<(bool, f64, usize)> = old
            .tiles
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let d = focus.map_or(0.0, |f| center_of(t).distance_squared(f));
                (t.burning == 0, d, i)
            })
            .collect();
        order.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
        let version = old.tiles.iter().map(|t| t.version).sum::<u64>() + 1;

        // New tiles under construction: each cell's state and world height, once filled.
        let mut keys: Vec<IVec2> = Vec::new();
        let mut building: HashMap<IVec2, Vec<Option<(Cell, f64)>>> = HashMap::new();
        for &(_, _, i) in &order {
            let t = &old.tiles[i];
            let o = old.tile_origin(t.key);
            // The tile's footprint in the new frame.
            let mut lo = DVec2::splat(f64::INFINITY);
            let mut hi = DVec2::splat(f64::NEG_INFINITY);
            for (a, b) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                let p = s.point(DVec3::new(o.x + a * size, t.base_y, o.y + b * size));
                lo = lo.min(DVec2::new(p.x, p.z));
                hi = hi.max(DVec2::new(p.x, p.z));
            }
            let y = s.point(center_of(t)).y;
            let c0 = self.cell_coord(DVec3::new(lo.x, 0.0, lo.y));
            let c1 = self.cell_coord(DVec3::new(hi.x, 0.0, hi.y));
            for cy in c0.y..=c1.y {
                for cx in c0.x..=c1.x {
                    let c = IVec2::new(cx, cy);
                    let center = self.cell_center(c);
                    let back = s.inverse_point(DVec3::new(center.x, y, center.y));
                    let (key, local) = Self::split(old.cell_coord(back));
                    if key != t.key {
                        continue;
                    }
                    let (new_key, new_local) = Self::split(c);
                    let cells = match building.entry(new_key) {
                        Entry::Occupied(e) => e.into_mut(),
                        Entry::Vacant(e) if keys.len() < budget => {
                            keys.push(new_key);
                            e.insert(vec![None; TILE_CELLS])
                        }
                        Entry::Vacant(_) => continue,
                    };
                    let height = s.point(old.cell_world(t, local)).y;
                    cells[(new_local.y * TILE + new_local.x) as usize] =
                        Some((*t.cell(local), height));
                }
            }
        }

        let area = (self.cell_m * self.cell_m) as f64;
        for key in keys {
            let Some(built) = building.remove(&key) else {
                continue;
            };
            let base_y = built
                .iter()
                .flatten()
                .map(|(_, h)| *h)
                .fold(f64::INFINITY, f64::min);
            if !base_y.is_finite() {
                continue;
            }
            let mut missing = Vec::new();
            let cells: Vec<Cell> = built
                .into_iter()
                .enumerate()
                .map(|(i, c)| match c {
                    Some((cell, h)) => Cell {
                        ground_y: (h - base_y) as f32,
                        ..cell
                    },
                    None => {
                        missing.push(i as u16);
                        Cell::default()
                    }
                })
                .collect();
            if !missing.is_empty() {
                self.unfueled.push((key, missing));
            }
            self.map.insert(key, self.tiles.len());
            self.tiles.push(Tile {
                key,
                base_y,
                burning: cells.iter().filter(|c| c.is_burning()).count() as u32,
                hrr_w: cells.iter().map(|c| c.hrr as f64 * area).sum(),
                cells,
                active: true,
                version,
                steps: 0,
                serial: next_serial(),
                kernel: vec![0.0; KERNEL_LEN],
                kernel_for: None,
                slope: None,
                heated: false,
            });
        }
        // Cells still owed fuel from an earlier turn are owed it where they went.
        for (key, list) in std::mem::take(&mut old.unfueled) {
            let Some(t) = old.tile(key) else { continue };
            for i in list {
                let local = IVec2::new(i as i32 % TILE, i as i32 / TILE);
                let p = s.point(old.cell_world(t, local));
                let (new_key, new_local) = Self::split(self.cell_coord(p));
                if self.tile_index(new_key).is_none() {
                    continue;
                }
                let idx = (new_local.y * TILE + new_local.x) as u16;
                match self.unfueled.iter_mut().find(|(k, _)| *k == new_key) {
                    Some((_, cells)) if !cells.contains(&idx) => cells.push(idx),
                    Some(_) => {}
                    None => self.unfueled.push((new_key, vec![idx])),
                }
            }
        }
    }

    /// Give cells a rotating shift created their fuel and ground height from the world: a
    /// tile's worth of cells per tile of the step's budget, asked all at once; the rest at the
    /// next steps.
    fn fuel_unfueled(&mut self, fuel: &mut dyn FuelSource) {
        let mut cells_left = self.new_tiles_per_step.max(1) * TILE_CELLS;
        let cell = self.cell_m as f64;
        let mut points = Vec::new();
        let mut found = Vec::new();
        let mut owed = std::mem::take(&mut self.unfueled).into_iter();
        for (key, mut list) in owed.by_ref() {
            let Some(i) = self.tile_index(key) else {
                continue;
            };
            let rest = list.split_off(list.len().min(cells_left));
            cells_left -= list.len();
            let o = self.tile_origin(key);
            let tile = &mut self.tiles[i];
            points.clear();
            points.extend(list.iter().map(|&idx| {
                let (x, y) = ((idx as i32 % TILE) as f64, (idx as i32 / TILE) as f64);
                DVec3::new(
                    o.x + (x + 0.5) * cell,
                    tile.base_y + 20.0,
                    o.y + (y + 0.5) * cell,
                )
            }));
            found.clear();
            fuel.fuel_many(&points, &mut found);
            for (&idx, &(f, h)) in list.iter().zip(&found) {
                tile.cells[idx as usize] = Cell::from_fuel(f, (h - tile.base_y) as f32);
            }
            tile.active = true;
            tile.version += 1;
            tile.slope = None;
            tile.kernel_for = None;
            if !rest.is_empty() {
                self.unfueled.push((key, rest));
            }
            if cells_left == 0 {
                break;
            }
        }
        self.unfueled.extend(owed);
    }

    /// Make the tiles whose off-frame answers have landed, in the order they were asked.
    pub(crate) fn land_grown(&mut self) {
        let steps = self.steps;
        for (key, answer, asked) in std::mem::take(&mut self.growing) {
            if self.map.contains_key(&key) {
                continue;
            }
            match answer.get() {
                Some(found) if self.tiles.len() < self.max_tiles => {
                    let i = self.insert_tile(key, found.clone());
                    self.tiles[i].active = true;
                }
                Some(_) => {}
                None if steps.saturating_sub(asked) < GROW_GIVE_UP_STEPS => {
                    self.growing.push((key, answer, asked));
                }
                None => {}
            }
        }
    }

    /// [`ensure_tile`](Self::ensure_tile) within the step's tile budget: a tile the budget
    /// can't make now is remembered and made first at the next step.
    fn budgeted_tile(
        &mut self,
        key: IVec2,
        hint_y: f64,
        fuel: &mut dyn FuelSource,
    ) -> Option<usize> {
        if let Some(&i) = self.map.get(&key) {
            return Some(i);
        }
        if self.new_tiles_left == 0 {
            if !self.wanted.iter().any(|(k, _)| *k == key) {
                self.wanted.push((key, hint_y));
            }
            return None;
        }
        self.new_tiles_left -= 1;
        self.ensure_tile(key, hint_y, fuel)
    }
}

/// Which tiles a disc visit may reach.
enum Reach<'a> {
    /// Makes the tiles it needs.
    Make(&'a mut dyn FuelSource),
    /// Makes them within the step's tile budget.
    Budgeted(&'a mut dyn FuelSource),
    /// Only tiles that exist.
    Existing,
}

/// World X/Z of the minimum corner of tile `key` in a field with origin `field_origin`.
fn tile_origin(field_origin: DVec2, cell_m: f32, key: IVec2) -> DVec2 {
    field_origin + (key * TILE).as_dvec2() * cell_m as f64
}

/// The tilt of a tile's ground (a plane fitted to its cells' heights): rise per meter along
/// world X and Z, pointing uphill.
pub fn ground_slope(cells: &[Cell], cell: f32) -> Vec2 {
    let (mut n, mut sx, mut sz, mut sy) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for (i, c) in cells.iter().enumerate() {
        if c.ground_y.is_finite() {
            n += 1.0;
            sx += (i as i32 % TILE) as f32;
            sz += (i as i32 / TILE) as f32;
            sy += c.ground_y;
        }
    }
    if n < 3.0 {
        return Vec2::ZERO;
    }
    let (mx, mz, my) = (sx / n, sz / n, sy / n);
    let (mut xx, mut zz, mut xz, mut xy, mut zy) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for (i, c) in cells.iter().enumerate() {
        if c.ground_y.is_finite() {
            let x = (i as i32 % TILE) as f32 - mx;
            let z = (i as i32 / TILE) as f32 - mz;
            let y = c.ground_y - my;
            xx += x * x;
            zz += z * z;
            xz += x * z;
            xy += x * y;
            zy += z * y;
        }
    }
    let det = xx * zz - xz * xz;
    if det.abs() < 1e-6 {
        return Vec2::ZERO;
    }
    let g = Vec2::new(zz * xy - xz * zy, xx * zy - xz * xy) / det / cell;
    // Cliffs and overhangs aren't slopes a fire runs up.
    g.clamp_length_max(1.0)
}

/// Fill `kernel` with the share of a burning cell's heat that reaches each offset, for wind
/// `wind` (m/s, world X/Z) on ground tilted by `slope` (rise per meter along X/Z). Offsets are
/// indexed `(dy + REACH) * KERNEL_W + (dx + REACH)` and point from the receiving cell to the
/// burning one.
pub fn build_kernel(kernel: &mut [f32], wind: Vec2, slope: Vec2, cell: f32, p: &SpreadParams) {
    let speed = wind.length();
    let dir = if speed > 1e-3 {
        wind / speed
    } else {
        Vec2::ZERO
    };
    // Normalization: the still-air kernel sums to 1.
    let mut still = 0.0;
    for dy in -REACH..=REACH {
        for dx in -REACH..=REACH {
            if dx == 0 && dy == 0 {
                continue;
            }
            let d = Vec2::new(dx as f32, dy as f32).length() * cell;
            still += (-d / p.reach_m).exp() / d;
        }
    }
    for dy in -REACH..=REACH {
        for dx in -REACH..=REACH {
            let idx = ((dy + REACH) * KERNEL_W + (dx + REACH)) as usize;
            if dx == 0 && dy == 0 {
                kernel[idx] = 0.0;
                continue;
            }
            // From the burning cell (at -offset) toward the receiver: direction = offset.
            let o = Vec2::new(-dx as f32, -dy as f32);
            let d = o.length() * cell;
            let cos = if speed > 1e-3 {
                o.normalize().dot(dir)
            } else {
                0.0
            };
            let down = cos.max(0.0);
            let up = (-cos).max(0.0);
            // Slope toward the receiver, in tens of degrees (negative: downhill).
            let tens = (o.normalize().dot(slope)).atan().to_degrees() / 10.0;
            let reach = p.reach_m
                * (1.0 + p.wind_reach * speed * down)
                * (tens * p.slope_reach).clamp(-2.0, 3.0).exp2();
            let boost = (1.0 + p.wind_boost * speed * down * down)
                * (tens * p.slope_boost).clamp(-2.0, 3.0).exp2();
            let damp = (-p.upwind_damping * speed * up).exp();
            kernel[idx] = (-d / reach).exp() / d * boost * damp / still;
        }
    }
}

fn gather_tile(
    tiles: &[Tile],
    map: &HashMap<IVec2, usize>,
    i: usize,
    padded: &mut [f32],
    incoming: &mut [f32],
    transfer: f32,
) {
    let tile = &tiles[i];
    // `padded` comes in all zeros (each call zeroes what it wrote). The box around the hot
    // cells it holds: only cells whose kernel window reaches into it gather anything.
    let (mut lo, mut hi) = ((PADDED, PADDED), (-1, -1));
    for dy in -1..=1 {
        for dx in -1..=1 {
            let Some(&j) = map.get(&(tile.key + IVec2::new(dx, dy))) else {
                continue;
            };
            let t = &tiles[j];
            if t.burning == 0 && t.hrr_w <= 0.0 {
                continue;
            }
            // Copy the part of tile j that falls inside the padded window.
            for ly in 0..TILE {
                let py = dy * TILE + ly + REACH;
                if !(0..PADDED).contains(&py) {
                    continue;
                }
                for lx in 0..TILE {
                    let px = dx * TILE + lx + REACH;
                    if !(0..PADDED).contains(&px) {
                        continue;
                    }
                    let h = t.cells[(ly * TILE + lx) as usize].hrr;
                    if h > 0.0 {
                        padded[(py * PADDED + px) as usize] = h;
                        lo = (lo.0.min(px), lo.1.min(py));
                        hi = (hi.0.max(px), hi.1.max(py));
                    }
                }
            }
        }
    }
    for (idx, out) in incoming.iter_mut().enumerate() {
        *out = tile.cells[idx].external;
    }
    if hi.0 < 0 {
        return;
    }
    // Cell (lx, ly) reads padded rows ly..=ly + 2 REACH and columns lx..=lx + 2 REACH; outside
    // these ranges its window holds only zeros, so it would add exactly nothing.
    let k = &tile.kernel;
    let rows = (lo.1 - 2 * REACH).max(0)..=hi.1.min(TILE - 1);
    let cols = (lo.0 - 2 * REACH).max(0)..=hi.0.min(TILE - 1);
    for ly in rows {
        for lx in cols.clone() {
            let idx = (ly * TILE + lx) as usize;
            if !tile.cells[idx].is_intact() {
                continue;
            }
            let mut q = 0.0;
            for ky in 0..KERNEL_W {
                let row = ((ly + ky) * PADDED + lx) as usize;
                let krow = (ky * KERNEL_W) as usize;
                for kx in 0..KERNEL_W as usize {
                    q += padded[row + kx] * k[krow + kx];
                }
            }
            incoming[idx] += q * transfer;
        }
    }
    // Leave it zeroed for the next tile.
    for py in lo.1..=hi.1 {
        let row = (py * PADDED) as usize;
        padded[row + lo.0 as usize..=row + hi.0 as usize].fill(0.0);
    }
}

fn update_tile(
    tile: &mut Tile,
    incoming: &[f32],
    input: &StepInput,
    cell_m: f32,
    field_origin: DVec2,
) {
    let dt = input.dt;
    let ambient = input.ambient_c;
    // Equilibrium moisture of dead fuel: drier in dry air.
    let emc = 0.03 + 0.17 * input.humidity.clamp(0.0, 1.0);
    let rain = input.rain_mm_h.max(0.0);
    let mut burning = 0;
    let mut hrr_sum = 0.0f64;
    let mut changed = false;
    let mut any_active = false;
    let origin = tile_origin(field_origin, cell_m, tile.key);
    let area = cell_m * cell_m;
    let cooling = input.params.cooling;
    for (idx, c) in tile.cells.iter_mut().enumerate() {
        let q = incoming.get(idx).copied().unwrap_or(0.0);
        c.external = 0.0;
        if c.kind == FuelKind::None {
            if c.temp > 0.5 || c.glow > 0.0 {
                c.temp *= (-dt / 6.0).exp();
                c.glow = (c.glow - dt / 10.0).max(0.0);
                any_active = true;
                changed = true;
            } else if c.temp != 0.0 {
                c.temp = 0.0;
            }
            c.hrr = 0.0;
            continue;
        }
        let b = c.kind.behavior();
        // Surface wetness from rain and puddles, sampled where something happens.
        if c.burn > 0.0 || q > 0.0 || c.heat > 0.0 || rain > 0.0 || c.glow > 0.0 {
            let x = (idx as i32 % TILE) as f64;
            let y = (idx as i32 / TILE) as f64;
            let p = DVec3::new(
                origin.x + (x + 0.5) * cell_m as f64,
                tile.base_y + c.ground_y as f64,
                origin.y + (y + 0.5) * cell_m as f64,
            );
            c.wet = (input.wetness)(p).clamp(0.0, 1.0);
        }
        c.weather(rain, emc, dt);

        if c.burn > 0.0 {
            any_active = true;
            changed = true;
            let damping = c.moisture_damping();
            let flaming = c.fuel > c.load * 0.06;
            let target = if flaming { damping } else { 0.0 };
            // Petrol's flames go out the moment the film has burned off: nothing smolders.
            let rate = if target > c.burn {
                2.5
            } else if c.kind == FuelKind::Accelerant {
                8.0
            } else {
                1.5
            };
            c.burn += (target - c.burn) * (rate * dt).min(1.0);
            if c.burn < 0.01 {
                c.burn = 0.0;
            }
            let burn_secs = c.burn_secs();
            let consumed = (c.load / burn_secs * c.burn * dt).min(c.fuel);
            c.fuel -= consumed;
            c.hrr = consumed / dt * c.flame_heat_j_kg();
            // Coals build up while it flames (not under burning petrol: it leaves none).
            c.glow = if c.kind == FuelKind::Accelerant {
                0.0
            } else {
                (c.glow + dt / (burn_secs * 0.5)).min(1.0).max(c.burn * 0.5)
            };
            c.temp = c.temp.max(FLAME_TEMP_C * c.burn);
            c.temp += (FLAME_TEMP_C * c.burn - c.temp) * (dt * 2.0).min(1.0);
            c.scorch = c
                .scorch
                .max(1.0 - c.fuel / c.load.max(1e-3))
                .max(c.burn * 0.3);
            if c.burn > 0.01 {
                burning += 1;
            }
            hrr_sum += c.hrr as f64 * area as f64;
            continue;
        }

        if c.glow > 0.0 {
            any_active = true;
            changed = true;
            // Coals: little heat, no flames; rain and water put them out faster.
            let wet_kill = 1.0 + c.effective_moisture() * 4.0;
            c.glow = (c.glow - dt / b.glow_secs.max(0.1) * wet_kill).max(0.0);
            c.hrr = c.glow * c.peak_hrr() * 0.02;
            c.temp += (300.0 * c.glow - c.temp) * (dt * 0.5).min(1.0);
            c.scorch = c.scorch.max(0.6);
            hrr_sum += c.hrr as f64 * area as f64;
            continue;
        }
        c.hrr = 0.0;

        if !c.is_intact() {
            // Burnt: cool down, then maybe regrow.
            if c.temp > 0.5 {
                c.temp *= (-dt / 8.0).exp();
                any_active = true;
                changed = true;
            } else {
                c.temp = 0.0;
            }
            if c.regrow_secs > 0.0 {
                any_active = true;
                c.burnt_for += dt;
                // Green shoots: the char fades over the second half (in steps, so the
                // renderer's map only refreshes a few times).
                let fade = ((1.0 - c.burnt_for / c.regrow_secs) * 2.0).clamp(0.0, 1.0);
                let fade = (fade * 12.0).ceil() / 12.0;
                if fade < c.scorch {
                    c.scorch = fade;
                    changed = true;
                }
                if c.burnt_for >= c.regrow_secs {
                    c.fuel = c.load;
                    c.scorch = 0.0;
                    c.burnt_for = 0.0;
                    c.heat = 0.0;
                    changed = true;
                }
            }
            continue;
        }

        // Intact fuel: absorb heat, lose some to the air, ignite when there's enough.
        if q > 0.0 || c.heat > 0.0 {
            any_active = true;
            c.heat += q * dt;
            c.heat -= c.heat * (cooling * dt).min(1.0);
            let need = c.ignition_energy(ambient);
            let frac = (c.heat / need.max(1.0)).min(1.0);
            let t = frac * (c.ignition_c - ambient).max(0.0);
            if (t - c.temp).abs() > 5.0 {
                changed = true;
            }
            c.temp = t;
            if c.heat >= need && c.moisture_damping() > 0.05 && c.ignite() {
                burning += 1;
                changed = true;
            }
            if c.heat < 1.0 {
                c.heat = 0.0;
            }
        }
    }
    tile.burning = burning;
    tile.hrr_w = hrr_sum;
    tile.active = any_active || rain > 0.0 && tile.burning > 0;
    if changed {
        tile.version += 1;
    }
}

/// Smoothed 0..1 "how much is going on" for visuals.
pub fn visual_glow(c: &Cell) -> f32 {
    smoothstep(0.0, 1.0, c.glow)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fuel::FuelKind;

    fn pools() {
        engine_core::tasks::init_task_pools();
    }

    fn grass(_p: DVec3) -> (CellFuel, f64) {
        (
            CellFuel {
                kind: FuelKind::Grass,
                load_kg_m2: 0.35,
                moisture: 0.06,
                ignition_c: 300.0,
                regrow_secs: 0.0,
            },
            0.0,
        )
    }

    fn input(wind: Vec3, dt: f32) -> (Box<dyn Fn(DVec3) -> Vec3 + Sync>, f32) {
        (Box::new(move |_| wind), dt)
    }

    /// Farthest burning-or-burnt distance from `origin` along `dir`.
    fn front(field: &FireField, origin: DVec3, dir: DVec3) -> f64 {
        field
            .cells_near(origin, 200.0)
            .filter(|(_, c)| {
                matches!(
                    c.state(),
                    CellState::Burning | CellState::Smoldering | CellState::Burnt
                )
            })
            .map(|(p, _)| (p - origin).dot(dir))
            .fold(0.0, f64::max)
    }

    /// Ignite a line across the wind and measure the head and back spread rates (m/s).
    fn spread_rates(wind_speed: f32, secs: f32) -> (f64, f64) {
        spread_rates_with(wind_speed, secs, SpreadParams::default())
    }

    fn spread_rates_with(wind_speed: f32, secs: f32, params: SpreadParams) -> (f64, f64) {
        spread_rates_on(wind_speed, secs, params, 0.0)
    }

    /// Like `spread_rates_with`, on grass that climbs toward +X at `slope_deg` (the head runs
    /// uphill, the back downhill; negative runs the head downhill).
    fn spread_rates_on(
        wind_speed: f32,
        secs: f32,
        params: SpreadParams,
        slope_deg: f64,
    ) -> (f64, f64) {
        pools();
        let mut field = FireField::new(0.5);
        let rise = slope_deg.to_radians().tan();
        let mut fuel = move |p: DVec3| (grass(p).0, p.x * rise);
        let (wind, dt) = input(Vec3::new(wind_speed, 0.0, 0.0), 0.05);
        let wet = |_p: DVec3| 0.0;
        let step = StepInput {
            dt,
            ambient_c: 20.0,
            rain_mm_h: 0.0,
            humidity: 0.3,
            wind: wind.as_ref(),
            wetness: &wet,
            params,
            near: None,
        };
        for z in -10..=10 {
            field.ignite(DVec3::new(0.0, 0.0, z as f64), 0.8, &mut fuel);
        }
        // Let the fire establish, then measure.
        let warm = (4.0 / dt) as usize;
        for _ in 0..warm {
            field.step(&step, &mut fuel);
        }
        let h0 = front(&field, DVec3::ZERO, DVec3::X);
        let b0 = front(&field, DVec3::ZERO, -DVec3::X);
        let n = (secs / dt) as usize;
        for _ in 0..n {
            field.step(&step, &mut fuel);
        }
        let h1 = front(&field, DVec3::ZERO, DVec3::X);
        let b1 = front(&field, DVec3::ZERO, -DVec3::X);
        ((h1 - h0) / secs as f64, (b1 - b0) / secs as f64)
    }

    #[test]
    #[ignore]
    fn calibrate() {
        for transfer in [0.2, 0.3, 0.45] {
            for cooling in [0.03, 0.06] {
                for (boost, reach_m) in [(1.0, 0.35), (2.5, 0.35), (1.0, 0.6), (2.5, 0.6)] {
                    let p = SpreadParams {
                        transfer,
                        cooling,
                        wind_boost: boost,
                        reach_m,
                        ..Default::default()
                    };
                    let a = spread_rates_with(0.0, 20.0, p);
                    let b = spread_rates_with(3.0, 10.0, p);
                    let c = spread_rates_with(10.0, 5.0, p);
                    eprintln!(
                        "t {transfer} c {cooling} b {boost} r {reach_m}: {:.3}/{:.3} {:.3}/{:.3} {:.3}/{:.3}",
                        a.0, a.1, b.0, b.1, c.0, c.1
                    );
                }
            }
        }
    }

    #[test]
    fn spread_matches_grassland_rates() {
        let (still, still_back) = spread_rates(0.0, 30.0);
        let (light, light_back) = spread_rates(3.0, 12.0);
        let (strong, strong_back) = spread_rates(10.0, 6.0);
        eprintln!(
            "still {still:.3}/{still_back:.3}  3 m/s {light:.3}/{light_back:.3}  10 m/s {strong:.3}/{strong_back:.3}"
        );
        assert!((0.01..0.15).contains(&still), "still air: {still} m/s");
        assert!((still_back - still).abs() < 0.05, "still air is symmetric");
        assert!((0.25..1.0).contains(&light), "3 m/s wind: {light} m/s");
        assert!((1.0..3.0).contains(&strong), "10 m/s wind: {strong} m/s");
        assert!(
            light_back < light * 0.25,
            "backing fire: {light_back} vs {light}"
        );
        assert!(
            strong_back < strong * 0.15,
            "backing fire: {strong_back} vs {strong}"
        );
    }

    #[test]
    #[ignore]
    fn calibrate_calm() {
        for (transfer, cooling) in [(0.2, 0.036), (0.2, 0.033), (0.2, 0.03)] {
            let p = SpreadParams {
                transfer,
                cooling,
                ..Default::default()
            };
            let calm = spread_rates_with(0.0, 120.0, p);
            let calm_early = spread_rates_with(0.0, 30.0, p);
            let light = spread_rates_with(3.0, 12.0, p);
            let strong = spread_rates_with(10.0, 6.0, p);
            let slope = spread_rates_on(0.0, 40.0, p, 20.0);
            eprintln!(
                "t {transfer} c {cooling}: calm {:.4}/{:.4} (30 s {:.4}) 3 m/s {:.3}/{:.3} 10 m/s {:.3}/{:.3} 20° {:.3}/{:.3}",
                calm.0,
                calm.1,
                calm_early.0,
                light.0,
                light.1,
                strong.0,
                strong.1,
                slope.0,
                slope.1
            );
        }
    }

    #[test]
    #[ignore]
    fn calibrate_slope() {
        for (reach, boost) in [(0.0, 0.0), (1.0, 0.0), (0.5, 0.5), (0.3, 1.0), (0.4, 1.2)] {
            let p = SpreadParams {
                slope_reach: reach,
                slope_boost: boost,
                ..Default::default()
            };
            let still: Vec<_> = [0.0, 10.0, 20.0, 30.0]
                .map(|deg| spread_rates_on(0.0, 60.0, p, deg))
                .into();
            let windy: Vec<_> = [-20.0, -10.0, 0.0, 10.0, 20.0]
                .map(|deg| spread_rates_on(3.0, 12.0, p, deg).0)
                .into();
            let strong: Vec<_> = [-10.0, 0.0, 10.0]
                .map(|deg| spread_rates_on(10.0, 6.0, p, deg).0)
                .into();
            eprintln!(
                "reach {reach} boost {boost}: still {:.3?}  3 m/s -20..20° {:.3?}  10 m/s -10..10° {:.3?}",
                still, windy, strong
            );
        }
    }

    #[test]
    fn fire_runs_uphill_and_slows_downhill() {
        let p = SpreadParams::default();
        let rate = |deg: f64| spread_rates_on(3.0, 12.0, p, deg).0;
        let (flat, up10, up20, down10, down20) =
            (rate(0.0), rate(10.0), rate(20.0), rate(-10.0), rate(-20.0));
        eprintln!(
            "3 m/s: flat {flat:.3}, uphill {up10:.3} at 10° {up20:.3} at 20°, \
             downhill {down10:.3} at 10° {down20:.3} at 20°"
        );
        // McArthur: a grass fire about doubles its speed for every 10° upslope and halves it
        // for every 10° down.
        assert!(
            (1.5..2.5).contains(&(up10 / flat)),
            "10° up: {up10} vs {flat}"
        );
        assert!(
            (2.5..4.5).contains(&(up20 / flat)),
            "20° up: {up20} vs {flat}"
        );
        assert!(
            (0.3..0.7).contains(&(down10 / flat)),
            "10° down: {down10} vs {flat}"
        );
        assert!(down20 < down10, "20° down: {down20} vs {down10}");
        // In still air a slope alone drives the fire up it, and it barely backs down.
        let (up, back) = spread_rates_on(0.0, 30.0, p, 15.0);
        assert!(up > 0.1, "still air, 15° up: {up} m/s");
        assert!(back < up * 0.2, "still air, 15° down: {back} vs {up} m/s");
    }

    #[test]
    fn a_tilted_tile_measures_its_slope() {
        let cell = 0.5;
        let cells: Vec<Cell> = (0..TILE_CELLS as i32)
            .map(|i| {
                let (x, z) = ((i % TILE) as f32 * cell, (i / TILE) as f32 * cell);
                Cell::from_fuel(CellFuel::NONE, 0.3 * x - 0.1 * z)
            })
            .collect();
        let g = ground_slope(&cells, cell);
        assert!((g - Vec2::new(0.3, -0.1)).length() < 1e-3, "{g}");
        let flat = vec![Cell::from_fuel(CellFuel::NONE, 2.0); TILE_CELLS];
        assert_eq!(ground_slope(&flat, cell), Vec2::ZERO);
    }

    #[test]
    fn green_grass_stays_green_and_dead_grass_dries() {
        let cell = |moisture| {
            Cell::from_fuel(
                CellFuel {
                    moisture,
                    ..grass(DVec3::ZERO).0
                },
                0.0,
            )
        };
        let (mut green, mut cured) = (cell(1.0), cell(0.06));
        // An hour of rain soaks both...
        for _ in 0..3600 {
            green.weather(4.0, 0.08, 1.0);
            cured.weather(4.0, 0.08, 1.0);
        }
        assert!(cured.moisture > 0.5 && green.moisture > 1.5);
        // ... then three dry hours: the cured grass dries out and burns again; the green grass
        // goes back to how green it was and still won't.
        for _ in 0..3 * 3600 {
            green.weather(0.0, 0.08, 1.0);
            cured.weather(0.0, 0.08, 1.0);
        }
        assert!(cured.moisture < 0.12 && cured.moisture_damping() > 0.3);
        assert!(
            (green.moisture - 1.0).abs() < 0.05,
            "green: {}",
            green.moisture
        );
        assert!(green.moisture_damping() < 0.01);
        let mut lit = green;
        assert!(!lit.ignite());
    }

    #[test]
    fn firebreak_and_wet_fuel_stop_the_fire() {
        pools();
        let mut field = FireField::new(0.5);
        // Dry grass, a 4 m gravel break at x in [10, 14), then grass again.
        let mut fuel = |p: DVec3| {
            if (10.0..14.0).contains(&p.x) || p.x < -1.0 {
                (CellFuel::NONE, 0.0)
            } else if p.z > 6.0 {
                // A soaked strip on the other side.
                let mut g = grass(p).0;
                g.moisture = 0.6;
                (g, 0.0)
            } else {
                grass(p)
            }
        };
        let wind = |_p: DVec3| Vec3::new(4.0, 0.0, 0.0);
        let wet = |_p: DVec3| 0.0;
        let step = StepInput {
            dt: 0.05,
            ambient_c: 20.0,
            rain_mm_h: 0.0,
            humidity: 0.3,
            wind: &wind,
            wetness: &wet,
            params: SpreadParams::default(),
            near: None,
        };
        for z in -4..=4 {
            field.ignite(DVec3::new(0.0, 0.0, z as f64), 0.8, &mut fuel);
        }
        // The soaked strip doesn't even light.
        assert_eq!(field.ignite(DVec3::new(2.0, 0.0, 8.0), 0.5, &mut fuel), 0);
        for _ in 0..(60.0 / 0.05) as usize {
            field.step(&step, &mut fuel);
        }
        let reached = front(&field, DVec3::ZERO, DVec3::X);
        assert!(reached > 8.0, "fire should reach the break, got {reached}");
        assert!(reached < 14.0, "fire jumped the 4 m break: {reached}");
        let wet_burnt = field
            .cells_near(DVec3::ZERO, 50.0)
            .filter(|(p, c)| p.z > 7.0 && c.state() == CellState::Burnt)
            .count();
        assert_eq!(wet_burnt, 0, "soaked grass burned");
    }

    /// A Molotov: on bare gravel it burns by itself for several seconds and goes out, leaving
    /// a black stain; on dry grass it lights the meadow round it.
    #[test]
    fn a_molotov_burns_on_bare_ground_and_lights_grass() {
        pools();
        let calm = |_p: DVec3| Vec3::ZERO;
        let wet = |_p: DVec3| 0.0;
        let step = StepInput {
            dt: 0.05,
            ambient_c: 20.0,
            rain_mm_h: 0.0,
            humidity: 0.3,
            wind: &calm,
            wetness: &wet,
            params: SpreadParams::default(),
            near: None,
        };
        let burning = |f: &FireField| {
            f.cells_near(DVec3::ZERO, 10.0)
                .filter(|(_, c)| c.is_burning())
                .count()
        };

        // Bare gravel.
        let mut field = FireField::new(0.5);
        let mut bare = |_p: DVec3| (CellFuel::NONE, 0.0);
        let soaked = field.splash(DVec3::ZERO, 1.8, 0.75, 7, true, &mut bare);
        assert!((25..200).contains(&soaked), "{soaked} cells soaked");
        let mut lit_at = None;
        let mut out_at = None;
        for i in 0..(20.0 / 0.05) as usize {
            field.step(&step, &mut bare);
            let n = burning(&field);
            let t = i as f32 * 0.05;
            if lit_at.is_none() && n * 10 >= soaked * 8 {
                lit_at = Some(t);
            }
            if lit_at.is_some() && out_at.is_none() && n == 0 {
                out_at = Some(t);
            }
        }
        let lit_at = lit_at.expect("the flames run over the puddle");
        assert!(
            lit_at < 1.0,
            "the whole puddle catches within a second: {lit_at}"
        );
        let out_at = out_at.expect("it burns out on bare ground");
        assert!(
            (3.0..15.0).contains(&out_at),
            "burns several seconds: {out_at}"
        );
        let stain = field.cell_at(DVec3::ZERO).unwrap().scorch;
        assert!(stain > 0.9, "a black stain where it burnt: {stain}");

        // Dry grass: the meadow round it catches.
        let mut field = FireField::new(0.5);
        let mut fuel = grass;
        field.splash(DVec3::ZERO, 1.8, 0.75, 7, true, &mut fuel);
        // Grass creeps out slowly in still air (a few cm/s): give it half a minute.
        for _ in 0..(30.0 / 0.05) as usize {
            field.step(&step, &mut fuel);
        }
        let reached = front(&field, DVec3::ZERO, DVec3::X);
        assert!(reached > 3.5, "the grass round the puddle burns: {reached}");
    }

    #[test]
    fn a_big_fire_grows_its_new_tiles_a_few_a_step() {
        pools();
        let mut field = FireField::new(0.5);
        field.new_tiles_per_step = 3;
        let asked = std::cell::Cell::new(0usize);
        let mut fuel = |p: DVec3| {
            asked.set(asked.get() + 1);
            grass(p)
        };
        let wind = |_p: DVec3| Vec3::ZERO;
        let wet = |_p: DVec3| 0.0;
        let step = StepInput {
            dt: 0.05,
            ambient_c: 20.0,
            rain_mm_h: 0.0,
            humidity: 0.3,
            wind: &wind,
            wetness: &wet,
            params: SpreadParams::default(),
            near: None,
        };
        // A 3×3-tile blaze lit at once (lighting makes its tiles straight away): its ring of
        // 16 neighbors comes a few tiles a step, each step asking the ground for at most three
        // tiles' cells.
        let size = field.tile_size();
        for ty in 0..3 {
            for tx in 0..3 {
                let c = DVec3::new((tx as f64 + 0.5) * size, 0.0, (ty as f64 + 0.5) * size);
                field.ignite(c, 1.0, &mut fuel);
            }
        }
        assert_eq!(field.tiles.len(), 9);
        let mut steps = 0;
        while field.tiles.len() < 25 {
            asked.set(0);
            field.step(&step, &mut fuel);
            assert!(
                asked.get() <= 3 * TILE_CELLS,
                "{} cells in one step",
                asked.get()
            );
            steps += 1;
            assert!(steps < 10, "the ring should be made within a few steps");
        }
        // One step to count the burning cells, then 16 tiles at 3 a step.
        assert_eq!(steps, 7);

        // An object heating ground with no tile yet heats it once the budget allows.
        let far = DVec3::new(10.5 * size, 0.0, 10.5 * size);
        field.new_tiles_left = 0;
        field.add_external(far, 1.0, 5e4, &mut fuel);
        assert!(field.cell_at(far).is_none(), "made past the budget");
        field.step(&step, &mut fuel);
        assert!(
            field.cell_at(far).is_some(),
            "the wanted tile comes first next step"
        );
    }

    /// Grass that answers new tiles later, through slots the test fills.
    struct LaterGrass {
        asked_now: usize,
        slots: Vec<(Vec<DVec3>, FuelAnswer)>,
    }

    impl FuelSource for LaterGrass {
        fn fuel_at(&mut self, p: DVec3) -> (CellFuel, f64) {
            self.asked_now += 1;
            grass(p)
        }

        fn fuel_later(&mut self, points: Vec<DVec3>) -> Option<FuelAnswer> {
            let answer = FuelAnswer::default();
            self.slots.push((points, answer.clone()));
            Some(answer)
        }
    }

    #[test]
    fn tiles_a_fire_walks_into_are_made_once_the_world_answers() {
        let mut field = FireField::new(0.5);
        let mut fuel = LaterGrass {
            asked_now: 0,
            slots: Vec::new(),
        };
        let wind = |_p: DVec3| Vec3::ZERO;
        let wet = |_p: DVec3| 0.0;
        let step = StepInput {
            dt: 0.05,
            ambient_c: 20.0,
            rain_mm_h: 0.0,
            humidity: 0.3,
            wind: &wind,
            wetness: &wet,
            params: SpreadParams::default(),
            near: None,
        };
        field.ignite(DVec3::splat(1.0), 1.0, &mut fuel);
        assert_eq!(field.tiles.len(), 1);
        for _ in 0..3 {
            fuel.asked_now = 0;
            field.step(&step, &mut fuel);
            assert_eq!(fuel.asked_now, 0, "no ground asked on the frame");
        }
        // Two tiles a step were asked for, none made before an answer.
        assert_eq!(field.tiles.len(), 1);
        let asked: Vec<IVec2> = field.growing.iter().map(|(k, _, _)| *k).collect();
        // (The first step only counts the flames.)
        assert_eq!(asked.len(), 4, "asked {asked:?}");
        // The world answers the first two: they are made at the next step.
        for (points, answer) in fuel.slots.drain(..2) {
            let found = points.iter().map(|p| grass(*p)).collect();
            answer.set(found).unwrap();
        }
        field.step(&step, &mut fuel);
        assert_eq!(field.tiles.len(), 3);
        assert!(field.tile_index(asked[0]).is_some() && field.tile_index(asked[1]).is_some());
        // A world shift drops the answers asked in the old frame.
        field.shift(&WorldShift::translate(DVec3::new(64.0, 0.0, 0.0)), None);
        assert!(field.growing.is_empty());
    }

    #[test]
    fn rain_puts_fire_out() {
        pools();
        let mut field = FireField::new(0.5);
        let mut fuel = grass;
        let wind = |_p: DVec3| Vec3::new(2.0, 0.0, 0.0);
        let wet = |_p: DVec3| 0.0;
        let mut step = StepInput {
            dt: 0.05,
            ambient_c: 20.0,
            rain_mm_h: 0.0,
            humidity: 0.3,
            wind: &wind,
            wetness: &wet,
            params: SpreadParams::default(),
            near: None,
        };
        field.ignite(DVec3::ZERO, 2.0, &mut fuel);
        for _ in 0..100 {
            field.step(&step, &mut fuel);
        }
        assert!(field.stats.burning_cells > 10);
        step.rain_mm_h = 40.0;
        for _ in 0..(120.0 / 0.05) as usize {
            field.step(&step, &mut fuel);
        }
        assert_eq!(field.stats.burning_cells, 0, "{:?}", field.stats);
    }

    #[test]
    fn fire_burns_out_and_regrows() {
        pools();
        let mut field = FireField::new(0.5);
        let mut fuel = |p: DVec3| {
            let (mut f, h) = grass(p);
            f.regrow_secs = 20.0;
            if p.x.abs() > 3.0 || p.z.abs() > 3.0 {
                (CellFuel::NONE, h)
            } else {
                (f, h)
            }
        };
        let wind = |_p: DVec3| Vec3::ZERO;
        let wet = |_p: DVec3| 0.0;
        let step = StepInput {
            dt: 0.1,
            ambient_c: 20.0,
            rain_mm_h: 0.0,
            humidity: 0.3,
            wind: &wind,
            wetness: &wet,
            params: SpreadParams::default(),
            near: None,
        };
        field.ignite(DVec3::ZERO, 3.0, &mut fuel);
        for _ in 0..200 {
            field.step(&step, &mut fuel);
        }
        let c = *field.cell_at(DVec3::new(0.2, 0.0, 0.2)).unwrap();
        assert_eq!(c.state(), CellState::Burnt, "{c:?}");
        assert!(c.scorch > 0.9);
        for _ in 0..250 {
            field.step(&step, &mut fuel);
        }
        let c = *field.cell_at(DVec3::new(0.2, 0.0, 0.2)).unwrap();
        assert_eq!(c.state(), CellState::Intact, "{c:?}");
        assert_eq!(c.scorch, 0.0);
    }

    #[test]
    fn heat_alone_ignites_dry_fuel() {
        pools();
        let mut field = FireField::new(0.5);
        let mut fuel = grass;
        let need = field
            .ensure_tile(IVec2::ZERO, 0.0, &mut fuel)
            .map(|i| field.tiles[i].cells[0].ignition_energy(20.0));
        field.add_heat(
            DVec3::new(4.0, 0.0, 4.0),
            1.0,
            need.unwrap() * 3.0,
            &mut fuel,
        );
        let wind = |_p: DVec3| Vec3::ZERO;
        let wet = |_p: DVec3| 0.0;
        let step = StepInput {
            dt: 0.05,
            ambient_c: 20.0,
            rain_mm_h: 0.0,
            humidity: 0.3,
            wind: &wind,
            wetness: &wet,
            params: SpreadParams::default(),
            near: None,
        };
        field.step(&step, &mut fuel);
        assert!(field.stats.burning_cells > 0);
    }
}
