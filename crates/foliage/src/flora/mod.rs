//! The plant generator: any number of plant kinds, earthly and alien, from a genome of a few
//! dozen numbers.
//!
//! A [`Genome`] says what kind of plant something is (its form, sizes, arrangement, organs,
//! colors); [`Genome::graph`] unfolds it into a [growth graph](crate::growth), which grows
//! each individual from a seed, day by day, into meshes. Eight forms share the same organs:
//! ferns (and tree ferns), fungi, climbers, flowering herbs, succulents, cacti, rooted
//! trunks (palms, cycads, stilt roots) and trees.
//!
//! - [`library::terrestrial`]: kinds after real species, with where they live.
//! - [`library::alien`]: an alien flora for an [`AlienWorld`] (its star colors the plants,
//!   its gravity sizes them), each kind an earthly form with one strange thing about it.
//! - [`Genome::random`] and [`alienize`]: new kinds without end.
//!
//! ```no_run
//! use engine_foliage::flora::{AlienWorld, Form, Genome, alienize};
//! use engine_foliage::growth::GrowingPlant;
//!
//! let fern = Genome::random(Form::Fern, 42);
//! let strange = alienize(&fern, &AlienWorld::default(), 1);
//! let plant = GrowingPlant {
//!     graph: Some(strange.graph()),
//!     age_days: strange.mature_days(),
//!     ..Default::default()
//! };
//! ```

pub mod alien;
pub mod genome;
pub mod library;
pub mod scatter;

pub use alien::{AlienWorld, Star, alienize};
pub use genome::{Cap, FlowerOrgan, Form, Genome, Glow, Inflorescence, LeafOrgan};
pub use library::{Pattern, Species};
pub use scatter::{FloraState, WildFlora};

use crate::growth::{GrownMeshes, Skeleton, grow_meshes};

