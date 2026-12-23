//! The weather simulation: fronts that carry one kind of weather across the map, the cloud
//! map they paint, and the air at the player (temperature, dew point, pressure, wind, rain).
//!
//! Weather changes the way it does outside: when you ask for a storm, a front forms upwind
//! and travels toward the player. You see the towers on the horizon first, the wind picks up
//! as the gust front arrives, then the rain starts. Everything reads from one function,
//! [`WeatherSim::regime_at`], so the clouds you see, the rain that falls and the numbers in
//! [`WeatherState`] always agree.

use engine_core::math::noise::fbm2;
use engine_core::math::{DQuat, DVec2, DVec3, Rng, Vec2, Vec3, damp, smoothstep};
use engine_core::prelude::*;
use engine_world::{FocusPoints, PrecipitationKind, WeatherState, WorldShift};

use crate::cells::StormCell;
use crate::climate::{self, Climate};
use crate::presets::{DUST_HEAD, Regime, WeatherPreset, cloud_thickness_m, dust_extinction};

/// What the weather should do. Edit it (or call `weather.set`) to change the weather;
/// [`WeatherState`] is the simulated result and is overwritten every step.
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Weather {
    /// The weather to move toward. Changing it sends a front across the sky.
    pub preset: WeatherPreset,
    /// Game seconds until a new preset has fully arrived at the player (0 = instantly).
    pub transition_s: f32,
    /// Game seconds the change itself takes where the player stands, once the front is
    /// there: the last part of `transition_s`. `None` = a third of it (a front whose two
    /// kinds of weather mix over 12 km). All of `transition_s` (the most): the new weather
    /// eases in from the first moment, with no edge crossing the sky. A storm's squall line
    /// keeps its own size and passes at the front's speed whatever this is.
    pub change_s: Option<f32>,
    /// Pick new weather on its own when the current weather has run its course (and the
    /// forecast queue is empty).
    pub auto: bool,
    /// Average game minutes one kind of weather lasts in auto mode.
    pub mean_duration_min: f32,
    /// Upcoming changes, applied in order (`weather.forecast`).
    pub forecast: Vec<ForecastStep>,
    /// Weather runs this many times faster than game time (time-lapse; 1 = real).
    pub time_scale: f32,
    /// Direction the prevailing wind blows from, degrees: 0 north (+Z), 90 east (−X),
    /// 180 south, 270 west (+X). Fronts arrive from here.
    pub wind_from_deg: f32,
    /// Seed for clouds, gusts and auto weather.
    pub seed: u64,
    /// Values set by hand over whatever weather is in (`weather.tune`, a weather panel).
    pub tweaks: WeatherTweaks,
    /// A storm front leads with a squall line: a wall of towers a few kilometers deep with a
    /// shelf cloud under its face and the hardest rain right behind it. Off = the storm
    /// arrives as an even deck.
    pub squall_lines: bool,
}

/// Hand-set weather values. Each one set holds everywhere, over the presets and fronts; the
/// rest follow the weather.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherTweaks {
    /// Fraction of the sky covered by cloud, 0..1.
    pub cloud_cover: Option<f32>,
    /// Cloud shape: 0 flat sheet, 0.5 heaps, 1 towering storm clouds.
    pub cloud_type: Option<f32>,
    /// Rain or snow under a full cover, mm of water per hour.
    pub precipitation_mm_h: Option<f32>,
    /// Wind 10 m above the ground, m/s.
    pub wind_speed_m_s: Option<f32>,
    /// Air temperature at the player, °C.
    pub temperature_c: Option<f32>,
    /// Ground fog, 0..1.
    pub fog: Option<f32>,
    /// Relative humidity of the air at the day's mean temperature, 0..1 (it still rises
    /// toward dawn and falls in the afternoon).
    pub humidity: Option<f32>,
    /// Dust in the air, 0 clear .. 1 a sandstorm.
    pub dust: Option<f32>,
}

impl WeatherTweaks {
    fn apply(&self, r: &mut Regime) {
        if let Some(v) = self.cloud_cover {
            r.cloud_cover = v.clamp(0.0, 1.0);
        }
        if let Some(v) = self.cloud_type {
            r.cloud_type = v.clamp(0.0, 1.0);
        }
        if let Some(v) = self.precipitation_mm_h {
            r.precipitation_mm_h = v.max(0.0);
        }
        if let Some(v) = self.wind_speed_m_s {
            r.wind_speed = v.max(0.0);
        }
        if let Some(v) = self.fog {
            r.fog = v.clamp(0.0, 1.0);
        }
        if let Some(v) = self.humidity {
            r.humidity = v.clamp(0.05, 1.0);
        }
        if let Some(v) = self.dust {
            r.dust = v.clamp(0.0, 1.0);
        }
        if self.temperature_c.is_some() {
            // The temperature is set where the air's target is worked out (see `step`).
            r.temperature_cap_c = f32::INFINITY;
        }
    }
}

impl Default for Weather {
    fn default() -> Self {
        Self {
            preset: WeatherPreset::PartlyCloudy,
            transition_s: 600.0,
            change_s: None,
            auto: false,
            mean_duration_min: 40.0,
            forecast: Vec::new(),
            time_scale: 1.0,
            wind_from_deg: 250.0,
            seed: 7,
            tweaks: WeatherTweaks::default(),
            squall_lines: true,
        }
    }
}

/// One queued weather change.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ForecastStep {
    pub preset: WeatherPreset,
    /// Game seconds after the previous step started before this one begins.
    pub after_s: f32,
    /// How long this change takes to arrive, game seconds.
    pub transition_s: f32,
}

impl Default for ForecastStep {
    fn default() -> Self {
        Self {
            preset: WeatherPreset::Clear,
            after_s: 600.0,
            transition_s: 600.0,
        }
    }
}

/// A moving boundary between two kinds of weather.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Front {
    pub preset: WeatherPreset,
    pub to: Regime,
    /// A point on the front line when it formed (pattern X/Z, see [`WeatherFrame`]).
    pub origin: DVec2,
    /// Direction it moves (unit, pattern X/Z).
    pub dir: Vec2,
    /// Speed, m/s of weather time.
    pub speed: f32,
    /// Weather time when it formed, seconds.
    pub start_s: f64,
    /// Half the width of the zone where the two kinds of weather mix, meters.
    pub half_width_m: f32,
}

impl Front {
    /// How much the new weather has taken over at `p` (pattern X/Z) at weather time `t`:
    /// 0 = not yet, 1 = fully.
    pub fn weight(&self, p: DVec2, t: f64) -> f32 {
        let traveled = self.speed as f64 * (t - self.start_s).max(0.0);
        let s = (p - self.origin).dot(self.dir.as_dvec2());
        smoothstep(-self.half_width_m, self.half_width_m, (traveled - s) as f32)
    }

    fn traveled(&self, t: f64) -> f64 {
        self.speed as f64 * (t - self.start_s).max(0.0)
    }

    /// How far the middle of the mix zone is past `p` (pattern X/Z), meters: negative while
    /// the front is still on its way there.
    fn past(&self, p: DVec2, t: f64) -> f32 {
        (self.traveled(t) - (p - self.origin).dot(self.dir.as_dvec2())) as f32
    }

    /// How much `p` (pattern X/Z) stands in the front's squall line, 0..1: a storm front
    /// leads with a wall of towers a few kilometers deep, the heavy rain right behind its
    /// face. 0 for fronts that carry no storm.
    pub fn line(&self, p: DVec2, t: f64) -> f32 {
        if self.to.storm <= LINE_STORM {
            return 0.0;
        }
        let off = (self.past(p, t) - LINE_AT_M).abs() / LINE_HALF_M;
        (1.0 - smoothstep(0.55, 1.0, off)) * smoothstep(LINE_STORM, 0.8, self.to.storm)
    }

    /// How far `p` (pattern X/Z) is ahead of the face of the squall line's wall, meters
    /// (negative: under the wall or behind it).
    fn ahead_of_line(&self, p: DVec2, t: f64) -> f32 {
        LINE_AT_M - LINE_HALF_M * LINE_FACE - self.past(p, t)
    }

    /// The squall line's gust front at `p` (pattern X/Z), 0..1: the wind rises in the last
    /// kilometer and a half before the wall's face, hits hardest as the shelf cloud passes
    /// overhead and eases over the next few kilometers.
    pub fn line_gust(&self, p: DVec2, t: f64) -> f32 {
        if self.to.storm <= LINE_STORM {
            return 0.0;
        }
        let ahead = self.ahead_of_line(p, t);
        (1.0 - smoothstep(0.0, 1500.0, ahead))
            * (1.0 - smoothstep(0.0, 4000.0, -ahead))
            * self.to.storm
    }

    /// Whether the front leads with a wall of dust: it brings a sandstorm's worth of it.
    fn has_dust_wall(&self) -> bool {
        self.to.dust > DUST_WALL
    }

