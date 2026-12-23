//! A town peopled from its plan: a city laid out by a script or a generator (decks over the
//! water, house models, a market square full of stalls) gets the rooms, the places and the
//! people that the residents' days need ([`people_town`]), so all the town life in this crate
//! (work, market, chats, the inn, the crier, wash day, water from the well, funerals and
//! weddings, children's games, the watch) runs there with no hand-written records.
//!
//! * **Floors.** Each [`Walk`] (a deck, a quay, a bridge, a plank walk) becomes an invisible
//!   box [`Collider`] with its top at the walk's height: the NPC grid finds the walkable
//!   surfaces from colliders, so people keep to the decks and the bridges and never wade.
//! * **Houses.** Each [`PlanHouse`] becomes a roofed [`Room`] a little inside its footprint
//!   (so its outer walls keep the sky light), with the places its use calls for: beds, a
//!   hearth, a chair and a bench at home; a counter in a shop; benches in a workshop; the
//!   counter, the hearth and tables in a tavern; an altar in a temple; a post at a hall's door;
//!   at a warehouse, work places out on the quay before its door where the dockers handle the
//!   cargo. Local +Z is the house's front (its door side).
//! * **Yards.** Each [`PlanYard`] becomes an open room with places to lean along its edges
//!   (the square named [`MARKET_ROOM`] is the market); a yard may keep a [`CrowdDistrict`] of
//!   strollers as well.
//! * **Stalls.** Each [`PlanStall`] is a stall owned by one stallholder.
//! * **Street furniture.** Each [`PlanPiece`] (a bench, a wash tub, a cook stand, a brazier, a
//!   net rack, timber, eel pots: the town draws them) stands as an obstacle people walk round,
//!   and those by a house's door are its household's to sit on, wash in and cook at
//!   ([`crate::street`]); braziers are lit on cold days and warmed at ([`crate::cold`]).
//! * **People.** Every workplace gets its workers from the homes nearest it (two at most from
//!   a house); a home's household is its worker (a docker at the nearest warehouse if no
//!   workplace is left), often a spouse keeping the house, and sometimes a child or an elder.
//!   Each is a [`Resident`] by their trade's day ([`Resident::living`]) with a name and a body
//!   (a calm [`Npc`] with a stand-in), spread from a hash of the plan's seed and the house,
//!   never from entity ids.
//!
//! As the editor's town builder links its people (engine-design/rpg-gap-plan), only filled in
//! from the plan instead of by hand. Records: `npc.<town>.<house>.<k>`, rooms
//! `<town>.<house>.<use>` ([`room_of`]), households `household.<room>`.

use engine_core::prelude::*;
use engine_render::{MeshRenderer, Shape, StandardMaterial};
use engine_world::physics::Collider;
use engine_world::{Room, SpotKind, UseSpot};

use crate::agent::{Npc, NpcWeapon};
use crate::crowd::CrowdDistrict;
use crate::days::Resident;
use crate::errands::mix;
use crate::seed::Seed;
pub use crate::street::{PieceKind, PlanPiece};
use crate::trades::MARKET_ROOM;
use crate::visuals::StandIn;

/// A house's room keeps this far inside its footprint, meters, so its walls stay outdoors.
pub const ROOM_INSET_M: f64 = 0.6;
/// A house's room is this high, meters (one storey: the people are on the ground floor).
pub const ROOM_H: f64 = 2.8;
/// Workers drawn from one house at most.
pub const WORKERS_PER_HOUSE: usize = 2;
/// A walk narrower than twice this is a bridge (m).
pub const BRIDGE_HALF_M: f64 = 1.3;
/// How far from a warehouse's door its landing may be (m).
pub const LANDING_REACH_M: f64 = 40.0;
/// A place to lean every this many meters along a yard's edge, at most this many a yard.
pub const LEAN_EVERY_M: f64 = 4.0;
pub const LEANS_MOST: usize = 16;
/// Of a hundred homes: with a spouse keeping house, with a child, with an elder.
const SPOUSE_IN: u64 = 70;
const CHILD_IN: u64 = 45;
const ELDER_IN: u64 = 25;

/// A walkable floor: a deck, a quay, a bridge, a plank walk. `top` is the middle of its top
/// face; `half` its half size across (local X) and along (local Z).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Walk {
    pub top: DVec3,
    pub half: DVec2,
    pub yaw: f32,
    /// How thick the floor is, meters (down from the top).
    pub thick: f32,
}

impl Walk {
    pub fn new(top: DVec3, half: DVec2, yaw: f32) -> Self {
        Self {
            top,
            half,
            yaw,
            thick: 0.4,
        }
    }
}

/// What a house is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Use {
    Home,
    /// A shop: a counter inside the door, a shopkeeper.
    Shop,
    /// Benches: a cooper, a weaver, a tanner, a boatwright.
    Workshop,
    /// The counter, the hearth and tables: the innkeeper and whoever drinks there.
    Tavern,
    /// Cargo handled on the quay before the door by dockers.
    Warehouse,
    /// An altar and a priest.
    Temple,
    /// A hall of the town (the court, the guild): the watch at its door.
    Hall,
}

/// A house of the plan: its footprint on the deck (`floor` is the middle of its ground floor),
/// local +Z its front.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanHouse {
    /// Unique in the town ("r12c4"): its room is `<town>.<id>`.
    pub id: String,
    pub use_: Use,
    pub floor: DVec3,
    /// Half its width (local X) and depth (local Z), meters.
    pub half: DVec2,
    pub yaw: f32,
    /// A workshop's trade ("cooper", "tanner"); empty picks one.
    pub trade: String,
}

/// An open yard: a square, a quay, a lane end. The market square is named [`MARKET_ROOM`].
#[derive(Debug, Clone, PartialEq)]
pub struct PlanYard {
    pub name: String,
    pub centre: DVec3,
    pub half: DVec2,
    pub yaw: f32,
    /// Strollers kept here besides the townsfolk (a [`CrowdDistrict`]); 0 for none.
    pub crowd: u32,
}

/// A market stall: where its keeper stands, facing the buyers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlanStall {
    pub at: DVec3,
    pub facing: Vec3,
}

/// A building plot where the neighbours will raise a house frame ([`crate::raising`]): the
/// middle of the frame, along it toward its front, and the house of the household it is for
/// (empty: the nearest home). It wants open ground about it ([`crate::raising::ROOM_M`]).
#[derive(Debug, Clone, PartialEq)]
pub struct PlanPlot {
    pub at: DVec3,
    pub facing: Vec3,
    pub owner: String,
}

/// A town to people.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TownPlan {
    /// The town's id ("vantress"): the prefix of its rooms and records.
    pub town: String,
    pub seed: u64,
    pub walks: Vec<Walk>,
    pub houses: Vec<PlanHouse>,
    pub yards: Vec<PlanYard>,
    pub stalls: Vec<PlanStall>,
    /// The street's furniture ([`crate::street`]).
    pub pieces: Vec<PlanPiece>,
    /// The most people (0: no limit); workplaces are filled first, nearest the market first.
    pub most: usize,
    /// Building plots, a frame to be raised on each.
    pub plots: Vec<PlanPlot>,
}

