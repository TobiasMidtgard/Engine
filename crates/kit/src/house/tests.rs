use std::collections::HashSet;

use engine_core::math::{Vec3, Vec4};
use engine_render::{Mesh, Vertex};

use super::plan::{Placed, find};
use super::*;

fn house(seed: u32, size: [f32; 3], flags: u32) -> KitPiece {
    KitPiece::new("house", crate::Style::Timber)
        .look("oak")
        .sized(size)
        .seed(seed)
        .flags(flags)
}

fn laid(p: &KitPiece) -> Plan {
    plan(p, &traits(&p.look))
}

/// The three sizes that a street is made of, by themselves and in a row.
fn all() -> Vec<KitPiece> {
    let mut out = Vec::new();
    for seed in 0..60 {
        for size in [[4.6, 6.0, 7.0], [6.0, 9.0, 9.0], [9.5, 12.0, 8.0]] {
            for flags in [0, PARTY_LEFT | PARTY_RIGHT, SHOP | CORNER, HIPPED, FLAT] {
                out.push(house(seed, size, flags));
            }
        }
    }
    out
}

/// The corners of a part's box in the house's frame.
fn corners(p: &Placed) -> Vec<Vec3> {
    let part = find(p.part).unwrap();
    let [w, h, d] = part.size;
    let (z0, z1) = match part.name {
        "dormer" => (-d, 0.0),
        _ if part.round => (-d * 0.5, d * 0.5),
        _ => (0.0, d),
    };
    let mut out = Vec::new();
    for x in [-w * 0.5, w * 0.5] {
        for y in [0.0, h] {
            for z in [z0, z1] {
                out.push(p.axes * Vec3::new(x, y, z) + p.at);
            }
        }
    }
    out
}

#[test]
fn one_number_is_one_house_and_another_is_another() {
    let size = [6.0, 9.0, 9.0];
    let mut seen = HashSet::new();
    for seed in 0..40 {
        let a = laid(&house(seed, size, 0));
        assert_eq!(a.parts, laid(&house(seed, size, 0)).parts, "seed {seed}");
        let which: Vec<&str> = a.parts.iter().map(|p| p.part).collect();
        seen.insert(which);
    }
    assert!(seen.len() > 30, "40 seeds gave only {} houses", seen.len());
}

/// Every wall is covered from the ground to the eaves, once: the parts that are walls add up
/// to its area.
#[test]
fn a_wall_has_no_holes_and_nothing_twice() {
    for p in all() {
        whole(&p);
    }
}

/// So it is in every town's look, the ones without a file too.
#[test]
fn other_towns_walls_are_whole_too() {
    for p in all().into_iter().filter(|p| p.seed % 4 == 0) {
        for look in ["orath", "arena", ""] {
            whole(&p.clone().look(look));
        }
    }
}

fn whole(p: &KitPiece) {
    let plan = laid(p);
    let [w, h, _] = p.size;
    for out in [Vec3::Z, Vec3::NEG_Z] {
        let mut area = 0.0;
        for q in &plan.parts {
            let wall = ["wall", "door", "shop"].contains(&q.part) || q.part.starts_with("window");
            let size = find(q.part).unwrap().size;
            // (A bare wall may stand on its head.)
            let foot = q.at.y.min(q.at.y + q.axes.y_axis.y * size[1]);
            if !wall || q.axes.z_axis.normalize().dot(out) < 0.9 || foot > h - 0.1 {
                continue;
            }
            area += q.axes.x_axis.length() * size[0] * q.axes.y_axis.length() * size[1];
        }
        assert!(
            (area - w * h).abs() < 0.02 * w * h,
            "seed {} {:?} flags {} {:?}: {area} of {} square meters",
            p.seed,
            p.size,
            p.flags,
            p.swaps,
            w * h
        );
    }
}

const FILLS: [Fill; 6] = [
    Fill::Wall,
    Fill::Window,
    Fill::Flowers,
    Fill::Balcony,
    Fill::Door,
    Fill::Shop,
];

fn swap(at: Spot, to: Fill) -> Swap {
    let (kind, variant) = (0, 0);
    Swap {
        at,
        to,
        kind,
        variant,
    }
}

