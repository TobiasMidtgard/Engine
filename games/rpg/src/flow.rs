//! The game's flow: title, a new character, play, back to the title; the keys that open the
//! menus; game time stopping while a menu is open.

use bevy_ecs::message::MessageCursor;
use engine::core::app::AppExit;
use engine::core::window::{CursorMode, Window};
use engine::prelude::*;
use engine_character::{Appearance, AppearanceExt};
use engine_movement::play::{self, Play};
use engine_movement::player::PlayerControlled;
use engine_rpg::{Creation, RpgRecords};
use engine_ui::input::UiEvent;
use engine_ui::screens;
use serde_json::{Value, json};

use crate::stage::{self, SPAWN, Site};
use crate::{GameArgs, Hero, Phase, saves};

/// The camera that drifts round the yard behind the title.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct TitleCamera {
    pub t: f32,
}

/// The camera in front of the person being made.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct CreateCamera;

/// Game time stopped by a menu: the scale to restore when the last menu closes.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct MenuPause {
    pub resume: Option<f32>,
}

/// The choices on the creation screen.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct Draft {
    pub name: String,
    pub origin: String,
    /// The two free points (attribute names; one twice is fine).
    pub points: Vec<String>,
    pub keepsake: String,
    /// The face: a preset's index, or a random person from `seed` when `None`.
    pub preset: Option<usize>,
    pub seed: u64,
    /// Which of the origin's names is shown.
    pub name_index: usize,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            name: "Wren".into(),
            origin: "valley_hand".into(),
            points: Vec::new(),
            keepsake: "mothers_whetstone".into(),
            preset: None,
            seed: 7,
            name_index: 0,
        }
    }
}

/// Names that fit each origin's home (placeholders until the story names people).
pub fn names_for(origin: &str) -> &'static [&'static str] {
    match origin {
        "valley_hand" => &["Wren", "Tobin", "Edda", "Marek", "Ilse", "Corin"],
        "raft_runner" => &["Sabe", "Ottilie", "Pell", "Juno", "Rask", "Mira"],
        "lapsed_porter" => &["Hale", "Brannoc", "Tamsin", "Gerd", "Oriel", "Fenn"],
        "pit_sweeper" => &["Kit", "Dace", "Roo", "Vash", "Nell", "Brock"],
        "hostel_child" => &["Ama", "Lio", "Seren", "Pim", "Calla", "Davi"],
        "washed_out_recruit" => &["Cole", "Maren", "Strand", "Hesk", "Avi", "Torre"],
        "warren_gleaner" => &["Moss", "Ysolde", "Tarn", "Wick", "Bree", "Ondo"],
        "rookery_groom" => &["Feather", "Hollis", "Kesh", "Lark", "Sorrel", "Bram"],
        "quarry_hauler" => &["Dov", "Greta", "Harrow", "Ulla", "Stig", "Petra"],
        "pattern_tiler" => &["Ines", "Quill", "Tesk", "Amon", "Lune", "Vey"],
        "colony_keepers_hand" => &["Sifa", "Jarrah", "Ozi", "Kenna", "Taru", "Emeka"],
        "lamplighter" => &["Wick", "Flint", "Ember", "Rhosyn", "Cato", "Lumi"],
        "dismissed_servant" => &["Aurelie", "Thane", "Cecily", "Bastien", "Odile", "Remy"],
        _ => &["Wren"],
    }
}

/// Startup, after the yard: trees, the title camera, then the title (or what the command line
/// asked for).
pub fn start(world: &mut World) {
    saves::remember_initial(world);
    stage::plant_trees(world);
    let site = *world.resource::<Site>();
    // Over the Valley's own camera (order 0); the pilot's camera, made from this one, is drawn
    // over it in turn.
    let mut camera = Camera::perspective(42.0);
    camera.order = 10;
    world.spawn((
        Name::new("Title camera"),
        camera,
        title_view(&site, 0.0),
        TitleCamera::default(),
        // The world streams in and simulates round it until someone plays.
        engine::world::SimulationFocus { priority: 5 },
    ));
    let args = world.resource::<GameArgs>().clone();
    if args.tour.is_some() {
        return;
    }
    if let Some(slot) = args.load {
        if let Err(e) = saves::load(world, &slot) {
            tracing::warn!("--load {slot}: {e}");
            show_title(world);
        }
    } else if args.origin.is_some() || args.plays_from_here() {
        new_game(world);
        if let Some(origin) = args.origin.clone() {
            world.resource_mut::<Draft>().origin = origin;
        }
        // Play from here keeps the game's hour: the origin's dawn is for a new game.
        let clock = world.get_resource::<engine::world::GameClock>().copied();
        if let Err(e) = begin(world) {
            tracing::warn!("--origin: {e}");
        } else {
            if let Some(c) = clock.filter(|_| args.plays_from_here()) {
                world.insert_resource(c);
            }
            if let Err(e) = play_from_here(world, &args) {
                tracing::warn!("play from here: {e}");
            }
        }
    } else {
        show_title(world);
    }
}

/// Shows the title (and its camera).
pub fn show_title(world: &mut World) {
    *world.resource_mut::<Phase>() = Phase::Title;
    screens::hide_all(world, &[], true);
    set_camera::<TitleCamera>(world, true);
    let _ = screens::show(world, "rpg_title", &json!({}));
}

fn set_camera<T: Component>(world: &mut World, active: bool) {
    let mut q = world.query_filtered::<&mut Camera, With<T>>();
    for mut c in q.iter_mut(world) {
        c.active = active;
    }
}

