//! Fires in rooms: a burning building, room by room.
//!
//! Every room the world knows ([`Indoors`]: the `Room`s and the doors, windows and openings
//! between them) holds a **hot smoke layer** under its ceiling, the way fire engineers' zone
//! models do (CFAST, BRANZFIRE): a fire's plume rises, takes in air on the way up (Zukoski's
//! entrainment) and spreads under the ceiling; the layer deepens, heats, and once it reaches
//! down past the top of a doorway or window it pours out through it (the flow of a hot layer
//! through an opening, from the pressure of its height), into the next room's ceiling or out
//! of the building. Up a stairwell or through a hatch it rises into the room above, so the
//! upper floor fills with smoke first, and a cellar under a trap door stays clear, since hot
//! gas does not flow down.
//!
//! The layer heats what is in the room: things in it by its gas, things under it by its
//! glow (soot radiates: a layer at 600 °C sends about 20 kW/m² down on the floor, the heat at
//! which furniture catches by itself: **flashover**). The heat comes back as fire: burning
//! furniture is [`Combustible`] objects, stepped by `objects.rs` in the room's gas, and a
//! room's walls and ceiling of timber ([`FireRoom`]) catch once the layer is hot enough or a
//! flame reaches the ceiling. A room can burn only as fast as air reaches it (Kawagoe: about
//! 1.5 MW for every m^2.5 of `A·√H` of its openings); the rest of the fuel it gives off burns
//! outside, as **flames out of its windows and doors** (Law's correlation for their height),
//! which is how fire climbs a facade and takes the next room through its door. Glass breaks
//! and shutters and doors burn through in the heat. Soot in the layer thickens it; what
//! leaves goes out as smoke (the smoke module keeps it inside by the walls).
//!
//! Charring timbers ([`Timber`]) lose their section as fast as the heat on them allows
//! (Butler: 0.022 mm a minute per kW/m², about 3 mm a minute in a fully burning room) and
//! fall when too little is left. Flour ([`Flour`]) burns slowly in its sack
//! and flashes when it bursts near a flame: a dust cloud of a few kilograms burns in a
//! moment.
//!
//! `FireRoom::pace` speeds a building's fire for a story (a fire that takes the half hour of
//! a real one in a few minutes); every number above holds in its time.

use std::collections::HashMap;

use engine_core::math::{DAffine3, DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::physics::{BodyKind, RigidBody};
use engine_world::{BurnState, Combustible, Indoors, PortalKind, StoryEvent};

use crate::field::{COMBUSTION_EFFICIENCY, HEAT_OF_COMBUSTION};
use crate::objects::{Burning, FlameShape};

/// What a room's walls and ceiling are made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Lining {
    /// Boards and beams: they burn.
    #[default]
    Timber,
    /// Lime plaster on lath: they hold for a while, then the lath behind catches (half the
    /// fuel, later).
    Plaster,
    /// Stone, brick, rock: nothing burns but what is in the room.
    Stone,
}

/// How a room burns, on the entity of its `Room`. Rooms without it are of stone, at the
/// world's pace.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FireRoom {
    pub lining: Lining,
    /// Timber in the walls and ceiling that can burn, kg per m² of their surface (boards
    /// 20 mm thick are about 10).
    pub lining_kg_m2: f32,
    /// How many times faster than in the world this room's fire runs (its smoke, flashover,
    /// burning, charring beams). 1 is real time; a story that needs a house to burn down in
    /// five minutes sets 5 or so on every room of it.
    pub pace: f32,
}

impl Default for FireRoom {
    fn default() -> Self {
        Self {
            lining: Lining::Timber,
            lining_kg_m2: 10.0,
            pace: 1.0,
        }
    }
}

/// A wall, floor or ceiling mesh that chars with the room it lines (`Charring` on it too).
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RoomLining {
    /// The `Room::name` it belongs to.
    pub room: String,
}

/// A load-bearing timber (beam, joist, rafter, post) that chars in the fire and falls when
/// too little of it is left. Its length runs along the entity's local X, centered on it.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Timber {
    pub length_m: f32,
    /// Width and depth of its section, meters.
    pub section_m: [f32; 2],
    /// Char depth from every side, meters (written by fire).
    pub charred_m: f32,
    /// Share of the smaller side that must stay sound for it to hold (0.35: a beam loaded
    /// near its limit).
    pub holds: f32,
    /// The end that stays up as it falls: +1 its +X end, -1 its -X end, 0 neither (it
    /// drops flat).
    pub hinge: f32,
    /// Fell (written by fire).
    pub fallen: bool,
}

impl Default for Timber {
    fn default() -> Self {
        Self {
            length_m: 4.0,
            section_m: [0.2, 0.25],
            charred_m: 0.0,
            holds: 0.35,
            hinge: 1.0,
            fallen: false,
        }
    }
}

/// Sacks or bins of flour, meal or sawdust: slow to burn in a pile, but a sack that bursts in
/// a fire throws a cloud of dust that flashes into a fireball.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Flour {
    /// Dust it holds, kg (a sack is 25 to 50).
    pub kg: f32,
    /// Flashed already.
    pub flashed: bool,
}

impl Default for Flour {
    fn default() -> Self {
        Self {
            kg: 40.0,
            flashed: false,
        }
    }
}

/// A timber falling (fire animates it when it has no physics body).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct FallingTimber {
    /// The hinge, world.
    pub pivot: DVec3,
    /// Axis it turns about, world (horizontal).
    pub axis: Vec3,
    /// Its length, m.
    pub length: f32,
    /// Turned so far, radians, and how fast.
    pub angle: f32,
    pub speed: f32,
    /// Where it stops turning (its free end on the floor below).
    pub stop: f32,
    /// Its transform when it gave way.
    pub start: Transform,
    /// Seconds since it came to rest (0 while falling).
    pub rested: f32,
}

// ---------------------------------------------------------------- physics of a room

/// Specific heat of air, J/kg·K.
pub(crate) const CP: f32 = 1012.0;
/// Air density times temperature at sea level, kg·K/m³ (ρ = 353 / T).
const RHO_T: f32 = 353.0;
const G: f32 = 9.81;
/// Flow coefficient of an opening.
const CD: f32 = 0.7;
const SIGMA: f32 = 5.67e-8;
/// Share of a fire's heat that ends up in its room's gas: its plume's, and what it radiates
/// to the layer and the walls that the walls give back.
const CONVECTIVE: f32 = 0.85;
/// Heat released per kg of wood burnt in a room, J (as the ground and objects burn).
const WOOD_J_KG: f32 = HEAT_OF_COMBUSTION * COMBUSTION_EFFICIENCY;
/// What a room can burn per m^2.5 of `A·√H` of its openings, W (Kawagoe, Thomas: 0.5 kg/s
/// of air through each, 3 MJ per kg of air).
const VENT_W: f32 = 1.5e6;
/// Mass a burning timber surface gives off at full involvement, kg/m²·s (about 11 g/m²s
/// under a flashed-over room's 50 kW/m²).
const LINING_KG_M2S: f32 = 0.011;
/// Share of a burnt board left as embers, and how long they take to burn away, s.
const EMBER_SHARE: f32 = 0.25;
const EMBERS_S: f32 = 3600.0;
/// Layer temperature at which a timber ceiling catches by itself, °C.
const LINING_CATCHES_C: f32 = 480.0;
/// Glass cracks out of its frame, °C of the gas against it.
const GLASS_BREAKS_C: f32 = 350.0;
/// Shutters and doors of boards burn through after this many seconds of a gas this hot.
const BOARDS_BURN_C: f32 = 500.0;
const BOARDS_BURN_S: f32 = 90.0;
/// Soot made per kg of wood burnt with air enough, and with too little (Tewarson).
const SOOT_YIELD: [f32; 2] = [0.015, 0.09];
/// Light blocked by soot, m²/kg (smoke's extinction per mass).
const SOOT_EXTINCTION: f32 = 8700.0;
/// Charring speed of softwood per kW/m² of heat on it, m/s (Butler: 0.022 mm a minute per
/// kW/m²; about 3 mm a minute in a fully burning room, 0.6 under a standard furnace's
/// average).
const CHAR_M_S_PER_KW: f32 = 0.022e-3 / 60.0;