/// Whatever goes into a bay by hand, over a shop or beside one, the wall stays whole and
/// nothing but that bay changes (a shop takes the next one too).
#[test]
fn a_bay_by_hand_changes_nothing_else() {
    for seed in 0..12 {
        for flags in [0, SHOP] {
            let p = house(seed, [9.5, 9.0, 8.0], flags);
            let before = laid(&p);
            for bay in &before.bays {
                for to in FILLS {
                    let mut p = p.clone();
                    p.swaps = vec![swap(bay.spot, to)];
                    whole(&p);
                    let after = laid(&p);
                    let ground = bay.spot.floor == 0;
                    let stands = match to {
                        Fill::Balcony if ground => Fill::Window,
                        Fill::Shop if !ground => Fill::Window,
                        to => to,
                    };
                    assert_eq!(after.fill(bay.spot), stands, "seed {seed} {:?}", bay.spot);
                    // (A shop may take a bay that another shop reached over.)
                    let reach = if to == Fill::Shop { 3 } else { 2 };
                    let elsewhere = |plan: &Plan| {
                        let near = |o: Spot| {
                            (o.side, o.floor) == (bay.spot.side, bay.spot.floor)
                                && o.bay.abs_diff(bay.spot.bay) < reach
                        };
                        let parts = plan.parts.iter();
                        parts
                            .filter(|q| q.part != "post" && !q.of.is_some_and(near))
                            .cloned()
                            .collect::<Vec<_>>()
                    };
                    assert_eq!(elsewhere(&before), elsewhere(&after));
                }
            }
        }
    }
}

/// One swap after another on the same wall, in any order, leaves no hole and no post before a
/// shop's window.
#[test]
fn many_bays_by_hand_leave_a_whole_wall() {
    for seed in 0..200u32 {
        let mut p = house(seed, [9.5, 6.0, 8.0], if seed % 2 == 0 { SHOP } else { 0 });
        let rng = crate::Rng::new(seed + 7);
        for _ in 0..8 {
            let at = Spot {
                side: 0,
                floor: rng.pick(2) as u8,
                bay: rng.pick(5) as u8,
            };
            p.swaps.push(swap(at, FILLS[rng.pick(6)]));
        }
        whole(&p);
        let plan = laid(&p);
        for q in plan.parts.iter().filter(|q| q.part == "shop") {
            let (half, z) = (q.axes.x_axis.length() * 2.0, q.at.z);
            let before = |x: &&Placed| {
                x.part == "post"
                    && x.at.y < 0.1
                    && (x.at.z - z).abs() < 0.3
                    && (x.at.x - q.at.x).abs() < half - 0.3
            };
            assert_eq!(plan.parts.iter().filter(before).count(), 0, "seed {seed}");
        }
    }
}

/// A house keeps what was put in by hand when its scene is saved, and one without says nothing
/// about it.
#[test]
fn what_was_put_in_is_saved() {
    let plain = house(3, [6.0, 6.0, 8.0], 0);
    let text = serde_json::to_string(&plain).unwrap();
    assert!(!text.contains("swaps"));
    let mut p = plain.clone();
    p.swaps = vec![swap(laid(&p).bays[1].spot, Fill::Door)];
    assert_ne!(p.key(), plain.key());
    let text = serde_json::to_string(&p).unwrap();
    assert_eq!(serde_json::from_str::<KitPiece>(&text).unwrap(), p);
}

#[test]
fn every_house_has_one_door_a_roof_and_a_chimney() {
    for p in all() {
        let plan = laid(&p);
        let count = |name: &str| plan.parts.iter().filter(|q| q.part == name).count();
        assert_eq!(count("door"), 1, "seed {} {:?} {}", p.seed, p.size, p.flags);
        if p.flags & FLAT == 0 {
            assert!(count("roof") > 1);
            assert!(count("chimney") > 0);
            assert!(plan.ridge > plan.eaves + 1.0);
        }
        for q in &plan.parts {
            assert!(find(q.part).is_some(), "no part {}", q.part);
            assert!(q.axes.is_finite() && q.at.is_finite());
        }
    }
}

/// The roofs of a street are not of one age: black, brown, bleached, some of them mossy.
#[test]
fn roofs_age_each_in_its_own_way() {
    let ages: Vec<plan::Aged> = (0..60)
        .map(|seed| laid(&house(seed, [6.0, 5.6, 8.0], 0)).aged)
        .collect();
    let dark = |a: &&plan::Aged| a.tint.element_sum() < 2.0;
    let brown = |a: &&plan::Aged| a.tint.x > a.tint.z * 1.3;
    let mossy = |a: &&plan::Aged| a.moss > 0.5;
    for (what, n) in [
        ("dark", ages.iter().filter(dark).count()),
        ("brown", ages.iter().filter(brown).count()),
        ("mossy", ages.iter().filter(mossy).count()),
    ] {
        assert!((5..40).contains(&n), "{n} {what} roofs of 60");
    }
}

