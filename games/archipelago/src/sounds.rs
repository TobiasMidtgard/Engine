//! What the town sounds like: every building is told to the audio module as an
//! `engine_world::Building` standing where it is, and the strategy camera hears from partway down
//! its view (`engine_audio::OverheadListener`). The audio module picks the trade from the name.

use std::collections::{HashMap, HashSet};

use engine::prelude::*;
use engine::world::{Building as Place, BuildingUse};
use engine_audio::{
    AudioListener, AudioSettings, Happen, Happening, Inspect, MusicOverride, OverheadListener,
    Responder, Smouldering, Tone, Traffic, Trouble, TroubleKind, UiSound,
};
use engine_ui::input::UiEvent;
use engine_ui::style::Fill;
use engine_ui::theme::Theme;
use engine_ui::toast::Toast;

use crate::camera::StrategyCam;
use crate::defs::{CELL_M, Category, Kind};
use crate::fleet::{Doing, Vessel};
use crate::globe::Frame;
use crate::grid::{self, Grid};
use crate::incidents::{Crew, Incident, Ruin, Trouble as Trouble_};
use crate::logistics::Cart;
use crate::shipyard::Yard;
use crate::sim::{Acting, Building, Economy};
use crate::vessels::Craft;

/// The sound entity standing for each building.
#[derive(Resource, Default)]
pub struct Sounding(HashMap<Entity, Entity>);

/// What a building is for, as the audio module reads it.
fn use_of(kind: Kind) -> BuildingUse {
    let def = kind.def();
    match kind {
        Kind::House => BuildingUse::Home,
        Kind::Market => BuildingUse::Shop,
        Kind::Chapel => BuildingUse::Shrine,
        Kind::Tavern | Kind::Theatre => BuildingUse::Tavern,
        // Quiet trades: no hammer for them.
        Kind::Chandler | Kind::TrapperLodge => BuildingUse::Other(def.name.to_ascii_lowercase()),
        _ if def.category == Category::Farms => BuildingUse::Farm,
        _ if def.works() => BuildingUse::Workshop,
        _ => BuildingUse::Other(def.name.to_ascii_lowercase()),
    }
}

/// The strategy camera hears from partway down its view, near what it looks at.
pub fn ears(
    mut commands: Commands,
    frame: Res<Frame>,
    mut cams: Query<(Entity, &StrategyCam, Option<&mut OverheadListener>)>,
) {
    for (e, cam, ears) in &mut cams {
        let focus = frame.at(cam.focus);
        match ears {
            Some(mut o) => o.focus = focus,
            None => {
                commands.entity(e).insert((
                    AudioListener { priority: 10 },
                    OverheadListener {
                        focus,
                        ..Default::default()
                    },
                ));
            }
        }
    }
}

/// One sound entity per building (roads have none), kept where the building stands.
pub fn places(
    mut commands: Commands,
    frame: Res<Frame>,
    mut sounding: ResMut<Sounding>,
    buildings: Query<(Entity, &Building)>,
    added: Query<(), Added<Building>>,
    mut spots: Query<&mut Transform, With<Place>>,
) {
    let stand = |b: &Building| {
        let mid = grid::footprint_center(b.kind, b.origin, b.rot);
        frame.stand(DVec3::new(mid.x, b.base_y + 4.0, mid.y), 0.0)
    };
    // Gone buildings.
    sounding.0.retain(|b, s| {
        let alive = buildings.contains(*b);
        if !alive {
            commands.entity(*s).despawn();
        }
        alive
    });
    let moved = frame.is_changed();
    for (e, b) in &buildings {
        if matches!(b.kind, Kind::Road | Kind::PavedRoad) {
            continue;
        }
        match sounding.0.get(&e) {
            Some(&s) => {
                if (moved || added.contains(e))
                    && let Ok(mut t) = spots.get_mut(s)
                {
                    *t = stand(b);
                }
            }
            None => {
                let def = b.kind.def();
                let s = commands
                    .spawn((
                        Name::new("Building sound"),
                        Place {
                            place: format!("brightsund.{}", b.id),
                            name: def.name.to_string(),
                            use_: use_of(b.kind),
                            household: String::new(),
                        },
                        stand(b),
                    ))
                    .id();
                sounding.0.insert(e, s);
            }
        }
    }
}

