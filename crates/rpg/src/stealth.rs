//! Being heard (wiki play/stealth.md, "Being heard"): how far a footstep carries.
//!
//! * **Gait** ([`gait_m`], by speed): standing still, nothing; a crouched creep about 2 m; a
//!   walk about 5 m; a run about 9; a sprint 13 and more.
//! * **Floor** ([`Floor`], from the surface underfoot): moss, grass and carpet are quiet (x0.6),
//!   stone and packed earth as they are, gravel, dry leaves and sand loud (x1.5), old boards
//!   loud (x1.5, and they creak when you stop: [`CREAK_M`]), shallow water x1.6, metal grates and
//!   tiles very loud (x2), snow x0.8 (it squeaks but muffles), mud x1.2.
//! * **Armour**: mail jingles and plate clanks: +10% in light armour, +35% in mail, +50% in plate
//!   (the heaviest worn); nothing under a Silent armour enchantment.
//! * **Feet** ([`Feet`]): bare feet x0.8, soft shoes x0.75, boots as they are, iron-shod x1.15.
//! * **Skill**: Sneak takes off up to half at 100 (armour's cost and worn gear's bonus counted),
//!   Soft step (its apprentice perk) a further 15%, Silent Step (the effect `silent_step`) half
//!   again.
//! * **Cover** ([`cover`]): the place's own noise takes off what anyone hears: rain (up to a
//!   third), a crowd within [`CROWD_M`] (up to 30%), and every [`NoiseCover`] in reach (a mill
//!   wheel turning, a forge at work, a waterfall); together at most [`MAX_COVER`].
//!
//! [`Loudness`] is written on every body with skills (`Update`): the game hands its reach to the
//! engine's footstep noise (what the guards hear) and shows it under the sneak eye. A noise is
//! heard as a place, not a person: they go to where it was. Call: `rpg.loudness {who?, floor?,
//! gait?, speed?}`. The game's own story events for this: `stone_landed` (a thrown stone),
//! `lamp_doused` and `trace_found`.

use engine_core::prelude::*;
use engine_world::physics::CharacterState;
use engine_world::{LocomotionMode, LocomotionState, SurfaceMaterials, Water, WeatherState};
use serde::Serialize;
use serde_json::{Value, json};

use crate::api::who;
use crate::items::{ArmourWeight, CharacterStats, Slot};
use crate::{Belongings, RpgRecords, Skills};

/// A board's creak when you stop on it, m.
pub const CREAK_M: f32 = 4.0;
/// How near people must be to make a crowd, m.
pub const CROWD_M: f64 = 10.0;
/// The most the place's own noise takes off.
pub const MAX_COVER: f32 = 0.7;
/// Water this deep or shallower is splashed through (deeper is waded or swum), m.
pub const SHALLOW_M: f32 = 0.6;

/// What a floor is like to walk on quietly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Floor {
    /// Moss, grass, carpet, hay.
    Soft,
    /// Stone, packed earth.
    #[default]
    Earth,
    /// Gravel, dry leaves, sand.
    Loose,
    /// Old wooden boards, raft decks.
    Boards,
    /// Shallow water.
    Water,
    /// Metal grates, tiles, glass, ice.
    Hard,
    Snow,
    Mud,
}

impl Floor {
    pub const ALL: [Floor; 8] = [
        Floor::Soft,
        Floor::Earth,
        Floor::Loose,
        Floor::Boards,
        Floor::Water,
        Floor::Hard,
        Floor::Snow,
        Floor::Mud,
    ];

    /// The floor a surface (the engine's [`SurfaceMaterials`] names) is.
    pub fn of(surface: &str) -> Floor {
        match surface {
            "grass" | "moss" | "carpet" | "fabric" | "hay" | "straw" | "flesh" => Floor::Soft,
            "gravel" | "leaves" | "sand" | "shingle" | "rubble" => Floor::Loose,
            "wood" | "boards" | "planks" | "deck" => Floor::Boards,
            "water" => Floor::Water,
            "metal" | "glass" | "tiles" | "tile" | "ice" | "marble" => Floor::Hard,
            "snow" => Floor::Snow,
            "mud" => Floor::Mud,
            _ => Floor::Earth,
        }
    }

