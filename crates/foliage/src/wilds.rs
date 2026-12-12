//! Wild grass: grass, herbs and flowers on the open country beyond the ecology regions,
//! wherever the world's [`BiomeMap`] says what country it is, so a road through the Black
//! Steppe runs through silver feather grass, one over the Hollow Downs through flowery sheep
//! turf, one into the Mirewood between reed beds, and the high passes through short alpine
//! turf starred with gentians.
//!
//! Each biome has its own grass and a community of up to sixteen kinds in one
//! [`GrassField`] (the meadow kinds of [`crate::meadow`], restyled per biome: feather grass,
//! reeds, heather, lavender scrub, poppies, gentians). Fields are square chunks streamed
//! round the camera, as the near woods' cells are, laid out on worker threads from the ground
//! (height, slope, rock, snow, water), the woods' shade, the biome's dryness and wetness and
//! how near the road is: road verges are trodden turf with flowers along them. Every chunk
//! keeps the season of its region ([`BiomeSample::season_days`]): the Sunward Coast's spring
//! flowers, the Tollands' straw-gold summer, the downs in June flower.
//!
//! With no biome map nothing grows here (the planet's own climate has no communities): the
//! Valley's meadows are its ecology regions' grass, which this leaves alone.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use engine_core::math::{noise::fbm2, smoothstep};
use engine_core::prelude::*;
use engine_core::tasks::AsyncComputeTaskPool;
use engine_render::{Camera, GrassField, GrassStyle};
use engine_world::{
    Biome, BiomeMap, BiomeSample, ForestCover, Ground, SurfaceId, SurfaceMaterials, Water,
    WorldShift,
};

use crate::far_woods::KeepClear;
use crate::meadow::{self, GrassKind, KINDS};
use crate::plant::EcologyRegion;
use crate::season::{FoliageSeason, YEAR_DAYS};
use crate::visuals::camera_position;

/// How the wild grass is streamed.
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WildGrass {
    pub enabled: bool,
    /// Side of a chunk, meters.
    pub chunk_m: f32,
    /// Chunks whose nearest point is within this of the camera grow grass, meters.
    pub reach_m: f32,
    /// Most chunks being laid out at once.
    pub chunks_per_frame: u32,
    /// Lay chunks out on the async task pool (in place a frame or more later).
    pub background: bool,
    /// Circles left to others (a hand-made valley's own ground), world X/Z.
    pub keep_clear: Vec<KeepClear>,
}

impl Default for WildGrass {
    fn default() -> Self {
        Self {
            enabled: true,
            chunk_m: 64.0,
            reach_m: 85.0,
            chunks_per_frame: 4,
            background: true,
            keep_clear: Vec::new(),
        }
    }
}

/// A chunk of wild grass (its field is on the same entity).
#[derive(Component, Debug, Clone, Copy)]
pub struct WildChunk {
    pub biome: Biome,
    /// The day of the year its looks were made for.
    day: f32,
}

/// The chunks by key, keyed from `origin` (moved by world shifts).
#[derive(Resource, Default)]
pub struct WildState {
    origin: DVec3,
    chunks: HashMap<(i64, i64), Entity>,
    pending: HashMap<(i64, i64), Pending>,
    /// What the last pass saw: the camera's chunk and the day.
    seen: Option<((i64, i64), i32)>,
}

struct Pending {
    corner: DVec3,
    out: Arc<Mutex<Option<Option<Laid>>>>,
}

/// A chunk's field, laid out.
struct Laid {
    center: DVec3,
    field: GrassField,
    biome: Biome,
    day: f32,
}

impl WildState {
    /// Chunks being laid out (foliage loading waits on them).
    pub fn building(&self) -> usize {
        self.pending.len()
    }
}

/// Map points per meter along a chunk's side.
const STEP_M: f32 = 1.0;
/// The coarse lattice the biome, the woods and the water are read on, meters.
const COARSE_M: f32 = 8.0;

/// The season a region shows on `day` of the calendar.
fn regional_day(day: f32, s: &BiomeSample) -> f32 {
    (day + s.season_days).rem_euclid(YEAR_DAYS)
}

/// How dry a biome's grass is on `day` (0 green .. 1 straw), before the spot's own dryness:
/// temperate grass browns in autumn and lies dead in winter; the steppe's and the
/// Mediterranean's burn off in the summer drought and green again with the autumn rains;
/// the desert's is dry all year.
pub fn biome_dryness(biome: Biome, day: f32) -> f32 {
    let d = day.rem_euclid(YEAR_DAYS);
    let temperate = crate::season::grass_dryness(d);
    match biome {
        Biome::Mediterranean => {
            let summer = smoothstep(140.0, 185.0, d) * (1.0 - smoothstep(285.0, 320.0, d));
            (0.85 * summer).max(0.25 * temperate)
        }
        Biome::Steppe => {
            let summer = smoothstep(165.0, 215.0, d) * (1.0 - smoothstep(300.0, 330.0, d));
            (0.8 * summer).max(temperate)
        }
        Biome::Farmland => (0.55 * smoothstep(175.0, 215.0, d)).max(temperate),
        Biome::Desert => 0.85,
        Biome::Alpine => (temperate * 1.1).min(0.9),
        _ => temperate,
    }
}

/// Times a biome's grass grows as thick as a meadow's.
fn biome_density(biome: Biome) -> f32 {
    match biome {
        Biome::Desert => 0.22,
        Biome::Steppe => 0.95,
        Biome::DryHills => 0.75,
        Biome::Mediterranean => 0.8,
        _ => 1.0,
    }
}

/// How far a biome's dryness opens its sward into bare patches (0: never, 1: fully).
fn open_ground(biome: Biome) -> f32 {
    match biome {
        Biome::Desert | Biome::DryHills | Biome::Mediterranean => 1.0,
        Biome::Steppe => 0.5,
        _ => 0.0,
    }
}

