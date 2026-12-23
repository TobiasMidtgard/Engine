//! The city builder: place kit pieces on a grid (Tool::Build, key B), and turn what they
//! make into buildings the game's people live and work in.
//!
//! A building is a scene root with an `engine_world::Room` whose name is the building's place
//! id ("brook.lowe"), with its pieces as children. The editor keeps the room in step with the
//! pieces after every change: one box per run of floor cells and storey (in the building's
//! frame), indoor once it has a roof, door and window Portals told which side is the room, and
//! every use spot told the room it stands in. That is all `games/rpg` reads (people::place and
//! room_floor find a room by name; beds, chairs and work spots are UseSpots with an owner and a
//! room), so a town is a plain scene file the game can stream, with no editor components.
//!
//! People are linked from their records, as drafts the Records tab saves: `home` is the room
//! name, `household` the group that owns the shared beds, chairs and hearth, `work` where they
//! work. Their beds and work spots are given to "npc.<id>" or to the household
//! (see `town_ui` for the panel and the checks, which mirror games/rpg's village tests).

use std::collections::{BTreeMap, HashMap, HashSet};

use engine::core::scene::EntityDoc;
use engine::prelude::*;
use engine::world::{Building, BuildingUse, Portal, Room, RoomBox, SpotKind, UseSpot};
use serde_json::{Map, Value};

use crate::editor::{self, Editor};
use crate::kit::{self, CELL, Cover, LEVEL, Snap, Style};
use crate::records::Catalog;
use crate::records_ui::RecordsTab;
use crate::scene_ops::{self, EditorOnly, InScene};
use crate::undo::Command;
use crate::view::ViewInfo;
use engine_kit::{KitGhost, KitPiece};

/// The build tool's settings and what is under the cursor.
pub struct BuildTool {
    /// The kit piece placed on click.
    pub piece: &'static str,
    pub style: Style,
    /// The roof covering for roofs, spires, porches and wells; `None`: the style's own.
    pub cover: Option<Cover>,
    /// Roof it makes hipped roofs (all sides sloping) instead of gables.
    pub hip: bool,
    /// Which layout a varied blueprint stamps next: 0 the plain one, any other number its
    /// own (Vantress's rafts). Moves on after every stamp unless it is 0.
    pub variant: u32,
    /// The blueprint a click stamps (a whole house, tower, market or raft), instead of a piece.
    pub blueprint: Option<&'static str>,
    /// The blueprint's size in cells and storeys (houses).
    pub bp_size: [i32; 3],
    /// Drawing a castle wall: the last tower put down (each click adds a wall run and a tower;
    /// Esc or a right click ends it).
    pub wall_from: Option<DVec3>,
    pub drawing_wall: bool,
    /// How the blueprint in hand sits on the ground: what for and where that was found.
    pub(crate) bp_lot: Option<(String, Transform, Option<crate::town_settle::Lot>)>,
    /// Where the blueprint's frame would go, and the wall's next tower.
    pub bp_hover: Option<Transform>,
    pub wall_hover: Option<DVec3>,
    /// Drawing a bridge, a walk on piles, a ferry or a rope line (`kit::spans`): its first
    /// end, once clicked, and where the cursor would put the next end.
    pub span_from: Option<DVec3>,
    pub span_hover: Option<DVec3>,
    /// The kind of the piece picked (`kit::kinds`: a rope line as a washing line, a walk
    /// with no rail): the flags new pieces of it get.
    pub kind: u32,
    /// The generated model a click places (a whole house, a boat, a crate: `city_models`),
    /// by asset key, instead of a piece; where the cursor would put it; and the models this
    /// machine has, once looked for.
    pub model: Option<String>,
    pub model_hover: Option<Transform>,
    pub models: Option<Vec<CityModel>>,
    /// The ward a click stamps (`shots_vantress_city::WARDS`: a block of rafts with its
    /// houses, quays, boats and lamps) instead of a piece; where its first raft would go;
    /// and the dice the next one is rolled with.
    pub ward: Option<usize>,
    pub ward_hover: Option<DVec3>,
    pub ward_roll: u32,
    /// A whole hamlet, village, town or castle at a click.
    pub settle: crate::town_settle::Settle,
    /// The card of first steps.
    pub start: crate::town_start::Start,
    /// People live in what is built, while Play runs.
    pub folk: bool,
    /// Grass and wild flowers grow on a landscape of one's own once something stands on it.
    pub wild: bool,
    /// What the panel is open on: placing, drawing, finishing or looking.
    pub page: Page,
    /// The palette's open tab (`town_ui::TABS`), and what was picked when it was last drawn:
    /// a pick made elsewhere (a script, a hotkey) brings its own tab to the front.
    pub tab: usize,
    pub(crate) tab_pick: String,
    /// Quarter turns (R).
    pub turns: u8,
    /// The storey grid pieces go on; `None` picks it from the height under the cursor.
    pub level: Option<i32>,
    /// The building the panel shows (and new pieces join when they are next to it).
    pub building: Option<Entity>,
    /// The first part of new buildings' place ids ("brook" makes "brook.house_1").
    pub town: String,
    /// Hide roofs and the storeys above the one being built, to furnish inside.
    pub cutaway: bool,
    /// Where a click would put the piece.
    pub hover: Option<Placement>,
    /// The piece under the cursor that Ctrl+click would take out.
    pub doomed: Option<Entity>,
    pub(crate) ghost: Option<(Entity, String)>,
    pub(crate) cut: HashSet<Entity>,
    /// Picked in the panel's people lists.
    pub move_in: String,
    pub hire: String,
    /// What "Dress it" leaves about, and what it put there.
    pub dressed: crate::town_dress::Dressed,
    pub paint: crate::town_paint::Painting,
    pub ruin: crate::town_ruin::Ruining,
    /// The Part brush ([`crate::town_part`]).
    pub part: crate::town_part::Parting,
    /// Houses drawn by their floors.
    pub sketch: crate::town_sketch::Sketch,
    /// The house out of ready-made parts in hand (the piece "house").
    pub house: crate::town_house::HouseMade,
    /// Buildings of one's own in the palette.
    pub keep: crate::town_keep::Keep,
    /// Typed into the place id field: the building, the room name it started from, the text.
    pub rename: Option<(Entity, String, String)>,
    /// Roads, paths and streams.
    pub lines: crate::town_lines::LineTool,
    /// "Save as town" writes to the towns folder's `examples` (which the game skips).
    pub example: bool,
    /// The water bodies the water module was last shown in edit mode (a hash).
    pub(crate) water_seen: u64,
    /// The weekday the building panel's "Who's where" chart shows.
    pub chart_day: u64,
}

/// The Build tool's four pages, in the order one builds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    /// Whole places, buildings and pieces out of the palette.
    #[default]
    Place,
    /// Houses drawn by their floors.
    Draw,
    /// What stands is dressed, painted or left to fall to ruin.
    Finish,
    /// Hands off: the hour, the weather, and a walk through it.
    See,
}

impl BuildTool {
    /// Opens a page and takes up what goes with it. Of the finishing brushes the paint is the
    /// first at hand.
    pub fn open(&mut self, page: Page) {
        let same = self.page == page;
        self.page = page;
        match page {
            Page::Draw => {
                self.put_brushes_away();
                self.sketch.on = true;
            }
            Page::Finish if same && self.on_houses() => {}
            Page::Finish => {
                self.put_brushes_away();
                self.paint.brush = true;
            }
            Page::Place | Page::See => self.put_brushes_away(),
        }
    }

    /// Nothing is picked for a click to put down but the plain piece.
    pub fn drop_pick(&mut self) {
        self.settle.kind = None;
        self.blueprint = None;
        self.model = None;
        self.ward = None;
        self.drawing_wall = false;
        self.wall_from = None;
        self.span_from = None;
        self.lines.kind = None;
        self.lines.drawing.clear();
    }

    /// Turns to the page of the brush that is up (a script, a hotkey or the first steps' card
    /// took it up), and back to the palette when Esc put it down.
    pub fn follow_the_brush(&mut self) {
        let finishing =
            self.dressed.brush || self.paint.brush || self.ruin.brush || self.part.brush;
        self.page = match self.page {
            _ if self.sketch.on => Page::Draw,
            _ if finishing => Page::Finish,
            Page::Draw | Page::Finish => Page::Place,
            page => page,
        };
    }

    /// Whether a click is for a house that stands: to draw, dress, paint or ruin it, or to
    /// change a part of it.
    pub fn on_houses(&self) -> bool {
        self.sketch.on
            || self.dressed.brush
            || self.paint.brush
            || self.ruin.brush
            || self.part.brush
    }

    pub fn put_brushes_away(&mut self) {
        self.dressed.brush = false;
        self.paint.brush = false;
        self.ruin.brush = false;
        self.part.brush = false;
        self.sketch.put_away();
    }
}

impl Default for BuildTool {
    fn default() -> Self {
        Self {
            piece: "wall",
            style: Style::Timber,
            cover: None,
            hip: false,
            variant: 0,
            blueprint: None,
            bp_lot: None,
            bp_size: [3, 2, 2],
            wall_from: None,
            drawing_wall: false,
            bp_hover: None,
            wall_hover: None,
            span_from: None,
            span_hover: None,
            kind: 0,
            model: None,
            model_hover: None,
            models: None,
            ward: None,
            ward_hover: None,
            ward_roll: 1,
            settle: Default::default(),
            start: Default::default(),
            folk: true,
            wild: true,
            page: Page::default(),
            tab: 0,
            tab_pick: String::new(),
            turns: 0,
            level: None,
            building: None,
            town: "brook".into(),
            cutaway: false,
            hover: None,
            doomed: None,
            ghost: None,
            cut: HashSet::new(),
            move_in: String::new(),
            hire: String::new(),
            dressed: Default::default(),
            paint: Default::default(),
            ruin: Default::default(),
            part: Default::default(),
            sketch: Default::default(),
            house: Default::default(),
            keep: Default::default(),
            rename: None,
            lines: Default::default(),
            example: false,
            water_seen: 0,
            chart_day: 0,
        }
    }
}

/// A piece about to be placed.
#[derive(Debug, Clone)]
pub struct Placement {
    pub key: &'static str,
    pub style: Style,
    pub cover: Cover,
    pub level: i32,
    /// The piece's kind (`kit::kinds`).
    pub flags: u32,
    /// Its size, where that comes from what it hangs from ([`eave`]); zeros: its own.
    pub size: [f32; 3],
    /// The building it joins (`None` with `new_root`: a new building; else the scene root).
    pub building: Option<Entity>,
    /// A new building's root transform.
    pub new_root: Option<Transform>,
    /// In the building's frame (or the world's).
    pub local: Transform,
    /// In the world, for the ghost.
    pub world: Transform,
    /// The piece itself where the tool has made it already (a house out of parts).
    pub made: Option<KitPiece>,
}

// ----------------------------------------------------------------------------- buildings

/// A building's frame: its root's place and turn (buildings are scene roots).
pub(crate) fn frame(world: &World, b: Entity) -> (DVec3, DQuat) {
    world
        .get::<Transform>(b)
        .map_or((DVec3::ZERO, DQuat::IDENTITY), |t| {
            (t.translation, t.rotation.as_dquat())
        })
}

pub(crate) fn to_local(f: (DVec3, DQuat), p: DVec3) -> DVec3 {
    f.1.inverse() * (p - f.0)
}

pub(crate) fn to_world(f: (DVec3, DQuat), t: Transform) -> Transform {
    Transform {
        translation: f.0 + f.1 * t.translation,
        rotation: f.1.as_quat() * t.rotation,
        scale: t.scale,
    }
}

/// The scene's buildings: roots with a Room.
pub fn buildings(world: &mut World) -> Vec<(Entity, String)> {
    let mut q = world.query_filtered::<(Entity, &Room), (With<InScene>, Without<ChildOf>)>();
    let mut out: Vec<(Entity, String)> = q.iter(world).map(|(e, r)| (e, r.name.clone())).collect();
    out.sort_by_key(|(e, _)| {
        world
            .get::<scene_ops::SceneOrder>(*e)
            .map_or(u64::MAX, |o| o.0)
    });
    out
}

/// A placed kit piece.
#[derive(Debug, Clone)]
pub struct Placed {
    pub entity: Entity,
    pub piece: &'static kit::Piece,
    /// In its building's frame (or the world's for pieces at the scene root).
    pub local: Transform,
}

impl Placed {
    pub fn level(&self) -> i32 {
        kit::level_of(self.local.translation.y)
    }

    pub fn yaw(&self) -> f64 {
        let f = self.local.rotation * Vec3::Z;
        (f.x as f64).atan2(f.z as f64)
    }

    /// The cells it stands on or beside.
    pub fn cells(&self) -> Vec<(i32, i32)> {
        let at = self.local.translation;
        match self.piece.snap {
            Snap::Edge => kit::edge_cells(at, self.yaw()).to_vec(),
            Snap::Corner => Vec::new(),
            _ => vec![kit::cell_of(at)],
        }
    }
}

/// The kit pieces directly under `parent` (`None`: scene roots).
pub fn pieces(world: &mut World, parent: Option<Entity>) -> Vec<Placed> {
    let entities: Vec<Entity> = match parent {
        Some(b) => world
            .get::<Children>(b)
            .map(|c| c.iter().collect())
            .unwrap_or_default(),
        None => scene_ops::scene_roots(world),
    };
    entities
        .into_iter()
        .filter_map(|e| {
            let name = world.get::<Name>(e)?.as_str().to_string();
            let (piece, _) = kit::from_name(&name)?;
            let local = *world.get::<Transform>(e)?;
            Some(Placed {
                entity: e,
                piece,
                local,
            })
        })
        .collect()
}

/// Pieces whose cells make a room: floors indoors, paving and fields outdoors (a market
/// square or the gardens are rooms that are not indoor).
pub fn is_floor(key: &str) -> bool {
    matches!(key, "floor" | "paving" | "plot")
}

/// The floor cells of a building, by storey.
pub fn floors(placed: &[Placed]) -> BTreeMap<i32, Vec<(i32, i32)>> {
    let mut out: BTreeMap<i32, Vec<(i32, i32)>> = BTreeMap::new();
    for p in placed.iter().filter(|p| is_floor(p.piece.key)) {
        out.entry(p.level())
            .or_default()
            .push(kit::cell_of(p.local.translation));
    }
    out
}

/// Whether a building is a yard (paving or fields, no floors): yard pieces join yards,
/// walls and floors join houses.
fn is_yard(placed: &[Placed]) -> bool {
    placed
        .iter()
        .any(|p| matches!(p.piece.key, "paving" | "plot"))
        && !placed.iter().any(|p| p.piece.key == "floor")
}

/// The building a grid piece at `hit` joins: the panel's building when it is next to it,
/// else the nearest of its kind (house or yard) with a cell within one of `hit`'s. Cells are
/// the floors' (or, before there are floors, every piece's).
fn near_building(world: &mut World, tool: &BuildTool, hit: DVec3, yard: bool) -> Option<Entity> {
    let mut best: Option<(i32, Entity)> = None;
    for (b, _) in buildings(world) {
        let placed = pieces(world, Some(b));
        if !placed.is_empty() && is_yard(&placed) != yard {
            continue;
        }
        let f = frame(world, b);
        let (cx, cz) = kit::cell_of(to_local(f, hit));
        let floor_cells: Vec<(i32, i32)> = floors(&placed).into_values().flatten().collect();
        let cells = if floor_cells.is_empty() {
            placed.iter().flat_map(Placed::cells).collect()
        } else {
            floor_cells
        };
        let Some(d) = cells
            .iter()
            .map(|(x, z)| (x - cx).abs().max((z - cz).abs()))
            .min()
        else {
            continue;
        };
        if d > 1 {
            continue;
        }
        let rank = if tool.building == Some(b) { -1 } else { d };
        if best.is_none_or(|(r, _)| rank < r) {
            best = Some((rank, b));
        }
    }
    best.map(|(_, b)| b)
}

/// The building whose floor `hit` stands on, if any.
fn inside_building(world: &mut World, hit: DVec3) -> Option<Entity> {
    for (b, _) in buildings(world) {
        let f = frame(world, b);
        let local = to_local(f, hit);
        let cell = kit::cell_of(local);
        let level = kit::level_of(local.y);
        let placed = pieces(world, Some(b));
        if floors(&placed)
            .get(&level)
            .is_some_and(|cells| cells.contains(&cell))
        {
            return Some(b);
        }
    }
    None
}