/// The player's body, if there is one.
pub fn hero(world: &mut World) -> Option<Entity> {
    let mut q = world.query_filtered::<Entity, With<Hero>>();
    q.iter(world).next()
}

/// Puts the player's body in the world at `feet` (the movement module's pilot), marked
/// [`Hero`], its health kept by the rules. Reuses the one there is.
pub fn spawn_hero(world: &mut World, feet: DVec3) -> Result<Entity, String> {
    let e = play::start(world, Some(feet))?;
    // Kept in every save under one id, so a load finds this body again.
    // On the player's side, so the NPC module's people and beasts see the hero at all: foes
    // fight him, prey run, a companion takes his side and his foes.
    world.entity_mut(e).insert((
        Hero,
        engine::world::Saved,
        saves::hero_id(),
        engine::world::Faction::PLAYER,
    ));
    if let Some(mut f) = world.get_mut::<engine_movement::combat::Fighter>(e) {
        // The rules own health: the HUD and the fighter show the rules' numbers.
        f.track_health = false;
    }
    // The game gives the body its face itself, so the movement module doesn't dress it; the
    // pose and hands it would have given come from here, or the person stands in the bind pose.
    if world
        .get::<engine::world::animation::SkeletonPose>(e)
        .is_none()
    {
        world.entity_mut(e).insert((
            engine_movement::look::person::empty_pose(),
            engine::world::character::HandControls::default(),
            engine::world::character::CharacterQuality::CloseUp,
        ));
    }
    Ok(e)
}

/// Turns the hero to face `dir` (flat).
pub fn face(world: &mut World, h: Entity, dir: Vec3) {
    let dir = dir.with_y(0.0).normalize_or(Vec3::NEG_Z);
    if let Some(mut m) = world.get_mut::<engine_movement::mover::Mover>(h) {
        m.facing = dir;
    }
    if let Some(r) = engine::core::transform::look_rotation(dir, Vec3::Y)
        && let Some(mut t) = world.get_mut::<Transform>(h)
    {
        t.rotation = r;
    }
}

/// The way the hero faces.
pub fn facing(world: &World, h: Entity) -> Vec3 {
    world
        .get::<engine_movement::mover::Mover>(h)
        .map(|m| m.facing)
        .or_else(|| world.get::<Transform>(h).map(|t| t.rotation * Vec3::NEG_Z))
        .unwrap_or(Vec3::NEG_Z)
        .with_y(0.0)
        .normalize_or(Vec3::NEG_Z)
}

/// New Game: the creation screen, with the person standing in the yard facing the camera.
pub fn new_game(world: &mut World) {
    screens::hide_all(world, &[], true);
    let draft = Draft {
        seed: world
            .get_resource::<Time>()
            .map_or(7, |t| (t.elapsed_secs_f64() * 1000.0) as u64 ^ 0x5eed),
        ..Default::default()
    };
    world.insert_resource(draft);
    let feet = world.resource::<Site>().at(SPAWN);
    let hero = match spawn_hero(world, feet) {
        Ok(e) => e,
        Err(e) => {
            tracing::warn!("new game: {e}");
            return;
        }
    };
    // Standing still while being made, facing the gate, the farm behind.
    world.entity_mut(hero).remove::<PlayerControlled>();
    face(world, hero, Vec3::Z);
    *world.resource_mut::<Phase>() = Phase::Create;
    set_camera::<TitleCamera>(world, false);
    if let Err(e) = apply_draft(world) {
        tracing::warn!("new game: {e}");
    }
    let _ = screens::show(world, "rpg_create", &json!({}));
}

/// The draft's face.
pub fn draft_face(d: &Draft) -> Appearance {
    match d.preset {
        Some(i) => Appearance::presets()
            .into_iter()
            .nth(i)
            .map(|(_, a)| a)
            .unwrap_or_else(|| Appearance::random(d.seed)),
        None => Appearance::random(d.seed),
    }
}

/// Makes the hero what the draft says: face, origin, points, keepsake, kit worn.
pub fn apply_draft(world: &mut World) -> Result<(), String> {
    let hero = hero(world).ok_or("no hero")?;
    let d = world.resource::<Draft>().clone();
    world
        .entity_mut(hero)
        .insert((draft_face(&d), Name::new(play::PILOT_NAME)));
    let c = Creation {
        name: d.name.clone(),
        origin: d.origin.clone(),
        points: d.points.clone(),
        keepsake: d.keepsake.clone(),
    };
    let mut args = serde_json::to_value(&c).map_err(|e| e.to_string())?;
    args["who"] = json!(hero.to_bits());
    engine::core::registry::call_api(world, "rpg.new_character", args)?;
    if world.resource::<GameArgs>().one_life {
        engine::core::registry::call_api(
            world,
            "rpg.difficulty",
            json!({"one_life": true, "who": hero.to_bits()}),
        )?;
    }
    Ok(())
}

/// Begin: the made person walks off into the world.
pub fn begin(world: &mut World) -> Result<(), String> {
    apply_draft(world)?;
    let hero = hero(world).ok_or("no hero")?;
    world.entity_mut(hero).insert(PlayerControlled::default());
    // Off toward the house, or where and when the origin begins.
    face(world, hero, Vec3::new(-0.45, 0.0, -1.0));
    origin_start(world, hero);
    let cams: Vec<Entity> = world
        .query_filtered::<Entity, With<CreateCamera>>()
        .iter(world)
        .collect();
    for c in cams {
        world.despawn(c);
    }
    start_play(world);
    start_story(world);
    world.resource_mut::<saves::Playtime>().autosave_in = 4.0;
    Ok(())
}

