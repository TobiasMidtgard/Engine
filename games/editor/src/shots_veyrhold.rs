//! `--script veyrhold`: Veyrhold, the Quarry of Mages, laid out after its district plan
//! (`wiki/src/images/cities/plans/veyrhold.svg`) and its picture
//! (`wiki/src/images/cities/veyrhold.jpg`).
//!
//! The city is an old quarry: a pit with two straight sides and two round ends, cut down in
//! seven faces of dark hushstone with a ledge on top of each. The kit builds the ground: the
//! faces and ledges, the Great Stair zigzagging down the north side and its twin down the
//! south, the working face in the south-east, the upland round the rim, the hill of the
//! Overlook and the spoil heaps of the Tailings. What stands on it is generated models from
//! `assets/fetched/city/veyrhold/parts` (`sizes.txt` there lists each one's width, height and
//! depth): workshops against the back wall of every ledge, lift towers and cranes, the town
//! of Sunledge along the northern rim and the testing ground of the Deep Court on the floor.
//! A model this machine lacks is left out. Distances are about a third of the Codex's;
//! buildings are full size.

use std::f64::consts::PI;
use std::path::PathBuf;

use engine::prelude::*;
use engine_kit::pieces::{arena, quarry};
use engine_kit::{Cover, KitPiece, Style};

use crate::city_fill::{self, Living, Plot, Street};
use crate::shots::{ShotScript, Step};
use crate::shots_arena_city::{Sizes, dir, hash, inward, lamp, model_in, outward, unit};
use crate::shots_kit::{hold_hour, kit, viewport_only};

/// Where the generated models are, under the assets folder: Veyrhold's own, then Arena
/// City's (its cypress) and the Sifting Basin's.
const SETS: &[&str] = &[
    "fetched/city/veyrhold",
    "fetched/city/arena",
    "fetched/city/basin",
];
/// Half the length of the pit's straight sides: the round ends turn about (±HALF, 0).
pub(crate) const HALF: f64 = 52.0;
/// The lowest face's distance from the pit's axis.
pub(crate) const FLOOR_R: f64 = 52.0;
/// A ledge's depth and a face's height.
const DEPTH: f64 = 20.0;
const STEP: f64 = 15.0;
/// The faces between the floor and the rim. The top of the last one is the rim.
pub(crate) const FACES: i32 = 7;
/// The trodden ground round the rim, before the heath begins.
pub(crate) const RIM_BAND: f64 = 64.0;
/// Half the length of a stair flight along its face, and the flight's width.
pub(crate) const FLIGHT: f64 = 13.0;
/// The floor's paving lies this far above the world's zero, clear of the editor's own ground.
pub(crate) const FLOOR_LIFT: f64 = 0.06;
const FLIGHT_WIDE: f64 = 3.2;

/// A place on the pit's outline: on a straight side by its distance west of the middle, or
/// on a round end by its bearing from that end's centre.
#[derive(Debug, Clone, Copy)]
enum Where {
    North(f64),
    East(f64),
    South(f64),
    West(f64),
}

/// Face `b`'s distance from the pit's axis.
pub(crate) fn face_r(b: i32) -> f64 {
    FLOOR_R + DEPTH * b as f64
}

/// The height of ledge `l`, the top of face `l`. Ledge −1 is the floor.
pub(crate) fn ledge_y(l: i32) -> f64 {
    STEP * (l + 1) as f64
}

pub(crate) fn rim_r() -> f64 {
    face_r(FACES - 1)
}

pub(crate) fn rim_y() -> f64 {
    ledge_y(FACES - 1)
}

/// The length of the outline that lies `r` from the pit's axis.
fn perimeter(r: f64) -> f64 {
    4.0 * HALF + 2.0 * PI * r
}

/// How far along the outline `r` (clockwise from the north side's west end) a place is.
fn s_at(r: f64, w: Where) -> f64 {
    match w {
        Where::North(x) => HALF - x,
        Where::East(a) => 2.0 * HALF + r * a.to_radians(),
        Where::South(x) => 2.0 * HALF + PI * r + x + HALF,
        Where::West(a) => 4.0 * HALF + PI * r + r * (a - 180.0).to_radians(),
    }
}

/// The point `s` along the outline `r`, moved `inset` metres toward the pit; the bearing of
/// the outward normal there; and whether it is on a round end.
fn edge(r: f64, s: f64, inset: f64) -> (DVec3, f64, bool) {
    let s = s.rem_euclid(perimeter(r));
    let v = DVec3::new;
    let (a, c) = (2.0 * HALF, PI * r);
    if s < a {
        (v(HALF - s, 0.0, r - inset), 0.0, false)
    } else if s < a + c {
        let t = ((s - a) / r).to_degrees();
        (v(-HALF, 0.0, 0.0) + dir(t) * (r - inset), t, true)
    } else if s < 2.0 * a + c {
        (v(-HALF + (s - a - c), 0.0, -(r - inset)), 180.0, false)
    } else {
        let t = 180.0 + ((s - 2.0 * a - c) / r).to_degrees();
        (v(HALF, 0.0, 0.0) + dir(t) * (r - inset), t, true)
    }
}

/// A point's bearing from the middle of the pit, degrees clockwise from north.
fn bearing(p: DVec3) -> f64 {
    (-p.x).atan2(p.z).to_degrees().rem_euclid(360.0)
}

/// The city's districts inside the pit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum District {
    FirstCut,
    Chainmarket,
    BindingYards,
    LongWall,
    RestHouses,
}

/// The district of ledge `l` at the bearing `b` from the middle of the pit.
pub(crate) fn district(l: i32, b: f64) -> District {
    match l {
        5 if (24.0..64.0).contains(&b) => District::RestHouses,
        4 | 5 => District::FirstCut,
        2 | 3 => District::Chainmarket,
        1 => District::BindingYards,
        _ => District::LongWall,
    }
}

/// The kinds of building a district's ledges carry, in the order they are tried.
fn kinds_of(d: District) -> &'static [&'static str] {
    match d {
        District::FirstCut => &[
            "mending_shop",
            "cut_workshop",
            "mending_shop",
            "cut_workshop",
            "canteen",
        ],
        District::Chainmarket => &[
            "warehouse_q",
            "crew_row",
            "cut_workshop",
            "canteen",
            "crew_row",
            "warehouse_q",
        ],
        District::BindingYards => &[
            "binding_chamber",
            "cut_workshop",
            "binding_chamber",
            "mending_shop",
        ],
        District::LongWall => &["binding_chamber"],
        District::RestHouses => &["rest_house"],
    }
}

/// Any workshop, where a district's own kinds are not on this machine.
const COMMON: &[&str] = &["cut_workshop", "mending_shop", "rim_house"];

/// The nine lifts, numbered from the west. Each is a relay of towers up the faces; only the
/// ninth goes down to the floor.
const LIFTS: [Where; 9] = [
    Where::West(322.0),
    Where::West(292.0),
    Where::West(262.0),
    Where::West(232.0),
    Where::West(202.0),
    Where::South(36.0),
    Where::South(-36.0),
    Where::North(-48.0),
    Where::East(38.0),
];