/// A dry stone town has flat roofs among its tiled ones, walled round so that one can sit there.
#[test]
fn some_of_a_stone_towns_roofs_are_flat() {
    let mut flat = 0;
    for seed in 0..60 {
        let p = house(seed, [7.0, 6.0, 8.0], PARTY_LEFT).look("orath");
        let plan = laid(&p);
        if plan.roof.is_some() {
            continue;
        }
        flat += 1;
        assert_eq!(plan.ridge, plan.eaves);
        let walls = |s: &&Solid| {
            let up = s.center.y - s.half.y;
            (up - plan.eaves).abs() < 0.01 && s.half.x.max(s.half.z) > 2.0
        };
        assert_eq!(plan.solids.iter().filter(walls).count(), 4, "seed {seed}");
    }
    assert!((12..36).contains(&flat), "{flat} of 60 are flat");
}

/// The height of the roof over a point is where the slates are.
#[test]
fn a_roof_is_as_high_as_it_says() {
    for p in all().iter().filter(|p| p.flags & FLAT == 0) {
        let plan = laid(p);
        let mid = plan.roof_at(0.0, 0.0).unwrap();
        assert!((mid - plan.ridge).abs() < 0.4, "seed {}", p.seed);
        for q in plan.parts.iter().filter(|q| q.part == "roof") {
            let at = q.at + q.axes.y_axis;
            // (What a hip cuts off is not there.)
            if q.cuts.iter().any(|c| c.truncate().dot(at) > c.w) {
                continue;
            }
            let top = plan.roof_at(at.x, at.z).unwrap_or(f32::NAN);
            assert!(
                (top - at.y).abs() < 0.05,
                "seed {} {:?} flags {}: {top} over a slate at {at}",
                p.seed,
                p.size,
                p.flags
            );
        }
    }
}

/// Against a neighbour nothing stands out: no gutter, no eaves, no gable's boards.
#[test]
fn a_house_in_a_row_keeps_to_its_plot() {
    for p in all().iter().filter(|p| p.flags & PARTY_LEFT != 0) {
        let half = p.size[0] * 0.5;
        for q in &laid(p).parts {
            for c in corners(q) {
                assert!(
                    c.x.abs() < half + 0.2,
                    "seed {} {:?}: {} reaches {}",
                    p.seed,
                    p.size,
                    q.part,
                    c.x
                );
            }
        }
    }
}

/// Panels side by side have no corner in common, or a distant house's walls and slopes are
/// drawn as one surface with the wrong pictures on it.
#[test]
fn no_two_parts_share_a_corner() {
    let panel = Mesh {
        vertices: [[-1.0f32, 0.0], [1.0, 0.0], [1.0, 2.0], [-1.0, 2.0]]
            .map(|[x, y]| Vertex {
                position: [x, y, 0.0],
                normal: [0.0, 0.0, 1.0],
                uv: [x, y],
                color: [1.0; 4],
            })
            .to_vec(),
        indices: vec![0, 1, 2, 0, 2, 3],
    };
    let plan = laid(&house(3, [8.0, 8.4, 8.0], 0));
    let roofs: Vec<_> = plan.parts.iter().filter(|p| p.part == "roof").collect();
    assert!(roofs.len() > 8);
    let mut seen: Vec<Vec3> = Vec::new();
    for p in roofs {
        let mut one = Mesh {
            vertices: Vec::new(),
            indices: Vec::new(),
        };
        merge::lay(&panel, p, &plan, &mut one);
        // (A triangle that is cut has its corners to itself.)
        let mut mine: Vec<Vec3> = one.vertices.iter().map(|v| v.position.into()).collect();
        mine.dedup_by(|a, b| a.distance(*b) < 1e-6);
        for a in &mine {
            for b in &seen {
                assert!(a.distance(*b) > 5e-5, "{a} and {b}");
            }
        }
        seen.extend(mine);
    }
}

/// A square cut through its middle is half a square, and what lies along the cut stays.
#[test]
fn a_cut_leaves_what_is_under_the_roof() {
    let v = |x: f32, y: f32| Vertex {
        position: [x, y, 0.0],
        normal: [0.0, 0.0, 1.0],
        uv: [x, y],
        color: [1.0; 4],
    };
    let mesh = Mesh {
        vertices: vec![v(-1.0, 0.0), v(1.0, 0.0), v(1.0, 2.0), v(-1.0, 2.0)],
        indices: vec![0, 1, 2, 0, 2, 3],
    };
    let placed = Placed {
        part: "wall",
        variant: 0,
        skin: 0,
        axes: engine_core::math::Mat3::IDENTITY,
        at: Vec3::ZERO,
        cuts: vec![Vec4::new(0.0, 1.0, 0.0, 1.0)],
        tint: Vec3::ONE,
        lamp: 0,
        of: None,
    };
    let plan = Plan {
        eaves: 100.0,
        ridge: 101.0,
        half: [1.0, 1.0],
        ..Plan::default()
    };
    let mut out = Mesh::default();
    merge::lay(&mesh, &placed, &plan, &mut out);
    let area: f32 = out
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| Vec3::from(out.vertices[i as usize].position));
            (b - a).cross(c - a).z * 0.5
        })
        .sum();
    assert!((area - 2.0).abs() < 1e-3, "{area} square meters are left");
    for v in &out.vertices {
        assert!(v.position[1] < 1.001);
        assert!((v.position[1] - v.uv[1]).abs() < 1e-3, "the picture slid");
    }
}