/// Where and when the draft's origin begins (its record's `start_at`, `start_hour` or
/// `start_bell`, `start_day`) and how it arrives (`arrive`): the Valley hand outside the
/// sheepfold gate before light, the pattern tiler locked in Halfbell's cell at night, the
/// porter on the river road with robbers coming (engine-design/rpg-gap-plan/origins-rpg.md).
pub fn origin_start(world: &mut World, hero: Entity) {
    let origin = world
        .get_resource::<Draft>()
        .map(|d| d.origin.clone())
        .unwrap_or_default();
    let Some(def) = world
        .get_resource::<RpgRecords>()
        .and_then(|r| r.origins.get(&origin))
        .cloned()
    else {
        return;
    };
    start_day(world, def.start_day.as_deref());
    let hour = match def.start_bell.as_deref() {
        Some(bell) => {
            let doy = world
                .get_resource::<engine::world::GameClock>()
                .map_or(80.0, |c| c.day_of_year());
            Some(if bell == "dusk" {
                engine_rpg::calendar::dusk_bell(doy)
            } else {
                engine_rpg::calendar::first_bell(doy) + 0.1
            })
        }
        None => def.start_hour,
    };
    if let Some(h) = hour
        && let Some(mut clock) = world.get_resource_mut::<engine::world::GameClock>()
    {
        clock.set_hour(h);
    }
    let Some(at) = def.start_at else {
        return;
    };
    let spot = if at == crate::sheepfold::FOLD_NAME {
        let site = world.get_resource::<Site>().copied().unwrap_or_default();
        let (feet, dir) = crate::sheepfold::outside_gate(site);
        Ok((on_ground(world, feet), dir))
    } else if let Some((_, c, r)) = crate::rest::PRESERVES.iter().find(|(id, _, _)| *id == at) {
        // A preserve: on its near side, looking in.
        let site = world.get_resource::<Site>().copied().unwrap_or_default();
        let centre = site.at(DVec3::from_array(*c));
        let feet = site.at(DVec3::from_array(*c) + DVec3::new(-r * 0.4, 0.0, -r * 0.3));
        let dir = (centre - feet)
            .with_y(0.0)
            .normalize_or(DVec3::NEG_Z)
            .as_vec3();
        Ok((on_ground(world, feet), dir))
    } else {
        story_place(world, &at).map(|feet| (feet, Vec3::NEG_Z))
    };
    match spot {
        Ok((feet, dir)) => place_hero(world, hero, feet, dir),
        Err(e) => {
            tracing::warn!("{origin} begins at {at}: {e}");
            return;
        }
    }
    if let Some(how) = def.arrive.as_deref() {
        arrive(world, hero, how);
    }
}

/// A new game's clock moved on to the next `kind` day ("market" or "rest"), the hour kept.
fn start_day(world: &mut World, kind: Option<&str>) {
    let Some(kind) = kind else { return };
    let Some(clock) = world.get_resource::<engine::world::GameClock>().copied() else {
        return;
    };
    let cal = engine_rpg::calendar::calendar(world.resource::<RpgRecords>());
    let today = clock.day();
    let Some(day) = (today..today + 14).find(|&d| {
        cal.weekday(&cal.date_of(d, clock.first_day_of_year))
            .is_some_and(|w| if kind == "rest" { w.rest } else { w.market })
    }) else {
        return;
    };
    if let Some(mut c) = world.get_resource_mut::<engine::world::GameClock>() {
        c.seconds += (day - today) as f64 * engine::world::clock::DAY_S;
    }
}

/// What an origin arrives into, built round the hero where they stand.
pub fn arrive(world: &mut World, hero: Entity, how: &str) {
    let Some(t) = world.get::<Transform>(hero).copied() else {
        return;
    };
    let ahead = (t.rotation * Vec3::NEG_Z)
        .with_y(0.0)
        .normalize_or(Vec3::NEG_Z);
    let call = |world: &mut World, name: &str, args: Value| {
        if let Err(e) = engine::core::registry::call_api(world, name, args) {
            tracing::warn!("arrival: {name}: {e}");
        }
    };
    match how {
        // Locked in for the night, with picks the watch didn't find.
        "cell" => {
            call(
                world,
                "game.door",
                json!({"name": crate::halfbell::CELL_DOOR, "open": false, "locked": true}),
            );
            call(
                world,
                "rpg.give",
                json!({"who": hero.to_bits(), "item": "lockpicks", "count": 3}),
            );
        }
        // What the road holds, coming on from ahead.
        "waylaid" | "wolves" => {
            let kind = if how == "wolves" { "wolves" } else { "bandits" };
            crate::travel::loose(
                world,
                hero,
                &crate::travel::Foes {
                    kind: kind.into(),
                    at: t.translation + ahead.as_dvec3() * ARRIVAL_FOES_M,
                    facing: -ahead,
                },
            );
        }
        // A hind grazing ahead, in someone's woods.
        "game" => {
            let at = t.translation - DVec3::Y * 0.95 + ahead.as_dvec3() * ARRIVAL_GAME_M;
            call(
                world,
                "npc.spawn_animal",
                json!({"species": "deer", "position": [at.x, at.y, at.z], "name": "a hind",
                       "range": 25.0}),
            );
        }
        other => tracing::warn!("arrival: no such arrival '{other}'"),
    }
}