/// What [`people_town`] made.
#[derive(Debug, Clone, Default)]
pub struct Peopled {
    pub folk: Vec<Entity>,
    /// The town's dog ([`crate::town_dog`]).
    pub dogs: Vec<Entity>,
    pub rooms: usize,
    pub spots: usize,
    pub floors: usize,
}

/// One to be: record id, name, role, home room, work room, where they start.
#[derive(Debug, Clone, PartialEq)]
pub struct Person {
    pub id: String,
    pub name: String,
    pub role: String,
    pub home: String,
    pub work: String,
    pub groups: Vec<String>,
    pub at: DVec3,
    /// Where they work (a stall's place, a house's door); their home's door if nowhere.
    pub work_at: DVec3,
}

/// A workplace still wanting hands: its room, the role, how many, where.
struct Place {
    room: String,
    role: String,
    owner: Owner,
    hands: usize,
    at: DVec3,
}

/// Whose a workplace's spots are.
#[derive(Debug, Clone, PartialEq)]
enum Owner {
    /// The one worker's own.
    Worker,
    /// All its workers' (a faction of them).
    Crew(String),
}

const FIRST: &[&str] = &[
    "Ada", "Bram", "Cora", "Dell", "Edda", "Finn", "Greta", "Hale", "Ines", "Jory", "Kesta", "Lom",
    "Mira", "Nils", "Orla", "Pell", "Quill", "Rhea", "Sab", "Tamsin", "Ulric", "Vela", "Wenna",
    "Yorik", "Zella", "Anselm", "Bryn", "Calla", "Dunstan", "Elsa", "Fenna", "Garrick", "Hild",
    "Ivo", "Jessa", "Kit", "Lark", "Magnus", "Nell", "Oswin", "Perrin", "Rook", "Saskia", "Teodor",
    "Una", "Vossler", "Willa", "Aldo", "Beatrix", "Corwin",
];
const LAST: &[&str] = &[
    "Reed", "Marsh", "Pike", "Tarrow", "Fenwick", "Silt", "Brack", "Holloway", "Mosser", "Carp",
    "Lantry", "Wick", "Ashby", "Coble", "Draper", "Eelman", "Fogg", "Gull", "Hawser", "Inch",
    "Keel", "Lowe", "Mudd", "Netley", "Oakum", "Puddock", "Quay", "Rush", "Sallow", "Teal",
    "Umber", "Vane", "Wherry", "Yarrow", "Bollard", "Cask", "Dredge", "Ebb", "Flint", "Grebe",
];
const CRAFTS: &[&str] = &[
    "cooper",
    "weaver",
    "tanner",
    "boatwright",
    "ropemaker",
    "net maker",
    "potter",
    "chandler",
];

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// A point of a house in its own frame (x across, z toward the front, y up from the floor).
fn local(h: &PlanHouse, x: f64, y: f64, z: f64) -> DVec3 {
    let r = Quat::from_rotation_y(h.yaw).as_dquat();
    h.floor + r * DVec3::new(x, y, z)
}

/// The house's front, outward.
fn front(h: &PlanHouse) -> Vec3 {
    Quat::from_rotation_y(h.yaw) * Vec3::Z
}

/// Just outside the door, on the deck.
pub fn door(h: &PlanHouse) -> DVec3 {
    local(h, 0.0, 0.0, h.half.y + 0.7)
}

/// The room of house `h` in town `town`: `<town>.<id>.<use>`. The use says what it is (the inn
/// and the altar are found by name) and ends the name, so no house's room is the beginning of
/// another's ("r1c2" and "r1c20"), as day blocks take rooms by the beginning of their names.
pub fn room_of(town: &str, h: &PlanHouse) -> String {
    let use_ = match h.use_ {
        Use::Home => "home",
        Use::Shop => "shop",
        Use::Workshop => "workshop",
        Use::Tavern => "tavern",
        Use::Warehouse => "warehouse",
        Use::Temple => "temple",
        Use::Hall => "hall",
    };
    format!("{town}.{}.{use_}", h.id)
}