/// An opening as the room model sees it, built from a `Portal` each step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vent {
    /// The rooms on its two sides, as indices into the model's rooms; `None` is outside.
    pub a: Option<usize>,
    pub b: Option<usize>,
    pub shape: VentShape,
    /// How open it is, 0..1 (a shut door leaks a little).
    pub open: f32,
    /// World position of its center and its normal (from `a` toward `b`).
    pub center: DVec3,
    pub normal: Vec3,
    /// Breaks or burns open in the heat: glass, shutters, a door.
    pub breaks: Breaks,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum VentShape {
    /// A door or window in a wall: its sill and soffit heights (world y) and width.
    Wall { sill: f64, soffit: f64, width: f32 },
    /// A hatch, stairwell or hole in a floor or ceiling: its area; `a` is the room below.
    Floor { area: f32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Breaks {
    Never,
    Glass,
    Boards,
}

impl Vent {
    fn weight(&self) -> f32 {
        match self.shape {
            VentShape::Wall {
                sill,
                soffit,
                width,
            } => {
                let h = (soffit - sill).max(0.0) as f32;
                width * h * h.sqrt() * self.open
            }
            VentShape::Floor { .. } => 0.0,
        }
    }

    /// How much of a room's unburnt gas leaves by this opening as flames: as its air for a
    /// door or window; up a stairwell or hatch, as freely as through a door its size.
    fn flame_weight(&self) -> f32 {
        match self.shape {
            VentShape::Wall { .. } => self.weight(),
            VentShape::Floor { area } => area * self.open,
        }
    }
}

/// A fire in a room: where it stands and how much heat it gives.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoomBlaze {
    /// Height of its base and the top of its flames, world y.
    pub base_y: f64,
    pub top_y: f64,
    pub hrr_w: f32,
}

/// One room's fire state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RoomFire {
    pub name: String,
    pub floor_y: f64,
    pub ceiling_y: f64,
    /// Floor area and perimeter, m², m.
    pub area: f32,
    pub perimeter: f32,
    /// World bounds of its boxes.
    pub min: DVec3,
    pub max: DVec3,
    pub lining: Lining,
    pub lining_kg_m2: f32,
    pub pace: f32,
    /// Gas in the hot layer, kg, and its heat content over 0 K, J.
    pub layer_kg: f32,
    pub layer_j: f32,
    /// Soot in the layer, kg.
    pub soot_kg: f32,
    /// Seconds the layer has been warm (walls take heat fast at first, then slower).
    pub heated_s: f32,
    /// Timber of the walls and ceiling left, kg (NaN until first seen).
    pub lining_left_kg: f32,
    pub lining0_kg: f32,
    /// Share of the lining's surface in flames, 0..1.
    pub lining_burning: f32,
    /// Water thrown on its walls and floor, kg ([`crate::douse`]): the lining it covers
    /// doesn't burn until the heat has boiled it off.
    pub wet_kg: f32,
    /// Embers of burnt boards in the room, kg: a quarter of the wood burns down to glowing
    /// char that falls and smoulders for hours ([`crate::ruin`]).
    pub embers_kg: f32,
    /// Its ceiling has fallen and nothing roofed is over it: a ruin open to the sky (its
    /// smoke goes straight out).
    pub roofless: bool,
    /// Heat released in the room and outside its openings this step, W.
    pub hrr_w: f32,
    pub ejected_w: f32,
    /// Burnt as much as its air allowed (fully developed).
    pub flashed_over: bool,
    /// Something in it has burnt (a story's "the room is on fire").
    pub alight: bool,
    /// Outside air temperature, °C.
    pub ambient_c: f32,
    /// Unburnt gas pouring in as flames from the rooms beside, last step: where (the
    /// opening's sill) and how much heat it would give, W. It burns here as this room's air
    /// allows, and goes on out of its openings if not.
    pub fuel_in: Vec<(f64, f32)>,
    /// The room's frame (room → world) and its boxes in it, as `Indoors` has them.
    pub to_world: DAffine3,
    pub boxes: Vec<engine_world::RoomBox>,
}

impl RoomFire {
    pub fn height(&self) -> f32 {
        (self.ceiling_y - self.floor_y) as f32
    }

    /// How far its boards are burnt through, 0..1: none till a third of the lining has
    /// burnt (only the inner face chars), all of it by nine tenths.
    pub fn burnt_through(&self) -> f32 {
        let used = if self.lining0_kg > 0.0 && self.lining_left_kg.is_finite() {
            1.0 - self.lining_left_kg / self.lining0_kg
        } else {
            0.0
        };
        ((used - 0.3) / 0.6).clamp(0.0, 1.0)
    }

    /// How fiercely it burns at its walls, 0..1: its boards burning, or the gas against them
    /// hot enough to keep what is left of them glowing and flaming (char glows from about
    /// 500 to 1000 °C).
    pub fn fierce(&self) -> f32 {
        let hot = ((self.layer_c(self.ambient_c) - 500.0) / 500.0).clamp(0.0, 1.0);
        self.lining_burning.max(hot)
    }

    /// Temperature of the hot layer, °C.
    pub fn layer_c(&self, ambient_c: f32) -> f32 {
        if self.layer_kg < 1e-3 {
            return ambient_c;
        }
        self.layer_j / (CP * self.layer_kg) - 273.15
    }

    fn layer_k(&self) -> f32 {
        self.layer_c(self.ambient_c) + 273.15
    }

    /// Depth of the hot layer under the ceiling, m.
    pub fn layer_depth(&self) -> f32 {
        if self.layer_kg < 1e-3 {
            return 0.0;
        }
        let v = self.layer_kg * self.layer_k() / RHO_T;
        (v / self.area.max(0.5)).min(self.height() - 0.05)
    }

    /// Height of the layer's underside, world y.
    pub fn interface_y(&self) -> f64 {
        self.ceiling_y - self.layer_depth() as f64
    }

    /// Gas temperature at a height, °C: the layer's above its underside, the cool lower layer
    /// under it (warmed a little by what mixes down).
    pub fn gas_c_at(&self, y: f64) -> f32 {
        let t = self.layer_c(self.ambient_c);
        if y >= self.interface_y() {
            t
        } else {
            self.ambient_c + 0.12 * (t - self.ambient_c) * self.layer_depth() / self.height()
        }
    }

    /// How black the layer is to radiation (0..1): soot makes it glow.
    pub fn emissivity(&self) -> f32 {
        let d = self.layer_depth();
        if d <= 0.0 {
            return 0.0;
        }
        // Absorption grows with soot (about 1/m in a sooty layer of a room fire).
        let k = (self.soot_kg / (d * self.area.max(0.5)) * 2000.0).clamp(0.15, 1.6);
        1.0 - (-k * d).exp()
    }

    /// Heat flux the layer sends down on something under it, W/m².
    pub fn flux_down(&self) -> f32 {
        let t = self.layer_k();
        let ta = self.ambient_c + 273.15;
        self.emissivity() * SIGMA * (t.powi(4) - ta.powi(4)).max(0.0)
    }

    /// How far one sees through the layer's smoke, m (3 / extinction; 30 m in clear air).
    pub fn visibility_m(&self) -> f32 {
        let d = self.layer_depth();
        if d <= 0.0 {
            return 30.0;
        }
        let k = SOOT_EXTINCTION * self.soot_kg / (d * self.area.max(0.5));
        (3.0 / k.max(1e-4)).min(30.0)
    }

    /// A world point in the room: `u` (each 0..1) across the box `k` picks (wrapping), from
    /// its floor up.
    pub fn point(&self, k: usize, u: Vec3) -> DVec3 {
        let Some(b) = self.boxes.get(k % self.boxes.len().max(1)) else {
            return self.min + (self.max - self.min) * u.as_dvec3();
        };
        let l = b.center + b.half_extents * (u * 2.0 - Vec3::ONE);
        self.to_world.transform_point3(l.as_dvec3())
    }

    /// Is a world point inside the room's bounds?
    pub fn holds(&self, p: DVec3) -> bool {
        p.cmpge(self.min).all() && p.cmple(self.max).all()
    }

    fn lining_area(&self) -> f32 {
        self.area + self.perimeter * self.height()
    }

    fn reset(&mut self) {
        self.layer_kg = 0.0;
        self.layer_j = 0.0;
        self.soot_kg = 0.0;
        self.heated_s = 0.0;
    }
}

/// Flames out of an opening this step: where, how much heat, how tall above its top.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VentFlame {
    /// Middle of the opening's top edge, world.
    pub top: DVec3,
    /// Outward, horizontal.
    pub out: Vec3,
    /// Along the opening's top edge (half its width).
    pub along: Vec3,
    pub hrr_w: f32,
    /// Flame height above the opening's top, m (Law).
    pub height_m: f32,
    /// Height of the opening, m.
    pub opening_m: f32,
}

/// Hot gas through an opening this step.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct VentFlow {
    pub kg_s: f32,
    pub soot_kg_s: f32,
    pub temperature_c: f32,
}

/// The rooms of the world and their fires, rebuilt from [`Indoors`] each step.
#[derive(Resource, Debug, Clone, Default)]
pub struct RoomFires {
    pub rooms: Vec<RoomFire>,
    pub vents: Vec<Vent>,
    /// Out of each vent this step (same order as `vents`): from `a` to `b` and back.
    pub flows: Vec<[VentFlow; 2]>,
    /// Flames out of openings this step.
    pub flames: Vec<VentFlame>,
    /// Openings that broke or burnt open, by their portal entity.
    pub opened: HashMap<Entity, f32>,
    /// How open each of those stood, and its glass, before the fire opened it.
    pub was: HashMap<Entity, (f32, f32)>,
    /// Portal entity of each vent (same order as `vents`).
    pub portal_of: Vec<Entity>,
    by_name: HashMap<String, usize>,
}

impl RoomFires {
    pub fn room(&self, name: &str) -> Option<&RoomFire> {
        self.by_name.get(name).map(|&i| &self.rooms[i])
    }

