//! The homes of a hamlet, a village, a walled town or a farm out of ready-made parts
//! (`engine_kit::house`): each stands on the plot of the house it replaces, with a path to its
//! own door, and no two are alike; a
//! walled town's stand in closed rows. Inns, chapels, barns and halls stay as their blueprints
//! make them, with rooms to walk into.

use engine_kit::house::{self, BALCONY, HIPPED, SHOP, Space};

use super::quarter::width;
use super::*;
use crate::town_house::{self, HouseMade, STOREY};

impl Kind {
    /// Whether its homes can be made of parts.
    pub fn has_homes(self) -> bool {
        matches!(
            self,
            Kind::Hamlet
                | Kind::Village
                | Kind::Harbour
                | Kind::Town
                | Kind::Quarter
                | Kind::Farmstead
        )
    }
}

/// How far its street door is from the middle of a house's front.
pub(super) fn door(piece: &KitPiece) -> Option<f64> {
    let plan = house::plan(piece, &house::traits(&piece.look));
    let door = plan.parts.iter().find(|p| p.part == "door")?;
    Some(door.at.x as f64)
}

pub(crate) fn yaw(at: &Transform) -> f64 {
    let out = at.rotation * Vec3::Z;
    (out.x as f64).atan2(out.z as f64)
}

/// The middle of the floor of a house on its lot.
fn middle(lot: &Lot) -> DVec3 {
    let mid = turn(lot_yaw(lot), lot.wide * 0.5);
    lot.at.translation + DVec3::new(mid.x, 0.0, mid.y)
}

/// The house of parts on a lot, where one stands.
fn stood(lot: &Lot) -> Option<(KitPiece, Transform)> {
    let made = lot.made.clone()?;
    Some((made, turned(middle(lot), lot_yaw(lot))))
}

/// The ground under a space.
pub(crate) fn under(s: &Space) -> Rect {
    Rect {
        mid: DVec2::new(s.at.x, s.at.z),
        half: DVec2::new(s.half[0], s.half[1]),
        yaw: s.yaw,
    }
}

/// What is no higher is no obstacle: paving, planks laid on the ground, meters.
pub(crate) const FLAT: f32 = 0.2;

/// How far over `up`, the foot of a house, the ground is at its lowest and highest under what of
/// `spaces` stands on it. `None` where that is nothing to stand on.
pub(crate) fn footing(
    spaces: &[Space],
    up: f64,
    mut lie: impl FnMut(&Rect) -> Option<(f64, f64)>,
) -> Option<[f64; 2]> {
    let mut all: Option<[f64; 2]> = None;
    for s in spaces.iter().filter(|s| s.at.y < up + 0.5) {
        let (low, high) = lie(&under(s))?;
        let [a, b] = all.unwrap_or([f64::INFINITY, f64::NEG_INFINITY]);
        all = Some([a.min(low - up), b.max(high - up)]);
    }
    Some(all.unwrap_or_default())
}

