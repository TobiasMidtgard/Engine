//! The building kit: modular pieces for houses, castles, villages and raft cities.
//!
//! A placed piece is one entity with a [`KitPiece`] (which piece, its style, roof covering,
//! size, storey and a seed). The [`KitPlugin`] builds its meshes and collider where it stands,
//! in the editor and in games alike: one mesh per material, shared by every equal piece (so a
//! street of the same wall is one mesh drawn many times), stones, tiles and planks laid one by
//! one with their own tints, and one compound collider. Scene and town files keep only the
//! component, so a whole district is a small file, and a better kit improves every town built
//! with it.
//!
//! The grid follows modular kit practice (Skyrim's and Fallout 4's kits; see the editor's
//! `kit.rs`): one cell is [`CELL`] meters square, one storey [`LEVEL`] high. Walls stand on a
//! cell edge with their middle at the origin and their outside towards +Z; floors, roofs and
//! stairs fill cells; free pieces go anywhere.
//!
//! The editor's build tool (games/editor, `town.rs`) places pieces, draws houses and castle
//! walls and stamps blueprints; `engine_world` rooms, use spots and portals it adds next to the
//! pieces are what games read for people and doors.

pub mod build;
pub mod catalog;
pub mod evening;
pub mod ferry;
pub mod grain;
pub mod house;
pub mod mats;
pub mod paint;
pub mod pattern;
pub mod pieces;
pub mod road;
pub mod ruin;
pub mod traverse;
pub mod twine;
pub mod weave;

use std::collections::HashMap;
use std::sync::Arc;

use engine_assets::{Assets, Handle};
use engine_core::prelude::*;
use engine_render::{Image, MaterialRef, Mesh, MeshRef, MeshRenderer, NoMeshLod, StandardMaterial};
use engine_world::physics::{Collider, ColliderShape, RigidBody};

pub use build::{Builder, Rng, Solid};
pub use catalog::{CATALOG, PieceInfo, Snap};
pub use evening::{KitEvening, KitLantern, KitSmoke};
pub use mats::{Dye, Mat, material};
pub use paint::Paint;
pub use pattern::Art;
pub use road::KitRoad;
pub use ruin::Ruin;

/// One grid cell, meters.
pub const CELL: f32 = 4.0;
/// One storey, meters.
pub const LEVEL: f32 = 3.0;

/// How walls, floors and trim are built.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    /// Half-timbered: lime plaster between dark oak posts, rails and braces.
    #[default]
    Timber,
    /// Coursed rubble stone with dressed quoins.
    Stone,
    /// Big dressed ashlar blocks: keeps, curtain walls, towers, gatehouses.
    Castle,
    /// Vantress: black lacquered weatherboards, red trim, decks on floating rafts.
    Lacquer,
}

impl Style {
    pub const ALL: [Style; 4] = [Style::Timber, Style::Stone, Style::Castle, Style::Lacquer];

    pub fn label(self) -> &'static str {
        match self {
            Style::Timber => "Timber",
            Style::Stone => "Stone",
            Style::Castle => "Castle",
            Style::Lacquer => "Vantress",
        }
    }

    /// The word put after a styled piece's name ("Wall (stone)"); timber has none.
    pub fn suffix(self) -> &'static str {
        match self {
            Style::Timber => "",
            Style::Stone => " (stone)",
            Style::Castle => " (castle)",
            Style::Lacquer => " (vantress)",
        }
    }

    /// Wall thickness, meters.
    pub fn thickness(self) -> f32 {
        match self {
            Style::Timber => 0.24,
            Style::Stone => 0.46,
            Style::Castle => 0.9,
            Style::Lacquer => 0.22,
        }
    }

    /// The roof covering this style gets unless told otherwise.
    pub fn cover(self) -> Cover {
        match self {
            Style::Timber => Cover::Clay,
            Style::Stone => Cover::Slate,
            Style::Castle => Cover::Slate,
            Style::Lacquer => Cover::Copper,
        }
    }
}

/// What a roof is covered with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cover {
    /// Red clay tiles, course by course.
    #[default]
    Clay,
    /// Blue-grey slates of uneven widths.
    Slate,
    /// Split wooden shingles, weathered grey.
    Shingle,
    /// Thick straw thatch with a rolled ridge.
    Thatch,
    /// Oxidised copper sheets with standing seams (Vantress).
    Copper,
}