    /// How much louder a step is on it than on packed earth.
    pub fn k(self) -> f32 {
        match self {
            Floor::Soft => 0.6,
            Floor::Earth => 1.0,
            Floor::Loose | Floor::Boards => 1.5,
            Floor::Water => 1.6,
            Floor::Hard => 2.0,
            Floor::Snow => 0.8,
            Floor::Mud => 1.2,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Floor::Soft => "soft",
            Floor::Earth => "earth",
            Floor::Loose => "loose",
            Floor::Boards => "boards",
            Floor::Water => "water",
            Floor::Hard => "hard",
            Floor::Snow => "snow",
            Floor::Mud => "mud",
        }
    }

    pub fn parse(s: &str) -> Option<Floor> {
        Floor::ALL.into_iter().find(|f| f.id() == s)
    }

    /// What the sound bar calls it.
    pub fn label(self) -> &'static str {
        match self {
            Floor::Soft => "Soft ground",
            Floor::Earth => "Earth",
            Floor::Loose => "Gravel",
            Floor::Boards => "Boards",
            Floor::Water => "Water",
            Floor::Hard => "Hard floor",
            Floor::Snow => "Snow",
            Floor::Mud => "Mud",
        }
    }

    /// Boards creak when a foot comes off them.
    pub fn creaks(self) -> bool {
        self == Floor::Boards
    }

    /// It keeps a footprint for a while (snow, mud; sand counts as loose but keeps them too:
    /// see the game's traces).
    pub fn keeps_prints(self) -> bool {
        matches!(self, Floor::Snow | Floor::Mud)
    }
}

/// How someone moves, for noise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Gait {
    #[default]
    Still,
    Crouched,
    Walking,
    Running,
    Sprinting,
}

impl Gait {
    /// From the engine's locomotion: off the ground (jumping, climbing, swimming) no step lands.
    pub fn of(state: &LocomotionState) -> Gait {
        let v = state.velocity;
        let speed = (v.x * v.x + v.z * v.z).sqrt();
        if !state.grounded || speed < 0.25 {
            return Gait::Still;
        }
        match state.mode {
            LocomotionMode::Crouch | LocomotionMode::Slide => Gait::Crouched,
            LocomotionMode::Sprint | LocomotionMode::Dash => Gait::Sprinting,
            LocomotionMode::Run => Gait::Running,
            LocomotionMode::Walk | LocomotionMode::Idle if speed > 3.2 => Gait::Running,
            LocomotionMode::Walk | LocomotionMode::Idle => Gait::Walking,
            _ => Gait::Still,
        }
    }

    /// A usual speed for it, m/s.
    pub fn speed(self) -> f32 {
        match self {
            Gait::Still => 0.0,
            Gait::Crouched => 1.2,
            Gait::Walking => 1.6,
            Gait::Running => 4.5,
            Gait::Sprinting => 7.0,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Gait::Still => "still",
            Gait::Crouched => "crouched",
            Gait::Walking => "walking",
            Gait::Running => "running",
            Gait::Sprinting => "sprinting",
        }
    }

    pub fn parse(s: &str) -> Option<Gait> {
        [
            Gait::Still,
            Gait::Crouched,
            Gait::Walking,
            Gait::Running,
            Gait::Sprinting,
        ]
        .into_iter()
        .find(|g| g.id() == s)
    }
}

/// How far a step carries on packed earth, m, at `speed` (m/s).
pub fn gait_m(gait: Gait, speed: f32) -> f32 {
    let s = speed.max(0.0);
    match gait {
        Gait::Still => 0.0,
        Gait::Crouched => 1.0 + 0.8 * s,
        _ => 2.5 + 1.5 * s,
    }
}

/// How far a thrown stone is heard where it lands on `floor`, m: a crack on boards and
/// flagstones, a thud on earth, nothing much in snow or mud.
pub fn stone_m(floor: Floor) -> f32 {
    match floor {
        Floor::Soft => 5.0,
        Floor::Earth => 10.0,
        Floor::Loose | Floor::Water => 12.0,
        Floor::Boards => 14.0,
        Floor::Hard => 18.0,
        Floor::Snow => 3.0,
        Floor::Mud => 4.0,
    }
}