    /// The room a point is in (the smallest whose bounds hold it).
    pub fn room_at(&self, p: DVec3) -> Option<usize> {
        self.rooms
            .iter()
            .enumerate()
            .filter(|(_, r)| r.holds(p))
            .min_by(|a, b| a.1.area.total_cmp(&b.1.area))
            .map(|(i, _)| i)
    }

    /// Gas temperature and the heat flux on something at `p` reaching `top_y`: from the hot
    /// layer of the room it is in (its gas round its top, its glow from above). `None`
    /// outside every room or where the room is cool.
    pub fn env_at(&self, p: DVec3, top_y: f64) -> Option<(f32, f32)> {
        let r = &self.rooms[self.room_at(p)?];
        if r.layer_kg < 1e-3 {
            return None;
        }
        // (The gas heats it by convection as the air round it: the caller takes `gas` as its
        // air's temperature.)
        Some((r.gas_c_at(top_y), r.flux_down()))
    }

    /// Advance every room by `dt` seconds of world time. `blazes` lists the fires in each
    /// room (index as in `rooms`).
    pub fn step(&mut self, dt: f32, blazes: &[Vec<RoomBlaze>]) {
        let n = self.rooms.len();
        if n == 0 {
            return;
        }
        // Substeps short enough for the smallest room's layer.
        let longest = self
            .rooms
            .iter()
            .map(|r| dt * r.pace)
            .fold(0.0f32, f32::max);
        let steps = (longest / 0.1).ceil().clamp(1.0, 20.0) as usize;
        self.flames.clear();
        self.flows = vec![[VentFlow::default(); 2]; self.vents.len()];
        for s in 0..steps {
            self.substep(dt / steps as f32, blazes, s + 1 == steps);
        }
        crate::ruin::roofless(self);
    }

