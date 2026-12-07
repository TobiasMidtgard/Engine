//! Inside and outside: rooms, the doors and windows between them, and the question "which room
//! is this point in?". Interiors are part of the world (no loading screen): you walk through a
//! door and you are in the inn, and the inn's people were at work there all along.
//!
//! A building's owner (the scene, a village generator) puts a [`Room`] on an entity for each
//! space: boxes in the entity's own frame, a stable name, whether it has a roof (no rain, no
//! snow, no sky light) and how it sounds and how bright the eye expects it. A [`Portal`] on an
//! entity is an opening in a wall: a door or a window, how far open, and the rooms on its two
//! sides. Every frame the engine gathers both into [`Indoors`], which anyone reads:
//!
//! * the weather stops rain and snow at the roof (`Indoors::sheltered`),
//! * the renderer culls by room and portal, lets the sky and the sun in only through open
//!   portals and changes exposure on the way in (Thief's and Unreal's portal visibility, the
//!   eye adapting as you step into a dark smithy),
//! * audio puts on the room's reverb, and a shut door muffles what is behind it,
//! * NPCs find their way through doors, and scripts hear "the player entered the cellar".
//!
//! Rooms nest (a pantry inside a kitchen): the one with the highest `priority` wins, then the
//! smallest. A point in no room is outside.

use engine_core::math::{DAffine3, DVec3, Vec2, Vec3};
use engine_core::prelude::*;

use crate::FocusPoints;

/// One box of a room, in the room entity's own frame, meters.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoomBox {
    pub center: Vec3,
    pub half_extents: Vec3,
}

impl Default for RoomBox {
    fn default() -> Self {
        Self {
            center: Vec3::ZERO,
            half_extents: Vec3::splat(2.0),
        }
    }
}

/// A space inside a building (or under the ground: a cellar, a cave). Its boxes together are
/// its volume; L-shaped halls take two.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Room {
    /// Stable name, unique in the world, the same on every load: "valley.inn.taproom". Scripts,
    /// quests and saves use it.
    pub name: String,
    /// The volume, in the entity's frame.
    pub boxes: Vec<RoomBox>,
    /// Roofed: rain and snow stop at the roof and the sky lights it only through its portals.
    /// A roofless ruin or a courtyard is a room that is not indoor.
    pub indoor: bool,
    /// Reverberation time (RT60), seconds: 0.4 for a small furnished room, 1.5 for a stone hall,
    /// 3+ for a cave.
    pub reverb_s: f32,
    /// How much brighter (+) or darker (−) than outdoors the eye settles in here, EV. Negative
    /// keeps a candle-lit room dark instead of auto exposure lifting it to daylight.
    pub exposure_ev: f32,
    /// Nested rooms: the highest priority wins where rooms overlap, then the smallest.
    pub priority: i32,
}

impl Default for Room {
    fn default() -> Self {
        Self {
            name: String::new(),
            boxes: vec![RoomBox::default()],
            indoor: true,
            reverb_s: 0.6,
            exposure_ev: -1.0,
            priority: 0,
        }
    }
}

impl Room {
    /// An indoor room of one box centered on the entity.
    pub fn new(name: impl Into<String>, half_extents: Vec3) -> Self {
        Self {
            name: name.into(),
            boxes: vec![RoomBox {
                center: Vec3::ZERO,
                half_extents,
            }],
            ..Default::default()
        }
    }
}

/// What a [`Building`] is for.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum BuildingUse {
    /// People live here.
    #[default]
    Home,
    /// A smithy, a mill, a bakery: made things.
    Workshop,
    Shop,
    /// An inn or a tavern.
    Tavern,
    Farm,
    /// A chapel, a shrine, a temple.
    Shrine,
    Barracks,
    /// A barn, a granary, a warehouse.
    Store,
    /// Outdoors (its [`Room`] is not `indoor`): a market square, gardens, a farmyard.
    Yard,
    /// Anything a game adds ("lighthouse").
    Other(String),
}

