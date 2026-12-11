//! Blueprints: a whole building in one click, laid out from kit pieces the way a builder
//! would, so someone who has never modelled can put down a cottage, an inn, a chapel, a keep
//! or a Vantress shopstack, then change any piece of it (every piece stays a piece).
//!
//! What makes a house read as a house, from the research for this tool (Tiny Glade's walls
//! that grow windows, doors and roofs by themselves, Townscaper's corner rules, the CGA
//! facade split of Müller and Wonka): a door in the middle of the street front, windows in a
//! rhythm, corners closing the walls, a chimney on a side wall, a roof over the whole
//! footprint, and furniture inside so people can live there. The house generator does all of
//! that for any footprint and number of storeys; the other blueprints are built on it.

use std::f64::consts::{FRAC_PI_2, PI};

use engine::prelude::*;
use engine::world::BuildingUse;
use engine_kit::pieces::roofs;
use engine_kit::{Cover, KitPiece, Style};

use crate::kit::{CELL, LEVEL};

/// A blueprint in the palette.
#[derive(Debug, Clone, Copy)]
pub struct Blueprint {
    pub key: &'static str,
    pub label: &'static str,
    pub icon: &'static str,
    /// Cells across, cells deep, storeys (houses take the panel's size instead when sized).
    pub size: [i32; 3],
    pub sized: bool,
    /// The style it is built in unless the palette's is used.
    pub style: Option<Style>,
    /// Stands on the water (Vantress): placed freely, floating at the water line.
    pub floats: bool,
    pub tip: &'static str,
}

#[allow(clippy::too_many_arguments)]
const fn bp(
    key: &'static str,
    label: &'static str,
    icon: &'static str,
    size: [i32; 3],
    sized: bool,
    style: Option<Style>,
    floats: bool,
    tip: &'static str,
) -> Blueprint {
    Blueprint {
        key,
        label,
        icon,
        size,
        sized,
        style,
        floats,
        tip,
    }
}

/// Every blueprint, in palette order.
#[rustfmt::skip]
pub const BLUEPRINTS: &[Blueprint] = &[
    bp("house", "House", "🏠", [3, 2, 2], true, None, false,
        "A house of any size in the palette's style: a door in the middle of the front, windows in a rhythm, corners, stairs, a chimney, a roof over it all, a hearth, a table and beds. Set its size below."),
    bp("cottage", "Cottage", "🛖", [2, 2, 1], false, Some(Style::Timber), false,
        "A one-storey timber cottage under thatch, with a porch over the door."),
    bp("townhouse", "Townhouse", "🏘", [2, 3, 3], false, None, false,
        "A narrow three-storey house for a street, jettied out over the street in timber."),
    bp("inn", "Inn", "🍺", [4, 3, 2], false, Some(Style::Timber), false,
        "An inn: a taproom with a counter, tables, benches and a hearth below, rooms with beds above. Its place id ends in \"inn\" so travellers find it."),
    bp("shop", "Shop", "🏪", [2, 2, 2], false, None, false,
        "A shop with wide shop fronts and awnings on the street, a counter inside and the family upstairs."),
    bp("chapel", "Chapel", "⛪", [2, 4, 2], false, Some(Style::Castle), false,
        "A stone chapel: a tall nave with arched windows, an altar and benches, and a round bell tower with a spire."),
    bp("watchtower", "Watchtower", "🗼", [2, 2, 3], false, Some(Style::Castle), false,
        "A round watchtower with a door, arrow slits, battlements and a watch fire on top."),
    bp("keep", "Keep", "🏰", [3, 3, 3], false, Some(Style::Castle), false,
        "A square stone keep of three storeys with a flat roof behind battlements and four round turrets."),
    bp("gate", "Gatehouse", "⛩", [3, 2, 3], false, Some(Style::Castle), false,
        "A gatehouse: the passage under a round arch, a portcullis, oak doors, two turrets and banners."),
    bp("well", "Village well", "⛲", [1, 1, 1], false, None, false,
        "A stone well under a little roof, with benches where people stop to talk."),
    bp("market", "Market", "⛺", [3, 3, 1], false, None, false,
        "A cobbled market square with stalls, a well and lamp posts (its place id starts with \"market\")."),
    bp("farm", "Farm plot", "🌾", [3, 2, 1], false, Some(Style::Timber), false,
        "Fields with a fence round them, hay bales and a cart."),
    bp("raft_house", "Raft house", "🛶", [2, 2, 3], true, Some(Style::Lacquer), true,
        "Vantress: a raft with a black lacquered house under copper (up to 3 cells wide, 2 deep, 6 storeys). A gallery runs round its first floor with a ladder up to it, an awning and lanterns stand on the deck, a cargo net hangs down the back of a tall one."),
    bp("shopstack", "Shopstack", "🏮", [3, 2, 4], true, Some(Style::Lacquer), true,
        "Vantress: a raft filled by a shopstack: shop fronts below, a gallery street on the first floor (and the third when it is tall enough), awnings, lanterns and a rain cistern on the deck."),
    bp("bridgeback", "Bridgeback", "🏯", [3, 2, 5], true, Some(Style::Lacquer), true,
        "Vantress: a tall tenement. A gallery on every floor, a bamboo scaffold up the front from the deck to the roof, and a roof terrace with a rail, a roof cot and a cistern: every layer of the city on one raft."),
    bp("mast_raft", "Mast raft", "⚑", [3, 3, 0], false, Some(Style::Lacquer), true,
        "Vantress: a raft with a 22 m mast and crow's nest, a pylon room at its foot and goods on the deck. Zip lines and lantern strings start from the nest."),
    bp("garden_raft", "Floating garden", "🌿", [3, 3, 0], false, Some(Style::Lacquer), true,
        "Vantress: a raft of garden beds with a rain cistern, hay and a bench."),
    bp("yard_raft", "Chain yard", "⚒", [3, 3, 0], false, Some(Style::Lacquer), true,
        "Vantress: a working raft with a jib crane, stacked crates and casks, a woodpile and a cart."),
    bp("raft", "Empty raft", "🟫", [3, 3, 0], false, Some(Style::Lacquer), true,
        "Vantress: a bare raft with bollards, to build on like on land."),
];