    fn substep(&mut self, dt: f32, blazes: &[Vec<RoomBlaze>], last: bool) {
        let n = self.rooms.len();
        let mut mass_in = vec![0.0f32; n];
        let mut heat_in = vec![0.0f32; n];
        let mut soot_in = vec![0.0f32; n];
        let mut mass_out = vec![0.0f32; n];
        let mut soot_out = vec![0.0f32; n];
        let mut heat_out = vec![0.0f32; n];
        // Heat the openings bring into a room as a plume at its floor (fire or hot gas
        // coming up a stairwell or in at a door), and from what height.
        let mut plumes: Vec<Vec<(f64, f32)>> = vec![Vec::new(); n];

        // Fires in each room, as much as their air lets them burn.
        let mut vent_w = vec![0.0f32; n];
        let mut flame_w = vec![0.0f32; n];
        for v in &self.vents {
            if v.open <= 0.0 {
                continue;
            }
            for side in [v.a, v.b].into_iter().flatten() {
                vent_w[side] += v.weight();
            }
            match v.shape {
                VentShape::Wall { .. } => {
                    for side in [v.a, v.b].into_iter().flatten() {
                        flame_w[side] += v.flame_weight();
                    }
                }
                // Only up.
                VentShape::Floor { .. } => {
                    if let Some(a) = v.a {
                        flame_w[a] += v.flame_weight();
                    }
                }
            }
        }
        let mut ejected = vec![0.0f32; n];
        // Air the flames burn: at least this much must come into the layer (about 3 MJ for
        // each kilogram of air whatever burns, Huggett).
        let mut air_kg_s = vec![0.0f32; n];
        // Heat that radiates out of the openings from the layer behind them, W.
        let mut radiated = vec![0.0f32; n];
        let mut fuel_next: Vec<Vec<(f64, f32)>> = vec![Vec::new(); n];
        for i in 0..n {
            let pace = self.rooms[i].pace;
            let dtp = dt * pace;
            let r = &mut self.rooms[i];
            if r.lining_left_kg.is_nan() {
                r.lining0_kg = match r.lining {
                    Lining::Timber => r.lining_area() * r.lining_kg_m2,
                    Lining::Plaster => r.lining_area() * r.lining_kg_m2 * 0.5,
                    Lining::Stone => 0.0,
                };
                r.lining_left_kg = r.lining0_kg;
            }
            let mut objects_w = 0.0f32;
            // Flames against the ceiling: each lights the boards over it (a couple of m²).
            let mut touching = 0.0f32;
            for b in blazes.get(i).into_iter().flatten() {
                objects_w += b.hrr_w;
                if b.hrr_w > 20_000.0 && b.top_y >= r.ceiling_y - 0.15 {
                    touching += 2.0;
                }
            }
            let touches_ceiling = touching > 0.0;
            // The lining: catches from a hot layer or a flame against the ceiling, and burns
            // over more of its surface the hotter the room.
            let t = r.layer_c(r.ambient_c);
            let catches = match r.lining {
                Lining::Timber => LINING_CATCHES_C,
                Lining::Plaster => LINING_CATCHES_C + 150.0,
                Lining::Stone => f32::INFINITY,
            };
            let left = if r.lining0_kg > 0.0 {
                r.lining_left_kg / r.lining0_kg
            } else {
                0.0
            };
            let lit = r.lining_burning > 0.0 || t >= catches || touches_ceiling;
            // Where water was thrown on it, it doesn't burn.
            let covered =
                (r.wet_kg * crate::douse::WETS_M2_PER_KG / r.lining_area().max(1.0)).min(1.0);
            let target = if lit && left > 0.03 {
                (((t - 250.0) / 450.0).clamp(0.0, 1.0))
                    .max((touching / r.lining_area().max(1.0)).min(0.2))
                    * (1.0 - covered)
            } else {
                0.0
            };
            r.lining_burning += (target - r.lining_burning) * (dtp / 15.0).min(1.0);
            if r.lining_burning < 0.005 && target == 0.0 {
                r.lining_burning = 0.0;
            }
            let lining_kg_s = (LINING_KG_M2S * r.lining_area() * r.lining_burning)
                .min(r.lining_left_kg / dtp.max(1e-3));
            r.lining_left_kg = (r.lining_left_kg - lining_kg_s * dtp).max(0.0);
            // A quarter of it chars to embers, which burn away over hours (an hour's time
            // constant: strong glow for 1 to 3 h, embers under the ash for many more).
            r.embers_kg = (r.embers_kg + EMBER_SHARE * lining_kg_s * dtp) * (-dtp / EMBERS_S).exp();
            if r.roofless {
                // Open to the sky: the smoke goes straight up out of it.
                let k = (-dtp / 4.0).exp();
                r.layer_kg *= k;
                r.layer_j *= k;
                r.soot_kg *= k;
            }
            let lining_w = lining_kg_s * WOOD_J_KG;
            if r.wet_kg > 0.0 {
                // The water on the walls and floor boils off in the heat of the lining's own
                // flames and the hot layer's glow, its steam joining the layer.
                let wetted = (r.wet_kg * crate::douse::WETS_M2_PER_KG).min(r.lining_area());
                let heat = crate::douse::SURFACE_FEEDBACK * lining_w + r.flux_down() * wetted * 0.5;
                let boiled = (heat * dtp / crate::douse::WATER_J_KG).min(r.wet_kg);
                r.wet_kg -= boiled;
                r.layer_kg += boiled;
                r.layer_j += boiled * CP * 373.15;
                r.wet_kg *= (-dtp / 900.0).exp();
                if r.wet_kg < 1e-3 {
                    r.wet_kg = 0.0;
                }
            }
            let incoming_w: f32 = r.fuel_in.iter().map(|f| f.1).sum();
            let total = objects_w + lining_w + incoming_w;
            // As much as its openings let air in (a shut room smoulders on a leak).
            let air_w = VENT_W * vent_w[i] + 30_000.0;
            let inside = total.min(air_w);
            r.hrr_w = inside;
            air_kg_s[i] = inside / 3.0e6;
            // The wood's gases come off at about 600 K whether they burn here or out of the
            // windows: mass the layer must carry and heat.
            let fuel_kg_s = (objects_w + lining_w) / WOOD_J_KG;
            mass_in[i] += fuel_kg_s;
            heat_in[i] += fuel_kg_s * CP * 600.0;
            r.ejected_w = total - inside;
            ejected[i] = total - inside;
            r.flashed_over = r.flashed_over || (t > 600.0 && total > 0.0) || r.ejected_w > 0.0;
            let share = if total > 0.0 { inside / total } else { 0.0 };
            // Soot: more where air is short.
            let starved = ((total / air_w - 0.5) / 0.5).clamp(0.0, 1.0);
            let yield_ = SOOT_YIELD[0] + (SOOT_YIELD[1] - SOOT_YIELD[0]) * starved;
            soot_in[i] += total / WOOD_J_KG * yield_;
            // The lining burns in the layer: its heat goes straight in.
            heat_in[i] += CONVECTIVE * lining_w * share;
            // Furniture: a plume each, taking air in on its way up to the layer; and the
            // flames in at the openings, from their sills.
            for b in blazes.get(i).into_iter().flatten() {
                plumes[i].push((b.base_y, CONVECTIVE * b.hrr_w * share));
            }
            for &(y, w) in &r.fuel_in {
                plumes[i].push((y, CONVECTIVE * w * share));
            }
        }

        // Openings: hot gas pours out where a layer reaches down past an opening's top,
        // flames come out where a room has more fuel burning than air.
        let mut flames = Vec::new();
        for (k, v) in self.vents.iter().enumerate() {
            if v.open <= 0.0 {
                continue;
            }
            match v.shape {
                VentShape::Wall {
                    sill,
                    soffit,
                    width,
                } => {
                    for (dir, (from, to)) in [(v.a, v.b), (v.b, v.a)].into_iter().enumerate() {
                        let Some(i) = from else {
                            continue;
                        };
                        let r = &self.rooms[i];
                        let z = r.interface_y();
                        if r.layer_kg < 1e-3 || z >= soffit {
                            continue;
                        }
                        let t_u = r.layer_k();
                        let t_o = match to {
                            Some(j) => self.rooms[j].gas_c_at(soffit) + 273.15,
                            None => r.ambient_c + 273.15,
                        };
                        if t_u <= t_o + 1.0 {
                            continue;
                        }
                        // Hot gas leaves through the part of the opening above the layer's
                        // underside, but never below the neutral plane: cool air comes in
                        // under it (about 0.4 of the way up for a hot room, Rockett).
                        let neutral = sill + 0.4 * (soffit - sill);
                        let dh = (soffit - z.max(neutral)).max(0.0) as f32;
                        let rho = RHO_T / t_u;
                        let kg_s = (2.0 / 3.0)
                            * CD
                            * width
                            * v.open
                            * rho
                            * (2.0 * G * (t_u - t_o) / t_o).sqrt()
                            * dh.powf(1.5);
                        let kg_s = kg_s.min(r.layer_kg / dt * 0.5);
                        let soot = kg_s * r.soot_kg / r.layer_kg.max(1e-3);
                        mass_out[i] += kg_s;
                        soot_out[i] += soot;
                        heat_out[i] += kg_s * CP * t_u;
                        if let Some(j) = to {
                            // Pours in at the next room's ceiling, mixing as it goes.
                            plumes[j].push((soffit - dh as f64 * 0.5, kg_s * CP * (t_u - t_o)));
                            soot_in[j] += soot;
                        }
                        if last {
                            let f = &mut self.flows[k][dir];
                            f.kg_s = kg_s;
                            f.soot_kg_s = soot;
                            f.temperature_c = t_u - 273.15;
                        }
                    }
                    // The layer shines out through the part of the opening it reaches down
                    // past, at whatever is cooler beyond.
                    for (from, to) in [(v.a, v.b), (v.b, v.a)] {
                        let Some(i) = from else {
                            continue;
                        };
                        let r = &self.rooms[i];
                        let reach = (soffit - r.interface_y().max(sill)).max(0.0) as f32;
                        if r.layer_kg < 1e-3 || reach <= 0.0 {
                            continue;
                        }
                        let t_o = match to {
                            Some(j) => self.rooms[j].gas_c_at(soffit) + 273.15,
                            None => r.ambient_c + 273.15,
                        };
                        let t_u = r.layer_k();
                        if t_u > t_o {
                            radiated[i] += r.emissivity().max(0.3)
                                * SIGMA
                                * (t_u.powi(4) - t_o.powi(4))
                                * width
                                * v.open
                                * reach;
                        }
                    }
                    // Flames out of it: the share of each side's unburnt fuel its air would
                    // have taken.
                    for (side, other, out) in [(v.a, v.b, v.normal), (v.b, v.a, -v.normal)] {
                        let Some(i) = side else {
                            continue;
                        };
                        if ejected[i] <= 0.0 || flame_w[i] <= 0.0 {
                            continue;
                        }
                        let w = ejected[i] * v.flame_weight() / flame_w[i];
                        if w <= 1000.0 {
                            continue;
                        }
                        if let Some(j) = other {
                            // Into the next room: its fire now, as far as its air goes.
                            fuel_next[j].push((sill, w));
                        }
                        if last {
                            let h_open = (soffit - sill) as f32;
                            let kg_s = w / WOOD_J_KG;
                            // Law: the flame's tip stands 12.8 (R / W)^(2/3) over the
                            // opening's sill (R the excess burning rate, kg/s).
                            let tall = 12.8 * (kg_s / width.max(0.3)).powf(2.0 / 3.0) - h_open;
                            let right = Vec3::Y.cross(v.normal).normalize_or_zero();
                            flames.push(VentFlame {
                                top: v.center + DVec3::Y * (soffit - v.center.y),
                                out: Vec3::new(out.x, 0.0, out.z).normalize_or_zero(),
                                along: right * width * 0.5,
                                hrr_w: w,
                                height_m: tall.clamp(0.4, 6.0),
                                opening_m: h_open,
                            });
                        }
                    }
                }
                VentShape::Floor { area } => {
                    // Up from the room below into the one above (or out through the roof).
                    let Some(i) = v.a else {
                        continue;
                    };
                    let r = &self.rooms[i];
                    if r.layer_kg < 1e-3 {
                        continue;
                    }
                    let t_u = r.layer_k();
                    let t_o = match v.b {
                        Some(j) => self.rooms[j].gas_c_at(v.center.y + 0.1) + 273.15,
                        None => r.ambient_c + 273.15,
                    };
                    if t_u <= t_o + 1.0 {
                        continue;
                    }
                    let d = r.layer_depth().min(2.0);
                    let speed = (2.0 * G * d * (t_u - t_o) / t_o).sqrt().min(4.0);
                    // Up through half of it, cool air down through the other half.
                    let kg_s =
                        (0.5 * CD * area * v.open * RHO_T / t_u * speed).min(r.layer_kg / dt * 0.5);
                    let soot = kg_s * r.soot_kg / r.layer_kg.max(1e-3);
                    mass_out[i] += kg_s;
                    soot_out[i] += soot;
                    heat_out[i] += kg_s * CP * t_u;
                    if let Some(j) = v.b {
                        plumes[j].push((v.center.y, kg_s * CP * (t_u - t_o)));
                        mass_in[j] += kg_s;
                        heat_in[j] += kg_s * CP * t_o;
                        soot_in[j] += soot;
                    }
                    if last {
                        let f = &mut self.flows[k][0];
                        f.kg_s = kg_s;
                        f.soot_kg_s = soot;
                        f.temperature_c = t_u - 273.15;
                    }
                    // Flames up the stairs: the room above's fire now.
                    if ejected[i] > 0.0
                        && flame_w[i] > 0.0
                        && let Some(j) = v.b
                    {
                        fuel_next[j].push((v.center.y, ejected[i] * v.flame_weight() / flame_w[i]));
                    }
                }
            }
        }
        if last {
            self.flames = flames;
        }
        for (r, fuel) in self.rooms.iter_mut().zip(fuel_next) {
            r.fuel_in = fuel;
        }

        // Layers: what came in, what left, what the walls took.
        for i in 0..n {
            let dtp = dt * self.rooms[i].pace;
            let r = &mut self.rooms[i];
            let ta = r.ambient_c + 273.15;
            let z_i = r.interface_y();
            let mut entrained_kg_s = 0.0f32;
            for &(y, qc) in &plumes[i] {
                if qc <= 0.0 {
                    continue;
                }
                // NFPA 92: air taken in by a plume rising z meters (convective Q in kW):
                // little within the flame, more above its mean height.
                let z = ((z_i - y) as f32).max(0.0);
                let q_kw = qc / 1000.0;
                let flame = 0.166 * q_kw.powf(0.4);
                let entrained = if z < flame {
                    0.032 * q_kw.powf(0.6) * z
                } else {
                    0.071 * q_kw.powf(1.0 / 3.0) * z.powf(5.0 / 3.0) + 0.0018 * q_kw
                };
                entrained_kg_s += entrained;
                mass_in[i] += entrained;
                heat_in[i] += entrained * CP * ta + qc;
            }
            // However low the layer, the air the flames burn came in and is in it now.
            let short = air_kg_s[i] - entrained_kg_s;
            if short > 0.0 {
                mass_in[i] += short;
                heat_in[i] += short * CP * ta;
            }
            let t_u = r.layer_k();
            // Walls and ceiling take heat: fast while they are cold, √(kρc / t) (thermal
            // inertia kρc: timber 0.1, plaster 0.5, stone 2 MW²s/m⁴K²), as MQH's.
            let inertia = match r.lining {
                Lining::Timber => 1.0e5,
                Lining::Plaster => 5.0e5,
                Lining::Stone => 2.0e6,
            };
            let conduct = (inertia / r.heated_s.max(5.0)).sqrt().clamp(6.0, 250.0);
            // ...through the gas's own film first: convection and the layer's radiation
            // (whose share grows as T³), in series with what the wall can take away.
            let film = 12.0 + 4.0 * r.emissivity().max(0.1) * SIGMA * t_u.powi(3);
            let h = 1.0 / (1.0 / film + 1.0 / conduct);
            // The ceiling and the walls the layer covers, and the floor and lower walls as
            // far as the layer shines down on them.
            let lower = r.area + r.perimeter * (r.height() - r.layer_depth());
            let wetted = r.area + r.perimeter * r.layer_depth() + r.emissivity() * lower;
            // (While the layer is a thin ceiling jet the walls take most of what comes in,
            // but not more: the smoke still gathers, warm, under the ceiling.)
            let hot_in = (heat_in[i] - mass_in[i] * CP * ta).max(0.0);
            let stored = (r.layer_j - r.layer_kg * CP * ta).max(0.0);
            let loss = if r.layer_kg > 1e-3 {
                (h * wetted * (t_u - ta).max(0.0)).min(0.75 * hot_in + 0.1 * stored / dtp.max(1e-3))
            } else {
                0.0
            };
            r.layer_kg = (r.layer_kg + (mass_in[i] - mass_out[i]) * dtp).max(0.0);
            let loss = loss + radiated[i].min(0.5 * stored / dtp.max(1e-3));
            r.layer_j = (r.layer_j + (heat_in[i] - heat_out[i] - loss) * dtp).max(0.0);
            r.soot_kg = (r.soot_kg + (soot_in[i] - soot_out[i]) * dtp).max(0.0);
            if r.layer_kg < 1e-3 {
                r.reset();
                continue;
            }
            // Never cooler than the air it came from, nor hotter than a fire's gas gets (soot
            // radiates and the gas dissociates past about 1250 °C); never deeper than the room.
            r.layer_j = r
                .layer_j
                .clamp(r.layer_kg * CP * ta, r.layer_kg * CP * (1250.0 + 273.15));
            let full = r.area * r.height() * RHO_T / r.layer_k();
            if r.layer_kg > full {
                let k = full / r.layer_kg;
                r.layer_kg *= k;
                r.layer_j *= k;
                r.soot_kg *= k;
            }
            if r.layer_c(r.ambient_c) > r.ambient_c + 5.0 {
                r.heated_s += dtp;
            } else if r.soot_kg < 1e-4 && mass_in[i] <= 0.0 {
                // Cooled and cleared: gone.
                r.reset();
            }
        }
    }

