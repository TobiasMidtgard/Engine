//! Ambient life (the Valley's roads, Tobias 12-05: "more life through plants and animals"):
//! the animals a walker would meet, chosen for each spot by what grows there, the season and
//! the hour, and placed around the player as they go.
//!
//! * **Cells.** The world is cut into square cells ([`AmbientLife::cell_m`]). A cell that comes
//!   within [`AmbientLife::spawn_max_m`] of a focus is looked at once: what kind of place it is
//!   ([`Habitat`]) and, for each row of the life table, whether that life is there now. The
//!   roll is a hash of the world seed, the cell, the row, the game day and the part of the day
//!   (Horizon Zero Dawn's placement ids), so the same field at the same hour holds the same
//!   deer, and a reload reshuffles nothing. A cell that falls behind past
//!   [`AmbientLife::forget_m`] lets its animals go (they are out of sight by then) and is
//!   looked at afresh when the player comes back.
//! * **Where.** The habitat comes from what other modules publish through `engine_world`: the
//!   ground cover foliage grew (`GroundCover`: grazed turf, meadow, dry grass, heather), the
//!   woods (`ForestCover`: how closed, spruce or broadleaf), the creeks (`Creeks`), and the
//!   places people use (`UseSpot`s: a farmyard, a field; a sheep fold). A cell open itself
//!   with woods close by is woods' edge, where roe deer step out at dusk.
//! * **What.** [`LIFE`] (from the research brief, scratchpad research-wildlife.md): sheep and
//!   horses at grass from spring to autumn, flocks of field birds by day, hares and roe deer
//!   in the open at dawn and dusk, foxes from dusk to dawn, boar sounders and red deer in the
//!   woods (stags with their hinds in the autumn rut, piglets in spring), and seldom a wolf
//!   pack in winter or a bear in summer. Now and then, on a farm road by day, a drove: a
//!   shepherd and a dog walking a flock on to new grass ([`crate::drove`]), most of them
//!   coming toward the walker. Livestock stays in in snow; birds sit out the rain.
//!   Cells near a road are livelier (the walker sees them); far from one, half as much.
//! * **How many.** At most [`AmbientLife::max_animals`] at once; none appears within
//!   [`AmbientLife::spawn_min_m`] of a focus. Nothing is guaranteed: "rare beats constant".
//!
//! Opt-in: insert [`AmbientLife`] to have it (the showcase meadow and the RPG's Valley).

use bevy_platform::collections::HashMap;

use engine_core::math::hash_u64;
use engine_core::prelude::*;
use engine_world::{
    Biome, BiomeMap, Creeks, ForestCover, GameClock, Ground, GroundCover, LocomotionState,
    MoveIntent, SimulationFocus, SpotKind, UseSpot, Water, WeatherState, WorldShift,
};

use crate::agent::{Npc, NpcMotor, NpcWeapon};
use crate::drove::{Drove, Droven, Shepherd};
use crate::raid::Fold;
use crate::roads::NavRoads;
use crate::visuals::StandIn;
use crate::wildlife::{Animal, AnimalMind, AnimalState, Herd, Species};

/// Ambient life around the player: insert it to have animals placed by habitat, season and
/// hour (see the module docs).
#[derive(Resource, Debug, Clone)]
pub struct AmbientLife {
    pub seed: u64,
    /// Cell size, m.
    pub cell_m: f64,
    /// No animal appears nearer a focus than this (m), nor is a cell looked at farther.
    pub spawn_min_m: f64,
    pub spawn_max_m: f64,
    /// A cell this far from every focus lets its animals go.
    pub forget_m: f64,
    pub max_animals: usize,
    /// Multiplies every chance in the table.
    pub density: f32,
}

impl Default for AmbientLife {
    fn default() -> Self {
        Self {
            seed: 0xa1b1e,
            cell_m: 64.0,
            spawn_min_m: 40.0,
            spawn_max_m: 170.0,
            forget_m: 260.0,
            max_animals: 48,
            density: 1.0,
        }
    }
}

/// What kind of place a cell is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Habitat {
    /// Grazed grass near a farm or fold.
    Pasture,
    /// Open grassland, hay meadow.
    Meadow,
    /// A worked field.
    Field,
    /// Dry grass and heather on knolls and ridges.
    Heath,
    /// Open ground with woods close by.
    Edge,
    /// Broadleaf or mixed woods.
    Broadleaf,
    /// Spruce and pine.
    Conifer,
    /// By a creek, or in a sedge marsh.
    Creek,
    /// Bare rock, sand or scree: little lives there.
    Barren,
    /// Among houses, barns and sheds.
    Farmyard,
}

/// When in the day a row of the table is out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hours {
    Any,
    /// Daylight, dawn and dusk.
    Light,
    /// Full day only.
    Day,
    /// Dawn and dusk.
    Twilight,
    /// Dusk, night and dawn.
    Dark,
    Night,
}

/// The part of the day at `hour`: 0 night, 1 dawn, 2 day, 3 dusk.
pub fn day_part(hour: f64) -> u8 {
    match hour {
        h if (4.5..7.5).contains(&h) => 1,
        h if (7.5..18.0).contains(&h) => 2,
        h if (18.0..21.5).contains(&h) => 3,
        _ => 0,
    }
}

impl Hours {
    fn has(self, part: u8) -> bool {
        match self {
            Hours::Any => true,
            Hours::Light => part != 0,
            Hours::Day => part == 2,
            Hours::Twilight => part == 1 || part == 3,
            Hours::Dark => part != 2,
            Hours::Night => part == 0,
        }
    }
}

/// Months as bits, January the lowest.
const ALL_YEAR: u16 = 0xfff;
const fn months(from: u16, to: u16) -> u16 {
    // Inclusive, 1-based, wrapping the year's end.
    let mut m = 0;
    let mut k = from;
    loop {
        m |= 1 << (k - 1);
        if k == to {
            break;
        }
        k = if k == 12 { 1 } else { k + 1 };
    }
    m
}