impl Cover {
    pub const ALL: [Cover; 5] = [
        Cover::Clay,
        Cover::Slate,
        Cover::Shingle,
        Cover::Thatch,
        Cover::Copper,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Cover::Clay => "Clay tiles",
            Cover::Slate => "Slate",
            Cover::Shingle => "Shingles",
            Cover::Thatch => "Thatch",
            Cover::Copper => "Copper",
        }
    }
}

/// A piece of the building kit; builds its own meshes and collider (see the crate docs).
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KitPiece {
    /// The piece's key in [`CATALOG`] ("wall", "window", "roof", "tower", "raft", ...).
    pub piece: String,
    pub style: Style,
    /// Roof covering (roofs, towers, porches, wells).
    pub cover: Cover,
    /// Meters: length along X, height, depth along Z. Zeros take the piece's own size.
    pub size: [f32; 3],
    /// The storey it stands on (floors get a footing on storey 0, upper timber walls a jetty).
    pub level: i32,
    /// `seed % 25` picks the building's colours (plaster, paint: see [`mats::Dye`]) and a
    /// piece's own variants; `seed / 25` picks the layout of its stones, tiles and planks.
    /// Pieces that come out the same share one mesh, whatever their building's colours.
    pub seed: u32,
    /// Piece switches (see each piece in [`CATALOG`]): a roof's hip ends, a raft's open sides.
    pub flags: u32,
    /// Which town's parts a `house` is made of ([`house`]): "oak", ...
    #[serde(skip_serializing_if = "String::is_empty")]
    pub look: String,
    /// The bays of a `house` that somebody filled himself.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub swaps: Vec<house::Swap>,
    /// The colours picked for it, in place of its building's own ([`paint`]).
    #[serde(skip_serializing_if = "Paint::is_none")]
    pub paint: Paint,
    /// How far it has fallen to ruin ([`ruin`]).
    #[serde(skip_serializing_if = "Ruin::is_none")]
    pub ruin: Ruin,
}

impl Default for KitPiece {
    fn default() -> Self {
        Self {
            piece: "wall".into(),
            style: Style::Timber,
            cover: Cover::Clay,
            size: [0.0; 3],
            level: 0,
            seed: 0,
            flags: 0,
            look: String::new(),
            swaps: Vec::new(),
            paint: Paint::default(),
            ruin: Ruin::default(),
        }
    }
}

impl KitPiece {
    pub fn new(piece: &str, style: Style) -> Self {
        Self {
            piece: piece.into(),
            style,
            cover: style.cover(),
            ..Default::default()
        }
    }

    pub fn sized(mut self, size: [f32; 3]) -> Self {
        self.size = size;
        self
    }

    pub fn level(mut self, level: i32) -> Self {
        self.level = level;
        self
    }

    pub fn seed(mut self, seed: u32) -> Self {
        self.seed = seed;
        self
    }

    pub fn flags(mut self, flags: u32) -> Self {
        self.flags = flags;
        self
    }

    pub fn look(mut self, look: &str) -> Self {
        self.look = look.into();
        self
    }

    pub fn cover(mut self, cover: Cover) -> Self {
        self.cover = cover;
        self
    }

    /// The piece's size with its defaults filled in.
    pub fn size(&self) -> Vec3 {
        let d = catalog::find(&self.piece).map_or([CELL, LEVEL, CELL], |p| p.size);
        let pick = |v: f32, d: f32| if v > 0.0 { v } else { d };
        Vec3::new(
            pick(self.size[0], d[0]),
            pick(self.size[1], d[1]),
            pick(self.size[2], d[2]),
        )
    }

    /// A stable key for pieces that are built alike (FNV-1a of every field but the paint,
    /// which goes on the materials).
    pub fn key(&self) -> u64 {
        let mut text = format!(
            "{}|{:?}|{:?}|{:?}|{}|{}|{}",
            self.piece, self.style, self.cover, self.size, self.level, self.seed, self.flags
        );
        if !self.look.is_empty() {
            text += &format!("|{}", self.look);
        }
        if !self.swaps.is_empty() {
            text += &format!("|{:?}", self.swaps);
        }
        if !self.ruin.is_none() {
            text += &format!("|{:?}", self.ruin);
        }
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in text.bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        h
    }

    /// Build the piece's geometry. The random layout comes from `seed / 25` alone, so the 25
    /// colourings of a building do not make 25 different walls.
    pub fn build(&self) -> Builder {
        let mut b = Builder::new((self.seed / 25) ^ 0x51ed_270b);
        if self.ruin.is_none() {
            pieces::build(self, &mut b);
            return b;
        }
        b.keep_parts();
        pieces::build(self, &mut b);
        ruin::fall(self, b)
    }
}