/// The grid of the raft under `hit`, if any: its corner (where a building on it starts) and
/// its turn, so houses built on a raft line up with its deck.
pub fn raft_grid(world: &mut World, hit: DVec3) -> Option<(DVec3, DQuat)> {
    let mut q = world.query::<(&KitPiece, &GlobalTransform)>();
    for (k, gt) in q.iter(world) {
        if k.piece != "raft" {
            continue;
        }
        let rot = gt.rotation().as_dquat();
        let local = rot.inverse() * (hit - gt.translation());
        let s = k.size();
        let (hx, hz) = (s.x as f64 * 0.5, s.z as f64 * 0.5);
        if local.x.abs() <= hx + 0.05
            && local.z.abs() <= hz + 0.05
            && local.y > -1.0
            && local.y < 4.0
        {
            return Some((gt.translation() + rot * DVec3::new(-hx, 0.0, -hz), rot));
        }
    }
    None
}

/// The height of still water under `p` (the highest water body whose circle holds it).
pub fn water_level(world: &mut World, p: DVec3) -> Option<f64> {
    let mut q = world.query::<(&engine_water::WaterBody, &GlobalTransform)>();
    let mut best: Option<f64> = None;
    for (body, gt) in q.iter(world) {
        let c = gt.translation();
        let inside = match body.extent {
            engine_water::WaterExtent::Circle { radius } => {
                (DVec3::new(p.x - c.x, 0.0, p.z - c.z)).length() <= radius as f64
            }
            engine_water::WaterExtent::Infinite => true,
            _ => {
                let d = DVec3::new(p.x - c.x, 0.0, p.z - c.z).length();
                d < 2000.0
            }
        };
        if inside && best.is_none_or(|b| c.y > b) {
            best = Some(c.y);
        }
    }
    best
}

/// Where the tool's piece would go for a cursor on `hit`.
pub fn placement(
    world: &mut World,
    tool: &BuildTool,
    hit: DVec3,
    exact: bool,
) -> Option<Placement> {
    let piece = kit::find(tool.piece)?;
    let yaw_t = |s: kit::Snapped| {
        Transform::from_translation(s.at).with_rotation(Quat::from_rotation_y(s.yaw as f32))
    };
    let cover = tool
        .cover
        .unwrap_or_else(|| kit::default_cover(piece.key, tool.style));
    if kit::joins_building(piece) || kit::joins_yard(piece) {
        let building = near_building(world, tool, hit, kit::joins_yard(piece));
        let (f, new_root) = match building {
            Some(b) => (frame(world, b), None),
            None => {
                // On a raft the new building takes the raft's grid; elsewhere the world's.
                let (root, rot) = match raft_grid(world, hit) {
                    Some(f) => f,
                    None => (
                        DVec3::new(
                            (hit.x / CELL).floor() * CELL,
                            hit.y,
                            (hit.z / CELL).floor() * CELL,
                        ),
                        DQuat::IDENTITY,
                    ),
                };
                (
                    (root, rot),
                    Some(Transform::from_translation(root).with_rotation(rot.as_quat())),
                )
            }
        };
        let local = to_local(f, hit);
        let level = tool.level.unwrap_or_else(|| kit::level_of(local.y)).max(0);
        let s = kit::snap(piece.snap, local, tool.turns, level, false);
        let local = yaw_t(s);
        return Some(Placement {
            key: piece.key,
            style: tool.style,
            cover,
            level,
            flags: tool.kind,
            size: [0.0; 3],
            building,
            new_root,
            local,
            world: to_world(f, local),
            made: None,
        });
    }
    if piece.key == "house" {
        let s = kit::snap(piece.snap, hit, tool.turns, 0, exact);
        let (made, at) = crate::town_house::beside(world, tool.house.piece(tool.style), yaw_t(s));
        return Some(Placement {
            key: piece.key,
            style: tool.style,
            cover,
            level: 0,
            flags: made.flags,
            size: made.size,
            building: None,
            new_root: None,
            local: at,
            world: at,
            made: Some(made),
        });
    }
    let (building, f) = if piece.snap == Snap::Free {
        match inside_building(world, hit) {
            Some(b) => (Some(b), frame(world, b)),
            None => (None, (DVec3::ZERO, DQuat::IDENTITY)),
        }
    } else {
        (None, (DVec3::ZERO, DQuat::IDENTITY))
    };
    let local_hit = to_local(f, hit);
    let mut s = kit::snap(piece.snap, local_hit, tool.turns, 0, exact);
    s.at.y = local_hit.y;
    let local = yaw_t(s);
    Some(Placement {
        key: piece.key,
        style: tool.style,
        cover,
        level: kit::level_of(local_hit.y),
        flags: tool.kind,
        size: [0.0; 3],
        building,
        new_root: None,
        local,
        world: to_world(f, local),
        made: None,
    })
}

/// The most a click may miss the edge of an eave by, meters.
const EAVE_REACH: f64 = 1.5;

/// The edge of the eave or balcony the cursor's point `hit` is on or near, going out from it
/// toward the eye: a point just off the edge, as high as the edge is, and what is straight
/// under it (the ground, a barrel's water). `under` finds the surface below a point. `None`
/// where there is no such drop.
pub(crate) fn eave(
    hit: DVec3,
    eye: DVec3,
    under: &mut dyn FnMut(DVec3) -> Option<DVec3>,
) -> Option<(DVec3, DVec3)> {
    let out = (eye - hit).with_y(0.0).normalize_or_zero();
    let mut edge = hit.y;
    let mut off = 0.06;
    while off < EAVE_REACH {
        let over = hit.with_y(edge + 0.25) + out * off;
        let under = under(over)?;
        if edge - under.y > 1.2 {
            return Some((over.with_y(edge), under));
        }
        // Still over the roof: follow it down, or up, to its edge.
        edge = under.y;
        off += 0.12;
    }
    None
}

/// Pieces that take each other's place: a door wall put on a wall replaces it.
fn slot(key: &str) -> &str {
    match key {
        "wall" | "door" | "window" | "shop" | "balcony" | "arch" | "half" => "wall",
        "paving" | "plot" => "ground",
        k => k,
    }
}

fn same_place(a: &Transform, b: &Transform, edge: bool) -> bool {
    if (a.translation - b.translation).length() > 0.02 {
        return false;
    }
    if !edge {
        return true;
    }
    // Edges match whichever way they face.
    let (fa, fb) = (a.rotation * Vec3::Z, b.rotation * Vec3::Z);
    fa.dot(fb).abs() > 0.99
}

fn to_value(v: &impl Serialize) -> Value {
    serde_json::to_value(v).unwrap_or(Value::Null)
}

/// "House 3" (or "Square 2", "Field 1") for the next building started by `key`.
fn next_building_name(world: &mut World, key: &str) -> String {
    let base = match key {
        "paving" => "Square",
        "plot" => "Field",
        "fence" => "Yard",
        _ => "House",
    };
    let names: HashSet<String> = buildings(world)
        .iter()
        .filter_map(|(e, _)| world.get::<Name>(*e).map(|n| n.as_str().to_string()))
        .collect();
    (1..)
        .map(|i| format!("{base} {i}"))
        .find(|n| !names.contains(n))
        .unwrap_or_default()
}

/// A place id no room has yet.
pub fn free_room_name(world: &mut World, wanted: &str) -> String {
    let taken: HashSet<String> = buildings(world).into_iter().map(|(_, n)| n).collect();
    if !taken.contains(wanted) {
        return wanted.to_string();
    }
    (2..)
        .map(|i| format!("{wanted}_{i}"))
        .find(|n| !taken.contains(n))
        .unwrap_or_default()
}

/// Make a building root: a named room with no boxes yet. Returns it and its undo command.
pub fn new_building(
    world: &mut World,
    tool: &BuildTool,
    at: Transform,
    key: &str,
) -> (Entity, Command) {
    let name = next_building_name(world, key);
    let town = crate::build_ui::slug(&tool.town);
    let room_name = free_room_name(
        world,
        &format!(
            "{}.{}",
            if town.is_empty() { "town" } else { &town },
            crate::build_ui::slug(&name)
        ),
    );
    let mut components = Map::new();
    components.insert("Transform".into(), to_value(&at));
    components.insert(
        "Room".into(),
        to_value(&Room {
            name: room_name.clone(),
            boxes: Vec::new(),
            indoor: false,
            reverb_s: 0.6,
            exposure_ev: -0.7,
            priority: 0,
        }),
    );
    components.insert(
        "Building".into(),
        to_value(&Building {
            place: room_name.clone(),
            name: name.clone(),
            use_: match key {
                "paving" | "fence" => BuildingUse::Yard,
                "plot" => BuildingUse::Farm,
                _ => BuildingUse::Home,
            },
            household: String::new(),
        }),
    );
    let doc = EntityDoc {
        name: Some(name),
        components,
        children: Vec::new(),
    };
    let b = scene_ops::spawn_doc_tree(world, &doc, None);
    let cmd = Command::Spawned {
        saved: scene_ops::save_entity(world, b),
        parent: None,
    };
    (b, cmd)
}

/// A building's look seed (0..25: its plaster and paint colours), from its room's name so
/// every piece of it agrees.
pub fn building_seed(world: &World, b: Option<Entity>) -> u32 {
    let name = b
        .and_then(|b| world.get::<Room>(b))
        .map_or("", |r| r.name.as_str());
    let mut h: u32 = 0x811c_9dc5;
    for c in name.bytes() {
        h = (h ^ c as u32).wrapping_mul(0x0100_0193);
    }
    h % 25
}

/// A piece's seed: its building's colours, and one of four stone and plank layouts picked by
/// where it stands (equal pieces share meshes, so a street draws few).
pub fn piece_seed(base: u32, local: &Transform) -> u32 {
    let t = local.translation;
    let k = ((t.x * 7.0).round() as i64 * 31
        + (t.z * 13.0).round() as i64 * 17
        + (t.y * 3.0).round() as i64)
        .rem_euclid(4) as u32;
    base + 25 * k
}

/// Spawn one piece under `parent`, as an undo command.
pub fn spawn_kit(
    world: &mut World,
    piece: &KitPiece,
    local: Transform,
    parent: Option<Entity>,
) -> (Entity, Command) {
    let doc = kit::doc(piece, local);
    let e = scene_ops::spawn_doc_tree(world, &doc, parent);
    let cmd = Command::Spawned {
        saved: scene_ops::save_entity(world, e),
        parent,
    };
    (e, cmd)
}

/// Spawn the tool's kind of piece (`key` in `style`, the cover it gets) under `parent`.
#[allow(clippy::too_many_arguments)]
fn spawn_piece(
    world: &mut World,
    key: &str,
    style: Style,
    cover: Cover,
    level: i32,
    flags: u32,
    local: Transform,
    parent: Option<Entity>,
) -> (Entity, Command) {
    let seed = piece_seed(building_seed(world, parent), &local);
    let piece = kit::piece(key, style, level)
        .cover(cover)
        .seed(seed)
        .flags(flags);
    spawn_kit(world, &piece, local, parent)
}

pub(crate) fn despawn_piece(world: &mut World, e: Entity) -> Command {
    let parent = world.get::<ChildOf>(e).map(|c| c.parent());
    let saved = scene_ops::save_entity(world, e);
    world.entity_mut(e).despawn();
    Command::Despawned { saved, parent }
}

/// Put a piece down: a new building first when it starts one, the piece it replaces out,
/// corner posts at a new wall's ends, then the building's room brought up to date. One undo
/// step; returns the piece.
pub fn place(world: &mut World, editor: &mut Editor, p: &Placement) -> Option<Entity> {
    let piece = kit::find(p.key)?;
    let mut commands = Vec::new();
    let building = match (p.building, p.new_root) {
        (Some(b), _) => Some(b),
        (None, Some(root)) => {
            let (b, cmd) = new_building(world, &editor.build, root, p.key);
            commands.push(cmd);
            Some(b)
        }
        (None, None) => None,
    };
    let siblings = pieces(world, building);
    for old in &siblings {
        if slot(old.piece.key) == slot(piece.key)
            && piece.snap != Snap::Free
            && same_place(&old.local, &p.local, piece.snap == Snap::Edge)
        {
            commands.push(despawn_piece(world, old.entity));
        }
    }
    let (e, cmd) = if let Some(made) = &p.made {
        editor.build.house.next();
        let (e, mut all) = crate::town_house::put_up(world, &[(made.clone(), p.local)]);
        let Some(cmd) = all.pop() else { return e };
        commands.extend(all);
        (e?, cmd)
    } else if p.size == [0.0; 3] {
        spawn_piece(
            world, p.key, p.style, p.cover, p.level, p.flags, p.local, building,
        )
    } else {
        let seed = piece_seed(building_seed(world, building), &p.local);
        let fitted = kit::piece(p.key, p.style, p.level)
            .cover(p.cover)
            .seed(seed)
            .flags(p.flags)
            .sized(p.size);
        spawn_kit(world, &fitted, p.local, building)
    };
    commands.push(cmd);
    if slot(piece.key) == "wall" && piece.key != "half" && building.is_some() {
        let yaw = {
            let f = p.local.rotation * Vec3::Z;
            (f.x as f64).atan2(f.z as f64)
        };
        for end in kit::edge_ends(p.local.translation, yaw) {
            let has = siblings
                .iter()
                .any(|s| s.piece.key == "corner" && (s.local.translation - end).length() < 0.02);
            if !has {
                let (_, cmd) = spawn_piece(
                    world,
                    "corner",
                    p.style,
                    p.cover,
                    p.level,
                    0,
                    Transform::from_translation(end),
                    building,
                );
                commands.push(cmd);
            }
        }
    }
    if let Some(b) = building {
        commands.extend(sync(world, b));
        editor.build.building = Some(b);
    }
    let t = editor::now(world);
    let label = format!("Build {}", kit::name(piece, p.style));
    editor
        .history
        .record(world, Command::Group(label, commands), t);
    Some(e)
}

/// Where the tool's blueprint would go for a cursor on `hit`: its frame's origin and turn,
/// the footprint centered on the cursor (on the world's 4 m grid, or a raft's; floating ones
/// anywhere, at the water line).
pub fn blueprint_at(
    world: &mut World,
    tool: &BuildTool,
    hit: DVec3,
    exact: bool,
) -> Option<Transform> {
    let bp = crate::town_blueprints::find(tool.blueprint?)?;
    let plan = crate::town_blueprints::plan_varied(
        bp.key,
        tool.bp_size,
        tool.style,
        tool.cover,
        tool.hip,
        tool.variant,
    );
    frame_at(world, tool.turns, plan.footprint, bp.floats, hit, exact)
}

/// Where the frame of something `footprint` meters large goes for a cursor on `hit`: see
/// [`blueprint_at`].
pub fn frame_at(
    world: &mut World,
    turns: u8,
    footprint: [f64; 2],
    floats: bool,
    hit: DVec3,
    exact: bool,
) -> Option<Transform> {
    let yaw = turns as f64 * std::f64::consts::FRAC_PI_2;
    let rot = DQuat::from_rotation_y(yaw);
    let half = DVec3::new(footprint[0] * 0.5, 0.0, footprint[1] * 0.5);
    if floats {
        let y = water_level(world, hit).map_or(hit.y, |w| w.max(hit.y)) + 0.6;
        let mut at = hit - rot * half;
        if !exact {
            at.x = (at.x / kit::FINE).round() * kit::FINE;
            at.z = (at.z / kit::FINE).round() * kit::FINE;
        }
        at.y = y;
        return Some(Transform::from_translation(at).with_rotation(rot.as_quat()));
    }
    if let Some((corner, raft_rot)) = raft_grid(world, hit) {
        // On a raft: its grid, its turn and the blueprint's quarter turns.
        let local = raft_rot.inverse() * (hit - corner) - rot * half;
        let snapped = DVec3::new(
            (local.x / CELL).round() * CELL,
            0.0,
            (local.z / CELL).round() * CELL,
        );
        let at = corner + raft_rot * snapped;
        return Some(Transform::from_translation(at).with_rotation((raft_rot * rot).as_quat()));
    }
    let mut at = hit - rot * half;
    if !exact {
        at.x = (at.x / CELL).round() * CELL;
        at.z = (at.z / CELL).round() * CELL;
    }
    at.y = hit.y;
    Some(Transform::from_translation(at).with_rotation(rot.as_quat()))
}