pub fn find(key: &str) -> Option<&'static Blueprint> {
    BLUEPRINTS.iter().find(|b| b.key == key)
}

/// One piece of a blueprint, in its building's frame.
#[derive(Debug, Clone)]
pub struct Item {
    pub piece: KitPiece,
    pub at: Transform,
}

/// A blueprint laid out: its pieces, the building it makes (name, use) and its footprint
/// (meters, from the frame's origin), which the ghost centers on the cursor.
#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub items: Vec<Item>,
    pub building: Option<(&'static str, BuildingUse)>,
    pub footprint: [f64; 2],
}

impl Plan {
    fn put(&mut self, piece: KitPiece, at: DVec3, yaw: f64) {
        self.items.push(Item {
            piece,
            at: Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw as f32)),
        });
    }

    /// Give every piece the building's colours and one of four layouts by its place.
    pub fn seeded(mut self, base: u32) -> Self {
        for it in &mut self.items {
            it.piece.seed = crate::town::piece_seed(base, &it.at);
        }
        self
    }
}

/// What a house is for: decides the ground floor's fronts and furniture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Use {
    Home,
    Inn,
    Shop,
    Chapel,
    Keep,
}

/// Lay out blueprint `key`: `size` = cells across, deep, storeys (for sized ones).
pub fn plan(key: &str, size: [i32; 3], style: Style, cover: Option<Cover>, hip: bool) -> Plan {
    let Some(bp) = find(key) else {
        return Plan::default();
    };
    let style = bp.style.unwrap_or(style);
    let [w, d, n] = if bp.sized { size } else { bp.size };
    let (w, d, n) = (w.clamp(1, 8), d.clamp(1, 8), n.clamp(0, 6));
    let mut p = Plan::default();
    match key {
        "cottage" => {
            house(
                &mut p,
                w,
                d,
                n,
                style,
                Some(cover.unwrap_or(Cover::Thatch)),
                hip,
                Use::Home,
            );
            porch(&mut p, w, d, style, cover.unwrap_or(Cover::Thatch));
            p.building = Some(("Cottage", BuildingUse::Home));
        }
        "inn" => {
            house(&mut p, w, d, n, style, cover, hip, Use::Inn);
            p.building = Some(("Inn", BuildingUse::Tavern));
        }
        "shop" => {
            house(&mut p, w, d, n, style, cover, hip, Use::Shop);
            p.building = Some(("Shop", BuildingUse::Shop));
        }
        "chapel" => {
            house(
                &mut p,
                w,
                d,
                n,
                style,
                Some(cover.unwrap_or(Cover::Slate)),
                false,
                Use::Chapel,
            );
            // A bell tower at the front corner.
            let mut t = KitPiece::new("tower", Style::Castle)
                .cover(cover.unwrap_or(Cover::Slate))
                .flags(engine_kit::pieces::castle::SPIRE);
            t.size = [4.0, (n as f32 * 3.0 + 5.0).max(9.0), 0.0];
            p.put(t, DVec3::new(-1.2, 0.0, d as f64 * CELL - 0.6), 0.0);
            p.building = Some(("Chapel", BuildingUse::Shrine));
        }
        "keep" => {
            house(&mut p, w, d, n, Style::Castle, cover, false, Use::Keep);
            for (x, z) in [(0, 0), (w, 0), (0, d), (w, d)] {
                let mut t = KitPiece::new("tower", Style::Castle);
                t.size = [3.6, n as f32 * 3.0 + 2.2, 0.0];
                t.flags = 0;
                p.put(t, DVec3::new(x as f64 * CELL, 0.0, z as f64 * CELL), 0.0);
            }
            p.building = Some(("Keep", BuildingUse::Barracks));
        }
        "watchtower" => {
            let mut t = KitPiece::new("tower", Style::Castle);
            t.size = [5.2, 10.5, 0.0];
            p.put(t, DVec3::new(4.0, 0.0, 4.0), 0.0);
            p.put(
                KitPiece::new("brazier", Style::Timber),
                DVec3::new(4.0, 10.62, 4.0),
                0.0,
            );
            p.footprint = [8.0, 8.0];
        }
        "gate" => {
            p.put(
                KitPiece::new("gatehouse", Style::Castle).cover(cover.unwrap_or(Cover::Slate)),
                DVec3::new(6.0, 0.0, 4.0),
                0.0,
            );
            p.footprint = [12.0, 8.0];
        }
        "well" => {
            p.put(
                KitPiece::new("well", style).cover(cover.unwrap_or(Cover::Shingle)),
                DVec3::new(2.0, 0.0, 2.0),
                0.0,
            );
            for (x, z, yaw) in [(2.0, 4.1, PI), (-0.1, 2.0, FRAC_PI_2)] {
                p.put(
                    KitPiece::new("bench", Style::Timber),
                    DVec3::new(x, 0.0, z),
                    yaw,
                );
            }
            p.footprint = [4.0, 4.0];
        }
        "market" => {
            for x in 0..w {
                for z in 0..d {
                    p.put(
                        KitPiece::new("paving", Style::Timber),
                        cell_mid(x, z, 0),
                        0.0,
                    );
                }
            }
            let (mx, mz) = (w as f64 * CELL * 0.5, d as f64 * CELL * 0.5);
            p.put(
                KitPiece::new("well", Style::Stone).cover(Cover::Shingle),
                DVec3::new(mx, 0.0, mz),
                0.0,
            );
            let r = mx.min(mz) - 1.6;
            for (i, (dx, dz)) in [(0.0f64, -1.0f64), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)]
                .into_iter()
                .enumerate()
            {
                let yaw = dx.atan2(dz) + PI;
                let at = DVec3::new(mx + dx * r, 0.0, mz + dz * r);
                p.put(
                    KitPiece::new("stall", Style::Timber).seed(i as u32),
                    at,
                    yaw,
                );
            }
            for (x, z) in [(0.6, 0.6), (w as f64 * CELL - 0.6, d as f64 * CELL - 0.6)] {
                p.put(
                    KitPiece::new("lamp", Style::Timber),
                    DVec3::new(x, 0.0, z),
                    0.0,
                );
            }
            p.building = Some(("Market", BuildingUse::Yard));
        }
        "farm" => {
            for x in 0..w {
                for z in 0..d {
                    p.put(KitPiece::new("plot", Style::Timber), cell_mid(x, z, 0), 0.0);
                }
            }
            let cells: Vec<(i32, i32)> = (0..w).flat_map(|x| (0..d).map(move |z| (x, z))).collect();
            for (i, (at, yaw)) in crate::town::perimeter(&cells).into_iter().enumerate() {
                // A gap for the gate on the front.
                if i == 1 {
                    continue;
                }
                p.put(KitPiece::new("fence", style), at, yaw);
            }
            p.put(
                KitPiece::new("hay", Style::Timber),
                DVec3::new(-1.4, 0.0, 1.5),
                FRAC_PI_2,
            );
            p.put(
                KitPiece::new("cart", Style::Timber),
                DVec3::new(-1.8, 0.0, d as f64 * CELL - 2.0),
                0.3,
            );
            p.building = Some(("Farm", BuildingUse::Farm));
        }
        "raft_house" | "shopstack" | "bridgeback" | "mast_raft" | "garden_raft" | "yard_raft"
        | "raft" => raft_lot(&mut p, key, w, d, n, cover, hip),
        _ => {
            house(&mut p, w, d, n, style, cover, hip, Use::Home);
            p.building = Some(("House", BuildingUse::Home));
        }
    }
    if p.footprint == [0.0, 0.0] {
        p.footprint = [w as f64 * CELL, d as f64 * CELL];
    }
    p
}