/// The working face: this stretch of the eastern end is still being cut.
pub(crate) const WORKING: (f64, f64) = (105.0, 150.0);
/// The Nine Shut Doors: this stretch of the eastern end, on ledge 1.
const SHUT: (f64, f64) = (66.0, 96.0);

/// One of the city's models at `at`, turned `yaw` and scaled, if this machine has it.
/// `VEYRHOLD_PARTS` names another folder beside `parts` to look in first.
fn model(world: &mut World, name: &str, at: DVec3, yaw: f64, scale: f64) -> Option<Entity> {
    model_in(world, SETS, "VEYRHOLD_PARTS", name, at, yaw, scale)
}

fn piece(key: &str, size: [f64; 3], flags: u32, seed: u32) -> KitPiece {
    let mut p = KitPiece::new(key, Style::Castle);
    p.size = [size[0] as f32, size[1] as f32, size[2] as f32];
    p.flags = flags;
    p.seed = seed;
    p
}

/// A light of the colour `color` at `at`: ward light, a furnace mouth, a spill.
fn glow(world: &mut World, at: DVec3, color: [f32; 3], lumens: f32, range: f32) {
    let light = PointLight {
        color,
        intensity_lm: lumens,
        range,
        radius: 0.2,
    };
    let mut components = serde_json::Map::new();
    components.insert(
        "Transform".into(),
        serde_json::to_value(Transform::from_translation(at)).unwrap_or_default(),
    );
    components.insert(
        "PointLight".into(),
        serde_json::to_value(light).unwrap_or_default(),
    );
    let doc = engine::core::scene::EntityDoc {
        name: Some("Ward light".into()),
        components,
        children: Vec::new(),
    };
    crate::scene_ops::spawn_doc_tree(world, &doc, None);
}

const CYAN: [f32; 3] = [0.3, 0.9, 1.0];
const VIOLET: [f32; 3] = [0.66, 0.38, 1.0];
const AMBER: [f32; 3] = [1.0, 0.62, 0.2];

/// The lantern the city hangs along its parapets, if this machine has one.
fn lantern_of(sizes: &Sizes) -> Option<(&'static str, f64)> {
    ["iron_lantern", "lamp_standard", "brass_lantern"]
        .into_iter()
        .find_map(|name| sizes.get(name).map(|[_, h, _]| (name, h)))
}

/// The count of pieces a half-circle at `r` is cut into: each about 14 m along the arc and a
/// whole number of tenths of a degree wide, so that they meet without a gap.
fn cap_pieces(r: f64) -> i32 {
    let want = PI * r / 14.0;
    [12, 15, 18, 20, 24, 25, 30, 36, 40, 45, 50, 60, 72, 75, 90]
        .into_iter()
        .min_by(|a, b| {
            (*a as f64 - want)
                .abs()
                .total_cmp(&(*b as f64 - want).abs())
        })
        .unwrap_or(36)
}

/// The ground: the floor, the faces and their ledges, the stairs, and the upland round the
/// rim.
fn pit(world: &mut World) {
    let v = DVec3::new;
    let ends = [(v(-HALF, 0.0, 0.0), 0.0), (v(HALF, 0.0, 0.0), 180.0)];
    // The floor: a block between the straight sides and a fan under each round end.
    let plain = quarry::PLAIN | quarry::STRAIGHT | quarry::WET;
    for i in 0..8 {
        let each = 2.0 * HALF / 8.0;
        kit(
            world,
            piece("quarry_bench", [each, 1.0, 2.0 * FLOOR_R], plain, 1),
            v(HALF - each * (i as f64 + 0.5), FLOOR_LIFT - 1.0, -FLOOR_R),
            inward(0.0),
        );
    }
    for (c, from) in ends {
        kit(
            world,
            piece("quarry_bench", [8.2, 1.0, 8.2], plain, 2),
            c + v(0.0, FLOOR_LIFT - 1.0, -4.1),
            inward(0.0),
        );
        for i in 0..12 {
            let a = from + 15.0 * (i as f64 + 0.5);
            kit(
                world,
                piece(
                    "quarry_bench",
                    [4.0, 1.0, FLOOR_R - 4.0],
                    arena::sector(15.0) | quarry::PLAIN | quarry::WET,
                    3 + i as u32,
                ),
                c + dir(a) * 4.0 + v(0.0, FLOOR_LIFT - 1.0, 0.0),
                inward(a),
            );
        }
    }
    // The faces, each with its ledge on top.
    for b in 0..FACES {
        let (r, foot) = (face_r(b), STEP * b as f64);
        let deep = if b == FACES - 1 { RIM_BAND } else { DEPTH };
        let n = 8;
        let each = 2.0 * HALF / n as f64;
        for i in 0..n {
            // The parapet stands open where a stair comes up.
            let open = if i == 3 || i == 4 {
                quarry::NO_PARAPET
            } else {
                0
            };
            let x = HALF - each * (i as f64 + 0.5);
            let seed = hash(i, b, 11) % 100;
            kit(
                world,
                piece(
                    "quarry_bench",
                    [each, STEP, deep],
                    quarry::STRAIGHT | open,
                    seed,
                ),
                v(x, foot, r),
                inward(0.0),
            );
            kit(
                world,
                piece(
                    "quarry_bench",
                    [each, STEP, deep],
                    quarry::STRAIGHT | open,
                    seed + 100,
                ),
                v(-x, foot, -r),
                inward(180.0),
            );
        }
        let n = cap_pieces(r);
        let angle = 180.0 / n as f64;
        for (e, (c, from)) in ends.into_iter().enumerate() {
            for i in 0..n {
                let a = from + angle * (i as f64 + 0.5);
                let working = e == 0 && (WORKING.0..WORKING.1).contains(&a);
                let flags = arena::sector(angle as f32) | if working { quarry::WORKING } else { 0 };
                kit(
                    world,
                    piece(
                        "quarry_bench",
                        [r, STEP, deep],
                        flags,
                        hash(i, b * 2 + e as i32, 12) % 100,
                    ),
                    c + dir(a) * r + v(0.0, foot, 0.0),
                    inward(a),
                );
            }
        }
        // The Great Stair on the north side and its twin on the south: a flight up every
        // face, turning back on itself at every ledge.
        let turn = if b % 2 == 1 { quarry::MIRROR } else { 0 };
        for (z, yaw) in [(r - 1.1, inward(0.0)), (-(r - 1.1), inward(180.0))] {
            kit(
                world,
                piece(
                    "quarry_stair",
                    [2.0 * FLIGHT, STEP, FLIGHT_WIDE],
                    turn,
                    b as u32,
                ),
                v(0.0, foot, z),
                yaw,
            );
        }
    }
    // Where no town stands the heath comes close to the edge: all along the south side
    // and round both ends, but for the stone yards behind the working face.
    let (bare, top) = (rim_r() + 17.0, rim_y());
    let heath = quarry::PLAIN | quarry::HEATH;
    kit(
        world,
        piece(
            "quarry_bench",
            [2.0 * HALF, 0.3, RIM_BAND - 16.0],
            heath | quarry::STRAIGHT,
            0,
        ),
        v(0.0, top - 0.2, -bare),
        inward(180.0),
    );
    for (c, from) in ends {
        for i in 0..36 {
            let a = from + 5.0 * (i as f64 + 0.5);
            let town = !(70.0..236.0).contains(&a);
            let yards = (WORKING.0 - 6.0..WORKING.1 + 6.0).contains(&a);
            if town || yards {
                continue;
            }
            kit(
                world,
                piece(
                    "quarry_bench",
                    [bare, 0.3, RIM_BAND - 16.0],
                    arena::sector(5.0) | heath,
                    0,
                ),
                c + dir(a) * bare + v(0.0, top - 0.2, 0.0),
                inward(a),
            );
        }
    }
    // The upland: heath from the rim's trodden ground outward.
    let (r, top) = (rim_r() + RIM_BAND, rim_y());
    for (z, yaw) in [(r, inward(0.0)), (-r, inward(180.0))] {
        kit(
            world,
            piece(
                "quarry_bench",
                [2.0 * HALF, 6.0, 1500.0],
                heath | quarry::STRAIGHT,
                0,
            ),
            v(0.0, top - 6.0, z),
            yaw,
        );
    }
    for (c, from) in ends {
        for i in 0..36 {
            let a = from + 5.0 * (i as f64 + 0.5);
            kit(
                world,
                piece(
                    "quarry_bench",
                    [r, 6.0, 1500.0],
                    arena::sector(5.0) | heath,
                    0,
                ),
                c + dir(a) * r + v(0.0, top - 6.0, 0.0),
                inward(a),
            );
        }
    }
}