/// What is on the feet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Feet {
    Bare,
    /// Shoes and soft boots (clothing on the feet).
    Soft,
    /// Leather boots.
    #[default]
    Boots,
    /// Mail and plate on the feet: iron soles.
    Shod,
}

impl Feet {
    pub fn k(self) -> f32 {
        match self {
            Feet::Bare => 0.8,
            Feet::Soft => 0.75,
            Feet::Boots => 1.0,
            Feet::Shod => 1.15,
        }
    }
}

/// How much armour adds to a step.
pub fn armour_k(weight: ArmourWeight) -> f32 {
    match weight {
        ArmourWeight::Clothing => 0.0,
        ArmourWeight::Light => 0.1,
        ArmourWeight::Medium => 0.35,
        ArmourWeight::Heavy => 0.5,
    }
}

/// How quiet someone is apart from their gait and the floor.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub struct Hush {
    pub armour: ArmourWeight,
    /// A Silent armour enchantment: the armour makes no noise.
    pub silent_armour: bool,
    pub feet: Feet,
    /// Sneak as it counts: the skill, less armour's cost, plus worn gear's bonus (0..100).
    pub sneak: f32,
    pub soft_step: bool,
    pub silent_step: bool,
}

impl Hush {
    /// Everything but the floor and the gait, as one factor.
    pub fn k(&self) -> f32 {
        let armour = if self.silent_armour {
            0.0
        } else {
            armour_k(self.armour)
        };
        let skill = 1.0 - 0.5 * (self.sneak / 100.0).clamp(0.0, 1.0);
        let perk = if self.soft_step { 0.85 } else { 1.0 };
        let spell = if self.silent_step { 0.5 } else { 1.0 };
        (1.0 + armour) * self.feet.k() * skill * perk * spell
    }
}

/// `who`'s hush from what they wear, their Sneak and their effects.
pub fn hush_of(world: &World, who: Entity) -> Hush {
    let stats = world
        .get::<CharacterStats>(who)
        .cloned()
        .unwrap_or_default();
    let skills = world.get::<Skills>(who);
    let level = skills.map_or(0.0, |s| s.level("sneak") as f32);
    let feet = match (
        world.get::<Belongings>(who),
        world.get_resource::<RpgRecords>(),
    ) {
        (Some(bag), Some(records)) => bag
            .worn(records)
            .filter(|(_, d)| d.slots.contains(&Slot::Feet))
            .map(|(_, d)| match d.armour.map(|a| a.weight) {
                None | Some(ArmourWeight::Clothing) => Feet::Soft,
                Some(ArmourWeight::Light) => Feet::Boots,
                Some(_) => Feet::Shod,
            })
            .max_by_key(|f| *f as u8)
            .unwrap_or(Feet::Bare),
        _ => Feet::Boots,
    };
    Hush {
        armour: stats.armour_weight,
        // The enchantment zeroes armour's sneak cost, which every armour weight has.
        silent_armour: stats.armour_weight != ArmourWeight::Clothing && stats.costs.sneak == 0.0,
        feet,
        sneak: (level + stats.costs.sneak + stats.sneak_bonus).clamp(0.0, 100.0),
        soft_step: skills.is_some_and(|s| s.has_perk("sneak", "soft_step")),
        silent_step: crate::potions::has(world, who, "silent_step"),
    }
}

/// A noisy place that covers footsteps: a mill wheel turning, a forge at work, a waterfall, a
/// busy kitchen. The game puts it on the thing and turns it on and off.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct NoiseCover {
    /// How far its noise covers, m (falling off to nothing there).
    pub reach_m: f32,
    /// How much it takes off right beside it, 0..1.
    pub mask: f32,
    pub on: bool,
}

impl NoiseCover {
    pub fn new(reach_m: f32, mask: f32) -> Self {
        Self {
            reach_m,
            mask,
            on: true,
        }
    }
}

