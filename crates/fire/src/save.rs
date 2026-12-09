//! Fires in save games: buildings burning room by room, the things burning in them, the char
//! on their timbers and the beams that fell.
//!
//! A save keeps [`FireSave`] (registered with `save_resource`), filled the frame a
//! `SaveRequest` is read in, before the engine writes the file. When a save is loaded, every
//! building fire is put out and what burnt is made whole again ([`reset`]), then the fire is
//! set back as it was saved. A save made before the fire loads with the tavern standing and
//! cold; a save made during it loads with the same rooms alight, the same smoke layers and the
//! same beams down.
//!
//! Things are found again by their `PersistentId` or, without one, by what they are and where
//! they stand (a fallen beam by where it stood before it fell): buildings are not moved
//! between a save and its load. Not kept: the ground fire (grass and litter, `FireField`) and
//! the smoke in the air, which a burning room makes again within seconds.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::{
    BurnState, Combustible, GameLoaded, PersistentId, Portal, SaveRequest, WeatherState,
};

use crate::objects::{Burning, ContainedFire};
use crate::rooms::{
    BoardHeat, DustFlashes, FallingTimber, Flour, RoomFires, RoomLining, StartedFire, Timber,
    started_fire,
};

/// One room's fire, as saved.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RoomSave {
    pub name: String,
    pub layer_kg: f32,
    pub layer_j: f32,
    pub soot_kg: f32,
    pub heated_s: f32,
    /// Timber of its walls left, kg (none: not yet reckoned).
    pub lining_left_kg: Option<f32>,
    pub lining0_kg: f32,
    pub lining_burning: f32,
    pub flashed_over: bool,
    pub alight: bool,
    /// Embers smouldering in it, kg.
    pub embers_kg: f32,
}

/// Something that burns, burnt, charred or fell, as saved.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ThingSave {
    /// How it is found again ([`thing_key`]).
    pub key: String,
    pub burning: Burning,
    pub combustible: Option<Combustible>,
    pub timber: Option<Timber>,
    pub flour: Option<Flour>,
    /// Where a fallen beam lies.
    pub transform: Option<Transform>,
    /// A fire started on a floor ([`StartedFire`]): spawned again on load, at `at`.
    pub started: bool,
    pub at: DVec3,
}

/// A door or window the fire opened, as saved.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OpeningSave {
    pub key: String,
    pub opened: f32,
    /// How open it stood, and its glass, before.
    pub was_open: f32,
    pub was_glass: f32,
}

/// The fire in a save game. Filled when a save is asked for; set back after a load.
#[derive(Resource, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FireSave {
    pub rooms: Vec<RoomSave>,
    pub things: Vec<ThingSave>,
    pub openings: Vec<OpeningSave>,
}

fn at_key(p: DVec3) -> String {
    format!("{:.2},{:.2},{:.2}", p.x, p.y, p.z)
}

/// How a thing that burns is found again after a load: its `PersistentId`, or what it is and
/// where it stands (a fallen beam: where it stood).
pub fn thing_key(
    transform: &Transform,
    id: Option<&PersistentId>,
    falling: Option<&FallingTimber>,
    kind: &str,
) -> String {
    match id {
        Some(id) => format!("id:{}", id.0),
        None => {
            let at = falling.map_or(transform.translation, |f| f.start.translation);
            format!("{kind}@{}", at_key(at))
        }
    }
}

fn kind_of(
    lining: Option<&RoomLining>,
    timber: Option<&Timber>,
    flour: Option<&Flour>,
    started: bool,
) -> String {
    if let Some(l) = lining {
        format!("lining:{}", l.room)
    } else if timber.is_some() {
        "timber".into()
    } else if flour.is_some() {
        "flour".into()
    } else if started {
        "started".into()
    } else {
        "thing".into()
    }
}

/// Untouched by fire: nothing to keep, nothing to set back.
fn pristine(
    b: &Burning,
    c: Option<&Combustible>,
    timber: Option<&Timber>,
    flour: Option<&Flour>,
    ambient_c: f32,
) -> bool {
    b.intensity <= 0.0
        && b.glow <= 1e-3
        && b.char <= 1e-3
        && b.burning_secs <= 0.0
        && c.is_none_or(|c| c.state == BurnState::Intact && c.temperature_c < ambient_c + 30.0)
        && timber.is_none_or(|t| !t.fallen && t.charred_m <= 0.0)
        && flour.is_none_or(|f| !f.flashed)
}

type ThingQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut Transform,
        Option<&'static PersistentId>,
        &'static mut Burning,
        Option<&'static mut Combustible>,
        Option<&'static mut Timber>,
        Option<&'static mut Flour>,
        Option<&'static FallingTimber>,
        Option<&'static RoomLining>,
        Has<StartedFire>,
    ),
    Without<ContainedFire>,