/// A building of the city: its kind, the middle of its foot, the bearing of the wall behind
/// it, the ledge it stands on (the rim is ledge `FACES − 1`), and its width, height and depth
/// as it stands.
#[derive(Debug, Clone)]
pub(crate) struct House {
    pub name: &'static str,
    pub at: DVec3,
    pub normal: f64,
    pub ledge: i32,
    pub size: [f64; 3],
}

/// A stretch of an outline that a row of buildings leaves free.
type Span = (f64, f64);

/// The stretch `half` metres either side of a place on the outline `r`.
fn span(r: f64, w: Where, half: f64) -> Span {
    let s = s_at(r, w);
    (s - half, s + half)
}

/// One building with its back on the outline `r` at `w`, as tall as `high` allows and no
/// deeper than `deep`. Gives back the stretch of the outline it takes.
#[allow(clippy::too_many_arguments)]
fn landmark(
    world: &mut World,
    sizes: &Sizes,
    name: &'static str,
    ledge: i32,
    r: f64,
    w: Where,
    high: f64,
    deep: f64,
    out: &mut Vec<House>,
) -> Option<Span> {
    let [mw, mh, md] = sizes.get(name)?;
    let scale = (high / mh).min(deep / md).min(1.3);
    let (wide, depth) = (mw * scale, md * scale);
    let s = s_at(r, w);
    let (p, normal, round) = edge(r, s, depth * 0.5);
    let at = p + DVec3::Y * ledge_y(ledge);
    model(world, name, at, inward(normal), scale);
    out.push(House {
        name,
        at,
        normal,
        ledge,
        size: [wide, mh * scale, depth],
    });
    let spread = if round { r / (r - depth) } else { 1.0 };
    let half = wide * spread * 0.5 + 1.2;
    Some((s - half, s + half))
}

/// The house of parts (`engine_kit::house`, look "oak": dark timber under steep slates) that
/// stands where the common house `name` stood on a plot `wide` across and `deepest` deep at
/// most, its ridge no higher than `high`; `None` for anything else, which keeps its model.
fn parted(name: &str, wide: f64, deepest: f64, high: f64, n: i32) -> Option<(KitPiece, [f64; 3])> {
    let (floors, shop) = match name {
        "rim_house" => (2 + u32::from(hash(n, 0, 94).is_multiple_of(3)), false),
        "rim_shop" => (2, wide > 5.0),
        "crew_row" | "rest_house" => (2, false),
        _ => return None,
    };
    let flags = if shop { engine_kit::house::SHOP } else { 0 };
    (1..=floors).rev().find_map(|floors| {
        city_fill::house_of_parts("oak", wide, deepest.min(7.0), floors, flags, n)
            .filter(|(_, size)| size[1] <= high + 0.5)
    })
}

/// A row of buildings with their backs on the outline `r`, from `from` to `to` along it,
/// facing the pit. `pick` names the kinds to try at a bearing; `skip` are stretches to leave
/// free.
#[allow(clippy::too_many_arguments)]
fn row(
    world: &mut World,
    sizes: &Sizes,
    ledge: i32,
    r: f64,
    (from, to): Span,
    pick: &dyn Fn(i32, f64) -> &'static [&'static str],
    high: f64,
    deep: f64,
    skip: &[Span],
    out: &mut Vec<House>,
) {
    let y = ledge_y(ledge);
    let mut s = from;
    let mut i = 0;
    while s < to {
        i += 1;
        if let Some(&(_, end)) = skip.iter().find(|(a, e)| s >= *a && s < *e) {
            s = end;
            continue;
        }
        let (here, _, round) = edge(r, s + 5.0, 0.0);
        let list = pick(i, bearing(here));
        let roll = hash(i, ledge, (r as u32) ^ 31) as usize;
        let name = (0..list.len())
            .map(|k| list[(roll + k) % list.len()])
            .chain(COMMON.iter().copied())
            .find(|name| sizes.has(name));
        let Some((name, [mw, mh, md])) = name.and_then(|n| sizes.get(n).map(|size| (n, size)))
        else {
            s += 10.0;
            continue;
        };
        let scale =
            (high / mh).min(deep / md).min(1.12) * (0.94 + 0.1 * unit(i, ledge, 32)).min(1.0);
        let (wide, depth) = (mw * scale, md * scale);
        // A common house is merged out of parts, wall to wall with the next on a straight.
        let made = parted(name, wide, deep, high, i + ledge * 131);
        let fitted = made.as_ref().map(|(_, size)| *size);
        let (wide, depth) = fitted.map_or((wide, depth), |size| (size[0], size[2]));
        let spread = if round { r / (r - depth) } else { 1.0 };
        let need = if made.is_some() {
            wide * spread + 0.04
        } else {
            wide * spread + 0.5 + 1.6 * unit(i, ledge, 33)
        };
        // No room before the next free stretch: start again after it.
        if let Some(&(_, end)) = skip.iter().find(|(a, e)| s + need > *a && s < *e) {
            s = end;
            continue;
        }
        if s + need > to {
            break;
        }
        let (p, normal, _) = edge(r, s + need * 0.5, depth * 0.5);
        let at = p + DVec3::Y * y;
        let tall = match made {
            Some((piece, size)) => {
                kit(world, piece, at, inward(normal));
                size[1]
            }
            None => {
                model(world, name, at, inward(normal), scale);
                mh * scale
            }
        };
        out.push(House {
            name,
            at,
            normal,
            ledge,
            size: [wide, tall, depth],
        });
        s += need;
    }
}

