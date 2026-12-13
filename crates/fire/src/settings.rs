//! Tunables for the fire module (one resource, editable at runtime by name: `FireSettings`).

use engine_core::prelude::*;

use crate::field::SpreadParams;

/// Fire simulation and look. Every field can be changed while the game runs
/// (`resource.patch FireSettings {...}`), except `cell_m`, which applies to new games.
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FireSettings {
    pub enabled: bool,
    /// Ground cell size, meters. Smaller is finer and costs more (set before startup).
    pub cell_m: f32,
    /// Simulation steps per second of world time (slow motion slows the fire with the world).
    pub sim_hz: f32,
    /// Fire only simulates within this distance of a `SimulationFocus` (or the camera when
    /// there is none), meters. Farther fires pause until someone comes back.
    pub sim_radius_m: f32,
    /// Whether ground surface materials (grass, leaves, wood) are fuel. Turn off to burn only
    /// inside `FuelPatch`es.
    pub ground_fuel: bool,
    /// Share of a burning cell's heat that preheats its neighbors.
    pub transfer: f32,
    /// Decay length of heat transfer in still air, meters.
    pub reach_m: f32,
    /// How much farther heat reaches downwind, per m/s of wind.
    pub wind_reach: f32,
    /// How much more heat goes downwind, per m/s of wind.
    pub wind_boost: f32,
    /// How quickly spread against the wind dies off, per m/s of wind.
    pub upwind_damping: f32,
    /// Share of absorbed heat lost to the air per second (a weak fire stops at gaps).
    pub cooling: f32,
    /// How much farther heat reaches up a slope, doublings per 10° (halvings down it).
    pub slope_reach: f32,
    /// How much more heat goes up a slope, doublings per 10° (halvings down it). With the
    /// defaults a grass fire about doubles its speed for every 10° upslope; set both to 0 to
    /// ignore slope.
    pub slope_boost: f32,
    /// Throw embers that drift downwind and can start spot fires.
    pub embers: bool,
    /// Multiplier on ember production.
    pub ember_rate: f32,
    pub max_embers: u32,
    /// Chance (0..1) that a hot ember landing on dry fuel starts a fire.
    pub spotting: f32,
    /// Damage per second to things standing in full flames (`DamageEvent`, kind Fire).
    pub damage_per_second: f32,
    /// Most point lights fires add to the scene.
    pub max_lights: u32,
    /// Light output per kW of heat release, lumens.
    pub light_lm_per_kw: f32,
    /// Smoke mass per kg of fuel burned (sent as `SmokeEmission`).
    pub smoke_yield: f32,
    /// Most fire tiles (16 m squares) kept in memory.
    pub max_tiles: u32,
    /// Most new fire tiles a step makes (each asks the ground a thousand times); a fire that
    /// needs more grows into them over the next steps instead of in one long frame.
    pub new_tiles_per_step: u32,
    /// Flames and scorch are drawn within this distance of the camera, meters.
    pub view_distance_m: f32,
    /// The compact fires nearest the camera burn as gas in flame volumes (`volume.rs`) instead
    /// of being drawn as flame sprites. Off until Tobias says otherwise: he judged the first
    /// ones worse than the sprites (30 Nov 2026: "overly smooth", "one beam of fire"), they
    /// were redrawn since as thin sheets in separate tongues, and on 1 Dec he chose to keep
    /// them off while the work goes on.
    pub volumes: bool,
    /// Ground fire burns in flame volumes too, where its flames stand over half a meter. Off:
    /// a volume's box is a few meters wide, a front is tens, and a front that is part gas and
    /// part sprites looks worse than one that is all sprites.
    pub volume_ground: bool,
    /// Burning things whose flames are wider than this (their `FlameShape` radius, meters)
    /// keep their sprites: a tree's crown or a roof is too wide for the cells of a volume to
    /// show its flames as finely as sprites do.
    pub volume_widest_m: f32,
    /// Most flame volumes at once (each about 36 MB of video memory at the default grid).
    pub volume_slots: u32,
    /// Cells of a flame volume along x, y, z (whole fours). More is finer and costs more.
    pub volume_grid: [u32; 3],
    /// Fires farther than this from the camera keep their sprites, meters.
    pub volume_range_m: f32,
    /// Pressure passes a step of a flame volume's gas (even): more keeps its billows rounder.
    pub volume_iterations: u32,
    /// Most steps of the march through a flame volume, per pixel.
    pub volume_march_steps: u32,
    /// How bright thick flames are at night, in stops over the picture's white.
    pub volume_brightness_stops: f32,
    /// How far the picture folds the gas sideways into swaying, licking sheets, 0 (the
    /// smooth gas of the grid alone, cut at its glowing edge) .. 1.
    pub volume_detail: f32,
    /// How hard hot gas rises (m/s² for gas twice as hot as the air).
    pub volume_buoyancy: f32,
    /// How much of the eddies the grid would smear away is put back.
    pub volume_swirl: f32,
    /// How hard flames gust sideways, m/s².
    pub volume_gusts: f32,
    /// How fast a wood fire's flames come and go: the clock of the gusts and of how hard
    /// each crack in the wood blows (a crack never moves: a flame's foot stays where it is).
    /// At 1 a crack swells and dies down within a second or two and the fire changes shape
    /// almost every frame (restless next to the sprite flames); at 0.3 it takes several
    /// seconds and the fire holds its shape from frame to frame as well as the sprites do;
    /// at 0 every crack blows steadily.
    pub volume_pace: f32,
    /// How much of the wind (as measured over the fire) the gas in a flame volume feels: the
    /// air down among the flames moves slower than the wind above them.
    pub volume_wind: f32,
}

impl Default for FireSettings {
    fn default() -> Self {
        let s = SpreadParams::default();
        Self {
            enabled: true,
            cell_m: 0.5,
            sim_hz: 20.0,
            sim_radius_m: 800.0,
            ground_fuel: true,
            transfer: s.transfer,
            reach_m: s.reach_m,
            wind_reach: s.wind_reach,
            wind_boost: s.wind_boost,
            upwind_damping: s.upwind_damping,
            cooling: s.cooling,
            slope_reach: s.slope_reach,
            slope_boost: s.slope_boost,
            embers: true,
            ember_rate: 1.0,
            max_embers: 3000,
            spotting: 0.08,
            damage_per_second: 25.0,
            max_lights: 8,
            light_lm_per_kw: 30.0,
            smoke_yield: 0.025,
            max_tiles: 4096,
            new_tiles_per_step: 2,
            view_distance_m: 1500.0,
            volumes: false,
            volume_ground: false,
            volume_widest_m: 1.0,
            volume_slots: 3,
            volume_grid: [88, 88, 88],
            volume_range_m: 60.0,
            volume_iterations: 10,
            volume_march_steps: 384,
            volume_brightness_stops: 2.3,
            volume_detail: 1.0,
            volume_buoyancy: 4.4,
            volume_swirl: 4.5,
            volume_gusts: 2.4,
            volume_pace: 0.3,
            volume_wind: 0.5,
        }
    }
}

impl FireSettings {
    pub fn spread(&self) -> SpreadParams {
        SpreadParams {
            transfer: self.transfer,
            reach_m: self.reach_m,
            wind_reach: self.wind_reach,
            wind_boost: self.wind_boost,
            upwind_damping: self.upwind_damping,
            cooling: self.cooling,
            slope_reach: self.slope_reach,
            slope_boost: self.slope_boost,
        }
    }
}