    /// Doors, glass and shutters that the heat opened: how open each now is.
    fn break_openings(&mut self, dt: f32, burn_s: &mut HashMap<Entity, f32>) {
        for (k, v) in self.vents.iter().enumerate() {
            if v.breaks == Breaks::Never {
                continue;
            }
            let entity = self.portal_of[k];
            if self.opened.contains_key(&entity) {
                continue;
            }
            let (y, pace): (f64, f32) = match v.shape {
                VentShape::Wall { soffit, .. } => (soffit - 0.05, 1.0),
                VentShape::Floor { .. } => (v.center.y, 1.0),
            };
            let mut hottest = f32::MIN;
            let mut paced = pace;
            for i in [v.a, v.b].into_iter().flatten() {
                let r = &self.rooms[i];
                hottest = hottest.max(r.gas_c_at(y));
                paced = paced.max(r.pace);
            }
            match v.breaks {
                Breaks::Glass if hottest >= GLASS_BREAKS_C => {
                    self.opened.insert(entity, 1.0);
                }
                Breaks::Boards if hottest >= BOARDS_BURN_C => {
                    let s = burn_s.entry(entity).or_default();
                    *s += dt * paced * ((hottest - BOARDS_BURN_C) / 300.0 + 1.0);
                    if *s >= BOARDS_BURN_S {
                        self.opened.insert(entity, 1.0);
                    }
                }
                _ => {}
            }
        }
    }
}

// ---------------------------------------------------------------- the world

/// Seconds that shutters and doors have stood in heat, by portal.
#[derive(Resource, Debug, Clone, Default)]
pub struct BoardHeat(pub HashMap<Entity, f32>);

/// World bounds of a room's boxes and their floor area and perimeter.
fn room_bounds(to_local: &DAffine3, boxes: &[engine_world::RoomBox]) -> (DVec3, DVec3, f32, f32) {
    let to_world = to_local.inverse();
    let mut min = DVec3::splat(f64::MAX);
    let mut max = DVec3::splat(f64::MIN);
    let mut area = 0.0f32;
    let mut perimeter = 0.0f32;
    for b in boxes {
        for i in 0..8 {
            let s = Vec3::new(
                if i & 1 == 0 { -1.0 } else { 1.0 },
                if i & 2 == 0 { -1.0 } else { 1.0 },
                if i & 4 == 0 { -1.0 } else { 1.0 },
            );
            let p = to_world.transform_point3((b.center + b.half_extents * s).as_dvec3());
            min = min.min(p);
            max = max.max(p);
        }
        area += 4.0 * b.half_extents.x * b.half_extents.z;
        perimeter += 4.0 * (b.half_extents.x + b.half_extents.z);
    }
    (min, max, area, perimeter)
}

/// A fire started in a room on purpose (a lamp knocked over, a torch thrown in by the
/// wardens): spilt oil and straw on the floor, already burning, 0.7 m across. What stands
/// near it catches from it, and the room's fire grows from there.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct StartedFire;

/// Start a fire on the floor at `at` (its y is dropped to the floor of the room it is in):
/// a few hundred kW at its height, burnt out in about four minutes.
pub fn start_fire(world: &mut World, at: DVec3) -> Entity {
    let floor = {
        let fires = world.resource::<RoomFires>();
        fires
            .room_at(at)
            .map(|i| fires.rooms[i].floor_y)
            .unwrap_or(at.y)
    };
    world
        .spawn(started_fire(DVec3::new(at.x, floor + 0.05, at.z)))
        .id()
}

/// What [`start_fire`] spawns, standing at `at`.
pub fn started_fire(at: DVec3) -> impl Bundle {
    (
        Name::new("Started fire"),
        StartedFire,
        Transform::from_translation(at),
        Combustible {
            fuel_kg: 4.0,
            moisture: 0.02,
            ignition_c: 250.0,
            temperature_c: 900.0,
            ..Default::default()
        },
        crate::objects::BurnTime(240.0),
        FlameShape {
            radius: 0.35,
            height: 0.9,
            offset: [0.0, 0.0, 0.0],
        },
    )
}

