//! Procedural footsteps and impacts.
//!
//! Every step can be synthesized from a few physically motivated layers, mixed by the
//! surface's [`SurfaceSound`]. Where recorded takes of the surface are fetched
//! ([`crate::samples`]), a footstep plays one of them and the layers only add what the
//! recording lacks ([`FootstepSound::with_sample`]); without them the layers make the whole
//! step. Grass rustles, gravel rattles (each pebble a tiny
//! resonator), snow crunches as it compacts (and squeaks in the cold: packed snow below
//! 0 °C, any snow below about −4 °C),
//! mud squelches through a closing resonance and pops on lift-off with a suction bubble,
//! puddles splash with bubbles that ring at their Minnaert pitch, planks knock with wood
//! modes, metal grates ring. Every step is different (seeded randomness), so a walk never
//! sounds like a loop.
//!
//! The surface comes from [`engine_world::SurfaceMaterials`] and the ground's live state from
//! [`engine_world::SurfaceLayers`]: rain makes dirt and grass squish, puddles add splashes,
//! fresh snow covers whatever is under it, scorched grass crackles like ash, and frozen mud
//! turns hard.
//!
//! Worn paths ([`engine_world::GroundWear`]) change it too: as the terrain shows bare earth
//! (half of it at wear 0.625) a meadow's step turns to the dull thud and light grit of bare
//! earth ([`WornPath`]), mud where the path looks muddy (the terrain's rule, [`visible_mud`]), and trodden snow packs into a tight crunch that squeaks when it is
//! cold.

use std::collections::BTreeMap;

use engine_core::prelude::*;
use engine_world::{ContactKind, Deformation, SurfaceCell, SurfaceMaterial};

use crate::dsp::{Biquad, Bubble, Noise, Resonator, db, decay_coef};
use crate::mixer::Sound;
use crate::samples::{SampleVoice, StepSample};

/// How a surface sounds underfoot: how much of each layer it has (0 = none, 1 = typical) and
/// its tone. Tune these per material in [`FootstepSurfaces`] (by JSON, from the console or an
/// AI agent) to change how the world sounds without touching code.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SurfaceSound {
    /// Low body thud of the foot landing.
    pub thump: f32,
    /// Hard heel transient (concrete, stone, ice, planks).
    pub click: f32,
    /// Toe scrape as the foot rolls off.
    pub scuff: f32,
    /// Pebbles rattling (gravel, dirt with stones).
    pub grit: f32,
    /// Dense compaction crunch (snow, glass shards).
    pub crunch: f32,
    /// Blades and leaves brushing (grass, crops).
    pub rustle: f32,
    /// Sparse dry cracks (dead leaves, twigs, ash).
    pub crackle: f32,
    /// Wet resonant squish (mud, soaked soil).
    pub squelch: f32,
    /// Suction pop when the foot pulls out (mud).
    pub suction: f32,
    /// Water: bubbles and spray (puddles, shallows).
    pub splash: f32,
    /// Wooden plank modes.
    pub hollow: f32,
    /// Metal modes (grates, ship decks).
    pub ring: f32,
    /// Fine granular hiss (sand).
    pub hiss: f32,
    /// Squeak of cold snow: a surface's own (packed snow's) sounds from 0 °C down, full at
    /// −6 °C ([`cold_squeak`]), and any snow squeaks below about −4 °C (set automatically).
    pub squeak: f32,
    /// 0 dull .. 1 bright: filters and grain resonances.
    pub brightness: f32,
    /// Pitch of resonant parts (planks, metal, thump): lower for bigger, heavier things.
    pub pitch: f32,
    /// Overall level, dB.
    pub gain_db: f32,
    /// 0 loose .. 1 packed hard (a trodden path, packed snow): grit and crunch are shorter
    /// and denser.
    pub firmness: f32,
}

impl Default for SurfaceSound {
    fn default() -> Self {
        Self {
            thump: 0.8,
            click: 0.4,
            scuff: 0.3,
            grit: 0.0,
            crunch: 0.0,
            rustle: 0.0,
            crackle: 0.0,
            squelch: 0.0,
            suction: 0.0,
            splash: 0.0,
            hollow: 0.0,
            ring: 0.0,
            hiss: 0.0,
            squeak: 0.0,
            brightness: 0.5,
            pitch: 1.0,
            gain_db: 0.0,
            firmness: 0.0,
        }
    }
}

macro_rules! surface {
    ($($field:ident: $v:expr),* $(,)?) => {
        SurfaceSound { $($field: $v,)* ..SurfaceSound::SILENT }
    };
}

impl SurfaceSound {
    /// No layers at all (presets start from this).
    pub const SILENT: SurfaceSound = SurfaceSound {
        thump: 0.0,
        click: 0.0,
        scuff: 0.0,
        grit: 0.0,
        crunch: 0.0,
        rustle: 0.0,
        crackle: 0.0,
        squelch: 0.0,
        suction: 0.0,
        splash: 0.0,
        hollow: 0.0,
        ring: 0.0,
        hiss: 0.0,
        squeak: 0.0,
        brightness: 0.5,
        pitch: 1.0,
        gain_db: 0.0,
        firmness: 0.0,
    };

    /// Built-in sounds for the default [`engine_world::SurfaceMaterials`] names (plus
    /// `gravel`, and the worn-path surfaces `path` and `packed_snow`, see [`WornPath`]).
    /// `None` for names it doesn't know.
    pub fn preset(name: &str) -> Option<Self> {
        Some(match name {
            "default" => SurfaceSound::default(),
            "rock" | "stone" => {
                surface!(thump: 0.6, click: 0.9, scuff: 0.5, grit: 0.25, brightness: 0.75)
            }
            "concrete" | "asphalt" | "tile" => {
                surface!(thump: 0.6, click: 1.0, scuff: 0.6, grit: 0.05, brightness: 0.7)
            }
            "dirt" | "soil" => {
                surface!(thump: 1.0, click: 0.1, scuff: 0.35, grit: 0.35, brightness: 0.35, gain_db: -1.0)
            }
            "grass" => {
                surface!(thump: 0.55, rustle: 1.0, crackle: 0.08, scuff: 0.1, brightness: 0.6, gain_db: -2.0)
            }
            "mud" => {
                surface!(thump: 0.8, squelch: 1.0, suction: 0.9, splash: 0.12, brightness: 0.25, pitch: 0.85)
            }
            "sand" => surface!(thump: 0.55, hiss: 1.0, scuff: 0.25, brightness: 0.4, gain_db: -2.0),
            "snow" => surface!(thump: 0.35, crunch: 1.0, brightness: 0.65, gain_db: -1.0),
            "ice" => {
                surface!(thump: 0.35, click: 1.0, scuff: 0.35, ring: 0.04, brightness: 1.0, pitch: 1.6)
            }
            "water" => surface!(thump: 0.2, splash: 1.0, brightness: 0.5),
            "wood" | "planks" => {
                surface!(thump: 0.45, click: 0.6, hollow: 1.0, scuff: 0.2, brightness: 0.55)
            }
            "leaves" => {
                surface!(thump: 0.4, rustle: 0.7, crackle: 1.0, brightness: 0.7, gain_db: -1.0)
            }
            "metal" => surface!(thump: 0.35, click: 0.8, ring: 1.0, scuff: 0.2, brightness: 0.8),
            "glass" => {
                surface!(thump: 0.3, click: 0.6, crunch: 0.6, ring: 0.3, brightness: 1.0, pitch: 2.5)
            }
            "fabric" | "carpet" => {
                surface!(thump: 0.7, scuff: 0.15, brightness: 0.1, gain_db: -4.0)
            }
            "flesh" => surface!(thump: 0.9, squelch: 0.3, brightness: 0.2, pitch: 0.8),
            "gravel" => surface!(thump: 0.55, grit: 1.0, crunch: 0.2, scuff: 0.2, brightness: 0.6),
            "ash" => surface!(thump: 0.5, crackle: 0.6, hiss: 0.4, grit: 0.2, brightness: 0.4),
            // Bare earth trodden hard: a fuller, duller thud than loose dirt, a firmer heel, a
            // scrape as the toe rolls off and only a little grit. Levelled 1 dB under grass
            // (K-weighted, as recordings are levelled, for the reference walker): its energy
            // sits low, under 150 Hz, so unweighted it still measures about 2 dB over.
            "path" => surface!(
                thump: 1.0, click: 0.12, scuff: 0.4, grit: 0.2, brightness: 0.4, pitch: 0.95,
                firmness: 0.6, gain_db: -3.0
            ),
            // Snow trodden into a track: a short, tight crunch, higher than powder's long
            // soft one, on a firmer base, and a squeak once it is below freezing
            // ([`cold_squeak`]).
            "packed_snow" => surface!(
                thump: 0.5, click: 0.2, scuff: 0.2, crunch: 0.65, squeak: 0.2, brightness: 0.8,
                pitch: 1.15, firmness: 0.8, gain_db: -1.5
            ),
            _ => return None,
        })
    }

    /// A best guess from physical properties, for materials other modules add that have no
    /// preset: how it deforms, how dense and how flammable it is.
    pub fn from_material(m: &SurfaceMaterial) -> Self {
        if let Some(p) = Self::preset(&m.name) {
            return p;
        }
        let base = match m.deformation {
            Deformation::Snow => Self::preset("snow"),
            Deformation::Plastic { depth_m } if depth_m >= 0.03 => Self::preset("mud"),
            Deformation::Plastic { .. } => Self::preset("dirt"),
            Deformation::Granular { .. } => Self::preset("sand"),
            Deformation::Flatten { .. } if m.flammability > 0.8 => Self::preset("leaves"),
            Deformation::Flatten { .. } => Self::preset("grass"),
            Deformation::None if m.density > 5_000.0 => Self::preset("metal"),
            Deformation::None if m.flammability > 0.5 && m.density < 1_000.0 => {
                Self::preset("wood")
            }
            Deformation::None if m.friction < 0.15 => Self::preset("ice"),
            Deformation::None if m.density < 600.0 => Self::preset("fabric"),
            Deformation::None => Self::preset("concrete"),
        };
        base.unwrap_or_default()
    }

    /// The 14 layer weights, in field order (thump … squeak).
    fn layers(&self) -> [f32; 14] {
        [
            self.thump,
            self.click,
            self.scuff,
            self.grit,
            self.crunch,
            self.rustle,
            self.crackle,
            self.squelch,
            self.suction,
            self.splash,
            self.hollow,
            self.ring,
            self.hiss,
            self.squeak,
        ]
    }

    fn with_layers(mut self, l: [f32; 14]) -> Self {
        [
            self.thump,
            self.click,
            self.scuff,
            self.grit,
            self.crunch,
            self.rustle,
            self.crackle,
            self.squelch,
            self.suction,
            self.splash,
            self.hollow,
            self.ring,
            self.hiss,
            self.squeak,
        ] = l;
        self
    }

    /// How much of `dry`'s character this sound still has (0..1): the share of `dry`'s layer
    /// weights it keeps. A wet path keeps most of its gravel; frozen mud keeps little of mud.
    pub fn kept(&self, dry: &SurfaceSound) -> f32 {
        let (a, b) = (self.layers(), dry.layers());
        let total: f32 = b.iter().sum();
        if total <= 1e-6 {
            return 1.0;
        }
        a.iter().zip(&b).map(|(x, y)| x.min(*y)).sum::<f32>() / total
    }

    /// The layers to synthesize over a recording of `dry`: everything this sound has beyond
    /// `dry` (rain's squelch, a puddle's splash, snow's squeak), plus `bed` (0..1) of what
    /// they share, for per-step variation. Tone, pitch and gain stay.
    pub fn over_recording(&self, dry: &SurfaceSound, bed: f32) -> SurfaceSound {
        let (a, b) = (self.layers(), dry.layers());
        let mut l = [0.0; 14];
        for k in 0..14 {
            l[k] = (a[k] - b[k]).max(0.0) + a[k].min(b[k]) * bed;
        }
        self.with_layers(l)
    }

