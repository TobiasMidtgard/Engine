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
    bp("cottage", "Cottage", "🏡", [2, 2, 1], false, Some(Style::Timber), false,
        "A one-storey timber cottage under thatch, with a porch over the door."),
    bp("townhouse", "Townhouse", "🏢", [2, 3, 3], false, None, false,
        "A narrow three-storey house for a street, jettied out over the street in timber."),
    bp("inn", "Inn", "🍺", [4, 3, 2], false, Some(Style::Timber), false,
        "An inn: a taproom with a counter, tables, benches and a hearth below, rooms with beds above. Its place id ends in \"inn\" so travellers find it."),
    bp("shop", "Shop", "🏪", [2, 2, 2], false, None, false,
        "A shop with wide shop fronts and awnings on the street, a counter inside and the family upstairs."),
    bp("chapel", "Chapel", "⛪", [2, 4, 2], false, Some(Style::Castle), false,
        "A stone chapel: a tall nave with arched windows, an altar and benches, and a round bell tower with a spire."),
    bp("church", "Abbey church", "⛪", [3, 6, 3], false, Some(Style::Castle), false,
        "The great church of an abbey: a nave as high as three storeys with an altar at its end, and a tower with a spire either side of its door."),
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
    bp("barn", "Barn", "🐎", [2, 3, 2], true, Some(Style::Timber), false,
        "A barn: boarded walls as high as its storeys say round one open space, a wide way in at the front, hay, sacks and a cart inside. Stables are one with more bays."),
    bp("windmill", "Windmill", "🌾", [2, 2, 3], false, None, false,
        "A windmill whose sails turn with the wind: boarded on a stone foot in timber, stone all the way up otherwise. A ladder leads up to its stage, sacks and a cart stand at its foot."),
    bp("watermill", "Watermill", "🌊", [3, 2, 2], false, None, false,
        "A mill on its race: a big wheel turns in the water along its side. Draw a stream up to the arches the water comes from and goes to."),
    bp("smithy", "Smithy", "⚒", [2, 2, 1], false, None, false,
        "An open workshop: a forge under its hood, an anvil, a bench, a rack of arms and a pile of wood."),
    bp("lighthouse", "Lighthouse", "🗼", [2, 2, 5], false, Some(Style::Stone), false,
        "A white tower with red bands on the shore, its lamp turning in a room of glass over the gallery, a ladder up its back."),
    bp("raft_house", "Raft house", "🚣", [2, 2, 3], true, Some(Style::Lacquer), true,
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
    bp("cistern_raft", "Cistern court", "💦", [3, 3, 0], false, Some(Style::Lacquer), true,
        "Vantress: a Rainworks court of three rain cisterns on stilts, a short jump from tank to tank, with a bench under them."),
    bp("tank_raft", "Rain tank raft", "💧", [3, 3, 0], false, Some(Style::Lacquer), true,
        "Vantress: three Rainworks tanks on a raft with a pump shed between them."),
    bp("pagoda_raft", "Pagoda", "🏯", [3, 3, 0], false, Some(Style::Lacquer), true,
        "Vantress: a three-tier lacquer pagoda under red tiles, a skirt roof round every tier."),
    bp("prison_raft", "Dockside block", "⛓", [3, 3, 0], false, Some(Style::Lacquer), true,
        "Vantress: a stone keep with corner towers on a raft, the way the Dockside Prison is built."),
    bp("raft", "Empty raft", "⬜", [3, 3, 0], false, Some(Style::Lacquer), true,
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
    /// A varied Vantress raft's layout, for what is placed between rafts.
    pub raft: Option<Raft>,
}

/// What a varied raft lot's layout leaves for whatever is placed between rafts (bridges,
/// planks, lines) to read: where the house stands, its galleries and the deck that is taken.
/// All in the lot's frame (x across, z from the back edge to the front).
#[derive(Debug, Clone, Default)]
pub struct Raft {
    /// The house's tallest part: x from and to, and its storeys.
    pub top: (f64, f64, i32),
    /// Storeys with a gallery along the front: (storey, x from, x to).
    pub galleries: Vec<(i32, f64, f64)>,
    /// Deck rectangles that are taken: (x min, x max, z min, z max).
    pub taken: Vec<[f64; 4]>,
}

/// A small generator for a blueprint's variant: the same variant always lays out the same.
pub(crate) struct Rng(u32);

impl Rng {
    pub(crate) fn new(variant: u32) -> Self {
        let mut r = Rng(variant.wrapping_mul(0x9E37_79B1) ^ 0x5bd1_e995 | 1);
        for _ in 0..4 {
            r.next();
        }
        r
    }

    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }

    /// A whole number under `n`.
    pub(crate) fn below(&mut self, n: u32) -> u32 {
        (self.next() >> 8) % n.max(1)
    }

    /// True `pct` times in a hundred.
    pub(crate) fn chance(&mut self, pct: u32) -> bool {
        self.below(100) < pct
    }

    /// A number from `a` to `b`.
    pub(crate) fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.below(10_000) as f64 / 10_000.0
    }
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
    /// One open space with a wide way in and no hearth.
    Barn,
    /// One room open to the street, with a forge.
    Smithy,
}