/// Shows a piece see-through and solid-less (the editor's ghost of what a click would place).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct KitGhost;

/// On a placed piece: what was built for it (its generated children carry [`KitPart`]).
#[derive(Component, Debug, Clone, Copy)]
pub struct KitBuilt {
    pub key: u64,
    pub ghost: bool,
    pub paint: Paint,
}

/// A mesh or collider made for a piece; never saved (scenes keep the [`KitPiece`]).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct KitPart;

/// On the part of a piece that is the rope or cable someone may be on ([`Mat::LineRope`],
/// [`Mat::LineSteel`]), hanging as it does with nobody on it. Whoever draws it pressed down
/// under a walker or a rider hides this part meanwhile.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct KitStrand;

/// On the part of a piece that is rain water running ([`Mat::Runnel`]): drawn while it rains,
/// and turned about its piece's upright then, so that the turns it is wound in run down.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct KitRunnel;

/// On the part of a piece that is a fire's tongues ([`Art::Flame`]): it goes through its
/// pictures, from one of its own so that no two fires burn in step.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct KitFire {
    pub from: u8,
}

/// A piece built once: its meshes (keyed by what is in them, so equal meshes of different
/// pieces are one asset), each with its material and dye, and its colliders.
pub struct BuiltPiece {
    pub meshes: Vec<(Mat, Dye, Handle<Mesh>)>,
    pub solids: Vec<Solid>,
    pub triangles: usize,
}

/// Pieces built so far, by [`KitPiece::key`].
#[derive(Resource, Default)]
pub struct KitCache {
    pub built: HashMap<u64, Arc<BuiltPiece>>,
    /// The houses merged out of a look's parts, by the same key.
    pub houses: HashMap<u64, Arc<house::BuiltHouse>>,
}

/// How the kit builds and what its houses do by themselves.
#[derive(Resource, Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct KitSettings {
    /// How many new (not yet cached) pieces are built a frame, so a streamed district comes in
    /// over a few frames instead of one long stall.
    pub new_per_frame: u32,
    /// Windows light up at dusk and chimneys smoke ([`evening`]).
    pub evening: bool,
}

impl Default for KitSettings {
    fn default() -> Self {
        Self {
            new_per_frame: 96,
            evening: true,
        }
    }
}

pub struct KitPlugin;

impl Plugin for KitPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<KitCache>()
            .init_resource::<KitSettings>()
            .init_resource::<house::Looks>()
            .register_component::<KitPiece>(
                "A building kit piece that builds its own meshes and collider: piece (wall, \
                 door, window, shop, balcony, corner, floor, roof, gable, chimney, stairs, \
                 tower, curtain, gatehouse, well, fence, raft, rope_bridge, anchor, \
                 water_tower, awning, house, ... see kit.pieces), style (timber/stone/castle/lacquer), \
                 cover (clay/slate/shingle/thatch/copper), size [x, y, z] m (0 = default), \
                 level, seed, flags.",
            )
            .register_component::<KitRoad>(
                "A road that builds its own meshes and collider along its rows: kind (street, \
                 track, path, stream), width m, seed, rows of [x, z, the ground's height at \
                 seven places from its left bank to its right], about 0.8 m apart.",
            )
            .register_resource::<KitSettings>(
                "Building kit: new_per_frame (new piece meshes built a frame), evening (windows \
                 light up at dusk and chimneys smoke).",
            )
            .add_systems(
                Update,
                (
                    (house::look::fetch, build_pieces, road::lay_roads).chain(),
                    (
                        run_in_the_rain,
                        burn,
                        turn,
                        light_beams,
                        evening::windows,
                        house::lamps,
                        evening::smoke,
                        evening::lanterns,
                    ),
                    ferry::lay_ropes,
                )
                    .chain(),
            )
            .add_systems(
                FixedUpdate,
                (ferry::launch, ferry::haul).chain().in_set(SimSet::Input),
            );
        app.register_api(
            "kit.pieces",
            "Every building kit piece: key, name, group, how it snaps, default size, what it \
             is for.",
            "{}",
            |_, _| {
                Ok(serde_json::Value::Array(
                    CATALOG
                        .iter()
                        .map(|p| {
                            serde_json::json!({
                                "key": p.key, "name": p.label, "group": p.group,
                                "snap": format!("{:?}", p.snap), "size": p.size, "tip": p.tip,
                            })
                        })
                        .collect(),
                ))
            },
        );
    }
}