    pub fn blend(&self, o: &Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let l = |a: f32, b: f32| a + (b - a) * t;
        Self {
            thump: l(self.thump, o.thump),
            click: l(self.click, o.click),
            scuff: l(self.scuff, o.scuff),
            grit: l(self.grit, o.grit),
            crunch: l(self.crunch, o.crunch),
            rustle: l(self.rustle, o.rustle),
            crackle: l(self.crackle, o.crackle),
            squelch: l(self.squelch, o.squelch),
            suction: l(self.suction, o.suction),
            splash: l(self.splash, o.splash),
            hollow: l(self.hollow, o.hollow),
            ring: l(self.ring, o.ring),
            hiss: l(self.hiss, o.hiss),
            squeak: l(self.squeak, o.squeak),
            brightness: l(self.brightness, o.brightness),
            pitch: l(self.pitch, o.pitch),
            gain_db: l(self.gain_db, o.gain_db),
            firmness: l(self.firmness, o.firmness),
        }
    }

    /// Change the sound for the ground's current state: wetness (0..1, scaled by how much the
    /// material soaks up), puddles and snow depth (m), scorch (0..1), air temperature (°C) and
    /// how deep the foot is in standing water (m).
    pub fn with_state(
        mut self,
        cell: &SurfaceCell,
        absorbency: f32,
        temperature_c: f32,
        wading_m: f32,
        snow: &SurfaceSound,
    ) -> Self {
        let w = (cell.wetness * absorbency.clamp(0.0, 1.0) * 1.4).clamp(0.0, 1.0);
        if w > 0.0 {
            self.squelch += 0.55 * w * (1.0 - self.click.min(1.0) * 0.7);
            self.rustle *= 1.0 - 0.45 * w;
            self.crackle *= 1.0 - 0.9 * w;
            self.grit *= 1.0 - 0.4 * w;
            self.hiss *= 1.0 - 0.6 * w;
            self.splash += 0.12 * w * w;
            self.brightness *= 1.0 - 0.3 * w;
        }
        // As much of the ground as looks under water splashes, a film less than a puddle.
        let puddle = visible_puddle(cell.puddle_m);
        if puddle > 0.0 {
            let deep = 0.6 + 0.4 * smooth(0.003, 0.03, cell.puddle_m);
            self.splash += 1.1 * puddle * deep;
            self.thump *= 1.0 - 0.3 * puddle;
        }
        if cell.scorch > 0.0 {
            let s = cell.scorch.clamp(0.0, 1.0);
            self.crackle += 0.5 * s;
            self.grit += 0.2 * s;
            self.hiss += 0.3 * s;
            self.rustle *= 1.0 - s;
        }
        // Fresh snow covers whatever is underneath.
        let cover = smooth(0.005, 0.07, cell.snow_m);
        if cover > 0.0 && self.crunch < snow.crunch {
            self = self.blend(snow, cover);
        }
        // Frozen ground: mud and wet soil turn hard.
        if temperature_c < -2.0 && self.squelch > 0.0 {
            let f = smooth(-2.0, -8.0, temperature_c);
            self.click += 0.6 * f * self.squelch;
            self.grit += 0.3 * f * self.squelch;
            self.squelch *= 1.0 - 0.85 * f;
            self.suction *= 1.0 - f;
            self.splash *= 1.0 - f;
        }
        // Snow squeaks only when it is cold: packed snow's squeak fades out toward 0 °C (none
        // in mild weather), and any snow squeaks below about -4 °C.
        self.squeak *= cold_squeak(temperature_c);
        if self.crunch > 0.0 && temperature_c < -4.0 {
            self.squeak = self
                .squeak
                .max(smooth(-4.0, -15.0, temperature_c) * self.crunch);
        }
        if wading_m > 0.01 {
            let k = (wading_m / 0.3).clamp(0.0, 1.0);
            self.splash += 0.6 + 0.9 * k;
            self.thump *= 1.0 - 0.5 * k;
            self.click *= 1.0 - k;
            self.rustle *= 1.0 - k;
        }
        self
    }
}

/// How much of a surface's own squeak (packed snow's) sounds at `temperature_c`: all of it
/// from -6 °C down, none from 0 °C up.
pub fn cold_squeak(temperature_c: f32) -> f32 {
    smooth(0.0, -6.0, temperature_c)
}

pub(crate) fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Footstep sound per surface material name. Starts with presets for every built-in
/// material; materials not listed get a guess from their physical properties.
#[derive(Resource, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct FootstepSurfaces {
    pub surfaces: BTreeMap<String, SurfaceSound>,
}

impl Default for FootstepSurfaces {
    fn default() -> Self {
        let names = [
            "default",
            "rock",
            "concrete",
            "dirt",
            "grass",
            "mud",
            "sand",
            "snow",
            "ice",
            "water",
            "wood",
            "leaves",
            "metal",
            "glass",
            "fabric",
            "flesh",
            "gravel",
            "ash",
            "path",
            "packed_snow",
        ];
        Self {
            surfaces: names
                .iter()
                .map(|n| (n.to_string(), SurfaceSound::preset(n).unwrap_or_default()))
                .collect(),
        }
    }
}

impl FootstepSurfaces {
    /// The sound for `material`: its entry if there is one, else a guess from its properties.
    pub fn get(&self, material: &SurfaceMaterial) -> SurfaceSound {
        self.surfaces
            .get(&material.name)
            .copied()
            .unwrap_or_else(|| SurfaceSound::from_material(material))
    }

    pub fn snow(&self) -> SurfaceSound {
        self.named("snow")
    }

    /// The sound of the surface called `name`: its entry, else its preset, else the default.
    pub fn named(&self, name: &str) -> SurfaceSound {
        self.surfaces
            .get(name)
            .copied()
            .or_else(|| SurfaceSound::preset(name))
            .unwrap_or_default()
    }

    /// What a path worn `wear` deep (0 untouched .. 1 well worn, from
    /// [`engine_world::GroundWear`]) into `material` does to a step on it, given the ground's
    /// state `cell` (its wetness turns bare earth to mud). Untouched ground gives
    /// [`WornPath::NONE`]'s blend of 0, so the step is exactly as without wear.
    pub fn worn_path(&self, material: &SurfaceMaterial, wear: f32, cell: &SurfaceCell) -> WornPath {
        let t = path_blend(wear);
        let packed = self.named("packed_snow");
        // Snow lying on the ground packs down under the same feet, whatever is under it.
        let snow = if t > 0.0 {
            self.snow().blend(&packed, t)
        } else {
            self.snow()
        };
        let mud = visible_mud(cell.wetness);
        match PathGround::of(material) {
            PathGround::Earth if t > 0.0 => WornPath {
                t,
                sound: {
                    let mut s = self.named("path").blend(&self.named("mud"), mud);
                    // Pools in the soaked path's hollows: that share of the steps lands in
                    // water.
                    let pools = visible_pools(cell.wetness);
                    s.splash += 0.9 * pools;
                    s.thump *= 1.0 - 0.3 * pools;
                    s
                },
                path: "path",
                mud,
                packed: t,
                snow,
                absorbency: 0.7,
            },
            PathGround::Snow if t > 0.0 => WornPath {
                t,
                sound: packed,
                path: "packed_snow",
                mud: 0.0,
                packed: t,
                snow,
                absorbency: material.absorbency,
            },
            _ => WornPath {
                packed: t,
                snow,
                ..WornPath::NONE
            },
        }
    }
}

/// How far a path worn `wear` deep (0..1) has turned a step into the path's sound: as much
/// of it as the terrain shows bare (`terrain.wgsl`: earth from `smoothstep(0.45, 0.85, wear)`
/// with the wear roughened by tufts and grain, about ±0.15, so bare patches show from about
/// 0.3 and half the ground is bare at 0.65). Its average over that roughness, within 0.02:
/// none below 0.25, half at 0.625, all of it at 1. Smooth, so there is no line where it
/// switches.
pub fn path_blend(wear: f32) -> f32 {
    smooth(0.25, 1.0, wear)
}

/// Samples across a surface's bumps (midpoints of `n` equal steps of 0..1).
fn across(n: usize) -> impl Iterator<Item = f32> {
    (0..n).map(move |k| (k as f32 + 0.5) / n as f32)
}

/// The terrain's `fill_low` (`terrain.wgsl`): how much of a spot `height` (0..1) high a layer
/// of `amount` covers. Low spots fill first.
fn fill_low(amount: f32, height: f32) -> f32 {
    smooth(height - 0.12, height + 0.12, amount * 1.5 - 0.25)
}

/// A worn path's surface heights (the terrain flattens a path's bumps to 0..0.4) and mud's
/// (0..0.6), as `terrain.wgsl` lays them.
const PATH_BUMPS: f32 = 0.4;
const MUD_BUMPS: f32 = 0.6;

/// How much of a worn earth path looks like mud at `wetness` (0..1, the
/// [`SurfaceCell`]'s), by the terrain's own rule (`terrain.wgsl`: mud is
/// `wet * smoothstep(0.55, 0.9, wet) * 0.8` of soaked bare soil, laid into the path's low
/// spots first), over the path's bumps. None up to about 0.68, then all of it by 0.8: a path
/// squelches when it looks muddy, not while it only looks damp.
pub fn visible_mud(wetness: f32) -> f32 {
    let w = wetness.clamp(0.0, 1.0);
    let amount = w * smooth(0.55, 0.9, w) * 0.8;
    across(8)
        .map(|h| fill_low(amount, h * PATH_BUMPS))
        .sum::<f32>()
        / 8.0
}

/// How much of a worn earth path at `wetness` lies under pools (`terrain.wgsl`: water stands
/// in the hollows of soaked soil and mud up to `smoothstep(0.7, 1.0, wet) * 0.2` of their
/// height, a mud-covered spot's height its mud's). None below about 0.78; about a quarter of
/// a soaked path.
pub fn visible_pools(wetness: f32) -> f32 {
    let w = wetness.clamp(0.0, 1.0);
    let line = smooth(0.7, 1.0, w) * 0.2;
    if line * 0.5 < 0.01 {
        return 0.0;
    }
    let amount = w * smooth(0.55, 0.9, w) * 0.8;
    let mut sum = 0.0;
    for h in across(8).map(|h| h * PATH_BUMPS) {
        let mud = fill_low(amount, h) * 0.9;
        let water = line * mud.max(0.5);
        if water < 0.01 {
            continue;
        }
        for m in across(8).map(|m| m * MUD_BUMPS) {
            let at = h + (m - h) * mud;
            sum += smooth(water + 0.01, water - 0.04, at);
        }
    }
    sum / 64.0
}

/// How much of the ground looks under water with `depth_m` of standing water on it
/// (`terrain.wgsl`: water from 0.5 mm, its edge raggedly ±1 cm, covering where that is over
/// 1.5 cm deep), averaged over the edge's raggedness. A fifth of the ground at 1 mm, half at
/// about 8 mm, all of it from about 2.5 cm.
pub fn visible_puddle(depth_m: f32) -> f32 {
    if depth_m <= 0.0005 {
        return 0.0;
    }
    across(16)
        .map(|n| smooth(0.0, 0.015, depth_m + (n - 0.5) * 0.02))
        .sum::<f32>()
        / 16.0
}

/// What a material wears to under many feet, as a footstep hears it. Mirrors the terrain's
/// kinds of wear without depending on it: grass, leaf litter and soil wear to bare earth,
/// snow packs down; mud stays mud, and sand, gravel and hard ground sound the same worn or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathGround {
    /// Turf and soil: bare, trodden earth (mud when wet).
    Earth,
    /// Snow: a packed track.
    Snow,
    /// Sounds the same however worn.
    Unchanged,
}