/// One row of the life table.
#[derive(Debug, Clone, Copy)]
pub struct Life {
    pub species: Species,
    pub habitats: &'static [Habitat],
    /// The kinds of country it lives in ([`Biome`] bits; see [`biomes`]). Without a biome map
    /// the land counts as [`Biome::Temperate`].
    pub biomes: u16,
    /// How many, at least and at most.
    pub group: (u32, u32),
    /// Chance a cell of the habitat holds it, at the hours and months it is out.
    pub chance: f32,
    pub hours: Hours,
    pub months: u16,
    /// How far from where it appears it roams, m.
    pub range: f32,
    /// The first of the group is a male (a stag with his hinds, a tusker).
    pub male_first: bool,
    /// All the group are grown males (red deer stags outside the rut, in a bachelor group).
    pub stags: bool,
    /// Months it has young with it (some of the group are young).
    pub young: u16,
    /// Livestock: kept in in snow.
    pub stock: bool,
    /// Its size against the species' (a chamois is a small deer, a pony a small horse, an
    /// eagle a big bird).
    pub scale: f32,
    /// Multiplies its flight distance (wild ponies are warier than a farm's horses).
    pub skittish: f32,
    /// Its stand-in's colour (sRGB hex): a rook black, a gull white.
    pub color: Option<u32>,
    /// Rides the thermals ([`Animal::soars`]).
    pub soars: bool,
    /// The animation module's body for it ([`Animal::breed`]): a bird's gull, heron, eagle.
    pub breed: Option<&'static str>,
    /// Placed by a road, it is put on one side with its home across it, so it crosses ahead
    /// of the walker (roe deer at dusk).
    pub crosses: bool,
    /// A drove: the flock is put on a road with a working dog and a shepherd, walking it on
    /// to new grass ([`crate::drove`]).
    pub drove: bool,
    /// Rabbits at a warren: they live round its holes where they were placed
    /// ([`crate::warren`]).
    pub warren: bool,
}

/// Biomes as bits, for [`Life::biomes`].
pub const fn biomes(list: &[Biome]) -> u16 {
    let mut m = 0u16;
    let mut i = 0;
    while i < list.len() {
        m |= 1 << list[i] as u16;
        i += 1;
    }
    m
}

const ANY_BIOME: u16 = (1 << Biome::COUNT) - 1;

const fn life(
    species: Species,
    habitats: &'static [Habitat],
    group: (u32, u32),
    chance: f32,
    hours: Hours,
) -> Life {
    Life {
        species,
        habitats,
        biomes: ANY_BIOME,
        group,
        chance,
        hours,
        months: ALL_YEAR,
        range: 30.0,
        male_first: false,
        stags: false,
        young: 0,
        stock: false,
        scale: 1.0,
        skittish: 1.0,
        color: None,
        soars: false,
        crosses: false,
        breed: None,
        drove: false,
        warren: false,
    }
}

use Biome as B;
use Habitat::*;

/// Green lowland country, woods and fields.
const LOWLAND: u16 = biomes(&[
    B::Temperate,
    B::Foothills,
    B::OldForest,
    B::Farmland,
    B::Downland,
    B::MarshWood,
    B::Moorland,
]);
/// Where boar root.
const BOAR_LAND: u16 = biomes(&[
    B::Temperate,
    B::Foothills,
    B::OldForest,
    B::MarshWood,
    B::Farmland,
    B::Mediterranean,
    B::Delta,
]);
/// Grass and stubble that field birds work.
const FIELD_BIRDS: u16 = biomes(&[
    B::Temperate,
    B::Foothills,
    B::Downland,
    B::Steppe,
    B::Mediterranean,
    B::Delta,
]);
/// Open country hares live in.
const HARE_LAND: u16 = biomes(&[
    B::Temperate,
    B::Foothills,
    B::Alpine,
    B::Farmland,
    B::Downland,
    B::Moorland,
    B::Steppe,
    B::DryHills,
]);
/// Where sheep are put out to grass.
const SHEEP_LAND: u16 = biomes(&[
    B::Temperate,
    B::Foothills,
    B::Alpine,
    B::Moorland,
    B::DryHills,
    B::Mediterranean,
]);
/// Wild enough for wolves.
const WOLF_LAND: u16 = biomes(&[
    B::Foothills,
    B::Alpine,
    B::OldForest,
    B::Moorland,
    B::Steppe,
    B::DryHills,
]);
/// High, rocky country: chamois on the crags.
const CRAGS: u16 = biomes(&[B::Alpine, B::Foothills, B::DryHills]);
/// Wet country: herons, ducks.
const WETLAND: u16 = biomes(&[B::MarshWood, B::Delta, B::Temperate, B::OldForest]);

/// A rook or crow, a raven: black.
const BLACK: Option<u32> = Some(0x1d1d22);