fn ghost_material() -> StandardMaterial {
    StandardMaterial::hex(0x8fd3ff)
        .with_alpha(0.42)
        .with_emissive([0.25, 0.55, 0.9], 0.8)
}

/// A mesh's content as a 128-bit key (two different hash streams over its vertices and
/// indices, so two meshes get one key only when they are the same mesh).
fn mesh_key(m: &Mesh) -> String {
    let (mut a, mut b) = (0xcbf2_9ce4_8422_2325u64, 0x6c62_272e_07bb_0142u64);
    let mut eat = |word: u32| {
        for byte in word.to_le_bytes() {
            a = (a ^ byte as u64).wrapping_mul(0x0100_0000_01b3);
            b = (b.rotate_left(5) ^ byte as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        }
    };
    eat(m.vertices.len() as u32);
    for v in &m.vertices {
        for f in v
            .position
            .iter()
            .chain(&v.normal)
            .chain(&v.uv)
            .chain(&v.color)
        {
            eat(f.to_bits());
        }
    }
    for i in &m.indices {
        eat(*i);
    }
    format!("kit/mesh/{a:016x}{b:016x}")
}

/// Build the meshes of a piece once and register them as assets keyed by their content: a
/// wall of a red-shuttered house and the same wall of a blue-shuttered one are one mesh.
pub fn built(cache: &mut KitCache, meshes: &mut Assets<Mesh>, piece: &KitPiece) -> Arc<BuiltPiece> {
    let key = piece.key();
    if let Some(b) = cache.built.get(&key) {
        return b.clone();
    }
    let b = piece.build();
    let triangles = b.triangles();
    let out = Arc::new(BuiltPiece {
        meshes: b
            .meshes
            .into_iter()
            .filter(|(_, _, m)| !m.indices.is_empty())
            .map(|(mat, dye, m)| {
                let key = mesh_key(&m);
                (mat, dye, meshes.get_or_insert_keyed(&key, || m))
            })
            .collect(),
        solids: b.solids,
        triangles,
    });
    cache.built.insert(key, out.clone());
    out
}

type ToBuild<'a> = (
    Entity,
    &'a KitPiece,
    Option<&'a KitBuilt>,
    Option<&'a Children>,
    Has<KitGhost>,
    Has<engine_world::Climbable>,
    Option<&'a Transform>,
);

/// Pieces that are new, changed, or have just become a ghost.
type Stale = Or<(Changed<KitPiece>, Without<KitBuilt>, Added<KitGhost>)>;
/// The collider boxes of one surface kind (footsteps and fire read the surface).
type SurfaceShapes<'a> = (&'a str, Vec<(Vec3, Quat, ColliderShape)>);

