//! Crafting and gathering in the Valley (the rules in `engine_rpg::craft`): the stations, the
//! herb patches, bodies to skin, and the craft screen (`rpg_craft`).
//!
//! * **Stations**: the West End smithy's forge (smelter, anvil, grindstone, workbench and
//!   tanning rack: a village forge, Fine at best), the healer's herb table (an alchemist's
//!   bench), the tavern's kitchen hearth (a kitchen) and every other hearth (a fire: Common at
//!   best). Each gets a use point beside the thing it is ("Forge", "Brew", "Cook").
//! * **Herb patches**: woundwort along the farm's front fence (the Valley's hedgerows) and
//!   sneezewort in the meadow west of it (wiki crafting/alchemy.md "Plants and fungi"), each a
//!   clump of flowers from the foliage module that is gone once picked and back in three days.
//! * **Skinning**: a deer, wolf, boar, bear, rabbit or rat that dies lies there to be skinned
//!   with a knife: hide or pelt, meat, fangs, fat (wiki crafting/smithing.md "Leatherwork").
//! * **The craft screen**: the station's crafts as tabs; the recipes it can make (what they
//!   take, what you have, what quality you would get inside the window and at its heart), or
//!   at a bench your ingredients, the mortar (two or three of them and a base) and what they
//!   share; then the heat: put it on (Space), watch the marker climb, take it off inside the
//!   window, at its heart for one quality better (Space again). Too late and it spoils.

use std::collections::HashMap;

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::interact::{Interact, Interactable};
use engine_rpg::craft::{
    self, BASES, Gatherable, KnownEffects, Quality, RecipeDef, Station, Tier, Timing, Yield,
};
use engine_rpg::{Belongings, RpgRecords, Skills};
use engine_ui::color::Color;
use engine_ui::el::El;
use engine_ui::kit::meridian::{self, Colors};
use engine_ui::node::{Node, Screen, Text};
use engine_ui::screens::{self, ScreenRegistry};
use engine_ui::style::{Align, Corners, Fill, Pick, Shadow, Val};
use engine_ui::text::TITLE_FONT;
use engine_ui::widgets;
use serde_json::Value;

use crate::flow::hero;
use crate::stage;

/// The craft screen's key.
pub const CRAFT_SCREEN: &str = "rpg_craft";

// ---------------------------------------------------------------- stations

/// A station the game puts beside a named thing: (its name, the station, the verb).
fn station_for_name(name: &str) -> Option<(Station, &'static str)> {
    let s = match name {
        "westend anvil" => (
            Station::new(
                "The smithy's forge",
                Tier::Public,
                &["smelter", "anvil", "grindstone", "workbench", "rack"],
            ),
            "Forge",
        ),
        "westend vell herb table" => (
            Station::new("The healer's herb table", Tier::Public, &["bench"]),
            "Brew",
        ),
        "tavern kitchen hearth" => (
            Station::new("The tavern's kitchen", Tier::Public, &["kitchen"]),
            "Cook",
        ),
        "farmhouse hearth" => (
            Station::new("The farmhouse hearth", Tier::Field, &["fire"]),
            "Cook",
        ),
        "halfbell hearth" => (
            Station::new("Halfbell's hearth", Tier::Field, &["fire"]),
            "Cook",
        ),
        n if n.starts_with("westend ") && n.ends_with(" hearth") => {
            (Station::new("The hearth", Tier::Field, &["fire"]), "Cook")
        }
        _ => return None,
    };
    Some(s)
}

/// The use point of a station, beside the thing it is.
#[derive(Component, Debug, Clone, Copy)]
pub struct StationOf(pub Entity);

/// Puts the stations beside the forge, the herb table and the hearths once they are built
/// (`Update`, until it has found them).
pub fn place_stations(world: &mut World, mut tries: Local<u32>) {
    if *tries > 600 {
        return;
    }
    *tries += 1;
    if *tries % 30 != 1 {
        return;
    }
    let placed: Vec<Entity> = {
        let mut q = world.query::<&StationOf>();
        q.iter(world).map(|s| s.0).collect()
    };
    let found: Vec<(Entity, String, DVec3)> = {
        let mut q = world.query::<(Entity, &Name, &Transform)>();
        q.iter(world)
            .filter(|(e, n, _)| !placed.contains(e) && station_for_name(n.as_str()).is_some())
            .map(|(e, n, t)| (e, n.as_str().to_string(), t.translation))
            .collect()
    };
    let mut forge = false;
    for (e, name, at) in found {
        let Some((st, verb)) = station_for_name(&name) else {
            continue;
        };
        forge |= name == "westend anvil";
        world.spawn((
            Name::new(format!("{name} station")),
            Transform::from_translation(at + DVec3::Y * 0.35),
            GlobalTransform::from(Transform::from_translation(at + DVec3::Y * 0.35)),
            st,
            Interactable::new(verb).reach(2.2),
            StationOf(e),
        ));
    }
    if forge {
        // Found the village: no need to look again.
        *tries = 601;
    }
}

// ---------------------------------------------------------------- herbs

/// A herb patch's flowers: a clump of the foliage module's plants while there is something
/// to pick.
#[derive(Component, Debug, Clone)]
pub struct HerbLook {
    pub species: &'static str,
    /// On the clump's sizes.
    pub scale: f32,
    pub plants: Vec<Entity>,
}

/// Where a patch's stems stand round its middle (m) and how big each is: a clump that reads
/// from the road, not a lone stem lost in the grass.
const CLUMP: [(f64, f64, f32); 6] = [
    (0.0, 0.0, 1.5),
    (0.32, 0.14, 1.25),
    (-0.27, 0.22, 1.35),
    (0.12, -0.31, 1.2),
    (-0.18, -0.24, 1.3),
    (0.38, -0.12, 1.1),
];

/// Woundwort along the farm's front fence, outside it (the Valley's hedgerows), farm frame.
pub const WOUNDWORT: [[f64; 2]; 9] = [
    [2.7, 14.9],
    [4.5, 14.7],
    [6.3, 15.0],
    [8.6, 14.8],
    [11.2, 15.1],
    [-2.9, 14.8],
    [-5.1, 15.0],
    [-7.8, 14.7],
    [-10.6, 15.0],
];

/// Sneezewort in the meadow west of the farm, farm frame.
pub const SNEEZEWORT: [[f64; 2]; 7] = [
    [-19.5, -4.0],
    [-21.8, -1.2],
    [-20.4, 2.6],
    [-23.6, 4.4],
    [-24.8, -3.1],
    [-22.2, 7.6],
    [-26.5, 1.0],
];

/// The foliage plant a herb patch shows where the foliage library has no species of the
/// herb's name: the meadow's wildflowers.
const HERB_LOOK: &str = "wildflowers";

/// Whether the foliage library is up with the herbs' look.
fn herbs_ready(world: &World) -> bool {
    world
        .get_resource::<engine_foliage::PlantLibrary>()
        .is_some_and(|lib| lib.id(HERB_LOOK).is_some())
}