/// A building as a whole, on its root entity (which also carries its [`Room`]; its walls,
/// doors and furniture are its children): which place it is, what it is for and whose home it
/// is. NPC schedules find homes and workplaces by it, fire and quests name it, the map labels
/// it.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Building {
    /// Place id, the same as its [`Room::name`] and its people's home or work ("westend.brisk").
    pub place: String,
    /// Shown name ("Brisk bakery").
    pub name: String,
    /// What it is for.
    #[serde(rename = "use")]
    pub use_: BuildingUse,
    /// The household that lives here ("household.brisk"), as [`crate::UseSpot::owner`] names
    /// it; empty if none.
    pub household: String,
}

/// What kind of opening a [`Portal`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PortalKind {
    /// People walk through it; it may open and shut.
    #[default]
    Door,
    /// Light, sound and views pass, people don't (unless they climb).
    Window,
    /// Always open: an arch, a gap in a wall, a cave mouth.
    Opening,
}

/// An opening in a wall between two rooms, or a room and the outside. The opening is the
/// rectangle `half_size` (X, Y) in the entity's own XY plane; its front faces +Z.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Portal {
    pub kind: PortalKind,
    /// Half width and half height, meters.
    pub half_size: Vec2,
    /// 0 shut .. 1 wide open (the door's owner writes it as the door swings). Light, sound and
    /// sight pass in proportion; a shut window still lets light through its glass, `glass` says
    /// how much.
    pub open: f32,
    /// Light let through when shut (glass 0.8, shutters 0, a curtain 0.3).
    pub glass: f32,
    /// The room on the front (+Z) side, by [`Room::name`]; empty is outside.
    pub front: String,
    /// The room on the back (−Z) side; empty is outside.
    pub back: String,
}

impl Default for Portal {
    fn default() -> Self {
        Self {
            kind: PortalKind::Door,
            half_size: Vec2::new(0.5, 1.05),
            open: 0.0,
            glass: 0.0,
            front: String::new(),
            back: String::new(),
        }
    }
}

impl Portal {
    /// How much light passes, 0..1.
    pub fn light(&self) -> f32 {
        let open = self.open.clamp(0.0, 1.0);
        open + (1.0 - open) * self.glass.clamp(0.0, 1.0)
    }
}

/// A room as [`Indoors`] holds it this frame.
#[derive(Debug, Clone)]
pub struct RoomEntry {
    pub entity: Entity,
    pub name: String,
    pub indoor: bool,
    pub reverb_s: f32,
    pub exposure_ev: f32,
    pub priority: i32,
    /// World → the room's frame.
    pub to_local: DAffine3,
    pub boxes: Vec<RoomBox>,
    volume: f64,
}

impl RoomEntry {
    /// Is the world point inside the room?
    pub fn contains(&self, p: DVec3) -> bool {
        let l = self.to_local.transform_point3(p).as_vec3();
        self.boxes
            .iter()
            .any(|b| ((l - b.center).abs() - b.half_extents).max_element() <= 0.0)
    }
}

/// A portal as [`Indoors`] holds it this frame.
#[derive(Debug, Clone)]
pub struct PortalEntry {
    pub entity: Entity,
    pub portal: Portal,
    /// The opening's center and its front normal, world space.
    pub center: DVec3,
    pub normal: Vec3,
    /// The opening's half axes in world space (X and Y of its rectangle).
    pub axis_x: Vec3,
    pub axis_y: Vec3,
}

/// Every room and portal this frame, and which room each focus is in. Rebuilt in `PostUpdate`
/// after transforms settle; systems earlier in the frame read last frame's.
#[derive(Resource, Debug, Clone, Default)]
pub struct Indoors {
    pub rooms: Vec<RoomEntry>,
    pub portals: Vec<PortalEntry>,
    /// The room the primary focus (the player) is in; empty outside.
    pub focus_room: String,
}

impl Indoors {
    /// The room a world point is in (nested: highest priority, then smallest), or `None`
    /// outside.
    pub fn room_at(&self, p: DVec3) -> Option<&RoomEntry> {
        self.rooms.iter().filter(|r| r.contains(p)).max_by(|a, b| {
            a.priority
                .cmp(&b.priority)
                .then(b.volume.total_cmp(&a.volume))
        })
    }

    /// Is the point under a roof (rain and snow don't reach it, the sky doesn't light it)?
    pub fn sheltered(&self, p: DVec3) -> bool {
        self.rooms.iter().any(|r| r.indoor && r.contains(p))
    }

    /// The room by name.
    pub fn room(&self, name: &str) -> Option<&RoomEntry> {
        self.rooms.iter().find(|r| r.name == name)
    }