/// A biome's own grass (the field's kind 0) on `day`.
pub fn biome_meadow(biome: Biome) -> GrassStyle {
    let meadow = GrassStyle::meadow();
    match biome {
        Biome::Temperate | Biome::Foothills => meadow,
        // Short, dense alpine turf: olive and russet.
        Biome::Alpine => GrassStyle {
            height: 0.16,
            blades_per_m2: 700.0,
            ..GrassStyle::tundra()
        },
        // Lush, long and soft under the wet air.
        Biome::OldForest => GrassStyle {
            height: 0.5,
            lush_color: [0.07, 0.17, 0.045],
            ..meadow
        },
        Biome::MarshWood | Biome::Delta => GrassStyle::marsh(),
        // Moor grass between the heather: wiry, olive-brown.
        Biome::Moorland => GrassStyle {
            height: 0.32,
            lush_color: [0.11, 0.13, 0.05],
            dry_color: [0.3, 0.24, 0.13],
            clump_pull: 0.45,
            ..meadow
        },
        // Sheep-bitten chalk turf, fine and short.
        Biome::Downland => GrassStyle {
            height: 0.24,
            height_variation: 0.4,
            blades_per_m2: 600.0,
            width: 0.011,
            lush_color: [0.09, 0.18, 0.045],
            clump_size: 0.4,
            ..meadow
        },
        // Feather grass: fine, arching, with long silver awns blowing over it.
        Biome::Steppe => GrassStyle {
            blades_per_m2: 380.0,
            height: 0.6,
            height_variation: 0.4,
            width: 0.006,
            bend: 0.6,
            droop: 0.5,
            lush_color: [0.13, 0.16, 0.06],
            dry_color: [0.42, 0.36, 0.2],
            clump_size: 0.6,
            clump_pull: 0.65,
            clump_fan: 0.9,
            bloom: 0.35,
            bloom_color: [0.62, 0.6, 0.52],
            bloom_size: 0.01,
            bloom_length: 0.5,
            dead: 0.2,
            tip_tint: [1.3, 1.25, 1.0],
            wind_response: 1.4,
            ..meadow
        },
        // Wheat-country verges: long, pale, gone to seed.
        Biome::Farmland => GrassStyle {
            height: 0.55,
            lush_color: [0.11, 0.17, 0.05],
            dry_color: [0.48, 0.38, 0.17],
            bloom: 0.15,
            bloom_color: [0.55, 0.47, 0.28],
            bloom_size: 0.014,
            bloom_length: 0.14,
            ..meadow
        },
        // Grey, lichen-dusted bunch grass.
        Biome::DryHills => GrassStyle {
            height: 0.28,
            lush_color: [0.12, 0.14, 0.08],
            dry_color: [0.34, 0.31, 0.22],
            clump_pull: 0.55,
            ..meadow
        },
        // Summer-dry grass between the scrub: green in spring, gold by July.
        Biome::Mediterranean => GrassStyle {
            height: 0.45,
            lush_color: [0.1, 0.17, 0.05],
            dry_color: [0.5, 0.4, 0.2],
            clump_pull: 0.35,
            dead: 0.15,
            ..meadow
        },
        // Sparse desert tussocks, bleached.
        Biome::Desert => GrassStyle {
            blades_per_m2: 120.0,
            height: 0.5,
            ..GrassStyle::savanna()
        },
    }
}

/// A flowering kind's look: `share` of its stems flowering `color` heads of `size` (m).
fn flowers(base: GrassStyle, share: f32, color: [f32; 3], size: f32, bloom: f32) -> GrassStyle {
    GrassStyle {
        bloom: share * bloom,
        bloom_color: color,
        bloom_size: size,
        bloom_length: 0.0,
        florets: 0.0,
        ..base
    }
}

/// Reeds: two meters of stiff stems with brown-purple plumes (common reed).
fn reeds(day: f32) -> GrassStyle {
    GrassStyle {
        blades_per_m2: 260.0,
        height: 2.0,
        height_variation: 0.25,
        width: 0.02,
        bend: 0.12,
        droop: 0.2,
        lush_color: [0.07, 0.13, 0.045],
        dry_color: [0.42, 0.34, 0.2],
        clump_size: 1.5,
        clump_pull: 0.15,
        clump_fan: 0.2,
        clump_height: 0.25,
        gloss: 0.45,
        bloom: 0.5 * smoothstep(190.0, 220.0, day),
        // Bulrush heads: slim, dark brown.
        bloom_color: [0.15, 0.085, 0.04],
        bloom_size: 0.022,
        bloom_length: 0.16,
        wind_response: 0.8,
        draw_distance: 70.0,
        ..GrassStyle::marsh()
    }
}

