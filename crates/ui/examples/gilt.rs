//! The gilt HUD (`engine_ui::gilt`) on its own, over a picture: who the player is, the
//! heading, the round map, the clock, the quest followed, then the menu beside them. Quick
//! to render (no 3D scene), for judging the pieces against a reference.
//!
//! `cargo run -p engine_ui --example gilt -- <out_dir> [width] [height] [backdrop.png]`
//!
//! Writes `gilt_hud.png` and `gilt_menu.png`. Needs a GPU or a software Vulkan driver
//! (lavapipe).

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_render::prelude::*;
use engine_render::{RenderDisabled, capture_now};
use engine_ui::gilt::blocks::{self, Vital, Vitals};
use engine_ui::hud::Marker;
use engine_ui::localmap::{FeatureKind, LocalMap, MapFeature, MapPlayer};
use engine_ui::node::Screen;
use engine_ui::prelude::*;
use engine_ui::style::Pick;

fn screen(key: &str, layer: i32) -> Screen {
    Screen {
        key: key.into(),
        modal: false,
        layer,
        closable: false,
        ..Default::default()
    }
}

/// The ground behind the HUD: a gradient, or the picture in four quarters (one picture as
/// large as the window would not fit the icon atlas). `wide` is the window's logical width.
fn backdrop(picture: bool, wide: f32) -> El {
    let mut root = El::new().with_style(|s| {
        s.fill_parent()
            .pick(Pick::Ignore)
            .background(Fill::vertical(Color::hex(0x8fb4d8), Color::hex(0x51697a)))
    });
    if picture {
        let (w, h) = (wide / 2.0, 540.0);
        for i in 0..4 {
            let (x, y) = ((i % 2) as f32 * w, (i / 2) as f32 * h);
            root = root.child(El::icon(format!("gilt_backdrop_{i}")).with_style(move |s| {
                s.position(engine_ui::style::Position::Absolute)
                    .left(x)
                    .top(y)
                    .size(w, h)
                    .pick(Pick::Ignore)
            }));
        }
    }
    root
}