>;

type PortalQuery<'w, 's> =
    Query<'w, 's, (Entity, &'static Transform, &'static mut Portal), Without<Burning>>;

/// The fire as it is now.
fn snapshot(
    fires: &RoomFires,
    things: &ThingQuery,
    portals: &PortalQuery,
    ambient_c: f32,
) -> FireSave {
    let rooms = fires
        .rooms
        .iter()
        .filter(|r| {
            r.layer_kg > 1e-3
                || r.alight
                || r.lining_burning > 0.0
                || r.flashed_over
                || r.embers_kg > 1e-3
                || r.used() > 0.0
        })
        .map(|r| RoomSave {
            name: r.name.clone(),
            layer_kg: r.layer_kg,
            layer_j: r.layer_j,
            soot_kg: r.soot_kg,
            heated_s: r.heated_s,
            lining_left_kg: r.lining_left_kg.is_finite().then_some(r.lining_left_kg),
            lining0_kg: r.lining0_kg,
            lining_burning: r.lining_burning,
            flashed_over: r.flashed_over,
            alight: r.alight,
            embers_kg: r.embers_kg,
        })
        .collect();
    let things = things
        .iter()
        .filter(|(_, _, _, b, c, timber, flour, ..)| {
            !pristine(
                b,
                c.as_deref(),
                timber.as_deref(),
                flour.as_deref(),
                ambient_c,
            )
        })
        .map(
            |(_, t, id, b, c, timber, flour, falling, lining, started)| {
                let kind = kind_of(lining, timber, flour, started);
                ThingSave {
                    key: thing_key(t, id, falling, &kind),
                    burning: *b,
                    combustible: c.copied(),
                    timber: timber.copied(),
                    flour: flour.copied(),
                    transform: timber.as_ref().filter(|t| t.fallen).map(|_| *t),
                    started,
                    at: t.translation,
                }
            },
        )
        .collect();
    let openings = fires
        .opened
        .iter()
        .filter_map(|(e, &opened)| {
            let (_, t, _) = portals.get(*e).ok()?;
            let (was_open, was_glass) = fires.was.get(e).copied().unwrap_or((0.0, 1.0));
            Some(OpeningSave {
                key: at_key(t.translation),
                opened,
                was_open,
                was_glass,
            })
        })
        .collect();
    FireSave {
        rooms,
        things,
        openings,
    }
}

/// Keep the fire in the save being written (`PostUpdate`, the frame a save is asked for: the
/// engine writes it in `Last`).
pub fn keep_for_save(
    mut asked: MessageReader<SaveRequest>,
    fires: Res<RoomFires>,
    things: ThingQuery,
    portals: PortalQuery,
    weather: Res<WeatherState>,
    mut save: ResMut<FireSave>,
) {
    if asked.read().count() == 0 {
        return;
    }
    *save = snapshot(&fires, &things, &portals, weather.temperature_c);
}

/// Put out every building fire and make what burnt whole: rooms clear and cold, things back
/// to their fuel, char gone, fallen beams back up, opened doors and windows as they were,
/// fires started on floors gone.
#[allow(clippy::too_many_arguments)]
fn reset(
    commands: &mut Commands,
    fires: &mut RoomFires,
    heat: &mut BoardHeat,
    flashes: &mut DustFlashes,
    things: &mut ThingQuery,
    portals: &mut PortalQuery,
    ambient_c: f32,
) {
    for r in &mut fires.rooms {
        r.layer_kg = 0.0;
        r.layer_j = 0.0;
        r.soot_kg = 0.0;
        r.heated_s = 0.0;
        r.lining_left_kg = f32::NAN;
        r.lining_burning = 0.0;
        r.embers_kg = 0.0;
        r.roofless = false;
        r.hrr_w = 0.0;
        r.ejected_w = 0.0;
        r.flashed_over = false;
        r.alight = false;
        r.fuel_in.clear();
    }
    fires.flames.clear();
    for f in &mut fires.flows {
        *f = Default::default();
    }
    for (e, (open, glass)) in fires.was.drain() {
        if let Ok((_, _, mut p)) = portals.get_mut(e) {
            p.open = open;
            p.glass = glass;
        }
    }
    fires.opened.clear();
    heat.0.clear();
    flashes.0.clear();
    for (e, mut t, _, mut b, c, timber, flour, falling, _, started) in things.iter_mut() {
        if started {
            commands.entity(e).despawn();
            continue;
        }
        if let Some(f) = falling {
            *t = f.start;
            commands.entity(e).remove::<FallingTimber>();
        }
        if let Some(mut timber) = timber {
            timber.charred_m = 0.0;
            timber.fallen = false;
        }
        if let Some(mut flour) = flour {
            flour.flashed = false;
        }
        if let Some(mut c) = c {
            if b.fuel0_kg > 0.0 {
                c.fuel_kg = b.fuel0_kg;
            }
            c.state = BurnState::Intact;
            c.temperature_c = ambient_c;
        }
        *b = Burning {
            fuel0_kg: b.fuel0_kg,
            ..Default::default()
        };
    }
}