/// Who lives where and works where, before anything is spawned (pure: the same plan gives
/// the same people).
pub fn plan_people(plan: &TownPlan) -> Vec<Person> {
    let t = &plan.town;
    let market = plan
        .yards
        .iter()
        .find(|y| y.name == MARKET_ROOM)
        .map(|y| y.centre)
        .or_else(|| plan.stalls.first().map(|s| s.at))
        .unwrap_or(DVec3::ZERO);
    // The workplaces, nearest the market first (they are filled first).
    let mut places: Vec<Place> = Vec::new();
    for h in &plan.houses {
        let room = room_of(t, h);
        let hm = mix((plan.seed, &h.id, "use"));
        let (role, owner, hands) = match h.use_ {
            Use::Home => continue,
            Use::Shop => ("shopkeeper".to_string(), Owner::Worker, 1),
            Use::Workshop => {
                let craft = if h.trade.is_empty() {
                    CRAFTS[(hm % CRAFTS.len() as u64) as usize].to_string()
                } else {
                    h.trade.clone()
                };
                (
                    craft,
                    Owner::Crew(format!("faction.{room}")),
                    1 + (hm / 7 % 2) as usize,
                )
            }
            Use::Tavern => ("innkeeper".into(), Owner::Worker, 1),
            Use::Warehouse => (
                "docker".into(),
                Owner::Crew(format!("faction.{room}")),
                2 + (hm / 7 % 2) as usize,
            ),
            Use::Temple => ("priest".into(), Owner::Worker, 1),
            Use::Hall => ("guard".into(), Owner::Crew(format!("faction.{room}")), 2),
        };
        places.push(Place {
            room,
            role,
            owner,
            hands,
            at: door(h),
        });
    }
    for (k, s) in plan.stalls.iter().enumerate() {
        let ware = ["fishmonger", "mercer", "chandler", "grocer", "butcher"]
            [(mix((plan.seed, k, "ware")) % 5) as usize];
        places.push(Place {
            room: stall_room(plan, s.at),
            role: ware.into(),
            owner: Owner::Worker,
            hands: 1,
            at: s.at,
        });
    }
    places.sort_by(|a, b| flat(a.at, market).total_cmp(&flat(b.at, market)));
    // The homes and their workers.
    let homes: Vec<&PlanHouse> = plan.houses.iter().filter(|h| h.use_ == Use::Home).collect();
    let mut taken = vec![0usize; homes.len()];
    // (home index, role, work room, groups, where)
    type Worker = (usize, String, String, Vec<String>, DVec3);
    let mut workers: Vec<Worker> = Vec::new();
    for p in &mut places {
        while p.hands > 0 {
            let Some(i) = (0..homes.len())
                .filter(|&i| taken[i] < WORKERS_PER_HOUSE)
                .min_by(|&a, &b| flat(door(homes[a]), p.at).total_cmp(&flat(door(homes[b]), p.at)))
            else {
                break;
            };
            taken[i] += 1;
            p.hands -= 1;
            let groups = match &p.owner {
                Owner::Worker => Vec::new(),
                Owner::Crew(f) => vec![f.clone()],
            };
            workers.push((i, p.role.clone(), p.room.clone(), groups, p.at));
        }
    }
    let warehouses: Vec<&PlanHouse> = plan
        .houses
        .iter()
        .filter(|h| h.use_ == Use::Warehouse)
        .collect();
    let mut folk = Vec::new();
    for (i, h) in homes.iter().enumerate() {
        let home = room_of(t, h);
        let hh = mix((plan.seed, &h.id, "household"));
        let mut roles: Vec<(String, String, Vec<String>, DVec3)> = workers
            .iter()
            .filter(|w| w.0 == i)
            .map(|w| (w.1.clone(), w.2.clone(), w.3.clone(), w.4))
            .collect();
        if roles.is_empty() {
            // Nobody's workplace near: a docker at the nearest warehouse, else a labourer.
            match warehouses
                .iter()
                .min_by(|a, b| flat(door(a), door(h)).total_cmp(&flat(door(b), door(h))))
            {
                Some(w) => {
                    let room = room_of(t, w);
                    roles.push((
                        "docker".into(),
                        room.clone(),
                        vec![format!("faction.{room}")],
                        door(w),
                    ));
                }
                None => roles.push(("labourer".into(), String::new(), Vec::new(), door(h))),
            }
        }
        if roles.len() < 2 && hh % 100 < SPOUSE_IN {
            roles.push(("homemaker".into(), String::new(), Vec::new(), door(h)));
        }
        if hh / 100 % 100 < CHILD_IN {
            roles.push(("child".into(), String::new(), Vec::new(), door(h)));
        }
        if hh / 10_000 % 100 < ELDER_IN {
            roles.push(("elder".into(), String::new(), Vec::new(), door(h)));
        }
        let surname = LAST[(hh / 1_000_000 % LAST.len() as u64) as usize];
        for (k, (role, work, mut groups, work_at)) in roles.into_iter().enumerate() {
            let first = FIRST[(mix((hh, k, "name")) % FIRST.len() as u64) as usize];
            groups.push(format!("household.{home}"));
            folk.push(Person {
                id: format!("npc.{t}.{}.{k}", h.id),
                name: format!("{first} {surname}"),
                role,
                home: home.clone(),
                work,
                groups,
                at: door(h),
                work_at,
            });
        }
    }
    // A lamplighter, if the town has lamps: an elder, else one who keeps house (no workplace
    // loses a hand).
    if !lamp_places(plan).is_empty() {
        let pick = folk
            .iter()
            .position(|p| p.role == "elder")
            .or_else(|| folk.iter().position(|p| p.role == "homemaker"));
        if let Some(k) = pick {
            let p = &mut folk[k];
            p.role = "lamplighter".into();
            p.work = String::new();
            p.groups.retain(|g| !g.starts_with("faction."));
            p.work_at = p.at;
        }
    }
    // Street players, if the town has a market with room for them: one who keeps house (else a
    // labourer, an elder) plays the puppets, a second the juggling.
    let pitches = pitch_places(plan).len();
    for role in ["puppeteer", "juggler"].into_iter().take(pitches) {
        let free = |r: &str| folk.iter().position(|p| p.role == r);
        if let Some(k) = free("homemaker")
            .or_else(|| free("labourer"))
            .or_else(|| free("elder"))
        {
            folk[k].role = role.into();
        }
    }
    // Street hawkers, if the town has streets of houses to cry them in: a milkmaid and a
    // pieman, from those who keep house (else a labourer, an elder), else one more in the
    // emptiest home.
    if hawk_places(plan).len() >= 2 {
        for role in ["milkmaid", "pieman"] {
            let free = |r: &str| folk.iter().position(|p| p.role == r);
            if let Some(k) = free("homemaker")
                .or_else(|| free("labourer"))
                .or_else(|| free("elder"))
            {
                folk[k].role = role.into();
            } else if let Some(h) = homes.iter().min_by_key(|h| {
                let room = room_of(t, h);
                (folk.iter().filter(|p| p.home == room).count(), h.id.clone())
            }) {
                let home = room_of(t, h);
                let hh = mix((plan.seed, &h.id, role));
                let surname = folk
                    .iter()
                    .find(|p| p.home == home)
                    .and_then(|p| p.name.split(' ').nth(1).map(str::to_string))
                    .unwrap_or_else(|| LAST[(hh / 1000 % LAST.len() as u64) as usize].into());
                folk.push(Person {
                    id: format!("npc.{t}.{}.{role}", h.id),
                    name: format!("{} {surname}", FIRST[(hh % FIRST.len() as u64) as usize]),
                    role: role.into(),
                    home: home.clone(),
                    work: String::new(),
                    groups: vec![format!("household.{home}")],
                    at: door(h),
                    work_at: door(h),
                });
            }
        }
    }
    // Where the crowds gather, a light-fingered stranger lodges at the inn.
    if pitches > 0
        && let Some(inn) = plan.houses.iter().find(|h| h.use_ == Use::Tavern)
    {
        let hh = mix((plan.seed, &inn.id, "lodger"));
        folk.push(Person {
            id: format!("npc.{t}.{}.lodger", inn.id),
            name: format!(
                "{} {}",
                FIRST[(hh % FIRST.len() as u64) as usize],
                LAST[(hh / 1000 % LAST.len() as u64) as usize]
            ),
            role: "cutpurse".into(),
            home: room_of(t, inn),
            work: String::new(),
            groups: Vec::new(),
            at: door(inn),
            work_at: door(inn),
        });
    }
    // Where there is a church, a beggar sleeps rough in its porch and asks alms at its door
    // ([`crate::alms`]).
    if let Some(church) = plan
        .houses
        .iter()
        .find(|h| h.use_ == Use::Temple && alms_places(plan, h).is_some())
    {
        let hh = mix((plan.seed, &church.id, "beggar"));
        folk.push(Person {
            id: format!("npc.{t}.{}.beggar", church.id),
            name: format!(
                "{} {}",
                FIRST[(hh % FIRST.len() as u64) as usize],
                LAST[(hh / 1000 % LAST.len() as u64) as usize]
            ),
            role: "beggar".into(),
            home: porch_of(t, church),
            work: String::new(),
            groups: Vec::new(),
            at: door(church),
            work_at: door(church),
        });
    }
    if plan.most > 0 && folk.len() > plan.most {
        // Keep those nearest the market.
        folk.sort_by(|a, b| flat(a.at, market).total_cmp(&flat(b.at, market)));
        folk.truncate(plan.most);
    }
    folk
}

/// The church porch a beggar sleeps in (its home: a room of its own, so the church's own
/// spots are not its).
pub fn porch_of(town: &str, church: &PlanHouse) -> String {
    format!("{}.porch", room_of(town, church))
}

