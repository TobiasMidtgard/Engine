//! Effects as data: what an effect looks like, written as plain JSON.
//!
//! An [`EffectDesc`] is a named list of [`EmitterDesc`] layers (a fireball is a hot core, licking
//! flames, sparks and a smoke tail), plus an optional [`EffectLight`] that lights the
//! surroundings and an optional [`Trail`] ribbon. Every field has a default, so a JSON effect
//! only lists what differs:
//!
//! ```json
//! {
//!   "name": "my.sparks",
//!   "duration": 0.2,
//!   "emitters": [{
//!     "bursts": [{ "count": 80 }],
//!     "shape": { "kind": "point" },
//!     "spread_deg": 70, "speed": [4, 12], "lifetime": [0.4, 0.9],
//!     "gravity": 1, "drag": 0.4, "collide": { "kind": "bounce", "restitution": 0.4 },
//!     "sprite": "spark", "facing": "velocity", "stretch": 0.03,
//!     "color": [[0, [1, 0.7, 0.3, 1]], [1, [1, 0.2, 0.0, 0]]],
//!     "emissive": 40000, "additive": 1
//!   }]
//! }
//! ```
//!
//! Units: meters, seconds, m/s, m/s², degrees in fields named `_deg`, emissive luminance in
//! cd/m² (a candle flame ≈ 10 000, a welding arc ≈ 10⁷), lights in lumens.

use serde::{Deserialize, Serialize};

use crate::trail::Trail;

/// A color gradient over a particle's life (0 = born, 1 = dies), as `[t, [r, g, b, a]]` keys.
///
/// RGB is linear. For glowing particles it is multiplied by [`EmitterDesc::emissive`], so
/// values above 1 make a hotter core. Alpha is coverage: 0 is invisible.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Gradient(pub Vec<(f32, [f32; 4])>);

impl Default for Gradient {
    fn default() -> Self {
        Self(vec![
            (0.0, [1.0, 1.0, 1.0, 1.0]),
            (1.0, [1.0, 1.0, 1.0, 0.0]),
        ])
    }
}

impl Gradient {
    /// The same color for the whole life.
    pub fn constant(color: [f32; 4]) -> Self {
        Self(vec![(0.0, color)])
    }

    /// A gradient from keys in any order.
    pub fn new(keys: &[(f32, [f32; 4])]) -> Self {
        let mut keys = keys.to_vec();
        keys.sort_by(|a, b| a.0.total_cmp(&b.0));
        Self(keys)
    }

    /// Color at `t` (0..1), linearly interpolated between keys.
    pub fn sample(&self, t: f32) -> [f32; 4] {
        let keys = &self.0;
        let Some(first) = keys.first() else {
            return [1.0; 4];
        };
        if t <= first.0 {
            return first.1;
        }
        for pair in keys.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if t <= b.0 {
                let f = if b.0 > a.0 {
                    (t - a.0) / (b.0 - a.0)
                } else {
                    1.0
                };
                return std::array::from_fn(|i| a.1[i] + (b.1[i] - a.1[i]) * f);
            }
        }
        keys[keys.len() - 1].1
    }

    /// `N` evenly spaced samples from t = 0 to t = 1 (what the GPU reads).
    pub fn bake<const N: usize>(&self) -> [[f32; 4]; N] {
        std::array::from_fn(|i| self.sample(i as f32 / (N - 1).max(1) as f32))
    }

    /// Every key's color turned `amount` (0..1) of the way to `target`'s hue (see
    /// [`recolor_toward`]); alpha is kept.
    pub fn recolor(&mut self, target: [f32; 3], amount: f32) {
        for (_, c) in &mut self.0 {
            let [r, g, b] = recolor_toward([c[0], c[1], c[2]], target, amount);
            *c = [r, g, b, c[3]];
        }
    }
}

/// `c` turned `amount` (0..1) of the way to `target`'s hue at `c`'s own brightness, keeping a
/// little of a white-hot core where `c` is nearly white (so a recolored fireball keeps its
/// hot heart). Used to weave elements together and to tint a look for a weave the library has
/// no effect of its own for.
pub fn recolor_toward(c: [f32; 3], target: [f32; 3], amount: f32) -> [f32; 3] {
    let max = c[0].max(c[1]).max(c[2]);
    if max <= 1e-6 || amount <= 0.0 {
        return c;
    }
    let min = c[0].min(c[1]).min(c[2]);
    let sat = (max - min) / max;
    let tmax = target[0].max(target[1]).max(target[2]).max(1e-3);
    let keep = (1.0 - sat).powi(2) * 0.5;
    let a = amount.clamp(0.0, 1.0);
    std::array::from_fn(|i| {
        let to = target[i] / tmax * max * (1.0 - keep) + max * keep;
        c[i] + (to - c[i]) * a
    })
}

/// A number over a particle's life (0 = born, 1 = dies), as `[t, value]` keys.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Curve(pub Vec<(f32, f32)>);

impl Default for Curve {
    fn default() -> Self {
        Self(vec![(0.0, 1.0)])
    }
}

impl Curve {
    /// The same value for the whole life.
    pub fn constant(v: f32) -> Self {
        Self(vec![(0.0, v)])
    }

    /// A curve from keys in any order.
    pub fn new(keys: &[(f32, f32)]) -> Self {
        let mut keys = keys.to_vec();
        keys.sort_by(|a, b| a.0.total_cmp(&b.0));
        Self(keys)
    }

    /// Value at `t` (0..1), linearly interpolated between keys.
    pub fn sample(&self, t: f32) -> f32 {
        let keys = &self.0;
        let Some(first) = keys.first() else {
            return 1.0;
        };
        if t <= first.0 {
            return first.1;
        }
        for pair in keys.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if t <= b.0 {
                let f = if b.0 > a.0 {
                    (t - a.0) / (b.0 - a.0)
                } else {
                    1.0
                };
                return a.1 + (b.1 - a.1) * f;
            }
        }
        keys[keys.len() - 1].1
    }

    /// `N` evenly spaced samples from t = 0 to t = 1.
    pub fn bake<const N: usize>(&self) -> [f32; N] {
        std::array::from_fn(|i| self.sample(i as f32 / (N - 1).max(1) as f32))
    }

    /// Largest value of the curve.
    pub fn max(&self) -> f32 {
        self.0.iter().map(|k| k.1).fold(0.0, f32::max)
    }
}