/// One plant of a kind, grown from `seed` to its prime, as meshes (`detail` 1: full).
pub fn grow(genome: &Genome, seed: u64, detail: f32) -> GrownMeshes {
    let graph = genome.graph();
    let sk = Skeleton::develop(&graph, seed);
    grow_meshes(&graph, &sk, genome.mature_days(), detail)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn triangles(g: &Genome, seed: u64, detail: f32) -> usize {
        grow(g, seed, detail).triangles()
    }

    #[test]
    fn every_kind_in_the_library_grows() {
        let world = AlienWorld::default();
        let all: Vec<Species> = library::terrestrial()
            .into_iter()
            .chain(library::alien(&world))
            .filter(|s| s.genome.form != Form::Tree)
            .collect();
        assert!(all.len() >= 80, "{} kinds", all.len());
        for s in &all {
            let graph = s.genome.graph();
            graph
                .validate()
                .unwrap_or_else(|e| panic!("{}: {e}", s.genome.name));
            let n = triangles(&s.genome, 3, 1.0);
            assert!(n > 40, "{} grew only {n} triangles", s.genome.name);
            assert!(n < 900_000, "{} grew {n} triangles", s.genome.name);
            assert!(!s.habitat.is_empty());
        }
    }

    /// `cargo test -p engine_foliage --lib flora::tests::print -- --ignored --nocapture`
    #[test]
    #[ignore = "prints each kind's triangle counts"]
    fn print_triangles() {
        let world = AlienWorld::default();
        for s in library::terrestrial()
            .into_iter()
            .chain(library::alien(&world))
        {
            if s.genome.form == Form::Tree {
                continue;
            }
            let t = std::time::Instant::now();
            let near = triangles(&s.genome, 3, 0.8);
            let ms = t.elapsed().as_secs_f32() * 1000.0;
            let mid = triangles(&s.genome, 3, 0.35);
            let at = std::env::var("FLORA_AT").ok().and_then(|v| v.parse().ok());
            let far = grow(&s.genome, 3, at.unwrap_or(0.14));
            println!(
                "{:28} {:>9} near {:>8} mid {:>8} far {:>7.1} ms   far stems {} leaves {} petals {} fruit {} glow {}",
                s.genome.name,
                near,
                mid,
                far.triangles(),
                ms,
                far.stems.indices.len() / 3,
                far.leaves.indices.len() / 3,
                far.petals.indices.len() / 3,
                far.fruit.indices.len() / 3,
                far.glow.indices.len() / 3,
            );
        }
    }

    /// `FLORA_KIND=ivy cargo test -p engine_foliage --lib flora::tests::organs -- --ignored --nocapture`
    #[test]
    #[ignore = "prints one kind's organs by node"]
    fn organs_of_a_kind() {
        let name = std::env::var("FLORA_KIND").unwrap_or_else(|_| "ivy".into());
        let world = AlienWorld::default();
        let Some(s) = library::terrestrial()
            .into_iter()
            .chain(library::alien(&world))
            .find(|s| s.genome.name == name)
        else {
            panic!("no kind named {name}");
        };
        let graph = s.genome.graph();
        let sk = Skeleton::develop(&graph, 3);
        let mut count: std::collections::BTreeMap<&str, usize> = Default::default();
        for o in &sk.organs {
            *count.entry(sk.names[o.node].as_str()).or_default() += 1;
        }
        println!("{name}: {count:?}");
        for (what, g) in [
            ("as is", s.genome.clone()),
            (
                "no flowers",
                Genome {
                    flowers: 0,
                    inflorescence: Inflorescence::Solitary,
                    ..s.genome.clone()
                },
            ),
            (
                "one stem",
                Genome {
                    count: 1,
                    ..s.genome.clone()
                },
            ),
        ] {
            for detail in [0.8, 0.35, 0.14] {
                let m = grow(&g, 3, detail);
                println!(
                    "  {what:10} at {detail}: stems {} leaves {} petals {} fruit {} glow {}",
                    m.stems.indices.len() / 3,
                    m.leaves.indices.len() / 3,
                    m.petals.indices.len() / 3,
                    m.fruit.indices.len() / 3,
                    m.glow.indices.len() / 3
                );
            }
        }
    }

    #[test]
    fn names_are_unique() {
        let mut names: Vec<String> = library::terrestrial()
            .into_iter()
            .chain(library::alien(&AlienWorld::default()))
            .map(|s| s.genome.name)
            .collect();
        let n = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), n);
    }

    #[test]
    fn random_kinds_of_every_form_grow() {
        for form in Form::ALL {
            if form == Form::Tree {
                continue;
            }
            for seed in 0..6 {
                let g = Genome::random(form, seed);
                g.graph()
                    .validate()
                    .unwrap_or_else(|e| panic!("{}: {e}", g.name));
                assert!(triangles(&g, seed, 0.6) > 20, "{} is empty", g.name);
                let a = alienize(&g, &AlienWorld::default(), seed);
                a.graph()
                    .validate()
                    .unwrap_or_else(|e| panic!("alien {}: {e}", a.name));
                assert!(triangles(&a, seed, 0.6) > 20, "alien {} is empty", a.name);
            }
        }
    }

    #[test]
    fn a_seed_grows_the_same_plant_twice_and_seeds_differ() {
        let g = Genome::random(Form::Herb, 5);
        let a = grow(&g, 11, 1.0);
        let b = grow(&g, 11, 1.0);
        assert_eq!(a.triangles(), b.triangles());
        assert_eq!(a.leaves.vertices.len(), b.leaves.vertices.len());
        let kinds: std::collections::BTreeSet<usize> = (0..8)
            .map(|s| triangles(&Genome::random(Form::Herb, s), 1, 1.0))
            .collect();
        assert!(kinds.len() >= 6, "random herbs look alike: {kinds:?}");
    }

    #[test]
    fn a_star_colors_its_plants_and_gravity_sizes_them() {
        let fern = Genome::of(Form::Fern, "fern");
        let red = AlienWorld {
            star: Star::M,
            ..Default::default()
        };
        let dark = red.color(&fern, 0);
        let lum = |c: [f32; 3]| c[0] + c[1] + c[2];
        assert!(lum(dark.foliage) < 0.4 * lum(fern.foliage));
        let light = AlienWorld {
            gravity: 0.3,
            ..Default::default()
        };
        let heavy = AlienWorld {
            gravity: 2.5,
            ..Default::default()
        };
        assert!(light.color(&fern, 0).height_m > 1.3 * fern.height_m);
        assert!(heavy.color(&fern, 0).height_m < 0.8 * fern.height_m);
    }

    #[test]
    fn far_plants_are_drawn_lighter() {
        for s in library::terrestrial().iter().take(12) {
            let near = triangles(&s.genome, 2, 1.0);
            let far = triangles(&s.genome, 2, 0.12);
            assert!(far < near, "{}: {far} far, {near} near", s.genome.name);
        }
    }

    #[test]
    fn a_glowing_kind_has_glowing_parts() {
        let world = AlienWorld::default();
        let glowing = library::alien(&world)
            .into_iter()
            .filter(|s| s.genome.glow != Glow::None && s.genome.form != Form::Tree)
            .take(10)
            .collect::<Vec<_>>();
        assert!(glowing.len() >= 8);
        for s in glowing {
            let m = grow(&s.genome, 4, 1.0);
            assert!(!m.glow.is_empty(), "{} has nothing glowing", s.genome.name);
        }
    }
}