/// How far ahead an arrival's foes start, and its game, m.
const ARRIVAL_FOES_M: f64 = 24.0;
const ARRIVAL_GAME_M: f64 = 16.0;

/// `feet` lifted onto the ground where that is higher (outdoors).
fn on_ground(world: &World, mut feet: DVec3) -> DVec3 {
    if let Some(h) = world
        .get_resource::<engine::world::Ground>()
        .and_then(|g| g.0.height(DVec3::new(feet.x, 1000.0, feet.z)))
        && h > feet.y
    {
        feet.y = h;
    }
    feet
}

/// The first quest of a new game when the origin has none of its own yet (`story.quests` is
/// the scripting module's; without it, as in tests, there are no quests).
pub const FIRST_QUEST: &str = "board_and_bed";

/// Calls `story.quests` when the scripting module is there: `Ok(None)` when it isn't.
fn quests(world: &mut World, args: Value) -> Result<Option<Value>, String> {
    if world
        .get_resource::<engine::core::registry::ApiRegistry>()
        .is_some_and(|r| r.get("story.quests").is_some())
    {
        engine::core::registry::call_api(world, "story.quests", args).map(Some)
    } else {
        Ok(None)
    }
}

/// Whether `story.quests` knows a quest of this id.
fn quest_exists(world: &mut World, id: &str) -> bool {
    quests(world, json!({}))
        .ok()
        .flatten()
        .is_some_and(|all| find_quest(&all, id).is_some())
}

/// A quest in what `story.quests` returns (a list of quests, or an object holding one).
fn find_quest<'a>(all: &'a Value, id: &str) -> Option<&'a Value> {
    let list = all
        .as_array()
        .or_else(|| all.get("quests").and_then(Value::as_array))?;
    list.iter()
        .find(|q| q.get("id").and_then(Value::as_str) == Some(id))
}

/// The quest a new game of this origin opens with: the origin's own (the Valley hand's dawn
/// at the sheepfold) when the story has it, else the stand-in first quest.
pub fn opening_quest(world: &mut World, origin: &str) -> String {
    let own = world
        .get_resource::<RpgRecords>()
        .and_then(|r| r.origins.get(origin))
        .and_then(|o| o.quest.clone());
    match own {
        Some(q) if quest_exists(world, &q) => q,
        _ => FIRST_QUEST.into(),
    }
}

/// A new game's story: every quest inactive, then the origin's opening started.
pub fn start_story(world: &mut World) {
    let origin = world
        .get_resource::<Draft>()
        .map(|d| d.origin.clone())
        .unwrap_or_default();
    let first = opening_quest(world, &origin);
    for args in [json!({"reset": true}), json!({"start": first})] {
        if let Err(e) = quests(world, args) {
            tracing::warn!("the story: {e}");
        }
    }
}

/// The editor's Play from here, after a new game has begun: a quest started (at a stage),
/// things in the pack, the hero beside a person.
pub fn play_from_here(world: &mut World, args: &GameArgs) -> Result<(), String> {
    if let Some(q) = &args.quest {
        quests(world, json!({"start": q}))?;
        if let Some(stage) = &args.stage {
            quests(world, json!({"id": q, "stage": stage}))?;
        }
    }
    if let Some(item) = &args.give {
        let hero = hero(world).ok_or("no hero")?;
        let r = engine::core::registry::call_api(
            world,
            "rpg.give",
            json!({"who": hero.to_bits(), "item": item, "count": args.count.max(1)}),
        )?;
        if r.get("ok").and_then(Value::as_bool) == Some(false) {
            return Err(format!("--give {item}: {r}"));
        }
    }
    if let Some(who) = &args.near {
        let them = find_person(world, who).ok_or_else(|| format!("--near: no one called {who}"))?;
        let hero = hero(world).ok_or("no hero")?;
        let t = *world
            .get::<Transform>(them)
            .ok_or("--near: they have no place")?;
        // Two metres in front of them, facing them.
        let ahead = (t.rotation * Vec3::NEG_Z).with_y(0.0).normalize_or(Vec3::Z);
        let feet = t.translation.with_y(t.translation.y.max(0.0)) + (ahead * 2.0).as_dvec3();
        place_hero(world, hero, feet, -ahead);
    }
    if let Some(id) = &args.at {
        let feet = story_place(world, id)?;
        let hero = hero(world).ok_or("no hero")?;
        place_hero(world, hero, feet, Vec3::NEG_Z);
    }
    Ok(())
}

/// The story places' middles as last moved with the farm (place id: where it is now).
#[derive(Resource, Debug, Default)]
pub struct MovedPlaces(std::collections::HashMap<String, [f64; 3]>);

/// Off the Valley (`--yard`), the story's places (places/*.places, written in the Valley's
/// coordinates) move with the farm, so quests, the planner and the film find the tavern where
/// it stands. In the Valley it does nothing. Places read again from their files are moved
/// again. Startup reads the files first; after that the scripting module keeps them read.
pub fn places_follow_the_site(world: &mut World) {
    let Some(site) = world.get_resource::<Site>().copied() else {
        return;
    };
    if site.valley {
        return;
    }
    let shift = site.origin - Site::VALLEY.origin;
    let mut moved = world.remove_resource::<MovedPlaces>().unwrap_or_default();
    if let Some(mut story) = world.get_resource_mut::<engine_script::quest_world::StoryWorld>() {
        let mut any = false;
        for p in &mut story.places {
            let Some(at) = p.at.as_array().and_then(|a| {
                let v: Vec<f64> = a.iter().filter_map(Value::as_f64).collect();
                <[f64; 3]>::try_from(v).ok()
            }) else {
                continue;
            };
            if moved.0.get(&p.id) == Some(&at) {
                continue;
            }
            let now = [at[0] + shift.x, at[1] + shift.y, at[2] + shift.z];
            p.at = json!(now);
            moved.0.insert(p.id.clone(), now);
            any = true;
        }
        if any {
            story.version += 1;
        }
    }
    world.insert_resource(moved);
}