/// A Vantress lot: one 12 m raft and what stands on it, built in the city's layers. The
/// frame's origin is the raft's back left corner; a house stands against the back edge,
/// centered, with 4 m of deck before its front.
///
/// The layers, from crates/movement's numbers (a 3 m storey is one jump and a pull, a leap
/// carries 8 m): the deck; a gallery street one floor up with a ladder from the deck (taller
/// shopstacks and bridgebacks have more); the roofs, pitched with a ridge to run along or a
/// railed terrace; and what goes on top of those (masts and lines, placed between lots).
fn raft_lot(p: &mut Plan, key: &str, w: i32, d: i32, n: i32, cover: Option<Cover>, hip: bool) {
    let l = Style::Lacquer;
    let t = Style::Timber;
    let v = DVec3::new;
    p.put(KitPiece::new("raft", l), v(6.0, 0.0, 6.0), 0.0);
    p.footprint = [12.0, 12.0];
    let lanterns = |p: &mut Plan| {
        for (x, z) in [(0.55, 11.45), (11.45, 11.45)] {
            p.put(
                KitPiece::new("lantern", l),
                v(x, 0.0, z),
                if x < 6.0 { 0.0 } else { PI },
            );
        }
    };
    match key {
        "raft" => {
            lanterns(p);
            p.building = Some(("Raft", BuildingUse::Yard));
        }
        "garden_raft" => {
            for (x, z) in [(4.0, 4.0), (8.0, 4.0), (4.0, 8.0), (8.0, 8.0)] {
                p.put(KitPiece::new("plot", t), v(x, 0.0, z), 0.0);
            }
            p.put(KitPiece::new("water_tower", l), v(1.3, 0.0, 1.3), 0.0);
            p.put(KitPiece::new("hay", t), v(10.9, 0.0, 1.2), FRAC_PI_2);
            p.put(KitPiece::new("bench", t), v(6.0, 0.0, 11.2), PI);
            p.put(KitPiece::new("barrel", t), v(10.9, 0.0, 10.9), 0.0);
            lanterns(p);
            p.building = Some(("Floating garden", BuildingUse::Farm));
        }
        "yard_raft" => {
            // The jib swings out over the middle of the raft; the crates and casks under it
            // are stacked as steps.
            p.put(
                KitPiece::new("crane", l).flags(engine_kit::pieces::layers::LOADED),
                v(2.6, 0.0, 2.6),
                -0.6,
            );
            for (x, y, z, yaw) in [
                (9.6, 0.0, 2.0, 0.2),
                (9.6, 0.7, 2.0, -0.3),
                (10.4, 0.0, 2.9, 0.5),
                (8.8, 0.0, 2.2, 0.0),
            ] {
                p.put(KitPiece::new("crate", t), v(x, y, z), yaw);
            }
            for (x, z) in [(9.0, 3.2), (10.5, 3.9), (5.2, 9.9)] {
                p.put(KitPiece::new("barrel", t), v(x, 0.0, z), 0.0);
            }
            p.put(KitPiece::new("woodpile", t), v(2.0, 0.0, 10.6), 0.0);
            p.put(KitPiece::new("cart", t), v(8.6, 0.0, 9.2), 0.4);
            lanterns(p);
            p.building = Some(("Chain yard", BuildingUse::Yard));
        }
        "mast_raft" => {
            p.put(
                KitPiece::new("mast", l).sized([0.0, 22.0, 0.0]),
                v(7.6, 0.0, 7.2),
                0.0,
            );
            let mut hut = Plan::default();
            house(
                &mut hut,
                1,
                1,
                1,
                l,
                Some(cover.unwrap_or(Cover::Copper)),
                hip,
                Use::Home,
            );
            for mut it in hut.items {
                it.at.translation += v(0.8, 0.0, 0.0);
                p.items.push(it);
            }
            for (x, y, z, yaw) in [
                (10.6, 0.0, 1.4, 0.3),
                (10.6, 0.7, 1.4, 0.1),
                (9.7, 0.0, 1.6, -0.2),
            ] {
                p.put(KitPiece::new("crate", t), v(x, y, z), yaw);
            }
            p.put(KitPiece::new("barrel", t), v(1.2, 0.0, 10.6), 0.0);
            lanterns(p);
            p.building = Some(("Mast raft", BuildingUse::Home));
        }
        _ => {
            let (w, d, n) = (w.clamp(1, 3), d.clamp(1, 2), n.max(1));
            let cover = cover.unwrap_or(Cover::Copper);
            let use_ = if key == "shopstack" {
                Use::Shop
            } else {
                Use::Home
            };
            let mut h = Plan::default();
            house(&mut h, w, d, n, l, Some(cover), hip, use_);
            let (fw, fd) = (w as f64 * CELL, d as f64 * CELL);
            let x0 = (12.0 - fw) * 0.5;
            // Room for a gallery down the sides when the house leaves 2 m of deck there.
            let sides = x0 >= 2.0;
            let top = n as f64 * LEVEL;
            let levels: Vec<i32> = match key {
                "bridgeback" => (1..n).collect(),
                "shopstack" => [1, 3].into_iter().filter(|&g| g < n).collect(),
                _ => [1].into_iter().filter(|&g| g < n).collect(),
            };
            let scaffold_bay = (key == "bridgeback" && w > 1).then_some(0);
            for &g in &levels {
                gallery_ring(&mut h, w, d, g, sides && g == 1, scaffold_bay, g == 1);
            }
            if let Some(bay) = scaffold_bay {
                let mut s = KitPiece::new("scaffold", l);
                s.size = [CELL as f32, top as f32, 1.2];
                h.put(s, v((bay as f64 + 0.5) * CELL, 0.0, fd), 0.0);
            } else if levels.first() == Some(&1) {
                // A ladder from the deck to the gallery's open end.
                if sides {
                    h.put(KitPiece::new("ladder", l), v(fw + 0.7, 0.0, 0.42), PI);
                } else {
                    // On the wall half of the gallery: a plank to the next house lands on
                    // the outer half.
                    h.put(
                        KitPiece::new("ladder", l),
                        v(fw - 0.42, 0.0, fd + 0.45),
                        FRAC_PI_2,
                    );
                }
            }
            if n >= 4 {
                // A cargo net down the back, over the seam behind.
                let mut net = KitPiece::new("net", l);
                net.size = [3.0, (top - 0.3) as f32, 0.0];
                h.put(net, v((fw * 0.5 + 2.0).min(fw - 1.7), 0.05, -0.22), PI);
            }
            if key == "bridgeback" {
                terrace(&mut h, w, d, n, cover, scaffold_bay);
            }
            for mut it in h.items {
                it.at.translation += v(x0, 0.0, 0.0);
                p.items.push(it);
            }
            // The deck before the front: an awning clear of the gallery, lanterns, and goods
            // stacked where they make a step up to it.
            let shop = key == "shopstack";
            p.put(
                KitPiece::new("awning", l).seed(if shop { 0 } else { 2 }),
                v(if shop { 3.6 } else { 7.4 }, 0.0, fd + 2.5),
                0.0,
            );
            if shop && w == 3 {
                p.put(
                    KitPiece::new("awning", l).seed(1),
                    v(8.6, 0.0, fd + 2.5),
                    0.0,
                );
            }
            lanterns(p);
            if sides {
                p.put(KitPiece::new("crate", t), v(x0 - 1.0, 0.0, 6.4), 0.3);
                p.put(KitPiece::new("crate", t), v(x0 - 1.05, 0.7, 6.4), -0.2);
                p.put(KitPiece::new("barrel", t), v(x0 - 0.9, 0.0, 5.5), 0.0);
            } else {
                p.put(KitPiece::new("barrel", t), v(0.7, 0.0, fd + 1.9), 0.0);
                p.put(KitPiece::new("crate", t), v(1.5, 0.0, fd + 2.1), 0.4);
            }
            p.building = Some(match key {
                "shopstack" => ("Shopstack", BuildingUse::Shop),
                "bridgeback" => ("Bridgeback", BuildingUse::Home),
                _ => ("Raft house", BuildingUse::Home),
            });
        }
    }
}