/// Where new particles appear, in the emitter's local space (+Y is "up" / "forward").
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EmitShape {
    /// One point. Particles fly along `direction`, randomized by `spread_deg`.
    #[default]
    Point,
    /// Inside a sphere (or on its surface). Particles fly outward from the center.
    Sphere {
        #[serde(default = "one")]
        radius: f32,
        #[serde(default)]
        surface: bool,
    },
    /// The upper half of a sphere (domes, ground bursts). Particles fly outward.
    Hemisphere {
        #[serde(default = "one")]
        radius: f32,
    },
    /// A disc of `radius` at the base; particles fly up inside a cone of `angle_deg` around
    /// `direction` (fountains, jets, flames).
    Cone {
        #[serde(default = "default_cone_angle")]
        angle_deg: f32,
        #[serde(default)]
        radius: f32,
    },
    /// A flat ring in the local XZ plane. Particles fly outward along the ground
    /// (shockwaves, ripples, splash crowns).
    Ring {
        #[serde(default = "one")]
        radius: f32,
        #[serde(default)]
        thickness: f32,
    },
    /// A filled disc in the local XZ plane. Particles fly outward along it.
    Disc {
        #[serde(default = "one")]
        radius: f32,
    },
    /// Inside a box. Particles fly along `direction` with `spread_deg`.
    Box {
        #[serde(default = "half_meter")]
        half_extents: [f32; 3],
    },
    /// Along a line of `length` meters on the local Y axis, centered on the emitter.
    Line {
        #[serde(default = "one")]
        length: f32,
    },
}

fn one() -> f32 {
    1.0
}
fn half_meter() -> [f32; 3] {
    [0.5; 3]
}
fn default_cone_angle() -> f32 {
    25.0
}

impl EmitShape {
    /// GPU code of the shape and its three parameters.
    pub fn gpu(&self) -> [f32; 4] {
        match *self {
            EmitShape::Point => [0.0, 0.0, 0.0, 0.0],
            EmitShape::Sphere { radius, surface } => {
                [1.0, radius, if surface { 1.0 } else { 0.0 }, 0.0]
            }
            EmitShape::Hemisphere { radius } => [2.0, radius, 0.0, 0.0],
            EmitShape::Cone { angle_deg, radius } => {
                [3.0, radius, angle_deg.to_radians().cos(), 0.0]
            }
            EmitShape::Ring { radius, thickness } => [4.0, radius, thickness, 0.0],
            EmitShape::Disc { radius } => [5.0, radius, 0.0, 0.0],
            EmitShape::Box { half_extents } => {
                [6.0, half_extents[0], half_extents[1], half_extents[2]]
            }
            EmitShape::Line { length } => [7.0, length, 0.0, 0.0],
        }
    }

    /// Largest distance from the emitter a new particle can start at, meters.
    pub fn extent(&self) -> f32 {
        match *self {
            EmitShape::Point => 0.0,
            EmitShape::Sphere { radius, .. }
            | EmitShape::Hemisphere { radius }
            | EmitShape::Cone { radius, .. }
            | EmitShape::Disc { radius } => radius,
            EmitShape::Ring { radius, thickness } => radius + thickness,
            EmitShape::Box { half_extents } => len3(half_extents),
            EmitShape::Line { length } => length * 0.5,
        }
    }
}

/// How each particle is drawn (procedural, no textures needed).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sprite {
    /// A soft round glow with a hot center (magic motes, embers, light orbs).
    #[default]
    Glow,
    /// A thin hot streak; use with `facing: velocity` (sparks, tracers, rain).
    Spark,
    /// A billowing noisy puff, lit by the sun and sky (smoke, steam, mist).
    Smoke,
    /// A licking tongue of flame with a hot core (fire spells, torches).
    Flame,
    /// A shiny water drop with a highlight (splashes, fountains, rain).
    Droplet,
    /// A thin ring (shockwaves, ripples; use with `facing: horizontal` for ripples).
    Ring,
    /// A four-point star flare (glints, arcane sparks, impacts).
    Star,
    /// A rotating magic circle with runes (spell circles; use with `facing: horizontal`).
    Rune,
    /// An angular chunk (rock, wood, ice and glass debris).
    Shard,
    /// A small soft dust puff (footsteps, impacts, sand).
    Dust,
    /// Heat haze: bends the scene behind it and adds nothing of its own (fire, explosions,
    /// engines). Color alpha sets the strength.
    Haze,
    /// A billow of fire: a dense puff glowing from within, hot cracks cooling to dark smoke over
    /// its life (explosions, fire impacts, dragon breath). Use `emissive` and a low `additive`.
    Billow,
    /// A portal: the world behind it swirled into a vortex that sinks into the particle's color
    /// toward its eye, with glowing arms turning inward and a burning rim (gates, rifts). Stand
    /// it in a doorway with `facing: horizontal` and an effect turned so its up axis faces out;
    /// give it a long life and `additive` 0. `emissive` lights the arms and rim.
    Vortex,
    /// An engine's exhaust flame from the nozzle out: a white-hot core, a train of shock
    /// diamonds and a flickering tail that tears away (rockets, jets on afterburner). Use with
    /// `facing: axis`, `local_space` and a few short, overlapping particles at the nozzle, so it
    /// shimmers; its color is the flame's, whitened toward the core. The jet widens sooner and
    /// the diamonds fade as the air thins, as they do high up and in space.
    Plume,
    /// A splash's crown, ray traced inside the sprite: a thin wall of water thrown up in a ring
    /// that flares out, its rim drawn into fingers with a bead on each tip, then tears open and
    /// slumps while the jet shoots up from the middle. Glassy: it mirrors the sky and glints in
    /// the sun, and whitens where it froths. One particle per splash, still, with the effect's
    /// up axis out of the water; `size` is the crown's span at its widest and its life the
    /// whole splash. Lit; leave the color white.
    Crown,
    /// A ripple on water: a train of wavelets that bends the surface behind it and catches the
    /// sky on its crests. Use with `facing: horizontal` and let it grow over its life.
    Ripple,
    /// A patch of foam floating on water: a lace of bubbles that breaks up and thins out over
    /// its life. Use with `facing: horizontal`, lit.
    Foam,
    /// A whole fire in one sprite: turbulent heat rising through a body that narrows to a
    /// few flickering tongues and sways more the higher it gets, deep red at its rim, its color
    /// in the body and near white only in the heart. Use with `facing: axis`, `additive` about
    /// 0.5 (so it hides a little of a bright sky), a few overlapping long-lived particles
    /// standing on the fuel (`local_space`, `steady`) so it burns continuously; `stretch` is its
    /// width over its height.
    Blaze,
    /// A ball of burning gas, traced through as a volume: a lumpy body rolled into lobes that
    /// glows from inside, near white deep in and reddening outward, and chars to dark soot from
    /// the outside in over its life. Use with `facing: camera`, `lit` 1 (the soot catches the
    /// sun), a dozen or so big particles expanding as they rise.
    Fireball,
    /// A fountain's jet: a glassy rod of water rising from the nozzle, clear in the middle and
    /// mirroring the sky at its edges, streaked as it flows, swelling as it slows and breaking
    /// into beads near the top. Use with `facing: axis`, `lit` 1, `size` the jet's height,
    /// `stretch` its width over its height, and a couple of overlapping long-lived particles
    /// (`local_space`, `steady`) so it flows without a break.
    Jet,
    /// A column of light rising from a spell circle: a hollow tube of light whose walls pile up
    /// toward its edges, combed into rays that drift up and turn slowly round it, brightest at
    /// its foot and fading out as it rises (healing auras, blessings, beacons). Use with
    /// `facing: axis`, `additive` 1, `size` the column's height, `stretch` its width over its
    /// height, and a couple of overlapping long-lived particles (`local_space`, `steady`).
    Veil,
    /// A cluster of ice spikes thrust out of a surface: seven faceted, glassy spikes fanned out
    /// from one root, the middle ones tallest, deep blue at the root and pale at the tips,
    /// mirroring the sky along their ridges. They grow out in the first moments of life, cloud
    /// with cracks and thin away at its end (frost impacts, ice walls). Use with `facing:
    /// axis`, `stretch` 1, `lit` 1, `additive` 0, `size` the cluster's height and a light
    /// icy color; the effect's up axis is the way they grow.
    Crystal,
    /// An electric arc crawling out from the sprite's center along its +x: a jagged, white-hot
    /// channel in a halo with a branch forking off it, re-striking along a new path several
    /// times a second (lightning strikes, shorted machines, shock spells). Use with `facing:
    /// horizontal` to spread over the ground, `rotation_deg` 0 to 360 to scatter them, a short
    /// life, a high `emissive` and `additive` 1.
    Arc,
    /// A ball of crackling energy: a sphere about two thirds of the sprite across, near white at
    /// its heart, laced with bright filaments that writhe and turn through it, its rim glowing,
    /// in a soft halo (spell charges, wisps, energy orbs). Use with `facing: camera`, `additive`
    /// 1, a high `emissive` and a couple of overlapping long-lived particles (`local_space`,
    /// `steady`) so it never blinks.
    Plasma,
    /// A curling wisp of darkness: a ragged tongue of black smoke twisted and torn by slow
    /// noise, its edges lit by a thin rim of the layer's glow color; it thins away from its
    /// edges as it ages instead of fading (shadow magic, curses, dark trails). Use with
    /// `facing: camera` (or `axis` to stand it up), `additive` 0, a dark-tinted `color` and a
    /// moderate `emissive`: the body stays near black and only the rim glows.
    Wisp,
    /// A ball of darkness that eats light: an opaque black core with a boiling edge and a
    /// corona of the layer's color writhing round its rim (shadow bolts, voids, curse eyes).
    /// Use with `facing: camera`, `additive` 0, `emissive` for the corona, and a couple of
    /// overlapping long-lived particles (`local_space`, `steady`).
    Void,
    /// A wobbling glossy blob of thick liquid: darker toward its rim, a sharp highlight and a
    /// rim mirroring the sky, its middle lit from within by any `emissive` (blood, ichor,
    /// poison ooze). Use with `additive` 0, `lit` 1.
    Goo,
    /// A bubble on an ooze: a thin skin with a highlight and a bright rim that bursts into a
    /// ring of spray in the last tenth of its life (poison pools, boiling blood, swamps). Use
    /// with `additive` 0, `lit` 1 and a short rise.
    Bubble,
    /// A jet of fire from the nozzle out: a narrow white-hot root flaring into a widening
    /// stream of flame that flows outward, bends in slow eddies and tears into tongues at its
    /// end, deep red at its edges (flame jets, fire breath, torches in a gale). Use with
    /// `facing: axis`, `size` the jet's reach, `stretch` its width over its reach, a low
    /// `additive` (so it shows against a bright sky) and a few overlapping short-lived
    /// particles (`local_space`, `steady`) so it never repeats.
    FlameJet,
    /// A jet of mist from the nozzle out: dense where it leaves, spreading into a cone that
    /// sways, rolls in billows along its edge and breaks into patches at its end, lit by the
    /// sun with a bright and a shaded flank (frost breath, steam from a valve, a belch of
    /// gas). Use with `facing: axis`, `lit`, `size` the jet's reach and `stretch` its width
    /// over its reach.
    VaporJet,
}