/// Lay out blueprint `key`: `size` = cells across, deep, storeys (for sized ones).
pub fn plan(key: &str, size: [i32; 3], style: Style, cover: Option<Cover>, hip: bool) -> Plan {
    plan_varied(key, size, style, cover, hip, 0)
}

/// Lay out blueprint `key` in its `variant`: 0 is the plain layout, every other number a
/// different one of the same kind (Vantress's raft house, shopstack and bridgeback so far,
/// which then also take the `style` given instead of their own lacquer).
pub fn plan_varied(
    key: &str,
    size: [i32; 3],
    style: Style,
    cover: Option<Cover>,
    hip: bool,
    variant: u32,
) -> Plan {
    let Some(bp) = find(key) else {
        return Plan::default();
    };
    let own = bp.style.unwrap_or(style);
    let style = if variant != 0 && matches!(key, "raft_house" | "shopstack" | "bridgeback") {
        style
    } else {
        own
    };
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
        "barn" => {
            let cover = Some(cover.unwrap_or(Cover::Shingle));
            house(&mut p, w, d, n, style, cover, hip, Use::Barn);
            p.building = Some(("Barn", BuildingUse::Store));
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
        "church" => {
            let cover = cover.unwrap_or(Cover::Slate);
            house(&mut p, w, d, n, style, Some(cover), false, Use::Chapel);
            // A tower with a spire either side of the door.
            for x in [-0.9, w as f64 * CELL + 0.9] {
                let mut t = KitPiece::new("tower", Style::Castle)
                    .cover(cover)
                    .flags(engine_kit::pieces::castle::SPIRE);
                t.size = [4.6, n as f32 * 3.0 + 7.5, 0.0];
                p.put(t, DVec3::new(x, 0.0, d as f64 * CELL - 0.9), 0.0);
            }
            p.building = Some(("Abbey church", BuildingUse::Shrine));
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
        "windmill" => {
            let (cx, cz) = (4.0, 4.0);
            let own = if style == Style::Lacquer { style } else { own };
            let tower = KitPiece::new("windmill", own).cover(cover.unwrap_or(Cover::Shingle));
            let hub = engine_kit::pieces::mill::hub(&tower).as_dvec3();
            p.put(tower.clone(), DVec3::new(cx, 0.0, cz), 0.0);
            p.put(
                KitPiece::new("mill_sails", own),
                DVec3::new(cx, 0.0, cz) + hub,
                0.0,
            );
            if let Some((at, yaw, h)) = engine_kit::pieces::mill::stage_ladder(&tower) {
                p.put(
                    KitPiece::new("ladder", Style::Timber).sized([0.5, h, 0.0]),
                    DVec3::new(cx, 0.0, cz) + at.as_dvec3(),
                    yaw as f64,
                );
            }
            let r = tower.size().x as f64 * 0.5;
            for (key, x, z, yaw) in [
                ("cart", cx + r + 1.6, cz + 1.9, 1.2),
                ("barrel", cx + r + 0.5, cz + 1.75, 0.0),
                ("crate", cx + r + 0.55, cz - 1.75, 0.35),
                ("crate", cx + r + 1.4, cz - 1.5, 0.1),
                ("hay", cx - r - 0.9, cz - 2.0, 0.6),
            ] {
                p.put(
                    KitPiece::new(key, Style::Timber),
                    DVec3::new(x, 0.0, z),
                    yaw,
                );
            }
            p.building = Some(("Windmill", BuildingUse::Workshop));
            p.footprint = [8.0, 8.0];
        }
        "watermill" => {
            let own = if style == Style::Castle {
                Style::Stone
            } else {
                style
            };
            house(
                &mut p,
                w,
                d,
                n,
                own,
                Some(cover.unwrap_or(Cover::Shingle)),
                hip,
                Use::Home,
            );
            // The race along the right side, the wheel in the middle of it, its axle in the
            // wall (which has no window there).
            let side = w as f64 * CELL;
            for it in &mut p.items {
                if it.piece.piece == "window" && (it.at.translation.x - side).abs() < 0.3 {
                    it.piece.piece = "wall".into();
                }
            }
            let wheel = KitPiece::new("water_wheel", Style::Timber);
            let race = KitPiece::new("mill_race", Style::Stone);
            let x =
                w as f64 * CELL + own.thickness() as f64 * 0.5 + race.size().x as f64 * 0.5 + 0.42;
            let z = d as f64 * CELL * 0.5;
            let up = engine_kit::pieces::mill::axle(&wheel) as f64;
            p.put(wheel, DVec3::new(x, up, z), FRAC_PI_2);
            p.put(race, DVec3::new(x, 0.0, z), 0.0);
            p.building = Some(("Watermill", BuildingUse::Workshop));
            p.footprint = [w as f64 * CELL + 3.4, d as f64 * CELL];
        }
        "smithy" => {
            house(&mut p, w, d, n, style, cover, hip, Use::Smithy);
            p.building = Some(("Smithy", BuildingUse::Workshop));
        }
        "lighthouse" => {
            let tower = KitPiece::new("lighthouse", Style::Stone);
            let lamp = engine_kit::pieces::mill::lamp_room(&tower).as_dvec3();
            let at = DVec3::new(4.0, 0.0, 4.0);
            let (foot, yaw, h) = engine_kit::pieces::mill::gallery_ladder(&tower);
            p.put(
                KitPiece::new("ladder", Style::Timber).sized([0.5, h, 0.0]),
                at + foot.as_dvec3(),
                yaw as f64,
            );
            p.put(tower, at, 0.0);
            p.put(KitPiece::new("beacon", Style::Stone), at + lamp, 0.0);
            p.building = Some(("Lighthouse", BuildingUse::Other("lighthouse".into())));
            p.footprint = [8.0, 8.0];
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
        | "cistern_raft" | "tank_raft" | "pagoda_raft" | "prison_raft" | "raft" => {
            if variant != 0 && matches!(key, "raft_house" | "shopstack" | "bridgeback") {
                p.put(
                    KitPiece::new("raft", Style::Lacquer),
                    DVec3::new(6.0, 0.0, 6.0),
                    0.0,
                );
                p.footprint = [12.0, 12.0];
                raft_varied(
                    &mut p,
                    key,
                    n,
                    style,
                    cover.unwrap_or(Cover::Copper),
                    variant,
                );
            } else {
                raft_lot(&mut p, key, w, d, n, cover, hip);
            }
        }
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
        "tank_raft" => {
            for (x, z, wide, high, yaw) in [
                (3.3, 3.4, 4.6, 8.6, 0.4),
                (8.7, 3.5, 4.4, 7.2, 2.3),
                (3.5, 8.7, 3.8, 6.2, 1.1),
            ] {
                let tank = KitPiece::new("tank", l).sized([wide, high, wide]);
                p.put(tank, v(x, 0.0, z), yaw);
            }
            // The pump shed in the last corner.
            let mut shed = Plan::default();
            house(
                &mut shed,
                1,
                1,
                1,
                t,
                Some(Cover::Shingle),
                false,
                Use::Home,
            );
            for mut it in shed.items {
                it.at.translation += v(7.5, 0.0, 7.5);
                p.items.push(it);
            }
            lanterns(p);
            p.building = Some(("Rain tanks", BuildingUse::Yard));
        }
        "pagoda_raft" => {
            // Three tiers, each narrower all round than the one under it, its walls rising
            // through that one's skirt roof: (cells across, storeys, storeys up, inset).
            for (cells, storeys, lift, inset) in [(3, 1, 0, 0.0), (2, 2, 1, 2.0), (1, 2, 3, 4.0)] {
                let mut tier = Plan::default();
                let use_ = if lift == 0 { Use::Inn } else { Use::Home };
                house(
                    &mut tier,
                    cells,
                    cells,
                    storeys,
                    l,
                    Some(Cover::Clay),
                    true,
                    use_,
                );
                for mut it in tier.items {
                    if it.piece.piece == "chimney" {
                        continue;
                    }
                    it.piece.level += lift;
                    it.at.translation += v(inset, lift as f64 * LEVEL, inset);
                    p.items.push(it);
                }
            }
            p.building = Some(("Pagoda", BuildingUse::Tavern));
        }
        "prison_raft" => {
            let mut keep = plan("keep", [3, 3, 3], Style::Castle, None, false);
            p.items.append(&mut keep.items);
            p.building = Some(("Dockside block", BuildingUse::Barracks));
        }
        "cistern_raft" => {
            // Tank tops 4.1 m up and 1.6 m apart: a perch each, a short jump between them.
            for (x, z) in [(4.2, 4.0), (7.8, 4.0), (6.0, 7.4)] {
                p.put(KitPiece::new("water_tower", l), v(x, 0.0, z), 0.0);
            }
            p.put(KitPiece::new("bench", t), v(6.0, 0.0, 10.0), PI);
            lanterns(p);
            p.building = Some(("Cistern court", BuildingUse::Yard));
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

/// Shuffle a house's upper bays a little: a blind bay here, a window or a balcony there.
fn vary_bays(h: &mut Plan, r: &mut Rng) {
    for it in &mut h.items {
        let t = it.at.translation;
        // The ground floor keeps its fronts, the chimney's wall stays blind.
        if it.piece.level == 0 || (t.x.abs() < 0.01 && (t.z - CELL * 0.5).abs() < 0.01) {
            continue;
        }
        let new = match it.piece.piece.as_str() {
            "window" if r.chance(14) => "wall",
            "window" if r.chance(10) => "balcony",
            "wall" if r.chance(30) => "window",
            _ => continue,
        };
        it.piece.piece = new.into();
    }
}

/// A raft house, shopstack or bridgeback that comes out different for every `variant`: how
/// wide the house is and where it stands across the raft, an upper part stepped back under
/// a lean-to roof or a railed terrace, a lower annex beside it, which bays are windows,
/// balconies or blind, and what stands on the deck. The front wall stays 8 m from the back
/// edge with a gallery along it on the first floor, so neighbours still join.
fn raft_varied(p: &mut Plan, key: &str, n: i32, style: Style, cover: Cover, variant: u32) {
    let v = DVec3::new;
    let (l, t) = (Style::Lacquer, Style::Timber);
    let mut r = Rng::new(variant);
    let (shop, back) = (key == "shopstack", key == "bridgeback");
    let n = n.clamp(if back { 3 } else { 1 }, 6);
    let w: i32 = if back {
        3
    } else if shop {
        if r.chance(35) { 2 } else { 3 }
    } else if r.chance(20) {
        1
    } else {
        2
    };
    let d = 2;
    let (fw, fd) = (w as f64 * CELL, d as f64 * CELL);
    // Where the house stands across the raft: in the middle with a gallery down both sides,
    // or against an edge with room for an annex.
    let slot = r.below(3) as usize;
    let x0 = match w {
        3 => 0.0,
        2 => [0.0, 2.0, 4.0][slot],
        _ => [0.0, 4.0, 8.0][slot],
    };
    let sides = w == 2 && x0 == 2.0;
    // The top storeys on fewer bays: (the base's storeys, the top's first bay, its bays).
    let step = (n >= 3 && w >= 2 && r.chance(55)).then(|| {
        let k = 2 + r.below((n - 2) as u32) as i32;
        let c0 = if back { 0 } else { r.below(2) as i32 };
        (k, c0, w - 1)
    });
    let base_n = step.map_or(n, |s| s.0);
    let use_ = if shop { Use::Shop } else { Use::Home };
    let scaffold_bay = back.then_some(0);
    let mut raft = Raft {
        top: (x0, x0 + fw, n),
        ..Raft::default()
    };
    let mut h = Plan::default();
    house(&mut h, w, d, base_n, style, Some(cover), r.chance(30), use_);
    vary_bays(&mut h, &mut r);
    let wanted: Vec<i32> = if back {
        (1..n).collect()
    } else if shop {
        vec![1, 3]
    } else {
        vec![1]
    };
    for &g in wanted.iter().filter(|&&g| g < base_n) {
        gallery_ring(&mut h, w, d, g, sides && g == 1, scaffold_bay, g == 1);
        let (a, b) = if sides && g == 1 {
            (-1.4, fw + 1.4)
        } else if g == 1 && !back {
            (0.0, fw - 0.6)
        } else {
            (0.0, fw)
        };
        raft.galleries.push((g, x0 + a, x0 + b));
    }
    if let Some(bay) = scaffold_bay {
        let mut s = KitPiece::new("scaffold", l);
        s.size = [CELL as f32, (n as f64 * LEVEL) as f32, 1.2];
        h.put(s, v((bay as f64 + 0.5) * CELL, 0.0, fd), 0.0);
        raft.taken.push([x0, x0 + 4.0, fd, fd + 1.6]);
    } else if base_n > 1 {
        // A ladder from the deck to the gallery's open end.
        if sides {
            h.put(KitPiece::new("ladder", l), v(fw + 0.7, 0.0, 0.42), PI);
            raft.taken.push([x0 + fw + 0.3, x0 + fw + 1.1, -0.2, 1.0]);
        } else {
            h.put(
                KitPiece::new("ladder", l),
                v(fw - 0.42, 0.0, fd + 0.45),
                FRAC_PI_2,
            );
            raft.taken.push([x0 + fw - 0.9, x0 + fw, fd, fd + 0.9]);
        }
    }
    if n >= 4 {
        // A cargo net down the back, over the seam behind.
        let mut net = KitPiece::new("net", l);
        net.size = [3.0, (base_n as f64 * LEVEL - 0.3) as f32, 0.0];
        h.put(net, v((fw * 0.5 + 2.0).min(fw - 1.7), 0.05, -0.22), PI);
    }
    match step {
        None if back => terrace(&mut h, w, d, n, cover, scaffold_bay),
        None => {}
        Some((k, c0, cw)) => {
            h.items
                .retain(|it| !matches!(it.piece.piece.as_str(), "roof" | "chimney"));
            let mut top = Plan::default();
            house(
                &mut top,
                cw,
                d,
                n - k,
                style,
                Some(cover),
                r.chance(35),
                Use::Home,
            );
            vary_bays(&mut top, &mut r);
            for it in &mut top.items {
                if it.piece.piece == "door" && it.at.translation.y < 0.01 {
                    it.piece.piece = "window".into();
                }
            }
            for &g in wanted.iter().filter(|&&g| g > k && g < n) {
                gallery_ring(&mut top, cw, d, g - k, false, scaffold_bay, false);
                let a = x0 + c0 as f64 * CELL;
                raft.galleries.push((g, a, a + cw as f64 * CELL));
            }
            if back {
                terrace(&mut top, cw, d, n - k, cover, scaffold_bay);
            }
            let lift = k as f64 * LEVEL;
            for mut it in top.items {
                it.piece.level += k;
                it.at.translation += v(c0 as f64 * CELL, lift, 0.0);
                if it.piece.piece == "chimney" && c0 == 0 {
                    // On the shared side wall: the stack runs up from the deck.
                    it.at.translation.y -= lift;
                    it.piece.size[1] += lift as f32;
                }
                h.items.push(it);
            }
            raft.top = (x0 + c0 as f64 * CELL, x0 + (c0 + cw) as f64 * CELL, n);
            // What the base shows beside the top: a lean-to roof or a railed terrace.
            for (s0, sw) in [(0, c0), (c0 + cw, w - c0 - cw)] {
                if sw <= 0 {
                    continue;
                }
                let span = sw as f64 * CELL;
                let cx = s0 as f64 * CELL + span * 0.5;
                let left = s0 == 0;
                if style == Style::Lacquer && r.chance(40) {
                    let roof = KitPiece::new("roof", style)
                        .sized([span as f32, 0.0, fd as f32])
                        .level(k)
                        .flags(roofs::FLAT);
                    h.put(roof, v(cx, lift, fd * 0.5), 0.0);
                    let cells: Vec<(i32, i32)> = (s0..s0 + sw)
                        .flat_map(|x| (0..d).map(move |z| (x, z)))
                        .collect();
                    let wall_x = if left { span } else { s0 as f64 * CELL };
                    for (at, yaw) in crate::town::perimeter(&cells) {
                        if (at.x - wall_x).abs() > 0.01 {
                            h.put(
                                KitPiece::new("half", style).level(k),
                                at + DVec3::Y * (lift + 0.1),
                                yaw,
                            );
                        }
                    }
                    h.put(KitPiece::new("bench", t), v(cx, lift + 0.1, 0.9), 0.0);
                    if r.chance(50) {
                        h.put(
                            KitPiece::new("barrel", t),
                            v(cx + 0.9, lift + 0.1, fd - 1.0),
                            0.0,
                        );
                    }
                } else {
                    let roof = KitPiece::new("roof", style)
                        .cover(cover)
                        .sized([fd as f32, 1.5, span as f32])
                        .level(k)
                        .flags(roofs::LEAN);
                    let yaw = if left { -FRAC_PI_2 } else { FRAC_PI_2 };
                    h.put(roof, v(cx, lift, fd * 0.5), yaw);
                }
            }
        }
    }
    for mut it in h.items {
        it.at.translation += v(x0, 0.0, 0.0);
        p.items.push(it);
    }
    raft.taken.push([x0, x0 + fw, -1.0, fd]);
    // A lower annex in a gap beside the house: a workshop, a store, somebody's two rooms.
    let gaps = [(0.0, x0, true), (x0 + fw, 12.0, false)];
    for (g0, g1, left) in gaps {
        if sides || g1 - g0 < 4.0 || !r.chance(75) {
            continue;
        }
        let aw = if g1 - g0 >= 8.0 && r.chance(40) { 2 } else { 1 };
        let ad = 1 + r.below(2) as i32;
        let an = (1 + r.below(2) as i32).min((n - 1).max(1));
        let astyle = if r.chance(35) { t } else { style };
        let acover = [cover, Cover::Shingle, Cover::Slate, Cover::Thatch][r.below(4) as usize];
        let ax = if left { g1 - aw as f64 * CELL } else { g0 };
        let az = if ad == 1 && r.chance(50) { CELL } else { 0.0 };
        let mut a = Plan::default();
        house(&mut a, aw, ad, an, astyle, Some(acover), false, Use::Home);
        vary_bays(&mut a, &mut r);
        for mut it in a.items {
            it.at.translation += v(ax, 0.0, az);
            p.items.push(it);
        }
        raft.taken
            .push([ax, ax + aw as f64 * CELL, az - 0.3, az + ad as f64 * CELL]);
    }
    // The deck: awnings before the front, lanterns at the corners, goods wherever there is
    // room.
    let awnings = if shop {
        1 + r.chance(60) as u32
    } else {
        r.chance(if back { 45 } else { 55 }) as u32
    };
    let mut slots = [2.4, 6.0, 9.6];
    slots.swap(0, r.below(3) as usize);
    slots.swap(1, 1 + r.below(2) as usize);
    let mut placed = 0;
    for x in slots {
        let rect = [x - 1.7, x + 1.7, fd + 1.3, 12.0];
        if placed < awnings && clear(&raft.taken, rect) {
            let yaw = r.range(-0.07, 0.07);
            p.put(
                KitPiece::new("awning", l).seed(r.below(4)),
                v(x, 0.0, fd + 2.5),
                yaw,
            );
            raft.taken.push(rect);
            placed += 1;
        }
    }
    for (x, yaw) in [(0.55, 0.0), (11.45, PI)] {
        if r.chance(65) {
            let x: f64 = x + r.range(-0.25, 0.25);
            let rect = [x - 0.35, x + 0.35, 11.1, 11.8];
            if clear(&raft.taken, rect) {
                p.put(KitPiece::new("lantern", l), v(x, 0.0, 11.45), yaw);
                raft.taken.push(rect);
            }
        }
    }
    let mut cart = false;
    for _ in 0..2 + r.below(4) {
        let kind = r.below(8);
        let reach = match kind {
            2 => 1.2,
            5 => 1.6,
            6 => 1.5,
            7 => 0.5,
            _ => 0.95,
        };
        if (kind == 5 && cart) || (kind == 6 && !shop) {
            continue;
        }
        let spot = (0..10).find_map(|_| {
            let (x, z) = (r.range(0.9, 11.1), r.range(0.9, 11.1));
            let rect = [x - reach, x + reach, z - reach, z + reach];
            clear(&raft.taken, rect).then_some((x, z, rect))
        });
        let Some((x, z, rect)) = spot else {
            continue;
        };
        raft.taken.push(rect);
        let yaw = r.range(-PI, PI);
        let at = v(x, 0.0, z);
        match kind {
            0 => {
                p.put(KitPiece::new("crate", t), at, yaw);
                p.put(
                    KitPiece::new("crate", t),
                    at + v(0.04, 0.7, -0.03),
                    yaw + 0.4,
                );
                if r.chance(60) {
                    p.put(KitPiece::new("crate", t), at + v(0.2, 0.0, 0.8), yaw - 0.3);
                }
            }
            1 => {
                for k in 0..1 + r.below(3) {
                    let a = k as f64 * 2.2 + yaw;
                    let off = v(a.cos() * 0.42, 0.0, a.sin() * 0.42);
                    p.put(KitPiece::new("barrel", t), at + off, 0.0);
                }
            }
            2 => p.put(KitPiece::new("woodpile", t), at, yaw),
            3 => p.put(KitPiece::new("bench", t), at, yaw),
            // 4 and 5 leave the spot bare for goods set down later (a handcart, sacks).
            4 | 5 => cart = true,
            6 => p.put(KitPiece::new("stall", t).seed(r.below(6)), at, yaw),
            _ => p.put(KitPiece::new("signpost", t), at, yaw),
        }
    }
    p.raft = Some(raft);
    p.building = Some(match key {
        "shopstack" => ("Shopstack", BuildingUse::Shop),
        "bridgeback" => ("Bridgeback", BuildingUse::Home),
        _ => ("Raft house", BuildingUse::Home),
    });
}

/// `rect` (x min, x max, z min, z max) is on the raft and touches nothing in `taken`.
fn clear(taken: &[[f64; 4]], rect: [f64; 4]) -> bool {
    rect[0] >= 0.2
        && rect[1] <= 11.8
        && rect[2] >= 0.2
        && rect[3] <= 12.0
        && !taken
            .iter()
            .any(|t| rect[0] < t[1] && rect[1] > t[0] && rect[2] < t[3] && rect[3] > t[2])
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
    // A chapel and a barn are one tall room: walls on every storey, one floor.
    let hall = matches!(use_, Use::Chapel | Use::Barn);
    let floored = |l: i32| !hall || l == 0;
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
                    (0, Use::Barn) if i == front_mid => "arch",
                    (0, Use::Smithy) => "arch",
                    (_, Use::Barn) => "wall",
                    (0, _) if i == front_mid => "door",
                    (0, Use::Shop) => "shop",
                    (0, Use::Inn) => "window",
                    (1, _) if style == Style::Lacquer && i == front_mid => "balcony",
                    _ => "window",
                }
            } else if (yaw - PI).abs() < 0.1 {
                if use_ != Use::Barn && (i + l) % 2 == 1 || use_ == Use::Chapel {
                    "window"
                } else {
                    "wall"
                }
            } else {
                // Sides: the chimney's wall at the back left stays blind.
                let chimney_wall = yaw < 0.0 && j == 0 && use_ != Use::Chapel && use_ != Use::Keep;
                let blind = use_ == Use::Barn && (l == 0 || j != d / 2);
                if chimney_wall || blind || (j + l) % 2 == 1 && d > 1 {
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
        if !hall {
            let rise = roofs::rise(span as f32, cover) as f64;
            let h = top + rise + 1.0;
            let mut c = KitPiece::new("chimney", style);
            c.size = [0.0, h as f32, 0.0];
            p.put(c, DVec3::new(0.0, 0.0, CELL * 0.5), -FRAC_PI_2);
        }
    }
    furnish(p, w, d, n, style, use_);
}

/// Where the posts of a set of cells stand: every point of the outline where a wall bay ends,
/// so the outline's corners and the joints between two bays of a straight wall.
pub(crate) fn corners(cells: &[(i32, i32)]) -> Vec<DVec3> {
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

/// Which wall something stands against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Back,
    Left,
    Right,
}

/// Furniture for a house's use.
fn furnish(p: &mut Plan, w: i32, d: i32, n: i32, style: Style, use_: Use) {
    let (fw, fd) = (w as f64 * CELL, d as f64 * CELL);
    let fx = |k: &str| KitPiece::new(k, Style::Timber);
    // The floor of storey `l`, and a place along a wall: its back `off` from the plaster.
    let floor = |l: i32| l as f64 * LEVEL + 0.12;
    let inset = style.thickness() as f64 * 0.5;
    let by = |side: Side, along: f64, off: f64, l: i32| -> (DVec3, f64) {
        let y = floor(l);
        let t = inset + off;
        match side {
            Side::Back => (DVec3::new(along, y, t), 0.0),
            Side::Left => (DVec3::new(t, y, along), FRAC_PI_2),
            Side::Right => (DVec3::new(fw - t, y, along), -FRAC_PI_2),
        }
    };
    // (Vantress's houses keep their bare rooms: there are hundreds of them, seen from the
    // street.)
    let rich = style != Style::Lacquer;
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
            if rich {
                for s in [-1.0, 1.0] {
                    p.put(
                        fx("candle_stand"),
                        DVec3::new(fw * 0.5 + s * 1.35, 0.12, 1.3),
                        0.0,
                    );
                }
                let carpet = fx("rug").sized([1.3, 0.0, (fd - 5.0).clamp(1.6, 5.0) as f32]);
                p.put(carpet, DVec3::new(fw * 0.5, 0.12, fd * 0.5 + 0.4), 0.0);
            }
            return;
        }
        Use::Smithy => {
            // The forge on the chimney's wall, the anvil a turn away from it, the bench at the
            // back, what is finished by the door.
            let (at, yaw) = by(Side::Left, CELL * 0.5, 0.5, 0);
            p.put(fx("hearth"), at, yaw);
            p.put(fx("anvil"), DVec3::new(2.75, 0.12, CELL * 0.62), FRAC_PI_2);
            p.put(
                fx("rain_barrel"),
                DVec3::new(2.0, 0.12, CELL * 0.5 + 1.75),
                0.0,
            );
            let (at, yaw) = by(Side::Back, fw - 2.3, 0.4, 0);
            p.put(fx("workbench"), at, yaw);
            let (at, yaw) = by(Side::Right, fd * 0.55, 0.3, 0);
            p.put(fx("arms_rack"), at, yaw);
            let (at, yaw) = by(Side::Left, fd - 2.0, 0.5, 0);
            p.put(fx("woodpile"), at, yaw);
            p.put(fx("crate"), DVec3::new(fw - 0.9, 0.12, fd - 1.0), 0.3);
            return;
        }
        Use::Barn => {
            for (key, x, z, yaw) in [
                ("hay", 1.1, 1.0, 0.1),
                ("hay", 2.9, 0.9, -0.15),
                ("hay", 1.0, 2.4, 1.5),
                ("crate", fw - 0.8, 0.8, 0.3),
                ("barrel", fw - 0.7, 1.8, 0.0),
                ("barrel", fw - 1.5, 0.7, 0.0),
                ("cart", fw - 1.6, fd * 0.5 + 0.6, 1.4),
                ("woodpile", 0.8, fd - 1.8, FRAC_PI_2),
            ] {
                p.put(fx(key), DVec3::new(x, 0.12, z), yaw);
            }
            return;
        }
        Use::Keep => {
            // The hall: the high seat at its back between two banners, the hearth on the left,
            // the long table down the middle under a wheel of candles, arms by the door.
            p.put(fx("throne"), DVec3::new(fw * 0.5, 0.12, inset + 1.0), 0.0);
            let (at, yaw) = by(Side::Left, fd * 0.5, 0.5, 0);
            p.put(fx("hearth"), at, yaw);
            let table = fx("table").sized([2.6, 0.0, 0.95]);
            p.put(table, DVec3::new(fw * 0.5, 0.12, fd * 0.5 + 1.0), FRAC_PI_2);
            for s in [-1.0, 1.0] {
                p.put(
                    fx("bench").sized([2.2, 0.0, 0.0]),
                    DVec3::new(fw * 0.5 + s * 0.85, 0.12, fd * 0.5 + 1.0),
                    -s * FRAC_PI_2,
                );
                let (at, yaw) = by(Side::Back, fw * 0.5 + s * 1.95, 0.0, 0);
                p.put(fx("banner"), at, yaw);
                p.put(
                    fx("candle_stand"),
                    DVec3::new(fw * 0.5 + s * 1.55, 0.12, inset + 1.5),
                    0.0,
                );
            }
            p.put(
                fx("chandelier"),
                DVec3::new(fw * 0.5, 0.12, fd * 0.5 + 1.0),
                0.0,
            );
            let (at, yaw) = by(Side::Right, fd * 0.5 + 0.6, 0.3, 0);
            p.put(fx("arms_rack"), at, yaw);
            // Above: the guard's beds with a chest each, the lord's books higher up.
            for i in 0..3 {
                let x = 2.9 + i as f64 * 1.9;
                p.put(fx("bed"), DVec3::new(x, floor(1), fd - inset - 1.05), PI);
                p.put(
                    fx("chest"),
                    DVec3::new(x, floor(1), fd - inset - 2.6),
                    if i == 1 { PI } else { 0.0 },
                );
            }
            if n > 2 {
                p.put(fx("rug"), DVec3::new(fw * 0.5, floor(2), fd * 0.5), 0.0);
                p.put(fx("table"), DVec3::new(fw * 0.5, floor(2), fd * 0.5), 0.0);
                p.put(
                    fx("chair"),
                    DVec3::new(fw * 0.5, floor(2), fd * 0.5 - 0.8),
                    0.0,
                );
                for (along, key) in [(fw * 0.5 - 0.7, "bookcase"), (fw * 0.5 + 0.7, "bookcase")] {
                    let (at, yaw) = by(Side::Back, along, 0.2, 2);
                    p.put(fx(key), at, yaw);
                }
                p.put(
                    fx("bed"),
                    DVec3::new(fw * 0.5, floor(2), fd - inset - 1.05),
                    PI,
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
            // (Its front to the room, room for the keeper between it and the casks.)
            p.put(
                fx("counter"),
                DVec3::new(fw - 2.2, 0.12, fd * 0.5 - 0.4),
                -FRAC_PI_2,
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
            if rich {
                let (at, yaw) = by(Side::Right, fd * 0.5 + 0.8, 0.0, 0);
                p.put(fx("shelf"), at, yaw);
            }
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
                if rich && t % 2 == 0 {
                    p.put(fx("chandelier"), DVec3::new(x, 0.12, fd - 2.4), 0.4);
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
            if rich {
                p.put(fx("rug"), DVec3::new(tx, 0.12, tz), 0.0);
                if w > 1 {
                    // On the blind bay beside the hearth.
                    let (at, yaw) = by(Side::Back, 2.75, 0.27, 0);
                    p.put(fx("dresser"), at, yaw);
                }
                if d > 1 {
                    let (at, yaw) = by(Side::Left, CELL * 1.5, 0.0, 0);
                    p.put(fx("shelf"), at, yaw);
                    let (at, yaw) = by(Side::Right, CELL * 1.5 - 0.4, 0.32, 0);
                    p.put(fx("chest"), at, yaw);
                }
            }
        }
    }
    // Beds on the top storey (or beside the hearth in a one-storey house).
    let l = n - 1;
    let y = floor(l);
    let beds = if use_ == Use::Inn { (w * 2).min(6) } else { 2 };
    for i in 0..beds {
        let x = 1.0 + i as f64 * 1.5;
        if x > fw - 1.0 || (l == 0 && x < 2.2) {
            continue;
        }
        // (The head against the front wall, the foot into the room.)
        p.put(fx("bed"), DVec3::new(x, y, fd - 1.4), PI);
    }
    if rich && l == 1 && use_ != Use::Inn {
        // Upstairs, clear of the stairwell at the back right: a chest under the chimney, a
        // rug at the beds' feet, books on the blind bay.
        let (at, yaw) = by(Side::Left, CELL * 0.5, 0.32, l);
        p.put(fx("chest"), at, yaw);
        if d > 1 {
            let rug = fx("rug").sized([2.0, 0.0, 1.3]);
            p.put(rug, DVec3::new(1.9, y, fd - 3.2), 0.0);
        }
        if w > 2 {
            let (at, yaw) = by(Side::Back, CELL * 1.5, 0.2, l);
            p.put(fx("bookcase"), at, yaw);
        }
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