/// How much of a step the place's own noise covers, 0..[`MAX_COVER`]: rain (mm an hour), the
/// people within [`CROWD_M`], and each noisy thing as (its mask, how far it is, its reach).
pub fn cover(rain_mm_h: f32, crowd: usize, things: &[(f32, f32, f32)]) -> f32 {
    let mut quiet = 1.0f32;
    quiet *= 1.0 - 0.35 * (rain_mm_h / 12.0).clamp(0.0, 1.0);
    quiet *= 1.0 - (crowd as f32 * 0.075).min(0.3);
    for &(mask, d, reach) in things {
        if reach > 0.0 && d < reach {
            quiet *= 1.0 - mask.clamp(0.0, 1.0) * (1.0 - d / reach);
        }
    }
    (1.0 - quiet).clamp(0.0, MAX_COVER)
}

/// How far `who`'s footsteps carry now, and why (written each frame on bodies with skills).
#[derive(Component, Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub struct Loudness {
    /// How far a step is heard, m, after the place's cover.
    pub reach_m: f32,
    /// Before the cover.
    pub raw_m: f32,
    /// What the gait alone gives on earth.
    pub gait_m: f32,
    pub gait: Gait,
    pub floor: Floor,
    /// Everything but floor and gait ([`Hush::k`]).
    pub hush: f32,
    /// What the place's noise takes off, 0..[`MAX_COVER`].
    pub cover: f32,
    /// A creak, m, the moment a foot stops on boards (0 otherwise).
    pub creak_m: f32,
    /// The loudest a walk here would be, m (the sound bar's scale).
    pub walk_m: f32,
}

/// The numbers for one step.
pub fn loudness(gait: Gait, speed: f32, floor: Floor, hush: &Hush, cover: f32) -> Loudness {
    let g = gait_m(gait, speed);
    let raw = g * floor.k() * hush.k();
    let left = 1.0 - cover.clamp(0.0, MAX_COVER);
    Loudness {
        reach_m: raw * left,
        raw_m: raw,
        gait_m: g,
        gait,
        floor,
        hush: hush.k(),
        cover,
        creak_m: 0.0,
        walk_m: gait_m(Gait::Walking, Gait::Walking.speed()) * floor.k() * hush.k() * left,
    }
}

/// The floor under `who`: the surface their feet stand on (the physics' ground, which the game
/// tags by look), shallow water over it, else packed earth.
pub fn floor_under(world: &World, who: Entity) -> Floor {
    let feet = world.get::<Transform>(who).map(|t| t.translation);
    if let (Some(p), Some(water)) = (feet, world.get_resource::<Water>())
        && let Some(s) = water.0.sample(p)
    {
        // The hero's transform is at the middle of the body: feet a metre lower at most.
        let wet = (s.surface_height - (p.y - 1.0)) as f32;
        if wet > 0.03 && wet <= SHALLOW_M + 0.05 && s.depth <= SHALLOW_M + 0.4 {
            return Floor::Water;
        }
    }
    let surface = world
        .get::<CharacterState>(who)
        .and_then(|c| c.ground_surface);
    match (surface, world.get_resource::<SurfaceMaterials>()) {
        (Some(id), Some(table)) => Floor::of(&table.get(id).name),
        _ => Floor::Earth,
    }
}

/// The cover where `who` stands.
pub fn cover_at(world: &mut World, who: Entity) -> f32 {
    let Some(p) = world.get::<Transform>(who).map(|t| t.translation) else {
        return 0.0;
    };
    let rain = world
        .get_resource::<WeatherState>()
        .map_or(0.0, |w| w.precipitation_mm_h);
    let indoors = world
        .get_resource::<engine_world::interior::Indoors>()
        .is_some_and(|i| !i.focus_room.is_empty());
    let mut crowd = 0usize;
    let mut q = world.query::<(Entity, &Transform, &LocomotionState)>();
    for (e, t, _) in q.iter(world) {
        if e != who && t.translation.distance(p) <= CROWD_M {
            crowd += 1;
        }
    }
    let mut things = Vec::new();
    let mut q = world.query::<(&GlobalTransform, &NoiseCover)>();
    for (t, c) in q.iter(world) {
        if c.on {
            things.push((c.mask, t.translation().distance(p) as f32, c.reach_m));
        }
    }
    // Under a roof the rain is a drumming on it: still cover, a little less.
    cover(if indoors { rain * 0.6 } else { rain }, crowd, &things)
}