    /// How far `p` (pattern X/Z) is ahead of the face of the front's dust wall, meters
    /// (negative: inside the dust). The wall stands at the leading edge of the mix zone:
    /// the dust comes first and the wind behind it builds over the zone.
    fn ahead_of_dust(&self, p: DVec2, t: f64) -> f32 {
        -self.half_width_m - self.past(p, t)
    }

    /// How much of the front's dust has arrived at `p` (pattern X/Z), 0..1. A front that
    /// brings a sandstorm has a face: all of its dust within [`DUST_RISE_M`] behind it,
    /// where every other part of its weather takes the whole mix zone. Dust settling out
    /// behind a front that brings clear air goes with the rest of the weather.
    fn dust_arrived(&self, p: DVec2, t: f64) -> f32 {
        if self.has_dust_wall() {
            smoothstep(0.0, DUST_RISE_M, -self.ahead_of_dust(p, t))
        } else {
            self.weight(p, t)
        }
    }

    /// How much denser than the storm's body the dust at `p` (pattern X/Z) is: the head of
    /// a dust wall, its first two kilometers, is the thickest of it ([`DUST_HEAD`]).
    fn dust_head(&self, p: DVec2, t: f64) -> f32 {
        if !self.has_dust_wall() {
            return 1.0;
        }
        let behind = -self.ahead_of_dust(p, t);
        1.0 + (DUST_HEAD - 1.0)
            * smoothstep(0.0, DUST_RISE_M, behind)
            * (1.0 - smoothstep(DUST_HEAD_M * 0.4, DUST_HEAD_M, behind))
    }

    /// The dust wall's gust front at `p` (pattern X/Z), 0..1: the wind jumps as the wall
    /// arrives and eases over the next kilometers, while the storm's own wind builds.
    pub fn dust_gust(&self, p: DVec2, t: f64) -> f32 {
        if !self.has_dust_wall() {
            return 0.0;
        }
        let ahead = self.ahead_of_dust(p, t);
        (1.0 - smoothstep(0.0, 600.0, ahead))
            * (1.0 - smoothstep(1000.0, 6000.0, -ahead))
            * self.to.dust
    }

    /// How much the sky at `p` (pattern X/Z) clears ahead of the squall line, 0..1: the
    /// fair-weather heaps die down in the few kilometers before the wall, so it stands free.
    pub fn clear_ahead(&self, p: DVec2, t: f64) -> f32 {
        if self.to.storm <= LINE_STORM {
            return 0.0;
        }
        let ahead = self.ahead_of_line(p, t);
        smoothstep(0.0, 1500.0, ahead)
            * (1.0 - smoothstep(LINE_CLEAR_M * 0.55, LINE_CLEAR_M, ahead))
            * smoothstep(LINE_STORM, 0.8, self.to.storm)
    }
}

/// Where a storm front's squall line stands across its mix zone: its middle this far past the
/// zone's middle (negative: ahead of it), and half its depth, meters.
const LINE_AT_M: f32 = -5000.0;
const LINE_HALF_M: f32 = 2600.0;
/// The wall's face, as a share of the half depth ahead of the line's middle.
const LINE_FACE: f32 = 0.8;
/// Fronts whose weather is stormier than this lead with a squall line.
const LINE_STORM: f32 = 0.3;
/// Rain in the line's core against the storm's own: the first burst is the hardest.
const LINE_RAIN: f32 = 1.6;
/// The sky clears this far ahead of the wall's face, meters, and by this share of its cover.
const LINE_CLEAR_M: f32 = 9000.0;
const LINE_CLEAR: f32 = 0.8;

/// Fronts whose weather is dustier than this lead with a wall of dust.
const DUST_WALL: f32 = 0.3;
/// How far behind a dust wall's face its dust reaches full strength, meters: at a front's
/// 15 to 20 m/s the day goes brown in five seconds.
pub const DUST_RISE_M: f32 = 80.0;
/// How deep a dust wall's head is, meters: the churning front of it, taller and denser than
/// the storm behind.
pub const DUST_HEAD_M: f32 = 3000.0;

/// The dust in the air as it is drawn round a spot: see [`WeatherSim::dust_field`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DustField {
    /// The way the nearest dust front moves (unit, world X/Z).
    pub toward: Vec2,
    /// How far the spot is ahead of that front's face, meters (negative: behind it). With no
    /// front near, far behind one.
    pub ahead_m: f32,
    /// How far behind the face the dust has all arrived, meters.
    pub rise_m: f32,
    /// The dust ahead of the face and behind it ([`Regime::dust`], 0..1).
    pub before: f32,
    pub behind: f32,
    /// How much denser the head right behind the face is than the dust behind it (1: no
    /// wall, the dust changes gently).
    pub head: f32,
}

/// A storm front's squall line as the clouds are drawn round a spot: see
/// [`WeatherSim::squall_line`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SquallLine {
    /// The way the line moves (unit, world X/Z).
    pub toward: Vec2,
    /// How far the spot is ahead of the face of the line's wall of towers, meters
    /// (negative: under the wall or behind it).
    pub ahead_m: f32,
    /// How much of a storm the front carries, 0..1.
    pub strength: f32,
}

/// How far upwind a new front forms, meters (far enough to see it coming).
pub const FRONT_DISTANCE_M: f32 = 30_000.0;
/// The narrowest mix zone a front can be asked to have (half of it), meters.
const FRONT_MIN_HALF_WIDTH_M: f32 = 250.0;
/// A front travels with the wind there is while that blows within about 40 degrees of the
/// direction asked for (the cosine); past that the wind is still turning to a direction just
/// asked for, and the front comes from there.
const FRONT_FOLLOWS_WIND: f32 = 0.77;
/// Fronts are merged into the background once they are this far past where they formed.
const FRONT_DONE_M: f64 = 220_000.0;
const MAX_FRONTS: usize = 4;
/// How far the wind at the tropopause is turned from the wind at the ground, radians.
const ALOFT_VEER_RAD: f32 = 0.35;

/// The weather at one spot of the cloud map.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CloudCell {
    /// Sky covered here, 0..1.
    pub coverage: f32,
    /// Cloud type 0 stratus .. 1 cumulonimbus.
    pub cloud_type: f32,
    /// Rain or snow falling here, mm/h.
    pub precipitation_mm_h: f32,
    /// Extinction multiplier 0..1.
    pub density: f32,
    /// Thunderstorm activity 0..1.
    pub storm: f32,
    /// A thunderstorm's anvil over this spot, 0..1 of a full sheet (cells.rs): ice cloud
    /// under the tropopause, whatever the cloud below it is.
    pub anvil: f32,
    /// How combed out by the wind the anvil is here, 0 firm and thick .. 1 thin fibres.
    pub fibrous: f32,
    /// Mammatus hanging under the anvil here, 0..1.
    pub mammatus: f32,
    /// The share of the rain here that evaporates before it reaches the ground, 0..1.
    pub virga: f32,
}

impl CloudCell {
    /// Take this spot into a squall line `line` (0..1) deep: the wall of towers of the
    /// storm a front carries (`storm`), `vary` (0..1) how tall this stretch of it stands.
    fn join_line(&mut self, line: f32, storm: &Regime, vary: f32) {
        let l = line * (0.7 + 0.3 * vary);
        let toward = |from: f32, to: f32| from + (from.max(to) - from) * l;
        self.coverage = toward(self.coverage, 0.97);
        self.cloud_type = toward(self.cloud_type, storm.cloud_type * (0.82 + 0.18 * vary));
        self.density = toward(self.density, storm.cloud_density);
        let core = smoothstep(0.35, 0.8, l);
        self.precipitation_mm_h = self
            .precipitation_mm_h
            .max(storm.precipitation_mm_h * LINE_RAIN * core);
        self.storm = self.storm.max(storm.storm * core);
    }
}

/// The air at the player, smoothed over time.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Air {
    pub temperature_c: f32,
    pub dew_point_c: f32,
    pub pressure_hpa: f32,
    /// Wind direction it blows toward (unit X/Z) and speed (m/s).
    pub wind_dir: Vec2,
    pub wind_speed: f32,
    pub gustiness: f32,
    /// Cloud base above sea level, meters.
    pub cloud_base_m: f32,
    pub fog: f32,
    /// Dust in the air here, 0..1 ([`Regime::dust`]; a sandstorm's wall arrives at once).
    #[serde(default)]
    pub dust: f32,
    /// What that dust hides per meter at the ground (visibility = 3.912 / this).
    #[serde(default)]
    pub dust_extinction: f32,
}

impl Default for Air {
    fn default() -> Self {
        Self {
            temperature_c: 15.0,
            dew_point_c: 7.0,
            pressure_hpa: 1013.0,
            wind_dir: Vec2::new(0.94, -0.34),
            wind_speed: 4.0,
            gustiness: 0.3,
            cloud_base_m: 1200.0,
            fog: 0.0,
            dust: 0.0,
            dust_extinction: 0.0,
        }
    }
}

/// Where the weather pattern sits in the world. Fronts, the cloud pattern, the wind and the
/// sky's axes live in this frame, which matches the world until the world shifts (a floating
/// origin move or a turned reference frame): then the frame follows, so the clouds and fronts
/// stay over the same ground. `pattern = yaw-rotation · world + offset` (X/Z).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WeatherFrame {
    /// Rotation about +Y from world axes to pattern axes, radians.
    pub yaw: f64,
    /// Pattern X/Z of the world origin.
    pub offset: DVec2,
}

