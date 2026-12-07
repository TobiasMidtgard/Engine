//! Biomes: what kind of country a point is in (temperate valley, alpine pass, old forest,
//! marsh, moor, chalk downs, delta, steppe, farmland, dry hills, Mediterranean coast, desert),
//! so foliage grows that country's plants, wildlife its animals and audio its sounds, and each
//! road out of the Valley reads as its own land.
//!
//! The world's maker (the continent, a level) installs a [`BiomeMap`]; nothing is installed by
//! default, and a missing map means "the planet's own climate decides" (as before biomes).
//! Regions also carry a fixed season ([`BiomeSample::season_days`]): as in Assassin's Creed
//! Valhalla's season map, the high passes can stand in autumn gold while the Valley is in
//! summer.
//!
//! The map answers in the frame it was installed in; [`BiomeMap`] keeps the turn and offset
//! from the world's current frame to that one and follows [`crate::WorldShift`]s, so its
//! installer registers `app.shift_resource::<BiomeMap>()`.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use engine_core::math::{DQuat, DVec3};
use serde::{Deserialize, Serialize};

use crate::shift::{FollowsWorldShift, WorldShift};

/// The kinds of country, each with its own plant and animal communities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum Biome {
    /// Mixed woods and flowery meadows of a mild mountain valley.
    #[default]
    Temperate,
    /// Pine and oak hill woods with bracken and meadows; cool.
    Foothills,
    /// High mountains: larch and spruce spires, mountain birch, short flowery turf, snow.
    Alpine,
    /// Old broadleaf forest, mild and wet: beech, oak and maple giants, ferns, moss.
    OldForest,
    /// Flooded woods and fens: alder and willow carr, reed beds, sedge.
    MarshWood,
    /// Coastal moor: heather, bracken, peat, cotton grass, wind-bent copses.
    Moorland,
    /// Chalk downland: short sheep-grazed turf thick with flowers, beech clumps, thorn scrub.
    Downland,
    /// Brackish swamp and delta: reed and saltreed beds, mudflats, low willow.
    Delta,
    /// Dry grassland: feather grass and dark fescue, no trees but in gullies.
    Steppe,
    /// Plains of wheat and orchards: straw-gold verges with poppies, lone and hedgerow oaks.
    Farmland,
    /// Cool, dry, grey hills: pine heath, juniper, heather, lichen.
    DryHills,
    /// Warm summer-dry hills and coasts: olive, cypress, stone pine, scrub of herbs.
    Mediterranean,
    /// Sand and rock: sparse dry tufts, acacias in dry valleys, palms at oases.
    Desert,
}

impl Biome {
    pub const COUNT: usize = 13;
    pub const ALL: [Biome; Biome::COUNT] = [
        Biome::Temperate,
        Biome::Foothills,
        Biome::Alpine,
        Biome::OldForest,
        Biome::MarshWood,
        Biome::Moorland,
        Biome::Downland,
        Biome::Delta,
        Biome::Steppe,
        Biome::Farmland,
        Biome::DryHills,
        Biome::Mediterranean,
        Biome::Desert,
    ];

    /// Its name in data (`"old_forest"`).
    pub fn key(self) -> &'static str {
        match self {
            Biome::Temperate => "temperate",
            Biome::Foothills => "foothills",
            Biome::Alpine => "alpine",
            Biome::OldForest => "old_forest",
            Biome::MarshWood => "marsh_wood",
            Biome::Moorland => "moorland",
            Biome::Downland => "downland",
            Biome::Delta => "delta",
            Biome::Steppe => "steppe",
            Biome::Farmland => "farmland",
            Biome::DryHills => "dry_hills",
            Biome::Mediterranean => "mediterranean",
            Biome::Desert => "desert",
        }
    }

    /// The biome named `key` (as [`Biome::key`] writes it).
    pub fn from_key(key: &str) -> Option<Biome> {
        Biome::ALL.into_iter().find(|b| b.key() == key)
    }
}

/// What a [`BiomeMap`] says about one point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BiomeSample {
    /// The country here.
    pub biome: Biome,
    /// 0 lush .. 1 desert.
    pub dry: f32,
    /// 0 drained .. 1 standing water (fen, swamp).
    pub wet: f32,
    /// How wooded the country is, 0 (open) .. 1 (closed forest): a region's share, not this
    /// spot's canopy (that is [`crate::ForestCover`]'s).
    pub woods: f32,
    /// 0 rolling .. 1 mountains.
    pub mountain: f32,
    /// Meters from the nearest road's edge (0 on it; `f32::INFINITY` when none is near).
    pub road_m: f32,
    /// The region's fixed season: days its plants run ahead (+) or behind (−) the calendar.
    pub season_days: f32,
}