/// The Valley's herb patches (`Update`, once the foliage library is up).
pub fn plant_herbs(world: &mut World, mut done: Local<bool>) {
    if *done || !herbs_ready(world) {
        return;
    }
    *done = true;
    let site = *world.resource::<stage::Site>();
    // The foliage module's own species for each herb (on the meadow's atlas): woundwort's
    // magenta spikes stand 65 cm, sneezewort's white buttons 55 cm and hide in tall grass,
    // so a little bigger.
    for (name, item, spots, days, scale) in [
        ("woundwort", "woundwort", &WOUNDWORT[..], 3.0, 0.8),
        ("sneezewort", "sneezewort", &SNEEZEWORT[..], 3.0, 0.92),
    ] {
        let own = world
            .get_resource::<engine_foliage::PlantLibrary>()
            .is_some_and(|lib| lib.id(name).is_some());
        let (species, scale) = if own { (name, scale) } else { (HERB_LOOK, 1.0) };
        for (i, [x, z]) in spots.iter().enumerate() {
            let at = site.at(DVec3::new(*x, 0.0, *z));
            let at = world
                .get_resource::<engine::world::Ground>()
                .and_then(|g| g.height(at + DVec3::Y * 2.0))
                .map_or(at, |y| DVec3::new(at.x, y, at.z));
            let id = format!("{name} patch {i}");
            world.spawn((
                Name::new(id.clone()),
                Transform::from_translation(at + DVec3::Y * 0.25),
                GlobalTransform::from(Transform::from_translation(at + DVec3::Y * 0.25)),
                Gatherable::herb(name, item, 2, 3, days),
                Interactable::new(format!("Pick {name}")).reach(1.8),
                HerbLook {
                    species,
                    scale,
                    plants: Vec::new(),
                },
                stage::stage_id(&id),
                engine::world::Saved,
            ));
        }
    }
}

/// A herb patch shows its flowers while there is something to pick (`Update`).
pub fn herb_looks(world: &mut World, mut every: Local<u32>) {
    *every += 1;
    if *every % 20 != 1 {
        return;
    }
    let now = engine_rpg::reputation::game_hours(world);
    let patches: Vec<(Entity, HerbLook, bool, DVec3)> = {
        let mut q = world.query::<(Entity, &HerbLook, &Gatherable, &Transform)>();
        q.iter(world)
            .map(|(e, l, g, t)| (e, l.clone(), g.ready(now), t.translation))
            .collect()
    };
    for (e, look, ready, at) in patches {
        match (ready, look.plants.is_empty()) {
            (true, true) => {
                let foot = at - DVec3::Y * 0.25;
                // Each patch turns its clump its own way (by where it is, the same every run).
                let turn = ((at.x * 1.618 + at.z * 2.399) * 7.0).rem_euclid(std::f64::consts::TAU);
                let (sin, cos) = turn.sin_cos();
                let mut plants = Vec::new();
                for (dx, dz, size) in CLUMP {
                    let p = foot + DVec3::new(dx * cos - dz * sin, 0.0, dx * sin + dz * cos);
                    let p = world
                        .get_resource::<engine::world::Ground>()
                        .and_then(|g| g.height(p + DVec3::Y * 2.0))
                        .map_or(p, |y| DVec3::new(p.x, y, p.z));
                    let out = engine::core::registry::call_api(
                        world,
                        "foliage.plant",
                        serde_json::json!({"species": look.species, "at": [p.x, p.y, p.z],
                                           "size": size * look.scale}),
                    );
                    plants.extend(
                        out.ok()
                            .and_then(|v| v["id"].as_u64())
                            .and_then(Entity::try_from_bits),
                    );
                }
                if let Some(mut l) = world.get_mut::<HerbLook>(e) {
                    l.plants = plants;
                }
            }
            (false, false) => {
                for p in look.plants {
                    if world.get_entity(p).is_ok() {
                        world.despawn(p);
                    }
                }
                if let Some(mut l) = world.get_mut::<HerbLook>(e) {
                    l.plants.clear();
                }
            }
            _ => {}
        }
        if let Some(mut i) = world.get_mut::<Interactable>(e)
            && i.enabled != ready
        {
            i.enabled = ready;
        }
    }
}

// ---------------------------------------------------------------- skinning

/// What a body of a kind gives to the knife.
fn remains(species: engine_npc::wildlife::Species, male: bool) -> Vec<Yield> {
    use engine_npc::wildlife::Species as S;
    let y = |item: &str, min: u32, max: u32| Yield {
        item: item.into(),
        min,
        max,
    };
    match species {
        S::Deer => {
            let mut v = vec![y("deer_hide", 1, 1), y("venison", 2, 3)];
            if male {
                v.push(y("antler", 1, 2));
            }
            v
        }
        S::Wolf => vec![y("wolf_pelt", 1, 1), y("wolf_fangs", 1, 2)],
        S::Boar => vec![y("boar_hide", 1, 1), y("boar_meat", 2, 3)],
        S::Bear => vec![y("bear_pelt", 1, 1), y("bear_fat", 1, 2)],
        S::Rabbit => vec![y("rabbit_pelt", 1, 1), y("rabbit_meat", 1, 1)],
        S::Rat => vec![y("rat_tail", 1, 1)],
        _ => Vec::new(),
    }
}

/// An animal that dies lies there to be skinned (`Update`).
pub fn skin_the_dead(world: &mut World, mut cursor: Local<MessageCursor<engine::world::Died>>) {
    let died: Vec<(Entity, Option<Entity>, DVec3)> =
        match world.get_resource::<Messages<engine::world::Died>>() {
            Some(m) => cursor
                .read(m)
                .map(|d| (d.entity, d.killer, d.point))
                .collect(),
            None => return,
        };
    let me = hero(world);
    for (e, killer, point) in died {
        let Some(a) = world.get::<engine_npc::wildlife::Animal>(e).cloned() else {
            continue;
        };
        // Game the player killed in a preserve is poached: its skins are the owner's.
        let at = world.get::<Transform>(e).map_or(point, |t| t.translation);
        let poached = match (me, killer) {
            (Some(h), Some(k)) if h == k => crate::rest::preserve_at(world, at).and_then(|id| {
                engine_rpg::hunting::poached(
                    world.resource::<engine_rpg::RpgRecords>(),
                    id,
                    a.species.name(),
                    h,
                )
            }),
            _ => None,
        };
        let owner = poached.as_ref().map(|(o, _)| o.clone());
        if let Some((_, ev)) = poached {
            world.resource_mut::<engine_rpg::RpgEvents>().push(ev);
        }
        let yields = remains(a.species, a.male);
        if yields.is_empty() {
            continue;
        }
        let name = format!("the {}", a.species.name());
        // Graded by how it died (one clean blow keeps a perfect pelt), and it rots from now.
        let (quality, keep, why) = engine_rpg::hunting::grade(
            world.get::<engine_rpg::hunting::Wounds>(e),
            crate::hunt::size_of(a.species),
        );
        let now = engine_rpg::reputation::game_hours(world);
        world.entity_mut(e).insert((
            Gatherable {
                verb: "Skin".into(),
                name: name.clone(),
                yields,
                skill: None,
                regrow_days: 0.0,
                tool: Some("knife".into()),
                quality: Some(quality),
                keep,
                why: why.into(),
                died_h: Some(now),
                owner,
                ..Default::default()
            },
            Interactable::new(format!("Skin {name}")).reach(2.4),
        ));
    }
}

// ---------------------------------------------------------------- using them