/// What `who`'s steps sound like now.
pub fn loudness_of(world: &mut World, who: Entity) -> Loudness {
    let state = world
        .get::<LocomotionState>(who)
        .copied()
        .unwrap_or_default();
    let gait = Gait::of(&state);
    let v = state.velocity;
    let speed = (v.x * v.x + v.z * v.z).sqrt();
    let floor = floor_under(world, who);
    let hush = hush_of(world, who);
    let cover = cover_at(world, who);
    loudness(gait, speed, floor, &hush, cover)
}

/// Writes [`Loudness`] on every body with skills and a locomotion, with a creak on boards the
/// moment a walk stops (`Update`).
pub fn hear_steps(world: &mut World) {
    let bodies: Vec<Entity> = world
        .query_filtered::<Entity, (With<Skills>, With<LocomotionState>)>()
        .iter(world)
        .collect();
    for e in bodies {
        let was = world.get::<Loudness>(e).copied();
        let mut now = loudness_of(world, e);
        if now.floor.creaks()
            && now.gait == Gait::Still
            && was.is_some_and(|w| w.gait != Gait::Still && w.gait != Gait::Crouched)
        {
            now.creak_m = CREAK_M * now.hush * (1.0 - now.cover);
        }
        if was != Some(now) {
            world.entity_mut(e).insert(now);
        }
    }
}