impl Sprite {
    /// GPU code.
    pub fn code(self) -> f32 {
        self as u32 as f32
    }

    /// How much light passes through it (smoke 1, solid chunks 0): picks how sunlight wraps.
    pub fn translucency(self) -> f32 {
        match self {
            Sprite::Smoke | Sprite::Dust => 1.0,
            Sprite::Droplet | Sprite::Crown | Sprite::Jet | Sprite::Crystal => 0.4,
            Sprite::Shard
            | Sprite::Haze
            | Sprite::Vortex
            | Sprite::Plume
            | Sprite::Ripple
            | Sprite::Blaze
            | Sprite::Veil
            | Sprite::Arc
            | Sprite::Plasma
            | Sprite::Void
            | Sprite::FlameJet
            | Sprite::Goo => 0.0,
            _ => 0.6,
        }
    }
}

/// Which way the particle quad faces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Facing {
    /// Always faces the camera (most particles).
    #[default]
    Camera,
    /// Faces the camera but stretches along the particle's velocity (sparks, rain, streaks).
    Velocity,
    /// Lies flat, perpendicular to the emitter's up axis (ripples, ground rings, magic circles).
    Horizontal,
    /// Stands on the particle along the emitter's `direction`, turned about it to face the
    /// camera: `size` is its length and `stretch` its width as a fraction of that (engine
    /// plumes, beams of light).
    Axis,
}

impl Facing {
    /// GPU code.
    pub fn code(self) -> f32 {
        self as u32 as f32
    }
}

/// A small solid piece a layer draws instead of sprites: a lit, faceted 3D mesh that tumbles
/// with the particle's spin, casts a shadow and fades out by dissolving. Its `color` is the
/// albedo, `size` the piece's length, `emissive` makes it glow (molten rock, hot shrapnel).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Debris {
    /// A faceted lump: rock and concrete chips, gravel, clods of earth.
    Rock,
    /// A long sliver splintered at both ends: wood.
    Splinter,
    /// A thin flake with sharp edges: ice, glass, slate.
    Shard,
    /// A torn, bent scrap of sheet metal: shrapnel, wreckage.
    Scrap,
}

impl Debris {
    /// Every kind, in GPU order.
    pub const ALL: [Debris; 4] = [Debris::Rock, Debris::Splinter, Debris::Shard, Debris::Scrap];

    /// GPU code: 1 + the kind's index (0 is a sprite).
    pub fn code(self) -> f32 {
        (self as u32 + 1) as f32
    }
}

/// What happens when a particle reaches the ground (or a water surface).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Collide {
    /// Pass through everything.
    #[default]
    None,
    /// Bounce off with `restitution` (0 dead stop .. 1 perfect bounce) and lose `friction`
    /// (0..1) of the sliding speed on each contact.
    Bounce {
        #[serde(default = "default_restitution")]
        restitution: f32,
        #[serde(default = "default_friction")]
        friction: f32,
    },
    /// Disappear on contact (rain drops, droplets falling into water).
    Die,
    /// Stop and stay where it landed (embers, debris settling).
    Stick,
}

fn default_restitution() -> f32 {
    0.35
}
fn default_friction() -> f32 {
    0.3
}

impl Collide {
    /// GPU code and parameters.
    pub fn gpu(&self) -> [f32; 3] {
        match *self {
            Collide::None => [0.0, 0.0, 0.0],
            Collide::Bounce {
                restitution,
                friction,
            } => [1.0, restitution, friction],
            Collide::Die => [2.0, 0.0, 0.0],
            Collide::Stick => [3.0, 0.0, 0.0],
        }
    }
}

