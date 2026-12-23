//! Homes in the Valley (G16; the rules in `engine_rpg::homes`): the old paddock behind the
//! farmhouse, bought from Ostrow, raised a stage at a time and furnished.
//!
//! * **The plot**: the stones of an old footing in the grass and a sign by them. E on the sign
//!   opens the plans (`rpg_home`): the price and Buy; once it is yours, each stage of the
//!   house, what it takes and what you carry, and Build; once it stands, what you can put in
//!   it and Buy. Bought, the corners are staked and a builder's pile of timber, stone and
//!   thatch waits by it.
//! * **The house**: a cottage of the village (the showcase's cottage kit, in its materials)
//!   raised as the stages are built: the stone plinth and a plank floor, then the oak frame
//!   and plastered walls with their door and windows (a ladder against them), then the thatch
//!   and a ceiling (a room now), then the door on its hinges, the hearth with its fire and the
//!   chimney. The game's own walls stand inside the shell, solid, with the same holes.
//! * **What goes in it** (each upgrade's `adds`): a bed of your own (sleep and wake rested,
//!   the game saves), a chest nobody else opens (kept in saves), an herb table to brew at, a
//!   cooking hearth to cook at, a weapon rack, a lock and bar on the door (your key opens it;
//!   it bars itself when you go off) and a garden bed of herbs by the door that grows back.
//!
//! What stands follows the player's [`Homes`]: a load puts back what was built, a load from
//! before it takes it down again. Things a save keeps (the chest, the garden, the door) are
//! matched to what the save spawned for them by their [`PersistentId`].

use std::collections::{BTreeMap, BTreeSet};

use bevy_ecs::message::{MessageCursor, Messages};
use bevy_ecs::resource::IsResource;
use engine::prelude::*;
use engine::render::MaterialPreset;
use engine::world::interact::{Interact, Interactable};
use engine::world::interior::PortalKind;
use engine::world::{PersistentId, Saved};
use engine_fire::rooms::{FireRoom, Lining};
use engine_rpg::craft::{Gatherable, Station, Tier};
use engine_rpg::homes::Homes;
use engine_rpg::thievery::Lock;
use engine_rpg::{ItemContainer, RpgRecords};
use engine_ui::color::Color;
use engine_ui::el::El;
use engine_ui::input::UiEvent;
use engine_ui::kit::meridian::{self, Colors};
use engine_ui::node::Screen;
use engine_ui::screens::{self, ScreenRegistry};
use engine_ui::style::{Align, Pick};
use engine_ui::toast::{self, ToastKind};
use engine_ui::widgets;
use serde_json::{Value, json};
use showcase::cottage::{self, CottageLook, Face, FixedOpening, HouseMeshes, HouseSpec, Part};

use crate::Phase;
use crate::builder::{Builder, boards, stone, timber};
use crate::craft::HerbLook;
use crate::flow::hero;
use crate::stage::{Site, mat, stage_id};
use crate::standing::{display, heading, line, small};

/// The plans screen's key.
pub const HOME_SCREEN: &str = "rpg_home";
/// The home this plot is (its `home` record).
pub const HOME: &str = "old_paddock";
/// The plot's middle, the farm's frame: behind the farmhouse, past the yard's back fence (the
/// house's door toward the farm, +Z).
pub const PLOT: DVec3 = DVec3::new(-4.0, 0.0, -24.0);
/// What the plot covers (x, z half sizes): the house, its garden, the pile and the sign.
pub const PLOT_HALF: [f64; 2] = [7.5, 5.5];
/// The house's walls: middles at ±x, ±z (from its middle), height, thickness.
const HX: f64 = 3.2;
const HZ: f64 = 2.3;
const HOUSE_H: f64 = 2.7;
const HOUSE_T: f64 = 0.4;
/// Its door in the front wall (x from, to; up to), and windows (x from, to; sill, head).
const DOOR: [f64; 3] = [-1.9, -0.9, 2.05];
const WINDOW_FRONT: [f64; 4] = [0.9, 1.9, 1.0, 1.95];
const WINDOW_BACK: [f64; 4] = [-1.9, -0.9, 1.0, 1.95];
const WINDOW_RIGHT: [f64; 4] = [-0.5, 0.5, 1.0, 1.95];
/// Where the chimney goes up (x, z), over the hearth in the back right corner.
const FLUE: [f64; 2] = [2.0, -1.85];
/// The room's name (the interiors).
const ROOM: &str = "old_paddock.house";
/// The sign, the plot's frame.
const SIGN: [f64; 2] = [-1.0, 4.4];
const SIGN_NAME: &str = "old paddock sign";
const DOOR_NAME: &str = "old paddock door";
const CHEST_NAME: &str = "old paddock chest";
/// How far off the player must be for the door to bar itself (m).
const BARS_AT: f64 = 30.0;
/// What the stages raise of the shell: the plinth to here (m).
const PLINTH_TOP: f32 = 0.5;

fn turf() -> StandardMaterial {
    mat(MaterialPreset::ForestSoil, [0.42, 0.33, 0.24])
}

fn mossy() -> StandardMaterial {
    mat(MaterialPreset::Cobblestone, [0.52, 0.54, 0.47])
}

fn straw() -> StandardMaterial {
    mat(MaterialPreset::Plaster, [0.8, 0.68, 0.38]).with_roughness(0.95)
}

fn wool() -> StandardMaterial {
    mat(MaterialPreset::Plaster, [0.46, 0.18, 0.12]).with_roughness(0.97)
}

fn linen() -> StandardMaterial {
    mat(MaterialPreset::Plaster, [0.86, 0.82, 0.72]).with_roughness(0.95)
}

fn iron() -> StandardMaterial {
    StandardMaterial::hex(0x2b2723)
        .with_metallic(0.85)
        .with_roughness(0.5)
}

fn plaster() -> StandardMaterial {
    mat(MaterialPreset::Plaster, [0.92, 0.88, 0.8])
}

// --------------------------------------------------------------------------- the shell

/// The house's cottage: thatched, its door and windows where the game's walls have them, the
/// chimney over the hearth.
pub fn shell_spec() -> HouseSpec {
    let inner = Vec2::new((2.0 * HX - HOUSE_T) as f32, (2.0 * HZ - HOUSE_T) as f32);
    let mut s = cottage::plan(0x01d_9add, inner, HOUSE_T as f32, HOUSE_H as f32, true);
    s.door_leaf = false;
    s.glass = false;
    s.shutters = true;
    s.flower_boxes = 0.0;
    s.chimney_xz = Some(Vec2::new(FLUE[0] as f32, FLUE[1] as f32));
    s.no_window = vec![(Vec2::new(FLUE[0] as f32, -HZ as f32), 1.2)];
    let o = |face, [a, b, y0, y1]: [f64; 4], door| FixedOpening {
        face,
        along: (a as f32, b as f32),
        y: (y0 as f32, y1 as f32),
        door,
        bare: false,
    };
    s.fixed = vec![
        o(Face::Front, [DOOR[0], DOOR[1], 0.0, DOOR[2]], true),
        o(Face::Front, WINDOW_FRONT, false),
        o(Face::Back, WINDOW_BACK, false),
        o(Face::Right, WINDOW_RIGHT, false),
    ];
    s
}

/// The shell's meshes, made once.
#[derive(Resource)]
struct Shell(HouseMeshes);

/// A mesh's triangles that `keep` (lowest y, highest y) keeps, if any.
fn clip(mesh: &Mesh, keep: impl Fn(f32, f32) -> bool) -> Option<Mesh> {
    let mut indices = Vec::new();
    for t in mesh.indices.as_chunks::<3>().0 {
        let ys = [0, 1, 2].map(|k| mesh.vertices[t[k] as usize].position[1]);
        let lo = ys[0].min(ys[1]).min(ys[2]);
        let hi = ys[0].max(ys[1]).max(ys[2]);
        if keep(lo, hi) {
            indices.extend_from_slice(t);
        }
    }
    (!indices.is_empty()).then(|| Mesh::new(mesh.vertices.clone(), indices))
}

/// What stage `n` raises of the shell: 1 the plinth; 2 the frame, plaster, windows and sills;
/// 3 the thatch; 4 the chimney and the ironwork.
pub fn stage_parts(shell: &HouseMeshes, n: usize) -> Vec<(Part, Mesh)> {
    let eaves = HOUSE_H as f32 + 0.1;
    shell
        .parts
        .iter()
        .filter_map(|(p, m)| {
            let part = match (n, *p) {
                (1, Part::Stone) => clip(m, |_, hi| hi <= PLINTH_TOP),
                (2, Part::Stone) => clip(m, |_, hi| hi > PLINTH_TOP && hi <= eaves),
                (2, Part::Timber | Part::Plaster | Part::Paint | Part::Glass) => Some(m.clone()),
                (3, Part::Thatch | Part::Roof) => Some(m.clone()),
                (4, Part::Stone) => clip(m, |_, hi| hi > eaves),
                (4, Part::Brick | Part::Iron | Part::Plants) => Some(m.clone()),
                _ => None,
            }?;
            Some((*p, part))
        })
        .collect()
}

fn look() -> CottageLook {
    CottageLook {
        plaster: 1,
        timber: 2,
        roof: 0,
        slate: false,
    }
}

// --------------------------------------------------------------------------- what stands

/// What of the plot is standing: each group's entities, by its key.
#[derive(Resource, Debug, Default)]
pub struct Raised {
    pub groups: BTreeMap<String, Vec<Entity>>,
}

/// Where the house sits on the ground: its floor at the highest ground under its footing
/// (world y), and how far the ground falls below that at the footing's lowest corner (the
/// stone the footing shows on that side).
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct PlotSeat {
    pub y: f64,
    pub sink: f64,
}

/// How many frames the plot waits for the Valley's ground before it builds on the site's own
/// height.
const SEAT_WAIT: u32 = 600;

/// The ground's height at world (x, z), where there is ground to ask.
fn ground_at(world: &World, x: f64, z: f64) -> Option<f64> {
    world
        .get_resource::<engine::world::Ground>()
        .and_then(|g| g.0.height(DVec3::new(x, 1000.0, z)))
}