/// A village round the player: streets, houses, a field, a stream, trees.
fn village() -> LocalMap {
    let mut f = vec![
        // Open country under everything, far broader than the map.
        MapFeature::area(FeatureKind::Meadow, [0.0, 0.0], [400.0, 400.0], 0.0),
        MapFeature::area(FeatureKind::Field, [34.0, 30.0], [16.0, 12.0], 0.2),
        MapFeature::area(FeatureKind::Field, [-36.0, -34.0], [14.0, 10.0], -0.1),
        MapFeature::area(FeatureKind::Meadow, [-30.0, 30.0], [18.0, 14.0], 0.0),
        MapFeature::line(
            FeatureKind::Water,
            vec![
                [60.0, -50.0],
                [40.0, -30.0],
                [36.0, -8.0],
                [52.0, 12.0],
                [70.0, 20.0],
            ],
            5.0,
        ),
        MapFeature::line(
            FeatureKind::Road,
            vec![[0.0, -70.0], [0.0, -10.0], [2.0, 30.0], [-4.0, 70.0]],
            5.5,
        ),
        MapFeature::line(
            FeatureKind::Road,
            vec![
                [-70.0, -6.0],
                [-20.0, -4.0],
                [0.0, -2.0],
                [30.0, -6.0],
                [70.0, -12.0],
            ],
            5.0,
        ),
        MapFeature::line(
            FeatureKind::Path,
            vec![[0.0, 18.0], [-18.0, 24.0], [-34.0, 40.0]],
            2.4,
        ),
        MapFeature::line(
            FeatureKind::Path,
            vec![[10.0, -6.0], [18.0, -24.0], [14.0, -44.0]],
            2.4,
        ),
        MapFeature::line(
            FeatureKind::Wall,
            vec![[-44.0, 12.0], [-12.0, 12.0], [-12.0, 46.0]],
            1.4,
        ),
        MapFeature::line(
            FeatureKind::Fence,
            vec![
                [18.0, 16.0],
                [52.0, 22.0],
                [48.0, 44.0],
                [18.0, 40.0],
                [18.0, 16.0],
            ],
            0.8,
        ),
    ];
    for (c, half, yaw) in [
        ([-14.0, -18.0], [7.0, 4.5], 0.05),
        ([-30.0, -16.0], [5.0, 4.0], 0.0),
        ([-12.0, -34.0], [4.0, 6.0], 0.1),
        ([14.0, 12.0], [6.0, 4.0], -0.1),
        ([-12.0, 6.0], [5.0, 3.5], 0.0),
        ([-28.0, 4.0], [4.5, 3.5], 0.05),
        ([22.0, -18.0], [5.0, 7.0], 0.3),
        ([12.0, 44.0], [6.0, 4.0], 0.1),
        ([-8.0, 52.0], [4.0, 5.0], 0.0),
        ([-50.0, -4.0 + 16.0], [4.0, 3.0], 0.0),
    ] {
        f.push(MapFeature::building(c, half, yaw, ""));
    }
    for (i, at) in [
        [-40.0, 36.0],
        [-26.0, 42.0],
        [-44.0, 22.0],
        [30.0, -40.0],
        [44.0, -46.0],
        [24.0, -52.0],
        [-52.0, -40.0],
        [56.0, 40.0],
        [8.0, 26.0],
        [-22.0, 30.0],
        [40.0, 2.0],
        [-6.0, -52.0],
    ]
    .into_iter()
    .enumerate()
    {
        f.push(MapFeature::dot(
            FeatureKind::Tree,
            at,
            2.6 + (i % 3) as f32 * 0.7,
        ));
    }
    // Places in gilt badges: a trader and the inn in the village, and four places told of in
    // the rumours round it.
    let places = [
        ("Merchant", "gilt_poi_trade", [12.0, 8.0]),
        ("The Ram's Head", "gilt_poi_inn", [-14.0, 10.0]),
        ("The Barrows of Ruthven", "gilt_poi_barrow", [30.0, -34.0]),
        ("Hollowfang Den", "gilt_poi_den", [-38.0, -26.0]),
        ("The Smugglers' Cut", "gilt_poi_cut", [44.0, 14.0]),
        ("Old Sorrel's camp", "gilt_poi_ruin", [-30.0, 36.0]),
    ]
    .map(|(name, icon, at)| engine_ui::localmap::MapPlace {
        name: name.into(),
        icon: icon.into(),
        at,
        discovered: true,
        // Two only heard of yet.
        rumoured: matches!(icon, "gilt_poi_barrow" | "gilt_poi_cut"),
    })
    .to_vec();
    LocalMap {
        features: f,
        places,
        player: Some(MapPlayer {
            at: DVec3::ZERO,
            heading_deg: 0.0,
        }),
        ..Default::default()
    }
}

const MENU: [(&str, &str, &str, &str); 9] = [
    ("menu_character", "gilt_character", "Character", ""),
    ("menu_inventory", "gilt_bag", "Inventory", ""),
    ("menu_skills", "gilt_skills", "Skills", ""),
    ("menu_quests", "gilt_quest_mark", "Quests", ""),
    ("menu_map", "gilt_map", "Map", ""),
    ("menu_codex", "gilt_codex", "Codex", ""),
    ("menu_save", "gilt_save", "Save Game", ""),
    ("menu_settings", "gilt_settings", "Settings", ""),
    ("menu_quit", "gilt_exit", "Main Menu", ""),
];