/// The life table (densities after the research brief: roe deer are the commonest large
/// animal of farmland and wood edges, out at dawn and dusk; a fox is seen at dawn and dusk; a
/// boar sounder is 4-20 with the young in spring; the red deer rut is September to November;
/// sheep are out April to October; flocks of field birds grow big in winter), and each kind of
/// country's own (Planets and terrain's split by road: chamois and eagles up the Crown Road,
/// wild ponies and grouse on the moor, rooks on the farmland, herons and gulls in the marsh
/// and delta, horse herds on the steppe, vultures over the desert).
pub const LIFE: &[Life] = &[
    // Roe deer at the woods' edge and out in the fields at dawn and dusk; a few by day; bigger
    // groups on the winter fields.
    Life {
        range: 35.0,
        young: months(5, 7),
        biomes: LOWLAND,
        crosses: true,
        ..life(
            Species::Deer,
            &[Edge, Field, Meadow],
            (1, 3),
            0.32,
            Hours::Twilight,
        )
    },
    Life {
        range: 25.0,
        biomes: LOWLAND,
        ..life(
            Species::Deer,
            &[Edge, Broadleaf, Meadow],
            (1, 2),
            0.14,
            Hours::Day,
        )
    },
    Life {
        range: 40.0,
        months: months(11, 2),
        biomes: LOWLAND,
        ..life(Species::Deer, &[Field, Edge], (3, 6), 0.18, Hours::Light)
    },
    // Roe coming down to drink at dawn and dusk; birds along the water by day.
    Life {
        range: 20.0,
        biomes: LOWLAND,
        ..life(Species::Deer, &[Creek], (1, 3), 0.30, Hours::Twilight)
    },
    Life {
        range: 12.0,
        biomes: ANY_BIOME & !biomes(&[B::Desert]),
        ..life(Species::Bird, &[Creek], (2, 5), 0.30, Hours::Light)
    },
    // On bare ground, a pair of ravens by day and seldom a hare at night.
    Life {
        range: 40.0,
        color: BLACK,
        scale: 1.9,
        breed: Some("raven"),
        ..life(Species::Bird, &[Barren], (2, 3), 0.15, Hours::Light)
    },
    Life {
        range: 20.0,
        biomes: HARE_LAND,
        ..life(Species::Rabbit, &[Barren], (1, 1), 0.06, Hours::Dark)
    },
    // Red deer: a stag with his hinds in the autumn rut, hinds and calves otherwise; most in
    // the old forest and on the moor.
    Life {
        range: 50.0,
        male_first: true,
        months: months(9, 11),
        biomes: biomes(&[
            B::Foothills,
            B::OldForest,
            B::Moorland,
            B::Alpine,
            B::Temperate,
        ]),
        ..life(
            Species::Deer,
            &[Broadleaf, Conifer, Heath, Edge],
            (4, 8),
            0.12,
            Hours::Dark,
        )
    },
    Life {
        range: 50.0,
        young: months(6, 9),
        months: months(12, 8),
        biomes: biomes(&[B::Foothills, B::OldForest, B::Moorland, B::Alpine]),
        ..life(
            Species::Deer,
            &[Broadleaf, Conifer, Heath, Meadow],
            (3, 6),
            0.12,
            Hours::Dark,
        )
    },
    // Boar: a sounder rooting in the woods and at the field edge from dusk on.
    Life {
        range: 40.0,
        young: months(4, 8),
        biomes: BOAR_LAND,
        crosses: true,
        ..life(
            Species::Boar,
            &[Broadleaf, Edge, Field, Creek],
            (3, 7),
            0.12,
            Hours::Dark,
        )
    },
    Life {
        range: 30.0,
        male_first: true,
        biomes: BOAR_LAND,
        ..life(
            Species::Boar,
            &[Broadleaf, Conifer],
            (1, 1),
            0.05,
            Hours::Any,
        )
    },
    // Hares in the open, lying up by day.
    Life {
        range: 14.0,
        biomes: HARE_LAND,
        ..life(
            Species::Rabbit,
            &[Meadow, Field, Heath, Pasture],
            (1, 2),
            0.30,
            Hours::Dark,
        )
    },
    Life {
        range: 10.0,
        biomes: HARE_LAND,
        ..life(
            Species::Rabbit,
            &[Meadow, Field, Heath],
            (1, 1),
            0.12,
            Hours::Day,
        )
    },
    // A fox mousing in the meadow, or about the farm at night (foxes live everywhere).
    Life {
        range: 40.0,
        ..life(
            Species::Fox,
            &[Meadow, Field, Edge, Heath, Pasture, Creek],
            (1, 1),
            0.12,
            Hours::Dark,
        )
    },
    Life {
        range: 30.0,
        ..life(Species::Fox, &[Farmyard], (1, 1), 0.10, Hours::Night)
    },
    // Flocks of small field birds by day (bigger in winter), and in the farmyard.
    Life {
        range: 15.0,
        months: months(3, 10),
        biomes: FIELD_BIRDS,
        ..life(
            Species::Bird,
            &[Field, Pasture, Meadow, Farmyard],
            (6, 12),
            0.40,
            Hours::Light,
        )
    },
    Life {
        range: 20.0,
        months: months(11, 2),
        biomes: FIELD_BIRDS,
        ..life(
            Species::Bird,
            &[Field, Pasture, Meadow, Farmyard],
            (12, 24),
            0.45,
            Hours::Light,
        )
    },
    // Sheep at grass from spring to autumn (lambs in spring), on the heath too; by the
    // farm in winter. The downs are sheep country: big flocks on the turf all year but deep
    // winter.
    Life {
        range: 22.0,
        months: months(4, 10),
        young: months(4, 5),
        stock: true,
        biomes: SHEEP_LAND,
        ..life(
            Species::Sheep,
            &[Pasture, Heath],
            (6, 12),
            0.45,
            Hours::Light,
        )
    },
    Life {
        range: 30.0,
        months: months(3, 12),
        young: months(3, 5),
        stock: true,
        biomes: biomes(&[B::Downland]),
        ..life(
            Species::Sheep,
            &[Pasture, Meadow, Heath, Field],
            (10, 18),
            0.55,
            Hours::Light,
        )
    },
    Life {
        range: 12.0,
        months: months(11, 3),
        stock: true,
        ..life(Species::Sheep, &[Farmyard], (3, 6), 0.35, Hours::Day)
    },
    // A drove on the farm road: a shepherd and a dog walking a flock on to new grass, by day
    // from spring to autumn (one at a time).
    Life {
        range: 25.0,
        months: months(4, 10),
        young: months(4, 5),
        stock: true,
        biomes: SHEEP_LAND | biomes(&[B::Downland, B::Farmland]),
        drove: true,
        ..life(
            Species::Sheep,
            &[Pasture, Meadow, Field, Heath],
            (16, 28),
            0.04,
            Hours::Day,
        )
    },
    // Rats about the yard at night.
    Life {
        range: 8.0,
        ..life(Species::Rat, &[Farmyard], (1, 3), 0.25, Hours::Night)
    },
    // Horses in the paddock.
    Life {
        range: 20.0,
        stock: true,
        biomes: biomes(&[B::Temperate, B::Farmland, B::Foothills, B::Downland]),
        ..life(Species::Horse, &[Pasture], (2, 4), 0.35, Hours::Light)
    },
    Life {
        range: 10.0,
        stock: true,
        ..life(Species::Horse, &[Farmyard], (1, 2), 0.30, Hours::Day)
    },
    // Seldom: a wolf pack in the deep woods at night (more in winter), a bear in summer.
    Life {
        range: 60.0,
        biomes: WOLF_LAND,
        ..life(
            Species::Wolf,
            &[Conifer, Broadleaf, Heath],
            (3, 5),
            0.03,
            Hours::Night,
        )
    },
    Life {
        range: 60.0,
        months: months(11, 2),
        biomes: WOLF_LAND,
        ..life(
            Species::Wolf,
            &[Conifer, Broadleaf, Edge, Heath],
            (3, 6),
            0.05,
            Hours::Dark,
        )
    },
    Life {
        range: 50.0,
        months: months(4, 10),
        biomes: biomes(&[B::OldForest, B::Foothills, B::Alpine]),
        ..life(
            Species::Bear,
            &[Conifer, Broadleaf],
            (1, 1),
            0.03,
            Hours::Any,
        )
    },
    // ------------------------------------------------------------ each country's own
    // Chamois on the high pastures and crags: small, quick, in herds of nannies and kids.
    Life {
        range: 45.0,
        scale: 0.62,
        skittish: 1.3,
        young: months(6, 9),
        biomes: CRAGS,
        breed: Some("chamois"),
        ..life(
            Species::Deer,
            &[Heath, Barren, Pasture, Meadow, Conifer],
            (3, 8),
            0.30,
            Hours::Light,
        )
    },
    // Ibex above the chamois, on the bare rock: a billy with his nannies, slow to run (they
    // let walkers near).
    Life {
        range: 35.0,
        scale: 0.8,
        skittish: 0.6,
        male_first: true,
        young: months(6, 9),
        biomes: biomes(&[B::Alpine]),
        breed: Some("ibex"),
        ..life(Species::Deer, &[Barren, Heath], (3, 7), 0.25, Hours::Light)
    },
    // Goats on the dry hills and the Sun Road's scrub: a herd browsing about the farms and
    // the open slopes, all year but in snow.
    Life {
        range: 30.0,
        young: months(2, 4),
        stock: true,
        biomes: biomes(&[B::Mediterranean, B::DryHills]),
        breed: Some("goat"),
        ..life(
            Species::Sheep,
            &[Farmyard, Heath, Pasture, Barren, Field],
            (4, 10),
            0.35,
            Hours::Light,
        )
    },
    // An eagle (or a buzzard lower down) sitting out on a knoll.
    Life {
        range: 80.0,
        scale: 3.4,
        color: Some(0x4a3424),
        breed: Some("eagle"),
        soars: true,
        biomes: biomes(&[B::Alpine, B::Foothills, B::Moorland, B::DryHills]),
        ..life(
            Species::Bird,
            &[Heath, Barren, Meadow, Pasture],
            (1, 1),
            0.10,
            Hours::Day,
        )
    },
    // Wild ponies on the moor, wary; red grouse in the heather.
    Life {
        range: 60.0,
        scale: 0.78,
        skittish: 6.0,
        young: months(5, 8),
        biomes: biomes(&[B::Moorland]),
        breed: Some("pony"),
        // A band: a stallion with his mares.
        male_first: true,
        ..life(
            Species::Horse,
            &[Heath, Meadow, Pasture, Creek],
            (4, 9),
            0.30,
            Hours::Any,
        )
    },
    Life {
        range: 20.0,
        scale: 1.5,
        color: Some(0x6b3a22),
        breed: Some("grouse"),
        biomes: biomes(&[B::Moorland, B::DryHills]),
        ..life(Species::Bird, &[Heath], (2, 5), 0.35, Hours::Light)
    },
    // Rooks and crows on the farmland's fields, in big black flocks.
    Life {
        range: 25.0,
        scale: 1.7,
        color: BLACK,
        breed: Some("rook"),
        biomes: biomes(&[B::Farmland, B::Temperate, B::Downland]),
        ..life(
            Species::Bird,
            &[Field, Meadow, Pasture],
            (6, 14),
            0.40,
            Hours::Light,
        )
    },
    // A grey heron stalking the shallows; ducks on the water's edge.
    Life {
        range: 20.0,
        scale: 3.0,
        color: Some(0x8a9299),
        breed: Some("heron"),
        biomes: WETLAND,
        ..life(Species::Bird, &[Creek], (1, 2), 0.35, Hours::Light)
    },
    Life {
        range: 15.0,
        scale: 1.5,
        color: Some(0x5b4a33),
        breed: Some("mallard"),
        biomes: WETLAND,
        ..life(Species::Bird, &[Creek, Meadow], (3, 8), 0.30, Hours::Light)
    },
    // Gulls over the delta's mud and the coast.
    Life {
        range: 30.0,
        scale: 1.9,
        color: Some(0xe9e9e4),
        breed: Some("gull"),
        biomes: biomes(&[B::Delta, B::Moorland, B::Mediterranean]),
        ..life(
            Species::Bird,
            &[Creek, Meadow, Barren, Heath],
            (4, 10),
            0.35,
            Hours::Light,
        )
    },
    // Herds of wild horses on the steppe; ravens.
    Life {
        range: 80.0,
        scale: 0.88,
        skittish: 8.0,
        young: months(5, 8),
        biomes: biomes(&[B::Steppe]),
        breed: Some("wild_horse"),
        // A band: a stallion with his mares.
        male_first: true,
        ..life(
            Species::Horse,
            &[Heath, Meadow, Pasture, Barren],
            (5, 12),
            0.30,
            Hours::Any,
        )
    },
    Life {
        range: 60.0,
        scale: 1.9,
        color: BLACK,
        breed: Some("raven"),
        biomes: biomes(&[B::Steppe, B::DryHills, B::Alpine]),
        ..life(
            Species::Bird,
            &[Heath, Meadow, Barren],
            (2, 4),
            0.20,
            Hours::Light,
        )
    },
    // Vultures down on the sand and rock: little else shows in the desert by day.
    Life {
        range: 80.0,
        scale: 4.2,
        color: Some(0x3a2c22),
        breed: Some("vulture"),
        soars: true,
        biomes: biomes(&[B::Desert, B::DryHills, B::Mediterranean]),
        ..life(
            Species::Bird,
            &[Barren, Heath, Meadow],
            (2, 5),
            0.15,
            Hours::Day,
        )
    },
    // A stag with no hinds of his own in the rut, roaming to take another's.
    Life {
        range: 90.0,
        male_first: true,
        months: months(9, 11),
        biomes: biomes(&[B::Foothills, B::OldForest, B::Moorland, B::Temperate]),
        ..life(
            Species::Deer,
            &[Broadleaf, Conifer, Heath, Edge, Meadow],
            (1, 1),
            0.05,
            Hours::Dark,
        )
    },
    // A rabbit warren on short grass by a hedge or a wood's edge: up at dusk, below by day.
    Life {
        range: 14.0,
        warren: true,
        biomes: biomes(&[B::Temperate, B::Moorland, B::Foothills, B::Mediterranean]),
        ..life(
            Species::Rabbit,
            &[Pasture, Meadow, Edge, Heath],
            (4, 7),
            0.10,
            Hours::Any,
        )
    },
    // Red deer stags outside the rut, in bachelor groups of their own, apart from the hinds
    // and on the rougher ground ([`crate::deer`]).
    Life {
        range: 50.0,
        stags: true,
        months: months(12, 8),
        biomes: biomes(&[B::Foothills, B::OldForest, B::Moorland, B::Alpine]),
        ..life(
            Species::Deer,
            &[Heath, Conifer, Broadleaf],
            (2, 6),
            0.06,
            Hours::Dark,
        )
    },
];