impl PathGround {
    pub fn of(m: &SurfaceMaterial) -> Self {
        match m.name.as_str() {
            "grass" | "leaves" | "moss" | "turf" | "dirt" | "soil" | "regolith" | "ash" => {
                Self::Earth
            }
            "snow" => Self::Snow,
            "mud" | "sand" | "gravel" | "scree" | "pebbles" | "default" => Self::Unchanged,
            _ => match m.deformation {
                Deformation::Flatten { .. } => Self::Earth,
                Deformation::Plastic { depth_m } if depth_m < 0.03 => Self::Earth,
                Deformation::Snow => Self::Snow,
                _ => Self::Unchanged,
            },
        }
    }
}

/// A worn path under one step ([`FootstepSurfaces::worn_path`]): how far the step has gone
/// from its ground's own sound to the path's, and what the path sounds like. Synthesis blends
/// the two ([`WornPath::apply`]); recorded takes play the ground's and the path's recordings
/// together at `1 - t` and `t` of the power
/// ([`FootstepSamples::recorded`](crate::samples::FootstepSamples::recorded)), the layers
/// on top making up the rest of the blend.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WornPath {
    /// 0 the ground's own sound .. 1 the path's ([`path_blend`] of the wear; 0 on ground
    /// that sounds the same worn).
    pub t: f32,
    /// The path's sound before the ground's state: bare earth (turning to mud with
    /// wetness) or packed snow.
    pub sound: SurfaceSound,
    /// Name of the path's surface, whose recordings it plays: `path` or `packed_snow`.
    pub path: &'static str,
    /// How much of the earth path has turned to mud (0 dry .. 1 soaked): its recorded steps
    /// play an earth take and a mud take together, mud's at that share of the power.
    pub mud: f32,
    /// How packed snow lying here is (0..1, the same blend of the wear): fresh snow on any
    /// ground packs where people walk.
    pub packed: f32,
    /// What snow lying here sounds like (fresh snow packed by `packed`), for
    /// [`SurfaceSound::with_state`].
    pub snow: SurfaceSound,
    /// How much water the path's surface soaks up (bare earth more than turf).
    pub absorbency: f32,
}

impl WornPath {
    /// No path: the ground as it is.
    pub const NONE: WornPath = WornPath {
        t: 0.0,
        sound: SurfaceSound::SILENT,
        path: "path",
        mud: 0.0,
        packed: 0.0,
        snow: SurfaceSound::SILENT,
        absorbency: 0.0,
    };

    /// `dry` (the ground's own sound) with the path blended in.
    pub fn apply(&self, dry: &SurfaceSound) -> SurfaceSound {
        if self.t <= 0.0 {
            *dry
        } else {
            dry.blend(&self.sound, self.t)
        }
    }

    /// The ground's absorbency (`material`'s) with the path's blended in.
    pub fn absorbency(&self, material: f32) -> f32 {
        if self.t <= 0.0 {
            material
        } else {
            material + (self.absorbency - material) * self.t
        }
    }
}

/// One footstep (or paw, hoof, wheel bump, body fall) to synthesize.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Step {
    pub surface: SurfaceSound,
    pub kind: ContactKind,
    /// How hard: about 1 for an adult walking, 2 running, 0.3 a cat.
    pub intensity: f32,
    /// Seconds from heel strike to toe strike (shorter when running).
    pub roll: f32,
    pub seed: u64,
    /// Who steps (a hash of the walker, 0 for nobody in particular): each walker keeps its
    /// own [`Shoe`] step after step.
    pub walker: u64,
}

/// What a walker's footwear and gait do to every one of its steps: a little higher or lower,
/// brighter or duller, heavier on the heel or lighter. Two people walking side by side sound
/// like two people, and each like themselves step after step (games give each character its
/// own footwear for the same reason).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shoe {
    /// Pitch factor (about 0.9 to 1.1).
    pub pitch: f32,
    /// Brightness factor (about 0.85 to 1.15).
    pub brightness: f32,
    /// Heel weight factor (about 0.8 to 1.2).
    pub heel: f32,
}

impl Shoe {
    /// Nobody in particular.
    pub const PLAIN: Self = Self {
        pitch: 1.0,
        brightness: 1.0,
        heel: 1.0,
    };

    /// The shoe of `walker` (0: [`Self::PLAIN`]).
    pub fn of(walker: u64) -> Self {
        if walker == 0 {
            return Self::PLAIN;
        }
        let mut rng = Noise::new(walker ^ 0x540E_5EED_0F0F_EE70);
        Self {
            pitch: rng.range(0.9, 1.1),
            brightness: rng.range(0.85, 1.15),
            heel: rng.range(0.8, 1.2),
        }
    }
}

impl Step {
    /// Intensity and timing from a ground contact's load (kg) and speed (m/s).
    pub fn from_contact(
        surface: SurfaceSound,
        kind: ContactKind,
        load_kg: f32,
        speed: f32,
        seed: u64,
    ) -> Self {
        let weight = (load_kg.max(1.0) / 75.0).sqrt();
        let pace = (speed.max(0.0) / 1.4).clamp(0.0, 3.5);
        let intensity = (weight * (0.6 + 0.4 * pace)).clamp(0.12, 3.0);
        let run = ((speed - 1.6) / 3.4).clamp(0.0, 1.0);
        Self {
            surface,
            kind,
            intensity,
            roll: 0.11 - 0.06 * run,
            seed,
            walker: 0,
        }
    }

    /// The same step, taken by `walker` (see [`Shoe`]).
    pub fn by(mut self, walker: u64) -> Self {
        self.walker = walker;
        self
    }

    /// A single hit of `strength` (≈ 1 a dropped crate, 3 a heavy slam).
    pub fn impact(surface: SurfaceSound, strength: f32, seed: u64) -> Self {
        Self {
            surface,
            kind: ContactKind::Body,
            intensity: strength.clamp(0.05, 4.0),
            roll: 0.0,
            seed,
            walker: 0,
        }
    }
}

// ---------------------------------------------------------------- layers

/// Attack–decay envelope (linear attack, exponential decay).
#[derive(Debug, Clone, Copy, Default)]
struct Env {
    level: f32,
    peak: f32,
    attack_left: u32,
    attack_step: f32,
    decay: f32,
}

impl Env {
    fn trigger(&mut self, fs: f32, peak: f32, attack: f32, t60: f32) {
        let a = (attack * fs).max(1.0) as u32;
        self.peak = self.level.max(peak);
        self.attack_left = a;
        self.attack_step = (self.peak - self.level) / a as f32;
        self.decay = decay_coef(fs, t60);
    }

    #[inline]
    fn next(&mut self) -> f32 {
        if self.attack_left > 0 {
            self.level += self.attack_step;
            self.attack_left -= 1;
        } else {
            self.level *= self.decay;
        }
        self.level
    }

    fn active(&self) -> bool {
        self.attack_left > 0 || self.level > 1e-4
    }
}

struct Thump {
    phase: f32,
    f0: f32,
    f: f32,
    env: Env,
    noise_env: Env,
    lp: Biquad,
    t60: f32,
    /// Seconds to the heel's peak.
    attack: f32,
}

impl Thump {
    fn new(fs: f32, s: &SurfaceSound, kind: ContactKind, rng: &mut Noise) -> Self {
        let body = if kind == ContactKind::Body { 0.6 } else { 1.0 };
        Self {
            phase: 0.0,
            f0: (58.0 + 45.0 * s.brightness) * s.pitch * body * rng.range(0.92, 1.08),
            f: 0.0,
            env: Env::default(),
            noise_env: Env::default(),
            lp: Biquad::lowpass(fs, 180.0 + 260.0 * s.brightness, 0.8),
            t60: (0.16 - 0.08 * s.brightness)
                * match kind {
                    ContactKind::Body => 1.8,
                    // A foot plants flatter or sharper, the ground takes it a little
                    // differently each time.
                    ContactKind::Foot | ContactKind::Paw => rng.range(0.7, 1.35),
                    _ => 1.0,
                },
            attack: match kind {
                ContactKind::Foot | ContactKind::Paw => rng.range(0.0015, 0.007),
                _ => 0.002,
            },
        }
    }

    fn strike(&mut self, fs: f32, s: f32) {
        self.env.trigger(fs, s, self.attack, self.t60);
        self.noise_env.trigger(fs, s * 0.8, 0.001, self.t60 * 0.6);
        self.f = self.f0 * 1.7;
    }

    #[inline]
    fn next(&mut self, fs: f32, rng: &mut Noise) -> f32 {
        self.f += (self.f0 - self.f) * 0.004;
        self.phase += std::f32::consts::TAU * self.f / fs;
        if self.phase > std::f32::consts::TAU {
            self.phase -= std::f32::consts::TAU;
        }
        self.env.next() * self.phase.sin() + self.lp.process(rng.white()) * self.noise_env.next()
    }

    fn active(&self) -> bool {
        self.env.active() || self.noise_env.active()
    }
}

/// A short noise burst for transients.
#[derive(Debug, Clone, Copy, Default)]
struct Burst {
    left: u32,
    len: u32,
    amp: f32,
}

impl Burst {
    fn trigger(&mut self, fs: f32, secs: f32, amp: f32) {
        self.len = (secs * fs).max(1.0) as u32;
        self.left = self.len;
        self.amp = amp;
    }

    #[inline]
    fn next(&mut self, rng: &mut Noise) -> f32 {
        if self.left == 0 {
            return 0.0;
        }
        let e = self.left as f32 / self.len as f32;
        self.left -= 1;
        rng.white() * self.amp * e * e
    }
}

struct Click {
    burst: Burst,
    hp: Biquad,
    knock: Resonator,
    knock2: Resonator,
    len: f32,
}

impl Click {
    fn new(fs: f32, s: &SurfaceSound, rng: &mut Noise) -> Self {
        let b = s.brightness;
        Self {
            burst: Burst::default(),
            hp: Biquad::highpass(fs, 700.0 + 3_500.0 * b, 0.7),
            knock: Resonator::new(
                fs,
                (380.0 + 500.0 * b) * s.pitch * rng.range(0.9, 1.1),
                0.035,
            ),
            knock2: Resonator::new(
                fs,
                (1_300.0 + 1_800.0 * b) * s.pitch * rng.range(0.9, 1.1),
                0.018,
            ),
            len: 0.0025 - 0.0012 * b,
        }
    }

    fn strike(&mut self, fs: f32, s: f32) {
        self.burst.trigger(fs, self.len, s);
    }

    #[inline]
    fn next(&mut self, rng: &mut Noise) -> f32 {
        let x = self.burst.next(rng);
        self.hp.process(x) + self.knock.process(x) * 1.1 + self.knock2.process(x) * 0.7
    }

    fn active(&self) -> bool {
        self.burst.left > 0 || !self.knock.quiet() || !self.knock2.quiet()
    }
}

struct Scuff {
    env: Env,
    bp: Biquad,
    hp: Biquad,
    t60: f32,
}

impl Scuff {
    fn new(fs: f32, s: &SurfaceSound, rng: &mut Noise) -> Self {
        Self {
            env: Env::default(),
            bp: Biquad::bandpass(
                fs,
                (1_400.0 + 3_000.0 * s.brightness) * rng.range(0.85, 1.15),
                0.9,
            ),
            hp: Biquad::highpass(fs, 400.0, 0.7),
            t60: rng.range(0.05, 0.11),
        }
    }

    fn strike(&mut self, fs: f32, s: f32) {
        self.env.trigger(fs, s, 0.006, self.t60);
    }

    #[inline]
    fn next(&mut self, rng: &mut Noise) -> f32 {
        let e = self.env.next();
        if e < 1e-5 {
            return 0.0;
        }
        self.bp.process(self.hp.process(rng.white())) * e
    }

    fn active(&self) -> bool {
        self.env.active()
    }
}

/// How a grain layer's density evolves after a strike.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shape {
    /// Builds up as the material compacts, then stops (snow).
    Compact,
    /// Dies away (gravel settling).
    Decay,
    /// Rises and falls (leaves, sand).
    Swell,
}

const GRAIN_SLOTS: usize = 4;