/// Beside a church's door: where its beggar sits to ask alms (facing out from the wall)
/// and where it lies down at night on the door's other side (along the wall), on the walks
/// with room before it for the bowl and a giver, clear of the lamps. `None` with no room.
pub fn alms_places(plan: &TownPlan, h: &PlanHouse) -> Option<((DVec3, Vec3), (DVec3, Vec3))> {
    let lamps: Vec<DVec3> = lamp_places(plan).into_iter().map(|l| l.0).collect();
    let ok = |p: DVec3| {
        (plan.walks.is_empty() || on_walk(plan, p)) && lamps.iter().all(|l| flat(*l, p) > 1.2)
    };
    let f = front(h);
    let along = Quat::from_rotation_y(h.yaw) * Vec3::X;
    let z = h.half.y + 0.8;
    [1.7, -1.7, 2.4, -2.4, 1.3, -1.3]
        .iter()
        .find_map(|&x: &f64| {
            let sit = local(h, x, 0.0, z);
            let bed = local(h, -x, 0.0, h.half.y + 0.5);
            (ok(sit) && ok(sit + f.as_dvec3() * 1.4) && ok(bed))
                .then_some(((sit, f), (bed, along * x.signum() as f32)))
        })
}

/// The yard a stall stands in: the one whose box holds it, else the market.
fn stall_room(plan: &TownPlan, at: DVec3) -> String {
    plan.yards
        .iter()
        .find(|y| {
            let r = Quat::from_rotation_y(-y.yaw).as_dquat();
            let p = r * (at - y.centre);
            p.x.abs() <= y.half.x + 0.5 && p.z.abs() <= y.half.y + 0.5
        })
        .map(|y| y.name.clone())
        .unwrap_or_else(|| MARKET_ROOM.into())
}

fn spot(world: &mut World, at: DVec3, facing: Vec3, kind: SpotKind, owner: &str, room: &str) {
    spot_doing(world, at, facing, kind, owner, room, "");
}

/// A spot whose user faces `facing` (a spot's -Z is the way its user faces), with an action.
fn spot_doing(
    world: &mut World,
    at: DVec3,
    facing: Vec3,
    kind: SpotKind,
    owner: &str,
    room: &str,
    action: &str,
) {
    let mut t = Transform::from_translation(at);
    if facing.length_squared() > 1e-6 {
        t.rotation = Quat::from_rotation_arc(Vec3::NEG_Z, facing.with_y(0.0).normalize_or(Vec3::Z));
    }
    world.spawn((
        Name::new(format!("{kind:?} spot")),
        t,
        UseSpot {
            kind,
            owner: owner.into(),
            room: room.into(),
            action: action.into(),
            ..Default::default()
        },
    ));
}

/// Is `p` on one of the plan's walks (flat)?
pub fn on_walk(plan: &TownPlan, p: DVec3) -> bool {
    plan.walks.iter().any(|w| {
        let r = Quat::from_rotation_y(-w.yaw).as_dquat();
        let l = r * (p - w.top);
        l.x.abs() <= w.half.x && l.z.abs() <= w.half.y
    })
}

/// Where a warehouse's barge comes alongside: the nearest edge of the walks with open water
/// beyond, out from its door ahead or to either side (within [`LANDING_REACH_M`]): where the
/// docker stands on the deck, and the way out over the water.
pub fn landing(plan: &TownPlan, h: &PlanHouse) -> Option<(DVec3, Vec3)> {
    let f = front(h);
    let right = Vec3::Y.cross(f);
    let from = door(h);
    let mut best: Option<(f64, DVec3, Vec3)> = None;
    for d in [f, right, -right] {
        let dd = d.as_dvec3();
        let along = dd.cross(DVec3::Y);
        let mut t = 0.0;
        let mut edge = None;
        while t < LANDING_REACH_M {
            let next = from + dd * (t + 0.25);
            if !on_walk(plan, next) {
                edge = Some(from + dd * t);
                break;
            }
            t += 0.25;
        }
        let Some(edge) = edge else {
            continue;
        };
        // Clear water where the barge lies.
        let clear = [0.5, 1.2, 2.3, 3.6].iter().all(|o| {
            let c = edge + dd * *o;
            [-3.9, -2.6, -1.3, 0.0, 1.3, 2.6, 3.9]
                .iter()
                .all(|a| !on_walk(plan, c + along * *a))
        });
        if clear && best.is_none_or(|b| t < b.0) {
            best = Some((t, edge - dd * 0.9, d));
        }
    }
    best.map(|b| (DVec3::new(b.1.x, from.y, b.1.z), b.2))
}

/// Where the town's lamps stand: at each end of each bridge (beside it, on the deck), at the
/// corners of each yard, and by the inn's door. Each with the way a lamplighter stands out from
/// it.
pub fn lamp_places(plan: &TownPlan) -> Vec<(DVec3, Vec3)> {
    let mut out: Vec<(DVec3, Vec3)> = Vec::new();
    let bridge = |w: &Walk| w.half.x.min(w.half.y) < BRIDGE_HALF_M;
    for w in plan.walks.iter().filter(|w| bridge(w)) {
        let r = Quat::from_rotation_y(w.yaw);
        let (along, len, side, wide) = if w.half.x >= w.half.y {
            (r * Vec3::X, w.half.x, r * Vec3::Z, w.half.y)
        } else {
            (r * Vec3::Z, w.half.y, r * Vec3::X, w.half.x)
        };
        let (a, s) = (along.as_dvec3(), side.as_dvec3());
        let inside = |p: DVec3| {
            let l = r.inverse().as_dquat() * (p - w.top);
            l.x.abs() <= w.half.x && l.z.abs() <= w.half.y
        };
        for end in [-1.0, 1.0] {
            let tip = w.top + a * (end * len);
            let spot = [0.4, 0.9, 1.6]
                .iter()
                .flat_map(|o| [1.0, -1.0].map(|sd| tip + a * (end * *o) + s * (sd * (wide + 0.45))))
                .find(|p| on_walk(plan, *p) && !inside(*p) && on_walk(plan, *p + a * end * 0.7));
            if let Some(p) = spot {
                out.push((p, (a * end).as_vec3()));
            }
        }
    }
    for y in &plan.yards {
        let r = Quat::from_rotation_y(y.yaw).as_dquat();
        for (sx, sz) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            let l = DVec3::new(sx * (y.half.x - 0.7), 0.0, sz * (y.half.y - 0.7));
            let p = y.centre + r * l;
            if plan.walks.is_empty() || on_walk(plan, p) {
                out.push((p, (-(r * l).with_y(0.0)).normalize_or(DVec3::Z).as_vec3()));
            }
        }
    }
    for h in plan.houses.iter().filter(|h| h.use_ == Use::Tavern) {
        out.push((local(h, 1.7, 0.0, h.half.y + 0.4), front(h)));
    }
    // Not two on top of each other.
    let mut kept: Vec<(DVec3, Vec3)> = Vec::new();
    for p in out {
        if kept.iter().all(|k| flat(k.0, p.0) > 2.5) {
            kept.push(p);
        }
    }
    kept
}

/// Where the street hawkers stop to cry their wares ([`crate::hawker`]): out in the street
/// before the houses, one for each few doors (none nearer another than [`HAWK_APART_M`]), clear
/// of the lamps. Each facing the doors.
pub fn hawk_places(plan: &TownPlan) -> Vec<(DVec3, Vec3)> {
    let lamps: Vec<DVec3> = lamp_places(plan).into_iter().map(|l| l.0).collect();
    let mut kept: Vec<(DVec3, Vec3)> = Vec::new();
    for h in plan.houses.iter().filter(|h| h.use_ == Use::Home) {
        let spot = [(0.0, 2.4), (1.4, 2.4), (-1.4, 2.4), (0.0, 1.7), (0.0, 3.2)]
            .iter()
            .map(|&(x, z)| local(h, x, 0.0, h.half.y + z))
            .find(|p| {
                (plan.walks.is_empty() || on_walk(plan, *p))
                    && lamps.iter().all(|l| flat(*l, *p) > 1.5)
            });
        if let Some(p) = spot
            && kept.iter().all(|k| flat(k.0, p) > HAWK_APART_M)
        {
            kept.push((p, -front(h)));
        }
    }
    kept
}