/// How each craft is heard.
fn traffic_of(craft: Craft) -> Traffic {
    let sail = |length_m| Traffic::Sail { length_m };
    let steam = |length_m, paddles| Traffic::Steam { length_m, paddles };
    match craft {
        Craft::Schooner => sail(30.0),
        Craft::Smack => sail(11.0),
        Craft::Barque => sail(44.0),
        Craft::Clipper => sail(62.0),
        Craft::Cutter => sail(20.0),
        Craft::Brig => sail(34.0),
        Craft::Frigate => sail(52.0),
        Craft::Steamer => steam(56.0, false),
        Craft::Gunboat => steam(30.0, false),
        Craft::Liner => steam(80.0, false),
        Craft::Dreadnought => steam(150.0, false),
        Craft::PaddleSteamer => steam(42.0, true),
        Craft::Leviathan => steam(180.0, true),
        Craft::Biplane => Traffic::Prop {
            engines: 1,
            span_m: 9.0,
        },
        Craft::Seaplane => Traffic::Prop {
            engines: 1,
            span_m: 13.0,
        },
        Craft::FlyingBoat => Traffic::Prop {
            engines: 4,
            span_m: 32.0,
        },
        Craft::Airship => Traffic::Airship { length_m: 96.0 },
        Craft::SkyCarrier => Traffic::Airship { length_m: 220.0 },
    }
}

/// Carts, ships and aircraft are heard as they go.
pub fn traffic(
    mut commands: Commands,
    carts: Query<Entity, Added<Cart>>,
    vessels: Query<(Entity, &Vessel), Added<Vessel>>,
) {
    for e in &carts {
        commands.entity(e).insert(Traffic::Cart);
    }
    for (e, v) in &vessels {
        commands.entity(e).insert(traffic_of(v.craft));
    }
}

/// More changes than this in one frame are a load or a stamp, not something done: silent.
const BULK: usize = 8;

/// What was seen last frame, to tell what happened since.
#[derive(Default)]
pub struct Seen {
    ready: bool,
    buildings: HashMap<Entity, (DVec3, f32)>,
    roads: HashSet<IVec2>,
    paved: HashSet<IVec2>,
    vessels: HashMap<Entity, bool>,
    /// Each yard's launches so far and the craft on its slip.
    yards: HashMap<Entity, (u32, Option<Craft>)>,
    /// Each yard's order list length.
    queues: HashMap<Entity, usize>,
}

fn is_steam(craft: Craft) -> bool {
    matches!(
        craft,
        Craft::Steamer
            | Craft::Gunboat
            | Craft::Liner
            | Craft::Dreadnought
            | Craft::PaddleSteamer
            | Craft::Leviathan
    )
}