/// A gallery on storey `level` of a `w` by `d` house: along the front, and down both sides
/// when `sides`, joined at the front corners by open squares. The front's middle wall on
/// that storey becomes a door onto it. `skip_bay` leaves a front bay to a scaffold; with
/// `ladder_gap` the run stops 0.6 m short at its ladder's end.
fn gallery_ring(
    h: &mut Plan,
    w: i32,
    d: i32,
    level: i32,
    sides: bool,
    skip_bay: Option<i32>,
    ladder_gap: bool,
) {
    let l = Style::Lacquer;
    let v = DVec3::new;
    let (fw, fd) = (w as f64 * CELL, d as f64 * CELL);
    let y = level as f64 * LEVEL;
    let mid = w / 2;
    for it in &mut h.items {
        let t = it.at.translation;
        if matches!(it.piece.piece.as_str(), "balcony" | "window" | "wall")
            && (t.z - fd).abs() < 0.01
            && (t.y - y).abs() < 0.01
            && (t.x / CELL).floor() as i32 == mid
        {
            it.piece.piece = "door".into();
        }
    }
    let piece = || KitPiece::new("gallery", l).level(level);
    for x in 0..w {
        if Some(x) == skip_bay {
            continue;
        }
        let mut g = piece();
        let mut cx = (x as f64 + 0.5) * CELL;
        if ladder_gap && !sides && skip_bay.is_none() && x == w - 1 {
            g.size = [3.4, 0.0, 0.0];
            cx -= 0.3;
        }
        h.put(g, v(cx, y, fd), 0.0);
    }
    if sides {
        for z in 0..d {
            let cz = (z as f64 + 0.5) * CELL;
            let mut g = piece();
            let mut gz = cz;
            if ladder_gap && z == 0 {
                g.size = [3.4, 0.0, 0.0];
                gz += 0.3;
            }
            h.put(g, v(fw, y, gz), FRAC_PI_2);
            h.put(piece(), v(0.0, y, cz), -FRAC_PI_2);
        }
        for (x, sx) in [(0.0, -1.0), (fw, 1.0)] {
            let corner = KitPiece::new("catwalk", l)
                .sized([1.3, 0.0, 1.3])
                .flags(engine_kit::pieces::layers::NO_RAIL)
                .level(level);
            h.put(corner, v(x + sx * 0.75, y, fd + 0.75), 0.0);
        }
    }
}