/// The hawkers' stops are at least this far apart (m).
pub const HAWK_APART_M: f64 = 11.0;

/// Where the market's street players pitch: up to two open places in the market square (else
/// round the stalls) with room before them for a crowd, clear of the stalls and the lamps, the
/// second well away from the first. Each with the way the player faces its crowd.
pub fn pitch_places(plan: &TownPlan) -> Vec<(DVec3, Vec3)> {
    if plan.stalls.is_empty() {
        return Vec::new();
    }
    let n = plan.stalls.len() as f64;
    let (centre, half, yaw) = match plan.yards.iter().find(|y| y.name == MARKET_ROOM) {
        Some(y) => (y.centre, y.half, y.yaw),
        None => {
            let mid = plan.stalls.iter().map(|s| s.at).sum::<DVec3>() / n;
            let reach = plan
                .stalls
                .iter()
                .map(|s| DVec2::new((s.at.x - mid.x).abs(), (s.at.z - mid.z).abs()))
                .fold(DVec2::ZERO, DVec2::max);
            (mid, reach + DVec2::splat(6.0), 0.0)
        }
    };
    let r = Quat::from_rotation_y(yaw).as_dquat();
    let walk = |p: DVec3| plan.walks.is_empty() || on_walk(plan, p);
    // The stalls: their keepers and their counters.
    let stalls: Vec<DVec3> = plan
        .stalls
        .iter()
        .flat_map(|s| [s.at, s.at - s.facing.as_dvec3() * 0.9])
        .collect();
    let lamps: Vec<DVec3> = lamp_places(plan).into_iter().map(|l| l.0).collect();
    let near = |pts: &[DVec3], p: DVec3| {
        pts.iter()
            .map(|q| flat(*q, p))
            .fold(f64::INFINITY, f64::min)
    };
    // Where a crowd stands before a pitch at `p` facing `f`.
    let crowd = |p: DVec3, f: DVec3| -> Vec<DVec3> {
        let turn = |a: f64, d: f64, from: DVec3| {
            let (s, c) = a.sin_cos();
            from + DVec3::new(f.x * c - f.z * s, 0.0, f.x * s + f.z * c) * d
        };
        let mut v = Vec::new();
        for d in [2.2, 3.1] {
            for a in [0.0, -0.4, 0.4, -0.8, 0.8] {
                v.push(turn(a, d, p + f * 0.5));
            }
        }
        for a in [-1.0, 1.0] {
            v.push(turn(a, 2.4, p));
        }
        v
    };
    // (score, at, facing)
    let mut found: Vec<(f64, DVec3, DVec3)> = Vec::new();
    let step = 0.5;
    let (nx, nz) = (
        ((half.x - 1.0).max(0.0) / step) as i32,
        ((half.y - 1.0).max(0.0) / step) as i32,
    );
    for i in -nx..=nx {
        for j in -nz..=nz {
            let p = centre + r * DVec3::new(i as f64 * step, 0.0, j as f64 * step);
            if !walk(p) || near(&stalls, p) < 2.0 || near(&lamps, p) < 1.2 {
                continue;
            }
            for k in 0..8 {
                let a = k as f64 * std::f64::consts::FRAC_PI_4;
                let f = DVec3::new(a.sin(), 0.0, a.cos());
                if !walk(p - f * 0.7) {
                    continue;
                }
                let ring = crowd(p, f);
                if !ring.iter().all(|q| walk(*q)) {
                    continue;
                }
                let clear = ring
                    .iter()
                    .map(|q| near(&stalls, *q).min(near(&lamps, *q) + 0.4))
                    .fold(f64::INFINITY, f64::min);
                if clear < 1.2 {
                    continue;
                }
                let to_centre = (centre - p).with_y(0.0).normalize_or(f);
                let score =
                    clear.min(3.0) + 0.5 * near(&stalls, p).min(3.0) + 0.6 * f.dot(to_centre)
                        - 0.04 * flat(p, centre);
                found.push((score, p, f));
            }
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out: Vec<(DVec3, Vec3)> = Vec::new();
    for (_, p, f) in found {
        if out.len() >= 2 {
            break;
        }
        if out.iter().all(|o| flat(o.0, p) >= 8.0) {
            out.push((p, f.as_vec3()));
        }
    }
    out
}

/// Where the town's stocks stand on the market, and the way the one in them faces: in the
/// open, clear of the stalls and the street players' pitches, with room before it for the
/// crowd that comes to jeer ([`crate::stocks`]). `None` with no market.
pub fn stocks_place(plan: &TownPlan) -> Option<(DVec3, Vec3)> {
    if plan.stalls.is_empty() {
        return None;
    }
    let n = plan.stalls.len() as f64;
    let (centre, half, yaw) = match plan.yards.iter().find(|y| y.name == MARKET_ROOM) {
        Some(y) => (y.centre, y.half, y.yaw),
        None => {
            let mid = plan.stalls.iter().map(|s| s.at).sum::<DVec3>() / n;
            let reach = plan
                .stalls
                .iter()
                .map(|s| DVec2::new((s.at.x - mid.x).abs(), (s.at.z - mid.z).abs()))
                .fold(DVec2::ZERO, DVec2::max);
            (mid, reach + DVec2::splat(6.0), 0.0)
        }
    };
    let r = Quat::from_rotation_y(yaw).as_dquat();
    let walk = |p: DVec3| plan.walks.is_empty() || on_walk(plan, p);
    // The stalls whole: the keeper, the counter and its ends, the awning's corners.
    let mut keep: Vec<DVec3> = plan
        .stalls
        .iter()
        .flat_map(|s| {
            let f = s.facing.as_dvec3().with_y(0.0).normalize_or(DVec3::Z);
            let side = DVec3::new(-f.z, 0.0, f.x);
            let c = s.at - f * 0.9;
            [
                s.at,
                c,
                c + side * 1.2,
                c - side * 1.2,
                c + side * 1.3 + f * 0.9,
                c - side * 1.3 + f * 0.9,
                c + side * 1.3 - f * 0.9,
                c - side * 1.3 - f * 0.9,
            ]
        })
        .collect();
    keep.extend(lamp_places(plan).into_iter().map(|l| l.0));
    let pitches: Vec<DVec3> = pitch_places(plan).into_iter().map(|p| p.0).collect();
    let near = |pts: &[DVec3], p: DVec3| {
        pts.iter()
            .map(|q| flat(*q, p))
            .fold(f64::INFINITY, f64::min)
    };
    // Well clear of the players and with a wide ring if there is room; else nearer them,
    // with a narrower ring (a small market on a raft).
    let mut best: Option<(f64, DVec3, DVec3)> = None;
    let wide: &[f64] = &[0.0, -0.55, 0.55, -1.05, 1.05];
    let narrow: &[f64] = &[0.0, -0.55, 0.55];
    for (apart, bearings, clear_m) in [(9.0, wide, 1.2), (6.0, wide, 1.0), (5.0, narrow, 1.0)] {
        if best.is_some() {
            break;
        }
        let step = 0.5;
        let (nx, nz) = (
            ((half.x - 1.0).max(0.0) / step) as i32,
            ((half.y - 1.0).max(0.0) / step) as i32,
        );
        for i in -nx..=nx {
            for j in -nz..=nz {
                let p = centre + r * DVec3::new(i as f64 * step, 0.0, j as f64 * step);
                if !walk(p) || near(&keep, p) < 2.0 || near(&pitches, p) < apart {
                    continue;
                }
                for k in 0..8 {
                    let a = k as f64 * std::f64::consts::FRAC_PI_4;
                    let f = DVec3::new(a.sin(), 0.0, a.cos());
                    if !walk(p - f * 0.8) {
                        continue;
                    }
                    // The jeering crowd's half ring.
                    let turn = |b: f64, d: f64| {
                        let (sn, c) = b.sin_cos();
                        p + DVec3::new(f.x * c - f.z * sn, 0.0, f.x * sn + f.z * c) * d
                    };
                    let ring: Vec<DVec3> = bearings
                        .iter()
                        .flat_map(|b| [turn(*b, 3.4), turn(*b, 4.6)])
                        .collect();
                    if !ring.iter().all(|q| walk(*q)) {
                        continue;
                    }
                    let clear = ring
                        .iter()
                        .map(|q| near(&keep, *q))
                        .fold(f64::INFINITY, f64::min);
                    if clear < clear_m {
                        continue;
                    }
                    let to_centre = (centre - p).with_y(0.0).normalize_or(f);
                    let score =
                        clear.min(3.0) + 0.8 * f.dot(to_centre) + 0.1 * near(&pitches, p).min(15.0);
                    if best.is_none_or(|b| score > b.0) {
                        best = Some((score, p, f));
                    }
                }
            }
        }
    }
    best.map(|(_, p, f)| (p, f.as_vec3()))
}

/// The stocks' timber frame at `at`, the one in them facing `facing`: a bench to sit on, two
/// posts and the hinged boards their head and hands go through.
fn spawn_stocks(world: &mut World, at: DVec3, facing: Vec3) {
    let f = facing.with_y(0.0).normalize_or(Vec3::Z);
    let root = world
        .spawn((
            Name::new("stocks"),
            Transform {
                translation: at,
                rotation: Quat::from_rotation_arc(Vec3::Z, f),
                ..Default::default()
            },
        ))
        .id();
    let oak = StandardMaterial::hex(0x4e3522).with_roughness(0.85);
    let worn = StandardMaterial::hex(0x6b4c31).with_roughness(0.75);
    let iron = StandardMaterial::hex(0x2b2b2e)
        .with_roughness(0.45)
        .with_metallic(0.8);
    let mut part = |at: Vec3, size: [f32; 3], m: StandardMaterial| {
        world.spawn((
            Transform::from_translation(at.as_dvec3()),
            MeshRenderer::new(Shape::Cuboid { size }, m),
            ChildOf(root),
        ));
    };
    // The bench behind, on its legs.
    part(Vec3::new(0.0, 0.46, -0.28), [1.1, 0.07, 0.32], worn);
    for x in [-0.45f32, 0.45] {
        part(Vec3::new(x, 0.21, -0.28), [0.08, 0.42, 0.26], oak);
    }
    // Two posts in a sill, the boards between them, a hasp.
    part(Vec3::new(0.0, 0.05, 0.22), [1.7, 0.1, 0.22], oak);
    for x in [-0.72f32, 0.72] {
        part(Vec3::new(x, 0.68, 0.22), [0.13, 1.3, 0.13], oak);
        part(Vec3::new(x, 1.36, 0.22), [0.17, 0.06, 0.17], oak);
    }
    part(Vec3::new(0.0, 0.9, 0.22), [1.32, 0.17, 0.09], worn);
    part(Vec3::new(0.0, 1.08, 0.22), [1.32, 0.17, 0.09], worn);
    part(Vec3::new(0.58, 0.99, 0.275), [0.05, 0.22, 0.02], iron);
}

/// People `plan`'s town: floors, rooms, places and people (see the module docs). Call once,
/// after the town is laid out; the people take their places on the next step.
pub fn people_town(world: &mut World, plan: &TownPlan) -> Peopled {
    let t = &plan.town;
    let mut out = Peopled::default();
    // Floors.
    for w in &plan.walks {
        let half = Vec3::new(w.half.x as f32, w.thick * 0.5, w.half.y as f32);
        world.spawn((
            Name::new(format!("{t} floor")),
            Transform {
                translation: w.top - DVec3::Y * (w.thick as f64 * 0.5),
                rotation: Quat::from_rotation_y(w.yaw),
                ..Default::default()
            },
            Collider::cuboid(half),
        ));
        out.floors += 1;
    }
    let folk = plan_people(plan);
    let occupants = |room: &str| folk.iter().filter(|p| p.home == room).collect::<Vec<_>>();
    // Houses.
    for h in &plan.houses {
        let room = room_of(t, h);
        let hx = (h.half.x - ROOM_INSET_M).max(0.6);
        let hz = (h.half.y - ROOM_INSET_M).max(0.6);
        world.spawn((
            Name::new(format!("{room} (room)")),
            Transform {
                translation: local(h, 0.0, ROOM_H * 0.5, 0.0),
                rotation: Quat::from_rotation_y(h.yaw),
                ..Default::default()
            },
            Room {
                indoor: true,
                ..Room::new(
                    room.clone(),
                    Vec3::new(hx as f32, ROOM_H as f32 * 0.5, hz as f32),
                )
            },
        ));
        out.rooms += 1;
        let f = front(h);
        let back = -f;
        let household = format!("household.{room}");
        // Goods left at the door of a shop, a workshop, the inn.
        let takes = match h.use_ {
            Use::Shop => Some("crate"),
            Use::Workshop => Some("sack"),
            Use::Tavern => Some("barrel"),
            _ => None,
        };
        if let Some(goods) = takes {
            let x = -(h.half.x - 0.8).clamp(0.0, 1.5);
            let at = local(h, x, 0.0, h.half.y + 0.45);
            spot_doing(
                world,
                at,
                f,
                SpotKind::Other("doorstep".into()),
                &room,
                &room,
                goods,
            );
            out.spots += 1;
        }
        let mut put = |x: f64, z: f64, facing: Vec3, kind: SpotKind, owner: &str| {
            let at = local(h, x.clamp(-hx, hx), 0.0, z.clamp(-hz, hz));
            spot(world, at, facing, kind, owner, &room);
            out.spots += 1;
        };
        match h.use_ {
            Use::Home => {
                let people = occupants(&room);
                let n = people.len().max(1);
                for (k, p) in people.iter().enumerate() {
                    let x = -hx * 0.8 + 1.6 * hx * (k as f64 + 0.5) / n as f64;
                    put(x, -hz * 0.7, f, SpotKind::Bed, &p.id);
                }
                put(-hx * 0.6, 0.0, f, SpotKind::Hearth, &household);
                put(hx * 0.5, hz * 0.3, back, SpotKind::Chair, &household);
                put(hx * 0.5, -hz * 0.2, f, SpotKind::Workbench, &household);
            }
            Use::Shop => {
                let keeper = folk.iter().find(|p| p.work == room).map(|p| p.id.clone());
                put(
                    0.0,
                    hz - 0.8,
                    f,
                    SpotKind::Counter,
                    keeper.as_deref().unwrap_or(""),
                );
                put(
                    -hx * 0.5,
                    -hz * 0.5,
                    f,
                    SpotKind::Bed,
                    keeper.as_deref().unwrap_or(""),
                );
            }
            Use::Workshop => {
                let crew = format!("faction.{room}");
                put(-hx * 0.5, 0.0, f, SpotKind::Workbench, &crew);
                put(hx * 0.5, 0.0, f, SpotKind::Workbench, &crew);
            }
            Use::Tavern => {
                let keeper = folk.iter().find(|p| p.work == room).map(|p| p.id.clone());
                put(
                    0.0,
                    -hz + 0.8,
                    f,
                    SpotKind::Counter,
                    keeper.as_deref().unwrap_or(""),
                );
                put(
                    -hx + 0.6,
                    -hz * 0.4,
                    f,
                    SpotKind::Hearth,
                    keeper.as_deref().unwrap_or(""),
                );
                for k in 0..6 {
                    let x = -hx * 0.6 + hx * 0.6 * (k % 3) as f64;
                    let z = if k < 3 { hz * 0.1 } else { hz * 0.6 };
                    put(x, z, if k < 3 { f } else { back }, SpotKind::Chair, "");
                }
            }
            Use::Warehouse => {
                // Out on the quay before the door: the cargo handled there.
                let crew = format!("faction.{room}");
                for x in [-1.6, 0.0, 1.6] {
                    let at = local(h, x, 0.0, h.half.y + 1.8);
                    spot(world, at, f, SpotKind::Workbench, &crew, &room);
                    out.spots += 1;
                }
                // The store's pile beside the door, and the landing its barge comes to.
                let at = local(h, (h.half.x - 1.0).max(0.0), 0.0, h.half.y + 0.95);
                spot(world, at, f, SpotKind::Other("store".into()), &crew, &room);
                out.spots += 1;
                if let Some((at, out_over)) = landing(plan, h) {
                    spot(
                        world,
                        at,
                        out_over,
                        SpotKind::Other("landing".into()),
                        &crew,
                        &room,
                    );
                    out.spots += 1;
                }
            }
            Use::Temple => {
                let priest = folk.iter().find(|p| p.work == room).map(|p| p.id.clone());
                put(
                    0.0,
                    -hz + 0.8,
                    f,
                    SpotKind::Altar,
                    priest.as_deref().unwrap_or(""),
                );
                // Its beggar's: the pitch by the door, the porch it sleeps in.
                let porch = porch_of(t, h);
                if let Some(beggar) = folk.iter().find(|p| p.home == porch)
                    && let Some(((sit, out_from), (bed, lie))) = alms_places(plan, h)
                {
                    spot(
                        world,
                        sit,
                        out_from,
                        SpotKind::Other(crate::alms::PITCH_KIND.into()),
                        &beggar.id,
                        &porch,
                    );
                    spot(world, bed, lie, SpotKind::Bed, &beggar.id, &porch);
                    out.spots += 2;
                }
            }
            Use::Hall => {
                let crew = format!("faction.{room}");
                for x in [-1.4, 1.4] {
                    let at = local(h, x, 0.0, h.half.y + 1.0);
                    spot(world, at, f, SpotKind::Post, &crew, &room);
                    out.spots += 1;
                }
            }
        }
    }
    // Yards.
    for y in &plan.yards {
        let r = Quat::from_rotation_y(y.yaw);
        world.spawn((
            Name::new(format!("{} (yard)", y.name)),
            Transform {
                translation: y.centre + DVec3::Y * 1.5,
                rotation: r,
                ..Default::default()
            },
            Room {
                indoor: false,
                ..Room::new(
                    y.name.clone(),
                    Vec3::new(y.half.x as f32, 1.5, y.half.y as f32),
                )
            },
        ));
        out.rooms += 1;
        // Leaning places along the edges, facing in.
        let edge = 2.0 * (y.half.x + y.half.y) * 2.0;
        let n = ((edge / LEAN_EVERY_M) as usize).clamp(4, LEANS_MOST);
        for k in 0..n {
            let s = (k as f64 + 0.5) / n as f64 * 4.0;
            let (side, u) = (s.floor() as usize, s.fract() * 2.0 - 1.0);
            let (p, inward) = match side {
                0 => (DVec3::new(u * y.half.x, 0.0, y.half.y - 0.5), -Vec3::Z),
                1 => (DVec3::new(y.half.x - 0.5, 0.0, u * y.half.y), -Vec3::X),
                2 => (DVec3::new(-u * y.half.x, 0.0, -y.half.y + 0.5), Vec3::Z),
                _ => (DVec3::new(-y.half.x + 0.5, 0.0, -u * y.half.y), Vec3::X),
            };
            spot(
                world,
                y.centre + r.as_dquat() * p,
                r * inward,
                SpotKind::Lean,
                "",
                &y.name,
            );
            out.spots += 1;
        }
        if y.crowd > 0 {
            world.spawn((
                Name::new(format!("{} crowd", y.name)),
                Transform::from_translation(y.centre),
                CrowdDistrict {
                    name: format!("{t}.{}", y.name),
                    half: y.half * 0.9,
                    count: y.crowd,
                    seed: mix((plan.seed, &y.name, "crowd")),
                    ..Default::default()
                },
            ));
        }
    }
    // Stalls.
    for s in &plan.stalls {
        let room = stall_room(plan, s.at);
        let keeper = folk
            .iter()
            .find(|p| p.work == room && flat(p.work_at, s.at) < 0.01)
            .map(|p| p.id.clone());
        spot(
            world,
            s.at,
            s.facing,
            SpotKind::Stall,
            keeper.as_deref().unwrap_or(""),
            &room,
        );
        out.spots += 1;
        // Its goods stacked at its side, brought from the store.
        let side = Vec3::Y.cross(s.facing.with_y(0.0).normalize_or(Vec3::Z));
        spot_doing(
            world,
            s.at + side.as_dvec3() * 1.5,
            side,
            SpotKind::Other("doorstep".into()),
            &room,
            &room,
            if out.spots % 2 == 0 { "sack" } else { "crate" },
        );
        out.spots += 1;
    }
    // Lamps, lit and put out by the lamplighter.
    for (at, facing) in lamp_places(plan) {
        spot_doing(
            world,
            at,
            facing,
            SpotKind::Other("lamp".into()),
            "",
            "",
            "post",
        );
        out.spots += 1;
    }
    // The hawkers' stops.
    for (at, facing) in hawk_places(plan) {
        spot_doing(
            world,
            at,
            facing,
            SpotKind::Other(crate::hawker::STOP_KIND.into()),
            "",
            "",
            "",
        );
        out.spots += 1;
    }
    // Each house's way out (for its chores out of doors), where there is no door portal.
    for h in &plan.houses {
        let room = room_of(t, h);
        spot(
            world,
            local(h, 0.0, 0.0, h.half.y + crate::chores::DOOR_OUT_M),
            -front(h),
            SpotKind::Other(crate::chores::DOOR_KIND.into()),
            &room,
            "",
        );
        out.spots += 1;
    }
    // The street players' pitches.
    for (at, facing) in pitch_places(plan) {
        spot_doing(
            world,
            at,
            facing,
            SpotKind::Other("pitch".into()),
            "",
            &stall_room(plan, at),
            "",
        );
        out.spots += 1;
    }
    // The building plots.
    for p in &plan.plots {
        let owner = plan
            .houses
            .iter()
            .filter(|h| h.use_ == Use::Home)
            .filter(|h| p.owner.is_empty() || h.id == p.owner)
            .min_by(|a, b| {
                let d = |h: &PlanHouse| DVec2::new(h.floor.x - p.at.x, h.floor.z - p.at.z).length();
                d(a).total_cmp(&d(b))
            })
            .map(|h| room_of(t, h))
            .unwrap_or_default();
        spot(
            world,
            p.at,
            p.facing,
            SpotKind::Other(crate::raising::PLOT_KIND.into()),
            &owner,
            "",
        );
        out.spots += 1;
    }
    // The stocks on the market.
    if let Some((at, facing)) = stocks_place(plan) {
        spot_doing(
            world,
            at,
            facing,
            SpotKind::Other(crate::stocks::STOCKS_KIND.into()),
            "",
            &stall_room(plan, at),
            "stocks",
        );
        spawn_stocks(world, at, facing);
        out.spots += 1;
    }
    // People.
    for p in &folk {
        let mut r = Resident::living(p.id.clone(), &p.role, &p.home, &p.work);
        for g in &p.groups {
            if !r.groups.contains(g) {
                r.groups.push(g.clone());
            }
        }
        let e = world
            .spawn((
                Name::new(p.name.clone()),
                Transform::from_translation(p.at),
                Npc {
                    active: false,
                    ..Default::default()
                },
                NpcWeapon::fists(),
                Seed(mix((plan.seed, &p.id, "body")) | 1),
                StandIn::default(),
                r,
            ))
            .id();
        out.folk.push(e);
    }
    // The street's furniture: in the way, and the households' by their doors.
    let doors: Vec<(String, DVec3)> = plan
        .houses
        .iter()
        .filter(|h| h.use_ == Use::Home)
        .map(|h| (room_of(t, h), door(h)))
        .collect();
    for p in &plan.pieces {
        let piece = crate::street::Piece::new(p, crate::street::home_of(p, &doors));
        let (mid, half) = piece.solid();
        world.spawn((
            Name::new(format!("{t} street piece")),
            Transform {
                translation: mid,
                rotation: Quat::from_rotation_y(p.yaw),
                ..Default::default()
            },
            Collider::cuboid(half),
        ));
        if let Some(mut street) = world.get_resource_mut::<crate::street::Street>() {
            street.add(piece);
        } else {
            let mut street = crate::street::Street::default();
            street.add(piece);
            world.insert_resource(street);
        }
    }
    // The town's dog: the inn's (else the first household's), lying beside the door.
    let kennel = plan
        .houses
        .iter()
        .find(|h| h.use_ == Use::Tavern)
        .or_else(|| plan.houses.iter().find(|h| h.use_ == Use::Home));
    if let Some(h) = kennel
        && !folk.is_empty()
    {
        let out_dir = front(h);
        let side = Vec3::new(-out_dir.z, 0.0, out_dir.x).as_dvec3();
        let rest = door(h) + side * 1.3;
        let home = room_of(t, h);
        let owner = folk
            .iter()
            .zip(&out.folk)
            .find(|(p, _)| p.work == home)
            .or_else(|| {
                folk.iter()
                    .zip(&out.folk)
                    .find(|(p, _)| p.home == home && p.role != "cutpurse")
            })
            .map(|(_, &e)| e);
        let seed = mix((plan.seed, &h.id, "dog"));
        let mut at = Transform::from_translation(rest);
        at.look_to(out_dir, Vec3::Y);
        let dog = world
            .spawn((
                Name::new(format!("{t} dog")),
                at,
                crate::wildlife::Animal {
                    home: Some(rest),
                    range: 20.0,
                    ..crate::wildlife::Animal::new(crate::wildlife::Species::Dog)
                },
                Seed(seed | 1),
                crate::town_dog::TownDog::new(rest, out_dir, owner, seed),
            ))
            .id();
        out.dogs.push(dog);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn town() -> TownPlan {
        let house = |id: &str, use_: Use, x: f64| PlanHouse {
            id: id.into(),
            use_,
            floor: DVec3::new(x, 0.6, -5.0),
            half: DVec2::new(3.0, 3.5),
            yaw: 0.0,
            trade: String::new(),
        };
        TownPlan {
            town: "t".into(),
            seed: 7,
            houses: vec![
                house("a", Use::Home, -20.0),
                house("b", Use::Home, -12.0),
                house("c", Use::Home, 12.0),
                house("d", Use::Shop, -4.0),
                house("e", Use::Tavern, 4.0),
                house("f", Use::Warehouse, 20.0),
            ],
            yards: vec![PlanYard {
                name: MARKET_ROOM.into(),
                centre: DVec3::new(0.0, 0.6, 6.0),
                half: DVec2::new(8.0, 4.0),
                yaw: 0.0,
                crowd: 0,
            }],
            stalls: vec![PlanStall {
                at: DVec3::new(0.0, 0.6, 6.0),
                facing: Vec3::Z,
            }],
            ..Default::default()
        }
    }

    #[test]
    fn every_workplace_gets_hands_from_near_homes_and_the_same_plan_the_same_people() {
        let plan = town();
        let folk = plan_people(&plan);
        assert_eq!(folk, plan_people(&plan), "the same plan, the same people");
        let works = |room: &str| folk.iter().filter(|p| p.work == room).count();
        assert_eq!(works("t.d.shop"), 1, "the shopkeeper");
        assert_eq!(works("t.e.tavern"), 1, "the innkeeper, the tavern named so");
        assert!(works("t.f.warehouse") >= 2, "dockers at the warehouse");
        assert_eq!(works(MARKET_ROOM), 1, "the stallholder");
        for h in ["t.a.home", "t.b.home", "t.c.home"] {
            let workers = folk
                .iter()
                .filter(|p| p.home == h && !p.work.is_empty())
                .count();
            assert!((1..=WORKERS_PER_HOUSE).contains(&workers), "{h}: {workers}");
        }
        assert!(folk.iter().all(|p| p.id.starts_with("npc.t.")));
        assert!(
            folk.iter().all(|p| p.name.contains(' ')),
            "first and last names"
        );
        let capped = plan_people(&TownPlan { most: 3, ..town() });
        assert_eq!(capped.len(), 3);
    }
}