/// Where it is: what the published fields say about a spot.
#[derive(Debug, Clone, Copy, Default)]
pub struct Spot {
    /// Woods: canopy 0..1 and the conifer share, here and the most of four points 40 m round.
    pub woods: f32,
    pub conifer: f32,
    pub woods_near: f32,
    /// The ground cover's kind, if foliage has painted here.
    pub cover: Option<engine_world::CoverKind>,
    /// Metres to a creek, if one is within reach.
    pub creek_m: Option<f32>,
    /// People's places within reach: houses and barns, fields worked, a fold.
    pub farm: bool,
    pub field: bool,
    pub fold: bool,
}

/// The habitat a [`Spot`] is.
pub fn habitat(s: &Spot) -> Habitat {
    use engine_world::CoverKind as C;
    if s.creek_m.is_some_and(|d| d < 25.0) && s.woods < 0.6 {
        return Creek;
    }
    if s.farm {
        return Farmyard;
    }
    if s.woods >= 0.55 {
        return if s.conifer >= 0.6 { Conifer } else { Broadleaf };
    }
    if s.field {
        return Field;
    }
    match s.cover {
        Some(C::Bare) if s.woods < 0.15 && s.woods_near < 0.3 => return Barren,
        Some(C::Sedge) => return Creek,
        Some(C::Heather | C::DryGrass) => return Heath,
        Some(C::Turf | C::Forbs) if s.woods_near < 0.5 => return Pasture,
        _ => {}
    }
    if s.fold {
        return Pasture;
    }
    if s.woods >= 0.15 || s.woods_near >= 0.5 {
        return Edge;
    }
    Meadow
}