impl WeatherFrame {
    fn turn(yaw: f64, v: DVec2) -> DVec2 {
        let r = DQuat::from_rotation_y(yaw) * DVec3::new(v.x, 0.0, v.y);
        DVec2::new(r.x, r.z)
    }

    /// Pattern X/Z of world X/Z `p`.
    pub fn to_pattern(&self, p: DVec2) -> DVec2 {
        Self::turn(self.yaw, p) + self.offset
    }

    /// World X/Z of pattern X/Z `q`.
    pub fn to_world(&self, q: DVec2) -> DVec2 {
        Self::turn(-self.yaw, q - self.offset)
    }

    /// A pattern-axis direction or velocity in world axes.
    pub fn dir_to_world(&self, v: Vec2) -> Vec2 {
        Self::turn(-self.yaw, v.as_dvec2()).as_vec2()
    }

    /// A pattern-axis 3D direction (sun, moon) in world axes.
    pub fn dir3_to_world(&self, v: Vec3) -> Vec3 {
        (DQuat::from_rotation_y(-self.yaw) * v.as_dvec3()).as_vec3()
    }

    /// The world moved: a point at `p` is now at `s.point(p)`. Keep pattern points where they
    /// were on the ground (only the turn about the vertical counts).
    pub fn follow(&mut self, s: &engine_world::WorldShift) {
        // The turn about the vertical, in full precision (`WorldShift::yaw` is f32).
        let q = s.rotation;
        self.yaw -= 2.0 * q.y.atan2(q.w);
        let t = DVec2::new(s.translation.x, s.translation.z);
        self.offset -= Self::turn(self.yaw, t);
    }
}

/// Simulation state. Read it through `weather.get`; change the weather through [`Weather`].
#[derive(Resource, Debug, Clone)]
pub struct WeatherSim {
    /// The weather everywhere no front has reached.
    pub base: Regime,
    pub base_preset: WeatherPreset,
    /// Fronts in the order they formed (newest last).
    pub fronts: Vec<Front>,
    /// The single thunderstorm cells standing in the sky (cells.rs).
    pub cells: Vec<StormCell>,
    /// Weather time, seconds (game time × `Weather::time_scale`).
    pub time_s: f64,
    /// The preset the last front carries (what `Weather::preset` was when it formed).
    pub target: WeatherPreset,
    /// When auto mode or the forecast next changes the weather (weather time).
    pub next_change_s: f64,
    /// How far the cloud pattern has drifted with the wind, meters (pattern X/Z).
    pub cloud_drift: DVec2,
    /// Where the weather pattern sits in the world.
    pub frame: WeatherFrame,
    pub air: Air,
    /// The weather right at the player.
    pub local: CloudCell,
    /// The regime at the player.
    pub local_regime: Regime,
    /// Average coverage of the sky around the player (what [`WeatherState::cloud_cover`]
    /// reports).
    pub regional_cover: f32,
    /// 0..1 strongest at the edge of an arriving storm (gust front).
    pub gust_front: f32,
    /// Where the player was at the last step (world X/Z).
    pub focus: DVec2,
    pub rng: Rng,
    pub seed: u64,
    /// The planet's cloud systems around the focus (`engine_world::CloudCoverField`), when a
    /// module draws them: the cover away from the player follows them.
    pub cover_field: Option<engine_world::CloudCoverMap>,
    /// The hand-set values in force (copied from [`Weather::tweaks`] each step).
    pub tweaks: WeatherTweaks,
    /// Storm fronts lead with a squall line (copied from [`Weather::squall_lines`]).
    pub squall_lines: bool,
    /// The world shifts since [`Self::cover_field`] was built: it stays laid out on the axes
    /// it was built on until its writer rebuilds it, and is read through these.
    pub field_moved: WorldShift,
    initialized: bool,
    /// The next step sets the air (temperature, humidity, pressure, cloud base) straight to
    /// the regime's instead of easing toward it: the weather was switched everywhere at once.
    snap_air: bool,
    /// The next step fills the sky with thunderstorm cells of every age, if the weather
    /// asks for any: it was switched everywhere at once.
    seed_cells: bool,
}

impl Default for WeatherSim {
    fn default() -> Self {
        Self::new(&Weather::default())
    }
}

impl WeatherSim {
    pub fn new(weather: &Weather) -> Self {
        let regime = weather.preset.regime();
        Self {
            base: regime,
            base_preset: weather.preset,
            fronts: Vec::new(),
            cells: Vec::new(),
            time_s: 0.0,
            target: weather.preset,
            next_change_s: f64::INFINITY,
            cloud_drift: DVec2::ZERO,
            frame: WeatherFrame::default(),
            air: Air::default(),
            local: CloudCell::default(),
            local_regime: regime,
            regional_cover: regime.cloud_cover,
            gust_front: 0.0,
            focus: DVec2::ZERO,
            rng: Rng::new(weather.seed),
            seed: weather.seed,
            cover_field: None,
            field_moved: WorldShift::IDENTITY,
            tweaks: WeatherTweaks::default(),
            squall_lines: weather.squall_lines,
            initialized: false,
            snap_air: false,
            seed_cells: false,
        }
    }

    /// The weather regime at world X/Z `p` now.
    pub fn regime_at(&self, p: DVec2) -> Regime {
        self.regime_at_pattern(self.frame.to_pattern(p))
    }

    fn regime_at_pattern(&self, q: DVec2) -> Regime {
        let mut r = self.base;
        for f in &self.fronts {
            r = r.lerp(&f.to, f.weight(q, self.time_s));
        }
        self.tweaks.apply(&mut r);
        r
    }

    /// Set the air (temperature, humidity, pressure) straight to the weather's on the next
    /// step instead of easing toward it.
    pub fn snap_air(&mut self) {
        self.snap_air = true;
    }

    /// The preset that dominates at `p` (the newest front that has mostly arrived there).
    pub fn preset_at(&self, p: DVec2) -> WeatherPreset {
        let q = self.frame.to_pattern(p);
        self.fronts
            .iter()
            .rev()
            .find(|f| f.weight(q, self.time_s) > 0.5)
            .map(|f| f.preset)
            .unwrap_or(self.base_preset)
    }

    /// Cloud and rain at world X/Z `p` now (the same numbers the cloud map and the renderer
    /// use).
    pub fn cell_at(&self, p: DVec2) -> CloudCell {
        let q = self.frame.to_pattern(p);
        let mut regime = self.regime_at_pattern(q);
        regime.cloud_cover = self.base_cover(regime.cloud_cover, p);
        let mut cell = cloud_cell(&regime, q - self.cloud_drift, self.seed);
        if self.has_squall_lines() {
            for f in &self.fronts {
                cell.coverage *= 1.0 - LINE_CLEAR * f.clear_ahead(q, self.time_s);
                let line = f.line(q, self.time_s);
                if line > 0.0 {
                    // Higher and lower towers along the line, a few kilometers each.
                    let along = (q - f.origin).perp_dot(f.dir.as_dvec2());
                    let vary = fbm2(along / 6000.0, 0.37, self.seed ^ 0x11E, 2, 2.0, 0.5);
                    cell.join_line(line, &f.to, smoothstep(-0.4, 0.4, vary));
                }
            }
        }
        if self.has_cells() {
            let aloft = self.wind_aloft();
            let d = q - self.cloud_drift;
            for c in &self.cells {
                c.paint(&mut cell, d, self.time_s, aloft);
            }
        }
        cell
    }

    /// Cover or rain set by hand holds over the thunderstorm cells too.
    fn has_cells(&self) -> bool {
        !self.cells.is_empty()
            && self.tweaks.cloud_cover.is_none()
            && self.tweaks.precipitation_mm_h.is_none()
    }

    /// The way the wind at the tropopause blows (unit, pattern frame): the wind at the
    /// ground, veered a little as winds do with height. Anvils are drawn out this way.
    pub fn wind_aloft(&self) -> Vec2 {
        let (sin, cos) = ALOFT_VEER_RAD.sin_cos();
        let w = self.air.wind_dir.normalize_or(Vec2::X);
        Vec2::new(w.x * cos - w.y * sin, w.x * sin + w.y * cos)
    }

    /// A thunderstorm cell `distance_m` from world X/Z `from` on compass bearing
    /// `bearing_deg` (0 north = +Z, 90 east = -X), `age_s` old now.
    pub fn raise_cell(
        &mut self,
        from: DVec2,
        bearing_deg: f32,
        distance_m: f32,
        age_s: f32,
    ) -> StormCell {
        let b = bearing_deg.to_radians() as f64;
        let at = from + DVec2::new(-b.sin(), b.cos()) * distance_m as f64;
        let seed = self.rng.next_u32();
        let cell = StormCell::new(
            self.frame.to_pattern(at) - self.cloud_drift,
            self.time_s,
            age_s,
            seed,
        );
        if self.cells.len() >= crate::cells::MAX_CELLS {
            self.cells.remove(0);
        }
        self.cells.push(cell);
        cell
    }