/// E at a station opens the craft screen; at a herb patch or a body, takes from it (`Update`).
pub fn use_crafting(world: &mut World, mut seen: Local<MessageCursor<Interact>>) {
    let msgs: Vec<Interact> = match world.get_resource::<Messages<Interact>>() {
        Some(m) => seen.read(m).cloned().collect(),
        None => return,
    };
    let Some(h) = hero(world) else { return };
    for m in msgs {
        if m.actor != h {
            continue;
        }
        // The enchanter's bench has its own screen (enchanter.rs).
        if world
            .get::<Station>(m.target)
            .is_some_and(|s| s.kinds.iter().any(|k| k != "enchanting"))
        {
            if let Err(e) = open(world, m.target) {
                tracing::warn!("craft screen: {e}");
            }
        } else if world.get::<Gatherable>(m.target).is_some() {
            pick(world, h, m.target);
        }
    }
}

/// Takes from a gatherable; a toast says why not.
pub fn pick(world: &mut World, h: Entity, target: Entity) {
    // A kill is skinned on the knees, then the hide taken up (hunt.rs's cues).
    let skinning = world
        .get::<Interactable>(target)
        .is_some_and(|i| i.verb.starts_with("Skin "));
    // A seam is mined in swings of the pick (delve.rs's cues).
    let mining = world
        .get::<Interactable>(target)
        .is_some_and(|i| i.verb.starts_with("Mine"));
    let took = craft::gather(world, h, target);
    if took.is_ok() && skinning {
        crate::hunt::start_skinning(world);
    }
    if took.is_ok() && mining {
        crate::delve::start_mining(world, target);
    }
    if let Err(why) = took {
        engine_ui::toast::notify(
            world,
            engine_ui::toast::ToastKind::Bad,
            "herb",
            "",
            &why,
            2.4,
        );
    }
    if world
        .get::<Gatherable>(target)
        .is_some_and(|g| g.regrow_days <= 0.0 && g.taken_h.is_some())
        && let Some(mut i) = world.get_mut::<Interactable>(target)
    {
        i.enabled = false;
    }
}

// ---------------------------------------------------------------- the screen's state

/// The craft screen's state while it is open.
#[derive(Resource, Debug, Clone)]
pub struct Crafting {
    pub station: Entity,
    pub def: Station,
    /// The tabs: crafts, alchemy's brewing and its bench recipes.
    pub tabs: Vec<Tab>,
    pub tab: usize,
    /// The row chosen in the list.
    pub sel: usize,
    /// At a bench: the ingredients in the mortar (two or three).
    pub mortar: Vec<String>,
    /// Index into [`BASES`].
    pub base: usize,
    /// Where on the heat the thing is, 0..1, while it is on.
    pub heat: Option<f32>,
    /// Where it came off last time, for its tick.
    pub last: Option<f32>,
    pub said: String,
    /// -1 bad, 0 plain, 1 good, 2 great.
    pub tone: i8,
    /// Held still (for the tour's pictures).
    pub still: bool,
    pub nodes: HashMap<String, Entity>,
    /// Build the screen again (the list or the mortar changed).
    pub dirty: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Brew,
    Recipes(&'static str),
}

impl Tab {
    fn label(self) -> &'static str {
        match self {
            Tab::Brew => "Brewing",
            Tab::Recipes("alchemy") => "Bench recipes",
            Tab::Recipes("smithing") => "Smithing",
            Tab::Recipes("leatherwork") => "Leatherwork",
            Tab::Recipes("cooking") => "Cooking",
            Tab::Recipes("tinkering") => "Tinkering",
            Tab::Recipes(_) => "Making",
        }
    }
}

fn tabs_of(st: &Station) -> Vec<Tab> {
    let mut out = Vec::new();
    for c in st.crafts() {
        if c == "alchemy" {
            out.push(Tab::Brew);
        }
        out.push(Tab::Recipes(c));
    }
    out
}

/// Opens the craft screen at `station` (an entity with a [`Station`]).
pub fn open(world: &mut World, station: Entity) -> Result<(), String> {
    let def = world
        .get::<Station>(station)
        .cloned()
        .ok_or("no station there")?;
    let tabs = tabs_of(&def);
    world.insert_resource(Crafting {
        station,
        def,
        tabs,
        tab: 0,
        sel: 0,
        mortar: Vec::new(),
        base: 0,
        heat: None,
        last: None,
        said: "Choose what to make, then put it on the heat.".into(),
        tone: 0,
        still: false,
        nodes: HashMap::new(),
        dirty: false,
    });
    show(world)
}

fn show(world: &mut World) -> Result<(), String> {
    if let Some(e) = screens::find_screen(world, CRAFT_SCREEN) {
        screens::close_screen(world, e, true);
    }
    screens::show(world, CRAFT_SCREEN, &serde_json::json!({})).map(|_| ())
}

/// The recipes of a tab at the station, those you can make first.
pub(crate) fn recipes_of(world: &World, h: Entity, c: &Crafting) -> Vec<RecipeDef> {
    let Some(Tab::Recipes(craft_name)) = c.tabs.get(c.tab).copied() else {
        return Vec::new();
    };
    let records = world.resource::<RpgRecords>();
    let mut list: Vec<(bool, engine_rpg::Rank, String, RecipeDef)> = records
        .recipes
        .values()
        .filter(|r| r.craft == craft_name && c.def.offers(&r.station))
        .filter(|r| craft_name != "alchemy" || r.exact)
        .map(|r| {
            let can = craft::why_not(world, h, r, Some(&c.def), 1).is_none();
            (!can, r.needs(), r.name.clone(), r.clone())
        })
        .collect();
    list.sort_by(|a, b| (a.0, a.1, &a.2).cmp(&(b.0, b.1, &b.2)));
    list.into_iter().map(|x| x.3).collect()
}

/// The ingredients carried, for the mortar: (id, count).
fn ingredients_of(world: &World, h: Entity) -> Vec<(String, u32)> {
    let records = world.resource::<RpgRecords>();
    let Some(bag) = world.get::<Belongings>(h) else {
        return Vec::new();
    };
    let mut out: Vec<(String, u32)> = Vec::new();
    for s in &bag.stacks {
        if s.worn.is_some()
            || records
                .items
                .get(&s.item)
                .is_none_or(|d| d.effects.is_empty())
        {
            continue;
        }
        // Brews are made, not ground.
        if s.item.starts_with("brew_") {
            continue;
        }
        match out.iter_mut().find(|(i, _)| *i == s.item) {
            Some(x) => x.1 += s.count,
            None => out.push((s.item.clone(), s.count)),
        }
    }
    out.sort_by(|a, b| {
        let n = |id: &str| {
            records
                .items
                .get(id)
                .map_or(String::new(), |d| d.name.clone())
        };
        n(&a.0).cmp(&n(&b.0))
    });
    out
}

/// How fast the heat climbs: a full bar in this many seconds.
fn heat_secs(tab: Tab) -> f32 {
    match tab {
        Tab::Recipes("smithing") => 2.6,
        Tab::Recipes("cooking") => 3.6,
        _ => 3.1,
    }
}

/// The window on the heat for what is chosen.
fn window_now(world: &World, h: Entity, c: &Crafting) -> (f32, f32) {
    let skills = world.get::<Skills>(h);
    match c.tabs.get(c.tab).copied() {
        Some(Tab::Recipes(_)) => {
            let list = recipes_of(world, h, c);
            list.get(c.sel).map_or((0.56, 0.78), |r| {
                craft::window(
                    r.needs(),
                    skills.map_or(0, |s| s.level(craft::craft_skill(&r.craft))),
                )
            })
        }
        _ => craft::window(
            engine_rpg::Rank::Novice,
            skills.map_or(0, |s| s.level("alchemy")),
        ),
    }
}

// ---------------------------------------------------------------- drawing