/// How the tool's blueprint sits on the ground with its frame at `root`; `None` for what
/// floats, stands on a raft or is no building.
fn blueprint_lot(
    world: &mut World,
    tool: &BuildTool,
    root: &Transform,
) -> Option<crate::town_settle::Lot> {
    let bp = crate::town_blueprints::find(tool.blueprint?)?;
    if bp.floats || raft_grid(world, root.translation + DVec3::Y * 0.05).is_some() {
        return None;
    }
    let size = if bp.sized { tool.bp_size } else { bp.size };
    let plan = crate::town_blueprints::plan_varied(
        bp.key,
        size,
        tool.style,
        tool.cover,
        tool.hip,
        tool.variant,
    );
    plan.building.as_ref()?;
    let look = (tool.style, tool.cover, tool.hip);
    let wide = DVec2::from_array(plan.footprint);
    crate::town_settle::by_hand(world, bp.key, size, look, root, wide)
}

/// Stamp the tool's blueprint with its frame at `root`: a new building (room, use, name) with
/// every piece as its child, or loose pieces for towers and gates. One undo step.
pub fn stamp(world: &mut World, editor: &mut Editor, root: Transform) -> Option<Entity> {
    let tool = &editor.build;
    let bp = crate::town_blueprints::find(tool.blueprint?)?;
    let plan = crate::town_blueprints::plan_varied(
        bp.key,
        tool.bp_size,
        tool.style,
        tool.cover,
        tool.hip,
        tool.variant,
    );
    let lot = blueprint_lot(world, &editor.build, &root);
    let mut commands = Vec::new();
    let made = match plan.building.clone() {
        Some(_) if lot.is_some() => {
            let b = lot.and_then(|lot| {
                let tool = &editor.build;
                crate::town_settle::put_up(world, tool, &lot, plan.clone(), false, &mut commands)
            });
            editor.build.building = b;
            b
        }
        Some((name, use_)) => {
            let (b, cmd) = new_building_named(world, &editor.build, root, name, use_);
            commands.push(cmd);
            let base = building_seed(world, Some(b));
            for it in plan.clone().seeded(base).items {
                let (_, cmd) = spawn_kit(world, &it.piece, it.at, Some(b));
                commands.push(cmd);
            }
            commands.extend(sync(world, b));
            editor.build.building = Some(b);
            Some(b)
        }
        None => {
            let f = (root.translation, root.rotation.as_dquat());
            let base = (root.translation.x.abs() as u32 * 7 + root.translation.z.abs() as u32) % 25;
            let mut first = None;
            for it in plan.clone().seeded(base).items {
                let (e, cmd) = spawn_kit(world, &it.piece, to_world(f, it.at), None);
                first.get_or_insert(e);
                commands.push(cmd);
            }
            first
        }
    };
    let t = editor::now(world);
    editor.history.record(
        world,
        Command::Group(format!("Build {}", bp.label), commands),
        t,
    );
    editor.info(t, format!("Built a {} from its blueprint · every piece stays a piece: Ctrl+click takes one out, a click on a wall swaps it", bp.label.to_lowercase()));
    made
}

/// [`new_building`] with a name and use given (blueprints).
pub fn new_building_named(
    world: &mut World,
    tool: &BuildTool,
    at: Transform,
    base: &str,
    use_: BuildingUse,
) -> (Entity, Command) {
    let names: HashSet<String> = buildings(world)
        .iter()
        .filter_map(|(e, _)| world.get::<Name>(*e).map(|n| n.as_str().to_string()))
        .collect();
    let name = (1..)
        .map(|i| format!("{base} {i}"))
        .find(|n| !names.contains(n))
        .unwrap_or_default();
    let town = crate::build_ui::slug(&tool.town);
    let slug = crate::build_ui::slug(&name);
    let wanted = match use_ {
        // The days find markets by a name starting "market", inns by "inn".
        BuildingUse::Yard if base == "Market" => {
            format!("market_{}", slug.trim_start_matches("market_"))
        }
        BuildingUse::Tavern => format!(
            "{}.{}_inn",
            if town.is_empty() { "town" } else { &town },
            slug
        ),
        _ => format!("{}.{}", if town.is_empty() { "town" } else { &town }, slug),
    };
    let room_name = free_room_name(world, &wanted);
    let mut components = Map::new();
    components.insert("Transform".into(), to_value(&at));
    components.insert(
        "Room".into(),
        to_value(&Room {
            name: room_name.clone(),
            boxes: Vec::new(),
            indoor: false,
            reverb_s: 0.6,
            exposure_ev: -0.7,
            priority: 0,
        }),
    );
    components.insert(
        "Building".into(),
        to_value(&Building {
            place: room_name,
            name: name.clone(),
            use_,
            household: String::new(),
        }),
    );
    let doc = EntityDoc {
        name: Some(name),
        components,
        children: Vec::new(),
    };
    let b = scene_ops::spawn_doc_tree(world, &doc, None);
    let cmd = Command::Spawned {
        saved: scene_ops::save_entity(world, b),
        parent: None,
    };
    (b, cmd)
}

/// A castle wall run from `a` to `b` on the ground: the curtain between the two towers'
/// faces, and a tower at `b` (and at `a` when it starts the wall). One undo step.
pub fn draw_wall(world: &mut World, editor: &mut Editor, a: Option<DVec3>, b: DVec3) {
    let mut commands = Vec::new();
    let tower = KitPiece::new("tower", Style::Castle).cover(Cover::Slate);
    let r = tower.size().x as f64 * 0.5;
    let seed =
        |p: DVec3| ((p.x * 3.0).round() as i64 + (p.z * 5.0).round() as i64).rem_euclid(97) as u32;
    if a.is_none() {
        let (_, cmd) = spawn_kit(
            world,
            &tower.clone().seed(seed(b)),
            Transform::from_translation(b),
            None,
        );
        commands.push(cmd);
    }
    if let Some(a) = a {
        let d = DVec3::new(b.x - a.x, 0.0, b.z - a.z);
        let len = d.length();
        if len > r * 2.0 + 0.5 {
            let yaw = (-d.z).atan2(d.x);
            let mid = DVec3::new((a.x + b.x) * 0.5, a.y.min(b.y), (a.z + b.z) * 0.5);
            let run = (len - r * 1.4) as f32;
            let wall = KitPiece::new("curtain", Style::Castle)
                .sized([run, 0.0, 0.0])
                .seed(seed(mid));
            let t =
                Transform::from_translation(mid).with_rotation(Quat::from_rotation_y(yaw as f32));
            let (_, cmd) = spawn_kit(world, &wall, t, None);
            commands.push(cmd);
        }
        let (_, cmd) = spawn_kit(
            world,
            &tower.seed(seed(b)),
            Transform::from_translation(b),
            None,
        );
        commands.push(cmd);
    }
    let t = editor::now(world);
    editor.history.record(
        world,
        Command::Group("Build castle wall".into(), commands),
        t,
    );
}

/// The tool's spanning piece (`kit::spans`) as it would run from `a` to `b`, and where:
/// `None` when the two are too close.
/// A generated model the palette offers: a whole building, a boat, a crate of goods.
#[derive(Debug, Clone, PartialEq)]
pub struct CityModel {
    /// Its asset key ("fetched/city/vantress/parts/tenement.glb").
    pub key: String,
    pub label: String,
    /// The city it was made for (its folder).
    pub city: String,
    /// Width, height and depth in meters, where the folder's `sizes.txt` gives them.
    pub size: Option<[f32; 3]>,
}

impl CityModel {
    /// A building (taller than a tall man can reach), not a thing that stands on a deck.
    pub fn building(&self) -> bool {
        self.size.is_some_and(|s| s[1] >= 4.5)
    }
}

/// The generated models this machine has: `fetched/city/<city>/parts/<name>.glb` under the
/// asset `root`, sized by that folder's `sizes.txt` ("name width height depth" a line).
/// They are kept out of git, so a machine without them gets an empty list and no palette
/// rows. By city, then buildings before small things, then by name.
pub fn city_models(root: &std::path::Path) -> Vec<CityModel> {
    let mut out = Vec::new();
    let Ok(cities) = std::fs::read_dir(root.join("fetched/city")) else {
        return out;
    };
    for city in cities.flatten() {
        let dir = city.path().join("parts");
        let Ok(files) = std::fs::read_dir(&dir) else {
            continue;
        };
        let city = city.file_name().to_string_lossy().into_owned();
        let sizes = std::fs::read_to_string(dir.join("sizes.txt")).unwrap_or_default();
        let size_of = |name: &str| {
            sizes.lines().find_map(|line| {
                let mut words = line.split_whitespace();
                if words.next() != Some(name) {
                    return None;
                }
                let n: Vec<f32> = words.filter_map(|w| w.parse().ok()).collect();
                (n.len() == 3).then(|| [n[0], n[1], n[2]])
            })
        };
        for file in files.flatten() {
            let path = file.path();
            let (Some(stem), true) = (
                path.file_stem().and_then(|s| s.to_str()),
                path.extension().is_some_and(|e| e == "glb"),
            ) else {
                continue;
            };
            out.push(CityModel {
                key: format!("fetched/city/{city}/parts/{stem}.glb"),
                label: capitalized(&stem.replace('_', " ")),
                city: city.clone(),
                size: size_of(stem),
            });
        }
    }
    out.sort_by(|a, b| (&a.city, !a.building(), &a.label).cmp(&(&b.city, !b.building(), &b.label)));
    out
}

/// Where a click would put the tool's model for a cursor on `hit`: standing on the point (a
/// deck, the ground, the water), on the fine grid unless `exact`, turned by the tool's
/// quarter turns. With "Vary" on, each one is also turned a few degrees and made a few
/// percent bigger or smaller, so a row of the same house is not a row of copies.
pub fn model_at(tool: &BuildTool, hit: DVec3, exact: bool) -> Transform {
    let mut at = hit;
    if !exact {
        at.x = (at.x / kit::FINE).round() * kit::FINE;
        at.z = (at.z / kit::FINE).round() * kit::FINE;
    }
    let mut yaw = tool.turns as f32 * std::f32::consts::FRAC_PI_2;
    let mut scale = 1.0;
    if tool.variant != 0 {
        let unit = |shift: u32| ((tool.variant >> shift) % 1000) as f32 / 999.0 - 0.5;
        yaw += unit(4) * 0.14;
        scale += unit(14) * 0.12;
    }
    Transform::from_translation(at)
        .with_rotation(Quat::from_rotation_y(yaw))
        .with_scale(Vec3::splat(scale))
}

/// Place generated model `key` at `at`, as one undo step.
pub fn place_model(
    world: &mut World,
    editor: &mut Editor,
    key: &str,
    at: Transform,
) -> Option<Entity> {
    let t = editor::now(world);
    let e = match crate::models::spawn_copy(world, key, at, None) {
        Ok(e) => e,
        Err(err) => {
            editor.error(t, format!("Could not place {key}: {err}"));
            return None;
        }
    };
    let saved = scene_ops::save_entity(world, e);
    editor.history.record(
        world,
        Command::Spawned {
            saved,
            parent: None,
        },
        t,
    );
    let name = crate::models::display_name(key);
    editor.info(
        t,
        format!("Placed a {name} · Ctrl+click takes it out, Ctrl+Z undoes"),
    );
    // The next one of a varied row is a different one.
    let variant = &mut editor.build.variant;
    if *variant != 0 {
        *variant = variant.wrapping_mul(1_664_525).wrapping_add(1_013_904_223) | 1;
    }
    Some(e)
}

/// Where a click would put ward `k`'s first raft for a cursor on `hit`: the ward's middle
/// under the cursor, on the grid of rafts unless `exact` (so that wards stamped side by side
/// line up, a hand's width of water between them), at the water's level there, or on the
/// ground where there is no water.
pub fn ward_at(world: &mut World, k: usize, hit: DVec3, exact: bool) -> DVec3 {
    let (east, south) = crate::shots_vantress_city::WARD_PITCH;
    let (cols, rows) = crate::shots_vantress_city::ward_span(k);
    let mut x = hit.x - cols.saturating_sub(1) as f64 * east * 0.5;
    let mut z = hit.z - rows.saturating_sub(1) as f64 * south * 0.5;
    if !exact {
        x = (x / east).round() * east;
        z = (z / south).round() * south;
    }
    let y = water_level(world, hit).unwrap_or(hit.y);
    DVec3::new(x, y, z)
}

/// Stamp ward `k` with its first raft at `at` (`ward_at`), as one undo step: everything it
/// is made of goes under one root named after the ward, so it moves and is taken out as a
/// whole. The next one is rolled differently.
pub fn place_ward(world: &mut World, editor: &mut Editor, k: usize, at: DVec3) -> Option<Entity> {
    let t = editor::now(world);
    let &(_, name, _) = crate::shots_vantress_city::WARDS.get(k)?;
    let before: HashSet<Entity> = scene_ops::scene_roots(world).into_iter().collect();
    let seed = editor
        .build
        .ward_roll
        .wrapping_add(editor.build.turns as u32 * 977);
    let Some(houses) = crate::shots_vantress_city::stamp_ward(world, k, at, seed) else {
        editor.error(
            t,
            "A ward is built of the generated models, and this machine has none of them",
        );
        return None;
    };
    let mut components = serde_json::Map::new();
    components.insert(
        "Transform".into(),
        serde_json::to_value(Transform::from_translation(at)).unwrap_or_default(),
    );
    let doc = engine::core::scene::EntityDoc {
        name: Some(name.to_string()),
        components,
        children: Vec::new(),
    };
    let root = scene_ops::spawn_doc_lenient(world, &doc, None);
    let made: Vec<Entity> = scene_ops::scene_roots(world)
        .into_iter()
        .filter(|e| *e != root && !before.contains(e))
        .collect();
    for &e in &made {
        if let Some(mut own) = world.get_mut::<Transform>(e) {
            own.translation -= at;
        }
        world.entity_mut(e).insert(ChildOf(root));
    }
    let saved = scene_ops::save_entity(world, root);
    editor.history.record(
        world,
        Command::Spawned {
            saved,
            parent: None,
        },
        t,
    );
    let rafts = crate::shots_vantress_city::ward_decks(k).len();
    editor.info(
        t,
        format!("Built {name}: {houses} houses on {rafts} rafts · R rolls another · Ctrl+Z undoes"),
    );
    let roll = &mut editor.build.ward_roll;
    *roll = roll.wrapping_mul(1_664_525).wrapping_add(1_013_904_223) | 1;
    Some(root)
}

/// The model itself as the ghost under the cursor: in the world but not in the scene (never
/// saved, never picked).
fn model_ghost(world: &mut World, key: &str, at: Transform) -> Option<Entity> {
    let root = crate::models::spawn_copy(world, key, at, None).ok()?;
    let mut stack = vec![root];
    while let Some(e) = stack.pop() {
        if let Some(children) = world.get::<Children>(e) {
            stack.extend(children.iter());
        }
        world.entity_mut(e).remove::<InScene>().insert(EditorOnly);
    }
    world
        .entity_mut(root)
        .remove::<(scene_ops::SceneOrder, crate::models::Model)>()
        .insert(Name::new("Build ghost"));
    Some(root)
}

/// The placed model `e` is part of (its root), for Ctrl+click.
pub fn model_of(world: &World, mut e: Entity) -> Option<Entity> {
    loop {
        if world.get::<crate::models::Model>(e).is_some() && world.get::<InScene>(e).is_some() {
            return Some(e);
        }
        e = world.get::<ChildOf>(e)?.parent();
    }
}

fn span_piece(tool: &BuildTool, a: DVec3, b: DVec3) -> Option<(KitPiece, Transform)> {
    let info = kit::find(tool.piece)?;
    let cover = tool
        .cover
        .unwrap_or_else(|| kit::default_cover(info.key, tool.style));
    let piece = kit::piece(info.key, tool.style, 0)
        .cover(cover)
        .flags(tool.kind);
    kit::span(piece, a, b)
}

/// Draw the tool's spanning piece from `a` to `b`: a bridge, a walk on piles, a ferry, a
/// gangway, a catwalk or a rope line as long as the gap (a rope line's far end as high as
/// `b`). One undo step; `None` when the two are too close for the piece.
pub fn span(world: &mut World, editor: &mut Editor, a: DVec3, b: DVec3) -> Option<Entity> {
    let info = kit::find(editor.build.piece)?;
    let (piece, at) = span_piece(&editor.build, a, b)?;
    // Its planks' and ropes' layout from where it stands, as for every piece.
    let seed = piece_seed(0, &at);
    let (e, cmd) = spawn_kit(world, &piece.seed(seed), at, None);
    let t = editor::now(world);
    let label = format!("Build {}", kit::name(info, editor.build.style));
    editor
        .history
        .record(world, Command::Group(label, vec![cmd]), t);
    Some(e)
}