    /// Where a cell's tower stands now, world X/Z.
    pub fn cell_place(&self, cell: &StormCell) -> DVec2 {
        self.frame.to_world(cell.at + self.cloud_drift)
    }

    /// Cover or rain set by hand holds over the line too.
    fn has_squall_lines(&self) -> bool {
        self.squall_lines
            && self.tweaks.cloud_cover.is_none()
            && self.tweaks.precipitation_mm_h.is_none()
    }

    /// The nearest storm front's squall line as seen from world X/Z `p`, if one is within
    /// `within_m` of it (ahead or behind).
    pub fn squall_line(&self, p: DVec2, within_m: f32) -> Option<SquallLine> {
        if !self.has_squall_lines() {
            return None;
        }
        let q = self.frame.to_pattern(p);
        self.fronts
            .iter()
            .filter(|f| f.to.storm > LINE_STORM)
            .map(|f| SquallLine {
                toward: self.frame.dir_to_world(f.dir),
                ahead_m: f.ahead_of_line(q, self.time_s),
                strength: smoothstep(LINE_STORM, 0.8, f.to.storm),
            })
            .filter(|l| l.ahead_m.abs() < within_m)
            .min_by(|a, b| a.ahead_m.abs().total_cmp(&b.ahead_m.abs()))
    }

    /// The cover the clouds at world X/Z `p` are built around: the regime's near the player;
    /// with a [`Self::cover_field`], the field's systems take over with distance, keeping the
    /// regime's difference from the field at the player so the weather there stays as set.
    pub fn base_cover(&self, regime_cover: f32, p: DVec2) -> f32 {
        let Some(field) = &self.cover_field else {
            return regime_cover;
        };
        let near = 1.0 - smoothstep(FIELD_NEAR_M, FIELD_FAR_M, (p - self.focus).length() as f32);
        let at = |p: DVec2| {
            let q = self.field_moved.inverse_point(DVec3::new(p.x, 0.0, p.y));
            field.cover_at(DVec2::new(q.x, q.z))
        };
        let offset = regime_cover - at(self.focus);
        (at(p) + offset * near).clamp(0.0, 1.0)
    }

    /// The dust in the air at world X/Z `p`, 0..1 ([`Regime::dust`]): the weather's own
    /// there, with a sandstorm front's wall arriving all at once.
    pub fn dust_at(&self, p: DVec2) -> f32 {
        if let Some(v) = self.tweaks.dust {
            return v.clamp(0.0, 1.0);
        }
        let q = self.frame.to_pattern(p);
        let mut dust = self.base.dust;
        for f in &self.fronts {
            dust += (f.to.dust - dust) * f.dust_arrived(q, self.time_s);
        }
        dust
    }

    /// How much the dust at world X/Z `p` hides per meter at the ground
    /// ([`dust_extinction`] of [`Self::dust_at`], times a dust wall's denser head).
    pub fn dust_extinction_at(&self, p: DVec2) -> f32 {
        let q = self.frame.to_pattern(p);
        let head = if self.tweaks.dust.is_some() {
            1.0
        } else {
            self.fronts
                .iter()
                .map(|f| f.dust_head(q, self.time_s))
                .fold(1.0, f32::max)
        };
        dust_extinction(self.dust_at(p)) * head
    }

    /// The dust in the air as seen from world X/Z `p`: the nearest front that changes it
    /// within `within_m` (a sandstorm's wall on its way or just past, or clear air driving
    /// the dust off), else the same dust all round. `None` in clear air with no dust coming.
    pub fn dust_field(&self, p: DVec2, within_m: f32) -> Option<DustField> {
        let here = self.dust_at(p);
        let level = |toward: Vec2| DustField {
            toward,
            ahead_m: -1.0e6,
            rise_m: DUST_RISE_M,
            before: here,
            behind: here,
            head: 1.0,
        };
        let wind = self.frame.dir_to_world(self.air.wind_dir);
        if self.tweaks.dust.is_some() {
            return (here > 0.0).then(|| level(wind));
        }
        let q = self.frame.to_pattern(p);
        // The dust there is before each front, in the order they came.
        let mut before = self.base.dust;
        let mut nearest: Option<DustField> = None;
        for f in &self.fronts {
            let changes = (f.to.dust - before).abs() > 0.02;
            let ahead_m = f.ahead_of_dust(q, self.time_s);
            let rise_m = if f.has_dust_wall() {
                DUST_RISE_M
            } else {
                2.0 * f.half_width_m
            };
            // Still to be seen: on its way within reach, or not yet all the way past.
            if changes
                && ahead_m < within_m
                && -ahead_m < within_m.max(rise_m)
                && nearest.is_none_or(|n| ahead_m.abs() < n.ahead_m.abs())
            {
                nearest = Some(DustField {
                    toward: self.frame.dir_to_world(f.dir),
                    ahead_m,
                    rise_m,
                    before,
                    behind: f.to.dust,
                    head: if f.has_dust_wall() { DUST_HEAD } else { 1.0 },
                });
            }
            before += (f.to.dust - before) * f.dust_arrived(q, self.time_s);
        }
        nearest.or_else(|| (here > 0.0).then(|| level(wind)))
    }

    /// How much front `f` has taken over at world X/Z `p` (see [`Front::weight`]).
    pub fn front_weight(&self, f: &Front, p: DVec2) -> f32 {
        f.weight(self.frame.to_pattern(p), self.time_s)
    }

    /// Send a front carrying `preset` toward `focus`, arriving in `transition_s` weather
    /// seconds (0 = switch everywhere now).
    ///
    /// `toward` is where the asked wind blows: the front travels with the wind there is,
    /// unless that is still turning to a direction just asked for (`weather.set` with a
    /// preset and `wind_from_deg` in one call means "a storm from there").
    pub fn start_front(
        &mut self,
        preset: WeatherPreset,
        transition_s: f32,
        focus: DVec2,
        toward: Vec2,
    ) {
        self.start_front_over(preset, transition_s, None, focus, toward);
    }

    /// [`WeatherSim::start_front`] with the time the change takes at `focus` once the front
    /// is there (`change_s`, see [`Weather::change_s`]).
    pub fn start_front_over(
        &mut self,
        preset: WeatherPreset,
        transition_s: f32,
        change_s: Option<f32>,
        focus: DVec2,
        toward: Vec2,
    ) {
        self.target = preset;
        if transition_s <= 0.0 {
            self.base = preset.regime();
            self.base_preset = preset;
            self.fronts.clear();
            // Snow switched on at once falls as snow now, not as rain while the air cools.
            self.snap_air = true;
            self.seed_cells = true;
            return;
        }
        let blowing = self.air.wind_dir.normalize_or(toward);
        let turning = blowing.dot(toward) < FRONT_FOLLOWS_WIND;
        let dir = if turning { toward } else { blowing }.normalize_or(Vec2::X);
        let transition_s = transition_s.max(1.0);
        // The mix zone passes a point in `2 * half_width / speed` seconds.
        let half_width = match change_s {
            Some(c) => {
                let c = c.clamp(0.0, transition_s);
                (FRONT_DISTANCE_M * c / (2.0 * transition_s - c)).max(FRONT_MIN_HALF_WIDTH_M)
            }
            None => FRONT_DISTANCE_M * 0.2,
        };
        // Arrive fully (weight ≈ 1) at the focus after `transition_s`.
        let speed = (FRONT_DISTANCE_M + half_width) / transition_s;
        let origin = self.frame.to_pattern(focus) - dir.as_dvec2() * FRONT_DISTANCE_M as f64;
        if self.fronts.len() >= MAX_FRONTS {
            let oldest = self.fronts.remove(0);
            self.base = oldest.to;
            self.base_preset = oldest.preset;
        }
        self.fronts.push(Front {
            preset,
            to: preset.regime(),
            origin,
            dir,
            speed,
            start_s: self.time_s,
            half_width_m: half_width,
        });
    }

    /// Merge fronts that have swept past the whole area into the background weather.
    fn retire_fronts(&mut self) {
        while let Some(f) = self.fronts.first() {
            if f.traveled(self.time_s) < FRONT_DONE_M {
                break;
            }
            let f = self.fronts.remove(0);
            self.base = f.to;
            self.base_preset = f.preset;
        }
    }
}

/// Coverage, type and rain for one spot, given its regime and its position in the drifting
/// cloud pattern. Shared by the CPU (rain at the player) and the cloud map (what you see).
/// Ground distance from the player (m) where a [`WeatherSim::cover_field`] starts to take over
/// the cover, and where it has: well inside the far cloud layer's handover ring.
const FIELD_NEAR_M: f32 = 12_000.0;
const FIELD_FAR_M: f32 = 40_000.0;

