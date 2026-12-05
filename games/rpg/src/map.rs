//! The local map and what feeds the compass: the farm drawn from what `stage` builds (the
//! farmhouse, the shed, the well, the paths, the vegetable rows, the fence with its gate),
//! the trees round it from the foliage module, the farmer where he is, and the player.
//! M opens the map sheet (`rpg_map`): parchment in a brass frame, the tracked quest beside it.
//!
//! The quests' world markers live in the RPG's own HUD (`rpg_hud`), so they fade with it and
//! behind its panels ([`MarkerSettings`]).

use engine::prelude::*;
use engine_ui::el::El;
use engine_ui::hud::MarkerSettings;
use engine_ui::kit::brass::{self, Colors};
use engine_ui::localmap::{
    self, FeatureKind, LocalMap, LocalMapView, MapFeature, MapPlace, MapPlayer,
};
use engine_ui::node::Screen;
use engine_ui::screens::{self, ScreenRegistry};
use engine_ui::style::{Align, Pick};
use engine_ui::text::DISPLAY_FONT;
use engine_ui::widgets;
use serde_json::{Value, json};

use crate::Phase;
use crate::stage::{self, Site};

/// The trees and the farmer are looked for again this often (s).
const REFRESH_S: f32 = 2.0;
/// Trees farther from the farm than this (m) are left off the map.
const TREES_WITHIN: f64 = 180.0;

#[derive(Resource, Debug, Default)]
pub struct MapState {
    /// The fixed part (the farm) as built; trees and people are added to it.
    built: Vec<MapFeature>,
    since: f32,
}

/// Registers the map screen and puts the quests' markers in the RPG's HUD (after the UI
/// plugin).
pub fn register(app: &mut App) {
    app.world.resource_mut::<ScreenRegistry>().add(
        "rpg_map",
        "The local map: the farm and round it on parchment, the player, the quests' markers; wheel zooms, drag pans, Home recenters.",
        "{}",
        build_screen,
    );
    app.insert_resource(MarkerSettings {
        host: "rpg_hud".into(),
        panels: vec![
            "rpg_compass".into(),
            "rpg_quest".into(),
            "rpg_vitals".into(),
            "rpg_who".into(),
            "rpg_when".into(),
            "rpg_prompt".into(),
        ],
    })
    .init_resource::<MapState>()
    // The pause menu's Map and the journal's "Show on map" open this map, not the star map.
    .insert_resource(engine_ui::menus::MapScreen {
        screen: "rpg_map".into(),
        label: "Map".into(),
        icon: "map_scroll".into(),
    });
}

fn xz(site: &Site, local: [f64; 2]) -> [f64; 2] {
    [site.origin.x + local[0], site.origin.z + local[1]]
}

/// The farm as `stage` builds it, in the world (`Startup`, after `stage::build`).
pub fn fill(world: &mut World) {
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let b = stage::BUILT_OVER;
    let area = |i: usize, kind: FeatureKind| {
        let (c, h, yaw) = b[i];
        MapFeature::area(kind, xz(&site, c), [h[0] as f32, h[1] as f32], yaw as f32)
    };
    let mut f = vec![
        MapFeature::area(
            FeatureKind::Meadow,
            xz(&site, [0.0, 0.0]),
            [400.0, 400.0],
            0.0,
        ),
        area(3, FeatureKind::Path),
        area(4, FeatureKind::Path),
        area(5, FeatureKind::Field),
    ];
    let (c, h, yaw) = b[0];
    f.push(MapFeature::building(
        xz(&site, c),
        [h[0] as f32, h[1] as f32],
        yaw as f32,
        "Farmhouse",
    ));
    let (c, h, yaw) = b[1];
    f.push(MapFeature::building(
        xz(&site, c),
        [h[0] as f32, h[1] as f32],
        yaw as f32,
        "Shed",
    ));
    let (c, _, _) = b[2];
    f.push(MapFeature::dot(FeatureKind::Well, xz(&site, c), 1.1));
    // The fence: 32 x 28 m with a gate in the middle of the front (+z).
    let fence: Vec<[f64; 2]> = [
        [-1.6, 14.0],
        [-16.0, 14.0],
        [-16.0, -14.0],
        [16.0, -14.0],
        [16.0, 14.0],
        [1.6, 14.0],
    ]
    .iter()
    .map(|p| xz(&site, *p))
    .collect();
    f.push(MapFeature::line(FeatureKind::Fence, fence, 0.2));
    // The track out of the gate.
    f.push(MapFeature::line(
        FeatureKind::Road,
        vec![
            xz(&site, [0.0, 14.0]),
            xz(&site, [0.0, 26.0]),
            xz(&site, [-3.0, 40.0]),
            xz(&site, [-9.0, 70.0]),
        ],
        2.6,
    ));
    world.resource_mut::<MapState>().built = f;
    let mut map = world.resource_mut::<LocalMap>();
    map.title = stage::PLACE.into();
    map.subtitle = if site.valley {
        "The Valley".into()
    } else {
        "Open country".into()
    };
}