/// What a cell holds this part of this day: each row's roll.
pub fn rolls(
    seed: u64,
    cell: (i64, i64),
    day: u64,
    part: u8,
) -> impl Iterator<Item = (usize, f32)> {
    let base = hash_u64(
        seed ^ hash_u64(cell.0 as u64 ^ hash_u64(cell.1 as u64 ^ 0x5eed))
            ^ (day << 8)
            ^ part as u64,
    );
    (0..LIFE.len()).map(move |i| {
        let h = hash_u64(base ^ (i as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        (i, (h >> 40) as f32 / (1u64 << 24) as f32)
    })
}

/// An animal placed by [`AmbientLife`], from this cell.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ambient {
    pub cell: (i64, i64),
}

/// Cells looked at (on which day and part of it), and cells hunted out (until this game hour: none comes back to them for
/// two days).
#[derive(Resource, Default)]
pub(crate) struct AmbientCells {
    seen: HashMap<(i64, i64), (u64, u8)>,
    hunted: HashMap<(i64, i64), f64>,
    next_scan: f64,
    /// The world's re-anchorings since the start: cells are cut in that first frame, so a
    /// field keeps its cell (and its deer) however the origin moves.
    home: WorldShift,
}

/// A drove is put on a road within this of where its cell placed it (m); it goes this far
/// at least, and up to this much more (m), and two in three come toward the walker.
const DROVE_ROAD_M: f64 = 60.0;
const DROVE_LENGTH_M: (f64, f64) = (250.0, 300.0);

/// A crossing group is placed this far from a road (its near side, plus up to 8 m), its home
/// this far across, and it keeps within this of its home: so it walks over.
const CROSS_WITHIN_M: f64 = 70.0;
const CROSS_FROM_M: f64 = 22.0;
const CROSS_TO_M: f64 = 18.0;
const CROSS_RANGE_M: f32 = 10.0;

/// The month (1..12) of day of the year `doy` (wrapped into the year).
fn month_of(doy: f64, year: f64) -> u16 {
    ((doy.rem_euclid(year) / year * 12.0).floor() as u16).min(11) + 1
}

/// What an animal counts for against [`AmbientLife::max_animals`]: a small bird a quarter (it
/// has no fur or skinned body).
fn weight(s: Species) -> f32 {
    if s == Species::Bird { 0.25 } else { 1.0 }
}

/// The most of the places one kind may take.
const SHARE: f32 = 0.4;

/// How often the cells round the foci are looked at (s), and at most how many new cells a
/// look decides.
const SCAN_S: f64 = 0.5;
const CELLS_PER_SCAN: usize = 10;
/// A cell where one of its animals was killed stays empty this long (game hours).
const HUNTED_H: f64 = 48.0;

#[derive(bevy_ecs::system::SystemParam)]
pub(crate) struct LifeWorld<'w, 's> {
    life: Option<Res<'w, AmbientLife>>,
    cells: ResMut<'w, AmbientCells>,
    shifts: MessageReader<'w, 's, WorldShift>,
    time: Res<'w, Time>,
    clock: Option<Res<'w, GameClock>>,
    weather: Option<Res<'w, WeatherState>>,
    ground: Res<'w, Ground>,
    water: Res<'w, Water>,
    forest: Option<Res<'w, ForestCover>>,
    biome: Option<Res<'w, BiomeMap>>,
    cover: Option<Res<'w, GroundCover>>,
    creeks: Option<Res<'w, Creeks>>,
    roads: Option<Res<'w, NavRoads>>,
    foci: Query<'w, 's, &'static Transform, With<SimulationFocus>>,
    spots: Query<'w, 's, (&'static GlobalTransform, &'static UseSpot)>,
    folds: Query<'w, 's, &'static Transform, With<Fold>>,
    born: Query<
        'w,
        's,
        (
            Entity,
            &'static Transform,
            &'static Ambient,
            &'static Animal,
            Option<&'static AnimalMind>,
        ),
    >,
    /// The shepherds walking droves, and the droves out now.
    herders: Query<'w, 's, (Entity, &'static Transform, &'static Ambient), Without<Animal>>,
    droves: Query<'w, 's, (), With<Drove>>,
}

/// Places and lets go of ambient life round the foci (see the module docs). In `Update`: its
/// spawns land at the frame's end and add no sync point to the simulation.
pub(crate) fn keep_ambient_life(mut commands: Commands, mut w: LifeWorld) {
    let shifts: Vec<WorldShift> = w.shifts.read().copied().collect();
    for s in shifts {
        w.cells.home = w.cells.home.then(&s);
    }
    let Some(life) = w.life.as_deref().cloned() else {
        return;
    };
    let now = w.time.elapsed_secs_f64();
    if now < w.cells.next_scan {
        return;
    }
    w.cells.next_scan = now + SCAN_S;
    let foci: Vec<DVec3> = w.foci.iter().map(|t| t.translation).collect();
    if foci.is_empty() {
        return;
    }
    let near = |p: DVec3| {
        foci.iter()
            .map(|f| DVec2::new(f.x - p.x, f.z - p.z).length())
            .fold(f64::INFINITY, f64::min)
    };
    let hours = w.clock.as_deref().map_or(12.0, |c| c.total_hours());
    let (day, hour) = w
        .clock
        .as_deref()
        .map_or((0, 12.0), |c| (c.day(), c.hour()));
    let part = day_part(hour);
    let c = life.cell_m;
    let home = w.cells.home;
    let center = |k: (i64, i64)| {
        home.point(DVec3::new(
            (k.0 as f64 + 0.5) * c,
            0.0,
            (k.1 as f64 + 0.5) * c,
        ))
    };
    // Forget cells far behind, and cells looked at in another part of the day once they are
    // out of reach (the fields ahead show dusk's deer, not noon's birds).
    let mut stale = Vec::new();
    w.cells.seen.retain(|k, when| {
        let d = near(center(*k));
        let keep = d <= life.forget_m && (*when == (day, part) || d <= life.spawn_max_m);
        if !keep {
            stale.push(*k);
        }
        keep
    });
    // Let go of what is far behind or belonged to a stale cell out of reach; mark cells where
    // one was killed.
    let mut live = 0.0f32;
    let mut kinds = [0.0f32; Species::ALL.len()];
    for (e, t, a, animal, mind) in &w.born {
        if mind.is_some_and(|m| m.state == AnimalState::Dead) {
            w.cells.hunted.insert(a.cell, hours + HUNTED_H);
        }
        let d = near(t.translation);
        if d > life.forget_m || (d > life.spawn_max_m && stale.contains(&a.cell)) {
            commands.entity(e).despawn();
        } else {
            live += weight(animal.species);
            kinds[animal.species as usize] += weight(animal.species);
        }
    }
    for (e, t, a) in &w.herders {
        let d = near(t.translation);
        if d > life.forget_m || (d > life.spawn_max_m && stale.contains(&a.cell)) {
            commands.entity(e).despawn();
        }
    }
    let mut droving = !w.droves.is_empty();
    w.cells.hunted.retain(|_, until| *until > hours);
    // New cells within reach, nearest first.
    let reach = (life.spawn_max_m / c).ceil() as i64 + 1;
    let mut new: Vec<((i64, i64), f64)> = Vec::new();
    for f in &foci {
        let q = home.inverse_point(*f);
        let (fx, fz) = ((q.x / c).floor() as i64, (q.z / c).floor() as i64);
        for dx in -reach..=reach {
            for dz in -reach..=reach {
                let k = (fx + dx, fz + dz);
                let d = near(center(k));
                if d <= life.spawn_max_m
                    && !w.cells.seen.contains_key(&k)
                    && !new.iter().any(|n| n.0 == k)
                {
                    new.push((k, d));
                }
            }
        }
    }
    new.sort_by(|a, b| a.1.total_cmp(&b.1));
    // The calendar's day of the year (midsummer without a clock); each region shifts it by its
    // own season below.
    let (doy, year) = w
        .clock
        .as_deref()
        .map_or((172.0, 365.0), |c| (c.day_of_year(), c.year_days.max(1.0)));
    let snow = w.weather.as_deref().is_some_and(|x| x.is_snowing());
    let rain = w.weather.as_deref().is_some_and(|x| x.is_raining());
    let spots: Vec<(DVec3, SpotKind)> = w
        .spots
        .iter()
        .map(|(g, s)| (g.translation(), s.kind.clone()))
        .collect();
    let folds: Vec<DVec3> = w.folds.iter().map(|t| t.translation).collect();
    for (k, _) in new.into_iter().take(CELLS_PER_SCAN) {
        w.cells.seen.insert(k, (day, part));
        if w.cells.hunted.contains_key(&k) || live >= life.max_animals as f32 {
            continue;
        }
        let mid = center(k);
        let spot = look(&w, mid, &spots, &folds);
        let here = habitat(&spot);
        // The kind of country, and its season (the high passes stand in autumn while the
        // Valley is in summer).
        let country = w.biome.as_deref().and_then(|b| b.sample(mid));
        let biome = country.map_or(Biome::Temperate, |c| c.biome);
        let month = month_of(doy + country.map_or(0.0, |c| c.season_days as f64), year);
        // Livelier by a road (the walker sees it), half as much far from one.
        let road_m = country
            .map(|c| c.road_m as f64)
            .filter(|d| d.is_finite())
            .or_else(|| {
                w.roads
                    .as_deref()
                    .and_then(|r| r.closest(DVec2::new(mid.x, mid.z), 170.0))
                    .map(|(_, _, d)| d)
            });
        let by_road = road_m.map_or(1.0, |d| {
            if d < 70.0 {
                1.0
            } else if d < 160.0 {
                0.7
            } else {
                0.5
            }
        });
        for (i, roll) in rolls(life.seed, k, day, part) {
            let row = &LIFE[i];
            if !row.habitats.contains(&here)
                || row.biomes & (1 << biome as u16) == 0
                || !row.hours.has(part)
                || row.months & (1 << (month - 1)) == 0
            {
                continue;
            }
            if row.stock && snow {
                continue;
            }
            let wet = if rain && row.species == Species::Bird {
                0.5
            } else {
                1.0
            };
            if roll >= row.chance * life.density * by_road * wet {
                continue;
            }
            let h = hash_u64(
                life.seed ^ hash_u64((k.0 as u64) << 32 ^ k.1 as u64) ^ i as u64 ^ day << 20,
            );
            let n = row.group.0 + (h % (row.group.1 - row.group.0 + 1) as u64) as u32;
            // No one kind takes more than half the places (a flock of sheep by the road
            // leaves room for the deer at the wood).
            let wn = weight(row.species) * n as f32;
            // (A drove is the one flock let past that: it walks on through.)
            if row.drove {
                if droving {
                    continue;
                }
                if drove(&mut commands, &w, k, row, n, h, mid, &foci, &life) {
                    droving = true;
                    live += wn;
                    kinds[row.species as usize] += wn;
                }
                continue;
            }
            if kinds[row.species as usize] + wn > SHARE * life.max_animals as f32 {
                continue;
            }
            let Some(at) = place(&w, k, c, here, h, &foci, life.spawn_min_m) else {
                continue;
            };
            let herd = (hash_u64(h ^ 0x4e2d) as u32) | 0x8000_0000;
            // By a road, three in four of those that cross are set to: they start on one side
            // with their home on the other.
            let crossing = if row.crosses && hash_u64(h ^ 0xc055) & 3 != 0 {
                w.roads
                    .as_deref()
                    .and_then(|r| r.closest(DVec2::new(at.x, at.z), CROSS_WITHIN_M))
                    .and_then(|(q, dir, _)| {
                        let across = DVec2::new(-dir.y, dir.x);
                        let side = if (DVec2::new(at.x, at.z) - q).dot(across) >= 0.0 {
                            1.0
                        } else {
                            -1.0
                        };
                        let start =
                            q + across * side * (CROSS_FROM_M + 8.0 * (h >> 50 & 7) as f64 / 7.0);
                        let home = q - across * side * CROSS_TO_M;
                        let start = DVec3::new(start.x, at.y, start.y);
                        (near(start) >= life.spawn_min_m)
                            .then_some((start, DVec3::new(home.x, at.y, home.y)))
                    })
            } else {
                None
            };
            let (at, home) = match crossing {
                Some((start, home)) => {
                    let y = w.ground.height(home).unwrap_or(home.y);
                    (start, Some(DVec3::new(home.x, y, home.z)))
                }
                None => (at, row.warren.then_some(at)),
            };
            let young_now = row.young & (1 << (month - 1)) != 0;
            // Rooks, gulls and starlings sleep at a roost out of the woods or by the water,
            // and fly there at dusk.
            let roost = (row.species == Species::Bird && crate::birds::ways(row.breed).roosts)
                .then(|| find_roost(&w, at, row.breed, h, &spots, &folds))
                .flatten();
            for m in 0..n {
                let hm = hash_u64(h ^ (m as u64 + 7));
                let r = |salt: u64| (hash_u64(hm ^ salt) >> 40) as f64 / (1u64 << 24) as f64;
                let spread = 1.5 + 0.6 * n as f64;
                let a = r(1) * std::f64::consts::TAU;
                let d = if m == 0 { 0.0 } else { spread * r(2).sqrt() };
                let mut p = at + DVec3::new(a.cos() * d, 0.0, a.sin() * d);
                // The group spreads round where it was placed: none of it beside a focus.
                if near(p) < life.spawn_min_m {
                    continue;
                }
                if let Some(y) = w.ground.height(p) {
                    p.y = y;
                }
                let male = row.male_first && m == 0 || row.stags;
                let young = young_now && m > 0 && !male && r(3) < 0.4;
                let mut one = commands.spawn((
                    Transform::from_translation(p).with_rotation(Quat::from_rotation_y(
                        (r(4) * std::f64::consts::TAU) as f32,
                    )),
                    Animal {
                        home,
                        range: if crossing.is_some() {
                            CROSS_RANGE_M
                        } else {
                            row.range
                        },
                        male,
                        young,
                        scale: row.scale,
                        skittishness: row.skittish,
                        soars: row.soars,
                        breed: row.breed.map(String::from),
                        ..Animal::new(row.species)
                    },
                    Herd(herd),
                    StandIn {
                        color: row.color,
                        ..Default::default()
                    },
                    Ambient { cell: k },
                ));
                if let Some(r) = roost {
                    one.insert(crate::birds::Roost::new(r));
                }
            }
            live += wn;
            kinds[row.species as usize] += wn;
        }
    }
}

/// Puts a drove on the road near `mid`: the flock strung along it, the dog behind and the
/// shepherd behind the dog, going on along the road (most of them toward the nearest focus).
/// False when there is no road near or it would be too near a focus.
#[allow(clippy::too_many_arguments)]
fn drove(
    commands: &mut Commands,
    w: &LifeWorld,
    k: (i64, i64),
    row: &Life,
    n: u32,
    h: u64,
    mid: DVec3,
    foci: &[DVec3],
    life: &AmbientLife,
) -> bool {
    let Some((q, dir, _)) = w
        .roads
        .as_deref()
        .and_then(|r| r.closest(DVec2::new(mid.x, mid.z), DROVE_ROAD_M))
    else {
        return false;
    };
    let r = |salt: u64| (hash_u64(h ^ salt) >> 40) as f64 / (1u64 << 24) as f64;
    let near = |p: DVec2| {
        foci.iter()
            .map(|f| DVec2::new(f.x - p.x, f.z - p.y).length())
            .fold(f64::INFINITY, f64::min)
    };
    let Some(f) = foci
        .iter()
        .min_by(|a, b| {
            let d = |p: &DVec3| DVec2::new(p.x - q.x, p.z - q.y).length();
            d(a).total_cmp(&d(b))
        })
        .copied()
    else {
        return false;
    };
    // Toward the walker, two in three.
    let toward = if (DVec2::new(f.x, f.z) - q).dot(dir) >= 0.0 {
        dir
    } else {
        -dir
    };
    let heading = if r(0xd0) < 0.67 { toward } else { -toward };
    let across = DVec2::new(-heading.y, heading.x);
    let string = 0.55 * n as f64;
    // The whole drove (the shepherd at its tail) clear of the walker.
    let tail = q - heading * (string + 16.0);
    if near(q) < life.spawn_min_m + 10.0 || near(tail) < life.spawn_min_m {
        return false;
    }
    let ground = |p: DVec2| {
        let at = DVec3::new(p.x, mid.y, p.y);
        DVec3::new(p.x, w.ground.height(at).unwrap_or(mid.y), p.y)
    };
    let yaw = |d: DVec2| Quat::from_rotation_y((-d.x).atan2(-d.y) as f32);
    let herd = (hash_u64(h ^ 0x4e2d) as u32) | 0x8000_0000;
    let length = DROVE_LENGTH_M.0 + DROVE_LENGTH_M.1 * r(0xd1);
    let dog_at = q - heading * (string + 9.0) + across * 1.5;
    let dog = commands
        .spawn((
            Transform::from_translation(ground(dog_at)).with_rotation(yaw(heading)),
            Animal::new(Species::Dog),
            Drove::new(herd, heading, length),
            StandIn::default(),
            Ambient { cell: k },
        ))
        .id();
    let month_young = row.young != 0;
    let head = Vec3::new(heading.x as f32, 0.0, heading.y as f32);
    for m in 0..n {
        let hm = hash_u64(h ^ (m as u64 + 7));
        let rm = |salt: u64| (hash_u64(hm ^ salt) >> 40) as f64 / (1u64 << 24) as f64;
        let p = q - heading * (string * rm(1)) + across * ((rm(2) * 2.0 - 1.0) * 2.4);
        let young = month_young && m > 0 && rm(3) < 0.3;
        commands.spawn((
            Transform::from_translation(ground(p)).with_rotation(yaw(heading)),
            Animal {
                range: row.range,
                young,
                ..Animal::new(Species::Sheep)
            },
            Herd(herd),
            Droven::new(dog, head, hm),
            StandIn::default(),
            Ambient { cell: k },
        ));
    }
    let side = if r(0xd2) < 0.5 { 1.0 } else { -1.0 };
    let at = q - heading * (string + 15.0) + across * side * 2.4;
    let mut shepherd = commands.spawn((
        Transform::from_translation(ground(at)).with_rotation(yaw(heading)),
        Npc {
            active: false,
            ..Default::default()
        },
        NpcMotor {
            walk_speed: 1.2,
            ..Default::default()
        },
        MoveIntent::default(),
        LocomotionState::default(),
        NpcWeapon::fists(),
        StandIn::default(),
        Shepherd {
            dog,
            side: side as f32,
        },
        Ambient { cell: k },
    ));
    // No side in a fight and no fighter's eyes (as a crowd's townsfolk).
    shepherd.remove::<(crate::Faction, crate::skills::Perception)>();
    true
}

/// What the published fields say about the spot at `p`.
/// Where a flock of this breed placed at `at` roosts: a wood for rooks and starlings, the
/// water for gulls (starlings take a reed bed too), a couple of hundred meters off.
fn find_roost(
    w: &LifeWorld,
    at: DVec3,
    breed: Option<&str>,
    h: u64,
    spots: &[(DVec3, SpotKind)],
    folds: &[DVec3],
) -> Option<DVec3> {
    use Habitat::*;
    let wanted: &[Habitat] = match breed {
        Some("rook") => &[Broadleaf, Conifer, Edge],
        Some("gull") => &[Creek],
        _ => &[Broadleaf, Conifer, Edge, Creek],
    };
    let turn = (hash_u64(h ^ 0x2005) >> 40) as f64 / (1u64 << 24) as f64;
    for far in ROOST_FROM_M {
        for k in 0..8 {
            let a = (turn + k as f64 / 8.0) * std::f64::consts::TAU;
            let mut p = at + DVec3::new(a.cos() * far, 0.0, a.sin() * far);
            if wanted.contains(&habitat(&look(w, p, spots, folds))) {
                p.y = w.ground.height(p).unwrap_or(at.y);
                return Some(p);
            }
        }
    }
    None
}

/// How far from where a flock feeds it looks for its roost (m).
const ROOST_FROM_M: [f64; 2] = [150.0, 230.0];

fn look(w: &LifeWorld, p: DVec3, spots: &[(DVec3, SpotKind)], folds: &[DVec3]) -> Spot {
    let at = |p: DVec3| {
        let y = w.ground.height(p).unwrap_or(p.y);
        DVec3::new(p.x, y, p.z)
    };
    let mut s = Spot::default();
    if let Some(f) = w.forest.as_deref() {
        if let Some(here) = f.sample(at(p)) {
            s.woods = here.density;
            s.conifer = here.conifer;
        }
        let r = w.life.as_deref().map_or(48.0, |l| l.cell_m * 0.75);
        for (dx, dz) in [(r, 0.0), (-r, 0.0), (0.0, r), (0.0, -r)] {
            if let Some(o) = f.sample(at(p + DVec3::new(dx, 0.0, dz))) {
                s.woods_near = s.woods_near.max(o.density);
            }
        }
    }
    s.cover = w.cover.as_deref().and_then(|c| c.sample(p)).map(|c| c.kind);
    s.creek_m = w
        .creeks
        .as_deref()
        .and_then(|c| c.nearest(at(p), 40.0))
        .map(|c| c.distance_m);
    let flat = |q: DVec3| DVec2::new(q.x - p.x, q.z - p.z).length();
    s.farm = spots
        .iter()
        .any(|(q, k)| flat(*q) < 35.0 && !matches!(k, SpotKind::Field | SpotKind::Post));
    s.field = spots
        .iter()
        .any(|(q, k)| *k == SpotKind::Field && flat(*q) < 45.0);
    s.fold = folds.iter().any(|q| flat(*q) < 90.0);
    s
}

/// Where in cell `k` a group goes: on ground, not in water, no nearer a focus than `min`; at
/// the woods' edge for an edge, by the water for a creek.
#[allow(clippy::too_many_arguments)]
fn place(
    w: &LifeWorld,
    k: (i64, i64),
    c: f64,
    here: Habitat,
    h: u64,
    foci: &[DVec3],
    min: f64,
) -> Option<DVec3> {
    let mut best: Option<(DVec3, f32)> = None;
    for t in 0..6u64 {
        let r = |salt: u64| (hash_u64(h ^ salt ^ (t << 32)) >> 40) as f64 / (1u64 << 24) as f64;
        let mut p = w.cells.home.point(DVec3::new(
            (k.0 as f64 + 0.1 + 0.8 * r(1)) * c,
            0.0,
            (k.1 as f64 + 0.1 + 0.8 * r(2)) * c,
        ));
        if here == Creek
            && let Some(cr) = w.creeks.as_deref().and_then(|cr| cr.nearest(p, 60.0))
        {
            let side = Vec2::new(-cr.downstream.y, cr.downstream.x).as_dvec2()
                * if r(3) < 0.5 { 1.0 } else { -1.0 };
            let off = cr.width_m as f64 * 0.5 + 2.0 + 4.0 * r(4);
            p = DVec3::new(cr.center.x + side.x * off, 0.0, cr.center.z + side.y * off);
        }
        let Some(y) = w.ground.height(p) else {
            continue;
        };
        p.y = y;
        if w.water
            .sample(p)
            .is_some_and(|s| s.depth > 0.1 && s.surface_height > y)
        {
            continue;
        }
        if foci
            .iter()
            .any(|f| DVec2::new(f.x - p.x, f.z - p.z).length() < min)
        {
            continue;
        }
        // At the edge: as near half-closed canopy as the tries find.
        let score = if here == Edge {
            let d = w
                .forest
                .as_deref()
                .and_then(|f| f.sample(p))
                .map_or(0.0, |s| s.density);
            (d - 0.3).abs()
        } else {
            0.0
        };
        if best.is_none_or(|b| score < b.1) {
            best = Some((p, score));
        }
        if here != Edge {
            break;
        }
    }
    best.map(|b| b.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_wrap_the_year() {
        assert_eq!(months(1, 12), ALL_YEAR);
        assert_eq!(months(11, 2), 0b1000_0000_0011 | 1 << 10);
        assert_eq!(months(4, 4), 1 << 3);
    }

    #[test]
    fn spots_read_as_the_places_they_are() {
        use engine_world::CoverKind as C;
        let open = Spot::default();
        assert_eq!(habitat(&open), Meadow);
        assert_eq!(
            habitat(&Spot {
                woods: 0.8,
                conifer: 0.9,
                ..open
            }),
            Conifer
        );
        assert_eq!(
            habitat(&Spot {
                woods: 0.8,
                conifer: 0.1,
                ..open
            }),
            Broadleaf
        );
        assert_eq!(
            habitat(&Spot {
                woods_near: 0.7,
                ..open
            }),
            Edge
        );
        assert_eq!(
            habitat(&Spot {
                cover: Some(C::Heather),
                ..open
            }),
            Heath
        );
        assert_eq!(
            habitat(&Spot {
                cover: Some(C::Turf),
                ..open
            }),
            Pasture
        );
        assert_eq!(
            habitat(&Spot {
                creek_m: Some(8.0),
                ..open
            }),
            Creek
        );
        assert_eq!(habitat(&Spot { farm: true, ..open }), Farmyard);
        assert_eq!(
            habitat(&Spot {
                cover: Some(C::Bare),
                ..open
            }),
            Barren
        );
        assert_eq!(
            habitat(&Spot {
                cover: Some(C::Sedge),
                ..open
            }),
            Creek
        );
        assert_eq!(
            habitat(&Spot {
                field: true,
                ..open
            }),
            Field
        );
    }

    #[test]
    fn the_same_cell_rolls_the_same_and_another_differs() {
        let a: Vec<f32> = rolls(1, (3, -2), 10, 1).map(|r| r.1).collect();
        let b: Vec<f32> = rolls(1, (3, -2), 10, 1).map(|r| r.1).collect();
        let c: Vec<f32> = rolls(1, (4, -2), 10, 1).map(|r| r.1).collect();
        assert_eq!(a, b);
        assert_ne!(a, c);
        let mean = (0..2000)
            .flat_map(|k| rolls(9, (k, 0), 0, 2).map(|r| r.1))
            .sum::<f32>()
            / (2000 * LIFE.len()) as f32;
        assert!((mean - 0.5).abs() < 0.02, "{mean}");
    }
}