/// Builds the row of houses drawn from `a` to `b`, as one undo step; how many there are.
pub fn house_row(world: &mut World, editor: &mut Editor, a: DVec3, b: DVec3) -> usize {
    let tool = &editor.build;
    let row = tool.house.row_of(tool.style, a, b, tool.house.eye);
    if row.is_empty() {
        return 0;
    }
    let (_, commands) = crate::town_house::put_up(world, &row);
    editor.build.house.next();
    let t = editor::now(world);
    let label = format!("Build a row of {} houses", row.len());
    editor
        .history
        .record(world, Command::Group(label, commands), t);
    row.len()
}

/// The style most of a building's walls are in at `level` (its own style for the roof's
/// gables); timber when it has none.
pub(crate) fn wall_style(world: &World, placed: &[Placed], level: i32) -> Style {
    let mut count = [0usize; 4];
    for p in placed
        .iter()
        .filter(|p| p.level() == level && matches!(slot(p.piece.key), "wall"))
    {
        let style = world
            .get::<KitPiece>(p.entity)
            .map(|k| k.style)
            .or_else(|| {
                world
                    .get::<Name>(p.entity)
                    .and_then(|n| kit::from_name(n.as_str()))
                    .map(|(_, s)| s)
            })
            .unwrap_or(Style::Timber);
        count[Style::ALL.iter().position(|s| *s == style).unwrap_or(0)] += 1;
    }
    let best = (0..4).max_by_key(|&i| (count[i], i == 0)).unwrap_or(0);
    if count[best] == 0 {
        Style::Timber
    } else {
        Style::ALL[best]
    }
}

/// The outside edges of a set of cells: where each edge's middle is (y = 0) and the turn that
/// faces a piece on it outwards.
pub fn perimeter(cells: &[(i32, i32)]) -> Vec<(DVec3, f64)> {
    use std::f64::consts::{FRAC_PI_2, PI};
    let set: HashSet<(i32, i32)> = cells.iter().copied().collect();
    let mut out = Vec::new();
    let mut sorted: Vec<(i32, i32)> = set.iter().copied().collect();
    sorted.sort_unstable();
    for (x, z) in sorted {
        let (fx, fz) = (x as f64 * CELL, z as f64 * CELL);
        let h = CELL * 0.5;
        for (dx, dz, at, yaw) in [
            (0, 1, DVec3::new(fx + h, 0.0, fz + CELL), 0.0),
            (0, -1, DVec3::new(fx + h, 0.0, fz), PI),
            (1, 0, DVec3::new(fx + CELL, 0.0, fz + h), FRAC_PI_2),
            (-1, 0, DVec3::new(fx, 0.0, fz + h), -FRAC_PI_2),
        ] {
            if !set.contains(&(x + dx, z + dz)) {
                out.push((at, yaw));
            }
        }
    }
    out
}

/// Roof a building to fit: the roofs, gables and battlements on its top take out, and one
/// roof put over each rectangle of its top floor, the ridge along the rectangle's longer side,
/// laid in the tool's covering (or the walls' own), gabled in the top storey's wall style or
/// hipped; castle walls get a flat flagstone roof behind battlements instead. One undo step;
/// returns how many roofs.
pub fn roof_building(world: &mut World, editor: &mut Editor, b: Entity) -> usize {
    let placed = pieces(world, Some(b));
    let fl = floors(&placed);
    let Some(&top) = fl.keys().rfind(|l| **l >= 0) else {
        return 0;
    };
    // Over every storey's floor: a stairwell left open above still gets its roof.
    let mut cells: Vec<(i32, i32)> = fl
        .iter()
        .filter(|(l, _)| **l >= 0)
        .flat_map(|(_, c)| c.iter().copied())
        .collect();
    cells.sort_unstable();
    cells.dedup();
    let roof_level = top + 1;
    let style = wall_style(world, &placed, top);
    let cover = editor.build.cover.unwrap_or_else(|| style.cover());
    let castle = style == Style::Castle;
    let flags = if castle {
        engine_kit::pieces::roofs::FLAT
    } else if editor.build.hip {
        engine_kit::pieces::roofs::HIP
    } else {
        0
    };
    let base = building_seed(world, Some(b));
    let mut commands = Vec::new();
    for p in &placed {
        if matches!(p.piece.key, "roof" | "gable" | "battlement") && p.level() >= roof_level {
            commands.push(despawn_piece(world, p.entity));
        }
    }
    let rects = kit::rectangles(&cells);
    let mut ridge = 0.0f64;
    for &(x0, z0, x1, z1) in &rects {
        let (w, d) = ((x1 - x0 + 1) as f64 * CELL, (z1 - z0 + 1) as f64 * CELL);
        let mid = DVec3::new(
            x0 as f64 * CELL + w * 0.5,
            roof_level as f64 * LEVEL,
            z0 as f64 * CELL + d * 0.5,
        );
        // The ridge runs along the longer side.
        let (len, span, yaw) = if w >= d {
            (w, d, 0.0)
        } else {
            (d, w, std::f32::consts::FRAC_PI_2)
        };
        let local = Transform::from_translation(mid).with_rotation(Quat::from_rotation_y(yaw));
        let piece = KitPiece::new("roof", style)
            .cover(cover)
            .sized([len as f32, 0.0, span as f32])
            .level(roof_level)
            .flags(flags)
            .seed(base);
        let (_, cmd) = spawn_kit(world, &piece, local, Some(b));
        commands.push(cmd);
        if !castle {
            ridge = ridge.max(engine_kit::pieces::roofs::rise(span as f32, cover) as f64);
        }
    }
    if castle {
        for (at, yaw) in perimeter(&cells) {
            let local = Transform::from_translation(at + DVec3::Y * (roof_level as f64 * LEVEL))
                .with_rotation(Quat::from_rotation_y(yaw as f32));
            let piece = KitPiece::new("battlement", Style::Castle)
                .level(roof_level)
                .seed(piece_seed(base, &local));
            let (_, cmd) = spawn_kit(world, &piece, local, Some(b));
            commands.push(cmd);
        }
    }
    // Chimneys rise a metre above the new ridge, so a taller house does not bury them.
    let top_y = ridge + roof_level as f64 * LEVEL;
    for p in &placed {
        if p.piece.key != "chimney" {
            continue;
        }
        let height = (top_y + 1.0 - p.local.translation.y).max(6.4) as f32;
        let old = world.get::<KitPiece>(p.entity).cloned();
        commands.push(despawn_piece(world, p.entity));
        let piece = old
            .unwrap_or_else(|| KitPiece::new("chimney", style))
            .sized([0.0, height, 0.0]);
        let (_, cmd) = spawn_kit(world, &piece, p.local, Some(b));
        commands.push(cmd);
    }
    commands.extend(sync(world, b));
    let t = editor::now(world);
    let name = scene_ops::label(world, b);
    editor
        .history
        .record(world, Command::Group(format!("Roof {name}"), commands), t);
    let how = if castle {
        "flat, behind battlements".to_string()
    } else {
        format!(
            "{}, {} at {:.0}°",
            if editor.build.hip { "hipped" } else { "gabled" },
            cover.label().to_lowercase(),
            engine_kit::pieces::roofs::pitch(cover).to_degrees()
        )
    };
    editor.info(
        t,
        format!(
            "Roofed {name}: {} roof{} over storey {top}, {how}",
            rects.len(),
            if rects.len() == 1 { "" } else { "s" },
        ),
    );
    rects.len()
}

/// The kit piece `e` is part of (itself, or the ancestor that is a piece).
pub fn piece_of(world: &World, mut e: Entity) -> Option<Entity> {
    loop {
        if world.get::<Name>(e).is_some_and(|n| {
            kit::from_name(n.as_str()).is_some()
                || crate::town_lines::from_name(n.as_str()).is_some()
        }) && world.get::<InScene>(e).is_some()
        {
            return Some(e);
        }
        e = world.get::<ChildOf>(e)?.parent();
    }
}

/// Take a piece out (Ctrl+click), as one undo step.
pub fn remove(world: &mut World, editor: &mut Editor, e: Entity) {
    let building = world
        .get::<ChildOf>(e)
        .map(|c| c.parent())
        .filter(|b| world.get::<Room>(*b).is_some());
    let label = format!("Remove {}", scene_ops::label(world, e));
    let mut commands = vec![despawn_piece(world, e)];
    if let Some(b) = building {
        commands.extend(sync(world, b));
    }
    editor.selection.retain(|&s| s != e);
    let t = editor::now(world);
    editor
        .history
        .record(world, Command::Group(label, commands), t);
}

/// Set a registered component now and return the undo command, if it changes anything.
pub fn set_component(world: &mut World, e: Entity, name: &str, after: Value) -> Option<Command> {
    let entry = world
        .resource::<engine::core::registry::TypeRegistry>()
        .component(name)
        .cloned()?;
    let before = (entry.get)(world, e);
    if before.as_ref() == Some(&after) {
        return None;
    }
    let cmd = Command::Component {
        entity: e,
        name: name.into(),
        before,
        after: Some(after),
    };
    match cmd.run_now(world) {
        Ok(_) => Some(cmd),
        Err(err) => {
            engine::core::log::warn!("town: {name}: {err}");
            None
        }
    }
}

/// Room boxes for floor cells, in the building's frame.
pub fn room_boxes(floors: &BTreeMap<i32, Vec<(i32, i32)>>) -> Vec<RoomBox> {
    let c = CELL as f32;
    let h = LEVEL as f32;
    let mut out = Vec::new();
    for (&level, cells) in floors {
        for (x0, z0, x1, z1) in kit::rectangles(cells) {
            let (w, d) = ((x1 - x0 + 1) as f32 * c, (z1 - z0 + 1) as f32 * c);
            out.push(RoomBox {
                center: Vec3::new(
                    x0 as f32 * c + w * 0.5,
                    level as f32 * h + h * 0.5,
                    z0 as f32 * c + d * 0.5,
                ),
                half_extents: Vec3::new(w * 0.5, h * 0.5, d * 0.5),
            });
        }
    }
    out
}

fn in_boxes(boxes: &[RoomBox], p: Vec3) -> bool {
    boxes.iter().any(|b| {
        let d = (p - b.center).abs();
        d.x <= b.half_extents.x + 0.01
            && d.y <= b.half_extents.y + 0.01
            && d.z <= b.half_extents.z + 0.01
    })
}

/// Bring a building's room up to date with its pieces: boxes from the floors, indoor once
/// roofed, portals' sides, spots' room. Returns the undo commands of what changed.
pub fn sync(world: &mut World, b: Entity) -> Vec<Command> {
    let mut commands = Vec::new();
    let Some(room) = world.get::<Room>(b).cloned() else {
        return commands;
    };
    let placed = pieces(world, Some(b));
    let fl = floors(&placed);
    let boxes = room_boxes(&fl);
    let indoor = placed
        .iter()
        .any(|p| matches!(p.piece.key, "roof" | "battlement"));
    let after = Room {
        boxes: boxes.clone(),
        indoor,
        ..room.clone()
    };
    if after != room {
        commands.extend(set_component(world, b, "Room", to_value(&after)));
    }
    let name = room.name.clone();
    {
        for p in placed
            .iter()
            .filter(|p| kit::opening(p.piece.key, Style::Timber).is_some())
        {
            let [front, back] = kit::edge_cells(p.local.translation, p.yaw());
            let level = p.level();
            let side = |cell: (i32, i32)| {
                if fl.get(&level).is_some_and(|c| c.contains(&cell)) {
                    name.clone()
                } else {
                    String::new()
                }
            };
            let (front, back) = (side(front), side(back));
            let portals: Vec<Entity> = world
                .get::<Children>(p.entity)
                .map(|c| {
                    c.iter()
                        .filter(|&c| world.get::<Portal>(c).is_some())
                        .collect()
                })
                .unwrap_or_default();
            for e in portals {
                let Some(old) = world.get::<Portal>(e).cloned() else {
                    continue;
                };
                let new = Portal {
                    front: front.clone(),
                    back: back.clone(),
                    ..old.clone()
                };
                if new != old {
                    commands.extend(set_component(world, e, "Portal", to_value(&new)));
                }
            }
        }
    }
    for p in &placed {
        let Some(spot) = world.get::<UseSpot>(p.entity).cloned() else {
            continue;
        };
        let at = p.local.translation.as_vec3() + Vec3::Y * 0.5;
        let room_name = if in_boxes(&boxes, at) {
            name.clone()
        } else {
            String::new()
        };
        if spot.room != room_name {
            let new = UseSpot {
                room: room_name,
                ..spot
            };
            commands.extend(set_component(world, p.entity, "UseSpot", to_value(&new)));
        }
    }
    commands
}

// ----------------------------------------------------------------------------- the people

/// A block of a person's day spent working.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkBlock {
    pub kinds: Vec<String>,
    pub from: f32,
    pub to: f32,
    /// The room it names (a spot there, or in a room inside it); empty: anywhere.
    pub room: String,
}

impl WorkBlock {
    /// Whether `s` is a spot this block can use for `p`: one of its kinds, theirs (or their
    /// household's), open those hours, in its room.
    pub fn served_by(&self, p: &Person, s: &UseSpot) -> bool {
        self.kinds.contains(&kind_name(&s.kind))
            && p.owns(s)
            && covers(s.hours, self.from, self.to)
            && (self.room.is_empty() || in_room(&s.room, &self.room))
    }

    /// Whether `s` could serve it once given to them.
    pub fn could_use(&self, s: &UseSpot) -> bool {
        self.kinds.contains(&kind_name(&s.kind))
            && (self.room.is_empty() || in_room(&s.room, &self.room))
    }
}

/// A person as the town panel needs them (records with their drafts).
#[derive(Debug, Clone, Default)]
pub struct Person {
    pub id: String,
    pub name: String,
    pub role: String,
    pub household: String,
    pub home: String,
    pub work: String,
    /// Work blocks: spot kinds (lowercase, as in records), hours and the room they name.
    pub work_blocks: Vec<WorkBlock>,
    /// Rooms the day sends them to sleep in.
    pub sleeps_in: Vec<String>,
    /// Their day as the game runs it: the record's, or the one their trade gives them.
    pub schedule: Option<engine_npc::days::Schedule>,
    /// The day is their trade's ("innkeeper"), not one written in the record.
    pub trade: Option<String>,
}

impl Person {
    pub fn npc(&self) -> String {
        format!("npc.{}", self.id)
    }

    /// Whether a spot is theirs: given to them or their household.
    pub fn owns(&self, spot: &UseSpot) -> bool {
        spot.owner == self.npc() || (!self.household.is_empty() && spot.owner == self.household)
    }
}

fn str_field(data: &Map<String, Value>, f: &str) -> String {
    data.get(f)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn person(id: &str, data: &Map<String, Value>) -> Person {
    let mut p = Person {
        id: id.to_string(),
        name: data
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or(id)
            .to_string(),
        role: str_field(data, "role"),
        household: str_field(data, "household"),
        home: str_field(data, "home"),
        work: str_field(data, "work"),
        ..Default::default()
    };
    // The record's day, or the one the game makes from their trade (people_ui::trade_day).
    let day = match data.get("day") {
        Some(d) => Some(d.clone()),
        None => crate::people_ui::trade_day(data).map(|(d, trade)| {
            p.trade = Some(trade);
            d
        }),
    };
    p.schedule = day
        .as_ref()
        .and_then(|d| serde_json::from_value::<engine_npc::days::Schedule>(d.clone()).ok());
    if let Some(schedule) = &p.schedule {
        use engine_npc::days::Activity;
        for b in &schedule.blocks {
            match b.activity {
                Activity::Work => p.work_blocks.push(WorkBlock {
                    kinds: b.kinds().iter().map(kind_name).collect(),
                    from: b.from,
                    to: b.to,
                    room: b.room.clone(),
                }),
                Activity::Sleep if !b.room.is_empty() => p.sleeps_in.push(b.room.clone()),
                _ => {}
            }
        }
        return p;
    }
    // A day the NPC module can't read: what can be made out of it.
    let blocks = day
        .as_ref()
        .and_then(|d| d.get("blocks"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for b in blocks {
        let hour = |k: &str| b.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32;
        match b.get("activity").and_then(Value::as_str) {
            Some("work") => {
                let kinds: Vec<String> = b
                    .get("spots")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_lowercase)
                            .collect()
                    })
                    .unwrap_or_default();
                if !kinds.is_empty() {
                    p.work_blocks.push(WorkBlock {
                        kinds,
                        from: hour("from"),
                        to: hour("to"),
                        room: b
                            .get("room")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                    });
                }
            }
            Some("sleep") => {
                if let Some(r) = b.get("room").and_then(Value::as_str) {
                    p.sleeps_in.push(r.to_string());
                }
            }
            _ => {}
        }
    }
    p
}