impl Default for BiomeSample {
    fn default() -> Self {
        Self {
            biome: Biome::Temperate,
            dry: 0.2,
            wet: 0.0,
            woods: 0.5,
            mountain: 0.2,
            road_m: f32::INFINITY,
            season_days: 0.0,
        }
    }
}

/// Implemented by whatever knows the world's regions (the continent).
pub trait BiomeQuery: Send + Sync + 'static {
    /// The country at world X/Z (in the frame the map was installed in), `None` outside the
    /// map (at sea, off its edge).
    fn sample(&self, x: f64, z: f64) -> Option<BiomeSample>;

    /// Only [`BiomeSample::road_m`] (`f32::INFINITY` with no road near), which grass along a
    /// road's edge asks per meter; providers answer it without the rest when that is cheaper.
    fn road_m(&self, x: f64, z: f64) -> f32 {
        self.sample(x, z).map_or(f32::INFINITY, |s| s.road_m)
    }
}

/// The world's biome map, and the way from the world's current frame to the map's own.
#[derive(Resource, Clone)]
pub struct BiomeMap {
    pub query: Arc<dyn BiomeQuery>,
    /// A world point `p` is `turn * p + offset` in the map's frame.
    turn: DQuat,
    offset: DVec3,
}

impl BiomeMap {
    /// A map answering in the world's current frame.
    pub fn new(query: Arc<dyn BiomeQuery>) -> Self {
        Self {
            query,
            turn: DQuat::IDENTITY,
            offset: DVec3::ZERO,
        }
    }

    /// The country under world point `p`.
    pub fn sample(&self, p: DVec3) -> Option<BiomeSample> {
        let q = self.turn * p + self.offset;
        self.query.sample(q.x, q.z)
    }

    /// Meters from world point `p` to the nearest road's edge ([`BiomeQuery::road_m`]).
    pub fn road_m(&self, p: DVec3) -> f32 {
        let q = self.turn * p + self.offset;
        self.query.road_m(q.x, q.z)
    }

    /// Where world point `p` is in the map's frame.
    pub fn to_map(&self, p: DVec3) -> DVec3 {
        self.turn * p + self.offset
    }
}

impl FollowsWorldShift for BiomeMap {
    /// A new-frame point `p` was `s⁻¹(p)` in the old frame, which the map reads as
    /// `turn * s⁻¹(p) + offset`.
    fn follow(&mut self, s: &WorldShift) {
        let inv = s.rotation.inverse();
        self.offset -= self.turn * (inv * s.translation);
        self.turn *= inv;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Halves;
    impl BiomeQuery for Halves {
        fn sample(&self, x: f64, _z: f64) -> Option<BiomeSample> {
            Some(BiomeSample {
                biome: if x < 0.0 {
                    Biome::Steppe
                } else {
                    Biome::OldForest
                },
                ..Default::default()
            })
        }
    }

    #[test]
    fn keys_round_trip() {
        for b in Biome::ALL {
            assert_eq!(Biome::from_key(b.key()), Some(b));
        }
        assert_eq!(Biome::from_key("tundra"), None);
    }

    #[test]
    fn the_map_follows_world_shifts() {
        let mut map = BiomeMap::new(Arc::new(Halves));
        let p = DVec3::new(100.0, 0.0, 0.0);
        assert_eq!(map.sample(p).unwrap().biome, Biome::OldForest);
        // Re-anchored 500 m east: the same ground is now at x = -400.
        let s = WorldShift {
            rotation: DQuat::IDENTITY,
            translation: DVec3::new(-500.0, 0.0, 0.0),
            velocity: DVec3::ZERO,
            angular_velocity: DVec3::ZERO,
        };
        map.follow(&s);
        let moved = s.point(p);
        assert!((map.to_map(moved) - p).length() < 1e-9);
        assert_eq!(map.sample(moved).unwrap().biome, Biome::OldForest);
        // And turned: the map still finds the same ground.
        let t = WorldShift {
            rotation: DQuat::from_rotation_y(0.7),
            translation: DVec3::new(30.0, -5.0, 12.0),
            ..s
        };
        map.follow(&t);
        let twice = t.point(moved);
        assert!((map.to_map(twice) - p).length() < 1e-9);
    }
}