/// Turn a house's roof into a terrace: planks behind a rail (open where the scaffold comes
/// up), a roof cot in the back corner, a cistern and a bench.
fn terrace(h: &mut Plan, w: i32, d: i32, n: i32, cover: Cover, open_bay: Option<i32>) {
    let l = Style::Lacquer;
    let v = DVec3::new;
    let (fw, fd) = (w as f64 * CELL, d as f64 * CELL);
    let top = n as f64 * LEVEL;
    h.items
        .retain(|it| !(it.piece.piece == "roof" && it.piece.level == n));
    for it in &mut h.items {
        if it.piece.piece == "chimney" {
            it.piece.size[1] = (top + 1.9) as f32;
        }
    }
    let roof = KitPiece::new("roof", l)
        .sized([fw as f32, 0.0, fd as f32])
        .level(n)
        .flags(roofs::FLAT);
    h.put(roof, v(fw * 0.5, top, fd * 0.5), 0.0);
    let deck = top + 0.1;
    let cot = w >= 2 && d >= 2;
    let cells: Vec<(i32, i32)> = (0..w).flat_map(|x| (0..d).map(move |z| (x, z))).collect();
    for (at, yaw) in crate::town::perimeter(&cells) {
        let i = (at.x / CELL).floor() as i32;
        let j = (at.z / CELL).floor() as i32;
        let front = yaw.abs() < 0.1;
        let back = (yaw - PI).abs() < 0.1;
        let by_cot = cot && ((back && i == w - 1) || (!front && !back && yaw > 0.0 && j == 0));
        if (front && Some(i) == open_bay) || by_cot {
            continue;
        }
        h.put(KitPiece::new("half", l).level(n), at + DVec3::Y * deck, yaw);
    }
    if cot {
        let mut hut = Plan::default();
        house(&mut hut, 1, 1, 1, l, Some(cover), false, Use::Home);
        for mut it in hut.items {
            if it.piece.piece == "chimney" {
                continue;
            }
            it.piece.level += n;
            it.at.translation += v((w - 1) as f64 * CELL, deck, 0.0);
            h.items.push(it);
        }
    }
    h.put(KitPiece::new("water_tower", l), v(1.6, deck, 1.7), 0.0);
    h.put(
        KitPiece::new("bench", Style::Timber),
        v(fw * 0.5, deck, fd - 0.7),
        PI,
    );
}