/// Seats the plot the first time the ground answers under it (the Valley's landscape is the
/// ground from the start): none while it waits. Off the Valley, or with no answer there after
/// [`SEAT_WAIT`] frames, on the site's own height.
fn seat(world: &mut World, site: Site, frames: u32) -> Option<PlotSeat> {
    if let Some(s) = world.get_resource::<PlotSeat>() {
        return Some(*s);
    }
    let o = site.at(PLOT);
    let hs: Vec<f64> = [
        (0.0, 0.0),
        (-1.0, -1.0),
        (1.0, -1.0),
        (-1.0, 1.0),
        (1.0, 1.0),
    ]
    .into_iter()
    .filter_map(|(sx, sz)| ground_at(world, o.x + sx * (HX + 0.2), o.z + sz * (HZ + 0.2)))
    .collect();
    let s = match (
        hs.iter().copied().reduce(f64::max),
        hs.iter().copied().reduce(f64::min),
    ) {
        (Some(hi), Some(lo)) => PlotSeat {
            y: hi,
            sink: hi - lo,
        },
        _ if site.valley && frames < SEAT_WAIT => return None,
        _ => PlotSeat { y: o.y, sink: 0.0 },
    };
    world.insert_resource(s);
    Some(s)
}

/// Lets what a group put up outside the house down onto the ground where it stands (the
/// plot is seated at the house's highest ground; the sign, the ruin's stones, the stakes, the
/// pile, the ladder's foot and the garden stand on the ground round it). The house and what
/// is in it stay on its floor.
fn settle(world: &mut World, made: &[Entity], o: DVec3, key: &str) {
    let all = matches!(
        key,
        "sign" | "ruin" | "stakes" | "pile" | "ladder" | "sign:look" | "ruin:look" | "pile:look"
    );
    if !all && !key.starts_with("up:") {
        return;
    }
    for &e in made {
        if world.get::<ChildOf>(e).is_some() {
            continue;
        }
        let Some(p) = world.get::<Transform>(e).map(|t| t.translation) else {
            continue;
        };
        let l = p - o;
        if !all && l.x.abs() < HX + 0.3 && l.z.abs() < HZ + 0.3 {
            continue;
        }
        let Some(h) = ground_at(world, p.x, p.z) else {
            continue;
        };
        let dy = h - o.y;
        if dy.abs() > 1e-4
            && let Some(mut t) = world.get_mut::<Transform>(e)
        {
            t.translation.y += dy;
        }
    }
}

/// What should stand for this much built (`owned` none: not bought), out of `total` stages.
pub fn wanted(
    owned: Option<&engine_rpg::homes::Owned>,
    total: usize,
    kit: bool,
) -> BTreeSet<String> {
    let mut w: BTreeSet<String> = BTreeSet::new();
    w.insert("sign".into());
    let built = owned.map_or(0, |o| o.built);
    if built == 0 {
        w.insert("ruin".into());
    }
    if owned.is_some() && built == 0 {
        w.insert("stakes".into());
    }
    if owned.is_some() && built < total {
        w.insert("pile".into());
    }
    for s in 1..=built.min(4) {
        w.insert(format!("stage{s}"));
        if kit {
            w.insert(format!("shell{s}"));
        }
    }
    if built == 3 {
        w.insert("doorway".into());
    }
    if (2..=3).contains(&built) {
        w.insert("ladder".into());
    }
    if let Some(o) = owned
        && built >= total
    {
        for u in &o.upgrades {
            w.insert(format!("up:{u}"));
        }
    }
    // Once the village's kit is made, the plot's things are drawn in its materials (each look
    // after its group: "sign" sorts before "sign:look").
    if kit {
        for g in ["sign", "ruin", "pile"] {
            if w.contains(g) {
                w.insert(format!("{g}:look"));
            }
        }
    }
    w
}

/// Raises and takes down what the player's [`Homes`] says stands (`Update`, every few frames).
pub fn raise(world: &mut World, mut every: Local<u32>) {
    *every += 1;
    if *every % 6 != 1 {
        return;
    }
    let Some(site) = world.get_resource::<Site>().copied() else {
        return;
    };
    let Some(def) = world
        .get_resource::<RpgRecords>()
        .and_then(|r| r.homes.get(HOME).cloned())
    else {
        return;
    };
    let Some(at) = seat(world, site, *every) else {
        return;
    };
    let owned = hero(world)
        .and_then(|h| world.get::<Homes>(h))
        .and_then(|h| h.owned.get(HOME).cloned());
    let kit = world.contains_resource::<cottage::VillageKit>();
    let want = wanted(owned.as_ref(), def.stages.len(), kit);
    world.init_resource::<Raised>();
    let have: BTreeSet<String> = world.resource::<Raised>().groups.keys().cloned().collect();
    for gone in have.difference(&want) {
        take_down(world, gone);
    }
    for key in want.difference(&have) {
        put_up(world, site, at, key);
    }
}

fn take_down(world: &mut World, key: &str) {
    let Some(es) = world.resource_mut::<Raised>().groups.remove(key) else {
        return;
    };
    for e in es {
        if world.get_entity(e).is_ok() {
            world.despawn(e);
        }
    }
    if key == "up:lock_and_bar"
        && let Some(door) = by_id(world, stage_id(DOOR_NAME))
    {
        world.entity_mut(door).remove::<Lock>();
        if let Some(mut h) = world.get_mut::<crate::doors::Hinged>(door) {
            h.locked = false;
        }
    }
}

/// Every entity but the resources' (which are entities too: building may make one, and a
/// group must never take one down with it).
fn things(world: &mut World) -> BTreeSet<Entity> {
    world
        .query_filtered::<Entity, Without<IsResource>>()
        .iter(world)
        .collect()
}

/// The entity with this persistent id, if any.
fn by_id(world: &mut World, id: PersistentId) -> Option<Entity> {
    let mut q = world.query::<(Entity, &PersistentId)>();
    q.iter(world).find(|(_, p)| **p == id).map(|(e, _)| e)
}

/// Everything with a persistent id that no group raised (what a load spawned for something
/// not yet standing), by id.
fn strays(world: &mut World) -> BTreeMap<u64, Entity> {
    let raised: BTreeSet<Entity> = world
        .resource::<Raised>()
        .groups
        .values()
        .flatten()
        .copied()
        .collect();
    let mut q = world.query::<(Entity, &PersistentId)>();
    q.iter(world)
        .filter(|(e, _)| !raised.contains(e))
        .map(|(e, p)| (p.0, e))
        .collect()
}

fn put_up(world: &mut World, site: Site, at: PlotSeat, key: &str) {
    let strays = strays(world);
    let existing = things(world);
    let p = prep(world, key, at.sink);
    let mut o = site.at(PLOT);
    o.y = at.y;
    let mut queue = bevy_ecs::world::CommandQueue::default();
    {
        let mut commands = Commands::new(&mut queue, world);
        let mut b = Builder::at(&mut commands, o);
        build_group(&mut b, key, &p);
    }
    queue.apply(world);
    // The shell's meshes need the village's materials and the mesh store.
    if let Some(n) = key
        .strip_prefix("shell")
        .and_then(|n| n.parse::<usize>().ok())
    {
        spawn_shell(world, o, n);
    }
    if let Some(g) = key.strip_suffix(":look") {
        dress(world, o, g);
    }
    let made: Vec<Entity> = things(world).difference(&existing).copied().collect();
    settle(world, &made, o, key);
    // What a load spawned for these (the chest's contents, the garden's last picking, the
    // door's lock) goes onto what now stands, and the stand-in goes.
    for &e in &made {
        let Some(id) = world.get::<PersistentId>(e).copied() else {
            continue;
        };
        let Some(&stray) = strays.get(&id.0) else {
            continue;
        };
        if stray == e || world.get_entity(stray).is_err() {
            continue;
        }
        if let Some(c) = world.get::<ItemContainer>(stray).cloned() {
            world.entity_mut(e).insert(c);
        }
        if let Some(g) = world.get::<Gatherable>(stray).cloned() {
            world.entity_mut(e).insert(g);
        }
        if let Some(l) = world.get::<Lock>(stray).cloned() {
            world.entity_mut(e).insert(l);
        }
        world.despawn(stray);
        // The stand-in held the id in the saves' index (the first of two keeps it); now it is
        // this one's.
        world.entity_mut(e).insert(id);
    }
    if key == "up:lock_and_bar" {
        fit_lock(world);
    }
    world
        .resource_mut::<Raised>()
        .groups
        .insert(key.to_string(), made);
}