/// The Records tab's catalog, read when missing.
fn with_records<R>(world: &mut World, f: impl FnOnce(&mut RecordsTab, &Catalog) -> R) -> R {
    let mut tab = world.remove_resource::<RecordsTab>().unwrap_or_default();
    if tab.catalog.is_none() {
        crate::records_ui::rebuild(world, &mut tab);
    }
    let catalog = tab.catalog.take().unwrap_or_default();
    let out = f(&mut tab, &catalog);
    tab.catalog = Some(catalog);
    world.insert_resource(tab);
    out
}

/// Everyone, with unsaved drafts applied.
pub fn people(world: &mut World) -> Vec<Person> {
    with_records(world, |tab, catalog| {
        catalog
            .of_kind("person")
            .map(|r| {
                let key = (r.kind.clone(), r.id.clone());
                let data = tab.drafts.get(&key).unwrap_or(&r.data);
                person(&r.id, data)
            })
            .collect()
    })
}

/// Set fields of a person's record as drafts (saved from the Records tab).
pub fn draft(world: &mut World, id: &str, fields: Vec<(&str, Value)>) {
    with_records(world, |tab, catalog| {
        let key = ("person".to_string(), id.to_string());
        for (f, v) in fields {
            crate::sheet_ui::set_field(tab, catalog, &key, f, Some(v));
        }
    });
}

/// How many record drafts wait for Save.
pub fn drafts_waiting(world: &World) -> usize {
    world
        .get_resource::<RecordsTab>()
        .map_or(0, |t| t.drafts.len() + t.new_rows.len())
}

/// Whether a person lives (or works) in `room`: the same name, or a room inside it.
pub fn in_room(place: &str, room: &str) -> bool {
    !room.is_empty() && (place == room || place.starts_with(&format!("{room}.")))
}

/// A use spot in the scene: its piece, the spot and where it is.
#[derive(Debug, Clone)]
pub struct SpotAt {
    pub entity: Entity,
    pub spot: UseSpot,
    pub at: DVec3,
    /// The building it is in, if any.
    pub building: Option<Entity>,
    /// That building is not roofed (a market square, the gardens): anyone's to work in.
    pub outdoors: bool,
}

pub fn spots(world: &mut World) -> Vec<SpotAt> {
    let mut q =
        world.query_filtered::<(Entity, &UseSpot, Option<&GlobalTransform>), With<InScene>>();
    let found: Vec<(Entity, UseSpot, DVec3)> = q
        .iter(world)
        .map(|(e, s, g)| (e, s.clone(), g.map_or(DVec3::ZERO, |g| g.translation())))
        .collect();
    found
        .into_iter()
        .map(|(entity, spot, at)| {
            let building = world
                .get::<ChildOf>(entity)
                .map(|c| c.parent())
                .filter(|b| world.get::<Room>(*b).is_some());
            // A spot placed this frame has no global transform yet: use its building's frame.
            let at = if at == DVec3::ZERO {
                let local = world
                    .get::<Transform>(entity)
                    .map_or(DVec3::ZERO, |t| t.translation);
                match building {
                    Some(b) => {
                        let f = frame(world, b);
                        f.0 + f.1 * local
                    }
                    None => local,
                }
            } else {
                at
            };
            let outdoors = building
                .and_then(|b| world.get::<Room>(b))
                .is_some_and(|r| !r.indoor);
            SpotAt {
                entity,
                spot,
                at,
                building,
                outdoors,
            }
        })
        .collect()
}

pub fn kind_name(k: &SpotKind) -> String {
    match k {
        SpotKind::Other(s) => s.to_lowercase(),
        k => format!("{k:?}").to_lowercase(),
    }
}

pub fn kind_icon(k: &SpotKind) -> &'static str {
    match k {
        SpotKind::Bed => "💤",
        SpotKind::Chair => "💺",
        SpotKind::Stall => "⛺",
        SpotKind::Counter => "🍺",
        SpotKind::Anvil => "⚒",
        SpotKind::Hearth => "🔥",
        SpotKind::Workbench => "🔨",
        SpotKind::Field => "🌱",
        SpotKind::Altar => "✝",
        SpotKind::Post => "♨",
        SpotKind::Lean => "◎",
        SpotKind::Other(_) => "•",
    }
}

/// Whether a spot's hours cover `[from, to)` (both may wrap past midnight; equal is all day).
pub fn covers(hours: [f32; 2], from: f32, to: f32) -> bool {
    let inside = |h: f32, a: f32, b: f32| {
        if (a - b).abs() < 1e-4 {
            true
        } else if a < b {
            h >= a - 1e-4 && h < b
        } else {
            h >= a - 1e-4 || h < b
        }
    };
    let span = if to >= from {
        to - from
    } else {
        to + 24.0 - from
    };
    let steps = (span * 4.0).ceil().max(1.0) as i32;
    (0..steps).all(|i| inside((from + i as f32 * 0.25) % 24.0, hours[0], hours[1]))
}

/// Change a building's engine_world Building now, returning the undo command.
pub fn set_building(
    world: &mut World,
    b: Entity,
    f: impl FnOnce(&mut Building),
) -> Option<Command> {
    let mut v = world.get::<Building>(b).cloned()?;
    f(&mut v);
    set_component(world, b, "Building", to_value(&v))
}

/// Rename a building (its entity and its Building), as one undo step.
pub fn rename_building(world: &mut World, editor: &mut Editor, b: Entity, name: &str) {
    let before = world.get::<Name>(b).map(|n| n.as_str().to_string());
    let mut commands = vec![Command::Rename {
        entity: b,
        before,
        after: Some(name.to_string()),
    }];
    world.entity_mut(b).insert(Name::new(name.to_string()));
    commands.extend(set_building(world, b, |x| x.name = name.to_string()));
    let t = editor::now(world);
    editor
        .history
        .record(world, Command::Group(format!("Name {name}"), commands), t);
}

/// A building's household: its Building's, else the household most of its spots belong to.
pub fn household(world: &mut World, b: Entity) -> Option<String> {
    if let Some(h) = world.get::<Building>(b).map(|x| x.household.clone())
        && !h.is_empty()
    {
        return Some(h);
    }
    let mut count: HashMap<String, usize> = HashMap::new();
    for s in spots(world).into_iter().filter(|s| s.building == Some(b)) {
        if s.spot.owner.starts_with("household.") {
            *count.entry(s.spot.owner).or_default() += 1;
        }
    }
    count
        .into_iter()
        .max_by_key(|(h, n)| (*n, h.clone()))
        .map(|(h, _)| h)
}

/// One line of a building's checks.
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub ok: bool,
    pub text: String,
    /// A place id that would put it right (the panel offers to rename to it).
    pub rename_to: Option<String>,
}

fn check(ok: bool, text: impl Into<String>) -> Check {
    Check {
        ok,
        text: text.into(),
        rename_to: None,
    }
}

