//! The homes of a hamlet, a village, a walled town or a farm out of ready-made parts
//! (`engine_kit::house`): each stands on the plot of the house it replaces, with a path to its
//! own door, and no two are alike; a
//! walled town's stand in closed rows. Inns, chapels, barns and halls stay as their blueprints
//! make them, with rooms to walk into.

use engine_kit::house::{self, BALCONY, HIPPED, SHOP};

use super::quarter::width;
use super::*;
use crate::town_house::{HouseMade, STOREY};

impl Kind {
    /// Whether its homes can be made of parts.
    pub fn has_homes(self) -> bool {
        matches!(
            self,
            Kind::Hamlet | Kind::Village | Kind::Town | Kind::Quarter | Kind::Farmstead
        )
    }
}

/// How far its street door is from the middle of a house's front.
pub(super) fn door(piece: &KitPiece) -> Option<f64> {
    let plan = house::plan(piece, &house::traits(&piece.look));
    let door = plan.parts.iter().find(|p| p.part == "door")?;
    Some(door.at.x as f64)
}

impl Site<'_> {
    /// Whether the blueprint `key` is a home that is made of parts here.
    pub(super) fn of_parts(&self, key: &str) -> bool {
        !self.look.parts.is_empty()
            && self.kind.has_homes()
            && matches!(key, "cottage" | "house" | "townhouse" | "shop")
    }

    /// The house out of parts on a plot `wide` meters across and deep.
    pub(super) fn made(&mut self, key: &str, size: [i32; 3], hip: bool, wide: DVec2) -> KitPiece {
        let storeys =
            blueprints::find(key).map_or(size[2], |b| if b.sized { size[2] } else { b.size[2] });
        let more = i32::from(self.rng.chance(15));
        let high = (storeys + more).max(1) as f32 * STOREY;
        let mut flags = 0;
        for (on, flag) in [
            (key == "shop", SHOP),
            (hip, HIPPED),
            (storeys > 1 && self.rng.chance(25), BALCONY),
        ] {
            if on {
                flags |= flag;
            }
        }
        KitPiece::new("house", Style::Timber)
            .look(&self.look.parts)
            .sized([wide.x as f32, high, wide.y as f32])
            .seed(1 + self.rng.below(900))
            .flags(flags)
    }

    /// Hangs on the bare walls of the houses of parts what their people hang there: washing,
    /// ladders, nets, ivy ([`house::hangings`]).
    pub(super) fn hang_out(&mut self) {
        let mut out = Vec::new();
        for (piece, at) in self.plan.loose.iter().filter(|(p, _)| p.piece == "house") {
            let plan = house::plan(piece, &house::traits(&piece.look));
            let salt = self.rng.below(1 << 20);
            let dice = |k: u32| {
                let h = (salt ^ k.wrapping_mul(0x9e37_79b9)).wrapping_mul(0x85eb_ca6b);
                (h ^ (h >> 13)).wrapping_mul(0xc2b2_ae35) >> 8
            };
            for (thing, own) in house::hangings(&plan, 45, dice) {
                let there = Transform {
                    translation: at.translation + at.rotation.as_dquat() * own.translation,
                    rotation: at.rotation * own.rotation,
                    ..*at
                };
                out.push((thing, there));
            }
        }
        self.plan.loose.extend(out);
    }

    /// The homes of a walled town: rows wall to wall down both sides of its main street and of
    /// its lanes, as far as the walls about `middle`, `r` meters off, leave room.
    pub(super) fn closed_rows(
        &mut self,
        main: &[DVec2],
        lanes: &[Vec<DVec2>],
        middle: DVec2,
        r: f64,
    ) {
        let made = HouseMade {
            look: self.look.parts.clone(),
            floors: 3,
            shop: true,
            few: true,
            ..HouseMade::default()
        };
        let inside: Vec<DVec2> = main
            .iter()
            .copied()
            .filter(|p| p.distance(middle) < r - 6.0)
            .collect();
        for side in [1.0, -1.0] {
            self.terraces(&inside, width("street"), side, &made);
        }
        for way in lanes {
            let low = HouseMade {
                floors: 2 + self.rng.below(2),
                shop: self.rng.chance(20),
                balcony: self.rng.chance(50),
                ..made.clone()
            };
            for side in [1.0, -1.0] {
                self.terraces(way, width("path"), side, &low);
            }
        }
    }

    /// What people leave at the front walls of homes that stand by themselves.
    pub(super) fn leavings(&mut self) {
        for i in 0..self.plan.lots.len() {
            let Some(made) = self.plan.lots[i].made.clone() else {
                continue;
            };
            if self.rng.chance(60) {
                let rect = lot_rect(&self.plan.lots[i]);
                self.goods(&made, &rect);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn all() -> Vec<(String, Plan)> {
        let mut out = Vec::new();
        let hill = |p: DVec2| Some(p.x * 0.05 + (p.y * 0.05).sin() * 1.5);
        for kind in [Kind::Hamlet, Kind::Village, Kind::Town, Kind::Farmstead] {
            for size in 0..3 {
                for roll in 0..5 {
                    let at = DVec2::new(20.0, -12.0);
                    let plan = lay_out(kind, size, at, 0.4, roll, "oak", &mut { hill });
                    out.push((format!("{kind:?} {size} {roll}"), plan));
                }
            }
        }
        out
    }

    /// Every home is made of parts, hardly two are alike, each has its door where its path and
    /// its steps go, and none stands in another or in a road.
    #[test]
    fn homes_are_made_of_parts() {
        let homes = ["cottage", "house", "townhouse", "shop"];
        for (what, plan) in all() {
            let mut kinds = HashSet::new();
            for lot in &plan.lots {
                let Some(made) = &lot.made else {
                    assert!(!homes.contains(&lot.key), "{what}: a {}", lot.key);
                    continue;
                };
                assert_eq!(lot.door, door(made), "{what}");
                let size = made.size();
                assert_eq!([size.x as f64, size.z as f64], lot.wide.to_array());
                assert!(lot.door.is_some_and(|x| x.abs() < lot.wide.x * 0.5));
                kinds.insert(serde_json::to_string(made).unwrap());
            }
            let n = plan.lots.iter().filter(|l| l.made.is_some()).count();
            assert!(kinds.len() * 10 >= n * 9, "{what}: {} of {n}", kinds.len());
            let town = what.starts_with("Town");
            assert!(plan.homes() > n && town || n > 0, "{what}: {n}");
            let boxes: Vec<Rect> = plan.lots.iter().map(lot_rect).collect();
            for (i, a) in boxes.iter().enumerate() {
                assert!(boxes[i + 1..].iter().all(|b| !a.meets(b, 0.2)), "{what}");
                assert!(!plan.ways.iter().any(|w| w.meets(a, 0.0)), "{what}");
            }
        }
    }

    /// Inside a town's walls more than half of the homes share a wall with the next one, there
    /// are many of them, and none stands outside.
    #[test]
    fn a_walled_town_is_built_closely() {
        for (what, plan) in all().iter().filter(|(what, _)| what.starts_with("Town")) {
            let made = |p: &&(KitPiece, Transform)| p.0.piece == "house";
            let homes: Vec<_> = plan.loose.iter().filter(made).collect();
            let both = house::PARTY_LEFT | house::PARTY_RIGHT;
            let shared = homes.iter().filter(|(p, _)| p.flags & both != 0).count();
            assert!(homes.len() > 20, "{what}: {}", homes.len());
            assert!(
                shared * 2 > homes.len(),
                "{what}: {shared} of {}",
                homes.len()
            );
            for (p, at) in &homes {
                let far = flat(at.translation).distance(plan.middle) + p.size().z as f64 * 0.5;
                assert!(far < plan.reach / 1.35 + 1.0, "{what}: outside the walls");
            }
        }
    }
}