/// The ledges: the lift towers and cranes, each district's great buildings, and a row of
/// workshops against the back wall of every ledge.
fn ledges(world: &mut World, sizes: &Sizes) -> Vec<House> {
    let mut houses = Vec::new();
    let tower = sizes.get("lift_tower");
    for l in -1..FACES - 1 {
        // The wall behind ledge `l` is face `l + 1`; its slabs stand a metre proud.
        let back = face_r(l + 1) - 1.2;
        let y = ledge_y(l);
        let mut skip: Vec<Span> = vec![
            span(back, Where::North(0.0), FLIGHT + 2.5),
            span(back, Where::South(0.0), FLIGHT + 2.5),
            (
                s_at(back, Where::East(WORKING.0)),
                s_at(back, Where::East(WORKING.1)),
            ),
        ];
        // The lift towers: on every second ledge, and the ninth lift's on the floor.
        for (n, &w) in LIFTS.iter().enumerate() {
            if !(l == 1 || l == 3 || l == 5 || (l == -1 && n == 8)) {
                continue;
            }
            let Some([tw, th, td]) = tower else { break };
            let scale = 34.0 / th;
            let (p, normal, _) = edge(back, s_at(back, w), td * scale * 0.5);
            model(world, "lift_tower", p + DVec3::Y * y, inward(normal), scale);
            skip.push(span(back, w, tw * scale * 0.5 + 1.5));
        }
        if l < 0 {
            continue;
        }
        if l == 1 {
            skip.push((
                s_at(back, Where::East(SHUT.0)),
                s_at(back, Where::East(SHUT.1)),
            ));
        }
        // The great buildings of each district.
        let great: &[(&'static str, Where, f64)] = match l {
            5 => &[
                ("common_hearths", Where::North(40.0), 11.0),
                ("grey_baths", Where::East(18.0), 7.0),
            ],
            4 => &[("wardhouse", Where::North(-34.0), 19.0)],
            3 => &[
                ("smiths_lodge", Where::West(247.0), 11.0),
                ("canteen", Where::South(-18.0), 8.0),
            ],
            2 => &[("canteen", Where::West(277.0), 8.0)],
            1 => &[
                ("firm_house", Where::South(48.0), 17.0),
                ("firm_house", Where::South(-22.0), 17.0),
                ("firm_house", Where::West(217.0), 17.0),
                ("assay_court", Where::West(246.0), 9.0),
            ],
            _ => &[],
        };
        for &(name, w, high) in great {
            if let Some(took) = landmark(world, sizes, name, l, back, w, high, 12.5, &mut houses) {
                skip.push(took);
            }
        }
        skip.sort_by(|a, b| a.0.total_cmp(&b.0));
        let pick = move |_: i32, b: f64| kinds_of(district(l, b));
        row(
            world,
            sizes,
            l,
            back,
            (0.0, perimeter(back)),
            &pick,
            STEP - 2.0,
            10.5,
            &skip,
            &mut houses,
        );
    }
    // The Nine Shut Doors: nine sealed doorways in a row along their stretch of ledge 1.
    if let Some([w, h, d]) = sizes.get("sealed_door") {
        let back = face_r(2) - 1.0;
        let (from, to) = (
            s_at(back, Where::East(SHUT.0)),
            s_at(back, Where::East(SHUT.1)),
        );
        let each = (to - from) / 9.0;
        let scale = ((each - 0.5) / w).min(9.5 / h);
        for i in 0..9 {
            let (p, normal, _) = edge(back, from + each * (i as f64 + 0.5), d * scale * 0.5);
            model(
                world,
                "sealed_door",
                p + DVec3::Y * ledge_y(1),
                inward(normal),
                scale,
            );
        }
    }
    // Cranes at the edge of every second ledge, their jibs over the pit, and three on the
    // rim above the working face.
    if let Some([_, h, d]) = sizes.get("quarry_crane") {
        let scale = 16.0 / h;
        let spots = [
            Where::West(217.0),
            Where::West(307.0),
            Where::East(120.0),
            Where::East(140.0),
            Where::South(-52.0),
            Where::North(52.0),
        ];
        for l in [0, 2, 4, FACES - 1] {
            let line = face_r(l) + 1.2 + d * scale * 0.5;
            for (n, &w) in spots.iter().enumerate() {
                if l == FACES - 1 && !matches!(w, Where::East(_)) {
                    continue;
                }
                if (n as i32 + l) % 2 == 1 && !matches!(w, Where::East(_)) {
                    continue;
                }
                let (p, normal, _) = edge(line, s_at(line, w), 0.0);
                model(
                    world,
                    "quarry_crane",
                    p + DVec3::Y * ledge_y(l),
                    inward(normal),
                    scale,
                );
            }
        }
    }
    houses
}

/// The Deep Court on the quarry floor: the proving floor with the broken vessel on it inside
/// its ring of ward pylons, the examiners' galleries along the sides and the breaking cells
/// under the western end.
fn deep_court(world: &mut World, sizes: &Sizes) {
    let v = DVec3::new;
    let heart = v(-18.0, 0.0, 0.0);
    kit(
        world,
        piece("proving_floor", [26.0, 0.1, 26.0], 0, 7),
        heart + v(0.0, 0.01, 0.0),
        0.3,
    );
    let mut crown = 6.0;
    if let Some([_, h, _]) = sizes.get("containment_vessel") {
        let scale = 9.5 / h;
        crown = h * scale * 0.55;
        // Its broken end to the south, where the Long Wall looks down on it.
        model(world, "containment_vessel", heart, outward(192.0), scale);
    }
    glow(world, heart + v(0.0, crown, 0.0), VIOLET, 60_000.0, 46.0);
    glow(world, heart + v(5.0, 2.0, -5.0), VIOLET, 20_000.0, 24.0);
    // Four pylons round the vessel, an arc of ward light from the head of each to it.
    let tall = sizes.get("ward_pylon").map(|[_, h, _]| 12.0 / h);
    for (i, a) in [40.0, 130.0, 220.0, 310.0].into_iter().enumerate() {
        let foot = heart + dir(a) * 17.0;
        if let Some(scale) = tall {
            model(world, "ward_pylon", foot, inward(a), scale);
        }
        let head = foot + v(0.0, 10.6, 0.0);
        let to = heart + dir(a) * 3.2 + v(0.0, crown, 0.0);
        let flat = DVec3::new(to.x - head.x, 0.0, to.z - head.z);
        let (run, drop) = (flat.length(), to.y - head.y);
        let along = flat.normalize();
        kit(
            world,
            piece(
                "ward_arc",
                [run, 1.6, drop],
                if i % 2 == 1 { quarry::VIOLET } else { 0 },
                i as u32,
            ),
            head + along * (run * 0.5),
            (-along.z).atan2(along.x),
        );
        glow(world, head, CYAN, 16_000.0, 26.0);
    }
    // The examiners' galleries, facing the proving floor.
    if let Some([_, h, d]) = sizes.get("examiners_gallery") {
        let scale = 7.0 / h;
        let line = FLOOR_R - 1.5;
        for w in [
            Where::North(44.0),
            Where::North(-44.0),
            Where::South(44.0),
            Where::South(-44.0),
            Where::East(75.0),
            Where::East(105.0),
        ] {
            let (p, normal, _) = edge(line, s_at(line, w), d * scale * 0.5);
            model(world, "examiners_gallery", p, inward(normal), scale);
        }
    }
    // The breaking cells, in a row under the western end.
    if let Some([_, h, d]) = sizes.get("breaking_cell") {
        let scale = 6.0 / h;
        let line = FLOOR_R - 1.5;
        for a in [214.0, 236.0, 258.0, 282.0, 304.0, 326.0] {
            let (p, normal, _) = edge(line, s_at(line, Where::West(a)), d * scale * 0.5);
            model(world, "breaking_cell", p, inward(normal), scale);
        }
    }
    // Cut blocks stand about the floor as blast walls.
    if sizes.has("stone_blocks") {
        for i in 0..14 {
            let a = 360.0 * unit(i, 3, 41);
            let at = heart + dir(a) * (30.0 + 16.0 * unit(i, 3, 42));
            // None where the floor view stands.
            if at.z.abs() > FLOOR_R - 14.0 || at.distance(heart + v(34.0, 0.0, -30.0)) < 10.0 {
                continue;
            }
            model(
                world,
                "stone_blocks",
                at,
                unit(i, 3, 43) * PI * 2.0,
                0.8 + 0.5 * unit(i, 3, 44),
            );
        }
    }
    // Lanterns round the proving floor.
    if let Some((name, h)) = lantern_of(sizes) {
        for i in 0..8 {
            let a = 22.5 + 45.0 * i as f64;
            let at = heart + dir(a) * 28.5;
            model(world, name, at, inward(a), 1.0);
            if i % 2 == 0 {
                lamp(world, at + DVec3::Y * (h * 0.86), 2600.0, 18.0);
            }
        }
    }
}

/// The cutting yard on the western half of the floor: saw sheds along both sides and cut
/// blocks waiting in rows for the ninth lift.
fn floor_yard(world: &mut World, sizes: &Sizes) {
    let v = DVec3::new;
    if let Some([w, h, _]) = sizes.get("saw_shed") {
        let scale = 6.0 / h;
        let n = ((HALF + 8.0) / (w * scale + 7.0)).floor() as i32;
        for i in 0..n {
            let x = 22.0 + (w * scale + 7.0) * i as f64;
            for (z, yaw) in [(-(FLOOR_R - 15.0), 0.0), (FLOOR_R - 15.0, PI)] {
                if i % 3 == 2 && z > 0.0 {
                    continue;
                }
                model(world, "saw_shed", v(x, FLOOR_LIFT, z), yaw, scale);
            }
        }
    }
    if sizes.has("stone_blocks") {
        for i in 0..5 {
            for k in 0..3 {
                if hash(i, k, 71).is_multiple_of(5) {
                    continue;
                }
                let at = v(
                    30.0 + 13.0 * i as f64 + 3.0 * (unit(i, k, 72) - 0.5),
                    FLOOR_LIFT,
                    -11.0 + 11.0 * k as f64 + 2.0 * (unit(i, k, 73) - 0.5),
                );
                model(
                    world,
                    "stone_blocks",
                    at,
                    (unit(i, k, 74) - 0.5) * 0.5 + if k % 2 == 0 { 0.0 } else { PI * 0.5 },
                    0.9 + 0.35 * unit(i, k, 75),
                );
            }
        }
    }
}

/// The rim: Sunledge along the north and north-west, the Overlook on its hill behind, the
/// stone yards outside the working face and the Tailings to the south.
fn rim(world: &mut World, sizes: &Sizes) -> Vec<House> {
    let v = DVec3::new;
    let mut houses = Vec::new();
    let (edge_r, top, l) = (rim_r(), rim_y(), FACES - 1);
    // Sunledge: three rows facing the pit, the first behind the promenade along the Rimwall.
    let town: &[&'static str] = &[
        "rim_house",
        "rim_shop",
        "rim_house",
        "rim_tower_house",
        "rim_shop",
        "rim_house",
    ];
    let pick = move |_: i32, _: f64| town;
    for (n, back) in [edge_r + 23.0, edge_r + 42.0, edge_r + 61.0]
        .into_iter()
        .enumerate()
    {
        let mut skip = Vec::new();
        if n == 0 {
            for (name, w, high) in [
                ("last_step_inn", Where::North(-34.0), 12.0),
                ("three_benches", Where::North(34.0), 13.0),
            ] {
                if let Some(took) =
                    landmark(world, sizes, name, l, back, w, high, 13.0, &mut houses)
                {
                    skip.push(took);
                }
            }
            // The head of the Great Stair stays open.
            skip.push(span(back, Where::North(0.0), 9.0));
        }
        skip.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (from, to) = (
            s_at(back, Where::West(236.0)) - perimeter(back),
            s_at(back, Where::East(70.0)),
        );
        row(
            world,
            sizes,
            l,
            back,
            (from, to),
            &pick,
            17.0,
            10.5,
            &skip
                .iter()
                .flat_map(|&(a, b)| [(a, b), (a - perimeter(back), b - perimeter(back))])
                .collect::<Vec<_>>(),
            &mut houses,
        );
    }
    // The Rim Market: stalls along the promenade on the north side.
    let stalls = [
        "market_stall_ochre",
        "market_stall_blue",
        "market_stall",
        "market_stall_green",
    ];
    for i in 0..14 {
        let x = 58.0 - 8.9 * i as f64;
        if x.abs() < 15.0 {
            continue;
        }
        let name = stalls[hash(i, 1, 45) as usize % stalls.len()];
        if sizes.has(name) {
            let (at, yaw) = (v(x, top, edge_r + 5.4), inward(0.0) + PI);
            model(world, name, at, yaw, 1.0);
            city_fill::wares(world, Style::Timber, at, yaw, hash(i, 2, 45));
        }
    }
    // The Overlook: a walled rise behind the north-west rim with the seven houses on it.
    let hill = v(HALF, 0.0, 0.0) + dir(312.0) * (edge_r + 128.0);
    let yaw = inward(312.0);
    let turn = DQuat::from_rotation_y(yaw);
    kit(
        world,
        piece(
            "quarry_bench",
            [132.0, 4.0, 46.0],
            quarry::STRAIGHT | quarry::PLAIN | quarry::HEATH,
            5,
        ),
        hill + turn * v(0.0, 0.0, 23.0) + v(0.0, top, 0.0),
        yaw,
    );
    // Grassed banks all round it, so no wall shows.
    for i in 0..12 {
        let (along, across) = match i {
            0..=4 => (-60.0 + 30.0 * i as f64, 25.0),
            5..=9 => (-60.0 + 30.0 * (i - 5) as f64, -25.0),
            10 => (-70.0, 0.0),
            _ => (70.0, 0.0),
        };
        kit(
            world,
            piece(
                "spoil_heap",
                [58.0 + 22.0 * unit(i, 9, 46), 5.2, 34.0],
                quarry::GRASSED,
                i as u32 * 17,
            ),
            hill + turn * v(along, 0.0, across) + v(0.0, top, 0.0),
            yaw + (unit(i, 9, 47) - 0.5) * 0.6 + if i >= 10 { PI * 0.5 } else { 0.0 },
        );
    }
    if let Some([_, h, _]) = sizes.get("landlord_house") {
        let scale = 12.5 / h;
        for i in 0..7 {
            let along = -60.0 + 20.0 * i as f64;
            let back = if i % 2 == 0 { 8.0 } else { -12.0 };
            model(
                world,
                "landlord_house",
                hill + turn * v(along, 0.0, back) + v(0.0, top + 4.0, 0.0),
                yaw,
                scale * (0.92 + 0.12 * unit(i, 9, 48)),
            );
        }
    }
    // The stone yards outside the working face: saw sheds, stacked blocks and a crane.
    let yard = v(-HALF, 0.0, 0.0);
    for i in 0..22 {
        let a = WORKING.0 - 4.0 + (WORKING.1 - WORKING.0 + 8.0) * unit(i, 5, 49);
        let out = edge_r + 16.0 + 62.0 * unit(i, 5, 50);
        let name = if i % 4 == 0 {
            "saw_shed"
        } else {
            "stone_blocks"
        };
        if sizes.has(name) {
            model(
                world,
                name,
                yard + dir(a) * out + v(0.0, top, 0.0),
                inward(a) + (unit(i, 5, 51) - 0.5) * 0.8,
                0.9 + 0.3 * unit(i, 5, 52),
            );
        }
    }
    // The Tailings: seven heaps of spent stone south of the rim and the town among them.
    let mut heaps: Vec<(DVec3, f64, f64)> = Vec::new();
    for i in 0..7 {
        let x = 170.0 - 56.0 * i as f64 + 20.0 * (unit(i, 6, 53) - 0.5);
        let z = -(edge_r + RIM_BAND + 52.0 + 64.0 * unit(i, 6, 54));
        let (long, wide) = (62.0 + 34.0 * unit(i, 6, 55), 40.0 + 20.0 * unit(i, 6, 56));
        kit(
            world,
            piece(
                "spoil_heap",
                [long, 8.0 + 7.0 * unit(i, 6, 57), wide],
                0,
                i as u32 * 13,
            ),
            v(x, top, z),
            0.0,
        );
        heaps.push((v(x, 0.0, z), long * 0.5, wide * 0.5));
    }
    let mut placed = 0;
    for i in 0..220 {
        if placed >= 70 {
            break;
        }
        let x = 210.0 - 420.0 * unit(i, 8, 58);
        let z = -(edge_r + RIM_BAND + 6.0 + 150.0 * unit(i, 8, 59));
        let p = v(x, 0.0, z);
        let on_heap = heaps.iter().any(|&(c, a, b)| {
            let d = p - c;
            (d.x / (a + 3.0)).powi(2) + (d.z / (b + 3.0)).powi(2) < 1.0
        });
        if on_heap {
            continue;
        }
        let name = if placed == 20 {
            "pale_chapel"
        } else {
            "heap_shack"
        };
        if sizes.has(name) {
            model(
                world,
                name,
                p + v(0.0, top, 0.0),
                unit(i, 8, 60) * PI * 2.0,
                0.9 + 0.25 * unit(i, 8, 61),
            );
            placed += 1;
        }
    }
    houses
}

/// What makes the place lived in: lanterns along every parapet, ward light at the doors of
/// the binding chambers, cut blocks and goods before the workshops, cypresses on the Rest
/// Houses' ledge.
fn dress(world: &mut World, sizes: &Sizes, houses: &[House]) {
    // Lanterns along the edge of every ledge and the Rimwall; one in four is lit.
    if let Some((name, h)) = lantern_of(sizes) {
        for l in 0..FACES {
            let line = face_r(l) + 1.5;
            let n = (perimeter(line) / 11.0).round() as i32;
            let each = perimeter(line) / n as f64;
            for i in 0..n {
                let s = each * (i as f64 + 0.5);
                let (p, normal, _) = edge(line, s, 0.0);
                // The stair heads stay clear.
                if !(p.x.abs() > FLIGHT + 4.0 || p.z.abs() < face_r(l) - 2.0) {
                    continue;
                }
                let at = p + DVec3::Y * ledge_y(l);
                model(world, name, at, inward(normal) + PI, 1.0);
                if i % 4 == 0 {
                    lamp(world, at + DVec3::Y * (h * 0.86), 2800.0, 19.0);
                }
            }
        }
    }
    let goods = ["cask", "crate_empty", "rice_sack", "basket"];
    for (n, h) in houses.iter().enumerate() {
        let n = n as i32;
        let front = h.at - dir(h.normal) * (h.size[2] * 0.5 + 0.9);
        let side = DQuat::from_rotation_y(inward(h.normal)) * DVec3::X;
        match h.name {
            // Amber at the chambers' doors and the firms' windows.
            "binding_chamber" if n % 3 == 0 => {
                glow(world, front + DVec3::Y * 2.4, AMBER, 5200.0, 15.0);
            }
            "firm_house" | "assay_court" => {
                glow(world, front + DVec3::Y * 4.0, AMBER, 9000.0, 20.0);
            }
            "common_hearths" | "wardhouse" => {
                glow(world, front + DVec3::Y * 3.0, CYAN, 7000.0, 20.0);
            }
            "warehouse_q" | "cut_workshop" | "mending_shop" if n % 2 == 0 => {
                let name = if n % 6 == 0 {
                    "stone_blocks"
                } else {
                    goods[hash(n, 2, 62) as usize % goods.len()]
                };
                if sizes.has(name) {
                    model(
                        world,
                        name,
                        front + side * (h.size[0] * 0.3) - dir(h.normal) * 0.8,
                        unit(n, 2, 63) * 6.0,
                        if name == "stone_blocks" { 0.6 } else { 1.0 },
                    );
                }
            }
            "rest_house" if sizes.has("cypress_planter") => {
                model(
                    world,
                    "cypress_planter",
                    front + side * (h.size[0] * 0.42) - dir(h.normal) * 1.2,
                    0.0,
                    0.9,
                );
            }
            _ => {}
        }
    }
}

/// What the households and shops leave on the ledges and the rim before their doors, and
/// the yard walls between neighbours. `VEYRHOLD_BARE` leaves them as they were.
fn street_life(world: &mut World, houses: &[House]) -> usize {
    if std::env::var("VEYRHOLD_BARE").is_ok() {
        return 0;
    }
    let plots: Vec<Plot> = houses
        .iter()
        .map(|h| Plot {
            at: h.at,
            yaw: inward(h.normal),
            size: h.size,
        })
        .collect();
    let clear = |_: DVec3| false;
    let street = Street {
        style: Style::Timber,
        shops: 4,
        lines: 1,
        lane: 0.0,
        clear: &clear,
    };
    let living = Living {
        walls: 55,
        galleries: 45,
        roofs: 55,
        steps: 70,
        cover: Cover::Slate,
        neat: false,
        clear: &clear,
    };
    let placed = city_fill::fronts(world, &plots, &street)
        + city_fill::gaps(world, &plots, &street)
        + the_promenade(world)
        + the_lanes(world);
    let lived = city_fill::lived_in(world, &plots, &living);
    engine::core::log::info!("veyrhold: {lived}");
    placed
}

/// The Rim Market's promenade: what the traders keep between their stalls, a second row
/// across the walk from them, and strings of lanterns over it from post to post.
fn the_promenade(world: &mut World) -> usize {
    let style = Style::Timber;
    let (edge_r, top) = (rim_r(), rim_y());
    let at = |x: f64, back: f64| DVec3::new(x, top, edge_r + back);
    // (The stalls look away from the pit, and the second row back at them.)
    let (out, back) = (inward(0.0) + PI, inward(0.0));
    let mut placed = 0;
    for i in 0..14 {
        let x = 58.0 - 8.9 * i as f64;
        if x.abs() < 15.0 {
            continue;
        }
        let roll = hash(i, 3, 45);
        if (x - 4.45).abs() > 15.0 {
            placed += city_fill::clutter(world, style, at(x - 4.45, 4.9), out, roll);
        }
        // Across the walk: a stall of the kit's own, a cook, or a knot of goods.
        let across = at(x - 2.0, 11.6);
        placed += match roll / 11 % 5 {
            0 | 1 => city_fill::thing(world, style, "stall", [0.0; 3], 0, across, back, roll),
            2 => city_fill::thing(world, style, "cook_stand", [0.0; 3], 0, across, back, roll),
            _ => city_fill::clutter(world, style, across, back, roll / 5),
        };
        if i % 2 == 0 {
            let seed = roll / 3;
            placed += city_fill::strung(
                world,
                style,
                at(x + 4.0, 3.2),
                at(x + 1.0, 13.0),
                false,
                seed,
            );
        }
    }
    placed
}

/// The two lanes behind Sunledge's rows: along the back walls on their pit side what the
/// houses keep there and trees in tubs, and lanterns over the lane from post to post.
fn the_lanes(world: &mut World) -> usize {
    let style = Style::Timber;
    let up = DVec3::Y * rim_y();
    let mut placed = 0;
    for (k, back) in [rim_r() + 23.0, rim_r() + 42.0].into_iter().enumerate() {
        let k = k as i32;
        let (from, to) = (
            s_at(back, Where::West(236.0)) - perimeter(back),
            s_at(back, Where::East(70.0)),
        );
        let each = 7.5;
        for i in 1..((to - from) / each) as i32 {
            let roll = hash(i, k, 46);
            let (p, normal, _) = edge(back, from + each * (i as f64 + 0.3 * unit(i, k, 47)), 0.0);
            // (The rows' houses stand with their backs on the line and look at the pit.)
            let out = inward(normal) + PI;
            let off = |far: f64| p + up + dir(normal) * far;
            placed += match roll % 7 {
                0 | 1 => {
                    city_fill::thing(world, style, "tree_tub", [0.0; 3], 1, off(1.5), out, roll)
                }
                2 => city_fill::thing(world, style, "bench", [0.0; 3], 0, off(0.6), out, roll),
                3 => city_fill::thing(world, style, "woodpile", [0.0; 3], 0, off(0.7), out, roll),
                _ => city_fill::clutter(world, style, off(1.7), out, roll / 7),
            };
            if i % 2 == 0 {
                let washing = roll.is_multiple_of(3);
                placed += city_fill::strung(world, style, off(0.9), off(9.6), washing, roll / 5);
            }
        }
    }
    placed
}

/// The upland round the pit: farms' fields and pastures, with the Overlook, the Tailings and
/// the stone yards left as they are.
fn the_upland(world: &mut World) -> [usize; 2] {
    let v = DVec3::new;
    let r = rim_r() + RIM_BAND;
    let hill = v(HALF, 0.0, 0.0) + dir(312.0) * (rim_r() + 128.0);
    let taken = |p: DVec3| {
        // (How far from the pit's axis, which is a line between the middles of its two ends.)
        let axis = v(p.x.clamp(-HALF, HALF), 0.0, 0.0);
        let far = p.with_y(0.0).distance(axis);
        far < r + 5.0
            || p.with_y(0.0).distance(hill) < 104.0
            || (p.z < 0.0 && p.z > -(r + 200.0) && p.x.abs() < 245.0)
    };
    let land = city_fill::Country {
        middle: v(0.0, rim_y(), 0.0),
        reach: r + 330.0,
        yaw: 0.35,
        tilled: 78,
        trees: &[
            ("spruce", 13.0),
            ("birch", 9.0),
            ("rowan", 6.0),
            ("oak", 11.0),
        ],
        taken: &taken,
    };
    city_fill::country(world, &land)
}

fn build(world: &mut World) {
    let sizes = Sizes::load_sets(world, &[SETS[0], SETS[1], SETS[2], "fetched/city/vantress"]);
    pit(world);
    let mut houses = ledges(world, &sizes);
    deep_court(world, &sizes);
    floor_yard(world, &sizes);
    houses.extend(rim(world, &sizes));
    dress(world, &sizes, &houses);
    let life = street_life(world, &houses);
    engine::core::log::info!("veyrhold: {life} things on the ledges and the rim");
    let [fields, trees] = the_upland(world);
    engine::core::log::info!("veyrhold: {fields} fields and {trees} trees round it");
    crate::city_people::veyrhold::people(world, &houses);
    let town = houses.iter().filter(|h| h.ledge == FACES - 1).count();
    engine::core::log::info!(
        "veyrhold: {} different houses of parts",
        city_fill::designs("oak")
    );
    engine::core::log::info!(
        "veyrhold: {} buildings in the pit, {} on the rim",
        houses.len() - town,
        town
    );
}

/// `--script veyrhold`: the city by day (views 800 on) and at dusk (820 on).
/// `VEYRHOLD_ONLY` picks views by number, `VEYRHOLD_WAIT` the frames each settles,
/// `VEYRHOLD_PARTS` another folder of models, `VEYRHOLD_DAY` and `VEYRHOLD_DUSK` the hours
/// times a hundred.
pub fn city(dir_out: impl Into<PathBuf>) -> ShotScript {
    let v = DVec3::new;
    let env = |name: &str, default: i32| -> i32 {
        std::env::var(name)
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(default)
    };
    let wait = env("VEYRHOLD_WAIT", 30) as u32;
    let day = env("VEYRHOLD_DAY", 1700) as f32 / 100.0;
    let dusk = env("VEYRHOLD_DUSK", 1845) as f32 / 100.0;
    let day_ev = env("VEYRHOLD_EV", 3) as f32 / 10.0;
    let dusk_ev = env("VEYRHOLD_DUSK_EV", 0) as f32 / 10.0;
    let haze = env("VEYRHOLD_HAZE", 30) as f32 * 1e-6;
    let only = std::env::var("VEYRHOLD_ONLY").unwrap_or_default();
    let mut steps = vec![
        Step::Do(Box::new(move |world, editor| {
            viewport_only(world);
            crate::editor::new_scene(world, editor);
            crate::scene_ops::clear_scene(world);
            editor.history.clear();
            editor.selection.clear();
            editor.build.town = "veyrhold".into();
            editor.grid = false;
            editor.icons = false;
            world.resource_mut::<FogSettings>().density = haze;
            if let Some(mut weather) = world.get_resource_mut::<engine::world::WeatherState>() {
                weather.fog = 0.0;
                weather.cloud_cover = 0.0;
            }
            if let Some(mut settings) = world.get_resource_mut::<RenderSettings>() {
                settings.ground_from_view = true;
            }
            build(world);
        })),
        Step::Wait(3),
    ];
    // With people, the world plays for `VEYRHOLD_SETTLE` seconds (240) before the pictures,
    // so they are about their day.
    if crate::city_people::share("VEYRHOLD_PEOPLE") > 0 {
        let away = v(0.0, rim_y() + 3.0, 900.0);
        let settle_s = env("VEYRHOLD_SETTLE", 240) as u32;
        crate::city_people::settle(&mut steps, "veyrhold", day, settle_s, away);
    }
    // On ledge `l` at a place on its edge: `back` metres from the edge, `up` above the ledge.
    let on = |l: i32, w: Where, back: f64, up: f64| {
        let line = face_r(l) + back;
        edge(line, s_at(line, w), 0.0).0 + v(0.0, ledge_y(l) + up, 0.0)
    };
    let heart = v(-18.0, 0.0, 0.0);
    let (rim, top) = (FACES - 1, rim_y());
    // The views: lens, eye, where it looks, frames to settle, and the name.
    let views: Vec<(f32, DVec3, DVec3, u32, &str)> = vec![
        (
            30.0,
            dir(215.0) * 700.0 + v(0.0, 560.0, 0.0),
            v(0.0, 40.0, 0.0),
            wait * 3,
            "veyrhold_from_the_south_west",
        ),
        // As the city's picture has it: from a low ledge over the Deep Court, the broken
        // vessel in its ring of pylons, and the faces climbing to the town on the rim.
        (
            50.0,
            on(0, Where::South(heart.x - 24.0), 1.0, 2.2),
            heart + v(8.0, 21.0, 22.0),
            wait,
            "the_deep_court_from_the_long_wall",
        ),
        (
            58.0,
            heart + v(34.0, 1.8, -30.0),
            heart + v(-6.0, 9.0, 8.0),
            wait,
            "the_proving_floor",
        ),
        (
            58.0,
            on(3, Where::West(250.0), 3.0, 1.8),
            on(3, Where::West(300.0), 9.0, 7.0),
            wait,
            "chainmarket_and_its_lifts",
        ),
        (
            58.0,
            on(5, Where::North(46.0), 2.5, 1.8),
            on(5, Where::North(-36.0), 10.0, 5.0),
            wait,
            "the_first_cut_and_the_great_stair",
        ),
        (
            58.0,
            on(rim, Where::North(56.0), 3.2, 1.8),
            on(rim, Where::North(-40.0), 8.0, 4.0),
            wait,
            "the_rim_market_on_sunledge",
        ),
        (
            62.0,
            on(rim, Where::North(-20.0), 0.8, 3.0),
            v(-34.0, 8.0, -44.0),
            wait,
            "the_quarry_from_the_last_step",
        ),
        (
            30.0,
            v(0.0, 1400.0, -0.5),
            v(0.0, 0.0, 0.0),
            wait * 3,
            "veyrhold_from_above",
        ),
        (
            58.0,
            on(0, Where::East(28.0), 3.0, 1.8),
            on(0, Where::East(78.0), 11.0, 5.0),
            wait,
            "the_long_wall_of_the_binding_yards",
        ),
        (
            58.0,
            on(1, Where::East(104.0), 4.0, 1.8),
            on(1, Where::East(80.0), 16.0, 5.0),
            wait,
            "the_nine_shut_doors",
        ),
        (
            58.0,
            v(-40.0, 1.8, 34.0),
            v(-HALF, 48.0, 0.0) + dir(128.0) * 110.0,
            wait,
            "the_working_face",
        ),
        (
            55.0,
            v(40.0, top + 2.2, -(rim_r() + RIM_BAND + 190.0)),
            v(0.0, top + 6.0, -(rim_r() + 40.0)),
            wait,
            "the_tailings",
        ),
        // Along the lane behind Sunledge's first row, the second row's fronts beside it.
        (
            58.0,
            on(rim, Where::North(50.0), 28.5, 1.8),
            on(rim, Where::North(-40.0), 30.0, 4.0),
            wait,
            "the_lane_behind_sunledge",
        ),
    ];
    for (pass, hour, compensation) in [(0u32, day, day_ev), (1, dusk, dusk_ev)] {
        for (k, &(fov_y_deg, from, to, frames, name)) in views.iter().enumerate() {
            let number = 800 + pass * 20 + k as u32;
            if !only.is_empty() && !only.split(',').any(|n| n.trim().parse() == Ok(number)) {
                continue;
            }
            let far = from.y > 300.0 || from.length() > 600.0;
            let reach = from.distance(to) as f32;
            steps.push(Step::Do(Box::new(move |world, editor| {
                hold_hour(world, hour);
                let usual = RenderSettings::default();
                let mut settings = world.resource_mut::<RenderSettings>();
                settings.ao_radius = if far { 3.0 } else { usual.ao_radius };
                settings.volumetric_fog_range = if far {
                    reach * 1.5
                } else {
                    usual.volumetric_fog_range
                };
                if let Some(mut c) = world.get_mut::<Camera>(editor.camera) {
                    c.projection = Projection::Perspective {
                        fov_y_deg,
                        near: if far {
                            (reach * 0.3).min(from.y as f32 * 0.5).max(0.3)
                        } else {
                            0.3
                        },
                    };
                    c.exposure = Exposure::Auto {
                        min_ev100: -3.0,
                        max_ev100: 18.0,
                        speed: 2.0,
                        compensation,
                    };
                }
            })));
            steps.push(Step::Camera(from, to));
            steps.push(Step::Wait(frames));
            let label = if pass == 0 { "" } else { "_at_dusk" };
            steps.push(Step::Shot(Box::leak(
                format!("{number}_{name}{label}").into_boxed_str(),
            )));
        }
    }
    ShotScript::new(dir_out, steps)
}