/// Build (or rebuild) the meshes and colliders of pieces that are new or changed.
#[allow(clippy::too_many_arguments)]
pub fn build_pieces(
    mut commands: Commands,
    mut cache: ResMut<KitCache>,
    settings: Res<KitSettings>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: Option<ResMut<Assets<Image>>>,
    surfaces: Option<Res<engine_world::SurfaceMaterials>>,
    looks: Res<house::Looks>,
    pieces: Query<ToBuild, Stale>,
    parts: Query<(), With<KitPart>>,
) {
    let mut fresh = 0u32;
    for (e, piece, done, children, ghost, climbable, at) in &pieces {
        let key = piece.key();
        if done.is_some_and(|d| d.key == key && d.ghost == ghost && d.paint == piece.paint) {
            continue;
        }
        let look = match looks.of(piece) {
            house::Ready::Look(look) => Some(look),
            house::Ready::Kit => None,
            // (Its parts are being read. It is asked for again as long as it is not built.)
            house::Ready::Wait => {
                if done.is_some() {
                    commands.entity(e).remove::<KitBuilt>();
                }
                continue;
            }
        };
        let known = match look {
            Some(_) => cache.houses.contains_key(&key),
            None => cache.built.contains_key(&key),
        };
        if !known {
            if fresh >= settings.new_per_frame {
                continue;
            }
            fresh += 1;
        }
        if let Some(children) = children {
            for c in children.iter() {
                if parts.get(c).is_ok() {
                    commands.entity(c).despawn();
                }
            }
        }
        let mut b = None;
        let solids = if let Some(look) = look {
            let house = cache
                .houses
                .entry(key)
                .or_insert_with(|| Arc::new(house::build(piece, look, &mut meshes)));
            house::dress(&mut commands, e, piece, look, house, at, ghost);
            house.solids.clone()
        } else {
            let made = built(&mut cache, &mut meshes, piece);
            let solids = made.solids.clone();
            b = Some(made);
            solids
        };
        for (mat, dye, handle) in b.iter().flat_map(|b| &b.meshes) {
            let material = if ghost {
                ghost_material()
            } else {
                // The building's colour goes on the material, so the mesh stays shared.
                let mut m = material(*mat);
                piece.paint.lay(&mut m, *mat, *dye, piece.seed);
                if let Some(images) = images.as_mut() {
                    wear(&mut m, *mat, images);
                }
                m
            };
            let mut r = MeshRenderer::new(MeshRef::Handle(*handle), MaterialRef::Inline(material));
            r.cast_shadows = !ghost && mat.casts_shadow();
            // (Rain water starts out dry, a beam unlit.)
            r.visible = match mat {
                Mat::Runnel => ghost,
                Mat::Drawn(Art::Shaft | Art::Evening(_)) => false,
                _ => true,
            };
            let part = commands
                .spawn((KitPart, Transform::IDENTITY, r, ChildOf(e)))
                .id();
            match mat {
                Mat::LineRope | Mat::LineSteel => {
                    commands.entity(part).insert(KitStrand);
                }
                Mat::Runnel => {
                    commands.entity(part).insert(KitRunnel);
                }
                Mat::Drawn(Art::Flame(from)) if !ghost => {
                    let from = from + (e.index_u32() % pattern::FLAME_FRAMES as u32) as u8;
                    commands.entity(part).insert(KitFire { from });
                }
                Mat::Drawn(Art::Shaft) => {
                    commands.entity(part).insert(KitShaft);
                }
                Mat::Drawn(Art::Evening(_)) if !ghost => {
                    commands.entity(part).insert(KitEvening::new(piece));
                }
                // (Simplified, a wall of ivy loses leaf after leaf and stands bare from afar.)
                Mat::Drawn(Art::Ivy(_) | Art::Bloom(_) | Art::Hedge(_)) => {
                    commands.entity(part).insert(NoMeshLod);
                }
                _ => {}
            }
            if let Some((axis, by)) = pieces::mill::turns(piece).filter(|_| !ghost) {
                // (No two mills stand alike.)
                let angle = (piece.seed % 97) as f32 * 0.37;
                commands.entity(part).insert((
                    KitTurn {
                        axis,
                        by,
                        angle,
                        rate: None,
                    },
                    Transform::from_rotation(Quat::from_axis_angle(axis, angle)),
                ));
            }
        }
        if !ghost {
            evening::chimney(&mut commands, e, piece);
            evening::lantern(&mut commands, e, piece);
        }
        if !ghost && !solids.is_empty() {
            // One compound per surface (footsteps and fire read the surface).
            let mut by_surface: Vec<SurfaceShapes> = Vec::new();
            for s in &solids {
                let name = s.mat.surface();
                let shape = ColliderShape::Cuboid {
                    half_extents: s.half,
                };
                match by_surface.iter_mut().find(|(n, _)| *n == name) {
                    Some((_, v)) => v.push((s.center, s.rot, shape)),
                    None => by_surface.push((name, vec![(s.center, s.rot, shape)])),
                }
            }
            for (name, shapes) in by_surface {
                let mut collider = Collider {
                    shape: ColliderShape::Compound(shapes),
                    ..Default::default()
                };
                if let Some(s) = &surfaces {
                    collider.surface = s.id_or_default(name);
                }
                commands.spawn((
                    KitPart,
                    Transform::IDENTITY,
                    RigidBody::fixed(),
                    collider,
                    ChildOf(e),
                ));
            }
        }
        commands.entity(e).insert(KitBuilt {
            key,
            ghost,
            paint: piece.paint,
        });
        // Ladders and nets are climbable (the engine_world contract); a ghost is not.
        match traverse::climb(piece).filter(|_| !ghost) {
            Some(climb) => {
                commands.entity(e).insert(climb);
            }
            None if climbable => {
                commands.entity(e).remove::<engine_world::Climbable>();
            }
            None => {}
        }
    }
}