fn cell_mid(x: i32, z: i32, level: i32) -> DVec3 {
    DVec3::new(
        (x as f64 + 0.5) * CELL,
        level as f64 * LEVEL,
        (z as f64 + 0.5) * CELL,
    )
}

/// A porch roof over the middle of the front.
fn porch(p: &mut Plan, w: i32, d: i32, style: Style, cover: Cover) {
    let x = (w / 2) as f64 * CELL + CELL * 0.5;
    p.put(
        KitPiece::new("porch", style).cover(cover),
        DVec3::new(x, 0.0, d as f64 * CELL),
        0.0,
    );
}

/// A house `w` × `d` cells and `n` storeys: floors, walls with a door in the middle of the
/// front (+z), windows in a rhythm, corners, stairs, a chimney on the left side, a roof over
/// the footprint (castle: flat behind battlements) and furniture for its use.
#[allow(clippy::too_many_arguments)]
fn house(
    p: &mut Plan,
    w: i32,
    d: i32,
    n: i32,
    style: Style,
    cover: Option<Cover>,
    hip: bool,
    use_: Use,
) {
    if n <= 0 {
        return;
    }
    let cover = cover.unwrap_or_else(|| style.cover());
    let cells: Vec<(i32, i32)> = (0..w).flat_map(|x| (0..d).map(move |z| (x, z))).collect();
    // A chapel is one tall room: walls on both storeys, one floor.
    let floored = |l: i32| use_ != Use::Chapel || l == 0;
    // Stairs go up in a back corner, alternating sides, the floor above left open.
    let stair = |l: i32| -> Option<(i32, i32)> {
        (l + 1 < n && floored(l + 1) && w * d > 1).then_some(if l % 2 == 0 {
            (w - 1, 0)
        } else {
            (0, 0)
        })
    };
    let front_mid = w / 2;
    for l in 0..n {
        let y = l as f64 * LEVEL;
        if floored(l) {
            for &(x, z) in &cells {
                if l > 0 && stair(l - 1) == Some((x, z)) {
                    continue;
                }
                p.put(
                    KitPiece::new("floor", style).level(l),
                    cell_mid(x, z, l),
                    0.0,
                );
            }
        }
        if let Some((x, z)) = stair(l) {
            p.put(
                KitPiece::new("stairs", style).level(l),
                cell_mid(x, z, l),
                FRAC_PI_2,
            );
        }
        for (at, yaw) in crate::town::perimeter(&cells) {
            let at = at + DVec3::Y * y;
            let i = (at.x / CELL).floor() as i32;
            let j = (at.z / CELL).floor() as i32;
            let key = if yaw.abs() < 0.1 {
                // The street front.
                match (l, use_) {
                    (0, _) if i == front_mid => "door",
                    (0, Use::Shop) => "shop",
                    (0, Use::Inn) => "window",
                    (1, _) if style == Style::Lacquer && i == front_mid => "balcony",
                    _ => "window",
                }
            } else if (yaw - PI).abs() < 0.1 {
                if (i + l) % 2 == 1 || use_ == Use::Chapel {
                    "window"
                } else {
                    "wall"
                }
            } else {
                // Sides: the chimney's wall at the back left stays blind.
                let chimney_wall = yaw < 0.0 && j == 0 && use_ != Use::Chapel && use_ != Use::Keep;
                if chimney_wall || (j + l) % 2 == 1 && d > 1 {
                    "wall"
                } else {
                    "window"
                }
            };
            let key = if use_ == Use::Keep && l == 0 && key == "window" {
                "wall"
            } else {
                key
            };
            p.put(KitPiece::new(key, style).level(l), at, yaw);
        }
        // A post at every corner and between every two bays of a wall.
        for c in corners(&cells) {
            p.put(
                KitPiece::new("corner", style).level(l),
                c + DVec3::Y * y,
                0.0,
            );
        }
    }
    // The roof over everything.
    let top = n as f64 * LEVEL;
    let (fw, fd) = (w as f64 * CELL, d as f64 * CELL);
    if style == Style::Castle && use_ != Use::Chapel {
        let roof = KitPiece::new("roof", style)
            .sized([fw as f32, 0.0, fd as f32])
            .level(n)
            .flags(roofs::FLAT);
        p.put(roof, DVec3::new(fw * 0.5, top, fd * 0.5), 0.0);
        for (at, yaw) in crate::town::perimeter(&cells) {
            p.put(
                KitPiece::new("battlement", Style::Castle).level(n),
                at + DVec3::Y * top,
                yaw,
            );
        }
    } else {
        let (len, span, yaw) = if fw >= fd {
            (fw, fd, 0.0)
        } else {
            (fd, fw, FRAC_PI_2)
        };
        let roof = KitPiece::new("roof", style)
            .cover(cover)
            .sized([len as f32, 0.0, span as f32])
            .level(n)
            .flags(if hip { roofs::HIP } else { 0 });
        p.put(roof, DVec3::new(fw * 0.5, top, fd * 0.5), yaw);
        // A chimney on the left side's back wall, a metre over the ridge.
        if use_ != Use::Chapel {
            let rise = roofs::rise(span as f32, cover) as f64;
            let h = top + rise + 1.0;
            let mut c = KitPiece::new("chimney", style);
            c.size = [0.0, h as f32, 0.0];
            p.put(c, DVec3::new(0.0, 0.0, CELL * 0.5), -FRAC_PI_2);
        }
    }
    furnish(p, w, d, n, use_);
}

