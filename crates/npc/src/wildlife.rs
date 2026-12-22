//! Dynamic fauna: deer and rabbits that graze, wander as a herd, drink at water, bed down and
//! bolt when something comes near (deer and boar keep the day's hours: out at dawn and dusk to
//! drink, grazing through the morning and afternoon, bedded at midday and in the dark); wild
//! boar that root about in sounders (sows with their young) or alone (males) and run, but turn and charge with their tusks when cornered or
//! wounded, or when a sow's young are threatened; wolf packs that roam and hunt together (one
//! tests the herd and singles out the weakest, two flank it, one lies in wait ahead; they give
//! up a long chase and rest), then feed; bird flocks that peck on the ground and take off
//! together.
//!
//! Animals share the NPC module's senses budget (`Perceivables`), tactical world, nav grid and
//! fallback mover, and run on their own `NpcClock`, so slow motion slows them too.
//!
//! What they react to:
//! * anything of another faction that comes inside their flight distance, which grows when it
//!   runs or attacks and shrinks a lot when it sneaks (crouched), so a careful player can get
//!   close to a grazing herd;
//! * scent carried by the wind: deer and wolves smell what is upwind even without seeing it;
//! * being hurt, loud noises (gunfire, explosions, howls) and fire (`HeatField`);
//! * each other: when one herd member bolts the rest follow a moment later (a deer snorts the
//!   alarm, and each of the others looks toward it before it bolts; the herd runs bunched),
//!   alert deer warn the herd, and one bird taking off lifts the whole flock; a deer with a
//!   wolf at its heels zigzags; wolves give a charging boar room.
//!
//! What they know to do depends on the difficulty tier of their faction ([`crate::instinct`]):
//! on Easy they let you closer and run straight; on Hard they run for cover (rabbits into tall
//! grass, where they keep still until you are almost on them; deer into the woods, where they
//! stop to watch) and an alert herd bunches up, the young in the middle; on Extreme boars
//! charge whatever comes near their young, wolves bay a boar they have ringed (sidestepping its
//! rushes, biting from behind) and the one lying in wait picks tall grass. A boar ringed on all
//! sides stands at bay on any tier.

use bevy_platform::collections::HashMap;

use engine_core::math::hash_u64;
use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::locomotion::{LocomotionMode, LocomotionState, MoveIntent};
use engine_world::{
    AnimalCall, CombatDifficulty, DamageEvent, DamageKind, Died, DifficultyTier, ForestCover,
    Ground, GroundWear, HeatField, NoiseEvent, Obscurance, ProjectileTrace, Water, WeatherState,
    WindField, WorldImpulse,
};

use crate::agent::{NpcClock, NpcMotor, NpcVitals};
use crate::den::{self, Denned};
use crate::faction::Faction;
use crate::guard::{self, GuardDog};
use crate::instinct::{self, CoverKind, Instinct};
use crate::locomotion::{FootKind, Footfall, MoverState, SelfPropelled};
use crate::nav::{NavAgent, NavGrid, PathStatus};
use crate::perception::{BodyHeight, Perceivables};
use crate::raid::{self, Fold, FoldInfo, Folded, Raider};
use crate::stalk::{self, StalkPhase, Stalker};
use crate::world_model::TacticalWorld;

/// Kinds of animal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Species {
    #[default]
    Deer,
    Rabbit,
    Wolf,
    Bird,
    /// Wild boar (Sus scrofa).
    Boar,
    /// Sheep: a farm's flock, kept in a fold ([`crate::raid::Folded`]).
    Sheep,
    /// A guard dog: barks at strangers and runs at them with its people
    /// ([`crate::guard::GuardDog`]).
    Dog,
    /// Brown bear: sleeps in its den, warns, bluffs and charges ([`crate::den::Denned`]).
    Bear,
    /// A farm's horse out at grass in its paddock: tame, grazes with the others.
    Horse,
    /// Red fox: out at dawn, dusk and night, alone, mousing in the meadow (listens, then
    /// leaps); slips away from people at 50 m.
    Fox,
    /// Brown rat: about the cellars and yards at night, quick and wary, washes its face.
    Rat,
}

impl Species {
    pub const ALL: [Species; 11] = [
        Species::Deer,
        Species::Rabbit,
        Species::Wolf,
        Species::Bird,
        Species::Boar,
        Species::Sheep,
        Species::Dog,
        Species::Bear,
        Species::Horse,
        Species::Fox,
        Species::Rat,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Species::Deer => "deer",
            Species::Rabbit => "rabbit",
            Species::Wolf => "wolf",
            Species::Bird => "bird",
            Species::Boar => "boar",
            Species::Sheep => "sheep",
            Species::Dog => "dog",
            Species::Bear => "bear",
            Species::Horse => "horse",
            Species::Fox => "fox",
            Species::Rat => "rat",
        }
    }

    /// The sculpted stand-in body it borrows until it has its own (a sheep the boar's stocky
    /// barrel, a dog a smaller wolf, a bear a big boar's), and how big against it.
    pub fn rig(self) -> (Species, f32) {
        match self {
            Species::Sheep => (Species::Boar, 0.95),
            Species::Dog => (Species::Wolf, 0.82),
            Species::Bear => (Species::Boar, 1.7),
            Species::Horse => (Species::Deer, 1.25),
            Species::Fox => (Species::Wolf, 0.55),
            Species::Rat => (Species::Rabbit, 0.45),
            s => (s, 1.0),
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Species::ALL.into_iter().find(|s| s.name() == name)
    }

    pub fn faction(self) -> Faction {
        match self {
            Species::Wolf | Species::Dog | Species::Bear => Faction::PREDATOR,
            _ => Faction::PREY,
        }
    }

    /// Hunted by wolves (boars fight back).
    pub fn is_prey(self) -> bool {
        matches!(
            self,
            Species::Deer | Species::Rabbit | Species::Boar | Species::Sheep
        )
    }

    fn traits(self) -> Traits {
        match self {
            Species::Deer => Traits {
                sight: 55.0,
                hearing: 1.3,
                smell: 70.0,
                flight: 20.0,
                health: 60.0,
                stamina_drain: 1.0 / 9.0,
                stamina_regen: 1.0 / 14.0,
                bite: 0.0,
            },
            Species::Rabbit => Traits {
                sight: 28.0,
                hearing: 1.6,
                smell: 0.0,
                flight: 8.0,
                health: 12.0,
                stamina_drain: 1.0 / 6.0,
                stamina_regen: 1.0 / 8.0,
                bite: 0.0,
            },
            Species::Wolf => Traits {
                sight: 65.0,
                hearing: 1.5,
                smell: 90.0,
                flight: 13.0,
                health: 70.0,
                stamina_drain: 1.0 / 26.0,
                stamina_regen: 1.0 / 10.0,
                bite: 20.0,
            },
            Species::Bird => Traits {
                sight: 30.0,
                hearing: 1.4,
                smell: 0.0,
                flight: 8.0,
                health: 5.0,
                stamina_drain: 0.0,
                stamina_regen: 1.0,
                bite: 0.0,
            },
            // Poor eyes, a keen nose; the bite is a slash of the tusks.
            Species::Boar => Traits {
                sight: 32.0,
                hearing: 1.5,
                smell: 90.0,
                flight: 16.0,
                health: 90.0,
                stamina_drain: 1.0 / 12.0,
                stamina_regen: 1.0 / 12.0,
                bite: 25.0,
            },
            // Tame: people may walk among them; a flock bunches and mills rather than scatters.
            Species::Sheep => Traits {
                sight: 30.0,
                hearing: 1.2,
                smell: 0.0,
                flight: 5.0,
                health: 45.0,
                stamina_drain: 1.0 / 8.0,
                stamina_regen: 1.0 / 12.0,
                bite: 0.0,
            },
            // Flight 0: a dog does not run from strangers; it barks at them.
            Species::Dog => Traits {
                sight: 50.0,
                hearing: 1.8,
                smell: 80.0,
                flight: 0.0,
                health: 50.0,
                stamina_drain: 1.0 / 30.0,
                stamina_regen: 1.0 / 10.0,
                bite: 12.0,
            },
            // Its flight distance is how near a person may come before it reacts; resting
            // bears in Scandinavia let people within about 70 m, active ones 115 m, but
            // react by leaving; at its den it stands its ground ([`crate::den`]).
            Species::Bear => Traits {
                sight: 40.0,
                hearing: 1.5,
                smell: 120.0,
                flight: 25.0,
                health: 400.0,
                stamina_drain: 1.0 / 20.0,
                stamina_regen: 1.0 / 15.0,
                bite: 35.0,
            },
            // Tame: walks off from someone at a couple of metres, and only if hurried.
            Species::Horse => Traits {
                sight: 45.0,
                hearing: 1.4,
                smell: 0.0,
                flight: 3.0,
                health: 160.0,
                stamina_drain: 1.0 / 20.0,
                stamina_regen: 1.0 / 12.0,
                bite: 0.0,
            },
            // Keen ears (it hears voles under the grass), and a fox that knows people keeps
            // well clear of them.
            Species::Fox => Traits {
                sight: 45.0,
                hearing: 1.8,
                smell: 60.0,
                flight: 50.0,
                health: 25.0,
                stamina_drain: 1.0 / 16.0,
                stamina_regen: 1.0 / 10.0,
                bite: 0.0,
            },
            // Near-sighted, all nose and ears; bolts for a hole from a few metres.
            Species::Rat => Traits {
                sight: 12.0,
                hearing: 1.6,
                smell: 25.0,
                flight: 6.0,
                health: 4.0,
                stamina_drain: 1.0 / 10.0,
                stamina_regen: 1.0 / 6.0,
                bite: 0.0,
            },
        }
    }

    /// Body and speeds for the fallback mover.
    pub fn motor(self) -> NpcMotor {
        match self {
            Species::Deer => NpcMotor {
                walk_speed: 1.3,
                run_speed: 6.5,
                sprint_speed: 11.5,
                acceleration: 16.0,
                turn_rate: 6.0,
                radius: 0.4,
                height: 1.5,
                step_height: 0.5,
                ..NpcMotor::default()
            },
            Species::Rabbit => NpcMotor {
                walk_speed: 0.6,
                run_speed: 4.0,
                sprint_speed: 8.5,
                acceleration: 30.0,
                turn_rate: 14.0,
                radius: 0.15,
                height: 0.35,
                step_height: 0.2,
                ..NpcMotor::default()
            },
            Species::Wolf => NpcMotor {
                walk_speed: 1.5,
                run_speed: 7.0,
                sprint_speed: 10.5,
                acceleration: 18.0,
                turn_rate: 8.0,
                radius: 0.3,
                height: 0.85,
                step_height: 0.45,
                ..NpcMotor::default()
            },
            Species::Bird => NpcMotor {
                walk_speed: 0.4,
                run_speed: 1.0,
                sprint_speed: 11.0,
                acceleration: 14.0,
                turn_rate: 10.0,
                radius: 0.1,
                height: 0.2,
                step_height: 0.1,
                ..NpcMotor::default()
            },
            Species::Boar => NpcMotor {
                walk_speed: 1.1,
                run_speed: 5.5,
                sprint_speed: 9.5,
                acceleration: 14.0,
                turn_rate: 6.0,
                radius: 0.35,
                height: 0.95,
                step_height: 0.4,
                ..NpcMotor::default()
            },
            Species::Sheep => NpcMotor {
                walk_speed: 0.9,
                run_speed: 3.8,
                sprint_speed: 6.5,
                acceleration: 12.0,
                turn_rate: 6.0,
                radius: 0.35,
                height: 1.0,
                step_height: 0.35,
                ..NpcMotor::default()
            },
            Species::Dog => NpcMotor {
                walk_speed: 1.4,
                run_speed: 6.5,
                sprint_speed: 9.5,
                acceleration: 18.0,
                turn_rate: 9.0,
                radius: 0.28,
                height: 0.7,
                step_height: 0.4,
                ..NpcMotor::default()
            },
            // Slow about its den, but a charging bear runs near 50 km/h.
            Species::Bear => NpcMotor {
                walk_speed: 1.2,
                run_speed: 7.0,
                sprint_speed: 13.0,
                acceleration: 10.0,
                turn_rate: 4.0,
                radius: 0.6,
                height: 1.1,
                step_height: 0.5,
                ..NpcMotor::default()
            },
            Species::Horse => NpcMotor {
                walk_speed: 1.4,
                run_speed: 5.0,
                sprint_speed: 13.0,
                acceleration: 10.0,
                turn_rate: 4.0,
                radius: 0.5,
                height: 1.6,
                step_height: 0.5,
                ..NpcMotor::default()
            },
            Species::Fox => NpcMotor {
                walk_speed: 1.1,
                run_speed: 5.5,
                sprint_speed: 13.0,
                acceleration: 22.0,
                turn_rate: 10.0,
                radius: 0.18,
                height: 0.4,
                step_height: 0.3,
                ..NpcMotor::default()
            },
            // It gallops from about 0.75 m/s.
            Species::Rat => NpcMotor {
                walk_speed: 0.3,
                run_speed: 1.2,
                sprint_speed: 2.6,
                acceleration: 20.0,
                turn_rate: 12.0,
                radius: 0.05,
                height: 0.09,
                step_height: 0.08,
                ..NpcMotor::default()
            },
        }
    }

    pub fn footfall(self) -> Footfall {
        match self {
            Species::Deer => Footfall {
                kind: FootKind::Hoof,
                mass_kg: 70.0,
                size: [0.06, 0.08],
                stride: 0.9,
            },
            Species::Rabbit => Footfall {
                kind: FootKind::Paw,
                mass_kg: 2.0,
                size: [0.03, 0.05],
                stride: 0.3,
            },
            Species::Wolf => Footfall {
                kind: FootKind::Paw,
                mass_kg: 40.0,
                size: [0.08, 0.1],
                stride: 0.8,
            },
            Species::Bird => Footfall {
                kind: FootKind::None,
                mass_kg: 0.1,
                size: [0.02, 0.03],
                stride: 0.1,
            },
            Species::Boar => Footfall {
                kind: FootKind::Hoof,
                mass_kg: 80.0,
                size: [0.05, 0.06],
                stride: 0.6,
            },
            Species::Sheep => Footfall {
                kind: FootKind::Hoof,
                mass_kg: 60.0,
                size: [0.04, 0.05],
                stride: 0.55,
            },
            Species::Dog => Footfall {
                kind: FootKind::Paw,
                mass_kg: 30.0,
                size: [0.07, 0.08],
                stride: 0.7,
            },
            Species::Bear => Footfall {
                kind: FootKind::Paw,
                mass_kg: 250.0,
                size: [0.15, 0.25],
                stride: 1.1,
            },
            Species::Horse => Footfall {
                kind: FootKind::Hoof,
                mass_kg: 500.0,
                size: [0.12, 0.14],
                stride: 1.5,
            },
            Species::Fox => Footfall {
                kind: FootKind::Paw,
                mass_kg: 6.0,
                size: [0.045, 0.055],
                stride: 0.45,
            },
            Species::Rat => Footfall {
                kind: FootKind::Paw,
                mass_kg: 0.45,
                size: [0.012, 0.018],
                stride: 0.09,
            },
        }
    }

    fn body_height(self) -> f32 {
        match self {
            Species::Deer => 1.3,
            Species::Rabbit => 0.3,
            Species::Wolf => 0.8,
            Species::Bird => 0.2,
            Species::Boar => 0.85,
            Species::Sheep => 0.85,
            Species::Dog => 0.65,
            Species::Bear => 1.05,
            Species::Horse => 1.55,
            Species::Fox => 0.38,
            Species::Rat => 0.08,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Traits {
    /// Meters it notices things in daylight.
    sight: f32,
    hearing: f32,
    /// Meters it smells things upwind (0 = no).
    smell: f32,
    /// Distance at which a walking human makes it bolt, meters.
    flight: f32,
    health: f32,
    stamina_drain: f32,
    stamina_regen: f32,
    bite: f32,
}

/// An animal. Spawn it with a `Transform` and optionally a [`Herd`]; species, body, footsteps,
/// faction and health are filled in from the species when the animal appears.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[require(
    NpcMotor,
    MoveIntent,
    LocomotionState,
    AnimationParams,
    MoverState,
    NavAgent,
    NpcClock,
    NpcVitals,
    Footfall,
    BodyHeight,
    Faction,
    AnimalMind,
    crate::minds::Spellbound
)]
pub struct Animal {
    pub species: Species,
    /// Center of its range; `None` = where it was spawned.
    pub home: Option<DVec3>,
    /// How far from home it roams, meters.
    pub range: f32,
    /// Multiplies its flight distance: 0.5 tame .. 2 very skittish.
    pub skittishness: f32,
    /// Males carry antlers (deer) or tusks (boars).
    pub male: bool,
    /// Young (boars: a striped piglet that keeps with its mother's sounder).
    pub young: bool,
    /// Its size against the species' typical adult (a chamois is a deer at 0.62, a moor pony
    /// a horse at 0.78): body, footsteps, the body asked for and the stand-in.
    pub scale: f32,
    /// A big bird that rides the thermals (an eagle, a vulture): it takes off on its own
    /// after a while sat, circles high and wide over its home, and comes down again.
    pub soars: bool,
    /// The animation module's body kind to ask for instead of the species' own: a bird's
    /// `gull`, `heron`, `raven`, `rook`, `mallard`, `eagle`, `vulture`, `grouse` (`None`: the
    /// species' body, or the starling stand-in for a bird).
    pub breed: Option<String>,
    /// A model for its body, an asset path under the fetched assets (a creature from a 3D
    /// model generator, rigged or not): the animation module fits it to the body kind's own
    /// rig (`BodyRequest::with_model`).
    pub model: Option<String>,
}

impl Default for Animal {
    fn default() -> Self {
        Self::new(Species::Deer)
    }
}

impl Animal {
    pub fn new(species: Species) -> Self {
        Self {
            species,
            home: None,
            range: match species {
                Species::Deer => 30.0,
                Species::Rabbit => 12.0,
                Species::Wolf => 60.0,
                Species::Bird => 15.0,
                Species::Boar => 40.0,
                Species::Sheep => 15.0,
                Species::Dog => 25.0,
                Species::Bear => 50.0,
                Species::Horse => 25.0,
                Species::Fox => 40.0,
                Species::Rat => 8.0,
            },
            skittishness: 1.0,
            male: false,
            young: false,
            scale: 1.0,
            soars: false,
            breed: None,
            model: None,
        }
    }
}

/// Animals with the same herd id graze, move and flee together (a deer herd, a wolf pack, a
/// flock of birds).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Herd(pub u32);

/// A wolf's part in its pack's hunt, by its place among the living pack: the first tests the
/// herd and drives the quarry, the next two flank it, a fourth lies in wait ahead of it, and
/// any more drive it with the first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum PackRole {
    /// Not hunting with a pack (or not a wolf).
    #[default]
    None,
    /// Rushes the herd, singles out the weakest (wounded, young or straggling) and drives it.
    Tester,
    /// Swings wide on the quarry's left (right) to cut its escape line.
    FlankLeft,
    FlankRight,
    /// Waits ahead along the quarry's likely route, then springs.
    Ambusher,
    /// Drives the quarry from behind with the tester.
    Chaser,
}

impl PackRole {
    /// The role of the `slot`th of `n` living wolves in a pack.
    pub fn of(slot: usize, n: usize) -> Self {
        match (slot, n) {
            (_, 0) => PackRole::None,
            (0, _) => PackRole::Tester,
            (1, _) => PackRole::FlankLeft,
            (2, _) => PackRole::FlankRight,
            (3, _) => PackRole::Ambusher,
            _ => PackRole::Chaser,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            PackRole::None => "none",
            PackRole::Tester => "tester",
            PackRole::FlankLeft => "flank-left",
            PackRole::FlankRight => "flank-right",
            PackRole::Ambusher => "ambusher",
            PackRole::Chaser => "chaser",
        }
    }

    /// +1 for the left flank, -1 for the right, 0 otherwise.
    pub fn side(self) -> f32 {
        match self {
            PackRole::FlankLeft => 1.0,
            PackRole::FlankRight => -1.0,
            _ => 0.0,
        }
    }
}

/// How far ahead of the quarry (along the pack's line) a flanker takes its post (m): about
/// level with it, out wide. Posted well ahead, it lies where a quarry breaking off the line
/// to that side runs, and the quarry slips round the outside of it, leaving it on the far
/// side.
const FLANK_POST: f32 = 2.0;

/// A gunshot carries this far (m, times the animal's hearing): a bullet leaving the muzzle (a
/// `ProjectileTrace` faster than sound). Within it, birds burst up, and the rest look up
/// toward it and then move off from it; closer than [`GUNSHOT_BOLT`], they bolt.
pub const GUNSHOT_REACH: f32 = 90.0;
/// A gunshot this close (m) sends deer, boar, rabbits and wolves running at once.
pub const GUNSHOT_BOLT: f32 = 30.0;
/// Bullets faster than this (m/s) crack: slower projectiles (arrows, bolts) are not heard.
const GUNSHOT_SPEED: f32 = 250.0;
/// A deer that bolts from a threat this close (m) rears as it goes (`animal_body.rs`).
const REAR_WITHIN: f64 = 8.0;

/// An explosion (a `WorldImpulse` with energy or heat, or a strong one) is heard this far
/// (m, times the animal's hearing), and everything that hears it bolts.
pub const BLAST_REACH: f32 = 160.0;
/// How far an animal moves off from a gunshot it looked up at (m), and for how long after the
/// shot it keeps moving off (s).
const WARY_DIST: f64 = 35.0;
const WARY_SECS: f64 = 20.0;

/// Where the day is, for the animals that keep hours (deer and boar): they move out at dawn and
/// dusk (up from their beds, down to water to drink, then grazing), graze through the morning
/// and afternoon, and bed down at midday and in the dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DayPart {
    /// Dark: bedded down.
    Night,
    /// First light until the sun is up: moving out.
    Dawn,
    Morning,
    /// The middle of the day (`MIDDAY_H`): bedded down, chewing the cud.
    Midday,
    Afternoon,
    /// Sundown until dark: moving out.
    Dusk,
}

/// How close to the middle of its herd a deer or boar lies up (m).
pub const BED_SPREAD: f64 = 3.0;
/// The hours the herds lie up through the middle of the day.
pub const MIDDAY_H: (f32, f32) = (11.0, 15.0);
/// The sun's height (the y of its direction) under which it is dark (night), and over which it
/// is up (dawn and dusk are between).
pub const DARK_SUN: f32 = -0.1;
pub const RISEN_SUN: f32 = 0.2;

/// Where the day is at `hour` (0..24) with the sun at height `sun_y` (the y of the direction
/// toward it): both as `WeatherState` has them, the day/night cycle writing the two together.
pub fn day_part(hour: f32, sun_y: f32) -> DayPart {
    let morning = hour.rem_euclid(24.0) < 12.5;
    if sun_y < DARK_SUN {
        DayPart::Night
    } else if sun_y < RISEN_SUN {
        if morning {
            DayPart::Dawn
        } else {
            DayPart::Dusk
        }
    } else if (MIDDAY_H.0..MIDDAY_H.1).contains(&hour) {
        DayPart::Midday
    } else if morning {
        DayPart::Morning
    } else {
        DayPart::Afternoon
    }
}

impl DayPart {
    pub fn name(self) -> &'static str {
        match self {
            DayPart::Night => "night",
            DayPart::Dawn => "dawn",
            DayPart::Morning => "morning",
            DayPart::Midday => "midday",
            DayPart::Afternoon => "afternoon",
            DayPart::Dusk => "dusk",
        }
    }

    /// Bedded down (deer and boar).
    pub fn bed_time(self) -> bool {
        matches!(self, DayPart::Night | DayPart::Midday)
    }
}

/// Deer and boar keep the day's hours ([`DayPart`]); rabbits bed down in the dark, wolves
/// hunt through it (and a fox is out at dawn, dusk and night: see [`fox_out`]).
fn keeps_hours(species: Species) -> bool {
    matches!(species, Species::Deer | Species::Boar | Species::Fox)
}

/// Between a fox's leaps on voles while it hunts the meadow (s, its own clock).
pub const FOX_POUNCE_S: (f64, f64) = (50.0, 150.0);

/// A fox's mousing leap (the animation module's `pounce`): it leaves the ground this long
/// after the trigger, lands at the second, a metre on at full size.
pub const POUNCE_LEAP_S: f64 = 1.32;
pub const POUNCE_LAND_S: f64 = 1.88;
pub const POUNCE_REACH_M: f64 = 1.0;

/// Between a rat's face washes while it sits (s, its own clock).
pub const RAT_GROOM_S: (f64, f64) = (15.0, 50.0);

/// A fox is about at dawn, dusk and through the night, and lies up by day.
pub fn fox_out(part: DayPart) -> bool {
    matches!(part, DayPart::Night | DayPart::Dawn | DayPart::Dusk)
}

/// How far ahead of an animal's middle its muzzle reaches with its head down (m): it stands
/// this far back from the water's edge to drink.
fn drink_reach(species: Species, young: bool) -> f64 {
    let full = match species {
        Species::Deer => 1.05,
        Species::Boar => 0.8,
        Species::Wolf => 0.85,
        Species::Rabbit => 0.15,
        Species::Bird => 0.05,
        Species::Sheep => 0.7,
        Species::Dog => 0.6,
        Species::Bear => 1.0,
        Species::Horse => 1.2,
        Species::Fox => 0.3,
        Species::Rat => 0.06,
    };
    if young { full * 0.6 } else { full }
}

/// An ambusher springs when the quarry comes this close (m); a deer fleeing the pack doesn't
/// see it lying low in wait until then.
pub const AMBUSH_RANGE: f32 = 12.0;

/// A pack gives up a chase this long (s, on its own clock) after its first wolf set off, and
/// rests this long before it hunts again.
pub const PACK_CHASE_SECS: f64 = 20.0;
pub const PACK_REST_SECS: f64 = 25.0;
/// The tester picks over the fleeing herd for the weakest this long into its rush (s).
pub const TEST_SECS: f64 = 4.0;
/// Past its test, a pack breaks off from a fit quarry (unhurt, grown) that is this far (m)
/// ahead of its nearest wolf and still pulling away (by `ESCAPE_GAIN` m over `ESCAPE_SECS`),
/// rather than run on to `PACK_CHASE_SECS` after one it can't catch.
pub const ESCAPE_GAP: f32 = 18.0;
pub const ESCAPE_GAIN: f32 = 1.5;
pub const ESCAPE_SECS: f64 = 2.0;
/// A wolf scents deer this far off (m), and stalks a herd it scents until it is past this.
pub const SCENT_REACH: f64 = 110.0;
/// A deer chased by a wolf this close (m) cuts from side to side.
pub const ZIGZAG_RANGE: f32 = 6.0;
/// An alert herd on Hard bunches up until each is this close to its nearest neighbour (m).
pub const HERD_CLOSE: f32 = 1.9;
/// Extreme boars charge a threat this close to one of their young (m), from as far off as
/// [`GUARD_REACH`].
pub const GUARD_RANGE: f32 = 10.0;
pub const GUARD_REACH: f32 = 30.0;
/// Extreme wolves ring a quarry at bay at this distance (m).
pub const RING_SAFE: f32 = 4.5;

/// The cover a species runs for on Hard: rabbits tall grass, deer woods (or tall leaves).
fn refuge_kind(species: Species) -> Option<CoverKind> {
    match species {
        Species::Rabbit => Some(CoverKind {
            height: 0.25,
            woods: false,
            reach: 25.0,
        }),
        Species::Deer => Some(CoverKind {
            height: 1.1,
            woods: true,
            reach: 45.0,
        }),
        _ => None,
    }
}
/// A deer that raises the alarm stots this long (s) as it sets off.
pub const STOT_SECS: f32 = 0.8;

/// Left of a horizontal heading.
fn left_of(h: Vec3) -> Vec3 {
    Vec3::new(h.z, 0.0, -h.x)
}

fn flat(d: DVec3) -> Vec3 {
    Vec3::new(d.x as f32, 0.0, d.z as f32)
}

fn flat_v(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}

/// What an animal is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum AnimalState {
    /// Head down, eating, a step now and then.
    #[default]
    Graze,
    /// Walking to a new spot near the herd.
    Wander,
    /// At the water's edge, head down.
    Drink,
    /// Lying down (night, tired, full).
    Rest,
    /// Head up, watching something.
    Alert,
    /// Running away.
    Flee,
    /// Wolves: creeping toward prey and spreading out around it.
    Stalk,
    /// Wolves: running prey down.
    Chase,
    /// Boars: charging a threat to slash it with the tusks.
    Charge,
    /// Wolves: eating a kill.
    Feed,
    /// Killed (lies there until it respawns).
    Dead,
    /// Birds: on the ground.
    Perched,
    /// Birds: in the air.
    Flying,
    /// Rabbits on Hard: pressed flat in its cover, keeping still until the threat is almost on
    /// it ([`instinct`]).
    Hide,
}

impl AnimalState {
    pub fn name(self) -> &'static str {
        match self {
            AnimalState::Graze => "graze",
            AnimalState::Wander => "wander",
            AnimalState::Drink => "drink",
            AnimalState::Rest => "rest",
            AnimalState::Alert => "alert",
            AnimalState::Flee => "flee",
            AnimalState::Stalk => "stalk",
            AnimalState::Chase => "chase",
            AnimalState::Charge => "charge",
            AnimalState::Feed => "feed",
            AnimalState::Dead => "dead",
            AnimalState::Perched => "perched",
            AnimalState::Flying => "flying",
            AnimalState::Hide => "hide",
        }
    }
}

/// Two rutting stags' contest, as each keeps it: the rival; whether this one leads it (the
/// challenger, whose stage the other follows); the stage and when it began (animal clock); the
/// end of the stage; the line they walk (its middle and way) and which leg of it; the loser.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Contest {
    rival: Entity,
    lead: bool,
    stage: crate::social::Stage,
    since: f64,
    began: f64,
    until: f64,
    mid: DVec3,
    axis: Vec3,
    leg: u32,
    loser: Option<Entity>,
}

/// A horse's grooming bout: with whom, whether it went to the other (and ends the bout), until
/// when (animal clock), and which way it faced when it began.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Groom {
    with: Entity,
    lead: bool,
    until: f64,
    face: Vec3,
}

/// A boar's night at the wallow: where it lies in the mud, the stage, until when (animal
/// clock), and the tree it rubs on after (where it stands to it, which way along the bark).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Wallow {
    at: DVec3,
    stage: WallowStage,
    until: f64,
    tree: Option<(DVec3, Vec3)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WallowStage {
    Going,
    In,
    ToTree,
    Rub,
}

/// An animal's mind. Read it to see what an animal is doing and why (`npc.inspect`).
#[derive(Component, Debug, Clone, Default)]
pub struct AnimalMind {
    pub state: AnimalState,
    /// A fox: when it next leaps on a vole it has heard under the grass (animal clock; 0 not
    /// listening yet).
    pub pounce_at: f64,
    /// A fox: when its last leap began (animal clock; 0 none).
    pub pounced: f64,
    /// Animal clock time the state started.
    pub since: f64,
    /// What it is watching or running from, and when it last sensed it (animal clock).
    pub threat: Option<Entity>,
    pub threat_seen: f64,
    pub threat_pos: Option<DVec3>,
    /// How dangerous the threat is: ≥ 1 means inside its flight distance.
    pub danger: f32,
    /// Wolves: the animal the pack is hunting.
    pub prey: Option<Entity>,
    /// 0..1 needs.
    pub hunger: f32,
    pub thirst: f32,
    pub fatigue: f32,
    /// 0..1: sprinting drains it; below 0.15 it can only run.
    pub stamina: f32,
    pub home: Option<DVec3>,
    pub destination: Option<DVec3>,
    /// Direction it last fled in (herd mates align with it).
    pub flee_dir: Vec3,
    /// Keep fleeing at least until (animal clock).
    pub flee_until: f64,
    /// A herd mate panicked: join the flight at this time.
    pub contagion_at: Option<f64>,
    pub next_think: f64,
    pub wait_until: f64,
    /// Last time it sensed real danger.
    pub last_danger: f64,
    /// When it last heeded another kind's alarm (a heron's croak, deer crashing off): wary a
    /// while after, it lets nothing come as close.
    pub heeded: Option<f64>,
    /// Out of rough weather or the heat: the lee or the shade its herd makes for (none found,
    /// if `None`), and when it was found (animal clock).
    pub shelter: Option<(Option<DVec3>, f64)>,
    /// Head up from eating to look round ([`crate::vigilance`]).
    pub head_up: bool,
    /// The look round it is in: head up until then, and when it began (animal clock).
    pub(crate) scan_until: f64,
    pub(crate) scan_from: f64,
    /// When it last thought about looking up (animal clock).
    pub(crate) scan_checked: f64,
    /// How shut in its view is by cover close by (0..1), and when it last looked.
    pub(crate) cover_view: Option<(f32, f64)>,
    /// A young one: its mother ([`crate::young`]).
    pub mother: Option<Entity>,
    /// A fawn: where it lies out between its mother's visits.
    pub bed: Option<DVec3>,
    /// Faster than a walk on its way (a share of a run; 0 its walk).
    pub(crate) pace: f32,
    /// What it calls out next (a lamb lost, its mother answering), and when it last called
    /// for its mother or young (animal clock).
    pub(crate) say: Option<(&'static str, f32)>,
    pub(crate) called: f64,
    /// A fawn: when its mother's visits come round (s), staggered from one to the next.
    pub(crate) visit_phase: f64,
    /// A lamb racing with the others, until when (animal clock).
    pub(crate) race: Option<f64>,
    /// A rutting stag's contest with a rival, and the hind he is turning back to the others
    /// ([`crate::social`]).
    pub(crate) contest: Option<Contest>,
    pub(crate) herding: Option<Entity>,
    /// A stag: when he next roars, when he last did, and until when, beaten, he keeps out of
    /// contests (animal clock).
    pub(crate) next_roar: f64,
    pub(crate) roared: f64,
    pub(crate) beaten: f64,
    /// A stag: who beat him last; the herd whose hinds he took from a stag he beat.
    pub(crate) beaten_by: Option<Entity>,
    pub(crate) harem: Option<u32>,
    /// A boar in the rut: till when he keeps to the sow he courts.
    pub(crate) court_until: f64,
    /// A brown bear out of its den: feeding, marking its tree, slipping away from people
    /// ([`crate::bear`]).
    pub(crate) bear: crate::bear::BearLife,
    /// A wolf's life in its pack between hunts: travelling, marking, howling, greeting
    /// ([`crate::pack`]).
    pub(crate) pack: crate::pack::PackLife,
    /// A red deer herd: the open grass it goes out to for the night, and the night it chose
    /// it ([`crate::deer`]; its cover by day is its `lair`).
    pub(crate) field: Option<(DVec3, i64)>,
    /// A red deer on its way between cover and field (the walk is its own, not a grazing
    /// step).
    pub(crate) commuting: bool,
    /// A horse: its grooming bout with its partner; a stallion, the other band's stallion he is
    /// driving his own from.
    pub(crate) groom: Option<Groom>,
    pub(crate) driving: Option<DVec3>,
    /// Which way it faces standing (facing a rival, grooming), and how hard it shoves forward
    /// (a share of its walk; antlers locked).
    pub(crate) look: Option<Vec3>,
    pub(crate) shove: f32,
    /// Its own die for how it deals with others (0..1; drawn once).
    pub(crate) seed: Option<f32>,
    /// A rabbit: down its hole until when (animal clock), and bolting for one.
    pub(crate) below: Option<f64>,
    pub(crate) bolting: bool,
    /// A fox: creeping up on what it is after; leaving a warren alone after a miss (its
    /// middle, until when).
    pub(crate) creep: bool,
    pub(crate) missed: Option<(DVec3, f64)>,
    /// A boar: where its sounder lies up by day (and the day it chose it), its night at the
    /// wallow, and the last night it wallowed ([`crate::sounder`]).
    pub(crate) lair: Option<(DVec3, i64)>,
    pub(crate) wallow: Option<Wallow>,
    pub(crate) wallowed: Option<i64>,
    /// Loudest noise heard since the last think: (where, how loud relative to distance).
    pub heard: Option<(DVec3, f32)>,
    /// A gunshot heard since the last think, too far off to bolt from: where.
    pub(crate) shot: Option<DVec3>,
    /// The last gunshot it moves off from: where, and when (animal clock).
    pub(crate) wary: Option<(DVec3, f64)>,
    /// Hurt since the last think, by something at this position.
    pub hurt_from: Option<DVec3>,
    /// When it was last hurt (animal clock), where the blow came from and who struck it, if
    /// anyone (kept after the think that reacts to it).
    pub wounded: Option<(f64, DVec3, Option<Entity>)>,
    /// Wolves: bite this animal this tick (for `bite_with`; 0: the species' bite).
    pub bite: Option<Entity>,
    pub bite_with: f32,
    pub bite_ready: f64,
    /// Searched for water: `Some(None)` = none in range.
    pub water: Option<Option<DVec3>>,
    /// Where it stands to drink, a muzzle's reach back from the water's edge, and which way
    /// it faces (toward the water).
    pub drink_at: Option<(DVec3, Vec3)>,
    /// The part of the day it last knew (deer and boar keep hours: [`DayPart`]).
    pub day: Option<DayPart>,
    /// Wolves: its part in the pack's hunt; in place for the pack's rush (an ambusher: lying
    /// in wait); when it joined the pack's chase and when it last gave one up (animal clock).
    pub role: PackRole,
    pub placed: bool,
    pub chase_from: Option<f64>,
    pub gave_up: Option<f64>,
    /// Deer: when the herd's alarm reached it (animal clock), and whether it raised it itself
    /// (snorting and flagging its tail); the nearest wolf running it down, and how far (m).
    pub alarm: Option<(f64, bool)>,
    pub pursuer: Option<(DVec3, f32)>,
    chaser: Option<Entity>,
    /// Flankers: when it came level with the quarry in this chase (animal clock).
    abreast: Option<f64>,
    /// In a chase: the pack's lead on the quarry (its nearest wolf's distance, m) when it
    /// last looked (animal clock), to tell whether a fit quarry is getting away.
    gap_mark: Option<(f64, f32)>,
    /// Deer: it raised the alarm at a predator it saw, so it stots as it sets off (not at a
    /// bang, a blow or fire: then it just runs).
    pub stots: bool,
    /// Away from everything it last saw or smelled that threatens it, weighted by danger.
    escape: Option<Vec3>,
    zig: f32,
    next_zig: f64,
    /// When it may next call ([`AnimalCall`]), and whether it was hurt since it last did.
    next_call: f64,
    yelp: bool,
    /// A wolf's or dog's bite on its way: whom, how hard, and when the jaws shut (animal
    /// clock).
    bite_due: Option<(Entity, f32, f64)>,
    /// Boars: when its flight last found no way out, when its tusks last struck, and the
    /// earliest it charges again after breaking off.
    cornered_at: Option<f64>,
    slashed_at: Option<f64>,
    rally_at: f64,
    /// The tier it plays at ([`instinct`]), from its faction's.
    pub tier: DifficultyTier,
    /// Hard: the cover it is running for, when it next looks for one (animal clock), and
    /// whether it stands in cover now.
    pub refuge: Option<DVec3>,
    next_refuge: f64,
    pub in_refuge: bool,
    /// Extreme boars: the threat to its young it is charging, and since when (animal clock).
    guard: Option<(Entity, f64)>,
    /// Boars: when it last found itself ringed by threats on all sides (animal clock).
    ringed_at: Option<f64>,
    rng: u64,
    initialized: bool,
}

impl AnimalMind {
    /// A rutting stag's contest: his rival and how far it has gone ([`crate::social`]).
    pub fn contest(&self) -> Option<(Entity, crate::social::Stage)> {
        self.contest.map(|c| (c.rival, c.stage))
    }