fn quality_color(q: Quality) -> Color {
    match q {
        Quality::Common => Colors::text(),
        Quality::Fine => engine_ui::gilt::gold_light(),
        Quality::Masterwork => Color::hex(0xffdf8a),
    }
}

fn display(text: impl Into<String>, size: f32, color: Color) -> El {
    El::text(text)
        .text_style(|t| t.bold().nowrap().shadow())
        .with_style(move |s| s.font_size(size).font_family(TITLE_FONT).color(color))
        .pick_ignore()
}

fn small(text: impl Into<String>, size: f32, color: Color) -> El {
    El::text(text)
        .with_style(move |s| s.font_size(size).color(color))
        .pick_ignore()
}

fn line(text: impl Into<String>, size: f32, color: Color) -> El {
    El::text(text)
        .text_style(|t| t.nowrap())
        .with_style(move |s| s.font_size(size).color(color))
        .pick_ignore()
}

fn heading(text: &str) -> El {
    El::text(text.to_uppercase())
        .class("m_label")
        .text_style(|t| t.nowrap().bold())
        .with_style(|s| s.font_size(13.0).margin([12.0, 0.0, 6.0, 0.0]))
        .pick_ignore()
}

fn item_name(records: &RpgRecords, id: &str) -> String {
    records
        .items
        .get(id)
        .map_or_else(|| id.to_string(), |d| d.name.clone())
}

fn icon_of(records: &RpgRecords, id: &str) -> &'static str {
    records
        .items
        .get(id)
        .map_or("backpack", crate::mirror::icon_for)
}

/// One row of the list: icon, name, a note under it, something on the right.
fn list_row(i: usize, sel: bool, icon: &str, name: &str, note: &str, right: &str, dim: bool) -> El {
    let (main, sub) = if dim {
        (Colors::text_faint(), Colors::text_faint())
    } else {
        (Colors::text(), Colors::text_dim())
    };
    El::new()
        .class("list_item")
        .selected(sel)
        .on_click(format!("craft.pick:{i}"))
        .with_style(|s| {
            s.width(424.0)
                .padding([6.0, 10.0])
                .gap(10.0)
                .align_items(Align::Center)
        })
        .child(
            El::icon(icon)
                .with_style(|s| s.size(30.0, 30.0))
                .pick_ignore(),
        )
        .child(
            El::new()
                .class("col")
                .with_style(|s| s.gap(1.0).width(290.0).pick(Pick::Ignore))
                .child(
                    El::text(name)
                        .text_style(|t| t.semibold().nowrap())
                        .with_style(move |s| s.font_size(17.0).color(main))
                        .pick_ignore(),
                )
                .child(line(note, 13.0, sub)),
        )
        .child(line(right, 13.0, sub))
}

fn recipe_note(records: &RpgRecords, r: &RecipeDef) -> String {
    r.inputs
        .iter()
        .map(|i| {
            if i.count > 1 {
                format!("{} {}", i.count, i.label(records))
            } else {
                i.label(records)
            }
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

fn hours_text(h: f32) -> String {
    if h < 0.99 {
        format!("{:.0} minutes", h * 60.0)
    } else if (h - 1.0).abs() < 0.01 {
        "an hour".into()
    } else {
        format!("{h:.0} hours")
    }
}

fn forecast_rows(inside: Quality, heart: Quality) -> El {
    El::new()
        .class("col")
        .with_style(|s| s.gap(4.0))
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(8.0))
                .child(line("Inside the window:", 16.0, Colors::text_dim()))
                .child(line(inside.name(), 16.0, quality_color(inside))),
        )
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(8.0))
                .child(line("Taken off at its heart:", 16.0, Colors::text_dim()))
                .child(line(heart.name(), 16.0, quality_color(heart))),
        )
}

/// The left list and the middle detail for a recipes tab.
fn recipes_panels(world: &World, h: Entity, c: &Crafting) -> (El, El) {
    let records = world.resource::<RpgRecords>();
    let list = recipes_of(world, h, c);
    let mut left = meridian::plate()
        .class("col")
        .with_style(|s| s.width(470.0).padding([18.0, 22.0]).gap(2.0))
        .child(heading("What you can make here"));
    let shown = 11usize;
    let start = c
        .sel
        .saturating_sub(shown / 2)
        .min(list.len().saturating_sub(shown));
    for (i, r) in list.iter().enumerate().skip(start).take(shown) {
        let can = craft::why_not(world, h, r, Some(&c.def), 1).is_none();
        left = left.child(list_row(
            i,
            i == c.sel,
            icon_of(records, &r.output),
            &item_name(records, &r.output),
            &recipe_note(records, r),
            &r.rank,
            !can,
        ));
    }
    if list.is_empty() {
        left = left.child(small("Nothing to make here.", 15.0, Colors::text_dim()));
    }
    let mut mid = meridian::plate()
        .class("col")
        .with_style(|s| s.width(560.0).padding([18.0, 24.0]).gap(2.0));
    let Some(r) = list.get(c.sel) else {
        return (left, mid);
    };
    let bag = world.get::<Belongings>(h).cloned().unwrap_or_default();
    let skills = world.get::<Skills>(h);
    let rank = craft::rank_in(skills, &r.craft);
    let def = records.items.get(&r.output);
    let count = if r.count > 1 {
        format!(" ×{}", r.count)
    } else {
        String::new()
    };
    mid = mid
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(12.0).align_items(Align::Center))
                .child(
                    El::icon(icon_of(records, &r.output))
                        .with_style(|s| s.size(46.0, 46.0))
                        .pick_ignore(),
                )
                .child(display(
                    format!("{}{count}", item_name(records, &r.output)),
                    30.0,
                    Colors::text(),
                )),
        )
        .child(line(
            format!(
                "{}  ·  {} and up  ·  {} at the {}",
                capital(&r.craft),
                r.rank,
                hours_text(r.hours),
                craft::station_word(&r.station)
            ),
            15.0,
            Colors::text_dim(),
        ));
    if let Some(d) = def
        && !d.effect.is_empty()
    {
        mid = mid.child(small(d.effect.clone(), 15.0, Colors::text_dim()));
    }
    mid = mid.child(heading("It takes"));
    for i in &r.inputs {
        let have: u32 = bag
            .stacks
            .iter()
            .filter(|s| s.worn.is_none() && i.accepts(records, &s.item))
            .map(|s| s.count)
            .sum();
        let enough = have >= i.count.max(1);
        mid = mid.child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(10.0).align_items(Align::Center))
                .child(line(
                    format!("{} × {}", i.count.max(1), i.label(records)),
                    17.0,
                    Colors::text(),
                ))
                .child(line(
                    format!("you have {have}"),
                    14.0,
                    if enough {
                        Colors::good()
                    } else {
                        Colors::bad()
                    },
                )),
        );
    }
    let masterpiece =
        r.craft == "smithing" && skills.is_some_and(|k| k.has_perk("smithing", "masterpiece"));
    let (inside, heart) = craft::forecast(&r.craft, rank, c.def.tier, masterpiece, false);
    mid = mid.child(heading(&format!(
        "Quality  ·  your {} is {}",
        capital(craft::craft_skill(&r.craft)),
        rank.name()
    )));
    mid = mid.child(forecast_rows(inside, heart));
    if let Some(why) = craft::why_not(world, h, r, Some(&c.def), 1) {
        mid = mid.child(
            El::text(why)
                .text_style(|t| t.semibold().nowrap())
                .with_style(|s| {
                    s.font_size(17.0)
                        .color(Colors::bad())
                        .margin([12.0, 0.0, 0.0, 0.0])
                })
                .pick_ignore(),
        );
    }
    (left, mid)
}