/// The looks of kinds 1.. for a biome's field on its regional `day` (see [`meadow::palette`]).
pub fn biome_palette(biome: Biome, day: f32) -> Vec<GrassStyle> {
    use GrassKind::*;
    let base = biome_meadow(biome);
    let mut kinds = meadow::palette(&base, day);
    let bloom = meadow::blooming(day);
    let orig = kinds.clone();
    let get = |k: GrassKind| orig[k as usize - 1];
    let mut set = |k: GrassKind, s: GrassStyle| kinds[k as usize - 1] = s;
    match biome {
        Biome::Alpine => {
            // Gentians, campion and alpine buttercups star the turf.
            set(
                Buttercups,
                flowers(base, 0.12, [0.03, 0.08, 0.6], 0.03, bloom),
            );
            set(
                Daisies,
                flowers(base, 0.1, [0.62, 0.16, 0.36], 0.022, bloom),
            );
            set(
                Harebells,
                flowers(base, 0.1, [0.7, 0.62, 0.05], 0.022, bloom),
            );
        }
        Biome::OldForest => {
            // Ferns where the woods' edge shades it, foxgloves in the clearings.
            set(Bracken, GrassStyle::fern());
            let mut fox = get(Fireweed);
            fox.bloom_color = [0.55, 0.12, 0.38];
            fox.bloom_size = 0.05;
            set(Fireweed, fox);
        }
        Biome::MarshWood | Biome::Delta => {
            set(Sedge, reeds(day));
            // Yellow flag along the water and purple loosestrife spikes.
            let tall = get(Tall);
            set(
                Buttercups,
                flowers(
                    GrassStyle {
                        height: 0.8,
                        ..tall
                    },
                    0.08,
                    [0.78, 0.6, 0.02],
                    0.07,
                    bloom,
                ),
            );
            let mut loose = get(Fireweed);
            loose.bloom_color = [0.5, 0.06, 0.4];
            set(Fireweed, loose);
            if biome == Biome::Delta {
                // Saltmarsh: grey-green and low.
                let mut salt = get(Dry);
                salt.lush_color = [0.1, 0.13, 0.08];
                salt.dry_color = [0.28, 0.26, 0.18];
                set(Dry, salt);
            }
        }
        Biome::Moorland => {
            set(
                Heather,
                GrassStyle {
                    bloom: 0.42 * meadow::heather_blooming(day),
                    bloom_color: [0.21, 0.085, 0.2],
                    bloom_size: 0.012,
                    ..GrassStyle::heather()
                },
            );
            // Cotton grass's white tufts on the wet ground.
            let mut cotton = get(Sedge);
            cotton.bloom =
                0.35 * smoothstep(140.0, 170.0, day) * (1.0 - smoothstep(230.0, 260.0, day));
            cotton.bloom_color = [0.85, 0.85, 0.82];
            cotton.bloom_size = 0.03;
            cotton.bloom_length = 0.0;
            set(Sedge, cotton);
        }
        Biome::Downland => {
            // The sward: sheep-bitten but thick, a hand high, fescues and herbs together.
            let mut sward = get(Turf);
            sward.height = 0.15;
            sward.height_variation = 0.45;
            sward.blades_per_m2 = 850.0;
            sward.width = 0.011;
            sward.lush_color = [0.1, 0.19, 0.05];
            set(Turf, sward);
            // Cowslips, knapweed, scabious, harebells and thyme: the chalk's flowers.
            set(
                Buttercups,
                flowers(base, 0.12, [0.75, 0.6, 0.06], 0.025, bloom),
            );
            set(Daisies, flowers(base, 0.1, [0.5, 0.36, 0.62], 0.03, bloom));
            set(
                RedClover,
                flowers(sward, 0.12, [0.46, 0.12, 0.36], 0.024, bloom),
            );
            set(
                Harebells,
                flowers(base, 0.1, [0.26, 0.28, 0.66], 0.02, bloom),
            );
        }
        Biome::Steppe => {
            // The black grass: dark fescue tussocks.
            let mut fescue = get(Dry);
            fescue.lush_color = [0.05, 0.065, 0.035];
            fescue.dry_color = [0.17, 0.15, 0.09];
            fescue.bloom = 0.0;
            fescue.clump_pull = 0.75;
            set(Dry, fescue);
            // Steppe sage and yellow scabious.
            set(
                Harebells,
                flowers(base, 0.07, [0.3, 0.16, 0.55], 0.02, bloom),
            );
            set(Daisies, flowers(base, 0.06, [0.78, 0.7, 0.3], 0.028, bloom));
        }
        Biome::Farmland => {
            // Poppies, cornflowers and chamomile in the verges.
            set(
                Buttercups,
                flowers(base, 0.12, [0.75, 0.04, 0.02], 0.045, bloom),
            );
            set(
                Harebells,
                flowers(base, 0.09, [0.08, 0.2, 0.75], 0.03, bloom),
            );
            set(
                Daisies,
                flowers(base, 0.08, [0.82, 0.82, 0.72], 0.022, bloom),
            );
        }
        Biome::DryHills => {
            set(
                Heather,
                GrassStyle {
                    bloom: 0.4 * meadow::heather_blooming(day),
                    ..GrassStyle::heather()
                },
            );
            // Thyme cushions.
            set(
                RedClover,
                flowers(get(Turf), 0.14, [0.5, 0.24, 0.42], 0.012, bloom),
            );
        }
        Biome::Mediterranean => {
            // Lavender and rosemary scrub in the Heather slot: grey-green, violet spikes.
            let spring = smoothstep(100.0, 130.0, day) * (1.0 - smoothstep(200.0, 230.0, day));
            set(
                Heather,
                GrassStyle {
                    blades_per_m2: 500.0,
                    height: 0.5,
                    width: 0.01,
                    lush_color: [0.1, 0.13, 0.08],
                    dry_color: [0.2, 0.2, 0.14],
                    clump_size: 0.6,
                    clump_pull: 0.85,
                    bloom: 0.4 * spring.max(0.4),
                    bloom_color: [0.32, 0.22, 0.55],
                    bloom_size: 0.012,
                    bloom_length: 0.08,
                    ..GrassStyle::heather()
                },
            );
            // Poppies and crown daisies in spring.
            set(
                Buttercups,
                flowers(base, 0.14, [0.75, 0.05, 0.02], 0.045, spring),
            );
            set(
                Daisies,
                flowers(base, 0.12, [0.82, 0.68, 0.06], 0.04, spring),
            );
        }
        Biome::Desert => {
            // Bleached tussocks only; a rare desert flower.
            let tuft = biome_meadow(Biome::Desert);
            for k in [Buttercups, Daisies, Harebells, RedClover] {
                set(k, tuft);
            }
        }
        Biome::Temperate | Biome::Foothills => {}
    }
    // The floor under a country's woods is its trees' own litter.
    let litter = &mut kinds[Litter as usize - 1];
    match biome {
        // Pine, spruce and larch: a rust carpet of needles and scale, in fine tufts.
        Biome::Alpine | Biome::DryHills => {
            litter.height = 0.05;
            litter.width = 0.022;
            litter.lush_color = [0.085, 0.045, 0.022];
            litter.dry_color = [0.2, 0.11, 0.05];
        }
        // Big tropical leaves, slow to rot in the swamp's shade.
        Biome::Delta => {
            litter.height = 0.2;
            litter.width = 0.1;
            litter.blades_per_m2 *= 0.45;
        }
        // Small hard leaves of olive and evergreen oak, sun-bleached.
        Biome::Mediterranean | Biome::Steppe => {
            litter.height = 0.06;
            litter.width = 0.03;
            litter.dry_color = [0.24, 0.18, 0.1];
        }
        _ => {}
    }
    // Out of flower, a spike kind is its tall grass: bare racemes read as paddles.
    if meadow::blooming(day) < 0.25 {
        kinds[Fireweed as usize - 1] = kinds[Tall as usize - 1];
    }
    kinds
}

/// Whether `site` lies deep enough under a wood's crowns that its floor is fallen leaves, not
/// grass; `noise` (about -1..1) frays the edge.
fn under_crowns(site: &meadow::Site, noise: f32) -> bool {
    site.shade > 0.68 + 0.14 * noise && site.water < 0.75 && site.wear < 0.3
}

/// How much a biome favours each kind over the meadow's own weighing, ×.
fn kind_bias(biome: Biome, k: GrassKind) -> f32 {
    use GrassKind::*;
    match (biome, k) {
        (Biome::Foothills, Bracken) => 2.0,
        (Biome::Alpine, Tall) => 0.2,
        (Biome::Alpine, Turf) => 2.0,
        (Biome::Alpine, Heather) => 1.4,
        (Biome::OldForest, Bracken) => 2.6,
        (Biome::OldForest, Tall) => 1.5,
        (Biome::MarshWood | Biome::Delta, Sedge) => 3.5,
        (Biome::MarshWood | Biome::Delta, Tall) => 1.6,
        (Biome::Moorland, Heather) => 5.0,
        (Biome::Moorland, Bracken) => 1.8,
        (Biome::Moorland, Sedge) => 1.6,
        (Biome::Downland, Tall) => 0.25,
        (Biome::Downland, Turf) => 1.6,
        (Biome::Downland, Bracken) => 0.2,
        (Biome::Steppe, Dry) => 1.6,
        (Biome::Steppe, Bracken | Heather | Sedge) => 0.1,
        (Biome::Farmland, Tall) => 1.6,
        (Biome::DryHills, Heather) => 3.0,
        (Biome::DryHills, Dry) => 1.8,
        (Biome::Mediterranean, Heather) => 2.4,
        (Biome::Mediterranean, Dry) => 1.6,
        (Biome::Mediterranean, Bracken | Sedge) => 0.2,
        (Biome::Desert, Dry) => 3.0,
        (Biome::Desert, Bracken | Heather | Sedge | Tall) => 0.05,
        _ => 1.0,
    }
}