    /// A rutting stag: the hind he is going out round to turn back.
    pub fn herding(&self) -> Option<Entity> {
        self.herding
    }

    /// A horse: whom it is grooming with.
    pub fn grooming(&self) -> Option<Entity> {
        self.groom.map(|g| g.with)
    }

    /// A stallion: driving his band off from another band's stallion (where he is).
    pub fn driving(&self) -> Option<DVec3> {
        self.driving
    }

    /// A rabbit: down a hole ([`crate::warren`]).
    pub fn below(&self) -> bool {
        self.below.is_some()
    }

    /// A fox: creeping up on a rabbit.
    pub fn creeping(&self) -> bool {
        self.creep
    }

    /// A bear marking its tree: how far on it is.
    pub fn marking(&self) -> Option<crate::bear::MarkStage> {
        self.bear.mark.map(|m| m.0)
    }

    /// A bear: its marking tree's middle.
    pub fn marking_tree(&self) -> Option<DVec3> {
        self.bear.tree.map(|t| t.0)
    }

    /// A bear that left from someone: where it is making for.
    pub fn leaving_for(&self) -> Option<DVec3> {
        self.bear.left.map(|l| l.0)
    }

    /// A wolf scent-marking a spot: where it is with it.
    pub fn pack_mark(&self) -> Option<crate::pack::MarkAct> {
        self.pack.mark.map(|m| m.0)
    }

    /// A wolf: how many scent marks it has made.
    pub fn scent_marks(&self) -> u32 {
        self.pack.marks
    }

    /// A wolf howling in a chorus with its pack.
    pub fn in_chorus(&self) -> bool {
        self.pack.chorus.is_some()
    }

    /// A wolf cut off from its pack, howling alone as it looks for them.
    pub fn howling_alone(&self) -> bool {
        self.pack.lone
    }

    /// A wolf greeting its leader, low at its muzzle.
    pub fn greeting(&self) -> Option<Entity> {
        self.pack.greet.map(|g| g.0)
    }

    /// A pack's leader: strike up a chorus at its next think, out at night (a scripted howl).
    pub fn howl_together(&mut self) {
        self.pack.answer_at = Some(f64::NEG_INFINITY);
    }

    /// A pack's leader out at night: travelling or resting.
    pub fn pack_bout(&self) -> Option<crate::pack::Bout> {
        self.pack.bout.map(|b| b.0)
    }

    /// A red deer herd: the open grass it goes out to at dusk.
    pub fn night_field(&self) -> Option<DVec3> {
        self.field.map(|f| f.0)
    }

    /// A boar: where its sounder lies up by day (a red deer herd: its cover by day).
    pub fn lair(&self) -> Option<DVec3> {
        self.lair.map(|l| l.0)
    }

    /// A boar: lying in the mud of a wallow.
    pub fn wallowing(&self) -> bool {
        self.wallow.is_some_and(|w| w.stage == WallowStage::In)
    }

    /// A boar: rubbing the mud off on a tree after its wallow (the trunk's middle).
    pub fn rubbing(&self) -> Option<DVec3> {
        self.wallow
            .filter(|w| w.stage == WallowStage::Rub)
            .and_then(|w| w.tree)
            .map(|t| t.0)
    }

    fn random(&mut self) -> f32 {
        self.rng = hash_u64(self.rng.wrapping_add(0x9e37_79b9_7f4a_7c15));
        (self.rng >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Deer: 0..1, how hard it is stotting, the first stiff-legged bounds of a flight it
    /// raised the alarm for at a predator it saw (not at a noise or fire, not when wounded,
    /// and not with a wolf already close).
    pub fn stot(&self, now: f64) -> f32 {
        let Some((at, true)) = self.alarm else {
            return 0.0;
        };
        let t = (now - at) as f32;
        let hurt = self.wounded.is_some_and(|(w, _, _)| now - w < 5.0);
        let close = self.pursuer.is_some_and(|p| p.1 < 12.0);
        if !self.stots
            || self.state != AnimalState::Flee
            || hurt
            || close
            || !(0.0..STOT_SECS).contains(&t)
        {
            return 0.0;
        }
        let x = ((t - 0.55) / (STOT_SECS - 0.55)).clamp(0.0, 1.0);
        1.0 - x * x * (3.0 - 2.0 * x)
    }

    pub(crate) fn set(&mut self, state: AnimalState, now: f64) {
        if self.state != state {
            self.state = state;
            self.since = now;
            self.destination = None;
        }
    }
}

/// Flight state of a bird (birds move themselves; the fallback mover leaves them alone).
#[derive(Component, Debug, Clone, Copy, PartialEq, Default)]
pub struct BirdFlight {
    pub velocity: Vec3,
    /// Wing beat phase, radians.
    pub flap: f32,
    pub landing: Option<DVec3>,
    pub airborne_since: f64,
    pub hop_at: f64,
    /// Sitting on the water ([`crate::birds::Ways::swimmer`]).
    pub afloat: bool,
    /// Striking at a fish, or upended feeding, until then.
    pub strike_until: f64,
    /// Flushed, it is off to settle here ([`crate::birds::Ways::flies_off`]).
    pub bound: Option<DVec3>,
    /// That flight is to or from its roost: higher, and in its flock's formation.
    pub commute: bool,
    /// Wheeling over the roost until the light goes (starlings).
    pub wheel: bool,
    /// The carrion it is down to (or circling), since when it has fed at it (0: not yet),
    /// and the home it had before.
    pub carcass: Option<Entity>,
    pub fed_from: f64,
    pub home_before: Option<DVec3>,
    /// Guts thrown down at a landing it is down to, or circling ([`crate::catch`]): it feeds
    /// there as at carrion, and lets the people at the board come within
    /// [`crate::birds::SCRAP_ROOM_M`].
    pub scrap: Option<DVec3>,
    /// What it is mobbing, since when.
    pub mob: Option<(Entity, f64)>,
    /// When it next looks about for carrion or something to mob, and next calls mobbing.
    pub scan_at: f64,
    pub call_at: f64,
}

/// Wildlife tuning.
#[derive(Resource, Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct WildlifeSettings {
    pub enabled: bool,
    /// Killed animals come back after this many seconds (0 = never).
    pub respawn_secs: f32,
    /// Seconds from drinking to thirsty again.
    pub thirst_secs: f32,
    /// Seconds from a meal to a wolf pack hunting again.
    pub hunger_secs: f32,
    /// Multiplies every animal's flight distance.
    pub skittishness: f32,
    /// Wolves howl at night (a loud noise other animals hear).
    pub howl: bool,
}

impl Default for WildlifeSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            respawn_secs: 40.0,
            thirst_secs: 150.0,
            hunger_secs: 90.0,
            skittishness: 1.0,
            howl: true,
        }
    }
}

// ------------------------------------------------------------------------------------------
// Setup and senses
// ------------------------------------------------------------------------------------------

type InitItem<'a> = (
    Entity,
    &'a Animal,
    &'a Transform,
    &'a mut AnimalMind,
    &'a mut NpcMotor,
    &'a mut Footfall,
    &'a mut BodyHeight,
    &'a mut Faction,
    &'a mut NpcVitals,
);

/// Fill in species defaults for new animals (components left at their generic defaults).
pub(crate) fn init_animals(
    mut commands: Commands,
    mut q: Query<InitItem, Added<Animal>>,
    seeds: Query<&crate::seed::Seed>,
) {
    for (e, animal, t, mut mind, mut motor, mut foot, mut body, mut faction, mut vitals) in &mut q {
        if mind.initialized {
            continue;
        }
        let s = animal.species;
        // The young are smaller, lighter and frailer; boars are bigger than sows.
        let (size, mass, health) = match (animal.young, s == Species::Boar && animal.male) {
            (true, _) => (0.5, 0.15, 0.25),
            (false, true) => (1.1, 1.4, 1.3),
            _ => (1.0, 1.0, 1.0),
        };
        let k = animal.scale.clamp(0.1, 10.0);
        let (size, mass, health) = (size * k, mass * k * k * k, health * k.min(1.0));
        if *motor == NpcMotor::default() {
            *motor = s.motor();
            motor.radius *= size;
            motor.height *= size;
            motor.step_height *= size;
            if animal.young {
                motor.run_speed *= 0.7;
                motor.sprint_speed *= 0.45;
            }
        }
        if *foot == Footfall::default() {
            *foot = s.footfall();
            foot.mass_kg *= mass;
            foot.size = foot.size.map(|v| v * size);
            foot.stride *= size;
        }
        if *body == BodyHeight::default() {
            *body = BodyHeight(s.body_height() * size);
        }
        if *faction == Faction::default() {
            *faction = s.faction();
        }
        if *vitals == NpcVitals::default() {
            vitals.max_health = s.traits().health * health;
            vitals.health = vitals.max_health;
        }
        mind.initialized = true;
        mind.rng = hash_u64(crate::seed::seed_of(&seeds, e) ^ 0x00A4_1AA1);
        mind.home = Some(animal.home.unwrap_or(t.translation));
        mind.stamina = 1.0;
        // Packs start fed and get hungry over `hunger_secs`.
        mind.hunger = 0.15 * mind.random();
        mind.thirst = mind.random() * 0.6;
        mind.fatigue = mind.random() * 0.4;
        mind.next_think = mind.random() as f64 * 0.3;
        if s == Species::Bird {
            mind.state = AnimalState::Perched;
            commands
                .entity(e)
                .insert((SelfPropelled, BirdFlight::default()));
        }
    }
}

type SenseItem<'a> = (
    Entity,
    &'a Animal,
    Option<&'a Herd>,
    &'a Transform,
    &'a NpcClock,
    &'a mut AnimalMind,
    &'a mut NpcVitals,
);

/// What animals heard this tick, kept from tick to tick so hearing allocates nothing.
#[derive(Default)]
pub(crate) struct Heard {
    noises: Vec<NoiseEvent>,
    /// Gunshots: the muzzle, and who fired.
    shots: Vec<(DVec3, Option<Entity>)>,
    /// Explosions: where.
    blasts: Vec<DVec3>,
}

/// Keeps the loudest noise an animal heard since it last thought.
fn louder(mind: &mut AnimalMind, at: DVec3, level: f32) {
    if mind.heard.is_none_or(|(_, l)| level > l) {
        mind.heard = Some((at, level));
    }
}

/// Noises, gunshots, explosions and damage that reach animals.
#[allow(clippy::too_many_arguments)]
pub(crate) fn animal_senses(
    mut noises: MessageReader<NoiseEvent>,
    mut traces: MessageReader<ProjectileTrace>,
    mut impulses: MessageReader<WorldImpulse>,
    mut hurts: MessageReader<DamageEvent>,
    mut flinches: MessageWriter<AnimationTrigger>,
    mut died: MessageWriter<Died>,
    positions: Query<&Transform>,
    packs: Query<&Herd>,
    mut q: Query<SenseItem, Without<crate::rest::Resting>>,
    mut heard: Local<Heard>,
) {
    let heard = &mut *heard;
    heard.noises.clear();
    heard.noises.extend(noises.read().copied());
    heard.shots.clear();
    heard.shots.extend(
        traces
            .read()
            .filter(|t| t.speed > GUNSHOT_SPEED)
            .map(|t| (t.from, t.shooter)),
    );
    heard.blasts.clear();
    heard.blasts.extend(
        impulses
            .read()
            .filter(|i| i.energy_j > 0.0 || i.heat_c > 300.0 || i.strength >= 15.0)
            .map(|i| i.center),
    );
    let any = !(heard.noises.is_empty() && heard.shots.is_empty() && heard.blasts.is_empty());
    if any {
        for (e, animal, herd, t, _, mut mind, _) in &mut q {
            let species = animal.species;
            let hearing = species.traits().hearing;
            let pos = t.translation;
            // Explosions: everything that hears one bolts.
            for &at in &heard.blasts {
                if (at.distance(pos) as f32) < BLAST_REACH * hearing {
                    louder(&mut mind, at, 3.0);
                }
            }
            // Gunshots: close, it bolts (a bird always bursts up); further off, it looks up
            // and then moves off.
            for &(at, _) in &heard.shots {
                let d = at.distance(pos) as f32;
                if d >= GUNSHOT_REACH * hearing {
                    continue;
                }
                if d < GUNSHOT_BOLT || species == Species::Bird {
                    louder(&mut mind, at, 2.0);
                } else if mind.shot.is_none_or(|s| s.distance(pos) > at.distance(pos)) {
                    mind.shot = Some(at);
                }
            }
            for n in heard.noises.iter() {
                // Not its own noise, nor its herd's (a mate's snort or its pack's howl: the
                // herd has its own ways of passing an alarm on), nor the bang of a shot it
                // heard as a gunshot.
                if n.source == Some(e)
                    || herd.is_some_and(|h| n.source.and_then(|s| packs.get(s).ok()) == Some(h))
                    || heard
                        .shots
                        .iter()
                        .any(|&(at, by)| by == n.source && at.distance(n.position) < 3.0)
                {
                    continue;
                }
                let d = n.position.distance(t.translation) as f32;
                let reach = n.radius * hearing;
                if d >= reach {
                    continue;
                }
                // Loudness here: 1 at the source .. 0 at the edge, plus how big the noise is.
                let level = (1.0 - d / reach) * (n.radius / 30.0).min(3.0);
                louder(&mut mind, n.position, level);
            }
        }
    }
    for h in hurts.read() {
        let Ok((_, _, _, t, clock, mut mind, mut vitals)) = q.get_mut(h.target) else {
            continue;
        };
        if vitals.downed || h.amount <= 0.0 {
            continue;
        }
        vitals.health -= h.amount;
        if h.kind != DamageKind::Bleed && vitals.health > 0.0 {
            flinches.write(AnimationTrigger {
                entity: h.target,
                name: "flinch".into(),
            });
        }
        // A bleeding wound lowers health only: the animal already knows it was hurt.
        if h.kind == DamageKind::Bleed {
            if vitals.health <= 0.0 {
                vitals.health = 0.0;
                vitals.downed = true;
                mind.set(AnimalState::Dead, clock.now);
                died.write(death(h, t.translation));
            }
            continue;
        }
        let from = h
            .source
            .and_then(|s| positions.get(s).ok())
            .map(|p| p.translation)
            .unwrap_or(h.point);
        let from = if from.distance(t.translation) < 0.1 {
            t.translation + DVec3::new(0.0, 0.0, 1.0)
        } else {
            from
        };
        mind.hurt_from = Some(from);
        mind.wounded = Some((clock.now, from, h.source));
        // A blow is felt at once: it reacts this tick.
        mind.next_think = mind.next_think.min(clock.now);
        if vitals.health <= 0.0 {
            vitals.health = 0.0;
            vitals.downed = true;
            let now = clock.now;
            mind.set(AnimalState::Dead, now);
            died.write(death(h, t.translation));
        }
    }
}

/// The [`Died`] for a killing blow: who struck it, how, where (the blow's point, or the body
/// when the blow has none).
pub(crate) fn death(h: &DamageEvent, body: DVec3) -> Died {
    Died {
        entity: h.target,
        killer: h.source,
        cause: h.kind,
        point: if h.point == DVec3::ZERO {
            body
        } else {
            h.point
        },
    }
}

// ------------------------------------------------------------------------------------------
// Thinking and moving
// ------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
struct Snap {
    species: Species,
    young: bool,
    male: bool,
    pos: DVec3,
    vel: Vec3,
    state: AnimalState,
    /// Seconds in its state (each animal runs on its own clock, so times are kept as ages).
    age: f64,
    flee_dir: Vec3,
    prey: Option<Entity>,
    dead: bool,
    /// Sensed danger itself in the last second (not just caught it from the herd).
    sensed: bool,
    threat_pos: Option<DVec3>,
    herd: Option<u32>,
    /// 0..1: how badly hurt it is.
    hurt: f32,
    /// 0..1: how far it has strayed from its herd.
    straggle: f32,
    /// Wolves: in place for the rush, seconds since it joined the pack's chase and since it
    /// last gave one up.
    placed: bool,
    chasing: Option<f64>,
    gave_up: Option<f64>,
    /// The fold it is kept in.
    fold: Option<Entity>,
    /// A bird that calls its alarm as it goes up (heard further off than seen).
    calls: bool,
    /// The lee or shade it makes for.
    shelter: Option<DVec3>,
    /// A soaring bird (an eagle, a vulture): mobbed by crows.
    raptor: bool,
    /// A bird: the carrion it is down to, and what it is mobbing.
    carcass: Option<Entity>,
    mob: Option<Entity>,
    /// Head up from eating to look round, and seconds since it lifted it.
    head_up: bool,
    scan_age: f64,
    /// A young one: its mother; calling for her (in the last second or so); a fawn lying
    /// out, wanting her to come to it; a lamb racing, where to.
    mother: Option<Entity>,
    calling: bool,
    wants: bool,
    race_to: Option<DVec3>,
    /// Which way it faces.
    facing: Vec3,
    /// A stag: how hard the rut is on him, his strength in a contest, his contest (and how
    /// long its stage has run), and the hind he is turning back.
    rut: f32,
    vigour: f32,
    contest: Option<(Contest, f64)>,
    herding: Option<Entity>,
    /// The herd he holds (hinds he took over; the sounder a boar joined).
    harem: Option<u32>,
    /// Beaten lately, out of contests.
    beaten: bool,
    /// Its own die for how it deals with others; a horse's grooming bout (with whom, and
    /// whether it went to the other); a stallion driving his band from another's.
    seed: f32,
    groom: Option<(Entity, bool)>,
    driving: Option<DVec3>,
    /// A rabbit: its warren's middle; down a hole; bolting; thumping its alarm (in the last
    /// second).
    warren: Option<DVec3>,
    below: bool,
    bolting: bool,
    thumped: bool,
    /// A fox creeping up on a rabbit.
    creep: bool,
    /// A boar: its sounder's bed, and the wallow it is on its way to or lying in.
    lair: Option<DVec3>,
    wallow_at: Option<DVec3>,
    /// A wolf: how long its chorus has to run (s), how long since it last howled, where it is
    /// with marking a spot, whom it is greeting, and whether it is cut off and howling alone.
    chorus: Option<f64>,
    howled: Option<f64>,
    pack_mark: Option<crate::pack::MarkAct>,
    greeting: Option<Entity>,
    lone: bool,
    /// A red deer herd's open grass for the night.
    field: Option<DVec3>,
}

/// What animals know of each other this tick, kept from tick to tick so thinking allocates
/// nothing once the lists have grown.
#[derive(Default)]
pub(crate) struct AnimalScratch {
    snaps: HashMap<Entity, Snap>,
    herds: HashMap<u32, Vec<Entity>>,
    /// Each herd's living members: the sum of their positions and how many.
    centers: HashMap<u32, (DVec3, f64)>,
    near: Vec<u32>,
    /// Obstacles near a spot it weighs as cover.
    trunks: Vec<u32>,
}

/// The world as animals need it.
#[derive(SystemParam)]
pub(crate) struct AnimalWorld<'w> {
    world: Res<'w, TacticalWorld>,
    grid: ResMut<'w, NavGrid>,
    ground: Res<'w, Ground>,
    water: Res<'w, Water>,
    /// Worn paths, which routes and grazing steps lean toward.
    wear: Option<Res<'w, GroundWear>>,
    heat: Res<'w, HeatField>,
    weather: Option<Res<'w, WeatherState>>,
    wind: Option<Res<'w, WindField>>,
    seen: Res<'w, Perceivables>,
    settings: Res<'w, WildlifeSettings>,
    /// The tier each faction plays at: what instincts animals have ([`instinct`]).
    difficulty: Res<'w, CombatDifficulty>,
    /// Tall grass and leaves to hide in, and smoke that blinds.
    obscurance: Res<'w, Obscurance>,
    /// How wooded the land is (where boar lie up by day).
    forest: Option<Res<'w, ForestCover>>,
    /// Roads and tracks (which wolves travel by night).
    roads: Option<Res<'w, crate::roads::NavRoads>>,
    /// Howls, barks, bleats and growls for audio to voice.
    calls: MessageWriter<'w, AnimalCall>,
    /// A pack closing on someone, and breaking off ([`crate::stalk`]); the town dog's doings.
    story: MessageWriter<'w, engine_world::StoryEvent>,
    /// What goes on in town, for its dog ([`crate::town_dog`]).
    town: Option<Res<'w, crate::town_dog::TownCues>>,
    /// The game's clock, which spells (a fear) are timed by.
    time: Res<'w, Time>,
}

type AnimalItem<'a> = (
    Entity,
    &'a Animal,
    Option<&'a Herd>,
    &'a mut AnimalMind,
    &'a mut MoveIntent,
    &'a mut Transform,
    &'a mut LocomotionState,
    &'a NpcClock,
    &'a NpcMotor,
    &'a mut NpcVitals,
    &'a mut NavAgent,
    Option<&'a mut BirdFlight>,
    Option<&'a mut AnimationParams>,
    (
        Option<&'a mut Raider>,
        Option<&'a mut Denned>,
        Option<&'a mut GuardDog>,
        Option<&'a Folded>,
        Option<&'a crate::habitat::Ambient>,
        Option<&'a crate::drove::Drove>,
        Option<&'a mut crate::drove::Droven>,
        Option<&'a mut crate::birds::Roost>,
        Option<&'a mut Stalker>,
        Option<&'a mut crate::town_dog::TownDog>,
    ),
);

#[allow(clippy::too_many_arguments)]
/// Sheep keep bleating this often while they flee, seconds (more or less).
const BLEAT_FLEEING_S: f64 = 1.6;

/// A 0..1 roll for what an animal says that leaves its own random stream alone, so being
/// heard never changes what it does.
fn call_roll(mind: &AnimalMind, now: f64, salt: u64) -> f32 {
    let h = hash_u64(
        mind.rng ^ now.to_bits().rotate_left(17) ^ salt.wrapping_mul(0x9e37_79b9_7f4a_7c15),
    );
    (h >> 40) as f32 / (1u64 << 24) as f32
}