/// A burst of particles at a moment of the emitter's life.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Burst {
    /// Seconds after the emitter starts.
    pub time: f32,
    /// Particles in the burst.
    pub count: u32,
    /// Repeat every this many seconds (0 = once).
    pub repeat: f32,
    /// How many times it fires when repeating (0 = forever).
    pub cycles: u32,
}

impl Default for Burst {
    fn default() -> Self {
        Self {
            time: 0.0,
            count: 10,
            repeat: 0.0,
            cycles: 1,
        }
    }
}

impl Burst {
    /// Total particles this burst can make (repeating forever counts one cycle).
    pub fn total(&self) -> u32 {
        if self.repeat > 0.0 && self.cycles > 1 {
            self.count.saturating_mul(self.cycles)
        } else {
            self.count
        }
    }
}

/// Most particles one hit or death can spawn ([`SubEmit::count`]).
pub const MAX_SUB_COUNT: u32 = 256;

/// New particles in another layer of the same effect, born where one of this layer's particles
/// hits something, dies, or flies: sparks that split as they skid, drops that splash where they
/// land, firework shells bursting into stars, glitter trailing behind each star, smoke behind
/// flying debris. It all happens on the GPU, with no readback.
///
/// On a hit, the new layer's local up points out of the surface that was hit; otherwise it is
/// the effect's own up. The new particles start from the layer's own shape around that point.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SubEmit {
    /// Name of the layer that gets the new particles. It spawns only this way, so it has no
    /// `rate`, `rate_per_meter` or `bursts` of its own.
    pub layer: String,
    /// New particles per hit or death, or per second of each particle's flight for
    /// `trailing` (at most [`MAX_SUB_COUNT`]).
    pub count: u32,
    /// Chance that a hit or death spawns anything, 0..1.
    pub chance: f32,
    /// Fraction of the particle's velocity the new ones keep (0..1).
    pub inherit_velocity: f32,
}

impl Default for SubEmit {
    fn default() -> Self {
        Self {
            layer: String::new(),
            count: 4,
            chance: 1.0,
            inherit_velocity: 0.0,
        }
    }
}

impl SubEmit {
    /// `count` particles in `layer` every time.
    pub fn new(layer: &str, count: u32) -> Self {
        Self {
            layer: layer.into(),
            count,
            ..Default::default()
        }
    }

    /// Particles spawned per event (per second for `trailing`) on average.
    fn yield_per_event(&self) -> f32 {
        self.count.min(MAX_SUB_COUNT) as f32 * self.chance.clamp(0.0, 1.0)
    }
}

/// When a [`SubEmit`] spawns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubKind {
    /// [`EmitterDesc::on_hit`].
    Hit,
    /// [`EmitterDesc::on_death`].
    Death,
    /// [`EmitterDesc::trailing`].
    Trail,
}

impl SubKind {
    /// The field's name, for messages.
    pub fn field(self) -> &'static str {
        match self {
            SubKind::Hit => "on_hit",
            SubKind::Death => "on_death",
            SubKind::Trail => "trailing",
        }
    }
}

/// One layer of an effect: a population of particles with its own spawning, motion and look.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EmitterDesc {
    /// Optional label ("core", "sparks", "smoke").
    pub name: String,

    // ---- spawning
    /// Particles per second while emitting.
    pub rate: f32,
    /// Extra particles per meter the emitter travels (dense trails behind fast projectiles),
    /// counted in the effect's own scale: at scale 0.5 a meter is two, so a small copy's
    /// smaller particles lie as close together for their size.
    pub rate_per_meter: f32,
    /// Bursts at given moments.
    pub bursts: Vec<Burst>,
    /// Seconds after the effect starts before this layer begins.
    pub delay: f32,
    /// Seconds this layer emits for (none = as long as the effect plays).
    pub duration: Option<f32>,
    /// Most particles alive at once (0 = worked out from rate, bursts and lifetime).
    pub max_particles: u32,

    // ---- birth
    /// Where particles start.
    pub shape: EmitShape,
    /// Local offset of the shape from the emitter, meters.
    pub offset: [f32; 3],
    /// Main direction, local space (default up, +Y).
    pub direction: [f32; 3],
    /// Random spread around `direction` for point, box and line shapes, degrees (180 = all
    /// directions).
    pub spread_deg: f32,
    /// Speed along the shape's direction at birth, m/s (random in range).
    pub speed: [f32; 2],
    /// Extra velocity at birth, local space, m/s.
    pub velocity: [f32; 3],
    /// Speed around the local up axis at birth, m/s (swirls, vortices, auras).
    pub orbit_speed: f32,
    /// Fraction of the emitter's own velocity particles keep (0..1).
    pub inherit_velocity: f32,
    /// Life of each particle, seconds (random in range).
    pub lifetime: [f32; 2],
    /// Diameter at birth, meters (random in range).
    pub size: [f32; 2],
    /// Starting rotation, degrees (random in range).
    pub rotation_deg: [f32; 2],
    /// Spin, degrees per second (random in range).
    pub spin_deg: [f32; 2],

    // ---- motion
    /// Multiplier on world gravity (1 = falls like a stone, 0 = floats, negative = rises).
    pub gravity: f32,
    /// Constant acceleration, m/s², as on flat ground in sea-level air (buoyancy of flames and
    /// smoke: `[0, 3, 0]`). Its +Y turns to the local up on a planet, and it scales with the
    /// air's density, so smoke barely rises in thin air and not at all in a vacuum.
    pub acceleration: [f32; 3],
    /// How fast particles take on the motion of the surrounding air, per second, in sea-level
    /// air (0 = no air resistance, 1 = embers, 4 = light smoke). Scales with the air's density,
    /// as does `turbulence`.
    pub drag: f32,
    /// How much of the wind the surrounding air carries for this layer (0..1).
    pub wind: f32,
    /// Strength of swirling turbulence, m/s².
    pub turbulence: f32,
    /// Size of the turbulence swirls, meters.
    pub turbulence_scale: f32,
    /// Tangential acceleration around the emitter's up axis, m/s² (whirlwinds, portals).
    pub vortex: f32,
    /// Pull toward the emitter, m/s² (negative pushes away). Charging spells, black holes.
    pub attract: f32,
    /// Ground and water collision.
    pub collide: Collide,
    /// Particles move with the emitter instead of being left behind (auras, orbiting runes).
    pub local_space: bool,
    /// Spawns at its full rate whatever the effect's `rate` and the density setting, stopping
    /// only at rate 0: for a shape drawn by a few overlapping particles (an engine's plume),
    /// which would flicker or break up if thinned.
    pub steady: bool,

    // ---- sub-emitters
    /// New particles in another layer wherever this layer's particles hit the ground, water or
    /// something on screen (needs `collide`; a bouncing particle spawns on every bounce).
    pub on_hit: Option<SubEmit>,
    /// New particles in another layer wherever this layer's particles die (their life runs out,
    /// or `Collide::Die` ends it).
    pub on_death: Option<SubEmit>,
    /// New particles in another layer dropped along this layer's particles' paths, `count` per
    /// second of flight each (glitter behind firework stars, smoke behind flying debris).
    pub trailing: Option<SubEmit>,

    // ---- look
    /// Procedural sprite.
    pub sprite: Sprite,
    /// Draw solid 3D pieces instead of sprites (`sprite`, `facing`, `stretch`, `lit`,
    /// `additive` and `soft` don't apply).
    pub debris: Option<Debris>,
    /// Which way the quad faces.
    pub facing: Facing,
    /// Streak length per m/s of speed, seconds (velocity facing; 0.02 = a 20 m/s spark is 0.4 m),
    /// or width as a fraction of length (axis facing).
    pub stretch: f32,
    /// Color over life (see [`Gradient`]).
    pub color: Gradient,
    /// Size multiplier over life.
    pub size_over_life: Curve,
    /// Glow: luminance for color 1.0, cd/m² (0 = does not glow).
    pub emissive: f32,
    /// How much scene light (sun, sky, lamps) lights the particle (0 unlit .. 1 fully lit; the
    /// color is then its albedo).
    pub lit: f32,
    /// 0 = alpha blended (smoke, dust, droplets) .. 1 = additive (fire, magic, sparks).
    pub additive: f32,
    /// Fade out this close to scene geometry, meters (soft particles; 0 = hard edges).
    pub soft: f32,
    /// Erosion: how far the particle is eaten away by noise over its life instead of fading
    /// evenly (0 none .. 1 gone by the end), so smoke and mist thin into wisps and holes the way
    /// film effects dissolve (alpha erosion: vfxdoc "Alpha erosion", realtimevfx erosion
    /// workflows; engine-design/particles-research.md §2.2).
    pub erode: f32,
    /// Glow of the eroding edge: luminance for color 1.0, cd/m² (0 = no glow). With `erode`, a
    /// burning edge eats through soot and paper; on dark magic a rim of light.
    pub erode_glow: f32,
    /// How strongly the layer's puffs shade each other from the sun (lit smoke, dust and steam
    /// only: [`Sprite::translucency`] 1): 1 = as thick as they look, so a cloud has a lit side
    /// and a shaded one; 0 = every puff takes the full sun (thin haze that should stay even).
    pub self_shadow: f32,
}