/// How often a biome's meadow flowers, × (the downs and the spring coast most).
fn flower_bias(biome: Biome) -> f32 {
    match biome {
        Biome::Downland | Biome::Alpine => 1.8,
        Biome::Mediterranean | Biome::Farmland => 1.5,
        Biome::Desert => 0.3,
        _ => 1.0,
    }
}

/// What a point of the field is like.
#[derive(Debug, Clone, Copy)]
struct Point {
    site: meadow::Site,
    /// Grass cover 0..1.
    density: f32,
    /// Cover 0..1 if fallen leaves lie here: as `density` but not thinned by the shade.
    litter: f32,
    dryness: f32,
    height: f32,
    /// Meters from the road's edge.
    road_m: f32,
}

/// The kind at a point of a biome's field: the meadow's weighing (`meadow::community`'s
/// rules), biased by the biome, with verge flowers along roads.
fn wild_kind(biome: Biome, p: &Point, x: f64, z: f64, seed: u64) -> GrassKind {
    use GrassKind::*;
    // Turf on a road's trodden shoulder, a strip of tall flowery verge beyond.
    let shoulder = 1.0 - smoothstep(1.0, 3.0, p.road_m);
    let verge = smoothstep(1.5, 3.5, p.road_m) * (1.0 - smoothstep(7.0, 12.0, p.road_m));
    let site = meadow::Site {
        wear: p.site.wear.max(shoulder),
        edge: p.site.edge.max(verge * 0.8),
        ..p.site
    };
    let k = meadow::community(&site, x, z, seed);
    // The biome's lean: re-pick among the host kinds by its bias, through the same brush.
    let host = k.host();
    let bias = kind_bias(biome, host);
    let brush = |salt: u64, scale: f64| fbm2(x / scale, z / scale, seed ^ salt, 3, 2.0, 0.5) as f32;
    // Each kind scores its bias (in octaves: twice the bias is one step ahead) plus its own
    // brush stroke, so a strongly favoured kind covers most ground and the others keep
    // swathes where their strokes run strong.
    let mut out = host;
    let mut best = bias.max(1e-3).ln() + 1.6 * brush(host as u64 * 77 + 1, 30.0);
    for alt in [Turf, Tall, Dry, Sedge, Bracken, Heather] {
        let b = kind_bias(biome, alt);
        if b <= 1.0 {
            continue;
        }
        let w = b.ln() + 1.6 * brush(alt as u64 * 131 + 7, 26.0);
        // Never reeds out of the wet, nor heather in a hollow's water.
        let fits = match alt {
            Sedge => site.water > 0.5,
            Heather => site.water < 0.6,
            Bracken => site.water < 0.75,
            _ => true,
        };
        if fits && w > best {
            best = w;
            out = alt;
        }
    }
    // Under an old wood's crowns ferns hold the floor in drifts tens of meters across, the
    // litter bare between them.
    if crate::stands::old_growth(biome)
        && site.shade > 0.5
        && site.water < 0.75
        && site.wear < 0.3
        && brush(0xfe54, 34.0) > -0.12
    {
        out = Bracken;
    }
    // Deep under the crowns grass gives out: the floor is last autumn's leaves, ragged at the
    // edge where the shade lets up. Ferns keep their drifts (an old wood's above, and in a
    // country that grows bracken a third of its floor) and reeds the wet.
    if under_crowns(&site, brush(0x1177, 9.0)) && !matches!(out, Bracken | Sedge) {
        let ferny = kind_bias(biome, Bracken) > 1.0 && brush(0xfe54, 34.0) > 0.25;
        return if ferny { Bracken } else { Litter };
    }
    if kind_bias(biome, out) < 0.3 && out != host {
        out = Meadow;
    } else if kind_bias(biome, out) < 0.3 {
        out = if biome == Biome::Desert { Dry } else { Meadow };
    }
    // Flowers in drifts, more along the verges and in the flowery countries.
    let drift = |salt: u64, scale: f64| {
        brush(salt, scale) + 0.2 * (flower_bias(biome) - 1.0) + 0.25 * verge
    };
    if k != host && out == host {
        return k;
    }
    match out {
        Meadow => [
            (Buttercups, drift(0xb07, 11.0)),
            (Daisies, drift(0xda1, 9.0)),
            (Harebells, drift(0x4a3, 7.0) - 0.05),
        ]
        .into_iter()
        .filter(|&(_, n)| n > 0.32)
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(Meadow, |(k, _)| k),
        // Grazed turf flowers too (clover, harebells, daisies on the downs and alps).
        Turf => [
            (RedClover, drift(0xc10, 6.0)),
            (Harebells, drift(0x4a3, 7.0) - 0.06),
            (Daisies, drift(0xda1, 9.0) - 0.08),
        ]
        .into_iter()
        .filter(|&(_, n)| n > 0.36)
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(Turf, |(k, _)| k),
        Dry if drift(0x7a4, 8.0) > 0.42 => Yarrow,
        Tall if verge > 0.5 && drift(0xf13, 10.0) > 0.45 => Fireweed,
        k => k,
    }
}

/// Everything laying a chunk out needs, owned, so it runs off the frame.
struct ChunkJob {
    corner: DVec3,
    chunk_m: f32,
    cam_y: f64,
    seed: u64,
    day: f32,
    biomes: BiomeMap,
    ground: Option<Ground>,
    water: Option<Water>,
    cover: ForestCover,
    /// Surfaces nothing grows on, and sand where little does.
    bare: Vec<SurfaceId>,
    sand: Option<SurfaceId>,
    /// Rectangles and circles left to others (ecology regions, keep-clears): world X/Z.
    regions: Vec<(DVec2, DVec2)>,
    keep_clear: Vec<KeepClear>,
}