pub fn cloud_cell(r: &Regime, drifted: DVec2, seed: u64) -> CloudCell {
    let c = r.cloud_cover.clamp(0.0, 1.0);
    // Large-scale structure: clusters of cloud and clear gaps, 15–30 km across.
    let n = fbm2(
        drifted.x / 22_000.0,
        drifted.y / 22_000.0,
        seed,
        3,
        2.1,
        0.5,
    );
    // Showers come in clusters with wide clear gaps between them; fair-weather heaps and
    // layer cloud spread more evenly (a partly cloudy day isn't blue for 10 km at a time).
    let gappy = 0.5 + 0.5 * smoothstep(0.6, 0.75, r.cloud_type);
    let amp = 0.08 + 2.0 * c * (1.0 - c) * gappy;
    let coverage = (c + n * amp).clamp(0.0, 1.0);
    // Storm cells: towers where the second pattern peaks, lower cloud between them.
    let cells = fbm2(
        drifted.x / 9_000.0 + 17.3,
        drifted.y / 9_000.0 - 4.1,
        seed ^ 0x5717,
        2,
        2.0,
        0.5,
    );
    let towering = smoothstep(0.6, 1.0, r.cloud_type);
    let cellness = smoothstep(-0.05, 0.3, cells);
    let cloud_type = if towering > 0.0 {
        let low = 0.35;
        let tower = low + (r.cloud_type - low) * cellness;
        r.cloud_type + (tower - r.cloud_type) * towering
    } else {
        (r.cloud_type + cells * 0.06).clamp(0.0, 1.0)
    };
    // Layer clouds rain where they're thick; towering clouds rain from their cells even when
    // there's blue sky between them (showers).
    let shower = towering * smoothstep(0.45, 0.9, cellness) * smoothstep(0.3, 0.55, coverage);
    let rainy = smoothstep(0.55, 0.95, coverage).max(shower);
    let intensity = 1.0 + towering * (cellness * 1.3 - 0.55);
    CloudCell {
        coverage,
        cloud_type,
        precipitation_mm_h: (r.precipitation_mm_h * rainy * intensity).max(0.0),
        density: r.cloud_density,
        storm: r.storm * smoothstep(0.3, 0.8, cellness.max(1.0 - towering)) * rainy,
        ..Default::default()
    }
}

impl WeatherSim {
    /// Where the wind blows toward now: the asked direction, wandering a little with time.
    fn wind_toward(&self, weather: &Weather) -> Vec2 {
        let wander = engine_core::math::noise::perlin2(self.time_s / 1800.0, 3.7, self.seed) * 18.0;
        let from = (weather.wind_from_deg + wander).to_radians();
        // "From" north (+Z) blows toward −Z; from east (−X) blows toward +X.
        Vec2::new(from.sin(), -from.cos())
    }

    /// Starts the weather as `weather` has it, unless it has started: its preset is the
    /// weather everywhere, with no front. The first step does this by itself; a change asked
    /// for before any step has run (an editor's still, a script at load) calls it first, so
    /// the new weather arrives as a front and not as the weather the world began with.
    pub fn begin(&mut self, weather: &Weather) {
        if self.seed != weather.seed {
            self.seed = weather.seed;
            self.rng = Rng::new(weather.seed);
        }
        if self.initialized {
            return;
        }
        self.initialized = true;
        self.air.wind_dir = self.wind_toward(weather);
        self.base = weather.preset.regime();
        self.base_preset = weather.preset;
        self.target = weather.preset;
        self.fronts.clear();
        self.seed_cells = true;
        self.next_change_s = schedule_next(self, weather);
    }
}

/// Run one weather step of `dt` game seconds. Pure function of the inputs, so tools and tests
/// can fast-forward the weather (`weather.advance`).
pub fn step(
    sim: &mut WeatherSim,
    weather: &mut Weather,
    climate: &Climate,
    focus: DVec3,
    hour: f32,
    day_of_year: f32,
    dt: f32,
) {
    let dt_w = dt * weather.time_scale.max(0.0);
    let focus_xz = DVec2::new(focus.x, focus.z);
    sim.focus = focus_xz;
    // Fronts and the cloud pattern live in the weather's own frame.
    let focus_q = sim.frame.to_pattern(focus_xz);
    // The wind direction comes first: fronts travel with it.
    sim.begin(weather);
    let toward = sim.wind_toward(weather);

    // Requested changes: the preset field, then the forecast queue, then auto mode.
    if weather.preset != sim.target {
        sim.start_front_over(
            weather.preset,
            weather.transition_s,
            weather.change_s,
            focus_xz,
            toward,
        );
        sim.next_change_s = schedule_next(sim, weather);
    } else if sim.time_s >= sim.next_change_s {
        if !weather.forecast.is_empty() {
            let next = weather.forecast.remove(0);
            weather.preset = next.preset;
            sim.start_front(next.preset, next.transition_s, focus_xz, toward);
        } else if weather.auto {
            let next = pick_auto(sim, climate, day_of_year);
            weather.preset = next;
            sim.start_front(next, weather.transition_s, focus_xz, toward);
        }
        sim.next_change_s = schedule_next(sim, weather);
    }

    sim.time_s += dt_w as f64;
    sim.retire_fronts();
    sim.tweaks = weather.tweaks;
    sim.squall_lines = weather.squall_lines;

    // Thunderstorm cells: a sky switched to them at once (or begun in them) holds cells of
    // every age; after that they rise one by one as the old ones die.
    let asked = sim.regime_at_pattern(focus_q).cells;
    let drifted = focus_q - sim.cloud_drift;
    if std::mem::take(&mut sim.seed_cells) {
        crate::cells::seed(&mut sim.cells, asked, drifted, sim.time_s, &mut sim.rng);
    }
    crate::cells::tend(&mut sim.cells, asked, drifted, sim.time_s, &mut sim.rng);

    // The weather at the player.
    let regime = sim.regime_at_pattern(focus_q);
    let cell = sim.cell_at(focus_xz);
    sim.local_regime = regime;
    sim.local = cell;
    sim.regional_cover = regional_cover(sim, focus_xz);

    // Gust front: strongest where an arriving storm's front edge is overhead, and, when the
    // front leads with a squall line, as the face of its wall passes.
    let with_line = sim.has_squall_lines();
    sim.gust_front = sim
        .fronts
        .iter()
        .filter(|f| f.to.storm > 0.3)
        .map(|f| {
            let w = f.weight(focus_q, sim.time_s);
            let mixing = 4.0 * w * (1.0 - w) * f.to.storm;
            if with_line {
                mixing.max(f.line_gust(focus_q, sim.time_s))
            } else {
                mixing
            }
        })
        .chain(sim.fronts.iter().map(|f| f.dust_gust(focus_q, sim.time_s)))
        .fold(0.0, f32::max);

    // Temperature and moisture relax toward the regime with thermal inertia (~25 min).
    let clear = 1.0 - sim.regional_cover * regime.cloud_density.max(0.3);
    let rain_cooling = cell.precipitation_mm_h.min(25.0) * 0.12;
    let target_t = sim.tweaks.temperature_c.unwrap_or_else(|| {
        (climate.normal_temperature_c(day_of_year, hour, clear) + regime.temperature_offset_c
            - rain_cooling)
            .min(regime.temperature_cap_c)
    });
    let rh_target = if cell.precipitation_mm_h > 0.3 {
        regime.humidity.max(0.96)
    } else {
        regime.humidity
    };
    // Dew point follows the day's mean temperature (moisture doesn't swing with the sun).
    let daily_mean = sim.tweaks.temperature_c.unwrap_or_else(|| {
        (climate.normal_temperature_c(day_of_year, 9.5, clear) + regime.temperature_offset_c)
            .min(regime.temperature_cap_c)
    });
    let target_dew = climate::dew_point_c(daily_mean, rh_target);
    let rate = 1.0 / 1500.0;
    let snap = std::mem::take(&mut sim.snap_air);
    let ease = sim.time_s > dt_w as f64 * 1.5 && !snap;
    let air = &mut sim.air;
    if dt_w > 0.0 && air.temperature_c.is_finite() && ease {
        air.temperature_c = damp(air.temperature_c, target_t, rate, dt_w);
        air.dew_point_c = damp(air.dew_point_c, target_dew, rate, dt_w);
        air.pressure_hpa = damp(
            air.pressure_hpa,
            1013.0 + regime.pressure_offset_hpa,
            rate,
            dt_w,
        );
    } else {
        air.temperature_c = target_t;
        air.dew_point_c = target_dew;
        air.pressure_hpa = 1013.0 + regime.pressure_offset_hpa;
    }
    air.dew_point_c = air.dew_point_c.min(air.temperature_c);

    // Wind: the regime's speed, a burst in the gust front, veering as fronts pass.
    let veer = sim
        .fronts
        .iter()
        .map(|f| f.weight(focus_q, sim.time_s) * 35f32.to_radians())
        .sum::<f32>();
    let dir = Vec2::from_angle(veer).rotate(toward);
    let speed = regime.wind_speed + sim.gust_front * 9.0;
    let wind_rate = 1.0 / 120.0;
    if air.wind_dir.length_squared() < 0.5 {
        air.wind_dir = dir;
    }
    air.wind_dir = air
        .wind_dir
        .lerp(dir, 1.0 - (-wind_rate * dt_w).exp())
        .normalize_or(dir);
    // Weather switched on at once blows at its own speed now, like its air is its own now.
    air.wind_speed = if ease {
        damp(air.wind_speed, speed, 1.0 / 30.0, dt_w)
    } else {
        speed
    };
    air.gustiness = (regime.gustiness + sim.gust_front * 0.5).min(1.0);

    // Clouds drift with the wind aloft (stronger than at the ground).
    let aloft = air.wind_dir * (air.wind_speed * 1.8 + 4.0);
    sim.cloud_drift += aloft.as_dvec2() * dt_w as f64;

    // Cloud base: the lifting condensation level, lower in rain.
    let rh = climate::relative_humidity(air.temperature_c, air.dew_point_c);
    let lcl = climate::cloud_base_m(air.temperature_c, air.dew_point_c);
    let base_target =
        lcl.clamp(300.0, 2800.0) * (1.0 - 0.35 * smoothstep(0.5, 8.0, cell.precipitation_mm_h));
    air.cloud_base_m = if !ease {
        base_target
    } else {
        damp(air.cloud_base_m, base_target, 1.0 / 600.0, dt_w)
    };
    let radiation = climate::radiation_fog(rh, air.wind_speed) * 0.8;
    // Rain and snow haze the air a little too. The veil the clouds draw over the distance does
    // most of it (heavy rain ≈ 1 km, snow ≈ 500 m), so snow adds only a light haze here:
    // the renderer's fog on top of the veil hid the near ground twice over.
    let precip_haze = match kind_for(air.temperature_c) {
        PrecipitationKind::Snow => (cell.precipitation_mm_h * 0.02).min(0.15),
        _ => (cell.precipitation_mm_h * 0.006).min(0.15),
    };
    air.fog = regime.fog.max(radiation) + precip_haze;
    sim.air.dust = sim.dust_at(focus_xz);
    sim.air.dust_extinction = sim.dust_extinction_at(focus_xz);
}