impl Default for EmitterDesc {
    fn default() -> Self {
        Self {
            name: String::new(),
            rate: 0.0,
            rate_per_meter: 0.0,
            bursts: Vec::new(),
            delay: 0.0,
            duration: None,
            max_particles: 0,
            shape: EmitShape::Point,
            offset: [0.0; 3],
            direction: [0.0, 1.0, 0.0],
            spread_deg: 0.0,
            speed: [1.0, 1.0],
            velocity: [0.0; 3],
            orbit_speed: 0.0,
            inherit_velocity: 0.0,
            lifetime: [1.0, 1.0],
            size: [0.1, 0.1],
            rotation_deg: [0.0, 360.0],
            spin_deg: [0.0, 0.0],
            gravity: 0.0,
            acceleration: [0.0; 3],
            drag: 0.0,
            wind: 1.0,
            turbulence: 0.0,
            turbulence_scale: 1.0,
            vortex: 0.0,
            attract: 0.0,
            collide: Collide::None,
            local_space: false,
            steady: false,
            on_hit: None,
            on_death: None,
            trailing: None,
            sprite: Sprite::Glow,
            debris: None,
            facing: Facing::Camera,
            stretch: 0.0,
            color: Gradient::default(),
            size_over_life: Curve::default(),
            emissive: 0.0,
            lit: 0.0,
            additive: 0.0,
            soft: 0.2,
            erode: 0.0,
            erode_glow: 0.0,
            self_shadow: 1.0,
        }
    }
}

/// Assumed top speed of a moving emitter when sizing per-meter spawning, m/s.
const ASSUMED_EMITTER_SPEED: f32 = 30.0;

impl EmitterDesc {
    /// Particles a second its per-meter spawning lays at the assumed top speed, at `scale`.
    fn per_meter_at_speed(&self, scale: f32) -> f32 {
        self.rate_per_meter * ASSUMED_EMITTER_SPEED / scale.max(0.01)
    }

    /// Longest a particle lives, seconds.
    pub fn max_lifetime(&self) -> f32 {
        self.lifetime[0].max(self.lifetime[1]).max(0.0)
    }

    /// Particles this layer needs room for at once.
    pub fn capacity(&self, rate_scale: f32) -> u32 {
        self.capacity_at_scale(rate_scale, 1.0)
    }

    /// Particles this layer needs room for at once in a copy of its effect at `scale`, whose
    /// per-meter spawning counts meters in that scale.
    pub fn capacity_at_scale(&self, rate_scale: f32, scale: f32) -> u32 {
        if self.max_particles > 0 {
            return self.max_particles;
        }
        let rate_scale = if self.steady { 1.0 } else { rate_scale };
        let life = self.max_lifetime();
        let steady = (self.rate + self.per_meter_at_speed(scale)) * life * rate_scale;
        let bursts: u32 = self.bursts.iter().map(Burst::total).sum();
        let bursts = (bursts as f32 * rate_scale).ceil() as u32;
        let n = (steady * 1.15).ceil() as u32 + bursts;
        n.clamp(16, 1 << 22).next_multiple_of(64)
    }

    /// How far particles get from the emitter, meters (for culling).
    pub fn reach(&self) -> f32 {
        let life = self.max_lifetime();
        let speed = self.speed[0].abs().max(self.speed[1].abs())
            + len3(self.velocity)
            + self.orbit_speed.abs();
        let accel = len3(self.acceleration)
            + self.gravity.abs() * 9.81
            + self.turbulence.abs()
            + self.vortex.abs();
        let size = self.size[0].max(self.size[1]) * self.size_over_life.max().max(1.0);
        let travel = speed * life + 0.5 * accel * life * life;
        // Drag caps how far particles coast; wind can carry them further.
        let travel = if self.drag > 0.0 {
            travel.min(speed / self.drag + accel * life) + 12.0 * self.wind * life
        } else {
            travel
        };
        self.shape.extent() + len3(self.offset) + travel + size
    }

    /// How far pieces that land get from the emitter, meters: what their shadows are drawn
    /// within. [`Self::reach`] lets them fall for their whole life (a chip that lives three
    /// seconds, 44 m); thrown over ground they come down within their throw.
    pub fn landing_reach(&self) -> f32 {
        let reach = self.reach();
        let pull = self.gravity.abs() * 9.81;
        if pull < 1.0 {
            return reach;
        }
        let speed = self.speed[0].abs().max(self.speed[1].abs()) + len3(self.velocity);
        let size = self.size[0].max(self.size[1]) * self.size_over_life.max().max(1.0);
        // The longest throw over level ground is speed² / pull; a quarter more for a bounce
        // and for ground that falls away, and half a meter for a piece dropped at rest.
        let throw = 1.25 * speed * speed / pull + 0.5;
        (self.shape.extent() + len3(self.offset) + throw + size).min(reach)
    }

    /// This layer's sub-emitters and when each spawns.
    pub fn subs(&self) -> impl Iterator<Item = (&SubEmit, SubKind)> {
        [
            (&self.on_hit, SubKind::Hit),
            (&self.on_death, SubKind::Death),
            (&self.trailing, SubKind::Trail),
        ]
        .into_iter()
        .filter_map(|(s, kind)| s.as_ref().map(|s| (s, kind)))
    }