fn main() {
    engine_core::log::init("warn");
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = std::path::PathBuf::from(
        args.first()
            .cloned()
            .unwrap_or_else(|| "screenshots/ui".into()),
    );
    let w: u32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(2560);
    let h: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1440);
    let picture = args.get(3).cloned();
    std::fs::create_dir_all(&dir).expect("output dir");

    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    {
        let mut win = app.world.resource_mut::<Window>();
        win.width = w;
        win.height = h;
    }
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / 60.0,
        });
    app.add_plugins((RenderPlugin, engine_input::InputPlugin, UiPlugin));
    app.update_n(2);
    if let Some(d) = app.world.get_resource::<RenderDisabled>() {
        eprintln!("no GPU: {}", d.0);
        return;
    }
    engine_ui::kit::use_preset(&mut app.world, engine_ui::kit::Preset::Meridian);
    let has_picture = match picture.as_deref().map(image::open) {
        Some(Ok(img)) => {
            let img = img.to_rgba8();
            let (iw, ih) = (img.width() / 2, img.height() / 2);
            let mut lib = app.world.resource_mut::<engine_ui::IconLibrary>();
            for i in 0..4u32 {
                let part = image::imageops::crop_imm(&img, (i % 2) * iw, (i / 2) * ih, iw, ih);
                lib.add_picture(&format!("gilt_backdrop_{i}"), part.to_image());
            }
            true
        }
        Some(Err(e)) => {
            eprintln!("backdrop: {e}");
            false
        }
        None => false,
    };
    {
        let mut d = app.world.resource_mut::<UiData>();
        for (k, v) in [
            ("rpg.health", 2430.0),
            ("rpg.health_max", 2430.0),
            ("rpg.mana", 980.0),
            ("rpg.mana_max", 980.0),
            ("rpg.stamina", 120.0),
            ("rpg.stamina_max", 120.0),
            ("rpg.level", 32.0),
        ] {
            d.set(k, v);
        }
        for (k, v) in [
            ("rpg.name", "Shadowblade"),
            ("rpg.time", "19:24"),
            ("rpg.place", "Old Quarter"),
            ("quest.title", "The Hidden Cult"),
            ("quest.step", "Investigate the old temple"),
            ("rpg.quest_dist", "842 m"),
        ] {
            d.set(k, v.to_string());
        }
        // A spell bar: six spells, one cooling down, one just cast, one held, one short.
        let spells = [
            ("fire", "Firebolt", 0.0, 0.0, 0.0, false, false),
            ("frost", "Frost lance", 4.2, 8.0, 0.0, false, false),
            ("storm", "Arc", 0.0, 0.0, 0.8, false, false),
            ("heal", "Mend", 0.0, 0.0, 0.0, false, true),
            ("ward", "Ward", 0.0, 0.0, 0.0, false, false),
            ("light", "Lantern", 0.0, 0.0, 0.0, true, false),
            ("stone", "Stoneskin", 0.0, 0.0, 0.0, false, false),
        ];
        for (i, (icon, name, cd, total, flash, short, held)) in spells.iter().enumerate() {
            let k = format!("spells.{i}");
            d.set(&format!("{k}.icon"), format!("gilt_spell_{icon}"));
            d.set(&format!("{k}.name"), name.to_string());
            d.set(&format!("{k}.key"), (i + 1).to_string());
            d.set(&format!("{k}.cooldown"), *cd);
            d.set(&format!("{k}.total"), *total);
            d.set(&format!("{k}.flash"), *flash);
            d.set(&format!("{k}.short"), *short);
            d.set(&format!("{k}.held"), *held);
        }
        d.set("spells.7.key", "8");
        // A foe in hand and a boss in a fight.
        d.set("foe.name", "Grey wolf");
        d.set("foe.level", 6.0);
        d.set("foe.health", 31.0);
        d.set("foe.max", 52.0);
        d.set("boss.name", "Old Sorrel");
        d.set("boss.level", 12.0);
        d.set("boss.health", 410.0);
        d.set("boss.max", 640.0);
        d.set("spells.count", 8.0);
        d.set("mount.name", "Hazel");
        d.set("mount.gait_word", "Cantering");
        d.set("mount.gait", 3.0);
        d.set("mount.wind", 64.0);
        d.set("mount.wind_max", 100.0);
        d.set("mount.blown", 0.0);
    }
    let map = village();
    // Your other horse, ahead and to the left: a horseshoe on the compass and map.
    let horse_at = map.player.map_or(DVec3::ZERO, |p| p.at) + DVec3::new(40.0, 0.0, 62.0);
    app.world.insert_resource(map);
    app.world.spawn((
        Marker {
            title: "Bracken".into(),
            subtitle: "Lent".into(),
            icon: "gilt_status_horse".into(),
            style: "map".into(),
            ..Default::default()
        },
        WorldAnchor {
            position: horse_at,
            ..Default::default()
        },
    ));
    app.world.spawn((
        Marker {
            title: "The old temple".into(),
            subtitle: "The Hidden Cult".into(),
            icon: "marker_quest".into(),
            ..Default::default()
        },
        WorldAnchor {
            position: DVec3::new(-330.0, 0.0, 775.0),
            ..Default::default()
        },
    ));
    let hud = El::new()
        .class("screen")
        .with_style(|s| s.pick(Pick::Ignore))
        .child(blocks::compass("gilt_compass"))
        .child(blocks::vitals(&Vitals {
            id: "gilt_who",
            portrait: "portrait:hood",
            level: "Lv. {rpg.level}",
            name: "{rpg.name}",
            epithet: "Light Fingers",
            bars: [
                Vital {
                    bind: "rpg.health",
                    max: "rpg.health_max",
                    dark: 0x4e100e,
                    lit: 0x8e2822,
                },
                Vital {
                    bind: "rpg.mana",
                    max: "rpg.mana_max",
                    dark: 0x1b2a4a,
                    lit: 0x5a6690,
                },
                Vital {
                    bind: "rpg.stamina",
                    max: "rpg.stamina_max",
                    dark: 0xa06a26,
                    lit: 0xc8943f,
                },
            ],
            statuses: &[
                ("s_quest", "gilt_status_quest"),
                ("s_hurt", "gilt_status_hurt"),
                ("s_load", "gilt_status_load"),
                ("s_level", "gilt_status_level"),
            ],
        }))
        .child(blocks::mount("gilt_mount", "mount"))
        .child(blocks::map_block(
            "gilt_when",
            "gilt_minimap",
            "gilt_sky",
            "{rpg.time}",
            "{rpg.place}",
        ))
        .child(
            blocks::quest(
                "gilt_quest",
                "gilt_quest_dist",
                "{quest.title}",
                "{quest.step}",
                "{rpg.quest_dist}",
            )
            .with_style(|s| s.opacity(1.0)),
        )
        .child(blocks::hotbar("gilt_spells", "spells", 8))
        .child(blocks::boss_bar("gilt_boss", "boss"))
        // The boss bar and the foe frame share the place under the compass: shown apart.
        .child(blocks::foe_frame("gilt_foe", "foe"));
    let spawn = |app: &mut App, key: &str, layer: i32, el: &El| {
        if let Err(e) = engine_ui::screens::spawn_screen(&mut app.world, screen(key, layer), el) {
            eprintln!("{key}: {e}");
        }
    };
    spawn(
        &mut app,
        "gilt_back",
        -10,
        &backdrop(has_picture, w as f32 * 1080.0 / h as f32),
    );
    let shot = |app: &mut App, name: &str| {
        let path = dir.join(name);
        match capture_now(&mut app.world, &path) {
            Ok(_) => println!("wrote {}", path.display()),
            Err(e) => eprintln!("{name}: {e}"),
        }
    };
    // The title screen alone (GILT_TITLE), over the backdrop.
    if std::env::var("GILT_TITLE").is_ok() {
        let rows = [
            ("t_continue", "gilt_continue", "Continue", ""),
            ("t_new", "gilt_new", "New Game", ""),
            ("t_load", "gilt_load", "Load Game", ""),
            ("t_settings", "gilt_settings", "Settings", ""),
            ("t_quit", "gilt_exit", "Quit", ""),
        ];
        let resume = blocks::Resume {
            who: "Wren, level 3".into(),
            at: "Day 4, 7:30 at Ostrow farm".into(),
            played: "2 h 14 min played".into(),
            picture: std::env::var("GILT_PIC").unwrap_or_default(),
        };
        let title = El::new().class("screen").child(blocks::title(
            "Every story starts in the valley",
            "The Valley",
            "A working title. The world, its cities and its people are in the wiki.",
            &rows,
            Some(&resume),
        ));
        spawn(&mut app, "gilt_title", 0, &title);
        app.update_n(40);
        shot(&mut app, "gilt_title.png");
        return;
    }
    // The orbit map (FLIGHT_MAP): a trip to the Moon, from above and then tilted.
    if std::env::var("FLIGHT_MAP").is_ok() {
        use engine_core::math::Vec3;
        use engine_ui::style::Position;
        let arr = |v: Vec3| serde_json::json!([v.x, v.y, v.z]);
        let on = |r: f32, a: f32| Vec3::new(r * a.cos(), 0.0, -r * a.sin());
        let (re, rm, d_moon) = (6.371e6_f32, 1.737e6_f32, 3.844e8_f32);
        let park = re + 180e3;
        let burn_a = 0.6_f32;
        // Transfer ellipse from the burn point out to the Moon.
        let ra = d_moon * 0.99;
        let (a, e) = ((park + ra) * 0.5, (ra - park) / (ra + park));
        let moon_a = burn_a + std::f32::consts::PI - 0.035;
        let moon = Vec3::new(d_moon * moon_a.cos(), 0.0, -d_moon * moon_a.sin());
        let soi = 6.6e7_f32;
        let mut earth_leg: Vec<Vec3> = (0..=12)
            .map(|k| on(park, burn_a * k as f32 / 12.0))
            .collect();
        let mut th = 0.0_f32;
        while th < 3.2 {
            let r = a * (1.0 - e * e) / (1.0 + e * th.cos());
            let p = on(r, burn_a + th);
            earth_leg.push(p);
            if (p - moon).length() < soi {
                break;
            }
            th += if r < 3e7 { 0.02 } else { 0.006 };
        }
        // A fly-by round the Moon, closest 110 km over it.
        let rp = rm + 110e3;
        let eh = 1.9_f32;
        let pl = rp * (1.0 + eh);
        let entry = *earth_leg.last().unwrap();
        let rel = entry - moon;
        let phi_soi = ((pl / soi - 1.0) / eh).clamp(-1.0, 1.0).acos();
        let rot = f32::atan2(-rel.z, rel.x) + phi_soi;
        let mut moon_leg = Vec::new();
        let mut phi = -phi_soi;
        while phi <= phi_soi {
            let r = pl / (1.0 + eh * phi.cos());
            moon_leg.push(moon + on(r, rot + phi));
            phi += 0.005;
        }
        let ship = on(park, 0.0);
        {
            let mut d = app.world.resource_mut::<UiData>();
            d.set(
                "flight.map.bodies",
                serde_json::json!([
                    {"name": "Earth", "pos": [0.0, 0.0, 0.0], "radius": re, "kind": "planet"},
                    {"name": "Moon", "pos": arr(moon), "radius": rm, "kind": "moon"}
                ]),
            );
            d.set(
                "flight.map.ship",
                serde_json::json!({"pos": arr(ship), "vel": [0.0, 0.0, -7790.0]}),
            );
            let pts = |v: &[Vec3]| serde_json::Value::Array(v.iter().map(|p| arr(*p)).collect());
            let ap = on(ra, burn_a + std::f32::consts::PI);
            let pe_moon = moon + on(rp, rot);
            d.set(
                "flight.map.legs",
                serde_json::json!([
                    {"body": "Earth", "points": pts(&earth_leg),
                     "ap": {"pos": arr(ap), "height": ra - re, "in": 268_000.0},
                     "pe": {"pos": arr(on(park, burn_a)), "height": 180e3, "in": 540.0}},
                    {"body": "Moon", "points": pts(&moon_leg),
                     "pe": {"pos": arr(pe_moon), "height": 110e3, "in": 262_000.0}}
                ]),
            );
            d.set("flight.map.target", serde_json::json!({"name": "Moon"}));
            d.set(
                "flight.map.burns",
                serde_json::json!([
                    {"name": "Trans-lunar injection", "at": 540.0,
                     "pos": arr(on(park, burn_a)), "dv": [3150.0, 0.0, 0.0]},
                    {"name": "Lunar orbit insertion", "at": 262_000.0,
                     "pos": arr(pe_moon), "dv": [0.0, 0.0, 860.0]}
                ]),
            );
        }
        let map = |pitch: f32, yaw: f32, selected: i32| engine_ui::flight::orbit::FlightOrbitMap {
            pitch,
            yaw,
            selected,
            ..Default::default()
        };
        let screen = |m: engine_ui::flight::orbit::FlightOrbitMap| {
            El::new().class("screen").child(
                El::new()
                    .paint("flight_orbit_map")
                    .attach("FlightOrbitMap", &m)
                    .with_style(|s| {
                        s.position(Position::Absolute)
                            .left(370.0)
                            .top(150.0)
                            .size(1180.0, 760.0)
                    }),
            )
        };
        spawn(&mut app, "flight_map", 0, &screen(map(90.0, 0.0, 0)));
        app.update_n(30);
        shot(&mut app, "flight_map.png");
        // Turn the same map: tilted with the Moon's burn picked, then closed in on the Moon.
        let set = |app: &mut App, pitch: f32, yaw: f32, selected: i32, focus: &str| {
            let mut q = app
                .world
                .query::<&mut engine_ui::flight::orbit::FlightOrbitMap>();
            for mut m in q.iter_mut(&mut app.world) {
                (m.pitch, m.yaw, m.selected, m.focus) = (pitch, yaw, selected, focus.into());
            }
        };
        set(&mut app, 38.0, 24.0, 1, "");
        app.update_n(30);
        shot(&mut app, "flight_map_tilt.png");
        set(&mut app, 70.0, 0.0, 1, "Moon");
        app.update_n(30);
        shot(&mut app, "flight_map_moon.png");
        return;
    }
    // Flight instruments (FLIGHT): a rocket climbing east, banked a little, at x5 warp.
    if std::env::var("FLIGHT").is_ok() {
        use engine_core::math::{Mat3, Quat, Vec3};
        use engine_ui::style::Position;
        let sph = |lat: f32, hdg: f32| {
            let (lat, hdg) = (lat.to_radians(), hdg.to_radians());
            Vec3::new(lat.cos() * hdg.sin(), lat.sin(), -lat.cos() * hdg.cos())
        };
        let nose = sph(38.0, 92.0);
        let up = (Vec3::Y - nose * nose.dot(Vec3::Y)).normalize();
        let top = Quat::from_axis_angle(nose, 12f32.to_radians()) * up;
        let q = Quat::from_mat3(&Mat3::from_cols(nose.cross(top), nose, top));
        let pro = sph(31.0, 90.0);
        let radial = (Vec3::Y - pro * pro.dot(Vec3::Y)).normalize();
        let normal = radial.cross(pro);
        let arr = |v: Vec3| serde_json::json!([v.x, v.y, v.z]);
        {
            let mut d = app.world.resource_mut::<UiData>();
            d.set("flight.nav.att", serde_json::json!([q.x, q.y, q.z, q.w]));
            d.set("flight.nav.prograde", arr(pro));
            d.set("flight.nav.radial", arr(radial));
            d.set("flight.nav.normal", arr(normal));
            d.set("flight.nav.maneuver", arr(sph(26.0, 104.0)));
            d.set("flight.nav.mode", "Surface");
            d.set("flight.nav.speed", 1287.4);
            d.set("flight.nav.throttle", 0.85);
            let part = |k: &str, n: u32| serde_json::json!({"kind": k, "count": n});
            d.set(
                "flight.stages",
                serde_json::json!([
                    {"name": "Stage 1", "dv": 2936.0, "fuel": 0.42, "active": true,
                     "parts": [part("engine", 5), part("booster", 4)]},
                    {"name": "Stage 2", "dv": 4120.0, "fuel": 1.0,
                     "parts": [part("decoupler", 1), part("engine", 1)]},
                    {"name": "Stage 3", "dv": 3150.0, "fuel": 1.0,
                     "parts": [part("fairing", 2), part("radial_decoupler", 2), part("engine", 1)]},
                    {"name": "Stage 4", "dv": 0.0, "fuel": 0.0,
                     "parts": [part("decoupler", 1), part("parachute", 3), part("legs", 4)]}
                ]),
            );
            d.set("flight.gauge.fuel", 0.42);
            d.set("flight.gauge.mono", 0.9);
            d.set("flight.gauge.elec", 0.18);
            d.set("flight.warp.index", 2.0);
            d.set("flight.warp.rails", false);
        }
        let at = |el: El, l: f32, t: f32, w: f32, h: f32| {
            el.with_style(move |s| {
                s.position(Position::Absolute)
                    .left(l)
                    .top(t)
                    .size(w, h)
                    .pick(Pick::Ignore)
            })
        };
        let wide = w as f32 * 1080.0 / h as f32;
        let (bw, bh) = (300.0, 346.0);
        let bl = (wide - bw) * 0.5;
        let screen = El::new()
            .class("screen")
            .child(at(
                El::new().paint("flight_navball").attach(
                    "FlightNavball",
                    &engine_ui::flight::FlightNavball::default(),
                ),
                bl,
                1080.0 - bh - 14.0,
                bw,
                bh,
            ))
            .child(at(
                El::new()
                    .paint("flight_gauges")
                    .attach("FlightGauges", &engine_ui::flight::FlightGauges::default()),
                bl + bw + 18.0,
                1080.0 - 226.0 - 24.0,
                132.0,
                226.0,
            ))
            .child(at(
                El::new()
                    .paint("flight_stages")
                    .attach("FlightStages", &engine_ui::flight::FlightStages::default()),
                24.0,
                1080.0 - 250.0 - 24.0,
                360.0,
                250.0,
            ))
            .child(at(
                El::new()
                    .paint("flight_warp")
                    .attach("FlightWarp", &engine_ui::flight::FlightWarp::default()),
                24.0,
                24.0,
                440.0,
                44.0,
            ));
        // Engine-mount chips: the ring layouts the vehicle creator offers.
        let mut chips = El::new().class("row").with_style(|s| s.gap(8.0));
        for (i, rings) in [
            vec![1],
            vec![2],
            vec![3],
            vec![4],
            vec![1, 4],
            vec![1, 6],
            vec![1, 8],
            vec![1, 12],
            vec![6, 24],
            vec![3, 10, 20],
        ]
        .into_iter()
        .enumerate()
        {
            chips = chips.child(
                El::new()
                    .with_style(|s| {
                        s.size(40.0, 34.0)
                            .padding(3.0)
                            .radius(6.0)
                            .background(Fill::Solid(Color::hexa(0x0b141ee6)))
                    })
                    .child(
                        El::new()
                            .paint("flight_rings")
                            .attach(
                                "FlightRings",
                                &engine_ui::flight::FlightRings { rings, lit: i == 4 },
                            )
                            .with_style(|s| s.fill_parent()),
                    ),
            );
        }
        let screen = screen.child(at(chips, 24.0, 86.0, 600.0, 34.0));
        spawn(&mut app, "flight", 0, &screen);
        app.update_n(30);
        shot(&mut app, "flight.png");
        return;
    }
    // Aiming reticles (GILT_RETICLE): slack, drawn and ready, shaking, a gun loading.
    if std::env::var("GILT_RETICLE").is_ok() {
        let states: [(f32, u8, f32); 5] = [
            (58.0, 0, -1.0),
            (36.0, 0, -1.0),
            (22.0, 1, -1.0),
            (22.0, 2, -1.0),
            (30.0, 3, 0.62),
        ];
        let mut row = El::new()
            .class("row")
            .with_style(|s| s.gap(40.0).align_items(engine_ui::style::Align::Center));
        for (spread, tone, fill) in states {
            row = row.child(
                El::new()
                    .paint("gilt_reticle")
                    .attach(
                        "GiltReticle",
                        &engine_ui::gilt::GiltReticle { spread, tone, fill },
                    )
                    .with_style(|s| s.size(120.0, 120.0)),
            );
        }
        let screen = El::new()
            .class("screen")
            .with_style(|s| s.center())
            .child(row);
        spawn(&mut app, "gilt_reticle", 0, &screen);
        app.update_n(30);
        shot(&mut app, "gilt_reticle.png");
        return;
    }
    // The orders wheel in gilt (GILT_WHEEL): closed over nothing, then pointed at a slot.
    if std::env::var("GILT_WHEEL").is_ok() {
        let item = |id: &str, icon: &str, label: &str, kind: &str, detail: &str| {
            serde_json::json!({"id": id, "icon": icon, "label": label, "kind": kind,
                "details": [detail], "action": format!("party.order:{id}"), "instant": true})
        };
        let items = serde_json::json!([
            item(
                "follow",
                "gilt_order_follow",
                "Follow me",
                "Everyone",
                "Walk behind you, fight beside you."
            ),
            item(
                "wait",
                "gilt_order_wait",
                "Wait here",
                "Everyone",
                "Hold here; home after three days."
            ),
            item(
                "attack",
                "gilt_order_attack",
                "Attack",
                "The one in front of you",
                "Then follow again."
            ),
            item(
                "party",
                "gilt_character",
                "Party",
                "Approval, wages, packs",
                "Tap G for this."
            ),
        ]);
        if let Err(e) = engine_ui::screens::show(
            &mut app.world,
            "wheel",
            &serde_json::json!({"items": items}),
        ) {
            eprintln!("wheel: {e}");
        }
        app.update_n(40);
        shot(&mut app, "gilt_wheel.png");
        let mut q = app.world.query::<&mut engine_ui::wheel::WheelView>();
        for mut v in q.iter_mut(&mut app.world) {
            v.hovered = Some(1);
            v.pointer = Some(std::f32::consts::TAU / 4.0);
        }
        app.update_n(30);
        shot(&mut app, "gilt_wheel_hover.png");
        return;
    }
    spawn(&mut app, "gilt_hud", 0, &hud);
    app.update_n(40);
    // The boss bar, then the foe frame in its place (a game shows one at a time).
    let show = |app: &mut App, id: &str, on: f32| {
        if let Some(root) = engine_ui::screens::find_screen(&mut app.world, "gilt_hud")
            && let Some(e) = engine_ui::screens::find_in(&app.world, root, id)
            && let Some(mut n) = app.world.get_mut::<engine_ui::node::Node>(e)
        {
            n.style.opacity = Some(on);
            n.style.transition = Some(0.0);
        }
    };
    show(&mut app, "gilt_boss", 1.0);
    app.update_n(20);
    shot(&mut app, "gilt_hud.png");
    show(&mut app, "gilt_boss", 0.0);
    show(&mut app, "gilt_foe", 1.0);
    app.update_n(20);
    shot(&mut app, "gilt_foe.png");
    let menu = El::new()
        .class("screen")
        .with_style(|s| s.pick(Pick::Ignore))
        .child(blocks::menu_ground(MENU.len()))
        .child(blocks::menu("menu_rows", &MENU, 7));
    spawn(&mut app, "gilt_menu", 1, &menu);
    app.update_n(40);
    shot(&mut app, "gilt_menu.png");
    // The map sheet (as the RPG's map screen frames it), over the menu.
    let sheet = El::new()
        .class("screen")
        .with_style(|s| s.center().bg(engine_ui::color::Color::hexa(0x050403e0)))
        .child(
            engine_ui::kit::meridian::plate()
                .class("col")
                .with_style(|s| s.padding(14.0))
                .child(
                    El::new()
                        .with_style(|s| s.size(1240.0, 820.0))
                        .paint("local_map")
                        .attach(
                            "LocalMapView",
                            &engine_ui::localmap::LocalMapView {
                                span_m: 120.0,
                                ..Default::default()
                            },
                        ),
                ),
        );
    spawn(&mut app, "gilt_map", 2, &sheet);
    app.update_n(40);
    shot(&mut app, "gilt_map.png");
    // A world map from a JSON file (GILT_WORLDMAP), whole.
    if let Some(m) = std::env::var("GILT_WORLDMAP")
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str::<engine_ui::worldmap::WorldMap>(&t).ok())
    {
        let [lo, hi] = m.bounds;
        let center = [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5];
        let span = std::env::var("GILT_SPAN")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(150_000.0);
        let at = std::env::var("GILT_AT").ok().and_then(|s| {
            let (x, z) = s.split_once(',')?;
            Some([x.parse().ok()?, z.parse().ok()?])
        });
        engine_ui::worldmap::WorldMap::set(&mut app.world, m);
        let sheet = El::new()
            .class("screen")
            .with_style(|s| s.center().bg(engine_ui::color::Color::hexa(0x050403f0)))
            .child(
                engine_ui::kit::meridian::plate()
                    .class("col")
                    .with_style(|s| s.padding(14.0))
                    .child(
                        El::new()
                            .with_style(|s| s.size(1240.0, 820.0))
                            .paint("world_map")
                            .attach(
                                "LocalMapView",
                                &engine_ui::localmap::LocalMapView {
                                    span_m: span,
                                    span_range: [1_500.0, 260_000.0],
                                    center: Some(at.unwrap_or(center)),
                                    ..Default::default()
                                },
                            ),
                    ),
            );
        spawn(&mut app, "gilt_world", 3, &sheet);
        app.update_n(60);
        shot(&mut app, "gilt_world.png");
    }
}