/// Building, paving, pulling down, ships mooring, casting off and launched are told to the
/// audio module as they happen (what was there at the start, or comes in a load, is not).
#[allow(clippy::too_many_arguments)]
pub fn moments(
    frame: Res<Frame>,
    grid: Res<Grid>,
    econ: Res<Economy>,
    acting: Option<Res<Acting>>,
    mut paid: MessageWriter<UiSound>,
    buildings: Query<(Entity, &Building)>,
    yards: Query<(Entity, &Building, &Yard)>,
    vessels: Query<(Entity, &Vessel, &GlobalTransform)>,
    mut out: MessageWriter<Happening>,
    mut seen: Local<Seen>,
) {
    let ready = seen.ready;
    let me = acting.map_or(crate::sim::PLAYER, |a| a.0);
    let mine = |isle: Option<usize>| isle.is_some_and(|i| econ.owner(i) == Some(me));
    // Coins the player paid for what went up this frame.
    let mut spent = 0.0;
    let mut said = Vec::new();
    let mut say = |at, what| said.push(Happening { at, what });
    let point = |c: DVec2, y: f64| frame.at(DVec3::new(c.x, y, c.y));
    // Buildings put up and pulled down.
    let mut new = Vec::new();
    for (e, b) in &buildings {
        if seen.buildings.contains_key(&e) || matches!(b.kind, Kind::Road | Kind::PavedRoad) {
            continue;
        }
        let at = point(
            grid::footprint_center(b.kind, b.origin, b.rot),
            b.base_y + 2.0,
        );
        let (w, d) = b.kind.footprint(b.rot);
        let size = (w.max(d) as f64 * CELL_M) as f32;
        seen.buildings.insert(e, (at, size));
        new.push((
            at,
            size,
            mine(Some(b.island)).then(|| b.kind.def().coins as f32),
        ));
    }
    let mut gone = Vec::new();
    seen.buildings.retain(|e, (at, size)| {
        let alive = buildings.contains(*e);
        if !alive {
            gone.push((*at, *size));
        }
        alive
    });
    if ready && new.len() <= BULK {
        for (at, size_m, cost) in new {
            say(at, Happen::Built { size_m });
            spent += cost.unwrap_or(0.0);
        }
    }
    if ready && gone.len() <= BULK {
        for (at, size_m) in gone {
            say(at, Happen::Demolished { size_m });
        }
    }
    // Roads laid or paved: one sound in the middle of what was laid this frame.
    if grid.is_changed() || !ready {
        let laid: Vec<IVec2> = grid
            .roads
            .difference(&seen.roads)
            .chain(grid.paved.difference(&seen.paved))
            .copied()
            .collect();
        if ready && (1..=40).contains(&laid.len()) {
            let mid = laid
                .iter()
                .map(|c| grid::cell_center(*c))
                .fold(DVec2::ZERO, |a, c| a + c)
                / laid.len() as f64;
            let y = crate::island::height(mid.x, mid.y).max(0.0) + 0.5;
            say(point(mid, y), Happen::Paved);
            for c in &laid {
                let p = grid::cell_center(*c);
                if mine(crate::island::island_at(p.x, p.y)) {
                    let k = if grid.paved.contains(c) {
                        Kind::PavedRoad
                    } else {
                        Kind::Road
                    };
                    spent += k.def().coins as f32;
                }
            }
        }
        seen.roads.clone_from(&grid.roads);
        seen.paved.clone_from(&grid.paved);
    }
    // Ships launched from a yard (not aircraft from a mast).
    for (e, b, y) in &yards {
        let before = seen.yards.insert(e, (y.launched, y.queue.first().copied()));
        // An order taken at one of the player's yards is paid for.
        if ready
            && mine(Some(b.island))
            && let Some(&n) = seen.queues.get(&e)
            && y.queue.len() > n
            && let Some(p) = y.queue.last().and_then(|c| crate::shipyard::plan(*c))
        {
            spent += p.coins as f32;
        }
        seen.queues.insert(e, y.queue.len());
        if let Some((n, Some(craft))) = before
            && ready
            && y.launched > n
            && !craft.flies()
        {
            let c = grid::footprint_center(b.kind, b.origin, b.rot);
            let (_, d) = b.kind.def().size;
            let f = grid::front_dir(b.rot).as_dvec2();
            let at = point(c + f * (d as f64 * CELL_M * 0.5), 0.5);
            say(
                at,
                Happen::Launched {
                    length_m: craft.half_length() * 2.0,
                },
            );
        }
    }
    seen.yards.retain(|e, _| yards.contains(*e));
    seen.queues.retain(|e, _| yards.contains(*e));
    // Ships mooring and casting off.
    for (e, v, gt) in &vessels {
        let moored = matches!(v.doing, Doing::Moored(_));
        let was = seen.vessels.insert(e, moored);
        if !ready || v.craft.flies() {
            continue;
        }
        let length_m = v.craft.half_length() * 2.0;
        let steam = is_steam(v.craft);
        let what = match was {
            Some(false) if moored => Happen::Moored { steam, length_m },
            Some(true) if !moored => Happen::CastOff { steam, length_m },
            _ => continue,
        };
        say(gt.translation(), what);
    }
    seen.vessels.retain(|e, _| vessels.contains(*e));
    seen.ready = true;
    out.write_batch(said);
    if spent >= 1.0 {
        paid.write(UiSound::Coins { amount: spent });
    }
}