/// Stochastic grains through a small resonant filter bank (Cook's PhISEM idea): snow, gravel,
/// leaves, sand and glass are all "many tiny collisions" with different densities, sizes and
/// resonances.
struct Grains {
    filters: [Biquad; 3],
    tuning: [(f32, f32); 3],
    jitter: f32,
    weights: [f32; 3],
    rate: f32,
    burst: (f32, f32),
    power: f32,
    shape: Shape,
    dur: f32,
    gain: f32,
    // state
    t: u32,
    dur_samples: u32,
    strength: f32,
    slots: [(Burst, usize); GRAIN_SLOTS],
    next_slot: usize,
    running: bool,
}

impl Grains {
    #[allow(clippy::too_many_arguments)]
    fn new(
        fs: f32,
        freqs: [(f32, f32); 3],
        weights: [f32; 3],
        rate: f32,
        burst: (f32, f32),
        power: f32,
        shape: Shape,
        dur: f32,
        gain: f32,
    ) -> Self {
        Self {
            filters: freqs.map(|(f, q)| Biquad::bandpass(fs, f, q)),
            tuning: freqs,
            jitter: 0.25,
            weights,
            rate,
            burst,
            power,
            shape,
            dur,
            gain,
            t: 0,
            dur_samples: 1,
            strength: 0.0,
            slots: [(Burst::default(), 0); GRAIN_SLOTS],
            next_slot: 0,
            running: false,
        }
    }

    fn strike(&mut self, fs: f32, s: f32, dur_scale: f32) {
        self.t = 0;
        self.dur_samples = (self.dur * dur_scale * fs).max(1.0) as u32;
        self.strength = s;
        self.running = true;
    }

    fn density(&self) -> f32 {
        let x = self.t as f32 / self.dur_samples as f32;
        match self.shape {
            Shape::Compact => {
                if x < 1.0 {
                    0.25 + 0.75 * x.powf(0.6)
                } else {
                    (-(x - 1.0) * 25.0).exp()
                }
            }
            Shape::Decay => (-x * 3.0).exp(),
            Shape::Swell => {
                if x < 1.0 {
                    (x * std::f32::consts::PI).sin().max(0.0)
                } else {
                    0.0
                }
            }
        }
    }

    #[inline]
    fn next(&mut self, fs: f32, rng: &mut Noise) -> f32 {
        if self.running {
            let d = self.density();
            if d < 1e-3 && self.t > self.dur_samples {
                self.running = false;
            } else {
                // Poisson arrivals: a grain this sample with probability rate / fs.
                let rate = self.rate * d * (0.6 + 0.4 * self.strength.min(2.0));
                if rng.uniform() * fs < rate {
                    let amp = rng.uniform().powf(self.power) * self.strength;
                    let len = rng.range(self.burst.0, self.burst.1);
                    let slot = &mut self.slots[self.next_slot];
                    slot.0.trigger(fs, len, amp);
                    let k = (rng.next_u32() % 3) as usize;
                    slot.1 = k;
                    // Every pebble or crystal rings a little differently.
                    if self.jitter > 0.0 && amp > 0.05 * self.strength {
                        let (f, q) = self.tuning[k];
                        let j = rng.range(1.0 - self.jitter, 1.0 + self.jitter);
                        self.filters[k].retune(Biquad::bandpass(fs, f * j, q));
                    }
                    self.next_slot = (self.next_slot + 1) % GRAIN_SLOTS;
                }
            }
            self.t += 1;
        }
        let mut x = [0.0f32; 3];
        for (b, f) in &mut self.slots {
            if b.left > 0 {
                x[*f] += b.next(rng);
            }
        }
        let mut y = 0.0;
        for ((f, x), w) in self.filters.iter_mut().zip(x).zip(self.weights) {
            y += f.process(x) * w;
        }
        y * self.gain
    }

    fn active(&self) -> bool {
        self.running || self.slots.iter().any(|(b, _)| b.left > 0)
    }
}

struct Rustle {
    env: Env,
    flutter: Biquad,
    hp: Biquad,
    bp: Biquad,
    body: Biquad,
}

impl Rustle {
    fn new(fs: f32, s: &SurfaceSound, rng: &mut Noise) -> Self {
        Self {
            env: Env::default(),
            flutter: Biquad::lowpass(fs, 35.0, 0.7),
            hp: Biquad::highpass(fs, 1_600.0, 0.7),
            bp: Biquad::bandpass(
                fs,
                (3_200.0 + 2_500.0 * s.brightness) * rng.range(0.85, 1.15),
                0.55,
            ),
            body: Biquad::bandpass(fs, 850.0 * rng.range(0.8, 1.2), 0.8),
        }
    }

    fn strike(&mut self, fs: f32, s: f32, t60: f32) {
        self.env.trigger(fs, s, 0.02, t60);
    }

    #[inline]
    fn next(&mut self, rng: &mut Noise) -> f32 {
        let e = self.env.next();
        let am = 0.25 + 9.0 * self.flutter.process(rng.white()).abs();
        if e < 1e-5 {
            return 0.0;
        }
        let n = rng.white();
        (self.bp.process(self.hp.process(n)) * 1.6 + self.body.process(n) * 0.35) * e * am
    }

    fn active(&self) -> bool {
        self.env.active()
    }
}

struct Squelch {
    env: Env,
    lp: Biquad,
    slap: Burst,
    slap_bp: Biquad,
    t: u32,
    f_start: f32,
    f_end: f32,
    q: f32,
}

impl Squelch {
    fn new(fs: f32, s: &SurfaceSound, rng: &mut Noise) -> Self {
        let f_end = (220.0 + 120.0 * s.brightness) * s.pitch * rng.range(0.85, 1.15);
        Self {
            env: Env::default(),
            lp: Biquad::lowpass(fs, 1_000.0, 6.0),
            slap: Burst::default(),
            slap_bp: Biquad::bandpass(fs, 1_300.0 * rng.range(0.8, 1.2), 1.0),
            t: u32::MAX,
            f_start: f_end * rng.range(3.5, 5.0),
            f_end,
            q: rng.range(5.0, 9.0),
        }
    }

    fn strike(&mut self, fs: f32, s: f32) {
        self.env.trigger(fs, s, 0.006, 0.28);
        self.slap.trigger(fs, 0.012, s * 0.8);
        self.t = 0;
    }

    #[inline]
    fn next(&mut self, fs: f32, rng: &mut Noise) -> f32 {
        if self.t != u32::MAX {
            if self.t.is_multiple_of(16) {
                let tt = self.t as f32 / fs;
                let f = self.f_end + (self.f_start - self.f_end) * (-tt / 0.045).exp();
                self.lp.retune(Biquad::lowpass(fs, f, self.q));
            }
            self.t = self.t.saturating_add(1);
        }
        let e = self.env.next();
        let wet = self.slap_bp.process(self.slap.next(rng));
        if e < 1e-5 {
            return wet;
        }
        self.lp.process(rng.white() * e) * 0.35 + wet
    }

    fn active(&self) -> bool {
        self.env.active() || self.slap.left > 0
    }
}

const MAX_BUBBLES: usize = 24;

/// Bubbles: splashes, mud gloops and suction pops.
struct Bubbles {
    list: Vec<Bubble>,
}

impl Bubbles {
    fn new() -> Self {
        Self {
            list: Vec::with_capacity(MAX_BUBBLES),
        }
    }

    fn add(&mut self, b: Bubble) {
        if self.list.len() < MAX_BUBBLES {
            self.list.push(b);
        } else if let Some(slot) = self.list.iter_mut().find(|b| b.done()) {
            *slot = b;
        }
    }

    #[inline]
    fn next(&mut self) -> f32 {
        let mut y = 0.0;
        for b in &mut self.list {
            if !b.done() {
                y += b.process();
            }
        }
        y
    }

    fn active(&self) -> bool {
        self.list.iter().any(|b| !b.done())
    }
}

struct Splash {
    spray: Env,
    spray_bp: Biquad,
    slosh: Env,
    slosh_lp: Biquad,
}

impl Splash {
    fn new(fs: f32, rng: &mut Noise) -> Self {
        Self {
            spray: Env::default(),
            spray_bp: Biquad::bandpass(fs, 2_800.0 * rng.range(0.8, 1.25), 0.7),
            slosh: Env::default(),
            slosh_lp: Biquad::lowpass(fs, 520.0, 0.9),
        }
    }

    /// `bubble_gain` scales the bubbles (the spray and slosh are scaled by the layer weight
    /// where they are mixed).
    fn strike(
        &mut self,
        fs: f32,
        s: f32,
        deep: f32,
        bubble_gain: f32,
        bubbles: &mut Bubbles,
        rng: &mut Noise,
    ) {
        self.spray.trigger(fs, s, 0.002, 0.11);
        self.slosh
            .trigger(fs, s * (0.3 + deep), 0.015, 0.25 + 0.3 * deep);
        let n = (3.0 + 9.0 * s.min(1.5)) as usize;
        for _ in 0..n {
            let r = rng.range(0.0012, 0.006) * (1.0 + deep);
            let amp = rng.uniform().powi(2) * s * 0.5 * bubble_gain;
            bubbles.add(Bubble::new(fs, r, amp, 0.1, rng.range(0.0, 0.09)));
        }
    }

    #[inline]
    fn next(&mut self, rng: &mut Noise) -> f32 {
        let a = self.spray.next();
        let b = self.slosh.next();
        if a < 1e-5 && b < 1e-5 {
            return 0.0;
        }
        let n = rng.white();
        self.spray_bp.process(n) * a * 0.9 + self.slosh_lp.process(n) * b * 0.7
    }

    fn active(&self) -> bool {
        self.spray.active() || self.slosh.active()
    }
}

/// A bank of resonant modes struck by a short burst: planks, metal, hooves.
struct Modes {
    modes: Vec<(Resonator, f32)>,
    burst: Burst,
    lp: Biquad,
}

impl Modes {
    fn new(fs: f32, f0: f32, ratios: &[f32], t60s: &[f32], gains: &[f32], rng: &mut Noise) -> Self {
        let modes = ratios
            .iter()
            .zip(t60s)
            .zip(gains)
            .map(|((r, t), g)| {
                (
                    Resonator::new(
                        fs,
                        f0 * r * rng.range(0.97, 1.03),
                        t * rng.range(0.85, 1.15),
                    ),
                    *g,
                )
            })
            .collect();
        Self {
            modes,
            burst: Burst::default(),
            lp: Biquad::lowpass(fs, 5_000.0, 0.7),
        }
    }

    fn strike(&mut self, fs: f32, s: f32) {
        self.burst.trigger(fs, 0.0015, s);
    }

    #[inline]
    fn next(&mut self, rng: &mut Noise) -> f32 {
        let x = self.lp.process(self.burst.next(rng));
        let mut y = 0.0;
        for (r, g) in &mut self.modes {
            y += r.process(x) * *g;
        }
        y
    }

    fn active(&self) -> bool {
        self.burst.left > 0 || self.modes.iter().any(|(r, _)| !r.quiet())
    }
}

/// Cold snow's squeak: crystals sticking and slipping as they are pressed, a short rough
/// chirp. Mostly noise in a narrow band around 0.7-1.4 kHz (a new band each strike), with a
/// little jittery tone and stick-slip roughness on top, so it never sounds like an
/// oscillator.
struct Squeak {
    phase: f32,
    f0: f32,
    f: f32,
    env: Env,
    wobble: Biquad,
    rough: Biquad,
    band: Biquad,
    band2: Biquad,
}

impl Squeak {
    fn new(fs: f32, rng: &mut Noise) -> Self {
        let f0 = rng.range(700.0, 1_400.0);
        Self {
            phase: 0.0,
            f0,
            f: f0,
            env: Env::default(),
            wobble: Biquad::lowpass(fs, 45.0, 0.7),
            rough: Biquad::lowpass(fs, 160.0, 0.7),
            band: Biquad::bandpass(fs, f0, 3.5),
            band2: Biquad::bandpass(fs, f0 * 2.1, 4.0),
        }
    }