/// Lay its picture on a material that has one (painted the first time a piece wears it).
fn wear(m: &mut StandardMaterial, mat: Mat, images: &mut Assets<Image>) {
    if let Mat::Sawn(_) = mat {
        // (Both are painted at once: the relief is kept for the line after.)
        let mut relief = None;
        m.base_color_texture = Some(images.get_or_insert_keyed("kit/grain", || {
            let (colour, bumps) = grain::paint();
            relief = Some(bumps);
            colour
        }));
        m.normal_texture = Some(images.get_or_insert_keyed("kit/grain/relief", || {
            relief.unwrap_or_else(|| grain::paint().1)
        }));
        return;
    }
    if matches!(mat, Mat::Laid | Mat::LineRope) {
        let mut relief = None;
        m.base_color_texture = Some(images.get_or_insert_keyed("kit/twine", || {
            let (colour, bumps) = twine::paint();
            relief = Some(bumps);
            colour
        }));
        m.normal_texture = Some(images.get_or_insert_keyed("kit/twine/relief", || {
            relief.unwrap_or_else(|| twine::paint().1)
        }));
        return;
    }
    if mat == Mat::Sacking {
        let mut relief = None;
        m.base_color_texture = Some(images.get_or_insert_keyed("kit/weave", || {
            let (colour, bumps) = weave::paint();
            relief = Some(bumps);
            colour
        }));
        m.normal_texture = Some(images.get_or_insert_keyed("kit/weave/relief", || {
            relief.unwrap_or_else(|| weave::paint().1)
        }));
        return;
    }
    let Mat::Drawn(art) = mat else {
        return;
    };
    let image = images.get_or_insert_keyed(&format!("kit/{art:?}"), || art.paint());
    m.base_color_texture = Some(image);
    if matches!(art, Art::Flame(_) | Art::Shaft | Art::Evening(_)) {
        m.emissive_texture = Some(image);
    }
}

/// A part of a piece that goes round ([`pieces::mill::turns`]): a mill's sails, a water wheel,
/// a lighthouse's lamp.
#[derive(Component, Debug, Clone, Copy)]
pub struct KitTurn {
    axis: Vec3,
    by: pieces::mill::Drive,
    /// Where it stands, radians, and how fast it goes; no speed yet before its first step.
    angle: f32,
    rate: Option<f32>,
}

/// On a lighthouse's beams: there from dusk to dawn, and by day only in the dark of a storm.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct KitShaft;

fn light_beams(
    weather: Option<Res<engine_world::WeatherState>>,
    mut shafts: Query<&mut MeshRenderer, With<KitShaft>>,
) {
    let dark = weather.is_some_and(|w| w.daylight() * (1.0 - 0.8 * w.storm) < 0.3);
    for mut renderer in &mut shafts {
        if renderer.visible != dark {
            renderer.visible = dark;
        }
    }
}

/// Lamps and wheels further from the player than this stand still; sails are seen from far.
const TURN_REACH: f64 = 260.0;
const SAILS_REACH: f64 = 1600.0;

/// Mills and lamps turn: sails with the wind, and as slow to take up a gust as so much timber is.
fn turn(
    time: Res<Time>,
    weather: Option<Res<engine_world::WeatherState>>,
    focus: Option<Res<engine_world::FocusPoints>>,
    mut parts: Query<(&GlobalTransform, &mut KitTurn, &mut Transform)>,
) {
    use pieces::mill::Drive;
    let dt = time.delta_secs().min(0.1);
    let wind = weather.map_or(5.0, |w| w.wind.length());
    for (at, mut turn, mut transform) in &mut parts {
        let (aim, reach) = match turn.by {
            Drive::Wind => (((wind - 1.0) * 0.2).clamp(0.0, 1.7), SAILS_REACH),
            Drive::Water => (0.55, TURN_REACH),
            Drive::Clock => (0.42, SAILS_REACH),
        };
        let rate = turn
            .rate
            .map_or(aim, |r| r + (aim - r) * (dt * 0.2).min(1.0));
        turn.rate = Some(rate);
        turn.angle = (turn.angle + rate * dt) % std::f32::consts::TAU;
        let near = focus
            .as_ref()
            .is_none_or(|f| f.distance(at.translation()) < reach);
        if near {
            transform.rotation = Quat::from_axis_angle(turn.axis, turn.angle);
        }
    }
}

/// How many pictures of a fire go by in a second.
const FLAME_RATE: f64 = 13.0;
/// Fires further from the player than this stand still.
const FLAME_REACH: f64 = 60.0;

