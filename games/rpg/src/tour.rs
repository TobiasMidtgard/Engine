//! `--tour <dir>`: shoots every screen headless, at 2560x1440 by default: the title, making a
//! character (two origins), play in the yard, inside the farmhouse (the farmer at work), the
//! inventory, the character sheet, the journal (the first quest), the saves, a quickload,
//! the pause menu and the map; then the opening's places: the sheepfold, the tavern from the
//! street, its common room, bar, kitchen, cellar, rooms upstairs, the coal store's door opened,
//! Halfbell and the Burnt Mill; last a conversation, waiting, trade and training; then the
//! Valley hand's dawn at the sheepfold, Halfbell's notice board and its screen, and the world
//! map; then the West End through a day (the lane in the morning, the smithy, the green at
//! noon, a cottage and Halfbell's bunks asleep at night) and the market's keepers. Each shot
//! waits for the people to be built.

use std::path::PathBuf;

use engine::core::time::TimeSource;
use engine::prelude::*;
use engine_character::BuiltCharacter;
use serde_json::json;

use crate::flow::{self, hero};
use crate::{saves, stage};

struct Step {
    name: &'static str,
    enter: fn(&mut World),
    /// Frames to wait after `enter` (and after the hero is built) before the shot.
    frames: u32,
    /// Run just before the shot.
    check: Option<fn(&mut World)>,
}

/// Where the tour is.
#[derive(Resource, Debug, Clone)]
pub struct Tour {
    pub dir: PathBuf,
    /// Shoot only the steps whose names start with one of these (`--shots 05,09`); the others
    /// still run, a few frames each. Empty: all.
    pub only: Vec<String>,
    /// Start at the step whose name starts with this (`--from 32`); those before it are left
    /// out but for [`SETUP`].
    pub from: Option<String>,
    step: usize,
    waited: u32,
    entered: bool,
    shot: bool,
    /// Frames this step has waited for people to be built (a body that never comes is given
    /// up on after a while, so the tour still ends).
    unbuilt: u32,
}

fn call(world: &mut World, name: &str, args: serde_json::Value) {
    if let Err(e) = engine::core::registry::call_api(world, name, args) {
        tracing::warn!("tour: {name}: {e}");
    }
}

fn steps() -> Vec<Step> {
    vec![
        Step {
            name: "01_title",
            enter: flow::show_title,
            frames: 50,
            check: None,
        },
        Step {
            name: "02_create_valley_hand",
            enter: flow::new_game,
            frames: 40,
            check: None,
        },
        Step {
            name: "03_create_lamplighter",
            enter: |w| {
                let _ = flow::creation_action(w, "origin:lamplighter");
                let _ = flow::creation_action(w, "point:agility");
                let _ = flow::creation_action(w, "keepsake:lucky_chit");
                let _ = flow::creation_action(w, "face:random");
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "04_play_yard",
            enter: |w| {
                let _ = flow::creation_action(w, "origin:valley_hand");
                let _ = flow::begin(w);
                let feet = w.resource::<stage::Site>().at(stage::SPAWN);
                let _ = flow::spawn_hero(w, feet);
                // A line as Audio would hand it to the subtitles (until voices exist).
                w.insert_resource(engine::world::Subtitles {
                    lines: vec![engine::world::HeardLine {
                        speaker_name: crate::farmer::FARMER.into(),
                        text: "Mind the gate, it sticks. Come in, the kettle's on.".into(),
                        age_s: 1.0,
                        secs: 4.0,
                        loudness: 0.9,
                        direction: Vec3::new(-0.6, 0.0, -1.0),
                        ..Default::default()
                    }],
                    version: 1,
                });
            },
            frames: 70,
            check: None,
        },
        Step {
            name: "05_farmhouse",
            enter: |w| {
                // Through the door, looking across the room at Ostrow at his bench under the
                // east window (and the first quest's "Find Ostrow" done by it).
                // Looking north-east past the table toward the hearth: he stands right of the
                // middle at his bench under the east window, the front wall out of the frame.
                w.insert_resource(engine::world::Subtitles::default());
                let feet = w.resource::<stage::Site>().at(DVec3::new(-8.6, 0.21, -8.4));
                if let Ok(h) = flow::spawn_hero(w, feet) {
                    flow::face(w, h, Vec3::new(0.819, 0.0, -0.574));
                }
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "06_inventory",
            enter: |w| {
                call(w, "rpg.give", json!({"item": "arming_sword", "count": 1}));
                call(w, "rpg.equip", json!({"item": "arming_sword"}));
                call(w, "rpg.give", json!({"item": "apple", "count": 3}));
                call(w, "rpg.give", json!({"item": "healing_potion", "count": 2}));
                call(w, "rpg.give", json!({"item": "leather", "count": 4}));
                let _ = engine_ui::screens::show(
                    w,
                    "inventory",
                    &json!({"owner": engine_movement::play::PILOT_NAME}),
                );
            },
            frames: 24,
            check: None,
        },
        Step {
            name: "07_character_sheet",
            enter: |w| {
                engine_ui::screens::hide_all(w, &["rpg_hud"], true);
                for (skill, xp, n) in [
                    ("athletics", 30.0, 40),
                    ("one_handed_blades", 25.0, 30),
                    ("sneak", 20.0, 20),
                    ("alchemy", 20.0, 10),
                ] {
                    for i in 0..n {
                        call(
                            w,
                            "rpg.use_skill",
                            json!({"skill": skill, "xp": xp, "difficulty": 30, "subject": format!("tour {i}")}),
                        );
                    }
                }
                let _ = engine_ui::screens::show(w, "skills", &json!({}));
            },
            frames: 24,
            check: None,
        },
        Step {
            name: "08_journal",
            enter: |w| {
                engine_ui::screens::hide_all(w, &["rpg_hud"], true);
                let _ = engine_ui::screens::show(w, "journal", &json!({}));
            },
            frames: 24,
            check: None,
        },
        Step {
            name: "09_saves",
            enter: |w| {
                engine_ui::screens::hide_all(w, &["rpg_hud"], true);
                let _ = saves::write(w, "save_1");
                let _ = saves::write(w, "quicksave");
                let _ = engine_ui::screens::show(w, "saves", &json!({"mode": "load"}));
            },
            frames: 24,
            check: None,
        },
        Step {
            name: "10_quickloaded",
            enter: quickload_start,
            frames: 30,
            check: Some(quickload_check),
        },
        Step {
            name: "11_pause",
            enter: |w| {
                engine_ui::screens::hide_all(w, &["rpg_hud"], true);
                let _ = engine_ui::screens::show(w, "pause", &json!({}));
            },
            frames: 20,
            check: None,
        },
        Step {
            name: "12_map",
            enter: |w| {
                engine_ui::screens::hide_all(w, &["rpg_hud"], true);
                crate::map::open(w);
            },
            frames: 30,
            check: None,
        },
        // The opening's places.
        Step {
            name: "13_sheepfold",
            enter: |w| {
                engine_ui::screens::hide_all(w, &["rpg_hud"], true);
                // From the open grass east of the fold, looking down over its wall at the
                // flock and the shepherd, the farm behind.
                at_place_pitched(
                    w,
                    crate::sheepfold::FOLD,
                    [10.5, 0.0, 5.0],
                    [-1.0, 0.0, -0.45],
                    4.5,
                    -0.32,
                );
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "14_tavern_street",
            // From down the street to the east: the steps and the landing up to the door.
            enter: |w| at_place_pitched(w, TAVERN, [7.0, 0.0, -12.5], [-0.5, 0.0, 1.0], 5.5, -0.02),
            frames: 40,
            check: None,
        },
        Step {
            name: "15_tavern_common",
            enter: |w| at_place(w, TAVERN, [-1.2, 2.5, -0.4], [-1.0, 0.0, 0.25], 2.6),
            frames: 40,
            check: None,
        },
        Step {
            name: "16_tavern_bar",
            enter: |w| at_place(w, TAVERN, [-3.6, 2.5, -1.0], [1.0, 0.0, 0.18], 2.4),
            frames: 40,
            check: None,
        },
        Step {
            name: "17_tavern_kitchen",
            enter: |w| {
                // From the table end: the cook at work, the hearth and flour on the back wall,
                // and the trap door lifted on the stair down.
                at_place(w, TAVERN, [5.5, 2.5, -1.9], [-0.25, 0.0, 1.0], 1.4);
                shoulder(w, 0.8, -0.24);
                // The trap door lifted on the stair down.
                let _ = engine::core::registry::call_api(
                    w,
                    "game.door",
                    serde_json::json!({"name": crate::tavern::TRAP_DOOR, "open": true}),
                );
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "18_tavern_cellar",
            enter: |w| at_place(w, TAVERN, [4.6, 0.05, 2.6], [-1.0, 0.0, -0.55], 2.4),
            frames: 40,
            check: None,
        },
        Step {
            name: "19_tavern_upstairs",
            // A room to let: the bed by the window, the chest at its foot.
            enter: |w| {
                at_place(w, TAVERN, [-4.6, 5.5, 0.0], [-0.3, 0.0, -1.0], 1.4);
                shoulder(w, 0.8, -0.22);
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "20_coal_store_door",
            enter: |w| {
                // The way out when the house burns: the back door opened with the use key.
                // From behind the house: the back door thrown open, the coal store and the
                // cellar beyond it.
                at_place_pitched(w, TAVERN, [-4.6, 0.0, 6.4], [-0.15, 0.0, -1.0], 2.6, -0.08);
                if let Some(door) = named(w, crate::tavern::BACK_DOOR)
                    && let Some(h) = hero(w)
                {
                    w.write_message(engine::world::Interact {
                        actor: h,
                        target: door,
                        from: DVec3::ZERO,
                    });
                }
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "21_halfbell",
            // From the road: the gate under its half bell, the yard and the common house.
            enter: |w| {
                at_place_pitched(
                    w,
                    crate::halfbell::HALFBELL,
                    [-22.0, 0.0, -5.5],
                    [1.0, 0.0, 0.3],
                    5.5,
                    -0.06,
                )
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "22_halfbell_common",
            enter: |w| {
                // From by the door: the long table, the hearth and the beds to rent.
                at_place(
                    w,
                    crate::halfbell::HALFBELL,
                    [7.4, 0.0, -4.8],
                    [0.58, 0.0, 0.81],
                    2.0,
                );
                shoulder(w, 0.6, -0.18);
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "23_burnt_mill",
            // From downstream, on the lake shore: the burnt mill, its wheel turning in the
            // stream on the right, the falls behind it and the gang's tents in the yard.
            enter: |w| at_mill(w, [-6.0, -1.9, 16.0], [0.3, 0.0, -1.0], 4.5, 0.1),
            frames: 40,
            check: None,
        },
        Step {
            name: "24_mill_cellar",
            // Sorrel's corner behind her flour sacks.
            enter: |w| {
                at_mill(w, [-1.6, 0.05, -1.4], [1.0, 0.0, 0.4], 1.8, -0.15);
                shoulder(w, 0.6, -0.15);
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "25_dialogue",
            enter: |w| {
                engine_ui::screens::hide_all(w, &["rpg_hud"], true);
                let tree = json!({
                    "start": "a",
                    "speakers": {"ostrow": {"name": "Ostrow", "title": "Farmer", "side": "right"}},
                    "nodes": {"a": {
                        "speaker": "ostrow",
                        "text": "Wood first, then we talk wages. The hatchet's on the block by the shed, and mind the edge, it bites.",
                        "choices": [
                            {"text": "I'll split your wood."},
                            {"text": "What does the work pay?"},
                            {"text": "Pay me half up front.", "tag": "Persuade", "chance": 0.45},
                            {"text": "Later."}
                        ]
                    }}
                });
                let _ = engine_ui::screens::show(w, "dialogue", &json!({"tree": tree, "speed": 0}));
            },
            frames: 24,
            check: None,
        },
        Step {
            name: "26_wait",
            enter: |w| {
                engine_ui::screens::hide_all(w, &["rpg_hud"], true);
                crate::hud::wait::open_wait(w);
                w.resource_mut::<crate::hud::wait::WaitState>().hours = 9;
                crate::hud::wait::refresh(w);
            },
            frames: 24,
            check: None,
        },
        Step {
            name: "27_trade",
            // The innkeeper's shelf (a stand-in one where her record gives her none).
            enter: |w| {
                engine_ui::screens::hide_all(w, &["rpg_hud"], true);
                let m = stand_in(w, "Wenna Kell");
                if w.get::<engine_rpg::Merchant>(m).is_none() {
                    w.entity_mut(m).insert(engine_rpg::Merchant {
                        stock: [
                            ("ration", 6),
                            ("ale", 8),
                            ("cheese_wedge", 4),
                            ("festival_bread", 5),
                            ("bandage", 3),
                            ("plain_hood", 1),
                            ("work_clothes", 1),
                            ("kitchen_knife", 2),
                        ]
                        .into_iter()
                        .map(|(i, n)| engine_rpg::Stack::new(i, n))
                        .collect(),
                        chits: 342,
                        buys: vec!["food".into(), "clothing".into(), "material".into()],
                        stocked: true,
                        ..Default::default()
                    });
                }
                purse_for_shots(w);
                call(w, "rpg.trade", json!({"merchant": "Wenna Kell"}));
            },
            frames: 24,
            check: None,
        },
        Step {
            name: "28_train",
            enter: |w| {
                engine_ui::screens::hide_all(w, &["rpg_hud"], true);
                let t = stand_in(w, "Hedd Mallory");
                if w.get::<engine_rpg::Trainer>(t).is_none() {
                    w.entity_mut(t).insert(engine_rpg::Trainer {
                        skills: vec![
                            "one_handed_blades".into(),
                            "shields".into(),
                            "unarmed".into(),
                            "athletics".into(),
                        ],
                        rank: 2,
                    });
                }
                purse_for_shots(w);
                call(
                    w,
                    "rpg.train",
                    json!({"trainer": "Hedd Mallory", "skill": "one_handed_blades"}),
                );
            },
            frames: 24,
            check: None,
        },
        Step {
            name: "29_dawn_fold",
            // The Valley hand's first morning: before light outside the sheepfold gate, the
            // flock bunched in the far corner, wolves over the wall.
            enter: |w| {
                engine_ui::screens::hide_all(w, &["rpg_hud"], true);
                if let Some(mut c) = w.get_resource_mut::<engine::world::GameClock>() {
                    c.set_hour(5.6);
                }
                let site = *w.resource::<stage::Site>();
                let (gate, inward) = crate::sheepfold::outside_gate(site);
                let local = site.local(gate);
                at_place_pitched(
                    w,
                    DVec3::ZERO,
                    [local.x - 1.5, 0.0, local.z + 1.2],
                    (inward + Vec3::new(0.0, 0.0, -0.25)).to_array(),
                    3.6,
                    -0.1,
                );
                let fold = site.at(crate::sheepfold::FOLD);
                for (i, (dx, dz)) in [(3.5, -2.5), (4.5, 1.0), (2.0, 3.0)]
                    .into_iter()
                    .enumerate()
                {
                    call(
                        w,
                        "npc.spawn_animal",
                        json!({"species": "wolf", "position": [fold.x + dx, fold.y, fold.z + dz], "herd": 41, "name": format!("Tour wolf {i}")}),
                    );
                }
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "30_notice_board",
            // Halfbell's notice board outside the gate, from the road.
            enter: |w| {
                if let Some(mut c) = w.get_resource_mut::<engine::world::GameClock>() {
                    c.set_hour(8.5);
                }
                at_place(
                    w,
                    crate::halfbell::HALFBELL,
                    [-17.6, 0.0, 4.9],
                    [1.0, 0.0, 0.45],
                    2.4,
                );
                shoulder(w, 0.7, -0.06);
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "31_notice_screen",
            enter: |w| {
                engine_ui::screens::hide_all(w, &["rpg_hud"], true);
                if let Err(e) = crate::notices::open(w, crate::halfbell::HALFBELL_NAME) {
                    tracing::warn!("tour: notice board: {e}");
                }
            },
            frames: 24,
            check: None,
        },
        Step {
            name: "32_world_map",
            enter: |w| {
                engine_ui::screens::hide_all(w, &["rpg_hud"], true);
                crate::map::open_world(w);
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "33_world_whole",
            // Zoomed out to the whole continent.
            enter: |w| {
                let mut q = w.query::<&mut engine_ui::localmap::LocalMapView>();
                for mut v in q.iter_mut(w) {
                    v.span_m = 150_000.0;
                    v.shown_span = 150_000.0;
                    v.center = Some([-15_000.0, -42_000.0]);
                }
            },
            frames: 20,
            check: None,
        },
        // The West End and its people through a day.
        Step {
            name: "40_westend_lane",
            // Half past nine: from the lane's mouth by the road from the square, up the lane
            // between the two rows, past the smithy and the bakery.
            enter: |w| {
                engine_ui::screens::hide_all(w, &["rpg_hud"], true);
                to_hour(w, 9.5);
                at_lane(w, [24.0, 1.2], [-1.0, -0.1], 5.0, -0.12);
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "41_westend_smithy",
            // Ten o'clock: just inside the smithy's open front, the smith at the anvil, the
            // forge's coals burning in the back corner under its bellows, the bench and its
            // tools on the right.
            enter: |w| {
                to_hour(w, 10.0);
                at_lane(w, [22.8, -7.2], [-1.0, -0.87], 1.8, -0.2);
                shoulder(w, 0.6, -0.2);
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "42_westend_green",
            // Noon: the green, the well and the shrine, neighbours at the well.
            enter: |w| {
                to_hour(w, 12.5);
                at_lane(w, [-9.5, 1.5], [0.75, 1.0], 5.0, -0.12);
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "43_westend_night",
            // Eleven at night inside the Lowes' house: four asleep in their beds along the
            // wall, the fire burning in the hearth.
            enter: |w| {
                to_hour(w, 23.0);
                at_house(w, "lowe", [2.6, 1.9], [-1.0, -0.6], 1.6, -0.3);
                shoulder(w, 0.7, -0.3);
            },
            frames: 60,
            check: Some(people_check),
        },
        Step {
            name: "44_halfbell_bunks",
            // Half past eleven: Halfbell's hands asleep in their bunks, the watchman out at
            // the gate.
            enter: |w| {
                to_hour(w, 23.5);
                at_place(
                    w,
                    crate::halfbell::HALFBELL,
                    [13.0, 0.0, -7.8],
                    [-1.0, 0.0, -0.45],
                    1.5,
                );
                shoulder(w, 0.6, -0.3);
            },
            frames: 60,
            check: Some(people_check),
        },
        Step {
            name: "45_market",
            // Ten the next morning: the market square's keepers at their stalls (stand-in
            // stalls on the yard's grass; the showcase's own in the Valley).
            enter: |w| {
                to_hour(w, 10.0);
                // From the fountain's side, between the coppersmith's and the greengrocer's.
                let site = *w.resource::<stage::Site>();
                let (at, out) = crate::village::stall_keeper(&site, -43.0);
                let feet = at - out * 6.5;
                at_place_pitched(
                    w,
                    DVec3::ZERO,
                    feet.to_array(),
                    out.as_vec3().to_array(),
                    5.0,
                    -0.1,
                );
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "46_westend_dusk",
            // Half past five in the evening, the sun low: up the lane from its mouth, smoke from
            // the cottages' chimneys going up against the sky.
            enter: |w| {
                to_hour(w, 17.5);
                at_lane(w, [27.0, 0.0], [-1.0, -0.04], 6.5, 0.06);
            },
            frames: 120,
            check: None,
        },
        Step {
            name: "46b_gilt_menu",
            // The same dusk with Esc pressed: the gilt menu down the left over the scene, the
            // HUD beside it (Tobias's picture of 12-07).
            enter: |w| {
                let _ = engine_ui::screens::show(w, "pause", &json!({}));
            },
            frames: 20,
            check: Some(|w| {
                let menu = engine_ui::screens::find_screen(w, "pause").is_some();
                let hud = engine_ui::screens::find_screen(w, "rpg_hud").is_some();
                tracing::info!("tour: 46b_gilt_menu: menu open {menu}, HUD beside it {hud}");
            }),
        },
        Step {
            name: "47_westend_hearth",
            // Half past eight: inside the Lowes' house, the fire in the open hearth lighting
            // the room, the logs and the flames on them, the sooty back of the firebox.
            enter: |w| {
                to_hour(w, 20.5);
                let Some(h) = crate::village::HOUSES.iter().find(|h| h.id == "lowe") else {
                    return;
                };
                // From the middle of the room toward the fireplace in the back corner, the
                // player stood aside so the camera looks past them into the firebox.
                let (hx, hz) = h.half();
                at_house(w, "lowe", [hx - 2.1, -hz + 2.3], [0.72, -1.0], 1.3, -0.16);
                shoulder(w, -0.75, -0.16);
            },
            frames: 90,
            check: None,
        },
        Step {
            name: "48_westend_lanterns",
            // Half past nine at night: down the lane under its lanterns, the player with a
            // lantern of their own hanging from the left hand.
            enter: |w| {
                to_hour(w, 21.5);
                call(w, "rpg.give", json!({"item": "lantern", "count": 1}));
                at_lane(w, [19.0, -0.6], [-1.0, 0.12], 3.2, 0.0);
                shoulder(w, 0.55, -0.06);
            },
            frames: 80,
            check: Some(lamps_check),
        },
        Step {
            name: "49_westend_shrine",
            // Ten at night: the shrine's candles burning on the altar before the standing stone.
            enter: |w| {
                to_hour(w, 22.0);
                at_lane(w, [2.0, 10.9], [0.0, 1.0], 1.3, -0.2);
                shoulder(w, -0.75, -0.2);
            },
            frames: 60,
            check: None,
        },
        // The farm's page again, on the West End: the lane, its houses, the smithy and the
        // shrine by name.
        Step {
            name: "50_map_village",
            enter: |w| {
                engine_ui::screens::hide_all(w, &["rpg_hud"], true);
                w.resource_mut::<crate::map::MapState>().world = false;
                crate::map::open(w);
                map_view(w, crate::village::lane(1.5, 0.0), 95.0);
            },
            frames: 30,
            check: None,
        },
        // Out to the Valley's places round the farm: the tavern, the West End, Halfbell and
        // the Burnt Mill.
        Step {
            name: "51_map_valley",
            enter: |w| map_view(w, DVec3::new(-55.0, 0.0, -100.0), 520.0),
            frames: 20,
            check: None,
        },
        // Two books open at their title pages and first pages: a herbal, then a manual with
        // a chapter heading.
        Step {
            name: "52_book",
            enter: |w| {
                engine_ui::screens::hide_all(w, &["rpg_hud"], true);
                crate::hud::book::open(w, "a_hedge_herbal");
            },
            frames: 24,
            check: None,
        },
        Step {
            name: "53_book_manual",
            enter: |w| {
                engine_ui::screens::hide_all(w, &["rpg_hud"], true);
                crate::hud::book::open(w, "the_spillward_rules");
            },
            frames: 24,
            check: None,
        },
        // People saying things over the fold: first only the subtitles (as before the
        // bubbles), then the bubbles over their heads.
        Step {
            name: "54_barks_before",
            enter: |w| {
                // Dawn, whatever the steps before it set (the HUD's before and after match).
                to_hour(w, 5.6);
                engine_ui::screens::hide_all(w, &["rpg_hud"], true);
                w.resource_mut::<engine_ui::bubbles::SpeechBubbles>()
                    .enabled = false;
                sight_shown(w, false);
                at_place_pitched(
                    w,
                    crate::sheepfold::FOLD,
                    [10.5, 0.0, 5.0],
                    [-1.0, 0.0, -0.45],
                    4.5,
                    -0.2,
                );
                barks(w);
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "55_barks",
            enter: |w| {
                w.resource_mut::<engine_ui::bubbles::SpeechBubbles>()
                    .enabled = true;
                sight_shown(w, true);
                barks(w);
            },
            frames: 20,
            check: None,
        },
        // A check the rules rolled before it showed: its odds and their parts under the
        // choice, then the outcome over the answer.
        Step {
            name: "56_check",
            enter: |w| {
                engine_ui::screens::hide_all(w, &["rpg_hud"], true);
                let tree = json!({
                    "start": "a",
                    "speakers": {
                        "ostrow": {"name": "Ostrow", "title": "Farmer", "side": "right"},
                        "me": {"name": "You", "side": "left"}
                    },
                    "nodes": {
                        "a": {
                            "speaker": "ostrow",
                            "text": "Wood first, then we talk wages. The hatchet's on the block by the shed, and mind the edge, it bites.",
                            "choices": [
                                {"text": "I'll split your wood.", "next": "yes"},
                                {"text": "What does the work pay?", "next": "yes"},
                                {"text": "Pay me half up front.", "tag": "Persuade", "chance": 0.45, "result": true,
                                 "roll": "rolled 31 of 100 against 45%",
                                 "parts": [
                                     {"why": "Persuasion 22", "value": 22},
                                     {"why": "Presence 5", "value": 0},
                                     {"why": "he likes you", "value": 6},
                                     {"why": "what you ask", "value": -30}
                                 ],
                                 "next": "half", "fail": "no"},
                                {"text": "Later."}
                            ]
                        },
                        "half": {"speaker": "ostrow", "text": "Half. Fair enough, you've an honest face. Here, six chits, and the rest when the pile's stacked.", "next": null},
                        "no": {"speaker": "ostrow", "text": "Up front? Split it first.", "next": null},
                        "yes": {"speaker": "ostrow", "text": "Good.", "next": null}
                    }
                });
                let _ = engine_ui::screens::show(w, "dialogue", &json!({"tree": tree, "speed": 0}));
            },
            frames: 24,
            check: None,
        },
        Step {
            name: "57_check_outcome",
            enter: |w| call(w, "dialogue.choose", json!({"index": 2})),
            frames: 20,
            check: None,
        },
        // The grapple's sight on the fold's wall, Movement's own reticle first.
        Step {
            name: "58_grapple_before",
            enter: |w| {
                engine_ui::screens::hide_all(w, &["rpg_hud"], true);
                let _ = engine_ui::screens::show(w, "rpg_hud", &json!({}));
                sight_shown(w, false);
                at_place_pitched(
                    w,
                    crate::sheepfold::FOLD,
                    [8.0, 0.0, 3.0],
                    [-1.0, 0.0, -0.3],
                    3.2,
                    -0.12,
                );
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "59_grapple",
            enter: |w| sight_shown(w, true),
            frames: 20,
            check: None,
        },
        Step {
            name: "59b_gilt_menu",
            // The same dawn by the fold with Esc pressed: the gilt menu beside the HUD.
            enter: |w| {
                let _ = engine_ui::screens::show(w, "pause", &json!({}));
            },
            frames: 20,
            check: None,
        },
        Step {
            name: "60_fold_dog_morning",
            // Eight in the morning: the farm dog lets the flock out through the field gate in
            // the fold's south wall and drives it down to the pasture, seen from the west with
            // the gate on the left and the pasture on the right. The dawn's wolves (step 29 and
            // the quest's) are gone by now.
            enter: |w| {
                engine_ui::screens::hide_all(w, &["rpg_hud"], true);
                let wolves: Vec<Entity> = w
                    .query::<(Entity, &engine_npc::wildlife::Animal)>()
                    .iter(w)
                    .filter(|(_, a)| a.species == engine_npc::wildlife::Species::Wolf)
                    .map(|(e, _)| e)
                    .collect();
                for e in wolves {
                    w.despawn(e);
                }
                to_hour(w, 8.1);
                at_place_pitched(
                    w,
                    crate::sheepfold::FOLD,
                    [-10.0, 0.0, 22.0],
                    [1.0, 0.0, -0.45],
                    7.5,
                    -0.16,
                );
            },
            frames: 200,
            check: None,
        },
        Step {
            name: "61_river_road",
            // Mid-morning on the river road, halfway from the farm: the road running south
            // across the Valley to Halfbell's walls.
            enter: |w| {
                to_hour(w, 10.0);
                at_place_pitched(
                    w,
                    DVec3::ZERO,
                    [-63.0, 0.0, -113.0],
                    [-0.3, 0.0, -1.0],
                    6.0,
                    -0.08,
                );
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "62_bell_road",
            // The Bell Road along the flats south of the lake, the Burnt Mill at its end under
            // the falls.
            enter: |w| {
                to_hour(w, 10.0);
                at_place_pitched(
                    w,
                    DVec3::ZERO,
                    [25.0, 2.3, -245.0],
                    [1.0, 0.0, -0.12],
                    6.0,
                    0.04,
                );
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "63_halfbell_lockup",
            // Evening in Halfbell's lockup, the cell's barred door shut and locked: the
            // prisoner's view out through the bars to the guard's stool, keys and lantern.
            enter: |w| {
                to_hour(w, 20.0);
                if let Some(door) = named(w, crate::halfbell::CELL_DOOR) {
                    if let Some(mut p) = w.get_mut::<engine::world::Portal>(door) {
                        p.open = 0.0;
                    }
                    if let Some(mut h) = w.get_mut::<crate::doors::Hinged>(door) {
                        h.locked = true;
                    }
                }
                at_place_pitched(
                    w,
                    crate::halfbell::HALFBELL,
                    [1.75, 0.0, -8.85],
                    [-0.9, 0.0, -0.45],
                    0.8,
                    -0.1,
                );
                shoulder(w, 0.3, -0.12);
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "64_lockup_pick",
            // The same evening and view as 63, with picks in the pocket: the locked cell door
            // now offers its lock (before, a locked door did nothing).
            enter: |w| {
                lock_the_cell(w);
                call(w, "rpg.give", json!({"item": "lockpicks", "count": 6}));
                at_place_pitched(
                    w,
                    crate::halfbell::HALFBELL,
                    [1.75, 0.0, -8.85],
                    [-0.9, 0.0, -0.45],
                    0.8,
                    -0.1,
                );
                shoulder(w, 0.3, -0.12);
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "65_lock_screen",
            // The lock screen on the cell door: two pins set, the third binding and lifted to
            // the shear line, the line glowing.
            enter: |w| {
                if let Some(door) = named(w, crate::halfbell::CELL_DOOR)
                    && let Err(e) = crate::thief::open_lock_screen(w, door)
                {
                    tracing::warn!("tour: lock screen: {e}");
                }
                if let Some(mut p) = w.get_resource_mut::<crate::thief::Picking>() {
                    let s = &mut p.session;
                    for _ in 0..2 {
                        if let Some(b) = s.binding() {
                            s.set[b] = true;
                            s.lift[b] = s.shear[b];
                        }
                    }
                    if let Some(b) = s.binding() {
                        s.move_to(b);
                        s.lift[b] = s.shear[b] + s.window * 0.3;
                        s.lifting = true;
                        s.note = Some(engine_rpg::thievery::PickNote::AtLine);
                    }
                    p.said = "It gives at the line. Let go.".into();
                    p.said_tone = 1;
                    p.still = true;
                }
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "66_pockets_prompt",
            // Night at Halfbell's gate: Hob Garrow on watch, looking out at the road, the
            // player crouched behind him. E offers his pockets.
            enter: |w| {
                to_hour(w, 22.5);
                crouch(w, true);
                guard_at_gate(w);
                at_place_pitched(
                    w,
                    crate::halfbell::HALFBELL,
                    [-10.75, 0.0, 0.9],
                    [-1.0, 0.0, 0.05],
                    2.1,
                    -0.16,
                );
            },
            frames: 90,
            check: Some(guard_at_gate),
        },
        Step {
            name: "67_pockets_screen",
            // His pockets: the purse, the cell key, his spear in hand; each with its chance.
            enter: |w| {
                guard_at_gate(w);
                if let Some(hob) = named(w, "Hob Garrow")
                    && let Err(e) = crate::thief::open_pockets(w, hob)
                {
                    tracing::warn!("tour: pockets: {e}");
                }
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "68_eye_dark",
            // Crouched in the yard's dark south-east corner, looking in as at the gate: the eye shut.
            enter: |w| {
                close_menus(w);
                crouch_soon(w);
                at_place_pitched(
                    w,
                    crate::halfbell::HALFBELL,
                    [-12.9, 0.0, -9.9],
                    [1.0, 0.0, -0.3],
                    2.4,
                    -0.12,
                );
            },
            frames: 60,
            check: Some(light_note),
        },
        Step {
            name: "69_eye_lit",
            // Crouched under the gate's lantern: the eye wide and gold.
            enter: |w| {
                close_menus(w);
                crouch_soon(w);
                at_place_pitched(
                    w,
                    crate::halfbell::HALFBELL,
                    [-12.75, 0.0, 2.05],
                    [1.0, 0.0, -0.3],
                    2.4,
                    -0.12,
                );
            },
            frames: 60,
            check: Some(light_note),
        },
        Step {
            name: "70_reputation_start",
            // The reputation screen (R) at Halfbell's gate before anything is known of you on
            // the Bell Road: the Valley knows its own, no guild knows you, nobody talks.
            enter: |w| {
                close_menus(w);
                crouch(w, false);
                to_hour(w, 22.5);
                guard_at_gate(w);
                imke_by_gate(w);
                at_gate(w);
                screen_soon(w, 60, crate::standing::STANDING_SCREEN);
            },
            frames: 90,
            check: None,
        },
        Step {
            name: "71_trade_before",
            // Imke Dunmore's wares at the gate, at the prices a stranger pays.
            enter: |w| {
                close_menus(w);
                trade_with(w, "Imke Dunmore");
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "72_caught",
            // Crouched behind Hob Garrow at the gate, a hand in his purse, felt; Imke Dunmore,
            // beside him, saw it. The toasts: felt, who thinks what now, the Bell Road, infamy.
            enter: |w| {
                close_menus(w);
                guard_at_gate(w);
                imke_by_gate(w);
                crouch_soon(w);
                at_gate(w);
                if let Some(hob) = named(w, "Hob Garrow") {
                    call(
                        w,
                        "rpg.pickpocket",
                        json!({"victim": hob.to_bits(), "item": "chit", "behind": true,
                               "aware": 0.2, "light": 0.3, "roll": 1.0}),
                    );
                }
            },
            frames: 45,
            check: Some(reputation_note),
        },
        Step {
            name: "73_trade_after",
            // Imke Dunmore saw it: she asks more and gives less.
            enter: |w| {
                close_menus(w);
                crouch(w, false);
                trade_with(w, "Imke Dunmore");
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "74_reputation_after",
            // The reputation screen after: the theft, who saw it, who thinks what.
            enter: |w| {
                close_menus(w);
                open_standing(w);
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "75_tangle",
            // The Tangle takes you in (as its quests will) and a fence's job done raises you a
            // rank: the toasts, and the guild at the top of the screen with your rank and the
            // next.
            enter: |w| {
                close_menus(w);
                call(w, "rpg.join", json!({"faction": "thieves_guild"}));
                call(
                    w,
                    "rpg.standing",
                    json!({"key": "thieves_guild", "add": 18}),
                );
                call(w, "rpg.promote", json!({"faction": "thieves_guild"}));
                screen_soon(w, 4, crate::standing::STANDING_SCREEN);
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "76_down",
            // Old Sorrel beats you down on the Bell Road outside Halfbell's gate, in the
            // afternoon. The screen goes dark over it: who did it.
            enter: |w| {
                close_menus(w);
                crouch(w, false);
                to_hour(w, 15.5);
                on_the_road(w);
                let sorrel = facing_you(w, "old_sorrel", "Old Sorrel", 1.7);
                beat_down(w, sorrel);
            },
            frames: 28,
            check: Some(down_note),
        },
        Step {
            name: "77_robbed_dark",
            // While it is dark: where you woke, and what she took.
            enter: |_| {},
            frames: 40,
            check: Some(down_note),
        },
        Step {
            name: "78_robbed_road",
            // Hours later, by the road, away from her, hurt and poorer: the toasts say what.
            enter: |_| {},
            frames: 92,
            check: Some(down_note),
        },
        Step {
            name: "79_cell",
            // Hob Garrow of the watch beats you down at the gate: you wake in Halfbell's cell.
            enter: |w| {
                close_menus(w);
                // Old Sorrel has gone back to her mill.
                if let Some(s) = named(w, "Old Sorrel") {
                    call(w, "npc.despawn", json!({"id": s.to_bits()}));
                    if w.get_entity(s).is_ok() {
                        w.despawn(s);
                    }
                }
                to_hour(w, 11.0);
                guard_at_gate(w);
                at_gate(w);
                let hob = named(w, "Hob Garrow");
                beat_down(w, hob);
            },
            frames: 170,
            check: Some(down_note),
        },
        Step {
            name: "80_wolf_death",
            // A wolf on the Bell Road: no one robs you, you die. The death screen.
            enter: |w| {
                close_menus(w);
                to_hour(w, 17.0);
                on_the_road(w);
                let wolf = wolf_facing_you(w);
                beat_down(w, wolf);
            },
            frames: 64,
            check: Some(down_note),
        },
        // Crafting and gathering.
        Step {
            name: "81_forge",
            // Ten in the morning in the West End's smithy, by the anvil on its stump, the forge's
            // coals behind it in the back corner.
            enter: |w| {
                close_menus(w);
                to_hour(w, 10.0);
                at_lane(w, [20.9, -7.8], [-0.9, -1.1], 1.6, -0.24);
                shoulder(w, 0.65, -0.24);
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "82_herb_table",
            // Two in the afternoon in the healer's house: the herb table under the drying
            // herbs, the herbal open on it.
            enter: |w| {
                close_menus(w);
                to_hour(w, 14.0);
                at_house(w, "vell", [1.3, 0.3], [1.0, 0.15], 1.3, -0.26);
                shoulder(w, -0.6, -0.26);
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "83_woundwort",
            // Eleven in the morning outside the farm's front fence, by the gate.
            enter: |w| {
                close_menus(w);
                to_hour(w, 11.0);
                at_place_pitched(
                    w,
                    DVec3::ZERO,
                    [4.2, 0.0, 16.3],
                    [0.1, 0.0, -1.0],
                    2.4,
                    -0.22,
                );
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "84_brew",
            // At the healer's herb table: woundwort and healing moss in the mortar, the heat
            // rising through the gold window towards its bright heart.
            enter: |w| {
                close_menus(w);
                to_hour(w, 14.0);
                at_house(w, "vell", [1.3, 0.3], [1.0, 0.15], 1.3, -0.26);
                shoulder(w, -0.6, -0.26);
                call(
                    w,
                    "rpg.train_free",
                    json!({"skills": ["alchemy"], "to": 12}),
                );
                for (item, n) in [
                    ("woundwort", 3),
                    ("healing_moss", 2),
                    ("dune_rose", 1),
                    ("snowbell", 2),
                    ("wolfsbane", 1),
                    ("mire_lily", 1),
                ] {
                    call(w, "rpg.give", json!({"item": item, "count": n}));
                }
                // A taste of each tells its first effect: both heal.
                call(w, "rpg.taste", json!({"item": "woundwort"}));
                call(w, "rpg.taste", json!({"item": "healing_moss"}));
                do_soon(w, 6, |w| {
                    open_station(w, "westend vell herb table");
                    let sel = crate::craft::ingredient_row(w, "healing_moss");
                    crate::craft::tour_set(w, 0, sel, &["woundwort", "healing_moss"], 0.62, false);
                });
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "85_brewed",
            // Taken off at the heart: a Fine Mending draught, and the toast says so.
            enter: |w| {
                let sel = crate::craft::ingredient_row(w, "healing_moss");
                crate::craft::tour_set(w, 0, sel, &["woundwort", "healing_moss"], 0.67, true);
            },
            frames: 14,
            check: None,
        },
        Step {
            name: "86_forge",
            // At the smithy's anvil: a dirk from a steel ingot and a leather strip, the iron
            // still short of its window.
            enter: |w| {
                close_menus(w);
                to_hour(w, 10.0);
                at_lane(w, [20.9, -7.8], [-0.9, -1.1], 1.6, -0.24);
                shoulder(w, 0.65, -0.24);
                call(
                    w,
                    "rpg.train_free",
                    json!({"skills": ["smithing"], "to": 15}),
                );
                for (item, n) in [
                    ("steel_ingot", 2),
                    ("iron_ingot", 3),
                    ("leather_strip", 3),
                    ("leather", 2),
                    ("wolf_pelt", 1),
                ] {
                    call(w, "rpg.give", json!({"item": item, "count": n}));
                }
                do_soon(w, 6, |w| {
                    open_station(w, "westend anvil");
                    let sel = crate::craft::row_of(w, "dirk");
                    crate::craft::tour_set(w, 0, sel, &[], 0.48, false);
                });
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "87_forged",
            // Off the anvil at the heart of the heat: a Fine dirk, a sixth again as sharp.
            enter: |w| {
                let sel = crate::craft::row_of(w, "dirk");
                crate::craft::tour_set(w, 0, sel, &[], 0.67, true);
            },
            frames: 14,
            check: None,
        },
        Step {
            name: "88_cook",
            // In the tavern's kitchen: a hunter's stew of venison, a turnip and thyme.
            enter: |w| {
                close_menus(w);
                to_hour(w, 18.0);
                at_place(w, TAVERN, [5.5, 2.5, -1.9], [-0.25, 0.0, 1.0], 1.4);
                shoulder(w, 0.8, -0.24);
                for (item, n) in [
                    ("venison", 2),
                    ("turnip", 2),
                    ("thyme", 1),
                    ("mutton", 1),
                    ("river_fish", 1),
                    ("barley", 1),
                ] {
                    call(w, "rpg.give", json!({"item": item, "count": n}));
                }
                do_soon(w, 6, |w| {
                    open_station(w, "tavern kitchen hearth");
                    let sel = crate::craft::row_of(w, "hunters_stew");
                    crate::craft::tour_set(w, 0, sel, &[], 0.66, false);
                });
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "89_pick",
            // Back at the farm gate: a woundwort picked, its stem gone from the patch.
            enter: |w| {
                close_menus(w);
                to_hour(w, 11.0);
                at_place_pitched(
                    w,
                    DVec3::ZERO,
                    [4.2, 0.0, 16.3],
                    [0.1, 0.0, -1.0],
                    2.4,
                    -0.22,
                );
                do_soon(w, 4, |w| pick_nearest(w, "Pick"));
            },
            frames: 36,
            check: None,
        },
        Step {
            name: "90_skin",
            // A wolf killed on the Bell Road, skinned with a kitchen knife: pelt and fangs.
            enter: |w| {
                close_menus(w);
                to_hour(w, 16.0);
                on_the_road(w);
                call(w, "rpg.give", json!({"item": "kitchen_knife", "count": 1}));
                wolf_facing_you(w);
                // Killed once its mind is up (a blow the frame it is spawned finds no mind
                // to fell), then skinned.
                do_soon(w, 6, |w| {
                    if let Some(wolf) = named(w, "a wolf") {
                        let h = hero(w).map(|h| h.to_bits());
                        call(
                            w,
                            "npc.kill",
                            json!({"id": wolf.to_bits(), "cause": "slash", "killer": h}),
                        );
                    }
                    do_soon(w, 24, |w| pick_nearest(w, "Skin"));
                });
            },
            frames: 50,
            check: None,
        },
        Step {
            name: "91_lockup_watch",
            // Late afternoon in Halfbell's yard, before the lockup door: Corran Pike of the
            // watch at the door, the player facing the camera in their own clothes.
            enter: |w| {
                close_menus(w);
                to_hour(w, 17.0);
                before_the_lockup(w);
            },
            frames: 16,
            check: None,
        },
        Step {
            name: "92_disguised",
            // The same, in the watch coat: the green tabard of the watch, and the toast says
            // what it passes for and how well.
            enter: |w| {
                call(w, "rpg.give", json!({"item": "watch_coat", "count": 1}));
                call(w, "rpg.equip", json!({"item": "watch_coat"}));
                before_the_lockup(w);
            },
            frames: 20,
            check: None,
        },
        Step {
            name: "93_hire",
            // Halfbell's yard before dusk: Vessa Thorn, a caravan guard, hired for two days'
            // wages. The toast says who travels with you and what she costs.
            enter: |w| {
                close_menus(w);
                call(w, "rpg.unequip", json!({"item": "watch_coat"}));
                to_hour(w, 17.5);
                in_the_yard(w);
                call(w, "rpg.give", json!({"item": "chit", "count": 60}));
                do_soon(w, 3, |w| {
                    if let Some(v) = named(w, "Vessa Thorn") {
                        call(w, "rpg.recruit", json!({"who": v.to_bits(), "days": 2}));
                    }
                    crate::reactions::cancel(w);
                    // Joining sends her to follow: keep her standing in the picture.
                    do_soon(w, 3, vessa_waits);
                });
            },
            frames: 22,
            check: None,
        },
        Step {
            name: "94_orders",
            // G held: the orders wheel (follow, wait, attack, the party screen).
            enter: |w| {
                close_menus(w);
                in_the_yard(w);
                do_soon(w, 4, |w| {
                    if let Some(h) = hero(w) {
                        crate::party::open_wheel(w, h, false);
                    }
                });
            },
            frames: 16,
            check: None,
        },
        Step {
            name: "95_approval",
            // Paid a day ahead she approves; a loaf lifted from Halfbell's table in front of
            // her, she minds it. Both toasts.
            enter: |w| {
                close_menus(w);
                in_the_yard(w);
                do_soon(w, 3, |w| {
                    if let Some(v) = named(w, "Vessa Thorn") {
                        call(w, "rpg.pay_wage", json!({"who": v.to_bits(), "days": 1}));
                    }
                    do_soon(w, 8, lift_a_loaf);
                });
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "96_party_screen",
            // The party screen: her approval and tier, wages paid ahead, what she was seen to
            // like and mind, orders; her pack beside yours.
            enter: |w| {
                close_menus(w);
                screen_soon(w, 4, crate::party::PARTY_SCREEN);
            },
            frames: 14,
            check: None,
        },
        Step {
            name: "97_signpost",
            // The farm's signpost by the gate where its track meets the road, late afternoon:
            // walked up to, it is found (the toast), and E on it says Travel. Vessa behind.
            enter: |w| {
                close_menus(w);
                to_hour(w, 16.4);
                knows_the_valley(w);
                by_the_farm_post(w);
                do_soon(w, 3, vessa_along);
            },
            frames: 24,
            check: None,
        },
        Step {
            name: "98_road_map",
            // The road from the farm: every stop in its order with the distance on the road
            // between, the Burnt Mill not yet found; Halfbell chosen: how far, how long, when
            // you'd be there, how often trouble is met, Set out.
            enter: |w| {
                close_menus(w);
                by_the_farm_post(w);
                w.resource_mut::<crate::travel::TravelScreen>().sel = "halfbell".into();
                screen_soon(w, 4, crate::travel::TRAVEL_SCREEN);
            },
            frames: 14,
            check: None,
        },
        Step {
            name: "98b_map_roads",
            // The map by the signpost: the found waystations' marks on the sheet, and down
            // its side the roads from here with their time and risk, each a Travel button.
            enter: |w| {
                close_menus(w);
                by_the_farm_post(w);
                do_soon(w, 3, crate::map::open);
            },
            frames: 16,
            check: None,
        },
        Step {
            name: "98c_foe_frame",
            // A wolf on the Bell Road, hurt: its level and name over its health, under the
            // compass.
            enter: |w| {
                close_menus(w);
                to_hour(w, 17.0);
                on_the_road(w);
                foe_ahead(w, 7.0, None);
                do_soon(w, 4, |w| hurt_foes(w, 0.55));
            },
            frames: 24,
            check: None,
        },
        Step {
            name: "98d_boss_bar",
            // The pack's matriarch on the road: a boss's bar across the top.
            enter: |w| {
                close_menus(w);
                clear_foes(w);
                on_the_road(w);
                foe_ahead(w, 9.0, Some("boss_matriarch"));
                do_soon(w, 4, |w| hurt_foes(w, 0.64));
            },
            frames: 24,
            check: None,
        },
        Step {
            name: "98e_needs",
            // Cold, wet, tired and poisoned on the road at dawn: the needs' gilt icons lit
            // beside the statuses.
            enter: |w| {
                close_menus(w);
                clear_foes(w);
                to_hour(w, 6.0);
                on_the_road(w);
                worn_down(w);
            },
            frames: 16,
            check: None,
        },
        Step {
            name: "98f_needs_sheet",
            // The sheet's condition: warmth, the air as felt, how you are.
            enter: |w| {
                worn_down(w);
                engine_ui::screens::hide_all(w, &["rpg_hud"], true);
                let _ = engine_ui::screens::show(w, "skills", &json!({}));
            },
            frames: 16,
            check: None,
        },
        Step {
            name: "98g_rough_sleep",
            // Night on the road: the dial set to sleep rough in a bedroll, today's date
            // over the hours.
            enter: |w| {
                close_menus(w);
                to_hour(w, 21.5);
                on_the_road(w);
                if let Some(h) = crate::flow::hero(w) {
                    w.resource_scope(|w, records: Mut<engine_rpg::RpgRecords>| {
                        if let Some(mut b) = w.get_mut::<engine_rpg::items::Belongings>(h) {
                            let _ = b.add(&records, engine_rpg::survival::BEDROLL, 1, None);
                        }
                    });
                }
                engine_ui::screens::hide_all(w, &["rpg_hud"], true);
                // Once the clock has jumped to the night.
                do_soon(w, 3, crate::hud::wait::open_rough);
            },
            frames: 20,
            check: None,
        },
        Step {
            name: "98h_calendar",
            // The journal's calendar page: this month, today lit, festivals in their days.
            enter: |w| {
                close_menus(w);
                engine_ui::screens::hide_all(w, &["rpg_hud"], true);
                let _ = engine_ui::screens::show(w, "journal", &json!({"tab": "calendar"}));
            },
            frames: 20,
            check: None,
        },
        Step {
            name: "98i_effects",
            // Draughts and poisons on the HUD: their glyphs in the status row with a ring
            // of time left, the blade's coating with its doses, a venom's bar filling.
            enter: |w| {
                close_menus(w);
                to_hour(w, 10.0);
                on_the_road(w);
                // After the wait to ten (a wait would run the draughts out).
                do_soon(w, 3, under_effects);
            },
            frames: 20,
            check: None,
        },
        Step {
            name: "99_on_the_road",
            // Set out for the market square: the dark, and over it where you are and how
            // long it took.
            enter: |w| {
                close_menus(w);
                by_the_farm_post(w);
                do_soon(w, 2, |w| {
                    if let Err(e) = crate::travel::set_out(w, "village", None) {
                        tracing::warn!("tour: no trip: {e}");
                    }
                });
            },
            frames: 52,
            check: None,
        },
        Step {
            name: "100_arrived",
            // The dark clears at the market square's signpost, Vessa behind; the toast.
            enter: |_| {},
            frames: 66,
            check: None,
        },
        Step {
            name: "101_waylaid",
            // A story's ambush armed for the next trip (rpg.ambush): set out from the farm's
            // signpost again, waylaid a little way along, robbers on the road ahead come at
            // you as the dark clears. (From the farm, not back from the market, so a tour
            // started here stays near the farm on the VM's memory.)
            enter: |w| {
                close_menus(w);
                knows_the_valley(w);
                by_the_farm_post(w);
                do_soon(w, 3, |w| {
                    call(
                        w,
                        "rpg.ambush",
                        json!({"to": "village", "kind": "bandits", "along": 0.4}),
                    );
                    if let Err(e) = crate::travel::set_out(w, "village", None) {
                        tracing::warn!("tour: no trip: {e}");
                    }
                });
            },
            frames: 118,
            check: None,
        },
        Step {
            name: "102_haggle",
            // Ten in the morning at the smithy: the dearest thing on Garr's shelf, the
            // haggle panel over the trade, a stretch of an offer met half way, his patience
            // down a notch.
            enter: |w| {
                to_hour(w, 10.0);
                at_lane(w, [22.8, -7.2], [-1.0, -0.87], 1.8, -0.2);
                // A tour without the villagers (--no-people, for the VM's memory) still
                // brings the smith to his shop.
                call(w, "rpg.spawn_person", json!({"person": "garr"}));
                // Late enough for the hour to have turned and the smith to stand at his shop.
                do_soon(w, 12, |w| {
                    purse_for_shots(w);
                    if let Some(h) = hero(w)
                        && let Some(mut bag) = w.get_mut::<engine_rpg::Belongings>(h)
                    {
                        bag.chits = bag.chits.max(900);
                    }
                    trade_with(w, "Garr Holm");
                    let Some(item) = dearest_on_the_shelf(w) else {
                        tracing::warn!("tour: nothing on Garr's shelf");
                        return;
                    };
                    if let Some(mut ts) = w.get_resource_mut::<crate::hud::trade::TradeState>() {
                        ts.selected = Some((crate::hud::trade::Side::Wares, item));
                    }
                    if let Err(e) = crate::haggle::open(w) {
                        tracing::warn!("tour: no haggle: {e}");
                        return;
                    }
                    let st = w.resource::<crate::haggle::HaggleState>().clone();
                    let stretch = ((st.ask as f32) * (1.0 - st.give * 1.8)).floor() as u64;
                    crate::haggle::offer(w, stretch);
                    // Your next offer a step up from it, as the arrows would leave it.
                    let mut st = w.resource_mut::<crate::haggle::HaggleState>();
                    st.offer = stretch + (st.ask / 20).max(1);
                });
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "103_bargain",
            // His counter taken: the deal in the trade screen's list, "A bargain" toasted.
            enter: |w| {
                do_soon(w, 2, |w| {
                    let st = w.resource::<crate::haggle::HaggleState>().clone();
                    let price = st.last.and_then(|l| l.counter).unwrap_or(st.ask);
                    crate::haggle::offer(w, price);
                });
            },
            frames: 24,
            check: None,
        },
        Step {
            name: "104_shut",
            // Nine at night in the West End lane, the smithy dark: Garr is at the inn and his
            // shop shut till seven.
            enter: |w| {
                to_hour(w, 21.0);
                at_lane(w, [24.0, 1.2], [-1.0, -0.1], 5.0, -0.12);
                call(w, "rpg.spawn_person", json!({"person": "garr"}));
                do_soon(w, 6, |w| trade_with(w, "Garr Holm"));
            },
            frames: 36,
            check: None,
        },
        Step {
            name: "105_plot",
            // Half past ten behind the farmhouse: the old paddock for sale, the stones of an
            // old footing in the grass and Ostrow's sign by them.
            enter: |w| {
                to_hour(w, 10.5);
                at_plot(w, [4.6, 8.4], [-0.42, -0.9], 4.4, -0.14);
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "106_plans",
            // Bought: the corners staked, the builder's pile by it; the plans open on the first
            // stage, everything for it carried.
            enter: |w| {
                do_soon(w, 3, |w| {
                    builders_purse(w);
                    call(w, "rpg.buy_home", json!({"home": crate::homes::HOME}));
                    crate::homes::open(w, crate::homes::HOME);
                });
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "107_footings",
            // Five hours' work: the stone plinth and the plank floor (the same view, the same
            // hour of a later day).
            enter: |w| build_a_stage(w),
            frames: 40,
            check: None,
        },
        Step {
            name: "108_frame",
            // The oak frame and plastered walls, the door and windows in them, a ladder up.
            enter: |w| build_a_stage(w),
            frames: 40,
            check: None,
        },
        Step {
            name: "109_roof",
            // The thatch on.
            enter: |w| build_a_stage(w),
            frames: 40,
            check: None,
        },
        Step {
            name: "110_standing",
            // The door hung, the hearth lit, smoke from the chimney: it stands.
            enter: |w| build_a_stage(w),
            frames: 70,
            check: None,
        },
        Step {
            name: "111_furnish",
            // The plans once it stands: a bed, a chest, the herb table, the cooking hearth and
            // the weapon rack in; the lock and the garden to buy.
            enter: |w| {
                do_soon(w, 2, |w| {
                    builders_purse(w);
                    for up in ["bed", "chest", "herb_table", "cook_hearth", "weapon_rack"] {
                        call(
                            w,
                            "rpg.furnish",
                            json!({"home": crate::homes::HOME, "upgrade": up}),
                        );
                    }
                    crate::homes::open(w, crate::homes::HOME);
                    if let Some(mut p) = w.get_resource_mut::<crate::homes::Plans>() {
                        p.sel = 5;
                    }
                    crate::homes::open(w, crate::homes::HOME);
                });
            },
            frames: 24,
            check: None,
        },
        Step {
            name: "112_inside",
            // Half past seven in the evening inside: the bed, the chest at its foot, the
            // table and its candle, the hearth with its pot, the herb table, the rack.
            enter: |w| {
                close_menus(w);
                for up in ["lock_and_bar", "garden"] {
                    call(
                        w,
                        "rpg.furnish",
                        json!({"home": crate::homes::HOME, "upgrade": up}),
                    );
                }
                to_hour(w, 19.5);
                at_plot(w, [1.4, 1.2], [-0.8, -0.6], 1.3, -0.2);
                shoulder(w, 0.3, -0.2);
            },
            frames: 50,
            check: None,
        },
        Step {
            name: "113_garden",
            // Late afternoon from the east: the garden bed of herbs by the house, the farm
            // beyond.
            enter: |w| {
                to_hour(w, 16.5);
                at_plot(w, [9.0, 4.6], [-0.8, -0.6], 4.0, -0.16);
            },
            frames: 50,
            check: None,
        },
        Step {
            name: "114_tracks",
            // Eight in the morning in the meadow east of the farm gate: crouched, the player
            // reads a hind's trail across the grass, a quarter hour old.
            enter: |w| {
                close_menus(w);
                to_hour(w, 8.0);
                at_place_pitched(w, DVec3::ZERO, MEADOW, [0.6, 0.0, 0.8], 3.2, -0.45);
                // After the clock's jump, or the prints are hours old by the time they show.
                do_soon(w, 2, |w| {
                    trail_ahead(w, "deer", [-9.0, 1.5], [8.0, 7.0], 14.0, false);
                    crate::hunt::reread(w);
                });
                crouch_soon(w);
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "115_blood",
            // A boar's trail the other way a few minutes old, with blood: it is wounded.
            enter: |w| {
                close_menus(w);
                to_hour(w, 8.5);
                at_place_pitched(w, DVec3::ZERO, MEADOW, [-0.6, 0.0, 0.8], 3.2, -0.45);
                do_soon(w, 2, |w| {
                    trail_ahead(w, "boar", [9.0, 1.0], [-7.0, 8.0], 3.0, true);
                    crate::hunt::reread(w);
                });
                crouch_soon(w);
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "116_pelt",
            // A wolf in the meadow killed with one arrow to the chest, then skinned: a perfect
            // pelt for a clean kill.
            enter: |w| {
                close_menus(w);
                crouch(w, false);
                to_hour(w, 9.0);
                at_place_pitched(w, DVec3::ZERO, MEADOW, [0.6, 0.0, 0.8], 2.6, -0.2);
                call(w, "rpg.give", json!({"item": "kitchen_knife", "count": 1}));
                wolf_facing_you(w);
                do_soon(w, 6, |w| {
                    if let (Some(wolf), Some(h)) = (named(w, "a wolf"), hero(w)) {
                        let at = w
                            .get::<Transform>(wolf)
                            .map_or(DVec3::ZERO, |t| t.translation);
                        w.write_message(engine::world::DamageEvent {
                            target: wolf,
                            amount: 400.0,
                            kind: engine::world::DamageKind::Pierce,
                            point: at + DVec3::Y * 0.5,
                            impulse: Vec3::ZERO,
                            source: Some(h),
                        });
                    }
                    do_soon(w, 24, |w| pick_nearest(w, "Skin"));
                });
            },
            frames: 50,
            check: None,
        },
        Step {
            name: "117_cold",
            // Ten at night at the farm gate in steady rain, soaked through: very cold, and the
            // stamina bar is shorter for it.
            enter: |w| {
                close_menus(w);
                to_hour(w, 22.0);
                call(
                    w,
                    "weather.set",
                    json!({"preset": "rain", "transition_s": 0}),
                );
                at_place_pitched(
                    w,
                    DVec3::ZERO,
                    [4.2, 0.0, 16.3],
                    [0.1, 0.0, -1.0],
                    2.6,
                    -0.12,
                );
                // After the clock's jump, which lives the hours it skips.
                do_soon(w, 4, |w| {
                    call(w, "rpg.needs", json!({"set": {"wet": 1.0, "chill": 330.0}}));
                });
            },
            frames: 50,
            check: None,
        },
        Step {
            name: "118_market_day",
            // Half past seven on the week's market day at the market square: first bell has
            // rung, and the day is told ("Market day", the date in words, the wiki's line).
            enter: |w| {
                to_day(w, 7.5, |cal, _, d| {
                    cal.weekday(d).is_some_and(|wd| wd.market)
                });
                do_soon(w, 4, calm_needs);
                let site = *w.resource::<stage::Site>();
                let (at, out) = crate::village::stall_keeper(&site, -43.0);
                let feet = at - out * 6.5;
                at_place_pitched(
                    w,
                    DVec3::ZERO,
                    feet.to_array(),
                    out.as_vec3().to_array(),
                    5.0,
                    -0.1,
                );
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "119_rest_day",
            // Ten the next morning, the rest day: Garr's smithy is shut till Clayday, though
            // it is well within his hours.
            enter: |w| {
                to_day(w, 10.0, |cal, _, d| {
                    cal.weekday(d).is_some_and(|wd| wd.rest)
                });
                at_lane(w, [24.0, 1.2], [-1.0, -0.1], 5.0, -0.12);
                call(w, "rpg.spawn_person", json!({"person": "garr"}));
                do_soon(w, 6, |w| {
                    calm_needs(w);
                    trade_with(w, "Garr Holm");
                });
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "120_peace_day",
            // Peace Day, the last of Sowing: the Long Strike's end, a feast day told at first
            // bell, and no smith works; Garr's shop is shut for it on a Goldday.
            enter: |w| {
                to_day(w, 10.0, |cal, records, d| {
                    records
                        .festivals
                        .get("peace_day")
                        .is_some_and(|f| cal.falls_on(f, d))
                });
                at_lane(w, [24.0, 1.2], [-1.0, -0.1], 5.0, -0.12);
                call(w, "rpg.spawn_person", json!({"person": "garr"}));
                do_soon(w, 6, |w| {
                    calm_needs(w);
                    trade_with(w, "Garr Holm");
                });
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "121_rest_refused",
            // Six in the evening in the meadow, a pair of wolves shadowing you from the edge
            // of the trees: no rest with enemies near.
            enter: |w| {
                close_menus(w);
                to_hour(w, 18.0);
                at_place_pitched(w, DVec3::ZERO, MEADOW, [0.6, 0.0, 0.8], 3.4, -0.08);
                do_soon(w, 3, |w| {
                    for (x, m) in [(-3.0, 22.0), (4.0, 25.0)] {
                        animal_ahead(w, "wolf", "a wolf", x, m, true);
                    }
                    // After the rules have seen them (every 15 frames).
                    do_soon(w, 24, |w| call(w, "rpg.rest", json!({"hours": 2})));
                });
            },
            frames: 44,
            check: None,
        },
        Step {
            name: "122_woken",
            // Ten at night in the meadow by a fire, bedded down in a bedroll for eight hours:
            // a little past one the wolves come and the sleep is cut short.
            enter: |w| {
                close_menus(w);
                send_off_wolves(w);
                to_hour(w, 22.0);
                at_place_pitched(w, DVec3::ZERO, MEADOW, [0.6, 0.0, 0.8], 3.4, -0.1);
                camp_fire(w, 1.6);
                call(
                    w,
                    "rpg.give",
                    json!({"item": engine_rpg::survival::BEDROLL, "count": 1}),
                );
                do_soon(w, 20, |w| {
                    call(
                        w,
                        "rpg.rest",
                        json!({"hours": 8, "sleep": true, "ambush": "wolves"}),
                    );
                });
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "123_poached",
            // Nine the next morning in the Reeve's Chase: a hind shot dead and skinned, and
            // her hide and venison are the reeve's (stolen goods, "Poaching").
            enter: |w| {
                close_menus(w);
                send_off_wolves(w);
                to_hour(w, 9.0);
                at_place_pitched(w, DVec3::ZERO, MEADOW, [0.6, 0.0, 0.8], 2.6, -0.2);
                call(w, "rpg.give", json!({"item": "kitchen_knife", "count": 1}));
                do_soon(w, 3, |w| {
                    calm_needs(w);
                    animal_ahead(w, "deer", "a hind", 0.0, 2.4, false);
                    do_soon(w, 4, |w| {
                        let (Some(deer), Some(h)) = (named(w, "a hind"), hero(w)) else {
                            return;
                        };
                        let at = w
                            .get::<Transform>(deer)
                            .map_or(DVec3::ZERO, |t| t.translation);
                        w.write_message(engine::world::DamageEvent {
                            target: deer,
                            amount: 400.0,
                            kind: engine::world::DamageKind::Pierce,
                            point: at + DVec3::Y * 0.6,
                            impulse: Vec3::ZERO,
                            source: Some(h),
                        });
                        do_soon(w, 24, |w| pick_nearest(w, "Skin"));
                    });
                });
            },
            frames: 56,
            check: None,
        },
        Step {
            name: "124_recruit_chase",
            // The washed-out recruit's first morning: half past six in the Reeve's Chase, a
            // hind grazing ahead in the reeve's woods, and a Brinewing feather in the pack
            // (she lets you nearer than she would anyone else).
            enter: |w| begin_as(w, "washed_out_recruit", "brinewing_feather"),
            frames: 60,
            check: None,
        },
        Step {
            name: "125_hauler_waylaid",
            // The quarry hauler on the river road at three in the afternoon, the cart's pay in
            // the purse and three robbers coming on from ahead.
            enter: |w| begin_as(w, "quarry_hauler", "forged_pass"),
            frames: 56,
            check: None,
        },
        Step {
            name: "126_hostel_shrine",
            // The hostel child at the shrine on the green just after first bell on the rest
            // day, the day told; the letter they never opened in the pack.
            enter: |w| begin_as(w, "hostel_child", "unopened_letter"),
            frames: 60,
            check: None,
        },
        Step {
            name: "127_letter",
            // The letter opened at last, there by the shrine: who it came from, and the story
            // told it ("letter_opened").
            enter: |w| {
                do_soon(w, 2, |w| {
                    call(
                        w,
                        "rpg.use_item",
                        json!({"item": engine_rpg::keepsakes::LETTER}),
                    );
                });
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "128_honed",
            // The Valley hand outside the sheepfold gate before light, the arming sword honed
            // on their mother's whetstone in a moment: it hits harder for twelve hours.
            enter: |w| {
                begin_as(w, "valley_hand", engine_rpg::keepsakes::MOTHERS_WHETSTONE);
                call(w, "rpg.give", json!({"item": "arming_sword", "count": 1}));
                call(w, "rpg.equip", json!({"item": "arming_sword"}));
                do_soon(w, 6, |w| {
                    call(
                        w,
                        "rpg.use_item",
                        json!({"item": engine_rpg::keepsakes::MOTHERS_WHETSTONE}),
                    );
                });
            },
            frames: 50,
            check: None,
        },
        Step {
            name: "129_lucky_haggle",
            // Ten in the morning at Garr's: an offer so low he turns to go, and the lucky chit
            // (once a day) has him think better of it and name a price.
            enter: |w| {
                to_hour(w, 10.0);
                at_lane(w, [22.8, -7.2], [-1.0, -0.87], 1.8, -0.2);
                call(w, "rpg.spawn_person", json!({"person": "garr"}));
                call(
                    w,
                    "rpg.give",
                    json!({"item": engine_rpg::keepsakes::LUCKY_CHIT, "count": 1}),
                );
                do_soon(w, 4, |w| {
                    calm_needs(w);
                    purse_for_shots(w);
                    trade_with(w, "Garr Holm");
                    let Some(item) = dearest_on_the_shelf(w) else {
                        tracing::warn!("tour: nothing on Garr's shelf");
                        return;
                    };
                    if let Some(mut ts) = w.get_resource_mut::<crate::hud::trade::TradeState>() {
                        ts.selected = Some((crate::hud::trade::Side::Wares, item));
                    }
                    if let Err(e) = crate::haggle::open(w) {
                        tracing::warn!("tour: no haggle: {e}");
                        return;
                    }
                    let st = w.resource::<crate::haggle::HaggleState>().clone();
                    // A third of his price: an insult that would have ended it.
                    crate::haggle::offer(w, (st.ask / 3).max(1));
                });
            },
            frames: 34,
            check: None,
        },
        Step {
            name: "130_tiler_cell",
            // The pattern tiler at eleven at night, locked in Halfbell's cell with three picks
            // the watch never found (last: Halfbell is far from the farm for the VM's memory).
            enter: |w| {
                begin_as(w, "pattern_tiler", "lucky_chit");
                let mut q = w.query::<&mut engine_movement::camera::PilotCamera>();
                for mut c in q.iter_mut(w) {
                    c.distance = 1.5;
                    c.pitch = -0.16;
                    c.shoulder = 0.3;
                }
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "131_barrow_mound",
            // Two in the afternoon on the lake flats south of the farm: the Barrows of
            // Ruthven, the long mound behind its forecourt of standing stones, the door open.
            enter: |w| {
                begin_as(w, "valley_hand", "nothing");
                to_hour(w, 14.0);
                at_barrow(w, [7.5, 0.0, 36.0], [-0.22, 0.0, -1.0], 7.0, -0.04);
                do_soon(w, 3, calm_needs);
            },
            frames: 50,
            check: None,
        },
        Step {
            name: "132_barrow_door",
            // At the door: the tallest stones and their lintel, the slab the robbers dragged
            // out, their spoil and spade; the passage going in, dark.
            enter: |w| {
                at_barrow(w, [-1.2, 0.0, 25.5], [0.12, 0.0, -1.0], 3.2, -0.06);
            },
            frames: 36,
            check: None,
        },
        Step {
            name: "133_barrow_plate",
            // Inside the Hall of Shields by the robbers' lanterns, crouched: Perception finds
            // the pressure plate ahead ("Trap", and E offers to disarm it).
            enter: |w| {
                at_barrow(w, [0.0, 0.06, 12.4], [0.0, 0.0, -1.0], 2.2, -0.2);
                if let Some(h) = hero(w)
                    && let Some(mut a) = w.get_mut::<engine_rpg::stats::Attributes>(h)
                {
                    a.perception = a.perception.max(5);
                }
                crouch_soon(w);
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "134_barrow_soldiers",
            // Past the plate the hall's soldiers rise from their alcoves, looking back to the
            // door.
            enter: |w| {
                crouch(w, false);
                at_barrow(w, [0.0, 0.06, 7.2], [0.0, 0.0, 1.0], 2.6, -0.06);
            },
            frames: 44,
            check: None,
        },
        Step {
            name: "135_kings_rest",
            // The Kings' Rest: twelve stone beds, eleven shrouded kings and one empty, the
            // families' silver and urns, a cold blue light.
            enter: |w| {
                barrow_quiet(w);
                at_barrow(w, [-0.6, 0.06, 1.4], [0.15, 0.0, -1.0], 2.4, -0.16);
            },
            frames: 36,
            check: None,
        },
        Step {
            name: "136_crown_room",
            // Through the passage from the Kings' Rest: the Crown Room, the Barrow King before
            // his seat on the dais in the cold light, the crown stand empty.
            enter: |w| {
                barrow_quiet(w);
                at_barrow(w, [0.3, 0.06, -6.4], [0.0, 0.0, -1.0], 1.4, -0.04);
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "137_crown_given",
            // A paper crown set on his stand: he takes it and sleeps, the barrow is cleared,
            // and the Iron Circlet lies on the stand.
            enter: |w| {
                call(w, "rpg.give", json!({"item": "paper_crown", "count": 1}));
                at_barrow(w, [2.4, 0.06, -15.2], [-0.45, 0.0, -1.0], 2.6, -0.14);
                do_soon(w, 4, |w| {
                    let (Some(h), Some(stand)) = (hero(w), named(w, crate::barrow::CROWN_STAND))
                    else {
                        return;
                    };
                    w.write_message(engine::world::Interact {
                        actor: h,
                        target: stand,
                        from: DVec3::ZERO,
                    });
                });
            },
            frames: 48,
            check: None,
        },
        Step {
            name: "138_back_way",
            // Half past six in the evening outside the mound's west side: the back way's
            // stone-lined cutting and its lintel, a robbed barrow fallen in beside it.
            enter: |w| {
                to_hour(w, 18.5);
                at_barrow(w, [-17.5, 0.0, -8.5], [0.75, 0.0, -0.45], 4.5, -0.08);
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "139_grave_robbers",
            // Eleven at night: the grave robbers at their camp by the robbed barrows, a lantern
            // by the cold fire, the mound dark behind.
            enter: |w| {
                to_hour(w, 23.0);
                at_barrow(w, [-9.0, 0.0, 19.0], [-0.65, 0.0, -0.76], 4.0, -0.1);
            },
            frames: 50,
            check: None,
        },
        Step {
            name: "140_den_knoll",
            // Ten in the morning east of the sheepfold: Hollowfang Den, a knoll of rock and turf
            // with the wolves' mouth under its brow, grown from its record. (A lantern in the
            // pack: inside, the den is dark but for the bone pit's crack.)
            enter: |w| {
                begin_as(w, "valley_hand", "nothing");
                call(w, "rpg.give", json!({"item": "lantern", "count": 1}));
                to_hour(w, 10.0);
                barrow_quiet(w);
                at_cave(w, 0, "", [2.5, 0.0, 9.0], [-0.2, 0.0, -1.0], 7.5, -0.02);
                do_soon(w, 3, calm_needs);
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "141_den_throat",
            // In the mouth, the daylight behind: the throat, the crawl going on low into the
            // dark.
            enter: |w| {
                at_cave(
                    w,
                    0,
                    "throat",
                    [0.6, 0.0, 1.6],
                    [-0.45, 0.0, -0.9],
                    2.4,
                    -0.1,
                );
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "142_den_bonepit",
            // The bone pit, crouched: daylight down the crack in its roof on the bones, the
            // wolves lying up.
            enter: |w| {
                at_cave(
                    w,
                    0,
                    "bonepit",
                    [3.2, 0.0, 2.4],
                    [-0.8, 0.0, -0.6],
                    2.6,
                    -0.12,
                );
                crouch_soon(w);
            },
            frames: 44,
            check: None,
        },
        Step {
            name: "143_den_mother",
            // The den mother's bed at the back, the dead shepherd's pack by the wall.
            enter: |w| {
                at_cave(w, 0, "bed", [-2.2, 0.0, 2.4], [0.55, 0.0, -0.84], 2.4, -0.1);
                crouch_soon(w);
            },
            frames: 44,
            check: None,
        },
        Step {
            name: "144_cut_mouth",
            // Half past six: the Smugglers' Cut, its lantern glowing in the mouth.
            enter: |w| {
                crouch(w, false);
                to_hour(w, 18.5);
                at_cave(w, 1, "", [-3.0, 0.0, 9.5], [0.25, 0.0, -1.0], 7.0, -0.03);
                do_soon(w, 3, calm_needs);
            },
            frames: 50,
            check: None,
        },
        Step {
            name: "145_cut_store",
            // The store: crates and casks of untaxed goods by lantern light.
            enter: |w| {
                at_cave(
                    w,
                    1,
                    "store",
                    [2.8, 0.0, 2.2],
                    [-0.8, 0.0, -0.5],
                    2.6,
                    -0.12,
                );
            },
            frames: 44,
            check: None,
        },
        Step {
            name: "146_cut_den",
            // Hask Coldwater's den at the back: his fire, his strongbox.
            enter: |w| {
                at_cave(w, 1, "den", [-2.4, 0.0, 2.0], [0.7, 0.0, -0.7], 2.6, -0.1);
            },
            frames: 44,
            check: None,
        },
        Step {
            name: "147_board_bounties",
            // Morning at Halfbell's notice board: bounties on the dungeons, their rewards set by
            // how deep they are (the den mother, the smugglers' crew, the walking dead).
            enter: |w| {
                to_hour(w, 8.5);
                at_place(
                    w,
                    crate::halfbell::HALFBELL,
                    [-17.6, 0.0, 4.9],
                    [1.0, 0.0, 0.45],
                    2.4,
                );
                engine_ui::screens::hide_all(w, &["rpg_hud"], true);
                if let Err(e) = crate::notices::open(w, crate::halfbell::HALFBELL_NAME) {
                    tracing::warn!("tour: notice board: {e}");
                }
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "148_cut_gate",
            // The Smugglers' Cut by night, from the store, a pitch torch held up in the left
            // hand: the den gate down across the way on (its key lies on a crate at the
            // landing, its lever on the far side).
            enter: |w| {
                to_hour(w, 21.0);
                if hero(w).is_some_and(|h| {
                    w.get::<engine_rpg::Belongings>(h)
                        .is_none_or(|b| b.count(crate::delve::TORCH) == 0)
                }) {
                    call(
                        w,
                        "rpg.give",
                        json!({"item": crate::delve::TORCH, "count": 1}),
                    );
                }
                at_cave(
                    w,
                    1,
                    "store",
                    [2.2, 0.0, -1.6],
                    [0.81, 0.0, -0.59],
                    2.4,
                    -0.05,
                );
                do_soon(w, 3, calm_needs);
            },
            frames: 44,
            check: None,
        },
        Step {
            name: "149_cut_gate_up",
            // From the den side, the lever on its post hauled down with both hands: the bars
            // going up into the roof, the way opening.
            enter: |w| {
                // Stood at the lever (its pin 0.7 m ahead), the camera over the right shoulder
                // a quarter round, the gate past the post.
                at_cave(
                    w,
                    1,
                    "den",
                    [-1.55, 0.0, 0.64],
                    [-0.387, 0.0, 0.922],
                    2.2,
                    -0.1,
                );
                let lever = {
                    let mut q = w.query::<(Entity, &crate::cave::GateLever)>();
                    q.iter(w)
                        .find(|(_, l)| l.cave == "smugglers_cut")
                        .map(|(e, _)| e)
                };
                if let (Some(h), Some(l)) = (hero(w), lever) {
                    let from = w.get::<Transform>(h).map_or(DVec3::ZERO, |t| t.translation);
                    w.write_message(engine::world::interact::Interact {
                        actor: h,
                        target: l,
                        from,
                    });
                }
            },
            // The lever down (1.45 s in), the hands still on it, the bars a fifth of the way up.
            frames: 40,
            check: None,
        },
        Step {
            name: "150_den_draught",
            // Hollowfang Den by the player's lantern, crouched at the back of the wolves' bed:
            // Perception feels a draught through a wall of loose stones ("A draught").
            enter: |w| {
                to_hour(w, 10.0);
                if hero(w).is_some_and(|h| {
                    w.get::<engine_rpg::Belongings>(h)
                        .is_none_or(|b| b.count("lantern") == 0)
                }) {
                    call(w, "rpg.give", json!({"item": "lantern", "count": 1}));
                }
                at_cave(
                    w,
                    0,
                    "bed",
                    [3.0, 0.0, -1.5],
                    [0.894, 0.0, -0.447],
                    2.2,
                    -0.14,
                );
                if let Some(h) = hero(w)
                    && let Some(mut a) = w.get_mut::<engine_rpg::stats::Attributes>(h)
                {
                    a.perception = a.perception.max(5);
                }
                crouch_soon(w);
            },
            frames: 50,
            check: None,
        },
        Step {
            name: "151_den_cache",
            // The stones pulled down: past them, a hunter's cache under a crack of daylight.
            enter: |w| {
                crouch(w, false);
                let mut q = w.query::<&mut crate::cave::LooseStones>();
                for mut l in q.iter_mut(w) {
                    if l.cave == "hollowfang_den" {
                        l.found = true;
                        l.shifted = true;
                    }
                }
                at_cave(
                    w,
                    0,
                    "cache",
                    [-1.8, -0.05, 0.9],
                    [0.894, 0.0, -0.447],
                    2.0,
                    -0.1,
                );
            },
            frames: 44,
            check: None,
        },
        Step {
            name: "152_board_collect",
            // The den mother dead: back at the board, the bounty to collect.
            enter: |w| {
                if let Some(h) = hero(w) {
                    engine_rpg::dungeons::clear(w, h, "hollowfang_den", "killed");
                }
                let _ = crate::notices::take(w, "hollowfang_bounty");
                to_hour(w, 16.0);
                at_place(
                    w,
                    crate::halfbell::HALFBELL,
                    [-17.6, 0.0, 4.9],
                    [1.0, 0.0, 0.45],
                    2.4,
                );
                engine_ui::screens::hide_all(w, &["rpg_hud"], true);
                if let Err(e) = crate::notices::open(w, crate::halfbell::HALFBELL_NAME) {
                    tracing::warn!("tour: notice board: {e}");
                }
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "153_cut_seam",
            // Up the Smugglers' Cut's chimney by the player's lantern, a miner's pick in hand: a
            // seam of iron ore in the wall, rust-red in the dark rock ("Mine an iron seam").
            enter: |w| {
                to_hour(w, 21.0);
                if hero(w).is_some_and(|h| {
                    w.get::<engine_rpg::Belongings>(h)
                        .is_none_or(|b| b.count("lantern") == 0)
                }) {
                    call(w, "rpg.give", json!({"item": "lantern", "count": 1}));
                }
                call(w, "rpg.give", json!({"item": "miners_pick", "count": 1}));
                call(w, "rpg.equip", json!({"item": "miners_pick"}));
                at_cave(
                    w,
                    1,
                    "chimney",
                    [-0.3, 0.0, 0.52],
                    [-0.5, 0.0, 0.866],
                    2.3,
                    -0.04,
                );
            },
            frames: 44,
            check: None,
        },
        Step {
            name: "154_seam_mined",
            // Mined: squared up to the seam, the pick swung over the shoulder and into the rock
            // (three swings), the ore in the pack, chips of rock on the floor, the seam bare.
            enter: |w| {
                pick_nearest(w, "Mine");
            },
            // The second swing's bite (MINE_HIT, 0.85 s into each 1.7 s swing).
            frames: 52,
            check: None,
        },
        Step {
            name: "155_smelt",
            // At the West End smithy's forge next morning: two lumps of the ore to an iron
            // ingot at the smelter.
            enter: |w| {
                close_menus(w);
                to_hour(w, 10.0);
                at_lane(w, [20.9, -7.8], [-0.9, -1.1], 1.6, -0.24);
                shoulder(w, 0.65, -0.24);
                do_soon(w, 6, |w| {
                    open_station(w, "westend anvil");
                    let sel = crate::craft::row_of(w, "smelt_iron_ingot");
                    crate::craft::tour_set(w, 0, sel, &[], 0.5, false);
                });
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "156_lake_cast",
            // Off the end of the lake's jetty at dusk with a rod and a tin of worms from the
            // farm's stores: the line out, the red float riding the swell, the falls across
            // the water ("Reel in").
            enter: |w| {
                close_menus(w);
                to_hour(w, 19.3);
                call(w, "rpg.unequip", json!({"slot": "main_hand"}));
                call(w, "rpg.give", json!({"item": "fishing_rod", "count": 1}));
                call(w, "rpg.give", json!({"item": "worms", "count": 6}));
                at_jetty(w, 16.0, 0.0, 3.4, -0.17);
                do_soon(w, 12, crate::fishing::tour_cast);
            },
            frames: 56,
            check: None,
        },
        Step {
            name: "157_lake_bite",
            // A bite: the float dragged under, rings on the water ("A bite!", "Strike!").
            enter: |w| {
                crate::fishing::tour_bite(w);
            },
            frames: 9,
            check: None,
        },
        Step {
            name: "158_lake_fight",
            // Struck: a pike on, running, the rod bowed and the line hissing out; the strain
            // on the line and the line out read under the compass (let it run, or it snaps).
            enter: |w| {
                crate::fishing::tour_fight(w, "pike", 4.6, 12.0, 0.7, true);
                turn_camera(w, 0.95, 2.7, -0.1);
                do_soon(w, 27, |w| {
                    crate::fishing::tour_fight(w, "pike", 4.6, 13.5, 0.76, true);
                });
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "159_lake_landed",
            // Played out and brought in to the boards: "Landed: Pike, 4.6 kg", in the pack.
            enter: |w| {
                crate::fishing::tour_fight(w, "pike", 4.6, 1.2, 0.1, false);
                turn_camera(w, 0.0, 3.4, -0.17);
            },
            frames: 14,
            check: None,
        },
        Step {
            name: "160_first_person_lane",
            // Half past nine in the West End lane, through the player's own eyes (V, or the
            // wheel drawn all the way in): an arming sword in hand, the lane ahead.
            enter: |w| {
                close_menus(w);
                to_hour(w, 9.5);
                call(w, "rpg.give", json!({"item": "arming_sword", "count": 1}));
                call(w, "rpg.equip", json!({"item": "arming_sword"}));
                at_lane(w, [24.0, 1.2], [-1.0, -0.1], 3.4, -0.08);
                do_soon(w, 4, |w| crate::view::set_first(w, true));
            },
            frames: 40,
            check: Some(first_person_check),
        },
        Step {
            name: "161_first_person_cave",
            // Nine at night in the Smugglers' Cut's store, through the player's eyes: the
            // lantern in the left hand lighting the casks and the gate to the den.
            enter: |w| {
                to_hour(w, 21.0);
                if hero(w).is_some_and(|h| {
                    w.get::<engine_rpg::Belongings>(h)
                        .is_none_or(|b| b.count("lantern") == 0)
                }) {
                    call(w, "rpg.give", json!({"item": "lantern", "count": 1}));
                }
                at_cave(
                    w,
                    1,
                    "store",
                    [2.8, 0.0, 2.2],
                    [-0.8, 0.0, -0.5],
                    2.6,
                    -0.12,
                );
                do_soon(w, 4, |w| crate::view::set_first(w, true));
            },
            frames: 40,
            check: Some(first_person_check),
        },
        Step {
            name: "162_wheel_out",
            // Back out over the shoulder, the wheel drawn out to the furthest boom: the lane
            // and the West End's roofs round the player.
            enter: |w| {
                close_menus(w);
                to_hour(w, 10.0);
                at_lane(w, [24.0, 1.2], [-1.0, -0.1], crate::view::BOOM_MAX, -0.3);
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "163_dice_stake",
            // Half past eight at night in the tavern: E at the dice tray on the hearth table,
            // Harl Brand across it; the panel asks the stake, the bone dice and their cup lie
            // on the felt under the lantern.
            enter: |w| {
                close_menus(w);
                to_hour(w, 20.5);
                if let Some(h) = hero(w)
                    && let Some(mut b) = w.get_mut::<engine_rpg::Belongings>(h)
                {
                    b.chits = b.chits.max(320);
                }
                at_place(w, TAVERN, [-3.82, 2.5, -0.95], [0.0, 0.0, -1.0], 2.4);
                do_soon(w, 6, |w| {
                    if let Err(e) = crate::dice::open_with(w, "harl") {
                        tracing::warn!("tour: dice: {e}");
                    }
                });
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "164_dice_throw",
            // Played for 40: the first throw out of the cup, landed. Three ones, a five, a
            // three and a six; the ones picked (gold) for 1000.
            enter: |w| {
                crate::dice::tour_throw(w, &[1, 5, 1, 3, 1, 6], &[0, 2, 4]);
            },
            frames: 34,
            check: None,
        },
        Step {
            name: "165_dice_tumble",
            // The ones set aside on the near rim, the other three thrown again: caught in the
            // air, tumbling.
            enter: |w| {
                crate::dice::act(w, "throw");
            },
            frames: 7,
            check: None,
        },
        Step {
            name: "166_dice_won",
            // Near the end: a one set aside and banked takes the player past 3000. The stake
            // is paid, Harl has his say.
            enter: |w| {
                crate::dice::tour_win(w);
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "167_horse_stall",
            // Three in the afternoon in Halfbell's stable: four horses for sale tied in their
            // stalls facing out. By Hazel's, E says who she is and what she costs.
            enter: |w| {
                close_menus(w);
                crate::riding::off_at_once(w);
                to_hour(w, 15.0);
                let (sx, sz) = crate::halfbell::stall(1);
                at_place_pitched(
                    w,
                    crate::halfbell::HALFBELL,
                    [sx + 0.9, 0.0, sz - 2.3],
                    [-0.36, 0.0, 0.93],
                    2.7,
                    -0.12,
                );
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "168_horse_bought",
            // E with the money: Hazel is the player's; the prompt says ride her.
            enter: |w| {
                if let Some(h) = hero(w)
                    && let Some(mut b) = w.get_mut::<engine_rpg::Belongings>(h)
                {
                    b.chits = b.chits.max(1700);
                }
                do_soon(w, 4, |w| {
                    let (Some(h), Some(hazel)) = (hero(w), crate::riding::horse_named(w, "hazel"))
                    else {
                        tracing::warn!("tour: no Hazel");
                        return;
                    };
                    w.write_message(engine::world::interact::Interact {
                        actor: h,
                        target: hazel,
                        from: DVec3::ZERO,
                    });
                });
            },
            frames: 26,
            check: None,
        },
        Step {
            name: "169_horse_up",
            // Up on Hazel in Halfbell's yard, saddled: seen from her near side.
            enter: |w| {
                close_menus(w);
                let feet = w
                    .resource::<stage::Site>()
                    .at(crate::halfbell::HALFBELL + DVec3::new(-8.0, 0.0, 2.6));
                let dir = Vec3::new(1.0, 0.0, -0.25).normalize();
                crate::riding::tour_up(w, "hazel", feet, dir);
                ride_camera(w, dir, 2.0, 4.4, -0.14);
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "170_horse_trot",
            // Nine in the morning on the road from the village to the farm: trotting on,
            // the camera behind.
            enter: |w| {
                to_hour(w, 9.0);
                let feet = valley_point(w, [58.0, 0.0, -14.7]);
                let dir = Vec3::new(0.944, 0.0, -0.329);
                crate::riding::tour_up(w, "hazel", feet, dir);
                // The camera a little aside: the horse keeps to the road, not to the camera.
                w.insert_resource(crate::riding::CameraSteers(false));
                ride_camera(w, dir, 0.35, 5.0, -0.12);
                go(w, true, false);
                crate::riding::tour_gait(w, engine_rpg::horses::Gait::Trot);
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "171_horse_gallop",
            // Galloping the same road, seen from ahead and aside.
            enter: |w| {
                let feet = valley_point(w, [46.0, 0.0, -10.5]);
                let dir = Vec3::new(0.944, 0.0, -0.329);
                crate::riding::tour_up(w, "hazel", feet, dir);
                go(w, true, true);
                do_soon(w, 2, |w| {
                    crate::riding::tour_gait(w, engine_rpg::horses::Gait::Gallop)
                });
                ride_camera(w, dir, 2.45, 6.2, -0.1);
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "172_horse_whistle",
            // On foot in the farmyard: a whistle, and the farm's cob Bracken comes up the
            // track at a canter.
            enter: |w| {
                go(w, false, false);
                w.insert_resource(crate::riding::CameraSteers(true));
                crate::riding::off_at_once(w);
                at_place(w, DVec3::ZERO, [-3.0, 0.0, 1.0], [-0.95, 0.0, 0.3], 3.6);
                if let Some(cob) = crate::riding::horse_named(w, "bracken") {
                    let at = w.resource::<stage::Site>().at(DVec3::new(-26.0, 0.0, 7.6));
                    if let Some(mut t) = w.get_mut::<Transform>(cob) {
                        t.translation = at;
                    }
                }
                if let Some(h) = hero(w) {
                    engine_rpg::horses::give(w, h, "bracken", true);
                    crate::riding::whistle_for(w, h);
                }
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "173_title_revealed",
            // Eleven in the morning by the smithy: the hundredth pocket picked unfelt, and the
            // world has a name for the player. Garr, at his door, says so.
            enter: |w| {
                close_menus(w);
                to_hour(w, 11.0);
                at_lane(w, [22.8, -7.2], [-1.0, -0.87], 3.2, -0.12);
                // A tour without the villagers still brings the smith.
                call(w, "rpg.spawn_person", json!({"person": "garr"}));
                call(w, "rpg.title_deed", json!({"deed": "pockets", "n": 99}));
                do_soon(w, 8, |w| {
                    call(w, "rpg.title_deed", json!({"deed": "pockets", "n": 1}));
                });
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "174_titles_screen",
            // The titles screen (Y): Light Fingers worn, Army of One and Ten Faces earned too
            // (a slot each for two), the rest dim with how they are earned and how far along.
            enter: |w| {
                call(w, "rpg.grant_title", json!({"id": "army_of_one"}));
                call(w, "rpg.grant_title", json!({"id": "ten_faces"}));
                call(w, "rpg.title_deed", json!({"deed": "protected", "n": 37}));
                do_soon(w, 2, crate::titles::quiet);
                screen_soon(w, 4, crate::titles::SCREEN);
            },
            frames: 20,
            check: None,
        },
        Step {
            name: "175_breakthrough",
            // Noon by the smithy: a master locksmith robbed, and Lockcraft breaks through: the
            // world slows, the old number struck through, Garr at his door saying so.
            enter: |w| {
                close_menus(w);
                crate::titles::quiet(w);
                to_hour(w, 12.0);
                at_lane(w, [22.8, -7.2], [-1.0, -0.87], 3.2, -0.12);
                call(w, "rpg.spawn_person", json!({"person": "garr"}));
                do_soon(w, 6, |w| {
                    call(
                        w,
                        "rpg.breakthrough",
                        json!({"skill": "lockcraft", "what": "robbed a master locksmith",
                               "points": 5}),
                    );
                });
            },
            frames: 24,
            check: None,
        },
        Step {
            name: "176_awakened",
            // Dusk in the farmyard: level 60, the human limit, broken by the return from death:
            // the card with the gift and the price, the light round the body.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                crate::titles::quiet(w);
                to_hour(w, 18.6);
                at_place(w, DVec3::ZERO, [-3.0, 0.0, 1.0], [-0.95, 0.0, 0.3], 3.4);
                if let Some(h) = hero(w)
                    && let Some(mut p) = w.get_mut::<engine_rpg::stats::Progress>(h)
                {
                    p.level = p.level.max(60);
                }
                do_soon(w, 6, |w| {
                    call(w, "rpg.awaken", json!({"road": "the_return"}));
                });
            },
            frames: 26,
            check: None,
        },
        Step {
            name: "177_beyond_screen",
            // The Beyond screen (U): Awakened by the return, Ascendant of Trespass, two
            // signature techniques named.
            enter: |w| {
                crate::beyond::quiet(w);
                if let Some(h) = hero(w)
                    && let Some(mut p) = w.get_mut::<engine_rpg::stats::Progress>(h)
                {
                    p.level = 92;
                }
                call(
                    w,
                    "rpg.ascend",
                    json!({"domain": "trespass", "claim": "legend", "force": true}),
                );
                call(
                    w,
                    "rpg.name_technique",
                    json!({"name": "King's Empty Vault", "kind": "empty_vault"}),
                );
                call(
                    w,
                    "rpg.name_technique",
                    json!({"name": "Sever the Moment", "kind": "sever_moment"}),
                );
                // The Ascension's card comes a few frames after the call: put it away first.
                do_soon(w, 6, crate::beyond::quiet);
                do_soon(w, 6, crate::titles::quiet);
                screen_soon(w, 8, crate::beyond::SCREEN);
            },
            frames: 20,
            check: None,
        },
        Step {
            name: "178_empty_vault",
            // Night in the tavern: King's Empty Vault, every valuable, door and watcher in the
            // room marked in gold for thirty seconds.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                to_hour(w, 21.0);
                at_place(w, TAVERN, [-3.82, 2.5, -0.95], [0.0, 0.0, -1.0], 3.0);
                do_soon(w, 6, |w| {
                    call(
                        w,
                        "rpg.use_technique",
                        json!({"name": "King's Empty Vault"}),
                    );
                });
            },
            frames: 24,
            check: None,
        },
        Step {
            name: "179_sovereignty",
            // Ten at night on the lane: level 96, the height of Trespass, and its Sovereignty
            // declared: sixty metres where no door keeps you out, till dawn.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                to_hour(w, 22.0);
                at_lane(w, [22.8, -7.2], [-1.0, -0.87], 7.5, -0.32);
                if let Some(h) = hero(w)
                    && let Some(mut p) = w.get_mut::<engine_rpg::stats::Progress>(h)
                {
                    p.level = 96;
                }
                do_soon(w, 6, |w| {
                    call(w, "rpg.sovereignty", json!({}));
                });
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "180_rot_lung",
            // Noon in the farmyard, a day after the cellar's rats: rot lung shows, with its
            // cough, the card saying what it does and what cures it.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                to_hour(w, 12.0);
                at_place(w, DVec3::ZERO, [-3.0, 0.0, 1.0], [-0.95, 0.0, 0.3], 3.2);
                do_soon(w, 6, |w| {
                    call(w, "rpg.afflict", json!({"id": "rot_lung", "at_once": true}));
                });
            },
            frames: 24,
            check: None,
        },
        Step {
            name: "181_what_ails_you",
            // A vampire's bite on top: the sanguine fever, three days from the blood, and the
            // Beyond screen's new plate, what ails you and what cures it.
            enter: |w| {
                crate::beyond::quiet(w);
                call(
                    w,
                    "rpg.afflict",
                    json!({"id": "sanguine_fever", "at_once": true}),
                );
                do_soon(w, 2, crate::beyond::quiet);
                screen_soon(w, 4, crate::beyond::SCREEN);
            },
            frames: 20,
            check: None,
        },
        Step {
            name: "182_sunburn",
            // The fever turned: a vampire three nights without blood, at noon. Pale and
            // red-eyed, and the sun smoking on the skin.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                for id in ["rot_lung", "sanguine_fever"] {
                    call(w, "rpg.cure", json!({"id": id, "force": true}));
                }
                call(
                    w,
                    "rpg.afflict",
                    json!({"id": "vampirism", "at_once": true}),
                );
                if let Some(h) = hero(w)
                    && let Some(mut a) = w.get_mut::<engine_rpg::afflictions::Afflicted>(h)
                {
                    for x in a.held.iter_mut().filter(|x| x.id == "vampirism") {
                        x.stage = 3;
                    }
                }
                to_hour(w, 12.5);
                at_place(w, DVec3::ZERO, [-3.0, 0.0, 1.0], [-0.95, 0.0, 0.3], 1.6);
                do_soon(w, 3, |w| {
                    turn_camera(w, std::f32::consts::PI * 0.9, 1.6, -0.06);
                    // The noon sun on the skin now (the air is read twice a second).
                    surroundings(w, |s| {
                        s.sun = 1.0;
                        s.sheltered = false;
                    });
                });
            },
            frames: 26,
            check: None,
        },
        Step {
            name: "183_feed",
            // Eleven at night: Ostrow in front of you, and the thirst quenched; the bite seen
            // by no one this time.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                to_hour(w, 23.0);
                at_place(w, DVec3::ZERO, [-3.0, 0.0, 1.0], [-0.95, 0.0, 0.3], 2.4);
                facing_you(w, "ostrow", "Ostrow", 1.2);
                do_soon(w, 3, |w| turn_camera(w, 1.25, 2.4, -0.1));
                do_soon(w, 8, |w| {
                    call(w, "rpg.feed", json!({"target": "Ostrow"}));
                });
            },
            frames: 24,
            check: None,
        },
        Step {
            name: "184_full_moon",
            // Half past eleven under the full moon, cured of the blood but bitten by a
            // werebeast long ago: the moon forces the change, the beast's light, and Garr and
            // Una crying out and running.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                call(w, "rpg.cure", json!({"id": "vampirism", "force": true}));
                call(w, "weather.time", json!({"moon_phase": 0.3}));
                surroundings(w, |s| s.moon = 0.3);
                call(
                    w,
                    "rpg.afflict",
                    json!({"id": "lycanthropy", "at_once": true}),
                );
                to_hour(w, 23.5);
                at_place(w, DVec3::ZERO, [-3.0, 0.0, 1.0], [-0.95, 0.0, 0.3], 4.6);
                facing_you(w, "garr", "Garr Holm", 7.0);
                facing_you(w, "una", "Una Vell", 9.0);
                do_soon(w, 2, crate::beyond::quiet);
                do_soon(w, 3, |w| turn_camera(w, 0.7, 4.6, -0.14));
                do_soon(w, 5, |w| {
                    // The full moon rises, in the sky and on the hero now (the air is read
                    // twice a second).
                    call(w, "weather.time", json!({"moon_phase": 0.5}));
                    surroundings(w, |s| s.moon = 0.5);
                });
            },
            frames: 32,
            check: None,
        },
        Step {
            name: "185_hollowed",
            // Noon, the beast cured, and dark magic paid for: corruption at Hollowed, the
            // card saying what the world will do, and the face, eyes dark and wide.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                call(w, "rpg.cure", json!({"id": "lycanthropy", "force": true}));
                to_hour(w, 12.0);
                at_place(w, DVec3::ZERO, [-3.0, 0.0, 1.0], [-0.95, 0.0, 0.3], 1.4);
                do_soon(w, 3, |w| {
                    turn_camera(w, std::f32::consts::PI * 0.92, 1.4, -0.05)
                });
                do_soon(w, 6, |w| {
                    call(w, "rpg.corruption", json!({"set": 70}));
                });
            },
            frames: 26,
            check: None,
        },
        Step {
            name: "186_bench",
            // Noon at the enchanter's bench against the farmhouse's east gable: a plain arming
            // sword in the pack, Edda Moor's frost hatchet and circlet beside it, four
            // enchantments known, and the screen open on the sword with Ember Edge chosen: the
            // vessel's room as gems, the hand's strength, what each thing holds.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                call(w, "rpg.corruption", json!({"set": 0}));
                to_hour(w, 12.0);
                at_place(
                    w,
                    DVec3::ZERO,
                    crate::enchanter::WORK_AT,
                    [-1.0, 0.0, 0.0],
                    2.2,
                );
                if let Some(h) = hero(w)
                    && let Some(mut s) = w.get_mut::<engine_rpg::Skills>(h)
                {
                    let e = s.skills.entry("enchanting".into()).or_default();
                    e.level = e.level.max(55);
                }
                call(w, "rpg.give", json!({"item": "arming_sword", "count": 1}));
                for id in ["ember_edge", "frostbite", "arc", "glow"] {
                    call(w, "rpg.learn_enchantment", json!({"id": id}));
                }
                call(
                    w,
                    "rpg.give_enchanted",
                    json!({"item": "hatchet", "enchantment": "frostbite", "maker": "Edda Moor"}),
                );
                call(
                    w,
                    "rpg.give_enchanted",
                    json!({"item": "iron_circlet", "enchantment": "featherfall",
                           "maker": "Edda Moor"}),
                );
                do_soon(w, 2, crate::beyond::quiet);
                do_soon(w, 4, |w| {
                    crate::enchanter::open(w, Some("arming_sword"), &["ember_edge"]);
                });
            },
            frames: 22,
            check: None,
        },
        Step {
            name: "187_bound",
            // Dusk at the bench: Ember Edge bound into the sword and the sword in the hand,
            // glowing and lighting the gable; the card says what it will do.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                call(
                    w,
                    "rpg.enchant",
                    json!({"item": "arming_sword", "enchantment": "ember_edge"}),
                );
                call(w, "rpg.equip", json!({"item": "arming_sword"}));
                to_hour(w, 19.6);
                at_place(
                    w,
                    DVec3::ZERO,
                    crate::enchanter::WORK_AT,
                    [0.3, 0.0, 1.0],
                    2.4,
                );
                do_soon(w, 3, |w| {
                    turn_camera(w, std::f32::consts::PI * 0.78, 2.4, -0.08)
                });
            },
            frames: 26,
            check: None,
        },
        Step {
            name: "188_ember",
            // A wolf in the yard at dusk, struck with the ember edge: the blow's fire and the
            // wolf left burning.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                to_hour(w, 19.8);
                at_place(w, DVec3::ZERO, [-3.0, 0.0, 1.0], [-0.95, 0.0, 0.3], 3.4);
                foe_beside(w, 2.0, 0.0, "wolf");
                do_soon(w, 3, |w| turn_camera(w, 1.1, 3.4, -0.12));
                do_soon(w, 18, |w| strike_wolves(w, 1));
            },
            frames: 26,
            check: None,
        },
        Step {
            name: "189_arc",
            // Edda Moor's longsword, Frostbite and Arc in one blade: five blows freeze the
            // first wolf solid and the storm jumps from it to the second.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                clear_wolves(w);
                call(
                    w,
                    "rpg.give_enchanted",
                    json!({"item": "longsword", "enchantments": ["frostbite", "arc"],
                           "maker": "Edda Moor"}),
                );
                call(w, "rpg.equip", json!({"item": "longsword"}));
                to_hour(w, 20.0);
                at_place(w, DVec3::ZERO, [-3.0, 0.0, 1.0], [-0.95, 0.0, 0.3], 4.0);
                foe_beside(w, 2.0, 0.0, "wolf");
                foe_beside(w, 4.6, 1.8, "wolf");
                do_soon(w, 3, |w| turn_camera(w, 1.25, 4.0, -0.14));
                do_soon(w, 20, |w| strike_wolves(w, 5));
                do_soon(w, 24, |w| strike_wolves(w, 1));
            },
            frames: 27,
            check: None,
        },
        Step {
            name: "190_glow",
            // Ten at night, the blades put away, and a hood with Glow bound into it: the soft
            // light that follows you over the dark yard.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                clear_wolves(w);
                call(w, "rpg.unequip", json!({"item": "longsword"}));
                call(
                    w,
                    "rpg.give_enchanted",
                    json!({"item": "plain_hood", "enchantment": "glow", "maker": "Edda Moor"}),
                );
                call(w, "rpg.equip", json!({"item": "plain_hood"}));
                to_hour(w, 22.0);
                at_place(w, DVec3::ZERO, [-3.0, 0.0, 1.0], [-0.95, 0.0, 0.3], 3.6);
                do_soon(w, 3, |w| turn_camera(w, 2.3, 3.6, -0.16));
            },
            frames: 26,
            check: None,
        },
        Step {
            name: "191_unmade",
            // Back at the bench by lamplight: Edda Moor's circlet unmade, its Featherfall
            // learned, the card saying where it can now be bound.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                call(w, "rpg.unequip", json!({"item": "plain_hood"}));
                to_hour(w, 21.0);
                at_place(
                    w,
                    DVec3::ZERO,
                    crate::enchanter::WORK_AT,
                    [-1.0, 0.0, 0.0],
                    2.0,
                );
                do_soon(w, 3, |w| {
                    turn_camera(w, std::f32::consts::PI * 0.7, 2.2, -0.1)
                });
                do_soon(w, 8, |w| {
                    call(w, "rpg.unmake", json!({"item": "iron_circlet"}));
                });
            },
            frames: 26,
            check: None,
        },
        Step {
            name: "192_bitten",
            // Mid-afternoon in the yard, in a jerkin and a leather cap with a plain sword, two
            // wolves at the hero: the left forearm bitten and bleeding, the right knee
            // crippled and locked, a claw across the brow; the warnings say what each costs.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                clear_wolves(w);
                for item in ["plain_hood", "longsword", "arming_sword"] {
                    call(w, "rpg.unequip", json!({"item": item}));
                }
                for item in ["jerkin", "leather_cap", "arming_sword"] {
                    call(w, "rpg.give", json!({"item": item, "count": 1}));
                    call(w, "rpg.equip", json!({"item": item}));
                }
                call(w, "rpg.give", json!({"item": "chit", "count": 300}));
                to_hour(w, 15.0);
                at_place(w, DVec3::ZERO, [-3.0, 0.0, 1.0], [-0.95, 0.0, 0.3], 3.4);
                foe_beside(w, 1.8, -0.9, "wolf");
                foe_beside(w, 2.3, 1.1, "wolf");
                do_soon(w, 3, |w| turn_camera(w, 1.1, 3.4, -0.12));
                do_soon(w, 10, |w| {
                    for (zone, wound, bleeding, locked, how) in [
                        ("left forearm", 0.42, 0.7, false, "bite"),
                        ("right knee", 0.62, 0.2, true, "bite"),
                        ("head", 0.28, 0.0, false, "claw"),
                    ] {
                        call(
                            w,
                            "rpg.hurt_zone",
                            json!({"zone": zone, "wound": wound, "bleeding": bleeding,
                                   "locked": locked, "by": "a wolf", "how": how}),
                        );
                    }
                    call(w, "rpg.wear", json!({"item": "jerkin", "condition": 0.42}));
                    call(
                        w,
                        "rpg.wear",
                        json!({"item": "arming_sword", "condition": 0.55}),
                    );
                });
            },
            frames: 26,
            check: None,
        },
        Step {
            name: "193_body",
            // The wolves gone, Your body (O): the figure with the bleeding forearm ringed in
            // red, the crippled knee, the hurt brow; each wound, what did it and what it
            // needs; what it costs (spells fizzle, breath comes back slower); the battered
            // jerkin and sword; no healer here.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                clear_wolves(w);
                do_soon(w, 4, crate::body::open);
            },
            frames: 20,
            check: None,
        },
        Step {
            name: "194_bound",
            // A bandage and a splint from the pack: linen on every wound, splints on the
            // knee, the bleeding stopped; the knee will hold for a day.
            enter: |w| {
                close_menus(w);
                call(w, "rpg.give", json!({"item": "bandage", "count": 2}));
                call(w, "rpg.give", json!({"item": "splint", "count": 1}));
                do_soon(w, 2, |w| {
                    call(w, "rpg.treat", json!({"how": "bandage"}));
                    call(w, "rpg.treat", json!({"how": "splint"}));
                });
                do_soon(w, 6, crate::body::open);
            },
            frames: 22,
            check: None,
        },
        Step {
            name: "195_healer",
            // Una Vell the healer come to the farm: she closes every wound for her price and
            // leaves no scar (the card).
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                facing_you(w, "una", "Una Vell", 1.6);
                do_soon(w, 3, |w| turn_camera(w, 0.9, 3.2, -0.1));
                do_soon(w, 12, |w| {
                    if let Some(u) = named(w, "Una Vell") {
                        call(
                            w,
                            "rpg.treat",
                            json!({"how": "healer", "healer": u.to_bits()}),
                        );
                    }
                });
            },
            frames: 28,
            check: None,
        },
        Step {
            name: "196_scarred",
            // A bandit's cut across the chest, bound and slept on without a healer: by
            // morning it has closed and left its scar (the card), and Your body shows it.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                call(
                    w,
                    "rpg.hurt_zone",
                    json!({"zone": "chest", "wound": 0.34, "by": "a bandit", "how": "cut"}),
                );
                call(w, "rpg.treat", json!({"how": "bandage"}));
                to_hour(w, 9.0);
                at_place(w, DVec3::ZERO, [-3.0, 0.0, 1.0], [-0.95, 0.0, 0.3], 3.0);
                do_soon(w, 3, |w| turn_camera(w, 0.6, 3.0, -0.1));
            },
            frames: 26,
            check: None,
        },
        Step {
            name: "197_mended",
            // Garr Holm the smith at the farm, the sword snapped and the jerkin battered:
            // Your body lists the wear, the price of each, and who can help; M has Garr mend
            // the worst to good as new.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                call(
                    w,
                    "rpg.wear",
                    json!({"item": "arming_sword", "condition": 0.0}),
                );
                call(w, "rpg.wear", json!({"item": "jerkin", "condition": 0.31}));
                facing_you(w, "garr", "Garr Holm", 1.8);
                do_soon(w, 4, crate::body::open);
                do_soon(w, 12, |w| {
                    let r = crate::body::mend_worst(w);
                    crate::body::said(w, &r, "Garr Holm mends the sword to good as new.");
                });
            },
            frames: 24,
            check: None,
        },
        Step {
            name: "198_tonic",
            // A wolf at the hero in the yard, the mended sword in hand: a bull tonic drunk
            // (harder blows for a minute, the toast says so) and two blows land on it.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                clear_wolves(w);
                call(w, "rpg.give", json!({"item": "bull_tonic", "count": 1}));
                at_place(w, DVec3::ZERO, [-3.0, 0.0, 1.0], [-0.95, 0.0, 0.3], 3.2);
                foe_beside(w, 2.0, 0.2, "wolf");
                do_soon(w, 3, |w| turn_camera(w, 0.9, 3.4, -0.12));
                do_soon(w, 6, |w| {
                    call(w, "rpg.use_item", json!({"item": "bull_tonic"}));
                });
                do_soon(w, 12, |w| strike_wolves(w, 2));
            },
            frames: 24,
            check: None,
        },
        Step {
            name: "199_coated",
            // Wolfsbane rubbed on the blade (three cuts, the toast says), and one cut: the wolf
            // breathes green, poisoned and slowed.
            enter: |w| {
                close_menus(w);
                call(
                    w,
                    "rpg.give",
                    json!({"item": "wolfsbane_coating", "count": 1}),
                );
                do_soon(w, 3, |w| {
                    call(w, "rpg.use_item", json!({"item": "wolfsbane_coating"}));
                });
                do_soon(w, 10, |w| strike_wolves(w, 1));
            },
            frames: 26,
            check: None,
        },
        Step {
            name: "200_slipped",
            // Ostrow at the bench with his cup: a nightcap slipped in unseen, and a little
            // later he drops where he stands, asleep for hours.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                clear_wolves(w);
                call(w, "rpg.give", json!({"item": "nightcap", "count": 1}));
                at_place(w, DVec3::ZERO, [-3.0, 0.0, 1.0], [-0.95, 0.0, 0.3], 3.0);
                facing_you(w, "ostrow", "Ostrow", 1.3);
                do_soon(w, 3, |w| turn_camera(w, 1.0, 3.2, -0.14));
                do_soon(w, 6, |w| {
                    if let Some(o) = named(w, "Ostrow") {
                        call(
                            w,
                            "rpg.slip",
                            json!({"target": o.to_bits(), "item": "nightcap", "roll": 0.0}),
                        );
                    }
                });
                // The draught's while passes.
                do_soon(w, 9, |w| {
                    w.write_message(engine::world::WaitRequest { hours: 0.05 });
                });
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "201_smoke",
            // Una Vell and Garr Holm side by side across the yard: a jar of sleeping smoke
            // breaks between them, the lilac cloud builds for a few breaths, and both drop.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                call(w, "rpg.give", json!({"item": "sleeping_smoke", "count": 1}));
                at_place(w, DVec3::ZERO, [-2.0, 0.0, -2.0], [-0.3, 0.0, -0.95], 3.6);
                beside_you(w, "una", "Una Vell", 4.0, -0.8);
                beside_you(w, "garr", "Garr Holm", 4.0, 0.8);
                do_soon(w, 3, |w| turn_camera(w, 0.45, 4.6, -0.16));
                do_soon(w, 6, |w| {
                    let Some(h) = hero(w) else { return };
                    let t = *w.get::<Transform>(h).expect("hero");
                    let f = t.rotation * Vec3::NEG_Z;
                    let fwd = Vec3::new(f.x, 0.0, f.z).normalize_or_zero().as_dvec3();
                    let at = t.translation - DVec3::Y * 0.6 + fwd * 4.0;
                    call(
                        w,
                        "rpg.throw",
                        json!({"item": "sleeping_smoke", "at": [at.x, at.y, at.z]}),
                    );
                });
            },
            frames: 80,
            check: None,
        },
        Step {
            name: "202_blood",
            // Your body (O) after a night's work: In your blood lists warmth and steady hands
            // with their time left, a viper's bite still poisoning, sleep building, and venom
            // on the blade for two more cuts.
            enter: |w| {
                close_menus(w);
                for (item, n) in [("warmth", 1), ("steady_hand", 1), ("marsh_viper_venom", 1)] {
                    call(w, "rpg.give", json!({"item": item, "count": n}));
                }
                call(w, "rpg.use_item", json!({"item": "warmth"}));
                call(w, "rpg.use_item", json!({"item": "steady_hand"}));
                call(w, "rpg.coat", json!({"item": "marsh_viper_venom"}));
                call(
                    w,
                    "rpg.affect",
                    json!({"effect": "poisoned", "power": 1.5, "secs": 40}),
                );
                call(
                    w,
                    "rpg.affect",
                    json!({"effect": "asleep", "secs": 30, "build": 0.45}),
                );
                do_soon(w, 4, crate::body::open);
            },
            frames: 20,
            check: None,
        },
        Step {
            name: "203_night_eyes",
            // The yard at midnight, no lamp: night eyes drunk, and the dark round the hero
            // opens in a cold light.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                call(w, "rpg.affect", json!({"effect": "poisoned", "end": true}));
                call(w, "rpg.give", json!({"item": "night_eyes", "count": 1}));
                to_hour(w, 23.5);
                at_place(w, DVec3::ZERO, [-3.0, 0.0, 1.0], [-0.95, 0.0, 0.3], 3.6);
                do_soon(w, 3, |w| turn_camera(w, 0.7, 4.0, -0.18));
                do_soon(w, 8, |w| {
                    call(w, "rpg.use_item", json!({"item": "night_eyes"}));
                });
            },
            frames: 26,
            check: None,
        },
        Step {
            name: "204_tinkers_table",
            // The tinker's table in the shed, a lantern over its vice and parts: a spring trap
            // taken apart (its pattern learned, the card), and the table's screen on its
            // Tinkering tab, what the pattern lets you build now and what still waits.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                clear_wolves(w);
                call(
                    w,
                    "rpg.affect",
                    json!({"effect": "night_eyes", "end": true}),
                );
                to_hour(w, 10.5);
                call(
                    w,
                    "rpg.train_free",
                    json!({"skills": ["engineering"], "to": 30}),
                );
                for (item, n) in [
                    ("wire", 6),
                    ("springs_and_gears", 8),
                    ("iron_ingot", 4),
                    ("small_bell", 2),
                    ("brass_fittings", 3),
                    ("spring_trap", 1),
                ] {
                    call(w, "rpg.give", json!({"item": item, "count": n}));
                }
                at_place(w, DVec3::ZERO, crate::tinker::WORK_AT, [1.0, 0.0, 0.0], 2.6);
                do_soon(w, 3, |w| {
                    if let Some(t) = crate::tinker::table(w) {
                        call(
                            w,
                            "rpg.take_apart",
                            json!({"item": "spring_trap", "station": t.to_bits()}),
                        );
                    }
                });
                do_soon(w, 6, |w| {
                    if let Some(t) = crate::tinker::table(w)
                        && let Err(e) = crate::craft::open(w, t)
                    {
                        tracing::warn!("tour: tinker's table: {e}");
                    }
                });
            },
            frames: 22,
            check: None,
        },
        Step {
            name: "205_snare",
            // A snare set in the yard's grass, and a rabbit run into it: the noose drawn tight
            // and the toast says what it caught.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                at_place(w, DVec3::ZERO, [-3.0, 0.0, 1.0], [-0.95, 0.0, 0.3], 2.6);
                do_soon(w, 2, |w| {
                    crate::tinker::set_ahead(w, "snare", 2.0, 0.3, json!({}));
                });
                do_soon(w, 3, |w| turn_camera(w, 0.7, 2.6, -0.32));
                do_soon(w, 6, |w| {
                    crate::tinker::animal_ahead(w, "rabbit", "rabbit", "a rabbit", 2.6, 2.6);
                });
                do_soon(w, 48, |w| {
                    if let Some(r) = named(w, "a rabbit") {
                        crate::tinker::walk_over(w, r, "snare", 3.0, 0.0);
                    }
                });
            },
            frames: 76,
            check: None,
        },
        Step {
            name: "206_jaws",
            // A spring trap laid open between the hero and a wolf coming at them: it steps in,
            // the jaws stand shut on its leg, and it is held where it is.
            enter: |w| {
                close_menus(w);
                horse_aside(w);
                crate::beyond::quiet(w);
                at_place(w, DVec3::ZERO, [-2.0, 0.0, -2.0], [-0.3, 0.0, -0.95], 3.0);
                do_soon(w, 2, |w| {
                    crate::tinker::set_ahead(w, "spring_trap", 2.4, 0.0, json!({}));
                });
                do_soon(w, 3, |w| turn_camera(w, 0.75, 3.2, -0.26));
                do_soon(w, 30, |w| {
                    foe_beside(w, 6.0, 0.4, "wolf");
                });
                do_soon(w, 46, |w| {
                    if let Some(&wolf) = wolves(w).first() {
                        crate::tinker::walk_over(w, wolf, "spring_trap", 4.5, 0.0);
                    }
                });
            },
            frames: 84,
            check: None,
        },
        Step {
            name: "207_bell",
            // A tripwire bell across the path, and Ostrow walking home through it: the bell
            // swings and rings (heard 30 m off), and the toast says who crossed.
            enter: |w| {
                close_menus(w);
                horse_aside(w);
                crate::beyond::quiet(w);
                clear_wolves(w);
                at_place(w, DVec3::ZERO, [-3.0, 0.0, 1.0], [-0.95, 0.0, 0.3], 3.0);
                do_soon(w, 2, |w| {
                    crate::tinker::set_ahead(w, "tripwire_bell", 2.4, 0.0, json!({}));
                });
                do_soon(w, 3, |w| {
                    beside_you(w, "ostrow", "Ostrow", 5.5, 0.2);
                });
                do_soon(w, 4, |w| turn_camera(w, 0.85, 3.4, -0.2));
                do_soon(w, 44, |w| {
                    if let Some(o) = named(w, "Ostrow") {
                        crate::tinker::walk_over(w, o, "bell", 1.5, 1.4);
                    }
                });
            },
            frames: 80,
            check: None,
        },
        Step {
            name: "208_decoy",
            // A clockwork decoy wound and let go: the brass walker trundles off across the
            // yard on its wheels, coughing and scuffing like a careless thief.
            enter: |w| {
                close_menus(w);
                horse_aside(w);
                crate::beyond::quiet(w);
                if let Some(o) = named(w, "Ostrow") {
                    w.entity_mut(o).remove::<crate::tinker::WalkTo>();
                }
                at_place(w, DVec3::ZERO, [-3.0, 0.0, 1.0], [-0.95, 0.0, 0.3], 2.8);
                do_soon(w, 2, |w| {
                    crate::tinker::set_ahead(w, "clockwork_decoy", 1.2, 0.0, json!({}));
                });
                do_soon(w, 3, |w| turn_camera(w, 1.15, 3.0, -0.24));
            },
            frames: 76,
            check: None,
        },
        Step {
            name: "209_lock",
            // In the shed by the tinker's table: a strongbox lock fitted to the hero's own
            // strongbox, as good as their Engineering (the card); their keys open it.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                call(w, "rpg.give", json!({"item": "strongbox_lock", "count": 1}));
                at_place(w, DVec3::ZERO, crate::tinker::WORK_AT, [1.0, 0.0, 0.0], 2.6);
                do_soon(w, 2, |w| {
                    crate::tinker::strongbox_ahead(w, "Your strongbox", 0.9, -0.7, false);
                });
                do_soon(w, 3, |w| turn_camera(w, 0.8, 2.6, -0.3));
                do_soon(w, 8, |w| {
                    if let Some(b) = named(w, "Your strongbox") {
                        call(
                            w,
                            "rpg.fit_lock",
                            json!({"item": "strongbox_lock", "target": b.to_bits()}),
                        );
                    }
                });
            },
            frames: 24,
            check: None,
        },
        Step {
            name: "210_blast",
            // A powder charge by a locked strongbox out in the yard, its fuse burnt down: the
            // blast, fire and smoke and a flash, the lock blown open (the toast), heard across
            // the valley.
            enter: |w| {
                close_menus(w);
                horse_aside(w);
                crate::beyond::quiet(w);
                call(w, "rpg.give", json!({"item": "powder_charge", "count": 1}));
                at_place(w, DVec3::ZERO, [-2.0, 0.0, -2.0], [-0.3, 0.0, -0.95], 4.0);
                do_soon(w, 2, |w| {
                    crate::tinker::strongbox_ahead(w, "Ostrow's strongbox", 5.4, 0.8, true);
                    crate::tinker::set_ahead(w, "powder_charge", 4.6, 0.4, json!({"delay_s": 2.0}));
                });
                do_soon(w, 3, |w| turn_camera(w, 0.6, 4.6, -0.18));
            },
            frames: 50,
            check: None,
        },
        Step {
            name: "211_anvil",
            // The West End smithy in the morning, the hero at the anvil with tongs and hammer:
            // a bar held glowing on the anvil's face, the hammer coming down, sparks.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                to_hour(w, 10.0);
                at_lane(w, [20.9, -7.8], [-0.9, -1.1], 1.6, -0.24);
                crate::smithy::tour_work(
                    w,
                    Some((crate::smithy::Work::Forge, crate::smithy::ANVIL)),
                    false,
                );
                do_soon(w, 2, |w| turn_camera(w, 1.1, 2.2, -0.2));
            },
            frames: 44,
            check: None,
        },
        Step {
            name: "212_quench",
            // Off the anvil: turned to the slack tub at the left, the bar plunged hissing into
            // the water, steam rolling up.
            enter: |w| {
                crate::smithy::tour_work(w, None, true);
            },
            // The bar in the water (1.1 s in), the steam a moment on.
            frames: 34,
            check: None,
        },
        Step {
            name: "213_bellows",
            // Ore on the heat: at the forge, the bellows' tail pumped down at the right hand,
            // the coals flaring.
            enter: |w| {
                crate::smithy::tour_work(
                    w,
                    Some((crate::smithy::Work::Bellows, crate::smithy::ANVIL)),
                    false,
                );
                do_soon(w, 2, |w| turn_camera(w, -1.1, 2.2, -0.2));
            },
            frames: 42,
            check: None,
        },
        Step {
            name: "214_mortar",
            // Vell's herb table in the afternoon: herbs ground in the stone mortar, a flask of
            // the brew and a vial waiting by it.
            enter: |w| {
                to_hour(w, 14.0);
                at_house(w, "vell", [1.3, 0.3], [1.0, 0.15], 1.3, -0.26);
                crate::smithy::tour_work(
                    w,
                    Some((crate::smithy::Work::Mortar, "westend vell herb table")),
                    false,
                );
                do_soon(w, 2, |w| turn_camera(w, -0.9, 1.5, -0.32));
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "215_pour",
            // Taken off the heat: the flask tipped over the vial, the brew poured.
            enter: |w| {
                crate::smithy::tour_work(w, None, true);
            },
            // The flask tipped (1.55 s in).
            frames: 32,
            check: None,
        },
        Step {
            name: "216_strongbox",
            // Hask Coldwater's strongbox at the back of the Smugglers' Cut by night: knelt at,
            // its lid heaved up on its hinges with both hands, the coin inside.
            enter: |w| {
                close_menus(w);
                to_hour(w, 21.0);
                at_cave(w, 1, "den", [1.2, 0.0, -0.3], [0.6, 0.0, -0.8], 2.2, -0.15);
                do_soon(w, 2, |w| {
                    let Some(h) = hero(w) else { return };
                    let box_ = {
                        let mut q = w
                            .query::<(Entity, &crate::cave::CaveChest, &engine_rpg::ItemContainer)>(
                            );
                        q.iter(w)
                            .find(|(_, c, i)| {
                                c.0 == "smugglers_cut" && i.label.contains("strongbox")
                            })
                            .map(|(e, ..)| e)
                    };
                    if let Some(b) = box_ {
                        let from = w.get::<Transform>(h).map_or(DVec3::ZERO, |t| t.translation);
                        w.write_message(engine::world::interact::Interact {
                            actor: h,
                            target: b,
                            from,
                        });
                    }
                });
                do_soon(w, 4, |w| turn_camera(w, 1.25, 2.0, -0.24));
            },
            // The lid let go at the top of the heave (1.6 s in), falling open.
            frames: 38,
            check: None,
        },
        Step {
            name: "217_behind",
            // Night in the Smugglers' Cut's store: crouched unseen at a smuggler's back, the
            // screen behind them: choke, knock out or kill, each with its chance, its noise and
            // the crime if seen.
            enter: |w| {
                close_menus(w);
                to_hour(w, 22.0);
                at_cave(
                    w,
                    1,
                    "store",
                    [0.6, 0.0, 0.4],
                    [-0.6, 0.0, -0.8],
                    2.4,
                    -0.15,
                );
                do_soon(w, 10, |w| {
                    if let Some(foe) = behind_foe(w, "smugglers_cut", "Smuggler 1", 0.85) {
                        w.insert_resource(TourVictim(foe));
                    }
                });
                do_soon(w, 13, |w| turn_camera(w, 1.3, 2.3, -0.16));
                do_soon(w, 18, |w| {
                    if let Some(v) = w.get_resource::<TourVictim>().map(|v| v.0) {
                        let _ = crate::thief::open_pockets(w, v);
                    }
                });
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "218_choked",
            // Choke chosen: stepped in at their back, the arm round the throat, and the
            // smuggler limp in the hold at 2.8 s (the animation's paired clips), out cold;
            // quiet, nobody heard. The shot at 3 s, the body just gone limp.
            enter: |w| {
                close_menus(w);
                if let Some(v) = w.get_resource::<TourVictim>().map(|v| v.0) {
                    crate::takedown::tour(w, v, engine_rpg::takedowns::How::Choke);
                }
                do_soon(w, 2, |w| turn_camera(w, 1.5, 2.4, -0.2));
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "219_knocked_out",
            // The other smuggler, a club in hand: one blow to the back of the head (at 0.45 s),
            // a thud, and they crumple forward; the shot just after the blow.
            enter: |w| {
                close_menus(w);
                call(w, "rpg.give", json!({"item": "club"}));
                call(w, "rpg.equip", json!({"item": "club"}));
                do_soon(w, 2, |w| {
                    if let Some(foe) = behind_foe(w, "smugglers_cut", "Smuggler 2", 0.85) {
                        w.insert_resource(TourVictim(foe));
                        crate::takedown::tour(w, foe, engine_rpg::takedowns::How::Knockout);
                    }
                });
                do_soon(w, 4, |w| turn_camera(w, -1.2, 2.4, -0.18));
            },
            frames: 15,
            check: None,
        },
        Step {
            name: "220_killed",
            // In the den, a dirk: a hand over the mouth and the blade in under the ribs (at
            // 0.6 s), without a sound (murder, if anyone but a bandit had seen it); the shot
            // mid-hold, 1.3 s in.
            enter: |w| {
                close_menus(w);
                call(w, "rpg.give", json!({"item": "dirk"}));
                call(w, "rpg.equip", json!({"item": "dirk"}));
                at_cave(w, 1, "den", [-1.0, 0.0, 1.0], [0.6, 0.0, -0.8], 2.4, -0.15);
                do_soon(w, 10, |w| {
                    if let Some(foe) = behind_foe(w, "smugglers_cut", "Smuggler", 0.85) {
                        w.insert_resource(TourVictim(foe));
                        crate::takedown::tour(w, foe, engine_rpg::takedowns::How::Lethal);
                    }
                });
                do_soon(w, 12, |w| turn_camera(w, 1.2, 2.4, -0.18));
            },
            frames: 36,
            check: None,
        },
        Step {
            name: "221_shouldered",
            // The knocked-out smuggler lifted where he fell: the hero squats beside his hips,
            // fists in his belt, hauls him up over the right shoulder and stands, slowed to a
            // walk under him.
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| {
                    let Some(body) = named(w, "Smuggler 2") else {
                        return;
                    };
                    crate::bodies::lift(w, body);
                    w.insert_resource(TourVictim(body));
                });
                do_soon(w, 4, |w| turn_camera(w, 1.0, 2.9, -0.22));
            },
            frames: 58,
            check: None,
        },
        Step {
            name: "222_tipped_in",
            // Carried to the store's crate, its lid lifted, and shrugged off the shoulder into
            // it: hidden there, found by nobody.
            enter: |w| {
                close_menus(w);
                let Some(v) = w.get_resource::<TourVictim>().map(|v| v.0) else {
                    return;
                };
                let Some((_, ct)) = store_crate(w, v) else {
                    return;
                };
                let front = (ct.rotation * Vec3::Z).with_y(0.0).normalize_or(Vec3::Z);
                let floor = ct.translation.y - 0.3;
                let near = ct.translation + (front * 1.6).as_dvec3();
                if let Some(h) = hero(w) {
                    flow::place_hero(w, h, DVec3::new(near.x, floor, near.z), -front);
                }
                do_soon(w, 2, |w| {
                    if let Some(v) = w.get_resource::<TourVictim>().map(|v| v.0)
                        && let Some((c, _)) = store_crate(w, v)
                    {
                        crate::bodies::put_down(w, Some(c));
                    }
                });
                do_soon(w, 3, |w| turn_camera(w, 1.1, 2.8, -0.26));
            },
            frames: 20,
            check: None,
        },
        Step {
            name: "223_found",
            // Hask Coldwater comes through from the den and finds the other smuggler out cold
            // on the floor: he cries out, the place is roused, and he runs to them.
            enter: |w| {
                close_menus(w);
                let (Some(hask), Some(s1), Some(h)) =
                    (named(w, "Hask Coldwater"), named(w, "Smuggler 1"), hero(w))
                else {
                    return;
                };
                let (Some(p), Some(me)) = (
                    w.get::<Transform>(s1).map(|t| t.translation),
                    w.get::<Transform>(h).map(|t| t.translation),
                ) else {
                    return;
                };
                let to_me = (me - p).with_y(0.0).normalize_or(DVec3::Z);
                let across = DVec3::new(-to_me.z, 0.0, to_me.x);
                let at = p + across * 4.0;
                let face = (p - at).as_vec3().with_y(0.0).normalize_or(Vec3::NEG_Z);
                if let Some(mut t) = w.get_mut::<Transform>(hask) {
                    t.translation = DVec3::new(at.x, t.translation.y.max(p.y), at.z);
                    t.rotation = Quat::from_rotation_arc(Vec3::NEG_Z, face);
                }
                if let Some(mut b) = w.get_mut::<engine_npc::NpcBrain>(hask) {
                    b.order = None;
                }
                w.write_message(engine::world::MindEffect {
                    target: h,
                    kind: engine::world::MindKind::Veil,
                    secs: 600.0,
                    source: None,
                });
                flow::face(w, h, (p - me).as_vec3());
                do_soon(w, 2, |w| turn_camera(w, 0.25, 3.4, -0.2));
            },
            frames: 26,
            check: None,
        },
        Step {
            name: "224_shaken_awake",
            // Kneeling by them three seconds, he shakes them awake, and they get up.
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| turn_camera(w, 0.25, 3.4, -0.2));
            },
            frames: 110,
            check: None,
        },
        Step {
            name: "225_laying",
            // Back in the yard, a spring trap laid by hand: down on one knee, the trap on the
            // grass ahead, both palms pressing its springs flat to lay the jaws open.
            enter: |w| {
                close_menus(w);
                horse_aside(w);
                crate::beyond::quiet(w);
                clear_devices(w);
                to_hour(w, 15.0);
                at_place(w, DVec3::ZERO, [-3.0, 0.0, 1.0], [-0.95, 0.0, 0.3], 2.6);
                do_soon(w, 2, |w| lay_by_hand(w, "spring_trap"));
                do_soon(w, 3, |w| turn_camera(w, 1.05, 2.5, -0.3));
            },
            frames: 36,
            check: None,
        },
        Step {
            name: "226_winding",
            // A clockwork decoy set on its wheels, steadied by the left palm on its head while
            // the right turns the key in its back.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                at_place(w, DVec3::ZERO, [-3.5, 0.0, 2.2], [-0.95, 0.0, 0.3], 2.6);
                do_soon(w, 2, |w| lay_by_hand(w, "clockwork_decoy"));
                do_soon(w, 3, |w| turn_camera(w, 1.2, 2.4, -0.28));
            },
            frames: 50,
            check: None,
        },
        Step {
            name: "227_caught",
            // Someone else's spring trap in the grass, stepped in: held by the left ankle in
            // the shut jaws, hauling at the leg and prying at the iron.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                clear_devices(w);
                at_place(w, DVec3::ZERO, [-2.0, 0.0, -2.0], [-0.3, 0.0, -0.95], 2.8);
                do_soon(w, 2, |w| {
                    if let Some(t) = crate::tinker::set_ahead(w, "spring_trap", 1.4, 0.0, json!({}))
                        && let Some(mut d) = w.get_mut::<engine_rpg::tinkering::Device>(t)
                    {
                        d.mine = false;
                    }
                });
                do_soon(w, 3, |w| turn_camera(w, 1.35, 2.6, -0.2));
                do_soon(w, 46, |w| {
                    let (Some(h), Some((_, at))) =
                        (hero(w), crate::tinker::nearest_device(w, "spring_trap"))
                    else {
                        return;
                    };
                    let dir = crate::flow::facing(w, h);
                    crate::flow::place_hero(w, h, at, dir);
                });
            },
            frames: 86,
            check: None,
        },
        Step {
            name: "228_caged",
            // Out of the jaws; the hero's cage trap set in the yard, its door towards them,
            // and Ostrow walked into it: sat on his heels under its roof, fists on the door's
            // bars, shaking them.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                call(w, "rpg.free", json!({"release": true}));
                clear_devices(w);
                at_place(w, DVec3::ZERO, [-3.0, 0.0, 1.0], [-0.95, 0.0, 0.3], 3.0);
                do_soon(w, 2, |w| {
                    if let Some(c) = crate::tinker::set_ahead(w, "cage_trap", 3.0, 0.0, json!({}))
                        && let Some(mut t) = w.get_mut::<Transform>(c)
                    {
                        t.rotation *= Quat::from_rotation_y(std::f32::consts::PI);
                    }
                    beside_you(w, "ostrow", "Ostrow", 5.0, 2.2);
                });
                do_soon(w, 3, |w| turn_camera(w, 0.45, 3.4, -0.22));
                do_soon(w, 44, |w| {
                    if let Some(o) = named(w, "Ostrow") {
                        crate::tinker::walk_over(w, o, "cage", 1.4, 0.0);
                    }
                });
            },
            frames: 124,
            check: None,
        },
        Step {
            name: "229_creeping",
            // Round 16, being heard. Crouched in plain clothes, creeping over the grass: the
            // sneak eye's new sound bar under the light bar, short and blue, and the floor and
            // how far a step carries under it.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                call(w, "rpg.free", json!({"release": true}));
                clear_devices(w);
                to_hour(w, 15.0);
                at_place(w, DVec3::ZERO, [-3.0, 0.0, 1.0], [-0.95, 0.0, 0.3], 2.6);
                crouch_soon(w);
                do_soon(w, 6, |w| go(w, true, false));
                do_soon(w, 3, |w| turn_camera(w, 0.0, 2.6, -0.18));
            },
            frames: 34,
            check: None,
        },
        Step {
            name: "230_clanking",
            // The same creep in plate on the farmhouse's boards: the bar long and amber.
            enter: |w| {
                close_menus(w);
                go(w, false, false);
                for item in ["cuirass", "sabatons", "plate_legs"] {
                    call(w, "rpg.give", json!({"item": item, "count": 1}));
                    call(w, "rpg.equip", json!({"item": item}));
                }
                at_place(w, DVec3::ZERO, [-9.2, 0.21, -7.3], [0.3, 0.0, -0.95], 2.2);
                crouch_soon(w);
                do_soon(w, 6, |w| go(w, true, false));
                do_soon(w, 3, |w| turn_camera(w, 0.0, 2.2, -0.2));
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "231_stone",
            // Out in the yard, a stone lobbed past Ostrow: where it lands is heard, and he
            // turns from his work and walks over to look.
            enter: |w| {
                close_menus(w);
                go(w, false, false);
                crouch(w, false);
                at_place(w, DVec3::ZERO, [-3.0, 0.0, 1.0], [-0.95, 0.0, 0.3], 3.2);
                beside_you(w, "ostrow", "Ostrow", 5.0, 1.2);
                call(w, "rpg.give", json!({"item": "pebble", "count": 3}));
                do_soon(w, 3, |w| {
                    let Some(h) = hero(w) else { return };
                    let Some(p) = w.get::<Transform>(h).map(|t| t.translation) else {
                        return;
                    };
                    let f = crate::flow::facing(w, h).as_dvec3();
                    let at = p - DVec3::Y * 0.95 + f * 11.0;
                    if let Err(e) = crate::hearing::throw_stone(w, Some(at)) {
                        tracing::warn!("tour: stone: {e}");
                    }
                });
                do_soon(w, 4, |w| turn_camera(w, 0.7, 4.2, -0.22));
            },
            frames: 95,
            check: None,
        },
        Step {
            name: "232_lamplit",
            // Night in the farmhouse: the lantern over the table burning.
            enter: |w| {
                close_menus(w);
                to_hour(w, 21.0);
                at_place(w, DVec3::ZERO, [-6.8, 0.21, -8.7], [0.0, 0.0, -1.0], 2.0);
                do_soon(w, 3, |w| turn_camera(w, 0.5, 2.0, -0.1));
            },
            frames: 16,
            check: None,
        },
        Step {
            name: "233_pinched_out",
            // Put out: the room dark but for the hearth and the window.
            enter: |w| {
                close_menus(w);
                let (Some(h), Some(l)) = (hero(w), farm_lantern(w)) else {
                    return;
                };
                crate::lamps::douse(w, l, Some(h));
                do_soon(w, 1, |w| turn_camera(w, 0.5, 2.0, -0.1));
            },
            frames: 6,
            check: None,
        },
        Step {
            name: "234_relit",
            // Ostrow comes in, sees the lantern dark when it should burn, goes over and lights
            // it again: someone has been here, and he knows it.
            enter: |w| {
                close_menus(w);
                beside_you(w, "ostrow", "Ostrow", 2.2, 1.6);
                do_soon(w, 2, |w| turn_camera(w, 0.9, 2.6, -0.12));
            },
            frames: 125,
            check: None,
        },
        Step {
            name: "235_floury",
            // By day: through the flour spilt from a split sack by the wall and on toward the
            // door, white prints left on the boards behind, fainter step by step.
            enter: |w| {
                close_menus(w);
                to_hour(w, 15.0);
                if let Some(o) = named(w, "Ostrow") {
                    call(w, "npc.errand", json!({"who": o.to_bits(), "off": true}));
                    let away = stage::FARM_FLOUR + DVec3::new(30.0, 0.0, 10.0);
                    let site = *w.resource::<stage::Site>();
                    let tr = Transform::from_translation(site.at(away));
                    w.entity_mut(o).insert((tr, GlobalTransform::from(tr)));
                }
                let f = stage::FARM_FLOUR;
                at_place(
                    w,
                    DVec3::ZERO,
                    [f.x - 0.3, 0.21, f.z - 0.2],
                    [0.55, 0.0, 0.83],
                    2.4,
                );
                do_soon(w, 4, |w| go(w, true, false));
                do_soon(w, 40, |w| go(w, false, false));
                do_soon(w, 44, |w| turn_camera(w, 2.9, 2.6, -0.62));
            },
            frames: 58,
            check: None,
        },
        Step {
            name: "236_followed",
            // Ostrow, home again, finds the prints and follows them, a few at a time.
            enter: |w| {
                close_menus(w);
                let f = stage::FARM_FLOUR;
                let site = *w.resource::<stage::Site>();
                if named(w, "Ostrow").is_none() {
                    call(w, "game.people", json!({"spawn": "ostrow"}));
                }
                if let Some(o) = named(w, "Ostrow") {
                    let at = site.at(DVec3::new(f.x + 0.3, 0.21, f.z - 1.6));
                    let tr = Transform::from_translation(at)
                        .with_rotation(Quat::from_rotation_y(std::f32::consts::PI));
                    w.entity_mut(o).insert((tr, GlobalTransform::from(tr)));
                }
                do_soon(w, 2, |w| turn_camera(w, 2.6, 3.2, -0.4));
            },
            frames: 100,
            check: None,
        },
        Step {
            name: "237_felt",
            // Round 17, power you can see. At level 45 a swing at nothing in the yard pushes
            // the grass flat round where the blade falls and lifts a little dust; an ordinary
            // swing would touch nothing.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                go(w, false, false);
                crouch(w, false);
                to_hour(w, 15.0);
                set_might(w, 45, engine_rpg::stats::Being::Human);
                arm(w, "longsword");
                at_place(w, DVec3::ZERO, [-3.0, 0.0, 1.0], [-0.95, 0.0, 0.3], 3.8);
                swing_soon(w);
                do_soon(w, 2, |w| turn_camera(w, 2.1, 3.8, -0.34));
            },
            frames: 15,
            check: None,
        },
        Step {
            name: "238_awakened",
            // Awakened, level 72, the same swing by a young tree: the ground cracks, chips and
            // clods fly, a ring of air runs out, the grass stays down, the sapling is struck.
            enter: |w| {
                close_menus(w);
                set_might(w, 72, engine_rpg::stats::Being::Awakened);
                match tree_near(w, 0.15, 0.55) {
                    Some(t) => stand_by(w, t, 1.6, 4.6),
                    None => at_place(w, DVec3::ZERO, [-1.0, 0.0, 4.0], [-0.95, 0.0, 0.3], 4.6),
                }
                swing_soon(w);
                do_soon(w, 2, |w| turn_camera(w, 2.3, 4.6, -0.3));
            },
            frames: 15,
            check: None,
        },
        Step {
            name: "239_ascendant",
            // An Ascendant, level 94, beside a grown tree: the blow craters the ground, cracks
            // run out past the rim, stones fly and the air throws everything back. The grass
            // parts round them where they stand.
            enter: |w| {
                close_menus(w);
                set_might(w, 94, engine_rpg::stats::Being::Ascendant);
                match tree_near(w, 0.6, 2.0) {
                    Some(t) => stand_by(w, t, 2.0, 6.0),
                    None => at_place(w, DVec3::ZERO, [2.0, 0.0, 6.0], [-0.95, 0.0, 0.3], 6.0),
                }
                swing_soon(w);
                do_soon(w, 2, |w| turn_camera(w, 2.4, 6.0, -0.3));
            },
            frames: 15,
            check: None,
        },
        Step {
            name: "240_aftermath",
            // Two seconds on, the camera drawn back: the tree down, dust hanging, the crater
            // and its cracks, chips lying round it.
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| turn_camera(w, 2.9, 8.5, -0.5));
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "241_blade_in_hand",
            // Round 18, weapons in hand and the bow. A sword and a round shield taken out:
            // held in the hands now, where before the hero swung with nothing to show.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                go(w, false, false);
                crouch(w, false);
                to_hour(w, 15.0);
                set_might(w, 12, engine_rpg::stats::Being::Human);
                arm(w, "arming_sword");
                arm(w, "round_shield");
                call(w, "rpg.arms", json!({"out": true}));
                at_place(w, DVec3::ZERO, [-3.0, 0.0, 1.0], [-0.95, 0.0, 0.3], 2.6);
                do_soon(w, 2, |w| turn_camera(w, 2.3, 2.6, -0.1));
            },
            frames: 14,
            check: None,
        },
        Step {
            name: "242_bow_drawn",
            // A hunting bow, thirteen paces from the straw butt in the yard: the attack held
            // draws it, the string back to the cheek and the arrow on it.
            enter: |w| {
                close_menus(w);
                bow_ready(w);
                let (_, feet, dir) = butt_spot(w, 13.0);
                at_place(w, DVec3::ZERO, feet, dir, 2.8);
                aim_at_butt(w);
                nock(w, engine_rpg::archery::ArrowKind::Plain);
                do_soon(w, 3, |w| press(w, "attack", true));
                do_soon(w, 2, |w| turn_camera(w, 1.9, 2.8, -0.08));
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "243_aimed",
            // The guard held to aim: the view drawn in over the shoulder, the ring closed on
            // the butt, the arrow named under it.
            enter: |w| {
                close_menus(w);
                press(w, "block", true);
                do_soon(w, 1, |w| turn_camera(w, 0.0, 2.6, -0.04));
            },
            frames: 20,
            check: None,
        },
        Step {
            name: "244_loosed",
            // Let go: the arrow away toward the butt, a faint streak behind it.
            enter: |w| {
                close_menus(w);
                press(w, "attack", false);
                press(w, "block", false);
                crate::archery::reset_view(w);
                do_soon(w, 1, |w| turn_camera(w, 1.45, 4.4, -0.06));
            },
            frames: 3,
            check: None,
        },
        Step {
            name: "245_stuck",
            // Three more after it, and the hero gone up to the butt: the arrows standing in the
            // straw, to be taken back.
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| shoot_butt(w, 0.0, 0.0));
                do_soon(w, 5, |w| shoot_butt(w, 0.16, 0.05));
                do_soon(w, 8, |w| shoot_butt(w, -0.1, -0.14));
                do_soon(w, 20, |w| {
                    let f = crate::archery::BUTT_FACING.as_dvec3();
                    let side = DVec3::new(-f.z, 0.0, f.x);
                    let feet = crate::archery::BUTT_AT + f * 2.0 + side * 0.9;
                    let dir = (crate::archery::BUTT_AT - feet)
                        .with_y(0.0)
                        .normalize_or(DVec3::X)
                        .as_vec3();
                    at_place(w, DVec3::ZERO, feet.to_array(), dir.to_array(), 2.2);
                });
                do_soon(w, 21, |w| turn_camera(w, -0.9, 2.2, -0.12));
            },
            frames: 28,
            check: None,
        },
        Step {
            name: "246_water_arrow",
            // Night in the farmhouse, the lantern over the table burning; from the far corner a
            // water arrow bursts on it and puts it out, the splash still falling.
            enter: |w| {
                close_menus(w);
                to_hour(w, 21.0);
                if let Some(l) = farm_lantern(w) {
                    crate::lamps::relight(w, l, None);
                    let flame = crate::lamps::flame_at(w, l);
                    w.resource_mut::<crate::archery::AimAt>().0 = flame;
                }
                at_place(
                    w,
                    DVec3::ZERO,
                    [-10.8, 0.21, -7.2],
                    [0.857, 0.0, -0.514],
                    2.2,
                );
                nock(w, engine_rpg::archery::ArrowKind::Water);
                do_soon(w, 2, |w| press(w, "attack", true));
                do_soon(w, 20, |w| press(w, "attack", false));
                do_soon(w, 3, |w| turn_camera(w, 0.35, 2.2, 0.06));
            },
            frames: 27,
            check: None,
        },
        Step {
            name: "247_fire_arrow",
            // At dusk a fire arrow into the butt: it burns where it struck, and the straw
            // catches.
            enter: |w| {
                close_menus(w);
                to_hour(w, 19.6);
                let (_, feet, dir) = butt_spot(w, 8.0);
                at_place(w, DVec3::ZERO, feet, dir, 3.0);
                aim_at_butt(w);
                nock(w, engine_rpg::archery::ArrowKind::Fire);
                do_soon(w, 2, |w| press(w, "attack", true));
                do_soon(w, 19, |w| press(w, "attack", false));
                do_soon(w, 3, |w| turn_camera(w, 0.55, 3.2, -0.06));
            },
            frames: 75,
            check: None,
        },
        Step {
            name: "248_whistle",
            // By day a whistling arrow into the grass past Ostrow: it shrieks where it lands,
            // and he leaves his work to go and see.
            enter: |w| {
                close_menus(w);
                to_hour(w, 15.0);
                let (_, feet, dir) = butt_spot(w, 13.0);
                at_place(w, DVec3::ZERO, feet, dir, 4.0);
                beside_you(w, "ostrow", "Ostrow", 6.0, 3.0);
                nock(w, engine_rpg::archery::ArrowKind::Whistling);
                do_soon(w, 3, |w| {
                    let (Some(o), Some(h)) = (named(w, "Ostrow"), hero(w)) else {
                        return;
                    };
                    let (Some(op), Some(hp)) = (
                        w.get::<Transform>(o).map(|t| t.translation),
                        w.get::<Transform>(h).map(|t| t.translation),
                    ) else {
                        return;
                    };
                    let away = (op - hp).with_y(0.0).normalize_or(DVec3::X);
                    let at = op + away * 5.0;
                    let y = w
                        .get_resource::<engine::world::Ground>()
                        .and_then(|g| g.0.height(at + DVec3::Y * 2.0))
                        .unwrap_or(op.y);
                    call(
                        w,
                        "rpg.shoot",
                        json!({"kind": "whistling_arrow", "at": [at.x, y, at.z]}),
                    );
                });
                do_soon(w, 4, |w| turn_camera(w, 0.8, 5.0, -0.22));
            },
            frames: 80,
            check: None,
        },
        Step {
            name: "249_torch_dark",
            // Round 19, the torch and the carbine. Night in the yard: a sword in the right
            // hand and a pitch torch held up in the left, the fire module's own flame on it
            // streaming in the air, its light on the hero and the ground about.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                go(w, false, false);
                crouch(w, false);
                to_hour(w, 22.0);
                set_might(w, 12, engine_rpg::stats::Being::Human);
                w.resource_mut::<crate::archery::KeepView>().0 = false;
                torch_ready(w);
                at_place(w, DVec3::ZERO, [-3.0, 0.0, 1.0], [-0.95, 0.0, 0.3], 2.6);
                do_soon(w, 2, |w| turn_camera(w, 2.6, 2.5, -0.04));
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "250_torch_swing",
            // A straw butt beside the hero, struck: the sword's blow and the torch's fire with
            // it, and the straw caught and burning.
            enter: |w| {
                close_menus(w);
                let Some(h) = hero(w) else { return };
                let (Some(t), site) = (
                    w.get::<Transform>(h).map(|t| t.translation),
                    *w.resource::<stage::Site>(),
                ) else {
                    return;
                };
                let fwd = flow::facing(w, h).as_dvec3();
                let feet = (t - DVec3::Y * 0.95) + fwd * 1.6;
                let y = w
                    .get_resource::<engine::world::Ground>()
                    .and_then(|g| g.0.height(feet + DVec3::Y * 2.0))
                    .unwrap_or(site.origin.y);
                crate::archery::butt(w, DVec3::new(feet.x, y, feet.z), (-fwd).as_vec3());
                swing_soon(w);
                do_soon(w, 2, |w| turn_camera(w, 1.35, 3.6, -0.12));
            },
            frames: 70,
            check: None,
        },
        Step {
            name: "251_wolves_keep_away",
            // Three wolves come at the hero out of the dark: the torch held up, they turn and
            // run from the flame before they close.
            enter: |w| {
                close_menus(w);
                to_hour(w, 22.5);
                at_place(w, DVec3::ZERO, [-2.6, 0.0, 0.9], [0.95, 0.0, -0.3], 3.0);
                do_soon(w, 1, |w| {
                    foe_beside(w, 3.2, -1.6, "wolf");
                    foe_beside(w, 3.8, 1.7, "wolf");
                    foe_beside(w, 2.6, 0.3, "wolf");
                });
                do_soon(w, 2, |w| turn_camera(w, 0.45, 7.0, -0.42));
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "252_carbine_ready",
            // By day a powder carbine, walnut and browned iron, carried at the low ready
            // eighteen paces from the butt.
            enter: |w| {
                close_menus(w);
                to_hour(w, 15.0);
                clear_wolves(w);
                gun_ready(w);
                let (_, feet, dir) = butt_spot(w, 18.0);
                at_place(w, DVec3::ZERO, feet, dir, 2.8);
                aim_at_butt(w);
                do_soon(w, 2, |w| turn_camera(w, 2.1, 2.6, -0.06));
            },
            frames: 18,
            check: None,
        },
        Step {
            name: "253_carbine_aimed",
            // The guard held: shouldered, the view in over the shoulder, the ring as wide as
            // the aim wanders, the rounds counted under it.
            enter: |w| {
                close_menus(w);
                press(w, "block", true);
                do_soon(w, 1, |w| turn_camera(w, 0.0, 2.6, -0.04));
            },
            frames: 20,
            check: None,
        },
        Step {
            name: "254_carbine_fired",
            // Fired, seen from the side: the flash and its light, sparks of burning powder,
            // the white smoke bursting from the muzzle, the gun kicked up.
            enter: |w| {
                close_menus(w);
                w.resource_mut::<crate::archery::KeepView>().0 = true;
                crate::archery::reset_view(w);
                turn_camera(w, 1.35, 3.4, -0.05);
                do_soon(w, 1, |w| {
                    let (mid, ..) = butt_spot(w, 0.0);
                    call(w, "rpg.fire", json!({"at": [mid.x, mid.y, mid.z]}));
                });
            },
            frames: 3,
            check: None,
        },
        Step {
            name: "255_carbine_loading",
            // Loading again: a paper round from the pouch into the breech, the smoke of the
            // shot still hanging in the air.
            enter: |w| {
                close_menus(w);
                press(w, "block", false);
                do_soon(w, 1, |w| turn_camera(w, 2.3, 2.3, -0.1));
            },
            frames: 18,
            check: None,
        },
        Step {
            name: "256_lantern_shot",
            // Night in the farmhouse: a shot at the lantern over the table, its glass
            // shattered and its flame gone, the room lit only by the flash.
            enter: |w| {
                close_menus(w);
                to_hour(w, 21.0);
                w.resource_mut::<crate::guns::Gun>().loaded = true;
                let flame = farm_lantern(w).and_then(|l| {
                    crate::lamps::relight(w, l, None);
                    crate::lamps::flame_at(w, l)
                });
                w.resource_mut::<crate::archery::AimAt>().0 = flame;
                at_place(
                    w,
                    DVec3::ZERO,
                    [-10.8, 0.21, -7.2],
                    [0.857, 0.0, -0.514],
                    2.2,
                );
                press(w, "block", true);
                do_soon(w, 3, |w| turn_camera(w, 0.35, 2.2, 0.06));
                do_soon(w, 14, |w| {
                    let at = w.resource::<crate::archery::AimAt>().0;
                    let at = at.map_or(json!({}), |p| json!({"at": [p.x, p.y, p.z]}));
                    call(w, "rpg.fire", at);
                });
            },
            frames: 16,
            check: None,
        },
        Step {
            name: "257_highwayman_gun",
            // Round 20, gunfights and the last blow. A highwayman with a powder carbine twelve
            // paces off by day: this world's walnut gun in his hands, shouldered, and the shot
            // cracking past the hero, the flash and the white smoke at his muzzle.
            enter: |w| {
                close_menus(w);
                to_hour(w, 15.0);
                w.resource_mut::<crate::archery::KeepView>().0 = false;
                clear_highwaymen(w);
                arm(w, "arming_sword");
                call(w, "rpg.arms", json!({"out": true}));
                at_place(w, DVec3::ZERO, [-3.0, 0.0, 1.0], [-0.95, 0.0, 0.3], 3.2);
                do_soon(w, 1, |w| {
                    highwayman(w, 12.0, 2.5);
                });
                do_soon(w, 3, |w| turn_camera(w, 0.55, 4.2, -0.06));
                do_soon(w, 26, |w| {
                    let (Some(h), Some(g)) = (hero(w), highwaymen(w).first().copied()) else {
                        return;
                    };
                    let Some(t) = w.get::<Transform>(h).map(|t| t.translation) else {
                        return;
                    };
                    // A near miss over the hero's shoulder.
                    let at = t + DVec3::Y * 0.7 + DVec3::new(0.6, 0.0, 0.0);
                    call(
                        w,
                        "rpg.gunner_fire",
                        json!({"id": g.to_bits(), "at": [at.x, at.y, at.z]}),
                    );
                });
            },
            frames: 28,
            check: None,
        },
        Step {
            name: "258_gun_smoke",
            // A breath later: the smoke of the shot hanging white between them while he loads.
            enter: |w| {
                close_menus(w);
                do_soon(w, 1, |w| turn_camera(w, 0.9, 5.0, -0.12));
            },
            frames: 24,
            check: None,
        },
        Step {
            name: "259_last_blow",
            // The last wolf of a fight, struck down: the world drops into slow motion and the
            // view swings out to the side of the blow.
            enter: |w| {
                close_menus(w);
                clear_highwaymen(w);
                clear_wolves(w);
                w.insert_resource(crate::killcam::KillCam::default());
                at_place(w, DVec3::ZERO, [-3.0, 0.0, 1.0], [-0.95, 0.0, 0.3], 3.0);
                do_soon(w, 1, |w| {
                    foe_beside(w, 1.4, 0.1, "wolf");
                });
                do_soon(w, 4, |w| {
                    if let Some(&wolf) = wolves(w).first()
                        && let Some(mut v) = w.get_mut::<engine_npc::NpcVitals>(wolf)
                    {
                        v.health = 1.0;
                    }
                    swing_soon(w);
                });
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "260_choke_broken",
            // Night in the Smugglers' Cut's store: a choke from behind that fails. The
            // smuggler tucks his chin, hauls the arm down and drives an elbow back into the
            // hero's belly (1.15 s in), the hero doubled over it.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                w.insert_resource(crate::killcam::KillCam::off());
                to_hour(w, 22.0);
                at_cave(
                    w,
                    1,
                    "store",
                    [0.6, 0.0, 0.4],
                    [-0.6, 0.0, -0.8],
                    2.4,
                    -0.15,
                );
                do_soon(w, 10, |w| {
                    if let Some(foe) = behind_foe(w, "smugglers_cut", "Smuggler 1", 0.85) {
                        crate::takedown::tour_miss(w, foe, engine_rpg::takedowns::How::Choke);
                    }
                });
                do_soon(w, 12, |w| turn_camera(w, 1.4, 2.4, -0.18));
            },
            frames: 36,
            check: None,
        },
        Step {
            name: "261_knife_twisted",
            // The other smuggler, a dirk drawn: the hand over his mouth and the blade coming
            // round, but he catches the wrist in both hands and twists until the dirk drops to
            // the floor (1.05 s in).
            enter: |w| {
                close_menus(w);
                call(w, "rpg.give", json!({"item": "dirk"}));
                call(w, "rpg.equip", json!({"item": "dirk"}));
                do_soon(w, 50, |w| {
                    if let Some(foe) = behind_foe(w, "smugglers_cut", "Smuggler 2", 0.85) {
                        crate::takedown::tour_miss(w, foe, engine_rpg::takedowns::How::Lethal);
                    }
                });
                do_soon(w, 52, |w| turn_camera(w, -1.25, 2.4, -0.18));
            },
            frames: 75,
            check: None,
        },
        Step {
            name: "262_smothered",
            // Eleven at night in the farmhouse, Ostrow asleep in his bed: at the bedside, a
            // hand clamped over his mouth and the other on his chest; he wakes and claws at
            // the arm (2 s in), and goes limp at 2.9 s, out cold in his bed.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                clear_wolves(w);
                clear_highwaymen(w);
                to_hour(w, 23.0);
                // Out in the yard while he goes to bed, then in at his bedside.
                at_place(
                    w,
                    crate::farmer::WALL_SPOT,
                    [0.0, 0.0, 3.0],
                    [-1.0, 0.0, -0.4],
                    2.0,
                );
                do_soon(w, 240, |w| {
                    at_place(w, DVec3::ZERO, [-9.3, 0.0, -9.6], [-1.0, 0.0, -0.4], 2.0);
                });
                do_soon(w, 260, |w| {
                    if let Some(o) = named(w, "Ostrow") {
                        if !crate::takedown::asleep_in_bed(w, o) {
                            tracing::warn!("tour: Ostrow is not in his bed");
                        }
                        crate::takedown::tour(w, o, engine_rpg::takedowns::How::Choke);
                    }
                });
                do_soon(w, 262, |w| turn_camera(w, 0.9, 2.3, -0.4));
            },
            frames: 300,
            check: None,
        },
        Step {
            name: "263_stabbed_asleep",
            // Out cold in his bed, then a dirk: the hand over his mouth and the blade driven
            // down into his chest (0.75 s in).
            enter: |w| {
                close_menus(w);
                call(w, "rpg.give", json!({"item": "dirk"}));
                call(w, "rpg.equip", json!({"item": "dirk"}));
                do_soon(w, 50, |w| {
                    if let Some(o) = named(w, "Ostrow") {
                        crate::takedown::tour(w, o, engine_rpg::takedowns::How::Lethal);
                    }
                });
                do_soon(w, 52, |w| turn_camera(w, 0.9, 2.3, -0.4));
            },
            frames: 70,
            check: None,
        },
        Step {
            name: "264_drop_from_above",
            // A takedown from above: a highwayman with his back turned by the farm by day, the
            // hero three and a half metres over him and leaping, a dirk in hand, the arc taking
            // it down to his back (here halfway).
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                clear_wolves(w);
                clear_highwaymen(w);
                w.insert_resource(crate::killcam::KillCam::off());
                to_hour(w, 16.0);
                call(w, "rpg.give", json!({"item": "dirk"}));
                call(w, "rpg.equip", json!({"item": "dirk"}));
                at_place(w, DVec3::ZERO, [-3.0, 0.0, 1.0], [-0.95, 0.0, 0.3], 3.2);
                do_soon(w, 2, |w| {
                    back_turned(w, 2.4);
                });
                do_soon(w, 4, |w| {
                    let Some(h) = hero(w) else { return };
                    if let Some(mut t) = w.get_mut::<Transform>(h) {
                        t.translation.y += 3.5;
                    }
                    match highwaymen(w).first().copied() {
                        Some(v) => crate::above::tour(w, v, engine_rpg::takedowns::How::Lethal),
                        None => tracing::warn!("tour: nobody to drop on"),
                    }
                });
                do_soon(w, 5, |w| turn_camera(w, 1.35, 5.2, -0.02));
            },
            frames: 10,
            check: None,
        },
        Step {
            name: "265_dropped_on",
            // Onto his back as the leap lands, the dirk driven down into his shoulder by the
            // neck, and he buckles under the weight.
            enter: |w| {
                close_menus(w);
                do_soon(w, 1, |w| turn_camera(w, 1.1, 3.6, -0.12));
            },
            frames: 20,
            check: None,
        },
        Step {
            name: "266_spotted",
            // Raising the alarm: his mate comes round the corner and finds him dead; he starts
            // back, flings his arm out at the body and shouts.
            enter: |w| {
                close_menus(w);
                do_soon(w, 30, |w| {
                    mate_finds(w, 7.0);
                });
                do_soon(w, 31, |w| turn_camera(w, 2.3, 6.0, -0.08));
            },
            frames: 54,
            check: None,
        },
        Step {
            name: "267_horn",
            // Then the horn off his belt and a long blast, heard all down the valley.
            enter: |w| {
                close_menus(w);
                do_soon(w, 1, |w| turn_camera(w, 2.3, 6.0, -0.08));
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "268_bell_rung",
            // The farm's alarm bell: one of the valley's watch at the bell frame in the yard,
            // hauling on the rope, the bell swinging out and ringing (the first of three
            // strokes, heard all down the valley; the hero by the well).
            enter: |w| {
                close_menus(w);
                at_place_pitched(
                    w,
                    DVec3::ZERO,
                    [2.4, 0.0, -1.2],
                    [-0.42, 0.0, -0.9],
                    3.4,
                    0.06,
                );
                do_soon(w, 2, |w| {
                    watchman_rings(w);
                });
                do_soon(w, 3, |w| turn_camera(w, 0.22, 3.6, 0.08));
            },
            frames: 36,
            check: None,
        },
        Step {
            name: "269_wake",
            // Waking a sleeper: eleven at night in the farmhouse, standing at Ostrow's bedside,
            // E ("Wake Ostrow"): bent over him, shaking his shoulder, and he starts awake (1.1 s
            // in). Rendered from here on its own (Ostrow dies at 263).
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                clear_wolves(w);
                clear_highwaymen(w);
                to_hour(w, 23.0);
                // Out in the yard while he goes to bed (one standing at his bedside keeps him
                // from it), then in at his bedside.
                at_place(
                    w,
                    crate::farmer::WALL_SPOT,
                    [0.0, 0.0, 3.0],
                    [-1.0, 0.0, -0.4],
                    2.0,
                );
                do_soon(w, 240, |w| {
                    at_place(w, DVec3::ZERO, [-9.3, 0.0, -9.6], [-1.0, 0.0, -0.4], 2.0);
                });
                do_soon(w, 260, |w| {
                    if let Some(o) = named(w, "Ostrow") {
                        if !crate::takedown::asleep_in_bed(w, o) {
                            tracing::warn!("tour: Ostrow is not in his bed");
                        }
                        if let Some(h) = hero(w) {
                            crate::bell::wake(w, h, o);
                        }
                    }
                });
                do_soon(w, 262, |w| turn_camera(w, 0.9, 2.3, -0.4));
            },
            frames: 282,
            check: None,
        },
        Step {
            name: "270_woken",
            // Out of his bed and standing by it in his nightshirt, staring at whoever woke him:
            // "Who's there?"
            enter: |w| {
                close_menus(w);
                do_soon(w, 1, |w| turn_camera(w, 0.5, 3.0, -0.2));
            },
            frames: 70,
            check: None,
        },
        Step {
            name: "271_house_woken",
            // A villager waking the house: twenty to midnight, Ostrow asleep again, and the
            // valley's day watchman at his bedside shaking him awake ("Up! Get up!"), the pair
            // of clips the house is woken with before the alarm.
            enter: |w| {
                close_menus(w);
                to_hour(w, 23.7);
                // Out of the house again while he goes back to bed.
                at_place(
                    w,
                    crate::farmer::WALL_SPOT,
                    [0.0, 0.0, 3.0],
                    [-1.0, 0.0, -0.4],
                    2.4,
                );
                do_soon(w, 240, |w| {
                    at_place(w, DVec3::ZERO, [-8.1, 0.0, -9.2], [-1.0, 0.0, -0.4], 2.4);
                });
                do_soon(w, 250, |w| {
                    let (Some(o), Some(h)) = (named(w, "Ostrow"), hero(w)) else {
                        return;
                    };
                    if !crate::takedown::asleep_in_bed(w, o) {
                        tracing::warn!("tour: Ostrow is not asleep in his bed");
                    }
                    let Some(ot) = w.get::<Transform>(o).copied() else {
                        return;
                    };
                    let (spot, face) = crate::takedown::bedside(w, h, &ot);
                    let look = spot + face.as_dvec3();
                    if let Some(b) = watchman(w, "Brannoc Hale", spot, look) {
                        w.insert_resource(TourWatch {
                            brannoc: Some(b),
                            ..tour_watch(w)
                        });
                        crate::searches::rouse(w, b, vec![o], None);
                    }
                });
                do_soon(w, 252, |w| turn_camera(w, 0.9, 2.7, -0.35));
            },
            frames: 276,
            check: None,
        },
        Step {
            name: "272_choked",
            // One in the night, the farm's bell frame: the night watchman at his post looking
            // out over the yard, and the hero up behind him, choking him out.
            enter: |w| {
                close_menus(w);
                if let Some(b) = tour_watch(w).brannoc {
                    w.despawn(b);
                }
                w.insert_resource(TourWatch::default());
                to_hour(w, 1.0);
                do_soon(w, 3, |w| {
                    let Some((post, face, _)) = bell_post(w) else {
                        return;
                    };
                    let look = post + face.as_dvec3() * 10.0 + DVec3::Y * 1.5;
                    let a = watchman(w, "Aldo Wren", post, look);
                    w.insert_resource(TourWatch {
                        aldo: a,
                        ..tour_watch(w)
                    });
                    hero_at(w, post - face.as_dvec3() * 2.2, face, 3.0, -0.1);
                    crouch_soon(w);
                });
                do_soon(w, 40, |w| {
                    if let Some(a) = tour_watch(w).aldo {
                        crate::takedown::tour(w, a, engine_rpg::takedowns::How::Choke);
                    }
                });
                do_soon(w, 42, |w| turn_camera(w, 2.1, 3.0, -0.1));
            },
            frames: 84,
            check: None,
        },
        Step {
            name: "273_where",
            // Dawn: the night watchman hidden in the watch's chest by the bell frame, and the
            // day watch come to take over at the post. Nobody there: "Aldo? Where's Aldo?
            // Never late, that one." He goes looking.
            enter: |w| {
                close_menus(w);
                crouch(w, false);
                do_soon(w, 1, |w| {
                    // Cut to later: the choke over and done.
                    crate::takedown::finish_now(w);
                    let (Some(a), Some((_, _, chest))) = (tour_watch(w).aldo, bell_post(w)) else {
                        return;
                    };
                    // Out cold the night through (a choke's hours are rolled).
                    let spec = engine_rpg::potions::EffectSpec {
                        effect: "out_cold".into(),
                        hours: 10.0,
                        ..Default::default()
                    };
                    engine_rpg::potions::affect(w, a, spec, None, 0.0);
                    if !crate::bodies::hidden(w, a) {
                        crate::bodies::hide(w, a, chest);
                    }
                });
                do_soon(w, 3, |w| to_hour(w, 5.96));
                do_soon(w, 8, |w| {
                    let (Some(a), Some((post, face, _))) = (tour_watch(w).aldo, bell_post(w))
                    else {
                        return;
                    };
                    let mut shift = crate::watch::Shift::new(a, a, post, face, 0.0);
                    let (_, in_at) = shift.spots();
                    let b = watchman(w, "Brannoc Hale", in_at, post + DVec3::Y * 1.5);
                    let Some(b) = b else { return };
                    w.insert_resource(TourWatch {
                        brannoc: Some(b),
                        ..tour_watch(w)
                    });
                    let hour = w
                        .get_resource::<engine::world::GameClock>()
                        .map_or(6.0, |c| c.hour());
                    shift.incoming = b;
                    shift.hour = hour - 0.02;
                    shift.wait_s = 1.5;
                    crate::watch::add_shift(w, shift);
                    // Standing off to the side, so the post and the one who comes to it show.
                    let east = -face.cross(Vec3::Y).normalize_or(Vec3::X).as_dvec3();
                    let me = post + face.as_dvec3() * 7.0 + east * 2.6;
                    hero_at(w, me, (post - me).as_vec3(), 4.2, -0.06);
                });
                do_soon(w, 9, |w| turn_camera(w, 0.4, 4.2, -0.06));
            },
            frames: 80,
            check: None,
        },
        Step {
            name: "274_opened",
            // He looks where a body could be: at the watch's chest, knelt at its rim, the lid
            // heaved up with both hands.
            enter: |w| {
                close_menus(w);
                do_soon(w, 1, |w| {
                    let Some(b) = tour_watch(w).brannoc else {
                        return;
                    };
                    let stand = w
                        .get::<crate::searches::Searching>(b)
                        .and_then(|s| s.places.get(s.at).map(|p| p.stand));
                    match stand {
                        Some(p) => {
                            if let Some(mut t) = w.get_mut::<Transform>(b) {
                                t.translation = DVec3::new(p.x, t.translation.y, p.z);
                            }
                        }
                        None => tracing::warn!("tour: the day watch is not searching"),
                    }
                    if let Some((_, face, chest)) = bell_post(w)
                        && let Some(c) = w.get::<Transform>(chest).map(|t| t.translation)
                    {
                        let east = -face.cross(Vec3::Y).normalize_or(Vec3::X);
                        let at = c + (face * 2.6 + east * 1.4).as_dvec3();
                        let dir = (c - at).as_vec3().with_y(0.0).normalize_or(-face);
                        hero_at(w, DVec3::new(at.x, c.y - 0.275, at.z), dir, 2.6, -0.15);
                    }
                });
                do_soon(w, 2, |w| turn_camera(w, 0.35, 2.6, -0.15));
            },
            frames: 62,
            check: None,
        },
        Step {
            name: "275_hauled_out",
            // There he is: hauled out onto the ground beside the chest, out cold, and the day
            // watch crying out and going down on his knees by him to shake him awake.
            enter: |w| {
                close_menus(w);
                // From higher and wider, over the hero's shoulder: he lies in the grass.
                do_soon(w, 1, |w| turn_camera(w, 0.9, 3.8, -0.38));
            },
            frames: 64,
            check: None,
        },
        Step {
            name: "276_told",
            // Brought round, back at the post with the day watch, he tells him: "Someone took
            // me from behind in the night. Keep your eyes open." The day watch is watchful all
            // his watch.
            enter: |w| {
                close_menus(w);
                let tw = tour_watch(w);
                for e in [tw.aldo, tw.brannoc].into_iter().flatten() {
                    w.despawn(e);
                }
                w.insert_resource(TourWatch::default());
                do_soon(w, 2, |w| {
                    let Some((post, face, _)) = bell_post(w) else {
                        return;
                    };
                    let probe = crate::watch::Shift::new(
                        Entity::PLACEHOLDER,
                        Entity::PLACEHOLDER,
                        post,
                        face,
                        0.0,
                    );
                    let (out_at, in_at) = probe.spots();
                    let a = watchman(w, "Aldo Wren", out_at, in_at + DVec3::Y * 1.5);
                    let b = watchman(w, "Brannoc Hale", in_at, out_at + DVec3::Y * 1.5);
                    let (Some(a), Some(b)) = (a, b) else { return };
                    w.insert_resource(TourWatch {
                        aldo: Some(a),
                        brannoc: Some(b),
                    });
                    crate::watch::watchful(w, a, "taken");
                    let hour = w
                        .get_resource::<engine::world::GameClock>()
                        .map_or(6.5, |c| c.hour());
                    let mut shift = crate::watch::Shift::new(a, b, post, face, hour - 0.02);
                    shift.wait_s = 1.5;
                    crate::watch::add_shift(w, shift);
                    let mid = (out_at + in_at) * 0.5;
                    hero_at(w, mid + face.as_dvec3() * 4.2, -face, 2.8, 0.0);
                });
                do_soon(w, 3, |w| turn_camera(w, 0.15, 2.8, 0.0));
            },
            frames: 48,
            check: None,
        },
        Step {
            name: "277_between_looks",
            // Half seven, the day watch alone at the post and watchful: every so often he turns
            // right round to look, and the hero crouched behind him has to take him between
            // looks.
            enter: |w| {
                close_menus(w);
                if let Some(a) = tour_watch(w).aldo {
                    w.despawn(a);
                }
                to_hour(w, 7.5);
                do_soon(w, 4, |w| {
                    let (Some(b), Some((post, face, _))) = (tour_watch(w).brannoc, bell_post(w))
                    else {
                        return;
                    };
                    if let Some(mut t) = w.get_mut::<Transform>(b) {
                        t.translation = DVec3::new(post.x, t.translation.y, post.z);
                        if let Some(q) = crate::alarm::facing_turn(face) {
                            t.rotation = q;
                        }
                    }
                    if let Some(mut br) = w.get_mut::<engine_npc::NpcBrain>(b) {
                        br.order = Some(engine_npc::NpcOrder::Hold { at: post });
                    }
                    if !crate::watch::is_watchful(w, b) {
                        tracing::warn!("tour: the day watch is not watchful");
                        crate::watch::watchful(w, b, "told");
                    }
                    let side = face.cross(Vec3::Y).as_dvec3();
                    hero_at(
                        w,
                        post - face.as_dvec3() * 3.2 + side * 1.1,
                        face,
                        3.0,
                        -0.08,
                    );
                    crouch_soon(w);
                });
                do_soon(w, 10, |w| {
                    if let Some(b) = tour_watch(w).brannoc {
                        crate::watch::look_now(w, b);
                    }
                });
                // Behind the hero, past him to the watchman turning round.
                do_soon(w, 11, |w| turn_camera(w, -0.3, 3.0, -0.08));
            },
            frames: 56,
            check: None,
        },
        Step {
            name: "278_doubled",
            // Round 26, guards remember. Three nights' work in the West End inside a fortnight
            // (the smith's, the potter's and the carpenter's houses): the district is hot, and
            // at ten at night a second watchman hired for the nights walks the lane with a
            // lantern, past the post at its mouth to every door something was done behind.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                call(w, "rpg.arms", json!({"out": false}));
                to_hour(w, 21.9);
                do_soon(w, 3, |w| {
                    let site = *w.resource::<stage::Site>();
                    let t = engine_rpg::reputation::game_hours(w);
                    for (i, id) in ["holm", "tull", "wainer"].into_iter().enumerate() {
                        let Some(h) = crate::village::HOUSES.iter().find(|h| h.id == id) else {
                            continue;
                        };
                        let inside = site.at(h.point(0.0, 0.3, 0.0));
                        crate::patrols::note_in(
                            w,
                            "westend",
                            "stole",
                            inside,
                            t - 30.0 * (i as f64 + 1.0),
                        );
                    }
                });
                // The hero in the lane's shadow by the potter's, looking east down it.
                let site = *w.resource::<stage::Site>();
                let feet = crate::village::lane(-2.0, -4.6);
                let ahead = (site.at(crate::village::lane(12.0, -2.0)) - site.at(feet))
                    .as_vec3()
                    .with_y(0.0)
                    .normalize_or(Vec3::X);
                at_place_pitched(
                    w,
                    DVec3::ZERO,
                    feet.to_array(),
                    ahead.to_array(),
                    3.0,
                    -0.08,
                );
                crouch_soon(w);
                do_soon(w, 12, |w| {
                    // He comes up the lane toward the hero: put on his way, eight metres off.
                    let Some(b) = beat(w) else {
                        tracing::warn!("tour: no night beat in the West End");
                        return;
                    };
                    let site = *w.resource::<stage::Site>();
                    let at = site.at(crate::village::lane(6.5, -1.2));
                    if let Some(mut t) = w.get_mut::<Transform>(b) {
                        t.translation = DVec3::new(at.x, t.translation.y.max(at.y), at.z);
                    }
                });
                do_soon(w, 13, |w| turn_camera(w, 0.35, 3.0, -0.08));
            },
            frames: 64,
            check: None,
        },
        Step {
            name: "279_stop",
            // At the smith's door he stops for a quarter hour and looks all round (Koper's
            // ten to fifteen minutes a stop), the lantern held up.
            enter: |w| {
                close_menus(w);
                do_soon(w, 1, |w| {
                    let Some(b) = beat(w) else { return };
                    let stop = w.get_resource::<crate::patrols::Patrols>().and_then(|p| {
                        p.beats
                            .iter()
                            .find(|x| x.man == b)
                            .and_then(|x| x.stops.get(x.at).map(|s| s.0))
                    });
                    if let (Some(stop), Some(mut t)) = (stop, w.get_mut::<Transform>(b)) {
                        t.translation = DVec3::new(stop.x, t.translation.y.max(stop.y), stop.z);
                    }
                    // The hero crouched across the lane from him.
                    if let Some(p) = w.get::<Transform>(b).map(|t| t.translation) {
                        let site = *w.resource::<stage::Site>();
                        let across = site.at(crate::village::lane(0.0, 0.0))
                            - site.at(crate::village::lane(0.0, -1.0));
                        let across = across.with_y(0.0).normalize_or(DVec3::Z);
                        let feet = p + across * 6.5;
                        hero_at(w, feet, (p - feet).as_vec3(), 3.0, -0.1);
                    }
                });
                do_soon(w, 3, |w| turn_camera(w, 0.4, 3.0, -0.1));
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "280_roof_watch",
            // Three nights the hero was seen up on the Saddlers' roof: now a roof watch stands
            // back from it with his lantern at eleven, looking up at the ridge.
            enter: |w| {
                close_menus(w);
                to_hour(w, 22.9);
                do_soon(w, 3, |w| {
                    let site = *w.resource::<stage::Site>();
                    let Some(h) = crate::village::HOUSES.iter().find(|h| h.id == "saddler") else {
                        return;
                    };
                    let t = engine_rpg::reputation::game_hours(w);
                    let mut heat = w.get_resource_or_insert_with(crate::patrols::Heat::default);
                    for (i, x) in [-2.0, 0.0, 2.0].into_iter().enumerate() {
                        let p = site.at(h.point(x, 4.2, 0.0));
                        heat.add_roof("westend", p, t - 24.0 * (i as f64 + 1.0));
                    }
                });
                do_soon(w, 12, |w| {
                    let Some(r) = roof_man(w) else {
                        tracing::warn!("tour: no roof watch in the West End");
                        return;
                    };
                    let Some((p, f)) = w
                        .get::<Transform>(r)
                        .map(|t| (t.translation, t.rotation * Vec3::NEG_Z))
                    else {
                        return;
                    };
                    // Behind him and to one side, the roof he watches beyond.
                    let side = f.cross(Vec3::Y).normalize_or(Vec3::X);
                    let feet = p - (f * 4.5 + side * 1.6).as_dvec3();
                    hero_at(w, feet, f, 2.6, 0.12);
                });
                do_soon(w, 14, |w| turn_camera(w, 0.25, 2.6, 0.12));
            },
            frames: 56,
            check: None,
        },
        Step {
            name: "281_looked_twice",
            // The night watch at her post knows the hero's face: she stops, turns to look and
            // says so ("I know that face."), and is watchful all night.
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| {
                    let site = *w.resource::<stage::Site>();
                    let post = site.at(crate::village::lane(28.5, -3.0));
                    let edda = crate::people::body(w, "edda").or_else(|| {
                        let def = w
                            .get_resource::<crate::people::People>()?
                            .0
                            .get("edda")?
                            .clone();
                        crate::people::spawn(w, &def, Some(post)).ok()
                    });
                    let Some(e) = edda else {
                        tracing::warn!("tour: no Edda");
                        return;
                    };
                    if let Some(mut t) = w.get_mut::<Transform>(e) {
                        t.translation = post;
                    }
                    let road = (site.at(crate::village::lane(31.0, -3.0)) - post)
                        .with_y(0.0)
                        .normalize_or(DVec3::X);
                    // The hero passing her on the road side, five metres off.
                    let side = road.cross(DVec3::Y).normalize_or(DVec3::Z);
                    let feet = post + road * 3.0 - side * 4.0;
                    hero_at(w, feet, (post - feet).as_vec3(), 2.8, -0.05);
                    w.insert_resource(TourEdda(Some(e)));
                });
                do_soon(w, 8, |w| {
                    let (Some(e), Some(h)) =
                        (w.get_resource::<TourEdda>().and_then(|t| t.0), hero(w))
                    else {
                        return;
                    };
                    crate::patrols::look_twice(w, e, h, true);
                });
                do_soon(w, 9, |w| turn_camera(w, 0.5, 2.8, -0.05));
            },
            frames: 50,
            check: None,
        },
        Step {
            name: "282_not_paid",
            // A blade out and a name for killing: the hired man looks at the hero, and
            // backs off up the lane ("Not for what they pay me.").
            enter: |w| {
                close_menus(w);
                arm(w, "arming_sword");
                call(w, "rpg.arms", json!({"out": true}));
                do_soon(w, 2, |w| {
                    let (Some(b), Some(h)) = (beat(w), hero(w)) else {
                        return;
                    };
                    let Some(hp) = w
                        .get::<Transform>(h)
                        .map(|t| t.translation - DVec3::Y * 0.95)
                    else {
                        return;
                    };
                    let f = w
                        .get::<Transform>(h)
                        .map_or(Vec3::NEG_Z, |t| (t.rotation * Vec3::NEG_Z).with_y(0.0));
                    let at = hp + (f.normalize_or(Vec3::NEG_Z) * 4.0).as_dvec3();
                    if let Some(mut t) = w.get_mut::<Transform>(b) {
                        t.translation = DVec3::new(at.x, t.translation.y.max(at.y), at.z);
                        if let Some(q) = crate::alarm::facing_turn(-f) {
                            t.rotation = q;
                        }
                    }
                });
                do_soon(w, 10, |w| {
                    if let (Some(b), Some(h)) = (beat(w), hero(w)) {
                        crate::patrols::back_off(w, b, h);
                    }
                });
                do_soon(w, 11, |w| turn_camera(w, 0.3, 2.8, -0.06));
            },
            frames: 64,
            check: None,
        },
        Step {
            name: "283_grabbed",
            // Round 27, bodies dragged. One in the night at the farm's bell frame: the night
            // watchman knocked out from behind falls on his face, and the hero squats at his
            // head and works both hands in under his armpits.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                clear_highwaymen(w);
                for e in [tour_watch(w).aldo, tour_watch(w).brannoc]
                    .into_iter()
                    .flatten()
                {
                    w.despawn(e);
                }
                if let Some(e) = w.get_resource::<TourEdda>().and_then(|t| t.0) {
                    w.despawn(e);
                }
                w.insert_resource(TourWatch::default());
                call(w, "rpg.arms", json!({"out": false}));
                to_hour(w, 1.0);
                do_soon(w, 3, |w| {
                    let Some((post, face, _)) = bell_post(w) else {
                        return;
                    };
                    let look = post + face.as_dvec3() * 10.0 + DVec3::Y * 1.5;
                    let a = watchman(w, "Aldo Wren", post, look);
                    w.insert_resource(TourWatch {
                        aldo: a,
                        ..tour_watch(w)
                    });
                    hero_at(w, post - face.as_dvec3() * 2.2, face, 3.0, -0.1);
                    crouch_soon(w);
                });
                do_soon(w, 30, |w| {
                    if let Some(a) = tour_watch(w).aldo {
                        crate::takedown::tour(w, a, engine_rpg::takedowns::How::Knockout);
                    }
                });
                do_soon(w, 72, |w| {
                    crate::takedown::finish_now(w);
                    if let Some(a) = tour_watch(w).aldo {
                        let spec = engine_rpg::potions::EffectSpec {
                            effect: "out_cold".into(),
                            hours: 10.0,
                            ..Default::default()
                        };
                        engine_rpg::potions::affect(w, a, spec, None, 0.0);
                    }
                });
                do_soon(w, 76, |w| {
                    let Some(a) = tour_watch(w).aldo else { return };
                    if !crate::drag::face_down(w, a) {
                        tracing::warn!("tour: Aldo is not lying on his face");
                    }
                    crate::drag::grab(w, a);
                    if crate::drag::dragging(w).is_none() {
                        tracing::warn!("tour: no drag");
                    }
                });
                do_soon(w, 77, |w| turn_camera(w, 1.25, 2.9, -0.22));
            },
            frames: 100,
            check: None,
        },
        Step {
            name: "284_dragged",
            // Backing off bent low, the body sliding after him on its face, its head hanging
            // and its boots trailing: off the open yard, toward the dark under the frame.
            enter: |w| {
                close_menus(w);
                // The camera first: the stick is pushed as it sees things.
                do_soon(w, 12, |w| turn_camera(w, 1.5, 3.4, -0.14));
                do_soon(w, 14, |w| {
                    if !w
                        .get_resource::<crate::drag::Dragging>()
                        .is_some_and(|d| d.phase == crate::drag::DragPhase::Holding)
                    {
                        tracing::warn!("tour: not holding the drag");
                    }
                    let (Some(h), Some((_, _, chest))) = (hero(w), bell_post(w)) else {
                        return;
                    };
                    let (Some(me), Some(c)) = (
                        w.get::<Transform>(h).map(|t| t.translation),
                        w.get::<Transform>(chest).map(|t| t.translation),
                    ) else {
                        return;
                    };
                    stick_toward(w, (c - me).as_vec3());
                });
            },
            frames: 70,
            check: None,
        },
        Step {
            name: "285_by_the_chest",
            // At the watch's chest: "Hide Aldo Wren in the chest", the body still in hand.
            enter: |w| {
                close_menus(w);
                stick_off(w);
                do_soon(w, 2, |w| {
                    let (Some(h), Some((_, _, chest))) = (hero(w), bell_post(w)) else {
                        return;
                    };
                    let (Some(me), Some(c)) = (
                        w.get::<Transform>(h)
                            .map(|t| t.translation - DVec3::Y * 0.95),
                        w.get::<Transform>(chest).map(|t| t.translation),
                    ) else {
                        return;
                    };
                    // Cut to the last steps: stood a stride from the chest.
                    let off = (me - c).with_y(0.0).normalize_or(DVec3::X);
                    let feet = DVec3::new(c.x, me.y, c.z) + off * 1.3;
                    let face = crate::flow::facing(w, h);
                    crate::flow::place_hero(w, h, feet, face);
                });
                do_soon(w, 12, |w| turn_camera(w, 0.9, 3.0, -0.18));
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "286_smear",
            // Four in the afternoon, a highwayman killed from above lies on his face; dragged
            // off the road by the armpits, he leaves a smear of blood behind him every stride.
            enter: |w| {
                close_menus(w);
                if crate::drag::dragging(w).is_some() {
                    crate::drag::let_go(w, None);
                }
                w.insert_resource(crate::killcam::KillCam::off());
                to_hour(w, 16.0);
                call(w, "rpg.give", json!({"item": "dirk"}));
                call(w, "rpg.equip", json!({"item": "dirk"}));
                do_soon(w, 40, |w| {
                    at_place(w, DVec3::ZERO, [-3.0, 0.0, 1.0], [-0.95, 0.0, 0.3], 3.2);
                });
                do_soon(w, 42, |w| {
                    back_turned(w, 2.4);
                });
                do_soon(w, 44, |w| {
                    let Some(h) = hero(w) else { return };
                    if let Some(mut t) = w.get_mut::<Transform>(h) {
                        t.translation.y += 3.5;
                    }
                    match highwaymen(w).first().copied() {
                        Some(v) => crate::above::tour(w, v, engine_rpg::takedowns::How::Lethal),
                        None => tracing::warn!("tour: nobody to drop on"),
                    }
                });
                do_soon(w, 110, |w| {
                    crate::takedown::finish_now(w);
                });
                do_soon(w, 114, |w| {
                    let Some(v) = highwaymen(w).first().copied() else {
                        return;
                    };
                    if w.get::<crate::drag::Bled>(v).is_none() {
                        tracing::warn!("tour: the highwayman did not bleed");
                    }
                    crate::drag::grab(w, v);
                    if crate::drag::dragging(w).is_none() {
                        tracing::warn!("tour: no drag of the dead");
                    }
                });
                do_soon(w, 152, |w| turn_camera(w, 2.2, 4.6, -0.5));
                do_soon(w, 154, |w| {
                    let Some(h) = hero(w) else { return };
                    let back = -crate::flow::facing(w, h);
                    stick_toward(w, back);
                });
            },
            frames: 212,
            check: None,
        },
        Step {
            name: "287_helped_up",
            // One in the night again: Aldo, knocked out and left lying, is found by the day
            // watch come early, shaken awake, sits down dazed with a hand to his head, and
            // Brannoc squats at his side and gets him up with his arm over his shoulders.
            enter: |w| {
                close_menus(w);
                stick_off(w);
                if crate::drag::dragging(w).is_some() {
                    crate::drag::let_go(w, None);
                }
                clear_highwaymen(w);
                to_hour(w, 1.5);
                do_soon(w, 40, |w| {
                    let (Some(a), Some((post, face, _))) = (tour_watch(w).aldo, bell_post(w))
                    else {
                        return;
                    };
                    if crate::bodies::hidden(w, a) {
                        tracing::warn!("tour: Aldo is hidden");
                    }
                    let Some(ap) = w.get::<Transform>(a).map(|t| t.translation) else {
                        return;
                    };
                    // Brannoc a few steps off, looking straight at him.
                    let side = face.cross(Vec3::Y).as_dvec3();
                    let at = ap + side * 2.6 + face.as_dvec3() * 0.6;
                    let b = watchman(w, "Brannoc Hale", at, ap + DVec3::Y * 0.2);
                    w.insert_resource(TourWatch {
                        brannoc: b,
                        ..tour_watch(w)
                    });
                    hero_at(
                        w,
                        post - face.as_dvec3() * 9.0 - side * 4.0,
                        face,
                        3.0,
                        -0.08,
                    );
                    crouch_soon(w);
                });
                do_soon(w, 41, |w| turn_camera(w, 0.45, 3.0, -0.12));
                do_soon(w, 290, |w| {
                    let ok = tour_watch(w)
                        .brannoc
                        .and_then(|b| w.get::<crate::helped::Helping>(b))
                        .map(|h| h.phase);
                    tracing::info!("tour: help at 290: {ok:?}");
                });
            },
            frames: 310,
            check: None,
        },
        Step {
            name: "288_walked_on",
            // On his feet, the arm over Brannoc's shoulders, leaning into him with his head
            // down: walked on slowly, Brannoc's arm round his waist.
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| turn_camera(w, 2.6, 3.4, -0.1));
            },
            frames: 70,
            check: None,
        },
        Step {
            name: "289_coat_off",
            // Round 28, coats off the fallen and the dead carried away. Half past four on the
            // West End green: one of the watch knocked out from behind, and the hero kneeling
            // at his side, working the watch's coat off him.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                clear_highwaymen(w);
                for e in [tour_watch(w).aldo, tour_watch(w).brannoc]
                    .into_iter()
                    .flatten()
                {
                    if w.get_entity(e).is_ok() {
                        w.despawn(e);
                    }
                }
                w.insert_resource(TourWatch::default());
                call(w, "rpg.arms", json!({"out": false}));
                to_hour(w, 16.5);
                do_soon(w, 3, |w| {
                    let post = lane_at(w, -7.0, 8.5);
                    let away = lane_at(w, -7.0, 18.5) - post;
                    let face = away.as_vec3().with_y(0.0).normalize_or(Vec3::Z);
                    let a = watchman(w, "Aldo Wren", post, post + away + DVec3::Y * 1.5);
                    w.insert_resource(TourWatch {
                        aldo: a,
                        ..tour_watch(w)
                    });
                    hero_at(w, post - face.as_dvec3() * 2.2, face, 3.0, -0.1);
                    crouch_soon(w);
                });
                // In the watch's gambeson and green tabard, once he has a look to wear it on.
                do_soon(w, 12, |w| {
                    if let Some(a) = tour_watch(w).aldo {
                        dress(w, a, "watch_coat");
                    }
                });
                do_soon(w, 30, |w| {
                    if let Some(a) = tour_watch(w).aldo {
                        crate::takedown::tour(w, a, engine_rpg::takedowns::How::Knockout);
                    }
                });
                do_soon(w, 72, |w| {
                    crate::takedown::finish_now(w);
                    crouch(w, false);
                    if let Some(a) = tour_watch(w).aldo {
                        let spec = engine_rpg::potions::EffectSpec {
                            effect: "out_cold".into(),
                            hours: 10.0,
                            ..Default::default()
                        };
                        engine_rpg::potions::affect(w, a, spec, None, 0.0);
                    }
                });
                do_soon(w, 76, |w| {
                    let Some(a) = tour_watch(w).aldo else { return };
                    if crate::strip::coat_of(w, a).is_none() {
                        tracing::warn!("tour: Aldo wears no coat to take");
                    }
                    if !crate::strip::begin(w, a) {
                        tracing::warn!("tour: no coat taken");
                    }
                });
                do_soon(w, 78, |w| turn_camera(w, 1.35, 2.7, -0.28));
            },
            frames: 128,
            check: None,
        },
        Step {
            name: "290_in_his_shirt",
            // The coat comes away in the hero's fist and Aldo lies on in his shirt; then the hero
            // has it on: the watch's gambeson and green tabard, "In disguise".
            enter: |w| {
                close_menus(w);
                // The cloak clip (round 42) takes 8.6 s: the coat in hand at 7.3.
                do_soon(w, 126, |w| {
                    if crate::strip::stripping(w).is_some() {
                        tracing::warn!("tour: still taking the coat");
                    }
                    call(w, "rpg.equip", json!({"item": "watch_coat"}));
                });
                do_soon(w, 128, |w| turn_camera(w, 2.5, 3.4, -0.2));
            },
            frames: 156,
            check: None,
        },
        Step {
            name: "291_found_in_his_shirt",
            // Brannoc of the watch comes by and finds Aldo lying in his shirt: "Someone's had his
            // watch coat off him!" Word goes round, and the hero's borrowed coat counts for half.
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| {
                    let Some(a) = tour_watch(w).aldo else { return };
                    let Some(at) = w.get::<Transform>(a).map(|t| t.translation) else {
                        return;
                    };
                    // The hero a way off in the coat, watching.
                    let me = lane_at(w, -1.5, 5.5);
                    let to = (at - me).as_vec3().with_y(0.0).normalize_or(Vec3::Z);
                    hero_at(w, me, to, 3.4, -0.12);
                    let side = (me - at).with_y(0.0).normalize_or(DVec3::X).cross(DVec3::Y);
                    let from = at + side * 7.0;
                    let b = watchman(w, "Brannoc Hale", from, at + DVec3::Y * 0.3);
                    w.insert_resource(TourWatch {
                        brannoc: b,
                        ..tour_watch(w)
                    });
                });
                do_soon(w, 76, |w| {
                    let Some(a) = tour_watch(w).aldo else { return };
                    if !w.get::<crate::strip::Stripped>(a).is_some_and(|s| s.known) {
                        tracing::warn!("tour: Aldo was not found in his shirt");
                    }
                });
            },
            frames: 82,
            check: None,
        },
        Step {
            name: "292_stretcher_lifted",
            // A man of the lane lies dead on the green. Two of the watch take up the shrine's
            // stretcher from where it lies beside it, an end each, and lift it together.
            enter: |w| {
                close_menus(w);
                for e in [tour_watch(w).aldo, tour_watch(w).brannoc]
                    .into_iter()
                    .flatten()
                {
                    if w.get_entity(e).is_ok() {
                        w.despawn(e);
                    }
                }
                w.insert_resource(TourWatch::default());
                call(w, "rpg.unequip", json!({"item": "watch_coat"}));
                do_soon(w, 3, |w| {
                    let at = lane_at(w, -6.0, 11.0);
                    let ahead = lane_at(w, 4.0, 11.0) - at;
                    let face = ahead.as_vec3().with_y(0.0).normalize_or(Vec3::X);
                    let v = watchman(w, "Hob Tanner", at, at + ahead + DVec3::Y * 1.5);
                    w.insert_resource(TourStretch {
                        body: v,
                        ..Default::default()
                    });
                    hero_at(w, at - face.as_dvec3() * 2.2, face, 3.0, -0.1);
                    crouch_soon(w);
                });
                do_soon(w, 24, |w| {
                    if let Some(v) = w.get_resource::<TourStretch>().and_then(|t| t.body) {
                        crate::takedown::tour(w, v, engine_rpg::takedowns::How::Knockout);
                    }
                });
                do_soon(w, 66, |w| {
                    crate::takedown::finish_now(w);
                    crouch(w, false);
                    let Some(v) = w.get_resource::<TourStretch>().and_then(|t| t.body) else {
                        return;
                    };
                    // Dead where he fell, and already found (this is the watch come for him).
                    if let Some(mut vi) = w.get_mut::<engine_rpg::Vitals>(v) {
                        vi.health = 0.0;
                    }
                    let h = hero(w).unwrap_or(v);
                    w.entity_mut(v).insert(crate::bodies::Found { by: h });
                    let blood: Vec<Entity> = w
                        .query_filtered::<Entity, With<crate::bodies::Blood>>()
                        .iter(w)
                        .collect();
                    for b in blood {
                        w.entity_mut(b).insert(crate::bodies::Found { by: h });
                    }
                    // The hero stood back by the well, watching.
                    let me = lane_at(w, 0.5, 6.0);
                    let look = lane_at(w, -1.0, 12.0) - me;
                    hero_at(w, me, look.as_vec3(), 4.6, -0.2);
                    let Some(rack) = crate::bearers::rack_at(w) else {
                        tracing::warn!("tour: no stretcher by the shrine");
                        return;
                    };
                    let toward = (lane_at(w, 2.0, 13.0) - rack).with_y(0.0);
                    let f = watchman(
                        w,
                        "Tobin Reed",
                        rack - toward.normalize_or(DVec3::X) * 2.5,
                        rack,
                    );
                    let b = watchman(
                        w,
                        "Garth Wenn",
                        rack - toward.normalize_or(DVec3::X) * 3.4 + DVec3::new(0.6, 0.0, 0.0),
                        rack,
                    );
                    let (Some(f), Some(b)) = (f, b) else { return };
                    for e in [f, b] {
                        dress(w, e, "watch_coat");
                    }
                    w.insert_resource(TourStretch {
                        body: Some(v),
                        front: Some(f),
                        back: Some(b),
                    });
                });
                do_soon(w, 72, |w| {
                    let Some(t) = w.get_resource::<TourStretch>().copied() else {
                        return;
                    };
                    let (Some(v), Some(f), Some(b)) = (t.body, t.front, t.back) else {
                        return;
                    };
                    for e in [f, b] {
                        dress(w, e, "watch_coat");
                    }
                    if !crate::bearers::send(w, v, f, b) {
                        tracing::warn!("tour: the bearers were not sent");
                    }
                });
                do_soon(w, 74, |w| turn_camera(w, 0.5, 4.6, -0.2));
            },
            frames: 176,
            check: None,
        },
        Step {
            name: "293_stretcher_brought",
            // Across the green at a slow walk, the empty stretcher between them, the one behind
            // in the steps of the one ahead.
            enter: |w| {
                close_menus(w);
                do_soon(w, 110, log_bearing);
            },
            frames: 120,
            check: None,
        },
        Step {
            name: "294_laid_on",
            // The stretcher down on the dead man's left, round to his right, and both lift him
            // together, hands under his back and knees, up to the waist and over onto it (the
            // animation's loading clips, round 36).
            enter: |w| {
                close_menus(w);
                do_soon(w, 202, log_bearing);
            },
            frames: 208,
            check: None,
        },
        Step {
            name: "295_carried_off",
            // Up together with him, and back across the green toward the shrine.
            enter: |w| {
                close_menus(w);
                do_soon(w, 252, log_bearing);
            },
            frames: 258,
            check: None,
        },
        Step {
            name: "296_laid_out",
            // Set down before the altar, between it and the benches, the candles burning over him:
            // he will be buried at ten in the morning.
            enter: |w| {
                close_menus(w);
                do_soon(w, 150, |w| {
                    log_bearing(w);
                    let Some(v) = w.get_resource::<TourStretch>().and_then(|t| t.body) else {
                        return;
                    };
                    if w.get::<crate::bearers::LaidOut>(v).is_none() {
                        tracing::warn!("tour: Hob Tanner is not laid out yet");
                    }
                });
                do_soon(w, 152, |w| turn_camera(w, -0.6, 4.0, -0.3));
            },
            frames: 190,
            check: None,
        },
        Step {
            name: "297_smiths_dog",
            // Round 29, the smith's dog. One in the afternoon in the West End: Cinder lies by
            // Garr Holm's door, the hero in the lane looking over at it.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                clear_highwaymen(w);
                call(w, "rpg.arms", json!({"out": false}));
                w.insert_resource(engine::world::WindOverride::default());
                to_hour(w, 13.0);
                do_soon(w, 3, |w| {
                    dog_home(w);
                    let Some((rest, out)) = dog_rest(w) else {
                        tracing::warn!("tour: no dog at the smith's");
                        return;
                    };
                    let side = out.cross(Vec3::Y).as_dvec3();
                    let me = rest + out.as_dvec3() * 4.2 - side * 2.6;
                    hero_at(w, me, (rest - me).as_vec3(), 3.6, -0.14);
                });
                do_soon(w, 6, |w| turn_camera(w, 0.6, 3.6, -0.16));
                do_soon(w, 88, |w| log_dog(w, "297"));
            },
            frames: 90,
            check: None,
        },
        Step {
            name: "298_dog_stirs",
            // Eleven at night, a stiff breeze. The hero walks down the lane past the smith's;
            // the wind carries their scent to the dog, and its head comes up.
            enter: |w| {
                close_menus(w);
                to_hour(w, 23.0);
                w.insert_resource(engine::world::WindOverride {
                    speed_m_s: Some(4.5),
                });
                w.insert_resource(crate::dogs::DogFriends::default());
                do_soon(w, 3, |w| {
                    dog_home(w);
                    let Some((rest, out)) = dog_rest(w) else {
                        return;
                    };
                    // Along the lane on the windward side of the dog, 4.5 m out from it.
                    let side = out.cross(Vec3::Y).as_dvec3();
                    let wind = dog_wind(w);
                    let toward = if wind.dot(side) > 0.0 { side } else { -side };
                    let start = rest + out.as_dvec3() * 4.5 - toward * 7.0;
                    hero_at(w, start, toward.as_vec3(), 3.4, -0.1);
                });
                // The camera first: the stick pushes the way it looks.
                do_soon(w, 4, |w| turn_camera(w, -2.2, 4.2, -0.18));
                do_soon(w, 5, |w| {
                    let Some(h) = hero(w) else { return };
                    let dir = flow::facing(w, h);
                    stick_at(w, dir, 0.42);
                });
                do_soon(w, 32, |w| {
                    stick_off(w);
                    log_dog(w, "298");
                });
            },
            frames: 34,
            check: None,
        },
        Step {
            name: "299_dog_bays",
            // It is up and out at them, standing off and barking.
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| {
                    let (Some(h), Some(d)) = (hero(w), village_dog(w)) else {
                        return;
                    };
                    let me = w.get::<Transform>(h).map(|t| t.translation);
                    let dp = w.get::<Transform>(d).map(|t| t.translation);
                    if let (Some(me), Some(dp)) = (me, dp) {
                        flow::face(w, h, (dp - me).as_vec3());
                    }
                });
                do_soon(w, 6, |w| turn_camera(w, 2.4, 4.6, -0.16));
                do_soon(w, 78, |w| log_dog(w, "299"));
            },
            frames: 80,
            check: None,
        },
        Step {
            name: "300_smith_roused",
            // The barking brings Garr Holm to his door with a light: "Who's there?"
            enter: |w| {
                close_menus(w);
                do_soon(w, 4, |w| turn_camera(w, 2.9, 5.6, -0.2));
                do_soon(w, 150, |w| {
                    log_dog(w, "300");
                    let roused = w
                        .get_resource::<engine_npc::watch::Night>()
                        .map_or(0, |n| n.roused.len());
                    if roused == 0 {
                        tracing::warn!("tour: nobody roused by the dog");
                    } else {
                        tracing::info!("tour: {roused} roused by the dog");
                    }
                });
            },
            frames: 152,
            check: None,
        },
        Step {
            name: "301_creeping_downwind",
            // A quarter to midnight: creeping past it with the wind in the hero's face, their
            // scent blown away behind them; it sleeps on.
            enter: |w| {
                close_menus(w);
                to_hour(w, 23.75);
                do_soon(w, 3, |w| {
                    dog_home(w);
                    let Some((rest, out)) = dog_rest(w) else {
                        return;
                    };
                    let side = out.cross(Vec3::Y).as_dvec3();
                    let wind = dog_wind(w);
                    // The way across the lane that keeps them most downwind of it.
                    let spot = (-8..=8)
                        .map(|i| {
                            let a = f64::from(i) * 10f64.to_radians();
                            rest + (out.as_dvec3() * a.cos() + side * a.sin()) * 6.0
                        })
                        .min_by(|a, b| {
                            let c = |p: &DVec3| wind.dot((rest - *p).normalize_or_zero());
                            c(a).total_cmp(&c(b))
                        })
                        .unwrap_or(rest + out.as_dvec3() * 6.0);
                    // Creeping the way that keeps them downwind of it.
                    let c = |p: DVec3| wind.dot((rest - p).normalize_or_zero());
                    let toward = if c(spot + side) < c(spot - side) {
                        side
                    } else {
                        -side
                    };
                    hero_at(w, spot - toward * 1.2, toward.as_vec3(), 3.2, -0.12);
                    crouch_soon(w);
                });
                do_soon(w, 8, |w| turn_camera(w, -2.4, 3.8, -0.22));
                do_soon(w, 10, |w| {
                    let Some(h) = hero(w) else { return };
                    let dir = flow::facing(w, h);
                    stick_at(w, dir, 1.0);
                });
                do_soon(w, 50, stick_off);
                do_soon(w, 108, |w| {
                    log_dog(w, "301");
                    if village_dog(w)
                        .and_then(|d| w.get::<crate::dogs::Nose>(d).copied())
                        .is_some_and(|n| n.sniff != crate::dogs::Sniff::Asleep)
                    {
                        tracing::warn!("tour: the dog smelled the hero downwind of it");
                    }
                });
            },
            frames: 110,
            check: None,
        },
        Step {
            name: "302_dog_fed",
            // The next morning: the hero tosses it a strip of jerky underhand, and it catches
            // it and eats.
            enter: |w| {
                close_menus(w);
                crouch(w, false);
                w.insert_resource(engine::world::WindOverride::default());
                to_hour(w, 10.0);
                do_soon(w, 3, |w| {
                    dog_home(w);
                    let Some((rest, out)) = dog_rest(w) else {
                        return;
                    };
                    let me = rest + out.as_dvec3() * 1.9;
                    hero_at(w, me, -out, 3.0, -0.12);
                    call(w, "rpg.give", json!({"item": "jerky", "count": 2}));
                });
                do_soon(w, 8, |w| turn_camera(w, 1.45, 3.2, -0.14));
                do_soon(w, 24, |w| {
                    let (Some(h), Some(d)) = (hero(w), village_dog(w)) else {
                        return;
                    };
                    if !crate::dogs::feed(w, h, d) {
                        tracing::warn!("tour: the dog was not fed");
                    }
                });
                do_soon(w, 108, |w| log_dog(w, "302"));
            },
            frames: 110,
            check: None,
        },
        Step {
            name: "303_dog_knows_you",
            // Fed on two days, it knows the hero: at night it comes up wagging to be patted
            // instead of barking.
            enter: |w| {
                close_menus(w);
                to_hour(w, 22.5);
                w.insert_resource(engine::world::WindOverride {
                    speed_m_s: Some(4.5),
                });
                do_soon(w, 3, |w| {
                    // Fed yesterday as well as this morning.
                    let now = engine_rpg::reputation::game_hours(w);
                    {
                        let mut f = w.get_resource_or_insert_with(crate::dogs::DogFriends::default);
                        f.feed(crate::dogs::DOG_NAME, now - 24.0);
                        f.feed(crate::dogs::DOG_NAME, now - 15.0);
                    }
                    dog_home(w);
                    let Some((rest, out)) = dog_rest(w) else {
                        return;
                    };
                    let side = out.cross(Vec3::Y).as_dvec3();
                    let me = rest + out.as_dvec3() * 4.0 + side * 1.5;
                    hero_at(w, me, (rest - me).as_vec3(), 3.6, -0.12);
                });
                do_soon(w, 10, |w| turn_camera(w, 1.2, 3.8, -0.16));
                do_soon(w, 116, |w| log_dog(w, "303"));
            },
            frames: 118,
            check: None,
        },
        Step {
            name: "304_dog_noses_it",
            // Half past twelve: a dead man of the watch hidden in the West End's watch chest by
            // its post. Cinder, ambling up the lane on its rounds, nose down, catches it, runs
            // to the chest and stands barking at it.
            enter: |w| {
                close_menus(w);
                crouch(w, false);
                w.insert_resource(engine::world::WindOverride::default());
                to_hour(w, 12.5);
                do_soon(w, 3, |w| {
                    let Some(c) = named(w, "westend watch chest")
                        .and_then(|c| w.get::<Transform>(c).map(|t| t.translation))
                    else {
                        tracing::warn!("tour: no watch chest at the West End post");
                        return;
                    };
                    let (along, across) = lane_axes();
                    let v = watchman(w, "Wil Ashby", c + across * 1.2, c + DVec3::Y);
                    w.insert_resource(TourHidden(v));
                    let me = c - along * 6.5 + across * 5.0;
                    hero_at(w, me, (c - me).as_vec3(), 3.6, -0.14);
                });
                do_soon(w, 5, |w| {
                    let (Some(v), Some(c)) = (
                        w.get_resource::<TourHidden>().and_then(|t| t.0),
                        named(w, "westend watch chest"),
                    ) else {
                        return;
                    };
                    if let Some(mut x) = w.get_mut::<engine_rpg::Vitals>(v) {
                        x.health = 0.0;
                    }
                    crate::bodies::hide(w, v, c);
                    // The dog up the lane, ambling toward the post.
                    let Some(d) = village_dog(w) else { return };
                    let Some(cp) = w.get::<Transform>(c).map(|t| t.translation) else {
                        return;
                    };
                    let (along, across) = lane_axes();
                    let from = cp - along * 11.0 + across * 2.6;
                    if let Some(mut t) = w.get_mut::<Transform>(d) {
                        t.translation = from;
                        t.look_to(along.as_vec3(), Vec3::Y);
                    }
                    let now = w.get::<engine_npc::NpcClock>(d).map_or(0.0, |c| c.now);
                    if let Some(mut t) = w.get_mut::<engine_npc::town_dog::TownDog>(d) {
                        t.job = engine_npc::town_dog::DogJob::Sniff {
                            to: cp - along * 2.0 + across * 1.2,
                        };
                        t.since = now;
                        t.until = now + 60.0;
                    }
                    w.entity_mut(d).insert(crate::dogs::Nose::default());
                });
                do_soon(w, 8, |w| turn_camera(w, 0.5, 4.4, -0.16));
                do_soon(w, 216, |w| {
                    log_dog(w, "304");
                    let onto = village_dog(w).and_then(|d| w.get::<crate::dogs::Onto>(d).copied());
                    match onto {
                        Some(o) => {
                            tracing::info!("tour: dog onto it {:.1} s, looker {:?}", o.t, o.looker)
                        }
                        None => tracing::warn!("tour: the dog did not nose out the chest"),
                    }
                });
            },
            frames: 218,
            check: None,
        },
        Step {
            name: "305_what_is_it_boy",
            // The day watchman comes over from his post: "What is it, boy? What've you got?",
            // and kneels to the chest.
            enter: |w| {
                close_menus(w);
                do_soon(w, 4, |w| turn_camera(w, 1.1, 3.6, -0.2));
                do_soon(w, 138, |w| log_dog(w, "305"));
            },
            frames: 140,
            check: None,
        },
        Step {
            name: "306_found_in_the_chest",
            // The lid up, and Wil Ashby hauled out dead onto the grass; the watchman starts back
            // from him and raises the alarm.
            enter: |w| {
                close_menus(w);
                do_soon(w, 4, |w| turn_camera(w, 1.6, 4.2, -0.2));
                do_soon(w, 158, |w| {
                    let Some(v) = w.get_resource::<TourHidden>().and_then(|t| t.0) else {
                        return;
                    };
                    if crate::bodies::hidden(w, v) {
                        tracing::warn!("tour: Wil Ashby is still in the chest");
                    }
                });
            },
            frames: 160,
            check: None,
        },
        Step {
            name: "307_rolled_over",
            // Round 30, turning the fallen. Half past one at the farm's bell: the night watch
            // choked from behind lies on his side, where nobody can get him under the arms; the
            // hero kneels at his back, a hand on his shoulder and one on his hip, and shoves
            // him over onto his face.
            enter: |w| {
                close_menus(w);
                stick_off(w);
                crate::beyond::quiet(w);
                clear_highwaymen(w);
                for e in [tour_watch(w).aldo, tour_watch(w).brannoc]
                    .into_iter()
                    .flatten()
                {
                    w.despawn(e);
                }
                w.insert_resource(TourWatch::default());
                call(w, "rpg.arms", json!({"out": false}));
                to_hour(w, 1.5);
                do_soon(w, 3, |w| {
                    let Some((post, face, _)) = bell_post(w) else {
                        return;
                    };
                    let look = post + face.as_dvec3() * 10.0 + DVec3::Y * 1.5;
                    let a = watchman(w, "Aldo Wren", post, look);
                    w.insert_resource(TourWatch {
                        aldo: a,
                        ..tour_watch(w)
                    });
                    hero_at(w, post - face.as_dvec3() * 2.2, face, 3.0, -0.1);
                    crouch_soon(w);
                });
                do_soon(w, 30, |w| {
                    if let Some(a) = tour_watch(w).aldo {
                        crate::takedown::tour(w, a, engine_rpg::takedowns::How::Choke);
                    }
                });
                do_soon(w, 118, |w| {
                    crate::takedown::finish_now(w);
                    if let Some(a) = tour_watch(w).aldo {
                        let spec = engine_rpg::potions::EffectSpec {
                            effect: "out_cold".into(),
                            hours: 10.0,
                            ..Default::default()
                        };
                        engine_rpg::potions::affect(w, a, spec, None, 0.0);
                    }
                });
                do_soon(w, 124, |w| {
                    crouch(w, false);
                    let Some(a) = tour_watch(w).aldo else { return };
                    match crate::turn_over::side_of(w, a) {
                        Some(s) => tracing::info!("tour: Aldo lies on side {s}"),
                        None => tracing::warn!("tour: Aldo is not lying on his side"),
                    }
                    if !crate::turn_over::roll(w, a) {
                        tracing::warn!("tour: no roll");
                    }
                });
                do_soon(w, 125, |w| turn_camera(w, 1.35, 2.8, -0.24));
            },
            frames: 160,
            check: None,
        },
        Step {
            name: "308_on_his_face",
            // Over on his face, as a knockout leaves one: now the hero gets both hands in under
            // his armpits and drags him off backward toward the dark under the frame.
            enter: |w| {
                close_menus(w);
                do_soon(w, 30, |w| {
                    let Some(a) = tour_watch(w).aldo else { return };
                    if !crate::drag::face_down(w, a) {
                        tracing::warn!("tour: Aldo is not on his face after the roll");
                    }
                    crate::drag::grab(w, a);
                    if crate::drag::dragging(w).is_none() {
                        tracing::warn!("tour: no drag after the roll");
                    }
                });
                do_soon(w, 31, |w| turn_camera(w, 1.25, 3.0, -0.2));
                do_soon(w, 60, |w| {
                    let Some(h) = hero(w) else { return };
                    let back = -crate::flow::facing(w, h);
                    stick_toward(w, back);
                });
            },
            frames: 100,
            check: None,
        },
        Step {
            name: "309_lifted_from_his_face",
            // Let go, he lies on his face again; and from there the hero hauls him up over a
            // shoulder, as from any knockout.
            enter: |w| {
                close_menus(w);
                stick_off(w);
                do_soon(w, 2, |w| crate::drag::let_go(w, None));
                do_soon(w, 40, |w| {
                    let Some(a) = tour_watch(w).aldo else { return };
                    if crate::drag::dragging(w).is_some() {
                        tracing::warn!("tour: still dragging");
                    }
                    crate::bodies::lift(w, a);
                    if crate::bodies::carrying(w).is_none() {
                        tracing::warn!("tour: no lift after the drag");
                    }
                });
                do_soon(w, 41, |w| turn_camera(w, 0.9, 3.2, -0.16));
            },
            frames: 100,
            check: None,
        },
        Step {
            name: "310_comes_to_sitting",
            // Put down on his side in the yard, and found: Brannoc shakes him, and Aldo comes
            // round where he lies, pushes himself up and sits, a hand to his head.
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| crate::bodies::put_down(w, None));
                do_soon(w, 46, |w| {
                    let (Some(a), Some((_, face, _))) = (tour_watch(w).aldo, bell_post(w)) else {
                        return;
                    };
                    let Some(ap) = w.get::<Transform>(a).map(|t| t.translation) else {
                        return;
                    };
                    let side = face.cross(Vec3::Y).as_dvec3();
                    let at = ap + side * 0.9 + face.as_dvec3() * 0.4;
                    let b = watchman(w, "Brannoc Hale", at, ap + DVec3::Y * 0.2);
                    w.insert_resource(TourWatch {
                        brannoc: b,
                        ..tour_watch(w)
                    });
                    // The hero a few strides off in the dark, crouched.
                    hero_at(w, ap - face.as_dvec3() * 5.0 - side * 2.4, face, 3.0, -0.1);
                    crouch_soon(w);
                });
                do_soon(w, 48, |w| {
                    let (Some(a), Some(b)) = (tour_watch(w).aldo, tour_watch(w).brannoc) else {
                        return;
                    };
                    engine_rpg::potions::rouse(w, a, "out_cold");
                    crate::helped::begin(w, b, a);
                    if !crate::helped::sits_up(w, a) {
                        tracing::warn!("tour: Aldo won't come to sitting");
                    }
                });
                do_soon(w, 49, |w| turn_camera(w, 0.45, 3.0, -0.14));
            },
            frames: 112,
            check: None,
        },
        Step {
            name: "311_helped_to_his_feet",
            // Sat dazed a moment; then Brannoc squats at his side, gets his arm over his
            // shoulders and brings him up onto his feet.
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| turn_camera(w, 0.8, 3.0, -0.12));
                do_soon(w, 60, |w| {
                    let ph = tour_watch(w)
                        .brannoc
                        .and_then(|b| w.get::<crate::helped::Helping>(b))
                        .map(|h| h.phase);
                    tracing::info!("tour: help at 311/60: {ph:?}");
                });
            },
            frames: 84,
            check: None,
        },
        Step {
            name: "312_rooks_on_the_green",
            // Round 31, birds that give you away. Three in the afternoon on the West End's
            // green: rooks feeding in the grass, and the hero crouched a dozen strides off, out
            // of the distance they'd go up at for one creeping.
            enter: |w| {
                close_menus(w);
                stick_off(w);
                crate::beyond::quiet(w);
                clear_highwaymen(w);
                for e in [tour_watch(w).aldo, tour_watch(w).brannoc]
                    .into_iter()
                    .flatten()
                {
                    w.despawn(e);
                }
                w.insert_resource(TourWatch::default());
                to_hour(w, 15.0);
                do_soon(w, 40, |w| {
                    let Some(rooks) = rook_flock(w) else {
                        tracing::warn!("tour: no rooks on the green");
                        return;
                    };
                    let (along, across) = lane_axes();
                    // West of them along the lane's frame, a little toward the lane.
                    let feet = rooks - along * 12.0 - across * 3.0;
                    let face = (rooks - feet).as_vec3().with_y(0.0).normalize_or(Vec3::X);
                    hero_at(w, feet, face, 3.2, -0.12);
                    crouch(w, true);
                });
                do_soon(w, 42, |w| turn_camera(w, 0.35, 3.2, -0.12));
                do_soon(w, 150, |w| {
                    let up = flying_rooks(w);
                    tracing::info!("tour: rooks in the air before: {up}");
                });
            },
            frames: 160,
            check: None,
        },
        Step {
            name: "313_rooks_up",
            // The hero stands and walks on at them: at a couple of dozen strides from one
            // upright they go up all together in a clatter of wings, cawing.
            enter: |w| {
                close_menus(w);
                crouch(w, false);
                do_soon(w, 2, |w| {
                    let (Some(h), Some(rooks)) = (hero(w), rook_flock(w)) else {
                        return;
                    };
                    let Some(me) = w.get::<Transform>(h).map(|t| t.translation) else {
                        return;
                    };
                    stick_at(w, (rooks - me).as_vec3(), 0.42);
                });
                do_soon(w, 30, |w| {
                    stick_off(w);
                    let up = flying_rooks(w);
                    tracing::info!("tour: rooks in the air: {up}");
                });
            },
            frames: 44,
            check: None,
        },
        Step {
            name: "314_heads_turn",
            // Everyone awake within a hundred metres knows something is moving there: the near
            // come to look ("Who's there?"), the rest stop and stare that way.
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| turn_camera(w, 2.6, 4.4, -0.16));
                do_soon(w, 60, |w| {
                    let (curious, looking) = w
                        .get_resource::<engine_npc::notice::Notices>()
                        .map_or((0, 0), |n| {
                            n.of.iter().fold((0, 0), |(c, l), (_, s)| match s.stage {
                                engine_npc::notice::Stage::Curious => (c + 1, l),
                                engine_npc::notice::Stage::Search => (c, l + 1),
                                _ => (c, l),
                            })
                        });
                    tracing::info!("tour: after the rooks: {curious} staring, {looking} coming");
                });
            },
            frames: 70,
            check: None,
        },
        Step {
            name: "315_who_is_there",
            // One come over from the lane to where the birds went up, looking about.
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| turn_camera(w, 0.2, 4.0, -0.14));
            },
            frames: 150,
            check: None,
        },
        Step {
            name: "316_word_overheard",
            // Three minutes to nine at Halfbell, the hero crouched outside the yard wall by the
            // gate: at nine a guard swings the leaves shut, drops the bar across them and says
            // the night's word to the other, low, heard through the gate ("The night's word").
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                clear_wolves(w);
                clear_highwaymen(w);
                w.insert_resource(crate::gates::NightWords::default());
                crate::gates::set_barred(w, false, true);
                to_hour(w, 20.95);
                at_place_pitched(
                    w,
                    crate::halfbell::HALFBELL,
                    [-15.4, 0.0, -4.4],
                    [0.25, 0.0, 1.0],
                    3.4,
                    -0.2,
                );
                crouch_soon(w);
                do_soon(w, 30, gate_guards);
                do_soon(w, 40, |w| turn_camera(w, 0.7, 3.6, -0.28));
            },
            frames: 170,
            check: None,
        },
        Step {
            name: "317_barred",
            // Inside the yard: the gate shut, the bar across it in its staples, the two guards
            // at their posts either side of it looking out at the road.
            enter: |w| {
                close_menus(w);
                crouch(w, false);
                at_place_pitched(
                    w,
                    crate::halfbell::HALFBELL,
                    [-8.4, 0.0, 1.4],
                    [-1.0, 0.0, -0.22],
                    3.2,
                    -0.1,
                );
                do_soon(w, 2, gate_guards);
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "318_called",
            // Outside the barred gate, E: "Hallo, the gate!" A guard comes to the inside of it:
            // "Gate's barred till dawn. Who's there?"
            enter: |w| {
                close_menus(w);
                knows_tonights_word(w);
                if !w.resource::<crate::gates::GateWatch>().barred {
                    crate::gates::set_barred(w, true, false);
                }
                at_place_pitched(
                    w,
                    crate::halfbell::HALFBELL,
                    [-16.4, 0.0, -0.7],
                    [1.0, 0.0, 0.0],
                    3.4,
                    -0.16,
                );
                do_soon(w, 2, gate_guards);
                do_soon(w, 12, |w| {
                    if !crate::gates::call(w, false) {
                        tracing::warn!("tour: the gate would not be called");
                    }
                });
                do_soon(w, 14, |w| turn_camera(w, 0.45, 3.6, -0.2));
            },
            frames: 120,
            check: None,
        },
        Step {
            name: "319_word_given",
            // The night's word through the gate: "That's the word. In you come, quick." The bar
            // off, the leaves swung back, the guard standing aside.
            enter: |w| {
                close_menus(w);
            },
            frames: 100,
            check: None,
        },
        Step {
            name: "320_barred_again",
            // Walked in past the guard, turned round: the leaves swung shut behind and barred
            // again ("Barred again.").
            enter: |w| {
                close_menus(w);
                if let Some(g) = crate::gates::gate(w) {
                    stick_toward(w, g.inward);
                }
                do_soon(w, 54, stick_off);
                do_soon(w, 56, |w| {
                    let (Some(h), Some(g)) = (hero(w), crate::gates::gate(w)) else {
                        return;
                    };
                    flow::face(w, h, -g.inward);
                    turn_camera(w, 0.25, 3.4, -0.12);
                });
            },
            frames: 95,
            check: None,
        },
        Step {
            name: "321_coat_refused",
            // Out on the road again in a watch coat, a plain one, and no word: "The watch. Open
            // up." The guard: "You're no watchman I know. Wait for dawn". Seen through in the
            // watch's colours: impersonating the watch.
            enter: |w| {
                close_menus(w);
                w.insert_resource(crate::gates::NightWords::default());
                call(w, "rpg.give", json!({"item": "watch_coat", "count": 1}));
                call(w, "rpg.equip", json!({"item": "watch_coat"}));
                at_place_pitched(
                    w,
                    crate::halfbell::HALFBELL,
                    [-16.4, 0.0, -0.7],
                    [1.0, 0.0, 0.0],
                    3.4,
                    -0.16,
                );
                do_soon(w, 2, gate_guards);
                do_soon(w, 30, |w| {
                    if !crate::gates::call(w, false) {
                        tracing::warn!("tour: the gate would not be called");
                    }
                });
                do_soon(w, 32, |w| turn_camera(w, 0.6, 3.6, -0.18));
            },
            frames: 235,
            check: None,
        },
        Step {
            name: "322_slate",
            // Noon the next day in the common house, behind Imke's counter: the slate on the
            // wall with the night's word chalked on it, read ("The night's word").
            enter: |w| {
                close_menus(w);
                call(w, "rpg.unequip", json!({"item": "watch_coat"}));
                to_hour(w, 12.0);
                at_place_pitched(
                    w,
                    crate::halfbell::HALFBELL,
                    [6.9, 0.0, 3.95],
                    [0.2, 0.0, 1.0],
                    1.9,
                    -0.08,
                );
                do_soon(w, 30, |w| {
                    if let (Some(h), Some(s)) = (hero(w), named(w, crate::gates::SLATE)) {
                        w.write_message(engine::world::Interact {
                            actor: h,
                            target: s,
                            from: DVec3::ZERO,
                        });
                    }
                });
                do_soon(w, 32, |w| turn_camera(w, -0.5, 1.9, -0.08));
            },
            frames: 70,
            check: None,
        },
        Step {
            name: "323_bar_lifted",
            // Ten that night, both gate guards lying out cold by their posts: from inside, the
            // bar lifted by hand ("Lift the bar") and laid by the wall, a leaf pulled open on the
            // dark road.
            enter: |w| {
                close_menus(w);
                to_hour(w, 22.0);
                at_place_pitched(
                    w,
                    crate::halfbell::HALFBELL,
                    [-11.0, 0.0, -0.9],
                    [-1.0, 0.0, 0.12],
                    3.2,
                    -0.14,
                );
                do_soon(w, 3, gate_guards);
                do_soon(w, 6, |w| {
                    for who in ["Vessa Thorn", "Hob Garrow"] {
                        if let Some(e) = named(w, who) {
                            let spec = engine_rpg::potions::EffectSpec {
                                effect: "out_cold".into(),
                                hours: 8.0,
                                ..Default::default()
                            };
                            engine_rpg::potions::affect(w, e, spec, None, 0.0);
                        }
                    }
                });
                do_soon(w, 12, |w| {
                    if !w.resource::<crate::gates::GateWatch>().barred {
                        crate::gates::set_barred(w, true, false);
                    }
                });
                do_soon(w, 40, |w| {
                    if !crate::gates::call(w, true) {
                        tracing::warn!("tour: the bar would not lift");
                    }
                });
                do_soon(w, 56, |w| {
                    if let Some(l) = named(w, crate::gates::LEAVES[0])
                        && let Some(mut p) = w.get_mut::<engine::world::interior::Portal>(l)
                    {
                        p.open = 1.0;
                    }
                });
                do_soon(w, 58, |w| turn_camera(w, -0.45, 3.4, -0.16));
            },
            frames: 100,
            check: None,
        },
        Step {
            name: "324_horse_uneasy",
            // Twenty past eight at night in Halfbell's yard, walking up to the stable: Hazel,
            // tied in her stall facing out, doesn't know the stranger, snorts and paws the
            // straw (round 33).
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                clear_wolves(w);
                clear_highwaymen(w);
                crouch(w, false);
                to_hour(w, 20.3);
                at_place_pitched(
                    w,
                    crate::halfbell::HALFBELL,
                    [-7.4, 0.0, 3.3],
                    [-0.2, 0.0, 1.0],
                    3.6,
                    -0.14,
                );
                do_soon(w, 2, gate_guards);
                do_soon(w, 4, |w| {
                    for who in ["Vessa Thorn", "Hob Garrow"] {
                        if let Some(e) = named(w, who) {
                            engine_rpg::potions::end(w, e, "out_cold");
                        }
                    }
                });
                do_soon(w, 6, |w| stick_soft(w, Vec3::new(-0.2, 0.0, 1.0), 0.35));
                do_soon(w, 26, stick_off);
                do_soon(w, 30, |w| {
                    if let (Some(x), Some(h)) = (named(w, "Hazel"), hero(w))
                        && !crate::uneasy::stirred(w, x, 3.0)
                    {
                        tracing::warn!("tour: Hazel took no notice");
                        crate::uneasy::paw(w, x, h);
                    }
                });
                do_soon(w, 28, |w| turn_camera(w, 0.75, 3.8, -0.16));
            },
            frames: 62,
            check: None,
        },
        Step {
            name: "325_horse_rears",
            // On up to her head: she goes up on her hind legs whinnying, and the horses either
            // side take it up ("Hazel is whinnying").
            enter: |w| {
                close_menus(w);
                do_soon(w, 1, |w| stick_soft(w, Vec3::new(-0.2, 0.0, 1.0), 0.35));
                do_soon(w, 28, stick_off);
                do_soon(w, 34, |w| {
                    if let (Some(x), Some(h)) = (named(w, "Hazel"), hero(w))
                        && !crate::uneasy::stirred(w, x, 2.0)
                    {
                        tracing::warn!("tour: Hazel did not go up");
                        crate::uneasy::alarm(w, x, h);
                    }
                });
                do_soon(w, 30, |w| turn_camera(w, 1.1, 5.0, -0.12));
            },
            frames: 66,
            check: None,
        },
        Step {
            name: "326_guards_come",
            // The gate guards heard it: from the stable, looking back across the yard, the two
            // of them leaving their posts to see what upset the horses.
            enter: |w| {
                close_menus(w);
                at_place_pitched(
                    w,
                    crate::halfbell::HALFBELL,
                    [-7.6, 0.0, 6.2],
                    [-0.66, 0.0, -0.75],
                    4.4,
                    -0.1,
                );
                do_soon(w, 2, |w| turn_camera(w, 0.25, 4.4, -0.1));
            },
            frames: 150,
            check: None,
        },
        Step {
            name: "327_feed_prompt",
            // At Tuva's stall with an apple in the pack: she snorts at the stranger, and the
            // prompt offers her the apple ("Give Tuva the apple").
            enter: |w| {
                close_menus(w);
                call(w, "rpg.give", json!({"item": "apple", "count": 1}));
                at_place_pitched(
                    w,
                    crate::halfbell::HALFBELL,
                    [-0.1, 0.0, 6.5],
                    [-0.17, 0.0, 1.0],
                    2.8,
                    -0.12,
                );
                do_soon(w, 2, |w| turn_camera(w, 0.55, 2.9, -0.14));
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "328_fed",
            // E: the apple from the hand, a soft nicker, and she knows the hero now ("Tuva
            // took the apple"); she won't mind them about at night for three days.
            enter: |w| {
                close_menus(w);
                do_soon(w, 4, |w| {
                    let (Some(h), Some(r)) = (hero(w), named(w, "by the horse")) else {
                        tracing::warn!("tour: no horse to feed");
                        return;
                    };
                    w.write_message(engine::world::Interact {
                        actor: h,
                        target: r,
                        from: DVec3::ZERO,
                    });
                });
                do_soon(w, 6, |w| turn_camera(w, 0.7, 2.6, -0.12));
            },
            frames: 50,
            check: None,
        },
        Step {
            name: "329_bracken",
            // Eleven at night at the farm, Ostrow abed: one who isn't his hand (a stranger's
            // origin, for the shot) runs up the yard past his cob, and Bracken goes up
            // whinnying, loud enough to wake the house.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                clear_wolves(w);
                clear_highwaymen(w);
                to_hour(w, 23.0);
                // Out in the yard while he goes to bed, as Bracken's own.
                at_place(
                    w,
                    crate::farmer::WALL_SPOT,
                    [0.0, 0.0, 3.0],
                    [-1.0, 0.0, -0.4],
                    2.4,
                );
                do_soon(w, 236, |w| set_origin(w, "lamplighter"));
                do_soon(w, 240, |w| {
                    at_place(w, DVec3::ZERO, [7.0, 0.0, -0.6], [-0.94, 0.0, -0.33], 3.4);
                });
                do_soon(w, 242, |w| stick_soft(w, Vec3::new(-0.94, 0.0, -0.33), 1.0));
                do_soon(w, 258, stick_off);
                do_soon(w, 264, |w| {
                    if let Some(o) = named(w, "Ostrow")
                        && !crate::takedown::asleep_in_bed(w, o)
                    {
                        tracing::warn!("tour: Ostrow is not asleep in his bed");
                    }
                    if let (Some(x), Some(h)) = (named(w, "Bracken"), hero(w))
                        && !crate::uneasy::stirred(w, x, 3.0)
                    {
                        tracing::warn!("tour: Bracken did not go up");
                        crate::uneasy::alarm(w, x, h);
                    }
                });
                do_soon(w, 258, |w| turn_camera(w, 1.25, 5.6, -0.14));
            },
            frames: 290,
            check: None,
        },
        Step {
            name: "330_ostrow_roused",
            // The cob woke him: from the yard, the farmhouse door, and Ostrow come to it in his
            // nightshirt with a light, peering out ("Who's there?").
            enter: |w| {
                close_menus(w);
                at_place_pitched(
                    w,
                    DVec3::ZERO,
                    [-3.6, 0.0, -2.2],
                    [-0.84, 0.0, -0.55],
                    3.8,
                    -0.08,
                );
                do_soon(w, 2, |w| turn_camera(w, 0.2, 3.8, -0.08));
                do_soon(w, 218, |w| set_origin(w, "valley_hand"));
            },
            frames: 220,
            check: None,
        },
        Step {
            name: "331_horn",
            // Half past four in Halfbell's yard, Hob Garrow lying dead by the stable: Vessa
            // finds him, flings an arm out at him and blows the horn (round 34).
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                clear_wolves(w);
                clear_highwaymen(w);
                to_hour(w, 16.5);
                at_place_pitched(
                    w,
                    crate::halfbell::HALFBELL,
                    [-0.6, 0.0, -1.2],
                    [-1.0, 0.0, 0.32],
                    3.6,
                    -0.12,
                );
                do_soon(w, 2, gate_guards);
                do_soon(w, 3, |w| {
                    for who in ["Vessa Thorn", "Hob Garrow"] {
                        if let Some(e) = named(w, who) {
                            engine_rpg::potions::end(w, e, "out_cold");
                        }
                    }
                    for id in ["pim", "rook"] {
                        call(w, "game.people", json!({"spawn": id}));
                    }
                    crate::gates::set_barred(w, false, true);
                });
                do_soon(w, 5, |w| {
                    let site = *w.resource::<stage::Site>();
                    let place = |w: &mut World, who: &str, p: DVec3, look: DVec3| {
                        if let Some(e) = named(w, who) {
                            let at = site.at(crate::halfbell::HALFBELL + p);
                            let d = look - p;
                            let t = Transform::from_translation(at)
                                .with_rotation(Quat::from_rotation_y((-d.x).atan2(-d.z) as f32));
                            w.entity_mut(e).insert((t, GlobalTransform::from(t)));
                        }
                    };
                    let hob = DVec3::new(-4.2, 0.0, 3.4);
                    place(w, "Hob Garrow", hob, DVec3::new(-4.2, 0.0, 0.0));
                    place(w, "Vessa Thorn", DVec3::new(-7.4, 0.0, 1.2), hob);
                    if let Some(e) = named(w, "Hob Garrow") {
                        call(w, "npc.kill", json!({"id": e.to_bits(), "cause": "slash"}));
                    }
                });
                do_soon(w, 24, |w| {
                    if let (Some(v), Some(b)) = (named(w, "Vessa Thorn"), named(w, "Hob Garrow")) {
                        crate::bodies::found(w, v, b, "dead");
                    }
                });
                do_soon(w, 30, |w| turn_camera(w, 0.55, 4.2, -0.12));
                do_soon(w, 108, |w| {
                    if !w.resource::<crate::gates::GateWatch>().locked() {
                        tracing::warn!("tour: no horn at Halfbell");
                        let v = named(w, "Vessa Thorn");
                        w.write_message(engine::world::StoryEvent {
                            kind: "alarm_raised".into(),
                            actor: v,
                            item: "horn".into(),
                            ..Default::default()
                        });
                    }
                });
            },
            frames: 110,
            check: None,
        },
        Step {
            name: "332_gate_shutting",
            // "Shut the gate!": a stable hand runs from the stable to the gate and swings the
            // leaves shut and drops the bar across them, in broad day.
            enter: |w| {
                close_menus(w);
                at_place_pitched(
                    w,
                    crate::halfbell::HALFBELL,
                    [-5.0, 0.0, -2.6],
                    [-1.0, 0.0, 0.25],
                    4.6,
                    -0.1,
                );
                do_soon(w, 2, |w| turn_camera(w, 0.35, 4.6, -0.1));
                do_soon(w, 76, |w| {
                    if !w.resource::<crate::gates::GateWatch>().barred {
                        tracing::warn!("tour: the gate was not shut");
                    }
                });
            },
            frames: 90,
            check: None,
        },
        Step {
            name: "333_nobody_through",
            // At the barred gate, asking to be let out: "Nobody through. The alarm's up, and the
            // gate stays shut till it's down."
            enter: |w| {
                close_menus(w);
                at_place_pitched(
                    w,
                    crate::halfbell::HALFBELL,
                    [-9.2, 0.0, 1.1],
                    [-1.0, 0.0, -0.3],
                    3.2,
                    -0.1,
                );
                do_soon(w, 12, |w| {
                    if !crate::gates::call(w, true) {
                        tracing::warn!("tour: no call at the shut gate");
                    }
                });
                do_soon(w, 14, |w| turn_camera(w, -0.7, 3.4, -0.1));
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "334_steal_prompt",
            // Half past eleven at night in Halfbell's stable, crouched by Tuva (fed an apple
            // earlier, so she takes no notice): "Steal Tuva" (round 35).
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                clear_wolves(w);
                clear_highwaymen(w);
                to_hour(w, 23.5);
                let now = engine_rpg::reputation::game_hours(w);
                w.get_resource_or_insert_with(crate::uneasy::HorseTreats::default)
                    .feed("tuva", now);
                at_place_pitched(
                    w,
                    crate::halfbell::HALFBELL,
                    [0.3, 0.0, 6.9],
                    [-0.3, 0.0, 1.0],
                    2.8,
                    -0.14,
                );
                crouch_soon(w);
                do_soon(w, 3, |w| turn_camera(w, 0.6, 2.9, -0.16));
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "335_stolen",
            // E: up on her and away, a stolen horse ("Tuva stolen").
            enter: |w| {
                close_menus(w);
                do_soon(w, 4, |w| {
                    let (Some(h), Some(t)) = (hero(w), crate::riding::horse_named(w, "tuva"))
                    else {
                        tracing::warn!("tour: no Tuva");
                        return;
                    };
                    w.write_message(engine::world::Interact {
                        actor: h,
                        target: t,
                        from: DVec3::ZERO,
                    });
                });
                do_soon(w, 40, |w| turn_camera(w, 1.0, 4.4, -0.12));
            },
            frames: 80,
            check: None,
        },
        Step {
            name: "336_known",
            // Nine the next morning, riding her across the yard: a stable hand looks up from
            // his work and knows her. "That's Imke's Tuva! Horse thief!"
            enter: |w| {
                close_menus(w);
                crouch(w, false);
                to_hour(w, 9.0);
                call(w, "game.people", json!({"spawn": "pim"}));
                let site = *w.resource::<stage::Site>();
                let ride_at = site.at(crate::halfbell::HALFBELL + DVec3::new(-3.6, 0.0, 1.2));
                if let Some(t) = crate::riding::horse_named(w, "tuva") {
                    let yaw = std::f32::consts::FRAC_PI_2;
                    if let Some(mut x) = w.get_mut::<crate::riding::Horse>(t) {
                        x.yaw = yaw;
                        x.speed = 0.0;
                    }
                    let tr = Transform::from_translation(ride_at)
                        .with_rotation(Quat::from_rotation_y(yaw));
                    w.entity_mut(t).insert((tr, GlobalTransform::from(tr)));
                }
                do_soon(w, 3, |w| {
                    let site = *w.resource::<stage::Site>();
                    if let Some(p) = named(w, "Pim Hale") {
                        let at = site.at(crate::halfbell::HALFBELL + DVec3::new(-4.4, 0.0, 6.2));
                        let tr = Transform::from_translation(at)
                            .with_rotation(Quat::from_rotation_y(0.0));
                        w.entity_mut(p).insert((tr, GlobalTransform::from(tr)));
                    }
                });
                do_soon(w, 4, |w| turn_camera(w, 2.3, 5.4, -0.12));
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "337_shut_on_the_thief",
            // The hue up after the horse thief, and Halfbell's gate swung shut in their face
            // (round 34): "Shut the gate! Nobody out!"
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| turn_camera(w, 0.15, 5.0, -0.1));
            },
            frames: 130,
            check: None,
        },
        Step {
            name: "338_yard_dog",
            // Round 36, Halfbell's yard dog. Half past ten at night in the yard, the gate barred
            // and its two guards at their posts: Burr lies by the wall inside the gate, and its
            // head comes up at a stranger walking across the yard toward it.
            enter: |w| {
                close_menus(w);
                crate::beyond::quiet(w);
                clear_wolves(w);
                clear_highwaymen(w);
                crouch(w, false);
                set_origin(w, "valley_hand");
                w.insert_resource(TourDogName(crate::dogs::YARD_DOG));
                w.insert_resource(engine::world::WindOverride {
                    speed_m_s: Some(0.0),
                });
                w.insert_resource(crate::dogs::DogFriends::default());
                to_hour(w, 22.5);
                if named(w, "Imke Dunmore").is_none() {
                    call(w, "game.people", json!({"spawn": "imke_dunmore"}));
                }
                at_place_pitched(
                    w,
                    crate::halfbell::HALFBELL,
                    [-4.0, 0.0, -1.0],
                    [-1.0, 0.0, 0.0],
                    3.6,
                    -0.14,
                );
                do_soon(w, 2, gate_guards);
                do_soon(w, 4, |w| {
                    for who in ["Vessa Thorn", "Hob Garrow"] {
                        if let Some(e) = named(w, who) {
                            engine_rpg::potions::end(w, e, "out_cold");
                        }
                    }
                });
                // The kennel puts Burr by the gate within a second of Imke being about.
                do_soon(w, 30, yard_dog_start);
                do_soon(w, 31, |w| turn_camera(w, 0.35, 4.0, -0.15));
                do_soon(w, 33, |w| {
                    let Some(h) = hero(w) else { return };
                    let dir = flow::facing(w, h);
                    stick_at(w, dir, 0.42);
                });
                do_soon(w, 66, |w| log_dog(w, "338"));
            },
            frames: 68,
            check: None,
        },
        Step {
            name: "339_yard_dog_bays",
            // Up and at the stranger, barking: the guards at the gate turn round to it.
            enter: |w| {
                close_menus(w);
                do_soon(w, 10, |w| {
                    stick_off(w);
                    let (Some(h), Some(d)) = (hero(w), village_dog(w)) else {
                        return;
                    };
                    let me = w.get::<Transform>(h).map(|t| t.translation);
                    let dp = w.get::<Transform>(d).map(|t| t.translation);
                    if let (Some(me), Some(dp)) = (me, dp) {
                        flow::face(w, h, (dp - me).as_vec3());
                    }
                });
                do_soon(w, 14, |w| turn_camera(w, 0.5, 4.6, -0.16));
                do_soon(w, 78, |w| log_dog(w, "339"));
            },
            frames: 80,
            check: None,
        },
        Step {
            name: "340_yard_dog_knows_a_groom",
            // A groom of Halfbell's own stable (the rookery groom's origin) walks the same way an
            // hour later: Burr comes up wagging instead, to be patted ("Pat Burr").
            enter: |w| {
                close_menus(w);
                stick_off(w);
                to_hour(w, 23.5);
                set_origin(w, "rookery_groom");
                do_soon(w, 3, yard_dog_start);
                do_soon(w, 4, |w| turn_camera(w, 0.35, 3.8, -0.15));
                do_soon(w, 6, |w| {
                    let Some(h) = hero(w) else { return };
                    let dir = flow::facing(w, h);
                    stick_at(w, dir, 0.42);
                });
                do_soon(w, 40, stick_off);
                do_soon(w, 96, |w| log_dog(w, "340"));
                do_soon(w, 98, |w| set_origin(w, "valley_hand"));
            },
            frames: 100,
            check: None,
        },
        Step {
            name: "341_into_the_chest",
            // One in the night by the farm's bell frame: crouched by the watch's chest, emptied
            // first, the hero heaves its lid up, steps over the rim and ducks down inside
            // (round 37).
            enter: |w| {
                close_menus(w);
                stick_off(w);
                crate::hide::out_at_once(w);
                crate::beyond::quiet(w);
                clear_wolves(w);
                clear_highwaymen(w);
                to_hour(w, 1.0);
                do_soon(w, 3, |w| {
                    let Some(c) = watch_chest_emptied(w) else {
                        tracing::warn!("tour: no watch chest");
                        return;
                    };
                    let Some(t) = w.get::<Transform>(c).copied() else {
                        return;
                    };
                    let front = (t.rotation * Vec3::Z).with_y(0.0).normalize_or(Vec3::Z);
                    let floor = t.translation - DVec3::Y * 0.275;
                    let at = floor + front.as_dvec3() * 1.15;
                    hero_at(w, at, -front, 3.0, -0.2);
                    crouch_soon(w);
                });
                do_soon(w, 9, |w| {
                    if let Some(c) = named(w, "watch chest") {
                        let ok = crate::hide::begin(w, c, crate::hide::HideKind::Box);
                        tracing::info!("tour: hiding in the watch chest: {ok}");
                    }
                });
                do_soon(w, 11, |w| turn_camera(w, 2.3, 3.2, -0.24));
            },
            frames: 66,
            check: None,
        },
        Step {
            name: "342_in_the_chest",
            // The lid down over them: nobody to be seen, and E to climb out (the camera up
            // over the chest, clear of its lid; on 341's side of the bell frame's post, which
            // pulled a steeper boom in among the grass).
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| turn_camera(w, 2.3, 3.2, -0.36));
                do_soon(w, 30, |w| {
                    let unseen = hero(w).is_some_and(|h| crate::hide::unseen(w, h));
                    tracing::info!("tour: in the chest, unseen: {unseen}");
                });
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "343_found_in_the_chest",
            // The night watch going round the boxes by the post lifts the lid on them: "Got
            // you!", and the hero is out beside the chest, known.
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| {
                    let Some(c) = named(w, "watch chest") else {
                        return;
                    };
                    let Some(p) = w.get::<Transform>(c).map(|t| t.translation) else {
                        return;
                    };
                    let Some((post, face, _)) = bell_post(w) else {
                        return;
                    };
                    let b = watchman(w, "Brannoc Hale", post, post + face.as_dvec3() * 5.0);
                    let Some(b) = b else { return };
                    w.insert_resource(TourHide { searcher: Some(b) });
                    let floor = DVec3::new(p.x, p.y - 0.275, p.z);
                    let begun = crate::searches::begin(w, b, floor, 1, None, false);
                    tracing::info!("tour: the night watch searches: {begun}");
                });
                // At the box at once (the walk there left out).
                do_soon(w, 3, searcher_at_place);
                do_soon(w, 5, |w| turn_camera(w, 2.0, 3.6, -0.26));
                do_soon(w, 72, |w| {
                    let found = !crate::hide::hiding(w);
                    tracing::info!("tour: found in the chest: {found}");
                });
            },
            frames: 82,
            check: None,
        },
        Step {
            name: "344_into_the_hay",
            // Half past eleven in Halfbell's stable (a groom of its own, so the horses keep
            // still): down at the hay heap's edge and crawling into it head first.
            enter: |w| {
                close_menus(w);
                stick_off(w);
                crate::hide::out_at_once(w);
                if let Some(b) = w.get_resource::<TourHide>().and_then(|t| t.searcher) {
                    w.despawn(b);
                }
                w.insert_resource(TourHide::default());
                to_hour(w, 23.5);
                set_origin(w, "rookery_groom");
                at_place_pitched(
                    w,
                    crate::halfbell::HALFBELL,
                    [-11.15, 0.0, 7.55],
                    [0.0, 0.0, 1.0],
                    3.2,
                    -0.22,
                );
                crouch_soon(w);
                do_soon(w, 7, |w| {
                    let Some(hay) = hay_heap(w) else {
                        tracing::warn!("tour: no hay heap");
                        return;
                    };
                    let ok = crate::hide::begin(w, hay, crate::hide::HideKind::Hay);
                    tracing::info!("tour: burrowing into the hay: {ok}");
                });
                // From the aisle behind, under the rafters (a steep boom went up among them),
                // half way in.
                do_soon(w, 9, |w| turn_camera(w, 0.35, 2.3, -0.24));
            },
            frames: 44,
            check: None,
        },
        Step {
            name: "345_found_in_the_hay",
            // In; then Pim, going round the stable with a lantern's worth of suspicion, drives
            // a hand into the hay and finds them: "Out of there!"
            enter: |w| {
                close_menus(w);
                do_soon(w, 40, |w| {
                    let Some(hay) = hay_heap(w) else { return };
                    let Some(p) = w.get::<Transform>(hay).map(|t| t.translation) else {
                        return;
                    };
                    let site = *w.resource::<stage::Site>();
                    let at = site.at(crate::halfbell::HALFBELL + DVec3::new(-10.55, 0.0, 7.0));
                    // Pim up and about (the groom of the people records is abed by now).
                    let pim = named(w, "Pim Hale")
                        .filter(|&e| !crate::takedown::asleep_in_bed(w, e))
                        .or_else(|| watchman(w, "Pim Hale", at, p));
                    let Some(pim) = pim else { return };
                    if let Some(mut t) = w.get_mut::<Transform>(pim) {
                        t.translation = at;
                    }
                    w.insert_resource(TourHide {
                        searcher: Some(pim),
                    });
                    let floor = DVec3::new(p.x, at.y, p.z);
                    let begun = crate::searches::begin(w, pim, floor, 1, None, true);
                    tracing::info!("tour: Pim searches the hay: {begun}");
                });
                do_soon(w, 41, searcher_at_place);
                do_soon(w, 42, |w| turn_camera(w, 1.6, 3.8, -0.24));
                do_soon(w, 86, |w| {
                    let found = !crate::hide::hiding(w);
                    tracing::info!("tour: found in the hay: {found}");
                    set_origin(w, "valley_hand");
                });
            },
            frames: 92,
            check: None,
        },
        Step {
            name: "346_steal_from_the_marshes",
            // Ten in the morning in the Marshes' cottage, the field hands out at the gardens:
            // their chest is the household's now ("Steal from Chest"), and the hero empties
            // it, the household's one good coat with the rest (round 38).
            enter: |w| {
                close_menus(w);
                stick_off(w);
                crate::hide::out_at_once(w);
                if let Some(b) = w.get_resource::<TourHide>().and_then(|t| t.searcher) {
                    w.despawn(b);
                }
                w.insert_resource(TourHide::default());
                crate::beyond::quiet(w);
                clear_wolves(w);
                clear_highwaymen(w);
                to_hour(w, 10.0);
                // Away along the lane, toward their gardens.
                for (id, x) in [("cobb", 26.0), ("lark", 28.0)] {
                    let p = marsh_point(w, x, 9.0);
                    call(
                        w,
                        "game.people",
                        json!({"spawn": id, "at": [p.x, p.y, p.z]}),
                    );
                }
                do_soon(w, 2, |w| {
                    let n = crate::owned::adopt_now(w);
                    tracing::info!("tour: chests given to their households: {n}");
                });
                do_soon(w, 3, |w| {
                    let Some(c) = named(w, MARSH_CHEST) else {
                        tracing::warn!("tour: no Marsh chest");
                        return;
                    };
                    let Some(t) = w.get::<Transform>(c).copied() else {
                        return;
                    };
                    let floor = t.translation - DVec3::Y * 0.25;
                    let into = marsh_into(w);
                    hero_at(w, floor + into * 0.95, -into.as_vec3(), 2.2, -0.32);
                });
                do_soon(w, 8, |w| {
                    let (Some(h), Some(c)) = (hero(w), named(w, MARSH_CHEST)) else {
                        return;
                    };
                    let from = w.get::<Transform>(h).map_or(DVec3::ZERO, |t| t.translation);
                    w.write_message(engine::world::interact::Interact {
                        actor: h,
                        target: c,
                        from,
                    });
                });
                // Swung toward the room's middle, off the corner posts.
                do_soon(w, 10, |w| turn_camera(w, -0.55, 1.9, -0.32));
                do_soon(w, 60, |w| log_owned(w, "346"));
            },
            frames: 64,
            check: None,
        },
        Step {
            name: "347_the_chest_found_emptied",
            // A quarter past twelve: Cobb in from the gardens for his dinner goes to the chest
            // and finds it emptied ("Someone's been at our chest!"); the house knows it was
            // robbed and word of the coat goes to the watch.
            enter: |w| {
                close_menus(w);
                stick_off(w);
                to_hour(w, 12.25);
                let inside = marsh_point(w, 1.4, 1.2);
                let chest = marsh_point(w, -2.7, 1.975);
                hero_at(w, inside, (chest - inside).as_vec3(), 2.2, -0.24);
                crouch_soon(w);
                do_soon(w, 3, |w| {
                    let Some(cobb) = named(w, "Cobb Marsh") else {
                        tracing::warn!("tour: no Cobb Marsh");
                        return;
                    };
                    let at = marsh_point(w, -2.0, 1.4);
                    let chest = marsh_point(w, -2.7, 1.975);
                    if let Some(mut t) = w.get_mut::<Transform>(cobb) {
                        t.translation = at;
                        if let Some(q) = crate::alarm::facing_turn((chest - at).as_vec3()) {
                            t.rotation = q;
                        }
                    }
                });
                do_soon(w, 5, |w| turn_camera(w, 0.3, 2.4, -0.22));
                do_soon(w, 66, |w| log_owned(w, "347"));
            },
            frames: 70,
            check: None,
        },
        Step {
            name: "348_known_on_you",
            // Gone one, out in the lane in the Marshes' one good coat: Lark coming out of the
            // cottage for the gardens knows it on the hero at once ("That's our one good coat!
            // Thief!") and raises the hue.
            enter: |w| {
                close_menus(w);
                stick_off(w);
                to_hour(w, 13.3);
                call(w, "rpg.equip", json!({"item": "good_coat"}));
                crouch(w, false);
                let door = marsh_door(w);
                let out = marsh_out(w);
                hero_at(w, door + out * 6.5, -out.as_vec3(), 3.4, -0.12);
                // Out of the door and kept there facing the hero (an errand outranks her day).
                do_soon(w, 4, lark_at_the_door);
                do_soon(w, 6, |w| turn_camera(w, 0.35, 3.4, -0.12));
                do_soon(w, 84, |w| log_owned(w, "348"));
            },
            frames: 88,
            check: None,
        },
        Step {
            name: "349_wanted_poster",
            // The next morning at Halfbell's notice board: Lark Marsh told the watch what she
            // saw of the thief, and it hangs printed before the jobs, "A stranger in a dark
            // blue coat, with a hatchet. Wanted for theft in the Valley, by the word of Lark
            // Marsh.", the bounty the reward (round 39).
            enter: |w| {
                close_menus(w);
                stick_off(w);
                to_hour(w, 8.5);
                settle_the_law(w);
                in_the_coat(w);
                at_place(
                    w,
                    crate::halfbell::HALFBELL,
                    [-17.6, 0.0, 4.9],
                    [1.0, 0.0, 0.45],
                    2.4,
                );
                do_soon(w, 2, seen_by_lark);
                do_soon(w, 5, |w| {
                    crate::wanted::post_now(w);
                    log_wanted(w, "349");
                });
                do_soon(w, 6, |w| {
                    engine_ui::screens::hide_all(w, &["rpg_hud"], true);
                    if let Err(e) = crate::notices::open(w, crate::halfbell::HALFBELL_NAME) {
                        tracing::warn!("tour: notice board: {e}");
                    }
                });
                do_soon(w, 36, |w| log_wanted(w, "349"));
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "350_wanted_passes_in_a_hood",
            // Before Halfbell's lockup, Corran Pike of the watch at the door, who never saw
            // the theft: the hero in work clothes with a hood up doesn't fit the poster, and
            // he looks them over and lets them be.
            enter: |w| {
                close_menus(w);
                stick_off(w);
                to_hour(w, 9.0);
                for item in ["work_clothes", "plain_hood"] {
                    wear_for_tour(w, item);
                }
                before_the_lockup(w);
                do_soon(w, 76, |w| log_wanted(w, "350"));
            },
            frames: 80,
            check: None,
        },
        Step {
            name: "351_wanted_known_by_it",
            // The same, back in the dark blue coat with the hood down: Corran knows them by the
            // poster ("A dark blue coat and a hatchet. You'll do. Hold there!") and the watch
            // of his post knows the face from then on.
            enter: |w| {
                close_menus(w);
                stick_off(w);
                call(w, "rpg.unequip", json!({"item": "plain_hood"}));
                in_the_coat(w);
                // Only the poster: the coat theirs now and no hue up from before, so Corran
                // neither knows the coat itself nor runs off to shut the gate.
                coat_is_theirs(w);
                quiet_the_hue(w);
                before_the_lockup(w);
                do_soon(w, 76, |w| log_wanted(w, "351"));
            },
            frames: 80,
            check: None,
        },
        Step {
            name: "352_in_the_tall_grass",
            // An afternoon in the tall grass near Halfbell, crouched in plain work clothes: a
            // watchman walks past eight meters off and never sees them, the grass hiding them
            // from the side; the eye half shut, "IN THE TALL GRASS" under it (round 40).
            enter: |w| {
                close_menus(w);
                stick_off(w);
                settle_the_law(w);
                to_hour(w, 15.5);
                plain_for_tour(w);
                // By Halfbell first: the ground's cover is painted round the hero, so the tall
                // grass near Halfbell is only known once the hero is there.
                before_the_lockup(w);
                do_soon(w, 10, |w| match grass_spot(w) {
                    Some((spot, to_farm)) => {
                        hero_at(w, spot, to_farm.as_vec3(), 2.6, -0.06);
                        crouch_soon(w);
                        do_soon(w, 4, |w| walker_passes(w, "352"));
                    }
                    None => tracing::warn!("tour: no tall grass near Halfbell"),
                });
                do_soon(w, 18, |w| turn_camera(w, 0.5, 2.6, -0.06));
                do_soon(w, 50, light_note);
                do_soon(w, 86, |w| {
                    light_note(w);
                    log_walker(w, "352");
                });
            },
            frames: 90,
            check: None,
        },
        Step {
            name: "353_crouched_in_the_open",
            // The same, crouched on the bare ground a few steps out of the grass: the eye wide
            // open, and the watchman turns his head as he passes.
            enter: |w| {
                close_menus(w);
                stick_off(w);
                to_hour(w, 15.6);
                plain_for_tour(w);
                if let Some((spot, to_farm)) = grass_spot(w) {
                    let open = open_ground_near(w, spot, 4.0, 30.0).unwrap_or(spot);
                    hero_at(w, open, to_farm.as_vec3(), 2.6, -0.06);
                    crouch_soon(w);
                    do_soon(w, 4, |w| walker_passes(w, "353"));
                }
                do_soon(w, 8, |w| turn_camera(w, 0.5, 2.6, -0.06));
                do_soon(w, 76, |w| {
                    light_note(w);
                    log_walker(w, "353");
                });
            },
            frames: 80,
            check: None,
        },
        Step {
            name: "354_mail_catches_the_lamp",
            // Night, crouched under Halfbell's gate lantern in a mail shirt and coif: the rings
            // catch the lamp, the eye wide, "ARMOUR CATCHES THE LIGHT".
            enter: |w| {
                close_menus(w);
                stick_off(w);
                to_hour(w, 23.0);
                for item in ["good_coat", "plain_hood"] {
                    call(w, "rpg.unequip", json!({"item": item}));
                }
                for item in ["mail_shirt", "mail_coif"] {
                    wear_for_tour(w, item);
                }
                crouch_soon(w);
                under_the_gate_lamp(w);
                do_soon(w, 56, light_note);
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "355_dark_coat_under_the_lamp",
            // The same lamp in the dark blue coat with the hood up: the eye half shut, "DARK
            // CLOTHES".
            enter: |w| {
                close_menus(w);
                stick_off(w);
                for item in ["mail_shirt", "mail_coif"] {
                    call(w, "rpg.unequip", json!({"item": item}));
                }
                for item in ["good_coat", "plain_hood"] {
                    wear_for_tour(w, item);
                }
                crouch_soon(w);
                under_the_gate_lamp(w);
                do_soon(w, 56, light_note);
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "356_slip_it_in",
            // Late morning in the lane by the Marshes' cottage, the Marshes' good coat in the
            // hero's pack (stolen from their chest): crouched behind Orm Saddler, the pockets
            // screen offers it to slip in, "stolen from the Marsh household" (round 41).
            enter: |w| {
                close_menus(w);
                stick_off(w);
                settle_the_law(w);
                to_hour(w, 10.75);
                plain_for_tour(w);
                stolen_coat(w);
                bring(w, "orm", ORM);
                bring(w, "edda", "Edda Brand");
                orm_in_the_lane(w);
                crouch_soon(w);
                do_soon(w, 6, |w| turn_camera(w, 0.7, 2.3, -0.3));
                do_soon(w, 10, |w| {
                    if let Some(orm) = named(w, ORM)
                        && let Err(e) = crate::thief::open_pockets(w, orm)
                    {
                        tracing::warn!("tour: pockets: {e}");
                    }
                });
                do_soon(w, 30, |w| log_blame(w, "356"));
            },
            frames: 36,
            check: None,
        },
        Step {
            name: "357_slipped_in",
            // Slip in: the coat is in his pockets now, still the Marshes', and gone from the
            // hero's list.
            enter: |w| {
                do_soon(w, 2, |w| {
                    let (Some(h), Some(orm)) = (hero(w), named(w, ORM)) else {
                        return;
                    };
                    let Some(p) = w.get_resource::<crate::thief::Pocketing>().cloned() else {
                        tracing::warn!("tour: no pockets open");
                        return;
                    };
                    let r =
                        engine_rpg::thievery::plant(w, h, orm, "good_coat", p.moment, Some(0.0));
                    match r {
                        Ok(r) => {
                            let _ = crate::thief::after_plant(w, h, &p, "good_coat", &r);
                        }
                        Err(e) => tracing::warn!("tour: plant: {e}"),
                    }
                });
                do_soon(w, 20, |w| log_blame(w, "357"));
            },
            frames: 26,
            check: None,
        },
        Step {
            name: "358_the_watch_sent_for",
            // Inside the Marshes' cottage: the chest found emptied, Edda Brand of the watch
            // sent for and come in at the door. "Nobody leaves. I'll see what's in your
            // pockets, all of you."
            enter: |w| {
                close_menus(w);
                stick_off(w);
                crouch(w, false);
                let inside = marsh_point(w, 1.2, 0.6);
                hero_at(w, inside, (marsh_door(w) - inside).as_vec3(), 2.0, -0.2);
                bring(w, "orm", ORM);
                bring(w, "edda", "Edda Brand");
                orm_indoors(w);
                edda_at_the_door(w);
                do_soon(w, 3, |w| {
                    let chest = named(w, MARSH_CHEST);
                    let at = marsh_point(w, -2.0, 1.4);
                    crate::blame::send_for_the_watch(
                        w,
                        "household.marsh",
                        vec!["good_coat".into()],
                        at,
                        chest,
                        "westend.marsh",
                    );
                });
                do_soon(w, 36, crate::blame::hurry);
                do_soon(w, 44, |w| {
                    let (Some(h), Some(orm)) = (hero(w), named(w, ORM)) else {
                        return;
                    };
                    crate::blame::ask_in_order(w, &[h, orm]);
                });
                do_soon(w, 50, |w| turn_camera(w, 0.35, 2.0, -0.2));
                do_soon(w, 66, |w| log_blame(w, "358"));
            },
            frames: 72,
            check: None,
        },
        Step {
            name: "359_searched_clean",
            // She turns out the hero's pockets: "Nothing on you. Go on."
            enter: |w| {
                do_soon(w, 4, crate::blame::hurry);
                do_soon(w, 86, |w| log_blame(w, "359"));
            },
            frames: 90,
            check: None,
        },
        Step {
            name: "360_found_on_him",
            // Then Orm's: "What's this? The Marsh household's good coat! You're coming with
            // me." "That's not mine! I never touched it! Someone's put it there!"
            enter: |w| {
                do_soon(w, 4, crate::blame::hurry);
                do_soon(w, 30, |w| turn_camera(w, -0.3, 2.0, -0.18));
                do_soon(w, 86, |w| log_blame(w, "360"));
            },
            frames: 90,
            check: None,
        },
        Step {
            name: "361_led_away",
            // Out in the lane: Orm walked off toward Halfbell's lockup, Edda at his back.
            enter: |w| {
                let door = marsh_door(w);
                let out = marsh_out(w);
                hero_at(w, door + out * 2.0, out.as_vec3(), 3.2, -0.14);
                do_soon(w, 6, |w| turn_camera(w, 0.9, 3.4, -0.14));
                do_soon(w, 116, |w| log_blame(w, "361"));
            },
            frames: 120,
            check: None,
        },
        Step {
            name: "362_held_in_the_lockup",
            // At Halfbell's lockup, in the guard's room: Orm behind the bars, the cell door
            // locked on him for a day; the Marshes have their coat back.
            enter: |w| {
                close_menus(w);
                stick_off(w);
                crate::blame::in_the_cell_now(w);
                at_place_pitched(
                    w,
                    crate::halfbell::HALFBELL,
                    [-0.3, 0.0, -9.4],
                    [1.0, 0.0, -0.25],
                    1.6,
                    -0.12,
                );
                do_soon(w, 4, |w| {
                    // Facing out through the bars.
                    let Some(orm) = named(w, ORM) else { return };
                    let Some(h) = hero(w) else { return };
                    let me = w.get::<Transform>(h).map_or(DVec3::ZERO, |t| t.translation);
                    if let Some(mut t) = w.get_mut::<Transform>(orm)
                        && let Some(q) = crate::alarm::facing_turn((me - t.translation).as_vec3())
                    {
                        t.rotation = q;
                    }
                });
                do_soon(w, 56, |w| log_blame(w, "362"));
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "363_search_her",
            // Round 42, searching the fallen. Late afternoon in the West End lane: Wenna Kell
            // the innkeeper knocked out from behind, lying on her face, the purse at her belt;
            // the hero crouched at her hips, "Search Wenna Kell".
            enter: |w| {
                close_menus(w);
                stick_off(w);
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "rpg.arms", json!({"out": false}));
                to_hour(w, 16.75);
                plain_for_tour(w);
                if named(w, WENNA).is_none() {
                    let p = down_lane(w, -7.0, 8.5);
                    call(
                        w,
                        "game.people",
                        json!({"spawn": "innkeeper", "at": [p.x, p.y, p.z]}),
                    );
                }
                do_soon(w, 3, wenna_in_the_lane);
                do_soon(w, 30, |w| {
                    if let Some(v) = named(w, WENNA) {
                        crate::takedown::tour(w, v, engine_rpg::takedowns::How::Knockout);
                    }
                });
                do_soon(w, 72, |w| {
                    crate::takedown::finish_now(w);
                    crouch(w, false);
                    if let Some(v) = named(w, WENNA) {
                        let spec = engine_rpg::potions::EffectSpec {
                            effect: "out_cold".into(),
                            hours: 10.0,
                            ..Default::default()
                        };
                        engine_rpg::potions::affect(w, v, spec, None, 0.0);
                    }
                });
                do_soon(w, 76, |w| {
                    let Some(v) = named(w, WENNA) else { return };
                    let (Some(hips), Some(t)) =
                        (crate::frisk::hips(w, v), w.get::<Transform>(v).copied())
                    else {
                        return;
                    };
                    let head = (t.rotation * Vec3::NEG_Z).with_y(0.0).normalize_or(Vec3::Z);
                    let right = head.cross(Vec3::Y).as_dvec3();
                    hero_at(w, hips + right * 1.0, (-right).as_vec3(), 2.6, -0.24);
                    crouch_soon(w);
                });
                do_soon(w, 82, |w| turn_camera(w, -0.9, 2.6, -0.26));
                do_soon(w, 106, |w| log_frisk(w, "363"));
            },
            frames: 110,
            check: None,
        },
        Step {
            name: "364_patted_down",
            // Laid on her back, the hero kneeling at her right hip pats her down: the chest,
            // a hand in under the coat (the animation's pat-down, round 85).
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| {
                    crouch(w, false);
                    let Some(v) = named(w, WENNA) else { return };
                    if !crate::frisk::begin(w, v) {
                        tracing::warn!("tour: Wenna not searched");
                    }
                });
                do_soon(w, 4, |w| turn_camera(w, 0.75, 2.4, -0.3));
                do_soon(w, 66, |w| log_frisk(w, "364"));
            },
            frames: 70,
            check: None,
        },
        Step {
            name: "365_the_purse_tugged",
            // The purse tugged off her belt and weighed in the hand: "Wenna Kell's purse,
            // 60 chits".
            enter: |w| {
                close_menus(w);
                do_soon(w, 40, |w| log_frisk(w, "365"));
            },
            frames: 44,
            check: None,
        },
        Step {
            name: "366_what_she_carried",
            // The hero stands, and what she carries is on the screen: her kitchen knife, her
            // keys, a letter, each the Tavern household's still, Take or Take all.
            enter: |w| {
                do_soon(w, 46, |w| log_frisk(w, "366"));
            },
            frames: 50,
            check: None,
        },
        Step {
            name: "367_taken_all",
            // Take all: it is in the pack, still the household's ("known to them on you").
            enter: |w| {
                do_soon(w, 2, |w| {
                    if let Err(e) = crate::frisk::take_on_screen(w, "all") {
                        tracing::warn!("tour: take all: {e}");
                    }
                    close_menus(w);
                });
                do_soon(w, 6, |w| turn_camera(w, 2.2, 3.0, -0.22));
                do_soon(w, 26, |w| log_frisk(w, "367"));
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "368_the_purse_missed",
            // She comes to and sits up: "My purse! Someone's had my purse!" Word of her knife
            // and keys goes to the watch.
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| {
                    let Some(v) = named(w, WENNA) else { return };
                    let Some(at) = w.get::<Transform>(v).map(|t| t.translation) else {
                        return;
                    };
                    let me = at + DVec3::new(5.0, 0.0, 3.0);
                    hero_at(w, me, (at - me).as_vec3(), 3.2, -0.16);
                    engine_rpg::potions::rouse(w, v, "out_cold");
                });
                do_soon(w, 76, |w| log_frisk(w, "368"));
            },
            frames: 80,
            check: None,
        },
        Step {
            name: "369_robbing_the_dead",
            // Tam Kell the cook lies dead in the lane; the hero kneels at him, and Hild Saddler
            // coming up the lane sees: "Robbing the dead! Thief!", the hue up.
            enter: |w| {
                close_menus(w);
                if named(w, "Tam Kell").is_none() {
                    let p = down_lane(w, -4.0, 12.0);
                    call(
                        w,
                        "game.people",
                        json!({"spawn": "cook", "at": [p.x, p.y, p.z]}),
                    );
                }
                if named(w, "Hild Saddler").is_none() {
                    let p = down_lane(w, -4.0, 26.0);
                    call(
                        w,
                        "game.people",
                        json!({"spawn": "hild", "at": [p.x, p.y, p.z]}),
                    );
                }
                do_soon(w, 3, |w| {
                    let (Some(tam), Some(hild)) = (named(w, "Tam Kell"), named(w, "Hild Saddler"))
                    else {
                        tracing::warn!("tour: no Tam or Hild");
                        return;
                    };
                    let at = down_lane(w, -4.0, 12.0);
                    let up = down_lane(w, -4.0, 22.0) - at;
                    if let Some(mut t) = w.get_mut::<Transform>(tam) {
                        t.translation = at;
                        if let Some(q) = crate::alarm::facing_turn(up.as_vec3()) {
                            t.rotation = q;
                        }
                    }
                    call(
                        w,
                        "rpg.kill",
                        json!({"who": "Tam Kell", "cause": "pitchfork"}),
                    );
                    let from = at + up * 1.1;
                    stand(w, hild, from, at - from);
                });
                do_soon(w, 24, |w| {
                    let Some(tam) = named(w, "Tam Kell") else {
                        return;
                    };
                    let Some(hips) = crate::frisk::hips(w, tam) else {
                        return;
                    };
                    let me = hips + DVec3::new(1.0, 0.0, -0.4);
                    hero_at(w, me, (hips - me).as_vec3(), 2.6, -0.2);
                });
                do_soon(w, 28, |w| {
                    let Some(tam) = named(w, "Tam Kell") else {
                        return;
                    };
                    if !crate::frisk::begin(w, tam) {
                        tracing::warn!("tour: Tam not searched");
                    }
                    // Hild walks down the lane toward them.
                    let (Some(hild), Some(at)) = (
                        named(w, "Hild Saddler"),
                        w.get::<Transform>(tam).map(|t| t.translation),
                    ) else {
                        return;
                    };
                    let Some(from) = w.get::<Transform>(hild).map(|t| t.translation) else {
                        return;
                    };
                    let to = from + (at - from) * 0.55;
                    stand(w, hild, from, to - from);
                    w.entity_mut(hild).insert(
                        engine_npc::errands::Errand::new(engine_npc::errands::Task::GoTo {
                            at: to,
                            facing: Some((at - to).with_y(0.0).as_vec3().normalize_or_zero()),
                            action: String::new(),
                        })
                        .named("tour.stand"),
                    );
                });
                do_soon(w, 32, |w| turn_camera(w, 2.6, 3.4, -0.2));
                do_soon(w, 106, |w| log_frisk(w, "369"));
            },
            frames: 110,
            check: None,
        },
        Step {
            name: "370_sorrel_taken_down",
            // Round 43, bound and brought in. Old Sorrel of the mill gang, come down the West
            // End lane, knocked out from behind and lying on her face; the hero crouched at
            // her hips with cord in the pack: "Tie Old Sorrel's wrists".
            enter: |w| {
                close_menus(w);
                stick_off(w);
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "rpg.arms", json!({"out": false}));
                to_hour(w, 16.9);
                plain_for_tour(w);
                cords_for_tour(w);
                bring(w, "edda", "Edda Brand");
                if named(w, SORREL).is_none() {
                    let p = down_lane(w, -6.0, 30.0);
                    call(
                        w,
                        "game.people",
                        json!({"spawn": "old_sorrel", "at": [p.x, p.y, p.z]}),
                    );
                }
                do_soon(w, 3, sorrel_in_the_lane);
                do_soon(w, 30, |w| {
                    if let Some(v) = named(w, SORREL) {
                        crate::takedown::tour(w, v, engine_rpg::takedowns::How::Knockout);
                    }
                });
                do_soon(w, 72, |w| {
                    crate::takedown::finish_now(w);
                    crouch(w, false);
                    if let Some(v) = named(w, SORREL) {
                        let spec = engine_rpg::potions::EffectSpec {
                            effect: "out_cold".into(),
                            hours: 10.0,
                            ..Default::default()
                        };
                        engine_rpg::potions::affect(w, v, spec, None, 0.0);
                    }
                });
                do_soon(w, 76, |w| {
                    let Some(v) = named(w, SORREL) else { return };
                    let (Some(hips), Some(t)) =
                        (crate::frisk::hips(w, v), w.get::<Transform>(v).copied())
                    else {
                        return;
                    };
                    let head = (t.rotation * Vec3::NEG_Z).with_y(0.0).normalize_or(Vec3::Z);
                    let right = head.cross(Vec3::Y).as_dvec3();
                    hero_at(w, hips + right * 1.0, (-right).as_vec3(), 2.6, -0.24);
                    crouch_soon(w);
                });
                do_soon(w, 82, |w| turn_camera(w, -0.9, 2.6, -0.26));
                do_soon(w, 106, |w| log_bound(w, "370"));
            },
            frames: 110,
            check: None,
        },
        Step {
            name: "371_tie_her_wrists",
            // Knelt at her right hip, the hero draws her wrists up behind her back and winds
            // the cord round them, the coil in hand (the animation's tie, round 86).
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| {
                    crouch(w, false);
                    let Some(v) = named(w, SORREL) else { return };
                    if !crate::bound::begin(w, v) {
                        tracing::warn!("tour: Sorrel not tied");
                    }
                });
                do_soon(w, 4, |w| turn_camera(w, 0.8, 2.3, -0.32));
                do_soon(w, 80, |w| log_bound(w, "371"));
            },
            frames: 84,
            check: None,
        },
        Step {
            name: "372_knot_pulled_tight",
            // The knot pulled tight: "Old Sorrel is tied. Wanted: 60 chits brought in alive."
            enter: |w| {
                close_menus(w);
                do_soon(w, 40, |w| log_bound(w, "372"));
            },
            frames: 44,
            check: None,
        },
        Step {
            name: "373_comes_to_tied",
            // She comes to tied and can't get up: "Untie me and I'll forget your face."
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| {
                    let Some(v) = named(w, SORREL) else { return };
                    let Some(t) = w.get::<Transform>(v).copied() else {
                        return;
                    };
                    let head = (t.rotation * Vec3::NEG_Z).with_y(0.0).normalize_or(Vec3::Z);
                    let right = head.cross(Vec3::Y).as_dvec3();
                    let hips = crate::frisk::hips(w, v).unwrap_or(t.translation);
                    let me = hips + right * 1.6 + head.as_dvec3() * 0.6;
                    hero_at(w, me, (hips - me).as_vec3(), 2.4, -0.3);
                    engine_rpg::potions::rouse(w, v, "out_cold");
                });
                do_soon(w, 6, |w| turn_camera(w, 0.6, 2.4, -0.28));
                do_soon(w, 56, |w| log_bound(w, "373"));
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "374_on_the_shoulder",
            // Lifted onto the shoulder, still tied, still swearing.
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| {
                    if let Some(v) = named(w, SORREL) {
                        crate::bodies::lift(w, v);
                    }
                });
                do_soon(w, 8, |w| turn_camera(w, 2.4, 3.0, -0.16));
                do_soon(w, 76, |w| log_bound(w, "374"));
            },
            frames: 80,
            check: None,
        },
        Step {
            name: "375_brought_to_the_watch",
            // Carried down the lane to Edda Brand of the watch: "Hand Old Sorrel over to the
            // watch".
            enter: |w| {
                close_menus(w);
                bring(w, "edda", "Edda Brand");
                let Some(edda) = named(w, "Edda Brand") else {
                    tracing::warn!("tour: no Edda Brand");
                    return;
                };
                let post = down_lane(w, -7.0, 16.0);
                let up = down_lane(w, -7.0, 26.0) - post;
                stand(w, edda, post, up);
                let me = post + up.normalize_or(DVec3::Z) * 2.6;
                hero_at(w, me, (post - me).as_vec3(), 3.2, -0.14);
                do_soon(w, 4, |w| turn_camera(w, -1.1, 3.4, -0.14));
                do_soon(w, 26, |w| log_bound(w, "375"));
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "376_bounty_paid",
            // Set down at her feet: "Old Sorrel, trussed like a goose! The board says 60
            // chits. Here." Bounty paid.
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| {
                    let Some(edda) = named(w, "Edda Brand") else {
                        return;
                    };
                    if !crate::bound::hand_over(w, edda) {
                        tracing::warn!("tour: Sorrel not handed over");
                    }
                });
                do_soon(w, 6, |w| turn_camera(w, -1.3, 3.2, -0.16));
                do_soon(w, 86, |w| log_bound(w, "376"));
            },
            frames: 90,
            check: None,
        },
        Step {
            name: "377_walked_to_the_lockup",
            // Stood up with the cord still on her wrists and walked off toward Halfbell's
            // lockup, Edda at her back.
            enter: |w| {
                close_menus(w);
                do_soon(w, 50, |w| turn_camera(w, 0.6, 4.2, -0.12));
                do_soon(w, 116, |w| log_bound(w, "377"));
            },
            frames: 120,
            check: None,
        },
        Step {
            name: "378_sorrel_in_the_lockup",
            // In Halfbell's lockup beside Orm, the cord on her wrists till she is let out.
            enter: |w| {
                close_menus(w);
                stick_off(w);
                crate::blame::in_the_cell_now(w);
                at_place_pitched(
                    w,
                    crate::halfbell::HALFBELL,
                    [-0.3, 0.0, -9.4],
                    [1.0, 0.0, -0.25],
                    1.6,
                    -0.12,
                );
                do_soon(w, 4, |w| {
                    // Side by side behind the bars, facing out.
                    let site = *w.resource::<stage::Site>();
                    let cell = crate::halfbell::HALFBELL + crate::blame::CELL_AT;
                    let Some(h) = hero(w) else { return };
                    let me = w.get::<Transform>(h).map_or(DVec3::ZERO, |t| t.translation);
                    for (name, dz) in [(SORREL, -0.5), (ORM, 0.5)] {
                        let Some(e) = named(w, name) else { continue };
                        let at = site.at(cell + DVec3::new(0.15, 0.0, dz));
                        if let Some(mut t) = w.get_mut::<Transform>(e) {
                            t.translation = DVec3::new(at.x, t.translation.y, at.z);
                            if let Some(q) =
                                crate::alarm::facing_turn((me - t.translation).as_vec3())
                            {
                                t.rotation = q;
                            }
                        }
                    }
                });
                do_soon(w, 36, |w| log_bound(w, "378"));
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "379_tied_in_the_lane",
            // Wenna Kell knocked out in the lane and tied where she fell; come to, she shouts:
            // "Help! Somebody cut me loose!" Hild Saddler, coming down the lane, hears and
            // runs to her: "Hold on! I'm coming!"
            enter: |w| {
                close_menus(w);
                stick_off(w);
                settle_the_law(w);
                quiet_the_hue(w);
                if named(w, WENNA).is_none() {
                    let p = down_lane(w, -7.0, 8.5);
                    call(
                        w,
                        "game.people",
                        json!({"spawn": "innkeeper", "at": [p.x, p.y, p.z]}),
                    );
                }
                if named(w, "Hild Saddler").is_none() {
                    let p = down_lane(w, -4.0, 40.0);
                    call(
                        w,
                        "game.people",
                        json!({"spawn": "hild", "at": [p.x, p.y, p.z]}),
                    );
                }
                do_soon(w, 3, |w| {
                    // Hild well up the lane, her back to it, till Wenna shouts.
                    if let Some(hild) = named(w, "Hild Saddler") {
                        let at = down_lane(w, -4.0, 40.0);
                        let away = down_lane(w, -4.0, 50.0) - at;
                        stand(w, hild, at, away);
                    }
                    wenna_in_the_lane(w);
                });
                do_soon(w, 10, |w| {
                    if let Some(v) = named(w, WENNA) {
                        crate::takedown::tour(w, v, engine_rpg::takedowns::How::Knockout);
                    }
                });
                do_soon(w, 52, |w| {
                    crate::takedown::finish_now(w);
                    crouch(w, false);
                    let Some(v) = named(w, WENNA) else { return };
                    let spec = engine_rpg::potions::EffectSpec {
                        effect: "out_cold".into(),
                        hours: 10.0,
                        ..Default::default()
                    };
                    engine_rpg::potions::affect(w, v, spec, None, 0.0);
                });
                do_soon(w, 56, |w| {
                    // Tied as she lies (the body's side of the tie plays out).
                    let Some(v) = named(w, WENNA) else { return };
                    w.write_message(engine::world::animation::AnimationTrigger {
                        entity: v,
                        name: engine_anim::build::humanoid::WRISTS_TIED.into(),
                    });
                    crate::bound::tie(w, None, v);
                    let at = w.get::<Transform>(v).map_or(DVec3::ZERO, |t| t.translation);
                    let me = down_lane(w, -4.2, 3.5);
                    hero_at(w, me, (at - me).as_vec3(), 3.6, -0.14);
                });
                do_soon(w, 200, |w| {
                    let Some(v) = named(w, WENNA) else { return };
                    engine_rpg::potions::rouse(w, v, "out_cold");
                    // Hild nearer, facing down the lane toward her, free to come.
                    let at = w.get::<Transform>(v).map_or(DVec3::ZERO, |t| t.translation);
                    if let Some(hild) = named(w, "Hild Saddler") {
                        let from =
                            at + (down_lane(w, -4.0, 40.0) - at).normalize_or(DVec3::Z) * 13.0;
                        if let Some(mut t) = w.get_mut::<Transform>(hild) {
                            t.translation = DVec3::new(from.x, t.translation.y, from.z);
                            if let Some(q) = crate::alarm::facing_turn((at - from).as_vec3()) {
                                t.rotation = q;
                            }
                        }
                        w.entity_mut(hild).remove::<engine_npc::errands::Errand>();
                    }
                });
                do_soon(w, 204, |w| turn_camera(w, 0.5, 4.6, -0.14));
                do_soon(w, 246, |w| log_bound(w, "379"));
            },
            frames: 250,
            check: None,
        },
        Step {
            name: "380_cut_free",
            // Hild kneels and cuts the cord; Wenna gets up: "Thank you. Whoever did this will
            // answer for it."
            enter: |w| {
                close_menus(w);
                do_soon(w, 60, |w| turn_camera(w, 0.9, 3.4, -0.16));
                do_soon(w, 186, |w| log_bound(w, "380"));
            },
            frames: 190,
            check: None,
        },
        Step {
            name: "381_tied_and_awake",
            // Round 44, marched in. Old Sorrel again (out of the lockup for the tour), lying
            // tied on her face in the West End lane and awake, swearing; the hero at her right
            // shoulder: "Haul Old Sorrel up".
            enter: |w| {
                close_menus(w);
                stick_off(w);
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "rpg.arms", json!({"out": false}));
                to_hour(w, 17.2);
                plain_for_tour(w);
                fresh_sorrel(w);
                bring(w, "edda", "Edda Brand");
                if named(w, "Hild Saddler").is_none() {
                    let p = down_lane(w, -2.0, 46.0);
                    call(
                        w,
                        "game.people",
                        json!({"spawn": "hild", "at": [p.x, p.y, p.z]}),
                    );
                }
                do_soon(w, 3, |w| {
                    sorrel_tied_awake(w);
                    // Hild well off, out of the way till the march comes past.
                    if let Some(hild) = named(w, "Hild Saddler") {
                        let at = down_lane(w, -2.0, 46.0);
                        let away = down_lane(w, -2.0, 56.0) - at;
                        stand(w, hild, at, away);
                    }
                });
                do_soon(w, 8, |w| {
                    let Some(v) = named(w, SORREL) else { return };
                    crate::bound::tie(w, None, v);
                    crate::bound::lay_face_down(w, v);
                    crate::bound::came_to(w, v);
                    // By her right shoulder, a step back, looking down at her.
                    let Some(t) = w.get::<Transform>(v).copied() else {
                        return;
                    };
                    let head = (t.rotation * Vec3::NEG_Z).with_y(0.0).normalize_or(Vec3::Z);
                    let right = head.cross(Vec3::Y).as_dvec3();
                    let me = t.translation + right * 1.3 + head.as_dvec3() * 1.1;
                    hero_at(w, me, (t.translation - me).as_vec3(), 2.6, -0.3);
                });
                do_soon(w, 12, |w| turn_camera(w, 0.9, 2.8, -0.3));
                do_soon(w, 36, |w| log_march(w, "381"));
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "382_hauled_to_her_knees",
            // The hero takes her collar and the cord at her wrists and hauls: onto her knees
            // (the animation's haul_up and hauled_up, round 87).
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| {
                    let (Some(h), Some(v)) = (hero(w), named(w, SORREL)) else {
                        return;
                    };
                    if !crate::escort::haul_up(w, h, v) {
                        tracing::warn!("tour: Sorrel not hauled up");
                    }
                });
                do_soon(w, 4, |w| turn_camera(w, 1.3, 3.0, -0.2));
                do_soon(w, 44, |w| log_march(w, "382"));
            },
            frames: 46,
            check: None,
        },
        Step {
            name: "383_on_her_feet",
            // Up, turned by the rope to face the way the hero does, her right arm held above
            // the elbow and her wrists tied behind her.
            enter: |w| {
                close_menus(w);
                do_soon(w, 4, |w| turn_camera(w, 2.5, 3.2, -0.12));
                do_soon(w, 54, |w| log_march(w, "383"));
            },
            frames: 58,
            check: None,
        },
        Step {
            name: "384_marched_down_the_lane",
            // Marched down the lane toward the watch post at a walk: "Ease off! You'll have my
            // arm out."
            enter: |w| {
                close_menus(w);
                // The camera first: the stick is pushed as the camera sees it.
                do_soon(w, 2, |w| turn_camera(w, 2.0, 3.6, -0.1));
                do_soon(w, 4, |w| {
                    let d = (down_lane(w, -6.5, 10.0) - down_lane(w, -6.5, 30.0)).as_vec3();
                    stick_at(w, d, 1.0);
                });
                do_soon(w, 96, |w| log_march(w, "384"));
            },
            frames: 100,
            check: None,
        },
        Step {
            name: "385_folk_stare",
            // Hild Saddler at the lane's side as they come by: "Is that Old Sorrel? Somebody's
            // earned the bounty."
            enter: |w| {
                close_menus(w);
                do_soon(w, 1, |w| {
                    let (Some(h), Some(hild)) = (hero(w), named(w, "Hild Saddler")) else {
                        return;
                    };
                    let me = w.get::<Transform>(h).map_or(DVec3::ZERO, |t| t.translation);
                    let down = (down_lane(w, -6.5, 10.0) - down_lane(w, -6.5, 30.0))
                        .with_y(0.0)
                        .normalize_or(DVec3::Z);
                    let side = down.cross(DVec3::Y);
                    let at = me + down * 5.0 - side * 3.2;
                    stand(w, hild, DVec3::new(at.x, me.y - 0.95, at.z), me - at);
                    w.entity_mut(hild).remove::<engine_npc::errands::Errand>();
                });
                do_soon(w, 4, |w| {
                    turn_camera(w, -2.3, 4.2, -0.12);
                    let d = (down_lane(w, -6.5, 10.0) - down_lane(w, -6.5, 30.0)).as_vec3();
                    stick_at(w, d, 1.0);
                });
                do_soon(w, 46, |w| log_march(w, "385"));
            },
            frames: 50,
            check: None,
        },
        Step {
            name: "386_her_purse_for_her_freedom",
            // A few steps on she tries the hero: "Let me go and my purse is yours. 40 chits,
            // and nobody need know." Take Old Sorrel's purse and let her go?
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| {
                    turn_camera(w, 2.7, 2.6, -0.1);
                    let d = (down_lane(w, -6.5, 10.0) - down_lane(w, -6.5, 30.0)).as_vec3();
                    stick_at(w, d, 1.0);
                });
                do_soon(w, 48, stick_off);
                do_soon(w, 56, |w| log_march(w, "386"));
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "387_let_go_she_bolts",
            // Refused, and let go: a breath standing, then she bolts, her wrists still tied
            // behind her, slowed by it.
            enter: |w| {
                close_menus(w);
                stick_off(w);
                do_soon(w, 2, |w| {
                    if let Some(v) = named(w, SORREL) {
                        crate::escort::let_go(w, v, true);
                    }
                });
                do_soon(w, 4, |w| turn_camera(w, 0.0, 4.6, -0.14));
                do_soon(w, 66, |w| log_march(w, "387"));
            },
            frames: 70,
            check: None,
        },
        Step {
            name: "388_caught_by_the_arm",
            // Run down a few strides on: "Get your hands off me!" Held by the arm again and
            // turned back toward the watch.
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| {
                    let (Some(h), Some(v)) = (hero(w), named(w, SORREL)) else {
                        return;
                    };
                    let Some(t) = w.get::<Transform>(v).copied() else {
                        return;
                    };
                    let edda = down_lane(w, -7.0, 16.0);
                    let to = (edda - t.translation).with_y(0.0).normalize_or(DVec3::Z);
                    let me = t.translation - to * 0.8;
                    hero_at(w, me, to.as_vec3(), 3.2, -0.12);
                    if !crate::escort::take_arm(w, h, v) {
                        tracing::warn!("tour: Sorrel not caught");
                    }
                });
                do_soon(w, 6, |w| turn_camera(w, 2.2, 3.4, -0.12));
                do_soon(w, 8, |w| {
                    let Some(v) = named(w, SORREL) else { return };
                    let at = w.get::<Transform>(v).map_or(DVec3::ZERO, |t| t.translation);
                    let d = (down_lane(w, -7.0, 16.0) - at).as_vec3();
                    stick_at(w, d, 1.0);
                });
                do_soon(w, 56, |w| log_march(w, "388"));
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "389_handed_to_the_watch",
            // Walked up to Edda Brand at the watch post: "Hand Old Sorrel over to the watch".
            // "Old Sorrel, walked in on a rope! The board says 60 chits. Here."
            enter: |w| {
                close_menus(w);
                stick_off(w);
                bring(w, "edda", "Edda Brand");
                let Some(edda) = named(w, "Edda Brand") else {
                    tracing::warn!("tour: no Edda Brand");
                    return;
                };
                let post = down_lane(w, -7.0, 16.0);
                let up = down_lane(w, -7.0, 26.0) - post;
                stand(w, edda, post, up);
                w.entity_mut(edda).remove::<engine_npc::errands::Errand>();
                let me = post + up.normalize_or(DVec3::Z) * 2.2;
                hero_at(w, me, (post - me).as_vec3(), 3.4, -0.12);
                do_soon(w, 6, |w| {
                    let Some(edda) = named(w, "Edda Brand") else {
                        return;
                    };
                    if !crate::bound::hand_over(w, edda) {
                        tracing::warn!("tour: Sorrel not handed over");
                    }
                });
                do_soon(w, 8, |w| {
                    // The hero steps aside for Edda to come round.
                    let Some(h) = hero(w) else { return };
                    let me = w.get::<Transform>(h).map_or(DVec3::ZERO, |t| t.translation);
                    let post = down_lane(w, -7.0, 16.0);
                    let up = (down_lane(w, -7.0, 26.0) - post).normalize_or(DVec3::Z);
                    let side = up.cross(DVec3::Y);
                    let to = me - DVec3::Y * 0.95 + side * 1.4 + up * 0.6;
                    hero_at(w, to, (post - to).as_vec3(), 3.6, -0.12);
                });
                do_soon(w, 10, |w| turn_camera(w, -0.5, 3.8, -0.12));
                do_soon(w, 46, |w| log_march(w, "389"));
            },
            frames: 50,
            check: None,
        },
        Step {
            name: "390_edda_marches_her_off",
            // Edda walks round behind her, takes her arm and the cord and marches her off to
            // Halfbell's lockup.
            enter: |w| {
                close_menus(w);
                do_soon(w, 60, |w| turn_camera(w, 0.3, 4.8, -0.12));
                do_soon(w, 156, |w| log_march(w, "390"));
            },
            frames: 160,
            check: None,
        },
        Step {
            name: "391_bled_white",
            // Round 45, bled white. Tobb Lowe the woodcutter limps up the West End lane with
            // his own axe's cut in his right thigh, bleeding; a few steps from the hero his legs
            // give and he goes down on his back: "Tobb Lowe has fainted". The hero has a
            // bandage and a waterskin: "Bind Tobb Lowe's wound".
            enter: |w| {
                close_menus(w);
                stick_off(w);
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "rpg.arms", json!({"out": false}));
                to_hour(w, 10.5);
                plain_for_tour(w);
                tend_kit(w);
                let from = down_lane(w, -6.5, 16.0);
                let to = down_lane(w, -6.5, 10.0);
                for (id, at) in [("tobb", from), ("cobb", down_lane(w, -2.0, 34.0))] {
                    call(w, "game.people", json!({"remove": id}));
                    call(
                        w,
                        "game.people",
                        json!({"spawn": id, "at": [at.x, at.y, at.z]}),
                    );
                }
                hero_at(w, to, (from - to).as_vec3(), 3.2, -0.15);
                do_soon(w, 3, |w| {
                    let Some(v) = named(w, TOBB) else {
                        tracing::warn!("tour: no {TOBB}");
                        return;
                    };
                    let from = down_lane(w, -6.5, 16.0);
                    let to = down_lane(w, -6.5, 10.0);
                    // Bleeding from the thigh with a third of his health: down in a second or
                    // two (the combat module bleeds him; forced at frame 60 if it doesn't).
                    crate::tend::wound(w, v, 0.32, 0.7);
                    stand(w, v, from, to - from);
                    let errand = engine::core::registry::call_api(
                        w,
                        "npc.errand",
                        json!({"who": v.to_bits(), "task": "go_to", "at": [to.x, to.y, to.z],
                               "run": false, "name": "tour.limp"}),
                    );
                    if errand.is_err() {
                        tracing::warn!("tour: Tobb has no errand to limp along");
                    }
                    // Cobb and Lark Marsh far up the lane, out of sight of it.
                    if let Some(c) = named(w, COBB) {
                        let at = down_lane(w, -2.0, 34.0);
                        stand(w, c, at, down_lane(w, -2.0, 44.0) - at);
                    }
                });
                do_soon(w, 6, |w| turn_camera(w, 0.5, 3.6, -0.12));
                do_soon(w, 60, |w| {
                    if let Some(v) = named(w, TOBB)
                        && !crate::tend::fainted(w, v)
                    {
                        tracing::warn!("tour: Tobb not fainted of himself by frame 60");
                        crate::tend::faint(w, v);
                    }
                });
                // Lying: the hero steps up by his right side, looking down at the thigh.
                do_soon(w, 100, |w| {
                    let (Some(h), Some(v)) = (hero(w), named(w, TOBB)) else {
                        return;
                    };
                    let Some((spot, _)) = crate::tend::spot_for(w, h, v, crate::tend::Aid::Bind)
                    else {
                        return;
                    };
                    let t = w.get::<Transform>(v).copied().unwrap_or_default();
                    let f = (t.rotation * Vec3::NEG_Z).with_y(0.0).normalize_or(Vec3::Z);
                    let right = f.cross(Vec3::Y).as_dvec3();
                    let me = spot + right * 0.9 + f.as_dvec3() * 0.5;
                    hero_at(w, me, (spot - right * 0.5 - me).as_vec3(), 3.0, -0.32);
                });
                do_soon(w, 104, |w| turn_camera(w, 0.85, 3.2, -0.34));
                do_soon(w, 126, |w| log_tend(w, "391"));
            },
            frames: 130,
            check: None,
        },
        Step {
            name: "392_bind_his_wound",
            // The hero kneels at his thigh, presses on the wound, lifts the knee and winds the
            // linen round it (the animation's bind_leg and leg_bound).
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| {
                    let Some(v) = named(w, TOBB) else { return };
                    if !crate::tend::begin(w, v, crate::tend::Aid::Bind) {
                        tracing::warn!("tour: Tobb's wound not bound");
                    }
                });
                do_soon(w, 4, |w| turn_camera(w, 0.75, 2.5, -0.38));
                do_soon(w, 80, |w| log_tend(w, "392"));
            },
            frames: 82,
            check: None,
        },
        Step {
            name: "393_bound_tight",
            // Tied off on top: the bleeding stopped and the bandage left on, blood come
            // through it. "Tobb Lowe's wound is bound".
            enter: |w| {
                close_menus(w);
                do_soon(w, 4, |w| turn_camera(w, 1.6, 2.6, -0.42));
                do_soon(w, 60, |w| log_tend(w, "393"));
            },
            frames: 62,
            check: None,
        },
        Step {
            name: "394_a_drink_from_the_skin",
            // Round at his head: a hand under it, raised, and the waterskin at his lips (the
            // animation's give_drink and drink_given).
            enter: |w| {
                close_menus(w);
                do_soon(w, 14, |w| {
                    let Some(v) = named(w, TOBB) else { return };
                    if !crate::tend::begin(w, v, crate::tend::Aid::Drink) {
                        tracing::warn!("tour: Tobb given no drink");
                    }
                });
                do_soon(w, 16, |w| turn_camera(w, -0.9, 2.4, -0.3));
                do_soon(w, 86, |w| log_tend(w, "394"));
            },
            frames: 88,
            check: None,
        },
        Step {
            name: "395_on_his_feet",
            // He comes round, gets up off his back with the bandage on: "I'd have bled out
            // there. I won't forget this."
            enter: |w| {
                close_menus(w);
                do_soon(w, 66, |w| turn_camera(w, 0.6, 3.6, -0.14));
                do_soon(w, 122, |w| log_tend(w, "395"));
            },
            frames: 125,
            check: None,
        },
        Step {
            name: "396_lark_goes_down",
            // Up the lane Lark Marsh, cut by her own sickle, goes down; Cobb sees her and runs:
            // "Lark! Hold on, I've got you!"
            enter: |w| {
                close_menus(w);
                let at = down_lane(w, -4.0, 26.0);
                call(w, "game.people", json!({"remove": "lark"}));
                call(
                    w,
                    "game.people",
                    json!({"spawn": "lark", "at": [at.x, at.y, at.z]}),
                );
                do_soon(w, 3, |w| {
                    let Some(v) = named(w, LARK) else {
                        tracing::warn!("tour: no {LARK}");
                        return;
                    };
                    let at = down_lane(w, -4.0, 26.0);
                    let up = down_lane(w, -4.0, 36.0) - at;
                    stand(w, v, at, up);
                    crate::tend::wound(w, v, 0.28, 0.6);
                    // The hero a few steps down the lane, turned to look.
                    let me = down_lane(w, -8.0, 21.5);
                    hero_at(w, me, (at - me).as_vec3(), 4.2, -0.12);
                    if let Some(c) = named(w, COBB) {
                        let from = down_lane(w, -1.0, 33.0);
                        stand(w, c, from, at - from);
                    }
                });
                do_soon(w, 6, |w| turn_camera(w, 0.35, 4.4, -0.12));
                do_soon(w, 44, |w| {
                    let (Some(v), Some(c)) = (named(w, LARK), named(w, COBB)) else {
                        return;
                    };
                    if !crate::tend::fainted(w, v) {
                        tracing::warn!("tour: Lark not fainted of herself");
                        crate::tend::faint(w, v);
                    }
                    w.entity_mut(c).remove::<engine_npc::errands::Errand>();
                    crate::tend::go_tend(w, c, v);
                });
                do_soon(w, 76, |w| log_tend(w, "396"));
            },
            frames: 80,
            check: None,
        },
        Step {
            name: "397_cobb_binds_her_leg",
            // On his knees at her thigh, the roll in his fist, winding.
            enter: |w| {
                close_menus(w);
                do_soon(w, 1, |w| {
                    let (Some(v), Some(c)) = (named(w, LARK), named(w, COBB)) else {
                        return;
                    };
                    // Not there yet (the tour's frames are few): put him by her.
                    let kneeling = w
                        .get::<crate::tend::Tender>(c)
                        .is_some_and(|t| t.aid.is_some());
                    if !kneeling
                        && let Some((spot, _)) =
                            crate::tend::spot_for(w, c, v, crate::tend::Aid::Bind)
                        && let Some(mut t) = w.get_mut::<Transform>(c)
                    {
                        tracing::warn!("tour: Cobb put by Lark");
                        t.translation = spot;
                    }
                });
                do_soon(w, 4, |w| {
                    let (Some(v), Some(c)) = (named(w, LARK), named(w, COBB)) else {
                        return;
                    };
                    let Some((spot, _)) = crate::tend::spot_for(w, c, v, crate::tend::Aid::Bind)
                    else {
                        return;
                    };
                    let t = w.get::<Transform>(v).copied().unwrap_or_default();
                    let f = (t.rotation * Vec3::NEG_Z).with_y(0.0).normalize_or(Vec3::Z);
                    let right = f.cross(Vec3::Y).as_dvec3();
                    // Across her from Cobb, a little off.
                    let me = spot - right * 2.4 + f.as_dvec3() * 0.8;
                    hero_at(w, me, (spot - me).as_vec3(), 3.0, -0.3);
                });
                do_soon(w, 6, |w| turn_camera(w, -0.5, 2.9, -0.32));
                do_soon(w, 80, |w| log_tend(w, "397"));
            },
            frames: 82,
            check: None,
        },
        Step {
            name: "398_water_from_cobb",
            // Round at her head with his flask; her head raised to drink.
            enter: |w| {
                close_menus(w);
                do_soon(w, 76, |w| turn_camera(w, 0.6, 2.8, -0.3));
                do_soon(w, 144, |w| log_tend(w, "398"));
            },
            frames: 146,
            check: None,
        },
        Step {
            name: "399_up_and_thanked",
            // She comes round and gets up: "Easy now. Lean on me if you need to." "Thank you.
            // I thought I was done for."
            enter: |w| {
                close_menus(w);
                do_soon(w, 60, |w| turn_camera(w, 0.2, 3.8, -0.12));
                do_soon(w, 122, |w| log_tend(w, "399"));
            },
            frames: 125,
            check: None,
        },
        Step {
            name: "400_purse_or_your_life",
            // Round 46, your purse or your life. Merrit Penn the cloth merchant comes down the
            // West End lane in the afternoon with a fat purse on his belt; the hero steps into
            // his way with a dirk out: "Threaten Merrit Penn".
            enter: |w| {
                close_menus(w);
                stick_off(w);
                settle_the_law(w);
                quiet_the_hue(w);
                to_hour(w, 15.5);
                plain_for_tour(w);
                arm(w, "dirk");
                for id in ["merrit", "corin", "ama", "hild", "harl"] {
                    call(w, "game.people", json!({"remove": id}));
                }
                let at = lane_at(w, MERRIT_AT.0, MERRIT_AT.1);
                call(
                    w,
                    "game.people",
                    json!({"spawn": "merrit", "at": [at.x, at.y, at.z]}),
                );
                let me = lane_at(w, MERRIT_AT.0 - 1.7, MERRIT_AT.1 - 0.2);
                hero_at(w, me, (at - me).as_vec3(), 3.0, -0.14);
                call(w, "rpg.arms", json!({"out": true}));
                do_soon(w, 3, |w| {
                    let Some(v) = named(w, MERRIT) else {
                        tracing::warn!("tour: no {MERRIT}");
                        return;
                    };
                    let at = lane_at(w, MERRIT_AT.0, MERRIT_AT.1);
                    let me = lane_at(w, MERRIT_AT.0 - 1.7, MERRIT_AT.1 - 0.2);
                    stand(w, v, at, me - at);
                    if let Some(mut b) = w.get_mut::<engine_rpg::Belongings>(v) {
                        b.chits = b.chits.max(64);
                        b.dirty = true;
                    }
                });
                do_soon(w, 6, |w| turn_camera(w, 0.55, 3.0, -0.14));
                do_soon(w, 46, |w| log_threat(w, "400"));
            },
            frames: 48,
            check: None,
        },
        Step {
            name: "401_on_his_knees",
            // The hero leans in with the knife held out low at his belly (the animation's
            // menace); his nerve goes, and he drops to his knees with his hands up: "Please!
            // Don't hurt me! Take what you want!"
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| {
                    let Some(v) = named(w, MERRIT) else { return };
                    if !crate::threaten::threaten(w, v, Some(true)) {
                        tracing::warn!("tour: Merrit not threatened");
                    }
                });
                do_soon(w, 4, |w| turn_camera(w, 1.25, 3.1, -0.2));
                do_soon(w, 66, |w| log_threat(w, "401"));
            },
            frames: 68,
            check: None,
        },
        Step {
            name: "402_his_purse",
            // "Take Merrit Penn's purse": "Take it! Just take it!" His purse is off his belt and
            // his chits are the hero's.
            enter: |w| {
                close_menus(w);
                do_soon(w, 8, |w| {
                    let Some(v) = named(w, MERRIT) else { return };
                    if crate::threaten::take_purse(w, v) == 0 {
                        tracing::warn!("tour: nothing in Merrit's purse");
                    }
                });
                do_soon(w, 10, |w| turn_camera(w, -0.7, 2.7, -0.24));
                do_soon(w, 46, |w| log_threat(w, "402"));
            },
            frames: 48,
            check: None,
        },
        Step {
            name: "403_not_a_word",
            // "Warn Merrit Penn to keep quiet": "Not a word. Not to anyone, I swear it." Let go,
            // he gets up and hurries off, and keeps his mouth shut.
            enter: |w| {
                close_menus(w);
                do_soon(w, 4, |w| {
                    let Some(v) = named(w, MERRIT) else { return };
                    if crate::threaten::warn(w, v, Some(true)).is_none() {
                        tracing::warn!("tour: Merrit not warned");
                    }
                });
                do_soon(w, 6, |w| turn_camera(w, 0.9, 3.0, -0.18));
                do_soon(w, 50, crate::threaten::put_away);
                do_soon(w, 76, |w| log_threat(w, "403"));
            },
            frames: 78,
            check: None,
        },
        Step {
            name: "404_corin_wont_kneel",
            // Further up the lane Corin Wainer the carpenter is a harder man: with the knife at
            // him he backs off with his hands up, "Easy, friend... there's no need for that."
            enter: |w| {
                close_menus(w);
                if let Some(v) = named(w, MERRIT) {
                    w.entity_mut(v).remove::<crate::threaten::Shaken>();
                }
                call(w, "game.people", json!({"remove": "merrit"}));
                let at = lane_at(w, CORIN_AT.0, CORIN_AT.1);
                call(
                    w,
                    "game.people",
                    json!({"spawn": "corin", "at": [at.x, at.y, at.z]}),
                );
                do_soon(w, 3, |w| {
                    let Some(v) = named(w, CORIN) else {
                        tracing::warn!("tour: no {CORIN}");
                        return;
                    };
                    let at = lane_at(w, CORIN_AT.0, CORIN_AT.1);
                    let me = lane_at(w, CORIN_AT.0 - 1.6, CORIN_AT.1 + 0.3);
                    stand(w, v, at, me - at);
                    hero_at(w, me, (at - me).as_vec3(), 3.4, -0.12);
                    call(w, "rpg.arms", json!({"out": true}));
                });
                do_soon(w, 8, |w| {
                    let Some(v) = named(w, CORIN) else { return };
                    if !crate::threaten::threaten(w, v, Some(false)) {
                        tracing::warn!("tour: Corin not threatened");
                    }
                });
                do_soon(w, 10, |w| turn_camera(w, 0.7, 4.2, -0.14));
                do_soon(w, 42, |w| log_threat(w, "404"));
            },
            frames: 44,
            check: None,
        },
        Step {
            name: "405_help_watch",
            // Out of reach he turns and runs: "Help! Watch! They've got a knife!"
            enter: |w| {
                close_menus(w);
                do_soon(w, 30, |w| turn_camera(w, 0.2, 5.0, -0.1));
                do_soon(w, 58, |w| log_threat(w, "405"));
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "406_ama_and_hild",
            // Down by the green Ama Brisk the baker goes down on her knees before the knife;
            // Hild Saddler sees it from along the lane: "Leave Ama be! Watch! Watch!"
            enter: |w| {
                close_menus(w);
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "game.people", json!({"remove": "corin"}));
                for (id, (x, z)) in [("ama", AMA_AT), ("hild", HILD_AT)] {
                    let at = lane_at(w, x, z);
                    call(
                        w,
                        "game.people",
                        json!({"spawn": id, "at": [at.x, at.y, at.z]}),
                    );
                }
                do_soon(w, 3, |w| {
                    let (Some(v), Some(hild)) = (named(w, AMA), named(w, HILD)) else {
                        tracing::warn!("tour: no {AMA} or {HILD}");
                        return;
                    };
                    let at = lane_at(w, AMA_AT.0, AMA_AT.1);
                    let me = lane_at(w, AMA_AT.0 + 1.6, AMA_AT.1 - 0.3);
                    stand(w, v, at, me - at);
                    let hp = lane_at(w, HILD_AT.0, HILD_AT.1);
                    stand(w, hild, hp, at - hp);
                    hero_at(w, me, (at - me).as_vec3(), 3.0, -0.12);
                    call(w, "rpg.arms", json!({"out": true}));
                });
                do_soon(w, 8, |w| {
                    let Some(v) = named(w, AMA) else { return };
                    if !crate::threaten::threaten(w, v, Some(true)) {
                        tracing::warn!("tour: Ama not threatened");
                    }
                });
                do_soon(w, 10, |w| turn_camera(w, -2.2, 4.6, -0.14));
                do_soon(w, 66, |w| log_threat(w, "406"));
            },
            frames: 68,
            check: None,
        },
        Step {
            name: "407_harl_wont_be_cowed",
            // Harl Brand of the watch won't kneel to anyone's knife: "Put that away! You're
            // under arrest!"
            enter: |w| {
                close_menus(w);
                crate::threaten::put_away(w);
                for id in ["ama", "hild"] {
                    if let Some(e) = named(w, if id == "ama" { AMA } else { HILD }) {
                        w.entity_mut(e).remove::<crate::threaten::Shaken>();
                    }
                    call(w, "game.people", json!({"remove": id}));
                }
                settle_the_law(w);
                quiet_the_hue(w);
                let at = lane_at(w, HARL_AT.0, HARL_AT.1);
                call(
                    w,
                    "game.people",
                    json!({"spawn": "harl", "at": [at.x, at.y, at.z]}),
                );
                do_soon(w, 3, |w| {
                    let Some(v) = named(w, HARL) else {
                        tracing::warn!("tour: no {HARL}");
                        return;
                    };
                    let at = lane_at(w, HARL_AT.0, HARL_AT.1);
                    let me = lane_at(w, HARL_AT.0 - 1.7, HARL_AT.1);
                    stand(w, v, at, me - at);
                    hero_at(w, me, (at - me).as_vec3(), 3.2, -0.12);
                    call(w, "rpg.arms", json!({"out": true}));
                });
                do_soon(w, 10, |w| {
                    let Some(v) = named(w, HARL) else { return };
                    if !crate::threaten::threaten(w, v, None) {
                        tracing::warn!("tour: Harl not threatened");
                    }
                });
                do_soon(w, 12, |w| turn_camera(w, 0.8, 3.4, -0.12));
                do_soon(w, 40, |w| log_threat(w, "407"));
            },
            frames: 42,
            check: None,
        },
        Step {
            name: "408_left_tied",
            // Round 46 too, cut free (the animation's cut_rope and cut_free, round 88). Tobb Lowe
            // stands tied in the lane where the robbers left him, wrists bound behind: "Please,
            // untie me!" The hero comes up behind him with a dirk: "Cut Tobb Lowe free".
            enter: |w| {
                close_menus(w);
                crate::threaten::put_away(w);
                if let Some(e) = named(w, HARL) {
                    w.entity_mut(e).remove::<crate::threaten::Shaken>();
                }
                for id in ["harl", "tobb"] {
                    call(w, "game.people", json!({"remove": id}));
                }
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "rpg.arms", json!({"out": false}));
                let at = lane_at(w, TIED_AT.0, TIED_AT.1);
                call(
                    w,
                    "game.people",
                    json!({"spawn": "tobb", "at": [at.x, at.y, at.z]}),
                );
                do_soon(w, 3, |w| {
                    let Some(v) = named(w, TOBB) else {
                        tracing::warn!("tour: no {TOBB}");
                        return;
                    };
                    let at = lane_at(w, TIED_AT.0, TIED_AT.1);
                    let up = lane_at(w, TIED_AT.0 + 10.0, TIED_AT.1) - at;
                    w.entity_mut(v).remove::<engine_npc::errands::Errand>();
                    stand(w, v, at, up);
                    crate::bound::tie(w, None, v);
                    crate::bound::came_to(w, v);
                    crate::bound::stand(w, v);
                    if let Some(mut b) = w.get_mut::<engine_npc::NpcBrain>(v) {
                        b.order = Some(engine_npc::NpcOrder::Hold { at });
                    }
                    let f = up.with_y(0.0).normalize_or(DVec3::X);
                    let me = at - f * 1.4 + DVec3::new(-f.z, 0.0, f.x) * 0.5;
                    hero_at(w, me, (at - me).as_vec3(), 3.0, -0.16);
                });
                do_soon(w, 6, |w| turn_camera(w, -0.6, 3.0, -0.16));
                do_soon(w, 36, |w| log_threat(w, "408"));
            },
            frames: 38,
            check: None,
        },
        Step {
            name: "409_the_knife_at_the_cord",
            // Behind him, the cord in one fist and the dirk sawing at it.
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| {
                    let (Some(h), Some(v)) = (hero(w), named(w, TOBB)) else {
                        return;
                    };
                    if !crate::escort::cut_loose(w, h, v) {
                        tracing::warn!("tour: Tobb's cord not cut");
                    }
                });
                do_soon(w, 4, |w| turn_camera(w, 2.4, 2.3, -0.2));
                do_soon(w, 62, |w| log_threat(w, "409"));
            },
            frames: 64,
            check: None,
        },
        Step {
            name: "410_free_and_thankful",
            // Through: the cord drops, he brings his hands round rubbing his wrists, "Thank
            // you. I won't forget it."
            enter: |w| {
                close_menus(w);
                do_soon(w, 6, |w| turn_camera(w, 1.9, 3.0, -0.14));
                do_soon(w, 86, |w| log_threat(w, "410"));
            },
            frames: 88,
            check: None,
        },
        Step {
            name: "411_the_lowes_door",
            // Round 47, at the door. Evening at the Lowes' house in the West End lane: Tobb is in,
            // so E at his door knocks instead of walking in: "Knock".
            enter: |w| {
                close_menus(w);
                crate::threaten::put_away(w);
                stick_off(w);
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "rpg.arms", json!({"out": false}));
                to_hour(w, 18.2);
                call(w, "game.people", json!({"remove": "tobb"}));
                let Some(door) = named(w, LOWE_DOOR) else {
                    tracing::warn!("tour: no {LOWE_DOOR}");
                    return;
                };
                let inside = door_at(w, door, -2.2, 0.6);
                call(
                    w,
                    "game.people",
                    json!({"spawn": "tobb", "at": [inside.x, inside.y, inside.z]}),
                );
                let me = door_at(w, door, 1.5, -0.3);
                let at = door_at(w, door, 0.0, 0.0);
                hero_at(w, me, (at - me).as_vec3(), 3.0, -0.1);
                do_soon(w, 3, |w| {
                    let (Some(door), Some(v)) = (named(w, LOWE_DOOR), named(w, TOBB)) else {
                        tracing::warn!("tour: no {TOBB}");
                        return;
                    };
                    // In by his hearth, kept there till the knock.
                    let inside = door_at(w, door, -2.2, 0.6);
                    let out = door_at(w, door, 2.0, 0.6);
                    stand(w, v, inside, out - inside);
                    let _ = engine::core::registry::call_api(
                        w,
                        "npc.errand",
                        json!({"who": v.to_bits(), "task": "go_to",
                               "at": [inside.x, inside.y, inside.z], "name": "tour.home"}),
                    );
                });
                do_soon(w, 6, |w| turn_camera(w, 0.6, 3.0, -0.12));
                do_soon(w, 30, |w| log_door(w, "411"));
            },
            frames: 32,
            check: None,
        },
        Step {
            name: "412_knock_knock",
            // Square to the door, three raps with the knuckles (the animation's knock_door).
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| {
                    let Some(door) = named(w, LOWE_DOOR) else {
                        return;
                    };
                    if !crate::knock::knock(w, door) {
                        tracing::warn!("tour: no knock at the Lowes'");
                    }
                });
                do_soon(w, 4, |w| turn_camera(w, 0.5, 3.0, -0.1));
                do_soon(w, 22, |w| log_door(w, "412"));
            },
            frames: 24,
            check: None,
        },
        Step {
            name: "413_yes_what_is_it",
            // "Coming!" He comes to the door from inside, opens it and stands in the doorway:
            // "Yes? What is it?"
            enter: |w| {
                close_menus(w);
                do_soon(w, 60, |w| turn_camera(w, -0.5, 3.2, -0.08));
                do_soon(w, 156, |w| log_door(w, "413"));
            },
            frames: 158,
            check: None,
        },
        Step {
            name: "414_an_empty_house",
            // Nobody at home at the Holms': E pushes the door open by hand, the latch lifted
            // and a lean on it (the animation's open_door).
            enter: |w| {
                close_menus(w);
                let Some(door) = named(w, HOLM_DOOR) else {
                    tracing::warn!("tour: no {HOLM_DOOR}");
                    return;
                };
                let me = door_at(w, door, 1.0, 0.0);
                let at = door_at(w, door, 0.0, 0.0);
                hero_at(w, me, (at - me).as_vec3(), 3.0, -0.1);
                do_soon(w, 2, |w| {
                    let (Some(h), Some(door)) = (hero(w), named(w, HOLM_DOOR)) else {
                        return;
                    };
                    if !crate::doors::push_open(w, door, h) {
                        tracing::warn!("tour: the Holms' door not pushed");
                    }
                });
                do_soon(w, 4, |w| turn_camera(w, -0.5, 3.0, -0.1));
                do_soon(w, 28, |w| log_door(w, "414"));
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "415_swung_open",
            // Let go, it swings on open by itself.
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| turn_camera(w, -0.55, 3.0, -0.1));
                do_soon(w, 32, |w| log_door(w, "415"));
            },
            frames: 34,
            check: None,
        },
        Step {
            name: "416_the_key",
            // The Tulls' door is locked, and the hero has its key: the key from the belt into
            // the lock and turned twice (the animation's unlock_door) ...
            enter: |w| {
                close_menus(w);
                let Some(door) = named(w, TULL_DOOR) else {
                    tracing::warn!("tour: no {TULL_DOOR}");
                    return;
                };
                w.entity_mut(door).insert(engine_rpg::Lock {
                    level: 1,
                    key: Some("iron_key".into()),
                    owner: Some("household.tull".into()),
                    locked: true,
                });
                if let Some(mut hg) = w.get_mut::<crate::doors::Hinged>(door) {
                    hg.locked = true;
                }
                call(w, "rpg.give", json!({"item": "iron_key", "count": 1}));
                let me = door_at(w, door, 1.0, 0.0);
                let at = door_at(w, door, 0.0, 0.0);
                hero_at(w, me, (at - me).as_vec3(), 3.0, -0.1);
                do_soon(w, 3, |w| {
                    let (Some(h), Some(door)) = (hero(w), named(w, TULL_DOOR)) else {
                        return;
                    };
                    if !crate::thief::unlock_by_hand(w, door, h) {
                        tracing::warn!("tour: the Tulls' door not unlocked by hand");
                    }
                });
                do_soon(w, 5, |w| turn_camera(w, -0.45, 2.6, -0.06));
                do_soon(w, 34, |w| log_door(w, "416"));
            },
            frames: 36,
            check: None,
        },
        Step {
            name: "417_unlocked_and_in",
            // ... then the latch, and the door pushed open.
            enter: |w| {
                close_menus(w);
                do_soon(w, 4, |w| turn_camera(w, -0.6, 2.8, -0.1));
                do_soon(w, 78, |w| log_door(w, "417"));
            },
            frames: 80,
            check: None,
        },
        Step {
            name: "418_vessa_falls",
            // Round 48, wounded not killed. Vessa Thorn, hired, waits in the lane; a blow
            // takes the last of her health and she goes down (below Hard a companion can't
            // die): hurt in the fall.
            enter: |w| {
                close_menus(w);
                crate::threaten::put_away(w);
                stick_off(w);
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "rpg.arms", json!({"out": false}));
                to_hour(w, 15.0);
                let me = lane_at(w, 4.0, -0.4);
                let her = lane_at(w, 6.6, 0.9);
                hero_at(w, me, (her - me).as_vec3(), 3.4, -0.12);
                vessa_along(w);
                do_soon(w, 5, |w| turn_camera(w, 0.5, 3.4, -0.14));
                do_soon(w, 3, |w| {
                    let Some(v) = named(w, VESSA) else { return };
                    let at = lane_at(w, 6.6, 0.9);
                    let me = lane_at(w, 4.0, -0.4);
                    stand(w, v, at, me - at);
                    let h = hero(w).map(|h| h.to_bits());
                    call(
                        w,
                        "npc.companion",
                        json!({"who": v.to_bits(), "leader": h, "command": "wait",
                               "at": [at.x, at.y, at.z], "essential": true}),
                    );
                });
                do_soon(w, 12, |w| {
                    let Some(v) = named(w, VESSA) else { return };
                    let at = w.get::<Transform>(v).map_or(DVec3::ZERO, |t| t.translation);
                    // Just the last of her health, a club's blow.
                    let hp = w
                        .get::<engine_npc::NpcVitals>(v)
                        .map_or(100.0, |n| n.health);
                    w.write_message(engine::world::DamageEvent {
                        target: v,
                        amount: hp + 1.0,
                        kind: engine::world::DamageKind::Blunt,
                        point: at + DVec3::Y * 1.2,
                        impulse: Vec3::ZERO,
                        source: None,
                    });
                });
                do_soon(w, 14, |w| turn_camera(w, 0.5, 3.4, -0.16));
                do_soon(w, 58, |w| log_fall(w, "418"));
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "419_up_and_hurt",
            // The fight over, she gets up on her own, the left arm carried across her and
            // hunched over it: "I'll live. But this arm's no use till it's bound."
            enter: |w| {
                close_menus(w);
                do_soon(w, 4, |w| turn_camera(w, 0.75, 2.2, -0.08));
                do_soon(w, 186, |w| log_fall(w, "419"));
            },
            frames: 188,
            check: None,
        },
        Step {
            name: "420_bind_her_arm",
            // With a bandage in the pack, up to her: "Bind Vessa's arm".
            enter: |w| {
                close_menus(w);
                call(w, "rpg.give", json!({"item": "bandage", "count": 2}));
                let Some(v) = named(w, VESSA) else { return };
                let her = w.get::<Transform>(v).map_or(DVec3::ZERO, |t| t.translation);
                let me = lane_at(w, 5.3, 0.1);
                hero_at(w, me, (her - me).as_vec3(), 2.8, -0.12);
                do_soon(w, 3, |w| turn_camera(w, 0.7, 2.6, -0.1));
                do_soon(w, 18, |w| log_fall(w, "420"));
            },
            frames: 20,
            check: None,
        },
        Step {
            name: "421_she_binds_it",
            // She takes the linen and binds it herself, the forearm lifted across and the
            // bandage wound round it.
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| {
                    let Some(v) = named(w, VESSA) else { return };
                    if !crate::wounded::bind(w, v) {
                        tracing::warn!("tour: Vessa's arm not bound");
                    }
                });
                do_soon(w, 4, |w| turn_camera(w, 0.9, 2.2, -0.06));
                do_soon(w, 54, |w| log_fall(w, "421"));
            },
            frames: 56,
            check: None,
        },
        Step {
            name: "422_bound_and_on",
            // Tied off, the linen on her forearm and the arm in its sling, no longer bent over
            // it: "That's better. My thanks."
            enter: |w| {
                close_menus(w);
                do_soon(w, 4, |w| turn_camera(w, 0.4, 3.0, -0.1));
                do_soon(w, 66, |w| log_fall(w, "422"));
            },
            frames: 68,
            check: None,
        },
        Step {
            name: "423_tobb_knows_you",
            // Round 49. Evening at the Lowes' again, and this time Tobb knows the hero (he
            // was cut free by them): a knock.
            enter: |w| {
                close_menus(w);
                crate::threaten::put_away(w);
                stick_off(w);
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "rpg.arms", json!({"out": false}));
                to_hour(w, 18.4);
                call(w, "game.people", json!({"remove": "tobb"}));
                let Some(door) = named(w, LOWE_DOOR) else {
                    tracing::warn!("tour: no {LOWE_DOOR}");
                    return;
                };
                if let Some(mut p) = w.get_mut::<engine::world::interior::Portal>(door) {
                    p.open = 0.0;
                }
                let inside = door_at(w, door, -2.2, 0.6);
                call(
                    w,
                    "game.people",
                    json!({"spawn": "tobb", "at": [inside.x, inside.y, inside.z]}),
                );
                let me = door_at(w, door, 1.5, -0.3);
                let at = door_at(w, door, 0.0, 0.0);
                hero_at(w, me, (at - me).as_vec3(), 3.0, -0.1);
                do_soon(w, 3, |w| {
                    let Some(v) = named(w, TOBB) else { return };
                    call(
                        w,
                        "rpg.deed",
                        json!({"kind": "rescue", "weight": 25, "text": "Cut Tobb Lowe free",
                               "to": "Tobb Lowe", "known_by": [v.to_bits()]}),
                    );
                });
                do_soon(w, 8, |w| {
                    let Some(door) = named(w, LOWE_DOOR) else {
                        return;
                    };
                    if !crate::knock::knock(w, door) {
                        tracing::warn!("tour: no knock at the Lowes' (423)");
                    }
                });
                do_soon(w, 10, |w| turn_camera(w, 0.6, 3.0, -0.1));
                do_soon(w, 12, |w| log_welcome(w, "423"));
            },
            frames: 14,
            check: None,
        },
        Step {
            name: "424_come_in",
            // He opens up and knows them: "Come in, come in! Mind the step.", a beckon, and he
            // steps back from the door to let them by.
            enter: |w| {
                close_menus(w);
                do_soon(w, 60, |w| turn_camera(w, 0.4, 3.2, -0.08));
                do_soon(w, 158, |w| log_welcome(w, "424"));
            },
            frames: 160,
            check: None,
        },
        Step {
            name: "425_inside",
            // In over the step: the Lowes' room, the hearth, Tobb waiting. Nobody tells the
            // hero to get out, and the door stays open behind them.
            enter: |w| {
                close_menus(w);
                let Some(door) = named(w, LOWE_DOOR) else {
                    return;
                };
                let me = door_at(w, door, -0.9, 0.0);
                let ahead = door_at(w, door, -3.0, 0.4);
                hero_at(w, me, (ahead - me).as_vec3(), 2.2, -0.08);
                do_soon(w, 3, |w| turn_camera(w, 0.25, 2.0, -0.06));
                do_soon(w, 38, |w| log_welcome(w, "425"));
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "426_vessa_down_again",
            // Vessa Thorn falls in the lane again; this time the hero has water.
            enter: |w| {
                close_menus(w);
                call(w, "npc.welcome", json!({"off": true}));
                to_hour(w, 15.0);
                let me = lane_at(w, 4.0, -0.4);
                let her = lane_at(w, 6.6, 0.9);
                hero_at(w, me, (her - me).as_vec3(), 3.4, -0.12);
                vessa_along(w);
                call(w, "rpg.give", json!({"item": "waterskin", "count": 1}));
                do_soon(w, 3, |w| {
                    let Some(v) = named(w, VESSA) else { return };
                    let at = lane_at(w, 6.6, 0.9);
                    let me = lane_at(w, 4.0, -0.4);
                    stand(w, v, at, me - at);
                    let h = hero(w).map(|h| h.to_bits());
                    call(
                        w,
                        "npc.companion",
                        json!({"who": v.to_bits(), "leader": h, "command": "wait",
                               "at": [at.x, at.y, at.z], "essential": true}),
                    );
                });
                do_soon(w, 12, |w| {
                    let Some(v) = named(w, VESSA) else { return };
                    let at = w.get::<Transform>(v).map_or(DVec3::ZERO, |t| t.translation);
                    let hp = w
                        .get::<engine_npc::NpcVitals>(v)
                        .map_or(100.0, |n| n.health);
                    w.write_message(engine::world::DamageEvent {
                        target: v,
                        amount: hp + 1.0,
                        kind: engine::world::DamageKind::Blunt,
                        point: at + DVec3::Y * 1.2,
                        impulse: Vec3::ZERO,
                        source: None,
                    });
                });
                do_soon(w, 14, |w| turn_camera(w, 0.5, 3.4, -0.16));
                do_soon(w, 46, |w| log_welcome(w, "426"));
            },
            frames: 48,
            check: None,
        },
        Step {
            name: "427_water_for_vessa",
            // Down on one knee at her head, a hand under it and the waterskin at her lips
            // (held down meanwhile, so the fight's end doesn't get her up under the hero).
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| {
                    let Some(v) = named(w, VESSA) else { return };
                    if !crate::tend::begin(w, v, crate::tend::Aid::Drink) {
                        tracing::warn!("tour: no water for Vessa");
                    }
                });
                do_soon(w, 4, |w| turn_camera(w, 1.0, 2.4, -0.1));
                do_soon(w, 72, |w| log_welcome(w, "427"));
            },
            frames: 74,
            check: None,
        },
        Step {
            name: "428_up_again",
            // She comes round and gets up at once: "Ugh... my thanks. I owe you that one.",
            // the hurt arm carried across her.
            enter: |w| {
                close_menus(w);
                do_soon(w, 4, |w| turn_camera(w, 0.45, 3.0, -0.1));
                do_soon(w, 98, |w| log_welcome(w, "428"));
            },
            frames: 100,
            check: None,
        },
        Step {
            name: "429_supper_at_the_inn",
            // Round 50, a meal at the inn. Evening in the tavern's common room: the fire lit,
            // Wenna Kell behind the bar, Joss Arn and Perrin Dace over their ale at the middle
            // table; the hero at the hearth table's bench, Vessa Thorn by the fire, "Sit at the
            // table".
            enter: |w| {
                close_menus(w);
                crate::threaten::put_away(w);
                stick_off(w);
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "rpg.arms", json!({"out": false}));
                to_hour(w, 19.2);
                for id in ["tobb", "innkeeper", "shepherd", "fisherman"] {
                    call(w, "game.people", json!({"remove": id}));
                }
                call(w, "rpg.give", json!({"item": "chit", "count": 40}));
                let me = inn(w, -4.6, -1.0);
                hero_at(w, me, Vec3::NEG_Z, 3.4, -0.14);
                for (id, at) in [
                    ("innkeeper", inn(w, 1.35, -0.6)),
                    ("shepherd", inn(w, -1.0, -2.575)),
                    ("fisherman", inn(w, -1.0, -1.825)),
                ] {
                    call(
                        w,
                        "game.people",
                        json!({"spawn": id, "at": [at.x, at.y, at.z]}),
                    );
                }
                vessa_along(w);
                do_soon(w, 3, |w| {
                    if let Some(v) = named(w, WENNA) {
                        let at = inn(w, 1.35, -0.6);
                        stand(w, v, at, DVec3::NEG_X);
                    }
                    for (who, seat) in [(JOSS, "tavern seat 5"), (PERRIN, "tavern seat 7")] {
                        let (Some(e), Some(s)) = (named(w, who), named(w, seat)) else {
                            tracing::warn!("tour: no {who} or {seat}");
                            continue;
                        };
                        if !crate::dining::sit(w, e, s) {
                            tracing::warn!("tour: {who} not sat at {seat}");
                        }
                    }
                    if let Some(v) = named(w, VESSA) {
                        heal_arm(w, v);
                        let at = inn(w, -5.55, -1.45);
                        let mut t = Transform::from_translation(at);
                        if let Some(q) = crate::alarm::facing_turn(Vec3::X) {
                            t.rotation = q;
                        }
                        w.entity_mut(v).insert((t, GlobalTransform::from(t)));
                    }
                });
                do_soon(w, 6, |w| turn_camera(w, -0.3, 3.4, -0.14));
                do_soon(w, 42, |w| log_meal(w, "429"));
            },
            frames: 44,
            check: None,
        },
        Step {
            name: "430_sit_at_the_table",
            // E: the hero sits down on the bench, forearms on the table; Vessa comes round the
            // table's end and sits across from them. Seen from the room, the fire beyond.
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| {
                    let (Some(h), Some(seat)) = (hero(w), named(w, "tavern seat 2")) else {
                        return;
                    };
                    if !crate::dining::sit(w, h, seat) {
                        tracing::warn!("tour: the hero not sat");
                    }
                });
                do_soon(w, 6, |w| turn_camera(w, 1.45, 2.6, -0.12));
                do_soon(w, 40, crate::dining::hurry_joining);
                do_soon(w, 62, |w| log_meal(w, "430"));
            },
            frames: 64,
            check: None,
        },
        Step {
            name: "431_stew_and_ale",
            // "Order stew and ale (24 chits)": Wenna comes over from the bar and sets a bowl and
            // a tankard in front of each from the table's head, "Two stews, two ales. Mind the
            // bowls, they're hot."
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| {
                    if !crate::dining::order(w) {
                        tracing::warn!("tour: no meal ordered");
                    }
                });
                do_soon(w, 8, |w| turn_camera(w, 1.5, 3.2, -0.1));
                do_soon(w, 198, |w| log_meal(w, "431"));
            },
            frames: 200,
            check: None,
        },
        Step {
            name: "432_spoonfuls",
            // "Eat the stew": spoonfuls from the bowl, the left hand steadying it; Vessa eats
            // too.
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| {
                    let Some(h) = hero(w) else { return };
                    if !crate::dining::eat(w, h) {
                        tracing::warn!("tour: the stew not eaten");
                    }
                });
                do_soon(w, 4, |w| turn_camera(w, 1.9, 2.1, -0.1));
                do_soon(w, 62, |w| log_meal(w, "432"));
            },
            frames: 64,
            check: None,
        },
        Step {
            name: "433_to_the_road",
            // "Drink to Vessa Thorn": both raise their tankards and clink them over the middle of
            // the table, "To the road, and to whatever's at the end of it!"
            enter: |w| {
                close_menus(w);
                do_soon(w, 64, |w| {
                    let (Some(h), Some(v)) = (hero(w), named(w, VESSA)) else {
                        return;
                    };
                    if !crate::dining::toast(w, h, v) {
                        tracing::warn!("tour: no toast");
                    }
                });
                do_soon(w, 66, |w| turn_camera(w, 1.57, 2.4, -0.05));
                do_soon(w, 92, |w| log_meal(w, "433"));
            },
            frames: 94,
            check: None,
        },
        Step {
            name: "434_a_long_draught",
            // A long pull at the ale, the tankard up; Vessa takes hers after.
            enter: |w| {
                close_menus(w);
                do_soon(w, 82, |w| {
                    let Some(h) = hero(w) else { return };
                    if !crate::dining::drink(w, h) {
                        tracing::warn!("tour: no drink");
                    }
                });
                do_soon(w, 96, |w| {
                    if let Some(v) = named(w, VESSA) {
                        crate::dining::drink(w, v);
                    }
                });
                do_soon(w, 84, |w| turn_camera(w, 2.0, 2.4, -0.1));
                do_soon(w, 116, |w| log_meal(w, "434"));
            },
            frames: 118,
            check: None,
        },
        Step {
            name: "435_up_from_the_table",
            // The move keys: up off the bench and a step back, Vessa up with them; the bowls and
            // tankards left on the table.
            enter: |w| {
                close_menus(w);
                do_soon(w, 52, |w| {
                    let Some(h) = hero(w) else { return };
                    crate::dining::get_up(w, h);
                });
                do_soon(w, 54, |w| turn_camera(w, 1.75, 3.0, -0.14));
                do_soon(w, 88, |w| log_meal(w, "435"));
            },
            frames: 90,
            check: None,
        },
        Step {
            name: "436_hob_in_the_yard",
            // Round 51, a nod or a look. Late afternoon in Halfbell's yard: Hob Garrow, the
            // caravan guard, will come along for a wage.
            enter: |w| {
                close_menus(w);
                crate::threaten::put_away(w);
                crate::reactions::cancel(w);
                part_with_all(w);
                for id in ["vessa", "hob"] {
                    call(w, "game.people", json!({"remove": id}));
                }
                to_hour(w, 17.2);
                call(w, "rpg.give", json!({"item": "chit", "count": 60}));
                let (me, f) = yard_spot(w);
                hero_at(w, me, f, 3.4, -0.12);
                let at = me + (f * 2.2).as_dvec3();
                call(
                    w,
                    "game.people",
                    json!({"spawn": "hob", "at": [at.x, at.y, at.z]}),
                );
                do_soon(w, 3, |w| {
                    let Some(hob) = named(w, HOB) else {
                        tracing::warn!("tour: no {HOB}");
                        return;
                    };
                    let (me, f) = yard_spot(w);
                    let at = me + (f * 2.2).as_dvec3();
                    stand(w, hob, at, -f.as_dvec3());
                });
                do_soon(w, 6, |w| turn_camera(w, 0.5, 3.4, -0.12));
                do_soon(w, 38, |w| log_reactions(w, "436"));
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "437_shake_on_it",
            // Hired: he steps up and they shake on it, the right hands clasped between them
            // and pumped, "Done, then. Lead on."
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| {
                    let Some(hob) = named(w, HOB) else { return };
                    call(w, "rpg.recruit", json!({"who": hob.to_bits(), "days": 1}));
                });
                do_soon(w, 4, |w| turn_camera(w, 1.5, 2.6, -0.06));
                do_soon(w, 60, |w| log_reactions(w, "437"));
            },
            frames: 62,
            check: None,
        },
        Step {
            name: "438_coin_on_the_nail",
            // A day's wage paid before it falls due: Hob nods, "Coin on the nail. Good."
            enter: |w| {
                close_menus(w);
                do_soon(w, 30, |w| {
                    let (Some(h), Some(hob)) = (hero(w), named(w, HOB)) else {
                        return;
                    };
                    // Kept in the picture: told to wait where he stands.
                    call(
                        w,
                        "npc.companion",
                        json!({"who": hob.to_bits(), "leader": h.to_bits(), "command": "wait"}),
                    );
                    call(w, "rpg.pay_wage", json!({"who": hob.to_bits(), "days": 1}));
                });
                do_soon(w, 32, |w| turn_camera(w, 0.9, 2.8, -0.08));
                do_soon(w, 46, |w| log_reactions(w, "438"));
            },
            frames: 48,
            check: None,
        },
        Step {
            name: "439_leave_that_lock_be",
            // At the Tulls' door in the West End with picks: down at the lock, and Hob, who
            // minds a picked lock, shakes his head behind: "Leave that lock be."
            enter: |w| {
                close_menus(w);
                to_hour(w, 17.6);
                let Some(door) = named(w, TULL_DOOR) else {
                    tracing::warn!("tour: no {TULL_DOOR}");
                    return;
                };
                w.entity_mut(door).insert(engine_rpg::Lock {
                    level: 1,
                    key: Some("iron_key".into()),
                    owner: Some("household.tull".into()),
                    locked: true,
                });
                // Shut (round 47's scenes leave it open).
                if let Some(mut hg) = w.get_mut::<crate::doors::Hinged>(door) {
                    hg.locked = true;
                    hg.angle = 0.0;
                }
                if let Some(mut p) = w.get_mut::<engine::world::interior::Portal>(door) {
                    p.open = 0.0;
                }
                w.entity_mut(door).remove::<crate::doors::Pushed>();
                call(w, "rpg.give", json!({"item": "lockpicks", "count": 6}));
                let me = door_at(w, door, 0.8, 0.0);
                let at = door_at(w, door, 0.0, 0.0);
                hero_at(w, me, (at - me).as_vec3(), 3.4, -0.1);
                let behind = door_at(w, door, 2.2, -0.9);
                if let Some(hob) = named(w, HOB) {
                    let mut t = Transform::from_translation(behind);
                    if let Some(q) = crate::alarm::facing_turn((me - behind).as_vec3()) {
                        t.rotation = q;
                    }
                    w.entity_mut(hob).insert((t, GlobalTransform::from(t)));
                    if let Some(h) = hero(w) {
                        call(
                            w,
                            "npc.companion",
                            json!({"who": hob.to_bits(), "leader": h.to_bits(),
                                   "command": "wait", "at": [behind.x, behind.y, behind.z]}),
                        );
                    }
                }
                do_soon(w, 3, |w| {
                    if let Some(door) = named(w, TULL_DOOR)
                        && let Err(e) = crate::thief::open_lock_screen(w, door)
                    {
                        tracing::warn!("tour: lock screen: {e}");
                    }
                });
                do_soon(w, 4, |w| turn_camera(w, 1.2, 3.4, -0.1));
                do_soon(w, 18, |w| log_reactions(w, "439"));
            },
            frames: 20,
            check: None,
        },
        Step {
            name: "440_arms_folded",
            // The lock gives: Hob folds his arms, "I don't hold with picking locks." (his
            // approval down for it).
            enter: |w| {
                close_menus(w);
                do_soon(w, 40, |w| {
                    let Some(door) = named(w, TULL_DOOR) else {
                        return;
                    };
                    // The last pin set, as the hands at the lock do it: the screen shows the
                    // plug turn, the rules hear it picked (by the hero, the Tulls' lock), the
                    // screen closes a second later and the door swings in.
                    let Some(mut p) = w.get_resource_mut::<crate::thief::Picking>() else {
                        tracing::warn!("tour: not at the lock");
                        return;
                    };
                    let n = p.session.set.len();
                    p.session.set = vec![true; n];
                    p.session.lift = p.session.shear.clone();
                    p.session.opened = true;
                    p.glow = 1.0;
                    p.said = "The plug turns. The lock is open.".into();
                    p.said_tone = 1;
                    p.closing = Some(1.0);
                    call(
                        w,
                        "rpg.picked",
                        json!({"target": door.to_bits(), "opened": true}),
                    );
                });
                do_soon(w, 42, |w| turn_camera(w, 1.05, 3.0, -0.1));
                do_soon(w, 90, |w| log_reactions(w, "440"));
            },
            frames: 92,
            check: None,
        },
        Step {
            name: "441_back_at_the_yard",
            // Evening, Halfbell's yard: Hob was told to wait there three hours ago, and (many
            // roads together since: Loyal) comes to meet the hero as they walk up.
            enter: |w| {
                close_menus(w);
                engine_ui::screens::hide(w, crate::thief::LOCK_SCREEN, true);
                to_hour(w, 18.6);
                let (me, f) = yard_spot(w);
                hero_at(w, me, f, 3.4, -0.12);
                let Some(hob) = named(w, HOB) else {
                    tracing::warn!("tour: no {HOB}");
                    return;
                };
                let at = me + (f * 2.8).as_dvec3();
                let mut t = Transform::from_translation(at);
                if let Some(q) = crate::alarm::facing_turn(-f) {
                    t.rotation = q;
                }
                w.entity_mut(hob).insert((t, GlobalTransform::from(t)));
                if let Some(h) = hero(w) {
                    call(
                        w,
                        "npc.companion",
                        json!({"who": hob.to_bits(), "leader": h.to_bits(),
                               "command": "wait", "at": [at.x, at.y, at.z]}),
                    );
                    if let Some(mut p) = w.get_mut::<engine_rpg::Party>(h)
                        && let Some(m) = p.members.iter_mut().find(|m| m.who == Some(hob))
                    {
                        m.approval = m.approval.max(60);
                    }
                }
                let since = engine_rpg::reputation::game_hours(w) - 3.0;
                w.entity_mut(hob)
                    .insert(crate::reactions::Apart { since_h: since });
                do_soon(w, 4, |w| turn_camera(w, 0.55, 3.6, -0.12));
                do_soon(w, 30, |w| log_reactions(w, "441"));
            },
            frames: 32,
            check: None,
        },
        Step {
            name: "442_there_you_are",
            // An embrace, a pat on the back: "There you are! I was starting to think you
            // weren't coming back."
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| turn_camera(w, 1.5, 2.4, -0.06));
                do_soon(w, 50, |w| log_reactions(w, "442"));
            },
            frames: 52,
            check: None,
        },
        Step {
            name: "443_beds_by_the_night",
            // Round 52, a night in bed. Late at Halfbell, the common room's three beds by the
            // north wall, a lantern lit over them: "Rent a bed", Vessa Thorn along.
            enter: |w| {
                close_menus(w);
                crate::threaten::put_away(w);
                crate::reactions::cancel(w);
                to_hour(w, 22.6);
                call(w, "rpg.give", json!({"item": "chit", "count": 40}));
                let me = bunk_spot(w, 0.0, -1.7);
                hero_at(w, me, Vec3::Z, 3.2, -0.16);
                vessa_along(w);
                if let Some(v) = named(w, VESSA) {
                    heal_arm(w, v);
                }
                do_soon(w, 2, |w| {
                    let (Some(h), Some(v)) = (hero(w), named(w, VESSA)) else {
                        return;
                    };
                    if let Some(mut p) = w.get_mut::<engine_rpg::Party>(h)
                        && let Some(m) = p.members.iter_mut().find(|m| m.who == Some(v))
                    {
                        m.approval = 30;
                    }
                });
                do_soon(w, 4, |w| turn_camera(w, 0.55, 3.2, -0.16));
                do_soon(w, 28, |w| log_night(w, "443"));
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "444_lie_down",
            // E on the bed: the hero stands at it and lies down; Vessa takes the next one.
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| {
                    let (Some(h), Some(bed)) = (hero(w), bunk_bed(w, "halfbell bed 2")) else {
                        tracing::warn!("tour: no hero or halfbell bed 2");
                        return;
                    };
                    if !crate::beds::go_to_bed(w, h, bed) {
                        tracing::warn!("tour: not to bed");
                    }
                });
                do_soon(w, 4, |w| turn_camera(w, 2.75, 3.6, -0.3));
                do_soon(w, 50, |w| log_night(w, "444"));
            },
            frames: 52,
            check: None,
        },
        Step {
            name: "445_the_dial",
            // Lying there, the sleep screen over them: the night's eight hours, paid for.
            enter: |w| {
                do_soon(w, 2, |w| turn_camera(w, 2.75, 3.6, -0.3));
                do_soon(w, 22, |w| log_night(w, "445"));
            },
            frames: 24,
            check: None,
        },
        Step {
            name: "446_morning",
            // The hand round: dark, the night gone, and the dark clearing on the hero still
            // asleep in the morning.
            enter: |w| {
                do_soon(w, 2, |w| {
                    // As Enter on the screen, the sweep run to its end at once (its real
                    // seconds are not the tour's).
                    if let Some(mut st) = w.get_resource_mut::<crate::hud::wait::WaitState>() {
                        st.sweep = Some(1.4);
                    }
                });
                do_soon(w, 4, |w| turn_camera(w, 2.6, 3.4, -0.28));
                do_soon(w, 48, |w| log_night(w, "446"));
            },
            frames: 50,
            check: None,
        },
        Step {
            name: "447_out_of_bed",
            // Up: out of bed and on their feet at its foot.
            enter: |w| {
                do_soon(w, 2, |w| turn_camera(w, 2.45, 3.2, -0.24));
                do_soon(w, 50, |w| log_night(w, "447"));
            },
            frames: 52,
            check: None,
        },
        Step {
            name: "448_good_morning",
            // Vessa a moment after: up, and "Morning. Ready when you are."
            enter: |w| {
                do_soon(w, 2, |w| turn_camera(w, 2.9, 3.8, -0.2));
                do_soon(w, 60, |w| log_night(w, "448"));
            },
            frames: 62,
            check: None,
        },
        Step {
            name: "449_firewood",
            // Round 53, splitting firewood. Afternoon at Halfbell: split wood stacked against
            // the yard's north wall behind the farrier's corner, the chopping block before it
            // with the axe sunk in its top: "Split firewood". Vessa Thorn along.
            enter: |w| {
                close_menus(w);
                crate::threaten::put_away(w);
                crate::reactions::cancel(w);
                to_hour(w, 16.2);
                let me = wood_spot(w, 0.0, -0.9);
                hero_at(w, me, Vec3::Z, 3.4, -0.16);
                vessa_along(w);
                if let Some(v) = named(w, VESSA) {
                    heal_arm(w, v);
                }
                do_soon(w, 4, |w| turn_camera(w, -0.5, 3.4, -0.16));
                do_soon(w, 28, |w| log_wood(w, "449"));
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "450_the_axe",
            // E at the block: stood square to it, the axe out of the block and in both hands,
            // its head resting on the block's top.
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| {
                    let (Some(h), Some(b)) = (hero(w), named(w, WOOD_BLOCK)) else {
                        tracing::warn!("tour: no hero or {WOOD_BLOCK}");
                        return;
                    };
                    if !crate::woodcut::start(w, h, b) {
                        tracing::warn!("tour: not splitting at {WOOD_BLOCK}");
                    }
                });
                do_soon(w, 4, |w| turn_camera(w, -1.15, 2.6, -0.12));
                do_soon(w, 16, |w| log_wood(w, "450"));
            },
            frames: 18,
            check: None,
        },
        Step {
            name: "451_the_swing",
            // A log stood on the block as the axe goes up, and the axe over the head.
            enter: |w| {
                do_soon(w, 1, crate::woodcut::stroke_now);
                do_soon(w, 2, |w| turn_camera(w, -1.35, 2.8, -0.04));
                do_soon(w, 9, |w| log_wood(w, "451"));
            },
            frames: 10,
            check: None,
        },
        Step {
            name: "452_split",
            // Down into the block: the log splits, its halves jumping off either side.
            enter: |w| {
                do_soon(w, 1, |w| turn_camera(w, -0.45, 2.8, -0.16));
                do_soon(w, 6, |w| log_wood(w, "452"));
            },
            frames: 7,
            check: None,
        },
        Step {
            name: "453_a_knotty_one",
            // Stroke after stroke, the split wood lying round the block; the third log is
            // knotty and only takes the bit: "Knotty one. Again."
            enter: |w| {
                do_soon(w, 2, |w| turn_camera(w, -0.8, 2.7, -0.26));
                do_soon(w, 86, |w| log_wood(w, "453"));
            },
            frames: 88,
            check: None,
        },
        Step {
            name: "454_gathered_up",
            // Enough: the axe back in the block, and down to gather the split wood up.
            enter: |w| {
                do_soon(w, 1, crate::woodcut::stop);
                do_soon(w, 2, |w| turn_camera(w, -1.2, 2.5, -0.14));
                do_soon(w, 43, |w| log_wood(w, "454"));
            },
            frames: 45,
            check: None,
        },
        Step {
            name: "455_an_armful",
            // Up with it: an armful of split wood across the forearms, the keys back.
            enter: |w| {
                do_soon(w, 2, |w| turn_camera(w, -1.45, 2.4, -0.1));
                do_soon(w, 42, |w| log_wood(w, "455"));
            },
            frames: 44,
            check: None,
        },
        Step {
            name: "456_stacked",
            // At the pile, E: the armful laid on top, Imke pays for it, and Vessa likes an
            // honest job of work.
            enter: |w| {
                close_menus(w);
                let me = wood_spot(w, 1.0, 1.0);
                if let Some(h) = hero(w) {
                    flow::place_hero(w, h, me, Vec3::Z);
                }
                do_soon(w, 3, |w| {
                    let (Some(h), Some(p)) = (hero(w), named(w, WOOD_PILE)) else {
                        tracing::warn!("tour: no hero or {WOOD_PILE}");
                        return;
                    };
                    if !crate::woodcut::stack(w, h, p) {
                        tracing::warn!("tour: nothing stacked on {WOOD_PILE}");
                    }
                });
                do_soon(w, 4, |w| turn_camera(w, 0.6, 3.4, -0.16));
                do_soon(w, 34, |w| log_wood(w, "456"));
            },
            frames: 36,
            check: None,
        },
        Step {
            name: "457_the_well",
            // Round 54, water from the well. Evening at Halfbell: the well's bucket stands on its
            // rim on its rope from the windlass ("Draw water"), the hay wain by the stable behind
            // it. Vessa Thorn along.
            enter: |w| {
                close_menus(w);
                // The shots run without the villagers (`--no-people`): bring in Halfbell's
                // household, for the bucket line.
                for id in ["imke_dunmore", "bertil", "maddy", "tilde", "pim", "rook"] {
                    call(w, "game.people", json!({"spawn": id}));
                }
                crate::threaten::put_away(w);
                crate::reactions::cancel(w);
                to_hour(w, 19.6);
                let [x, z] = HB_WELL_AT;
                let me = hb_at(w, x + 0.35, z - 2.1);
                hero_at(w, me, Vec3::Z, 3.4, -0.16);
                vessa_along(w);
                if let Some(v) = named(w, VESSA) {
                    heal_arm(w, v);
                }
                do_soon(w, 4, |w| turn_camera(w, -0.55, 3.3, -0.16));
                do_soon(w, 28, |w| log_well(w, "457"));
            },
            frames: 30,
            check: None,
        },
        Step {
            name: "458_hauling",
            // E at the well: stood at its lip between the windlass posts, the bucket over the rim
            // and down, then hauled up hand over hand, the rope from the axle through the fists to
            // a coil at the feet; it comes up out of the water a pull at a time, dripping.
            enter: |w| {
                close_menus(w);
                do_soon(w, 2, |w| {
                    let (Some(h), Some(well)) = (hero(w), named(w, HB_WELL)) else {
                        tracing::warn!("tour: no hero or {HB_WELL}");
                        return;
                    };
                    if !crate::wells::draw(w, h, well) {
                        tracing::warn!("tour: not drawing at {HB_WELL}");
                    }
                });
                do_soon(w, 4, |w| turn_camera(w, -0.95, 2.7, -0.1));
                do_soon(w, 76, |w| log_well(w, "458"));
            },
            frames: 78,
            check: None,
        },
        Step {
            name: "459_a_full_bucket",
            // Up, and off the rope into the right hand, full to the brim; the keys back.
            enter: |w| {
                do_soon(w, 2, |w| turn_camera(w, 0.85, 2.8, -0.12));
                do_soon(w, 42, |w| log_well(w, "459"));
            },
            frames: 44,
            check: None,
        },
        Step {
            name: "460_for_the_horses",
            // To the horse trough by the stable with it: "Water the horses", and in it goes with
            // a heave; the house pays a chit a bucket.
            enter: |w| {
                close_menus(w);
                let me = hb_at(w, -3.7, 4.95);
                let to = hb_at(w, -1.3, 6.15);
                if let Some(h) = hero(w) {
                    flow::place_hero(w, h, me, (to - me).as_vec3());
                    // A full bucket even if the draw came up short.
                    if w.get_resource::<crate::wells::Pail>()
                        .is_none_or(|p| !p.full)
                        && let Some(well) = named(w, HB_WELL)
                    {
                        crate::wells::give(w, h, well, true);
                    }
                }
                do_soon(w, 3, |w| {
                    let (Some(h), Some(t)) = (hero(w), named(w, crate::wells::TROUGH)) else {
                        tracing::warn!("tour: no hero or trough");
                        return;
                    };
                    if !crate::wells::pour(w, h, t) {
                        tracing::warn!("tour: nothing poured in the trough");
                    }
                });
                do_soon(w, 4, |w| turn_camera(w, 1.25, 3.4, -0.1));
                do_soon(w, 21, |w| log_well(w, "460"));
            },
            frames: 22,
            check: None,
        },
        Step {
            name: "461_the_hay_alight",
            // Dusk, and the hay on the wain catches: flames up off the bales and smoke over the
            // yard, the well in the foreground.
            enter: |w| {
                close_menus(w);
                let [x, z] = HB_WELL_AT;
                let me = hb_at(w, x - 0.6, z - 2.2);
                let [fx, fz] = crate::halfbell::HAY_WAIN;
                let fire = hb_at(w, fx, fz);
                hero_at(w, me, (fire - me).as_vec3(), 3.6, -0.12);
                do_soon(w, 2, light_the_hay);
                do_soon(w, 6, |w| turn_camera(w, -0.2, 3.8, -0.12));
                do_soon(w, 198, |w| log_well(w, "461"));
            },
            frames: 200,
            check: None,
        },
        Step {
            name: "462_the_bucket_line",
            // The yard turns out with buckets: to the well, drawing, running with the water and
            // throwing it on the flames' edge; others stand back and watch, aghast.
            enter: |w| {
                do_soon(w, 2, |w| turn_camera(w, 0.6, 5.2, -0.2));
                do_soon(w, 198, |w| log_well(w, "462"));
            },
            frames: 200,
            check: None,
        },
        Step {
            name: "463_throw",
            // A full bucket at the fire's edge: "Throw the water", and it goes in a stream from the
            // bucket's mouth onto the burning hay.
            enter: |w| {
                close_menus(w);
                let [x, z] = crate::halfbell::HAY_WAIN;
                let me = hb_at(w, x + 0.4, z - 4.6);
                let fire = hb_at(w, x, z);
                if let Some(h) = hero(w) {
                    flow::place_hero(w, h, me, (fire - me).as_vec3());
                    if let Some(well) = named(w, HB_WELL) {
                        crate::wells::give(w, h, well, true);
                    }
                }
                do_soon(w, 3, |w| {
                    let Some(h) = hero(w) else { return };
                    let [x, z] = crate::halfbell::HAY_WAIN;
                    let fire = hb_at(w, x, z) + DVec3::Y * 1.2;
                    if !crate::wells::throw(w, h, fire, None) {
                        tracing::warn!("tour: no water thrown");
                    }
                });
                do_soon(w, 4, |w| turn_camera(w, 1.3, 3.8, -0.06));
                do_soon(w, 21, |w| log_well(w, "463"));
            },
            frames: 22,
            check: None,
        },
        Step {
            name: "464_steam",
            // It lands on the flames' edge: a burst of steam, the flames knocked down there and the
            // ground wet; Vessa calls for another.
            enter: |w| {
                do_soon(w, 2, |w| turn_camera(w, 0.7, 4.2, -0.1));
                do_soon(w, 34, |w| log_well(w, "464"));
            },
            frames: 36,
            check: None,
        },
        Step {
            name: "465_the_green",
            // Round 55, the stocks. A rest day on the West End green after noon: the new stocks
            // by the lane (the bench, the posts, the boards, a basket of rotten produce beside
            // them), the stone cross where the crier cries, the well and the shrine behind.
            enter: |w| {
                close_menus(w);
                // The shots run without the villagers (`--no-people`): bring in the culprit, the
                // watch, the crier and the green's afternoon crowd.
                for id in [
                    "edric", "harl", "fenwick", "garr", "hesse", "corin", "mira", "cobb", "hild",
                ] {
                    call(w, "game.people", json!({"spawn": id}));
                }
                crate::threaten::put_away(w);
                crate::reactions::cancel(w);
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "rpg.arms", json!({"out": false}));
                call(
                    w,
                    "weather.set",
                    json!({"preset": "clear", "transition_s": 0}),
                );
                to_weekday(w, 12.85, REST_DAY);
                at_lane(w, [0.6, 0.4], [2.2, 5.6], 4.4, -0.17);
                do_soon(w, 10, |w| log_stocks(w, "465"));
            },
            frames: 12,
            check: None,
        },
        Step {
            name: "466_into_the_stocks",
            // The reeve's court has sentenced Edric Holm, the smith's lad, for a theft: the
            // watch (Harl Brand) walks him to the stocks and locks him in, "In you go".
            enter: |w| {
                close_menus(w);
                let me = stocks_at(w, -2.6, 4.6);
                let to = stocks_at(w, 0.0, 0.3);
                hero_at(w, me, (to - me).as_vec3(), 3.2, -0.14);
                stand_for_the_stocks(w);
                do_soon(w, 3, sentence_edric);
                do_soon(w, 50, |w| log_stocks(w, "466 walked"));
                do_soon(w, 98, |w| log_stocks(w, "466"));
            },
            frames: 100,
            check: None,
        },
        Step {
            name: "467_shame",
            // The green comes to look: whoever is out for the afternoon stands round in a ragged
            // half ring, jeering, and pelts him with eggs, cabbages, turnips, mud and fish heads.
            enter: |w| {
                close_menus(w);
                let me = stocks_at(w, -1.0, 7.8);
                let to = stocks_at(w, 0.0, 0.5);
                hero_at(w, me, (to - me).as_vec3(), 3.4, -0.24);
                do_soon(w, 220, |w| log_stocks(w, "467 half"));
                do_soon(w, 438, |w| log_stocks(w, "467"));
            },
            frames: 440,
            check: None,
        },
        Step {
            name: "468_pelted",
            // From the side: the pelts on their arcs, the boards smeared, the mess on the grass
            // in front of him; his kin come with water.
            enter: |w| {
                close_menus(w);
                let me = stocks_at(w, -4.6, 2.6);
                let to = stocks_at(w, 0.0, 0.8);
                hero_at(w, me, (to - me).as_vec3(), 3.0, -0.16);
                do_soon(w, 158, |w| log_stocks(w, "468"));
            },
            frames: 160,
            check: None,
        },
        Step {
            name: "469_your_turn",
            // The hero steps in and takes a cabbage from the basket: "Throw rotten produce", and
            // it goes overarm at his head. Vessa Thorn beside, not liking it.
            enter: |w| {
                close_menus(w);
                let me = stocks_at(w, -0.55, 2.4);
                let to = stocks_at(w, 0.0, 0.26);
                hero_at(w, me, (to - me).as_vec3(), 2.6, -0.3);
                vessa_beside(w, stocks_at(w, -1.9, 2.9), to);
                do_soon(w, 2, |w| {
                    let (Some(h), Some(c)) = (hero(w), crate::stocks::culprits(w).first().copied())
                    else {
                        tracing::warn!("tour: nobody in the stocks to pelt");
                        return;
                    };
                    if !crate::stocks::pelt(w, h, c) {
                        tracing::warn!("tour: no pelt");
                    }
                });
                do_soon(w, 16, |w| log_stocks(w, "469"));
            },
            frames: 18,
            check: None,
        },
        Step {
            name: "470_splat",
            // A hit: he flinches from it, the boards are smeared, it drops on the grass; "Ow!
            // Mercy!". Vessa shakes her head.
            enter: |w| {
                do_soon(w, 3, |w| turn_camera(w, 0.5, 2.8, -0.22));
                do_soon(w, 24, |w| log_stocks(w, "470"));
            },
            frames: 26,
            check: None,
        },
        Step {
            name: "471_a_drink",
            // With a waterskin, up to him: "Give Edric water", a cup held to his mouth while he
            // drinks; "Bless you." Vessa nods.
            enter: |w| {
                close_menus(w);
                call(w, "rpg.give", json!({"item": "waterskin", "count": 1}));
                do_soon(w, 3, |w| {
                    let (Some(h), Some(c)) = (hero(w), crate::stocks::culprits(w).first().copied())
                    else {
                        tracing::warn!("tour: nobody in the stocks to water");
                        return;
                    };
                    if !crate::stocks::give_water(w, h, c) {
                        tracing::warn!("tour: no water given");
                    }
                });
                do_soon(w, 6, |w| turn_camera(w, 0.95, 2.3, -0.2));
                do_soon(w, 42, |w| log_stocks(w, "471"));
            },
            frames: 44,
            check: None,
        },
        Step {
            name: "472_the_mess",
            // Down low by the boards: the produce lying round the stocks, the crowd beyond.
            enter: |w| {
                close_menus(w);
                let me = stocks_at(w, 1.4, 1.5);
                let to = stocks_at(w, 0.0, 0.3);
                hero_at(w, me, (to - me).as_vec3(), 2.2, -0.34);
                do_soon(w, 4, |w| turn_camera(w, -0.6, 2.2, -0.34));
                do_soon(w, 98, |w| log_stocks(w, "472"));
            },
            frames: 100,
            check: None,
        },
        Step {
            name: "473_oyez",
            // Five o'clock: Fenwick Marsh, the crier, at the cross with his handbell, the green
            // gathering round to hear.
            enter: |w| {
                close_menus(w);
                to_hour(w, 17.0);
                at_lane(w, [-5.6, 0.9], [4.4, 1.75], 3.4, -0.12);
                if let Some(f) = named(w, FENWICK) {
                    let at = lane_at(w, -2.4, 1.4);
                    let to = lane_at(w, -1.2, 2.65);
                    stand(w, f, at, to - at);
                }
                do_soon(w, 3, |w| {
                    if let Some(f) = named(w, FENWICK) {
                        w.entity_mut(f).remove::<engine_npc::errands::Errand>();
                    }
                });
                do_soon(w, 158, |w| log_stocks(w, "473"));
            },
            frames: 160,
            check: None,
        },
        Step {
            name: "474_the_news",
            // "Oyez! Oyez! Oyez!" and the news: "Edric Holm sits in the stocks for theft! Let it
            // be a lesson to all!"
            enter: |w| {
                do_soon(w, 3, |w| turn_camera(w, 0.25, 3.0, -0.1));
                do_soon(w, 80, |w| log_stocks(w, "474 half"));
                do_soon(w, 158, |w| log_stocks(w, "474"));
            },
            frames: 160,
            check: None,
        },
        Step {
            name: "475_milk_at_first_light",
            // Round 56, street life. A working day at first light: Lark Marsh has brought the
            // milk round, two pails on a yoke, and sets them down before the potter's door
            // crying "Milk below, maids!".
            enter: |w| {
                close_menus(w);
                // The shots run without the villagers (`--no-people`): bring in the hawkers, the
                // buskers and their customers.
                for id in [
                    "lark", "rolf", "pell", "wat", "ilse", "brannoc", "ama", "merrit",
                ] {
                    call(w, "game.people", json!({"spawn": id}));
                }
                crate::threaten::put_away(w);
                crate::reactions::cancel(w);
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "rpg.arms", json!({"out": false}));
                call(
                    w,
                    "weather.set",
                    json!({"preset": "clear", "transition_s": 0}),
                );
                to_weekday(w, 6.6, WORKDAY);
                at_lane(w, [5.6, -2.3], [-4.1, -1.2], 3.2, -0.12);
                street_folk_to(w, LARK, [1.5, -3.6], [1.5, -6.0]);
                do_soon(w, 3, let_the_street_go);
                do_soon(w, 118, |w| log_street(w, "475"));
            },
            frames: 120,
            check: None,
        },
        Step {
            name: "476_a_jug_of_milk",
            // Whoever is home comes out with a jug-pail and stands before her; she dips the tin
            // measure and pours.
            enter: |w| {
                do_soon(w, 3, |w| turn_camera(w, -0.45, 3.6, -0.1));
                do_soon(w, 150, |w| log_street(w, "476 half"));
                do_soon(w, 298, |w| log_street(w, "476"));
            },
            frames: 300,
            check: None,
        },
        Step {
            name: "477_hot_pies",
            // Before dinner Rolf Brisk carries a crate of his pies round the lane, crying "Hot
            // pies, hot!" before his own bakery first.
            enter: |w| {
                close_menus(w);
                to_hour(w, 11.6);
                at_lane(w, [24.8, 1.6], [-3.8, 2.0], 3.0, -0.12);
                street_folk_to(w, ROLF, [21.0, 3.6], [21.0, 6.0]);
                do_soon(w, 3, let_the_street_go);
                do_soon(w, 118, |w| log_street(w, "477"));
            },
            frames: 120,
            check: None,
        },
        Step {
            name: "478_a_hot_pie",
            // "Buy a hot pie": the hero counts two chits out of the purse while he takes one
            // from the crate and holds it out on his palm.
            enter: |w| {
                close_menus(w);
                call(w, "rpg.give", json!({"item": "chit", "count": 10}));
                let me = lane_at(w, 22.4, 2.2);
                let rolf = lane_at(w, 21.0, 3.6);
                hero_at(w, me, (rolf - me).as_vec3(), 2.8, -0.14);
                do_soon(w, 3, |w| {
                    let (Some(h), Some(s)) = (hero(w), crate::street::sellers(w).first().copied())
                    else {
                        tracing::warn!("tour: nobody crying pies to buy from");
                        return;
                    };
                    if !crate::street::buy(w, h, s) {
                        tracing::warn!("tour: no pie bought");
                    }
                });
                do_soon(w, 5, |w| turn_camera(w, 1.25, 2.8, -0.12));
                do_soon(w, 44, |w| log_street(w, "478"));
            },
            frames: 46,
            check: None,
        },
        Step {
            name: "479_there_you_are",
            // "There you are, hot from the oven": the pie in the pack.
            enter: |w| {
                do_soon(w, 38, |w| log_street(w, "479"));
            },
            frames: 40,
            check: None,
        },
        Step {
            name: "480_the_puppet_booth",
            // Half past four: Pell Wainer's striped puppet booth on the verge between the
            // potter's and the smith's, her hat laid before it, the glove puppets up on the
            // playboard and whoever is about gathered in the lane to watch.
            enter: |w| {
                close_menus(w);
                to_hour(w, 16.52);
                at_lane(w, [7.4, 1.4], [-1.0, -5.9], 3.8, -0.14);
                street_folk_to(w, PELL, [5.4, -2.6], [6.35, -4.55]);
                do_soon(w, 3, let_the_street_go);
                do_soon(w, 150, |w| log_street(w, "480 half"));
                do_soon(w, 298, |w| log_street(w, "480"));
            },
            frames: 300,
            check: None,
        },
        Step {
            name: "481_a_coin_in_the_hat",
            // "Toss a coin in the hat": a chit flicked in from where the givers stand; "Thank ye
            // kindly!"
            enter: |w| {
                close_menus(w);
                let me = lane_at(w, 4.6, -0.9);
                let hat = lane_at(w, 5.4, -3.3);
                hero_at(w, me, (hat - me).as_vec3(), 2.6, -0.2);
                do_soon(w, 3, |w| {
                    let (Some(h), Some(hat)) = (hero(w), crate::street::hats(w).first().copied())
                    else {
                        tracing::warn!("tour: no hat down to toss a coin in");
                        return;
                    };
                    if !crate::street::toss(w, h, hat) {
                        tracing::warn!("tour: no coin tossed");
                    }
                });
                do_soon(w, 5, |w| turn_camera(w, 1.1, 2.6, -0.2));
                do_soon(w, 22, |w| log_street(w, "481"));
            },
            frames: 24,
            check: None,
        },
        Step {
            name: "482_the_juggler",
            // A little after, Wat Saddler juggles before his own door across the lane, three
            // balls in a cascade, the crowd in the lane gasping.
            enter: |w| {
                close_menus(w);
                to_hour(w, 17.22);
                at_lane(w, [9.0, -1.6], [1.0, 5.6], 3.4, -0.12);
                street_folk_to(w, WAT, [10.0, 3.2], [10.0, 0.0]);
                do_soon(w, 3, let_the_street_go);
                do_soon(w, 150, |w| log_street(w, "482 half"));
                do_soon(w, 298, |w| log_street(w, "482"));
            },
            frames: 300,
            check: None,
        },
        Step {
            name: "483_the_cascade",
            // Closer: the balls in the air over his hands.
            enter: |w| {
                do_soon(w, 3, |w| turn_camera(w, 0.35, 2.4, -0.04));
                do_soon(w, 98, |w| log_street(w, "483"));
            },
            frames: 100,
            check: None,
        },
        Step {
            name: "484_the_dance_behind_the_shrine",
            // Round 57, the rest day's dance. Half past two of a dry rest day: the West End's
            // free folk come out to the dancing ground behind the shrine and dance the branle
            // hand in hand round the piper, the old and the shy standing round and clapping.
            enter: |w| {
                close_menus(w);
                // The shots run without the villagers (`--no-people`): bring in the West End's free
                // folk for the ring.
                for id in [
                    "garr", "hesse", "brannoc", "ilse", "corin", "mira", "cobb", "hild", "gerda",
                ] {
                    call(w, "game.people", json!({"spawn": id}));
                }
                crate::threaten::put_away(w);
                crate::reactions::cancel(w);
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "rpg.arms", json!({"out": false}));
                call(
                    w,
                    "weather.set",
                    json!({"preset": "clear", "transition_s": 0}),
                );
                to_weekday(w, 14.4, REST_DAY);
                let me = ground_at(w, 5.6, 6.2);
                let mid = ground_at(w, 0.0, 0.0);
                hero_at(w, me, (mid - me).as_vec3(), 4.6, -0.2);
                do_soon(w, 200, |w| log_dance(w, "484 a"));
                do_soon(w, 400, |w| log_dance(w, "484 b"));
                do_soon(w, 598, |w| log_dance(w, "484"));
            },
            frames: 600,
            check: None,
        },
        Step {
            name: "485_hand_in_hand",
            // Down among the onlookers on the far side: the ring steps double to the left,
            // single back, in to the middle and out, the shrine's stone beyond.
            enter: |w| {
                close_menus(w);
                hero_by_the_ring(w, [0.0, 1.0], 3.6, 2.8, -0.05);
                do_soon(w, 118, |w| log_dance(w, "485"));
            },
            frames: 120,
            check: None,
        },
        Step {
            name: "486_clap_along",
            // "Clap along": the hero stands in with the onlookers and claps the beat.
            enter: |w| {
                close_menus(w);
                hero_by_the_ring(w, [0.8, 0.6], 2.6, 3.0, -0.1);
                do_soon(w, 3, |w| join_the_dance(w, crate::dancing::Doing::Clap));
                do_soon(w, 5, |w| turn_camera(w, 0.95, 3.2, -0.1));
                do_soon(w, 98, |w| log_dance(w, "486"));
            },
            frames: 100,
            check: None,
        },
        Step {
            name: "487_play_along",
            // With a shepherd's pipe in the pack, "Play along on the pipe": a step in to the
            // ring's edge, the pipe at the lips, playing along with the piper.
            enter: |w| {
                close_menus(w);
                call(
                    w,
                    "rpg.give",
                    json!({"item": crate::dancing::PIPE, "count": 1}),
                );
                if let Some(h) = hero(w) {
                    crate::dancing::stop(w, h);
                }
                do_soon(w, 2, |w| join_the_dance(w, crate::dancing::Doing::Pipe));
                do_soon(w, 5, |w| turn_camera(w, 1.35, 2.2, -0.06));
                do_soon(w, 150, |w| log_dance(w, "487 half"));
                do_soon(w, 298, |w| log_dance(w, "487"));
            },
            frames: 300,
            check: None,
        },
        Step {
            name: "488_the_ring_turns",
            // Piping on while the ring creeps round to the left, from behind the hero.
            enter: |w| {
                do_soon(w, 3, |w| turn_camera(w, 0.35, 4.0, -0.18));
                do_soon(w, 280, |w| log_dance(w, "488 half"));
                do_soon(w, 558, |w| log_dance(w, "488"));
            },
            frames: 560,
            check: None,
        },
        Step {
            name: "489_well_piped",
            // The hero stops: "Well piped! Here, for your trouble." A chit pressed on them by
            // one of the onlookers.
            enter: |w| {
                if let Some(h) = hero(w) {
                    crate::dancing::stop(w, h);
                }
                do_soon(w, 3, |w| turn_camera(w, 1.0, 3.2, -0.1));
                do_soon(w, 46, |w| log_dance(w, "489"));
            },
            frames: 48,
            check: None,
        },
        Step {
            name: "490_the_chapel",
            // Round 58, the West End chapel. A quarter to nine of the next rest day: across the
            // empty dancing ground the new stone chapel, its bellcote over the porch, the
            // churchyard wall and the lychgate on the path in.
            enter: |w| {
                close_menus(w);
                // The shots run without the villagers (`--no-people`): Mother Agnet and some of
                // the West End's churchgoers.
                for id in [
                    "agnet", "garr", "hesse", "brannoc", "ilse", "corin", "mira", "orm", "hild",
                    "cobb",
                ] {
                    call(w, "game.people", json!({"spawn": id}));
                }
                if let Some(h) = hero(w) {
                    crate::dancing::stop(w, h);
                }
                crate::threaten::put_away(w);
                crate::reactions::cancel(w);
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "rpg.arms", json!({"out": false}));
                call(
                    w,
                    "weather.set",
                    json!({"preset": "clear", "transition_s": 0}),
                );
                to_weekday(w, 8.72, REST_DAY);
                let me = chapel_at(w, -3.0, 19.5);
                let look = chapel_at(w, 0.0, 3.0);
                hero_at(w, me, (look - me).as_vec3(), 5.0, 0.1);
                do_soon(w, 10, |w| log_chapel(w, "490"));
            },
            frames: 12,
            check: None,
        },
        Step {
            name: "491_the_bell",
            // The bell rings them in: it swings out through the bellcote with each toll, the
            // churchgoers come up the path through the lychgate, two leave a grave they were
            // tending, and Mother Agnet waits at the porch to greet them.
            enter: |w| {
                close_menus(w);
                let door = chapel_at(w, 0.0, 6.0);
                for (id, x, z) in [
                    ("garr", 0.3, 11.6),
                    ("hesse", -0.4, 12.3),
                    ("brannoc", 1.0, 13.4),
                    ("ilse", 1.6, 14.0),
                    ("corin", -0.9, 14.9),
                    ("mira", -0.2, 15.6),
                    ("orm", -6.1, 6.0),
                    ("hild", -5.3, 5.9),
                    ("cobb", 6.1, 3.2),
                ] {
                    let at = chapel_at(w, x, z);
                    if let Some(e) = person(w, id) {
                        put(w, e, at, door);
                    } else {
                        tracing::warn!("tour: no {id}");
                    }
                }
                if let Some(agnet) = person(w, "agnet") {
                    let at = chapel_at(w, 0.4, 7.6);
                    let out = chapel_at(w, 0.4, 12.0);
                    put(w, agnet, at, out);
                }
                clock_to(w, 8.76);
                let me = chapel_at(w, -2.6, 9.0);
                let look = chapel_at(w, 0.0, 5.0);
                hero_at(w, me, (look - me).as_vec3(), 4.2, 0.22);
                do_soon(w, 60, |w| log_chapel(w, "491 half"));
                do_soon(w, 108, |w| log_chapel(w, "491"));
            },
            frames: 110,
            check: None,
        },
        Step {
            name: "492_filing_in",
            // Inside, from beside the altar: the congregation files in from the bright doorway
            // down the aisle to the pews NPC AI lays out, a household together, the front rows
            // first; candles either side of the altar, the lanterns lit down the nave.
            enter: |w| {
                close_menus(w);
                clock_to(w, 9.0);
                let me = chapel_at(w, 2.9, -3.0);
                let look = chapel_at(w, 1.7, 5.5);
                hero_at(w, me, (look - me).as_vec3(), 1.8, -0.05);
                do_soon(w, 100, |w| log_chapel(w, "492 half"));
                do_soon(w, 198, |w| log_chapel(w, "492"));
            },
            frames: 200,
            check: None,
        },
        Step {
            name: "493_let_us_sing",
            // "Let us sing." The hymn: everyone stands in their pew, and the hero, who took the
            // free seat in the second row ("Take a seat in the pews"), stands with them.
            enter: |w| {
                close_menus(w);
                clock_to(w, 9.1);
                seat_them(w);
                let me = chapel_at(w, 0.0, -0.2);
                let look = chapel_at(w, 0.0, -4.0);
                hero_at(w, me, (look - me).as_vec3(), 2.8, -0.06);
                do_soon(w, 3, take_a_seat);
                do_soon(w, 6, |w| turn_camera(w, 0.5, 2.8, -0.06));
                do_soon(w, 118, |w| log_chapel(w, "493"));
            },
            frames: 120,
            check: None,
        },
        Step {
            name: "494_let_us_pray",
            // "Let us pray." The prayer: the congregation kneels in the pews, the hero too.
            enter: |w| {
                close_menus(w);
                clock_to(w, 9.3);
                do_soon(w, 3, |w| turn_camera(w, 1.35, 3.0, -0.15));
                do_soon(w, 78, |w| log_chapel(w, "494"));
            },
            frames: 80,
            check: None,
        },
        Step {
            name: "495_the_sermon",
            // The sermon: they sit, and Mother Agnet preaches from before the altar, her hands
            // telling it.
            enter: |w| {
                close_menus(w);
                clock_to(w, 9.45);
                do_soon(w, 3, |w| turn_camera(w, 0.25, 3.0, -0.08));
                do_soon(w, 118, |w| log_chapel(w, "495"));
            },
            frames: 120,
            check: None,
        },
        Step {
            name: "496_go_in_peace",
            // The last hymn sung, the blessing: "Go in peace."
            enter: |w| {
                close_menus(w);
                clock_to(w, 10.1);
                do_soon(w, 3, |w| turn_camera(w, -0.6, 3.4, -0.1));
                do_soon(w, 58, |w| log_chapel(w, "496"));
            },
            frames: 60,
            check: None,
        },
        Step {
            name: "497_out_of_the_church",
            // Out, the back rows first, through the lychgate to stand about outside in knots
            // and talk, as people do after church.
            enter: |w| {
                close_menus(w);
                clock_to(w, 10.16);
                if let Some(h) = hero(w) {
                    crate::chapel::stand(w, h);
                }
                let me = chapel_at(w, -3.5, 15.5);
                let look = chapel_at(w, 0.5, 9.0);
                hero_at(w, me, (look - me).as_vec3(), 4.6, 0.05);
                do_soon(w, 170, |w| log_chapel(w, "497 half"));
                do_soon(w, 338, |w| log_chapel(w, "497"));
            },
            frames: 340,
            check: None,
        },
        Step {
            name: "498_after_church",
            // Closer, from the dancing ground's side: a knot of neighbours, one talking at a
            // time, the chapel behind.
            enter: |w| {
                close_menus(w);
                let me = chapel_at(w, 2.6, 14.6);
                let look = chapel_at(w, -0.8, 11.4);
                hero_at(w, me, (look - me).as_vec3(), 3.0, -0.02);
                do_soon(w, 98, |w| log_chapel(w, "498"));
            },
            frames: 100,
            check: None,
        },
        Step {
            name: "499_the_churchyard",
            // The churchyard from its back corner: the old graves under their headstones and
            // crosses, the chapel's tall windows, the bellcote at the far end, the junipers.
            enter: |w| {
                close_menus(w);
                let me = chapel_at(w, -6.1, -3.4);
                let look = chapel_at(w, -3.6, 8.5);
                hero_at(w, me, (look - me).as_vec3(), 2.4, 0.25);
                do_soon(w, 10, |w| log_chapel(w, "499"));
            },
            frames: 12,
            check: None,
        },
        Step {
            name: "500_the_banns",
            // Round 59, a wedding at the West End chapel. The rest day's morning at Halfbell's
            // board: among the notices, the banns of Corwen the coppersmith and Lark Marsh,
            // and any who know cause why they may not be joined to tell Mother Agnet.
            enter: |w| {
                close_menus(w);
                if let Some(h) = hero(w) {
                    crate::dancing::stop(w, h);
                }
                crate::threaten::put_away(w);
                crate::reactions::cancel(w);
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "rpg.arms", json!({"out": false}));
                call(
                    w,
                    "weather.set",
                    json!({"preset": "clear", "transition_s": 0}),
                );
                // Fewer sheets, so the banns hang where the board's screen shows them.
                for id in [
                    "dunmore_hands",
                    "hollowfang_bounty",
                    "smugglers_bounty",
                    "barrow_bounty",
                    "grey_mare",
                ] {
                    call(w, "game.notice", json!({"id": id, "remove": true}));
                }
                to_weekday(w, 8.5, REST_DAY);
                at_place(
                    w,
                    crate::halfbell::HALFBELL,
                    [-17.6, 0.0, 4.9],
                    [1.0, 0.0, 0.45],
                    2.4,
                );
                do_soon(w, 6, |w| {
                    engine_ui::screens::hide_all(w, &["rpg_hud"], true);
                    if let Err(e) = crate::notices::open(w, crate::halfbell::HALFBELL_NAME) {
                        tracing::warn!("tour: notice board: {e}");
                    }
                });
            },
            frames: 40,
            check: Some(|w| log_wedding(w, "500")),
        },
        Step {
            name: "501_wedding_guests",
            // After dinner the same day, from the dancing ground: the couple and their
            // neighbours come up to the lychgate, Mother Agnet waiting on the path before the
            // porch.
            enter: |w| {
                close_menus(w);
                for id in [
                    "corwen", "lark", "agnet", "cobb", "fenwick", "harl", "garr", "hesse", "ilse",
                    "mira",
                ] {
                    call(w, "game.people", json!({"spawn": id}));
                }
                clock_to(w, 12.6);
                let me = chapel_at(w, 4.2, 17.8);
                let look = chapel_at(w, -0.2, 10.0);
                hero_at(w, me, (look - me).as_vec3(), 3.4, 0.06);
                // Set where they stand once they are all built (they would wander off while
                // the bodies are made), the clock at its usual pace meanwhile.
                hold(
                    w,
                    |w| {
                        let built = hero_built(w);
                        if built {
                            guests_arrive(w);
                        }
                        built
                    },
                    1500,
                    STEP_S,
                );
            },
            frames: 24,
            check: Some(|w| log_wedding(w, "501")),
        },
        Step {
            name: "502_the_vows",
            // The banns read and the day come: wed under the lychgate before the town, the
            // couple hand in hand facing each other, Mother Agnet behind them asking each in
            // turn, their households and neighbours in a half ring.
            enter: |w| {
                close_menus(w);
                if !crate::wedding::wed_now(w) {
                    tracing::warn!("tour: the couple aren't in the world to be wed");
                }
                let me = chapel_at(w, 1.3, 15.6);
                let look = chapel_at(w, 0.0, 9.6);
                hero_at(w, me, (look - me).as_vec3(), 2.2, 0.28);
                hold(
                    w,
                    |w| {
                        if crate::wedding::part(w)
                            .is_some_and(|p| p.0 == crate::wedding::Part::Gathering)
                        {
                            into_places(w);
                        }
                        crate::wedding::reached(w, crate::wedding::Part::Vows, 4.0)
                    },
                    400,
                    FAST_S,
                );
            },
            frames: 20,
            check: Some(|w| log_wedding(w, "502")),
        },
        Step {
            name: "503_the_ring",
            // Over Mother Agnet's shoulder from the churchyard: the ring given, Corwen's hand to
            // Lark's between them under the lychgate, the guests beyond.
            enter: |w| {
                close_menus(w);
                let me = chapel_at(w, 1.3, 8.4);
                let look = chapel_at(w, -0.2, 10.4);
                hero_at(w, me, (look - me).as_vec3(), 1.2, 0.12);
                hold(
                    w,
                    |w| crate::wedding::reached(w, crate::wedding::Part::Vows, 20.6),
                    200,
                    FAST_S,
                );
            },
            frames: 20,
            check: Some(|w| log_wedding(w, "503")),
        },
        Step {
            name: "504_hurrah",
            // Blessed: from the green beside the churchyard wall, the guests cheering the couple
            // with their fists up, the bell swinging high in the bellcote for the peal.
            enter: |w| {
                close_menus(w);
                let me = chapel_at(w, 4.6, 12.2);
                let look = chapel_at(w, -0.6, 10.6);
                hero_at(w, me, (look - me).as_vec3(), 2.0, 0.08);
                hold(
                    w,
                    |w| crate::wedding::reached(w, crate::wedding::Part::Vows, 25.9),
                    100,
                    FAST_S,
                );
            },
            frames: 20,
            check: Some(|w| log_wedding(w, "504")),
        },
        Step {
            name: "505_under_the_grain",
            // They walk out between two rows of guests and the grain flies over them, the
            // hero's handful with the rest, the bell still pealing over the chapel.
            enter: |w| {
                close_menus(w);
                if let Some(u) = crate::wedding::current(w) {
                    let (p, d) = u.way.at(6.4);
                    let me = p + DVec3::new(-d.z, 0.0, d.x) * 2.0;
                    let (look, _) = u.way.at(1.0);
                    hero_at(w, me, (look - me).as_vec3(), 2.4, -0.1);
                }
                hold(
                    w,
                    |w| {
                        // The hero's handful as the hold ends: the shot a second on, the grain
                        // just out of the hand among the guests'.
                        let due = crate::wedding::reached(w, crate::wedding::Part::Walking, 11.0);
                        if due
                            && crate::wedding::handfuls(w) == 0
                            && let Some(h) = hero(w)
                            && !crate::wedding::throw_grain(w, h)
                        {
                            tracing::warn!("tour: couldn't throw the grain");
                        }
                        due
                    },
                    200,
                    FAST_S,
                );
            },
            frames: 20,
            check: Some(|w| log_wedding(w, "505")),
        },
        Step {
            name: "506_their_health",
            // On the green they turn to their guests, who stand round and drink their health,
            // the hero's tankard up with theirs.
            enter: |w| {
                close_menus(w);
                if let Some(u) = crate::wedding::current(w) {
                    let (end, d) = u.way.at(1.0e6);
                    let side = DVec3::new(-d.z, 0.0, d.x);
                    // In the ring's gap on the couple's left (the guests stand round the rest).
                    let me = end - d * 1.8 - side * 3.1;
                    hero_at(w, me, (end - me).as_vec3(), 2.0, 0.15);
                }
                hold(
                    w,
                    |w| {
                        // With the couple's toast (3 s into the feast): the tankards up
                        // together a second and a half on.
                        let due = crate::wedding::reached(w, crate::wedding::Part::Feast, 3.0);
                        if due
                            && !crate::wedding::toasted(w)
                            && let Some(h) = hero(w)
                            && !crate::wedding::toast(w, h)
                        {
                            tracing::warn!("tour: couldn't drink to the couple");
                        }
                        due
                    },
                    200,
                    FAST_S,
                );
            },
            frames: 30,
            check: Some(|w| log_wedding(w, "506")),
        },
        Step {
            name: "507_the_feast",
            // Wide and high from beside the lychgate: the grain strewn along the way out, the
            // wedding feast round the couple on the green, the West End beyond.
            enter: |w| {
                close_menus(w);
                let me = chapel_at(w, 2.0, 11.6);
                let look = chapel_at(w, 0.0, 16.4);
                hero_at(w, me, (look - me).as_vec3(), 3.0, 0.35);
                hold(
                    w,
                    |w| crate::wedding::reached(w, crate::wedding::Part::Feast, 11.0),
                    100,
                    FAST_S,
                );
            },
            frames: 20,
            check: Some(|w| log_wedding(w, "507")),
        },
        Step {
            name: "508_grain_on_the_path",
            // Looking down the path from the porch: the grain lying where it fell under the
            // lychgate and out along the way, the feast beyond.
            enter: |w| {
                close_menus(w);
                let me = chapel_at(w, 1.6, 8.8);
                let look = chapel_at(w, -0.3, 12.0);
                hero_at(w, me, (look - me).as_vec3(), 1.4, 0.55);
            },
            frames: 12,
            check: Some(|w| log_wedding(w, "508")),
        },
        Step {
            name: "510_fire_on_the_green",
            // Round 60, evenings round the fire. The wedding day's dusk on the green between
            // the dancing ground and the churchyard wall: the new fire pit lit, and the West
            // End's folk with nothing to do come out and sit round it on the ground.
            enter: |w| {
                close_menus(w);
                if let Some(h) = hero(w) {
                    crate::dancing::stop(w, h);
                }
                crate::threaten::put_away(w);
                crate::reactions::cancel(w);
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "rpg.arms", json!({"out": false}));
                call(
                    w,
                    "weather.set",
                    json!({"preset": "clear", "transition_s": 0}),
                );
                // The shots run without the villagers (`--no-people`): those out and about of
                // an evening.
                for id in [
                    "hesse", "brannoc", "ilse", "mira", "lark", "ama", "hild", "wat", "merrit",
                    "gerda", "bee", "una",
                ] {
                    call(w, "game.people", json!({"spawn": id}));
                }
                // Everyone near goes over (NPC AI's odds otherwise: some, now and then).
                if let Some(mut c) = w.get_resource_mut::<engine_npc::cold::Cold>() {
                    c.warm_in_100 = Some(100);
                }
                to_weekday(w, 19.6, REST_DAY);
                let me = fire_at(w, 2.2, -6.6);
                let look = fire_at(w, 0.0, 0.0);
                hero_at(w, me, (look - me).as_vec3(), 3.0, 0.12);
                hold(w, |w| by_the_fire(w) >= 4, 900, FAST_S);
            },
            frames: 24,
            check: Some(|w| log_fire(w, "510")),
        },
        Step {
            name: "511_round_the_fire",
            // From the churchyard side across the flames: sat on the ground round the ring of
            // stones, cross-legged, knees up or leant back, the lit windows of the lane behind.
            enter: |w| {
                close_menus(w);
                let me = fire_at(w, -0.6, 3.4);
                let look = fire_at(w, 0.0, 0.0);
                hero_at(w, me, (look - me).as_vec3(), 2.4, 0.18);
            },
            frames: 20,
            check: Some(|w| log_fire(w, "511")),
        },
        Step {
            name: "512_sit_by_the_fire",
            // "Sit by the fire": the hero lets themself down on the grass a little behind the
            // ring, between two of the town, and leans back on their hands.
            enter: |w| {
                close_menus(w);
                sit_by_the_fire(w, [0.6, 3.0], 2.2, 0.16);
                do_soon(w, 68, |w| log_fire(w, "512"));
            },
            frames: 70,
            check: None,
        },
        Step {
            name: "513_warm_your_hands",
            // "Warm your hands": both palms held out to the flames, from the side.
            enter: |w| {
                do_soon(w, 1, |w| {
                    if let Some(h) = hero(w)
                        && !crate::firepit::warm(w, h)
                    {
                        tracing::warn!("tour: couldn't warm the hands at the fire");
                    }
                });
                do_soon(w, 3, |w| turn_camera(w, 1.15, 2.0, 0.06));
            },
            frames: 34,
            check: Some(|w| log_fire(w, "513")),
        },
        Step {
            name: "514_firelight",
            // From over the fire: the hero leant back among the West End's folk in the
            // firelight, the churchyard wall and the chapel dark behind.
            enter: |w| {
                do_soon(w, 3, |w| turn_camera(w, 2.75, 3.8, 0.32));
            },
            frames: 30,
            check: Some(|w| log_fire(w, "514")),
        },
        Step {
            name: "515_join_the_dance",
            // The next rest day's afternoon at the dancing ground: "Join the dance", and the
            // hero is in the ring, NPC AI's guest, on a place by where they stood.
            enter: |w| {
                close_menus(w);
                crate::firepit::up_at_once(w);
                if let Some(mut c) = w.get_resource_mut::<engine_npc::cold::Cold>() {
                    c.warm_in_100 = None;
                }
                for id in [
                    "garr", "hesse", "brannoc", "ilse", "corin", "mira", "cobb", "hild", "gerda",
                ] {
                    call(w, "game.people", json!({"spawn": id}));
                }
                call(
                    w,
                    "weather.set",
                    json!({"preset": "clear", "transition_s": 0}),
                );
                to_weekday(w, 14.4, REST_DAY);
                let me = ground_at(w, 3.6, 4.2);
                let mid = ground_at(w, 0.0, 0.0);
                hero_at(w, me, (mid - me).as_vec3(), 3.0, 0.05);
                // Once the ring has formed: up to it and in.
                hold(
                    w,
                    |w| {
                        let formed = crate::dancing::rings(w)
                            .first()
                            .is_some_and(|r| r.dancers >= 6);
                        if formed {
                            hero_by_the_ring(w, [0.8, 0.6], 1.6, 2.8, 0.04);
                            join_the_dance(w, crate::dancing::Doing::Dance);
                        }
                        formed
                    },
                    900,
                    FAST_S,
                );
            },
            frames: 60,
            check: Some(|w| log_dance(w, "515")),
        },
        Step {
            name: "516_hand_in_hand",
            // From outside the ring: the hero hand in hand with the neighbours either side,
            // stepping round with the branle.
            enter: |w| {
                do_soon(w, 3, |w| turn_camera(w, 1.3, 3.2, 0.1));
            },
            frames: 40,
            check: Some(|w| log_dance(w, "516")),
        },
        Step {
            name: "520_cook_out",
            // Round 61, suppers out of doors. A mild working evening on the West End lane just
            // after six: one of each household out at the new cook stand by the door, stirring
            // the pot, the firebox glowing.
            enter: |w| {
                close_menus(w);
                crate::firepit::up_at_once(w);
                if let Some(h) = hero(w) {
                    crate::dancing::stop(w, h);
                }
                crate::threaten::put_away(w);
                crate::reactions::cancel(w);
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "rpg.arms", json!({"out": false}));
                call(
                    w,
                    "weather.set",
                    json!({"preset": "clear", "transition_s": 0}),
                );
                // A mild evening (NPC AI cooks out only when it is).
                call(
                    w,
                    "weather.tune",
                    json!({"temperature_c": 17.0, "wind_speed_m_s": 1.5}),
                );
                // The shots run without the villagers (`--no-people`): the households along
                // the lane.
                for id in [
                    "aldous", "merrit", "bryn", "hild", "orm", "wat", "garr", "hesse", "corin",
                    "mira", "pell", "cobb", "lark", "gerda", "bee", "ama",
                ] {
                    call(w, "game.people", json!({"spawn": id}));
                }
                // Every household cooks out tonight (NPC AI's odds otherwise: most).
                if let Some(mut c) = w.get_resource_mut::<engine_npc::street::Cookouts>() {
                    c.cook_in_100 = Some(100);
                }
                to_weekday(w, 17.95, 2);
                let me = lane_pt(w, 0.0, 0.0);
                let look = lane_pt(w, -9.0, 5.0);
                hero_at(w, me, (look - me).as_vec3(), 3.0, 0.1);
                hold(w, |w| by_the_cook(w, 3.2, 1.6, 2.6, 0.12), 900, FAST_S);
            },
            frames: 20,
            check: Some(|w| log_supper(w, "520")),
        },
        Step {
            name: "521_at_the_pot",
            // Closer: the cook at the stand stirring the pottage, the embers through the fire
            // door, the flue up the wall and the bench under the window beside.
            enter: |w| {
                close_menus(w);
                by_the_cook(w, 1.9, -1.1, 1.7, 0.04);
            },
            frames: 24,
            check: Some(|w| log_supper(w, "521")),
        },
        Step {
            name: "522_supper_laid",
            // The pots off, the trestle tables laid before the doors, and the households out
            // and sat down to their supper on the benches, from the lane.
            enter: |w| {
                close_menus(w);
                hold(
                    w,
                    |w| suppers_eating(w) >= 2 && by_a_supper(w, 3.4, 1.7, 2.4, 0.16),
                    900,
                    FAST_S,
                );
            },
            frames: 30,
            check: Some(|w| log_supper(w, "522")),
        },
        Step {
            name: "523_sit_down_to_supper",
            // "Sit down to supper with …": the hero on the bench at the family's free place,
            // bidden welcome, a bowl of pottage and a tankard set before them.
            enter: |w| {
                close_menus(w);
                sit_at_supper(w, 2.4, 0.18);
                do_soon(w, 5, |w| {
                    let t = lane_side(w);
                    turn_camera(w, t + 0.75, 2.3, 0.2);
                });
            },
            frames: 50,
            check: Some(|w| log_supper(w, "523")),
        },
        Step {
            name: "524_eat_the_pottage",
            // "Eat the pottage", from across the table: spoonfuls with the family either side.
            enter: |w| {
                do_soon(w, 2, |w| {
                    if let Some(h) = hero(w)
                        && !crate::dining::eat(w, h)
                    {
                        tracing::warn!("tour: couldn't eat at the supper table");
                    }
                });
                do_soon(w, 4, |w| turn_camera(w, 2.8, 1.9, 0.16));
            },
            frames: 60,
            check: Some(|w| log_supper(w, "524")),
        },
        Step {
            name: "525_supper_on_the_lane",
            // From above the lane: the West End at its supper, a table before the doors.
            enter: |w| {
                do_soon(w, 3, |w| {
                    let t = lane_side(w);
                    turn_camera(w, t + 0.5, 6.5, 0.42);
                });
            },
            frames: 24,
            check: Some(|w| log_supper(w, "525")),
        },
        Step {
            name: "526_up_from_supper",
            // Up from the bench again with a nod to the family, the table going on behind.
            enter: |w| {
                do_soon(w, 1, |w| {
                    if let Some(h) = hero(w) {
                        crate::dining::get_up(w, h);
                    }
                });
                do_soon(w, 3, |w| {
                    let t = lane_side(w);
                    turn_camera(w, t + 0.9, 3.0, 0.14);
                });
            },
            frames: 40,
            check: Some(|w| {
                log_supper(w, "526");
                // The weather and the households' odds handed back.
                call(
                    w,
                    "weather.tune",
                    json!({"temperature_c": null, "wind_speed_m_s": null}),
                );
                if let Some(mut c) = w.get_resource_mut::<engine_npc::street::Cookouts>() {
                    c.cook_in_100 = None;
                }
            }),
        },
        Step {
            name: "530_plot_by_the_road",
            // Round 62, a house raising. A fair working morning just before eight: the new
            // building plot past the bakery by the east road, its sills down on their stone
            // pads and the timbers for the frame stacked beside, the hewing log at the back.
            enter: |w| {
                close_menus(w);
                if let Some(h) = hero(w) {
                    crate::dancing::stop(w, h);
                }
                crate::threaten::put_away(w);
                crate::reactions::cancel(w);
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "rpg.arms", json!({"out": false}));
                call(
                    w,
                    "weather.set",
                    json!({"preset": "clear", "transition_s": 0}),
                );
                // The tour's earlier days may have raised it already: bare again.
                if !crate::raising::unbuild(w) {
                    tracing::warn!("tour: a raising already under way");
                }
                // The hero has been by (a raising waits for that), so it's this morning's.
                w.resource_mut::<crate::raising::Raised>().seen = Some(0);
                // The shots run without the villagers (`--no-people`): the households along
                // the lane, and the carpenter to lead.
                for id in [
                    "corin", "mira", "pell", "cobb", "lark", "fenwick", "corwen", "rolf", "ama",
                    "hild", "orm", "wat", "garr", "hesse", "aldous", "merrit", "gerda", "bee",
                ] {
                    call(w, "game.people", json!({"spawn": id}));
                }
                to_weekday(w, 7.8, 2);
                by_the_plot(w, [-5.0, 9.0], [1.0, 0.6, 0.0], 3.4, 0.18);
                hold(
                    w,
                    |w| {
                        crate::raising::bare(w)
                            && w.get_resource::<engine::world::GameClock>()
                                .is_some_and(|c| (7.85..8.0).contains(&c.hour()))
                    },
                    900,
                    FAST_S,
                );
            },
            frames: 20,
            check: Some(|w| log_raising(w, "530")),
        },
        Step {
            name: "531_shouldering_timbers",
            // Eight o'clock: the carpenter calls the neighbours to it, and they carry the posts
            // and tie beams from the stack in teams on their shoulders, laying each bent out
            // flat on the sills.
            enter: |w| {
                close_menus(w);
                by_the_plot(w, [-6.5, 3.0], [2.5, 1.2, 0.5], 3.0, 0.12);
                hold(
                    w,
                    |w| {
                        let walking = w
                            .get_resource::<engine_npc::raising::Raising>()
                            .and_then(|r| r.runs.first())
                            .is_some_and(|r| {
                                r.carries
                                    .iter()
                                    .any(|c| matches!(c.step, engine_npc::raising::CarryStep::Walk))
                            });
                        walking && raising_now(w).is_some_and(|(_, _, carries)| carries >= 2)
                    },
                    900,
                    FAST_S,
                );
            },
            frames: 24,
            check: Some(|w| log_raising(w, "531")),
        },
        Step {
            name: "532_first_bent_rising",
            // The first bent going up: the crew under it shoving with pike poles at each
            // "Heave!", two on the ropes from the far side hauling hand over hand.
            enter: |w| {
                close_menus(w);
                by_the_plot(w, [-8.0, -1.5], [0.0, 1.6, -2.4], 3.2, 0.1);
                hold(
                    w,
                    |w| {
                        raising_now(w).is_some_and(|(p, heaves, _)| {
                            p == engine_npc::raising::Phase::Heave(0) && heaves >= 4
                        })
                    },
                    1500,
                    FAST_S,
                );
            },
            frames: 20,
            check: Some(|w| log_raising(w, "532")),
        },
        Step {
            name: "533_take_a_rope",
            // "Take a rope" at the second bent: the hero on a rope with the haulers on the far
            // side, hauling with them through the heaves as it comes up.
            enter: |w| {
                close_menus(w);
                hold(w, on_the_rope, 1500, FAST_S);
            },
            frames: 30,
            check: Some(|w| log_raising(w, "533")),
        },
        Step {
            name: "534_two_bents_up",
            // It stands: the hero lets go, thanked by the carpenter, and two bents stand
            // pegged on the sills while the third is laid out.
            enter: |w| {
                close_menus(w);
                hold(
                    w,
                    |w| {
                        let thanked = !w.contains_resource::<crate::raising::OnRope>()
                            && w.resource::<crate::raising::Raised>().hands >= 1;
                        if thanked {
                            by_the_plot(w, [-8.0, 1.0], [0.0, 2.0, -1.2], 4.2, 0.16);
                        }
                        thanked
                    },
                    900,
                    FAST_S,
                );
            },
            frames: 24,
            check: Some(|w| log_raising(w, "534")),
        },
        Step {
            name: "535_topping_out",
            // Topped out: the wall plates and the ridge on, the green bough with its ribbons
            // fixed at the front gable, and a cheer.
            enter: |w| {
                close_menus(w);
                by_the_plot(w, [-3.5, 9.5], [0.0, 3.2, 2.4], 3.6, 0.04);
                hold(
                    w,
                    |w| {
                        raising_now(w).is_some_and(|(p, _, _)| p == engine_npc::raising::Phase::Top)
                    },
                    2400,
                    FAST_S,
                );
            },
            frames: 40,
            check: Some(|w| log_raising(w, "535")),
        },
        Step {
            name: "536_the_frame_stands",
            // The frame standing by the road before noon, the neighbours at their ale in knots
            // round it, from the road.
            enter: |w| {
                close_menus(w);
                by_the_plot(w, [-9.0, 11.0], [0.0, 2.2, 0.0], 5.0, 0.2);
                hold(
                    w,
                    |w| {
                        raising_now(w).is_some_and(|(p, _, _)| p == engine_npc::raising::Phase::Ale)
                    },
                    900,
                    FAST_S,
                );
            },
            frames: 30,
            check: Some(|w| log_raising(w, "536")),
        },
        Step {
            name: "540_asleep_in_the_porch",
            // Round 63, a beggar at the chapel door. Before dawn on the rest day: Abel Moss,
            // the West End's beggar, asleep on the porch's stone bench under its lantern, his
            // bundle under his head.
            enter: |w| {
                close_menus(w);
                if let Some(h) = hero(w) {
                    crate::dancing::stop(w, h);
                }
                crate::threaten::put_away(w);
                crate::reactions::cancel(w);
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "rpg.arms", json!({"out": false}));
                call(
                    w,
                    "weather.set",
                    json!({"preset": "clear", "transition_s": 0}),
                );
                to_weekday(w, 5.9, REST_DAY);
                if let Some(a) = abel(w) {
                    let bed = chapel_at(w, crate::alms::BED[0], crate::alms::BED[1]);
                    let out = chapel_at(w, crate::alms::BED[0], 12.0);
                    put(w, a, bed, out);
                } else {
                    tracing::warn!("tour: no beggar");
                }
                let me = chapel_at(w, -0.9, 10.4);
                let look = chapel_at(w, 0.86, 7.1) + DVec3::Y * 0.55;
                hero_at(w, me, (look - me).as_vec3(), 2.6, 0.12);
                hold(w, |w| abel_does(w, "sleep"), 600, FAST_S);
            },
            frames: 50,
            check: Some(|w| log_alms(w, "540")),
        },
        Step {
            name: "541_down_by_the_door",
            // Past eight: he has taken his rag and his wooden bowl out beside the porch and sits
            // on the ground with his back to the wall, facing down the churchyard path.
            enter: |w| {
                close_menus(w);
                clock_to(w, 8.3);
                asked_today(w, true);
                let me = chapel_at(w, 1.4, 11.4);
                let look = chapel_at(w, -1.9, 7.2) + DVec3::Y * 0.5;
                hero_at(w, me, (look - me).as_vec3(), 3.4, 0.16);
                hold(w, |w| crate::alms::sat(w).is_some(), 900, FAST_S);
            },
            frames: 30,
            check: Some(|w| log_alms(w, "541")),
        },
        Step {
            name: "542_a_coin_in_the_bowl",
            // The bell rings them in: the churchgoers come up the path to the service, and he
            // asks each as they pass; one steps over to his bowl and tosses a coin in.
            enter: |w| {
                close_menus(w);
                if let Some(mut a) = w.get_resource_mut::<engine_npc::alms::Alms>() {
                    a.give_in_100 = Some(100);
                }
                for id in ["garr", "hesse", "corin", "mira"] {
                    call(w, "game.people", json!({"spawn": id}));
                }
                let door = chapel_at(w, 0.0, 6.0);
                for (id, x, z) in [
                    ("garr", 0.3, 12.6),
                    ("hesse", -0.4, 13.4),
                    ("corin", 0.5, 14.6),
                    ("mira", -0.2, 15.4),
                ] {
                    let at = chapel_at(w, x, z);
                    if let Some(e) = person(w, id) {
                        put(w, e, at, door);
                    } else {
                        tracing::warn!("tour: no {id}");
                    }
                }
                clock_to(w, 8.76);
                asked_today(w, true);
                let me = chapel_at(w, -4.2, 9.6);
                let look = chapel_at(w, -1.4, 7.4) + DVec3::Y * 0.6;
                hero_at(w, me, (look - me).as_vec3(), 3.0, 0.14);
                hold(
                    w,
                    |w| {
                        w.get_resource::<engine_npc::alms::Alms>()
                            .and_then(|a| a.beggars.first())
                            .is_some_and(|b| b.giver.is_some_and(|g| g.at_bowl.is_some()))
                    },
                    900,
                    FAST_S,
                );
            },
            frames: 12,
            check: Some(|w| log_alms(w, "542")),
        },
        Step {
            name: "543_asked_for_a_chit",
            // The hero comes up the path to him: he holds up his cupped hands. "Spare a chit,
            // friend?"
            enter: |w| {
                close_menus(w);
                asked_today(w, false);
                if let Some(h) = hero(w)
                    && let Some(mut b) = w.get_mut::<engine_rpg::Belongings>(h)
                    && b.chits < 5
                {
                    b.chits += 5;
                    b.dirty = true;
                }
                let me = chapel_at(w, -1.2, 9.9);
                let look = chapel_at(w, -1.9, 6.85) + DVec3::Y * 0.5;
                hero_at(w, me, (look - me).as_vec3(), 2.4, 0.18);
                hold(
                    w,
                    |w| !w.resource::<crate::alms::Asked>().by.is_empty(),
                    300,
                    FAST_S,
                );
            },
            frames: 22,
            check: Some(|w| log_alms(w, "543")),
        },
        Step {
            name: "544_a_chit_in_the_bowl",
            // "Give a chit": the hero stands before his bowl and tosses one in.
            enter: |w| {
                close_menus(w);
                let me = chapel_at(w, -1.6, 8.6);
                let look = chapel_at(w, -1.9, 6.85);
                hero_at(w, me, (look - me).as_vec3(), 2.6, 0.18);
                hold(
                    w,
                    |w| {
                        w.contains_resource::<crate::alms::Tossing>()
                            || hero(w).is_some_and(|h| crate::alms::give(w, h))
                    },
                    300,
                    FAST_S,
                );
                do_soon(w, 2, |w| turn_camera(w, 1.25, 2.6, 0.2));
            },
            frames: 12,
            check: Some(|w| log_alms(w, "544")),
        },
        Step {
            name: "545_bless_you",
            // The coin in, he nods and blesses the hero with a hand to his chest; the first gift
            // of the day leaves them blessed.
            enter: |w| {
                close_menus(w);
                turn_camera(w, 0.45, 2.2, 0.12);
            },
            frames: 30,
            check: Some(|w| log_alms(w, "545")),
        },
        Step {
            name: "546_in_at_dusk",
            // Dusk: the day's begging over, he has taken his rag and bowl in and sits on the
            // porch bench under the lit lantern.
            enter: |w| {
                close_menus(w);
                if let Some(mut a) = w.get_resource_mut::<engine_npc::alms::Alms>() {
                    a.give_in_100 = None;
                }
                clock_to(w, 19.95);
                let me = chapel_at(w, -0.9, 10.4);
                let look = chapel_at(w, -0.5, 7.15) + DVec3::Y * 0.7;
                hero_at(w, me, (look - me).as_vec3(), 3.0, 0.1);
                hold(
                    w,
                    |w| crate::alms::sat(w).is_none() && abel_does(w, "sit"),
                    900,
                    FAST_S,
                );
            },
            frames: 30,
            check: Some(|w| log_alms(w, "546")),
        },
        Step {
            name: "550_strollers_in_the_square",
            // Round 64, street players on the market square. Half past nine on a working day:
            // townsfolk stroll the square in twos and threes, stop at the stalls, and the two
            // players who lodge at the tavern sit on the benches on its south side.
            enter: |w| {
                close_menus(w);
                if let Some(h) = hero(w) {
                    crate::dancing::stop(w, h);
                }
                crate::threaten::put_away(w);
                crate::reactions::cancel(w);
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "rpg.arms", json!({"out": false}));
                call(
                    w,
                    "weather.set",
                    json!({"preset": "clear", "transition_s": 0}),
                );
                to_weekday(w, 9.55, 2);
                crate::busking::fill(w);
                let middle = market_at(w, 0.0, 0.0);
                for (e, (a, r)) in players(w).into_iter().zip(crate::busking::BENCHES) {
                    let seat = market_at(w, a, r - 0.38);
                    put(w, e, seat, middle);
                }
                let me = market_at(w, 10.0, 21.0);
                let look = market_at(w, 105.0, 11.0) + DVec3::Y * 1.0;
                hero_at(w, me, (look - me).as_vec3(), 3.2, 0.1);
                hold(
                    w,
                    |w| strollers(w) >= 10 && players_sit(w) >= 1,
                    600,
                    FAST_S,
                );
            },
            frames: 40,
            check: Some(|w| log_busking(w, "550")),
        },
        Step {
            name: "551_roll_up",
            // Ten o'clock: Wyn the juggler walks to his pitch, sets his hat down before it and
            // calls the passers-by. "Roll up! Roll up!"
            enter: |w| {
                close_menus(w);
                clock_to(w, 9.99);
                let (at, out) = pitch_of(w, 0);
                let side = DVec3::new(-out.z, 0.0, out.x);
                let me = at + out * 7.0 + side * 3.0;
                let look = at + DVec3::Y * 1.3;
                hero_at(w, me, (look - me).as_vec3(), 2.8, 0.1);
                hold(
                    w,
                    |w| {
                        show_of(w, engine_npc::busker::Act::Juggling).is_some_and(|s| {
                            matches!(
                                s.stage,
                                engine_npc::busker::Stage::Calling { .. }
                                    | engine_npc::busker::Stage::Playing { .. }
                            )
                        })
                    },
                    900,
                    FAST_S,
                );
            },
            frames: 24,
            check: Some(|w| log_busking(w, "551")),
        },
        Step {
            name: "552_three_balls_up",
            // He keeps three balls going; the strollers stop in a loose ring and gasp.
            enter: |w| {
                close_menus(w);
                let (at, out) = pitch_of(w, 0);
                let side = DVec3::new(-out.z, 0.0, out.x);
                let me = at + out * 6.6 - side * 1.6;
                let look = at + DVec3::Y * 1.6;
                hero_at(w, me, (look - me).as_vec3(), 2.4, 0.08);
                hold(
                    w,
                    |w| playing_for(w, engine_npc::busker::Act::Juggling) >= 25.0,
                    900,
                    FAST_S,
                );
            },
            frames: 30,
            check: Some(|w| log_busking(w, "552")),
        },
        Step {
            name: "553_the_puppet_booth",
            // Before eleven: Yeva's striped booth at the other pitch; she has laid her hat and
            // gone in, and her glove puppets play over the playboard to the children and the
            // strollers standing round.
            enter: |w| {
                close_menus(w);
                clock_to(w, 10.69);
                let (at, out) = pitch_of(w, 1);
                let side = DVec3::new(-out.z, 0.0, out.x);
                let me = at + out * 7.2 + side * 2.6;
                let look = at + DVec3::Y * 1.7;
                hero_at(w, me, (look - me).as_vec3(), 2.8, 0.08);
                hold(
                    w,
                    |w| playing_for(w, engine_npc::busker::Act::Puppets) >= 20.0,
                    1500,
                    FAST_S,
                );
            },
            frames: 30,
            check: Some(|w| log_busking(w, "553")),
        },
        Step {
            name: "554_clapping_at_the_bow",
            // The hero stands in the ring; at the end Yeva comes out and bows, and they clap with
            // the crowd.
            enter: |w| {
                close_menus(w);
                let (at, out) = pitch_of(w, 1);
                let (s, c) = 0.9f64.sin_cos();
                let off = DVec3::new(out.x * c - out.z * s, 0.0, out.x * s + out.z * c);
                let middle = at + out * 0.5;
                let me = middle + off * 4.6;
                hero_at(w, me, (middle - me).as_vec3(), 3.0, 0.12);
                hold(
                    w,
                    |w| show_of(w, engine_npc::busker::Act::Puppets).is_some_and(|s| s.bowing()),
                    900,
                    FAST_S,
                );
                turn_camera(w, 1.1, 3.2, 0.1);
            },
            frames: 30,
            check: Some(|w| log_busking(w, "554")),
        },
        Step {
            name: "555_a_chit_in_the_hat",
            // "Toss a coin in the hat": the hero steps up to it and tosses a chit in. "Thank ye
            // kindly!"
            enter: |w| {
                close_menus(w);
                if let Some(h) = hero(w)
                    && let Some(mut b) = w.get_mut::<engine_rpg::Belongings>(h)
                    && b.chits < 5
                {
                    b.chits += 5;
                    b.dirty = true;
                }
                if let Some(s) = show_of(w, engine_npc::busker::Act::Puppets) {
                    let me = s.hat() + s.pitch.facing * 1.6;
                    hero_at(w, me, (s.hat() - me).as_vec3(), 2.6, 0.18);
                }
                hold(
                    w,
                    |w| {
                        crate::street::at_it(w)
                            || hero(w).is_some_and(|h| {
                                let puppets = show_of(w, engine_npc::busker::Act::Puppets);
                                crate::street::hats(w)
                                    .into_iter()
                                    .find(|x| {
                                        puppets.as_ref().is_some_and(|s| s.player == x.player)
                                    })
                                    .is_some_and(|hat| crate::street::toss(w, h, hat))
                            })
                    },
                    300,
                    FAST_S,
                );
                do_soon(w, 2, |w| turn_camera(w, 1.25, 2.6, 0.2));
            },
            frames: 14,
            check: Some(|w| log_busking(w, "555")),
        },
        Step {
            name: "556_between_sets",
            // Past noon: between his sets Wyn sits on the bench in the sun and watches the
            // square.
            enter: |w| {
                close_menus(w);
                clock_to(w, 12.3);
                let (a, r) = crate::busking::BENCHES[0];
                let seat = market_at(w, a, r - 0.38);
                let middle = market_at(w, 0.0, 0.0);
                if let Some(&e) = players(w).first() {
                    put(w, e, seat, middle);
                }
                let me = market_at(w, a + 14.0, r - 4.2);
                let look = market_at(w, a, r) + DVec3::Y * 0.8;
                hero_at(w, me, (look - me).as_vec3(), 2.6, 0.08);
                hold(w, |w| players_sit(w) >= 1, 900, FAST_S);
            },
            frames: 30,
            check: Some(|w| log_busking(w, "556")),
        },
        Step {
            name: "560_a_tinker_by_the_oak",
            // Round 65, the cutpurse. Before ten on a working day: Col Fenner, who calls himself
            // a tinker, leans on the planter of the oak at the square's south-east corner and
            // watches the strollers.
            enter: |w| {
                close_menus(w);
                if let Some(h) = hero(w) {
                    crate::dancing::stop(w, h);
                }
                crate::reactions::cancel(w);
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "rpg.arms", json!({"out": false}));
                to_weekday(w, 9.5, 2);
                call(
                    w,
                    "weather.set",
                    json!({"preset": "clear", "transition_s": 0}),
                );
                crate::busking::fill(w);
                players(w);
                if let Some(mut c) = w.get_resource_mut::<engine_npc::cutpurse::Cutpurses>() {
                    c.felt_in_100 = Some(0);
                }
                let (a, r) = crate::cutpurse::LEAN;
                let lean = market_at(w, a, r);
                let middle = market_at(w, 0.0, 0.0);
                if let Some(c) = col(w) {
                    put(w, c, lean, middle);
                }
                let me = market_at(w, a + 22.0, r - 6.0);
                let look = lean + DVec3::Y * 1.2;
                hero_at(w, me, (look - me).as_vec3(), 2.8, 0.06);
                hold(w, |w| col_does(w, "lean"), 900, FAST_S);
            },
            frames: 30,
            check: Some(|w| log_cutpurse(w, "560")),
        },
        Step {
            name: "561_at_the_back_of_the_ring",
            // Ten: Wyn juggles and the strollers stand round. Col drifts over and stands at the
            // back of the ring behind one of them, as if to watch too.
            enter: |w| {
                close_menus(w);
                clock_to(w, 9.99);
                let (at, out) = pitch_of(w, 0);
                let side = DVec3::new(-out.z, 0.0, out.x);
                let me = at + out * 7.8 + side * 2.4;
                let look = at + out * 3.0 + DVec3::Y * 1.2;
                hero_at(w, me, (look - me).as_vec3(), 2.6, 0.08);
                hold(
                    w,
                    |w| {
                        matches!(
                            col_job(w),
                            Some(engine_npc::cutpurse::Job::Lingering { .. })
                        )
                    },
                    1500,
                    FAST_S,
                );
            },
            frames: 20,
            check: Some(|w| log_cutpurse(w, "561")),
        },
        Step {
            name: "562_the_lift",
            // At a gasp from the crowd his hand goes to the purse at the stroller's belt, a
            // flick of the knife, and it is in his palm. The hero, a few steps off, sees it.
            enter: |w| {
                close_menus(w);
                if let Some(engine_npc::cutpurse::Job::Lingering { stand, look, .. }) = col_job(w) {
                    let ahead = (look - stand).with_y(0.0).normalize_or(DVec3::Z);
                    let side = DVec3::new(-ahead.z, 0.0, ahead.x);
                    let me = stand + side * 3.2 + ahead * 0.6;
                    hero_at(w, me, (stand - me).as_vec3(), 2.2, 0.1);
                }
                hold(
                    w,
                    |w| {
                        let now = w.resource::<Time>().elapsed_secs_f64();
                        matches!(
                            col_job(w),
                            Some(engine_npc::cutpurse::Job::Lifting { since, .. }) if now - since >= 0.5
                        )
                    },
                    900,
                    FAST_S,
                );
            },
            frames: 6,
            check: Some(|w| log_cutpurse(w, "562")),
        },
        Step {
            name: "563_stop_thief",
            // "Cry 'Stop, thief!'": the hero shouts it, the crowd turns, and those near take up
            // the cry.
            enter: |w| {
                close_menus(w);
                seen_it(w);
                hold(
                    w,
                    |w| {
                        w.get_resource::<crate::cutpurse::Witnessed>()
                            .is_some_and(|x| x.cried)
                            || hero(w).is_some_and(|h| crate::cutpurse::cry(w, h))
                    },
                    300,
                    FAST_S,
                );
                do_soon(w, 2, |w| turn_camera(w, 0.9, 3.0, 0.1));
            },
            frames: 24,
            check: Some(|w| log_cutpurse(w, "563")),
        },
        Step {
            name: "564_he_runs",
            // He bolts through the crowd for the road with the hue at his back.
            enter: |w| {
                close_menus(w);
                hold(
                    w,
                    |w| matches!(col_job(w), Some(engine_npc::cutpurse::Job::Fleeing { .. })),
                    300,
                    FAST_S,
                );
                do_soon(w, 1, behind_col);
            },
            frames: 12,
            check: Some(|w| log_cutpurse(w, "564")),
        },
        Step {
            name: "565_seized",
            // The hero catches him up and lays hands on him: "Seize the cutpurse". His hands go
            // up. "All right, all right! I'll come quiet!"
            enter: |w| {
                close_menus(w);
                hold(
                    w,
                    |w| {
                        behind_col(w);
                        hero(w).is_some_and(|h| crate::cutpurse::seize(w, h))
                    },
                    300,
                    FAST_S,
                );
                do_soon(w, 2, |w| turn_camera(w, 2.4, 2.8, 0.1));
            },
            frames: 24,
            check: Some(|w| log_cutpurse(w, "565")),
        },
        Step {
            name: "566_in_the_stocks",
            // Held a while, he is given over: the afternoon in the West End's stocks, the purse
            // back with its owner.
            enter: |w| {
                close_menus(w);
                let me = stocks_at(w, -1.0, 7.8);
                let to = stocks_at(w, 0.0, 0.5);
                hero_at(w, me, (to - me).as_vec3(), 3.4, -0.2);
                hold(
                    w,
                    |w| {
                        let c = person(w, crate::cutpurse::THIEF);
                        crate::stocks::culprits(w).iter().any(|x| Some(x.who) == c)
                    },
                    2500,
                    FAST_S,
                );
            },
            frames: 60,
            check: Some(|w| log_cutpurse(w, "566")),
        },
        Step {
            name: "570_wash_day",
            // Round 66, wash day. The first morning of the week in the West End: those who keep
            // house come out of their doors with the washing in a basket on the hip.
            enter: |w| {
                close_menus(w);
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "rpg.arms", json!({"out": false}));
                call(
                    w,
                    "weather.set",
                    json!({"preset": "clear", "transition_s": 0}),
                );
                to_weekday(w, 7.4, 0);
                homemakers(w);
                let me = lane_at(w, 8.0, 0.5);
                let look = lane_at(w, -6.0, 4.0) + DVec3::Y * 1.0;
                hero_at(w, me, (look - me).as_vec3(), 3.0, 0.08);
                hold(w, |w| wash_count(w, |_, _| true) >= 3, 1500, FAST_S);
            },
            frames: 30,
            check: Some(|w| log_washday(w, "570")),
        },
        Step {
            name: "571_at_the_well",
            // Kneeling round the green's well, they wet the linen and beat it with the
            // battledore.
            enter: |w| {
                close_menus(w);
                let well = lane_at(w, -2.5, 6.5);
                let me = lane_at(w, 3.0, 2.5);
                let look = well + DVec3::Y * 0.6;
                hero_at(w, me, (look - me).as_vec3(), 2.6, 0.12);
                hold(w, |w| wash_count(w, |_, x| x.washing()) >= 2, 2000, FAST_S);
            },
            frames: 30,
            check: Some(|w| log_washday(w, "571")),
        },
        Step {
            name: "572_pegging_out",
            // Back at the house, a line goes up between two posts and the washing is pegged
            // out along it, a sheet, a shirt, a smock.
            enter: |w| {
                close_menus(w);
                hold(
                    w,
                    |w| {
                        let at = pegging_now(w);
                        if let Some((_, line, out)) = at {
                            view_line(w, line, out, 5.0);
                        }
                        at.is_some()
                    },
                    3000,
                    FAST_S,
                );
            },
            frames: 24,
            check: Some(|w| log_washday(w, "572")),
        },
        Step {
            name: "573_a_hand_with_the_pegs",
            // "Help peg out the washing": the hero takes a piece from the basket and pegs it
            // up beside her. "Many hands! Thank you, love."
            enter: |w| {
                close_menus(w);
                hold(
                    w,
                    |w| {
                        if !w.resource::<crate::washday::Washday>().helped.is_empty() {
                            return true;
                        }
                        beside_the_washer(w);
                        hero(w).is_some_and(|h| crate::washday::help(w, h))
                    },
                    2000,
                    FAST_S,
                );
                do_soon(w, 2, |w| turn_camera(w, 2.3, 2.6, 0.1));
            },
            frames: 30,
            check: Some(|w| log_washday(w, "573")),
        },
        Step {
            name: "574_washing_on_the_lines",
            // By mid morning the West End's washing hangs out before the houses.
            enter: |w| {
                close_menus(w);
                let me = lane_at(w, 19.0, 1.0);
                let look = lane_at(w, -8.0, 0.0) + DVec3::Y * 1.5;
                hero_at(w, me, (look - me).as_vec3(), 4.2, 0.22);
                hold(w, |w| wash_count(w, |_, x| x.out()) >= 3, 3000, FAST_S);
            },
            frames: 40,
            check: Some(|w| log_washday(w, "574")),
        },
        Step {
            name: "575_a_shirt_off_the_line",
            // Nobody at the line and nobody looking: "Take the shirt". It comes off its pegs
            // and is the hero's, a linen shirt that passes in a crowd.
            enter: |w| {
                close_menus(w);
                hold(
                    w,
                    |w| {
                        if !w.resource::<crate::washday::Washday>().taken.is_empty() {
                            return true;
                        }
                        by_a_shirt(w);
                        hero(w).is_some_and(|h| crate::washday::take(w, h))
                    },
                    1500,
                    FAST_S,
                );
                do_soon(w, 2, |w| turn_camera(w, 2.0, 2.6, 0.12));
            },
            frames: 24,
            check: Some(|w| log_washday(w, "575")),
        },
        Step {
            name: "576_wheres_our_shirt",
            // Afternoon: the washing comes in piece by piece, and the washer finds a gap on
            // the line. "Where's our shirt? Someone's had it off the line!"
            enter: |w| {
                close_menus(w);
                clock_to(w, 15.4);
                watch_the_taken_line(w);
                hold(
                    w,
                    |w| {
                        w.resource::<crate::washday::Washday>()
                            .taken
                            .iter()
                            .any(|t| t.found)
                    },
                    3000,
                    FAST_S,
                );
            },
            frames: 30,
            check: Some(|w| log_washday(w, "576")),
        },
        Step {
            name: "580_evening_at_the_inn",
            // Round 67, an evening at the inn. Twenty past eight: the common room full, the
            // fire lit, the day talked over the cups at the long tables. At the bar, "Stand a
            // round for the house".
            enter: |w| {
                close_menus(w);
                if let Some(h) = hero(w) {
                    crate::dancing::stop(w, h);
                }
                crate::reactions::cancel(w);
                crate::threaten::put_away(w);
                stick_off(w);
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "rpg.arms", json!({"out": false}));
                call(w, "rpg.give", json!({"item": "chit", "count": 30}));
                to_a_brawling_night(w, 20.2);
                inn_folk(w);
                let me = inn(w, -0.5, -0.3);
                let look = inn(w, 1.35, -0.6) + DVec3::Y * 1.2;
                hero_at(w, me, (look - me).as_vec3(), 2.6, -0.1);
                hold(w, |w| crate::alehouse::drinkers(w).len() >= 5, 1500, FAST_S);
            },
            frames: 30,
            check: Some(|w| log_alehouse(w, "580")),
        },
        Step {
            name: "581_a_round_for_the_house",
            // A chit a head to the house, and every cup in the room goes up to the stranger:
            // "To the stranger! Your health!"
            enter: |w| {
                close_menus(w);
                let me = inn(w, -0.5, -0.3);
                let look = inn(w, -4.0, -0.9) + DVec3::Y * 1.0;
                hero_at(w, me, (look - me).as_vec3(), 1.4, -0.12);
                hold(
                    w,
                    |w| {
                        if w.resource::<crate::alehouse::Merry>().round_day.is_some() {
                            return true;
                        }
                        hero(w).is_some_and(|h| crate::alehouse::stand_round(w, h))
                    },
                    600,
                    FAST_S,
                );
                do_soon(w, 2, |w| turn_camera(w, 0.2, 1.4, -0.12));
            },
            frames: 24,
            check: Some(|w| log_alehouse(w, "581")),
        },
        Step {
            name: "582_the_room_sings",
            // Merry, late on, one strikes up a song and the room takes it up: "Sing along".
            enter: |w| {
                close_menus(w);
                for id in ["shepherd", "fisherman", "garr", "harl"] {
                    pour_into(w, id, 0.6);
                }
                hold(
                    w,
                    |w| {
                        if w.resource::<crate::alehouse::Merry>().singing.is_some() {
                            return true;
                        }
                        hero(w).is_some_and(|h| crate::alehouse::sing(w, h))
                    },
                    1500,
                    FAST_S,
                );
                do_soon(w, 2, |w| turn_camera(w, -0.25, 1.4, -0.08));
            },
            frames: 40,
            check: Some(|w| log_alehouse(w, "582")),
        },
        Step {
            name: "583_what_did_you_say",
            // Two who have had far too much, of two households: "What did you say?" They
            // square up in the middle of the floor and the room stands round.
            enter: |w| {
                close_menus(w);
                pour_into(w, "orm", 1.15);
                pour_into(w, "tobb", 1.15);
                let me = inn(w, -1.6, -0.5);
                let look = inn(w, -4.2, 0.6) + DVec3::Y * 1.0;
                hero_at(w, me, (look - me).as_vec3(), 2.2, -0.08);
                hold(w, tidy_brawl, 1500, FAST_S);
            },
            frames: 70,
            check: Some(|w| log_alehouse(w, "583")),
        },
        Step {
            name: "584_a_chit_on_him",
            // The ring takes bets: "Put a chit on Tobb", on the one the hero looks to.
            enter: |w| {
                close_menus(w);
                tidy_brawl(w);
            },
            frames: 20,
            check: Some(|w| log_alehouse(w, "584")),
        },
        Step {
            name: "585_step_between_them",
            // The chit on, the hero cheers their man; right by them, "Step between them"
            // would part them as the innkeeper does.
            enter: |w| {
                close_menus(w);
                if let Some(h) = hero(w)
                    && !crate::alehouse::bet(w, h)
                {
                    tracing::warn!("tour: no chit on the brawl");
                }
                let me = inn(w, -2.8, 0.1);
                let look = inn(w, -4.2, 0.6) + DVec3::Y * 1.0;
                hero_at(w, me, (look - me).as_vec3(), 2.0, -0.1);
            },
            frames: 24,
            check: Some(|w| log_alehouse(w, "585")),
        },
        Step {
            name: "586_down_he_goes",
            // Four blows landed and one goes down; the other stands over him. The ring pays
            // out: "There's your winnings."
            enter: |w| {
                close_menus(w);
                let me = inn(w, -1.6, -0.5);
                let look = inn(w, -4.2, 0.6) + DVec3::Y * 0.6;
                hero_at(w, me, (look - me).as_vec3(), 2.2, -0.12);
                hold(w, |w| crate::alehouse::brawl(w).is_none(), 1500, FAST_S);
            },
            frames: 30,
            check: Some(|w| log_alehouse(w, "586")),
        },
        Step {
            name: "587_weaving_home",
            // Ten: the house empties onto the street and the drinkers weave off home, the
            // hero too, the evening's cups in them.
            enter: |w| {
                close_menus(w);
                clock_to(w, 22.05);
                w.resource_mut::<crate::alehouse::Merry>().ale = 1.0;
                let site = *w.resource::<stage::Site>();
                let me = on_ground(
                    w,
                    site.at(crate::tavern::TAVERN + DVec3::new(-0.6, 0.0, -8.6)),
                );
                let look = inn(w, -3.5, -4.6);
                hero_at(w, me, (look - me).as_vec3(), 3.2, -0.04);
                hold(w, weaving_home, 1500, FAST_S);
            },
            frames: 40,
            check: Some(|w| log_alehouse(w, "587")),
        },
        Step {
            name: "590_the_bakers_board",
            // Round 68, shop boards. Before seven on a working day: the bakery's shutter is
            // down into a board, the night's loaves laid out on it, the baker at its end
            // calling "What d'ye lack?" down the lane.
            enter: |w| {
                close_menus(w);
                crate::reactions::cancel(w);
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "rpg.arms", json!({"out": false}));
                call(
                    w,
                    "weather.set",
                    json!({"preset": "clear", "transition_s": 0}),
                );
                call(w, "rpg.give", json!({"item": "chit", "count": 20}));
                to_weekday(w, 6.7, 1);
                bakers(w);
                if let Some(mut s) = w.get_resource_mut::<engine_npc::shops::Shops>() {
                    s.buy_in_100 = Some(100);
                    s.browse_in_100 = Some(100);
                }
                in_the_west_end(w, 15.0);
                hold(
                    w,
                    |w| baker_out(w) && view_bread_board(w, 5.5),
                    1500,
                    FAST_S,
                );
            },
            frames: 30,
            check: Some(|w| log_boards(w, "590")),
        },
        Step {
            name: "591_buy_a_loaf",
            // At the board with the baker free: "Buy a loaf (2 chits)".
            enter: |w| {
                close_menus(w);
                hold(
                    w,
                    |w| at_the_bread_board(w, 1) && baker_out(w) && !baker_serving(w),
                    1500,
                    FAST_S,
                );
            },
            frames: 20,
            check: Some(|w| log_boards(w, "591")),
        },
        Step {
            name: "592_there_you_are",
            // Paid, and a loaf handed over the board: "There you are."
            enter: |w| {
                close_menus(w);
                hold(
                    w,
                    |w| {
                        if !w.resource::<crate::shopfront::Boards>().bought.is_empty() {
                            return true;
                        }
                        hero(w).is_some_and(|h| crate::shopfront::buy(w, h))
                    },
                    600,
                    FAST_S,
                );
                do_soon(w, 2, |w| turn_camera(w, 0.9, 2.4, 0.06));
            },
            frames: 30,
            check: Some(|w| log_boards(w, "592")),
        },
        Step {
            name: "593_while_shes_served",
            // A neighbour come round for the day's bread, the baker busy handing it over:
            // along the board, "Take a loaf".
            enter: |w| {
                close_menus(w);
                hold(
                    w,
                    |w| {
                        let busy = baker_serving(w);
                        if busy {
                            at_the_bread_board(w, 2);
                        }
                        busy
                    },
                    2500,
                    FAST_S,
                );
            },
            frames: 8,
            check: Some(|w| log_boards(w, "593")),
        },
        Step {
            name: "594_a_loaf_lifted",
            // Off the board and into the pack while her back is to it.
            enter: |w| {
                close_menus(w);
                hold(
                    w,
                    |w| {
                        if !w.resource::<crate::shopfront::Boards>().lifted.is_empty() {
                            return true;
                        }
                        hero(w).is_some_and(|h| crate::shopfront::lift(w, h))
                    },
                    600,
                    FAST_S,
                );
                do_soon(w, 2, |w| turn_camera(w, -0.8, 2.4, 0.06));
            },
            frames: 14,
            check: Some(|w| log_boards(w, "594")),
        },
        Step {
            name: "595_whos_had_one",
            // The neighbour gone, the baker looks over the board: "Who's had one off my
            // board? Thief!"
            enter: |w| {
                close_menus(w);
                view_bread_board(w, 4.0);
                hold(
                    w,
                    |w| {
                        w.resource::<crate::shopfront::Boards>()
                            .lifted
                            .iter()
                            .any(|l| l.seen)
                    },
                    600,
                    STEP_S,
                );
            },
            frames: 24,
            check: Some(|w| log_boards(w, "595")),
        },
        Step {
            name: "600_crafts_before_the_doors",
            // Round 69, crafts before the door. A fair working morning: the potter throws at
            // his wheel before the door, the pots drying by the wall.
            enter: |w| {
                close_menus(w);
                crate::reactions::cancel(w);
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "rpg.arms", json!({"out": false}));
                call(
                    w,
                    "weather.set",
                    json!({"preset": "clear", "transition_s": 0}),
                );
                call(w, "rpg.give", json!({"item": "chit", "count": 20}));
                to_weekday(w, 9.4, 2);
                craftsfolk(w);
                if let Some(mut c) = w.get_resource_mut::<engine_npc::crafts::Crafts>() {
                    c.quiet = false;
                    c.out_in_100 = Some(100);
                    c.watch_in_100 = Some(0);
                }
                in_the_west_end(w, 0.0);
                hold(
                    w,
                    |w| potter_at_work(w) && view_work(w, engine_npc::crafts::Craft::Potter, 4.6),
                    1500,
                    FAST_S,
                );
            },
            frames: 30,
            check: Some(|w| log_crafts(w, "600")),
        },
        Step {
            name: "601_buy_a_pot",
            // Before the pots by the wall with the potter at his wheel: "Buy a pot (3 chits)".
            enter: |w| {
                close_menus(w);
                hold(
                    w,
                    |w| potter_at_work(w) && at_the_goods(w, engine_npc::crafts::Craft::Potter),
                    600,
                    FAST_S,
                );
            },
            frames: 16,
            check: Some(|w| log_crafts(w, "601")),
        },
        Step {
            name: "602_made_this_morning",
            // Paid, and a pot handed over: "There you are. Made this morning."
            enter: |w| {
                close_menus(w);
                hold(
                    w,
                    |w| {
                        if !w
                            .resource::<crate::workfront::Workfront>()
                            .bought
                            .is_empty()
                        {
                            return true;
                        }
                        hero(w).is_some_and(|h| crate::workfront::buy(w, h))
                    },
                    600,
                    FAST_S,
                );
                do_soon(w, 2, |w| turn_camera(w, 0.8, 2.6, 0.08));
            },
            frames: 30,
            check: Some(|w| log_crafts(w, "602")),
        },
        Step {
            name: "603_the_carpenters_trestles",
            // Along the lane the carpenter saws at his trestles, the boards done stacked by
            // the wall.
            enter: |w| {
                close_menus(w);
                hold(
                    w,
                    |w| {
                        carpenter_at_work(w) && view_work(w, engine_npc::crafts::Craft::Joiner, 4.2)
                    },
                    1500,
                    FAST_S,
                );
            },
            frames: 16,
            check: Some(|w| log_crafts(w, "603")),
        },
        Step {
            name: "604_the_other_end_of_the_saw",
            // Across the trestles from him, "Take the other end of the saw": the two of them
            // at it.
            enter: |w| {
                close_menus(w);
                hold(
                    w,
                    |w| {
                        if w.resource::<crate::workfront::Workfront>().sawing.is_some() {
                            return true;
                        }
                        carpenter_at_work(w)
                            && at_the_saw(w)
                            && hero(w).is_some_and(|h| crate::workfront::saw(w, h))
                    },
                    600,
                    STEP_S,
                );
                do_soon(w, 2, |w| turn_camera(w, 2.2, 3.0, 0.12));
            },
            frames: 40,
            check: Some(|w| log_crafts(w, "604")),
        },
        Step {
            name: "605_a_chit_for_it",
            // Through: a board more by the wall, and a chit for the hand.
            enter: |w| {
                close_menus(w);
                hold(
                    w,
                    |w| !w.resource::<crate::workfront::Workfront>().sawn.is_empty(),
                    600,
                    FAST_S,
                );
            },
            frames: 12,
            check: Some(|w| log_crafts(w, "605")),
        },
        Step {
            name: "606_while_hes_at_his_dinner",
            // Noon: the potter in at his dinner, his pots left out by the wall. "Take a pot".
            enter: |w| {
                close_menus(w);
                clock_to(w, 11.8);
                hold(
                    w,
                    |w| {
                        if !w
                            .resource::<crate::workfront::Workfront>()
                            .lifted
                            .is_empty()
                        {
                            return true;
                        }
                        potter_at_dinner(w)
                            && at_the_goods(w, engine_npc::crafts::Craft::Potter)
                            && hero(w).is_some_and(|h| crate::workfront::lift(w, h))
                    },
                    1500,
                    FAST_S,
                );
            },
            frames: 10,
            check: Some(|w| log_crafts(w, "606")),
        },
        Step {
            name: "607_whos_been_at_my_work",
            // Back at his wheel, he sees one gone: "Who's been at my work? There's one gone!"
            enter: |w| {
                close_menus(w);
                view_work(w, engine_npc::crafts::Craft::Potter, 5.0);
                hold(
                    w,
                    |w| {
                        w.resource::<crate::workfront::Workfront>()
                            .lifted
                            .iter()
                            .any(|l| l.seen)
                    },
                    1500,
                    FAST_S,
                );
            },
            frames: 24,
            check: Some(|w| log_crafts(w, "607")),
        },
        Step {
            name: "608_sitting_out",
            // A fine evening: the West End's households out on the benches under their front
            // windows, talking by turns.
            enter: |w| {
                close_menus(w);
                clock_to(w, 18.7);
                craftsfolk(w);
                if let Some(mut e) = w.get_resource_mut::<engine_npc::evening::Evenings>() {
                    e.quiet = false;
                    e.in_100 = Some(100);
                    e.visits_in_100 = Some(0);
                    e.stay_in_100 = Some(100);
                }
                hold(w, by_the_bench, 1500, FAST_S);
            },
            frames: 30,
            check: Some(|w| log_doorstep(w, "608")),
        },
        Step {
            name: "609_sit_out_with_them",
            // "Sit out with ...": down on the free end of the bench. "Sit yourself down. Fine
            // evening for it."
            enter: |w| {
                close_menus(w);
                tell_of_col(w);
                hold(
                    w,
                    |w| {
                        if w.resource::<crate::doorstep::Doorstep>().sat.is_some() {
                            return true;
                        }
                        by_the_bench(w) && hero(w).is_some_and(|h| crate::doorstep::sit_out(w, h))
                    },
                    900,
                    FAST_S,
                );
                do_soon(w, 4, |w| turn_camera(w, 2.6, 3.2, 0.1));
            },
            frames: 30,
            check: Some(|w| log_doorstep(w, "609")),
        },
        Step {
            name: "610_the_news_by_the_door",
            // The news, by turns: "They say Col Fenner had something that wasn't theirs."
            enter: |w| {
                close_menus(w);
                hold(
                    w,
                    |w| !w.resource::<crate::doorstep::Doorstep>().heard.is_empty(),
                    900,
                    STEP_S,
                );
            },
            frames: 30,
            check: Some(|w| log_doorstep(w, "610")),
        },
        Step {
            name: "620_caught_in_a_shower",
            // Round 70, out of the weather. Home time on a working day and the rain comes on:
            // those out in the lane run for the nearest doorway and wait it out under the
            // lintel.
            enter: |w| {
                close_menus(w);
                crate::reactions::cancel(w);
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "rpg.arms", json!({"out": false}));
                call(
                    w,
                    "weather.set",
                    json!({"preset": "clear", "transition_s": 0}),
                );
                to_weekday(w, 17.75, 3);
                homecomers(w);
                if let Some(mut s) = w.get_resource_mut::<engine_npc::showers::Showers>() {
                    s.quiet = false;
                    s.in_100 = Some(100);
                }
                in_the_west_end(w, 0.0);
                do_soon(w, 4, |w| {
                    call(
                        w,
                        "weather.set",
                        json!({"preset": "rain", "transition_s": 0}),
                    );
                });
                hold(w, view_the_doorway, 1500, FAST_S);
            },
            frames: 30,
            check: Some(|w| log_weather(w, "620")),
        },
        Step {
            name: "621_shelter_in_the_doorway",
            // "Shelter in the doorway": a step in under the lintel beside them, arms folded
            // against the damp, out of the wet.
            enter: |w| {
                close_menus(w);
                hold(
                    w,
                    |w| {
                        if w.resource::<crate::shelter::Shelter>().under.is_some() {
                            return true;
                        }
                        before_the_doorway(w)
                            && hero(w).is_some_and(|h| crate::shelter::shelter(w, h))
                    },
                    600,
                    FAST_S,
                );
                do_soon(w, 2, |w| turn_camera(w, 3.0, 3.0, 0.08));
            },
            frames: 24,
            check: Some(|w| log_weather(w, "621")),
        },
        Step {
            name: "622_where_did_that_come_from",
            // One under the lintel with the hero: "Where did that come from?"
            enter: |w| {
                close_menus(w);
                hold(
                    w,
                    |w| {
                        w.resource::<crate::shelter::Shelter>()
                            .under
                            .as_ref()
                            .is_some_and(|u| u.remarked)
                    },
                    600,
                    STEP_S,
                );
            },
            frames: 20,
            check: Some(|w| log_weather(w, "622")),
        },
        Step {
            name: "623_a_storm_brewing",
            // The sky darkens and the wind gets up: each household sends one out to sheet its
            // woodpile.
            enter: |w| {
                close_menus(w);
                call(
                    w,
                    "weather.set",
                    json!({"preset": "storm", "transition_s": 0}),
                );
                if let Some(mut s) = w.get_resource_mut::<engine_npc::storm::Storm>() {
                    s.quiet = false;
                }
                hold(w, beside_the_sheeter, 1500, FAST_S);
            },
            frames: 20,
            check: Some(|w| log_weather(w, "623")),
        },
        Step {
            name: "624_help_sheet_the_woodpile",
            // "Help sheet the woodpile": the sheet on and weighed down, and thanks for it.
            enter: |w| {
                close_menus(w);
                hold(
                    w,
                    |w| {
                        if !w.resource::<crate::shelter::Shelter>().sheeted.is_empty() {
                            return true;
                        }
                        beside_the_sheeter(w)
                            && hero(w).is_some_and(|h| crate::shelter::sheet(w, h))
                    },
                    600,
                    STEP_S,
                );
                do_soon(w, 2, |w| turn_camera(w, 2.4, 3.2, 0.1));
            },
            frames: 30,
            check: Some(|w| log_weather(w, "624")),
        },
        Step {
            name: "630_the_old_folks_bench",
            // Round 71, rumours. A fine morning on a working day: Old Bryn Penn out on a bench
            // in the lane, watching the street go by.
            enter: |w| {
                close_menus(w);
                if let Some(h) = hero(w) {
                    crate::dining::get_up(w, h);
                }
                crate::reactions::cancel(w);
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "rpg.arms", json!({"out": false}));
                call(
                    w,
                    "weather.set",
                    json!({"preset": "clear", "transition_s": 0}),
                );
                to_weekday(w, 9.4, 2);
                old_folk(w);
                in_the_west_end(w, -9.0);
                if let Some(mut d) = w.get_resource_mut::<engine_npc::daybench::Daybench>() {
                    d.quiet = false;
                    d.in_100 = Some(100);
                }
                hold(w, view_the_old_bench, 1500, FAST_S);
            },
            frames: 30,
            check: Some(|w| log_rumours(w, "630")),
        },
        Step {
            name: "631_sit_with_old_bryn",
            // "Sit with Old Bryn": the free seat beside her.
            enter: |w| {
                close_menus(w);
                hold(w, by_the_old_bench, 600, FAST_S);
            },
            frames: 30,
            check: Some(|w| log_rumours(w, "631")),
        },
        Step {
            name: "632_the_old_days",
            // Sat down beside her: "Sit down, sit down. There's room for a young back." Then
            // the Valley as it was: "Halfbell had two bells once..."
            enter: |w| {
                close_menus(w);
                hold(
                    w,
                    |w| {
                        if w.resource::<crate::rumours::Tales>().sat.is_some() {
                            return true;
                        }
                        let sat = by_the_old_bench(w)
                            && hero(w).is_some_and(|h| crate::rumours::sit_with(w, h));
                        if sat {
                            turn_camera(w, 2.4, 3.0, 0.08);
                        }
                        sat
                    },
                    900,
                    FAST_S,
                );
                hold(
                    w,
                    |w| !w.resource::<crate::rumours::Tales>().said.is_empty(),
                    900,
                    STEP_S,
                );
            },
            frames: 30,
            check: Some(|w| log_rumours(w, "632")),
        },
        Step {
            name: "633_the_barrows_of_ruthven",
            // "...the old kings of Ruthven lie under the long mound on the lake flats... There's
            // diggers out there of a night now." Heard of the Barrows of Ruthven: marked on the
            // map.
            enter: |w| {
                close_menus(w);
                hold(
                    w,
                    |w| {
                        w.resource::<crate::rumours::Rumours>()
                            .heard_of(crate::barrow::ID)
                    },
                    1500,
                    STEP_S,
                );
            },
            frames: 30,
            check: Some(|w| log_rumours(w, "633")),
        },
        Step {
            name: "634_marked_on_the_map",
            // The map: the Barrows of Ruthven on the lake flats south of the farm, where they
            // weren't before.
            enter: |w| {
                close_menus(w);
                map_the_barrow(w);
            },
            frames: 30,
            check: Some(|w| log_rumours(w, "634")),
        },
        Step {
            name: "635_news_of_the_road",
            // Evening at the inn: "Ask Wenna for news of the road". "The wolves that have the
            // Ostrows' sheep come down from a den in the low hills..."
            enter: |w| {
                close_menus(w);
                if let Some(h) = hero(w) {
                    crate::dining::get_up(w, h);
                }
                clock_to(w, 19.3);
                inn_folk(w);
                if let Some(v) = person(w, "innkeeper") {
                    let at = inn(w, 1.35, -0.6);
                    stand(w, v, at, DVec3::NEG_X);
                }
                let me = inn(w, -0.5, -0.3);
                let look = inn(w, 1.35, -0.6) + DVec3::Y * 1.2;
                hero_at(w, me, (look - me).as_vec3(), 2.6, -0.1);
                hold(
                    w,
                    |w| {
                        let r = w.resource::<crate::rumours::Rumours>();
                        if r.heard_of("hollowfang_den") {
                            return true;
                        }
                        if w.resource::<crate::rumours::Tales>().telling.is_none() {
                            let me = inn(w, -0.5, -0.3);
                            let look = inn(w, 1.35, -0.6);
                            hero_at(w, me, (look - me).as_vec3(), 2.6, -0.1);
                            if let Some(h) = hero(w) {
                                crate::rumours::ask_the_road(w, h);
                            }
                        }
                        false
                    },
                    1500,
                    STEP_S,
                );
            },
            frames: 30,
            check: Some(|w| log_rumours(w, "635")),
        },
        Step {
            name: "636_hollowfang_found",
            // Out to the low hills past the barrow next morning: the den's knoll ahead. Found
            // Hollowfang Den.
            enter: |w| {
                close_menus(w);
                to_hour(w, 10.0);
                let site = *w.resource::<stage::Site>();
                let c = crate::cave::CAVES[0];
                let p = on_ground(w, site.at(c.at + DVec3::new(2.0, 0.0, c.half[1] + 6.0)));
                hero_at(w, p, Vec3::NEG_Z, 3.4, 0.04);
                hold(
                    w,
                    |w| {
                        w.resource::<crate::rumours::Rumours>()
                            .found("hollowfang_den")
                    },
                    600,
                    STEP_S,
                );
            },
            frames: 30,
            check: Some(|w| log_rumours(w, "636")),
        },
        Step {
            name: "640_the_crier_at_the_cross",
            // Round 72, the crier's news. Noon on a working day: Fenwick Marsh at the West
            // End's cross with his handbell, the lane gathering round to hear.
            enter: |w| {
                close_menus(w);
                if let Some(h) = hero(w) {
                    crate::dining::get_up(w, h);
                }
                crate::reactions::cancel(w);
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "rpg.arms", json!({"out": false}));
                call(
                    w,
                    "weather.set",
                    json!({"preset": "clear", "transition_s": 0}),
                );
                to_weekday(w, 11.9, 3);
                homecomers(w);
                if let Some(mut c) = w.get_resource_mut::<engine_npc::crier::Criers>() {
                    c.quiet = false;
                    c.news.clear();
                }
                // The board's news of the day sent already, then the Smugglers' Cut's bounty
                // newest of all.
                let day = w
                    .get_resource::<engine::world::GameClock>()
                    .map(|c| c.day());
                w.resource_mut::<crate::cries::Cries>().sent_on = day;
                crate::cries::cry_notice(w, "smugglers_bounty");
                in_the_west_end(w, 10.0);
                hold(w, wait_for_the_cry, 1500, FAST_S);
                hold(
                    w,
                    |w| {
                        in_the_crowd(w);
                        cry_stage(w).starts_with("Ringing")
                    },
                    900,
                    STEP_S,
                );
            },
            frames: 30,
            check: Some(|w| log_cries(w, "640")),
        },
        Step {
            name: "641_oyez",
            // "Oyez! Oyez! Oyez!": the paper unrolled.
            enter: |w| {
                close_menus(w);
                hold(
                    w,
                    |w| {
                        let s = cry_stage(w);
                        s.starts_with("Oyez") || s.starts_with("Reading")
                    },
                    900,
                    STEP_S,
                );
            },
            frames: 30,
            check: Some(|w| log_cries(w, "641")),
        },
        Step {
            name: "642_the_bounty_cried",
            // "Hear the news: wanted, the Smugglers' Cut crew, ... the notice up on Halfbell's
            // board!" Heard of the Smugglers' Cut: on the map.
            enter: |w| {
                close_menus(w);
                hold(
                    w,
                    |w| {
                        w.resource::<crate::rumours::Rumours>()
                            .heard_of("smugglers_cut")
                            || cry_stage(w).is_empty()
                    },
                    1500,
                    STEP_S,
                );
            },
            frames: 30,
            check: Some(|w| log_cries(w, "642")),
        },
        Step {
            name: "643_limewashing_the_front",
            // That evening, home from work: a West End household out with the lime bucket and
            // the long brush, a fresh band going white along the wall by the door.
            enter: |w| {
                close_menus(w);
                clock_to(w, 17.65);
                homecomers(w);
                if let Some(mut l) = w.get_resource_mut::<engine_npc::limewash::Limewash>() {
                    l.quiet = false;
                    l.wash_in_100 = Some(100);
                    l.start_h = Some(17.6);
                }
                in_the_west_end(w, 0.0);
                hold(w, by_the_limewash, 1500, FAST_S);
                hold(
                    w,
                    |w| {
                        by_the_limewash(w);
                        crate::limewashing::at_it(w)
                            .first()
                            .is_some_and(|(_, _, done)| *done > 0.08)
                    },
                    900,
                    FAST_S,
                );
            },
            frames: 30,
            check: Some(|w| log_cries(w, "643")),
        },
        Step {
            name: "644_take_up_a_brush",
            // "Take up a brush with ...": the other brush, behind the fresh edge. "Grab the
            // other brush, then. Thin coats, mind."
            enter: |w| {
                close_menus(w);
                hold(
                    w,
                    |w| {
                        if w.resource::<crate::limewashing::Limewashing>()
                            .helping
                            .is_some()
                        {
                            return true;
                        }
                        let took = by_the_limewash(w)
                            && hero(w).is_some_and(|h| crate::limewashing::take_up(w, h));
                        if took {
                            turn_camera(w, 2.2, 3.2, 0.06);
                        }
                        took
                    },
                    900,
                    FAST_S,
                );
                hold(
                    w,
                    |w| {
                        w.resource::<crate::limewashing::Limewashing>()
                            .helping
                            .as_ref()
                            .is_some_and(|s| s.t > 6.0)
                    },
                    600,
                    STEP_S,
                );
            },
            frames: 30,
            check: Some(|w| log_cries(w, "644")),
        },
        Step {
            name: "645_white_as_a_gull",
            // Two brushes: the wall white to its end in half the time. "White as a gull. My
            // thanks to you", and a chit for the ale.
            enter: |w| {
                close_menus(w);
                hold(
                    w,
                    |w| {
                        let l = w.resource::<crate::limewashing::Limewashing>();
                        !l.helped.is_empty() || l.helping.is_none()
                    },
                    2400,
                    FAST_S,
                );
            },
            frames: 30,
            check: Some(|w| log_cries(w, "645")),
        },
        Step {
            name: "646_thanks_from_the_cross",
            // Next morning's cry: "Hear the news: the West End gives its thanks to the stranger
            // who has been lending a hand about the place!"
            enter: |w| {
                close_menus(w);
                to_hour(w, 8.95);
                homecomers(w);
                in_the_west_end(w, 10.0);
                hold(w, wait_for_the_cry, 1500, FAST_S);
                hold(
                    w,
                    |w| {
                        in_the_crowd(w);
                        w.resource::<crate::cries::Cries>()
                            .heard
                            .iter()
                            .any(|c| c.contains("thanks"))
                            || cry_stage(w).starts_with("Closing")
                    },
                    1800,
                    STEP_S,
                );
            },
            frames: 30,
            check: Some(|w| log_cries(w, "646")),
        },
        Step {
            name: "650_pay_the_crier",
            // Round 73, a good word cried. A loaf lifted off the baker's board is talked of
            // about the West End; mid-morning Fenwick Marsh sits by the lane between his cries:
            // "Pay Fenwick to cry your side (5 chits)".
            enter: |w| {
                close_menus(w);
                if let Some(h) = hero(w) {
                    crate::dining::get_up(w, h);
                }
                crate::reactions::cancel(w);
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "rpg.arms", json!({"out": false}));
                call(
                    w,
                    "weather.set",
                    json!({"preset": "clear", "transition_s": 0}),
                );
                to_weekday(w, 10.1, 3);
                homecomers(w);
                call(w, "rpg.give", json!({"item": "chit", "count": 10}));
                call(
                    w,
                    "rpg.deed",
                    json!({"kind": "theft", "text": "Took a loaf off the baker's board",
                           "to": "Ilse Brisk", "known_by": 0}),
                );
                if let Some(mut c) = w.get_resource_mut::<engine_npc::crier::Criers>() {
                    c.quiet = false;
                }
                hold(w, by_fenwick, 900, FAST_S);
            },
            frames: 30,
            check: Some(|w| log_goodword(w, "650")),
        },
        Step {
            name: "651_your_side_cried",
            // Paid, and at the noon bell: "Hear the news: the stranger at the inn says the tales
            // told of them are false, and swears to keep the peace of the West End!"
            enter: |w| {
                close_menus(w);
                hold(
                    w,
                    |w| {
                        if !w.resource::<crate::goodword::GoodWord>().paid_on.is_empty() {
                            return true;
                        }
                        by_fenwick(w) && hero(w).is_some_and(|h| crate::goodword::pay(w, h))
                    },
                    600,
                    FAST_S,
                );
                clock_to(w, 11.9);
                hold(w, wait_for_the_cry, 1500, FAST_S);
                hold(
                    w,
                    |w| {
                        in_the_crowd(w);
                        !w.resource::<crate::goodword::GoodWord>().cried.is_empty()
                            || cry_stage(w).starts_with("Closing")
                    },
                    1800,
                    STEP_S,
                );
            },
            frames: 30,
            check: Some(|w| log_goodword(w, "651")),
        },
        Step {
            name: "660_a_quiet_night_in_the_lane",
            // Round 75, thieves about. Before: a weekday night in the West End, the houses gone
            // dark but for a lamp or two, the doors on the latch.
            enter: |w| {
                close_menus(w);
                if let Some(h) = hero(w) {
                    crate::dining::get_up(w, h);
                }
                crate::reactions::cancel(w);
                settle_the_law(w);
                quiet_the_hue(w);
                call(w, "rpg.arms", json!({"out": false}));
                call(
                    w,
                    "weather.set",
                    json!({"preset": "clear", "transition_s": 0}),
                );
                *w.resource_mut::<crate::onguard::OnGuard>() = Default::default();
                to_weekday(w, 23.3, 2);
                homecomers(w);
                night_lane(w);
            },
            frames: 60,
            check: Some(|w| log_onguard(w, "660")),
        },
        Step {
            name: "661_thieves_about_on_the_board",
            // Next morning: a chest found robbed at the Holms' and a purse cut at the market,
            // two in a week, and the reeve's notice is up on Halfbell's board: "Thieves about".
            enter: |w| {
                close_menus(w);
                to_hour(w, 10.0);
                for id in [
                    "dunmore_hands",
                    "hollowfang_bounty",
                    "smugglers_bounty",
                    "barrow_bounty",
                    "grey_mare",
                ] {
                    call(w, "game.notice", json!({"id": id, "remove": true}));
                }
                crate::onguard::heard_of(w, "theft_found", "westend.holm");
                crate::onguard::heard_of(w, "cut_purse", "purse");
                at_place(
                    w,
                    crate::halfbell::HALFBELL,
                    [-17.6, 0.0, 4.9],
                    [1.0, 0.0, 0.45],
                    2.4,
                );
                do_soon(w, 6, |w| {
                    engine_ui::screens::hide_all(w, &["rpg_hud"], true);
                    if let Err(e) = crate::notices::open(w, crate::halfbell::HALFBELL_NAME) {
                        tracing::warn!("tour: notice board: {e}");
                    }
                });
            },
            frames: 40,
            check: Some(|w| log_onguard(w, "661")),
        },
        Step {
            name: "662_cried_at_the_cross",
            // At the noon bell: "Hear the news: bar your doors at night, good people: there are
            // thieves about in the West End!"
            enter: |w| {
                close_menus(w);
                homecomers(w);
                if let Some(mut c) = w.get_resource_mut::<engine_npc::crier::Criers>() {
                    c.quiet = false;
                    c.news.retain(|n| n.word == crate::onguard::CRY);
                }
                let day = w
                    .get_resource::<engine::world::GameClock>()
                    .map(|c| c.day());
                w.resource_mut::<crate::cries::Cries>().sent_on = day;
                clock_to(w, 11.9);
                in_the_west_end(w, 10.0);
                hold(w, wait_for_the_cry, 1500, FAST_S);
                hold(
                    w,
                    |w| {
                        in_the_crowd(w);
                        w.resource::<crate::cries::Cries>()
                            .cried
                            .iter()
                            .any(|c| c == crate::onguard::CRY)
                            || cry_stage(w).starts_with("Closing")
                    },
                    1800,
                    STEP_S,
                );
            },
            frames: 30,
            check: Some(|w| log_onguard(w, "662")),
        },
        Step {
            name: "663_a_light_in_every_window",
            // After: that night the whole lane has locked up, and every house keeps its lamps
            // burning till dawn.
            enter: |w| {
                close_menus(w);
                to_hour(w, 23.3);
                night_lane(w);
            },
            frames: 90,
            check: Some(|w| log_onguard(w, "663")),
        },
    ]
}

/// The door, who answered and whether the hero was asked in; Vessa down or up (round 49).
fn log_welcome(w: &mut World, tag: &str) {
    let welcomed = w
        .get_resource::<crate::knock::Knocking>()
        .map(|k| k.welcomed);
    let tobb = named(w, TOBB).and_then(|e| w.get::<Transform>(e).map(|t| t.translation));
    let opinion = named(w, TOBB).and_then(|e| {
        engine::core::registry::call_api(w, "rpg.opinion", json!({"of": e.to_bits()})).ok()
    });
    let vessa = named(w, VESSA).and_then(|e| {
        w.get::<engine_npc::NpcVitals>(e)
            .map(|n| (n.health, n.downed))
    });
    let door = crate::knock::summary(w);
    let tending = crate::tend::tending(w);
    let hurt = crate::wounded::summary(w);
    tracing::info!(
        "tour {tag}: {door} welcomed {welcomed:?}; Tobb at {tobb:?} opinion {opinion:?}; \
         tending {tending:?}; Vessa {vessa:?}; {hurt}"
    );
}

/// Round 50's drinkers at the inn.
const JOSS: &str = "Joss Arn";
const PERRIN: &str = "Perrin Dace";

/// A point on the tavern's common room floor, in its own frame (x along the room, z across).
fn inn(w: &World, x: f64, z: f64) -> DVec3 {
    w.resource::<stage::Site>()
        .at(crate::tavern::TAVERN + DVec3::new(x, 2.5, z))
}

/// Vessa's arm better: no sling, no hand clutched to it.
fn heal_arm(w: &mut World, v: Entity) {
    w.entity_mut(v).remove::<crate::wounded::Wounded>();
    if let Some(mut p) = w.get_mut::<engine::world::animation::AnimationParams>(v) {
        for name in ["sling_l", "sling_r", "clutch"] {
            p.set(name, 0.0);
        }
    }
}

/// Who sits where, what is on the table, the meal on its way (round 50).
fn log_meal(w: &mut World, tag: &str) {
    let wenna = named(w, WENNA).and_then(|e| w.get::<Transform>(e).map(|t| t.translation));
    let vessa = named(w, VESSA).and_then(|e| w.get::<Transform>(e).map(|t| t.translation));
    let chits = hero(w)
        .and_then(|h| w.get::<engine_rpg::Belongings>(h))
        .map(|b| (b.chits, b.count("hunters_stew"), b.count("ale")));
    let table = crate::dining::summary(w);
    tracing::info!(
        "tour {tag}: {table}; Wenna at {wenna:?}; Vessa at {vessa:?}; hero chits, stew, ale \
         {chits:?}"
    );
}

/// Round 51's caravan guard.
const HOB: &str = "Hob Garrow";

/// Halfbell's yard a few steps from the bunkhouse wall (as [`in_the_yard`]), and the way
/// the hero faces there.
fn yard_spot(w: &World) -> (DVec3, Vec3) {
    let f = Vec3::new(-0.85, 0.0, -0.53).normalize();
    let me = w
        .resource::<stage::Site>()
        .at(crate::halfbell::HALFBELL + DVec3::new(-4.0, 0.0, 3.6));
    (me, f)
}

/// Everyone in the hero's party let go (a scene's fresh start).
fn part_with_all(w: &mut World) {
    let Some(h) = hero(w) else { return };
    let members: Vec<Entity> = w
        .get::<engine_rpg::Party>(h)
        .map(|p| p.members.iter().filter_map(|m| m.who).collect())
        .unwrap_or_default();
    for m in members {
        call(w, "rpg.dismiss", json!({"who": m.to_bits()}));
    }
}

/// What the party answered, its arms, greetings and time apart; Hob's approval (round 51).
fn log_reactions(w: &mut World, tag: &str) {
    let held = hero(w).map(|h| {
        (
            w.get::<engine_movement::player::PlayerControlled>(h)
                .is_none(),
            w.get::<engine::world::animation::AnimationParams>(h)
                .map(|p| p.get("pick_lock")),
        )
    });
    let party = crate::reactions::summary(w);
    tracing::info!("tour {tag}: {party}; hero held, pick_lock {held:?}");
}

/// A point in Halfbell's common room by the middle bed's place (round 52): `across` m east
/// of it, `along` m toward the beds' heads (+, the north wall) or into the room (−).
fn bunk_spot(w: &World, across: f64, along: f64) -> DVec3 {
    w.resource::<stage::Site>()
        .at(crate::halfbell::HALFBELL + DVec3::new(11.0 + across, 0.0, 3.75 + along))
}

/// The bed by the `sleep` place named `spot`.
fn bunk_bed(w: &mut World, spot: &str) -> Option<Entity> {
    let s = named(w, spot)?;
    let at = w.get::<Transform>(s)?.translation;
    let mut q = w.query::<(Entity, &Transform, &crate::beds::Bed)>();
    q.iter(w)
        .map(|(e, t, _)| {
            (
                e,
                DVec2::new(t.translation.x - at.x, t.translation.z - at.z).length(),
            )
        })
        .filter(|(_, d)| *d < 1.6)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(e, _)| e)
}

/// Who is abed and the dark over the night; the clock (round 52).
fn log_night(w: &mut World, tag: &str) {
    let hour = w
        .get_resource::<engine::world::GameClock>()
        .map(|c| c.hour());
    let screen = engine_ui::screens::find_screen(w, crate::hud::wait::SCREEN).is_some();
    let beds = crate::beds::summary(w);
    tracing::info!("tour {tag}: hour {hour:?}, sleep screen {screen}; {beds}");
}

/// Halfbell's well (its spot) and where its middle is in Halfbell's frame (round 54).
const HB_WELL: &str = "halfbell well spot";
const HB_WELL_AT: [f64; 2] = [-4.2, -4.8];

/// A point on the ground in Halfbell's yard (its own frame, x and z).
fn hb_at(w: &World, x: f64, z: f64) -> DVec3 {
    w.resource::<stage::Site>()
        .at(crate::halfbell::HALFBELL + DVec3::new(x, 0.0, z))
}

/// The top bales on Halfbell's hay wain set alight.
fn light_the_hay(w: &mut World) {
    let mut bales: Vec<DVec3> = w
        .query::<(&Name, &Transform)>()
        .iter(w)
        .filter(|(n, _)| n.as_str() == "halfbell hay bale")
        .map(|(_, t)| t.translation)
        .collect();
    bales.sort_by(|a, b| b.y.total_cmp(&a.y));
    if bales.is_empty() {
        tracing::warn!("tour: no hay bales to light");
    }
    for p in bales.into_iter().take(2) {
        w.write_message(engine::world::IgniteRequest {
            position: p,
            radius: 0.5,
            temperature_c: 800.0,
            source: None,
        });
    }
}

/// The West End's rest day (NPC AI's week of seven: the households out on the green all
/// afternoon), the culprit, the watchman who walks him there, the crier (round 55).
const REST_DAY: u64 = 6;
const EDRIC: &str = "Edric Holm";
const FENWICK: &str = "Fenwick Marsh";

/// Sleeps the clock on to `hour` on the next day of NPC AI's week that is `weekday`.
fn to_weekday(w: &mut World, hour: f64, weekday: u64) {
    close_menus(w);
    let Some(clock) = w.get_resource::<engine::world::GameClock>().copied() else {
        return;
    };
    let now = clock.total_hours();
    let Some(day) = (clock.day()..clock.day() + 8)
        .find(|&d| d % 7 == weekday && d as f64 * 24.0 + hour > now + 0.01)
    else {
        return;
    };
    let hours = day as f64 * 24.0 + hour - now;
    w.write_message(engine::world::WaitRequest { hours });
    if let Some(h) = hero(w)
        && let Some(mut n) = w.get_mut::<engine_rpg::survival::Needs>(h)
    {
        n.sleeping_h = hours;
    }
}

/// A point of the stocks' own frame on the green (+Z out toward the crowd, the one in them
/// at the origin), world.
fn stocks_at(w: &World, x: f64, z: f64) -> DVec3 {
    crate::stocks::point(w.resource::<stage::Site>(), x, 0.0, z)
}

/// Edric Holm a step in front of the stocks, Harl Brand of the watch at his elbow (held
/// there until the sentence).
fn stand_for_the_stocks(w: &mut World) {
    let to = stocks_at(w, 0.0, 0.0);
    for (name, x, z) in [(EDRIC, 0.3, 1.9), (HARL, 1.2, 2.3)] {
        let Some(e) = named(w, name) else {
            tracing::warn!("tour: no {name}");
            continue;
        };
        let at = stocks_at(w, x, z);
        stand(w, e, at, to - at);
    }
}

/// The court's sentence on Edric Holm for a theft (NPC AI's `punished`), the two let go to
/// it: the watchman walks him to the stocks and locks him in.
fn sentence_edric(w: &mut World) {
    let edric = named(w, EDRIC);
    for e in [edric, named(w, HARL)].into_iter().flatten() {
        w.entity_mut(e).remove::<engine_npc::errands::Errand>();
    }
    let Some(e) = edric else {
        tracing::warn!("tour: no {EDRIC} to sentence");
        return;
    };
    w.write_message(engine::world::StoryEvent {
        kind: "punished".into(),
        actor: Some(e),
        target: None,
        item: "theft".into(),
        place: String::new(),
        amount: 0.0,
    });
}

/// Vessa Thorn along, waiting at `at` facing `look`.
fn vessa_beside(w: &mut World, at: DVec3, look: DVec3) {
    vessa_along(w);
    let Some(v) = named(w, VESSA) else { return };
    heal_arm(w, v);
    let back = (look - at).with_y(0.0).normalize_or_zero();
    let t = Transform::from_translation(at)
        .with_rotation(Quat::from_rotation_y((-back.x).atan2(-back.z) as f32));
    w.entity_mut(v).insert((t, GlobalTransform::from(t)));
    let h = hero(w).map(|h| h.to_bits());
    call(
        w,
        "npc.companion",
        json!({"who": v.to_bits(), "leader": h, "command": "wait", "at": [at.x, at.y, at.z]}),
    );
}

/// The stocks, the crowd, the pelts and the crier (round 55).
fn log_stocks(w: &mut World, tag: &str) {
    let hour = w
        .get_resource::<engine::world::GameClock>()
        .map(|c| (c.day(), c.hour()));
    let s = crate::stocks::summary(w);
    tracing::info!("tour {tag}: (day, hour) {hour:?}; {s}");
}

/// A working day of NPC AI's week, and the West End's street folk (round 56).
const WORKDAY: u64 = 1;
const PELL: &str = "Pell Wainer";
const WAT: &str = "Wat Saddler";
const ROLF: &str = "Rolf Brisk";

/// `name` stood at `at` in the lane's frame facing `look` (held there until
/// [`let_the_street_go`]).
fn street_folk_to(w: &mut World, name: &str, at: [f64; 2], look: [f64; 2]) {
    let Some(e) = named(w, name) else {
        tracing::warn!("tour: no {name}");
        return;
    };
    let p = lane_at(w, at[0], at[1]);
    let to = lane_at(w, look[0], look[1]);
    stand(w, e, p, to - p);
}

/// The street's folk let go of the tour's hold, to their rounds and their sets.
fn let_the_street_go(w: &mut World) {
    for name in [PELL, WAT, ROLF, LARK] {
        if let Some(e) = named(w, name) {
            w.entity_mut(e).remove::<engine_npc::errands::Errand>();
        }
    }
}

/// The players, the hawkers, their buyers, the hero's coins and pies (round 56).
fn log_street(w: &mut World, tag: &str) {
    let hour = w
        .get_resource::<engine::world::GameClock>()
        .map(|c| (c.day(), c.hour()));
    let s = crate::street::summary(w);
    tracing::info!("tour {tag}: (day, hour) {hour:?}; {s}");
}

/// A point of the dancing ground's frame behind the shrine (its middle at the origin, +Z out
/// away from the lane), world (round 57).
fn ground_at(w: &World, x: f64, z: f64) -> DVec3 {
    crate::dancing::point(w.resource::<stage::Site>(), x, 0.0, z)
}

/// The hero `out` m outside the dance's ring on the side toward `toward` (the ground's frame),
/// facing in, the camera behind them.
fn hero_by_the_ring(w: &mut World, toward: [f64; 2], out: f64, boom: f32, pitch: f32) {
    let mid = ground_at(w, 0.0, 0.0);
    let ring = crate::dancing::rings(w).first().copied();
    if ring.is_none() {
        tracing::warn!("tour: no dance on the ground");
    }
    let (at, r) = ring.map_or((mid, 1.5), |r| (r.at, r.radius));
    let dir = (ground_at(w, toward[0], toward[1]) - mid)
        .with_y(0.0)
        .normalize_or(DVec3::Z);
    let feet = DVec3::new(at.x, mid.y, at.z) + dir * (r + out);
    hero_at(w, feet, (-dir).as_vec3(), boom, pitch);
}

/// The hero at the dance: `doing` begun (a warning if it can't be).
fn join_the_dance(w: &mut World, doing: crate::dancing::Doing) {
    let Some(h) = hero(w) else { return };
    if !crate::dancing::start(w, h, doing) {
        tracing::warn!("tour: couldn't {doing:?} at the dance");
    }
}

/// The dance, who is in it and on their places, the hero's tune and coins (round 57).
fn log_dance(w: &mut World, tag: &str) {
    let hour = w
        .get_resource::<engine::world::GameClock>()
        .map(|c| (c.day(), c.hour()));
    let chits = hero(w)
        .and_then(|h| w.get::<engine_rpg::Belongings>(h))
        .map(|b| b.chits);
    let s = crate::dancing::summary(w);
    tracing::info!("tour {tag}: (day, hour) {hour:?}; chits {chits:?}; {s}");
}

/// A point of the West End chapel's frame (its middle on the ground, +Z out of its door toward
/// the lane), world (round 58).
fn chapel_at(w: &World, x: f64, z: f64) -> DVec3 {
    crate::chapel::point(w.resource::<stage::Site>(), x, 0.0, z)
}

/// One of the valley's people by their record's id.
fn person(w: &mut World, id: &str) -> Option<Entity> {
    let mut q = w.query::<(Entity, &crate::people::Person)>();
    q.iter(w).find(|(_, p)| p.id == id).map(|(e, _)| e)
}

/// `who` set down at `at` (their feet), facing `look`.
fn put(w: &mut World, who: Entity, at: DVec3, look: DVec3) {
    let d = (look - at).with_y(0.0);
    let t = Transform::from_translation(at)
        .with_rotation(Quat::from_rotation_y((-d.x).atan2(-d.z) as f32));
    w.entity_mut(who).insert((t, GlobalTransform::from(t)));
}

/// The clock on to `hour` today (never back).
fn clock_to(w: &mut World, hour: f64) {
    if let Some(mut c) = w.get_resource_mut::<engine::world::GameClock>() {
        let ahead = hour - c.hour();
        if ahead > 0.0 {
            c.seconds += ahead * 3600.0;
        }
    }
}

/// The congregation in the seats the service gave them, facing the altar, and the priest
/// before it (the shots can't wait for all of them to file in).
fn seat_them(w: &mut World) {
    let Some((c, r)) = crate::chapel::service(w) else {
        tracing::warn!("tour: no service in the chapel");
        return;
    };
    for (who, seat, _) in &r.seated {
        let at = c.seats[*seat].0;
        if w.get::<Transform>(*who).is_some() {
            put(w, *who, at, at + c.ahead);
        }
    }
    if let Some(p) = r.priest
        && w.get::<Transform>(p).is_some()
    {
        put(w, p, c.altar, c.altar - c.ahead);
    }
}

/// The hero takes the free seat in the pews nearest them (a warning if they can't).
fn take_a_seat(w: &mut World) {
    let Some(h) = hero(w) else { return };
    if !crate::chapel::sit(w, h) {
        tracing::warn!("tour: couldn't take a seat in the chapel");
    }
}

/// The chapel's service, the congregation, the hero's pew and the bell (round 58).
fn log_chapel(w: &mut World, tag: &str) {
    let hour = w
        .get_resource::<engine::world::GameClock>()
        .map(|c| (c.day(), c.hour()));
    let s = crate::chapel::summary(w);
    tracing::info!("tour {tag}: (day, hour) {hour:?}; {s}");
}

/// The wedding party coming up from the dancing ground to the lychgate, Mother Agnet waiting on
/// the path before the porch (round 59).
fn guests_arrive(w: &mut World) {
    let gate = chapel_at(w, 0.0, 9.8);
    for (id, x, z) in [
        ("corwen", 0.6, 12.4),
        ("lark", -0.5, 12.6),
        ("cobb", -2.6, 14.4),
        ("fenwick", -3.3, 15.4),
        ("harl", 2.9, 14.6),
        ("garr", 2.0, 15.9),
        ("hesse", 1.0, 16.6),
        ("ilse", -1.5, 16.0),
        ("mira", -2.4, 17.0),
    ] {
        let at = chapel_at(w, x, z);
        match person(w, id) {
            Some(e) => put(w, e, at, gate),
            None => tracing::warn!("tour: no {id}"),
        }
    }
    if let Some(agnet) = person(w, "agnet") {
        let at = chapel_at(w, 0.3, 7.6);
        let out = chapel_at(w, 0.3, 12.0);
        put(w, agnet, at, out);
    }
}

/// The wedding party set in their places before the church door, as NPC AI places them (the
/// shots can't wait for them all to walk there): the couple face to face either side of the
/// way out, the priest behind them, the guests in a half ring before them.
fn into_places(w: &mut World) {
    use engine_npc::wedding::{COUPLE_SIDE_M, PRIEST_BACK_M, RING_M, RING_ROW, Role, Weddings};
    let Some(u) = crate::wedding::current(w) else {
        return;
    };
    let (door, out) = u.way.at(0.0);
    let right = DVec3::new(-out.z, 0.0, out.x);
    let people: Vec<Entity> = {
        let mut q = w.query_filtered::<Entity, With<crate::people::Person>>();
        q.iter(w).collect()
    };
    for e in people {
        let Some(role) = w.get_resource::<Weddings>().and_then(|ws| ws.role(e)) else {
            continue;
        };
        let (at, look) = match role {
            Role::Priest => {
                let at = door - out * PRIEST_BACK_M;
                (at, at + out)
            }
            Role::Couple(k) => {
                let side = if k == 0 { -1.0 } else { 1.0 };
                (door + right * side * COUPLE_SIDE_M, door)
            }
            Role::Guest(k) => {
                let row = (k / RING_ROW) % 2;
                let j = k % RING_ROW;
                let a = std::f64::consts::PI * (0.1 + 0.8 * (j as f64 + 0.5) / RING_ROW as f64);
                let way = -right * a.cos() + out * a.sin();
                (door + way * RING_M[row], door)
            }
        };
        put(w, e, at, look);
    }
}

/// The wedding at the West End chapel, the banns, the grain, the bell and the hero (round 59).
fn log_wedding(w: &mut World, tag: &str) {
    let hour = w
        .get_resource::<engine::world::GameClock>()
        .map(|c| (c.day(), c.hour()));
    let s = crate::wedding::summary(w);
    tracing::info!("tour {tag}: (day, hour) {hour:?}; {s}");
}

/// The West End lane at night from its west end, looking up it past the houses (round 75).
fn night_lane(w: &mut World) {
    at_lane(w, [-27.0, 0.0], [1.0, 0.0], 3.4, -0.02);
}

fn log_onguard(w: &mut World, tag: &str) {
    let hour = w
        .get_resource::<engine::world::GameClock>()
        .map(|c| c.hour());
    let s = crate::onguard::summary(w);
    let c = crate::cries::summary(w);
    tracing::info!("tour {tag}: hour {hour:?}; {s}; cries: {c}");
}

/// The hero in the West End lane, `x` m up it, looking up it: near enough that the West End's
/// folk (and the market's, 100 m off) are not left at rest beyond the hero's range while a
/// step waits on them; a tour started at the farm has the hero 230 m away (round 73).
fn in_the_west_end(w: &mut World, x: f64) {
    let me = on_ground(w, lane_pt(w, x, 0.0));
    let ahead = lane_pt(w, x + 1.0, 0.0) - lane_pt(w, x, 0.0);
    hero_at(w, me, ahead.as_vec3(), 3.0, 0.06);
}

/// The hero a pace and a half before Fenwick the crier, facing him (round 73).
fn by_fenwick(w: &mut World) -> bool {
    let Some(f) = person(w, crate::goodword::CRIER) else {
        return false;
    };
    let Some(t) = w.get::<Transform>(f).copied() else {
        return false;
    };
    let ahead = (t.rotation * Vec3::NEG_Z)
        .as_dvec3()
        .with_y(0.0)
        .normalize_or(DVec3::Z);
    let me = t.translation + ahead * 1.5;
    hero_at(w, me, (-ahead).as_vec3(), 2.8, 0.06);
    true
}

fn log_goodword(w: &mut World, tag: &str) {
    let hour = w
        .get_resource::<engine::world::GameClock>()
        .map(|c| c.hour());
    let s = crate::goodword::summary(w);
    let c = crate::cries::summary(w);
    tracing::info!("tour {tag}: hour {hour:?}; {s}; cries: {c}");
}

/// Fenwick the crier kept three paces beside the West End's cross until his bell, so his
/// walk to it is short; and an hour's cry that went by without one (nobody free to cry it,
/// or the crier giving up on the way) is due again while its hour lasts (round 76).
fn crier_by_the_cross(w: &mut World) {
    use engine::world::smart::{SpotKind, UseSpot};
    use engine_npc::crier::{CROSS_KIND, CRY_H, LATE_H};
    let mut q = w.query::<(&UseSpot, &GlobalTransform)>();
    let cross = q
        .iter(w)
        .find(|(s, _)| matches!(&s.kind, SpotKind::Other(k) if k == CROSS_KIND))
        .map(|(_, t)| {
            let f = t.forward();
            let f = DVec3::new(f.x as f64, 0.0, f.z as f64).normalize_or(DVec3::Z);
            (t.translation(), f)
        });
    if let Some((at, facing)) = cross
        && let Some(f) = person(w, crate::goodword::CRIER)
    {
        let right = DVec3::new(-facing.z, 0.0, facing.x);
        let me = on_ground(w, at + right * 3.0);
        put(w, f, me, at + facing * 4.0);
    }
    let Some((day, hour)) = w
        .get_resource::<engine::world::GameClock>()
        .map(|c| (c.day(), c.hour()))
    else {
        return;
    };
    if let Some(mut c) = w.get_resource_mut::<engine_npc::crier::Criers>()
        && c.cry.is_none()
        && let Some(k) = (0..CRY_H.len()).find(|&k| (CRY_H[k]..CRY_H[k] + LATE_H).contains(&hour))
        && c.cried.contains(&(day, k))
    {
        c.cried.retain(|&d| d != (day, k));
    }
}

/// Waits for the crier's bell, Fenwick kept by the cross till then; then the hero at the
/// back of the crowd (round 76).
fn wait_for_the_cry(w: &mut World) -> bool {
    if the_cry(w).is_some() {
        return in_the_crowd(w);
    }
    crier_by_the_cross(w);
    false
}

/// The crier's cry under way: where he stands and the way he faces (round 72).
fn the_cry(w: &World) -> Option<(Entity, DVec3, DVec3)> {
    w.get_resource::<engine_npc::crier::Criers>()
        .and_then(|c| c.crying().map(|c| (c.crier, c.at, c.facing)))
}

/// The hero at the back of the crowd before the cross, looking at the crier.
fn in_the_crowd(w: &mut World) -> bool {
    let Some((_, at, facing)) = the_cry(w) else {
        return false;
    };
    let right = DVec3::new(-facing.z, 0.0, facing.x);
    let me = at + facing * 6.4 + right * 1.6;
    let look = at + DVec3::Y * 1.3;
    hero_at(w, me, (look - me).as_vec3(), 3.0, 0.05);
    true
}

/// The crier's stage now, by name.
fn cry_stage(w: &World) -> String {
    w.get_resource::<engine_npc::crier::Criers>()
        .and_then(|c| c.crying().map(|c| format!("{:?}", c.stage)))
        .unwrap_or_default()
}

/// A wall being limewashed: the hero a pace behind the one at it, facing the wall.
fn by_the_limewash(w: &mut World) -> bool {
    let Some((_, wall, done)) = crate::limewashing::at_it(w).into_iter().next() else {
        return false;
    };
    let (mine, face) = crate::limewashing::place(&wall, done);
    let me = mine + wall.out * 0.9;
    hero_at(w, me, face.as_vec3(), 3.0, 0.06);
    true
}

fn log_cries(w: &mut World, tag: &str) {
    let hour = w
        .get_resource::<engine::world::GameClock>()
        .map(|c| c.hour());
    let s = crate::cries::summary(w);
    let l = crate::limewashing::summary(w);
    tracing::info!("tour {tag}: hour {hour:?}; {s}; limewash: {l}");
}

/// The Valley's old folk, spawned if the shots run without the villagers (round 71).
fn old_folk(w: &mut World) {
    for id in ["bryn", "fenwick"] {
        if person(w, id).is_none() {
            call(w, "game.people", json!({"spawn": id}));
        }
    }
}

/// A bench with the old folk sat on it and room beside them: the bench, the free seat and
/// the way it faces.
fn old_folk_out(w: &World) -> Option<(usize, DVec3, DVec3)> {
    crate::rumours::on_the_benches(w)
        .into_iter()
        .find_map(|(b, v)| {
            let (at, face) = crate::rumours::free_seat(w, b, &v)?;
            Some((b, at, face))
        })
}

/// The hero out in the lane before the old folk's bench, looking at them.
fn view_the_old_bench(w: &mut World) -> bool {
    let Some((_, at, face)) = old_folk_out(w) else {
        return false;
    };
    let right = DVec3::new(-face.z, 0.0, face.x);
    let me = at + face * 3.2 + right * 1.4;
    let look = at + DVec3::Y * 0.8;
    hero_at(w, me, (look - me).as_vec3(), 3.0, 0.06);
    true
}

/// The hero a step out before the free seat beside them, facing it.
fn by_the_old_bench(w: &mut World) -> bool {
    let Some((_, at, face)) = old_folk_out(w) else {
        return false;
    };
    let me = at + face * 1.2;
    hero_at(w, me, (-face).as_vec3(), 2.8, 0.08);
    true
}

/// The barrow on the map: the sheet open on the West End and the lake flats south of the farm,
/// the hero and the barrow both on it.
fn map_the_barrow(w: &mut World) {
    engine_ui::screens::hide_all(w, &["rpg_hud"], true);
    w.resource_mut::<crate::map::MapState>().world = false;
    crate::map::open(w);
    let site = *w.resource::<stage::Site>();
    let me = hero(w)
        .and_then(|h| w.get::<Transform>(h).map(|t| t.translation))
        .map_or(DVec3::ZERO, |p| site.local(p));
    let barrow = crate::barrow::BARROW;
    let mid = (me + barrow) * 0.5;
    let span = ((me - barrow).with_y(0.0).length() * 1.7).max(220.0) as f32;
    map_view(w, mid, span);
}

fn log_rumours(w: &mut World, tag: &str) {
    let hour = w
        .get_resource::<engine::world::GameClock>()
        .map(|c| c.hour());
    let s = crate::rumours::summary(w);
    tracing::info!("tour {tag}: hour {hour:?}; {s}");
}

/// The West End's folk on their way home from work when the rain comes on, spawned if the
/// shots run without the villagers (round 70).
fn homecomers(w: &mut World) {
    craftsfolk(w);
    for id in [
        "cobb", "lark", "wat", "ash", "tobb", "bee", "fenwick", "edric", "pell",
    ] {
        if person(w, id).is_none() {
            call(w, "game.people", json!({"spawn": id}));
        }
    }
}

/// A doorway with folk under its lintel and a place free there: the doorway and the place.
fn a_doorway_in_use(w: &World) -> Option<(engine_npc::showers::Cover, DVec3)> {
    use engine_npc::showers::{SLOTS, Showers, Stage};
    let s = w.get_resource::<Showers>()?;
    s.covers.iter().find_map(|c| {
        let house = crate::shelter::house_of(c);
        let under = s
            .caught
            .iter()
            .filter(|x| x.door == house && matches!(x.stage, Stage::Under(_)))
            .count();
        if under == 0 {
            return None;
        }
        let free = (0..SLOTS).map(|k| crate::shelter::place(c, k)).find(|at| {
            s.caught
                .iter()
                .all(|x| (x.at - *at).with_y(0.0).length() > crate::shelter::TAKEN_M)
        })?;
        Some((c.clone(), free))
    })
}

/// The hero out in the street before a doorway with folk sheltering in it, looking at them.
fn view_the_doorway(w: &mut World) -> bool {
    let Some((c, _)) = a_doorway_in_use(w) else {
        return false;
    };
    let right = DVec3::new(-c.out.z, 0.0, c.out.x);
    let me = c.door + c.out * 3.4 + right * 1.2;
    let look = crate::shelter::place(&c, 0) + DVec3::Y * 1.0;
    hero_at(w, me, (look - me).as_vec3(), 2.8, 0.06);
    true
}

/// The hero a step or two out from that doorway, facing it.
fn before_the_doorway(w: &mut World) -> bool {
    let Some((c, _)) = a_doorway_in_use(w) else {
        return false;
    };
    let me = c.door + c.out * 1.5;
    let look = crate::shelter::place(&c, 0) + DVec3::Y * 1.0;
    hero_at(w, me, (look - me).as_vec3(), 2.6, 0.08);
    true
}

/// One sheeting a woodpile as the storm brews: who, where it stands and the way to the pile.
fn sheeting_now(w: &World) -> Option<(Entity, DVec3, DVec3)> {
    let s = w.get_resource::<engine_npc::storm::Storm>()?;
    s.tasks.iter().find_map(|t| match t.job {
        engine_npc::storm::Job::Cover { .. } if t.began.is_some() => Some((t.who, t.at, t.face)),
        _ => None,
    })
}

/// The hero beside one sheeting a woodpile, facing the pile with them.
fn beside_the_sheeter(w: &mut World) -> bool {
    let Some((_, at, face)) = sheeting_now(w) else {
        return false;
    };
    let right = DVec3::new(-face.z, 0.0, face.x);
    let me = at + right * 1.1 - face * 0.2;
    hero_at(w, me, face.as_vec3(), 2.8, 0.1);
    true
}

fn log_weather(w: &mut World, tag: &str) {
    let hour = w
        .get_resource::<engine::world::GameClock>()
        .map(|c| c.hour());
    let s = crate::shelter::summary(w);
    tracing::info!("tour {tag}: hour {hour:?}; {s}");
}

/// The West End's craftsfolk and the households who sit out of an evening, spawned if the
/// shots run without the villagers (round 69).
fn craftsfolk(w: &mut World) {
    for id in [
        "brannoc", "ilse", "hesse", "garr", "corin", "mira", "bryn", "aldous", "gerda", "una",
        "orm", "hild", "col",
    ] {
        if person(w, id).is_none() {
            call(w, "game.people", json!({"spawn": id}));
        }
    }
}

/// A craft's work and its pitch, set out or not.
fn work_of(
    w: &World,
    craft: engine_npc::crafts::Craft,
) -> Option<(engine_npc::crafts::Work, engine_npc::crafts::Pitch)> {
    let c = w.get_resource::<engine_npc::crafts::Crafts>()?;
    c.works
        .iter()
        .filter(|x| x.craft == craft)
        .find_map(|x| Some((x.clone(), c.pitches.get(&x.room)?.clone()?)))
}

/// A craft at work before its door, with `made` pieces by the wall at least (the shots can't
/// wait the hours they take).
fn at_work_with(w: &mut World, craft: engine_npc::crafts::Craft, made: u8) -> bool {
    let Some((work, _)) = work_of(w, craft) else {
        return false;
    };
    if !(work.laid && work.stage == engine_npc::crafts::Stage::Working) {
        return false;
    }
    if let Some(mut c) = w.get_resource_mut::<engine_npc::crafts::Crafts>()
        && let Some(x) = c.works.iter_mut().find(|x| x.room == work.room)
    {
        x.made = x.made.max(made.min(craft.most()));
    }
    true
}

fn potter_at_work(w: &mut World) -> bool {
    at_work_with(w, engine_npc::crafts::Craft::Potter, 5)
}

fn carpenter_at_work(w: &mut World) -> bool {
    at_work_with(w, engine_npc::crafts::Craft::Joiner, 3)
}

/// The potter's work left out while he is in at his dinner.
fn potter_at_dinner(w: &mut World) -> bool {
    work_of(w, engine_npc::crafts::Craft::Potter)
        .is_some_and(|(x, _)| x.laid && x.made > 0 && x.stage == engine_npc::crafts::Stage::Inside)
}

/// The hero `back` m out from a craft's work and a step to one side, looking at it.
fn view_work(w: &mut World, craft: engine_npc::crafts::Craft, back: f64) -> bool {
    let Some((_, p)) = work_of(w, craft) else {
        return false;
    };
    let right = DVec3::new(-p.out.z, 0.0, p.out.x) * p.side;
    let look = (p.piece() + crate::workfront::goods(&p)) * 0.5;
    let me = p.door + p.out * back + right * (engine_npc::crafts::PITCH_ALONG_M + 1.4);
    hero_at(w, me, (look - me).as_vec3(), 2.8, 0.06);
    true
}

/// The hero before what a craft has set by the wall, facing it.
fn at_the_goods(w: &mut World, craft: engine_npc::crafts::Craft) -> bool {
    let Some((_, p)) = work_of(w, craft) else {
        return false;
    };
    let g = crate::workfront::goods(&p);
    let me = DVec3::new(g.x, p.door.y, g.z) + p.out * 1.0;
    hero_at(w, me, (g - me).as_vec3(), 2.4, 0.08);
    true
}

/// The hero at the saw's far end across the carpenter's trestles.
fn at_the_saw(w: &mut World) -> bool {
    let Some((_, p)) = work_of(w, engine_npc::crafts::Craft::Joiner) else {
        return false;
    };
    let (at, face) = crate::workfront::saw_end(&p);
    hero_at(w, at, face.as_vec3(), 2.6, 0.08);
    true
}

fn log_crafts(w: &mut World, tag: &str) {
    let hour = w
        .get_resource::<engine::world::GameClock>()
        .map(|c| c.hour());
    let s = crate::workfront::summary(w);
    tracing::info!("tour {tag}: hour {hour:?}; {s}");
}

/// A house sat out with room on its bench: the house, the free seat and the way it faces.
fn a_bench_with_room(w: &World) -> Option<(String, DVec3, DVec3)> {
    crate::doorstep::sat_out(w)
        .into_iter()
        .find_map(|(house, v)| {
            let (at, face) = crate::doorstep::free_seat(w, &house, &v)?;
            Some((house, at, face))
        })
}

/// The hero a little out before a bench with room on it, looking at the household sat out.
fn by_the_bench(w: &mut World) -> bool {
    let Some((_, at, face)) = a_bench_with_room(w) else {
        return false;
    };
    let me = at + face * 1.3;
    hero_at(w, me, (-face).as_vec3(), 3.0, 0.1);
    true
}

/// One of the household on the bench by the hero has heard of Col Fenner's theft at the
/// market, so the evening has news.
fn tell_of_col(w: &mut World) {
    let col = person(w, "col");
    let sitter = {
        let w: &World = w;
        a_bench_with_room(w).and_then(|(house, ..)| {
            crate::doorstep::sat_out(w)
                .into_iter()
                .find(|(h, _)| *h == house)
                .and_then(|(_, v)| v.first().map(|s| s.who))
        })
    };
    let (Some(col), Some(sitter)) = (col, sitter) else {
        return;
    };
    let since = w.resource::<Time>().elapsed_secs_f64();
    if let Some(mut word) = w.get_resource_mut::<engine_npc::word::Word>() {
        word.learn(
            sitter,
            engine_npc::word::Known {
                culprit: col,
                crime: engine_npc::law::Crime::Theft,
                firsthand: false,
                since,
            },
        );
    }
}

fn log_doorstep(w: &mut World, tag: &str) {
    let hour = w
        .get_resource::<engine::world::GameClock>()
        .map(|c| c.hour());
    let s = crate::doorstep::summary(w);
    tracing::info!("tour {tag}: hour {hour:?}; {s}");
}

/// The bakers and the West End households who send round for bread, spawned if the shots run
/// without the villagers (round 68).
fn bakers(w: &mut World) {
    for id in ["rolf", "ama", "hesse", "mira", "bryn", "bee", "una"] {
        if person(w, id).is_none() {
            call(w, "game.people", json!({"spawn": id}));
        }
    }
}

/// The bakery's board, open with loaves on it, and its front.
fn bread_board(w: &World) -> Option<(engine_npc::shops::Shop, engine_npc::shops::Front)> {
    crate::shopfront::boards(w)
        .into_iter()
        .find(|(s, _)| s.ware == engine_npc::shops::Ware::Bread)
}

/// The hero `back` m out from the bakery's board and a step to one side, looking at it.
fn view_bread_board(w: &mut World, back: f64) -> bool {
    let Some((_, f)) = bread_board(w) else {
        return false;
    };
    let right = DVec3::new(-f.out.z, 0.0, f.out.x) * f.side;
    let me = f.board() + f.out * back + right * 1.2;
    let look = f.wares();
    hero_at(w, me, (look - me).as_vec3(), 2.6, 0.04);
    true
}

/// The hero at a buyer's place `k` before the bakery's board, facing it.
fn at_the_bread_board(w: &mut World, k: usize) -> bool {
    let Some((_, f)) = bread_board(w) else {
        return false;
    };
    let me = f.slot(k);
    let look = f.wares();
    hero_at(w, me, (look - me).as_vec3(), 2.4, 0.06);
    true
}

/// The bakery's keeper stood at its board.
fn baker_out(w: &mut World) -> bool {
    bread_board(w).is_some_and(|(s, _)| s.stage == engine_npc::shops::KeepStage::Tending)
}

/// The bakery's keeper at its board handing another their loaf.
fn baker_serving(w: &mut World) -> bool {
    use engine_npc::shops::{BuyStage, Shops};
    let Some((s, _)) = bread_board(w) else {
        return false;
    };
    baker_out(w)
        && w.get_resource::<Shops>().is_some_and(|x| {
            x.buyers
                .iter()
                .any(|b| b.room == s.room && matches!(b.stage, BuyStage::Served { .. }))
        })
}

fn log_boards(w: &mut World, tag: &str) {
    let hour = w
        .get_resource::<engine::world::GameClock>()
        .map(|c| c.hour());
    let s = crate::shopfront::summary(w);
    tracing::info!("tour {tag}: hour {hour:?}; {s}");
}

/// The inn's evening drinkers (round 67): sat in the common room from seven or so till ten,
/// of eight households.
const INN_FOLK: [&str; 9] = [
    "shepherd",
    "fisherman",
    "tobb",
    "garr",
    "orm",
    "harl",
    "corwen",
    "aldous",
    "arena_trainer",
];

/// The drinkers and the innkeeper, spawned in the common room if the shots run without the
/// villagers (round 67): at the tables' places, the innkeeper behind the bar.
fn inn_folk(w: &mut World) {
    let places = [
        (-4.6, -1.825),
        (-3.8, -2.575),
        (-1.8, -1.825),
        (-1.0, -2.575),
        (-2.2, 0.625),
        (-1.4, 1.375),
        (-4.6, -2.575),
        (-1.0, -1.825),
        (-2.2, 1.375),
    ];
    for (id, (x, z)) in INN_FOLK.into_iter().zip(places) {
        if person(w, id).is_none() {
            let at = inn(w, x, z);
            call(
                w,
                "game.people",
                json!({"spawn": id, "at": [at.x, at.y, at.z]}),
            );
        }
    }
    if person(w, "innkeeper").is_none() {
        let at = inn(w, 1.35, -0.6);
        call(
            w,
            "game.people",
            json!({"spawn": "innkeeper", "at": [at.x, at.y, at.z]}),
        );
    }
}

/// Would NPC AI let the common room come to blows on night `night` (it doesn't every night:
/// one in three it keeps the peace, by the room and the night)?
fn a_brawling_night(night: u64) -> bool {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (crate::tavern::COMMON, night as i64, "brawl").hash(&mut h);
    !h.finish().is_multiple_of(3)
}

/// Sleeps the clock on to `hour` of the next evening the common room may come to blows (an
/// evening's night is its day's: hour past noon).
fn to_a_brawling_night(w: &mut World, hour: f64) {
    close_menus(w);
    let Some(clock) = w.get_resource::<engine::world::GameClock>().copied() else {
        return;
    };
    let now = clock.total_hours();
    let Some(day) = (clock.day()..clock.day() + 8)
        .find(|&d| d as f64 * 24.0 + hour > now + 0.01 && a_brawling_night(d))
    else {
        return;
    };
    let hours = day as f64 * 24.0 + hour - now;
    w.write_message(engine::world::WaitRequest { hours });
    if let Some(h) = hero(w)
        && let Some(mut n) = w.get_mut::<engine_rpg::survival::Needs>(h)
    {
        n.sleeping_h = hours;
    }
}

/// So much ale in one of the drinkers.
fn pour_into(w: &mut World, id: &str, ale: f32) {
    let Some(e) = person(w, id) else { return };
    if let Some(mut t) = w.get_resource_mut::<engine_npc::tavern::Taverns>() {
        t.pour(e, ale);
    }
}

/// The common room's brawl begun: moved to the clear floor between the hearth and the north
/// table, where the ring has room (they'd square up over a table where they sat), and left to
/// run its course (the innkeeper not parting it: the shots want one down). False till then.
fn tidy_brawl(w: &mut World) -> bool {
    let at = inn(w, -4.2, 0.6);
    let Some(mut t) = w.get_resource_mut::<engine_npc::tavern::Taverns>() else {
        return false;
    };
    let Some(b) = t
        .brawls
        .iter_mut()
        .find(|b| b.room == crate::tavern::COMMON)
    else {
        return false;
    };
    if b.keeper.is_some() || b.at.distance(at) > 0.01 {
        b.keeper = None;
        b.at = DVec3::new(at.x, b.at.y.min(at.y), at.z);
    }
    true
}

/// One of the evening's drinkers out of doors, weaving home within 25 m of the tavern.
fn weaving_home(w: &mut World) -> bool {
    let door = inn(w, -3.5, -4.0);
    let tipsy: Vec<Entity> = w
        .get_resource::<engine_npc::tavern::Taverns>()
        .map(|t| {
            t.ale
                .iter()
                .filter(|a| t.drunk(a.0) >= 0.15)
                .map(|a| a.0)
                .collect()
        })
        .unwrap_or_default();
    tipsy.into_iter().any(|e| {
        let Some(p) = w.get::<Transform>(e).map(|t| t.translation) else {
            return false;
        };
        p.distance(door) < 25.0 && crate::owned::room_at(w, p).is_none()
    })
}

fn log_alehouse(w: &mut World, tag: &str) {
    let hour = w
        .get_resource::<engine::world::GameClock>()
        .map(|c| c.hour());
    let s = crate::alehouse::summary(w);
    tracing::info!("tour {tag}: hour {hour:?}; {s}");
}

/// The West End's homemakers, spawned if the shots run without the villagers (round 66).
fn homemakers(w: &mut World) {
    for id in crate::washday::HOMEMAKERS {
        if person(w, id).is_none() {
            call(w, "game.people", json!({"spawn": id}));
        }
    }
}

/// How many of the washes under way `keep`.
fn wash_count(w: &mut World, keep: fn(&World, &engine_npc::laundry::Wash) -> bool) -> usize {
    let w: &World = w;
    w.get_resource::<engine_npc::laundry::Laundry>()
        .map_or(0, |l| l.washes().iter().filter(|x| keep(w, x)).count())
}

/// A wash being pegged out: its washer, its line's ends and the way out from the house.
fn pegging_now(w: &mut World) -> Option<(Entity, [DVec3; 2], DVec3)> {
    let w: &World = w;
    let l = w.get_resource::<engine_npc::laundry::Laundry>()?;
    l.washes()
        .iter()
        .find(|x| crate::washday::pegging(w, x))
        .and_then(|x| Some((x.washer, x.yard.line?, x.yard.out)))
}

/// The hero `back` m out from a line's middle, a little to one side, looking at it.
fn view_line(w: &mut World, line: [DVec3; 2], out: DVec3, back: f64) {
    let mid = (line[0] + line[1]) * 0.5;
    let side = (line[1] - line[0]).with_y(0.0).normalize_or(DVec3::X);
    let me =
        DVec3::new(mid.x, mid.y - engine_npc::laundry::LINE_Y, mid.z) + out * back - side * 1.2;
    let look = mid - DVec3::Y * 0.4;
    hero_at(w, me, (look - me).as_vec3(), 2.8, 0.08);
}

/// The hero a step along the line from the one pegging out, facing the line.
fn beside_the_washer(w: &mut World) {
    let Some((washer, line, out)) = pegging_now(w) else {
        return;
    };
    let Some(at) = w.get::<Transform>(washer).map(|t| t.translation) else {
        return;
    };
    let side = (line[1] - line[0]).with_y(0.0).normalize_or(DVec3::X);
    hero_at(w, at + side * 1.1, out.as_vec3(), 2.6, 0.1);
}

/// The hero at a shirt or smock on a line left out, facing it.
fn by_a_shirt(w: &mut World) {
    let at = {
        let w: &World = w;
        w.get_resource::<engine_npc::laundry::Laundry>()
            .and_then(|l| {
                l.washes().iter().filter(|x| x.out()).find_map(|x| {
                    (0..x.hung.min(x.pieces.len()))
                        .find(|&k| crate::washday::wearable(x.pieces[k].size))
                        .map(|k| (x.pieces[k].at, x.yard.door.y, x.yard.out))
                })
            })
    };
    let Some((p, y, out)) = at else { return };
    let me = DVec3::new(p.x, y, p.z) - out * 0.6;
    hero_at(w, me, out.as_vec3(), 2.4, 0.1);
}

/// The hero across from the line the shirt was taken off, watching it come in.
fn watch_the_taken_line(w: &mut World) {
    let line = {
        let w: &World = w;
        let house = w
            .get_resource::<crate::washday::Washday>()
            .and_then(|d| d.taken.last().map(|t| t.house.clone()));
        w.get_resource::<engine_npc::laundry::Laundry>()
            .and_then(|l| {
                l.washes()
                    .iter()
                    .find(|x| Some(&x.house) == house.as_ref())
                    .and_then(|x| Some((x.yard.line?, x.yard.out)))
            })
    };
    match line {
        Some((line, out)) => view_line(w, line, out, 7.0),
        None => tracing::warn!("tour: no line the shirt came off"),
    }
}

/// Wash day: the washes, what the hero did (round 66).
fn log_washday(w: &mut World, tag: &str) {
    let hour = w
        .get_resource::<engine::world::GameClock>()
        .map(|c| (c.day(), c.hour()));
    let s = crate::washday::summary(w);
    tracing::info!("tour {tag}: (day, hour) {hour:?}; {s}");
}

/// The market's cutpurse, spawned if the shots run without the villagers (round 65).
fn col(w: &mut World) -> Option<Entity> {
    if person(w, crate::cutpurse::THIEF).is_none() {
        call(w, "game.people", json!({"spawn": crate::cutpurse::THIEF}));
    }
    person(w, crate::cutpurse::THIEF)
}

/// His animation param `name` is up (leaning).
fn col_does(w: &mut World, name: &str) -> bool {
    col(w)
        .and_then(|e| {
            w.get::<engine::world::animation::AnimationParams>(e)
                .map(|p| p.get(name) >= 0.99)
        })
        .unwrap_or(false)
}

/// What he is at (NPC AI's cutpurse).
fn col_job(w: &mut World) -> Option<engine_npc::cutpurse::Job> {
    let c = col(w)?;
    w.get_resource::<engine_npc::cutpurse::Cutpurses>()?.job(c)
}

/// The hero saw his lift (put so if the shot's angle missed it).
fn seen_it(w: &mut World) {
    if w.contains_resource::<crate::cutpurse::Witnessed>() {
        return;
    }
    let Some(c) = col(w) else { return };
    let mark = w
        .get_resource::<engine_npc::cutpurse::Cutpurses>()
        .and_then(|x| x.lifted.iter().rev().find(|l| l.0 == c).map(|l| l.1));
    let Some(mark) = mark else {
        tracing::warn!("tour: no lift to have seen");
        return;
    };
    let at = w.resource::<Time>().elapsed_secs_f64();
    w.insert_resource(crate::cutpurse::Witnessed {
        thief: c,
        mark,
        at,
        cried: false,
    });
}

/// The hero a step behind him as he runs, facing the way he goes.
fn behind_col(w: &mut World) {
    let Some(c) = col(w) else { return };
    let Some(at) = w.get::<Transform>(c).map(|t| t.translation) else {
        return;
    };
    let to = match col_job(w) {
        Some(engine_npc::cutpurse::Job::Fleeing { to, .. }) => to,
        _ => return,
    };
    let ahead = (to - at).with_y(0.0).normalize_or(DVec3::Z);
    let feet = w
        .get_resource::<stage::Site>()
        .map_or(at.y, |s| crate::busking::round(s, 0.0, 0.0).y);
    let me = DVec3::new(at.x, feet, at.z) - ahead * 1.1;
    hero_at(w, me, ahead.as_vec3(), 2.8, 0.1);
}

/// The cutpurse at work, the hue, and what the hero saw and did (round 65).
fn log_cutpurse(w: &mut World, tag: &str) {
    let hour = w
        .get_resource::<engine::world::GameClock>()
        .map(|c| (c.day(), c.hour()));
    let s = crate::cutpurse::summary(w);
    let b = crate::busking::summary(w);
    tracing::info!("tour {tag}: (day, hour) {hour:?}; {s}; {b}");
}

/// A point round the market's fountain (degrees round it, m out), on the paving (round 64).
fn market_at(w: &World, a_deg: f64, r: f64) -> DVec3 {
    crate::busking::round(w.resource::<stage::Site>(), a_deg, r)
}

/// The market's street players, spawned if the shots run without the villagers: the juggler,
/// the puppeteer.
fn players(w: &mut World) -> Vec<Entity> {
    crate::busking::PLAYERS
        .iter()
        .filter_map(|id| {
            if person(w, id).is_none() {
                call(w, "game.people", json!({"spawn": id}));
            }
            person(w, id)
        })
        .collect()
}

/// How many of the players sit (on a bench).
fn players_sit(w: &mut World) -> usize {
    players(w)
        .into_iter()
        .filter(|&e| {
            w.get::<engine::world::animation::AnimationParams>(e)
                .is_some_and(|p| p.get("sit") >= 0.99)
        })
        .count()
}

/// The strollers on the square.
fn strollers(w: &mut World) -> usize {
    w.query::<&engine_npc::crowd::CrowdAgent>().iter(w).count()
}

/// The market player `k`'s pitch (NPC AI hands them out in the order of the players' ids and
/// of the pitches' spots): where, and the way out over its crowd.
fn pitch_of(w: &mut World, k: usize) -> (DVec3, DVec3) {
    let mut q = w.query::<(Entity, &Name, &GlobalTransform)>();
    let mut pitches: Vec<(u32, DVec3, DVec3)> = q
        .iter(w)
        .filter(|(_, n, _)| n.as_str().starts_with(crate::busking::PITCH_NAME))
        .map(|(e, _, g)| {
            let f = (g.rotation() * Vec3::NEG_Z).as_dvec3().with_y(0.0);
            (e.index_u32(), g.translation(), f.normalize_or(DVec3::Z))
        })
        .collect();
    pitches.sort_by_key(|p| p.0);
    pitches
        .get(k % pitches.len().max(1))
        .map_or((market_at(w, 90.0, 13.0), DVec3::NEG_Z), |p| (p.1, p.2))
}

/// The show of `act` under way, if one is.
fn show_of(w: &World, act: engine_npc::busker::Act) -> Option<engine_npc::busker::Show> {
    w.get_resource::<engine_npc::busker::Busking>()?
        .shows
        .iter()
        .find(|s| s.act == act)
        .cloned()
}

/// How long the show of `act` has played (s; 0 unless it is playing).
fn playing_for(w: &World, act: engine_npc::busker::Act) -> f64 {
    let now = w.resource::<Time>().elapsed_secs_f64();
    match show_of(w, act).map(|s| s.stage) {
        Some(engine_npc::busker::Stage::Playing { since }) => now - since,
        _ => 0.0,
    }
}

/// The square's shows, its strollers and the hero's chit (round 64).
fn log_busking(w: &mut World, tag: &str) {
    let hour = w
        .get_resource::<engine::world::GameClock>()
        .map(|c| (c.day(), c.hour()));
    let s = crate::busking::summary(w);
    tracing::info!("tour {tag}: (day, hour) {hour:?}; {s}");
}

/// The West End's beggar, spawned if the shots run without the villagers (round 63).
fn abel(w: &mut World) -> Option<Entity> {
    if person(w, crate::alms::BEGGAR).is_none() {
        call(w, "game.people", json!({"spawn": crate::alms::BEGGAR}));
    }
    person(w, crate::alms::BEGGAR)
}

/// The beggar's animation param `name` is up (asleep, sat).
fn abel_does(w: &mut World, name: &str) -> bool {
    abel(w)
        .and_then(|e| {
            w.get::<engine::world::animation::AnimationParams>(e)
                .map(|p| p.get(name) >= 0.99)
        })
        .unwrap_or(false)
}

/// The beggar has asked the hero today already (`already`), or will when they come up.
fn asked_today(w: &mut World, already: bool) {
    let day = w
        .get_resource::<engine::world::GameClock>()
        .map_or(0, |c| c.day());
    let abel = person(w, crate::alms::BEGGAR);
    let mut a = w.resource_mut::<crate::alms::Asked>();
    a.day = day;
    a.by = if already {
        abel.into_iter().collect()
    } else {
        Vec::new()
    };
}

/// The beggar at his pitch, what the hero gave and their blessing (round 63).
fn log_alms(w: &mut World, tag: &str) {
    let hour = w
        .get_resource::<engine::world::GameClock>()
        .map(|c| (c.day(), c.hour()));
    let s = crate::alms::summary(w);
    tracing::info!("tour {tag}: (day, hour) {hour:?}; {s}");
}

/// A point of the West End building plot's frame (its middle on the ground, +Z its front toward
/// the lane, +X toward the timber stack), world (round 62).
fn plot_pt(w: &World, x: f64, y: f64, z: f64) -> DVec3 {
    let plot = w
        .get_resource::<crate::raising::ThePlot>()
        .map(|p| p.0.clone())
        .unwrap_or_else(|| crate::raising::plot_of(w));
    plot.world(DVec3::new(x, y, z))
}

/// The hero at the frame's point `at` (across, along) looking at its point `look`, the camera
/// behind them.
fn by_the_plot(w: &mut World, at: [f64; 2], look: [f64; 3], boom: f32, pitch: f32) {
    let me = plot_pt(w, at[0], 0.0, at[1]);
    let look = plot_pt(w, look[0], look[1], look[2]);
    hero_at(w, me, (look - me).as_vec3(), boom, pitch);
}

/// The raising under way: its phase, the heaves of the bent going up and the timbers being
/// carried.
fn raising_now(w: &World) -> Option<(engine_npc::raising::Phase, u32, usize)> {
    let r = w.get_resource::<engine_npc::raising::Raising>()?;
    r.runs
        .first()
        .map(|run| (run.phase, run.heaves, run.carries.len()))
}

/// The hero takes a rope at the second bent as soon as its crew go to their places, the camera
/// behind them to one side; true once they have hauled through three heaves.
fn on_the_rope(w: &mut World) -> bool {
    let Some(h) = hero(w) else { return false };
    if !w.contains_resource::<crate::raising::OnRope>() {
        let Some(work) = w
            .get_resource::<crate::raising::Works>()
            .and_then(|x| x.0.clone())
        else {
            return false;
        };
        if work.bent != Some(1) {
            return false;
        }
        let at = crate::raising::rope_place(&work.plot, 1);
        hero_at(
            w,
            at - work.plot.fwd * 1.2,
            work.plot.fwd.as_vec3(),
            3.0,
            0.12,
        );
        if !crate::raising::take_rope(w, h) {
            return false;
        }
        turn_camera(w, 0.75, 3.1, 0.1);
    }
    raising_now(w)
        .is_some_and(|(p, heaves, _)| p == engine_npc::raising::Phase::Heave(1) && heaves >= 3)
}

/// The plot, the frame, the raising and the hero on a rope (round 62).
fn log_raising(w: &mut World, tag: &str) {
    let hour = w
        .get_resource::<engine::world::GameClock>()
        .map(|c| (c.day(), c.hour()));
    let s = crate::raising::summary(w);
    tracing::info!("tour {tag}: (day, hour) {hour:?}; {s}");
}
/// A point of the West End lane's frame on the ground (round 61).
fn lane_pt(w: &World, x: f64, z: f64) -> DVec3 {
    w.resource::<stage::Site>().at(crate::village::lane(x, z))
}

/// The hero `back` m out from the first cook with the pot on (toward the lane) and `side` m
/// to their right, looking at the stand, the camera behind them. False while nobody cooks.
fn by_the_cook(w: &mut World, back: f64, side: f64, boom: f32, pitch: f32) -> bool {
    let Some((at, face)) = w
        .get_resource::<engine_npc::street::Cookouts>()
        .and_then(|c| {
            c.jobs
                .iter()
                .find(|j| matches!(j.stage, engine_npc::street::Stage::Cooking { .. }))
                .map(|j| (j.at, j.face))
        })
    else {
        return false;
    };
    let right = DVec3::new(-face.z, 0.0, face.x);
    let me = at - face * back + right * side;
    let look = at + face * 0.45;
    hero_at(w, me, (look - me).as_vec3(), boom, pitch);
    true
}

/// How many households sit at their supper out of doors.
fn suppers_eating(w: &mut World) -> usize {
    w.get_resource::<engine_npc::street::Cookouts>()
        .map_or(0, |c| {
            c.suppers
                .iter()
                .filter(|s| matches!(s.meal, engine_npc::street::Meal::Eating { .. }))
                .count()
        })
}

/// The supper being eaten the hero will sit down to: one with a place free if any, the most
/// at it.
fn the_supper(w: &World) -> Option<engine_npc::street::Supper> {
    w.get_resource::<engine_npc::street::Cookouts>()?
        .suppers
        .iter()
        .filter(|s| matches!(s.meal, engine_npc::street::Meal::Eating { .. }))
        .max_by_key(|s| (crate::suppers::free_place(s).is_some(), s.diners.len()))
        .cloned()
}

/// The hero `out` m out from that supper's table toward the lane and `along` m along it,
/// looking at it, the camera behind them. False without one.
fn by_a_supper(w: &mut World, out: f64, along: f64, boom: f32, pitch: f32) -> bool {
    let Some(s) = the_supper(w) else {
        return false;
    };
    let me = s.table + s.out * out + s.along * along;
    hero_at(w, me, (s.table - me).as_vec3(), boom, pitch);
    true
}

/// The hero just behind that supper's free place, facing the table; sat down to it a moment
/// later.
fn sit_at_supper(w: &mut World, boom: f32, pitch: f32) {
    let Some((_, at, face)) = the_supper(w).and_then(|s| crate::suppers::free_place(&s)) else {
        tracing::warn!("tour: no supper with a place free");
        return;
    };
    hero_at(w, at - face * 0.7, face.as_vec3(), boom, pitch);
    do_soon(w, 2, |w| {
        let sat = hero(w).is_some_and(|h| {
            crate::suppers::offer(w, h).is_some_and(|o| crate::suppers::sit_down(w, h, &o.home))
        });
        if !sat {
            tracing::warn!("tour: couldn't sit down to supper");
        }
    });
}

/// The camera's turn from behind the hero sat at a supper that keeps it on the lane's side of
/// the table: none with their back to the lane, half a turn facing it.
fn lane_side(w: &mut World) -> f32 {
    let me = hero(w)
        .and_then(|h| w.get::<Transform>(h))
        .map(|t| t.translation);
    let Some(g) = w.get_resource::<crate::suppers::Guest>() else {
        return 0.0;
    };
    let out = w
        .get_resource::<engine_npc::street::Cookouts>()
        .and_then(|c| c.suppers.iter().find(|s| s.home == g.home).map(|s| s.out));
    match (out, me) {
        (Some(out), Some(me)) if (me - g.at).dot(out) < 0.0 => std::f32::consts::PI,
        _ => 0.0,
    }
}

/// The cook stands, the cooking, the suppers and the hero at one (round 61).
fn log_supper(w: &mut World, tag: &str) {
    let hour = w
        .get_resource::<engine::world::GameClock>()
        .map(|c| (c.day(), c.hour()));
    let s = crate::suppers::summary(w);
    tracing::info!("tour {tag}: (day, hour) {hour:?}; {s}");
}

/// A point of the fire pit's frame on the green (its middle at the origin, the lane's axes: +X
/// along the lane toward the road, +Z out toward the chapel), world (round 60).
fn fire_at(w: &World, x: f64, z: f64) -> DVec3 {
    crate::firepit::point(w)
        + (Quat::from_rotation_y(crate::village::LANE_YAW.to_radians())
            * Vec3::new(x as f32, 0.0, z as f32))
        .as_dvec3()
}

/// How many of the town sit round the fire pit (round 60).
fn by_the_fire(w: &mut World) -> usize {
    crate::firepit::pit(w).map_or(0, |(k, _)| crate::firepit::sitters(w, k))
}

/// The hero on their seat at the fire pit on the side toward `toward` (the fire's frame),
/// facing the fire, the camera behind them; sat down a moment later.
fn sit_by_the_fire(w: &mut World, toward: [f64; 2], boom: f32, pitch: f32) {
    let Some((k, at)) = crate::firepit::pit(w) else {
        tracing::warn!("tour: no fire pit");
        return;
    };
    let yaw = w
        .get_resource::<engine_npc::street::Street>()
        .and_then(|s| s.pieces.get(k).map(|p| p.yaw))
        .unwrap_or(0.0);
    let me = fire_at(w, toward[0], toward[1]);
    let (seat, face) = crate::firepit::seat_for(at, yaw, me);
    hero_at(w, seat, face.as_vec3(), boom, pitch);
    do_soon(w, 2, |w| {
        if let Some(h) = hero(w)
            && !crate::firepit::sit(w, h)
        {
            tracing::warn!("tour: couldn't sit by the fire");
        }
    });
}

/// The fire pit, who sits round it, and the hero by it (round 60).
fn log_fire(w: &mut World, tag: &str) {
    let hour = w
        .get_resource::<engine::world::GameClock>()
        .map(|c| (c.day(), c.hour()));
    let s = crate::firepit::summary(w);
    tracing::info!("tour {tag}: (day, hour) {hour:?}; {s}");
}

/// The hero at the well, the bucket, the fire and the bucket line (round 54).
fn log_well(w: &mut World, tag: &str) {
    let hour = w
        .get_resource::<engine::world::GameClock>()
        .map(|c| c.hour());
    let water = crate::wells::summary(w);
    tracing::info!("tour {tag}: hour {hour:?}; {water}");
}

/// Halfbell's chopping block and woodpile (round 53).
const WOOD_BLOCK: &str = "halfbell chopping block";
const WOOD_PILE: &str = "halfbell woodpile";

/// A point in Halfbell's yard by the chopping block: `across` m east of where one splitting
/// on it stands, `along` m on toward the block and the pile (north, +) or back (−).
fn wood_spot(w: &World, across: f64, along: f64) -> DVec3 {
    let [x, _, z] = crate::halfbell::CHOPPING_BLOCK;
    let stand = z - f64::from(engine_anim::build::humanoid::BLOCK_AHEAD);
    w.resource::<stage::Site>()
        .at(crate::halfbell::HALFBELL + DVec3::new(x + across, 0.0, stand + along))
}

/// The hero at the block, the split wood and the pile (round 53).
fn log_wood(w: &mut World, tag: &str) {
    let hour = w
        .get_resource::<engine::world::GameClock>()
        .map(|c| c.hour());
    let wood = crate::woodcut::summary(w);
    tracing::info!("tour {tag}: hour {hour:?}; {wood}");
}

/// Round 48's companion.
const VESSA: &str = "Vessa Thorn";

/// Who is hurt from a fall, and how Vessa stands (round 48).
fn log_fall(w: &mut World, tag: &str) {
    let v = named(w, VESSA);
    let at = v.and_then(|e| w.get::<Transform>(e).map(|t| t.translation));
    let vit = v.and_then(|e| {
        w.get::<engine_npc::NpcVitals>(e)
            .map(|n| (n.health, n.downed))
    });
    let c = v.and_then(|e| {
        w.get::<engine_npc::companion::Companion>(e)
            .map(|c| (c.essential, c.command.clone()))
    });
    tracing::info!(
        "tour {tag}: {}; Vessa at {at:?} vitals {vit:?} companion {c:?}",
        crate::wounded::summary(w)
    );
}

/// Round 47's doors.
const LOWE_DOOR: &str = "westend lowe door";
const HOLM_DOOR: &str = "westend holm door";
const TULL_DOOR: &str = "westend tull door";

/// A spot by `door`: `out` m out from it into the street (negative: in), `across` m along it
/// toward its latch side, on the floor.
fn door_at(w: &World, door: Entity, out: f64, across: f64) -> DVec3 {
    let (Some(t), Some(p)) = (
        w.get::<Transform>(door),
        w.get::<engine::world::interior::Portal>(door),
    ) else {
        return DVec3::ZERO;
    };
    let n = (t.rotation * Vec3::Z)
        .with_y(0.0)
        .normalize_or(Vec3::Z)
        .as_dvec3();
    let n = if p.front.is_empty() { n } else { -n };
    let x = (t.rotation * Vec3::X)
        .with_y(0.0)
        .normalize_or(Vec3::X)
        .as_dvec3();
    let mut at = t.translation + n * out + x * across;
    at.y = t.translation.y - f64::from(p.half_size.y);
    at
}

/// The doors and who is at them (round 47).
fn log_door(w: &mut World, tag: &str) {
    let mut doors = Vec::new();
    for name in [LOWE_DOOR, HOLM_DOOR, TULL_DOOR] {
        if let Some(d) = named(w, name) {
            let h = w.get::<crate::doors::Hinged>(d).copied();
            let open = w.get::<engine::world::interior::Portal>(d).map(|p| p.open);
            let verb = w
                .get::<engine::world::interact::Interactable>(d)
                .map(|i| i.verb.clone());
            doors.push(format!(
                "{name}: open {open:?} angle {:?} locked {:?} swing {:?} verb {verb:?} knock {} pushed {}",
                h.map(|h| h.angle),
                h.map(|h| h.locked),
                h.map(|h| h.swing_deg),
                w.get::<crate::knock::KnockHere>(d).is_some(),
                w.get::<crate::doors::Pushed>(d).is_some(),
            ));
        }
    }
    let tobb = named(w, TOBB).and_then(|e| w.get::<Transform>(e).map(|t| t.translation));
    tracing::info!(
        "tour {tag}: {}; Tobb at {tobb:?}; {}",
        crate::knock::summary(w),
        doors.join("; ")
    );
}

/// Round 46's threatened, and where they stand in the West End lane (along, across).
const MERRIT: &str = "Merrit Penn";
const CORIN: &str = "Corin Wainer";
const AMA: &str = "Ama Brisk";
const HILD: &str = "Hild Saddler";
const HARL: &str = "Harl Brand";
const MERRIT_AT: (f64, f64) = (14.0, 0.5);
const CORIN_AT: (f64, f64) = (22.0, -0.6);
const AMA_AT: (f64, f64) = (-20.0, 0.8);
const HILD_AT: (f64, f64) = (-27.0, -1.4);
const HARL_AT: (f64, f64) = (6.0, -0.8);
/// Where Tobb Lowe stands tied (round 46's cut free).
const TIED_AT: (f64, f64) = (10.0, 1.0);

/// Who has the knife at them and how they took it (round 46).
fn log_threat(w: &mut World, tag: &str) {
    let h = hero(w);
    let reach = h.and_then(|h| crate::threaten::reachable(w, h));
    let chits = h
        .and_then(|h| w.get::<engine_rpg::Belongings>(h))
        .map(|b| b.chits);
    let menace = h
        .and_then(|h| w.get::<engine::world::animation::AnimationParams>(h))
        .map(|p| p.get(engine_anim::build::humanoid::MENACE));
    let mut them = Vec::new();
    for name in [MERRIT, CORIN, AMA, HILD, HARL, TOBB] {
        if let Some(e) = named(w, name) {
            let p = w.get::<Transform>(e).map(|t| t.translation);
            let a = w
                .get::<engine::world::animation::AnimationParams>(e)
                .map(|p| {
                    (
                        p.get("surrender"),
                        p.get(engine_anim::build::humanoid::PLACATE),
                    )
                });
            let tied = crate::bound::standing(w, e);
            them.push(format!(
                "{name} at {p:?} (surrender, placate) {a:?} standing tied {tied}"
            ));
        }
    }
    tracing::info!(
        "tour {tag}: threat reach {reach:?}, menace {menace:?}, hero chits {chits:?}, \
         cutting {:?}; {}; {}",
        crate::escort::cutting(w),
        crate::threaten::summary(w),
        them.join("; ")
    );
}

/// Round 45's wounded and the one who sees to Lark.
const TOBB: &str = "Tobb Lowe";
const LARK: &str = "Lark Marsh";
const COBB: &str = "Cobb Marsh";

/// A bandage and a waterskin in the hero's pack (round 45).
fn tend_kit(w: &mut World) {
    let Some(h) = hero(w) else { return };
    let records = w.resource::<engine_rpg::RpgRecords>().clone();
    if let Some(mut b) = w.get_mut::<engine_rpg::Belongings>(h) {
        for item in [crate::tend::BANDAGE, "waterskin"] {
            if b.count(item) == 0 {
                let _ = b.add(&records, item, 1, None);
            }
        }
    }
}

/// How the fainted lie and who sees to them (round 45).
fn log_tend(w: &mut World, tag: &str) {
    let h = hero(w);
    let reach = h.and_then(|h| crate::tend::reachable(w, h));
    let kit = h
        .and_then(|h| w.get::<engine_rpg::Belongings>(h))
        .map(|b| (b.count(crate::tend::BANDAGE), b.count("waterskin")));
    let state = |w: &mut World, name: &str| {
        named(w, name).map(|e| {
            let p = w.get::<Transform>(e).map(|t| t.translation);
            let a = w
                .get::<engine::world::animation::AnimationParams>(e)
                .map(|p| (p.get("downed"), p.get(engine_anim::first_aid::BANDAGED_LEG)));
            format!(
                "{name} at {p:?} health {:.2} bleeding {:.2} (downed, bandaged) {a:?}",
                crate::tend::share(w, e),
                crate::tend::bleeding(w, e)
            )
        })
    };
    let tobb = state(w, TOBB);
    let lark = state(w, LARK);
    tracing::info!(
        "tour {tag}: tend reach {reach:?}, tending {:?}, kit {kit:?}; {}; {tobb:?}; {lark:?}",
        crate::tend::tending(w),
        crate::tend::summary(w)
    );
}

/// Round 42's innkeeper.
const WENNA: &str = "Wenna Kell";

/// Wenna Kell in the West End lane, her back to the hero crouched behind her, a letter and an
/// apple on her besides her own knife, key and purse (round 42).
fn wenna_in_the_lane(w: &mut World) {
    let Some(v) = named(w, WENNA) else {
        tracing::warn!("tour: no {WENNA}");
        return;
    };
    let post = down_lane(w, -7.0, 8.5);
    let away = down_lane(w, -7.0, 18.5) - post;
    let face = away.with_y(0.0).normalize_or(DVec3::Z);
    stand(w, v, post, away);
    if let Some(records) = w.get_resource::<engine_rpg::RpgRecords>().cloned()
        && let Some(mut b) = w.get_mut::<engine_rpg::Belongings>(v)
    {
        for (item, n) in [("unopened_letter", 1), ("apple", 2)] {
            if b.count(item) == 0 {
                let _ = b.add(&records, item, n, None);
            }
        }
    }
    hero_at(w, post - face * 1.0, face.as_vec3(), 3.0, -0.1);
    crouch_soon(w);
}

/// What the searching left (round 42).
fn log_frisk(w: &mut World, tag: &str) {
    let h = hero(w);
    let wenna = named(w, WENNA);
    let reach = h.and_then(|h| crate::frisk::reachable(w, h));
    let on = |w: &World, e: Option<Entity>| {
        e.map(|e| crate::frisk::on_them(w, e))
            .unwrap_or_default()
            .into_iter()
            .map(|(_, i, n)| format!("{i}x{n}"))
            .collect::<Vec<_>>()
    };
    let searched = wenna.and_then(|v| w.get::<crate::frisk::Searched>(v).cloned());
    let chits = h
        .and_then(|h| w.get::<engine_rpg::Belongings>(h))
        .map_or(0, |b| b.chits);
    let purse = wenna
        .and_then(|v| w.get::<engine::world::animation::AnimationParams>(v))
        .map_or(-1.0, |p| p.get(engine_anim::frisk::PURSE_ON_BELT));
    let held = h
        .and_then(|h| w.get::<engine::world::animation::AnimationParams>(h))
        .map_or(-1.0, |p| p.get(engine_anim::frisk::HOLDING_PURSE));
    tracing::info!(
        "tour {tag}: frisk reach {:?} (wenna {:?}), frisking {:?}, on wenna {:?}, searched {:?}, \
         hero chits {chits}, purse on belt {purse}, in hand {held}, on back {}",
        reach,
        wenna,
        crate::frisk::frisking(w),
        on(w, wenna),
        searched,
        wenna.is_some_and(|v| w.get::<crate::frisk::OnBack>(v).is_some()),
    );
}

/// Round 43's outlaw.
const SORREL: &str = "Old Sorrel";

/// Cord in the hero's pack (round 43).
fn cords_for_tour(w: &mut World) {
    let Some(h) = hero(w) else { return };
    let records = w.resource::<engine_rpg::RpgRecords>().clone();
    if let Some(mut b) = w.get_mut::<engine_rpg::Belongings>(h)
        && b.count(crate::bound::CORD) < 3
    {
        let _ = b.add(&records, crate::bound::CORD, 3, None);
    }
}

/// Old Sorrel walking down the West End lane, calmed for the tour, her back to the hero
/// crouched behind her (round 43).
fn sorrel_in_the_lane(w: &mut World) {
    let Some(v) = named(w, SORREL) else {
        tracing::warn!("tour: no {SORREL}");
        return;
    };
    w.write_message(engine::world::MindEffect {
        target: v,
        kind: engine::world::MindKind::Calm,
        secs: 900.0,
        source: None,
    });
    let post = down_lane(w, -6.0, 30.0);
    let away = down_lane(w, -6.0, 40.0) - post;
    let face = away.with_y(0.0).normalize_or(DVec3::Z);
    stand(w, v, post, away);
    hero_at(w, post - face * 1.0, face.as_vec3(), 3.0, -0.1);
    crouch_soon(w);
}

/// What the tying and the bounty left (round 43).
fn log_bound(w: &mut World, tag: &str) {
    let h = hero(w);
    let reach = h.and_then(|h| crate::bound::reachable(w, h));
    let chits = h
        .and_then(|h| w.get::<engine_rpg::Belongings>(h))
        .map_or(0, |b| b.chits);
    let cords = h
        .and_then(|h| w.get::<engine_rpg::Belongings>(h))
        .map_or(0, |b| b.count(crate::bound::CORD));
    let summary = crate::bound::summary(w);
    let blame = crate::blame::summary(w);
    tracing::info!(
        "tour {tag}: bound reach {reach:?}, carrying {:?}, {summary}; hero chits {chits}, \
         cords {cords}; blame {blame}",
        crate::bodies::carrying(w),
    );
}

/// Old Sorrel out of the lockup and back in the lane for round 44, unpaid for again.
fn fresh_sorrel(w: &mut World) {
    if named(w, SORREL).is_some() {
        call(w, "game.people", json!({"remove": "old_sorrel"}));
    }
    if let Some(mut p) = w.get_resource_mut::<crate::bound::HeadsPaid>() {
        p.paid.remove("old_sorrel");
    }
    if let Some(mut held) = w.get_resource_mut::<crate::blame::Held>() {
        held.held.retain(|(n, _)| n != SORREL);
    }
    let p = down_lane(w, -6.0, 30.0);
    call(
        w,
        "game.people",
        json!({"spawn": "old_sorrel", "at": [p.x, p.y, p.z]}),
    );
}

/// Old Sorrel lying on her face in the lane, her wrists tied, calmed for the tour: laid so
/// that, hauled up and turned, she faces down the lane toward the watch post (round 44).
fn sorrel_tied_awake(w: &mut World) {
    let Some(v) = named(w, SORREL) else {
        tracing::warn!("tour: no {SORREL}");
        return;
    };
    w.write_message(engine::world::MindEffect {
        target: v,
        kind: engine::world::MindKind::Calm,
        secs: 900.0,
        source: None,
    });
    let at = down_lane(w, -6.0, 30.0);
    let down = (down_lane(w, -6.0, 10.0) - at)
        .with_y(0.0)
        .normalize_or(DVec3::Z);
    // Hauled up she turns the haul's way; laid a quarter turn back from it.
    let head = Quat::from_rotation_y(-engine_anim::build::humanoid::HAULED_TURN.to_radians())
        * down.as_vec3();
    if let Some(mut t) = w.get_mut::<Transform>(v) {
        t.translation = at;
        if let Some(q) = crate::alarm::facing_turn(head) {
            t.rotation = q;
        }
    }
    w.write_message(engine::world::animation::AnimationTrigger {
        entity: v,
        name: engine_anim::build::humanoid::TIED_FACE_DOWN.into(),
    });
    if let Some(mut b) = w.get_mut::<engine_rpg::Belongings>(v) {
        b.chits = b.chits.max(40);
    }
}

/// What the march left (round 44).
fn log_march(w: &mut World, tag: &str) {
    let h = hero(w);
    let reach = h.and_then(|h| crate::escort::reachable(w, h));
    let march = crate::escort::summary(w);
    let bound = crate::bound::summary(w);
    let chits = h
        .and_then(|h| w.get::<engine_rpg::Belongings>(h))
        .map_or(0, |b| b.chits);
    let sorrel = named(w, SORREL);
    let at = sorrel.and_then(|v| w.get::<Transform>(v).map(|t| t.translation));
    let me = h.and_then(|h| {
        w.get::<Transform>(h)
            .map(|t| t.translation - DVec3::Y * 0.95)
    });
    let speed = sorrel
        .and_then(|v| w.get::<engine::world::animation::AnimationParams>(v))
        .map_or(-1.0, |p| p.get("speed"));
    tracing::info!(
        "tour {tag}: escort reach {reach:?}, escorting {:?}; {march}; {bound}; sorrel at \
         {at:?} (speed {speed:.2}), hero at {me:?}, chits {chits}; blame {}",
        crate::escort::escorting(w),
        crate::blame::summary(w),
    );
}

/// `id` from `game.people` brought in if they aren't here (a tour run with `--no-people`
/// starts without the villagers).
fn bring(w: &mut World, id: &str, name: &str) {
    if named(w, name).is_none() {
        call(w, "game.people", json!({"spawn": id}));
    }
    if named(w, name).is_none() {
        tracing::warn!("tour: {name} could not be brought in");
    }
}

/// Round 41's mark.
const ORM: &str = "Orm Saddler";

/// The Marshes' good coat in the hero's pack, stolen from their chest (round 41).
fn stolen_coat(w: &mut World) {
    let Some(h) = hero(w) else { return };
    let records = w.resource::<engine_rpg::RpgRecords>().clone();
    if let Some(mut bag) = w.get_mut::<engine_rpg::Belongings>(h) {
        let n = bag.count("good_coat");
        if n > 0 {
            let _ = bag.remove("good_coat", n);
        }
        let _ = bag.add(&records, "good_coat", 1, Some("household.marsh"));
    }
}

/// `who` put at `at` facing `facing` and kept standing there (an errand of the tour's).
fn stand(w: &mut World, who: Entity, at: DVec3, facing: DVec3) {
    if let Some(mut t) = w.get_mut::<Transform>(who) {
        t.translation = at;
        if let Some(q) = crate::alarm::facing_turn(facing.as_vec3()) {
            t.rotation = q;
        }
    }
    w.entity_mut(who).insert(
        engine_npc::errands::Errand::new(engine_npc::errands::Task::GoTo {
            at,
            facing: Some(facing.with_y(0.0).as_vec3().normalize_or_zero()),
            action: String::new(),
        })
        .named("tour.stand"),
    );
}

/// Orm Saddler in the lane outside the Marshes' door, his back to the hero crouched behind
/// him (round 41).
fn orm_in_the_lane(w: &mut World) {
    let Some(orm) = named(w, ORM) else {
        tracing::warn!("tour: no {ORM}");
        return;
    };
    let out = marsh_out(w);
    let along = DVec3::new(-out.z, 0.0, out.x);
    let at = marsh_door(w) + out * 2.6;
    stand(w, orm, at, along);
    hero_at(w, at - along * 0.95, along.as_vec3(), 2.3, -0.3);
}

/// Orm in the Marshes' cottage just in from the door (round 41).
fn orm_indoors(w: &mut World) {
    let Some(orm) = named(w, ORM) else { return };
    let at = marsh_point(w, 0.4, 1.6);
    let chest = marsh_point(w, -2.7, 1.975);
    stand(w, orm, at, chest - at);
}

/// Edda Brand of the watch at the Marshes' door, before she is sent for (round 41).
fn edda_at_the_door(w: &mut World) {
    let Some(edda) = named(w, "Edda Brand") else {
        tracing::warn!("tour: no Edda Brand");
        return;
    };
    w.entity_mut(edda).remove::<engine_npc::errands::Errand>();
    let at = marsh_door(w) + marsh_out(w) * 2.0;
    if let Some(mut t) = w.get_mut::<Transform>(edda) {
        t.translation = at;
    }
}

/// What the watch is about (round 41).
fn log_blame(w: &mut World, tag: &str) {
    let summary = crate::blame::summary(w);
    let carried = |w: &mut World, name: &str| {
        named(w, name)
            .and_then(|e| w.get::<engine_rpg::Belongings>(e))
            .map(|b| b.count("good_coat"))
            .unwrap_or(0)
    };
    let (mine, orms) = (
        hero(w)
            .and_then(|h| w.get::<engine_rpg::Belongings>(h))
            .map_or(0, |b| b.count("good_coat")),
        carried(w, ORM),
    );
    tracing::info!("tour: {tag}: blame {summary}; coats: hero {mine}, Orm {orms}");
}

/// Plain work clothes and nothing over them (round 40).
fn plain_for_tour(w: &mut World) {
    for item in ["good_coat", "plain_hood", "mail_shirt", "mail_coif"] {
        call(w, "rpg.unequip", json!({"item": item}));
    }
    wear_for_tour(w, "work_clothes");
}

/// The ground at `p`'s x and z.
fn on_ground(w: &World, mut p: DVec3) -> DVec3 {
    if let Some(h) = w
        .get_resource::<engine::world::Ground>()
        .and_then(|g| g.0.height(DVec3::new(p.x, p.y + 1000.0, p.z)))
    {
        p.y = h;
    }
    p
}

/// The tallest cover within 120 m of Halfbell's yard, and the way from it to the farm (round
/// 40).
fn grass_spot(w: &World) -> Option<(DVec3, DVec3)> {
    let farm = w.resource::<stage::Site>().at(crate::halfbell::HALFBELL);
    let spot = on_ground(w, crate::seen::tall_cover_near(w, farm, 120.0)?);
    let to_farm = (farm - spot).with_y(0.0).normalize_or(DVec3::X);
    Some((spot, to_farm))
}

/// The nearest open ground (nothing that hides a crouched body) `from`..`to` m from `around`.
fn open_ground_near(w: &World, around: DVec3, from: f64, to: f64) -> Option<DVec3> {
    let cover = w.get_resource::<engine::world::GroundCover>()?;
    let g = &cover.grid;
    let mut best: Option<(f64, DVec3)> = None;
    for z in 0..g.height {
        for x in 0..g.width {
            let cell = g.data[(z * g.width + x) as usize];
            if cell.hides(1.0) > 0.05 {
                continue;
            }
            let c = g.origin + (DVec2::new(f64::from(x), f64::from(z)) + 0.5) * f64::from(g.cell);
            let p = DVec3::new(c.x, around.y, c.y);
            let d = p.distance(around);
            if d < from || d > to || best.is_some_and(|(b, _)| d >= b) {
                continue;
            }
            best = Some((d, p));
        }
    }
    best.map(|(_, p)| on_ground(w, p))
}

/// A watchman walks past the hero eight meters off, across their front (round 40).
fn walker_passes(w: &mut World, tag: &str) {
    let Some(h) = hero(w) else { return };
    let Some(feet) = crate::seen::feet_of(w, h) else {
        return;
    };
    let Some((_, ahead)) = grass_spot(w) else {
        return;
    };
    let across = DVec3::new(-ahead.z, 0.0, ahead.x);
    let from = on_ground(w, feet + ahead * 8.0 - across * 9.0);
    let to = on_ground(w, feet + ahead * 8.0 + across * 12.0);
    let e = named(w, WALKER).or_else(|| watchman(w, WALKER, from, to - from));
    let Some(e) = e else {
        tracing::warn!("tour: {tag}: no watchman");
        return;
    };
    if let Some(mut t) = w.get_mut::<Transform>(e) {
        t.translation = from;
    }
    if let Some(mut b) = w.get_mut::<engine_npc::NpcBrain>(e) {
        b.order = Some(engine_npc::NpcOrder::MoveTo { at: to });
    }
}

/// The watchman of round 40's walk past.
const WALKER: &str = "Aldo Fenn";

/// Whether the watchman walking past took any notice, in the log.
fn log_walker(w: &mut World, tag: &str) {
    let Some(e) = named(w, WALKER) else { return };
    let alert = w
        .get::<engine_npc::NpcBrain>(e)
        .map(|b| format!("{:?}", b.alert))
        .unwrap_or_default();
    let (lux, seen) = (
        hero(w)
            .and_then(|h| w.get::<engine::world::LightOnBody>(h))
            .map_or(-1.0, |l| l.lux),
        w.get_resource::<crate::sneak::LightOnYou>()
            .map_or(-1.0, |l| l.seen),
    );
    tracing::info!(
        "tour: {tag}: {WALKER} alert {alert}; light on body {lux:.2} lx, seen {seen:.2}"
    );
}

/// Crouched under Halfbell's gate lantern, looking in (round 40).
fn under_the_gate_lamp(w: &mut World) {
    at_place_pitched(
        w,
        crate::halfbell::HALFBELL,
        [-12.75, 0.0, 2.05],
        [1.0, 0.0, -0.3],
        2.2,
        -0.1,
    );
}

/// Pardons every region the law holds a bounty in (round 39's shots start clean).
fn settle_the_law(w: &mut World) {
    let Ok(law) = engine::core::registry::call_api(w, "story.law", json!({})) else {
        return;
    };
    let owed: Vec<String> = law["regions"]
        .as_object()
        .map(|r| {
            r.iter()
                .filter(|(_, x)| x["bounty"].as_u64().unwrap_or(0) > 0)
                .map(|(k, _)| k.clone())
                .collect()
        })
        .unwrap_or_default();
    for region in owed {
        call(w, "story.law", json!({"act": "pardon", "region": region}));
    }
}

/// Gives the hero `item` if they have none, and puts it on.
fn wear_for_tour(w: &mut World, item: &str) {
    let has = hero(w)
        .and_then(|h| w.get::<engine_rpg::Belongings>(h))
        .is_some_and(|b| b.count(item) > 0);
    if !has {
        call(w, "rpg.give", json!({"item": item, "count": 1}));
    }
    call(w, "rpg.equip", json!({"item": item}));
}

/// The Marshes' good coat on and a hatchet in hand (round 39).
fn in_the_coat(w: &mut World) {
    for item in ["good_coat", "hatchet"] {
        wear_for_tour(w, item);
    }
}

/// The hero's good coat is no longer marked as stolen (fenced and bought back, say).
fn coat_is_theirs(w: &mut World) {
    let Some(h) = hero(w) else { return };
    if let Some(mut b) = w.get_mut::<engine_rpg::Belongings>(h) {
        for s in b.stacks.iter_mut().filter(|s| s.item == "good_coat") {
            s.stolen_from = None;
        }
    }
}

/// No hue and cry after the hero, and no lockdown at the gate (whoever shut it is sent
/// elsewhere by the step).
fn quiet_the_hue(w: &mut World) {
    let Some(h) = hero(w) else { return };
    if let Some(mut c) = w.get_resource_mut::<engine_npc::law::Crimes>() {
        c.hues.retain(|x| x.culprit != h);
    }
    if let Some(mut g) = w.get_resource_mut::<crate::gates::GateWatch>() {
        g.lock = None;
    }
}

/// Lark Marsh tells the watch she saw the hero take from her home (as NPC AI's witness says
/// it).
fn seen_by_lark(w: &mut World) {
    if named(w, "Lark Marsh").is_none() {
        let p = marsh_point(w, 28.0, 9.0);
        call(
            w,
            "game.people",
            json!({"spawn": "lark", "at": [p.x, p.y, p.z]}),
        );
    }
    let lark = named(w, "Lark Marsh");
    let Some(h) = hero(w) else { return };
    w.write_message(engine::world::StoryEvent {
        kind: "witnessed".into(),
        actor: Some(h),
        target: lark,
        item: "theft".into(),
        place: "westend.marsh".into(),
        ..Default::default()
    });
}

/// What the watch goes by (round 39).
fn log_wanted(w: &mut World, tag: &str) {
    let likes = engine::core::registry::call_api(w, "game.wanted", json!({})).unwrap_or_default();
    let posters: Vec<String> = w
        .get_resource::<crate::notices::Notices>()
        .map(|n| {
            n.pinned
                .iter()
                .filter(|p| p.sort == "wanted")
                .map(|p| format!("{}: {}", p.title, p.text))
                .collect()
        })
        .unwrap_or_default();
    let corran = named(w, "Corran Pike");
    let knows = match (corran, hero(w)) {
        (Some(c), Some(h)) => w
            .get_resource::<engine_npc::word::Word>()
            .is_some_and(|x| x.knows(c, h).is_some()),
        _ => false,
    };
    tracing::info!("tour {tag}: wanted {likes}; posters {posters:?}; Corran knows: {knows}");
}

/// The Marshes' chest (round 38).
const MARSH_CHEST: &str = "westend marsh chest";

/// A point of the Marshes' cottage (its own frame: front toward +Z), world.
fn marsh_point(w: &World, x: f64, z: f64) -> DVec3 {
    let Some(h) = crate::village::HOUSES.iter().find(|h| h.id == "marsh") else {
        return DVec3::ZERO;
    };
    w.resource::<stage::Site>().at(h.point(x, 0.0, z))
}

/// Out of the Marshes' front door toward the lane, world.
fn marsh_out(w: &World) -> DVec3 {
    (marsh_point(w, 0.0, 1.0) - marsh_point(w, 0.0, 0.0))
        .with_y(0.0)
        .normalize_or(DVec3::Z)
}

/// From the Marshes' chest (against the front wall) into the room, world.
fn marsh_into(w: &World) -> DVec3 {
    -marsh_out(w)
}

/// Outside the Marshes' door, a step out, world.
fn marsh_door(w: &World) -> DVec3 {
    let Some(h) = crate::village::HOUSES.iter().find(|h| h.id == "marsh") else {
        return DVec3::ZERO;
    };
    w.resource::<stage::Site>().at(h.doorstep())
}

/// Lark out of the Marshes' door, kept there facing the hero.
fn lark_at_the_door(w: &mut World) {
    let (Some(lark), Some(h)) = (named(w, "Lark Marsh"), hero(w)) else {
        return;
    };
    let me = w.get::<Transform>(h).map_or(DVec3::ZERO, |t| t.translation);
    let at = marsh_door(w) + marsh_out(w) * 1.2;
    let y = w
        .get::<Transform>(lark)
        .map_or(at.y, |t| t.translation.y.max(at.y));
    stand(w, lark, DVec3::new(at.x, y, at.z), me - at);
}

/// What the tour's theft has come to (round 38).
fn log_owned(w: &mut World, tag: &str) {
    let owner = named(w, MARSH_CHEST)
        .and_then(|c| w.get::<engine_rpg::ItemContainer>(c))
        .map(|c| (c.owner.clone(), c.rolled, c.is_empty()));
    let coat = hero(w)
        .and_then(|h| w.get::<engine_rpg::Belongings>(h))
        .and_then(|b| b.stacks.iter().find(|s| s.item == "good_coat").cloned())
        .map(|s| (s.stolen_from, s.worn));
    let gaps: Vec<bool> = w
        .query::<(&crate::traces::Trace, &crate::owned::Missing)>()
        .iter(w)
        .map(|(t, _)| t.found)
        .collect();
    let word = w
        .get_resource::<crate::owned::StolenWord>()
        .map_or(0, |x| x.goods.len());
    tracing::info!(
        "tour {tag}: Marsh chest {owner:?}; coat {coat:?}; gaps found {gaps:?}; word {word}"
    );
}

/// The tour's searcher of the hiding places (round 37).
#[derive(Resource, Debug, Clone, Copy, Default)]
struct TourHide {
    searcher: Option<Entity>,
}

/// The farm's watch chest, emptied (a hiding place), if it is there.
fn watch_chest_emptied(w: &mut World) -> Option<Entity> {
    let c = named(w, "watch chest")?;
    if let Some(mut box_) = w.get_mut::<engine_rpg::ItemContainer>(c) {
        box_.stacks.clear();
        box_.chits = 0;
        box_.rolled = true;
    }
    Some(c)
}

/// Halfbell's hay heap.
fn hay_heap(w: &mut World) -> Option<Entity> {
    let mut q = w.query_filtered::<Entity, With<crate::hide::Hay>>();
    q.iter(w).next()
}

/// The tour's searcher put at the first place they look (the walk there left out).
fn searcher_at_place(w: &mut World) {
    let Some(b) = w.get_resource::<TourHide>().and_then(|t| t.searcher) else {
        return;
    };
    let stand = w
        .get::<crate::searches::Searching>(b)
        .and_then(|s| s.places.get(s.at).map(|p| (p.stand, p.face)));
    match stand {
        Some((p, face)) => {
            if let Some(mut t) = w.get_mut::<Transform>(b) {
                t.translation = DVec3::new(p.x, t.translation.y.max(p.y), p.z);
                if let Some(q) = crate::alarm::facing_turn(face) {
                    t.rotation = q;
                }
            }
        }
        None => tracing::warn!("tour: the searcher is not searching"),
    }
}

/// The stick pushed toward world direction `dir` as the camera sees it (round 27's drag).
fn stick_toward(w: &mut World, dir: Vec3) {
    let yaw = {
        let mut q = w.query::<&engine_movement::camera::PilotCamera>();
        q.iter(w).next().map_or(0.0, |c| c.yaw)
    };
    let fwd = Vec3::new(-yaw.sin(), 0.0, -yaw.cos());
    let right = Vec3::new(-fwd.z, 0.0, fwd.x);
    let d = dir.with_y(0.0).normalize_or(Vec3::NEG_Z);
    let axis = Vec2::new(d.dot(right), d.dot(fwd));
    if let Some(mut a) = w.get_resource_mut::<engine::input::ActionState>() {
        a.set_axis("move", axis, None);
        a.release("sprint");
    }
}

fn stick_off(w: &mut World) {
    if let Some(mut a) = w.get_resource_mut::<engine::input::ActionState>() {
        a.release("move");
    }
}

/// The tour's night watch at her post (round 26).
#[derive(Resource, Debug, Clone, Copy, Default)]
struct TourEdda(Option<Entity>);

/// The dead man of round 28's stretcher steps and the two of the watch who carry him.
#[derive(Resource, Debug, Clone, Copy, Default)]
struct TourStretch {
    body: Option<Entity>,
    front: Option<Entity>,
    back: Option<Entity>,
}

/// A West End point (the lane's frame: x along the lane toward the road, z across it toward
/// the green), world.
fn lane_at(w: &World, x: f64, z: f64) -> DVec3 {
    w.resource::<stage::Site>().at(crate::village::lane(x, z))
}

/// A spot in the West End lane as rounds 42 to 45 lay their scenes: `z` runs down the lane
/// (8.5 to 56 m, the lane's own −15.5 to 32 m along it) and `x` across it (−8 to 4 m, kept
/// within its cobbles and verges). Those rounds took the lane's frame the wrong way round
/// and set their scenes inside the south row's cottages.
fn down_lane(w: &World, x: f64, z: f64) -> DVec3 {
    lane_at(w, z - 24.0, x * 0.3)
}

/// Puts `e` in the look of `item` (a uniform's top, colours and accent).
fn dress(w: &mut World, e: Entity, item: &str) {
    let Some(look) = w
        .get_resource::<engine_rpg::RpgRecords>()
        .and_then(|r| r.items.get(item))
        .and_then(|d| d.look.clone())
    else {
        return;
    };
    let Some(mut a) = w.get_mut::<engine::world::character::Appearance>(e) else {
        tracing::warn!("tour: nobody's look to put {item} on");
        return;
    };
    let o = &mut a.outfit;
    if let Some(t) = look.top {
        o.top = t;
    }
    if let Some(c) = look.top_color {
        o.top_color = c;
    }
    if let Some(b) = look.bottom {
        o.bottom = b;
    }
    if let Some(c) = look.bottom_color {
        o.bottom_color = c;
    }
    if let Some(c) = look.accent {
        o.accent = c;
    }
    if let Some(on) = look.accent_on {
        o.accent_on = on;
    }
}

/// Logs where the stretcher's carry is (to time the shots).
fn log_bearing(w: &mut World) {
    let Some(f) = w.get_resource::<TourStretch>().and_then(|t| t.front) else {
        return;
    };
    match w.get::<crate::bearers::Bearing>(f) {
        Some(b) => tracing::info!("tour: bearers {:?} at {:.1} s", b.phase, b.t),
        None => tracing::info!("tour: bearers done"),
    }
}

/// The West End's dog (round 29), if it is in the world.
fn village_dog(w: &mut World) -> Option<Entity> {
    let name = w
        .get_resource::<TourDogName>()
        .map_or(crate::dogs::DOG_NAME, |n| n.0);
    let mut q = w.query_filtered::<(Entity, &Name), With<crate::dogs::VillageDog>>();
    q.iter(w).find(|(_, n)| n.as_str() == name).map(|(e, _)| e)
}

/// Which of the village dogs the dog shots follow (the West End's Cinder unless set).
#[derive(Resource, Debug, Clone, Copy)]
struct TourDogName(&'static str);

/// Where the dog lies by the smith's door (world) and the way it looks.
fn dog_rest(w: &mut World) -> Option<(DVec3, Vec3)> {
    let d = village_dog(w)?;
    w.get::<engine_npc::town_dog::TownDog>(d)
        .map(|t| (t.rest, t.facing))
}

/// The dog back at its door, lying, its nose quiet (a shot starts from it there).
fn dog_home(w: &mut World) {
    let Some(d) = village_dog(w) else { return };
    let now = w.get::<engine_npc::NpcClock>(d).map_or(0.0, |c| c.now);
    let Some((rest, facing)) = w.get_mut::<engine_npc::town_dog::TownDog>(d).map(|mut t| {
        t.job = engine_npc::town_dog::DogJob::Lie;
        t.since = now;
        t.until = now + 600.0;
        (t.rest, t.facing)
    }) else {
        return;
    };
    if let Some(mut t) = w.get_mut::<Transform>(d) {
        t.translation = rest;
        t.look_to(facing, Vec3::Y);
    }
    w.entity_mut(d).insert(crate::dogs::Nose::default());
}

/// Burr back by Halfbell's gate, lying, and the hero 10 m off across the yard facing it, the
/// gate beyond (the yard dog shots start from there).
fn yard_dog_start(w: &mut World) {
    dog_home(w);
    let (Some((rest, _)), Some(g)) = (dog_rest(w), crate::gates::gate(w)) else {
        tracing::warn!("tour: no yard dog or no gate");
        return;
    };
    let me = rest + g.inward.as_dvec3() * 9.0 + g.along.as_dvec3() * 4.5;
    hero_at(w, me, (rest - me).as_vec3(), 3.6, -0.14);
}

/// The way the wind blows over the ground (unit, world; the air's way).
fn dog_wind(w: &World) -> DVec3 {
    w.get_resource::<engine::world::WindField>()
        .map_or(DVec3::X, |f| {
            f.prevailing.with_y(0.0).as_dvec3().normalize_or(DVec3::X)
        })
}

/// Logs what the dog is doing (to time the shots).
fn log_dog(w: &mut World, at: &str) {
    let Some(d) = village_dog(w) else {
        tracing::warn!("tour {at}: no dog");
        return;
    };
    let job = w.get::<engine_npc::town_dog::TownDog>(d).map(|t| t.job);
    let nose = w.get::<crate::dogs::Nose>(d).map(|n| n.sniff);
    let gap = hero(w)
        .and_then(|h| w.get::<Transform>(h).map(|t| t.translation))
        .zip(w.get::<Transform>(d).map(|t| t.translation))
        .map_or(-1.0, |(a, b)| (a - b).with_y(0.0).length());
    let wind = w
        .get_resource::<engine::world::WindField>()
        .map_or(Vec3::ZERO, |f| f.prevailing);
    tracing::info!("tour {at}: dog {job:?} nose {nose:?} {gap:.1} m off, wind {wind:?}");
}

/// The move stick pushed `k` of the way (under 0.55 a walk) toward `dir` (world).
fn stick_at(w: &mut World, dir: Vec3, k: f32) {
    let yaw = {
        let mut q = w.query::<&engine_movement::camera::PilotCamera>();
        q.iter(w).next().map_or(0.0, |c| c.yaw)
    };
    let fwd = Vec3::new(-yaw.sin(), 0.0, -yaw.cos());
    let right = Vec3::new(-fwd.z, 0.0, fwd.x);
    let d = dir.with_y(0.0).normalize_or(Vec3::NEG_Z);
    let axis = Vec2::new(d.dot(right), d.dot(fwd)) * k.clamp(0.0, 1.0);
    if let Some(mut a) = w.get_resource_mut::<engine::input::ActionState>() {
        a.set_axis("move", axis, None);
        a.release("sprint");
    }
}
/// The body hidden in the West End's watch chest (round 29).
#[derive(Resource, Debug, Clone, Copy, Default)]
struct TourHidden(Option<Entity>);

/// The West End lane's axes in the world: along it toward the road, and across it.
fn lane_axes() -> (DVec3, DVec3) {
    let o = crate::village::lane(0.0, 0.0);
    (
        (crate::village::lane(1.0, 0.0) - o).normalize_or(DVec3::X),
        (crate::village::lane(0.0, 1.0) - o).normalize_or(DVec3::Z),
    )
}

/// The middle of the rooks on the green (round 31), if they are there.
fn rook_flock(w: &mut World) -> Option<DVec3> {
    let mut q = w.query::<(&crate::flocks::VillageBird, &Transform)>();
    let at: Vec<DVec3> = q
        .iter(w)
        .filter(|(b, _)| b.0 == crate::flocks::FLOCKS[0].0)
        .map(|(_, t)| t.translation)
        .collect();
    (!at.is_empty()).then(|| at.iter().copied().sum::<DVec3>() / at.len() as f64)
}

/// How many of the green's rooks are in the air.
fn flying_rooks(w: &mut World) -> usize {
    let mut q = w.query::<(&crate::flocks::VillageBird, &engine_npc::AnimalMind)>();
    q.iter(w)
        .filter(|(b, m)| {
            b.0 == crate::flocks::FLOCKS[0].0 && m.state == engine_npc::AnimalState::Flying
        })
        .count()
}

/// The hired night beat walking the West End (round 26), if he is out.
fn beat(w: &World) -> Option<Entity> {
    w.get_resource::<crate::patrols::Patrols>()?
        .beats
        .iter()
        .find(|b| !b.roofs)
        .map(|b| b.man)
}

/// The roof watch posted in the West End (round 26), if he is out.
fn roof_man(w: &World) -> Option<Entity> {
    w.get_resource::<crate::patrols::Patrols>()?
        .beats
        .iter()
        .find(|b| b.roofs)
        .map(|b| b.man)
}

/// The tour's two watchmen at the farm's bell (round 25): the night watch and the day watch.
#[derive(Resource, Debug, Clone, Copy, Default)]
struct TourWatch {
    aldo: Option<Entity>,
    brannoc: Option<Entity>,
}

fn tour_watch(w: &World) -> TourWatch {
    w.get_resource::<TourWatch>().copied().unwrap_or_default()
}

/// The watch's post at the farm's bell frame (feet, world: a step out from the rope over the
/// yard), the way it looks out, and the watch's chest at its foot.
fn bell_post(w: &mut World) -> Option<(DVec3, Vec3, Entity)> {
    let (spot, face) = {
        let mut q = w.query::<&crate::bell::AlarmBell>();
        q.iter(w).next().map(|b| (b.spot(), b.face))?
    };
    let chest = named(w, "watch chest")?;
    Some((spot + face.as_dvec3() * 0.7, face, chest))
}

/// One of the valley's watch (a stand-in) at `at`, looking at `look`, calmed for the tour.
fn watchman(w: &mut World, name: &str, at: DVec3, look: DVec3) -> Option<Entity> {
    let v = engine::core::registry::call_api(
        w,
        "npc.spawn",
        json!({"position": [at.x, at.y, at.z], "skills": "rookie", "weapon": "sword",
               "faction": 40, "squad": 76, "name": name,
               "face": [look.x, look.y, look.z]}),
    )
    .ok()?;
    let e = engine::core::registry::resolve_entity(w, &v["id"]).ok()?;
    w.write_message(engine::world::MindEffect {
        target: e,
        kind: engine::world::MindKind::Calm,
        secs: 900.0,
        source: None,
    });
    if let Some(mut b) = w.get_mut::<engine_npc::NpcBrain>(e) {
        b.order = Some(engine_npc::NpcOrder::Hold { at });
    }
    Some(e)
}

/// The hero at `feet` (world) facing `dir`, the camera `boom` behind and pitched `pitch`.
fn hero_at(w: &mut World, feet: DVec3, dir: Vec3, boom: f32, pitch: f32) {
    crate::view::third_person(w);
    let dir = dir.with_y(0.0).normalize_or(Vec3::NEG_Z);
    let h = match hero(w) {
        Some(h) => {
            flow::place_hero(w, h, feet, dir);
            Some(h)
        }
        None => flow::spawn_hero(w, feet).ok(),
    };
    if let Some(h) = h {
        flow::face(w, h, dir);
    }
    let yaw = (-dir.x).atan2(-dir.z);
    let mut q = w.query::<&mut engine_movement::camera::PilotCamera>();
    for mut c in q.iter_mut(w) {
        c.distance = boom;
        c.yaw = yaw;
        c.pitch = pitch;
        c.shoulder = SHOULDER;
    }
}

/// One of the valley's watch at the farm's bell rope (not an outlaw: the bell is his to ring),
/// calmed, ringing it.
fn watchman_rings(w: &mut World) -> Option<Entity> {
    let (spot, rope) = {
        let mut q = w.query::<&crate::bell::AlarmBell>();
        q.iter(w).next().map(|b| (b.spot(), b.rope_at))?
    };
    let v = engine::core::registry::call_api(
        w,
        "npc.spawn",
        json!({"position": [spot.x, spot.y, spot.z], "skills": "rookie", "weapon": "sword",
               "faction": 40, "squad": 75, "name": "Valley watchman",
               "face": [rope.x, rope.y, rope.z]}),
    )
    .ok()?;
    let e = engine::core::registry::resolve_entity(w, &v["id"]).ok()?;
    w.write_message(engine::world::MindEffect {
        target: e,
        kind: engine::world::MindKind::Calm,
        secs: 60.0,
        source: None,
    });
    crate::bell::tour_ring(w, e);
    Some(e)
}

/// A highwayman's mate `away` m off to the hero's right of the dead one, facing him, held
/// where he stands (he finds the body, and raises the alarm).
fn mate_finds(w: &mut World, away: f64) -> Option<Entity> {
    let h = hero(w)?;
    let dead = highwaymen(w)
        .into_iter()
        .find(|&e| crate::bodies::body(w, e) == Some("dead"))?;
    let bp = w.get::<Transform>(dead)?.translation;
    let t = *w.get::<Transform>(h)?;
    let f = t.rotation * Vec3::NEG_Z;
    let fwd = Vec3::new(f.x, 0.0, f.z).normalize_or_zero().as_dvec3();
    let right = DVec3::new(-fwd.z, 0.0, fwd.x);
    let at = bp + right * away + fwd * 1.5;
    let v = engine::core::registry::call_api(
        w,
        "npc.spawn",
        json!({"position": [at.x, at.y, at.z], "skills": "rookie", "weapon": "carbine",
               "faction": "enemy", "squad": 74, "name": "Highwayman with a carbine",
               "face": [bp.x, bp.y, bp.z]}),
    )
    .ok()?;
    let e = engine::core::registry::resolve_entity(w, &v["id"]).ok()?;
    w.entity_mut(e).insert(engine_rpg::Opinion {
        outlook: "bandits".into(),
        faction: "bandit".into(),
        ..Default::default()
    });
    crate::gunners::arm_with_powder(w, e);
    let at = w.get::<Transform>(e).map(|t| t.translation)?;
    if let Some(mut b) = w.get_mut::<engine_npc::NpcBrain>(e) {
        b.order = Some(engine_npc::NpcOrder::Hold { at });
    }
    Some(e)
}

/// A highwayman `ahead` m before the hero with his back to it, held where he stands and calm,
/// the hero veiled (the tour's drop from above).
fn back_turned(w: &mut World, ahead: f64) -> Option<Entity> {
    let h = hero(w)?;
    let t = *w.get::<Transform>(h)?;
    let f = t.rotation * Vec3::NEG_Z;
    let fwd = Vec3::new(f.x, 0.0, f.z).normalize_or_zero().as_dvec3();
    let at = t.translation - DVec3::Y * 0.95 + fwd * ahead;
    let away = at + fwd * 10.0;
    let v = engine::core::registry::call_api(
        w,
        "npc.spawn",
        json!({"position": [at.x, at.y, at.z], "skills": "rookie", "weapon": "carbine",
               "faction": "enemy", "squad": 73, "name": "Highwayman with a carbine",
               "face": [away.x, away.y, away.z]}),
    )
    .ok()?;
    let e = engine::core::registry::resolve_entity(w, &v["id"]).ok()?;
    w.entity_mut(e).insert(engine_rpg::Opinion {
        outlook: "bandits".into(),
        faction: "bandit".into(),
        ..Default::default()
    });
    crate::gunners::arm_with_powder(w, e);
    for (target, kind, secs) in [
        (h, engine::world::MindKind::Veil, 600.0),
        (e, engine::world::MindKind::Calm, 60.0),
    ] {
        w.write_message(engine::world::MindEffect {
            target,
            kind,
            secs,
            source: None,
        });
    }
    let at = w.get::<Transform>(e).map(|t| t.translation)?;
    if let Some(mut b) = w.get_mut::<engine_npc::NpcBrain>(e) {
        b.order = Some(engine_npc::NpcOrder::Hold { at });
    }
    Some(e)
}

/// The butt in the yard: its face's middle (world), and a spot `d` m in front of it facing
/// it (farm frame).
fn butt_spot(w: &World, d: f64) -> (DVec3, [f64; 3], [f32; 3]) {
    let site = *w.resource::<stage::Site>();
    let mid = site.at(crate::archery::BUTT_AT) + DVec3::Y * crate::archery::BUTT_MID_Y;
    let f = crate::archery::BUTT_FACING;
    let feet = crate::archery::BUTT_AT + f.as_dvec3() * d;
    (mid, feet.to_array(), (-f).to_array())
}

/// A hunting bow in the hero's hands, a quiver of each kind of arrow, the bow out.
fn bow_ready(w: &mut World) {
    arm(w, "hunting_bow");
    for (item, n) in [
        ("arrow", 30),
        ("water_arrow", 6),
        ("fire_arrow", 6),
        ("whistling_arrow", 6),
    ] {
        call(w, "rpg.give", json!({"item": item, "count": n}));
    }
    call(w, "rpg.arms", json!({"out": true}));
}

/// The arrow on the string.
fn nock(w: &mut World, kind: engine_rpg::archery::ArrowKind) {
    w.resource_mut::<crate::archery::Draw>().kind = kind;
}

/// The bow's aim held on the butt's middle.
fn aim_at_butt(w: &mut World) {
    let (mid, ..) = butt_spot(w, 0.0);
    w.resource_mut::<crate::archery::AimAt>().0 = Some(mid);
}

/// An arrow loosed at the butt, `side` m right and `up` m up of its middle.
fn shoot_butt(w: &mut World, side: f64, up: f64) {
    let (mid, ..) = butt_spot(w, 0.0);
    let f = crate::archery::BUTT_FACING.as_dvec3();
    let right = DVec3::new(-f.z, 0.0, f.x);
    let at = mid + right * side + DVec3::Y * up;
    call(
        w,
        "rpg.shoot",
        json!({"kind": "arrow", "at": [at.x, at.y, at.z]}),
    );
}

/// A sword in the right hand and a pitch torch in the left (two, the second to light when
/// the first burns down), the weapons out.
fn torch_ready(w: &mut World) {
    arm(w, "arming_sword");
    call(w, "rpg.give", json!({"item": "pitch_torch", "count": 1}));
    arm(w, "pitch_torch");
    call(w, "rpg.arms", json!({"out": true}));
}

/// A highwayman with a powder carbine `ahead` m before the hero and `side` m to the right,
/// set on the hero.
fn highwayman(w: &mut World, ahead: f64, side: f64) -> Option<Entity> {
    let h = hero(w)?;
    let t = *w.get::<Transform>(h)?;
    let f = t.rotation * Vec3::NEG_Z;
    let fwd = Vec3::new(f.x, 0.0, f.z).normalize_or_zero().as_dvec3();
    let right = DVec3::new(-fwd.z, 0.0, fwd.x);
    let at = t.translation + fwd * ahead + right * side;
    let v = engine::core::registry::call_api(
        w,
        "npc.spawn",
        json!({"position": [at.x, at.y, at.z], "skills": "rookie", "weapon": "carbine",
               "faction": "enemy", "squad": 72, "name": "Highwayman with a carbine",
               "face": [t.translation.x, t.translation.y, t.translation.z]}),
    )
    .ok()?;
    let e = engine::core::registry::resolve_entity(w, &v["id"]).ok()?;
    w.entity_mut(e).insert(engine_rpg::Opinion {
        outlook: "bandits".into(),
        faction: "bandit".into(),
        ..Default::default()
    });
    crate::gunners::arm_with_powder(w, e);
    call(
        w,
        "npc.order",
        json!({"ids": [e.to_bits()], "order": {"attack": h.to_bits()}}),
    );
    Some(e)
}

/// The tour's highwaymen with carbines.
fn highwaymen(w: &mut World) -> Vec<Entity> {
    let mut q = w.query::<(Entity, &Name)>();
    q.iter(w)
        .filter(|(_, n)| n.as_str() == "Highwayman with a carbine")
        .map(|(e, _)| e)
        .collect()
}

fn clear_highwaymen(w: &mut World) {
    for e in highwaymen(w) {
        w.despawn(e);
    }
}

/// A powder carbine in the hero's hands, two packets of rounds, the gun out.
fn gun_ready(w: &mut World) {
    arm(w, "powder_carbine");
    call(w, "rpg.give", json!({"item": "powder_rounds", "count": 2}));
    call(w, "rpg.arms", json!({"out": true}));
}

/// The hero's level and what they have become, for the power shots.
fn set_might(w: &mut World, level: u32, being: engine_rpg::stats::Being) {
    let Some(h) = hero(w) else { return };
    if let Some(mut p) = w.get_mut::<engine_rpg::stats::Progress>(h) {
        p.level = level;
        p.being = being;
    }
}

/// Gives the hero `item` and puts it in their hand.
fn arm(w: &mut World, item: &str) {
    call(w, "rpg.give", json!({"item": item, "count": 1}));
    call(w, "rpg.equip", json!({"item": item}));
}

/// Presses or lets go of an input action.
fn press(w: &mut World, action: &str, on: bool) {
    if let Some(mut a) = w.get_resource_mut::<engine::input::ActionState>() {
        if on {
            a.press(action);
        } else {
            a.release(action);
        }
    }
}

/// A swing a few frames on (the attack pressed and let go); if no blow has fallen by frame
/// 12 (the swing didn't start), the blow comes without it, so the shot always has one.
fn swing_soon(w: &mut World) {
    w.insert_resource(crate::power::LastBlow::default());
    do_soon(w, 3, |w| press(w, "attack", true));
    do_soon(w, 5, |w| press(w, "attack", false));
    do_soon(w, 12, |w| {
        if w.resource::<crate::power::LastBlow>().who.is_none() {
            call(w, "rpg.unleash", json!({}));
        }
    });
}

/// The nearest living tree to the yard whose size is between `min` and `max` (of grown), within
/// 90 m: where it stands.
fn tree_near(w: &mut World, min: f32, max: f32) -> Option<DVec3> {
    let yard = w.resource::<stage::Site>().at(DVec3::new(-3.0, 0.0, 1.0));
    let mut q = w.query::<(&engine_foliage::Plant, &GlobalTransform)>();
    let near: Vec<(engine_foliage::SpeciesId, DVec3)> = q
        .iter(w)
        .filter(|(p, g)| {
            matches!(p.stage, engine_foliage::plant::PlantStage::Alive)
                && p.size >= min
                && p.size <= max
                && g.translation().with_y(0.0).distance(yard.with_y(0.0)) < 90.0
        })
        .map(|(p, g)| (p.species, g.translation()))
        .collect();
    let lib = w.get_resource::<engine_foliage::PlantLibrary>()?;
    near.into_iter()
        .filter(|(sp, _)| lib.get(*sp).is_tree())
        .map(|(_, t)| t)
        .min_by(|a, b| a.distance(yard).total_cmp(&b.distance(yard)))
}

/// The hero `d` m from the tree at `tree`, on its side toward the yard, facing it.
fn stand_by(w: &mut World, tree: DVec3, d: f64, boom: f32) {
    let site = *w.resource::<stage::Site>();
    let yard = site.at(DVec3::new(-3.0, 0.0, 1.0));
    let away = (yard - tree).with_y(0.0).normalize_or(DVec3::X);
    let feet = tree + away * d;
    let y = w
        .get_resource::<engine::world::Ground>()
        .and_then(|g| g.0.height(feet + DVec3::Y * 2.0))
        .unwrap_or(tree.y);
    let local = site.local(DVec3::new(feet.x, y, feet.z));
    let dir = (-away).as_vec3();
    at_place(w, DVec3::ZERO, local.to_array(), dir.to_array(), boom);
}

/// The farmhouse's lantern over the table.
fn farm_lantern(w: &mut World) -> Option<Entity> {
    let site = *w.resource::<stage::Site>();
    let table = site.at(DVec3::new(-8.0 + 1.2, 2.0, -9.0 - 0.6));
    let mut q = w.query::<(Entity, &engine_fire::lamps::Lamp, &GlobalTransform)>();
    q.iter(w)
        .map(|(e, _, g)| (e, g.translation().distance(table)))
        .filter(|(_, d)| *d < 2.0)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(e, _)| e)
}

/// The hero lays `item` by hand (the kneel, or the winding of a decoy).
fn lay_by_hand(w: &mut World, item: &str) {
    call(w, "rpg.give", json!({"item": item, "count": 1}));
    call(w, "rpg.set_device", json!({"item": item}));
}

/// Every device set down taken off the map (their looks go with them).
fn clear_devices(w: &mut World) {
    let all: Vec<Entity> = w
        .query_filtered::<Entity, With<engine_rpg::tinkering::Device>>()
        .iter(w)
        .collect();
    for e in all {
        w.despawn(e);
    }
}

/// The store crate of the Smugglers' Cut nearest `to`: its entity and where it stands.
fn store_crate(w: &mut World, to: Entity) -> Option<(Entity, Transform)> {
    let p = w.get::<Transform>(to)?.translation;
    let mut q = w.query::<(Entity, &Transform, &engine_rpg::ItemContainer)>();
    q.iter(w)
        .filter(|(_, _, c)| c.label == "Smugglers' crate")
        .map(|(e, t, _)| (e, *t))
        .min_by(|a, b| {
            a.1.translation
                .distance(p)
                .total_cmp(&b.1.translation.distance(p))
        })
}

/// The farm's cob led out of the yard's tinkering shots (it stood over the trap).
fn horse_aside(w: &mut World) {
    let Some(cob) = crate::riding::horse_named(w, "bracken") else {
        return;
    };
    let site = *w.resource::<stage::Site>();
    if let Some(mut t) = w.get_mut::<Transform>(cob) {
        t.translation = site.origin + DVec3::new(14.0, 0.0, 16.0);
    }
}

/// The body the tour's takedowns are on.
#[derive(Resource, Debug, Clone, Copy)]
struct TourVictim(Entity);

/// The hero `back` m behind the cave foe of `cave` named `name`, facing the way they face,
/// crouched; unseen by them (the tour's veil) and the foe calm and held where they stand.
fn behind_foe(w: &mut World, cave: &str, name: &str, back: f64) -> Option<Entity> {
    let h = hero(w)?;
    let foe = {
        let mut q = w.query::<(Entity, &crate::cave::CaveFoe)>();
        q.iter(w)
            .find(|(_, f)| f.cave == cave && f.name == name)
            .map(|(e, _)| e)
    };
    let Some(foe) = foe else {
        tracing::warn!("tour: no {name} in {cave}");
        return None;
    };
    for (target, kind, secs) in [
        (h, engine::world::MindKind::Veil, 600.0),
        (foe, engine::world::MindKind::Calm, 60.0),
    ] {
        w.write_message(engine::world::MindEffect {
            target,
            kind,
            secs,
            source: None,
        });
    }
    let t = *w.get::<Transform>(foe)?;
    if let Some(mut b) = w.get_mut::<engine_npc::NpcBrain>(foe) {
        b.order = Some(engine_npc::NpcOrder::Hold { at: t.translation });
    }
    let face = (t.rotation * Vec3::NEG_Z)
        .with_y(0.0)
        .normalize_or(Vec3::NEG_Z);
    let feet = t.translation - (face * back as f32).as_dvec3();
    flow::place_hero(w, h, feet, face);
    crouch_soon(w);
    Some(foe)
}

/// Someone from `game.people` (spawned if not here) `ahead` m in front of the player and
/// `side` m to their right, facing them, held there.
fn beside_you(w: &mut World, id: &str, name: &str, ahead: f64, side: f64) -> Option<Entity> {
    if named(w, name).is_none() {
        call(w, "game.people", json!({"spawn": id}));
    }
    let e = named(w, name)?;
    let h = hero(w)?;
    let t = *w.get::<Transform>(h)?;
    let f = t.rotation * Vec3::NEG_Z;
    let fwd = Vec3::new(f.x, 0.0, f.z).normalize_or_zero();
    let right = DVec3::new(-f64::from(fwd.z), 0.0, f64::from(fwd.x));
    let at = t.translation - DVec3::Y * 0.95 + fwd.as_dvec3() * ahead + right * side;
    let facing = -fwd;
    call(
        w,
        "npc.errand",
        json!({"who": e.to_bits(), "task": "go_to", "at": [at.x, at.y, at.z],
               "facing": [facing.x, facing.y, facing.z], "action": "watch"}),
    );
    let tr = Transform::from_translation(at)
        .with_rotation(Quat::from_rotation_y((-facing.x).atan2(-facing.z)));
    w.entity_mut(e).insert((tr, GlobalTransform::from(tr)));
    Some(e)
}

/// The air on the hero, changed by `f` (inserted if the game hasn't felt it yet).
fn surroundings(w: &mut World, f: fn(&mut engine_rpg::survival::Surroundings)) {
    let Some(h) = hero(w) else { return };
    let mut s = w
        .get::<engine_rpg::survival::Surroundings>(h)
        .copied()
        .unwrap_or_default();
    f(&mut s);
    w.entity_mut(h).insert(s);
}

/// A point of the Valley's world (waystations' coordinates) where the farm stands now.
fn valley_point(w: &World, p: [f64; 3]) -> DVec3 {
    w.resource::<stage::Site>()
        .at(DVec3::from_array(p) - stage::Site::VALLEY.origin)
}

/// The camera on the rider: turned `turn` rad from behind (toward the horse's left), `boom` m
/// out, pitched `pitch`.
fn ride_camera(w: &mut World, dir: Vec3, turn: f32, boom: f32, pitch: f32) {
    let yaw = (-dir.x).atan2(-dir.z) + turn;
    let mut q = w.query::<&mut engine_movement::camera::PilotCamera>();
    for mut c in q.iter_mut(w) {
        c.distance = boom;
        c.yaw = yaw;
        c.pitch = pitch;
        c.shoulder = 0.0;
    }
}

/// The move keys held forward (and Shift), or let go.
fn go(w: &mut World, ahead: bool, shift: bool) {
    if let Some(mut a) = w.get_resource_mut::<engine::input::ActionState>() {
        if ahead {
            a.set_axis("move", Vec2::new(0.0, 1.0), None);
        } else {
            a.release("move");
        }
        if shift {
            a.press("sprint");
        } else {
            a.release("sprint");
        }
    }
}

/// Whether the camera is at the player's eyes and the body knows it is seen from inside:
/// written to `<step>_view.txt` beside the shot.
fn first_person_check(w: &mut World) {
    let tour = w.resource::<Tour>().clone();
    let name = steps().get(tour.step).map_or("step", |s| s.name);
    let Some(h) = hero(w) else {
        return;
    };
    let feet = w.get::<Transform>(h).map_or(DVec3::ZERO, |t| t.translation);
    let fp = w
        .get::<engine_anim::first_person::FirstPerson>(h)
        .map(|f| f.on);
    let mut q = w.query::<(&Transform, &engine_movement::camera::PilotCamera)>();
    let cam = q.iter(w).next().map(|(t, _)| t.translation);
    let line = format!(
        "view {:?}, body FirstPerson {:?}, camera {:?}, player {:.2}, camera over the feet {:?}",
        w.get_resource::<crate::view::View>(),
        fp,
        cam,
        feet,
        cam.map(|c| c.y - feet.y)
    );
    let _ = std::fs::write(tour.dir.join(format!("{name}_view.txt")), &line);
    tracing::info!("{line}");
}

/// On the lake's jetty (the Valley's lake round world 240, -175, the jetty off its west
/// shore looking east across the water to the falls; as `engine_water::demo::valley_jetty`
/// finds it): `along` m out from the bank, facing out along the deck.
fn at_jetty(w: &mut World, along: f64, side: f64, boom: f32, pitch: f32) {
    let mid = DVec2::new(240.0, -175.0);
    let level = 0.0;
    let bearing = std::f64::consts::PI * 0.9;
    let out = DVec2::new(bearing.cos(), bearing.sin());
    let land = w.get_resource::<engine::world::Ground>().cloned();
    let ground = |p: DVec2| {
        land.as_ref()
            .and_then(|g| g.0.height(DVec3::new(p.x, 1000.0, p.y)))
            .unwrap_or(level)
    };
    let mut r = 0.0;
    while ground(mid + out * r) < level + 0.3 && r < 110.0 {
        r += 0.5;
    }
    let shore = mid + out * r;
    let deck = (level + 0.65).max(ground(shore) + 0.08);
    let d = -out;
    let right = DVec2::new(-d.y, d.x);
    let p = shore + d * along + right * side;
    let site = *w.resource::<stage::Site>();
    let local = site.local(DVec3::new(p.x, deck + 0.15, p.y));
    at_place_pitched(
        w,
        DVec3::ZERO,
        local.to_array(),
        [d.x as f32, 0.0, d.y as f32],
        boom,
        pitch,
    );
}

/// The camera swung `turn` rad off the way the player faces (the player staying put), its
/// boom `boom` m, pitched `pitch`.
fn turn_camera(w: &mut World, turn: f32, boom: f32, pitch: f32) {
    let Some(h) = hero(w) else { return };
    let ahead = flow::facing(w, h);
    let yaw = (-ahead.x).atan2(-ahead.z) + turn;
    let mut q = w.query::<&mut engine_movement::camera::PilotCamera>();
    for mut c in q.iter_mut(w) {
        c.distance = boom;
        c.yaw = yaw;
        c.pitch = pitch;
    }
}

/// The player in cave `i`'s frame (`crate::cave::CAVES`, seated), at `chamber`'s floor middle
/// plus `local` (or the main mouth's outer end for ""), facing `dir` (the cave's frame).
fn at_cave(
    w: &mut World,
    i: usize,
    chamber: &str,
    local: [f32; 3],
    dir: [f32; 3],
    boom: f32,
    pitch: f32,
) {
    close_menus(w);
    let s = crate::cave::CAVES[i];
    let cave = w
        .get_resource::<engine_rpg::RpgRecords>()
        .and_then(|r| r.dungeons.get(s.id).and_then(|d| d.cave.clone()));
    let Some(cave) = cave else { return };
    let base = if chamber.is_empty() {
        cave.passages
            .iter()
            .find_map(|p| p.out.filter(|_| p.is_mouth()))
            .map_or(Vec3::ZERO, Vec3::from_array)
    } else {
        cave.chamber(chamber)
            .map_or(Vec3::ZERO, |c| Vec3::from_array(c.at))
    };
    let mut at = crate::cave::point(w, &s, base + Vec3::from_array(local) + Vec3::Y * 0.06);
    // Inside, on the rock floor itself (a chamber's floor rises to its walls and passages).
    let floor = w
        .get_resource::<crate::cave::CaveFloors>()
        .and_then(|f| f.0.iter().find(|f| f.id == s.id).cloned());
    if !chamber.is_empty()
        && let Some(y) = floor.and_then(|f| {
            [0.9, 0.5, 1.4]
                .into_iter()
                .find_map(|up| f.under(at + DVec3::Y * up))
        })
    {
        at.y = y + 0.02;
    }
    // Outside, on the ground itself (the frame is lifted with the cave's floors).
    if chamber.is_empty()
        && let Some(g) = w
            .get_resource::<engine::world::Ground>()
            .and_then(|g| g.0.height(DVec3::new(at.x, 1000.0, at.z)))
    {
        at.y = g;
    }
    let turn = Quat::from_rotation_y((s.yaw_deg as f32).to_radians());
    let site = *w.resource::<stage::Site>();
    let dir = turn * Vec3::from_array(dir);
    at_place_pitched(w, at - site.origin, [0.0; 3], dir.to_array(), boom, pitch);
}

/// The player in the barrow's frame (`crate::barrow`, on its seated ground), facing `dir`, the
/// camera `boom` behind at `pitch`.
fn at_barrow(w: &mut World, local: [f64; 3], dir: [f32; 3], boom: f32, pitch: f32) {
    close_menus(w);
    let site = *w.resource::<stage::Site>();
    let o = crate::barrow::origin(w) - site.origin;
    at_place_pitched(w, o, local, dir, boom, pitch);
}

/// The barrow's soldiers put away (a shot after they rose), the king left on his seat.
fn barrow_quiet(w: &mut World) {
    let mut q = w.query_filtered::<Entity, (
        With<crate::barrow::BarrowDead>,
        Without<crate::barrow::BarrowKing>,
    )>();
    let gone: Vec<Entity> = q.iter(w).collect();
    for e in gone {
        w.despawn(e);
    }
    calm_needs(w);
}

/// Starts the game again as `origin` with `keepsake`: a new character on the hero, a day on
/// (so the origin's hour is still to come), and the origin's own start (its place, hour, day
/// and arrival, [`flow::origin_start`]), the camera behind them looking where they look.
fn begin_as(w: &mut World, origin: &str, keepsake: &str) {
    close_menus(w);
    send_off_wolves(w);
    let Some(h) = hero(w) else { return };
    let name = match w.get_resource_mut::<flow::Draft>() {
        Some(mut d) => {
            d.origin = origin.into();
            d.keepsake = keepsake.into();
            d.name.clone()
        }
        None => "Wren".into(),
    };
    call(
        w,
        "rpg.new_character",
        json!({"who": h.to_bits(), "name": name, "origin": origin, "points": [],
               "keepsake": keepsake}),
    );
    if let Some(mut c) = w.get_resource_mut::<engine::world::GameClock>() {
        c.seconds += engine::world::clock::DAY_S;
    }
    flow::origin_start(w, h);
    calm_needs(w);
    let Some(t) = w.get::<Transform>(h).copied() else {
        return;
    };
    let f = t.rotation * Vec3::NEG_Z;
    let yaw = (-f.x).atan2(-f.z);
    let mut q = w.query::<&mut engine_movement::camera::PilotCamera>();
    for mut c in q.iter_mut(w) {
        c.distance = 4.2;
        c.yaw = yaw;
        c.pitch = -0.1;
        c.shoulder = SHOULDER;
    }
}

/// The meadow east of the farm gate (the farm's frame), for the hunting shots. Inside the
/// Reeve's Chase ([`crate::rest::PRESERVES`]).
const MEADOW: [f64; 3] = [12.0, 0.0, 24.0];

/// Sleeps the clock on to `hour` on the next day that `pick` takes (today, if that hour is
/// still to come): the calendar's shots.
fn to_day(
    w: &mut World,
    hour: f64,
    pick: fn(
        &engine_rpg::calendar::CalendarDef,
        &engine_rpg::RpgRecords,
        &engine_rpg::calendar::Date,
    ) -> bool,
) {
    close_menus(w);
    let Some(clock) = w.get_resource::<engine::world::GameClock>().copied() else {
        return;
    };
    let now = clock.total_hours();
    let found = {
        let records = w.resource::<engine_rpg::RpgRecords>();
        let cal = engine_rpg::calendar::calendar(records);
        (clock.day()..clock.day() + 800).find(|&d| {
            d as f64 * 24.0 + hour > now + 0.01
                && pick(&cal, records, &cal.date_of(d, clock.first_day_of_year))
        })
    };
    let Some(day) = found else {
        tracing::warn!("tour: no such day in two years");
        return;
    };
    let hours = day as f64 * 24.0 + hour - now;
    w.write_message(engine::world::WaitRequest { hours });
    if let Some(h) = hero(w)
        && let Some(mut n) = w.get_mut::<engine_rpg::survival::Needs>(h)
    {
        n.sleeping_h = hours;
    }
}

/// The hero fed, dry, warm and slept (after a jump of weeks), so the shots aren't about
/// hunger.
fn calm_needs(w: &mut World) {
    call(
        w,
        "rpg.needs",
        json!({"set": {"awake_h": 1.0, "chill": 0.0, "heat": 0.0, "wet": 0.0, "hunger": 0.0}}),
    );
}

/// An animal `m` metres ahead of the player and `x` to the right, named `name`; `hunting`:
/// it hunts the player (a wolf's pack shadows them).
fn animal_ahead(
    w: &mut World,
    species: &str,
    name: &str,
    x: f64,
    m: f64,
    hunting: bool,
) -> Option<Entity> {
    let h = hero(w)?;
    let t = *w.get::<Transform>(h)?;
    let f = t.rotation * Vec3::NEG_Z;
    let fwd = Vec3::new(f.x, 0.0, f.z).normalize_or_zero().as_dvec3();
    let right = DVec3::new(-fwd.z, 0.0, fwd.x);
    let at = t.translation - DVec3::Y * 0.95 + fwd * m + right * x;
    let mut args = json!({"species": species, "position": [at.x, at.y, at.z], "name": name});
    if hunting {
        args["hunting"] = json!(h.to_bits());
        args["herd"] = json!(91);
    }
    match engine::core::registry::call_api(w, "npc.spawn_animal", args) {
        Ok(v) => engine::core::registry::resolve_entity(w, &v["id"])
            .ok()
            .filter(|e| w.get_entity(*e).is_ok()),
        Err(e) => {
            tracing::warn!("tour: no {species}: {e}");
            None
        }
    }
}

/// The wolves of the shots before gone: any pack hunting, and the tour's own.
fn send_off_wolves(w: &mut World) {
    let mut q = w.query::<(Entity, Option<&Name>, Has<engine_npc::stalk::Stalker>)>();
    let gone: Vec<Entity> = q
        .iter(w)
        .filter(|(_, n, stalking)| *stalking || n.is_some_and(|n| n.as_str() == "a wolf"))
        .map(|(e, _, _)| e)
        .collect();
    for e in gone {
        w.despawn(e);
    }
}

/// A camp fire `m` metres ahead of the player, its ring of ash on the grass.
fn camp_fire(w: &mut World, m: f64) {
    let Some(h) = hero(w) else { return };
    let Some(t) = w.get::<Transform>(h).copied() else {
        return;
    };
    let f = t.rotation * Vec3::NEG_Z;
    let fwd = Vec3::new(f.x, 0.0, f.z).normalize_or_zero().as_dvec3();
    let at = t.translation - DVec3::Y * 0.92 + fwd * m;
    let fire = w
        .spawn((
            engine_fire::hearth(0.7, Vec3::Y * 3.0),
            Transform::from_translation(at),
            Name::new("tour camp fire"),
        ))
        .id();
    w.entity_mut(fire).remove::<engine_fire::Flue>();
}

/// A trail of `species` prints across the ground ahead of the player: from `a` to `b` in the
/// player's frame (x right, z ahead), `age_min` old at `b`.
fn trail_ahead(w: &mut World, species: &str, a: [f64; 2], b: [f64; 2], age_min: f64, blood: bool) {
    let Some(h) = hero(w) else { return };
    let Some(t) = w.get::<Transform>(h).copied() else {
        return;
    };
    let f = t.rotation * Vec3::NEG_Z;
    let fwd = DVec2::new(f64::from(f.x), f64::from(f.z)).normalize_or_zero();
    let right = DVec2::new(-fwd.y, fwd.x);
    let o = DVec2::new(t.translation.x, t.translation.z);
    let at = |p: [f64; 2]| o + right * p[0] + fwd * p[1];
    let (from, to) = (at(a), at(b));
    call(
        w,
        "rpg.lay_trail",
        json!({"species": species, "from": [from.x, from.y], "to": [to.x, to.y],
               "age_min": age_min, "blood": blood}),
    );
}

/// [`at_place_pitched`] by the old paddock (its own frame, the house's door toward +Z).
fn at_plot(w: &mut World, feet: [f64; 2], dir: [f32; 2], boom: f32, pitch: f32) {
    at_place_pitched(
        w,
        crate::homes::PLOT,
        [feet[0], 0.0, feet[1]],
        [dir[0], 0.0, dir[1]],
        boom,
        pitch,
    );
}

/// Money and every material the old paddock's house takes, for the homes shots.
fn builders_purse(w: &mut World) {
    let Some(h) = hero(w) else { return };
    let records = w.resource::<engine_rpg::RpgRecords>().clone();
    if let Some(mut bag) = w.get_mut::<engine_rpg::Belongings>(h) {
        bag.chits = bag.chits.max(2500);
        for (item, n) in [
            ("quarried_stone", 20),
            ("timber", 36),
            ("nails", 60),
            ("thatch_bundle", 8),
            ("iron_fittings", 2),
        ] {
            let have = bag.count(item);
            if have < n {
                let _ = bag.add(&records, item, n - have, None);
            }
        }
    }
}

/// The next stage of the old paddock's house built (the plans shut), then back to half past
/// ten for the same light.
fn build_a_stage(w: &mut World) {
    crate::homes::close_plans(w);
    builders_purse(w);
    call(w, "rpg.build", json!({"home": crate::homes::HOME}));
    do_soon(w, 3, |w| to_hour(w, 10.5));
}

/// The dearest thing on the open trade's shelf.
fn dearest_on_the_shelf(w: &mut World) -> Option<String> {
    let m = w.get_resource::<crate::hud::trade::TradeState>()?.merchant;
    let records = w.resource::<engine_rpg::RpgRecords>();
    w.get::<engine_rpg::Merchant>(m)?
        .stock
        .iter()
        .filter_map(|s| records.items.get(&s.item))
        .max_by_key(|d| d.value_chits)
        .map(|d| d.id.clone())
}

/// The Valley's places known but the farm's signpost (found on walking up to it), and
/// Halfbell (to show the long road).
fn knows_the_valley(w: &mut World) {
    let Some(h) = hero(w) else { return };
    let known = ["village", "tavern", "westend", "halfbell"];
    w.entity_mut(h).insert(engine_rpg::Travels {
        known: known.iter().map(|k| k.to_string()).collect(),
        ..Default::default()
    });
}

/// The farm's signpost a step ahead and to the left, the road on past it.
fn by_the_farm_post(w: &mut World) {
    let post = DVec3::new(87.8, 0.0, -24.2) - stage::Site::VALLEY.origin;
    let feet = post + DVec3::new(-1.4, 0.0, -4.6);
    at_place_pitched(w, DVec3::ZERO, feet.to_array(), [0.3, 0.0, 0.95], 3.4, -0.1);
    shoulder(w, 0.75, -0.1);
}

/// Vessa Thorn walks with the player: hired if she isn't (a tour begun here), then told to
/// follow, a few steps behind.
fn vessa_along(w: &mut World) {
    let Some(h) = hero(w) else { return };
    if named(w, "Vessa Thorn").is_none() {
        call(w, "game.people", json!({"spawn": "vessa"}));
    }
    let Some(v) = named(w, "Vessa Thorn") else {
        return;
    };
    let t = *w.get::<Transform>(h).unwrap();
    let back = t.rotation * Vec3::Z;
    let at = t.translation - DVec3::Y * 0.95 + back.as_dvec3() * 2.6 + DVec3::X * 1.2;
    let tv = Transform::from_translation(at).with_rotation(t.rotation);
    w.entity_mut(v).insert((tv, GlobalTransform::from(tv)));
    let hired = w
        .get::<engine_rpg::Party>(h)
        .is_some_and(|p| p.members.iter().any(|m| m.key() == "vessa"));
    if !hired {
        call(w, "rpg.give", json!({"item": "chit", "count": 40}));
        call(w, "rpg.recruit", json!({"who": v.to_bits(), "days": 2}));
    }
    crate::reactions::cancel(w);
    crate::party::arm(w, v);
    call(
        w,
        "npc.companion",
        json!({"who": v.to_bits(), "leader": h.to_bits(), "command": "follow"}),
    );
}

/// Halfbell's yard: the player a few steps from the bunkhouse wall, Vessa Thorn ahead and to
/// the left, facing them, waiting there (so she stays in the picture).
fn in_the_yard(w: &mut World) {
    let feet = [-4.0, 0.0, 3.6];
    let f = Vec3::new(-0.85, 0.0, -0.53).normalize();
    at_place_pitched(w, crate::halfbell::HALFBELL, feet, f.to_array(), 3.2, -0.14);
    shoulder(w, 0.6, -0.12);
    vessa_waits(w);
}

/// Where Vessa Thorn is beside the player, and her companion state, for the shot's log.
fn log_vessa(w: &mut World, step: &str) {
    let h = hero(w).and_then(|h| w.get::<GlobalTransform>(h).map(|g| g.translation()));
    let Some(v) = named(w, "Vessa Thorn") else {
        tracing::info!("tour: {step}: no Vessa Thorn");
        return;
    };
    let t = w.get::<Transform>(v).map(|t| t.translation);
    let g = w.get::<GlobalTransform>(v).map(|g| g.translation());
    let c = w
        .get::<engine_npc::companion::Companion>(v)
        .map(|c| format!("{c:?}"));
    tracing::info!("tour: {step}: Vessa at {t:?} (global {g:?}), hero {h:?}, companion {c:?}");
}

/// Vessa Thorn ahead of the player in the yard and to the left, facing them, told to wait.
fn vessa_waits(w: &mut World) {
    let feet = [-4.0, 0.0, 3.6];
    let f = Vec3::new(-0.85, 0.0, -0.53).normalize();
    if named(w, "Vessa Thorn").is_none() {
        call(w, "game.people", json!({"spawn": "vessa"}));
    }
    let Some(v) = named(w, "Vessa Thorn") else {
        tracing::warn!("tour: no Vessa Thorn");
        return;
    };
    let left = DVec3::new(f64::from(f.z), 0.0, f64::from(-f.x));
    let fd = DVec3::new(f64::from(f.x), 0.0, f64::from(f.z));
    let site = *w.resource::<stage::Site>();
    let local = DVec3::from_array(feet) + fd * 2.6 + left * 1.3;
    let at = site.at(crate::halfbell::HALFBELL + local);
    let back = (DVec3::from_array(feet) - local).normalize();
    let t = Transform::from_translation(at)
        .with_rotation(Quat::from_rotation_y((-back.x).atan2(-back.z) as f32));
    w.entity_mut(v).insert((t, GlobalTransform::from(t)));
    crate::party::arm(w, v);
    let h = hero(w).map(|h| h.to_bits());
    call(
        w,
        "npc.companion",
        json!({"who": v.to_bits(), "leader": h, "command": "wait", "at": [at.x, at.y, at.z]}),
    );
    log_vessa(w, "waits");
}

/// A loaf of Halfbell's lying at the player's feet, taken: theft, in front of whoever sees.
fn lift_a_loaf(w: &mut World) {
    let Some(h) = hero(w) else { return };
    let at = w.get::<Transform>(h).map_or(DVec3::ZERO, |t| t.translation);
    let loaf = w
        .spawn((
            Name::new("Bread"),
            Transform::from_translation(at + DVec3::new(0.0, 0.1, 0.0)),
            engine_rpg::WorldItem {
                item: "bread".into(),
                count: 1,
                owner: Some("Halfbell".into()),
                ..Default::default()
            },
        ))
        .id();
    w.write_message(engine::world::Interact {
        actor: h,
        target: loaf,
        from: at,
    });
}

/// Halfbell's lockup door from the yard: the player a few steps out, facing the door, the
/// camera over their shoulder; Corran Pike of the watch beside the door, looking at them.
/// (The pilot turns to face where the camera looks, so the camera stays behind.)
fn before_the_lockup(w: &mut World) {
    at_place_pitched(
        w,
        crate::halfbell::HALFBELL,
        [-1.0, 0.0, -4.6],
        [0.28, 0.0, -1.0],
        2.6,
        -0.1,
    );
    shoulder(w, 0.55, -0.1);
    if named(w, "Corran Pike").is_none() {
        call(w, "game.people", json!({"spawn": "corran"}));
    }
    let Some(corran) = named(w, "Corran Pike") else {
        tracing::warn!("tour: no Corran Pike");
        return;
    };
    let site = *w.resource::<stage::Site>();
    let at = site.at(crate::halfbell::HALFBELL + DVec3::new(0.55, 0.0, -7.1));
    let facing = Vec3::new(-0.6, 0.0, 1.0).normalize();
    call(
        w,
        "npc.errand",
        json!({"who": corran.to_bits(), "task": "go_to", "at": [at.x, at.y, at.z],
               "facing": [facing.x, facing.y, facing.z], "action": "watch"}),
    );
    let t = Transform::from_translation(at)
        .with_rotation(Quat::from_rotation_y((-facing.x).atan2(-facing.z)));
    w.entity_mut(corran).insert((t, GlobalTransform::from(t)));
}

/// Opens the craft screen at the station beside the prop called `name`.
fn open_station(w: &mut World, name: &str) {
    match crate::craft::station_named(w, name) {
        Some(e) => {
            if let Err(err) = crate::craft::open(w, e) {
                tracing::warn!("tour: {name}: {err}");
            }
        }
        None => tracing::warn!("tour: no station by {name}"),
    }
}

/// Picks or skins (by `verb`) the nearest thing to the player that has something to give.
fn pick_nearest(w: &mut World, verb: &str) {
    let Some(h) = hero(w) else { return };
    let at = w.get::<Transform>(h).map_or(DVec3::ZERO, |t| t.translation);
    let now = engine_rpg::reputation::game_hours(w);
    let mut q = w.query::<(Entity, &engine_rpg::Gatherable, &Transform)>();
    let near = q
        .iter(w)
        .filter(|(_, g, _)| g.verb == verb && g.ready(now))
        .map(|(e, _, t)| (e, t.translation.distance(at)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(e, _)| e);
    match near {
        Some(e) => crate::craft::pick(w, h, e),
        None => {
            tracing::warn!("tour: nothing to {verb} near the player");
            let mut q = w.query::<(
                Entity,
                &engine_npc::wildlife::Animal,
                &Transform,
                Option<&engine_npc::agent::NpcVitals>,
            )>();
            for (e, a, t, v) in q.iter(w) {
                let d = t.translation.distance(at);
                if d < 30.0 {
                    tracing::warn!(
                        "tour: {:?} {e:?} {d:.1} m off: health {:?}, downed {:?}",
                        a.species,
                        v.map(|v| v.health),
                        v.map(|v| v.downed)
                    );
                }
            }
        }
    }
}

/// On the Bell Road outside Halfbell's gate, looking down the road.
fn on_the_road(w: &mut World) {
    at_place_pitched(
        w,
        crate::halfbell::HALFBELL,
        [-19.0, 0.0, 1.2],
        [-1.0, 0.0, 0.08],
        2.6,
        -0.12,
    );
}

/// The person `id` (spawned if not here) `m` metres in front of the player, facing them.
fn facing_you(w: &mut World, id: &str, name: &str, m: f64) -> Option<Entity> {
    if named(w, name).is_none() {
        call(w, "game.people", json!({"spawn": id}));
    }
    let Some(e) = named(w, name) else {
        tracing::warn!("tour: no {name}");
        return None;
    };
    let h = hero(w)?;
    let t = *w.get::<Transform>(h)?;
    let f = t.rotation * Vec3::NEG_Z;
    let fwd = Vec3::new(f.x, 0.0, f.z).normalize_or_zero();
    let feet = t.translation - DVec3::Y * 0.95;
    let at = feet + fwd.as_dvec3() * m;
    let facing = -fwd;
    call(
        w,
        "npc.errand",
        json!({"who": e.to_bits(), "task": "go_to", "at": [at.x, at.y, at.z],
               "facing": [facing.x, facing.y, facing.z], "action": "watch"}),
    );
    let tr = Transform::from_translation(at)
        .with_rotation(Quat::from_rotation_y((-facing.x).atan2(-facing.z)));
    w.entity_mut(e).insert((tr, GlobalTransform::from(tr)));
    Some(e)
}

/// A wolf a couple of metres in front of the player.
fn wolf_facing_you(w: &mut World) -> Option<Entity> {
    let h = hero(w)?;
    let t = *w.get::<Transform>(h)?;
    let f = t.rotation * Vec3::NEG_Z;
    let fwd = Vec3::new(f.x, 0.0, f.z).normalize_or_zero();
    let at = t.translation - DVec3::Y * 0.95 + fwd.as_dvec3() * 2.2;
    let out = engine::core::registry::call_api(
        w,
        "npc.spawn_animal",
        json!({"species": "wolf", "position": [at.x, at.y, at.z], "name": "a wolf"}),
    );
    match out {
        Ok(v) => engine::core::registry::resolve_entity(w, &v["id"])
            .ok()
            .filter(|e| w.get_entity(*e).is_ok()),
        Err(e) => {
            tracing::warn!("tour: no wolf: {e}");
            None
        }
    }
}

/// A wolf `m` metres ahead of the player, standing still; with `kind`, made that foe record
/// (a boss) with its health given to its body.
fn foe_ahead(w: &mut World, m: f64, kind: Option<&str>) {
    let Some(h) = hero(w) else {
        return;
    };
    let Some(t) = w.get::<Transform>(h).copied() else {
        return;
    };
    let f = t.rotation * Vec3::NEG_Z;
    let fwd = Vec3::new(f.x, 0.0, f.z).normalize_or_zero();
    let at = t.translation - DVec3::Y * 0.95 + fwd.as_dvec3() * m;
    let Ok(v) = engine::core::registry::call_api(
        w,
        "npc.spawn_animal",
        json!({"species": "wolf", "position": [at.x, at.y, at.z], "name": "a wolf"}),
    ) else {
        return;
    };
    let Some(e) = engine::core::registry::resolve_entity(w, &v["id"]).ok() else {
        return;
    };
    if let Some(kind) = kind
        && let Ok(stats) = engine::core::registry::call_api(
            w,
            "rpg.make_foe",
            json!({"of": e.to_bits(), "kind": kind}),
        )
        && let Some(mut nv) = w.get_mut::<engine_npc::NpcVitals>(e)
    {
        let hp = stats["health"].as_f64().unwrap_or(100.0) as f32;
        nv.max_health = hp;
        nv.health = hp;
    }
}

/// The player tired, very cold, soaked and poisoned.
fn worn_down(w: &mut World) {
    let now = engine_rpg::reputation::game_hours(w);
    if let Some(h) = hero(w)
        && let Some(mut n) = w.get_mut::<engine_rpg::survival::Needs>(h)
    {
        n.awake_h = 30.0;
        n.chill = 360.0;
        n.wet = 0.9;
        n.poisoned_until_h = now + 6.0;
    }
}

/// A draught, a poison and a coating on the hero, and a venom's bar half full.
fn under_effects(w: &mut World) {
    use engine_rpg::potions::{self, Coat, EffectSpec, Effects};
    let Some(h) = hero(w) else { return };
    for (id, secs) in [("strength", 240.0), ("quicken", 60.0), ("poisoned", 20.0)] {
        let spec = EffectSpec {
            effect: id.into(),
            secs,
            ..Default::default()
        };
        potions::affect(w, h, spec, None, 0.0);
    }
    if w.get::<Effects>(h).is_none() {
        w.entity_mut(h).insert(Effects::default());
    }
    if let Some(mut fx) = w.get_mut::<Effects>(h) {
        fx.build.insert("paralysed".into(), 0.55);
        fx.build_rest_s = 600.0;
        fx.coat = Some(Coat {
            weapon: "iron_sword".into(),
            brew: "marsh_viper_venom".into(),
            doses: 3,
            quality: Default::default(),
        });
    }
}

/// Every foe's health down to `frac` of its most (a fight under way).
fn hurt_foes(w: &mut World, frac: f32) {
    let mut q = w.query_filtered::<&mut engine_npc::NpcVitals, With<engine_rpg::foes::FoeLevel>>();
    for mut v in q.iter_mut(w) {
        v.health = v.max_health * frac;
    }
}

/// Takes away the wolves the tour set on the road.
fn clear_foes(w: &mut World) {
    let wolves: Vec<Entity> = w
        .query::<(Entity, &Name)>()
        .iter(w)
        .filter(|(_, n)| n.as_str() == "a wolf")
        .map(|(e, _)| e)
        .collect();
    for e in wolves {
        w.despawn(e);
    }
}

/// A wolf `ahead` m in front of the player and `side` m to their right, made the foe record
/// `kind` and standing still.
fn foe_beside(w: &mut World, ahead: f64, side: f64, kind: &str) -> Option<Entity> {
    let h = hero(w)?;
    let t = *w.get::<Transform>(h)?;
    let f = t.rotation * Vec3::NEG_Z;
    let fwd = Vec3::new(f.x, 0.0, f.z).normalize_or_zero().as_dvec3();
    let right = DVec3::new(-fwd.z, 0.0, fwd.x);
    let at = t.translation - DVec3::Y * 0.95 + fwd * ahead + right * side;
    let v = engine::core::registry::call_api(
        w,
        "npc.spawn_animal",
        json!({"species": "wolf", "position": [at.x, at.y, at.z], "name": "a wolf"}),
    )
    .ok()?;
    let e = engine::core::registry::resolve_entity(w, &v["id"]).ok()?;
    if let Ok(stats) = engine::core::registry::call_api(
        w,
        "rpg.make_foe",
        json!({"of": e.to_bits(), "kind": kind}),
    ) && let Some(mut nv) = w.get_mut::<engine_npc::NpcVitals>(e)
    {
        let hp = stats["health"].as_f64().unwrap_or(100.0) as f32;
        nv.max_health = hp;
        nv.health = hp;
    }
    Some(e)
}

/// The wolves the tour set out, nearest first.
fn wolves(w: &mut World) -> Vec<Entity> {
    let Some(h) = hero(w) else {
        return Vec::new();
    };
    let at = w.get::<Transform>(h).map_or(DVec3::ZERO, |t| t.translation);
    let mut q = w.query::<(Entity, &Name, &Transform)>();
    let mut out: Vec<(Entity, f64)> = q
        .iter(w)
        .filter(|(_, n, _)| n.as_str() == "a wolf")
        .map(|(e, _, t)| (e, t.translation.distance(at)))
        .collect();
    out.sort_by(|a, b| a.1.total_cmp(&b.1));
    out.into_iter().map(|(e, _)| e).collect()
}

fn clear_wolves(w: &mut World) {
    for e in wolves(w) {
        w.despawn(e);
    }
}

/// `n` sword blows from the player on the nearest wolf (what the enchanted blade does on them
/// is the rules' `strike`).
fn strike_wolves(w: &mut World, n: usize) {
    let Some(h) = hero(w) else {
        return;
    };
    let Some(&foe) = wolves(w).first() else {
        tracing::warn!("tour: no wolf to strike");
        return;
    };
    let at = w
        .get::<Transform>(foe)
        .map_or(DVec3::ZERO, |t| t.translation)
        + DVec3::Y * 0.6;
    for _ in 0..n {
        w.write_message(engine::world::DamageEvent {
            target: foe,
            amount: 4.0,
            kind: engine::world::DamageKind::Slash,
            point: at,
            impulse: Vec3::ZERO,
            source: Some(h),
        });
    }
}

/// Three hard blows from `by` take the player's health to nothing.
fn beat_down(w: &mut World, by: Option<Entity>) {
    let Some(h) = hero(w) else {
        return;
    };
    let max = w
        .get::<engine_rpg::Vitals>(h)
        .map_or(100.0, |v| v.max_health);
    let at = w.get::<Transform>(h).map_or(DVec3::ZERO, |t| t.translation);
    for _ in 0..6 {
        w.write_message(engine::world::DamageEvent {
            target: h,
            amount: max * 0.45,
            kind: engine::world::DamageKind::Blunt,
            point: at + DVec3::Y * 0.6,
            impulse: Vec3::ZERO,
            source: by,
        });
    }
}

/// The player's defeats and the dark's words, in the log.
fn down_note(w: &mut World) {
    let d = engine::core::registry::call_api(w, "rpg.defeats", json!({}));
    tracing::info!("tour: defeats {d:?}");
    let vitals = hero(w)
        .and_then(|h| w.get::<engine_rpg::Vitals>(h))
        .map(|v| (v.health, v.max_health, v.down, v.owns_health));
    tracing::info!("tour: the hero's health, most, down, owned {vitals:?}");
    let show = w.resource::<crate::down::DownShow>().clone();
    tracing::info!(
        "tour: down {:?}: {} / {} / {}",
        show.stage,
        show.title,
        show.sub,
        show.line
    );
}

/// Behind Hob Garrow at Halfbell's gate, looking out at the road over his shoulder.
fn at_gate(w: &mut World) {
    at_place_pitched(
        w,
        crate::halfbell::HALFBELL,
        [-10.75, 0.0, 0.9],
        [-1.0, 0.0, 0.05],
        2.1,
        -0.16,
    );
}

/// Imke Dunmore beside the gate, a couple of steps from the player behind Hob, looking at them.
fn imke_by_gate(w: &mut World) {
    if named(w, "Imke Dunmore").is_none() {
        call(w, "game.people", json!({"spawn": "imke_dunmore"}));
    }
    let Some(imke) = named(w, "Imke Dunmore") else {
        tracing::warn!("tour: no Imke Dunmore");
        return;
    };
    let at = w
        .resource::<stage::Site>()
        .at(crate::halfbell::HALFBELL + DVec3::new(-12.3, 0.0, 2.4));
    let facing = Vec3::new(1.0, 0.0, -0.75).normalize();
    call(
        w,
        "npc.errand",
        json!({"who": imke.to_bits(), "task": "go_to", "at": [at.x, at.y, at.z],
               "facing": [facing.x, facing.y, facing.z], "action": "watch"}),
    );
    let t = Transform::from_translation(at)
        .with_rotation(Quat::from_rotation_y((-facing.x).atan2(-facing.z)));
    w.entity_mut(imke).insert((t, GlobalTransform::from(t)));
}

/// Opens trade with someone by name, as a talk's `<<trade>>` does.
fn trade_with(w: &mut World, name: &str) {
    let Some(m) = named(w, name) else {
        tracing::warn!("tour: no {name} to trade with");
        return;
    };
    match engine::core::registry::call_api(w, "rpg.trade", json!({"merchant": m.to_bits()})) {
        Ok(v) if v["ok"] == false => tracing::warn!("tour: trade with {name}: {v}"),
        Ok(_) => {}
        Err(e) => tracing::warn!("tour: trade with {name}: {e}"),
    }
}

fn open_standing(w: &mut World) {
    if let Err(e) = engine_ui::screens::show(w, crate::standing::STANDING_SCREEN, &json!({})) {
        tracing::warn!("tour: reputation screen: {e}");
    }
}

/// The player's reputation and the people who know, in the log.
fn reputation_note(w: &mut World) {
    let rep = engine::core::registry::call_api(w, "rpg.reputation", json!({}));
    tracing::info!("tour: reputation {rep:?}");
    for who in ["Hob Garrow", "Imke Dunmore"] {
        if let Some(e) = named(w, who) {
            let o = engine::core::registry::call_api(w, "rpg.opinion", json!({"of": e.to_bits()}));
            tracing::info!("tour: {who}: {o:?}");
        }
    }
}

/// Halfbell's cell shut and locked for the evening (the door and its lock), as the story locks
/// it.
fn lock_the_cell(w: &mut World) {
    to_hour(w, 20.0);
    call(
        w,
        "game.door",
        json!({"name": crate::halfbell::CELL_DOOR, "open": false, "locked": true}),
    );
}

/// Holds (or lets go of) the crouch key.
/// Crouches a few frames from now, let go first: a crouch held through a menu stays swallowed
/// by the UI until it is let go (as a held key would be).
#[derive(Resource, Debug, Clone, Copy)]
struct CrouchSoon(u32);

/// Opens a screen this many frames from now: a menu stops the world (and so the move to a
/// step's place, and its hour) while it is open.
#[derive(Resource, Debug, Clone)]
struct ScreenSoon(u32, &'static str);

fn screen_soon(w: &mut World, frames: u32, key: &'static str) {
    w.insert_resource(ScreenSoon(frames, key));
}

/// Does something this many frames from now (once the step's move and hour have happened).
/// A queue: a step may ask for several things at different frames.
#[derive(Resource, Default)]
struct DoSoon(Vec<(u32, Job)>);

/// Something the tour does to the world.
type Job = fn(&mut World);

fn do_soon(w: &mut World, frames: u32, f: fn(&mut World)) {
    w.get_resource_or_insert_with(DoSoon::default)
        .0
        .push((frames, f));
}

fn crouch_soon(w: &mut World) {
    crouch(w, false);
    w.insert_resource(CrouchSoon(3));
}

fn crouch(w: &mut World, on: bool) {
    if let Some(mut a) = w.get_resource_mut::<engine::input::ActionState>() {
        if on {
            a.press("crouch");
        } else {
            a.release("crouch");
        }
    }
}

/// Hob Garrow on watch just inside Halfbell's gate, looking out at the road (brought in if the
/// run has no people).
fn guard_at_gate(w: &mut World) {
    if named(w, "Hob Garrow").is_none() {
        call(w, "game.people", json!({"spawn": "hob"}));
    }
    let Some(hob) = named(w, "Hob Garrow") else {
        tracing::warn!("tour: no Hob Garrow");
        return;
    };
    let at = w
        .resource::<stage::Site>()
        .at(crate::halfbell::HALFBELL + DVec3::new(-11.55, 0.0, 0.85));
    let facing = Vec3::new(-1.0, 0.0, 0.0);
    call(
        w,
        "npc.errand",
        json!({"who": hob.to_bits(), "task": "go_to", "at": [at.x, at.y, at.z],
               "facing": [facing.x, facing.y, facing.z], "action": "watch"}),
    );
    let t = Transform::from_translation(at)
        .with_rotation(Quat::from_rotation_y((-facing.x).atan2(-facing.z)));
    w.entity_mut(hob).insert((t, GlobalTransform::from(t)));
}

/// The light on the player, in the log (what the eye shows).
fn light_note(w: &mut World) {
    if let Some(l) = w.get_resource::<crate::sneak::LightOnYou>() {
        tracing::info!(
            "tour: light on you {:.2} lx (direct {:.2}, sky {:.2}, lamps {:.2}): visibility {:.2}; \
             clothes x{:.2}, cover {:.2} ({:?}): seen {:.2} {:?}",
            l.lux,
            l.direct,
            l.sky,
            l.lamps,
            l.visibility,
            l.look,
            l.cover,
            l.cover_kind,
            l.seen,
            l.words
        );
    }
}

/// The two people nearest the hero say something in passing and the hero shouts back,
/// held long enough for the shot.
fn barks(w: &mut World) {
    let Some(h) = hero(w) else {
        return;
    };
    let at = w
        .get::<GlobalTransform>(h)
        .map(|g| g.translation())
        .unwrap_or_default();
    let mut q =
        w.query_filtered::<(Entity, &GlobalTransform), (With<Name>, With<BuiltCharacter>)>();
    let mut near: Vec<(f64, Entity)> = q
        .iter(w)
        .filter(|(e, _)| *e != h)
        .map(|(e, g)| ((g.translation() - at).length(), e))
        .filter(|(d, _)| *d < 40.0)
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Up to two people near say something in passing; the player shouts back.
    let said = [
        (
            "Hup! Hup! Mind the gap in the wall, there.",
            engine::world::LineKind::Bark,
        ),
        (
            "Wolves were at the fold again last night.",
            engine::world::LineKind::Bark,
        ),
    ];
    let mut who: Vec<(Entity, &str, engine::world::LineKind)> = near
        .into_iter()
        .zip(said)
        .map(|((_, e), (text, kind))| (e, text, kind))
        .collect();
    who.push((
        h,
        "Joss! I'll take the far side!",
        engine::world::LineKind::Shout,
    ));
    for (e, text, kind) in who {
        let name = w
            .get::<Name>(e)
            .map(|n| n.as_str().to_string())
            .unwrap_or_default();
        w.write_message(engine::world::SpokenLine {
            kind,
            secs: 30.0,
            ..engine::world::SpokenLine::new(e, name, text)
        });
    }
}

/// The HUD's grapple sight (`true`) or Movement's own reticle (`false`).
fn sight_shown(w: &mut World, ours: bool) {
    let _ = engine_ui::data::write(w, "$GrappleReticle.enabled", json!(!ours));
    if let Some(root) = engine_ui::screens::find_screen(w, "rpg_hud")
        && let Some(e) = engine_ui::screens::find_in(w, root, "rpg_sight")
        && let Some(mut n) = w.get_mut::<engine_ui::node::Node>(e)
    {
        n.style.opacity = Some(if ours { 1.0 } else { 0.0 });
    }
}

/// Closes the menus a step before left open (the gilt pause menu, a map, a book): an open menu
/// stops game time, and with it the sun and sky (they move in FixedUpdate) and everyone's
/// steps, while waits still move the clock. A step that sets the hour wants the world running.
fn close_menus(w: &mut World) {
    let open: Vec<Entity> = engine_ui::screens::open_screens(w)
        .into_iter()
        .filter(|(key, _, _, modal)| *modal && key != "rpg_hud" && key != "hud")
        .map(|(_, e, _, _)| e)
        .collect();
    for e in open {
        engine_ui::screens::close_screen(w, e, true);
    }
}

/// On to `hour` today, or tomorrow if it has passed, as if waited: everyone is where their
/// day puts them at once.
fn to_hour(w: &mut World, hour: f64) {
    close_menus(w);
    let Some(now) = w
        .get_resource::<engine::world::GameClock>()
        .map(|c| c.hour())
    else {
        return;
    };
    let hours = (hour - now).rem_euclid(24.0);
    if hours > 0.01 {
        w.write_message(engine::world::WaitRequest { hours });
        // The tour's jumps between places and days are slept through, so its shots don't
        // fill with "Tired" toasts (survival's weariness counts every hour awake).
        if let Some(h) = hero(w)
            && let Some(mut n) = w.get_mut::<engine_rpg::survival::Needs>(h)
        {
            n.sleeping_h = hours;
        }
    }
}

/// [`at_place_pitched`] in the West End lane's frame (`feet` x along the lane toward the
/// road, z across it), facing `dir` in that frame.
fn at_lane(w: &mut World, feet: [f64; 2], dir: [f64; 2], boom: f32, pitch: f32) {
    let p = crate::village::lane(feet[0], feet[1]);
    let d = crate::village::lane(feet[0] + dir[0], feet[1] + dir[1]) - p;
    at_place_pitched(
        w,
        DVec3::ZERO,
        p.to_array(),
        d.as_vec3().to_array(),
        boom,
        pitch,
    );
}

/// [`at_place_pitched`] inside a West End cottage (its own frame, front toward +Z).
fn at_house(w: &mut World, id: &str, feet: [f64; 2], dir: [f64; 2], boom: f32, pitch: f32) {
    let Some(h) = crate::village::HOUSES.iter().find(|h| h.id == id) else {
        return;
    };
    let p = h.point(feet[0], 0.0, feet[1]);
    let d = h.point(feet[0] + dir[0], 0.0, feet[1] + dir[1]) - p;
    at_place_pitched(
        w,
        DVec3::ZERO,
        p.to_array(),
        d.as_vec3().to_array(),
        boom,
        pitch,
    );
}

/// Points the open map at `at` (farm frame) across `span` m, at once.
fn map_view(w: &mut World, at: DVec3, span: f32) {
    let site = *w.resource::<stage::Site>();
    let c = site.origin + at;
    let mut q = w.query::<&mut engine_ui::localmap::LocalMapView>();
    for mut v in q.iter_mut(w) {
        v.span_m = span;
        v.shown_span = span;
        v.center = Some([c.x, c.z]);
    }
}

/// [`at_place_pitched`] in the Burnt Mill's frame (turned with its stream, on its ground).
fn at_mill(w: &mut World, feet: [f64; 3], dir: [f32; 3], boom: f32, pitch: f32) {
    let turn = Quat::from_rotation_y(crate::mill::MILL_YAW.to_radians());
    let local = turn * Vec3::new(feet[0] as f32, 0.0, feet[2] as f32);
    let site = *w.resource::<stage::Site>();
    let lift = w
        .get_resource::<crate::mill::MillSeat>()
        .map_or(0.0, |s| s.0 - site.at(crate::mill::MILL).y);
    at_place_pitched(
        w,
        crate::mill::MILL,
        [f64::from(local.x), feet[1] + lift, f64::from(local.z)],
        (turn * Vec3::from_array(dir)).to_array(),
        boom,
        pitch,
    );
}

const TAVERN: DVec3 = crate::tavern::TAVERN;

/// Puts the hero at `feet` in the frame of a place (`origin`, the farm's frame) facing `dir`,
/// the camera's boom `boom` m long (shorter in small rooms).
fn at_place(w: &mut World, origin: DVec3, feet: [f64; 3], dir: [f32; 3], boom: f32) {
    at_place_pitched(w, origin, feet, dir, boom, -0.12);
}

/// [`at_place`] with the camera pitched `pitch` rad (below 0 looks down).
fn at_place_pitched(
    w: &mut World,
    origin: DVec3,
    feet: [f64; 3],
    dir: [f32; 3],
    boom: f32,
    pitch: f32,
) {
    crate::view::third_person(w);
    let feet = w
        .resource::<stage::Site>()
        .at(origin + DVec3::from_array(feet));
    let dir = Vec3::from_array(dir);
    let h = match hero(w) {
        Some(h) => {
            flow::place_hero(w, h, feet, dir);
            Some(h)
        }
        None => flow::spawn_hero(w, feet).ok(),
    };
    if let Some(h) = h {
        flow::face(w, h, dir);
    }
    let yaw = (-dir.x).atan2(-dir.z);
    let mut q = w.query::<&mut engine_movement::camera::PilotCamera>();
    for mut c in q.iter_mut(w) {
        c.distance = boom;
        c.yaw = yaw;
        c.pitch = pitch;
        c.shoulder = SHOULDER;
    }
}

/// The camera's usual offset over the right shoulder, m.
const SHOULDER: f32 = 0.5;

/// In a small room: the camera further over the shoulder (so the player stands aside and the
/// room shows past them), pitched `pitch`.
fn shoulder(w: &mut World, m: f32, pitch: f32) {
    let mut q = w.query::<&mut engine_movement::camera::PilotCamera>();
    for mut c in q.iter_mut(w) {
        c.shoulder = m;
        c.pitch = pitch;
    }
}

/// Someone by name, or a stand-in body with that name for a screen's shot.
fn stand_in(w: &mut World, name: &str) -> Entity {
    named(w, name).unwrap_or_else(|| w.spawn(Name::new(name.to_string())).id())
}

/// Money and a few things to sell, for the trade and train shots.
fn purse_for_shots(w: &mut World) {
    let Some(h) = crate::flow::hero(w) else {
        return;
    };
    let records = w.resource::<engine_rpg::RpgRecords>().clone();
    if let Some(mut bag) = w.get_mut::<engine_rpg::Belongings>(h) {
        bag.chits = bag.chits.max(268);
        for (item, n) in [("apple", 7), ("leather_cap", 1), ("blackwater_lacquer", 2)] {
            if bag.count(item) == 0 {
                let _ = bag.add(&records, item, n, None);
            }
        }
    }
}

fn named(w: &mut World, name: &str) -> Option<Entity> {
    let mut q = w.query::<(Entity, &Name)>();
    q.iter(w).find(|(_, n)| n.as_str() == name).map(|(e, _)| e)
}

/// Changes the world after the quicksave (the hearth sword taken, every container emptied,
/// three hours waited, an axe and 500 xp given, the player sent across the yard), then
/// quickloads. [`quickload_check`] compares the world with the file once it is back.
fn quickload_start(w: &mut World) {
    engine_ui::screens::hide_all(w, &["rpg_hud"], true);
    let mut q = w.query::<(Entity, &Name)>();
    let sword = q
        .iter(w)
        .find(|(_, n)| n.as_str() == "hearth sword")
        .map(|(e, _)| e);
    if let Some(e) = sword {
        w.despawn(e);
    }
    let mut q = w.query::<&mut engine_rpg::ItemContainer>();
    for mut c in q.iter_mut(w) {
        c.rolled = true;
        c.stacks.clear();
    }
    if let Some(mut c) = w.get_resource_mut::<engine::world::GameClock>() {
        c.seconds += 3.0 * 3600.0;
    }
    call(w, "rpg.give", json!({"item": "great_axe"}));
    call(w, "rpg.grant_xp", json!({"xp": 500}));
    call(w, "rpg.drop", json!({"item": "apple"}));
    let feet = w.resource::<stage::Site>().at(DVec3::new(9.0, 0.0, 2.0));
    let _ = flow::spawn_hero(w, feet);
    if let Err(e) = saves::load(w, "quicksave") {
        tracing::warn!("tour: quickload: {e}");
    }
}

/// The player's `Skills` or `Vitals` as saved and now, with what runs on by itself in play set
/// equal: novelty heat (it cools), the time since last hurt, and pools that only filled up.
fn settled(
    kind: &str,
    then: &serde_json::Value,
    now: &serde_json::Value,
) -> (serde_json::Value, serde_json::Value) {
    let (mut a, mut b) = (then.clone(), now.clone());
    match kind {
        "Skills" => {
            a["heat"] = serde_json::Value::Null;
            b["heat"] = serde_json::Value::Null;
        }
        _ => {
            b["since_hurt_s"] = a["since_hurt_s"].clone();
            for pool in ["health", "stamina", "mana", "poise"] {
                let (x, y) = (a[pool].as_f64(), b[pool].as_f64());
                if let (Some(x), Some(y)) = (x, y)
                    && y >= x
                {
                    b[pool] = a[pool].clone();
                }
            }
        }
    }
    (a, b)
}

/// The first few fields that differ between two saved values, for the report.
fn changed(then: &serde_json::Value, now: &serde_json::Value) -> String {
    let (Some(a), Some(b)) = (then.as_object(), now.as_object()) else {
        return format!(" ({then} then, {now} now)");
    };
    let fields: Vec<String> = a
        .iter()
        .filter(|(k, v)| !saves::same_value(&b.get(*k).cloned().unwrap_or_default(), v))
        .take(4)
        .map(|(k, v)| match (v, b.get(k)) {
            (v, Some(n)) if v.is_number() || v.is_string() || v.is_boolean() => {
                format!("{k} {v} then, {n} now")
            }
            _ => k.clone(),
        })
        .collect();
    format!(" ({})", fields.join(", "))
}

/// Every lamp near the player and how it burns, to `<step>_lamps.txt`: lit or out, its light,
/// and whether the player carries one.
fn lamps_check(w: &mut World) {
    let Some(h) = hero(w) else {
        return;
    };
    let at = w
        .get::<GlobalTransform>(h)
        .map_or(DVec3::ZERO, |g| g.translation());
    let mut lines = Vec::new();
    let mut q = w.query::<(
        &Name,
        &GlobalTransform,
        &engine_fire::lamps::Lamp,
        Option<&engine_fire::lamps::LampState>,
        Has<crate::lamps::Carried>,
    )>();
    for (name, gt, lamp, state, carried) in q.iter(w) {
        let d = gt.translation().distance(at);
        if d > 40.0 {
            continue;
        }
        let p = gt.translation();
        lines.push(format!(
            "{name} {:?} {} at {:.1} m ({:.2}, {:.2}, {:.2}) vigor {:.2} light {}{}",
            lamp.kind,
            if lamp.lit { "lit" } else { "out" },
            d,
            p.x,
            p.y,
            p.z,
            state.map_or(0.0, |s| s.vigor),
            state.and_then(|s| s.light).is_some(),
            if carried { " CARRIED" } else { "" },
        ));
    }
    lines.sort();
    // Where the left hand is, that a carried lantern hangs from.
    if let (Some(pose), Some(g)) = (
        w.get::<engine::world::animation::SkeletonPose>(h),
        w.get::<GlobalTransform>(h),
    ) && let Some(i) = pose.index_of("hand_l")
        && let Some((p, _)) = pose.bone_world(g, i)
    {
        lines.push(format!(
            "hero's left hand at ({:.2}, {:.2}, {:.2})",
            p.x, p.y, p.z
        ));
    }
    // The sky the shot stands under: the clock, the sun and the moon.
    if let Some(c) = w.get_resource::<engine::world::GameClock>() {
        lines.push(format!(
            "clock day {} hour {:.2} day of year {:.1}",
            c.day(),
            c.hour(),
            c.day_of_year()
        ));
    }
    if let Some(l) = w.get_resource::<engine_weather::SkyLights>() {
        lines.push(format!(
            "sun {:.1} deg {:.0} lux; moon {:.1} deg {:.3} lux lit {:.2}; clouds dim {:.2}",
            l.sun_elevation_deg,
            l.sun_lux,
            l.moon_dir.y.clamp(-1.0, 1.0).asin().to_degrees(),
            l.moon_lux,
            l.moon_lit,
            l.cloud_dimming
        ));
    }
    let tour = w.resource::<Tour>().clone();
    let name = steps()
        .get(tour.step)
        .map_or("lamps", |s| s.name)
        .to_string();
    let _ = std::fs::write(
        tour.dir.join(format!("{name}_lamps.txt")),
        lines.join("\n") + "\n",
    );
}

/// The people within [`PEOPLE_CHECK_M`] of the player, and what their bodies are doing: phase,
/// spot, detail, the animation states playing and where the hips are. A sleeper whose hips lie
/// more than [`ABOVE_BED_M`] over the mattress is reported. Writes `<step>_people.txt`.
fn people_check(w: &mut World) {
    use engine::world::character::CharacterQuality;
    use engine::world::smart::{SpotTaken, UseSpot};
    use engine_anim::Animator;
    use engine_anim::build::humanoid::{MATTRESS_HEIGHT, skeleton};
    use engine_npc::days::{Resident, ResidentState};
    let tour = w.resource::<Tour>().clone();
    let name = steps().get(tour.step).map_or("step", |s| s.name);
    let Some(at) = hero(w)
        .and_then(|h| w.get::<Transform>(h))
        .map(|t| t.translation)
    else {
        return;
    };
    let hips = skeleton().bone("hips");
    let mut spots = w.query::<(&UseSpot, &GlobalTransform, &SpotTaken)>();
    let taken: Vec<(Entity, String, DVec3)> = spots
        .iter(w)
        .map(|(s, g, t)| (t.by, format!("{:?}", s.kind), g.translation()))
        .collect();
    let mut q = w.query::<(
        Entity,
        &Resident,
        &ResidentState,
        &Transform,
        Option<&GlobalTransform>,
        Option<&CharacterQuality>,
        Option<&Animator>,
    )>();
    let mut lines = Vec::new();
    let mut report = Vec::new();
    for (e, r, st, t, g, quality, anim) in q.iter(w) {
        if t.translation.distance(at) > PEOPLE_CHECK_M {
            continue;
        }
        let spot = taken.iter().find(|s| s.0 == e);
        let hips_at = match (anim, g) {
            (Some(a), Some(g)) if a.posed() => Some(a.bone_world(g, hips).0),
            _ => None,
        };
        let states = anim
            .and_then(Animator::graph)
            .map(|g| g.active_states().join("+"))
            .unwrap_or_default();
        lines.push(format!(
            "{}: {:?} {:?} at {:.2}, spot {}, {:?}, states {states}, hips {}",
            r.id,
            st.activity,
            st.phase,
            t.translation,
            spot.map_or("none".to_string(), |s| format!("{} at {:.2}", s.1, s.2)),
            quality,
            hips_at.map_or("-".to_string(), |h| format!("{h:.2}")),
        ));
        if let (Some((_, kind, s)), Some(h)) = (spot, hips_at)
            && kind == "Bed"
        {
            let over = h.y - s.y - f64::from(MATTRESS_HEIGHT);
            let off = DVec2::new(h.x - s.x, h.z - s.z).length();
            if over > ABOVE_BED_M || off > 1.2 {
                report.push(format!(
                    "{} lies {over:.2} m over the mattress and {off:.2} m from the bed's middle",
                    r.id
                ));
            }
        }
    }
    let text = if report.is_empty() {
        format!("ok: {} people near\n{}", lines.len(), lines.join("\n"))
    } else {
        format!("{}\n\n{}", report.join("\n"), lines.join("\n"))
    };
    tracing::info!(
        "tour: {name}: people check: {}",
        text.lines().next().unwrap_or("")
    );
    let _ = std::fs::write(tour.dir.join(format!("{name}_people.txt")), text + "\n");
}

/// How far from the player [`people_check`] looks, m.
const PEOPLE_CHECK_M: f64 = 12.0;
/// How far a sleeper's hips may lie over the mattress, m.
const ABOVE_BED_M: f64 = 0.3;

/// After the quickload: everything the save keeps (each kept thing in the world with each of
/// its kept parts, every kept resource) is what the quicksave file holds. The clock and the play
/// time have run on for the frames since, and the player may have settled a little; those get
/// a small allowance and the report says by how much. Writes `quickload_check.txt`.
fn quickload_check(w: &mut World) {
    let mut report = Vec::new();
    let mut notes = Vec::new();
    if w.resource::<saves::Loading>().0.is_some() {
        report.push("the load has not finished".to_string());
    }
    let file = match saves::read_body(w, "quick") {
        Ok(b) => b,
        Err(e) => {
            report.push(format!("no quicksave to compare with: {e}"));
            serde_json::Value::Null
        }
    };
    let (_, now) = engine::save::capture(w, "check", engine::world::SaveKind::Manual);
    let names = |b: &serde_json::Value| -> std::collections::BTreeMap<u64, serde_json::Value> {
        b["entities"]
            .as_array()
            .map(|l| {
                l.iter()
                    .filter_map(|e| Some((e["id"].as_u64()?, e["components"].clone())))
                    .collect()
            })
            .unwrap_or_default()
    };
    let (then, here) = (names(&file), names(&now));
    let label = |c: &serde_json::Value, id: u64| {
        c["Name"]
            .as_str()
            .map_or_else(|| format!("#{id:x}"), str::to_string)
    };
    let hero = saves::hero_id().0;
    let mut parts = 0;
    for (id, comps) in &then {
        let Some(now_comps) = here.get(id) else {
            report.push(format!("{} is missing", label(comps, *id)));
            continue;
        };
        let Some(map) = comps.as_object() else {
            continue;
        };
        for (k, v) in map {
            parts += 1;
            let n = &now_comps[k];
            if saves::same_value(n, v) {
                continue;
            }
            if *id == hero && k == "Transform" {
                let at = |t: &serde_json::Value| {
                    serde_json::from_value::<Transform>(t.clone()).unwrap_or_default()
                };
                let (a, b) = (at(v), at(n));
                let d = a.translation.distance(b.translation);
                let turn = a.rotation.angle_between(b.rotation).to_degrees();
                notes.push(format!(
                    "the player stands {d:.3} m and {turn:.1} degrees off"
                ));
                if d > 0.05 || turn > 2.0 {
                    report.push(format!("the player is {d:.2} m from where they were saved"));
                }
                continue;
            }
            // The rules keep ticking on the player after the load: novelty heat cools, the
            // time since last hurt grows, the pools fill toward their tops. Those run on like
            // the clock; everything else must be as saved.
            if *id == hero && (k == "Skills" || k == "Vitals") {
                let (a, b) = settled(k, v, n);
                if saves::same_value(&a, &b) {
                    notes.push(format!(
                        "the player's {k} ran on since the load (as the clock)"
                    ));
                    continue;
                }
            }
            report.push(format!(
                "{}: {k} differs{}",
                label(comps, *id),
                changed(v, n)
            ));
        }
    }
    for (id, comps) in &here {
        if !then.contains_key(id) {
            report.push(format!(
                "{} is there but not in the save",
                label(comps, *id)
            ));
        }
    }
    let mut resources = 0;
    if let Some(map) = file["resources"].as_object() {
        for (k, v) in map {
            resources += 1;
            let n = &now["resources"][k];
            if saves::same_value(n, v) {
                continue;
            }
            let num = |x: &serde_json::Value, f: &str| x[f].as_f64().unwrap_or(f64::NAN);
            match k.as_str() {
                "GameClock" => {
                    let d = num(n, "seconds") - num(v, "seconds");
                    notes.push(format!(
                        "the clock ran on {d:.0} game seconds since the load"
                    ));
                    let same = |f: &str| n[f] == v[f];
                    if !(0.0..=120.0).contains(&d)
                        || !same("timescale")
                        || !same("first_day_of_year")
                    {
                        report.push(format!("the clock differs by {d:.0} s"));
                    }
                }
                "Playtime" => {
                    let d = num(n, "secs") - num(v, "secs");
                    notes.push(format!("play time ran on {d:.1} s since the load"));
                    if !(0.0..=5.0).contains(&d) {
                        report.push(format!("play time differs by {d:.1} s"));
                    }
                }
                _ => report.push(format!("{k} differs")),
            }
        }
    }
    let head = if report.is_empty() {
        format!(
            "quickload round trip: exact ({} kept things, {parts} parts, {resources} resources: \
             the yard, the containers, the clock, the journal, the player)",
            then.len()
        )
    } else {
        format!("quickload round trip: {}", report.join("; "))
    };
    let text = std::iter::once(head)
        .chain(notes)
        .collect::<Vec<_>>()
        .join("\n");
    tracing::info!("tour: {text}");
    let dir = w.resource::<Tour>().dir.clone();
    let _ = std::fs::write(dir.join("quickload_check.txt"), text + "\n");
}

/// The steps a tour started later on (`--from`) still runs: a new game and into play.
const SETUP: [&str; 3] = ["01_", "02_", "04_"];

/// Adds the tour: fixed time steps and the shot runner.
pub fn install(app: &mut App, dir: PathBuf, only: Vec<String>, from: Option<String>) {
    let _ = std::fs::create_dir_all(&dir);
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual { step_secs: STEP_S });
    app.insert_resource(crate::killcam::KillCam::off());
    app.insert_resource(Tour {
        dir,
        only,
        from,
        step: 0,
        waited: 0,
        entered: false,
        shot: false,
        unbuilt: 0,
    })
    .add_systems(Last, run);
}

/// The hero and everyone else with a face (the farmer) are built, the people near the camera
/// at the detail their distance earns.
pub(crate) fn hero_built(world: &mut World) -> bool {
    let hero_done = match hero(world) {
        None => true,
        Some(h) => world.get::<BuiltCharacter>(h).is_some(),
    };
    let mut people =
        world.query_filtered::<Has<BuiltCharacter>, With<engine::world::character::Appearance>>();
    hero_done && people.iter(world).all(|built| built) && crate::people::details_settled(world)
}

/// A shot's last frames are drawn at full resolution (the temporal anti-aliasing's history
/// filled by then); every frame before, at [`DRAFT_SCALE`] a side. On the VM's software GPU a
/// 2560 x 1440 frame takes some 14 s, most of it per pixel, and a tour spends most of its
/// frames getting to the shot. `RPG_TOUR_FULL=1` draws every frame in full.
const FULL_FRAMES: u32 = 20;
const DRAFT_SCALE: f32 = 0.25;
/// Of the frames drawn small, only one in this many is drawn at all (`RPG_TOUR_EVERY=n`): the
/// rest run the simulation alone ([`engine::render::RenderPaused`]), which is most of a frame's
/// time on the software GPU even small. One in a few keeps what the renderer streams and builds
/// coming in before the shot.
const DRAW_EVERY: u32 = 4;

/// Real seconds a frame of the tour, and while a step is held for something slow to come (a
/// wedding's next part): the clock run eight times as fast, its fixed steps let catch up.
const STEP_S: f64 = 1.0 / 20.0;
const FAST_S: f64 = 0.4;

/// A step held until `until` holds (asked each frame, `left` more frames at most of `most`)
/// before its frames count, the picture drawn small meanwhile (round 59).
#[derive(Resource, Clone, Copy)]
struct Hold {
    until: fn(&mut World) -> bool,
    left: u32,
    most: u32,
}

/// A waiting hold logs the clock every this many frames.
const HOLD_LOG_EVERY: u32 = 150;

/// A step's holds after the one waiting, each with its pace: the next starts when the one
/// before it is done (round 74).
#[derive(Resource, Default)]
struct Holds(Vec<(Hold, f64)>);

/// Holds the step entered until `until` (at most `most` frames), the clock at `pace`; a second
/// hold in the same step waits behind the first.
fn hold(w: &mut World, until: fn(&mut World) -> bool, most: u32, pace: f64) {
    let h = Hold {
        until,
        left: most,
        most,
    };
    if w.contains_resource::<Hold>() {
        w.get_resource_or_insert_with(Holds::default)
            .0
            .push((h, pace));
        return;
    }
    w.insert_resource(h);
    pace_clock(w, pace);
}

/// The tour's clock: `step` real seconds a frame, the most a frame may take raised to it and
/// the fixed steps allowed to keep up (the engine's defaults again at [`STEP_S`]).
fn pace_clock(w: &mut World, step: f64) {
    {
        let mut t = w.resource_mut::<Time>();
        t.set_max_delta(step.max(0.25));
        t.set_source(TimeSource::Manual { step_secs: step });
    }
    if let Some(mut f) = w.get_resource_mut::<FixedTime>() {
        let steps = (step * f.hz()).ceil() as u32 + 1;
        f.set_max_steps(steps.max(8));
    }
}

/// The render scale the tour found (put back for the shots).
#[derive(Resource, Debug, Clone, Copy)]
struct FullScale(f32);

/// Frames drawn small so far (one in [`DRAW_EVERY`] of them drawn).
#[derive(Resource, Debug, Clone, Copy, Default)]
struct DraftFrames(u32);

/// Draws small (`on`), and only now and then, or at the game's own render scale every frame.
fn draft(world: &mut World, on: bool) {
    static FULL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    static EVERY: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    if *FULL.get_or_init(|| std::env::var_os("RPG_TOUR_FULL").is_some()) {
        return;
    }
    // The hero's hair (the softbody step, some 50 ms a fixed step on a CPU renderer, 25 steps
    // a frame at the hold's pace) stands still while drawn small; it simulates again for a
    // shot's last frames ([`FULL_FRAMES`]), a jump of the hero carried whole.
    if let Some(mut c) = world.get_resource_mut::<engine_softbody::SoftBodyConfig>()
        && c.enabled == on
    {
        c.enabled = !on;
    }
    let every = *EVERY.get_or_init(|| {
        std::env::var("RPG_TOUR_EVERY")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(DRAW_EVERY)
            .max(1)
    });
    let skip = on && {
        let mut n = world.get_resource_or_insert_with(DraftFrames::default);
        n.0 = n.0.wrapping_add(1);
        !n.0.is_multiple_of(every)
    };
    match (
        skip,
        world.contains_resource::<engine::render::RenderPaused>(),
    ) {
        (true, false) => world.insert_resource(engine::render::RenderPaused),
        (false, true) => {
            world.remove_resource::<engine::render::RenderPaused>();
        }
        _ => {}
    }
    let Some(now) = world
        .get_resource::<engine::render::RenderSettings>()
        .map(|s| s.render_scale)
    else {
        return;
    };
    let full = match world.get_resource::<FullScale>() {
        Some(f) => f.0,
        None => {
            world.insert_resource(FullScale(now));
            now
        }
    };
    let want = if on { DRAFT_SCALE.min(full) } else { full };
    if (now - want).abs() > 1e-4 {
        world
            .resource_mut::<engine::render::RenderSettings>()
            .render_scale = want;
    }
}

fn run(world: &mut World) {
    // The Valley builds a step a frame after startup: the tour starts once it stands.
    if showcase::building(world) {
        return;
    }
    if let Some(ScreenSoon(n, key)) = world.get_resource::<ScreenSoon>().cloned() {
        if n == 0 {
            world.remove_resource::<ScreenSoon>();
            if let Err(e) = engine_ui::screens::show(world, key, &json!({})) {
                tracing::warn!("tour: {key}: {e}");
            }
        } else {
            world.insert_resource(ScreenSoon(n - 1, key));
        }
    }
    if let Some(DoSoon(queue)) = world.remove_resource::<DoSoon>() {
        let mut due = Vec::new();
        let mut kept = Vec::new();
        for (n, f) in queue {
            if n == 0 {
                due.push(f);
            } else {
                kept.push((n - 1, f));
            }
        }
        if !kept.is_empty() {
            world.insert_resource(DoSoon(kept));
        }
        // A due job may queue more (they land beside what was kept).
        for f in due {
            f(world);
        }
    }
    if let Some(CrouchSoon(n)) = world.get_resource::<CrouchSoon>().copied() {
        if n == 0 {
            world.remove_resource::<CrouchSoon>();
            crouch(world, true);
        } else {
            world.insert_resource(CrouchSoon(n - 1));
        }
    }
    let steps = steps();
    let mut tour = world.resource::<Tour>().clone();
    // Done when no step left is one of those asked for (`--shots`).
    let wanted_left = tour.only.is_empty()
        || steps
            .iter()
            .skip(tour.step)
            .any(|s| tour.only.iter().any(|p| s.name.starts_with(p.as_str())));
    let Some(step) = steps.get(tour.step).filter(|_| wanted_left) else {
        world.write_message(engine::core::app::AppExit::Success);
        return;
    };
    if !tour.entered
        && let Some(from) = &tour.from
        && steps
            .iter()
            .position(|s| s.name.starts_with(from.as_str()))
            .is_some_and(|first| tour.step < first)
        && !SETUP.iter().any(|p| step.name.starts_with(p))
    {
        tour.step += 1;
        world.insert_resource(tour);
        return;
    }
    if !tour.entered {
        tracing::info!("tour: {}", step.name);
        // What a step queued belongs to it: one passed through doesn't fire into the next.
        world.remove_resource::<DoSoon>();
        // Nor does a hold, nor its fast clock.
        world.remove_resource::<Holds>();
        if world.remove_resource::<Hold>().is_some() {
            pace_clock(world, STEP_S);
        }
        (step.enter)(world);
        tour.entered = true;
        tour.waited = 0;
        tour.unbuilt = 0;
        world.insert_resource(tour);
        return;
    }
    if tour.shot {
        if !world.resource::<Screenshots>().has_pending() {
            tour.step += 1;
            tour.entered = false;
            tour.shot = false;
        }
        world.insert_resource(tour);
        return;
    }
    // Held: the frames count once what the step waits for has come (drawn small meanwhile).
    if let Some(h) = world.get_resource::<Hold>().copied() {
        if h.left > 0 && !(h.until)(world) {
            // How it stands now and then, for the log (round 76).
            if (h.most - h.left).is_multiple_of(HOLD_LOG_EVERY) {
                let hour = world
                    .get_resource::<engine::world::GameClock>()
                    .map_or(-1.0, |c| c.hour());
                tracing::info!(
                    "tour: {}: waiting, {} frames in, hour {hour:.2}, cry {:?}",
                    step.name,
                    h.most - h.left,
                    cry_stage(world)
                );
            }
            world.insert_resource(Hold {
                left: h.left - 1,
                ..h
            });
            draft(world, true);
            return;
        }
        world.remove_resource::<Hold>();
        pace_clock(world, STEP_S);
        if h.left == 0 {
            tracing::warn!(
                "tour: {}: gave up waiting after {} frames",
                step.name,
                h.most
            );
        } else {
            tracing::info!("tour: {}: held {} frames", step.name, h.most - h.left);
        }
        // The step's next hold, if it has one.
        let next = world
            .get_resource_mut::<Holds>()
            .and_then(|mut q| (!q.0.is_empty()).then(|| q.0.remove(0)));
        if let Some((next, pace)) = next {
            world.insert_resource(next);
            pace_clock(world, pace);
            return;
        }
    }
    if hero_built(world) || tour.unbuilt > 1200 {
        tour.waited += 1;
    } else {
        tour.unbuilt += 1;
        if tour.unbuilt.is_multiple_of(200) {
            let mut q = world.query_filtered::<(Entity, Option<&Name>), (
                With<engine::world::character::Appearance>,
                Without<BuiltCharacter>,
            )>();
            let waiting: Vec<String> = q
                .iter(world)
                .map(|(e, n)| n.map_or_else(|| format!("{e:?}"), |n| n.as_str().to_string()))
                .collect();
            tracing::info!("tour: {}: waiting for {waiting:?} to be built", step.name);
        }
        if tour.unbuilt == 1200 {
            tracing::warn!("tour: {}: shooting without every body built", step.name);
        }
    }
    let shoot = tour.only.is_empty() || tour.only.iter().any(|p| step.name.starts_with(p));
    // Drawn small until a shot's last frames: setting up, steps passed through and waiting
    // for bodies don't need the full picture.
    draft(world, !(shoot && tour.waited + FULL_FRAMES >= step.frames));
    if !shoot {
        // Passed through: a few frames for what it started (a save written, a load).
        if tour.waited >= 3 {
            tour.step += 1;
            tour.entered = false;
        }
        world.insert_resource(tour);
        return;
    }
    if tour.waited >= step.frames {
        // Where the companion stands as each party and road shot is taken.
        if step
            .name
            .split('_')
            .next()
            .and_then(|n| n.parse::<u32>().ok())
            .is_some_and(|n| (93..=101).contains(&n))
        {
            log_vessa(world, step.name);
        }
        if let Some(check) = step.check {
            check(world);
        }
        let path = tour.dir.join(format!("{}.png", step.name));
        world.resource_mut::<Screenshots>().request(path);
        tour.shot = true;
    }
    world.insert_resource(tour);
}

/// Halfbell's gate guards (Vessa Thorn and Hob Garrow) at their posts inside the gate, looking
/// out at the road (round 32): put there if the night found them elsewhere.
fn gate_guards(w: &mut World) {
    let posts: Vec<(String, DVec3)> = {
        let mut q = w.query::<(&Name, &Transform)>();
        q.iter(w)
            .filter(|(n, _)| n.as_str().starts_with("halfbell gate post "))
            .map(|(n, t)| (n.as_str().to_string(), t.translation))
            .collect()
    };
    let out = crate::gates::gate(w).map_or(Vec3::NEG_X, |g| -g.inward);
    for (who, id, post) in [
        ("Vessa Thorn", "vessa", "halfbell gate post 1"),
        ("Hob Garrow", "hob", "halfbell gate post 2"),
    ] {
        if named(w, who).is_none() {
            call(w, "game.people", json!({"spawn": id}));
        }
        let (Some(e), Some((_, at))) = (named(w, who), posts.iter().find(|(n, _)| n == post))
        else {
            tracing::warn!("tour: no {who} or no {post}");
            continue;
        };
        let far = w
            .get::<Transform>(e)
            .is_none_or(|t| t.translation.with_y(0.0).distance(at.with_y(0.0)) > 1.2);
        if far {
            let t = Transform::from_translation(*at)
                .with_rotation(Quat::from_rotation_y((-out.x).atan2(-out.z)));
            w.entity_mut(e).insert((t, GlobalTransform::from(t)));
        }
    }
}

/// The hero knows tonight's word at Halfbell's gate (quietly: the shot before heard it).
fn knows_tonights_word(w: &mut World) {
    let night = crate::gates::night_of(engine_rpg::reputation::game_hours(w));
    w.get_resource_or_insert_with(crate::gates::NightWords::default)
        .learn(night);
}

/// The stick pushed `mag` (0..1: under about half walks) toward world direction `dir` as the
/// camera sees it (round 33's horses).
fn stick_soft(w: &mut World, dir: Vec3, mag: f32) {
    stick_toward(w, dir);
    if let Some(mut a) = w.get_resource_mut::<engine::input::ActionState>() {
        let v = a.axis("move");
        a.set_axis("move", v * mag.clamp(0.0, 1.0), None);
    }
}

/// The hero's origin, for a shot that needs a stranger (the horses know their own).
fn set_origin(w: &mut World, origin: &str) {
    if let Some(h) = hero(w)
        && let Some(mut p) = w.get_mut::<engine_rpg::Progress>(h)
    {
        p.origin = origin.to_string();
    }
}