/// [`places_follow_the_site`] once the place files are read (Startup).
pub fn read_places(world: &mut World) {
    let root = engine_script::scripts_root(world);
    world
        .get_resource_or_insert_with(engine_script::quest_world::StoryWorld::default)
        .reload(&root);
    places_follow_the_site(world);
}

/// Where a story place (places/*.places) is: its room's floor, the entity it names, or its
/// `at`, lifted onto the ground where that is higher.
pub fn story_place(world: &mut World, id: &str) -> Result<DVec3, String> {
    use engine_script::quest_world::{StoryWorld, place_center};
    read_places(world);
    let def = world
        .resource::<StoryWorld>()
        .place(id)
        .cloned()
        .ok_or_else(|| format!("--at: no place '{id}' in the places files"))?;
    let mut feet =
        place_center(world, &def).ok_or_else(|| format!("--at: '{id}' has no middle"))?;
    let outdoors = world
        .get_resource::<engine::world::interior::Indoors>()
        .is_none_or(|i| i.room_at(feet + DVec3::Y * 0.5).is_none());
    if outdoors {
        feet = on_ground(world, feet);
    }
    Ok(feet)
}

/// A person by record id (`ostrow`, `npc.ostrow`) or by name, any case.
pub fn find_person(world: &mut World, who: &str) -> Option<Entity> {
    let want = who.trim().to_lowercase();
    let bare = want.trim_start_matches("npc.").to_string();
    let mut q = world.query::<(Entity, &Name, Option<&crate::people::Person>)>();
    q.iter(world)
        .find(|(_, n, p)| {
            n.as_str().to_lowercase() == want || p.is_some_and(|p| p.id == bare || p.id == want)
        })
        .map(|(e, _, _)| e)
}

/// Puts the hero's feet at `feet` facing `dir`, standing still (as the movement module does
/// when it takes up a parked pilot).
pub fn place_hero(world: &mut World, h: Entity, feet: DVec3, dir: Vec3) {
    let center = feet + DVec3::Y * 0.95;
    if let Some(mut t) = world.get_mut::<Transform>(h) {
        t.translation = center;
    }
    if let Some(mut m) = world.get_mut::<engine_movement::mover::Mover>(h) {
        m.reset_motion();
        m.grounded = false;
    }
    face(world, h, dir);
    let t = *world.get::<Transform>(h).unwrap();
    if let Some(mut g) = world.get_mut::<GlobalTransform>(h) {
        *g = GlobalTransform::from(t);
    }
}

/// Into play: the HUD, the clock running.
pub fn start_play(world: &mut World) {
    *world.resource_mut::<Phase>() = Phase::Play;
    screens::hide_all(world, &[], true);
    set_camera::<TitleCamera>(world, false);
    let _ = screens::show(world, "rpg_hud", &json!({}));
}

/// Back to the title: the hero is put away, the yard stays as it is.
pub fn quit_to_title(world: &mut World) {
    crate::view::third_person(world);
    crate::riding::off_at_once(world);
    if let Some(h) = hero(world) {
        play::stop(world);
        world.entity_mut(h).remove::<Hero>();
        world.despawn(h);
        world.resource_mut::<Play>().parked = None;
    }
    saves::reset_world(world);
    show_title(world);
}

pub fn creation_action(world: &mut World, a: &str) -> Result<(), String> {
    let records = world.resource::<RpgRecords>().clone();
    let mut d = world.resource::<Draft>().clone();
    match a.split_once(':').unwrap_or((a, "")) {
        ("origin", id) if records.origins.contains_key(id) => {
            d.origin = id.into();
            d.points.clear();
            d.name_index = 0;
            d.name = names_for(id)[0].into();
        }
        ("point", attr) => {
            let points = engine_rpg::stats::Attributes::NAMES;
            if !points.contains(&attr) {
                return Err(format!("no attribute {attr}"));
            }
            if d.points.len() >= 2 {
                d.points.remove(0);
            }
            d.points.push(attr.into());
        }
        ("unpoint", attr) => {
            if let Some(i) = d.points.iter().rposition(|p| p == attr) {
                d.points.remove(i);
            }
        }
        ("keepsake", id) => d.keepsake = id.into(),
        ("name", _) => {
            let names = names_for(&d.origin);
            d.name_index = (d.name_index + 1) % names.len();
            d.name = names[d.name_index].into();
        }
        ("face", how) => {
            let n = Appearance::presets().len();
            d.preset = match how {
                "random" => {
                    d.seed = d
                        .seed
                        .wrapping_mul(6_364_136_223_846_793_005)
                        .wrapping_add(1);
                    None
                }
                "next" => Some(d.preset.map_or(0, |i| (i + 1) % n)),
                "prev" => Some(d.preset.map_or(n - 1, |i| (i + n - 1) % n)),
                _ => d.preset,
            };
        }
        ("begin", _) => {
            return begin(world);
        }
        ("back", _) => {
            quit_to_title(world);
            return Ok(());
        }
        _ => return Err(format!("unknown creation action {a}")),
    }
    // Points that break the rules (over 6) fall back.
    let made = engine_rpg::origins::create(
        &records,
        &Creation {
            name: d.name.clone(),
            origin: d.origin.clone(),
            points: d.points.clone(),
            keepsake: d.keepsake.clone(),
        },
    );
    if made.is_err() {
        d.points.pop();
    }
    world.insert_resource(d);
    apply_draft(world)?;
    crate::screens::refresh(world, "rpg_create");
    Ok(())
}