/// The plain house for where the models are not is a whole house too.
#[test]
fn a_house_without_its_models_is_still_a_house() {
    let p = house(3, [6.0, 9.0, 9.0], 0);
    let b = p.build();
    assert!(b.triangles() > 500);
    assert!(!b.solids.is_empty());
}

/// `HOUSES_OUT=<folder>` writes merged houses to look at without a graphics card, one `.bin`
/// each (`HOUSES` "seed width eaves depth flags; ..."), out of `HOUSES_LOOK` ("oak").
#[test]
fn merged_houses_to_look_at() {
    let Ok(folder) = std::env::var("HOUSES_OUT") else {
        return;
    };
    let name = std::env::var("HOUSES_LOOK").unwrap_or_else(|_| "oak".into());
    let which = std::env::var("HOUSES").unwrap_or_else(|_| "1 6 9 9 0".into());
    let mut app = engine_core::app::App::new();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    app.add_plugins(engine_assets::AssetPlugin {
        hot_reload: false,
        root: Some(root),
    });
    app.add_plugins(engine_render::RenderPlugin);
    let file = format!("fetched/city/house/{name}.glb");
    engine_assets::load_now(&mut app.world, &file).unwrap();
    let scenes = app.world.resource::<Assets<engine_render::GltfScene>>();
    let meshes = app.world.resource::<Assets<Mesh>>();
    let scene = scenes.get(scenes.by_key(&file).unwrap()).unwrap();
    let look = look::read(scene, &file, meshes);
    std::fs::create_dir_all(&folder).unwrap();
    for (i, one) in which.split(';').enumerate() {
        let n: Vec<f32> = one.split_whitespace().map(|s| s.parse().unwrap()).collect();
        let p = house(n[0] as u32, [n[1], n[2], n[3]], n[4] as u32).look(&name);
        let merged = merge::merge(&laid(&p), &look);
        let mut bytes: Vec<u8> = Vec::new();
        for mesh in [&merged.body, &merged.lamps[0], &merged.lamps[1]] {
            bytes.extend((mesh.vertices.len() as u32).to_le_bytes());
            bytes.extend((mesh.indices.len() as u32).to_le_bytes());
            for v in &mesh.vertices {
                let all = v
                    .position
                    .iter()
                    .chain(&v.normal)
                    .chain(&v.uv)
                    .chain(&v.color);
                all.for_each(|c| bytes.extend(c.to_le_bytes()));
            }
            mesh.indices
                .iter()
                .for_each(|i| bytes.extend(i.to_le_bytes()));
        }
        println!(
            "house {i}: {} triangles, {} vertices",
            merged.body.indices.len() / 3,
            merged.body.vertices.len()
        );
        std::fs::write(format!("{folder}/{i}.bin"), bytes).unwrap();
    }
}

/// A set may have its shop's front in one kind of wall only, and a window low in the wall of
/// every kind. The window is half as wide: with it in the front's place half a wall was open.
#[test]
fn a_shop_front_fills_its_two_bays_in_any_wall() {
    let one = |kind| (kind, std::sync::Arc::new(Mesh::default()));
    let mut look = look::Look::default();
    look.parts.insert("wall".into(), vec![one(0), one(1)]);
    let low = vec![one(0), one(1)];
    look.parts.insert("window_low".into(), low.clone());

    // No front at all: the window, as wide as the front is.
    let mesh = look.part("shop", 1, 0).unwrap();
    assert!(std::sync::Arc::ptr_eq(mesh, &low[1].1));
    assert_eq!(look.stretch("shop"), 2.0);

    let front = one(0);
    look.parts.insert("shop".into(), vec![front.clone()]);
    for kind in 0..2 {
        let mesh = look.part("shop", kind, 0).unwrap();
        assert!(std::sync::Arc::ptr_eq(mesh, &front.1), "wall {kind}");
    }
    assert_eq!(look.stretch("shop"), 1.0);
    // What is as wide as what it serves for still does, in its own kind of wall.
    let mesh = look.part("window", 1, 0).unwrap();
    assert!(std::sync::Arc::ptr_eq(mesh, &low[1].1));
    assert_eq!(look.stretch("window"), 1.0);
}