pub(crate) fn capitalized(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// What the game's days look for in a room's name (engine_npc): evenings out go to a room
/// whose name has an inn word, rest-day services to one with a church word, and market day to
/// the room `market` (or rooms whose names begin with it). For a building of `use_` named
/// `room`: whether it is found, what it is for, and a name that would be found.
pub fn public_name(
    use_: &BuildingUse,
    room: &str,
    has_stalls: bool,
) -> Option<(bool, &'static str, String)> {
    use engine_npc::days::Activity;
    let words = |a: Activity| a.public_rooms().unwrap_or(&[]);
    let lower = room.to_lowercase();
    let town = room.split_once('.').map_or("", |(t, _)| t);
    let named = |word: &str| {
        if town.is_empty() {
            word.to_string()
        } else {
            format!("{town}.{word}")
        }
    };
    match use_ {
        BuildingUse::Tavern => {
            let w = words(Activity::Inn);
            Some((
                w.iter().any(|w| lower.contains(w)),
                "people's evenings out",
                named("inn"),
            ))
        }
        BuildingUse::Shrine => {
            let w = words(Activity::Worship);
            Some((
                w.iter().any(|w| lower.contains(w)),
                "the rest-day service",
                named("chapel"),
            ))
        }
        BuildingUse::Yard if has_stalls => Some((
            room.starts_with(engine_npc::trades::MARKET_ROOM),
            "market day",
            engine_npc::trades::MARKET_ROOM.to_string(),
        )),
        _ => None,
    }
}

/// What games/rpg's village tests ask of a home and a workplace
/// (`everyone_has_a_bed_and_a_place_to_work`, `the_valley_sleeps_at_night_and_works_by_day`):
/// a room with a way in, a bed and a chair for each member, a hearth, and for every work block
/// a spot of one of its kinds that is the worker's (or their household's) and open those hours.
pub fn checks(world: &mut World, b: Entity, people: &[Person]) -> Vec<Check> {
    let mut out = Vec::new();
    let Some(room) = world.get::<Room>(b).cloned() else {
        return out;
    };
    let placed = pieces(world, Some(b));
    let fl = floors(&placed);
    let cells: usize = fl.values().map(Vec::len).sum();
    // A bare raft is a deck to build on, not a house with something missing.
    let bare = cells == 0 && placed.iter().any(|p| p.piece.key == "raft");
    out.push(check(
        cells > 0 || bare,
        if bare {
            "A bare raft: build on it like on land (a floor or paving makes it a room)".into()
        } else if cells > 0 {
            format!(
                "Room {} : {} m² on {} storey{}",
                room.name,
                cells as f64 * CELL * CELL,
                fl.len(),
                if fl.len() == 1 { "" } else { "s" }
            )
        } else {
            "No floor yet: floors make the room people live and work in".into()
        },
    ));
    let yard = is_yard(&placed) || bare;
    if !yard {
        let mut outside = 0;
        let doors = placed.iter().filter(|p| p.piece.key == "door").count();
        for p in placed.iter().filter(|p| p.piece.key == "door") {
            let kids: Vec<Entity> = world
                .get::<Children>(p.entity)
                .map(|c| c.iter().collect())
                .unwrap_or_default();
            for k in kids {
                if let Some(portal) = world.get::<Portal>(k)
                    && (portal.front.is_empty() != portal.back.is_empty())
                {
                    outside += 1;
                }
            }
        }
        out.push(check(
            outside > 0,
            match outside {
                0 if doors > 0 => "Its doors don't lead outside".to_string(),
                0 => "No door: people can't get in".to_string(),
                n => format!("{n} door{} to the outside", if n == 1 { "" } else { "s" }),
            },
        ));
        out.push(check(
            room.indoor,
            if room.indoor {
                "Roofed: indoors for rain and light"
            } else {
                "No roof: the game counts it as outside"
            },
        ));
    }
    let all = spots(world);
    let here: Vec<&SpotAt> = all.iter().filter(|s| s.building == Some(b)).collect();
    if let Some(info) = world.get::<Building>(b).cloned() {
        let stalls = here.iter().any(|s| s.spot.kind == SpotKind::Stall);
        if let Some((found, what, name)) = public_name(&info.use_, &room.name, stalls) {
            out.push(if found {
                check(true, format!("The game finds it by its name for {what}"))
            } else {
                // Another building may already have the name the game looks for.
                let taken = buildings(world).iter().any(|(e, r)| *e != b && *r == name);
                Check {
                    ok: false,
                    text: format!(
                        "{} won't come here: the game finds the place by its name{}",
                        capitalized(what),
                        if taken {
                            format!(" ({name} is another building)")
                        } else {
                            String::new()
                        }
                    ),
                    rename_to: (!taken).then_some(name),
                }
            });
        }
    }
    let residents: Vec<&Person> = people
        .iter()
        .filter(|p| in_room(&p.home, &room.name))
        .collect();
    let workers: Vec<&Person> = people
        .iter()
        .filter(|p| in_room(&p.work, &room.name) && !in_room(&p.home, &room.name))
        .collect();
    if !residents.is_empty() {
        for (kind, what, shared_ok) in [
            (SpotKind::Bed, "bed", false),
            (SpotKind::Chair, "chair", true),
        ] {
            let of_kind: Vec<&&SpotAt> = here.iter().filter(|s| s.spot.kind == kind).collect();
            let mut pool = of_kind
                .iter()
                .filter(|s| {
                    s.spot.owner.starts_with("household.")
                        && residents.iter().any(|r| r.household == s.spot.owner)
                        || (shared_ok && s.spot.owner.is_empty())
                })
                .count();
            let mut missing = Vec::new();
            for r in &residents {
                if of_kind.iter().any(|s| s.spot.owner == r.npc()) {
                    continue;
                }
                if pool > 0 {
                    pool -= 1;
                } else {
                    missing.push(r.name.clone());
                }
            }
            out.push(check(
                missing.is_empty(),
                if missing.is_empty() {
                    format!("A {what} for each of the {} who live here", residents.len())
                } else {
                    format!("No {what} for {}", missing.join(", "))
                },
            ));
        }
        let hearth = here.iter().any(|s| {
            s.spot.kind == SpotKind::Hearth
                && (s.spot.owner.is_empty() || residents.iter().any(|r| r.owns(&s.spot)))
        });
        out.push(check(
            hearth,
            if hearth {
                "A hearth to cook at"
            } else {
                "No hearth: the household can't cook"
            },
        ));
        for r in &residents {
            for s in &r.sleeps_in {
                if !in_room(s, &room.name) && in_room(&r.home, &room.name) {
                    out.push(check(
                        false,
                        format!("{} lives here but their day sleeps in {s}", r.name),
                    ));
                }
            }
        }
    }
    for p in residents.iter().chain(workers.iter()) {
        for w in &p.work_blocks {
            if !all.iter().any(|s| w.served_by(p, &s.spot)) {
                let room = if w.room.is_empty() {
                    String::new()
                } else {
                    format!(" in {}", w.room)
                };
                out.push(check(
                    false,
                    format!(
                        "{} works {}–{} at a {}{room}: none of theirs there is open then",
                        p.name,
                        hour(w.from),
                        hour(w.to),
                        w.kinds.join(" or ")
                    ),
                ));
            }
        }
    }
    // Hour by hour, as the game seats them: who waits because others hold the spot.
    let mine: Vec<SpotAt> = here.iter().map(|s| (*s).clone()).collect();
    for (ok, text) in crate::town_days::check_lines(people, &mine) {
        out.push(check(ok, text));
    }
    let worked = residents
        .iter()
        .chain(workers.iter())
        .filter(|p| !p.work_blocks.is_empty())
        .count();
    if worked > 0 && out.iter().all(|c| c.ok) {
        out.push(check(
            true,
            format!("Work spots for all {worked} who work, open their hours"),
        ));
    }
    out
}

pub fn hour(h: f32) -> String {
    let whole = h.floor() as i32;
    let min = ((h - h.floor()) * 60.0).round() as i32;
    if min == 0 {
        format!("{whole}")
    } else {
        format!("{whole}:{min:02}")
    }
}

/// Give a spot to someone ("npc.x", "household.x" or "" for anyone), as one undo step.
pub fn give(world: &mut World, editor: &mut Editor, e: Entity, owner: &str) {
    let Some(spot) = world.get::<UseSpot>(e).cloned() else {
        return;
    };
    let new = UseSpot {
        owner: owner.to_string(),
        ..spot
    };
    if let Some(cmd) = set_component(world, e, "UseSpot", to_value(&new)) {
        let t = editor::now(world);
        editor.history.record(world, cmd, t);
    }
}

/// Move a person in: their home is the building's room, their household its household
/// (the building takes theirs when it has none yet). Their beds and chairs follow: a free bed
/// becomes theirs, free chairs and the hearth the household's.
pub fn move_in(world: &mut World, editor: &mut Editor, b: Entity, id: &str) {
    let Some(room) = world.get::<Room>(b).map(|r| r.name.clone()) else {
        return;
    };
    let everyone = people(world);
    let Some(p) = everyone.iter().find(|p| p.id == id).cloned() else {
        return;
    };
    let household = household(world, b)
        .or_else(|| (!p.household.is_empty()).then(|| p.household.clone()))
        .unwrap_or_else(|| {
            let name = world
                .get::<Name>(b)
                .map_or("home".into(), |n| n.as_str().to_string());
            format!("household.{}", crate::build_ui::slug(&name))
        });
    draft(
        world,
        id,
        vec![
            ("home", Value::String(room.clone())),
            ("household", Value::String(household.clone())),
        ],
    );
    let mut commands = Vec::new();
    commands.extend(set_building(world, b, |x| {
        if x.household.is_empty() {
            x.household = household.clone();
        }
    }));
    let here: Vec<SpotAt> = spots(world)
        .into_iter()
        .filter(|s| s.building == Some(b))
        .collect();
    let me = format!("npc.{id}");
    if !here
        .iter()
        .any(|s| s.spot.kind == SpotKind::Bed && s.spot.owner == me)
        && let Some(bed) = here
            .iter()
            .find(|s| s.spot.kind == SpotKind::Bed && s.spot.owner.is_empty())
    {
        let new = UseSpot {
            owner: me.clone(),
            ..bed.spot.clone()
        };
        commands.extend(set_component(world, bed.entity, "UseSpot", to_value(&new)));
    }
    for s in &here {
        if matches!(s.spot.kind, SpotKind::Chair | SpotKind::Hearth) && s.spot.owner.is_empty() {
            let new = UseSpot {
                owner: household.clone(),
                ..s.spot.clone()
            };
            commands.extend(set_component(world, s.entity, "UseSpot", to_value(&new)));
        }
    }
    let t = editor::now(world);
    if !commands.is_empty() {
        editor.history.record(
            world,
            Command::Group(format!("Move {} in", p.name), commands),
            t,
        );
    }
    editor.info(
        t,
        format!(
            "{} lives in {room} now (record draft: save it in Records)",
            p.name
        ),
    );
}

/// Hand out what the people who live and work here need: a free bed to each who lives here
/// and has none, free chairs and the hearth to the household, and a free spot of each kind their
/// day works at (in the building, or outside any building) to each who has none open those
/// hours. Then, hour by hour as the game seats them (town_days), whoever still waits for a bed
/// or a work place gets a free one of their own, or whoever holds the spot they need moves to a
/// free one of theirs. One undo step.
pub fn furnish(world: &mut World, editor: &mut Editor, b: Entity) {
    let Some(room) = world.get::<Room>(b).map(|r| r.name.clone()) else {
        return;
    };
    let everyone = people(world);
    let residents: Vec<Person> = everyone
        .iter()
        .filter(|p| in_room(&p.home, &room))
        .cloned()
        .collect();
    let workers: Vec<Person> = everyone
        .iter()
        .filter(|p| in_room(&p.work, &room) && !in_room(&p.home, &room))
        .cloned()
        .collect();
    let household = household(world, b).or_else(|| {
        residents
            .iter()
            .find(|p| !p.household.is_empty())
            .map(|p| p.household.clone())
    });
    let mut all = spots(world);
    let mut commands = Vec::new();
    let put = |world: &mut World,
               all: &mut Vec<SpotAt>,
               commands: &mut Vec<Command>,
               i: usize,
               spot: UseSpot| {
        commands.extend(set_component(
            world,
            all[i].entity,
            "UseSpot",
            to_value(&spot),
        ));
        all[i].spot = spot;
    };
    if let Some(household) = household.as_ref().filter(|_| !residents.is_empty()) {
        commands.extend(set_building(world, b, |x| {
            if x.household.is_empty() {
                x.household = household.clone();
            }
        }));
        for r in &residents {
            let has_bed = all.iter().any(|s| {
                s.building == Some(b) && s.spot.kind == SpotKind::Bed && s.spot.owner == r.npc()
            });
            if !has_bed
                && let Some(i) = all.iter().position(|s| {
                    s.building == Some(b) && s.spot.kind == SpotKind::Bed && s.spot.owner.is_empty()
                })
            {
                let spot = UseSpot {
                    owner: r.npc(),
                    ..all[i].spot.clone()
                };
                put(world, &mut all, &mut commands, i, spot);
            }
        }
        for i in 0..all.len() {
            let s = &all[i];
            if s.building == Some(b)
                && matches!(s.spot.kind, SpotKind::Chair | SpotKind::Hearth)
                && s.spot.owner.is_empty()
            {
                let spot = UseSpot {
                    owner: household.clone(),
                    ..s.spot.clone()
                };
                put(world, &mut all, &mut commands, i, spot);
            }
        }
    }
    // Work spots: kinds several people who live here work at go to the household.
    let needs = |kind: &str| {
        residents
            .iter()
            .filter(|r| {
                r.work_blocks
                    .iter()
                    .any(|w| w.kinds.iter().any(|k| k == kind))
            })
            .count()
    };
    for (r, lives_here) in residents
        .iter()
        .map(|r| (r, true))
        .chain(workers.iter().map(|w| (w, false)))
    {
        for w in &r.work_blocks {
            // Only the blocks for this place (a worker's day may name other rooms too).
            if !w.room.is_empty() && !in_room(&room, &w.room) && !in_room(&w.room, &room) {
                continue;
            }
            if all.iter().any(|s| w.served_by(r, &s.spot)) {
                continue;
            }
            let usable = |s: &SpotAt| {
                w.could_use(&s.spot)
                    && (s.building == Some(b) || s.building.is_none() || s.outdoors)
            };
            // Theirs already but not open then: keep it open longer.
            if let Some(i) = all.iter().position(|s| usable(s) && r.owns(&s.spot)) {
                let spot = UseSpot {
                    hours: widen(all[i].spot.hours, w.from, w.to),
                    ..all[i].spot.clone()
                };
                put(world, &mut all, &mut commands, i, spot);
                continue;
            }
            if let Some(i) = all
                .iter()
                .position(|s| usable(s) && s.spot.owner.is_empty())
            {
                let shared = lives_here && needs(&kind_name(&all[i].spot.kind)) > 1;
                let owner = match &household {
                    Some(h) if shared => h.clone(),
                    _ => r.npc(),
                };
                let spot = UseSpot {
                    owner,
                    hours: widen(all[i].spot.hours, w.from, w.to),
                    ..all[i].spot.clone()
                };
                put(world, &mut all, &mut commands, i, spot);
            }
        }
    }
    // Hour by hour: whoever still waits for a bed or a work place.
    let mut tried: HashSet<(usize, usize)> = HashSet::new();
    let mut short: Vec<String> = Vec::new();
    for _ in 0..64 {
        let mine: Vec<SpotAt> = all
            .iter()
            .filter(|s| s.building == Some(b))
            .cloned()
            .collect();
        let next = (0..crate::town_days::WEEK).find_map(|d| {
            let day = crate::town_days::day(&everyone, &mine, d);
            crate::town_days::waits(&day)
                .into_iter()
                .find(|w| w.activity.own_only() && !tried.contains(&(w.person, w.block)))
                .map(|w| (w, d))
        });
        let Some((w, weekday)) = next else {
            break;
        };
        tried.insert((w.person, w.block));
        let h = crate::town_days::hour_of(w.from % crate::town_days::QUARTERS);
        let mut fixed = false;
        for c in std::iter::once(w.person).chain(w.holders.iter().copied()) {
            let p = &everyone[c];
            let Some(block) = p
                .schedule
                .as_ref()
                .and_then(|s| s.block_at(h, weekday).map(|i| &s.blocks[i]))
            else {
                continue;
            };
            if !block.activity.own_only() {
                continue;
            }
            let kinds = block.kinds();
            let Some(i) = all.iter().position(|s| {
                s.building == Some(b)
                    && s.spot.owner.is_empty()
                    && kinds.contains(&s.spot.kind)
                    && s.spot.room.starts_with(&block.room)
            }) else {
                continue;
            };
            // Open for every block of theirs that could use it (the counter all evening too).
            let mut hours = all[i].spot.hours;
            for o in p.schedule.iter().flat_map(|s| s.blocks.iter()) {
                if o.activity == block.activity
                    && o.kinds().contains(&all[i].spot.kind)
                    && all[i].spot.room.starts_with(&o.room)
                {
                    hours = widen(hours, o.from, o.to);
                }
            }
            let spot = UseSpot {
                owner: p.npc(),
                hours,
                ..all[i].spot.clone()
            };
            put(world, &mut all, &mut commands, i, spot);
            fixed = true;
            break;
        }
        if !fixed
            && let Some(block) = everyone[w.person]
                .schedule
                .as_ref()
                .and_then(|s| s.blocks.get(w.block))
        {
            short.push(format!(
                "{} for {}",
                crate::town_days::kinds_text(block),
                everyone[w.person].name
            ));
        }
    }
    let t = editor::now(world);
    let missing = if short.is_empty() {
        String::new()
    } else {
        format!(
            "; nothing free: place {}",
            crate::town_days::and_list(&short.iter().map(String::as_str).collect::<Vec<_>>())
        )
    };
    if commands.is_empty() {
        editor.info(t, format!("Nothing free to hand out{missing}"));
        return;
    }
    let n = commands.len();
    editor.history.record(
        world,
        Command::Group(format!("Hand out {n} spots in {room}"), commands),
        t,
    );
    editor.info(
        t,
        format!("Handed out {n} beds, chairs and work places in {room}{missing}"),
    );
}

/// Move a person out: their home is cleared and their own beds freed.
pub fn move_out(world: &mut World, editor: &mut Editor, b: Entity, id: &str) {
    draft(world, id, vec![("home", Value::String(String::new()))]);
    free_spots(world, editor, b, id, "Move out");
}

fn free_spots(world: &mut World, editor: &mut Editor, b: Entity, id: &str, label: &str) {
    let me = format!("npc.{id}");
    let mut commands = Vec::new();
    for s in spots(world)
        .into_iter()
        .filter(|s| s.building == Some(b) && s.spot.owner == me)
    {
        let new = UseSpot {
            owner: String::new(),
            ..s.spot
        };
        commands.extend(set_component(world, s.entity, "UseSpot", to_value(&new)));
    }
    if !commands.is_empty() {
        let t = editor::now(world);
        editor
            .history
            .record(world, Command::Group(label.into(), commands), t);
    }
}

/// Someone works here: their `work` is the room, and a free spot of each kind their day works
/// at becomes theirs.
pub fn hire(world: &mut World, editor: &mut Editor, b: Option<Entity>, id: &str, room: &str) {
    let everyone = people(world);
    let Some(p) = everyone.iter().find(|p| p.id == id).cloned() else {
        return;
    };
    if !room.is_empty() {
        draft(world, id, vec![("work", Value::String(room.to_string()))]);
    }
    let mut commands = Vec::new();
    let mut taken: HashSet<Entity> = HashSet::new();
    let pool: Vec<SpotAt> = spots(world)
        .into_iter()
        .filter(|s| b.is_none() || s.building == b || s.outdoors || s.building.is_none())
        .collect();
    for w in &p.work_blocks {
        if pool.iter().any(|s| w.served_by(&p, &s.spot)) || taken_by_me(&pool, &taken, w) {
            continue;
        }
        if let Some(s) = pool
            .iter()
            .find(|s| w.could_use(&s.spot) && s.spot.owner.is_empty() && !taken.contains(&s.entity))
        {
            taken.insert(s.entity);
            let hours = widen(s.spot.hours, w.from, w.to);
            let new = UseSpot {
                owner: p.npc(),
                hours,
                ..s.spot.clone()
            };
            commands.extend(set_component(world, s.entity, "UseSpot", to_value(&new)));
        }
    }
    let t = editor::now(world);
    if !commands.is_empty() {
        editor.history.record(
            world,
            Command::Group(format!("{} works here", p.name), commands),
            t,
        );
    }
}

/// A spot handed out earlier in the same call already serves this block too.
fn taken_by_me(pool: &[SpotAt], taken: &HashSet<Entity>, w: &WorkBlock) -> bool {
    pool.iter()
        .any(|s| taken.contains(&s.entity) && w.could_use(&s.spot))
}

/// Hours that cover a block too (a work spot opened earlier or kept later).
pub fn widen(hours: [f32; 2], from: f32, to: f32) -> [f32; 2] {
    if covers(hours, from, to) {
        hours
    } else if hours[0] < hours[1] && from < to {
        [from.min(hours[0]), to.max(hours[1])]
    } else {
        [0.0, 0.0]
    }
}

/// Rename a building's room: its portals, spots and the people who live and work there follow.
pub fn rename_room(world: &mut World, editor: &mut Editor, b: Entity, new_name: &str) {
    let Some(room) = world.get::<Room>(b).cloned() else {
        return;
    };
    let old = room.name.clone();
    let new_name = new_name.trim().to_string();
    if new_name.is_empty() || new_name == old {
        return;
    }
    let mut commands = Vec::new();
    commands.extend(set_building(world, b, |x| x.place = new_name.clone()));
    commands.extend(set_component(
        world,
        b,
        "Room",
        to_value(&Room {
            name: new_name.clone(),
            ..room
        }),
    ));
    let swap = |s: &str| {
        if s == old {
            new_name.clone()
        } else if let Some(rest) = s.strip_prefix(&format!("{old}.")) {
            format!("{new_name}.{rest}")
        } else {
            s.to_string()
        }
    };
    {
        let mut q = world.query::<(Entity, &Portal)>();
        let found: Vec<(Entity, Portal)> = q.iter(world).map(|(e, p)| (e, p.clone())).collect();
        for (e, p) in found {
            let new = Portal {
                front: swap(&p.front),
                back: swap(&p.back),
                ..p.clone()
            };
            if new != p {
                commands.extend(set_component(world, e, "Portal", to_value(&new)));
            }
        }
    }
    for s in spots(world) {
        if s.spot.room == old {
            let new = UseSpot {
                room: new_name.clone(),
                ..s.spot
            };
            commands.extend(set_component(world, s.entity, "UseSpot", to_value(&new)));
        }
    }
    let t = editor::now(world);
    editor.history.record(
        world,
        Command::Group(format!("Rename {old} to {new_name}"), commands),
        t,
    );
    // People's records: home, work and their day's rooms.
    let rooms = with_records(world, |tab, catalog| {
        let mut changed = 0;
        let keys: Vec<(String, String)> = catalog
            .of_kind("person")
            .map(|r| (r.kind.clone(), r.id.clone()))
            .collect();
        for key in keys {
            let Some(rec) = catalog.get(&key.0, &key.1) else {
                continue;
            };
            let data = tab
                .drafts
                .get(&key)
                .cloned()
                .unwrap_or_else(|| rec.data.clone());
            let text = Value::Object(data.clone()).to_string();
            if !text.contains(&format!("\"{old}")) {
                continue;
            }
            for f in ["home", "work", "at"] {
                if let Some(v) = data.get(f).and_then(Value::as_str) {
                    let to = swap(v);
                    if to != v {
                        crate::sheet_ui::set_field(tab, catalog, &key, f, Some(Value::String(to)));
                    }
                }
            }
            if let Some(mut day) = data.get("day").cloned() {
                if let Some(blocks) = day.get_mut("blocks").and_then(Value::as_array_mut) {
                    for b in blocks {
                        if let Some(r) = b.get("room").and_then(Value::as_str).map(swap) {
                            b["room"] = Value::String(r);
                        }
                    }
                }
                if Some(&day) != data.get("day") {
                    crate::sheet_ui::set_field(tab, catalog, &key, "day", Some(day));
                }
            }
            changed += 1;
        }
        changed
    });
    editor.info(
        t,
        format!("{old} is {new_name} now; {rooms} people's records follow (drafts)"),
    );
}

// ----------------------------------------------------------------------------- the tool

/// A ghost: its frame, the pieces in that frame, and the line of help shown with it.
type Ghost = (Transform, Vec<(KitPiece, Transform)>, String);

/// What the ghost shows: pieces in its frame.
fn ghost_items(world: &mut World, tool: &BuildTool) -> Option<Ghost> {
    if tool.sketch.on {
        return tool.sketch.ghost.clone();
    }
    if tool.keep.pick.is_some() {
        return tool.keep.ghost();
    }
    if tool.settle.kind.is_some() {
        let (items, key) = crate::town_settle::ghost(&tool.settle)?;
        return Some((Transform::IDENTITY, items, key));
    }
    if let Some(k) = tool.ward {
        // A ward's ghost is its decks: what stands on them is rolled when it is built.
        let at = Transform::from_translation(tool.ward_hover?);
        let decks = crate::shots_vantress_city::ward_decks(k);
        return Some((at, decks, format!("ward:{k}")));
    }
    if let Some(key) = &tool.model {
        // (The model itself is the ghost: see `update_ghost`.)
        return Some((tool.model_hover?, Vec::new(), format!("model:{key}")));
    }
    if tool.blueprint.is_some() {
        let root = tool.bp_hover?;
        let plan = crate::town_blueprints::plan_varied(
            tool.blueprint?,
            tool.bp_size,
            tool.style,
            tool.cover,
            tool.hip,
            tool.variant,
        );
        let key = format!(
            "bp:{:?}:{:?}:{:?}:{:?}:{}:{}",
            tool.blueprint, tool.bp_size, tool.style, tool.cover, tool.hip, tool.variant
        );
        let mut items: Vec<_> = plan.items.into_iter().map(|i| (i.piece, i.at)).collect();
        if let Some((_, _, Some(lot))) = &tool.bp_lot {
            items.extend(crate::town_settle::under(lot));
            let key = format!("{key}:{:.2}:{:.2}", lot.footing, lot.steps);
            return Some((lot.at, items, key));
        }
        return Some((root, items, key));
    }
    if tool.drawing_wall {
        let to = tool.wall_hover?;
        let tower = KitPiece::new("tower", Style::Castle);
        let mut items = vec![(tower.clone(), Transform::IDENTITY)];
        let mut key = format!("wall:{:.1}:{:.1}", to.x, to.z);
        if let Some(a) = tool.wall_from {
            let d = DVec3::new(to.x - a.x, 0.0, to.z - a.z);
            let len = d.length();
            let r = tower.size().x as f64 * 0.5;
            if len > r * 2.0 + 0.5 {
                let yaw = (-d.z).atan2(d.x);
                let mid = DVec3::new((a.x - to.x) * 0.5, a.y.min(to.y) - to.y, (a.z - to.z) * 0.5);
                let wall = KitPiece::new("curtain", Style::Castle).sized([
                    (len - r * 1.4) as f32,
                    0.0,
                    0.0,
                ]);
                items.push((
                    wall,
                    Transform::from_translation(mid)
                        .with_rotation(Quat::from_rotation_y(yaw as f32)),
                ));
            }
            key = format!("wall:{:.1}:{:.1}:{:.1}:{:.1}", a.x, a.z, to.x, to.z);
        }
        return Some((Transform::from_translation(to), items, key));
    }
    if tool.piece == "house" && tool.house.row {
        // Before the first click the house the row would start with, then the row.
        let to = tool.span_hover?;
        let from = tool.span_from.unwrap_or(to);
        let mut row = tool.house.row_of(tool.style, from, to, tool.house.eye);
        if row.is_empty() {
            row = vec![(
                KitPiece::new("pile", tool.style),
                Transform::from_translation(to),
            )];
        }
        let key = format!(
            "row:{:?}:{:.2}:{:.2}:{:.2}:{:.2}",
            tool.house.piece(tool.style).key(),
            from.x,
            from.z,
            to.x,
            to.z
        );
        let items = row
            .into_iter()
            .map(|(piece, at)| {
                let translation = at.translation - to;
                (piece, Transform { translation, ..at })
            })
            .collect();
        return Some((Transform::from_translation(to), items, key));
    }
    if kit::spans(tool.piece) {
        let to = tool.span_hover?;
        // Before the first click: a mooring pile where the first end would go. After it: the
        // piece itself out to the cursor (in quarter meter steps, so the ghost is rebuilt as
        // the cursor crosses the fine grid, not every frame), or the pile again while the
        // two are too close.
        let pile = || {
            (
                Transform::from_translation(to),
                vec![(KitPiece::new("pile", tool.style), Transform::IDENTITY)],
                format!("span:{}", tool.piece),
            )
        };
        let Some(a) = tool.span_from else {
            return Some(pile());
        };
        let Some((piece, at)) = span_piece(tool, a, to) else {
            return Some(pile());
        };
        let key = format!(
            "span:{}:{:?}:{}:{:.2}:{:.2}",
            tool.piece, tool.style, tool.kind, piece.size[0], piece.size[2]
        );
        return Some((at, vec![(piece, Transform::IDENTITY)], key));
    }
    let p = tool.hover.clone()?;
    if let Some(made) = p.made {
        let key = format!("house:{:x}", made.key());
        return Some((p.world, vec![(made, Transform::IDENTITY)], key));
    }
    let piece = kit::piece(p.key, p.style, p.level)
        .cover(p.cover)
        .flags(p.flags)
        .sized(p.size);
    let key = format!(
        "{}:{:?}:{:?}:{}:{}:{:?}",
        p.key,
        p.style,
        p.cover,
        p.level == 0,
        p.flags,
        p.size
    );
    let _ = world;
    Some((p.world, vec![(piece, Transform::IDENTITY)], key))
}

/// The ghost of what a click would place: the kit's pieces, see-through (KitGhost).
fn update_ghost(world: &mut World, tool: &mut BuildTool) {
    let Some((root_at, items, key)) = ghost_items(world, tool) else {
        clear_ghost(world, tool);
        return;
    };
    if tool.ghost.as_ref().is_none_or(|(_, k)| *k != key) {
        clear_ghost(world, tool);
        let root = match key.strip_prefix("model:") {
            Some(model) => model_ghost(world, model, root_at),
            None => Some(
                world
                    .spawn((EditorOnly, root_at, Name::new("Build ghost")))
                    .id(),
            ),
        };
        let Some(root) = root else {
            return;
        };
        for (piece, at) in items {
            world.spawn((EditorOnly, KitGhost, piece, at, ChildOf(root)));
        }
        tool.ghost = Some((root, key));
    }
    if let Some((g, _)) = tool.ghost
        && let Some(mut t) = world.get_mut::<Transform>(g)
    {
        *t = root_at;
    }
}

pub fn clear_ghost(world: &mut World, tool: &mut BuildTool) {
    if let Some((g, _)) = tool.ghost.take()
        && world.get_entity(g).is_ok()
    {
        world.entity_mut(g).despawn();
    }
}

pub(crate) fn ghost_parts(world: &World, tool: &BuildTool) -> HashSet<Entity> {
    let mut out = growth(world);
    if let Some((g, _)) = tool.ghost {
        let mut stack = vec![g];
        while let Some(e) = stack.pop() {
            out.insert(e);
            if let Some(c) = world.get::<Children>(e) {
                stack.extend(c.iter());
            }
        }
    }
    out
}

/// The meadow's grass and flowers: thousands of tufts drawn by one entity that travels with the
/// camera. A ray through the cursor is tested against that entity's own mesh, a single tuft
/// right in front of the lens, so what grows has to be looked through or the outline is lost.
pub(crate) fn growth(world: &World) -> HashSet<Entity> {
    world
        .try_query_filtered::<Entity, With<engine::render::MeshInstances>>()
        .map(|mut q| q.iter(world).collect())
        .unwrap_or_default()
}

/// What the cursor is over, through the grass.
pub(crate) fn pick(world: &mut World, origin: DVec3, dir: Vec3) -> Option<(Entity, f64)> {
    let grass = growth(world);
    crate::picking::pick_mesh_except(world, origin, dir, &|e| grass.contains(&e))
}

/// Water bodies placed or moved while editing: the water module takes them in on its fixed
/// step, which does not run while the world is paused, so a new pond would stay dry until
/// Play. Run its body sync once whenever the bodies change.
pub fn show_water(world: &mut World, editor: &mut Editor) {
    use std::hash::{Hash, Hasher};
    // Every frame, whatever the mode: bodies for the generated models, and the kit's beams,
    // ropes and lines in the movement system's words.
    crate::town_run::sync(world, editor.mode != editor::Mode::Edit);
    if editor.mode != editor::Mode::Edit {
        editor.build.water_seen = 0;
        return;
    }
    let mut q = world.query::<(Entity, &GlobalTransform, &engine_water::WaterBody)>();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for (e, gt, body) in q.iter(world) {
        e.hash(&mut h);
        for v in gt.translation().to_array() {
            v.to_bits().hash(&mut h);
        }
        format!("{body:?}").hash(&mut h);
    }
    let seen = h.finish();
    if seen == editor.build.water_seen {
        return;
    }
    editor.build.water_seen = seen;
    use bevy_ecs::system::RunSystemOnce;
    if let Err(e) = world.run_system_once(engine_water::sim::sync_bodies_system) {
        engine::core::log::warn!("town: water sync: {e}");
    }
}

/// Hide roofs, gables, chimneys and storeys above the one being built (editor-only hiding).
pub fn update_cutaway(world: &mut World, editor: &mut Editor) {
    let want: HashSet<Entity> = if editor.build.cutaway {
        let level = editor.build.level.unwrap_or(0);
        let mut set = HashSet::new();
        for (b, _) in buildings(world) {
            for p in pieces(world, Some(b)) {
                let above = p.level() > level;
                let lid = matches!(
                    p.piece.key,
                    "roof" | "gable" | "chimney" | "dormer" | "cone" | "battlement"
                );
                if above || lid {
                    set.insert(p.entity);
                }
            }
        }
        set
    } else {
        HashSet::new()
    };
    if want == editor.build.cut {
        return;
    }
    for e in editor.build.cut.difference(&want) {
        editor.hide.hidden.remove(e);
    }
    for e in &want {
        editor.hide.hidden.insert(*e);
    }
    editor.build.cut = want;
}

/// Hands off: nothing is put down, and a click on a house shows who lives and works there.
fn look(world: &mut World, editor: &mut Editor, view: &ViewInfo, response: &egui::Response) {
    editor.build.hover = None;
    editor.build.span_from = None;
    editor.build.doomed = None;
    clear_ghost(world, &mut editor.build);
    crate::town_lines::clear_ghost(world, &mut editor.build.lines);
    let Some(pos) = response.hover_pos() else {
        return;
    };
    let (origin, dir) = view.ray(pos);
    let house = pick(world, origin, dir).and_then(|(e, _)| crate::town_dress::house_of(world, e));
    if let Some(b) = house {
        crate::town_dress::outline(world, b);
    }
    if response.clicked() {
        editor.build.building = house.filter(|b| world.get::<Building>(*b).is_some());
    }
}

/// The tool in the scene view: the ghost under the cursor, click to place, Ctrl+click to take
/// a piece out, R to turn, Shift to place freely.
pub fn brush(
    ui: &egui::Ui,
    world: &mut World,
    editor: &mut Editor,
    view: &ViewInfo,
    response: &egui::Response,
) {
    if editor.build.on_houses() {
        editor.build.hover = None;
        editor.build.span_from = None;
        editor.build.doomed = None;
        crate::town_lines::clear_ghost(world, &mut editor.build.lines);
        if crate::town_sketch::brush(ui, world, editor, view, response) {
            update_ghost(world, &mut editor.build);
            return;
        }
        clear_ghost(world, &mut editor.build);
        if crate::town_dress::brush(ui, world, editor, view, response)
            || crate::town_paint::brush(ui, world, editor, view, response)
            || crate::town_ruin::brush(ui, world, editor, view, response)
            || crate::town_part::brush(ui, world, editor, view, response)
        {
            return;
        }
    }
    if editor.build.page == Page::See && !ui.input(|i| i.modifiers.command) {
        look(world, editor, view, response);
        return;
    }
    if editor.build.lines.kind.is_some() {
        editor.build.hover = None;
        editor.build.span_from = None;
        clear_ghost(world, &mut editor.build);
        crate::town_lines::brush(ui, world, editor, view, response);
        return;
    }
    if editor.build.blueprint.is_some() || editor.build.drawing_wall {
        editor.build.span_from = None;
    }
    crate::town_lines::clear_ghost(world, &mut editor.build.lines);
    let (ctrl, shift) = ui.input(|i| (i.modifiers.command, i.modifiers.shift));
    if ui.input(|i| i.key_pressed(egui::Key::R)) && response.hovered() {
        editor.build.turns = (editor.build.turns + 1) % 4;
    }
    let Some(pos) = response.hover_pos() else {
        editor.build.hover = None;
        editor.build.doomed = None;
        clear_ghost(world, &mut editor.build);
        return;
    };
    let (origin, dir) = view.ray(pos);
    let skip = ghost_parts(world, &editor.build);
    let hit = crate::picking::surface_and_normal(world, origin, dir, &|e| skip.contains(&e));
    if ctrl {
        editor.build.hover = None;
        clear_ghost(world, &mut editor.build);
        let picked = pick(world, origin, dir)
            .and_then(|(e, _)| piece_of(world, e).or_else(|| model_of(world, e)));
        editor.build.doomed = picked;
        if let Some(e) = picked {
            outline_piece(world, e, [1.0, 0.35, 0.3, 1.0]);
            if response.clicked() {
                remove(world, editor, e);
            }
        }
        return;
    }
    editor.build.doomed = None;
    let Some((hit, _)) = hit.or_else(|| {
        // Over empty sky: the ground plane.
        (dir.y < -1e-3).then(|| {
            let t = -origin.y / dir.y as f64;
            (origin + dir.as_dvec3() * t, Vec3::Y)
        })
    }) else {
        editor.build.hover = None;
        clear_ghost(world, &mut editor.build);
        return;
    };
    if let Some(ground) = editor.build.keep.picked().map(|k| k.footprint) {
        editor.build.hover = None;
        editor.build.span_from = None;
        let turns = editor.build.turns;
        let root = frame_at(world, turns, ground, false, hit, shift);
        if editor.build.keep.hover != root {
            editor.build.keep.hover = root;
            editor.build.keep.lot = root.and_then(|r| crate::town_keep::lot(world, &r, ground));
        }
        update_ghost(world, &mut editor.build);
        if response.clicked()
            && let Some(root) = editor.build.keep.hover
        {
            clear_ghost(world, &mut editor.build);
            crate::town_keep::stamp(world, editor, root);
        }
        return;
    }
    if editor.build.settle.kind.is_some() {
        editor.build.hover = None;
        editor.build.span_from = None;
        let turns = editor.build.turns;
        crate::town_settle::plan_at(world, &mut editor.build.settle, turns, hit);
        update_ghost(world, &mut editor.build);
        if response.clicked() {
            clear_ghost(world, &mut editor.build);
            crate::town_settle::build(world, editor);
        }
        return;
    }
    if let Some(k) = editor.build.ward {
        editor.build.hover = None;
        editor.build.span_from = None;
        let at = ward_at(world, k, hit, shift);
        editor.build.ward_hover = Some(at);
        update_ghost(world, &mut editor.build);
        if response.clicked() {
            place_ward(world, editor, k, at);
        }
        return;
    }
    if let Some(key) = editor.build.model.clone() {
        editor.build.hover = None;
        editor.build.span_from = None;
        let mut at = model_at(&editor.build, hit, shift);
        // On open water it floats: a quarter of its height under, 0.4 m at most (a skiff
        // draws a hand's breadth, a cargo boat more).
        if let Some(level) = water_level(world, hit)
            && hit.y <= level + 0.02
        {
            let models = editor.build.models.as_deref().unwrap_or_default();
            let tall = models
                .iter()
                .find(|m| m.key == key)
                .and_then(|m| m.size)
                .map_or(1.0, |s| s[1] as f64);
            at.translation.y = level - (0.25 * tall).min(0.4);
        }
        editor.build.model_hover = Some(at);
        update_ghost(world, &mut editor.build);
        if response.clicked() {
            place_model(world, editor, &key, at);
        }
        return;
    }
    if editor.build.blueprint.is_some() {
        editor.build.hover = None;
        editor.build.bp_hover = blueprint_at(world, &editor.build, hit, shift);
        // (Felt anew only where or what it is has changed.)
        if let Some(root) = editor.build.bp_hover {
            let tool = &editor.build;
            let what = format!(
                "{:?}{:?}{:?}{:?}{}{}",
                tool.blueprint, tool.bp_size, tool.style, tool.cover, tool.hip, tool.variant
            );
            let known = tool
                .bp_lot
                .as_ref()
                .is_some_and(|(w, r, _)| *w == what && *r == root);
            if !known {
                let lot = blueprint_lot(world, &editor.build, &root);
                editor.build.bp_lot = Some((what, root, lot));
            }
        }
        update_ghost(world, &mut editor.build);
        if response.clicked()
            && let Some(root) = editor.build.bp_hover
        {
            stamp(world, editor, root);
            editor.build.bp_lot = None;
            // The next stamp of a varied blueprint is a different one.
            let variant = &mut editor.build.variant;
            if *variant != 0 {
                *variant = variant.wrapping_mul(1_664_525).wrapping_add(1_013_904_223) | 1;
            }
            clear_ghost(world, &mut editor.build);
        }
        return;
    }
    if editor.build.drawing_wall {
        editor.build.hover = None;
        if response.secondary_clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            editor.build.wall_from = None;
        }
        let at = if shift {
            hit
        } else {
            DVec3::new(
                (hit.x / 0.5).round() * 0.5,
                hit.y,
                (hit.z / 0.5).round() * 0.5,
            )
        };
        editor.build.wall_hover = Some(at);
        update_ghost(world, &mut editor.build);
        if response.clicked() {
            let from = editor.build.wall_from;
            draw_wall(world, editor, from, at);
            editor.build.wall_from = Some(at);
            clear_ghost(world, &mut editor.build);
        }
        return;
    }
    if editor.build.piece == "house" && editor.build.house.row {
        // Two clicks: a row of houses from the one to the other, their fronts toward the eye.
        editor.build.hover = None;
        if response.secondary_clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            editor.build.span_from = None;
        }
        let to = span_end(hit, editor.build.span_from, shift);
        editor.build.span_hover = Some(to);
        editor.build.house.eye = origin;
        update_ghost(world, &mut editor.build);
        if response.clicked() {
            match editor.build.span_from {
                None => editor.build.span_from = Some(to),
                Some(a) => {
                    if house_row(world, editor, a, to) > 0 {
                        editor.build.span_from = None;
                    }
                }
            }
            clear_ghost(world, &mut editor.build);
        }
        return;
    }
    // A gutter is drawn along the eave the cursor is on or near, a rain chain hangs from it.
    let hung = matches!(editor.build.piece, "rain_gutter" | "rain_chain")
        .then(|| {
            eave(hit, origin, &mut |over| {
                crate::picking::pick_surface(world, over, Vec3::NEG_Y, 80.0, &|e| skip.contains(&e))
            })
        })
        .flatten();
    if kit::spans(editor.build.piece) {
        // Two clicks: the first end, then the far end.
        editor.build.hover = None;
        if response.secondary_clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            editor.build.span_from = None;
        }
        let at = hung.map_or_else(
            || span_end(hit, editor.build.span_from, shift),
            |(edge, _)| edge,
        );
        editor.build.span_hover = Some(at);
        update_ghost(world, &mut editor.build);
        if response.clicked() {
            match editor.build.span_from {
                None => editor.build.span_from = Some(at),
                // (Too close for the piece: the first end stays, for another try.)
                Some(a) => {
                    if span(world, editor, a, at).is_some() {
                        editor.build.span_from = None;
                    }
                }
            }
            clear_ghost(world, &mut editor.build);
        }
        return;
    }
    editor.build.span_from = None;
    editor.build.hover = match hung {
        // (To the nearest decimeter, so that chains share their meshes, and the ghost is not
        // rebuilt at every move of the cursor.)
        Some((edge, foot)) => placement(world, &editor.build, foot, true).map(|p| Placement {
            size: [0.0, ((edge.y - foot.y) * 10.0).round() as f32 / 10.0, 0.0],
            ..p
        }),
        None => placement(world, &editor.build, hit, shift),
    };
    update_ghost(world, &mut editor.build);
    if response.clicked()
        && let Some(p) = editor.build.hover.clone()
    {
        place(world, editor, &p);
        // The ghost stands where the piece now is: rebuild it next frame.
        clear_ghost(world, &mut editor.build);
    }
}