/// Set the saved fire back.
fn apply(
    commands: &mut Commands,
    save: &FireSave,
    fires: &mut RoomFires,
    things: &mut ThingQuery,
    portals: &mut PortalQuery,
) {
    for s in &save.rooms {
        let Some(r) = fires.rooms.iter_mut().find(|r| r.name == s.name) else {
            continue;
        };
        r.layer_kg = s.layer_kg;
        r.layer_j = s.layer_j;
        r.soot_kg = s.soot_kg;
        r.heated_s = s.heated_s;
        r.lining_left_kg = s.lining_left_kg.unwrap_or(f32::NAN);
        r.lining0_kg = s.lining0_kg;
        r.lining_burning = s.lining_burning;
        r.flashed_over = s.flashed_over;
        r.alight = s.alight;
        r.embers_kg = s.embers_kg;
    }
    let by_key: HashMap<&str, &ThingSave> =
        save.things.iter().map(|t| (t.key.as_str(), t)).collect();
    for (_, mut t, id, mut b, c, timber, flour, falling, lining, started) in things.iter_mut() {
        let kind = kind_of(lining, timber.as_deref(), flour.as_deref(), started);
        let key = thing_key(&t, id, falling, &kind);
        let Some(s) = by_key.get(key.as_str()) else {
            continue;
        };
        *b = s.burning;
        if let (Some(mut c), Some(sc)) = (c, s.combustible) {
            *c = sc;
        }
        if let (Some(mut timber), Some(st)) = (timber, s.timber) {
            *timber = st;
        }
        if let (Some(mut flour), Some(sf)) = (flour, s.flour) {
            *flour = sf;
        }
        if let Some(st) = s.transform {
            *t = st;
        }
    }
    for s in save.things.iter().filter(|t| t.started) {
        let mut e = commands.spawn(started_fire(s.at));
        e.insert(s.burning);
        if let Some(c) = s.combustible {
            e.insert(c);
        }
    }
    let by_key: HashMap<&str, &OpeningSave> =
        save.openings.iter().map(|o| (o.key.as_str(), o)).collect();
    for (e, t, mut p) in portals.iter_mut() {
        if let Some(o) = by_key.get(at_key(t.translation).as_str()) {
            fires.opened.insert(e, o.opened);
            fires.was.insert(e, (o.was_open, o.was_glass));
            p.open = 1.0;
            p.glass = 0.0;
        }
    }
}

/// After a load: put the building fires out and set the saved one back.
#[allow(clippy::too_many_arguments)]
pub fn restore_after_load(
    mut commands: Commands,
    mut loaded: MessageReader<GameLoaded>,
    save: Res<FireSave>,
    mut fires: ResMut<RoomFires>,
    mut heat: ResMut<BoardHeat>,
    mut flashes: ResMut<DustFlashes>,
    mut things: ThingQuery,
    mut portals: PortalQuery,
    weather: Res<WeatherState>,
) {
    if !loaded.read().any(|l| l.result.is_ok()) {
        return;
    }
    reset(
        &mut commands,
        &mut fires,
        &mut heat,
        &mut flashes,
        &mut things,
        &mut portals,
        weather.temperature_c,
    );
    apply(&mut commands, &save, &mut fires, &mut things, &mut portals);
}

type ResetParams = (
    Commands<'static, 'static>,
    ResMut<'static, RoomFires>,
    ResMut<'static, BoardHeat>,
    ResMut<'static, DustFlashes>,
    ThingQuery<'static, 'static>,
    PortalQuery<'static, 'static>,
);

/// `fire.reset`: put every building fire out and make what burnt whole (and clear the
/// ground fire).
pub fn reset_all(world: &mut World) {
    let ambient_c = world.resource::<WeatherState>().temperature_c;
    let mut state: engine_core::ecs::system::SystemState<ResetParams> =
        engine_core::ecs::system::SystemState::new(world);
    {
        let (mut commands, mut fires, mut heat, mut flashes, mut things, mut portals) =
            state.get_mut(world).expect("fire reset state");
        reset(
            &mut commands,
            &mut fires,
            &mut heat,
            &mut flashes,
            &mut things,
            &mut portals,
            ambient_c,
        );
    }
    state.apply(world);
}