fn effect_chip(text: &str, known: bool, strong: bool) -> El {
    let color = if !known {
        Colors::text_faint()
    } else if strong {
        Color::hex(0xffdf8a)
    } else {
        engine_ui::gilt::gold_light()
    };
    // Gilt: an angular tag in a fine gold edge on umber.
    El::new()
        .with_style(move |s| {
            s.padding([3.0, 10.0])
                .radius(Corners::all(2.0))
                .border(1.0, color.with_alpha(0.8))
                .background(Color::hex(0x35270f).with_alpha(0.75))
        })
        .child(line(text, 15.0, color))
}

/// The left list (ingredients) and the middle (mortar, base, what they share) at a bench.
fn brew_panels(world: &World, h: Entity, c: &Crafting) -> (El, El) {
    let records = world.resource::<RpgRecords>();
    let known = world.get::<KnownEffects>(h);
    let skills = world.get::<Skills>(h);
    let rank = craft::rank_in(skills, "alchemy");
    let list = ingredients_of(world, h);
    let mut left = meridian::plate()
        .class("col")
        .with_style(|s| s.width(470.0).padding([18.0, 22.0]).gap(2.0))
        .child(heading("Your ingredients"));
    let shown = 11usize;
    let start = c
        .sel
        .saturating_sub(shown / 2)
        .min(list.len().saturating_sub(shown));
    for (i, (id, n)) in list.iter().enumerate().skip(start).take(shown) {
        let def = &records.items[id];
        let k = craft::known_count(known, rank, id, def.effects.len());
        let fx: Vec<String> = def
            .effects
            .iter()
            .enumerate()
            .map(|(j, e)| if j < k { e.clone() } else { "?".into() })
            .collect();
        let inside = c.mortar.contains(id);
        left = left.child(list_row(
            i,
            i == c.sel,
            if inside { "ui_check" } else { "herb" },
            &format!("{} ×{n}", def.name),
            &fx.join(" · "),
            if inside { "in the mortar" } else { "" },
            false,
        ));
    }
    if list.is_empty() {
        left = left.child(small(
            "You carry nothing to brew with. Herbs grow by the hedgerows; the healer sells \
             what the Valley doesn't grow.",
            15.0,
            Colors::text_dim(),
        ));
    }
    let base = BASES[c.base.min(BASES.len() - 1)];
    let mut mid = meridian::plate()
        .class("col")
        .with_style(|s| s.width(560.0).padding([18.0, 24.0]).gap(2.0))
        .child(display("The mortar", 30.0, Colors::text()))
        .child(line(
            format!(
                "Two or three ingredients, and a base: {}",
                craft::base_name(base)
            ),
            15.0,
            Colors::text_dim(),
        ));
    let mut slots = El::new()
        .class("row")
        .with_style(|s| s.gap(10.0).margin([10.0, 0.0, 4.0, 0.0]));
    for k in 0..3 {
        let (text, color) = match c.mortar.get(k) {
            Some(id) => (item_name(records, id), Colors::text()),
            None => ("empty".to_string(), Colors::text_faint()),
        };
        slots = slots.child(
            El::new()
                .with_style(move |s| {
                    s.width(160.0)
                        .height(54.0)
                        .center()
                        .radius(Corners::all(27.0))
                        .border(1.5, Colors::line_strong())
                        .background(Color::hexa(0x0000004a))
                })
                .child(line(text, 16.0, color)),
        );
    }
    mid = mid.child(slots);
    let b = if c.mortar.len() >= 2 {
        Some(craft::brew_of(records, &c.mortar, base, rank, 0.0))
    } else {
        None
    };
    mid = mid.child(heading("They share"));
    match &b {
        None => {
            mid = mid.child(small(
                "Put two or three in the mortar to see what they share.",
                15.0,
                Colors::text_dim(),
            ))
        }
        Some(Err(why)) => mid = mid.child(small(why.clone(), 16.0, Colors::bad())),
        Some(Ok(brew)) => {
            let mut chips = El::new().class("row").with_style(|s| s.gap(8.0));
            for (e, n) in &brew.shared {
                // You know an effect they share if you know it in one of them.
                let seen = c.mortar.iter().any(|id| {
                    let d = &records.items[id];
                    let k = craft::known_count(known, rank, id, d.effects.len());
                    d.effects.iter().take(k).any(|x| x == e)
                });
                let text = if seen {
                    format!("{e} ×{n}")
                } else {
                    "something you don't know yet".into()
                };
                chips = chips.child(effect_chip(&text, seen, *n >= 3));
            }
            mid = mid.child(chips);
            mid = mid.child(heading("It will make"));
            let (name, color) = if brew.wild {
                ("A wild brew: they clash".to_string(), Color::hex(0xe5926a))
            } else {
                (item_name(records, &brew.item), Colors::text())
            };
            mid = mid.child(
                El::new()
                    .class("row")
                    .with_style(|s| s.gap(10.0).align_items(Align::Center))
                    .child(
                        El::icon(if brew.wild {
                            "elixir"
                        } else {
                            icon_of(records, &brew.item)
                        })
                        .with_style(|s| s.size(34.0, 34.0))
                        .pick_ignore(),
                    )
                    .child(display(name, 24.0, color)),
            );
            if let Some(d) = records.items.get(&brew.item)
                && !brew.wild
                && !d.effect.is_empty()
            {
                mid = mid.child(small(d.effect.clone(), 15.0, Colors::text_dim()));
            }
        }
    }
    let rare = c
        .mortar
        .iter()
        .any(|i| records.items.get(i).is_some_and(|d| d.value_chits >= 10));
    let (mut inside, mut heart) = craft::forecast("alchemy", rank, c.def.tier, false, rare);
    if let Some(Ok(brew)) = &b
        && brew.shared.first().is_some_and(|(_, n)| *n >= 3)
    {
        inside = inside.step(1).min(c.def.tier.cap());
        heart = heart.step(1).min(c.def.tier.cap());
    }
    mid = mid
        .child(heading(&format!(
            "Quality  ·  your Alchemy is {}",
            rank.name()
        )))
        .child(forecast_rows(inside, heart));
    (left, mid)
}

/// Width of the heat's bar, px.
const HEAT_W: f32 = 1000.0;