/// Actions from the screens (`Update`).
pub fn actions(world: &mut World, mut seen: Local<MessageCursor<UiEvent>>) {
    let events = engine_ui::input::read_events(world, &mut seen);
    for ev in events {
        let UiEvent::Action { action, .. } = ev else {
            continue;
        };
        let result = if let Some(a) = action.strip_prefix("rpg.create.") {
            creation_action(world, a)
        } else if let Some(id) = action.strip_prefix("rpg.notice.take:") {
            crate::notices::take(world, id)
        } else if let Some(id) = action.strip_prefix("rpg.notice.collect:") {
            crate::notices::collect(world, id).map(|_| ())
        } else if let Some(item) = action.strip_prefix("rpg.pocket.lift:") {
            crate::thief::lift(world, item)
        } else if let Some(item) = action.strip_prefix("rpg.pocket.plant:") {
            crate::thief::plant(world, item)
        } else if let Some(item) = action.strip_prefix("rpg.searched.take:") {
            crate::frisk::take_on_screen(world, item)
        } else if let Some(how) = action.strip_prefix("rpg.takedown:") {
            crate::takedown::choose(world, how)
        } else if let Some(id) = action.strip_prefix("game.save:") {
            saves::write(world, id).map(|_| ())
        } else if let Some(id) = action.strip_prefix("game.load:") {
            saves::load(world, id)
        } else if let Some(id) = action.strip_prefix("game.delete_save:") {
            saves::delete_file(world, id);
            Ok(())
        } else {
            match action.as_str() {
                "rpg.title.new" => {
                    new_game(world);
                    Ok(())
                }
                "rpg.title.continue" => match saves::newest(world) {
                    Some(id) => saves::load(world, &id),
                    None => Err("no saves yet".into()),
                },
                "rpg.title.load" => {
                    screens::show(world, "saves", &json!({"mode": "load"})).map(|_| ())
                }
                "rpg.title.settings" => screens::show(world, "settings", &json!({})).map(|_| ()),
                "rpg.title.quit" => screens::show(
                    world,
                    "confirm",
                    &json!({"title": "Quit to desktop?", "text": "Your saves are kept.", "confirm": "Quit", "action": "game.exit", "danger": true}),
                )
                .map(|_| ()),
                "game.exit" => {
                    world.write_message(AppExit::Success);
                    Ok(())
                }
                "game.quit" => {
                    quit_to_title(world);
                    Ok(())
                }
                _ => Ok(()),
            }
        };
        if let Err(e) = result {
            engine_ui::toast::notify(
                world,
                engine_ui::toast::ToastKind::Bad,
                "ui_info",
                "",
                &e,
                3.0,
            );
        }
    }
}

/// A menu other than the HUD is open.
pub fn menu_open(world: &mut World) -> bool {
    screens::open_screens(world)
        .iter()
        .any(|(key, _, _, modal)| *modal && key != "rpg_hud" && key != "hud")
}

fn toggle(world: &mut World, key: &str, args: Value) {
    if let Some(e) = screens::find_screen(world, key) {
        screens::close_screen(world, e, false);
    } else if !menu_open(world) {
        let _ = screens::show(world, key, &args);
    }
}

/// The keys that open menus (I or Tab the pack, K skills, J the journal, R reputation, Y titles,
/// U beyond the limit, O your body), quicksave and quickload (`Update`).
pub fn keys(world: &mut World) {
    if *world.resource::<Phase>() != Phase::Play {
        return;
    }
    // Down or on the road, the dark has the keys (quickload still works).
    let down_now = crate::down::hero_down(world) || crate::travel::on_the_road(world);
    let Some(keys) = world.get_resource::<ButtonInput<KeyCode>>() else {
        return;
    };
    let pressed = |k: KeyCode| keys.just_pressed(k) && (!down_now || k == KeyCode::F9);
    let (inv, sheet, journal, pause, quick, quickload) = (
        pressed(KeyCode::I) || pressed(KeyCode::Tab),
        pressed(KeyCode::K),
        pressed(KeyCode::J),
        pressed(KeyCode::Escape),
        pressed(KeyCode::F5),
        pressed(KeyCode::F9),
    );
    let standing = pressed(KeyCode::R);
    let titles = pressed(KeyCode::Y);
    let beyond = pressed(KeyCode::U);
    let body = pressed(KeyCode::O);
    if inv {
        toggle(world, "inventory", json!({"owner": play::PILOT_NAME}));
    }
    if sheet {
        toggle(world, "skills", json!({}));
    }
    if journal {
        toggle(world, "journal", json!({}));
    }
    if standing {
        toggle(world, crate::standing::STANDING_SCREEN, json!({}));
    }
    if titles {
        toggle(world, crate::titles::SCREEN, json!({}));
    }
    if beyond {
        toggle(world, crate::beyond::SCREEN, json!({}));
    }
    if body {
        toggle(world, crate::body::SCREEN, json!({}));
    }
    if pause && !menu_open(world) {
        let _ = screens::show(world, "pause", &json!({}));
    }
    if quick
        && !menu_open(world)
        && let Err(e) = saves::write(world, "quicksave")
    {
        tracing::warn!("quicksave: {e}");
    }
    if quickload && saves::exists(world, "quicksave") {
        screens::hide_all(world, &["rpg_hud"], true);
        if let Err(e) = saves::load(world, "quicksave") {
            tracing::warn!("quickload: {e}");
        }
    }
}