/// Where the posts of a set of cells stand: every point of the outline where a wall bay ends,
/// so the outline's corners and the joints between two bays of a straight wall.
fn corners(cells: &[(i32, i32)]) -> Vec<DVec3> {
    let mut out: Vec<DVec3> = Vec::new();
    for (at, yaw) in crate::town::perimeter(cells) {
        let along = DVec3::new(yaw.cos(), 0.0, -yaw.sin()) * (CELL * 0.5);
        for e in [at - along, at + along] {
            if !out.iter().any(|o| (*o - e).length() < 0.01) {
                out.push(e);
            }
        }
    }
    out
}

/// Furniture for a house's use.
fn furnish(p: &mut Plan, w: i32, d: i32, n: i32, use_: Use) {
    let (fw, fd) = (w as f64 * CELL, d as f64 * CELL);
    let fx = |k: &str| KitPiece::new(k, Style::Timber);
    match use_ {
        Use::Chapel => {
            p.put(fx("altar"), DVec3::new(fw * 0.5, 0.12, 1.2), 0.0);
            let rows = ((fd - 4.0) / 1.4).floor() as i32;
            for r in 0..rows {
                let z = 3.2 + r as f64 * 1.4;
                for s in [-1.0, 1.0] {
                    p.put(fx("bench"), DVec3::new(fw * 0.5 + s * 1.4, 0.12, z), PI);
                }
            }
            return;
        }
        Use::Keep => {
            p.put(fx("hearth"), DVec3::new(fw * 0.5, 0.12, 0.8), 0.0);
            p.put(fx("table"), DVec3::new(fw * 0.5, 0.12, fd * 0.5), 0.0);
            for s in [-1.0, 1.0] {
                p.put(
                    fx("bench"),
                    DVec3::new(fw * 0.5, 0.12, fd * 0.5 + s * 0.8),
                    if s < 0.0 { 0.0 } else { PI },
                );
            }
            for i in 0..3 {
                p.put(
                    fx("bed"),
                    DVec3::new(1.4 + i as f64 * 1.4, 3.12, fd - 1.6),
                    0.0,
                );
            }
            return;
        }
        _ => {}
    }
    // The hearth on the chimney wall (left, at the back), a table with chairs in the middle.
    p.put(fx("hearth"), DVec3::new(0.75, 0.12, CELL * 0.5), FRAC_PI_2);
    let (tx, tz) = (fw * 0.5 - 0.3, fd * 0.5 + 0.2);
    match use_ {
        Use::Inn => {
            p.put(
                fx("counter"),
                DVec3::new(fw - 2.2, 0.12, fd * 0.5 - 0.4),
                FRAC_PI_2,
            );
            p.put(
                fx("barrel"),
                DVec3::new(fw - 0.7, 0.12, fd * 0.5 - 1.2),
                0.0,
            );
            p.put(
                fx("barrel"),
                DVec3::new(fw - 0.7, 0.12, fd * 0.5 - 0.5),
                0.0,
            );
            let tables = (w - 1).max(1);
            for t in 0..tables {
                let x = 2.6 + t as f64 * 3.4;
                p.put(fx("table"), DVec3::new(x, 0.12, fd - 2.4), 0.0);
                for s in [-1.0, 1.0] {
                    p.put(
                        fx("bench"),
                        DVec3::new(x, 0.12, fd - 2.4 + s * 0.75),
                        if s < 0.0 { 0.0 } else { PI },
                    );
                }
            }
        }
        Use::Shop => {
            p.put(fx("counter"), DVec3::new(fw * 0.5, 0.12, fd - 2.0), 0.0);
            p.put(fx("crate"), DVec3::new(fw - 0.8, 0.12, 0.8), 0.3);
            p.put(fx("barrel"), DVec3::new(fw - 1.5, 0.12, 0.7), 0.0);
            p.put(fx("table"), DVec3::new(tx, 0.12, 1.6), 0.0);
        }
        _ => {
            p.put(fx("table"), DVec3::new(tx, 0.12, tz), 0.0);
            p.put(fx("chair"), DVec3::new(tx, 0.12, tz - 0.8), 0.0);
            p.put(fx("chair"), DVec3::new(tx, 0.12, tz + 0.8), PI);
            p.put(fx("barrel"), DVec3::new(fw - 0.6, 0.12, fd - 0.7), 0.0);
        }
    }
    // Beds on the top storey (or beside the hearth in a one-storey house).
    let l = n - 1;
    let y = l as f64 * LEVEL + 0.12;
    let beds = if use_ == Use::Inn { (w * 2).min(6) } else { 2 };
    for i in 0..beds {
        let x = 1.0 + i as f64 * 1.5;
        if x > fw - 1.0 || (l == 0 && x < 2.2) {
            continue;
        }
        p.put(fx("bed"), DVec3::new(x, y, fd - 1.4), 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_house_has_a_door_walls_corners_a_roof_and_a_hearth() {
        let p = plan("house", [3, 2, 2], Style::Timber, None, false);
        let count = |k: &str| p.items.iter().filter(|i| i.piece.piece == k).count();
        assert_eq!(count("door"), 1);
        // 2 storeys of a 3x2 outline: 10 edges each.
        let walls: usize = ["wall", "window", "door", "balcony", "shop"]
            .iter()
            .map(|k| count(k))
            .sum();
        assert_eq!(walls, 20);
        // A post at each of the outline's 10 bay ends, on both storeys.
        assert_eq!(count("corner"), 20);
        assert_eq!(count("roof"), 1);
        assert_eq!(count("hearth"), 1);
        assert_eq!(count("stairs"), 1);
        // Six floors below, five above the stairwell.
        assert_eq!(count("floor"), 11);
        assert!(count("bed") >= 1);
    }

    #[test]
    fn every_blueprint_lays_out_and_builds() {
        for b in BLUEPRINTS {
            let p = plan(b.key, b.size, Style::Stone, None, false);
            assert!(!p.items.is_empty(), "{}", b.key);
            assert!(p.footprint[0] > 0.0 && p.footprint[1] > 0.0, "{}", b.key);
            for it in &p.items {
                assert!(
                    engine_kit::catalog::find(&it.piece.piece).is_some(),
                    "{}: no piece {}",
                    b.key,
                    it.piece.piece
                );
            }
        }
    }

    #[test]
    fn a_castle_keep_gets_a_flat_roof_behind_battlements() {
        let p = plan("keep", [3, 3, 3], Style::Timber, None, false);
        assert!(
            p.items
                .iter()
                .any(|i| i.piece.piece == "roof" && i.piece.flags & roofs::FLAT != 0)
        );
        assert_eq!(
            p.items
                .iter()
                .filter(|i| i.piece.piece == "battlement")
                .count(),
            12
        );
        assert_eq!(
            p.items.iter().filter(|i| i.piece.piece == "tower").count(),
            4
        );
    }
}