/// What a loose piece takes up.
pub(crate) fn space((piece, at): &(KitPiece, Transform)) -> Space {
    let size = piece.size().as_dvec3();
    // (A footing goes down from where it is.)
    let down = if piece.piece == "footing" {
        size.y
    } else {
        0.0
    };
    Space {
        at: at.translation - DVec3::Y * down,
        yaw: yaw(at),
        half: [size.x * 0.5, size.z * 0.5],
        tall: size.y,
    }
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

    /// Puts long galleries on the fronts of some of the houses of parts, where nothing stands in
    /// their way ([`house::galleries`]), and hangs on the bare walls of all of them what their
    /// people hang there: washing, ladders, nets, ivy ([`house::hangings`]). On their roofs
    /// stands what people keep up there ([`house::toppings`]), and along the foot of their walls
    /// a bench, flowers, firewood ([`house::doorsteps`]).
    pub(super) fn dress_fronts(&mut self) {
        let mut homes: Vec<(KitPiece, Transform)> = Vec::new();
        homes.extend(self.plan.lots.iter().filter_map(stood));
        let rows = self.plan.loose.iter().filter(|(p, _)| p.piece == "house");
        homes.extend(rows.cloned());
        // (One walks and stands on what is flat.)
        let loose = self.plan.loose.iter().filter(|(p, _)| p.size().y > FLAT);
        let mut stands: Vec<Space> = loose.map(space).collect();
        // (How high a house is does not matter: only its own things go on its roof.)
        stands.extend(self.plan.lots.iter().map(|lot| Space {
            at: middle(lot),
            yaw: lot_yaw(lot),
            half: (lot.wide * 0.5).to_array(),
            tall: 12.0,
        }));
        for (piece, at) in &homes {
            let salt = self.rng.below(1 << 20);
            let roof = self.look.roofs[0];
            let (all, spaces) =
                town_house::dressed(piece, at, roof, salt, |s| self.has_room(s, at, &stands));
            for (thing, own) in all {
                self.plan.loose.push((thing, town_house::there(at, &own)));
            }
            for s in spaces {
                if s.at.y < at.translation.y + 0.5 {
                    self.plan.taken.push(under(&s));
                }
                stands.push(s);
            }
        }
    }

    /// Whether what takes `spaces` at the house at `at` is in nobody's way: how far over the
    /// foot of the house the ground under what of it stands there is at its lowest and highest.
    fn has_room(&mut self, spaces: &[Space], at: &Transform, stands: &[Space]) -> Option<[f64; 2]> {
        let own = |t: &Space| t.at.distance(at.translation) < 0.05;
        let up = at.translation.y;
        for s in spaces {
            let mut trees = self.plan.trees.iter().map(|t| t.1 + DVec3::Y * 4.0);
            if stands.iter().any(|t| !own(t) && t.meets(s)) || trees.any(|t| s.holds(t, 4.0, 0.9)) {
                return None;
            }
            let foot = under(s);
            if s.at.y < up + 0.5
                && (self.plan.taken.iter().any(|t| t.meets(&foot, -0.1))
                    || self.plan.ways.iter().any(|w| w.meets(&foot, 0.0)))
            {
                return None;
            }
        }
        footing(spaces, up, |foot| self.lie(foot))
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_kit::house::Gallery;
    use std::collections::HashSet;

    fn all() -> Vec<(String, Plan)> {
        let mut out = Vec::new();
        let hill = |p: DVec2| Some(p.x * 0.05 + (p.y * 0.05).sin() * 1.5);
        let bay = |p: DVec2| hill(p).filter(|_| harbour::on_a_bay(p));
        for kind in [
            Kind::Hamlet,
            Kind::Village,
            Kind::Town,
            Kind::Farmstead,
            Kind::Harbour,
        ] {
            for size in 0..3 {
                for roll in 0..5 {
                    let at = DVec2::new(20.0, -12.0);
                    let ground: &mut dyn FnMut(DVec2) -> Option<f64> = match kind {
                        Kind::Harbour => &mut { bay },
                        _ => &mut { hill },
                    };
                    let plan = lay_out(kind, size, at, 0.4, roll, "oak", ground);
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

    /// Some homes have a long gallery on their front, a few a stair outside up to it, and it
    /// goes through nothing: no neighbour, tree, wall, lamp post or road.
    #[test]
    fn some_homes_have_a_gallery_and_nothing_in_its_way() {
        let (mut up, mut climbed, mut homes) = (0, 0, 0);
        for (what, plan) in all() {
            homes += plan.homes();
            let parts = ["long_gallery", "outside_stair"];
            let ours = |p: &KitPiece| {
                parts.contains(&p.piece.as_str())
                    || ["wall_things", "roof_things"].contains(&p.piece.as_str())
            };
            for (piece, at) in &plan.loose {
                if !parts.contains(&piece.piece.as_str()) {
                    continue;
                }
                up += usize::from(piece.piece == parts[0]);
                climbed += usize::from(piece.piece == parts[1]);
                let one = Gallery {
                    floor: 1,
                    pieces: vec![(piece.clone(), Transform::IDENTITY)],
                };
                for s in one.spaces(at.translation, yaw(at)) {
                    // (Its own house is behind it: it begins at the wall.)
                    let into = plan.loose.iter().find(|(p, t)| {
                        let near = t.translation.distance(at.translation) < 6.5;
                        !(ours(p) || matches!(p.piece.as_str(), "house" | "footing") && near)
                            && space(&(p.clone(), *t)).meets(&s)
                    });
                    assert!(into.is_none(), "{what}: {piece:?} in {into:?}");
                    for lot in &plan.lots {
                        let box_ = lot_rect(lot);
                        let near = middle(lot).distance(at.translation) < 6.5;
                        let into = !near && box_.meets(&under(&s), 0.0);
                        assert!(!into, "{what}: in a {}", lot.key);
                    }
                    for (species, t, _) in &plan.trees {
                        assert!(
                            !s.holds(*t + DVec3::Y * 4.0, 4.0, 0.5),
                            "{what}: a {species}"
                        );
                    }
                }
            }
        }
        println!("{up} galleries on {homes} homes, {climbed} with a stair");
        assert!(up * 5 > homes && climbed * 40 > homes);
    }

    /// Along the walls of the homes stand benches, pots, firewood, tubs and flowers, and goods
    /// before the shops: not in a neighbour, a gallery's stair, a tree or each other.
    #[test]
    fn things_stand_at_the_foot_of_the_walls() {
        // (Nothing but the kit's planner puts these at a home.)
        let parts = ["stoop", "door_pots", "shop_goods"];
        let (mut found, mut homes) = (0, 0);
        for (what, plan) in all() {
            homes += plan.homes();
            let ours = |p: &KitPiece| parts.contains(&p.piece.as_str());
            for (i, (piece, at)) in plan.loose.iter().enumerate() {
                if !ours(piece) {
                    continue;
                }
                found += 1;
                let s = space(&(piece.clone(), *at));
                let into = plan.loose.iter().enumerate().find(|(j, (p, t))| {
                    let one = || space(&(p.clone(), *t));
                    let low = ours(p)
                        || matches!(p.piece.as_str(), "house" | "outside_stair" | "rain_barrel");
                    i != *j && low && one().meets(&s)
                });
                assert!(into.is_none(), "{what}: {piece:?} at {at:?} in {into:?}");
                for lot in &plan.lots {
                    assert!(
                        !lot_rect(lot).meets(&under(&s), -0.05),
                        "{what}: in a {}",
                        lot.key
                    );
                }
                for (species, t, _) in &plan.trees {
                    assert!(
                        !s.holds(*t + DVec3::Y * 4.0, 4.0, 0.5),
                        "{what}: a {species}"
                    );
                }
            }
        }
        println!("{found} benches, pots and shops' goods at {homes} homes");
        assert!(found * 4 > homes);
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