/// Game time stops while a menu is open in play, and the mouse is free (`Last`, after the
/// movement module captures it). Not in a film (`rpg --film`): its talks play out with the
/// world going on round them, as they are watched, not read.
pub fn menu_pause(world: &mut World) {
    let playing = *world.resource::<Phase>() == Phase::Play;
    let filming = world.contains_resource::<crate::film::FilmRun>();
    let open = playing && !filming && menu_open(world);
    let resume = world.resource::<MenuPause>().resume;
    if open {
        if resume.is_none() {
            let scale = world.resource::<Time>().base_scale();
            if scale > 0.0 {
                world.resource_mut::<MenuPause>().resume = Some(scale);
                world.resource_mut::<Time>().set_base_scale(0.0);
            }
        }
        world.resource_mut::<Play>().captured = false;
        if let Some(mut w) = world.get_resource_mut::<Window>()
            && w.cursor_mode != CursorMode::Normal
        {
            w.cursor_mode = CursorMode::Normal;
        }
    } else if let Some(scale) = resume {
        world.resource_mut::<MenuPause>().resume = None;
        // The pause menu stops time too and gives it back when it closes; whichever closes
        // last restores it.
        let paused_by_menu = world
            .get_resource::<engine_ui::menus::PauseState>()
            .is_some_and(|s| s.resume_scale.is_some());
        if !paused_by_menu {
            world.resource_mut::<Time>().set_base_scale(scale);
        }
    } else if !playing && world.resource::<Time>().base_scale() == 0.0 {
        world.resource_mut::<Time>().set_base_scale(1.0);
    }
}

/// The title's view `t` seconds in: swinging slowly to and fro over the yard.
fn title_view(site: &Site, t: f32) -> Transform {
    let a = 0.85 + (t * 0.02).sin() * 0.3;
    let r = 23.0;
    let eye = DVec3::new(-4.0 + a.cos() as f64 * r, 6.5, -4.0 + a.sin() as f64 * r);
    Transform::from_translation(site.at(eye))
        .looking_at(site.at(DVec3::new(-2.0, 1.4, -6.0)), Vec3::Y)
}

/// The title camera drifts slowly round the yard (`Update`).
pub fn title_camera(
    time: Res<Time>,
    site: Res<Site>,
    mut q: Query<(&mut Transform, &mut TitleCamera)>,
) {
    for (mut t, mut cam) in &mut q {
        cam.t += time.real_delta_secs();
        *t = title_view(&site, cam.t);
    }
}