/// Fires burn: their tongues go through their pictures.
fn burn(
    time: Res<Time>,
    focus: Option<Res<engine_world::FocusPoints>>,
    images: Option<ResMut<Assets<Image>>>,
    mut frames: Local<Vec<Handle<Image>>>,
    mut fires: Query<(&GlobalTransform, &KitFire, &mut MeshRenderer)>,
) {
    let Some(mut images) = images else {
        return;
    };
    if fires.is_empty() {
        return;
    }
    let now = (time.elapsed_secs_f64() * FLAME_RATE) as u64;
    if frames.is_empty() || frames.iter().any(|f| images.get(*f).is_none()) {
        *frames = (0..pattern::FLAME_FRAMES)
            .map(|f| {
                let art = Art::Flame(f);
                images.get_or_insert_keyed(&format!("kit/{art:?}"), || art.paint())
            })
            .collect();
    }
    for (at, fire, mut renderer) in &mut fires {
        let near = focus
            .as_ref()
            .is_none_or(|f| f.distance(at.translation()) < FLAME_REACH);
        let frame = frames[((now + fire.from as u64) % frames.len() as u64) as usize];
        let shown = matches!(
            &renderer.material,
            MaterialRef::Inline(m) if m.emissive_texture == Some(frame)
        );
        if near
            && !shown
            && let MaterialRef::Inline(m) = &mut renderer.material
        {
            m.base_color_texture = Some(frame);
            m.emissive_texture = Some(frame);
        }
    }
}

/// How often a runnel turns in a second: with a turn to every 16 cm, water that comes down at
/// a meter a second.
const RUNNEL_TURNS: f32 = 6.0;
/// Runnels further from the player than this hang still.
const RUNNEL_REACH: f64 = 45.0;