    /// `dur` sets the chirp's length (s); every strike lands at a slightly different pitch.
    fn strike(&mut self, fs: f32, s: f32, dur: f32, rng: &mut Noise) {
        self.f = self.f0 * rng.range(0.85, 1.18);
        self.band = Biquad::bandpass(fs, self.f, 3.5);
        self.band2 = Biquad::bandpass(fs, self.f * rng.range(1.9, 2.3), 4.0);
        self.env.trigger(
            fs,
            s,
            dur * rng.range(0.1, 0.2),
            dur * rng.range(0.35, 0.55),
        );
    }

    #[inline]
    fn next(&mut self, fs: f32, rng: &mut Noise) -> f32 {
        let e = self.env.next();
        if e < 1e-5 {
            return 0.0;
        }
        let n = rng.white();
        // Narrow-band noise (gain makes up for the band's share of white noise's power).
        let band = (self.band.process(n) + 0.5 * self.band2.process(n)) * 9.5;
        // A faint tone that wanders fast (about 9 % rms).
        let f = self.f * (1.0 + 3.0 * self.wobble.process(rng.white()));
        self.phase = (self.phase + f / fs).fract();
        let tone = (self.phase * std::f32::consts::TAU).sin() * 0.8;
        // Stick-slip: the level stutters.
        let rough = (0.4 + 6.0 * self.rough.process(rng.white()).abs()).min(1.6);
        (band + tone) * rough * e
    }

    fn active(&self) -> bool {
        self.env.active()
    }
}

// ---------------------------------------------------------------- the footstep

#[derive(Debug, Clone, Copy, PartialEq)]
enum Strike {
    Heel,
    Toe,
    Lift,
}

/// A synthesized footstep or impact. See the [module docs](self).
pub struct FootstepSound {
    fs: f32,
    rng: Noise,
    s: SurfaceSound,
    kind: ContactKind,
    intensity: f32,
    /// The foot drags as it lands: the scuff starts at the heel, not the toe.
    dragged: bool,
    /// How long leaves and grass keep rustling after this step (× the surface's own).
    linger: f32,
    gain: f32,
    strikes: [(u32, Strike, f32); 4],
    strike_count: usize,
    t: u32,
    end_after: u32,
    max_len: u32,
    thump: Thump,
    click: Click,
    scuff: Scuff,
    grit: Grains,
    crunch: Grains,
    crackle: Grains,
    hiss: Grains,
    rustle: Rustle,
    squelch: Squelch,
    splash: Splash,
    bubbles: Bubbles,
    hollow: Modes,
    ring: Modes,
    squeak: Squeak,
    hp: Biquad,
    sample: Option<SampleVoice>,
    /// How loud the splash's bubbles are: 1 when synthesized whole (the splash layer's weight
    /// only scales its spray), the splash weight over a recording, which has its own.
    splash_bubbles: f32,
    /// Highest the synthesized layers may peak (0: unlimited), and the limiter's envelope and
    /// release coefficient.
    ceiling: f32,
    limit_env: f32,
    limit_release: f32,
}

impl FootstepSound {
    /// A footstep that plays a recorded take, with `step`'s layers synthesized on top (pass
    /// the step [`FootstepSamples::recorded`](crate::samples::FootstepSamples::recorded)
    /// returns, whose layers are only what the recording lacks).
    pub fn with_sample(fs: f32, step: &Step, sample: &StepSample) -> Self {
        let mut me = Self::build(fs, step, true);
        me.splash_bubbles = step.surface.splash.min(1.0);
        let voice = SampleVoice::new(fs, sample);
        me.max_len = me.max_len.max(voice.remaining() + 64);
        me.sample = Some(voice);
        me
    }

    pub fn new(fs: f32, step: &Step) -> Self {
        Self::build(fs, step, false)
    }

    /// `over_take`: the step's layers play over a recorded take, which has its own clack.
    fn build(fs: f32, step: &Step, over_take: bool) -> Self {
        let mut rng = Noise::new(step.seed);
        let mut s = step.surface;
        let kind = step.kind;
        let mut hollow_pitch = s.pitch;
        match kind {
            ContactKind::Paw => {
                s.click *= 0.25;
                s.scuff *= 0.3;
                s.thump *= 0.6;
                s.suction *= 0.5;
            }
            ContactKind::Hoof => {
                // A shod hoof's clack and hollow knock, unless a recorded hoof (which has its
                // own) plays under the layers.
                if over_take {
                    s.click *= 1.6;
                } else {
                    s.click = s.click.max(0.6) * 1.6;
                    s.hollow += 0.6;
                }
                hollow_pitch *= 4.0;
                s.scuff *= 0.5;
            }
            ContactKind::Wheel | ContactKind::Track => {
                s.thump *= 1.4;
                s.grit *= 1.5;
                s.crunch *= 1.2;
                s.click *= 0.4;
                s.rustle *= 0.6;
            }
            ContactKind::Body => {
                s.thump *= 2.0;
                s.scuff *= 0.3;
            }
            ContactKind::Foot => {}
        }
        if over_take {
            // A recorded step has its own crunch: the squeak stays under it.
            s.squeak *= 0.4;
        }
        // No two steps alike (a foot lands a little harder or flatter, on a different patch
        // of ground each time), and each walker in its own shoes.
        let mut dragged = false;
        if matches!(kind, ContactKind::Foot | ContactKind::Paw) {
            let shoe = Shoe::of(step.walker);
            s.pitch *= shoe.pitch * rng.range(0.93, 1.07);
            s.brightness *= shoe.brightness * rng.range(0.78, 1.25);
            s.thump *= shoe.heel * rng.range(0.8, 1.2);
            s.click *= rng.range(0.7, 1.3);
            s.scuff *= rng.range(0.7, 1.3);
            for grain in [&mut s.grit, &mut s.crunch, &mut s.crackle, &mut s.rustle] {
                *grain *= rng.range(0.75, 1.25);
            }
            // Now and then the foot drags as it lands.
            if kind == ContactKind::Foot && rng.chance(SCUFFED_STEPS) {
                s.scuff = s.scuff.max(0.15) * 2.2;
                dragged = true;
            }
        }
        let b = s.brightness;
        let bright = 0.7 + 0.6 * b;
        let i = step.intensity.max(0.05);
        // Some steps land flat (heel and toe nearly as one), most roll heel to toe.
        let flat = if kind == ContactKind::Foot && rng.chance(FLAT_STEPS) {
            0.45
        } else {
            1.0
        };
        let roll = (step.roll * flat * rng.range(0.75, 1.3) * fs) as u32;
        let mut strikes = [(0u32, Strike::Heel, 0.0f32); 4];
        let count;
        match kind {
            ContactKind::Foot => {
                strikes[0] = (0, Strike::Heel, 1.0);
                strikes[1] = (roll, Strike::Toe, rng.range(0.2, 0.9));
                strikes[2] = (roll + (rng.range(0.12, 0.2) * fs) as u32, Strike::Lift, 1.0);
                count = 3;
            }
            ContactKind::Paw => {
                let gap = (rng.range(0.03, 0.05) * fs) as u32;
                strikes[0] = (0, Strike::Heel, 0.7);
                strikes[1] = (gap, Strike::Toe, 0.55);
                strikes[2] = (gap + (0.1 * fs) as u32, Strike::Lift, 0.6);
                count = 3;
            }
            ContactKind::Body => {
                strikes[0] = (0, Strike::Heel, 1.0);
                if step.roll > 0.0 || i > 1.0 {
                    strikes[1] = ((rng.range(0.07, 0.11) * fs) as u32, Strike::Toe, 0.3);
                    count = 2;
                } else {
                    count = 1;
                }
            }
            _ => {
                strikes[0] = (0, Strike::Heel, 1.0);
                count = 1;
            }
        }
        let last = strikes[..count].iter().map(|s| s.0).max().unwrap_or(0);
        let body = if kind == ContactKind::Body { 1.6 } else { 1.0 };
        let mut me = Self {
            thump: Thump::new(fs, &s, kind, &mut rng),
            click: Click::new(fs, &s, &mut rng),
            scuff: Scuff::new(fs, &s, &mut rng),
            grit: Grains::new(
                fs,
                [
                    (1_400.0 * bright, 6.0),
                    (2_600.0 * bright, 7.0),
                    (4_300.0 * bright, 8.0),
                ],
                [1.0, 0.9, 0.7],
                420.0,
                (0.00015, 0.0005),
                2.0,
                Shape::Decay,
                0.13 * body,
                16.0,
            ),
            crunch: Grains::new(
                fs,
                [
                    (1_600.0 * bright * s.pitch.sqrt(), 2.0),
                    (3_200.0 * bright * s.pitch.sqrt(), 2.5),
                    (5_800.0 * bright, 2.0),
                ],
                [0.8, 1.0, 0.6],
                700.0,
                (0.0006, 0.0025),
                2.2,
                Shape::Compact,
                0.14 * body,
                3.0,
            ),
            crackle: Grains::new(
                fs,
                [
                    (2_400.0 * bright, 0.9),
                    (4_800.0 * bright, 1.1),
                    (8_500.0, 1.0),
                ],
                [0.8, 1.0, 0.6],
                170.0,
                (0.0001, 0.0004),
                3.5,
                Shape::Swell,
                0.26 * body,
                3.5,
            ),
            hiss: Grains::new(
                fs,
                [
                    (900.0 * bright, 0.7),
                    (2_200.0 * bright, 0.8),
                    (4_000.0 * bright, 0.8),
                ],
                [0.7, 1.0, 0.5],
                4_000.0,
                (0.0002, 0.0006),
                1.0,
                Shape::Swell,
                0.18 * body,
                1.0,
            ),
            rustle: Rustle::new(fs, &s, &mut rng),
            squelch: Squelch::new(fs, &s, &mut rng),
            splash: Splash::new(fs, &mut rng),
            bubbles: Bubbles::new(),
            hollow: Modes::new(
                fs,
                165.0 * hollow_pitch * rng.range(0.9, 1.1),
                &[1.0, 2.57, 4.21, 6.32],
                &[0.17, 0.11, 0.07, 0.045],
                &[1.0, 0.7, 0.5, 0.35],
                &mut rng,
            ),
            ring: Modes::new(
                fs,
                430.0 * s.pitch * rng.range(0.9, 1.1),
                &[1.0, 2.76, 5.40, 8.93, 13.34, 18.64],
                &[0.36, 0.27, 0.21, 0.15, 0.11, 0.07],
                &[0.5, 1.0, 0.8, 0.6, 0.4, 0.3],
                &mut rng,
            ),
            squeak: Squeak::new(fs, &mut rng),
            hp: Biquad::highpass(fs, 35.0, 0.7),
            sample: None,
            splash_bubbles: 1.0,
            fs,
            gain: db(s.gain_db) * 0.42 * i.powf(0.8) * db(rng.range(-1.5, 1.5)),
            ceiling: 0.0,
            limit_env: 0.0,
            limit_release: decay_coef(fs, HOOF_LIMIT_RELEASE_S),
            rng,
            s,
            kind,
            intensity: i,
            dragged,
            linger: 1.0,
            strikes,
            strike_count: count,
            t: 0,
            end_after: last + (0.06 * fs) as u32,
            max_len: last + (2.5 * fs) as u32,
        };
        if kind == ContactKind::Hoof {
            me.ceiling = me.gain * HOOF_CEILING;
        }
        if s.firmness > 0.0 {
            // Packed ground gives way less and all at once: a shorter, denser crunch.
            let f = s.firmness.clamp(0.0, 1.0);
            me.crunch.dur *= 1.0 - 0.55 * f;
            me.crunch.rate *= 1.0 + 0.8 * f;
            me.grit.dur *= 1.0 - 0.4 * f;
        }
        if matches!(kind, ContactKind::Foot | ContactKind::Paw) {
            // How long and how thickly the ground gives way under the foot changes from step
            // to step (the envelope, not only the level).
            let rng = &mut me.rng;
            for g in [&mut me.grit, &mut me.crunch, &mut me.crackle, &mut me.hiss] {
                g.dur *= rng.range(0.65, 1.5);
                g.rate *= rng.range(0.75, 1.3);
            }
            me.linger = rng.range(0.6, 1.6);
        }
        me
    }