/// The heat: the bar, the window on it, its heart, the marker and where it came off.
fn heat_panel(win: (f32, f32), c: &Crafting) -> El {
    let (lo, hi) = win;
    let mid = (lo + hi) * 0.5;
    let band = (hi - lo) * craft::CENTRE_SHARE;
    let track = El::new()
        .id("heat_track")
        .with_style(|s| {
            // A narrow iron channel in a fine gold edge, the embers brightening along it.
            s.at(0.0, 8.0)
                .size(HEAT_W, 14.0)
                .radius(Corners::all(7.0))
                .background(Fill::Linear {
                    from: Color::hex(0x120a06),
                    to: Color::hex(0xb8481c),
                    angle_deg: 90.0,
                })
                .border(1.0, Color::hex(0xc9a86a).with_alpha(0.55))
                .shadow(Shadow::new(Color::hexa(0x000000b0), 10.0, 2.0))
        })
        .pick_ignore();
    // The window: a dark gilt frame standing over the channel, a diamond at each end.
    let window = El::new()
        .id("heat_window")
        .with_style(move |s| {
            s.at(lo * HEAT_W, 2.0)
                .size((hi - lo) * HEAT_W, 26.0)
                .radius(Corners::all(3.0))
                .background(Color::hexa(0x2a1c0cb8))
                .border(1.5, engine_ui::gilt::gold_light())
                .shadow(Shadow::glow(Color::hexa(0xe8c27a40), 10.0))
        })
        .pick_ignore();
    let end = |x: f32| {
        El::new()
            .with_style(move |s| {
                s.at(x - 6.0, 9.0)
                    .size(12.0, 12.0)
                    .rotate_deg(45.0)
                    .background(Fill::Linear {
                        from: Color::hex(0xfff0c0),
                        to: Color::hex(0x9a7840),
                        angle_deg: 90.0,
                    })
                    .border(1.2, Color::hex(0x120d07))
            })
            .pick_ignore()
    };
    let heart = El::new()
        .id("heat_heart")
        .with_style(move |s| {
            s.at((mid - band * 0.5) * HEAT_W, 8.0)
                .size(band * HEAT_W, 14.0)
                .radius(Corners::all(2.0))
                .background(Fill::Linear {
                    from: Color::hex(0xd8b060),
                    to: Color::hex(0xfff4d0),
                    angle_deg: 0.0,
                })
                .shadow(Shadow::glow(Color::hexa(0xffe0a070), 14.0))
        })
        .pick_ignore();
    let t = c.heat.unwrap_or(0.0);
    let marker = El::new()
        .id("heat_marker")
        .with_style(move |s| {
            s.at(t * HEAT_W - 5.0, -9.0)
                .size(10.0, 48.0)
                .radius(Corners::all(2.0))
                .background(Fill::Linear {
                    from: Color::hex(0xfff4d2),
                    to: Color::hex(0xb48f55),
                    angle_deg: 90.0,
                })
                .border(1.5, Color::hex(0x120d07))
                .opacity(if c.heat.is_some() { 1.0 } else { 0.0 })
        })
        .pick_ignore();
    let last = c.last.unwrap_or(-1.0);
    let tick = El::new()
        .id("heat_last")
        .with_style(move |s| {
            s.at(last * HEAT_W - 2.0, -4.0)
                .size(4.0, 38.0)
                .background(engine_ui::gilt::gold_light())
                .opacity(if last >= 0.0 { 1.0 } else { 0.0 })
        })
        .pick_ignore();
    let bar = El::new()
        .with_style(|s| s.size(HEAT_W, 30.0).margin([10.0, 0.0, 10.0, 0.0]))
        .child(track)
        .child(window)
        .child(heart)
        .child(end(lo * HEAT_W))
        .child(end(hi * HEAT_W))
        .child(tick)
        .child(marker);
    let said_color = match c.tone {
        -1 => Colors::bad(),
        1 => engine_ui::gilt::gold_light(),
        2 => Color::hex(0xffdf8a),
        _ => Colors::text(),
    };
    meridian::plate()
        .class("col")
        .with_style(|s| s.width(1046.0).padding([14.0, 23.0]).gap(2.0))
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(14.0).align_items(Align::Center))
                .child(heading("The heat"))
                .child(small(
                    "Take it off inside the gold. At its bright heart it comes out one better; \
                     too early, one worse; too late, it spoils.",
                    14.0,
                    Colors::text_dim(),
                )),
        )
        .child(bar)
        .child(
            El::text(&c.said)
                .id("heat_said")
                .text_style(|t| t.semibold().nowrap().shadow())
                .with_style(move |s| {
                    s.font_size(22.0)
                        .font_family(TITLE_FONT)
                        .color(said_color)
                        .min_height(28.0)
                })
                .pick_ignore(),
        )
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

fn content(world: &mut World, c: &Crafting) -> El {
    let Some(h) = hero(world) else {
        return small("No character yet.", 18.0, Colors::text());
    };
    let tab = c.tabs.get(c.tab).copied().unwrap_or(Tab::Brew);
    let (left, mid) = match tab {
        Tab::Brew => brew_panels(world, h, c),
        Tab::Recipes(_) => recipes_panels(world, h, c),
    };
    let win = window_now(world, h, c);
    let tier = match c.def.tier {
        Tier::Field => "Common at best here",
        Tier::Public => "Fine at best here",
        Tier::Guild => "Masterwork can be made here",
    };
    let labels: Vec<&str> = c.tabs.iter().map(|t| t.label()).collect();
    let mut hints = El::new()
        .class("row")
        .with_style(|s| s.gap(22.0).margin([6.0, 0.0, 0.0, 0.0]))
        .child(widgets::key_hint2(["W", "S"], ["", ""], "Choose"));
    if c.tabs.len() > 1 {
        hints = hints.child(widgets::key_hint2(["A", "D"], ["", ""], "Craft"));
    }
    if tab == Tab::Brew {
        hints = hints
            .child(widgets::key_hint("E", "", "Into the mortar"))
            .child(widgets::key_hint("B", "", "Base"));
    }
    if tab == Tab::Recipes("tinkering") {
        hints = hints.child(widgets::key_hint("X", "", "Take one apart"));
    }
    hints = hints
        .child(widgets::key_hint("Space", "", "Heat, take off"))
        .child(widgets::key_hint("Esc", "", "Step back"));
    El::new()
        .with_style(|s| {
            s.fill_parent()
                .column()
                .center()
                .gap(12.0)
                .pick(Pick::Ignore)
        })
        .child(El::new().with_style(|_| widgets::scrim(0.8)))
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(16.0).align_items(Align::Center))
                .child(display(c.def.name.clone(), 34.0, Colors::text()))
                .child(small(tier, 15.0, Colors::text_dim())),
        )
        .child(widgets::tabs(&labels, c.tab, "craft.tab"))
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(16.0).align_items(Align::Start))
                .child(left)
                .child(mid),
        )
        .child(heat_panel(win, c))
        .child(hints)
}

fn build_screen(world: &mut World, _args: &Value) -> Result<Entity, String> {
    let c = world
        .get_resource::<Crafting>()
        .cloned()
        .ok_or("not at a station")?;
    let el = content(world, &c);
    let sp = screens::spawn_screen(
        world,
        Screen {
            key: CRAFT_SCREEN.into(),
            modal: true,
            layer: 20,
            closable: true,
            ..Default::default()
        },
        &El::new().class("screen").child(el),
    )?;
    let nodes = sp.ids.clone();
    if let Some(mut c) = world.get_resource_mut::<Crafting>() {
        c.nodes = nodes;
        c.dirty = false;
    }
    sp.root.ok_or_else(|| "the craft screen is empty".into())
}

// ---------------------------------------------------------------- input and the heat

fn set_node(
    world: &mut World,
    nodes: &HashMap<String, Entity>,
    id: &str,
    f: impl FnOnce(&mut Node),
) {
    if let Some(&e) = nodes.get(id)
        && let Some(mut n) = world.get_mut::<Node>(e)
    {
        f(&mut n);
    }
}

fn set_said(world: &mut World, nodes: &HashMap<String, Entity>, text: &str) {
    if let Some(&e) = nodes.get("heat_said")
        && let Some(mut t) = world.get_mut::<Text>(e)
        && t.text != text
    {
        t.text = text.to_string();
    }
}