/// Screens that come and go without the player opening them: no paper sound.
fn quiet_screen(key: &str) -> bool {
    key == "toasts" || key.contains("tip") || key == "isle_top" || key == "isle_bar"
}

/// What a toast is about, from its accent bar's colour.
fn tone_of(theme: &Theme, bar: Option<&Fill>) -> Tone {
    let p = &theme.palette;
    match bar {
        Some(Fill::Solid(c)) if *c == p.good => Tone::Good,
        Some(Fill::Solid(c)) if *c == p.bad => Tone::Bad,
        Some(Fill::Solid(c)) if *c == p.warn => Tone::Warn,
        Some(Fill::Solid(c)) if *c == p.accent => Tone::Loot,
        _ => Tone::Info,
    }
}

/// Frames the game runs before the menus sound (the HUD building itself is silent).
const SETTLE_FRAMES: u32 = 20;

/// The menus answer with sound: what the player presses, opens, turns and drags, and the
/// notices the game gives.
pub fn menus(
    mut events: MessageReader<UiEvent>,
    theme: Option<Res<Theme>>,
    toasts: Query<&Children, Added<Toast>>,
    nodes: Query<&engine_ui::node::Node>,
    mut out: MessageWriter<UiSound>,
    mut frames: Local<u32>,
) {
    let ready = *frames >= SETTLE_FRAMES;
    *frames = frames.saturating_add(1);
    let mut said: Vec<UiSound> = Vec::new();
    let mut opened = Vec::new();
    let mut closed = Vec::new();
    for ev in events.read() {
        match ev {
            UiEvent::Action { alt, .. } => said.push(UiSound::Click { alt: *alt }),
            UiEvent::Highlighted { id: Some(_), .. } => said.push(UiSound::Hover),
            UiEvent::Tab { .. } => said.push(UiSound::Tab),
            UiEvent::Adjust { .. } => said.push(UiSound::Adjust),
            UiEvent::DragStarted { .. } => said.push(UiSound::Pick),
            UiEvent::Dropped { .. } => said.push(UiSound::Drop),
            UiEvent::DragCancelled { .. } => said.push(UiSound::Cancel),
            UiEvent::ScreenOpened { screen } if !quiet_screen(screen) => opened.push(screen),
            UiEvent::ScreenClosed { screen } if !quiet_screen(screen) => closed.push(screen),
            _ => {}
        }
    }
    // A screen closed and opened again in one frame is redrawn, not opened.
    let opens = opened.iter().filter(|k| !closed.contains(k)).count();
    let closes = closed.iter().filter(|k| !opened.contains(k)).count();
    if opens > 0 {
        said.push(UiSound::Open);
    } else if closes > 0 {
        said.push(UiSound::Close);
    }
    // A click that opens something: the paper is enough.
    if opens + closes > 0 {
        said.retain(|s| !matches!(s, UiSound::Click { .. } | UiSound::Hover));
    }
    if let Some(theme) = theme {
        for kids in &toasts {
            let bar = kids
                .first()
                .and_then(|b| nodes.get(*b).ok())
                .and_then(|n| n.style.background.as_ref());
            said.push(UiSound::Notify(tone_of(&theme, bar)));
        }
    }
    if ready {
        out.write_batch(said);
    }
}

/// Brightsund's own music (assets/audio/brightsund_music.json).
pub const MUSIC: &str = "audio/brightsund_music.json";

/// The score: Brightsund's library, calm by default and martial while the player is at war.
pub fn music(
    settings: Option<ResMut<AudioSettings>>,
    rivals: Option<Res<crate::rivals::Rivals>>,
    over: Option<ResMut<MusicOverride>>,
    mut was_war: Local<bool>,
) {
    if let Some(mut s) = settings
        && s.music_library.is_empty()
    {
        s.music_library = MUSIC.into();
    }
    let war = rivals.is_some_and(|r| r.0.iter().any(|r| r.treaty == crate::rivals::Treaty::War));
    // Only a change of war is told, so a script's own choice of mood stands in between.
    if war != *was_war
        && let Some(mut o) = over
    {
        o.mood = war.then(|| "war".to_string());
        *was_war = war;
    }
}