    fn strike(&mut self, which: Strike, k: f32) {
        let fs = self.fs;
        let s = self.s;
        let i = self.intensity;
        let k = k * i.min(2.0).sqrt();
        let rng = &mut self.rng;
        let (heel, toe) = (which == Strike::Heel, which == Strike::Toe);
        if which == Strike::Lift {
            if s.suction > 0.01 {
                let amp = s.suction * rng.range(0.6, 1.0) * 0.6;
                self.bubbles.add(
                    Bubble::new(
                        fs,
                        rng.range(0.004, 0.008) * s.pitch.recip(),
                        amp,
                        rng.range(0.8, 1.6),
                        0.0,
                    )
                    .damped(2.5, fs),
                );
                self.bubbles.add(Bubble::new(
                    fs,
                    rng.range(0.002, 0.004),
                    amp * 0.4,
                    0.6,
                    rng.range(0.01, 0.03),
                ));
                self.squelch.strike(fs, s.suction * 0.35);
            }
            return;
        }
        if s.thump > 0.0 {
            self.thump.strike(fs, k * if heel { 1.0 } else { 0.45 });
        }
        if s.click > 0.0 {
            self.click.strike(fs, k);
        }
        if s.scuff > 0.0 && (toe || self.dragged || self.kind != ContactKind::Foot) {
            self.scuff.strike(fs, k);
        }
        let grain_scale = if heel { 1.0 } else { 0.7 };
        if s.grit > 0.0 {
            self.grit.strike(fs, k, grain_scale);
        }
        if s.crunch > 0.0 {
            self.crunch.strike(fs, k, grain_scale);
            if s.squeak > 0.0 {
                self.squeak.strike(fs, k, 0.13 * grain_scale, rng);
            }
        }
        if s.crackle > 0.0 {
            self.crackle.strike(fs, k, grain_scale);
        }
        if s.hiss > 0.0 {
            self.hiss.strike(fs, k, grain_scale);
        }
        if s.rustle > 0.0 {
            self.rustle
                .strike(fs, k, self.linger * if heel { 0.2 } else { 0.16 });
        }
        if s.squelch > 0.0 {
            self.squelch.strike(fs, k);
            if heel {
                let n = (1.0 + 3.0 * s.squelch.min(1.5)) as usize;
                for _ in 0..n {
                    let amp = rng.uniform() * 0.25 * k * s.squelch;
                    self.bubbles.add(
                        Bubble::new(
                            fs,
                            rng.range(0.003, 0.009),
                            amp,
                            0.3,
                            rng.range(0.005, 0.12),
                        )
                        .damped(3.0, fs),
                    );
                }
            }
        }
        if s.splash > 0.0 {
            let deep = (s.splash - 1.0).clamp(0.0, 1.0);
            self.splash
                .strike(fs, k, deep, self.splash_bubbles, &mut self.bubbles, rng);
        }
        if s.hollow > 0.0 {
            self.hollow.strike(fs, k);
        }
        if s.ring > 0.0 {
            self.ring.strike(fs, k);
        }
    }

    fn active(&self) -> bool {
        self.sample.as_ref().is_some_and(|s| s.active())
            || self.thump.active()
            || self.click.active()
            || self.scuff.active()
            || self.grit.active()
            || self.crunch.active()
            || self.crackle.active()
            || self.hiss.active()
            || self.rustle.active()
            || self.squelch.active()
            || self.splash.active()
            || self.bubbles.active()
            || self.hollow.active()
            || self.ring.active()
            || self.squeak.active()
    }
}

impl Sound for FootstepSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        let s = self.s;
        for (n, o) in out.iter_mut().enumerate() {
            if self.t >= self.max_len
                || (self.t > self.end_after && self.t.is_multiple_of(64) && !self.active())
            {
                return n;
            }
            for k in 0..self.strike_count {
                let (at, which, strength) = self.strikes[k];
                if at == self.t {
                    self.strike(which, strength);
                }
            }
            let rng = &mut self.rng;
            let mut y = 0.0;
            if s.thump > 0.0 {
                y += self.thump.next(fs, rng) * s.thump * 0.9;
            }
            if s.click > 0.0 {
                y += self.click.next(rng) * s.click * 0.45;
            }
            if s.scuff > 0.0 {
                y += self.scuff.next(rng) * s.scuff * 1.5;
            }
            if s.grit > 0.0 {
                y += self.grit.next(fs, rng) * s.grit;
            }
            if s.crunch > 0.0 {
                y += self.crunch.next(fs, rng) * s.crunch;
            }
            if s.crackle > 0.0 {
                y += self.crackle.next(fs, rng) * s.crackle;
            }
            if s.hiss > 0.0 {
                y += self.hiss.next(fs, rng) * s.hiss;
            }
            if s.rustle > 0.0 {
                y += self.rustle.next(rng) * s.rustle * 0.75;
            }
            if s.squelch > 0.0 || s.suction > 0.0 {
                y += self.squelch.next(fs, rng) * s.squelch.max(s.suction * 0.5) * 1.4;
            }
            if s.splash > 0.0 {
                y += self.splash.next(rng) * s.splash.min(2.0) * 0.6;
            }
            y += self.bubbles.next();
            if s.hollow > 0.0 {
                y += self.hollow.next(rng) * s.hollow * 0.22;
            }
            if s.ring > 0.0 {
                y += self.ring.next(rng) * s.ring * 0.1;
            }
            if s.squeak > 0.0 {
                y += self.squeak.next(fs, rng) * s.squeak * 0.4;
            }
            *o = self.hp.process(y) * self.gain;
            if let Some(sample) = &mut self.sample {
                *o += sample.next();
            }
            if self.ceiling > 0.0 {
                // An instant-attack peak limiter on the whole step, recorded or synthesized
                // (hooves, see [`HOOF_CEILING`]).
                let a = o.abs();
                self.limit_env = a.max(self.limit_env * self.limit_release);
                if self.limit_env > self.ceiling {
                    *o *= self.ceiling / self.limit_env;
                }
            }
            self.t += 1;
        }
        out.len()
    }
}

/// Highest a synthesized hoof may peak, relative to its gain. A shod hoof's clack is one
/// sharp strike: unlimited it peaked 26-31 dB over its loudness (a person's step 19-28 dB),
/// up to 5x full scale at 1 m for the trail's 500 kg horse at a walk, and drove the mixer's
/// limiter whenever a horse walked by within about 5 m. Limited, it peaks at most 0.75 at
/// 1 m, 16-20 dB over its loudness, and is still 5-9 dB louder than a person's step.
/// Share of steps where the foot drags as it lands (a scuff under the heel too).
const SCUFFED_STEPS: f32 = 0.15;

/// Share of steps that land flat-footed (the toe right after the heel).
const FLAT_STEPS: f32 = 0.2;

const HOOF_CEILING: f32 = 0.9;

/// Release of that limiter, s: it lets go before the hoof's ring, so only the clack's first
/// milliseconds are held down.
const HOOF_LIMIT_RELEASE_S: f32 = 0.01;

/// Loudness ([`crate::samples::loudness`]) of a synthesized reference step on `surface`: a
/// 75 kg walker at 1.4 m/s, averaged over four steps. Recorded takes are levelled to it, so a
/// surface sounds as loud recorded as synthesized.
pub fn reference_loudness(surface: &SurfaceSound, fs: f32) -> f32 {
    reference_loudness_of(surface, ContactKind::Foot, 1.0, fs)
}

/// [`reference_loudness`] of a `kind` of contact (a paw, a hoof) at `intensity` (see
/// [`Step::intensity`]), so recorded paws and hooves are levelled to their own synthesis.
pub fn reference_loudness_of(
    surface: &SurfaceSound,
    kind: ContactKind,
    intensity: f32,
    fs: f32,
) -> f32 {
    let mut total = 0.0;
    for seed in 1..=4u64 {
        let mut step = Step::from_contact(*surface, kind, 75.0, 1.4, seed * 7_919);
        step.intensity = intensity;
        let x = render_mono(&mut FootstepSound::new(fs, &step), 1.0, fs);
        total += crate::samples::loudness(&x, fs);
    }
    total / 4.0
}