/// Rain water runs down the chains and into the barrels while it rains, and only then.
fn run_in_the_rain(
    time: Res<Time>,
    weather: Option<Res<engine_world::WeatherState>>,
    focus: Option<Res<engine_world::FocusPoints>>,
    mut runnels: Query<(&GlobalTransform, &mut Transform, &mut MeshRenderer), With<KitRunnel>>,
) {
    let Some(weather) = weather else {
        return;
    };
    let rains = weather.precipitation_mm_h > 0.3
        && weather.precipitation_kind == engine_world::PrecipitationKind::Rain;
    let turn = (time.elapsed_secs_f64() * RUNNEL_TURNS as f64).fract() as f32;
    for (at, mut transform, mut renderer) in &mut runnels {
        if renderer.visible != rains {
            renderer.visible = rains;
        }
        let near = focus
            .as_ref()
            .is_none_or(|f| f.distance(at.translation()) < RUNNEL_REACH);
        if rains && near {
            transform.rotation = Quat::from_rotation_y(-turn * std::f32::consts::TAU);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_catalog_piece_builds_in_every_style() {
        for p in CATALOG {
            for style in Style::ALL {
                let piece = KitPiece::new(p.key, style);
                let b = piece.build();
                assert!(b.triangles() > 0, "{} ({style:?}) built nothing", p.key);
                for (_, _, m) in &b.meshes {
                    for v in &m.vertices {
                        assert!(
                            v.position.iter().all(|c| c.is_finite()),
                            "{} ({style:?}) has a non-finite vertex",
                            p.key
                        );
                    }
                }
            }
        }
    }

    /// An old raft's deck covers the raft as a new one's does, and only the old one has
    /// moss, sedge and standing water on it.
    #[test]
    fn an_old_deck_is_whole_and_only_it_is_overgrown() {
        use crate::mats::Mat;
        use crate::pieces::water::FRESH;
        let span = |b: &crate::build::Builder, mat: Mat| {
            let mut x = (f32::MAX, f32::MIN);
            for (m, _, mesh) in &b.meshes {
                if m.whole() == mat {
                    for v in &mesh.vertices {
                        x = (x.0.min(v.position[0]), x.1.max(v.position[0]));
                    }
                }
            }
            x
        };
        for seed in [0, 25, 475, 2375] {
            let raft = KitPiece::new("raft", Style::Lacquer)
                .sized([12.0, 0.6, 9.6])
                .seed(seed);
            let (old, new) = (raft.build(), raft.clone().flags(FRESH).build());
            let (lo, hi) = span(&old, Mat::Deck);
            assert!(
                lo < -5.97 && hi > 5.97,
                "seed {seed}: planks from {lo} to {hi}"
            );
            assert!(
                lo > -6.05 && hi < 6.05,
                "seed {seed}: planks from {lo} to {hi}"
            );
            for mat in [Mat::Moss, Mat::Sedge, Mat::Puddle] {
                let has = |b: &crate::build::Builder| b.meshes.iter().any(|(m, _, _)| *m == mat);
                assert!(has(&old), "seed {seed}: an old deck without {mat:?}");
                assert!(!has(&new), "seed {seed}: a new deck with {mat:?}");
            }
            // What grows on it stays on it.
            for mat in [Mat::Moss, Mat::Sedge, Mat::Puddle] {
                let (lo, hi) = span(&old, mat);
                assert!(
                    lo > -6.3 && hi < 6.3,
                    "seed {seed}: {mat:?} from {lo} to {hi}"
                );
            }
        }
    }

    #[test]
    fn equal_pieces_share_a_key_and_differences_do_not() {
        let a = KitPiece::new("wall", Style::Stone);
        assert_eq!(a.key(), a.clone().key());
        assert_ne!(a.key(), a.clone().seed(3).key());
        assert_ne!(a.key(), KitPiece::new("wall", Style::Timber).key());
    }

    #[test]
    fn a_buildings_colours_do_not_make_new_meshes() {
        let mut meshes = Assets::<Mesh>::default();
        let mut cache = KitCache::default();
        for key in ["wall", "window", "door", "gable", "roof"] {
            for style in [Style::Timber, Style::Lacquer] {
                // Seeds 3 and 17 are two colourings of the same layout (both under 25).
                let a = built(&mut cache, &mut meshes, &KitPiece::new(key, style).seed(3));
                let b = built(&mut cache, &mut meshes, &KitPiece::new(key, style).seed(17));
                assert_eq!(a.meshes.len(), b.meshes.len(), "{key} ({style:?})");
                for (x, y) in a.meshes.iter().zip(&b.meshes) {
                    assert_eq!((x.0, x.1), (y.0, y.1), "{key} ({style:?})");
                    assert!(x.2 == y.2, "{key} ({style:?}) {:?} is two meshes", x.0);
                }
            }
        }
        // The colours themselves still differ: they are on the material.
        let wall = built(
            &mut cache,
            &mut meshes,
            &KitPiece::new("wall", Style::Timber),
        );
        assert!(wall.meshes.iter().any(|(_, dye, _)| *dye == Dye::Plaster));
        assert_ne!(Dye::Plaster.color(3), Dye::Plaster.color(17));
        assert_ne!(Dye::Paint.color(3), Dye::Paint.color(17));
    }

    #[test]
    fn a_layout_is_picked_by_the_seed_over_25() {
        let key = |seed: u32| {
            let b = KitPiece::new("wall", Style::Stone).seed(seed).build();
            b.meshes
                .iter()
                .map(|(_, _, m)| mesh_key(m))
                .collect::<Vec<_>>()
        };
        assert_eq!(key(0), key(24));
        assert_ne!(key(0), key(25));
    }

    #[test]
    fn pieces_read_from_json_with_defaults() {
        let p: KitPiece = serde_json::from_str(r#"{"piece":"tower","style":"castle"}"#).unwrap();
        assert_eq!(p.style, Style::Castle);
        assert!(p.size().x > 0.0);
    }
}

#[cfg(test)]
mod budget {
    use super::*;

    #[test]
    #[ignore]
    fn print_triangle_counts() {
        for p in CATALOG {
            let mut line = format!("{:12}", p.key);
            for style in Style::ALL {
                let b = KitPiece::new(p.key, style).build();
                line += &format!(" {:>7}", b.triangles());
            }
            println!("{line}");
        }
        for (name, piece) in [
            (
                "roof 12x8",
                KitPiece::new("roof", Style::Timber).sized([12.0, 0.0, 8.0]),
            ),
            (
                "hip 12x8",
                KitPiece::new("roof", Style::Stone)
                    .sized([12.0, 0.0, 8.0])
                    .flags(1),
            ),
            (
                "thatch 8x6",
                KitPiece::new("roof", Style::Timber)
                    .sized([8.0, 0.0, 6.0])
                    .cover(Cover::Thatch),
            ),
            (
                "copper 8x8",
                KitPiece::new("roof", Style::Lacquer).sized([8.0, 0.0, 8.0]),
            ),
            (
                "curtain 16",
                KitPiece::new("curtain", Style::Castle).sized([16.0, 8.0, 2.6]),
            ),
        ] {
            println!("{name:12} {}", piece.build().triangles());
        }
    }
}