/// Takes the thing off the heat at `t`: makes it, and says how it came out.
pub fn take_off(world: &mut World, t: f32) {
    let Some(h) = hero(world) else { return };
    let Some(mut c) = world.get_resource::<Crafting>().cloned() else {
        return;
    };
    let win = window_now(world, h, &c);
    let timing = Timing::of(t, win);
    let tab = c.tabs.get(c.tab).copied().unwrap_or(Tab::Brew);
    let result = match tab {
        Tab::Brew => {
            let base = BASES[c.base.min(BASES.len() - 1)];
            let now = engine_rpg::reputation::game_hours(world);
            let mut d = engine_rpg::loot::Dice::new(
                engine_rpg::loot::hash(&c.mortar.join("+")) ^ (now * 60.0) as u64,
            );
            let roll = (d.roll() % 10_000) as f32 / 10_000.0;
            craft::brew(world, h, &c.mortar, base, Some(c.station), timing, roll)
        }
        Tab::Recipes(_) => {
            let list = recipes_of(world, h, &c);
            match list.get(c.sel) {
                Some(r) => {
                    let made = craft::craft(world, h, &r.id, Some(c.station), timing, 1);
                    // What can be made sorts first, so the list may have moved under the
                    // marker: keep it on what was just made.
                    let id = r.id.clone();
                    let at = recipes_of(world, h, &c).iter().position(|r| r.id == id);
                    if let Some(i) = at {
                        c.sel = i;
                    }
                    made
                }
                None => Err("Choose something to make.".into()),
            }
        }
    };
    c.heat = None;
    c.last = Some(t);
    match result {
        Ok(m) => match m.quality {
            None => {
                c.said = format!("Left too long: the {} is spoiled.", m.name.to_lowercase());
                c.tone = -1;
            }
            Some(q) => {
                let what = if q == Quality::Common {
                    m.name.clone()
                } else {
                    format!("{} {}", q.name(), m.name.to_lowercase())
                };
                let how = match timing {
                    Timing::Centre => "Taken off at its heart",
                    Timing::Early => "Taken off early",
                    _ => "Taken off in time",
                };
                let wild = if m.wild { " A wild brew!" } else { "" };
                c.said = format!("{how}: {what}.{wild}");
                c.tone = if timing == Timing::Centre { 2 } else { 1 };
                if tab == Tab::Brew {
                    c.mortar.clear();
                }
            }
        },
        Err(why) => {
            c.said = why;
            c.tone = -1;
        }
    }
    c.dirty = true;
    world.insert_resource(c);
}

/// The craft screen's keys, clicks and heat (`Update`).
pub fn craft_update(world: &mut World, mut seen: Local<MessageCursor<engine_ui::input::UiEvent>>) {
    let events = engine_ui::input::read_events(world, &mut seen);
    let Some(mut c) = world.get_resource::<Crafting>().cloned() else {
        return;
    };
    if screens::find_screen(world, CRAFT_SCREEN).is_none() {
        world.remove_resource::<Crafting>();
        return;
    }
    let Some(h) = hero(world) else { return };
    let dt = world
        .resource::<Time>()
        .real_delta_secs()
        .clamp(0.0, 1.0 / 20.0);
    let key = |k: KeyCode| {
        world
            .get_resource::<ButtonInput<KeyCode>>()
            .is_some_and(|b| b.just_pressed(k))
    };
    let apart = key(KeyCode::X);
    let (up, down, left, right, add, base, go) = (
        key(KeyCode::W) || key(KeyCode::ArrowUp),
        key(KeyCode::S) || key(KeyCode::ArrowDown),
        key(KeyCode::A) || key(KeyCode::ArrowLeft),
        key(KeyCode::D) || key(KeyCode::ArrowRight),
        key(KeyCode::E) || key(KeyCode::Enter),
        key(KeyCode::B),
        key(KeyCode::Space),
    );
    let tab = c.tabs.get(c.tab).copied().unwrap_or(Tab::Brew);
    let len = match tab {
        Tab::Brew => ingredients_of(world, h).len(),
        Tab::Recipes(_) => recipes_of(world, h, &c).len(),
    };
    let mut changed = false;
    for ev in &events {
        if let engine_ui::input::UiEvent::Action { action, .. } = ev {
            if let Some(i) = action
                .strip_prefix("craft.pick:")
                .and_then(|i| i.parse().ok())
            {
                if c.sel == i && tab == Tab::Brew {
                    toggle(world, h, &mut c);
                }
                c.sel = i;
                changed = true;
            } else if let Some(i) = action
                .strip_prefix("craft.tab:")
                .and_then(|i| i.parse::<usize>().ok())
                && i < c.tabs.len()
            {
                c.tab = i;
                c.sel = 0;
                changed = true;
            }
        }
    }
    if c.heat.is_none() && !c.still {
        if up && c.sel > 0 {
            c.sel -= 1;
            changed = true;
        }
        if down && c.sel + 1 < len {
            c.sel += 1;
            changed = true;
        }
        if (left || right) && c.tabs.len() > 1 {
            let n = c.tabs.len();
            c.tab = if right {
                (c.tab + 1) % n
            } else {
                (c.tab + n - 1) % n
            };
            c.sel = 0;
            changed = true;
        }
        if add && tab == Tab::Brew {
            toggle(world, h, &mut c);
            changed = true;
        }
        if base && tab == Tab::Brew {
            c.base = (c.base + 1) % BASES.len();
            changed = true;
        }
        if apart && tab == Tab::Recipes("tinkering") {
            take_apart(world, h, &mut c);
            changed = true;
        }
        if go {
            let ready = match tab {
                Tab::Brew => c.mortar.len() >= 2,
                Tab::Recipes(_) => len > 0,
            };
            if ready {
                c.heat = Some(0.0);
                c.said = "On the heat. Watch it...".into();
                c.tone = 0;
            } else {
                c.said = "Put two or three ingredients in the mortar first (E).".into();
                c.tone = -1;
                changed = true;
            }
        }
    } else if let Some(t) = c.heat
        && !c.still
    {
        let t = t + dt / heat_secs(tab);
        if go || t >= 1.0 {
            world.insert_resource(c);
            take_off(world, t.min(1.0));
            redraw(world);
            return;
        }
        c.heat = Some(t);
    }
    if changed {
        c.dirty = true;
    }
    world.insert_resource(c);
    redraw(world);
}