/// What a group's building needs from the world, read before it builds.
struct Prep {
    /// The shell's openings in the house's frame: (door, middle, outward normal, half size).
    openings: Vec<(bool, Vec3, Vec3, Vec2)>,
    /// The chimney's top, the house's frame.
    flue: DVec3,
    /// An upgrade's `adds`.
    adds: String,
    herbs: [(&'static str, f32); 2],
    /// How far the ground falls below the floor at the footing's lowest corner.
    sink: f64,
}

fn prep(world: &mut World, key: &str, sink: f64) -> Prep {
    if !world.contains_resource::<Shell>() {
        world.insert_resource(Shell(cottage::house(&shell_spec(), false)));
    }
    let shell = &world.resource::<Shell>().0;
    let openings = shell
        .openings
        .iter()
        .map(|o| (o.door, o.center, o.normal, o.half))
        .collect();
    let flue = shell.chimney_top.as_dvec3();
    let adds = key
        .strip_prefix("up:")
        .and_then(|id| {
            world
                .resource::<RpgRecords>()
                .home_upgrades
                .get(id)
                .map(|u| u.adds.clone())
        })
        .unwrap_or_default();
    Prep {
        openings,
        flue,
        adds,
        herbs: herb_species(world),
        sink,
    }
}

fn spawn_shell(world: &mut World, o: DVec3, n: usize) {
    if !world.contains_resource::<Shell>() {
        world.insert_resource(Shell(cottage::house(&shell_spec(), false)));
    }
    let Some(kit) = world.get_resource::<cottage::VillageKit>().cloned() else {
        return;
    };
    let parts = stage_parts(&world.resource::<Shell>().0, n);
    let look = look();
    for (part, mesh) in parts {
        let handle = world.resource_mut::<Assets<Mesh>>().add(mesh);
        let mut r = MeshRenderer::new(handle, look.material(&kit, part));
        if part == Part::Plants {
            r = r.without_shadows();
        }
        world.spawn((
            Name::new(format!("old paddock shell {n}")),
            Transform::from_translation(o),
            r,
        ));
    }
}

/// What a group's look draws over, by name: these keep their solids, the sign its use point.
fn drawn_over(g: &str) -> &'static [&'static str] {
    match g {
        "sign" => &[
            "old paddock sign post",
            SIGN_NAME,
            "old paddock sign writing",
        ],
        "ruin" => &["old paddock footing stone"],
        "pile" => &[
            "old paddock bearer",
            "old paddock timber",
            "old paddock stone heap",
            "old paddock thatch bundle",
            "old paddock nail keg",
        ],
        _ => &[],
    }
}

/// Draws group `g`'s things in the village kit's materials, each piece on its own spot (so
/// [`settle`] lets each down onto the ground under it), and hides the stand-in shapes: the
/// sign as a fingerpost's post with a lettered board, the old footing in field stones, the
/// builder's pile as a stack of sawn timber, a heap of rough stone, tied reed bundles and a
/// keg.
fn dress(world: &mut World, o: DVec3, g: &str) {
    use showcase::outbuilding::{self as ob, Kit};
    use showcase::{tradekit as tk, waykit as wk};
    use std::f32::consts::{FRAC_PI_2, PI};
    let Some(kit) = world.get_resource::<cottage::VillageKit>().cloned() else {
        return;
    };
    let over = drawn_over(g);
    let base: Vec<Entity> = world
        .resource::<Raised>()
        .groups
        .get(g)
        .cloned()
        .unwrap_or_default();
    for e in base {
        if world
            .get::<Name>(e)
            .is_some_and(|n| over.contains(&n.as_str()))
        {
            world.entity_mut(e).remove::<MeshRenderer>();
        }
    }
    let mut pieces: Vec<(Vec3, f32, Kit)> = Vec::new();
    let mut piece = |at: Vec3, yaw: f32, draw: &dyn Fn(&mut Kit)| {
        let mut k = Kit::new();
        draw(&mut k);
        pieces.push((at, yaw, k));
    };
    match g {
        "sign" => {
            let [x, z] = SIGN;
            piece(Vec3::new(x as f32, 0.0, z as f32), 0.0, &|k| {
                wk::plot_sign(k, 1.75, 0.96, 0x0bad_d0c0)
            });
        }
        "ruin" => {
            // Dry-stone courses, broken down to a ragged knee height, the old doorway a gap in
            // the front and the walls fallen in here and there.
            let (lx, lz) = ((2.0 * HX + 0.4) as f32, (2.0 * HZ - 0.4) as f32);
            let door = [DOOR[0] as f32, DOOR[1] as f32];
            let sides: [(Vec3, f32, f32, Vec<[f32; 2]>); 4] = [
                (
                    Vec3::new(0.0, 0.0, HZ as f32),
                    0.0,
                    lx,
                    vec![door, [1.4, 2.1]],
                ),
                (Vec3::new(0.0, 0.0, -HZ as f32), PI, lx, vec![[-1.8, -1.0]]),
                (
                    Vec3::new(-HX as f32, 0.0, 0.0),
                    FRAC_PI_2,
                    lz,
                    vec![[-0.3, 0.4]],
                ),
                (Vec3::new(HX as f32, 0.0, 0.0), -FRAC_PI_2, lz, vec![]),
            ];
            for (n, (at, yaw, len, gaps)) in sides.into_iter().enumerate() {
                piece(at, yaw, &|k| {
                    let mut w = ob::RubbleWall::new(len, 0.4, 0.36, 0x0bad_1000 + n as u64);
                    w.dry = true;
                    w.ragged = 0.26;
                    w.ends = [true, true];
                    // A yaw turns the wall's +X; gaps are given along the house's x or z.
                    let flip = if n == 1 || n == 2 { -1.0 } else { 1.0 };
                    w.holes = gaps
                        .iter()
                        .map(|g| {
                            let (a, b) = (g[0] * flip, g[1] * flip);
                            [a.min(b), a.max(b), -0.3, 1.0]
                        })
                        .collect();
                    ob::rubble_wall(k, &w);
                });
            }
        }
        "pile" => {
            piece(Vec3::new(-5.9, 0.0, 0.8), 0.0, &|k| {
                tk::timber_stack(k, 2.2, 4, 0x0bad_2000)
            });
            piece(Vec3::new(-5.6, 0.0, -2.0), 0.0, &|k| {
                for (i, (dx, dz, y)) in HEAP.into_iter().enumerate() {
                    let s = 0.36 + (i as f32 % 3.0) * 0.03;
                    ob::stone_block(
                        k,
                        Vec3::new(dx, y + 0.13, dz),
                        Vec3::new(s * 0.5, 0.13, s * 0.4),
                        0x0bad_2100 + i as u64,
                    );
                }
            });
            for i in 0..5 {
                let x = -6.4 + i as f32 * 0.42;
                let yaw = if i % 2 == 0 { FRAC_PI_2 } else { -FRAC_PI_2 };
                piece(Vec3::new(x, 0.02, 3.3), yaw, &|k| {
                    tk::thatch_bundle(k, 1.3, 0.2, 0x0bad_2200 + i as u64)
                });
            }
            piece(Vec3::new(-4.6, 0.0, 2.6), 0.4, &|k| {
                tk::keg(k, 0.2, 0.5, 0x0bad_2300)
            });
        }
        _ => {}
    }
    let look = CottageLook {
        timber: showcase::waykit::WEATHERED,
        ..CottageLook::default()
    };
    for (at, yaw, k) in pieces {
        let tf = Transform::from_translation(o + at.as_dvec3())
            .with_rotation(Quat::from_rotation_y(yaw));
        for (part, mesh) in k.finish() {
            let handle = world.resource_mut::<Assets<Mesh>>().add(mesh);
            world.spawn((
                Name::new(format!("old paddock {g} look")),
                tf,
                MeshRenderer::new(handle, look.material(&kit, part)),
            ));
        }
    }
}

/// The stone heap's stones (x, z off its middle, bottom).
const HEAP: [(f32, f32, f32); 8] = [
    (0.0, 0.0, 0.0),
    (0.42, 0.05, 0.0),
    (-0.4, 0.1, 0.0),
    (0.05, 0.42, 0.0),
    (0.02, -0.4, 0.0),
    (0.2, 0.15, 0.26),
    (-0.18, 0.12, 0.26),
    (0.0, -0.1, 0.52),
];

/// The old footing's stones: (x, z, along x, length, height), the gaps left out.
fn ruin_stones() -> Vec<(f64, f64, bool, f64, f64)> {
    let mut out = Vec::new();
    let mut n = 0u32;
    let mut put = |x: f64, z: f64, along_x: bool| {
        n += 1;
        let r = ((f64::from(n) * 12.9898).sin() * 43_758.545).fract().abs();
        if r >= 0.22 {
            out.push((x, z, along_x, 0.45 + r * 0.3, 0.14 + r * 0.14));
        }
    };
    let mut x = -HX;
    while x <= HX + 1e-6 {
        put(x, -HZ, true);
        put(x, HZ, true);
        x += 0.8;
    }
    let mut z = -HZ + 0.8;
    while z < HZ - 0.4 {
        put(-HX, z, false);
        put(HX, z, false);
        z += 0.8;
    }
    out
}

/// The Valley's meadow grows back over the plot, grazed short (`Update`, once): it was the
/// farm's paddock, cleared to bare earth with the other games' footprints. The house's
/// footing and a strip round it stay bare, so no blade comes up through the floor.
fn graze(world: &mut World, mut done: Local<bool>) {
    if *done {
        return;
    }
    let Some(site) = world.get_resource::<Site>().copied() else {
        return;
    };
    if !site.valley {
        *done = true;
        return;
    }
    let o = site.at(PLOT);
    let mut q = world.query_filtered::<&mut engine::render::GrassField, With<showcase::Meadow>>();
    let Some(mut field) = q.iter_mut(world).next() else {
        return;
    };
    *done = true;
    let [nx, nz] = field.resolution.map(|r| r as usize);
    if nx < 2 || nz < 2 || field.density.len() != nx * nz {
        return;
    }
    let [sx, sz] = field.size.map(f64::from);
    let index = |w: f64, size: f64, n: usize| ((w / size + 0.5) * (n - 1) as f64).round() as i64;
    let [hx, hz] = PLOT_HALF;
    let edge = 1.5;
    for j in index(o.z - hz, sz, nz).max(0)..=index(o.z + hz, sz, nz).min(nz as i64 - 1) {
        for i in index(o.x - hx, sx, nx).max(0)..=index(o.x + hx, sx, nx).min(nx as i64 - 1) {
            let x = (i as f64 / (nx - 1) as f64 - 0.5) * sx - o.x;
            let z = (j as f64 / (nz - 1) as f64 - 0.5) * sz - o.z;
            if x.abs() < HX + 0.9 && z.abs() < HZ + 0.9 {
                continue;
            }
            let to_edge = (hx - x.abs()).min(hz - z.abs()).max(0.0);
            let t = (1.0 - to_edge / edge).clamp(0.0, 1.0) as f32;
            let k = j as usize * nx + i as usize;
            field.density[k] = field.density[k].max(0.3 + 0.3 * t);
        }
    }
}

/// The holes in a wall whose outward normal is `n`: along the wall (x for the front and back,
/// z for the sides) and up.
fn holes(openings: &[(bool, Vec3, Vec3, Vec2)], n: Vec3) -> Vec<[f64; 4]> {
    openings
        .iter()
        .filter(|(_, _, normal, _)| normal.dot(n) > 0.9)
        .map(|(_, c, _, h)| {
            let along = if n.z.abs() > 0.5 { c.x } else { c.z };
            [
                f64::from(along - h.x),
                f64::from(along + h.x),
                f64::from(c.y - h.y).max(0.0),
                f64::from(c.y + h.y),
            ]
        })
        .collect()
}

fn build_group(b: &mut Builder, key: &str, p: &Prep) {
    match key {
        "sign" => sign(b),
        "ruin" => ruin(b),
        "stakes" => stakes(b),
        "pile" => pile(b),
        "ladder" => ladder(b),
        "stage1" => footings(b, p.sink),
        "stage2" => walls(b, &p.openings),
        "stage3" => roofed(b, &p.openings),
        "doorway" => {
            b.portal(
                "old paddock doorway",
                [(DOOR[0] + DOOR[1]) * 0.5, DOOR[2] * 0.5, HZ],
                0.0,
                false,
                [((DOOR[1] - DOOR[0]) * 0.5) as f32, (DOOR[2] * 0.5) as f32],
                PortalKind::Door,
                1.0,
                (ROOM, ""),
            );
        }
        "stage4" => door_and_hearth(b, p.flue),
        k if k.starts_with("up:") => upgrade(b, &p.adds, p.herbs),
        _ => {}
    }
}

/// The sign by the plot, with its use point.
fn sign(b: &mut Builder) {
    let [x, z] = SIGN;
    let bark = mat(MaterialPreset::Bark, [0.55, 0.48, 0.4]);
    b.bx(
        "old paddock sign post",
        [x - 0.06, 0.0, z - 0.06],
        [x + 0.06, 1.75, z + 0.06],
        bark,
    );
    let board = b.deco(
        SIGN_NAME,
        [x - 0.48, 1.1, z + 0.065],
        [x + 0.48, 1.6, z + 0.115],
        mat(MaterialPreset::WoodPlanks, [0.66, 0.52, 0.36]),
    );
    b.c.entity(board)
        .insert(Interactable::new("Look over the paddock").reach(2.4));
    // Two dark strokes for the writing on it.
    for (y, w) in [(1.45, 0.34), (1.28, 0.24)] {
        b.deco(
            "old paddock sign writing",
            [x - w, y - 0.025, z + 0.116],
            [x + w, y + 0.025, z + 0.12],
            StandardMaterial::hex(0x2a1d14).with_roughness(0.9),
        );
    }
}

/// The stones of an old footing in the grass, with gaps, where the house will stand.
fn ruin(b: &mut Builder) {
    for (x, z, along_x, len, h) in ruin_stones() {
        let (dx, dz) = if along_x { (len, 0.38) } else { (0.38, len) };
        b.deco(
            "old paddock footing stone",
            [x - dx * 0.5, -0.04, z - dz * 0.5],
            [x + dx * 0.5, h, z + dz * 0.5],
            mossy(),
        );
    }
}

/// Stakes at the corners and a line between them.
fn stakes(b: &mut Builder) {
    let (x, z) = (HX + 0.25, HZ + 0.25);
    let bark = mat(MaterialPreset::Bark, [0.62, 0.55, 0.45]);
    for (sx, sz) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        b.deco(
            "old paddock stake",
            [sx * x - 0.03, 0.0, sz * z - 0.03],
            [sx * x + 0.03, 0.55, sz * z + 0.03],
            bark,
        );
    }
    let string = StandardMaterial::hex(0xd8cfb8).with_roughness(0.9);
    for (lo, hi) in [
        ([-x, 0.42, -z - 0.005], [x, 0.43, -z + 0.005]),
        ([-x, 0.42, z - 0.005], [x, 0.43, z + 0.005]),
        ([-x - 0.005, 0.42, -z], [-x + 0.005, 0.43, z]),
        ([x - 0.005, 0.42, -z], [x + 0.005, 0.43, z]),
    ] {
        b.deco("old paddock string", lo, hi, string);
    }
}