    /// Check values that would make the layer invisible or broken, as a layer nothing feeds
    /// (see [`EffectDesc::validate`]). Returns a sentence saying what to fix.
    pub fn validate(&self) -> Result<(), String> {
        self.validate_layer(false)
    }

    /// [`Self::validate`], for a layer that another layer's sub-emitter feeds or not.
    fn validate_layer(&self, fed: bool) -> Result<(), String> {
        let label = if self.name.is_empty() {
            "an emitter".to_string()
        } else {
            format!("emitter \"{}\"", self.name)
        };
        if !(self.lifetime[0] > 0.0 && self.lifetime[1] > 0.0) {
            return Err(format!(
                "{label} has lifetime {:?}; both values must be above 0 seconds.",
                self.lifetime
            ));
        }
        if self.size[0] < 0.0 || self.size[1] < 0.0 {
            return Err(format!(
                "{label} has a negative size {:?}; sizes are diameters in meters.",
                self.size
            ));
        }
        if self.rate < 0.0 || self.rate_per_meter < 0.0 {
            return Err(format!("{label} has a negative spawn rate."));
        }
        let spawns = self.rate != 0.0 || self.rate_per_meter != 0.0 || !self.bursts.is_empty();
        if fed && spawns {
            return Err(format!(
                "{label} gets its particles from another layer's on_hit or on_death, so it \
                 can't have a rate, rate_per_meter or bursts of its own."
            ));
        }
        if !fed && !spawns {
            return Err(format!(
                "{label} never spawns anything; give it a rate, rate_per_meter or bursts, or \
                 feed it from another layer's on_hit or on_death."
            ));
        }
        for (sub, kind) in self.subs() {
            let which = kind.field();
            if !(1..=MAX_SUB_COUNT).contains(&sub.count) {
                return Err(format!(
                    "{label}'s {which} has count {}; use 1 to {MAX_SUB_COUNT}.",
                    sub.count
                ));
            }
            if !(0.0..=1.0).contains(&sub.chance) || !(0.0..=1.0).contains(&sub.inherit_velocity) {
                return Err(format!(
                    "{label}'s {which} needs chance and inherit_velocity between 0 and 1."
                ));
            }
        }
        if self.on_hit.is_some() && self.collide == Collide::None {
            return Err(format!(
                "{label} has on_hit but never hits anything; give it a collide."
            ));
        }
        if self.color.0.is_empty() {
            return Err(format!("{label} has an empty color gradient."));
        }
        let all = [
            self.rate,
            self.rate_per_meter,
            self.gravity,
            self.drag,
            self.wind,
            self.turbulence,
            self.turbulence_scale,
            self.vortex,
            self.attract,
            self.stretch,
            self.emissive,
            self.lit,
            self.additive,
            self.soft,
            self.spread_deg,
            self.orbit_speed,
            self.inherit_velocity,
        ];
        if all.iter().any(|v| !v.is_finite()) {
            return Err(format!("{label} has a value that is not a finite number."));
        }
        Ok(())
    }
}

fn len3(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// A point light that follows an effect and lights its surroundings.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EffectLight {
    /// Linear RGB.
    pub color: [f32; 3],
    /// Luminous power, lumens (candle ≈ 12, campfire ≈ 2 000, a fireball ≈ 20 000).
    pub intensity_lm: f32,
    /// No light beyond this distance, meters.
    pub range: f32,
    /// Random flicker, 0 (steady) .. 1 (wild).
    pub flicker: f32,
    /// Local offset from the effect, meters.
    pub offset: [f32; 3],
    /// Seconds to fade out after the effect stops emitting.
    pub fade_secs: f32,
}

impl Default for EffectLight {
    fn default() -> Self {
        Self {
            color: [1.0, 0.6, 0.3],
            intensity_lm: 4000.0,
            range: 12.0,
            flicker: 0.2,
            offset: [0.0; 3],
            fade_secs: 0.4,
        }
    }
}

/// A complete effect: emitter layers plus an optional light and trail.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EffectDesc {
    /// Name used to spawn it (`"spell.fireball"`).
    pub name: String,
    /// One line for humans and AI agents.
    pub description: String,
    /// Seconds the effect emits (none = until stopped). One-shot effects (impacts, splashes)
    /// set this and are removed once their last particle dies.
    pub duration: Option<f32>,
    /// Seconds to simulate ahead when it starts, so ambient effects (smoke columns, fountains)
    /// appear fully formed instead of growing from nothing.
    pub prewarm: f32,
    pub emitters: Vec<EmitterDesc>,
    pub light: Option<EffectLight>,
    /// A ribbon trail behind the effect while it moves.
    pub trail: Option<Trail>,
    /// A mark left where the effect starts, facing along its up axis (scorch, frost, wet
    /// stone, a chip), sized by its scale.
    pub mark: Option<crate::marks::MarkDesc>,
}

impl Default for EffectDesc {
    fn default() -> Self {
        Self {
            name: String::new(),
            description: String::new(),
            duration: None,
            prewarm: 0.0,
            emitters: Vec::new(),
            light: None,
            trail: None,
            mark: None,
        }
    }
}

impl EffectDesc {
    /// Every color in the effect (layers, light, trail) turned `amount` of the way to
    /// `target`'s hue (see [`recolor_toward`]).
    pub fn recolor(&mut self, target: [f32; 3], amount: f32) {
        for e in &mut self.emitters {
            e.color.recolor(target, amount);
        }
        if let Some(l) = self.light.as_mut() {
            l.color = recolor_toward(l.color, target, amount);
        }
        if let Some(t) = self.trail.as_mut() {
            t.color.recolor(target, amount);
        }
    }