/// The player's place and heading, the trees and the farmer now and then, and M for the map
/// (`Update`).
pub fn update(world: &mut World) {
    let heading = localmap::camera_heading(world).map(|(h, _)| h);
    let hero = crate::flow::hero(world)
        .and_then(|h| world.get::<GlobalTransform>(h))
        .map(|t| t.translation());
    let player = hero.map(|at| MapPlayer {
        at,
        heading_deg: heading.unwrap_or(0.0),
    });
    if world.resource::<LocalMap>().player != player {
        world.resource_mut::<LocalMap>().player = player;
    }

    let dt = world.resource::<Time>().real_delta_secs();
    let due = {
        let mut st = world.resource_mut::<MapState>();
        st.since -= dt;
        st.since <= 0.0
    };
    if due {
        world.resource_mut::<MapState>().since = REFRESH_S;
        refresh(world);
    }

    if *world.resource::<Phase>() != Phase::Play {
        return;
    }
    let m = world
        .get_resource::<ButtonInput<KeyCode>>()
        .is_some_and(|k| k.just_pressed(KeyCode::M));
    if m {
        if let Some(e) = screens::find_screen(world, "rpg_map") {
            screens::close_screen(world, e, false);
        } else if !crate::flow::menu_open(world) {
            open(world);
        }
    }
}

/// Opens the map sheet with what is there now.
pub fn open(world: &mut World) {
    refresh(world);
    if let Err(e) = screens::show(world, "rpg_map", &json!({})) {
        tracing::warn!("map: {e}");
    }
}

/// The farm, the trees near it and the farmer where he stands.
fn refresh(world: &mut World) {
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let mut features = world.resource::<MapState>().built.clone();
    let near = |p: DVec3| {
        let d = p - site.origin;
        (d.x * d.x + d.z * d.z).sqrt() < TREES_WITHIN
    };
    let mut q = world.query::<(&engine_foliage::Plant, &GlobalTransform)>();
    for (plant, t) in q.iter(world) {
        let p = t.translation();
        if plant.size > 0.25 && near(p) {
            features.push(MapFeature::dot(
                FeatureKind::Tree,
                [p.x, p.z],
                1.2 + 2.6 * plant.size,
            ));
        }
    }
    let mut q = world.query::<(&engine_foliage::SceneryTree, &GlobalTransform)>();
    for (tree, t) in q.iter(world) {
        let p = t.translation();
        if near(p) {
            features.push(MapFeature::dot(
                FeatureKind::Tree,
                [p.x, p.z],
                1.2 + 2.6 * tree.size,
            ));
        }
    }
    let farmer = {
        let mut q = world.query::<(&Name, &GlobalTransform)>();
        q.iter(world)
            .find(|(n, _)| n.as_str() == crate::farmer::FARMER)
            .map(|(_, t)| t.translation())
    };
    let mut map = world.resource_mut::<LocalMap>();
    map.features = features;
    map.places.retain(|p| p.name != crate::farmer::FARMER);
    if let Some(p) = farmer {
        map.places.push(MapPlace {
            name: crate::farmer::FARMER.into(),
            icon: "marker_npc".into(),
            at: [p.x, p.z],
            discovered: true,
        });
    }
}

fn display(text: impl Into<String>, size: f32, color: engine_ui::color::Color) -> El {
    El::text(text)
        .text_style(|t| t.bold().nowrap().shadow())
        .with_style(move |s| s.font_size(size).font_family(DISPLAY_FONT).color(color))
        .pick_ignore()
}

fn legend_row(kind: &str, swatch: El) -> El {
    El::new()
        .class("row")
        .with_style(|s| s.gap(10.0).align_items(Align::Center).height(26.0))
        .child(swatch)
        .child(
            El::text(kind)
                .with_style(|s| s.font_size(15.0).color(Colors::ink()))
                .pick_ignore(),
        )
}

fn swatch(color: u32, round: bool, border: u32) -> El {
    El::new()
        .with_style(move |s| {
            let s = s
                .size(22.0, 16.0)
                .background(engine_ui::color::Color::hex(color))
                .border(1.5, engine_ui::color::Color::hex(border));
            if round {
                s.size(16.0, 16.0)
                    .radius(engine_ui::style::Corners::all(8.0))
                    .margin([0.0, 3.0, 0.0, 3.0])
            } else {
                s
            }
        })
        .pick_ignore()
}

