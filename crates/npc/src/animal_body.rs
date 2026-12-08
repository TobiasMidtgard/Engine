//! Animals in the animation module's bodies (characters week A4). Deer, wolves, boars and
//! rabbits ask it for a body (a `BodyRequest` of their kind, with their seed and, for the young
//! and for big males, their shoulder height). The animal brain moves them as before (their
//! `Transform`, the animation module picks the gait from the speed). It also tells the body
//! what the animal is doing: `alert` (head up, ears forward), `graze` (head down feeding),
//! `lie` (lying down) and `downed` (killed: it falls and stays down) as `AnimationParams`,
//! and `flinch` (hurt), `rear` (a deer bolting from something close) and `howl` (a wolf) as
//! triggers.
//!
//! While no module answers (no `SkeletonPose` appears), the sculpted stand-in body
//! (`visuals/animal.rs`) is drawn and posed as before. Once one does, the stand-in and its fur
//! coat are hidden, and they come back if the body goes away. Starlings keep the stand-in: a
//! flying body needs the module's wing rig, a later round.

use engine_core::prelude::*;
use engine_world::animation::BodyRequest;

use crate::agent::NpcSettings;
use crate::seed::Seed;
use crate::wildlife::{Animal, Species};

/// The animation module's body kind for `species` (`None`: it keeps the stand-in).
pub fn kind_of(species: Species) -> Option<&'static str> {
    match species {
        Species::Deer => Some("deer"),
        Species::Wolf => Some("wolf"),
        Species::Boar => Some("boar"),
        Species::Rabbit => Some("rabbit"),
        Species::Dog => Some("dog"),
        Species::Sheep => Some("sheep"),
        Species::Bear => Some("bear"),
        Species::Horse => Some("horse"),
        Species::Fox => Some("fox"),
        Species::Rat => Some("rat"),
        Species::Bird => None,
    }
}

/// The body kind `animal` asks for: its breed's (a bird's gull, heron, eagle), else its
/// species'.
pub fn body_kind(animal: &Animal) -> Option<&str> {
    match animal.breed.as_deref() {
        // The animation module tells an ibex billy (a steinbock) by its kind.
        Some("ibex") if animal.male && !animal.young => Some("steinbock"),
        Some(b) => Some(b),
        None => kind_of(animal.species),
    }
}

/// The shoulder height to ask for, m: `None` (the module's typical adult, and a breed's) but
/// for the young (half grown) and the big males (a stag, a tusker).
pub fn withers(animal: &Animal) -> Option<f32> {
    let adult = match animal.species {
        Species::Deer => 1.2,
        Species::Wolf => 0.8,
        Species::Boar => 0.85,
        Species::Rabbit => 0.2,
        Species::Dog => 0.6,
        Species::Sheep => 0.7,
        Species::Bear => 1.0,
        Species::Horse => 1.6,
        Species::Fox => 0.4,
        Species::Rat => 0.075,
        Species::Bird => return None,
    };
    let k = animal.scale;
    // A breed's grown body is the module's own size for it (a chamois, an ibex billy, a pony).
    if animal.breed.is_some() && !animal.young {
        return None;
    }
    if animal.young {
        Some(adult * 0.5 * k)
    } else if animal.male && matches!(animal.species, Species::Deer | Species::Boar) {
        Some(adult * 1.1 * k)
    } else if k != 1.0 {
        Some(adult * k)
    } else {
        None
    }
}

/// The body `animal` asks for.
pub fn request(animal: &Animal, seed: u64) -> Option<BodyRequest> {
    let kind = body_kind(animal)?;
    let mut req = BodyRequest::new(kind).with_seed(seed);
    if let Some(m) = &animal.model {
        req = req.with_model(m.clone());
    }
    Some(BodyRequest {
        height: withers(animal),
        ..req
    })
}

/// Animals that may ask, with what they asked for.
pub(crate) type Asking<'a> = (
    Entity,
    &'a Animal,
    Option<&'a Seed>,
    Option<&'a BodyRequest>,
    Has<AnimalBody>,
);

/// This crate gave the animal its `BodyRequest` (and takes it away again).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct AnimalBody;

/// Give and take away animals' `BodyRequest`s (`NpcSettings::anim_bodies`). Run by the system
/// that asks for fighters' bodies, so its commands add no sync point of their own.
pub(crate) fn give_animal_bodies(
    commands: &mut Commands,
    settings: &NpcSettings,
    q: &Query<Asking, Without<crate::Npc>>,
) {
    for (e, animal, seed, asked, ours) in q {
        let want = settings.anim_bodies && body_kind(animal).is_some();
        match (want, asked) {
            (true, None) => {
                let Some(req) = request(animal, seed.map_or(0, |s| s.0)) else {
                    continue;
                };
                commands.entity(e).try_insert((req, AnimalBody));
            }
            (false, Some(_)) if ours => {
                commands.entity(e).try_remove::<(BodyRequest, AnimalBody)>();
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_animal_wears_its_model_file_on_its_kinds_rig() {
        let horse = Animal {
            model: Some("anim/generated/horse.glb".into()),
            ..Animal::new(Species::Horse)
        };
        let r = request(&horse, 3).unwrap();
        assert_eq!(r.kind, "horse");
        assert_eq!(r.model.as_deref(), Some("anim/generated/horse.glb"));
        assert_eq!(
            request(&Animal::new(Species::Horse), 3).unwrap().model,
            None
        );
    }

    #[test]
    fn every_animal_but_birds_asks_for_a_body_of_its_own() {
        for s in Species::ALL {
            let r = request(&Animal::new(s), 7);
            assert_eq!(r.is_some(), s != Species::Bird, "{s:?}");
        }
        for (s, kind) in [
            (Species::Dog, "dog"),
            (Species::Sheep, "sheep"),
            (Species::Bear, "bear"),
        ] {
            assert_eq!(request(&Animal::new(s), 7).unwrap().kind, kind);
        }
        let pup = Animal {
            young: true,
            ..Animal::new(Species::Dog)
        };
        assert!(withers(&pup).unwrap() < 0.4);
        let fawn = Animal {
            young: true,
            ..Animal::new(Species::Deer)
        };
        let doe = Animal::new(Species::Deer);
        let stag = Animal {
            male: true,
            ..Animal::new(Species::Deer)
        };
        assert_eq!(request(&doe, 7).unwrap().kind, "deer");
        assert_eq!(request(&doe, 7).unwrap().seed, 7);
        assert_eq!(withers(&doe), None);
        assert!(withers(&fawn).unwrap() < withers(&stag).unwrap());
        // A bird with a breed asks for that bird's body.
        let gull = Animal {
            breed: Some("gull".into()),
            ..Animal::new(Species::Bird)
        };
        assert_eq!(request(&gull, 3).unwrap().kind, "gull");
        assert_eq!(request(&gull, 3).unwrap().height, None);
        // A chamois and an ibex in goats' bodies at the module's own size; the billy a
        // steinbock; their kids half grown.
        let chamois = Animal {
            scale: 0.62,
            breed: Some("chamois".into()),
            ..Animal::new(Species::Deer)
        };
        let r = request(&chamois, 3).unwrap();
        assert_eq!((r.kind.as_str(), r.height), ("chamois", None));
        let billy = Animal {
            male: true,
            breed: Some("ibex".into()),
            ..Animal::new(Species::Deer)
        };
        assert_eq!(request(&billy, 3).unwrap().kind, "steinbock");
        let kid = Animal {
            young: true,
            ..chamois.clone()
        };
        assert!(request(&kid, 3).unwrap().height.unwrap() < 0.5);
    }
}