impl ChunkJob {
    fn run(self) -> Option<Laid> {
        let n = (self.chunk_m / STEP_M).round() as usize + 1;
        let c = self.corner;
        let center = c + DVec3::new(self.chunk_m as f64 * 0.5, 0.0, self.chunk_m as f64 * 0.5);
        let mid = self
            .biomes
            .sample(DVec3::new(center.x, self.cam_y, center.z))?;
        let biome = mid.biome;
        let day = regional_day(self.day, &mid);
        let y_at = |x: f64, z: f64| -> Option<engine_world::GroundSample> {
            match &self.ground {
                Some(g) => g.sample(crate::ground_probe(g, x, z, self.cam_y)?),
                None => Some(engine_world::GroundSample {
                    height: 0.0,
                    normal: Vec3::Y,
                    surface: SurfaceId(0),
                }),
            }
        };
        let base_y = y_at(center.x, center.z)?.height;
        // The coarse lattice: biome numbers, the woods' shade, standing water.
        let m = (self.chunk_m / COARSE_M).ceil() as usize + 1;
        let mut coarse = Vec::with_capacity(m * m);
        for j in 0..m {
            for i in 0..m {
                let x = c.x + i as f64 * COARSE_M as f64;
                let z = c.z + j as f64 * COARSE_M as f64;
                let p = DVec3::new(x, base_y, z);
                let s = self.biomes.sample(p).unwrap_or(mid);
                let shade = self
                    .cover
                    .0
                    .sample(p)
                    .map_or(0.0, |f| f.density.clamp(0.0, 1.0));
                coarse.push((s, shade));
            }
        }
        let lerp_coarse = |lx: f32, lz: f32| {
            let (fx, fz) = (lx / COARSE_M, lz / COARSE_M);
            let (i, j) = ((fx as usize).min(m - 2), (fz as usize).min(m - 2));
            let (tx, tz) = (fx - i as f32, fz - j as f32);
            let at = |i: usize, j: usize| coarse[j * m + i];
            let mix4 = |f: &dyn Fn(&(BiomeSample, f32)) -> f32| {
                let a = f(&at(i, j)) + (f(&at(i + 1, j)) - f(&at(i, j))) * tx;
                let b = f(&at(i, j + 1)) + (f(&at(i + 1, j + 1)) - f(&at(i, j + 1))) * tx;
                a + (b - a) * tz
            };
            let road = |s: &(BiomeSample, f32)| s.0.road_m.min(200.0);
            (
                mix4(&|s| s.0.dry),
                mix4(&|s| s.0.wet),
                mix4(&|s| s.1),
                mix4(&road),
            )
        };
        let mut points = Vec::with_capacity(n * n);
        let mut any = false;
        for j in 0..n {
            for i in 0..n {
                let (lx, lz) = (i as f32 * STEP_M, j as f32 * STEP_M);
                let (x, z) = (c.x + lx as f64, c.z + lz as f64);
                let w = DVec2::new(x, z);
                let left_out = self
                    .regions
                    .iter()
                    .any(|(lo, hi)| w.x > lo.x && w.y > lo.y && w.x < hi.x && w.y < hi.y)
                    || self.keep_clear.iter().any(|k| {
                        DVec2::new(x - k.center.x, z - k.center.z).length() < k.radius as f64
                    });
                let g = y_at(x, z);
                let Some(g) = g else {
                    points.push(None);
                    continue;
                };
                let (dry, wet, shade, road_m) = lerp_coarse(lx, lz);
                // The lattice blurs a road's edge over meters: ask near one.
                let road_m = if road_m < 16.0 {
                    self.biomes.road_m(DVec3::new(x, g.height, z))
                } else {
                    road_m
                };
                let slope = 1.0 - g.normal.y.clamp(0.0, 1.0);
                let mut density = biome_density(biome);
                if left_out || self.bare.contains(&g.surface) || road_m < 0.6 {
                    density = 0.0;
                }
                if Some(g.surface) == self.sand {
                    density *= 0.25;
                }
                // Steep rock faces carry none; deep shade little.
                density *= 1.0 - smoothstep(0.35, 0.6, slope);
                // (An old wood's floor is ferns in its shade: thinned little.)
                let shy = if crate::stands::old_growth(biome) {
                    0.2
                } else {
                    0.6
                };
                // (Fallen leaves are not shaded out: where they lie this is undone.)
                let shaded = 1.0 - shy * smoothstep(0.55, 0.95, shade);
                density *= shaded;
                // Bare patches in dry country, more of them the drier. (Only there: a meadow, a
                // down or a moor is one sward, and the ground showing through it in patches
                // reads as sand.)
                let patch = fbm2(x / 9.0, z / 9.0, self.seed ^ 0xba7e, 3, 2.0, 0.5) as f32;
                let open = dry * open_ground(biome);
                density *= smoothstep(-0.55 + open * 0.9, -0.2 + open * 0.9, patch);
                if let Some(water) = &self.water
                    && water
                        .sample(DVec3::new(x, g.height + 0.05, z))
                        .is_some_and(|s| s.depth > 0.02)
                {
                    density = 0.0;
                }
                let hollow = fbm2(x / 40.0, z / 40.0, self.seed ^ 0x401, 3, 2.0, 0.5) as f32;
                let site = meadow::Site {
                    water: (0.5 + 0.45 * wet - 0.35 * dry + 0.25 * hollow).clamp(0.0, 1.0),
                    shade,
                    slope: (slope / 0.3).min(1.0),
                    sunny: g.normal.x.clamp(-1.0, 1.0),
                    wear: 0.0,
                    edge: smoothstep(0.2, 0.5, shade) * (1.0 - smoothstep(0.6, 0.85, shade)),
                    opened: 0.0,
                };
                let dryness = (biome_dryness(biome, day) + 0.35 * (dry - 0.3)
                    - 0.25 * (site.water - 0.5)
                    + 0.15 * slope)
                    .clamp(0.0, 1.0);
                any |= density > 0.0;
                points.push(Some(Point {
                    site,
                    density: density.clamp(0.0, 1.0),
                    litter: (density / shaded).clamp(0.0, 1.0),
                    dryness,
                    height: (g.height - base_y) as f32,
                    road_m,
                }));
            }
        }
        if !any {
            return None;
        }
        let half = self.chunk_m as f64 * 0.5;
        let mut field = GrassField {
            size: [self.chunk_m, self.chunk_m],
            resolution: [n as u32, n as u32],
            style: biome_meadow(biome),
            styles: biome_palette(biome, day),
            ..Default::default()
        };
        field.style.dryness = biome_dryness(biome, day);
        for (k, p) in points.iter().enumerate() {
            let (i, j) = (k % n, k / n);
            let (x, z) = (
                c.x + i as f64 * STEP_M as f64,
                c.z + j as f64 * STEP_M as f64,
            );
            match p {
                Some(p) => {
                    let kind = wild_kind(biome, p, x, z, self.seed);
                    field.heights.push(p.height);
                    field.density.push(if kind == GrassKind::Litter {
                        p.litter
                    } else {
                        p.density
                    });
                    field.dryness.push(p.dryness);
                    field.kinds.push(kind as u8);
                }
                None => {
                    field.heights.push(0.0);
                    field.density.push(0.0);
                    field.dryness.push(0.0);
                    field.kinds.push(0);
                }
            }
        }
        debug_assert_eq!(field.styles.len(), KINDS - 1);
        Some(Laid {
            center: DVec3::new(c.x + half, base_y, c.z + half),
            field,
            biome,
            day,
        })
    }
}