/// Rain, sleet or snow at a ground temperature.
pub fn kind_for(t_c: f32) -> PrecipitationKind {
    if t_c <= 0.5 {
        PrecipitationKind::Snow
    } else if t_c < 2.0 {
        PrecipitationKind::Sleet
    } else {
        PrecipitationKind::Rain
    }
}

fn regional_cover(sim: &WeatherSim, focus: DVec2) -> f32 {
    // The sky you see: mostly the 15 km around you.
    let mut sum = 0.0;
    let mut n = 0.0;
    for ring in [0.0, 6_000.0, 14_000.0] {
        let taps = if ring == 0.0 { 1 } else { 8 };
        for k in 0..taps {
            let a = k as f64 / taps as f64 * std::f64::consts::TAU;
            let p = focus + DVec2::new(a.cos(), a.sin()) * ring;
            sum += sim.cell_at(p).coverage;
            n += 1.0;
        }
    }
    sum / n
}

fn schedule_next(sim: &mut WeatherSim, weather: &Weather) -> f64 {
    if let Some(next) = weather.forecast.first() {
        return sim.time_s + next.after_s.max(0.0) as f64;
    }
    if weather.auto {
        // Exponentially distributed durations, at least a quarter of the mean.
        let mean = weather.mean_duration_min.max(1.0) as f64 * 60.0;
        let u = sim.rng.f32().clamp(1e-4, 0.9999) as f64;
        return sim.time_s + mean * (0.25 - 0.75 * u.ln());
    }
    f64::INFINITY
}

/// Choose the next weather for auto mode: a Markov chain that prefers gradual changes and
/// turns rain into snow in the cold.
fn pick_auto(sim: &mut WeatherSim, climate: &Climate, day_of_year: f32) -> WeatherPreset {
    use WeatherPreset::*;
    let cold = climate.normal_temperature_c(day_of_year, 12.0, 0.5) < 2.0;
    let weights: &[(WeatherPreset, f32)] = match sim.target {
        Clear => &[
            (Clear, 3.0),
            (PartlyCloudy, 5.0),
            (Fog, 1.0),
            (Overcast, 1.0),
        ],
        PartlyCloudy => &[
            (Clear, 3.0),
            (PartlyCloudy, 2.0),
            (Overcast, 3.0),
            (Showers, 1.5),
            (Storm, 1.5),
            (Rain, 1.0),
            (Thunderheads, 1.0),
        ],
        Showers => &[
            (PartlyCloudy, 3.0),
            (Showers, 1.0),
            (Storm, 1.0),
            (Rain, 1.0),
        ],
        Overcast => &[
            (PartlyCloudy, 3.0),
            (Rain, 4.0),
            (Overcast, 1.0),
            (Fog, 0.5),
        ],
        Rain => &[
            (Overcast, 3.0),
            (PartlyCloudy, 2.0),
            (Showers, 1.5),
            (Rain, 1.0),
            (Storm, 1.0),
        ],
        Storm => &[(Rain, 3.0), (PartlyCloudy, 3.0), (Clear, 1.0)],
        Snow => &[(Overcast, 3.0), (Snow, 1.0), (Blizzard, 1.0), (Clear, 1.0)],
        Blizzard => &[(Snow, 3.0), (Overcast, 2.0)],
        Fog => &[(Clear, 3.0), (PartlyCloudy, 3.0), (Overcast, 1.0)],
        // A sandstorm is asked for (a desert's game, a spell): it blows itself out.
        Sandstorm => &[(Clear, 2.0), (PartlyCloudy, 3.0)],
        // An afternoon's storms die with the evening, or grow together into a front.
        Thunderheads => &[(PartlyCloudy, 3.0), (Clear, 2.0), (Storm, 1.0)],
    };
    let total: f32 = weights.iter().map(|w| w.1).sum();
    let mut pick = sim.rng.f32() * total;
    let mut choice = weights[0].0;
    for (p, w) in weights {
        if pick < *w {
            choice = *p;
            break;
        }
        pick -= w;
    }
    match (choice, cold) {
        (Rain | Showers, true) => Snow,
        (Storm, true) => Blizzard,
        (Snow, false) => Rain,
        (Blizzard, false) => Storm,
        // Thunderstorms want a warm day.
        (Thunderheads, true) => PartlyCloudy,
        (p, _) => p,
    }
}

/// Copy the simulation into the shared [`WeatherState`] every other module reads.
pub fn write_state(sim: &WeatherSim, state: &mut WeatherState) {
    let air = &sim.air;
    let cell = &sim.local;
    state.temperature_c = air.temperature_c;
    state.humidity = climate::relative_humidity(air.temperature_c, air.dew_point_c);
    state.pressure_hpa = air.pressure_hpa;
    state.cloud_cover = sim.regional_cover;
    let thickness = cloud_thickness_m(cell.cloud_type);
    state.cloud_density =
        sim.local_regime.cloud_density * (0.5 + 0.5 * smoothstep(400.0, 4000.0, thickness));
    state.cloud_base_m = air.cloud_base_m;
    state.cloud_top_m = air.cloud_base_m + thickness;
    state.precipitation_mm_h = cell.precipitation_mm_h;
    state.precipitation_kind = if cell.precipitation_mm_h > 0.02 {
        kind_for(air.temperature_c)
    } else {
        PrecipitationKind::None
    };
    let wind = sim.frame.dir_to_world(air.wind_dir);
    state.wind = Vec3::new(wind.x, 0.0, wind.y) * air.wind_speed;
    state.gustiness = air.gustiness;
    state.fog = air.fog.clamp(0.0, 1.0);
    state.storm = cell.storm.max(sim.gust_front * 0.5);
    state.lapse_rate = if sim.local_regime.humidity > 0.9 {
        0.005 // saturated air cools more slowly with height
    } else {
        0.0065
    };
}