/// `rpg.loudness`.
pub fn register(app: &mut App) {
    app.add_systems(Update, hear_steps);
    app.register_api(
        "rpg.loudness",
        "How far the player's (or `who`'s) footsteps carry: {who?, floor? (soft | earth | loose \
         | boards | water | hard | snow | mud), gait? (still | crouched | walking | running | \
         sprinting), speed?} -> {reach_m, raw_m, gait_m, gait, floor, hush, cover, walk_m}. \
         Without floor or gait, as they are now.",
        r#"{"gait": "crouched", "floor": "boards"}"#,
        |world, args: Value| {
            let e = who(world, &args)?;
            let now = loudness_of(world, e);
            let floor = match args.get("floor").and_then(Value::as_str) {
                Some(f) => Floor::parse(f).ok_or_else(|| format!("no floor '{f}'"))?,
                None => now.floor,
            };
            let gait = match args.get("gait").and_then(Value::as_str) {
                Some(g) => Gait::parse(g).ok_or_else(|| format!("no gait '{g}'"))?,
                None => now.gait,
            };
            let speed = args
                .get("speed")
                .and_then(Value::as_f64)
                .map(|s| s as f32)
                .unwrap_or(if args.get("gait").is_some() {
                    gait.speed()
                } else {
                    let v = world
                        .get::<LocomotionState>(e)
                        .map_or(Vec3::ZERO, |l| l.velocity);
                    (v.x * v.x + v.z * v.z).sqrt()
                });
            let hush = hush_of(world, e);
            Ok(json!(loudness(gait, speed, floor, &hush, now.cover)))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain() -> Hush {
        Hush::default()
    }

    #[test]
    fn a_crouch_on_moss_is_a_whisper_and_a_sprint_in_plate_on_a_grate_a_din() {
        let creep = loudness(Gait::Crouched, 1.2, Floor::Soft, &plain(), 0.0);
        assert!(creep.reach_m < 1.5, "a creep on moss: {}", creep.reach_m);
        let walk = loudness(Gait::Walking, 1.6, Floor::Earth, &plain(), 0.0);
        assert!(
            (4.0..6.0).contains(&walk.reach_m),
            "a walk: {}",
            walk.reach_m
        );
        let plate = Hush {
            armour: ArmourWeight::Heavy,
            feet: Feet::Shod,
            ..plain()
        };
        let din = loudness(Gait::Sprinting, 7.0, Floor::Hard, &plate, 0.0);
        assert!(din.reach_m > 40.0, "plate on a grate: {}", din.reach_m);
        assert_eq!(
            loudness(Gait::Still, 0.0, Floor::Hard, &plate, 0.0).reach_m,
            0.0
        );
        // Gravel is louder than grass, boards than earth.
        let on = |f| loudness(Gait::Walking, 1.6, f, &plain(), 0.0).reach_m;
        assert!(on(Floor::Loose) > on(Floor::Earth) && on(Floor::Earth) > on(Floor::Soft));
        assert!(on(Floor::Boards) > on(Floor::Earth) && on(Floor::Hard) > on(Floor::Water));
        // A stone cracks on flagstones and is lost in snow.
        assert!(stone_m(Floor::Hard) > stone_m(Floor::Earth));
        assert!(stone_m(Floor::Snow) < stone_m(Floor::Soft));
    }

    #[test]
    fn sneak_soft_shoes_and_silent_armour_quieten_a_step() {
        let mail = Hush {
            armour: ArmourWeight::Medium,
            ..plain()
        };
        assert!((mail.k() - 1.35).abs() < 1e-5);
        let enchanted = Hush {
            silent_armour: true,
            ..mail
        };
        assert!((enchanted.k() - 1.0).abs() < 1e-5);
        let master = Hush {
            sneak: 100.0,
            feet: Feet::Soft,
            soft_step: true,
            ..plain()
        };
        assert!((master.k() - 0.5 * 0.75 * 0.85).abs() < 1e-5);
        let hushed = Hush {
            silent_step: true,
            ..master
        };
        assert!((hushed.k() - master.k() * 0.5).abs() < 1e-5);
    }

    #[test]
    fn rain_crowds_and_a_mill_wheel_cover_footsteps() {
        assert_eq!(cover(0.0, 0, &[]), 0.0);
        let downpour = cover(20.0, 0, &[]);
        assert!((downpour - 0.35).abs() < 1e-5);
        let market = cover(0.0, 6, &[]);
        assert!((market - 0.3).abs() < 1e-5);
        // Beside the wheel most of it; at the edge of its reach nothing.
        let wheel = cover(0.0, 0, &[(0.6, 1.0, 20.0)]);
        assert!(wheel > 0.55, "{wheel}");
        assert_eq!(cover(0.0, 0, &[(0.6, 20.0, 20.0)]), 0.0);
        // Never all of it.
        assert_eq!(cover(30.0, 12, &[(0.9, 0.0, 10.0)]), MAX_COVER);
        let l = loudness(Gait::Walking, 1.6, Floor::Earth, &plain(), 0.5);
        assert!((l.reach_m - l.raw_m * 0.5).abs() < 1e-5);
    }

    #[test]
    fn surfaces_name_their_floors_and_gaits_come_from_the_locomotion() {
        assert_eq!(Floor::of("grass"), Floor::Soft);
        assert_eq!(Floor::of("gravel"), Floor::Loose);
        assert_eq!(Floor::of("wood"), Floor::Boards);
        assert_eq!(Floor::of("metal"), Floor::Hard);
        assert_eq!(Floor::of("rock"), Floor::Earth);
        assert_eq!(Floor::of("default"), Floor::Earth);
        assert!(Floor::Boards.creaks() && Floor::Snow.keeps_prints());
        let moving = |mode, v: f32| LocomotionState {
            mode,
            velocity: Vec3::new(v, 0.0, 0.0),
            grounded: true,
            ..Default::default()
        };
        assert_eq!(
            Gait::of(&moving(LocomotionMode::Crouch, 1.0)),
            Gait::Crouched
        );
        assert_eq!(Gait::of(&moving(LocomotionMode::Walk, 1.5)), Gait::Walking);
        assert_eq!(Gait::of(&moving(LocomotionMode::Walk, 4.0)), Gait::Running);
        assert_eq!(
            Gait::of(&moving(LocomotionMode::Sprint, 7.0)),
            Gait::Sprinting
        );
        assert_eq!(Gait::of(&moving(LocomotionMode::Walk, 0.1)), Gait::Still);
        let air = LocomotionState {
            grounded: false,
            ..moving(LocomotionMode::Air, 5.0)
        };
        assert_eq!(Gait::of(&air), Gait::Still);
        for f in Floor::ALL {
            assert_eq!(Floor::parse(f.id()), Some(f));
        }
    }
}