/// A chunk's seed: the same ground grows the same grass whenever it is laid out again.
fn seed_of(key: (i64, i64)) -> u64 {
    (key.0 as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (key.1 as u64).wrapping_mul(0xc2b2_ae3d)
}

/// Grow wild grass in the chunks near the camera, drop those it left, and redo them all when
/// the season has moved on a few days.
#[allow(clippy::too_many_arguments)]
pub fn stream_wild_grass(
    mut commands: Commands,
    settings: Res<WildGrass>,
    biomes: Option<Res<BiomeMap>>,
    season: Res<FoliageSeason>,
    cover: Res<ForestCover>,
    ground: Option<Res<Ground>>,
    water: Option<Res<Water>>,
    materials: Option<Res<SurfaceMaterials>>,
    cams: Query<(&Camera, &GlobalTransform)>,
    regions: Query<(&EcologyRegion, &GlobalTransform)>,
    mut state: ResMut<WildState>,
    mut loading: Option<ResMut<crate::loading::FoliageLoading>>,
) {
    let off = !settings.enabled || biomes.is_none();
    if off || settings.is_changed() || biomes.as_ref().is_some_and(|b| b.is_changed()) {
        for (_, e) in std::mem::take(&mut state.chunks) {
            commands.entity(e).despawn();
        }
        state.pending.clear();
        state.seen = None;
        if off {
            return;
        }
    }
    let Some(biomes) = biomes else {
        return;
    };
    let Some(cam) = camera_position(&cams) else {
        return;
    };
    let chunk_m = settings.chunk_m.max(8.0);
    let origin = state.origin;
    let key_of = |p: DVec3| {
        (
            ((p.x - origin.x) / chunk_m as f64).floor() as i64,
            ((p.z - origin.z) / chunk_m as f64).floor() as i64,
        )
    };
    let day = season.day_of_year;
    let seen = Some((key_of(cam), day.round() as i32));
    if state.seen == seen && state.pending.is_empty() {
        return;
    }
    state.seen = seen;
    let corner = |key: (i64, i64)| {
        origin
            + DVec3::new(
                key.0 as f64 * chunk_m as f64,
                0.0,
                key.1 as f64 * chunk_m as f64,
            )
    };
    // How far the chunk's nearest point is from the camera.
    let distance = |key: (i64, i64)| {
        let c = corner(key);
        let dx = (cam.x - (c.x + chunk_m as f64).min(cam.x).max(c.x)).abs();
        let dz = (cam.z - (c.z + chunk_m as f64).min(cam.z).max(c.z)).abs();
        DVec2::new(dx, dz).length() as f32
    };
    let reach = settings.reach_m;
    let gone: Vec<_> = state
        .chunks
        .keys()
        .copied()
        .filter(|&k| distance(k) > reach + chunk_m * 0.5)
        .collect();
    for k in gone {
        if let Some(e) = state.chunks.remove(&k) {
            commands.entity(e).despawn();
        }
    }
    state
        .pending
        .retain(|&k, _| distance(k) <= reach + chunk_m * 0.5);
    let (ci, cj) = key_of(cam);
    let r = (reach / chunk_m).ceil() as i64 + 1;
    let mut todo = Vec::new();
    for j in cj - r..=cj + r {
        for i in ci - r..=ci + r {
            let d = distance((i, j));
            if d > reach || state.pending.contains_key(&(i, j)) {
                continue;
            }
            let stale = !state.chunks.contains_key(&(i, j));
            if stale {
                todo.push((d, (i, j)));
            }
        }
    }
    todo.sort_by(|a, b| a.0.total_cmp(&b.0));
    let room = (settings.chunks_per_frame as usize).saturating_sub(state.pending.len());
    let pool = AsyncComputeTaskPool::try_get().filter(|_| settings.background);
    let named = |n: &str| materials.as_ref().and_then(|m| m.id(n));
    let bare: Vec<SurfaceId> = [
        "water", "snow", "ice", "rock", "concrete", "asphalt", "gravel",
    ]
    .into_iter()
    .filter_map(named)
    .collect();
    let sand = named("sand");
    let rects: Vec<(DVec2, DVec2)> = regions
        .iter()
        .map(|(r, t)| {
            let p = t.translation();
            let h = DVec2::new(r.half_extents[0] as f64, r.half_extents[1] as f64);
            (DVec2::new(p.x, p.z) - h, DVec2::new(p.x, p.z) + h)
        })
        .collect();
    // Chunks left for later frames: look again next frame even if the camera holds still.
    if todo.len() > room {
        state.seen = None;
    }
    for (_, key) in todo.into_iter().take(room) {
        let job = ChunkJob {
            corner: corner(key),
            chunk_m,
            cam_y: cam.y,
            seed: seed_of(key),
            day,
            biomes: biomes.clone(),
            ground: ground.as_deref().cloned(),
            water: water.as_deref().cloned(),
            cover: cover.clone(),
            bare: bare.clone(),
            sand,
            regions: rects.clone(),
            keep_clear: settings.keep_clear.clone(),
        };
        let out = Arc::new(Mutex::new(None));
        let slot = out.clone();
        let run = move || {
            // A chunk that fails to lay out grows nothing rather than holding loading forever.
            let laid = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job.run()))
                .unwrap_or_else(|_| {
                    tracing::warn!("foliage: a wild grass chunk failed to lay out");
                    None
                });
            if let Ok(mut s) = slot.lock() {
                *s = Some(laid);
            }
        };
        match pool {
            Some(pool) => pool.spawn(async move { run() }).detach(),
            None => run(),
        }
        state.pending.insert(
            key,
            Pending {
                corner: corner(key),
                out,
            },
        );
    }
    // Put the chunks whose fields are ready in place.
    let ready: Vec<_> = state
        .pending
        .iter()
        .filter(|(_, p)| p.out.lock().is_ok_and(|o| o.is_some()))
        .map(|(&k, _)| k)
        .collect();
    for key in ready {
        let p = state.pending.remove(&key).expect("pending chunk");
        let laid = p.out.lock().ok().and_then(|mut o| o.take()).flatten();
        if let Some(e) = state.chunks.remove(&key) {
            commands.entity(e).despawn();
        }
        // A chunk with nothing to grow still holds its key, so it isn't laid out again.
        let e = match laid {
            Some(l) => commands
                .spawn((
                    Transform::from_translation(l.center),
                    l.field,
                    WildChunk {
                        biome: l.biome,
                        day: l.day,
                    },
                ))
                .id(),
            None => commands
                .spawn((
                    Transform::from_translation(p.corner),
                    WildChunk {
                        biome: Biome::Desert,
                        day,
                    },
                ))
                .id(),
        };
        state.chunks.insert(key, e);
    }
    if let Some(l) = loading.as_mut() {
        let n = state.pending.len();
        if l.wild_building != n {
            l.wild_building = n;
        }
    }
}