/// Rebuild the rooms and openings from [`Indoors`] (keeping each room's fire), and step them.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn step_rooms(
    clock: Res<crate::sim::FireClock>,
    indoors: Res<Indoors>,
    weather: Res<engine_world::WeatherState>,
    mut fires: ResMut<RoomFires>,
    mut heat: ResMut<BoardHeat>,
    rooms: Query<&FireRoom>,
    objects: Query<
        (
            &GlobalTransform,
            &Combustible,
            &Burning,
            Option<&FlameShape>,
        ),
        // A kept fire (a hearth, a brazier, a forge) is no room fire: it neither fills the
        // room's smoke layer nor sets it alight (a hearth's smoke goes up its chimney).
        Without<crate::objects::ContainedFire>,
    >,
    mut portals: Query<&mut engine_world::Portal>,
    unroofed: Query<(), With<crate::ruin::Unroofed>>,
    mut story: MessageWriter<StoryEvent>,
) {
    let dt = clock.stepped;
    if dt <= 0.0 {
        return;
    }
    let ambient_c = weather.temperature_c;
    let fires = &mut *fires;
    // Rooms: as they stand this frame, each keeping its fire by name.
    let mut old: HashMap<String, RoomFire> = std::mem::take(&mut fires.rooms)
        .into_iter()
        .map(|r| (r.name.clone(), r))
        .collect();
    fires.by_name.clear();
    for entry in &indoors.rooms {
        // A room fire unroofed is still followed (it smoulders), though no longer indoor.
        if !entry.indoor && !unroofed.contains(entry.entity) {
            continue;
        }
        let (min, max, area, perimeter) = room_bounds(&entry.to_local, &entry.boxes);
        let how = rooms.get(entry.entity).copied().unwrap_or(FireRoom {
            lining: Lining::Stone,
            lining_kg_m2: 0.0,
            pace: 1.0,
        });
        let mut r = old.remove(&entry.name).unwrap_or_else(|| RoomFire {
            name: entry.name.clone(),
            floor_y: 0.0,
            ceiling_y: 0.0,
            area: 0.0,
            perimeter: 0.0,
            min,
            max,
            lining: how.lining,
            lining_kg_m2: how.lining_kg_m2,
            pace: 1.0,
            layer_kg: 0.0,
            layer_j: 0.0,
            soot_kg: 0.0,
            heated_s: 0.0,
            lining_left_kg: f32::NAN,
            lining0_kg: 0.0,
            lining_burning: 0.0,
            wet_kg: 0.0,
            embers_kg: 0.0,
            roofless: false,
            hrr_w: 0.0,
            ejected_w: 0.0,
            flashed_over: false,
            alight: false,
            ambient_c,
            fuel_in: Vec::new(),
            to_world: DAffine3::IDENTITY,
            boxes: Vec::new(),
        });
        r.floor_y = min.y;
        r.ceiling_y = max.y;
        r.min = min;
        r.max = max;
        r.area = area;
        r.perimeter = perimeter;
        r.pace = how.pace.max(0.01);
        r.lining = how.lining;
        r.lining_kg_m2 = how.lining_kg_m2;
        r.ambient_c = ambient_c;
        r.to_world = entry.to_local.inverse();
        r.boxes.clone_from(&entry.boxes);
        fires.by_name.insert(r.name.clone(), fires.rooms.len());
        fires.rooms.push(r);
    }
    // Openings.
    fires.vents.clear();
    fires.portal_of.clear();
    for p in &indoors.portals {
        let side = |name: &str| {
            if name.is_empty() {
                None
            } else {
                fires.by_name.get(name).copied()
            }
        };
        let (front, back) = (side(&p.portal.front), side(&p.portal.back));
        if front.is_none() && back.is_none() {
            continue;
        }
        let opened = fires.opened.get(&p.entity).copied().unwrap_or(0.0);
        let breaks = match p.portal.kind {
            PortalKind::Window if p.portal.glass > 0.05 => Breaks::Glass,
            PortalKind::Window | PortalKind::Door => Breaks::Boards,
            PortalKind::Opening => Breaks::Never,
        };
        // A shut door or window still leaks a little round its edges.
        let open = match p.portal.kind {
            PortalKind::Opening => 1.0,
            _ => p.portal.open.clamp(0.0, 1.0).max(opened).max(0.02),
        };
        let half_x = p.axis_x.length();
        let half_y = p.axis_y.length();
        let shape = if p.normal.y.abs() > 0.7 {
            VentShape::Floor {
                area: 4.0 * half_x * half_y,
            }
        } else {
            let up = p.axis_y.y.abs().max(p.axis_x.y.abs()) as f64;
            let h = if p.axis_y.y.abs() >= p.axis_x.y.abs() {
                half_y
            } else {
                half_x
            };
            let w = if p.axis_y.y.abs() >= p.axis_x.y.abs() {
                half_x
            } else {
                half_y
            };
            let _ = up;
            VentShape::Wall {
                sill: p.center.y - h as f64,
                soffit: p.center.y + h as f64,
                width: 2.0 * w,
            }
        };
        // `a` is the back (−normal) side; for a hole in a floor, the room below.
        let (a, b, normal) = match shape {
            VentShape::Floor { .. } if p.normal.y < 0.0 => (front, back, -p.normal),
            _ => (back, front, p.normal),
        };
        fires.vents.push(Vent {
            a,
            b,
            shape,
            open,
            center: p.center,
            normal,
            breaks,
        });
        fires.portal_of.push(p.entity);
    }
    // What burns in each room.
    let mut blazes: Vec<Vec<RoomBlaze>> = vec![Vec::new(); fires.rooms.len()];
    let any_hot = fires.rooms.iter().any(|r| r.layer_kg > 0.0);
    for (gt, c, b, shape) in &objects {
        if b.hrr_w <= 0.0 || c.state != BurnState::Burning {
            continue;
        }
        let pos = gt.translation();
        let shape = shape
            .copied()
            .unwrap_or_else(|| FlameShape::from_fuel(b.fuel0_kg.max(c.fuel_kg)));
        let base = shape.base(pos);
        if let Some(i) = fires.room_at(base + DVec3::Y * 0.05) {
            blazes[i].push(RoomBlaze {
                base_y: base.y,
                top_y: base.y + (shape.height * b.intensity.sqrt().max(0.5)) as f64,
                hrr_w: b.hrr_w,
            });
        }
    }
    let burning = blazes.iter().any(|b| !b.is_empty());
    if !burning && !any_hot && fires.rooms.iter().all(|r| r.lining_burning <= 0.0) {
        fires.flames.clear();
        return;
    }
    fires.break_openings(dt, &mut heat.0);
    let was: Vec<(bool, bool)> = fires
        .rooms
        .iter()
        .map(|r| (r.alight, r.flashed_over))
        .collect();
    fires.step(dt, &blazes);
    // For stories: a room catching, a room fully alight.
    for (i, r) in fires.rooms.iter_mut().enumerate() {
        if !r.alight && (blazes.get(i).is_some_and(|b| !b.is_empty()) || r.hrr_w > 20_000.0) {
            r.alight = true;
        }
        let (alight, flashed) = was[i];
        if r.alight && !alight {
            story.write(StoryEvent {
                kind: "room_on_fire".into(),
                place: r.name.clone(),
                ..Default::default()
            });
        }
        if r.flashed_over && !flashed {
            story.write(StoryEvent {
                kind: "room_flashover".into(),
                place: r.name.clone(),
                ..Default::default()
            });
        }
    }
    // Tell the doors and windows that burnt or broke open.
    for (k, &entity) in fires.portal_of.iter().enumerate() {
        if fires.opened.contains_key(&entity)
            && let Ok(mut p) = portals.get_mut(entity)
            && p.open < 1.0
            && fires.vents[k].breaks != Breaks::Never
        {
            fires.was.entry(entity).or_insert((p.open, p.glass));
            p.open = 1.0;
            p.glass = 0.0;
        }
    }
}

/// Room linings char and glow with their room's fire.
pub fn char_linings(
    clock: Res<crate::sim::FireClock>,
    fires: Res<RoomFires>,
    mut q: Query<(&RoomLining, &mut Burning)>,
) {
    if clock.stepped <= 0.0 {
        return;
    }
    for (lining, mut b) in &mut q {
        let Some(r) = fires.room(&lining.room) else {
            continue;
        };
        let used = if r.lining0_kg > 0.0 && r.lining_left_kg.is_finite() {
            1.0 - r.lining_left_kg / r.lining0_kg
        } else {
            0.0
        };
        let burning = r.lining_burning;
        // A lining's mesh is often the wall itself, both faces of it: it glows once the
        // boards are burning through, not while only their inner face is alight (the
        // room's flame sprites show that), or the whole outside of a house would glow. Then
        // it glows as long as the room is hot, and dies down over half a minute as it cools.
        let target = (r.fierce() * r.burnt_through()).max(0.12 * r.smoulder() * r.down());
        let glow = b.glow + (target - b.glow) * (clock.stepped / 30.0).min(1.0);
        let next = Burning {
            fuel0_kg: r.lining0_kg,
            intensity: 0.0,
            glow,
            hrr_w: 0.0,
            consumed_kg: 0.0,
            // Char deepens with the heat it has had, long before the boards are burnt through.
            char: b.char.max((used * 4.0).min(1.0)).max(burning.min(0.6)),
            burning_secs: b.burning_secs + if burning > 0.05 { clock.stepped } else { 0.0 },
            ..*b
        };
        if (next.char - b.char).abs() > 0.01 || (target - b.glow).abs() > 0.02 {
            *b = next;
        }
    }
}

/// Timbers char in the heat they stand in and fall when too little of them is left.
#[allow(clippy::type_complexity)]
pub fn char_timbers(
    mut commands: Commands,
    clock: Res<crate::sim::FireClock>,
    fires: Res<RoomFires>,
    ground: Res<engine_world::Ground>,
    mut q: Query<(
        Entity,
        &GlobalTransform,
        &Transform,
        &mut Timber,
        Option<&Combustible>,
        Option<&mut RigidBody>,
    )>,
    mut ignite: MessageWriter<engine_world::IgniteRequest>,
    mut story: MessageWriter<StoryEvent>,
) {
    let dt = clock.stepped;
    if dt <= 0.0 || fires.rooms.is_empty() {
        return;
    }
    for (entity, gt, transform, mut timber, c, body) in &mut q {
        if timber.fallen {
            continue;
        }
        let p = gt.translation();
        let Some(i) = fires.room_at(p) else {
            continue;
        };
        let r = &fires.rooms[i];
        // How hot it stands: its room's gas, or its own flames.
        let mut gas = r.gas_c_at(p.y);
        if let Some(c) = c
            && c.state == BurnState::Burning
        {
            gas = gas.max(800.0);
        }
        if r.lining_burning > 0.1 {
            gas = gas.max(500.0 + 400.0 * r.lining_burning);
        }
        // Wood chars once its surface passes about 300 °C, as fast as the heat on it allows.
        let flux_kw = if gas > 280.0 {
            SIGMA * ((gas + 273.15).powi(4) - (r.ambient_c + 273.15).powi(4)) / 1000.0
        } else {
            0.0
        };
        let rate = CHAR_M_S_PER_KW * flux_kw;
        if rate <= 0.0 {
            continue;
        }
        timber.charred_m += rate * dt * r.pace;
        let small = timber.section_m[0].min(timber.section_m[1]);
        let sound = small - 2.0 * timber.charred_m;
        if sound > timber.holds * small {
            continue;
        }
        timber.fallen = true;
        story.write(StoryEvent {
            kind: "beam_falls".into(),
            target: Some(entity),
            place: r.name.clone(),
            ..Default::default()
        });
        // It gives way: a physics body falls by itself; otherwise fire swings it down on its
        // hinge until its free end lies on the floor under it.
        if let Some(mut body) = body {
            body.kind = BodyKind::Dynamic;
            continue;
        }
        let along = gt.transform_vector(Vec3::X).normalize_or_zero();
        let half = timber.length_m * 0.5;
        let pivot = p + (along * half * timber.hinge.signum()).as_dvec3();
        let free = p - (along * half * timber.hinge.signum()).as_dvec3();
        let floor = fires
            .room_at(free - DVec3::Y * 0.3)
            .map(|j| fires.rooms[j].floor_y)
            .or_else(|| ground.height(free))
            .unwrap_or(free.y - 3.0)
            .max(r.floor_y - 0.2);
        let drop = (free.y - floor - small as f64 * 0.5).max(0.0) as f32;
        let swing = Vec3::Y.cross(along).normalize_or_zero();
        // Turning about `axis` by a positive angle brings the free end down; a timber with
        // no hinge drops flat (`stop` < 0: the distance it falls).
        let (pivot, axis, stop) = if timber.hinge == 0.0 {
            (p, swing, -drop)
        } else {
            let stop = (drop / timber.length_m.max(0.1)).clamp(0.0, 1.0).asin();
            (pivot, swing * timber.hinge.signum(), stop)
        };
        commands.entity(entity).insert(FallingTimber {
            pivot,
            axis,
            length: timber.length_m,
            angle: 0.0,
            speed: 0.0,
            stop,
            start: *transform,
            rested: 0.0,
        });
        // Where it lands, the floor under it catches.
        ignite.write(engine_world::IgniteRequest {
            position: DVec3::new(free.x, floor, free.z),
            radius: 0.6,
            temperature_c: 700.0,
            source: Some(entity),
        });
    }
}