/// What an animal calls out this tick, if anything: hurt (a yelp, a squeal), what its order
/// says (a bark, a huff, a stallion's squeal), startled into flight (a deer's bark, a horse's
/// whinny), fleeing in a raid (bleats), and now and then at ease (a sheep's bleat, a boar's
/// grunt, a horse's nicker or snort, a fox's bark at dusk and in the night). One call at a time, a few
/// seconds apart at most.
fn animal_call(
    species: Species,
    was: AnimalState,
    from_order: Option<(&'static str, f32)>,
    mind: &mut AnimalMind,
    now: f64,
) -> Option<(&'static str, f32)> {
    let hurt = std::mem::take(&mut mind.yelp) && mind.state != AnimalState::Dead;
    let startled = was != AnimalState::Flee && mind.state == AnimalState::Flee;
    let call = if hurt {
        match species {
            Species::Wolf | Species::Dog => Some(("yelp", 1.0)),
            Species::Boar => Some(("squeal", 1.0)),
            Species::Bear => Some(("growl", 1.0)),
            Species::Sheep => Some(("bleat", 1.0)),
            Species::Deer => Some(("bark", 1.0)),
            // A fox's and a rabbit's scream.
            Species::Fox | Species::Rabbit => Some(("scream", 1.0)),
            _ => None,
        }
    } else if from_order.is_some() {
        from_order
    } else if let Some(said) = mind.say.take() {
        Some(said)
    } else if startled && species == Species::Deer {
        Some(("bark", 0.8))
    } else if startled && species == Species::Horse {
        Some(("whinny", 0.8))
    } else if now < mind.next_call || mind.state == AnimalState::Dead {
        None
    } else {
        let r = call_roll(mind, now, 1);
        match (species, mind.state) {
            (Species::Sheep, AnimalState::Flee) => Some(("bleat", 0.85 + 0.15 * r)),
            (Species::Sheep, _) if r < 0.3 => Some(("bleat", 0.0)),
            (Species::Boar, AnimalState::Charge) => Some(("squeal", 0.9)),
            (Species::Boar, AnimalState::Graze | AnimalState::Feed) if r < 0.4 => {
                Some(("grunt", 0.1))
            }
            // A horse at grass now and then nickers to the others or snorts the dust out.
            (Species::Horse, AnimalState::Graze) if r < 0.15 => Some(if r < 0.075 {
                ("nicker", 0.1)
            } else {
                ("snort", 0.2)
            }),
            // A fox out at dusk and in the night barks to its neighbours.
            (Species::Fox, st)
                if r < 0.1
                    && st != AnimalState::Rest
                    && matches!(mind.day, Some(DayPart::Dusk | DayPart::Night)) =>
            {
                Some(("bark", 0.3))
            }
            _ => {
                // Nothing to say: look again in a while.
                mind.next_call = now + 4.0 + 6.0 * call_roll(mind, now, 2) as f64;
                None
            }
        }
    };
    if call.is_some() {
        let gap = if species == Species::Sheep && mind.state == AnimalState::Flee {
            BLEAT_FLEEING_S * (0.7 + 0.8 * call_roll(mind, now, 3) as f64)
        } else {
            2.5 + 3.0 * call_roll(mind, now, 4) as f64
        };
        mind.next_call = now + gap;
    }
    call
}

pub(crate) fn animal_think(
    mut w: AnimalWorld,
    mut q: Query<AnimalItem, Without<crate::rest::Resting>>,
    mut noise: MessageWriter<NoiseEvent>,
    mut scratch: Local<AnimalScratch>,
    (seeds, spells): (Query<&crate::seed::Seed>, Query<&crate::minds::Spellbound>),
    mut triggers: MessageWriter<AnimationTrigger>,
    fold_q: Query<(Entity, &Fold, &Transform), Without<Animal>>,
) {
    if !w.settings.enabled {
        return;
    }
    // Snapshot everyone first, so animals can read each other while updating themselves.
    let AnimalScratch {
        snaps,
        herds,
        centers,
        near,
        trunks,
    } = &mut *scratch;
    snaps.clear();
    herds.retain(|_, list| !list.is_empty());
    herds.values_mut().for_each(Vec::clear);
    centers.clear();
    // Folds, and the packs raiding them.
    let folds: HashMap<Entity, FoldInfo> = fold_q
        .iter()
        .map(|(e, f, t)| {
            let (yaw, _, _) = t.rotation.to_euler(EulerRot::YXZ);
            (
                e,
                FoldInfo {
                    center: t.translation,
                    yaw,
                    half: f.half_extents,
                },
            )
        })
        .collect();
    let mut packs: HashMap<Entity, Vec<raid::Member>> = HashMap::default();
    for (e, _, _, _, _, _, _, _, _, vitals, _, _, _, (raider, ..)) in q.iter() {
        if let Some(r) = raider {
            packs.entry(r.fold).or_default().push(raid::Member {
                entity: e,
                phase: r.phase,
                placed_at: r.placed_at,
                hurt: (1.0 - vitals.health / vitals.max_health.max(1e-3)).clamp(0.0, 1.0),
                dead: vitals.downed,
                prey: r.prey,
                carcass: r.carcass,
            });
        }
    }
    for list in packs.values_mut() {
        list.sort_by_key(|m| m.entity);
    }
    // Packs hunting someone, by whom they hunt.
    let mut stalks: HashMap<Entity, Vec<stalk::Member>> = HashMap::default();
    for (e, _, _, _, _, t, _, clock, _, vitals, _, _, _, (.., stalker, _)) in q.iter() {
        if let Some(s) = stalker {
            stalks.entry(s.prey).or_default().push(stalk::Member {
                entity: e,
                pos: t.translation,
                phase: s.phase,
                hurt: (1.0 - vitals.health / vitals.max_health.max(1e-3)).clamp(0.0, 1.0),
                dead: vitals.downed,
                rushed_ago: s.rushed_at.map(|at| (clock.now - at).max(0.0)),
                broke_off: s.broke_off.is_some(),
            });
        }
    }
    for list in stalks.values_mut() {
        list.sort_by_key(|m| m.entity);
    }
    // What a pack has been told of this tick (by whom it hunts): closing, breaking off.
    let mut told: Vec<(Entity, bool)> = Vec::new();
    let mut drags: Vec<(Entity, DVec3, Quat)> = Vec::new();
    let doy = w.weather.as_ref().map_or(172.0, |w| w.day_of_year);
    for (e, animal, herd, mind, _, t, loco, clock, _, vitals, _, bird, _, (_, _, _, folded, ..)) in
        q.iter()
    {
        let ago = |at: Option<f64>| at.map(|at| (clock.now - at).max(0.0));
        snaps.insert(
            e,
            Snap {
                species: animal.species,
                young: animal.young,
                male: animal.male,
                pos: t.translation,
                vel: bird.map(|b| b.velocity).unwrap_or(loco.velocity),
                state: mind.state,
                age: clock.now - mind.since,
                flee_dir: mind.flee_dir,
                prey: mind.prey,
                dead: vitals.downed,
                sensed: clock.now - mind.last_danger < 1.0,
                threat_pos: mind.threat_pos,
                herd: herd.map(|h| h.0),
                hurt: (1.0 - vitals.health / vitals.max_health.max(1e-3)).clamp(0.0, 1.0),
                straggle: 0.0,
                placed: mind.placed,
                chasing: ago(mind.chase_from),
                gave_up: ago(mind.gave_up),
                fold: folded.map(|f| f.0),
                calls: animal.species == Species::Bird
                    && crate::birds::ways(animal.breed.as_deref()).alarm.is_some(),
                shelter: mind.shelter.and_then(|s| s.0),
                raptor: animal.soars,
                carcass: bird.and_then(|b| b.carcass),
                mob: bird.and_then(|b| b.mob.map(|m| m.0)),
                head_up: mind.head_up,
                scan_age: clock.now - mind.scan_from,
                mother: mind.mother,
                calling: animal.young && clock.now - mind.called < 1.2,
                wants: animal.young
                    && mind.state == AnimalState::Hide
                    && mind.bed.is_some()
                    && crate::young::contact(mind.day, clock.now, mind.visit_phase),
                race_to: mind.race.and(mind.destination),
                facing: flat_v(t.rotation * Vec3::NEG_Z).normalize_or(Vec3::NEG_Z),
                rut: crate::social::rut(
                    animal.species,
                    animal.breed.as_deref(),
                    animal.male,
                    animal.young,
                    doy,
                ),
                vigour: crate::social::vigour(mind.seed.unwrap_or(0.5), animal.scale),
                contest: mind.contest.map(|c| (c, clock.now - c.since)),
                herding: mind.herding,
                harem: mind.harem,
                beaten: clock.now < mind.beaten,
                seed: mind.seed.unwrap_or(0.5),
                groom: mind.groom.map(|g| (g.with, g.lead)),
                driving: mind.driving,
                warren: (animal.species == Species::Rabbit)
                    .then_some(animal.home)
                    .flatten(),
                below: mind.below.is_some(),
                bolting: mind.bolting,
                thumped: animal.species == Species::Rabbit
                    && mind.bolting
                    && clock.now - mind.called < 1.0,
                creep: mind.creep,
                lair: mind.lair.map(|l| l.0),
                wallow_at: mind
                    .wallow
                    .filter(|w| matches!(w.stage, WallowStage::Going | WallowStage::In))
                    .map(|w| w.at),
                chorus: mind.pack.chorus.map(|u| (u - clock.now).max(0.0)),
                howled: (mind.pack.howled > 0.0).then(|| (clock.now - mind.pack.howled).max(0.0)),
                pack_mark: mind.pack.mark.map(|m| m.0),
                greeting: mind.pack.greet.map(|g| g.0),
                lone: mind.pack.lone,
                field: mind.field.map(|f| f.0),
            },
        );
        if let Some(h) = herd {
            herds.entry(h.0).or_default().push(e);
            if !vitals.downed {
                let c = centers.entry(h.0).or_default();
                c.0 += t.translation;
                c.1 += 1.0;
            }
        }
    }
    for list in herds.values_mut() {
        list.sort();
    }
    for s in snaps.values_mut() {
        if let Some((sum, n)) = s.herd.and_then(|h| centers.get(&h))
            && *n > 1.0
        {
            let off = (s.pos - *sum / *n).length() as f32;
            s.straggle = ((off - 4.0) / 8.0).clamp(0.0, 1.0);
        }
    }
    let snaps = &*snaps;
    let herds = &*herds;
    let daylight = w.weather.as_ref().map(|w| w.daylight()).unwrap_or(1.0);
    let part = w.weather.as_ref().map_or(DayPart::Morning, |w| {
        day_part(w.time_of_day_h, w.sun_direction.y)
    });
    let mut replans = 0u32;
    for (
        e,
        animal,
        herd,
        mut mind,
        mut intent,
        mut t,
        mut loco,
        clock,
        motor,
        mut vitals,
        mut nav,
        bird,
        mut anim,
        (
            mut raider,
            mut denned,
            mut guard_dog,
            folded,
            ambient,
            drove,
            mut droven,
            mut roost,
            mut stalker,
            mut town_dog,
        ),
    ) in &mut q
    {
        let dt = clock.dt;
        if dt <= 0.0 {
            continue;
        }
        let now = clock.now;
        let pos = t.translation;
        let species = animal.species;
        let mut traits = species.traits();
        let ways = crate::birds::ways(animal.breed.as_deref());
        if species == Species::Bird {
            traits.sight = ways.sight;
            traits.flight = ways.flight;
        }
        mind.tier = crate::difficulty::tier_of(&w.difficulty, species.faction());
        let home = mind.home.unwrap_or(pos);
        let mates: &[Entity] = herd
            .and_then(|h| herds.get(&h.0))
            .map(|v| v.as_slice())
            .unwrap_or(&[]);
        *intent = MoveIntent::default();
        let was = mind.state;
        // Killed, the animation module's body falls and stays down (`animal_body.rs`).
        if let Some(a) = anim.as_mut() {
            let downed = if was == AnimalState::Dead { 1.0 } else { 0.0 };
            if a.get("downed") != downed {
                a.set("downed", downed);
            }
        }

        // ------------------------------------------------------------ asleep (a spell, a bait)
        if mind.state != AnimalState::Dead
            && spells
                .get(e)
                .is_ok_and(|s| s.asleep(w.time.elapsed_secs_f64()))
        {
            if mind.state != AnimalState::Rest {
                mind.set(AnimalState::Rest, now);
            }
            nav.clear();
            if let Some(a) = anim.as_mut() {
                for p in ["rest", "lie"] {
                    if a.get(p) != 1.0 {
                        a.set(p, 1.0);
                    }
                }
                for p in ["graze", "alert"] {
                    if a.get(p) != 0.0 {
                        a.set(p, 0.0);
                    }
                }
            }
            continue;
        }
        // ------------------------------------------------------------ dead: wait, then respawn
        if mind.state == AnimalState::Dead {
            vitals.downed = true;
            nav.clear();
            if let Some(mut b) = bird {
                // Fall to the ground.
                let floor = w.world.surface_height(pos, pos.y, 0.3, &w.ground);
                b.velocity.x *= 0.9;
                b.velocity.z *= 0.9;
                b.velocity.y -= 9.81 * dt;
                let mut p = pos + (b.velocity * dt).as_dvec3();
                if p.y <= floor {
                    p.y = floor;
                    b.velocity = Vec3::ZERO;
                }
                t.translation = p;
                loco.velocity = b.velocity;
            }
            let respawn = w.settings.respawn_secs;
            // A farm's sheep killed stays killed, and so does ambient life (its cell stays empty
            // a while: crate::habitat).
            if respawn > 0.0
                && folded.is_none()
                && ambient.is_none()
                && now - mind.since > respawn as f64
            {
                let a = mind.random() * TAU;
                let r = animal.range * (0.5 + 0.4 * mind.random());
                let mut p = home + DVec3::new((a.cos() * r) as f64, 0.0, (a.sin() * r) as f64);
                {
                    let mut ctx = w.grid.ctx(&w.world, &w.ground, &w.water);
                    if species != Species::Bird
                        && let Some(q) = ctx.nearest_walkable(p, 6.0)
                    {
                        p = q;
                    }
                }
                p.y = w.world.surface_height(p, p.y + 50.0, 60.0, &w.ground);
                t.translation = p;
                vitals.health = vitals.max_health;
                vitals.downed = false;
                mind.hunger = 0.2;
                mind.stamina = 1.0;
                mind.threat = None;
                mind.prey = None;
                mind.hurt_from = None;
                mind.wounded = None;
                mind.heard = None;
                let start = if species == Species::Bird {
                    AnimalState::Perched
                } else {
                    AnimalState::Graze
                };
                mind.set(start, now);
            }
            continue;
        }

        // ------------------------------------------------------------ needs and stamina
        let night = daylight < 0.25;
        mind.thirst = (mind.thirst + dt / w.settings.thirst_secs.max(1.0)).min(1.0);
        // The day turning: at dawn and dusk the herds move out, up from their beds (each in its
        // own time) and down to water.
        // (The rest just keep note of the time of day.)
        if !keeps_hours(species) {
            mind.day = Some(part);
        }
        if keeps_hours(species) && mind.day != Some(part) {
            let moving_out = mind.day.is_some() && matches!(part, DayPart::Dawn | DayPart::Dusk);
            mind.day = Some(part);
            if moving_out {
                mind.thirst = mind.thirst.max(0.8);
                if mind.state == AnimalState::Rest {
                    mind.wait_until = now + 1.0 + 8.0 * mind.random() as f64;
                }
            }
        }
        let hunger_rate = if night { 1.5 } else { 1.0 };
        mind.hunger = (mind.hunger + dt * hunger_rate / w.settings.hunger_secs.max(1.0)).min(1.0);
        if mind.state == AnimalState::Rest {
            mind.fatigue = (mind.fatigue - dt / 40.0).max(0.0);
        } else {
            mind.fatigue = (mind.fatigue + dt / 400.0).min(1.0);
        }
        if loco.mode == LocomotionMode::Sprint {
            mind.stamina = (mind.stamina - traits.stamina_drain * dt).max(0.0);
        } else {
            mind.stamina = (mind.stamina + traits.stamina_regen * dt).min(1.0);
        }

        // ------------------------------------------------------------ senses (a few times a second)
        if now >= mind.next_think {
            mind.next_think = now + 0.18 + mind.random() as f64 * 0.08;
            // A herd mate's alarm runs on its own time: bolt on the beat.
            if let Some(at) = mind.contagion_at {
                mind.next_think = mind.next_think.min(at.max(now));
            }
            let asleep = mind.state == AnimalState::Rest;
            let eye = pos + DVec3::Y * species.body_height() as f64;
            // Head down at grass it sees less far than looking round (though it hears
            // something running at it).
            let head_down =
                crate::vigilance::watches(species) && feeding(species, mind.state) && !mind.head_up;
            let sight = traits.sight * (0.45 + 0.55 * daylight) * if asleep { 0.5 } else { 1.0 };
            let wind = w
                .wind
                .as_ref()
                .map(|wf| wf.sample(eye))
                .unwrap_or(Vec3::ZERO);
            let range = sight.max(traits.smell).max(traits.flight * 3.0);
            let no_haze = w.obscurance.names().next().is_none();
            // Standing in cover (Hard): it lets threats closer, and a rabbit keeps still there.
            let kind = refuge_kind(species).filter(|_| Instinct::Refuge.allowed(mind.tier));
            mind.in_refuge = kind.is_some_and(|k| {
                instinct::cover_at(k, pos, &w.obscurance, &w.world, trunks)
                    >= instinct::REFUGE_COVER
            });
            w.seen.near(pos, range as f64, near);
            let mut best: Option<(Entity, DVec3, f32)> = None;
            let mut escape = Vec3::ZERO;
            // How hard it is pushed, all told, and by how many close by: hemmed in on all
            // sides, the pushes cancel.
            let (mut pushed, mut close) = (0.0f32, 0);
            for &i in near.iter() {
                let p = &w.seen.list[i as usize];
                if p.entity == e {
                    continue;
                }
                let other = snaps.get(&p.entity);
                let d = DVec2::new(p.position.x - pos.x, p.position.z - pos.z).length() as f32;
                // Wolves give a boar charging at them room (not one charging past them at
                // something else).
                let charging = other.is_some_and(|o| {
                    let to_me = Vec3::new((pos.x - o.pos.x) as f32, 0.0, (pos.z - o.pos.z) as f32)
                        .normalize_or_zero();
                    let going = Vec3::new(o.vel.x, 0.0, o.vel.z);
                    o.species == Species::Boar
                        && o.state == AnimalState::Charge
                        && d < 8.0
                        && going.length() > 1.0
                        && going.normalize().dot(to_me) > 0.5
                });
                // (Extreme: a wolf ringing that boar sidesteps its rush and stays on it.)
                let baying = Instinct::Encircle.allowed(mind.tier)
                    && mind.state == AnimalState::Chase
                    && mind.prey == Some(p.entity);
                let threat = match species {
                    Species::Wolf => {
                        (p.faction != Faction::PREY && p.faction != Faction::PREDATOR)
                            || (charging && !baying)
                    }
                    // A rabbit runs from a fox too.
                    Species::Rabbit => {
                        p.faction != Faction::PREY
                            || other.is_some_and(|o| o.species == Species::Fox)
                    }
                    _ => p.faction != Faction::PREY,
                };
                if !threat || other.is_some_and(|o| o.dead) {
                    continue;
                }
                // A scavenger keeps company with wolves and foxes (it gives them a hop's room).
                if species == Species::Bird
                    && ways.scavenges
                    && other.is_some_and(|o| o.species != Species::Bird)
                    && d > 3.0
                {
                    continue;
                }
                // A gull down to the guts at a landing is bold with the folk there.
                if species == Species::Bird
                    && other.is_none()
                    && bird.as_ref().is_some_and(|b| b.scrap.is_some())
                    && d > crate::birds::SCRAP_ROOM_M
                {
                    continue;
                }
                let mut f = match p.mode {
                    LocomotionMode::Crouch => 0.4,
                    LocomotionMode::Idle => 0.75,
                    LocomotionMode::Walk => 1.0,
                    LocomotionMode::Run => 1.35,
                    LocomotionMode::Sprint | LocomotionMode::Dash => 1.7,
                    LocomotionMode::Air => 1.3,
                    _ => 1.0,
                };
                if let Some(o) = other {
                    // Prey can tell a hunting pack from a passing one.
                    f *= match o.state {
                        AnimalState::Chase => 2.2,
                        AnimalState::Charge => 2.0,
                        AnimalState::Stalk => 0.5,
                        AnimalState::Feed | AnimalState::Rest => 0.6,
                        _ => 0.8,
                    };
                }
                // A fox stalking belly-low is hard to make out.
                if other.is_some_and(|o| o.creep) {
                    f *= crate::warren::STALKING_SEEN;
                }
                if p.attacking {
                    f *= 1.5;
                }
                // (In its cover it feels safe, and lets a threat come closer.)
                let calm = if mind.in_refuge {
                    instinct::REFUGE_CALM
                } else {
                    1.0
                };
                let flight = traits.flight
                    * animal.skittishness
                    * w.settings.skittishness
                    * f
                    * instinct::flight_scale(mind.tier)
                    * calm
                    * if asleep { 0.6 } else { 1.0 }
                    * if mind
                        .heeded
                        .is_some_and(|at| now - at < crate::birds::HEED_WARY_S)
                    {
                        crate::birds::HEED_WARY
                    } else {
                        1.0
                    };
                // Running flat out from a pack, it doesn't see a wolf lying low in wait ahead
                // until it is almost on it (though it may smell it).
                let lying_low = mind.state == AnimalState::Flee
                    && p.mode == LocomotionMode::Crouch
                    && other.is_some_and(|o| o.state == AnimalState::Stalk);
                let mut sensed = false;
                if d < 4.0 {
                    sensed = true;
                } else if d < sight
                    * f.max(0.6)
                    * if head_down && f < crate::vigilance::HEARD_RUNNING {
                        crate::vigilance::HEAD_DOWN_SIGHT
                    } else {
                        1.0
                    }
                    && !(lying_low && d > AMBUSH_RANGE)
                {
                    let target = p.position + DVec3::Y * (p.height * 0.7) as f64;
                    // Not through a wall, nor through thick smoke or grass.
                    sensed = w.world.raycast(eye, target).is_none()
                        && (no_haze || w.obscurance.transmittance(eye, target) > 0.3);
                }
                // Scent drifts downwind: smell what's upwind.
                let mut scale = 1.0;
                if !sensed && traits.smell > 0.0 && d < traits.smell && wind.length() > 0.7 {
                    let to_me = Vec3::new(
                        pos.x as f32 - p.position.x as f32,
                        0.0,
                        pos.z as f32 - p.position.z as f32,
                    )
                    .normalize_or_zero();
                    if wind.normalize().dot(to_me) > 0.7 {
                        sensed = true;
                        scale = 0.8;
                    }
                }
                if !sensed {
                    continue;
                }
                let danger = flight / d.max(0.5) * scale;
                if best.is_none_or(|b| danger > b.2) {
                    best = Some((p.entity, p.position, danger));
                }
                // Away from all of them at once, the nearest most (so a deer with a wolf on
                // either side runs on between them rather than from one into the other).
                let off = flat(pos - p.position);
                if off.length() > 0.1 {
                    let push = danger.min(3.0) * (1.0 + 6.0 / d.max(1.0));
                    escape += off.normalize() * push;
                    pushed += push;
                    close += usize::from(d < 12.0 && danger >= 0.8);
                }
            }
            // A boar ringed by threats has nowhere to run: it stands at bay.
            if species == Species::Boar && close >= 2 && escape.length() < 0.55 * pushed {
                mind.cornered_at = Some(now);
                mind.ringed_at = Some(now);
            }
            let mut danger = 0.0;
            let mut danger_at = None;
            mind.escape = None;
            if let Some((te, tp, dg)) = best {
                danger = dg;
                danger_at = Some(tp);
                mind.threat = Some(te);
                mind.threat_seen = now;
                mind.threat_pos = Some(tp);
                mind.escape = (escape.length() > 0.2).then(|| escape.normalize());
            }
            // Extreme: a wolf baying a boar that gets a tusk in it springs back out of reach
            // for a moment, and keeps on at it.
            let baying = species == Species::Wolf
                && Instinct::Encircle.allowed(mind.tier)
                && mind.state == AnimalState::Chase
                && mind
                    .prey
                    .and_then(|p| snaps.get(&p))
                    .is_some_and(|p| p.species == Species::Boar && !p.young && !p.dead);
            if baying && mind.hurt_from.take().is_some() {
                mind.yelp = true;
                mind.flee_until = now + 0.9;
                mind.bite_ready = mind.bite_ready.max(now + 1.2);
            }
            // Being hurt: run, whatever it is.
            if let Some(from) = mind.hurt_from.take() {
                mind.yelp = true;
                danger = danger.max(2.0);
                danger_at = Some(from);
                mind.threat_pos = Some(from);
                mind.escape = None;
            }
            // Noise: loud and close = run; otherwise look. (A gull at the guts by a landing
            // pays the folk's talk and cries no mind.)
            let bold = species == Species::Bird && bird.as_ref().is_some_and(|b| b.scrap.is_some());
            if let Some((at, level)) = mind.heard.take().filter(|h| !bold || h.1 > 1.0) {
                let dg = if level > 1.0 { 1.2 } else { level * 0.9 };
                if dg > danger {
                    danger = dg;
                    danger_at = Some(at);
                    mind.threat = None;
                    mind.threat_pos = Some(at);
                    mind.escape = None;
                }
            }
            // A gunshot further off: it looks up toward it, then moves off from it (already
            // moving off from one, it carries on).
            if let Some(at) = mind.shot.take() {
                let moving_off = mind.state == AnimalState::Wander && mind.wary.is_some();
                mind.wary = Some((at, now));
                if !moving_off && danger < 0.6 {
                    danger = 0.6;
                    danger_at = Some(at);
                    mind.threat = None;
                    mind.threat_pos = Some(at);
                    mind.escape = None;
                }
            }
            // Fire.
            let heat = w.heat.sample(pos + DVec3::Y * 0.5);
            if heat > 40.0 {
                let g = |dx: f64, dz: f64| w.heat.sample(pos + DVec3::new(dx, 0.5, dz));
                let grad = Vec3::new(g(2.0, 0.0) - g(-2.0, 0.0), 0.0, g(0.0, 2.0) - g(0.0, -2.0));
                let hot = if grad.length() > 1e-3 {
                    pos + (grad.normalize() * 4.0).as_dvec3()
                } else {
                    pos + DVec3::X
                };
                danger = danger.max(1.5);
                danger_at = Some(hot);
                mind.threat_pos = Some(hot);
                mind.escape = None;
            }
            mind.danger = danger;
            if danger >= 0.5 {
                mind.last_danger = now;
            }

            // It ran into danger itself (not caught from the herd): a deer bolting snorts
            // the alarm.
            let raised = danger >= 1.0;
            let sighted = mind.escape.is_some();
            // Herd: panic spreads, alert mates make it look up (only from mates that sensed
            // the danger themselves, so a calm herd doesn't keep itself on edge).
            if species != Species::Wolf {
                let mut heads_up = false;
                for &m in mates {
                    if m == e {
                        continue;
                    }
                    let Some(s) = snaps.get(&m) else { continue };
                    let d = s.pos.distance(pos);
                    let fled = matches!(s.state, AnimalState::Flee | AnimalState::Flying)
                        && s.age < 4.0
                        && s.sensed;
                    if fled
                        && d < 40.0
                        && mind.contagion_at.is_none()
                        && !matches!(mind.state, AnimalState::Flee | AnimalState::Flying)
                    {
                        if species == Species::Deer {
                            // A deer catching the alarm turns its head to where it came from
                            // first, then bolts with the herd.
                            let delay = 0.3 + 0.25 * mind.random() as f64;
                            mind.contagion_at = Some(now + delay);
                            mind.next_think = mind.next_think.min(now + delay);
                            mind.alarm = Some((now, false));
                            if danger < 0.55
                                && let Some(tp) = s.threat_pos
                            {
                                mind.threat_pos = Some(tp);
                            }
                            heads_up = true;
                        } else {
                            let delay = 0.12 + 0.35 * mind.random() as f64;
                            mind.contagion_at = Some(now + delay);
                        }
                        if s.flee_dir.length_squared() > 0.1 {
                            mind.flee_dir = s.flee_dir;
                        }
                    }
                    if s.state == AnimalState::Alert && s.sensed && d < 25.0 && danger < 0.55 {
                        danger = 0.56;
                        if mind.threat_pos.is_none() {
                            mind.threat_pos = Some(s.pos + (s.pos - pos));
                        }
                    }
                }
                if heads_up {
                    danger = danger.max(0.6);
                }
                if mind.contagion_at.is_some_and(|at| now >= at) {
                    mind.contagion_at = None;
                    if danger < 1.0 {
                        danger = 1.0;
                        // A deer runs from what the herd's alarm was about.
                        let alarmed = species == Species::Deer
                            && mind.alarm.is_some_and(|(at, _)| now - at < 2.0);
                        if danger_at.is_none() && alarmed && mind.threat_pos.is_some() {
                            danger_at = mind.threat_pos;
                        } else if danger_at.is_none() {
                            let away = -mind.flee_dir;
                            danger_at = Some(pos + (away * 10.0).as_dvec3());
                            mind.threat_pos = danger_at;
                        }
                    }
                }
                mind.danger = danger;
            }
            // Another kind's alarm: a heron croaking as it goes up, a flock of birds going
            // up in a fright, deer crashing off. It lifts its head toward what they fled.
            if !matches!(species, Species::Wolf | Species::Fox)
                && danger < 0.6
                && !matches!(mind.state, AnimalState::Flee | AnimalState::Flying)
            {
                let mine = herd.map(|h| h.0);
                let heard = snaps
                    .iter()
                    .filter(|&(&o, s)| {
                        o != e
                            && (mine.is_none() || s.herd != mine)
                            && !s.dead
                            && !matches!(s.species, Species::Wolf | Species::Fox)
                            && matches!(s.state, AnimalState::Flee | AnimalState::Flying)
                            && s.age < 3.0
                            && s.sensed
                            && s.threat_pos.is_some()
                    })
                    .map(|(&o, s)| (o, s, s.pos.distance(pos)))
                    .filter(|(_, s, d)| {
                        *d < if s.calls {
                            crate::birds::HEED_CALL_M
                        } else {
                            crate::birds::HEED_SEEN_M
                        }
                    })
                    .min_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)));
                if let Some((_, s, _)) = heard {
                    danger = 0.6;
                    mind.threat_pos = s.threat_pos;
                    mind.heeded = Some(now);
                    mind.danger = danger;
                }
            }
            // At grass it lifts its head now and then to look round: less often in a bigger
            // group, more at its edge, by cover, at water, after a fright, with young at its
            // side, and when its neighbours have just looked up.
            if crate::vigilance::watches(species) {
                let since = (now - mind.scan_checked).clamp(0.0, 0.5) as f32;
                mind.scan_checked = now;
                if !feeding(species, mind.state) || danger >= 0.5 {
                    mind.scan_until = 0.0;
                } else if now >= mind.scan_until {
                    let watch = watch_round(&mut mind, e, animal, pos, mates, snaps, now, &w);
                    let r = crate::vigilance::rate(species, &watch);
                    // (Its own dice, so its other choices run as they did.)
                    if crate::vigilance::roll(pos, now, 0) < 1.0 - (-r * since).exp() {
                        mind.scan_from = now;
                        mind.scan_until = now
                            + crate::vigilance::bout(species, crate::vigilance::roll(pos, now, 1));
                    }
                }
                mind.head_up = now < mind.scan_until;
            }
            // A deer keeps track of the wolf running it down.
            if species == Species::Deer {
                mind.chaser = snaps
                    .iter()
                    .filter(|(_, s)| {
                        s.species == Species::Wolf
                            && s.state == AnimalState::Chase
                            && s.prey == Some(e)
                            && !s.dead
                    })
                    .min_by(|a, b| {
                        a.1.pos
                            .distance_squared(pos)
                            .total_cmp(&b.1.pos.distance_squared(pos))
                    })
                    .map(|(&w, _)| w);
            }

            decide(
                &mut mind, species, e, pos, home, animal, mates, snaps, now, night, danger_at,
                &mut w,
            );
            // Hard: running, it makes for cover away from the threat (a deer that has reached
            // the woods runs on through them).
            if let Some(k) = kind
                && mind.state == AnimalState::Flee
            {
                if (mind.refuge.is_none() || now >= mind.next_refuge)
                    && let Some(tp) = mind.threat_pos
                    && !(mind.in_refuge && species == Species::Deer)
                {
                    mind.next_refuge = now + 1.0;
                    let (obscurance, world, ground) = (&*w.obscurance, &*w.world, &*w.ground);
                    mind.refuge = instinct::find_refuge(
                        pos,
                        tp,
                        k,
                        |p| instinct::cover_at(k, p, obscurance, world, trunks),
                        |p| {
                            let foot = ground.height(p).unwrap_or(pos.y);
                            !world.blocked_at(
                                DVec3::new(p.x, pos.y.max(foot), p.z),
                                motor.radius + 0.1,
                                motor.height.min(1.2),
                                None,
                            )
                        },
                    );
                }
            } else if kind.is_some() {
                mind.refuge = None;
            }
            if species == Species::Deer
                && raised
                && mind.state == AnimalState::Flee
                && mind.since == now
            {
                // Snorts and flags its tail.
                mind.alarm = Some((now, true));
                mind.stots = sighted;
                noise.write(NoiseEvent {
                    position: pos + DVec3::Y * 1.2,
                    radius: 25.0,
                    source: Some(e),
                });
            }
        }
        // The wolf running a deer down, and how far off it is.
        mind.pursuer = mind
            .chaser
            .and_then(|c| snaps.get(&c))
            .filter(|s| s.state == AnimalState::Chase && !s.dead)
            .map(|s| (s.pos, flat(s.pos - pos).length()));

        // ------------------------------------------------------------ a raid, a den, a post
        // A raiding wolf, a bear at its den and a guard dog are moved by what they are about.
        let struck_by = mind
            .wounded
            .and_then(|(at, _, by)| (now - at < 0.25).then_some(by).flatten());
        let mut order: Option<raid::Order> = None;
        if let Some(r) = raider.as_deref_mut()
            && let Some(fold) = folds.get(&r.fold)
        {
            let pack = packs.get(&r.fold).map_or(&[][..], |v| v.as_slice());
            let flock: Vec<raid::Sheep> = snaps
                .iter()
                .filter(|(_, s)| s.fold == Some(r.fold))
                .map(|(&k, s)| raid::Sheep {
                    entity: k,
                    pos: s.pos,
                    dead: s.dead,
                })
                .collect();
            w.seen.near(
                fold.center,
                (fold.radius() + raid::RING_OUT_M + 25.0) as f64,
                near,
            );
            let guards: Vec<raid::Guard> = near
                .iter()
                .map(|&i| &w.seen.list[i as usize])
                .filter(|p| {
                    p.faction != Faction::PREY
                        && p.faction != Faction::PREDATOR
                        && !snaps.contains_key(&p.entity)
                })
                .map(|p| raid::Guard {
                    entity: p.entity,
                    pos: p.position,
                })
                .collect();
            let forward = t.rotation * Vec3::NEG_Z;
            // Afraid (a spell's fear, timed on the game's clock): off from the fold, not on at it.
            if spells
                .get(e)
                .is_ok_and(|s| s.afraid(w.time.elapsed_secs_f64()))
            {
                r.break_off(now);
            }
            order = raid::step(
                r,
                e,
                pos,
                forward,
                now,
                struck_by.is_some(),
                fold,
                pack,
                &flock,
                &guards,
            );
        } else if let Some(s) = stalker.as_deref_mut() {
            // A pack sent after someone ([`crate::stalk`]).
            let quarry = w.seen.get(s.prey).map(|p| stalk::Quarry {
                pos: p.position,
                forward: p.forward,
                attacking: p.attacking,
            });
            let others = quarry.map_or(0, |q| {
                w.seen.near(q.pos, stalk::CROWD_M, near);
                near.iter()
                    .map(|&i| &w.seen.list[i as usize])
                    .filter(|p| {
                        p.entity != s.prey
                            && p.faction != Faction::PREY
                            && p.faction != Faction::PREDATOR
                            && !snaps.contains_key(&p.entity)
                            && flat(p.position - q.pos).length() <= stalk::CROWD_M as f32
                    })
                    .count()
            });
            let pack = stalks.get(&s.prey).map_or(&[][..], |v| v.as_slice());
            let before = s.phase;
            order = stalk::step(s, e, pos, now, struck_by.is_some(), quarry, others, pack);
            let closing = before == StalkPhase::Shadow
                && s.phase == StalkPhase::Circle
                && !pack
                    .iter()
                    .any(|m| m.entity != e && m.phase != StalkPhase::Shadow);
            let gone = before != StalkPhase::Flee
                && s.phase == StalkPhase::Flee
                && !pack.iter().any(|m| m.broke_off);
            for (now_told, which) in [(closing, false), (gone, true)] {
                if now_told && !told.contains(&(s.prey, which)) {
                    told.push((s.prey, which));
                    w.story.write(engine_world::StoryEvent {
                        kind: if which {
                            "wolves_gone"
                        } else {
                            "wolves_circle"
                        }
                        .into(),
                        actor: Some(e),
                        target: Some(s.prey),
                        item: if which {
                            s.broke_off.unwrap_or_default().into()
                        } else {
                            String::new()
                        },
                        place: String::new(),
                        amount: pack.iter().filter(|m| !m.dead).count() as f64,
                    });
                }
            }
        } else if let Some(d) = denned.as_deref_mut() {
            w.seen.near(pos, den::CALM_M + 10.0, near);
            let people: Vec<den::Intruder> = near
                .iter()
                .map(|&i| &w.seen.list[i as usize])
                .filter(|p| !snaps.contains_key(&p.entity))
                .map(|p| den::Intruder {
                    entity: p.entity,
                    pos: p.position,
                    mode: p.mode,
                })
                .collect();
            let heard = mind.danger >= 0.6;
            order = Some(den::step(d, pos, now, heard, struck_by, &people));
        } else if let Some(d) = drove {
            // A working dog driving its flock down the road ([`crate::drove`]).
            order = Some(crate::drove::dog_order(d, pos, motor));
        } else if let Some(d) = droven.as_deref_mut() {
            order = crate::drove::sheep_order(d, pos, motor);
        } else if let Some(g) = guard_dog.as_deref_mut() {
            w.seen.near(pos, guard::BARK_M + 5.0, near);
            let about: Vec<guard::Someone> = near
                .iter()
                .map(|&i| &w.seen.list[i as usize])
                .filter(|p| p.entity != e && !snaps.contains_key(&p.entity))
                .map(|p| guard::Someone {
                    entity: p.entity,
                    pos: p.position,
                    mode: p.mode,
                    faction: p.faction,
                    attacking: p.attacking,
                })
                .collect();
            let health = vitals.health / vitals.max_health.max(1e-3);
            order = Some(guard::step(g, pos, now, health, &about));
        } else if let Some(d) = town_dog.as_deref_mut()
            && let Some(cues) = w.town.as_deref().filter(|c| !c.quiet)
        {
            // The town's dog on its rounds ([`crate::town_dog`]).
            let s = crate::town_dog::step(d, pos, now, cues);
            if let Some((who, name)) = s.person {
                triggers.write(AnimationTrigger {
                    entity: who,
                    name: name.into(),
                });
            }
            if let Some((kind, actor, item)) = s.event {
                w.story.write(engine_world::StoryEvent {
                    kind: kind.into(),
                    actor,
                    target: Some(e),
                    item: item.into(),
                    place: String::new(),
                    amount: 0.0,
                });
            }
            order = Some(s.order);
        }
        let raided = order.is_some();
        let mut order_call: Option<(&'static str, f32)> = None;
        if let Some(o) = order {
            if let Some(s) = o.state {
                mind.set(s, now);
            }
            if let Some(woods) = o.settle {
                mind.home = Some(woods);
                // Nothing left over from where it was told to go.
                mind.destination = None;
                mind.hunger = 0.0;
                mind.wait_until = now + 30.0;
            }
            if let Some(r) = raider.as_deref() {
                mind.prey = r.prey;
            }
            if let Some(s) = stalker.as_deref()
                && s.phase != StalkPhase::Done
            {
                mind.prey = Some(s.prey);
            }
            if let Some((target, amount)) = o.bite
                && (o.bite_gap <= 0.0 || now >= mind.bite_ready)
            {
                mind.bite = Some(target);
                mind.bite_with = amount;
                mind.bite_ready = now + o.bite_gap;
            }
            let run = motor.run_speed.max(0.1);
            let pace = if o.sprint {
                1.0
            } else {
                (o.pace * motor.run_speed / run).min(1.0)
            };
            if let Some(to) = o.to {
                if o.direct || flat(to - pos).length() < 1.5 {
                    nav.clear();
                    let d = flat(to - pos);
                    if d.length() > 0.3 {
                        intent.direction = d.normalize() * pace;
                    }
                } else {
                    walk_to(
                        pos,
                        to,
                        pace,
                        &mut nav,
                        &mut w,
                        now,
                        &mut replans,
                        &mut intent,
                    );
                }
            }
            intent.sprint = o.sprint && mind.stamina > 0.15;
            intent.crouch = o.crouch;
            if let Some(l) = o.look {
                intent.look = flat(l - pos).try_normalize().or(intent.look);
            }
            if let Some((c, at)) = o.drag {
                drags.push((c, at, t.rotation));
            }
            if let Some(radius) = o.noise {
                noise.write(NoiseEvent {
                    position: pos + DVec3::Y,
                    radius,
                    source: Some(e),
                });
            }
            if let Some(name) = o.trigger {
                triggers.write(AnimationTrigger {
                    entity: e,
                    name: name.into(),
                });
                // What it sounds like: a dog's bark (frantic when it goes for them), a bear's
                // huff, and its jaws popping as it slaps the ground.
                order_call = match name {
                    "bark" => Some((
                        "bark",
                        if mind.state == AnimalState::Chase {
                            1.0
                        } else {
                            0.5
                        },
                    )),
                    "huff" => Some(("huff", 0.6)),
                    "ground_slap" => Some(("jaw_pop", 0.8)),
                    _ => None,
                };
            }
            // A wolf or dog closing on what it goes for growls; a bear charging roars.
            if order_call.is_none()
                && now >= mind.next_call
                && let Some(to) = o.to
                && matches!(mind.state, AnimalState::Chase | AnimalState::Charge)
            {
                let d = flat(to - pos).length();
                if d < 10.0 {
                    order_call = Some(("growl", (1.0 - d / 10.0) * 0.6 + 0.4));
                }
            }
            if let Some(a) = anim.as_mut() {
                a.set("snarl", if o.snarl { 1.0 } else { 0.0 });
                a.set("drag", if o.drag.is_some() { 1.0 } else { 0.0 });
                a.set("stand", if o.stand { 1.0 } else { 0.0 });
            }
        }
        // ------------------------------------------------------------ act
        if let Some(mut b) = bird {
            fly(
                &mut mind,
                &mut b,
                &mut t,
                &mut loco,
                e,
                crate::seed::seed_of(&seeds, e),
                animal,
                home,
                mates,
                snaps,
                now,
                dt,
                &w,
                roost.as_deref_mut(),
            );
            if let Some(mut a) = anim {
                a.set("flap", b.flap);
                // A bird body (the animation module's rig): up in the air, gliding, or on the
                // ground pecking; it plays its landing as it comes in to its spot.
                let flaring = b
                    .landing
                    .is_some_and(|l| l.distance(t.translation) < LAND_FLARE_M);
                let up = mind.state == AnimalState::Flying && !flaring;
                a.set("fly", if up { 1.0 } else { 0.0 });
                let glide = if up && animal.soars && b.velocity.y < 0.5 {
                    1.0
                } else if up && b.landing.is_some() {
                    0.6
                } else {
                    0.0
                };
                a.set("glide", glide);
                let perched = mind.state == AnimalState::Perched;
                // Head up and still at someone coming; a grouse crouches in the heather. On the
                // water it swims, and upends to feed; a heron mostly stands, and strikes.
                let alert = perched && mind.danger >= crate::birds::ALERT_DANGER;
                // Sitting out the rain hunched, as a grouse sits tight.
                let hunched = perched
                    && !alert
                    && !b.afloat
                    && w.weather
                        .as_deref()
                        .is_some_and(|s| s.precipitation_mm_h >= crate::shelter::HUNCH_RAIN);
                let tight = alert && ways.sits_tight.is_some() || hunched;
                let feeding = if b.afloat || ways.wader {
                    now < b.strike_until
                } else {
                    true
                };
                a.set(
                    "peck",
                    if perched && !alert && !hunched && feeding && !mind.head_up {
                        1.0
                    } else {
                        0.0
                    },
                );
                let looking = perched && mind.head_up && !hunched;
                a.set(
                    "alert",
                    if (alert || looking) && !tight {
                        1.0
                    } else {
                        0.0
                    },
                );
                a.set("lie", if tight { 1.0 } else { 0.0 });
                a.set("swim", if perched && b.afloat { 1.0 } else { 0.0 });
            }
            // Its alarm as it goes up (a heron's croak, a grouse's "go-back").
            if was == AnimalState::Perched
                && mind.state == AnimalState::Flying
                && let Some(call) = ways.alarm
            {
                w.calls.write(AnimalCall {
                    entity: e,
                    position: t.translation,
                    species: animal.breed.clone().unwrap_or_else(|| "bird".into()),
                    call: call.into(),
                    urgency: 0.7,
                });
            }
            // Calling over and over as it mobs.
            if mind.state == AnimalState::Flying
                && b.mob.is_some()
                && now >= b.call_at
                && let Some(call) = ways.alarm
            {
                b.call_at = now + 0.9 + 1.6 * mind.random() as f64;
                w.calls.write(AnimalCall {
                    entity: e,
                    position: t.translation,
                    species: animal.breed.clone().unwrap_or_else(|| "bird".into()),
                    call: call.into(),
                    urgency: 0.9,
                });
            }
            continue;
        }
        let run = motor.run_speed.max(0.1);
        let walk = (motor.walk_speed / run).max(0.1);
        // (A raiding wolf was moved by its raid: nothing more here.)
        let acting = if raided {
            AnimalState::Dead
        } else {
            mind.state
        };
        match acting {
            AnimalState::Graze | AnimalState::Drink | AnimalState::Rest | AnimalState::Feed => {
                // Small steps now and then while grazing (a rooting boar shuffles on slowly, its
                // snout kept down).
                let shuffle = if species == Species::Boar {
                    walk * 0.35
                } else {
                    walk
                };
                if mind.state == AnimalState::Graze
                    && let Some(dest) = mind.destination
                    && walk_to(
                        pos,
                        dest,
                        shuffle,
                        &mut nav,
                        &mut w,
                        now,
                        &mut replans,
                        &mut intent,
                    )
                {
                    mind.destination = None;
                }
                // Drinking: up to its place at the edge, facing the water.
                if mind.state == AnimalState::Drink
                    && let Some((spot, face)) = mind.drink_at
                {
                    let to = flat(spot - pos);
                    if to.length() > 0.12 {
                        intent.direction = to.normalize() * walk * (to.length() / 0.6).min(0.6);
                    }
                    intent.look = Some(face);
                }
                if mind.state == AnimalState::Feed
                    && let Some(dest) = mind.destination
                    && walk_to(
                        pos,
                        dest,
                        walk * 2.0,
                        &mut nav,
                        &mut w,
                        now,
                        &mut replans,
                        &mut intent,
                    )
                {
                    mind.destination = None;
                }
                // In a gale or driving rain, standing still, it turns its rump to it (each a
                // little its own way).
                if matches!(species, Species::Sheep | Species::Horse | Species::Deer)
                    && matches!(mind.state, AnimalState::Graze | AnimalState::Rest)
                    && intent.direction.length() < 0.05
                    && let Some(ws) = w.weather.as_deref()
                    && crate::shelter::turns_tail(ws)
                {
                    let jitter = (spread(crate::seed::seed_of(&seeds, e), 21) - 0.5) * 0.8;
                    intent.look =
                        Some(Quat::from_rotation_y(jitter) * crate::shelter::downwind(ws));
                }
                // Standing to something (a rival, a partner): it faces it, and shoves, antlers
                // locked.
                if mind.state == AnimalState::Graze
                    && mind.destination.is_none()
                    && let Some(l) = mind.look
                {
                    intent.look = Some(l);
                    intent.direction = l * walk * mind.shove;
                }
            }
            AnimalState::Wander => {
                if let Some(dest) = mind.destination {
                    // Briskly, moving off from a gunshot.
                    let speed = if mind.creep {
                        // A fox creeping up on a rabbit, belly-low.
                        walk * crate::warren::CREEP
                    } else if mind.marking() == Some(crate::bear::MarkStage::Step) {
                        // A bear stepping stiffly up to its tree, in the old footprints.
                        walk * crate::bear::STEP_PACE
                    } else if species == Species::Wolf && mind.pace > 0.0 && mind.prey.is_none() {
                        // A pack trotting on its way.
                        walk.max(mind.pace.min(1.0))
                    } else if species == Species::Wolf || mind.wary.is_some() {
                        walk * 2.0
                    } else {
                        walk.max(mind.pace.min(1.0))
                    };
                    // Flat out (a rabbit bolting for its hole, a fox rushing it).
                    intent.sprint = mind.pace > 1.0 && mind.stamina > 0.15;
                    if walk_to(
                        pos,
                        dest,
                        speed,
                        &mut nav,
                        &mut w,
                        now,
                        &mut replans,
                        &mut intent,
                    ) {
                        mind.destination = None;
                        mind.wary = None;
                        mind.pace = 0.0;
                        if species == Species::Wolf {
                            mind.set(AnimalState::Graze, now);
                            mind.wait_until = now + 3.0 + 6.0 * mind.random() as f64;
                        } else if mind.thirst > 0.75
                            && mind
                                .drink_at
                                .is_some_and(|d| flat(d.0 - pos).length() < 1.5)
                        {
                            mind.set(AnimalState::Drink, now);
                            mind.wait_until = now + 8.0 + 6.0 * mind.random() as f64;
                        } else {
                            mind.set(AnimalState::Graze, now);
                            mind.wait_until = now + 6.0 + 9.0 * mind.random() as f64;
                        }
                    }
                }
            }
            AnimalState::Alert => {
                if let Some(tp) = mind.threat_pos {
                    let d = Vec3::new((tp.x - pos.x) as f32, 0.0, (tp.z - pos.z) as f32);
                    if d.length() > 0.1 {
                        intent.look = Some(d.normalize());
                    }
                    // Wolves back off from people slowly, facing them.
                    if species == Species::Wolf && mind.danger > 0.6 {
                        intent.direction = -d.normalize_or_zero() * walk * 1.5;
                    }
                }
                // Hard: the herd bunches up, each closing on its nearest neighbour, the young
                // to the middle.
                // (A flock of sheep always does.)
                if species == Species::Sheep
                    || matches!(species, Species::Deer | Species::Boar)
                        && Instinct::SelfishHerd.allowed(mind.tier)
                {
                    let (mut sum, mut n, mut nearest) = (DVec3::ZERO, 0.0, None::<(DVec3, f64)>);
                    for m in mates {
                        let Some(s) = snaps.get(m).filter(|s| *m != e && !s.dead) else {
                            continue;
                        };
                        let d = s.pos.distance(pos);
                        if d > 30.0 {
                            continue;
                        }
                        sum += s.pos;
                        n += 1.0;
                        if nearest.is_none_or(|b| d < b.1) {
                            nearest = Some((s.pos, d));
                        }
                    }
                    if let Some((near_at, _)) = nearest {
                        let hurt = snaps.get(&e).map_or(0.0, |s| s.hurt);
                        let step = instinct::selfish_step(
                            pos,
                            animal.young,
                            hurt,
                            sum / n,
                            near_at,
                            HERD_CLOSE,
                        );
                        intent.direction += step * walk * 0.8;
                    }
                }
            }
            AnimalState::Flee if folded.is_some_and(|f| folds.contains_key(&f.0)) => {
                // Penned: to the far side of the fold from it, pressing in to the flock.
                let fold = folds[&folded.unwrap().0];
                let flock = herd
                    .and_then(|h| centers.get(&h.0))
                    .map(|(sum, n)| *sum / *n);
                let from = mind.threat_pos.unwrap_or(fold.center);
                let dir = raid::fold_flight(pos, from, &fold, flock);
                intent.direction = dir;
                intent.look = dir.try_normalize();
                intent.sprint = mind.stamina > 0.15;
                nav.clear();
            }
            AnimalState::Flee => {
                let dir = flee_direction(
                    &mut mind,
                    e,
                    species,
                    pos,
                    home,
                    animal.range,
                    motor,
                    mates,
                    snaps,
                    now,
                    &w,
                );
                // A wounded animal runs lame; a deer out ahead of its fleeing herd eases off
                // for the rest to close up (unless a wolf is at its heels).
                let hurt = (1.0 - vitals.health / vitals.max_health.max(1e-3)).clamp(0.0, 1.0);
                let pace = if species == Species::Deer && mind.pursuer.is_none_or(|p| p.1 > 15.0) {
                    herd_pace(e, pos, dir, mates, snaps)
                } else {
                    1.0
                };
                // Into its cover: a rabbit drops flat and keeps still; a deer runs on in, and
                // stops to watch once the threat is far enough behind.
                if let Some(r) = mind.refuge
                    && flat(r - pos).length() < if species == Species::Deer { 2.5 } else { 0.9 }
                {
                    mind.refuge = None;
                    mind.next_refuge = now + 3.0;
                    if species == Species::Rabbit && mind.in_refuge {
                        mind.set(AnimalState::Hide, now);
                    } else {
                        mind.flee_until = mind.flee_until.min(now + 0.8);
                    }
                }
                // Stotting, it bounds high and goes on slowly.
                let stot = mind.stot(now);
                intent.direction = dir * (1.0 - 0.35 * hurt) * pace * (1.0 - 0.55 * stot);
                intent.look = Some(dir);
                intent.sprint = mind.stamina > 0.15
                    && (mind.danger > 0.8 || species != Species::Wolf)
                    && stot < 0.5;
                nav.clear();
            }
            AnimalState::Charge => {
                nav.clear();
                charge(&mut mind, pos, &w, now, &mut intent, traits);
            }
            AnimalState::Stalk | AnimalState::Chase => {
                hunt(
                    &mut mind,
                    e,
                    pos,
                    motor,
                    mates,
                    snaps,
                    now,
                    &mut nav,
                    &mut w,
                    &mut replans,
                    &mut intent,
                    traits,
                );
            }
            AnimalState::Hide => {
                // Pressed flat, still, an eye on the threat.
                nav.clear();
                intent.crouch = true;
                if let Some(tp) = mind.threat_pos {
                    intent.look = flat(tp - pos).try_normalize();
                }
            }
            AnimalState::Dead | AnimalState::Perched | AnimalState::Flying => {}
        }
        // A wolf's howl (in its pack's chorus, or alone, cut off from them).
        if species == Species::Wolf && std::mem::take(&mut mind.pack.howl_now) {
            mind.pack.howled = now;
            if w.settings.howl {
                noise.write(NoiseEvent {
                    position: pos + DVec3::Y,
                    radius: 220.0,
                    source: Some(e),
                });
                triggers.write(AnimationTrigger {
                    entity: e,
                    name: "howl".into(),
                });
                w.calls.write(AnimalCall {
                    entity: e,
                    position: pos + DVec3::Y * 0.8,
                    species: species.name().into(),
                    call: "howl".into(),
                    urgency: 0.2,
                });
            }
        }
        // What audio voices (`AnimalCall`; the NoiseEvents are what other minds hear).
        if let Some((call, urgency)) = animal_call(species, was, order_call, &mut mind, now) {
            w.calls.write(AnimalCall {
                entity: e,
                position: pos + DVec3::Y * species.body_height() as f64 * 0.8,
                species: species.name().into(),
                call: call.into(),
                urgency,
            });
        }
        // A deer startled by something close rears as it bolts (`animal_body.rs`).
        if species == Species::Deer
            && was != AnimalState::Flee
            && mind.state == AnimalState::Flee
            && mind
                .threat_pos
                .is_some_and(|p| p.distance(pos) < REAR_WITHIN)
        {
            triggers.write(AnimationTrigger {
                entity: e,
                name: "rear".into(),
            });
        }
        // A fox nosing about the meadow listens, then leaps on what it heard (every minute or
        // two).
        if species == Species::Fox && mind.state == AnimalState::Graze && mind.prey.is_none() {
            if mind.pounce_at <= 0.0 {
                mind.pounce_at = now + 20.0 + 100.0 * mind.random() as f64;
            } else if now >= mind.pounce_at {
                mind.pounce_at =
                    now + FOX_POUNCE_S.0 + (FOX_POUNCE_S.1 - FOX_POUNCE_S.0) * mind.random() as f64;
                mind.pounced = now;
                triggers.write(AnimationTrigger {
                    entity: e,
                    name: "pounce".into(),
                });
            }
            // The leap is played in place: carry the fox forward while it is in the air, so it
            // lands a metre ahead.
            let air = now - mind.pounced;
            let step = dt as f64;
            if mind.pounced > 0.0 && air > POUNCE_LEAP_S && air - step < POUNCE_LAND_S {
                let from = (air - step).max(POUNCE_LEAP_S);
                let to = air.min(POUNCE_LAND_S);
                let reach = POUNCE_REACH_M * animal.scale as f64;
                let ahead = (t.rotation * Vec3::NEG_Z).as_dvec3();
                let ahead = DVec3::new(ahead.x, 0.0, ahead.z).normalize_or_zero();
                t.translation += ahead * reach * (to - from) / (POUNCE_LAND_S - POUNCE_LEAP_S);
            }
        } else if species == Species::Rat
            && matches!(mind.state, AnimalState::Graze | AnimalState::Rest)
        {
            // A rat sat still stops now and then to wash its face.
            if mind.pounce_at <= 0.0 {
                mind.pounce_at = now + 5.0 + 20.0 * mind.random() as f64;
            } else if now >= mind.pounce_at {
                mind.pounce_at =
                    now + RAT_GROOM_S.0 + (RAT_GROOM_S.1 - RAT_GROOM_S.0) * mind.random() as f64;
                triggers.write(AnimationTrigger {
                    entity: e,
                    name: "groom".into(),
                });
            }
        } else if matches!(species, Species::Fox | Species::Rat) {
            mind.pounce_at = 0.0;
        }
        // A rabbit down its hole is out of sight.
        if species == Species::Rabbit {
            let size = if mind.below.is_some() {
                Vec3::splat(crate::warren::BELOW_SCALE)
            } else {
                Vec3::ONE
            };
            if t.scale != size {
                t.scale = size;
            }
        }
        if let Some(a) = anim.as_mut()
            && species == Species::Bear
            && !raided
        {
            // A bear up on its hind legs rubbing its back on its tree (once it has backed up
            // to it and stands still: it rears from a stand).
            let up = if mind.marking() == Some(crate::bear::MarkStage::Rub)
                && intent.direction.length_squared() < 1e-4
            {
                1.0
            } else {
                0.0
            };
            if a.get("stand") != up {
                a.set("stand", up);
            }
        }
        if let Some(mut a) = anim {
            // Antlers locked, head down; standing to a rival, head up; grooming, neither.
            let clashing = mind
                .contest
                .is_some_and(|c| c.stage == crate::social::Stage::Clash)
                && mind.look.is_some();
            let squaring = mind.look.is_some() && mind.contest.is_some() && !clashing;
            let still = intent.direction.length_squared() < 1e-4;
            let head_down = matches!(
                mind.state,
                AnimalState::Graze | AnimalState::Drink | AnimalState::Feed
            ) && still
                && !mind.head_up
                && mind.look.is_none()
                || clashing;
            let head_down = if head_down { 1.0 } else { 0.0 };
            if a.get("graze") != head_down {
                a.set("graze", head_down);
            }
            // Head up and still, looking round: between mouthfuls, or alert at something; a
            // stag roaring, or squaring up to a rival.
            let looking = (mind.head_up || mind.state == AnimalState::Alert) && still && !clashing
                || squaring
                || now - mind.roared < 2.5 && mind.roared > 0.0;
            let looking = if looking { 1.0 } else { 0.0 };
            if a.get("alert") != looking {
                a.set("alert", looking);
            }
            let lying = if mind.state == AnimalState::Rest {
                1.0
            } else {
                0.0
            };
            a.set("rest", lying);
            // Hiding, it lies pressed flat too; so does a fox stalking a rabbit, frozen while
            // the rabbit looks up (creeping on, it goes belly-low, where its body can).
            let flat_out = if mind.state == AnimalState::Hide || mind.creep && still {
                1.0
            } else {
                lying
            };
            a.set("lie", flat_out);
            // (A wolf comes up low to greet its leader; a she-wolf squats to mark.)
            let low = if mind.creep && !still || species == Species::Wolf && mind.pack.low() {
                1.0
            } else {
                0.0
            };
            if a.get("crouch") != low {
                a.set("crouch", low);
            }
            a.set(
                "hide",
                if mind.state == AnimalState::Hide {
                    1.0
                } else {
                    0.0
                },
            );
        }
    }
    // Kills dragged off: each hangs from its wolf's jaws.
    for (c, at, rot) in drags {
        if let Ok(item) = q.get_mut(c) {
            let mut t = item.5;
            let foot = w.world.surface_height(at, at.y + 1.0, 1.5, &w.ground);
            t.translation = DVec3::new(at.x, foot, at.z);
            t.rotation = rot;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn decide(
    mind: &mut AnimalMind,
    species: Species,
    me: Entity,
    pos: DVec3,
    home: DVec3,
    animal: &Animal,
    mates: &[Entity],
    snaps: &HashMap<Entity, Snap>,
    now: f64,
    night: bool,
    danger_at: Option<DVec3>,
    w: &mut AnimalWorld,
) {
    let danger = mind.danger;
    mind.look = None;
    mind.shove = 0.0;
    if mind.seed.is_none() {
        mind.seed = Some(crate::vigilance::roll(pos, 0.0, 51));
    }
    if species == Species::Bird {
        let ways = crate::birds::ways(animal.breed.as_deref());
        let close = danger_at
            .or(mind.threat_pos)
            .map_or(f32::MAX, |t| flat(t - pos).length());
        if mind.state == AnimalState::Perched && crate::birds::flushes(&ways, danger, close) {
            mind.set(AnimalState::Flying, now);
        }
        return;
    }
    // Rabbits live by their warren; a fox hunts them.
    mind.creep = false;
    if species == Species::Rabbit
        && animal.home.is_some()
        && warren_life(mind, me, pos, home, mates, snaps, now)
    {
        return;
    }
    if species == Species::Fox && danger < 0.55 && fox_hunt(mind, pos, snaps, now, w) {
        return;
    }
    // ---------------------------------------------------------------- boars turn and fight
    if species == Species::Boar
        && !animal.young
        && boar_fights(mind, animal, me, pos, mates, snaps, now, w)
    {
        return;
    }
    // ---------------------------------------------------------------- a fawn lying out
    if mind.state == AnimalState::Hide && mind.bed.is_some() {
        fawn_lying(mind, pos, snaps, now, danger_at);
        return;
    }
    // ---------------------------------------------------------------- hiding (Hard)
    if mind.state == AnimalState::Hide {
        let close = mind.threat_pos.map_or(f32::MAX, |t| flat(t - pos).length());
        let hurt = mind.wounded.is_some_and(|(at, _, _)| now - at < 1.0);
        if close < instinct::HIDE_BOLT || hurt || !mind.in_refuge {
            // Almost trodden on: it bursts out and runs.
            mind.set(AnimalState::Flee, now);
            if let Some(at) = danger_at.or(mind.threat_pos) {
                let away = flat(pos - at);
                if away.length() > 0.1 {
                    mind.flee_dir = away.normalize();
                }
            }
            mind.flee_until = now + 3.5;
            mind.next_refuge = now + 2.0;
            return;
        }
        if danger < 0.3 && now - mind.last_danger > 6.0 {
            mind.set(AnimalState::Alert, now);
            mind.wait_until = now + 2.0 + 2.0 * mind.random() as f64;
        }
        return;
    }
    // ---------------------------------------------------------------- danger first
    if danger >= 1.0 {
        if mind.state != AnimalState::Flee {
            mind.set(AnimalState::Flee, now);
            if let Some(at) = danger_at {
                let away = Vec3::new((pos.x - at.x) as f32, 0.0, (pos.z - at.z) as f32);
                if away.length() > 0.1 {
                    mind.flee_dir = away.normalize();
                }
            }
        }
        mind.flee_until = now
            + if species == Species::Wolf {
                2.5
            } else if mind.in_refuge && Instinct::Refuge.allowed(mind.tier) {
                1.0
            } else {
                3.5
            };
        mind.prey = None;
        return;
    }
    let wary = instinct::alert_scale(mind.tier);
    if mind.state == AnimalState::Flee {
        // In its cover (Hard), it stops to watch as soon as the threat is outside its (calmer)
        // flight distance.
        let hold = if mind.in_refuge && Instinct::Refuge.allowed(mind.tier) {
            1.0
        } else {
            0.45
        };
        if now < mind.flee_until || danger > hold {
            return;
        }
        mind.set(AnimalState::Alert, now);
        mind.wait_until = now + (3.0 + 3.0 * mind.random() as f64) * wary;
        return;
    }
    // A bear slips away from someone coming, rather than stand and watch them.
    if species == Species::Bear && bear_wary(mind, animal, me, pos, now, snaps, w) {
        return;
    }
    let hunting = matches!(mind.state, AnimalState::Stalk | AnimalState::Chase);
    if danger >= 0.55 && !hunting {
        if mind.state != AnimalState::Alert {
            mind.set(AnimalState::Alert, now);
        }
        mind.wait_until = now + (2.5 + 2.0 * mind.random() as f64) * wary;
        return;
    }
    if mind.state == AnimalState::Alert && now < mind.wait_until {
        return;
    }
    // ---------------------------------------------------------------- wolves hunt
    if species == Species::Wolf {
        // Its part in the hunt, by its place among the living pack, and what the pack is up
        // to: how long it has been running its quarry (from its first wolf to set off),
        // whether a mate just gave up, whether any is running, whether all are in place.
        let (mut n, mut slot, mut tester) = (0, 0, None);
        let mut pack_chase = mind.chase_from.map_or(0.0, |t| now - t);
        let (mut mate_gave_up, mut pack_charging, mut all_placed) = (false, false, mind.placed);
        let mut any_prey = None;
        let quarry =
            |p: Option<Entity>| p.filter(|p| snaps.get(p).is_some_and(|q| q.species.is_prey()));
        for &m in mates {
            let Some(s) = snaps.get(&m).filter(|s| !s.dead) else {
                continue;
            };
            if n == 0 {
                tester = Some(s);
            }
            if m == me {
                slot = n;
            }
            n += 1;
            if m == me {
                continue;
            }
            pack_chase = pack_chase.max(s.chasing.unwrap_or(0.0));
            mate_gave_up |= s.gave_up.is_some_and(|ago| ago < 2.0);
            pack_charging |= s.state == AnimalState::Chase;
            all_placed &= s.placed || s.state == AnimalState::Chase;
            any_prey = any_prey.or(quarry(s.prey));
        }
        let role = PackRole::of(slot, n.max(1));
        let resting = mind.gave_up.is_some_and(|at| now - at < PACK_REST_SECS);
        // The tester's quarry is the pack's (or else any mate's).
        let tester_prey = tester.filter(|_| slot > 0).and_then(|t| quarry(t.prey));
        let prey = if role == PackRole::Tester {
            mind.prey.or(any_prey)
        } else {
            tester_prey.or(mind.prey).or(any_prey)
        };
        if let Some(mut prey) = prey.filter(|_| !resting) {
            let Some(mut p) = snaps.get(&prey) else {
                mind.prey = None;
                mind.set(AnimalState::Graze, now);
                return;
            };
            mind.role = role;
            if p.dead {
                if mind.state != AnimalState::Feed {
                    mind.set(AnimalState::Feed, now);
                    let slot = mates.iter().position(|&m| m == me).unwrap_or(0) as f32;
                    let a = slot * 2.1;
                    mind.destination =
                        Some(p.pos + DVec3::new(a.cos() as f64 * 1.3, 0.0, a.sin() as f64 * 1.3));
                }
                mind.prey = Some(prey);
                mind.chase_from = None;
                mind.placed = false;
                if now - mind.since > 20.0 {
                    mind.hunger = 0.0;
                    mind.prey = None;
                    mind.role = PackRole::None;
                    mind.set(AnimalState::Rest, now);
                    mind.wait_until = now + 15.0;
                }
                return;
            }
            // The tester picks over the herd for the weakest as it stalks and as its rush
            // sets the herd running (a straggler shows itself then). Once the pack is running
            // one down it takes a clearly weaker one to turn it from it.
            let switch = match mind.state {
                AnimalState::Stalk => Some(0.75),
                AnimalState::Chase if now - mind.since < TEST_SECS => Some(0.5),
                _ => None,
            };
            if role == PackRole::Tester
                && let Some(switch) = switch
                && let Some((q, qs, score)) = weakest(p.herd, pos, snaps)
                && q != prey
                && score < switch * quarry_score(p, p.pos.distance(pos))
            {
                prey = q;
                p = qs;
            }
            let d = p.pos.distance(pos);
            // A running quarry is lost 70 m off; one it is still stalking only beyond its
            // scent (it picks a herd up by scent from further than it could run one down).
            let lost = if pack_chase > 0.0 || pack_charging || mind.state == AnimalState::Chase {
                70.0
            } else {
                SCENT_REACH + 10.0
            };
            // Tested, a fit quarry pulling away from the whole pack is let go.
            let mut outrun = false;
            if mind.state == AnimalState::Chase && pack_chase > TEST_SECS {
                let gap = mates
                    .iter()
                    .filter_map(|m| snaps.get(m))
                    .filter(|s| !s.dead)
                    .map(|s| flat(s.pos - p.pos).length())
                    .fold(d as f32, f32::min);
                match mind.gap_mark {
                    Some((at, was)) if now - at >= ESCAPE_SECS => {
                        let fit = p.hurt < 0.1 && !p.young;
                        outrun = fit && gap > ESCAPE_GAP && gap - was > ESCAPE_GAIN;
                        mind.gap_mark = Some((now, gap));
                    }
                    Some(_) => {}
                    None => mind.gap_mark = Some((now, gap)),
                }
            } else {
                mind.gap_mark = None;
            }
            if d > lost || pack_chase > PACK_CHASE_SECS || mate_gave_up || outrun {
                // Lost it, outrun, or run out of steam: the pack gives up and catches its
                // breath.
                mind.prey = None;
                mind.role = PackRole::None;
                mind.chase_from = None;
                mind.placed = false;
                mind.gave_up = Some(now);
                mind.set(AnimalState::Rest, now);
                mind.wait_until = now + PACK_REST_SECS;
                return;
            }
            mind.prey = Some(prey);
            if mind.state != AnimalState::Chase {
                let spooked = matches!(p.state, AnimalState::Flee | AnimalState::Alert);
                let stalk_secs = if mind.state == AnimalState::Stalk {
                    now - mind.since
                } else {
                    0.0
                };
                let rush = match role {
                    // Lies in wait until the quarry comes to it, or the chase goes another way;
                    // not in place yet when the pack sets off, it keeps heading for its place
                    // ahead of the quarry (rushing it head-on would only turn it back).
                    PackRole::Ambusher => {
                        let away = flat(pos - p.pos).dot(p.vel) <= 0.0;
                        let missed = pack_chase > 3.0 && d > 20.0 && away;
                        d < f64::from(AMBUSH_RANGE) || pack_charging && missed || stalk_secs > 60.0
                    }
                    // Rushes the herd once the pack is in place.
                    PackRole::Tester => {
                        all_placed || spooked || d < 9.0 || stalk_secs > 35.0 || pack_charging
                    }
                    _ => pack_charging || spooked || d < 9.0 || stalk_secs > 40.0,
                };
                if rush {
                    mind.set(AnimalState::Chase, now);
                    mind.chase_from.get_or_insert(now);
                } else if mind.state != AnimalState::Stalk {
                    mind.set(AnimalState::Stalk, now);
                    mind.placed = false;
                }
            }
            return;
        }
        mind.role = PackRole::None;
        mind.chase_from = None;
        mind.placed = false;
        let hungry =
            mind.hunger > 0.45 && !matches!(mind.state, AnimalState::Rest) || mind.hunger > 0.8;
        if hungry && !resting {
            // Look for prey it can see or smell.
            let mut best: Option<(Entity, f64)> = None;
            for (&e, s) in snaps {
                if !s.species.is_prey() || s.dead {
                    continue;
                }
                let d = s.pos.distance(pos);
                // Sight up close, scent trails further out.
                let reach = match s.species {
                    Species::Deer => SCENT_REACH,
                    Species::Boar => 60.0,
                    _ => 35.0,
                };
                if d > reach {
                    continue;
                }
                let eye = pos + DVec3::Y * 0.7;
                if d < 25.0 && w.world.raycast(eye, s.pos + DVec3::Y * 0.8).is_some() {
                    continue;
                }
                let score = quarry_score(s, d);
                if best.is_none_or(|b| score < b.1) {
                    best = Some((e, score));
                }
            }
            if let Some((prey, _)) = best {
                mind.prey = Some(prey);
                mind.set(AnimalState::Stalk, now);
                return;
            }
        }
    }
    // ---------------------------------------------------------------- calm life
    // Deer and boar bed down at midday and in the dark (`DayPart`); rabbits in the dark;
    // wolves are about at night.
    let bed_time = if species == Species::Fox {
        mind.day.is_some_and(|d| !fox_out(d))
    } else if species == Species::Boar {
        // Boar lie up by day, and are out from dusk till morning.
        crate::sounder::lies_up(mind.day)
    } else if species == Species::Bear {
        // A bear lies up by day and a while in the middle of the night (not just after it left
        // someone).
        let hour = w.weather.as_ref().map_or(10.0, |s| s.time_of_day_h);
        crate::bear::lies_up(hour) && mind.bear.left.is_none()
    } else if species == Species::Wolf {
        // A pack lies up from late morning through the afternoon (least about at midday), and
        // is out from dusk till the morning.
        mind.day
            .is_some_and(|d| matches!(d, DayPart::Midday | DayPart::Afternoon))
    } else if keeps_hours(species) {
        // A stag in the rut hardly lies up.
        mind.day.is_some_and(DayPart::bed_time) && snaps.get(&me).is_none_or(|s| s.rut < 0.3)
    } else {
        // (Rabbits at a warren lie up below.)
        night && species == Species::Rabbit && animal.home.is_none()
    };
    if mind.water.is_none() && species != Species::Wolf {
        mind.water = Some(find_water(home, animal.range * 3.0, &w.ground, &w.water));
    }
    let leader = mates.first().copied().filter(|&l| l != me);
    // The rut: a stag holds his hinds together and takes on his rivals; a hind gives way to
    // him when he turns her back. A horse band: pairs groom, the stallion drives his band
    // from another's.
    if species == Species::Deer && !animal.young {
        if animal.male {
            if rut_life(mind, species, me, pos, snaps, now) {
                return;
            }
        } else if turned_back(mind, me, pos, mates, snaps, now) {
            return;
        }
    }
    // The boar rut: a grown male out of his day bed seeks out a sounder, courts its sows, and
    // takes on another male with it.
    if species == Species::Boar
        && animal.male
        && !animal.young
        && !bed_time
        && rut_life(mind, species, me, pos, snaps, now)
    {
        return;
    }
    if crate::social::bands(species)
        && !animal.young
        && band_life(mind, animal, me, pos, mates, snaps, now)
    {
        return;
    }
    // Mothers and young: the young keep to their own mother (or lie out, and wait for her);
    // a mother goes to her young when it calls or wants her.
    if crate::young::bonds(species) {
        if animal.young {
            if young_life(mind, species, me, pos, mates, snaps, now, w) {
                return;
            }
        } else if !animal.male && mother_life(mind, species, me, pos, mates, snaps, now) {
            return;
        }
    }
    // A bear: it slips away from people; lies up in thick cover; out, it feeds on and on, and
    // a male goes to mark his tree.
    if species == Species::Bear {
        if bed_time {
            mind.bear.mark = None;
            mind.bear.feed = None;
            let near = mind.bear.left.map_or(home, |l| l.0);
            choose_lair(mind, near, pos, None, snaps, w);
        } else if !animal.young && bear_out(mind, animal, pos, home, now, w) {
            return;
        }
    }
    // A sounder: where it lies up by day, and its wallow and rub at night.
    if species == Species::Boar {
        if bed_time {
            mind.wallow = None;
            // A boar in the rut leaves off courting to lie up with the sows.
            if mind.herding.take().is_some() && mind.state == AnimalState::Wander {
                mind.set(AnimalState::Graze, now);
                mind.destination = None;
            }
            choose_lair(mind, home, pos, leader, snaps, w);
        } else if !animal.young && sounder_life(mind, pos, leader, snaps, now, w) {
            return;
        }
    }
    // Red deer: in cover by day, out on open grass from dusk, walking between them in file.
    let home = if species == Species::Deer {
        let (anchor, going) = deer_round(mind, animal, me, pos, home, leader, mates, snaps, now, w);
        if going {
            return;
        }
        anchor.unwrap_or(home)
    } else {
        home
    };
    // A wolf pack between hunts: out at night in single file, marking, howling, greeting.
    if species == Species::Wolf
        && pack_life(mind, animal, me, pos, home, mates, snaps, now, bed_time, w)
    {
        return;
    }
    let herd_center = {
        let mut sum = DVec3::ZERO;
        let mut n = 0.0;
        for m in mates {
            if let Some(s) = snaps.get(m).filter(|s| !s.dead) {
                sum += s.pos;
                n += 1.0;
            }
        }
        if n > 0.0 { sum / n } else { pos }
    };
    // Rough weather: the herd makes for the lee of a wall, a building or a wood; a hot sunny
    // midday, for the shade. Its leader finds the spot, the rest go where it went.
    let penned = snaps.get(&me).is_some_and(|s| s.fold.is_some());
    let weathered = matches!(species, Species::Sheep | Species::Horse | Species::Deer) && !penned;
    let (rough, heat) = w.weather.as_ref().map_or((0.0, 0.0), |s| {
        (crate::shelter::rough(s), crate::shelter::heat(s))
    });
    let lee = rough >= crate::shelter::SEEK_SHELTER;
    if !weathered || !(lee || heat >= crate::shelter::SEEK_SHADE) {
        mind.shelter = None;
    } else {
        let led = leader.and_then(|l| snaps.get(&l)).and_then(|s| s.shelter);
        let stale = mind
            .shelter
            .is_none_or(|(_, at)| now - at > crate::shelter::KEEP_S);
        if led.is_some() && mind.shelter.and_then(|s| s.0) != led {
            mind.shelter = Some((led, now));
        } else if stale && leader.is_none() {
            let (downwind, sun) = w.weather.as_ref().map_or((Vec3::X, Vec3::Y), |s| {
                (crate::shelter::downwind(s), s.sun_direction)
            });
            let (world, ground) = (&*w.world, &*w.ground);
            let spot = crate::shelter::find_spot(
                world,
                herd_center,
                if lee { downwind } else { -sun },
                |p| ground.height(p).unwrap_or(pos.y),
                |p| {
                    if lee {
                        crate::shelter::in_lee(world, p, downwind)
                    } else {
                        crate::shelter::in_shade(world, p, sun)
                    }
                },
            );
            mind.shelter = Some((spot, now));
        } else if stale {
            mind.shelter = Some((led, now));
        }
    }
    let shelter = mind.shelter.and_then(|s| s.0);
    // In it: sheep lie down out of a storm, and all of them lie up in the shade.
    let sheltered = shelter.is_some_and(|s| flat(s - pos).length() < 6.0)
        && (heat >= crate::shelter::SEEK_SHADE
            || species == Species::Sheep && rough >= crate::shelter::LIE_IN_SHELTER);
    // Not lying up out in it, short of the shelter: it goes there first.
    let short = shelter.is_some_and(|s| flat(s - pos).length() > 8.0);
    let resting = mind.state == AnimalState::Rest;
    let should_rest = (bed_time || mind.fatigue > 0.9 || sheltered) && !short;
    if resting {
        if (now < mind.wait_until || bed_time || sheltered) && !short {
            return;
        }
        mind.set(AnimalState::Graze, now);
        mind.wait_until = now + 4.0;
        return;
    }
    // Still drinking, or still on its way somewhere: it finishes first.
    let busy = mind.state == AnimalState::Wander
        || mind.state == AnimalState::Drink && now < mind.wait_until;
    // Deer and boar lie up close together; anything else tired lies down near its herd.
    let lie_up = if bed_time && (keeps_hours(species) || species == Species::Bear) {
        BED_SPREAD
    } else {
        8.0
    };
    // A sounder lies up at its bed.
    let bed_at = mind
        .lair
        .map(|l| l.0)
        .filter(|_| bed_time && matches!(species, Species::Boar | Species::Bear))
        .unwrap_or(herd_center);
    if should_rest && !busy && (pos.distance(bed_at) < lie_up + 0.5 || sheltered) {
        mind.set(AnimalState::Rest, now);
        mind.wait_until = now + 30.0 + 30.0 * mind.random() as f64;
        return;
    }
    // Time to lie up, away from the rest: it joins them first (in their shelter, if they
    // have one).
    if (bed_time || sheltered || short) && !busy && mind.state != AnimalState::Alert {
        let a = mind.random() * TAU;
        let (at, spread) = match shelter {
            Some(s) => (s, crate::shelter::BUNCH_M),
            None => (bed_at, BED_SPREAD as f32),
        };
        let r = spread * (0.3 + 0.5 * mind.random());
        mind.set(AnimalState::Wander, now);
        mind.destination =
            Some(at + DVec3::new(a.cos() as f64 * r as f64, 0.0, a.sin() as f64 * r as f64));
        return;
    }
    match mind.state {
        AnimalState::Wander => {
            // Followers keep up with a leader that moved on.
            if species == Species::Wolf
                && let Some(l) = leader.and_then(|l| snaps.get(&l))
                && l.pos.distance(pos) > 10.0
            {
                let slot = mates.iter().position(|&m| m == me).unwrap_or(0) as f64;
                let side = if (slot as usize).is_multiple_of(2) {
                    1.0
                } else {
                    -1.0
                };
                let back = -l.vel.normalize_or_zero().as_dvec3();
                let off = back * (2.0 + slot) + DVec3::new(-back.z, 0.0, back.x) * side * 1.5;
                mind.destination = Some(l.pos + off);
            }
            if mind.destination.is_none() {
                mind.set(AnimalState::Graze, now);
            }
        }
        AnimalState::Drink | AnimalState::Graze | AnimalState::Alert | AnimalState::Feed => {
            if mind.state == AnimalState::Drink && now >= mind.wait_until {
                mind.thirst = 0.0;
            }
            if now < mind.wait_until && mind.state != AnimalState::Alert {
                // Now and then a small step while grazing (a rooting boar shuffles on often).
                let (mut often, step) = if species == Species::Boar {
                    (0.12, 1.4)
                } else {
                    (0.04, 1.5)
                };
                // Standing its back to a gale, it hardly moves.
                if weathered && w.weather.as_deref().is_some_and(crate::shelter::turns_tail) {
                    often *= 0.2;
                }
                if mind.state == AnimalState::Graze
                    && mind.destination.is_none()
                    && mind.random() < often
                {
                    let a = mind.random() * TAU;
                    let mut dir =
                        lean_to_wear(w.wear.as_deref(), pos, Vec3::new(a.cos(), 0.0, a.sin()));
                    // Not on out past its range (a penned sheep stays in its fold).
                    let off = flat(pos - home);
                    if off.length() > animal.range && dir.dot(off) > 0.0 {
                        dir = -dir;
                    }
                    mind.destination = Some(pos + dir.as_dvec3() * step);
                }
                return;
            }
            // Having looked up at a gunshot, it moves off from it.
            if let Some((at, when)) = mind.wary {
                if now - when < WARY_SECS {
                    let away = flat(pos - at).normalize_or(Vec3::X);
                    let dir = Quat::from_rotation_y((mind.random() - 0.5) * 0.6) * away;
                    mind.set(AnimalState::Wander, now);
                    mind.destination = Some(pos + (dir * WARY_DIST as f32).as_dvec3());
                    return;
                }
                mind.wary = None;
            }
            // Pick where to go next.
            let dest = if mind.thirst > 0.75
                && let Some(Some(water)) = mind.water
            {
                // Down to the water: its own place along the bank, facing the water, its
                // muzzle's reach back from the edge.
                let toward = flat(water - home).normalize_or(Vec3::X);
                let along = Vec3::new(-toward.z, 0.0, toward.x);
                let slot = mates.iter().position(|&m| m == me).unwrap_or(0) as f32;
                let gap = if species == Species::Deer { 1.3 } else { 1.0 };
                let off = (slot - (mates.len().max(1) - 1) as f32 * 0.5) * gap
                    + 0.3 * (mind.random() - 0.5);
                let near = water + (along * off).as_dvec3();
                let reach = drink_reach(species, animal.young);
                mind.drink_at = Some(
                    shore(near, toward, &w.ground, &w.water)
                        .map(|(edge, face)| (edge - face.as_dvec3() * reach, face))
                        .unwrap_or((water - toward.as_dvec3() * reach, toward)),
                );
                mind.drink_at.map_or(water, |d| d.0)
            } else if species == Species::Wolf
                && let Some(l) = leader.and_then(|l| snaps.get(&l)).map(|s| s.pos)
            {
                let a = mind.random() * TAU;
                l + DVec3::new(a.cos() as f64 * 4.0, 0.0, a.sin() as f64 * 4.0)
            } else {
                // Stay with the herd, inside the home range (or bunched in its shelter); a
                // young one at its mother's side.
                let mum = mind
                    .mother
                    .and_then(|m| snaps.get(&m))
                    .filter(|s| !s.dead && animal.young)
                    .map(|s| s.pos);
                let anchor = if let Some(m) = mum {
                    m
                } else if let Some(s) = shelter {
                    s
                } else if mates.len() > 1 {
                    herd_center.lerp(home, 0.3)
                } else {
                    home
                };
                let spread = match species {
                    _ if mum.is_some() => crate::young::follow_m(species) * 0.6,
                    _ if shelter.is_some() => crate::shelter::BUNCH_M,
                    Species::Rabbit => 5.0,
                    Species::Wolf => animal.range * 0.6,
                    // Piglets keep close to the sounder.
                    Species::Boar if animal.young => 4.0,
                    _ => 9.0,
                };
                let a = mind.random() * TAU;
                let r = spread * mind.random().sqrt();
                // (Not under its mother's feet.)
                let r = if mum.is_some() { r.max(1.0) } else { r };
                let mut p =
                    anchor + DVec3::new(a.cos() as f64 * r as f64, 0.0, a.sin() as f64 * r as f64);
                let off = p - home;
                if shelter.is_none() && off.length() > animal.range as f64 {
                    p = home + off.normalize() * animal.range as f64;
                }
                // Set off a little toward a worn path, if one is near.
                let go = flat(p - pos);
                if go.length() > 0.5 {
                    let dir = lean_to_wear(w.wear.as_deref(), pos, go.normalize());
                    p = pos + (dir * go.length()).as_dvec3();
                }
                p
            };
            mind.set(AnimalState::Wander, now);
            mind.destination = Some(dest);
        }
        _ => {
            mind.set(AnimalState::Graze, now);
            mind.wait_until = now + 3.0;
        }
    }
}

/// Turn a grazing or wandering animal's heading `dir` a little toward worn ground: it
/// compares the wear a few meters ahead to its left and right and turns up to `WEAR_LEAN`
/// toward the more worn side, so game trails form and get used, while herds still spread
/// out to graze. Unchanged without wear.
fn lean_to_wear(wear: Option<&GroundWear>, pos: DVec3, dir: Vec3) -> Vec3 {
    const WEAR_LEAN: f32 = 0.3;
    let Some(wear) = wear else {
        return dir;
    };
    let at = |turn: f32| {
        let d = Quat::from_rotation_y(turn) * dir;
        wear.wear(pos + d.as_dvec3() * 3.0)
    };
    // Positive: the side a positive turn faces is more worn.
    let pull = at(0.5) - at(-0.5);
    if pull.abs() < 0.02 {
        return dir;
    }
    Quat::from_rotation_y(pull.clamp(-1.0, 1.0) * WEAR_LEAN) * dir
}

/// Find the water's edge nearest `home`: walk rings outward until a sample is under water,
/// then step back to dry land.
fn find_water(home: DVec3, max: f32, ground: &Ground, water: &Water) -> Option<DVec3> {
    let wet = |p: DVec3| {
        let g = ground.height(p).unwrap_or(p.y);
        water
            .sample(DVec3::new(p.x, g, p.z))
            .is_some_and(|s| s.surface_height > g + 0.15)
    };
    let mut r = 6.0;
    while r <= max.max(6.0) {
        for k in 0..16 {
            let a = k as f64 / 16.0 * std::f64::consts::TAU;
            let dir = DVec3::new(a.cos(), 0.0, a.sin());
            let p = home + dir * r as f64;
            if wet(p) {
                let mut q = p;
                for _ in 0..(r as usize + 2) {
                    q -= dir;
                    if !wet(q) {
                        q.y = ground.height(q).unwrap_or(home.y);
                        return Some(q);
                    }
                }
            }
        }
        r += 6.0;
    }
    None
}

/// The water's edge from `near`, looking along `toward`: where the bank meets the water to a
/// few centimetres, and the way to the water there, square on to the bank.
fn shore(near: DVec3, toward: Vec3, ground: &Ground, water: &Water) -> Option<(DVec3, Vec3)> {
    let wet = |p: DVec3| {
        let g = ground.height(p).unwrap_or(p.y);
        water
            .sample(DVec3::new(p.x, g, p.z))
            .is_some_and(|s| s.surface_height > g + 0.15)
    };
    let dir = toward.as_dvec3();
    // Step from 4 m back to 8 m on for the first wet ground after dry.
    let mut dry = near - dir * 4.0;
    if wet(dry) {
        return None;
    }
    let mut t = -4.0;
    while t < 8.0 {
        t += 0.25;
        let p = near + dir * t;
        if wet(p) {
            // Halve the step down to a few centimetres.
            let mut wet_at = p;
            for _ in 0..4 {
                let mid = (dry + wet_at) * 0.5;
                if wet(mid) {
                    wet_at = mid;
                } else {
                    dry = mid;
                }
            }
            let mut edge = (dry + wet_at) * 0.5;
            edge.y = ground.height(dry).unwrap_or(near.y);
            // Square on to the bank: toward the water all round it.
            let mut face = Vec3::ZERO;
            for k in 0..16 {
                let a = k as f32 / 16.0 * TAU;
                let d = Vec3::new(a.cos(), 0.0, a.sin());
                if wet(edge + d.as_dvec3() * 1.5) {
                    face += d;
                }
            }
            return Some((edge, face.normalize_or(toward)));
        }
        dry = p;
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn walk_to(
    pos: DVec3,
    dest: DVec3,
    speed: f32,
    nav: &mut NavAgent,
    w: &mut AnimalWorld,
    now: f64,
    replans: &mut u32,
    out: &mut MoveIntent,
) -> bool {
    let flat = DVec2::new(dest.x - pos.x, dest.z - pos.z).length();
    if flat < 0.8 {
        nav.clear();
        return true;
    }
    let stale = nav.goal.is_none_or(|g| g.distance(dest) > 1.5)
        || (nav.path.is_empty() && flat > 1.0)
        || (nav.status == Some(PathStatus::Partial) && now - nav.planned_at > 3.0);
    if stale && *replans < 6 {
        *replans += 1;
        let heat = &w.heat;
        let mut ctx = w
            .grid
            .ctx(&w.world, &w.ground, &w.water)
            .worn(w.wear.as_deref());
        let mut cost = |p: DVec3| {
            let h = heat.sample(p + DVec3::Y * 0.5);
            if h > 120.0 {
                f32::INFINITY
            } else {
                (h / 20.0).max(0.0)
            }
        };
        let status = ctx.find_path(pos, dest, &mut cost, &mut nav.path);
        nav.status = Some(status);
        nav.goal = Some(dest);
        nav.planned_at = now;
        if status == PathStatus::Failed {
            nav.path.clear();
            nav.path.push(dest);
        }
        if status == PathStatus::Partial && nav.path.len() <= 1 {
            // Can't get closer: give up on this spot.
            nav.clear();
            return true;
        }
    }
    if let Some(wp) = nav.next_waypoint(pos, 0.6) {
        let d = Vec3::new((wp.x - pos.x) as f32, 0.0, (wp.z - pos.z) as f32);
        let len = d.length();
        if len > 1e-3 {
            out.direction = d / len * speed;
            out.look = Some(d / len);
        }
    }
    false
}

/// What running with its herd adds to a fleeing animal's course: it runs the way its fleeing
/// mates run and is drawn back to the middle of the herd (deer from 3 m out, harder the
/// further out; the rest from 6 m), and deer keep a little apart close up. A deer the pack is
/// running down (`singled`) is cut off from its herd: no pull to the middle and no running
/// with the others, only keeping clear of them, so it runs its own line from the wolves.
fn with_herd(
    deer: bool,
    singled: bool,
    me: Entity,
    pos: DVec3,
    mates: &[Entity],
    snaps: &HashMap<Entity, Snap>,
) -> Vec3 {
    let mut align = Vec3::ZERO;
    let mut center = DVec3::ZERO;
    let mut apart = Vec3::ZERO;
    let mut n = 0.0;
    for m in mates {
        let Some(s) = snaps.get(m) else { continue };
        if s.dead || s.pos.distance(pos) > 25.0 {
            continue;
        }
        if s.state == AnimalState::Flee && *m != me {
            align += s.flee_dir;
        }
        let off = flat(pos - s.pos);
        if deer && off.length() > 1e-3 && off.length() < 1.6 {
            apart += off.normalize() * (1.6 - off.length());
        }
        center += s.pos;
        n += 1.0;
    }
    if singled {
        return apart;
    }
    let mut dir = apart + align.normalize_or_zero() * if deer { 1.1 } else { 0.8 };
    if n > 1.0 {
        let to_center = flat(center / n - pos);
        let far = to_center.length();
        if deer && far > 3.0 {
            dir += to_center.normalize() * (0.5 + 0.2 * (far - 3.0)).min(1.6);
        } else if far > 6.0 {
            dir += to_center.normalize() * 0.5;
        }
    }
    dir
}

#[allow(clippy::too_many_arguments)]
fn flee_direction(
    mind: &mut AnimalMind,
    me: Entity,
    species: Species,
    pos: DVec3,
    home: DVec3,
    range: f32,
    motor: &NpcMotor,
    mates: &[Entity],
    snaps: &HashMap<Entity, Snap>,
    now: f64,
    w: &AnimalWorld,
) -> Vec3 {
    let mut dir = Vec3::ZERO;
    if let Some(away) = mind.escape {
        dir += away * 2.0;
    } else if let Some(tp) = mind.threat_pos {
        let away = Vec3::new((pos.x - tp.x) as f32, 0.0, (pos.z - tp.z) as f32);
        if away.length() > 0.1 {
            dir += away.normalize() * 2.0;
        }
    }
    // A deer runs from the wolf at its heels above all (one running alongside it, it leaves
    // to the rest of its flight).
    let deer = species == Species::Deer;
    let course = mind.flee_dir;
    let heels = mind
        .pursuer
        .filter(|&(at, d)| course.length_squared() < 0.1 || flat(at - pos).dot(course) < -0.5 * d);
    if deer && let Some((at, d)) = heels.filter(|p| p.1 < 15.0) {
        let away = flat(pos - at);
        if away.length() > 0.1 {
            dir += away.normalize() * 2.0 * (1.0 - d / 15.0);
        }
    }
    if mind.flee_dir.length_squared() > 0.1 {
        dir += mind.flee_dir * 1.2;
    }
    // Run with the herd, unless the pack is running it down.
    dir += with_herd(deer, deer && mind.pursuer.is_some(), me, pos, mates, snaps);
    // Hard: for its cover above all (picked away from the threat).
    if let Some(r) = mind.refuge {
        let to = flat(r - pos);
        if to.length() > 0.3 {
            dir += to.normalize() * 5.0;
        }
    }
    // Don't run off the map: past twice the home range, curve back.
    let off = pos - home;
    let excess = off.length() as f32 - range * 2.0;
    if excess > 0.0 {
        dir -= off.normalize().as_vec3() * (excess / range).min(2.0) * 2.0;
    }
    dir.y = 0.0;
    let mut dir = dir.normalize_or(Vec3::X);
    // The course it holds (and its mates follow), before any jink.
    mind.flee_dir = dir;
    // Rabbits zig-zag; a deer cuts from side to side at sharp angles once a wolf is close
    // behind it.
    let jinks = Instinct::Jink.allowed(mind.tier);
    if species == Species::Rabbit && jinks && mind.refuge.is_none() {
        if now >= mind.next_zig {
            mind.zig = if mind.zig > 0.0 { -1.0 } else { 1.0 };
            mind.next_zig = now + 0.35 + 0.4 * mind.random() as f64;
        }
        dir = Quat::from_rotation_y(mind.zig * 0.6) * dir;
    } else if deer && jinks && heels.is_some_and(|p| p.1 < ZIGZAG_RANGE) {
        if now >= mind.next_zig {
            // Cuts the other way each time, unless that would take it at a wolf running out
            // on that side (a flanker): then it cuts away from it again.
            let toward = |side: f32| {
                let cut = Quat::from_rotation_y(side * 0.9) * dir;
                let mut sum = 0.0;
                for s in snaps.values() {
                    let off = flat(s.pos - pos);
                    let d = off.length();
                    if s.species == Species::Wolf && !s.dead && d > 0.1 && d < 15.0 {
                        sum += cut.dot(off / d).max(0.0) * (1.0 - d / 15.0);
                    }
                }
                sum
            };
            let next = if mind.zig > 0.0 { -1.0 } else { 1.0 };
            mind.zig = if toward(next) > toward(-next) + 0.3 {
                -next
            } else {
                next
            };
            mind.next_zig = now + 0.45 + 0.25 * mind.random() as f64;
        }
        dir = Quat::from_rotation_y(mind.zig * 0.9) * dir;
    }
    // Steer around walls, deep water and fire.
    let blocked = |d: Vec3| {
        [2.0f32, 4.5].iter().any(|&k| {
            let p = pos + (d * k).as_dvec3();
            let foot = w.ground.height(p).unwrap_or(pos.y);
            w.world.blocked_at(
                DVec3::new(p.x, pos.y.max(foot), p.z),
                motor.radius + 0.2,
                motor.height.min(1.2),
                None,
            ) || w.water.submersion(DVec3::new(p.x, foot, p.z)) > 0.5
                || w.heat.sample(p + DVec3::Y * 0.5) > 60.0
        })
    };
    if blocked(dir) {
        let side = if mind.random() < 0.5 { 1.0 } else { -1.0 };
        for k in 1..=5 {
            for s in [side, -side] {
                let cand = Quat::from_rotation_y(s * k as f32 * 0.5) * dir;
                if !blocked(cand) {
                    mind.flee_dir = cand;
                    return cand;
                }
            }
        }
        // No way out.
        mind.cornered_at = Some(now);
    }
    dir
}

/// How fast (0..1) a fleeing herd animal at `pos`, heading `dir`, runs to keep the herd
/// together: easing off when out ahead of the rest.
fn herd_pace(
    me: Entity,
    pos: DVec3,
    dir: Vec3,
    mates: &[Entity],
    snaps: &HashMap<Entity, Snap>,
) -> f32 {
    let (mut sum, mut n) = (DVec3::ZERO, 0.0);
    for m in mates {
        if let Some(s) = snaps
            .get(m)
            .filter(|s| !s.dead && *m != me && s.pos.distance(pos) < 25.0)
        {
            sum += s.pos;
            n += 1.0;
        }
    }
    if n < 1.0 {
        return 1.0;
    }
    let ahead = flat(pos - sum / n).dot(dir);
    (1.0 - 0.08 * (ahead - 2.0).max(0.0)).max(0.7)
}

/// A boar turns on what threatens it when it is cornered (its flight finds no way out, or the
/// threat is on top of it) or wounded, and a sow when her young are close by. It keeps on at
/// the threat until its tusks strike (or the threat gets away, or it runs out of steam), then
/// breaks off and runs for a moment before it may turn again. True when that decided what it
/// does.
#[allow(clippy::too_many_arguments)]
fn boar_fights(
    mind: &mut AnimalMind,
    animal: &Animal,
    me: Entity,
    pos: DVec3,
    mates: &[Entity],
    snaps: &HashMap<Entity, Snap>,
    now: f64,
    w: &AnimalWorld,
) -> bool {
    // Fire always means flight: a boar does not turn to fight in the flames (and leaves off
    // a charge that runs into them).
    if w.heat.sample(pos + DVec3::Y * 0.5) > 40.0 {
        return false;
    }
    let foe = boar_foe(mind, now, w);
    let target = foe.map(|f| f.1);
    let flat = |p: DVec3| DVec2::new(p.x - pos.x, p.z - pos.z).length() as f32;
    // Hurt close by, by something it can't find (gone, or no one at all): it stands its
    // ground facing where the blow came from, crest up, scenting for it, rather than charging
    // at nothing; then it carries on as its senses tell it.
    let hurt_at = mind.wounded.map(|(at, _, _)| at);
    let unseen = foe.is_some_and(|f| f.0.is_none()) && target.is_some_and(|p| flat(p) < 20.0);
    if unseen && hurt_at.is_some_and(|at| now - at < SEARCH_SECS) {
        if mind.state != AnimalState::Alert {
            mind.set(AnimalState::Alert, now);
        }
        mind.wait_until = mind.wait_until.max(now + 1.0);
        return true;
    }
    // Extreme: whatever comes near its young, it charges, wherever it is itself.
    if Instinct::GuardYoung.allowed(mind.tier)
        && mind.state != AnimalState::Charge
        && now >= mind.rally_at
        && let Some(g) = guard_target(me, pos, mates, snaps, w)
    {
        mind.guard = Some((g, now));
        mind.set(AnimalState::Charge, now);
        return true;
    }
    // Ringed on all sides, it stands at bay, facing them, between short rushes.
    let ringed = mind.ringed_at.is_some_and(|t| now - t < 1.0);
    if ringed && mind.state == AnimalState::Alert && now < mind.rally_at {
        return true;
    }
    if mind.state == AnimalState::Charge {
        let struck = mind
            .slashed_at
            .is_some_and(|t| t >= mind.since && now - t > 0.35);
        let rush = if ringed { 1.5 } else { 6.0 };
        if !struck
            && now - mind.since < rush
            && foe.is_some_and(|f| f.0.is_some() && flat(f.1) < 25.0)
        {
            return true;
        }
        if ringed {
            mind.guard = None;
            mind.set(AnimalState::Alert, now);
            mind.wait_until = now + 1.0;
            mind.rally_at = now + 0.8 + 0.6 * mind.random() as f64;
            return true;
        }
        // Away for a moment.
        mind.guard = None;
        mind.set(AnimalState::Flee, now);
        mind.flee_until = now + 2.0 + mind.random() as f64;
        mind.rally_at = now + 2.5 + 1.5 * mind.random() as f64;
        if let Some(p) = target.or(mind.threat_pos) {
            let away = Vec3::new((pos.x - p.x) as f32, 0.0, (pos.z - p.z) as f32);
            if away.length() > 0.1 {
                mind.flee_dir = away.normalize();
            }
        }
        return true;
    }
    if mind.danger < 0.5 || now < mind.rally_at {
        return false;
    }
    // Something real to turn on: what just hurt it, or a threat it senses now.
    let wounded = mind.wounded.is_some_and(|(at, _, _)| now - at < WOUND_SECS);
    let Some((Some(_), at, _)) = foe else {
        return false;
    };
    let d = flat(at);
    let cornered = d < 3.0 || (mind.cornered_at.is_some_and(|t| now - t < 1.0) && d < 12.0);
    let young = !animal.male
        && mates.iter().any(|m| {
            *m != me
                && snaps
                    .get(m)
                    .is_some_and(|s| s.young && !s.dead && s.pos.distance(pos) < 12.0)
        });
    if cornered || (wounded && d < 20.0) || (young && d < 14.0) {
        mind.set(AnimalState::Charge, now);
        return true;
    }
    false
}

/// Extreme boars: the threat nearest any of its sounder's young, if one is within
/// [`GUARD_RANGE`] of them (and they within [`GUARD_REACH`] of it).
fn guard_target(
    me: Entity,
    pos: DVec3,
    mates: &[Entity],
    snaps: &HashMap<Entity, Snap>,
    w: &AnimalWorld,
) -> Option<Entity> {
    let mut best: Option<(Entity, f64)> = None;
    for m in mates {
        let Some(y) = snaps
            .get(m)
            .filter(|s| *m != me && s.young && !s.dead && s.pos.distance(pos) < GUARD_REACH as f64)
        else {
            continue;
        };
        for p in &w.seen.list {
            if p.faction == Faction::PREY || snaps.get(&p.entity).is_some_and(|o| o.dead) {
                continue;
            }
            let d = DVec2::new(p.position.x - y.pos.x, p.position.z - y.pos.z).length();
            if d < GUARD_RANGE as f64 && best.is_none_or(|b| d < b.1) {
                best = Some((p.entity, d));
            }
        }
    }
    best.map(|b| b.0)
}

/// How long a boar remembers who hurt it, and turns on them (s).
const WOUND_SECS: f64 = 15.0;
/// How long a boar hurt by something it can't find stands looking for it (s).
const SEARCH_SECS: f64 = 4.0;

/// A fawn lying out: still and flat however near something comes, until it is all but
/// trodden on; up to meet its mother when she comes to it.
fn fawn_lying(
    mind: &mut AnimalMind,
    pos: DVec3,
    snaps: &HashMap<Entity, Snap>,
    now: f64,
    danger_at: Option<DVec3>,
) {
    use crate::young as y;
    let close = danger_at
        .or(mind.threat_pos)
        .map_or(f32::MAX, |t| flat(t - pos).length());
    let hurt = mind.wounded.is_some_and(|(at, _, _)| now - at < 1.0);
    if close < y::FLUSH_M || hurt {
        mind.bed = None;
        mind.set(AnimalState::Flee, now);
        if let Some(at) = danger_at.or(mind.threat_pos) {
            let away = flat(pos - at);
            if away.length() > 0.1 {
                mind.flee_dir = away.normalize();
            }
        }
        mind.flee_until = now + 4.0;
        return;
    }
    let mum = mind.mother.and_then(|m| snaps.get(&m)).filter(|s| !s.dead);
    let up = match mum {
        // Its mother gone, it gets up and keeps with the herd.
        None => true,
        Some(m) => {
            y::contact(mind.day, now, mind.visit_phase)
                && flat(m.pos - pos).length() < y::MEET_M
                && m.state != AnimalState::Flee
        }
    };
    if up {
        mind.bed = None;
        mind.set(AnimalState::Graze, now);
        mind.wait_until = now;
    }
}

/// A young one's day by its mother: it lies out (a fawn) between her visits, keeps to her
/// side, calls for her when it has lost her, and races with the other lambs in the evening.
/// True when it has its orders.
#[allow(clippy::too_many_arguments)]
fn young_life(
    mind: &mut AnimalMind,
    species: Species,
    me: Entity,
    pos: DVec3,
    mates: &[Entity],
    snaps: &HashMap<Entity, Snap>,
    now: f64,
    w: &AnimalWorld,
) -> bool {
    use crate::young as y;
    // Its mother: the nearest grown female of its kind in its herd.
    if mind
        .mother
        .is_none_or(|m| snaps.get(&m).is_none_or(|s| s.dead))
    {
        mind.mother = mates
            .iter()
            .filter_map(|&m| snaps.get(&m).map(|s| (m, s)))
            .filter(|(m, s)| *m != me && s.species == species && !s.young && !s.male && !s.dead)
            .min_by(|a, b| {
                a.1.pos
                    .distance_squared(pos)
                    .total_cmp(&b.1.pos.distance_squared(pos))
            })
            .map(|(m, _)| m);
        mind.visit_phase = crate::vigilance::roll(pos, 0.0, 31) as f64 * y::VISIT_EVERY_S;
    }
    let Some(mum) = mind.mother.and_then(|m| snaps.get(&m)) else {
        return false;
    };
    if mum.state == AnimalState::Flee {
        return false;
    }
    let d = flat(mum.pos - pos).length();
    // Down at the water with her, it drinks too.
    let at_water = matches!(mind.water, Some(Some(water)) if flat(water - mum.pos).length() < 20.0);
    if mind.state == AnimalState::Drink
        || mum.state == AnimalState::Drink && d < 12.0
        || mind.thirst > 0.75 && at_water
    {
        return false;
    }
    // A fawn lies out between its mother's visits, somewhere new each time, in what cover
    // there is.
    if y::hides(species) && !y::contact(mind.day, now, mind.visit_phase) {
        let bed = match mind.bed {
            Some(b) => b,
            None => {
                let a0 = crate::vigilance::roll(pos, now, 32) as f64 * std::f64::consts::TAU;
                let r = y::BED_M.0
                    + (y::BED_M.1 - y::BED_M.0) * crate::vigilance::roll(pos, now, 33) as f64;
                let b = (0..6)
                    .map(|k| y::out(mum.pos, a0 + k as f64 * 1.047, r))
                    .max_by_key(|p| cover_round(&w.world, *p))
                    .unwrap_or(mum.pos);
                mind.bed = Some(b);
                b
            }
        };
        if flat(bed - pos).length() > 1.0 {
            if mind.state != AnimalState::Wander || mind.destination != Some(bed) {
                mind.set(AnimalState::Wander, now);
                mind.destination = Some(bed);
                mind.pace = 0.0;
            }
        } else {
            mind.set(AnimalState::Hide, now);
            mind.threat_pos = None;
        }
        return true;
    }
    mind.bed = None;
    // Racing with the other lambs, out and back to its mother.
    if let Some(until) = mind.race {
        if now < until && mind.state == AnimalState::Wander && mind.destination.is_some() {
            return true;
        }
        mind.race = None;
        if now < until {
            mind.set(AnimalState::Wander, now);
            mind.destination = Some(mum.pos);
            mind.pace = y::RACE_PACE;
            return true;
        }
    }
    if y::races(species, mind.day) && d < y::follow_m(species) * 1.5 {
        // Off with the others when one near it sets off; now and then the first to go.
        let joins = mates.iter().filter_map(|m| snaps.get(m)).find_map(|s| {
            s.race_to
                .filter(|_| s.young && s.pos.distance(pos) < y::RACE_JOIN_M)
                .map(|to| (to, s.pos))
        });
        let think = 0.22;
        let to = if let Some((to, at)) = joins {
            Some(to + (pos - at) * 0.5)
        } else if mates
            .iter()
            .filter_map(|m| snaps.get(m))
            .any(|s| s.young && !s.dead && s.pos.distance(pos) < y::RACE_JOIN_M && s.pos != pos)
            && crate::vigilance::roll(pos, now, 34) < think / y::RACE_EVERY_S
        {
            let a = crate::vigilance::roll(pos, now, 35) as f64 * std::f64::consts::TAU;
            let r = y::RACE_M.0
                + (y::RACE_M.1 - y::RACE_M.0) * crate::vigilance::roll(pos, now, 36) as f64;
            Some(y::out(mum.pos, a, r))
        } else {
            None
        };
        if let Some(to) = to {
            mind.race = Some(now + y::RACE_S);
            mind.set(AnimalState::Wander, now);
            mind.destination = Some(to);
            mind.pace = y::RACE_PACE;
            return true;
        }
    }
    // At its mother's side: on after her when she moves off, trotting if she is far ahead,
    // and calling if it has lost her.
    if d > y::follow_m(species) {
        // Each at its own place by her: its own side, its own way back.
        let side =
            if own(mind, 37) < 0.5 { -1.0 } else { 1.0 } * (1.0 + 1.0 * own(mind, 39) as f64);
        let behind = 1.0 + 1.2 * own(mind, 40) as f64;
        let back = -mum.vel.normalize_or_zero().as_dvec3();
        let to = mum.pos + back * behind + DVec3::new(-back.z, 0.0, back.x) * side;
        if mind.state != AnimalState::Wander
            || mind.destination.is_none_or(|p| p.distance(to) > 2.0)
        {
            mind.set(AnimalState::Wander, now);
            mind.destination = Some(to);
        }
        mind.pace = if d > y::TROT_M { 0.75 } else { 0.0 };
        if d > y::CALL_M && now >= mind.called + y::CALL_EVERY_S.0 {
            let gap = y::CALL_EVERY_S.1 - y::CALL_EVERY_S.0;
            if crate::vigilance::roll(pos, now, 38) as f64 * gap < 0.25 {
                mind.say = Some((y::call(species), 0.5));
                mind.called = now;
            }
        }
        return true;
    }
    false
}

/// A mother goes to her young when it calls for her (calling back), and to a fawn lying out
/// when it is time to go to it. True when she has her orders.
#[allow(clippy::too_many_arguments)]
fn mother_life(
    mind: &mut AnimalMind,
    species: Species,
    me: Entity,
    pos: DVec3,
    mates: &[Entity],
    snaps: &HashMap<Entity, Snap>,
    now: f64,
) -> bool {
    use crate::young as y;
    let mine = || {
        mates
            .iter()
            .filter(move |&&m| m != me)
            .filter_map(|m| snaps.get(m))
            .filter(move |s| s.mother == Some(me) && !s.dead)
            .map(|s| (s, flat(s.pos - pos).length()))
    };
    let Some((s, d)) = mine()
        .filter(|(s, _)| s.wants || s.calling)
        .min_by(|a, b| a.1.total_cmp(&b.1))
    else {
        // Between her visits she keeps away from where her fawn lies, so as not to lead
        // anything to it.
        if let Some((s, d)) = mine()
            .filter(|(s, _)| s.state == AnimalState::Hide)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            && d < y::KEEP_OFF_M
            && mind.state != AnimalState::Wander
        {
            let away = flat(pos - s.pos).normalize_or(Vec3::X).as_dvec3();
            mind.set(AnimalState::Wander, now);
            mind.destination = Some(s.pos + away * (y::KEEP_OFF_M as f64 + 12.0));
            mind.pace = 0.0;
            return true;
        }
        return false;
    };
    let near = if s.wants {
        y::MEET_M * 0.4
    } else {
        y::follow_m(species)
    };
    if d < near || d > y::HEAR_M {
        return false;
    }
    if s.calling && now - mind.called > 2.0 {
        mind.say = Some((y::call(species), 0.4));
        mind.called = now;
    }
    let to = s.pos + flat(pos - s.pos).normalize_or_zero().as_dvec3() * 1.2;
    if mind.state != AnimalState::Wander || mind.destination.is_none_or(|p| p.distance(to) > 2.0) {
        mind.set(AnimalState::Wander, now);
        mind.destination = Some(to);
        mind.pace = if s.calling { 0.6 } else { 0.0 };
    }
    true
}

/// A rutting stag: he roars, takes on a rival that comes near, and goes out round a hind that
/// strays to turn her back to the others. True when he has his orders.
fn rut_life(
    mind: &mut AnimalMind,
    species: Species,
    me: Entity,
    pos: DVec3,
    snaps: &HashMap<Entity, Snap>,
    now: f64,
) -> bool {
    use crate::social::{self as so, Stage};
    let Some(my) = snaps.get(&me) else {
        return false;
    };
    let ways = so::ways(species);
    let boar = species == Species::Boar;
    let rut = my.rut;
    if rut <= 0.0 {
        mind.contest = None;
        mind.herding = None;
        if boar {
            mind.harem = None;
        }
        return false;
    }
    let die = |k: u64| crate::vigilance::roll(pos, now, k);
    // He roars, in bouts, most from dusk to dawn; fast, roaring at a rival; not while walking
    // with him or locked with him.
    let stage = mind.contest.map(|c| c.stage);
    let roaring = matches!(
        stage,
        None | Some(Stage::Approach | Stage::Roar | Stage::Close)
    );
    if boar {
        // A boar champs his jaws at a rival standing off or strutting beside him; courting a
        // sow, he grunts his song.
        let champing = matches!(stage, Some(Stage::Roar | Stage::Walk));
        let courting = stage.is_none() && mind.herding.is_some();
        if now >= mind.next_roar && (champing || courting) {
            mind.say = Some(if champing {
                ("jaw_pop", 0.6)
            } else {
                ("grunt", 0.5)
            });
            mind.roared = now;
            let (lo, hi) = if champing { so::CHAMP_S } else { so::GRUNT_S };
            mind.next_roar = now + lo + (hi - lo) * die(61) as f64;
        }
    } else if now >= mind.next_roar {
        let rate = so::roars_per_min(rut, mind.day, stage.is_some());
        if mind.next_roar > 0.0 && roaring && rate > 0.0 {
            mind.say = Some(("roar", 0.9));
            mind.roared = now;
        }
        let mean = if rate > 0.0 { 60.0 / rate as f64 } else { 30.0 };
        mind.next_roar = now + mean * (0.5 + die(61) as f64);
    }
    // A contest under way.
    if let Some(mut c) = mind.contest {
        let rival = snaps
            .get(&c.rival)
            .filter(|r| !r.dead && r.state != AnimalState::Flee);
        let Some(r) = rival else {
            mind.contest = None;
            return false;
        };
        if !c.lead {
            // The challenger leads: this one follows his stage.
            match r.contest {
                Some((rc, age)) if rc.rival == me => {
                    if rc.stage != c.stage {
                        c.since = now - age;
                    }
                    c.stage = rc.stage;
                    c.mid = rc.mid;
                    c.axis = rc.axis;
                    c.leg = rc.leg;
                    c.loser = rc.loser;
                }
                _ => {
                    mind.contest = None;
                    return false;
                }
            }
        } else if now - c.began > so::CONTEST_MAX_S {
            mind.contest = None;
            return false;
        }
        let to = flat(r.pos - pos);
        let d = to.length() as f64;
        let toward = to.normalize_or(my.facing);
        let span = |(lo, hi): (f64, f64), k: u64| lo + (hi - lo) * die(k) as f64;
        let stronger = |margin: f32| -> Option<Entity> {
            let m = my.vigour - r.vigour;
            if m.abs() < margin {
                None
            } else if m > 0.0 {
                Some(c.rival)
            } else {
                Some(me)
            }
        };
        if c.lead {
            let next = match c.stage {
                Stage::Approach if d < ways.stand_off_m + 5.0 => {
                    c.until = now + span(ways.stand_off_s, 62);
                    Some(Stage::Roar)
                }
                Stage::Roar if now >= c.until => match stronger(so::YIELD_ROAR) {
                    Some(loser) => {
                        c.loser = Some(loser);
                        c.until = now + so::CHASE_S;
                        Some(Stage::Over)
                    }
                    None => Some(Stage::Close),
                },
                Stage::Close if d < ways.walk_gap_m + 2.5 => {
                    c.mid = (pos + r.pos) * 0.5;
                    c.axis = Vec3::new(-toward.z, 0.0, toward.x);
                    c.leg = 0;
                    c.until = now + span(ways.walk_s, 63);
                    Some(Stage::Walk)
                }
                Stage::Walk if now >= c.until => match stronger(so::YIELD_WALK) {
                    Some(loser) => {
                        c.loser = Some(loser);
                        c.until = now + so::CHASE_S;
                        Some(Stage::Over)
                    }
                    None => {
                        c.until = now + span(ways.clash_s, 64);
                        Some(Stage::Clash)
                    }
                },
                Stage::Walk => {
                    // On along the line, the pair turning together at its ends.
                    let mine = so::walk_spot_by(&ways, c.mid, c.axis, c.leg, true);
                    let theirs = so::walk_spot_by(&ways, c.mid, c.axis, c.leg, false);
                    if flat(mine - pos).length() < 1.2 && flat(theirs - r.pos).length() < 1.8 {
                        c.leg += 1;
                    }
                    None
                }
                Stage::Clash if now >= c.until => {
                    // The stronger mostly wins the shoving, not always.
                    let mine = my.vigour + 0.25 * die(65);
                    let theirs = r.vigour + 0.25 * die(66);
                    c.loser = Some(if mine >= theirs { c.rival } else { me });
                    c.until = now + so::CHASE_S;
                    Some(Stage::Over)
                }
                Stage::Over if now >= c.until => {
                    mind.contest = None;
                    return false;
                }
                _ => None,
            };
            if let Some(n) = next {
                c.stage = n;
                c.since = now;
            }
        }
        mind.contest = Some(c);
        match c.stage {
            Stage::Approach => {
                let spot = r.pos - toward.as_dvec3() * ways.stand_off_m;
                if mind.state != AnimalState::Wander
                    || mind.destination.is_none_or(|p| p.distance(spot) > 3.0)
                {
                    mind.set(AnimalState::Wander, now);
                    mind.destination = Some(spot);
                    mind.pace = 0.0;
                }
                if !c.lead {
                    stand(mind, now, toward);
                }
            }
            Stage::Roar => stand(mind, now, toward),
            Stage::Close => {
                if c.lead {
                    let side = Vec3::new(-toward.z, 0.0, toward.x).as_dvec3();
                    go(mind, now, r.pos + side * ways.walk_gap_m, 0.0);
                } else {
                    stand(mind, now, toward);
                }
            }
            Stage::Walk => {
                let spot = so::walk_spot_by(&ways, c.mid, c.axis, c.leg, c.lead);
                if flat(spot - pos).length() > 0.8 {
                    go(mind, now, spot, 0.0);
                } else {
                    // At the end, he waits for the other there, side on to him.
                    let ahead =
                        flat(so::walk_spot_by(&ways, c.mid, c.axis, c.leg + 1, c.lead) - pos);
                    stand(mind, now, ahead.normalize_or(toward));
                    mind.head_up = false;
                }
            }
            Stage::Clash => {
                // Turned to each other, they come together head down; antlers locked, they
                // shove back and forth, the pair swaying together.
                stand(mind, now, toward);
                mind.head_up = false;
                let gap = (d - ways.clash_m) as f32;
                mind.shove = if d > ways.clash_m + 0.4 {
                    gap.clamp(0.0, 0.5)
                } else if d < ways.clash_m - 0.3 {
                    // Too close (boar turning from their strut): back off a step first.
                    gap.clamp(-0.6, 0.0)
                } else {
                    let sway = ((now - c.since) * 1.7).sin() as f32 * 0.4;
                    if c.lead { sway } else { -sway }
                } + gap.clamp(-0.3, 0.3) * 0.5;
            }
            Stage::Over => {
                if c.loser == Some(me) {
                    // Beaten: he runs off, and keeps out of it a while.
                    if mind.beaten < now {
                        mind.beaten = now + so::BEATEN_S;
                        mind.next_roar = now + so::BEATEN_S * 0.2;
                    }
                    mind.beaten_by = Some(c.rival);
                    mind.harem = None;
                    let away = (-toward).as_dvec3();
                    go(mind, now, r.pos + away * ways.beaten_m, 1.0);
                } else if now - c.since < so::CHASE_S {
                    // The winner chases him off, and takes over his hinds (a boar stays with
                    // the sounder both were with).
                    if !boar && r.herd.is_some() && r.herd != my.herd {
                        mind.harem = r.herd;
                    }
                    go(
                        mind,
                        now,
                        r.pos + flat(r.pos - pos).normalize_or_zero().as_dvec3() * 4.0,
                        0.8,
                    );
                } else {
                    stand(mind, now, toward);
                }
            }
        }
        return true;
    }
    // Challenged: another stag comes at him.
    if let Some((&e, _)) = snaps.iter().find(|(_, s)| {
        s.contest
            .is_some_and(|(c, _)| c.rival == me && c.lead && c.stage != Stage::Over)
    }) {
        mind.contest = Some(Contest {
            rival: e,
            lead: false,
            stage: Stage::Approach,
            since: now,
            began: now,
            until: now,
            mid: pos,
            axis: Vec3::X,
            leg: 0,
            loser: None,
        });
        mind.next_roar = mind.next_roar.min(now + 1.0);
        return true;
    }
    // A rival near, not in a contest already: the one holding fewer hinds takes the other on.
    let hinds = |herd: Option<u32>, at: DVec3| {
        snaps
            .values()
            .filter(|s| {
                herd.is_some()
                    && s.herd == herd
                    && s.species == species
                    && !s.male
                    && !s.young
                    && !s.dead
                    && s.pos.distance(at) < 40.0
            })
            .count()
    };
    if now >= mind.beaten {
        let mine = hinds(mind.harem.or(my.herd), pos);
        let rival = snaps
            .iter()
            .filter(|&(&e, s)| {
                e != me
                    && s.rut > 0.0
                    && s.species == species
                    && !s.dead
                    && s.contest.is_none()
                    && !s.beaten
                    && s.state != AnimalState::Flee
                    && (s.herd.is_none() || s.herd != my.herd)
                    && s.pos.distance(pos) < ways.rival_m
            })
            .min_by(|a, b| a.1.pos.distance(pos).total_cmp(&b.1.pos.distance(pos)));
        if let Some((&e, r)) = rival {
            let theirs = hinds(r.harem.or(r.herd), r.pos);
            let lead = mine < theirs || mine == theirs && (pos.x, pos.z) < (r.pos.x, r.pos.z);
            if lead {
                mind.contest = Some(Contest {
                    rival: e,
                    lead: true,
                    stage: Stage::Approach,
                    since: now,
                    began: now,
                    until: now,
                    mid: pos,
                    axis: Vec3::X,
                    leg: 0,
                    loser: None,
                });
                return true;
            }
        }
    }
    // Beaten, he keeps away from the stag that beat him, and from the hinds he lost.
    mind.herding = None;
    if now < mind.beaten {
        if let Some(w) = mind.beaten_by.and_then(|w| snaps.get(&w))
            && flat(w.pos - pos).length() < ways.beaten_m as f32
        {
            let away = flat(pos - w.pos).normalize_or(Vec3::X).as_dvec3();
            let brisk = if flat(w.pos - pos).length() < 30.0 {
                0.45
            } else {
                0.0
            };
            go(mind, now, w.pos + away * (ways.beaten_m + 10.0), brisk);
            return true;
        }
        return false;
    }
    mind.beaten_by = None;
    if boar {
        return tusker_courts(mind, me, pos, snaps, now);
    }
    // His hinds (his own herd's, or those he took from a stag he beat): he keeps with them, and
    // goes out round the one furthest off from the rest, to turn her back.
    let held = mind.harem.or(my.herd);
    let hinds: Vec<(Entity, DVec3)> = snaps
        .iter()
        .filter(|&(&m, s)| {
            m != me
                && held.is_some()
                && s.herd == held
                && s.species == species
                && !s.male
                && !s.young
                && !s.dead
        })
        .map(|(&m, s)| (m, s.pos))
        .collect();
    if hinds.is_empty() {
        mind.harem = None;
    }
    if mind.harem.is_some() && !hinds.is_empty() {
        let center = hinds.iter().map(|h| h.1).sum::<DVec3>() / hinds.len() as f64;
        if flat(center - pos).length() > 20.0 {
            go(
                mind,
                now,
                center + flat(pos - center).normalize_or_zero().as_dvec3() * 8.0,
                0.0,
            );
            return true;
        }
    }
    if hinds.len() >= 2 {
        let center = hinds.iter().map(|h| h.1).sum::<DVec3>() / hinds.len() as f64;
        let (h, at) = hinds
            .iter()
            .copied()
            .max_by(|a, b| a.1.distance(center).total_cmp(&b.1.distance(center)))
            .unwrap_or((me, pos));
        let out = flat(at - center);
        if out.length() as f64 > so::HAREM_M {
            mind.herding = Some(h);
            let spot = at + out.normalize().as_dvec3() * so::HERD_BEYOND_M;
            go(mind, now, spot, 0.6);
            return true;
        }
    }
    // He hardly eats in the rut: more often he stands with his head up.
    if mind.state == AnimalState::Graze && !mind.head_up && die(67) < 0.25 * rut {
        mind.head_up = true;
        mind.scan_from = now;
        mind.scan_until = now + 4.0 + 8.0 * die(68) as f64;
    }
    false
}

/// A boar in the rut: he finds a sounder and keeps with it, going from sow to sow, nosing at
/// each one's flank and shoulder (and grunting, [`rut_life`]). True when he has his orders.
fn tusker_courts(
    mind: &mut AnimalMind,
    me: Entity,
    pos: DVec3,
    snaps: &HashMap<Entity, Snap>,
    now: f64,
) -> bool {
    use crate::social as so;
    let sow = |s: &Snap| s.species == Species::Boar && !s.male && !s.young && !s.dead;
    let held = mind.harem;
    let sows: Vec<(Entity, &Snap)> = snaps
        .iter()
        .filter(|&(&e, s)| e != me && held.is_some() && s.herd == held && sow(s))
        .map(|(&e, s)| (e, s))
        .collect();
    if sows.is_empty() {
        // Find a sounder: the nearest sow's, within reach.
        mind.harem = snaps
            .values()
            .filter(|s| sow(s) && s.herd.is_some() && s.pos.distance(pos) < so::SOUNDER_SEEK_M)
            .min_by(|a, b| a.pos.distance(pos).total_cmp(&b.pos.distance(pos)))
            .and_then(|s| s.herd);
        mind.herding = None;
        let Some(s) = mind.harem else {
            return false;
        };
        let at = snaps
            .values()
            .filter(|m| m.herd == Some(s) && sow(m))
            .map(|m| m.pos)
            .min_by(|a, b| a.distance(pos).total_cmp(&b.distance(pos)))
            .unwrap_or(pos);
        go(mind, now, leg_toward(pos, at), 0.0);
        return true;
    }
    // The sow he is with: he keeps to one a while, then goes on to the next.
    let keep = mind
        .herding
        .filter(|h| now < mind.court_until && sows.iter().any(|s| s.0 == *h));
    let (h, s) = match keep {
        Some(h) => sows.iter().copied().find(|s| s.0 == h).unwrap(),
        None => {
            let die = crate::vigilance::roll(pos, now, 71);
            let pick = sows
                .iter()
                .copied()
                .filter(|s| Some(s.0) != mind.herding || sows.len() == 1)
                .min_by(|a, b| {
                    let d = |s: &Snap| s.pos.distance(pos) * (1.0 + s.seed as f64 * die as f64);
                    d(a.1).total_cmp(&d(b.1))
                })
                .unwrap_or(sows[0]);
            let (lo, hi) = so::COURT_S;
            mind.court_until = now + lo + (hi - lo) * crate::vigilance::roll(pos, now, 72) as f64;
            pick
        }
    };
    mind.herding = Some(h);
    // His snout at her flank, on whichever side he is.
    let across = Vec3::new(-s.facing.z, 0.0, s.facing.x).as_dvec3();
    let side = if (pos - s.pos).dot(across) >= 0.0 {
        1.0
    } else {
        -1.0
    };
    let spot = s.pos + across * side * so::NOSE_SIDE_M - s.facing.as_dvec3() * 0.2;
    let to = flat(spot - pos).length();
    if to > 1.0 {
        go(
            mind,
            now,
            leg_toward(pos, spot),
            if to > 12.0 { 0.45 } else { 0.0 },
        );
    } else {
        let at = flat(s.pos + s.facing.as_dvec3() * 0.4 - pos);
        stand(mind, now, at.normalize_or(s.facing));
        mind.head_up = false;
    }
    true
}

/// A bear out of its den that hears or sees someone coming: most leave, quietly and well
/// before the person sees them, from further off when up than lying, and go a good way off to
/// stay up a while there and lie up near it after. True when it has its orders.
#[allow(clippy::too_many_arguments)]
fn bear_wary(
    mind: &mut AnimalMind,
    animal: &Animal,
    me: Entity,
    pos: DVec3,
    now: f64,
    snaps: &HashMap<Entity, Snap>,
    w: &mut AnimalWorld,
) -> bool {
    use crate::bear as b;
    // On its way off: on until it is there, then up a while.
    if let Some((to, until)) = mind.bear.left {
        if until.is_infinite() {
            if flat(to - pos).length() > 3.0 {
                go(mind, now, leg_toward(pos, to), 0.0);
                return true;
            }
            mind.bear.left = Some((to, now + b::UP_AFTER_S));
        } else if now >= until {
            mind.bear.left = None;
        }
        return false;
    }
    let s = mind.seed.unwrap_or(0.5) as f64;
    let die = |k: u64| crate::vigilance::roll(DVec3::new(s * 9973.0, 0.0, 0.0), 0.0, k);
    if animal.young || die(80) >= b::LEAVES {
        return false;
    }
    let resting = mind.state == AnimalState::Rest;
    let reach = b::leave_m(resting, [die(81), die(82), die(83)]) as f64;
    let mut near = Vec::new();
    w.seen.near(pos, reach, &mut near);
    let eye = pos + DVec3::Y * 1.0;
    let someone = near
        .iter()
        .map(|&i| &w.seen.list[i as usize])
        .filter(|p| {
            p.entity != me
                && !snaps.contains_key(&p.entity)
                && p.faction != Faction::PREY
                && p.faction != Faction::PREDATOR
                && Some(p.entity) != mind.bear.from
        })
        .filter(|p| {
            let d = flat(p.position - pos).length() as f64;
            // It hears someone walking; someone standing still it has to see.
            d < reach
                && (matches!(
                    p.mode,
                    LocomotionMode::Walk
                        | LocomotionMode::Run
                        | LocomotionMode::Sprint
                        | LocomotionMode::Dash
                ) || d < 30.0 && w.world.raycast(eye, p.position + DVec3::Y * 1.2).is_none())
        })
        .min_by(|a, c| {
            a.position
                .distance(pos)
                .total_cmp(&c.position.distance(pos))
        })
        .map(|p| (p.entity, p.position));
    let Some((who, at)) = someone else {
        return false;
    };
    let away = flat(pos - at).normalize_or(Vec3::X).as_dvec3();
    let to = pos + away * b::LEAVE_GO_M;
    mind.bear.left = Some((to, f64::INFINITY));
    mind.bear.from = Some(who);
    mind.bear.mark = None;
    mind.bear.feed = None;
    mind.lair = None;
    go(mind, now, leg_toward(pos, to), 0.0);
    true
}

/// A bear up and about: a grown one goes to mark its tree on most nights (a male; a female
/// hardly ever), and otherwise feeds on from spot to spot, tearing open stumps for ants in
/// spring and summer, among the berries from August. True when it has its orders.
fn bear_out(
    mind: &mut AnimalMind,
    animal: &Animal,
    pos: DVec3,
    home: DVec3,
    now: f64,
    w: &AnimalWorld,
) -> bool {
    use crate::bear::{self as b, MarkStage};
    let (doy, hour) = w
        .weather
        .as_ref()
        .map_or((172.0, 22.0), |s| (s.day_of_year, s.time_of_day_h));
    let roll = |k: u64, at: f64| crate::vigilance::roll(home, at, k);
    let mut scratch = Vec::new();
    // Marking: once a night it may go to its tree.
    let night = crate::sounder::night_of(doy, hour);
    if mind.bear.mark.is_none() && mind.bear.went != Some(night) {
        if roll(91, night as f64) >= b::mark_chance(animal.male, doy) {
            mind.bear.went = Some(night);
        } else {
            if mind.bear.tree.is_none() {
                mind.bear.tree =
                    crate::sounder::nearest_trunk(&w.world, home, b::TREE_REACH_M, &mut scratch);
            }
            // (No tree round it, it looks again later in the night.)
            if let Some((t, r)) = mind.bear.tree {
                mind.bear.went = Some(night);
                let dir = flat(pos - t).normalize_or(Vec3::X).as_dvec3();
                let start = t + dir * (b::STEP_M + r);
                mind.bear.mark = Some((MarkStage::Going, f64::INFINITY, start));
            }
        }
    }
    if let (Some((stage, until, start)), Some((t, r))) = (mind.bear.mark, mind.bear.tree) {
        let dir = flat(start - t).normalize_or(Vec3::X).as_dvec3();
        let nose = t + dir * (r + 1.05);
        let u3 = |k: u64| [roll(k, now), roll(k + 1, now), roll(k + 2, now)];
        match stage {
            MarkStage::Going => {
                if flat(start - pos).length() > 1.0 {
                    go(mind, now, leg_toward(pos, start), 0.0);
                } else {
                    mind.bear.mark = Some((MarkStage::Step, until, start));
                }
            }
            MarkStage::Step => {
                if flat(nose - pos).length() > 1.0 {
                    go(mind, now, nose, 0.0);
                } else {
                    mind.bear.mark = Some((MarkStage::Sniff, now + b::sniff_s(u3(93)), start));
                }
            }
            MarkStage::Sniff => {
                // Its nose to the bark, head down.
                if now >= until {
                    // (It steps in close to the trunk first: its rub's time starts there.)
                    mind.bear.mark = Some((MarkStage::Rub, f64::INFINITY, start));
                    stand(mind, now, flat(t - pos).normalize_or(-dir.as_vec3()));
                    mind.shove = 0.35;
                    return true;
                }
                if mind.state != AnimalState::Graze || mind.destination.is_some() {
                    mind.set(AnimalState::Graze, now);
                    mind.destination = None;
                }
                mind.wait_until = now + 2.0;
                mind.head_up = false;
            }
            MarkStage::Rub => {
                // (Which way out from the trunk it is now.)
                let out = flat(pos - t).normalize_or(dir.as_vec3());
                if until.is_infinite() {
                    // Stepping in close to the trunk, facing it.
                    if flat(pos - t).length() as f64 - r > b::RUB_BACK_M + 0.15 {
                        stand(mind, now, -out);
                        mind.shove = 0.35;
                        return true;
                    }
                    mind.bear.mark = Some((MarkStage::Rub, now + b::rub_s(u3(96)), start));
                } else if now >= until {
                    mind.bear.mark = None;
                    return false;
                }
                // It turns its back to the trunk and rears up on its hind legs, rubbing up and
                // down against it.
                stand(mind, now, out);
            }
        }
        return true;
    }
    // Feeding: at its spot until it has done there, then on to the next.
    if let Some((at, until, _)) = mind.bear.feed
        && now < until
    {
        if flat(at - pos).length() > 1.2 && mind.state == AnimalState::Wander {
            go(mind, now, at, 0.0);
        } else {
            // Tearing at the stump (it came up facing it), or nose down in the berries or the
            // ground.
            if mind.state != AnimalState::Graze || mind.destination.is_some() {
                mind.set(AnimalState::Graze, now);
                mind.destination = None;
            }
            mind.wait_until = now + 2.0;
            mind.head_up = false;
        }
        return true;
    }
    let food = b::food(doy);
    let ((near, far), (short, long)) = b::forage_step(food);
    let stray = flat(pos - home).length() as f64;
    let ang = if stray > animal.range as f64 * 1.5 {
        let back = flat(home - pos);
        back.z.atan2(back.x) as f64 + (roll(97, now) as f64 - 0.5) * 1.5
    } else {
        roll(97, now) as f64 * std::f64::consts::TAU
    };
    let dist = near + (far - near) * roll(98, now) as f64;
    let mut at = pos + DVec3::new(ang.cos() * dist, 0.0, ang.sin() * dist);
    let mut stump = None;
    if food == b::Food::Ants
        && let Some((c, r)) = crate::sounder::nearest_trunk(&w.world, at, b::STUMP_M, &mut scratch)
    {
        let side = flat(pos - c).normalize_or(Vec3::X).as_dvec3();
        at = c + side * (r + 1.05);
        stump = Some(c);
    }
    let dwell = short + (long - short) * roll(99, now) as f64;
    mind.bear.feed = Some((at, now + dist / 0.8 + dwell, stump));
    go(mind, now, at, 0.0);
    true
}

/// Toward `to` from `pos`, a leg of at most [`LEG_M`] at a time (paths are found only so far).
fn leg_toward(pos: DVec3, to: DVec3) -> DVec3 {
    let d = flat(to - pos).as_dvec3();
    if d.length() <= LEG_M {
        to
    } else {
        pos + d.normalize() * LEG_M
    }
}
const LEG_M: f64 = 40.0;

/// A hind her stag has come round to turn back: she goes back to the others. True when she
/// has her orders.
fn turned_back(
    mind: &mut AnimalMind,
    me: Entity,
    pos: DVec3,
    mates: &[Entity],
    snaps: &HashMap<Entity, Snap>,
    now: f64,
) -> bool {
    let turning = snaps
        .values()
        .any(|s| s.herding == Some(me) && flat(s.pos - pos).length() < crate::social::GIVE_WAY_M);
    if !turning {
        return false;
    }
    let (sum, n) = mates
        .iter()
        .filter(|&&m| m != me)
        .filter_map(|m| snaps.get(m))
        .filter(|s| s.species == Species::Deer && !s.male && !s.young && !s.dead)
        .fold((DVec3::ZERO, 0.0), |(a, n), s| (a + s.pos, n + 1.0));
    if n < 1.0 {
        return false;
    }
    let center = sum / n;
    let to = center + flat(pos - center).normalize_or_zero().as_dvec3() * 4.0;
    go(mind, now, to, 0.45);
    true
}

/// A horse in its band: it grooms with its partner now and then, by day at grass; a stallion
/// drives his band off from another band's stallion, and his mares move off ahead of him.
/// True when it has its orders.
fn band_life(
    mind: &mut AnimalMind,
    animal: &Animal,
    me: Entity,
    pos: DVec3,
    mates: &[Entity],
    snaps: &HashMap<Entity, Snap>,
    now: f64,
) -> bool {
    use crate::social as so;
    let Some(my) = snaps.get(&me) else {
        return false;
    };
    let species = animal.species;
    let die = |k: u64| crate::vigilance::roll(pos, now, k);
    let band: Vec<(Entity, &Snap)> = mates
        .iter()
        .filter_map(|&m| snaps.get(&m).map(|s| (m, s)))
        .filter(|(_, s)| s.species == species && !s.young && !s.dead)
        .collect();
    // The stallion: another band's stallion near his mares, he drives them off from him.
    let was_driving = mind.driving.take();
    if animal.male && my.herd.is_some() {
        let mares: Vec<DVec3> = band
            .iter()
            .filter(|(m, s)| *m != me && !s.male)
            .map(|(_, s)| s.pos)
            .collect();
        if !mares.is_empty() {
            let center = mares.iter().sum::<DVec3>() / mares.len() as f64;
            let rival = snaps
                .values()
                .filter(|s| {
                    s.species == species
                        && s.male
                        && !s.young
                        && !s.dead
                        && s.herd.is_some()
                        && s.herd != my.herd
                        && s.pos.distance(center) < so::RIVAL_BAND_M
                })
                .min_by(|a, b| a.pos.distance(center).total_cmp(&b.pos.distance(center)));
            if let Some(r) = rival {
                if was_driving.is_none() {
                    // He squeals at the other stallion as he goes to drive his mares off.
                    mind.say = Some(("squeal", 0.9));
                }
                mind.driving = Some(r.pos);
                mind.groom = None;
                // Behind his mares, on the side toward the other stallion.
                let spread = mares
                    .iter()
                    .map(|m| flat(*m - center).length() as f64)
                    .fold(0.0, f64::max);
                let toward = flat(r.pos - center).normalize_or(Vec3::X).as_dvec3();
                go(
                    mind,
                    now,
                    center + toward * (spread + so::DRIVE_BEHIND_M),
                    so::DRIVE_PACE,
                );
                return true;
            }
        }
    }
    // A mare her stallion is driving: she moves off ahead of him.
    if let Some(from) = band
        .iter()
        .filter(|(m, s)| *m != me && s.male && flat(s.pos - pos).length() < so::DRIVEN_M)
        .find_map(|(_, s)| s.driving)
    {
        mind.groom = None;
        let away = flat(pos - from).normalize_or(Vec3::X).as_dvec3();
        if mind.state != AnimalState::Wander
            || mind
                .destination
                .is_none_or(|p| flat(p - pos).length() < 4.0)
        {
            go(mind, now, pos + away * so::DRIVE_ON_M, 0.4);
        }
        return true;
    }
    // Its partner: the bands' grown horses paired off by their own dice.
    let mut order: Vec<(Entity, f32)> = band.iter().map(|(m, s)| (*m, s.seed)).collect();
    order.sort_by(|a, b| a.1.total_cmp(&b.1));
    let partner = order
        .iter()
        .position(|(m, _)| *m == me)
        .and_then(|i| order.get(i ^ 1))
        .map(|p| p.0);
    if let Some(g) = mind.groom {
        let p = snaps
            .get(&g.with)
            .filter(|p| !p.dead && p.state != AnimalState::Flee);
        let on = p.is_some_and(|p| {
            if g.lead {
                now < g.until
            } else {
                p.groom == Some((me, true))
            }
        });
        let Some(p) = p.filter(|_| on) else {
            mind.groom = None;
            return false;
        };
        let right = Vec3::new(-p.facing.z, 0.0, p.facing.x);
        let side = if flat(pos - p.pos).dot(right) >= 0.0 {
            1.0
        } else {
            -1.0
        };
        // Shoulder to shoulder, the same way as the other, each turned in to the other's
        // withers.
        let face = if g.lead { p.facing } else { g.face };
        let turn = Quat::from_rotation_y(side * so::GROOM_TURN);
        if g.lead {
            let spot = p.pos
                + (right * side).as_dvec3() * so::GROOM_SIDE_M
                + p.facing.as_dvec3() * so::GROOM_AHEAD_M;
            if flat(spot - pos).length() > 0.8 {
                go(mind, now, spot, 0.0);
                return true;
            }
        }
        let inward = if g.lead { turn } else { turn.inverse() };
        mind.set(AnimalState::Graze, now);
        mind.destination = None;
        mind.wait_until = now + 2.0;
        mind.look = Some(inward * face);
        return true;
    }
    // Asked to groom by its partner: it stands for it.
    if let Some((e, _)) = band
        .iter()
        .find(|(m, s)| *m != me && s.groom == Some((me, true)))
    {
        mind.groom = Some(Groom {
            with: *e,
            lead: false,
            until: f64::MAX,
            face: my.facing,
        });
        return true;
    }
    // Now and then, by day at grass, it goes to groom with its partner.
    let calm = mind.state == AnimalState::Graze
        && !matches!(mind.day, Some(DayPart::Night))
        && mind.danger < 0.2;
    if calm
        && let Some(with) = partner
        && let Some(p) = snaps.get(&with)
        && p.groom.is_none()
        && p.driving.is_none()
        && matches!(p.state, AnimalState::Graze | AnimalState::Wander)
        && p.pos.distance(pos) < so::GROOM_REACH_M
        && die(53) < (0.22 / so::GROOM_EVERY_S) as f32
    {
        mind.groom = Some(Groom {
            with,
            lead: true,
            until: now + so::groom_s(die(54)),
            face: my.facing,
        });
        return true;
    }
    false
}

/// It stands where it is, facing `way`.
fn stand(mind: &mut AnimalMind, now: f64, way: Vec3) {
    if mind.state != AnimalState::Graze || mind.destination.is_some() {
        mind.set(AnimalState::Graze, now);
        mind.destination = None;
    }
    mind.wait_until = now + 2.0;
    mind.look = Some(way);
}

/// It goes to `to`, at `pace` (a share of a run; 0 its walk).
fn go(mind: &mut AnimalMind, now: f64, to: DVec3, pace: f32) {
    if mind.state != AnimalState::Wander || mind.destination.is_none_or(|p| p.distance(to) > 1.0) {
        mind.set(AnimalState::Wander, now);
        mind.destination = Some(to);
    }
    mind.pace = pace;
}

/// A wolf pack between hunts ([`crate::pack`]). By day it lies up together (the usual rest).
/// Out at night its leader takes it on along the roads and tracks where it can, in single
/// file, travelling and resting by turns; the breeding pair mark as they go; it howls together
/// of an evening and now and then answers another pack; one cut off from the rest howls alone
/// as it goes to find them, and greets the leader when it is back.
#[allow(clippy::too_many_arguments)]
fn pack_life(
    mind: &mut AnimalMind,
    animal: &Animal,
    me: Entity,
    pos: DVec3,
    home: DVec3,
    mates: &[Entity],
    snaps: &HashMap<Entity, Snap>,
    now: f64,
    bed_time: bool,
    w: &AnimalWorld,
) -> bool {
    use crate::pack::{self as p, Bout, MarkAct};
    let roll = |k: u64, at: f64| crate::vigilance::roll(pos, at, k);
    let alive = |m: &Entity| snaps.get(m).is_some_and(|s| !s.dead);
    let Some(leader) = mates.iter().copied().find(|m| alive(m)) else {
        return false;
    };
    let (Some(lead), Some(mine)) = (snaps.get(&leader), snaps.get(&me)) else {
        return false;
    };
    let leading = leader == me;
    let n = mates.iter().filter(|m| alive(m)).count();
    // A lone wolf keeps to its own ways; one just come (spawned, or streamed in) looks
    // round for a moment first, as it always has.
    if n < 2 {
        return false;
    }
    if mind.pack.last.is_none() {
        mind.pack.last = Some(pos);
        return false;
    }
    // How far it came since its last think, and whether it has just got up.
    let step = mind
        .pack
        .last
        .map_or(0.0, |l| f64::from(flat(pos - l).length()));
    mind.pack.last = Some(pos);
    let got_up = mind.pack.was_down && mind.state != AnimalState::Rest;
    // (Kept only while it keeps travelling.)
    let travelled = mind.pack.progress.take();
    mind.pack.was_down = mind.state == AnimalState::Rest;
    if bed_time {
        // Lying up through the heat of the day, together (the usual rest).
        let pl = &mut mind.pack;
        (pl.bout, pl.mark, pl.chorus, pl.greet, pl.answer_at) = (None, None, None, None, None);
        (pl.lone, pl.apart_since) = (false, None);
        return false;
    }
    let (doy, hour) = w
        .weather
        .as_ref()
        .map_or((172.0, None), |s| (s.day_of_year, Some(s.time_of_day_h)));
    let face = mine.facing;
    let start_chorus = |mind: &mut AnimalMind| {
        mind.pack.chorus = Some(now + p::chorus_s(n));
        mind.pack.next_howl = now;
        mind.pack.mark = None;
        mind.pack.greet = None;
        stand(mind, now, face);
    };
    // ------------------------------------------------------------ howling together
    if let Some(until) = mind.pack.chorus {
        if now < until {
            // It gathers in with the rest round the leader, stands and howls, a breath every
            // few seconds.
            if !leading {
                let a = mates.iter().position(|&m| m == me).unwrap_or(1) as f64 * 2.4;
                let spot = lead.pos + DVec3::new(a.cos(), 0.0, a.sin()) * 2.6;
                if flat(spot - pos).length() > 1.5 {
                    go(mind, now, spot, p::TROT);
                    return true;
                }
            }
            if now >= mind.pack.next_howl {
                mind.pack.howl_now = true;
                let (a, b) = p::HOWL_EVERY_S;
                mind.pack.next_howl = now + a + (b - a) * f64::from(roll(71, now));
            }
            stand(mind, now, face);
            return true;
        }
        mind.pack.chorus = None;
    }
    // A mate near it has struck up: it joins in.
    if w.settings.howl {
        let joining = mates
            .iter()
            .filter(|&&m| m != me)
            .filter_map(|m| snaps.get(m))
            .filter(|s| !s.dead && s.pos.distance(pos) < p::JOIN_M)
            .filter_map(|s| s.chorus)
            .filter(|&r| r > 3.0)
            .reduce(f64::max);
        if let Some(r) = joining {
            mind.pack.chorus = Some(now + r);
            mind.pack.next_howl = now + 0.5 + 2.5 * f64::from(roll(72, now));
            mind.pack.lone = false;
            mind.pack.mark = None;
            mind.pack.greet = None;
            stand(mind, now, face);
            return true;
        }
    }
    if leading && w.settings.howl {
        // Of an evening (most in late summer), the leader strikes up the pack's chorus.
        if let Some(h) = hour {
            let night = crate::sounder::night_of(doy, h);
            let evening = (p::EVENING_H.0..p::EVENING_H.1).contains(&h);
            if evening && mind.pack.evening != Some(night) {
                mind.pack.evening = Some(night);
                let die = |k| crate::vigilance::roll(home, night as f64, k);
                mind.pack.chorus_h = (die(61) < p::chorus_chance(doy))
                    .then(|| h + (p::EVENING_H.1 - h) * 0.8 * die(62));
            }
            if !evening {
                mind.pack.chorus_h = None;
            }
            if mind.pack.chorus_h.is_some_and(|c| h >= c) {
                mind.pack.chorus_h = None;
                start_chorus(mind);
                return true;
            }
        }
        // Another pack howling within earshot: now and then it answers, half a minute on.
        if mind.pack.answer_at.is_none() && now >= mind.pack.heard_until {
            let heard = snaps.iter().any(|(e, s)| {
                s.species == Species::Wolf
                    && !s.dead
                    && s.howled.is_some_and(|ago| ago < 1.0)
                    && s.pos.distance(pos) < p::HEAR_M
                    && !mates.contains(e)
            });
            if heard {
                mind.pack.heard_until = now + 120.0;
                let chance = p::ANSWERS * (1.0 + 0.1 * (n as f32 - 2.0).max(0.0));
                if roll(73, now) < chance {
                    let (a, b) = p::ANSWER_AFTER_S;
                    mind.pack.answer_at = Some(now + a + (b - a) * f64::from(roll(74, now)));
                }
            }
        }
        if mind.pack.answer_at.is_some_and(|t| now >= t) {
            mind.pack.answer_at = None;
            start_chorus(mind);
            return true;
        }
        // A mate cut off and howling for the pack: it howls back, to bring it in.
        let called = mates
            .iter()
            .filter_map(|m| snaps.get(m))
            .any(|s| s.lone && !s.dead && s.howled.is_some_and(|ago| ago < 1.0));
        if called && now - mind.pack.howled > 10.0 {
            mind.pack.howl_now = true;
        }
        if mind.pack.howl_now || now - mind.pack.howled < 3.0 {
            stand(mind, now, face);
            return true;
        }
    }
    // A rest of its own (after a long chase, say) it sees out.
    if mind.state == AnimalState::Rest && now < mind.wait_until {
        return false;
    }
    // ------------------------------------------------------------ cut off, and back
    let d_lead = f64::from(flat(lead.pos - pos).length());
    if !leading {
        if d_lead > p::APART_M {
            let since = *mind.pack.apart_since.get_or_insert(now);
            if now - since > p::APART_S && !mind.pack.lone {
                mind.pack.lone = true;
                mind.pack.next_howl = now;
            }
        } else if !mind.pack.lone {
            mind.pack.apart_since = None;
        }
        if mind.pack.lone {
            mind.pack.mark = None;
            if d_lead < p::BACK_M * 3.0 {
                // With them again: it goes up to greet the leader.
                mind.pack.lone = false;
                mind.pack.apart_since = None;
                mind.pack.greet = Some((leader, f64::INFINITY));
                mind.pack.greet_from = now;
            } else {
                // It stops to howl now and then, and goes on toward them.
                if now >= mind.pack.next_howl {
                    mind.pack.howl_now = true;
                    let (a, b) = p::LONE_HOWL_S;
                    mind.pack.next_howl = now + a + (b - a) * f64::from(roll(75, now));
                }
                if mind.pack.howl_now || now - mind.pack.howled < 4.0 {
                    stand(mind, now, flat(lead.pos - pos).normalize_or(face));
                } else {
                    go(mind, now, leg_toward(pos, lead.pos), p::TROT * 1.4);
                }
                return true;
            }
        }
        // Up from a rest, it greets the leader as often as not.
        if got_up && mind.pack.greet.is_none() && d_lead < 40.0 && roll(76, now) < 0.5 {
            mind.pack.greet = Some((leader, f64::INFINITY));
            mind.pack.greet_from = now;
        }
    }
    // ------------------------------------------------------------ greeting the leader
    if let Some((who, until)) = mind.pack.greet {
        match snaps.get(&who).filter(|s| !s.dead) {
            Some(t) if now < until => {
                // Low, up to its muzzle, a little to one side (the others to the other).
                let slot = mates.iter().position(|&m| m == me).unwrap_or(1);
                let side = if slot.is_multiple_of(2) { 0.45 } else { -0.45 };
                let tf = t.facing.as_dvec3();
                let muzzle = t.pos + tf * p::MUZZLE_M + DVec3::new(-tf.z, 0.0, tf.x) * side;
                let up_to = flat(t.pos - pos).normalize_or(face);
                if until.is_infinite() {
                    if flat(muzzle - pos).length() > 0.75 {
                        // (It gives up if it cannot get there.)
                        if now - mind.pack.greet_from > 25.0 {
                            mind.pack.greet = None;
                        } else {
                            // Trotting up, then low and slow the last few meters.
                            let near = flat(muzzle - pos).length() < 5.0;
                            go(mind, now, muzzle, if near { 0.22 } else { p::TROT * 1.3 });
                        }
                        return true;
                    }
                    let (a, b) = p::GREET_S;
                    mind.pack.greet = Some((who, now + a + (b - a) * f64::from(roll(77, now))));
                }
                stand(mind, now, up_to);
                return true;
            }
            Some(_) => {
                mind.pack.greet = None;
                // Now and then the reunion ends in a chorus.
                if w.settings.howl && roll(78, now) < p::REUNION_CHORUS {
                    start_chorus(mind);
                    return true;
                }
            }
            None => mind.pack.greet = None,
        }
    }
    // The leader stands for the one greeting it.
    if leading
        && mind.state != AnimalState::Rest
        && mates.iter().any(|m| {
            snaps
                .get(m)
                .is_some_and(|s| s.greeting == Some(me) && s.pos.distance(pos) < 40.0)
        })
    {
        stand(mind, now, face);
        return true;
    }
    // ------------------------------------------------------------ scent marking
    if let Some((act, until)) = mind.pack.mark {
        if now >= until {
            let next = match act {
                MarkAct::Sniff if animal.male => Some(MarkAct::Leg),
                MarkAct::Sniff => Some(MarkAct::Squat),
                MarkAct::Leg | MarkAct::Squat => {
                    mind.pack.marks += 1;
                    Some(MarkAct::Scratch)
                }
                MarkAct::Scratch => None,
            };
            mind.pack.mark = next.map(|a| {
                let s = match a {
                    MarkAct::Sniff => p::SNIFF_S,
                    MarkAct::Leg | MarkAct::Squat => p::LEG_S,
                    MarkAct::Scratch => p::SCRATCH_S,
                };
                (a, now + s)
            });
            mind.pack.since_mark = 0.0;
        }
        if let Some((act, _)) = mind.pack.mark {
            if act == MarkAct::Sniff {
                // Nose to the ground (head down: still, grazing, looking nowhere).
                if mind.state != AnimalState::Graze || mind.destination.is_some() {
                    mind.set(AnimalState::Graze, now);
                    mind.destination = None;
                }
                mind.wait_until = now + 2.0;
            } else {
                stand(mind, now, face);
                if act == MarkAct::Scratch {
                    // Scuffing the ground with its feet, to and fro.
                    mind.shove = if ((now * 3.0) as u64).is_multiple_of(2) {
                        0.35
                    } else {
                        -0.35
                    };
                }
            }
            return true;
        }
    }
    let breeder = !animal.young
        && mates.iter().copied().find(|m| {
            snaps
                .get(m)
                .is_some_and(|s| !s.dead && !s.young && s.male == animal.male)
        }) == Some(me);
    if breeder {
        mind.pack.since_mark += step;
        let travelling = mind.state == AnimalState::Wander && step > 0.05;
        if animal.male && travelling && mind.pack.since_mark > 15.0 {
            // Raised-leg marks along its way: more on the roads, more near its borders.
            let on_road = w
                .roads
                .as_deref()
                .and_then(|r| r.closest(DVec2::new(pos.x, pos.z), 6.0))
                .is_some();
            let mut every = if on_road {
                p::MARK_ROAD_M
            } else {
                p::MARK_BUSH_M
            };
            if f64::from(flat(pos - home).length()) > p::EDGE_SHARE * p::TERRITORY_M {
                every *= 0.5;
            }
            if f64::from(roll(79, now)) < step / every {
                mind.pack.mark = Some((MarkAct::Sniff, now + p::SNIFF_S));
                return true;
            }
        }
        // The she-wolf squats where her mate marks.
        if !animal.male && mind.pack.since_mark > 15.0 {
            let mate = mates.iter().filter_map(|m| snaps.get(m)).find(|s| {
                !s.dead
                    && !s.young
                    && s.male
                    && matches!(s.pack_mark, Some(MarkAct::Sniff | MarkAct::Leg))
                    && s.pos.distance(pos) < p::PAIR_M
            });
            if let Some(m) = mate {
                let spot = m.pos - m.facing.as_dvec3() * 0.9;
                if flat(spot - pos).length() > 1.0 {
                    go(mind, now, spot, p::TROT);
                } else {
                    mind.pack.mark = Some((MarkAct::Sniff, now + p::SNIFF_S * 0.6));
                }
                return true;
            }
        }
    }
    // ------------------------------------------------------------ travelling and resting
    if leading {
        if mind.pack.bout.is_none_or(|b| now >= b.1) {
            let next = match mind.pack.bout {
                Some((Bout::Travel, _)) => Bout::Rest,
                _ => Bout::Travel,
            };
            let (a, b) = if next == Bout::Travel {
                p::TRAVEL_S
            } else {
                p::REST_S
            };
            mind.pack.bout = Some((next, now + a + (b - a) * f64::from(roll(80, now))));
        }
        let Some((bout, until)) = mind.pack.bout else {
            return false;
        };
        if bout == Bout::Rest {
            if mind.state != AnimalState::Rest {
                mind.set(AnimalState::Rest, now);
            }
            mind.wait_until = until;
            return true;
        }
        // (Held up, getting nowhere for a while, it turns back the way it came.)
        let (from, at) = travelled.unwrap_or((pos, now));
        mind.pack.progress = Some((from, at));
        if now - at > 40.0 {
            if flat(pos - from).length() < 15.0 {
                mind.pack.heading = -mind.pack.heading;
                mind.set(AnimalState::Graze, now);
            }
            mind.pack.progress = Some((pos, now));
        }
        if mind.state != AnimalState::Wander || mind.destination.is_none() {
            let goal = travel_leg(mind, pos, home, w.roads.as_deref(), now);
            go(mind, now, goal, p::TROT);
        } else {
            mind.pace = p::TROT;
        }
        return true;
    }
    // Followers: lying up beside a resting leader, or single file behind the one ahead.
    let slot = mates.iter().position(|&m| m == me).unwrap_or(1) as f64;
    if lead.state == AnimalState::Rest {
        if d_lead < 7.0 {
            if mind.state != AnimalState::Rest {
                mind.set(AnimalState::Rest, now);
            }
            mind.wait_until = now + 1.0;
        } else {
            let a = slot * 2.4;
            go(
                mind,
                now,
                lead.pos + DVec3::new(a.cos(), 0.0, a.sin()) * 3.5,
                0.22,
            );
        }
        return true;
    }
    if mind.state == AnimalState::Rest {
        // Up when the leader is.
        mind.set(AnimalState::Graze, now);
    }
    let mut ahead = leader;
    for &m in mates {
        if m == me {
            break;
        }
        if alive(&m) {
            ahead = m;
        }
    }
    let pred = snaps.get(&ahead).unwrap_or(lead);
    let mut spot = pred.pos - pred.facing.as_dvec3() * p::FILE_M;
    // (Its place behind lies past the one ahead, which has turned back: it falls in behind
    // it from this side rather than going round it.)
    if flat(spot - pos).length() > flat(pred.pos - pos).length() {
        spot = pred.pos + flat(pos - pred.pos).normalize_or(Vec3::X).as_dvec3() * p::FILE_M;
    }
    let gap = f64::from(flat(spot - pos).length());
    let moving = lead.vel.length() > 0.4 || pred.vel.length() > 0.4;
    if gap > 0.9 && (moving || gap > 3.0) {
        // (A little quicker the further it has dropped back.)
        let pace = p::TROT * (1.0 + 0.15 * gap as f32).min(1.7);
        go(mind, now, spot, pace);
    } else {
        stand(mind, now, flat(pred.pos - pos).normalize_or(face));
    }
    true
}

/// A red deer herd's day ([`crate::deer`]): where it means to be now (its cover by day, its
/// open grass from dusk), and whether it is walking there (in file behind its leader). `None`
/// where the land has no woods to know, for other deer (roe and chamois keep their old ways),
/// and for a stag in the rut.
#[allow(clippy::too_many_arguments)]
fn deer_round(
    mind: &mut AnimalMind,
    animal: &Animal,
    me: Entity,
    pos: DVec3,
    home: DVec3,
    leader: Option<Entity>,
    mates: &[Entity],
    snaps: &HashMap<Entity, Snap>,
    now: f64,
    w: &AnimalWorld,
) -> (Option<DVec3>, bool) {
    use crate::deer as d;
    if animal.breed.is_some()
        || mind.contest.is_some()
        || mind.herding.is_some()
        || snaps.get(&me).is_none_or(|s| s.rut >= 0.3)
    {
        return (None, false);
    }
    let Some(part) = mind.day else {
        return (None, false);
    };
    // (Only where it knows the woods round it.)
    let woods = |p: DVec3| w.forest.as_deref().and_then(|f| f.sample(p)).is_some();
    let r = d::WOODS_LOOK_M;
    if ![
        home,
        home + DVec3::X * r,
        home - DVec3::X * r,
        home + DVec3::Z * r,
        home - DVec3::Z * r,
    ]
    .into_iter()
    .any(woods)
    {
        return (None, false);
    }
    choose_lair(mind, home, pos, leader, snaps, w);
    let Some((cover, _)) = mind.lair else {
        return (None, false);
    };
    let anchor = if d::out(part) {
        choose_field(mind, animal, cover, leader, snaps, w);
        mind.field.map_or(cover, |f| f.0)
    } else {
        cover
    };
    let off = f64::from(flat(anchor - pos).length());
    let far = f64::from(animal.range) + d::COMMUTE_M;
    // (Thirsty, it goes down to water first, if it knows any.)
    let to_water = mind.thirst > 0.75 && matches!(mind.water, Some(Some(_)));
    // (Out in the open by day, or still in the wood at night, it is on the wrong side however
    // near.)
    let canopy = |p: DVec3| {
        w.forest
            .as_deref()
            .and_then(|f| f.sample(p))
            .map_or(0.0, |f| f.density)
    };
    let open = |p: DVec3| canopy(p) <= d::OPEN_MAX;
    let wrong_side = open(pos) != open(anchor) && off > 6.0;
    if (off < far && !wrong_side) || to_water || mind.state == AnimalState::Rest {
        // There: it settles to grazing where it is (not on to the last leg's end).
        if std::mem::take(&mut mind.commuting) && mind.state == AnimalState::Wander {
            mind.destination = None;
        }
        return (Some(anchor), false);
    }
    mind.commuting = true;
    // On its way: behind the one ahead of it, if that one is on its way too and near.
    let alive = |m: &Entity| snaps.get(m).is_some_and(|s| !s.dead);
    let mut ahead = None;
    for &m in mates {
        if m == me {
            break;
        }
        if alive(&m) {
            ahead = Some(m);
        }
    }
    let pred = ahead.and_then(|a| snaps.get(&a)).filter(|s| {
        s.pos.distance(pos) < 60.0
            && f64::from(flat(anchor - s.pos).length()) > f64::from(animal.range)
    });
    let to = if let Some(s) = pred {
        let mut spot = s.pos - s.facing.as_dvec3() * d::FILE_M;
        if flat(spot - pos).length() > flat(s.pos - pos).length() {
            spot = s.pos + flat(pos - s.pos).normalize_or(Vec3::X).as_dvec3() * d::FILE_M;
        }
        spot
    } else {
        leg_toward(pos, anchor)
    };
    if flat(to - pos).length() > 0.9 {
        go(mind, now, to, 0.0);
    }
    (Some(anchor), true)
}

/// A red deer herd's open grass for the night: its leader picks the most open ground near its
/// cover (stags keep theirs well away from any hinds'), once a night; the rest go where it
/// does.
fn choose_field(
    mind: &mut AnimalMind,
    animal: &Animal,
    cover: DVec3,
    leader: Option<Entity>,
    snaps: &HashMap<Entity, Snap>,
    w: &AnimalWorld,
) {
    use crate::deer as d;
    if let Some(l) = leader.and_then(|l| snaps.get(&l)) {
        if let Some(f) = l.field {
            mind.field = Some((f, 0));
        }
        return;
    }
    let (doy, hour) = w
        .weather
        .as_ref()
        .map_or((172.0, 22.0), |s| (s.day_of_year, s.time_of_day_h));
    let night = crate::sounder::night_of(doy, hour);
    if mind.field.is_some_and(|f| f.1 == night) {
        return;
    }
    let stags = animal.male && !animal.young;
    // (Where the hinds are, and where they go out to.)
    let near_hinds = |p: DVec3| {
        snaps.values().any(|s| {
            s.species == Species::Deer
                && !s.male
                && !s.young
                && !s.dead
                && (s.pos.distance(p) < d::STAGS_APART_M
                    || s.field.is_some_and(|f| f.distance(p) < d::STAGS_APART_M))
        })
    };
    let turn = f64::from(crate::vigilance::roll(cover, night as f64, 98)) * TAU as f64;
    let mut best: Option<(DVec3, f32)> = None;
    for &r in &d::FIELD_RINGS_M {
        for k in 0..d::FIELD_LOOKS {
            let a = turn + k as f64 / d::FIELD_LOOKS as f64 * std::f64::consts::TAU;
            let mut p = cover + DVec3::new(a.cos() * r, 0.0, a.sin() * r);
            p.y = w.ground.height(p).unwrap_or(cover.y);
            if w.water
                .sample(p)
                .is_some_and(|s| s.surface_height > p.y + 0.1)
            {
                continue;
            }
            let canopy = w
                .forest
                .as_deref()
                .and_then(|f| f.sample(p))
                .map_or(0.0, |f| f.density);
            if canopy > d::OPEN_MAX {
                continue;
            }
            let mut score = 1.0 - canopy - d::FIELD_PER_100M * (r / 100.0) as f32;
            if stags && near_hinds(p) {
                score -= 1.0;
            }
            if best.is_none_or(|b| score > b.1) {
                best = Some((p, score));
            }
        }
    }
    mind.field = Some((best.map_or(cover, |b| b.0), night));
}

/// Where a pack's leader heads next on its night's travel: on along the road or track it is
/// on (or the one near it, most of the time), turning back at a road's end or its territory's
/// edge; off the roads, on through the woods, bending back toward home near its edge.
fn travel_leg(
    mind: &mut AnimalMind,
    pos: DVec3,
    home: DVec3,
    roads: Option<&crate::roads::NavRoads>,
    now: f64,
) -> DVec3 {
    use crate::pack as p;
    let roll = |k: u64| crate::vigilance::roll(pos, now, k);
    let mut heading = mind.pack.heading;
    if heading.length_squared() < 0.5 {
        let a = roll(81) * TAU;
        heading = Vec3::new(a.cos(), 0.0, a.sin());
    }
    let here = DVec2::new(pos.x, pos.z);
    let home2 = DVec2::new(home.x, home.z);
    // On a road it mostly keeps to it (wolves pick roads several times as readily as the
    // bush); off one, it makes for one near more often than not.
    let road = roads
        .and_then(|r| r.closest(here, p::ROAD_REACH_M).map(|c| (r, c)))
        .filter(|(_, c)| roll(82) < if c.2 < 5.0 { 0.95 } else { 0.9 });
    let goal = if let Some((r, (q, dir, d))) = road {
        let h2 = DVec2::new(f64::from(heading.x), f64::from(heading.z));
        let mut along = if dir.dot(h2) >= 0.0 { dir } else { -dir };
        if d > 5.0 {
            // Onto the road first (a leg at a time: the pathfinder plans short trips).
            let to = leg_toward(pos, DVec3::new(q.x, pos.y, q.y));
            DVec2::new(to.x, to.z)
        } else {
            let snap = |g: DVec2| r.closest(g, 12.0).map_or(g, |c| c.0);
            let mut g = snap(q + along * p::ROAD_LEG_M);
            // A road's end, or out past its borders: it turns back.
            if g.distance(q) < p::ROAD_LEG_M * 0.4 || g.distance(home2) > p::TERRITORY_M {
                along = -along;
                g = snap(q + along * p::ROAD_LEG_M);
            }
            let way = g - q;
            if way.length() > 1.0 {
                along = way.normalize();
            }
            heading = Vec3::new(along.x as f32, 0.0, along.y as f32);
            g
        }
    } else {
        // Through the woods: on, bending a little, and back toward home near its edge.
        let mut h = Quat::from_rotation_y((roll(83) - 0.5) * 1.2) * heading;
        let off = here - home2;
        if off.length() > 0.75 * p::TERRITORY_M {
            let back = Vec3::new(-off.x as f32, 0.0, -off.y as f32).normalize();
            h = h.lerp(back, 0.6).normalize_or(back);
        }
        heading = h;
        here + DVec2::new(f64::from(h.x), f64::from(h.z)) * p::LEG_M
    };
    mind.pack.heading = heading;
    DVec3::new(goal.x, pos.y, goal.y)
}

/// Where a sounder lies up by day: its leader picks the snuggest spot round where it lives
/// (thick wood, a stand of trunks, tall growth; a little snugger is worth going a little
/// further for), and comes back to it day after day, now and then moving on; the rest lie up
/// where their leader does.
fn choose_lair(
    mind: &mut AnimalMind,
    home: DVec3,
    pos: DVec3,
    leader: Option<Entity>,
    snaps: &HashMap<Entity, Snap>,
    w: &AnimalWorld,
) {
    use crate::sounder as so;
    // A follower lies where its leader chose; a boar that joined a sounder in the rut, where
    // its sows lie.
    let joined = mind.harem.and_then(|h| {
        snaps
            .values()
            .find(|s| s.herd == Some(h) && !s.male && s.lair.is_some())
    });
    if let Some(l) = leader.and_then(|l| snaps.get(&l)).or(joined) {
        if let Some(at) = l.lair {
            mind.lair = Some((at, 0));
        }
        return;
    }
    let today = w
        .weather
        .as_ref()
        .map_or(0, |ws| ws.day_of_year.floor() as i64);
    if let Some((at, day)) = mind.lair {
        let move_on = crate::vigilance::roll(at, today as f64, 96) < so::LAIR_MOVES;
        if day == today || !move_on {
            if let Some(l) = mind.lair.as_mut() {
                l.1 = today;
            }
            return;
        }
    }
    let mut trunks = Vec::new();
    let mut score = |p: DVec3| {
        let y = w.ground.height(p).unwrap_or(p.y);
        let p = DVec3::new(p.x, y, p.z);
        if w.water
            .sample(p)
            .is_some_and(|s| s.surface_height > p.y + 0.1)
        {
            return (p, f32::MIN);
        }
        // (Deep in the wood, not at its edge: the thinnest of here and round about.)
        let canopy = [
            DVec3::ZERO,
            DVec3::X * so::DEEP_M,
            -DVec3::X * so::DEEP_M,
            DVec3::Z * so::DEEP_M,
            -DVec3::Z * so::DEEP_M,
        ]
        .into_iter()
        .map(|o| {
            w.forest
                .as_deref()
                .and_then(|f| f.sample(p + o))
                .map_or(0.0, |f| f.density)
        })
        .fold(f32::MAX, f32::min);
        let stand = so::stand_at(&w.world, p, &mut trunks);
        let growth = instinct::grass_at(p, 0.9, &w.obscurance);
        let s =
            so::snug(canopy, stand, growth) - so::SNUG_PER_100M * (flat(p - pos).length() / 100.0);
        (p, s)
    };
    // Round about first, then closer in round the best found.
    let turn = crate::vigilance::roll(home, today as f64, 97) as f64 * std::f64::consts::TAU;
    let mut best = (pos, f32::MIN);
    for (ring, &r) in so::LAIR_RINGS_M.iter().enumerate() {
        let looks = if ring == 0 { 1 } else { so::LAIR_LOOKS };
        for k in 0..looks {
            let a = turn + k as f64 / looks as f64 * std::f64::consts::TAU;
            let c = score(home + DVec3::new(a.cos() * r, 0.0, a.sin() * r));
            if c.1 > best.1 {
                best = c;
            }
        }
    }
    for step in so::LAIR_REFINE_M {
        let around = best.0;
        for k in 0..8 {
            let a = turn + k as f64 / 8.0 * std::f64::consts::TAU;
            let c = score(around + DVec3::new(a.cos() * step, 0.0, a.sin() * step));
            if c.1 > best.1 {
                best = c;
            }
        }
    }
    mind.lair = Some((best.0, today));
}

/// A sounder at night, between its feeding: now and then (more on a hot night) its leader
/// takes it to the water's edge to wallow, each lies in the mud a while, then goes to the
/// nearest tree and rubs the mud off along the bark. True when it has its orders.
fn sounder_life(
    mind: &mut AnimalMind,
    pos: DVec3,
    leader: Option<Entity>,
    snaps: &HashMap<Entity, Snap>,
    now: f64,
    w: &AnimalWorld,
) -> bool {
    use crate::sounder as so;
    if mind.danger >= 0.3 || matches!(mind.state, AnimalState::Flee | AnimalState::Charge) {
        mind.wallow = None;
        return false;
    }
    let die = |k: u64| crate::vigilance::roll(pos, now, k) as f64;
    let span = |(lo, hi): (f64, f64), k: u64| lo + (hi - lo) * die(k);
    let Some(ws) = w.weather.as_deref() else {
        return false;
    };
    let night = so::night_of(ws.day_of_year, ws.time_of_day_h);
    if mind.wallow.is_none() {
        if mind.wallowed == Some(night) || !so::wallow_hours(ws.time_of_day_h) {
            return false;
        }
        let spot = match leader.and_then(|l| snaps.get(&l)) {
            // The rest go where their leader went, each to its own patch of mud.
            Some(l) => {
                let Some(at) = l.wallow_at else {
                    return false;
                };
                let a = f64::from(mind.seed.unwrap_or(0.5)) * std::f64::consts::TAU;
                let r = so::WALLOW_SPREAD_M * (0.4 + 0.6 * die(98));
                at + DVec3::new(a.cos() * r, 0.0, a.sin() * r)
            }
            None => {
                let chance = so::wallow_chance(ws.temperature_c, crate::shelter::heat(ws));
                let home = mind.lair.map_or(pos, |l| l.0);
                if crate::vigilance::roll(home, night as f64, 99) >= chance {
                    mind.wallowed = Some(night);
                    return false;
                }
                let Some(Some(at)) = mind.water else {
                    mind.wallowed = Some(night);
                    return false;
                };
                at
            }
        };
        mind.wallow = Some(Wallow {
            at: spot,
            stage: WallowStage::Going,
            until: now + 600.0,
            tree: None,
        });
    }
    let Some(mut wl) = mind.wallow else {
        return false;
    };
    let done = |mind: &mut AnimalMind| {
        mind.wallow = None;
        mind.wallowed = Some(night);
        mind.set(AnimalState::Graze, now);
        mind.wait_until = now + 4.0;
        false
    };
    // Morning coming on: it leaves the mud.
    let late = !so::wallow_hours(ws.time_of_day_h);
    match wl.stage {
        WallowStage::Going => {
            if now > wl.until || late {
                return done(mind);
            }
            if flat(wl.at - pos).length() < 1.0 {
                wl.stage = WallowStage::In;
                wl.until = now + span(so::WALLOW_S, 100);
                // Down in the mud (audio holds the sound while it lies there).
                mind.say = Some(("wallow", 0.2));
                mind.set(AnimalState::Rest, now);
                mind.destination = None;
            } else {
                go(mind, now, wl.at, 0.0);
            }
        }
        WallowStage::In => {
            if late {
                wl.until = wl.until.min(now + 3.0);
            }
            if now < wl.until {
                if mind.state != AnimalState::Rest {
                    mind.set(AnimalState::Rest, now);
                }
                mind.wait_until = wl.until;
            } else {
                let mut scratch = Vec::new();
                let Some((trunk, r)) =
                    so::nearest_trunk(&w.world, pos, so::RUB_REACH_M, &mut scratch)
                else {
                    return done(mind);
                };
                let out = flat(pos - trunk).normalize_or(Vec3::X);
                let stand = trunk + out.as_dvec3() * (r + so::RUB_OFF_M);
                // Side on to the trunk: along the bark.
                let along = Vec3::new(-out.z, 0.0, out.x);
                wl.tree = Some((DVec3::new(stand.x, pos.y, stand.z), along));
                wl.stage = WallowStage::ToTree;
                wl.until = now + 120.0;
                mind.set(AnimalState::Graze, now);
            }
        }
        WallowStage::ToTree => {
            let Some((stand, _)) = wl.tree else {
                return done(mind);
            };
            if now > wl.until {
                return done(mind);
            }
            if flat(stand - pos).length() < 1.0 {
                wl.stage = WallowStage::Rub;
                wl.until = now + span(so::RUB_S, 101);
                // Rubbing the mud off on the bark (audio holds it while it rubs).
                mind.say = Some(("rub", 0.2));
            } else {
                go(mind, now, stand, 0.0);
            }
        }
        WallowStage::Rub => {
            let Some((_, along)) = wl.tree else {
                return done(mind);
            };
            if now >= wl.until {
                return done(mind);
            }
            // Back and forth along the bark.
            stand(mind, now, along);
            let stroke = (now / so::STROKE_S).floor() as i64;
            mind.shove = if stroke % 2 == 0 { 0.35 } else { -0.35 };
        }
    }
    mind.wallow = Some(wl);
    true
}

/// A rabbit at its warren: below by day and after a fright, up to feed close to the holes
/// toward dusk and through the night; it thumps and bolts for a hole at danger, and goes down
/// when one near it does. True when it has its orders.
fn warren_life(
    mind: &mut AnimalMind,
    me: Entity,
    pos: DVec3,
    home: DVec3,
    mates: &[Entity],
    snaps: &HashMap<Entity, Snap>,
    now: f64,
) -> bool {
    use crate::warren as wr;
    let (hole, d_hole) = wr::nearest_hole(home, pos);
    let die = |k: u64| crate::vigilance::roll(pos, now, k) as f64;
    let span = |(lo, hi): (f64, f64), k: u64| lo + (hi - lo) * die(k);
    // Its own die for the hour (in ten-minute spells): up by day or not.
    let own = crate::vigilance::roll(
        DVec3::splat(f64::from(mind.seed.unwrap_or(0.5))),
        (now / 600.0).floor(),
        81,
    );
    let up = wr::out(mind.day, own);
    let alarm = snaps.iter().any(|(&e, s)| {
        e != me
            && s.species == Species::Rabbit
            && s.thumped
            && !s.below
            && s.pos.distance(pos) < wr::THUMP_M
    });
    // Below: it stays down a while after a fright, and through the day.
    if let Some(until) = mind.below {
        if alarm {
            mind.below = Some(until.max(now + wr::BELOW_S.0 * 0.5));
        }
        if mind.state != AnimalState::Hide {
            mind.set(AnimalState::Hide, now);
        }
        mind.destination = None;
        if now < until {
            return true;
        }
        if !up {
            mind.below = Some(now + span(wr::LIE_UP_S, 82));
            return true;
        }
        // Up again: it sits up at the hole and looks round before it feeds.
        mind.below = None;
        mind.bolting = false;
        mind.danger = 0.0;
        mind.threat_pos = None;
        mind.set(AnimalState::Alert, now);
        mind.wait_until = now + span(wr::SIT_UP_S, 83);
        return true;
    }
    // Danger, or one near it thumping: it bolts for the nearest hole, thumping itself if it
    // saw the danger.
    let fright = mind.danger >= 0.55 || mind.state == AnimalState::Flee || alarm;
    if fright || mind.bolting {
        if !mind.bolting {
            mind.bolting = true;
            if mind.danger >= 0.55 || mind.state == AnimalState::Flee {
                mind.say = Some(("thump", 0.7));
                mind.called = now;
            } else {
                // Down at another's thump: the scurry for the hole (audio's `bolt`).
                mind.say = Some(("bolt", 0.5));
            }
        }
        if d_hole < crate::warren::AT_HOLE_M {
            mind.below = Some(now + span(wr::BELOW_S, 84));
            mind.set(AnimalState::Hide, now);
            mind.destination = None;
        } else {
            go(mind, now, hole, 2.0);
        }
        return true;
    }
    // Not its time to be up: down a hole.
    if !up {
        if d_hole < crate::warren::AT_HOLE_M {
            mind.below = Some(now + span(wr::LIE_UP_S, 85));
            mind.set(AnimalState::Hide, now);
            mind.destination = None;
        } else if mind.state != AnimalState::Wander || mind.destination != Some(hole) {
            go(mind, now, hole, 0.0);
        }
        return true;
    }
    // Sitting up at the hole, come up from below.
    if mind.state == AnimalState::Alert && now < mind.wait_until {
        return true;
    }
    // It feeds close to the holes (closer alone): too far out, it hops back toward them.
    let near = mates
        .iter()
        .filter(|&&m| m != me)
        .filter_map(|m| snaps.get(m))
        .filter(|s| !s.below && !s.dead && s.pos.distance(pos) < 20.0)
        .count();
    let reach = if near >= 2 {
        wr::FEED_M
    } else {
        wr::FEED_ALONE_M
    };
    if d_hole > reach && mind.state != AnimalState::Wander {
        let back = flat(pos - hole).normalize_or(Vec3::X).as_dvec3();
        go(mind, now, hole + back * reach * (0.3 + 0.4 * die(86)), 0.0);
        return true;
    }
    // Done here: it hops on a step or two, out from the holes or back in toward them, so it
    // feeds mostly close in and now and then well out (the further, the rarer).
    if mind.state == AnimalState::Graze && now >= mind.wait_until && mind.destination.is_none() {
        let wish = reach * die(91).powf(1.6);
        let out = flat(pos - hole).normalize_or(Vec3::X);
        let way = if d_hole < wish { out } else { -out };
        let turn = Quat::from_rotation_y(((die(89) - 0.5) * 2.2) as f32);
        let step = wr::HOP_M.0 + (wr::HOP_M.1 - wr::HOP_M.0) * die(88);
        go(mind, now, pos + (turn * way).as_dvec3() * step, 0.0);
        return true;
    }
    // A hop that can't quite get there (another rabbit sits on the spot): it feeds where it is.
    if mind.state == AnimalState::Wander
        && now - mind.since > 3.0
        && mind
            .destination
            .is_some_and(|d| flat(d - pos).length() < 1.6)
    {
        mind.set(AnimalState::Graze, now);
        mind.wait_until = now + 6.0 + 9.0 * die(87);
        return true;
    }
    false
}

/// A fox after a rabbit: it creeps up on the one furthest out from its holes, freezing each
/// time that one lifts its head, and rushes it from close in; it eats what it catches. True
/// when it has its orders.
fn fox_hunt(
    mind: &mut AnimalMind,
    pos: DVec3,
    snaps: &HashMap<Entity, Snap>,
    now: f64,
    w: &AnimalWorld,
) -> bool {
    use crate::warren as wr;
    let die = |k: u64| crate::vigilance::roll(pos, now, k) as f64;
    // Eating what it caught.
    if mind.state == AnimalState::Feed && mind.prey.is_some() {
        if now < mind.wait_until {
            if let Some(p) = mind.prey.and_then(|p| snaps.get(&p)) {
                mind.look = Some(flat(p.pos - pos).normalize_or(Vec3::NEG_Z));
            }
            return true;
        }
        mind.prey = None;
        mind.set(AnimalState::Graze, now);
        return false;
    }
    if !matches!(
        mind.day,
        Some(DayPart::Dusk | DayPart::Night | DayPart::Dawn) | None
    ) && mind.prey.is_none()
    {
        return false;
    }
    let missed = |at: DVec3| {
        mind.missed
            .is_some_and(|(m, until)| now < until && m.distance(at) < 30.0)
    };
    // What it is after, or one to go after: up, not below, the furthest out from its holes.
    let target = mind
        .prey
        .and_then(|p| snaps.get(&p).map(|s| (p, s)))
        .filter(|(_, s)| s.species == Species::Rabbit && !s.dead && !s.below);
    let target = match target {
        Some(t) => Some(t),
        None => {
            mind.prey = None;
            mind.chase_from = None;
            if mind.hunger < 0.25 {
                return false;
            }
            let eye = pos + DVec3::Y * 0.35;
            snaps
                .iter()
                .filter(|(_, s)| {
                    s.species == Species::Rabbit
                        && !s.dead
                        && !s.below
                        && s.pos.distance(pos) < wr::FOX_SEES_M
                        && s.warren.is_none_or(|h| !missed(h))
                })
                .filter(|(_, s)| w.world.raycast(eye, s.pos + DVec3::Y * 0.2).is_none())
                .map(|(&e, s)| {
                    let out = s.warren.map_or(0.0, |h| wr::nearest_hole(h, s.pos).1);
                    (e, s, s.pos.distance(pos) - 2.5 * out)
                })
                .min_by(|a, b| a.2.total_cmp(&b.2))
                .map(|(e, s, _)| (e, s))
        }
    };
    let Some((prey, s)) = target else {
        // Its rabbit went down a hole: it leaves that warren a while.
        if mind.chase_from.take().is_some() || mind.state == AnimalState::Wander && mind.creep {
            mind.missed = Some((pos, now + wr::MISSED_S));
        }
        return false;
    };
    mind.prey = Some(prey);
    let to = flat(s.pos - pos);
    let d = to.length() as f64;
    let toward = to.normalize_or(Vec3::NEG_Z);
    // The rush: flat out at it, leading it a little.
    let rushing = mind.chase_from.is_some();
    let hole = s.warren.map_or(s.pos + DVec3::X * wr::FEED_M, |h| {
        wr::nearest_hole(h, s.pos).0
    });
    let worth = wr::worth_a_rush(pos, s.pos, hole);
    // Lying close in, it waits for the rabbit to hop out further; but not for ever.
    let close = d < wr::CLOSE_M + 0.5;
    let impatient = close && mind.state == AnimalState::Graze && now - mind.since > wr::WAIT_S;
    if rushing || d < wr::RUSH_M && worth || impatient || s.bolting && d < wr::RUSH_BOLTED_M {
        let from = *mind.chase_from.get_or_insert(now);
        if d < wr::CATCH_M {
            mind.bite = Some(prey);
            mind.bite_with = 500.0;
            mind.chase_from = None;
            mind.hunger = 0.0;
            mind.set(AnimalState::Feed, now);
            mind.destination = None;
            mind.wait_until =
                now + wr::FOX_FEEDS_S.0 + (wr::FOX_FEEDS_S.1 - wr::FOX_FEEDS_S.0) * die(90);
            return true;
        }
        if now - from > wr::RUSH_S || d > wr::LOST_M {
            mind.chase_from = None;
            mind.prey = None;
            mind.missed = s.warren.map(|h| (h, now + wr::MISSED_S));
            return false;
        }
        let lead = s.vel.as_dvec3() * (d / 12.0).min(0.6);
        go(mind, now, s.pos + lead, 2.0);
        return true;
    }
    // The stalk: it freezes while the rabbit has its head up (or it is as close as it dares),
    // and creeps on while it feeds.
    mind.creep = true;
    if s.head_up || s.state == AnimalState::Alert || close {
        stand(mind, now, toward);
        return true;
    }
    go(mind, now, s.pos - toward.as_dvec3() * wr::CLOSE_M, 0.0);
    mind.creep = true;
    true
}

/// A young one's own die, the same each time it asks (from when its mother's visits come
/// round, which differs from one to the next).
fn own(mind: &AnimalMind, k: u64) -> f32 {
    crate::vigilance::roll(DVec3::splat(mind.visit_phase), 0.0, k)
}

/// How much is round `p` to hide in: of six short looks out at knee height, how many meet
/// something.
fn cover_round(world: &TacticalWorld, p: DVec3) -> usize {
    let eye = p + DVec3::Y * 0.4;
    (0..6)
        .filter(|k| {
            let a = *k as f64 * 1.047;
            world
                .raycast(eye, eye + DVec3::new(a.cos(), 0.0, a.sin()) * 3.0)
                .is_some()
        })
        .count()
}

/// Eating, head down, between looks round: at grass, at water, or a bird feeding on the
/// ground.
fn feeding(species: Species, state: AnimalState) -> bool {
    matches!(
        state,
        AnimalState::Graze | AnimalState::Drink | AnimalState::Feed
    ) || species == Species::Bird && state == AnimalState::Perched
}

/// Who is round it and where it stands, for how often it looks up.
#[allow(clippy::too_many_arguments)]
fn watch_round(
    mind: &mut AnimalMind,
    e: Entity,
    animal: &Animal,
    pos: DVec3,
    mates: &[Entity],
    snaps: &HashMap<Entity, Snap>,
    now: f64,
    w: &AnimalWorld,
) -> crate::vigilance::Watch {
    use crate::vigilance as v;
    let mut watch = v::Watch {
        group: 1,
        drinking: mind.state == AnimalState::Drink,
        scared: (mind.last_danger > 0.0 && now - mind.last_danger < v::WARY_S)
            || mind.heeded.is_some_and(|at| now - at < v::WARY_S),
        ..Default::default()
    };
    let mut toward = DVec2::ZERO;
    for &m in mates {
        if m == e {
            continue;
        }
        let Some(s) = snaps.get(&m) else { continue };
        if s.dead {
            continue;
        }
        let off = DVec2::new(s.pos.x - pos.x, s.pos.z - pos.z);
        let d = off.length();
        if d < v::GROUP_M {
            watch.group += 1;
            if d > 0.05 {
                toward += off / d;
            }
            watch.young_by |= s.young && !animal.young && d < 15.0;
        }
        if d < v::IMITATE_M {
            watch.near += 1;
            watch.looked_up += usize::from(s.head_up && s.scan_age < v::IMITATE_S);
        }
    }
    if watch.group >= 4 {
        let side = (toward / (watch.group - 1) as f64).length() as f32;
        watch.edge = ((side - v::EDGE_FROM) / (v::EDGE_TO - v::EDGE_FROM)).clamp(0.0, 1.0);
    }
    // How shut in it is: rays out round it at eye height, now and then.
    if mind
        .cover_view
        .is_none_or(|(_, at)| now - at > v::COVER_EVERY_S || at > now)
    {
        let eye = pos + DVec3::Y * (animal.species.body_height() as f64 * 0.8).max(0.3);
        let shut = (0..8)
            .filter(|k| {
                let a = *k as f64 / 8.0 * std::f64::consts::TAU;
                let to = eye + DVec3::new(a.cos(), 0.0, a.sin()) * v::COVER_M;
                w.world.raycast(eye, to).is_some()
            })
            .count();
        mind.cover_view = Some((shut as f32 / 8.0, now));
    }
    watch.cover = mind.cover_view.map_or(0.0, |c| c.0);
    if let Some(home) = animal.home.filter(|_| animal.species == Species::Rabbit) {
        watch.far = crate::warren::far(crate::warren::nearest_hole(home, pos).1);
    }
    watch
}

/// What a boar turns on: whoever hurt it in the last [`WOUND_SECS`] (where they are now),
/// else a threat it sensed in the last second (where it is now); hurt by something it can't
/// find and sensing nothing, where the blow came from (with no one to strike). The entity to
/// strike (if there is one), where it is and how it is moving.
fn boar_foe(mind: &AnimalMind, now: f64, w: &AnimalWorld) -> Option<(Option<Entity>, DVec3, Vec3)> {
    let live = |e: Entity| w.seen.get(e).map(|p| (Some(e), p.position, p.velocity));
    // Charging for its young: at the one it went for.
    if let Some((g, at)) = mind.guard
        && now - at < 6.0
        && let Some(l) = live(g)
    {
        return Some(l);
    }
    let wound = mind.wounded.filter(|(at, _, _)| now - at < WOUND_SECS);
    let sensed = mind
        .threat
        .filter(|_| now - mind.threat_seen < 1.0)
        .and_then(live);
    match wound {
        Some((_, from, source)) => {
            source
                .and_then(live)
                .or(sensed)
                .or(Some((None, from, Vec3::ZERO)))
        }
        None => sensed,
    }
}

/// Boars: run at the threat, head down, and slash it with the tusks when close.
fn charge(
    mind: &mut AnimalMind,
    pos: DVec3,
    w: &AnimalWorld,
    now: f64,
    out: &mut MoveIntent,
    traits: Traits,
) {
    let Some((foe, at, vel)) = boar_foe(mind, now, w) else {
        return;
    };
    let to = Vec3::new((at.x - pos.x) as f32, 0.0, (at.z - pos.z) as f32);
    let d = to.length();
    // Lead a moving target a little.
    let aim = to + Vec3::new(vel.x, 0.0, vel.z) * (d / 9.0).min(0.6);
    let dir = aim.normalize_or(Vec3::X);
    out.direction = dir;
    out.look = Some(dir);
    out.sprint = mind.stamina > 0.1;
    // Only at someone: never a slash at nothing.
    if d < 1.5 && now >= mind.bite_ready && traits.bite > 0.0 && foe.is_some() {
        mind.bite = foe;
        mind.slashed_at = Some(now);
        mind.bite_ready = now + 1.0 + 0.3 * mind.random() as f64;
    }
}

/// How much a wolf wants `s`, `d` m away (lower is better): close and easy first. A deer,
/// and a boar (which fights back) only when nothing easier is about: a piglet sooner, a
/// tusker last of all; the wounded, the young and stragglers sooner still.
fn quarry_score(s: &Snap, d: f64) -> f64 {
    let pick = match s.species {
        Species::Deer => 1.0,
        Species::Boar if s.young => 1.6,
        Species::Boar if s.male => 4.0,
        Species::Boar => 2.6,
        _ => 1.8,
    };
    let weak = 1.0 + 3.0 * s.hurt + if s.young { 0.8 } else { 0.0 } + 1.5 * s.straggle;
    d * pick / weak as f64
}

/// The weakest of a herd as a wolf at `from` sees it, and its score.
fn weakest(
    herd: Option<u32>,
    from: DVec3,
    snaps: &HashMap<Entity, Snap>,
) -> Option<(Entity, &Snap, f64)> {
    let herd = herd?;
    snaps
        .iter()
        .filter(|(_, s)| s.herd == Some(herd) && s.species.is_prey() && !s.dead)
        .map(|(&e, s)| (e, s, quarry_score(s, s.pos.distance(from))))
        .min_by(|a, b| a.2.total_cmp(&b.2))
}

#[allow(clippy::too_many_arguments)]
fn hunt(
    mind: &mut AnimalMind,
    me: Entity,
    pos: DVec3,
    motor: &NpcMotor,
    mates: &[Entity],
    snaps: &HashMap<Entity, Snap>,
    now: f64,
    nav: &mut NavAgent,
    w: &mut AnimalWorld,
    replans: &mut u32,
    out: &mut MoveIntent,
    traits: Traits,
) {
    let Some(p) = mind.prey.and_then(|p| snaps.get(&p)) else {
        return;
    };
    let prey_pos = p.pos;
    let prey_vel = flat_v(p.vel);
    // The line the pack drives along: from its tester through the quarry.
    let tester = mates
        .iter()
        .filter_map(|m| snaps.get(m))
        .find(|s| !s.dead)
        .filter(|_| mind.role != PackRole::Tester)
        .map_or(pos, |s| s.pos);
    let drive = flat(prey_pos - tester).normalize_or(flat(prey_pos - pos).normalize_or(Vec3::X));
    let left = left_of(drive);
    // Chasers beyond the first spread out to its sides.
    let spread = if mates.iter().position(|&m| m == me).unwrap_or(0) % 2 == 0 {
        1.0
    } else {
        -1.0
    };
    let run = motor.run_speed.max(0.1);
    let stalk = motor.walk_speed / run * 1.6;
    let at = |along: f32, side: f32| prey_pos + (drive * along + left * side).as_dvec3();
    if mind.state == AnimalState::Stalk {
        // How far the rest of the herd spreads out from the quarry, to its left and right and
        // ahead of it: the pack keeps its distance from all of them, not just from it.
        let (mut wide_left, mut wide_right) = (0.0f32, 0.0f32);
        let (mut ahead, mut behind) = (0.0f32, 0.0f32);
        let (mut nearest, mut nearest_at) = (flat(prey_pos - pos).length(), prey_pos);
        for s in snaps.values() {
            if s.dead || s.herd.is_none() || s.herd != p.herd {
                continue;
            }
            let d = flat(s.pos - pos).length();
            if d < nearest {
                (nearest, nearest_at) = (d, s.pos);
            }
            let off = flat(s.pos - prey_pos);
            wide_left = wide_left.max(off.dot(left));
            wide_right = wide_right.max(-off.dot(left));
            ahead = ahead.max(off.dot(drive));
            behind = behind.max(-off.dot(drive));
        }
        let wide = |side: f32| if side > 0.0 { wide_left } else { wide_right }.min(12.0);
        let ahead = ahead.min(12.0);
        let behind = behind.min(8.0);
        let along_me = flat(pos - prey_pos).dot(drive);
        // Creep into place: the tester straight at the herd, the flankers out to its sides,
        // the ambusher round beyond it, keeping its distance until it is past, then lying in
        // wait where the quarry will run.
        let mut lying_in_wait = true;
        let (goal, speed) = match mind.role {
            PackRole::FlankLeft | PackRole::FlankRight => {
                // Out wide alongside the back of the herd first, then up to its post.
                let side = mind.role.side();
                let across = (10.0 + wide(side).min(6.0)) * side;
                if along_me < -(behind + 2.0) {
                    lying_in_wait = false;
                    (at(-behind, across), stalk * 2.2)
                } else {
                    (at(FLANK_POST, across), stalk * 2.2)
                }
            }
            PackRole::Ambusher => {
                // Wide round its side, wide again ahead of it, and only then in to its post
                // in front of it, so it never passes close enough to be seen.
                let off = flat(pos - prey_pos);
                let side = if off.dot(left) >= 0.0 { 1.0 } else { -1.0 };
                let along = off.dot(drive);
                if along < 4.0 {
                    lying_in_wait = false;
                    (at(9.0, (30.0 + wide(side)) * side), 1.0)
                } else if along < 20.0 + ahead {
                    lying_in_wait = false;
                    (at(28.0 + ahead, (26.0 + wide(side)) * side), 1.0)
                } else {
                    let post = at(24.0 + ahead, 0.0);
                    // Extreme: it picks the tall grass nearest its post to lie in.
                    if Instinct::GrassAmbush.allowed(mind.tier) {
                        if now >= mind.next_refuge {
                            mind.next_refuge = now + 0.5;
                            let o = &*w.obscurance;
                            mind.refuge = instinct::nearest_cover(post, 9.0, |p| {
                                instinct::grass_at(p, 0.45, o)
                            });
                        }
                        (mind.refuge.unwrap_or(post), stalk * 2.2)
                    } else {
                        (post, stalk * 2.2)
                    }
                }
            }
            PackRole::Chaser => (at(-(10.0f32 + behind).max(14.0), 5.0 * spread), stalk * 1.6),
            _ => (at(-(10.0f32 + behind).max(14.0), 0.0), stalk * 1.6),
        };
        // Once the pack sets off, an ambusher out in front of the quarry lies still and low
        // where it is, to spring as it comes (moving, it would only show itself).
        let charging = mates
            .iter()
            .any(|m| *m != me && snaps.get(m).is_some_and(|s| s.state == AnimalState::Chase));
        if mind.role == PackRole::Ambusher && charging && along_me > 4.0 {
            // Extreme: with tall grass a few steps off, it creeps into it first.
            if Instinct::GrassAmbush.allowed(mind.tier) {
                let o = &*w.obscurance;
                let hidden = |p: DVec3| instinct::grass_at(p, 0.45, o);
                if hidden(pos) < instinct::REFUGE_COVER
                    && let Some(g) = instinct::nearest_cover(pos, 6.0, hidden)
                {
                    walk_to(pos, g, stalk, nav, w, now, replans, out);
                    out.crouch = true;
                    out.look = flat(prey_pos - pos).try_normalize();
                    mind.placed = false;
                    return;
                }
            }
            nav.clear();
            out.direction = Vec3::ZERO;
            out.crouch = true;
            out.look = flat(prey_pos - pos).try_normalize();
            mind.placed = true;
            return;
        }
        // Backs off from any of the herd that wanders too close, before it is seen.
        let clear = 10.0;
        let away = flat(pos - nearest_at).normalize_or_zero();
        let step = if nearest < clear && away != Vec3::ZERO {
            pos + (away * (clear + 1.0 - nearest)).as_dvec3()
        } else {
            goal
        };
        walk_to(pos, step, speed, nav, w, now, replans, out);
        // Trots while the herd is well off, then creeps.
        out.crouch = nearest < 30.0;
        mind.abreast = None;
        let off = pos.distance(goal);
        let near_enough = match mind.role {
            PackRole::FlankLeft | PackRole::FlankRight => 4.0,
            // (Right in the grass it picked.)
            PackRole::Ambusher if mind.refuge.is_some() => 0.8,
            _ => 2.5,
        };
        mind.placed = off < near_enough && lying_in_wait;

        let look = flat(prey_pos - pos);
        if look.length() > 0.1 && off < 3.0 {
            out.look = Some(look.normalize());
        }
        return;
    }
    // Chase. The tester and chasers drive the quarry, leading it; the flankers run out on
    // its sides, level with it, and cut in once they are; a sprung ambusher heads it off.
    nav.clear();
    let d = prey_pos.distance(pos) as f32;
    // Extreme: a quarry at bay (a grown boar that stands and fights, or one too spent to
    // run) is ringed (Muro's two rules: in to a safe distance, then apart from each other),
    // and bitten from behind while it turns on another.
    let at_bay = (p.species == Species::Boar && !p.young) || prey_vel.length() < 2.5;
    if Instinct::Encircle.allowed(mind.tier) && at_bay && d < 30.0 {
        let to_me = flat(pos - prey_pos).normalize_or_zero();
        let turned_away =
            p.state == AnimalState::Charge && prey_vel.normalize_or_zero().dot(to_me) < -0.2;
        let others = mates
            .iter()
            .filter(|&&m| m != me)
            .filter_map(|m| snaps.get(m))
            .filter(|s| !s.dead && s.prey == mind.prey)
            .map(|s| s.pos);
        // (Round where the quarry will be a moment from now, keeping pace with it.)
        let lead = prey_pos + (prey_vel * 0.4).as_dvec3();
        let step = instinct::muro_step(pos, lead, RING_SAFE, others);
        // Its rush coming at me: out of the way, sideways and back.
        let rushed = p.state == AnimalState::Charge
            && d < 7.0
            && prey_vel.normalize_or_zero().dot(to_me) > 0.5;
        let want = if now < mind.flee_until || (rushed && d < 3.0) {
            // Stung, or the tusks right on it: back out of reach.
            to_me * motor.sprint_speed
        } else if rushed {
            let across = left_of(prey_vel.normalize_or(Vec3::X));
            let side = if across.dot(to_me) >= 0.0 { 1.0 } else { -1.0 };
            (across * side * 1.5 + to_me).normalize_or_zero() * motor.sprint_speed
        } else if turned_away {
            flat(prey_pos - pos).normalize_or(Vec3::X) * motor.sprint_speed
        } else {
            prey_vel + step * if d > RING_SAFE + 3.0 { 9.0 } else { 3.5 }
        };
        let sprint = want.length() > motor.run_speed && mind.stamina > 0.15;
        let top = if sprint {
            motor.sprint_speed
        } else {
            motor.run_speed
        };
        out.direction = (want / top.max(0.1)).clamp_length_max(1.0);
        out.look = flat(prey_pos - pos).try_normalize();
        out.sprint = sprint;
        if d < 1.6 && now >= mind.bite_ready && traits.bite > 0.0 {
            mind.bite = mind.prey;
            mind.bite_ready = now + 0.9 + 0.4 * mind.random() as f64;
        }
        return;
    }
    let heading = if prey_vel.length() > 2.0 {
        prey_vel.normalize()
    } else {
        drive
    };
    let t = (d / motor.sprint_speed.max(1.0)).min(1.2);
    let lead = prey_pos + (prey_vel * t).as_dvec3();
    let trailing =
        mind.role == PackRole::Ambusher && d > 3.0 && flat(pos - prey_pos).dot(heading) < 2.0;
    let aim = match mind.role {
        PackRole::FlankLeft | PackRole::FlankRight => {
            let side = left_of(heading) * mind.role.side();
            let off = flat(pos - prey_pos);
            if off.dot(heading) > -1.5 && off.dot(side) > 0.0 {
                mind.abreast.get_or_insert(now);
            }
            let flank = prey_pos + (prey_vel * t.min(0.25)).as_dvec3();
            let across = off.dot(side).max(0.0);
            let level = off.dot(heading) > -1.0;
            let tiring = prey_vel.length() < motor.sprint_speed * 0.9;
            match mind.abreast {
                // Close enough, or level with it as it tires or turns: cut in at its flank.
                _ if d < 3.0 => flank,
                Some(at) if level && tiring && now - at > 1.0 => flank,
                // Up with it: run alongside it in a lane out on its side, closing it off from
                // that side, easing in to the lane (quicker from far out) and aiming well ahead
                // so as not to lose ground.
                Some(_) => {
                    let lane = (across - 2.0).min(across * 0.7).max(4.5);
                    prey_pos + (prey_vel * 0.6 + side * lane).as_dvec3()
                }
                // Still behind: run out wide and up level with it.
                None => lead + (side * 5.0 + heading * 2.0).as_dvec3(),
            }
        }
        PackRole::Chaser if d > 6.0 => lead + (left * 3.0 * spread).as_dvec3(),
        // Sprung, the ambusher heads the quarry off while it is still coming on; once it is
        // past, it drops back onto its trail well behind it and follows on, rather than
        // cutting in from the side it was on (which only turns it into the flanker on the
        // other side).
        PackRole::Ambusher if trailing => prey_pos - (heading * 12.0).as_dvec3(),
        _ => lead,
    };
    let dir = flat(aim - pos).normalize_or(Vec3::X);
    out.direction = dir;
    out.look = Some(dir);
    // (Following on, it runs, saving itself, unless it is falling far behind.)
    out.sprint = mind.stamina > 0.15 && !(trailing && d < 18.0);
    if d < 1.6 && now >= mind.bite_ready && traits.bite > 0.0 {
        mind.bite = mind.prey;
        mind.bite_ready = now + 0.9 + 0.4 * mind.random() as f64;
    }
}

#[allow(clippy::too_many_arguments)]
fn fly(
    mind: &mut AnimalMind,
    b: &mut BirdFlight,
    t: &mut Transform,
    loco: &mut LocomotionState,
    me: Entity,
    seed: u64,
    animal: &Animal,
    home: DVec3,
    mates: &[Entity],
    snaps: &HashMap<Entity, Snap>,
    now: f64,
    dt: f32,
    w: &AnimalWorld,
    mut roost: Option<&mut crate::birds::Roost>,
) {
    use crate::birds::RoostPhase;
    let pos = t.translation;
    let soars = animal.soars;
    let ways = crate::birds::ways(animal.breed.as_deref());
    let floor = w.world.surface_height(pos, pos.y + 0.5, 0.6, &w.ground);
    // The light: roosting birds go in at dusk and out at dawn.
    let (hour, sun_y) = w
        .weather
        .as_ref()
        .map_or((10.0, 1.0), |s| (s.time_of_day_h, s.sun_direction.y));
    let part = day_part(hour, sun_y);
    let evening = hour.rem_euclid(24.0) >= 12.5 && matches!(part, DayPart::Dusk | DayPart::Night);
    let morning = !evening && part != DayPart::Night;
    let dusk = crate::birds::dusk(sun_y);
    // The wind it faces into, and the rain it sits out hunched.
    let (upwind, wet) = w.weather.as_ref().map_or((Vec3::ZERO, false), |s| {
        let into = -crate::shelter::downwind(s);
        let strong = Vec2::new(s.wind.x, s.wind.z).length() >= crate::shelter::FACE_WIND;
        (
            if strong { into } else { Vec3::ZERO },
            s.precipitation_mm_h >= crate::shelter::HUNCH_RAIN,
        )
    });
    // Carrion it is down to, and what it mobs, kept while they last.
    let carrion_at = b
        .carcass
        .and_then(|c| snaps.get(&c))
        .filter(|s| s.dead && s.age < crate::birds::CARRION_GONE_S)
        .map(|s| s.pos);
    // Guts thrown down at a landing, while they are thrown there (the nearest, as the fisher
    // throws them to one side or the other).
    let scraps: &[DVec3] = w.town.as_deref().map_or(&[], |c| c.scraps.as_slice());
    let scrap_at = b.scrap.and_then(|was| {
        scraps
            .iter()
            .copied()
            .filter(|x| flat(*x - was).length() < crate::birds::SCRAP_SAME_M as f32)
            .min_by(|a, c| flat(*a - was).length().total_cmp(&flat(*c - was).length()))
    });
    if scrap_at.is_some() {
        b.scrap = scrap_at;
    }
    let carcass_at = carrion_at.or(scrap_at);
    let fed = b.fed_from > 0.0
        && now - b.fed_from
            > (crate::birds::CARRION_FEED_S.0 + spread(seed, 32) * crate::birds::CARRION_FEED_S.1)
                as f64;
    if (b.carcass.is_some() || b.scrap.is_some()) && (carcass_at.is_none() || fed || evening) {
        // Had its fill (or it is gone, or time for the roost): off home.
        b.carcass = None;
        b.scrap = None;
        b.fed_from = 0.0;
        if let Some(h) = b.home_before.take() {
            mind.home = Some(h);
        }
        if fed && mind.state == AnimalState::Perched {
            mind.contagion_at = Some(now);
        }
    }
    if let Some((m, since)) = b.mob {
        let target = snaps.get(&m).filter(|s| !s.dead);
        let long = (crate::birds::MOB_S.0 + spread(seed, 33) * crate::birds::MOB_S.1) as f64;
        if target.is_none_or(|s| flat(s.pos - home).length() > 80.0) || now - since > long {
            b.mob = None;
            b.scan_at = now + crate::birds::MOB_REST_S;
        }
    }
    let scan = now >= b.scan_at;
    if scan {
        b.scan_at = now + 1.2 + mind.random() as f64;
    }
    let free = !evening
        && b.bound.is_none()
        && b.carcass.is_none()
        && b.scrap.is_none()
        && b.mob.is_none()
        && mind.danger < crate::birds::ALERT_DANGER;
    if scan && free && ways.scavenges {
        // Carrion in sight, or another scavenger over some further off.
        let reach = ways.sight as f64 * crate::birds::CARRION_SIGHT;
        let mut best: Option<(f64, Entity)> = None;
        for (&o, s) in snaps.iter() {
            let d = flat(s.pos - pos).length() as f64;
            let c = if s.dead
                && s.species != Species::Bird
                && (crate::birds::CARRION_AFTER_S..crate::birds::CARRION_GONE_S).contains(&s.age)
                && d < reach
            {
                Some(o)
            } else if o != me && d < reach * 2.0 {
                s.carcass
            } else {
                None
            };
            if let Some(c) = c
                && let Some(cs) = snaps.get(&c)
                && cs.dead
            {
                let dc = flat(cs.pos - pos).length() as f64;
                if best.is_none_or(|b| (dc, c) < b) {
                    best = Some((dc, c));
                }
            }
        }
        if let Some((_, c)) = best {
            b.carcass = Some(c);
            b.fed_from = 0.0;
            if mind.state == AnimalState::Perched {
                mind.contagion_at = Some(now);
            }
        } else if let Some(x) = scraps
            .iter()
            .copied()
            .filter(|x| (flat(*x - pos).length() as f64) < reach)
            .min_by(|a, c| flat(*a - pos).length().total_cmp(&flat(*c - pos).length()))
        {
            // Guts thrown down at a landing: in for them.
            b.scrap = Some(x);
            b.fed_from = 0.0;
            if mind.state == AnimalState::Perched {
                mind.contagion_at = Some(now);
            }
        }
    }
    if scan && free && ways.mobs && b.carcass.is_none() && mind.state == AnimalState::Perched {
        // A fox, a wolf or an eagle by the flock: up and at it.
        let mine = mates
            .first()
            .and_then(|m| snaps.get(m))
            .and_then(|s| s.herd);
        let mut best: Option<(f64, Entity)> = None;
        for (&o, s) in snaps.iter() {
            let foe = matches!(s.species, Species::Fox | Species::Wolf)
                || s.species == Species::Bird && s.raptor;
            if !foe || s.dead || o == me || (mine.is_some() && s.herd == mine) {
                continue;
            }
            let d = flat(s.pos - pos).length() as f64;
            if d < crate::birds::MOB_M && best.is_none_or(|b| (d, o) < b) {
                best = Some((d, o));
            }
        }
        if let Some((_, o)) = best {
            b.mob = Some((o, now));
            mind.contagion_at = Some(now);
        }
    }
    // An eagle mobbed by crows moves on.
    if soars && scan && b.bound.is_none() {
        let mobbers: Vec<DVec3> = snaps
            .values()
            .filter(|s| s.mob == Some(me) && s.state == AnimalState::Flying)
            .filter(|s| s.pos.distance(pos) < 20.0)
            .map(|s| s.pos)
            .collect();
        if mobbers.len() >= crate::birds::MOBBED_BY {
            if mind.state == AnimalState::Perched {
                mind.contagion_at = Some(now);
            } else if mind.state == AnimalState::Flying && loco.mode == LocomotionMode::Air {
                let c = mobbers.iter().sum::<DVec3>() / mobbers.len() as f64;
                let away = flat(pos - c).normalize_or(Vec3::X);
                let mut to = pos + (away * 220.0).as_dvec3();
                to.y = w.world.surface_height(to, to.y + 40.0, 80.0, &w.ground);
                b.bound = Some(to);
            }
        }
    }
    // Just put up (by a fright, or its flock going): off the ground or the water.
    if mind.state == AnimalState::Flying && loco.mode != LocomotionMode::Air {
        b.airborne_since = now;
        b.landing = None;
        let a = mind.random() * TAU;
        let any = Vec3::new(a.cos(), 0.0, a.sin());
        let away = mind
            .threat_pos
            .map_or(any, |tp| flat(pos - tp).normalize_or(any));
        // Up into the wind, as far as it can turn from what put it up (then on away from it).
        let rise = (away + upwind * 0.8).normalize_or(away);
        b.velocity = crate::birds::take_off(&ways, rise, b.afloat);
        b.afloat = false;
        // Off to somewhere else, not round home: on along the water for a heron.
        b.bound = ways.flies_off.map(|(least, more)| {
            let turn = (mind.random() - 0.5) * 1.2;
            let dir = Quat::from_rotation_y(turn) * away;
            let far = least + more * mind.random();
            let mut spot = pos + (dir * far).as_dvec3();
            if ways.wader
                && let Some(edge) = find_water(spot, 60.0, &w.ground, &w.water)
            {
                spot = edge;
            }
            spot.y = w.world.surface_height(spot, spot.y + 30.0, 40.0, &w.ground);
            spot
        });
        b.commute = false;
        b.wheel = false;
        // To the roost at dusk (rooks to their gathering short of it first), out to feed at
        // dawn: up together, and on in the flock's formation.
        if let Some(r) = roost.as_deref_mut() {
            let to = match r.phase {
                RoostPhase::Out if evening => {
                    r.feed = Some(home);
                    if ways.stages && dusk < STAGE_GO.0 {
                        r.phase = RoostPhase::Staging;
                        Some(r.stage())
                    } else {
                        r.phase = RoostPhase::In;
                        Some(r.at)
                    }
                }
                RoostPhase::Staging => {
                    r.phase = RoostPhase::In;
                    Some(r.at)
                }
                RoostPhase::In if morning => r.feed.inspect(|_| {
                    r.phase = RoostPhase::Out;
                }),
                _ => None,
            };
            if let Some(to) = to {
                b.bound = Some(to);
                b.commute = true;
            }
        }
        // Lifted by its flock going at a fox: with them.
        if ways.mobs && b.mob.is_none() && b.carcass.is_none() && b.scrap.is_none() && !b.commute {
            b.mob = mates
                .iter()
                .filter(|&&m| m != me)
                .find_map(|m| snaps.get(m).and_then(|s| s.mob))
                .map(|t| (t, now));
        }
        // Over carrion, or at a foe: round it, not off somewhere.
        if b.carcass.is_some() || b.scrap.is_some() || b.mob.is_some() {
            b.bound = None;
            b.commute = false;
        }
    }
    match mind.state {
        AnimalState::Perched => {
            let alert = mind.danger >= crate::birds::ALERT_DANGER;
            let water = if ways.swimmer || ways.wader {
                w.water.sample(pos)
            } else {
                None
            };
            b.afloat = ways.swimmer && water.is_some_and(|s| s.depth > crate::birds::SWIM_DEPTH_M);
            if let (true, Some(s)) = (b.afloat, water) {
                // On the water: paddling about (off from someone on the bank), upending now
                // and then to feed, carried a little by the current.
                if now >= b.hop_at {
                    b.hop_at = now + 3.0 + 5.0 * mind.random() as f64;
                    let a = mind.random() * TAU;
                    let mut v = Vec3::new(a.cos(), 0.0, a.sin()) * 0.3;
                    if alert && let Some(tp) = mind.threat_pos {
                        v = flat(pos - tp).normalize_or(v) * 0.7;
                    }
                    // Not out of the water.
                    let ahead = pos + (v * 4.0).as_dvec3();
                    if w.water
                        .sample(ahead)
                        .is_none_or(|q| q.depth < crate::birds::SWIM_DEPTH_M)
                    {
                        v = -v;
                    }
                    b.velocity = v;
                    b.strike_until = if !alert && mind.random() < 0.4 {
                        now + 2.0 + 2.0 * mind.random() as f64
                    } else {
                        0.0
                    };
                }
                let drift = Vec3::new(s.velocity.x, 0.0, s.velocity.z) * 0.6;
                let mut p = pos + ((b.velocity + drift) * dt).as_dvec3();
                p.y = w
                    .water
                    .sample(p)
                    .map_or(s.surface_height, |q| q.surface_height);
                if b.velocity.length() > 0.05 {
                    t.rotation = Quat::from_rotation_y((-b.velocity.x).atan2(-b.velocity.z));
                }
                t.translation = p;
                b.flap = 0.0;
                loco.velocity = b.velocity + drift;
                loco.mode = LocomotionMode::Swim;
                loco.grounded = false;
            } else {
                // Peck and hop about; a big bird (a heron, a crow, an eagle) walks a step
                // instead, and a heron in the shallows mostly stands, and strikes now and then.
                if now >= b.hop_at {
                    let big = animal.scale >= 1.4;
                    b.hop_at = now
                        + if ways.wader {
                            5.0 + 8.0 * mind.random() as f64
                        } else if big {
                            2.5 + 2.5 * mind.random() as f64
                        } else {
                            0.8 + 2.5 * mind.random() as f64
                        };
                    let a = mind.random() * TAU;
                    // At carrion: in to feed, a hop back now and then; round the edge while
                    // something is at it.
                    let carrion = carcass_at.filter(|_| !alert).map(|cp| {
                        let to = flat(cp - pos);
                        let d = to.length() as f64;
                        let dir = to.normalize_or(Vec3::X);
                        let guarded = snaps.values().any(|s| {
                            !s.dead
                                && matches!(s.species, Species::Wolf | Species::Fox | Species::Boar)
                                && flat(s.pos - cp).length() < crate::birds::CARRION_GUARD_M as f32
                        });
                        let (step, up) = if big { (0.3, 0.0) } else { (0.9, 1.6) };
                        if guarded && d < crate::birds::CARRION_WAIT_M - 1.0 {
                            -dir * step + Vec3::Y * up
                        } else if guarded || d < 1.3 && mind.random() < 0.8 {
                            Vec3::ZERO
                        } else if d < 1.3 {
                            -dir * step + Vec3::Y * up
                        } else {
                            // In beside it, not onto it.
                            dir * step * ((d - 0.8) as f32).clamp(0.3, 1.0) + Vec3::Y * up
                        }
                    });
                    if let Some(cp) = carcass_at
                        && b.fed_from == 0.0
                        && flat(cp - pos).length() < 10.0
                    {
                        b.fed_from = now;
                        b.home_before = b.home_before.or(mind.home);
                        mind.home = Some(cp);
                    }
                    b.velocity = if let Some(v) = carrion {
                        v
                    } else if alert || wet && mind.random() < 0.85 {
                        Vec3::ZERO
                    } else if ways.wader && mind.random() < 0.3 {
                        b.strike_until = now + 0.7;
                        Vec3::ZERO
                    } else if ways.wader {
                        // Stalking: a slow step or two.
                        Vec3::new(a.cos() * 0.2, 0.0, a.sin() * 0.2)
                    } else if big {
                        Vec3::new(a.cos() * 0.5, 0.0, a.sin() * 0.5)
                    } else {
                        Vec3::new(a.cos() * 0.8, 1.6, a.sin() * 0.8)
                    };
                    // A wader keeps to the shallows it stands in.
                    if ways.wader && water.is_some() {
                        let to = pos + (b.velocity * 1.8).as_dvec3();
                        if w.water
                            .sample(to)
                            .is_some_and(|q| q.depth > crate::birds::WADE_DEPTH_M)
                        {
                            b.velocity = -b.velocity;
                        }
                    }
                }
                b.velocity.y -= 9.81 * dt;
                let mut p = pos + (b.velocity * dt).as_dvec3();
                // Wander back if it hopped too far.
                if p.distance(home) > 10.0 {
                    let back = (home - p).normalize() * 0.02;
                    p += DVec3::new(back.x, 0.0, back.z);
                }
                let floor = w.world.surface_height(p, pos.y + 0.3, 0.4, &w.ground);
                if p.y <= floor {
                    p.y = floor;
                    // (A big bird keeps walking for the first second or so of its step.)
                    let walking = animal.scale >= 1.4 && now < b.hop_at - 1.8;
                    b.velocity = if walking {
                        Vec3::new(b.velocity.x, 0.0, b.velocity.z)
                    } else {
                        Vec3::ZERO
                    };
                }
                let flat = Vec3::new(b.velocity.x, 0.0, b.velocity.z);
                if flat.length() > 0.1 {
                    t.rotation = Quat::from_rotation_y((-flat.x).atan2(-flat.z));
                } else if upwind != Vec3::ZERO {
                    // Sitting, it comes round to face into the wind.
                    let to = Quat::from_rotation_y((-upwind.x).atan2(-upwind.z));
                    t.rotation = t.rotation.slerp(to, (dt * 2.5).min(1.0));
                }
                t.translation = p;
                b.flap = 0.0;
                loco.velocity = b.velocity;
                loco.mode = LocomotionMode::Idle;
                loco.grounded = true;
            }
            // A mate taking off lifts the flock.
            let flock_up = mates.iter().any(|m| {
                *m != me
                    && snaps.get(m).is_some_and(|s| {
                        s.state == AnimalState::Flying && s.age < 2.0 && s.pos.distance(pos) < 30.0
                    })
            });
            if flock_up && mind.contagion_at.is_none() {
                mind.contagion_at = Some(now + 0.05 + 0.3 * mind.random() as f64);
            }
            // Its time to go to the roost, or out from it: each bird of a flock in its own
            // moment, the first lifting the rest.
            if let Some(r) = roost.as_deref() {
                let dawn = 1.0 - dusk;
                let go = match r.phase {
                    RoostPhase::Out => evening && dusk >= 0.1 + 0.35 * spread(seed, 5),
                    RoostPhase::Staging => {
                        (evening || part == DayPart::Night)
                            && dusk >= STAGE_GO.0 + STAGE_GO.1 * spread(seed, 6)
                    }
                    RoostPhase::In => morning && dawn >= 0.2 + 0.4 * spread(seed, 8),
                };
                if go && mind.contagion_at.is_none() {
                    mind.contagion_at = Some(now);
                }
            }
            // A soaring bird sits a while, then goes up on its own (not from carrion it is
            // feeding on).
            if soars
                && b.carcass.is_none()
                && b.scrap.is_none()
                && now - mind.since > SOAR_SIT_S.0 + spread(seed, 1) as f64 * SOAR_SIT_S.1
            {
                mind.set(AnimalState::Flying, now);
            }
            if mind.contagion_at.is_some_and(|at| now >= at) {
                mind.contagion_at = None;
                mind.set(AnimalState::Flying, now);
            }
        }
        AnimalState::Flying => {
            let mut acc = Vec3::ZERO;
            let mut sep = Vec3::ZERO;
            let mut align = Vec3::ZERO;
            let mut center = DVec3::ZERO;
            let mut n = 0.0;
            for m in mates {
                if *m == me {
                    continue;
                }
                let Some(s) = snaps.get(m) else { continue };
                if s.state != AnimalState::Flying {
                    continue;
                }
                let d = s.pos - pos;
                let dist = d.length() as f32;
                if dist < 2.0 && dist > 1e-3 {
                    sep -= d.as_vec3() / (dist * dist);
                }
                if dist < 14.0 {
                    align += s.vel;
                    center += s.pos;
                    n += 1.0;
                }
            }
            acc += sep * 6.0;
            if n > 0.0 {
                acc += (align / n - b.velocity) * 0.8;
                acc += (center / n as f64 - pos).as_vec3() * 0.4;
            }
            let airborne = (now - b.airborne_since) as f32;
            let calm = (now - mind.last_danger) as f32;
            if let Some(land) = b.landing {
                // Glide down to the landing spot.
                let to = (land - pos).as_vec3();
                let dist = to.length();
                let want = to.normalize_or_zero() * (dist * 1.2).clamp(1.5, 8.0);
                acc = (want - b.velocity) * 3.0;
                if dist < 0.4 || pos.y <= floor + 0.05 {
                    mind.set(AnimalState::Perched, now);
                    b.velocity = Vec3::ZERO;
                    t.translation = DVec3::new(pos.x, floor, pos.z);
                    return;
                }
            } else if let Some(to) = b.bound {
                // Off low and straight to where it settles next, landing as it gets there.
                let off = flat(to - pos);
                let dist = off.length();
                if dist < 14.0 {
                    b.bound = None;
                    mind.home = Some(to);
                    let at_roost = roost
                        .as_deref()
                        .is_some_and(|r| r.phase == RoostPhase::In && r.at == to);
                    if b.commute && at_roost && ways.formation == crate::birds::Formation::Flock {
                        // Starlings wheel over the roost until the light goes.
                        b.wheel = true;
                    } else {
                        // A flock comes down spread about the spot, not on top of each other.
                        let mut spot = to;
                        if b.commute {
                            let a = spread(seed, 9) * TAU;
                            let r = 1.5 + 6.0 * spread(seed, 10);
                            spot += DVec3::new((a.cos() * r) as f64, 0.0, (a.sin() * r) as f64);
                            spot.y = w.world.surface_height(spot, to.y + 30.0, 40.0, &w.ground);
                        }
                        b.landing = Some(spot);
                    }
                } else {
                    let mut want = off / dist * ways.speed;
                    // In formation: the leader a little slower, so the rest can keep up; each
                    // of the others in its place off the one ahead.
                    let formation = ways.formation;
                    if b.commute && formation != crate::birds::Formation::Flock {
                        let mut k = 0usize;
                        let mut lead: Option<&Snap> = None;
                        for m in mates {
                            if *m == me {
                                break;
                            }
                            if let Some(s) = snaps.get(m)
                                && s.state == AnimalState::Flying
                                && s.pos.distance(pos) < 150.0
                            {
                                lead = lead.or(Some(s));
                                k += 1;
                            }
                        }
                        match lead {
                            None => want *= 0.85,
                            Some(l) => {
                                let lv = flat_v(l.vel);
                                let fwd = if lv.length() > 1.0 {
                                    lv.normalize()
                                } else {
                                    flat(to - l.pos).normalize_or_zero()
                                };
                                let span = crate::birds::SPAN_M * animal.scale;
                                let (back, out) =
                                    crate::birds::slot(formation, k, span, spread(seed, 11));
                                let place = flat(l.pos - pos) - fwd * back + left_of(fwd) * out;
                                want = (lv + place * 0.9).clamp_length_max(ways.speed * 1.3);
                            }
                        }
                    }
                    acc.x = (want.x - b.velocity.x) * 1.5;
                    acc.z = (want.z - b.velocity.z) * 1.5;
                    let floor_ahead = w.world.surface_height(to, to.y + 30.0, 40.0, &w.ground);
                    let height = if b.commute {
                        crate::birds::COMMUTE_CRUISE_M.max(ways.cruise)
                    } else {
                        ways.cruise
                    };
                    let cruise = floor.max(floor_ahead) + height as f64;
                    acc.y = ((cruise - pos.y) as f32 * 1.5 - b.velocity.y).clamp(-6.0, 8.0);
                    if airborne < 0.6 {
                        acc.y += 6.0;
                    }
                }
            } else if let Some(foe) = b.mob.and_then(|(m, _)| snaps.get(&m)) {
                // Mobbing: wheeling round it close, diving at it in turn, keeping with it.
                let phase = (seed >> 40) as f64 / 1024.0 * std::f64::consts::TAU;
                let round = now * 1.3 + phase;
                let r = 4.0 + 3.0 * spread(seed, 31) as f64;
                let dive = (now * 0.9 + phase * 3.0).sin().max(0.0);
                let over = if foe.species == Species::Bird {
                    -1.0
                } else {
                    6.5
                } - 5.0 * dive;
                let want = foe.pos + DVec3::new(round.cos() * r, over.max(1.2), round.sin() * r);
                let to = (want - pos).as_vec3();
                acc = (to * 1.4 + flat_v(foe.vel) - b.velocity) * 2.2 + sep * 6.0;
            } else {
                // Climb to cruising height and circle home: a flock low and tight, a soaring
                // bird high and wide, slowly (a thermal), drifting with it (over carrion, round
                // that).
                let phase = (seed >> 40) as f64 / 1024.0;
                let (height, swing, wide) = if carcass_at.is_some() {
                    if soars {
                        (26.0, 4.0, 18.0)
                    } else {
                        (9.0, 2.0, 8.0)
                    }
                } else if soars {
                    (SOAR_HEIGHT_M, 12.0, SOAR_RADIUS_M)
                } else if b.wheel {
                    (20.0, 7.0, 22.0)
                } else {
                    (ways.cruise as f64, 4.0, 14.0)
                };
                let cruise = floor + height + swing * ((now * 0.3 + phase).sin());
                let climb = if soars { 0.5 } else { 1.5 };
                acc.y += ((cruise - pos.y) as f32 * climb - b.velocity.y).clamp(-8.0, 8.0);
                let center = if let Some(cp) = carcass_at {
                    cp
                } else if soars {
                    let drift = now * 0.02 + phase;
                    home + DVec3::new(drift.cos() * 25.0, 0.0, drift.sin() * 25.0)
                } else {
                    home
                };
                let off = (pos - center).as_vec3();
                let flat = Vec3::new(off.x, 0.0, off.z);
                let r = flat.length();
                if r > 1.0 {
                    let tangent = Vec3::new(-flat.z, 0.0, flat.x) / r;
                    acc += tangent * 2.0 - flat / r * (r - wide).max(-4.0) * 0.25;
                }
                if let Some(tp) = mind.threat_pos
                    && calm < 3.0
                {
                    let away = (pos - tp).as_vec3();
                    let ad = away.length();
                    if ad < 20.0 {
                        acc += away.normalize_or_zero() * 10.0 * (1.0 - ad / 20.0);
                    }
                }
                if airborne < 0.8 {
                    acc.y += 10.0;
                }
                let aloft = if soars {
                    SOAR_FOR_S.0 + spread(seed, 2) * SOAR_FOR_S.1
                } else {
                    10.0
                };
                let down = if b.wheel {
                    dusk >= WHEEL_DARK && airborne > 15.0
                } else if carcass_at.is_some() {
                    let circle = crate::birds::CARRION_CIRCLE_S.0
                        + spread(seed, 34) * crate::birds::CARRION_CIRCLE_S.1;
                    airborne > circle && calm > 5.0
                } else {
                    airborne > aloft && calm > 8.0
                };
                if let Some(cp) = carcass_at.filter(|_| down) {
                    // Down a few meters off it (further while something is at it).
                    let guarded = snaps.values().any(|s| {
                        !s.dead
                            && matches!(s.species, Species::Wolf | Species::Fox | Species::Boar)
                            && crate::wildlife::flat(s.pos - cp).length()
                                < crate::birds::CARRION_GUARD_M as f32
                    });
                    let a = spread(seed, 35) as f64 * std::f64::consts::TAU + now * 0.37;
                    let r = if guarded {
                        crate::birds::CARRION_WAIT_M + 1.5 * spread(seed, 36) as f64
                    } else {
                        1.8 + 2.5 * spread(seed, 36) as f64
                    };
                    let mut spot = cp + DVec3::new(a.cos() * r, 0.0, a.sin() * r);
                    // Guts at a landing: down on the bank by them, not on the water.
                    if b.scrap.is_some() {
                        for k in 1..6 {
                            if w.water.sample(spot).is_none_or(|q| q.depth < 0.05) {
                                break;
                            }
                            let a = a + k as f64 * std::f64::consts::TAU / 6.0;
                            spot = cp + DVec3::new(a.cos() * r, 0.0, a.sin() * r);
                        }
                    }
                    spot.y = w.world.surface_height(spot, spot.y + 30.0, 40.0, &w.ground);
                    b.landing = Some(spot);
                } else if down {
                    b.wheel = false;
                    // Down round home: a duck onto the water, if there is open water there.
                    let mut spot = home;
                    for k in 0..6 {
                        let a = mind.random() * TAU;
                        let r = 8.0 * mind.random().sqrt();
                        spot = home
                            + DVec3::new(a.cos() as f64 * r as f64, 0.0, a.sin() as f64 * r as f64);
                        if !ways.swimmer || k == 5 {
                            break;
                        }
                        if w.water
                            .sample(spot)
                            .is_some_and(|q| q.depth > crate::birds::SWIM_DEPTH_M + 0.1)
                        {
                            break;
                        }
                    }
                    spot.y = w.world.surface_height(spot, spot.y + 30.0, 40.0, &w.ground);
                    if let Some(q) = w.water.sample(spot).filter(|_| ways.swimmer)
                        && q.depth > crate::birds::SWIM_DEPTH_M
                    {
                        spot.y = q.surface_height;
                    }
                    b.landing = Some(spot);
                }
            }
            acc = acc.clamp_length_max(16.0);
            b.velocity += acc * dt;
            let speed = b.velocity.length();
            let max = if b.bound.is_some() {
                ways.speed * if b.commute { 1.3 } else { 1.0 }
            } else {
                11.0
            };
            let min = if b.landing.is_some() { 0.0 } else { 4.0 };
            if speed > max {
                b.velocity *= max / speed;
            } else if speed < min && speed > 1e-3 {
                b.velocity *= min / speed;
            }
            let mut p = pos + (b.velocity * dt).as_dvec3();
            if p.y < floor + 0.05 && b.landing.is_none() {
                p.y = floor + 0.05;
                b.velocity.y = b.velocity.y.max(2.0);
            }
            t.translation = p;
            let v = b.velocity;
            if v.length() > 0.5 {
                let yaw = (-v.x).atan2(-v.z);
                let pitch = (v.y / v.length()).asin() * 0.6;
                // Roll into the turn: the wing on the inside of the turn goes down (+z is
                // backward, so a positive roll lifts the right wing, for a turn to the left).
                let left = Vec3::new(v.z, 0.0, -v.x).normalize_or_zero();
                let bank = (acc.dot(left) * 0.06).clamp(-0.8, 0.8);
                t.rotation = Quat::from_rotation_y(yaw)
                    * Quat::from_rotation_x(pitch)
                    * Quat::from_rotation_z(bank);
            }
            let flap_rate = if v.y > 0.5 || airborne < 1.5 {
                if soars { 7.0 } else { 18.0 }
            } else if soars {
                // Gliding: a slow beat now and then.
                1.2
            } else {
                9.0
            };
            b.flap = (b.flap + flap_rate * dt) % TAU;
            loco.velocity = v;
            loco.mode = LocomotionMode::Air;
            loco.grounded = false;
        }
        _ => {
            mind.set(AnimalState::Perched, now);
        }
    }
}

/// A rook flock gathered short of the roost goes in once dusk is this far through (0..1: least,
/// plus up to); one that leaves later than the least goes straight in.
pub const STAGE_GO: (f32, f32) = (0.6, 0.2);
/// Starlings wheeling over the roost drop into it once dusk is this far through.
pub const WHEEL_DARK: f32 = 0.85;

/// A bird coming in to land starts its landing (the body's `fly` off) this far from its spot.
pub const LAND_FLARE_M: f64 = 2.5;

/// A soaring bird (an eagle, a vulture) sits this long, s (least, plus up to), circles this
/// high over the ground and this wide, and stays up this long.
pub const SOAR_SIT_S: (f64, f64) = (20.0, 60.0);
pub const SOAR_HEIGHT_M: f64 = 45.0;
pub const SOAR_RADIUS_M: f32 = 40.0;
pub const SOAR_FOR_S: (f32, f32) = (60.0, 120.0);

/// 0..1, fixed for a seed and a salt.
fn spread(seed: u64, salt: u64) -> f32 {
    (engine_core::math::hash_u64(seed ^ salt.wrapping_mul(0x9e37_79b9_7f4a_7c15)) >> 40) as f32
        / (1u64 << 24) as f32
}

/// When a wolf's or dog's jaws shut after its lunge starts (the animation module's
/// `attack_light` lunge sends its "bite" event 0.34 s in): the damage lands then.
pub const JAWS_SHUT_S: f64 = 0.35;

/// Wolves' bites and boars' tusks land as damage: a boar's tusks at once, a wolf's or dog's
/// jaws when they shut ([`JAWS_SHUT_S`] after the lunge starts), unless it died meanwhile.
pub(crate) fn animal_bites(
    mut q: Query<(Entity, &Animal, &Transform, &NpcClock, &mut AnimalMind)>,
    mut damage: MessageWriter<DamageEvent>,
    mut triggers: MessageWriter<AnimationTrigger>,
) {
    for (e, animal, t, clock, mut mind) in &mut q {
        let now = clock.now;
        let blow = |target: Entity, amount: f32| DamageEvent {
            target,
            amount,
            kind: DamageKind::Slash,
            point: t.translation + DVec3::Y * 0.6,
            impulse: (t.forward() * 120.0),
            source: Some(e),
        };
        if let Some((target, amount, at)) = mind.bite_due
            && now >= at
        {
            mind.bite_due = None;
            if mind.state != AnimalState::Dead {
                damage.write(blow(target, amount));
            }
        }
        let Some(target) = mind.bite.take() else {
            continue;
        };
        let amount = if mind.bite_with > 0.0 {
            std::mem::take(&mut mind.bite_with)
        } else {
            animal.species.traits().bite
        };
        triggers.write(AnimationTrigger {
            entity: e,
            name: "attack_light".into(),
        });
        if matches!(animal.species, Species::Wolf | Species::Dog) {
            // One bite at a time: a new lunge lands the one still in the air at once.
            if let Some((was, hard, _)) = mind.bite_due.take() {
                damage.write(blow(was, hard));
            }
            mind.bite_due = Some((target, amount, now + JAWS_SHUT_S));
        } else {
            damage.write(blow(target, amount));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deer_at(pos: DVec3, state: AnimalState, flee_dir: Vec3) -> Snap {
        Snap {
            species: Species::Deer,
            young: false,
            male: false,
            pos,
            vel: Vec3::ZERO,
            state,
            age: 1.0,
            flee_dir,
            prey: None,
            dead: false,
            sensed: true,
            threat_pos: None,
            herd: Some(1),
            hurt: 0.0,
            straggle: 0.0,
            placed: false,
            chasing: None,
            gave_up: None,
            fold: None,
            calls: false,
            shelter: None,
            raptor: false,
            carcass: None,
            mob: None,
            head_up: false,
            scan_age: 99.0,
            mother: None,
            calling: false,
            wants: false,
            race_to: None,
            facing: Vec3::NEG_Z,
            rut: 0.0,
            vigour: 0.7,
            contest: None,
            herding: None,
            harem: None,
            beaten: false,
            seed: 0.5,
            groom: None,
            driving: None,
            warren: None,
            below: false,
            bolting: false,
            thumped: false,
            creep: false,
            lair: None,
            wallow_at: None,
            chorus: None,
            howled: None,
            pack_mark: None,
            greeting: None,
            lone: false,
            field: None,
        }
    }

    #[test]
    fn a_chased_deer_is_cut_off_from_its_herd() {
        // A deer running north (+Z), its herd 10 m off to the east (+X) running east, and
        // one mate brushing past it 1 m to the west.
        let id = |k| Entity::from_raw_u32(k).unwrap();
        let me = id(1);
        let mut snaps = HashMap::new();
        snaps.insert(me, deer_at(DVec3::ZERO, AnimalState::Flee, Vec3::Z));
        for k in 0..3 {
            let at = DVec3::new(10.0, 0.0, f64::from(k) * 2.0 - 2.0);
            snaps.insert(id(2 + k), deer_at(at, AnimalState::Flee, Vec3::X));
        }
        let mates: Vec<Entity> = (1..5).map(id).collect();
        // Running with its herd, it is drawn east, toward the herd's middle and the way the
        // herd runs.
        let free = with_herd(true, false, me, DVec3::ZERO, &mates, &snaps);
        assert!(free.x > 1.0, "a free deer runs with its herd: {free}");
        // Run down by the pack, nothing of that: no pull and no alignment at all.
        let cut = with_herd(true, true, me, DVec3::ZERO, &mates, &snaps);
        assert_eq!(cut, Vec3::ZERO, "the chased deer is cut off from its herd");
        // It still keeps clear of a mate it brushes past, and only that.
        snaps.insert(
            id(5),
            deer_at(DVec3::new(-1.0, 0.0, 0.0), AnimalState::Flee, Vec3::X),
        );
        let mates: Vec<Entity> = (1..6).map(id).collect();
        let cut = with_herd(true, true, me, DVec3::ZERO, &mates, &snaps);
        assert!(
            (cut - Vec3::new(0.6, 0.0, 0.0)).length() < 1e-5,
            "it only keeps clear of the mate beside it: {cut}"
        );
    }

    #[test]
    fn species_round_trip_and_factions() {
        for s in Species::ALL {
            assert_eq!(Species::parse(s.name()), Some(s));
        }
        assert_eq!(Species::Wolf.faction(), Faction::PREDATOR);
        assert_eq!(Species::Deer.faction(), Faction::PREY);
        assert!(Species::Deer.is_prey() && !Species::Wolf.is_prey());
        // Deer outrun wolves in a sprint; wolves outlast them.
        let (deer, wolf) = (Species::Deer, Species::Wolf);
        assert!(deer.motor().sprint_speed > wolf.motor().sprint_speed);
        assert!(deer.traits().stamina_drain > wolf.traits().stamina_drain);
        // Boars are prey that fights back, and wolves run them down.
        let boar = Species::Boar;
        assert_eq!(boar.faction(), Faction::PREY);
        assert!(boar.is_prey() && boar.traits().bite > 0.0);
        assert!(wolf.motor().sprint_speed > boar.motor().sprint_speed);
    }

    #[test]
    fn grazing_steps_lean_a_little_toward_a_worn_trail() {
        /// A worn trail along z = 2.5.
        struct Trail;
        impl engine_world::WearQuery for Trail {
            fn wear(&self, p: DVec3) -> f32 {
                (1.0 - ((p.z - 2.5).abs() as f32 - 0.5)).clamp(0.0, 1.0)
            }
        }
        let wear = GroundWear(std::sync::Arc::new(Trail));
        let pos = DVec3::ZERO;
        // Heading along +X with the trail off to +Z: it turns toward the trail, a little.
        let dir = lean_to_wear(Some(&wear), pos, Vec3::X);
        assert!(dir.z > 0.05, "{dir}");
        assert!(dir.angle_between(Vec3::X) <= 0.31, "{dir}");
        assert!((dir.length() - 1.0).abs() < 1e-4);
        // Heading away from it, it still mostly goes its own way.
        let away = lean_to_wear(Some(&wear), pos, -Vec3::Z);
        assert!(away.z < -0.9, "{away}");
        // Without worn ground (or with none near), headings are left alone.
        assert_eq!(lean_to_wear(None, pos, Vec3::X), Vec3::X);
        let untouched = GroundWear::default();
        assert_eq!(lean_to_wear(Some(&untouched), pos, Vec3::X), Vec3::X);
    }

    #[test]
    fn horses_and_foxes_have_their_own_calls() {
        // Startled into flight, a horse whinnies.
        let mut m = AnimalMind {
            state: AnimalState::Flee,
            ..Default::default()
        };
        let call = animal_call(Species::Horse, AnimalState::Graze, None, &mut m, 10.0);
        assert_eq!(call, Some(("whinny", 0.8)));
        // Hurt, a fox and a rabbit scream.
        for sp in [Species::Fox, Species::Rabbit] {
            let mut m = AnimalMind {
                yelp: true,
                ..Default::default()
            };
            let call = animal_call(sp, AnimalState::Graze, None, &mut m, 10.0);
            assert_eq!(call, Some(("scream", 1.0)));
        }
        // Over a long while, a grazing horse nickers and snorts; a fox barks at night, never
        // by day.
        let said = |sp: Species, state: AnimalState, day: DayPart| {
            let mut m = AnimalMind {
                state,
                day: Some(day),
                rng: 7,
                ..Default::default()
            };
            let mut heard = Vec::new();
            for i in 0..4000 {
                let now = i as f64 * 0.5;
                if let Some((c, _)) = animal_call(sp, state, None, &mut m, now) {
                    heard.push(c);
                }
            }
            heard
        };
        let horse = said(Species::Horse, AnimalState::Graze, DayPart::Morning);
        assert!(
            horse.contains(&"nicker") && horse.contains(&"snort"),
            "{horse:?}"
        );
        let fox = said(Species::Fox, AnimalState::Wander, DayPart::Night);
        assert!(fox.contains(&"bark"), "{fox:?}");
        assert!(said(Species::Fox, AnimalState::Wander, DayPart::Midday).is_empty());
    }
}