/// FixedUpdate: advance the weather and publish [`WeatherState`].
pub(crate) fn weather_system(
    time: Res<Time>,
    mut weather: ResMut<Weather>,
    climate: Res<Climate>,
    focus: Res<FocusPoints>,
    mut sim: ResMut<WeatherSim>,
    mut state: ResMut<WeatherState>,
    field: Option<Res<engine_world::CloudCoverField>>,
) {
    let field = field.map(|f| f.0.clone());
    if sim.cover_field != field {
        // A rebuilt field is laid out on today's axes; a drift update keeps the old layout.
        let revision = |f: &Option<engine_world::CloudCoverMap>| f.as_ref().map(|f| f.revision);
        if revision(&sim.cover_field) != revision(&field) {
            sim.field_moved = WorldShift::IDENTITY;
        }
        sim.cover_field = field;
    }
    let (hour, day) = (state.time_of_day_h, state.day_of_year);
    // Only touch `Weather` when the step changed it (keeps change detection meaningful).
    let mut w = weather.clone();
    step(
        &mut sim,
        &mut w,
        &climate,
        focus.primary(),
        hour,
        day,
        time.delta_secs(),
    );
    if w != *weather {
        *weather = w;
    }
    write_state(&sim, &mut state);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(sim: &mut WeatherSim, weather: &mut Weather, seconds: f32) {
        let climate = Climate::default();
        let steps = (seconds / 1.0).ceil() as usize;
        for _ in 0..steps {
            step(sim, weather, &climate, DVec3::ZERO, 14.0, 172.0, 1.0);
        }
    }

    #[test]
    fn the_planets_cloud_systems_take_over_the_cover_away_from_the_player() {
        let sim = WeatherSim::new(&Weather {
            preset: WeatherPreset::Overcast,
            ..Default::default()
        });
        let set = sim.base.cloud_cover;
        assert_eq!(sim.base_cover(set, DVec2::new(90_000.0, 0.0)), set);
        // A clear zone over the player, a front 60 km east: 4 cells of 40 km from -80 km.
        let mut sim = sim;
        sim.cover_field = Some(engine_world::CloudCoverMap {
            origin: DVec2::splat(-80_000.0),
            cell_m: 40_000.0,
            size: 4,
            coverage: std::sync::Arc::from([25u8, 25, 25, 255].repeat(4)),
            background: 0.5,
            revision: 1,
            ..Default::default()
        });
        // The weather as set at the player, the field's systems far off.
        assert!((sim.base_cover(set, DVec2::ZERO) - set).abs() < 1e-6);
        let field = sim.cover_field.as_ref().unwrap();
        for p in [DVec2::new(60_000.0, 0.0), DVec2::new(-60_000.0, 20_000.0)] {
            let want = field.cover_at(p);
            assert!((sim.base_cover(set, p) - want).abs() < 1e-6, "{p}");
        }
        assert!(sim.base_cover(set, DVec2::new(60_000.0, 0.0)) > 0.9);
        // The clouds follow it: the far cells inherit the field's clear zone.
        let far_clear = sim.cell_at(DVec2::new(-60_000.0, 0.0)).coverage;
        assert!(far_clear < 0.5, "{far_clear}");
    }

    #[test]
    fn a_storm_rolls_in_then_clears() {
        let mut weather = Weather {
            preset: WeatherPreset::Clear,
            transition_s: 600.0,
            ..Default::default()
        };
        let mut sim = WeatherSim::new(&weather);
        let mut state = WeatherState::default();
        run(&mut sim, &mut weather, 5.0);
        write_state(&sim, &mut state);
        let calm_wind = state.wind.length();
        assert!(state.cloud_cover < 0.3, "{}", state.cloud_cover);
        assert_eq!(state.precipitation_mm_h, 0.0);

        weather.preset = WeatherPreset::Storm;
        // Halfway: the storm is visible (sky filling up) before it rains.
        run(&mut sim, &mut weather, 200.0);
        write_state(&sim, &mut state);
        let front = sim.fronts[0];
        let far_upwind = front.origin + front.dir.as_dvec2() * 2_000.0;
        assert!(sim.regime_at(far_upwind).storm > 0.9, "storm upwind first");
        assert!(sim.local_regime.storm < 0.5);

        run(&mut sim, &mut weather, 500.0);
        write_state(&sim, &mut state);
        assert!(state.cloud_cover > 0.75, "cover {}", state.cloud_cover);
        assert!(
            state.wind.length() > calm_wind * 2.0,
            "wind {}",
            state.wind.length()
        );
        assert!(sim.local_regime.storm > 0.95);

        // Clear again: rain stops, sky opens.
        weather.preset = WeatherPreset::Clear;
        run(&mut sim, &mut weather, 900.0);
        write_state(&sim, &mut state);
        assert!(state.cloud_cover < 0.35, "cover {}", state.cloud_cover);
        assert_eq!(state.precipitation_mm_h, 0.0);
        assert!(sim.fronts.len() <= MAX_FRONTS);
    }

    #[test]
    fn a_storm_front_leads_with_a_squall_line() {
        let storm_coming = |squall_lines: bool, preset: WeatherPreset| {
            let mut weather = Weather {
                preset: WeatherPreset::PartlyCloudy,
                transition_s: 1800.0,
                squall_lines,
                ..Default::default()
            };
            let mut sim = WeatherSim::new(&weather);
            run(&mut sim, &mut weather, 5.0);
            weather.preset = preset;
            run(&mut sim, &mut weather, 700.0);
            (sim, weather)
        };
        let (mut sim, mut weather) = storm_coming(true, WeatherPreset::Storm);
        let line = sim.squall_line(DVec2::ZERO, 60_000.0).expect("a line");
        // Still on its way, coming down the wind.
        assert!((5000.0..25_000.0).contains(&line.ahead_m), "{line:?}");
        let downwind = sim.frame.dir_to_world(sim.fronts[0].dir);
        assert!(line.toward.dot(downwind) > 0.999, "{line:?}");
        assert!(
            sim.squall_line(DVec2::ZERO, 2000.0).is_none(),
            "not this near"
        );
        // In the middle of the line: towers, harder rain than the storm behind brings,
        // lightning. Here: fair weather still.
        let upwind = -line.toward.as_dvec2();
        let storm = WeatherPreset::Storm.regime();
        let (mut rain, mut tower, mut flashing) = (0.0f32, 0.0f32, 0.0f32);
        for along in -5..=5 {
            let across = DVec2::new(-upwind.y, upwind.x) * (along as f64 * 2000.0);
            let c = sim.cell_at(upwind * (line.ahead_m as f64 + 2000.0) + across);
            rain = rain.max(c.precipitation_mm_h);
            tower = tower.max(c.cloud_type);
            flashing = flashing.max(c.storm);
            assert!(c.coverage > 0.75, "a wall without gaps: {c:?}");
        }
        assert!(rain > storm.precipitation_mm_h * 1.2, "{rain} mm/h");
        assert!(
            tower > 0.8 && flashing > 0.8,
            "type {tower} storm {flashing}"
        );
        let here = sim.cell_at(DVec2::ZERO);
        assert_eq!(here.precipitation_mm_h, 0.0);
        // The fair-weather heaps die down before the wall: less cover 4 km ahead of its
        // face than the same sky has without the line.
        let (plain, _) = storm_coming(false, WeatherPreset::Storm);
        assert!(plain.squall_line(DVec2::ZERO, 60_000.0).is_none());
        let before_the_wall = upwind * (line.ahead_m as f64 - 4000.0);
        let (with, without) = (
            sim.cell_at(before_the_wall).coverage,
            plain.cell_at(before_the_wall).coverage,
        );
        assert!(
            without > 0.05 && with < without * 0.5,
            "{with} of {without}"
        );
        let middle = upwind * (line.ahead_m as f64 + 2000.0);
        assert!(
            plain.cell_at(middle).storm < 0.3,
            "no line: {:?}",
            plain.cell_at(middle)
        );
        // The wind hits as the wall's face passes overhead, before the storm itself is in.
        let until_it_passes = line.ahead_m / sim.fronts[0].speed;
        run(&mut sim, &mut weather, until_it_passes);
        assert!(
            sim.squall_line(DVec2::ZERO, 60_000.0)
                .unwrap()
                .ahead_m
                .abs()
                < 100.0
        );
        assert!(sim.gust_front > 0.9, "gust {}", sim.gust_front);
        assert!(
            sim.local_regime.storm < 0.2,
            "storm {}",
            sim.local_regime.storm
        );
        // Cover or rain set by hand holds over the line; a rain front brings none.
        weather.tweaks.cloud_cover = Some(0.4);
        run(&mut sim, &mut weather, 1.0);
        assert!(sim.squall_line(DVec2::ZERO, 60_000.0).is_none());
        let (rain_front, _) = storm_coming(true, WeatherPreset::Rain);
        assert!(rain_front.squall_line(DVec2::ZERO, 60_000.0).is_none());
    }

    #[test]
    fn a_sandstorm_arrives_as_a_wall_of_dust() {
        let mut weather = Weather::default();
        let mut sim = WeatherSim::new(&weather);
        run(&mut sim, &mut weather, 5.0);
        assert_eq!(sim.air.dust, 0.0);
        assert!(sim.dust_field(DVec2::ZERO, 60_000.0).is_none());
        // 36 km in 2400 s: the wall comes at 15 m/s.
        weather.preset = WeatherPreset::Sandstorm;
        weather.transition_s = 2400.0;
        run(&mut sim, &mut weather, 1.0);
        let coming = sim
            .dust_field(DVec2::ZERO, 60_000.0)
            .expect("a wall on its way");
        assert!(coming.ahead_m > 20_000.0, "{coming:?}");
        assert_eq!((coming.before, coming.behind), (0.0, 1.0));
        assert_eq!(coming.head, DUST_HEAD);
        // It comes with the wind.
        let wind = sim.frame.dir_to_world(sim.air.wind_dir);
        assert!(coming.toward.dot(wind) > 0.99, "{coming:?} wind {wind:?}");
        let calm = sim.air.wind_speed;

        // Until the face is here the air stays clear; then the day goes brown within the
        // minute and the wind jumps.
        let face_in_s = coming.ahead_m / 15.0;
        run(&mut sim, &mut weather, face_in_s - 20.0);
        assert_eq!(sim.air.dust, 0.0, "the face is still 300 m off");
        let near = sim.dust_field(DVec2::ZERO, 60_000.0).unwrap();
        assert!((near.ahead_m - 300.0).abs() < 40.0, "{near:?}");
        run(&mut sim, &mut weather, 60.0);
        assert!(sim.air.dust > 0.95, "dust {}", sim.air.dust);
        let visibility = 3.912 / sim.air.dust_extinction;
        assert!(
            (40.0..160.0).contains(&visibility),
            "inside the head you see {visibility} m"
        );
        assert!(sim.gust_front > 0.9, "gust {}", sim.gust_front);
        assert!(
            sim.air.wind_speed > calm + 5.0,
            "wind {} from {calm}",
            sim.air.wind_speed
        );
        // The rest of the storm's weather takes the mix zone's time.
        assert!(sim.local_regime.wind_speed < 12.0);

        // Behind the head it thins to the storm's body.
        run(&mut sim, &mut weather, 600.0);
        let visibility = 3.912 / sim.air.dust_extinction;
        assert!(
            (200.0..320.0).contains(&visibility),
            "inside the storm you see {visibility} m"
        );
        // Clear air drives the dust off gently, with no wall.
        weather.preset = WeatherPreset::Clear;
        weather.transition_s = 600.0;
        run(&mut sim, &mut weather, 500.0);
        let leaving = sim.dust_field(DVec2::ZERO, 60_000.0).unwrap();
        assert_eq!(leaving.head, 1.0);
        assert!(
            sim.air.dust > 0.05 && sim.air.dust < 0.95,
            "{}",
            sim.air.dust
        );
        run(&mut sim, &mut weather, 200.0);
        assert!(sim.air.dust < 0.01, "{}", sim.air.dust);
    }

    #[test]
    fn dust_set_by_hand_is_the_same_all_round() {
        let mut weather = Weather::default();
        let mut sim = WeatherSim::new(&weather);
        weather.tweaks.dust = Some(0.5);
        run(&mut sim, &mut weather, 2.0);
        assert_eq!(sim.air.dust, 0.5);
        let field = sim
            .dust_field(DVec2::new(4000.0, -900.0), 60_000.0)
            .unwrap();
        assert_eq!((field.before, field.behind, field.head), (0.5, 0.5, 1.0));
        assert!(field.ahead_m < -100_000.0);
        // Half the dust is a haze you see kilometers through, not half a sandstorm.
        let visibility = 3.912 / sim.air.dust_extinction;
        assert!(visibility > 700.0, "{visibility}");
    }

    #[test]
    fn rain_falls_under_rain_clouds() {
        let mut weather = Weather {
            preset: WeatherPreset::Rain,
            ..Default::default()
        };
        let mut sim = WeatherSim::new(&weather);
        let mut state = WeatherState::default();
        run(&mut sim, &mut weather, 60.0);
        write_state(&sim, &mut state);
        assert!(state.is_raining(), "{state:?}");
        assert!(state.precipitation_mm_h > 2.0);
        assert!(state.humidity > 0.85);
        assert!(state.cloud_base_m < 1200.0);
    }

    #[test]
    fn snow_preset_is_below_freezing() {
        let mut weather = Weather {
            preset: WeatherPreset::Snow,
            ..Default::default()
        };
        let mut sim = WeatherSim::new(&weather);
        let mut state = WeatherState::default();
        run(&mut sim, &mut weather, 10.0);
        write_state(&sim, &mut state);
        assert!(state.temperature_c < 0.0);
        assert!(state.is_snowing(), "{state:?}");
        assert!(state.fog > 0.1, "snow cuts visibility");
    }

    #[test]
    fn snow_switched_on_at_once_on_a_summer_afternoon_falls_as_snow_now() {
        let mut weather = Weather {
            preset: WeatherPreset::PartlyCloudy,
            transition_s: 0.0,
            ..Default::default()
        };
        let mut sim = WeatherSim::new(&weather);
        let mut state = WeatherState::default();
        run(&mut sim, &mut weather, 600.0);
        write_state(&sim, &mut state);
        assert!(state.temperature_c > 10.0, "{state:?}");
        let cloud_base = state.cloud_base_m;

        weather.preset = WeatherPreset::Snow;
        run(&mut sim, &mut weather, 2.0);
        write_state(&sim, &mut state);
        assert!(state.is_snowing(), "{state:?}");
        assert!(state.cloud_base_m < cloud_base, "{state:?}");

        // A front carrying the weather in still lets the air cool slowly.
        weather.transition_s = 600.0;
        weather.preset = WeatherPreset::Clear;
        run(&mut sim, &mut weather, 2.0);
        write_state(&sim, &mut state);
        assert!(state.temperature_c < 2.0, "{state:?}");
    }

    #[test]
    fn a_storm_switched_on_at_once_blows_now() {
        let mut weather = Weather {
            preset: WeatherPreset::Clear,
            transition_s: 0.0,
            ..Default::default()
        };
        let mut sim = WeatherSim::new(&weather);
        let mut state = WeatherState::default();
        run(&mut sim, &mut weather, 600.0);
        weather.preset = WeatherPreset::Storm;
        run(&mut sim, &mut weather, 2.0);
        write_state(&sim, &mut state);
        let storm = WeatherPreset::Storm.regime().wind_speed;
        assert!(state.wind.length() > storm * 0.95, "{state:?}");

        // A front carrying the weather in still lets the wind drop slowly.
        weather.transition_s = 600.0;
        weather.preset = WeatherPreset::Clear;
        run(&mut sim, &mut weather, 2.0);
        write_state(&sim, &mut state);
        assert!(state.wind.length() > storm * 0.8, "{state:?}");
    }

    #[test]
    fn forecast_runs_in_order_and_auto_keeps_changing() {
        let mut weather = Weather {
            preset: WeatherPreset::Clear,
            forecast: vec![
                ForecastStep {
                    preset: WeatherPreset::Overcast,
                    after_s: 10.0,
                    transition_s: 0.0,
                },
                ForecastStep {
                    preset: WeatherPreset::Rain,
                    after_s: 10.0,
                    transition_s: 0.0,
                },
            ],
            ..Default::default()
        };
        let mut sim = WeatherSim::new(&weather);
        run(&mut sim, &mut weather, 12.0);
        assert_eq!(weather.preset, WeatherPreset::Overcast);
        run(&mut sim, &mut weather, 12.0);
        assert_eq!(weather.preset, WeatherPreset::Rain);
        assert!(weather.forecast.is_empty());

        let mut weather = Weather {
            auto: true,
            mean_duration_min: 1.0,
            transition_s: 0.0,
            ..Default::default()
        };
        let mut sim = WeatherSim::new(&weather);
        let mut seen = std::collections::HashSet::new();
        for _ in 0..200 {
            run(&mut sim, &mut weather, 30.0);
            seen.insert(weather.preset);
        }
        assert!(seen.len() >= 4, "auto weather visited {seen:?}");
    }

    #[test]
    fn nights_are_colder_and_clouds_keep_them_mild() {
        let climate = Climate::default();
        let mut temps = Vec::new();
        for preset in [WeatherPreset::Clear, WeatherPreset::Overcast] {
            let mut weather = Weather {
                preset,
                ..Default::default()
            };
            let mut sim = WeatherSim::new(&weather);
            let mut lo = f32::MAX;
            let mut hi = f32::MIN;
            for i in 0..(48 * 60) {
                let hour = (i as f32 / 60.0) % 24.0;
                step(
                    &mut sim,
                    &mut weather,
                    &climate,
                    DVec3::ZERO,
                    hour,
                    172.0,
                    60.0,
                );
                if i > 24 * 60 {
                    lo = lo.min(sim.air.temperature_c);
                    hi = hi.max(sim.air.temperature_c);
                }
            }
            temps.push(hi - lo);
        }
        assert!(temps[0] > 6.0, "clear daily range {}", temps[0]);
        assert!(
            temps[1] < temps[0],
            "overcast range {} vs clear {}",
            temps[1],
            temps[0]
        );
    }

    #[test]
    fn fair_weather_cloud_spreads_evenly_and_showers_keep_their_gaps() {
        // Coverage at the 5th and 95th percentile over a 150 km square.
        let spread = |preset: WeatherPreset| {
            let r = preset.regime();
            let mut v: Vec<f32> = (0..2500)
                .map(|i| {
                    let p = DVec2::new((i % 50) as f64, (i / 50) as f64) * 3000.0;
                    cloud_cell(&r, p, 7).coverage
                })
                .collect();
            v.sort_by(f32::total_cmp);
            (v[125], v[2375])
        };
        let (lo, hi) = spread(WeatherPreset::PartlyCloudy);
        assert!(lo > 0.3 && hi < 0.65, "partly cloudy spans {lo}..{hi}");
        let (s_lo, s_hi) = spread(WeatherPreset::Showers);
        assert!(
            s_hi - s_lo > 1.5 * (hi - lo),
            "showers span only {s_lo}..{s_hi}"
        );
    }
}