fn build_screen(world: &mut World, _args: &Value) -> Result<Entity, String> {
    let (title, subtitle) = {
        let m = world.resource::<LocalMap>();
        (m.title.clone(), m.subtitle.clone())
    };
    let sheet = El::new()
        .id("rpg_map_sheet")
        .with_style(|s| {
            s.size(1240.0, 820.0)
                .radius(engine_ui::style::Corners::all(6.0))
        })
        .paint("local_map")
        .attach(
            "LocalMapView",
            &LocalMapView {
                span_m: 66.0,
                span_range: [30.0, 600.0],
                ..Default::default()
            },
        );
    let framed = brass::plate()
        .class("col")
        .with_style(|s| s.padding(14.0).gap(0.0))
        .child(sheet);

    let quest = El::new()
        .class("col")
        .with_style(|s| s.gap(6.0))
        .child(
            El::text("TRACKED QUEST")
                .text_style(|t| t.semibold().nowrap())
                .with_style(|s| s.font_size(13.0).color(Colors::ink_dim()))
                .pick_ignore(),
        )
        .child(
            El::text("{quest.title}")
                .text_style(|t| t.bold())
                .with_style(|s| {
                    s.font_size(21.0)
                        .font_family(DISPLAY_FONT)
                        .color(Colors::ink())
                        .max_width(300.0)
                })
                .pick_ignore(),
        )
        .child(
            El::text("{quest.step}")
                .with_style(|s| s.font_size(16.0).color(Colors::ink_dim()).max_width(300.0))
                .pick_ignore(),
        );
    let legend = El::new()
        .class("col")
        .with_style(|s| s.gap(2.0))
        .child(
            El::text("LEGEND")
                .text_style(|t| t.semibold().nowrap())
                .with_style(|s| {
                    s.font_size(13.0)
                        .color(Colors::ink_dim())
                        .margin([0.0, 0.0, 6.0, 0.0])
                })
                .pick_ignore(),
        )
        .child(legend_row("Building", swatch(0xa8754a, false, 0x3b2814)))
        .child(legend_row(
            "Path and track",
            swatch(0xc8a978, false, 0xa08452),
        ))
        .child(legend_row("Field", swatch(0xb4a46a, false, 0x5e5228)))
        .child(legend_row(
            "Fence",
            swatch(0x3b2814, false, 0x3b2814).with_style(|s| s.height(3.0)),
        ))
        .child(legend_row("Tree", swatch(0x6c8446, true, 0x34462a)))
        .child(legend_row("Well", swatch(0x928b7c, true, 0x3b2814)))
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(10.0).align_items(Align::Center).height(30.0))
                .child(
                    El::icon("marker_quest")
                        .with_style(|s| s.size(22.0, 22.0))
                        .pick_ignore(),
                )
                .child(
                    El::text("Quest target")
                        .with_style(|s| s.font_size(15.0).color(Colors::ink()))
                        .pick_ignore(),
                ),
        )
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(10.0).align_items(Align::Center).height(30.0))
                .child(
                    El::icon("map_arrow")
                        .with_style(|s| s.size(22.0, 22.0))
                        .pick_ignore(),
                )
                .child(
                    El::text("You")
                        .with_style(|s| s.font_size(15.0).color(Colors::ink()))
                        .pick_ignore(),
                ),
        );
    let side = brass::parchment()
        .class("col")
        .with_style(|s| s.width(340.0).padding([22.0, 24.0]).gap(18.0))
        .child(quest)
        .child(brass::divider(290.0))
        .child(legend);

    let content = El::new()
        .with_style(|s| s.fill_parent().column().center().pick(Pick::Ignore))
        .child(El::new().with_style(|_| widgets::scrim(0.8)))
        .child(
            El::new()
                .class("row")
                .with_style(|s| {
                    s.gap(16.0)
                        .align_items(Align::End)
                        .margin([0.0, 0.0, 12.0, 0.0])
                })
                .child(display(title, 34.0, Colors::cream()))
                .child(display(subtitle, 20.0, Colors::brass_light())),
        )
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(20.0).align_items(Align::Start))
                .child(framed)
                .child(side),
        )
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(22.0).margin([16.0, 0.0, 0.0, 0.0]))
                .child(widgets::key_hint("M", "", "Close"))
                .child(widgets::key_hint("Wheel", "", "Zoom"))
                .child(widgets::key_hint("Drag", "", "Move"))
                .child(widgets::key_hint("Home", "", "Back to you"))
                .child(widgets::key_hint("J", "", "Journal")),
        );
    let sp = screens::spawn_screen(
        world,
        Screen {
            key: "rpg_map".into(),
            modal: true,
            layer: 20,
            closable: true,
            ..Default::default()
        },
        &El::new().class("screen").child(content),
    )?;
    sp.root.ok_or_else(|| "the map is empty".into())
}