/// While a person is being made: a camera in front of them at chest height (`Update`).
pub fn create_camera(world: &mut World) {
    if *world.resource::<Phase>() != Phase::Create {
        return;
    }
    let Some(h) = hero(world) else { return };
    let Some(ht) = world.get::<GlobalTransform>(h).map(|g| g.to_transform()) else {
        return;
    };
    let forward = facing(world, h);
    let right = forward.cross(Vec3::Y);
    // The person sits right of middle, the panels on either side.
    let target = ht.translation + DVec3::Y * 0.15 + (right * 0.25).as_dvec3();
    let eye =
        ht.translation + (forward * 3.2).as_dvec3() + DVec3::Y * 0.55 + (right * 0.25).as_dvec3();
    let want = Transform::from_translation(eye).looking_at(target, Vec3::Y);
    let mut q = world.query_filtered::<&mut Transform, With<CreateCamera>>();
    if let Some(mut t) = q.iter_mut(world).next() {
        *t = want;
        return;
    }
    let mut camera = Camera::perspective(34.0);
    camera.order = 20;
    world.spawn((Name::new("Creation camera"), camera, want, CreateCamera));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Off the Valley the places written in the Valley's coordinates follow the farm (the
    /// tavern's place is where `--yard` builds the tavern), once however often it runs; rooms
    /// and the Valley itself are left alone.
    #[test]
    fn the_story_places_follow_the_farm_off_the_valley() {
        use engine_script::quest_world::{PlaceDef, StoryWorld};
        let story = || {
            let mut s = StoryWorld::default();
            s.places = vec![
                PlaceDef {
                    id: "tavern".into(),
                    at: json!([75.0, 2.5, 70.0]),
                    radius: 10.0,
                    ..Default::default()
                },
                PlaceDef {
                    id: "tavern.common".into(),
                    ..Default::default()
                },
            ];
            s
        };
        let at = |w: &World, id: &str| w.resource::<StoryWorld>().place(id).unwrap().at.clone();
        let mut world = World::new();
        world.insert_resource(Site::ALONE);
        world.insert_resource(story());
        places_follow_the_site(&mut world);
        places_follow_the_site(&mut world);
        let tavern = Site::ALONE.at(crate::tavern::TAVERN);
        assert_eq!(at(&world, "tavern"), json!([tavern.x, 2.5, tavern.z]));
        assert_eq!(at(&world, "tavern.common"), Value::Null);
        // The files read again: moved again.
        world.insert_resource(story());
        places_follow_the_site(&mut world);
        assert_eq!(at(&world, "tavern"), json!([tavern.x, 2.5, tavern.z]));

        let mut world = World::new();
        world.insert_resource(Site::VALLEY);
        world.insert_resource(story());
        places_follow_the_site(&mut world);
        assert_eq!(at(&world, "tavern"), json!([75.0, 2.5, 70.0]));
    }

    #[test]
    fn a_quest_is_found_in_what_the_story_lists() {
        let all = json!([{"id": "board_and_bed"}, {"id": "valley_dawn"}]);
        assert!(find_quest(&all, "valley_dawn").is_some());
        assert!(find_quest(&json!({"quests": [{"id": "x"}]}), "x").is_some());
        assert!(find_quest(&all, "rat_in_the_cellar").is_none());
    }

    #[test]
    fn an_origin_whose_opening_isnt_written_yet_starts_the_stand_in() {
        let mut world = World::new();
        world.insert_resource(RpgRecords::base());
        assert_eq!(
            RpgRecords::base().origins["valley_hand"].quest.as_deref(),
            Some("valley_dawn"),
            "the Valley hand's own opening"
        );
        // No story module here, so no quest of that id: the stand-in.
        assert_eq!(opening_quest(&mut world, "valley_hand"), FIRST_QUEST);
        assert_eq!(opening_quest(&mut world, "lamplighter"), FIRST_QUEST);
    }

    #[test]
    fn the_valley_hand_begins_outside_the_fold_before_light() {
        let mut world = World::new();
        world.insert_resource(RpgRecords::base());
        world.insert_resource(Site::VALLEY);
        world.insert_resource(engine::world::GameClock::at(0, 8.5));
        world.insert_resource(Draft::default());
        let hero = world
            .spawn((
                Transform::from_translation(Site::VALLEY.at(SPAWN)),
                GlobalTransform::default(),
            ))
            .id();
        origin_start(&mut world, hero);
        let hour = world.resource::<engine::world::GameClock>().hour();
        assert!((hour - 5.6).abs() < 1e-6, "before light: {hour}");
        let (gate, inward) = crate::sheepfold::outside_gate(Site::VALLEY);
        let t = world.get::<Transform>(hero).unwrap();
        assert!((t.translation - (gate + DVec3::Y * 0.95)).length() < 1e-6);
        assert!(
            (t.rotation * Vec3::NEG_Z).dot(inward) > 0.99,
            "looking into the fold"
        );
        // The fold's gate is 3 m off its west wall, toward the yard.
        let fold = Site::VALLEY.at(crate::sheepfold::FOLD);
        assert!((fold.x - gate.x - 10.0).abs() < 1e-9 && (fold.z - gate.z).abs() < 1e-9);
        // The hostel child begins at first bell on the rest day (the game's seventh).
        world.insert_resource(engine::world::GameClock::at(0, 8.5));
        world.resource_mut::<Draft>().origin = "hostel_child".into();
        origin_start(&mut world, hero);
        let c = *world.resource::<engine::world::GameClock>();
        assert_eq!(c.day(), 6);
        let bell = engine_rpg::calendar::first_bell(c.day_of_year());
        assert!((c.hour() - bell - 0.1).abs() < 0.01, "{} {bell}", c.hour());
        // The pattern tiler at eleven at night.
        world.resource_mut::<Draft>().origin = "pattern_tiler".into();
        origin_start(&mut world, hero);
        assert!((world.resource::<engine::world::GameClock>().hour() - 23.0).abs() < 1e-6);
    }

    /// Every origin begins somewhere the game knows (the fold, a preserve or a story place),
    /// at an hour, and arrives in a way the game builds.
    #[test]
    fn every_origin_has_its_own_way_into_the_valley() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/rpg/scripts/places/valley.places"
        );
        let text: String = std::fs::read_to_string(path)
            .unwrap()
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        let places: Value = serde_json::from_str(&text).unwrap();
        let known = |id: &str| {
            places["places"]
                .as_array()
                .is_some_and(|ps| ps.iter().any(|p| p["id"] == id))
        };
        let records = RpgRecords::base();
        let mut seen = std::collections::HashSet::new();
        for (id, o) in &records.origins {
            let at = o
                .start_at
                .as_deref()
                .unwrap_or_else(|| panic!("{id}: no start"));
            assert!(
                at == crate::sheepfold::FOLD_NAME
                    || crate::rest::PRESERVES.iter().any(|(p, _, _)| *p == at)
                    || known(at),
                "{id} begins at '{at}', which no places file names"
            );
            assert!(
                o.start_hour.is_some()
                    || matches!(o.start_bell.as_deref(), Some("first_bell" | "dusk")),
                "{id}: no hour"
            );
            assert!(
                o.arrive
                    .as_deref()
                    .is_none_or(|a| ["cell", "waylaid", "wolves", "game"].contains(&a)),
                "{id}: arrives {:?}",
                o.arrive
            );
            assert!(
                o.start_day
                    .as_deref()
                    .is_none_or(|d| d == "market" || d == "rest"),
                "{id}"
            );
            assert!(
                !o.why_here.is_empty() && !o.knows.is_empty() && !o.tie.is_empty(),
                "{id}"
            );
            seen.insert(at.to_string());
        }
        assert!(
            seen.len() >= 12,
            "most begin in places of their own: {seen:?}"
        );
    }
}