/// At a tinker's table: the chosen row's device, if carried, taken apart (its pattern learned,
/// some parts back).
fn take_apart(world: &mut World, h: Entity, c: &mut Crafting) {
    let list = recipes_of(world, h, c);
    let Some(r) = list.get(c.sel) else {
        return;
    };
    let carried = world
        .get::<Belongings>(h)
        .is_some_and(|b| b.count(&r.output) > 0);
    if !carried {
        c.said = format!("Carry a {} to take one apart.", r.name.to_lowercase());
        c.tone = -1;
        return;
    }
    let v = engine::core::registry::call_api(
        world,
        "rpg.take_apart",
        serde_json::json!({"item": r.output, "station": c.station.to_bits()}),
    )
    .unwrap_or_else(|e| serde_json::json!({"ok": false, "why": e}));
    if v["ok"] == true {
        let parts: Vec<String> = v["parts"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|p| {
                        format!(
                            "{} {}",
                            p["count"],
                            p["item"].as_str().unwrap_or("").replace('_', " ")
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        c.said = if v["learned"] == true {
            format!(
                "Taken apart: you see how it works. Back: {}.",
                parts.join(", ")
            )
        } else if v["understood"] == true {
            format!("Taken apart. Back: {}.", parts.join(", "))
        } else {
            format!(
                "Taken apart, but it is beyond you yet. Back: {}.",
                parts.join(", ")
            )
        };
        c.tone = 1;
    } else {
        c.said = v["why"]
            .as_str()
            .unwrap_or("It won't come apart.")
            .to_string();
        c.tone = -1;
    }
}

/// The mortar takes the chosen ingredient, or gives it back.
fn toggle(world: &World, h: Entity, c: &mut Crafting) {
    let list = ingredients_of(world, h);
    let Some((id, _)) = list.get(c.sel) else {
        return;
    };
    if let Some(i) = c.mortar.iter().position(|m| m == id) {
        c.mortar.remove(i);
    } else if c.mortar.len() < 3 {
        c.mortar.push(id.clone());
    } else {
        c.said = "The mortar holds three at most.".into();
        c.tone = -1;
    }
}

/// Builds the screen again when its state changed; else moves the marker and the words.
fn redraw(world: &mut World) {
    let Some(c) = world.get_resource::<Crafting>().cloned() else {
        return;
    };
    if c.dirty {
        let _ = show(world);
        return;
    }
    let t = c.heat.unwrap_or(0.0);
    let on = c.heat.is_some();
    set_node(world, &c.nodes, "heat_marker", |n| {
        n.style.left = Some(Val::Px(t * HEAT_W - 5.0));
        n.style.opacity = Some(if on { 1.0 } else { 0.0 });
    });
    set_said(world, &c.nodes, &c.said);
}

/// The station's state on the screen for the tour: a tab, a row, the mortar, the heat held
/// at `heat` (or taken off there when `take` is set).
pub fn tour_set(world: &mut World, tab: usize, sel: usize, mortar: &[&str], heat: f32, take: bool) {
    let Some(mut c) = world.get_resource::<Crafting>().cloned() else {
        return;
    };
    c.tab = tab.min(c.tabs.len().saturating_sub(1));
    c.sel = sel;
    c.mortar = mortar.iter().map(|s| s.to_string()).collect();
    c.dirty = true;
    world.insert_resource(c);
    if take {
        take_off(world, heat);
    } else if let Some(mut c) = world.get_resource_mut::<Crafting>() {
        c.heat = Some(heat);
        c.still = true;
        c.said = "On the heat. Watch it...".into();
    }
    redraw(world);
}

/// The station named `name` (its use point), if placed.
pub fn station_named(world: &mut World, name: &str) -> Option<Entity> {
    let want = format!("{name} station");
    let mut q = world.query::<(Entity, &Name, &Station)>();
    q.iter(world)
        .find(|(_, n, _)| n.as_str() == want)
        .map(|(e, ..)| e)
}

/// The recipe list's row of `recipe` at the open station's tab, for the tour.
pub fn row_of(world: &mut World, recipe: &str) -> usize {
    let Some(h) = hero(world) else { return 0 };
    let Some(c) = world.get_resource::<Crafting>().cloned() else {
        return 0;
    };
    recipes_of(world, h, &c)
        .iter()
        .position(|r| r.id == recipe)
        .unwrap_or(0)
}

/// The ingredient row of `item` at the bench, for the tour.
pub fn ingredient_row(world: &mut World, item: &str) -> usize {
    let Some(h) = hero(world) else { return 0 };
    ingredients_of(world, h)
        .iter()
        .position(|(i, _)| i == item)
        .unwrap_or(0)
}

pub fn register(app: &mut App) {
    app.world.resource_mut::<ScreenRegistry>().add(
        CRAFT_SCREEN,
        "A station's craft screen: its crafts as tabs, the recipes (what they take, what you \
         have, the quality you would get) or at a bench the mortar and what its ingredients \
         share, and the heat to take it off.",
        "{}",
        build_screen,
    );
    app.add_systems(
        Update,
        (
            place_stations,
            plant_herbs,
            herb_looks,
            skin_the_dead,
            use_crafting,
            craft_update,
        )
            .chain(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_smithy_forges_and_tans_and_the_herb_table_brews() {
        let (smithy, verb) = station_for_name("westend anvil").unwrap();
        assert_eq!(verb, "Forge");
        assert_eq!(
            smithy.crafts(),
            vec!["smithing", "leatherwork"],
            "the forge's crafts"
        );
        let (bench, _) = station_for_name("westend vell herb table").unwrap();
        assert_eq!(tabs_of(&bench), vec![Tab::Brew, Tab::Recipes("alchemy")]);
        let (kitchen, _) = station_for_name("tavern kitchen hearth").unwrap();
        assert_eq!(kitchen.crafts(), vec!["cooking"]);
        assert!(kitchen.offers("fire"), "a kitchen has a fire");
        let (hearth, _) = station_for_name("westend lowe hearth").unwrap();
        assert_eq!(hearth.tier, Tier::Field);
        assert!(station_for_name("westend lowe hearth spot").is_none());
    }

    /// Played: a wolf killed outright lies there to be skinned.
    #[test]
    fn a_killed_wolf_lies_there_to_be_skinned() {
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
            engine_npc::NpcPlugin,
            engine_rpg::RpgPlugin {
                records: Some(RpgRecords::base()),
            },
        ));
        app.add_systems(Update, skin_the_dead);
        let hero = app
            .world
            .spawn((
                Name::new("Wren"),
                engine::world::Interactor,
                Transform::from_translation(DVec3::new(0.0, 0.0, 3.0)),
            ))
            .id();
        engine::core::registry::call_api(
            &mut app.world,
            "rpg.new_character",
            serde_json::json!({"name": "Wren", "origin": "valley_hand",
                               "points": ["agility", "perception"], "keepsake": "nothing"}),
        )
        .unwrap();
        app.update();
        let out = engine::core::registry::call_api(
            &mut app.world,
            "npc.spawn_animal",
            serde_json::json!({"species": "wolf", "position": [0.0, 0.0, 0.0], "name": "a wolf"}),
        )
        .unwrap();
        let wolf = engine::core::registry::resolve_entity(&mut app.world, &out["id"]).unwrap();
        engine::core::registry::call_api(
            &mut app.world,
            "npc.kill",
            serde_json::json!({"id": wolf.to_bits(), "cause": "slash", "killer": hero.to_bits()}),
        )
        .unwrap();
        for _ in 0..10 {
            app.update();
        }
        let g = app.world.get::<Gatherable>(wolf).expect("a body to skin");
        assert_eq!(g.verb, "Skin");
        assert_eq!(g.tool.as_deref(), Some("knife"));
    }

    #[test]
    fn a_wolf_gives_its_pelt_and_fangs_and_a_stag_its_antlers() {
        use engine_npc::wildlife::Species;
        let wolf = remains(Species::Wolf, false);
        assert_eq!(wolf[0].item, "wolf_pelt");
        assert!(wolf.iter().any(|y| y.item == "wolf_fangs"));
        assert!(
            remains(Species::Deer, true)
                .iter()
                .any(|y| y.item == "antler")
        );
        assert!(
            !remains(Species::Deer, false)
                .iter()
                .any(|y| y.item == "antler")
        );
        assert!(remains(Species::Dog, false).is_empty());
        let records = RpgRecords::base();
        for s in Species::ALL {
            for y in remains(s, true) {
                assert!(records.items.contains_key(&y.item), "{}", y.item);
            }
        }
    }
}