/// Redo every chunk's looks when the calendar moves on (a day's step keeps its fields).
pub fn follow_season(
    season: Res<FoliageSeason>,
    biomes: Option<Res<BiomeMap>>,
    mut chunks: Query<(&mut WildChunk, &mut GrassField, &GlobalTransform)>,
    mut last: Local<Option<f32>>,
) {
    let day = season.day_of_year;
    let Some(biomes) = biomes else {
        return;
    };
    if last.is_some_and(|d| (d - day).abs() < 2.0) {
        return;
    }
    let moved = last.is_some();
    *last = Some(day);
    if !moved {
        return;
    }
    for (mut chunk, mut field, t) in &mut chunks {
        let Some(s) = biomes.sample(t.translation()) else {
            continue;
        };
        let d = regional_day(day, &s);
        let was = biome_dryness(chunk.biome, chunk.day);
        let now = biome_dryness(chunk.biome, d);
        for v in &mut field.dryness {
            *v = (*v + now - was).clamp(0.0, 1.0);
        }
        field.style.dryness = now;
        field.styles = biome_palette(chunk.biome, d);
        chunk.day = d;
    }
}

/// Follow a world shift: a translation moves the grid with the chunks; a turn regrows them.
pub fn follow_world_shift(
    mut commands: Commands,
    mut shifts: MessageReader<WorldShift>,
    mut state: ResMut<WildState>,
    mut settings: ResMut<WildGrass>,
) {
    for s in shifts.read() {
        // The circles left alone are places: they move with the world. Quietly, or everything
        // grown would be dropped and grown again for a setting that did not really change.
        for k in &mut settings.bypass_change_detection().keep_clear {
            k.center = s.point(k.center);
        }
        if s.is_translation_only() {
            state.origin = s.point(state.origin);
            for p in state.pending.values_mut() {
                p.corner = s.point(p.corner);
            }
        } else {
            for (_, e) in std::mem::take(&mut state.chunks) {
                commands.entity(e).despawn();
            }
            state.pending.clear();
            state.seen = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_assets::Assets;
    use engine_render::{Mesh, StandardMaterial};
    use engine_world::{BiomeQuery, ForestSample};

    #[test]
    fn a_circle_left_alone_moves_with_the_world_without_a_change_of_setting() {
        #[derive(Resource, Default)]
        struct Changes(u32);
        fn count(settings: Res<WildGrass>, mut n: ResMut<Changes>) {
            n.0 += settings.is_changed() as u32;
        }
        let mut app = engine_core::app::App::new();
        app.add_message::<WorldShift>()
            .init_resource::<WildState>()
            .init_resource::<Changes>()
            .insert_resource(WildGrass {
                keep_clear: vec![KeepClear {
                    center: DVec3::new(30.0, 5.0, 40.0),
                    radius: 12.0,
                }],
                ..Default::default()
            })
            .add_systems(Update, (follow_world_shift, count).chain());
        app.update();
        assert_eq!(
            app.world.resource::<Changes>().0,
            1,
            "set once, at the start"
        );
        app.world
            .write_message(WorldShift::translate(DVec3::new(-500.0, 0.0, 250.0)));
        app.update_n(2);
        let circle = app.world.resource::<WildGrass>().keep_clear[0];
        assert!((circle.center - DVec3::new(-470.0, 5.0, 290.0)).length() < 1e-6);
        assert_eq!(circle.radius, 12.0);
        // Moved quietly: a change of setting would drop and grow everything again.
        assert_eq!(app.world.resource::<Changes>().0, 1);
    }

    /// One country everywhere, a road along z = 0 (its edge 3 m out).
    struct Country(Biome);
    impl BiomeQuery for Country {
        fn sample(&self, _x: f64, z: f64) -> Option<BiomeSample> {
            Some(BiomeSample {
                biome: self.0,
                dry: if self.0 == Biome::Steppe { 0.6 } else { 0.2 },
                wet: if self.0 == Biome::MarshWood { 0.8 } else { 0.0 },
                road_m: (z.abs() - 3.0).max(0.0) as f32,
                ..Default::default()
            })
        }
    }

    struct NoWoods;
    impl engine_world::ForestQuery for NoWoods {
        fn sample(&self, _p: DVec3) -> Option<ForestSample> {
            None
        }
    }

    fn lay(biome: Biome, corner: DVec3) -> Laid {
        ChunkJob {
            corner,
            chunk_m: 64.0,
            cam_y: 0.0,
            seed: 7,
            day: 190.0,
            biomes: BiomeMap::new(Arc::new(Country(biome))),
            ground: Some(Ground::default()),
            water: None,
            cover: ForestCover(Arc::new(NoWoods)),
            bare: Vec::new(),
            sand: None,
            regions: Vec::new(),
            keep_clear: Vec::new(),
        }
        .run()
        .expect("grass")
    }

    fn share(l: &Laid, k: GrassKind) -> f32 {
        let grown = l.field.density.iter().filter(|&&d| d > 0.0).count().max(1);
        let n = l
            .field
            .kinds
            .iter()
            .zip(&l.field.density)
            .filter(|&(&kk, &d)| kk == k as u8 && d > 0.0)
            .count();
        n as f32 / grown as f32
    }

    #[test]
    fn each_country_grows_its_own_grass() {
        let far = DVec3::new(0.0, 0.0, 200.0);
        let steppe = lay(Biome::Steppe, far);
        let marsh = lay(Biome::MarshWood, far);
        let moor = lay(Biome::Moorland, far);
        // The steppe's feather grass: plumed, tall and fine; no reeds out of the wet.
        assert!(steppe.field.style.bloom_length > 0.3);
        assert_eq!(share(&steppe, GrassKind::Sedge), 0.0);
        // Reed beds in the marsh, heather on the moor, both in swathes.
        assert!(
            share(&marsh, GrassKind::Sedge) > 0.25,
            "{}",
            share(&marsh, GrassKind::Sedge)
        );
        assert!(marsh.field.styles[GrassKind::Sedge as usize - 1].height > 1.5);
        assert!(
            share(&moor, GrassKind::Heather) > 0.25,
            "{}",
            share(&moor, GrassKind::Heather)
        );
        assert_eq!(steppe.field.styles.len(), KINDS - 1);
    }

    #[test]
    fn the_road_stays_bare_and_its_verges_are_turf_and_flowers() {
        let l = lay(Biome::Farmland, DVec3::new(0.0, 0.0, -32.0));
        let n = l.field.resolution[0] as usize;
        let at = |i: usize, j: usize| j * n + i;
        // z = -32 + j: the road's edge is 3 m either side of z = 0 (j = 32).
        for i in 0..n {
            for j in 30..=34 {
                assert_eq!(l.field.density[at(i, j)], 0.0, "on the road at {i},{j}");
            }
        }
        let verge = (0..n)
            .flat_map(|i| [at(i, 26), at(i, 27), at(i, 37), at(i, 38)])
            .filter(|&k| l.field.density[k] > 0.0)
            .collect::<Vec<_>>();
        let flowery = |k: usize| {
            use GrassKind::*;
            matches!(
                GrassKind::from_u8(l.field.kinds[k]),
                Some(Turf | RedClover | Buttercups | Daisies | Harebells | Fireweed | Tall)
            )
        };
        let on_verge = verge.iter().filter(|&&k| flowery(k)).count() as f32 / verge.len() as f32;
        assert!(on_verge > 0.6, "{on_verge}");
    }

    /// A closed wood everywhere off the road.
    struct Wood;
    impl engine_world::ForestQuery for Wood {
        fn sample(&self, _p: DVec3) -> Option<ForestSample> {
            Some(ForestSample {
                density: 1.0,
                conifer: 0.0,
            })
        }
    }

    #[test]
    fn a_woods_floor_is_fallen_leaves_not_thinned_grass() {
        let under = |biome: Biome| {
            ChunkJob {
                corner: DVec3::new(0.0, 0.0, 200.0),
                chunk_m: 64.0,
                cam_y: 0.0,
                seed: 7,
                day: 190.0,
                biomes: BiomeMap::new(Arc::new(Country(biome))),
                ground: Some(Ground::default()),
                water: None,
                cover: ForestCover(Arc::new(Wood)),
                bare: Vec::new(),
                sand: None,
                regions: Vec::new(),
                keep_clear: Vec::new(),
            }
            .run()
            .expect("a floor")
        };
        let wood = under(Biome::Farmland);
        let litter = share(&wood, GrassKind::Litter);
        assert!(litter > 0.8, "{litter}");
        // The leaves lie as thick as the meadow would grow in the open, not shaded out.
        let thick = wood
            .field
            .kinds
            .iter()
            .zip(&wood.field.density)
            .filter(|&(&k, &d)| k == GrassKind::Litter as u8 && d > 0.95)
            .count() as f32
            / wood.field.kinds.len() as f32;
        assert!(thick > 0.7, "{thick}");
        let style = wood.field.styles[GrassKind::Litter as usize - 1];
        assert!(style.lying > 0.5 && style.leaf > 0.5);
        assert!(style.blades_per_m2 <= wood.field.style.blades_per_m2);
        // An old wood keeps its fern drifts and lies in leaves between them; no grass.
        let old = under(Biome::OldForest);
        let ferns = share(&old, GrassKind::Bracken);
        let leaves = share(&old, GrassKind::Litter);
        assert!(ferns > 0.4 && leaves > 0.05, "{ferns} {leaves}");
        assert!(ferns + leaves > 0.95, "{ferns} {leaves}");
        // Out in the open the same country is all grass.
        assert_eq!(
            share(
                &lay(Biome::Farmland, DVec3::new(0.0, 0.0, 200.0)),
                GrassKind::Litter
            ),
            0.0
        );
    }

    #[test]
    fn seasons_follow_the_region() {
        // The steppe and the Mediterranean burn off in the summer drought, the downs don't.
        assert!(biome_dryness(Biome::Steppe, 230.0) > 0.6);
        assert!(biome_dryness(Biome::Mediterranean, 210.0) > 0.6);
        assert!(
            biome_dryness(Biome::Mediterranean, 115.0) < 0.3,
            "green in spring"
        );
        assert!(biome_dryness(Biome::Downland, 190.0) < 0.2);
        // A region 90 days ahead shows its autumn in July.
        let s = BiomeSample {
            season_days: 90.0,
            ..Default::default()
        };
        assert!((regional_day(190.0, &s) - 280.0).abs() < 1e-3);
    }

    fn app() -> (App, Entity) {
        let mut app = App::new();
        app.world
            .resource_mut::<Time>()
            .set_source(engine_core::time::TimeSource::Manual {
                step_secs: 1.0 / 60.0,
            });
        app.add_plugins(engine_world::WorldPlugin);
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<engine_render::Image>>()
            .add_plugins(crate::FoliagePlugin);
        app.world.insert_resource(crate::PlantLibrary {
            species: Vec::new(),
        });
        app.world.insert_resource(WildGrass {
            background: false,
            chunks_per_frame: 64,
            ..Default::default()
        });
        let cam = app
            .world
            .spawn((Camera::default(), Transform::from_translation(DVec3::ZERO)))
            .id();
        (app, cam)
    }

    fn chunks(app: &mut App) -> Vec<DVec3> {
        let mut q = app
            .world
            .query_filtered::<&GlobalTransform, (With<WildChunk>, With<GrassField>)>();
        q.iter(&app.world).map(|t| t.translation()).collect()
    }

    #[test]
    fn wild_grass_grows_round_the_camera_only_where_a_biome_map_says() {
        let (mut app, cam) = app();
        app.update_n(3);
        assert!(chunks(&mut app).is_empty(), "no biome map, no wild grass");
        app.world
            .insert_resource(BiomeMap::new(Arc::new(Country(Biome::Downland))));
        app.update_n(12);
        // Every chunk in reach, not only the first frame's few, even with the camera still.
        let near = chunks(&mut app);
        assert!(near.len() >= 9, "{}", near.len());
        assert!(
            near.iter()
                .all(|p| DVec2::new(p.x, p.z).length() < 85.0 + 64.0)
        );
        // The camera walks on 1 km: the chunks behind go, new ones grow round it.
        app.world.get_mut::<Transform>(cam).unwrap().translation = DVec3::new(1000.0, 0.0, 0.0);
        app.update_n(3);
        let there = chunks(&mut app);
        assert!(!there.is_empty());
        assert!(
            there.iter().all(|p| (p.x - 1000.0).abs() < 85.0 + 64.0),
            "{there:?}"
        );
        // The map goes: so does the grass.
        app.world.remove_resource::<BiomeMap>();
        app.update_n(2);
        assert!(chunks(&mut app).is_empty());
    }
}