/// The builder's pile west of the house: sawn timber on bearers, a heap of dressed stone,
/// bundles of thatch, a keg of nails.
fn pile(b: &mut Builder) {
    let (px, pz) = (-5.9, 0.8);
    for z in [pz - 0.7, pz + 0.7] {
        b.deco(
            "old paddock bearer",
            [px - 0.9, 0.0, z - 0.06],
            [px + 0.9, 0.1, z + 0.06],
            timber(),
        );
    }
    let planks = mat(MaterialPreset::WoodPlanks, [0.74, 0.58, 0.42]);
    for layer in 0..4 {
        let y = 0.1 + f64::from(layer) * 0.13;
        for k in 0..4 {
            let x = px - 0.66 + f64::from(k) * 0.44 + if layer % 2 == 1 { 0.1 } else { 0.0 };
            b.bx(
                "old paddock timber",
                [x - 0.18, y, pz - 1.1],
                [x + 0.18, y + 0.12, pz + 1.1],
                planks,
            );
        }
    }
    let (sx, sz) = (-5.6, -2.0);
    for (k, (dx, dz, y)) in HEAP.into_iter().enumerate() {
        let (dx, dz, y) = (f64::from(dx), f64::from(dz), f64::from(y));
        let s = 0.36 + (k as f64 % 3.0) * 0.03;
        b.bx(
            "old paddock stone heap",
            [sx + dx - s * 0.5, y, sz + dz - s * 0.4],
            [sx + dx + s * 0.5, y + 0.26, sz + dz + s * 0.4],
            stone(),
        );
    }
    for k in 0..5 {
        let x = -6.4 + f64::from(k) * 0.42;
        let p = b.p(x, 0.22, 3.3);
        b.c.spawn((
            Name::new("old paddock thatch bundle"),
            Transform::from_translation(p)
                .with_rotation(b.turn() * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
            MeshRenderer::new(
                Shape::Cylinder {
                    radius: 0.2,
                    height: 1.3,
                    segments: 12,
                },
                straw(),
            ),
        ));
    }
    let keg = b.p(-4.6, 0.25, 2.6);
    b.c.spawn((
        Name::new("old paddock nail keg"),
        Transform::from_translation(keg),
        MeshRenderer::new(
            Shape::Cylinder {
                radius: 0.2,
                height: 0.5,
                segments: 14,
            },
            timber(),
        ),
    ));
}

/// A ladder against the front wall while the frame and roof go up.
fn ladder(b: &mut Builder) {
    let lean = 0.3_f32;
    let (x, foot_z) = (2.6, HZ + 1.05);
    let len = 3.4_f32;
    let mid = [
        x,
        f64::from(len * 0.5 * lean.cos()),
        foot_z - f64::from(len * 0.5 * lean.sin()),
    ];
    let rot = b.turn() * Quat::from_rotation_x(-lean);
    let wood = mat(MaterialPreset::WoodPlanks, [0.6, 0.47, 0.33]);
    for s in [-0.22, 0.22] {
        let p = b.p(mid[0] + s, mid[1], mid[2]);
        b.c.spawn((
            Name::new("old paddock ladder"),
            Transform::from_translation(p).with_rotation(rot),
            MeshRenderer::new(
                Shape::Cuboid {
                    size: [0.06, len, 0.08],
                },
                wood,
            ),
        ));
    }
    for k in 0..9 {
        let t = -len * 0.5 + 0.3 + k as f32 * 0.35;
        let off = rot * Vec3::new(0.0, t, 0.0);
        let p = b.p(mid[0], mid[1], mid[2]) + off.as_dvec3();
        b.c.spawn((
            Name::new("old paddock ladder rung"),
            Transform::from_translation(p).with_rotation(rot),
            MeshRenderer::new(
                Shape::Cuboid {
                    size: [0.44, 0.035, 0.035],
                },
                wood,
            ),
        ));
    }
}

/// Stage 1: a plank floor on the footing (the shell's plinth round it) and a step at the door;
/// where the ground falls away under it (`sink` m at the lowest corner), the footing's stone
/// down to the ground.
fn footings(b: &mut Builder, sink: f64) {
    b.bx(
        "old paddock floor",
        [-HX - 0.2, -0.05, -HZ - 0.2],
        [HX + 0.2, 0.08, HZ + 0.2],
        boards(),
    );
    let under = if sink > 0.02 { sink + 0.12 } else { 0.05 };
    if sink > 0.02 {
        b.bx(
            "old paddock footing",
            [-HX - 0.26, -under, -HZ - 0.26],
            [HX + 0.26, -0.04, HZ + 0.26],
            mossy(),
        );
    }
    b.bx(
        "old paddock door step",
        [DOOR[0] - 0.15, -under, HZ + 0.2],
        [DOOR[1] + 0.15, 0.06, HZ + 0.65],
        stone(),
    );
}

/// Stage 2: the walls inside the shell, solid, with its door and window holes.
fn walls(b: &mut Builder, o: &[(bool, Vec3, Vec3, Vec2)]) {
    let t = HOUSE_T;
    for (n, axis, at, span) in [
        (Vec3::Z, 2, HZ, (-HX - t * 0.5, HX + t * 0.5)),
        (Vec3::NEG_Z, 2, -HZ, (-HX - t * 0.5, HX + t * 0.5)),
        (Vec3::NEG_X, 0, -HX, (-HZ + t * 0.5, HZ - t * 0.5)),
        (Vec3::X, 0, HX, (-HZ + t * 0.5, HZ - t * 0.5)),
    ] {
        wall_pieces(b, axis, at, span, &holes(o, n));
    }
}

/// One wall in pieces round its holes (the builder's [`Builder::wall`], keeping each piece).
fn wall_pieces(b: &mut Builder, axis: usize, at: f64, (from, to): (f64, f64), holes: &[[f64; 4]]) {
    let t = HOUSE_T;
    let mut pieces: Vec<[f64; 4]> = Vec::new();
    let mut hs = holes.to_vec();
    hs.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut x = from;
    for h in &hs {
        pieces.push([x, h[0], 0.0, HOUSE_H]);
        pieces.push([h[0], h[1], 0.0, h[2]]);
        pieces.push([h[0], h[1], h[3], HOUSE_H]);
        x = h[1];
    }
    pieces.push([x, to, 0.0, HOUSE_H]);
    for [a0, a1, b0, b1] in pieces {
        if a1 - a0 < 1e-3 || b1 - b0 < 1e-3 {
            continue;
        }
        let (lo, hi) = if axis == 0 {
            ([at - t * 0.5, b0, a0], [at + t * 0.5, b1, a1])
        } else {
            ([a0, b0, at - t * 0.5], [a1, b1, at + t * 0.5])
        };
        b.bx("old paddock wall", lo, hi, plaster());
    }
}

/// Stage 3: under the thatch, a ceiling and its beams; the room and its windows.
fn roofed(b: &mut Builder, o: &[(bool, Vec3, Vec3, Vec2)]) {
    let (x0, x1, z0, z1) = (-HX + 0.2, HX - 0.2, -HZ + 0.2, HZ - 0.2);
    b.deco(
        "old paddock ceiling",
        [x0, HOUSE_H - 0.05, z0],
        [x1, HOUSE_H, z1],
        boards(),
    );
    for x in [-1.8, 0.0, 1.8] {
        b.deco(
            "old paddock beam",
            [x - 0.11, HOUSE_H - 0.28, z0],
            [x + 0.11, HOUSE_H - 0.05, z1],
            timber(),
        );
    }
    b.room(
        ROOM,
        &[([x0, 0.0, z0], [x1, HOUSE_H, z1])],
        FireRoom {
            lining: Lining::Timber,
            lining_kg_m2: 6.0,
            pace: 3.0,
        },
        -1.0,
    );
    for (door, c, n, h) in o {
        if *door {
            continue;
        }
        let yaw = n.x.atan2(n.z).to_degrees();
        let at = [
            f64::from(c.x),
            f64::from(c.y),
            f64::from(c.z) - f64::from(n.z) * HOUSE_T * 0.5,
        ];
        b.portal(
            "old paddock window",
            [at[0] - f64::from(n.x) * HOUSE_T * 0.5, at[1], at[2]],
            yaw,
            false,
            [h.x, h.y],
            PortalKind::Window,
            1.0,
            (ROOM, ""),
        );
    }
}

/// Stage 4: the door on its hinges, the hearth with its fire and the chimney's stack, a table
/// and bench, a candle on it.
fn door_and_hearth(b: &mut Builder, flue: DVec3) {
    let dx = (DOOR[0] + DOOR[1]) * 0.5;
    let half = [((DOOR[1] - DOOR[0]) * 0.5) as f32, (DOOR[2] * 0.5) as f32];
    b.door(
        DOOR_NAME,
        [dx, DOOR[2] * 0.5, HZ],
        0.0,
        half,
        100.0,
        false,
        (ROOM, ""),
    );
    let back = -HZ + HOUSE_T * 0.5;
    b.fireplace(
        "old paddock hearth",
        [FLUE[0], 0.0, back + 0.3],
        Vec3::Z,
        [1.0, 0.85, 0.6],
        0.4,
        HOUSE_H,
        flue.to_array(),
    );
    let stack = b.bx(
        "old paddock chimney",
        [flue.x - 0.27, HOUSE_H, flue.z - 0.3],
        [flue.x + 0.27, flue.y, flue.z + 0.3],
        stone(),
    );
    b.c.entity(stack).remove::<MeshRenderer>();
    b.furniture(
        "old paddock table",
        [-0.3, 0.0, -1.0],
        [0.9, 0.76, -0.3],
        25.0,
        true,
    );
    b.furniture(
        "old paddock bench",
        [-0.25, 0.0, -0.05],
        [0.85, 0.44, 0.25],
        8.0,
        true,
    );
    let candle = b.p(0.55, 0.76 + 0.07, -0.62);
    b.c.spawn((
        Name::new("old paddock candle stick"),
        Transform::from_translation(candle),
        MeshRenderer::new(
            Shape::Cylinder {
                radius: 0.025,
                height: 0.14,
                segments: 10,
            },
            linen(),
        ),
    ));
    b.light(
        "old paddock candle",
        [0.55, 0.76 + 0.19, -0.62],
        90.0,
        5.0,
        [1.0, 0.72, 0.42],
    );
}

/// The foliage species the garden's herbs show (the meadow's flowers where the library has no
/// species of their name).
fn herb_species(world: &World) -> [(&'static str, f32); 2] {
    let lib = world.get_resource::<engine_foliage::PlantLibrary>();
    let own = |n: &str| lib.is_some_and(|l| l.id(n).is_some());
    [
        if own("woundwort") {
            ("woundwort", 0.8)
        } else {
            ("wildflowers", 1.0)
        },
        if own("sneezewort") {
            ("sneezewort", 0.92)
        } else {
            ("wildflowers", 1.0)
        },
    ]
}

/// What an upgrade puts in (its `adds`).
fn upgrade(b: &mut Builder, adds: &str, herbs: [(&'static str, f32); 2]) {
    let (x0, z0) = (-HX + HOUSE_T * 0.5, -HZ + HOUSE_T * 0.5);
    match adds {
        "bed" => {
            // In the back left corner, its head to the back wall.
            let (bx0, bx1, bz0, bz1) = (x0 + 0.02, x0 + 1.02, z0 + 0.02, z0 + 2.02);
            let frame = b.furniture(
                "old paddock bed",
                [bx0, 0.0, bz0],
                [bx1, 0.3, bz1],
                30.0,
                true,
            );
            b.c.entity(frame)
                .insert(crate::beds::Bed { rent: 0, inn: "" });
            b.deco(
                "old paddock mattress",
                [bx0 + 0.04, 0.3, bz0 + 0.04],
                [bx1 - 0.04, crate::builder::MATTRESS - 0.06, bz1 - 0.04],
                linen(),
            );
            b.deco(
                "old paddock blanket",
                [bx0 + 0.02, crate::builder::MATTRESS - 0.07, bz0 + 0.6],
                [bx1 - 0.02, crate::builder::MATTRESS, bz1 - 0.02],
                wool(),
            );
            b.deco(
                "old paddock pillow",
                [bx0 + 0.15, crate::builder::MATTRESS - 0.06, bz0 + 0.1],
                [bx1 - 0.15, crate::builder::MATTRESS + 0.06, bz0 + 0.45],
                linen(),
            );
            b.deco(
                "old paddock headboard",
                [bx0, 0.0, bz0],
                [bx1, 0.9, bz0 + 0.06],
                timber(),
            );
        }
        "chest" => {
            // At the bed's foot.
            let chest = b.bx(
                CHEST_NAME,
                [x0 + 0.05, 0.0, z0 + 2.15],
                [x0 + 0.95, 0.52, z0 + 2.7],
                timber(),
            );
            b.c.entity(chest).insert((
                ItemContainer {
                    label: "Your chest".into(),
                    rolled: true,
                    ..Default::default()
                },
                stage_id(CHEST_NAME),
                Saved,
            ));
            for z in [z0 + 2.2, z0 + 2.65] {
                b.deco(
                    "old paddock chest band",
                    [x0 + 0.03, 0.0, z - 0.02],
                    [x0 + 0.97, 0.54, z + 0.02],
                    iron(),
                );
            }
        }
        "station:bench" => {
            // Along the right wall, by the front window.
            let (tx0, tx1, tz0, tz1) = (HX - HOUSE_T * 0.5 - 0.8, HX - HOUSE_T * 0.5, 0.35, 1.75);
            b.furniture(
                "old paddock herb table",
                [tx0, 0.0, tz0],
                [tx1, 0.86, tz1],
                20.0,
                true,
            );
            for (k, (dx, dz)) in [(0.2, 0.25), (0.45, 0.5), (0.25, 0.85), (0.55, 1.15)]
                .into_iter()
                .enumerate()
            {
                let p = b.p(tx0 + dx, 0.86 + 0.08, tz0 + dz);
                let glass = StandardMaterial::color(
                    [0.35, 0.22, 0.3][k % 3],
                    [0.5, 0.33, 0.22][k % 3],
                    [0.28, 0.2, 0.42][k % 3],
                )
                .with_roughness(0.15);
                b.c.spawn((
                    Name::new("old paddock jar"),
                    Transform::from_translation(p),
                    MeshRenderer::new(
                        Shape::Cylinder {
                            radius: 0.05,
                            height: 0.16,
                            segments: 10,
                        },
                        glass,
                    ),
                ));
            }
            b.deco(
                "old paddock mortar",
                [tx0 + 0.45, 0.86, tz0 + 0.15],
                [tx0 + 0.63, 0.96, tz0 + 0.33],
                stone(),
            );
            let at = b.p((tx0 + tx1) * 0.5, 1.2, (tz0 + tz1) * 0.5);
            b.c.spawn((
                Name::new("old paddock herb table station"),
                Transform::from_translation(at),
                GlobalTransform::from(Transform::from_translation(at)),
                Station::new("Your herb table", Tier::Public, &["bench"]),
                Interactable::new("Brew").reach(2.2),
            ));
        }
        "station:kitchen" => {
            // A pot on a crane in the hearth and a griddle on the hearthstone.
            let (fx, fz) = (FLUE[0], -HZ + HOUSE_T * 0.5 + 0.3);
            b.deco(
                "old paddock pot crane",
                [fx - 0.38, 0.75, fz - 0.02],
                [fx + 0.1, 0.79, fz + 0.02],
                iron(),
            );
            let pot = b.p(fx - 0.05, 0.5, fz);
            b.c.spawn((
                Name::new("old paddock pot"),
                Transform::from_translation(pot),
                MeshRenderer::new(
                    Shape::Sphere {
                        radius: 0.17,
                        segments: 14,
                    },
                    iron(),
                ),
            ));
            b.deco(
                "old paddock griddle",
                [fx + 0.25, 0.12, fz + 0.35],
                [fx + 0.55, 0.14, fz + 0.65],
                iron(),
            );
            let at = b.p(fx, 0.7, fz + 0.75);
            b.c.spawn((
                Name::new("old paddock cooking hearth station"),
                Transform::from_translation(at),
                GlobalTransform::from(Transform::from_translation(at)),
                Station::new("Your cooking hearth", Tier::Public, &["kitchen", "fire"]),
                Interactable::new("Cook").reach(2.2),
            ));
        }
        "rack" => {
            // On the left wall toward the front: two uprights, pegs, a sword and a spear.
            let x = x0 + 0.04;
            for z in [0.75, 1.75] {
                b.deco(
                    "old paddock rack upright",
                    [x, 0.9, z - 0.04],
                    [x + 0.06, 1.95, z + 0.04],
                    timber(),
                );
            }
            for y in [1.25, 1.65] {
                b.deco(
                    "old paddock rack peg",
                    [x, y - 0.025, 0.7],
                    [x + 0.16, y + 0.025, 1.8],
                    timber(),
                );
            }
            b.deco(
                "old paddock racked sword",
                [x + 0.09, 1.29, 0.82],
                [x + 0.12, 1.33, 1.72],
                StandardMaterial::hex(0xb8b8b4)
                    .with_metallic(0.9)
                    .with_roughness(0.3),
            );
            b.deco(
                "old paddock racked spear",
                [x + 0.09, 1.69, 0.6],
                [x + 0.12, 1.72, 1.95],
                timber(),
            );
        }
        "lock" => {
            // The bar inside the door, in its brackets.
            let dx0 = DOOR[0] - 0.1;
            let dx1 = DOOR[1] + 0.1;
            let z = HZ - HOUSE_T * 0.5 - 0.06;
            b.deco(
                "old paddock door bar",
                [dx0, 1.02, z - 0.04],
                [dx1, 1.1, z + 0.04],
                timber(),
            );
            for x in [dx0 + 0.05, dx1 - 0.05] {
                b.deco(
                    "old paddock bar bracket",
                    [x - 0.03, 0.98, z - 0.06],
                    [x + 0.03, 1.14, z + 0.02],
                    iron(),
                );
            }
        }
        "garden" => {
            // A dug bed east of the house, edged with boards, its herbs in two rows.
            let (gx0, gx1, gz0, gz1) = (HX + 1.1, HX + 3.6, -1.3, 1.3);
            b.deco(
                "old paddock garden bed",
                [gx0, -0.03, gz0],
                [gx1, 0.1, gz1],
                turf(),
            );
            for (lo, hi) in [
                ([gx0 - 0.04, 0.0, gz0 - 0.04], [gx1 + 0.04, 0.16, gz0]),
                ([gx0 - 0.04, 0.0, gz1], [gx1 + 0.04, 0.16, gz1 + 0.04]),
                ([gx0 - 0.04, 0.0, gz0], [gx0, 0.16, gz1]),
                ([gx1, 0.0, gz0], [gx1 + 0.04, 0.16, gz1]),
            ] {
                b.deco("old paddock garden edge", lo, hi, timber());
            }
            let spots = [
                (gx0 + 0.6, gz0 + 0.65, 0usize),
                (gx1 - 0.6, gz0 + 0.65, 0),
                (gx0 + 0.6, gz1 - 0.65, 1),
                (gx1 - 0.6, gz1 - 0.65, 1),
            ];
            for (i, (x, z, k)) in spots.into_iter().enumerate() {
                let (name, item) = [("woundwort", "woundwort"), ("sneezewort", "sneezewort")][k];
                let (species, scale) = herbs[k];
                let id = format!("old paddock garden {i}");
                let at = b.p(x, 0.25, z);
                b.c.spawn((
                    Name::new(id.clone()),
                    Transform::from_translation(at),
                    GlobalTransform::from(Transform::from_translation(at)),
                    Gatherable::herb(name, item, 2, 3, 3.0),
                    Interactable::new(format!("Pick {name}")).reach(1.8),
                    HerbLook {
                        species,
                        scale,
                        plants: Vec::new(),
                    },
                    stage_id(&id),
                    Saved,
                ));
            }
        }
        _ => {}
    }
}

/// The door gets its lock (the key is the player's), open while they are about.
fn fit_lock(world: &mut World) {
    let Some(door) = by_id(world, stage_id(DOOR_NAME)) else {
        return;
    };
    if world.get::<Lock>(door).is_none() {
        world.entity_mut(door).insert(Lock {
            locked: false,
            ..Lock::new(60).key("paddock_key")
        });
    }
}

/// A door with a lock bars itself when the player goes off and leaves it shut (`Update`).
pub fn bar_the_door(world: &mut World, mut every: Local<u32>) {
    *every += 1;
    if *every % 30 != 7 {
        return;
    }
    let Some(h) = hero(world) else { return };
    let Some(door) = by_id(world, stage_id(DOOR_NAME)) else {
        return;
    };
    let Some(lock) = world.get::<Lock>(door).cloned() else {
        return;
    };
    if lock.locked {
        return;
    }
    let far = match (
        world.get::<GlobalTransform>(h),
        world.get::<GlobalTransform>(door),
    ) {
        (Some(a), Some(b)) => a.translation().distance(b.translation()) > BARS_AT,
        _ => false,
    };
    let shut = world
        .get::<engine::world::interior::Portal>(door)
        .is_some_and(|p| p.open < 0.05);
    if far
        && shut
        && let Some(mut l) = world.get_mut::<Lock>(door)
    {
        l.locked = true;
    }
}

// --------------------------------------------------------------------------- the plans

/// The plans screen's state.
#[derive(Resource, Debug, Clone, Default)]
pub struct Plans {
    pub home: String,
    /// The upgrade row chosen.
    pub sel: usize,
}

/// E on the sign opens the plans (`Update`).
pub fn use_sign(world: &mut World, mut seen: Local<MessageCursor<Interact>>) {
    let msgs: Vec<Interact> = match world.get_resource::<Messages<Interact>>() {
        Some(m) => seen.read(m).cloned().collect(),
        None => return,
    };
    let Some(h) = hero(world) else { return };
    for m in msgs {
        if m.actor != h {
            continue;
        }
        if world
            .get::<Name>(m.target)
            .is_some_and(|n| n.as_str() == SIGN_NAME)
        {
            open(world, HOME);
        }
    }
    // The sign says what E does now.
    let owned = world.get::<Homes>(h).is_some_and(|homes| homes.owns(HOME));
    let verb = if owned {
        "Look at the plans"
    } else {
        "Look over the paddock"
    };
    let mut q = world.query::<(&Name, &mut Interactable)>();
    for (n, mut i) in q.iter_mut(world) {
        if n.as_str() == SIGN_NAME && i.verb != verb {
            i.verb = verb.into();
        }
    }
}

/// Opens the plans for `home`.
pub fn open(world: &mut World, home: &str) {
    let sel = world
        .get_resource::<Plans>()
        .filter(|p| p.home == home)
        .map_or(0, |p| p.sel);
    world.insert_resource(Plans {
        home: home.to_string(),
        sel,
    });
    redraw(world);
}

fn redraw(world: &mut World) {
    if let Some(e) = screens::find_screen(world, HOME_SCREEN) {
        screens::close_screen(world, e, true);
    }
    if let Err(e) = screens::show(world, HOME_SCREEN, &json!({})) {
        tracing::warn!("home plans: {e}");
    }
}

/// Shuts the plans.
pub fn close_plans(world: &mut World) {
    if let Some(e) = screens::find_screen(world, HOME_SCREEN) {
        screens::close_screen(world, e, false);
    }
}

fn say_why(world: &mut World, why: &str) {
    let mut c = why.chars();
    let text: String = c
        .next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default();
    toast::notify(world, ToastKind::Bad, "hammer", "", &text, 3.0);
}

fn call(world: &mut World, api: &str, args: Value) -> Result<Value, String> {
    engine::core::registry::call_api(world, api, args)
}

/// The plans' state for the player: the home's row of `rpg.homes`.
fn plans_json(world: &mut World, home: &str) -> Option<Value> {
    let all = call(world, "rpg.homes", json!({})).ok()?;
    all["homes"]
        .as_array()?
        .iter()
        .find(|h| h["id"] == home)
        .cloned()
        .map(|mut h| {
            h["chits"] = all["chits"].clone();
            h
        })
}

/// Does what the plans' button or Enter asks: "buy", "build", "furnish.<id>" or "furnish"
/// (the chosen row).
pub(crate) fn act(world: &mut World, what: &str) {
    let Some(p) = world.get_resource::<Plans>().cloned() else {
        return;
    };
    let out = match what {
        "buy" => call(world, "rpg.buy_home", json!({"home": p.home})),
        "build" => call(world, "rpg.build", json!({"home": p.home})),
        "furnish" => {
            let Some(id) = plans_json(world, &p.home).and_then(|h| {
                h["upgrades"]
                    .as_array()
                    .and_then(|u| u.get(p.sel))
                    .and_then(|u| u["id"].as_str().map(str::to_string))
            }) else {
                return;
            };
            call(world, "rpg.furnish", json!({"home": p.home, "upgrade": id}))
        }
        f if f.starts_with("furnish.") => call(
            world,
            "rpg.furnish",
            json!({"home": p.home, "upgrade": &f["furnish.".len()..]}),
        ),
        _ => return,
    };
    match out {
        Ok(v) if v["ok"] == false => {
            let why = v["why"].as_str().unwrap_or("not now").to_string();
            say_why(world, &why);
        }
        Ok(_) => {}
        Err(e) => say_why(world, &e),
    }
    if screens::find_screen(world, HOME_SCREEN).is_some() {
        redraw(world);
    }
}

/// The plans' buttons and keys (`Update`).
pub fn keys(world: &mut World, mut seen: Local<MessageCursor<UiEvent>>) {
    let events = engine_ui::input::read_events(world, &mut seen);
    if *world.resource::<Phase>() != Phase::Play {
        return;
    }
    let open_now = screens::find_screen(world, HOME_SCREEN).is_some();
    let mut todo: Vec<String> = Vec::new();
    for ev in events {
        if let UiEvent::Action { action, .. } = ev
            && let Some(rest) = action.strip_prefix("home.")
        {
            todo.push(rest.to_string());
        }
    }
    if open_now && let Some(k) = world.get_resource::<ButtonInput<KeyCode>>() {
        if k.just_pressed(KeyCode::Enter) {
            todo.push("primary".into());
        }
        if k.just_pressed(KeyCode::ArrowUp) || k.just_pressed(KeyCode::W) {
            todo.push("up".into());
        }
        if k.just_pressed(KeyCode::ArrowDown) || k.just_pressed(KeyCode::S) {
            todo.push("down".into());
        }
    }
    for t in todo {
        match t.as_str() {
            "close" => close_plans(world),
            "up" | "down" => {
                let home = world.resource::<Plans>().home.clone();
                let n = plans_json(world, &home)
                    .and_then(|h| h["upgrades"].as_array().map(Vec::len))
                    .unwrap_or(0);
                if n > 0 {
                    let mut p = world.resource_mut::<Plans>();
                    p.sel = if t == "up" {
                        (p.sel + n - 1) % n
                    } else {
                        (p.sel + 1) % n
                    };
                }
                redraw(world);
            }
            "primary" => {
                let home = world.resource::<Plans>().home.clone();
                let Some(h) = plans_json(world, &home) else {
                    continue;
                };
                let what = if h["owned"] == false {
                    "buy"
                } else if h["standing"] == false {
                    "build"
                } else {
                    "furnish"
                };
                act(world, what);
            }
            other => act(world, other),
        }
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

fn gold() -> Color {
    Color::hex(0xe0b85a)
}

/// One stage's line: done, next (with what it takes against what you carry) or to come.
fn stage_row(s: &Value, next: bool) -> El {
    let built = s["built"] == true;
    let name = s["name"].as_str().unwrap_or("");
    let hours = s["hours"].as_f64().unwrap_or(0.0);
    let (icon, color) = if built {
        ("ui_check", Colors::good())
    } else if next {
        ("hammer", Colors::accent_light())
    } else {
        ("gilt_bullet_diamond", Colors::text_dim())
    };
    let mut col = El::new().class("col").with_style(|st| st.gap(2.0)).child(
        El::new()
            .class("row")
            .with_style(|st| st.gap(10.0).align_items(Align::Center))
            .child(
                El::icon(icon)
                    .icon_tint(color)
                    .with_style(|st| st.size(18.0, 18.0)),
            )
            .child(line(name, 17.0, color))
            .child(small(
                format!("{hours} h of work"),
                13.0,
                Colors::text_dim(),
            )),
    );
    if next {
        let mut needs = El::new()
            .class("row")
            .with_style(|st| st.gap(16.0).margin([2.0, 0.0, 4.0, 28.0]));
        for n in s["needs"].as_array().into_iter().flatten() {
            let (have, need) = (
                n["have"].as_u64().unwrap_or(0),
                n["need"].as_u64().unwrap_or(0),
            );
            let c = if have >= need {
                Colors::good()
            } else {
                Colors::bad()
            };
            needs = needs.child(small(
                format!(
                    "{} {}/{}",
                    n["name"].as_str().unwrap_or(""),
                    have.min(need),
                    need
                ),
                14.0,
                c,
            ));
        }
        col = col.child(needs);
    }
    col
}

fn content(world: &mut World) -> El {
    let p = world.resource::<Plans>().clone();
    let Some(h) = plans_json(world, &p.home) else {
        return El::new().child(El::text("No such home"));
    };
    let owned = h["owned"] == true;
    let standing = h["standing"] == true;
    let status = if !owned {
        "For sale"
    } else if standing {
        "Yours, and it stands"
    } else {
        "Yours to build on"
    };
    let mut plate = meridian::plate()
        .class("col")
        .with_style(|st| st.width(700.0).padding([22.0, 30.0]).gap(6.0))
        .child(display(
            capital(h["name"].as_str().unwrap_or("")),
            30.0,
            Colors::text(),
        ))
        .child(small(
            format!("{} · {status}", h["region"].as_str().unwrap_or("")),
            15.0,
            Colors::text_dim(),
        ))
        .child(line(
            h["about"].as_str().unwrap_or(""),
            15.0,
            Colors::text(),
        ));
    let why = h["why_not"].as_str().map(str::to_string);
    if !owned {
        plate = plate.child(heading("Price")).child(line(
            format!(
                "{} · you carry {}",
                h["price_words"].as_str().unwrap_or(""),
                engine_rpg::items::money_text(h["chits"].as_u64().unwrap_or(0))
            ),
            18.0,
            Colors::text(),
        ));
        let label = format!("Buy for {}", h["price_words"].as_str().unwrap_or(""));
        plate = plate.child(button_row(&label, "home.buy", why.as_deref()));
    } else if !standing {
        plate = plate.child(heading("Building"));
        let built = h["built"].as_u64().unwrap_or(0) as usize;
        for (i, s) in h["stages"].as_array().into_iter().flatten().enumerate() {
            plate = plate.child(stage_row(s, i == built));
        }
        if let Some(next) = h["stages"].get(built) {
            let label = format!(
                "Build: {} ({} h)",
                next["name"].as_str().unwrap_or(""),
                next["hours"].as_f64().unwrap_or(0.0)
            );
            plate = plate.child(button_row(&label, "home.build", why.as_deref()));
        }
        plate = plate.child(small(
            h["supply"].as_str().unwrap_or(""),
            13.0,
            Colors::text_dim(),
        ));
    } else {
        plate = plate.child(heading("Furnishing"));
        for (i, u) in h["upgrades"].as_array().into_iter().flatten().enumerate() {
            let has = u["has"] == true;
            let chosen = i == p.sel;
            let name = capital(u["name"].as_str().unwrap_or(""));
            let color = if has {
                Colors::good()
            } else if chosen {
                Colors::accent_light()
            } else {
                Colors::text()
            };
            let mut row = El::new()
                .class("row")
                .with_style(|st| st.gap(12.0).align_items(Align::Center).padding([2.0, 6.0]))
                .child(
                    El::icon(if has {
                        "ui_check"
                    } else if chosen {
                        "ui_arrow_right"
                    } else {
                        "gilt_bullet_diamond"
                    })
                    .icon_tint(color)
                    .with_style(|st| st.size(16.0, 16.0)),
                )
                .child(line(name, 16.0, color).with_style(|st| st.width(190.0)))
                .child(
                    small(u["about"].as_str().unwrap_or(""), 13.0, Colors::text_dim())
                        .with_style(|st| st.width(330.0)),
                );
            row = if has {
                row.child(small("In the house", 13.0, Colors::good()))
            } else {
                let c = if u["why_not"].is_null() {
                    gold()
                } else {
                    Colors::bad()
                };
                row.child(
                    El::new()
                        .class("button ghost")
                        .on_click(format!("home.furnish.{}", u["id"].as_str().unwrap_or("")))
                        .child(
                            El::text(u["cost_words"].as_str().unwrap_or(""))
                                .pick_ignore()
                                .text_style(|t| t.color(c)),
                        ),
                )
            };
            plate = plate.child(row);
        }
    }
    let primary = if owned && !standing { "Build" } else { "Buy" };
    let mut hints = El::new()
        .class("row")
        .with_style(|st| st.gap(18.0).margin([10.0, 0.0, 0.0, 0.0]));
    if standing {
        hints = hints.child(widgets::key_hint2(["Up", "Down"], ["", ""], "Choose"));
    }
    hints = hints.child(widgets::key_hint("Enter", "A", primary));
    hints = hints.child(widgets::key_hint("Esc", "B", "Close"));
    plate = plate.child(hints);
    El::new()
        .with_style(|st| st.fill_parent().column().center().pick(Pick::Ignore))
        .child(El::new().with_style(|_| widgets::scrim(0.5)))
        .child(plate)
}

/// The action's button, or why it can't be done yet.
fn button_row(label: &str, action: &str, why: Option<&str>) -> El {
    let mut row = El::new()
        .class("row")
        .with_style(|st| {
            st.gap(14.0)
                .align_items(Align::Center)
                .margin([10.0, 0.0, 4.0, 0.0])
        })
        .child(El::button(label, action));
    if let Some(w) = why {
        row = row.child(line(capital(w), 15.0, Colors::bad()));
    }
    row
}

fn build_screen(world: &mut World, _args: &Value) -> Result<Entity, String> {
    let c = content(world);
    let sp = screens::spawn_screen(
        world,
        Screen {
            key: HOME_SCREEN.into(),
            modal: true,
            layer: 26,
            closable: true,
            ..Default::default()
        },
        &El::new().class("screen").child(c),
    )?;
    sp.root.ok_or_else(|| "the plans are empty".into())
}

pub fn register(app: &mut App) {
    app.init_resource::<Raised>();
    app.world.resource_mut::<ScreenRegistry>().add(
        HOME_SCREEN,
        "A home's plans: its price and Buy; the stages of building it, what each takes against \
         what you carry, and Build; what can go in it and Buy (engine_rpg::homes).",
        "{}",
        build_screen,
    );
    app.add_systems(Update, (raise, use_sign, keys, bar_the_door).chain());
    app.add_systems(Update, graze);
    app.register_api(
        "game.home_plans",
        "Opens a home's plans (price and Buy, the stages and Build, what can go in it): \
         {home} (default the old paddock).",
        r#"{"home": "old_paddock"}"#,
        |world, args: Value| {
            let home = args["home"].as_str().unwrap_or(HOME).to_string();
            if !world.resource::<RpgRecords>().homes.contains_key(&home) {
                return Err(format!("no home '{home}'"));
            }
            open(world, &home);
            Ok(json!({"ok": true}))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_rpg::homes::Owned;

    fn app() -> (App, Entity) {
        use engine::core::time::TimeSource;
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 60.0,
            });
        app.add_plugins((
            engine::world::WorldPlugin,
            engine_rpg::RpgPlugin {
                records: Some(RpgRecords::base()),
            },
        ));
        app.insert_resource(Site::ALONE);
        app.init_resource::<Raised>();
        app.add_systems(Update, raise);
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                engine::world::Interactor,
                crate::Hero,
                Transform::default(),
            ))
            .id();
        (app, h)
    }

    fn named(app: &mut App, name: &str) -> Vec<Entity> {
        let mut q = app.world.query::<(Entity, &Name)>();
        q.iter(&app.world)
            .filter(|(_, n)| n.as_str() == name)
            .map(|(e, _)| e)
            .collect()
    }

    fn settle(app: &mut App) {
        for _ in 0..8 {
            app.update();
        }
    }

    fn own(app: &mut App, h: Entity, built: usize, ups: &[&str]) {
        let mut o = Owned {
            built,
            ..Default::default()
        };
        o.upgrades = ups.iter().map(|u| u.to_string()).collect();
        let mut homes = Homes::default();
        homes.owned.insert(HOME.into(), o);
        app.world.entity_mut(h).insert(homes);
    }

    /// Unbought: the old footing and the sign. Bought: stakes and the builder's pile. Each
    /// stage raises its part, and a load from before takes it down again.
    #[test]
    fn the_house_stands_as_far_as_it_is_built_and_comes_down_on_an_earlier_load() {
        let (mut app, h) = app();
        settle(&mut app);
        assert_eq!(named(&mut app, SIGN_NAME).len(), 1);
        assert!(!named(&mut app, "old paddock footing stone").is_empty());
        assert!(named(&mut app, "old paddock stake").is_empty());

        own(&mut app, h, 0, &[]);
        settle(&mut app);
        assert_eq!(named(&mut app, "old paddock stake").len(), 4);
        assert!(!named(&mut app, "old paddock timber").is_empty());

        own(&mut app, h, 2, &[]);
        settle(&mut app);
        assert!(named(&mut app, "old paddock footing stone").is_empty());
        assert!(named(&mut app, "old paddock stake").is_empty());
        assert_eq!(named(&mut app, "old paddock floor").len(), 1);
        let walls = named(&mut app, "old paddock wall");
        assert!(walls.len() >= 8, "walls round their holes: {}", walls.len());
        assert!(!named(&mut app, "old paddock ladder").is_empty());
        assert!(named(&mut app, DOOR_NAME).is_empty());

        own(&mut app, h, 4, &[]);
        settle(&mut app);
        assert_eq!(named(&mut app, DOOR_NAME).len(), 1);
        assert!(named(&mut app, "old paddock ladder").is_empty());
        assert!(
            named(&mut app, "old paddock timber").is_empty(),
            "the pile is used up"
        );
        assert_eq!(named(&mut app, "old paddock doorway").len(), 0);

        own(&mut app, h, 1, &[]);
        settle(&mut app);
        assert!(named(&mut app, "old paddock wall").is_empty());
        assert!(named(&mut app, DOOR_NAME).is_empty());
        assert_eq!(named(&mut app, "old paddock floor").len(), 1);
    }

    /// Furnished: a bed of your own (free), the chest (its contents kept from what a load
    /// spawned for it), the herb table and cooking hearth to craft at, the garden's herbs, the
    /// door's lock.
    #[test]
    fn upgrades_furnish_it_and_the_chest_keeps_what_a_load_put_in_it() {
        let (mut app, h) = app();
        // What a load spawns for the chest before the house stands: its id and contents.
        let mut saved = ItemContainer {
            label: "Your chest".into(),
            rolled: true,
            ..Default::default()
        };
        saved.stacks.push(engine_rpg::Stack::new("apple", 3));
        let stray = app.world.spawn((saved, stage_id(CHEST_NAME), Saved)).id();
        own(
            &mut app,
            h,
            4,
            &[
                "bed",
                "chest",
                "herb_table",
                "cook_hearth",
                "garden",
                "lock_and_bar",
            ],
        );
        settle(&mut app);
        let chests = named(&mut app, CHEST_NAME);
        assert_eq!(chests.len(), 1);
        let c = app.world.get::<ItemContainer>(chests[0]).unwrap();
        assert_eq!(c.stacks.len(), 1, "the saved apples are in it");
        assert!(app.world.get_entity(stray).is_err(), "the stand-in is gone");
        let beds = named(&mut app, "old paddock bed");
        assert_eq!(app.world.get::<crate::beds::Bed>(beds[0]).unwrap().rent, 0);
        let mut q = app.world.query::<&Station>();
        let kinds: Vec<String> = q.iter(&app.world).flat_map(|s| s.kinds.clone()).collect();
        assert!(kinds.contains(&"bench".to_string()) && kinds.contains(&"kitchen".to_string()));
        let mut q = app.world.query::<&Gatherable>();
        assert_eq!(q.iter(&app.world).count(), 4, "the garden's herbs");
        let door = named(&mut app, DOOR_NAME)[0];
        let lock = app.world.get::<Lock>(door).cloned().unwrap();
        assert_eq!(lock.key.as_deref(), Some("paddock_key"));

        // The lock taken out (an earlier load): the door is plain again.
        own(&mut app, h, 4, &["bed"]);
        settle(&mut app);
        assert!(app.world.get::<Lock>(door).is_none());
        assert!(named(&mut app, CHEST_NAME).is_empty());
    }

    /// The shell's stages split the cottage: the plinth alone first, the thatch only on the
    /// third, the chimney's brick on the last; every triangle in one stage only.
    #[test]
    fn the_shell_goes_up_in_its_stages() {
        let shell = cottage::house(&shell_spec(), false);
        let tris = |ps: &[(Part, Mesh)]| ps.iter().map(|(_, m)| m.indices.len() / 3).sum::<usize>();
        let all: usize = shell.parts.iter().map(|(_, m)| m.indices.len() / 3).sum();
        let s: Vec<Vec<(Part, Mesh)>> = (1..=4).map(|n| stage_parts(&shell, n)).collect();
        assert!(s[0].iter().all(|(p, _)| *p == Part::Stone));
        assert!(s[2].iter().any(|(p, _)| *p == Part::Thatch));
        assert!(s[3].iter().any(|(p, _)| *p == Part::Brick));
        assert!(!s[1].iter().any(|(p, _)| *p == Part::Thatch));
        let sum: usize = s.iter().map(|p| tris(p)).sum();
        assert!(sum <= all && sum * 10 >= all * 9, "{sum} of {all}");
        let doors = shell.openings.iter().filter(|o| o.door).count();
        assert_eq!(doors, 1);
        let o: Vec<_> = shell
            .openings
            .iter()
            .map(|o| (o.door, o.center, o.normal, o.half))
            .collect();
        let front = holes(&o, Vec3::Z);
        assert!(
            front.iter().any(|h| (h[0] - DOOR[0]).abs() < 0.2),
            "{front:?}"
        );
    }

    #[test]
    fn the_plans_draw_for_each_state() {
        let (mut app, h) = app();
        engine::core::registry::call_api(
            &mut app.world,
            "rpg.new_character",
            json!({"name": "Wren", "origin": "valley_hand",
                   "points": ["agility", "perception"], "keepsake": "nothing"}),
        )
        .unwrap();
        app.update();
        app.world.insert_resource(Plans {
            home: HOME.into(),
            sel: 0,
        });
        let _ = content(&mut app.world);
        own(&mut app, h, 1, &[]);
        let _ = content(&mut app.world);
        own(&mut app, h, 4, &["bed"]);
        let _ = content(&mut app.world);
        let def: engine_rpg::homes::HomeDef =
            app.world.resource::<RpgRecords>().homes[HOME].clone();
        assert_eq!(def.stages.len(), 4);
    }

    /// Ground that rises 0.1 m a meter to +X through the plot, 0.5 m up at its middle.
    struct Slope(DVec3);
    impl engine::world::GroundQuery for Slope {
        fn sample(&self, p: DVec3) -> Option<engine::world::GroundSample> {
            Some(engine::world::GroundSample {
                height: 0.5 + (p.x - self.0.x) * 0.1,
                normal: Vec3::Y,
                surface: engine::world::SurfaceId(3),
            })
        }
    }

    /// In the Valley the house sits on the highest ground under its footing with stone down
    /// to the low side, and what stands round it (the sign, the old footing's stones) stands
    /// on the ground where it is.
    #[test]
    fn the_plot_sits_on_the_valleys_ground() {
        let (mut app, h) = app();
        app.insert_resource(Site::VALLEY);
        let o = Site::VALLEY.at(PLOT);
        app.insert_resource(engine::world::Ground(std::sync::Arc::new(Slope(o))));
        settle(&mut app);
        let seat = *app.world.resource::<PlotSeat>();
        let hi = 0.5 + (HX + 0.2) * 0.1;
        assert!((seat.y - hi).abs() < 1e-6, "{seat:?}");
        assert!(
            (seat.sink - 2.0 * (HX + 0.2) * 0.1).abs() < 1e-6,
            "{seat:?}"
        );
        let sign = named(&mut app, SIGN_NAME)[0];
        let at = app.world.get::<Transform>(sign).unwrap().translation;
        let ground = 0.5 + (at.x - o.x) * 0.1;
        assert!(
            (at.y - (ground + 1.35)).abs() < 0.01,
            "the board 1.35 m over the ground: {at:?}, ground {ground}"
        );
        for e in named(&mut app, "old paddock footing stone") {
            let t = app.world.get::<Transform>(e).unwrap().translation;
            let ground = 0.5 + (t.x - o.x) * 0.1;
            assert!(
                t.y > ground - 0.1 && t.y < ground + 0.3,
                "{t:?} on {ground}"
            );
        }
        own(&mut app, h, 1, &[]);
        settle(&mut app);
        let floor = named(&mut app, "old paddock floor")[0];
        let y = app.world.get::<Transform>(floor).unwrap().translation.y;
        assert!(
            (y - (seat.y + 0.015)).abs() < 1e-3,
            "the floor on the seat: {y}"
        );
        assert_eq!(named(&mut app, "old paddock footing").len(), 1);
    }
}