/// Render a whole sound into a buffer (tests, tools and offline previews).
pub fn render_mono(sound: &mut dyn Sound, max_secs: f32, fs: f32) -> Vec<f32> {
    let max = (max_secs * fs) as usize;
    let mut out = vec![0.0; max];
    let mut done = 0;
    while done < max {
        let end = (done + 256).min(max);
        let n = sound.fill(&mut out[done..end]);
        done += n;
        if n < end - (done - n) {
            break;
        }
    }
    out.truncate(done);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_world::SurfaceMaterials;

    const FS: f32 = 48_000.0;

    fn step(name: &str, seed: u64) -> Vec<f32> {
        let s = SurfaceSound::preset(name).unwrap();
        let st = Step::from_contact(s, ContactKind::Foot, 75.0, 1.4, seed);
        render_mono(&mut FootstepSound::new(FS, &st), 3.0, FS)
    }

    /// Energy-weighted mean frequency from zero crossings of the derivative-free signal
    /// (cheap brightness estimate), and fraction of energy below 400 Hz via a low-pass.
    fn brightness(x: &[f32]) -> f32 {
        let energy: f32 = x.iter().map(|v| v * v).sum();
        let diff: f32 = x.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum();
        // For a sine of frequency f: diff/energy ≈ (2π f / fs)².
        (diff / energy.max(1e-12)).sqrt() * FS / std::f32::consts::TAU
    }

    fn peak(x: &[f32]) -> f32 {
        x.iter().fold(0.0f32, |m, v| m.max(v.abs()))
    }

    #[test]
    fn every_surface_makes_a_sound_of_reasonable_level_and_length() {
        for name in FootstepSurfaces::default().surfaces.keys() {
            let x = step(name, 3);
            let p = peak(&x);
            let len = x.len() as f32 / FS;
            assert!((0.03..0.95).contains(&p), "{name}: peak {p}");
            assert!((0.08..2.6).contains(&len), "{name}: {len} s");
            assert!(x.iter().all(|v| v.is_finite()), "{name}");
        }
    }

    #[test]
    fn grass_mud_and_snow_sound_different() {
        let avg = |name: &str| (0..6).map(|s| brightness(&step(name, s))).sum::<f32>() / 6.0;
        let (grass, mud, snow) = (avg("grass"), avg("mud"), avg("snow"));
        // Mud is dark and wet, grass airy, snow crisp.
        assert!(mud < grass * 0.6, "mud {mud} grass {grass}");
        assert!(mud < snow * 0.6, "mud {mud} snow {snow}");
        // Mud lasts longer (suction pop after lift-off).
        let len = |name: &str| step(name, 1).len();
        assert!(len("mud") > len("concrete"));
    }

    #[test]
    fn steps_vary() {
        let a = step("gravel", 1);
        let b = step("gravel", 2);
        let n = a.len().min(b.len());
        let diff: f32 = a[..n].iter().zip(&b[..n]).map(|(x, y)| (x - y).abs()).sum();
        assert!(diff > 1.0);
        // …and are reproducible.
        assert_eq!(step("gravel", 1), a);
    }

    /// 5 ms RMS envelope of `x`, `n` frames long.
    fn envelope(x: &[f32], n: usize) -> Vec<f32> {
        let h = (0.005 * FS) as usize;
        (0..n)
            .map(|k| {
                let c = x.get(k * h..((k + 1) * h).min(x.len())).unwrap_or(&[]);
                (c.iter().map(|v| v * v).sum::<f32>() / h as f32).sqrt()
            })
            .collect()
    }

    fn correlation(a: &[f32], b: &[f32]) -> f32 {
        let mean = |x: &[f32]| x.iter().sum::<f32>() / x.len() as f32;
        let (ma, mb) = (mean(a), mean(b));
        let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
        for (x, y) in a.iter().zip(b) {
            ab += (x - ma) * (y - mb);
            aa += (x - ma) * (x - ma);
            bb += (y - mb) * (y - mb);
        }
        ab / (aa * bb).sqrt().max(1e-12)
    }

    #[test]
    fn a_walk_is_no_machine_gun() {
        // Twelve steps of one walker: each step's envelope differs from the last, and the
        // levels spread over a few dB (synthesized grass used to be 0.94 alike step to step
        // with levels within 0.7 dB, a machine gun; recorded takes are 0.4 to 0.6 alike).
        for name in ["grass", "sand", "leaves", "dirt", "default"] {
            let s = SurfaceSound::preset(name).unwrap();
            let steps: Vec<Vec<f32>> = (0..12)
                .map(|k| {
                    let st = Step::from_contact(s, ContactKind::Foot, 75.0, 1.4, 100 + k).by(7);
                    render_mono(&mut FootstepSound::new(FS, &st), 1.0, FS)
                })
                .collect();
            let envs: Vec<Vec<f32>> = steps.iter().map(|x| envelope(x, 60)).collect();
            let alike = envs
                .windows(2)
                .map(|w| correlation(&w[0], &w[1]))
                .sum::<f32>()
                / 11.0;
            let levels: Vec<f32> = steps
                .iter()
                .map(|x| 10.0 * (x.iter().map(|v| v * v).sum::<f32>()).log10())
                .collect();
            let mean = levels.iter().sum::<f32>() / 12.0;
            let sd = (levels.iter().map(|l| (l - mean).powi(2)).sum::<f32>() / 12.0).sqrt();
            assert!(alike < 0.92, "{name}: envelopes {alike} alike");
            assert!(sd > 1.2, "{name}: levels sd {sd} dB");
        }
    }

    #[test]
    fn each_walker_keeps_its_own_shoes() {
        assert_eq!(Shoe::of(0), Shoe::PLAIN);
        assert_eq!(Shoe::of(42), Shoe::of(42));
        let shoes: Vec<Shoe> = (1..=20u64).map(Shoe::of).collect();
        // Twenty walkers, twenty pairs of shoes, all within their ranges.
        for (i, a) in shoes.iter().enumerate() {
            assert!((0.9..=1.1).contains(&a.pitch), "{a:?}");
            assert!((0.85..=1.15).contains(&a.brightness), "{a:?}");
            assert!((0.8..=1.2).contains(&a.heel), "{a:?}");
            for b in &shoes[i + 1..] {
                assert_ne!(a, b);
            }
        }
        let spread = shoes.iter().map(|s| s.pitch).fold(f32::NAN, f32::max)
            - shoes.iter().map(|s| s.pitch).fold(f32::NAN, f32::min);
        assert!(spread > 0.1, "pitches spread {spread}");
        // Same step, two walkers: two different sounds.
        let s = SurfaceSound::preset("wood").unwrap();
        let st = Step::from_contact(s, ContactKind::Foot, 75.0, 1.4, 5);
        let a = render_mono(&mut FootstepSound::new(FS, &st.by(1)), 1.0, FS);
        let b = render_mono(&mut FootstepSound::new(FS, &st.by(2)), 1.0, FS);
        assert_ne!(a, b);
    }

    #[test]
    fn running_is_louder_than_walking_and_heavier_is_louder() {
        let s = SurfaceSound::preset("concrete").unwrap();
        let render = |load: f32, speed: f32| {
            let st = Step::from_contact(s, ContactKind::Foot, load, speed, 9);
            let x = render_mono(&mut FootstepSound::new(FS, &st), 2.0, FS);
            x.iter().map(|v| v * v).sum::<f32>()
        };
        assert!(render(75.0, 5.0) > render(75.0, 1.4) * 1.5);
        assert!(render(150.0, 1.4) > render(40.0, 1.4) * 1.5);
    }

    #[test]
    fn ground_state_changes_the_sound() {
        let snow = SurfaceSound::preset("snow").unwrap();
        let grass = SurfaceSound::preset("grass").unwrap();
        let wet = grass.with_state(
            &SurfaceCell {
                wetness: 1.0,
                ..Default::default()
            },
            0.6,
            15.0,
            0.0,
            &snow,
        );
        assert!(wet.squelch > 0.2 && wet.rustle < grass.rustle);
        let puddle = grass.with_state(
            &SurfaceCell {
                puddle_m: 0.05,
                ..Default::default()
            },
            0.6,
            15.0,
            0.0,
            &snow,
        );
        assert!(puddle.splash > 0.9);
        let snowed = grass.with_state(
            &SurfaceCell {
                snow_m: 0.2,
                ..Default::default()
            },
            0.6,
            -1.0,
            0.0,
            &snow,
        );
        assert!((snowed.crunch - snow.crunch).abs() < 1e-3 && snowed.rustle < 0.01);
        let cold = snow.with_state(&SurfaceCell::default(), 0.2, -15.0, 0.0, &snow);
        assert!(cold.squeak > 0.9);
        let frozen_mud = SurfaceSound::preset("mud").unwrap().with_state(
            &SurfaceCell::default(),
            1.0,
            -10.0,
            0.0,
            &snow,
        );
        assert!(frozen_mud.click > 0.5 && frozen_mud.squelch < 0.2);
    }

    /// A walking step on default material `name` worn `wear` deep in state `cell`, as
    /// `play_footsteps` builds it.
    fn worn(name: &str, wear: f32, cell: &SurfaceCell) -> SurfaceSound {
        worn_at(name, wear, cell, 12.0)
    }

    /// [`worn`] at `temperature_c`.
    fn worn_at(name: &str, wear: f32, cell: &SurfaceCell, temperature_c: f32) -> SurfaceSound {
        let mats = SurfaceMaterials::default();
        let m = mats.get(mats.id(name).unwrap());
        let surfaces = FootstepSurfaces::default();
        let w = surfaces.worn_path(m, wear, cell);
        w.apply(&surfaces.get(m)).with_state(
            cell,
            w.absorbency(m.absorbency),
            temperature_c,
            0.0,
            &w.snow,
        )
    }

    fn render_of(s: SurfaceSound, seed: u64) -> Vec<f32> {
        let st = Step::from_contact(s, ContactKind::Foot, 75.0, 1.4, seed);
        render_mono(&mut FootstepSound::new(FS, &st), 3.0, FS)
    }

    /// Seconds the step stays within 20 dB of its peak (5 ms envelope).
    fn length_20db(x: &[f32]) -> f32 {
        let h = (0.005 * FS) as usize;
        let env: Vec<f32> = x
            .chunks(h)
            .map(|c| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt())
            .collect();
        let top = env.iter().cloned().fold(0.0, f32::max);
        env.iter().filter(|e| **e > top * 0.1).count() as f32 * h as f32 / FS
    }

    #[test]
    fn untouched_ground_sounds_exactly_as_without_wear() {
        let mats = SurfaceMaterials::default();
        let surfaces = FootstepSurfaces::default();
        let cells = [
            SurfaceCell::default(),
            SurfaceCell {
                wetness: 1.0,
                snow_m: 0.1,
                ..Default::default()
            },
        ];
        for m in &mats.materials {
            for cell in &cells {
                let w = surfaces.worn_path(m, 0.0, cell);
                let dry = surfaces.get(m);
                assert_eq!(w.t, 0.0, "{}", m.name);
                assert_eq!(w.apply(&dry), dry, "{}", m.name);
                assert_eq!(w.absorbency(m.absorbency), m.absorbency);
                assert_eq!(w.snow, surfaces.snow());
                // Barely worn (below 0.2) is still untouched.
                assert_eq!(surfaces.worn_path(m, 0.15, cell).apply(&dry), dry);
            }
        }
        let before = SurfaceSound::preset("grass").unwrap().with_state(
            &SurfaceCell::default(),
            0.6,
            12.0,
            0.0,
            &SurfaceSound::preset("snow").unwrap(),
        );
        assert_eq!(worn("grass", 0.0, &SurfaceCell::default()), before);
        assert_eq!(
            render_of(before, 5),
            render_of(worn("grass", 0.0, &SurfaceCell::default()), 5)
        );
    }

    #[test]
    fn a_worn_meadow_sounds_like_bare_earth() {
        let dry = SurfaceCell::default();
        let grass = SurfaceSound::preset("grass").unwrap();
        let dirt = SurfaceSound::preset("dirt").unwrap();
        let path = worn("grass", 1.0, &dry);
        assert_eq!(path, SurfaceSound::preset("path").unwrap());
        // Layer for layer it is dirt's, not grass's: no rustle, the earth's thud and grit.
        assert!(path.rustle < 0.01 && path.crackle < 0.01);
        assert!(path.kept(&dirt) > 0.75, "{}", path.kept(&dirt));
        assert!(path.kept(&grass) < 0.45, "{}", path.kept(&grass));
        // …and so is its sound: as dark as dirt, far darker than grass.
        let avg = |s: SurfaceSound| (0..6).map(|k| brightness(&render_of(s, k))).sum::<f32>() / 6.0;
        let (b_grass, b_path, b_dirt) = (avg(grass), avg(path), avg(dirt));
        assert!(b_path < b_grass * 0.5, "path {b_path} grass {b_grass}");
        assert!(
            (b_path / b_dirt - 1.0).abs() < 0.35,
            "path {b_path} dirt {b_dirt}"
        );
        // Half worn is half of each, and no step of wear makes a jump.
        let half = worn("grass", 0.625, &dry);
        assert!(
            (half.rustle - 0.5 * grass.rustle).abs() < 0.05,
            "{}",
            half.rustle
        );
        let mut last = grass;
        for k in 1..=40 {
            let now = worn("grass", k as f32 / 40.0, &dry);
            assert!(now.rustle <= last.rustle + 1e-6);
            assert!(
                (now.rustle - last.rustle).abs() < 0.1 && (now.thump - last.thump).abs() < 0.05
            );
            last = now;
        }
        // Rock wears to polished rock: the same sound.
        assert_eq!(
            worn("rock", 1.0, &dry),
            SurfaceSound::preset("rock").unwrap()
        );
    }

    #[test]
    fn a_worn_path_in_the_rain_is_mud() {
        let wet = SurfaceCell {
            wetness: 1.0,
            ..Default::default()
        };
        let mud = SurfaceSound::preset("mud").unwrap();
        let path = worn("grass", 1.0, &wet);
        let meadow = worn("grass", 0.0, &wet);
        assert!(
            path.squelch >= mud.squelch && path.suction > 0.5,
            "{path:?}"
        );
        assert!(path.kept(&mud) > 0.85, "{}", path.kept(&mud));
        // Wet grass only squishes; the path squelches and sucks at the boot.
        assert!(path.squelch > meadow.squelch * 1.5 && meadow.suction == 0.0);
        // Damp, it is part way.
        let damp = worn(
            "grass",
            1.0,
            &SurfaceCell {
                wetness: 0.73,
                ..Default::default()
            },
        );
        assert!(damp.suction > 0.1 && damp.suction < path.suction);
    }

    /// A path sounds like it looks (`terrain.wgsl`): damp earth stays earth until the picture
    /// turns it to mud, a soaked path splashes in its pools, and a step splashes where the
    /// ground looks under water, not only in deep water.
    #[test]
    fn mud_and_puddles_are_heard_where_they_are_seen() {
        let at = |wetness: f32, puddle_m: f32| SurfaceCell {
            wetness,
            puddle_m,
            ..Default::default()
        };
        let mats = SurfaceMaterials::default();
        let m = mats.get(mats.id("grass").unwrap());
        let surfaces = FootstepSurfaces::default();
        let mud_at = |w: f32| surfaces.worn_path(m, 1.0, &at(w, 0.0)).mud;
        // Looks damp: no mud. Looks muddy: all mud.
        assert_eq!(visible_mud(0.6), 0.0);
        assert_eq!(mud_at(0.6), 0.0);
        assert!(mud_at(0.72) > 0.2 && mud_at(0.72) < 0.7, "{}", mud_at(0.72));
        assert!(mud_at(0.85) > 0.97);
        let mut last = 0.0;
        for k in 0..=50 {
            let v = visible_mud(k as f32 / 50.0);
            assert!(v >= last - 1e-6 && v - last < 0.25);
            last = v;
        }
        // Pools only on a soaked path, about a quarter of it.
        assert_eq!(visible_pools(0.7), 0.0);
        assert!(
            (0.15..0.4).contains(&visible_pools(1.0)),
            "{}",
            visible_pools(1.0)
        );
        let soaked = worn("grass", 1.0, &at(1.0, 0.0));
        let muddy = worn("grass", 1.0, &at(0.8, 0.0));
        assert!(
            soaked.splash > muddy.splash + 0.15,
            "{} {}",
            soaked.splash,
            muddy.splash
        );
        // Standing water: a film is a few wet patches, a centimetre a puddle.
        assert_eq!(visible_puddle(0.0004), 0.0);
        assert!(visible_puddle(0.001) < 0.3);
        assert!((0.4..0.75).contains(&visible_puddle(0.008)));
        assert!(visible_puddle(0.025) > 0.97);
        let grass = |d: f32| worn("grass", 0.0, &at(0.0, d)).splash;
        assert!(grass(0.01) > 0.4, "{}", grass(0.01));
        assert!(grass(0.001) < grass(0.01) * 0.4);
    }

    #[test]
    fn trodden_snow_packs_into_a_tight_squeaky_crunch() {
        let dry = SurfaceCell::default();
        let powder = worn_at("snow", 0.0, &dry, -8.0);
        let packed = worn_at("snow", 1.0, &dry, -8.0);
        assert!(packed.crunch < powder.crunch && packed.squeak > 0.1);
        assert!(packed.firmness > 0.5 && packed.thump > powder.thump);
        // Shorter, with its crunch higher.
        let avg = |s: SurfaceSound, f: &dyn Fn(&[f32]) -> f32| {
            (0..8).map(|k| f(&render_of(s, 20 + k))).sum::<f32>() / 8.0
        };
        let (l0, l1) = (avg(powder, &length_20db), avg(packed, &length_20db));
        assert!(l1 < l0 * 0.85, "packed {l1} s, powder {l0} s");
        // Snow lying on a worn path packs too, whatever is under it.
        let covered = SurfaceCell {
            snow_m: 0.2,
            ..Default::default()
        };
        let on_path = worn_at("grass", 1.0, &covered, -8.0);
        let on_meadow = worn("grass", 0.0, &covered);
        assert!(
            on_path.squeak > 0.1 && on_path.firmness > 0.5,
            "{on_path:?}"
        );
        assert_eq!(
            on_meadow.crunch,
            SurfaceSound::preset("snow").unwrap().crunch
        );
    }

    /// Highest normalized autocorrelation at a lag of 0.6-2 ms (a 500-1700 Hz period): near
    /// 1 for a steady tone, low for noise.
    fn tonality(x: &[f32]) -> f32 {
        let e: f32 = x.iter().map(|v| v * v).sum();
        if e <= 0.0 {
            return 0.0;
        }
        ((0.0006 * FS) as usize..(0.002 * FS) as usize)
            .map(|lag| x.iter().zip(&x[lag..]).map(|(a, b)| a * b).sum::<f32>() / e)
            .fold(0.0, f32::max)
    }

    #[test]
    fn packed_snow_squeaks_only_in_the_cold_and_sounds_like_snow_not_a_tone() {
        let dry = SurfaceCell::default();
        let squeak = |t: f32| worn_at("snow", 1.0, &dry, t).squeak;
        // None in mild weather, fading in below 0 °C, all of it from -6 °C.
        assert_eq!(squeak(5.0), 0.0);
        assert_eq!(squeak(0.0), 0.0);
        assert!(squeak(-2.0) > 0.0 && squeak(-2.0) < squeak(-4.0));
        assert!((squeak(-6.0) - 0.2).abs() < 0.02, "{}", squeak(-6.0));
        // The squeak alone: short, rough and noisy rather than a whistle.
        let only = surface!(crunch: 1e-6, squeak: 1.0);
        let mut tone = 0.0;
        let mut len = 0.0;
        for k in 0..8 {
            let x = render_of(only, 40 + k);
            tone += tonality(&x) / 8.0;
            len += length_20db(&x) / 8.0;
        }
        assert!(tone < 0.6, "tonality {tone}");
        assert!(len < 0.09, "{len} s");
        // Over a recorded take it stays under the take: 8 dB down.
        let st = Step::from_contact(only, ContactKind::Foot, 75.0, 1.4, 3);
        let synth = render_mono(&mut FootstepSound::new(FS, &st), 3.0, FS);
        let over = render_mono(&mut FootstepSound::build(FS, &st, true), 3.0, FS);
        let rms = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
        assert!(rms(&over) < 0.6 * rms(&synth));
    }

    #[test]
    fn a_bare_earth_path_is_as_loud_as_the_grass_it_was_worn_into() {
        // K-weighted (the loudness recordings are levelled to) and unweighted energy over
        // the same 0.4 s, 16 reference steps each.
        let level = |s: SurfaceSound| {
            let (mut k, mut flat) = (0.0, 0.0);
            for seed in 1..=16u64 {
                let st = Step::from_contact(s, ContactKind::Foot, 75.0, 1.4, seed * 7_919);
                let x = render_mono(&mut FootstepSound::new(FS, &st), 1.0, FS);
                k += crate::samples::loudness(&x, FS).powi(2) / 16.0;
                flat += x.iter().map(|v| v * v).sum::<f32>() / (0.4 * FS) / 16.0;
            }
            (10.0 * k.log10(), 10.0 * flat.log10())
        };
        let dry = SurfaceCell::default();
        let (grass, path) = (
            level(worn("grass", 0.0, &dry)),
            level(worn("grass", 1.0, &dry)),
        );
        assert!(
            (path.0 - grass.0).abs() < 1.2,
            "K-weighted {grass:?} {path:?}"
        );
        // Its energy is low (a 70 Hz thud), so unweighted it measures a little louder.
        assert!(
            (path.1 - grass.1).abs() < 2.6,
            "unweighted {grass:?} {path:?}"
        );
    }

    #[test]
    fn unknown_materials_get_a_sensible_guess() {
        let mats = SurfaceMaterials::default();
        let mut slime = mats.get(mats.id("mud").unwrap()).clone();
        slime.name = "slime".into();
        assert_eq!(
            SurfaceSound::from_material(&slime),
            SurfaceSound::preset("mud").unwrap()
        );
        let mut steel = mats.get(mats.id("metal").unwrap()).clone();
        steel.name = "steel_deck".into();
        assert!(SurfaceSound::from_material(&steel).ring > 0.5);
    }

    #[test]
    fn recordings_get_only_the_layers_they_lack() {
        let grass = SurfaceSound::preset("grass").unwrap();
        let snow = SurfaceSound::preset("snow").unwrap();
        // Dry grass over a grass recording: a faint bed of every layer, nothing more.
        let over = grass.over_recording(&grass, 0.1);
        assert!((over.rustle - 0.1).abs() < 1e-6 && over.squelch == 0.0);
        assert_eq!(grass.kept(&grass), 1.0);
        // Wet grass keeps most of its grass and adds squelch.
        let wet = grass.with_state(
            &SurfaceCell {
                wetness: 1.0,
                ..Default::default()
            },
            0.6,
            15.0,
            0.0,
            &snow,
        );
        let over = wet.over_recording(&grass, 0.0);
        assert!(over.squelch > 0.3 && over.rustle == 0.0);
        assert!(
            (0.6..1.0).contains(&wet.kept(&grass)),
            "{}",
            wet.kept(&grass)
        );
        // Frozen mud keeps little of mud.
        let mud = SurfaceSound::preset("mud").unwrap();
        let frozen = mud.with_state(&SurfaceCell::default(), 1.0, -12.0, 0.0, &snow);
        assert!(frozen.kept(&mud) < 0.4, "{}", frozen.kept(&mud));
    }

    #[test]
    fn a_step_with_a_recording_plays_it_and_is_reproducible() {
        use crate::samples::{Gait, StepSample, Take};
        let pcm: Vec<f32> = (0..24_000)
            .map(|i| (i as f32 * 0.05).sin() * (-(i as f32) / 4_000.0).exp())
            .collect();
        let sample = StepSample {
            take: Take {
                pcm: pcm.into(),
                sample_rate: 24_000.0,
                gait: Gait::Walk,
                source: "test".into(),
                stats: Default::default(),
            },
            speed: 1.0,
            gain: 0.5,
            shelf_db: 0.0,
            lowpass_hz: 20_000.0,
            length_s: f32::INFINITY,
            under: None,
        };
        let silent = Step::from_contact(SurfaceSound::SILENT, ContactKind::Foot, 75.0, 1.4, 3);
        let render = || {
            render_mono(
                &mut FootstepSound::with_sample(FS, &silent, &sample),
                3.0,
                FS,
            )
        };
        let x = render();
        // The take (one second at 24 kHz) plays at the mixer's rate, two seconds of samples.
        assert!(
            (x.len() as f32 / FS - 1.0).abs() < 0.05,
            "{} s",
            x.len() as f32 / FS
        );
        assert!(peak(&x) > 0.3);
        assert_eq!(render(), x);
        // With layers on top it is louder than the take alone.
        let grass = Step::from_contact(
            SurfaceSound::preset("grass").unwrap(),
            ContactKind::Foot,
            75.0,
            1.4,
            3,
        );
        let y = render_mono(
            &mut FootstepSound::with_sample(FS, &grass, &sample),
            3.0,
            FS,
        );
        let e = |v: &[f32]| v.iter().map(|s| s * s).sum::<f32>();
        assert!(e(&y) > e(&x));
    }

    #[test]
    fn paws_hooves_and_bodies_render() {
        let s = SurfaceSound::preset("dirt").unwrap();
        for kind in [
            ContactKind::Paw,
            ContactKind::Hoof,
            ContactKind::Wheel,
            ContactKind::Track,
            ContactKind::Body,
        ] {
            let st = Step::from_contact(s, kind, 300.0, 3.0, 4);
            let x = render_mono(&mut FootstepSound::new(FS, &st), 3.0, FS);
            assert!(peak(&x) > 0.02, "{kind:?}");
        }
    }

    #[test]
    fn a_horse_is_louder_than_a_person_but_its_hooves_never_clip() {
        // The trail's 500 kg horse at a walk (half its weight on a landing hoof) and a 75 kg
        // walker, on the hardest grounds, at 1 m.
        for name in ["concrete", "rock", "metal", "wood", "grass"] {
            let s = SurfaceSound::preset(name).unwrap();
            let (mut hoof_peak, mut hoof, mut foot) = (0.0f32, 0.0, 0.0);
            for seed in 0..12 {
                let st = Step::from_contact(s, ContactKind::Hoof, 250.0, 1.7, seed);
                let x = render_mono(&mut FootstepSound::new(FS, &st), 3.0, FS);
                hoof_peak = hoof_peak.max(peak(&x));
                hoof += crate::samples::loudness(&x, FS);
                foot += crate::samples::loudness(&step(name, seed + 1), FS);
            }
            assert!(hoof_peak < 0.8, "{name}: a hoof peaks at {hoof_peak}");
            let louder = 20.0 * (hoof / foot).log10();
            assert!(
                (3.0..12.0).contains(&louder),
                "{name}: {louder} dB over a step"
            );
        }
    }
}