    /// Check every layer. Returns a sentence saying what to fix.
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("The effect needs a \"name\", like \"spell.fireball\".".into());
        }
        if self.emitters.is_empty()
            && self.light.is_none()
            && self.trail.is_none()
            && self.mark.is_none()
        {
            return Err(format!(
                "Effect \"{}\" has no emitters, light, trail or mark, so it would show nothing.",
                self.name
            ));
        }
        if let Some(d) = self.duration
            && !(d >= 0.0 && d.is_finite())
        {
            return Err(format!(
                "Effect \"{}\" has duration {d}; use seconds (0 or more) or leave it out to loop.",
                self.name
            ));
        }
        if !(self.prewarm >= 0.0 && self.prewarm <= 30.0) {
            return Err(format!(
                "Effect \"{}\" has prewarm {}; use 0 to 30 seconds.",
                self.name, self.prewarm
            ));
        }
        for (i, e) in self.emitters.iter().enumerate() {
            e.validate_layer(self.is_fed(i))
                .map_err(|err| format!("Effect \"{}\": {err}", self.name))?;
            for (sub, _) in e.subs() {
                match self.layer(&sub.layer) {
                    Some(j) if j != i => {}
                    Some(_) => {
                        return Err(format!(
                            "Effect \"{}\": layer \"{}\" feeds itself; feed another layer.",
                            self.name, sub.layer
                        ));
                    }
                    None => {
                        return Err(format!(
                            "Effect \"{}\": no layer named \"{}\" to feed; name one of its \
                             emitters.",
                            self.name, sub.layer
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    /// Index of the first layer named `name`.
    pub fn layer(&self, name: &str) -> Option<usize> {
        if name.is_empty() {
            return None;
        }
        self.emitters.iter().position(|e| e.name == name)
    }

    /// The layers feeding layer `i` through a sub-emitter: `(feeder, sub, kind)`.
    pub fn feeders(&self, i: usize) -> impl Iterator<Item = (usize, &SubEmit, SubKind)> {
        self.emitters.iter().enumerate().flat_map(move |(j, e)| {
            e.subs()
                .filter(move |(sub, _)| j != i && self.layer(&sub.layer) == Some(i))
                .map(move |(sub, kind)| (j, sub, kind))
        })
    }

    /// True if another layer's sub-emitter feeds layer `i`.
    pub fn is_fed(&self, i: usize) -> bool {
        self.feeders(i).next().is_some()
    }

    /// Particles layer `i` needs room for at once. A fed layer's room comes from the particles
    /// its feeders lose each second (and all at once, for bursts).
    pub fn layer_capacity(&self, i: usize, rate_scale: f32) -> u32 {
        self.layer_capacity_at_scale(i, rate_scale, 1.0)
    }

    /// [`Self::layer_capacity`] for a copy of the effect at `scale` (see
    /// [`EmitterDesc::capacity_at_scale`]).
    pub fn layer_capacity_at_scale(&self, i: usize, rate_scale: f32, scale: f32) -> u32 {
        self.layer_capacity_at(i, rate_scale, scale, 0)
    }

    fn layer_capacity_at(&self, i: usize, rate_scale: f32, scale: f32, depth: u32) -> u32 {
        let e = &self.emitters[i];
        if e.max_particles > 0 || depth > 4 || !self.is_fed(i) {
            return e.capacity_at_scale(rate_scale, scale);
        }
        let (mut steady, mut bursts) = (0.0f32, 0.0f32);
        for (j, sub, kind) in self.feeders(i) {
            let f = &self.emitters[j];
            if kind == SubKind::Trail {
                // Every particle of the feeder alive drops `count` a second.
                let alive = self.layer_capacity_at(j, rate_scale, scale, depth + 1) as f32;
                steady += alive * sub.yield_per_event();
                continue;
            }
            // A bouncing particle can hit several times.
            let per = sub.yield_per_event() * if kind == SubKind::Hit { 2.0 } else { 1.0 };
            if self.is_fed(j) {
                // Treat a fed feeder's whole population as dying at once (firework stars).
                bursts += self.layer_capacity_at(j, rate_scale, scale, depth + 1) as f32 * per;
                continue;
            }
            let mut rate = f.rate + f.per_meter_at_speed(scale);
            let mut burst = 0.0;
            for b in &f.bursts {
                if b.repeat > 0.0 {
                    rate += b.count as f32 / b.repeat;
                    burst += b.count as f32;
                } else {
                    burst += b.total() as f32;
                }
            }
            steady += rate * rate_scale * per;
            bursts += burst * rate_scale * per;
        }
        let n = (steady * e.max_lifetime() * 1.15).ceil() + bursts.ceil();
        (n as u32).clamp(16, 1 << 22).next_multiple_of(64)
    }

    /// How far layer `i`'s particles get from the effect, meters (for culling): a fed layer's
    /// start wherever its feeders' particles get to.
    pub fn layer_reach(&self, i: usize) -> f32 {
        self.layer_reach_at(i, 0)
    }

    /// [`Self::layer_reach`] for a layer of solid pieces that land
    /// ([`EmitterDesc::landing_reach`]).
    pub fn layer_landing_reach(&self, i: usize) -> f32 {
        let own = &self.emitters[i];
        self.layer_reach(i) - own.reach() + own.landing_reach()
    }

    fn layer_reach_at(&self, i: usize, depth: u32) -> f32 {
        let own = self.emitters[i].reach();
        if depth > 4 {
            return own;
        }
        let from = self
            .feeders(i)
            .map(|(j, ..)| self.layer_reach_at(j, depth + 1))
            .fold(0.0, f32::max);
        own + from
    }

    /// True if the effect stops by itself (has a duration).
    pub fn is_one_shot(&self) -> bool {
        self.duration.is_some()
    }

    /// Seconds from start until the last particle can still be alive (none = loops).
    pub fn total_secs(&self) -> Option<f32> {
        let d = self.duration?;
        let tail = (0..self.emitters.len())
            .map(|i| self.layer_tail(i, d, 0))
            .fold(0.0, f32::max);
        Some(tail.max(d))
    }

    /// Seconds from start until layer `i`'s last particle can still be alive, for an effect
    /// lasting `d` seconds: a fed layer spawns until its feeders' last particle dies.
    fn layer_tail(&self, i: usize, d: f32, depth: u32) -> f32 {
        let e = &self.emitters[i];
        if !self.is_fed(i) || depth > 4 {
            return e.delay + e.duration.unwrap_or(d).min(d) + e.max_lifetime();
        }
        let fed_until = self
            .feeders(i)
            .map(|(j, ..)| self.layer_tail(j, d, depth + 1))
            .fold(0.0, f32::max);
        fed_until + e.max_lifetime()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gradient_interpolates_and_bakes() {
        let g = Gradient::new(&[(1.0, [0.0, 0.0, 0.0, 0.0]), (0.0, [1.0, 2.0, 4.0, 1.0])]);
        assert_eq!(g.sample(-1.0), [1.0, 2.0, 4.0, 1.0]);
        assert_eq!(g.sample(0.5), [0.5, 1.0, 2.0, 0.5]);
        assert_eq!(g.sample(2.0), [0.0; 4]);
        let baked: [[f32; 4]; 3] = g.bake();
        assert_eq!(baked[1], [0.5, 1.0, 2.0, 0.5]);
        assert_eq!(Gradient::constant([0.1; 4]).sample(0.7), [0.1; 4]);
    }

    #[test]
    fn curve_interpolates_and_bakes() {
        let c = Curve::new(&[(0.0, 0.0), (0.25, 1.0), (1.0, 0.0)]);
        assert!((c.sample(0.125) - 0.5).abs() < 1e-6);
        assert!((c.sample(0.625) - 0.5).abs() < 1e-6);
        let baked: [f32; 5] = c.bake();
        for (got, want) in baked.iter().zip([0.0, 1.0, 2.0 / 3.0, 1.0 / 3.0, 0.0]) {
            assert!((got - want).abs() < 1e-6, "{baked:?}");
        }
        assert_eq!(c.max(), 1.0);
    }

    #[test]
    fn json_with_only_some_fields_parses() {
        let json = r#"{
            "name": "test.sparks",
            "duration": 0.2,
            "emitters": [{
                "bursts": [{ "count": 80 }],
                "shape": { "kind": "cone", "angle_deg": 40 },
                "speed": [4, 12], "lifetime": [0.4, 0.9],
                "collide": { "kind": "bounce" },
                "sprite": "spark", "facing": "velocity",
                "color": [[0, [1, 0.7, 0.3, 1]], [1, [1, 0.2, 0.0, 0]]],
                "emissive": 40000, "additive": 1
            }]
        }"#;
        let e: EffectDesc = serde_json::from_str(json).unwrap();
        e.validate().unwrap();
        let em = &e.emitters[0];
        assert_eq!(em.bursts[0].count, 80);
        assert_eq!(em.bursts[0].cycles, 1);
        assert_eq!(
            em.shape,
            EmitShape::Cone {
                angle_deg: 40.0,
                radius: 0.0
            }
        );
        assert_eq!(
            em.collide,
            Collide::Bounce {
                restitution: 0.35,
                friction: 0.3
            }
        );
        assert_eq!(em.sprite, Sprite::Spark);
        assert_eq!(em.direction, [0.0, 1.0, 0.0]);
        assert!(e.is_one_shot());
        // Round trip.
        let back: EffectDesc = serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
        assert_eq!(back, e);
    }

    #[test]
    fn validation_explains_problems() {
        let mut e = EffectDesc {
            name: "x".into(),
            emitters: vec![EmitterDesc {
                rate: 10.0,
                ..Default::default()
            }],
            ..Default::default()
        };
        e.validate().unwrap();
        e.emitters[0].lifetime = [0.0, 1.0];
        assert!(e.validate().unwrap_err().contains("lifetime"));
        e.emitters[0].lifetime = [1.0, 1.0];
        e.emitters[0].rate = 0.0;
        assert!(e.validate().unwrap_err().contains("never spawns"));
        e.emitters.clear();
        assert!(e.validate().unwrap_err().contains("show nothing"));
        e.name.clear();
        assert!(e.validate().unwrap_err().contains("name"));
    }

    #[test]
    fn capacity_covers_rate_times_lifetime_plus_bursts() {
        let e = EmitterDesc {
            rate: 100.0,
            lifetime: [0.5, 2.0],
            bursts: vec![Burst {
                count: 50,
                ..Default::default()
            }],
            ..Default::default()
        };
        let c = e.capacity(1.0);
        assert!(c >= 200 + 50, "{c}");
        assert_eq!(c % 64, 0);
        assert!(e.capacity(2.0) > c);
        let fixed = EmitterDesc {
            max_particles: 77,
            ..e
        };
        assert_eq!(fixed.capacity(1.0), 77);
    }

    /// A shell that bursts into stars when it dies, and stars that crackle when they die.
    fn shell_and_stars() -> EffectDesc {
        EffectDesc {
            name: "t.shell".into(),
            duration: Some(0.1),
            emitters: vec![
                EmitterDesc {
                    bursts: vec![Burst {
                        count: 2,
                        ..Default::default()
                    }],
                    lifetime: [1.5, 1.5],
                    on_death: Some(SubEmit::new("stars", 50)),
                    ..em("shell")
                },
                EmitterDesc {
                    lifetime: [1.0, 2.0],
                    on_death: Some(SubEmit {
                        chance: 0.5,
                        ..SubEmit::new("crackle", 4)
                    }),
                    ..em("stars")
                },
                EmitterDesc {
                    lifetime: [0.2, 0.3],
                    ..em("crackle")
                },
            ],
            ..Default::default()
        }
    }

    fn em(name: &str) -> EmitterDesc {
        EmitterDesc {
            name: name.into(),
            ..Default::default()
        }
    }

    #[test]
    fn sub_emitters_feed_named_layers_that_spawn_only_from_them() {
        let e = shell_and_stars();
        e.validate().unwrap();
        assert_eq!(e.layer("stars"), Some(1));
        assert!(!e.is_fed(0) && e.is_fed(1) && e.is_fed(2));
        let (j, sub, kind) = e.feeders(1).next().unwrap();
        assert_eq!((j, sub.count, kind), (0, 50, SubKind::Death));

        let broken = |f: &dyn Fn(&mut EffectDesc)| {
            let mut e = shell_and_stars();
            f(&mut e);
            e.validate().unwrap_err()
        };
        assert!(broken(&|e| e.emitters[1].rate = 5.0).contains("of its own"));
        assert!(
            broken(&|e| e.emitters[0].on_death.as_mut().unwrap().layer = "x".into())
                .contains("no layer named \"x\"")
        );
        assert!(
            broken(&|e| e.emitters[0].on_death.as_mut().unwrap().layer = "shell".into())
                .contains("feeds itself")
        );
        assert!(
            broken(&|e| e.emitters[0].on_death.as_mut().unwrap().count = 0).contains("count 0")
        );
        assert!(
            broken(&|e| e.emitters[0].on_hit = Some(SubEmit::new("stars", 1)))
                .contains("give it a collide")
        );
        // Unfed and without spawning of its own, a layer still never spawns.
        assert!(broken(&|e| e.emitters[0].on_death = None).contains("never spawns"));
    }

    #[test]
    fn fed_layers_get_room_for_what_their_feeders_lose() {
        let e = shell_and_stars();
        // Two shells burst into 50 stars each.
        let stars = e.layer_capacity(1, 1.0);
        assert!((100..=192).contains(&stars), "{stars}");
        // Half of those stars crackle into 4 each, all at once at worst.
        let crackle = e.layer_capacity(2, 1.0);
        assert!(crackle >= stars * 2, "{crackle} for {stars} stars");
        // A steady stream of drops splashing on every bounce.
        let rain = EffectDesc {
            name: "t.rain".into(),
            emitters: vec![
                EmitterDesc {
                    rate: 100.0,
                    collide: Collide::Bounce {
                        restitution: 0.2,
                        friction: 0.5,
                    },
                    on_hit: Some(SubEmit::new("splash", 3)),
                    ..em("drops")
                },
                EmitterDesc {
                    lifetime: [0.5, 0.5],
                    ..em("splash")
                },
            ],
            ..Default::default()
        };
        rain.validate().unwrap();
        // 100 drops/s x 3 x 2 hits each, living 0.5 s.
        let c = rain.layer_capacity(1, 1.0);
        assert!((300..=448).contains(&c), "{c}");
        assert_eq!(rain.layer_capacity(0, 1.0), rain.emitters[0].capacity(1.0));
        // Stars reach as far as the shells fly plus their own spread.
        assert!(e.layer_reach(1) > e.emitters[1].reach());
    }

    #[test]
    fn total_secs_waits_for_fed_layers() {
        // Shells (emitted over 0.1 s) die by 1.6 s, stars live up to 2 s more, then the
        // crackle 0.3 s.
        let t = shell_and_stars().total_secs().unwrap();
        assert!((t - 3.9).abs() < 1e-4, "{t}");
    }

    #[test]
    fn total_secs_includes_the_last_particle() {
        let e = EffectDesc {
            name: "x".into(),
            duration: Some(1.0),
            emitters: vec![EmitterDesc {
                rate: 1.0,
                delay: 0.5,
                lifetime: [1.0, 3.0],
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(e.total_secs(), Some(4.5));
        assert_eq!(
            EffectDesc {
                duration: None,
                ..e
            }
            .total_secs(),
            None
        );
    }
}