    /// The portals that open onto a room (either side); `""` is the outside.
    pub fn portals_of<'a>(&'a self, room: &'a str) -> impl Iterator<Item = &'a PortalEntry> + 'a {
        self.portals
            .iter()
            .filter(move |p| p.portal.front == room || p.portal.back == room)
    }
}

/// Gather rooms and portals into [`Indoors`] (`PostUpdate`, after transforms propagate).
pub fn gather_indoors_system(
    mut indoors: ResMut<Indoors>,
    focus: Res<FocusPoints>,
    rooms: Query<(Entity, &Room, &GlobalTransform)>,
    portals: Query<(Entity, &Portal, &GlobalTransform)>,
) {
    let indoors = &mut *indoors;
    indoors.rooms.clear();
    for (entity, room, g) in &rooms {
        let s = g.scale().as_dvec3();
        let volume = room
            .boxes
            .iter()
            .map(|b| {
                (b.half_extents.as_dvec3() * s * 8.0)
                    .abs()
                    .element_product()
            })
            .sum();
        indoors.rooms.push(RoomEntry {
            entity,
            name: room.name.clone(),
            indoor: room.indoor,
            reverb_s: room.reverb_s,
            exposure_ev: room.exposure_ev,
            priority: room.priority,
            to_local: g.affine().inverse(),
            boxes: room.boxes.clone(),
            volume,
        });
    }
    indoors.portals.clear();
    for (entity, portal, g) in &portals {
        let a = g.affine();
        let x = a.transform_vector3(DVec3::X).as_vec3();
        let y = a.transform_vector3(DVec3::Y).as_vec3();
        let z = a.transform_vector3(DVec3::Z).as_vec3();
        indoors.portals.push(PortalEntry {
            entity,
            portal: portal.clone(),
            center: g.translation(),
            normal: z.normalize_or_zero(),
            axis_x: x * portal.half_size.x,
            axis_y: y * portal.half_size.y,
        });
    }
    let focus_room = if focus.points.is_empty() {
        None
    } else {
        indoors.room_at(focus.primary()).map(|r| r.name.clone())
    };
    indoors.focus_room = focus_room.unwrap_or_default();
}

pub(crate) fn register(app: &mut App) {
    app.init_resource::<Indoors>()
        .register_component::<Room>(
            "A space inside a building or under ground: name (stable), boxes (center, \
             half_extents in the entity's frame), indoor (roofed: no rain, sky light only \
             through portals), reverb_s, exposure_ev, priority (nested rooms).",
        )
        .register_component::<Building>(
            "A building on its root entity (with its Room; pieces are children): place (id, \
             the same as its Room's name), name (shown), use (Home, Workshop, Shop, Tavern, \
             Farm, Shrine, Barracks, Store, Yard outdoors, or {\"Other\": name}), household \
             (\"household.brisk\"; owns its beds and stalls).",
        )
        .register_component::<Portal>(
            "An opening in a wall in the entity's XY plane, front +Z: kind (Door, Window, \
             Opening), half_size, open 0..1, glass (light let through shut), front and back \
             room names (empty = outside).",
        )
        .add_systems(
            PostUpdate,
            gather_indoors_system
                .after(crate::update_focus_system)
                .in_set(UpdateSet::AfterPropagate),
        )
        .register_api(
            "indoors.at",
            "Which room a world point is in (name, indoor, reverb_s, exposure_ev), or null \
             outside; and the room the player is in.",
            r#"{"point": [10.0, 1.5, -4.0]}"#,
            |world, args| {
                let indoors = world.resource::<Indoors>();
                let room = args
                    .get("point")
                    .and_then(|p| serde_json::from_value::<[f64; 3]>(p.clone()).ok())
                    .and_then(|p| indoors.room_at(DVec3::from_array(p)))
                    .map(|r| {
                        serde_json::json!({
                            "name": r.name, "indoor": r.indoor, "reverb_s": r.reverb_s,
                            "exposure_ev": r.exposure_ev,
                        })
                    });
                Ok(serde_json::json!({
                    "room": room,
                    "player_room": indoors.focus_room,
                    "rooms": indoors.rooms.len(),
                    "portals": indoors.portals.len(),
                }))
            },
        );
}