/// Swing falling timbers down (every frame, so the fall is smooth).
pub fn fall_timbers(time: Res<Time>, mut q: Query<(&mut FallingTimber, &mut Transform)>) {
    let dt = time.delta_secs().min(0.05);
    for (mut f, mut t) in &mut q {
        if f.rested > 0.0 {
            continue;
        }
        if f.stop < 0.0 {
            // Straight down.
            f.speed += 9.81 * dt;
            f.angle = (f.angle + f.speed * dt).min(-f.stop);
            t.translation = f.start.translation - DVec3::Y * f.angle as f64;
            if f.angle >= -f.stop {
                f.rested = 1e-3;
            }
            continue;
        }
        // A rod swinging on its end: angular acceleration 3g/2L·cos(θ).
        f.speed += 1.5 * 9.81 / f.length.max(0.5) * f.angle.cos() * dt;
        f.angle = (f.angle + f.speed * dt).min(f.stop);
        let q = Quat::from_axis_angle(f.axis, f.angle);
        let rel = f.start.translation - f.pivot;
        t.translation = f.pivot + (q * rel.as_vec3()).as_dvec3();
        t.rotation = q * f.start.rotation;
        if f.angle >= f.stop {
            f.rested = 1e-3;
        }
    }
}

/// A flour dust flash: where, how big, how long ago (drawn as a fireball).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DustFlash {
    pub center: DVec3,
    pub radius: f32,
    pub age: f32,
    /// The sack it burst from.
    pub source: Option<Entity>,
}

/// Dust flashes still burning.
#[derive(Resource, Debug, Clone, Default)]
pub struct DustFlashes(pub Vec<DustFlash>);

/// How long a dust flash's fireball lasts, s.
pub const FLASH_SECS: f32 = 1.2;