/// Where a click puts an end of a spanning piece for a cursor on `hit`: on the fine grid, and
/// the far end square to the first along the grid when it is nearly so (within a sixteenth
/// of the run, so a bridge between two decks comes out straight), unless `exact` (Shift).
pub fn span_end(hit: DVec3, from: Option<DVec3>, exact: bool) -> DVec3 {
    if exact {
        return hit;
    }
    let fine = |v: f64| (v / kit::FINE).round() * kit::FINE;
    let mut at = DVec3::new(fine(hit.x), hit.y, fine(hit.z));
    if let Some(a) = from {
        let (dx, dz) = ((at.x - a.x).abs(), (at.z - a.z).abs());
        if dz * 16.0 < dx {
            at.z = a.z;
        } else if dx * 16.0 < dz {
            at.x = a.x;
        }
    }
    at
}

pub(crate) fn outline_piece(world: &mut World, e: Entity, color: [f32; 4]) {
    let corners = crate::snap::box_corners(world, e);
    if corners.is_empty() {
        return;
    }
    let (mut lo, mut hi) = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
    for c in corners {
        lo = lo.min(c);
        hi = hi.max(c);
    }
    world
        .resource_mut::<engine::debug::DebugDraw>()
        .aabb(lo, hi, color)
        .on_top();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_models_are_found_by_city_with_their_sizes() {
        let root = std::env::temp_dir().join(format!("town_models_{}", std::process::id()));
        let parts = root.join("fetched/city/vantress/parts");
        std::fs::create_dir_all(&parts).unwrap();
        // Another texture size of the same parts, and a folder with no parts: not offered.
        std::fs::create_dir_all(root.join("fetched/city/vantress/parts1k")).unwrap();
        std::fs::create_dir_all(root.join("fetched/city/compare")).unwrap();
        for name in ["tenement.glb", "crate_empty.glb", "skiff.glb", "sizes.txt"] {
            std::fs::write(parts.join(name), b"").unwrap();
        }
        std::fs::write(root.join("fetched/city/vantress/parts1k/tenement.glb"), b"").unwrap();
        std::fs::write(
            parts.join("sizes.txt"),
            "tenement 9.1 12.5 8.0\nskiff 1.4 0.9 4.2\n",
        )
        .unwrap();
        let found = city_models(&root);
        std::fs::remove_dir_all(&root).ok();
        let labels: Vec<&str> = found.iter().map(|m| m.label.as_str()).collect();
        // The building first, then the small things by name.
        assert_eq!(labels, ["Tenement", "Crate empty", "Skiff"]);
        assert_eq!(found[0].key, "fetched/city/vantress/parts/tenement.glb");
        assert_eq!(found[0].size, Some([9.1, 12.5, 8.0]));
        assert!(found[0].building() && !found[2].building());
        assert_eq!(found[1].size, None);
        // A machine without the folder has none.
        assert!(city_models(&root.join("nowhere")).is_empty());
    }

    #[test]
    fn a_model_stands_on_the_grid_and_varies_only_when_asked() {
        let mut tool = BuildTool::default();
        let at = model_at(&tool, DVec3::new(3.1, 0.6, -2.9), false);
        assert_eq!(at.translation, DVec3::new(3.0, 0.6, -3.0));
        assert_eq!(at.scale, Vec3::ONE);
        assert_eq!(at.rotation, Quat::IDENTITY);
        // Shift keeps the point; R turns it a quarter.
        tool.turns = 1;
        let at = model_at(&tool, DVec3::new(3.1, 0.6, -2.9), true);
        assert_eq!(at.translation, DVec3::new(3.1, 0.6, -2.9));
        assert!((at.rotation.to_euler(EulerRot::YXZ).0 - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
        // Varied: a few degrees and a few percent, never more.
        for v in [1u32, 77_777, 4_000_000_001] {
            tool.variant = v;
            let at = model_at(&tool, DVec3::ZERO, false);
            let turn = at.rotation.to_euler(EulerRot::YXZ).0 - std::f32::consts::FRAC_PI_2;
            assert!(turn.abs() <= 0.071 && (at.scale.x - 1.0).abs() <= 0.061);
        }
    }

    /// A click anywhere on the roof near its edge finds the edge that looks at the eye, and
    /// what is under it; one on the ground, or too far in, finds none.
    #[test]
    fn a_page_takes_up_its_brush_and_a_brush_turns_to_its_page() {
        let mut tool = BuildTool::default();
        tool.open(Page::Finish);
        assert!(tool.paint.brush, "the paint is the first at hand");
        // Another brush of the same page: it stays, and so does the page.
        (tool.paint.brush, tool.ruin.brush) = (false, true);
        tool.open(Page::Finish);
        tool.follow_the_brush();
        assert!(tool.ruin.brush && tool.page == Page::Finish);
        tool.open(Page::Draw);
        assert!(tool.sketch.on && !tool.ruin.brush);
        // Esc puts it down: back to the palette.
        tool.put_brushes_away();
        tool.follow_the_brush();
        assert_eq!(tool.page, Page::Place);
        // Nothing to hold, so looking is left by nothing but a click.
        tool.open(Page::See);
        tool.follow_the_brush();
        assert!(tool.page == Page::See && !tool.on_houses());
    }

    #[test]
    fn a_chain_hangs_from_the_edge_of_the_eave_one_clicks() {
        use engine::render::ResolvedMesh;
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<engine_anim::skin::SkinnedMesh>::default());
        let mut materials = Assets::<StandardMaterial>::default();
        let material = materials.add(StandardMaterial::hex(0x808080));
        world.insert_resource(materials);
        // A deck at 0, a flat roof 4 by 4 with its top at 3, and a barrel under its +z edge.
        for (size, at) in [
            (Vec3::new(30.0, 0.2, 30.0), DVec3::new(0.0, -0.1, 0.0)),
            (Vec3::new(4.0, 0.2, 4.0), DVec3::new(0.0, 2.9, 0.0)),
            (Vec3::new(0.7, 0.7, 0.7), DVec3::new(1.0, 0.35, 2.2)),
        ] {
            let mesh = world
                .resource_mut::<Assets<Mesh>>()
                .add(engine::render::mesh::cuboid(size));
            let renderer = MeshRenderer::new(MeshRef::Handle(mesh), MaterialRef::Handle(material));
            world.spawn((
                GlobalTransform::from(Transform::from_translation(at)),
                ResolvedMesh { mesh, material },
                renderer,
            ));
        }
        let eye = DVec3::new(0.0, 5.0, 12.0);
        let mut under =
            |over| crate::picking::pick_surface(&mut world, over, Vec3::NEG_Y, 80.0, &|_| false);
        for back in [0.02, 0.3, 0.9] {
            let hit = DVec3::new(-1.0, 3.0, 2.0 - back);
            let (edge, foot) = eave(hit, eye, &mut under).unwrap();
            assert!(edge.z > 2.0 && edge.z < 2.2, "{back} m in: {edge}");
            assert!(
                (edge.y - 3.0).abs() < 1e-3 && foot.y.abs() < 1e-3,
                "{edge} {foot}"
            );
        }
        // Over the barrel it ends on the barrel.
        let (_, foot) = eave(DVec3::new(1.0, 3.0, 1.9), eye, &mut under).unwrap();
        assert!((foot.y - 0.7).abs() < 1e-3, "{foot}");
        assert!(eave(DVec3::new(0.0, 3.0, -1.5), eye, &mut under).is_none());
        assert!(eave(DVec3::new(4.0, 0.0, 6.0), eye, &mut under).is_none());
    }

    #[test]
    fn the_cursor_looks_through_the_grass() {
        use engine::render::{MeshInstances, ResolvedMesh};
        let mut world = World::new();
        world.insert_resource(Assets::<engine_anim::skin::SkinnedMesh>::default());
        let mut meshes = Assets::<Mesh>::default();
        let mesh = meshes.add(engine::render::mesh::cuboid(Vec3::ONE));
        world.insert_resource(meshes);
        let mut materials = Assets::<StandardMaterial>::default();
        let material = materials.add(StandardMaterial::hex(0x808080));
        world.insert_resource(materials);
        let mut put = |at: DVec3| {
            let renderer = MeshRenderer::new(MeshRef::Handle(mesh), MaterialRef::Handle(material));
            let at = GlobalTransform::from(Transform::from_translation(at));
            world
                .spawn((at, ResolvedMesh { mesh, material }, renderer))
                .id()
        };
        // A tuft in front of the lens, the anchor of a whole meadow, and the house behind it.
        let tuft = put(DVec3::new(0.0, 0.0, -1.0));
        let house = put(DVec3::new(0.0, 0.0, -9.0));
        world.entity_mut(tuft).insert(MeshInstances::default());
        let (hit, far) = pick(&mut world, DVec3::ZERO, Vec3::NEG_Z).unwrap();
        assert_eq!(hit, house);
        assert!((far - 8.5).abs() < 1e-6, "{far}");
        assert!(ghost_parts(&world, &BuildTool::default()).contains(&tuft));
    }

    #[test]
    fn a_span_s_far_end_squares_up_when_nearly_square() {
        let a = DVec3::new(4.0, 0.6, 2.0);
        // On the fine grid.
        assert_eq!(
            span_end(DVec3::new(1.1, 0.6, 2.9), None, false),
            DVec3::new(1.0, 0.6, 3.0)
        );
        // Nearly due east of the first end: due east.
        assert_eq!(
            span_end(DVec3::new(16.1, 0.6, 2.4), Some(a), false),
            DVec3::new(16.0, 0.6, 2.0)
        );
        // Nearly due south: due south.
        assert_eq!(
            span_end(DVec3::new(4.3, 0.6, 14.0), Some(a), false),
            DVec3::new(4.0, 0.6, 14.0)
        );
        // A real diagonal stays one, and Shift keeps the point as it is.
        assert_eq!(
            span_end(DVec3::new(10.0, 0.6, 9.0), Some(a), false),
            DVec3::new(10.0, 0.6, 9.0)
        );
        let free = DVec3::new(16.13, 0.6, 2.41);
        assert_eq!(span_end(free, Some(a), true), free);
    }

    #[test]
    fn hours_cover_blocks_across_midnight() {
        assert!(covers([0.0, 0.0], 22.0, 6.0), "equal hours are all day");
        assert!(covers([7.0, 18.0], 7.0, 12.0));
        assert!(!covers([8.0, 18.0], 7.0, 12.0));
        assert!(covers([22.0, 6.0], 23.0, 5.0));
        assert!(!covers([22.0, 6.0], 21.0, 5.0));
    }

    #[test]
    fn inns_chapels_and_the_market_need_names_the_days_find() {
        let inn = public_name(&BuildingUse::Tavern, "westend.goose", false).unwrap();
        assert!(!inn.0);
        assert_eq!(inn.2, "westend.inn");
        assert!(
            public_name(&BuildingUse::Tavern, "westend.goose_inn", false)
                .unwrap()
                .0
        );
        assert!(
            public_name(&BuildingUse::Shrine, "brook.chapel", false)
                .unwrap()
                .0
        );
        let m = public_name(&BuildingUse::Yard, "westend.square_1", true).unwrap();
        assert_eq!((m.0, m.2.as_str()), (false, "market"));
        assert!(public_name(&BuildingUse::Yard, "market", true).unwrap().0);
        assert!(public_name(&BuildingUse::Yard, "westend.gardens", false).is_none());
        assert!(public_name(&BuildingUse::Home, "westend.brisk", false).is_none());
    }

    #[test]
    fn people_live_in_a_room_or_one_inside_it() {
        assert!(in_room("brook.lowe", "brook.lowe"));
        assert!(in_room("brook.lowe.loft", "brook.lowe"));
        assert!(!in_room("brook.lowes", "brook.lowe"));
        assert!(!in_room("brook.lowe", ""));
    }

    #[test]
    fn floor_cells_make_room_boxes() {
        let mut fl = BTreeMap::new();
        fl.insert(0, vec![(0, 0), (1, 0), (2, 0)]);
        fl.insert(1, vec![(0, 0)]);
        let boxes = room_boxes(&fl);
        assert_eq!(boxes.len(), 2);
        assert_eq!(boxes[0].center, Vec3::new(6.0, 1.5, 2.0));
        assert_eq!(boxes[0].half_extents, Vec3::new(6.0, 1.5, 2.0));
        assert_eq!(boxes[1].center, Vec3::new(2.0, 4.5, 2.0));
    }

    #[test]
    fn records_read_into_people() {
        let data: Map<String, Value> = serde_json::from_str(
            r#"{"name":"Gerda","household":"household.lowe","home":"westend.lowe",
                "day":{"blocks":[{"from":22,"to":6,"activity":"sleep","room":"westend.lowe"},
                {"from":7,"to":12,"activity":"work","spots":["Hearth"]}]}}"#,
        )
        .unwrap();
        let p = person("gerda", &data);
        assert_eq!(p.name, "Gerda");
        assert_eq!(
            p.work_blocks,
            vec![WorkBlock {
                kinds: vec!["hearth".to_string()],
                from: 7.0,
                to: 12.0,
                room: String::new(),
            }]
        );
        assert_eq!(p.sleeps_in, vec!["westend.lowe".to_string()]);
        let spot = UseSpot {
            owner: "household.lowe".into(),
            ..Default::default()
        };
        assert!(p.owns(&spot));
        assert_eq!(kind_name(&SpotKind::Hearth), "hearth");
    }
}