/// Picking a building lets its trade be heard close up for a moment.
pub fn picks(
    hand: Option<Res<crate::tools::Hand>>,
    sounding: Res<Sounding>,
    mut out: MessageWriter<Inspect>,
    mut was: Local<Option<Entity>>,
) {
    let now = hand.and_then(|h| h.selected);
    if now == *was {
        return;
    }
    *was = now;
    if let Some(s) = now.and_then(|b| sounding.0.get(&b)) {
        out.write(Inspect { building: *s });
    }
}

fn kind_of(t: Trouble_) -> TroubleKind {
    match t {
        Trouble_::Fire => TroubleKind::Fire,
        Trouble_::Riot => TroubleKind::Riot,
        Trouble_::Sickness => TroubleKind::Sickness,
    }
}

/// Fires, riots and sickness told to the audio module on the building's sound entity, burnt
/// out ruins as smouldering, and the crews answering them (the pump cart and the doctor's gig
/// are horse-drawn).
#[allow(clippy::type_complexity)]
pub fn troubles(
    mut commands: Commands,
    sounding: Res<Sounding>,
    buildings: Query<(Option<&Incident>, Has<Ruin>), With<Building>>,
    told: Query<(Option<&Trouble>, Has<Smouldering>)>,
    crews: Query<(Entity, &Crew, Option<&Responder>)>,
    incidents: Query<&Incident>,
) {
    for (b, s) in &sounding.0 {
        let (Ok((incident, ruin)), Ok((was, smoulders))) = (buildings.get(*b), told.get(*s)) else {
            continue;
        };
        let now = incident.map(|i| Trouble {
            what: kind_of(i.what),
            level: i.level,
            fought: i.fought,
        });
        if now.as_ref() != was {
            match now {
                Some(t) => {
                    commands.entity(*s).insert(t);
                }
                None => {
                    commands.entity(*s).remove::<Trouble>();
                }
            }
        }
        if ruin != smoulders {
            if ruin {
                commands.entity(*s).insert(Smouldering);
            } else {
                commands.entity(*s).remove::<Smouldering>();
            }
        }
    }
    for (e, c, was) in &crews {
        let total = c.lengths.last().copied().unwrap_or(0.0);
        let there = !c.back && c.s >= total;
        let working = there
            && incidents
                .get(c.to)
                .is_ok_and(|i| i.crew == Some(e) && i.fought);
        let now = Responder {
            what: kind_of(c.what),
            going: !c.back && !there,
            working,
        };
        if was == Some(&now) {
            continue;
        }
        if was.is_none() && c.what != Trouble_::Riot {
            commands.entity(e).insert((now, Traffic::Cart));
        } else {
            commands.entity(e).insert(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(app: &App) -> Vec<Happen> {
        app.world
            .resource::<Messages<Happening>>()
            .iter_current_update_messages()
            .map(|h| h.what)
            .collect()
    }

    fn house(app: &mut App, x: i32) -> Entity {
        app.world
            .spawn(Building {
                kind: Kind::House,
                origin: IVec2::new(x, 0),
                rot: 0,
                island: 0,
                base_y: 2.0,
                seed: x as u64,
                id: x as u32,
            })
            .id()
    }

    #[test]
    fn what_is_built_pulled_down_or_paved_is_told_but_not_a_load() {
        let mut app = App::new();
        app.insert_resource(Frame::default())
            .init_resource::<Grid>()
            .init_resource::<Economy>()
            .add_message::<Happening>()
            .add_message::<UiSound>()
            .add_systems(Update, moments);
        house(&mut app, 0);
        app.update();
        assert!(said(&app).is_empty(), "what stood at the start is silent");
        let h = house(&mut app, 10);
        app.update();
        assert!(matches!(said(&app)[..], [Happen::Built { size_m }] if size_m > 3.0));
        app.world.despawn(h);
        app.update();
        assert!(matches!(said(&app)[..], [Happen::Demolished { .. }]));
        for k in 0..20 {
            house(&mut app, 100 + 10 * k);
        }
        app.update();
        assert!(said(&app).is_empty(), "a load is silent");
        app.world
            .resource_mut::<Grid>()
            .roads
            .insert(IVec2::new(5, 5));
        app.update();
        assert_eq!(said(&app), vec![Happen::Paved]);
        app.update();
        assert!(said(&app).is_empty());
    }

    #[test]
    fn a_fire_is_told_while_it_burns_and_its_ruin_smoulders() {
        let mut app = App::new();
        app.init_resource::<Sounding>()
            .add_systems(Update, troubles);
        let b = house(&mut app, 0);
        let s = app.world.spawn(Transform::default()).id();
        app.world.resource_mut::<Sounding>().0.insert(b, s);
        app.update();
        assert!(app.world.get::<Trouble>(s).is_none());
        app.world.entity_mut(b).insert(Incident {
            what: Trouble_::Fire,
            level: 0.4,
            worst_s: 0.0,
            since_s: 0.0,
            crew: None,
            fought: false,
            spread_in: 1.0,
            props: Vec::new(),
            alert: 1,
        });
        app.update();
        assert_eq!(
            app.world.get::<Trouble>(s),
            Some(&Trouble {
                what: TroubleKind::Fire,
                level: 0.4,
                fought: false
            })
        );
        app.world.entity_mut(b).remove::<Incident>().insert(Ruin {
            was: std::sync::Arc::new(Vec::new()),
            since_s: 0.0,
            smoke: None,
        });
        app.update();
        assert!(app.world.get::<Trouble>(s).is_none());
        assert!(app.world.get::<Smouldering>(s).is_some());
    }

    #[test]
    fn picking_a_building_asks_to_hear_it_once() {
        let mut app = App::new();
        app.add_message::<Inspect>()
            .init_resource::<Sounding>()
            .init_resource::<crate::tools::Hand>()
            .add_systems(Update, picks);
        let sim = app.world.spawn_empty().id();
        let ears = app.world.spawn_empty().id();
        app.world.resource_mut::<Sounding>().0.insert(sim, ears);
        let asked = |app: &mut App| {
            app.update();
            app.world
                .resource::<Messages<Inspect>>()
                .iter_current_update_messages()
                .map(|i| i.building)
                .collect::<Vec<_>>()
        };
        assert!(asked(&mut app).is_empty());
        app.world.resource_mut::<crate::tools::Hand>().selected = Some(sim);
        assert_eq!(asked(&mut app), vec![ears]);
        assert!(asked(&mut app).is_empty());
        app.world.resource_mut::<crate::tools::Hand>().selected = None;
        assert!(asked(&mut app).is_empty());
        app.world.resource_mut::<crate::tools::Hand>().selected = Some(sim);
        assert_eq!(asked(&mut app), vec![ears]);
    }

    #[test]
    fn the_menus_click_open_and_chime_but_a_redraw_is_silent() {
        let mut app = App::new();
        app.add_message::<UiEvent>()
            .add_message::<UiSound>()
            .add_systems(Update, menus);
        let heard = |app: &mut App, evs: Vec<UiEvent>| {
            for e in evs {
                app.world.write_message(e);
            }
            app.update();
            app.world
                .resource::<Messages<UiSound>>()
                .iter_current_update_messages()
                .copied()
                .collect::<Vec<_>>()
        };
        let open = |k: &str| UiEvent::ScreenOpened { screen: k.into() };
        let shut = |k: &str| UiEvent::ScreenClosed { screen: k.into() };
        // The HUD building itself is silent.
        assert!(heard(&mut app, vec![open("isle_ledger")]).is_empty());
        for _ in 0..SETTLE_FRAMES {
            app.update();
        }
        let click = UiEvent::Action {
            action: "isle.ledger".into(),
            id: None,
            alt: false,
            entity: None,
        };
        assert_eq!(
            heard(&mut app, vec![click.clone()]),
            vec![UiSound::Click { alt: false }]
        );
        assert_eq!(
            heard(&mut app, vec![click, open("isle_ledger")]),
            vec![UiSound::Open]
        );
        assert!(heard(&mut app, vec![shut("isle_info"), open("isle_info")]).is_empty());
        assert!(heard(&mut app, vec![open("toasts")]).is_empty());
        assert_eq!(
            heard(&mut app, vec![shut("isle_ledger")]),
            vec![UiSound::Close]
        );
    }
}