/// Flour that catches or stands in a fire bursts and flashes.
#[allow(clippy::too_many_arguments)]
pub fn flash_flour(
    clock: Res<crate::sim::FireClock>,
    time: Res<Time>,
    mut flashes: ResMut<DustFlashes>,
    mut q: Query<(Entity, &GlobalTransform, &mut Flour, &mut Combustible)>,
    mut impulse: MessageWriter<engine_world::WorldImpulse>,
    mut ignite: MessageWriter<engine_world::IgniteRequest>,
    mut smoke: MessageWriter<engine_world::SmokeEmission>,
    mut story: MessageWriter<StoryEvent>,
    fires: Res<RoomFires>,
) {
    let dt = time.delta_secs();
    flashes.0.retain_mut(|f| {
        f.age += dt;
        f.age < FLASH_SECS
    });
    if clock.stepped <= 0.0 {
        return;
    }
    for (entity, gt, mut flour, mut c) in &mut q {
        // The sack burns through once it is alight or hot: the dust spills into the flames.
        if flour.flashed || (c.state != BurnState::Burning && c.temperature_c < 220.0) {
            continue;
        }
        flour.flashed = true;
        let p = gt.translation() + DVec3::Y * 0.4;
        // Dust burns best at about half a kilo per m³: a sack's spilled cloud is a few
        // cubic meters, and its fire swells it about eight times.
        let cloud_m3 = (flour.kg * 0.3 / 0.5).max(1.0);
        let r = (cloud_m3 * 8.0 * 3.0 / (4.0 * std::f32::consts::PI)).cbrt();
        flashes.0.push(DustFlash {
            center: p + DVec3::Y * (r as f64 * 0.4),
            radius: r,
            age: 0.0,
            source: Some(entity),
        });
        story.write(StoryEvent {
            kind: "flour_flash".into(),
            target: Some(entity),
            place: fires
                .room_at(p)
                .map(|i| fires.rooms[i].name.clone())
                .unwrap_or_default(),
            amount: flour.kg as f64,
            ..Default::default()
        });
        impulse.write(engine_world::WorldImpulse {
            center: p,
            radius: r * 1.6,
            strength: 8.0 + r * 2.0,
            // A flash of dust in the open: a push and a wave of heat, little blast.
            energy_j: flour.kg * 0.3 * 1.5e7 * 0.002,
            heat_c: 900.0,
            source: Some(entity),
        });
        ignite.write(engine_world::IgniteRequest {
            position: p,
            radius: r,
            temperature_c: 1100.0,
            source: Some(entity),
        });
        smoke.write(engine_world::SmokeEmission {
            position: p + DVec3::Y * r as f64,
            velocity: Vec3::Y * 4.0,
            radius: r,
            mass_kg: flour.kg * 0.02,
            temperature_c: 500.0,
            darkness: 0.35,
        });
        // What did not fly up burns on in the sack.
        c.fuel_kg = (c.fuel_kg - flour.kg * 0.3).max(c.fuel_kg * 0.3);
        c.state = BurnState::Burning;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A room of `w × d × h` meters on the floor at height `y`.
    fn room(name: &str, w: f32, d: f32, h: f32, y: f64, lining: Lining) -> RoomFire {
        RoomFire {
            name: name.into(),
            floor_y: y,
            ceiling_y: y + h as f64,
            area: w * d,
            perimeter: 2.0 * (w + d),
            min: DVec3::new(0.0, y, 0.0),
            max: DVec3::new(w as f64, y + h as f64, d as f64),
            lining,
            lining_kg_m2: 10.0,
            pace: 1.0,
            layer_kg: 0.0,
            layer_j: 0.0,
            soot_kg: 0.0,
            heated_s: 0.0,
            lining_left_kg: f32::NAN,
            lining0_kg: 0.0,
            lining_burning: 0.0,
            wet_kg: 0.0,
            embers_kg: 0.0,
            roofless: false,
            hrr_w: 0.0,
            ejected_w: 0.0,
            flashed_over: false,
            alight: false,
            ambient_c: 15.0,
            fuel_in: Vec::new(),
            to_world: DAffine3::IDENTITY,
            boxes: Vec::new(),
        }
    }

    fn door(a: Option<usize>, b: Option<usize>, sill: f64, soffit: f64, width: f32) -> Vent {
        Vent {
            a,
            b,
            shape: VentShape::Wall {
                sill,
                soffit,
                width,
            },
            open: 1.0,
            center: DVec3::new(0.0, (sill + soffit) * 0.5, 0.0),
            normal: Vec3::X,
            breaks: Breaks::Never,
        }
    }

    fn fires(rooms: Vec<RoomFire>, vents: Vec<Vent>) -> RoomFires {
        let mut f = RoomFires {
            by_name: rooms
                .iter()
                .enumerate()
                .map(|(i, r)| (r.name.clone(), i))
                .collect(),
            portal_of: vec![Entity::PLACEHOLDER; vents.len()],
            rooms,
            vents,
            ..Default::default()
        };
        f.flows = vec![[VentFlow::default(); 2]; f.vents.len()];
        f
    }

    /// A tavern: common room with a door out and a window, a kitchen through a door, a
    /// stairwell to an upstairs hall with a window, a cellar under a trap door.
    fn tavern(lining: Lining) -> RoomFires {
        let rooms = vec![
            room("common", 8.0, 6.0, 2.8, 0.0, lining),
            room("kitchen", 4.0, 6.0, 2.8, 0.0, lining),
            room("upstairs", 12.0, 6.0, 2.6, 3.0, lining),
            room("cellar", 6.0, 5.0, 2.2, -2.4, Lining::Stone),
        ];
        let mut stair = door(Some(0), Some(2), 0.0, 0.0, 0.0);
        stair.shape = VentShape::Floor { area: 1.0 * 2.5 };
        stair.center = DVec3::new(0.0, 2.9, 0.0);
        let mut trap = door(Some(3), Some(0), 0.0, 0.0, 0.0);
        trap.shape = VentShape::Floor { area: 0.8 * 0.8 };
        trap.center = DVec3::new(0.0, -0.1, 0.0);
        let vents = vec![
            door(Some(0), None, 0.0, 2.0, 1.0),
            door(Some(0), None, 0.9, 1.9, 1.2),
            door(Some(0), Some(1), 0.0, 2.0, 0.9),
            stair,
            door(Some(2), None, 3.9, 4.9, 1.0),
            trap,
        ];
        fires(rooms, vents)
    }

    /// Run `secs` with a fire of `hrr_w` in room 0 and its contents catching as the room
    /// heats (like the objects do); returns the times rooms flashed over.
    fn burn(f: &mut RoomFires, secs: f32, hrr_w: impl Fn(f32, &RoomFires) -> f32) -> Vec<f32> {
        let dt = 0.05;
        let mut t = 0.0;
        let mut flashed = vec![f32::NAN; f.rooms.len()];
        while t < secs {
            let q = hrr_w(t, f);
            let mut blazes = vec![Vec::new(); f.rooms.len()];
            // Its flames as tall as Heskestad's for a fire a meter across.
            let tall = (0.235 * (q / 1000.0).powf(0.4) - 1.02).max(0.3) as f64;
            blazes[0].push(RoomBlaze {
                base_y: f.rooms[0].floor_y + 0.5,
                top_y: f.rooms[0].floor_y + 0.5 + tall,
                hrr_w: q,
            });
            f.step(dt, &blazes);
            for (i, r) in f.rooms.iter().enumerate() {
                if r.flashed_over && flashed[i].is_nan() {
                    flashed[i] = t;
                }
            }
            t += dt;
        }
        flashed
    }

    #[test]
    fn a_room_heats_as_mccaffrey_quintiere_and_harkleroad_measured() {
        // MQH: ΔT = 6.85 (Q² / (A√H · h_k A_T))^(1/3), Q in kW, h_k = √(kρc / t) in kW/m²K.
        for (lining, inertia) in [(Lining::Timber, 0.1f32), (Lining::Stone, 2.0)] {
            for q_mw in [0.5f32, 1.0, 2.0] {
                let mut f = fires(
                    vec![room("r", 6.0, 5.0, 2.6, 0.0, lining)],
                    vec![door(Some(0), None, 0.0, 2.0, 0.9)],
                );
                f.rooms[0].lining_kg_m2 = 0.0;
                let secs = 300.0;
                let mut t = 0.0;
                while t < secs {
                    let blazes = vec![vec![RoomBlaze {
                        base_y: 0.3,
                        top_y: 1.0,
                        hrr_w: q_mw * 1e6,
                    }]];
                    f.step(0.05, &blazes);
                    t += 0.05;
                }
                let r = &f.rooms[0];
                let a_t = 2.0 * r.area + r.perimeter * r.height();
                let ah = 0.9 * 2.0 * 2.0f32.sqrt();
                let q = r.hrr_w / 1000.0;
                let hk = (inertia / secs).sqrt();
                let mqh = 6.85 * (q * q / (ah * hk * a_t)).powf(1.0 / 3.0);
                let ours = r.layer_c(15.0) - 15.0;
                eprintln!(
                    "{lining:?} {q_mw} MW: ours {ours:.0} °C over the air, MQH {mqh:.0}; depth {:.2} m, {:.0} kW inside, out {:.2} kg/s, heated {:.0}",
                    r.layer_depth(),
                    q,
                    f.flows[0][0].kg_s + f.flows[0][1].kg_s,
                    r.heated_s
                );
                assert!(
                    (ours / mqh - 1.0).abs() < 0.3,
                    "{lining:?} {q_mw} MW: {ours} against {mqh}"
                );
            }
        }
    }

    #[test]
    fn smoke_fills_the_room_above_before_the_one_beside_and_never_the_cellar() {
        // A table on fire (a t-squared fire to 300 kW): the stairwell fills the hall
        // upstairs while the kitchen door's top is still above the layer.
        let mut f = tavern(Lining::Stone);
        let mut upstairs_first = None;
        let dt = 0.05;
        for k in 0..(120.0 / dt) as i32 {
            let t = k as f32 * dt;
            let q = (0.047e3 * t * t).min(300_000.0);
            let mut blazes = vec![Vec::new(); 4];
            blazes[0].push(RoomBlaze {
                base_y: 0.5,
                top_y: 1.5,
                hrr_w: q,
            });
            f.step(dt, &blazes);
            if k % 200 == 0 {
                eprintln!(
                    "{t:>4.0} s {:>4.0} kW: common {:.1} kg {:.2} m {:.0} °C, kitchen {:.2} m, upstairs {:.2} m {:.0} °C, stair {:.2} kg/s",
                    q / 1000.0,
                    f.rooms[0].layer_kg,
                    f.rooms[0].layer_depth(),
                    f.rooms[0].layer_c(15.0),
                    f.rooms[1].layer_depth(),
                    f.rooms[2].layer_depth(),
                    f.rooms[2].layer_c(15.0),
                    f.flows[3][0].kg_s
                );
            }
            if upstairs_first.is_none() && f.rooms[2].layer_depth() > 0.3 {
                upstairs_first = Some((t, f.rooms[1].layer_depth()));
            }
        }
        let (t, kitchen) = upstairs_first.expect("the hall upstairs fills");
        eprintln!(
            "upstairs 0.3 m deep at {t:.0} s, kitchen then {kitchen:.2} m; after 2 min: common {:.2} m at {:.0} °C, kitchen {:.2} m, upstairs {:.2} m at {:.0} °C, cellar {:.2} m",
            f.rooms[0].layer_depth(),
            f.rooms[0].layer_c(15.0),
            f.rooms[1].layer_depth(),
            f.rooms[2].layer_depth(),
            f.rooms[2].layer_c(15.0),
            f.rooms[3].layer_depth(),
        );
        assert!(kitchen < 0.3, "upstairs fills before the kitchen");
        assert!(
            t < 90.0,
            "the hall upstairs fills within a minute or so: {t}"
        );
        assert_eq!(f.rooms[3].layer_depth(), 0.0, "the cellar stays clear");
        assert!(f.rooms[0].layer_depth() > 0.6);
    }

    #[test]
    fn a_timber_room_flashes_over_and_flames_come_out_of_its_openings() {
        let mut f = tavern(Lining::Timber);
        // Furniture catching as the room heats: a "fast" t-squared fire (0.047 kW/s²) to the
        // 3 MW of a room full of tables and benches.
        let flashed = burn(&mut f, 600.0, |t, _| (47.0 * t * t).min(3.0e6));
        eprintln!(
            "flashover: common {:.0} s, kitchen {:.0} s, upstairs {:.0} s; common {:.0} °C, lining left {:.0} of {:.0} kg",
            flashed[0],
            flashed[1],
            flashed[2],
            f.rooms[0].layer_c(15.0),
            f.rooms[0].lining_left_kg,
            f.rooms[0].lining0_kg
        );
        assert!(
            flashed[0] > 60.0 && flashed[0] < 400.0,
            "flashover within minutes, not at once: {}",
            flashed[0]
        );
        // The fire took the room above and the kitchen through its openings.
        assert!(!flashed[2].is_nan(), "upstairs burns");
        assert!(!flashed[1].is_nan(), "the kitchen burns");
        assert!(flashed[2] > flashed[0] && flashed[1] > flashed[0]);
        assert_eq!(f.rooms[3].layer_depth(), 0.0, "the cellar stays clear");
        // As hot as a burning room gets (700 to 1200 °C measured in post-flashover fires).
        let hot = f.rooms[0].layer_c(15.0);
        assert!((650.0..1300.0).contains(&hot), "a burning room: {hot} °C");
    }

    #[test]
    fn boards_burn_through_only_after_their_inner_face_has_gone() {
        let mut r = room("common", 6.0, 5.0, 2.6, 0.0, Lining::Timber);
        r.lining0_kg = 100.0;
        r.lining_left_kg = 80.0;
        assert_eq!(
            r.burnt_through(),
            0.0,
            "a fifth gone: only the inner face chars"
        );
        r.lining_left_kg = 40.0;
        assert!((r.burnt_through() - 0.5).abs() < 1e-3);
        r.lining_left_kg = 5.0;
        assert_eq!(r.burnt_through(), 1.0);
        // A cold room's char does not glow; a burning lining or a 1000 °C layer does.
        assert_eq!(r.fierce(), 0.0);
        r.lining_burning = 0.7;
        assert_eq!(r.fierce(), 0.7);
    }

    #[test]
    fn a_fully_developed_room_burns_as_its_openings_allow_and_the_rest_comes_out() {
        let mut f = tavern(Lining::Stone);
        f.vents.truncate(2);
        // 5 MW of fuel in a room with a door and a window: A√H = 2.83 + 1.2 = 4.0, so about
        // 6 MW inside.
        burn(&mut f, 60.0, |_, _| 8.0e6);
        let r = &f.rooms[0];
        eprintln!(
            "{:.1} MW in, {:.1} MW out of {} openings; flames {:?}",
            r.hrr_w / 1e6,
            r.ejected_w / 1e6,
            f.flames.len(),
            f.flames.iter().map(|v| v.height_m).collect::<Vec<_>>()
        );
        assert!((r.hrr_w - 6.0e6 - 30_000.0).abs() < 0.3e6);
        assert!(r.ejected_w > 1.5e6);
        assert_eq!(f.flames.len(), 2);
        assert!(f.flames.iter().all(|v| v.height_m > 0.5));
        // A stone room's walls take a lot of heat (MQH puts it near 450 °C).
        assert!(
            r.layer_c(15.0) > 400.0,
            "a fully developed room is hot: {}",
            r.layer_c(15.0)
        );
    }
}
